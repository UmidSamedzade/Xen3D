//! Whole pictures against the CPU renderer.
use xen_core::*;
use xen_render::{Pass, RenderOptions};
use crate::common::*;

/// Mean relative error of `a` against `b` over blocks of 8 pixels, and overall brightness ratio.
fn error(a: &[[f32; 4]], b: &[[f32; 4]], w: usize) -> (f32, f32) {
    let h = a.len() / w; let (mut e, mut n) = (0.0, 0.0); let (mut sa, mut sb) = (0.0f64, 0.0f64);
    for y in (0..h - 7).step_by(8) { for x in (0..w - 7).step_by(8) { let m = |p: &[[f32; 4]]| { let mut s = 0.0; for j in 0..8 { for i in 0..8 { let q = p[(y + j) * w + x + i]; s += q[0] + q[1] + q[2]; } } s / 192.0 }; let (p, q) = (m(a), m(b)); assert!(p.is_finite()); sa += p as f64; sb += q as f64; e += (p - q).abs() / (q + 0.01); n += 1.0; } } (e / n, (sa / sb) as f32)
}
fn show(f: &[[f32; 4]]) -> Vec<[u8; 4]> { f.iter().map(|c| [0, 1, 2, 3].map(|k| if k == 3 { 255 } else { (xen_shade::color::linear_to_srgb(c[k].clamp(0.0, 1.0)) * 255.0 + 0.5) as u8 })).collect() }

type In<'a> = &'a [(&'a str, PropValue)];
fn col(r: f64, g: f64, b: f64) -> PropValue { PropValue::Floats(vec![r, g, b, 1.0]) }
/// Adds a node with some inputs and properties to a material; gives its name.
fn node(b: &mut Builder, m: Id<Material>, kind: &str, inputs: In, props: In) -> String { let t = &mut b.doc.materials.get_mut(m).unwrap().tree; let n = t.add(kind, None).unwrap(); for (k, v) in inputs { t.nodes[&n].set_input(k, v.clone()).unwrap(); } for (k, v) in props { t.nodes[&n].props.set(k, v.clone()).unwrap(); } n }
fn wire(b: &mut Builder, m: Id<Material>, from: &str, out: &str, to: &str, inp: &str) { let t = &mut b.doc.materials.get_mut(m).unwrap().tree; let i = t.nodes[to].input_index(inp).unwrap(); t.links.retain(|l| !(l.to_node == to && l.to_socket == i)); t.link_named(from, out, to, inp).unwrap(); }
const P: &str = "Principled BSDF";
/// One material made of a single shader node.
fn single(b: &mut Builder, kind: &str, out: &str, inputs: In, props: In) -> Id<Material> { let m = b.doc.new_material(kind); let n = node(b, m, kind, inputs, props); let o = b.doc.materials.get(m).unwrap().tree.nodes.keys().find(|k| k.contains("Output")).unwrap().clone(); wire(b, m, &n, out, &o, "Surface"); m }
/// A floor, a ball and a block of the material under test, a lamp and a glowing ring.
fn stage(f: impl FnOnce(&mut Builder) -> Id<Material>) -> EvalScene { let mut b = Builder::new(); let m = f(&mut b); room(&mut b, m); b.build() }
fn room(b: &mut Builder, m: Id<Material>) {
    let floor = b.material("Floor", &[("Base Color", col(0.5, 0.45, 0.4)), ("Roughness", 0.6.into())]); let glow = b.material("Glow", &[("Emission Color", col(1.0, 0.6, 0.2)), ("Emission Strength", 4.0.into())]); let wall = b.material("Wall", &[("Base Color", col(0.2, 0.4, 0.7)), ("Roughness", 0.9.into())]);
    b.add(grid(12.0, 6), Some(floor), Mat4::IDENTITY); b.add(sphere(48, 24, 1.0), Some(m), Mat4::from_translation(Vec3::new(-0.2, 0.0, 1.01))); b.add(cube(Vec3::splat(1.2)), Some(m), Mat4::from_translation(Vec3::new(2.0, 0.0, 0.61)) * Mat4::from_rotation_z(0.4)); b.add(torus(0.7, 0.2, 32, 12), Some(glow), Mat4::from_translation(Vec3::new(-2.4, 0.4, 1.0)) * Mat4::from_rotation_x(0.7)); b.add(grid(12.0, 1), Some(wall), Mat4::from_translation(Vec3::new(0.0, 4.0, 3.0)) * Mat4::from_rotation_x(1.5707964));
    b.camera(Vec3::new(1.0, -7.5, 3.4), Vec3::new(0.0, 0.0, 0.8), 45.0); b.light("AREA", Mat4::from_translation(Vec3::new(2.0, -2.0, 5.0)) * Mat4::from_rotation_x(0.3), &[("energy", 300.0.into()), ("size", 1.5.into())]);
    let w = b.doc.new_world("World"); let t = &mut b.doc.worlds.get_mut(w).unwrap().tree; t.nodes["Background"].set_input("Color", col(0.3, 0.4, 0.6)).unwrap(); t.nodes["Background"].set_input("Strength", 0.5).unwrap(); b.doc.scene.world = Some(w);
}
fn options(n: u32) -> RenderOptions { RenderOptions { width: 240, height: 160, samples: n, adaptive_threshold: None, denoise: false, passes: vec![Pass::Combined, Pass::Depth, Pass::Normal, Pass::Albedo, Pass::Uv, Pass::Position, Pass::Emission, Pass::Ao, Pass::ObjectId, Pass::MaterialId], ..Default::default() } }
/// Renders with both and compares: within 0.2 % everywhere on average, brightness within 0.1 %. Both draw the same random numbers, so more is a fault, not noise.
fn same(name: &str, s: &EvalScene, o: &RenderOptions) -> String {
    let t = std::time::Instant::now(); let g = crate::render(s, o, &|_| true).unwrap_or_else(|e| panic!("{name}: {e}")); let tg = t.elapsed(); let t = std::time::Instant::now(); let k = xen_render::render(s, o, &|_| true).unwrap(); let tk = t.elapsed(); let mut bad = String::new(); let mut worst = (0.0, String::new());
    for (q, v) in &g.passes { let (e, r) = error(v, &k.passes[q], o.width as usize); if e > worst.0 { worst = (e, format!("{q:?}")); }
        if e > 0.002 || (r - 1.0).abs() > 0.001 { bad += &format!(" {q:?} e {e:.4} b {r:.4}"); } }
    let (a, b) = (&g.passes[&Pass::Combined], &k.passes[&Pass::Combined]); let near = a.iter().zip(b).filter(|(a, b)| (0..4).all(|j| (a[j] - b[j]).abs() <= 0.02 * (b[j] + 0.01))).count() as f32 / a.len() as f32; let (e, r) = error(a, b, o.width as usize);
    println!("SAME {name:<14} error {e:.2e} brightness {r:.6}, {:5.1} % of pixels equal, worst {} {:.2e}; gpu {tg:.2?} cpu {tk:.2?}{}", near * 100.0, worst.1, worst.0, if bad.is_empty() { String::new() } else { format!("  BAD{bad}") });
    let (px, sw, sh) = sheet(&[show(a), show(b)], o.width, o.height, 2); save(&format!("same_{name}.png"), &px, sw, sh); if bad.is_empty() { bad } else { format!("{name}:{bad}\n") }
}
fn all(list: Vec<(&str, EvalScene, RenderOptions)>) { if !gpu() || !crate::available().unwrap().ray_query { return; } let bad: String = list.iter().map(|(n, s, o)| same(n, s, o)).collect(); assert!(bad.is_empty(), "{bad}"); }

#[test]
fn principled_materials_match() {
    let one = |i: In| { let i = i.to_vec(); stage(move |b| b.material("Test", &i)) }; let f = PropValue::Float; let o = options(64);
    all(vec![
        ("plastic", one(&[("Base Color", col(0.8, 0.2, 0.1)), ("Roughness", f(0.3))]), o.clone()), ("metal", one(&[("Base Color", col(0.9, 0.6, 0.3)), ("Metallic", f(1.0)), ("Roughness", f(0.25))]), o.clone()),
        ("mirror", one(&[("Metallic", f(1.0)), ("Roughness", f(0.0))]), o.clone()), ("glass", one(&[("Transmission Weight", f(1.0)), ("Roughness", f(0.0))]), o.clone()), ("rough_glass", one(&[("Transmission Weight", f(1.0)), ("Roughness", f(0.4)), ("Base Color", col(0.7, 0.9, 0.8))]), o.clone()),
        ("coat", one(&[("Coat Weight", f(1.0)), ("Roughness", f(0.7)), ("Base Color", col(0.1, 0.3, 0.7))]), o.clone()), ("sheen", one(&[("Sheen Weight", f(1.0)), ("Base Color", col(0.2, 0.05, 0.05))]), o.clone()), ("film", one(&[("Metallic", f(1.0)), ("Thin Film Thickness", f(400.0)), ("Roughness", f(0.2))]), o.clone()),
        ("aniso", one(&[("Metallic", f(1.0)), ("Anisotropic", f(0.8)), ("Roughness", f(0.4))]), o.clone()), ("skin", one(&[("Subsurface Weight", f(0.6)), ("Subsurface Scale", f(0.3)), ("Base Color", col(0.8, 0.5, 0.4))]), o.clone()), ("see_through", one(&[("Alpha", f(0.4)), ("Base Color", col(0.2, 0.8, 0.3))]), o.clone()),
    ]);
}

/// The comparison itself: other random numbers must show, and so must a slightly brighter picture.
#[test]
fn comparisons_can_fail() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } let s = stage(|b| b.material("Test", &[("Roughness", 0.3.into())])); let o = RenderOptions { passes: vec![Pass::Combined], ..options(16) }; let w = o.width as usize; let take = |f: xen_render::Frame| f.passes[&Pass::Combined].clone();
    let g = take(crate::render(&s, &o, &|_| true).unwrap()); let k = take(xen_render::render(&s, &o, &|_| true).unwrap()); let other = take(xen_render::render(&s, &RenderOptions { seed: 7, ..o.clone() }, &|_| true).unwrap()); let bright: Vec<_> = k.iter().map(|p| p.map(|x| x * 1.03)).collect();
    let same = |a: &[[f32; 4]], b: &[[f32; 4]]| a.iter().zip(b).filter(|(a, b)| a == b).count() as f32 / a.len() as f32;
    let (e, seed, light) = (error(&g, &k, w), error(&g, &other, w), error(&g, &bright, w)); println!("SAME control: same seed {:.2e}, bitwise equal pixels {:.3}; other seed {:.2e}; 3 % brighter {:.2e}", e.0, same(&g, &k), seed.0, light.0);
    assert!(seed.0 > 20.0 * e.0 && seed.0 > 0.005 && light.0 > 0.025, "{e:?} {seed:?} {light:?}");
}

#[test]
fn denoiser_matches() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } let s = stage(|b| { let m = b.material("Test", &[("Roughness", 0.4.into())]); let n = node(b, m, "ShaderNodeTexChecker", &[("Scale", 8.0.into()), ("Color1", col(0.8, 0.3, 0.1))], &[]); wire(b, m, &n, "Color", P, "Base Color"); m });
    let o = RenderOptions { denoise: true, passes: vec![Pass::Combined], ..options(16) }; let plain = RenderOptions { denoise: false, ..o.clone() };
    let noisy = xen_render::render(&s, &plain, &|_| true).unwrap(); let clean = xen_render::render(&s, &RenderOptions { samples: 1024, ..plain }, &|_| true).unwrap(); let f = crate::render(&s, &o, &|_| true).unwrap(); let k = xen_render::render(&s, &o, &|_| true).unwrap(); println!("SAME gpu {:?} {:?}, cpu {:?} {:?}", f.stats.denoise, f.stats.denoiser, k.stats.denoise, k.stats.denoiser);
    let rmse = |a: &xen_render::Frame, b: &xen_render::Frame| { let (a, b) = (&a.passes[&Pass::Combined], &b.passes[&Pass::Combined]); (a.iter().zip(b).map(|(a, b)| (0..3).map(|j| ((a[j] - b[j]) / (b[j] + 0.05)).powi(2)).sum::<f32>()).sum::<f32>() / a.len() as f32 / 3.0).sqrt() };
    let (before, after, same) = (rmse(&noisy, &clean), rmse(&f, &clean), rmse(&f, &k)); println!("SAME error before {before:.4}, after {after:.4} (cpu {:.4}); gpu against cpu {same:.5}", rmse(&k, &clean)); let (px, sw, sh) = sheet(&[show(&noisy.passes[&Pass::Combined]), show(&f.passes[&Pass::Combined]), show(&k.passes[&Pass::Combined]), show(&clean.passes[&Pass::Combined])], o.width, o.height, 2); save("denoise.png", &px, sw, sh);
    if k.stats.denoiser == f.stats.denoiser { assert!(same < 0.01); } assert!(after < before * 0.6);
}

/// Gives a mesh's UV map another place and size.
fn uv(mut m: Mesh, scale: f32, move_: f32) -> Mesh { let v: Vec<Vec2> = m.active_uv_map().unwrap().iter().map(|q| *q * scale + move_).collect(); m.set_uv("UVMap", v).unwrap(); m }
fn picture(b: &mut Builder, name: &str, n: u32, float: bool) -> Id<Image> {
    let mut i = Image::generated(name, n, n, [0.0; 4], float); let v: Vec<u8> = (0..n * n * 4).map(|k| if k % 4 == 3 { 255 } else { (k.wrapping_mul(2654435761) >> 21) as u8 }).collect();
    i.pixels = Some(if float { Pixels::F32(v.iter().map(|x| *x as f32 / 200.0).collect::<Vec<_>>().into()) } else { Pixels::U8(v.into()) }); b.doc.images.insert(i)
}

#[test]
fn pictures_match_up_to_and_past_their_borders() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } let mut b = Builder::new(); let imgs = [picture(&mut b, "bytes", 16, false), picture(&mut b, "floats", 7, true)];
    for (k, how) in ["Closest", "Linear", "Cubic"].iter().enumerate() { for (j, ext) in ["REPEAT", "EXTEND", "CLIP", "MIRROR"].iter().enumerate() {
        let m = single(&mut b, "ShaderNodeEmission", "Emission", &[], &[]); let e = b.doc.materials.get(m).unwrap().tree.nodes.keys().find(|k| k.contains("Emission")).unwrap().clone();
        let n = node(&mut b, m, "ShaderNodeTexImage", &[], &[("interpolation", (*how).into()), ("extension", (*ext).into())]); b.doc.materials.get_mut(m).unwrap().tree.nodes[&n].props.set_raw("image", DataRef::Image(imgs[(j + k) % 2])); wire(&mut b, m, &n, "Color", &e, "Color");
        b.add(uv(grid(0.9, 1), 3.2, -1.1), Some(m), Mat4::from_translation(Vec3::new(j as f32 - 1.5, k as f32 - 1.0, 0.0)));
    } }
    b.camera(Vec3::new(0.0, 0.0, 6.0), Vec3::new(0.0, 0.001, 0.0), 45.0); let s = b.build(); let o = RenderOptions { passes: vec![Pass::Combined], ..options(8) };
    let (g, c) = (crate::render(&s, &o, &|_| true).unwrap(), xen_render::render(&s, &o, &|_| true).unwrap()); let (g, c) = (&g.passes[&Pass::Combined], &c.passes[&Pass::Combined]); let (px, w, h) = sheet(&[show(g), show(c)], o.width, o.height, 2); save("pictures.png", &px, w, h);
    let off = g.iter().zip(c).filter(|(a, b)| (0..3).any(|k| (a[k] - b[k]).abs() > 0.004)).count(); assert!(off * 500 < g.len(), "{off} of {} pixels differ", g.len()); assert!(c.iter().filter(|p| p[0] + p[1] + p[2] > 0.05).count() > g.len() / 4);
}

#[test]
fn options_match() {
    let film = |b: &mut Builder| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2)), ("Roughness", 0.35.into())]); let caught = || { let mut s = stage(film); s.instances[0].visibility.shadow_catcher = true; s }; let held = || { let mut s = stage(film); s.instances[1].visibility.holdout = true; s }; let few = RenderOptions { passes: vec![Pass::Combined], ..options(64) };
    all(vec![
        ("no_ao_pass", stage(film), RenderOptions { passes: options(1).passes.into_iter().filter(|p| *p != Pass::Ao).collect(), ..options(64) }), ("combined", stage(film), few.clone()), ("crop", stage(film), RenderOptions { crop: Some([48, 24, 200, 120]), ..few.clone() }),
        ("adaptive", stage(film), RenderOptions { adaptive_threshold: Some(0.05), samples: 256, ..few.clone() }), ("clear_film", stage(film), RenderOptions { transparent_film: true, ..few.clone() }), ("clear_catcher", caught(), RenderOptions { transparent_film: true, ..few.clone() }), ("catcher", caught(), few.clone()),
        ("clear_glass", stage(|b| b.material("Test", &[("Transmission Weight", 1.0.into()), ("Roughness", 0.05.into())])), RenderOptions { transparent_film: true, transparent_glass: Some(0.1), ..few.clone() }), ("holdout", held(), RenderOptions { transparent_film: true, ..few.clone() }), ("catcher_denoised", caught(), RenderOptions { denoise: true, ..few.clone() }), ("denoised_crop", stage(film), RenderOptions { denoise: true, crop: Some([48, 24, 200, 120]), ..few.clone() }), ("denoised_passes", stage(film), RenderOptions { denoise: true, ..options(64) }),
    ]);
}

/// Lamps that light only some objects, or are shaded only by some; glowing objects too.
#[test]
fn light_linking_matches() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } use std::sync::Arc; let film = |b: &mut Builder| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2)), ("Roughness", 0.35.into())]); let o = RenderOptions { passes: vec![Pass::Combined], ..options(64) }; let plain = xen_render::render(&stage(film), &o, &|_| true).unwrap();
    let mut list = vec![];
    for (name, lamp, lights) in [("link_lamp", true, true), ("link_lamp_shade", true, false), ("link_glow", false, true), ("link_glow_shade", false, false)] {
        let mut s = stage(film); let ids: Arc<std::collections::BTreeSet<_>> = Arc::new(s.instances.iter().take(if lights { 2 } else { 1 }).map(|i| i.object).collect()); let m = if lamp { &mut s.lights[0].more } else { &mut s.instances[3].more }; if lights { m.receivers = Some(ids); } else { m.blockers = Some(ids); }
        // The linking has to change the picture, or the comparison says nothing.
        let k = xen_render::render(&s, &o, &|_| true).unwrap(); let (e, _) = error(&k.passes[&Pass::Combined], &plain.passes[&Pass::Combined], o.width as usize); assert!(e > 0.01, "{name} changes nothing: {e}"); list.push((name, s, o.clone()));
    } all(list);
}

/// Hair with a round section, points as spheres with attributes of their own, and Fast GI in both ways. Each must also change the picture.
#[test]
fn round_things_and_fast_gi_match() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } use std::sync::Arc; let film = |b: &mut Builder| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2)), ("Roughness", 0.35.into())]); let o = options(64); let w = o.width as usize;
    let differ = |name: &str, a: &EvalScene, x: &RenderOptions, b: &EvalScene, y: &RenderOptions| { let f = |s, o| xen_render::render(s, o, &|_| true).unwrap().passes[&Pass::Combined].clone(); let e = error(&f(a, x), &f(b, y), w).0; assert!(e > 0.002, "{name} changes nothing: {e}"); };
    // Strands that stand on the block, thick enough to see their section.
    let fur = |round: bool, see: bool| { let mut b = Builder::new(); let m = film(&mut b); room(&mut b, m); let h = b.material("Hair", &[("Base Color", col(0.3, 0.2, 0.1)), ("Roughness", 0.3.into()), ("Alpha", if see { 0.5 } else { 1.0 }.into())]); let n = node(&mut b, h, "ShaderNodeHairInfo", &[], &[]); wire(&mut b, h, &n, "Intercept", P, "Roughness");
        let (mut points, mut offsets, mut radii) = (vec![], vec![0u32], vec![]); for k in 0..60 { let a = k as f32 * 2.4; let r = 0.13 * (k as f32).sqrt(); for j in 0..5 { let t = j as f32 / 4.0; points.push(Vec3::new(r * a.cos() * (1.0 + 0.5 * t * t), r * a.sin() * (1.0 + 0.5 * t * t), 1.0 + 1.3 * t)); radii.push(0.05 * (1.0 - 0.8 * t)); } offsets.push(points.len() as u32); }
        let id = b.inst[1].0; b.strands.push((id, Strands { points, offsets, radii, material: Some(h), root_uv: vec![] })); let mut s = b.build(); if round { Arc::make_mut(&mut s.doc).scene.settings.entry("CyclesCurveRenderSettings".into()).or_insert_with(|| PropBag::new("CyclesCurveRenderSettings")).set_raw("shape", "THICK"); } s };
    differ("round hair", &fur(true, false), &o, &fur(false, false), &o);
    let balls = |on: bool| { let mut b = Builder::new(); let m = film(&mut b); let n = node(&mut b, m, "ShaderNodeAttribute", &[], &[("attribute_name", "tint".into())]); wire(&mut b, m, &n, "Color", P, "Base Color"); let i = node(&mut b, m, "ShaderNodeObjectInfo", &[], &[]); let _ = i; room(&mut b, m); let mut s = b.build();
        if on { let n = 400; let at: Vec<Vec3> = (0..n).map(|k| { let a = k as f32 * 2.4; Vec3::new(a.cos() * 0.09 * (k as f32).sqrt(), a.sin() * 0.09 * (k as f32).sqrt(), 1.1 + 0.4 * (a * 0.37).sin()) }).collect(); let mut p = Mesh::from_polygons("points", at, &[], Vec::<Vec<u32>>::new()).unwrap(); p.set_attr("radius", Domain::Point, AttrData::Float((0..n).map(|k| 0.03 + 0.05 * (k % 7) as f32 / 6.0).collect())).unwrap(); p.set_attr("tint", Domain::Point, AttrData::Float3((0..n).map(|k| Vec3::new((k % 5) as f32 / 4.0, (k % 3) as f32 / 2.0, 0.3)).collect())).unwrap(); s.instances[1].more.points = Some(Arc::new(p)); } s };
    differ("points", &balls(true), &o, &balls(false), &o);
    use xen_render::options::FastGi; let quick = |add| RenderOptions { fast_gi: Some(FastGi { add, bounces: 1, distance: 2.0, factor: 0.8 }), ao_distance: 2.0, ..o.clone() }; let s = stage(film); for add in [true, false] { differ("fast GI", &s, &quick(add), &s, &o); }
    all(vec![("round_hair", fur(true, false), o.clone()), ("round_see_through", fur(true, true), o.clone()), ("flat_hair", fur(false, false), o.clone()), ("points", balls(true), o.clone()), ("fast_gi_replace", stage(film), quick(false)), ("fast_gi_add", stage(film), quick(true)), ("fast_gi_add_plain", stage(film), RenderOptions { passes: vec![Pass::Combined], ..quick(true) })]);
}

/// Things that move, turn, bend and mirror under an open shutter, hair and points among them, and a camera that turns; rows read one after the other.
#[test]
fn motion_blur_matches() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } use std::sync::Arc; use xen_core::block::Motion; let o = RenderOptions { shutter: Some([-0.25, 0.25]), ..options(64) }; let still = RenderOptions { shutter: None, ..o.clone() }; let w = o.width as usize;
    let times = vec![-0.25f32, 0.0, 0.25]; let turn = |s: &mut EvalScene, n: usize, by: Mat4| { let m = s.instances[n].matrix; s.instances[n].more.motion = Some(Arc::new(Motion { times: times.clone(), matrices: vec![m * by.inverse(), m, m * by], positions: vec![] })); };
    let bend = |s: &mut EvalScene, n: usize| { let p = s.instances[n].mesh.positions.clone(); let at = |k: f32| Arc::new(p.iter().map(|v| *v + Vec3::new(v.z * 0.5 * k, 0.0, 0.3 * k * v.x)).collect::<Vec<_>>()); s.instances[n].more.motion = Some(Arc::new(Motion { times: times.clone(), matrices: vec![], positions: vec![at(-1.0), at(0.0), at(1.0)] })); };
    let film = |b: &mut Builder| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2)), ("Roughness", 0.3.into())]); let make = || stage(film);
    let mut list: Vec<(&str, EvalScene, RenderOptions)> = vec![];
    { let mut s = make(); turn(&mut s, 1, Mat4::from_translation(Vec3::new(0.3, 0.0, 0.1))); turn(&mut s, 2, Mat4::from_rotation_z(0.9)); list.push(("blur_objects", s, o.clone())); }
    { let mut s = make(); bend(&mut s, 2); let m = s.instances[1].matrix * Mat4::from_scale(Vec3::new(-1.0, 0.8, 1.0)); s.instances[1].matrix = m; turn(&mut s, 1, Mat4::from_rotation_y(0.6)); list.push(("blur_bend_mirror", s, o.clone())); }
    { let mut s = make(); turn(&mut s, 3, Mat4::from_rotation_x(0.8) * Mat4::from_translation(Vec3::X * 0.2)); list.push(("blur_glow", s, o.clone())); }
    { let mut s = make(); let c = s.camera.as_mut().unwrap(); let m = c.matrix; c.motion = Some(Motion { times: times.clone(), matrices: vec![m * Mat4::from_rotation_y(0.04), m, m * Mat4::from_rotation_y(-0.04)], positions: vec![] }); list.push(("blur_camera", s.clone(), o.clone())); turn(&mut s, 1, Mat4::from_translation(Vec3::new(0.3, 0.0, 0.1))); list.push(("blur_rolling", s, RenderOptions { rolling_shutter: Some(0.2), ..o.clone() })); }
    { let mut s = stage(|b| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2)), ("Subsurface Weight", 0.7.into()), ("Subsurface Scale", 0.3.into()), ("Alpha", 0.6.into())])); turn(&mut s, 1, Mat4::from_translation(Vec3::new(0.3, 0.0, 0.1))); turn(&mut s, 2, Mat4::from_rotation_z(0.5)); list.push(("blur_skin", s, o.clone())); }
    { let mut b = Builder::new(); let m = film(&mut b); room(&mut b, m); let (mut points, mut offsets, mut radii) = (vec![], vec![0u32], vec![]); for k in 0..40 { let a = k as f32 * 2.4; let r = 0.15 * (k as f32).sqrt(); for j in 0..4 { let t = j as f32 / 3.0; points.push(Vec3::new(r * a.cos(), r * a.sin(), 0.9 + 1.2 * t)); radii.push(0.05 * (1.0 - 0.8 * t)); } offsets.push(points.len() as u32); }
      let id = b.inst[1].0; b.strands.push((id, Strands { points, offsets, radii, material: Some(m), root_uv: vec![] })); let mut s = b.build(); turn(&mut s, 1, Mat4::from_rotation_y(0.3)); let at: Vec<Vec3> = (0..200).map(|k| { let a = k as f32 * 2.4; Vec3::new(a.cos() * 0.07 * (k as f32).sqrt(), a.sin() * 0.07 * (k as f32).sqrt(), 1.1) }).collect(); let mut p = Mesh::from_polygons("points", at, &[], Vec::<Vec<u32>>::new()).unwrap(); p.set_attr("radius", Domain::Point, AttrData::Float(vec![0.06; 200])).unwrap(); s.instances[2].more.points = Some(Arc::new(p)); turn(&mut s, 2, Mat4::from_rotation_z(0.4)); list.push(("blur_hair_points", s, o.clone())); }
    for (n, s, x) in &list { let f = |o| xen_render::render(s, o, &|_| true).unwrap().passes[&Pass::Combined].clone(); let e = error(&f(x), &f(&still), w).0; assert!(e > 0.002, "{n} changes nothing: {e}"); }
    all(list);
}

/// Every kind of camera, a mesh moved by its displacement, and a lamp with an IES profile.
#[test]
fn cameras_displacement_and_ies_match() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } let film = |b: &mut Builder| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2)), ("Roughness", 0.35.into())]); let o = RenderOptions { passes: vec![Pass::Combined, Pass::Position], ..options(32) }; let w = o.width as usize;
    let see = |props: &[(&str, PropValue)], blur: bool| { let mut s = stage(film); let c = s.camera.as_mut().unwrap(); for (k, v) in props { c.camera.props.set(k, v.clone()).unwrap(); } if blur { c.focus = Some(6.0); c.camera.dof.set("aperture_fstop", 0.1).unwrap(); c.camera.dof.set("aperture_blades", 5).unwrap(); } s };
    let pano = |k: &str| see(&[("type", "PANO".into()), ("panorama_type", PropValue::from(k))], false); let mut list: Vec<(&str, EvalScene, RenderOptions)> = vec![("cam_lens", see(&[], true), o.clone()), ("cam_ortho", see(&[("type", "ORTHO".into()), ("ortho_scale", 7.0.into())], false), o.clone())];
    for (n, k) in [("cam_equirect", "EQUIRECTANGULAR"), ("cam_cube", "EQUIANGULAR_CUBEMAP_FACE"), ("cam_mirror", "MIRRORBALL"), ("cam_equidist", "FISHEYE_EQUIDISTANT"), ("cam_equisolid", "FISHEYE_EQUISOLID"), ("cam_polynomial", "FISHEYE_LENS_POLYNOMIAL"), ("cam_cylinder", "CENTRAL_CYLINDRICAL")] { list.push((n, pano(k), o.clone())); }
    let bumps = stage(|b| { let m = film(b); let n = node(b, m, "ShaderNodeTexNoise", &[("Scale", 2.5.into())], &[]); let d = node(b, m, "ShaderNodeDisplacement", &[("Scale", 0.6.into())], &[]); wire(b, m, &n, "Fac", &d, "Height"); let q = b.doc.materials.get_mut(m).unwrap(); q.props.set("displacement_method", "DISPLACEMENT").unwrap(); let out = q.tree.nodes.keys().find(|k| k.contains("Output")).unwrap().clone(); q.tree.link_named(&d, "Displacement", &out, "Displacement").unwrap(); m }); list.push(("displaced", bumps, o.clone()));
    let file = std::env::temp_dir().join(format!("xen-gpu-{}.ies", std::process::id())); std::fs::write(&file, "IESNA\nTILT=NONE\n1 1000 2 4 1 1 2 0 0 0\n1 1 100\n0 20 40 180\n0\n1000 100 900 0\n").unwrap();
    let mut b = Builder::new(); let m = film(&mut b); room(&mut b, m); b.light("POINT", Mat4::from_translation(Vec3::new(-0.5, -2.0, 3.5)), &[("energy", 600.0.into())]); let id = *b.doc.lights.ids().last().unwrap(); let l = b.doc.lights.get_mut(id).unwrap(); l.use_nodes = true; let n = l.tree.add("ShaderNodeTexIES", None).unwrap(); l.tree.nodes[&n].props.set("mode", "EXTERNAL").unwrap(); l.tree.nodes[&n].props.set("filepath", file.to_str().unwrap()).unwrap(); let e = l.tree.add("ShaderNodeEmission", None).unwrap(); let out = l.tree.add("ShaderNodeOutputLight", None).unwrap(); l.tree.link_named(&n, "Fac", &e, "Strength").unwrap(); l.tree.link_named(&e, "Emission", &out, "Surface").unwrap(); list.push(("ies_lamp", b.build(), o.clone()));
    let plain = xen_render::render(&stage(film), &o, &|_| true).unwrap().passes[&Pass::Combined].clone(); for (n, s, x) in &list { let e = error(&xen_render::render(s, x, &|_| true).unwrap().passes[&Pass::Combined], &plain, w).0; assert!(e > 0.01, "{n} changes nothing: {e}"); }
    all(list); std::fs::remove_file(file).unwrap();
}

/// Fog, smoke, fire and glass that absorbs, around the camera too: even and uneven, by grids and by nodes, one in another, lit by every kind of light.
#[test]
fn volumes_match() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } use std::sync::Arc; use xen_core::block::{Motion, VolumeGrid}; let f = PropValue::Float; let o = RenderOptions { volume_bounces: 4, ..options(48) }; let w = o.width as usize;
    // A material with only a volume, or a volume under its surface.
    fn fog(b: &mut Builder, kind: &str, inputs: In, bare: bool) -> (Id<Material>, String) { let m = b.doc.new_material(kind); let n = node(b, m, kind, inputs, &[]); let t = &mut b.doc.materials.get_mut(m).unwrap().tree; let o = t.nodes.keys().find(|k| k.contains("Output")).unwrap().clone(); if bare { t.links.clear(); } t.link_named(&n, "Volume", &o, "Volume").unwrap(); (m, n) }
    fn noise(b: &mut Builder, m: Id<Material>, n: &str, scale: f64, to: &str) { let t = node(b, m, "ShaderNodeTexNoise", &[("Scale", scale.into())], &[]); let k = node(b, m, "ShaderNodeMath", &[], &[("operation", "MULTIPLY".into())]); b.doc.materials.get_mut(m).unwrap().tree.nodes[&k].inputs[1].default = PropValue::Float(4.0); wire(b, m, &t, "Fac", &k, "Value"); wire(b, m, &k, "Value", n, to); }
    let scatter = |b: &mut Builder| fog(b, "ShaderNodeVolumeScatter", &[("Density", 1.5.into()), ("Color", col(0.8, 0.6, 0.4)), ("Anisotropy", 0.4.into())], true).0;
    let mut list: Vec<(&str, EvalScene, RenderOptions)> = vec![("fog_even", stage(scatter), o.clone())];
    list.push(("fog_noise", stage(|b| { let (m, n) = fog(b, "ShaderNodeVolumePrincipled", &[("Color", col(0.7, 0.8, 0.9)), ("Anisotropy", f(-0.3))], true); noise(b, m, &n, 1.5, "Density"); m }), o.clone()));
    list.push(("fog_fire", stage(|b| fog(b, "ShaderNodeVolumePrincipled", &[("Density", f(0.6)), ("Blackbody Intensity", f(0.02)), ("Emission Strength", f(0.3)), ("Emission Color", col(1.0, 0.3, 0.1))], true).0), o.clone()));
    list.push(("fog_glass", stage(|b| { let (m, _) = fog(b, "ShaderNodeVolumeAbsorption", &[("Density", 1.0.into()), ("Color", col(0.3, 0.7, 0.4))], false); b.doc.materials.get_mut(m).unwrap().tree.nodes[P].set_input("Transmission Weight", 1.0).unwrap(); b.doc.materials.get_mut(m).unwrap().tree.nodes[P].set_input("Roughness", 0.1).unwrap(); m }), o.clone()));
    for (name, how) in [("fog_by_distance", "DISTANCE"), ("fog_by_lamp", "EQUIANGULAR")] { list.push((name, stage(|b| { let (m, n) = fog(b, "ShaderNodeVolumeScatter", &[("Density", 1.5.into())], true); noise(b, m, &n, 1.0, "Density"); b.doc.materials.get_mut(m).unwrap().props.set_raw("cycles.volume_sampling", PropValue::from(how)); m }), o.clone())); }
    // Thin fog everywhere with a spot, a sun and the glowing ring; and one box of fog around the camera, others inside it.
    let world = |vary: bool| { let mut b = Builder::new(); let m = b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2))]); room(&mut b, m); b.light("SPOT", Mat4::from_translation(Vec3::new(-3.0, -2.0, 4.0)) * Mat4::from_rotation_y(-0.6), &[("energy", 400.0.into()), ("spot_size", 0.7.into())]); b.light("SUN", Mat4::from_rotation_x(0.6), &[("energy", 1.0.into())]);
        let k = b.doc.scene.world.unwrap(); let t = &mut b.doc.worlds.get_mut(k).unwrap().tree; let n = t.add("ShaderNodeVolumeScatter", None).unwrap(); t.nodes[&n].set_input("Density", 0.04).unwrap(); let out = t.nodes.keys().find(|k| k.contains("Output")).unwrap().clone(); t.link_named(&n, "Volume", &out, "Volume").unwrap(); if vary { let x = t.add("ShaderNodeTexNoise", None).unwrap(); let k = t.add("ShaderNodeMath", None).unwrap(); t.nodes[&k].props.set("operation", "MULTIPLY").unwrap(); t.nodes[&k].inputs[1].default = PropValue::Float(0.1); t.link_named(&x, "Fac", &k, "Value").unwrap(); t.link_named(&k, "Value", &n, "Density").unwrap(); } b.build() };
    list.push(("fog_world", world(false), o.clone())); list.push(("fog_world_noise", world(true), o.clone()));
    let around = |b: &mut Builder| { let m = scatter(b); let (thin, _) = fog(b, "ShaderNodeVolumeScatter", &[("Density", 0.05.into()), ("Color", col(0.5, 0.6, 1.0)), ("Anisotropy", 0.7.into())], true); room(b, m); b.add(cube(Vec3::splat(18.0)), Some(thin), Mat4::from_translation(Vec3::Z * 3.0)); };
    list.push(("fog_around", { let mut b = Builder::new(); around(&mut b); b.build() }, o.clone())); let mut s = { let mut b = Builder::new(); around(&mut b); b.build() }; s.instances[0].visibility.shadow_catcher = true; list.push(("fog_catcher", s, RenderOptions { passes: vec![Pass::Combined], ..o.clone() }));
    // Smoke from grids, scaled and turned, smooth and not.
    for (name, how) in [("smoke", "LINEAR"), ("smoke_smooth", "CUBIC")] {
        let mut b = Builder::new(); let (m, _) = fog(&mut b, "ShaderNodeVolumePrincipled", &[("Color", col(0.8, 0.8, 0.8)), ("Density", f(4.0)), ("Emission Strength", f(0.0))], true); room(&mut b, m); b.doc.materials.get_mut(m).unwrap().props.set_raw("cycles.volume_interpolation", PropValue::from(how)); let mut s = b.build(); let n = 14u32;
        let values: Vec<f32> = (0..n * n * n).map(|i| { let p = Vec3::new((i % n) as f32, (i / n % n) as f32, (i / n / n) as f32) / (n - 1) as f32 - 0.5; ((0.45 - p.length()) * 4.0).clamp(0.0, 1.0) * (0.5 + 0.5 * (p.x * 20.0).sin() * (p.z * 17.0).cos()) }).collect();
        for k in [1, 2] { let i = &mut s.instances[k]; i.mesh = Arc::new(Mesh::default()); i.materials = vec![Some(m)]; i.more.volumes = Some(Arc::new(vec![VolumeGrid { dims: [n; 3], matrix: Mat4::from_scale(Vec3::splat(2.0 / n as f32)) * Mat4::from_translation(Vec3::splat(-(n as f32) / 2.0)), values: Arc::new(values.clone()), ..Default::default() }])); } list.push((name, s, o.clone()));
    }
    { let mut s = stage(scatter); let m = s.instances[1].matrix; let t = Mat4::from_translation(Vec3::X * 0.4); s.instances[1].more.motion = Some(Arc::new(Motion { times: vec![-0.25, 0.25], matrices: vec![m * t.inverse(), m * t], positions: vec![] })); list.push(("fog_moving", s, RenderOptions { shutter: Some([-0.25, 0.25]), ..o.clone() })); }
    list.push(("fog_passes", stage(scatter), RenderOptions { passes: vec![Pass::Combined, Pass::VolumeDirect, Pass::VolumeIndirect, Pass::DiffuseDirect, Pass::DiffuseIndirect, Pass::Environment], ..o.clone() }));
    let plain = xen_render::render(&stage(|b| b.material("Test", &[("Base Color", col(0.7, 0.3, 0.2))])), &o, &|_| true).unwrap().passes[&Pass::Combined].clone(); for (n, s, x) in &list { let v = xen_render::render(s, &RenderOptions { samples: 8, ..x.clone() }, &|_| true).unwrap(); let e = error(&v.passes[&Pass::Combined], &plain, w).0; assert!(e > 0.02, "{n} shows no volume: {e}"); }
    all(list);
}

/// Every other pass: light by its way, groups, AOVs, mist, motion, Cryptomatte and what the denoiser is given. Pixel by pixel, all channels.
#[test]
fn passes_match() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } use std::sync::Arc; use xen_core::block::Motion;
    let film = |inputs: Vec<(&'static str, PropValue)>| move |b: &mut Builder| { let m = b.material("Test", &inputs); let n = node(b, m, "ShaderNodeTexChecker", &[("Scale", 6.0.into()), ("Color1", col(0.8, 0.3, 0.1)), ("Color2", col(0.1, 0.5, 0.7))], &[]); wire(b, m, &n, "Color", P, "Base Color"); let a = node(b, m, "ShaderNodeOutputAOV", &[], &[("aov_name", "tint".into())]); wire(b, m, &n, "Color", &a, "Color"); node(b, m, "ShaderNodeOutputAOV", &[("Value", 0.7.into())], &[("aov_name", "much".into())]); m };
    let setup = |mut s: EvalScene| { let ids: Vec<_> = [s.lights[0].object, s.instances[3].object].into(); let d = Arc::make_mut(&mut s.doc); d.objects.get_mut(ids[0]).unwrap().props.set_raw("lightgroup", "key"); d.objects.get_mut(ids[1]).unwrap().props.set_raw("lightgroup", "ring"); let w = d.scene.world.unwrap(); d.worlds.get_mut(w).unwrap().props.set_raw("lightgroup", "sky");
        // The ball moves, the block bends, the camera turns.
        let m = s.instances[1].matrix; let go = |k: f32| Mat4::from_translation(Vec3::new(0.2 * k, 0.0, 0.1 * k)) * m * Mat4::from_rotation_z(0.2 * k); s.instances[1].more.motion = Some(Arc::new(Motion { times: vec![-1.0, 0.0, 1.0], matrices: vec![go(-1.0), m, go(1.0)], positions: vec![] }));
        let p = s.instances[2].mesh.positions.clone(); let bent = |k: f32| Arc::new(p.iter().map(|v| *v + Vec3::X * (v.z * 0.3 * k)).collect::<Vec<_>>()); s.instances[2].more.motion = Some(Arc::new(Motion { times: vec![-1.0, 0.0, 1.0], matrices: vec![], positions: vec![bent(-1.0), bent(0.0), bent(1.0)] }));
        let c = s.camera.as_mut().unwrap(); let m = c.matrix; c.motion = Some(Motion { times: vec![-1.0, 0.0, 1.0], matrices: vec![m * Mat4::from_rotation_y(0.02), m, m * Mat4::from_rotation_y(-0.03)], positions: vec![] }); s };
    let mut passes = vec![Pass::Combined, Pass::Mist, Pass::Vector, Pass::DenoisingDepth, Pass::DenoisingNormal, Pass::DenoisingSpecular, Pass::DenoisingRoughness, Pass::Noisy, Pass::Samples]; passes.extend(xen_render::passes::LIGHT); passes.extend((0..3).map(Pass::LightGroup)); passes.extend((0..2).map(Pass::Aov)); for k in 0..3 { passes.extend((0..3).map(|l| Pass::Crypto(k, l))); }
    let o = RenderOptions { passes, light_groups: ["key", "ring", "sky"].map(String::from).to_vec(), aovs: vec![("tint".into(), true), ("much".into(), false)], mist: [4.0, 8.0, 2.0], ..options(32) }; let mut bad = String::new(); let mut filled = std::collections::HashSet::new();
    // Mean relative difference, each number counting for at most 1, so that no single huge one hides the others.
    let apart = |a: &[[f32; 4]], b: &[[f32; 4]]| -> f64 { a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| if a == b { 0.0 } else { ((a - b).abs() / (b.abs() + 0.01)).min(1.0) as f64 }).sum::<f64>() / a.len() as f64 / 4.0 }; let caught = |mut s: EvalScene| { s.instances[0].visibility.shadow_catcher = true; s };
    for (name, s, o) in [("rough", setup(stage(film(vec![("Roughness", 0.4.into()), ("Metallic", 0.3.into())]))), o.clone()), ("see_through", setup(stage(film(vec![("Alpha", 0.4.into())]))), o.clone()), ("glass", setup(stage(film(vec![("Transmission Weight", 0.8.into()), ("Roughness", 0.1.into())]))), RenderOptions { transparent_film: true, ..o.clone() }), ("skin", setup(stage(film(vec![("Subsurface Weight", 0.6.into()), ("Subsurface Scale", 0.3.into())]))), o.clone()), ("pane", { let mut s = setup(stage(film(vec![("Transmission Weight", 1.0.into()), ("Roughness", 0.5.into())]))); let mut p = s.instances[4].clone(); p.materials = s.instances[1].materials.clone(); p.matrix = Mat4::from_translation(Vec3::new(1.0, -3.0, 2.2)) * Mat4::from_rotation_x(1.2) * Mat4::from_scale(Vec3::splat(0.12)); s.instances.push(p); s }, o.clone()), ("caught", caught(setup(stage(film(vec![])))), o.clone()), ("sky", { let mut s = setup(stage(film(vec![("Metallic", 1.0.into()), ("Roughness", 0.05.into())]))); s.instances.truncate(4); s }, o.clone())] {
        let t = std::time::Instant::now(); let g = crate::render(&s, &o, &|_| true).unwrap(); let tg = t.elapsed(); let t = std::time::Instant::now(); let k = xen_render::render(&s, &o, &|_| true).unwrap(); println!("SAME {name}: gpu {tg:.2?} cpu {:.2?}", t.elapsed()); let seeds = xen_render::render(&s, &RenderOptions { seed: 7, ..o.clone() }, &|_| true).unwrap(); assert_eq!(g.passes.keys().collect::<Vec<_>>(), k.passes.keys().collect::<Vec<_>>()); let mut shown = vec![]; let mut line = String::new();
        for (p, a) in &g.passes { let b = &k.passes[p];
            let e = if let Pass::Crypto(..) = p { // Names where they weigh something, and the weights.
                let off = a.iter().zip(b).filter(|(a, b)| [0, 2].iter().any(|&i| (a[i + 1] - b[i + 1]).abs() > 0.01 || b[i + 1] > 0.02 && a[i].to_bits() != b[i].to_bits() && (b[1] - b[3]).abs() > 0.02)).count(); off as f64 / a.len() as f64
            } else { apart(a, b) }; let other = if matches!(p, Pass::Crypto(..)) { 0.0 } else { apart(b, &seeds.passes[p]) }; let empty = b.iter().all(|v| (0..3).all(|i| (v[i] - b[0][i]).abs() < 1e-4));
            if e > 0.002 { bad += &format!("{name} {p:?}: {e:.5}\n"); } line += &format!(" {p:?} {e:.0e}/{other:.0e}{}", if empty { " EMPTY" } else { "" });
            if !empty { filled.insert(*p); }
            if other > 1e-5 && e > 0.3 * other { bad += &format!("{name} {p:?}: {e:.1e}, no nearer than another seed: {other:.1e}\n"); } shown.push((*p, a, b)); }
        println!("SAME {name}:{line}"); let show2 = |f: &[[f32; 4]]| -> Vec<[u8; 4]> { show(&f.iter().map(|p| p.map(|x| x.abs())).collect::<Vec<_>>()) }; let sheets: Vec<_> = shown.iter().filter(|x| !matches!(x.0, Pass::Combined | Pass::Samples | Pass::Noisy | Pass::Crypto(..))).flat_map(|x| [show2(x.1), show2(x.2)]).collect(); let (px, w, h) = sheet(&sheets, o.width, o.height, 8); save(&format!("passes_{name}.png"), &px, w, h);
        // Passes without anything in them would say nothing.
        for p in [Pass::Mist, Pass::Vector, Pass::DiffuseDirect, Pass::DiffuseIndirect, Pass::GlossyDirect, Pass::Aov(0), Pass::Aov(1), Pass::LightGroup(0), Pass::LightGroup(1), Pass::Crypto(0, 0)] { if name != "caught" { assert!(k.passes[&p].iter().any(|v| v[0].abs() + v[1].abs() > 0.05), "{name} {p:?} is empty"); } }
    }
    for p in &o.passes { if !matches!(p, Pass::Samples | Pass::VolumeDirect | Pass::VolumeIndirect | Pass::Crypto(..)) { assert!(filled.contains(p), "{p:?} is empty in all scenes"); } }
    assert!(bad.is_empty(), "{bad}");
}

#[test]
fn time_limits_and_stops_hold() {
    if !gpu() || !crate::available().unwrap().ray_query { return; } let s = stage(|b| b.material("Test", &[])); let o = RenderOptions { passes: vec![Pass::Combined], ..options(1 << 20) };
    let t = std::time::Instant::now(); let f = crate::render(&s, &RenderOptions { time_limit: Some(std::time::Duration::from_secs(4)), ..o.clone() }, &|_| true).unwrap(); assert!(t.elapsed().as_secs() < 40 && f.passes[&Pass::Combined].iter().all(|p| p.iter().all(|x| x.is_finite())));
    // The picture so far comes back, and the caller hears that it is done, as from the CPU renderer.
    let seen = std::cell::RefCell::new(vec![]); crate::render(&s, &o, &|x| { seen.borrow_mut().push(x); seen.borrow().len() < 3 }).unwrap(); let seen = seen.into_inner(); assert!(seen.len() == 4 && seen[2] < 0.5 && seen[3] == 1.0, "{seen:?}");
    assert!(crate::render(&s, &RenderOptions { width: 0, ..o }, &|_| true).is_err());
}

#[test]
fn bakes_match() {
    use xen_render::bake::*; if !gpu() || !crate::available().unwrap().ray_query { return; }
    let mut b = Builder::new(); let skin = b.material("Skin", &[("Base Color", col(0.8, 0.3, 0.2)), ("Roughness", 0.4.into())]); let glow = b.material("Glow", &[("Emission Color", col(0.2, 0.7, 1.0)), ("Emission Strength", 2.0.into()), ("Metallic", 0.5.into())]);
    // A checker drives the colour, so that values vary within a face.
    let n = node(&mut b, skin, "ShaderNodeTexChecker", &[("Scale", 9.0.into()), ("Color1", col(0.8, 0.3, 0.1))], &[]); wire(&mut b, skin, &n, "Color", P, "Base Color");
    let low = b.add(grid(2.0, 4), None, Mat4::IDENTITY); let high = [b.add(sphere(48, 24, 0.7), Some(skin), Mat4::from_translation(Vec3::new(0.1, 0.0, -0.3))), b.add(torus(0.8, 0.15, 48, 16), Some(glow), Mat4::IDENTITY)];
    b.light("AREA", Mat4::from_translation(Vec3::new(1.0, -1.0, 3.0)) * Mat4::from_rotation_x(0.3), &[("energy", 100.0.into()), ("size", 1.0.into())]); let s = b.build(); let mut bad = String::new();
    // Shadow divides by the light without the other objects: where that is nearly none, one texel can be in the thousands and drown all others.
    for from in [true, false] { for kind in [BakeKind::Combined, BakeKind::Ao, BakeKind::Normal, BakeKind::Position, BakeKind::Uv, BakeKind::Roughness, BakeKind::Emit, BakeKind::Diffuse, BakeKind::Glossy, BakeKind::Transmission, BakeKind::Shadow, BakeKind::Environment] {
        let o = BakeOptions { kind, selected_to_active: from, cage_extrusion: if from { 0.8 } else { 0.0 }, samples: 32, margin: 4, ..Default::default() }; let (active, others) = if from { (low, &high[..]) } else { (high[0], &[][..]) };
        let (mut g, mut c) = (BakeTarget::new(96, 96), BakeTarget::new(96, 96)); let a = crate::bake(&s, active, others, &mut g, &o).unwrap(); let k = bake(&s, active, others, &mut c, &o).unwrap();
        assert_eq!((a.texels, a.covered, a.missed), (k.texels, k.covered, k.missed), "{kind:?}"); assert_eq!(g.baked, c.baked); assert!(g.pixels.iter().flatten().all(|x| x.is_finite()));
        let (mut d, mut t) = (0.0, 0.0); for (a, b) in g.pixels.iter().zip(&c.pixels) { for i in 0..4 { let top = if kind == BakeKind::Shadow { 4.0 } else { f32::INFINITY }; let (a, b) = (a[i].min(top), b[i].min(top)); d += (a - b).abs() as f64; t += b.abs() as f64; } } println!("SAME bake {kind:?} from others {from}: {:.4} %", d / t * 100.0); if d > t * 0.005 { bad += &format!("{kind:?} {from}: {} of {}\n", d, t); }
    } }
    // A coarse ball with some sharp edges: rays follow the normals of its corners.
    let mut b = Builder::new(); let mut m = sphere(12, 6, 1.0); let n = m.edges.len(); m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool((0..n).map(|i| i % 5 == 0).collect())).unwrap(); let low = b.add(m, None, Mat4::IDENTITY); let high = b.add(sphere(64, 32, 1.05), None, Mat4::from_rotation_x(0.3) * Mat4::from_scale(Vec3::new(1.0, 0.9, 1.0))); let s = b.build();
    for kind in [BakeKind::Normal, BakeKind::Position] {
        let o = BakeOptions { kind, selected_to_active: true, cage_extrusion: 0.3, samples: 4, ..Default::default() }; let (mut g, mut c) = (BakeTarget::new(128, 128), BakeTarget::new(128, 128)); crate::bake(&s, low, &[high], &mut g, &o).unwrap(); bake(&s, low, &[high], &mut c, &o).unwrap();
        let off = g.pixels.iter().zip(&c.pixels).filter(|(a, b)| (0..4).any(|k| (a[k] - b[k]).abs() > 1e-3)).count(); println!("SAME bake sharp {kind:?}: {off} texels differ"); assert!(off < 20 && g.baked.iter().any(|b| *b));
    }
    assert!(bad.is_empty(), "{bad}");
}
