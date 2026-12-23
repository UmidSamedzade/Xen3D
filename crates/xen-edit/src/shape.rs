//! Tools that only move vertices: smoothing, flattening, circles, even spacing.
use xen_core::*;
use rayon::prelude::*;
use xen_mesh::{edit::*, ops::Geom};

fn d(p: Vec3) -> DVec3 { p.as_dvec3() }
fn put(m: &mut Mesh, v: u32, to: DVec3, k: f64, lock: [bool; 3]) { let p = &mut m.positions[v as usize]; let q = d(*p) + (to - d(*p)) * k; for i in 0..3 { if !lock[i] { p[i] = q[i] as f32; } } }

/// Moves vertices towards the mean of those they have an edge to.
pub fn smooth_vert(m: &mut Mesh, verts: &[u32], factor: f32, axes: [bool; 3], repeat: u32) -> Result<()> {
    let on = flags(m.verts_len(), verts, "vertex")?; let ve = vert_edges(m);
    for _ in 0..repeat { let p = &m.positions; let q: Vec<Vec3> = p.par_iter().enumerate().with_min_len(1024).map(|(i, &x)| { let e = ve.row(i as u32); if !on[i] || e.is_empty() { return x; } let s: DVec3 = e.iter().map(|&e| { let [a, b] = m.edges[e as usize]; d(p[(a ^ b) as usize ^ i]) }).sum(); let t = d(x).lerp(s / e.len() as f64, factor as f64).as_vec3(); Vec3::new(if axes[0] { t.x } else { x.x }, if axes[1] { t.y } else { x.y }, if axes[2] { t.z } else { x.z }) }).collect(); m.positions = q; }
    Ok(())
}
/// Pulls the corners of every chosen face with more than three into its plane; shared vertices go to the mean of what their faces ask.
pub fn planar_faces(m: &mut Mesh, faces: &[u32], factor: f32, iterations: u32) -> Result<()> {
    flags(m.faces_len(), faces, "face")?; let faces: Vec<u32> = faces.iter().copied().filter(|&f| m.face(f as usize).len() > 3).collect();
    let planes: Vec<(DVec3, DVec3)> = faces.iter().map(|&f| { let v = m.face_verts(f as usize); (newell(v.iter().map(|&v| m.positions[v as usize])).normalize_or_zero(), v.iter().map(|&v| d(m.positions[v as usize])).sum::<DVec3>() / v.len() as f64) }).collect();
    for _ in 0..iterations {
        let mut s = vec![(DVec3::ZERO, 0u32); m.verts_len()];
        for (&f, &(n, c)) in faces.iter().zip(&planes) { let v = m.face_verts(f as usize); for &v in v { let p = d(m.positions[v as usize]); let s = &mut s[v as usize]; s.0 += p - n * (p - c).dot(n); s.1 += 1; } }
        for (p, (s, n)) in m.positions.iter_mut().zip(s) { if n > 0 { *p = d(*p).lerp(s / n as f64, factor as f64).as_vec3(); } }
    }
    Ok(())
}
/// Chosen faces that hang together over edges.
fn islands(m: &Mesh, faces: &[u32]) -> Vec<Vec<u32>> {
    let on = { let mut o = vec![false; m.faces_len()]; for &f in faces { if let Some(x) = o.get_mut(f as usize) { *x = true; } } o }; let ec = edge_corners(m); let face = m.corner_faces(); let mut seen = vec![false; on.len()]; let mut out = vec![];
    for f in 0..on.len() { if !on[f] || seen[f] { continue; } seen[f] = true; let mut l = vec![f as u32]; let mut i = 0; while i < l.len() { for c in m.face(l[i] as usize) { for &o in ec.row(m.corner_edge[c]) { let g = face[o as usize]; if on[g as usize] && !std::mem::replace(&mut seen[g as usize], true) { l.push(g); } } } i += 1; } out.push(l); }
    out
}
/// The least square plane's normal of some points.
fn plane(p: &[DVec3]) -> DVec3 {
    let c = p.iter().sum::<DVec3>() / p.len().max(1) as f64; let mut a = [[0.0f64; 3]; 3]; for q in p { let q = *q - c; for i in 0..3 { for j in 0..3 { a[i][j] += q[i] * q[j]; } } } let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..24 { for (i, j) in [(0, 1), (0, 2), (1, 2)] { if a[i][j].abs() < 1e-300 { continue; } let t = (a[j][j] - a[i][i]) / (2.0 * a[i][j]); let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt()); let c = 1.0 / (t * t + 1.0).sqrt(); let s = t * c; for k in 0..3 { let (x, y) = (a[k][i], a[k][j]); a[k][i] = c * x - s * y; a[k][j] = s * x + c * y; } for k in 0..3 { let (x, y) = (a[i][k], a[j][k]); a[i][k] = c * x - s * y; a[j][k] = s * x + c * y; let (x, y) = (v[k][i], v[k][j]); v[k][i] = c * x - s * y; v[k][j] = s * x + c * y; } } }
    let k = (0..3).min_by(|&i, &j| a[i][i].total_cmp(&a[j][j])).unwrap_or(2); DVec3::new(v[0][k], v[1][k], v[2][k])
}
/// Flattens every island of the chosen faces (or, without faces, all the chosen vertices) into one plane. `view`: the plane's normal; none: the faces' own.
pub fn flatten(m: &mut Mesh, g: &Geom, factor: f32, view: Option<Vec3>, lock: [bool; 3]) -> Result<()> {
    let on = flags(m.verts_len(), &g.verts, "vertex")?; flags(m.faces_len(), &g.faces, "face")?;
    let parts: Vec<(Vec<u32>, DVec3)> = if g.faces.is_empty() { if on.iter().any(|x| *x) { let v: Vec<u32> = (0..on.len() as u32).filter(|&v| on[v as usize]).collect(); let p: Vec<DVec3> = v.iter().map(|&v| d(m.positions[v as usize])).collect(); let n = plane(&p); vec![(v, n)] } else { vec![] } } else { islands(m, &g.faces).into_iter().map(|l| { let n: DVec3 = l.iter().map(|&f| newell(m.face_verts(f as usize).iter().map(|&v| m.positions[v as usize]))).sum(); let mut v: Vec<u32> = l.iter().flat_map(|&f| m.face_verts(f as usize)).copied().collect(); v.sort_unstable(); v.dedup(); (v, n) }).collect() };
    for (v, n) in parts { let n = view.map(d).unwrap_or(n).normalize_or_zero(); if v.len() < 3 { continue; } let c = v.iter().map(|&v| d(m.positions[v as usize])).sum::<DVec3>() / v.len() as f64; for v in v { let p = d(m.positions[v as usize]); put(m, v, p - n * (p - c).dot(n), factor as f64, lock); } }
    Ok(())
}
/// Edges put in rows, lowest edge first: the vertices, and whether the row closes. Where more than two meet, rows end.
pub fn chains(m: &Mesh, edges: &[u32]) -> Vec<(Vec<u32>, bool)> {
    let mut at: std::collections::HashMap<u32, SmallVec<[u32; 2]>> = Default::default(); for &e in edges { for v in m.edges[e as usize] { at.entry(v).or_default().push(e); } } let mut seen = std::collections::HashSet::new(); let mut out = vec![];
    for &e in edges {
        if !seen.insert(e) { continue; } let [a, b] = m.edges[e as usize]; let mut row = std::collections::VecDeque::from([a, b]); let mut closed = false;
        for end in 0..2 { loop { let v = if end == 0 { *row.back().unwrap_or(&b) } else { *row.front().unwrap_or(&a) }; if at[&v].len() != 2 { break; } let Some(&n) = at[&v].iter().find(|x| !seen.contains(x)) else { closed = row.len() > 3 && row.front() == row.back(); break }; seen.insert(n); let [x, y] = m.edges[n as usize]; let o = if x == v { y } else { x }; if end == 0 { row.push_back(o); } else { row.push_front(o); } } if closed { break; } }
        if closed { row.pop_back(); } out.push((row.into(), closed));
    }
    out
}
/// The rows of a selection: outlines of face islands, then the chosen edges beside no chosen face.
fn rows(m: &Mesh, g: &Geom) -> Vec<(Vec<u32>, bool)> {
    let mut n = vec![0u8; m.edges_len()]; for &f in &g.faces { for c in m.face(f as usize) { n[m.corner_edge[c] as usize] += 1; } } let mut l: Vec<u32> = (0..n.len() as u32).filter(|&e| n[e as usize] == 1).collect(); l.extend(g.edges.iter().filter(|&&e| n[e as usize] == 0)); chains(m, &l)
}
#[derive(Clone, Copy, Debug)]
pub struct Circle { pub factor: f32, /// 0: found from the points.
    pub radius: f32, pub angle: f32, /// Fit inside the points instead of between them.
    pub contract: bool, pub flatten: f32, pub regular: bool, pub lock: [bool; 3] }
/// Makes circles of closed rows.
pub fn circularize(m: &mut Mesh, g: &Geom, o: &Circle) -> Result<()> {
    flags(m.verts_len(), &g.verts, "vertex")?; flags(m.edges_len(), &g.edges, "edge")?; let on = flags(m.faces_len(), &g.faces, "face")?; let start = m.positions.clone(); let vf = (o.flatten < 1.0).then(|| vert_corners(m)); let face = m.corner_faces(); let ec = edge_corners(m);
    for (mut row, closed) in rows(m, g) {
        let n = row.len(); if !closed || n < 3 { continue; }
        // The way round: as the chosen faces inside run.
        if let Some(e) = m.edges.iter().position(|e| (e[0] == row[0] && e[1] == row[1]) || (e[1] == row[0] && e[0] == row[1])) && let Some(&c) = ec.row(e as u32).iter().find(|&&c| g.faces.is_empty() || on[face[c as usize] as usize]) && m.corner_vert[c as usize] != row[0] { row.reverse(); }
        let p: Vec<DVec3> = row.iter().map(|&v| d(start[v as usize])).collect(); let c = p.iter().sum::<DVec3>() / n as f64; let nor = (0..n).map(|i| (p[i] - c).cross(p[(i + 1) % n] - c)).sum::<DVec3>().normalize_or_zero(); if nor == DVec3::ZERO { continue; } let x = nor.any_orthonormal_vector(); let y = nor.cross(x); let q: Vec<DVec2> = p.iter().map(|p| DVec2::new((*p - c).dot(x), (*p - c).dot(y))).collect();
        let (mid, mut r) = if o.contract { let mut s = (DVec2::ZERO, 0.0); for i in 0..n { let (a, b) = (q[i], q[(i + 1) % n]); let l = a.distance(b); s.0 += (a + b) * 0.5 * l; s.1 += l; } let k = if s.1 > 0.0 { s.0 / s.1 } else { DVec2::ZERO }; (k, q.iter().map(|a| a.distance(k)).fold(f64::MAX, f64::min)) } else { fit(&q) }; if o.radius > 0.0 { r = o.radius as f64; }
        let ang: Vec<f64> = q.iter().map(|a| { let a = *a - mid; a.y.atan2(a.x) }).collect(); let step = std::f64::consts::TAU / n as f64;
        let (s, k) = (0..n).fold((0.0, 0.0), |a, i| { let x = ang[i] - ang[0] - step * i as f64; (a.0 + x.sin(), a.1 + x.cos()) }); let off = s.atan2(k);
        for i in 0..n { let a = if o.regular { ang[0] + off + step * i as f64 } else { ang[i] } - o.angle as f64; let mut t = c + x * (mid.x + r * a.cos()) + y * (mid.y + r * a.sin());
            if let Some(vf) = &vf { let near = onto(m, &start, vf, row[i], &face, t, nor); t = near.lerp(t, o.flatten as f64); } put(m, row[i], t, o.factor as f64, o.lock); }
    }
    Ok(())
}
/// Where a point lands on the faces round a vertex along a direction; on the closest spot when it misses them.
fn onto(m: &Mesh, p: &[Vec3], vc: &Csr, v: u32, face: &[u32], t: DVec3, n: DVec3) -> DVec3 {
    let mut hit: Option<(f64, DVec3)> = None; let mut near: Option<(f64, DVec3)> = None; let mut faces: Vec<u32> = vec![]; for &c in vc.row(v) { for x in m.face(face[c as usize] as usize) { for &c in vc.row(m.corner_vert[x]) { faces.push(face[c as usize]); } } } faces.sort_unstable(); faces.dedup();
    for f in faces { let v = m.face_verts(f as usize); for i in 1..v.len() - 1 { let [a, b, c] = [v[0], v[i], v[i + 1]].map(|v| d(p[v as usize])); let k = (b - a).cross(c - a); let den = k.dot(n); if den.abs() > 1e-12 { let s = k.dot(a - t) / den; let q = t + n * s; if [(a, b), (b, c), (c, a)].iter().all(|(u, w)| (*w - *u).cross(q - *u).dot(k) >= -1e-9) && hit.is_none_or(|h| s.abs() < h.0) { hit = Some((s.abs(), q)); } } let q = closest(t, a, b, c); let l = q.distance(t); if near.is_none_or(|h| l < h.0) { near = Some((l, q)); } } }
    hit.or(near).map_or(t, |x| x.1)
}
fn closest(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    let n = (b - a).cross(c - a); let k = n.length_squared(); if k > 0.0 { let q = p - n * ((p - a).dot(n) / k); if [(a, b), (b, c), (c, a)].iter().all(|(u, w)| (*w - *u).cross(q - *u).dot(n) >= 0.0) { return q; } }
    [(a, b), (b, c), (c, a)].into_iter().map(|(u, w)| { let e = w - u; u + e * ((p - u).dot(e) / e.length_squared().max(1e-300)).clamp(0.0, 1.0) }).min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p))).unwrap_or(p)
}
/// The circle with the least squares of distances to it (Gauss-Newton).
fn fit(q: &[DVec2]) -> (DVec2, f64) {
    let mut c = DVec2::ZERO; let n = q.len() as f64; let mean = |c: DVec2| q.iter().map(|a| a.distance(c)).sum::<f64>() / n;
    for _ in 0..200 { let r = mean(c); let u: Vec<DVec2> = q.iter().map(|a| (c - *a).normalize_or_zero()).collect(); let m = u.iter().sum::<DVec2>() / n; let (mut a, mut b, mut e, mut g) = (0.0, 0.0, 0.0, DVec2::ZERO); for (u, a_) in u.iter().zip(q) { let w = *u - m; a += w.x * w.x; b += w.x * w.y; e += w.y * w.y; g += w * (a_.distance(c) - r); } let det = a * e - b * b; if det.abs() < 1e-18 { break; } let s = DVec2::new(e * g.x - b * g.y, a * g.y - b * g.x) / det; c -= s; if s.length() < 1e-13 { break; } }
    (c, mean(c))
}
/// Spreads the vertices of rows evenly, along a natural cubic through them or along their edges.
pub fn space_evenly(m: &mut Mesh, g: &Geom, cubic: bool, factor: f32, lock: [bool; 3]) -> Result<()> {
    flags(m.edges_len(), &g.edges, "edge")?; flags(m.faces_len(), &g.faces, "face")?;
    for (mut row, closed) in rows(m, g) {
        if closed { let k = (0..row.len()).min_by_key(|&i| row[i]).unwrap_or(0); row.rotate_left(k); } if row.len() < 3 { continue; }
        let mut p: Vec<DVec3> = row.iter().map(|&v| d(m.positions[v as usize])).collect(); if closed { p.push(p[0]); } let mut t = vec![0.0]; for i in 1..p.len() { t.push(t[i - 1] + p[i].distance(p[i - 1])); } let total = t[t.len() - 1]; if total <= 0.0 { continue; } let k = if cubic { spline(&t, &p, closed) } else { vec![DVec3::ZERO; p.len()] }; let n = p.len() - 1; let mut s = 0;
        for i in 1..n { let x = total * i as f64 / n as f64; while s + 1 < n && t[s + 1] < x { s += 1; } let h = (t[s + 1] - t[s]).max(1e-300); let (a, b) = ((t[s + 1] - x) / h, (x - t[s]) / h); let q = p[s] * a + p[s + 1] * b + (k[s] * (a * a * a - a) + k[s + 1] * (b * b * b - b)) * (h * h / 6.0); put(m, row[i], q, factor as f64, lock); }
    }
    Ok(())
}
/// Second derivatives of the interpolating cubic: zero at open ends, periodic when closed.
pub fn spline(t: &[f64], p: &[DVec3], closed: bool) -> Vec<DVec3> {
    let n = t.len() - 1; let h = |i: usize| (t[i + 1] - t[i]).max(1e-12); if n < 2 { return vec![DVec3::ZERO; n + 1]; } let slope = |i: usize| (p[i + 1] - p[i]) / h(i);
    let tri = |a: &[f64], b: &[f64], c: &[f64], r: &[DVec3]| -> Vec<DVec3> { let m = b.len(); let (mut b, mut r) = (b.to_vec(), r.to_vec()); for i in 1..m { let w = a[i] / b[i - 1]; b[i] -= w * c[i - 1]; let q = r[i - 1]; r[i] -= q * w; } let mut x = vec![DVec3::ZERO; m]; for i in (0..m).rev() { x[i] = (r[i] - if i + 1 < m { x[i + 1] * c[i] } else { DVec3::ZERO }) / b[i]; } x };
    if !closed { let (a, b, c, r): (Vec<_>, Vec<_>, Vec<_>, Vec<_>) = (1..n).fold((vec![], vec![], vec![], vec![]), |mut s, i| { s.0.push(h(i - 1)); s.1.push(2.0 * (h(i - 1) + h(i))); s.2.push(h(i)); s.3.push((slope(i) - slope(i - 1)) * 6.0); s }); let mut o = vec![DVec3::ZERO]; o.extend(tri(&a, &b, &c, &r)); o.push(DVec3::ZERO); return o; }
    // Sherman-Morrison for the corners of the periodic matrix.
    let pre = |i: usize| if i == 0 { n - 1 } else { i - 1 }; let a: Vec<f64> = (0..n).map(|i| h(pre(i))).collect(); let mut b: Vec<f64> = (0..n).map(|i| 2.0 * (h(pre(i)) + h(i))).collect(); let c: Vec<f64> = (0..n).map(h).collect(); let r: Vec<DVec3> = (0..n).map(|i| (slope(i) - slope(pre(i))) * 6.0).collect();
    let (al, be) = (c[n - 1], a[0]); let g = -b[0]; b[0] -= g; b[n - 1] -= al * be / g; let x = tri(&a, &b, &c, &r); let mut u = vec![DVec3::ZERO; n]; u[0] = DVec3::splat(g); u[n - 1] = DVec3::splat(al); let z = tri(&a, &b, &c, &u); let f = (x[0] + x[n - 1] * (be / g)) / (1.0 + z[0].x + z[n - 1].x * be / g); let mut o: Vec<DVec3> = (0..n).map(|i| x[i] - z[i].x * f).collect(); o.push(o[0]); o
}
