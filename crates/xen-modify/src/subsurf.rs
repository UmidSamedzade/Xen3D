//! Catmull-Clark and simple subdivision with creases and the limit surface, after Catmull & Clark 1978, DeRose et al. 1998 (semi-sharp
//! creases) and Halstead et al. 1993 (limit positions). Vertex, edge and face order match Blender's.
use crate::util::*;
use rayon::prelude::*;
use std::ops::{Add, Mul};
use xen_core::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UvSmooth { None, PreserveCorners, PreserveCornersJunctions, PreserveCornersJunctionsConcave, PreserveBoundaries, All }
#[derive(Clone, Debug, PartialEq)]
pub struct SubsurfParams { pub levels: u32, pub simple: bool, pub limit: bool, pub quality: u32, pub creases: bool, pub keep_corners: bool, pub uv: UvSmooth, pub custom_normals: bool }
impl Default for SubsurfParams { fn default() -> Self { Self { levels: 1, simple: false, limit: true, quality: 3, creases: true, keep_corners: false, uv: UvSmooth::PreserveBoundaries, custom_normals: false } } }
impl SubsurfParams {
    pub fn from_props(p: &PropBag, render: bool) -> Self {
        Self {
            levels: p.i32(if render { "render_levels" } else { "levels" }).max(0) as u32, simple: p.str("subdivision_type") == "SIMPLE", limit: p.bool("use_limit_surface"), quality: p.i32("quality").max(1) as u32,
            creases: p.bool("use_creases"), keep_corners: p.str("boundary_smooth") == "PRESERVE_CORNERS", custom_normals: p.bool("use_custom_normals"),
            uv: match p.str("uv_smooth") { "NONE" => UvSmooth::None, "PRESERVE_CORNERS" => UvSmooth::PreserveCorners, "PRESERVE_CORNERS_AND_JUNCTIONS" => UvSmooth::PreserveCornersJunctions, "PRESERVE_CORNERS_JUNCTIONS_AND_CONCAVE" => UvSmooth::PreserveCornersJunctionsConcave, "SMOOTH_ALL" => UvSmooth::All, _ => UvSmooth::PreserveBoundaries },
        }
    }
}

const SHARP: f32 = 1e9;
trait Val: Copy + Default + Add<Output = Self> + Mul<f32, Output = Self> + Send + Sync {}
impl<T: Copy + Default + Add<Output = T> + Mul<f32, Output = T> + Send + Sync> Val for T {}

/// One level of the hierarchy. Level 0 has polygons (`off`), the rest quads. `es`/`vs`: sharpness of edges and vertices.
#[derive(Clone)]
struct Topo { nv: usize, edges: Vec<[u32; 2]>, off: Option<Vec<u32>>, fv: Vec<u32>, fe: Vec<u32>, ef: Vec<([u32; 2], u32)>, es: Vec<f32>, vs: Vec<f32>, any_sharp: bool }
impl Topo {
    fn faces(&self) -> usize { self.off.as_ref().map_or(self.fv.len() / 4, |o| o.len() - 1) }
    fn face(&self, f: usize) -> std::ops::Range<usize> { match &self.off { Some(o) => o[f] as usize..o[f + 1] as usize, None => f * 4..f * 4 + 4 } }
    fn finish(mut self) -> Self {
        self.ef = vec![([NONE; 2], 0); self.edges.len()];
        for f in 0..self.faces() { for c in self.face(f) { let x = &mut self.ef[self.fe[c] as usize]; if x.1 < 2 { x.0[x.1 as usize] = f as u32; } x.1 += 1; } }
        for (s, x) in self.es.iter_mut().zip(&self.ef) { if x.1 != 2 { *s = SHARP; } }
        self.any_sharp = self.es.iter().chain(&self.vs).any(|&s| s > 0.0);
        self
    }
    /// Children in a fixed order: vertices V, E, F; edge e gives 2e (at its first vertex) and 2e + 1, then one a face corner from the edge's middle to the face's.
    fn refine(&self) -> Topo {
        let (nv, ne) = (self.nv as u32, self.edges.len() as u32); let nf = self.faces();
        let half = |e: u32, v: u32| 2 * e + (self.edges[e as usize][0] != v) as u32;
        let mut edges = Vec::with_capacity(2 * ne as usize + self.fv.len());
        for (i, e) in self.edges.iter().enumerate() { edges.push([e[0], nv + i as u32]); edges.push([nv + i as u32, e[1]]); }
        for f in 0..nf { for c in self.face(f) { edges.push([nv + self.fe[c], nv + ne + f as u32]); } }
        let mut fv = vec![0u32; self.fv.len() * 4]; let mut fe = vec![0u32; self.fv.len() * 4];
        let quad = |f: usize, c: usize, fv: &mut [u32], fe: &mut [u32]| {
            let r = self.face(f); let k = c - r.start; let p = if k == 0 { r.end - 1 } else { c - 1 };
            let (v, e, d, mid) = (self.fv[c], self.fe[c], self.fe[p], nv + ne + f as u32); let int = |c: usize| 2 * ne + c as u32;
            // As seen from the corner: vertex, middle of the edge ahead, face, middle of the edge behind; turned so that quads keep the parent's axes.
            let (vs, es) = ([v, nv + e, mid, nv + d], [half(e, v), int(c), int(p), half(d, v)]);
            let t = if self.off.is_none() { k } else { 0 };
            for i in 0..4 { fv[(i + t) % 4] = vs[i]; fe[(i + t) % 4] = es[i]; }
        };
        if self.off.is_none() { fv.par_chunks_mut(16).zip(fe.par_chunks_mut(16)).enumerate().with_min_len(512).for_each(|(f, (a, b))| for k in 0..4 { quad(f, f * 4 + k, &mut a[k * 4..k * 4 + 4], &mut b[k * 4..k * 4 + 4]); }); }
        else { for f in 0..nf { for c in self.face(f) { quad(f, c, &mut fv[c * 4..c * 4 + 4], &mut fe[c * 4..c * 4 + 4]); } } }
        let decay = |s: f32| if s >= SHARP * 0.5 { SHARP } else { (s - 1.0).max(0.0) };
        let mut es: Vec<f32> = Vec::with_capacity(edges.len()); for &s in &self.es { es.push(decay(s)); es.push(decay(s)); } es.resize(edges.len(), 0.0);
        let mut vs: Vec<f32> = self.vs.iter().map(|&s| decay(s)).collect(); vs.resize(self.nv + ne as usize + nf, 0.0);
        Topo { nv: vs.len(), edges, off: None, fv, fe, ef: vec![], es, vs, any_sharp: false }.finish()
    }
    fn face_points<T: Val>(&self, p: &[T]) -> Vec<T> {
        (0..self.faces()).into_par_iter().with_min_len(1024).map(|f| { let r = self.face(f); let k = 1.0 / r.len() as f32; self.fv[r].iter().fold(T::default(), |a, &v| a + p[v as usize]) * k }).collect()
    }
    /// Each vertex's sharp edges: how many, and the neighbours along the first two.
    fn creases(&self, sharp: impl Fn(usize) -> bool) -> Vec<(u32, [u32; 2])> {
        let mut o = vec![(0, [NONE; 2]); self.nv];
        for (i, e) in self.edges.iter().enumerate() { if sharp(i) { for (a, b) in [(e[0], e[1]), (e[1], e[0])] { let x = &mut o[a as usize]; if x.0 < 2 { x.1[x.0 as usize] = b; } x.0 += 1; } } }
        o
    }
    fn refine_values<T: Val>(&self, p: &[T], smooth: bool) -> Vec<T> {
        let fp = self.face_points(p); let mid = |e: &[u32; 2]| (p[e[0] as usize] + p[e[1] as usize]) * 0.5;
        let ep: Vec<T> = self.edges.par_iter().enumerate().with_min_len(2048).map(|(i, e)| {
            let s = self.es[i]; if !smooth || s >= 1.0 { return mid(e); }
            let ([f, g], _) = self.ef[i]; let soft = (p[e[0] as usize] + p[e[1] as usize] + fp[f as usize] + fp[g as usize]) * 0.25;
            if s > 0.0 { soft * (1.0 - s) + mid(e) * s } else { soft }
        }).collect();
        let mut out = Vec::with_capacity(p.len() + ep.len() + fp.len());
        if !smooth { out.extend_from_slice(p); } else {
            let mut n = vec![0u32; self.nv]; let mut sum = vec![T::default(); self.nv];
            for e in &self.edges { for (a, b) in [(e[0], e[1]), (e[1], e[0])] { sum[a as usize] = sum[a as usize] + p[b as usize]; n[a as usize] += 1; } }
            for (f, q) in fp.iter().enumerate() { for &v in &self.fv[self.face(f)] { sum[v as usize] = sum[v as usize] + *q; } }
            let soft = |v: usize| { let k = n[v].max(1) as f32; p[v] * ((k - 2.0) / k) + sum[v] * (1.0 / (k * k)) };
            if !self.any_sharp { out.par_extend((0..self.nv).into_par_iter().with_min_len(2048).map(soft)); } else {
                let now = self.creases(|e| self.es[e] > 0.0); let then = self.creases(|e| self.es[e] > 1.0);
                // Creases that end within this level blend the rules before and after, by their mean remaining sharpness.
                let mut fade = vec![(0u32, 0.0f32); self.nv];
                for (i, e) in self.edges.iter().enumerate() { let s = self.es[i]; if s > 0.0 && s <= 1.0 { for &v in e { let x = &mut fade[v as usize]; x.0 += 1; x.1 += s; } } }
                out.par_extend((0..self.nv).into_par_iter().with_min_len(2048).map(|v| {
                    let rule = |c: &(u32, [u32; 2]), corner: bool| if corner || c.0 > 2 { p[v] } else if c.0 == 2 { p[v] * 0.75 + (p[c.1[0] as usize] + p[c.1[1] as usize]) * 0.125 } else if n[v] < 2 { p[v] } else { soft(v) };
                    let s = self.vs[v]; let (mut k, mut t) = fade[v]; if s > 0.0 && s <= 1.0 { k += 1; t += s; }
                    let a = rule(&now[v], s > 0.0); if k == 0 { return a; }
                    let w = (t / k as f32).min(1.0); a * w + rule(&then[v], s > 1.0) * (1.0 - w)
                }));
            }
        }
        out.extend(ep); out.extend(fp); out
    }
    /// Vertices where smooth borders turn a corner, sharpness is still fading, or a single sharp edge ends.
    fn unsettled(&self) -> Vec<bool> {
        let semi = |s: f32| s > 0.0 && s < SHARP * 0.5; let mut o: Vec<bool> = self.vs.iter().map(|&s| semi(s)).collect();
        let mut n = vec![(0u32, 0u32); self.nv]; for (e, s) in self.edges.iter().zip(&self.es) { for &v in e { n[v as usize].0 += 1; n[v as usize].1 += (*s > 0.0) as u32; o[v as usize] |= semi(*s); } }
        for (o, n) in o.iter_mut().zip(&n) { *o |= *n == (2, 2) || n.1 == 1; }
        o
    }
    /// What Blender's evaluator does at its deepest level: fading sharpness is dropped, corners of smooth borders stay where they are.
    fn settle(&mut self) {
        let mut n = vec![(0u32, 0u32); self.nv]; for (e, s) in self.edges.iter().zip(&self.es) { for &v in e { n[v as usize].0 += 1; n[v as usize].1 += (*s >= SHARP * 0.5) as u32; } }
        for s in self.es.iter_mut().chain(&mut self.vs) { if *s < SHARP * 0.5 { *s = 0.0; } }
        for (s, n) in self.vs.iter_mut().zip(&n) { if *n == (2, 2) { *s = SHARP; } }
        self.any_sharp = self.es.iter().chain(&self.vs).any(|&s| s > 0.0);
    }
    /// The quads that touch the marked vertices, with the vertices they came from.
    fn around(&self, on: &[bool]) -> (Topo, Vec<u32>) {
        let (mut vi, mut ei) = (vec![NONE; self.nv], vec![NONE; self.edges.len()]); let (mut ids, mut el, mut fv, mut fe) = (vec![], vec![], vec![], vec![]);
        for (v, e) in self.fv.chunks_exact(4).zip(self.fe.chunks_exact(4)) {
            if !v.iter().any(|&v| on[v as usize]) { continue; }
            for &x in v { let i = &mut vi[x as usize]; if *i == NONE { *i = ids.len() as u32; ids.push(x); } fv.push(*i); }
            for &x in e { let i = &mut ei[x as usize]; if *i == NONE { *i = el.len() as u32; el.push(x); } fe.push(*i); }
        }
        (Topo { nv: ids.len(), edges: el.iter().map(|&e| self.edges[e as usize].map(|v| vi[v as usize])).collect(), off: None, fv, fe, ef: vec![], es: el.iter().map(|&e| self.es[e as usize]).collect(), vs: ids.iter().map(|&v| self.vs[v as usize]).collect(), any_sharp: false }.finish(), ids)
    }
    /// Limit positions of a quad level. What sharpness is left counts as fully sharp.
    fn limit<T: Val>(&self, p: &[T]) -> Vec<T> {
        let mut n = vec![0u32; self.nv]; let mut sum = vec![T::default(); self.nv];
        for e in &self.edges { for (a, b) in [(e[0], e[1]), (e[1], e[0])] { sum[a as usize] = sum[a as usize] + p[b as usize] * 4.0; n[a as usize] += 1; } }
        for q in self.fv.chunks_exact(4) { for i in 0..4 { let v = q[i] as usize; sum[v] = sum[v] + p[q[(i + 2) % 4] as usize]; } }
        let c = if self.any_sharp { self.creases(|e| self.es[e] > 0.0) } else { vec![] };
        (0..self.nv).into_par_iter().with_min_len(2048).map(|v| {
            if self.any_sharp { let c = &c[v]; if self.vs[v] > 0.0 || c.0 > 2 { return p[v]; } if c.0 == 2 { return p[v] * (2.0 / 3.0) + (p[c.1[0] as usize] + p[c.1[1] as usize]) * (1.0 / 6.0); } }
            let k = n[v] as f32; if n[v] < 2 { return p[v]; } (p[v] * (k * k) + sum[v]) * (1.0 / (k * (k + 5.0)))
        }).collect()
    }
}

/// How a smooth border with k faces at a vertex leans inwards: weights of the vertex, its k + 1 edges and k faces. The second left eigenvector of one step of subdivision, among those alike from both sides, found by iteration.
fn across(k: usize) -> Vec<f32> {
    if k == 0 { return vec![]; } let n = 2 * k + 2; let mut s = vec![vec![0f64; n]; n]; let (e, f) = (|i: usize| 1 + i, |i: usize| k + 2 + i); s[0][0] = 0.75; s[0][e(0)] = 0.125; s[0][e(k)] = 0.125; for i in [0, k] { s[e(i)][0] = 0.5; s[e(i)][e(i)] = 0.5; } for i in 0..k { for j in [0, e(i), e(i + 1), f(i)] { s[f(i)][j] = 0.25; } }
    for i in 1..k { s[e(i)][0] = 0.25; s[e(i)][e(i)] = 0.25; for j in 0..n { s[e(i)][j] += (s[f(i - 1)][j] + s[f(i)][j]) * 0.25; } } let mut w: Vec<f64> = (0..n).map(|j| if j == 0 { 0.0 } else if j == e(0) || j == e(k) { -(k as f64) } else { 1.0 }).collect(); let sum: f64 = w.iter().sum(); w[0] -= sum;
    for _ in 0..400 { let mut q = vec![0f64; n]; for (i, r) in s.iter().enumerate() { for (q, r) in q.iter_mut().zip(r) { *q += r * w[i]; } } let m = q.iter().map(|x| x.abs()).fold(1e-300, f64::max); w = q.iter().map(|x| x / m).collect(); let off = w.iter().sum::<f64>(); w[0] -= off; } let turn = w[f(0)].signum(); w.into_iter().map(|x| (x * turn) as f32).collect()
}
/// Which way the limit surface runs at each vertex of a quad level: along an edge or border, to one side of that, and across. Tangent masks: Halstead et al. 1993 inside, [across] on borders and creases.
fn frames(t: &Topo, p: &[Vec3]) -> Vec<Mat3> {
    // Corners by vertex: the next vertex round the quad, the opposite one, the previous one.
    let mut start = vec![0u32; t.nv + 1]; for v in &t.fv { start[*v as usize + 1] += 1; } for i in 0..t.nv { start[i + 1] += start[i]; } let mut at = start.clone(); let mut fan = vec![[0u32; 3]; t.fv.len()]; for q in t.fv.chunks_exact(4) { for i in 0..4 { let a = &mut at[q[i] as usize]; fan[*a as usize] = [q[(i + 1) % 4], q[(i + 2) % 4], q[(i + 3) % 4]]; *a += 1; } }
    let mut hard: std::collections::HashMap<u32, SmallVec<[u32; 4]>> = Default::default(); for (i, e) in t.edges.iter().enumerate() { if t.ef[i].1 != 2 || t.es[i] > 0.0 { hard.entry(e[0]).or_default().push(e[1]); hard.entry(e[1]).or_default().push(e[0]); } } let masks: Vec<Vec<f32>> = (0..=if hard.is_empty() { 0 } else { start.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0) as usize }.min(64)).map(across).collect(); let cos = |k: usize, i: usize| (std::f32::consts::TAU * (i % k) as f32 / k as f32).cos();
    (0..t.nv).into_par_iter().with_min_len(1024).map(|v| {
        let all = &fan[start[v] as usize..start[v + 1] as usize]; let n = all.len(); if n == 0 { return Mat3::IDENTITY; } let creases: &[u32] = hard.get(&(v as u32)).map_or(&[], |h| h); let edge = |u: u32| p[u as usize] - p[v];
        // Faces side by side, from one hard edge to the next or all the way round.
        let mut f: SmallVec<[[u32; 3]; 8]> = SmallVec::new(); let mut first = all[0]; if creases.len() > 1 { for _ in 0..n { if creases.contains(&first[0]) { break; } match all.iter().find(|q| q[2] == first[0]) { Some(q) => first = *q, None => break } } } f.push(first); while f.len() < n { let l = f[f.len() - 1][2]; if creases.len() > 1 && creases.contains(&l) { break; } match all.iter().find(|q| q[0] == l) { Some(q) => f.push(*q), None => break } } let k = f.len(); let last = f[k - 1][2];
        let (a, b) = if creases.len() < 2 && k == n && last == f[0][0] {
            let c = cos(k, 1); let w = 1.0 + c + (std::f32::consts::PI / k as f32).cos() * (2.0 * (9.0 + c)).sqrt();
            let along = |d: usize| f.iter().enumerate().map(|(i, f)| { let q = i + k - d; edge(f[0]) * (w * cos(k, q)) + edge(f[1]) * (cos(k, q) + cos(k, q + 1)) }).sum::<Vec3>(); (along(0), along(1))
        } else if t.vs[v] > 0.0 || creases.len() > 2 || k == 1 || k >= masks.len() { (edge(f[0][0]), edge(last)) } else {
            let w = &masks[k]; (edge(f[0][0]) - edge(last), (edge(f[0][0]) + edge(last)) * w[1] + f.iter().enumerate().map(|(i, f)| (if i > 0 { edge(f[0]) * w[1 + i] } else { Vec3::ZERO }) + edge(f[1]) * w[k + 2 + i]).sum::<Vec3>())
        };
        let (a, b) = (a.normalize_or_zero(), b.normalize_or_zero()); let c = a.cross(b).normalize_or_zero(); if c == Vec3::ZERO { let n = if a == Vec3::ZERO { Vec3::Z } else { a }; let (x, y) = n.any_orthonormal_pair(); return Mat3::from_cols(n, x, y); } Mat3::from_cols(a, b, c)
    }).collect()
}
/// The smooth surface at a level, with a frame at each vertex that turns and shears as the surface does.
pub fn surface(m: &Mesh, o: &SubsurfParams) -> Result<(Mesh, Vec<Mat3>)> {
    let out = subsurf(m, o)?; if o.levels == 0 { return Ok((out, vec![Mat3::IDENTITY; m.verts_len()])); } let (t, control) = refine(base(m, o), m.positions.clone(), o, true); let mut f = frames(&t, &control); let l = layout(m, &t, o.levels);
    // Where Blender goes deeper before it takes the limit, so do the frames.
    if o.levels < o.quality { let on = t.unsettled(); if t.any_sharp && on.iter().any(|x| *x) { let (mut s, ids) = t.around(&on); let mut q: Vec<Vec3> = ids.iter().map(|v| control[*v as usize]).collect(); for _ in o.levels..o.quality { q = s.refine_values(&q, true); s = s.refine(); } s.settle(); let g = frames(&s, &q); for (i, v) in ids.iter().enumerate() { if on[*v as usize] { f[*v as usize] = g[i]; } } } }
    Ok((out, l.verts.par_iter().with_min_len(4096).map(|i| if *i == NONE { Mat3::IDENTITY } else { f[*i as usize] }).collect()))
}

fn refine<T: Val>(mut t: Topo, mut p: Vec<T>, o: &SubsurfParams, limit: bool) -> (Topo, Vec<T>) { for l in 0..o.levels { if limit && l == o.quality { t.settle(); } p = t.refine_values(&p, !o.simple); t = t.refine(); } if limit && o.levels == o.quality { t.settle(); } (t, p) }
/// The values at the end of `levels` of refinement, in hierarchy order, with the last level.
fn run<T: Val>(t: Topo, p: Vec<T>, o: &SubsurfParams) -> (Topo, Vec<T>) {
    let limit = o.limit && !o.simple;
    let (t, p) = refine(t, p, o, limit); if !limit { return (t, p); }
    if o.levels >= o.quality { let p = t.limit(&p); return (t, p); }
    // Blender evaluates features that are still changing at the quality level: take only the faces round them that far.
    let mut on = t.unsettled(); let rest = t.any_sharp && on.iter().any(|&x| x); let mut out = t.limit(&p);
    if rest {
        for e in 0..t.edges.len() { if t.es[e] > 0.0 && t.es[e] < SHARP * 0.5 { for v in t.edges[e] { on[v as usize] = true; } } }
        let (mut s, ids) = t.around(&on); let mut q: Vec<T> = ids.iter().map(|&v| p[v as usize]).collect();
        for _ in o.levels..o.quality { q = s.refine_values(&q, true); s = s.refine(); }
        s.settle(); let q = s.limit(&q); for (i, &v) in ids.iter().enumerate() { if on[v as usize] { out[v as usize] = q[i]; } }
    }
    (t, out)
}

fn base(m: &Mesh, o: &SubsurfParams) -> Topo {
    let sq = |c: f32| if c >= 1.0 { SHARP } else { c.max(0.0) * c.max(0.0) * 10.0 };
    let read = |n: &str, d: Domain, len: usize| -> Vec<f32> { if o.creases && !o.simple && let Some(v) = m.floats(n, d) { v.iter().map(|&x| sq(x)).collect() } else { vec![0.0; len] } };
    let mut t = Topo { nv: m.verts_len(), edges: m.edges.clone(), off: Some(m.face_offsets.clone()), fv: m.corner_vert.clone(), fe: m.corner_edge.clone(), ef: vec![], es: read("crease_edge", Domain::Edge, m.edges_len()), vs: read("crease_vert", Domain::Point, m.verts_len()), any_sharp: false }.finish();
    if !o.simple {
        // Vertices with one face are corners if asked; those whose faces do not form one fan cannot be smoothed.
        let mut faces = vec![0u32; m.verts_len()]; for &v in &m.corner_vert { faces[v as usize] += 1; }
        let mut open = vec![0u32; m.verts_len()]; let mut bad = vec![false; m.verts_len()];
        for (i, e) in m.edges.iter().enumerate() { let n = t.ef[i].1; for &v in e { if n == 1 { open[v as usize] += 1; } if n > 2 { bad[v as usize] = true; } } }
        for v in 0..m.verts_len() { if (o.keep_corners && faces[v] == 1) || bad[v] || open[v] > 2 { t.vs[v] = SHARP; } }
        t.any_sharp = t.es.iter().chain(&t.vs).any(|&s| s > 0.0);
    }
    t
}

/// Index of each fine vertex in the hierarchy's order, laid out as Blender's: coarse vertices, points along each edge, then each face's inside.
/// `corner_at` and `vert_at` say where on the coarse face a point lies, for reading other data: (face, corner whose patch it is or NONE for a quad's whole grid, x, y).
struct Layout { verts: Vec<u32>, edges: Vec<[u32; 2]>, edge_src: Vec<u32>, fv: Vec<u32>, faces: Vec<u32>, corner_at: Vec<(u32, u32, u16, u16)>, vert_at: Vec<(u32, u32, u16, u16)>, edge_param: Vec<(u32, u16)> }

fn morton(x: u32, y: u32, bits: u32) -> usize { (0..bits).fold(0, |a, b| { let (x, y) = (x >> b & 1, y >> b & 1); a | ((if y == 0 { x } else { 3 - x }) as usize) << (2 * b) }) }

fn layout(m: &Mesh, fine: &Topo, levels: u32) -> Layout {
    let res = 1u32 << levels; let half = res / 2; let mut verts: Vec<u32> = (0..m.verts_len() as u32).collect();
    let nv = m.verts_len(); let ne = m.edges_len(); let inner = res as usize - 1;
    let mut fv = Vec::with_capacity(fine.fv.len()); let mut faces = Vec::with_capacity(fine.faces()); let mut corner_at = Vec::with_capacity(fine.fv.len());
    // Patch p (a coarse corner) at level one owns fine quads p * 4^(levels - 1) ..; its low corner is the coarse vertex.
    let per = 1usize << (2 * (levels - 1)); let bits = levels - 1;
    let point = |patch: usize, x: u32, y: u32| -> u32 {
        let (qx, qy) = (x.min(half - 1), y.min(half - 1)); let q = patch * per + morton(qx, qy, bits);
        fine.fv[q * 4 + match (x > qx, y > qy) { (false, false) => 0, (true, false) => 1, (true, true) => 2, (false, true) => 3 }]
    };
    let mut edge_param = Vec::with_capacity(ne * inner); let mut known = vec![false; ne]; let start = verts.len(); verts.resize(start + ne * inner, NONE);
    for e in 0..ne { for i in 1..res { edge_param.push((e as u32, i as u16)); } }
    let mut vert_at = vec![];
    let along = |e: u32, first: u32, i: u32| -> u32 { let fwd = m.edges[e as usize][0] == first; (nv + e as usize * inner + (if fwd { i } else { res - i }) as usize - 1) as u32 };
    let mut fine_edges: Vec<[u32; 2]> = Vec::with_capacity(fine.edges.len()); let mut edge_src = Vec::with_capacity(fine.edges.len());
    for (e, v) in m.edges.iter().enumerate() { for i in 0..res { let at = |i: u32| if i == 0 { v[0] } else if i == res { v[1] } else { (nv + e * inner) as u32 + i - 1 }; fine_edges.push([at(i), at(i + 1)]); edge_src.push(e as u32); } }
    for f in 0..m.faces_len() {
        let r = m.face(f); let n = r.len(); let base = verts.len() as u32; let k = |c: usize| r.start + c % n;
        for c in 0..n {
            let e = m.corner_edge[k(c)]; if known[e as usize] { continue; } known[e as usize] = true;
            for i in 1..res { verts[along(e, m.corner_vert[k(c)], i) as usize] = if i <= half { point(k(c), i, 0) } else { point(k(c + 1), 0, res - i) }; }
        }
        if n == 4 {
            // The whole quad as one grid of res x res; patch of a point by quadrant, turned to that corner's axes.
            let local = |x: u32, y: u32| -> (usize, u32, u32) { match (x <= half, y <= half) { (true, true) => (0, x, y), (false, true) => (1, y, res - x), (false, false) => (2, res - x, res - y), (true, false) => (3, res - y, x) } };
            for y in 1..res { for x in 1..res { let (c, a, b) = local(x, y); verts.push(point(k(c), a, b)); vert_at.push((f as u32, NONE, x as u16, y as u16)); } }
            let cv = |c: usize| m.corner_vert[k(c)]; let ce = |c: usize| m.corner_edge[k(c)];
            let id = |x: u32, y: u32| -> u32 { match (x, y) {
                (0, 0) => cv(0), (x, 0) if x == res => cv(1), (x, y) if x == res && y == res => cv(2), (0, y) if y == res => cv(3),
                (x, 0) => along(ce(0), cv(0), x), (x, y) if x == res => along(ce(1), cv(1), y), (x, y) if y == res => along(ce(2), cv(2), res - x), (0, y) => along(ce(3), cv(3), res - y),
                (x, y) => base + (y - 1) * (res - 1) + x - 1 } };
            let mut put = |x: u32, y: u32| { for (a, b) in [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)] { fv.push(id(a, b)); corner_at.push((f as u32, NONE, a as u16, b as u16)); } faces.push(f as u32); };
            // Inner edges in Blender's order: row by row, along then up; after them those that reach the face's border.
            for y in 1..res { for x in 1..res - 1 { fine_edges.push([id(x, y), id(x + 1, y)]); } if y + 1 < res { for x in 1..res { fine_edges.push([id(x, y), id(x, y + 1)]); } } }
            for i in 1..res { fine_edges.push([id(i, 0), id(i, 1)]); } for i in 1..res { fine_edges.push([id(res, i), id(res - 1, i)]); }
            for i in 1..res { fine_edges.push([id(res - i, res), id(res - i, res - 1)]); } for i in 1..res { fine_edges.push([id(0, res - i), id(1, res - i)]); }
            let l = res - 1;
            for y in 1..l { for x in 1..l { put(x, y); } }
            for x in 0..l { put(x, 0); } for y in 0..l { put(l, y); } for x in (1..=l).rev() { put(x, l); } for y in (1..=l).rev() { put(0, y); }
        } else {
            let mid = base; verts.push(point(k(0), half, half)); vert_at.push((f as u32, 0, half as u16, half as u16));
            for c in 0..n { for y in 1..half { for x in 1..=half { verts.push(point(k(c), x, y)); vert_at.push((f as u32, c as u32, x as u16, y as u16)); } } }
            let inside = |c: usize, x: u32, y: u32| base + 1 + (c as u32 % n as u32) * (half - 1) * half + (y - 1) * half + x - 1;
            let id = |c: usize, x: u32, y: u32| -> u32 {
                let (v, e, d) = (m.corner_vert[k(c)], m.corner_edge[k(c)], m.corner_edge[k(c + n - 1)]);
                if x == half && y == half { mid } else if x == 0 && y == 0 { v } else if y == 0 { along(e, v, x) } else if x == 0 { along(d, v, y) } else if y == half { inside(c + n - 1, half, x) } else { inside(c, x, y) }
            };
            for c in 0..n { for y in 1..half { for x in 1..half { fine_edges.push([id(c, x, y), id(c, x + 1, y)]); } if y + 1 < half { for x in 1..=half { fine_edges.push([id(c, x, y), id(c, x, y + 1)]); } } } }
            for c in 0..n { for y in 1..half { fine_edges.push([id(c, half, y), id(c + 1, y, half - 1)]); } }
            if half > 1 { for c in 0..n { fine_edges.push([mid, id(c, half, half - 1)]); } }
            for c in 0..n { for x in 1..=half { fine_edges.push([id(c, x, 0), id(c, x, 1)]); } for y in 1..half { fine_edges.push([id(c, 0, y), id(c, 1, y)]); } }
            let mut put = |c: usize, x: u32, y: u32| { for (a, b) in [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)] { fv.push(id(c, a, b)); corner_at.push((f as u32, c as u32, a as u16, b as u16)); } faces.push(f as u32); };
            // Blender's order: each corner's inner rows, the rows along the seams between corners, the quads round the middle, then the face's border.
            if half > 1 {
                for c in 0..n { for y in 1..half - 1 { for x in 1..half { put(c, x, y); } } }
                for c in 1..=n { for x in 1..half - 1 { put(c % n, x, half - 1); } }
                for c in 0..n { put(c, half - 1, half - 1); }
            }
            for c in 0..n { for y in 0..half { for x in 0..half { if x == 0 || y == 0 { put(c, x, y); } } } }
        }
    }
    edge_src.resize(fine_edges.len(), NONE);
    Layout { verts, edges: fine_edges, edge_src, fv, faces, corner_at, vert_at, edge_param }
}

/// Weights of a face's corners at a grid point.
fn weights(n: usize, first: u32, corner: u32, x: u16, y: u16, res: f32) -> Mix {
    let mut o = Mix::new();
    if corner == NONE {
        let (u, v) = (x as f32 / res, y as f32 / res);
        for (i, w) in [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v].into_iter().enumerate() { if w > 0.0 { o.push((first + i as u32, w)); } }
    } else {
        let (u, v) = (2.0 * x as f32 / res, 2.0 * y as f32 / res); let c = corner as usize; let mut w: SmallVec<[f32; 8]> = SmallVec::from_elem(u * v / n as f32, n);
        w[c] += (1.0 - u) * (1.0 - v) + u * (1.0 - v) * 0.5 + (1.0 - u) * v * 0.5; w[(c + 1) % n] += u * (1.0 - v) * 0.5; w[(c + n - 1) % n] += (1.0 - u) * v * 0.5;
        for (i, w) in w.into_iter().enumerate() { if w > 0.0 { o.push((first + i as u32, w)); } }
    }
    o
}

/// The UV map as a mesh of its own: corners of a vertex that share a UV are one vertex; edges whose sides differ are borders.
fn uv_topo(m: &Mesh, uv: &[Vec2], o: &SubsurfParams, whole: &Topo) -> (Topo, Vec<Vec2>) {
    let vc = vert_corners(m); let mut id = vec![NONE; uv.len()]; let mut vals: Vec<Vec2> = vec![]; let mut of: Vec<u32> = vec![];
    for v in 0..m.verts_len() {
        let first = vals.len();
        for &c in vc.get(v) { let u = uv[c as usize]; id[c as usize] = match vals[first..].iter().position(|x| (*x - u).abs().max_element() < 1e-5) { Some(i) => (first + i) as u32, None => { vals.push(u); of.push(v as u32); vals.len() as u32 - 1 } }; }
    }
    let (edges, fe, _) = build_edges(vals.len(), &m.face_offsets, &id, &[], &[]);
    let mut es = vec![0.0f32; edges.len()]; for (c, &e) in fe.iter().enumerate() { let x = m.corner_edge[c] as usize; es[e as usize] = if whole.ef[x].1 != 2 { SHARP } else { whole.es[x] }; }
    let mut t = Topo { nv: vals.len(), edges, off: Some(m.face_offsets.clone()), fv: id, fe, ef: vec![], es, vs: of.iter().map(|&v| whole.vs[v as usize]).collect(), any_sharp: false }.finish();
    let mut faces = vec![0u32; t.nv]; for &v in &t.fv { faces[v as usize] += 1; }
    let mut border = vec![false; t.nv]; for (e, x) in t.edges.iter().zip(&t.ef) { if x.1 != 2 { for &v in e { border[v as usize] = true; } } }
    let mut regions = vec![0u32; m.verts_len()]; let mut single = vec![false; m.verts_len()];
    for (i, &v) in of.iter().enumerate() { regions[v as usize] += 1; single[v as usize] |= faces[i] == 1 && border[i]; }
    let mut open = vec![false; m.verts_len()]; for (e, x) in whole.edges.iter().zip(&whole.ef) { if x.1 != 2 { for &v in e { open[v as usize] = true; } } }
    for i in 0..t.nv {
        if !border[i] { continue; } let v = of[i] as usize;
        let sharp = match o.uv { UvSmooth::None | UvSmooth::PreserveBoundaries => true, UvSmooth::All => false, UvSmooth::PreserveCorners => faces[i] == 1, UvSmooth::PreserveCornersJunctions => faces[i] == 1 || regions[v] > 2, UvSmooth::PreserveCornersJunctionsConcave => faces[i] == 1 || regions[v] > 2 || single[v] || (regions[v] == 1 && !open[v]) };
        if sharp { t.vs[i] = SHARP; }
    }
    t.any_sharp = t.es.iter().chain(&t.vs).any(|&s| s > 0.0);
    (t, vals)
}

pub fn subsurf(m: &Mesh, o: &SubsurfParams) -> Result<Mesh> {
    if o.levels == 0 || m.edges_len() == 0 { return Ok(m.clone()); }
    let quads = m.corners_len().saturating_mul(1usize.checked_shl(2 * (o.levels - 1)).unwrap_or(usize::MAX));
    if o.levels > 11 || quads > 400_000_000 { return Err(XenError::invalid(format!("subdividing '{}' to level {} would make {quads} faces; use a lower level", m.name, o.levels))); }
    if m.face_offsets.is_empty() { let mut c = m.clone(); c.face_offsets = vec![0]; return subsurf(&c, o); }
    let t0 = base(m, o); let used: Vec<bool> = t0.ef.iter().map(|x| x.1 > 0).collect(); let any_loose = used.iter().any(|u| !u);
    let (fine, pos) = run(t0.clone(), m.positions.clone(), o);
    let l = layout(m, &fine, o.levels); let res = 1u32 << o.levels;
    let mut positions: Vec<Vec3> = l.verts.par_iter().with_min_len(4096).map(|&i| if i == NONE { Vec3::ZERO } else { pos[i as usize] }).collect();
    if any_loose { loose_curves(m, &used, o, res, &mut positions); }

    let need_verts = !m.weights.is_empty() || m.attributes.values().any(|a| a.domain == Domain::Point);
    let verts = if !need_verts { Src::One(vec![]) } else {
        let mut v: Vec<Mix> = (0..m.verts_len() as u32).map(|i| SmallVec::from_slice(&[(i, 1.0)])).collect();
        v.extend(l.edge_param.iter().map(|&(e, i)| { let t = i as f32 / res as f32; let e = m.edges[e as usize]; Mix::from_slice(&[(e[0], 1.0 - t), (e[1], t)]) }));
        v.extend(l.vert_at.iter().map(|&(f, c, x, y)| { let r = m.face(f as usize); let mut w = weights(r.len(), r.start as u32, c, x, y, res as f32); for k in &mut w { k.0 = m.corner_vert[k.0 as usize]; } w }));
        Src::Mix(v)
    };
    let corner_attr = m.attributes.iter().any(|(n, a)| a.domain == Domain::Corner && !m.uv_maps.contains(n));
    let corners = if corner_attr { Src::Mix(l.corner_at.par_iter().with_min_len(1024).map(|&(f, c, x, y)| { let r = m.face(f as usize); weights(r.len(), r.start as u32, c, x, y, res as f32) }).collect()) } else { Src::One(vec![]) };
    let uvs: Vec<(String, Vec<Vec2>)> = m.uv_maps.iter().filter_map(|n| Some((n, m.uv(n)?))).map(|(n, uv)| {
        let vals = if o.simple || o.uv == UvSmooth::None {
            l.corner_at.par_iter().with_min_len(1024).map(|&(f, c, x, y)| { let r = m.face(f as usize); weights(r.len(), r.start as u32, c, x, y, res as f32).iter().fold(Vec2::ZERO, |a, &(i, w)| a + uv[i as usize] * w) }).collect()
        } else {
            let (t, v) = uv_topo(m, uv, o, &t0); let (fine, v) = run(t, v, o); let bits = o.levels - 1; let per = 1usize << (2 * bits); let half = res / 2;
            (0..l.corner_at.len()).into_par_iter().with_min_len(1024).map(|i| {
                // The fine quad this corner belongs to, by its low corner.
                let (f, c, x0, y0) = l.corner_at[i & !3]; let r = m.face(f as usize); let (x0, y0) = (x0 as u32, y0 as u32);
                let (p, x, y, turn) = if c != NONE { (c as usize, x0, y0, 0) } else { match (x0 < half, y0 < half) { (true, true) => (0, x0, y0, 0), (false, true) => (1, y0, res - 1 - x0, 3), (false, false) => (2, res - 1 - x0, res - 1 - y0, 2), (true, false) => (3, res - 1 - y0, x0, 1) } };
                v[fine.fv[((r.start + p) * per + morton(x, y, bits)) * 4 + ((i & 3) + turn) % 4] as usize]
            }).collect()
        };
        (n.clone(), vals)
    }).collect();

    let offsets: Vec<u32> = (0..=l.faces.len() as u32).map(|i| i * 4).collect(); let mut bare = m.clone(); for u in &m.uv_maps { bare.attributes.shift_remove(u); } if !o.custom_normals { bare.attributes.shift_remove("custom_normal"); }
    let mut out = assemble(&bare, Parts { positions, verts, edges: l.edges, edge_src: l.edge_src, offsets, corner_vert: l.fv, corners, faces: l.faces, corner_edge: None });
    for (n, v) in uvs { out.attributes.insert(n, Attribute { domain: Domain::Corner, data: AttrData::Float2(v) }); }
    Ok(out)
}

/// Loose edges become uniform cubic B-splines through chains; an end is mirrored so that the curve reaches it.
fn loose_curves(m: &Mesh, used: &[bool], o: &SubsurfParams, res: u32, out: &mut [Vec3]) {
    let ve = vert_edges(m); let p = |v: u32| m.positions[v as usize]; let inner = res as usize - 1;
    let beyond = |v: u32, other: u32, e: u32| -> Vec3 {
        let l = ve.get(v as usize); if l.len() == 2 { let n = if l[0] == e { l[1] } else { l[0] }; let x = m.edges[n as usize]; return p(if x[0] == v { x[1] } else { x[0] }); }
        p(v) * 2.0 - p(other)
    };
    for (e, v) in m.edges.iter().enumerate().filter(|x| !used[x.0]) {
        let (a, b) = (p(v[0]), p(v[1])); let q = [beyond(v[0], v[1], e as u32), a, b, beyond(v[1], v[0], e as u32)];
        let at = |t: f32| { if o.simple { return a.lerp(b, t); } let s = 1.0 - t; (q[0] * (s * s * s) + q[1] * (3.0 * t * t * t - 6.0 * t * t + 4.0) + q[2] * (3.0 * s * s * s - 6.0 * s * s + 4.0) + q[3] * (t * t * t)) / 6.0 };
        for i in 1..res { out[m.verts_len() + e * inner + i as usize - 1] = at(i as f32 / res as f32); }
        for (k, &x) in v.iter().enumerate() { if ve.get(x as usize).iter().all(|&e| !used[e as usize]) { out[x as usize] = at(k as f32); } }
    }
}
