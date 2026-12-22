//! The exact arrangement: where triangles meet, how each is subdivided, and which pieces share which edges.
use crate::{bvh::*, geom::*, hash::*, world::*};
use rayon::prelude::*;
use std::cmp::Ordering::*;
use xen_core::SmallVec;

/// A point an operation found: an input node, or a new exact point still to be numbered.
enum Pr { Node(u32), New(Pt) }

#[derive(Default)]
struct PairOut { t: u32, s: u32, pts: SmallVec<[Pr; 2]>, /// (edge, index into pts): the point lies on the edge.
    regs: SmallVec<[(u32, u8); 4]>, links: SmallVec<[(u32, u32); 1]>, /// A new segment, unless it runs along an edge of t and/or s.
    seg: Option<([u8; 2], Option<u32>, Option<u32>)>, /// (triangle, edge lying in it, ends).
    clips: SmallVec<[(u32, u32, [u8; 2]); 0]>, coplanar: bool }

pub struct Pts { pub ip: Vec<V3>, pub np: Vec<Pt>, at: Weld, new: Map<V3, SmallVec<[u32; 1]>> }
impl Pts {
    #[inline] pub fn get(&self, n: u32) -> P<'_> { if (n as usize) < self.ip.len() { P::O(self.ip[n as usize]) } else { P::N(&self.np[n as usize - self.ip.len()]) } }
    pub fn is_new(&self, n: u32) -> bool { n as usize >= self.ip.len() }
    fn intern(&mut self, p: Pr) -> u32 {
        let p = match p { Pr::Node(n) => return n, Pr::New(p) => p };
        if p.key.iter().all(|k| k & ((1 << SUB) - 1) == 0) { if let Some(n) = self.at.get(&self.ip, &p.key.map(|k| k >> SUB)) { if cmp_lex(&P::O(self.ip[n as usize]), &P::N(&p)) == Equal { return n; } } }
        let l = self.new.entry(p.key).or_default();
        for &n in l.iter() { if self.np[n as usize - self.ip.len()].same(&p) { return n; } }
        let n = (self.ip.len() + self.np.len()) as u32; l.push(n); self.np.push(p); n
    }
}

/// Subdivided triangles and their pieces. An untouched triangle is one piece.
pub struct Arrangement {
    pub pts: Pts, pub frag_tri: Vec<u32>, /// Half-edge range of each piece (len + 1).
    pub frag_he: Vec<u32>, pub he_node: Vec<u32>, pub he_edge: Vec<u32>, pub he_next: Vec<u32>, pub touched: Vec<bool>, pub planes: Vec<Plane>, pub plane_of: Vec<u32>,
    /// For edge ids: the input edge it is (part of), or NONE for cuts and diagonals.
    pub edge_src: Vec<u32>, pub edge_nodes: Vec<[u32; 2]>, /// Further merging of edge ids; empty when there is none.
    pub same: Vec<u32>,
    /// Pieces lying exactly on another: representative -> (piece, faces the same way).
    pub twins: Map<u32, SmallVec<[(u32, bool); 2]>>, pub hidden: Vec<bool>,
}

fn new_lpi(ip: &[V3], a: u32, b: u32, p: &Plane) -> Pr { let (a, b) = if a < b { (a, b) } else { (b, a) }; Pr::New(Pt::line_plane(ip[a as usize], ip[b as usize], p)) }
fn pref<'a>(ip: &[V3], p: &'a Pr) -> P<'a> { match p { Pr::Node(n) => P::O(ip[*n as usize]), Pr::New(p) => P::N(p) } }

fn intersect(w: &World, t: u32, s: u32) -> Option<PairOut> {
    let ip = &w.ip; let (tv, sv) = (w.tris[t as usize], w.tris[s as usize]); let (te, se) = (w.te[t as usize], w.te[s as usize]);
    let (tp, sp) = (tv.map(|n| ip[n as usize]), sv.map(|n| ip[n as usize]));
    let ps = Plane::new(sp[0], sp[1], sp[2]); let a = tp.map(|p| ps.side(p)); if a == [1; 3] || a == [-1; 3] { return None; }
    let pt = Plane::new(tp[0], tp[1], tp[2]); let b = sp.map(|p| pt.side(p)); if b == [1; 3] || b == [-1; 3] { return None; }
    if a == [0; 3] { return coplanar(w, t, s, &pt); }
    // Along the common line, by its largest component.
    let (n, m) = (pt.nf, ps.nf); let l = [n[1] * m[2] - n[2] * m[1], n[2] * m[0] - n[0] * m[2], n[0] * m[1] - n[1] * m[0]].map(f64::abs); let k = if l[0] >= l[1] && l[0] >= l[2] { 0 } else if l[1] >= l[2] { 1 } else { 2 };
    let clear = l[k] > 1e-9 * n.iter().fold(0.0f64, |m, x| m.max(x.abs())) * m.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    // Where each triangle crosses the other's plane: up to two points, each a vertex or on an edge, with its place and how far that can be off; and the edge if it is a whole one.
    let cut = |p: [V3; 3], e: [u32; 3], g: [i32; 3], q: &Plane| -> (SmallVec<[End; 2]>, Option<u32>) {
        let mut o: SmallVec<[End; 2]> = SmallVec::new(); let mut along = None; let h = p.map(|x| { let d = sub(x, q.p0); q.nf[0] * d[0] as f64 + q.nf[1] * d[1] as f64 + q.nf[2] * d[2] as f64 });
        let big = q.nf.iter().fold(0.0f64, |m, x| m.max(x.abs())) * (1u64 << BITS) as f64;
        for i in 0..3 { let j = (i + 1) % 3; if g[i] == 0 { o.push(End { i: i as u8, edge: NONE, at: p[i][k] as f64, err: 0.0 }); if g[j] == 0 { along = Some(e[i]); } } else if g[i] * g[j] < 0 {
            let (d, t) = (h[i] - h[j], (p[j][k] - p[i][k]) as f64); o.push(End { i: i as u8, edge: e[i], at: p[i][k] as f64 + t * (h[i] / d), err: if clear { 1.0 + t.abs() * (1e-14 * big / d.abs() + 1e-15) } else { f64::INFINITY } });
        } }
        (o, along)
    };
    let (tc, ta) = cut(tp, te, a, &ps); if tc.len() < 2 { return None; } let (sc, sa) = cut(sp, se, b, &pt); if sc.len() < 2 { return None; }
    let point = |e: &End, of_t: bool| -> Pr { let v = if of_t { tv } else { sv }; let i = e.i as usize; if e.edge == NONE { Pr::Node(v[i]) } else { new_lpi(ip, v[i], v[(i + 1) % 3], if of_t { &ps } else { &pt }) } };
    // Exact points are only made when floating point cannot tell the order. Without a clear direction the order is lexicographic, which any line allows.
    let order = |x: &End, y: &End, xt: bool, yt: bool| -> std::cmp::Ordering {
        if clear && (x.at - y.at).abs() > x.err + y.err { return x.at.total_cmp(&y.at); } let (p, q) = (point(x, xt), point(y, yt)); let (p, q) = (pref(ip, &p), pref(ip, &q)); if clear { cmp_axis(&p, &q, k) } else { cmp_lex(&p, &q) }
    };
    let (t0, t1) = if order(&tc[0], &tc[1], true, true) == Greater { (tc[1], tc[0]) } else { (tc[0], tc[1]) }; let (s0, s1) = if order(&sc[0], &sc[1], false, false) == Greater { (sc[1], sc[0]) } else { (sc[0], sc[1]) };
    if order(&t1, &s0, true, false) != Greater || order(&s1, &t0, false, true) != Greater { return None; }
    let mut out = PairOut { t, s, ..Default::default() };
    // Latest start and earliest end.
    let mut pick = |x: End, y: End, later: std::cmp::Ordering| {
        let o = order(&x, &y, true, false); let k = out.pts.len() as u8; let mut reg = |e: u32| if e != NONE { out.regs.push((e, k)); };
        if o == Equal { reg(x.edge); reg(y.edge); out.pts.push(point(if x.edge == NONE { &x } else { &y }, x.edge == NONE)); }
        else if o == later { reg(x.edge); if let Some(e) = sa { reg(e); } out.pts.push(point(&x, true)); } else { reg(y.edge); if let Some(e) = ta { reg(e); } out.pts.push(point(&y, false)); }
    };
    pick(t0, s0, Greater); pick(t1, s1, Less);
    if let (Some(x), Some(y)) = (ta, sa) { if x != y { out.links.push((x, y)); } }
    out.seg = Some(([0, 1], ta, sa)); Some(out)
}
/// An end of a triangle's stretch of the line it shares with another's plane: vertex i, or the crossing of edge i.
#[derive(Clone, Copy)]
struct End { i: u8, edge: u32, at: f64, err: f64 }

fn coplanar(w: &World, t: u32, s: u32, plane: &Plane) -> Option<PairOut> {
    let ip = &w.ip; let k = plane.axis(); let uv = plane.uv(); let mut out = PairOut { t, s, ..Default::default() };
    for (host, guest) in [(t, s), (s, t)] {
        let mut h = w.tris[host as usize]; let mut he = w.te[host as usize]; let (g, ge) = (w.tris[guest as usize], w.te[guest as usize]); let o = |n: u32| P::O(ip[n as usize]);
        if orient(&o(h[0]), &o(h[1]), &o(h[2]), uv) < 0 { h.swap(1, 2); he.swap(0, 2); }
        'edge: for i in 0..3 {
            let (a, b) = (g[i], g[(i + 1) % 3]); let e = ge[i]; let mut lo = (Pr::Node(a), SmallVec::<[u32; 3]>::new()); let mut hi = (Pr::Node(b), SmallVec::<[u32; 3]>::new());
            let fwd = cmp_lex(&o(a), &o(b)) == Less; let before = |x: &Pr, y: &Pr| { let c = cmp_lex(&pref(ip, x), &pref(ip, y)); if fwd { c } else { c.reverse() } };
            let mut on = None;
            for j in 0..3 {
                let (c, d) = (h[j], h[(j + 1) % 3]); let (sa, sb) = (orient(&o(c), &o(d), &o(a), uv), orient(&o(c), &o(d), &o(b), uv));
                if (sa <= 0 && sb < 0) || (sa < 0 && sb <= 0) { continue 'edge; }
                if sa == 0 && sb == 0 { on = Some(he[j]); continue; }
                if sa > 0 && sb > 0 { continue; }
                let p = if sa == 0 { Pr::Node(a) } else if sb == 0 { Pr::Node(b) } else { new_lpi(ip, a, b, &Plane::along(ip[c as usize], ip[d as usize], k)) };
                // The line enters where a is outside or on; with a on the edge and b inside, a is where it enters.
                let end = if sa < sb { &mut lo } else { &mut hi };
                match before(&p, &end.0) { Equal => { if matches!(p, Pr::Node(_)) { end.0 = p; } end.1.push(he[j]); } c => if (c == Greater) == (sa < sb) { *end = (p, SmallVec::from_slice(&[he[j]])); } }
            }
            if before(&lo.0, &hi.0) != Less { continue; }
            let p0 = out.pts.len() as u8;
            for (x, r) in [lo, hi] { let k = out.pts.len() as u8; out.regs.push((e, k)); for y in r { out.regs.push((y, k)); } if let Some(y) = on { out.regs.push((y, k)); } out.pts.push(x); }
            match on { Some(y) => if y != e { out.links.push((e, y)); }, None => { out.clips.push((host, e, [p0, p0 + 1])); } }
            out.coplanar = true;
        }
    }
    if out.pts.is_empty() { None } else { Some(out) }
}

/// Candidate triangle pairs. Parts of one closed operand are tested against each other too: joined tools often overlap.
fn candidates(w: &World, self_isect: bool) -> Vec<(u32, u32)> {
    let mut ord: Vec<u32> = (0..w.parts.len() as u32).collect(); ord.sort_by(|&a, &b| w.parts[a as usize].bb.lo[0].total_cmp(&w.parts[b as usize].bb.lo[0]).then(a.cmp(&b)));
    let mut pp = vec![]; let mut live: Vec<u32> = vec![];
    for &i in &ord {
        let p = &w.parts[i as usize]; live.retain(|&j| w.parts[j as usize].bb.hi[0] >= p.bb.lo[0]);
        for &j in &live { let q = &w.parts[j as usize]; if p.bb.hit(&q.bb) && (p.op != q.op || self_isect || w.ops[p.op as usize].closed) { pp.push((i.min(j), i.max(j))); } }
        live.push(i);
    }
    pp.sort_unstable();
    let mut zone = vec![Bb::EMPTY; w.parts.len()]; for &(a, b) in &pp { let (x, y) = (w.parts[a as usize].bb, w.parts[b as usize].bb); zone[a as usize].grow(&y); zone[b as usize].grow(&x); }
    let trees: Vec<Option<Bvh>> = w.parts.par_iter().zip(&zone).map(|(p, z)| {
        if *z == Bb::EMPTY && !self_isect { return None; }
        let f = |t: u32| { if w.dead[t as usize] { return None; } let b = w.tri_bb(t); (self_isect || b.hit(z)).then_some((b, t)) };
        let v: Vec<(Bb, u32)> = match &p.tris { PartTris::Range(a, b) if b - a > 4096 => (*a..*b).into_par_iter().with_min_len(2048).filter_map(f).collect(), _ => p.to_vec().into_iter().filter_map(f).collect() };
        Some(Bvh::new(v))
    }).collect();
    let mut out: Vec<Vec<(u32, u32)>> = pp.par_iter().map(|&(a, b)| { let mut v = vec![]; if let (Some(x), Some(y)) = (&trees[a as usize], &trees[b as usize]) { x.pairs(y, &mut v); } v }).collect();
    if self_isect { out.extend(trees.par_iter().flatten().map(|t| { let mut v = vec![]; t.self_pairs(&mut v); v }).collect::<Vec<_>>()); }
    out.concat()
}

struct Segs { /// Input edges first (by id), then cuts: end nodes.
    ends: Vec<[u32; 2]>, /// The two triangles of each cut.
    cut: Vec<[u32; 2]>, ne: usize }
#[derive(Clone, Copy)]
struct Con { seg: u32, p: u32, q: u32 }
type Cons = SmallVec<[Con; 2]>;

/// Crossings, touches and overlaps among the segments inside one triangle.
#[derive(Default)]
struct Cross { regs: Vec<(u32, Pr)>, both: Vec<(u32, u32, Pr)>, links: Vec<(u32, u32)> }
fn crossings(pts: &Pts, sg: &Segs, t: u32, plane: &Plane, con: &[Con], planes: &dyn Fn(u32) -> Plane) -> Cross {
    let mut out = Cross::default(); if con.len() < 2 { return out; }
    let uv = plane.uv(); let ax = plane.axis();
    let mut bx: SmallVec<[([i64; 4], u32); 4]> = con.iter().enumerate().map(|(i, c)| { let (p, q) = (pts.get(c.p), pts.get(c.q)); let (a, b, c, d) = (p.key(uv.0), q.key(uv.0), p.key(uv.1), q.key(uv.1)); ([a.min(b), a.max(b) + 1, c.min(d), c.max(d) + 1], i as u32) }).collect();
    bx.sort_unstable_by_key(|b| (b.0[0], b.1)); let bx = &bx[..];
    for (k, &(bi, i)) in bx.iter().enumerate() {
        for &(bj, j) in &bx[k + 1..] {
            if bj[0] > bi[1] { break; } if bj[2] > bi[3] || bi[2] > bj[3] { continue; }
            let (x, y) = if i < j { (con[i as usize], con[j as usize]) } else { (con[j as usize], con[i as usize]) }; if x.seg == y.seg { continue; }
            let (a, b, c, d) = (pts.get(x.p), pts.get(x.q), pts.get(y.p), pts.get(y.q));
            // Cuts by two triangles of one plane are on one line, as where a cutter's face is two triangles.
            let line = || { let f = |s: u32| if (s as usize) < sg.ne { None } else { let [p, q] = sg.cut[s as usize - sg.ne]; Some(planes(if p == t { q } else { p })) }; let (Some(p), Some(q)) = (f(x.seg), f(y.seg)) else { return false }; [0, 1, 2].iter().all(|&i| cross_sign(p.n[i], p.n[(i + 1) % 3], q.n[i], q.n[(i + 1) % 3]) == 0) && p.eval(q.p0) == 0 };
            let o = |i: u32, j: u32, k: u32, p: &P, q: &P, r: &P| if k == i || k == j { 0 } else { orient_or(p, q, r, uv, line) };
            let (o1, o2) = (o(x.p, x.q, y.p, &a, &b, &c), o(x.p, x.q, y.q, &a, &b, &d)); if o1 * o2 > 0 { continue; }
            let (o3, o4) = (o(y.p, y.q, x.p, &c, &d, &a), o(y.p, y.q, x.q, &c, &d, &b));
            if o1 == 0 && o2 == 0 {
                let inside = |p: &P, a: &P, b: &P| { let (u, v) = (cmp_lex(a, p), cmp_lex(p, b)); u == v && u != Equal };
                let shared = [(y.p, x.seg, inside(&c, &a, &b)), (y.q, x.seg, inside(&d, &a, &b)), (x.p, y.seg, inside(&a, &c, &d)), (x.q, y.seg, inside(&b, &c, &d))];
                let same = pair(x.p, x.q) == pair(y.p, y.q);
                if same || shared.iter().any(|s| s.2) { out.links.push((x.seg, y.seg)); for (n, s, k) in shared { if k { out.regs.push((s, Pr::Node(n))); } } }
                continue;
            }
            if o3 * o4 > 0 { continue; }
            if o1 * o2 < 0 && o3 * o4 < 0 {
                // An input edge in here lies in the triangle's plane; a cut lies in the other triangle's.
                let other = |s: u32| { let [p, q] = sg.cut[s as usize - sg.ne]; planes(if p == t { q } else { p }) }; let edge = |s: u32| (s as usize) < sg.ne;
                let lp = |e: u32, p: &Plane| { let [a, b] = sg.ends[e as usize]; Pt::line_plane(pts.ip[a.min(b) as usize], pts.ip[a.max(b) as usize], p) };
                let p = match (edge(x.seg), edge(y.seg)) {
                    (true, true) => { let [c, d] = sg.ends[y.seg as usize]; lp(x.seg, &Plane::along(pts.ip[c as usize], pts.ip[d as usize], ax)) }
                    (true, false) => lp(x.seg, &other(y.seg)), (false, true) => lp(y.seg, &other(x.seg)), (false, false) => Pt::three_planes([plane, &other(x.seg), &other(y.seg)]),
                };
                out.both.push((x.seg, y.seg, Pr::New(p)));
            } else if o3 * o4 < 0 { out.regs.push((x.seg, Pr::Node(if o1 == 0 { y.p } else { y.q }))); }
            else if o1 * o2 < 0 { out.regs.push((y.seg, Pr::Node(if o3 == 0 { x.p } else { x.q }))); }
        }
    }
    out
}

/// Pieces of many triangles, end to end.
#[derive(Default)]
struct Flat { nodes: Vec<u32>, /// End of each loop in `nodes`.
    loops: Vec<u32>, /// (Index of the triangle among the touched ones, end of its loops); the first loop is the outline, the rest are holes.
    frags: Vec<(u32, u32)> }
impl Flat { fn end_loop(&mut self) { self.loops.push(self.nodes.len() as u32); } fn end_frag(&mut self, t: u32) { self.frags.push((t, self.loops.len() as u32)); } }
#[derive(Default)]
struct Scratch { id: Map<u32, u32>, nodes: Vec<u32>, ed: Vec<[u32; 2]>, at: Vec<u32>, out: Vec<u32>, next: Vec<u32>, seen: Vec<bool>, lp: Vec<u32>, ends: Vec<(u32, bool)>, edges: Vec<(u32, u32)>, rim: Vec<u32> }

/// Faces of the planar graph inside one triangle: each piece as its outline and holes, nodes in order with the piece on the left.
fn trace(pts: &Pts, tri: [u32; 3], uv: (usize, usize), s: &mut Scratch, t: u32, res: &mut Flat) {
    let Scratch { id, nodes, ed, at, out, next, seen, lp, ends, edges, .. } = s; id.clear(); nodes.clear(); ed.clear(); let big = edges.len() > 24;
    let mut loc = |n: u32| if big { *id.entry(n).or_insert_with(|| { nodes.push(n); nodes.len() as u32 - 1 }) } else { nodes.iter().position(|&x| x == n).unwrap_or_else(|| { nodes.push(n); nodes.len() - 1 }) as u32 };
    for e in edges.iter() { let e = [loc(e.0), loc(e.1)]; ed.push(e); } let corner = loc(tri[0]); let nh = ed.len() * 2;
    let head = |h: u32| ed[h as usize / 2][1 - (h & 1) as usize]; let tail = |h: u32| ed[h as usize / 2][(h & 1) as usize];
    // Half-edges leaving each node, counter-clockwise.
    at.clear(); at.resize(nodes.len() + 1, 0); for h in 0..nh as u32 { at[tail(h) as usize + 1] += 1; } for i in 0..nodes.len() { at[i + 1] += at[i]; }
    out.clear(); out.resize(nh, 0); for h in 0..nh as u32 { let n = tail(h) as usize; out[at[n] as usize] = h; at[n] += 1; } for i in (1..=nodes.len()).rev() { at[i] = at[i - 1]; } at[0] = 0;
    let p = |n: u32| pts.get(nodes[n as usize]); next.clear(); next.resize(nh, 0);
    for n in 0..nodes.len() {
        let l = &mut out[at[n] as usize..at[n + 1] as usize];
        if l.len() > 2 {
            let o = p(n as u32); let mut k: SmallVec<[(bool, u32); 8]> = l.iter().map(|&h| { let x = p(head(h)); let v = cmp_axis(&x, &o, uv.1); (v == Less || (v == Equal && cmp_axis(&x, &o, uv.0) == Less), h) }).collect();
            k.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| 0.cmp(&orient(&o, &p(head(a.1)), &p(head(b.1)), uv))));
            for (x, y) in l.iter_mut().zip(k) { *x = y.1; }
        }
        for i in 0..l.len() { next[(l[i] ^ 1) as usize] = l[(i + l.len() - 1) % l.len()]; }
    }
    seen.clear(); seen.resize(nh, false); lp.clear(); ends.clear(); let mut good_ones = 0;
    for h0 in 0..nh as u32 {
        if seen[h0 as usize] { continue; }
        let s = lp.len(); let mut h = h0; while !seen[h as usize] { seen[h as usize] = true; lp.push(tail(h)); h = next[h as usize]; } let l = &lp[s..];
        // The loop is an outline unless, at its lowest node in u, it goes round the outside.
        let lt = |a: u32, b: u32| cmp_axis(&p(a), &p(b), uv.0).then_with(|| cmp_axis(&p(a), &p(b), uv.1)) == Less;
        let m = l.iter().copied().reduce(|a, b| if b != a && lt(b, a) { b } else { a }).unwrap_or(0); let n = l.len();
        let good = (0..n).filter(|&i| l[i] == m).all(|i| { let (a, b) = (l[(i + n - 1) % n], l[(i + 1) % n]); a != b && orient(&p(m), &p(b), &p(a), uv) > 0 });
        good_ones += good as usize; ends.push((lp.len() as u32, good));
    }
    let span = |i: usize| (if i == 0 { 0 } else { ends[i - 1].0 as usize })..ends[i].0 as usize;
    // Loops in the holes of others: (loop, the outline it lies in).
    let mut holes: Vec<(u32, u32)> = vec![];
    if ends.len() - good_ones > 1 {
        let mut uf = Uf::new(nodes.len()); for e in ed.iter() { uf.join(e[0], e[1]); } let root = uf.root(corner);
        let outer: Vec<(u32, [i64; 4], f64, u32)> = (0..ends.len()).filter(|&i| ends[i].1).map(|i| {
            let l = &lp[span(i)]; let k = |n: u32| { let q = p(n); (q.key(uv.0), q.key(uv.1)) }; let mut b = [i64::MAX, i64::MIN, i64::MAX, i64::MIN]; let mut a = 0.0; let o = k(l[0]);
            for i in 0..l.len() { let (x, y) = (k(l[i]), k(l[(i + 1) % l.len()])); b = [b[0].min(x.0), b[1].max(x.0), b[2].min(x.1), b[3].max(x.1)]; a += (x.0 - o.0) as f64 * (y.1 - o.1) as f64 - (y.0 - o.0) as f64 * (x.1 - o.1) as f64; }
            (i as u32, b, a, uf.root(l[0]))
        }).collect();
        // What lies in no other loop lies in the piece along the triangle's rim, when there is only one.
        let rim: SmallVec<[u32; 2]> = outer.iter().filter(|o| o.3 == root).map(|o| o.0).take(2).collect(); let rim = if rim.len() == 1 { Some(rim[0]) } else { None };
        for i in (0..ends.len()).filter(|&i| !ends[i].1) {
            let first = lp[span(i).start]; let r = uf.root(first); if r == root { continue; }
            let m = p(first); let (mu, mv) = (m.key(uv.0), m.key(uv.1)); let mut best: Option<(f64, u32)> = None;
            for &(o, b, a, c) in &outer {
                if c == r || Some(o) == rim || mu < b[0] || mu > b[1] || mv < b[2] || mv > b[3] || best.is_some_and(|x| x.0 <= a) { continue; }
                let o_nodes = &lp[span(o as usize)]; let up = |n: u32| { let q = p(n); let k = q.key(uv.1); if k != mv { k > mv } else { cmp_axis(&q, &m, uv.1) == Greater } };
                let mut inside = false; let mut x = o_nodes[o_nodes.len() - 1]; let mut hx = up(x);
                for &y in o_nodes { let hy = up(y); if hx != hy && (orient(&p(x), &p(y), &m, uv) > 0) == hy { inside = !inside; } x = y; hx = hy; }
                if inside { best = Some((a, o)); }
            }
            if let Some(o) = best.map(|b| b.1).or(rim) { holes.push((o, i as u32)); }
        }
        holes.sort_unstable();
    }
    let mut k = 0;
    for i in 0..ends.len() {
        if !ends[i].1 { continue; } res.nodes.extend(lp[span(i)].iter().map(|&n| nodes[n as usize])); res.end_loop();
        while k < holes.len() && holes[k].0 == i as u32 { res.nodes.extend(lp[span(holes[k].1 as usize)].iter().map(|&n| nodes[n as usize])); res.end_loop(); k += 1; }
        res.end_frag(t);
    }
}

pub fn arrange(w: &mut World, self_isect: bool) -> Arrangement {
    let cand = candidates(w, self_isect);
    crate::lap("candidates");
    let found: Vec<PairOut> = cand.par_iter().with_min_len(64).filter_map(|&(t, s)| {
        // Neighbours that share an edge and are not coplanar meet nowhere else.
        let (a, b) = (w.tris[t as usize], w.tris[s as usize]); let sh = a.iter().filter(|x| b.contains(x)).count();
        if sh == 2 { let lone = b.iter().find(|x| !a.contains(x))?; let p = a.map(|n| w.ip[n as usize]); if w.tri_op[t as usize] == w.tri_op[s as usize] && Plane::new(p[0], p[1], p[2]).side(w.ip[*lone as usize]) != 0 { return None; } }
        intersect(w, t, s)
    }).collect();
    crate::lap("narrow");
    let mut pts = Pts { ip: std::mem::take(&mut w.ip), np: vec![], at: std::mem::take(&mut w.at), new: Map::with_capacity_and_hasher(found.len(), Default::default()) };
    let ne = w.edge_ends.len(); let mut sg = Segs { ends: std::mem::take(&mut w.edge_ends), cut: vec![], ne };
    let nt = w.tris.len(); let mut slot = vec![NONE; nt]; let mut hot: Vec<u32> = vec![]; let mut cons: Vec<Cons> = vec![]; let mut flat: Vec<bool> = vec![];
    let mut touch = |t: u32, hot: &mut Vec<u32>, cons: &mut Vec<Cons>, flat: &mut Vec<bool>| -> usize { let s = &mut slot[t as usize]; if *s == NONE { *s = hot.len() as u32; hot.push(t); cons.push(Cons::new()); flat.push(false); } *s as usize };
    let mut regs: Vec<(u32, u32)> = vec![]; let mut links: Vec<(u32, u32)> = vec![];
    for f in found {
        let id: SmallVec<[u32; 8]> = f.pts.into_iter().map(|p| pts.intern(p)).collect();
        for (e, k) in f.regs { regs.push((e, id[k as usize])); } links.extend(f.links);
        let (a, b) = (touch(f.t, &mut hot, &mut cons, &mut flat), touch(f.s, &mut hot, &mut cons, &mut flat));
        if f.coplanar { flat[a] = true; flat[b] = true; }
        for (t, e, k) in f.clips { let i = touch(t, &mut hot, &mut cons, &mut flat); cons[i].push(Con { seg: e, p: id[k[0] as usize], q: id[k[1] as usize] }); }
        if let Some((k, at, as_)) = f.seg {
            let (p, q) = (id[k[0] as usize], id[k[1] as usize]);
            match (at, as_) {
                (None, None) => { let seg = sg.ends.len() as u32; sg.ends.push([p, q]); sg.cut.push([f.t, f.s]); cons[a].push(Con { seg, p, q }); cons[b].push(Con { seg, p, q }); }
                (Some(e), None) => cons[b].push(Con { seg: e, p, q }), (None, Some(e)) => cons[a].push(Con { seg: e, p, q }), _ => {}
            }
        }
    }
    // Flat triangles stand in for a T-junction: the middle vertex lies on the long edge.
    for t in 0..nt {
        if !w.dead[t] { continue; }
        let v = w.tris[t]; if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] { continue; }
        let mut o = [0, 1, 2]; o.sort_by(|&i, &j| cmp_lex(&pts.get(v[i]), &pts.get(v[j]))); let mid = o[1]; let long = (mid + 1) % 3; let e = w.te[t];
        regs.push((e[long], v[mid])); links.push((e[long], e[mid])); links.push((e[long], e[(mid + 2) % 3]));
    }
    crate::lap("intern");
    // Two edges of one triangle never overlap, so repeated constraints only come from shared input edges.
    for c in &mut cons { if c.len() > 1 { c.sort_unstable_by_key(|c| (c.seg, c.p.min(c.q), c.p.max(c.q))); c.dedup_by_key(|c| (c.seg, c.p.min(c.q), c.p.max(c.q))); } }
    let plane = |t: u32| { let [a, b, c] = w.tris[t as usize].map(|n| pts.ip[n as usize]); Plane::new(a, b, c) };
    let cross: Vec<Cross> = hot.par_iter().zip(&cons).with_min_len(8).map(|(&t, c)| crossings(&pts, &sg, t, &plane(t), c, &plane)).collect();
    for c in cross { links.extend(c.links); for (s, p) in c.regs { let n = pts.intern(p); regs.push((s, n)); } for (x, y, p) in c.both { let n = pts.intern(p); regs.push((x, n)); regs.push((y, n)); } }

    crate::lap("crossings");
    // Every point on every segment, shared between segments that overlap.
    regs.retain(|&(s, n)| !sg.ends[s as usize].contains(&n)); regs.sort_unstable(); regs.dedup();
    links.iter_mut().for_each(|l| *l = pair(l.0, l.1)); links.sort_unstable(); links.dedup();
    if !links.is_empty() {
        let mut on: Map<u32, Vec<u32>> = Map::default(); for l in &links { on.entry(l.0).or_default(); on.entry(l.1).or_default(); }
        for &(s, n) in &regs { if let Some(v) = on.get_mut(&s) { v.push(n); } }
        let mut first = true;
        loop {
            let mut more = false;
            for &(a, b) in &links { for (x, y) in [(a, b), (b, a)] {
                let mut src = on[&x].clone(); if first { src.extend(sg.ends[x as usize]); } let [p, q] = sg.ends[y as usize]; let (p, q) = (pts.get(p), pts.get(q)); let dst = &on[&y]; let mut add = vec![];
                for n in src { if sg.ends[y as usize].contains(&n) || dst.contains(&n) { continue; } let z = pts.get(n); let (u, v) = (cmp_lex(&p, &z), cmp_lex(&z, &q)); if u == v && u != Equal { add.push(n); } }
                if !add.is_empty() { more = true; for &n in &add { regs.push((y, n)); } if let Some(d) = on.get_mut(&y) { d.extend(add); } }
            } }
            first = false; if !more { break; }
        }
        regs.sort_unstable(); regs.dedup();
    }
    crate::lap("links");
    let mut runs: Map<u32, (u32, u32)> = Map::default(); let mut split = vec![false; ne];
    { let mut i = 0; while i < regs.len() { let s = regs[i].0; let mut j = i; while j < regs.len() && regs[j].0 == s { j += 1; } runs.insert(s, (i as u32, j as u32)); if (s as usize) < ne { split[s as usize] = true; } i = j; } }
    let mut order: Vec<&mut [(u32, u32)]> = regs.chunk_by_mut(|a, b| a.0 == b.0).collect();
    order.par_iter_mut().with_min_len(32).for_each(|r| if r.len() > 1 { r.sort_by(|a, b| cmp_lex(&pts.get(a.1), &pts.get(b.1))) }); drop(order);
    // All nodes of a segment from its lower end to its upper.
    let chain = |s: u32| -> SmallVec<[u32; 8]> { let [a, b] = sg.ends[s as usize]; let (a, b) = if cmp_lex(&pts.get(a), &pts.get(b)) == Greater { (b, a) } else { (a, b) }; let mut v: SmallVec<[u32; 8]> = SmallVec::new(); v.push(a); if let Some(&(i, j)) = runs.get(&s) { v.extend(regs[i as usize..j as usize].iter().map(|r| r.1)); } v.push(b); v };
    let extra: Vec<u32> = (0..nt as u32).into_par_iter().with_min_len(8192).filter(|&t| w.te[t as usize].iter().any(|&e| split[e as usize])).collect();
    for t in extra { touch(t, &mut hot, &mut cons, &mut flat); }

    crate::lap("chains");
    // Number the pieces' edges. An unsplit input edge keeps its id.
    let mut edge_nodes = sg.ends[..ne].to_vec(); let mut edge_src: Vec<u32> = (0..ne as u32).collect();
    for o in &w.ops { let d = o.e0 as usize + o.mesh.edges_len(); let e = d + o.mesh.corners_len() - 3 * o.mesh.faces_len(); edge_src[d..e].fill(NONE); }
    let mut ids: Map<(u32, u32), u32> = Map::with_capacity_and_hasher(hot.len() * 3 + 16, Default::default()); let mut canon: Vec<(u32, u32)> = vec![];
    let mut add = |s: u32, ids: &mut Map<(u32, u32), u32>, edge_nodes: &mut Vec<[u32; 2]>, edge_src: &mut Vec<u32>| {
        if (s as usize) < ne && !split[s as usize] { let k = pair(sg.ends[s as usize][0], sg.ends[s as usize][1]); let i = *ids.entry(k).or_insert(s); if i != s { canon.push((s, i)); if edge_src[i as usize] == NONE { edge_src[i as usize] = edge_src[s as usize]; } } return; }
        let src = if (s as usize) < ne { edge_src[s as usize] } else { NONE };
        for p in chain(s).windows(2) { let i = *ids.entry(pair(p[0], p[1])).or_insert_with(|| { edge_nodes.push([p[0], p[1]]); edge_src.push(src); edge_nodes.len() as u32 - 1 }); if edge_src[i as usize] == NONE { edge_src[i as usize] = src; } }
    };
    let mut done: Set<u32> = Set::default();
    for real in [true, false] { for &t in &hot { for e in w.te[t as usize] { if (edge_src[e as usize] != NONE || split[e as usize] && real) == real && done.insert(e) { add(e, &mut ids, &mut edge_nodes, &mut edge_src); } } } }
    for c in &cons { for c in c { if done.insert(c.seg) { add(c.seg, &mut ids, &mut edge_nodes, &mut edge_src); } } }
    let mut same: Vec<u32> = if canon.is_empty() { vec![] } else { (0..edge_nodes.len() as u32).collect() }; for (a, b) in canon { same[a as usize] = b; }

    let plane = |t: u32| { let [a, b, c] = w.tris[t as usize].map(|n| pts.ip[n as usize]); Plane::new(a, b, c) };
    crate::lap("edge ids");
    let planes: Vec<Plane> = hot.par_iter().with_min_len(256).map(|&t| plane(t)).collect();
    crate::lap("planes");
    let cut: Vec<Flat> = (0..hot.len()).into_par_iter().step_by(64).map_init(Scratch::default, |sc, from| {
        let mut res = Flat::default();
        for i in from..(from + 64).min(hot.len()) {
            let t = hot[i] as usize; if w.dead[t] { continue; } let (v, e) = (w.tris[t], w.te[t]); sc.edges.clear(); sc.rim.clear();
            for k in 0..3 { let mut c = chain(e[k]); if c[0] != v[k] { c.reverse(); } sc.rim.extend_from_slice(&c[..c.len() - 1]); sc.edges.extend(c.windows(2).map(|p| pair(p[0], p[1]))); }
            if cons[i].is_empty() { res.nodes.extend_from_slice(&sc.rim); res.end_loop(); res.end_frag(i as u32); continue; }
            for c in &cons[i] { let l = chain(c.seg); let mut on = false; for p in l.windows(2) { if p[0] == c.p || p[0] == c.q { on = !on; } if on { sc.edges.push(pair(p[0], p[1])); } } }
            sc.edges.sort_unstable(); sc.edges.dedup(); trace(&pts, v, planes[i].uv(), sc, i as u32, &mut res);
        }
        res
    }).collect();

    crate::lap("trace");
    // One list of pieces: untouched triangles first in order, then the subdivided ones.
    let touched: Vec<bool> = slot.iter().map(|&s| s != NONE).collect();
    let live: Vec<u32> = (0..nt as u32).into_par_iter().with_min_len(8192).filter(|&t| !touched[t as usize] && !w.dead[t as usize]).collect(); let n0 = live.len();
    let (mut he_node, mut he_edge, mut he_next) = (Vec::with_capacity(n0 * 3 + 1024), Vec::with_capacity(n0 * 3 + 1024), Vec::with_capacity(n0 * 3 + 1024));
    let ce = |e: u32| if same.is_empty() { e } else { same[e as usize] };
    for (i, &t) in live.iter().enumerate() { let k = i as u32 * 3; he_node.extend_from_slice(&w.tris[t as usize]); he_edge.extend_from_slice(&w.te[t as usize].map(ce)); he_next.extend_from_slice(&[k + 1, k + 2, k]); }
    let mut frag_tri = live; let mut frag_he: Vec<u32> = (0..=n0 as u32).map(|i| i * 3).collect();
    let mut twins: Map<u32, SmallVec<[(u32, bool); 2]>> = Map::default(); let mut stack: Map<Vec<u32>, u32> = Map::default(); let mut hidden = vec![false; n0];
    for fl in &cut {
        let (mut l0, mut n0) = (0usize, 0usize);
        for &(i, le) in &fl.frags {
            let i = i as usize; let t = hot[i]; let id = frag_tri.len() as u32; let first = he_node.len();
            for (k, &ne) in fl.loops[l0..le as usize].iter().enumerate() {
                let l = &fl.nodes[n0..ne as usize]; n0 = ne as usize; let s = he_node.len() as u32; let n = l.len() as u32;
                for j in 0..l.len() { let (a, b) = (l[j], l[(j + 1) % l.len()]); he_node.push(a); he_edge.push(ids[&pair(a, b)]); he_next.push(s + (j as u32 + 1) % n); }
                if k == 0 && flat[i] {
                    let mut key = he_edge[first..].to_vec(); key.sort_unstable();
                    match stack.entry(key) {
                        std::collections::hash_map::Entry::Vacant(e) => { e.insert(id); }
                        std::collections::hash_map::Entry::Occupied(e) => { let r = *e.get(); let (p, q) = (&planes[i], &planes[slot[frag_tri[r as usize] as usize] as usize]); let k = p.axis(); twins.entry(r).or_default().push((id, (p.n[k] > 0) == (q.n[k] > 0))); }
                    }
                }
            }
            l0 = le as usize; frag_tri.push(t); frag_he.push(he_node.len() as u32); hidden.push(false);
        }
    }
    for l in twins.values() { for &(f, _) in l { hidden[f as usize] = true; } }
    Arrangement { pts, frag_tri, frag_he, he_node, he_edge, he_next, touched, planes, plane_of: slot, edge_src, edge_nodes, same, twins, hidden }
}
