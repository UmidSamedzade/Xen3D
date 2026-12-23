//! The compositor's inputs and outputs: rendered layers, images, text, and the pictures it makes.
use crate::doc::{data_ref, err, handle, Doc, Struct};
use numpy::{IntoPyArray, PyArrayMethods, PyReadonlyArray3};
use pyo3::{exceptions::{PyReferenceError, PyTypeError, PyValueError}, prelude::*, types::PyDict};
use rayon::prelude::*;
use std::{collections::HashMap, sync::{Arc, Mutex}};
use xen_comp::{seq::{self, Picture, Place}, Domain, Env, Layer, Pass, Ty, Value, P};
use xen_core::{doc::{ObjectData, Pixels}, glam::Vec3, nodes::Node, value::DataRef, Curve, Document, Id, Image, NodeGroup, PropBag, Result, XenError};

/// Layers rendered for the compositor.
static LAYERS: Mutex<Vec<Layer>> = Mutex::new(vec![]);
fn layers() -> std::sync::MutexGuard<'static, Vec<Layer>> { LAYERS.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn pixels(a: &Bound<'_, PyAny>) -> PyResult<([usize; 2], Vec<P>)> { let a = a.extract::<PyReadonlyArray3<'_, f32>>()?; let s = a.as_array(); let (h, w, c) = s.dim(); if c != 4 { return Err(PyValueError::new_err("a picture is height x width x 4")); } let v: Vec<f32> = s.iter().copied().collect(); Ok(([w, h], v.as_chunks::<4>().0.to_vec())) }
fn picture<'p>(py: Python<'p>, v: &Value) -> PyResult<Bound<'p, PyAny>> { let d = v.dom.unwrap_or(Domain::new(1, 1)); Ok(v.px.iter().flatten().copied().collect::<Vec<f32>>().into_pyarray(py).reshape([d.h, d.w, 4])?.into_any()) }

#[pyfunction] fn comp_clear() { layers().clear(); }
/// Keeps what was just rendered as a layer of a scene; without passes (the raster stand-ins) only the picture itself.
#[pyfunction] fn comp_layer(scene: u32, name: &str, px: &Bound<'_, PyAny>, passes: bool) -> PyResult<()> {
    let (size, px) = pixels(px)?; let mut all = vec![Pass { name: "Combined".into(), channels: "RGBA".into(), px: Arc::new(px) }]; if passes { all.extend(crate::passes::last(size).into_iter().filter(|p| p.name != "Combined")); } let mut l = layers(); l.retain(|l| l.scene != scene || l.name != name); l.push(Layer { scene, name: name.into(), size, passes: all }); Ok(())
}
/// Names and channels of the passes the current view layer will have, in Blender's order.
#[pyfunction] fn comp_passes(d: &Bound<'_, Doc>) -> Vec<(String, String)> { let st = d.get().read(); let (o, _) = xen_render::RenderOptions::default().with_passes(&st.doc); let mut done = std::collections::HashSet::new(); o.passes.iter().filter(|p| done.insert(**p)).map(|p| o.pass_name(*p)).filter(|p| !p.0.is_empty()).collect() }

fn is_exr(b: &[u8]) -> bool { b.starts_with(&[0x76, 0x2f, 0x31, 0x01]) }
fn bytes(doc: &Document, i: &Image, path: Option<std::path::PathBuf>) -> Result<Vec<u8>> { match (&i.packed, path) { (Some(b), None) => Ok(b.to_vec()), (_, p) => { let p = p.unwrap_or_else(|| doc.abspath(&i.filepath)); std::fs::read(&p).map_err(|e| XenError::file(p, e.to_string())) } } }
/// The layers of a multilayer file: "Layer.Pass"; None for any other image.
fn exr_layers(b: &[u8]) -> Result<Option<Vec<Layer>>> {
    if !is_exr(b) { return Ok(None); } let (w, h, l) = xen_io::image::read_exr_layers(b)?; if l.iter().all(|l| l.name.is_empty()) { return Ok(None); } let mut o: Vec<Layer> = vec![];
    for l in l { let (layer, pass) = l.name.rsplit_once('.').unwrap_or(("", &l.name)); let at = match o.iter().position(|x| x.name == layer) { Some(i) => i, None => { o.push(Layer { scene: 0, name: layer.into(), size: [w as usize, h as usize], passes: vec![] }); o.len() - 1 } }; o[at].passes.push(Pass { name: pass.into(), channels: l.channels, px: Arc::new(l.pixels) }); } Ok(Some(o))
}
/// (layer, [(pass, channels)]) of an image that holds several.
#[pyfunction] fn comp_image_layers(d: &Bound<'_, Doc>, image: i64) -> PyResult<Vec<(String, Vec<(String, String)>)>> {
    let DataRef::Image(i) = data_ref(image)? else { return Err(PyTypeError::new_err("expected an image")) }; let st = d.get().read(); let img = st.doc.images.get(i).ok_or_else(|| PyReferenceError::new_err("the image has been removed"))?; if img.packed.is_none() && !img.filepath.to_ascii_lowercase().ends_with(".exr") { return Ok(vec![]); }
    let Ok(b) = bytes(&st.doc, img, None) else { return Ok(vec![]) }; Ok(exr_layers(&b).map_err(err)?.unwrap_or_default().into_iter().map(|l| (l.name, l.passes.into_iter().map(|p| (p.name, p.channels)).collect())).collect())
}
/// Pixels as the compositor wants them: linear Rec.709, colour multiplied by alpha.
pub fn linear(i: &Image) -> Result<Vec<P>> {
    let px: Vec<P> = match &i.pixels { Some(Pixels::U8(v)) => v.as_chunks::<4>().0.par_iter().map(|p| p.map(|v| v as f32 / 255.0)).collect(), Some(Pixels::F32(v)) => v.as_chunks::<4>().0.to_vec(), None => return Err(XenError::not_found(format!("the pixels of image '{}'", i.name))) };
    let c = xen_comp::Convert::new(&i.colorspace, "Linear Rec.709")?; let float = matches!(i.pixels, Some(Pixels::F32(_))); let (premul, packed, none) = (i.alpha_mode == "PREMUL" || float, i.alpha_mode == "CHANNEL_PACKED", i.alpha_mode == "NONE"); let plain = matches!(c, xen_comp::Convert::None);
    Ok(px.into_par_iter().map(|p| { let a = p[3]; let v = Vec3::new(p[0], p[1], p[2]); if none { let v = c.apply(v); return [v.x, v.y, v.z, 1.0]; } if packed { let v = c.apply(v); return [v.x, v.y, v.z, a]; } if premul { if plain { return p; } let v = if a > 0.0 && a < 1.0 { c.apply(v / a) * a } else { c.apply(v) }; return [v.x, v.y, v.z, a]; } let v = c.apply(v) * a; [v.x, v.y, v.z, a] }).collect())
}
/// Which file of a sequence belongs to a frame: the last number in its name counts up.
pub fn sequence_path(path: &str, n: i64) -> String { let end = path.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1); let start = path[..end].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1); if end == 0 || path[end..].contains(['/', '\\']) { return path.into(); } format!("{}{:0w$}{}", &path[..start], n, &path[end..], w = end - start) }
fn image(doc: &Document, i: Id<Image>, n: &Node, frame: f32) -> Result<Vec<Layer>> {
    let img = doc.images.get(i).ok_or_else(|| XenError::not_found("the image of a compositor node"))?; let mut img = img.clone(); let mut path = None;
    if img.source == "MOVIE" { return Err(XenError::unsupported(format!("movie files in the compositor ('{}')", img.name))); }
    if img.source == "SEQUENCE" {
        let (start, len, off) = (n.props.i32("frame_start") as i64, n.props.i32("frame_duration").max(1) as i64, n.props.i32("frame_offset") as i64); let mut k = frame.floor() as i64 - start; if n.props.bool("use_cyclic") { k = k.rem_euclid(len); } else { k = k.clamp(0, len - 1); }
        let p = doc.abspath(&sequence_path(&img.filepath, k + 1 + off)); let new = xen_io::image::load(&p)?; img.width = new.width; img.height = new.height; img.pixels = new.pixels; path = Some(p);
    }
    let file = path.clone().map(|p| p.display().to_string()).unwrap_or_else(|| img.filepath.clone()); if (img.packed.is_some() || file.to_ascii_lowercase().ends_with(".exr")) && let Ok(b) = bytes(doc, &img, path) && let Some(l) = exr_layers(&b)? { return Ok(l); }
    Ok(vec![Layer { scene: 0, name: String::new(), size: [img.width as usize, img.height as usize], passes: vec![Pass { name: "Combined".into(), channels: "RGBA".into(), px: Arc::new(linear(&img)?) }] }])
}
fn denoise(c: &Value, albedo: Option<&Value>, normal: Option<&Value>, hdr: bool) -> Result<Vec<P>> {
    let Some(d) = c.dom else { return Ok(c.px.to_vec()) }; let v3 = |v: &P| Vec3::new(v[0], v[1], v[2]); let a: Vec<Vec3> = c.px.iter().map(|p| { let v = v3(p); if hdr { v } else { v.clamp(Vec3::ZERO, Vec3::ONE) } }).collect(); let two = |v: Option<&Value>, plain: Vec3| match v { Some(v) => v.px.iter().map(|p| [v3(p); 2]).collect(), None => vec![[plain; 2]; d.len()] };
    // No two halves of samples here to tell the noise from: neighbours stand in for the second half.
    let near: Vec<Vec3> = (0..d.len()).into_par_iter().map(|i| { let (x, y) = (i % d.w, i / d.w); let (mut s, mut n) = (Vec3::ZERO, 0.0); for v in y.saturating_sub(1)..(y + 2).min(d.h) { for u in x.saturating_sub(1)..(x + 2).min(d.w) { if (u, v) != (x, y) { s += a[v * d.w + u]; n += 1.0; } } } if n > 0.0 { s / n } else { a[i] } }).collect();
    let mut f = xen_render::Frame { width: d.w as u32, height: d.h as u32, passes: Default::default(), stats: Default::default(), guides: Some(xen_render::Guides { a, b: near, albedo: two(albedo, Vec3::ONE), normal: two(normal, Vec3::ZERO) }) }; f.passes.insert(xen_render::Pass::Combined, c.px.to_vec()); xen_render::denoise(&mut f)?; f.passes.shift_remove(&xen_render::Pass::Combined).ok_or_else(|| XenError::invalid("the denoiser gave no picture"))
}
/// The compositor's text, white on black: whole pixels between letters and lines, in a box as wide as the widest line.
fn words(align: [&str; 2], text: &str, size: f32, wrap: Option<i32>, font: Option<&[u8]>) -> Result<(Domain, Vec<P>)> {
    let size = size.floor(); if text.trim().is_empty() || size < 1.0 { return Ok((Domain::new(0, 0), vec![])); }
    let m = xen_mesh::curve::line_metrics("", font)?; let (high, down) = ((m.height * size).ceil() as usize, (m.descent * size).ceil() as usize); let mut seen: HashMap<char, (usize, Option<(Domain, Vec<P>, [f32; 2])>)> = HashMap::new();
    for c in text.chars().filter(|c| *c != '\n') { if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(c) { let s = c.to_string(); let wide = (xen_mesh::curve::line_metrics(&s, font)?.advance * size).round() as usize; let g = if c.is_whitespace() { None } else { Some(self::text(["LEFT", ""], &s, size, None, font)?).filter(|g| !g.1.is_empty()) }; e.insert((wide, g)); } }
    let long = |s: &str| s.chars().map(|c| seen[&c].0).sum::<usize>(); let mut lines: Vec<String> = vec![];
    for l in text.split('\n') { let Some(w) = wrap.filter(|w| *w > 0) else { lines.push(l.into()); continue }; let mut now = String::new(); for word in l.split(' ') { if !now.is_empty() && long(&now) + seen.get(&' ').map_or(0, |s| s.0) + long(word) > w as usize { lines.push(std::mem::take(&mut now)); } else if !now.is_empty() { now.push(' '); } now.push_str(word); } lines.push(now); }
    let d = Domain::new(lines.iter().map(|l| long(l)).max().unwrap_or(0).max(1), high * lines.len()); if d.len() > 1 << 28 { return Err(XenError::invalid("this text would make too large a picture")); } let mut px = vec![[0.0, 0.0, 0.0, 1.0]; d.len()];
    // The aligned side or baseline comes to lie in the middle of the box, and what leaves the box is cut off, as in Blender.
    let (hw, hh, n) = (d.w as i64 / 2, d.h as i64 / 2, lines.len() as i64); let dx = match align[0] { "LEFT" => hw, "RIGHT" => -hw, _ => 0 }; let dy = match align[1] { "TOP" => -hh, "BOTTOM" => hh, "TOP BASELINE" => hh - (n - 1) * high as i64 - down as i64, "BOTTOM BASELINE" => hh - down as i64, _ => 0 };
    for (i, l) in lines.iter().enumerate() {
        let free = d.w - long(l); let mut x = match align[0] { "LEFT" => 0, "RIGHT" => free, _ => free.div_ceil(2) } as i64 + dx; let y = ((lines.len() - 1 - i) * high + down) as i64 + dy;
        for c in l.chars() { let (wide, g) = &seen[&c]; if let Some((e, q, at)) = g { for v in 0..e.h { for u in 0..e.w { let (a, b) = (x + at[0] as i64 + u as i64, y + at[1] as i64 + v as i64); if a >= 0 && b >= 0 && (a as usize) < d.w && (b as usize) < d.h { let o = &mut px[b as usize * d.w + a as usize]; let k = q[v * e.w + u][0]; for z in &mut o[..3] { *z = k.max(*z); } } } } } x += *wide as i64; }
    }
    Ok((d, px))
}
/// Text drawn white on black: `size` in pixels, centred lines, broken at `wrap` pixels.
pub fn text(align: [&str; 2], text: &str, size: f32, wrap: Option<i32>, font: Option<&[u8]>) -> Result<(Domain, Vec<P>, [f32; 2])> {
    if text.trim().is_empty() || size < 1.0 { return Ok((Domain::new(0, 0), vec![], [0.0; 2])); } let mut p = PropBag::new("types/TextCurve"); let put = |p: &mut PropBag, k: &str, v: xen_core::PropValue| p.set_raw(k, v);
    put(&mut p, "body", text.into()); put(&mut p, "size", ((size * xen_mesh::curve::line_metrics("", font)?.scale) as f64).into()); put(&mut p, "resolution_u", 8i64.into()); put(&mut p, "align_x", align[0].into()); put(&mut p, "fill_mode", "BOTH".into()); if let Some(w) = wrap { put(&mut p, "text_boxes", xen_core::PropValue::Floats(vec![0.0, 0.0, w.max(1) as f64, 0.0])); }
    let m = xen_mesh::curve::text_to_mesh(&Curve { props: p, ..Default::default() }, font)?; if m.positions.is_empty() { return Ok((Domain::new(0, 0), vec![], [0.0; 2])); } let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for v in &m.positions { lo = lo.min(*v); hi = hi.max(*v); }
    let (x0, y0) = (lo.x.floor() - 1.0, lo.y.floor() - 1.0); let d = Domain::new((hi.x.ceil() - x0 + 1.0) as usize, (hi.y.ceil() - y0 + 1.0) as usize); if d.len() > 1 << 28 { return Err(XenError::invalid("this text would make too large a picture")); }
    // Coverage from 4 x 16 samples a pixel.
    const S: usize = 16; let mut cover = vec![0u32; d.len()]; let (w, h) = (d.w, d.h); for f in 0..m.faces_len() { let v: Vec<[f32; 2]> = m.face_verts(f).iter().map(|v| { let p = m.positions[*v as usize]; [p.x - x0, p.y - y0] }).collect(); fill(&v, w, h * S, S as f32, |x, y, n| cover[y / S * w + x] += n); }
    let k = 1.0 / (S * 64) as f32; Ok((d, cover.into_iter().map(|c| { let v = (c as f32 * k).min(1.0); [v, v, v, 1.0] }).collect(), [x0, y0]))
}
/// Rows of a polygon, `down` rows a pixel; `put` gets a pixel and how many 64ths of it the row covers.
fn fill(v: &[[f32; 2]], w: usize, rows: usize, down: f32, mut put: impl FnMut(usize, usize, u32)) {
    let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1]))); let mut x: Vec<f32> = vec![];
    for y in (lo * down).floor().max(0.0) as usize..((hi * down).ceil().max(0.0) as usize).min(rows) { let at = (y as f32 + 0.5) / down; x.clear(); for i in 0..v.len() { let (a, b) = (v[i], v[(i + 1) % v.len()]); if (a[1] <= at) != (b[1] <= at) { x.push(a[0] + (at - a[1]) / (b[1] - a[1]) * (b[0] - a[0])); } } x.sort_by(f32::total_cmp);
        for p in x.as_chunks::<2>().0 { let (a, b) = ((p[0] * 64.0).round().max(0.0) as i64, (p[1] * 64.0).round().min(w as f32 * 64.0) as i64); let mut i = a; while i < b { let e = ((i / 64 + 1) * 64).min(b); put((i / 64) as usize, y, (e - i) as u32); i = e; } } }
}
fn group(d: &Bound<'_, Struct>) -> PyResult<Id<NodeGroup>> { match d.get().id { Some(DataRef::NodeGroup(g)) => Ok(g), _ => Err(PyTypeError::new_err("expected a compositor node group")) } }
/// Runs a compositor tree over the kept layers. `inputs`: pictures for its Group Input. Returns {"image", "viewer": pictures or None,
/// "files": [(group, node, [(input, type, channels, picture)])]}.
#[pyfunction]
#[pyo3(signature = (d, tree, width, height, inputs, fps, strip=None))]
fn composite<'p>(d: &Bound<'p, Doc>, tree: &Bound<'p, Struct>, width: usize, height: usize, inputs: Vec<Bound<'p, PyAny>>, fps: f32, strip: Option<[f32; 7]>) -> PyResult<Bound<'p, PyDict>> {
    let py = d.py(); crate::bridge::load_images(d); let g = group(tree)?; let doc = d.get().read().doc.clone(); let world = |o| d.get().read().world_of(o);
    let inputs = inputs.iter().map(|a| { let (s, p) = pixels(a)?; Ok(Value::image(Ty::Color, Domain::new(s[0], s[1]), p)) }).collect::<PyResult<Vec<_>>>()?;
    let camera = doc.scene.camera.and_then(|o| { let ObjectData::Camera(c) = doc.objects.get(o)?.data else { return None }; let c = doc.cameras.get(c)?; let far = match c.dof.get("focus_object").and_then(|v| v.as_ref()) { Some(DataRef::Object(t)) => -(world(o).inverse().transform_point3(world(t).w_axis.truncate())).z, _ => c.dof.f32("focus_distance") }; Some([c.props.f32("lens") * 1e-3, c.props.f32("sensor_width") * 1e-3, far]) });
    let frame = doc.scene.frame; let kept = layers().clone();
    let o = py.detach(|| {
        let image = |i: Id<Image>, n: &Node| image(&doc, i, n, frame); let words = |n: &Node, s: &str, size: f32, wrap: Option<i32>| { let pick = |k: &str| n.input(k).and_then(|s| s.default.as_str().map(str::to_ascii_uppercase)).unwrap_or_default(); let font = match n.input("Font").map(|s| &s.default) { Some(v) => match v.as_ref() { Some(r) => font_of(&doc, r)?, None => match v.as_str() { Some(p) if !p.is_empty() && p != "<builtin>" => { let p = doc.abspath(p); Some(std::fs::read(&p).map_err(|e| XenError::file(p, e.to_string()))?) } _ => None } }, None => None }; self::words([&pick("Horizontal Alignment"), &pick("Vertical Alignment")], s, size, wrap, font.as_deref()) };
        let mask = |n: &Node, size: [usize; 2]| crate::mask::draw(&doc, n, size, frame);
        let env = Env { doc: &doc, size: [width, height], percentage: doc.scene.get("RenderSettings").f32("resolution_percentage") / 100.0, camera, strip, frame, fps, layers: kept, inputs, image: &image, denoise: &denoise, text: &words, mask: &mask }; xen_comp::run(&env, g)
    }).map_err(err)?;
    let r = PyDict::new(py); r.set_item("image", o.image.map(|v| picture(py, &v)).transpose()?)?; r.set_item("viewer", o.viewer.map(|v| picture(py, &v)).transpose()?)?;
    let files = o.files.iter().map(|f| Ok((handle(DataRef::NodeGroup(f.group)), f.node.clone(), f.items.iter().filter(|(_, v)| !v.is_single()).map(|(i, v)| Ok((*i, match v.ty { Ty::Color => "RGBA", Ty::Vec | Ty::IntVec => "VECTOR", Ty::Int => "INT", Ty::Bool => "BOOLEAN", _ => "FLOAT" }, picture(py, v)?))).collect::<PyResult<Vec<_>>>()?))).collect::<PyResult<Vec<_>>>()?; r.set_item("files", files)?; Ok(r)
}
fn font_of(doc: &Document, r: DataRef) -> Result<Option<Vec<u8>>> { let DataRef::Block(b) = r else { return Ok(None) }; let Some(b) = doc.blocks.get(b) else { return Ok(None) }; let p = b.props.str("filepath"); if p.is_empty() || p == "<builtin>" { return Ok(None); } let p = doc.abspath(p); std::fs::read(&p).map(Some).map_err(|e| XenError::file(p, e.to_string())) }
/// Linear premultiplied pixels through the scene's view transform: 8-bit RGBA.
#[pyfunction] fn comp_display<'p>(d: &Bound<'p, Doc>, px: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
    let (s, v) = pixels(px)?; let (view, dither) = { let st = d.get().read(); (st.doc.scene.get("ColorManagedViewSettings").clone(), st.doc.scene.get("RenderSettings").f32("dither_intensity")) };
    let o = d.py().detach(|| { let mut f = xen_render::Frame { width: s[0] as u32, height: s[1] as u32, passes: Default::default(), stats: Default::default(), guides: None }; f.passes.insert(xen_render::Pass::Combined, v); xen_render::to_display(&f, &view, dither) }).map_err(err)?; Ok(o.into_flattened().into_pyarray(d.py()).reshape([s[1], s[0], 4])?.into_any())
}
/// Writes pictures as the layers of one EXR: (name, channels, picture) each.
#[pyfunction] fn write_exr_items(py: Python<'_>, path: &str, items: Vec<(String, String, Bound<'_, PyAny>)>, depth: u8, codec: &str) -> PyResult<()> {
    let mut size = None; let mut l = vec![]; for (name, channels, p) in items { let (s, v) = pixels(&p)?; if *size.get_or_insert(s) != s { return Err(PyValueError::new_err("all pictures of a multilayer file need the same size")); } l.push(xen_io::image::ExrLayer { name, channels, pixels: v }); } let Some(s) = size else { return Ok(()) }; py.detach(|| xen_io::image::write_exr_parts(path, &l, s.map(|v| v as u32), depth, codec, &[], false)).map_err(err)
}
/// An image's pixels, linear and multiplied by alpha: height x width x 4.
#[pyfunction] fn comp_image<'p>(d: &Bound<'p, Doc>, image: i64) -> PyResult<Bound<'p, PyAny>> { crate::bridge::load_images(d); let DataRef::Image(i) = data_ref(image)? else { return Err(PyTypeError::new_err("expected an image")) }; let i = d.get().read().doc.images.get(i).cloned().ok_or_else(|| PyReferenceError::new_err("the image has been removed"))?; let v = linear(&i).map_err(err)?; Ok(v.into_flattened().into_pyarray(d.py()).reshape([i.height as usize, i.width as usize, 4])?.into_any()) }
/// A PNG of height x width x 4 bytes, the top row first.
#[pyfunction] fn png_bytes<'p>(py: Python<'p>, px: numpy::PyReadonlyArray3<'p, u8>, alpha: bool) -> PyResult<Bound<'p, pyo3::types::PyBytes>> { let a = px.as_array(); let (h, w, c) = a.dim(); if c != 4 { return Err(PyValueError::new_err("a picture is height x width x 4")); } let v: Vec<u8> = a.iter().copied().collect(); let o = py.detach(|| xen_io::image::png(&v, w as u32, h as u32, alpha)).map_err(err)?; Ok(pyo3::types::PyBytes::new(py, &o)) }
/// A picture the sequencer works on.
#[pyclass(module = "_xen3d")] pub struct SeqPicture(Picture);
#[pymethods] impl SeqPicture {
    /// Bytes or, in linear light, floats: height x width x 4, the bottom row first; `premultiplied` alpha is taken out.
    #[new] fn new(px: &Bound<'_, PyAny>, premultiplied: bool) -> PyResult<Self> {
        if let Ok(a) = px.extract::<PyReadonlyArray3<'_, u8>>() { let s = a.as_array(); let (h, w, c) = s.dim(); if c != 4 { return Err(PyValueError::new_err("a picture is height x width x 4")); } let v: Vec<f32> = s.iter().map(|v| *v as f32 / 255.0).collect(); let p = Picture { w, h, px: v.as_chunks::<4>().0.to_vec(), bytes: true }; return Ok(Self(if premultiplied { p.straight() } else { p })); }
        let ([w, h], v) = pixels(px)?; Ok(Self(Picture { w, h, bytes: false, px: v.into_par_iter().map(|p| { let k = if premultiplied && p[3] > 0.0 { 1.0 / p[3] } else { 1.0 }; [encode(p[0] * k), encode(p[1] * k), encode(p[2] * k), p[3]] }).collect() }))
    }
    #[staticmethod] fn full(w: usize, h: usize, color: [f32; 4]) -> Self { Self(Picture::full(w, h, color)) }
    /// The pixels as bytes.
    fn bytes<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyAny>> { let v: Vec<u8> = self.0.px.iter().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect(); Ok(v.into_pyarray(py).reshape([self.0.h, self.0.w, 4])?.into_any()) }
    #[getter] fn size(&self) -> (usize, usize) { (self.0.w, self.0.h) }
    fn adjust(&self, saturation: f32, multiply: f32, alpha: bool) -> Self { Self(self.0.clone().adjust(saturation, multiply, alpha)) }
    #[allow(clippy::too_many_arguments)] fn place(&self, py: Python<'_>, w: usize, h: usize, scale: [f32; 2], offset: [f32; 2], rotation: f32, origin: [f32; 2], crop: [f32; 4], flip: [bool; 2], filter: &str) -> PyResult<Self> { py.detach(|| self.0.clone().place(w, h, &Place { scale, offset, rotation, origin, crop, flip }, filter)).map(Self).map_err(err) }
    fn blur(&self, py: Python<'_>, x: f32, y: f32) -> Self { Self(py.detach(|| self.0.clone().blur(x, y))) }
    fn glow(&self, py: Python<'_>, threshold: f32, clamp: f32, boost: f32, radius: f32, quality: i32, only: bool) -> Self { Self(py.detach(|| self.0.clone().glow(threshold, clamp, boost, radius, quality, only))) }
    fn blend(&self, py: Python<'_>, over: &Self, mode: &str, f: f32) -> PyResult<Self> { py.detach(|| seq::blend(&self.0, &over.0, mode, f)).map(Self).map_err(err) }
    #[allow(clippy::too_many_arguments)] fn wipe(&self, py: Python<'_>, to: &Self, f: f32, kind: &str, out: bool, angle: f32, soft: f32) -> PyResult<Self> { py.detach(|| seq::wipe(&self.0, &to.0, f, kind, out, angle, soft)).map(Self).map_err(err) }
    /// Linear light with alpha multiplied in, as renders have it.
    /// The same picture, no longer kept to whole bytes.
    fn as_float(&self) -> Self { Self(Picture { bytes: false, ..self.0.clone() }) }
    /// Linear premultiplied pixels. Of float pictures Blender decodes the premultiplied values.
    fn linear<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyAny>> { let whole = self.0.bytes; let v: Vec<f32> = self.0.px.par_iter().flat_map_iter(|p| if !whole { [decode(p[0] * p[3]), decode(p[1] * p[3]), decode(p[2] * p[3]), p[3]] } else { [decode(p[0]) * p[3], decode(p[1]) * p[3], decode(p[2]) * p[3], p[3]] }).collect(); Ok(v.into_pyarray(py).reshape([self.0.h, self.0.w, 4])?.into_any()) }
    /// Text in one colour laid over the picture: `at` is where its anchor goes, in pixels.
    #[allow(clippy::too_many_arguments)] fn stamp(&self, cover: &Bound<'_, PyAny>, x: isize, y: isize, color: [f32; 4]) -> PyResult<Self> { let ([cw, ch], c) = pixels(cover)?; let mut o = Picture::empty(self.0.w, self.0.h); for j in 0..ch { for i in 0..cw { let (u, v) = (i as isize + x, j as isize + y); if u >= 0 && v >= 0 && (u as usize) < o.w && (v as usize) < o.h { let at = v as usize * o.w + u as usize; o.px[at] = [color[0], color[1], color[2], (color[3] * c[j * cw + i][0] * 255.0).round() / 255.0]; } } } seq::blend(&self.0, &o, "ALPHA_OVER", 1.0).map(Self).map_err(err) }
}
fn encode(v: f32) -> f32 { if v <= 0.0031308 { v.max(0.0) * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } }
fn decode(v: f32) -> f32 { if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }
/// A picture file: bytes as they are, or linear floats; and whether alpha is multiplied in.
#[pyfunction] fn read_picture<'p>(py: Python<'p>, path: &str) -> PyResult<(Bound<'p, PyAny>, bool)> {
    let i = py.detach(|| xen_io::image::load(path)).map_err(err)?; let s = [i.height as usize, i.width as usize, 4]; if let Some(Pixels::U8(v)) = &i.pixels { return Ok((v.to_vec().into_pyarray(py).reshape(s)?.into_any(), false)); } Ok((linear(&i).map_err(err)?.into_flattened().into_pyarray(py).reshape(s)?.into_any(), true))
}
/// Letters as coverage, and where the lower left corner lies from the start of the first line's baseline.
/// Of a line set at `size` pixels: its advance, the height of the font's bounding box, the line height and the descent.
#[pyfunction] fn text_line(words: &str, size: f32, font: Option<Vec<u8>>) -> PyResult<[f32; 4]> { let l = xen_mesh::curve::line_metrics(words, font.as_deref()).map_err(err)?; Ok([l.advance, l.bounds, l.height, l.descent].map(|x| x * size)) }
#[pyfunction] fn text_cover<'p>(py: Python<'p>, words: &str, size: f32, align: &str, font: Option<Vec<u8>>) -> PyResult<Option<(Bound<'p, PyAny>, [f32; 2])>> { let (d, px, at) = text([align, ""], words, size, None, font.as_deref()).map_err(err)?; if px.is_empty() { return Ok(None); } Ok(Some((picture(py, &Value::image(Ty::Color, d, px))?, at))) }
/// The number a name has in a cryptomatte.
#[pyfunction] fn crypto_id(name: &str) -> f32 { xen_comp::crypto_id(name) }
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { for f in [wrap_pyfunction!(comp_clear, m)?, wrap_pyfunction!(comp_layer, m)?, wrap_pyfunction!(comp_passes, m)?, wrap_pyfunction!(comp_image_layers, m)?, wrap_pyfunction!(composite, m)?, wrap_pyfunction!(comp_display, m)?, wrap_pyfunction!(write_exr_items, m)?, wrap_pyfunction!(comp_image, m)?, wrap_pyfunction!(png_bytes, m)?, wrap_pyfunction!(crypto_id, m)?, wrap_pyfunction!(text_cover, m)?, wrap_pyfunction!(text_line, m)?, wrap_pyfunction!(read_picture, m)?] { m.add_function(f)?; } m.add_class::<SeqPicture>() }
