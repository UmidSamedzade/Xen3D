//! How elements touch each other, and fields that look at other elements: accumulated, averaged, blurred, taken from an index.
use super::inputs::row;
use crate::{field::*, geo::*, run::*, value::*};
use rayon::prelude::*;
use std::{cmp::Reverse, collections::BinaryHeap};
use xen_core::*;
use xen_mesh::edit::Csr;

fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> { (0..n).into_par_iter().with_min_len(1024).map(f).collect() }
/// Of the things around an element (corners of a face, edges of a vertex ...) the one at a place in the order of weights, and how many there are.
fn around(n: &mut N, key: &str, of: Dom, things: Dom, get: impl Fn(&Eval, usize) -> Option<Vec<u32>> + Send + Sync + 'static, size: impl Fn(&Eval, usize) -> i32 + Send + Sync + 'static) -> Result<()> {
    let (at, w, k) = (n.fld(key)?, n.fld("Weights")?, n.fld("Sort Index")?); let plain = matches!(w.op, Op::Const(_)); let at2 = at.clone();
    let first = whole1(Ty::I, move |e| {
        let o = e.on(of); let total = o.n; if total == 0 { return Ok(Col::I(vec![0])); } let (at, k) = (e.ints(&at)?, e.ints(&k)?); let w = if plain { vec![] } else { e.on(things).floats(&w)? };
        Ok(Col::I((0..at.len()).map(|i| { let a = at[i]; if a < 0 || a as usize >= total { return 0; } let Some(mut l) = get(&o, a as usize) else { return 0 }; if l.is_empty() { return 0; } if !plain { l.sort_by(|a, b| w[*a as usize].total_cmp(&w[*b as usize])); } l[k[i].rem_euclid(l.len() as i32) as usize] as i32 }).collect()))
    });
    let count = whole1(Ty::I, move |e| { let o = e.on(of); let at = e.ints(&at2)?; Ok(Col::I(at.iter().map(|a| if *a < 0 || *a as usize >= o.n { 0 } else { size(&o, *a as usize) }).collect())) }); n.out_at(0, first)?; n.out_at(1, count)
}
/// A number looked up in a list made from the mesh; 0 outside.
fn look(n: &mut N, key: &str, f: impl Fn(&MeshV, usize) -> i32 + Send + Sync + 'static) -> Result<Fld> { let at = n.fld(key)?; Ok(whole1(Ty::I, move |e| { let Some(m) = e.mesh() else { return Ok(Col::I(vec![0])) }; let at = e.ints(&at)?; let len = m.m.corners_len(); Ok(Col::I(at.iter().map(|a| if *a < 0 || *a as usize >= len { 0 } else { f(m, *a as usize) }).collect())) })) }
fn outs(n: &mut N, f: Vec<Fld>) -> Result<bool> { for (i, f) in f.into_iter().enumerate() { n.out_at(i, f)?; } Ok(true) }

type Groups = Option<(Vec<u32>, usize)>;
/// Groups as numbers without gaps, in order of value. None: one group.
pub fn groups(e: &Eval, g: &Fld) -> Result<Groups> {
    let c = e.get(g)?; let v = i32::get(&c); if v.len() == 1 { return Ok(None); } let mut s = v.to_vec(); s.par_sort_unstable(); s.dedup(); if s.len() < 2 { return Ok(None); } let (lo, hi) = (s[0] as i64, s[s.len() - 1] as i64);
    let m = if hi - lo < 4 * v.len() as i64 + 64 { let mut t = vec![0u32; (hi - lo) as usize + 1]; for (k, x) in s.iter().enumerate() { t[(*x as i64 - lo) as usize] = k as u32; } v.par_iter().map(|x| t[(*x as i64 - lo) as usize]).collect() } else { v.par_iter().map(|x| s.binary_search(x).unwrap_or(0) as u32).collect() }; Ok(Some((m, s.len())))
}
trait Acc: Elem + Copy { fn plus(a: Self, b: Self) -> Self; }
impl Acc for f32 { fn plus(a: f32, b: f32) -> f32 { a + b } }
impl Acc for i32 { fn plus(a: i32, b: i32) -> i32 { a.wrapping_add(b) } }
impl Acc for Vec3 { fn plus(a: Vec3, b: Vec3) -> Vec3 { a + b } }
impl Acc for Mat4 { fn plus(a: Mat4, b: Mat4) -> Mat4 { a * b } }
fn accumulate<T: Acc>(v: &[T], g: &Groups) -> [Vec<T>; 3] {
    let n = v.len(); let (mut lead, mut trail) = (Vec::with_capacity(n), Vec::with_capacity(n)); let mut s = vec![T::zero(); g.as_ref().map_or(1, |g| g.1)]; for (i, x) in v.iter().enumerate() { let k = g.as_ref().map_or(0, |g| g.0[i] as usize); trail.push(s[k]); s[k] = T::plus(s[k], *x); lead.push(s[k]); }
    let total = match g { None => vec![s[0]], Some(g) => g.0.iter().map(|k| s[*k as usize]).collect() }; [lead, trail, total]
}
/// Elements of each group, in order.
pub fn by_group(n: usize, g: &Groups) -> Vec<Vec<u32>> { match g { None => vec![(0..n as u32).collect()], Some((g, k)) => { let mut o = vec![vec![]; *k]; for (i, x) in g.iter().enumerate() { o[*x as usize].push(i as u32); } o } } }
fn spread(c: Col, g: &Groups) -> Col { match g { None => c, Some((g, _)) => c.take(g) } }
fn median(v: &mut [f32]) -> f32 { let n = v.len(); if n == 0 { return 0.0; } v.sort_unstable_by(f32::total_cmp); if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) * 0.5 } }
/// A summary per group, for each axis on its own.
fn axes(v: &Col, l: &[Vec<u32>], f: impl Fn(&mut Vec<f32>) -> f32 + Sync) -> Col { match v { Col::V(v) => Col::V(l.par_iter().map(|g| Vec3::from_array(std::array::from_fn(|a| f(&mut g.iter().map(|i| v[*i as usize][a]).collect())))).collect()), o => { let v = f32::get(o); Col::F(l.par_iter().map(|g| f(&mut g.iter().map(|i| v[*i as usize]).collect())).collect()) } } }

/// Neighbours of the elements of a domain.
pub fn near(e: &Eval) -> Option<Csr> {
    let csr = |n: usize, f: &(dyn Fn(usize) -> Vec<u32> + Sync)| { let l = par(n, f); let mut c = Csr { start: vec![0], items: vec![] }; for v in l { c.items.extend(v); c.start.push(c.items.len() as u32); } c };
    match e.part {
        Part::Mesh(m) => { let m = *m; Some(match e.dom {
            Dom::Point => { let v = m.vert_edges(); let mut c = Csr { start: v.start.clone(), items: vec![0; v.items.len()] }; for i in 0..e.n { for k in v.start[i] as usize..v.start[i + 1] as usize { let q = m.m.edges[v.items[k] as usize]; c.items[k] = if q[0] == i as u32 { q[1] } else { q[0] }; } } c }
            Dom::Edge => { let v = m.vert_edges(); csr(e.n, &|i| { let q = m.m.edges[i]; q.iter().flat_map(|p| row(v, *p as usize)).copied().filter(|x| *x != i as u32).collect() }) }
            Dom::Face => { let ec = m.edge_corners(); let cf = m.corner_face(); csr(e.n, &|f| m.m.face(f).flat_map(|c| row(ec, m.m.corner_edge[c] as usize)).map(|c| cf[*c as usize]).filter(|g| *g != f as u32).collect()) }
            _ => { let cf = m.corner_face(); csr(e.n, &|c| { let r = m.m.face(cf[c] as usize); vec![if c == r.start { r.end - 1 } else { c - 1 } as u32, if c + 1 == r.end { r.start } else { c + 1 } as u32] }) }
        }) }
        Part::Curves(c) if e.dom == Dom::Point => { let cyc = c.cyclic(); let own = c.owner(); Some(csr(e.n, &|i| { let k = own[i] as usize; let r = c.span(k); let mut o = vec![]; if i > r.start { o.push(i as u32 - 1); } else if cyc[k] && r.len() > 1 { o.push(r.end as u32 - 1); } if i + 1 < r.end { o.push(i as u32 + 1); } else if cyc[k] && r.len() > 1 { o.push(r.start as u32); } o })) }
        _ => None,
    }
}
fn blur(e: &Eval, v: &Fld, it: i32, w: &Fld) -> Result<Col> {
    let c = e.full(v)?; let Some(near) = near(e) else { return Ok(c) }; let w = e.floats(w)?; if e.n == 0 { return Ok(c); }
    fn go<T: Copy + Send + Sync>(v: Vec<T>, near: &Csr, w: &[f32], it: i32, add: impl Fn(T, T, f32) -> T + Sync, div: impl Fn(T, f32) -> T + Sync) -> Vec<T> { let mut v = v; for _ in 0..it { v = par(v.len(), |i| { let (mut s, mut t) = (v[i], 1.0f32); for j in row(near, i) { s = add(s, v[*j as usize], w[i]); t += w[i]; } if t != 0.0 { div(s, t) } else { v[i] } }); } v }
    Ok(match c { Col::F(v) => Col::F(go(v, &near, &w, it, |a, b, w| a + b * w, |a, t| a / t)), Col::V(v) => Col::V(go(v, &near, &w, it, |a, b, w| a + b * w, |a, t| a / t)), Col::C(v) => Col::C(go(v, &near, &w, it, |a, b, w| a + b * w, |a, t| a / t)), Col::I(v) => { let f: Vec<f32> = v.iter().map(|x| *x as f32).collect(); Col::I(go(f, &near, &w, it, |a, b, w| a + b * w, |a, t| a / t).iter().map(|x| x.round() as i32).collect()) } o => o })
}

#[derive(PartialEq)]
struct Way(f32, u32);
impl Eq for Way {}
impl PartialOrd for Way { fn partial_cmp(&self, o: &Way) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for Way { fn cmp(&self, o: &Way) -> std::cmp::Ordering { self.0.total_cmp(&o.0).then(self.1.cmp(&o.1)) } }
/// From each vertex the next one on the cheapest way to an end, and what the way costs.
fn shortest(e: &Eval, end: &Fld, cost: &Fld) -> Result<Option<(Vec<i32>, Vec<f32>)>> {
    let Some(m) = e.mesh() else { return Ok(None) }; let ends = e.on(Dom::Point).bools(end)?; let cost = e.on(Dom::Edge).floats(cost)?; let n = ends.len(); let (mut next, mut dist) = (vec![-1i32; n], vec![f32::MAX; n]);
    let mut q = BinaryHeap::new(); let mut done = vec![false; n]; for i in 0..n { if ends[i] { dist[i] = 0.0; q.push(Reverse(Way(0.0, i as u32))); } } let ve = m.vert_edges();
    while let Some(Reverse(Way(d, v))) = q.pop() { if std::mem::replace(&mut done[v as usize], true) { continue; } for &x in row(ve, v as usize) { let q2 = m.m.edges[x as usize]; let o = if q2[0] == v { q2[1] } else { q2[0] } as usize; if done[o] { continue; } let c = d + cost[x as usize].max(0.0); if c < dist[o] { dist[o] = c; next[o] = v as i32; q.push(Reverse(Way(c, o as u32))); } } }
    for i in 0..n { if next[i] < 0 { next[i] = i as i32; if !ends[i] { dist[i] = 0.0; } } } Ok(Some((next, dist)))
}
/// The vertices along each path that starts at a selected vertex.
pub fn paths(e: &Eval, start: &Fld, next: &Fld) -> Result<Vec<Vec<u32>>> {
    let p = e.on(Dom::Point); let (s, next) = (p.bools(start)?, p.ints(next)?); let n = p.n; let ok = |i: i32| i >= 0 && (i as usize) < n;
    Ok((0..n).into_par_iter().with_min_len(256).filter(|i| s[*i] && ok(next[*i]) && next[*i] as usize != *i).map(|i| { let mut l = vec![i as u32]; let mut seen = std::collections::HashSet::from([i as u32]); let mut at = next[i]; while ok(at) && seen.insert(at as u32) { l.push(at as u32); at = next[at as usize]; } l }).collect())
}
/// Unions of points; a cluster goes by its lowest member.
pub struct Join(Vec<u32>);
impl Join {
    pub fn new(n: usize) -> Self { Self((0..n as u32).collect()) }
    pub fn root(&mut self, mut i: u32) -> u32 { while self.0[i as usize] != i { let g = self.0[self.0[i as usize] as usize]; self.0[i as usize] = g; i = g; } i }
    pub fn join(&mut self, a: u32, b: u32) -> bool { let (a, b) = (self.root(a), self.root(b)); if a != b { self.0[a.max(b) as usize] = a.min(b); } a != b }
}

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let out: Fld = match id {
        "GeometryNodeCornersOfFace" => { around(n, "Face Index", Dom::Face, Dom::Corner, |e, i| e.mesh().map(|m| m.m.face(i).map(|c| c as u32).collect()), |e, i| e.mesh().map_or(0, |m| m.m.face(i).len() as i32))?; return Ok(true); }
        "GeometryNodeCornersOfVertex" => { around(n, "Vertex Index", Dom::Point, Dom::Corner, |e, i| e.mesh().map(|m| row(m.vert_corners(), i).to_vec()), |e, i| e.mesh().map_or(0, |m| row(m.vert_corners(), i).len() as i32))?; return Ok(true); }
        "GeometryNodeCornersOfEdge" => { around(n, "Edge Index", Dom::Edge, Dom::Corner, |e, i| e.mesh().map(|m| row(m.edge_corners(), i).to_vec()), |e, i| e.mesh().map_or(0, |m| row(m.edge_corners(), i).len() as i32))?; return Ok(true); }
        "GeometryNodeEdgesOfVertex" => { around(n, "Vertex Index", Dom::Point, Dom::Edge, |e, i| e.mesh().map(|m| row(m.vert_edges(), i).to_vec()), |e, i| e.mesh().map_or(0, |m| row(m.vert_edges(), i).len() as i32))?; return Ok(true); }
        "GeometryNodePointsOfCurve" => { around(n, "Curve Index", Dom::Curve, Dom::Point, |e, i| e.curves().map(|c| c.span(i).map(|p| p as u32).collect()), |e, i| e.curves().map_or(0, |c| c.span(i).len() as i32))?; return Ok(true); }
        "GeometryNodeEdgesOfCorner" => { let f = vec![look(n, "Corner Index", |m, c| m.m.corner_edge[c] as i32)?, look(n, "Corner Index", |m, c| m.m.corner_edge[m.prev(c)] as i32)?]; return outs(n, f); }
        "GeometryNodeFaceOfCorner" => { let f = vec![look(n, "Corner Index", |m, c| m.corner_face()[c] as i32)?, look(n, "Corner Index", |m, c| (c - m.m.face(m.corner_face()[c] as usize).start) as i32)?]; return outs(n, f); }
        "GeometryNodeVertexOfCorner" => look(n, "Corner Index", |m, c| m.m.corner_vert[c] as i32)?,
        "GeometryNodeOffsetCornerInFace" => { let (at, o) = (n.fld("Corner Index")?, n.fld("Offset")?); whole1(Ty::I, move |e| { let Some(m) = e.mesh() else { return Ok(Col::I(vec![0])) }; let (at, o) = (e.ints(&at)?, e.ints(&o)?); let len = m.m.corners_len(); Ok(Col::I((0..at.len()).map(|i| { if at[i] < 0 || at[i] as usize >= len { return 0; } let r = m.m.face(m.corner_face()[at[i] as usize] as usize); r.start as i32 + (at[i] - r.start as i32 + o[i]).rem_euclid(r.len() as i32) }).collect())) }) }
        "GeometryNodeOffsetPointInCurve" => {
            let (at, o) = (n.fld("Point Index")?, n.fld("Offset")?);
            let f = whole(&[Ty::B, Ty::I], move |e| { let Some(c) = e.curves() else { return Ok(vec![Col::B(vec![false]), Col::I(vec![0])]) }; let (at, o) = (e.ints(&at)?, e.ints(&o)?); let own = c.owner(); let cyc = c.cyclic();
                let r: Vec<(bool, i32)> = (0..at.len()).map(|i| { let a = at[i].clamp(0, own.len() as i32 - 1); let k = own[a as usize] as usize; let r = c.span(k); let p = a.wrapping_add(o[i]); if cyc[k] { (true, r.start as i32 + (p - r.start as i32).rem_euclid(r.len() as i32)) } else { (a == at[i] && p >= r.start as i32 && p < r.end as i32, p) } }).collect(); Ok(vec![Col::B(r.iter().map(|x| x.0).collect()), Col::I(r.iter().map(|x| x.1).collect())]) }); return outs(n, f);
        }
        "GeometryNodeCurveOfPoint" => { let at = n.fld("Point Index")?; let f = whole(&[Ty::I, Ty::I], move |e| { let Some(c) = e.curves() else { return Ok(vec![Col::I(vec![0]), Col::I(vec![0])]) }; let at = e.ints(&at)?; let own = c.owner(); let r: Vec<(i32, i32)> = at.iter().map(|a| if *a < 0 || *a as usize >= own.len() { (0, 0) } else { let k = own[*a as usize]; (k as i32, *a - c.offsets[k as usize] as i32) }).collect(); Ok(vec![Col::I(r.iter().map(|x| x.0).collect()), Col::I(r.iter().map(|x| x.1).collect())]) }); return outs(n, f); }
        "GeometryNodeFieldAtIndex" => { let (v, at, d) = (n.fld("Value")?, n.fld("Index")?, n.prop("domain")); if d == "LAYER" { n.out_at(0, konst(Col::none(v.ty)))?; return Ok(true); } let d = Dom::parse(d)?; whole1(v.ty, move |e| { let o = e.on(d); if o.n == 0 { return Ok(Col::none(v.ty)); } Ok(o.full(&v)?.take_or_zero(&e.ints(&at)?)) }) }
        "GeometryNodeFieldOnDomain" => { // Layers are of drawings, which nothing here has.
            let (v, d) = (n.fld("Value")?, n.prop("domain")); if matches!(v.op, Op::Const(_)) { v } else if d == "LAYER" { konst(Col::none(v.ty)) } else { let d = Dom::parse(d)?; whole1(v.ty, move |e| if d == e.dom { Ok((*e.get(&v)?).clone()) } else { let o = e.on(d); if o.n == 0 { return Ok(Col::none(v.ty)); } Ok(e.adapt(&o.full(&v)?, d, e.dom)) }) } }
        "GeometryNodeAccumulateField" => {
            let (v, g, d) = (n.fld("Value")?, n.fld("Group Index")?, n.dom()?);
            let f = whole(&[v.ty; 3], move |e| { let o = e.on(d); if o.n == 0 { return Ok(vec![Col::zeros(v.ty, 1); 3]); } let c = o.full(&v)?; let g = groups(&o, &g)?; fn go<T: Acc>(v: &Col, g: &Groups) -> Vec<Col> { accumulate(T::get(v), g).into_iter().map(T::put).collect() }
                let r = match v.ty { Ty::F => go::<f32>(&c, &g), Ty::I => go::<i32>(&c, &g), Ty::V => go::<Vec3>(&c, &g), Ty::M => go::<Mat4>(&c, &g), _ => return Err(XenError::invalid("this type cannot be accumulated")) }; Ok(r.into_iter().map(|c| back(e, c, d)).collect()) }); return outs(n, f);
        }
        "GeometryNodeFieldAverage" | "GeometryNodeFieldVariance" => {
            let var = id == "GeometryNodeFieldVariance"; let (v, g, d) = (n.fld("Value")?, n.fld("Group Index")?, n.dom()?); let ty = v.ty; fn mean(v: &[f32]) -> f32 { v.iter().sum::<f32>() / v.len() as f32 } fn variance(v: &mut [f32]) -> f32 { let m = mean(v); v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32 }
            let f = whole(&[ty; 2], move |e| { let o = e.on(d); if o.n == 0 { return Ok(vec![Col::zeros(ty, 1); 2]); } let c = o.full(&v)?; let g = groups(&o, &g)?; let l = by_group(o.n, &g);
                let r = if var { [axes(&c, &l, |v| variance(v).sqrt()), axes(&c, &l, |v| variance(v))] } else { [axes(&c, &l, |v| mean(v)), axes(&c, &l, |v| median(v))] }; Ok(r.into_iter().map(|c| back(e, spread(c, &g), d)).collect()) }); return outs(n, f);
        }
        "GeometryNodeFieldMinAndMax" => {
            let (v, g, d) = (n.fld("Value")?, n.fld("Group Index")?, n.dom()?); let ty = v.ty;
            let f = whole(&[ty; 2], move |e| { let o = e.on(d); if o.n == 0 { return Ok(vec![Col::zeros(ty, 1); 2]); } let c = o.full(&v)?; let g = groups(&o, &g)?; let l = by_group(o.n, &g);
                let r = if let Col::I(v) = &c { [false, true].map(|m| Col::I(l.iter().map(|g| { let i = g.iter().map(|i| v[*i as usize]); if m { i.max() } else { i.min() }.unwrap_or(0) }).collect())) } else { [axes(&c, &l, |v| v.iter().copied().fold(f32::MAX, f32::min)), axes(&c, &l, |v| v.iter().copied().fold(f32::MIN, f32::max))] }; Ok(r.into_iter().map(|c| back(e, spread(c, &g), d)).collect()) }); return outs(n, f);
        }
        "GeometryNodeBlurAttribute" => { let (v, i, w) = (n.fld("Value")?, n.i32("Iterations")?, n.fld("Weight")?); if i <= 0 { v } else { whole1(v.ty, move |e| blur(e, &v, i, &w)) } }
        "GeometryNodeInputShortestEdgePaths" => { let (a, b) = (n.fld("End Vertex")?, n.fld("Edge Cost")?); let f = whole(&[Ty::I, Ty::F], move |e| Ok(match shortest(e, &a, &b)? { Some((x, y)) => vec![e.adapt(&Col::I(x), Dom::Point, e.dom), e.adapt(&Col::F(y), Dom::Point, e.dom)], None => vec![Col::I(vec![0]), Col::F(vec![0.0])] })); return outs(n, f); }
        "GeometryNodeEdgePathsToSelection" => { let (a, b) = (n.fld("Start Vertices")?, n.fld("Next Vertex Index")?); whole1(Ty::B, move |e| { let Some(m) = e.mesh() else { return Ok(Col::B(vec![false])) }; let p = e.on(Dom::Point); let (s, next) = (p.bools(&a)?, p.ints(&b)?); let n = p.n; let mut on = vec![false; n]; for i in 0..n { if !s[i] { continue; } let mut at = i as i32; while at >= 0 && (at as usize) < n && !std::mem::replace(&mut on[at as usize], true) { at = next[at as usize]; } }
            Ok(e.adapt(&Col::B(m.m.edges.iter().map(|q| { let (a, b) = (q[0] as usize, q[1] as usize); on[a] && on[b] && (next[a] == b as i32 || next[b] == a as i32) }).collect()), Dom::Edge, e.dom)) }) }
        "GeometryNodeMeshFaceSetBoundaries" => { let g = n.fld("Face Set")?; whole1(Ty::B, move |e| { let Some(m) = e.mesh() else { return Ok(Col::B(vec![false])) }; let g = e.on(Dom::Face).ints(&g)?; let (ec, cf) = (m.edge_corners(), m.corner_face()); Ok(e.adapt(&Col::B(par(m.m.edges_len(), |i| { let c = row(ec, i); c.iter().any(|x| g[cf[*x as usize] as usize] != g[cf[c[0] as usize] as usize]) })), Dom::Edge, e.dom)) }) }
        "GeometryNodeEdgesToFaceGroups" => { let b = n.fld("Boundary Edges")?; whole1(Ty::I, move |e| { let Some(m) = e.mesh() else { return Ok(Col::I(vec![0])) }; let b = e.on(Dom::Edge).bools(&b)?; let (ec, cf) = (m.edge_corners(), m.corner_face()); let mut j = Join::new(m.m.faces_len()); for i in 0..b.len() { if !b[i] { for w in row(ec, i).windows(2) { j.join(cf[w[0] as usize], cf[w[1] as usize]); } } }
            let mut num = vec![-1; m.m.faces_len()]; let mut k = 0; let r = (0..num.len() as u32).map(|f| { let r = j.root(f) as usize; if num[r] < 0 { num[r] = k; k += 1; } num[r] }).collect(); Ok(e.adapt(&Col::I(r), Dom::Face, e.dom)) }) }
        "GeometryNodeClusterByDistance" => { let (s, p, d, g) = (n.fld("Selection")?, n.fld("Position")?, n.f32("Distance")?.max(0.0), n.fld("Group ID")?); whole1(Ty::I, move |e| { let (s, p, g) = (e.picked(&s)?, e.vecs(&p)?, e.ints(&g)?); Ok(Col::I(super::mesh_ops::clusters(&p, &s, d, Some(&g)).into_iter().map(|x| x as i32).collect())) }) }
        "GeometryNodeClusterByConnected" => { let (s, p, d) = (n.fld("Selection")?, n.fld("Position")?, n.f32("Distance")?.max(0.0)); whole1(Ty::I, move |e| { let Some(m) = e.mesh() else { return Ok(Col::I((0..e.n as i32).collect())) }; let q = e.on(Dom::Point); let (s, p) = (q.picked(&s)?, q.vecs(&p)?); Ok(e.adapt(&Col::I(super::mesh_ops::connected(m.m, &p, &s, d).into_iter().map(|x| x as i32).collect()), Dom::Point, e.dom)) }) }
        _ => return Ok(false),
    };
    n.out_at(0, out)?; Ok(true)
}
fn back(e: &Eval, c: Col, d: Dom) -> Col { if d == e.dom || c.len() == 1 { c } else { e.adapt(&c, d, e.dom) } }
