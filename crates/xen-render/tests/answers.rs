//! Scenes whose results are known without a reference renderer.
#![allow(clippy::possible_missing_else, clippy::needless_range_loop)] // dense lines, as in the crate
use std::sync::Arc;
use xen_core::*;
use xen_render::{bake::*, *};
struct Set { doc: Document, instances: Vec<EvalInstance>, lights: Vec<EvalLight>, camera: Option<EvalCamera> }
impl Set {
    fn new() -> Self { let mut doc = Document::new(); let c = doc.scene.settings.get_mut("CyclesRenderSettings").unwrap(); for (k, v) in [("use_adaptive_sampling", PropValue::Bool(false)), ("use_denoising", PropValue::Bool(false))] { c.set(k, v).unwrap(); } Self { doc, instances: vec![], lights: vec![], camera: None } }
    fn mesh(&mut self, name: &str, m: Mesh, matrix: Mat4) -> Id<Object> { let m = Arc::new(m); let d = self.doc.meshes.insert(m.clone()); let object = self.doc.add_object(name, ObjectData::Mesh(d)); self.instances.push(EvalInstance { more: Default::default(), object, mesh: m, strands: None, matrix, materials: vec![], visibility: Default::default(), hide_render: false, random: 0.0 }); object }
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
    let object = s.doc.add_object("l", ObjectData::Light(l)); s.lights.push(EvalLight { more: Default::default(), object, light, matrix: Mat4::from_translation(Vec3::Z * 2.0), visibility: Default::default(), hide_render: false });
    let c = s.doc.new_camera("c"); let q = s.doc.cameras.get_mut(c).unwrap(); q.props.set("type", PropValue::Str("ORTHO".into())).unwrap(); q.props.set("ortho_scale", PropValue::Float(0.02)).unwrap(); let camera = q.clone(); let object = s.doc.add_object("c", ObjectData::Camera(c)); s.camera = Some(EvalCamera { motion: None, object, camera, matrix: Mat4::from_translation(Vec3::Z * 5.0), focus: None });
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
    // Where no face adjoins, a margin of 3 reaches 2 texels straight and as far as 2 a + 3 b <= 5 allows across, measured in Blender (4 reach 3, 8 reach 5, 32 reach 17).
    let mut s = Set::new(); let a = s.mesh("a", square(|x, y| Vec2::new(0.25 + x * 0.5, 0.25 + y * 0.5)), Mat4::IDENTITY); let s = s.done(); let mut t = BakeTarget::new(16, 16); bake(&s, a, &[], &mut t, &BakeOptions { kind: BakeKind::Uv, margin: 3, samples: 1, ..Default::default() }).unwrap();
    for y in 0..16i32 { for x in 0..16i32 { let d = |v: i32| (4 - v).max(v - 11).max(0); let (p, q) = (d(x).max(d(y)), d(x).min(d(y))); assert_eq!(t.pixels[(y * 16 + x) as usize][3], if 2 * (p - q) + 3 * q <= 5 { 1.0 } else { 0.0 }, "{x} {y}"); } }
}

/// A cube's six islands: how many texels stay empty around them, against Blender's own bakes. Where four islands meet, small holes close and big ones do not.
#[test]
fn margins_between_islands_leave_as_much_as_blender() {
    let p: Vec<Vec3> = (0..8).map(|k| Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32) * 2.0 - 1.0).collect(); let faces = vec![[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    for (margin, gap, blender) in [(4, 0.02f32, 0usize), (6, 0.02, 0), (8, 0.03, 0), (4, 0.03, 2160), (8, 0.04, 576), (4, 0.05, 9264), (8, 0.05, 2880), (16, 0.08, 2304)] {
        let mut m = Mesh::from_polygons("cube", p.clone(), &[], faces.clone()).unwrap(); m.set_uv("UVMap", (0..6).flat_map(|q| { let (x, y) = ((q % 3) as f32 / 3.0, (q / 3) as f32 / 2.0); let (a, b, c, d) = (x + gap, x + 1.0 / 3.0 - gap, y + gap, y + 0.5 - gap); [Vec2::new(a, c), Vec2::new(b, c), Vec2::new(b, d), Vec2::new(a, d)] }).collect()).unwrap();
        let mut s = Set::new(); let a = s.mesh("a", m, Mat4::IDENTITY); let s = s.done(); let mut t = BakeTarget::new(192, 192); bake(&s, a, &[], &mut t, &BakeOptions { kind: BakeKind::Position, margin, samples: 1, ..Default::default() }).unwrap();
        let empty = t.pixels.iter().filter(|p| p[3] == 0.0).count(); println!("margin {margin} gap {gap}: {empty} empty, Blender {blender}"); assert!(empty.abs_diff(blender) <= blender / 5, "margin {margin} gap {gap}: {empty} empty, Blender {blender}");
    }
}

/// Equal meshes share one tree. Building it must not wait for itself when the threads pick up each other's work.
#[test]
fn many_equal_meshes_do_not_hang() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let n = 48u32; let at = |x: u32, y: u32| y * (n + 1) + x; let points: Vec<Vec3> = (0..=n).flat_map(|y| (0..=n).map(move |x| Vec3::new(x as f32, y as f32, ((x * 7 + y * 3) % 5) as f32 * 0.1))).collect();
        let faces: Vec<Vec<u32>> = (0..n).flat_map(|y| (0..n).map(move |x| vec![at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)])).collect();
        for _ in 0..60 {
            xen_render::geom::clear_cache(); let mut s = Set::new();
            for i in 0..64 { s.mesh("m", Mesh::from_polygons("m", points.clone(), &[], faces.clone()).unwrap(), Mat4::from_translation(Vec3::X * 60.0 * i as f32)); }
            let mut p = xen_render::scene::Prepared::with(&s.done(), &RenderOptions::default(), false, false, &|_| true).unwrap(); p.build_trees(); tx.send(()).unwrap();
        }
    });
    for round in 0..60 { rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap_or_else(|_| panic!("round {round} hangs")); }
}

/// Rays leave along split normals when some edges are sharp, and along the mean ones of the vertices when none or all are (as in Blender).
#[test]
fn sharp_edges_steer_the_rays() {
    let p: Vec<Vec3> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().flat_map(|&(x, y)| [Vec3::new(x, y, -2.0), Vec3::new(x, y, 0.0)]).collect(); let faces = [vec![1u32, 3, 5, 7], vec![0, 6, 4, 2], vec![0, 2, 3, 1], vec![2, 4, 5, 3], vec![4, 6, 7, 5], vec![6, 0, 1, 7]];
    let drift = |sharp: &dyn Fn(bool) -> bool| {
        let mut m = Mesh::from_polygons("box", p.clone(), &[], faces.clone()).unwrap(); let mut uv = vec![Vec2::ZERO; 24]; uv[1].x = 1.0; uv[2] = Vec2::ONE; uv[3].y = 1.0; m.set_uv("UVMap", uv).unwrap();
        let e = m.edges.iter().map(|e| sharp(e[0] % 2 == 1 && e[1] % 2 == 1)).collect(); m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(e)).unwrap();
        let mut s = Set::new(); let low = s.mesh("low", m, Mat4::IDENTITY); let high = s.mesh("high", square(full), Mat4::from_translation(Vec3::Z * 0.2) * Mat4::from_scale(Vec3::splat(4.0))); let mut t = BakeTarget::new(16, 16);
        bake(&s.done(), low, &[high], &mut t, &from(BakeKind::Position)).unwrap(); assert!(t.baked.iter().all(|b| *b)); let k = 15; (t.pixels[k][0] - (k as f32 + 0.5) / 8.0 + 1.0).abs()
    };
    assert!(drift(&|top| top) < 1e-4); assert!(drift(&|_| false) > 0.05); assert!(drift(&|_| true) > 0.05);
}
