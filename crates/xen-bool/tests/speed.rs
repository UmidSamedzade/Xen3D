//! Times of the contest jobs. Run in release: cargo test --release -p xen-bool --test speed -- --nocapture
mod common;
use common::*;
use xen_bool::*;
use xen_core::*;

fn best(what: &str, n: usize, f: impl Fn() -> Mesh) -> Mesh { let mut t = f64::MAX; let mut m = Mesh::default(); for _ in 0..n { let s = std::time::Instant::now(); m = f(); t = t.min(s.elapsed().as_secs_f64()); } println!("{what}: {:.1} ms, {} faces", t * 1e3, m.faces_len()); m }
#[test]
fn contest_jobs() {
    let o = BoolOptions::default(); let n = std::env::var("RUNS").ok().and_then(|x| x.parse().ok()).unwrap_or(5);
    for (what, seg, rings) in [("two spheres of 65k triangles", 256, 128), ("two spheres of 100k triangles", 316, 159)] {
        let (a, b) = (sphere([0.0; 3], 1.0, seg, rings), sphere([0.3, 0.2, 0.1], 1.0, seg, rings)); let m = best(what, n, || boolean(&a, &[(&b, Mat4::IDENTITY)], BoolOp::Difference, &o).unwrap()); assert_closed(&m);
        let i = boolean(&a, &[(&b, Mat4::IDENTITY)], BoolOp::Intersect, &o).unwrap(); close(m.volume() + i.volume(), a.volume(), 1e-5, "volume");
    }
    // The plate of tests/speed/jobs.py: 200 holes of 24 sides, once as 200 meshes and once as one.
    let plate = cuboid([-1.0, -1.0, -0.05], [1.0, 1.0, 0.05]); let l: Vec<Mesh> = (0..200).map(|i| moved(&cylinder(0.03, -0.15, 0.15, 24), Mat4::from_translation(Vec3::new(-0.95 + 1.9 * (i % 20) as f32 / 19.0, -0.9 + 1.8 * (i / 20) as f32 / 9.0, 0.0)))).collect(); let r: Vec<(&Mesh, Mat4)> = l.iter().map(|m| (m, Mat4::IDENTITY)).collect();
    let m = best("200 holes in a plate", n, || boolean(&plate, &r, BoolOp::Difference, &o).unwrap()); assert_closed(&m); assert_eq!(m.verts_len(), 8 + 200 * 48);
    let one = joined(&l); let m = best("200 holes, cutters joined", n, || boolean(&plate, &[(&one, Mat4::IDENTITY)], BoolOp::Difference, &o).unwrap()); assert_eq!(m.verts_len(), 8 + 200 * 48);
}
