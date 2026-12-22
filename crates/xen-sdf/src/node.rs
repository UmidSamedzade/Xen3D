//! The modelling tree and its evaluator.
//!
//! Accuracy of the field (negative inside):
//! - Primitives, extrusions, revolutions and meshes: exact signed Euclidean distance (`ExtrudedPolygon` with `round > 0` is
//!   exact for convex outlines; a concave one is rounded per the (outline distance, height) section).
//! - `Union`: exact outside, a lower bound of the depth inside. `Intersect`/`Subtract`: exact inside, a lower bound outside.
//!   Sharp ones keep the exact zero set. Smooth ones move the surface by at most `smooth / 4` per pair.
//! - `Offset`/`Shell`: exact where the child is exact on that side.
//! - `Transform` by rotation, translation and uniform scale: exact. Other matrices: a lower bound of the distance.
//! - `Repeat`: exact while the child fits inside one period.
//! - `Twist`, `Bend`, `Displace`: the zero set is right, the value may be off by up to the factor [`Field::lipschitz`].
use crate::meshfield::MeshField;
use std::sync::Arc;
use xen_core::{DMat4, DVec2, DVec3, Mat4, Mesh, Result, Vec2, Vec3, XenError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { X, Y, Z }
impl Axis { pub fn index(self) -> usize { match self { Axis::X => 0, Axis::Y => 1, Axis::Z => 2 } } }

/// Primitives are centred on the origin, their axis along Z.
#[derive(Clone, Debug)]
pub enum Node {
    Sphere { radius: f32 },
    /// `half` extents include the rounding radius.
    Box { half: Vec3, round: f32 },
    Capsule { a: Vec3, b: Vec3, radius: f32 },
    Cylinder { radius: f32, half_height: f32, round: f32 },
    /// Capped cone: `r1` at z = -half_height, `r2` at +half_height.
    Cone { r1: f32, r2: f32, half_height: f32 },
    Torus { major: f32, minor: f32 },
    Ellipsoid { radii: Vec3 },
    /// Solid where `dot(p, normal) < offset`. Unbounded: intersect it with something bounded.
    HalfSpace { normal: Vec3, offset: f32 },
    /// Closed outlines in XY (holes by even-odd), from z = -half_height to +half_height.
    ExtrudedPolygon { outlines: Vec<Vec<Vec2>>, half_height: f32, round: f32 },
    /// A closed outline of (radius, z) points turned about Z. Edges lying on the axis are not surface.
    RevolvedPolygon { profile: Vec<Vec2> },
    /// Signed by the generalised winding number, so small holes are tolerated.
    Mesh(Arc<Mesh>),
    Union { children: Vec<Node>, smooth: f32 },
    Intersect { children: Vec<Node>, smooth: f32 },
    Subtract { base: std::boxed::Box<Node>, cuts: Vec<Node>, smooth: f32 },
    /// Grows (positive) or shrinks the solid.
    Offset { child: std::boxed::Box<Node>, distance: f32 },
    /// A wall of `thickness` centred on the child's surface.
    Shell { child: std::boxed::Box<Node>, thickness: f32 },
    Transform { child: std::boxed::Box<Node>, matrix: Mat4 },
    /// Keeps the positive side of the child along `axis` and mirrors it to the negative side.
    Mirror { child: std::boxed::Box<Node>, axis: Axis },
    /// `count` copies an axis, `period` apart, centred on the origin.
    Repeat { child: std::boxed::Box<Node>, period: Vec3, count: [u32; 3] },
    /// Turns the XY section by `rate` radians per unit of Z.
    Twist { child: std::boxed::Box<Node>, rate: f32 },
    /// Bends the X axis into a circle of curvature `curvature` (radians per unit) towards +Y.
    Bend { child: std::boxed::Box<Node>, curvature: f32 },
    /// Adds `amplitude * fbm(p / scale)` outwards.
    Displace { child: std::boxed::Box<Node>, amplitude: f32, scale: f32, seed: u32, octaves: u32 },
}

impl Node {
    pub fn union(self, o: Node) -> Node { Node::Union { children: vec![self, o], smooth: 0.0 } }
    pub fn subtract(self, o: Node) -> Node { Node::Subtract { base: std::boxed::Box::new(self), cuts: vec![o], smooth: 0.0 } }
    pub fn intersect(self, o: Node) -> Node { Node::Intersect { children: vec![self, o], smooth: 0.0 } }
    pub fn transform(self, matrix: Mat4) -> Node { Node::Transform { child: std::boxed::Box::new(self), matrix } }
    pub fn translate(self, by: Vec3) -> Node { self.transform(Mat4::from_translation(by)) }
}

/// Axis-aligned bounds; `None` in [`Field::bounds`] means unbounded.
#[derive(Clone, Copy, Debug)]
pub struct Aabb { pub min: DVec3, pub max: DVec3 }
impl Aabb {
    pub fn empty() -> Self { Self { min: DVec3::INFINITY, max: DVec3::NEG_INFINITY } }
    pub fn centred(h: DVec3) -> Self { Self { min: -h, max: h } }
    pub fn add(&mut self, p: DVec3) { self.min = self.min.min(p); self.max = self.max.max(p); }
    pub fn union(self, o: Self) -> Self { Self { min: self.min.min(o.min), max: self.max.max(o.max) } }
    pub fn intersect(self, o: Self) -> Self { Self { min: self.min.max(o.min), max: self.max.min(o.max) } }
    pub fn grow(self, d: f64) -> Self { Self { min: self.min - d, max: self.max + d } }
    pub fn corners(&self) -> [DVec3; 8] { std::array::from_fn(|i| DVec3::new(if i & 1 == 0 { self.min.x } else { self.max.x }, if i & 2 == 0 { self.min.y } else { self.max.y }, if i & 4 == 0 { self.min.z } else { self.max.z })) }
}

enum Op {
    Sphere(f64), Box(DVec3, f64), Capsule(DVec3, DVec3, f64), Cylinder(f64, f64, f64), Cone(f64, f64, f64), Torus(f64, f64), Ellipsoid(DVec3), HalfSpace(DVec3, f64),
    Extrude(Vec<Vec<DVec2>>, f64, f64), Revolve(Vec<DVec2>), Mesh(MeshField),
    Union(Vec<Field>, f64), Intersect(Vec<Field>, f64), Subtract(std::boxed::Box<Field>, Vec<Field>, f64),
    Offset(std::boxed::Box<Field>, f64), Shell(std::boxed::Box<Field>, f64), Transform(std::boxed::Box<Field>, DMat4, f64), Mirror(std::boxed::Box<Field>, usize),
    Repeat(std::boxed::Box<Field>, DVec3, [u32; 3]), Twist(std::boxed::Box<Field>, f64), Bend(std::boxed::Box<Field>, f64), Displace(std::boxed::Box<Field>, f64, f64, u32, u32),
}

/// A [`Node`] checked and prepared for evaluation.
pub struct Field { op: Op, bounds: Option<Aabb>, lipschitz: f64 }

fn need(ok: bool, what: &str) -> Result<()> { if ok { Ok(()) } else { Err(XenError::invalid(what)) } }

/// Signed distance to closed outlines, negative inside by even-odd.
fn polygon(outlines: &[Vec<DVec2>], p: DVec2, skip_axis: bool) -> f64 {
    let mut d = f64::INFINITY; let mut inside = false;
    for o in outlines {
        let mut a = o[o.len() - 1];
        for &b in o {
            let (e, w) = (b - a, p - a);
            if !(skip_axis && a.x == 0.0 && b.x == 0.0) { let t = (w.dot(e) / e.length_squared().max(1e-300)).clamp(0.0, 1.0); d = d.min((w - e * t).length_squared()); }
            if ((a.y <= p.y) != (b.y <= p.y)) && p.x < a.x + (p.y - a.y) * e.x / e.y { inside = !inside; }
            a = b;
        }
    }
    if inside { -d.sqrt() } else { d.sqrt() }
}

/// max(a, b) with rounded corner in the two-distance plane.
fn corner(a: f64, b: f64, r: f64) -> f64 { let (x, y) = (a + r, b + r); x.max(y).min(0.0) + DVec2::new(x.max(0.0), y.max(0.0)).length() - r }

/// Exact distance to an ellipsoid (Eberly, "Distance from a point to an ellipsoid": the root of the Lagrange equation by bisection).
fn ellipsoid(radii: DVec3, p: DVec3) -> f64 {
    let mut ax: [(f64, f64); 3] = std::array::from_fn(|i| (radii[i], p[i].abs().max(radii[i] * 1e-12)));
    ax.sort_by(|a, b| b.0.total_cmp(&a.0));
    let low = ax[2].0 * ax[2].0;
    // s = t + e_min^2 keeps the small denominator precise.
    let f = |s: f64| ax.iter().map(|&(e, y)| { let q = e * y / (s + e * e - low); q * q }).sum::<f64>() - 1.0;
    let (mut lo, mut hi) = (ax[2].0 * ax[2].1, ax.iter().map(|&(e, y)| (e * y) * (e * y)).sum::<f64>().sqrt());
    for _ in 0..200 { let m = 0.5 * (lo + hi); if m <= lo || m >= hi { break; }
        if f(m) > 0.0 { lo = m } else { hi = m } }
    let s = 0.5 * (lo + hi);
    let d = ax.iter().map(|&(e, y)| { let x = e * e * y / (s + e * e - low); (x - y) * (x - y) }).sum::<f64>().sqrt();
    let inside = ax.iter().map(|&(e, y)| (y / e) * (y / e)).sum::<f64>() < 1.0;
    if inside { -d } else { d }
}

fn smin(a: f64, b: f64, k: f64) -> f64 { if k <= 0.0 { return a.min(b); } let h = (k - (a - b).abs()).max(0.0) / k; a.min(b) - h * h * k * 0.25 }
fn smax(a: f64, b: f64, k: f64) -> f64 { -smin(-a, -b, k) }

/// Gradient noise, Perlin's lattice of hashed gradients; roughly -1..1.
fn noise(p: DVec3, seed: u32) -> f64 {
    let f = p.floor(); let t = p - f; let (x, y, z) = (f.x as i64 as u32, f.y as i64 as u32, f.z as i64 as u32);
    let g = |dx: u32, dy: u32, dz: u32| {
        let mut h = seed ^ 0x9e3779b9;
        for v in [x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz)] { h = (h ^ v).wrapping_mul(0x85ebca6b); h ^= h >> 13; h = h.wrapping_mul(0xc2b2ae35); h ^= h >> 16; }
        const G: [[f64; 3]; 12] = [[1., 1., 0.], [-1., 1., 0.], [1., -1., 0.], [-1., -1., 0.], [1., 0., 1.], [-1., 0., 1.], [1., 0., -1.], [-1., 0., -1.], [0., 1., 1.], [0., -1., 1.], [0., 1., -1.], [0., -1., -1.]];
        DVec3::from_array(G[(h % 12) as usize]).dot(t - DVec3::new(dx as f64, dy as f64, dz as f64))
    };
    let s = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let l = |a: f64, b: f64, w: f64| a + (b - a) * w;
    l(l(l(g(0, 0, 0), g(1, 0, 0), s.x), l(g(0, 1, 0), g(1, 1, 0), s.x), s.y), l(l(g(0, 0, 1), g(1, 0, 1), s.x), l(g(0, 1, 1), g(1, 1, 1), s.x), s.y), s.z)
}

/// Eigenvalues and eigenvectors (columns) of a symmetric 3x3 matrix, by cyclic Jacobi.
pub(crate) fn eigen_sym(mut a: [[f64; 3]; 3]) -> ([f64; 3], [DVec3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..12 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 { continue; }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]); let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt()); let c = 1.0 / (t * t + 1.0).sqrt(); let s = t * c;
            for row in a.iter_mut() { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
            for k in 0..3 { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y; }
            for row in v.iter_mut() { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
        }
    }
    ([a[0][0], a[1][1], a[2][2]], std::array::from_fn(|i| DVec3::new(v[0][i], v[1][i], v[2][i])))
}

impl Field {
    pub fn new(node: &Node) -> Result<Field> {
        let v = |p: Vec3| p.as_dvec3();
        let boxed = |n: &Node| Field::new(n).map(std::boxed::Box::new);
        let many = |n: &[Node]| n.iter().map(Field::new).collect::<Result<Vec<_>>>();
        let lip = |c: &[Field]| c.iter().fold(1.0f64, |a, f| a.max(f.lipschitz));
        let unbounded = || XenError::invalid("this operation needs a bounded child; intersect the half space with a bounded solid first");
        let (op, bounds, lipschitz) = match node {
            Node::Sphere { radius } => { let r = *radius as f64; need(r > 0.0, "sphere radius must be positive")?; (Op::Sphere(r), Some(Aabb::centred(DVec3::splat(r))), 1.0) }
            Node::Box { half, round } => { let (h, r) = (v(*half), *round as f64); need(h.min_element() > 0.0 && r >= 0.0 && r <= h.min_element(), "box half extents must be positive and round between 0 and the smallest of them")?; (Op::Box(h, r), Some(Aabb::centred(h)), 1.0) }
            Node::Capsule { a, b, radius } => { let (a, b, r) = (v(*a), v(*b), *radius as f64); need(r > 0.0, "capsule radius must be positive")?; (Op::Capsule(a, b, r), Some(Aabb { min: a.min(b) - r, max: a.max(b) + r }), 1.0) }
            Node::Cylinder { radius, half_height, round } => { let (r, h, k) = (*radius as f64, *half_height as f64, *round as f64); need(r > 0.0 && h > 0.0 && k >= 0.0 && k <= r.min(h), "cylinder radius and half height must be positive and round no larger than either")?; (Op::Cylinder(r, h, k), Some(Aabb::centred(DVec3::new(r, r, h))), 1.0) }
            Node::Cone { r1, r2, half_height } => { let (a, b, h) = (*r1 as f64, *r2 as f64, *half_height as f64); need(a >= 0.0 && b >= 0.0 && a.max(b) > 0.0 && h > 0.0, "cone radii must be non-negative (one positive) and half height positive")?; (Op::Cone(a, b, h), Some(Aabb::centred(DVec3::new(a.max(b), a.max(b), h))), 1.0) }
            Node::Torus { major, minor } => { let (a, b) = (*major as f64, *minor as f64); need(a > 0.0 && b > 0.0, "torus radii must be positive")?; (Op::Torus(a, b), Some(Aabb::centred(DVec3::new(a + b, a + b, b))), 1.0) }
            Node::Ellipsoid { radii } => { let r = v(*radii); need(r.min_element() > 0.0, "ellipsoid radii must be positive")?; (Op::Ellipsoid(r), Some(Aabb::centred(r)), 1.0) }
            Node::HalfSpace { normal, offset } => { let n = v(*normal); let l = n.length(); need(l > 0.0, "half space normal is zero")?; (Op::HalfSpace(n / l, *offset as f64), None, 1.0) }
            Node::ExtrudedPolygon { outlines, half_height, round } => {
                let (h, r) = (*half_height as f64, *round as f64);
                need(!outlines.is_empty() && outlines.iter().all(|o| o.len() >= 3 && o.iter().all(|p| p.is_finite())), "extrusion needs outlines of at least 3 finite points")?;
                need(h > 0.0 && r >= 0.0 && r <= h, "extrusion half height must be positive and round between 0 and it")?;
                let o: Vec<Vec<DVec2>> = outlines.iter().map(|o| o.iter().map(|p| p.as_dvec2()).collect()).collect();
                let mut b = Aabb::empty(); for p in o.iter().flatten() { b.add(p.extend(-h)); b.add(p.extend(h)); }
                (Op::Extrude(o, h, r), Some(b), 1.0)
            }
            Node::RevolvedPolygon { profile } => {
                need(profile.len() >= 3 && profile.iter().all(|p| p.is_finite() && p.x >= 0.0), "a revolved profile needs at least 3 (radius >= 0, z) points")?;
                let p: Vec<DVec2> = profile.iter().map(|p| p.as_dvec2()).collect();
                let (r, lo, hi) = p.iter().fold((0.0f64, f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.max(p.x), a.1.min(p.y), a.2.max(p.y)));
                (Op::Revolve(p), Some(Aabb { min: DVec3::new(-r, -r, lo), max: DVec3::new(r, r, hi) }), 1.0)
            }
            Node::Mesh(m) => { let f = MeshField::new(m)?; let b = f.bounds(); (Op::Mesh(f), Some(b), 1.0) }
            Node::Union { children, smooth } => {
                need(!children.is_empty() && *smooth >= 0.0, "union needs children and a non-negative smooth radius")?;
                let c = many(children)?; let k = *smooth as f64;
                let b = c.iter().try_fold(Aabb::empty(), |a, f| f.bounds.map(|b| a.union(b))).map(|b| b.grow(k * 0.25 * (c.len() - 1) as f64));
                let l = lip(&c); (Op::Union(c, k), b, l)
            }
            Node::Intersect { children, smooth } => {
                need(!children.is_empty() && *smooth >= 0.0, "intersection needs children and a non-negative smooth radius")?;
                let c = many(children)?;
                let b = c.iter().filter_map(|f| f.bounds).reduce(Aabb::intersect);
                let l = lip(&c); (Op::Intersect(c, *smooth as f64), b, l)
            }
            Node::Subtract { base, cuts, smooth } => {
                need(*smooth >= 0.0, "smooth radius must be non-negative")?;
                let (a, c) = (boxed(base)?, many(cuts)?); let b = a.bounds; let l = lip(&c).max(a.lipschitz); (Op::Subtract(a, c, *smooth as f64), b, l)
            }
            Node::Offset { child, distance } => { let c = boxed(child)?; let d = *distance as f64; need(d.is_finite(), "offset distance is not finite")?; let b = c.bounds.map(|b| b.grow(d.max(0.0) * c.lipschitz)); let l = c.lipschitz; (Op::Offset(c, d), b, l) }
            Node::Shell { child, thickness } => { let c = boxed(child)?; let t = *thickness as f64; need(t > 0.0, "shell thickness must be positive")?; let b = c.bounds.map(|b| b.grow(t * 0.5 * c.lipschitz)); let l = c.lipschitz; (Op::Shell(c, t * 0.5), b, l) }
            Node::Transform { child, matrix } => {
                let c = boxed(child)?; let m = matrix.as_dmat4(); let l = xen_core::glam::DMat3::from_mat4(m);
                need(m.is_finite() && l.determinant().abs() > 1e-18, "transform matrix is singular or not finite")?;
                let g = l.transpose() * l;
                let scale = eigen_sym([g.x_axis.to_array(), g.y_axis.to_array(), g.z_axis.to_array()]).0.into_iter().fold(f64::INFINITY, f64::min).max(0.0).sqrt();
                let b = c.bounds.map(|b| { let mut o = Aabb::empty(); for p in b.corners() { o.add(m.transform_point3(p)); } o });
                let lc = c.lipschitz; (Op::Transform(c, m.inverse(), scale), b, lc)
            }
            Node::Mirror { child, axis } => {
                let c = boxed(child)?; let a = axis.index();
                let b = c.bounds.map(|mut b| { let hi = b.max[a].max(0.0); b.max[a] = hi; b.min[a] = -hi; b });
                let l = c.lipschitz; (Op::Mirror(c, a), b, l)
            }
            Node::Repeat { child, period, count } => {
                let c = boxed(child)?; let p = v(*period);
                need((0..3).all(|a| count[a] >= 1 && (count[a] == 1 || p[a] > 0.0)), "repeat needs count >= 1 an axis and a positive period on repeated axes")?;
                let b = c.bounds.map(|b| { let h = DVec3::new((count[0] - 1) as f64 * p.x, (count[1] - 1) as f64 * p.y, (count[2] - 1) as f64 * p.z) * 0.5; Aabb { min: b.min - h, max: b.max + h } });
                let l = c.lipschitz; (Op::Repeat(c, p, *count), b, l)
            }
            Node::Twist { child, rate } => {
                let c = boxed(child)?; let k = *rate as f64; let cb = c.bounds.ok_or_else(unbounded)?;
                let r = cb.corners().iter().fold(0.0f64, |a, p| a.max(p.x.hypot(p.y)));
                // Margin of 1.5: pruning looks a little outside the solid.
                let l = c.lipschitz * (1.0 + k.abs() * r * 1.5);
                (Op::Twist(c, k), Some(Aabb { min: DVec3::new(-r, -r, cb.min.z), max: DVec3::new(r, r, cb.max.z) }), l)
            }
            Node::Bend { child, curvature } => {
                let c = boxed(child)?; let k = *curvature as f64; let cb = c.bounds.ok_or_else(unbounded)?;
                if k == 0.0 { return Ok(*c); }
                let (ym, xm) = (cb.min.y.abs().max(cb.max.y.abs()), cb.min.x.abs().max(cb.max.x.abs()));
                need(k.abs() * ym < 0.6 && k.abs() * xm < std::f64::consts::PI, "bend too strong: need |curvature| * |y| < 0.6 and |curvature| * |x| < pi over the child")?;
                let mut b = Aabb::empty(); let r = 1.0 / k;
                for i in 0..=256 { let x = cb.min.x + (cb.max.x - cb.min.x) * i as f64 / 256.0; let (s, co) = (x * k).sin_cos(); for y in [cb.min.y, cb.max.y] { let rho = r - y; for z in [cb.min.z, cb.max.z] { b.add(DVec3::new(rho * s, r - rho * co, z)); } } }
                let slack = (r.abs() + ym) * (1.0 - (k.abs() * (cb.max.x - cb.min.x) / 512.0).cos());
                let l = c.lipschitz / (1.0 - k.abs() * ym * 1.5);
                (Op::Bend(c, k), Some(b.grow(slack)), l)
            }
            Node::Displace { child, amplitude, scale, seed, octaves } => {
                let c = boxed(child)?; let (a, s) = (*amplitude as f64, *scale as f64);
                need(a.is_finite() && s > 0.0 && (1..=12).contains(octaves), "displace needs a positive scale and 1 to 12 octaves")?;
                // |fbm| < 1.04 * 2; each octave adds at most about 3.5 * a / s of slope (half the height, twice the frequency).
                let b = c.bounds.map(|b| b.grow(a.abs() * 2.1 * c.lipschitz));
                let l = c.lipschitz + a.abs() / s * 3.5 * *octaves as f64;
                (Op::Displace(c, a, s, *seed, *octaves), b, l)
            }
        };
        Ok(Field { op, bounds, lipschitz })
    }

    pub fn bounds(&self) -> Option<Aabb> { self.bounds }
    /// Bound on how fast the value changes with position.
    pub fn lipschitz(&self) -> f64 { self.lipschitz }

    pub fn eval(&self, p: DVec3) -> f64 {
        match &self.op {
            Op::Sphere(r) => p.length() - r,
            Op::Box(h, r) => { let q = p.abs() - *h + *r; q.max(DVec3::ZERO).length() + q.max_element().min(0.0) - r }
            Op::Capsule(a, b, r) => { let (e, w) = (*b - *a, p - *a); let t = (w.dot(e) / e.length_squared().max(1e-300)).clamp(0.0, 1.0); (w - e * t).length() - r }
            Op::Cylinder(r, h, k) => corner(p.x.hypot(p.y) - r, p.z.abs() - h, *k),
            // Distance to the (radius, z) section; the edge on the axis is not surface.
            Op::Cone(r1, r2, h) => polygon(&[vec![DVec2::new(0.0, -h), DVec2::new(*r1, -h), DVec2::new(*r2, *h), DVec2::new(0.0, *h)]], DVec2::new(p.x.hypot(p.y), p.z), true),
            Op::Torus(a, b) => DVec2::new(p.x.hypot(p.y) - a, p.z).length() - b,
            Op::Ellipsoid(r) => ellipsoid(*r, p),
            Op::HalfSpace(n, o) => p.dot(*n) - o,
            Op::Extrude(o, h, r) => corner(polygon(o, DVec2::new(p.x, p.y), false), p.z.abs() - h, *r),
            Op::Revolve(o) => polygon(std::slice::from_ref(o), DVec2::new(p.x.hypot(p.y), p.z), true),
            Op::Mesh(m) => m.signed(p),
            Op::Union(c, k) => c[1..].iter().fold(c[0].eval(p), |a, f| smin(a, f.eval(p), *k)),
            Op::Intersect(c, k) => c[1..].iter().fold(c[0].eval(p), |a, f| smax(a, f.eval(p), *k)),
            Op::Subtract(a, c, k) => c.iter().fold(a.eval(p), |a, f| smax(a, -f.eval(p), *k)),
            Op::Offset(c, d) => c.eval(p) - d,
            Op::Shell(c, t) => c.eval(p).abs() - t,
            Op::Transform(c, inv, s) => c.eval(inv.transform_point3(p)) * s,
            Op::Mirror(c, a) => { let mut q = p; q[*a] = q[*a].abs(); c.eval(q) }
            Op::Repeat(c, period, count) => {
                // The nearest copy and the runner-up on every repeated axis.
                let mut opts = [[0.0f64; 2]; 3]; let mut n = [1usize; 3];
                for a in 0..3 {
                    if count[a] == 1 { continue; }
                    let first = -(count[a] as f64 - 1.0) * 0.5; let x = p[a] / period[a] - first; let max = count[a] as f64 - 1.0;
                    let i = x.round().clamp(0.0, max); let j = (i + if x >= i { 1.0 } else { -1.0 }).clamp(0.0, max);
                    opts[a] = [(first + i) * period[a], (first + j) * period[a]]; n[a] = if i == j { 1 } else { 2 };
                }
                let mut best = f64::INFINITY;
                for i in 0..n[0] { for j in 0..n[1] { for k in 0..n[2] { best = best.min(c.eval(p - DVec3::new(opts[0][i], opts[1][j], opts[2][k]))); } } }
                best
            }
            Op::Twist(c, k) => { let (s, co) = (-p.z * k).sin_cos(); c.eval(DVec3::new(co * p.x - s * p.y, s * p.x + co * p.y, p.z)) }
            Op::Bend(c, k) => { let r = 1.0 / k; let (dx, dy) = (p.x, r - p.y); let s = k.signum(); let th = (dx * s).atan2(dy * s); c.eval(DVec3::new(th * r, r - s * dx.hypot(dy), p.z)) }
            Op::Displace(c, a, s, seed, oct) => {
                let d = c.eval(p); let mut q = p / *s; let mut w = 1.0; let mut n = 0.0;
                for i in 0..*oct { n += w * noise(q, seed.wrapping_add(i)); q *= 2.0; w *= 0.5; }
                d - a * n
            }
        }
    }

    /// Central difference; `h` small against the features.
    pub fn gradient(&self, p: DVec3, h: f64) -> DVec3 {
        let d = |a: DVec3| self.eval(p + a * h) - self.eval(p - a * h);
        DVec3::new(d(DVec3::X), d(DVec3::Y), d(DVec3::Z)) / (2.0 * h)
    }
}
