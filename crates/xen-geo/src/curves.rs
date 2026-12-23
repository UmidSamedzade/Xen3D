//! Curves as the points they are drawn with: their places, what attributes are there, lengths, directions and normals.
use crate::{geo::*, value::*};
use rayon::prelude::*;
use xen_core::{glam::Vec4, *};

pub const CATMULL: i32 = 0; pub const POLY: i32 = 1; pub const BEZIER: i32 = 2; pub const NURBS: i32 = 3;
pub const VECTOR: i32 = 2;
fn cubic(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> Vec3 { let u = 1.0 - t; a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t) }

/// Curves drawn at their resolution. Each drawn point is a sum of control points (`start`, `items`), but Bézier places come from the handles.
pub struct Fine { pub offsets: Vec<u32>, pub positions: Vec<Vec3>, start: Vec<u32>, items: Vec<(u32, f32)>, /// The drawn point at each control point, but for NURBS.
    pub at: Vec<u32>, pub plain: bool }
struct Part_ { sizes: Vec<u32>, positions: Vec<Vec3>, counts: Vec<u32>, items: Vec<(u32, f32)>, at: Vec<u32> }

impl Fine {
    pub fn new(c: &Curves) -> Fine {
        let ty = c.types(); if ty.iter().all(|t| *t == POLY) { return Fine { offsets: c.offsets.clone(), positions: c.positions.clone(), start: vec![], items: vec![], at: (0..c.positions.len() as u32).collect(), plain: true }; }
        let (cyc, res) = (c.cyclic(), c.resolution()); let (hl, hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point)); let (tl, tr) = (c.ints("handle_type_left", Domain::Point, 0), c.ints("handle_type_right", Domain::Point, 0)); let (ord, mode) = (c.ints("nurbs_order", CURVE, 4), c.ints("knots_mode", CURVE, 0)); let w = c.floats("nurbs_weight", Domain::Point, 1.0);
        const CHUNK: usize = 256; let parts: Vec<Part_> = (0..c.len().div_ceil(CHUNK)).into_par_iter().map(|b| {
            let mut p = Part_ { sizes: vec![], positions: vec![], counts: vec![], items: vec![], at: vec![] };
            for i in b * CHUNK..((b + 1) * CHUNK).min(c.len()) {
                let r = c.span(i); let n = r.len(); let s = r.start; let before = p.positions.len(); let first = p.counts.len(); let res = res[i].max(1) as usize; let pos = &c.positions; let put = |p: &mut Part_, at: Vec3, w: &[(u32, f32)]| { p.positions.push(at); p.items.extend_from_slice(w); p.counts.push(w.len() as u32); }; let local = |p: &Part_| (p.positions.len() - before) as u32;
                let poly = |p: &mut Part_, keep: bool| for k in 0..n { if keep { p.at.push(k as u32); } put(p, pos[s + k], &[((s + k) as u32, 1.0)]); };
                match ty[i] {
                    CATMULL if n > 1 => { let segs = if cyc[i] { n } else { n - 1 }; let q = |k: isize| -> u32 { (s + if cyc[i] { k.rem_euclid(n as isize) as usize } else { k.clamp(0, n as isize - 1) as usize }) as u32 }; for k in 0..n { p.at.push((k * res) as u32); } for k in 0..segs as isize { let ix = [q(k - 1), q(k), q(k + 1), q(k + 2)]; for j in 0..res { let t = j as f32 / res as f32; let (t2, t3) = (t * t, t * t * t); let w = [0.5 * (2.0 * t2 - t - t3), 0.5 * (2.0 - 5.0 * t2 + 3.0 * t3), 0.5 * (t + 4.0 * t2 - 3.0 * t3), 0.5 * (t3 - t2)]; if j == 0 { put(&mut p, pos[ix[1] as usize], &[(ix[1], 1.0)]); } else { let at = (0..4).map(|a| pos[ix[a] as usize] * w[a]).sum(); put(&mut p, at, &std::array::from_fn::<_, 4, _>(|a| (ix[a], w[a]))); } } } if !cyc[i] { put(&mut p, pos[s + n - 1], &[((s + n - 1) as u32, 1.0)]); } }
                    BEZIER if n > 1 => { for k in 0..n { let l = local(&p); p.at.push(l); let (a, b) = (s + k, s + (k + 1) % n); put(&mut p, pos[a], &[(a as u32, 1.0)]); if k + 1 == n && !cyc[i] || tr[a] == VECTOR && tl[b] == VECTOR { continue; } for j in 1..res { let t = j as f32 / res as f32; put(&mut p, cubic(pos[a], hr[a], hl[b], pos[b], t), &[(a as u32, 1.0 - t), (b as u32, t)]); } } }
                    NURBS => { let o = ord[i].max(2) as usize; p.at.extend(std::iter::repeat_n(u32::MAX, n)); match knots(n, o, cyc[i], mode[i]) { None => poly(&mut p, false), Some(kn) => {
                        let m = kn.len() - o; let mut b = vec![0f32; o]; let mut l: Vec<(u32, f32)> = vec![]; let mut one = |p: &mut Part_, sp: usize, u: f32| { basis(&kn, o, sp, u, &mut b); l.clear(); let mut sum = 0.0; for (r, b) in b.iter().enumerate() { let q = s + (sp + 1 + r - o) % n; let b = *b * w[q]; if b != 0.0 { sum += b; l.push((q as u32, b)); } } if sum != 0.0 { for x in &mut l { x.1 /= sum; } } put(p, l.iter().map(|x| pos[x.0 as usize] * x.1).sum(), &l); };
                        let mut last = o - 1; for sp in o - 1..m { if kn[sp + 1] <= kn[sp] { continue; } last = sp; for j in 0..res { one(&mut p, sp, kn[sp] + (kn[sp + 1] - kn[sp]) * j as f32 / res as f32); } } if !cyc[i] { one(&mut p, last, kn[m]); }
                    } } }
                    _ => poly(&mut p, true),
                }
                let _ = first; p.sizes.push((p.positions.len() - before) as u32);
            } p
        }).collect();
        let mut o = Fine { offsets: vec![0], positions: vec![], start: vec![0], items: vec![], at: Vec::with_capacity(c.positions.len()), plain: false }; for p in parts { o.positions.extend(p.positions); let mut e = o.items.len() as u32; o.start.extend(p.counts.iter().map(|c| { e += c; e })); o.items.extend(p.items); o.at.extend(p.at); for s in p.sizes { let l = o.offsets[o.offsets.len() - 1]; o.offsets.push(l + s); } }
        for i in 0..c.len() { let b = o.offsets[i]; for a in &mut o.at[c.span(i)] { if *a != u32::MAX { *a += b; } } } o
    }
    pub fn len(&self) -> usize { self.offsets.len() - 1 }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn span(&self, i: usize) -> std::ops::Range<usize> { self.offsets[i] as usize..self.offsets[i + 1] as usize }
    /// The control point nearest to each drawn point, by weight.
    pub fn nearest(&self) -> Vec<u32> { if self.plain { return (0..self.positions.len() as u32).collect(); } (0..self.positions.len()).map(|i| self.items[self.start[i] as usize..self.start[i + 1] as usize].iter().fold((0, f32::MIN), |a, x| if x.1 > a.1 { *x } else { a }).0).collect() }
    /// Values of control points at the drawn points.
    pub fn attr(&self, c: &Col) -> Col {
        if self.plain { return c.clone(); } let n = self.positions.len(); let row = |i: usize| &self.items[self.start[i] as usize..self.start[i + 1] as usize]; fn go<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> { (0..n).into_par_iter().with_min_len(2048).map(f).collect() }
        fn most(r: &[(u32, f32)]) -> usize { r.iter().fold((0, f32::MIN), |a, x| if x.1 > a.1 { (x.0 as usize, x.1) } else { a }).0 }
        match c { Col::F(v) => Col::F(go(n, |i| row(i).iter().map(|x| v[x.0 as usize] * x.1).sum())), Col::V(v) => Col::V(go(n, |i| row(i).iter().map(|x| v[x.0 as usize] * x.1).sum())), Col::C(v) => Col::C(go(n, |i| row(i).iter().map(|x| v[x.0 as usize] * x.1).sum::<Vec4>())), Col::I(v) => Col::I(go(n, |i| { let r = row(i); if r.len() == 1 { v[r[0].0 as usize] } else { r.iter().map(|x| v[x.0 as usize] as f32 * x.1).sum::<f32>().round() as i32 } })), Col::B(v) => Col::B(go(n, |i| row(i).iter().map(|x| v[x.0 as usize] as u8 as f32 * x.1).sum::<f32>() >= 0.5)),
            Col::Q(v) => Col::Q(go(n, |i| { let r = row(i); let q0 = v[r[0].0 as usize]; let mut s = Vec4::ZERO; for x in r { let q = v[x.0 as usize]; s += Vec4::from(q) * if q.dot(q0) < 0.0 { -x.1 } else { x.1 }; } Quat::from_vec4(s.normalize_or(Vec4::W)) })), o => o.take(&go(n, |i| most(row(i)) as u32)) }
    }
    pub fn tangents(&self, c: &Curves) -> Vec<Vec3> {
        let (ty, cyc) = (c.types(), c.cyclic()); let (hl, hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point)); let mut o = vec![Vec3::ZERO; self.positions.len()];
        split(&self.offsets, &mut o).into_par_iter().enumerate().with_min_len(64).for_each(|(i, o)| { let r = self.span(i); directions(&self.positions[r], cyc[i], o); if ty[i] == BEZIER && !cyc[i] && o.len() > 1 { let r = c.span(i); let d = hr[r.start] - c.positions[r.start]; if d.length() > 1e-5 { o[0] = d.normalize(); } let e = r.end - 1; let d = c.positions[e] - hl[e]; if d.length() > 1e-5 { let l = o.len() - 1; o[l] = d.normalize(); } } }); o
    }
    pub fn normals(&self, c: &Curves, t: &[Vec3]) -> Vec<Vec3> {
        let (cyc, mode) = (c.cyclic(), c.ints("normal_mode", CURVE, 0)); let free = if mode.contains(&2) { let v = self.attr(&Col::V(c.vecs("custom_normal", Domain::Point))); Vec3::get(&v).to_vec() } else { vec![] }; let tilt = c.attributes.contains_key("tilt").then(|| { let v = self.attr(&Col::F(c.floats("tilt", Domain::Point, 0.0))); f32::get(&v).to_vec() }); let mut o = vec![Vec3::ZERO; self.positions.len()];
        split(&self.offsets, &mut o).into_par_iter().enumerate().with_min_len(64).for_each(|(i, o)| { let r = self.span(i); let t = &t[r.clone()]; match mode[i] { 2 => for (o, v) in o.iter_mut().zip(&free[r.clone()]) { *o = v.normalize_or_zero(); }, 1 => for (o, t) in o.iter_mut().zip(t) { *o = across(*t); }, _ => twist(t, cyc[i], o) } if let Some(w) = &tilt { for (k, o) in o.iter_mut().enumerate() { let a = w[r.start + k]; if a != 0.0 { *o = turn(*o, t[k], a); } } } }); o
    }
}
/// Slices of a column, one a curve.
pub fn split<'a, T>(offsets: &[u32], v: &'a mut [T]) -> Vec<&'a mut [T]> { let mut v = v; let mut o = Vec::with_capacity(offsets.len()); for w in offsets.windows(2) { let (a, b) = v.split_at_mut((w[1] - w[0]) as usize); o.push(a); v = b; } o }
fn turn(v: Vec3, axis: Vec3, a: f32) -> Vec3 { let (s, c) = a.sin_cos(); v * c + axis.cross(v) * s + axis * (axis.dot(v) * (1.0 - c)) }
/// Level and square to the direction.
fn across(t: Vec3) -> Vec3 { if t.x.abs() + t.y.abs() < 1e-4 { Vec3::X } else { Vec3::new(t.y, -t.x, 0.0).normalize() } }
pub fn directions(p: &[Vec3], cyclic: bool, o: &mut [Vec3]) {
    let n = p.len(); if n < 2 { o.fill(Vec3::Z); return; } let seg = |a: usize| (p[(a + 1) % n] - p[a]).normalize_or_zero(); let mut used = false; let mut prev = if cyclic { seg(n - 1) } else { Vec3::ZERO };
    for i in 0..n { let next = if i + 1 < n || cyclic { seg(i) } else { Vec3::ZERO }; let s = prev + next; let l = s.length(); o[i] = if l > 1e-4 { s / l } else if next != Vec3::ZERO { next } else { prev }; used |= o[i] == Vec3::ZERO; prev = next; }
    // Points on top of each other take the direction of those beside them.
    if used { let mut last = o.iter().copied().find(|v| *v != Vec3::ZERO).unwrap_or(Vec3::Z); for v in o { if *v == Vec3::ZERO { *v = last; } last = *v; } }
}
fn twist(t: &[Vec3], cyclic: bool, o: &mut [Vec3]) {
    if t.is_empty() { return; } let step = |v: Vec3, a: Vec3, b: Vec3| { let d = a.dot(b).clamp(-1.0, 1.0); let x = a.cross(b); let l = x.length(); if l < 1e-6 { v } else { turn(v, x / l, l.atan2(d)).normalize_or_zero() } };
    o[0] = across(t[0]); for i in 1..t.len() { o[i] = step(o[i - 1], t[i - 1], t[i]); } if !cyclic || t.len() < 2 { return; }
    let n = t.len(); let end = step(o[n - 1], t[n - 1], t[0]); let a = end.cross(o[0]).dot(t[0]).atan2(end.dot(o[0])); if a.abs() > 1e-6 { for (i, v) in o.iter_mut().enumerate().skip(1) { *v = turn(*v, t[i], a * i as f32 / n as f32); } }
}

/// Knots over the control points, those that a closed curve sees twice included. None: the curve is too short for its order and is drawn as straight lines.
fn knots(n: usize, o: usize, cyclic: bool, mode: i32) -> Option<Vec<f32>> {
    let p = o - 1; if n < o { return None; } if mode >= 2 { if cyclic { if !n.is_multiple_of(p) { return None; } } else if mode == 2 && n <= o || n < o { return None; } } let m = if cyclic { n + p } else { n }; let len = m + o;
    Some(match mode {
        1 => { let end = if cyclic { n + 2 - o } else { n + 1 - o }; (0..len).map(|i| (i as i64 - p as i64).clamp(0, end as i64) as f32).collect() }
        2 => (0..len).map(|i| if i < 2 { 0.0 } else { ((i - 2) / p + 1) as f32 }).collect(), 3 => (0..len).map(|i| if i < o { 0.0 } else { ((i - o) / p + 1) as f32 }).collect(), _ => (0..len).map(|i| i as f32).collect(),
    })
}
fn basis(k: &[f32], o: usize, sp: usize, u: f32, w: &mut [f32]) { w.fill(0.0); w[0] = 1.0; for d in 1..o { let mut carry = 0.0; for r in 0..d { let (lo, hi) = (k[sp + 1 + r - d], k[sp + 1 + r]); let q = if hi > lo { w[r] / (hi - lo) } else { 0.0 }; w[r] = carry + (hi - u) * q; carry = (u - lo) * q; } w[d] = carry; } }

/// Lengths along the drawn curves, and where a length is.
pub struct Lengths { pub fine: Fine, /// Up to the end of each stretch; one more than the points where a curve closes.
    sums: Vec<f32>, start: Vec<u32> }
impl Lengths {
    pub fn new(c: &Curves) -> Lengths { Self::of(Fine::new(c), &c.cyclic()) }
    pub fn of(fine: Fine, cyc: &[bool]) -> Lengths {
        let mut start = vec![0u32]; for (i, cy) in cyc.iter().enumerate() { let n = fine.span(i).len(); start.push(start[i] + if n < 2 { 0 } else if *cy { n } else { n - 1 } as u32); } let mut sums = vec![0f32; *start.last().unwrap_or(&0) as usize];
        split(&start, &mut sums).into_par_iter().enumerate().with_min_len(64).for_each(|(i, o)| { let p = &fine.positions[fine.span(i)]; let n = p.len(); let mut s = 0.0; for (k, o) in o.iter_mut().enumerate() { s += p[k].distance(p[(k + 1) % n]); *o = s; } }); Lengths { fine, sums, start }
    }
    fn part(&self, i: usize) -> &[f32] { &self.sums[self.start[i] as usize..self.start[i + 1] as usize] }
    pub fn total(&self, i: usize) -> f32 { self.part(i).last().copied().unwrap_or(0.0) }
    /// Length from the start to each drawn point of a curve.
    pub fn upto(&self, i: usize, k: usize) -> f32 { if k == 0 { 0.0 } else { self.part(i).get(k - 1).copied().unwrap_or_else(|| self.total(i)) } }
    /// Drawn points on both sides of a length, and how far it is between them.
    pub fn find(&self, i: usize, l: f32) -> (u32, u32, f32) { let r = self.fine.span(i); let p = self.part(i); if p.is_empty() { return (r.start as u32, r.start as u32, 0.0); } let l = l.clamp(0.0, p[p.len() - 1]); let k = p.partition_point(|x| *x < l).min(p.len() - 1); let a = self.upto(i, k); let d = p[k] - a; let t = if d > 0.0 { (l - a) / d } else { 0.0 }; (r.start as u32 + k as u32, r.start as u32 + ((k + 1) % r.len()) as u32, t.clamp(0.0, 1.0)) }
    /// For each control point how far along its curve it is, NURBS by the lines between control points.
    pub fn at_points(&self, c: &Curves, factor: bool) -> Vec<f32> {
        let cyc = c.cyclic(); let mut o = vec![0f32; c.positions.len()]; split(&c.offsets, &mut o).into_par_iter().enumerate().with_min_len(64).for_each(|(i, o)| { let r = c.span(i); let n = r.len(); if n == 0 { return; } let nurbs = self.fine.at[r.start] == u32::MAX; let total;
            if nurbs { let p = &c.positions[r]; let mut s = 0.0; for k in 1..n { s += p[k - 1].distance(p[k]); o[k] = s; } if cyc[i] { s += p[n - 1].distance(p[0]); } total = s; } else { let b = self.fine.offsets[i]; for (k, o) in o.iter_mut().enumerate() { *o = self.upto(i, (self.fine.at[r.start + k] - b) as usize); } total = self.total(i); }
            if factor { for o in o { *o = if total > 0.0 { *o / total } else { 0.0 }; } } }); o
    }
}
/// Directions and normals as fields see them at control points.
pub struct Frames { fine: Fine, t: Vec<Vec3>, poly: Option<(Vec<Vec3>, Curves)> }
impl Frames {
    pub fn new(c: &Curves) -> Frames { let fine = Fine::new(c); let t = fine.tangents(c); let poly = fine.at.contains(&u32::MAX).then(|| { let mut q = c.clone(); let n = q.len(); q.set("curve_type", CURVE, Col::I(vec![POLY; n])); (Fine::new(&q).tangents(&q), q) }); Frames { fine, t, poly } }
    fn pick(&self, v: &[Vec3], p: Option<&[Vec3]>) -> Vec<Vec3> { self.fine.at.iter().enumerate().map(|(i, a)| if *a == u32::MAX { p.map_or(Vec3::ZERO, |p| p[i]) } else { v[*a as usize] }).collect() }
    pub fn point_tangents(&self, _: &Curves) -> Vec<Vec3> { self.pick(&self.t, self.poly.as_ref().map(|p| p.0.as_slice())) }
    pub fn point_normals(&self, c: &Curves) -> Vec<Vec3> { let n = self.fine.normals(c, &self.t); let p = self.poly.as_ref().map(|(t, q)| Fine::new(q).normals(q, t)); self.pick(&n, p.as_deref()) }
}

/// Works automatic, vector and aligned handles out again from the points.
pub fn auto_handles(c: &mut Curves) {
    let (ty, cyc) = (c.types(), c.cyclic()); if !ty.contains(&BEZIER) { return; } let (tl, tr) = (c.ints("handle_type_left", Domain::Point, 0), c.ints("handle_type_right", Domain::Point, 0)); let (mut hl, mut hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point));
    for i in 0..c.len() { if ty[i] != BEZIER { continue; } let r = c.span(i); let n = r.len(); if n < 2 { continue; } let p = &c.positions[r.clone()];
        for k in 0..n { let q = r.start + k; let x = p[k]; let a = if k > 0 { p[k - 1] } else if cyc[i] { p[n - 1] } else { x * 2.0 - p[1] }; let b = if k + 1 < n { p[k + 1] } else if cyc[i] { p[0] } else { x * 2.0 - p[n - 2] };
            if tl[q] == VECTOR { hl[q] = x.lerp(a, 1.0 / 3.0); } if tr[q] == VECTOR { hr[q] = x.lerp(b, 1.0 / 3.0); }
            if tl[q] == 1 || tr[q] == 1 { let (va, vb) = (x - a, b - x); let (la, lb) = (va.length(), vb.length()); let (la, lb) = (if la == 0.0 { 1.0 } else { la }, if lb == 0.0 { 1.0 } else { lb }); let t = va / la + vb / lb; let l = t.length() * 2.5614; if l != 0.0 { let (la, lb) = (la.min(lb * 5.0), lb.min(la * 5.0)); if tl[q] == 1 { hl[q] = x - t * (la / l); } if tr[q] == 1 { hr[q] = x + t * (lb / l); } } else { if tl[q] == 1 { hl[q] = x; } if tr[q] == 1 { hr[q] = x; } } }
        }
        for q in r { let x = c.positions[q]; let line = |own: Vec3, other: Vec3| { let d = x - other; let l = d.length(); if l == 0.0 { own } else { x + d * ((own - x).length() / l) } }; if tl[q] == 3 && tr[q] != 3 { hl[q] = line(hl[q], hr[q]); } else if tr[q] == 3 && tl[q] != 3 { hr[q] = line(hr[q], hl[q]); } }
    }
    c.set("handle_left", Domain::Point, Col::V(hl)); c.set("handle_right", Domain::Point, Col::V(hr));
}
