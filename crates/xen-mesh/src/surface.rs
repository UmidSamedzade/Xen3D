//! NURBS surfaces as meshes: Blender's sampling, one step fewer than points times resolution on open sides.
use rayon::prelude::*;
use xen_core::*;

/// Places along one direction: for each sample the points that count and their weights.
fn samples(what: &str, n: usize, order: u32, count: usize, cyclic: bool, clamp: bool, bezier: bool) -> Result<Vec<(usize, SmallVec<[f64; 6]>)>> {
    if n == 1 { return Ok(vec![(0, SmallVec::from_slice(&[1.0]))]); } let k = order.max(2) as usize; if n < k { return Ok(vec![]); } 
    let m = if !cyclic { n } else if clamp { n + 1 } else { n + k - 1 };
    let knot: Vec<f64> = match (clamp, bezier) {
        // Pieces of Bezier curves end to end: each inner knot k - 1 times.
        (true, true) => { if (m - 1) % (k - 1) != 0 { return Err(XenError::unsupported(format!("{what}: {n} points do not divide into Bezier pieces of order {k}"))); } (0..m + k).map(|i| if i == 0 { 0.0 } else { ((i - 1) / (k - 1)).min((m - 1) / (k - 1)) as f64 }).collect() }
        (false, true) => return Err(XenError::unsupported(format!("{what}: use_bezier without use_endpoint"))),
        (true, false) => (0..m + k).map(|i| (i as f64 - k as f64 + 1.0).clamp(0.0, (m - k + 1) as f64)).collect(), _ => (0..m + k).map(|i| i as f64).collect(),
    };
    let (a, b) = (knot[k - 1], knot[m]); let last = if cyclic { count } else { count - 1 }.max(1);
    Ok((0..count).map(|j| {
        let u = a + (b - a) * j as f64 / last as f64; let sp = (k - 1..m).rev().find(|&i| knot[i] <= u && knot[i] < knot[i + 1]).unwrap_or(k - 1); let mut w: SmallVec<[f64; 6]> = smallvec![0.0; k]; w[0] = 1.0;
        for d in 1..k { let mut carry = 0.0; for r in 0..d { let (lo, hi) = (knot[sp + 1 + r - d], knot[sp + 1 + r]); let q = if hi > lo { w[r] / (hi - lo) } else { 0.0 }; w[r] = carry + (hi - u) * q; carry = (u - lo) * q; } w[d] = carry; } (sp + 1 - k, w)
    }).collect())
}
pub fn surface_to_mesh(c: &Curve) -> Result<Mesh> {
    let mut positions = vec![]; let (mut edges, mut offsets, mut cv, mut uv, mut mats) = (vec![], vec![0u32], vec![], vec![], vec![]); let mut smooth = vec![];
    for (i, s) in c.splines.iter().enumerate() {
        let what = format!("spline {i} of surface '{}'", c.name); if s.kind != "NURBS" { return Err(XenError::unsupported(format!("{what}: a surface of kind {}", s.kind))); } if s.points.iter().any(|p| !p.co.is_finite() || !p.w.is_finite()) { return Err(XenError::invalid(format!("{what} has a point that is not finite"))); }
        let v = s.across.clone().unwrap_or_default(); let rows = v.count.max(1) as usize; let n = s.points.len() / rows; if n == 0 || n * rows != s.points.len() { return Err(XenError::invalid(format!("{what} has {} points, not {rows} rows of them", s.points.len()))); }
        // A single open row is a curve, a step a point shorter.
        let count = (if rows == 1 && !s.cyclic { n.saturating_sub(1) } else { n }) * s.resolution.max(1) as usize; let us = samples(&what, n, s.order, count, s.cyclic, s.use_endpoint, s.use_bezier)?; let vs = samples(&what, rows, v.order, rows * v.resolution.max(1) as usize, v.cyclic, v.use_endpoint, v.use_bezier)?; if us.is_empty() || vs.is_empty() { continue; }
        let first = positions.len() as u32; let (nu, nv) = (us.len(), vs.len()); let at = |i: usize, j: usize| &s.points[(j % rows) * n + i % n];
        positions.par_extend(us.par_iter().flat_map_iter(|(a, wu)| { let vs = &vs; vs.iter().map(move |(b, wv)| { let (mut p, mut sum) = (DVec3::ZERO, 0.0); for (j, y) in wv.iter().enumerate() { for (i, x) in wu.iter().enumerate() { let q = at(a + i, b + j); let w = x * y * q.w as f64; p += q.co.as_dvec3() * w; sum += w; } } (if sum != 0.0 { p / sum } else { p }).as_vec3() }) }));
        let id = |i: usize, j: usize| first + ((i % nu) * nv + j % nv) as u32; if nv == 1 { for i in 0..if s.cyclic { nu } else { nu - 1 } { edges.push([id(i, 0), id(i + 1, 0)]); } continue; }
        if nu == 1 { for j in 0..if v.cyclic { nv } else { nv - 1 } { edges.push([id(0, j), id(0, j + 1)]); } continue; }
        let (fu, fv) = (if s.cyclic { nu } else { nu - 1 }, if v.cyclic { nv } else { nv - 1 }); let (ku, kv) = (1.0 / fu as f32, 1.0 / fv as f32);
        for i in 0..fu { for j in 0..fv { let (a, b) = if v.cyclic { (if j == 0 { nv - 1 } else { j - 1 }, j) } else { (j, j + 1) }; cv.extend([id(i, b), id(i + 1, b), id(i + 1, a), id(i, a)]); offsets.push(cv.len() as u32); let (x0, x1, y0) = (i as f32 * ku, (i + 1) as f32 * ku, a as f32 * kv); let y1 = y0 + kv; uv.extend([Vec2::new(x0, y1), Vec2::new(x1, y1), Vec2::new(x1, y0), Vec2::new(x0, y0)]); mats.push(s.material_index as i32); smooth.push(s.smooth); } }
    }
    let mut m = Mesh { name: c.name.clone(), positions, edges, face_offsets: offsets, corner_vert: cv, materials: c.materials.clone(), ..Default::default() }; m.rebuild_edges(); let nf = m.faces_len();
    if nf > 0 { m.set_uv("UVMap", uv)?; if mats.iter().any(|x| *x != 0) { m.set_attr("material_index", Domain::Face, AttrData::Int(mats))?; } if smooth.iter().any(|s| !s) { m.set_attr("sharp_face", Domain::Face, AttrData::Bool(smooth.iter().map(|s| !s).collect()))?; } } Ok(m)
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Points, faces and UVs of Blender's surface primitives, made by tests/fixtures/surfaces.py.
    #[test] fn matches_blender() {
        let j: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/surfaces.json")).unwrap();
        for r in j.as_array().unwrap() {
            let n = &r["name"]; let u = |k: &str| r[k].as_u64().unwrap() as u32; let b = |k: &str| r[k].as_bool().unwrap(); let points = serde_json::from_value::<Vec<[f32; 4]>>(r["p"].clone()).unwrap().into_iter().map(|p| SplinePoint { co: Vec3::new(p[0], p[1], p[2]), w: p[3], ..Default::default() }).collect();
            let s = Spline { kind: "NURBS".into(), points, cyclic: b("use_cyclic_u"), order: u("order_u"), use_endpoint: b("use_endpoint_u"), use_bezier: b("use_bezier_u"), resolution: u("resolution_u"), across: Some(Across { count: u("point_count_v"), cyclic: b("use_cyclic_v"), order: u("order_v"), use_endpoint: b("use_endpoint_v"), use_bezier: b("use_bezier_v"), resolution: u("resolution_v") }), ..Default::default() };
            let m = surface_to_mesh(&Curve { kind: "SURFACE".into(), splines: vec![s], ..Default::default() }).unwrap(); let v: Vec<[f32; 3]> = serde_json::from_value(r["v"].clone()).unwrap(); let f: Vec<Vec<u32>> = serde_json::from_value(r["f"].clone()).unwrap(); let uv: Vec<[f32; 2]> = serde_json::from_value(r["uv"].clone()).unwrap();
            assert_eq!((m.verts_len(), m.edges_len() as u64, m.faces_len()), (v.len(), r["ne"].as_u64().unwrap(), f.len()), "{n}"); for (i, (a, b)) in m.positions.iter().zip(&v).enumerate() { assert!(a.distance(Vec3::from_array(*b)) < 2e-5, "{n} {i}: {a} for {b:?}"); } for (i, f) in f.iter().enumerate() { assert_eq!(m.face_verts(i), &f[..], "{n} {i}"); } for (i, b) in uv.iter().enumerate() { assert!(m.uv("UVMap").unwrap()[i].distance(Vec2::from_array(*b)) < 1e-5, "{n} uv {i}"); }
        }
    }
}
