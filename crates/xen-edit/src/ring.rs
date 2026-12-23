//! Tools along edge loops and rings: rings cut across, loops doubled and slid, grids filled in.
use crate::{live::*, shape::chains};
use std::collections::{HashMap, HashSet};
use xen_core::*;
use xen_mesh::{edit::NONE, ops::Geom};
/// A face, its corners with what they become, and its number.
type Turn = (u32, Vec<(u32, u32)>, u32);

/// Cuts every edge `cuts` times and joins the cuts across faces with two of the edges. `place(edge, first end, last end, i, cuts)`: the i-th new
/// vertex counted from the first end; none: evenly on the edge. Returns the pieces of the edges, the faces and the new vertices.
pub fn cut_ring(l: &mut Live, edges: &[u32], cuts: u32, place: impl Fn(&Live, u32, u32) -> Option<Vec<DVec3>>) -> Geom {
    let mut out = Geom::default(); if cuts == 0 { return out; } let mut rows: HashMap<u32, (u32, Vec<u32>)> = HashMap::new(); let mut faces: Vec<u32> = edges.iter().flat_map(|&e| l.ef[e as usize].iter().copied()).collect(); faces.sort_unstable(); faces.dedup(); let on: HashSet<u32> = edges.iter().copied().collect();
    let plan: Vec<(u32, SmallVec<[usize; 4]>)> = faces.iter().map(|&f| (f, l.faces[f as usize].iter().enumerate().filter(|(_, c)| on.contains(&c.e)).map(|x| x.0).collect())).collect(); let kept: Vec<Vec<Cor>> = plan.iter().map(|(f, _)| l.faces[*f as usize].to_vec()).collect();
    let spots: Vec<Option<Vec<DVec3>>> = edges.iter().map(|&e| { let [a, b] = l.ends[e as usize]; place(l, a, b) }).collect();
    for (&e, spot) in edges.iter().zip(spots) { let [a, _] = l.ends[e as usize]; let mut row = vec![]; let (mut cur, mut from) = (e, a); out.edges.push(e); for i in 0..cuts { let (v, g) = l.split_edge(cur, from, 1.0 / (cuts + 1 - i) as f64); row.push(v); out.edges.push(g); cur = g; from = v; } out.verts.extend(&row); if let Some(s) = spot { for (v, p) in row.iter().zip(s) { l.co[*v as usize] = p.as_vec3(); } } rows.insert(e, (a, row)); }
    for ((f, at), old) in plan.into_iter().zip(kept) {
        let &[i, j] = &at[..] else { out.faces.push(f); continue }; let side = |i: usize| { let (a, r) = &rows[&old[i].e]; let mut r = r.clone(); if *a != old[i].v { r.reverse(); } r }; let (p, mut q) = (side(i), side(j)); q.reverse(); let mut rest = f; out.faces.push(f);
        for (a, b) in p.into_iter().zip(q) { let (Some(x), Some(y)) = (l.at(rest, a), l.at(rest, b)) else { break }; let (g, _) = l.split_face(rest, y, x); /* the kept side runs on to what is still whole */ if l.faces[g as usize].iter().any(|c| c.v == old[(i + 1) % old.len()].v) { rest = g; } out.faces.push(g); }
    }
    out
}
/// Doubles edge loops on both sides, in the same place. Loops that end inside the surface end in a point, or with `cap` in a fan of triangles.
/// Returns the new loops.
pub fn offset_loops(l: &mut Live, edges: &[u32], cap: bool) -> Vec<u32> {
    let on: HashSet<u32> = edges.iter().copied().collect(); let mut verts: Vec<u32> = edges.iter().flat_map(|&e| l.ends[e as usize]).collect(); verts.sort_unstable(); verts.dedup(); let mut copy_at: HashMap<(u32, u32), u32> = HashMap::new(); // (vertex, face) at a middle, (vertex, edge | TOP) at an end
    const TOP: u32 = 1 << 31; let mut ends = HashSet::new();
    for &v in &verts {
        let far: Vec<u32> = l.ve[v as usize].iter().copied().filter(|e| !on.contains(e)).collect(); let k = l.ve[v as usize].len() - far.len(); let fresh = |l: &mut Live| { let from = l.vert_like(v); l.vert(l.co[v as usize], from) };
        if k == 1 && far.iter().any(|&e| l.ef[e as usize].len() > 1) { ends.insert(v); for e in far { if cap || l.ef[e as usize].iter().any(|&f| l.faces[f as usize].iter().any(|c| on.contains(&c.e) && l.ends[c.e as usize].contains(&v))) { let c = fresh(l); copy_at.insert((v, e | TOP), c); } } continue; }
        let faces = l.vf(v); let mut seen = HashSet::new(); for &f in &faces { if !seen.insert(f) { continue; } let c = fresh(l); let mut q = vec![f]; while let Some(f) = q.pop() { copy_at.insert((v, f), c); let Some(i) = l.at(f, v) else { continue }; let r = &l.faces[f as usize]; for e in [r[i].e, r[(i + r.len() - 1) % r.len()].e] { if !on.contains(&e) { for &g in &l.ef[e as usize] { if seen.insert(g) { q.push(g); } } } } } }
    }
    let mut faces: Vec<u32> = verts.iter().flat_map(|&v| l.vf(v)).collect(); faces.sort_unstable(); faces.dedup(); let mut out = vec![]; let mut todo: Vec<Turn> = vec![]; let mut loose: Vec<(u32, u32, u32)> = vec![];
    for f in faces {
        let r = l.faces[f as usize].clone(); let n = r.len(); let like = l.face_like(f); let mut row: Vec<(u32, u32)> = vec![]; let mut lead = vec![NONE; n]; let mut trail = vec![NONE; n]; // the corner's copy on the side of its own edge, and of the one before
        for i in 0..n {
            let v = r[i].v; let (ep, en) = (r[(i + n - 1) % n].e, r[i].e); let from = r[i].from;
            if !ends.contains(&v) { match copy_at.get(&(v, f)) { Some(&c) => { row.push((c, from)); lead[i] = c; trail[i] = c; if !on.contains(&ep) { loose.push((c, r[(i + n - 1) % n].v, ep)); } if !on.contains(&en) { loose.push((c, r[(i + 1) % n].v, en)); } } None => row.push((v, from)) } continue; }
            let (a, b) = (copy_at.get(&(v, ep | TOP)).copied(), copy_at.get(&(v, en | TOP)).copied()); let c = Live::like(from);
            match (on.contains(&ep), on.contains(&en)) {
                (true, _) => { let c = b.unwrap_or(v); trail[i] = c; row.push((c, from)); }
                (_, true) => { let c = a.unwrap_or(v); lead[i] = c; row.push((c, from)); }
                _ => { if let Some(a) = a { row.push((a, from)); } if !(cap && a.is_some() && b.is_some()) { row.push((v, if a.is_some() { c } else { from })); } if let Some(b) = b { row.push((b, c)); } if let (true, Some(a), Some(b)) = (cap, a, b) { todo.push((NONE, vec![(a, c), (v, c), (b, c)], like)); } }
            }
            if let Some(a) = a { loose.push((a, r[(i + n - 1) % n].v, ep)); } if let Some(b) = b { loose.push((b, r[(i + 1) % n].v, en)); }
        }
        for i in 0..n { let j = (i + 1) % n; if on.contains(&r[i].e) { let (a, b, x, y) = (r[i].v, r[j].v, lead[i], trail[j]); let (cx, cy) = (Live::like(r[i].from), Live::like(r[j].from)); todo.push((r[i].e, vec![(a, cx), (b, cy), (y, cy), (x, cx)], like)); } }
        todo.push((f | TOP, row, 0));
    }
    // Side edges move over to the copies before faces ask for them.
    let mut moved = HashSet::new(); for (c, o, e) in loose { let to = |v: u32, l: &Live| copy_at.get(&(v, e | TOP)).copied().or_else(|| l.ef[e as usize].first().and_then(|&f| copy_at.get(&(v, f)).copied())).unwrap_or(v); let o = to(o, l); let like = l.edge_like(e); if l.find(c, o).is_none() { l.edge(c, o, like); } moved.insert(e); }
    for (k, row, _) in &todo { if *k != NONE && k & TOP != 0 { l.reface(k & !TOP, row); } }
    for (k, row, like) in todo { if k != NONE && k & TOP != 0 { continue; } if k != NONE { let e = l.edge_like(k); out.push(l.edge(row[3].0, row[2].0, e)); } let mut row = row; row.dedup_by_key(|x| x.0); if row.len() > 2 { l.face(&row, like); } }
    for e in moved { if l.e_on[e as usize] && l.ef[e as usize].is_empty() { l.kill_edge(e); } } out.sort_unstable(); out.dedup(); out
}
/// Fills a closed row of edges with a grid. Its corners: `start`, `span` before it, and those opposite; both found from the sharpest turns when not given.
pub fn grid_fill(l: &mut Live, edges: &[u32], start: Option<u32>, span: Option<u32>, offset: i32, simple: bool) -> Result<Geom> {
    let rows = { let m = Mesh { positions: l.co.clone(), edges: l.ends.clone(), ..Default::default() }; chains(&m, edges) }; let mut closed: Vec<Vec<u32>> = rows.iter().filter(|r| r.1).map(|r| r.0.clone()).collect(); let open: Vec<&Vec<u32>> = rows.iter().filter(|r| !r.1).map(|r| &r.0).collect(); let mut corners = None;
    if closed.is_empty() && let [a, b] = open[..] { // two rails: the ways between their ends close the row
        if a.len() != b.len() { return Err(XenError::invalid("the two rows of edges must have as many vertices")); } let used: HashSet<u32> = edges.iter().copied().collect();
        let way = |from: u32, to: [u32; 2]| -> Option<Vec<u32>> { let mut back = HashMap::from([(from, from)]); let mut q = std::collections::VecDeque::from([from]); while let Some(v) = q.pop_front() { if to.contains(&v) { let mut o = vec![v]; let mut x = v; while x != from { x = back[&x]; o.push(x); } o.reverse(); return Some(o); } for &e in &l.ve[v as usize] { let u = l.other(e, v); if !used.contains(&e) && l.ef[e as usize].len() < 2 && !back.contains_key(&u) { back.insert(u, v); q.push_back(u); } } } None };
        let (a0, a1, b0, b1) = (a[0], a[a.len() - 1], b[0], b[b.len() - 1]); let (Some(p), Some(q)) = (way(a0, [b0, b1]), way(a1, [b0, b1])) else { return Err(XenError::invalid("the rows are not joined by edges at their ends")) }; if p.len() != q.len() || p[p.len() - 1] == q[q.len() - 1] { return Err(XenError::invalid("the ways between the rows must have as many edges")); }
        let mut b = b.clone(); if b[0] != q[q.len() - 1] { b.reverse(); } let mut row = a.clone(); row.extend(&q[1..]); row.extend(&b[1..]); let mut p = p; p.reverse(); row.extend(&p[1..p.len() - 1]); corners = Some((a.len() - 1, a.len() - 1)); closed.push(row);
    }
    let [row] = &mut closed[..] else { return Err(XenError::invalid("a grid needs one closed row of edges, or two open ones of the same length")) }; let n = row.len(); if n < 4 || n % 2 != 0 { return Err(XenError::invalid("a grid needs an even number of edges round it")); } let h = n / 2;
    let near = |l: &Live, v: u32| l.vf(v).iter().map(|&f| l.normal(f)).sum::<DVec3>().normalize_or_zero();
    let (end, span) = match corners { Some(x) => x, None => {
        let turn: Vec<f64> = (0..n).map(|i| { let (a, b, c) = (l.p(row[(i + n - 1) % n]), l.p(row[i]), l.p(row[(i + 1) % n])); (b - a).normalize_or_zero().dot((c - b).normalize_or_zero()) }).collect(); let sharp = |skip: usize| (0..n).filter(|i| skip == n || i % h != skip % h).min_by(|&a, &b| if (turn[a] - turn[b]).abs() < 1e-6 { a.cmp(&b) } else { turn[a].total_cmp(&turn[b]) }).unwrap_or(0);
        let a = match start.and_then(|v| row.iter().position(|&x| x == v)) { Some(i) => i, None => sharp(n) }; let s = match span { Some(s) => (s.max(1) as usize).min(h - 1), None => { let b = sharp(a); (a + n - b) % h } }; ((a as i64 - offset as i64).rem_euclid(n as i64) as usize, s) } };
    let (u, v) = (span, h - span); let at = |i: usize| row[i % n]; let base = end + n - span; let mut g = vec![vec![NONE; u + 1]; v + 1]; for i in 0..=u { g[0][i] = at(base + i); g[v][i] = at(base + u + v + u - i); } for j in 0..=v { g[j][u] = at(base + u + j); g[j][0] = at(base + 2 * n - j); }
    let nor: HashMap<u32, DVec3> = row.iter().map(|&x| (x, near(l, x))).collect(); let hub = row.iter().map(|&x| l.p(x)).sum::<DVec3>() / n as f64; let whole = (0..n).map(|i| (l.p(row[i]) - hub).cross(l.p(row[(i + 1) % n]) - hub)).sum::<DVec3>().normalize_or_zero(); let bare = nor.values().all(|x| *x == DVec3::ZERO);
    // A point beside the line a-b, carried to the line c-d with its distance scaled along.
    let carry = |l: &Live, p: u32, [a, b, c, d]: [u32; 4]| { let up = |x: u32, y: u32| if bare { whole } else { nor[&x] + nor[&y] }; let frame = |a: DVec3, b: DVec3, n: DVec3| { let x = (b - a).normalize_or_zero(); let z = (n - x * n.dot(x)).normalize_or_zero(); (x, x.cross(z), z) }; let (pa, pb, pc, pd) = (l.p(a), l.p(b), l.p(c), l.p(d)); let (x, y, z) = frame(pa, pb, up(a, b)); let (s, t, w) = frame(pc, pd, up(c, d)); let k = pd.distance(pc) / pb.distance(pa).max(1e-12); let q = l.p(p) - pa; pc + (s * q.dot(x) + t * q.dot(y) + w * q.dot(z)) * k };
    for j in 1..v { for i in 1..u {
        let (fu, fv) = (i as f64 / u as f64, j as f64 / v as f64); let (ku, kv) = (fu * (1.0 - fu), fv * (1.0 - fv)); let (w, e, t, b) = (g[j][0], g[j][u], g[0][i], g[v][i]);
        let p = if simple { (l.p(w).lerp(l.p(e), fu) * kv + l.p(t).lerp(l.p(b), fv) * ku) / (ku + kv) } else { let col = carry(l, w, [g[0][0], g[v][0], t, b]).lerp(carry(l, e, [g[0][u], g[v][u], t, b]), fu); let line = carry(l, t, [g[0][0], g[0][u], w, e]).lerp(carry(l, b, [g[v][0], g[v][u], w, e]), fv); (col * kv + line * ku) / (ku + kv) };
        let from = l.blend_verts(&[(w, ((1.0 - fu) * 0.5) as f32), (e, (fu * 0.5) as f32), (t, ((1.0 - fv) * 0.5) as f32), (b, (fv * 0.5) as f32)]); g[j][i] = l.vert(p.as_vec3(), from);
    } }
    // Winding against the faces outside; without any, as the row's edges ask.
    let e0 = l.find(row[0], row[1]).unwrap_or(0); let rev = match (0..n).find_map(|i| { let e = l.find(row[i], row[(i + 1) % n])?; let f = *l.ef[e as usize].first()?; Some(l.faces[f as usize][l.side(f, e)].v == row[i]) }) { Some(x) => x, None => l.ends[e0 as usize][0] == row[0] }; let like = (0..n).find_map(|i| l.find(row[i], row[(i + 1) % n]).and_then(|e| l.ef[e as usize].first().copied())).map_or(NONE, |f| l.face_like(f)); let mut out = Geom::default();
    for j in 0..v { for i in 0..u { let mut q = [g[j][i], g[j][i + 1], g[j + 1][i + 1], g[j + 1][i]]; if rev { q.reverse(); } out.faces.push(l.face(&q.map(|x| (x, NONE)), like)); } } for r in &g[1..v] { out.verts.extend(&r[1..u]); } Ok(out)
}
/// Slides edge loops towards the edges beside them, `t` of the way: over the face made last where positive, over the other where negative.
/// `one`: each vertex along its longer side, whichever that is.
pub fn edge_slide(l: &mut Live, edges: &[u32], t: f64, one: bool) {
    let on: HashSet<u32> = edges.iter().copied().collect(); let mut good: HashMap<u32, u32> = HashMap::new(); // the face over which each edge moves
    for &s in edges {
        if good.contains_key(&s) { continue; } let f = &l.ef[s as usize]; let Some(f) = (if t >= 0.0 || f.len() < 2 { f.iter().max() } else { f.iter().min() }) else { continue }; good.insert(s, *f); let mut q = vec![s];
        while let Some(e) = q.pop() { for v in l.ends[e as usize] { // round the vertex on the same side to the next edge of the loop
            let mut f = good[&e]; let mut last = e; for _ in 0..l.ve[v as usize].len() { let Some(i) = l.at(f, v) else { break }; let r = &l.faces[f as usize]; let (a, b) = (r[i].e, r[(i + r.len() - 1) % r.len()].e); let next = if a == last { b } else { a }; if on.contains(&next) { if let std::collections::hash_map::Entry::Vacant(x) = good.entry(next) { x.insert(f); q.push(next); } break; } last = next; match l.ef[next as usize].iter().find(|&&g| g != f) { Some(&g) => f = g, None => break } }
        } }
    }
    let mut go: HashMap<u32, SmallVec<[u32; 2]>> = HashMap::new(); // where to
    for &e in edges { for f in &l.ef[e as usize] { if !one && good.get(&e) != Some(f) { continue; } for v in l.ends[e as usize] { let Some(i) = l.at(*f, v) else { continue }; let r = &l.faces[*f as usize]; let n = r.len(); let (a, b) = (i, (i + n - 1) % n); let u = if r[a].e == e { if on.contains(&r[b].e) { r[(i + 2) % n].v } else { r[b].v } } else if on.contains(&r[a].e) { r[(i + 2) % n].v } else { r[(i + 1) % n].v }; let g = go.entry(v).or_default(); if !g.contains(&u) { g.push(u); } } } }
    let to: Vec<(u32, DVec3)> = go.into_iter().map(|(v, g)| { let p = l.p(v); let d = if one { g.iter().map(|&u| l.p(u) - p).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or_default() } else { g.iter().map(|&u| l.p(u) - p).sum::<DVec3>() / g.len() as f64 }; (v, p + d * t.abs()) }).collect(); for (v, p) in to { l.co[v as usize] = p.as_vec3(); }
}
