//! From kept pieces back to a mesh: pieces rejoin into their source polygons, tiny features go, attributes follow.
use crate::{arrange::*, geom::*, hash::*, poly::{polygonize, Loop}, tri::ear_clip, world::*, BoolOptions, BoolReport};
use rayon::prelude::*;
use xen_core::{AttrData, Attribute, DVec3, Domain, Mesh, Result, SmallVec, Vec3, VertWeights};

/// A face the cut touched. `nodes` run in final order; `flip` says that this is against its source face.
#[derive(Clone)]
struct Poly { op: u32, face: u32, flip: bool, nodes: Loop }
type Mix = SmallVec<[(u32, f32); 4]>;

struct Cx<'a, 'b> { w: &'a World<'b>, a: &'a Arrangement, inv: f64 }
impl Cx<'_, '_> {
    fn pos(&self, n: u32) -> DVec3 { if self.a.pts.is_new(n) { let k = self.a.pts.get(n).keys(); let s = self.inv / (1u64 << SUB) as f64; DVec3::new(k[0] as f64 * s, k[1] as f64 * s, k[2] as f64 * s) } else { self.pos32(n).as_dvec3() } }
    fn pos32(&self, n: u32) -> Vec3 { if self.a.pts.is_new(n) { self.pos(n).as_vec3() } else { let o = self.op_of(n); let o = &self.w.ops[o]; o.mesh.positions[(n - o.v0) as usize] } }
    /// Simple polygons for the region of a source face that these loops bound.
    fn simple(&self, op: u32, face: u32, loops: &[Loop]) -> Vec<Loop> { if loops.len() == 1 && loops[0].len() <= 8 && (1..loops[0].len()).all(|i| !loops[0][..i].contains(&loops[0][i])) { return if loops[0].len() > 2 { vec![loops[0].clone()] } else { vec![] }; } let (u, v) = polygon_uv(&self.face_grid(op, face)); polygonize(loops, |n| { let k = self.a.pts.get(n).keys(); [k[u], k[v]] }) }
    fn canon(&self, e: u32) -> u32 { let e = if self.w.canon.is_empty() { e } else { self.w.canon[e as usize] }; if self.a.same.is_empty() { e } else { self.a.same[e as usize] } }
    /// New vertices may move, and so may a later operand's onto an earlier one's. Two of one operand join only when they are the same but for rounding.
    fn may_join(&self, a: u32, b: u32) -> bool { let n = self.a.pts.ip.len() as u32; a >= n || b >= n || self.op_of(a) != self.op_of(b) || self.pos(a).distance(self.pos(b)) <= self.inv * (1u64 << BITS) as f64 * 2.4e-7 }
    fn foreign(&self, op: u32, n: u32) -> bool { n >= self.w.ops[op as usize].v0 + self.w.ops[op as usize].mesh.verts_len() as u32 || n < self.w.ops[op as usize].v0 }
    fn op_of(&self, v: u32) -> usize { self.w.ops.partition_point(|o| o.v0 <= v) - 1 }
    fn face_grid(&self, op: u32, f: u32) -> Vec<V3> { let o = &self.w.ops[op as usize]; o.mesh.face_verts(f as usize).iter().map(|v| self.a.pts.ip[(o.v0 + v) as usize]).collect() }
    fn newell(&self, l: &[u32]) -> DVec3 { let o = self.pos(l[0]); let mut p = DVec3::ZERO; let mut n = DVec3::ZERO; for &x in &l[1..] { let q = self.pos(x) - o; n += p.cross(q); p = q; } n }
    fn face_normal(&self, op: u32, f: u32) -> DVec3 { let o = &self.w.ops[op as usize]; xen_core::newell(o.mesh.face_verts(f as usize).iter().map(|&v| o.mesh.positions[v as usize])) }
    /// How many triangles of the face have to face backward, on the final 32-bit positions.
    fn flat(&self, l: &[u32]) -> usize {
        let q: SmallVec<[V3; 8]> = l.iter().map(|&n| self.pos32(n).to_array().map(|c| (c as f64 * self.w.scale).round() as i64)).collect(); let (u, v) = polygon_uv(&q); let p: SmallVec<[[i64; 2]; 8]> = q.iter().map(|p| [p[u], p[v]]).collect();
        ear_clip(&p).1
    }
    /// Twice the area over the size: the mean width of a thin face.
    fn width(&self, l: &[u32]) -> f64 { let (mut a, mut b) = (self.pos(l[0]), self.pos(l[0])); for &n in l { let p = self.pos(n); a = a.min(p); b = b.max(p); } let d = a.distance(b); if d == 0.0 { 0.0 } else { self.newell(l).length() / d } }
}

/// Removes new vertices in the middle of a straight run that every face using it passes through.
fn dissolve(cx: &Cx, lists: &mut [Loop], src: &mut Map<(u32, u32), u32>, tol: f64) {
    let base = cx.a.pts.ip.len(); let mut nb: Vec<(u32, [u32; 2])> = vec![(0, [NONE; 2]); cx.a.pts.np.len()]; let mut have: Set<(u32, u32)> = Set::default();
    for l in lists.iter() { for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]); if (a as usize) < base && (b as usize) < base { have.insert(pair(a, b)); continue; } if !have.insert(pair(a, b)) { continue; }
        for (x, y) in [(a, b), (b, a)] { if x as usize >= base { let e = &mut nb[x as usize - base]; if e.0 < 2 { e.1[e.0 as usize] = y; } e.0 += 1; } }
    } }
    let mut gone = vec![false; nb.len()]; let mut any = false;
    for i in 0..nb.len() {
        let (d, [a, b]) = nb[i]; if d != 2 { continue; } let n = (base + i) as u32;
        let (Some(&s), Some(&t)) = (src.get(&pair(a, n)), src.get(&pair(n, b))) else { continue }; if s != t || have.contains(&pair(a, b)) { continue; }
        let (p, q, r) = (cx.pos(a), cx.pos(n), cx.pos(b)); let e = r - p; let l = e.length(); if l == 0.0 || (q - p).dot(e) <= 0.0 || (r - q).dot(e) <= 0.0 || (q - p).cross(e).length() > tol * l { continue; }
        gone[i] = true; any = true; have.remove(&pair(a, n)); have.remove(&pair(n, b)); have.insert(pair(a, b)); src.insert(pair(a, b), s);
        for (x, y) in [(a, b), (b, a)] { if x as usize >= base { for z in &mut nb[x as usize - base].1 { if *z == n { *z = y; } } } }
    }
    if any { lists.par_iter_mut().with_min_len(64).for_each(|l| l.retain(|n| (*n as usize) < base || !gone[*n as usize - base])); }
}

pub fn build(w: &World, a: &Arrangement, keep: &[u8], opt: &BoolOptions) -> Result<(Mesh, BoolReport)> {
    let cx = Cx { w, a, inv: 1.0 / w.scale }; let mut rep = BoolReport { open_operands: (0..w.ops.len()).filter(|&i| !w.ops[i].closed).collect(), ..Default::default() };
    let size = w.ops[0].mesh.bounds().or_else(|| w.ops.iter().find_map(|o| o.mesh.bounds())).map_or(0.0, |(a, b)| (b.as_dvec3() - a.as_dvec3()).length());
    let tol = opt.tolerance.map_or(size * 2e-6, |t| t as f64).max(w.settled.as_ref().map_or(0.0, |s| s.tol));
    let nt = w.tris.len(); let n0 = a.touched.iter().zip(&w.dead).filter(|(t, d)| !**t && !**d).count();
    let gface = |t: u32| w.ops[w.tri_op[t as usize] as usize].f0 + w.tri_face[t as usize]; let nfaces = w.ops.iter().map(|o| o.mesh.faces_len()).sum::<usize>();

    // Faces to rebuild: those the cut touched, those that visit one place twice (two of their vertices were welded), and their neighbours, which may have to take in a sliver.
    let mut hot = vec![false; nfaces]; for t in 0..nt { if a.touched[t] || w.dead[t] { hot[gface(t as u32) as usize] = true; } }
    let mut multi = vec![false; w.node.len()]; let mut any = false; for (i, &n) in w.node.iter().enumerate() { if n as usize != i { multi[n as usize] = true; any = true; } }
    if any { for o in &w.ops { let m = &*o.mesh; let nd = |v: u32| w.node[(o.v0 + v) as usize]; for f in 0..m.faces_len() {
        let l = m.face_verts(f); if l.iter().filter(|&&v| multi[nd(v) as usize]).count() < 2 { continue; }
        let mut k: Loop = l.iter().map(|&v| nd(v)).collect(); k.sort_unstable(); if k.windows(2).any(|p| p[0] == p[1]) { hot[o.f0 as usize + f] = true; }
    } } }
    if hot.iter().any(|&h| h) {
        let mut rim = vec![false; w.te.iter().flatten().fold(0, |m, &e| m.max(e as usize + 1))]; for t in 0..nt { if hot[gface(t as u32) as usize] { for e in w.te[t] { rim[e as usize] = true; } } }
        for t in 0..nt { if w.te[t].iter().any(|&e| rim[e as usize]) { hot[gface(t as u32) as usize] = true; } }
    }
    let mut first = vec![NONE; nfaces]; for (f, &t) in a.frag_tri[..n0].iter().enumerate().rev() { first[gface(t) as usize] = f as u32; }

    crate::lap("hot faces");
    // Kept pieces of those faces: (face, turned over, triangle if it folds against its face, piece).
    let mut list: Vec<(u32, bool, u32, u32)> = vec![];
    for f in 0..a.frag_tri.len() {
        if keep[f] == 0 { continue; } let t = a.frag_tri[f]; if !hot[gface(t) as usize] { continue; }
        // Among pieces on the same spot, take the earliest operand's that already faces the right way.
        let mut best = (keep[f] == 2, w.tri_op[t as usize], f as u32); if let Some(l) = a.twins.get(&(f as u32)) { for &(g, same) in l { best = best.min(((keep[f] == 2) == same, w.tri_op[a.frag_tri[g as usize] as usize], g)); } }
        list.push((gface(a.frag_tri[best.2 as usize]), best.0, 0, best.2));
    }
    list.par_iter_mut().with_min_len(256).for_each(|x| {
        let t = a.frag_tri[x.3 as usize]; let (o, f) = (w.tri_op[t as usize], w.tri_face[t as usize]); if w.ops[o as usize].mesh.face(f as usize).len() == 3 { return; }
        let n = cx.face_normal(o, f); let [p, q, r] = w.tris[t as usize].map(|n| a.pts.ip[n as usize]); let c = crossi(sub(q, p), sub(r, p)); if c[0] as f64 * n.x + c[1] as f64 * n.y + c[2] as f64 * n.z <= 0.0 { x.2 = t + 1; }
    });
    list.sort_unstable();
    let mut used: Vec<u8> = vec![0; a.edge_nodes.len()]; for l in &list { for h in a.frag_he[l.3 as usize]..a.frag_he[l.3 as usize + 1] { let u = &mut used[a.he_edge[h as usize] as usize]; *u = u.saturating_add(1); } }

    crate::lap("list");
    // Outlines of each joined region.
    struct Region { op: u32, face: u32, flip: bool, loops: SmallVec<[Loop; 1]>, edges: SmallVec<[(u32, u32, u32); 6]> }
    let groups: Vec<&[(u32, bool, u32, u32)]> = list.chunk_by(|x, y| (x.0, x.1, x.2) == (y.0, y.1, y.2)).collect();
    let mut regions: Vec<Region> = groups.par_iter().with_min_len(16).flat_map_iter(|g| {
        let t = a.frag_tri[g[0].3 as usize]; let (op, face, flip) = (w.tri_op[t as usize], w.tri_face[t as usize], g[0].1);
        let mut he: SmallVec<[(u32, u32, u32); 12]> = SmallVec::new(); let mut base: SmallVec<[(u32, u32); 4]> = SmallVec::new(); for (i, l) in g.iter().enumerate() { base.push((he.len() as u32, a.frag_he[l.3 as usize])); for h in a.frag_he[l.3 as usize]..a.frag_he[l.3 as usize + 1] { he.push((h, i as u32, NONE)); } }
        let mut uf = Uf::new(g.len());
        let mut by: SmallVec<[(u32, u32); 12]> = he.iter().enumerate().map(|(i, h)| (a.he_edge[h.0 as usize], i as u32)).collect(); by.sort_unstable();
        for p in by.windows(2) { if p[0].0 == p[1].0 && used[p[0].0 as usize] == 2 { let (x, y) = (p[0].1 as usize, p[1].1 as usize); if a.he_node[he[x].0 as usize] != a.he_node[he[y].0 as usize] { he[x].2 = y as u32; he[y].2 = x as u32; uf.join(he[x].1, he[y].1); } } }
        let nx = |i: u32| { let h = he[i as usize]; let b = base[h.1 as usize]; b.0 + a.he_next[h.0 as usize] - b.1 };
        let mut seen: SmallVec<[bool; 12]> = SmallVec::from_elem(false, he.len()); let mut out: SmallVec<[(u32, Region); 1]> = SmallVec::new();
        for s in 0..he.len() as u32 {
            if seen[s as usize] || he[s as usize].2 != NONE { continue; }
            let mut l = Loop::new(); let mut ed: SmallVec<[(u32, u32, u32); 6]> = SmallVec::new(); let mut h = s;
            while !seen[h as usize] { seen[h as usize] = true; let e = he[h as usize].0; let n = a.he_node[e as usize]; l.push(n); let mut k = nx(h); while he[k as usize].2 != NONE { k = nx(he[k as usize].2); } let m = a.he_node[he[k as usize].0 as usize]; ed.push((n.min(m), n.max(m), a.he_edge[e as usize])); h = k; }
            let r = uf.root(he[s as usize].1); let i = out.iter().position(|x| x.0 == r).unwrap_or_else(|| { out.push((r, Region { op, face, flip, loops: SmallVec::new(), edges: SmallVec::new() })); out.len() - 1 }); out[i].1.loops.push(l); out[i].1.edges.extend(ed);
        }
        out.into_iter().map(|x| x.1)
    }).collect();

    crate::lap("regions");
    // Edge ids by node pair, and the input edge each comes from.
    let mut ids: Map<(u32, u32), u32> = Map::default(); let mut src: Map<(u32, u32), u32> = Map::default();
    for r in &regions { for &(x, y, e) in &r.edges { ids.insert((x, y), e); src.insert((x, y), a.edge_src[e as usize]); } }
    let mut lists: Vec<Loop> = vec![]; let mut ends: Vec<usize> = vec![]; for r in &mut regions { lists.extend(r.loops.drain(..)); ends.push(lists.len()); }
    dissolve(&cx, &mut lists, &mut src, tol);
    let mut place: Vec<Place> = regions.iter().enumerate().map(|(i, r)| Place { op: r.op, face: r.face, flip: r.flip, s: if i == 0 { 0 } else { ends[i - 1] }, e: ends[i] }).collect(); drop(regions);
    let mut rest = Rest { hot, first, keep, ids };
    if pinch(&cx, &mut place, &mut lists, &mut src, &mut rest, tol, &mut rep) { dissolve(&cx, &mut lists, &mut src, tol); place.sort_by_key(|p| (w.ops[p.op as usize].f0 + p.face, p.flip)); }
    crate::lap("dissolve");
    let mut polys: Vec<Poly> = place.par_iter().with_min_len(16).flat_map_iter(|r| cx.simple(r.op, r.face, &lists[r.s..r.e]).into_iter().map(|mut nodes| { if r.flip { nodes.reverse(); } Poly { op: r.op, face: r.face, flip: r.flip, nodes } })).collect();
    crate::lap("polygons");
    let bad = tidy(&cx, &mut polys, &mut src, &mut rest, tol, &mut rep);
    crate::lap("tidy");
    let Rest { hot, first, keep, ids } = rest;
    assemble(&cx, &polys, &hot, &first, keep, &ids, &src, bad, tol, opt, rep)
}

type Src = Map<(u32, u32), u32>;
/// The faces the cut did not touch: which are being rebuilt after all, their piece, what is kept, and edge ids by node pair.
struct Rest<'a> { hot: Vec<bool>, first: Vec<u32>, keep: &'a [u8], ids: Map<(u32, u32), u32> }
impl Rest<'_> {
    /// Takes untouched faces that use one of these vertices into the rebuilt ones, because the vertex is about to move.
    fn adopt(&mut self, cx: &Cx, moved: &Set<u32>, polys: &mut Vec<Poly>, src: &mut Src) {
        for (oi, o) in cx.w.ops.iter().enumerate() {
            let m = &*o.mesh; let nd = |c: usize| cx.w.node[(o.v0 + m.corner_vert[c]) as usize];
            let l: Vec<u32> = (0..m.faces_len() as u32).into_par_iter().with_min_len(2048).filter(|&f| { let g = (o.f0 + f) as usize; !self.hot[g] && self.first[g] != NONE && self.keep[self.first[g] as usize] != 0 && m.face(f as usize).any(|c| moved.contains(&nd(c))) }).collect();
            for f in l {
                let g = (o.f0 + f) as usize; self.hot[g] = true; let r = m.face(f as usize); let mut nodes: Loop = r.clone().map(nd).collect();
                for (i, c) in r.enumerate() { let k = pair(nodes[i], nodes[(i + 1) % nodes.len()]); let e = cx.canon(o.e0 + m.corner_edge[c]); self.ids.entry(k).or_insert(e); src.entry(k).or_insert(cx.a.edge_src[e as usize]); }
                let flip = self.keep[self.first[g] as usize] == 2; if flip { nodes.reverse(); } polys.push(Poly { op: oi as u32, face: f, flip, nodes });
            }
        }
    }
}
/// Gives each face listed a new outline, which may visit a node more than once.
fn replace(cx: &Cx, polys: &mut Vec<Poly>, new: Vec<(usize, Loop)>) {
    if new.is_empty() { return; }
    let mut at = vec![NONE; polys.len()]; for (k, x) in new.iter().enumerate() { at[x.0] = k as u32; } let mut out = Vec::with_capacity(polys.len());
    for (i, p) in std::mem::take(polys).into_iter().enumerate() { if at[i] == NONE { out.push(p); continue; } let mut l = new[at[i] as usize].1.clone(); if p.flip { l.reverse(); }
        for mut nodes in cx.simple(p.op, p.face, &[l]) { if p.flip { nodes.reverse(); } out.push(Poly { nodes, ..p }); } }
    *polys = out;
}
fn inherit(src: &mut Src, new: (u32, u32), from: (u32, u32)) { if let Some(&s) = src.get(&from) { let e = src.entry(new).or_insert(s); if *e == NONE { *e = s; } } }
/// The loops `lists[s..e]` bound one region of a face, seen from the face's own side.
struct Place { op: u32, face: u32, flip: bool, s: usize, e: usize }
/// Follows joins to the node that stays.
fn root(to: &Map<u32, u32>, mut n: u32) -> u32 { while let Some(&m) = to.get(&n) { n = m; } n }
/// Which node joins which, nearest pairs first. Earlier operands' vertices have the lower numbers, new ones the highest, so the lower one stays.
fn joins(cx: &Cx, mut l: Vec<(f64, u32, u32)>, tol: f64) -> Map<u32, u32> {
    l.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2)))); l.dedup(); let mut to: Map<u32, u32> = Map::default();
    for (_, a, b) in l { let (a, b) = pair(root(&to, a), root(&to, b)); if a != b && cx.may_join(a, b) && cx.pos(a).distance(cx.pos(b)) <= 2.0 * tol { to.insert(b, a); } }
    to
}
/// Puts the nodes to go on each edge in order and gives the parts the edge's source. Splitting an edge needs every face on it, so edges whose uses here do
/// not balance, as at the rim of an open mesh, are dropped from `on`. Loops come with whether they run backward.
fn split_edges<'l>(cx: &Cx, loops: impl Iterator<Item = (&'l Loop, bool)>, on: &mut Map<(u32, u32), Vec<u32>>, src: &mut Src) {
    if on.is_empty() { return; }
    let mut uses: Map<(u32, u32), i32> = Map::default(); for (l, flip) in loops { for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); if on.contains_key(&pair(a, b)) { *uses.entry(pair(a, b)).or_default() += if (a < b) != flip { 1 } else { -1 }; } } }
    on.retain(|e, _| uses.get(e) == Some(&0));
    for (&(a, b), v) in on.iter_mut() { let o = cx.pos(a); v.sort_by(|x, y| o.distance(cx.pos(*x)).total_cmp(&o.distance(cx.pos(*y))).then(x.cmp(y))); let mut x = a; for &n in v.iter() { inherit(src, pair(x, n), (a, b)); x = n; } inherit(src, pair(x, b), (a, b)); }
}
/// The loop with the nodes on its edges, if there are any.
fn with_splits(l: &Loop, on: &Map<(u32, u32), Vec<u32>>) -> Option<Loop> {
    let mut r = Loop::new(); let mut any = false;
    for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); r.push(a); if let Some(v) = on.get(&pair(a, b)) { any = true; if a < b { r.extend(v.iter().copied()); } else { r.extend(v.iter().rev().copied()); } } }
    any.then_some(r)
}
/// Directed edges of some loops of one face, less those that run both ways.
fn outline<'l>(loops: impl Iterator<Item = (&'l Loop, bool)>) -> Vec<(u32, u32)> {
    let mut count: Map<(u32, u32), i32> = Map::default(); let mut he = vec![];
    for (l, flip) in loops { for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); if a == b { continue; } let h = if flip { (b, a) } else { (a, b) }; he.push(h); *count.entry(pair(a, b)).or_default() += if h.0 < h.1 { 1 } else { -1 }; } }
    he.retain(|h| { let Some(c) = count.get_mut(&pair(h.0, h.1)) else { return false }; let d = if h.0 < h.1 { 1 } else { -1 }; if *c * d > 0 { *c -= d; true } else { false } }); he
}
/// Joins the pairs of nodes that may. Returns how many went.
fn merge(cx: &Cx, polys: &mut Vec<Poly>, src: &mut Src, rest: &mut Rest, l: Vec<(f64, u32, u32)>, tol: f64) -> usize {
    let base = cx.a.pts.ip.len() as u32; let to = joins(cx, l, tol); if to.is_empty() { return 0; }
    let moved: Set<u32> = to.keys().copied().filter(|&n| n < base).collect(); if !moved.is_empty() { rest.adopt(cx, &moved, polys, src); }
    let mut new = vec![];
    for (i, p) in polys.iter().enumerate() {
        if !p.nodes.iter().any(|n| to.contains_key(n)) { continue; }
        let l: Loop = p.nodes.iter().map(|&n| root(&to, n)).collect(); for i in 0..l.len() { let j = (i + 1) % l.len(); if l[i] != l[j] { inherit(src, pair(l[i], l[j]), pair(p.nodes[i], p.nodes[j])); } } new.push((i, l));
    }
    replace(cx, polys, new); to.len()
}

/// Closes gaps thinner than `tol` in whole regions, before holes are joined to their outlines: a node next to an edge of its region splits that edge,
/// and stretches that then run both ways cancel. A cutter's wall a rounding error inside a face's rim ends up on the rim. Returns whether anything changed.
fn pinch(cx: &Cx, place: &mut Vec<Place>, lists: &mut Vec<Loop>, src: &mut Src, rest: &mut Rest, tol: f64, rep: &mut BoolReport) -> bool {
    let base = cx.a.pts.ip.len() as u32; type Near = (Vec<(f64, u32, u32)>, Vec<((u32, u32), u32)>); let mut changed = false;
    for _ in 0..4 {
        let found: Vec<Near> = place.par_iter().with_min_len(64).map(|&Place { op, s, e, .. }| {
            let (mut close, mut on) = (vec![], vec![]); let ls = &lists[s..e]; if !ls.iter().flatten().any(|&n| cx.foreign(op, n)) { return (close, on); }
            // Nodes in order along the region's longest direction, so that each edge looks only at those beside it.
            let mut q: SmallVec<[(DVec3, u32); 8]> = ls.iter().flatten().map(|&n| (cx.pos(n), n)).collect(); let (mut lo, mut hi) = (q[0].0, q[0].0); for x in &q { lo = lo.min(x.0); hi = hi.max(x.0); }
            let k = (hi - lo).max_position(); q.sort_unstable_by(|a, b| a.0[k].total_cmp(&b.0[k]).then(a.1.cmp(&b.1))); q.dedup_by_key(|x| x.1);
            for l in ls { for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]); let (p, r) = (cx.pos(a), cx.pos(b)); let (lo, hi) = (p.min(r) - tol, p.max(r) + tol);
                for &(c, n) in &q[q.partition_point(|x| x.0[k] < lo[k])..] {
                    if c[k] > hi[k] { break; } if n == a || n == b || c.cmplt(lo).any() || c.cmpgt(hi).any() || ![a, b, n].iter().any(|&x| cx.foreign(op, x)) { continue; }
                    let e = r - p; let t = (c - p).dot(e) / e.length_squared().max(1e-300); if c.distance(p + e * t.clamp(0.0, 1.0)) > tol { continue; }
                    let mut end = false; for (m, z) in [(a, p), (b, r)] { let d = c.distance(z); if d <= tol { end = true; if cx.may_join(m, n) { let (x, y) = pair(m, n); close.push((d, x, y)); } } }
                    if !end && t > 0.0 && t < 1.0 { on.push((pair(a, b), n)); }
                }
            } }
            (close, on)
        }).collect();
        let mut close = vec![]; let mut on: Map<(u32, u32), Vec<u32>> = Map::default(); for (a, b) in found { close.extend(a); for (e, n) in b { let v = on.entry(e).or_default(); if !v.contains(&n) { v.push(n); } } }
        let to = joins(cx, close, tol); if to.is_empty() && on.is_empty() { break; } rep.merged_verts += to.len();
        // Joined nodes first; edges are split in the next round, when they have their final ends.
        let map: Vec<(Loop, bool)> = if !to.is_empty() {
            let moved: Set<u32> = to.keys().copied().filter(|&n| n < base).collect(); let mut more = vec![]; if !moved.is_empty() { rest.adopt(cx, &moved, &mut more, src); }
            for mut p in more { if p.flip { p.nodes.reverse(); } place.push(Place { op: p.op, face: p.face, flip: p.flip, s: lists.len(), e: lists.len() + 1 }); lists.push(p.nodes); }
            for l in lists.iter() { for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); let (x, y) = (root(&to, a), root(&to, b)); if (x != a || y != b) && x != y { inherit(src, pair(x, y), pair(a, b)); } } }
            lists.par_iter().with_min_len(64).map(|l| { let mut r = Loop::new(); for &n in l { let n = root(&to, n); if r.last() != Some(&n) { r.push(n); } } while r.len() > 1 && r[0] == r[r.len() - 1] { r.pop(); } let c = r != *l; (r, c) }).collect()
        } else {
            split_edges(cx, place.iter().flat_map(|p| lists[p.s..p.e].iter().map(|l| (l, p.flip))), &mut on, src); if on.is_empty() { break; } lists.par_iter().with_min_len(64).map(|l| match with_splits(l, &on) { Some(r) => (r, true), None => (l.clone(), false) }).collect()
        };
        // Retrace the regions that changed.
        let new: Vec<Option<Vec<Loop>>> = place.par_iter().with_min_len(64).map(|p| map[p.s..p.e].iter().any(|m| m.1).then(|| {
            let he = outline(map[p.s..p.e].iter().map(|m| (&m.0, false))); let (u, v) = polygon_uv(&cx.face_grid(p.op, p.face)); crate::poly::follow(&he, &|n| { let k = cx.a.pts.get(n).keys(); [k[u] as f64, k[v] as f64] })
        })).collect();
        let mut old = std::mem::take(lists); for (p, l) in place.iter_mut().zip(new) { let s = lists.len(); match l { Some(l) => lists.extend(l), None => lists.extend(old[p.s..p.e].iter_mut().map(std::mem::take)) } (p.s, p.e) = (s, lists.len()); } changed = true;
    }
    changed
}
/// Works off everything thinner than `tol` that the cut made: close vertices merge, a vertex on another edge of its face splits that edge, and slivers fold
/// into the face next to them. Outlines stay closed: every step keeps the boundary of the whole. Returns how many triangles of each face
/// have to face backward, if nothing changed after that was counted.
fn tidy(cx: &Cx, polys: &mut Vec<Poly>, src: &mut Src, rest: &mut Rest, tol: f64, rep: &mut BoolReport) -> Option<Vec<u32>> {
    let mut changed = false;
    // Off a segment: (distance, whether the nearest point is inside it).
    let off = |p: DVec3, a: DVec3, b: DVec3| { let e = b - a; let t = (p - a).dot(e) / e.length_squared().max(1e-300); (p.distance(a + e * t.clamp(0.0, 1.0)), t > 0.0 && t < 1.0) };
    let (mut bads, mut again) = (None, Set::default());
    for _ in 0..16 {
        // Close neighbours, and vertices that touch an edge of their own face: ends of spikes always, others where the face no longer triangulates.
        let found: Vec<(Vec<(f64, u32, u32)>, Vec<((u32, u32), u32)>, u32)> = polys.par_iter().with_min_len(64).map(|p| {
            let (mut close, mut on) = (vec![], vec![]); let l = &p.nodes; let n = l.len(); if !l.iter().any(|&n| cx.foreign(p.op, n)) { return (close, on, 0); }
            let q: SmallVec<[DVec3; 8]> = l.iter().map(|&n| cx.pos(n)).collect();
            for i in 0..n { let j = (i + 1) % n; let d = q[i].distance(q[j]); if d <= tol && cx.may_join(l[i], l[j]) { let (a, b) = pair(l[i], l[j]); close.push((d, a, b)); } }
            let mut touch = |c: usize, i: usize| { let j = (i + 1) % n; if c == i || c == j || ![c, i, j].iter().any(|&k| cx.foreign(p.op, l[k])) { return; }
                let (d, mid) = off(q[c], q[i], q[j]); if d > tol { return; } for k in [i, j] { let e = q[c].distance(q[k]); if e <= tol && cx.may_join(l[c], l[k]) { let (a, b) = pair(l[c], l[k]); close.push((e, a, b)); return; } } if mid { on.push((pair(l[i], l[j]), l[c])); } };
            for b in 0..n { let (a, c) = ((b + n - 1) % n, (b + 1) % n); if (q[a] - q[b]).dot(q[c] - q[b]) > 0.0 { if q[a].distance_squared(q[b]) >= q[c].distance_squared(q[b]) { touch(c, a); } else { touch(a, b); } } }
            let bad = cx.flat(l) as u32; if n > 3 && bad > 0 { for c in 0..n { for i in 0..n { touch(c, i); } } }
            (close, on, bad)
        }).collect();
        let mut close = vec![]; let mut on: Map<(u32, u32), Vec<u32>> = Map::default(); let mut count = Vec::with_capacity(found.len()); for (a, b, c) in found { count.push(c); close.extend(a); for (e, n) in b { let v = on.entry(e).or_default(); if !v.contains(&n) { v.push(n); } } }
        if !close.is_empty() { let k = merge(cx, polys, src, rest, close, tol); if k > 0 { rep.merged_verts += k; changed = true; continue; } }
        split_edges(cx, polys.iter().map(|p| (&p.nodes, false)), &mut on, src);
        if !on.is_empty() {
            let new: Vec<(usize, Loop)> = polys.par_iter().enumerate().with_min_len(64).filter_map(|(k, p)| Some((k, with_splits(&p.nodes, &on)?))).collect();
            if !new.is_empty() { replace(cx, polys, new); changed = true; continue; }
        }
        let k = fold(cx, polys, tol); if k == 0 { if refit(cx, polys, &mut again) { changed = true; continue; } bads = Some(count); break; } rep.merged_slivers += k; changed = true;
    }
    if changed { bads = None; let mut l: Vec<Loop> = polys.iter_mut().map(|p| std::mem::take(&mut p.nodes)).collect(); dissolve(cx, &mut l, src, tol); for (p, l) in polys.iter_mut().zip(l) { p.nodes = l; } polys.sort_by_key(|p| (cx.w.ops[p.op as usize].f0 + p.face, p.flip)); }
    bads
}
/// Where joining vertices has folded a face over itself, one of its polygons turns against it. Takes the outline of all of them together and starts afresh, once a face.
fn refit(cx: &Cx, polys: &mut Vec<Poly>, again: &mut Set<(u32, u32, bool)>) -> bool {
    let key = |p: &Poly| (p.op, p.face, p.flip);
    let turned: Vec<bool> = polys.par_iter().with_min_len(64).map(|p| p.nodes.iter().any(|&n| cx.foreign(p.op, n)) && cx.newell(&p.nodes).dot(cx.face_normal(p.op, p.face)) * if p.flip { -1.0 } else { 1.0 } <= 0.0).collect();
    let mut set: Map<(u32, u32, bool), Vec<Loop>> = Map::default(); for (p, _) in polys.iter().zip(&turned).filter(|x| *x.1) { if again.insert(key(p)) { set.insert(key(p), vec![]); } } if set.is_empty() { return false; }
    polys.retain_mut(|p| match set.get_mut(&key(p)) { Some(l) => { l.push(std::mem::take(&mut p.nodes)); false } None => true });
    let mut l: Vec<_> = set.into_iter().collect(); l.sort_unstable();
    for ((op, face, flip), l) in l {
        let he = outline(l.iter().map(|l| (l, flip)));
        let (u, v) = polygon_uv(&cx.face_grid(op, face)); let loops = crate::poly::follow(&he, &|n| { let k = cx.a.pts.get(n).keys(); [k[u] as f64, k[v] as f64] });
        for mut nodes in cx.simple(op, face, &loops) { if flip { nodes.reverse(); } polys.push(Poly { op, face, flip, nodes }); }
    }
    true
}
/// Gives each sliver to the face across its longest edge. Returns how many went.
fn fold(cx: &Cx, polys: &mut Vec<Poly>, tol: f64) -> usize {
    let bad = |p: &Poly| p.nodes.iter().any(|&n| cx.foreign(p.op, n)) && cx.width(&p.nodes) <= tol;
    let todo: Vec<u32> = polys.par_iter().enumerate().with_min_len(64).filter(|x| bad(x.1)).map(|x| x.0 as u32).collect(); if todo.is_empty() { return 0; }
    let mut at: Map<(u32, u32), SmallVec<[u32; 2]>> = Map::default(); for (i, p) in polys.iter().enumerate() { let l = &p.nodes; for k in 0..l.len() { at.entry((l[k], l[(k + 1) % l.len()])).or_default().push(i as u32); } }
    // One change a face in a pass, so that the table stays right.
    let mut busy: Set<u32> = Set::default(); let mut new = vec![]; let mut count = 0;
    for i in todo {
        if busy.contains(&i) { continue; } let l = &polys[i as usize].nodes; let mut es: Vec<(f64, usize)> = (0..l.len()).map(|k| (cx.pos(l[k]).distance(cx.pos(l[(k + 1) % l.len()])), k)).collect(); es.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for &(_, k) in es.iter().take(4) {
            let (a, b) = (l[k], l[(k + 1) % l.len()]);
            let Some(q) = at.get(&(b, a)).and_then(|v| v.iter().copied().filter(|&q| q != i && !busy.contains(&q)).max_by(|&x, &y| cx.width(&polys[x as usize].nodes).total_cmp(&cx.width(&polys[y as usize].nodes)).then(y.cmp(&x)))) else { continue };
            let (m, like) = (&polys[q as usize].nodes, &polys[q as usize]); let Some(j) = (0..m.len()).find(|&j| m[j] == b && m[(j + 1) % m.len()] == a) else { continue };
            let mut r = Loop::with_capacity(m.len() + l.len()); r.extend((0..m.len()).map(|x| m[(j + 1 + x) % m.len()])); r.extend((2..l.len()).map(|x| l[(k + x) % l.len()]));
            let want = cx.face_normal(like.op, like.face) * if like.flip { -1.0 } else { 1.0 }; let mut parts = vec![]; crate::poly::split_loop(&r, &mut parts); if parts.iter().any(|p| cx.newell(p).dot(want) <= 0.0 && cx.width(p) > tol) { continue; }
            busy.insert(i); busy.insert(q); new.push((i as usize, Loop::new())); new.push((q as usize, r)); count += 1; break;
        }
    }
    replace(cx, polys, new); count
}

/// Where a node of a rebuilt face takes its corner data from.
fn corner_mix(cx: &Cx, p: &Poly, n: u32) -> Mix {
    let o = &cx.w.ops[p.op as usize]; let m = &*o.mesh; let r = m.face(p.face as usize); let one = |c: usize| { let mut v = Mix::new(); v.push((c as u32, 1.0)); v };
    if !cx.a.pts.is_new(n) { if let Some(c) = r.clone().find(|&c| cx.w.node[(o.v0 + m.corner_vert[c]) as usize] == n) { return one(c); } }
    let q = cx.pos(n); let nor = cx.face_normal(p.op, p.face).abs(); let (u, v) = if nor.x >= nor.y && nor.x >= nor.z { (1, 2) } else if nor.y >= nor.z { (2, 0) } else { (0, 1) };
    let mut best = (f64::NEG_INFINITY, one(r.start)); let t0 = o.tri_start(p.face as usize);
    for t in t0..t0 + r.len() - 2 {
        let c = cx.w.corners[t]; let [a, b, d] = c.map(|c| { let p = m.positions[m.corner_vert[c as usize] as usize].as_dvec3() - q; [p[u], p[v]] });
        let cr = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0]; let k = [cr(b, d), cr(d, a), cr(a, b)]; let s = k[0] + k[1] + k[2]; if s == 0.0 { continue; }
        let k = k.map(|x| x / s); let lo = k[0].min(k[1]).min(k[2]); if lo > best.0 { best = (lo, (0..3).map(|i| (c[i], k[i].max(0.0) as f32)).filter(|x| x.1 > 1e-6).collect()); }
    }
    best.1
}

#[allow(clippy::too_many_arguments)]
fn assemble(cx: &Cx, polys: &[Poly], hot: &[bool], first: &[u32], keep: &[u8], ids: &Map<(u32, u32), u32>, src: &Map<(u32, u32), u32>, bad: Option<Vec<u32>>, tol: f64, opt: &BoolOptions, mut rep: BoolReport) -> Result<(Mesh, BoolReport)> {
    let (w, a) = (cx.w, cx.a); let nops = w.ops.len(); let base = a.pts.ip.len(); let mesh0 = &*w.ops[0].mesh;
    let mut m = Mesh { name: mesh0.name.clone(), custom: mesh0.custom.clone(), active_uv: mesh0.active_uv, active_render_uv: mesh0.active_render_uv, active_color: mesh0.active_color.clone(), face_offsets: vec![0], ..Default::default() };

    // Faces and corners, operand by operand. A source corner of NONE is looked up in `mixed`.
    let guess = w.tris.len() / 2 + polys.len(); m.face_offsets.reserve(guess); m.corner_vert.reserve(guess * 4); m.corner_edge.reserve(guess * 4);
    let mut face_src: Vec<u32> = Vec::with_capacity(guess); let mut turned: Vec<bool> = Vec::with_capacity(guess); let mut corner_src: Vec<u32> = Vec::with_capacity(guess * 4);
    let (mut face_end, mut corner_end) = (vec![0usize; nops], vec![0usize; nops]); let mut mixed: Vec<(u32, Mix)> = vec![];
    // Edge ids of rebuilt faces that are neither pieces of the arrangement nor known: bridges and merged edges, unless an input edge already joins the two.
    let mut ids2: Map<(u32, u32), u32> = Map::default(); let mut lost: Set<(u32, u32)> = Set::default(); let mut n_edges = a.edge_nodes.len() as u32;
    for p in polys { for i in 0..p.nodes.len() { let k = pair(p.nodes[i], p.nodes[(i + 1) % p.nodes.len()]); if !ids.contains_key(&k) && !ids2.contains_key(&k) { if (k.1 as usize) < base { lost.insert(k); } ids2.insert(k, n_edges); n_edges += 1; } } }
    let known = w.canon.len().max(a.same.len()).max(w.ops.last().map_or(0, |o| o.e0 as usize + o.mesh.edges_len()));
    let canon = |e: u32| cx.canon(e);
    if !lost.is_empty() { for o in &w.ops { for e in o.e0..o.e0 + o.mesh.edges_len() as u32 { if e as usize >= known { break; } let [x, y] = a.edge_nodes[e as usize]; let k = pair(x, y); if lost.contains(&k) { ids2.insert(k, canon(e)); lost.remove(&k); } } } }
    let mixes: Vec<SmallVec<[Mix; 4]>> = polys.par_iter().with_min_len(32).map(|p| p.nodes.iter().map(|&n| corner_mix(cx, p, n)).collect()).collect();
    let mut owner = vec![NONE; a.pts.np.len()]; let mut vmix: Vec<Mix> = vec![Mix::new(); a.pts.np.len()];
    let mut pi = 0; let mut nodes: Vec<u32> = Vec::with_capacity(guess * 4); let mut eids: Vec<u32> = Vec::with_capacity(guess * 4);
    for (oi, o) in w.ops.iter().enumerate() {
        let s = &*o.mesh;
        for f in 0..s.faces_len() {
            let g = o.f0 as usize + f;
            if !hot[g] {
                let k = if first[g] == NONE { 0 } else { keep[first[g] as usize] }; if k == 0 { continue; } let r = s.face(f);
                let mut put = |c: usize, e: usize| { nodes.push(w.node[(o.v0 + s.corner_vert[c]) as usize]); eids.push(canon(o.e0 + s.corner_edge[e])); corner_src.push(c as u32); };
                if k == 1 { for c in r { put(c, c); } } else { let n = r.len(); for i in 0..n { let c = r.start + (n - i) % n; put(c, r.start + n - 1 - i); } }
                face_src.push(f as u32); turned.push(k == 2); m.face_offsets.push(nodes.len() as u32); continue;
            }
            while pi < polys.len() && polys[pi].op as usize == oi && polys[pi].face as usize == f {
                let p = &polys[pi]; let n = p.nodes.len();
                for i in 0..n {
                    let v = p.nodes[i]; let k = pair(v, p.nodes[(i + 1) % n]); let mix = &mixes[pi][i];
                    if v as usize >= base && owner[v as usize - base] == NONE { owner[v as usize - base] = oi as u32; vmix[v as usize - base] = mix.iter().map(|&(c, x)| (s.corner_vert[c as usize], x)).collect(); }
                    if mix.len() == 1 { corner_src.push(mix[0].0); } else { mixed.push((nodes.len() as u32, mix.clone())); corner_src.push(NONE); }
                    nodes.push(v); eids.push(ids.get(&k).or_else(|| ids2.get(&k)).copied().unwrap_or(NONE));
                }
                face_src.push(f as u32); turned.push(p.flip); m.face_offsets.push(nodes.len() as u32); pi += 1;
            }
        }
        face_end[oi] = face_src.len(); corner_end[oi] = nodes.len();
    }
    crate::lap("faces");
    // Vertices: each operand's own in order, then the new ones on its faces.
    // New ones on a face that `settle` moved go back with it.
    let mut lift: Map<u32, SmallVec<[DVec3; 2]>> = Map::default();
    if let Some(s) = &w.settled { for p in polys.iter() { if let Some(&d) = s.moved.get(&(p.op, p.face)) { for &n in &p.nodes { if n as usize >= base { let l = lift.entry(n).or_default(); if !l.iter().any(|x| x.normalize().dot(d.normalize()) > 0.99999) { l.push(d); } } } } } }
    let mut vmap = vec![NONE; base + a.pts.np.len()]; for &n in &nodes { vmap[n as usize] = 0; }
    let mut vert_src: Vec<u32> = vec![]; let mut vert_end = vec![0; nops]; let mut vmixed: Vec<(u32, Mix)> = vec![]; let mut fresh: Vec<Vec<u32>> = vec![vec![]; nops];
    for (i, &o) in owner.iter().enumerate() { if vmap[base + i] != NONE && o != NONE { fresh[o as usize].push(i as u32); } }
    for (oi, o) in w.ops.iter().enumerate() {
        for v in 0..o.mesh.verts_len() as u32 { let x = &mut vmap[(o.v0 + v) as usize]; if *x != NONE { *x = m.positions.len() as u32; m.positions.push(o.mesh.positions[v as usize]); vert_src.push(v); } }
        for &i in &fresh[oi] { vmap[base + i as usize] = m.positions.len() as u32; vmixed.push((m.positions.len() as u32, std::mem::take(&mut vmix[i as usize]))); vert_src.push(NONE); m.positions.push(match lift.get(&(base as u32 + i)) { Some(l) => (cx.pos(base as u32 + i) + w.settled.as_ref().map_or(DVec3::ZERO, |s| s.back(l))).as_vec3(), None => cx.pos32(base as u32 + i) }); rep.new_verts += 1; }
        vert_end[oi] = m.positions.len();
    }
    m.corner_vert = nodes.par_iter().with_min_len(8192).map(|&n| vmap[n as usize]).collect();
    crate::lap("verts");
    // Edges in order of use, grouped by the operand their data comes from; with the operands and faces on them.
    struct E { ends: [u32; 2], src: u32, op: u32, uses: u32, lo: u32, hi: u32, face: u32, seam: bool }
    let mut emap = vec![NONE; n_edges as usize]; let mut es: Vec<E> = Vec::with_capacity(nodes.len() / 2 + 16); let mut oi = 0u32;
    for f in 0..face_src.len() {
        while f >= face_end[oi as usize] { oi += 1; }
        let (s, e) = (m.face_offsets[f] as usize, m.face_offsets[f + 1] as usize); let face = w.ops[oi as usize].f0 + face_src[f];
        for c in s..e {
            let d = if c + 1 == e { s } else { c + 1 }; let x = &mut emap[eids[c] as usize];
            if *x == NONE {
                *x = es.len() as u32; let id = eids[c] as usize; let from = if id < a.edge_src.len() { a.edge_src[id] } else { src.get(&pair(nodes[c], nodes[d])).copied().unwrap_or(NONE) };
                let op = if from == NONE { oi } else { w.ops.partition_point(|o| o.e0 <= from) as u32 - 1 };
                es.push(E { ends: [m.corner_vert[c], m.corner_vert[d]], src: if from == NONE { NONE } else { from - w.ops[op as usize].e0 }, op, uses: 1, lo: oi, hi: oi, face, seam: false });
            } else { let y = &mut es[*x as usize]; y.uses += 1; y.lo = y.lo.min(oi); y.hi = y.hi.max(oi); y.seam |= y.face != face; }
        }
    }
    let mut eorder: Vec<u32> = (0..es.len() as u32).collect(); if nops > 1 { eorder.sort_by_key(|&i| es[i as usize].op); }
    let mut enew = vec![0u32; es.len()]; for (i, &e) in eorder.iter().enumerate() { enew[e as usize] = i as u32; }
    m.edges = eorder.iter().map(|&e| es[e as usize].ends).collect(); m.corner_edge = eids.par_iter().with_min_len(8192).map(|&e| enew[emap[e as usize] as usize]).collect();
    let edge_src: Vec<u32> = eorder.iter().map(|&e| es[e as usize].src).collect(); let edge_end: Vec<usize> = { let mut v = vec![0; nops]; for e in &es { v[e.op as usize] += 1; } let mut s = 0; v.iter().map(|x| { s += x; s }).collect() };
    rep.open_edges = es.iter().filter(|e| e.uses == 1).count(); rep.non_manifold_edges = es.iter().filter(|e| e.uses > 2).count();

    crate::lap("edges");
    // Attributes by name; the first operand that has one settles its type. Special ones are made below.
    let mut names: Vec<(&String, Domain, AttrData)> = vec![]; const OWN: [&str; 4] = ["material_index", "xen_cut_edge", "xen_cut_id", "xen_cut_face"];
    for o in &w.ops { for (n, x) in &o.mesh.attributes { if !OWN.contains(&n.as_str()) && !names.iter().any(|y| y.0 == n) { names.push((n, x.domain, x.data.empty_like())); } } }
    let built: Vec<(String, Attribute)> = names.into_par_iter().map(|(n, domain, mut data)| {
        let (from, end, mix): (&[u32], &[usize], Option<&[(u32, Mix)]>) = match domain { Domain::Point => (&vert_src, &vert_end, Some(&vmixed)), Domain::Edge => (&edge_src, &edge_end, None), Domain::Face => (&face_src, &face_end, None), Domain::Corner => (&corner_src, &corner_end, Some(&mixed)) };
        let kind = std::mem::discriminant(&data);
        for (i, o) in w.ops.iter().enumerate() {
            let s = if i == 0 { 0 } else { end[i - 1] }; let e = end[i]; if s == e { continue; }
            match o.mesh.attributes.get(n) {
                Some(x) if x.domain == domain && std::mem::discriminant(&x.data) == kind => {
                    let mut part = x.data.gather(&from[s..e]);
                    if let Some(l) = mix { let l = &l[l.partition_point(|x| (x.0 as usize) < s)..l.partition_point(|x| (x.0 as usize) < e)]; if !l.is_empty() { let v = x.data.mix(&l.iter().map(|x| x.1.clone()).collect::<Vec<_>>()); scatter(&mut part, l, s, v); } }
                    data.append(&part);
                }
                _ => data.resize(e),
            }
        }
        if n == "custom_normal" { if let AttrData::Float3(v) = &mut data { for f in 0..turned.len() { if turned[f] { for x in &mut v[m.face_offsets[f] as usize..m.face_offsets[f + 1] as usize] { *x = -*x; } } } if let Some(l) = mix { for x in l { let y = &mut v[x.0 as usize]; *y = y.normalize_or_zero(); } } } }
        (n.clone(), Attribute { domain, data })
    }).collect();
    m.attributes.extend(built);
    for o in &w.ops { for u in &o.mesh.uv_maps { if !m.uv_maps.contains(u) && m.uv(u).is_some() { m.uv_maps.push(u.clone()); } } }

    crate::lap("attributes");
    // Materials.
    let any_slots = w.ops.iter().any(|o| !o.mesh.materials.is_empty()); m.materials = mesh0.materials.clone(); if any_slots && m.materials.is_empty() { m.materials.push(None); }
    let slots0 = m.materials.len(); let mut index: Vec<i32> = Vec::with_capacity(face_src.len());
    for (i, o) in w.ops.iter().enumerate() {
        let map: Vec<i32> = if i == 0 { (0..slots0 as i32).collect() } else { o.mesh.materials.iter().enumerate().map(|(k, x)| { let at = m.materials.iter().position(|y| y == x).unwrap_or_else(|| { m.materials.push(*x); m.materials.len() - 1 }); (if opt.material_transfer { at } else if k < slots0 { k } else { 0 }) as i32 }).collect() };
        let ix = o.mesh.ints("material_index", Domain::Face); let r = if i == 0 { 0 } else { face_end[i - 1] }..face_end[i];
        index.extend(face_src[r].iter().map(|&f| { let k = ix.map_or(0, |v| v[f as usize]); if !any_slots || i == 0 { k } else { map.get(k.max(0) as usize).copied().unwrap_or(0) } }));
    }
    if index.iter().any(|&i| i != 0) || mesh0.attr("material_index").is_some() { m.set_attr("material_index", Domain::Face, AttrData::Int(index))?; }

    // Vertex groups by name.
    if w.ops.iter().any(|o| !o.mesh.vertex_groups.is_empty()) {
        let mut l = vmixed.iter().peekable();
        for (i, o) in w.ops.iter().enumerate() {
            let s = &*o.mesh; let g: Vec<u16> = s.vertex_groups.iter().map(|n| m.vertex_groups.iter().position(|x| x == n).unwrap_or_else(|| { m.vertex_groups.push(n.clone()); m.vertex_groups.len() - 1 }) as u16).collect();
            for v in if i == 0 { 0 } else { vert_end[i - 1] }..vert_end[i] {
                let mut out = VertWeights::new(); let mut add = |v: u32, k: f32| if let Some(x) = s.weights.get(v as usize) { for &(j, y) in x { let Some(&j) = g.get(j as usize) else { continue }; match out.iter_mut().find(|z| z.0 == j) { Some(z) => z.1 += y * k, None => out.push((j, y * k)) } } };
                if vert_src[v] != NONE { add(vert_src[v], 1.0); } else if let Some((_, mx)) = l.next_if(|x| x.0 as usize == v) { let t: f32 = mx.iter().map(|x| x.1).sum(); for &(c, k) in mx { add(c, k / t.max(1e-20)); } }
                m.weights.push(out);
            }
        }
    }
    if opt.mark_cuts {
        let cut: Vec<(bool, i32)> = eorder.iter().map(|&e| { let e = &es[e as usize]; if e.lo != e.hi || (e.src == NONE && e.seam) { (true, e.hi as i32 - 1) } else { (false, -1) } }).collect();
        // Seams of earlier booleans stay marked, without an id: that would name a cutter of another call.
        let old: Vec<Option<&[bool]>> = w.ops.iter().map(|o| o.mesh.bools("xen_cut_edge", Domain::Edge)).collect();
        let marks: Vec<bool> = eorder.iter().zip(&cut).map(|(&e, c)| { let e = &es[e as usize]; c.0 || (e.src != NONE && old[e.op as usize].is_some_and(|v| v[e.src as usize])) }).collect();
        rep.cut_edges = cut.iter().filter(|c| c.0).count();
        m.set_attr("xen_cut_edge", Domain::Edge, AttrData::Bool(marks))?; m.set_attr("xen_cut_id", Domain::Edge, AttrData::Int(cut.iter().map(|c| c.1).collect()))?;
        let mut v = Vec::with_capacity(face_src.len()); for (i, &e) in face_end.iter().enumerate() { v.resize(e, i as i32 - 1); } m.set_attr("xen_cut_face", Domain::Face, AttrData::Int(v))?;
    }
    crate::lap("materials, marks");
    // Last look at the rebuilt faces, on their final 32-bit positions.
    let left: Vec<(usize, usize)> = polys.par_iter().enumerate().with_min_len(32).map(|(i, p)| {
        if !p.nodes.iter().any(|&n| cx.foreign(p.op, n)) { return (0, 0); }
        let against = cx.newell(&p.nodes).dot(cx.face_normal(p.op, p.face)) * if p.flip { -1.0 } else { 1.0 } <= 0.0; let bad = match &bad { Some(b) => b[i] as usize, None => cx.flat(&p.nodes) };
        ((cx.width(&p.nodes) <= tol) as usize, if against { p.nodes.len() - 2 } else { bad })
    }).collect();
    for (s, b) in left { rep.slivers += s; rep.backward_tris += b; }
    Ok((m, rep))
}

/// part[at - start] = values, for each entry of `l`.
fn scatter(part: &mut AttrData, l: &[(u32, Mix)], start: usize, v: AttrData) {
    macro_rules! go { ($($k:ident),*) => { match (part, v) { $((AttrData::$k(p), AttrData::$k(v)) => for (x, y) in l.iter().zip(v) { p[x.0 as usize - start] = y; },)* _ => {} } } }
    go!(Bool, Int, Float, Float2, Float3, Color, ByteColor, Quat, Str)
}
