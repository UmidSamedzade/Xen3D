//! Modifiers bound to a shape: Mesh Deform (harmonic coordinates: Joshi et al., "Harmonic Coordinates for Character Articulation", 2007) and Laplacian Deform (Sorkine et al., "Laplacian Surface Editing", 2004).
//! Binding keeps the points; what follows from them is worked out when first needed and kept for the session.
use crate::{BIND_REST, BIND_TARGET, ModCtx, deform::{blend, moved}, util::*};
use rayon::prelude::*;
use std::{collections::HashMap, hash::{DefaultHasher, Hash, Hasher}, sync::{Arc, Mutex}};
use xen_anim::sparse::Spd;
use xen_core::*;

type Kept<T> = Mutex<Vec<(u64, Arc<T>)>>;
/// The latest few results, by what they were made of.
fn kept<T>(k: &Kept<T>, key: u64, f: impl FnOnce() -> Result<T>) -> Result<Arc<T>> { if let Some(v) = k.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == key) { return Ok(v.1.clone()); } let v = Arc::new(f()?); let mut k = k.lock().unwrap_or_else(|e| e.into_inner()); if k.len() >= 12 { k.remove(0); } k.push((key, v.clone())); Ok(v) }
fn points(p: &PropBag, k: &str) -> Option<Vec<Vec3>> { match p.get(k) { Some(PropValue::Floats(v)) => Some(v.chunks_exact(3).map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)).collect()), _ => None } }
fn key(h: &mut DefaultHasher, p: &[Vec3]) { for v in p { v.to_array().map(f32::to_bits).hash(h); } }

/// For each point of the mesh the pull of each cage vertex; none where the point lies outside.
struct Cage { start: Vec<u32>, vert: Vec<u32>, pull: Vec<f32> }
/// Mean value coordinates of a point in a polygon (Floater 2003).
fn in_face(q: DVec3, v: &[DVec3], out: &mut [f64]) {
    let n = v.len(); let d: Vec<DVec3> = v.iter().map(|v| *v - q).collect(); let l: Vec<f64> = d.iter().map(|d| d.length()).collect(); out.fill(0.0); if let Some(i) = l.iter().position(|l| *l < 1e-12) { out[i] = 1.0; return; }
    let t: Vec<f64> = (0..n).map(|i| { let j = (i + 1) % n; let c = d[i].cross(d[j]).length(); let k = l[i] * l[j] + d[i].dot(d[j]); if k.abs() < 1e-300 && c == 0.0 { 1e12 } else { (c / k.max(1e-300)).min(1e12) } }).collect(); if let Some(i) = t.iter().position(|t| *t >= 1e12) { let j = (i + 1) % n; let f = l[i] / (l[i] + l[j]); out[i] = 1.0 - f; out[j] = f; return; }
    for i in 0..n { out[i] = (t[(i + n - 1) % n] + t[i]) / l[i]; } let s: f64 = out.iter().sum(); if s != 0.0 { out.iter_mut().for_each(|o| *o /= s); }
}
fn cage(cage: &Mesh, verts: &[Vec3], precision: i32) -> Result<Cage> {
    let bad = |s: &str| XenError::invalid(format!("MESH_DEFORM: {s}")); let nc = cage.verts_len(); let pos: Vec<DVec3> = cage.positions.iter().map(|p| p.as_dvec3()).collect(); let Some((lo, hi)) = cage.bounds() else { return Err(bad("the cage is empty")) }; let tris = cage.loop_tris(); if tris.is_empty() { return Err(bad("the cage has no faces")); }
    let n = 1usize << precision.clamp(2, 8); let (lo, hi) = (lo.as_dvec3(), hi.as_dvec3()); let h = ((hi - lo).max_element() / (n as f64 - 3.0)).max(1e-9); let from = (lo + hi) * 0.5 - (hi - lo) * 0.5 - h * 1.013; let dims = ((hi - lo) / h + 3.5).as_uvec3().to_array().map(|d| (d as usize).max(3)); let id = |x: usize, y: usize, z: usize| x + dims[0] * (y + dims[1] * z); let total = dims[0] * dims[1] * dims[2]; let at = |i: usize| from + DVec3::new((i % dims[0]) as f64, (i / dims[0] % dims[1]) as f64, (i / (dims[0] * dims[1])) as f64) * h;
    // Where the grid's lines cross the cage: per axis and node, the first crossing on the way to the next node and the last.
    let hits: [HashMap<u32, (f64, u32, f64, u32)>; 3] = std::array::from_fn(|a| { let (b, c) = ((a + 1) % 3, (a + 2) % 3); let mut o: HashMap<u32, (f64, u32, f64, u32)> = HashMap::new(); for (ti, t) in tris.iter().enumerate() { let v = t.corners.map(|c| (pos[cage.corner_vert[c as usize] as usize] - from) / h); let (l, m) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
        for j in l[b].ceil().max(0.0) as usize..=(m[b].floor().max(0.0) as usize).min(dims[b] - 1) { for k in l[c].ceil().max(0.0) as usize..=(m[c].floor().max(0.0) as usize).min(dims[c] - 1) { let (q, r) = (j as f64, k as f64); let s = |i: usize, j: usize| (v[j][b] - v[i][b]) * (r - v[i][c]) - (v[j][c] - v[i][c]) * (q - v[i][b]); let w = [s(1, 2), s(2, 0), s(0, 1)]; let sum = w[0] + w[1] + w[2]; if sum.abs() < 1e-14 || w.iter().any(|w| w / sum < -1e-9) { continue; }
            let x = (v[0][a] * w[0] + v[1][a] * w[1] + v[2][a] * w[2]) / sum; let i = x.floor(); if i < 0.0 || i as usize + 1 >= dims[a] { continue; } let mut g = [0; 3]; g[a] = i as usize; g[b] = j; g[c] = k; let f = x - i; let e = o.entry(id(g[0], g[1], g[2]) as u32).or_insert((f, ti as u32, f, ti as u32)); if f < e.0 { (e.0, e.1) = (f, ti as u32); } if f > e.2 { (e.2, e.3) = (f, ti as u32); } } } } o });
    // Inside is what cannot be reached from a corner of the grid without crossing the cage.
    let step = [1, dims[0], dims[0] * dims[1]]; let near = |i: usize| -> [Option<usize>; 6] { let g = [i % dims[0], i / dims[0] % dims[1], i / step[2]]; std::array::from_fn(|k| { let a = k / 2; if k % 2 == 0 { (g[a] + 1 < dims[a]).then(|| i + step[a]) } else { (g[a] > 0).then(|| i - step[a]) } }) }; let cut = |i: usize, k: usize| -> Option<(f64, u32)> { if k % 2 == 0 { hits[k / 2].get(&(i as u32)).map(|e| (e.0, e.1)) } else { hits[k / 2].get(&((i - step[k / 2]) as u32)).map(|e| (1.0 - e.2, e.3)) } };
    let mut inner = vec![NONE; total]; { let mut out = vec![false; total]; let mut left = vec![0usize]; out[0] = true; while let Some(i) = left.pop() { for (k, j) in near(i).into_iter().enumerate() { if let Some(j) = j && !out[j] && cut(i, k).is_none() { out[j] = true; left.push(j); } } } let mut c = 0; for i in 0..total { if !out[i] { inner[i] = c; c += 1; } } }
    let nodes: Vec<usize> = (0..total).filter(|i| inner[*i] != NONE).collect(); if nodes.is_empty() { return Err(bad("the cage encloses nothing; is it closed?")); }
    // Laplace's equation with the cage's own coordinates on its surface; nearer crossings hold tighter.
    struct Row { diag: f64, to: [u32; 6], by: [f64; 6], edge: SmallVec<[(u32, f64); 6]> } let mut face = vec![]; let mut place: HashMap<(usize, usize), u32> = HashMap::new(); for (r, i) in nodes.iter().enumerate() { for k in 0..6 { if cut(*i, k).is_some() { place.insert((r, k), face.len() as u32); face.push((r, k)); } } }
    let on: Vec<(u32, Vec<f64>)> = face.par_iter().map(|(r, k)| { let i = nodes[*r]; let (f, t) = cut(i, *k).unwrap_or((0.0, 0)); let mut d = DVec3::ZERO; d[k / 2] = if k % 2 == 0 { f } else { -f }; let q = at(i) + d * h; let fc = tris[t as usize].face; let v: Vec<DVec3> = cage.face_verts(fc as usize).iter().map(|v| pos[*v as usize]).collect(); let mut w = vec![0.0; v.len()]; in_face(q, &v, &mut w); (fc, w) }).collect();
    let rows: Vec<Row> = nodes.par_iter().enumerate().map(|(r, i)| { let mut o = Row { diag: 0.0, to: [NONE; 6], by: [0.0; 6], edge: SmallVec::new() }; for (k, j) in near(*i).into_iter().enumerate() { if let Some((f, _)) = cut(*i, k) { let w = 1.0 / f.max(1e-3); o.diag += w; o.edge.push((place[&(r, k)], w)); } else if let Some(j) = j && inner[j] != NONE { o.diag += 1.0; o.to[k] = inner[j]; o.by[k] = 1.0; } } o.diag = o.diag.max(1e-9); o }).collect();
    // What a point takes from the nodes and crossings around it.
    let field = xen_sdf::MeshField::new(cage)?; let mix: Vec<SmallVec<[(u32, f64, bool); 16]>> = verts.par_iter().map(|p| {
        let q = (p.as_dvec3() - from) / h; let mut o = SmallVec::new(); if q.min_element() < 0.0 || (0..3).any(|a| q[a] >= (dims[a] - 1) as f64) || !field.inside(p.as_dvec3()) { return o; } let g = q.floor(); let f = q - g; let base = id(g.x as usize, g.y as usize, g.z as usize); let mut sum = 0.0;
        for c in 0..8 { let mut w = 1.0; let mut i = base; for a in 0..3 { if c >> a & 1 == 1 { w *= f[a]; i += step[a]; } else { w *= 1.0 - f[a]; } } if w <= 0.0 { continue; } if inner[i] != NONE { o.push((inner[i], w, true)); sum += w; continue; }
            // A corner outside: carried on from the crossings on its lines into the cage.
            let mut l: SmallVec<[(u32, u32, f64); 6]> = SmallVec::new(); for (k, j) in near(i).into_iter().enumerate() { if let Some(j) = j && inner[j] != NONE && let Some((d, _)) = cut(j, k ^ 1) { l.push((inner[j], place[&(inner[j] as usize, k ^ 1)], (1.0 / d.max(0.05)).min(4.0))); } } if l.is_empty() { continue; } let each = w / l.len() as f64; sum += w; for (n, e, t) in l { o.push((e, each * t, false)); o.push((n, each * (1.0 - t), true)); } }
        if sum > 0.0 { o.iter_mut().for_each(|x| x.1 /= sum); } o
    }).collect();
    // One system for each vertex of the cage, solved by conjugate gradients.
    let mut touch: Vec<Vec<(u32, f64)>> = vec![vec![]; nc]; for (i, (f, w)) in on.iter().enumerate() { for (v, w) in cage.face_verts(*f as usize).iter().zip(w) { if *w != 0.0 { touch[*v as usize].push((i as u32, *w)); } } } let whose: Vec<u32> = face.iter().map(|f| f.0 as u32).collect(); let tight: Vec<f64> = face.iter().map(|(r, k)| rows[*r].edge.iter().find(|e| e.0 == place[&(*r, *k)]).map_or(0.0, |e| e.1)).collect();
    let n = rows.len(); let pulls: Vec<Vec<(u32, f32)>> = (0..nc).into_par_iter().map(|c| {
        let mut b = vec![0.0; n]; let mut edge: HashMap<u32, f64> = HashMap::new(); for (e, w) in &touch[c] { b[whose[*e as usize] as usize] += tight[*e as usize] * w; edge.insert(*e, *w); } let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>(); let goal = b.iter().map(|b| b * b).sum::<f64>() * 1e-12; if goal == 0.0 { return vec![]; } let mut x = vec![0.0; n]; let mut r = b; let mut z: Vec<f64> = r.iter().zip(&rows).map(|(r, a)| r / a.diag).collect(); let mut p = z.clone(); let mut q = vec![0.0; n]; let mut rz = dot(&r, &z);
        for _ in 0..4000 { for (q, (i, a)) in q.iter_mut().zip(rows.iter().enumerate()) { let mut s = a.diag * p[i]; for k in 0..6 { if a.to[k] != NONE { s -= a.by[k] * p[a.to[k] as usize]; } } *q = s; } let k = dot(&p, &q); if k <= 0.0 { break; } let a = rz / k; for i in 0..n { x[i] += a * p[i]; r[i] -= a * q[i]; } if dot(&r, &r) <= goal { break; } for i in 0..n { z[i] = r[i] / rows[i].diag; } let k = dot(&r, &z); let f = k / rz; rz = k; for i in 0..n { p[i] = z[i] + f * p[i]; } }
        mix.iter().enumerate().filter_map(|(v, l)| { if l.is_empty() { return None; } let w: f64 = l.iter().map(|(i, w, node)| w * if *node { x[*i as usize] } else { edge.get(i).copied().unwrap_or(0.0) }).sum(); (w.abs() > 1e-6).then_some((v as u32, w as f32)) }).collect()
    }).collect();
    let l = Csr::new(verts.len(), pulls.iter().enumerate().flat_map(|(c, l)| l.iter().enumerate().map(move |(i, x)| (x.0, (c as u32, i as u32)))).map(|(v, (c, _))| (v, c)).collect::<Vec<_>>().into_iter()); let mut pull = vec![0f32; l.items.len()]; let mut next = l.start.clone(); for p in &pulls { for (v, w) in p { pull[next[*v as usize] as usize] = *w; next[*v as usize] += 1; } }
    // Whole again after what was left out.
    for v in 0..verts.len() { let r = l.start[v] as usize..l.start[v + 1] as usize; let s: f32 = pull[r.clone()].iter().sum(); if s > 1e-3 { pull[r].iter_mut().for_each(|w| *w /= s); } } Ok(Cage { start: l.start, vert: l.items, pull })
}
pub fn mesh_deform(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    static KEPT: Kept<Cage> = Mutex::new(vec![]); let Some(id) = p.object("object") else { return Ok(m.clone()) }; if !p.bool("is_bound") { return Ok(m.clone()); } let (Some(rest), Some(was)) = (points(p, BIND_REST), points(p, BIND_TARGET)) else { return Ok(m.clone()) }; let (now, mat) = ctx.object_mesh(id)?;
    if rest.len() != m.verts_len() { return Err(XenError::invalid(format!("MESH_DEFORM: the mesh has {} vertices, {} when it was bound; bind it again", m.verts_len(), rest.len()))); } if was.len() != now.verts_len() { return Err(XenError::invalid(format!("MESH_DEFORM: the cage has {} vertices, {} when it was bound; bind it again", now.verts_len(), was.len()))); }
    let mut h = DefaultHasher::new(); key(&mut h, &rest); key(&mut h, &was); now.corner_vert.hash(&mut h); now.face_offsets.hash(&mut h); p.i32("precision").hash(&mut h); let c = kept(&KEPT, h.finish(), || cage(&Mesh { positions: was.clone(), ..(*now).clone() }, &rest, p.i32("precision")))?;
    let d: Vec<Vec3> = now.positions.iter().zip(&was).map(|(a, b)| mat.transform_point3(*a) - *b).collect(); Ok(blend(m, &group_of(m, p), |i, v, w| { let r = c.start[i] as usize..c.start[i + 1] as usize; v + c.vert[r.clone()].iter().zip(&c.pull[r]).map(|(k, q)| d[*k as usize] * *q).sum::<Vec3>() * w }))
}

/// Cotangent weights of the shape at binding, their normal matrix with the anchors taken apart, and for each vertex the neighbour that tells how it turns.
struct Surface { start: Vec<u32>, col: Vec<u32>, val: Vec<f64>, diag: Vec<f64>, delta: Vec<DVec3>, frame: Vec<DMat3>, by: Vec<u32>, tris: Vec<[u32; 3]>, spd: Spd }
fn normals(p: &[DVec3], tris: &[[u32; 3]]) -> Vec<DVec3> { let mut n = vec![DVec3::ZERO; p.len()]; for t in tris { let [a, b, c] = t.map(|i| p[i as usize]); let k = (b - a).cross(c - a); for i in t { n[*i as usize] += k; } } n.into_iter().map(|n| n.normalize_or_zero()).collect() }
fn frame(n: DVec3, e: DVec3) -> DMat3 { let t = (e - n * e.dot(n)).normalize_or_zero(); if t == DVec3::ZERO || n == DVec3::ZERO { DMat3::IDENTITY } else { DMat3::from_cols(t, n, t.cross(n)) } }
fn surface(m: &Mesh, rest: &[Vec3], anchors: &[u32]) -> Result<Surface> {
    let n = rest.len(); let p: Vec<DVec3> = rest.iter().map(|p| p.as_dvec3()).collect(); let tris: Vec<[u32; 3]> = m.loop_tris().iter().map(|t| t.corners.map(|c| m.corner_vert[c as usize])).collect(); let mut l: Vec<(u32, u32, f64)> = Vec::with_capacity(tris.len() * 6);
    for t in &tris { for i in 0..3 { let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]); let (u, v) = (p[a as usize] - p[c as usize], p[b as usize] - p[c as usize]); let s = u.cross(v).length(); let w = if s > 1e-20 { u.dot(v) / s } else { 0.0 }; l.push((a, b, w)); l.push((b, a, w)); } } l.par_sort_unstable_by_key(|x| (x.0, x.1));
    let (mut start, mut col, mut val) = (vec![0u32; n + 1], vec![], Vec::<f64>::new()); let mut last = None; for (a, b, w) in l { if last == Some((a, b)) { if let Some(v) = val.last_mut() { *v -= w; } } else { col.push(b); val.push(-w); start[a as usize + 1] += 1; last = Some((a, b)); } } for i in 0..n { start[i + 1] += start[i]; }
    let row = |i: usize| { let r = start[i] as usize..start[i + 1] as usize; col[r.clone()].iter().copied().zip(val[r].iter().copied()) }; let diag: Vec<f64> = (0..n).map(|i| -row(i).map(|x| x.1).sum::<f64>()).collect();
    let delta = (0..n).into_par_iter().map(|i| p[i] * diag[i] + row(i).map(|(j, w)| p[j as usize] * w).sum::<DVec3>()).collect();
    // L'L + anchors; loose vertices hold on to where they are.
    let rows: Vec<Vec<(u32, f64)>> = (0..n).into_par_iter().with_min_len(256).map(|i| { let mut o: Vec<(u32, f64)> = vec![]; for (k, w) in row(i).chain([(i as u32, diag[i])]) { o.extend(row(k as usize).chain([(k, diag[k as usize])]).map(|(j, v)| (j, v * w))); } o.sort_unstable_by_key(|x| x.0); let mut q: Vec<(u32, f64)> = Vec::with_capacity(o.len() / 2); for (j, w) in o { match q.last_mut() { Some(l) if l.0 == j => l.1 += w, _ => q.push((j, w)) } } q }).collect();
    let mut hold = vec![0.0; n]; for a in anchors { hold[*a as usize] = 1.0; } let (mut s2, mut c2, mut v2, mut d2) = (vec![0u32], vec![], vec![], vec![0.0; n]); for (i, r) in rows.iter().enumerate() { for (j, w) in r { if *j as usize == i { d2[i] = w + hold[i] + 1e-9; } else { c2.push(*j); v2.push(*w); } } s2.push(c2.len() as u32); }
    let Some(spd) = Spd::new(&p, &d2, &s2, &c2, &v2) else { return Err(XenError::invalid("LAPLACIANDEFORM: the mesh is too large or has faces without area")) }; let mut by = vec![NONE; n]; for e in &m.edges { by[e[0] as usize] = by[e[0] as usize].min(e[1]); by[e[1] as usize] = by[e[1] as usize].min(e[0]); } let nr = normals(&p, &tris); let frame = (0..n).map(|i| if by[i] == NONE { DMat3::IDENTITY } else { frame(nr[i], p[by[i] as usize] - p[i]) }).collect();
    Ok(Surface { start, col, val, diag, delta, frame, by, tris, spd })
}
pub fn laplacian_deform(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    static KEPT: Kept<Surface> = Mutex::new(vec![]); if !p.bool("is_bind") { return Ok(m.clone()); } let Some(rest) = points(p, BIND_REST) else { return Ok(m.clone()) }; let Some(g) = group_of(m, p) else { return Ok(m.clone()) }; let n = m.verts_len(); if rest.len() != n { return Err(XenError::invalid(format!("LAPLACIANDEFORM: the mesh has {n} vertices, {} when it was bound; bind it again", rest.len()))); }
    let anchors: Vec<u32> = (0..n as u32).filter(|i| g[*i as usize] > 0.0).collect(); if anchors.is_empty() || m.faces_len() == 0 { return Ok(m.clone()); } let mut h = DefaultHasher::new(); key(&mut h, &rest); anchors.hash(&mut h); m.corner_vert.hash(&mut h); m.face_offsets.hash(&mut h); let s = kept(&KEPT, h.finish(), || surface(&Mesh { positions: rest.clone(), ..m.clone() }, &rest, &anchors))?;
    let solve = |d: &[DVec3]| -> Vec<DVec3> { let mut b: Vec<[f64; 4]> = (0..n).into_par_iter().with_min_len(1024).map(|i| { let r = s.start[i] as usize..s.start[i + 1] as usize; let v = d[i] * s.diag[i] + s.col[r.clone()].iter().zip(&s.val[r]).map(|(j, w)| d[*j as usize] * *w).sum::<DVec3>() + rest[i].as_dvec3() * 1e-9; [v.x, v.y, v.z, 0.0] }).collect(); for a in &anchors { let v = m.positions[*a as usize].as_dvec3(); let b = &mut b[*a as usize]; b[0] += v.x; b[1] += v.y; b[2] += v.z; } s.spd.solve(&b).into_iter().map(|x| DVec3::new(x[0], x[1], x[2])).collect() };
    let mut q = solve(&s.delta); for _ in 0..p.i32("iterations").max(0) { let nr = normals(&q, &s.tris); let d: Vec<DVec3> = (0..n).into_par_iter().with_min_len(1024).map(|i| if s.by[i] == NONE { s.delta[i] } else { frame(nr[i], q[s.by[i] as usize] - q[i]) * (s.frame[i].transpose() * s.delta[i]) }).collect(); q = solve(&d); } if q.iter().any(|v| !v.is_finite()) { return Err(XenError::invalid("LAPLACIANDEFORM: no solution for this shape")); } Ok(moved(m, q.into_iter().map(|v| v.as_vec3()).collect()))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn f3(v: &serde_json::Value) -> Vec<Vec3> { v.as_array().unwrap().iter().map(|v| { let a: Vec<f32> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect(); Vec3::from_slice(&a) }).collect() }
    fn mesh(p: Vec<Vec3>, f: &serde_json::Value) -> Mesh { let f: Vec<Vec<u32>> = serde_json::from_value(f.clone()).unwrap(); Mesh::from_polygons("m", p, &[], &f).unwrap() }
    fn data() -> serde_json::Value { serde_json::from_str(include_str!("../tests/fixtures/bound.json")).unwrap() }
    /// Blender's own solution moves by up to 0.05 between precisions; ours lies as near.
    #[test] fn harmonic_like_blender() {
        let d = &data()["meshdeform"]; let c = mesh(f3(&d["cage"]), &d["cagef"]); let rest = f3(&d["sphere"]); let mut to = c.positions.clone(); to[7] = Vec3::new(1.6, 1.5, 1.4); to[0].z = -1.5;
        for (k, near) in [("4", 0.03), ("5", 0.012)] { let w = cage(&c, &rest, k.parse().unwrap()).unwrap(); let want = f3(&d[k]); for i in 0..rest.len() { let r = w.start[i] as usize..w.start[i + 1] as usize; let p = rest[i] + w.vert[r.clone()].iter().zip(&w.pull[r]).map(|(v, k)| (to[*v as usize] - c.positions[*v as usize]) * *k).sum::<Vec3>(); assert!(p.distance(want[i]) < near, "{k}: {i} {}", p.distance(want[i])); } }
    }
    #[test] fn laplacian_like_blender() {
        let d = &data()["lap"]; let rest = f3(&d["co"]); let mut m = mesh(rest.clone(), &d["f"]); m.vertex_groups = vec!["A".into()]; let a: Vec<usize> = serde_json::from_value(d["a"].clone()).unwrap(); m.weights = (0..rest.len()).map(|i| if a.contains(&i) { std::iter::once((0u16, 1.0f32)).collect() } else { Default::default() }).collect(); let mut p = Modifier::new("l", "LAPLACIANDEFORM").unwrap().props; p.set_raw("vertex_group", "A"); p.set_raw("is_bind", true); p.set_raw(BIND_REST, PropValue::Floats(rest.iter().flat_map(|p| p.to_array()).map(|x| x as f64).collect()));
        let still = laplacian_deform(&m, &p).unwrap(); for (a, b) in still.positions.iter().zip(&rest) { assert!(a.distance(*b) < 1e-4); }
        for (k, v) in d["moved"].as_object().unwrap() { m.positions[k.parse::<usize>().unwrap()] = Vec3::from_slice(&v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect::<Vec<_>>()); }
        for (it, near) in [(1, 0.03), (2, 0.05), (5, 0.08)] { p.set_raw("iterations", it); let q = laplacian_deform(&m, &p).unwrap(); let want = f3(&d[format!("it{it}")]); let far = q.positions.iter().zip(&want).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max); assert!(far < near, "{it}: {far}"); }
    }
}
