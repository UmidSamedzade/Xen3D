//! Making faces from vertices and edges, and turning edges of triangles for better shapes.
use crate::{live::*, shape::chains, topo::run};
use std::collections::{BinaryHeap, HashSet};
use xen_core::*;
use xen_mesh::{edit::{flags, NONE}, ops::*};

/// Turns a row so that it runs against the faces already on its edges, or against its first edge without any.
fn oriented(l: &Live, mut row: Vec<u32>) -> Vec<u32> {
    let n = row.len(); let mut vote = 0; for i in 0..n { let (a, b) = (row[i], row[(i + 1) % n]); if let Some(e) = l.find(a, b) && let [f] = l.ef[e as usize][..] { vote += if l.faces[f as usize][l.side(f, e)].v == a { 1 } else { -1 }; } }
    if vote == 0 && let Some((i, e)) = (0..n).filter_map(|i| Some((i, l.find(row[i], row[(i + 1) % n])?))).min_by_key(|x| x.1) && l.ends[e as usize][0] == row[i] { vote = 1; } if vote > 0 { row.reverse(); } row
}
/// Takes material and smoothness from a face beside the row, corners from the ones they meet.
fn close(l: &mut Live, row: Vec<u32>) -> Option<u32> {
    let mut s = row.clone(); s.sort_unstable(); if s.len() < 3 || s.windows(2).any(|w| w[0] == w[1]) || l.find(row[0], row[1]).is_some() && l.find_face(&row).is_some() { return None; } let row = oriented(l, row); let n = row.len();
    let like = (0..n).filter_map(|i| l.find(row[i], row[(i + 1) % n])).filter(|&e| !l.ef[e as usize].is_empty()).min().map_or(NONE, |e| l.face_like(l.ef[e as usize][0]));
    let c: Vec<(u32, u32)> = (0..n).map(|i| { let from = l.find(row[i], row[(i + 1) % n]).and_then(|e| { let &f = l.ef[e as usize].first()?; let k = l.at(f, row[i])?; Some(Live::like(l.faces[f as usize][k].from)) }).unwrap_or(NONE); (row[i], from) }).collect(); Some(l.face(&c, like))
}
/// What F does: joins chosen faces, or makes an edge between two vertices, or closes rows of edges and loose vertices into faces.
pub fn contextual_create(m: &mut Mesh, g: &Geom) -> Result<Geom> {
    let (vf, ef, _) = (flags(m.verts_len(), &g.verts, "vertex")?, flags(m.edges_len(), &g.edges, "edge")?, flags(m.faces_len(), &g.faces, "face")?); if g.faces.len() > 1 { let n = m.faces_len(); let (_, map) = xen_mesh::edit::tracked(m, |m| dissolve_faces(m, &g.faces, false))?; if m.faces_len() == n { return Ok(Geom::default()); } let mut f: Vec<u32> = g.faces.iter().map(|&f| map.faces[f as usize]).filter(|f| *f != NONE).collect(); f.sort_unstable(); f.dedup(); return Ok(Geom::faces(f)); }
    let edges: Vec<u32> = (0..ef.len() as u32).filter(|&e| ef[e as usize]).collect(); let mut in_edge = vec![false; vf.len()]; for &e in &edges { for v in m.edges[e as usize] { in_edge[v as usize] = true; } } let loose: Vec<u32> = (0..vf.len() as u32).filter(|&v| vf[v as usize] && !in_edge[v as usize]).collect(); let rows = chains(m, &edges);
    run(m, |l| {
        let mut out = Geom::default(); let mut open: Vec<Vec<u32>> = vec![]; for (r, closed) in rows { if closed { out.faces.extend(close(l, r)); } else { open.push(r); } }
        if open.is_empty() && loose.len() == 2 { let e = l.edge(loose[0], loose[1], NONE); out.edges.push(e); return Ok(out); }
        if let [a, b] = &open[..] && loose.is_empty() { // two rows: join their ends without crossing
            let (a, mut b) = (a.clone(), b.clone()); let (a0, a1, b0, b1) = (l.p(a[0]), l.p(a[a.len() - 1]), l.p(b[0]), l.p(b[b.len() - 1])); if (a1 - a0).dot(b1 - b0) > 0.0 { b.reverse(); } let mut r = a; r.extend(b); r.dedup(); if r.len() > 2 { out.faces.extend(close(l, r)); } return Ok(out); }
        if open.len() == 1 && loose.is_empty() { let r = open.remove(0); if r.len() > 2 { out.faces.extend(close(l, r)); } return Ok(out); }
        if open.len() + loose.len() > 2 || open.len() == 1 && !loose.is_empty() { // round their middle, in the plane they span
            let mut v: Vec<u32> = open.into_iter().flatten().chain(loose).collect(); v.sort_unstable(); v.dedup(); let c = v.iter().map(|&v| l.p(v)).sum::<DVec3>() / v.len() as f64; let q: Vec<DVec3> = v.iter().map(|&v| l.p(v) - c).collect();
            let far = |f: &dyn Fn(&DVec3) -> f64| q.iter().max_by(|a, b| f(a).total_cmp(&f(b))).copied().unwrap_or(DVec3::X); let x = far(&|p| p.length_squared()); let y = far(&|p| x.cross(*p).length_squared()); let n = x.cross(y).normalize_or_zero(); if n == DVec3::ZERO { return Ok(out); } let x = x.normalize(); let y = n.cross(x);
            let mut o: Vec<(f64, u32)> = v.iter().zip(&q).map(|(&v, p)| (p.dot(y).atan2(p.dot(x)), v)).collect(); o.sort_by(|a, b| a.0.total_cmp(&b.0)); out.faces.extend(close(l, o.into_iter().map(|x| x.1).collect())); }
        Ok(out)
    })
}
/// A face in every closed row; where rows branch, in the smallest loops there.
pub fn edgenet_fill(m: &mut Mesh, edges: &[u32], sides: u32) -> Result<Geom> {
    flags(m.edges_len(), edges, "edge")?; let on: HashSet<u32> = edges.iter().copied().collect();
    run(m, |l| {
        let mut out = Geom::default();
        for &s in edges {
            // The shortest way round from one end of the edge to the other; an edge takes two faces at most.
            for _ in 0..2 { if l.ef[s as usize].len() >= 2 { break; } let [a, b] = l.ends[s as usize]; let mut back = std::collections::HashMap::from([(a, a)]); let mut q = std::collections::VecDeque::from([a]); let mut found = false; let had: Vec<Vec<u32>> = l.ef[s as usize].iter().map(|&f| l.faces[f as usize].iter().map(|c| c.v).collect()).collect();
                'walk: while let Some(v) = q.pop_front() { for &e in &l.ve[v as usize] { if e == s || !on.contains(&e) || l.ef[e as usize].len() >= 2 { continue; } let u = l.other(e, v); if back.contains_key(&u) { continue; } if u != b && had.iter().any(|f| f.contains(&u)) { continue; } back.insert(u, v); if u == b { found = true; break 'walk; } q.push_back(u); } }
                if !found { break; } let mut r = vec![b]; let mut v = b; while v != a { v = back[&v]; r.push(v); } if r.len() < 3 || sides > 0 && r.len() > sides as usize { break; } match close(l, r) { Some(f) => out.faces.push(f), None => break } }
        } Ok(out)
    })
}
/// Edges that close open rows: the ends of one row, or of two rows to each other.
pub fn edgenet_prepare(m: &mut Mesh, edges: &[u32]) -> Result<Geom> {
    flags(m.edges_len(), edges, "edge")?; let open: Vec<Vec<u32>> = chains(m, edges).into_iter().filter(|r| !r.1).map(|r| r.0).collect();
    run(m, |l| { let mut out = Geom::default(); let mut add = |l: &mut Live, a: u32, b: u32| if a != b && l.find(a, b).is_none() { let e = l.edge(a, b, NONE); out.edges.push(e); }; match &open[..] { [r] if r.len() > 2 => add(l, r[0], r[r.len() - 1]), [a, b] => { let (a0, a1, b0, b1) = (a[0], a[a.len() - 1], b[0], b[b.len() - 1]); if (l.p(a1) - l.p(a0)).dot(l.p(b1) - l.p(b0)) > 0.0 { add(l, a0, b0); add(l, a1, b1); } else { add(l, a0, b1); add(l, a1, b0); } } _ => {} } Ok(out) })
}
/// Fills closed rows with triangles, rows inside rows as holes.
pub fn triangle_fill(m: &mut Mesh, edges: &[u32], beauty: bool, normal: Option<Vec3>) -> Result<Geom> {
    flags(m.edges_len(), edges, "edge")?; let rows: Vec<Vec<u32>> = chains(m, edges).into_iter().filter(|r| r.1).map(|r| r.0).collect(); if rows.is_empty() { return Ok(Geom::default()); }
    run(m, |l| {
        let area = |r: &Vec<u32>| (0..r.len()).map(|i| l.p(r[i]).cross(l.p(r[(i + 1) % r.len()]))).sum::<DVec3>(); let n = normal.map(|n| n.as_dvec3()).filter(|n| *n != DVec3::ZERO).unwrap_or_else(|| rows.iter().map(area).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(DVec3::Z)).normalize_or(DVec3::Z); let x = n.any_orthonormal_vector(); let y = n.cross(x);
        // Rows whose outlines overlap in the plane are filled together, others alone.
        let flat: Vec<Vec<DVec2>> = rows.iter().map(|r| r.iter().map(|&v| DVec2::new(l.p(v).dot(x), l.p(v).dot(y))).collect()).collect(); let (pts, tris) = tessellate::fill(&flat, tessellate::FillRule::EvenOdd)?; let ids: Vec<u32> = rows.concat(); let mut at: Vec<u32> = ids.clone();
        for p in &pts[ids.len().min(pts.len())..] { let k = flat.iter().flatten().zip(&ids).min_by(|a, b| a.0.distance_squared(*p).total_cmp(&b.0.distance_squared(*p))).map_or(0.0, |x| l.p(*x.1).dot(n)); at.push(l.vert((x * p.x + y * p.y + n * k).as_vec3(), NONE)); }
        let like = edges.iter().find_map(|&e| l.ef[e as usize].first().copied()).map_or(NONE, |f| l.face_like(f)); let mut vote = 0i32; let on: HashSet<(u32, u32)> = tris.iter().flat_map(|t| [(at[t[0] as usize], at[t[1] as usize]), (at[t[1] as usize], at[t[2] as usize]), (at[t[2] as usize], at[t[0] as usize])]).collect();
        for &e in edges { let [a, b] = l.ends[e as usize]; let (a, b) = match l.ef[e as usize].first() { Some(&f) => { let i = l.side(f, e); if l.faces[f as usize][i].v == a { (a, b) } else { (b, a) } } None => continue }; if on.contains(&(a, b)) { vote += 1; } else if on.contains(&(b, a)) { vote -= 1; } }
        let mut out = Geom::default(); let had = l.ends.len() as u32; for t in tris { let mut t = t.map(|i| (at[i as usize], NONE)); if vote > 0 { t.reverse(); } if t[0].0 != t[1].0 && t[1].0 != t[2].0 && t[2].0 != t[0].0 { out.faces.push(l.face(&t, like)); } }
        out.edges = (had..l.ends.len() as u32).collect(); if beauty { let e = out.edges.clone(); turn_edges(l, &e, std::f64::consts::PI, false); } Ok(out)
    })
}
/// Turns edges between two triangles while that makes them rounder, the most rewarding first. Edges folded beyond `limit` stay.
pub fn turn_edges(l: &mut Live, edges: &[u32], limit: f64, by_angle: bool) -> Vec<u32> {
    #[derive(PartialEq)] struct Gain(f64, u32, u32); impl Eq for Gain {} impl PartialOrd for Gain { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for Gain { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.0.total_cmp(&o.0).then(o.1.cmp(&self.1)) } }
    // The four corners: the edge from 0 to 2.
    let quad = |l: &Live, e: u32| -> Option<[u32; 4]> { let &[f, g] = &l.ef[e as usize][..] else { return None }; let (rf, rg) = (&l.faces[f as usize], &l.faces[g as usize]); if rf.len() != 3 || rg.len() != 3 { return None; } let (i, j) = (l.side(f, e), l.side(g, e)); let q = [rf[i].v, rg[(j + 2) % 3].v, rf[(i + 1) % 3].v, rf[(i + 2) % 3].v]; (rf[i].v != rg[j].v && q[1] != q[3] && l.find(q[1], q[3]).is_none()).then_some(q) };
    let gain = |l: &Live, e: u32| -> Option<f64> {
        let q = quad(l, e)?.map(|v| l.p(v)); let (n1, n2) = ((q[2] - q[0]).cross(q[3] - q[0]), (q[1] - q[0]).cross(q[2] - q[0])); let fold = n1.normalize_or_zero().dot(n2.normalize_or_zero()).clamp(-1.0, 1.0).acos(); if fold > limit { return None; }
        if by_angle { let (a, b) = ((q[1] - q[0]).cross(q[3] - q[0]), (q[2] - q[1]).cross(q[3] - q[1])); let other = a.normalize_or_zero().dot(b.normalize_or_zero()).clamp(-1.0, 1.0).acos(); return Some(fold - other); }
        let n = (n1.normalize_or_zero() + n2.normalize_or_zero()).normalize_or_zero(); if n == DVec3::ZERO { return None; } let x = n.any_orthonormal_vector(); let y = n.cross(x); let q = q.map(|p| DVec2::new(p.dot(x), p.dot(y))); let t = |a: usize, b: usize, c: usize| (q[b] - q[a]).perp_dot(q[c] - q[a]);
        if t(1, 3, 0) * t(1, 2, 3) <= 0.0 && t(0, 2, 3) * t(0, 1, 2) > 0.0 { return None; } let f = |a: usize, b: usize, c: usize| t(a, b, c).abs() / (q[a].distance(q[b]) + q[b].distance(q[c]) + q[c].distance(q[a])).max(1e-300); Some(f(1, 3, 0) + f(1, 2, 3) - f(0, 2, 3) - f(0, 1, 2))
    };
    let on: HashSet<u32> = edges.iter().copied().collect(); let mut stamp = std::collections::HashMap::<u32, u32>::new(); let mut alias = std::collections::HashMap::<u32, u32>::new(); let mut heap: BinaryHeap<Gain> = edges.iter().filter_map(|&e| gain(l, e).filter(|g| *g > 1e-7).map(|g| Gain(g, e, 0))).collect(); let mut out = vec![]; let mut left = edges.len() * 20 + 100;
    while let Some(Gain(_, e, s)) = heap.pop() {
        if stamp.get(&e).copied().unwrap_or(0) != s || !l.e_on[e as usize] || left == 0 { continue; } left -= 1; let Some(q) = quad(l, e) else { continue }; let like = l.edge_like(e); let Some(f) = l.join(e) else { continue }; let (Some(i), Some(j)) = (l.at(f, q[1]), l.at(f, q[3])) else { continue }; let (_, d) = l.split_face(f, i, j); l.set_edge_from(d, like); alias.insert(d, e); out.push(d);
        for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[3]), (q[3], q[0])] { if let Some(x) = l.find(a, b) && (on.contains(&x) || alias.contains_key(&x)) { let s = stamp.entry(x).or_default(); *s += 1; let s = *s; if let Some(g) = gain(l, x).filter(|g| *g > 1e-7) { heap.push(Gain(g, x, s)); } } }
    }
    out.retain(|&e| l.e_on[e as usize]); out
}
/// Turns the edges among the chosen triangles.
pub fn beautify(m: &mut Mesh, faces: &[u32], edges: Option<&[u32]>, limit: f64, by_angle: bool) -> Result<Geom> {
    let on = flags(m.faces_len(), faces, "face")?; let pick = edges.map(|e| flags(m.edges_len(), e, "edge")).transpose()?;
    run(m, |l| { let e: Vec<u32> = (0..l.ends.len() as u32).filter(|&e| pick.as_ref().is_none_or(|p| p[e as usize]) && l.ef[e as usize].len() == 2 && l.ef[e as usize].iter().all(|&f| on[f as usize])).collect(); Ok(Geom { edges: turn_edges(l, &e, limit, by_angle), faces: (0..l.faces.len() as u32).filter(|&f| f as usize >= on.len() || on[f as usize]).filter(|&f| l.f_on[f as usize]).collect(), ..Default::default() }) })
}
