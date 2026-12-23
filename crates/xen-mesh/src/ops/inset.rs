//! Insets.
use super::*;
use super::weld::{root, union};
use crate::edit::*;

/// Mean value weights of `p` over a polygon in its plane.
pub(crate) fn polygon_weights(poly: &[Vec3], p: Vec3) -> Vec<f64> {
    let mut all = poly.to_vec(); all.push(p); let q = { let n = newell(poly.iter().copied()).normalize_or(DVec3::Z); let (u, v) = n.any_orthonormal_pair(); let o = poly[0].as_dvec3(); all.iter().map(|p| { let p = p.as_dvec3() - o; DVec2::new(p.dot(u), p.dot(v)) }).collect::<Vec<_>>() };
    let n = poly.len(); let p = q[n]; let size = (0..n).map(|i| q[i].distance(q[(i + 1) % n])).fold(0.0, f64::max).max(1e-300); let mut w = vec![0.0; n];
    for i in 0..n { if q[i].distance(p) < size * 1e-7 { w[i] = 1.0; return w; } }
    for i in 0..n { let (a, b) = (q[i], q[(i + 1) % n]); let l = a.distance(b); if l > 0.0 && (b - a).perp_dot(p - a).abs() < size * l * 1e-7 { let k = (p - a).dot(b - a) / (l * l); if (0.0..=1.0).contains(&k) { w[i] = 1.0 - k; w[(i + 1) % n] = k; return w; } } }
    let half = |i: usize| { let (a, b) = (q[i] - p, q[(i + 1) % n] - p); (a.perp_dot(b).atan2(a.dot(b)) * 0.5).tan() }; let t: Vec<f64> = (0..n).map(half).collect();
    for i in 0..n { w[i] = (t[(i + n - 1) % n] + t[i]) / (q[i] - p).length(); } let s: f64 = w.iter().sum(); if s.abs() < 1e-300 { return vec![1.0 / n as f64; n]; } w.iter_mut().for_each(|x| *x /= s); w
}
fn at(b: &mut Builder, src: &Mesh, f: usize, p: Vec3) -> u32 { let r = src.face(f); let pts: Vec<Vec3> = src.face_verts(f).iter().map(|&v| src.positions[v as usize]).collect(); let w = polygon_weights(&pts, p); b.cmix(r.zip(w).filter(|x| x.1.abs() > 1e-9).map(|(c, w)| (c as u32, w as f32)).collect()) }
fn check(o: &InsetOptions) -> Result<()> { if o.thickness.is_finite() && o.depth.is_finite() { Ok(()) } else { Err(XenError::invalid("inset thickness and depth must be finite")) } }
/// How a corner between two inward directions moves for thickness 1.
fn slide(a: DVec3, b: DVec3, even: bool) -> DVec3 { let s = a + b; let l = s.length(); if l < 1e-6 { return a; } if even { s / (1.0 + a.dot(b)).max(1e-3) } else { s / l } }

/// Each face alone gets a rim. Returns the rim faces.
pub fn inset_individual(m: &mut Mesh, faces: &[u32], o: &InsetOptions) -> Result<Vec<u32>> {
    check(o)?; let on = flags(m.faces_len(), faces, "face")?; let src = std::mem::take(m); let mut b = Builder::with_edges(&src); let mut inner = Vec::new(); let mut which = vec![];
    for f in 0..on.len() {
        if !on[f] { b.keep_face(f); continue; } let v = src.face_verts(f); let l = v.len(); let p = |i: usize| src.positions[v[i % l] as usize].as_dvec3(); let n = newell(v.iter().map(|&v| src.positions[v as usize])).normalize_or_zero(); let r0 = src.face(f).start as u32;
        let ring: Vec<(u32, u32)> = (0..l).map(|i| {
            let (d1, d2) = ((p(i) - p(i + l - 1)), (p(i + 1) - p(i))); let (t1, t2) = (n.cross(d1).normalize_or_zero(), n.cross(d2).normalize_or_zero()); let k = if o.relative_offset { (d1.length() + d2.length()) * 0.5 } else { 1.0 };
            let q = (p(i) + slide(t1, t2, o.even_offset) * o.thickness as f64 * k).as_vec3(); let code = if o.interpolate { at(&mut b, &src, f, q) } else { r0 + i as u32 }; (b.vert((q.as_dvec3() + n * o.depth as f64 * k).as_vec3(), copy(v[i])), code)
        }).collect();
        b.face(f as u32, ring.iter().copied()); inner.push(ring); which.push(f);
    }
    let mut out = vec![]; let keep = |c: u32| c; for (ring, f) in inner.iter().zip(which) { let r = src.face(f); let l = r.len(); for i in 0..l { let j = (i + 1) % l; let (x, y) = (r.start + i, r.start + j); out.push(b.face(copy(f as u32), [(src.corner_vert[x], x as u32), (src.corner_vert[y], y as u32), (ring[j].0, keep(ring[j].1)), (ring[i].0, keep(ring[i].1))])); } }
    *m = b.finish(); Ok(out)
}
/// The faces' shared outline moves inward (outward with `outset`), leaving a rim. Returns the rim faces.
pub fn inset_region(m: &mut Mesh, faces: &[u32], o: &InsetOptions) -> Result<Vec<u32>> {
    check(o)?; let chosen = flags(m.faces_len(), faces, "face")?; let on: Vec<bool> = if o.outset { chosen.iter().map(|x| !x).collect() } else { chosen.clone() }; if !chosen.iter().any(|x| *x) { return Ok(vec![]); }
    let ec = edge_corners(m); let face = m.corner_faces(); let ne = m.edges_len(); let nc = m.corners_len();
    // Edges that get a rim: one moving face, and past it a still one or (with `boundary`) nothing.
    let cut: Vec<bool> = (0..ne as u32).map(|e| { let r = ec.row(e); let k = r.iter().filter(|&&c| on[face[c as usize] as usize]).count(); k == 1 && (r.len() > 1 || (o.boundary && !o.outset)) }).collect();
    let mut p: Vec<u32> = (0..nc as u32).collect();
    for e in 0..ne as u32 { if cut[e as usize] { continue; } let r: SmallVec<[u32; 4]> = ec.row(e).iter().copied().filter(|&c| on[face[c as usize] as usize]).collect(); for w in r.windows(2) { let (a, z) = (w[0], w[1]); let (na, nz) = (next_corner(m, face[a as usize], a), next_corner(m, face[z as usize], z)); if m.corner_vert[a as usize] == m.corner_vert[z as usize] { union(&mut p, a, z); union(&mut p, na, nz); } else { union(&mut p, a, nz); union(&mut p, na, z); } } }
    let fnorm: Vec<DVec3> = m.iter_faces().map(|f| newell(f.iter().map(|&v| m.positions[v as usize])).normalize_or_zero()).collect(); let pos = |v: u32| m.positions[v as usize].as_dvec3();
    #[derive(Clone, Default)] struct Fan { edges: SmallVec<[(DVec3, DVec3, f64); 2]>, /// Directions along border edges that stay.
        free: SmallVec<[DVec3; 2]> }
    let mut fans: Vec<Option<Box<Fan>>> = vec![None; nc];
    for e in 0..ne as u32 { for &c in ec.row(e) { let f = face[c as usize]; if !on[f as usize] { continue; } let n = next_corner(m, f, c); let (a, z) = (pos(m.corner_vert[c as usize]), pos(m.corner_vert[n as usize])); let d = z - a;
        if cut[e as usize] { let t = fnorm[f as usize].cross(d).normalize_or_zero(); for x in [c, n] { let r = root(&mut p, x) as usize; fans[r].get_or_insert_default().edges.push((t, fnorm[f as usize], d.length())); } }
        else if ec.row(e).len() == 1 { for (x, d) in [(c, d), (n, -d)] { let r = root(&mut p, x) as usize; fans[r].get_or_insert_default().free.push(d.normalize_or_zero()); } } } }
    let src = std::mem::take(m); let nv = src.verts_len(); let mut b = Builder::with_verts(&src); let mut of = vec![NONE; nc]; let mut flat: Vec<Vec3> = src.positions.clone();
    for c in 0..nc as u32 {
        if !on[face[c as usize] as usize] { of[c as usize] = src.corner_vert[c as usize]; continue; } let r = root(&mut p, c) as usize;
        if of[r] == NONE { let v = src.corner_vert[c as usize]; of[r] = match fans[r].as_deref() { Some(f) if !f.edges.is_empty() => {
            let k = if o.relative_offset { f.edges.iter().map(|e| e.2).sum::<f64>() / f.edges.len() as f64 } else { 1.0 };
            let d = match (&f.edges[..], &f.free[..]) { ([a], [d, ..]) => if o.even_offset { *d / d.dot(a.0).max(1e-3) } else { *d }, ([a], []) => a.0, ([a, z, ..], _) => slide(a.0, z.0, o.even_offset), _ => DVec3::ZERO };
            let q = (src.positions[v as usize].as_dvec3() + d * o.thickness as f64 * k).as_vec3(); flat.push(q); b.vert(q, copy(v)) } _ => v }; }
        of[c as usize] = of[r];
    }
    let rims: Vec<u32> = (0..nc as u32).filter(|&c| on[face[c as usize] as usize] && cut[src.corner_edge[c as usize] as usize]).collect();
    if o.depth != 0.0 { sink(&src, o, &chosen, &fnorm, &face, &of, &rims, &mut b); }
    // The still side keeps the old edge; the moving side's copy is new.
    for (i, e) in src.edges.iter().enumerate() { let r = ec.row(i as u32); let moving = r.iter().find(|&&c| on[face[c as usize] as usize]); let mut from = i as u32; if moving.is_none() || cut[i] { b.edge(e[0], e[1], from); from = copy(from); } if let Some(&c) = moving { let n = next_corner(&src, face[c as usize], c); b.edge(of[c as usize], of[n as usize], from); } }
    let mut code: Vec<u32> = (0..nc as u32).collect(); if o.interpolate { for c in 0..nc { if of[c] as usize >= nv { code[c] = at(&mut b, &src, face[c] as usize, flat[of[c] as usize]); } } }
    for f in 0..src.faces_len() { b.face(f as u32, src.face(f).map(|c| (of[c], code[c]))); }
    let mut out = vec![]; for c in rims { let f = face[c as usize]; let n = next_corner(&src, f, c); out.push(b.face(copy(f), [(src.corner_vert[c as usize], c), (src.corner_vert[n as usize], n), (of[n as usize], code[n as usize]), (of[c as usize], code[c as usize])])); }
    *m = b.finish(); Ok(out)
}
/// Moves the chosen region along its normals. On the rim these are of the faces beside the cut edges, inside of all faces by their angles.
#[allow(clippy::too_many_arguments)]
fn sink(src: &Mesh, o: &InsetOptions, chosen: &[bool], fnorm: &[DVec3], face: &[u32], of: &[u32], rims: &[u32], b: &mut Builder) {
    let nv = b.positions.len(); let p = |v: u32| b.positions[v as usize].as_dvec3(); let mut deep = vec![false; nv]; for c in 0..of.len() { if chosen[face[c] as usize] { deep[of[c] as usize] = true; } }
    let (mut n, mut edge) = (vec![DVec3::ZERO; nv], vec![DVec3::ZERO; nv]); for f in 0..src.faces_len() { if chosen[f] { let r = src.face(f); for c in r.clone() { n[of[c] as usize] += fnorm[f] * src.corner_angle(&r, c) as f64; } } }
    // Each rim as (still, still, moved, moved) with the face it was cut from.
    let quads: Vec<([u32; 4], usize)> = rims.iter().map(|&c| { let f = face[c as usize]; let k = next_corner(src, f, c) as usize; let c = c as usize; ([src.corner_vert[c], src.corner_vert[k], of[k], of[c]], f as usize) }).collect();
    for (q, f) in &quads { for v in if o.outset { [q[0], q[1]] } else { [q[2], q[3]] } { edge[v as usize] += fnorm[*f]; } }
    for v in 0..nv { if edge[v] != DVec3::ZERO { n[v] = edge[v]; } n[v] = n[v].normalize_or_zero(); }
    let mut shell = vec![(0.0, 0.0); nv]; let mut len = vec![(0.0, 0u32); nv]; let mut add = |r: &[u32], f: usize| { let k = r.len(); for i in 0..k { let v = r[i] as usize; if !deep[v] { continue; } let (x, y) = (p(r[(i + k - 1) % k]) - p(r[i]), p(r[(i + 1) % k]) - p(r[i])); let a = x.cross(y).length().atan2(x.dot(y)); let c = n[v].dot(fnorm[f]).abs().max(1e-6); shell[v].0 += a; shell[v].1 += a / c; } };
    let mut row = vec![]; for f in 0..src.faces_len() { if !chosen[f] && !o.outset { continue; } row.clear(); row.extend(src.face(f).map(|c| of[c])); add(&row, f); } for (q, f) in &quads { add(q, *f); }
    if o.relative_offset { for f in 0..src.faces_len() { if chosen[f] { let r = src.face(f); for c in r { let w = next_corner(src, f as u32, c as u32) as usize; let d = src.positions[src.corner_vert[c] as usize].as_dvec3().distance(src.positions[src.corner_vert[w] as usize].as_dvec3()); for v in [of[c], of[w]] { len[v as usize].0 += d; len[v as usize].1 += 1; } } } } }
    for v in 0..nv { if deep[v] { let k = if o.even_offset && shell[v].0 > 1e-6 { shell[v].1 / shell[v].0 } else { 1.0 }; let s = if o.relative_offset { len[v].0 / len[v].1.max(1) as f64 } else { 1.0 }; b.positions[v] = (b.positions[v].as_dvec3() + n[v] * (k * o.depth as f64 * s)).as_vec3(); } }
}
