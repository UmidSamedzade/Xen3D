//! Curves and text to meshes, as Blender converts them (measured against it; see tests/fixtures/make_curves.py).
use crate::poly;
use std::f32::consts::{FRAC_PI_2, TAU};
use xen_core::*;

/// A sampled curve point.
#[derive(Clone, Copy, Debug)]
struct Pt { p: Vec3, radius: f32, tilt: f32 }
struct Line { pts: Vec<Pt>, cyclic: bool, bezier: bool, /// Where each control point's stretch starts, for `bevel_factor_mapping_*` SEGMENTS.
    knots: Vec<usize>, /// Way in and out at the open ends of Bezier splines.
    ends: Option<[Vec3; 2]>, smooth: bool, material: i32 }
fn want(p: &PropBag, key: &str, ok: &[&str]) -> Result<()> { let v = p.str(key); if v.is_empty() || ok.contains(&v) { Ok(()) } else { Err(XenError::unsupported(format!("curve {key} {v}"))) } }

/// As Blender's conversion: extrude, bevel_depth, bevel_resolution, fill mode, caps, offset, tilt, radius. `bevel` is the bevel object's curve.
pub fn curve_to_mesh(c: &Curve, bevel: Option<&Curve>) -> Result<Mesh> {
    if c.kind == "HAIR" { return Err(XenError::unsupported("meshes from hair curves")); }
    want(&c.props, "twist_mode", &["MINIMUM", "Z_UP"])?; want(&c.props, "bevel_mode", &["ROUND", "OBJECT"])?; if c.props.f32("twist_smooth") != 0.0 { return Err(XenError::unsupported("curve twist_smooth")); }
    if !matches!(c.props.get("taper_object"), None | Some(PropValue::None)) { return Err(XenError::unsupported("curve taper_object")); }
    let mut lines = vec![]; for (i, s) in c.splines.iter().enumerate() { if s.points.iter().any(|p| !p.co.is_finite()) { return Err(XenError::invalid(format!("spline {i} has a point that is not finite"))); } lines.push(sample(s)?); }
    let obj = match bevel { Some(b) if c.props.str("bevel_mode") == "OBJECT" => { let mut v = vec![]; for s in &b.splines { let l = sample(s)?; let l = tidy(l); if l.pts.len() > 1 { v.push((l.pts.iter().map(|p| Vec2::new(-p.p.x, p.p.y)).collect(), l.cyclic)); } } Some(v) } _ => None }; skin(&c.name, lines, &c.props, obj, &c.materials)
}
fn tidy(mut l: Line) -> Line { let at: Vec<Vec3> = l.knots.iter().map(|&k| l.pts[k.min(l.pts.len() - 1)].p).collect(); l.pts.dedup_by(|a, b| a.p == b.p); while l.cyclic && l.pts.len() > 1 && l.pts[0].p == l.pts[l.pts.len() - 1].p { l.pts.pop(); } let mut j = 0; l.knots = at.iter().map(|p| { while j + 1 < l.pts.len() && l.pts[j].p != *p { j += 1; } j }).collect(); l }

fn sample(s: &Spline) -> Result<Line> {
    let n = s.points.len(); let res = s.resolution.max(1) as usize; let mut l = Line { pts: vec![], cyclic: s.cyclic && n > 1, bezier: s.kind == "BEZIER", knots: vec![], ends: None, smooth: s.smooth, material: s.material_index as i32 }; if n == 0 { return Ok(l); }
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
fn skin(name: &str, lines: Vec<Line>, p: &PropBag, obj: Option<Vec<(Vec<Vec2>, bool)>>, materials: &[Option<Id<Material>>]) -> Result<Mesh> {
    let font = p.schema.ends_with("TextCurve"); let two_d = font || p.str("dimensions") == "2D"; let mut lines: Vec<Line> = lines.into_iter().filter(|l| !l.pts.is_empty()).collect(); let mut o = Out { rule: if p.str("fill_rule") == "NONZERO" { poly::FillRule::NonZero } else { poly::FillRule::EvenOdd }, m: Mesh { name: name.into(), materials: materials.to_vec(), face_offsets: vec![0], ..Default::default() }, uv: vec![], flat: vec![], mat: vec![] };
    let secs = match obj { Some(v) => v, None => section(p, two_d).into_iter().collect() }; let offset = p.f32("offset"); let fill = if two_d { match p.str("fill_mode") { "" | "HALF" => "BOTH", "FULL" => "NONE", m => m } } else { "NONE" }; let (front, back) = (matches!(fill, "BOTH" | "FRONT"), matches!(fill, "BOTH" | "BACK"));
    if two_d { for l in &mut lines { for p in &mut l.pts { p.p.z = 0.0; } } }
    if secs.is_empty() && (offset == 0.0 || !(front || back)) {
        // Nothing to give it a body: flat areas, or just the wire.
        if two_d && (front || back) { let loops = groups(&lines); for (mat, g) in loops { o.fill(&g, |q| Vec3::new(q.x as f32, q.y as f32, 0.0), false, true, mat)?; } return finish(o); }
        for l in &lines { let base = o.m.positions.len() as u32; let n = l.pts.len() as u32; o.m.positions.extend(l.pts.iter().map(|p| p.p)); for i in 1..n { o.m.edges.push([base + i - 1, base + i]); } if l.cyclic && n > 2 { o.m.edges.push([base + n - 1, base]); } } return Ok(o.m);
    }
    let mut lines: Vec<Line> = lines.into_iter().map(|mut l| { if l.bezier && l.cyclic && let Some(k) = l.knots.last().copied() { let n = l.pts.len(); l.pts.rotate_left(k); for q in &mut l.knots { *q = (*q + n - k) % n; } l.knots.sort_unstable(); } tidy(l) }).filter(|l| l.pts.len() > 1).collect();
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
        // In the plane a corner reaches out by 1 / cos of half its turn, to a limit.
        let miter: Vec<f32> = (0..n).map(|i| { let h = tan[i].dot(out[i]); if h > 1.0 / MITRE { 1.0 / h } else { 1.0 } }).collect();
        let ring = |r: f32, s: Vec2| { let i = r.floor() as usize; let f = r - i as f32; let (i, j) = (i % n, (i + 1) % n); let mix = |a: Vec3, b: Vec3| if f > 0.0 { a.lerp(b, f) } else { a }; let (a, b) = (l.pts[i], l.pts[j]); let num = |a: f32, b: f32| if f > 0.0 { a + (b - a) * f } else { a }; let (p, t, radius, tilt) = (mix(a.p, b.p), mix(tan[i], tan[j]).normalize_or_zero(), num(a.radius, b.radius), num(a.tilt, b.tilt));
            if two_d { p + Vec3::new(-t.y, t.x, 0.0) * ((s.x * radius + offset) * num(miter[i], miter[j])) + Vec3::Z * (s.y * radius) } else { let q = |i: usize| Quat::from_mat3(&Mat3::from_cols(up[i], tan[i].cross(up[i]), tan[i])); let (u, t) = if f > 0.0 { let q = q(i).slerp(q(j), f); (q * Vec3::X, q * Vec3::Z) } else { (up[i], tan[i]) }; let (sn, cs) = tilt.sin_cos(); let u = u * cs + t.cross(u) * sn; p + (u.cross(t) * s.x + u * s.y) * radius } };
        let steps = if cyc { n } else { n - 1 }; let range = cut(l, steps, p, f0, f1); let whole = range.is_none();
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
/// `font`: TTF or OTF bytes. None takes a plain sans serif from the system (or the file named by XEN_FONT), scaled so capitals are as tall as in
/// Blender's built-in font; an error says so if there is none.
pub fn text_to_mesh(c: &Curve, font: Option<&[u8]>) -> Result<Mesh> {
    let own; let data = match font { Some(f) => f, None => { let named = std::env::var("XEN_FONT").ok(); own = named.iter().map(|s| s.as_str()).chain(FONTS).find_map(|f| std::fs::read(f).ok()).ok_or_else(|| XenError::not_found("a font: this system has none of the usual sans serif fonts; load a .ttf or .otf, or name one in XEN_FONT"))?; &own[..] } };
    let face = ttf_parser::Face::parse(data, 0).map_err(|e| XenError::invalid(format!("this font cannot be read: {e}")))?; let p = &c.props; want(p, "overflow", &["NONE"])?; want(p, "bevel_mode", &["ROUND"])?; let em = face.units_per_em() as f32; let b = face.global_bounding_box(); let bb = (b.y_max as f32 - b.y_min as f32) / em;
    // Blender scales a font by the height of its bounding box.
    let (unit, asc, desc) = if font.is_none() { let cap = face.glyph_index('H').and_then(|g| face.glyph_bounding_box(g)).map(|r| r.y_max as f32 / em).filter(|h| *h > 0.0).unwrap_or(0.7); (0.682 / cap, 0.8, 0.2) } else { let k = if bb > 0.0 { 1.0 / bb } else { 1.0 }; (k, face.ascender() as f32 / em * k, -face.descender() as f32 / em * k) };
    let num = |k: &str, d: f32| if p.get(k).is_some() { p.f32(k) } else { d }; let size = num("size", 1.0); let (sc, sw, sl, shear) = (num("space_character", 1.0), num("space_word", 1.0), num("space_line", 1.0), p.f32("shear")); let k = unit / em; let res = if p.get("resolution_u").is_some() { p.i32("resolution_u").max(1) as usize } else { 12 };
    let body = p.str("body"); let rows: Vec<&str> = body.split('\n').collect(); let mut lines = vec![]; let y0 = match p.str("align_y") { "TOP" => -asc, "CENTER" => (desc - asc + (rows.len() - 1) as f32 * sl) * 0.5, "BOTTOM" => desc + (rows.len() - 1) as f32 * sl, _ => 0.0 };
    for (r, row) in rows.iter().enumerate() {
        let mut x = 0.0; let mut at = vec![]; for ch in row.chars() { let g = match ch { '\t' | '\r' => face.glyph_index(' '), _ => face.glyph_index(ch) }.ok_or_else(|| XenError::not_found(format!("a glyph for '{ch}' (U+{:04X}) in this font", ch as u32)))?; at.push((g, x)); x += face.glyph_hor_advance(g).unwrap_or(0) as f32 * k * if ch == ' ' { sw } else { 1.0 } + (sc - 1.0) * 0.5; }
        let left = match p.str("align_x") { "CENTER" => -x * 0.5, "RIGHT" => -x, _ => 0.0 }; let y = y0 - r as f32 * sl; let (ox, oy) = (p.f32("offset_x"), p.f32("offset_y"));
        for (g, gx) in at { let mut pen = Pen { lines: vec![], cur: vec![], last: Vec2::ZERO, res }; face.outline_glyph(g, &mut pen); pen.flush(); for l in pen.lines { let pts = l.iter().map(|q| { let q = *q * k; Pt { p: Vec3::new((q.x + left + gx + shear * q.y) * size + ox, (q.y + y) * size + oy, 0.0), radius: 1.0, tilt: 0.0 } }).collect(); lines.push(Line { pts, cyclic: true, bezier: false, knots: vec![0], ends: None, smooth: true, material: 0 }); } }
    }
    skin(&c.name, lines, p, None, &c.materials)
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
