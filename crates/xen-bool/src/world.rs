//! Operands on one integer grid: welded nodes, exact triangles, canonical edges, connected parts.
use crate::{bvh::Bb, geom::*, hash::*, settle::*, tri::ear_clip, BoolOp};
use rayon::prelude::*;
use std::borrow::Cow;
use xen_core::{Mat4, Mesh, Result, Vec3, XenError};

pub const NONE: u32 = u32::MAX;

pub struct Op<'a> { pub mesh: Cow<'a, Mesh>, pub v0: u32, /// First global edge: the mesh's edges, then the triangulation's diagonals.
    pub e0: u32, pub t0: u32, pub f0: u32, /// Every edge is passed equally often in both directions, so winding numbers are exact.
    pub closed: bool }
impl Op<'_> { pub fn tri_start(&self, f: usize) -> usize { self.t0 as usize + self.mesh.face_offsets[f] as usize - 2 * f } }

pub struct World<'a> {
    pub ops: Vec<Op<'a>>, /// Grid units per scene unit.
    pub scale: f64, /// Grid position of every input vertex; a node is the first vertex at its place.
    pub ip: Vec<V3>, pub node: Vec<u32>, pub at: Weld,
    pub tris: Vec<[u32; 3]>, pub te: Vec<[u32; 3]>, pub corners: Vec<[u32; 3]>, pub tri_face: Vec<u32>, pub tri_op: Vec<u32>, /// Zero area on the grid.
    pub dead: Vec<bool>, pub edge_ends: Vec<[u32; 2]>, /// Canonical id of each edge; empty when every edge is its own.
    pub canon: Vec<u32>, pub parts: Vec<Part>, /// Whether and how far faces in one plane were moved.
    pub settled: Option<Settled>,
}
/// Input vertices by position: an open table of vertex numbers.
#[derive(Default)]
pub struct Weld { slot: Vec<u32> }
impl Weld {
    fn new(n: usize) -> Weld { Weld { slot: vec![NONE; (n * 2).next_power_of_two().max(16)] } }
    fn find(&self, ip: &[V3], p: &V3) -> usize {
        let h = p.iter().fold(0u64, |h, &x| { let m = (h.rotate_left(23) ^ x as u64) as u128 * 0x9E37_79B9_7F4A_7C15_u128; m as u64 ^ (m >> 64) as u64 }); let k = self.slot.len() - 1; let mut i = h as usize & k;
        while self.slot[i] != NONE && ip[self.slot[i] as usize] != *p { i = (i + 1) & k; } i
    }
    /// The first vertex at p; `v` if there was none.
    fn insert(&mut self, ip: &[V3], p: &V3, v: u32) -> u32 { let i = self.find(ip, p); if self.slot[i] == NONE { self.slot[i] = v; } self.slot[i] }
    pub fn get(&self, ip: &[V3], p: &V3) -> Option<u32> { if self.slot.is_empty() { return None; } Some(self.slot[self.find(ip, p)]).filter(|&n| n != NONE) }
}
pub struct Part { pub op: u32, pub bb: Bb, pub tris: PartTris }
pub enum PartTris { Range(u32, u32), List(Vec<u32>) }
impl Part { pub fn to_vec(&self) -> Vec<u32> { match &self.tris { PartTris::Range(a, b) => (*a..*b).collect(), PartTris::List(v) => v.clone() } } }

fn check(m: &Mesh, i: usize) -> Result<()> {
    let bad = |s: String| Err(XenError::invalid(format!("boolean operand {i} ('{}'): {s}", m.name)));
    let (nv, ne) = (m.verts_len() as u32, m.edges_len() as u32);
    if let Some(v) = m.positions.par_iter().position_any(|p| !p.is_finite()) { return bad(format!("vertex {v} is not finite")); }
    if m.corner_edge.len() != m.corner_vert.len() { return bad("corner_edge and corner_vert differ in length; call rebuild_edges()".into()); }
    if m.faces_len() > 0 && (m.face_offsets[0] != 0 || m.face_offsets[m.faces_len()] as usize != m.corners_len()) || (m.faces_len() == 0 && m.corners_len() > 0) { return bad("face offsets do not span the corners".into()); }
    if m.face_offsets.windows(2).any(|w| w[1] < w[0] + 3) { return bad("a face has under 3 corners".into()); }
    if m.corner_vert.par_iter().any(|&v| v >= nv) || m.corner_edge.par_iter().any(|&e| e >= ne) { return bad("a corner names a missing vertex or edge".into()); }
    if let Some((n, _)) = m.attributes.iter().find(|(_, a)| a.data.len() != m.domain_len(a.domain)) { return bad(format!("attribute '{n}' has the wrong length")); }
    if !m.weights.is_empty() && m.weights.len() != m.verts_len() { return bad("vertex weights have the wrong length".into()); }
    Ok(())
}

impl<'a> World<'a> {
    pub fn new(input: &[(&'a Mesh, Mat4)], settle_for: Option<BoolOp>) -> Result<World<'a>> {
        for (i, (m, x)) in input.iter().enumerate() { check(m, i)?; if !x.is_finite() { return Err(XenError::invalid(format!("boolean operand {i} ('{}') has a transform that is not finite", m.name))); } }
        let meshes: Vec<Cow<'a, Mesh>> = input.par_iter().map(|&(m, x)| if x == Mat4::IDENTITY { Cow::Borrowed(m) } else {
            // Positions in f64, so a rotation costs one rounding; the rest (custom normals) as Mesh::transform does it.
            let d = x.as_dmat4(); let p: Vec<Vec3> = m.positions.par_iter().with_min_len(4096).map(|p| d.transform_point3(p.as_dvec3()).as_vec3()).collect();
            let mut c = m.clone(); c.shape_keys = None; c.transform(&x); c.positions = p; if d.determinant() < 0.0 { c.flip_faces(None); } Cow::Owned(c)
        }).collect();
        let big = meshes.iter().flat_map(|m| m.positions.par_iter().map(|p| p.abs().max_element()).reduce_with(f32::max)).fold(0f32, f32::max) as f64;
        if !big.is_finite() { return Err(XenError::invalid("a boolean operand's transform moves vertices out of the range of 32-bit floats")); }
        let scale = if big > 0.0 { let mut e = BITS - big.log2().ceil() as i32; while big * 2f64.powi(e) > (1i64 << BITS) as f64 { e -= 1; } 2f64.powi(e) } else { 1.0 };
        let mut ops = Vec::with_capacity(meshes.len()); let (mut v0, mut e0, mut t0, mut f0) = (0u64, 0u64, 0u64, 0u64);
        for mesh in meshes {
            let (nc, nf) = (mesh.corners_len() as u64, mesh.faces_len() as u64); let (nv, ne) = (mesh.verts_len() as u64, mesh.edges_len() as u64);
            ops.push(Op { mesh, v0: v0 as u32, e0: e0 as u32, t0: t0 as u32, f0: f0 as u32, closed: true });
            v0 += nv; e0 += ne + (nc - 3 * nf); t0 += nc - 2 * nf; f0 += nf;
        }
        if v0.max(e0).max(t0) * 2 > u32::MAX as u64 / 2 { return Err(XenError::unsupported("booleans over a billion elements")); }
        let mut ip: Vec<V3> = ops.iter().flat_map(|o| &o.mesh.positions[..]).map(|p| p.to_array().map(|c| (c as f64 * scale).round() as i64)).collect();
    crate::lap("grid");
        let settled = settle_for.and_then(|k| settle(&ops, &mut ip, scale, big, k));
    crate::lap("settle");
        // Weld by position, over all operands.
        let mut at = Weld::new(ip.len()); let mut multi = vec![false; ip.len()]; let mut any = false;
        let node: Vec<u32> = ip.iter().enumerate().map(|(i, p)| { let n = at.insert(&ip, p, i as u32); if n != i as u32 { multi[n as usize] = true; any = true; } n }).collect();

    crate::lap("weld");
        let nt = t0 as usize; let (mut tris, mut te, mut corners, mut tri_face) = (vec![[0u32; 3]; nt], vec![[0u32; 3]; nt], vec![[0u32; 3]; nt], vec![0u32; nt]);
        let mut edge_ends = vec![[0u32; 2]; e0 as usize]; let mut tri_op = vec![0u32; nt];
        {
            let (mut a, mut b, mut c, mut d, mut e, mut g) = (&mut tris[..], &mut te[..], &mut corners[..], &mut tri_face[..], &mut edge_ends[..], &mut tri_op[..]);
            let mut jobs = vec![];
            for (oi, o) in ops.iter().enumerate() {
                let m = &*o.mesh; let nf = m.faces_len(); let ne = m.edges_len();
                let (el, er) = std::mem::take(&mut e).split_at_mut(ne); e = er; for (x, y) in el.iter_mut().zip(&m.edges) { *x = y.map(|v| node.get((o.v0 + v) as usize).copied().unwrap_or(0)); }
                let mut f = 0;
                while f < nf {
                    let g1 = (f + 4096).min(nf); let (c0, c1) = (m.face_offsets[f] as usize, m.face_offsets[g1] as usize); let n = c1 - c0 - 2 * (g1 - f); let dn = c1 - c0 - 3 * (g1 - f);
                    let (x, y) = std::mem::take(&mut a).split_at_mut(n); a = y; let (x1, y) = std::mem::take(&mut b).split_at_mut(n); b = y; let (x2, y) = std::mem::take(&mut c).split_at_mut(n); c = y;
                    let (x3, y) = std::mem::take(&mut d).split_at_mut(n); d = y; let (x4, y) = std::mem::take(&mut e).split_at_mut(dn); e = y; let (x5, y) = std::mem::take(&mut g).split_at_mut(n); g = y; x5.fill(oi as u32);
                    jobs.push((o, f..g1, x, x1, x2, x3, x4)); f = g1;
                }
            }
            jobs.into_par_iter().for_each(|(o, faces, tris, te, cor, tf, diag)| {
                let m = &*o.mesh; let f0 = faces.start; let (mut t, mut dg) = (0, 0); let d0 = o.e0 + m.edges_len() as u32 + (m.face_offsets[f0] - 3 * f0 as u32);
                for f in faces {
                    let r = m.face(f); let c0 = r.start as u32; let vs = &m.corner_vert[r.clone()]; let es = &m.corner_edge[r.clone()]; let n = vs.len();
                    let nd = |i: u32| node[(o.v0 + vs[i as usize]) as usize]; let ed = |i: u32| o.e0 + es[i as usize];
                    let mut put = |c: [u32; 3], e: [u32; 3]| { tris[t] = c.map(nd); te[t] = e; cor[t] = c.map(|i| c0 + i); tf[t] = f as u32; t += 1; };
                    if n == 3 { put([0, 1, 2], [ed(0), ed(1), ed(2)]); }
                    else if n == 4 {
                        let k = d0 + dg as u32;
                        if quad_splits_13(std::array::from_fn(|i| m.positions[vs[i] as usize]), std::array::from_fn(|i| ip[(o.v0 + vs[i]) as usize])) { put([0, 1, 3], [ed(0), k, ed(3)]); put([1, 2, 3], [ed(1), ed(2), k]); diag[dg] = [nd(1), nd(3)]; }
                        else { put([0, 1, 2], [ed(0), ed(1), k]); put([0, 2, 3], [k, ed(2), ed(3)]); diag[dg] = [nd(0), nd(2)]; }
                        dg += 1;
                    } else {
                        let p: Vec<V3> = (0..n).map(|i| ip[(o.v0 + vs[i]) as usize]).collect(); let (u, v) = polygon_uv(&p); let q: Vec<[i64; 2]> = p.iter().map(|p| [p[u], p[v]]).collect();
                        let mut ids: Map<(u32, u32), u32> = Map::default();
                        for c in ear_clip(&q).0 {
                            let e: [u32; 3] = std::array::from_fn(|i| { let (a, b) = (c[i], c[(i + 1) % 3]); if (a + 1) % n as u32 == b { ed(a) } else if (b + 1) % n as u32 == a { ed(b) } else { *ids.entry(pair(a, b)).or_insert_with(|| { diag[dg] = [nd(a), nd(b)]; dg += 1; d0 + dg as u32 - 1 }) } });
                            put(c, e);
                        }
                    }
                }
            });
        }
    crate::lap("triangulate");
        // One id for edges that now join the same two nodes; one welded end is enough, as in a flat triangle with a doubled corner.
        let mut canon: Vec<u32> = vec![];
        if any {
            let mut h: Map<(u32, u32), u32> = Map::default(); canon = (0..edge_ends.len() as u32).collect();
            for (i, e) in edge_ends.iter().enumerate() { if multi[e[0] as usize] || multi[e[1] as usize] { canon[i] = *h.entry(pair(e[0], e[1])).or_insert(i as u32); } }
            { te.par_iter_mut().with_min_len(8192).for_each(|t| *t = t.map(|e| canon[e as usize])); }
        }
        let dead: Vec<bool> = tris.par_iter().with_min_len(8192).map(|t| { let [a, b, c] = t.map(|n| ip[n as usize]); a == b || b == c || a == c || crossi(sub(b, a), sub(c, a)) == [0; 3] }).collect();
    crate::lap("canon, dead");
        let mut w = World { ops, scale, ip, node, at, tris, te, corners, tri_face, tri_op, dead, edge_ends, canon, parts: vec![], settled };
        crate::lap("move"); w.find_closed(); crate::lap("closed"); w.find_parts(); Ok(w)
    }
    fn find_closed(&mut self) {
        let mut sum = vec![0i32; self.edge_ends.len()];
        for i in 0..self.ops.len() {
            let r = self.op_tris(i);
            let dir = |t: usize, k: usize| { let (a, b) = (self.tris[t][k], self.tris[t][(k + 1) % 3]); (a < b) as i32 - (b < a) as i32 };
            for t in r.clone() { for k in 0..3 { sum[self.te[t][k] as usize] += dir(t, k); } }
            self.ops[i].closed = r.clone().all(|t| self.te[t].iter().all(|&e| sum[e as usize] == 0));
            if !self.ops[i].closed { for t in r { for e in self.te[t] { sum[e as usize] = 0; } } }
        }
    }
    pub fn op_tris(&self, i: usize) -> std::ops::Range<usize> { let a = self.ops[i].t0 as usize; a..self.ops.get(i + 1).map_or(self.tris.len(), |o| o.t0 as usize) }
    pub fn tri_bb(&self, t: u32) -> Bb {
        let op = &self.ops[self.tri_op[t as usize] as usize]; let mut b = Bb::EMPTY;
        for c in self.corners[t as usize] { let p = op.mesh.positions[op.mesh.corner_vert[c as usize] as usize].to_array(); b.grow(&Bb { lo: p, hi: p }); }
        // The grid can move tiny coordinates by half a unit.
        let e = (1.0 / self.scale + self.settled.as_ref().map_or(0.0, |s| s.pad * 1.001)) as f32; Bb { lo: b.lo.map(|x| x - e), hi: b.hi.map(|x| x + e) }
    }
    fn find_parts(&mut self) {
        let mut last = vec![NONE; self.edge_ends.len()]; let mut uf = Uf::new(self.tris.len());
        for t in 0..self.tris.len() { let op0 = self.ops[self.tri_op[t] as usize].t0; for e in self.te[t] { let l = &mut last[e as usize]; if *l != NONE && *l >= op0 && *l != t as u32 { uf.join(*l, t as u32); } *l = t as u32; } }
        let mut parts = vec![];
        for i in 0..self.ops.len() {
            let r = self.op_tris(i); if r.is_empty() { continue; }
            let roots: Vec<u32> = r.clone().map(|t| uf.root(t as u32)).collect();
            if roots.iter().all(|&x| x == roots[0]) { parts.push((i as u32, PartTris::Range(r.start as u32, r.end as u32))); continue; }
            let mut slot: Map<u32, usize> = Map::default(); let mut lists: Vec<Vec<u32>> = vec![];
            for (k, &x) in roots.iter().enumerate() { let s = *slot.entry(x).or_insert_with(|| { lists.push(vec![]); lists.len() - 1 }); lists[s].push((r.start + k) as u32); }
            parts.extend(lists.into_iter().map(|l| (i as u32, PartTris::List(l))));
        }
        self.parts = parts.into_par_iter().map(|(op, tris)| {
            let j = |mut a: Bb, b: Bb| { a.grow(&b); a };
            let bb = match &tris { PartTris::Range(a, b) => (*a..*b).into_par_iter().with_min_len(4096).map(|t| self.tri_bb(t)).reduce(|| Bb::EMPTY, j), PartTris::List(l) => l.iter().map(|&t| self.tri_bb(t)).fold(Bb::EMPTY, j) };
            Part { op, bb, tris }
        }).collect();
    }
}

/// Newell normal's projection for a polygon on the grid, by its largest component (f64 is enough: any projection is allowed).
pub fn polygon_uv(p: &[V3]) -> (usize, usize) {
    let mut n = [0f64; 3]; for i in 1..p.len() - 1 { let c = crossi(sub(p[i], p[0]), sub(p[i + 1], p[0])); for k in 0..3 { n[k] += c[k] as f64; } }
    let a = n.map(f64::abs); let k = if a[0] >= a[1] && a[0] >= a[2] { 0 } else if a[1] >= a[2] { 1 } else { 2 };
    if n[k] >= 0.0 { ((k + 1) % 3, (k + 2) % 3) } else { ((k + 2) % 3, (k + 1) % 3) }
}
/// The diagonal Mesh::loop_tris picks, unless it leaves a flat triangle that the other one avoids.
fn quad_splits_13(p: [Vec3; 4], g: [V3; 4]) -> bool {
    let n = xen_core::newell(p.into_iter()).as_vec3(); let ok = |a: usize, b: usize, c: usize| (p[b] - p[a]).cross(p[c] - p[a]).dot(n) > 0.0;
    let (d02, d13) = (ok(0, 1, 2) && ok(0, 2, 3), ok(0, 1, 3) && ok(1, 2, 3));
    let pick = d13 && (!d02 || p[1].distance_squared(p[3]) < p[0].distance_squared(p[2]) * 0.99999);
    let flat = |a: usize, b: usize, c: usize| crossi(sub(g[b], g[a]), sub(g[c], g[a])) == [0; 3];
    let (f13, f02) = (flat(0, 1, 3) || flat(1, 2, 3), flat(0, 1, 2) || flat(0, 2, 3)); if pick { !f13 || f02 } else { f02 && !f13 }
}
