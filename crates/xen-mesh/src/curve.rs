//! Curves and text to meshes, as Blender converts them (measured against it; see tests/fixtures/make_curves.py).
use crate::poly;
use std::f32::consts::{FRAC_PI_2, TAU};
use xen_core::*;

/// A sampled curve point.
#[derive(Clone, Copy, Debug)]
struct Pt { p: Vec3, radius: f32, tilt: f32 }
struct Line { pts: Vec<Pt>, cyclic: bool, bezier: bool, /// Where each control point's stretch starts, for `bevel_factor_mapping_*` SEGMENTS.
    knots: Vec<usize>, /// Way in and out at the open ends of Bezier splines.
    ends: Option<[Vec3; 2]>, smooth: bool, material: i32, /// Steps between control points.
    res: usize }
fn want(p: &PropBag, key: &str, ok: &[&str]) -> Result<()> { let v = p.str(key); if v.is_empty() || ok.contains(&v) { Ok(()) } else { Err(XenError::unsupported(format!("curve {key} {v}"))) } }

/// What a curve or text refers to outside itself. Object transforms do not count, as in Blender.
#[derive(Clone, Copy, Debug, Default)]
pub struct Refs<'a> { /// The curve of `bevel_object`.
    pub bevel: Option<&'a Curve>, /// The curve of `taper_object`.
    pub taper: Option<&'a Curve>, /// The curve of `follow_curve` (text).
    pub follow: Option<&'a Curve>, /// TTF or OTF bytes (text); see [`text_to_mesh`].
    pub font: Option<&'a [u8]> }
fn named(p: &PropBag, key: &str) -> bool { !matches!(p.get(key), None | Some(PropValue::None)) && p.get(key) != Some(&PropValue::Str(String::new())) }
/// The first spline of the taper object as (x, y), 1 throughout when it does not run towards +x; None: no taper.
fn taper(p: &PropBag, t: Option<&Curve>) -> Result<Option<Vec<Vec2>>> {
    let Some(t) = t else { return if named(p, "taper_object") { Err(XenError::unsupported("taper_object without its curve: pass it in Refs::taper")) } else { Ok(None) } }; let Some(s) = t.splines.first() else { return Ok(None) }; finite(0, s)?;
    let v: Vec<Vec2> = sample(s)?.pts.iter().map(|q| q.p.truncate()).collect(); Ok(Some(if v.len() > 1 && v[v.len() - 1].x > v[0].x { v } else { vec![Vec2::Y, Vec2::ONE] }))
}
/// The taper's height at a place from 0 to 1.
fn taper_at(v: &[Vec2], f: f32) -> f32 { let (a, b) = (v[0], v[v.len() - 1]); let x = a.x + (b.x - a.x) * f; if f <= 0.0 { return a.y; } if f >= 1.0 { return b.y; } for w in v.windows(2) { if w[1].x > x { let d = w[1].x - w[0].x; return if d > 0.0 { w[0].y + (w[1].y - w[0].y) * ((x - w[0].x) / d).max(0.0) } else { w[1].y }; } } b.y }
fn finite(i: usize, s: &Spline) -> Result<()> { if s.points.iter().any(|p| !p.co.is_finite()) { Err(XenError::invalid(format!("spline {i} has a point that is not finite"))) } else { Ok(()) } }
/// As Blender's conversion: extrude, bevel_depth, bevel_resolution, fill mode, caps, offset, tilt, radius. `bevel` is the bevel object's curve.
pub fn curve_to_mesh(c: &Curve, bevel: Option<&Curve>) -> Result<Mesh> { curve_to_mesh_with(c, &Refs { bevel, ..Default::default() }) }
/// [`curve_to_mesh`] with a taper object too.
pub fn curve_to_mesh_with(c: &Curve, refs: &Refs) -> Result<Mesh> {
    if c.kind == "SURFACE" { return crate::surface::surface_to_mesh(c); } let bevel = refs.bevel; if c.kind == "HAIR" { return Err(XenError::unsupported("meshes from hair curves")); }
    want(&c.props, "twist_mode", &["MINIMUM", "Z_UP"])?; want(&c.props, "bevel_mode", &["ROUND", "OBJECT"])?;
    let mut lines = vec![]; for (i, s) in c.splines.iter().enumerate() { finite(i, s)?; lines.push(sample(s)?); }
    skin(&c.name, lines, &c.props, profile(&c.props, bevel)?, taper(&c.props, refs.taper)?, &c.materials)
}
/// The bevel object's outlines, where the props ask for one.
#[allow(clippy::type_complexity)]
fn profile(p: &PropBag, bevel: Option<&Curve>) -> Result<Option<Vec<(Vec<Vec2>, bool)>>> { Ok(match bevel { Some(b) if p.str("bevel_mode") == "OBJECT" => { let mut v = vec![]; for (i, s) in b.splines.iter().enumerate() { finite(i, s)?; let l = tidy(sample(s)?); if l.pts.len() > 1 { v.push((l.pts.iter().map(|p| Vec2::new(-p.p.x, p.p.y)).collect(), l.cyclic)); } } Some(v) } _ => None }) }
/// Closed Bezier splines start at their last control point.
fn from_last(l: &mut Line) { if l.bezier && l.cyclic && let Some(k) = l.knots.last().copied() { let n = l.pts.len(); l.pts.rotate_left(k); for q in &mut l.knots { *q = (*q + n - k) % n; } l.knots.sort_unstable(); } }
fn tidy(mut l: Line) -> Line { if l.pts.is_empty() { return l; } let at: Vec<Vec3> = l.knots.iter().map(|&k| l.pts[k.min(l.pts.len() - 1)].p).collect(); l.pts.dedup_by(|a, b| a.p == b.p); while l.cyclic && l.pts.len() > 1 && l.pts[0].p == l.pts[l.pts.len() - 1].p { l.pts.pop(); } let mut j = 0; l.knots = at.iter().map(|p| { while j + 1 < l.pts.len() && l.pts[j].p != *p { j += 1; } j }).collect(); l }

fn sample(s: &Spline) -> Result<Line> {
    let n = s.points.len(); let res = s.resolution.max(1) as usize; let mut l = Line { pts: vec![], cyclic: s.cyclic && n > 1, bezier: s.kind == "BEZIER", knots: vec![], ends: None, smooth: s.smooth, material: s.material_index as i32, res }; if n == 0 { return Ok(l); }
    match s.kind.as_str() {
        "POLY" => { l.pts = s.points.iter().map(|p| Pt { p: p.co, radius: p.radius, tilt: p.tilt }).collect(); l.knots = (0..n).collect(); }
        "BEZIER" => {
            let h = handles(s); for i in 0..if s.cyclic { n } else { n - 1 } { let j = (i + 1) % n; let (a, b) = (&s.points[i], &s.points[j]); l.knots.push(l.pts.len()); let straight = a.handle_right_type == "VECTOR" && b.handle_left_type == "VECTOR"; let k = if straight { 1 } else { res };
                for t in 0..k { let t = t as f32 / k as f32; l.pts.push(Pt { p: cubic(a.co, h[i].1, h[j].0, b.co, t), radius: a.radius + (b.radius - a.radius) * t, tilt: a.tilt + (b.tilt - a.tilt) * t }); } }
            if !s.cyclic || n == 1 { l.knots.push(l.pts.len()); let p = &s.points[n - 1]; l.pts.push(Pt { p: p.co, radius: p.radius, tilt: p.tilt }); if n > 1 { l.ends = Some([h[0].1 - s.points[0].co, p.co - h[n - 1].0]); } }
        }
        "NURBS" => nurbs(s, res, &mut l)?,
        k => return Err(XenError::invalid(format!("spline kind '{k}' is not POLY, BEZIER or NURBS"))),
    }
    Ok(l)
}
fn cubic(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> Vec3 { let u = 1.0 - t; a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t) }
/// Left and right handles, automatic ones worked out.
fn handles(s: &Spline) -> Vec<(Vec3, Vec3)> {
    let n = s.points.len(); (0..n).map(|i| { let p = &s.points[i]; let c = p.co; let prev = if i > 0 { Some(s.points[i - 1].co) } else if s.cyclic { Some(s.points[n - 1].co) } else { None }; let next = if i + 1 < n { Some(s.points[i + 1].co) } else if s.cyclic { Some(s.points[0].co) } else { None };
        let (a, b) = match (prev, next) { (Some(a), Some(b)) => (a, b), (None, Some(b)) => (c * 2.0 - b, b), (Some(a), None) => (a, c * 2.0 - a), _ => return (p.handle_left, p.handle_right) };
        let (va, vb) = (c - a, b - c); let (la, lb) = (va.length(), vb.length()); let (la, lb) = (if la == 0.0 { 1.0 } else { la }, if lb == 0.0 { 1.0 } else { lb }); let t = va / la + vb / lb; let (la, lb) = (la.min(lb * 5.0), lb.min(la * 5.0)); let len = t.length() * 2.5614; let auto = |x: f32| if len > 0.0 { t * (x / len) } else { Vec3::ZERO };
        let side = |kind: &str, own: Vec3, v: Vec3, l: f32, sg: f32| match kind { "AUTO" | "AUTO_CLAMPED" => c + auto(l) * sg, "VECTOR" => c + v * (sg / 3.0), _ => own }; (side(&p.handle_left_type, p.handle_left, va, la, -1.0), side(&p.handle_right_type, p.handle_right, vb, lb, 1.0)) }).collect()
}
fn nurbs(s: &Spline, res: usize, l: &mut Line) -> Result<()> {
    let n = s.points.len(); let k = s.order.max(2) as usize; if n < 2 { return Ok(()); } if !s.cyclic && n < k { return Err(XenError::invalid(format!("a NURBS spline of order {k} needs at least {k} points, got {n}"))); } if s.use_bezier { return Err(XenError::unsupported("NURBS splines with use_bezier_u")); } let k = k.min(n);
    let clamp = s.use_endpoint; let m = if !s.cyclic { n } else if clamp { n + 1 } else { n + k - 1 }; let knot: Vec<f64> = (0..m + k).map(|i| if clamp { (i as f64 - k as f64 + 1.0).clamp(0.0, (m - k + 1) as f64) } else { i as f64 }).collect(); let (a, b) = (knot[k - 1], knot[m]); let seg = m + 1 - k; let count = if s.cyclic { seg * res } else { seg * res + 1 };
    for j in 0..count {
        if j % res == 0 { l.knots.push(l.pts.len()); } let u = a + (b - a) * j as f64 / (seg * res) as f64; let sp = (k - 1..m).rev().find(|&i| knot[i] <= u && knot[i] < knot[i + 1]).unwrap_or(k - 1);
        let mut w = vec![0f64; k]; w[0] = 1.0; for d in 1..k { let mut carry = 0.0; for r in 0..d { let (lo, hi) = (knot[sp + 1 + r - d], knot[sp + 1 + r]); let q = if hi > lo { w[r] / (hi - lo) } else { 0.0 }; w[r] = carry + (hi - u) * q; carry = (u - lo) * q; } w[d] = carry; }
        let (mut p, mut sw, mut rad, mut tilt) = (DVec3::ZERO, 0.0, 0.0, 0.0); for (r, b) in w.iter().enumerate() { let q = &s.points[(sp + 1 + r - k) % n]; let b = b * q.w as f64; sw += b; p += q.co.as_dvec3() * b; rad += q.radius as f64 * b; tilt += q.tilt as f64 * b; } let sw = if sw != 0.0 { 1.0 / sw } else { 1.0 }; l.pts.push(Pt { p: (p * sw).as_vec3(), radius: (rad * sw) as f32, tilt: (tilt * sw) as f32 });
    }
    Ok(())
}
/// The section as (side, up) points and whether it closes.
fn section(p: &PropBag, two_d: bool) -> Option<(Vec<Vec2>, bool)> {
    let (ext, r, res) = (p.f32("extrude").abs(), p.f32("bevel_depth"), p.i32("bevel_resolution").max(0) as usize); if r == 0.0 { return if ext > 0.0 { Some((vec![Vec2::new(0.0, -ext), Vec2::new(0.0, ext)], false)) } else { None }; }
    let mode = match p.str("fill_mode") { "" => if two_d { "HALF" } else { "FULL" }, "NONE" => "FULL", "BOTH" => "HALF", m => m }; let full = mode == "FULL"; let q = res + 1; // steps a quarter
    if full && ext == 0.0 { let n = 4 + 2 * res; let st = TAU / n as f32; return Some(((0..n).map(|k| { let a = FRAC_PI_2 + (k as f32 - res as f32 * 0.5) * st; Vec2::new(a.cos(), a.sin()) * r }).collect(), true)); }
    let arc = |k: usize| { let a = FRAC_PI_2 * k as f32 / q as f32; let (s, c) = if k == 0 { (0.0, 1.0) } else if k == q { (1.0, 0.0) } else { a.sin_cos() }; Vec2::new(s, c) * r }; let mut v: Vec<Vec2> = vec![];
    let (low, high) = (mode != "FRONT", mode != "BACK");
    if low { for k in 0..=q { let a = arc(k); v.push(Vec2::new(a.x, -ext - a.y)); } } else if ext > 0.0 { v.push(Vec2::new(r, -ext)); } if high { for k in (0..=q).rev() { if k == q && low && ext == 0.0 { continue; } let a = arc(k); v.push(Vec2::new(a.x, ext + a.y)); } } else if ext > 0.0 { v.push(Vec2::new(r, ext)); }
    if full { let back: Vec<Vec2> = v.iter().rev().filter(|p| p.x > 0.0).map(|p| Vec2::new(-p.x, p.y)).collect(); v.extend(back); } Some((v, full))
}
fn up_for(t: Vec3) -> Vec3 { let u = Vec3::Z - t * t.z; if u.length_squared() > 1e-10 { u.normalize() } else { Vec3::new(0.0, -t.z.signum(), 0.0) } }
/// Evens out how the rings turn: each pass moves every one halfway to the blend of its neighbours, about its own tangent. Open ends stay.
fn smooth(tan: &[Vec3], up: &mut Vec<Vec3>, cyclic: bool, passes: usize) {
    let n = tan.len(); if n < 3 { return; } for _ in 0..passes {
        let q: Vec<Quat> = tan.iter().zip(up.iter()).map(|(t, u)| Quat::from_mat3(&Mat3::from_cols(*u, t.cross(*u), *t))).collect();
        let blend = |i: usize, next: Quat| { let m = q[(i + n - 1) % n].slerp(next, 0.5); let (t, u) = (tan[i], up[i]); let to = turn(m * Vec3::Z, t, m * Vec3::X); let a = 0.5 * u.cross(to).dot(t).atan2(u.dot(to)); (u * a.cos() + t.cross(u) * a.sin()).try_normalize().unwrap_or(u) };
        let mut o: Vec<Vec3> = (0..n).map(|i| if !cyclic && (i == 0 || i == n - 1) { up[i] } else { blend(i, q[(i + 1) % n]) }).collect();
        // Round a closed curve Blender starts at the last point, so the one before it already sees that one's new turn.
        if cyclic { let (t, u) = (tan[n - 1], o[n - 1]); o[n - 2] = blend(n - 2, Quat::from_mat3(&Mat3::from_cols(u, t.cross(u), t))); } *up = o;
    }
}
/// The least turn that takes unit a to unit b.
fn turn(a: Vec3, b: Vec3, v: Vec3) -> Vec3 { let k = a.cross(b); let c = a.dot(b); if c < -0.999_999 { return v; } v * c + k.cross(v) + k * (k.dot(v) / (1.0 + c)) }

struct Out { rule: poly::FillRule, m: Mesh, uv: Vec<Vec2>, flat: Vec<bool>, mat: Vec<i32> }
impl Out {
    fn face(&mut self, v: &[u32], uv: &[Vec2], flat: bool, mat: i32) { self.m.corner_vert.extend_from_slice(v); self.uv.extend_from_slice(uv); self.m.face_offsets.push(self.m.corner_vert.len() as u32); self.flat.push(flat); self.mat.push(mat); }
    /// Triangles over flat loops; `at` lays them in space, `flip` turns them to face the other way.
    fn fill(&mut self, loops: &[Vec<DVec2>], at: impl Fn(DVec2) -> Vec3, flip: bool, flat: bool, mat: i32) -> Result<()> {
        if loops.is_empty() { return Ok(()); } let (pts, tris) = poly::fill(loops, self.rule)?; if tris.is_empty() { return Ok(()); } let base = self.m.positions.len() as u32; self.m.positions.extend(pts.iter().map(|p| at(*p)));
        let (lo, hi) = pts.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p))); let k = 1.0 / (hi - lo).max_element().max(1e-300); for t in tris { let t = if flip { [t[0], t[2], t[1]] } else { t }; self.face(&t.map(|i| base + i), &t.map(|i| ((pts[i as usize] - lo) * k).as_vec2()), flat, mat); } Ok(())
    }
}
fn inside(p: Vec3, l: &[Pt]) -> bool { let mut c = false; for i in 0..l.len() { let (a, b) = (l[i].p, l[(i + 1) % l.len()].p); if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x { c = !c; } } c }
/// Outlines to fill, each with its material.
type Rims = Vec<(i32, Vec<Vec3>)>;
fn skin(name: &str, lines: Vec<Line>, p: &PropBag, obj: Option<Vec<(Vec<Vec2>, bool)>>, taper: Option<Vec<Vec2>>, materials: &[Option<Id<Material>>]) -> Result<Mesh> {
    let font = p.schema.ends_with("TextCurve"); let two_d = font || p.str("dimensions") == "2D"; let mut lines: Vec<Line> = lines.into_iter().filter(|l| !l.pts.is_empty()).collect(); let mut o = Out { rule: if p.str("fill_rule") == "NONZERO" { poly::FillRule::NonZero } else { poly::FillRule::EvenOdd }, m: Mesh { name: name.into(), materials: materials.to_vec(), face_offsets: vec![0], ..Default::default() }, uv: vec![], flat: vec![], mat: vec![] };
    let secs = match obj { Some(v) => v, None => section(p, two_d).into_iter().collect() }; let offset = p.f32("offset"); let fill = if two_d { match p.str("fill_mode") { "" | "HALF" => "BOTH", "FULL" => "NONE", m => m } } else { "NONE" }; let (front, back) = (matches!(fill, "BOTH" | "FRONT"), matches!(fill, "BOTH" | "BACK"));
    if two_d { for l in &mut lines { for p in &mut l.pts { p.p.z = 0.0; } } }
    if secs.is_empty() && (offset == 0.0 || !(front || back)) {
        // Nothing to give it a body: flat areas, or just the wire.
        if two_d && (front || back) { let loops = groups(&lines); for (mat, g) in loops { o.fill(&g, |q| Vec3::new(q.x as f32, q.y as f32, 0.0), false, true, mat)?; } return finish(o); }
        for l in &lines { let base = o.m.positions.len() as u32; let n = l.pts.len() as u32; o.m.positions.extend(l.pts.iter().map(|p| p.p)); for i in 1..n { o.m.edges.push([base + i - 1, base + i]); } if l.cyclic && n > 2 { o.m.edges.push([base + n - 1, base]); } } return Ok(o.m);
    }
    let mut lines: Vec<Line> = lines.into_iter().map(|mut l| { from_last(&mut l); tidy(l) }).filter(|l| l.pts.len() > 1).collect();
    if two_d { // Outer loops run clockwise and holes the other way, so that "left" is always outward.
        let bb: Vec<(Vec3, Vec3)> = lines.iter().map(|l| l.pts.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p.p), b.max(p.p)))).collect(); let hole: Vec<bool> = (0..lines.len()).map(|i| { let q = lines[i].pts[0].p; (0..lines.len()).filter(|&j| j != i && lines[j].cyclic && q.cmpge(bb[j].0).all() && q.cmple(bb[j].1).all() && inside(q, &lines[j].pts)).count() % 2 == 1 }).collect();
        for (l, h) in lines.iter_mut().zip(hole) { if !l.cyclic { continue; } let a: f64 = (0..l.pts.len()).map(|i| { let (a, b) = (l.pts[i].p, l.pts[(i + 1) % l.pts.len()].p); a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64 }).sum(); if (a > 0.0) != h { l.pts.reverse(); let n = l.pts.len(); for k in &mut l.knots { *k = n - 1 - *k; } l.knots.reverse(); } }
    }
    let secs = if secs.is_empty() { vec![(vec![Vec2::ZERO], false)] } else { secs }; let cap = p.bool("use_fill_caps"); let zup = p.str("twist_mode") == "Z_UP"; let (f0, f1) = (if p.get("bevel_factor_start").is_some() { p.f32("bevel_factor_start") } else { 0.0 }, if p.get("bevel_factor_end").is_some() { p.f32("bevel_factor_end") } else { 1.0 }); let (mut top, mut bottom): (Rims, Rims) = (vec![], vec![]);
    for l in &lines {
        let n = l.pts.len(); let cyc = l.cyclic; let d = |i: usize| (l.pts[(i + 1) % n].p - l.pts[i % n].p).normalize_or_zero(); let (mut into, mut out): (Vec<Vec3>, Vec<Vec3>) = (0..n).map(|i| (if i > 0 { d(i - 1) } else if cyc { d(n - 1) } else { d(0) }, if i + 1 < n { d(i) } else if cyc { d(n - 1) } else { d(n - 2) })).unzip(); if let (Some([a, b]), false) = (l.ends, cyc) { if let Some(a) = a.try_normalize() { into[0] = a; out[0] = a; } if let Some(b) = b.try_normalize() { into[n - 1] = b; out[n - 1] = b; } } let tan: Vec<Vec3> = (0..n).map(|i| (into[i] + out[i]).try_normalize().unwrap_or(out[i])).collect();
        let mut up: Vec<Vec3> = tan.iter().map(|t| up_for(*t)).collect();
        if !two_d && !zup { if !cyc { for i in 1..n { up[i] = turn(tan[i - 1], tan[i], up[i - 1]); } } else {
            // Starts at the last point; what is left over after one round spreads evenly.
            let at = |k: usize| (k + n - 1) % n; let first = up[at(0)]; for k in 1..n { up[at(k)] = turn(tan[at(k - 1)], tan[at(k)], up[at(k - 1)]); } let end = turn(tan[at(n - 1)], tan[at(0)], up[at(n - 1)]); let t = tan[at(0)]; let gap = end.cross(first).dot(t).atan2(end.dot(first)); for k in 0..n { let a = gap * (k + 1) as f32 / n as f32; let i = at(k); up[i] = up[i] * a.cos() + tan[i].cross(up[i]) * a.sin(); }
        } }
        if !two_d { smooth(&tan, &mut up, cyc, (l.res as f32 * p.f32("twist_smooth")).clamp(0.0, 1e6) as usize); }
        // In the plane a corner reaches out by 1 / cos of half its turn, to a limit.
        let miter: Vec<f32> = (0..n).map(|i| { let h = tan[i].dot(out[i]); if h > 1.0 / MITRE { 1.0 / h } else { 1.0 } }).collect();
        let steps = if cyc { n } else { n - 1 }; let range = if cyc { None } else { cut(l, steps, p, f0, f1) }; /* closed splines ignore the factors, as in Blender */ let whole = range.is_none();
        let widen = |r: f32, own: f32| { let Some(t) = &taper else { return own }; let k = (n - 1) as f32; let mut f = r / k; if let (true, Some((a, b))) = (p.bool("use_map_taper"), range) { f = if b > a { (r - a) / (b - a) } else { 0.0 }; } let t = taper_at(t, f); match p.str("taper_radius_mode") { "MULTIPLY" => own * t, "ADD" => own + t, _ => t } };
        let ring = |r: f32, s: Vec2| { let i = r.floor() as usize; let f = r - i as f32; let (i, j) = (i % n, (i + 1) % n); let mix = |a: Vec3, b: Vec3| if f > 0.0 { a.lerp(b, f) } else { a }; let (a, b) = (l.pts[i], l.pts[j]); let num = |a: f32, b: f32| if f > 0.0 { a + (b - a) * f } else { a }; let (p, t, radius, tilt) = (mix(a.p, b.p), mix(tan[i], tan[j]).normalize_or_zero(), widen(r, num(a.radius, b.radius)), num(a.tilt, b.tilt));
            if two_d { p + Vec3::new(-t.y, t.x, 0.0) * ((s.x * radius + offset) * num(miter[i], miter[j])) + Vec3::Z * (s.y * radius) } else { let q = |i: usize| Quat::from_mat3(&Mat3::from_cols(up[i], tan[i].cross(up[i]), tan[i])); let (u, t) = if f > 0.0 { let q = q(i).slerp(q(j), f); (q * Vec3::X, q * Vec3::Z) } else { (up[i], tan[i]) }; let (sn, cs) = tilt.sin_cos(); let u = u * cs + t.cross(u) * sn; p + (u.cross(t) * s.x + u * s.y) * radius } };
        for (sec, closed) in &secs {
            let m = sec.len(); if m > 1 {
                let base = o.m.positions.len() as u32; let mut rows: Vec<f32> = match range { None => (0..n).map(|i| i as f32).collect(), Some((a, b)) => { let mut v = vec![a]; v.extend(((a.floor() as usize + 1)..b.ceil() as usize).map(|i| i as f32)); if b > a { v.push(b); } v } }; rows.dedup(); if rows.len() < 2 { continue; }
                for r in &rows { for s in sec { o.m.positions.push(ring(*r, *s)); } }
                let nr = rows.len(); let wrap = cyc && whole; let k = if wrap { nr } else { nr - 1 }; let at = |r: usize, j: usize| base + ((r % nr) * m + j % m) as u32; let js = if *closed { m } else { m - 1 }; let (w, h) = (1.0 / k as f32, 1.0 / js as f32);
                for r in 0..k { for j in 0..js { let (a, b) = (r as f32 * w, (r + 1) as f32 * w); let (x, y) = (j as f32 * h, (j + 1) as f32 * h); o.face(&[at(r, j + 1), at(r + 1, j + 1), at(r + 1, j), at(r, j)], &[Vec2::new(a, y), Vec2::new(b, y), Vec2::new(b, x), Vec2::new(a, x)], !l.smooth, l.material); } }
                if cap && *closed && !wrap { let flat: Vec<DVec2> = sec.iter().map(|s| s.as_dvec2()).collect(); for (r, flip) in [(0, true), (nr - 1, false)] { let ring: Vec<Vec3> = (0..m).map(|j| o.m.positions[at(r, j) as usize]).collect(); let find = |q: DVec2| flat.iter().position(|f| *f == q).map(|i| ring[i]).unwrap_or(ring[0]); o.fill(std::slice::from_ref(&flat), find, flip, !l.smooth, l.material)?; } }
            }
            if two_d && cyc && !*closed { let edge = |s: Vec2| (0..n).map(|i| ring(i as f32, s)).collect::<Vec<Vec3>>(); if front { top.push((l.material, edge(sec[m - 1]))); } if back { bottom.push((l.material, edge(sec[0]))); } }
        }
    }
    let flat_only = secs.iter().all(|s| s.0.len() < 2); if flat_only && !top.is_empty() { bottom.clear(); }
    for (v, flip) in [(top, false), (bottom, !flat_only)] {
        let mut g: std::collections::BTreeMap<i32, Vec<Vec<Vec3>>> = Default::default(); for (m, l) in v { g.entry(m).or_default().push(l); }
        // Point radii can lift the rim out of its plane.
        for (mat, g) in g { let z0 = g[0][0].z; let key = |x: f64, y: f64| (x.to_bits(), y.to_bits()); let z: std::collections::HashMap<(u64, u64), f32> = g.iter().flatten().filter(|p| p.z != z0).map(|p| (key(p.x as f64, p.y as f64), p.z)).collect(); let loops: Vec<Vec<DVec2>> = g.iter().map(|l| l.iter().map(|p| DVec2::new(p.x as f64, p.y as f64)).collect()).collect(); o.fill(&loops, |q| Vec3::new(q.x as f32, q.y as f32, z.get(&key(q.x, q.y)).copied().unwrap_or(z0)), flip, !flat_only, mat)?; }
    }
    finish(o)
}
const MITRE: f32 = 1e3;
fn groups(l: &[Line]) -> std::collections::BTreeMap<i32, Vec<Vec<DVec2>>> { let mut g: std::collections::BTreeMap<i32, Vec<Vec<DVec2>>> = Default::default(); for l in l { if l.cyclic && l.pts.len() > 2 { g.entry(l.material).or_default().push(l.pts.iter().map(|p| DVec2::new(p.p.x as f64, p.p.y as f64)).collect()); } } g }
/// bevel_factor_start and end as places along the points; None: all of it.
fn cut(l: &Line, steps: usize, p: &PropBag, f0: f32, f1: f32) -> Option<(f32, f32)> {
    let (a, b) = (f0.min(f1).clamp(0.0, 1.0), f0.max(f1).clamp(0.0, 1.0)); if a <= 0.0 && b >= 1.0 { return None; } let n = l.pts.len();
    let at = |f: f32, mode: &str| -> f32 { let len: Vec<f32> = std::iter::once(0.0).chain((0..steps).scan(0f32, |a, i| { *a += l.pts[i].p.distance(l.pts[(i + 1) % n].p); Some(*a) })).collect(); match mode {
        "SEGMENTS" => { let mut k: Vec<usize> = l.knots.iter().copied().filter(|k| *k < steps).chain([steps]).collect(); k.dedup(); let x = f * len[steps]; let i = k.partition_point(|k| len[*k] <= x).clamp(1, k.len().max(2) - 1); let (a, b) = (k[i - 1], k[i]); a as f32 + (b - a) as f32 * if len[b] > len[a] { ((x - len[a]) / (len[b] - len[a])).clamp(0.0, 1.0) } else { 0.0 } }
        "SPLINE" => { let x = f * len[steps]; let i = len.partition_point(|v| *v <= x).clamp(1, steps); let d = len[i] - len[i - 1]; (i - 1) as f32 + if d > 0.0 { (x - len[i - 1]) / d } else { 0.0 } } _ => f * steps as f32 } }; Some((at(a, p.str("bevel_factor_mapping_start")), at(b, p.str("bevel_factor_mapping_end"))))
}
fn finish(mut o: Out) -> Result<Mesh> { crate::edit::rebuild_edges(&mut o.m); o.m.set_uv("UVMap", o.uv)?; if o.flat.iter().any(|f| *f) { o.m.set_attr("sharp_face", Domain::Face, AttrData::Bool(o.flat))?; } if o.mat.iter().any(|m| *m != 0) { o.m.set_attr("material_index", Domain::Face, AttrData::Int(o.mat))?; } Ok(o.m) }

/// Fonts looked for when none is given, in order.
const FONTS: [&str; 10] = ["C:/Windows/Fonts/arial.ttf", "C:/Windows/Fonts/segoeui.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", "/usr/share/fonts/liberation/LiberationSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf", "/Library/Fonts/Arial.ttf"];
/// The sans serif that stands in for Blender's built-in font.
pub fn default_font() -> Result<Vec<u8>> { let named = std::env::var("XEN_FONT").ok(); named.iter().map(|s| s.as_str()).chain(FONTS).find_map(|f| std::fs::read(f).ok()).ok_or_else(|| XenError::not_found("a font: this system has none of the usual sans serif fonts; load a .ttf or .otf, or name one in XEN_FONT")) }
/// `font`: TTF or OTF bytes. None takes a plain sans serif from the system (or the file named by XEN_FONT), scaled so capitals are as tall as in
/// Blender's built-in font; an error says so if there is none.
pub fn text_to_mesh(c: &Curve, font: Option<&[u8]>) -> Result<Mesh> { text_to_mesh_with(c, &Refs { font, ..Default::default() }) }
/// What setting a line in pixels needs, in units of the em: the text's advance, the height and top of the font's bounding box, line height and descent,
/// and by what to multiply a size so that [`text_to_mesh`] draws that em.
pub struct LineMetrics { pub advance: f32, pub bounds: f32, pub top: f32, pub height: f32, pub descent: f32, pub scale: f32 }
pub fn line_metrics(text: &str, font: Option<&[u8]>) -> Result<LineMetrics> {
    let own; let data = match font { Some(f) => f, None => { own = default_font()?; &own[..] } }; let face = ttf_parser::Face::parse(data, 0).map_err(|e| XenError::invalid(format!("this font cannot be read: {e}")))?; let em = face.units_per_em() as f32; let b = face.global_bounding_box(); let bounds = (b.y_max as f32 - b.y_min as f32) / em;
    let advance = text.chars().filter_map(|c| face.glyph_index(c)).map(|g| face.glyph_hor_advance(g).unwrap_or(0) as f32).sum::<f32>() / em; let height = (face.ascender() as f32 - face.descender() as f32 + face.line_gap() as f32) / em;
    Ok(LineMetrics { advance, bounds, top: b.y_max as f32 / em, height, descent: -face.descender() as f32 / em, scale: if font.is_some() { bounds } else { face.glyph_index('H').and_then(|g| face.glyph_bounding_box(g)).map_or(0.7, |r| r.y_max as f32 / em) / 0.682 } })
}
/// A glyph set down: where it starts on its row, its width, its row.
struct Set { glyph: ttf_parser::GlyphId, x: f32, wide: f32, row: usize }
/// A row of text: which box, how far down in it, the glyphs, how it ended.
struct Row { frame: usize, line: usize, end: End, glyphs: std::ops::Range<usize> }
#[derive(Clone, Copy, PartialEq)]
enum End { Break, /// Wrapped by a glyph, or (true) by the very space it broke at.
    Wrap(bool) }
/// [`text_to_mesh`] with everything a text can refer to, text boxes (the "text_boxes" property: x, y, width, height of each) and text on a curve.
/// Styles of single characters ("body_format") and the overflow mode SCALE are not supported and say so.
pub fn text_to_mesh_with(c: &Curve, refs: &Refs) -> Result<Mesh> {
    let font = refs.font; let own; let data = match font { Some(f) => f, None => { own = default_font()?; &own[..] } };
    let face = ttf_parser::Face::parse(data, 0).map_err(|e| XenError::invalid(format!("this font cannot be read: {e}")))?; let p = &c.props; want(p, "overflow", &["NONE", "TRUNCATE"])?; want(p, "bevel_mode", &["ROUND", "OBJECT"])?; let em = face.units_per_em() as f32; let b = face.global_bounding_box(); let bb = (b.y_max as f32 - b.y_min as f32) / em;
    let plain = match p.get("body_format") { None | Some(PropValue::None) => true, Some(PropValue::Floats(v)) => v.iter().all(|x| *x == 0.0), _ => false }; if !plain { return Err(XenError::unsupported("text with styles of single characters (body_format)")); }
    // Blender scales a font by the height of its bounding box.
    let (unit, asc, desc) = if font.is_none() { let cap = face.glyph_index('H').and_then(|g| face.glyph_bounding_box(g)).map(|r| r.y_max as f32 / em).filter(|h| *h > 0.0).unwrap_or(0.7); (0.682 / cap, 0.8, 0.2) } else { let k = if bb > 0.0 { 1.0 / bb } else { 1.0 }; (k, face.ascender() as f32 / em * k, -face.descender() as f32 / em * k) };
    let num = |k: &str, d: f32| if p.get(k).is_some() { p.f32(k) } else { d }; let size = num("size", 1.0); let (sc, sw, sl, shear) = (num("space_character", 1.0), num("space_word", 1.0), num("space_line", 1.0), p.f32("shear")); let k = unit / em; let res = if p.get("resolution_u").is_some() { p.i32("resolution_u").max(1) as usize } else { 12 };
    let boxes: Vec<[f32; 4]> = match p.get("text_boxes") { None | Some(PropValue::None) => vec![], Some(PropValue::Floats(v)) if v.len() % 4 == 0 && v.iter().all(|x| x.is_finite()) => v.as_chunks::<4>().0.iter().map(|b| [b[0] as f32, b[1] as f32, if size != 0.0 { b[2] as f32 / size } else { 0.0 }, if size != 0.0 { b[3] as f32 / size } else { 0.0 }]).collect(), Some(_) => return Err(XenError::invalid("text_boxes is a flat list of finite numbers: x, y, width, height for each box")) }; let boxes = if boxes.is_empty() { vec![[0.0; 4]] } else { boxes };
    // Rows: broken at line ends and, in a box with a width, at the last space before the glyph that does not fit.
    let body: Vec<char> = p.str("body").chars().filter(|c| *c != '\r').collect(); let glyph = |ch: char| face.glyph_index(if ch == '\t' { ' ' } else { ch }).ok_or_else(|| XenError::not_found(format!("a glyph for '{ch}' (U+{:04X}) in this font", ch as u32)));
    let mut ids = vec![]; for &ch in &body { ids.push(if ch == '\n' { ttf_parser::GlyphId(0) } else { glyph(ch)? }); } let gap = (sc - 1.0) * 0.5; let (mut set, mut rows): (Vec<Set>, Vec<Row>) = (vec![], vec![]); let (mut frame, mut line, mut first, mut x, mut i) = (0usize, 0usize, 0usize, 0f32, 0usize); let (mut start, mut skipped) = (0usize, 0usize); // `start`: the row's first character
    // One row on, into the next box where this one is full.
    let down = |frame: &mut usize, line: &mut usize| { *line += 1; let h = boxes[*frame][3]; if h > 0.0 && *frame + 1 < boxes.len() && (*line + 1) as f32 * sl > h + 1e-5 { *frame += 1; *line = 0; } };
    while i < body.len() {
        let ch = body[i]; if ch == '\n' { rows.push(Row { frame, line, end: End::Break, glyphs: first..set.len() }); first = set.len(); down(&mut frame, &mut line); x = 0.0; i += 1; start = i; continue; }
        let bare = if ch == '\t' { ((x / 2.0).floor() + 1.0) * 2.0 - x } else { face.glyph_hor_advance(ids[i]).unwrap_or(0) as f32 * k }; let wide = if ch == ' ' { bare * sw } else { bare }; let w = boxes[frame][2]; // whether it fits does not count space_word
        if w > 0.0 && x + bare > w && let Some(at) = (start..=i).rev().find(|&j| j > 0 && body[j] == ' ') {
            set.truncate(first + at - start); rows.push(Row { frame, line, end: End::Wrap(at == i), glyphs: first..set.len() }); first = set.len(); down(&mut frame, &mut line);
            // Blender leaves an empty row where the space it breaks at is the first thing on its row.
            if at == start { down(&mut frame, &mut line); skipped += 1; } x = 0.0; i = at + 1; start = i; continue;
        }
        set.push(Set { glyph: ids[i], x, wide, row: rows.len() }); x += wide + if ch == '\t' { 0.0 } else { gap }; i += 1;
    }
    rows.push(Row { frame, line, end: End::Break, glyphs: first..set.len() });
    // Across: a row's width leaves out the spacing after its last glyph.
    let width = |r: &Row, set: &[Set]| r.glyphs.clone().last().map_or(0.0, |g| set[g].x + set[g].wide); let space = ids.iter().zip(&body).find(|(_, c)| **c == ' ').map(|(g, _)| *g); let align = p.str("align_x");
    for r in &rows {
        let (w, own) = (boxes[r.frame][2], width(r, &set)); let n = r.glyphs.len(); let spare = w - own; let shift = match align { "CENTER" => (w - own) * 0.5, "RIGHT" => w - own, _ => 0.0 }; for g in &mut set[r.glyphs.clone()] { g.x += shift; }
        match (align, r.end) {
            ("FLUSH", _) if w > 0.0 && n > 1 => for (j, g) in set[r.glyphs.clone()].iter_mut().enumerate() { g.x += spare * j as f32 / (n - 1) as f32; },
            // Blender counts one space less when the space it broke at was itself too wide and one more when the row still ends with a space; where that leaves none it divides by zero, and this does not.
            ("JUSTIFY", End::Wrap(late)) if w > 0.0 => { let k = set[r.glyphs.clone()].iter().filter(|g| Some(g.glyph) == space).count(); let tail = set[r.glyphs.clone()].last().is_some_and(|g| Some(g.glyph) == space); let part = spare / (k + tail as usize).saturating_sub(late as usize).max(1) as f32; let mut add = 0.0; for g in &mut set[r.glyphs.clone()] { g.x += add; if Some(g.glyph) == space { add += part; } } }
            _ => {}
        }
    }
    // Down, for each box by the rows in it.
    let mut deep = vec![0usize; boxes.len()]; for r in &rows { deep[r.frame] = deep[r.frame].max(r.line); } let open = boxes.iter().any(|b| b[3] == 0.0); let all = rows.len() + skipped - 1; // a box without a height: the text counts as one block
    let top: Vec<f32> = boxes.iter().zip(&deep).map(|(b, n)| { let (h, n) = if open { (0.0, all as f32 * sl) } else { (b[3], *n as f32 * sl) }; let on = if open { 0.0 } else { 1.0 }; match p.str("align_y") { "TOP" => on - asc, "CENTER" => (n - h + desc - asc) * 0.5 + on, "BOTTOM" => n - h + desc + on, "BOTTOM_BASELINE" => n - h + on, _ => 0.0 } }).collect();
    let (ox, oy) = (p.f32("offset_x"), p.f32("offset_y")); let mut lines = vec![]; let boxed = boxes.iter().any(|b| *b != [0.0; 4]);
    let path = match refs.follow { None if named(p, "follow_curve") => return Err(XenError::unsupported("follow_curve without its curve: pass it in Refs::follow")), None => None, Some(_) if boxed => return Err(XenError::unsupported("text boxes along a follow_curve")), Some(c) => match c.splines.first() { Some(s) => { finite(0, s)?; let mut l = sample(s)?; from_last(&mut l); Path::new(&l) } None => None } };
    // Along a curve the text is laid from its start, middle or end, and pressed together where it is longer (FLUSH: always fitted).
    let (lo, hi) = rows.iter().filter(|r| !r.glyphs.is_empty()).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), r| { let g = &set[r.glyphs.clone()]; (a.min(g[0].x), b.max(g[g.len() - 1].x + g[g.len() - 1].wide + gap)) }); let along = path.as_ref().filter(|_| hi > lo && size != 0.0).map(|q| { let long = q.long / size; if align == "FLUSH" || hi - lo > long { (long / (hi - lo), -lo * long / (hi - lo)) } else { (1.0, match align { "CENTER" => long * 0.5, "RIGHT" => long, _ => 0.0 }) } });
    for g in &set {
        let r = &rows[g.row]; let b = boxes[r.frame]; if p.str("overflow") == "TRUNCATE" && b[3] > 0.0 && r.line > 0 && (r.line + 1) as f32 * sl > b[3] + 1e-5 { continue; } let y = top[r.frame] - r.line as f32 * sl;
        let mut pen = Pen { lines: vec![], cur: vec![], last: Vec2::ZERO, res }; face.outline_glyph(g.glyph, &mut pen); pen.flush(); if pen.lines.is_empty() { continue; }
        let laid = match (&path, along) { (Some(q), Some((k, add))) => { let at = |x: f32| ((x + ox) * k + add) * size; Some(q.at(at(g.x), at(g.x + g.wide * 0.5))) } _ => None };
        for l in pen.lines { let pts = l.iter().map(|q| { let q = *q * k; let q = Vec2::new(q.x + shear * q.y, q.y + y); let v = match laid { Some((o, t)) => o + t * (q.x * size) + t.perp() * (q.y * size + oy), None => Vec2::new((q.x + g.x) * size + ox + b[0], q.y * size + oy + b[1]) }; Pt { p: v.extend(0.0), radius: 1.0, tilt: 0.0 } }).collect(); lines.push(Line { pts, cyclic: true, bezier: false, knots: vec![0], ends: None, smooth: true, material: 0, res }); }
    }
    skin(&c.name, lines, p, profile(p, refs.bevel)?, taper(p, refs.taper)?, &c.materials)
}
/// A curve to set text on: lengths count in space, places and directions as seen from above.
struct Path { pts: Vec<Vec3>, at: Vec<f32>, cyclic: bool, long: f32 }
impl Path {
    fn new(l: &Line) -> Option<Self> { let pts: Vec<Vec3> = l.pts.iter().map(|p| p.p).collect(); if pts.len() < 2 { return None; } let n = pts.len(); let mut at = vec![0.0]; let mut long = 0.0; for i in 0..if l.cyclic { n } else { n - 1 } { long += pts[i].distance(pts[(i + 1) % n]); at.push(long); } (long > 0.0).then_some(Self { pts, at, cyclic: l.cyclic, long }) }
    /// The step a length falls in and how far into it.
    fn find(&self, x: f32) -> (usize, f32) { let x = if self.cyclic { x.rem_euclid(self.long) } else { x.clamp(0.0, self.long) }; let i = self.at.partition_point(|a| *a <= x).clamp(1, self.at.len() - 1) - 1; let d = self.at[i + 1] - self.at[i]; (i, if d > 0.0 { (x - self.at[i]) / d } else { 0.0 }) }
    /// The place at one length and the direction at another. The direction is that of a uniform cubic B-spline over the points, which rounds corners.
    fn at(&self, x: f32, middle: f32) -> (Vec2, Vec2) {
        let n = self.pts.len(); let (i, f) = self.find(x); let o = self.pts[i].lerp(self.pts[(i + 1) % n], f); let (i, t) = self.find(middle); let p = |k: isize| if self.cyclic { self.pts[k.rem_euclid(n as isize) as usize] } else { self.pts[k.clamp(0, n as isize - 1) as usize] }; let i = i as isize; let u = 1.0 - t;
        let d = p(i - 1) * (-0.5 * u * u) + p(i) * (1.5 * t * t - 2.0 * t) + p(i + 1) * (-1.5 * t * t + t + 0.5) + p(i + 2) * (0.5 * t * t); (o.truncate(), d.truncate().try_normalize().unwrap_or(Vec2::X))
    }
}
struct Pen { lines: Vec<Vec<Vec2>>, cur: Vec<Vec2>, last: Vec2, res: usize }
impl Pen {
    fn flush(&mut self) { let mut c = std::mem::take(&mut self.cur); while c.len() > 1 && c[0] == c[c.len() - 1] { c.pop(); } if c.len() > 2 { self.lines.push(c); } }
    fn curve(&mut self, b: Vec2, c: Vec2, d: Vec2) { let a = self.last; for i in 1..=self.res { let t = i as f32 / self.res as f32; self.cur.push(if i == self.res { d } else { cubic(a.extend(0.0), b.extend(0.0), c.extend(0.0), d.extend(0.0), t).truncate() }); } self.last = d; }
}
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.flush(); self.last = Vec2::new(x, y); self.cur.push(self.last); }
    fn line_to(&mut self, x: f32, y: f32) { let p = Vec2::new(x, y); if p != self.last { self.cur.push(p); self.last = p; } }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { let (a, q, d) = (self.last, Vec2::new(x1, y1), Vec2::new(x, y)); self.curve(a + (q - a) * (2.0 / 3.0), d + (q - d) * (2.0 / 3.0), d); }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) { self.curve(Vec2::new(x1, y1), Vec2::new(x2, y2), Vec2::new(x, y)); }
    fn close(&mut self) { self.flush(); }
}
