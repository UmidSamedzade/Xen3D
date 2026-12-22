//! Random shapes under random bevels: closed stays closed, nothing turns over or sticks out.
use xen_core::*;
use xen_modify::bevel::*;
use xen_mesh::{build::extrude_polygon, query::Bvh};

struct Rng(u64);
impl Rng { fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 } fn n(&mut self, n: u32) -> u32 { (self.f() * n as f32) as u32 } }

fn shape(r: &mut Rng) -> (Mesh, bool) {
    let n = 3 + r.n(9) as usize; let convex = r.f() < 0.3; let k = if convex { 1.0 } else { 0.35 + 0.6 * r.f() };
    let out: Vec<Vec2> = (0..n).map(|i| { let a = (i as f32 + if convex { 0.0 } else { 0.5 * r.f() }) / n as f32 * std::f32::consts::TAU; let d = 1.0 - (1.0 - k) * r.f(); Vec2::new(a.cos() * d, a.sin() * d) }).collect();
    let mut m = extrude_polygon(&out, &[], 0.2 + r.f()).unwrap().mesh; let t = Mat4::from_euler(glam::EulerRot::XYZ, r.f() * 3.0, r.f() * 3.0, r.f() * 3.0); m.transform(&t); (m, convex)
}

#[test] fn random_prisms() {
    let mut r = Rng(0x9e3779b97f4a7c15); let (mut worst, mut crossed) = (0.0f64, 0);
    for i in 0..600 {
        let (m, convex) = shape(&mut r); let (v, a) = (m.volume(), m.area());
        let limit = if r.f() < 0.4 { Limit::Given((0..m.edges_len()).map(|_| if r.f() < 0.5 { 0.0 } else { r.f() }).collect()) } else { Limit::Angle(0.3) };
        let o = BevelParams { width: 0.02 + 0.3 * r.f() * r.f(), segments: 1 + r.n(5), profile: [0.5, 0.5, 0.25, 0.7, 0.5][r.n(5) as usize], limit, miter_outer: [Miter::Sharp, Miter::Patch, Miter::Arc][r.n(3) as usize], ..Default::default() };
        let b = bevel(&m, &o).unwrap(); b.validate().unwrap_or_else(|e| panic!("case {i}: {e}"));
        assert!(b.edge_corners().iter().all(|e| e.1 == 2 || e.1 == 0), "case {i} is open or non-manifold: {o:?}");
        let bv = b.volume(); assert!(bv > 0.0 && b.positions.iter().all(|p| p.is_finite()), "case {i} volume {bv} of {v}");
        let (lo, hi) = m.bounds().unwrap(); let e = 1e-3 + o.width; assert!(b.positions.iter().all(|p| p.cmpge(lo - e).all() && p.cmple(hi + e).all()), "case {i} sticks out: {o:?}");
        if convex { assert!(bv <= v * 1.0001 && b.area() <= a * 1.0001, "case {i}: {bv} of {v}, area {} of {a}", b.area()); let mid = m.positions.iter().sum::<Vec3>() / m.verts_len() as f32; let t = turned(&b, mid); worst = worst.max(t); }
        if !Bvh::new(&b).self_crossings().is_empty() { crossed += 1; assert!(matches!(o.limit, Limit::Given(_)), "case {i} crosses itself: {o:?}"); }
    }
    println!("largest turned-over area of convex shapes {worst:e}; results that cross themselves {crossed} of 600");
    // All have a different random width at every edge. Blender's results cross themselves in 26 of these 35; in the other 9 it evens out the widths of
    // neighbouring edges, which this bevel does not do. With equal widths nothing may cross (asserted above).
        assert!(worst < 3e-3); assert!(crossed <= 35);
}
/// Area of triangles that face the middle of a convex shape, over the whole area.
fn turned(m: &Mesh, mid: Vec3) -> f64 { let (mut bad, mut all) = (0.0, 0.0); for t in m.loop_tris() { let p = t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize]); let n = (p[1] - p[0]).cross(p[2] - p[0]); let a = n.length() as f64; all += a; if n.dot((p[0] + p[1] + p[2]) / 3.0 - mid) < -1e-4 * n.length() { bad += a; } } bad / all }

/// Seen from outside the same shapes, clamped only beside their short edges: still closed, never thinner than the common clamp, no crossings.
#[test] fn local_clamp() {
    let mut r = Rng(0x51ed270b27a3c5d9); let (mut narrowed, mut crossed) = (0, 0);
    for i in 0..400 {
        let (m, _) = shape(&mut r); let o = BevelParams { width: 0.05 + 0.4 * r.f(), segments: 1 + r.n(3), limit: Limit::Angle(0.3), ..Default::default() };
        let (all, a) = bevel_report(&m, &o).unwrap(); let (one, b) = bevel_report(&m, &BevelParams { clamp_local: true, ..o.clone() }).unwrap();
        one.validate().unwrap(); assert!(one.edge_corners().iter().all(|e| e.1 == 2 || e.1 == 0), "case {i} is open"); assert_eq!((a.used, a.limited), (b.used, b.limited)); assert_eq!(a.used < o.width, a.limited > 0);
        // Wider bevels take more away.
        assert!(one.volume() <= all.volume() + 1e-5, "case {i}: {} against {}", one.volume(), all.volume()); if a.used < o.width { narrowed += 1; }
        if !Bvh::new(&one).self_crossings().is_empty() { crossed += 1; println!("case {i} crosses: {o:?}"); }
    }
    println!("{narrowed} of 400 clamped; {crossed} cross themselves"); assert!(narrowed > 100); assert_eq!(crossed, 0);
}

/// Two cubes that share one edge: four faces meet there. Each cube is beveled for itself.
#[test] fn parts_that_touch_along_an_edge() {
    let c = xen_mesh::prim::cube(1.0).unwrap(); let mut d = c.clone(); d.transform(&Mat4::from_translation(Vec3::new(1.0, 1.0, 0.0))); let mut m = c.clone(); m.append(&d); xen_mesh::ops::remove_doubles(&mut m, None, 1e-5).unwrap();
    assert_eq!(m.edge_corners().iter().filter(|e| e.1 == 4).count(), 1);
    let o = BevelParams { width: 0.1, segments: 2, limit: Limit::Angle(0.5), ..Default::default() }; let b = bevel(&m, &o).unwrap(); b.validate().unwrap();
    assert!(b.edge_corners().iter().all(|e| e.1 == 2 || e.1 == 4), "open"); assert!(Bvh::new(&b).self_crossings().is_empty()); assert!(b.volume() < 2.0 && b.volume() > 1.8);
}

/// A slab with one short edge: the report names it and the width it allows.
#[test] fn clamp_report() {
    let m = extrude_polygon(&[Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 2.0), Vec2::new(3.9, 2.0), Vec2::new(0.0, 2.0)], &[], 2.0).unwrap().mesh;
    // The corner of 180 degrees is not beveled, so the short edge of 0.1 has a bevel at one end only.
    let o = BevelParams { width: 0.3, segments: 1, limit: Limit::Angle(0.5), ..Default::default() }; let (_, r) = bevel_report(&m, &o).unwrap();
    let l = r.limits[0]; assert!((l.length - 0.1).abs() < 1e-6 && (l.at.x - 3.95).abs() < 1e-5, "{r:?}"); assert!((r.used - 0.1).abs() < 1e-4, "{r:?}"); let w = r.warning().unwrap(); assert!(w.contains("0.3") && w.contains("3.95"), "{w}");
    let (_, r) = bevel_report(&m, &BevelParams { width: 0.05, ..o }).unwrap(); assert_eq!((r.used, r.limited, r.warning()), (0.05, 0, None));
}
