//! Finding the edge between two vertices, fast at any valence.
use crate::Mesh;

/// No element.
pub const NONE: u32 = u32::MAX;

/// Vertex pair -> edge. Edges hang on whichever end has fewer uses, so a pole with a million spokes costs no more than a grid.
pub struct EdgeMap { head: Vec<u32>, next: Vec<u32>, uses: Vec<u32>, pub edges: Vec<[u32; 2]> }
impl EdgeMap {
    pub fn with_uses(uses: Vec<u32>, cap: usize) -> Self { Self { head: vec![NONE; uses.len().max(1)], next: Vec::with_capacity(cap), edges: Vec::with_capacity(cap), uses } }
    pub fn new(m: &Mesh) -> Self {
        let mut uses = vec![0u32; m.verts_len()]; for v in m.edges.iter().flatten() { if let Some(u) = uses.get_mut(*v as usize) { *u += 1; } }
        let mut s = Self::with_uses(uses, m.edges_len()); for e in &m.edges { s.push(e[0], e[1]); } s
    }
    /// A vertex the mesh does not have counts as busy and shares the last list: bad indices are for `validate` to report, not a crash.
    #[inline] fn key(&self, a: u32, b: u32) -> usize { let u = |v: u32| self.uses.get(v as usize).copied().unwrap_or(NONE); let (x, y) = (u(a), u(b)); ((if x < y || (x == y && a < b) { a } else { b }) as usize).min(self.head.len() - 1) }
    #[inline] fn find(&self, k: usize, a: u32, b: u32) -> u32 { let mut e = self.head[k]; while e != NONE { let [x, y] = self.edges[e as usize]; if (x == a && y == b) || (x == b && y == a) { return e; } e = self.next[e as usize]; } NONE }
    #[inline] pub fn get(&self, a: u32, b: u32) -> Option<u32> { let e = self.find(self.key(a, b), a, b); (e != NONE).then_some(e) }
    fn push(&mut self, a: u32, b: u32) -> u32 { let k = self.key(a, b); let e = self.edges.len() as u32; self.edges.push([a, b]); self.next.push(self.head[k]); self.head[k] = e; e }
    /// The edge, and whether it is new.
    #[inline] pub fn get_or_add(&mut self, a: u32, b: u32) -> (u32, bool) { let k = self.key(a, b); let e = self.find(k, a, b); if e != NONE { return (e, false); } let e = self.edges.len() as u32; self.edges.push([a, b]); self.next.push(self.head[k]); self.head[k] = e; (e, true) }
}

/// Below this many faces new edges keep the order they are met in.
pub const SPLIT_FACES: usize = 1000;
/// Edges of a face list in Blender's order: the listed ones first, as they are (repeats go, and with `drop_loops` those from a vertex to itself), then
/// what the faces add, as [low, high], each face walked from its closing edge. From 1000 faces on the new ones come in 8 groups by low vertex % 8
/// (Blender uses fewer groups on machines with few threads; here it is always 8). Returns the edges, the listed edge each came from (or NONE), and the
/// edge of each corner. `hint` guesses the listed edge of a corner, which saves a search when right.
pub fn link(nv: usize, drop_loops: bool, listed: &[[u32; 2]], offsets: &[u32], corner_vert: &[u32], hint: impl Fn(usize) -> u32) -> (Vec<[u32; 2]>, Vec<u32>, Vec<u32>) {
    let nc = corner_vert.len(); let mut uses = vec![0u32; nv]; for v in corner_vert.iter().chain(listed.iter().flatten()) { if let Some(u) = uses.get_mut(*v as usize) { *u += 1; } }
    let cap = listed.len().max(nc / 2 + 16); let mut map = EdgeMap::with_uses(uses, cap); let mut from = Vec::with_capacity(cap); let mut now = Vec::with_capacity(listed.len());
    for (i, e) in listed.iter().enumerate() { if drop_loops && e[0] == e[1] { now.push(NONE); continue; } let (x, new) = map.get_or_add(e[0], e[1]); if new { from.push(i as u32); } now.push(x); }
    let old = map.edges.len(); let mut ce = vec![0u32; nc];
    for w in offsets.windows(2) { let (s, z) = (w[0] as usize, (w[1] as usize).min(nc)); if z <= s { continue; } for c in std::iter::once(z - 1).chain(s..z - 1) {
        let (a, b) = (corner_vert[c], corner_vert[if c + 1 == z { s } else { c + 1 }]);
        if let Some(&e) = now.get(hint(c) as usize) && e != NONE { let [x, y] = map.edges[e as usize]; if (x == a && y == b) || (x == b && y == a) { ce[c] = e; continue; } }
        ce[c] = map.get_or_add(a.min(b), a.max(b)).0;
    } }
    let mut edges = map.edges; from.resize(edges.len(), NONE);
    if offsets.len() > SPLIT_FACES && edges.len() > old {
        let mut at = [0usize; 9]; for e in &edges[old..] { at[(e[0] % 8) as usize + 1] += 1; } at[0] = old; for i in 1..9 { at[i] += at[i - 1]; }
        let new = edges[old..].to_vec(); let to: Vec<u32> = new.iter().map(|e| { let g = &mut at[(e[0] % 8) as usize]; edges[*g] = *e; *g += 1; (*g - 1) as u32 }).collect(); for e in &mut ce { if *e as usize >= old { *e = to[*e as usize - old]; } }
    }
    (edges, from, ce)
}
