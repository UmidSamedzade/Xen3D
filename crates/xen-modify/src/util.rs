//! Shared by the modifiers: adjacency, fast edge building, assembling a mesh from pieces of another, vertex groups, properties.
use rayon::prelude::*;
use xen_core::*;

pub const NONE: u32 = u32::MAX;
pub type Mix = SmallVec<[(u32, f32); 4]>;

/// Where the elements of a new mesh take their attributes from.
pub enum Src { One(Vec<u32>), Mix(Vec<Mix>) }
impl Src {
    pub fn pull(&self, a: &AttrData) -> AttrData { match self { Src::One(v) => a.gather(v), Src::Mix(v) => a.mix(v) } }
    pub fn len(&self) -> usize { match self { Src::One(v) => v.len(), Src::Mix(v) => v.len() } }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
}
pub fn identity(n: usize) -> Src { Src::One((0..n as u32).collect()) }

/// Compressed lists: list i is items[start[i]..start[i + 1]].
#[derive(Clone, Debug, Default)]
pub struct Csr { pub start: Vec<u32>, pub items: Vec<u32> }
impl Csr {
    /// `pairs` yields (list, item); items keep their order. It is walked twice.
    pub fn new(n: usize, pairs: impl Iterator<Item = (u32, u32)> + Clone) -> Self {
        let mut start = vec![0u32; n + 1];
        for (l, _) in pairs.clone() { start[l as usize + 1] += 1; }
        for i in 0..n { start[i + 1] += start[i]; }
        let mut at = start.clone(); let mut items = vec![0; start[n] as usize];
        for (l, x) in pairs { items[at[l as usize] as usize] = x; at[l as usize] += 1; }
        Self { start, items }
    }
    pub fn get(&self, i: usize) -> &[u32] { &self.items[self.start[i] as usize..self.start[i + 1] as usize] }
}
pub fn vert_edges(m: &Mesh) -> Csr { Csr::new(m.verts_len(), m.edges.iter().enumerate().flat_map(|(i, e)| [(e[0], i as u32), (e[1], i as u32)])) }
pub fn vert_corners(m: &Mesh) -> Csr { Csr::new(m.verts_len(), m.corner_vert.iter().enumerate().map(|(c, &v)| (v, c as u32))) }
pub fn edge_corner_lists(m: &Mesh) -> Csr { Csr::new(m.edges_len(), m.corner_edge.iter().enumerate().map(|(c, &e)| (e, c as u32))) }

/// Corner walking within a face.
pub struct Rings<'a> { pub m: &'a Mesh, pub face_of: Vec<u32> }
impl<'a> Rings<'a> {
    pub fn new(m: &'a Mesh) -> Self { Self { m, face_of: m.corner_faces() } }
    pub fn next(&self, c: u32) -> u32 { let f = self.face_of[c as usize] as usize; if c + 1 == self.m.face_offsets[f + 1] { self.m.face_offsets[f] } else { c + 1 } }
    pub fn prev(&self, c: u32) -> u32 { let f = self.face_of[c as usize] as usize; if c == self.m.face_offsets[f] { self.m.face_offsets[f + 1] - 1 } else { c - 1 } }
}

/// Edges of a set of polygons: `seed` first (in order, duplicates dropped), then new ones in corner order. Returns (edges, corner edges, source of each edge or NONE).
pub fn build_edges(nv: usize, offsets: &[u32], corner_vert: &[u32], seed: &[[u32; 2]], seed_src: &[u32]) -> (Vec<[u32; 2]>, Vec<u32>, Vec<u32>) {
    let mut head = vec![NONE; nv]; let cap = seed.len().max(corner_vert.len() * 5 / 8);
    let (mut link, mut edges, mut src) = (Vec::with_capacity(cap), Vec::with_capacity(cap), Vec::with_capacity(cap));
    let mut find = |a: u32, b: u32, s: u32| -> u32 {
        let (lo, hi) = (a.min(b), a.max(b)); let mut i = head[lo as usize];
        while i != NONE { let e: [u32; 2] = edges[i as usize]; if e[0] == hi || e[1] == hi { return i; } i = link[i as usize]; }
        let i = edges.len() as u32; edges.push([a, b]); src.push(s); link.push(head[lo as usize]); head[lo as usize] = i; i
    };
    for (e, s) in seed.iter().zip(seed_src) { find(e[0], e[1], *s); }
    let mut ce = vec![0; corner_vert.len()];
    for f in offsets.windows(2) { let (s, e) = (f[0] as usize, f[1] as usize); // Each face from its closing edge, as Blender numbers them.
        if e > s { ce[e - 1] = find(corner_vert[e - 1], corner_vert[s], NONE); for c in s..e - 1 { ce[c] = find(corner_vert[c], corner_vert[c + 1], NONE); } } }
    (edges, ce, src)
}

/// The parts of a new mesh; `assemble` gives it `of`'s attributes, UV maps, materials and weights through the sources.
pub struct Parts { pub positions: Vec<Vec3>, pub verts: Src, pub edges: Vec<[u32; 2]>, pub edge_src: Vec<u32>, pub offsets: Vec<u32>, pub corner_vert: Vec<u32>, pub corners: Src, pub faces: Vec<u32>, /// Known corner edges skip the search.
    pub corner_edge: Option<Vec<u32>> }

pub fn assemble(of: &Mesh, p: Parts) -> Mesh {
    let (edges, corner_edge, es) = match p.corner_edge { Some(ce) => (p.edges, ce, p.edge_src), None => build_edges(p.positions.len(), &p.offsets, &p.corner_vert, &p.edges, &p.edge_src) };
    let es = Src::One(es); let fs = Src::One(p.faces);
    let attributes = of.attributes.iter().map(|(n, a)| {
        let mut data = match a.domain { Domain::Point => p.verts.pull(&a.data), Domain::Edge => es.pull(&a.data), Domain::Face => fs.pull(&a.data), Domain::Corner => p.corners.pull(&a.data) };
        if n == "custom_normal" && let (AttrData::Float3(v), Src::Mix(_)) = (&mut data, &p.corners) { for x in v { *x = x.normalize_or_zero(); } }
        (n.clone(), Attribute { domain: a.domain, data })
    }).collect();
    let weights = if of.weights.is_empty() { vec![] } else { mix_weights(&of.weights, &p.verts) };
    Mesh {
        name: of.name.clone(), positions: p.positions, edges, face_offsets: if p.offsets.is_empty() { vec![0] } else { p.offsets }, corner_vert: p.corner_vert, corner_edge, attributes,
        uv_maps: of.uv_maps.clone(), active_uv: of.active_uv, active_render_uv: of.active_render_uv, active_color: of.active_color.clone(), materials: of.materials.clone(),
        vertex_groups: of.vertex_groups.clone(), weights, shape_keys: None, custom: of.custom.clone(),
    }
}
pub fn mix_weights(w: &[VertWeights], src: &Src) -> Vec<VertWeights> {
    match src {
        Src::One(v) => v.iter().map(|&i| w.get(i as usize).cloned().unwrap_or_default()).collect(),
        Src::Mix(v) => v.par_iter().with_min_len(1024).map(|s| {
            let t: f32 = s.iter().map(|x| x.1).sum(); let mut o = VertWeights::new(); if t == 0.0 { return o; }
            for &(i, k) in s { for &(g, x) in &w[i as usize] { match o.iter_mut().find(|y| y.0 == g) { Some(y) => y.1 += x * k / t, None => o.push((g, x * k / t)) } } }
            o.sort_by_key(|x| x.0); o
        }).collect(),
    }
}

/// Keeps the marked faces and edges with the vertices they use, plus the marked vertices.
pub fn keep(m: &Mesh, verts: &[bool], edges: &[bool], faces: &[bool]) -> Mesh {
    let mut kv = verts.to_vec(); let mut ke = edges.to_vec();
    for f in 0..m.faces_len() { if faces[f] { for c in m.face(f) { kv[m.corner_vert[c] as usize] = true; ke[m.corner_edge[c] as usize] = true; } } }
    for (e, k) in m.edges.iter().zip(&ke) { if *k { kv[e[0] as usize] = true; kv[e[1] as usize] = true; } }
    let list = |k: &[bool]| k.iter().enumerate().filter(|x| *x.1).map(|x| x.0 as u32).collect::<Vec<u32>>();
    let index = |k: &[bool]| { let mut n = 0; k.iter().map(|&b| if b { n += 1; n - 1 } else { NONE }).collect::<Vec<u32>>() };
    let (vl, el, fl) = (list(&kv), list(&ke), list(faces)); let (vi, ei) = (index(&kv), index(&ke));
    let cl: Vec<u32> = fl.iter().flat_map(|&f| m.face(f as usize)).map(|c| c as u32).collect();
    let mut offsets = vec![0]; for &f in &fl { offsets.push(offsets[offsets.len() - 1] + m.face(f as usize).len() as u32); }
    assemble(m, Parts {
        positions: vl.iter().map(|&v| m.positions[v as usize]).collect(), edges: el.iter().map(|&e| m.edges[e as usize].map(|v| vi[v as usize])).collect(), edge_src: el, offsets,
        corner_vert: cl.iter().map(|&c| vi[m.corner_vert[c as usize] as usize]).collect(), corner_edge: Some(cl.iter().map(|&c| ei[m.corner_edge[c as usize] as usize]).collect()), verts: Src::One(vl), corners: Src::One(cl), faces: fl,
    })
}

/// The mesh with vertices merged: `to[v]` is the vertex v becomes (chains allowed). Faces and edges that collapse go, and so do faces that become copies of another.
pub fn merge(m: &Mesh, to: &[u32]) -> Mesh {
    let mut root: Vec<u32> = to.to_vec();
    for v in 0..root.len() { let mut r = v as u32; let mut n = 0; while root[r as usize] != r && n <= to.len() { r = root[r as usize]; n += 1; } root[v] = r; }
    let mut index = vec![NONE; root.len()]; let mut vs = vec![];
    for v in 0..root.len() { if root[v] == v as u32 { index[v] = vs.len() as u32; vs.push(v as u32); } }
    let mut target = vec![false; root.len()]; for v in 0..root.len() { if root[v] != v as u32 { target[root[v] as usize] = true; } }
    let at = |v: u32| index[root[v as usize] as usize];
    let (mut edges, mut es) = (vec![], vec![]);
    for (i, e) in m.edges.iter().enumerate() { let e = e.map(at); if e[0] != e[1] { edges.push(e); es.push(i as u32); } }
    let (mut offsets, mut cv, mut cs, mut fs) = (vec![0u32], vec![], vec![], vec![]); let mut seen = std::collections::HashSet::new();
    for f in 0..m.faces_len() {
        // Only faces whose every vertex took part in a merge can have become copies.
        let all = m.face_verts(f).iter().all(|&v| root[v as usize] != v || target[v as usize]);
        let mut ring: SmallVec<[(u32, u32); 8]> = SmallVec::new();
        for c in m.face(f) { let v = at(m.corner_vert[c]); if ring.last().is_none_or(|x| x.0 != v) { ring.push((v, c as u32)); } }
        while ring.len() > 1 && ring[0].0 == ring[ring.len() - 1].0 { ring.pop(); }
        for part in simple_rings(ring) {
            if part.len() < 3 { continue; }
            if all { let mut k: SmallVec<[u32; 8]> = part.iter().map(|x| x.0).collect(); k.sort_unstable(); if !seen.insert(k) { continue; } }
            for (v, c) in part { cv.push(v); cs.push(c); }
            offsets.push(cv.len() as u32); fs.push(f as u32);
        }
    }
    assemble(m, Parts { positions: vs.iter().map(|&v| m.positions[v as usize]).collect(), verts: Src::One(vs), edges, edge_src: es, offsets, corner_vert: cv, corners: Src::One(cs), faces: fs, corner_edge: None })
}
/// Splits a ring that passes a vertex twice into rings that do not.
fn simple_rings(ring: SmallVec<[(u32, u32); 8]>) -> SmallVec<[SmallVec<[(u32, u32); 8]>; 1]> {
    let mut out = SmallVec::new(); let mut stack: SmallVec<[(u32, u32); 8]> = SmallVec::new();
    for x in ring { if let Some(i) = stack.iter().position(|y| y.0 == x.0) { out.push(stack.drain(i..).collect()); } stack.push(x); }
    out.push(stack); out
}

/// Weights of the named group a vertex, inverted if asked. None: no name given, or no such group (Blender then ignores the setting).
pub fn group(m: &Mesh, name: &str, invert: bool) -> Option<Vec<f32>> {
    if name.is_empty() { return None; }
    let g = m.vertex_groups.iter().position(|n| n == name)? as u16;
    Some((0..m.verts_len()).map(|v| { let w = m.weights.get(v).and_then(|w| w.iter().find(|x| x.0 == g)).map_or(0.0, |x| x.1); if invert { 1.0 - w } else { w } }).collect())
}
pub fn group_of(m: &Mesh, p: &PropBag) -> Option<Vec<f32>> { group(m, p.str("vertex_group"), p.bool("invert_vertex_group")) }
pub fn flags3(p: &PropBag, k: &str) -> [bool; 3] { p.floats::<3>(k).map(|x| x != 0.0) }
