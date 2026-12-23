//! Operations on whole meshes: extrude, dual, split, subdivide, triangulate, scale, merge, boolean, bevel, hull, UV maps.
use super::{attrs::{on, Comp}, inputs::{normal, row}, topo::Join};
use crate::{field::*, geo::*, run::*, value::*};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::*;
use xen_mesh::ops;
use xen_modify::{bevel, subsurf, util::{mix_weights, Src}};

type Mix = SmallVec<[(u32, f32); 4]>;
fn one(i: u32) -> Mix { [(i, 1.0)].into_iter().collect() }
fn evenly(i: impl IntoIterator<Item = u32>) -> Mix { let mut m: Mix = i.into_iter().map(|i| (i, 1.0)).collect(); let k = 1.0 / m.len().max(1) as f32; for x in &mut m { x.1 = k; } m }

/// For each point the one it joins: in their order each point that has not joined takes the later ones within reach, its own group only.
pub fn clusters(p: &[Vec3], sel: &[u32], d: f32, g: Option<&[i32]>) -> Vec<u32> {
    if let Some(g) = g && sel.iter().any(|i| g[*i as usize] != g[sel[0] as usize]) { let mut by: std::collections::BTreeMap<i32, Vec<u32>> = Default::default(); for i in sel { by.entry(g[*i as usize]).or_default().push(*i); } let mut to: Vec<u32> = (0..p.len() as u32).collect(); for l in by.values() { let q = gather(p, l); let all: Vec<u32> = (0..l.len() as u32).collect(); for (i, t) in clusters(&q, &all, d, None).into_iter().enumerate() { to[l[i] as usize] = l[t as usize]; } } return to; }
    let m = Mesh { positions: p.to_vec(), ..Default::default() }; ops::find_doubles(&m, if sel.len() == p.len() { None } else { Some(sel) }, d)
}
/// The same along edges alone: edge by edge, groups standing at the mean of their points.
pub fn connected(m: &Mesh, p: &[Vec3], sel: &[u32], d: f32) -> Vec<u32> {
    let mut ok = vec![false; p.len()]; for i in sel { ok[*i as usize] = true; } let mut j = Join::new(p.len()); let mut at: Vec<(Vec3, f32)> = p.iter().map(|p| (*p, 1.0)).collect();
    for e in &m.edges { if !ok[e[0] as usize] || !ok[e[1] as usize] { continue; } let (a, b) = (j.root(e[0]), j.root(e[1])); if a == b { continue; } let (a, b) = (a.min(b), a.max(b)); let ((x, k), (y, l)) = (at[a as usize], at[b as usize]); if x.distance(y) <= d { j.join(a, b); at[a as usize] = ((x * k + y * l) / (k + l), k + l); } } (0..p.len() as u32).map(|i| j.root(i)).collect()
}
/// The mesh with vertices joined, what is left standing at the mean of what became it. None: nothing joins.
pub fn weld(m: &Mesh, to: &[u32]) -> Result<Option<Mesh>> { let (l, back) = loose(m); Ok(weld_loose(&l, to)?.map(|mut o| { firm(&mut o, &back, 0.4999); o })) }
/// Whole numbers and truth values as fractions, so that they are averaged too; `firm` rounds them again.
fn loose(m: &Mesh) -> (Mesh, Vec<(String, bool)>) { let mut o = m.clone(); let mut l = vec![]; for (k, a) in o.attributes.iter_mut() { if k.starts_with('.') || matches!(k.as_str(), "id" | "material_index" | "sharp_edge" | "sharp_face") || a.domain == Domain::Face { continue; } let f: Vec<f32> = match &a.data { AttrData::Int(v) => v.iter().map(|x| *x as f32).collect(), AttrData::Bool(v) => v.iter().map(|x| *x as u8 as f32).collect(), _ => continue }; l.push((k.clone(), matches!(a.data, AttrData::Bool(_)))); a.data = AttrData::Float(f); } (o, l) }
/// `least`: a truth value is true above this share.
fn firm(m: &mut Mesh, l: &[(String, bool)], least: f32) { for (k, truth) in l { if let Some(a) = m.attributes.get_mut(k) && let AttrData::Float(v) = &a.data { a.data = if *truth { AttrData::Bool(v.iter().map(|x| *x > least).collect()) } else { AttrData::Int(v.iter().map(|x| x.round() as i32).collect()) }; } } }
fn weld_loose(m: &Mesh, to: &[u32]) -> Result<Option<Mesh>> {
    if to.iter().enumerate().all(|(i, t)| i as u32 == *t) { return Ok(None); } let mut l: Vec<Mix> = vec![Mix::new(); to.len()]; for (i, t) in to.iter().enumerate() { l[*t as usize].push((i as u32, 1.0)); } for (i, x) in l.iter_mut().enumerate() { if x.is_empty() { x.push((i as u32, 1.0)); } let k = 1.0 / x.len() as f32; for y in x.iter_mut() { y.1 = k; } }
    let mut o = m.clone(); let first: Vec<u32> = l.iter().map(|x| x[0].0).collect(); let src = Src::Mix(l); if let AttrData::Float3(p) = src.pull(&AttrData::Float3(m.positions.clone())) { o.positions = p; } for (k, a) in o.attributes.iter_mut() { if a.domain == Domain::Point { a.data = if k == "id" { a.data.gather(&first) } else { src.pull(&a.data) }; } } if !o.weights.is_empty() { o.weights = mix_weights(&m.weights, &src); } ops::weld_mean(&mut o, to)?;
    // Edges that fall together are averaged as well.
    if m.attributes.values().any(|a| a.domain == Domain::Edge) { let mut num = vec![0u32; to.len()]; let mut k = 0; for (i, t) in to.iter().enumerate() { if i as u32 == *t { num[i] = k; k += 1; } } let key = |a: u32, b: u32| (a.min(b), a.max(b)); let at: std::collections::HashMap<(u32, u32), u32> = o.edges.iter().enumerate().map(|(i, e)| (key(e[0], e[1]), i as u32)).collect(); let mut l = vec![Mix::new(); o.edges_len()]; for (i, e) in m.edges.iter().enumerate() { let e = e.map(|v| num[to[v as usize] as usize]); if e[0] != e[1] && let Some(j) = at.get(&key(e[0], e[1])) { l[*j as usize].push((i as u32, 1.0)); } } for x in &mut l { let k = 1.0 / x.len().max(1) as f32; for y in x.iter_mut() { y.1 = k; } } let src = Src::Mix(l); for (k, a) in &m.attributes { if a.domain == Domain::Edge && !matches!(k.as_str(), "sharp_edge") { o.attributes.insert(k.clone(), Attribute { domain: a.domain, data: src.pull(&a.data) }); } } }
    Ok(Some(o))
}

/// What each element comes from: nearly always one other, a few have a mixture.
#[derive(Default)]
struct Of { first: Vec<u32>, odd: Vec<(u32, Mix)> }
impl Of {
    fn same(n: usize) -> Self { Self { first: (0..n as u32).collect(), odd: vec![] } }
    fn len(&self) -> usize { self.first.len() }
    fn push(&mut self, m: Mix) { if m.len() != 1 { self.odd.push((self.first.len() as u32, m)); self.first.push(u32::MAX); } else { self.first.push(m[0].0); } }
    fn pull(&self, a: &AttrData, whole: bool) -> AttrData {
        if self.odd.is_empty() { return gathered(a, &self.first); } if whole { let mut l = self.first.clone(); for (i, m) in &self.odd { if let Some(x) = m.first() { l[*i as usize] = x.0; } } return gathered(a, &l); }
        let mut o = gathered(a, &self.first); let l: Vec<Mix> = self.odd.iter().map(|x| x.1.clone()).collect(); let m = mixed(a, &Src::Mix(l)); macro_rules! put { ($($k:ident)*) => { match (&mut o, m) { $((AttrData::$k(o), AttrData::$k(m)) => for ((i, _), v) in self.odd.iter().zip(m) { o[*i as usize] = v; },)* _ => {} } } } put!(Bool Int Float Float2 Float3 Quat ByteColor Color Str); o
    }
}
impl From<Vec<Mix>> for Of { fn from(l: Vec<Mix>) -> Self { let mut o = Self::default(); for m in l { o.push(m); } o } }
/// Values from these places, all threads at work when there are many.
fn gathered(a: &AttrData, ix: &[u32]) -> AttrData { if ix.len() < 1 << 16 { return a.gather(ix); } macro_rules! g { ($($k:ident)*) => { match a { $(AttrData::$k(v) => AttrData::$k(ix.par_iter().with_min_len(1 << 14).map(|i| v.get(*i as usize).cloned().unwrap_or_default()).collect()),)* } } } g!(Bool Int Float Float2 Float3 Quat ByteColor Color Str) }

/// New mesh from an old one, each element with what it comes from.
struct Grow<'a> { m: &'a Mesh, p: Vec<Vec3>, v: Vec<u32>, e: Vec<[u32; 2]>, em: Of, fo: Vec<u32>, cv: Vec<u32>, ce: Vec<u32>, cm: Of, fm: Of }
impl<'a> Grow<'a> {
    fn new(m: &'a Mesh) -> Self { Self { m, p: m.positions.clone(), v: (0..m.verts_len() as u32).collect(), e: m.edges.clone(), em: Of::same(m.edges_len()), fo: if m.face_offsets.is_empty() { vec![0] } else { m.face_offsets.clone() }, cv: m.corner_vert.clone(), ce: m.corner_edge.clone(), cm: Of::same(m.corners_len()), fm: Of::same(m.faces_len()) } }
    fn vert(&mut self, from: u32, p: Vec3) -> u32 { self.p.push(p); self.v.push(from); self.p.len() as u32 - 1 }
    fn edge(&mut self, a: u32, b: u32, m: Mix) -> u32 { self.e.push([a, b]); self.em.push(m); self.e.len() as u32 - 1 }
    fn face(&mut self, m: Mix, c: [(u32, u32, Mix); 4]) { for (v, e, m) in c { self.cv.push(v); self.ce.push(e); self.cm.push(m); } self.fo.push(self.cv.len() as u32); self.fm.push(m); }
    fn done(self) -> Mesh { from_sources(self.m, self.p, Src::One(self.v), self.e, self.em, self.fo, self.cv, self.ce, self.cm, self.fm) }
}
fn from_sources(m: &Mesh, p: Vec<Vec3>, v: Src, e: Vec<[u32; 2]>, es: impl Into<Of>, fo: Vec<u32>, cv: Vec<u32>, ce: Vec<u32>, cs: impl Into<Of>, fs: impl Into<Of>) -> Mesh {
    let (es, fs, cs) = (es.into(), fs.into(), cs.into()); let mut o = Mesh { name: m.name.clone(), positions: p, edges: e, face_offsets: if fo.len() > 1 { fo } else { vec![] }, corner_vert: cv, corner_edge: ce, uv_maps: m.uv_maps.clone(), active_uv: m.active_uv, active_render_uv: m.active_render_uv, active_color: m.active_color.clone(), materials: m.materials.clone(), vertex_groups: m.vertex_groups.clone(), custom: m.custom.clone(), ..Default::default() };
    let l: Vec<(&String, &Attribute)> = m.attributes.iter().collect(); let l: Vec<(String, Attribute)> = l.into_par_iter().map(|(k, a)| { let whole = k == "material_index"; let data = match a.domain { Domain::Point => mixed(&a.data, &v), Domain::Edge => es.pull(&a.data, whole), Domain::Face => fs.pull(&a.data, whole), Domain::Corner => cs.pull(&a.data, whole) }; (k.clone(), Attribute { domain: a.domain, data }) }).collect(); o.attributes.extend(l); if !m.weights.is_empty() { o.weights = mix_weights(&m.weights, &v); } o
}
/// Mixing as nodes do it: whole numbers rounded, truth values true if any is.
fn mixed(a: &AttrData, s: &Src) -> AttrData {
    let Src::Mix(l) = s else { return s.pull(a) }; match a {
        AttrData::Int(v) => AttrData::Int(l.par_iter().with_min_len(1024).map(|m| m.iter().map(|(i, w)| v[*i as usize] as f32 * w).sum::<f32>().round() as i32).collect()), AttrData::Bool(v) => AttrData::Bool(l.par_iter().with_min_len(1024).map(|m| m.iter().any(|(i, w)| *w > 0.0 && v[*i as usize])).collect()), a => a.mix(l) }
}

struct Pushed { m: Mesh, top: (Domain, Vec<bool>), side: (Domain, Vec<bool>) }
/// `sel`: chosen elements of the mode's domain; `off`: how far each of them moves.
fn extrude(mv: &MeshV, mode: &str, each: bool, sel: &[bool], off: &[Vec3]) -> Pushed {
    let m = mv.m; let (nv, ne, nf) = (m.verts_len(), m.edges_len(), m.faces_len()); let mut g = Grow::new(m); let tail = |n: usize, from: usize| (0..n).map(|i| i >= from).collect::<Vec<bool>>();
    match mode {
        "VERTICES" => { let ve = mv.vert_edges(); for v in 0..nv as u32 { if sel[v as usize] { let n = g.vert(v, m.positions[v as usize] + off[v as usize]); g.edge(v, n, evenly(row(ve, v as usize).iter().copied())); } } let (v, e) = (g.p.len(), g.e.len()); Pushed { m: g.done(), top: (Domain::Point, tail(v, nv)), side: (Domain::Edge, tail(e, ne)) } }
        "EDGES" => {
            let mut at: Vec<(u32, i32)> = vec![(0, 0); nv]; let mut near: Vec<Mix> = vec![Mix::new(); nv]; let mut mv_: Vec<Vec3> = vec![Vec3::ZERO; nv]; for (i, e) in m.edges.iter().enumerate() { if sel[i] { for v in e { near[*v as usize].push((i as u32, 1.0)); mv_[*v as usize] += off[i]; } } }
            for v in 0..nv { let k = near[v].len(); if k > 0 { let n = g.vert(v as u32, m.positions[v] + mv_[v] / k as f32); at[v] = (n, 1); } } let first = g.e.len() as u32; for v in 0..nv { if at[v].1 == 1 { g.edge(v as u32, at[v].0, evenly(near[v].iter().map(|x| x.0))); } }
            let side = |v: u32| first + at[v as usize].0 - nv as u32; let top0 = g.e.len(); let mut tops = vec![]; for (i, e) in m.edges.iter().enumerate() { if sel[i] { tops.push(g.edge(at[e[0] as usize].0, at[e[1] as usize].0, one(i as u32))); } }
            let (ec, cf) = (mv.edge_corners(), mv.corner_face()); let mut k = 0; for (i, e) in m.edges.iter().enumerate() { if !sel[i] { continue; } let t = tops[k]; k += 1; let c = row(ec, i); let [a, b] = *e; let (na, nb) = (at[a as usize].0, at[b as usize].0); let corner = |v: u32| evenly(c.iter().map(|c| { let r = m.face(cf[*c as usize] as usize); let n = if *c as usize + 1 == r.end { r.start as u32 } else { c + 1 }; if m.corner_vert[*c as usize] == v { *c } else { n } })); let f = evenly(c.iter().map(|c| cf[*c as usize])); let (ca, cb) = (corner(a), corner(b)); let i = i as u32;
                if c.len() > 1 || c.first().is_some_and(|c| m.corner_vert[*c as usize] == a) { g.face(f, [(a, side(a), ca.clone()), (na, t, ca), (nb, side(b), cb.clone()), (b, i, cb)]); } else { g.face(f, [(a, i, ca.clone()), (b, side(b), cb.clone()), (nb, t, cb), (na, side(a), ca)]); } }
            let (e, f) = (g.e.len(), g.fm.len()); Pushed { m: g.done(), top: (Domain::Edge, tail(e, top0)), side: (Domain::Face, tail(f, nf)) }
        }
        _ if each => {
            // Of each corner of the chosen faces: face, corner and the number of the next one here. Each gives a vertex, an edge up to it, one on top and a side.
            let mut l: Vec<(u32, u32, u32)> = vec![]; for f in (0..nf).filter(|f| sel[*f]) { let r = m.face(f); let (a, n) = (l.len() as u32, r.len() as u32); l.extend(r.enumerate().map(|(j, c)| (f as u32, c as u32, a + (j as u32 + 1) % n))); }
            let (v0, up) = (nv as u32, ne as u32); let top = up + l.len() as u32; let l = &l; let each = || l.par_iter().enumerate().with_min_len(2048);
            g.p.par_extend(each().map(|(_, x)| m.positions[m.corner_vert[x.1 as usize] as usize] + off[x.0 as usize])); g.v.par_extend(each().map(|(_, x)| m.corner_vert[x.1 as usize])); g.e.par_extend(each().map(|(i, x)| [m.corner_vert[x.1 as usize], v0 + i as u32])); g.e.par_extend(each().map(|(i, x)| [v0 + i as u32, v0 + x.2]));
            // Edges upwards take from the two that meet at their corner.
            if m.attributes.values().any(|a| a.domain == Domain::Edge) { let at = |c: u32| [m.corner_edge[mv.prev(c as usize)], m.corner_edge[c as usize]]; g.em.odd.par_extend(each().map(|(i, x)| (up + i as u32, evenly(at(x.1))))); } g.em.first.resize(top as usize, u32::MAX); g.em.first.par_extend(each().map(|(_, x)| m.corner_edge[x.1 as usize]));
            for (i, x) in l.iter().enumerate() { g.cv[x.1 as usize] = v0 + i as u32; g.ce[x.1 as usize] = top + i as u32; }
            let (k, d) = (g.cv.len() as u32, |i: u32| l[i as usize].1); g.fo.par_extend(each().map(|(i, _)| k + 4 * (i as u32 + 1))); g.fm.first.par_extend(each().map(|(_, x)| x.0)); g.cm.first.par_extend(each().flat_map_iter(|(_, x)| [d(x.2), x.1, x.1, d(x.2)]));
            g.cv.par_extend(each().flat_map_iter(|(i, x)| [v0 + x.2, v0 + i as u32, m.corner_vert[x.1 as usize], m.corner_vert[d(x.2) as usize]])); g.ce.par_extend(each().flat_map_iter(|(i, x)| [top + i as u32, up + i as u32, m.corner_edge[x.1 as usize], up + x.2]));
            let mut t = sel.to_vec(); t.resize(g.fm.len(), false); let f = g.fm.len(); Pushed { m: g.done(), top: (Domain::Face, t), side: (Domain::Face, tail(f, nf)) }
        }
        _ => {
            // Around the region its border is copied; what is inside moves with it.
            let (ec, cf, vc) = (mv.edge_corners(), mv.corner_face(), mv.vert_corners()); let many = |n: usize| (0..n).into_par_iter().with_min_len(2048); let uses: Vec<u32> = many(ne).map(|e| row(ec, e).iter().filter(|c| sel[cf[**c as usize] as usize]).count() as u32).collect(); let border = |e: usize| uses[e] == 1; let rim: Vec<u32> = (0..ne as u32).filter(|e| border(*e as usize)).collect();
            // The border edges of each vertex, by vertex.
            let mut near: Vec<(u32, u32)> = rim.iter().flat_map(|e| m.edges[*e as usize].map(|v| (v, *e))).collect(); near.par_sort_unstable(); let mut stays = vec![false; nv]; for x in &near { stays[x.0 as usize] = true; }
            // A vertex that other faces or edges also use stays for them; the others move with their faces.
            let wires = many(ne).any(|e| row(ec, e).is_empty()); let ve = wires.then(|| mv.vert_edges()); let how: Vec<Option<(bool, Vec3)>> = many(nv).map(|v| {
                let c = row(vc, v); let (mut s, mut k) = (Vec3::ZERO, 0); for c in c { let f = cf[*c as usize] as usize; if sel[f] { s += off[f]; k += 1; } } if k == 0 { return None; }
                Some((stays[v] || k < c.len() || ve.is_some_and(|ve| row(ve, v).iter().any(|e| row(ec, *e as usize).is_empty())), m.positions[v] + s / k as f32)) }).collect();
            let mut at: Vec<u32> = (0..nv as u32).collect(); for (v, h) in how.iter().enumerate() { match h { Some((true, p)) => at[v] = g.vert(v as u32, *p), Some((false, p)) => g.p[v] = *p, None => {} } }
            let first = g.e.len() as u32; let new = |v: u32| at[v as usize]; let mut q = 0; for v in 0..nv as u32 { if new(v) == v { continue; } let a = q; while q < near.len() && near[q].0 == v { q += 1; } g.edge(v, new(v), evenly(near[a..q].iter().map(|x| x.1))); } let side = |v: u32| first + new(v) - nv as u32;
            g.e[..ne].par_iter_mut().enumerate().with_min_len(2048).for_each(|(i, e)| if uses[i] > 1 { *e = e.map(new); }); let mut top = vec![u32::MAX; ne]; for &i in &rim { let e = m.edges[i as usize]; top[i as usize] = g.edge(new(e[0]), new(e[1]), one(i)); }
            g.cv.par_iter_mut().zip(g.ce.par_iter_mut()).enumerate().with_min_len(2048).for_each(|(c, (v, e))| if sel[cf[c] as usize] { *v = new(*v); if border(*e as usize) { *e = top[*e as usize]; } });
            for &i in &rim { let i = i as usize; let [a, b] = m.edges[i]; let Some(&c) = row(ec, i).iter().find(|c| sel[cf[**c as usize] as usize]) else { continue }; let f = cf[c as usize]; let r = m.face(f as usize); let d = if c as usize + 1 == r.end { r.start as u32 } else { c + 1 }; let t = top[i]; let e = i as u32;
                if m.corner_vert[c as usize] == a { g.face(one(f), [(new(a), side(a), one(c)), (a, e, one(c)), (b, side(b), one(d)), (new(b), t, one(d))]); } else { g.face(one(f), [(new(a), t, one(d)), (new(b), side(b), one(c)), (b, e, one(c)), (a, side(a), one(d))]); } }
            let mut t = sel.to_vec(); t.resize(g.fm.len(), false); let f = g.fm.len(); Pushed { m: g.done(), top: (Domain::Face, t), side: (Domain::Face, tail(f, nf)) }
        }
    }
}

/// Faces become points and vertices faces. Around a vertex the ring starts where the border does.
fn dual(mv: &MeshV, borders: bool) -> Mesh {
    let m = mv.m; let (nv, ne, nf) = (m.verts_len(), m.edges_len(), m.faces_len()); let (ec, vc, cf) = (mv.edge_corners(), mv.vert_corners(), mv.corner_face()); let edge: Vec<usize> = (0..ne).map(|e| row(ec, e).len()).collect();
    // 0: closed fan, 1: on the border, 2: neither.
    let ring = |v: usize| -> (u8, SmallVec<[u32; 8]>) {
        let l = row(vc, v); if l.is_empty() || mv.vert_edges().start[v + 1] - mv.vert_edges().start[v] == 0 { return (2, SmallVec::new()); } let ve = row(mv.vert_edges(), v); if ve.iter().any(|e| edge[*e as usize] == 0 || edge[*e as usize] > 2) { return (2, SmallVec::new()); } let open = ve.iter().filter(|e| edge[**e as usize] == 1).count(); if open != 0 && open != 2 { return (2, SmallVec::new()); }
        let start = if open == 0 { l[0] } else { match l.iter().find(|c| edge[m.corner_edge[**c as usize] as usize] == 1) { Some(c) => *c, None => return (2, SmallVec::new()) } }; let mut o: SmallVec<[u32; 8]> = SmallVec::new(); let mut c = start;
        loop { o.push(c); let e = m.corner_edge[mv.prev(c as usize)] as usize; let q = row(ec, e); if q.len() < 2 { break; } let p = mv.prev(c as usize) as u32; let x = if q[0] == p { q[1] } else { q[0] }; if m.corner_vert[x as usize] != v as u32 { return (2, SmallVec::new()); } if x == start || o.len() > l.len() { break; } c = x; } if o.len() != l.len() { return (2, SmallVec::new()); } (if open == 0 { 0 } else { 1 }, o)
    };
    let rings: Vec<(u8, SmallVec<[u32; 8]>)> = (0..nv).into_par_iter().with_min_len(512).map(ring).collect(); let mut p: Vec<Vec3> = (0..nf).into_par_iter().map(|f| m.face_center(f)).collect(); let mut of_face: Vec<u32> = (0..nf as u32).collect(); let mut mid = vec![u32::MAX; ne]; let mut own = vec![u32::MAX; nv];
    if borders { for e in 0..ne { if edge[e] == 1 { mid[e] = p.len() as u32; p.push((m.positions[m.edges[e][0] as usize] + m.positions[m.edges[e][1] as usize]) * 0.5); of_face.push(cf[row(ec, e)[0] as usize]); } } for v in 0..nv { if rings[v].0 == 1 { own[v] = p.len() as u32; p.push(m.positions[v]); of_face.push(cf[*rings[v].1.last().unwrap_or(&0) as usize]); } } }
    let mut at: std::collections::HashMap<u64, u32, std::hash::BuildHasherDefault<crate::build::Fx>> = Default::default(); let (mut e, mut es, mut fo, mut cv, mut ce, mut cs, mut fs) = (vec![], vec![], vec![0u32], vec![], vec![], vec![], vec![]);
    for v in 0..nv { let (kind, r) = &rings[v]; if *kind == 2 || *kind == 1 && !borders { continue; } let s = cv.len(); let mut src: SmallVec<[u32; 8]> = SmallVec::new(); for c in r { cv.push(cf[*c as usize]); cs.push(*c); src.push(m.corner_edge[mv.prev(*c as usize)]); }
        if *kind == 1 { let (first, last) = (r[0], r[r.len() - 1]); let (a, b) = (m.corner_edge[mv.prev(last as usize)], m.corner_edge[first as usize]); cv.extend([mid[a as usize], own[v], mid[b as usize]]); cs.extend([last, first, first]); src.extend([a, b, b]); }
        let n = cv.len() - s; for k in 0..n { let (a, b) = (cv[s + k], cv[s + (k + 1) % n]); let key = (a.min(b) as u64) << 32 | a.max(b) as u64; ce.push(*at.entry(key).or_insert_with(|| { e.push([a, b]); es.push(src[k]); e.len() as u32 - 1 })); } fo.push(cv.len() as u32); fs.push(v as u32); }
    let mut o = Mesh { name: m.name.clone(), positions: p, edges: e, face_offsets: if fs.is_empty() { vec![] } else { fo }, corner_vert: cv, corner_edge: ce, materials: m.materials.clone(), ..Default::default() };
    for (k, a) in &m.attributes { if matches!(k.as_str(), "sharp_face" | "sharp_edge" | "material_index") || k.starts_with('.') { continue; } let (d, l) = match a.domain { Domain::Point => (Domain::Face, &fs), Domain::Edge => (Domain::Edge, &es), Domain::Face => (Domain::Point, &of_face), Domain::Corner => (Domain::Corner, &cs) }; let fits = a.data.gather(l); if d == Domain::Corner && m.uv_maps.contains(k) { o.uv_maps.push(k.clone()); } o.attributes.insert(k.clone(), Attribute { domain: d, data: fits }); } o
}

fn split_edges(mv: &MeshV, sel: &[bool]) -> Mesh {
    let m = mv.m; let nv = m.verts_len(); let mut hot = vec![false; nv]; for (i, e) in m.edges.iter().enumerate() { if sel[i] { for v in e { hot[*v as usize] = true; } } } let (ec, cf, vc, ve) = (mv.edge_corners(), mv.corner_face(), mv.vert_corners(), mv.vert_edges()); let mut o = Grow::new(m);
    // Fans of corners around each vertex that no chosen edge parts; loose edges and the last fan keep the vertex.
    for v in 0..nv { if !hot[v] { continue; } let l = row(vc, v); let mut j = Join::new(l.len()); let find = |c: u32| l.binary_search(&c).unwrap_or(0) as u32; for e in row(ve, v) { if sel[*e as usize] { continue; } let mut first = None; for c in row(ec, *e as usize) { let r = m.face(cf[*c as usize] as usize); let n = if *c as usize + 1 == r.end { r.start as u32 } else { c + 1 }; let mine = if m.corner_vert[*c as usize] == v as u32 { *c } else { n }; match first { None => first = Some(mine), Some(f) => { j.join(find(f), find(mine)); } } } }
        let mut fans: Vec<(u32, Vec<u32>)> = vec![]; for (k, c) in l.iter().enumerate() { let r = j.root(k as u32); match fans.iter_mut().find(|f| f.0 == r) { Some(f) => f.1.push(*c), None => fans.push((r, vec![*c])) } } let loose = row(ve, v).iter().any(|e| row(ec, *e as usize).is_empty()); let n = if loose { fans.len() } else { fans.len().saturating_sub(1) }; for (_, f) in fans.iter().take(n) { let x = o.vert(v as u32, m.positions[v]); for c in f { o.cv[*c as usize] = x; } } }
    // Each side of a chosen edge gets its own; the first keeps the number.
    let near: Vec<u32> = (0..m.edges_len() as u32).filter(|e| m.edges[*e as usize].iter().any(|v| hot[*v as usize])).collect();
    for e in near { let mut made: SmallVec<[([u32; 2], u32); 4]> = SmallVec::new(); for c in row(ec, e as usize) { let r = m.face(cf[*c as usize] as usize); let n = if *c as usize + 1 == r.end { r.start } else { *c as usize + 1 }; let (a, b) = (o.cv[*c as usize], o.cv[n]); let q = if m.corner_vert[*c as usize] == m.edges[e as usize][0] { [a, b] } else { [b, a] }; let i = match made.iter().find(|x| x.0 == q) { Some(x) => x.1, None => { let i = if made.is_empty() { o.e[e as usize] = q; e } else { o.edge(q[0], q[1], one(e)) }; made.push((q, i)); i } }; o.ce[*c as usize] = i; } } o.done()
}

/// Faces or edges that touch count as one piece; each piece grows from its middle.
fn scale(mv: &MeshV, faces: bool, sel: &[u32], s: &[f32], c: &[Vec3], axis: Option<&[Vec3]>) -> Vec<Vec3> {
    let m = mv.m; let mut p = m.positions.clone(); let mut j = Join::new(m.verts_len()); let verts = |i: u32| -> SmallVec<[u32; 8]> { if faces { m.face_verts(i as usize).iter().copied().collect() } else { m.edges[i as usize].into_iter().collect() } }; for i in sel { let v = verts(*i); for w in v.windows(2) { j.join(w[0], w[1]); } }
    let mut by: std::collections::HashMap<u32, (f32, Vec3, Vec3, f32)> = Default::default(); for i in sel { let r = j.root(verts(*i)[0]); let x = by.entry(r).or_insert((0.0, Vec3::ZERO, Vec3::ZERO, 0.0)); let i = *i as usize; x.0 += s[i]; x.1 += c[i]; if let Some(a) = axis { x.2 += a[i]; } x.3 += 1.0; }
    let mut on = vec![false; m.verts_len()]; for i in sel { for v in verts(*i) { on[v as usize] = true; } } for v in 0..p.len() { if !on[v] { continue; } let Some((s, c, a, n)) = by.get(&j.root(v as u32)) else { continue }; let (s, c) = (s / n, *c / *n); let d = p[v] - c; p[v] = if axis.is_some() { let a = (*a / *n).normalize_or(Vec3::X); c + d + a * d.dot(a) * (s - 1.0) } else { c + d * s }; } p
}

fn each_mesh(g: Geo, f: &mut dyn FnMut(&mut Geo, Arc<Mesh>) -> Result<()>) -> Result<Val> { Ok(Val::Geo(Arc::new(g).each_real(&mut |g| match g.mesh.clone() { Some(m) => f(g, m), None => Ok(()) })?)) }
fn set(g: &mut Geo, m: Mesh) { g.mesh = Some(Arc::new(m)); }
/// A mesh whose attribute `uv` can be worked on by the UV tools, with the field's values.
fn uv_mesh(e: &Eval, uv: Option<&Fld>) -> Result<Option<Mesh>> { let Some(m) = e.mesh() else { return Ok(None) }; if m.m.faces_len() == 0 { return Ok(None); } let mut o = Mesh { attributes: Default::default(), uv_maps: vec![], materials: vec![], vertex_groups: vec![], weights: vec![], ..m.m.clone() }; let v = match uv { Some(f) => e.on(Dom::Corner).vecs(f)?.iter().map(|v| v.truncate()).collect(), None => vec![Vec2::ZERO; m.m.corners_len()] }; o.set_uv("uv", v)?; Ok(Some(o)) }
fn flags(f: &Fld, e: &Eval) -> Result<Vec<bool>> { e.on(Dom::Face).bools(f) }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let v: Val = match id {
        "GeometryNodeExtrudeMesh" => {
            let g = n.geo("Mesh")?; let mode = n.prop("mode"); let d = match mode { "VERTICES" => Dom::Point, "EDGES" => Dom::Edge, _ => Dom::Face }; let each = mode == "FACES" && n.bool("Individual")?; let (sel, s) = (n.fld("Selection")?, n.fld("Offset Scale")?); let off = if n.linked("Offset") { n.fld("Offset")? } else { normal(true) }; let off = map2(off, s, |v: Vec3, s: f32| v * s);
            let (t, w) = (n.used("Top").then(anonymous), n.used("Side").then(anonymous)); let g = each_mesh(g, &mut |g, m| { let r = on(g, Comp::Mesh, d, |e| { let sel = e.bools(&sel)?; if !sel.iter().any(|x| *x) { return Ok(None); } let off = e.vecs(&off)?; let mv = MeshV::new(&m); Ok(Some(extrude(&mv, mode, each, &sel, &off))) })?.flatten(); let mut r = match r { Some(r) => r, None => { if t.is_none() && w.is_none() { return Ok(()); } let (a, b) = match mode { "VERTICES" => (Domain::Point, Domain::Edge), "EDGES" => (Domain::Edge, Domain::Face), _ => (Domain::Face, Domain::Face) }; Pushed { m: (*m).clone(), top: (a, vec![false; m.domain_len(a)]), side: (b, vec![false; m.domain_len(b)]) } } };
                for (k, (d, v)) in [(&t, r.top), (&w, r.side)] { if let Some(k) = k { r.m.attributes.insert(k.clone(), Attribute { domain: d, data: AttrData::Bool(v) }); } } set(g, r.m); Ok(()) })?;
            if let Some(k) = &t { n.out("Top", attr(k, Ty::B))?; } if let Some(k) = &w { n.out("Side", attr(k, Ty::B))?; } g
        }
        "GeometryNodeDualMesh" => { let (g, b) = (n.geo("Mesh")?, n.bool("Keep Boundaries")?); each_mesh(g, &mut |g, m| { if m.faces_len() > 0 { let (m, l) = loose(&m); let mut r = dual(&MeshV::new(&m), b); firm(&mut r, &l, 0.0); crate::build::flat(&mut r); r.materials.clear(); set(g, r); } Ok(()) })? }
        "GeometryNodeSplitEdges" => { let (g, sel) = (n.geo("Mesh")?, n.fld("Selection")?); each_mesh(g, &mut |g, m| { let s = on(g, Comp::Mesh, Dom::Edge, |e| e.bools(&sel))?.unwrap_or_default(); if s.iter().any(|x| *x) { set(g, split_edges(&MeshV::new(&m), &s)); } Ok(()) })? }
        "GeometryNodeFlipFaces" => { let (g, sel) = (n.geo("Mesh")?, n.fld("Selection")?); each_mesh(g, &mut |g, m| { let s = on(g, Comp::Mesh, Dom::Face, |e| e.bools(&sel))?.unwrap_or_default(); if s.iter().any(|x| *x) { let mut m = Arc::unwrap_or_clone(m); m.flip_faces(Some(&s)); set(g, m); } Ok(()) })? }
        "GeometryNodeSubdivideMesh" => { let (g, l) = (n.geo("Mesh")?, n.i32("Level")?.clamp(0, 11)); if l == 0 { Val::from(g) } else { each_mesh(g, &mut |g, m| { let o = subsurf::SubsurfParams { levels: l as u32, simple: true, limit: false, creases: false, uv: subsurf::UvSmooth::None, ..Default::default() }; let (m, l) = loose(&m); let mut r = subsurf::subsurf(&m, &o)?; firm(&mut r, &l, 0.0); set(g, r); Ok(()) })? } }
        "GeometryNodeSubdivisionSurface" => {
            let (g, l, ec, vc, limit, q) = (n.geo("Mesh")?, n.i32("Level")?.clamp(0, 11), n.fld("Edge Crease")?, n.fld("Vertex Crease")?, n.bool("Limit Surface")?, n.i32("Quality")?.clamp(1, 10)); use subsurf::UvSmooth as U; let uv = match &*n.text("UV Smooth")? { "None" => U::None, "Keep Corners" => U::PreserveCorners, "Keep Corners, Junctions" => U::PreserveCornersJunctions, "Keep Corners, Junctions, Concave" => U::PreserveCornersJunctionsConcave, "All" => U::All, _ => U::PreserveBoundaries }; let corners = &*n.text("Boundary Smooth")? != "All";
            if l == 0 { Val::from(g) } else { each_mesh(g, &mut |g, m| { if m.faces_len() == 0 { return Ok(()); } let e = on(g, Comp::Mesh, Dom::Edge, |e| e.floats(&ec))?.unwrap_or_default(); let v = on(g, Comp::Mesh, Dom::Point, |e| e.floats(&vc))?.unwrap_or_default(); let (mut m, firmly) = loose(&m); m.attributes.shift_remove("crease_edge"); m.attributes.shift_remove("crease_vert"); let soft = |v: Vec<f32>| -> Option<Vec<f32>> { let v: Vec<f32> = v.into_iter().map(|x| x.clamp(0.0, 1.0)).collect(); v.iter().any(|x| *x > 0.0).then_some(v) }; let creases = { let (e, v) = (soft(e), soft(v)); let any = e.is_some() || v.is_some(); if let Some(e) = e { m.attributes.insert("crease_edge".into(), Attribute { domain: Domain::Edge, data: AttrData::Float(e) }); } if let Some(v) = v { m.attributes.insert("crease_vert".into(), Attribute { domain: Domain::Point, data: AttrData::Float(v) }); } any };
                let mut r = subsurf::subsurf(&m, &subsurf::SubsurfParams { levels: l as u32, simple: false, limit, quality: q as u32, creases, keep_corners: corners, uv, custom_normals: false })?; r.attributes.shift_remove("crease_edge"); r.attributes.shift_remove("crease_vert"); firm(&mut r, &firmly, 0.0); set(g, r); Ok(()) })? }
        }
        "GeometryNodeTriangulate" => {
            let (g, sel, q, p) = (n.geo("Mesh")?, n.fld("Selection")?, n.text("Quad Method")?, n.text("N-gon Method")?); let q = match &*q { "Beauty" => ops::QuadMethod::Beauty, "Fixed" => ops::QuadMethod::Fixed, "Fixed Alternate" => ops::QuadMethod::Alternate, "Longest Diagonal" => ops::QuadMethod::LongEdge, _ => ops::QuadMethod::ShortEdge }; let p = if &*p == "Clip" { ops::NgonMethod::EarClip } else { ops::NgonMethod::Beauty };
            each_mesh(g, &mut |g, m| { let s = on(g, Comp::Mesh, Dom::Face, |e| e.bools(&sel))?.unwrap_or_default(); let l: Vec<u32> = (0..m.faces_len() as u32).filter(|f| s[*f as usize] && m.face(*f as usize).len() > 3).collect(); if l.is_empty() { return Ok(()); } let mut o = (*m).clone(); let mark = "\0face"; o.attributes.insert(mark.into(), Attribute { domain: Domain::Face, data: AttrData::Int((0..m.faces_len() as i32).collect()) }); o.attributes.shift_remove("custom_normal"); ops::triangulate(&mut o, Some(&l), q, p)?;
                // Faces that were left alone come first, then the triangles of each face.
                let own = match o.attributes.shift_remove(mark) { Some(Attribute { data: AttrData::Int(v), .. }) => v, _ => vec![] }; let hit: Vec<bool> = { let mut h = vec![false; m.faces_len()]; for f in &l { h[*f as usize] = true; } h }; let mut order: Vec<u32> = (0..own.len() as u32).collect(); order.sort_by_key(|i| (hit[own[*i as usize] as usize], own[*i as usize])); set(g, super::mesh::reorder(&o, None, None, Some(order))); Ok(()) })?
        }
        "GeometryNodeScaleElements" => {
            let g = n.geo("Geometry")?; let faces = n.prop("domain") == "FACE"; let (sel, s, c) = (n.fld("Selection")?, n.fld("Scale")?, if n.linked("Center") { n.fld("Center")? } else { position() }); let a = if &*n.text("Scale Mode")? == "Single Axis" { Some(n.fld("Axis")?) } else { None };
            each_mesh(g, &mut |g, m| { let p = on(g, Comp::Mesh, if faces { Dom::Face } else { Dom::Edge }, |e| { let l = e.picked(&sel)?; if l.is_empty() { return Ok(None); } let ax = a.as_ref().map(|a| e.vecs(a)).transpose()?; let (s, c) = (e.floats(&s)?, e.vecs(&c)?); Ok(Some(scale(&MeshV::new(&m), faces, &l, &s, &c, ax.as_deref()))) })?.flatten(); if let (Some(p), Some(m)) = (p, &mut g.mesh) { Arc::make_mut(m).positions = p; } Ok(()) })?
        }
        "GeometryNodeConvexHull" => {
            let g = Arc::new(n.geo("Geometry")?); Val::Geo(g.each_real(&mut |g| { let mut p: Vec<Vec3> = vec![]; let mut mats = vec![]; let mut names = vec![]; if let Some(m) = &g.mesh { p.extend(&m.positions); mats = m.materials.clone(); names = m.attributes.iter().filter(|(k, _)| !k.starts_with('.') && !matches!(k.as_str(), "sharp_face" | "sharp_edge" | "custom_normal" | "material_index")).map(|(k, a)| (k.clone(), a.domain, a.data.gather(&[]))).collect(); } if let Some(m) = &g.points { p.extend(&m.positions); } if let Some(c) = &g.curves { p.extend(crate::curves::Fine::new(c).positions); } let i = g.inst.clone(); *g = Geo { name: g.name.clone(), inst: i, ..Default::default() };
                if !p.is_empty() { let mut m = match p.len() { 1 => Mesh { positions: p, ..Default::default() }, 2 => Mesh { positions: p, edges: vec![[0, 1]], ..Default::default() }, _ => ops::hull(&p)? }; m.materials = mats; crate::build::flat(&mut m); if m.faces_len() == 0 { m.attributes.clear(); }
                // The old attributes are there, but empty.
                for (k, d, like) in names { let count = match d { Domain::Point => m.verts_len(), Domain::Edge => m.edges_len(), Domain::Face => m.faces_len(), Domain::Corner => m.corners_len() }; m.attributes.insert(k, Attribute { domain: d, data: data_of(Col::zeros(col_of(&like).ty(), count), super::inst::kind_of(&like)) }); } g.mesh = Some(Arc::new(m)); } Ok(()) })?)
        }
        "GeometryNodeMeshBoolean" => {
            let op = match n.prop("operation") { "UNION" => xen_bool::BoolOp::Union, "INTERSECT" => xen_bool::BoolOp::Intersect, _ => xen_bool::BoolOp::Difference }; let first = n.has("Mesh 1").then(|| n.geo("Mesh 1")).transpose()?.filter(|_| op == xen_bool::BoolOp::Difference); let l = n.vals("Mesh 2")?; let look = super::inst::look_in(n.r.host); let mut parts: Vec<Arc<Mesh>> = vec![];
            let add = |g: Geo, parts: &mut Vec<Arc<Mesh>>| -> Result<()> { let alone = g.inst.is_none(); if alone { if let Some(m) = g.mesh { parts.push(m); } } else { let mut out = vec![]; pieces(&Arc::new(g), Mat4::IDENTITY, &look, &mut out)?; for (m, t) in out { let mut m = (*m).clone(); m.transform(&t); parts.push(Arc::new(m)); } } Ok(()) };
            let mut a: Vec<Arc<Mesh>> = vec![]; if let Some(g) = first { add(g, &mut a)?; } for v in l { match v { Val::Geo(g) => add(Arc::unwrap_or_clone(g), &mut parts)?, Val::List(l) => for i in 0..l.len() { if let Val::Geo(g) = l.at(i) { add(Arc::unwrap_or_clone(g), &mut parts)?; } }, _ => {} } }
            let base = if op == xen_bool::BoolOp::Difference { if a.len() == 1 { Some(a.remove(0)) } else if a.is_empty() { None } else { crate::join::join(a.iter().map(|m| crate::join::Piece { g: Arc::new(Geo { mesh: Some(m.clone()), ..Default::default() }), m: Mat4::IDENTITY, from: None }).collect(), &vec![])?.mesh } } else if parts.is_empty() { None } else { Some(parts.remove(0)) }; let Some(base) = base else { n.out("Mesh", Geo::default())?; n.out("Intersecting Edges", k(false))?; return Ok(true) };
            let opt = xen_bool::BoolOptions { self_intersect: n.has("Self Intersection") && n.bool("Self Intersection")?, hole_tolerant: n.has("Hole Tolerant") && n.bool("Hole Tolerant")?, material_transfer: true, mark_cuts: true, ..Default::default() }; let mut m = if parts.is_empty() && !opt.self_intersect { (*base).clone() } else { let o: Vec<(&Mesh, Mat4)> = parts.iter().map(|m| (&**m, Mat4::IDENTITY)).collect(); xen_bool::boolean(&base, &o, op, &opt)? };
            let cut = m.attributes.shift_remove("xen_cut_edge"); m.attributes.shift_remove("xen_cut_id"); m.attributes.shift_remove("xen_cut_face"); if n.used("Intersecting Edges") { let k = anonymous(); let ne = m.edges_len(); m.attributes.insert(k.clone(), cut.unwrap_or(Attribute { domain: Domain::Edge, data: AttrData::Bool(vec![false; ne]) })); n.out("Intersecting Edges", attr(&k, Ty::B))?; } Val::from(Geo { mesh: (m.verts_len() > 0).then(|| Arc::new(m)), ..Default::default() })
        }
        "GeometryNodeMeshBevel" => return bevelled(n),
        "GeometryNodeUVTangent" => {
            let exact = &*n.text("Method")? == "Exact"; let uv = n.fld("UV")?; let f = whole1(Ty::V, move |e| { let Some(m) = e.mesh() else { return Ok(Col::V(vec![Vec3::ZERO])) }; if m.m.faces_len() == 0 { return Ok(Col::zeros(Ty::V, 1)); } let uv: Vec<Vec2> = e.on(Dom::Corner).vecs(&uv)?.iter().map(|v| v.truncate()).collect(); let nor = m.corner_normals();
                let t: Vec<Vec3> = if exact { xen_mesh::tangent::tangents(m.m, &uv, nor)?.iter().map(|t| Vec3::new(t[0], t[1], t[2])).collect() } else { let mut o = vec![Vec3::ZERO; uv.len()]; for t in m.m.loop_tris() { let c = t.corners.map(|c| c as usize); let q = c.map(|c| m.m.positions[m.m.corner_vert[c] as usize]); let (d1, d2) = (uv[c[1]] - uv[c[0]], uv[c[2]] - uv[c[0]]); let det = d1.perp_dot(d2); let v = ((q[1] - q[0]) * d2.y - (q[2] - q[0]) * d1.y) * if det < 0.0 { -1.0 } else { 1.0 }; for c in c { o[c] += v; } } for (c, v) in o.iter_mut().enumerate() { *v = (*v - nor[c] * nor[c].dot(*v)).normalize_or_zero(); } o }; Ok(e.adapt(&Col::V(t), Dom::Corner, e.dom)) }); n.out_at(0, f)?; return Ok(true);
        }
        "GeometryNodeUVUnwrap" => {
            let (sel, seam, margin, fill, method, it, flip) = (n.fld("Selection")?, n.fld("Seam")?, n.f32("Margin")?, n.bool("Fill Holes")?, n.text("Method")?, n.i32("Iterations")?, n.bool("No Flip")?); let method = match &*method { "Conformal" => xen_uv::Method::Conformal, "Minimum Stretch" => xen_uv::Method::MinimumStretch, _ => xen_uv::Method::AngleBased };
            let f = whole1(Ty::V, move |e| { let Some(mut m) = uv_mesh(e, None)? else { return Ok(Col::V(vec![Vec3::ZERO])) }; let s = flags(&sel, e)?; let sm = e.on(Dom::Edge).bools(&seam)?; m.attributes.insert("uv_seam".into(), Attribute { domain: Domain::Edge, data: AttrData::Bool(sm) }); xen_uv::unwrap(&mut m, Some(&s), method, &xen_uv::UnwrapOptions { margin, fill_holes: fill, iterations: it.max(0) as u32, no_flip: flip, auto_seams: false, ..Default::default() })?; Ok(uv_out(e, &m)) }); n.out_at(0, f)?; return Ok(true);
        }
        "GeometryNodeUVPackIslands" => {
            let (uv, sel, margin, rotate, method, lo, hi) = (n.fld("UV")?, n.fld("Selection")?, n.f32("Margin")?, n.bool("Rotate")?, n.text("Method")?, n.vec("Bottom Left")?, n.vec("Top Right")?); let shape = match &*method { "Bounding Box" => xen_uv::ShapeMethod::Aabb, "Convex Hull" => xen_uv::ShapeMethod::Convex, _ => xen_uv::ShapeMethod::Concave };
            let f = whole1(Ty::V, move |e| { let Some(mut m) = uv_mesh(e, Some(&uv))? else { return Ok(Col::V(vec![Vec3::ZERO])) }; let s = flags(&sel, e)?; xen_uv::pack_islands(&mut m, &xen_uv::PackOptions { margin, rotate, shape, faces: Some(s.clone()), ..Default::default() })?; let size = (hi - lo).truncate(); if lo.truncate() != Vec2::ZERO || size != Vec2::ONE { let own = m.corner_faces(); let mut v = m.uv("uv").map(<[Vec2]>::to_vec).unwrap_or_default(); for (c, x) in v.iter_mut().enumerate() { if s[own[c] as usize] { *x = lo.truncate() + *x * size; } } m.set_uv("uv", v)?; } Ok(uv_out(e, &m)) }); n.out_at(0, f)?; return Ok(true);
        }
        _ => return Ok(false),
    };
    n.out_at(0, v)?; Ok(true)
}
fn uv_out(e: &Eval, m: &Mesh) -> Col { let v = m.uv("uv").unwrap_or(&[]); e.adapt(&Col::V(v.iter().map(|v| v.extend(0.0)).collect()), Dom::Corner, e.dom) }
/// Every mesh among copies, with its place.
fn pieces(g: &Arc<Geo>, m: Mat4, look: crate::join::Look, out: &mut Vec<(Arc<Mesh>, Mat4)>) -> Result<()> { if let Some(x) = &g.mesh { out.push((x.clone(), m)); } if let Some(i) = &g.inst { let l = i.refs.iter().map(look).collect::<Result<Vec<_>>>()?; for k in 0..i.len() { for (g, t) in &l[i.of[k] as usize] { pieces(g, m * i.mats[k] * *t, look, out)?; } } } Ok(()) }

fn bevelled(n: &mut N) -> Result<bool> {
    let g = n.geo("Mesh")?; let sel = n.fld("Selection")?; let edges = &*n.text("Affect Kind")? == "Edges"; let off: Vec<Fld> = if edges { ["Start Left Offset", "Start Right Offset", "End Left Offset", "End Right Offset"].iter().map(|k| n.fld(k)).collect::<Result<_>>()? } else { vec![n.fld("Offset")?] };
    let (miter, spread, seg, shape, profile) = (n.bool("Miter")?, n.f32("Spread")?, n.i32("Segments")?.max(1), n.f32("Shape")?, n.geo("Profile")?); if profile.curves.as_ref().is_some_and(|c| !c.is_empty()) && seg > 1 { return n.unsupported("a profile curve in Bevel Mesh"); } let names: Vec<Option<String>> = ["Vertex Face", "Edge Face", "Outer Edge", "Mid Edge"].iter().map(|k| n.used(k).then(anonymous)).collect(); if names[2].is_some() || names[3].is_some() { return n.unsupported("the edge outputs of Bevel Mesh"); }
    let g = each_mesh(g, &mut |g, m| {
        let w = on(g, Comp::Mesh, if edges { Dom::Edge } else { Dom::Point }, |e| { let s = e.bools(&sel)?; let o = off.iter().map(|f| e.floats(f)).collect::<Result<Vec<_>>>()?; if o.iter().any(|x| (0..x.len()).any(|i| s[i] && (x[i] - o[0][i]).abs() > 1e-7)) { return Err(XenError::unsupported("four different offsets on one edge in Bevel Mesh")); } Ok((0..s.len()).map(|i| if s[i] { o[0][i].max(0.0) } else { 0.0 }).collect::<Vec<f32>>()) })?.unwrap_or_default(); let most = w.iter().copied().fold(0.0, f32::max); let nf = m.faces_len();
        let mut r = if most <= 0.0 { (*m).clone() } else { let mut t = (*m).clone(); if names[0].is_some() || names[1].is_some() { t.attributes.insert("\0old".into(), Attribute { domain: Domain::Face, data: AttrData::Bool(vec![true; nf]) }); } let mt = if miter { bevel::Miter::Arc } else { bevel::Miter::Sharp }; bevel::bevel(&t, &bevel::BevelParams { width: most, segments: seg as u32, profile: shape.clamp(0.0, 1.0), vertices: !edges, limit: bevel::Limit::Given(w.iter().map(|x| x / most).collect()), clamp: false, loop_slide: false, miter_outer: mt, miter_inner: mt, spread, strength: bevel::FaceStrength::New, ..Default::default() })? };
        let kind: Vec<i32> = match r.attributes.shift_remove(bevel::FACE_STRENGTH) { Some(Attribute { data: AttrData::Int(v), .. }) => v, _ => vec![0; r.faces_len()] }; r.attributes.shift_remove("\0old"); let nf2 = r.faces_len(); let flag = |v: Vec<bool>| Attribute { domain: Domain::Face, data: AttrData::Bool(v) }; if let Some(k) = &names[0] { r.attributes.insert(k.clone(), flag((0..nf2).map(|f| f >= nf && kind[f] < 0).collect())); } if let Some(k) = &names[1] { r.attributes.insert(k.clone(), flag((0..nf2).map(|f| f >= nf && kind[f] >= 0).collect())); } set(g, r); Ok(()) })?;
    for (k, o) in names.iter().zip(["Vertex Face", "Edge Face", "Outer Edge", "Mid Edge"]) { if let Some(k) = k { n.out(o, attr(k, Ty::B))?; } } n.out("Mesh", g)?; Ok(true)
}
