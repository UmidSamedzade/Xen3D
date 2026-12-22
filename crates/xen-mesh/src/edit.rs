//! Rebuilding meshes with provenance: an operation lists the new elements and where each came from, and [`Builder::finish`] carries every
//! attribute, weight and shape key over in one pass.
use rayon::prelude::*;
use xen_core::*;

/// No source: attributes take their default value.
pub const NONE: u32 = u32::MAX;
/// Set on a source index: same values, but a new element rather than the old one moved (see [`tracked`]).
pub const COPY: u32 = 1 << 31;
const MIX: u32 = 1 << 30;
/// Weighted sources.
pub type Mix = SmallVec<[(u32, f32); 4]>;
pub(crate) const PAR: usize = 8192;

/// Marks a source as a copy.
#[inline] pub fn copy(i: u32) -> u32 { if i == NONE { NONE } else { i | COPY } }

/// Vertex pair -> edge. Edges hang on whichever end has fewer uses, so a pole with a million spokes costs no more than a grid.
pub struct EdgeMap { head: Vec<u32>, next: Vec<u32>, uses: Vec<u32>, pub edges: Vec<[u32; 2]> }
impl EdgeMap {
    pub fn with_uses(uses: Vec<u32>, cap: usize) -> Self { Self { head: vec![NONE; uses.len()], next: Vec::with_capacity(cap), edges: Vec::with_capacity(cap), uses } }
    pub fn new(m: &Mesh) -> Self {
        let mut uses = vec![0u32; m.verts_len()]; for e in &m.edges { uses[e[0] as usize] += 1; uses[e[1] as usize] += 1; }
        let mut s = Self::with_uses(uses, m.edges_len()); for e in &m.edges { s.push(e[0], e[1]); } s
    }
    #[inline] fn key(&self, a: u32, b: u32) -> usize { let (x, y) = (self.uses[a as usize], self.uses[b as usize]); (if x < y || (x == y && a < b) { a } else { b }) as usize }
    #[inline] fn find(&self, k: usize, a: u32, b: u32) -> u32 { let mut e = self.head[k]; while e != NONE { let [x, y] = self.edges[e as usize]; if (x == a && y == b) || (x == b && y == a) { return e; } e = self.next[e as usize]; } NONE }
    #[inline] pub fn get(&self, a: u32, b: u32) -> Option<u32> { let e = self.find(self.key(a, b), a, b); (e != NONE).then_some(e) }
    fn push(&mut self, a: u32, b: u32) -> u32 { let k = self.key(a, b); let e = self.edges.len() as u32; self.edges.push([a, b]); self.next.push(self.head[k]); self.head[k] = e; e }
    /// The edge, and whether it is new.
    #[inline] pub fn get_or_add(&mut self, a: u32, b: u32) -> (u32, bool) { let k = self.key(a, b); let e = self.find(k, a, b); if e != NONE { return (e, false); } let e = self.edges.len() as u32; self.edges.push([a, b]); self.next.push(self.head[k]); self.head[k] = e; (e, true) }
}

/// A list of lists in one block.
#[derive(Clone, Debug, Default)]
pub struct Csr { pub start: Vec<u32>, pub items: Vec<u32> }
impl Csr {
    /// `pairs` yields (row, item) twice over, the same each time.
    pub fn new<I: Iterator<Item = (u32, u32)>>(rows: usize, pairs: impl Fn() -> I) -> Self {
        let mut start = vec![0u32; rows + 1]; for (r, _) in pairs() { start[r as usize + 1] += 1; }
        for i in 0..rows { start[i + 1] += start[i]; }
        let mut at = start.clone(); let mut items = vec![0; start[rows] as usize]; for (r, x) in pairs() { items[at[r as usize] as usize] = x; at[r as usize] += 1; }
        Self { start, items }
    }
    #[inline] pub fn row(&self, i: u32) -> &[u32] { &self.items[self.start[i as usize] as usize..self.start[i as usize + 1] as usize] }
    pub fn len(&self) -> usize { self.start.len().saturating_sub(1) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
}
/// Corners using each edge.
pub fn edge_corners(m: &Mesh) -> Csr { Csr::new(m.edges_len(), || m.corner_edge.iter().enumerate().map(|(c, &e)| (e, c as u32))) }
/// Corners at each vertex.
pub fn vert_corners(m: &Mesh) -> Csr { Csr::new(m.verts_len(), || m.corner_vert.iter().enumerate().map(|(c, &v)| (v, c as u32))) }
/// Edges at each vertex.
pub fn vert_edges(m: &Mesh) -> Csr { Csr::new(m.verts_len(), || m.edges.iter().enumerate().flat_map(|(i, e)| [(e[0], i as u32), (e[1], i as u32)])) }
#[inline] pub fn next_corner(m: &Mesh, f: u32, c: u32) -> u32 { if c + 1 == m.face_offsets[f as usize + 1] { m.face_offsets[f as usize] } else { c + 1 } }
#[inline] pub fn prev_corner(m: &Mesh, f: u32, c: u32) -> u32 { if c == m.face_offsets[f as usize] { m.face_offsets[f as usize + 1] - 1 } else { c - 1 } }

pub(crate) fn flags(n: usize, on: &[u32], what: &str) -> Result<Vec<bool>> {
    let mut o = vec![false; n]; for &i in on { *o.get_mut(i as usize).ok_or_else(|| XenError::invalid(format!("{what} {i} does not exist; the mesh has {n}")))? = true; } Ok(o)
}
pub(crate) fn flags_or_all(n: usize, on: Option<&[u32]>, what: &str) -> Result<Vec<bool>> { match on { Some(l) => flags(n, l, what), None => Ok(vec![true; n]) } }

/// Collects the new mesh. Sources are old indices, `copy(i)`, `NONE`, or codes from `vmix` / `cmix` / `emix`.
pub struct Builder<'a> {
    pub src: &'a Mesh, pub positions: Vec<Vec3>, pub vert_from: Vec<u32>, /// Edges with a history, and loose ones. Any other edge a face needs is added by `finish`.
    pub edges: Vec<[u32; 2]>, pub edge_from: Vec<u32>, pub offsets: Vec<u32>, pub corner_vert: Vec<u32>, pub corner_from: Vec<u32>, pub face_from: Vec<u32>,
    vmix: Vec<Mix>, cmix: Vec<Mix>, emix: Vec<Mix>,
}
impl<'a> Builder<'a> {
    pub fn new(src: &'a Mesh) -> Self { Self { src, positions: vec![], vert_from: vec![], edges: vec![], edge_from: vec![], offsets: vec![0], corner_vert: vec![], corner_from: vec![], face_from: vec![], vmix: vec![], cmix: vec![], emix: vec![] } }
    /// Starts with every vertex of the source.
    pub fn with_verts(src: &'a Mesh) -> Self { let mut b = Self::new(src); b.positions = src.positions.clone(); b.vert_from = (0..src.verts_len() as u32).collect(); b }
    /// Starts with every vertex and edge of the source.
    pub fn with_edges(src: &'a Mesh) -> Self { let mut b = Self::with_verts(src); b.edges = src.edges.clone(); b.edge_from = (0..src.edges_len() as u32).collect(); b.reserve_faces(src.faces_len(), src.corners_len()); b }
    pub fn reserve_faces(&mut self, f: usize, c: usize) { self.offsets.reserve(f); self.face_from.reserve(f); self.corner_vert.reserve(c); self.corner_from.reserve(c); }
    pub fn vert(&mut self, p: Vec3, from: u32) -> u32 { self.positions.push(p); self.vert_from.push(from); self.positions.len() as u32 - 1 }
    pub fn edge(&mut self, a: u32, b: u32, from: u32) -> u32 { self.edges.push([a, b]); self.edge_from.push(from); self.edges.len() as u32 - 1 }
    pub fn vmix(&mut self, m: Mix) -> u32 { self.vmix.push(m); (self.vmix.len() as u32 - 1) | MIX }
    pub fn cmix(&mut self, m: Mix) -> u32 { self.cmix.push(m); (self.cmix.len() as u32 - 1) | MIX }
    pub fn emix(&mut self, m: Mix) -> u32 { self.emix.push(m); (self.emix.len() as u32 - 1) | MIX }
    /// Turns a corner code into weighted sources times `k`, for mixing mixes.
    pub fn corner_sources(&self, code: u32, k: f32, out: &mut Mix) {
        let mut add = |i: u32, w: f32| { if let Some(x) = out.iter_mut().find(|x| x.0 == i) { x.1 += w; } else { out.push((i, w)); } };
        if code == NONE { return; }
        if code & MIX != 0 && code & COPY == 0 { let m = &self.cmix[(code & !MIX) as usize]; let s: f32 = m.iter().map(|x| x.1).sum(); for &(i, w) in m { add(i, w * k / s); } } else { add(code & !COPY, k); }
    }
    pub fn face(&mut self, from: u32, corners: impl IntoIterator<Item = (u32, u32)>) -> u32 {
        for (v, c) in corners { self.corner_vert.push(v); self.corner_from.push(c); }
        self.offsets.push(self.corner_vert.len() as u32); self.face_from.push(from); self.face_from.len() as u32 - 1
    }
    /// A source face unchanged; vertices keep their numbers.
    pub fn keep_face(&mut self, f: usize) -> u32 { let r = self.src.face(f); self.corner_vert.extend_from_slice(&self.src.corner_vert[r.clone()]); self.corner_from.extend(r.start as u32..r.end as u32); self.offsets.push(self.corner_vert.len() as u32); self.face_from.push(f as u32); self.face_from.len() as u32 - 1 }
    /// A source face with its vertices renumbered through `t`.
    pub(crate) fn keep_face_as(&mut self, f: usize, t: &[u32]) { let r = self.src.face(f); self.corner_vert.extend(self.src.corner_vert[r.clone()].iter().map(|&v| t[v as usize])); self.corner_from.extend(r.start as u32..r.end as u32); self.offsets.push(self.corner_vert.len() as u32); self.face_from.push(f as u32); }
    pub fn corners_since(&self, start: usize) -> &[u32] { &self.corner_vert[start..] }
    /// Drops vertices where `keep` is false; nothing may use them.
    pub fn drop_verts(&mut self, keep: &[bool]) {
        let mut map = vec![NONE; keep.len()]; let mut n = 0u32;
        for (i, k) in keep.iter().enumerate() { if *k { map[i] = n; self.positions[n as usize] = self.positions[i]; self.vert_from[n as usize] = self.vert_from[i]; n += 1; } }
        self.positions.truncate(n as usize); self.vert_from.truncate(n as usize);
        self.corner_vert.par_iter_mut().with_min_len(PAR).for_each(|v| *v = map[*v as usize]);
        self.edges.par_iter_mut().with_min_len(PAR).for_each(|e| *e = e.map(|v| map[v as usize]));
    }
    /// Drops vertices no face or listed edge uses.
    pub fn drop_unused(&mut self) {
        let mut keep = vec![false; self.positions.len()]; for &v in &self.corner_vert { keep[v as usize] = true; } for e in &self.edges { keep[e[0] as usize] = true; keep[e[1] as usize] = true; }
        self.drop_verts(&keep);
    }
    pub fn finish(self) -> Mesh {
        let Self { src, positions, vert_from, edges, edge_from, offsets, corner_vert, corner_from, face_from, vmix, cmix, emix } = self;
        // Edges: the listed ones first, then what the faces add, in corner order.
        let (edges, from, corner_edge) = {
            let mut at: Vec<u32> = vec![NONE; if edges.is_empty() { 0 } else { src.edges_len() }]; for (i, &e) in edge_from.iter().enumerate() { let e = e as usize; if e < at.len() && at[e] == NONE { at[e] = i as u32; } }
            link(positions.len(), &edges, &offsets, &corner_vert, |c| src.corner_edge.get(corner_from[c] as usize).and_then(|&e| at.get(e as usize)).copied().unwrap_or(NONE))
        }; let efrom: Vec<u32> = from.into_iter().map(|i| if i == NONE { NONE } else { edge_from[i as usize] }).collect();
        let mut attributes = IndexMap::with_capacity(src.attributes.len());
        for (n, a) in &src.attributes {
            let (codes, mixes) = match a.domain { Domain::Point => (&vert_from, &vmix), Domain::Edge => (&efrom, &emix), Domain::Face => (&face_from, &vec![]), Domain::Corner => (&corner_from, &cmix) };
            let data = if n.starts_with(ID) { let AttrData::Int(v) = &a.data else { continue }; AttrData::Int(codes.par_iter().with_min_len(PAR).map(|&c| if c & (COPY | MIX) != 0 { -1 } else { v[c as usize] }).collect()) } else { gather(&a.data, codes, mixes) };
            attributes.insert(n.clone(), Attribute { domain: a.domain, data });
        }
        let weights = if src.weights.is_empty() { vec![] } else {
            vert_from.par_iter().with_min_len(PAR).map(|&c| if c == NONE { VertWeights::new() } else if c & COPY == 0 && c & MIX != 0 {
                let m = &vmix[(c & !MIX) as usize]; let s: f32 = m.iter().map(|x| x.1).sum(); let mut o = VertWeights::new();
                for &(i, k) in m { for &(g, w) in &src.weights[i as usize] { let w = w * k / s; if let Some(x) = o.iter_mut().find(|x| x.0 == g) { x.1 += w; } else { o.push((g, w)); } } } o
            } else { src.weights[(c & !COPY) as usize].clone() }).collect()
        };
        let shape_keys = src.shape_keys.as_ref().map(|k| { let mut k = k.clone(); for key in &mut k.keys {
            // A shape key moves with its vertex; new vertices keep their offset from the mesh where they have no source.
            let AttrData::Float3(v) = gather(&AttrData::Float3(std::mem::take(&mut key.positions)), &vert_from, &vmix) else { continue }; key.positions = v;
            for (i, &c) in vert_from.iter().enumerate() { if c == NONE { key.positions[i] = positions[i]; } }
        } k });
        Mesh { name: src.name.clone(), positions, edges, face_offsets: offsets, corner_vert, corner_edge, attributes, uv_maps: src.uv_maps.clone(), active_uv: src.active_uv, active_render_uv: src.active_render_uv, active_color: src.active_color.clone(), materials: src.materials.clone(), vertex_groups: src.vertex_groups.clone(), weights, shape_keys, custom: src.custom.clone() }
    }
}

fn gather(d: &AttrData, codes: &[u32], mixes: &[Mix]) -> AttrData {
    fn g<T: Clone + Default + Send + Sync>(v: &[T], codes: &[u32], mixed: &[T]) -> Vec<T> {
        codes.par_iter().with_min_len(PAR).map(|&c| if c == NONE { T::default() } else if c & COPY != 0 { v[(c & !COPY) as usize].clone() } else if c & MIX != 0 { mixed[(c & !MIX) as usize].clone() } else { v[c as usize].clone() }).collect()
    }
    let mixed = if mixes.is_empty() { d.empty_like() } else { d.mix(mixes) };
    macro_rules! per { ($($k:ident),+) => { match (d, &mixed) { $((AttrData::$k(v), AttrData::$k(x)) => AttrData::$k(g(v, codes, x)),)+ _ => unreachable!("mix keeps the type") } } }
    per!(Bool, Int, Float, Float2, Float3, Color, ByteColor, Quat, Str)
}

/// Edges of a face list: the listed ones first (loops and repeats go), then what faces add in corner order. Returns them, the listed edge each
/// came from (or NONE), and the edge of each corner. `hint` guesses the listed edge of a corner, which saves a search when right.
fn link(nv: usize, listed: &[[u32; 2]], offsets: &[u32], corner_vert: &[u32], hint: impl Fn(usize) -> u32) -> (Vec<[u32; 2]>, Vec<u32>, Vec<u32>) {
    let nc = corner_vert.len(); let mut uses = vec![0u32; nv]; for &v in corner_vert { uses[v as usize] += 1; } for e in listed { uses[e[0] as usize] += 1; uses[e[1] as usize] += 1; }
    let cap = listed.len().max(nc / 2 + 16); let mut map = EdgeMap::with_uses(uses, cap); let mut from = Vec::with_capacity(cap); let mut now = Vec::with_capacity(listed.len());
    for (i, e) in listed.iter().enumerate() { if e[0] == e[1] { now.push(NONE); continue; } let (x, new) = map.get_or_add(e[0], e[1]); if new { from.push(i as u32); } now.push(x); }
    let mut ce = Vec::with_capacity(nc);
    for w in offsets.windows(2) { let (s, z) = (w[0] as usize, w[1] as usize); for c in s..z {
        let (a, b) = (corner_vert[c], corner_vert[if c + 1 == z { s } else { c + 1 }]);
        if let Some(&e) = now.get(hint(c) as usize) && e != NONE { let [x, y] = map.edges[e as usize]; if (x == a && y == b) || (x == b && y == a) { ce.push(e); continue; } }
        let (e, new) = map.get_or_add(a, b); if new { from.push(NONE); } ce.push(e);
    } }
    (map.edges, from, ce)
}
/// `Mesh::rebuild_edges`, faster: existing edges keep their order and attributes, new ones follow.
pub fn rebuild_edges(m: &mut Mesh) {
    let (e, old, ce) = link(m.verts_len(), &m.edges, &m.face_offsets, &m.corner_vert, |c| m.corner_edge.get(c).copied().unwrap_or(NONE)); m.corner_edge = ce; m.edges = e;
    for a in m.attributes.values_mut().filter(|a| a.domain == Domain::Edge) { a.data = gather(&a.data, &old, &[]); }
}

const ID: &str = ".xen_id";
/// Old index -> new index in each domain; u32::MAX: gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remap { pub verts: Vec<u32>, pub edges: Vec<u32>, pub faces: Vec<u32> }
/// Runs an operation and tells where each old vertex, edge and face went. A face or edge that was cut lives on as its first piece.
pub fn tracked<R>(m: &mut Mesh, f: impl FnOnce(&mut Mesh) -> Result<R>) -> Result<(R, Remap)> {
    let old = [Domain::Point, Domain::Edge, Domain::Face].map(|d| (d, m.domain_len(d), format!("{ID}_{d:?}")));
    for (d, n, name) in &old { m.set_attr(name, *d, AttrData::Int((0..*n as i32).collect()))?; }
    let r = f(m);
    let [verts, edges, faces] = old.map(|(_, n, name)| { let mut o = vec![NONE; n]; if let Some(Attribute { data: AttrData::Int(v), .. }) = m.attributes.shift_remove(&name) { for (i, &x) in v.iter().enumerate() { if let Some(s) = o.get_mut(x as usize).filter(|s| **s == NONE) { *s = i as u32; } } } o });
    Ok((r?, Remap { verts, edges, faces }))
}
