//! Reads the scenes that tests/blender/scenes.py writes, and compares pictures.
#![allow(dead_code)]
use serde_json::Value as J;
use std::{path::Path, sync::Arc};
use xen_core::*;
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn f(j: &J) -> f32 { j.as_f64().unwrap_or(0.0) as f32 }
fn v3(j: &J) -> Vec3 { Vec3::new(f(&j[0]), f(&j[1]), f(&j[2])) }
fn list(j: &J) -> &[J] { j.as_array().map_or(&[], |v| v) }
/// Sets what the schema knows; the rest of Blender's properties do not matter here.
fn bag(b: &mut PropBag, j: &J) { if let Some(o) = j.as_object() { for (k, v) in o { if b.get(k).is_some() && !v.is_null() { b.set_raw(k, PropValue::from_json(v)); } } } }
fn tree(j: &J, images: &[Id<Image>]) -> R<NodeTree> {
    let mut t = NodeTree::default();
    for n in list(&j["nodes"]) {
        let mut node = Node::new(n["idname"].as_str().ok_or("node without a type")?)?; bag(&mut node.props, &n["props"]); node.mute = n["mute"].as_bool().unwrap_or(false);
        for (s, v) in node.inputs.iter_mut().zip(list(&n["inputs"])) { if !v.is_null() { s.default = PropValue::from_json(v); } }
        if let Some(i) = n["image"].as_u64() { node.props.set_raw("image", PropValue::Ref(DataRef::Image(images[i as usize]))); }
        if let Some(r) = n.get("ramp") { let s = |k: &str| r[k].as_str().unwrap_or("").to_string(); node.props.set_raw("color_ramp", PropValue::Ramp(ColorRamp { stops: list(&r["stops"]).iter().map(|s| ColorStop { position: f(&s[0]), color: [0, 1, 2, 3].map(|i| f(&s[1][i])) }).collect(), interpolation: s("interpolation"), color_mode: s("color_mode"), hue_interpolation: s("hue") })); }
        t.nodes.insert(n["name"].as_str().unwrap_or("").into(), node);
    }
    for l in list(&j["links"]) { let n = |i: usize| l[i].as_u64().unwrap_or(0) as usize; t.link(l[0].as_str().unwrap_or(""), n(1), l[2].as_str().unwrap_or(""), n(3))?; } Ok(t)
}
pub fn load(p: &Path) -> R<EvalScene> { build(&serde_json::from_slice(&std::fs::read(p)?)?) }
/// Options, active object, sources and size of the sheet.
pub type Bake = (xen_render::bake::BakeOptions, Id<Object>, Vec<Id<Object>>, u32);
pub fn bake_of(p: &Path, s: &EvalScene) -> R<Option<Bake>> {
    let j: J = serde_json::from_slice(&std::fs::read(p)?)?; let Some(b) = j.get("bake") else { return Ok(None) }; let id = |n: &J| s.instances.iter().map(|i| i.object).find(|o| s.doc.objects.get(*o).map(|o| o.name.as_str()) == n.as_str()).ok_or("no such object");
    let mut o = xen_render::bake::BakeOptions::from_scene(s, b["kind"].as_str().ok_or("bake kind")?)?; if !b["cage"].is_null() { o.cage_object = Some(id(&b["cage"])?); }
    Ok(Some((o, id(&b["active"])?, list(&b["selected"]).iter().map(id).collect::<std::result::Result<_, _>>()?, b["size"].as_u64().unwrap_or(256) as u32)))
}
/// The bakes of a scene from parts.py.
pub fn parts_of(p: &Path, s: &EvalScene) -> R<Option<Vec<Bake>>> {
    let j: J = serde_json::from_slice(&std::fs::read(p)?)?; let Some(l) = j["bake"].get("parts") else { return Ok(None) }; let id = |n: &J| s.instances.iter().map(|i| i.object).find(|o| s.doc.objects.get(*o).map(|o| o.name.as_str()) == n.as_str()).ok_or("no such object");
    list(l).iter().map(|q| { let mut o = xen_render::bake::BakeOptions::from_scene(s, j["bake"]["kind"].as_str().ok_or("bake kind")?)?; o.cage_extrusion = f(&q["extrusion"]); o.max_ray_distance = f(&q["ray"]); Ok((o, id(&q["active"])?, list(&q["selected"]).iter().map(id).collect::<std::result::Result<_, _>>()?, j["bake"]["size"].as_u64().unwrap_or(256) as u32)) }).collect::<R<Vec<_>>>().map(Some)
}
pub fn build(j: &J) -> R<EvalScene> {
    let mut d = Document::new(); for (k, b) in d.scene.settings.iter_mut() { bag(b, &j["settings"][k.as_str()]); }
    let images: Vec<Id<Image>> = list(&j["images"]).iter().map(|i| { let s = |k: usize| i["size"][k].as_u64().unwrap_or(1) as u32; let mut im = Image::generated(i["name"].as_str().unwrap_or(""), s(0), s(1), [0.0; 4], true); im.colorspace = i["colorspace"].as_str().unwrap_or("").into(); let px: Vec<f32> = list(&i["pixels"]).iter().map(f).collect(); im.pixels = Some(if i["float"].as_bool().unwrap_or(false) { Pixels::F32(Arc::new(px)) } else { Pixels::U8(Arc::new(px.iter().map(|x| (x * 255.0 + 0.5) as u8).collect())) }); d.images.insert(im) }).collect();
    let mut mats = vec![]; for m in list(&j["materials"]) { let id = d.new_material(m["name"].as_str().unwrap_or("m")); let q = d.materials.get_mut(id).ok_or("material")?; bag(&mut q.props, &m["props"]); q.use_nodes = !m["tree"].is_null(); if q.use_nodes { q.tree = tree(&m["tree"], &images)?; } mats.push(id); }
    if !j["world"].is_null() { let id = d.new_world("w"); let w = d.worlds.get_mut(id).ok_or("world")?; w.use_nodes = true; w.tree = tree(&j["world"], &images)?; if let Some(o) = j["world_visibility"].as_object() { for (k, v) in o { w.props.set_raw(&format!("cycles_visibility.{k}"), PropValue::from_json(v)); } } d.scene.world = Some(id); }
    let (mut instances, mut lights, mut camera) = (vec![], vec![], None);
    for o in list(&j["objects"]) {
        let name = o["name"].as_str().unwrap_or("o"); let m = &o["matrix"]; let matrix = Mat4::from_cols_array_2d(&[0, 1, 2, 3].map(|c| [0, 1, 2, 3].map(|r| f(&m[r][c])))); let materials: Vec<Option<Id<Material>>> = list(&o["materials"]).iter().map(|m| m.as_u64().map(|i| mats[i as usize])).collect();
        let mut props = PropBag::new("types/Object"); bag(&mut props, &o["props"]); let on = |k: &str| props.bool(k); let visibility = Visibility { camera: on("visible_camera"), diffuse: on("visible_diffuse"), glossy: on("visible_glossy"), transmission: on("visible_transmission"), shadow: on("visible_shadow"), volume: on("visible_volume_scatter"), holdout: on("is_holdout"), shadow_catcher: on("is_shadow_catcher") };
        let hide_render = on("hide_render"); let (mut data, mut mesh, mut strands) = (ObjectData::Empty, None, None);
        if let Some(q) = o.get("mesh") {
            let idx = |j: &J| -> Vec<u32> { list(j).iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect() }; let mut me = Mesh::from_polygons(name, list(&q["positions"]).iter().map(v3).collect(), &[], list(&q["faces"]).iter().map(idx))?; let b = |j: &J| -> Vec<bool> { list(j).iter().map(|x| x.as_bool().unwrap_or(false)).collect() };
            let sharp = b(&q["sharp"]); if sharp.iter().any(|s| *s) { me.set_attr("sharp_face", Domain::Face, AttrData::Bool(sharp))?; } me.set_attr("material_index", Domain::Face, AttrData::Int(list(&q["material_index"]).iter().map(|x| x.as_i64().unwrap_or(0) as i32).collect()))?;
            let hard: std::collections::HashSet<[u32; 2]> = list(&q["sharp_edges"]).iter().map(|e| { let v = idx(e); [v[0].min(v[1]), v[0].max(v[1])] }).collect(); if !hard.is_empty() { let v = me.edges.iter().map(|e| hard.contains(&[e[0].min(e[1]), e[0].max(e[1])])).collect(); me.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(v))?; }
            if let Some(u) = q["uv"].as_object() { for (n, u) in u { me.set_uv(n, list(u).iter().map(|x| Vec2::new(f(&x[0]), f(&x[1]))).collect())?; } } me.materials = materials.clone(); let me = Arc::new(me); data = ObjectData::Mesh(d.meshes.insert(me.clone())); mesh = Some(me);
        }
        if let Some(s) = o.get("strands") { strands = Some(Arc::new(Strands { offsets: list(&s["offsets"]).iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect(), points: list(&s["points"]).iter().map(v3).collect(), radii: list(&s["radii"]).iter().map(f).collect(), material: materials.first().copied().flatten(), root_uv: vec![] })); }
        let id = d.add_object(name, data); d.objects.get_mut(id).ok_or("object")?.props = props;
        if mesh.is_some() || strands.is_some() { instances.push(EvalInstance { more: Default::default(), object: id, mesh: mesh.unwrap_or_default(), strands, matrix, materials, visibility, hide_render, random: 0.5 }); }
        if let Some(l) = o.get("light") { let i = d.new_light(name, l["kind"].as_str().unwrap_or("POINT"))?; let q = d.lights.get_mut(i).ok_or("light")?; bag(&mut q.props, &l["props"]); q.use_nodes = !l["tree"].is_null(); if q.use_nodes { q.tree = tree(&l["tree"], &images)?; } lights.push(EvalLight { more: Default::default(), object: id, light: q.clone(), matrix, visibility, hide_render }); }
        if let Some(c) = o.get("camera") { let i = d.new_camera(name); let q = d.cameras.get_mut(i).ok_or("camera")?; bag(&mut q.props, &c["props"]); bag(&mut q.dof, &c["dof"]); if j["camera"].as_str() == Some(name) { camera = Some(EvalCamera { motion: None, object: id, camera: q.clone(), matrix, focus: c["focus"].as_f64().map(|x| x as f32) }); } }
    }
    Ok(EvalScene { frame: 1.0, instances, lights, camera, doc: Arc::new(d) })
}
pub fn read_f32(p: &Path) -> R<Vec<[f32; 4]>> { Ok(std::fs::read(p)?.as_chunks::<16>().0.iter().map(|c| [0, 1, 2, 3].map(|i| f32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]]))).collect()) }
pub struct Difference { /// Mean absolute difference over 4 x 4 blocks against the mean of the reference; the same of the whole picture; of alpha.
    pub error: f32, pub mean: f32, pub alpha: f32, pub worst: f32, /// Mean absolute difference of single pixels.
    pub pixels: f32, pub at: (usize, usize) }
pub fn compare(a: &[[f32; 4]], b: &[[f32; 4]], w: usize, h: usize) -> Difference {
    let block = |v: &[[f32; 4]], x: usize, y: usize, s: usize, k: usize| { let mut t = 0.0; for j in 0..s { for i in 0..s { t += v[(y + j) * w + x + i][k]; } } t / (s * s) as f32 }; let mean = |v: &[[f32; 4]]| v.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() / (3 * v.len()) as f32; let level = mean(b).max(1e-6);
    let (mut e, mut al, mut n) = (0.0, 0.0, 0.0); for y in (0..h - 3).step_by(4) { for x in (0..w - 3).step_by(4) { for k in 0..3 { e += (block(a, x, y, 4, k) - block(b, x, y, 4, k)).abs(); } al += (block(a, x, y, 4, 3) - block(b, x, y, 4, 3)).abs(); n += 1.0; } }
    let (mut worst, mut at) = (0.0, (0, 0)); for y in (0..h - 7).step_by(8) { for x in (0..w - 7).step_by(8) { let (mut d, mut r) = (0.0, 0.0); for k in 0..3 { let q = block(b, x, y, 8, k); d += (block(a, x, y, 8, k) - q).abs(); r += q; } let q = d / (r + level); if q > worst { worst = q; at = (x, y); } } }
    let pixels = a.iter().zip(b).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>()).sum::<f32>() / (3 * a.len()) as f32 / level;
    Difference { pixels, error: e / (3.0 * n * level), mean: mean(a) / level - 1.0, alpha: al / n, worst, at }
}
/// Ours, the reference and five times their difference, side by side.
pub fn sheet(p: &Path, a: &[[f32; 4]], b: &[[f32; 4]], w: usize, h: usize) -> R<()> {
    let level = (b.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() / (3 * b.len()) as f32).max(1e-6); let k = 0.35 / level; let mut im = image::RgbImage::new(3 * w as u32, h as u32); let s = |x: f32| (x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    for y in 0..h { for x in 0..w { let (p, q) = (a[y * w + x], b[y * w + x]); let v = (h - 1 - y) as u32; let c = |i: usize, q: &[f32; 4]| s(q[i] * k); im.put_pixel(x as u32, v, image::Rgb([c(0, &p), c(1, &p), c(2, &p)])); im.put_pixel((w + x) as u32, v, image::Rgb([c(0, &q), c(1, &q), c(2, &q)])); im.put_pixel((2 * w + x) as u32, v, image::Rgb([0, 1, 2].map(|i| ((0.5 + (p[i] - q[i]) * k * 2.5).clamp(0.0, 1.0) * 255.0) as u8))); } } im.save(p)?; Ok(())
}
/// The reference of a packed fixture: means of 8 x 8 blocks.
pub fn blocks(p: &Path) -> R<Vec<[f32; 4]>> { let j: J = serde_json::from_slice(&std::fs::read(p)?)?; Ok(list(&j["blocks"]).as_chunks::<4>().0.iter().map(|c| [0, 1, 2, 3].map(|i| f(&c[i]))).collect()) }
