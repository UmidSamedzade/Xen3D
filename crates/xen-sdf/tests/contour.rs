mod common;
use common::*;
use xen_core::Vec3;
use xen_sdf::{to_quads, Grid};

fn noise_grid(seed: u64, n: usize, levels: bool) -> Grid {
    let mut r = Rng(seed);
    let values = (0..n * n * n).map(|_| if levels { [-1.0, 0.0, 1.0][(r.next() * 3.0) as usize % 3] } else { r.next() - 0.5 }).collect();
    Grid::new(Vec3::ZERO, 1.0, [n, n, n], values).unwrap()
}

/// White noise is nothing but ambiguous cells, thin sheets and pinches, including exact zeros and saddles.
#[test]
fn random_fields_are_closed_and_manifold() {
    for seed in 1..40 {
        for levels in [false, true] {
            let m = to_quads(&noise_grid(seed * 7919, 3 + seed as usize % 14, levels), 0.0, 0.0).unwrap();
            if m.faces_len() == 0 { continue; }
            assert_manifold(&m, &format!("seed {seed} levels {levels}"));
            assert!(m.volume() > 0.0, "seed {seed}: volume {}", m.volume());
        }
    }
    let big = to_quads(&noise_grid(5, 48, false), 0.0, 0.0).unwrap();
    assert_manifold(&big, "48^3 noise");
}

#[test]
fn random_fields_stay_manifold_when_adapted() {
    for seed in 1..10 {
        let m = to_quads(&noise_grid(seed * 31, 12, false), 0.0, 1.0).unwrap();
        assert_manifold(&m, &format!("adapted seed {seed}"));
    }
}

#[test]
fn sphere_has_its_volume_area_and_topology() {
    let n = 101; let h = 0.025;
    let g = Grid::from_fn(Vec3::splat(-1.25), h, [n; 3], |p| p.length() - 1.0);
    let m = to_quads(&g, 0.0, 0.0).unwrap();
    assert_manifold(&m, "sphere");
    let pi = std::f64::consts::PI;
    assert!((m.volume() / (4.0 * pi / 3.0) - 1.0).abs() < 2e-3, "volume {}", m.volume());
    assert!((m.area() / (4.0 * pi) - 1.0).abs() < 5e-3, "area {}", m.area());
    assert_eq!(m.verts_len() as i64 - m.edges_len() as i64 + m.faces_len() as i64, 2);
    let worst = m.positions.iter().map(|p| (p.length() - 1.0).abs()).fold(0.0, f32::max);
    assert!(worst < 0.1 * h, "vertex off the sphere by {worst}");
    // Another iso value is another radius.
    let o = to_quads(&g, 0.1, 0.0).unwrap();
    assert!((o.volume() / (4.0 * pi / 3.0 * 1.331) - 1.0).abs() < 2e-3);
}

#[test]
fn adaptivity_drops_vertices_within_its_bound() {
    let g = Grid::from_fn(Vec3::splat(-1.25), 0.025, [101; 3], |p| (p.abs() - Vec3::new(1.0, 0.7, 0.5)).max(Vec3::ZERO).length() + (p.abs() - Vec3::new(1.0, 0.7, 0.5)).max_element().min(0.0) - 0.1);
    let full = to_quads(&g, 0.0, 0.0).unwrap();
    let thin = to_quads(&g, 0.0, 0.5).unwrap();
    assert_manifold(&thin, "adapted box");
    assert!(thin.verts_len() * 4 < full.verts_len(), "{} of {}", thin.verts_len(), full.verts_len());
    assert!((thin.volume() / full.volume() - 1.0).abs() < 2e-3);
    let worst = thin.positions.iter().map(|p| { let q = p.abs() - Vec3::new(1.0, 0.7, 0.5); (q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - 0.1).abs() }).fold(0.0, f32::max);
    assert!(worst < 0.025 * 0.6, "moved {worst}");
    assert_eq!(self_intersections(&thin, 0.1), 0);
}

/// A wall of less than a voxel still gives closed surfaces wherever samples fall inside it.
#[test]
fn thin_walls_and_the_grid_border_close() {
    let g = Grid::from_fn(Vec3::splat(-1.0), 0.1, [21; 3], |p| (p.dot(Vec3::new(0.3, 0.5, 0.81).normalize())).abs() - 0.03);
    let m = to_quads(&g, 0.0, 0.0).unwrap();
    assert_manifold(&m, "thin tilted wall");
    let solid = to_quads(&Grid::new(Vec3::ZERO, 1.0, [4, 5, 6], vec![-1.0; 120]).unwrap(), 0.0, 0.0).unwrap();
    assert_manifold(&solid, "all inside");
    assert!(solid.volume() > 60.0 && solid.volume() < 120.0);
    assert_eq!(to_quads(&Grid::new(Vec3::ZERO, 1.0, [4, 4, 4], vec![1.0; 64]).unwrap(), 0.0, 0.0).unwrap().faces_len(), 0);
}

#[test]
fn same_result_on_any_thread_count() {
    let g = noise_grid(11, 30, false);
    let run = |n| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| (to_quads(&g, 0.0, 0.0).unwrap(), to_quads(&g, 0.0, 0.8).unwrap()));
    assert_eq!(run(1), run(7));
}

#[test]
fn bad_input_is_an_error() {
    assert!(Grid::new(Vec3::ZERO, 1.0, [2, 2, 2], vec![0.0; 7]).is_err());
    assert!(Grid::new(Vec3::ZERO, 0.0, [1, 1, 1], vec![0.0]).is_err());
    assert!(Grid::new(Vec3::ZERO, 1.0, [1, 1, 1], vec![f32::NAN]).is_err());
    let g = Grid::new(Vec3::ZERO, 1.0, [2, 2, 2], vec![1.0; 8]).unwrap();
    assert!(to_quads(&g, 0.0, 2.0).is_err());
}
