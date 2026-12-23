//! A mesh that is edited in place: edges and faces can be cut, turned, joined and removed one at a time, each step touching only its
//! surroundings. [`Live::finish`] closes the gaps and carries every attribute over. Slots keep their numbers until then.
use xen_mesh::edit::*;
use xen_core::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cor { pub v: u32, pub e: u32, /// Where the corner's attributes come from: a corner of the source, `copy(c)`, [`NONE`] or a mix.
    pub from: u32 }
type Row = SmallVec<[Cor; 4]>;
pub struct Live<'a> {
    pub src: &'a Mesh, pub co: Vec<Vec3>, pub v_on: Vec<bool>, v_from: Vec<u32>, pub ends: Vec<[u32; 2]>, pub e_on: Vec<bool>, e_from: Vec<u32>, pub faces: Vec<Row>, pub f_on: Vec<bool>, f_from: Vec<u32>,
    /// Edges at each vertex; faces at each edge.
    pub ve: Vec<SmallVec<[u32; 6]>>, pub ef: Vec<SmallVec<[u32; 2]>>, vmix: Vec<Mix>, cmix: Vec<Mix>, emix: Vec<Mix>,
}
const MIX: u32 = 1 << 30;
/// Where the slots went.
#[derive(Clone, Debug, Default)]
pub struct Moved { pub v: Vec<u32>, pub e: Vec<u32>, pub f: Vec<u32> }
impl Moved {
    pub fn of(t: &[u32], l: impl IntoIterator<Item = u32>) -> Vec<u32> { l.into_iter().map(|i| t[i as usize]).filter(|x| *x != NONE).collect() }
    pub fn geom(&self, g: &xen_mesh::ops::Geom) -> xen_mesh::ops::Geom { let f = |t: &[u32], l: &[u32]| Self::of(t, l.iter().copied()); xen_mesh::ops::Geom { verts: f(&self.v, &g.verts), edges: f(&self.e, &g.edges), faces: f(&self.f, &g.faces) } }
}
impl<'a> Live<'a> {
    pub fn new(src: &'a Mesh) -> Self {
        let (nv, ne, nf) = (src.verts_len(), src.edges_len(), src.faces_len()); let mut ve = vec![SmallVec::new(); nv]; let mut ef = vec![SmallVec::new(); ne]; for (i, e) in src.edges.iter().enumerate() { ve[e[0] as usize].push(i as u32); ve[e[1] as usize].push(i as u32); }
        let faces: Vec<Row> = (0..nf).map(|f| src.face(f).map(|c| { let e = src.corner_edge[c]; ef[e as usize].push(f as u32); Cor { v: src.corner_vert[c], e, from: c as u32 } }).collect()).collect();
        Self { src, co: src.positions.clone(), v_on: vec![true; nv], v_from: (0..nv as u32).collect(), ends: src.edges.clone(), e_on: vec![true; ne], e_from: (0..ne as u32).collect(), faces, f_on: vec![true; nf], f_from: (0..nf as u32).collect(), ve, ef, vmix: vec![], cmix: vec![], emix: vec![] }
    }
    // ---- looking ----
    pub fn verts(&self) -> impl Iterator<Item = u32> + '_ { (0..self.co.len() as u32).filter(|&i| self.v_on[i as usize]) }
    pub fn other(&self, e: u32, v: u32) -> u32 { let [a, b] = self.ends[e as usize]; if a == v { b } else { a } }
    pub fn find(&self, a: u32, b: u32) -> Option<u32> { let (a, b) = if self.ve[a as usize].len() > self.ve[b as usize].len() { (b, a) } else { (a, b) }; self.ve[a as usize].iter().copied().find(|&e| self.other(e, a) == b) }
    pub fn at(&self, f: u32, v: u32) -> Option<usize> { self.faces[f as usize].iter().position(|c| c.v == v) }
    /// The corner of a face from which an edge starts.
    pub fn side(&self, f: u32, e: u32) -> usize { self.faces[f as usize].iter().position(|c| c.e == e).unwrap_or(0) }
    pub fn vf(&self, v: u32) -> SmallVec<[u32; 8]> { let mut o: SmallVec<[u32; 8]> = SmallVec::new(); for &e in &self.ve[v as usize] { for &f in &self.ef[e as usize] { if !o.contains(&f) { o.push(f); } } } o }
    pub fn p(&self, v: u32) -> DVec3 { self.co[v as usize].as_dvec3() }
    pub fn normal(&self, f: u32) -> DVec3 { newell(self.faces[f as usize].iter().map(|c| self.co[c.v as usize])).normalize_or_zero() }
    /// Faces count by the angle they have at the vertex.
    pub fn vert_normal(&self, v: u32) -> DVec3 { self.vf(v).iter().map(|&f| { let r = &self.faces[f as usize]; let n = r.len(); let i = self.at(f, v).unwrap_or(0); let d = |j: usize| (self.p(r[j].v) - self.p(v)).normalize_or_zero(); self.normal(f) * d((i + n - 1) % n).angle_between(d((i + 1) % n)) }).filter(|n| n.is_finite()).sum::<DVec3>().normalize_or_zero() }
    pub fn area(&self, f: u32) -> f64 { newell(self.faces[f as usize].iter().map(|c| self.co[c.v as usize])).length() * 0.5 }
    pub fn center(&self, f: u32) -> DVec3 { let r = &self.faces[f as usize]; r.iter().map(|c| self.p(c.v)).sum::<DVec3>() / r.len() as f64 }
    pub fn len(&self, e: u32) -> f64 { let [a, b] = self.ends[e as usize]; self.p(a).distance(self.p(b)) }
    /// The face with exactly these vertices.
    pub fn find_face(&self, v: &[u32]) -> Option<u32> { let e = self.find(v[0], v[1])?; self.ef[e as usize].iter().copied().find(|&f| { let r = &self.faces[f as usize]; r.len() == v.len() && r.iter().all(|c| v.contains(&c.v)) }) }
    // ---- sources ----
    pub fn v_mix(&mut self, m: Mix) -> u32 { self.vmix.push(m); (self.vmix.len() as u32 - 1) | MIX }
    pub fn c_mix(&mut self, m: Mix) -> u32 { self.cmix.push(m); (self.cmix.len() as u32 - 1) | MIX }
    fn sources(mixes: &[Mix], code: u32, k: f32, out: &mut Mix) { let mut add = |i: u32, w: f32| if let Some(x) = out.iter_mut().find(|x| x.0 == i) { x.1 += w; } else { out.push((i, w)); }; if code == NONE { return; } if code & COPY == 0 && code & MIX != 0 { let m = &mixes[(code & !MIX) as usize]; let s: f32 = m.iter().map(|x| x.1).sum(); for &(i, w) in m { add(i, w * k / s); } } else { add(code & !COPY, k); } }
    /// A blend of corners given by their codes.
    pub fn blend_corners(&mut self, l: &[(u32, f32)]) -> u32 { let mut o = Mix::new(); for &(c, k) in l { Self::sources(&self.cmix, c, k, &mut o); } if o.is_empty() { NONE } else { self.c_mix(o) } }
    /// A blend of vertices given by their slots.
    pub fn blend_verts(&mut self, l: &[(u32, f32)]) -> u32 { let mut o = Mix::new(); for &(v, k) in l { Self::sources(&self.vmix, self.v_from[v as usize], k, &mut o); } if o.is_empty() { NONE } else { self.v_mix(o) } }
    /// The code of a new element that takes after an old one.
    pub fn like(code: u32) -> u32 { if code == NONE || code & MIX != 0 { code } else { copy(code) } }
    pub fn vert_like(&self, v: u32) -> u32 { Self::like(self.v_from[v as usize]) }
    pub fn edge_like(&self, e: u32) -> u32 { Self::like(self.e_from[e as usize]) }
    pub fn face_like(&self, f: u32) -> u32 { Self::like(self.f_from[f as usize]) }
    // ---- making ----
    pub fn vert(&mut self, p: Vec3, from: u32) -> u32 { self.co.push(p); self.v_on.push(true); self.v_from.push(from); self.ve.push(SmallVec::new()); self.co.len() as u32 - 1 }
    /// The edge between two vertices, made if there is none.
    pub fn edge(&mut self, a: u32, b: u32, from: u32) -> u32 { if let Some(e) = self.find(a, b) { return e; } let i = self.ends.len() as u32; self.ends.push([a, b]); self.e_on.push(true); self.e_from.push(from); self.ef.push(SmallVec::new()); self.ve[a as usize].push(i); self.ve[b as usize].push(i); i }
    /// `corners`: vertex and corner source, in order.
    pub fn face(&mut self, corners: &[(u32, u32)], from: u32) -> u32 {
        let i = self.faces.len() as u32; let n = corners.len(); let row = (0..n).map(|k| { let e = self.edge(corners[k].0, corners[(k + 1) % n].0, NONE); self.ef[e as usize].push(i); Cor { v: corners[k].0, e, from: corners[k].1 } }).collect(); self.faces.push(row); self.f_on.push(true); self.f_from.push(from); i
    }
    pub fn kill_face(&mut self, f: u32) { if !std::mem::replace(&mut self.f_on[f as usize], false) { return; } for c in std::mem::take(&mut self.faces[f as usize]) { self.ef[c.e as usize].retain(|x| *x != f); } }
    pub fn kill_edge(&mut self, e: u32) { if !std::mem::replace(&mut self.e_on[e as usize], false) { return; } for f in self.ef[e as usize].clone() { self.kill_face(f); } for v in self.ends[e as usize] { self.ve[v as usize].retain(|x| *x != e); } }
    pub fn kill_vert(&mut self, v: u32) { if !std::mem::replace(&mut self.v_on[v as usize], false) { return; } for e in std::mem::take(&mut self.ve[v as usize]) { self.kill_edge(e); } }
    // ---- changing ----
    /// Puts a vertex on an edge, `t` of the way from `a`. The edge keeps its part at `a`; returns the vertex and the other part.
    pub fn split_edge(&mut self, e: u32, a: u32, t: f64) -> (u32, u32) {
        let b = self.other(e, a); let from = self.blend_verts(&[(a, 1.0 - t as f32), (b, t as f32)]); let v = self.vert(self.p(a).lerp(self.p(b), t).as_vec3(), from); let g = self.ends.len() as u32; let like = self.edge_like(e);
        self.ends[e as usize] = if self.ends[e as usize][0] == a { [a, v] } else { [v, a] }; self.ends.push(if self.ends[e as usize][0] == a { [v, b] } else { [b, v] }); self.e_on.push(true); self.e_from.push(like); self.ve[b as usize].retain(|x| *x != e); self.ve[b as usize].push(g); self.ve[v as usize].extend([e, g]); let faces = self.ef[e as usize].clone(); self.ef.push(faces.clone());
        for f in faces { let i = self.side(f, e); let r = &self.faces[f as usize]; let (c, n) = (r[i], r[(i + 1) % r.len()]); let fwd = c.v == a; let k = if fwd { t } else { 1.0 - t } as f32; let from = self.blend_corners(&[(c.from, 1.0 - k), (n.from, k)]); let r = &mut self.faces[f as usize]; if !fwd { r[i].e = g; } r.insert(i + 1, Cor { v, e: if fwd { g } else { e }, from }); }
        (v, g)
    }
    /// Cuts a face between two of its corners. The face keeps the corners from i to j; returns the new face and the edge.
    pub fn split_face(&mut self, f: u32, i: usize, j: usize) -> (u32, u32) {
        let r = self.faces[f as usize].clone(); let n = r.len(); let e = self.edge(r[i].v, r[j].v, NONE); let run = |a: usize, b: usize| { let mut o: Row = SmallVec::new(); let mut k = a; loop { o.push(r[k]); if k == b { break; } k = (k + 1) % n; } let l = o.len() - 1; o[l].e = e; o };
        let (mut keep, mut new) = (run(i, j), run(j, i)); let l = keep.len() - 1; keep[l].from = r[j].from; new[0].from = Self::like(new[0].from); let l = new.len() - 1; new[l].from = Self::like(new[l].from); let g = self.faces.len() as u32;
        for c in &new[..new.len() - 1] { for x in self.ef[c.e as usize].iter_mut() { if *x == f { *x = g; } } } self.ef[e as usize].extend([f, g]); let like = self.face_like(f); self.faces[f as usize] = keep; self.faces.push(new); self.f_on.push(true); self.f_from.push(like); (g, e)
    }
    pub fn edge_after(&mut self, e: u32, other: u32) { self.e_from[e as usize] = self.e_from[other as usize]; }
    pub fn set_edge_from(&mut self, e: u32, code: u32) { self.e_from[e as usize] = code; }
    /// Joins the two faces of an edge into the first, over all the edges in a row that they share there; vertices left without an edge go
    /// too. None when the outline would touch itself or there are not two faces.
    pub fn join(&mut self, e: u32) -> Option<u32> {
        let &[f, g] = &self.ef[e as usize][..] else { return None }; if f == g { return None; } let (rf, rg) = (self.faces[f as usize].clone(), self.faces[g as usize].clone()); let (n, m) = (rf.len(), rg.len()); let (mut i, mut j) = (self.side(f, e), self.side(g, e)); if rf[i].v == rg[j].v { return None; }
        let mut k = 1; while k < n.min(m) && rf[(i + n - 1) % n].e == rg[(j + 1) % m].e { i = (i + n - 1) % n; j = (j + 1) % m; k += 1; } while k < n.min(m) && rf[(i + k) % n].e == rg[(j + m - k) % m].e { k += 1; } if k >= n || k >= m { return None; }
        // f holds the shared run as sides i .. i+k, g as sides j-k+1 .. j.
        let mut row: Row = SmallVec::new(); for t in k..n { row.push(rf[(i + t) % n]); } let mut c = rf[i]; c.e = rg[(j + 1) % m].e; row.push(c); for t in 2..=m - k { row.push(rg[(j + t) % m]); }
        let mut s: SmallVec<[u32; 16]> = row.iter().map(|c| c.v).collect(); s.sort_unstable(); if row.len() < 3 || s.windows(2).any(|w| w[0] == w[1]) { return None; }
        for c in &rg { self.ef[c.e as usize].retain(|x| *x != g); } for c in &rf { self.ef[c.e as usize].retain(|x| *x != f); } for c in &row { self.ef[c.e as usize].push(f); } self.faces[f as usize] = row; self.faces[g as usize].clear(); self.f_on[g as usize] = false;
        for t in 0..k { let c = rf[(i + t) % n]; self.kill_edge(c.e); if t > 0 && self.ve[c.v as usize].is_empty() { self.kill_vert(c.v); } } Some(f)
    }
    /// Removes a vertex with exactly two edges, joining them. False when that cannot be: the ends are joined already or a face would lose its area.
    pub fn melt(&mut self, v: u32) -> bool {
        let &[e, g] = &self.ve[v as usize][..] else { return false }; let (a, b) = (self.other(e, v), self.other(g, v)); if a == b || self.find(a, b).is_some() || self.ef[e as usize].iter().any(|&f| self.faces[f as usize].len() < 4) { return false; }
        for f in self.ef[e as usize].clone() { if let Some(i) = self.at(f, v) { let r = &mut self.faces[f as usize]; let l = r.len(); let p = (i + l - 1) % l; r[p].e = e; r.remove(i); } }
        self.ends[e as usize] = if self.ends[e as usize][0] == v { [b, a] } else { [a, b] }; self.ve[b as usize].retain(|x| *x != g); self.ve[b as usize].push(e); self.e_on[g as usize] = false; self.ef[g as usize].clear(); self.ve[v as usize].clear(); self.v_on[v as usize] = false; true
    }
    /// Gives a face another boundary.
    pub fn reface(&mut self, f: u32, corners: &[(u32, u32)]) { for c in std::mem::take(&mut self.faces[f as usize]) { self.ef[c.e as usize].retain(|x| *x != f); } let n = corners.len(); let row = (0..n).map(|k| { let e = self.edge(corners[k].0, corners[(k + 1) % n].0, NONE); self.ef[e as usize].push(f); Cor { v: corners[k].0, e, from: corners[k].1 } }).collect(); self.faces[f as usize] = row; }
    pub fn flip(&mut self, f: u32) { let r = &mut self.faces[f as usize]; let old = r.clone(); let n = old.len(); for k in 0..n { let s = (n - k) % n; r[k] = Cor { e: old[(n - k - 1) % n].e, ..old[s] }; } }
    /// The mesh without the gaps, and where each slot went.
    pub fn finish(self) -> (Mesh, Moved) {
        let count = |on: &[bool]| { let mut n = 0; on.iter().map(|x| if *x { n += 1; n - 1 } else { NONE }).collect::<Vec<u32>>() }; let t = Moved { v: count(&self.v_on), e: count(&self.e_on), f: count(&self.f_on) };
        let mut b = Builder::new(self.src); for i in 0..self.co.len() { if self.v_on[i] { b.vert(self.co[i], self.v_from[i]); } } for i in 0..self.ends.len() { if self.e_on[i] { let [x, y] = self.ends[i]; b.edge(t.v[x as usize], t.v[y as usize], self.e_from[i]); } }
        for i in 0..self.faces.len() { if self.f_on[i] { b.face(self.f_from[i], self.faces[i].iter().map(|c| (t.v[c.v as usize], c.from))); } } b.mixes(self.vmix, self.cmix, self.emix); (b.finish(), t)
    }
}
