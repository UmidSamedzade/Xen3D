//! The operators of crate `xen-edit` by the names that `bmesh.ops` gives them.
use crate::{doc::err, edit::{Args, Run}, mesh::*};
use pyo3::{exceptions::*, prelude::*, types::*};
use xen_core::*;
use xen_edit::{fill, loft, misc, region, ring, shape, topo};
use xen_mesh::ops::*;

/// None: not one of them.
#[allow(clippy::type_complexity)]
pub fn plan(name: &str, kw: &Bound<'_, PyDict>, g: &Geom, all: bool) -> PyResult<Option<Run>> {
    let a = Args(kw); let g = g.clone(); let Geom { verts: v, edges: e, faces: f } = g.clone(); let num = |k: &str, d: f32| a.get(k, d); let int = |k: &str, d: i32| a.get(k, d);
    let lock = || -> PyResult<[bool; 3]> { Ok([a.on("lock_x")?, a.on("lock_y")?, a.on("lock_z")?]) }; let axes = |p: &str| -> PyResult<[bool; 3]> { Ok([a.on(&format!("{p}x"))?, a.on(&format!("{p}y"))?, a.on(&format!("{p}z"))?]) }; let done = |r: Result<()>| r.map(|_| (Geom::default(), 0)); let with = |r: Result<Geom>| r.map(|g| (g, 0)); let live = |x: Box<dyn FnOnce(&mut xen_edit::live::Live) -> Result<Geom> + Send>| -> Run { Box::new(move |m| topo::run(m, x).map(|g| (g, 0))) };
    let no = |what: &str| err(XenError::unsupported(format!("{name} with {what}")));
    Ok(Some(match name {
        "rotate_edges" => { let c = a.on("use_ccw")?; live(Box::new(move |l| topo::rotate_edges(l, &e, c))) } "connect_verts_concave" => live(Box::new(move |l| topo::connect_concave(l, &f))), "connect_verts_nonplanar" => { let x = num("angle_limit", 0.0)? as f64; live(Box::new(move |l| topo::connect_nonplanar(l, &f, x))) }
        "unsubdivide" => { let n = int("iterations", 1)?.max(0) as u32; live(Box::new(move |l| topo::unsubdivide(l, &v, n).map(|_| Geom::default()))) }
        "connect_path" | "connect_vert_pair" => { if name != "connect_path" && v.len() != 2 { return Err(PyValueError::new_err("connect_vert_pair needs two vertices")); } live(Box::new(move |l| { let mut o = Geom::default(); for w in v.windows(2) { match region::connect_path(l, w[0], w[1]) { Some(e) => o.edges.extend(e), None => return Err(XenError::invalid("no way over the surface joins the vertices")) } } o.verts = o.edges.iter().flat_map(|&e| l.ends[e as usize]).collect(); o.verts.sort_unstable(); o.verts.dedup(); Ok(o) })) }
        "extrude_region" => { let o = ExtrudeOptions { keep_orig: a.on("use_keep_orig")?, flip_normals: a.on("use_normal_flip")? }; Box::new(move |m| with(region::extrude_region(m, &g, &o))) }
        "bisect" | "bisect_plane" if !all || name == "bisect" => { let (p, n, i, o, d, fl) = (a.vec3("plane_co", Vec3::ZERO)?, a.vec3("plane_no", Vec3::Z)?, a.on("clear_inner")?, a.on("clear_outer")?, num("dist", 0.0)?, a.on("use_fill")?); Box::new(move |m| { let mut r = region::bisect(m, &g, p, n, i, o, d)?; if fl && !r.edges.is_empty() { let e = r.edges.clone(); r.faces = edge_loop_fill(m, &e)?; } Ok((r, 0)) }) }
        "split_verts" => live(Box::new(move |l| Ok(region::split_verts(l, &v)))), "dissolve_verts" => { let (x, t) = (a.on("use_face_split")?, a.on("use_boundary_tear")?); Box::new(move |m| done(region::dissolve_verts(m, &v, x, t))) }
        "dissolve_edges" => { let (u, x, t, q) = (a.on("use_verts")?, a.on("use_face_split")?, num("angle_threshold", std::f32::consts::PI)?, a.on("use_preserve_quads")?); Box::new(move |m| with(region::dissolve_edges(m, &e, u, x, t, q))) }
        "smooth_vert" => { let (k, x, n) = (num("factor", 0.0)?, axes("use_axis_")?, int("repeat", 1)?.max(0) as u32); Box::new(move |m| done(shape::smooth_vert(m, &v, k, x, n))) } "planar_faces" => { let (n, k) = (int("iterations", 1)?.max(0) as u32, num("factor", 0.0)?); Box::new(move |m| done(shape::planar_faces(m, &f, k, n))) }
        "smooth_laplacian_vert" => { let mut p = Modifier::new("smooth", "LAPLACIANSMOOTH").map_err(err)?.props; for (k, x) in [("lambda_factor", num("lambda_factor", 0.0)?), ("lambda_border", num("lambda_border", 0.0)?)] { p.set(k, x as f64).map_err(err)?; } let x = axes("use_")?; for (k, b) in [("use_x", x[0]), ("use_y", x[1]), ("use_z", x[2]), ("use_volume_preserve", a.on("preserve_volume")?), ("use_normalized", false)] { p.set(k, b).map_err(err)?; } p.set("iterations", 1i64).map_err(err)?; Box::new(move |m| { let mut on = xen_mesh::edit::flags(m.verts_len(), &v, "vertex")?; let whole = on.clone(); for e in &m.edges { for (a, b) in [(e[0], e[1]), (e[1], e[0])] { if !whole[b as usize] { on[a as usize] = false; } } } // as in Blender, one beside what is not chosen stays
            let n = xen_modify::deform::laplacian(m, &p)?; for v in v.into_iter().filter(|&v| on[v as usize]) { m.positions[v as usize] = n.positions[v as usize]; } Ok((Geom::default(), 0)) }) }
        "flatten" => { let (k, l, n) = (num("factor", 0.0)?, lock()?, match a.text("method", "BEST_FIT")?.as_str() { "VIEW" => Some(a.vec3("view_normal", Vec3::Z)?), _ => None }); Box::new(move |m| done(shape::flatten(m, &g, k, n, l))) }
        "circularize" => { for k in ["mirror_x", "mirror_y", "mirror_z"] { if a.on(k)? { return Err(no(k)); } } let o = shape::Circle { factor: num("factor", 0.0)?, radius: num("custom_radius", 0.0)?, angle: num("angle", 0.0)?, contract: a.text("fit_method", "LEAST_SQUARE")? == "CONTRACT", flatten: num("flatten", 0.0)?, regular: a.on("regular")?, lock: lock()? }; Box::new(move |m| done(shape::circularize(m, &g, &o))) }
        "space_edge_loops_evenly" => { let (k, c, l) = (num("factor", 0.0)?, a.text("interpolation", "CUBIC")? == "CUBIC", lock()?); Box::new(move |m| done(shape::space_evenly(m, &g, c, k, l))) }
        "subdivide_edgering" => {
            let n = int("cuts", 0)?.max(0) as u32; let o = loft::Loft { route: match a.text("interp_mode", "LINEAR")?.as_str() { "PATH" => loft::Route::Path, "SURFACE" => loft::Route::Surface, _ => loft::Route::Linear }, smooth: num("smooth", 0.0)? as f64, bulge: num("profile_shape_factor", 0.0)? as f64, falloff: Falloff::from_name(&a.text("profile_shape", "SMOOTH")?).unwrap_or_default() };
            live(Box::new(move |l| Ok(ring::cut_ring(l, &e, n, (o.route != loft::Route::Linear || o.bulge != 0.0).then_some(&o)))))
        }
        "offset_edgeloops" => { let c = a.on("use_cap_endpoint")?; live(Box::new(move |l| Ok(Geom::edges(ring::offset_loops(l, &e, c))))) }
        "grid_fill" | "grid_fill_span" => { let (s, o, p) = (kw.get_item("span")?.map(|x| x.extract::<u32>()).transpose()?, int("offset", 0)?, a.on("use_interp_simple")?); let act = kw.get_item("active")?.filter(|x| !x.is_none()).map(|x| x.extract::<u32>()).transpose()?; live(Box::new(move |l| ring::grid_fill(l, &e, act, s, o, p))) }
        "contextual_create" => Box::new(move |m| with(fill::contextual_create(m, &g))), "edgenet_fill" => { let n = int("sides", 0)?.max(0) as u32; Box::new(move |m| with(fill::edgenet_fill(m, &e, n))) } "edgenet_prepare" => Box::new(move |m| with(fill::edgenet_prepare(m, &e))),
        "triangle_fill" => { let b = a.on("use_beauty")?; let n = kw.get_item("normal")?.map(|_| a.vec3("normal", Vec3::ZERO)).transpose()?; let d = a.on("use_dissolve")?; Box::new(move |m| { let r = fill::triangle_fill(m, &e, b, n)?; if d && !r.edges.is_empty() { let n = r.edges.clone(); dissolve_edges(m, &n, false)?; return Ok((Geom::default(), 0)); } Ok((r, 0)) }) }
        "beautify" | "beautify_fill" => { let (x, k) = (num("angle_limit", std::f32::consts::PI)? as f64, a.text("method", "AREA")? == "ANGLE"); let pick = (name == "beautify_fill").then_some(e); Box::new(move |m| with(fill::beautify(m, &f, pick.as_deref(), x, k))) }
        "flip_quad_tessellation" => live(Box::new(move |l| { for f in f { let mut r: Vec<(u32, u32)> = l.faces[f as usize].iter().map(|c| (c.v, c.from)).collect(); if r.len() == 4 { r.rotate_left(1); l.reface(f, &r); } } Ok(Geom::default()) })),
        "remove_doubles" if a.on("centroid")? => { let d = num("dist", 0.0)?; Box::new(move |m| { let t = find_doubles(m, Some(&v), d); let n = to_mean(m, &t); weld(m, &t)?; Ok((Geom::default(), n)) }) }
        "edge_slide" => { let (x, s) = (num("value", 0.0)? as f64, a.on("single_side")?); live(Box::new(move |l| { ring::edge_slide(l, &e, x, s); Ok(Geom::default()) })) }
        "wireframe" => {
            let mut p = Modifier::new("wire", "WIREFRAME").map_err(err)?.props; for (k, x) in [("thickness", num("thickness", 0.0)?), ("offset", num("offset", 0.0)?), ("crease_weight", num("crease_weight", 0.0)?)] { p.set(k, x as f64).map_err(err)?; } for k in ["use_boundary", "use_even_offset", "use_relative_offset", "use_crease"] { p.set(k, a.on(k)?).map_err(err)?; } p.set("use_replace", true).map_err(err)?; p.set("material_offset", int("material_offset", 0)? as i64).map_err(err)?; let gone = a.on("use_replace")?;
            Box::new(move |m| { let on = xen_mesh::edit::flags(m.faces_len(), &f, "face")?; let mut part = m.clone(); let rest: Vec<u32> = (0..on.len() as u32).filter(|&i| !on[i as usize]).collect(); delete(&mut part, &Geom::faces(rest), DeleteContext::Faces)?; let wire: Vec<u32> = { let ec = part.edge_corners(); (0..part.edges_len() as u32).filter(|&e| ec[e as usize].1 == 0).collect() }; if !wire.is_empty() { delete(&mut part, &Geom::edges(wire), DeleteContext::Edges)?; }
                let frame = xen_modify::shell::wireframe(&part, &p)?; if gone { delete(m, &Geom::faces(f), DeleteContext::Faces)?; } let n = m.faces_len() as u32; m.append(&frame); Ok((Geom::faces((n..m.faces_len() as u32).collect::<Vec<_>>()), 0)) })
        }
        "solidify" => { let t = num("thickness", 0.0)?; Box::new(move |m| {
            let on = xen_mesh::edit::flags(m.faces_len(), &f, "face")?; let mut n = vec![DVec3::ZERO; m.verts_len()]; let mut mark = vec![false; n.len()]; let mut part = m.clone(); let rest: Vec<u32> = (0..on.len() as u32).filter(|&i| !on[i as usize]).collect(); if !rest.is_empty() { delete(&mut part, &Geom::faces(rest), DeleteContext::FacesOnly)?; } for (i, x) in part.vertex_normals().iter().enumerate() { n[i] = x.as_dvec3(); } for (i, o) in on.iter().enumerate() { if *o { for v in m.face_verts(i) { mark[*v as usize] = true; } } } let s = misc::shell_factors(&part, Mat4::IDENTITY, None);
            let top: Vec<Vec3> = (0..n.len()).filter(|&v| mark[v]).map(|v| (m.positions[v].as_dvec3() - n[v] * (t as f64 * s[v] as f64)).as_vec3()).collect(); const TURN: &str = ".xen_turn"; m.set_attr(TURN, Domain::Face, AttrData::Bool(on.clone()))?; let r = extrude_face_region(m, &f, &ExtrudeOptions { keep_orig: true, flip_normals: false })?; for (&v, p) in r.verts.iter().zip(top) { m.positions[v as usize] = p; }
            // The faces that were there stay as they were turned; the shell behind them looks the other way.
            let mut turn = match m.attributes.shift_remove(TURN) { Some(Attribute { data: AttrData::Bool(v), .. }) => v, _ => vec![true; m.faces_len()] }; let mut new = vec![false; m.verts_len()]; for &v in &r.verts { new[v as usize] = true; }
            for (i, t) in turn.iter_mut().enumerate() { let f = m.face_verts(i); *t |= f.iter().any(|&v| new[v as usize]) && f.iter().any(|&v| !new[v as usize]); } // the walls
            m.flip_faces(Some(&turn)); Ok((r, 0)) }) }
        "automerge" => { let (d, mean) = (num("dist", 0.0)?, a.on("centroid")?); Box::new(move |m| { let on = xen_mesh::edit::flags(m.verts_len(), &v, "vertex")?; let still: Vec<u32> = (0..on.len() as u32).filter(|&i| !on[i as usize]).collect(); let p: Vec<Vec3> = still.iter().map(|&i| m.positions[i as usize]).collect(); let q: Vec<Vec3> = v.iter().map(|&i| m.positions[i as usize]).collect(); let near = xen_edit::select::nearest(&p, &q, d); let mut t: Vec<u32> = (0..on.len() as u32).collect(); let mut n = 0; let mut rest = vec![]; for (&v, i) in v.iter().zip(near) { if i as i32 != -1 { t[v as usize] = still[i as usize]; n += 1; } else { rest.push(v); } } if !rest.is_empty() { let own = find_doubles(m, Some(&rest), d); for v in rest { if own[v as usize] != v { t[v as usize] = own[v as usize]; n += 1; } } }
        if mean { to_mean(m, &t); } weld(m, &t)?; Ok((Geom::default(), n)) }) }
        _ => return Ok(None),
    }))
}
/// How far out a shell has to go at each vertex to keep its distance from the faces.
#[pyfunction] #[pyo3(signature = (mesh, matrix, on=None))] pub fn shell_factors<'p>(py: Python<'p>, mesh: &Bound<'_, PyAny>, matrix: &Bound<'_, PyAny>, on: Option<&Bound<'_, PyAny>>) -> PyResult<Bound<'p, PyAny>> { use numpy::IntoPyArray; let m = get(mesh)?; let x = mat4(matrix)?; let on = on.map(take_bool).transpose()?; if on.as_ref().is_some_and(|o| o.len() != m.verts_len()) { return Err(PyValueError::new_err("one mark a vertex")); } Ok(misc::shell_factors(&m, x, on.as_deref()).into_pyarray(py).into_any()) }
/// Puts vertices (0), edges (1) or faces (2) in another order: `order[new] = old`.
#[pyfunction] pub fn mesh_reorder(mesh: &Bound<'_, PyAny>, kind: u8, order: &Bound<'_, PyAny>) -> PyResult<()> { let o: Vec<u32> = take_i32(order)?.into_iter().map(|x| x as u32).collect(); edit(mesh, |m| misc::reorder(m, kind, &o).map_err(err)) }
/// Moves nearly mirrored vertices onto mirrored places; returns pairs, on the middle, without a partner.
#[pyfunction] pub fn mesh_symmetry_snap(mesh: &Bound<'_, PyAny>, verts: &Bound<'_, PyAny>, axis: usize, neg: bool, dist: f32, factor: f32, middle: bool) -> PyResult<[usize; 3]> { let v = take_u32(verts)?; edit(mesh, |m| misc::symmetry_snap(m, &v, axis, neg, dist, factor, middle).map_err(err)) }
/// Moves the vertex that each group is welded into to the group's mean. Returns how many vertices go.
fn to_mean(m: &mut Mesh, t: &[u32]) -> usize {
    let mut s = std::collections::HashMap::<u32, (DVec3, u32)>::new(); let mut n = 0; for (i, &r) in t.iter().enumerate() { if r != i as u32 { n += 1; let p = m.positions[r as usize].as_dvec3(); let s = s.entry(r).or_insert((p, 1)); s.0 += m.positions[i].as_dvec3(); s.1 += 1; } }
    for (r, (p, k)) in s { m.positions[r as usize] = (p / k as f64).as_vec3(); } n
}
/// The connected group of each of `n` things joined by `pairs` (flat): the lowest number in it.
#[pyfunction]
pub fn components<'p>(py: Python<'p>, n: usize, pairs: &Bound<'p, PyAny>) -> PyResult<Bound<'p, numpy::PyArray1<u32>>> {
    let p = crate::mesh::take_u32(pairs)?; if p.iter().any(|x| *x as usize >= n) { return Err(PyValueError::new_err("a pair names something past the end")); }
    let mut t: Vec<u32> = (0..n as u32).collect(); for x in p.as_chunks::<2>().0.iter() { union(&mut t, x[0], x[1]); } for i in 0..n as u32 { t[i as usize] = root(&mut t, i); } Ok(numpy::PyArray1::from_vec(py, t))
}
/// A UV layout as RGBA rows from the top: `uv` flat, the corner count of each face, a colour for each.
#[pyfunction]
pub fn uv_layout<'p>(py: Python<'p>, w: usize, h: usize, uv: &Bound<'p, PyAny>, sizes: &Bound<'p, PyAny>, colors: &Bound<'p, PyAny>, opacity: f32) -> PyResult<Bound<'p, PyBytes>> {
    if w.saturating_mul(h) > 1 << 28 { return Err(PyValueError::new_err("the picture is too large")); } let uv: Vec<Vec2> = take_f32(uv)?.as_chunks::<2>().0.iter().map(|p| Vec2::new(p[0], p[1])).collect(); let sizes: Vec<usize> = take_u32(sizes)?.into_iter().map(|x| x as usize).collect(); let c: Vec<[f32; 3]> = take_f32(colors)?.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect();
    if sizes.len() != c.len() || sizes.iter().sum::<usize>() != uv.len() { return Err(PyValueError::new_err("sizes, colours and UVs do not fit together")); } Ok(PyBytes::new(py, &py.detach(|| xen_uv::layout::draw(w, h, &uv, &sizes, &c, opacity))))
}
/// Row starts and members of the groups that `key` puts things in, by counting.
fn groups(key: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let n = key.iter().max().map_or(0, |x| *x as usize + 1); let mut at = vec![0u32; n + 1]; for k in key { at[*k as usize + 1] += 1; } for i in 0..n { at[i + 1] += at[i]; } let mut next = at.clone(); let mut out = vec![0u32; key.len()]; for (i, k) in key.iter().enumerate() { let p = &mut next[*k as usize]; out[*p as usize] = i as u32; *p += 1; } (at, out)
}
/// The lowest corner among those that lie, within `near`, at the same UV of the same vertex.
#[pyfunction]
pub fn uv_spots<'p>(py: Python<'p>, vert: &Bound<'p, PyAny>, uv: &Bound<'p, PyAny>, near: f32) -> PyResult<Bound<'p, numpy::PyArray1<u32>>> {
    let (v, uv) = (take_u32(vert)?, take_f32(uv)?); if uv.len() != 2 * v.len() { return Err(PyValueError::new_err("two numbers a corner are needed")); }
    let mut t: Vec<u32> = (0..v.len() as u32).collect(); let (at, list) = groups(&v); let close = |a: u32, b: u32| { let (a, b) = (2 * a as usize, 2 * b as usize); (uv[a] - uv[b]).abs() < near && (uv[a + 1] - uv[b + 1]).abs() < near };
    // Against one corner of each spot found so far: linear where the spots are few, even at a fan of thousands.
    let mut seen: Vec<u32> = vec![]; for w in at.windows(2) { seen.clear(); for &c in &list[w[0] as usize..w[1] as usize] { match seen.iter().find(|&&s| close(s, c)) { Some(&s) => t[c as usize] = s, None => seen.push(c) } } } Ok(numpy::PyArray1::from_vec(py, t))
}
/// Pairs of corners, following one another, that have the same number, such as those beside one edge. Flat.
#[pyfunction]
pub fn corner_pairs<'p>(py: Python<'p>, key: &Bound<'p, PyAny>) -> PyResult<Bound<'p, numpy::PyArray1<u32>>> { let k = take_u32(key)?; let (at, list) = groups(&k); Ok(numpy::PyArray1::from_vec(py, at.windows(2).flat_map(|w| list[w[0] as usize..w[1] as usize].windows(2).flat_map(|p| [p[0], p[1]])).collect::<Vec<_>>())) }
/// Which rows of `v`, `dim` numbers each (3 or more), lie within `r` of any row of `want`.
#[pyfunction]
pub fn near_any<'p>(py: Python<'p>, dim: usize, v: &Bound<'p, PyAny>, want: &Bound<'p, PyAny>, r: f32) -> PyResult<Bound<'p, numpy::PyArray1<bool>>> {
    use rayon::prelude::*;
    let (v, w) = (take_f32(v)?, take_f32(want)?); if dim < 3 || !v.len().is_multiple_of(dim) || !w.len().is_multiple_of(dim) || !(r > 0.0 && r.is_finite()) { return Err(PyValueError::new_err("rows of `dim` >= 3 numbers and a distance above 0 are needed")); }
    let cell = |p: &[f32]| [0, 1, 2].map(|i| (p[i] / r).floor() as i64); let mut at: std::collections::HashMap<[i64; 3], Vec<u32>> = Default::default(); for (i, p) in w.chunks_exact(dim).enumerate() { at.entry(cell(p)).or_default().push(i as u32); }
    let near = |p: &[f32]| { let c = cell(p); (0..27).any(|k| at.get(&[c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1]).is_some_and(|l| l.iter().any(|&i| p.iter().zip(&w[i as usize * dim..]).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() <= r * r))) };
    Ok(numpy::PyArray1::from_vec(py, py.detach(|| v.par_chunks_exact(dim).map(near).collect())))
}
