//! Tools that change how elements are joined: turning and connecting edges, taking elements out, undoing a subdivision.
use crate::live::*;
use xen_core::*;
use xen_mesh::ops::Geom;

fn unit(v: DVec3) -> DVec3 { v.normalize_or_zero() }
fn angle(a: DVec3, b: DVec3) -> f64 { 2.0 * (a - b).length().atan2((a + b).length()) }
/// Runs a tool on a mesh in place; what it returns is renumbered.
pub fn run(m: &mut Mesh, f: impl FnOnce(&mut Live) -> Result<Geom>) -> Result<Geom> { let src = std::mem::take(m); let mut l = Live::new(&src); match f(&mut l) { Ok(g) => { let (n, t) = l.finish(); *m = n; Ok(t.geom(&g)) } Err(e) => { *m = src; Err(e) } } }

/// Turns each edge inside the outline of its two faces by one corner. Edges that share a face are left out after the first.
pub fn rotate_edges(l: &mut Live, edges: &[u32], ccw: bool) -> Result<Geom> {
    let mut out = Geom::default(); let mut used = vec![false; l.faces.len()];
    for &e in edges {
        let &[f, g] = &l.ef[e as usize][..] else { continue }; if used[f as usize] || used[g as usize] { continue; }
        let (i, j) = (l.side(f, e), l.side(g, e)); let (n, k) = (l.faces[f as usize].len(), l.faces[g as usize].len()); let (rf, rg) = (l.faces[f as usize].clone(), l.faces[g as usize].clone()); if rf[i].v == rg[j].v { continue; }
        // f runs a -> b over the edge, g runs b -> a.
        let (x, y) = if ccw { (rf[(i + 2) % n].v, rg[(j + 2) % k].v) } else { (rf[(i + n - 1) % n].v, rg[(j + k - 1) % k].v) }; if x == y || l.find(x, y).is_some() { continue; } let like = l.edge_like(e);
        let Some(h) = l.join(e) else { continue }; let (Some(p), Some(q)) = (l.at(h, x), l.at(h, y)) else { continue }; let (new, d) = l.split_face(h, p, q); l.set_edge_from(d, like); for f in [h, new] { if let Some(u) = used.get_mut(f as usize) { *u = true; } } out.edges.push(d);
    }
    Ok(out)
}
/// The corners of a face laid flat.
fn flat(l: &Live, f: u32) -> Vec<DVec2> { let n = l.normal(f); let x = unit(if n.x.abs() < 0.6 { n.cross(DVec3::X) } else { n.cross(DVec3::Y) }); let y = n.cross(x); l.faces[f as usize].iter().map(|c| { let p = l.p(c.v); DVec2::new(p.dot(x), p.dot(y)) }).collect() }
fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 { (b - a).perp_dot(c - b) }
/// Cuts faces into convex pieces: a triangulation whose cuts are taken back, longest first, where both corners stay convex.
pub fn connect_concave(l: &mut Live, faces: &[u32]) -> Result<Geom> {
    let mut out = Geom::default();
    for &f in faces {
        let n = l.faces[f as usize].len(); if n < 4 { continue; } let p = flat(l, f); if (0..n).all(|i| turn(p[i], p[(i + 1) % n], p[(i + 2) % n]) >= -1e-12) { continue; }
        let pts: Vec<Vec3> = l.faces[f as usize].iter().map(|c| l.co[c.v as usize]).collect(); let verts: Vec<u32> = l.faces[f as usize].iter().map(|c| c.v).collect(); let mut cuts = vec![];
        for t in ear_clip(&pts) { for i in 0..3 { let (a, b) = (t[i] as usize, t[(i + 1) % 3] as usize); if a < b && b - a > 1 && !(a == 0 && b == n - 1) { cuts.push((a, b)); } } }
        let mut made = vec![]; let mut pieces = vec![f]; for (a, b) in cuts { let (a, b) = (verts[a], verts[b]); if l.find(a, b).is_some() { continue; } for k in 0..pieces.len() { let g = pieces[k]; if let (Some(i), Some(j)) = (l.at(g, a), l.at(g, b)) { let m = l.faces[g as usize].len(); if (i + 1) % m == j || (j + 1) % m == i { continue; } let (h, e) = l.split_face(g, i, j); pieces.push(h); made.push(e); break; } } }
        made.sort_by(|a, b| l.len(*b).total_cmp(&l.len(*a)));
        for e in made { let &[f, g] = &l.ef[e as usize][..] else { continue }; let ends = l.ends[e as usize]; let nor = l.normal(f) + l.normal(g);
            let convex = ends.iter().all(|&v| { let (a, b) = (l.at(f, v), l.at(g, v)); let (Some(a), Some(b)) = (a, b) else { return false }; let (rf, rg) = (&l.faces[f as usize], &l.faces[g as usize]); let (nf, ng) = (rf.len(), rg.len()); let o: SmallVec<[u32; 4]> = [rf[(a + nf - 1) % nf].v, rf[(a + 1) % nf].v, rg[(b + ng - 1) % ng].v, rg[(b + 1) % ng].v].into_iter().filter(|x| !ends.contains(x)).collect(); if o.len() != 2 { return false; } let (prev, next) = if rf[(a + nf - 1) % nf].v == o[0] { (o[0], o[1]) } else { (o[1], o[0]) }; (l.p(v) - l.p(prev)).cross(l.p(next) - l.p(v)).dot(nor) >= 0.0 });
            if convex { if l.join(e).is_none() { out.edges.push(e); } } else { out.edges.push(e); } }
        out.faces.extend(pieces.into_iter().filter(|&f| l.f_on[f as usize]));
    }
    Ok(out)
}
/// How far a run of a face's vertices goes up and down along its own normal, and that normal. Single precision with these steps on purpose: both
/// cuts of a quad leave triangles, where this is zero but for rounding, and the rounding picks the same one as Blender does.
fn waver(p: &[Vec3], run: impl Iterator<Item = usize> + Clone) -> (f32, DVec3) {
    let r: SmallVec<[Vec3; 8]> = run.map(|i| p[i]).collect(); let Some(&last) = r.last() else { return (0.0, DVec3::ZERO) }; let (mut n, mut a) = (Vec3::ZERO, last); for &b in &r { n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)); a = b; }
    let dot = |a: Vec3, b: Vec3| a.x * b.x + a.y * b.y + a.z * b.z; let l = dot(n, n); let u = if l > 0.0 { n * (1.0 / l.sqrt()) } else { Vec3::ZERO }; let mut prev = dot(last, u); let mut s = 0.0; for &b in &r { let q = dot(b, u); s += (q - prev).abs(); prev = q; } (s, n.as_dvec3())
}
/// Cuts faces along the corner pair that leaves the flattest halves, where these meet at more than the angle; halves are looked at again.
pub fn connect_nonplanar(l: &mut Live, faces: &[u32], limit: f64) -> Result<Geom> {
    let mut out = Geom::default(); let mut todo = faces.to_vec();
    while let Some(f) = todo.pop() {
        let p: Vec<Vec3> = l.faces[f as usize].iter().map(|c| l.co[c.v as usize]).collect(); let n = p.len(); if n < 4 { continue; } let mut best: Option<(f32, usize, usize, f64)> = None;
        for i in 0..n { for j in i + 2..n { if i == 0 && j == n - 1 { continue; } let (x, a) = waver(&p, i..=j); let (y, b) = waver(&p, (j..n).chain(0..=i)); let d = x + y; if best.is_none_or(|b| d < b.0) { best = Some((d, i, j, angle(unit(a), unit(b)))); } } }
        if let Some((_, i, j, turn)) = best && turn > limit && l.find(l.faces[f as usize][i].v, l.faces[f as usize][j].v).is_none() { let (g, e) = l.split_face(f, i, j); out.edges.push(e); out.faces.extend([f, g]); todo.extend([f, g]); }
    }
    out.faces.sort_unstable(); out.faces.dedup(); Ok(out)
}
/// Takes out every other vertex where that leaves quads: steps of a subdivision undone. The first vertex that could go stays.
pub fn unsubdivide(l: &mut Live, verts: &[u32], iterations: u32) -> Result<()> {
    let mut on = vec![false; l.co.len()]; for &v in verts { on[v as usize] = true; }
    let fits = |l: &Live, v: u32| { let e = &l.ve[v as usize]; let (mut b, mut n) = (0, 0); for &x in e { match l.ef[x as usize].len() { 1 => b += 1, 2 => n += 1, _ => return false } } matches!((b, n), (0, 4) | (0, 3) | (2, 1)) };
    for _ in 0..iterations {
        let mut depth = vec![0u8; on.len()]; let mut gone = vec![]; let mut queue = std::collections::VecDeque::new();
        for s in 0..on.len() as u32 { if !on[s as usize] || !l.v_on[s as usize] || depth[s as usize] != 0 || !fits(l, s) { continue; } depth[s as usize] = 1; queue.push_back(s); while let Some(v) = queue.pop_front() { for &e in &l.ve[v as usize] { let u = l.other(e, v); if on[u as usize] && depth[u as usize] == 0 { depth[u as usize] = 3 - depth[v as usize]; queue.push_back(u); } } } }
        for v in 0..on.len() as u32 { if depth[v as usize] == 2 && fits(l, v) { gone.push(v); } } if gone.is_empty() { break; }
        for v in gone { if !fits(l, v) { continue; } for f in l.vf(v) { let n = l.faces[f as usize].len(); if n < 4 { continue; } if let Some(i) = l.at(f, v) { let (a, b) = ((i + n - 1) % n, (i + 1) % n); let (x, y) = (l.faces[f as usize][a].v, l.faces[f as usize][b].v); if l.find(x, y).is_none() { l.split_face(f, a, b); } } } take_out(l, v); }
    }
    Ok(())
}
/// Removes a vertex and joins the faces round it into one. An open rim is closed by a straight edge.
pub fn take_out(l: &mut Live, v: u32) -> bool {
    if l.ve[v as usize].len() == 2 { return l.melt(v); } let mut again = true;
    while again && l.v_on[v as usize] { again = false; for e in l.ve[v as usize].clone() { if l.e_on[e as usize] && l.ef[e as usize].len() == 2 && l.join(e).is_some() { again = true; if !l.v_on[v as usize] || l.ve[v as usize].len() == 2 && l.ef[l.ve[v as usize][0] as usize].len() < 2 { again = false; break; } } } }
    if !l.v_on[v as usize] { return true; } match l.ve[v as usize].len() { 0 => { l.kill_vert(v); true } 2 => l.melt(v), _ => false }
}
