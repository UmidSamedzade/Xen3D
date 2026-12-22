mod common;
use common::*;
use xen_core::*;
use xen_gpu::preview::*;

fn scene() -> EvalScene {
    let mut b = Builder::new();
    let img = b.doc.images.insert({ let mut i = Image::generated("tex", 64, 64, [0.0; 4], false); let px: Vec<u8> = (0..64 * 64).flat_map(|k| { let (x, y) = (k % 64, k / 64); if (x / 8 + y / 8) % 2 == 0 { [230, 60, 40, 255] } else { [250, 230, 200, 255] } }).collect(); i.pixels = Some(Pixels::U8(px.into())); i });
    let red = b.material("textured", &[("Roughness", 0.35f32.into())]);
    { let t = &mut b.doc.materials.get_mut(red).unwrap().tree; let x = t.add("ShaderNodeTexImage", None).unwrap(); t.nodes[&x].props.set_raw("image", DataRef::Image(img)); t.link_named(&x, "Color", "Principled BSDF", "Base Color").unwrap(); }
    let gold = b.material("gold", &[("Base Color", [1.0f32, 0.6, 0.15, 1.0].into()), ("Metallic", 1.0f32.into()), ("Roughness", 0.25f32.into())]);
    let glow = b.material("glow", &[("Emission Color", [0.1f32, 0.8, 1.0, 1.0].into()), ("Emission Strength", 1.0f32.into())]);
    b.add(grid(6.0, 6), None, Mat4::IDENTITY);
    let mut c = cube(Vec3::ONE); c.set_attr("uv_seam", Domain::Edge, AttrData::Bool((0..12).map(|i| i % 3 == 0).collect())).unwrap(); c.set_attr("sharp_edge", Domain::Edge, AttrData::Bool((0..12).map(|i| i % 3 == 1).collect())).unwrap();
    b.add(c, Some(red), Mat4::from_translation(Vec3::new(-1.4, 0.0, 0.5)));
    b.add(sphere(48, 24, 0.6), Some(gold), Mat4::from_scale_rotation_translation(Vec3::new(-1.0, 1.0, 1.0), Quat::IDENTITY, Vec3::new(0.0, 0.0, 0.6)));
    b.add(torus(0.5, 0.18, 48, 16), Some(glow), Mat4::from_translation(Vec3::new(1.4, 0.0, 0.18)));
    b.camera(Vec3::new(3.0, -5.0, 3.0), Vec3::new(0.0, 0.0, 0.4), 50.0);
    b.build()
}
fn px(p: &Picture, w: u32, x: u32, y: u32) -> [u8; 4] { p[(y * w + x) as usize] }

#[test]
fn every_style_and_overlay_draws() {
    if !gpu() { return; }
    let s = scene(); let mut pv = Preview::new(&s).unwrap(); let mut all = vec![]; let base = PreviewOptions { width: 640, height: 460, ..Default::default() };
    for style in [Style::Solid, Style::Matcap, Style::Wire, Style::Normals, Style::FaceOrientation, Style::Uv, Style::Material, Style::Albedo, Style::Id, Style::MaterialId, Style::Depth] { all.push(pv.render(&[View::SceneCamera], &PreviewOptions { style, ..base.clone() }).unwrap().remove(0)); }
    all.push(pv.render(&[View::SceneCamera], &PreviewOptions { style: Style::Matcap, matcap: Matcap::Zebra, ..base.clone() }).unwrap().remove(0));
    for i in 0..all.len() { for j in 0..i { assert_ne!(all[i], all[j], "styles {i} and {j} look the same"); } }
    let (p, w, h) = sheet(&all, 640, 460, 4); save("styles.png", &p, w, h);
    let o = Overlays { sharp: true, seam: true, open: true, axes: true, grid: true, bounds: true, names: true, ..Default::default() };
    let mut two = pv.render(&[View::SceneCamera], &PreviewOptions { overlays: o, ..base.clone() }).unwrap();
    two.extend(pv.render(&[View::SceneCamera], &PreviewOptions { xray: 0.35, overlays: Overlays { sharp: true, ..Default::default() }, ..base.clone() }).unwrap());
    two.extend(pv.render(&[View::Axis(Axis::Front), View::Axis(Axis::Top)], &PreviewOptions { overlays: Overlays { ruler: true, bounds: true, grid: true, ..Default::default() }, ..base }).unwrap());
    let (p, w, h) = sheet(&two, 640, 460, 2); save("overlays.png", &p, w, h);
}

#[test]
fn pixels_are_where_geometry_says() {
    if !gpu() { return; }
    // A 1 x 1 x 1 cube and nothing else, seen from the front in 2 m: it covers the middle half exactly.
    let mut b = Builder::new(); b.add(cube(Vec3::ONE), None, Mat4::IDENTITY); let s = b.build();
    let look = |rot: Quat| View::Free { matrix: Mat4::from_rotation_translation(rot, rot * Vec3::Z * 5.0), size: 2.0, ortho: true };
    let front = look(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    let o = PreviewOptions { width: 200, height: 200, style: Style::Id, ..Default::default() };
    let p = render_views(&s, std::slice::from_ref(&front), &o).unwrap().remove(0);
    let id = id_legend(&s)[0].2; let lit = p.iter().filter(|c| **c == id).count(); assert_eq!(lit, 100 * 100, "covered pixels");
    assert_eq!((px(&p, 200, 50, 50), px(&p, 200, 149, 149), px(&p, 200, 49, 100), px(&p, 200, 150, 100)), (id, id, [0, 0, 0, 255], [0, 0, 0, 255]));
    // Front faces blue; inside out, red; a mirrored object still faces out.
    let colour = |s: &EvalScene| px(&render_views(s, std::slice::from_ref(&front), &PreviewOptions { style: Style::FaceOrientation, ..o.clone() }).unwrap()[0], 200, 100, 100);
    let c = colour(&s); assert!(c[2] > 2 * c[0], "{c:?}");
    let mut f = s.clone(); std::sync::Arc::make_mut(&mut f.instances[0].mesh).flip_faces(None); let c = colour(&f); assert!(c[0] > 2 * c[2], "{c:?}");
    let mut m = s.clone(); m.instances[0].matrix = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)); let c = colour(&m); assert!(c[2] > 2 * c[0], "{c:?}");
    // World normals: the front face looks along -Y, also when mirrored.
    for s in [&s, &m] { let n = px(&render_views(s, std::slice::from_ref(&front), &PreviewOptions { style: Style::Normals, ..o.clone() }).unwrap()[0], 200, 100, 100); assert!((0..4).all(|k| n[k].abs_diff([128, 0, 128, 255][k]) <= 1), "{n:?}"); }
    // Transparent background, hidden objects.
    let t = render_views(&s, std::slice::from_ref(&front), &PreviewOptions { style: Style::Solid, background: Background::Transparent, ..o.clone() }).unwrap().remove(0); assert_eq!((px(&t, 200, 10, 10)[3], px(&t, 200, 100, 100)[3]), (0, 255));
    let mut h = s.clone(); h.instances[0].hide_render = true; assert!(render_views(&h, &[front], &o).unwrap()[0].iter().all(|c| *c == [0, 0, 0, 255]));
}

#[test]
fn texture_is_upright() {
    if !gpu() { return; }
    // Left half red, top right white, bottom right blue; seen from above, u goes right and v up.
    let mut b = Builder::new(); let mut i = Image::generated("t", 2, 2, [0.0; 4], false); i.pixels = Some(Pixels::U8(vec![255, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0, 255, 255, 255, 255, 255].into())); let i = b.doc.images.insert(i);
    let m = b.material("m", &[]); let t = &mut b.doc.materials.get_mut(m).unwrap().tree; let x = t.add("ShaderNodeTexImage", None).unwrap(); t.nodes[&x].props.set_raw("image", DataRef::Image(i)); t.link_named(&x, "Color", "Principled BSDF", "Base Color").unwrap();
    b.add(grid(2.0, 1), Some(m), Mat4::IDENTITY); let s = b.build();
    let p = render_views(&s, &[View::Free { matrix: Mat4::from_translation(Vec3::Z * 3.0), size: 2.0, ortho: true }], &PreviewOptions { width: 100, height: 100, style: Style::Albedo, ..Default::default() }).unwrap().remove(0);
    for (at, c) in [((25, 25), [255, 0, 0]), ((25, 75), [255, 0, 0]), ((75, 25), [0, 0, 255]), ((75, 75), [255, 255, 255])] { let q = px(&p, 100, at.0, at.1); assert!((0..3).all(|k| q[k].abs_diff(c[k]) <= 45), "{at:?} {q:?}"); }
}

#[test]
fn bad_requests_say_why() {
    if !gpu() { return; }
    let s = Builder::new().build();
    let e = render(&s, &PreviewOptions::default()).unwrap_err().to_string(); assert!(e.contains("no active camera"), "{e}");
    assert!(render(&s, &PreviewOptions { view: View::Axis(Axis::Top), width: 0, ..Default::default() }).is_err());
    assert_eq!(render(&s, &PreviewOptions { view: View::Axis(Axis::Top), width: 64, height: 64, ..Default::default() }).unwrap().len(), 4096);
}

#[test]
fn a_million_triangles_in_time() {
    if !gpu() { return; }
    let mut b = Builder::new(); b.add(sphere(1000, 501, 1.0), None, Mat4::IDENTITY); let s = b.build();
    let t = std::time::Instant::now(); let mut p = Preview::new(&s).unwrap(); println!("upload of 1M triangles: {:?}", t.elapsed());
    let view = [View::Orbit { azimuth: 30.0, elevation: 25.0, ortho: false }];
    for (name, o) in [("solid", PreviewOptions::default()), ("wire", PreviewOptions { style: Style::Wire, ..Default::default() }), ("x-ray", PreviewOptions { xray: 0.3, ..Default::default() })] {
        p.render(&view, &o).unwrap(); let best = (0..5).map(|_| { let t = std::time::Instant::now(); let r = p.render(&view, &o).unwrap(); assert_eq!(r[0].len(), 1600 * 1152); t.elapsed() }).min().unwrap();
        println!("{name}: {best:?} a frame"); assert!(best.as_millis() < 250, "{name} took {best:?}");
    }
}

#[test]
fn hair_draws_where_it_grows() {
    if !gpu() { return; }
    // A brush of thick upright hairs on a square, seen from the front: dark gaps apart, the band above the square is filled, and nothing beside it.
    let mut b = Builder::new(); let m = b.material("Hair", &[("Base Color", PropValue::Floats(vec![0.9, 0.2, 0.1, 1.0]))]); let o = b.add(grid(1.0, 2), None, Mat4::IDENTITY); let (mut points, mut offsets) = (vec![], vec![0u32]);
    for i in 0..400 { let p = Vec3::new((i % 20) as f32 / 19.0 - 0.5, (i / 20) as f32 / 19.0 - 0.5, 0.0); for k in 0..6 { points.push(p + Vec3::Z * (k as f32 * 0.1)); } offsets.push(points.len() as u32); }
    let n = points.len(); b.strands.push((o, Strands { offsets, points, radii: vec![0.03; n], material: Some(m), root_uv: vec![Vec2::ZERO; 400] })); let s = b.build();
    let o = PreviewOptions { width: 200, height: 200, style: Style::Material, background: Background::Color([0.0, 0.0, 0.0]), view: View::Axis(Axis::Front), outline: false, ..Default::default() };
    let px = render(&s, &o).unwrap(); save("hair.png", &px, 200, 200); let red = |x: usize, y: usize| { let p = px[y * 200 + x]; p[0] > 40 && p[0] > p[2] };
    let all = (0..200 * 200).filter(|i| red(i % 200, i / 200)).count(); let columns: Vec<usize> = (0..200).filter(|&x| (0..200).any(|y| red(x, y))).collect(); let rows: Vec<usize> = (0..200).filter(|&y| (0..200).any(|x| red(x, y))).collect();
    let (w, h) = (columns.len() as f32, rows.len() as f32); assert!((w / h - 1.06 / 0.5).abs() < 0.12, "{w} x {h}"); assert!(all as f32 > 0.95 * w * h, "{all} of {}", w * h);
}
