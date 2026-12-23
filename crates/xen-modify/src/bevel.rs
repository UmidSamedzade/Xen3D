//! Bevelled edges and vertices.
//!
//! Every vertex with a bevelled edge gives way to a ring of points, one or more a gap between its bevelled edges: where the two offset lines
//! meet in a shared face, or on the unbevelled edge between. All points move linearly with the width, so the largest width that turns no edge
//! of a face round (clamp overlap) is found exactly. Rings are joined along the edges by strips with a superellipse section and filled by a
//! patch: an ellipsoid's octant where three edges meet evenly, else Catmull-Clark subdivision with the profiles as fixed borders
//! (after Levin 1999, "Filling an N-sided hole using combined subdivision schemes").
use crate::util::*;
use glam::DVec3;
use rayon::prelude::*;
use xen_core::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffsetType { Offset, Width, Depth, Percent, Absolute }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miter { Sharp, Patch, Arc }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceStrength { None, New, Affected, All }
#[derive(Clone, Debug, PartialEq)]
pub enum Limit { None, /// Edges whose faces' normals differ by more than this, in radians.
    Angle(f32), /// The "bevel_weight_edge" (or "bevel_weight_vert") attribute scales the width.
    Weight, /// Vertices of a group: (name, inverted).
    Group(String, bool), /// Width factors given a edge, or a vertex when vertices are bevelled; 0: not bevelled.
    Given(Vec<f32>) }
#[derive(Clone, Debug, PartialEq)]
pub struct BevelParams {
    /// In percent for `OffsetType::Percent`.
    pub width: f32, pub offset: OffsetType, pub segments: u32, pub profile: f32, pub vertices: bool, pub limit: Limit, pub clamp: bool, /// Not in Blender: a short edge narrows only the bevels at its own ends, not all of them. Needs `clamp`.
    pub clamp_local: bool, pub loop_slide: bool, pub miter_outer: Miter, pub miter_inner: Miter, pub spread: f32,
    /// Slot of the new faces; None: from the faces beside them.
    pub material: Option<u32>, pub harden_normals: bool, pub mark_seam: bool, pub mark_sharp: bool, pub strength: FaceStrength, /// End caps are flat polygons in place of patches.
    pub cutoff: bool,
    /// Section points from one side (0, 0) to the other (1, 1), the edge at (0, 1), in place of the superellipse.
    pub custom_profile: Option<Vec<[f32; 2]>>,
    pub weight_edge: String, pub weight_vert: String,
}
/// The setting that turns `clamp_local` on in a BEVEL modifier; Blender has no such property, so it is set with `set_raw`.
pub const CLAMP_LOCAL: &str = "xen_clamp_local";
/// An edge too short for the bevels at its ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelLimit { pub edge: u32, pub verts: [u32; 2], /// Its middle.
    pub at: Vec3, pub length: f32, /// The width it allows.
    pub width: f32 }
/// What clamp overlap did to the width.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BevelReport { /// The width asked for.
    pub width: f32, /// The smallest width used; with the usual clamp, the width everywhere. Equal to `width`: nothing was clamped.
    pub used: f32, /// Whether only the bevels beside short edges were narrowed.
    pub local: bool, /// The edges in the way, tightest first, at most 4096 of them.
    pub limits: Vec<BevelLimit>, /// How many there are.
    pub limited: usize }
impl BevelReport {
    /// In words, if over a hundredth of the width was lost.
    pub fn warning(&self) -> Option<String> {
        let l = self.limits.first()?; if self.used > self.width * 0.99 { return None; } let p = l.at;
        Some(format!("bevel clamped from {} to {:.3e} {} edge {} of length {:.3e} near ({:.4}, {:.4}, {:.4}){}; dissolve or weld short edges first{}, or turn clamp overlap off", self.width, self.used, if self.local { "beside" } else { "everywhere by" }, l.edge, l.length, p.x, p.y, p.z, if self.limited > 1 { format!(" ({} edges are too short)", self.limited) } else { String::new() }, if self.local { String::new() } else { format!(", set {CLAMP_LOCAL} to narrow it only there") }))
    }
}
impl Default for BevelParams {
    fn default() -> Self {
        Self { width: 0.1, offset: OffsetType::Offset, segments: 1, profile: 0.5, vertices: false, limit: Limit::Angle(30f32.to_radians()), clamp: true, clamp_local: false, loop_slide: true, miter_outer: Miter::Sharp, miter_inner: Miter::Sharp, spread: 0.1, material: None, harden_normals: false,
            mark_seam: false, mark_sharp: false, strength: FaceStrength::None, cutoff: false, custom_profile: None, weight_edge: "bevel_weight_edge".into(), weight_vert: "bevel_weight_vert".into() }
    }
}
impl BevelParams {
    pub fn from_props(p: &PropBag) -> Result<Self> {
        let offset = match p.str("offset_type") { "WIDTH" => OffsetType::Width, "DEPTH" => OffsetType::Depth, "PERCENT" => OffsetType::Percent, "ABSOLUTE" => OffsetType::Absolute, _ => OffsetType::Offset };
        let miter = |k: &str| match p.str(k) { "MITER_PATCH" => Miter::Patch, "MITER_ARC" => Miter::Arc, _ => Miter::Sharp };
        let custom_profile = if p.str("profile_type") == "CUSTOM" {
            // The curve's points as [x0, y0, x1, y1 ...]; Blender keeps them in a CurveProfile, which importers flatten.
            match p.get("custom_profile").and_then(|v| v.as_floats()) { Some(v) if v.len() >= 4 => Some(v.chunks_exact(2).map(|c| [c[0] as f32, c[1] as f32]).collect()), _ => return Err(XenError::unsupported("BEVEL profile_type CUSTOM without points: give custom_profile as [x0, y0, x1, y1, ...], or use SUPERELLIPSE")) }
        } else { None };
        let name = |k: &str, d: &str| { let s = p.str(k); if s.is_empty() { d.to_string() } else { s.to_string() } };
        Ok(Self {
            width: if offset == OffsetType::Percent { p.f32("width_pct").min(if p.bool("use_clamp_overlap") { 50.0 } else { f32::MAX }) } else { p.f32("width") }, offset, segments: p.i32("segments").max(1) as u32, profile: p.f32("profile").clamp(0.0, 1.0), vertices: p.str("affect") == "VERTICES",
            limit: match p.str("limit_method") { "ANGLE" => Limit::Angle(p.f32("angle_limit")), "WEIGHT" => Limit::Weight, "VGROUP" => Limit::Group(p.str("vertex_group").into(), p.bool("invert_vertex_group")), _ => Limit::None },
            clamp: p.bool("use_clamp_overlap"), clamp_local: p.get(CLAMP_LOCAL).and_then(|v| v.as_bool()).unwrap_or(false), loop_slide: p.bool("loop_slide"), miter_outer: miter("miter_outer"), miter_inner: miter("miter_inner"), spread: p.f32("spread"), material: u32::try_from(p.i32("material")).ok(),
            harden_normals: p.bool("harden_normals"), mark_seam: p.bool("mark_seam"), mark_sharp: p.bool("mark_sharp"), strength: match p.str("face_strength_mode") { "FSTR_NEW" => FaceStrength::New, "FSTR_AFFECTED" => FaceStrength::Affected, "FSTR_ALL" => FaceStrength::All, _ => FaceStrength::None },
            cutoff: p.str("vmesh_method") == "CUTOFF", custom_profile, weight_edge: name("edge_weight", "bevel_weight_edge"), weight_vert: name("vertex_weight", "bevel_weight_vert"),
        })
    }
}

/// Face attribute with the strength each face has for the weighted normal modifier: -16384 weak, 0 medium, 16384 strong.
pub const FACE_STRENGTH: &str = "__mod_weightednormals_faceweight";

// ---------------------------------------------------------------- section curves

/// Section points for n segments as (x, y): the point is centre + x * (right - centre) + y * (left - centre), from right (1, 0) to left (0, 1).
struct Sections { r: f64, custom: Option<Vec<[f32; 2]>>, by_n: Vec<(usize, Vec<[f64; 2]>)> }
const SQUARE: f64 = 1e3;
impl Sections {
    fn new(profile: f32, custom: Option<Vec<[f32; 2]>>, seg: usize) -> Self {
        let p = profile as f64; let r = if p >= 0.999 { f64::INFINITY } else if p <= 0.001 { 0.0 } else { -std::f64::consts::LN_2 / p.sqrt().ln() };
        let mut s = Self { r, custom, by_n: vec![] }; let top = seg.next_power_of_two().max(4); let mut n = 2; s.add(seg); while n <= top { s.add(n); n *= 2; } s
    }
    fn add(&mut self, n: usize) { if !self.by_n.iter().any(|x| x.0 == n) { let v = self.make(n); self.by_n.push((n, v)); } }
    fn get(&self, n: usize) -> &[[f64; 2]] { self.by_n.iter().find(|x| x.0 == n).map_or(&[], |x| &x.1) }
    fn make(&self, n: usize) -> Vec<[f64; 2]> {
        if let Some(c) = &self.custom {
            let at: Vec<f64> = c.windows(2).scan(0.0, |s, w| { *s += ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64); Some(*s) }).collect(); let total = at.last().copied().unwrap_or(1.0).max(1e-12);
            return (0..=n).map(|i| {
                let d = total * i as f64 / n as f64; let k = at.partition_point(|&x| x < d).min(at.len() - 1); let a = if k == 0 { 0.0 } else { at[k - 1] }; let t = if at[k] > a { (d - a) / (at[k] - a) } else { 0.0 };
                let p = [0, 1].map(|j| c[k][j] as f64 * (1.0 - t) + c[k + 1][j] as f64 * t); [1.0 - p[0], p[1]]
            }).collect();
        }
        if n == 1 { return vec![[1.0, 0.0], [0.0, 1.0]]; }
        if self.r == 2.0 || (self.r - 2.0).abs() < 1e-6 { return (0..=n).map(|i| { let a = std::f64::consts::FRAC_PI_2 * i as f64 / n as f64; [a.cos(), a.sin()] }).collect(); }
        if self.r == 1.0 || (self.r - 1.0).abs() < 1e-6 { return (0..=n).map(|i| { let a = i as f64 / n as f64; [1.0 - a, a] }).collect(); }
        if self.r > SQUARE { return (0..=n).map(|i| { let a = 2.0 * i as f64 / n as f64; if a <= 1.0 { [1.0, a] } else { [2.0 - a, 1.0] } }).collect(); }
        // Even chords along the curve: step with a trial length, then find the length whose last step ends on the far side.
        let point = |t: f64| -> [f64; 2] {
            if self.r < 1e-3 { return if t < 0.5 { [1.0 - 2.0 * t, 0.0] } else { [0.0, 2.0 * t - 1.0] }; }
            let a = std::f64::consts::FRAC_PI_2 * t; [a.cos().max(0.0).powf(2.0 / self.r), a.sin().max(0.0).powf(2.0 / self.r)]
        };
        let dist = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let step = |t0: f64, h: f64| { let p = point(t0); if dist(p, point(1.0)) <= h { return 1.0 + h - dist(p, point(1.0)); } let (mut lo, mut hi) = (t0, 1.0); for _ in 0..50 { let m = 0.5 * (lo + hi); if dist(p, point(m)) < h { lo = m; } else { hi = m; } } hi };
        let (mut lo, mut hi) = (0.0, 2.0); for _ in 0..60 { let h = 0.5 * (lo + hi); let (mut t, mut k) = (0.0, 0); while k < n && t < 1.0 { t = step(t, h); k += 1; } if t >= 1.0 { hi = h; } else { lo = h; } }
        let mut out = vec![[1.0, 0.0]]; let mut t = 0.0; for _ in 1..n { t = step(t, hi).min(1.0); out.push(point(t)); } out.push([0.0, 1.0]); out
    }
}

// ---------------------------------------------------------------- rings

/// An edge at a vertex, seen from it. `wl`, `wr`: offsets into the faces on its left (anticlockwise) and right.
#[derive(Clone, Copy, Debug)]
struct Spoke { e: u32, dir: DVec3, len: f64, bev: bool, wl: f64, wr: f64 }
/// The faces round a vertex as one fan, anticlockwise from outside; corner i lies between spokes i and i + 1.
#[derive(Clone, Debug)]
struct Fan { v: u32, closed: bool, spokes: SmallVec<[Spoke; 6]>, corners: SmallVec<[u32; 6]> }
/// What runs from one ring point to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side { /// Across this bevelled spoke.
    Profile(u32), /// A curve or line in a face, its middle control point relative to the vertex.
    Arc(DVec3), Line, /// Along an open border.
    Gap }
/// The replacement for a fan's vertex. Points are offsets from the vertex at full width.
struct Ring {
    pts: SmallVec<[DVec3; 8]>, sides: SmallVec<[Side; 8]>,
    /// Ring span (first, last) that takes the vertex's place in each corner's face, walked from last to first.
    span: SmallVec<[(u32, u32); 6]>, /// One bevelled edge that ends on the face opposite: its section runs along that face.
    into_face: bool,
}

fn meet(d1: DVec3, w1: f64, d2: DVec3, w2: f64, n: DVec3) -> DVec3 {
    // x lies w1 to the left of the line along d1 and w2 to the right of the one along d2, in the plane nearest both.
    let c = d1.cross(d2); let l = c.length();
    // Nearly one line: its direction says nothing about the plane, so the face's normal does.
    // Nearly straight on in a bent face, the two edges' own plane may stand across the face: then the face's counts.
    if l < 0.02 || (l < 0.2 && c.dot(n).abs() < 0.5 * l) { let (p1, p2) = (n.cross(d1).normalize_or_zero(), d2.cross(n).normalize_or_zero()); return if d1.dot(d2) < 0.0 { (p1 * w1 + p2 * w2) * 0.5 } else { d1 * w1.max(w2) }; }
    let n = c * (1.0 / l) * if c.dot(n) < 0.0 { -1.0 } else { 1.0 }; let (p1, p2) = (n.cross(d1), d2.cross(n));
    // x = a d1 + b d2: x.p1 = b d2.p1 = w1, x.p2 = a d1.p2 = w2.
    d1 * (w2 / d1.dot(p2)) + d2 * (w1 / d2.dot(p1))
}
/// Where the line `w` from `d` crosses the edge `on`.
fn slide(d: DVec3, w: f64, on: DVec3) -> f64 { let s = d.cross(on).length(); if s < 1e-3 { w } else { w / s } }

/// The same as a point; an edge that nearly runs along `d` is left alone and the point stands off square, `n` being the normal of the face between and `side` 1 to the left of `d`.
fn off(d: DVec3, w: f64, on: DVec3, n: DVec3, side: f64) -> DVec3 { let s = d.cross(on).length(); if s < 0.05 { n.cross(d).normalize_or_zero() * (w * side) } else { on * (w / s) } }

struct Job<'a> { m: &'a Mesh, o: &'a BevelParams, normals: Vec<Vec3>, sections: Sections, seg: usize }

impl Job<'_> {
    fn p(&self, v: u32) -> DVec3 { self.m.positions[v as usize].as_dvec3() }

    fn ring(&self, f: &Fan) -> Ring {
        let n = f.spokes.len(); let s = &f.spokes; let nc = f.corners.len(); let mut r = Ring { pts: SmallVec::new(), sides: SmallVec::new(), span: SmallVec::from_elem((0, 0), nc), into_face: false };
        let normal = |c: usize| self.normals[f.corners[c] as usize].as_dvec3();
        if self.o.vertices {
            for (i, x) in s.iter().enumerate() { r.pts.push(x.dir * x.wl); r.sides.push(if i < nc { Side::Arc(DVec3::ZERO) } else { Side::Gap }); if i < nc { r.span[i] = (i as u32, ((i + 1) % n) as u32); } }
            if f.closed && n > 0 && let Some(l) = r.span.last_mut() { *l = (n as u32 - 1, n as u32); }
            return r;
        }
        let bev: SmallVec<[usize; 6]> = (0..n).filter(|&i| s[i].bev).collect(); let k = bev.len();
        for q in 0..k {
            let (a, b) = (bev[q], bev[(q + 1) % k]); let between = if q + 1 < k { b - a - 1 } else { b + n - a - 1 }; let at = |i: usize| (a + i) % n;
            let open = !f.closed && q + 1 == k; let first = r.pts.len() as u32; let set = |r: &mut Ring, i: usize, x: (u32, u32)| r.span[at(i)] = (first + x.0, first + x.1);
            if open {
                // From the last bevelled edge to the border, across the gap, from the border to the first one.
                let left = n - 1 - a; let right = b;
                if left > 0 { r.pts.push(off(s[a].dir, s[a].wl, s[n - 1].dir, normal(a), 1.0)); r.sides.push(Side::Gap); for i in 0..left { set(&mut r, i, (0, 0)); } }
                if right > 0 { let j = (left > 0) as u32; r.pts.push(off(s[b].dir, s[b].wr, s[0].dir, normal(b - 1), -1.0)); r.sides.push(Side::Gap); for i in 0..right { r.span[i] = (first + j, first + j); } }
                if let Some(l) = r.sides.last_mut() { *l = Side::Profile(b as u32); }
                continue;
            }
            if k == 1 {
                match between {
                    0 => { r.pts.push(DVec3::ZERO); r.sides.push(Side::Line); }
                    1 => {
                        // Two edges, two faces: the section ends across both, and a triangle runs out along the other edge.
                        let (w, m) = (s[a], s[at(1)]);
                        r.pts.push(normal(at(0)).cross(w.dir).normalize_or_zero() * w.wl); r.sides.push(Side::Line); r.pts.push(m.dir * w.wl.max(w.wr).min(m.len)); r.sides.push(Side::Line);
                        r.pts.push(w.dir.cross(normal(at(1))).normalize_or_zero() * w.wr); r.sides.push(Side::Profile(a as u32)); set(&mut r, 0, (0, 1)); set(&mut r, 1, (1, 2));
                    }
                    _ => {
                        let w = s[a];
                        for i in 1..=between { let x = s[at(i)].dir; r.pts.push(if i == 1 { off(w.dir, w.wl, x, normal(a), 1.0) } else if i == between { off(w.dir, w.wr, x, normal(at(between)), -1.0) } else { x * ((w.wl + w.wr) * 0.5) }); r.sides.push(Side::Line); }
                        if let Some(l) = r.sides.last_mut() { *l = Side::Profile(a as u32); }
                        set(&mut r, 0, (0, 0)); for i in 1..between { set(&mut r, i, (i as u32 - 1, i as u32)); } set(&mut r, between, (between as u32 - 1, between as u32 - 1));
                        r.into_face = between == 2;
                    }
                }
                continue;
            }
            let (ea, eb) = (s[a], s[b]);
            if between == 0 {
                let nf = normal(a); let turn = ea.dir.cross(eb.dir).dot(nf); let x = meet(ea.dir, ea.wl, eb.dir, eb.wr, nf); let cos = ea.dir.dot(eb.dir);
                let reflex = turn < -1e-4; let kind = if k < 3 { Miter::Sharp } else if reflex { self.o.miter_outer } else if turn > 1e-4 && cos > -0.9995 { if self.o.miter_inner == Miter::Arc { Miter::Arc } else { Miter::Sharp } } else { Miter::Sharp };
                if kind == Miter::Sharp { r.pts.push(x); r.sides.push(Side::Line); set(&mut r, 0, (0, 0)); }
                else {
                    let (p1, p2) = (nf.cross(ea.dir).normalize_or_zero(), eb.dir.cross(nf).normalize_or_zero());
                    let more = if self.o.miter_inner == Miter::Arc { self.o.spread as f64 } else { 0.0 };
                    if reflex {
                        let (y1, y2) = (ea.dir * (ea.wl + more) + p1 * ea.wl, eb.dir * (eb.wr + more) + p2 * eb.wr);
                        if kind == Miter::Patch { r.pts.extend([y1, x, y2]); r.sides.extend([Side::Line, Side::Line, Side::Line]); set(&mut r, 0, (0, 2)); } else { r.pts.extend([y1, y2]); r.sides.extend([Side::Arc(x), Side::Line]); set(&mut r, 0, (0, 1)); }
                    } else {
                        let d = self.o.spread as f64; r.pts.extend([x + ea.dir * d, x + eb.dir * d]); r.sides.extend([Side::Arc(x), Side::Line]); set(&mut r, 0, (0, 1));
                    }
                }
            } else {
                // The point slides along a single edge between, unless that edge nearly runs along one of the bevelled ones.
                let on = s[at(1)].dir; let good = |d: DVec3| d.cross(on).length() > 0.1736; let turn = |c: usize, a: DVec3, b: DVec3| a.cross(b).dot(normal(at(c))) > 0.0; let one = between == 1 && self.o.loop_slide && good(ea.dir) && good(eb.dir);
                let x = if one { on * (0.5 * (if turn(0, ea.dir, on) { slide(ea.dir, ea.wl, on) } else { ea.wl } + if turn(1, on, eb.dir) { slide(eb.dir, eb.wr, on) } else { eb.wr })) } else {
                    let (n1, n2) = (normal(a), normal(at(between))); let sum = (0..=between).map(|i| normal(at(i))).fold(DVec3::ZERO, |a, b| a + b).normalize_or(n1);
                    // Edges that stand out of the bevelled ones' plane hold the point near themselves.
                    if n1.dot(n2) < 0.9 { (1..=between).map(|i| s[at(i)].dir).fold(DVec3::ZERO, |a, b| a + b).normalize_or(on) * (0.5 * (ea.wl + eb.wr)) }
                    else if ea.dir.cross(eb.dir).length() < 1e-3 { (n1.cross(ea.dir).normalize_or_zero() * ea.wl + eb.dir.cross(n2).normalize_or_zero() * eb.wr) * 0.5 } else { meet(ea.dir, ea.wl, eb.dir, eb.wr, sum) }
                };
                // Seen as one corner with the edge between, a reflex one is mitred too; the edge then runs to the nearer end.
                let round: f64 = (0..=between).map(|i| { let (a, b) = (s[at(i)].dir, s[at(i + 1)].dir); let t = a.cross(b).dot(normal(at(i))).atan2(a.dot(b)); if t < 0.0 { t + std::f64::consts::TAU } else { t } }).sum();
                if k > 2 && self.o.miter_outer != Miter::Sharp && round > std::f64::consts::PI + 0.035 {
                    let more = if self.o.miter_inner == Miter::Arc { self.o.spread as f64 } else { 0.0 }; let across = |d: DVec3| x - d * x.dot(d);
                    let (y1, y2) = (ea.dir * (ea.wl + more) + across(ea.dir), eb.dir * (eb.wr + more) + across(eb.dir));
                    let patch = self.o.miter_outer == Miter::Patch; if patch { r.pts.extend([y1, x, y2]); r.sides.extend([Side::Line, Side::Line, Side::Line]); } else { r.pts.extend([y1, y2]); r.sides.extend([Side::Arc(x), Side::Line]); }
                    let (end, stop) = if patch { (1, 2) } else { ((on.angle_between(y1) > on.angle_between(y2)) as u32, 1) };
                    for i in 0..=between { set(&mut r, i, (if i == 0 { 0 } else { end }, if i == between { stop } else { end })); }
                } else { r.pts.push(x); r.sides.push(Side::Line); for i in 0..=between { set(&mut r, i, (0, 0)); } }
            }
            if let Some(l) = r.sides.last_mut() { *l = Side::Profile(b as u32); }
        }
        // Without the clamp nothing else stops two edges at a needle's angle from meeting far beyond the shape.
        if !self.o.clamp { let far = s.iter().map(|s| s.len).fold(0.0, f64::max); for p in &mut r.pts { let l = p.length(); if l > far { *p *= far / l; } } }
        r
    }
}

/// The largest factor up to 1 at which no edge of any face has turned round. Points move along straight lines, so each edge gives one bound.
/// The edges that are too short for the bevels at their ends: (share of the width they allow, edge, the fans at both ends).
fn clamps(job: &Job, fans: &[Fan], rings: &[Ring], fan_at: &[u32]) -> Vec<(f64, u32, [u32; 2])> {
    let m = job.m;
    // Points that meet exactly would leave edges without length: they stop just before, by what single precision can tell apart.
    let gap = m.positions.iter().fold(0.0f32, |a, p| a.max(p.abs().max_element())) as f64 * 2e-6;
    (0..m.faces_len()).into_par_iter().with_min_len(256).flat_map_iter(|f| {
        let r = m.face(f); let mut out: SmallVec<[(f64, u32, [u32; 2]); 4]> = SmallVec::new();
        for c in r.clone() {
            let d = if c + 1 == r.end { r.start } else { c + 1 }; if fan_at[c] == NONE && fan_at[d] == NONE { continue; }
            let end = |c: usize, last: bool| -> DVec3 { let x = fan_at[c]; if x == NONE { return DVec3::ZERO; } let (fan, ring) = (&fans[x as usize], &rings[x as usize]); let i = fan.corners.iter().position(|&k| k as usize == c).unwrap_or(0); let s = ring.span[i]; ring.pts[(if last { s.0 } else { s.1 }) as usize % ring.pts.len()] };
            let (a, b) = (job.p(m.corner_vert[c]), job.p(m.corner_vert[d])); let l = a.distance(b); if l == 0.0 { continue; } let dir = (b - a) / l;
            let mut shrink = (end(c, true) - end(d, false)).dot(dir);
            // The offset lines within this face use up the edge from both ends, whether or not the points stay on it.
            if !job.o.vertices {
                let into = |c: usize| -> f64 { let e = m.corner_edge[c]; for (k, right) in [(c, false), (if c + 1 == r.end { r.start } else { c + 1 }, true)] { let x = fan_at[k]; if x == NONE { continue; } let f = &fans[x as usize]; let i = f.corners.iter().position(|&q| q as usize == k).unwrap_or(0); let s = &f.spokes[if right { (i + 1) % f.spokes.len() } else { i }]; if s.e == e { return if !s.bev { 0.0 } else if right { s.wr } else { s.wl }; } } 0.0 };
                let (before, after) = (if c == r.start { r.end - 1 } else { c - 1 }, d); let (kb, n) = (into(c), job.normals[c].as_dvec3());
                let used = |to: DVec3, along: DVec3, k: f64| -> f64 { if k + kb <= 0.0 { return 0.0; } let l = to.length(); if l == 0.0 { return 0.0; } let to = to / l; let (cos, sin) = (to.dot(along), to.cross(along).dot(n)); if sin.abs() < 1e-4 { return 0.0; } (k + kb * cos) / sin };
                let (p, q) = (job.p(m.corner_vert[before]), job.p(m.corner_vert[if after + 1 == r.end { r.start } else { after + 1 }]));
                let (x, y) = (-used(p - a, dir, into(before)), used(q - b, -dir, into(after)));
                // Between two reflex corners the points move apart; Blender still allows them half the edge each, and so do we.
                let reflex = |a: DVec3, b: DVec3| a.cross(b).dot(n) < 0.0;
                shrink = shrink.max(if reflex(dir, p - a) && reflex(q - b, -dir) { -x - y } else { x + y });
            }
            if shrink > 1e-12 { let t = (l - gap.min(l * 0.5)) / shrink; if t < 1.0 { out.push((t, m.corner_edge[c], [fan_at[c], fan_at[d]])); } }
        }
        out
    }).collect()
}

// ---------------------------------------------------------------- patches

/// Weight of the old middle point at a valence n, from the cubic of Sabin 1991 ("Cubic recursive division with bounded curvature"); 1/4 at 4.
fn sabin(n: usize) -> f64 {
    let k = (std::f64::consts::PI / n as f64).cos(); let mut x = 2.0f64; for _ in 0..60 { let f = x * x * x + (4.0 * k * k - 3.0) * x - 2.0 * k; x -= f / (3.0 * x * x + 4.0 * k * k - 3.0); }
    (k * x + 2.0 * k * k - 1.0) / (x * x * (k * x + 1.0))
}
/// A grid that fills a ring of n sides. Patch i starts at ring point i: `a` runs along side i, `b` back along side i - 1. `half`: size of a patch.
struct Grid { n: usize, seg: usize, p: Vec<DVec3>, centre: DVec3 }
impl Grid {
    fn half(&self) -> usize { self.seg / 2 }
    fn get(&self, i: usize, a: usize, b: usize) -> DVec3 {
        let h = self.half(); if a == h && b == h { return self.centre; }
        if a >= h { return self.get((i + 1) % self.n, b, self.seg - a); } if b > h { return self.get((i + self.n - 1) % self.n, self.seg - b, a); }
        self.p[(i * h + a) * (h + 1) + b]
    }
    /// One round of cubic subdivision. The sides are curves the surface passes through, so their points count as control points moved out by a sixth of the
    /// second difference; the new sides are read from `side(i, j, seg)`. Round the middle, Sabin's weights keep the curvature bounded. New points go through `snap`.
    fn refine(&self, side: &dyn Fn(usize, usize, usize) -> DVec3, snap: &dyn Fn(DVec3) -> DVec3) -> Grid {
        let (n, h, seg, old) = (self.n, self.seg, self.seg * 2, self.half()); let mut p = vec![DVec3::ZERO; n * h * (h + 1)];
        let mut c = Grid { n, seg: self.seg, p: self.p.clone(), centre: self.centre };
        let rim = |i: usize, j: usize| if j <= old { self.get(i, j, 0) } else { self.get((i + 1) % n, 0, self.seg - j) };
        for i in 0..n { for j in 1..self.seg { let q = rim(i, j) - (rim(i, j - 1) + rim(i, j + 1) - rim(i, j) * 2.0) / 6.0; if j < old { c.p[(i * old + j) * (old + 1)] = q; } else { c.p[((i + 1) % n * old) * (old + 1) + self.seg - j] = q; } } }
        let g = |i: usize, a: usize, b: usize| c.get(i, a, b); let face = |i: usize, a: usize, b: usize| (g(i, a, b) + g(i, a + 1, b) + g(i, a + 1, b + 1) + g(i, a, b + 1)) * 0.25;
        // On a patch's far rim the face beyond belongs to the patch before; `turn` gives a point's name there.
        let turn = |i: usize, a: usize, b: usize| ((i + n - 1) % n, self.seg - b, a);
        for i in 0..n { for a in 1..h { for b in 1..=h {
            p[(i * h + a) * (h + 1) + b] = snap({ let (x, y) = (a / 2, b / 2); match (a % 2, b % 2) {
                (1, 1) => face(i, x, y),
                (1, 0) => { let up = if y == old { let (j, u, v) = turn(i, x, y); face(j, u - 1, v) } else { face(i, x, y) }; (g(i, x, y) + g(i, x + 1, y) + face(i, x, y - 1) + up) * 0.25 }
                (0, 1) => (g(i, x, y) + g(i, x, y + 1) + face(i, x - 1, y) + face(i, x, y)) * 0.25,
                _ => {
                    let (fl, fr, up) = if y == old { let (j, u, v) = turn(i, x, y); (face(j, u - 1, v - 1), face(j, u - 1, v), g(j, u - 1, v)) } else { (face(i, x - 1, y), face(i, x, y), g(i, x, y + 1)) };
                    g(i, x, y) * 0.5 + (g(i, x - 1, y) + g(i, x + 1, y) + g(i, x, y - 1) + up + face(i, x - 1, y - 1) + face(i, x, y - 1) + fl + fr) / 16.0
                }
            } });
        } } for b in 1..=h { p[i * h * (h + 1) + b] = side((i + n - 1) % n, seg - b, seg); } for a in 0..h { p[(i * h + a) * (h + 1)] = side(i, a, seg); } }
        let gamma = sabin(n); let mean = |f: &dyn Fn(usize) -> DVec3| (0..n).map(f).fold(DVec3::ZERO, |a, b| a + b) / n as f64;
        let f = mean(&|i| face(i, old - 1, old - 1)); let e = (self.centre + mean(&|i| g(i, old, old - 1)) + f * 2.0) * 0.25;
        Grid { n, seg, p, centre: snap(self.centre * gamma + e - f * gamma) }
    }
    fn coarse(n: usize, side: &dyn Fn(usize, usize, usize) -> DVec3, centre: DVec3) -> Grid {
        let mut p = vec![DVec3::ZERO; n * 2]; for i in 0..n { p[i * 2] = side(i, 0, 2); p[i * 2 + 1] = side((i + n - 1) % n, 1, 2); } Grid { n, seg: 2, p, centre }
    }
    /// This grid read off at another number of segments. An odd size has no middle point; its patches run to (half, half).
    fn at_size(&self, seg: usize, f: &dyn Fn(DVec3) -> DVec3) -> Grid {
        let (k, h, half) = (self.seg as f64 / seg as f64, seg / 2, self.half()); let na = if seg % 2 == 1 { h + 1 } else { h }; let mut p = vec![DVec3::ZERO; self.n * na * (h + 1)];
        for i in 0..self.n { for a in 0..na { for b in 0..=h {
            let (x, y) = (a as f64 * k, b as f64 * k); let (s, t) = ((x as usize).min(half - 1), (y as usize).min(half - 1)); let (u, v) = (x - s as f64, y - t as f64);
            p[(i * na + a) * (h + 1) + b] = f(self.get(i, s, t) * ((1.0 - u) * (1.0 - v)) + self.get(i, s + 1, t) * (u * (1.0 - v)) + self.get(i, s + 1, t + 1) * (u * v) + self.get(i, s, t + 1) * ((1.0 - u) * v));
        } } }
        Grid { n: self.n, seg, p, centre: f(self.centre) }
    }
}

/// Everything a fan adds. `verts` start with the ring's points, then each side's inner samples, then the patch's.
#[derive(Default)]
struct Built { verts: Vec<DVec3>, /// The vertices between each side's ends, seg - 1 a side; NONE where it is a plain line. Sides may share vertices.
    between: Vec<u32>, polys: Vec<u32>, sizes: Vec<u32>, /// The ring point each polygon corner belongs to.
    owner: Vec<u32> }
impl Built {
    fn curved(&self, side: usize, seg: usize) -> bool { seg > 1 && self.between[side * (seg - 1)] != NONE }
    fn at(&self, side: usize, j: usize, seg: usize, n: usize) -> u32 { if j == 0 { side as u32 } else if j == seg { ((side + 1) % n) as u32 } else { self.between[side * (seg - 1) + j - 1] } }
}

impl Job<'_> {
    /// Control point of the section across spoke `i` from ring point x to y.
    fn control(&self, f: &Fan, ring: &Ring, octant: bool, i: usize, x: DVec3, y: DVec3, scale: f64) -> DVec3 {
        if ring.pts.len() == 2 || f.spokes.iter().filter(|s| s.bev).count() == 1 { return DVec3::ZERO; } if octant { let o = ring.pts.iter().fold(DVec3::ZERO, |a, b| a + *b) * 0.5 * scale; return x + y - o; }
        let d = f.spokes[i].dir; let m = d * (0.5 * (x.dot(d) + y.dot(d))); let n = f.spokes.len();
        // A flat fold bends about the point where its neighbours' offset lines cross it.
        if (x - m).cross(y - m).length() < 1e-4 * (x - m).length() * (y - m).length() { let q = &f.spokes[(i + 1) % n]; if q.bev { return d * (slide(q.dir, q.wr, d) * scale); } }
        m
    }
    fn curve(&self, x: DVec3, y: DVec3, m: DVec3, q: [f64; 2]) -> DVec3 {
        // A flat fold ending in a face keeps its line.
        if m == DVec3::ZERO && x.cross(y).length() < 1e-5 * x.length() * y.length() { return x + (y - x) * ((q[1] + 1.0 - q[0]) * 0.5); }
        let o = x + y - m; o + (x - o) * q[0] + (y - o) * q[1]
    }
    fn build(&self, f: &Fan, ring: &Ring, scale: f64) -> Built {
        let n = ring.pts.len(); let seg = self.seg; let pts: SmallVec<[DVec3; 8]> = ring.pts.iter().map(|p| *p * scale).collect(); let mut b = Built { verts: pts.to_vec(), between: vec![NONE; n * (seg - 1)], ..Default::default() };
        let closed_fill = n >= 3; let octant = self.octant(f, ring); let one = !self.o.vertices && f.spokes.iter().filter(|s| s.bev).count() == 1;
        let side = |i: usize, j: usize, of: usize| -> DVec3 {
            let (x, y) = (pts[i], pts[(i + 1) % n]); if j == 0 { return x; } if j == of { return y; }
            match ring.sides[i] {
                Side::Profile(s) => self.curve(x, y, self.control(f, ring, octant, s as usize, x, y, scale), self.sections.get(of)[j]),
                Side::Arc(c) => self.curve(x, y, c * scale, self.sections.get(of)[j]),
                Side::Gap if self.o.vertices => self.curve(x, y, DVec3::ZERO, self.sections.get(of)[j]),
                _ => x + (y - x) * (j as f64 / of as f64),
            }
        };
        if seg > 1 {
            let mirrored = !self.o.vertices && n == 2 && ring.sides.iter().all(|s| matches!(s, Side::Profile(_)));
            // A square section turned inward runs from each ring point straight to the corner's centre: neighbouring sides share that line.
            let inward = octant && self.sections.r == 0.0;
            for i in 0..n {
                let curved = match ring.sides[i] { Side::Profile(_) | Side::Arc(_) => true, Side::Gap => self.o.vertices && closed_fill, Side::Line => closed_fill && !one && !self.o.cutoff };
                if !curved { continue; }
                for j in 1..seg {
                    let known = if mirrored && i == 1 { b.between[seg - j - 1] } else if inward && 2 * j == seg && i > 0 { b.between[j - 1] } else if inward && i > 0 && 2 * j < seg { b.between[(i - 1) * (seg - 1) + seg - j - 1] } else if inward && i == n - 1 && 2 * j > seg { b.between[seg - j - 1] } else { NONE };
                    b.between[i * (seg - 1) + j - 1] = if known == NONE { b.verts.push(side(i, j, seg)); b.verts.len() as u32 - 1 } else { known };
                }
            }
            if inward { if seg % 2 == 1 { for i in 0..n { b.polys.push(b.between[i * (seg - 1) + seg / 2 - 1]); b.owner.push(i as u32); } b.sizes.push(n as u32); } return b; }
        }
        let at = |b: &Built, i: usize, j: usize| b.at(i, j, seg, n);
        if !closed_fill || ring.into_face { return b; }
        if one || seg == 1 || self.o.cutoff {
            if one && n == 3 && seg > 1 {
                // The section fans out to the point ahead.
                let (i, tip) = ring.sides.iter().position(|s| matches!(s, Side::Profile(_))).map_or((0, 1), |i| (i, ((i + 2) % n) as u32));
                for j in 0..seg { let t = [at(&b, i, j), at(&b, i, j + 1), tip]; b.polys.extend(t); b.owner.extend([if 2 * j < seg { i as u32 } else { ((i + 1) % n) as u32 }; 3]); b.sizes.push(3); } return b;
            }
            if self.o.cutoff && !one && seg > 1 && !self.o.vertices {
                // Each section is closed flat; the caps share the point nearest all their planes.
                let (mut q, mut r) = (glam::DMat3::from_diagonal(DVec3::splat(1e-9)), DVec3::ZERO);
                for i in 0..n { if let Side::Profile(s) = ring.sides[i] { let d = f.spokes[s as usize].dir; let t = 0.5 * d.dot(pts[i] + pts[(i + 1) % n]); q += glam::DMat3::from_cols(d * d.x, d * d.y, d * d.z); r += d * t; } }
                let mean = pts.iter().fold(DVec3::ZERO, |a, b| a + *b) / n as f64; let far = pts.iter().map(|p| p.length()).fold(0.0, f64::max); let tip = q.inverse() * r; let tip = if tip.is_finite() && tip.length() <= 3.0 * far { tip } else { mean };
                b.verts.push(tip); let tip = b.verts.len() as u32 - 1;
                for i in 0..n { let end = if b.curved(i, seg) { seg } else { 1 }; for j in 0..=end { let v = if j == end { ((i + 1) % n) as u32 } else { at(&b, i, j) }; b.polys.push(v); b.owner.push(i as u32); } b.polys.push(tip); b.owner.push(i as u32); b.sizes.push(end as u32 + 2); } return b;
            }
            let mut k = 0; for i in 0..n { let end = if b.curved(i, seg) { seg } else { 1 }; for j in 0..end { let v = at(&b, i, j); b.polys.push(v); b.owner.push(if 2 * j <= seg { i as u32 } else { ((i + 1) % n) as u32 }); k += 1; } } b.sizes.push(k); return b;
        }
        let top = seg.next_power_of_two().max(4); let grid = self.fill(f, ring, &pts, &side, top);
        // Inner vertices, then the quads of each patch.
        let h = seg / 2; let odd = seg % 2 == 1; let (na, nb) = if odd { (h, h) } else { (h - 1, h) }; let base = b.verts.len() as u32;
        for i in 0..n { for a in 1..=na { for c in 1..=nb { b.verts.push(if odd { grid.p[(i * (h + 1) + a) * (h + 1) + c] } else { grid.get(i, a, c) }); } } } let mid = b.verts.len() as u32; if !odd { b.verts.push(grid.centre); }
        let id = |b: &Built, i: usize, a: usize, c: usize| -> u32 {
            let (i, a, c) = if !odd { if a == h && c == h { return mid; } if a == h { ((i + 1) % n, c, h) } else { (i, a, c) } } else { (i, a, c) };
            if c == 0 { at(b, i, a) } else if a == 0 { at(b, (i + n - 1) % n, seg - c) } else { base + ((i * na + a - 1) * nb + c - 1) as u32 }
        };
        for i in 0..n {
            for a in 0..h { for c in 0..h { let q = [id(&b, i, a, c), id(&b, i, a + 1, c), id(&b, i, a + 1, c + 1), id(&b, i, a, c + 1)]; b.polys.extend(q); b.owner.extend([i as u32; 4]); b.sizes.push(4); } }
            if odd { let j = (i + 1) % n; for c in 0..h { let q = [id(&b, i, h, c), id(&b, j, c, h), id(&b, j, c + 1, h), id(&b, i, h, c + 1)]; b.polys.extend(q); b.owner.extend([i as u32; 4]); b.sizes.push(4); } }
        }
        if odd { for i in 0..n { let v = id(&b, i, h, h); b.polys.push(v); b.owner.push(0); } b.sizes.push(n as u32); }
        b
    }
    /// How far the first middle point lies from the ring's mean toward the vertex; measured from Blender's results.
    fn fullness(&self) -> f64 { let p = self.o.profile as f64; if (p - 0.5).abs() < 1e-6 { if self.seg % 2 == 1 { 0.642 } else { 0.559 } } else if (p - 0.25).abs() < 1e-6 { 0.0 } else { 2.4506 * p - 0.6265 } }
    /// Three evenly bevelled edges of an ordinary corner: the patch is an octant of a superellipsoid.
    fn octant(&self, f: &Fan, ring: &Ring) -> bool {
        if self.o.vertices || ring.pts.len() != 3 || !f.closed || f.spokes.len() != 3 || self.sections.custom.is_some() || !f.spokes.iter().all(|s| s.bev && (s.wl - f.spokes[0].wl).abs() < 1e-6 * s.wl && (s.wr - s.wl).abs() < 1e-6 * s.wl) { return false; }
        let n = |i: usize| self.normals[f.corners[i] as usize].as_dvec3(); let a: [f64; 3] = [0, 1, 2].map(|i: usize| { let (x, y) = (n((i + 2) % 3), n(i)); let c = x.cross(y); c.length().atan2(x.dot(y)) * c.dot(f.spokes[i].dir).signum() });
        let q = std::f64::consts::FRAC_PI_4; let t: f64 = a.iter().sum(); (t.abs() - 6.0 * q).abs() <= q + 1e-9 && a.iter().all(|x| x.abs() >= q - 1e-6 && x.abs() <= 3.0 * q + 1e-6)
    }
    fn fill(&self, f: &Fan, ring: &Ring, pts: &[DVec3], side: &dyn Fn(usize, usize, usize) -> DVec3, top: usize) -> Grid {
        let n = pts.len(); let r = self.sections.r; let plain = |p: DVec3| p;
        if self.octant(f, ring) {
            // The affine image of a cube's corner: the vertex goes to (1, 1, 1), the ring to the axes.
            let o = (pts[0] + pts[1] + pts[2]) * 0.5;
            {
                let ax = [pts[0] - o, pts[1] - o, pts[2] - o]; let lift = |p: DVec3| if r > SQUARE { p / p.abs().max_element().max(1e-12) } else { let s = p.abs().to_array().iter().map(|x| x.powf(r)).sum::<f64>(); p * s.powf(-1.0 / r) };
                let unit = |i: usize, j: usize, of: usize| { let q = self.sections.get(of)[j]; let mut v = [0.0; 3]; v[i] = q[0]; v[(i + 1) % 3] = q[1]; DVec3::from(v) };
                let mut g = Grid::coarse(3, &unit, lift(DVec3::ONE)); while g.seg < top { g = g.refine(&unit, &lift); }
                let map = |p: DVec3| o + ax[0] * p.x + ax[1] * p.y + ax[2] * p.z;
                if g.seg != self.seg { return g.at_size(self.seg, &|p| map(lift(p))); } g.centre = map(g.centre); for p in &mut g.p { *p = map(*p); } return g;
            }
        }
        let mean = |f: &dyn Fn(usize) -> DVec3| (0..n).map(f).fold(DVec3::ZERO, |a, b| a + b) / n as f64; let b = mean(&|i| pts[i]);
        let mut g = Grid::coarse(n, side, b * (1.0 - self.fullness())); while g.seg < top { g = g.refine(side, &plain); } if g.seg == self.seg { g } else { g.at_size(self.seg, &plain) }
    }
}

// ---------------------------------------------------------------- the whole mesh

/// Weights of a face's corners that give the value at `x` from corner `c`, taking the data as linear over the corner's plane.
fn linear_at(m: &Mesh, r: std::ops::Range<usize>, c: usize, x: DVec3) -> Mix {
    let n = r.len(); let k = c - r.start; let p = |i: usize| m.positions[m.corner_vert[r.start + i % n] as usize].as_dvec3(); let o = p(k);
    let solve = |i: usize, j: usize| -> Option<Mix> {
        let (a, b) = (p(i) - o, p(j) - o); let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b)); let det = aa * bb - ab * ab; if det <= 1e-6 * aa * bb || det == 0.0 { return None; }
        let (xa, xb) = (x.dot(a), x.dot(b)); let (s, t) = ((xa * bb - xb * ab) / det, (xb * aa - xa * ab) / det);
        Some(Mix::from_slice(&[(c as u32, (1.0 - s - t) as f32), ((r.start + i % n) as u32, s as f32), ((r.start + j % n) as u32, t as f32)]))
    };
    if x == DVec3::ZERO { return Mix::from_slice(&[(c as u32, 1.0)]); }
    // Neighbours first; along a straight side, the farthest corner off the line.
    solve(k + 1, k + n - 1).or_else(|| (2..n - 1).filter_map(|j| { let (a, b) = (p(k + 1) - o, p(k + j) - o); let s = a.cross(b).length_squared() / (a.length_squared() * b.length_squared()).max(1e-300); Some((s, solve(k + 1, k + j)?)) }).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)).unwrap_or_else(|| Mix::from_slice(&[(c as u32, 1.0)]))
}
fn blend(parts: &[(&Mix, f32)]) -> Mix {
    let mut o = Mix::new(); for (m, w) in parts { for &(i, k) in m.iter() { match o.iter_mut().find(|x| x.0 == i) { Some(x) => x.1 += k * w, None => o.push((i, k * w)) } } } o
}

/// Width factor of each edge (vertices bevelled: of each vertex); 0 leaves it alone.
fn factors(m: &Mesh, o: &BevelParams, ec: &[([u32; 2], u32)], normals: &[Vec3], face_of: &[u32]) -> Vec<f32> {
    if o.vertices {
        return match &o.limit { Limit::None | Limit::Angle(_) => vec![1.0; m.verts_len()], Limit::Weight => m.floats(&o.weight_vert, Domain::Point).map(|v| v.to_vec()).unwrap_or_else(|| vec![0.0; m.verts_len()]), Limit::Group(n, i) => group(m, n, *i).unwrap_or_else(|| vec![1.0; m.verts_len()]), Limit::Given(v) => v.clone() };
    }
    let w = if let Limit::Group(n, i) = &o.limit { group(m, n, *i) } else { None }; let we = if o.limit == Limit::Weight { m.floats(&o.weight_edge, Domain::Edge) } else { None };
    m.edges.par_iter().enumerate().with_min_len(1024).map(|(e, v)| {
        let ([a, b], n) = ec[e]; if n != 2 || m.corner_vert[a as usize] == m.corner_vert[b as usize] { return 0.0; }
        match &o.limit {
            Limit::None => 1.0, Limit::Weight => we.map_or(0.0, |w| w[e]), Limit::Given(w) => w.get(e).copied().unwrap_or(0.0),
            Limit::Group(..) => w.as_ref().map_or(1.0, |w| if v.iter().all(|&v| w[v as usize] >= 0.5) { 1.0 } else { 0.0 }),
            Limit::Angle(l) => { let (x, y) = (normals[face_of[a as usize] as usize].as_dvec3(), normals[face_of[b as usize] as usize].as_dvec3()); if x.cross(y).length().atan2(x.dot(y)) > *l as f64 + 1e-6 { 1.0 } else { 0.0 } }
        }
    }).collect()
}

/// Partners of the corners on edges with more than two faces: the two faces that bound one wedge of the solid belong together, so that parts
/// that only touch along an edge stay closed when it opens.
fn wedges(m: &Mesh, ec: &[([u32; 2], u32)], normal: &[Vec3], face_of: &[u32]) -> std::collections::HashMap<u32, u32> {
    let mut out = std::collections::HashMap::new(); if ec.iter().all(|x| x.1 <= 2) { return out; }
    let mut at: std::collections::BTreeMap<u32, Vec<u32>> = Default::default(); for (c, &e) in m.corner_edge.iter().enumerate() { if ec[e as usize].1 > 2 { at.entry(e).or_default().push(c as u32); } }
    for (e, cs) in at {
        let [a, b] = m.edges[e as usize]; let d = (m.positions[b as usize] - m.positions[a as usize]).as_dvec3().normalize_or_zero(); let x = if d == DVec3::ZERO { DVec3::X } else { d.any_orthonormal_vector() }; let y = d.cross(x);
        // Seen along the edge, the solid lies before a face that walks it forward and after one that walks it back.
        let mut l: Vec<(f64, bool, u32)> = cs.iter().map(|&c| { let fwd = m.corner_vert[c as usize] == a; let t = normal[face_of[c as usize] as usize].as_dvec3().cross(if fwd { d } else { -d }); let k = t.dot(y).atan2(t.dot(x)); ((k * 1e5).round() / 1e5, fwd, c) }).collect();
        l.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.cmp(&q.1)).then(p.2.cmp(&q.2))); const FLAT: f64 = 1e-5 - std::f64::consts::PI; if l.len() > 1 && l[0].0 <= FLAT { let k = l.iter().take_while(|x| x.0 <= FLAT).count(); l.rotate_left(k); }
        let (mut depth, mut low, mut start) = (0i32, 0i32, 0usize); for (i, x) in l.iter().enumerate() { depth += if x.1 { -1 } else { 1 }; if depth < low { low = depth; start = i + 1; } } if depth != 0 { continue; }
        let n = l.len(); let mut open: Vec<u32> = vec![]; for i in 0..n { let x = l[(start + i) % n]; if !x.1 { open.push(x.2); } else if let Some(o) = open.pop() { out.insert(o, x.2); out.insert(x.2, o); } }
    }
    out
}

pub fn bevel(m: &Mesh, o: &BevelParams) -> Result<Mesh> { Ok(bevel_report(m, o)?.0) }
/// `bevel`, and what the clamp did.
pub fn bevel_report(m: &Mesh, o: &BevelParams) -> Result<(Mesh, BevelReport)> {
    let mut report = BevelReport { width: o.width, used: o.width, local: o.clamp_local, ..Default::default() }; let out = run(m, o, &mut report)?; Ok((out, report))
}
fn run(m: &Mesh, o: &BevelParams, report: &mut BevelReport) -> Result<Mesh> {
    if !o.width.is_finite() { return Err(XenError::invalid("bevel width is not a number")); } if o.segments > 1000 { return Err(XenError::invalid(format!("bevel segments {} is over 1000", o.segments))); }
    if o.width <= 0.0 || m.faces_len() == 0 { return Ok(m.clone()); }
    let (nc, seg) = (m.corners_len(), o.segments as usize); let fnormal = m.face_normals(); let ring_of = Rings::new(m); let ec = m.edge_corners();
    let factor = factors(m, o, &ec, &fnormal, &ring_of.face_of); if !factor.iter().any(|&f| f > 0.0) { return Ok(m.clone()); }
    // The corner across each corner's edge, where the surface goes on.
    let paired = wedges(m, &ec, &fnormal, &ring_of.face_of);
    let twin = |c: u32| -> u32 { let ([a, b], n) = ec[m.corner_edge[c as usize] as usize]; if n > 2 { return paired.get(&c).copied().unwrap_or(NONE); } if n != 2 || m.corner_vert[a as usize] == m.corner_vert[b as usize] { NONE } else if a == c { b } else { a } };
    let mut touched = vec![false; m.verts_len()]; if o.vertices { for (t, f) in touched.iter_mut().zip(&factor) { *t = *f > 0.0; } } else { for (e, f) in m.edges.iter().zip(&factor) { if *f > 0.0 { touched[e[0] as usize] = true; touched[e[1] as usize] = true; } } }
    let vc = vert_corners(m); let list: Vec<u32> = (0..m.verts_len() as u32).filter(|&v| touched[v as usize]).collect();
    let vn = if o.vertices && matches!(o.offset, OffsetType::Width | OffsetType::Depth) { m.vertex_normals() } else { vec![] };
    let width = o.width as f64;
    let spoke = |v: u32, e: u32, left: u32, right: u32| -> Spoke {
        let d = m.positions[(m.edges[e as usize][0] ^ m.edges[e as usize][1] ^ v) as usize].as_dvec3() - m.positions[v as usize].as_dvec3(); let len = d.length(); let dir = if len > 0.0 { d / len } else { DVec3::X };
        if o.vertices {
            let w = width * factor[v as usize] as f64; let a = || vn[v as usize].as_dvec3().dot(-dir).clamp(-1.0, 1.0);
            let w = match o.offset { OffsetType::Percent => len * w / 100.0, OffsetType::Width => { let c = a(); w / (2.0 * (1.0 - c * c).sqrt().max(1e-3)) } OffsetType::Depth => w / a().abs().max(1e-3), _ => w };
            return Spoke { e, dir, len, bev: false, wl: w, wr: w };
        }
        let f = factor[e as usize] as f64; if f <= 0.0 { return Spoke { e, dir, len, bev: false, wl: 0.0, wr: 0.0 }; } let w = width * f;
        // Width and depth of the new face, for the angle between the two faces.
        let half = || { let (x, y) = (fnormal[ring_of.face_of[left as usize] as usize].as_dvec3(), fnormal[ring_of.face_of[right as usize] as usize].as_dvec3()); 0.5 * (std::f64::consts::PI - x.cross(y).length().atan2(x.dot(y))) };
        // Percent and absolute measure along the next edge of each face.
        let along = |to: DVec3, percent: bool| { let l = to.length(); let s = if l > 0.0 { dir.cross(to / l).length() } else { 0.0 }; s * if percent { l * w / 100.0 } else { w } };
        let (wl, wr) = match o.offset {
            OffsetType::Offset => (w, w), OffsetType::Width => { let x = w / (2.0 * half().sin().max(1e-3)); (x, x) } OffsetType::Depth => { let x = w / half().cos().max(1e-3); (x, x) }
            t => { let p = |c: u32| m.positions[m.corner_vert[c as usize] as usize].as_dvec3(); (along(p(ring_of.prev(left)) - p(left), t == OffsetType::Percent), { let r = ring_of.next(right); along(p(ring_of.next(r)) - p(r), t == OffsetType::Percent) }) }
        };
        Spoke { e, dir, len, bev: true, wl, wr }
    };
    let fans: Vec<Fan> = list.par_iter().with_min_len(64).flat_map_iter(|&v| {
        let all = vc.get(v as usize); let mut left: SmallVec<[u32; 8]> = SmallVec::from_slice(all); let mut out: SmallVec<[Fan; 1]> = SmallVec::new();
        while let Some(&s) = left.first() {
            // Back to the border, if there is one, then once round.
            let mut first = s; let mut closed = false; for _ in 0..all.len() { let t = twin(first); if t == NONE { break; } let p = ring_of.next(t); if p == s { closed = true; break; } first = p; } if closed { first = s; }
            let mut corners: SmallVec<[u32; 6]> = SmallVec::new(); let mut c = first;
            loop { corners.push(c); left.retain(|x| *x != c); let t = twin(ring_of.prev(c)); if t == NONE || t == first || corners.len() > all.len() { break; } c = t; }
            let mut spokes: SmallVec<[Spoke; 6]> = corners.iter().map(|&c| { let t = twin(c); spoke(v, m.corner_edge[c as usize], c, t) }).collect();
            if !closed { let e = m.corner_edge[ring_of.prev(corners[corners.len() - 1]) as usize]; spokes.push(spoke(v, e, NONE, NONE)); }
            if o.vertices || spokes.iter().any(|s| s.bev) { out.push(Fan { v, closed, spokes, corners }); }
        }
        out
    }).collect();
    let (mut fan_at, mut slot) = (vec![NONE; nc], vec![0u32; nc]); for (i, f) in fans.iter().enumerate() { for (k, &c) in f.corners.iter().enumerate() { fan_at[c as usize] = i as u32; slot[c as usize] = k as u32; } }
    let corner_n: Vec<Vec3> = if o.vertices { vec![] } else { (0..nc).map(|c| fnormal[ring_of.face_of[c] as usize]).collect() };
    let job = Job { m, o, normals: corner_n, sections: Sections::new(o.profile, o.custom_profile.clone(), seg), seg };
    let rings: Vec<Ring> = fans.par_iter().with_min_len(64).map(|f| job.ring(f)).collect();
    let mut scale = vec![1.0f64; fans.len()];
    if o.clamp && o.offset != OffsetType::Percent {
        let mut l = clamps(&job, &fans, &rings, &fan_at); let least = l.iter().fold(1.0, |a: f64, x| a.min(x.0));
        if o.clamp_local { for (t, _, ends) in &l { for &e in ends { if e != NONE { let s = &mut scale[e as usize]; *s = s.min(*t); } } } } else if least < 1.0 { scale.fill(least); }
        if least < 1.0 {
            // Both faces of an edge may report it: the tighter counts.
            l.par_sort_unstable_by(|a, b| a.1.cmp(&b.1).then(a.0.total_cmp(&b.0))); l.dedup_by_key(|x| x.1); l.par_sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            report.used = o.width * least as f32; report.limited = l.len();
            report.limits = l.iter().take(4096).map(|&(t, e, _)| { let v = m.edges[e as usize]; let (a, b) = (m.positions[v[0] as usize], m.positions[v[1] as usize]); BevelLimit { edge: e, verts: v, at: (a + b) * 0.5, length: a.distance(b), width: o.width * t as f32 } }).collect();
        }
    }
    let built: Vec<Built> = fans.par_iter().zip(&rings).zip(&scale).with_min_len(16).map(|((f, r), s)| job.build(f, r, *s)).collect();

    // Vertices that stay, then each fan's.
    let mut stays = vec![false; m.verts_len()]; for c in 0..nc { if fan_at[c] == NONE { stays[m.corner_vert[c] as usize] = true; } } for (v, s) in stays.iter_mut().enumerate() { if vc.get(v).is_empty() { *s = true; } } for (e, x) in m.edges.iter().zip(&ec) { if x.1 == 0 { for &v in e { stays[v as usize] = true; } } }
    let mut index = vec![NONE; m.verts_len()]; let (mut pos, mut vs): (Vec<Vec3>, Vec<u32>) = (vec![], vec![]); for v in 0..m.verts_len() { if stays[v] { index[v] = pos.len() as u32; pos.push(m.positions[v]); vs.push(v as u32); } }
    let mut base = Vec::with_capacity(fans.len()); for (f, b) in fans.iter().zip(&built) { base.push(pos.len() as u32); let p = job.p(f.v); pos.extend(b.verts.iter().map(|x| (p + *x).as_vec3())); vs.resize(pos.len(), f.v); }

    // Corner data: only worked out when there is any.
    let mut src = m.clone(); if !o.harden_normals { src.attributes.shift_remove("custom_normal"); } src.attributes.shift_remove("custom_normal");
    let data: Vec<&AttrData> = src.attributes.values().filter(|a| a.domain == Domain::Corner).map(|a| &a.data).collect(); let mixing = !data.is_empty();
    let same = |a: u32, b: u32| data.iter().all(|d| { let (a, b) = (a as usize, b as usize); match d { AttrData::Float2(v) => v[a].distance_squared(v[b]) < 1e-10, AttrData::Float(v) => v[a] == v[b], AttrData::Float3(v) => v[a] == v[b], AttrData::Color(v) | AttrData::Quat(v) => v[a] == v[b], AttrData::ByteColor(v) => v[a] == v[b], AttrData::Bool(v) => v[a] == v[b], AttrData::Int(v) => v[a] == v[b], AttrData::Str(v) => v[a] == v[b] } });
    let lin = |c: u32, x: DVec3| linear_at(m, m.face(ring_of.face_of[c as usize] as usize), c as usize, x);
    // The corner whose face a ring point lies in.
    let home: Vec<SmallVec<[u32; 8]>> = fans.par_iter().zip(&rings).with_min_len(256).map(|(f, r)| (0..r.pts.len() as u32).map(|i| f.corners.iter().zip(&r.span).find(|(_, s)| s.0 == i || (s.0 < i && i <= s.1) || s.1 % r.pts.len() as u32 == i).map_or(f.corners[0], |x| *x.0)).collect()).collect();
    let spread = |i: usize| -> Vec<Mix> {
        let (r, b) = (&rings[i], &built[i]); let n = r.pts.len();
        let mut out: Vec<Mix> = (0..n).map(|k| lin(home[i][k], b.verts[k])).collect(); out.resize(b.verts.len(), Mix::new());
        for k in 0..n { if b.curved(k, seg) { for j in 1..seg { let t = j as f32 / seg as f32; out[b.at(k, j, seg, n) as usize] = blend(&[(&out[k], 1.0 - t), (&out[(k + 1) % n], t)]); } } }
        for k in n..b.verts.len() { if out[k].is_empty() { let w: SmallVec<[f32; 8]> = (0..n).map(|j| 1.0 / (b.verts[k].distance_squared(b.verts[j]) as f32 + 1e-20)).collect(); let t: f32 = w.iter().sum(); let mix = { let parts: SmallVec<[(&Mix, f32); 8]> = (0..n).map(|j| (&out[j], w[j] / t)).collect(); blend(&parts) }; out[k] = mix; } }
        out
    };
    let mixes: Vec<Vec<Mix>> = if !mixing { vec![] } else { fans.par_iter().enumerate().with_min_len(64).map(|(i, f)| if f.corners.iter().all(|&c| same(c, f.corners[0])) { spread(i) } else { vec![] }).collect() };
    // Vertex data goes the same way, but never past the values around.
    let verts = if m.weights.is_empty() && !m.attributes.values().any(|a| a.domain == Domain::Point) { Src::One(vs) } else {
        let mut all: Vec<Mix> = vs.iter().map(|&v| Mix::from_slice(&[(v, 1.0)])).collect();
        let new: Vec<Vec<Mix>> = (0..fans.len()).into_par_iter().with_min_len(64).map(|i| spread(i).into_iter().map(|x| { let t: f32 = x.iter().map(|q| q.1.max(0.0)).sum(); let one: Mix = x.iter().filter(|q| q.1 > 0.0).map(|q| (m.corner_vert[q.0 as usize], q.1 / t)).collect(); blend(&[(&one, 1.0)]) }).collect()).collect();
        for (b, n) in base.iter().zip(new) { for (k, x) in n.into_iter().enumerate() { all[*b as usize + k] = x; } } Src::Mix(all)
    };
    let at_side = |f: usize, side: usize, j: usize| built[f].at(side, j, seg, rings[f].pts.len());

    let (mut offsets, mut cv, mut cs, mut fs): (Vec<u32>, Vec<u32>, Vec<Mix>, Vec<u32>) = (vec![0], Vec::with_capacity(nc * 2), vec![], vec![]);
    let mut hard: Vec<Vec3> = vec![]; let harden = o.harden_normals; let mut kind: Vec<u8> = vec![];
    // Patches.
    for (i, b) in built.iter().enumerate() {
        let mut k = 0; for &s in &b.sizes {
            let s = s as usize; let own = b.owner[k..k + s].iter().copied().min_by_key(|&x| b.owner[k..k + s].iter().filter(|&&y| y == x).count() as i32 * -100 + x as i32).unwrap_or(0) as usize; let c = home[i][own];
            for j in k..k + s { let v = b.polys[j]; cv.push(base[i] + v); if mixing { cs.push(if mixes[i].is_empty() { lin(c, b.verts[v as usize]) } else { mixes[i][v as usize].clone() }); } if harden { hard.push(if (v as usize) < rings[i].pts.len() { fnormal[ring_of.face_of[home[i][v as usize] as usize] as usize] } else { Vec3::ZERO }); } }
            offsets.push(cv.len() as u32); fs.push(ring_of.face_of[c as usize]); kind.push(2); k += s;
        }
    }
    // Strips.
    let mut strip_edges: Vec<([u32; 2], u32, bool)> = vec![]; let mut lines: Vec<(u32, Vec3)> = vec![];
    // Hardened normals turn evenly from one face's to the other's across a strip.
    let turned = |a: Vec3, b: Vec3, t: f32| -> Vec3 { let s = a.cross(b).length(); let w = s.atan2(a.dot(b)); if t <= 0.0 { a } else if t >= 1.0 { b } else if s < 1e-4 { (a + (b - a) * t).normalize_or(a) } else { ((a * ((1.0 - t) * w).sin() + b * (t * w).sin()) / s).normalize_or(a) } };
    if !o.vertices {
        for e in 0..m.edges_len() {
            if factor[e] <= 0.0 { continue; } let [a, b] = ec[e].0; let (cl, cr) = (a, b); let (fa, fb) = (fan_at[cl as usize] as usize, fan_at[cr as usize] as usize);
            let find = |f: usize, c: u32| rings[f].sides.iter().position(|s| *s == Side::Profile(slot[c as usize])).unwrap_or(0); let (sa, sb) = (find(fa, cl), find(fb, cr));
            // At the edge's far end the left face's corner is the one after cl, and the right face's the one after cr at this end.
            let (cl2, cr2) = (ring_of.next(cl), ring_of.next(cr)); let whole = mixing && same(cl, cr2) && same(cr, cl2);
            for j in 0..=seg { strip_edges.push(([base[fa] + at_side(fa, sa, j), base[fb] + at_side(fb, sb, seg - j)], e as u32, j == 0 || j == seg)); }
            for j in 0..seg {
                let right = 2 * j + 1 < seg || (2 * j + 1 == seg && ring_of.face_of[cr as usize] < ring_of.face_of[cl as usize]); let q = [(fa, sa, j + 1), (fa, sa, j), (fb, sb, seg - j), (fb, sb, seg - j - 1)];
                for (k, &(f, s, i)) in q.iter().enumerate() {
                    let v = at_side(f, s, i); cv.push(base[f] + v); let near = k < 2;
                    if mixing { cs.push(if !mixes[f].is_empty() { mixes[f][v as usize].clone() } else { let (l, r) = if near { (cl, cr2) } else { (cl2, cr) }; let x = |v: u32| built[f].verts[v as usize];
                        if whole { let t = if near { i as f32 } else { (seg - i) as f32 } / seg as f32; let (pr, pl) = if near { (at_side(f, s, 0), at_side(f, s, seg)) } else { (at_side(f, s, seg), at_side(f, s, 0)) }; blend(&[(&lin(r, x(pr)), 1.0 - t), (&lin(l, x(pl)), t)]) } else { lin(if right { r } else { l }, x(v)) } }); }
                    if harden { let t = if near { i } else { seg - i }; let k = turned(fnormal[ring_of.face_of[cr as usize] as usize], fnormal[ring_of.face_of[cl as usize] as usize], t as f32 / seg as f32); hard.push(k); if t > 0 && t < seg { lines.push((base[f] + v, k)); } }
                }
                offsets.push(cv.len() as u32); fs.push(ring_of.face_of[if right { cr } else { cl } as usize]); kind.push(1);
            }
        }
    }
    // What is left of the old faces.
    for f in 0..m.faces_len() {
        let mut changed = false;
        for c in m.face(f) {
            let x = fan_at[c]; if x == NONE { cv.push(index[m.corner_vert[c] as usize]); if mixing { cs.push(Mix::from_slice(&[(c as u32, 1.0)])); } if harden { hard.push(fnormal[f]); } continue; } changed = true;
            let i = x as usize; let (r, b) = (&rings[i], &built[i]); let (lo, hi) = r.span[slot[c] as usize]; let n = r.pts.len() as u32;
            let mut put = |v: u32| { cv.push(base[i] + v); if mixing { cs.push(lin(c as u32, b.verts[v as usize])); } if harden { hard.push(fnormal[f]); } };
            let mut k = hi; loop { put(k % n); if k == lo { break; } k -= 1; let s = (k % n) as usize; if b.curved(s, seg) { for j in (1..seg).rev() { put(at_side(i, s, j)); } } else if r.into_face && seg > 1 { let s = r.sides.iter().position(|s| matches!(s, Side::Profile(_))).unwrap_or(0); for j in 1..seg { put(at_side(i, s, j)); } } }
        }
        offsets.push(cv.len() as u32); fs.push(f as u32); kind.push(if changed { 3 } else { 0 });
    }
    // Old edges keep their data on what is left of them.
    let end = |v: u32, e: u32| -> u32 {
        for &c in vc.get(v as usize) { let (at, i) = if m.corner_edge[c as usize] == e { (c, 0) } else if m.corner_edge[ring_of.prev(c) as usize] == e { (c, 1) } else { continue }; let x = fan_at[at as usize]; if x == NONE { return index[v as usize]; }
            let s = rings[x as usize].span[slot[at as usize] as usize]; return base[x as usize] + (if i == 0 { s.0 } else { s.1 }) % rings[x as usize].pts.len() as u32; } index[v as usize]
    };
    let (mut edges, mut es) = (vec![], vec![]);
    for (e, v) in m.edges.iter().enumerate() { if !o.vertices && factor[e] > 0.0 { continue; } let q = [end(v[0], e as u32), end(v[1], e as u32)]; if q[0] != q[1] { edges.push(q); es.push(e as u32); } }
    // The strips' outer lines are what became of the bevelled edge.
    for &(q, e, outer) in &strip_edges { edges.push(q); es.push(if outer { e } else { NONE }); }
    // Marks go on round a corner where two or more marked edges meet, across the sections of the others. `marks[side]`: bit 0 sharp, bit 1 seam.
    let mut marks: Vec<([u32; 2], u8)> = vec![];
    if !o.vertices && (o.mark_sharp || o.mark_seam) {
        let (sharp, seam) = (m.bools("sharp_edge", Domain::Edge).filter(|_| o.mark_sharp), m.bools("uv_seam", Domain::Edge).filter(|_| o.mark_seam));
        for (i, (f, r)) in fans.iter().zip(&rings).enumerate() { for (bit, a) in [(1u8, sharp), (2, seam)] {
            let Some(a) = a else { continue }; if f.spokes.iter().filter(|s| s.bev && a[s.e as usize]).count() < 2 { continue; }
            for (k, side) in r.sides.iter().enumerate() { let Side::Profile(s) = side else { continue }; if a[f.spokes[*s as usize].e as usize] { continue; } for j in 0..seg { marks.push(([base[i] + at_side(i, k, j), base[i] + at_side(i, k, j + 1)], bit)); } }
        } }
        for (q, _) in &marks { edges.push(*q); es.push(NONE); }
    }
    let corners = if mixing { Src::Mix(cs) } else { Src::One(vec![]) };
    let mut out = assemble(&src, Parts { positions: pos, verts, edges, edge_src: es, offsets, corner_vert: cv, corners, faces: fs, corner_edge: None });
    if let Some(s) = o.material && (s as usize) < m.materials.len().max(1) {
        let n = out.faces_len(); let a = out.attributes.entry("material_index".into()).or_insert_with(|| Attribute { domain: Domain::Face, data: AttrData::Int(vec![0; n]) }); if let AttrData::Int(v) = &mut a.data { for (x, k) in v.iter_mut().zip(&kind) { if *k == 1 || *k == 2 { *x = s as i32; } } }
    }
    if !marks.is_empty() {
        let ends = |a: u32, b: u32| if a < b { [a, b] } else { [b, a] }; let mut at: Vec<([u32; 2], u32)> = out.edges.iter().enumerate().filter(|(_, e)| e[0] >= base[0] && e[1] >= base[0]).map(|(i, e)| (ends(e[0], e[1]), i as u32)).collect(); at.sort_unstable(); let n = out.edges_len();
        for (name, bit) in [("sharp_edge", 1u8), ("uv_seam", 2)] {
            if !marks.iter().any(|x| x.1 == bit) { continue; } let a = out.attributes.entry(name.into()).or_insert_with(|| Attribute { domain: Domain::Edge, data: AttrData::Bool(vec![false; n]) });
            if let AttrData::Bool(v) = &mut a.data { for (q, b) in &marks { if *b == bit && let Ok(i) = at.binary_search_by_key(&ends(q[0], q[1]), |x| x.0) { v[at[i].1 as usize] = true; } } }
        }
    }
    if o.strength != FaceStrength::None {
        // Read by the weighted normal modifier: patches are weak, strips medium, and flat faces strong.
        out.set_attr(FACE_STRENGTH, Domain::Face, AttrData::Int(kind.iter().map(|k| match (k, o.strength) { (2, _) => -16384, (3, FaceStrength::Affected | FaceStrength::All) | (0, FaceStrength::All) => 16384, _ => 0 }).collect()))?;
    }
    if harden {
        // Patches meet the strips with the strips' normals.
        let mut at = vec![Vec3::ZERO; out.verts_len()]; for (v, k) in lines { at[v as usize] = k; } for (h, v) in hard.iter_mut().zip(&out.corner_vert) { if *h == Vec3::ZERO { *h = at[*v as usize]; } }
        let n = out.edges_len(); let outer: Vec<[u32; 2]> = strip_edges.iter().filter(|x| x.2).map(|x| x.0).collect(); let mut at: Vec<[u32; 2]> = outer.iter().map(|q| [q[0].min(q[1]), q[0].max(q[1])]).collect(); at.sort_unstable();
        let on: Vec<bool> = out.edges.iter().map(|q| at.binary_search(&[q[0].min(q[1]), q[0].max(q[1])]).is_ok()).collect(); let a = out.attributes.entry("sharp_edge".into()).or_insert_with(|| Attribute { domain: Domain::Edge, data: AttrData::Bool(vec![false; n]) });
        if let AttrData::Bool(v) = &mut a.data { for (x, k) in v.iter_mut().zip(on) { *x |= k; } }
        out.set_attr("custom_normal", Domain::Corner, AttrData::Float3(hard))?;
    }
    Ok(out)
}
