mod common;
use common::*;
use xen_core::{AttrData, Domain, Mat4, Mesh, Vec2, Vec3};
use xen_uv::*;

fn signed_areas(m: &Mesh) -> Vec<f64> {
    let uv = m.active_uv_map().unwrap();
    (0..m.faces_len()).map(|f| { let r = m.face(f); let o = uv[r.start].as_dvec2(); (r.start + 1..r.end - 1).map(|c| (uv[c].as_dvec2() - o).perp_dot(uv[c + 1].as_dvec2() - o)).sum::<f64>() * 0.5 }).collect()
}

#[test]
fn random_islands_never_overlap_or_leave_the_square() {
    for (seed, count, pixels) in [(3u64, 12, 0.0f32), (7, 60, 4.0), (11, 200, 2.0), (23, 450, 1.0), (31, 3, 16.0)] {
        let mut m = random_islands(count, seed);
        let before = signed_areas(&m);
        let islands = islands(&m, None);
        assert_eq!(islands.len(), count);
        let report = pack_islands(&mut m, &PackOptions { margin: 0.0, margin_pixels: Some(pixels), texture_size: 1024, ..Default::default() }).unwrap();
        assert_in_unit(&m);
        let gap = min_gap(&m, &islands);
        assert!(gap > 0.0, "seed {seed}: islands overlap");
        assert!(gap >= pixels as f64 / 1024.0 - 2e-6, "seed {seed}: gap {} texels, asked {pixels}", gap * 1024.0);
        assert_eq!(stats(&m).unwrap().overlapping_pairs, 0);
        // Rotated and scaled by one factor, never mirrored.
        for (a, b) in before.iter().zip(signed_areas(&m)) {
            assert!(a.signum() == b.signum(), "seed {seed}: an island was mirrored");
            assert!((b / a / (report.scale as f64).powi(2) - 1.0).abs() < 0.02, "seed {seed}: area {a} -> {b} at scale {}", report.scale);
        }
    }
}

#[test]
fn squares_fill_the_sheet() {
    // 64 equal squares: 8 x 8 is optimal.
    let mut m = grid(8, 8, |u, v| Vec3::new(u * 8.0, v * 8.0, 0.0));
    let mut uv = vec![];
    for f in 0..m.faces_len() { for &v in m.face_verts(f) { let p = m.positions[v as usize]; uv.push(Vec2::new(p.x + (f as f32) * 2.0 - (f % 8) as f32, p.y)); } }
    m.set_uv("UVMap", uv).unwrap();
    let r = pack_islands(&mut m, &PackOptions { margin: 0.0, ..Default::default() }).unwrap();
    assert_eq!(r.islands, 64);
    assert!(r.coverage > 0.98, "coverage {}", r.coverage);
    assert_in_unit(&m);
}

#[test]
fn fraction_and_add_margins_match_blender() {
    // Measured in Blender 5.2.1: two unit squares, margin 0.05.
    let two = || {
        let mut m = mesh((0..8).map(|i| Vec3::new([0.0, 1.0, 1.0, 0.0][i % 4] + (i / 4) as f32 * 10.0, [0.0, 0.0, 1.0, 1.0][i % 4], 0.0)).collect(), vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]]);
        let uv: Vec<Vec2> = m.positions.iter().map(|p| p.truncate()).collect();
        m.set_uv("UVMap", uv).unwrap();
        m
    };
    // Blender: border 0.05 and gap 0.1 for FRACTION (side 0.4); ADD pads by 0.05 island units (side 0.4546). Margins here
    // are true distances, so a diagonal arrangement may do slightly better, never worse, with the same gap and border.
    for (method, side, border) in [(MarginMethod::Fraction, 0.4, 0.05), (MarginMethod::Add, 0.4546, 0.0227)] {
        let mut m = two();
        let r = pack_islands(&mut m, &PackOptions { margin: 0.05, margin_method: method, ..Default::default() }).unwrap();
        assert!(r.scale > side - 0.006 && r.scale < side + 0.03, "{method:?}: side {} against Blender's {side}", r.scale);
        assert!(min_gap(&m, &islands(&m, None)).min(0.05) >= (2.0 * border as f64).min(0.05) - 0.001);
        for p in m.active_uv_map().unwrap() { assert!(p.min_element() >= border - 0.001 && p.max_element() <= 1.0 - border + 0.001, "{p}"); }
    }
}

#[test]
fn named_charts_set_texel_density() {
    // Three 1 m squares weighted 0.3, 1 and 4.
    let mut m = mesh((0..12).map(|i| Vec3::new([0.0, 1.0, 1.0, 0.0][i % 4] + (i / 4) as f32 * 3.0, [0.0, 0.0, 1.0, 1.0][i % 4], 0.0)).collect(), vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7], vec![8, 9, 10, 11]]);
    let uv: Vec<Vec2> = m.positions.iter().map(|p| p.truncate()).collect();
    m.set_uv("UVMap", uv).unwrap();
    let chart = |name: &str, f: u32, weight: f32| Chart { name: name.into(), mesh: 0, faces: vec![f], weight };
    let opt = PackOptions { weights: Weights::Charts(vec![chart("strap", 0, 0.3), chart("case", 1, 1.0), chart("dial", 2, 4.0)]), texture_size: 2048, margin_pixels: Some(8.0), average_scale: true, ..Default::default() };
    let r = pack_islands(&mut m, &opt).unwrap();
    let density: Vec<f32> = ["strap", "case", "dial"].iter().map(|n| r.charts.iter().find(|c| c.name == *n).unwrap().texels_per_mm).collect();
    assert!((density[0] / density[1] - 0.3).abs() < 1e-3 && (density[2] / density[1] - 4.0).abs() < 1e-2, "{density:?}");
    // The reported figure against the written UVs: a 1 m edge spans this many texels per mm.
    let uv = m.active_uv_map().unwrap();
    for (f, d) in density.iter().enumerate() { let c = m.face(f).start; assert!((uv[c].distance(uv[c + 1]) * 2048.0 / 1000.0 - d).abs() < 1e-3 * d); }
    assert!(min_gap(&m, &islands(&m, None)) >= 8.0 / 2048.0 - 2e-6);
}

#[test]
fn locked_and_stacked_islands() {
    let mut m = random_islands(20, 5);
    // Face 0 stays where it is; faces 1 and 2 are stacked exactly.
    let mut uv = m.active_uv_map().unwrap().to_vec();
    let target: Vec<Vec2> = [[0.4, 0.4], [0.7, 0.4], [0.7, 0.7], [0.4, 0.7]].iter().map(|&p| Vec2::from(p)).collect();
    for (k, c) in m.face(0).enumerate() { uv[c] = target[k % 4]; }
    let (a, b) = (m.face(1), m.face(5));
    assert_eq!(a.len(), b.len());
    for (x, y) in a.clone().zip(b.clone()) { uv[y] = uv[x]; }
    m.set_uv("UVMap", uv.clone()).unwrap();
    let pins: Vec<bool> = (0..m.corners_len()).map(|c| m.face(0).contains(&c)).collect();
    m.set_attr(".pn.UVMap", Domain::Corner, AttrData::Bool(pins)).unwrap();
    pack_islands(&mut m, &PackOptions { pin: true, merge_overlap: true, margin_pixels: Some(4.0), ..Default::default() }).unwrap();
    let out = m.active_uv_map().unwrap().to_vec();
    for c in m.face(0) { assert_eq!(out[c], uv[c], "locked island moved"); }
    for (x, y) in a.zip(b) { assert!(out[x].distance(out[y]) < 1e-6, "stacked islands separated"); }
    let groups: Vec<Vec<u32>> = (0..20u32).filter(|&f| f != 5).map(|f| if f == 1 { vec![1, 5] } else { vec![f] }).collect();
    assert!(min_gap(&m, &groups) >= 4.0 / 1024.0 - 2e-6);
    assert_in_unit(&m);
}

#[test]
fn several_meshes_share_one_sheet() {
    let mut a = random_islands(30, 9);
    let mut b = random_islands(30, 17);
    let mut list = [PackMesh { mesh: &mut a, matrix: Mat4::IDENTITY, faces: None }, PackMesh { mesh: &mut b, matrix: Mat4::from_scale(Vec3::splat(2.0)), faces: None }];
    let r = pack_islands_multi(&mut list, &PackOptions { margin_pixels: Some(2.0), ..Default::default() }).unwrap();
    assert_eq!(r.islands, 60);
    let mut all = a.clone();
    all.append(&b);
    assert!(min_gap(&all, &islands(&all, None)) >= 2.0 / 1024.0 - 2e-6);
    assert_in_unit(&all);
}

#[test]
fn fixed_scale_keeps_sizes_or_says_why() {
    let mut m = random_islands(10, 41);
    let mut uv = m.active_uv_map().unwrap().to_vec();
    uv.iter_mut().for_each(|p| *p *= 0.1);
    m.set_uv("UVMap", uv).unwrap();
    let before = signed_areas(&m);
    pack_islands(&mut m, &PackOptions { scale: false, ..Default::default() }).unwrap();
    for (a, b) in before.iter().zip(signed_areas(&m)) { assert!((b / a - 1.0).abs() < 0.01); }
    assert_in_unit(&m);
    let mut big = random_islands(200, 43);
    let e = pack_islands(&mut big, &PackOptions { scale: false, ..Default::default() }).unwrap_err();
    assert!(e.to_string().contains("scale them by"), "{e}");
}

#[test]
fn same_input_same_output() {
    let run = || { let mut m = random_islands(120, 77); pack_islands(&mut m, &PackOptions::default()).unwrap(); m.active_uv_map().unwrap().to_vec() };
    let a = run();
    for _ in 0..3 { assert_eq!(a, run()); }
}

#[test]
fn hair_thin_islands_keep_their_distance() {
    // Slivers far thinner than a raster cell, mixed with ordinary islands (CAD bevel strips look like this).
    let mut r = Rng(99);
    let mut pos = vec![];
    let mut faces = vec![];
    for i in 0..300u32 {
        let w = 0.2 + r.next();
        let h = if i % 2 == 0 { 2e-6 * (1.0 + r.next()) } else { 0.02 + r.next() * 0.1 };
        for p in [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]] { pos.push(Vec3::new(p[0] + i as f32 * 2.0, p[1], 0.0)); }
        faces.push((4 * i..4 * i + 4).collect());
    }
    let mut m = mesh(pos, faces);
    let uv: Vec<Vec2> = m.positions.iter().map(|p| p.truncate()).collect();
    m.set_uv("UVMap", uv).unwrap();
    let groups = islands(&m, None);
    pack_islands(&mut m, &PackOptions { margin_pixels: Some(2.0), ..Default::default() }).unwrap();
    assert_eq!(islands(&m, None).len(), 300);
    assert!(min_gap(&m, &groups) >= 2.0 / 1024.0 - 2e-6, "{}", min_gap(&m, &groups) * 1024.0);
    assert_in_unit(&m);
}
