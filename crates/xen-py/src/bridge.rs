//! Work done by the other crates: normals, tangents, images, hair arrays and the modifier stack.
use crate::{doc::*, mesh::*};
use numpy::IntoPyArray;
use pyo3::{exceptions::*, prelude::*, types::*};
use rayon::prelude::*;
use std::{collections::HashSet, sync::Arc};
use xen_core::*;

/// Clones the shared mesh, works on the copy without locks or the GIL, then puts it back.
pub fn work<T: Send>(m: &Bound<'_, PyAny>, f: impl FnOnce(&mut Mesh) -> Result<T> + Send) -> PyResult<T> {
    let mut a = get(m)?;
    let (r, a) = m.py().detach(move || f(Arc::make_mut(&mut a)).map(|r| (r, a))).map_err(err)?;
    let new = Arc::unwrap_or_clone(a); edit(m, |m| { *m = new; Ok(()) })?; Ok(r)
}

// ---- mesh ----
/// Eight bytes a step; only used to notice changes.
struct Fast(u64);
impl Fast {
    fn put(&mut self, b: &[u8]) {
        let (w, r) = b.as_chunks::<8>();
        for w in w { self.0 = (self.0 ^ u64::from_le_bytes(*w)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29); }
        for &x in r { self.0 = (self.0 ^ x as u64).wrapping_mul(0x100_0000_01b3); }
        self.0 = (self.0 ^ b.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}
/// A hash of everything normals, areas and triangles depend on, so cached ones can be told stale.
#[pyfunction] fn mesh_stamp(m: &Bound<'_, PyAny>) -> PyResult<u64> {
    let m = get(m)?; let mut h = Fast(0xcbf2_9ce4_8422_2325);
    h.put(bytemuck::cast_slice(&m.positions)); h.put(bytemuck::cast_slice(&m.corner_vert)); h.put(bytemuck::cast_slice(&m.face_offsets));
    for (n, a) in &m.attributes {
        if !matches!(n.as_str(), "sharp_face" | "sharp_edge" | "custom_normal" | "material_index" | "_xen:tangent") { continue; }
        h.put(n.as_bytes());
        match &a.data { AttrData::Bool(v) => h.put(bytemuck::cast_slice(v)), AttrData::Int(v) => h.put(bytemuck::cast_slice(v)), AttrData::Float3(v) => h.put(bytemuck::cast_slice(v)), _ => {} }
    }
    Ok(h.0)
}
#[pyfunction]
#[pyo3(signature = (m, name, set=None))]
fn attr_strings(m: &Bound<'_, PyAny>, name: &str, set: Option<Vec<String>>) -> PyResult<Vec<String>> {
    let missing = || PyKeyError::new_err(format!("the mesh has no text attribute '{name}' of that length"));
    if let Some(v) = set { edit(m, |m| match m.attributes.get_mut(name).map(|a| &mut a.data) { Some(AttrData::Str(s)) if s.len() == v.len() => { *s = v; Ok(()) } _ => Err(missing()) })?; }
    match get(m)?.attr(name).map(|a| &a.data) { Some(AttrData::Str(s)) => Ok(s.clone()), _ => Err(missing()) }
}
#[pyfunction] fn mesh_shade(m: &Bound<'_, PyAny>, smooth: bool) -> PyResult<()> { edit(m, |m| { if smooth { xen_mesh::normals::shade_smooth(m) } else { xen_mesh::normals::shade_flat(m) } Ok(()) }) }
#[pyfunction] fn set_sharp_from_angle(m: &Bound<'_, PyAny>, angle: f32) -> PyResult<()> { work(m, move |m| xen_mesh::normals::set_sharp_from_angle(m, angle)) }
#[pyfunction] fn shade_smooth_by_angle(m: &Bound<'_, PyAny>, angle: f32, keep_sharp: bool) -> PyResult<()> { work(m, move |m| xen_mesh::normals::shade_smooth_by_angle(m, angle, keep_sharp)) }
#[pyfunction] fn set_custom_normals(m: &Bound<'_, PyAny>, normals: &Bound<'_, PyAny>, per_vertex: bool) -> PyResult<()> {
    let n = to_v3(&take_f32(normals)?); work(m, move |m| if per_vertex { xen_mesh::normals::set_custom_from_vertices(m, &n) } else { xen_mesh::normals::set_custom_normals(m, &n) })
}
#[pyfunction] fn calc_tangents(m: &Bound<'_, PyAny>, uvmap: String) -> PyResult<()> {
    work(m, move |m| {
        let uv = if uvmap.is_empty() { m.uv_maps.get(m.active_uv).cloned().ok_or_else(|| XenError::invalid("tangents need a UV map, and this mesh has none"))? } else { uvmap };
        let t = xen_mesh::tangent::mikktspace(m, &uv)?;
        m.set_attr("_xen:tangent", Domain::Corner, AttrData::Float3(t.iter().map(|t| Vec3::new(t[0], t[1], t[2])).collect()))?;
        m.set_attr("_xen:bitangent_sign", Domain::Corner, AttrData::Float(t.iter().map(|t| t[3]).collect()))
    })
}
/// Numbers faces so that faces joined over smooth edges share a group. As bits, neighbouring groups get different ones.
#[pyfunction] fn smooth_groups(m: &Bound<'_, PyAny>, bits: bool) -> PyResult<(Vec<i32>, usize)> {
    let m = get(m)?; let n = m.faces_len(); let faces = m.corner_faces(); let sharp = m.bools("sharp_edge", Domain::Edge); let flat = m.bools("sharp_face", Domain::Face);
    let mut next: Vec<Vec<(u32, bool)>> = vec![vec![]; n];
    for (e, (c, k)) in m.edge_corners().iter().enumerate() {
        if *k != 2 { continue; }
        let (a, b) = (faces[c[0] as usize], faces[c[1] as usize]); let s = !sharp.is_some_and(|s| s[e]) && !flat.is_some_and(|f| f[a as usize] || f[b as usize]);
        next[a as usize].push((b, s)); next[b as usize].push((a, s));
    }
    let mut g = vec![0i32; n]; let mut groups: Vec<Vec<u32>> = vec![];
    for f in 0..n {
        if g[f] != 0 || flat.is_some_and(|x| x[f]) { continue; }
        let id = groups.len() as i32 + 1; g[f] = id; let mut stack = vec![f as u32]; let mut all = vec![];
        while let Some(x) = stack.pop() { all.push(x); for &(y, s) in &next[x as usize] { if s && g[y as usize] == 0 { g[y as usize] = id; stack.push(y); } } }
        groups.push(all);
    }
    if !bits { return Ok((g, groups.len())); }
    let mut used = vec![0u32; groups.len()]; let mut all = 0u32;
    for i in 0..groups.len() {
        let mut near = 0u32; for &f in &groups[i] { for &(y, _) in &next[f as usize] { let o = g[y as usize] as usize; if o != 0 && o != i + 1 { near |= used[o - 1]; } } }
        used[i] = 1 << (!near).trailing_zeros().min(31); all |= used[i];
    }
    for x in &mut g { if *x != 0 { *x = used[*x as usize - 1] as i32; } }
    Ok((g, all.count_ones() as usize))
}
/// Splits along sharp edges and round flat faces.
#[pyfunction] fn split_faces(m: &Bound<'_, PyAny>) -> PyResult<()> {
    work(m, |m| {
        let faces = m.corner_faces(); let flat = m.bools("sharp_face", Domain::Face); let sharp = m.bools("sharp_edge", Domain::Edge);
        let e: Vec<u32> = m.edge_corners().iter().enumerate().filter(|(i, (c, k))| *k == 2 && (sharp.is_some_and(|s| s[*i]) || flat.is_some_and(|f| c.iter().any(|c| f[faces[*c as usize] as usize])))).map(|x| x.0 as u32).collect();
        xen_mesh::ops::split_edges(m, &e)
    })
}
/// A new UV map as Blender makes it: every triangle and quad fills the unit square, larger faces a circle.
#[pyfunction] fn default_uv(m: &Bound<'_, PyAny>, name: &str) -> PyResult<()> {
    edit(m, |m| {
        let mut uv = Vec::with_capacity(m.corners_len());
        for f in m.iter_faces() { match f.len() { 3 => uv.extend([Vec2::ZERO, Vec2::X, Vec2::ONE]), 4 => uv.extend([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]), n => uv.extend((0..n).map(|i| { let a = std::f32::consts::TAU * i as f32 / n as f32; Vec2::new(0.5 * a.sin() + 0.5, 0.5 * a.cos() + 0.5) })) } }
        m.set_uv(name, uv).map_err(err)
    })
}
/// Drops what makes a mesh invalid: faces with missing or repeated vertices, doubled faces, bad edges, non-finite positions.
#[pyfunction] fn mesh_repair(m: &Bound<'_, PyAny>) -> PyResult<()> {
    work(m, |m| {
        if !m.face_offsets.windows(2).all(|w| w[0] <= w[1]) || m.face_offsets.last().is_some_and(|l| *l as usize != m.corner_vert.len()) { return Err(XenError::invalid("the polygons' loop ranges overlap or do not cover the loops; build the mesh again with from_pydata")); }
        for p in &mut m.positions { if !p.is_finite() { *p = Vec3::ZERO; } }
        let n = m.verts_len() as u32; let mut seen = HashSet::new();
        let keep: Vec<u32> = (0..m.faces_len()).filter(|&f| { let mut s = m.face_verts(f).to_vec(); s.sort_unstable(); s.len() > 2 && s.windows(2).all(|w| w[0] != w[1]) && s.iter().all(|x| *x < n) && seen.insert(s) }).map(|f| f as u32).collect();
        if keep.len() < m.faces_len() {
            let corners: Vec<u32> = keep.iter().flat_map(|&f| m.face(f as usize)).map(|c| c as u32).collect(); let mut off = vec![0u32]; let mut end = 0;
            for &f in &keep { end += m.face(f as usize).len() as u32; off.push(end); }
            m.corner_vert = corners.iter().map(|&c| m.corner_vert[c as usize]).collect(); m.corner_edge = vec![0; corners.len()]; m.face_offsets = off;
            for a in m.attributes.values_mut() { match a.domain { Domain::Face => a.data = a.data.gather(&keep), Domain::Corner => a.data = a.data.gather(&corners), _ => {} } }
        }
        m.rebuild_edges(); m.validate()
    })
}

// ---- node sockets made from the user's items ----
fn with_node<T>(t: &Bound<'_, Struct>, node: &str, f: impl FnOnce(&mut Node, &mut Vec<Link>) -> T) -> PyResult<T> {
    let s = t.get(); let mut st = s.doc.get().write(); s.check(&st)?; let t = tree_mut(&mut st.doc, s.id).ok_or_else(|| PyTypeError::new_err("this datablock has no node tree"))?;
    Ok(f(t.nodes.get_mut(node).ok_or_else(|| PyReferenceError::new_err("the node has been removed"))?, &mut t.links))
}
#[pyfunction] fn node_add_socket(t: &Bound<'_, Struct>, node: &str, name: &str, kind: &str, input: bool, output: bool, default: &Bound<'_, PyAny>) -> PyResult<()> {
    let d = from_py(default)?;
    with_node(t, node, |n, _| {
        let used = |id: &str| n.inputs.iter().chain(&n.outputs).any(|s| s.identifier == id); let mut i = 0; while used(&format!("Item_{i}")) { i += 1; }
        let s = Socket { name: name.into(), identifier: format!("Item_{i}"), kind: kind.into(), default: d, hide_value: false };
        for (on, v) in [(input, &mut n.inputs), (output, &mut n.outputs)] { if on { let at = v.iter().position(|s| s.kind == "CUSTOM").unwrap_or(v.len()); v.insert(at, s.clone()); } }
    })
}
#[pyfunction] fn node_clear_sockets(t: &Bound<'_, Struct>, node: &str, keep: Vec<String>) -> PyResult<()> {
    with_node(t, node, |n, links| {
        let stays = |v: &[Socket], i: usize| v.get(i).is_some_and(|s| keep.contains(&s.kind));
        links.retain(|l| !(l.to_node == node && !stays(&n.inputs, l.to_socket)) && !(l.from_node == node && !stays(&n.outputs, l.from_socket)));
        n.inputs.retain(|s| keep.contains(&s.kind)); n.outputs.retain(|s| keep.contains(&s.kind));
    })
}

/// Gives a node exactly these (name, kind) outputs; links stay with those of the same name.
#[pyfunction] fn node_set_outputs(t: &Bound<'_, Struct>, node: &str, rows: Vec<(String, String)>) -> PyResult<()> {
    with_node(t, node, |n, links| {
        let old = std::mem::take(&mut n.outputs); links.retain_mut(|l| l.from_node != node || match old.get(l.from_socket).and_then(|o| rows.iter().position(|r| r.0 == o.name)) { Some(i) => { l.from_socket = i; true } None => false });
        n.outputs = rows.into_iter().map(|(name, kind)| Socket { identifier: name.clone(), default: match kind.as_str() { "RGBA" => PropValue::Floats(vec![0.0, 0.0, 0.0, 1.0]), "VECTOR" => PropValue::Floats(vec![0.0; 3]), _ => PropValue::Float(0.0) }, name, kind, hide_value: false }).collect();
    })
}
#[pyfunction] fn node_remove_input(t: &Bound<'_, Struct>, node: &str, i: usize) -> PyResult<()> { with_node(t, node, |n, links| if i < n.inputs.len() { n.inputs.remove(i); links.retain_mut(|l| { if l.to_node != node || l.to_socket < i { return true; } let stays = l.to_socket != i; l.to_socket = l.to_socket.saturating_sub(1); stays }); }) }

// ---- images ----
fn image_id(h: i64) -> PyResult<Id<Image>> { match data_ref(h)? { DataRef::Image(i) => Ok(i), _ => Err(PyTypeError::new_err("expected an image")) } }
fn gone() -> PyErr { PyReferenceError::new_err("the image has been removed") }
pub fn image<T>(d: &Bound<'_, Doc>, h: i64, f: impl FnOnce(&mut Image) -> PyResult<T>) -> PyResult<T> { f(d.get().write().doc.images.get_mut(image_id(h)?).ok_or_else(gone)?) }
/// A loaded copy to work on without the lock (pixels are shared).
fn image_copy(d: &Bound<'_, Doc>, h: i64) -> PyResult<Image> { image_load(d, h)?; d.get().read().doc.images.get(image_id(h)?).cloned().ok_or_else(gone) }
fn to_bytes(v: &[f32]) -> Pixels { Pixels::U8(Arc::new(v.par_iter().with_min_len(1 << 16).map(|x| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect())) }
/// Reads the file; returns the colour space it names, None when the pixels were there already.
#[pyfunction] pub fn image_load(d: &Bound<'_, Doc>, h: i64) -> PyResult<Option<String>> {
    let i = image_id(h)?;
    let (im, path) = { let st = d.get().read(); let im = st.doc.images.get(i).ok_or_else(gone)?; if im.pixels.is_some() { return Ok(None); } (im.clone(), st.doc.abspath(&im.filepath)) };
    let new = d.py().detach(|| match &im.packed {
        Some(b) => xen_io::image::load_bytes(if im.filepath.is_empty() { &im.name } else { &im.filepath }, b),
        None if !im.filepath.is_empty() => xen_io::image::load(&path),
        None => Err(XenError::invalid(format!("image '{}' has neither pixels, packed data nor a file path", im.name))),
    }).map_err(err)?;
    let space = new.colorspace.clone(); image(d, h, |i| { i.width = new.width; i.height = new.height; i.file_channels = new.file_channels; i.pixels = new.pixels; Ok(Some(space)) })
}
/// Reads the files of every picture that is not in memory yet, all at once: the renderers want pixels. One that cannot be read is named; it only matters if something shows it.
pub fn load_images(d: &Bound<'_, Doc>) {
    let missing: Vec<_> = { let st = d.get().read(); st.doc.images.iter().filter(|(_, i)| i.pixels.is_none() && (i.packed.is_some() || !i.filepath.is_empty())).map(|(id, i)| (id, i.clone(), st.doc.abspath(&i.filepath))).collect() };
    if missing.is_empty() { return; }
    let done: Vec<_> = d.py().detach(|| missing.into_par_iter().map(|(id, i, path)| { let r = match &i.packed { Some(b) => xen_io::image::load_bytes(if i.filepath.is_empty() { &i.name } else { &i.filepath }, b), None => xen_io::image::load(&path) }; (id, i.name, r) }).collect());
    let mut st = d.get().write();
    for (id, name, r) in done { match r { Err(e) => eprintln!("xen3d: picture '{name}': {e}"), Ok(new) => if let Some(i) = st.doc.images.get_mut(id) { i.width = new.width; i.height = new.height; i.file_channels = new.file_channels; i.pixels = new.pixels; } } }
}
#[pyfunction] fn image_unload(d: &Bound<'_, Doc>, h: i64) -> PyResult<()> { image(d, h, |i| { if !i.filepath.is_empty() || i.packed.is_some() { i.pixels = None; } Ok(()) }) }
#[pyfunction] fn image_fill(d: &Bound<'_, Doc>, h: i64, c: [f32; 4]) -> PyResult<()> { image(d, h, |i| { let float = matches!(i.pixels, Some(Pixels::F32(_))); i.pixels = Image::generated("", i.width, i.height, c, float).pixels; Ok(()) }) }
#[pyfunction] fn image_pixels<'p>(d: &Bound<'p, Doc>, h: i64) -> PyResult<Bound<'p, PyAny>> {
    let i = image_copy(d, h)?;
    let v: Vec<f32> = d.py().detach(|| match &i.pixels { Some(Pixels::F32(v)) => v.to_vec(), Some(Pixels::U8(v)) => v.par_iter().with_min_len(1 << 16).map(|x| *x as f32 / 255.0).collect(), None => vec![] });
    Ok(v.into_pyarray(d.py()).into_any())
}
#[pyfunction] fn image_set_pixels(d: &Bound<'_, Doc>, h: i64, v: &Bound<'_, PyAny>) -> PyResult<()> {
    let v = take_f32(v)?;
    image(d, h, |i| {
        if v.len() != i.width as usize * i.height as usize * 4 { return Err(PyTypeError::new_err(format!("{} values for {} x {} x 4", v.len(), i.width, i.height))); }
        i.pixels = Some(if matches!(i.pixels, Some(Pixels::U8(_))) { to_bytes(&v) } else { Pixels::F32(Arc::new(v)) }); Ok(())
    })
}
#[pyfunction] fn image_save(d: &Bound<'_, Doc>, h: i64, path: &str, format: &str, quality: u8) -> PyResult<()> { let i = image_copy(d, h)?; d.py().detach(|| xen_io::image::save(&i, path, &xen_io::image::SaveOptions { format: format.into(), quality, color_depth: if matches!(i.pixels, Some(Pixels::F32(_))) && matches!(format, "PNG" | "TIFF") { 16 } else { 0 }, ..Default::default() })).map_err(err) }
/// Through the scene's view transform, as Blender's `save_render`.
#[pyfunction] fn image_save_render(d: &Bound<'_, Doc>, h: i64, path: &str, format: &str, mode: &str, depth: &str, quality: u8) -> PyResult<()> {
    use xen_io::image::srgb_to_linear as lin;
    let mut i = image_copy(d, h)?; let view = d.get().read().doc.scene.settings.get("ColorManagedViewSettings").cloned().unwrap_or_default();
    let opt = xen_io::image::SaveOptions { format: format.into(), color_mode: mode.into(), color_depth: depth.parse().unwrap_or(0), quality, ..Default::default() };
    d.py().detach(|| -> Result<()> {
        if !matches!(format, "HDR" | "OPEN_EXR" | "OPEN_EXR_MULTILAYER") {
            let srgb = i.colorspace == "sRGB"; let w = i.width;
            let px: Vec<[f32; 4]> = (0..w * i.height).into_par_iter().map(|k| { let c = i.pixel(k % w, k / w); if srgb { [lin(c[0]), lin(c[1]), lin(c[2]), c[3]] } else { c } }).collect();
            let f = xen_render::Frame { width: w, height: i.height, passes: [(xen_render::Pass::Combined, px)].into_iter().collect(), stats: Default::default(), guides: None };
            i.pixels = Some(Pixels::U8(Arc::new(xen_render::to_display(&f, &view, 0.0)?.into_iter().flatten().collect()))); i.colorspace = "sRGB".into();
        }
        xen_io::image::save(&i, path, &opt)
    }).map_err(err)
}
#[pyfunction]
#[pyo3(signature = (d, h, data=None))]
fn image_pack(d: &Bound<'_, Doc>, h: i64, data: Option<Vec<u8>>) -> PyResult<()> {
    let bytes = if let Some(b) = data { b } else {
        let (path, on_disk) = { let st = d.get().read(); let i = st.doc.images.get(image_id(h)?).ok_or_else(gone)?; (st.doc.abspath(&i.filepath), i.source == "FILE" && !i.filepath.is_empty() && i.pixels.is_none()) };
        if on_disk { std::fs::read(&path).map_err(|e| err(XenError::file(&path, e)))? } else {
            let i = image_copy(d, h)?; let f = if matches!(i.pixels, Some(Pixels::F32(_))) { "OPEN_EXR" } else { "PNG" };
            d.py().detach(|| xen_io::image::encode(&i, f, &xen_io::image::SaveOptions { color_mode: "RGBA".into(), color_depth: if f == "PNG" { 8 } else { 32 }, ..Default::default() })).map_err(err)?
        }
    };
    image(d, h, |i| { i.packed = Some(Arc::new(bytes)); Ok(()) })
}
#[pyfunction] fn image_packed<'p>(d: &Bound<'p, Doc>, h: i64) -> PyResult<Option<Bound<'p, PyBytes>>> { Ok(d.get().read().doc.images.get(image_id(h)?).ok_or_else(gone)?.packed.as_ref().map(|b| PyBytes::new(d.py(), b))) }
#[pyfunction] fn image_unpack(d: &Bound<'_, Doc>, h: i64) -> PyResult<()> { image(d, h, |i| { i.packed = None; Ok(()) }) }
/// Which source pixels, with weights, make each of `m` pixels: area average when shrinking, bilinear when growing.
fn taps(n: u32, m: u32) -> Vec<Vec<(u32, f32)>> {
    let s = n as f32 / m as f32;
    (0..m).map(|k| if s > 1.0 {
        let (a, b) = (k as f32 * s, (k + 1) as f32 * s); (a as u32..(b.ceil() as u32).min(n)).map(|j| (j, ((b.min(j as f32 + 1.0) - a.max(j as f32)) / s).max(0.0))).collect()
    } else { let x = ((k as f32 + 0.5) * s - 0.5).clamp(0.0, n as f32 - 1.0); let j = x as u32; let t = x - j as f32; vec![(j, 1.0 - t), ((j + 1).min(n - 1), t)] }).collect()
}
#[pyfunction] fn image_scale(d: &Bound<'_, Doc>, h: i64, width: u32, height: u32) -> PyResult<()> {
    if width == 0 || height == 0 { return Err(PyValueError::new_err("an image must be at least 1 x 1")); } let i = image_copy(d, h)?;
    let out: Vec<f32> = d.py().detach(|| {
        let (ax, ay) = (taps(i.width, width), taps(i.height, height));
        ay.par_iter().flat_map_iter(|ys| { let mut row = Vec::with_capacity(ax.len() * 4); for xs in &ax { let mut c = [0.0f32; 4]; for &(y, q) in ys { for &(x, p) in xs { let v = i.pixel(x, y); for k in 0..4 { c[k] += v[k] * p * q; } } } row.extend(c); } row }).collect()
    });
    image(d, h, |i| { let bytes = matches!(i.pixels, Some(Pixels::U8(_))); i.width = width; i.height = height; i.pixels = Some(if bytes { to_bytes(&out) } else { Pixels::F32(Arc::new(out)) }); Ok(()) })
}

// ---- hair arrays ----
/// Positions (flat xyz) and radii of all points of a curve.
#[pyfunction] #[allow(clippy::type_complexity)] fn curves_read<'p>(c: &Bound<'p, Struct>) -> PyResult<(Bound<'p, PyAny>, Bound<'p, PyAny>)> {
    let py = c.py(); let s = c.get(); let st = s.doc.get().read(); s.check(&st)?; let Some(DataRef::Curve(i)) = s.id else { return Err(PyTypeError::new_err("expected a curve")) };
    let c = st.doc.curves.get(i).ok_or_else(|| PyReferenceError::new_err("the curve has been removed"))?; let (mut p, mut r) = (vec![], vec![]);
    for x in c.splines.iter().flat_map(|s| &s.points) { p.extend(x.co.to_array()); r.push(x.radius); }
    Ok((p.into_pyarray(py).into_any(), r.into_pyarray(py).into_any()))
}

// ---- evaluation ----
/// What went well but deserves a look (a clamped bevel, an uncertain boolean) becomes a Python warning.
pub fn warn(py: Python<'_>, notes: &[String]) -> PyResult<()> {
    for n in notes { PyErr::warn(py, &py.get_type::<pyo3::exceptions::PyRuntimeWarning>(), &std::ffi::CString::new(n.replace('\0', " ")).unwrap_or_default(), 2)?; } Ok(())
}
fn object<T: Send>(d: &Bound<'_, Doc>, h: i64, f: impl FnOnce(&Document, Id<Object>) -> Result<T> + Send) -> PyResult<T> { let id = object_id(h)?; let doc = d.get().read().doc.clone(); d.py().detach(move || f(&doc, id)).map_err(err) }
/// One object as a new mesh with shape keys and modifiers.
#[pyfunction]
#[pyo3(signature = (d, h, render=false))]
fn eval_mesh(d: &Bound<'_, Doc>, h: i64, render: bool) -> PyResult<MeshData> {
    let (m, r) = object(d, h, |doc, id| xen_eval::evaluate_object_noted(doc, id, &xen_eval::EvalOptions { frame: doc.scene.frame, render }).map(|(i, r)| (i.mesh, r)))?; warn(d.py(), &r.problems)?; Ok(MeshData { m: std::sync::Mutex::new(m) })
}
/// Bakes a modifier into the object's mesh and removes it.
#[pyfunction] fn apply_modifier(d: &Bound<'_, Doc>, h: i64, name: &str) -> PyResult<()> {
    let id = object_id(h)?; let mut doc = d.get().read().doc.clone(); let (doc, r) = d.py().detach(|| xen_eval::apply_modifier_noted(&mut doc, id, name).map(|r| (doc, r))).map_err(err)?; d.get().write().doc = doc; warn(d.py(), &r.problems)
}
/// What binding a modifier has to look at: the target, evaluated, seen from the object.
struct BindCtx<'a> { doc: &'a Document, own: Mat4, frame: f32 }
impl xen_modify::ModCtx for BindCtx<'_> {
    fn object_mesh(&self, id: Id<Object>) -> Result<(Arc<Mesh>, Mat4)> { let i = xen_eval::evaluate_object(self.doc, id, &xen_eval::EvalOptions { frame: self.frame, render: false })?; Ok((i.mesh, self.own.inverse() * self.object_matrix(id))) }
    fn render(&self) -> bool { false }
    fn object_matrix(&self, id: Id<Object>) -> Mat4 { xen_eval::world_matrix(self.doc, id, self.frame).unwrap_or(Mat4::IDENTITY) }
    fn own_matrix(&self) -> Mat4 { self.own }
}
/// Binds a SURFACE_DEFORM or CORRECTIVE_SMOOTH modifier to the shapes as they are now.
#[pyfunction] fn bind_modifier(d: &Bound<'_, Doc>, h: i64, name: &str) -> PyResult<()> {
    let id = object_id(h)?; let doc = d.get().read().doc.clone();
    let done = d.py().detach(|| -> Result<Modifier> {
        let frame = doc.scene.frame; let mut before = doc.clone(); let o = before.objects.get_mut(id).ok_or_else(|| XenError::not_found("object"))?;
        let at = o.modifiers.iter().position(|m| m.name == name).ok_or_else(|| XenError::not_found(format!("modifier '{name}'")))?; let mut m = o.modifiers[at].clone(); o.modifiers.truncate(at);
        let mesh = xen_eval::evaluate_object(&before, id, &xen_eval::EvalOptions { frame, render: false })?.mesh; xen_modify::bind(&mesh, &mut m, &BindCtx { doc: &doc, own: xen_eval::world_matrix(&doc, id, frame)?, frame })?; Ok(m)
    }).map_err(err)?;
    let mut st = d.get().write(); if let Some(m) = st.doc.objects.get_mut(id).and_then(|o| o.modifiers.iter_mut().find(|m| m.name == name)) { *m = done; } Ok(())
}
/// Gives an object of an evaluated copy a mesh of its own.
#[pyfunction] fn adopt_mesh(d: &Bound<'_, Doc>, h: i64, m: &Bound<'_, PyAny>) -> PyResult<()> {
    let id = object_id(h)?; let mesh = Arc::unwrap_or_clone(get(m)?); let mut st = d.get().write(); let i = st.doc.add_mesh(mesh); st.doc.objects.get_mut(id).ok_or_else(|| PyReferenceError::new_err("the object has been removed"))?.data = ObjectData::Mesh(i); Ok(())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } }
    f!(mesh_stamp attr_strings mesh_shade set_sharp_from_angle shade_smooth_by_angle set_custom_normals calc_tangents smooth_groups split_faces default_uv mesh_repair node_add_socket node_clear_sockets node_set_outputs node_remove_input
        image_load image_unload image_fill image_pixels image_set_pixels image_save image_save_render image_pack image_packed image_unpack image_scale curves_read eval_mesh bind_modifier apply_modifier adopt_mesh);
    Ok(())
}
