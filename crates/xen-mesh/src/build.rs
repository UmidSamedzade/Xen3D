//! Solids from profiles. Each result has a UV map "UVMap" in metres (unrolled without distortion where the surface allows it)
//! and a Face Int attribute "chart": an id per natural chart (each cap, each profile span between sharp corners), named in `charts`.
use crate::poly;
use xen_core::*;
#[derive(Clone, Debug, Default)]
pub struct Built { pub mesh: Mesh, /// charts[i] names the faces whose "chart" is i.
    pub charts: Vec<String> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoftOptions { /// Each ring is a closed loop.
    pub closed: bool, /// The last ring joins the first.
    pub cyclic: bool, pub cap_start: bool, pub cap_end: bool, /// Radians: a profile corner turning more than this starts a new chart.
    pub chart_angle: f32 }
impl Default for LoftOptions { fn default() -> Self { Self { closed: true, cyclic: false, cap_start: true, cap_end: true, chart_angle: 0.6 } } }
#[derive(Clone, Debug, PartialEq)]
pub struct SweepOptions { /// The profile is a closed loop.
    pub closed: bool, /// The path is a closed loop.
    pub cyclic: bool, pub caps: bool, /// The profile's Y axis at the path's start; None: chosen for you.
    pub up: Option<Vec3>, /// Total turn along the path, radians; whole turns only on a closed path.
    pub twist: f32, /// Profile scale at each path point; empty: 1.
    pub scale: Vec<f32>, pub chart_angle: f32 }
impl Default for SweepOptions { fn default() -> Self { Self { closed: true, cyclic: false, caps: true, up: None, twist: 0.0, scale: vec![], chart_angle: 0.6 } } }

/// Joins rings of equal point count. `closed`: each ring is a loop. `caps`: close both ends. A ring whose points all coincide becomes a tip.
/// Closed results face outward whichever way the rings run.
pub fn loft(rings: &[Vec<Vec3>], closed: bool, caps: bool) -> Result<Built> { loft_ex(rings, &LoftOptions { closed, cap_start: caps, cap_end: caps, ..Default::default() }) }
pub fn loft_ex(rings: &[Vec<Vec3>], opt: &LoftOptions) -> Result<Built> {
    let n = rings.first().map(|r| r.len()).unwrap_or(0); if rings.len() < 2 { return Err(XenError::invalid(format!("a loft needs at least 2 rings, got {}", rings.len()))); }
    if n < if opt.closed { 3 } else { 2 } { return Err(XenError::invalid(format!("each ring needs at least {} points, got {n}", if opt.closed { 3 } else { 2 }))); }
    if let Some((i, r)) = rings.iter().enumerate().find(|(_, r)| r.len() != n) { return Err(XenError::invalid(format!("ring {i} has {} points and ring 0 has {n}; every ring needs the same count", r.len()))); }
    if let Some(i) = rings.iter().position(|r| r.iter().any(|p| !p.is_finite())) { return Err(XenError::invalid(format!("ring {i} has a point that is not finite"))); }
    if opt.cyclic && rings.len() < 3 { return Err(XenError::invalid("a cyclic loft needs at least 3 rings")); }
    let caps = [opt.cap_start, opt.cap_end].map(|c| c && opt.closed && !opt.cyclic); surface(rings, opt.closed, opt.cyclic, caps, Some(opt.chart_angle as f64), opt.chart_angle as f64, ["side", "start cap", "end cap"])
}

/// Collects charts: faces with their own UVs, then laid out side by side.
struct Charts { offsets: Vec<u32>, verts: Vec<u32>, uv: Vec<DVec2>, chart: Vec<i32>, names: Vec<String>, left: f64 }
impl Charts {
    fn new() -> Self { Self { offsets: vec![0], verts: vec![], uv: vec![], chart: vec![], names: vec![], left: 0.0 } }
    /// Adds a chart. Its UVs are turned to run counter-clockwise with the faces and moved to the right of the last.
    fn add(&mut self, name: String, faces: Vec<Vec<(u32, DVec2)>>) {
        let faces: Vec<Vec<(u32, DVec2)>> = faces.into_iter().map(|mut f| { f.dedup_by(|a, b| a.0 == b.0); while f.len() > 1 && f[0].0 == f[f.len() - 1].0 { f.pop(); } f }).filter(|f| f.len() > 2).collect(); if faces.is_empty() { return; }
        let area: f64 = faces.iter().map(|f| poly::signed_area(&f.iter().map(|x| x.1).collect::<Vec<_>>())).sum(); let flip = if area < 0.0 { DVec2::new(-1.0, 1.0) } else { DVec2::ONE };
        let (lo, hi) = faces.iter().flatten().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), x| (a.min(x.1 * flip), b.max(x.1 * flip))); let by = DVec2::new(self.left, 0.0) - lo; let id = self.names.len() as i32;
        for f in faces { for (v, u) in f { self.verts.push(v); self.uv.push(u * flip + by); } self.offsets.push(self.verts.len() as u32); self.chart.push(id); }
        self.left += (hi.x - lo.x) + (hi - lo).max_element() * 0.02; self.names.push(name);
    }
    fn finish(self, name: &str, positions: Vec<Vec3>, solid: bool) -> Result<Built> {
        let mut m = Mesh { name: name.into(), positions, face_offsets: self.offsets, corner_vert: self.verts, ..Default::default() }; let mut used = vec![false; m.positions.len()]; for &v in &m.corner_vert { used[v as usize] = true; }
        if used.iter().any(|u| !u) { let mut k = 0; let map: Vec<u32> = used.iter().map(|u| { k += *u as u32; k.wrapping_sub(1) }).collect(); let mut i = 0; m.positions.retain(|_| { i += 1; used[i - 1] }); for v in &mut m.corner_vert { *v = map[*v as usize]; } }
        crate::edit::rebuild_edges(&mut m); m.set_uv("UVMap", self.uv.iter().map(|u| u.as_vec2()).collect())?; m.set_attr("chart", Domain::Face, AttrData::Int(self.chart))?;
        // Turning faces over mirrors their charts too, so the texture reads the right way round from outside.
        if solid && poly::volume(&m) < 0.0 { crate::ops::reverse_faces(&mut m, None)?; face_up(&mut m); }
        Ok(Built { mesh: m, charts: self.names })
    }
}
/// Mirrors, in place, charts that read the wrong way round from outside.
fn face_up(m: &mut Mesh) {
    let Some(ch) = m.ints("chart", Domain::Face).map(|c| c.to_vec()) else { return }; let offs = std::mem::take(&mut m.face_offsets);
    if let Some(Attribute { data: AttrData::Float2(uv), .. }) = m.attributes.get_mut("UVMap") {
        let n = ch.iter().max().map_or(0, |c| *c as usize + 1); let mut of = vec![(0f64, f32::INFINITY, f32::NEG_INFINITY); n]; let row = |f: usize| offs[f] as usize..offs[f + 1] as usize;
        for (f, c) in ch.iter().enumerate() { let r = row(f); let o = &mut of[*c as usize]; let k = uv[r.start].as_dvec2(); for i in r.clone() { let j = if i + 1 == r.end { r.start } else { i + 1 }; o.0 += (uv[i].as_dvec2() - k).perp_dot(uv[j].as_dvec2() - k); o.1 = o.1.min(uv[i].x); o.2 = o.2.max(uv[i].x); } }
        for (f, c) in ch.iter().enumerate() { let o = of[*c as usize]; if o.0 < 0.0 { for u in &mut uv[row(f)] { u.x = o.1 + o.2 - u.x; } } }
    }
    m.face_offsets = offs;
}
/// Splits 0..n steps into spans at the sharp corners between them. A closed run starts at a sharp corner if it has one.
fn spans(n: usize, closed: bool, sharp: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    let start = if closed { (0..n).find(|&i| sharp(i)).unwrap_or(0) } else { 0 }; let mut out: Vec<Vec<usize>> = vec![]; for k in 0..n { let i = (start + k) % n; if k == 0 || sharp(i) { out.push(vec![]); } if let Some(l) = out.last_mut() { l.push(i); } } out
}
/// The grid of `rows` with charts split at corners sharper than `col` along the rings and `row` across them.
fn surface(rows: &[Vec<Vec3>], closed: bool, cyclic: bool, caps: [bool; 2], col: Option<f64>, row: f64, names: [&str; 3]) -> Result<Built> {
    let (nr, nc) = (rows.len(), rows[0].len()); let size = rows.iter().flatten().fold(0f32, |a, p| a.max(p.distance(rows[0][0]))); if size == 0.0 { return Err(XenError::invalid("every point is in the same place")); }
    let tip: Vec<bool> = rows.iter().map(|r| r.iter().all(|p| p.distance(r[0]) <= size * 1e-7)).collect(); let mut pos = vec![]; let mut id = vec![vec![0u32; nc]; nr];
    for (k, r) in rows.iter().enumerate() { for (i, p) in r.iter().enumerate() { if i == 0 || !tip[k] { pos.push(*p); } id[k][i] = pos.len() as u32 - 1; } }
    let p = |k: usize, i: usize| rows[k % nr][i % nc].as_dvec3(); let (steps, sides) = (if cyclic { nr } else { nr - 1 }, if closed { nc } else { nc - 1 }); let turn = |a: DVec3, b: DVec3| a.cross(b).length().atan2(a.dot(b));
    // A corner counts by its mean turn over the grid, weighted by length.
    let sharp_col = |i: usize| -> bool { let Some(lim) = col else { return false }; if !closed && i == 0 { return false; } let (mut s, mut w) = (0.0, 0.0); for k in 0..nr { let (a, b) = (p(k, i) - p(k, i + nc - 1), p(k, i + 1) - p(k, i)); let l = a.length().min(b.length()); s += turn(a, b) * l; w += l; } s > lim * w && w > 0.0 };
    let sharp_row = |k: usize| -> bool { if !cyclic && k == 0 { return false; } let (mut s, mut w) = (0.0, 0.0); for i in 0..nc { let (a, b) = (p(k, i) - p(k + nr - 1, i), p(k + 1, i) - p(k, i)); let l = a.length().min(b.length()); s += turn(a, b) * l; w += l; } s > row * w && w > 0.0 };
    let (cs, rs) = (spans(sides, closed, sharp_col), spans(steps, cyclic, sharp_row)); let mut c = Charts::new();
    for (ri, r) in rs.iter().enumerate() { for (ci, s) in cs.iter().enumerate() {
        let rk: Vec<usize> = r.iter().copied().chain([r[r.len() - 1] + 1]).map(|k| k % nr).collect(); let ck: Vec<usize> = s.iter().copied().chain([s[s.len() - 1] + 1]).map(|i| i % nc).collect(); let g = unroll(&|k, i| p(rk[k], ck[i]), rk.len(), ck.len());
        let faces = (0..r.len()).flat_map(|k| (0..s.len()).map(move |i| (k, i))).map(|(k, i)| [(k, i), (k, i + 1), (k + 1, i + 1), (k + 1, i)].map(|(k, i)| (id[rk[k]][ck[i]], g[k * ck.len() + i])).to_vec()).collect();
        c.add(match (rs.len(), cs.len()) { (1, 1) => names[0].into(), (_, 1) => format!("{} {ri}", names[0]), (1, _) => format!("{} {ci}", names[0]), _ => format!("{} {ri}.{ci}", names[0]) }, faces);
    } }
    for (e, on) in caps.iter().enumerate() { let k = if e == 0 { 0 } else { nr - 1 }; if !on || tip[k] { continue; } let q = poly::project(&rows[k]); let mut f: Vec<(u32, DVec2)> = id[k].iter().copied().zip(q).collect(); if e == 0 { f.reverse(); } c.add(names[e + 1].into(), vec![f]); }
    // Facing: by the volume between the ends, capped or not.
    let solid = closed && (cyclic || (caps[0] || tip[0]) && (caps[1] || tip[nr - 1])); let inward = closed && !solid && { let mut v = 0.0; let o = p(0, 0); let tri = |a: DVec3, b: DVec3, c: DVec3| (a - o).dot((b - o).cross(c - o)); for k in 0..steps { for i in 0..nc { v += tri(p(k, i), p(k, i + 1), p(k + 1, i + 1)) + tri(p(k, i), p(k + 1, i + 1), p(k + 1, i)); } } for i in 1..nc - 1 { v += tri(p(0, 0), p(0, i + 1), p(0, i)) + tri(p(nr - 1, 0), p(nr - 1, i), p(nr - 1, i + 1)); } v < 0.0 };
    let mut b = c.finish("Loft", pos, solid)?; if inward { crate::ops::reverse_faces(&mut b.mesh, None)?; face_up(&mut b.mesh); } Ok(b)
}
/// Flat places for a grid of points, true to length. A single strip unfolds exactly; a wider patch becomes a rectangle or a ring sector by its end
/// lengths, exact for cylinders, cones and extrusions.
fn unroll(p: &dyn Fn(usize, usize) -> DVec3, nr: usize, nc: usize) -> Vec<DVec2> {
    let mut g = vec![DVec2::ZERO; nr * nc];
    if nr == 2 || nc == 2 {
        // Unfold quad by quad over the shared edge, each as two triangles.
        let along_cols = nr == 2; let n = if along_cols { nc } else { nr }; let q = |s: usize, i: usize| if along_cols { p(s, i) } else { p(i, s) }; let mut flat = vec![[DVec2::ZERO; 2]; n]; flat[0][1] = DVec2::new(0.0, q(0, 0).distance(q(1, 0)));
        // The third point from two placed ones, across their line from `away`.
        let third = |a: DVec3, b: DVec3, c: DVec3, fa: DVec2, fb: DVec2, away: DVec2| { let e = b - a; let l = e.length(); let x = (c - a).dot(e) / l; let y = ((c - a) - e * (x / l)).length(); let u = (fb - fa).normalize_or(DVec2::X); let v = u.perp(); fa + u * x + if v.dot(away - fa) > 0.0 { -v } else { v } * y };
        let mut away = DVec2::new(-1.0, 0.0);
        for i in 1..n {
            let (a, b, c, d) = (q(0, i - 1), q(1, i - 1), q(0, i), q(1, i)); let [fa, fb] = flat[i - 1]; if i == 1 { away = fa - DVec2::X * (1.0 + a.distance(b)); }
            let (fc, fd) = if a == b { let dir = (fa - away).normalize_or(DVec2::X); (fa + dir * a.distance(c), fa + DVec2::from_angle(if c == a || d == a { 0.0 } else { (c - a).angle_between(d - a) }).rotate(dir) * a.distance(d)) } else { let fc = if a == c { fa } else { third(a, b, c, fa, fb, away) }; (fc, if d == b { fb } else if d == c { fc } else { third(b, c, d, fb, fc, if a == c { away } else { fa }) }) };
            if a != c || b != d { away = (fa + fb) * 0.5; } flat[i] = [fc, fd];
        }
        for i in 0..n { for s in 0..2 { g[if along_cols { s * nc + i } else { i * nc + s }] = flat[i][s]; } } return g;
    }
    let run = |k: usize| { let mut s = vec![0.0; nc]; for i in 1..nc { s[i] = s[i - 1] + p(k, i).distance(p(k, i - 1)); } s }; let rows: Vec<Vec<f64>> = (0..nr).map(run).collect(); let mut v = vec![0.0; nr]; for k in 1..nr { v[k] = v[k - 1] + (0..nc).map(|i| p(k, i).distance(p(k - 1, i))).sum::<f64>() / nc as f64; }
    // Where a ring has no length (a tip) take its neighbour's spacing.
    let frac = |k: usize, i: usize| { let r = (0..nr).map(|d| if k + d < nr && rows[k + d][nc - 1] > 0.0 { k + d } else if d <= k && rows[k - d][nc - 1] > 0.0 { k - d } else { NONE_ROW }).find(|r| *r != NONE_ROW).unwrap_or(0); let l = rows[r][nc - 1]; if l > 0.0 { rows[r][i] / l } else { i as f64 / (nc - 1) as f64 } };
    let (w0, w1, s) = (rows[0][nc - 1], rows[nr - 1][nc - 1], v[nr - 1]); let mean = rows.iter().map(|r| r[nc - 1]).sum::<f64>() / nr as f64; let grow = if s > 0.0 { (w1 - w0) / s } else { 0.0 };
    for k in 0..nr { for i in 0..nc { let f = frac(k, i); g[k * nc + i] = if (w1 - w0).abs() < mean * 0.02 { DVec2::new(f * mean, v[k]) } else { let phi = grow.abs().min(std::f64::consts::TAU); let r = if grow > 0.0 { w0 / phi + v[k] } else { w1 / phi + s - v[k] }; let a = f * phi; let d = DVec2::new(a.sin(), a.cos()) * r; if grow > 0.0 { DVec2::new(d.x, -d.y) * DVec2::new(1.0, -1.0) } else { DVec2::new(d.x, d.y) } }; } } g
}
const NONE_ROW: usize = usize::MAX;

fn clean(l: &[Vec2], what: &str) -> Result<Vec<DVec2>> {
    if let Some(i) = l.iter().position(|p| !p.is_finite()) { return Err(XenError::invalid(format!("{what} point {i} is not finite"))); } let mut o: Vec<DVec2> = l.iter().map(|p| p.as_dvec2()).collect(); o.dedup(); while o.len() > 1 && o[0] == o[o.len() - 1] { o.pop(); }
    if o.len() < 3 { return Err(XenError::invalid(format!("{what} needs at least 3 different points, got {}", o.len()))); } if poly::signed_area(&o) == 0.0 { return Err(XenError::invalid(format!("{what} has no area"))); } Ok(o)
}
/// A closed outline with holes, from z 0 to `height`. Either winding is accepted.
pub fn extrude_polygon(outline: &[Vec2], holes: &[Vec<Vec2>], height: f32) -> Result<Built> {
    if height == 0.0 || !height.is_finite() { return Err(XenError::invalid(format!("height is {height}; it must not be 0"))); } let (z0, z1) = (height.min(0.0), height.max(0.0));
    let mut loops = vec![clean(outline, "the outline")?]; for (i, h) in holes.iter().enumerate() { loops.push(clean(h, &format!("hole {i}"))?); } let area: Vec<f64> = loops.iter().map(|l| poly::signed_area(l)).collect(); for (i, l) in loops.iter_mut().enumerate() { if (area[i] < 0.0) != (i > 0) { l.reverse(); } }
    let want = area[0].abs() - area[1..].iter().map(|a| a.abs()).sum::<f64>(); let n: usize = loops.iter().map(|l| l.len()).sum(); let (pts, tris) = poly::fill(&loops, poly::FillRule::NonZero)?; let got: f64 = tris.iter().map(|t| poly::orient(pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]) * 0.5).sum();
    if pts.len() != n || (got - want).abs() > area[0].abs() * 1e-6 { return Err(XenError::invalid("the outline and holes must not cross themselves or each other, and every hole must lie inside the outline")); }
    let mut pos: Vec<Vec3> = pts.iter().map(|p| Vec3::new(p.x as f32, p.y as f32, z0)).collect(); pos.extend(pts.iter().map(|p| Vec3::new(p.x as f32, p.y as f32, z1))); let up = n as u32; let mut c = Charts::new(); let mut s = 0usize; let h = (z1 - z0) as f64;
    for (li, l) in loops.iter().enumerate() {
        let k = l.len(); let sharp = |i: usize| { let (a, b) = (l[i] - l[(i + k - 1) % k], l[(i + 1) % k] - l[i]); a.perp_dot(b).abs().atan2(a.dot(b)) > 0.6 }; let sp = spans(k, true, sharp); let many = sp.len() > 1;
        for (j, span) in sp.iter().enumerate() { let mut x = 0.0; let faces = span.iter().map(|&i| { let e = (i + 1) % k; let (a, b) = ((s + i) as u32, (s + e) as u32); let y = x + l[i].distance(l[e]); let f = vec![(a, DVec2::new(x, 0.0)), (b, DVec2::new(y, 0.0)), (b + up, DVec2::new(y, h)), (a + up, DVec2::new(x, h))]; x = y; f }).collect(); let base = if li == 0 { "side".to_string() } else { format!("hole {} side", li - 1) }; c.add(if many { format!("{base} {j}") } else { base }, faces); }
        s += k;
    }
    let flat: Vec<Vec<u32>> = if holes.is_empty() { vec![(0..up).collect()] } else { tris.iter().map(|t| t.to_vec()).collect() };
    c.add("bottom".into(), flat.iter().map(|f| f.iter().rev().map(|&v| (v, pts[v as usize])).collect()).collect()); c.add("top".into(), flat.iter().map(|f| f.iter().map(|&v| (v + up, pts[v as usize])).collect()).collect()); let mut b = c.finish("Extrusion", pos, true)?; b.mesh.name = "Extrusion".into(); Ok(b)
}
/// Turns (radius, height) pairs round `axis` through the origin, starting from the X side (for axis Z). Points at radius 0 become poles; a full
/// turn closes. A profile that ends off the axis leaves that end open; one whose last point repeats the first is a ring, capped when the turn is
/// partial.
pub fn revolve(profile: &[Vec2], axis: Vec3, angle: f32, seg: u32) -> Result<Built> {
    let Some(ax) = axis.as_dvec3().try_normalize() else { return Err(XenError::invalid("the axis has no length")) }; let full = angle.abs() as f64 > std::f64::consts::TAU - 1e-5; if angle == 0.0 || !angle.is_finite() { return Err(XenError::invalid("the angle must not be 0")); } if seg < if full { 3 } else { 1 } || seg > 1 << 20 { return Err(XenError::invalid(format!("seg is {seg}; a full turn needs at least 3"))); }
    if let Some(i) = profile.iter().position(|p| !p.is_finite() || p.x < 0.0) { return Err(XenError::invalid(format!("profile point {i} is {:?}; the radius must be 0 or more", profile[i]))); }
    let mut pr: Vec<DVec2> = profile.iter().map(|p| p.as_dvec2()).collect(); pr.dedup(); let ring = pr.len() > 3 && pr[0] == pr[pr.len() - 1]; if ring { pr.pop(); } if pr.len() < 2 { return Err(XenError::invalid("the profile needs at least 2 different points")); }
    let q = glam::DQuat::from_rotation_arc(DVec3::Z, ax); let cols = if full { seg } else { seg + 1 }; let turn = if full { std::f64::consts::TAU } else { angle as f64 };
    let rows: Vec<Vec<Vec3>> = pr.iter().map(|r| (0..cols).map(|i| { let a = turn * i as f64 / seg as f64; let (s, c) = if full && (i as u64 * 4).is_multiple_of(seg as u64) { [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][(i as u64 * 4 / seg as u64) as usize % 4] } else { a.sin_cos() }; (q * DVec3::new(r.x * c, r.x * s, r.y)).as_vec3() }).collect()).collect();
    let mut b = surface(&rows, full, ring, [false; 2], None, 0.6, ["side", "", ""])?;
    if ring && !full {
        // Close the two ends with the profile itself.
        let mut m = std::mem::take(&mut b.mesh); let find = |p: Vec3, m: &Mesh| m.positions.iter().position(|q| *q == p).unwrap_or(0) as u32; let left = m.uv("UVMap").map(|u| u.iter().map(|u| u.x).fold(0.0, f32::max)).unwrap_or(0.0); let (mut uv, mut chart) = (m.uv("UVMap").unwrap_or(&[]).to_vec(), m.ints("chart", Domain::Face).unwrap_or(&[]).to_vec());
        let w = pr.iter().map(|p| p.x as f32).fold(0.0, f32::max); let lo = pr.iter().fold(DVec2::INFINITY, |a, p| a.min(*p)); for (e, col) in [0, cols as usize - 1].into_iter().enumerate() { for (r, p) in rows.iter().zip(&pr) { m.corner_vert.push(find(r[col], &m)); let u = (*p - lo).as_vec2(); uv.push(Vec2::new(left * 1.02 + e as f32 * w * 1.05 + u.x, u.y)); } m.face_offsets.push(m.corner_vert.len() as u32); chart.push(b.charts.len() as i32); b.charts.push(["start cap", "end cap"][e].into()); }
        crate::edit::rebuild_edges(&mut m); m.set_uv("UVMap", uv)?; m.set_attr("chart", Domain::Face, AttrData::Int(chart))?; crate::ops::recalc_face_normals(&mut m, None)?; face_up(&mut m); b.mesh = m;
    }
    b.mesh.name = "Revolve".into(); Ok(b)
}
/// Carries a profile (x, y) along a path without needless turning; corners are mitred so the section keeps its size.
pub fn sweep(profile: &[Vec2], path: &[Vec3], opt: &SweepOptions) -> Result<Built> {
    let mut idx: Vec<usize> = (0..path.len()).collect(); idx.dedup_by(|a, b| path[*a] == path[*b]); if opt.cyclic { while idx.len() > 1 && path[idx[0]] == path[idx[idx.len() - 1]] { idx.pop(); } } let pt: Vec<DVec3> = idx.iter().map(|&i| path[i].as_dvec3()).collect(); let n = pt.len(); if n < if opt.cyclic { 3 } else { 2 } { return Err(XenError::invalid(format!("the path needs at least {} different points", if opt.cyclic { 3 } else { 2 }))); } if pt.iter().any(|p| !p.is_finite()) { return Err(XenError::invalid("a path point is not finite")); }
    if !opt.scale.is_empty() && opt.scale.len() != path.len() { return Err(XenError::invalid(format!("scale has {} values for {} path points", opt.scale.len(), path.len()))); }
    let seg = |i: usize| (pt[(i + 1) % n] - pt[i % n]).normalize_or_zero(); let ends = |i: usize| -> (DVec3, DVec3) { if opt.cyclic { (seg(i + n - 1), seg(i)) } else if i == 0 { (seg(0), seg(0)) } else if i == n - 1 { (seg(n - 2), seg(n - 2)) } else { (seg(i - 1), seg(i)) } }; let tan: Vec<DVec3> = (0..n).map(|i| { let (a, b) = ends(i); (a + b).try_normalize().unwrap_or(b) }).collect();
    let side = |t: DVec3, u: DVec3| (u - t * t.dot(u)).try_normalize(); let first = match opt.up { Some(u) => side(tan[0], u.as_dvec3()).ok_or_else(|| XenError::invalid("`up` runs along the path; choose another direction"))?, None => side(tan[0], if tan[0].z.abs() < 0.9 { DVec3::Z } else { DVec3::Y }).unwrap_or(DVec3::X) };
    // Double reflection (Wang et al. 2008) keeps the frame from spinning.
    let carry = |y: DVec3, i: usize, j: usize| { let v = pt[j] - pt[i]; let c = v.length_squared(); let (yl, tl) = (y - v * (2.0 / c * v.dot(y)), tan[i] - v * (2.0 / c * v.dot(tan[i]))); let w = tan[j] - tl; let d = w.length_squared(); if d < 1e-24 { yl } else { yl - w * (2.0 / d * w.dot(yl)) } }; let mut y = vec![first]; for i in 1..n { let k = carry(y[i - 1], i - 1, i); y.push(side(tan[i], k).unwrap_or(k)); }
    let mut len = vec![0.0; n + 1]; for i in 0..n { len[i + 1] = len[i] + pt[(i + 1) % n].distance(pt[i]); } let total = if opt.cyclic { len[n] } else { len[n - 1] }; let slack = if opt.cyclic { let e = carry(y[n - 1], n - 1, 0); let g = e.cross(y[0]).dot(tan[0]).atan2(e.dot(y[0])); let t = opt.twist as f64; g + (t / std::f64::consts::TAU).round() * std::f64::consts::TAU } else { opt.twist as f64 };
    let rings: Vec<Vec<Vec3>> = (0..n).map(|i| { let q = glam::DQuat::from_axis_angle(tan[i], slack * len[i] / total); let y = q * y[i]; let x = y.cross(tan[i]); let k = if opt.scale.is_empty() { 1.0 } else { opt.scale[idx[i]] as f64 }; let (a, b) = ends(i); let half = ((1.0 + a.dot(b)) * 0.5).max(0.0).sqrt().max(0.25); let bend = (b - a).try_normalize(); // stretch across the bend by 1 / cos of half the turn
        profile.iter().map(|p| { let mut d = (x * p.x as f64 + y * p.y as f64) * k; if let Some(u) = bend { d += u * d.dot(u) * (1.0 / half - 1.0); } (pt[i] + d).as_vec3() }).collect() }).collect();
    let mut b = loft_ex(&rings, &LoftOptions { closed: opt.closed, cyclic: opt.cyclic, cap_start: opt.caps, cap_end: opt.caps, chart_angle: opt.chart_angle })?; b.mesh.name = "Sweep".into(); Ok(b)
}
/// Rounds a closed polygon's corners: one radius for all, or one a corner (0 keeps it sharp). `seg` steps an arc. Radii shrink to fit their sides.
pub fn round_corners(poly: &[Vec2], radii: &[f32], seg: u32) -> Result<Vec<Vec2>> {
    let n = poly.len(); if n < 3 { return Err(XenError::invalid(format!("a polygon needs at least 3 points, got {n}"))); } if radii.len() != 1 && radii.len() != n { return Err(XenError::invalid(format!("give one radius or one a corner: {} given, {n} corners", radii.len()))); } if seg == 0 { return Err(XenError::invalid("seg must be at least 1")); }
    if radii.iter().any(|r| r.is_nan() || *r < 0.0) { return Err(XenError::invalid("a radius is negative")); }
    let p = |i: usize| poly[i % n].as_dvec2(); let mut out = vec![];
    // The cut each corner wants off its sides, then what the sides allow.
    let bend: Vec<(DVec2, DVec2, f64, f64)> = (0..n).map(|i| { let (a, b) = (p(i + n - 1) - p(i), p(i + 1) - p(i)); let (u, v) = (a.normalize_or_zero(), b.normalize_or_zero()); let g = u.perp_dot(v).abs().atan2(u.dot(v)); let r = radii[if radii.len() == 1 { 0 } else { i }] as f64; let t = if r > 0.0 && g > 1e-6 && g < std::f64::consts::PI - 1e-4 { r / (g * 0.5).tan() } else { 0.0 }; (u, v, g, t) }).collect();
    for i in 0..n {
        let (u, v, g, want) = bend[i]; if want == 0.0 { out.push(poly[i]); continue; } let fit = |l: f64, other: f64| if want + other > l { l * want / (want + other) } else { want }; let t = fit(p(i).distance(p(i + n - 1)), bend[(i + n - 1) % n].3).min(fit(p(i).distance(p(i + 1)), bend[(i + 1) % n].3)); let r = t * (g * 0.5).tan();
        let c = p(i) + (u + v).normalize_or_zero() * (r / (g * 0.5).sin()); let s = p(i) + u * t - c; let turn = (std::f64::consts::PI - g) * if u.perp_dot(v) < 0.0 { 1.0 } else { -1.0 }; for k in 0..=seg { out.push((c + DVec2::from_angle(turn * k as f64 / seg as f64).rotate(s)).as_vec2()); }
    }
    out.dedup(); while out.len() > 1 && out[0] == out[out.len() - 1] { out.pop(); } Ok(out)
}
