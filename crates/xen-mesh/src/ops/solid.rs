//! Mirrors and convex hulls.
use super::*;
use crate::edit::*;

/// Keeps the side `direction` names ("X": positive x) and mirrors it over the other. Vertices within `dist` of the plane land on it.
pub fn symmetrize(m: &mut Mesh, direction: &str, dist: f32) -> Result<()> {
    let (neg, axis) = match direction.trim_start_matches("NEGATIVE_").trim_start_matches("POSITIVE_").trim_start_matches('-') { a @ ("X" | "Y" | "Z") => (direction.starts_with('-') || direction.starts_with("NEGATIVE"), "XYZ".find(a).unwrap_or(0)), _ => return Err(XenError::invalid(format!("direction '{direction}' is not one of X, -X, Y, -Y, Z, -Z"))) };
    let mut no = Vec3::ZERO; no[axis] = if neg { -1.0 } else { 1.0 }; let cut = bisect_plane(m, Vec3::ZERO, no, true, false, dist)?;
    let on = flags(m.verts_len(), &cut.verts, "vertex")?; for (p, o) in m.positions.iter_mut().zip(&on) { if *o { p[axis] = 0.0; } }
    copy_mirrored(m, |v| on[v as usize], |mut p| { p[axis] = -p[axis]; p }); Ok(())
}
fn copy_mirrored(m: &mut Mesh, shared: impl Fn(u32) -> bool, f: impl Fn(Vec3) -> Vec3) {
    let src = std::mem::take(m); let nv = src.verts_len(); let mut b = Builder::with_edges(&src); for i in 0..src.faces_len() { b.keep_face(i); }
    let map: Vec<u32> = (0..nv as u32).map(|v| if shared(v) { v } else { b.vert(f(src.positions[v as usize]), copy(v)) }).collect(); for (i, e) in src.edges.iter().enumerate() { b.edge(map[e[0] as usize], map[e[1] as usize], copy(i as u32)); }
    let flat = |i: usize| src.face_verts(i).iter().all(|&v| map[v as usize] == v);
    for i in 0..src.faces_len() { if flat(i) { continue; } let r = src.face(i); b.face(copy(i as u32), r.clone().map(|c| { let c = if c == r.start { c } else { r.end - (c - r.start) }; (map[src.corner_vert[c] as usize], copy(c as u32)) })); }
    *m = b.finish();
    if let Some(k) = &mut m.shape_keys { for k in &mut k.keys { let old = k.positions.clone(); for (v, &n) in map.iter().enumerate() { if n as usize != v { k.positions[n as usize] = f(old[v]); } } } }
    if let Some(Attribute { data: AttrData::Float3(v), .. }) = m.attributes.get_mut("custom_normal") { for x in &mut v[src.corners_len()..] { *x = f(*x) - f(Vec3::ZERO); } }
}
/// Adds a mirrored copy; with `merge_dist` over 0, vertices that land that near their originals weld to them.
pub fn mirror(m: &mut Mesh, geom: &Geom, matrix: &Mat4, merge_dist: f32, axis: usize) -> Result<Geom> {
    if axis > 2 { return Err(XenError::invalid(format!("axis is {axis}; 0, 1 or 2 is needed"))); } if matrix.determinant() == 0.0 { return Err(XenError::invalid("the mirror matrix cannot be inverted")); }
    let mut s = Vec3::ONE; s[axis] = -1.0; let t = *matrix * Mat4::from_scale(s) * matrix.inverse(); let mut g = duplicate(m, geom)?; let on = flags(m.faces_len(), &g.faces, "face")?; super::orient::flip(m, &on);
    let base = m.verts_len() - g.verts.len(); let mut from = vec![]; { let mut sel = super::remove::Sel::new(m, geom)?; sel = sel.close(m); for v in 0..base { if sel.v[v] { from.push(v as u32); } } }
    let mut target: Vec<u32> = (0..m.verts_len() as u32).collect(); let mut any = false;
    for (&v, &f) in g.verts.iter().zip(&from) { let p = t.transform_point3(m.positions[v as usize]); m.positions[v as usize] = p; if let Some(k) = &mut m.shape_keys { for k in &mut k.keys { k.positions[v as usize] = t.transform_point3(k.positions[v as usize]); } } if merge_dist > 0.0 && p.distance_squared(m.positions[f as usize]) <= merge_dist * merge_dist { target[v as usize] = f; any = true; } }
    if let Some(Attribute { data: AttrData::Float3(v), .. }) = m.attributes.get_mut("custom_normal") { let l = Mat3::from_mat4(t); for &f in &g.faces { for x in &mut v[m.face_offsets[f as usize] as usize..m.face_offsets[f as usize + 1] as usize] { *x = -(l * *x).normalize_or_zero(); } } }
    if any { let (_, r) = tracked(m, |m| weld(m, &target))?; g.verts = g.verts.iter().map(|&v| r.verts[target[v as usize] as usize]).collect(); g.edges = g.edges.iter().map(|&e| r.edges[e as usize]).filter(|e| *e != NONE).collect(); g.faces = g.faces.iter().map(|&f| r.faces[f as usize]).filter(|f| *f != NONE).collect(); }
    Ok(g)
}
/// Hull triangles, indices into `p`, facing out. Exact, so flat and repeated points are safe.
pub fn hull_triangles(p: &[Vec3]) -> Result<Vec<[u32; 3]>> {
    let flat = || XenError::invalid("a convex hull needs 4 points that are not in one plane"); if p.iter().any(|p| !p.is_finite()) { return Err(XenError::invalid("a hull point is not finite")); }
    let k = |v: u32| { let p = p[v as usize].as_dvec3(); robust::Coord3D { x: p.x, y: p.y, z: p.z } }; let above = |t: [u32; 3], v: u32| -robust::orient3d(k(t[0]), k(t[1]), k(t[2]), k(v)); // over 0: in front of t
    let q = |v: u32| p[v as usize].as_dvec3(); let all = 0..p.len() as u32; let far = |f: &dyn Fn(u32) -> f64| all.clone().map(|v| (f(v), v)).fold((0.0, NONE), |a, b| if b.0 > a.0 { b } else { a }).1;
    if p.len() < 4 { return Err(flat()); } let a = 0u32; let b = far(&|v| q(v).distance_squared(q(a))); if b == NONE { return Err(flat()); } let c = far(&|v| (q(b) - q(a)).cross(q(v) - q(a)).length_squared()); if c == NONE { return Err(flat()); } let d = far(&|v| above([a, b, c], v).abs()); if d == NONE { return Err(flat()); }
    let (b, c) = if above([a, b, c], d) > 0.0 { (c, b) } else { (b, c) };
    struct F { v: [u32; 3], n: [u32; 3], out: Vec<u32>, live: bool }
    let mut fs: Vec<F> = [([a, b, c], [2, 3, 1]), ([a, d, b], [3, 2, 0]), ([b, d, c], [1, 3, 0]), ([c, d, a], [2, 1, 0])].into_iter().map(|(v, n)| F { v, n, out: vec![], live: true }).collect();
    // n[i]: across the edge v[i] - v[i + 1].
    let edge = |x: &[u32; 3], a: u32, b: u32| (0..3).find(|&i| x[i] == a && x[(i + 1) % 3] == b); for i in 0..4 { for e in 0..3 { let (a, b) = (fs[i].v[e], fs[i].v[(e + 1) % 3]); if let Some(j) = (0..4).find(|&j| edge(&fs[j].v, b, a).is_some()) { fs[i].n[e] = j as u32; } } }
    for v in all.clone() { if let Some(f) = (0..4).find(|&f| above(fs[f].v, v) > 0.0) { fs[f].out.push(v); } } let mut todo: Vec<u32> = (0..4).collect(); let mut mark: Vec<u32> = vec![0; 4]; let mut round = 0;
    while let Some(f) = todo.pop() {
        if !fs[f as usize].live || fs[f as usize].out.is_empty() { continue; } let t = fs[f as usize].v; let n = (q(t[1]) - q(t[0])).cross(q(t[2]) - q(t[0])); let Some(&v) = fs[f as usize].out.iter().max_by(|a, b| n.dot(q(**a) - q(t[0])).total_cmp(&n.dot(q(**b) - q(t[0]))).then(b.cmp(a))) else { continue };
        round += 1; let mut seen = vec![f]; mark[f as usize] = round; let mut rim = vec![]; let mut i = 0;
        while i < seen.len() { let g = seen[i]; i += 1; for e in 0..3 { let h = fs[g as usize].n[e]; if mark[h as usize] == round { continue; } if above(fs[h as usize].v, v) > 0.0 { mark[h as usize] = round; seen.push(h); } } }
        for &g in &seen { for e in 0..3 { let h = fs[g as usize].n[e]; if mark[h as usize] != round { rim.push((fs[g as usize].v[e], fs[g as usize].v[(e + 1) % 3], h)); } } }
        let base = fs.len() as u32; let start: std::collections::HashMap<u32, u32> = rim.iter().enumerate().map(|(i, r)| (r.0, base + i as u32)).collect(); let end: std::collections::HashMap<u32, u32> = rim.iter().enumerate().map(|(i, r)| (r.1, base + i as u32)).collect(); if start.len() != rim.len() { return Err(XenError::invalid("the hull's points are too close together")); }
        for &(a, b, h) in &rim { let me = fs.len() as u32; if let Some(e) = edge(&fs[h as usize].v, b, a) { fs[h as usize].n[e] = me; } fs.push(F { v: [a, b, v], n: [h, start[&b], end[&a]], out: vec![], live: true }); mark.push(0); }
        for &g in &seen { fs[g as usize].live = false; for x in std::mem::take(&mut fs[g as usize].out) { if x == v { continue; } if let Some(k) = (base..fs.len() as u32).find(|&k| above(fs[k as usize].v, x) > 0.0) { fs[k as usize].out.push(x); } } } todo.extend(base..fs.len() as u32);
    }
    Ok(fs.into_iter().filter(|f| f.live).map(|f| f.v).collect())
}
/// The convex hull of points, triangles facing out. Only the hull's own points stay, in their given order.
pub fn hull(points: &[Vec3]) -> Result<Mesh> {
    let t = hull_triangles(points)?; let mut map = vec![NONE; points.len()]; for f in &t { for v in f { map[*v as usize] = 0; } } let mut p = vec![]; for (i, x) in map.iter_mut().enumerate() { if *x == 0 { *x = p.len() as u32; p.push(points[i]); } }
    let mut m = Mesh { name: "Hull".into(), positions: p, face_offsets: (0..=t.len() as u32).map(|i| i * 3).collect(), corner_vert: t.into_iter().flatten().map(|v| map[v as usize]).collect(), ..Default::default() }; rebuild_edges(&mut m); Ok(m)
}
/// Adds the hull of the chosen vertices as triangles joined to them, except where the mesh already has that face. `hull` makes a mesh of its own.
pub fn convex_hull(m: &mut Mesh, verts: Option<&[u32]>) -> Result<Geom> {
    let ids: Vec<u32> = match verts { Some(v) => { flags(m.verts_len(), v, "vertex")?; let mut v = v.to_vec(); v.sort_unstable(); v.dedup(); v } None => (0..m.verts_len() as u32).collect() }; let p: Vec<Vec3> = ids.iter().map(|&v| m.positions[v as usize]).collect(); let t = hull_triangles(&p)?;
    let key = |mut f: [u32; 3]| { f.sort_unstable(); f }; let have: std::collections::HashSet<[u32; 3]> = m.iter_faces().filter(|f| f.len() == 3).map(|f| key([f[0], f[1], f[2]])).collect();
    let src = std::mem::take(m); let mut b = Builder::with_edges(&src); for f in 0..src.faces_len() { b.keep_face(f); } let ne = src.edges_len() as u32; let mut out = Geom::default(); for f in t { let f = f.map(|v| ids[v as usize]); out.verts.extend(f); if !have.contains(&key(f)) { out.faces.push(b.face(NONE, f.map(|v| (v, NONE)))); } } out.verts.sort_unstable(); out.verts.dedup(); *m = b.finish(); out.edges = (ne..m.edges_len() as u32).collect(); Ok(out)
}
