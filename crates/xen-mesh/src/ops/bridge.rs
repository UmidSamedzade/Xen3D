//! Faces between and across edge loops.
use super::*;
use crate::edit::*;

struct Loop { v: Vec<u32>, closed: bool }
/// Chains of the chosen edges; branching vertices are refused.
fn loops(m: &Mesh, on: &[bool]) -> Result<Vec<Loop>> {
    let ve = Csr::new(m.verts_len(), || m.edges.iter().enumerate().filter(|(i, _)| on[*i]).flat_map(|(i, e)| [(e[0], i as u32), (e[1], i as u32)])); if let Some(v) = (0..m.verts_len() as u32).find(|&v| ve.row(v).len() > 2) { return Err(XenError::invalid(format!("the chosen edges branch at vertex {v}; choose separate loops"))); }
    let mut seen = vec![false; m.edges_len()]; let mut out = vec![];
    let mut walk = |s: u32, closed: bool| { let mut v = vec![s]; let mut at = s; while let Some(&e) = ve.row(at).iter().find(|&&e| !seen[e as usize]) { seen[e as usize] = true; let [a, b] = m.edges[e as usize]; at = if a == at { b } else { a }; if at == s { break; } v.push(at); } if v.len() > 1 { out.push(Loop { v, closed }); } };
    let mut starts: Vec<u32> = (0..m.verts_len() as u32).filter(|&v| ve.row(v).len() == 1).collect(); let mut done = vec![false; m.verts_len()]; starts.retain(|&s| { if done[s as usize] { return false; } let mut at = s; let mut from = NONE; loop { done[at as usize] = true; let Some(&e) = ve.row(at).iter().find(|&&e| e != from) else { break }; from = e; let [a, b] = m.edges[e as usize]; at = if a == at { b } else { a }; if ve.row(at).len() == 1 { done[at as usize] = true; break; } } true });
    for s in starts { walk(s, false); } for (i, e) in m.edges.iter().enumerate() { if on[i] && !done[e[0] as usize] { let mut at = e[0]; let mut from = NONE; loop { done[at as usize] = true; let Some(&x) = ve.row(at).iter().find(|&&x| x != from) else { break }; from = x; let [a, b] = m.edges[x as usize]; at = if a == at { b } else { a }; if done[at as usize] { break; } } walk(e[0], true); } }
    out.sort_by_key(|l| l.v.iter().min().copied()); Ok(out)
}
fn centre(m: &Mesh, l: &Loop) -> DVec3 { l.v.iter().map(|&v| m.positions[v as usize].as_dvec3()).sum::<DVec3>() / l.v.len() as f64 }
/// Joins edge loops (closed or open) with faces: quads where the counts match, else triangles. Returns the new faces and edges.
pub fn bridge_loops(m: &mut Mesh, edges: &[u32], opt: &BridgeOptions) -> Result<Geom> {
    let on = flags(m.edges_len(), edges, "edge")?; let mut ls = loops(m, &on)?; if ls.len() < 2 { return Err(XenError::invalid(format!("bridging needs at least 2 edge loops, got {}", ls.len()))); }
    if let Some(l) = ls.iter().find(|l| l.closed != ls[0].closed) { return Err(XenError::invalid(format!("loops must be all closed or all open; the one at vertex {} differs", l.v[0]))); }
    if opt.pairs && ls.len() % 2 == 1 { return Err(XenError::invalid("pairs needs an even number of loops")); }
    // Neighbours next to each other: start from the loop farthest out and always take the nearest.
    if ls.len() > 2 { let c: Vec<DVec3> = ls.iter().map(|l| centre(m, l)).collect(); let mid = c.iter().sum::<DVec3>() / c.len() as f64; let mut left: Vec<usize> = (0..ls.len()).collect(); let mut order = vec![]; let far = |a: &usize, b: &usize| c[*a].distance_squared(mid).total_cmp(&c[*b].distance_squared(mid)).then(b.cmp(a));
        let mut at = left.iter().copied().max_by(far).unwrap_or(0); loop { left.retain(|x| *x != at); order.push(at); let Some(&n) = left.iter().min_by(|a, b| c[**a].distance_squared(c[at]).total_cmp(&c[**b].distance_squared(c[at])).then(a.cmp(b))) else { break }; at = n; } let mut o: Vec<Option<Loop>> = ls.into_iter().map(Some).collect(); ls = order.into_iter().filter_map(|i| o[i].take()).collect(); }
    let p = |v: u32| m.positions[v as usize].as_dvec3(); let mut joins: Vec<(usize, usize)> = if opt.pairs { (0..ls.len() / 2).map(|i| (2 * i, 2 * i + 1)).collect() } else { (1..ls.len()).map(|i| (i - 1, i)).collect() }; if opt.cyclic && !opt.pairs && ls.len() > 2 { joins.push((ls.len() - 1, 0)); }
    let map = EdgeMap::new(m); let ec = m.edge_corners(); let face = m.corner_faces();
    // The corner of a face on edge a-b, and that at b, seen from a.
    let beside = |a: u32, b: u32| -> Option<(u32, u32, u32, bool)> { let c = ec[map.get(a, b)? as usize].0[0]; if c == NONE { return None; } let f = face[c as usize]; let n = next_corner(m, f, c); Some(if m.corner_vert[c as usize] == a { (c, n, f, true) } else { (n, c, f, false) }) };
    let mut target: Vec<u32> = (0..m.verts_len() as u32).collect(); let mut place = vec![]; let mut add: Vec<(u32, Vec<(u32, u32)>)> = vec![];
    for (i, j) in joins {
        let a = ls[i].v.clone(); let mut b = ls[j].v.clone(); let closed = ls[i].closed; let (na, nb) = (a.len(), b.len()); let (ca, cb) = (centre(m, &ls[i]), centre(m, &ls[j]));
        if closed {
            let nor = |l: &[u32], c: DVec3| (0..l.len()).map(|i| (p(l[i]) - c).cross(p(l[(i + 1) % l.len()]) - c)).sum::<DVec3>(); let (x, y) = (nor(&a, ca), nor(&b, cb)); let d = x.normalize_or_zero().dot(y.normalize_or_zero()); let along = (cb - ca).normalize_or_zero();
            let turned = if d.abs() > 0.1 { d < 0.0 } else { x.dot(along) * y.dot(along) < 0.0 }; if turned { b.reverse(); }
            // The turn that brings matching points nearest, centres aside.
            let cost = |k: usize, step: usize| (0..na).step_by(step).map(|i| (p(a[i]) - ca).distance_squared(p(b[(i * nb / na + k) % nb]) - cb)).sum::<f64>(); let step = (na / 256).max(1); let best = (0..nb).map(|k| (cost(k, step), k)).fold((f64::INFINITY, 0), |x, y| if y.0 < x.0 * (1.0 - 1e-9) { y } else { x }).1; b.rotate_left(best);
            let t = opt.twist_offset.rem_euclid(nb as i32) as usize; b.rotate_left(t);
        } else { let fwd = p(a[0]).distance_squared(p(b[0])) + p(a[na - 1]).distance_squared(p(b[nb - 1])); let back = p(a[0]).distance_squared(p(b[nb - 1])) + p(a[na - 1]).distance_squared(p(b[0])); if back < fwd { b.reverse(); } }
        if opt.merge { if na != nb { return Err(XenError::invalid(format!("merging loops needs equal counts, got {na} and {nb}"))); } for (&x, &y) in a.iter().zip(&b) { target[y.max(x) as usize] = x.min(y); place.push((x.min(y), p(x).lerp(p(y), opt.merge_factor as f64).as_vec3())); } continue; }
        // Winding: against the neighbours on either loop; with none, outward.
        let (ea, eb) = (if closed { na } else { na - 1 }, if closed { nb } else { nb - 1 }); let vote: i32 = (0..ea).filter_map(|i| beside(a[i], a[(i + 1) % na])).map(|x| if x.3 { -1 } else { 1 }).sum::<i32>() + (0..eb).filter_map(|i| beside(b[i], b[(i + 1) % nb])).map(|x| if x.3 { 1 } else { -1 }).sum::<i32>();
        let ahead = if vote != 0 { vote > 0 } else if closed { let x: DVec3 = (0..na).map(|i| (p(a[(i + 1) % na]) - p(a[i])).cross(cb - ca).normalize_or_zero().dot((p(a[i]) - ca).normalize_or_zero()) * DVec3::X).sum(); x.x >= 0.0 } else { true };
        type Side = (Option<(u32, u32, u32, bool)>, u32, u32); let ca_ = |i: usize| -> Side { let (x, y) = (a[i % na], a[(i + 1) % na]); (beside(x, y), x, y) }; let cb_ = |i: usize| { let (x, y) = (b[i % nb], b[(i + 1) % nb]); (beside(x, y), x, y) };
        let code = |c: Option<u32>| c.map(copy).unwrap_or(NONE); let mut put = |mut f: Vec<(u32, u32)>, from: Option<u32>| { if !ahead { f.reverse(); } add.push((code(from), f)); };
        if na == nb { for i in 0..ea { let ((fa, x, y), (fb, u, v)) = (ca_(i), cb_(i)); put(vec![(x, code(fa.map(|q| q.0))), (y, code(fa.map(|q| q.1))), (v, code(fb.map(|q| q.1))), (u, code(fb.map(|q| q.0)))], fa.or(fb).map(|q| q.2)); } }
        else { let (mut i, mut k) = (0, 0); while i < ea || k < eb {
            let (ta, tb) = ((i + 1) as f64 / ea as f64, (k + 1) as f64 / eb as f64); let go_a = if i == ea { false } else if k == eb { true } else { let (d1, d2) = ((p(a[(i + 1) % na]) - ca).distance_squared(p(b[k % nb]) - cb), (p(a[i % na]) - ca).distance_squared(p(b[(k + 1) % nb]) - cb)); if (d1 - d2).abs() < 1e-9 * (d1 + d2) { ta <= tb } else { d1 < d2 } };
            if go_a { let (fa, x, y) = ca_(i); put(vec![(x, code(fa.map(|q| q.0))), (y, code(fa.map(|q| q.1))), (b[k % nb], code(cb_(if k == eb { k - 1 } else { k }).0.map(|q| if k == eb && !closed { q.1 } else { q.0 })))], fa.map(|q| q.2)); i += 1; }
            else { let (fb, u, v) = cb_(k); put(vec![(a[i % na], code(ca_(if i == ea { i - 1 } else { i }).0.map(|q| if i == ea && !closed { q.1 } else { q.0 }))), (v, code(fb.map(|q| q.1))), (u, code(fb.map(|q| q.0)))], fb.map(|q| q.2)); k += 1; }
        } }
    }
    if opt.merge { for (v, q) in place { m.positions[v as usize] = q; } weld(m, &target)?; return Ok(Geom::default()); }
    Ok(add_faces(m, add))
}
/// Appends faces; returns them and the edges they brought.
fn add_faces(m: &mut Mesh, add: Vec<(u32, Vec<(u32, u32)>)>) -> Geom {
    let src = std::mem::take(m); let mut b = Builder::with_edges(&src); for f in 0..src.faces_len() { b.keep_face(f); } let ne = src.edges_len() as u32; let faces = add.into_iter().map(|(from, f)| b.face(from, f)).collect(); *m = b.finish(); Geom { verts: vec![], edges: (ne..m.edges_len() as u32).collect(), faces }
}
/// Closes open border loops of up to `sides` edges (0: any). Returns the new faces.
pub fn fill_holes(m: &mut Mesh, sides: u32) -> Result<Vec<u32>> { let all: Vec<u32> = (0..m.edges_len() as u32).collect(); fill_holes_edges(m, &all, sides) }
pub fn fill_holes_edges(m: &mut Mesh, edges: &[u32], sides: u32) -> Result<Vec<u32>> {
    let on = flags(m.edges_len(), edges, "edge")?; let ec = m.edge_corners(); let face = m.corner_faces(); let open = |c: u32| ec[m.corner_edge[c as usize] as usize].1 == 1; let mut seen = vec![false; m.corners_len()]; let mut add = vec![];
    for s in 0..m.corners_len() as u32 {
        if seen[s as usize] || !open(s) { continue; }
        // Round the border against the faces: from corner c (a to b), turn at a through the faces to the open edge that arrives there.
        let mut l = vec![]; let mut c = s; let mut ok = true;
        loop {
            if std::mem::replace(&mut seen[c as usize], true) { ok = false; break; } l.push(c); let mut steps = 0; let mut x = prev_corner(m, face[c as usize], c);
            while !open(x) { let (q, n) = ec[m.corner_edge[x as usize] as usize]; let o = if q[0] == x { q[1] } else { q[0] }; steps += 1; if n != 2 || m.corner_vert[o as usize] == m.corner_vert[x as usize] || steps > m.corners_len() { ok = false; break; } x = prev_corner(m, face[o as usize], o); }
            if !ok || x == s { break; } c = x;
        }
        let mut v: Vec<u32> = l.iter().map(|&c| m.corner_vert[c as usize]).collect(); let n = v.len(); v.sort_unstable(); v.dedup();
        if !ok || n < 3 || v.len() != n || (sides > 0 && n > sides as usize) || l.iter().any(|&c| !on[m.corner_edge[c as usize] as usize]) { continue; }
        // Material and corner data come from the neighbours as in Blender: the face from the one on the lowest edge, each corner from the face it closes against.
        let k = (0..n).min_by_key(|&i| m.corner_edge[l[i] as usize]).unwrap_or(0); l.rotate_left(k);
        add.push((copy(face[l[0] as usize]), l.iter().enumerate().map(|(i, &c)| (m.corner_vert[c as usize], copy(if i == 0 { next_corner(m, face[l[1] as usize], l[1]) } else { c }))).collect()));
    }
    if add.is_empty() { return Ok(vec![]); } Ok(add_faces(m, add).faces)
}
/// One face for each closed loop among the edges.
pub fn edge_loop_fill(m: &mut Mesh, edges: &[u32]) -> Result<Vec<u32>> {
    let on = flags(m.edges_len(), edges, "edge")?; let ls = loops(m, &on)?; let map = EdgeMap::new(m); let ec = m.edge_corners(); let mut add = vec![];
    for mut l in ls.into_iter().filter(|l| l.closed && l.v.len() > 2) {
        let n = l.v.len(); let vote: i32 = (0..n).filter_map(|i| { let c = ec[map.get(l.v[i], l.v[(i + 1) % n])? as usize].0[0]; if c == NONE { None } else { Some(if m.corner_vert[c as usize] == l.v[i] { 1 } else { -1 }) } }).sum(); if vote > 0 { l.v.reverse(); }
        add.push((NONE, l.v.iter().map(|&v| (v, NONE)).collect()));
    }
    if add.is_empty() { return Ok(vec![]); } Ok(add_faces(m, add).faces)
}
