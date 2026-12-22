//! Which side of every piece is inside which operand: exact winding numbers through the cells of the arrangement for closed operands,
//! generalized winding numbers for open ones.
use crate::{arrange::*, geom::*, hash::*, world::*, BoolOp};
use rayon::prelude::*;
use xen_core::{DVec3, SmallVec};

/// Non-zero winding numbers, by operand.
type Wind = SmallVec<[(u32, i32); 4]>;
fn bump(w: &mut Wind, op: u32, d: i32) { match w.iter().position(|x| x.0 >= op) { Some(i) if w[i].0 == op => { w[i].1 += d; if w[i].1 == 0 { w.remove(i); } } Some(i) => w.insert(i, (op, d)), None => w.push((op, d)) } }

pub struct Kept { /// For each piece: 0 dropped, 1 kept, 2 kept and turned over.
    pub keep: Vec<u8>, /// Winding numbers agree everywhere.
    pub sound: bool }

struct Uses { two: Vec<[u32; 2]>, more: Map<u32, SmallVec<[u32; 6]>> }

struct Ctx<'a, 'b> { w: &'a World<'b>, a: &'a Arrangement, tail: Vec<u32>, n0: usize }
impl Ctx<'_, '_> {
    #[inline] fn frag(&self, h: u32) -> u32 { if (h as usize) < self.n0 * 3 { h / 3 } else { self.tail[h as usize - self.n0 * 3] } }
    #[inline] fn forward(&self, h: u32) -> bool { self.a.he_node[h as usize] < self.a.he_node[self.a.he_next[h as usize] as usize] }
    /// The side of the piece that comes next when turning counter-clockwise about the edge.
    #[inline] fn ccw(&self, h: u32) -> u32 { self.frag(h) * 2 + !self.forward(h) as u32 }
    #[inline] fn cw(&self, h: u32) -> u32 { self.ccw(h) ^ 1 }
    fn plane(&self, tri: u32) -> Plane { let s = self.a.plane_of[tri as usize]; if s != NONE { self.a.planes[s as usize] } else { let [a, b, c] = self.w.tris[tri as usize].map(|n| self.a.pts.ip[n as usize]); Plane::new(a, b, c) } }
    /// Sorts the uses of an edge counter-clockwise about it (from its lower node id to its higher), starting at the first one.
    fn sort(&self, l: &mut [u32]) {
        let h = l[0]; let (a, b) = (self.a.he_node[h as usize], self.a.he_node[self.a.he_next[h as usize] as usize]); let (a, b) = pair(a, b); let (p, q) = (self.a.pts.get(a), self.a.pts.get(b));
        let d: V3 = std::array::from_fn(|i| q.key(i) - p.key(i)); 
        // Any axis along which the exact ends differ will do; rounded, the ends of a tiny edge can be in the same place.
        let mut ax = [0, 1, 2]; ax.sort_unstable_by_key(|&i| std::cmp::Reverse(d[i].abs())); let (m, sg) = ax.iter().map(|&m| (m, cmp_axis(&q, &p, m) as i32)).find(|x| x.1 != 0).unwrap_or((ax[0], 0));
        let nor = |h: u32| { let n = self.plane(self.a.frag_tri[self.frag(h) as usize]).n; if self.forward(h) { n } else { n.map(|x| -x) } };
        let turn = |x: &[i128; 3], y: &[i128; 3]| { let (i, j) = ((m + 1) % 3, (m + 2) % 3); cross_sign(x[i], x[j], y[i], y[j]) * sg };
        let r = nor(h);
        let mut k: SmallVec<[(u8, [i128; 3], u32); 6]> = l.iter().map(|&h| { let n = nor(h); let c = turn(&r, &n); (if c > 0 { 1 } else if c < 0 { 3 } else if dot_sign(r, n) > 0 { 0 } else { 2 }, n, h) }).collect();
        k.sort_by(|x, y| x.0.cmp(&y.0).then_with(|| 0.cmp(&turn(&x.1, &y.1))).then(x.2.cmp(&y.2)));
        for (x, y) in l.iter_mut().zip(k) { *x = y.2; }
    }
}

pub fn classify(w: &World, a: &Arrangement, op: BoolOp, contact: bool) -> Kept {
    let nf = a.frag_tri.len(); if nf == 0 { return Kept { keep: vec![], sound: true }; }
    let n0 = a.touched.iter().zip(&w.dead).filter(|(t, d)| !**t && !**d).count();
    let mut tail = Vec::with_capacity(a.he_node.len() - n0 * 3); for f in n0..nf { tail.resize(a.frag_he[f + 1] as usize - n0 * 3, f as u32); }
    let cx = Ctx { w, a, tail, n0 };
    let mut us = Uses { two: vec![[NONE; 2]; a.edge_nodes.len()], more: Map::default() };
    for h in 0..a.he_node.len() as u32 {
        if a.hidden[cx.frag(h) as usize] { continue; }
        let e = a.he_edge[h as usize]; let u = &mut us.two[e as usize];
        if u[0] == NONE { u[0] = h; } else if u[1] == NONE { u[1] = h; } else { us.more.entry(e).or_insert_with(|| SmallVec::from_slice(u)).push(h); }
    }
    crate::lap("uses");
    let mut uf = Uf::new(nf * 2);
    for (e, u) in us.two.iter().enumerate() {
        if u[0] == NONE { continue; }
        if u[1] == NONE { uf.join(cx.ccw(u[0]), cx.cw(u[0])); continue; }
        if !us.more.is_empty() && us.more.contains_key(&(e as u32)) { continue; }
        uf.join(cx.ccw(u[0]), cx.cw(u[1])); uf.join(cx.ccw(u[1]), cx.cw(u[0]));
    }
    crate::lap("union");
    let mut more: Vec<(&u32, &mut SmallVec<[u32; 6]>)> = us.more.iter_mut().collect(); more.sort_unstable_by_key(|x| *x.0);
    more.par_iter_mut().with_min_len(16).for_each(|(_, l)| cx.sort(l));
    for (_, l) in &more { for i in 0..l.len() { uf.join(cx.ccw(l[i]), cx.cw(l[(i + 1) % l.len()])); } }
    drop(more);

    crate::lap("sort");
    // Dense cell numbers.
    let mut cell = vec![NONE; nf * 2]; let mut nc = 0u32;
    for f in 0..nf { if a.hidden[f] { continue; } for s in 0..2 { let i = f as u32 * 2 + s; let r = uf.root(i); if cell[r as usize] == NONE { cell[r as usize] = nc; nc += 1; } cell[i as usize] = cell[r as usize]; } }
    crate::lap("cell ids");
    // What crossing from front to back adds.
    let step = |f: u32| -> SmallVec<[(u32, i32); 2]> {
        let mut v: SmallVec<[(u32, i32); 2]> = SmallVec::new(); let o = w.tri_op[a.frag_tri[f as usize] as usize]; if w.ops[o as usize].closed { v.push((o, 1)); }
        if let Some(l) = a.twins.get(&f) { for &(g, same) in l { let o = w.tri_op[a.frag_tri[g as usize] as usize]; if w.ops[o as usize].closed { v.push((o, if same { 1 } else { -1 })); } } } v
    };
    let mut adj: Vec<Vec<(u32, u32, bool)>> = vec![vec![]; nc as usize]; let mut last = (NONE, NONE, NONE); let mut seen: Set<(u32, u32, u32)> = Set::default();
    for f in 0..nf as u32 {
        if a.hidden[f as usize] { continue; }
        let (x, y) = (cell[f as usize * 2], cell[f as usize * 2 + 1]); let o = w.tri_op[a.frag_tri[f as usize] as usize]; let key = (x, y, o); let special = !a.twins.is_empty() && a.twins.contains_key(&f);
        if !special { if key == last || !seen.insert(key) { last = key; continue; } last = key; }
        adj[x as usize].push((y, f, true)); adj[y as usize].push((x, f, false));
    }
    let mut cc = Uf::new(nc as usize); for (i, l) in adj.iter().enumerate() { for x in l { cc.join(i as u32, x.0); } }
    crate::lap("adjacency");
    // Winding numbers relative to one cell of each connected piece...
    let nodes = |f: usize| -> SmallVec<[u32; 8]> { let s = a.frag_he[f]; let mut l = SmallVec::new(); let mut h = s; loop { l.push(a.he_node[h as usize]); h = a.he_next[h as usize]; if h == s { break; } } l };
    let mut wind: Vec<Option<Wind>> = vec![None; nc as usize]; let mut st: Vec<u32> = vec![];
    let mut run = |s: u32, v: Wind, wind: &mut Vec<Option<Wind>>| {
        if wind[s as usize].is_some() { return; } wind[s as usize] = Some(v); st.push(s);
        while let Some(x) = st.pop() { let base = wind[x as usize].clone().unwrap_or_default(); for &(y, f, back) in &adj[x as usize] { if wind[y as usize].is_none() { let mut v = base.clone(); for (o, d) in step(f) { bump(&mut v, o, if back { d } else { -d }); } wind[y as usize] = Some(v); st.push(y); } } }
    };
    for c in 0..nc { run(c, Wind::new(), &mut wind); }
    let mut wind: Vec<Wind> = wind.into_iter().map(|w| w.unwrap_or_default()).collect();
    crate::lap("walk");
    // ...then the true ones at its five largest flat pieces, by solid angle; the majority settles the offset. Large pieces make this immune to folds
    // the size of a rounding error, which an exact test at some extreme vertex would obey.
    let size: Vec<f32> = (0..nf).into_par_iter().with_min_len(4096).map(|f| {
        if a.hidden[f] { return -1.0; }
        if f < n0 { let [p, q, r] = w.tris[a.frag_tri[f] as usize].map(|n| a.pts.ip[n as usize]); let (d, e) = (sub(q, p).map(|x| x as f64), sub(r, p).map(|x| x as f64)); return (DVec3::from(d).cross(DVec3::from(e)).length() * (1u64 << SUB) as f64 * (1u64 << SUB) as f64) as f32; }
        let l = nodes(f); if l.len() != (a.frag_he[f + 1] - a.frag_he[f]) as usize { return -0.5; }
        let k = |n: u32| { let k = a.pts.get(n).keys(); DVec3::new(k[0] as f64, k[1] as f64, k[2] as f64) }; let o = k(l[0]); let mut p = DVec3::ZERO; let mut n = DVec3::ZERO; for &x in &l[1..] { let q = k(x) - o; n += p.cross(q); p = q; } n.length() as f32
    }).collect();
    let mut top: Map<u32, SmallVec<[(f32, u32); 5]>> = Map::default(); let mut lc = (NONE, -1.0f32);
    for f in 0..nf { if size[f] < 0.0 && size[f] != -0.5 { continue; } let r = cc.root(cell[f * 2]); if r == lc.0 && size[f] <= lc.1 { continue; } let l = top.entry(r).or_default(); if l.len() == 5 { l.pop(); } let i = l.partition_point(|x| x.0 >= size[f]); l.insert(i, (size[f], f as u32)); lc = (r, if l.len() == 5 { l[4].0 } else { -1.0 }); }
    crate::lap("sizes");
    let shift: Map<u32, Wind> = top.into_par_iter().map(|(r, l)| {
        let mut got: Vec<(Wind, u32)> = vec![];
        for (_, f) in l { let mut v = at_front(&cx, f, &nodes(f as usize)); for &(o, d) in &wind[cell[f as usize * 2] as usize] { bump(&mut v, o, -d); } match got.iter_mut().find(|g| g.0 == v) { Some(g) => g.1 += 1, None => got.push((v, 1)) } if got.iter().any(|g| g.1 == 2) { break; } }
        let m = got.iter().map(|g| g.1).max().unwrap_or(0); (r, got.into_iter().find(|g| g.1 == m).map(|g| g.0).unwrap_or_default())
    }).collect();
    for c in 0..nc { if let Some(s) = shift.get(&cc.root(c)) { for &(o, d) in s { bump(&mut wind[c as usize], o, d); } } }
    crate::lap("solid angles");
    // Exact arrangements are consistent; a contradiction means that a closed operand crosses itself somewhere that was not resolved.
    let sound = (0..nf as u32).into_par_iter().with_min_len(4096).all(|f| {
        if a.hidden[f as usize] { return true; } let (x, y) = (&wind[cell[f as usize * 2] as usize], &wind[cell[f as usize * 2 + 1] as usize]);
        let mut v = x.clone(); for (o, d) in step(f) { bump(&mut v, o, d); } v == *y
    });
    let nops = w.ops.len(); let inside = |v: &Wind| match op { BoolOp::Union => !v.is_empty(), BoolOp::Intersect => v.len() == nops, BoolOp::Difference => v.len() == 1 && v[0].0 == 0 };
    if w.ops.iter().all(|o| o.closed) {
        let ins: Vec<bool> = wind.iter().map(inside).collect();
        let keep = (0..nf).into_par_iter().with_min_len(8192).map(|f| if a.hidden[f] { 0 } else { match (ins[cell[f * 2] as usize], ins[cell[f * 2 + 1] as usize]) { (false, true) => 1, (true, false) => 2, _ => 0 } }).collect();
        return Kept { keep, sound };
    }
    Kept { keep: open_labels(&cx, &us, &cell, &wind, op, contact), sound }
}

/// Winding numbers of the closed operands just in front of piece `f`, at the middle of it.
fn at_front(cx: &Ctx, f: u32, l: &[u32]) -> Wind {
    let (w, a) = (cx.w, cx.a); let pos = |n: u32| { let k = a.pts.get(n).keys(); DVec3::new(k[0] as f64, k[1] as f64, k[2] as f64) / (1u64 << SUB) as f64 };
    let (u, v) = cx.plane(a.frag_tri[f as usize]).uv(); let q: Vec<[i64; 2]> = l.iter().map(|&n| { let k = a.pts.get(n).keys(); [k[u], k[v]] }).collect();
    let mut p = (-1.0, DVec3::ZERO); for t in crate::tri::ear_clip(&q).0 { let t = t.map(|i| pos(l[i as usize])); let s = (t[1] - t[0]).cross(t[2] - t[0]).length(); if s > p.0 { p = (s, (t[0] + t[1] + t[2]) / 3.0); } }
    let p = p.1; let mut own: SmallVec<[(u32, bool); 3]> = SmallVec::new(); own.push((a.frag_tri[f as usize], true)); if let Some(l) = a.twins.get(&f) { own.extend(l.iter().map(|&(g, s)| (a.frag_tri[g as usize], s))); }
    let mut sum: Vec<(u32, f64)> = vec![]; let mut add = |o: u32, x: f64| match sum.last_mut() { Some(l) if l.0 == o => l.1 += x, _ => sum.push((o, x)) };
    for part in &w.parts {
        // A closed surface winds round nothing outside its box. Being on it counts one half.
        if !w.ops[part.op as usize].closed || (0..3).any(|i| { let (lo, hi) = (part.bb.lo[i] as f64 * w.scale, part.bb.hi[i] as f64 * w.scale); let e = (lo.abs() + hi.abs()) * 1e-6 + 2.0; p[i] < lo - e || p[i] > hi + e }) { continue; }
        let one = |t: u32| if w.dead[t as usize] || own.iter().any(|x| x.0 == t) { 0.0 } else { solid_angle(w.tris[t as usize].map(|n| { let v = a.pts.ip[n as usize]; DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64) - p })) };
        add(part.op, match &part.tris { PartTris::Range(a, b) => { let c: Vec<f64> = (*a..*b).into_par_iter().step_by(2048).map(|s| (s..(s + 2048).min(*b)).map(one).sum()).collect(); c.iter().sum() } PartTris::List(l) => l.iter().map(|&t| one(t)).sum() });
    }
    let mut out = Wind::new();
    for (o, mut x) in sum { x /= 2.0 * std::f64::consts::TAU; for &(t, same) in &own { if w.tri_op[t as usize] == o { x += if same { -0.5 } else { 0.5 }; } } let k = x.round() as i32; if k != 0 { bump(&mut out, o, k); } }
    out
}
/// Signed solid angle of a triangle seen from the origin, positive from behind.
fn solid_angle([x, y, z]: [DVec3; 3]) -> f64 { let (l, m, n) = (x.length(), y.length(), z.length()); 2.0 * x.dot(y.cross(z)).atan2(l * m * n + x.dot(y) * n + y.dot(z) * l + z.dot(x) * m) }

/// Labels when some operand is open. Its own surface has the inside behind it. Elsewhere, a patch cut by it is on the side where it touches it;
/// otherwise the generalized winding number decides. Patches that would be added for being inside need the winding number to agree.
fn open_labels(cx: &Ctx, us: &Uses, cell: &[u32], wind: &[Wind], op: BoolOp, contact: bool) -> Vec<u8> {
    let (w, a) = (cx.w, cx.a); let nf = a.frag_tri.len(); let opened: Vec<u32> = (0..w.ops.len() as u32).filter(|&o| !w.ops[o as usize].closed).collect();
    let mut uf = Uf::new(nf);
    for (e, u) in us.two.iter().enumerate() { if u[1] != NONE && !us.more.contains_key(&(e as u32)) { let (f, g) = (cx.frag(u[0]), cx.frag(u[1])); if w.tri_op[a.frag_tri[f as usize] as usize] == w.tri_op[a.frag_tri[g as usize] as usize] { uf.join(f, g); } } }
    let pos = |n: u32| { let k = a.pts.get(n).keys(); DVec3::new(k[0] as f64, k[1] as f64, k[2] as f64) / (1u64 << SUB) as f64 };
    // Votes: at an edge where the open surface passes, which side of it is the patch on?
    let mut votes: Map<(u32, u32), f64> = Map::default();
    for (e, l) in &us.more {
        let [x, y] = a.edge_nodes[*e as usize]; let len = pos(x).distance(pos(y)); let n = l.len();
        for &o in &opened {
            let mine: Vec<usize> = (0..n).filter(|&i| w.tri_op[a.frag_tri[cx.frag(l[i]) as usize] as usize] == o).collect(); if mine.len() < 2 { continue; }
            for i in 0..n {
                if mine.contains(&i) { continue; }
                // The open surface's sides next to this piece, both ways round.
                let after = (1..n).map(|k| (i + k) % n).find(|j| mine.contains(j)).map(|j| cx.cw(l[j]) & 1); let before = (1..n).map(|k| (i + n - k) % n).find(|j| mine.contains(j)).map(|j| cx.ccw(l[j]) & 1);
                if let (Some(p), Some(q)) = (after, before) { if p == q { *votes.entry((uf.root(cx.frag(l[i])), o)).or_default() += if p == 1 { len } else { -len }; } }
            }
        }
    }
    // One interior point a patch, from its largest piece.
    let mut rep: Map<u32, (f64, DVec3)> = Map::default();
    for f in 0..nf as u32 {
        if a.hidden[f as usize] { continue; } let r = uf.root(f); let (s, e) = (a.frag_he[f as usize] as usize, a.frag_he[f as usize + 1] as usize);
        let mut l = vec![]; let mut h = s; loop { l.push(a.he_node[h]); h = a.he_next[h] as usize; if h == s { break; } } let _ = e;
        let pl = cx.plane(a.frag_tri[f as usize]); let (u, v) = pl.uv(); let q: Vec<[i64; 2]> = l.iter().map(|&n| { let k = a.pts.get(n).keys(); [k[u], k[v]] }).collect();
        for t in crate::tri::ear_clip(&q).0 { let p = t.map(|i| pos(l[i as usize])); let ar = (p[1] - p[0]).cross(p[2] - p[0]).length(); let x = rep.entry(r).or_insert((-1.0, DVec3::ZERO)); if ar > x.0 { *x = (ar, (p[0] + p[1] + p[2]) / 3.0); } }
    }
    let mut reps: Vec<(u32, DVec3)> = rep.into_iter().map(|(r, x)| (r, x.1)).collect(); reps.sort_unstable_by_key(|x| x.0);
    let gwn: Map<(u32, u32), f64> = reps.par_iter().flat_map_iter(|&(r, p)| opened.iter().map(move |&o| ((r, o), p))).map(|((r, o), p)| {
        let s: f64 = w.op_tris(o as usize).filter(|&t| !w.dead[t]).map(|t| { solid_angle(w.tris[t].map(|n| { let v = a.pts.ip[n as usize]; DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64) - p })) }).sum();
        ((r, o), s / (2.0 * std::f64::consts::TAU))
    }).collect();
    let roots: Vec<u32> = (0..nf as u32).map(|f| uf.root(f)).collect(); let nops = w.ops.len() as u32;
    (0..nf as u32).into_par_iter().with_min_len(256).map(|f| {
        if a.hidden[f as usize] { return 0; }
        let own = w.tri_op[a.frag_tri[f as usize] as usize]; let mut mem: SmallVec<[(u32, bool); 3]> = SmallVec::new(); mem.push((own, true)); if let Some(l) = a.twins.get(&f) { for &(g, s) in l { mem.push((w.tri_op[a.frag_tri[g as usize] as usize], s)); } }
        let r = roots[f as usize]; let inside = |o: u32, back: bool| -> bool {
            if w.ops[o as usize].closed { return wind[cell[f as usize * 2 + back as usize] as usize].iter().any(|x| x.0 == o); }
            if let Some(m) = mem.iter().find(|m| m.0 == o) { return m.1 == back; }
            let sure = gwn.get(&(r, o)).is_some_and(|g| g.abs() > 0.5); let near = if !contact { None } else { votes.get(&(r, o)).map(|v| *v > 0.0) };
            // Added only when inside: be sure. Removed when inside: contact is enough.
            let strict = match op { BoolOp::Union => false, BoolOp::Intersect => true, BoolOp::Difference => o == 0 }; if strict { sure } else { near.unwrap_or(sure) }
        };
        let side = |back: bool| match op { BoolOp::Union => (0..nops).any(|o| inside(o, back)), BoolOp::Intersect => (0..nops).all(|o| inside(o, back)), BoolOp::Difference => inside(0, back) && (1..nops).all(|o| !inside(o, back)) };
        match (side(false), side(true)) { (false, true) => 1, (true, false) => 2, _ => 0 }
    }).collect()
}
