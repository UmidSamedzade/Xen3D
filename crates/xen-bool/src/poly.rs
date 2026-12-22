//! From outlines with holes to simple polygons, using as few extra edges as the holes need.
use crate::{hash::*, tri::ear_clip};
use xen_core::SmallVec;

/// Node loop; most faces fit without touching the heap.
pub type Loop = SmallVec<[u32; 8]>;

/// Cuts a loop at every node it visits more than once; loops under three nodes vanish.
pub fn split_loop(l: &[u32], out: &mut Vec<Loop>) {
    if l.len() <= 32 { if (1..l.len()).all(|i| !l[..i].contains(&l[i])) { if l.len() > 2 { out.push(Loop::from_slice(l)); } return; } }
    let mut at: Map<u32, usize> = Map::default(); let mut st: Vec<u32> = Vec::with_capacity(l.len());
    for &n in l {
        if let Some(&i) = at.get(&n) { if st.len() - i > 2 { out.push(Loop::from_slice(&st[i..])); } for x in st.drain(i + 1..) { at.remove(&x); } } else { at.insert(n, st.len()); st.push(n); }
    }
    if st.len() > 2 { out.push(Loop::from_vec(st)); }
}
pub type Xy = [f64; 2];
fn area(l: &[u32], xy: &impl Fn(u32) -> Xy) -> f64 { let o = xy(l[0]); let mut p = [0.0; 2]; let mut s = 0.0; for &n in &l[1..] { let q = xy(n); let q = [q[0] - o[0], q[1] - o[1]]; s += p[0] * q[1] - p[1] * q[0]; p = q; } s }
fn inside(l: &[u32], p: Xy, xy: &impl Fn(u32) -> Xy) -> bool {
    let mut c = false; let mut a = xy(l[l.len() - 1]);
    for &n in l { let b = xy(n); if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] { c = !c; } a = b; } c
}

/// Simple polygons covering one connected region. Loops keep the region on their left; `key` gives integer plane coordinates.
pub fn polygonize(loops: &[Loop], key: impl Fn(u32) -> [i64; 2]) -> Vec<Loop> {
    let mut ls = vec![]; for l in loops { split_loop(l, &mut ls); }
    if ls.len() < 2 { return ls; }
    let o = key(ls[0][0]); let xy = |n: u32| -> Xy { let k = key(n); [(k[0] - o[0]) as f64, (k[1] - o[1]) as f64] };
    let (mut outer, mut holes) = (vec![], vec![]); for l in ls { let a = area(&l, &xy); if a < 0.0 { holes.push(l); } else { outer.push((a, l)); } }
    if outer.is_empty() { return holes; }
    let mut sets: Vec<Vec<Loop>> = vec![vec![]; outer.len()];
    for h in holes {
        // The smallest outline round it; a hole may touch the outline, so ask for a node that does not.
        let i = if outer.len() == 1 { 0 } else { let mut b: Option<usize> = None; for (i, (a, l)) in outer.iter().enumerate() { let n = h.iter().find(|n| !l.contains(n)).unwrap_or(&h[0]); if b.is_none_or(|b: usize| outer[b].0 > *a) && inside(l, xy(*n), &xy) { b = Some(i); } } b.unwrap_or(0) }; sets[i].push(h);
    }
    outer.into_iter().zip(sets).flat_map(|((_, l), h)| if h.is_empty() { vec![l] } else { bridge(l, h, &xy, &key) }).collect()
}

/// A node on its loop: which loop, unit directions to the next and the previous node, and the unit bisector into the region.
struct Rim { of: u32, next: Xy, prev: Xy, out: Xy }
fn unit(a: Xy, b: Xy) -> Xy { let d = [b[0] - a[0], b[1] - a[1]]; let l = d[0].hypot(d[1]).max(1e-300); [d[0] / l, d[1] / l] }
fn cross(a: Xy, b: Xy) -> f64 { a[0] * b[1] - a[1] * b[0] }
impl Rim {
    fn new(of: u32, p: Xy, v: Xy, n: Xy) -> Rim { let (next, prev) = (unit(v, n), unit(v, p)); Rim { of, next, prev, out: unit([0.0; 2], [prev[1] - next[1], next[0] - prev[0]]) } }
    /// How steeply direction `d` leaves the loop into the region: the sine of the smaller angle to its two edges, 1 from a right angle on; not positive outside.
    fn steep(&self, d: Xy) -> f64 {
        let (n, p) = (self.next, self.prev); let (a, b) = (cross(n, d), cross(d, p)); let inside = if cross(n, p) > 0.0 { a > 0.0 && b > 0.0 } else { a > 0.0 || b > 0.0 }; if !inside { return 0.0; }
        let one = |e: Xy, c: f64| if e[0] * d[0] + e[1] * d[1] <= 0.0 { 1.0 } else { c.abs() }; one(n, a).min(one(p, b))
    }
    /// The same against the best there is at this node, a corner's bisector or 60 degrees; at most 1.
    fn good(&self, d: Xy) -> f64 { (self.steep(d) / self.steep(self.out).clamp(0.05, 0.866)).min(1.0) }
}
/// A better bridge between the same two loops than `old`, if there is one: short, and at a steep angle to the rims at both ends. An edge that leaves a rim
/// almost along it leaves no room for a bevel of the rim. Which loops are joined stays the same, so everything stays connected.
fn steeper(old: (u32, u32), from: &[u32], onto: impl Iterator<Item = u32>, rim: &Map<u32, Rim>, links: &[(u32, u32)], seg: &[(u32, u32, Xy, Xy)], pt: &impl Fn(u32) -> Xy) -> (u32, u32) {
    let own = rim[&old.0].of;
    let cost = |m: u32, n: u32, a: Xy, b: Xy| { let d = unit(a, b); let (p, q) = (rim[&m].good(d), rim[&n].good([-d[0], -d[1]])); (p.min(q), (b[0] - a[0]).hypot(b[1] - a[1]) * (1.0 + 4.0 * ((1.0 - p).powi(2) + (1.0 - q).powi(2)))) };
    // Nodes that carry a bridge are a second choice; two bridges from one hole to one node would leave it hanging there.
    let busy = |v: u32| links.iter().any(|l| l.0 == v || l.1 == v); let taken = |n: u32| links.iter().any(|&(a, b)| (b == n && rim[&a].of == own) || (a == n && rim[&b].of == own));
    let most = cost(old.0, old.1, pt(old.0), pt(old.1)).1 * if busy(old.0) || busy(old.1) { 3.0 } else { 1.0 };
    let ms: SmallVec<[(u32, Xy, f64); 16]> = from.iter().map(|&m| (m, pt(m), if busy(m) { 3.0 } else { 1.0 })).collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]); for m in &ms { for i in 0..2 { lo[i] = lo[i].min(m.1[i] - most); hi[i] = hi[i].max(m.1[i] + most); } }
    let mut l: Vec<(f64, u32, u32)> = vec![];
    for n in onto { let b = pt(n); if (0..2).any(|i| b[i] < lo[i] || b[i] > hi[i]) || taken(n) { continue; } let k = if busy(n) { 3.0 } else { 1.0 }; for &(m, a, j) in &ms { let (q, c) = cost(m, n, a, b); let c = c * k * j; if q > 0.05 && c < most { l.push((c, m, n)); } } }
    if l.is_empty() { return old; } l.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let near: Vec<&(u32, u32, Xy, Xy)> = seg.iter().filter(|s| (0..2).all(|i| s.2[i].max(s.3[i]) >= lo[i] && s.2[i].min(s.3[i]) <= hi[i])).collect();
    // In sight: every other edge lies clearly to one side of the bridge, or the bridge clearly to one side of it; one that meets it at an end leaves at an angle.
    let side = |a: Xy, b: Xy, c: Xy| { let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]); let x = cross(u, v); if x.abs() <= 1e-9 * u[0].hypot(u[1]) * v[0].hypot(v[1]) { 0 } else if x > 0.0 { 1 } else { -1 } };
    let clear = |m: u32, n: u32| { let (a, b) = (pt(m), pt(n)); near.iter().all(|&&(x, y, p, q)| {
        if x == m || y == m || x == n || y == n { let (v, w, o) = if x == m || y == m { (a, b, if x == m { q } else { p }) } else { (b, a, if x == n { q } else { p }) }; let (d, e) = (unit(v, w), unit(v, o)); return cross(d, e).abs() > 0.02 || d[0] * e[0] + d[1] * e[1] < 0.0; }
        side(a, b, p) * side(a, b, q) > 0 || side(p, q, a) * side(p, q, b) > 0
    }) };
    l.iter().take(256).find(|x| clear(x.1, x.2)).map_or(old, |x| (x.1, x.2))
}
fn bridge(outer: Loop, holes: Vec<Loop>, xy: &impl Fn(u32) -> Xy, key: &impl Fn(u32) -> [i64; 2]) -> Vec<Loop> {
    // Work along the longer side.
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]); for &n in &outer { let p = xy(n); for i in 0..2 { lo[i] = lo[i].min(p[i]); hi[i] = hi[i].max(p[i]); } }
    let turn = hi[1] - lo[1] > hi[0] - lo[0]; let pt = |n: u32| { let p = xy(n); if turn { [p[1], -p[0]] } else { p } };
    let mut seen: Map<u32, u32> = Map::default(); for l in holes.iter().chain([&outer]) { for &n in l { *seen.entry(n).or_default() += 1; } }
    let mut he: Vec<(u32, u32)> = vec![]; for l in holes.iter().chain([&outer]) { for i in 0..l.len() { he.push((l[i], l[(i + 1) % l.len()])); } }
    let mut seg: Vec<(u32, u32, Xy, Xy)> = he.iter().map(|&(a, b)| (a, b, pt(a), pt(b))).collect();
    let mut rim: Map<u32, Rim> = Map::default(); for (k, l) in holes.iter().chain([&outer]).enumerate() { for i in 0..l.len() { rim.insert(l[i], Rim::new(k as u32, pt(l[(i + l.len() - 1) % l.len()]), pt(l[i]), pt(l[(i + 1) % l.len()]))); } }
    let mut links: Vec<(u32, u32)> = vec![];
    let ext = |l: &Loop, s: f64| l.iter().copied().map(|n| (n, pt(n))).reduce(|a, b| if (b.1[0] * s, b.1[1]) < (a.1[0] * s, a.1[1]) { b } else { a });
    let mut order: Vec<(f64, usize)> = holes.iter().enumerate().filter_map(|(i, h)| ext(h, 1.0).map(|e| (e.1[0], i))).collect(); order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, i) in order { for s in [1.0, -1.0] {
        // From the hole's extreme node m, look away from the hole (s = 1: toward -x).
        let Some((m, mp)) = ext(&holes[i], s) else { continue }; if seen[&m] > 1 { continue; }
        let rel = |p: Xy| [(mp[0] - p[0]) * s, p[1] - mp[1]];                            // x now grows along the ray
        let mut hit: Option<(f64, u32, Xy)> = None; let mut exact = false;
        for &(a, b, pa, pb) in &seg {
            if (pa[1] > mp[1] && pb[1] > mp[1]) || (pa[1] < mp[1] && pb[1] < mp[1]) || a == m || b == m { continue; } let (p, q) = (rel(pa), rel(pb));
            let mut put = |x: f64, n: u32, np: Xy, e: bool| if x > 0.0 && hit.is_none_or(|h| x < h.0 || (x == h.0 && e && !exact)) { hit = Some((x, n, np)); exact = e; };
            if p[1] == 0.0 { put(p[0], a, p, true); } if q[1] == 0.0 { put(q[0], b, q, true); }
            if p[1] * q[1] < 0.0 { let x = p[0] + (q[0] - p[0]) * (p[1] / (p[1] - q[1])); let far = if p[0] >= q[0] { (a, p) } else { (b, q) }; put(x, far.0, far.1, false); }
        }
        let Some((x, mut n, np)) = hit else { continue };
        if !exact {
            // Any node inside triangle m, hit, n is nearer to the ray; the one at the smallest angle is in sight.
            let up = np[1].signum(); let slope = |p: Xy| p[1] * up / p[0]; let mut best = (slope(np), np[0]);
            for &(a, _, pa, _) in &seg {
                let p = rel(pa); if a == m || p[0] <= 0.0 || p[1] * up <= 0.0 { continue; } let k = slope(p); if k > best.0 || (k == best.0 && p[0] >= best.1) { continue; }
                // On m's side of the edge that was hit.
                if (np[0] - x) * (p[1] * up) - (np[1] * up) * (p[0] - x) >= 0.0 { best = (k, p[0]); n = a; }
            }
        }
        if he.contains(&(m, n)) || he.contains(&(n, m)) { continue; }
        let mut link = (m, n);
        if seen[&n] == 1 {
            let to = rim[&n].of; let side = |v: u32| rim[&v].out[0] * -s > 0.3;
            // Joined to that loop on this side already, by a bridge from there.
            if links.iter().any(|&(a, b)| [(a, b), (b, a)].iter().any(|&(a, b)| rim[&a].of == i as u32 && rim[&b].of == to && side(a))) { continue; }
            let from: SmallVec<[u32; 16]> = holes[i].iter().copied().filter(|&v| v == m || (seen[&v] == 1 && side(v))).collect(); let onto = holes.get(to as usize).unwrap_or(&outer);
            link = steeper((m, n), &from, onto.iter().copied().filter(|v| seen[v] == 1), &rim, &links, &seg, &pt);
        }
        let (m, n) = link; he.push((m, n)); he.push((n, m)); seg.push((m, n, pt(m), pt(n))); links.push((m, n));
    } }
    let mut out = vec![];
    for l in follow(&he, xy) {
        if l.len() < 3 { continue; }
        let mut parts = vec![]; split_loop(&l, &mut parts);
        if parts.len() == 1 && parts[0].len() == l.len() || parts.iter().all(|p| area(p, xy) >= 0.0) { out.extend(parts); continue; }
        // A hole is still attached at one node only: triangles are always right.
        let q: Vec<[i64; 2]> = l.iter().map(|&n| key(n)).collect(); for t in ear_clip(&q).0 { let t = t.map(|i| l[i as usize]); if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] { out.push(Loop::from_slice(&t)); } }
    }
    out
}

/// Loops of directed edges that have the region on their left; where several leave a node, the one that keeps closest to the region is next.
pub fn follow(he: &[(u32, u32)], xy: &impl Fn(u32) -> Xy) -> Vec<Loop> {
    let mut from: Map<u32, SmallVec<[u32; 4]>> = Map::default(); for (i, h) in he.iter().enumerate() { from.entry(h.0).or_default().push(i as u32); }
    let ang = |a: u32, b: u32| { let (p, q) = (xy(a), xy(b)); (q[1] - p[1]).atan2(q[0] - p[0]) };
    let mut used = vec![false; he.len()]; let mut out = vec![];
    for h0 in 0..he.len() {
        let mut l = Loop::new(); let mut h = h0;
        while !used[h] {
            used[h] = true; let (a, b) = he[h]; l.push(a); let Some(o) = from.get(&b) else { break };
            let r = ang(b, a); let cw = |i: &u32| { let to = he[*i as usize].1; if to == a { return std::f64::consts::TAU; } let mut d = r - ang(b, to); while d <= 0.0 { d += std::f64::consts::TAU; } d };
            let mut best = if o.len() == 1 { o[0] as usize } else { o.iter().min_by(|i, j| cw(i).total_cmp(&cw(j))).map_or(h0, |&i| i as usize) };
            // Folded outlines can ask for an edge twice. As many edges enter each node as leave it, so taking a free one always gets back to the start.
            if used[best] && best != h0 { match o.iter().filter(|&&i| !used[i as usize]).min_by(|i, j| cw(i).total_cmp(&cw(j))) { Some(&i) => best = i as usize, None => break } }
            h = best;
        }
        if !l.is_empty() { out.push(l); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(loops: &[Vec<[i64; 2]>]) -> (Vec<Loop>, Vec<[i64; 2]>) { let mut p = vec![]; let mut l = vec![]; for x in loops { l.push(x.iter().map(|q| p.iter().position(|y| y == q).unwrap_or_else(|| { p.push(*q); p.len() - 1 }) as u32).collect()); } let r = polygonize(&l, |n| p[n as usize]); (r, p) }
    fn total(r: &[Loop], p: &[[i64; 2]]) -> f64 { r.iter().map(|l| { assert!((1..l.len()).all(|i| !l[..i].contains(&l[i]))); let (_, bad) = ear_clip(&l.iter().map(|&n| p[n as usize]).collect::<Vec<_>>()); assert_eq!(bad, 0, "{l:?}"); area(l, &|n| p[n as usize].map(|x| x as f64)) }).sum() }
    fn ring(c: [i64; 2], r: f64, n: usize, cw: bool) -> Vec<[i64; 2]> { let mut v: Vec<[i64; 2]> = (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU + 0.1; [c[0] + (a.cos() * r) as i64, c[1] + (a.sin() * r) as i64] }).collect(); if cw { v.reverse(); } v }
    fn sum(l: &[Vec<[i64; 2]>]) -> f64 { l.iter().map(|l| (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); (a[0] * b[1] - a[1] * b[0]) as f64 }).sum::<f64>()).sum() }
    #[test]
    fn one_hole_gives_two_faces() { let l = vec![vec![[0, 0], [1000, 0], [1000, 1000], [0, 1000]], ring([500, 480], 200.0, 16, true)]; let (r, p) = run(&l); assert_eq!(r.len(), 2); assert_eq!(total(&r, &p), sum(&l)); }
    #[test]
    fn many_holes_in_rows_columns_and_odd_places() {
        let mut l = vec![vec![[0, 0], [100000, 0], [100000, 60000], [0, 60000]]]; for i in 0..19 { for j in 0..11 { l.push(ring([4000 + i * 5000, 4000 + j * 5000], 1500.0 + ((i * 7 + j * 3) % 5) as f64 * 150.0, 12 + (i + j) as usize % 7, true)); } }
        let (r, p) = run(&l); assert!(r.len() <= 19 * 11 + 1); assert_eq!(total(&r, &p), sum(&l));
    }
    #[test]
    fn bridges_leave_round_holes_steeply() {
        for (nx, ny) in [(3, 3), (6, 4), (1, 1), (5, 1)] { for n in [12, 24, 32, 64] {
            let mut l = vec![vec![[0, 0], [200000, 0], [200000, 120000], [0, 120000]]]; for i in 0..nx { for j in 0..ny { l.push(ring([200000 * (2 * i + 1) / (2 * nx), 120000 * (2 * j + 1) / (2 * ny)], 4000.0, n, true)); } }
            let (r, p) = run(&l); assert_eq!(total(&r, &p), sum(&l)); let mut on: Set<(u32, u32)> = Set::default(); let mut k = 0; for x in &l { for i in 0..x.len() as u32 { on.insert(pair(k + i, k + (i + 1) % x.len() as u32)); } k += x.len() as u32; }
            for f in &r { for i in 0..f.len() {
                let (a, b, c) = (f[(i + f.len() - 1) % f.len()], f[i], f[(i + 1) % f.len()]); if b < 4 || on.contains(&pair(a, b)) == on.contains(&pair(b, c)) { continue; }
                let q = [a, b, c].map(|n| p[n as usize].map(|x| x as f64)); let (d, e) = (unit(q[1], q[0]), unit(q[1], q[2])); let deg = (d[0] * e[0] + d[1] * e[1]).clamp(-1.0, 1.0).acos().to_degrees(); assert!(deg > 45.0, "{nx} x {ny} holes of {n}: {deg:.1} degrees");
            } }
        } }
    }
    #[test]
    fn a_hole_touching_the_outline_at_a_node() { let l = vec![vec![[0, 0], [500, 0], [1000, 0], [1000, 1000], [0, 1000]], vec![[500, 0], [300, 300], [700, 300]]]; let (r, p) = run(&l); assert_eq!(total(&r, &p), sum(&l)); }
}
