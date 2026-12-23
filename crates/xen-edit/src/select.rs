//! Selections: which vertices, edges and faces are chosen, and the ways to grow, shrink and find them that the `mesh.select_*` operators offer.
//! Every function takes what is hidden into account and leaves the three lists agreeing with each other as the selection mode asks.
use xen_mesh::edit::*;
use std::{cmp::Ordering, collections::BinaryHeap};
use xen_core::*;

/// Which elements are chosen or hidden.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags { pub v: Vec<bool>, pub e: Vec<bool>, pub f: Vec<bool> }
/// What is chosen by hand: vertices, edges, faces; several can be on at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode { pub vert: bool, pub edge: bool, pub face: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Vert, Edge, Face }
impl Mode {
    pub fn of(vert: bool, edge: bool, face: bool) -> Self { Self { vert, edge, face } }
    pub fn lowest(self) -> Kind { if self.vert { Kind::Vert } else if self.edge { Kind::Edge } else { Kind::Face } }
}
pub const SEL: [&str; 3] = [".select_vert", ".select_edge", ".select_poly"];
pub const HIDE: [&str; 3] = [".hide_vert", ".hide_edge", ".hide_poly"];
const DOM: [Domain; 3] = [Domain::Point, Domain::Edge, Domain::Face];
impl Flags {
    pub fn none(m: &Mesh) -> Self { Self { v: vec![false; m.verts_len()], e: vec![false; m.edges_len()], f: vec![false; m.faces_len()] } }
    pub fn read(m: &Mesh, names: [&str; 3]) -> Self { let g = |i: usize| m.bools(names[i], DOM[i]).map(|x| x.to_vec()).unwrap_or_else(|| vec![false; m.domain_len(DOM[i])]); Self { v: g(0), e: g(1), f: g(2) } }
    pub fn write(self, m: &mut Mesh, names: [&str; 3]) -> Result<()> { for (i, x) in [self.v, self.e, self.f].into_iter().enumerate() { if x.iter().any(|x| *x) { m.set_attr(names[i], DOM[i], AttrData::Bool(x))?; } else { m.attributes.shift_remove(names[i]); } } Ok(()) }
    pub fn any(&self) -> bool { self.v.iter().chain(&self.e).chain(&self.f).any(|x| *x) }
    /// Edges and faces whose vertices are all chosen.
    pub fn from_verts(m: &Mesh, v: Vec<bool>) -> Self { let e = m.edges.iter().map(|e| v[e[0] as usize] && v[e[1] as usize]).collect(); let f = (0..m.faces_len()).map(|f| m.face_verts(f).iter().all(|&i| v[i as usize])).collect(); Self { v, e, f } }
    /// The ends of the edges, and faces whose edges are all chosen.
    pub fn from_edges(m: &Mesh, e: Vec<bool>) -> Self { let mut v = vec![false; m.verts_len()]; for (x, on) in m.edges.iter().zip(&e) { if *on { for i in x { v[*i as usize] = true; } } } let f = (0..m.faces_len()).map(|f| m.face(f).all(|c| e[m.corner_edge[c] as usize])).collect(); Self { v, e, f } }
    pub fn from_faces(m: &Mesh, f: Vec<bool>) -> Self { let mut s = Self::none(m); for (i, on) in f.iter().enumerate() { if *on { for c in m.face(i) { s.v[m.corner_vert[c] as usize] = true; s.e[m.corner_edge[c] as usize] = true; } } } s.f = f; s }
    /// The other two lists follow from the one the mode chooses by.
    pub fn flush(self, m: &Mesh, mode: Mode, hide: &Flags) -> Self {
        let mut s = match mode.lowest() { Kind::Vert => Self::from_verts(m, self.v), Kind::Edge => Self::from_edges(m, self.e), Kind::Face => Self::from_faces(m, self.f) };
        for (a, h) in [(&mut s.v, &hide.v), (&mut s.e, &hide.e), (&mut s.f, &hide.f)] { for (x, h) in a.iter_mut().zip(h) { *x &= !h; } } s
    }
}

/// Where loops and rings end: at marked edges beside them, where faces of more than four sides begin, at corners of the open border that turn
/// inward (more than two faces) or outward (one).
#[derive(Clone, Debug, Default)]
pub struct Stop { pub seam: Option<Vec<bool>>, pub sharp: Option<Vec<bool>>, pub ngons: bool, pub inner: bool, pub outer: bool }
impl Stop {
    pub fn of(m: &Mesh, names: &[String]) -> Result<Self> { let mut o = Self::default(); for n in names { match n.as_str() { "SEAM" => o.seam = m.bools("uv_seam", Domain::Edge).map(|v| v.to_vec()), "SHARP" => o.sharp = m.bools("sharp_edge", Domain::Edge).map(|v| v.to_vec()), "NGONS" => o.ngons = true, "INNER_CORNERS" => o.inner = true, "OUTER_CORNERS" => o.outer = true, _ => return Err(XenError::unsupported(format!("loops delimited by {n}"))) } } Ok(o) }
}
/// The mesh with its neighbourhoods.
pub struct Topo<'a> { pub m: &'a Mesh, pub ve: Csr, pub ec: Csr, pub cf: Vec<u32>, pub hide: Flags, pub mode: Mode }
impl<'a> Topo<'a> {
    pub fn new(m: &'a Mesh, mode: Mode) -> Self { Self { m, ve: vert_edges(m), ec: edge_corners(m), cf: m.corner_faces(), hide: Flags::read(m, HIDE), mode } }
    /// Visible faces on an edge.
    pub fn ef(&self, e: u32) -> SmallVec<[u32; 2]> { self.ec.row(e).iter().map(|&c| self.cf[c as usize]).filter(|&f| !self.hide.f[f as usize]).collect() }
    pub fn vf(&self, v: u32) -> SmallVec<[u32; 8]> { let mut o: SmallVec<[u32; 8]> = SmallVec::new(); for &e in self.ve.row(v) { for f in self.ef(e) { if !o.contains(&f) { o.push(f); } } } o }
    fn other(&self, e: u32, v: u32) -> u32 { let [a, b] = self.m.edges[e as usize]; if a == v { b } else { a } }
    fn shared(&self, a: u32, b: u32) -> bool { let f = self.ef(a); self.ef(b).iter().any(|x| f.contains(x)) }
    fn len(&self, e: u32) -> f32 { let [a, b] = self.m.edges[e as usize]; self.m.positions[a as usize].distance(self.m.positions[b as usize]) }

    /// One step outward, or inward with `less`. `face_step` also steps over face corners.
    pub fn grow(&self, s: &Flags, less: bool, face_step: bool) -> Flags {
        let m = self.m; let mut n = s.clone();
        match self.mode.lowest() {
            Kind::Vert => {  // a vertex changes sides when a neighbour is on the other one
                let from = |v: usize| s.v[v] != less;
                for (i, e) in m.edges.iter().enumerate() { if self.hide.e[i] { continue; } let (a, b) = (e[0] as usize, e[1] as usize); if from(a) != from(b) { n.v[a] = !less; n.v[b] = !less; } }
                if face_step { for f in 0..m.faces_len() { let v = m.face_verts(f); if !self.hide.f[f] && v.iter().any(|&v| from(v as usize)) { for &v in v { n.v[v as usize] = !less; } } } }
            }
            Kind::Edge => {
                if less { let mut lose = vec![false; m.verts_len()]; for (i, e) in m.edges.iter().enumerate() { if !s.e[i] && !self.hide.e[i] { for v in e { lose[*v as usize] = true; } } }
                    if face_step { let l = lose.clone(); for f in 0..m.faces_len() { let v = m.face_verts(f); if !self.hide.f[f] && !s.f[f] && v.iter().any(|&v| l[v as usize]) { for &v in v { lose[v as usize] = true; } } } }
                    for (i, e) in m.edges.iter().enumerate() { if lose[e[0] as usize] || lose[e[1] as usize] { n.e[i] = false; } } }
                else { let mut gain = s.v.clone(); if face_step { for f in 0..m.faces_len() { let v = m.face_verts(f); if !self.hide.f[f] && v.iter().any(|&v| s.v[v as usize]) { for &v in v { gain[v as usize] = true; } } } }
                    for (i, e) in m.edges.iter().enumerate() { if if face_step { gain[e[0] as usize] && gain[e[1] as usize] && (s.v[e[0] as usize] || s.v[e[1] as usize] || self.ef(i as u32).iter().any(|&f| m.face_verts(f as usize).iter().any(|&v| s.v[v as usize]))) } else { s.v[e[0] as usize] || s.v[e[1] as usize] } { n.e[i] = true; } } }
            }
            Kind::Face => {
                let mut v = vec![false; m.verts_len()]; let mut e = vec![false; m.edges_len()]; for f in 0..m.faces_len() { if s.f[f] != less && !self.hide.f[f] { for c in m.face(f) { v[m.corner_vert[c] as usize] = true; e[m.corner_edge[c] as usize] = true; } } }
                for f in 0..m.faces_len() { if m.face(f).any(|c| if face_step { v[m.corner_vert[c] as usize] } else { e[m.corner_edge[c] as usize] }) { n.f[f] = !less; } }
            }
        }
        n.flush(m, self.mode, &self.hide)
    }
    /// Everything reachable from what is chosen without stepping over an edge that `stop` names.
    pub fn linked(&self, s: &Flags, stop: Option<&[bool]>) -> Flags {
        let m = self.m; let mut stack: Vec<u32> = vec![];
        if let Some(stop) = stop {  // face by face
            let mut f = s.f.clone(); if self.mode.lowest() != Kind::Face { for x in 0..m.faces_len() { f[x] = !self.hide.f[x] && m.face(x).any(|c| { let e = m.corner_edge[c] as usize; s.e[e] && !stop[e] }) || s.f[x]; } if self.mode.vert { for x in 0..m.faces_len() { f[x] |= !self.hide.f[x] && m.face(x).any(|c| { let v = m.corner_vert[c]; s.v[v as usize] && !self.ve.row(v).iter().any(|&e| stop[e as usize]) }); } } }
            stack.extend((0..f.len() as u32).filter(|&i| f[i as usize])); while let Some(x) = stack.pop() { for c in m.face(x as usize) { let e = m.corner_edge[c]; if stop[e as usize] { continue; } for g in self.ef(e) { if !f[g as usize] { f[g as usize] = true; stack.push(g); } } } }
            let mut o = Flags::from_faces(m, f); for i in 0..o.v.len() { o.v[i] |= s.v[i]; } for i in 0..o.e.len() { o.e[i] |= s.e[i]; } return o.flush(m, self.mode, &self.hide);
        }
        if self.mode.lowest() == Kind::Face { let mut f = s.f.clone(); stack.extend((0..f.len() as u32).filter(|&i| f[i as usize])); while let Some(x) = stack.pop() { for c in m.face(x as usize) { for g in self.ef(m.corner_edge[c]) { if !f[g as usize] { f[g as usize] = true; stack.push(g); } } } } return Flags { f, ..s.clone() }.flush(m, self.mode, &self.hide); }
        let mut v = s.v.clone(); stack.extend((0..v.len() as u32).filter(|&i| v[i as usize])); while let Some(x) = stack.pop() { for &e in self.ve.row(x) { if self.hide.e[e as usize] { continue; } let y = self.other(e, x); if !v[y as usize] { v[y as usize] = true; stack.push(y); } } }
        let e = m.edges.iter().map(|x| v[x[0] as usize]).collect(); Flags { v, e, f: vec![false; m.faces_len()] }.flush(m, self.mode, &self.hide)
    }
    /// Which edges bound a face for the given delimiters.
    pub fn delimiters(&self, d: &xen_mesh::ops::Delimit) -> Vec<bool> {
        let m = self.m; let mut o = vec![false; m.edges_len()]; if d.seam && let Some(a) = m.bools("uv_seam", Domain::Edge) { for (o, x) in o.iter_mut().zip(a) { *o |= x; } } if d.sharp && let Some(a) = m.bools("sharp_edge", Domain::Edge) { for (o, x) in o.iter_mut().zip(a) { *o |= x; } }
        let uv = if d.uv { m.active_uv_map() } else { None };
        for (e, o) in o.iter_mut().enumerate() { let l = self.ec.row(e as u32); if l.len() != 2 { continue; } let (a, b) = (l[0], l[1]); let (f, g) = (self.cf[a as usize], self.cf[b as usize]);
            if d.material && m.material_index(f as usize) != m.material_index(g as usize) { *o = true; } if d.normal && m.corner_vert[a as usize] == m.corner_vert[b as usize] { *o = true; }
            if let Some(uv) = uv { let (n, k) = (next_corner(m, f, a), next_corner(m, g, b)); let (p, q) = if m.corner_vert[a as usize] == m.corner_vert[b as usize] { (b, k) } else { (k, b) }; let far = |x: u32, y: u32| (uv[x as usize] - uv[y as usize]).abs().max_element() > 2e-5; if far(a, p) || far(n, q) { *o = true; } } }
        o
    }

    /// Where an edge loop goes on past `v`; None at its end.
    fn loop_next(&self, e: u32, v: u32, stop: &Stop) -> Option<u32> {
        let n = self.loop_step(e, v)?; if stop.seam.is_none() && stop.sharp.is_none() && !stop.ngons && !stop.inner && !stop.outer { return Some(n); }
        for f in [&stop.seam, &stop.sharp].into_iter().flatten() { if self.ve.row(v).iter().any(|&x| x != e && x != n && f[x as usize]) { return None; } }
        let (a, b) = (self.ef(e), self.ef(n)); if a.len() == 1 { let around = self.vf(v).len(); let big = |f: &[u32]| f.first().is_some_and(|&f| self.m.face(f as usize).len() > 4); if stop.ngons && big(&a) != big(&b) || stop.inner && around > 2 || stop.outer && around == 1 && !big(&a) { return None; } }
        Some(n)
    }
    fn loop_step(&self, e: u32, v: u32) -> Option<u32> {
        let row = self.ve.row(v); let faces = self.ef(e).len();
        let l: SmallVec<[u32; 8]> = row.iter().copied().filter(|&x| x != e && !self.hide.e[x as usize]).collect();
        match faces { 0 => { let w: SmallVec<[u32; 4]> = l.iter().copied().filter(|&x| self.ec.row(x).is_empty()).collect(); (w.len() == 1 && l.len() == 1).then(|| w[0]) }
            1 => { let w: SmallVec<[u32; 4]> = l.iter().copied().filter(|&x| self.ef(x).len() == 1).collect(); (w.len() == 1).then(|| w[0]) }
            2 => { if l.len() != 3 || l.iter().any(|&x| self.ef(x).len() != 2) { return None; } let w: SmallVec<[u32; 4]> = l.iter().copied().filter(|&x| !self.shared(e, x)).collect(); (w.len() == 1).then(|| w[0]) } _ => None }
    }
    /// The edges of the loop through `e`, in order; whether it closes.
    pub fn edge_loop(&self, e: u32, stop: &Stop) -> (Vec<u32>, bool) {
        let [a, b] = self.m.edges[e as usize]; let mut out = std::collections::VecDeque::from([e]); let mut seen: std::collections::HashSet<u32> = [e].into();
        for (start, back) in [(b, false), (a, true)] { let (mut e, mut v) = (e, start); while let Some(n) = self.loop_next(e, v, stop) { if !seen.insert(n) { if n == out[0] || n == out[out.len() - 1] { return (out.into(), true); } break; } if back { out.push_front(n); } else { out.push_back(n); } v = self.other(n, v); e = n; } }
        (out.into(), false)
    }
    /// The edges of the ring through `e`: opposite sides of faces with an even number of them.
    pub fn edge_ring(&self, e: u32, stop: &Stop, seen: &mut [bool]) -> Vec<u32> {
        let mut out = std::collections::VecDeque::from([e]); seen[e as usize] = true;
        for (i, &c) in self.ec.row(e).iter().take(2).enumerate() { let mut c = c; loop { let f = self.cf[c as usize]; if self.hide.f[f as usize] { break; } let r = self.m.face(f as usize); let n = r.len(); if !n.is_multiple_of(2) || stop.ngons && n > 4 { break; } let o = r.start + (c as usize - r.start + n / 2) % n; let x = self.m.corner_edge[o]; if seen[x as usize] || stop.seam.as_ref().is_some_and(|s| s[x as usize]) || stop.sharp.as_ref().is_some_and(|s| s[x as usize]) { break; } seen[x as usize] = true; if i == 0 { out.push_back(x); } else { out.push_front(x); }
            let l = self.ec.row(x); if l.len() != 2 { break; } c = if l[0] as usize == o { l[1] } else { l[0] }; } }
        out.into()
    }
    pub fn loops(&self, s: &Flags, stop: &Stop) -> Flags { let mut e = s.e.clone(); let mut done = vec![false; e.len()]; for i in 0..e.len() { if s.e[i] && !done[i] { for x in self.edge_loop(i as u32, stop).0 { e[x as usize] = true; done[x as usize] = true; } } } self.with_edges(e) }
    pub fn rings(&self, s: &Flags, stop: &Stop) -> Flags { let mut done = vec![false; s.e.len()]; let mut e = s.e.clone(); for i in 0..s.e.len() { if s.e[i] && !done[i] { for x in self.edge_ring(i as u32, stop, &mut done) { e[x as usize] = true; } } } self.with_edges(e) }
    fn with_edges(&self, e: Vec<bool>) -> Flags { let f = Flags::from_edges(self.m, e); f.flush(self.m, Mode { vert: false, edge: true, face: false }, &self.hide) }

    /// Edges between a chosen and an unchosen face (or the open border); None when no face is chosen.
    pub fn region_border(&self, s: &Flags) -> Option<Flags> {
        if !s.f.iter().any(|x| *x) { return None; } let e = (0..s.e.len()).map(|i| { let f = self.ef(i as u32); let n = f.iter().filter(|&&f| s.f[f as usize]).count(); n > 0 && (n < f.len() || f.len() == 1) }).collect(); Some(self.with_edges(e))
    }
    /// The faces that the chosen edges cut off from the rest: of every connected piece the smallest region (or the biggest).
    pub fn inside_loops(&self, s: &Flags, bigger: bool) -> Flags {
        let m = self.m; let mut part = vec![NONE; m.faces_len()]; let mut size: Vec<usize> = vec![]; let mut whole: Vec<u32> = vec![];
        for start in 0..m.faces_len() { if part[start] != NONE || self.hide.f[start] { continue; } let p = size.len() as u32; let mut st = vec![start as u32]; part[start] = p; let mut n = 0; while let Some(f) = st.pop() { n += 1; for c in m.face(f as usize) { let e = m.corner_edge[c]; if s.e[e as usize] { continue; } for g in self.ef(e) { if part[g as usize] == NONE { part[g as usize] = p; st.push(g); } } } } size.push(n); whole.push(p); }
        for (e, on) in s.e.iter().enumerate() { if *on { let f = self.ef(e as u32); for g in f.iter().skip(1) { xen_mesh::ops::union(&mut whole, part[f[0] as usize], part[*g as usize]); } } }
        // Of each connected piece all regions but the biggest (or the smallest) are inside.
        let mut touched = vec![false; size.len()]; for (e, on) in s.e.iter().enumerate() { if *on { for g in self.ef(e as u32) { touched[part[g as usize] as usize] = true; } } }
        let mut out = vec![NONE; size.len()]; for p in 0..size.len() { if touched[p] { let r = xen_mesh::ops::root(&mut whole, p as u32) as usize; let b = out[r]; if b == NONE || if bigger { size[p] < size[b as usize] } else { size[p] > size[b as usize] } { out[r] = p as u32; } } }
        let keep: Vec<bool> = (0..size.len()).map(|p| touched[p] && out[xen_mesh::ops::root(&mut whole, p as u32) as usize] != p as u32).collect();
        Flags::from_faces(m, part.iter().map(|&p| p != NONE && keep[p as usize]).collect())
    }
    /// Along chosen edges of the open border, the whole border.
    pub fn border_loops(&self, s: &Flags) -> Flags {
        let on = |e: u32| self.ec.row(e).len() == 1; let mut e = s.e.clone(); let mut st: Vec<u32> = (0..e.len() as u32).filter(|&i| s.e[i as usize] && on(i)).collect();
        while let Some(x) = st.pop() { for v in self.m.edges[x as usize] { for &y in self.ve.row(v) { if on(y) && !e[y as usize] && !self.hide.e[y as usize] { e[y as usize] = true; st.push(y); } } } } self.with_edges(e)
    }

    /// Takes elements away from a full selection by their distance in steps from `from`: `nth` of every `skip + nth` rings go.
    pub fn nth(&self, s: &Flags, kind: Kind, from: u32, skip: u32, nth: u32, offset: i32) -> Flags {
        let m = self.m; let on = match kind { Kind::Vert => &s.v, Kind::Edge => &s.e, Kind::Face => &s.f }; let mut keep = on.clone(); let mut depth = vec![-1i64; on.len()]; let mut q = std::collections::VecDeque::from([from]); depth[from as usize] = 0; let n = (skip + nth).max(1) as i64;
        while let Some(x) = q.pop_front() { let d = depth[x as usize]; let mut go = |y: u32| { if on[y as usize] && depth[y as usize] < 0 { depth[y as usize] = d + 1; q.push_back(y); } };
            match kind { Kind::Vert => for &e in self.ve.row(x) { if !self.hide.e[e as usize] { go(self.other(e, x)); } }, Kind::Edge => for v in m.edges[x as usize] { for &e in self.ve.row(v) { go(e); } }, Kind::Face => for c in m.face(x as usize) { for f in self.ef(m.corner_edge[c]) { go(f); } } } }
        for (k, d) in keep.iter_mut().zip(&depth) { if *d >= 0 && (d + offset as i64).rem_euclid(n) >= skip as i64 { *k = false; } }
        let mode = Mode::of(kind == Kind::Vert, kind == Kind::Edge, kind == Kind::Face); let mut f = s.clone(); match kind { Kind::Vert => f.v = keep, Kind::Edge => f.e = keep, Kind::Face => f.f = keep } f.flush(m, mode, &self.hide)
    }
    /// Faces reachable over edges where the surface turns by less than the angle.
    pub fn linked_flat(&self, s: &Flags, angle: f32) -> Flags {
        let m = self.m; let n = m.face_normals(); let c = angle.cos(); let mut f = s.f.clone(); let mut st: Vec<u32> = (0..f.len() as u32).filter(|&i| f[i as usize]).collect();
        while let Some(x) = st.pop() { for k in m.face(x as usize) { for g in self.ef(m.corner_edge[k]) { if !f[g as usize] && n[x as usize].dot(n[g as usize]) > c { f[g as usize] = true; st.push(g); } } } } Flags::from_faces(m, f)
    }
    /// All elements that lie on some shortest way (in steps) between two.
    pub fn path_region(&self, kind: Kind, from: u32, to: u32, face_step: bool) -> Vec<u32> {
        let m = self.m; let n = match kind { Kind::Vert => m.verts_len(), Kind::Edge => m.edges_len(), Kind::Face => m.faces_len() };
        let depth = |start: u32| { let mut d = vec![u32::MAX; n]; let mut q = std::collections::VecDeque::from([start]); d[start as usize] = 0; while let Some(x) = q.pop_front() { let k = d[x as usize] + 1; let mut go = |y: u32| { if d[y as usize] == u32::MAX { d[y as usize] = k; q.push_back(y); } };
            match kind { Kind::Vert => { for &e in self.ve.row(x) { if !self.hide.e[e as usize] { go(self.other(e, x)); } } if face_step { for f in self.vf(x) { for &y in m.face_verts(f as usize) { go(y); } } } } Kind::Edge => for v in m.edges[x as usize] { for &e in self.ve.row(v) { go(e); } }, Kind::Face => for c in m.face(x as usize) { if face_step { for f in self.vf(m.corner_vert[c]) { go(f); } } else { for f in self.ef(m.corner_edge[c]) { go(f); } } } } } d };
        let (a, b) = (depth(from), depth(to)); let l = a[to as usize]; if l == u32::MAX { return vec![]; } (0..n as u32).filter(|&i| a[i as usize].saturating_add(b[i as usize]) == l).collect()
    }

    pub fn non_manifold(&self, s: &Flags, wire: bool, boundary: bool, multi: bool, contiguous: bool, verts: bool) -> Flags {
        let m = self.m; let mut o = s.clone();
        for e in 0..o.e.len() { if self.hide.e[e] { continue; } let l = self.ec.row(e as u32); if match l.len() { 0 => wire, 1 => boundary, 2 => contiguous && m.corner_vert[l[0] as usize] == m.corner_vert[l[1] as usize], _ => multi } { o.e[e] = true; for v in m.edges[e] { o.v[v as usize] = true; } } }
        if verts && !self.mode.face { for v in 0..o.v.len() as u32 { if !self.hide.v[v as usize] && !self.manifold_vert(v) { o.v[v as usize] = true; } } }
        if self.mode.vert { o.flush(m, self.mode, &self.hide) } else { let mut n = self.with_edges(o.e); for (a, b) in n.v.iter_mut().zip(&o.v) { *a |= b; } n }
    }
    /// All faces round the vertex form one fan (closed or open) and no edge is loose. An open fan is not counted as a fault: its edges are.
    fn manifold_vert(&self, v: u32) -> bool {
        let row = self.ve.row(v); if row.is_empty() || row.iter().any(|&e| { let n = self.ec.row(e).len(); n == 0 || n > 2 }) { return false; }
        let all = self.vf(v); let mut seen: SmallVec<[u32; 8]> = SmallVec::from_slice(&all[..1]); let mut i = 0; while i < seen.len() { for &e in row { let f = self.ef(e); if f.contains(&seen[i]) { for g in f { if !seen.contains(&g) { seen.push(g); } } } } i += 1; } seen.len() == all.len()
    }

    /// The cheapest way from one element to another, both ends included. Costs are lengths, or steps with `topo`.
    pub fn path(&self, kind: Kind, from: u32, to: u32, face_step: bool, topo: bool) -> Vec<u32> {
        let m = self.m; let n = match kind { Kind::Vert => m.verts_len(), Kind::Edge => m.edges_len(), Kind::Face => m.faces_len() }; let mut cost = vec![f32::INFINITY; n]; let mut prev = vec![NONE; n]; let mut done = vec![false; n]; let mut heap = BinaryHeap::new(); cost[from as usize] = 0.0; heap.push(Step(0.0, from));
        let mid = |e: u32| { let [a, b] = m.edges[e as usize]; (m.positions[a as usize] + m.positions[b as usize]) * 0.5 };
        while let Some(Step(c, x)) = heap.pop() {
            if done[x as usize] { continue; } done[x as usize] = true; if x == to { break; }
            let mut step = |y: u32, d: f32| { let d = c + if topo { 1.0 } else { d }; if !done[y as usize] && d < cost[y as usize] { cost[y as usize] = d; prev[y as usize] = x; heap.push(Step(d, y)); } };
            match kind {
                Kind::Vert => { let p = m.positions[x as usize]; for &e in self.ve.row(x) { if !self.hide.e[e as usize] { let y = self.other(e, x); step(y, self.len(e)); } } if face_step { for f in self.vf(x) { for &y in m.face_verts(f as usize) { if y != x { step(y, p.distance(m.positions[y as usize])); } } } } }
                Kind::Edge => { if face_step { for f in self.ef(x) { for c in m.face(f as usize) { let y = m.corner_edge[c]; if y != x { step(y, mid(x).distance(mid(y))); } } } } for v in m.edges[x as usize] { for &y in self.ve.row(v) { if y != x && !self.hide.e[y as usize] { step(y, cut_cost(m, v, self.other(x, v), self.other(y, v))); } } } }
                Kind::Face => { let cx = m.face_center(x as usize); if face_step { for c in m.face(x as usize) { let v = m.corner_vert[c]; for f in self.vf(v) { if f != x { let p = m.positions[v as usize]; step(f, cx.distance(p) + p.distance(m.face_center(f as usize))); } } } } for c in m.face(x as usize) { let e = m.corner_edge[c]; for f in self.ef(e) { if f != x { let p = mid(e); step(f, cx.distance(p) + p.distance(m.face_center(f as usize))); } } } }
            }
        }
        if prev[to as usize] == NONE && from != to { return vec![]; } let mut o = vec![to]; let mut x = to; while x != from { x = prev[x as usize]; o.push(x); } o.reverse(); o
    }
}
/// From the middle of one edge to the middle of the next round their shared vertex.
fn cut_cost(m: &Mesh, v: u32, a: u32, b: u32) -> f32 { let [v, a, b] = [v, a, b].map(|i| m.positions[i as usize]); (a.distance(v) + v.distance(b)) * 0.5 }
#[derive(PartialEq)] struct Step(f32, u32);
impl Eq for Step {}
impl Ord for Step { fn cmp(&self, o: &Self) -> Ordering { o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)) } }
impl PartialOrd for Step { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }

/// The 48-bit linear congruential generator of POSIX `drand48`, seeded as `srand48` does; Blender's seeded choices follow it.
pub struct Rand48(u64);
impl Rand48 {
    pub fn new(seed: u32) -> Self { Self(((seed as u64) << 16) | 0x330E) }
    pub fn bits(&mut self) -> u32 { self.0 = (self.0.wrapping_mul(0x5_DEEC_E66D) + 0xB) & ((1 << 48) - 1); (self.0 >> 17) as u32 }
    /// 0 up to 1.
    pub fn unit(&mut self) -> f32 { self.bits() as f32 / 0x8000_0000u32 as f32 }
    pub fn shuffle<T>(&mut self, a: &mut [T]) { let n = a.len(); for i in (0..n).rev() { let j = self.bits() as usize % n; a.swap(i, j); } }
}
/// For every query the nearest point within `dist`, or [`NONE`].
pub fn nearest(points: &[Vec3], queries: &[Vec3], dist: f32) -> Vec<u32> {
    use rayon::prelude::*; let k = 1.0 / (dist.max(1e-30) as f64); let cell = |p: Vec3| (p.as_dvec3() * k).floor().as_i64vec3().to_array(); let mut at: std::collections::HashMap<[i64; 3], SmallVec<[u32; 2]>> = std::collections::HashMap::with_capacity(points.len()); for (i, p) in points.iter().enumerate() { at.entry(cell(*p)).or_default().push(i as u32); }
    queries.par_iter().with_min_len(1024).map(|q| { let c = cell(*q); let mut best = (dist, NONE); for x in -1..=1 { for y in -1..=1 { for z in -1..=1 { if let Some(l) = at.get(&[c[0] + x, c[1] + y, c[2] + z]) { for &i in l { let d = points[i as usize].distance(*q); if d < best.0 || (d == best.0 && i < best.1) { best = (d, i); } } } } } } best.1 }).collect()
}
