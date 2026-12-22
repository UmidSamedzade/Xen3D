//! Distance and inside/outside for triangle meshes: an AABB tree for the exact nearest point, and the generalised winding number
//! (Jacobson et al. 2013) with the dipole far field of Barill et al. 2018, "Fast winding numbers for soups and clouds".
use crate::node::Aabb;
use std::collections::HashMap;
use xen_core::{DVec3, Mesh, Result, XenError};

struct Cell { bounds: Aabb, centre: DVec3, radius: f64, area_normal: DVec3, start: u32, end: u32, /// Index of the second child; the first follows its parent. 0: leaf.
    right: u32 }

/// A mesh prepared for signed distance queries.
pub struct MeshField { tris: Vec<[DVec3; 3]>, cells: Vec<Cell>, watertight: bool }

/// Squared distance to a triangle (Ericson, "Real-Time Collision Detection" 5.1.5).
fn dist2(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 { return ap.length_squared(); }
    let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 { return bp.length_squared(); }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { return (ap - ab * (d1 / (d1 - d3))).length_squared(); }
    let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 { return cp.length_squared(); }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { return (ap - ac * (d2 / (d2 - d6))).length_squared(); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { return (bp - (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)))).length_squared(); }
    let n = ab.cross(ac); let l = n.length_squared();
    let t = ap.dot(n); t * t / l
}

/// Solid angle of a triangle seen from p (Van Oosterom and Strackee).
fn solid_angle(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let (a, b, c) = (a - p, b - p, c - p);
    let (la, lb, lc) = (a.length(), b.length(), c.length());
    2.0 * a.dot(b.cross(c)).atan2(la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb)
}

impl MeshField {
    /// Polygons are triangulated; zero-area triangles are dropped.
    pub fn new(m: &Mesh) -> Result<Self> {
        if m.positions.iter().any(|p| !p.is_finite()) { return Err(XenError::invalid(format!("mesh '{}' has non-finite positions", m.name))); }
        let tris: Vec<[DVec3; 3]> = m.loop_tris().iter().map(|t| t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize].as_dvec3()))
            .filter(|[a, b, c]| (*b - *a).cross(*c - *a).length_squared() > 0.0).collect();
        if tris.is_empty() { return Err(XenError::invalid(format!("mesh '{}' has no faces with area; a distance field needs a surface", m.name))); }
        // Watertight: every directed edge, by exact position, is matched by its reverse.
        let mut edges: HashMap<[[u64; 3]; 2], i32> = HashMap::with_capacity(tris.len() * 3);
        for t in &tris { for i in 0..3 { let k = |p: DVec3| p.to_array().map(|x| (x + 0.0).to_bits()); let (a, b) = (k(t[i]), k(t[(i + 1) % 3])); if a < b { *edges.entry([a, b]).or_insert(0) += 1 } else { *edges.entry([b, a]).or_insert(0) -= 1 } } }
        let watertight = edges.values().all(|&n| n == 0);
        let mut order: Vec<(DVec3, [DVec3; 3])> = tris.into_iter().map(|t| ((t[0] + t[1] + t[2]) / 3.0, t)).collect();
        let mut cells = Vec::new();
        build(&mut order, 0, &mut cells);
        Ok(Self { tris: order.into_iter().map(|x| x.1).collect(), cells, watertight })
    }
    /// No open edges: every sign change happens at the surface.
    pub fn watertight(&self) -> bool { self.watertight }
    pub fn bounds(&self) -> Aabb { self.cells[0].bounds }

    pub fn distance(&self, p: DVec3) -> f64 { self.distance_within(p, f64::INFINITY) }

    /// Unsigned distance, or `max` if nothing is nearer.
    pub fn distance_within(&self, p: DVec3, max: f64) -> f64 {
        let box2 = |i: usize| { let b = &self.cells[i].bounds; (b.min - p).max(p - b.max).max(DVec3::ZERO).length_squared() };
        let mut best = max * max; let mut stack = [(0usize, 0.0f64); 64]; let mut n = 1;
        while n > 0 {
            n -= 1; let (i, d) = stack[n];
            if d >= best { continue; }
            let c = &self.cells[i];
            if c.right == 0 { for t in &self.tris[c.start as usize..c.end as usize] { best = best.min(dist2(p, *t)); } continue; }
            let (l, r) = (i + 1, c.right as usize); let (dl, dr) = (box2(l), box2(r));
            let (first, second) = if dl < dr { ((l, dl), (r, dr)) } else { ((r, dr), (l, dl)) };
            stack[n] = second; stack[n + 1] = first; n += 2;
        }
        best.sqrt()
    }

    /// 1 inside a closed, outward-facing mesh, 0 outside, in between near holes.
    pub fn winding(&self, p: DVec3) -> f64 {
        let mut sum = 0.0; let mut stack = [0usize; 64]; let mut n = 1;
        while n > 0 {
            n -= 1; let i = stack[n]; let c = &self.cells[i];
            let d = c.centre - p; let l = d.length();
            if l > 2.3 * c.radius { sum += d.dot(c.area_normal) / (l * l * l); continue; }
            if c.right == 0 { for t in &self.tris[c.start as usize..c.end as usize] { sum += solid_angle(p, *t); } continue; }
            stack[n] = i + 1; stack[n + 1] = c.right as usize; n += 2;
        }
        sum / (4.0 * std::f64::consts::PI)
    }

    pub fn inside(&self, p: DVec3) -> bool { self.winding(p) > 0.5 }
    pub fn signed(&self, p: DVec3) -> f64 { let d = self.distance(p); if self.inside(p) { -d } else { d } }
}

/// Median split on the longest axis of the centroids; returns nothing, appends the subtree in preorder.
fn build(t: &mut [(DVec3, [DVec3; 3])], start: usize, cells: &mut Vec<Cell>) {
    let mut bounds = Aabb::empty(); let mut centres = Aabb::empty(); let mut an = DVec3::ZERO; let mut c = DVec3::ZERO; let mut area = 0.0;
    for (m, tri) in t.iter() {
        for p in tri { bounds.add(*p); }
        centres.add(*m);
        let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]) * 0.5; let a = n.length();
        an += n; c += *m * a; area += a;
    }
    let centre = c / area;
    let radius = t.iter().flat_map(|x| x.1).map(|p| p.distance_squared(centre)).fold(0.0, f64::max).sqrt();
    let at = cells.len();
    cells.push(Cell { bounds, centre, radius, area_normal: an, start: start as u32, end: (start + t.len()) as u32, right: 0 });
    if t.len() <= 8 { return; }
    let e = centres.max - centres.min;
    let a = if e.x >= e.y && e.x >= e.z { 0 } else if e.y >= e.z { 1 } else { 2 };
    let mid = t.len() / 2;
    t.select_nth_unstable_by(mid, |x, y| x.0[a].total_cmp(&y.0[a]));
    build(&mut t[..mid], start, cells);
    cells[at].right = cells.len() as u32;
    build(&mut t[mid..], start + mid, cells);
}
