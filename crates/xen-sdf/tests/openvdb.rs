//! The same procedural fields meshed here and by Blender's bundled OpenVDB (fixtures/openvdb.json).
use xen_core::Vec3;
use xen_sdf::{to_quads, Grid};

fn sphere(x: f32, y: f32, z: f32) -> f32 { (x * x + y * y + z * z).sqrt() - 1.0 }

/// As `bracket` in openvdb_reference.py, in the same single-precision steps.
fn bracket(x: f32, y: f32, z: f32) -> f32 {
    let (qx, qy, qz) = (x.abs() - 0.9, y.abs() - 0.55, z.abs() - 0.12);
    let (px, py, pz) = (qx.max(0.0), qy.max(0.0), qz.max(0.0));
    let plate = (px * px + py * py + pz * pz).sqrt() + qx.max(qy).max(qz).min(0.0) - 0.06;
    let boss = (((x - 0.35) * (x - 0.35) + y * y).sqrt() - 0.34).max((z - 0.2).abs() - 0.3);
    let k = 0.12f32;
    let t = (k - (plate - boss).abs()).max(0.0) / k;
    let mut d = plate.min(boss) - t * t * k * 0.25;
    d = d.max(0.17 - ((x - 0.35) * (x - 0.35) + y * y).sqrt());
    d = d.max(0.13 - ((x + 0.55) * (x + 0.55) + y * y).sqrt());
    d.max(-((x + 0.1).abs() - 0.015).max(y.abs() - 0.4))
}

#[test]
fn uniform_meshing_agrees_with_openvdb() {
    let want: serde_json::Value = serde_json::from_str(include_str!("fixtures/openvdb.json")).unwrap();
    for (name, f) in [("sphere", sphere as fn(f32, f32, f32) -> f32), ("bracket", bracket)] {
        let w = &want[name];
        let n = w["n"].as_u64().unwrap() as usize;
        let h = 2.5f32 / (n - 1) as f32;
        let at = |i: usize| i as f32 * h - 1.25;
        let values = (0..n * n * n).map(|i| f(at(i % n), at(i / n % n), at(i / (n * n))).clamp(-3.0 * h, 3.0 * h)).collect();
        // OpenVDB's positions start at the first sample.
        let m = to_quads(&Grid::new(Vec3::ZERO, h, [n; 3], values).unwrap(), 0.0, 0.0).unwrap();
        assert_eq!(m.verts_len() as u64, w["verts"].as_u64().unwrap(), "{name} vertices");
        assert_eq!(m.faces_len() as u64, w["faces"].as_u64().unwrap(), "{name} faces");
        assert!((m.volume() / w["volume"].as_f64().unwrap() - 1.0).abs() < 1e-5, "{name} volume {}", m.volume());
        assert!((m.area() / w["area"].as_f64().unwrap() - 1.0).abs() < 1e-5, "{name} area {}", m.area());
    }
}
