//! Cutting by a plane.
use super::*;
use crate::edit::*;
use rayon::prelude::*;

/// Cuts by a plane. `clear_inner` drops what lies behind it (against `no`), `clear_outer` what lies in front. Vertices within `dist` count as on
/// the plane and are not moved. Returns vertices and edges on the plane.
pub fn bisect_plane(m: &mut Mesh, co: Vec3, no: Vec3, clear_inner: bool, clear_outer: bool, dist: f32) -> Result<Geom> {
    let Some(n) = no.as_dvec3().try_normalize() else { return Err(XenError::invalid("the plane's normal has no length")) }; if !co.is_finite() || dist.is_nan() || dist < 0.0 { return Err(XenError::invalid("the plane's point must be finite and dist 0 or more")); }
    let co = co.as_dvec3(); let ext = m.bounds().map(|(a, b)| a.abs().max(b.abs()).max(co.as_vec3().abs()).max_element() as f64).unwrap_or(0.0); let eps = (dist as f64).max(ext * 1e-7); // f32 rounding of points meant to be on it
    let d: Vec<f64> = m.positions.par_iter().with_min_len(PAR).map(|p| (p.as_dvec3() - co).dot(n)).collect(); let side: Vec<i8> = d.iter().map(|d| if d.abs() <= eps { 0 } else if *d > 0.0 { 1 } else { -1 }).collect();
    let src = std::mem::take(m); let mut b = Builder::with_verts(&src); let mut mid = vec![NONE; src.edges_len()]; let mut on: Vec<bool> = side.iter().map(|s| *s == 0).collect();
    let kept = |s: i8| !(s < 0 && clear_inner || s > 0 && clear_outer); let mut frac = vec![0f32; 0]; let base = src.verts_len() as u32;
    for (i, e) in src.edges.iter().enumerate() {
        let (a, z) = (e[0] as usize, e[1] as usize); let (sa, sz) = (side[a], side[z]);
        if sa * sz < 0 { let k = d[a] / (d[a] - d[z]); let p = src.positions[a].as_dvec3().lerp(src.positions[z].as_dvec3(), k); let mix = b.vmix(Mix::from_slice(&[(e[0], 1.0 - k as f32), (e[1], k as f32)])); let v = b.vert(p.as_vec3(), mix); mid[i] = v; frac.push(k as f32); on.push(true);
            let mut from = i as u32; if kept(sa) { b.edge(e[0], v, from); from = copy(from); } if kept(sz) { b.edge(v, e[1], from); } }
        else if kept(sa) && kept(sz) { b.edge(e[0], e[1], i as u32); }
    }
    b.reserve_faces(src.faces_len(), src.corners_len()); let mut ring: Vec<(u32, u32, i8)> = vec![];
    for f in 0..src.faces_len() {
        let r = src.face(f); let (mut lo, mut hi) = (0, 0); for &v in src.face_verts(f) { let s = side[v as usize]; lo = lo.min(s); hi = hi.max(s); }
        if lo >= 0 || hi <= 0 { if kept(lo) && kept(hi) { b.keep_face(f); } continue; }
        ring.clear(); let r0 = r.start; let l = r.len();
        for i in 0..l { let (c, nc) = (r0 + i, r0 + (i + 1) % l); let v = src.corner_vert[c]; ring.push((v, c as u32, side[v as usize])); let e = src.corner_edge[c] as usize; if mid[e] != NONE { let k = frac[(mid[e] - base) as usize]; let k = if src.edges[e][0] == v { k } else { 1.0 - k }; let code = b.cmix(Mix::from_slice(&[(c as u32, 1.0 - k), (nc as u32, k)])); ring.push((mid[e], code, 0)); } }
        // Points on the plane in order along it; a stretch between two is a cut where the face lies on both sides of it.
        let nl = ring.len(); let dir = n.cross(newell(src.face_verts(f).iter().map(|&v| src.positions[v as usize])).normalize_or_zero()); let at = |i: usize| b.positions[ring[i].0 as usize].as_dvec3().dot(dir);
        let mut pts: Vec<(f64, usize)> = (0..nl).filter(|&i| ring[i].2 == 0).map(|i| (at(i), i)).collect(); pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let (mut up, mut down) = (false, false); let mut pieces: Vec<Vec<usize>> = vec![(0..nl).collect()];
        for w in 0..pts.len().saturating_sub(1) {
            let i = pts[w].1; for s in [ring[(i + 1) % nl].2, ring[(i + nl - 1) % nl].2] { up ^= s > 0; down ^= s < 0; }
            if up && down { let j = pts[w + 1].1; let Some((k, x, y)) = pieces.iter().enumerate().find_map(|(k, p)| { let (x, y) = (p.iter().position(|q| *q == i)?, p.iter().position(|q| *q == j)?); let (x, y) = (x.min(y), x.max(y)); (y - x > 1 && y - x + 1 < p.len()).then_some((k, x, y)) }) else { continue }; let p = pieces.swap_remove(k); pieces.push(p[x..=y].to_vec()); pieces.push(p[y..].iter().chain(&p[..=x]).copied().collect()); }
        }
        pieces.sort_by_key(|p| p.iter().min().copied()); let mut from = f as u32;
        for p in pieces { let s = p.iter().map(|&i| ring[i].2).find(|s| *s != 0).unwrap_or(0); if !kept(s) { continue; } b.face(from, p.iter().map(|&i| (ring[i].0, ring[i].1))); from = copy(f as u32); }
    }
    let keep: Vec<bool> = (0..b.positions.len()).map(|v| v >= side.len() || kept(side[v])).collect(); b.drop_verts(&keep); on = on.iter().zip(&keep).filter(|x| *x.1).map(|x| *x.0).collect(); *m = b.finish();
    Ok(Geom { verts: (0..on.len() as u32).filter(|&v| on[v as usize]).collect(), edges: (0..m.edges_len() as u32).filter(|&e| m.edges[e as usize].iter().all(|&v| on[v as usize])).collect(), faces: vec![] })
}
