//! Scenes whose results are known without a reference renderer.
#![allow(clippy::possible_missing_else, clippy::needless_range_loop)] // dense lines, as in the crate
use std::sync::Arc;
use xen_core::*;
use xen_render::{bake::*, *};
struct Set { doc: Document, instances: Vec<EvalInstance>, lights: Vec<EvalLight>, camera: Option<EvalCamera> }
impl Set {
    fn new() -> Self { let mut doc = Document::new(); let c = doc.scene.settings.get_mut("CyclesRenderSettings").unwrap(); for (k, v) in [("use_adaptive_sampling", PropValue::Bool(false)), ("use_denoising", PropValue::Bool(false))] { c.set(k, v).unwrap(); } Self { doc, instances: vec![], lights: vec![], camera: None } }
    fn mesh(&mut self, name: &str, m: Mesh, matrix: Mat4) -> Id<Object> { let m = Arc::new(m); let d = self.doc.meshes.insert(m.clone()); let object = self.doc.add_object(name, ObjectData::Mesh(d)); self.instances.push(EvalInstance { object, mesh: m, strands: None, matrix, materials: vec![], visibility: Default::default(), hide_render: false, random: 0.0 }); object }
    fn done(self) -> EvalScene { EvalScene { frame: 1.0, instances: self.instances, lights: self.lights, camera: self.camera, doc: Arc::new(self.doc) } }
}
/// A square of side 2 facing up, with the whole sheet as its UV map.
fn square(uv: impl Fn(f32, f32) -> Vec2) -> Mesh {
    let p = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]; let mut m = Mesh::from_polygons("square", p.map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec(), &[], [vec![0u32, 1, 2, 3]]).unwrap(); m.set_uv("UVMap", p.map(|(x, y)| uv(x * 0.5 + 0.5, y * 0.5 + 0.5)).to_vec()).unwrap(); m
}
fn full(x: f32, y: f32) -> Vec2 { Vec2::new(x, y) }
fn lit() -> (EvalScene, RenderOptions) {
    // A point light of 100 W, 2 m above grey ground (0.8), seen from straight above it.
    let mut s = Set::new(); s.mesh("ground", square(full), Mat4::from_scale(Vec3::splat(50.0))); let l = s.doc.new_light("l", "POINT").unwrap(); let q = s.doc.lights.get_mut(l).unwrap(); q.props.set("energy", PropValue::Float(100.0)).unwrap(); q.props.set("shadow_soft_size", PropValue::Float(0.0)).unwrap(); let light = q.clone();
    let object = s.doc.add_object("l", ObjectData::Light(l)); s.lights.push(EvalLight { object, light, matrix: Mat4::from_translation(Vec3::Z * 2.0), visibility: Default::default(), hide_render: false });
    let c = s.doc.new_camera("c"); let q = s.doc.cameras.get_mut(c).unwrap(); q.props.set("type", PropValue::Str("ORTHO".into())).unwrap(); q.props.set("ortho_scale", PropValue::Float(0.02)).unwrap(); let camera = q.clone(); let object = s.doc.add_object("c", ObjectData::Camera(c)); s.camera = Some(EvalCamera { object, camera, matrix: Mat4::from_translation(Vec3::Z * 5.0), focus: None });
    let s = s.done(); let mut o = RenderOptions::from_scene(&s); (o.width, o.height, o.samples) = (24, 16, 8); (s, o)
}
#[test]
fn a_point_light_gives_its_watts_and_passes_tell_the_truth() {
    let (s, mut o) = lit(); o.passes = vec![Pass::Combined, Pass::Depth, Pass::Normal, Pass::Position, Pass::Albedo, Pass::Uv]; let f = render(&s, &o, &|_| true).unwrap();
    // Radiance = albedo / pi * watts / (4 pi d^2).
    let want = 0.8 / std::f32::consts::PI * 100.0 / (4.0 * std::f32::consts::PI * 4.0); let mid = 8 * 24 + 12; let near = |p: Pass, v: [f32; 3], e: f32| { let g = f.passes[&p][mid]; for k in 0..3 { assert!((g[k] - v[k]).abs() < e, "{p:?}: {g:?}, not {v:?}"); } };
    near(Pass::Combined, [want; 3], want * 0.002); near(Pass::Normal, [0.0, 0.0, 1.0], 1e-4); near(Pass::Position, [0.0; 3], 2e-3); near(Pass::Albedo, [0.8; 3], 2e-3); near(Pass::Uv, [0.5, 0.5, 1.0], 1e-3); let d = f.passes[&Pass::Depth][mid][0]; assert!((d - 5.0).abs() < 1e-3, "{d}");
}
#[test]
fn any_number_of_threads_gives_the_same_bits() {
    let (s, mut o) = lit(); o.adaptive_threshold = Some(0.05); o.samples = 64; let run = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| render(&s, &o, &|_| true).unwrap().passes[&Pass::Combined].iter().flatten().map(|x| x.to_bits()).collect::<Vec<_>>()); assert_eq!(run(1), run(7));
}
#[test]
fn stopping_and_bad_input_do_not_panic() {
    let (s, mut o) = lit(); o.samples = 512; assert!(render(&s, &o, &|_| false).unwrap().stats.stopped); o.width = 0; assert!(render(&s, &o, &|_| true).is_err()); let e = Set::new().done(); let mut o = RenderOptions::from_scene(&e); (o.width, o.height) = (8, 8); assert!(render(&e, &o, &|_| true).is_err());
}
/// Low square, and a tilted one 0.1 above it.
fn tilted() -> (EvalScene, Id<Object>, Id<Object>, Vec3) {
    let mut s = Set::new(); let low = s.mesh("low", square(full), Mat4::IDENTITY); let r = Mat4::from_rotation_y(0.2); let high = s.mesh("high", square(full), Mat4::from_translation(Vec3::Z * 0.1) * r * Mat4::from_scale(Vec3::splat(2.0))); (s.done(), low, high, r.transform_vector3(Vec3::Z))
}
fn from(kind: BakeKind) -> BakeOptions { BakeOptions { kind, selected_to_active: true, cage_extrusion: 0.5, samples: 4, margin: 0, ..Default::default() } }
#[test]
fn normals_from_a_tilted_square() {
    let (s, low, high, n) = tilted();
    for (o, want) in [(from(BakeKind::Normal), n), (BakeOptions { normal_g: Axis::NegY, normal_r: Axis::PosZ, ..from(BakeKind::Normal) }, Vec3::new(n.z, -n.y, n.z)), (BakeOptions { normal_space: NormalSpace::Object, ..from(BakeKind::Normal) }, n)] {
        let mut t = BakeTarget::new(16, 16); let st = bake(&s, low, &[high], &mut t, &o).unwrap(); assert_eq!((st.texels, st.covered, st.missed, st.overlapped), (256, 256, 0, 0)); for p in &t.pixels { for k in 0..3 { assert!((p[k] - (want[k] * 0.5 + 0.5)).abs() < 1e-4, "{p:?} {want}"); } }
    }
}
#[test]
fn short_rays_miss_and_are_counted() {
    // The tilted square lies between 0.1 -+ 0.2 above the low one; rays start at 0.5 and may go 0.4: only what is above 0.1 is met.
    let (s, low, high, _) = tilted(); let mut t = BakeTarget::new(32, 32); let st = bake(&s, low, &[high], &mut t, &BakeOptions { max_ray_distance: 0.4, samples: 1, ..from(BakeKind::Position) }).unwrap(); assert_eq!((st.covered, st.missed), (512, 512)); assert!(t.pixels.iter().zip(&t.baked).all(|(p, b)| if *b { p[2] >= 0.099 } else { *p == [0.0; 4] }));
}
#[test]
fn occlusion_only_from_the_listed_objects() {
    // Under an endless lid no light gets in; without it in the list all does.
    let mut s = Set::new(); let low = s.mesh("low", square(full), Mat4::IDENTITY); let lid = s.mesh("lid", square(full), Mat4::from_translation(Vec3::Z * 0.01) * Mat4::from_scale(Vec3::splat(1e3))); let s = s.done(); let run = |occ: Vec<Id<Object>>| { let mut t = BakeTarget::new(8, 8); bake(&s, low, &[], &mut t, &BakeOptions { kind: BakeKind::Ao, occluders: Some(occ), margin: 0, ..Default::default() }).unwrap(); t.pixels.iter().map(|p| p[0]).sum::<f32>() / 64.0 };
    assert!(run(vec![lid]) < 0.01); assert_eq!(run(vec![]), 1.0);
}
#[test]
fn several_parts_share_a_sheet() {
    let half = |x0: f32| square(move |x, y| Vec2::new(x0 + x * 0.25, 0.25 + y * 0.5)); let mut s = Set::new(); let a = s.mesh("a", half(0.125), Mat4::IDENTITY); let b = s.mesh("b", half(0.625), Mat4::from_translation(Vec3::X * 5.0)); let s = s.done(); let mut t = BakeTarget::new(32, 32); let o = |margin| BakeOptions { kind: BakeKind::Uv, clear: false, margin, samples: 1, ..Default::default() };
    let st = bake(&s, a, &[], &mut t, &o(16)).unwrap(); assert_eq!((st.covered, st.overwritten), (128, 0)); let first = t.clone(); let st = bake(&s, b, &[], &mut t, &o(16)).unwrap(); assert_eq!((st.covered, st.overwritten), (128, 0));
    // The second part and its margin leave the first part's texels alone; each texel holds its own UV.
    for i in 0..32 * 32 { if first.baked[i] { assert_eq!(t.pixels[i], first.pixels[i]); } if t.baked[i] { let want = [(i % 32) as f32 / 32.0 + 1.0 / 64.0, (i / 32) as f32 / 32.0 + 1.0 / 64.0]; assert!((t.pixels[i][0] - want[0]).abs() < 1e-5 && (t.pixels[i][1] - want[1]).abs() < 1e-5); } }
    assert_eq!(bake(&s, a, &[], &mut t, &o(0)).unwrap().overwritten, 128);
}
#[test]
fn margins_grow_by_straight_steps() {
    let mut s = Set::new(); let a = s.mesh("a", square(|x, y| Vec2::new(0.25 + x * 0.5, 0.25 + y * 0.5)), Mat4::IDENTITY); let s = s.done(); let mut t = BakeTarget::new(16, 16); bake(&s, a, &[], &mut t, &BakeOptions { kind: BakeKind::Uv, margin: 3, margin_type: MarginType::Extend, samples: 1, ..Default::default() }).unwrap();
    for y in 0..16i32 { for x in 0..16i32 { let d = |v: i32| (4 - v).max(v - 11).max(0); let on = d(x) + d(y) <= 3; assert_eq!(t.pixels[(y * 16 + x) as usize][3], if on { 1.0 } else { 0.0 }, "{x} {y}"); } }
}
#[test]
fn trouble_with_the_uv_map_is_reported() {
    let mut s = Set::new(); let flat = s.mesh("flat", square(|_, _| Vec2::splat(0.5)), Mat4::IDENTITY); let none = s.mesh("none", Mesh::from_polygons("n", vec![Vec3::ZERO, Vec3::X, Vec3::Y], &[], [vec![0u32, 1, 2]]).unwrap(), Mat4::IDENTITY);
    let mut two = Mesh::from_polygons("two", vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z], &[], [vec![0u32, 1, 2], vec![0, 1, 3]]).unwrap(); two.set_uv("UVMap", [Vec2::ZERO, Vec2::X, Vec2::Y].repeat(2)).unwrap(); let two = s.mesh("two", two, Mat4::IDENTITY); let s = s.done(); let o = BakeOptions { kind: BakeKind::Uv, samples: 1, ..Default::default() }; let mut t = BakeTarget::new(16, 16);
    assert_eq!(bake(&s, flat, &[], &mut t, &o).unwrap().no_uv_faces, vec![0]); assert!(bake(&s, none, &[], &mut t, &o).is_err()); let st = bake(&s, two, &[], &mut t, &o).unwrap(); assert!(st.overlapped > 100 && st.overlapped == st.texels, "{st:?}");
}
/// High poly: half of the square at 0.1 (x < edge), the other half at 0.2.
#[test]
fn texel_centres_or_whole_texels() {
    let mut s = Set::new(); let low = s.mesh("low", square(full), Mat4::IDENTITY); let edge = -1.0 + 8.24 / 8.0; let (l, r) = ((edge + 1.0) * 0.5, (1.0 - edge) * 0.5);
    let a = s.mesh("a", square(full), Mat4::from_translation(Vec3::new(-1.0 + l, 0.0, 0.1)) * Mat4::from_scale(Vec3::new(l, 1.0, 1.0))); let b = s.mesh("b", square(full), Mat4::from_translation(Vec3::new(1.0 - r, 0.0, 0.2)) * Mat4::from_scale(Vec3::new(r, 1.0, 1.0))); let s = s.done();
    let mid = |antialias| { let mut t = BakeTarget::new(16, 16); bake(&s, low, &[a, b], &mut t, &BakeOptions { kind: BakeKind::Uv, samples: 256, antialias, ..from(BakeKind::Uv) }).unwrap(); (0..16).map(|y| t.pixels[y * 16 + 8][0]).sum::<f32>() / 16.0 };
    // Texel 8 spans the edge: its centre sees only the right half, whose UV starts at 0 there; averaged, 24 % come from the left one, whose UV ends at 1.
    let centre = 0.26 / 7.76; assert!((mid(false) - centre).abs() < 1e-3, "{}", mid(false)); let mean = 0.24 * (1.0 - 0.12 / 8.24) + 0.76 * (0.38 / 7.76); assert!((mid(true) - mean).abs() < 0.02, "{} {mean}", mid(true));
}
#[test]
fn adjacent_margins_close_the_corners() {
    // A margin of 3 reaches 4 texels straight and as far as 2 a + 3 b <= 8 allows across.
    let mut s = Set::new(); let a = s.mesh("a", square(|x, y| Vec2::new(0.25 + x * 0.5, 0.25 + y * 0.5)), Mat4::IDENTITY); let s = s.done(); let mut t = BakeTarget::new(16, 16); bake(&s, a, &[], &mut t, &BakeOptions { kind: BakeKind::Uv, margin: 3, samples: 1, ..Default::default() }).unwrap();
    for y in 0..16i32 { for x in 0..16i32 { let d = |v: i32| (4 - v).max(v - 11).max(0); let (p, q) = (d(x).max(d(y)), d(x).min(d(y))); assert_eq!(t.pixels[(y * 16 + x) as usize][3], if 2 * (p - q) + 3 * q <= 8 { 1.0 } else { 0.0 }, "{x} {y}"); } }
}
