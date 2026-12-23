//! Tools on a chosen region: extruding mixed selections, cutting along planes, tearing corners apart, taking vertices and edges out.
use crate::{live::*, topo::*};
use xen_core::*;
use xen_mesh::{edit::{flags, NONE}, ops::*};

/// Raises faces, edges beside no chosen face and vertices beside no chosen edge, all sharing the vertices they share. Returns the raised part.
pub fn extrude_region(m: &mut Mesh, g: &Geom, opt: &ExtrudeOptions) -> Result<Geom> {
    let (vf, ef, ff) = (flags(m.verts_len(), &g.verts, "vertex")?, flags(m.edges_len(), &g.edges, "edge")?, flags(m.faces_len(), &g.faces, "face")?);
    let (mut vu, mut eu) = (vec![false; vf.len()], vec![false; ef.len()]); for f in 0..ff.len() { if ff[f] { for c in m.face(f) { vu[m.corner_vert[c] as usize] = true; eu[m.corner_edge[c] as usize] = true; } } }
    let top_of: Vec<u32> = (0..vu.len() as u32).filter(|&v| vu[v as usize]).collect(); let edges: Vec<u32> = (0..ef.len() as u32).filter(|&e| ef[e as usize] && !eu[e as usize]).collect(); let mut used = vu; for &e in &edges { for v in m.edges[e as usize] { used[v as usize] = true; } } let verts: Vec<u32> = (0..vf.len() as u32).filter(|&v| vf[v as usize] && !used[v as usize]).collect();
    if edges.is_empty() && verts.is_empty() { return extrude_face_region(m, &g.faces, opt); }
    let (mut out, map) = xen_mesh::edit::tracked(m, |m| extrude_face_region(m, &g.faces, opt))?; let mut top: std::collections::HashMap<u32, u32> = top_of.into_iter().zip(out.verts.iter().copied()).collect();
    let mut l = Live::new(m); let rise: Vec<(u32, [u32; 2])> = edges.iter().map(|&e| map.edges[e as usize]).filter(|&k| k != NONE).map(|k| (k, m.edges[k as usize])).collect();
    let back: std::collections::HashMap<u32, u32> = map.verts.iter().enumerate().filter(|x| *x.1 != NONE).map(|(i, &k)| (k, i as u32)).collect();
    let mut high = |l: &mut Live, k: u32, out: &mut Geom| -> u32 { let old = back.get(&k).copied().unwrap_or(NONE); *top.entry(old).or_insert_with(|| { let from = l.vert_like(k); let v = l.vert(l.co[k as usize], from); out.verts.push(v); v }) };
    for (e, [a, b]) in rise {
        // Against the way of the last face on the edge.
        let last = l.ef[e as usize].iter().copied().max(); let (x, y, cx, cy, ff) = match last { Some(f) => { let i = l.side(f, e); let r = &l.faces[f as usize]; let n = (i + 1) % r.len(); (r[n].v, r[i].v, Live::like(r[n].from), Live::like(r[i].from), l.face_like(f)) } None => (a, b, NONE, NONE, NONE) };
        let (tx, ty) = (high(&mut l, x, &mut out), high(&mut l, y, &mut out)); let like = l.edge_like(e); let (ta, tb) = if x == a { (tx, ty) } else { (ty, tx) }; out.edges.push(l.edge(ta, tb, like)); if opt.flip_normals { l.face(&[(y, cy), (x, cx), (tx, cx), (ty, cy)], ff) } else { l.face(&[(x, cx), (y, cy), (ty, cy), (tx, cx)], ff) };
    }
    for v in verts { let k = map.verts[v as usize]; if k == NONE { continue; } let t = high(&mut l, k, &mut out); l.edge(k, t, NONE); }
    let (n, t) = l.finish(); *m = n; Ok(t.geom(&out))
}

/// Cuts the chosen edges and faces by a plane. Returns what lies on it.
pub fn bisect(m: &mut Mesh, g: &Geom, co: Vec3, no: Vec3, inner: bool, outer: bool, dist: f32) -> Result<Geom> {
    let Some(n) = no.as_dvec3().try_normalize() else { return Err(XenError::invalid("the plane's normal has no length")) }; let (vf, mut ef, ff) = (flags(m.verts_len(), &g.verts, "vertex")?, flags(m.edges_len(), &g.edges, "edge")?, flags(m.faces_len(), &g.faces, "face")?);
    if ff.iter().all(|x| *x) && ef.iter().all(|x| *x) { return bisect_plane(m, co, no, inner, outer, dist); }
    let co = co.as_dvec3(); let ext = m.bounds().map(|(a, b)| a.abs().max(b.abs()).max_element() as f64).unwrap_or(0.0); let eps = (dist as f64).max(ext * 1e-7); for f in 0..ff.len() { if ff[f] { for c in m.face(f) { ef[m.corner_edge[c] as usize] = true; } } }
    run(m, |l| {
        let far = |l: &Live, v: u32| (l.p(v) - co).dot(n); let sign = |x: f64| if x.abs() <= eps { 0i8 } else if x > 0.0 { 1 } else { -1 }; let mut out = Geom::default(); let mut on = std::collections::HashSet::new();
        for e in 0..ef.len() as u32 { if !ef[e as usize] { continue; } let [a, b] = l.ends[e as usize]; let (x, y) = (far(l, a), far(l, b)); if sign(x) * sign(y) < 0 { let (v, _) = l.split_edge(e, a, x / (x - y)); on.insert(v); } else { for (v, d) in [(a, x), (b, y)] { if sign(d) == 0 { on.insert(v); } } if sign(x) == 0 && sign(y) == 0 { out.edges.push(e); } } }
        for f in 0..ff.len() as u32 {
            if !ff[f as usize] { continue; } let dir = n.cross(l.normal(f)); let mut pts: Vec<(f64, u32)> = l.faces[f as usize].iter().filter(|c| on.contains(&c.v)).map(|c| (l.p(c.v).dot(dir), c.v)).collect(); pts.sort_by(|a, b| a.0.total_cmp(&b.0)); let mut parts = vec![f];
            let outline = l.faces[f as usize].clone(); let k = outline.len(); let (mut up, mut down) = (false, false);
            for w in 0..pts.len().saturating_sub(1) {
                let Some(i) = outline.iter().position(|c| c.v == pts[w].1) else { continue }; for j in [(i + 1) % k, (i + k - 1) % k] { let v = outline[j].v; let s = if on.contains(&v) { 0 } else { sign(far(l, v)) }; up ^= s > 0; down ^= s < 0; } if !(up && down) { continue; }
                let (a, b) = (pts[w].1, pts[w + 1].1); for p in 0..parts.len() { if let (Some(i), Some(j)) = (l.at(parts[p], a), l.at(parts[p], b)) { let n = l.faces[parts[p] as usize].len(); if (i + 1) % n == j || (j + 1) % n == i { break; } let (h, e) = l.split_face(parts[p], i, j); parts.push(h); out.edges.push(e); break; } }
            }
        }
        if inner || outer { for v in 0..l.co.len() as u32 { if l.v_on[v as usize] && vf.get(v as usize).copied().unwrap_or(false) { let s = sign(far(l, v)); if s < 0 && inner || s > 0 && outer { l.kill_vert(v); } } } }
        out.verts = on.into_iter().filter(|&v| l.v_on[v as usize]).collect(); out.verts.sort_unstable(); out.edges.retain(|&e| l.e_on[e as usize]); Ok(out)
    })
}
/// Gives every face its own corner at the vertices. Returns the vertices there are then.
pub fn split_verts(l: &mut Live, verts: &[u32]) -> Geom {
    let mut out = Geom::default();
    for &v in verts {
        out.verts.push(v); for f in l.vf(v).into_iter().skip(1) {
            let Some(i) = l.at(f, v) else { continue }; let r = l.faces[f as usize].clone(); let n = r.len(); let from = l.vert_like(v); let w = l.vert(l.co[v as usize], from); out.verts.push(w); for (o, e) in [(r[(i + n - 1) % n].v, r[(i + n - 1) % n].e), (r[(i + 1) % n].v, r[i].e)] { let like = l.edge_like(e); l.edge(o, w, like); }
            let row: Vec<(u32, u32)> = r.iter().enumerate().map(|(k, c)| (if k == i { w } else { c.v }, c.from)).collect(); let old = [r[i].e, r[(i + n - 1) % n].e]; l.reface(f, &row); for e in old { if l.ef[e as usize].is_empty() { l.kill_edge(e); } }
        }
    }
    out
}
/// Takes vertices out. `face_split` keeps each face's far part by cutting off the corner first; `tear` removes the faces at open rims.
pub fn dissolve_verts(m: &mut Mesh, verts: &[u32], face_split: bool, tear: bool) -> Result<()> {
    if !face_split && !tear { return xen_mesh::ops::dissolve_verts(m, verts); } flags(m.verts_len(), verts, "vertex")?; let verts = verts.to_vec();
    let kept = run(m, |l| {
        let open: Vec<bool> = verts.iter().map(|&v| l.ve[v as usize].iter().any(|&e| l.ef[e as usize].len() == 1)).collect();
        if face_split { for &v in &verts { for f in l.vf(v) { let n = l.faces[f as usize].len(); if n < 4 { continue; } if let Some(i) = l.at(f, v) { let (a, b) = ((i + n - 1) % n, (i + 1) % n); if l.find(l.faces[f as usize][a].v, l.faces[f as usize][b].v).is_none() { l.split_face(f, a, b); } } } } }
        let mut rest = vec![]; for (&v, o) in verts.iter().zip(open) { if o && tear { l.kill_vert(v); } else { rest.push(v); } } Ok(Geom::verts(rest))
    })?;
    xen_mesh::ops::dissolve_verts(m, &kept.verts)
}
/// Takes edges out, then vertices left between two edges where the line turns by less than `angle`. Returns the joined faces.
pub fn dissolve_edges(m: &mut Mesh, edges: &[u32], use_verts: bool, face_split: bool, angle: f32, quads: bool) -> Result<Geom> {
    flags(m.edges_len(), edges, "edge")?; if !use_verts { return xen_mesh::ops::dissolve_edges(m, edges, false).map(|_| Geom::default()); }
    run(m, |l| {
        let mut ends: Vec<u32> = edges.iter().flat_map(|&e| l.ends[e as usize]).collect(); ends.sort_unstable(); ends.dedup(); let mut on = vec![false; l.ends.len()]; for &e in edges { on[e as usize] = true; }
        let left = |l: &Live, v: u32| l.ve[v as usize].iter().filter(|&&e| on.get(e as usize) != Some(&true)).count();
        // Which vertices may go, and the pairs of edges that must not remain: with two edges or more taken out, a corner of a face stays.
        struct End { may: bool, corners: SmallVec<[(u32, u32); 4]> }
        let plan: Vec<End> = ends.iter().map(|&v| {
            let all = &l.ve[v as usize]; let mine: SmallVec<[u32; 4]> = all.iter().copied().filter(|&e| on[e as usize]).collect(); let lone = |e: u32| quads && l.ef[e as usize].iter().all(|&f| l.faces[f as usize].len() == 3);
            let corners = if mine.len() > 1 && all.iter().all(|&e| l.ef[e as usize].len() == 2) { l.vf(v).iter().filter_map(|&f| { let i = l.at(f, v)?; let r = &l.faces[f as usize]; Some((r[i].e, r[(i + r.len() - 1) % r.len()].e)) }).collect() } else { SmallVec::new() };
            End { may: all.len() != 2 && mine.iter().any(|&e| l.ef[e as usize].len() == 2) && !(mine.len() == 1 && lone(mine[0])), corners }
        }).collect();
        if face_split { // cut off the corners of the faces round a vertex that will go, unless the one beside it goes as well
            let few: Vec<bool> = (0..l.ve.len() as u32).map(|v| left(l, v) < 3).collect();
            for &v in ends.iter().filter(|&&v| few[v as usize]) { for f in l.vf(v) { let r = &l.faces[f as usize]; let n = r.len(); if n < 4 { continue; } let Some(i) = l.at(f, v) else { continue }; let (a, b) = ((i + n - 1) % n, (i + 1) % n); let (x, y) = (r[a].v, r[b].v); if !few[x as usize] && !few[y as usize] && l.find(x, y).is_none() { l.split_face(f, a, b); } } }
        }
        let mut whole = vec![]; for &e in edges { if l.e_on[e as usize] && l.ef[e as usize].len() == 2 { whole.extend(l.join(e)); } }
        let turn = |l: &Live, v: u32| { let [a, b] = [l.ve[v as usize][0], l.ve[v as usize][1]].map(|e| l.other(e, v)); (l.p(v) - l.p(a)).normalize_or_zero().dot((l.p(b) - l.p(v)).normalize_or_zero()).clamp(-1.0, 1.0).acos() };
        for (&v, p) in ends.iter().zip(&plan) { let two = |l: &Live| l.v_on[v as usize] && l.ve[v as usize].len() == 2; if !p.may || !two(l) { continue; } let (a, b) = (l.ve[v as usize][0], l.ve[v as usize][1]); if !p.corners.iter().any(|&c| c == (a, b) || c == (b, a)) && turn(l, v) <= angle as f64 + 1e-6 { if on.get(b as usize) == Some(&true) && on.get(a as usize) != Some(&true) { l.edge_after(a, b); } l.melt(v); } } // chosen if either half was
        whole.sort_unstable(); whole.dedup(); whole.retain(|&f| l.f_on[f as usize]); Ok(Geom::faces(whole))
    })
}
/// Cuts a straight way over the surface between two vertices, in the plane through them along their normals. Returns the edges of the way.
pub fn connect_path(l: &mut Live, a: u32, b: u32) -> Option<Vec<u32>> {
    let nor = Live::vert_normal; let way = l.p(b) - l.p(a); if way == DVec3::ZERO { return None; } if let Some(e) = l.find(a, b) { return Some(vec![e]); }
    let mut n = way.cross(nor(l, a) + nor(l, b)); if n.length() < 1e-9 * way.length() { n = way.any_orthonormal_vector(); } let n = n.normalize(); let o = l.p(a); let eps = way.length() * 1e-6; let far = |l: &Live, v: u32| { let d = (l.p(v) - o).dot(n); if d.abs() < eps { 0.0 } else { d } };
    #[derive(Clone, Copy, PartialEq)] enum At { V(u32), E(u32, f64) } // a stop: a vertex, or a place on an edge measured from its first end
    let place = |l: &Live, s: At| match s { At::V(v) => l.p(v), At::E(e, t) => { let [a, b] = l.ends[e as usize]; l.p(a).lerp(l.p(b), t) } };
    // Where the plane leaves a face that it entered at a stop.
    let exits = |l: &Live, f: u32, from: At| -> SmallVec<[At; 4]> { let r = &l.faces[f as usize]; let k = r.len(); let mut out = SmallVec::new(); for i in 0..k { let (x, y) = (r[i].v, r[(i + 1) % k].v); let (dx, dy) = (far(l, x), far(l, y)); if dx == 0.0 && from != At::V(x) && !matches!(from, At::V(v) if v == r[(i + k - 1) % k].v || v == y) { out.push(At::V(x)); } if dx * dy < 0.0 && !matches!(from, At::E(e, _) if e == r[i].e) { let t = dx / (dx - dy); out.push(At::E(r[i].e, if l.ends[r[i].e as usize][0] == x { t } else { 1.0 - t })); } } out };
    let faces = |l: &Live, s: At| match s { At::V(v) => l.vf(v), At::E(e, _) => l.ef[e as usize].iter().copied().collect() };
    let mut best: Option<(f64, Vec<(u32, At)>)> = None; let mut starts: Vec<(u32, At)> = vec![]; for f in l.vf(a) { for x in exits(l, f, At::V(a)) { starts.push((f, x)); } } for &e in &l.ve[a as usize] { let v = l.other(e, a); if far(l, v) == 0.0 { starts.push((u32::MAX, At::V(v))); } }
    for s in starts {
        let mut path = vec![s]; let mut len = place(l, s.1).distance(o); let mut seen = std::collections::HashSet::from([s.0]);
        while path.last().is_some_and(|x| x.1 != At::V(b)) { if best.as_ref().is_some_and(|x| len >= x.0) || path.len() > l.faces.len() { break; } let at = path[path.len() - 1]; let mut next = None;
            if let At::V(v) = at.1 { for &e in &l.ve[v as usize] { let u = l.other(e, v); if far(l, u) == 0.0 && u != a && !path.iter().any(|p| p.1 == At::V(u)) { next = Some((u32::MAX, At::V(u))); break; } } }
            if next.is_none() { for f in faces(l, at.1) { if !seen.contains(&f) && let Some(&x) = exits(l, f, at.1).first() { seen.insert(f); next = Some((f, x)); break; } } } let Some(x) = next else { break }; len += place(l, at.1).distance(place(l, x.1)); path.push(x); }
        if path.last().is_some_and(|x| x.1 == At::V(b)) && best.as_ref().is_none_or(|x| len < x.0) { best = Some((len, path)); }
    }
    let (_, path) = best?; let stops: Vec<u32> = path.iter().map(|x| match x.1 { At::V(v) => v, At::E(e, t) => { let first = l.ends[e as usize][0]; l.split_edge(e, first, t).0 } }).collect(); let mut out = vec![]; let mut from = a;
    for v in stops { if let Some(e) = l.find(from, v) { out.push(e); } else if let Some(&f) = l.vf(from).iter().find(|&&f| l.at(f, v).is_some()) && let (Some(i), Some(j)) = (l.at(f, from), l.at(f, v)) { out.push(l.split_face(f, i, j).1); } from = v; }
    Some(out)
}
