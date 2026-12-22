//! Built solids against known volumes, areas and true-to-length UVs.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop)]
use std::f64::consts::{PI, TAU};
use xen_core::*;
use xen_mesh::{build::*, check::lint, ops};

fn circle(n: usize, r: f32, c: Vec2) -> Vec<Vec2> { (0..n).map(|i| { let a = TAU * i as f64 / n as f64; c + Vec2::new((r as f64 * a.cos()) as f32, (r as f64 * a.sin()) as f32) }).collect() }
fn ring(p: &[Vec2], z: f32) -> Vec<Vec3> { p.iter().map(|p| p.extend(z)).collect() }
/// Closed, outward, no fault, volume right, one chart name an id, UVs the right way round; returns the worst relative UV stretch of any edge.
fn solid(b: &Built, volume: f64, tol: f64) -> f64 {
    let m = &b.mesh; m.validate().unwrap(); let r = lint(m); assert!(r.closed, "{:?}", r.problems); assert!(r.problems.is_empty(), "{:?}", r.problems); assert!((r.volume - volume).abs() <= tol * volume, "volume {} not {volume}", r.volume); stretch(b)
}
fn stretch(b: &Built) -> f64 {
    let m = &b.mesh; let ch = m.ints("chart", Domain::Face).unwrap(); let uv = m.uv("UVMap").unwrap(); let mut seen = vec![false; b.charts.len()]; let mut worst = 0f64; let mut boxes = vec![(Vec2::INFINITY, Vec2::NEG_INFINITY); b.charts.len()];
    for f in 0..m.faces_len() { let k = ch[f] as usize; seen[k] = true; let r = m.face(f); let n = r.len(); let mut a = 0.0; for i in 0..n { let (c, d) = (r.start + i, r.start + (i + 1) % n); a += uv[c].as_dvec2().perp_dot(uv[d].as_dvec2()) * 0.5; boxes[k].0 = boxes[k].0.min(uv[c]); boxes[k].1 = boxes[k].1.max(uv[c]); let l = m.positions[m.corner_vert[c] as usize].distance(m.positions[m.corner_vert[d] as usize]) as f64; if l > 1e-9 { worst = worst.max((uv[c].distance(uv[d]) as f64 / l - 1.0).abs()); } } assert!(a > 0.0, "face {f} of chart {} is mirrored or flat in UV ({a})", b.charts[k]); }
    assert!(seen.iter().all(|s| *s), "{:?} {seen:?}", b.charts); for i in 0..boxes.len() { for j in 0..i { let (a, b) = (boxes[i], boxes[j]); assert!(a.0.cmpge(b.1).any() || b.0.cmpge(a.1).any(), "charts {i} and {j} overlap"); } } worst
}
#[test]
fn lofts() {
    let sq = [Vec2::new(-1., -1.), Vec2::new(1., -1.), Vec2::new(1., 1.), Vec2::new(-1., 1.)]; let s: Vec<Vec2> = sq.iter().map(|p| *p * 0.5).collect();
    for flip in [false, true] { let mut a = ring(&sq, 0.0); let mut b = ring(&s, 3.0); if flip { a.reverse(); b.reverse(); } let x = loft(&[a, b], true, true).unwrap(); assert!(solid(&x, 7.0, 1e-6) < 1e-5); assert_eq!(x.charts, ["side 0", "side 1", "side 2", "side 3", "start cap", "end cap"]); }
    // A cylinder and a cone unroll exactly along their edges.
    let n = 48; let a = n as f64 * 0.5 * (TAU / n as f64).sin(); let x = loft(&[ring(&circle(n, 1.0, Vec2::ZERO), 0.0), ring(&circle(n, 1.0, Vec2::ZERO), 2.0)], true, true).unwrap(); assert!(solid(&x, a * 2.0, 1e-5) < 1e-4); assert_eq!(x.charts.len(), 3);
    let x = loft(&[ring(&circle(n, 1.0, Vec2::ZERO), 0.0), vec![Vec3::Z * 2.0; n]], true, true).unwrap(); assert!(solid(&x, a * 2.0 / 3.0, 1e-5) < 1e-4); assert_eq!(x.mesh.verts_len(), n + 1); assert_eq!(x.charts, ["side", "start cap"]);
    let x = loft(&[vec![Vec3::Z * 2.0; n], ring(&circle(n, 1.0, Vec2::ZERO), 0.0)], true, true).unwrap(); assert!(solid(&x, a * 2.0 / 3.0, 1e-5) < 1e-4);
    let x = loft(&[ring(&circle(n, 1.0, Vec2::ZERO), 0.0), ring(&circle(n, 0.4, Vec2::ZERO), 2.0)], true, true).unwrap(); assert!(solid(&x, a * 2.0 * (1.0 + 0.4 + 0.16) / 3.0, 1e-5) < 1e-4);
    // Cylinder in several steps: one chart, still true.
    let x = loft(&(0..6).map(|i| ring(&circle(n, 1.0, Vec2::ZERO), i as f32 * 0.4)).collect::<Vec<_>>(), true, true).unwrap(); assert!(solid(&x, a * 2.0, 1e-5) < 1e-4); assert_eq!(x.charts.len(), 3);
    let x = loft(&(0..6).map(|i| ring(&circle(n, 1.0 - i as f32 * 0.1, Vec2::ZERO), i as f32 * 0.4)).collect::<Vec<_>>(), true, true).unwrap(); let e = solid(&x, a * 2.0 * (1.0 + 0.5 + 0.25) / 3.0, 1e-5); assert!(e < 0.01, "{e}");
    // An open sheet, and bad input.
    let x = loft(&[vec![Vec3::ZERO, Vec3::X], vec![Vec3::Y, Vec3::new(1., 1., 0.)]], false, false).unwrap(); assert!(stretch(&x) < 1e-6 && x.mesh.faces_len() == 1); assert!(loft(&[vec![Vec3::ZERO; 4]], true, true).is_err()); assert!(loft(&[vec![Vec3::ZERO; 4], vec![Vec3::ZERO; 5]], true, true).is_err()); assert!(loft(&[vec![Vec3::ZERO; 4], vec![Vec3::ZERO; 4]], true, true).is_err()); assert!(loft(&[], true, true).is_err());
}
#[test]
fn extrusions() {
    // Everything also at a hundredth of a millimetre.
    for k in [1.0f32, 1e-5] {
        let sq: Vec<Vec2> = [(0., 0.), (4., 0.), (4., 3.), (0., 3.)].iter().map(|p| Vec2::new(p.0 * k, p.1 * k)).collect(); let kk = (k as f64).powi(3); let x = extrude_polygon(&sq, &[], 2.0 * k).unwrap(); assert!(solid(&x, 24.0 * kk, 1e-5) < 1e-4); assert_eq!((x.mesh.verts_len(), x.mesh.faces_len()), (8, 6)); assert_eq!(x.charts.len(), 6);
        let h1 = circle(32, 0.5 * k, Vec2::new(1.0, 1.0) * k); let h2: Vec<Vec2> = [(2., 1.), (3., 1.), (3., 2.), (2., 2.)].iter().map(|p| Vec2::new(p.0 * k, p.1 * k)).collect(); let area = 12.0 - 1.0 - 0.25 * 16.0 * (TAU / 32.0).sin(); let mut back = sq.clone(); back.reverse();
        for o in [&sq, &back] { let x = extrude_polygon(o, &[h1.clone(), h2.clone()], 2.0 * k).unwrap(); assert!(solid(&x, area * 2.0 * kk, 1e-5) < 1e-4); assert!(x.charts.iter().any(|c| c == "hole 0 side") && x.charts.iter().any(|c| c == "hole 1 side 3") && x.charts.iter().any(|c| c == "top"), "{:?}", x.charts); let mut m = x.mesh.clone(); assert_eq!(ops::remove_doubles(&mut m, None, 1e-3 * k).unwrap(), 0); }
        let x = extrude_polygon(&sq, &[], -2.0 * k).unwrap(); solid(&x, 24.0 * kk, 1e-5); assert_eq!(x.mesh.bounds().unwrap().1.z, 0.0);
        assert!(extrude_polygon(&sq, &[circle(8, 9.0 * k, Vec2::ZERO)], k).is_err()); assert!(extrude_polygon(&[sq[0], sq[2], sq[1], sq[3]], &[], k).is_err());
    }
}
#[test]
fn revolutions() {
    let v = |p: &[(f32, f32)]| p.iter().map(|p| Vec2::new(p.0, p.1)).collect::<Vec<_>>(); let n = 64u32; let a = n as f64 * 0.5 * (TAU / n as f64).sin();
    for ax in [Vec3::Z, Vec3::X, -Vec3::Y, Vec3::new(1., 2., -3.)] { let x = revolve(&v(&[(0., 0.), (1., 0.), (1., 2.), (0., 2.)]), ax, TAU as f32, n).unwrap(); assert!(solid(&x, a * 2.0, 1e-5) < 1e-4, "{}", stretch(&x)); assert_eq!(x.charts, ["side 0", "side 1", "side 2"]); assert_eq!(x.mesh.verts_len(), 2 * n as usize + 2); }
    let x = revolve(&v(&[(2., 0.), (3., 0.), (3., 1.), (2., 1.), (2., 0.)]), Vec3::Z, TAU as f32, n).unwrap(); assert!(solid(&x, a * 5.0, 1e-5) < 1e-4); let x = revolve(&v(&[(2., 0.), (3., 0.), (3., 1.), (2., 1.), (2., 0.)]), Vec3::Z, PI as f32, n / 2).unwrap(); assert!(solid(&x, a * 2.5, 1e-5) < 1e-4, "{}", stretch(&x)); assert!(x.charts.contains(&"end cap".to_string()));
    // Open at both ends: a tube wall, facing out.
    let x = revolve(&v(&[(1., 0.), (1., 2.)]), Vec3::Z, TAU as f32, n).unwrap(); let s: Vec3 = (0..x.mesh.faces_len()).map(|f| x.mesh.face_normal(f) * x.mesh.face_center(f)).sum(); assert!(s.x > 0.0 && s.y > 0.0); assert!(stretch(&x) < 1e-4);
    assert!(revolve(&v(&[(-1., 0.), (1., 2.)]), Vec3::Z, TAU as f32, n).is_err()); assert!(revolve(&v(&[(1., 0.), (1., 2.)]), Vec3::ZERO, TAU as f32, n).is_err());
}
#[test]
fn sweeps() {
    let sq = [Vec2::new(-0.1, -0.1), Vec2::new(0.1, -0.1), Vec2::new(0.1, 0.1), Vec2::new(-0.1, 0.1)]; let o = SweepOptions::default(); let x = sweep(&sq, &[Vec3::ZERO, Vec3::Z * 3.0], &o).unwrap(); assert!(solid(&x, 0.12, 1e-5) < 1e-5);
    // A mitred right angle holds area times centre line.
    let x = sweep(&sq, &[Vec3::ZERO, Vec3::X * 2.0, Vec3::new(2., 2., 0.)], &o).unwrap(); assert!(solid(&x, 0.16, 1e-5) < 0.2); let ringed: Vec<Vec3> = [(0., 0.), (2., 0.), (2., 2.), (0., 2.)].iter().map(|p| Vec3::new(p.0, p.1, 0.)).collect(); let x = sweep(&sq, &ringed, &SweepOptions { cyclic: true, ..o.clone() }).unwrap(); solid(&x, 0.32, 1e-5);
    // A helix does not spin and closes nowhere; a tapered rod is a frustum.
    let helix: Vec<Vec3> = (0..200).map(|i| { let a = i as f32 * 0.1; Vec3::new(a.cos(), a.sin(), a * 0.1) }).collect(); let x = sweep(&circle(16, 0.05, Vec2::ZERO), &helix, &o).unwrap(); let len: f64 = helix.windows(2).map(|w| w[0].distance(w[1]) as f64).sum(); solid(&x, len * 0.0025 * 8.0 * (TAU / 16.0).sin(), 2e-3); let x = sweep(&sq, &[Vec3::ZERO, Vec3::X * 3.0], &SweepOptions { scale: vec![1.0, 0.0], ..o.clone() }).unwrap(); solid(&x, 0.04, 1e-5); assert_eq!(x.mesh.verts_len(), 5);
    let x = sweep(&sq, &[Vec3::ZERO, Vec3::X, Vec3::X * 2.0], &SweepOptions { up: Some(Vec3::Z), twist: 1.0, ..o.clone() }).unwrap(); assert!(x.mesh.validate().is_ok()); assert!(sweep(&sq, &[Vec3::ZERO], &o).is_err()); assert!(sweep(&sq, &[Vec3::ZERO, Vec3::X], &SweepOptions { up: Some(Vec3::X), ..o }).is_err());
}
#[test]
fn rounding() {
    let sq = [Vec2::new(0., 0.), Vec2::new(4., 0.), Vec2::new(4., 2.), Vec2::new(0., 2.)]; let area = |p: &[Vec2]| (0..p.len()).map(|i| p[i].as_dvec2().perp_dot(p[(i + 1) % p.len()].as_dvec2())).sum::<f64>() * 0.5;
    let r = round_corners(&sq, &[0.5], 64).unwrap(); assert!((area(&r) - (8.0 - 0.25 * (4.0 - PI))).abs() < 1e-3); assert_eq!(r.len(), 4 * 65); let r = round_corners(&sq, &[9.0], 64).unwrap(); assert!((area(&r) - (8.0 - (4.0 - PI))).abs() < 1e-3, "{}", area(&r)); assert_eq!(round_corners(&sq, &[0.0], 8).unwrap(), sq);
    let l = [Vec2::new(0., 0.), Vec2::new(2., 0.), Vec2::new(2., 1.), Vec2::new(1., 1.), Vec2::new(1., 2.), Vec2::new(0., 2.)]; let r = round_corners(&l, &[0., 0., 0., 0.4, 0., 0.], 64).unwrap(); assert!((area(&r) - (3.0 + 0.16 * (1.0 - PI / 4.0))).abs() < 1e-3); assert!(round_corners(&sq, &[1.0, 2.0], 4).is_err());
}
