//! How far things lie from what is chosen: straight, or over the surface.
use xen_mesh::{edit::*, query::KdTree};
use rayon::prelude::*;
use std::{cmp::Ordering, collections::BinaryHeap};
use xen_core::*;

/// Distance of every point to the nearest chosen one; infinite beyond `max`.
pub fn straight(p: &[Vec3], on: &[bool], max: f32) -> Vec<f32> {
    let s: Vec<Vec3> = p.iter().zip(on).filter(|x| *x.1).map(|x| *x.0).collect(); if s.is_empty() { return vec![f32::INFINITY; p.len()]; } let t = KdTree::new(&s);
    p.par_iter().zip(on).with_min_len(1024).map(|(q, on)| if *on { 0.0 } else { t.nearest(*q).map(|x| x.1).filter(|d| *d <= max).unwrap_or(f32::INFINITY) }).collect()
}
#[derive(PartialEq)] struct Near(f64, u32);
impl Eq for Near {}
impl Ord for Near { fn cmp(&self, o: &Self) -> Ordering { o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)) } }
impl PartialOrd for Near { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
/// The same over the surface: along edges, and across faces as if they were laid flat beside the way so far (Kimmel and Sethian's update).
/// `p` are the places to measure with, one a vertex; hidden edges and faces are no way through.
pub fn over_surface(m: &Mesh, p: &[Vec3], on: &[bool], max: f32) -> Vec<f32> {
    let (ve, ec, cf) = (vert_edges(m), edge_corners(m), m.corner_faces()); let (he, hf) = (m.bools(".hide_edge", Domain::Edge), m.bools(".hide_poly", Domain::Face)); let max = max as f64; let at = |v: u32| p[v as usize].as_dvec3();
    let mut d = vec![f64::INFINITY; p.len()]; let mut heap = BinaryHeap::new(); for (i, o) in on.iter().enumerate() { if *o { d[i] = 0.0; heap.push(Near(0.0, i as u32)); } }
    while let Some(Near(c, v)) = heap.pop() {
        if c > d[v as usize] { continue; }
        for &e in ve.row(v) {
            if he.is_some_and(|h| h[e as usize]) { continue; } let [a, b] = m.edges[e as usize]; let u = if a == v { b } else { a }; let q = c + at(v).distance(at(u)); if q < d[u as usize] && q <= max { d[u as usize] = q; heap.push(Near(q, u)); }
            let du = d[u as usize]; if !du.is_finite() { continue; }
            for &k in ec.row(e) { let f = cf[k as usize]; if hf.is_some_and(|h| h[f as usize]) { continue; } for &w in m.face_verts(f as usize) { if w == v || w == u { continue; } if let Some(q) = flat(at(w), at(v), at(u), c, du) && q < d[w as usize] - 1e-9 && q <= max { d[w as usize] = q; heap.push(Near(q, w)); } } }
        }
    }
    d.into_iter().map(|x| x as f32).collect()
}
/// The distance at `p` when it is `da` at `a` and `db` at `b`, the source lying in the plane of the three beyond the edge; None if the straight way misses the edge.
fn flat(p: DVec3, a: DVec3, b: DVec3, da: f64, db: f64) -> Option<f64> {
    let e = b - a; let l = e.length(); if l < 1e-30 { return None; } let u = e / l; let q = p - a; let x0 = q.dot(u); let y0 = (q - u * x0).length(); let x = (da * da - db * db + l * l) / (2.0 * l); let y2 = da * da - x * x; if y2 < 0.0 || y0 < 1e-15 { return None; }
    let y = y2.sqrt(); let t = x + (x0 - x) * y / (y0 + y); (0.0..=l).contains(&t).then(|| (x0 - x).hypot(y0 + y))
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn over_a_fold() {
        // Two unit squares at a right angle: the way over the surface is the straight line of the unfolded pair, sqrt(1 + 4).
        let p = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [1., 1., 1.], [0., 1., 1.]].map(Vec3::from_array); let m = Mesh::from_polygons("", p.to_vec(), &[], [vec![0u32, 1, 2, 3], vec![3, 2, 4, 5]]).unwrap(); let mut on = vec![false; 6]; on[0] = true;
        let d = over_surface(&m, &p, &on, 10.0); assert!((d[4] - 5f32.sqrt()).abs() < 1e-6, "{}", d[4]); assert!((d[2] - 2f32.sqrt()).abs() < 1e-6); let s = straight(&p, &on, 1.5); assert_eq!((s[1], s[4]), (1.0, f32::INFINITY));
    }
}
