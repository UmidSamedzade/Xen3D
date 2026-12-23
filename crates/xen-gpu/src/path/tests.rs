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
/// Renders with both and compares: within 2 % everywhere on average, brightness within 1 %.
fn same(name: &str, s: &EvalScene, o: &RenderOptions) -> String {
    let t = std::time::Instant::now(); let g = crate::render(s, o, &|_| true).unwrap_or_else(|e| panic!("{name}: {e}")); let tg = t.elapsed(); let t = std::time::Instant::now(); let k = xen_render::render(s, o, &|_| true).unwrap(); let tk = t.elapsed(); let mut bad = String::new(); let mut worst = (0.0, String::new());
    for (q, v) in &g.passes { let (e, r) = error(v, &k.passes[q], o.width as usize); if e > worst.0 { worst = (e, format!("{q:?}")); }
        if e > 0.02 || (r - 1.0).abs() > 0.01 { bad += &format!(" {q:?} e {e:.4} b {r:.4}"); } }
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
