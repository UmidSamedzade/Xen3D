//! Curves drawn from numbers, and curves with other points: another type, resampled, cut, rounded, divided, turned round.
use super::{attrs::{on, Comp}, sample::At};
use crate::{curves::*, field::*, geo::*, run::*, value::*};
use rayon::prelude::*;
use std::{f32::consts::{PI, TAU}, sync::Arc};
use xen_core::*;

const BEZIER_ONLY: [&str; 4] = ["handle_left", "handle_right", "handle_type_left", "handle_type_right"];
const NURBS_ONLY: [&str; 3] = ["nurbs_order", "nurbs_weight", "knots_mode"];
fn made(p: Vec<Vec3>, ty: i32, cyclic: bool) -> Curves { let n = p.len() as u32; let mut c = Curves { offsets: vec![0, n], positions: p, ..Default::default() }; c.set("curve_type", CURVE, Col::I(vec![ty])); if cyclic { c.set("cyclic", CURVE, Col::B(vec![true])); } c }
/// Values of control points mixed: point a, point b, share of b.
pub type Row = (u32, u32, f32);
fn rows(l: &[Row]) -> At { if l.iter().all(|r| r.2 == 0.0) { At::One(l.iter().map(|r| r.0 as i32).collect()) } else { At::Mix(l.iter().map(|r| ([r.0, r.1, r.1], [1.0 - r.2, r.2, 0.0])).collect()) } }
/// Curves whose points come from rows over `pool` (attribute columns as `pool` gives them); curve attributes from `from`.
pub fn remade(c: &Curves, offsets: Vec<u32>, l: &[Row], from: &[u32], skip: &[&str], pool: &(dyn Fn(Col) -> Col + Sync)) -> Curves {
    let at = rows(l); let pos = match at.pull(&pool(Col::V(c.positions.clone()))) { Col::V(v) => v, _ => vec![] }; let mut o = Curves { offsets, positions: pos, attributes: Default::default(), materials: c.materials.clone() };
    for (k, a) in &c.attributes { if skip.contains(&k.as_str()) { continue; } let data = if a.domain == CURVE { a.data.gather(from) } else { data_of(at.pull(&pool(col_of(&a.data))), super::inst::kind_of(&a.data)) }; o.attributes.insert(k.clone(), Attribute { domain: a.domain, data }); } o
}
fn drop_all(c: &mut Curves, l: &[&str]) { for k in l { c.attributes.shift_remove(*k); } }
/// Takes off what no curve of these types reads.
fn tidy(c: &mut Curves) { let t = c.types(); if !t.contains(&BEZIER) { drop_all(c, &BEZIER_ONLY); } if !t.contains(&NURBS) { drop_all(c, &NURBS_ONLY); } if t.iter().all(|t| *t == POLY) { drop_all(c, &["resolution"]); } if t.iter().all(|t| *t == CATMULL) { drop_all(c, &["curve_type"]); } if c.cyclic().iter().all(|x| !x) { drop_all(c, &["cyclic"]); } }
fn each_curves(g: Geo, f: &mut dyn FnMut(&mut Geo, Arc<Curves>) -> Result<()>) -> Result<Val> { Ok(Val::Geo(Arc::new(g).each_real(&mut |g| match g.curves.clone() { Some(m) if !m.is_empty() => f(g, m), _ => Ok(()) })?)) }
fn set(g: &mut Geo, c: Curves) { g.curves = (!c.is_empty()).then(|| Arc::new(c)); }
fn on_curve(g: &Geo, f: &Fld) -> Result<Vec<bool>> { Ok(on(g, Comp::Curves, Dom::Curve, |e| e.bools(f))?.unwrap_or_default()) }

// ---------------------------------------------------------------- types

/// The blossom of a cubic B-spline over the points `d` (those of span k) at three parameters.
fn polar(t: &[f32], k: usize, d: [Vec3; 4], u: [f32; 3]) -> Vec3 { let mut d = d; for r in 1..=3 { for j in (r..=3).rev() { let i = k - 3 + j; let (a, b) = (t[i], t[i + 4 - r]); let w = if b > a { (u[r - 1] - a) / (b - a) } else { 0.0 }; d[j] = d[j - 1].lerp(d[j], w); } } d[3] }
struct Spline_ { rows: Vec<Row>, pos: Vec<Vec3>, l: Vec<Vec3>, r: Vec<Vec3>, hl: i32 }
fn to_bezier(ty: i32, p: &[Vec3], cyc: bool, knots: i32) -> Spline_ {
    let n = p.len(); let own = |n: usize| (0..n as u32).map(|i| (i, i, 0.0)).collect::<Vec<Row>>(); let wrap = |i: i64| p[i.rem_euclid(n as i64) as usize];
    match ty {
        CATMULL => { let h = |i: usize| { let (a, b) = if cyc { (wrap(i as i64 - 1), wrap(i as i64 + 1)) } else { (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]) }; (b - a) / 6.0 }; Spline_ { rows: own(n), pos: p.to_vec(), l: (0..n).map(|i| p[i] - h(i)).collect(), r: (0..n).map(|i| p[i] + h(i)).collect(), hl: 3 } }
        NURBS if knots >= 2 => { let ix: Vec<u32> = (0..n.div_ceil(3).max(1)).map(|i| 3 * i as u32 + 1).filter(|i| (*i as usize) < n && (*i as usize + 1 < n || n < 3 || cyc || *i as usize + 2 > n)).collect(); let ix: Vec<u32> = if n >= 2 { ix.into_iter().take((n + 1) / 3).collect() } else { vec![0] }; let g = |i: i64| if cyc { wrap(i) } else if i >= n as i64 { p[n - 1] * 2.0 - p[n.saturating_sub(2)] } else { p[i.max(0) as usize] }; Spline_ { rows: ix.iter().map(|i| (*i, *i, 0.0)).collect(), pos: ix.iter().map(|i| p[*i as usize]).collect(), l: ix.iter().map(|i| g(*i as i64 - 1)).collect(), r: ix.iter().map(|i| g(*i as i64 + 1)).collect(), hl: 3 } }
        NURBS if n >= 4 || cyc && n > 2 => {
            let mut s = Spline_ { rows: vec![], pos: vec![], l: vec![], r: vec![], hl: 3 };
            if cyc { for k in 1..=n as i64 { let (a, b, c) = (wrap(k - 1), wrap(k), wrap(k + 1)); s.pos.push((a + b * 4.0 + c) / 6.0); s.l.push((a + b * 2.0) / 3.0); s.r.push((b * 2.0 + c) / 3.0); let i = if knots == 1 { if k == 1 { 0 } else { k.min(n as i64 - 1) } } else { k % n as i64 } as u32; s.rows.push((i, i, 0.0)); } }
            else if knots == 1 { let t: Vec<f32> = (0..n + 4).map(|i| (i as i64 - 3).clamp(0, n as i64 - 3) as f32).collect(); for q in 0..n - 2 { let k = (q + 3).min(n - 1); let u = q as f32; let d = [p[k - 3], p[k - 2], p[k - 1], p[k]]; let x = polar(&t, k, d, [u; 3]); let last = q == n - 3; let (l, r) = if last { let l = polar(&t, k, d, [u - 1.0, u, u]); (l, x * 2.0 - l) } else { let r = polar(&t, k, d, [u, u, u + 1.0]); let l = if q == 0 { x * 2.0 - r } else { let k = k - 1; let d = [p[k - 3], p[k - 2], p[k - 1], p[k]]; polar(&t, k, d, [u - 1.0, u, u]) }; (l, r) }; s.pos.push(x); s.l.push(l); s.r.push(r); let i = if q == 0 { 0 } else if last { n - 1 } else { q + 1 } as u32; s.rows.push((i, i, 0.0)); } }
            else { for k in 1..n - 1 { let (a, b, c) = (p[k - 1], p[k], p[k + 1]); s.pos.push((a + b * 4.0 + c) / 6.0); s.l.push((a + b * 2.0) / 3.0); s.r.push((b * 2.0 + c) / 3.0); s.rows.push((k as u32, k as u32, 0.0)); } } s
        }
        _ => { let line = |i: usize, d: i64| { let j = i as i64 + d; let q = if cyc { wrap(j) } else if j < 0 { p[0] * 2.0 - p[1.min(n - 1)] } else if j >= n as i64 { p[n - 1] * 2.0 - p[n.saturating_sub(2)] } else { p[j as usize] }; p[i].lerp(q, 1.0 / 3.0) }; Spline_ { rows: own(n), pos: p.to_vec(), l: (0..n).map(|i| line(i, -1)).collect(), r: (0..n).map(|i| line(i, 1)).collect(), hl: 2 } }
    }
}
/// Curves of another type; points come along as Blender keeps them.
pub fn retype(c: &Curves, sel: &[bool], to: i32) -> Curves {
    let (ty, cyc, knots) = (c.types(), c.cyclic(), c.ints("knots_mode", CURVE, 0)); let (hl, hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point)); let (tl, tr) = (c.ints("handle_type_left", Domain::Point, 0), c.ints("handle_type_right", Domain::Point, 0)); if !(0..c.len()).any(|i| sel[i] && ty[i] != to) { return c.clone(); }
    struct P { rows: Vec<Row>, pos: Vec<Vec3>, l: Vec<Vec3>, r: Vec<Vec3>, tl: Vec<i32>, tr: Vec<i32> }
    let parts: Vec<P> = (0..c.len()).into_par_iter().with_min_len(64).map(|i| {
        let r = c.span(i); let p = &c.positions[r.clone()]; let s = r.start as u32; let own = || r.clone().map(|k| (k as u32, k as u32, 0.0)).collect::<Vec<Row>>();
        if !sel[i] || ty[i] == to || p.is_empty() || matches!(to, POLY | CATMULL) || to == NURBS && ty[i] == POLY { return P { rows: own(), pos: p.to_vec(), l: hl[r.clone()].to_vec(), r: hr[r.clone()].to_vec(), tl: tl[r.clone()].to_vec(), tr: tr[r.clone()].to_vec() }; }
        if to == BEZIER { let mut b = to_bezier(ty[i], p, cyc[i], knots[i]); for x in &mut b.rows { x.0 += s; x.1 += s; } let n = b.pos.len(); return P { rows: b.rows, pos: b.pos, l: b.l, r: b.r, tl: vec![b.hl; n], tr: vec![b.hl; n] }; }
        let (l, rr) = if ty[i] == BEZIER { (hl[r.clone()].to_vec(), hr[r.clone()].to_vec()) } else { let b = to_bezier(CATMULL, p, cyc[i], 0); (b.l, b.r) }; let mut o = P { rows: vec![], pos: vec![], l: vec![], r: vec![], tl: vec![], tr: vec![] }; for (k, x) in p.iter().enumerate() { for q in [l[k], *x, rr[k]] { o.pos.push(q); o.rows.push((s + k as u32, s + k as u32, 0.0)); } } let n = o.pos.len(); o.l = vec![Vec3::ZERO; n]; o.r = o.l.clone(); o.tl = vec![0; n]; o.tr = o.tl.clone(); o
    }).collect();
    let mut off = vec![0u32]; for p in &parts { off.push(off[off.len() - 1] + p.rows.len() as u32); } let l: Vec<Row> = parts.iter().flat_map(|p| p.rows.iter().copied()).collect(); let all: Vec<u32> = (0..c.len() as u32).collect(); let mut o = remade(c, off, &l, &all, &BEZIER_ONLY, &|x| x); o.positions = parts.iter().flat_map(|p| p.pos.iter().copied()).collect();
    let nt: Vec<i32> = (0..c.len()).map(|i| if sel[i] { to } else { ty[i] }).collect(); if nt.contains(&BEZIER) { o.set("handle_left", Domain::Point, Col::V(parts.iter().flat_map(|p| p.l.iter().copied()).collect())); o.set("handle_right", Domain::Point, Col::V(parts.iter().flat_map(|p| p.r.iter().copied()).collect())); o.set("handle_type_left", Domain::Point, Col::I(parts.iter().flat_map(|p| p.tl.iter().copied()).collect())); o.set("handle_type_right", Domain::Point, Col::I(parts.iter().flat_map(|p| p.tr.iter().copied()).collect())); }
    if to == NURBS { let mut ord = c.ints("nurbs_order", CURVE, 4); let mut k = knots; for i in 0..c.len() { if sel[i] && ty[i] != to { ord[i] = 4; k[i] = if ty[i] == POLY { !cyc[i] as i32 } else { 2 }; } } o.set("nurbs_order", CURVE, Col::I(ord)); o.set("knots_mode", CURVE, Col::I(k)); }
    o.set("curve_type", CURVE, Col::I(nt.clone())); if matches!(to, POLY | CATMULL) { tidy(&mut o); } else if nt.iter().all(|t| *t == CATMULL) { drop_all(&mut o, &["curve_type"]); } o
}

// ---------------------------------------------------------------- lengths

#[derive(Clone, Copy, PartialEq)]
pub enum How { Drawn, Count, Length }
/// Points at equal distances along the drawn curves. `n`: how many, or how far apart.
pub fn resampled(c: &Curves, sel: Option<&[bool]>, how: How, n: &[f32], keep_short: bool, tangents: bool) -> (Curves, Vec<Vec3>, Vec<Vec3>) {
    let cyc = c.cyclic(); let ty = c.types(); let all = |i: usize| sel.is_none_or(|s| s[i]); let len = Lengths::new(c); let nf = len.fine.positions.len() as u32;
    let parts: Vec<Vec<Row>> = (0..c.len()).into_par_iter().with_min_len(64).map(|i| {
        if !all(i) { return c.span(i).map(|k| (nf + k as u32, nf + k as u32, 0.0)).collect(); } let r = len.fine.span(i); if how == How::Drawn || r.is_empty() { return r.map(|k| (k as u32, k as u32, 0.0)).collect(); } let t = len.total(i);
        let k = match how { How::Count => n[i].max(1.0) as usize, _ => { let q = n[i]; if q <= 0.0 { return r.map(|k| (k as u32, k as u32, 0.0)).collect(); } let s = (t / q) as usize; if s == 0 && keep_short && t > 0.0 && !cyc[i] { 2 } else if cyc[i] && !tangents { s.max(1) } else { s + 1 } } };
        let d = if k < 2 { 0.0 } else { t / if cyc[i] { k } else { k - 1 } as f32 }; (0..k).map(|j| if j + 1 == k && k > 1 && !cyc[i] { let e = r.end as u32 - 1; let a = if r.len() > 1 { e - 1 } else { e }; (a, e, if a == e { 0.0 } else { 1.0 }) } else { len.find(i, d * j as f32) }).collect()
    }).collect();
    let mut off = vec![0u32]; for p in &parts { off.push(off[off.len() - 1] + p.len() as u32); } let l: Vec<Row> = parts.concat(); let from: Vec<u32> = (0..c.len() as u32).collect(); let some = !(0..c.len()).all(all);
    let pool = |x: Col| { let mut a = len.fine.attr(&x); if some { a.append(&x); } a }; let skip: &[&str] = if some { &[] } else { &BEZIER_ONLY }; let mut o = remade(c, off, &l, &from, skip, &pool);
    // Places are those of the drawn curve, not a mix of control points.
    let mut pp = len.fine.positions.clone(); if some { pp.extend(&c.positions); } if let Col::V(v) = rows(&l).pull(&Col::V(pp)) { o.positions = v; }
    o.set("curve_type", CURVE, Col::I((0..c.len()).map(|i| if all(i) { POLY } else { ty[i] }).collect())); let (mut t, mut nn) = (vec![], vec![]); if tangents { let ft = len.fine.tangents(c); let fnn = len.fine.normals(c, &ft); if let (Col::V(a), Col::V(b)) = (rows(&l).pull(&Col::V(ft)), rows(&l).pull(&Col::V(fnn))) { t = a.into_iter().map(|v| v.normalize_or_zero()).collect(); nn = b.into_iter().map(|v| v.normalize_or_zero()).collect(); } } (o, t, nn)
}

fn halves(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> ([Vec3; 3], Vec3, [Vec3; 3]) { let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t)); let (x, y) = (ab.lerp(bc, t), bc.lerp(cd, t)); ([ab, x, a], x.lerp(y, t), [y, cd, d]) }
/// The parts of curves between two lengths, given for each curve. Closed curves run past their start when the end lies in front.
fn trimmed(c: &Curves, sel: &[bool], a: &[f32], b: &[f32], factor: bool) -> Curves {
    let (ty, cyc) = (c.types(), c.cyclic()); let len = Lengths::new(c); let np = c.positions.len() as u32; let (hl, hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point)); let bez = ty.contains(&BEZIER);
    struct P { rows: Vec<Row>, l: Vec<Vec3>, r: Vec<Vec3>, cut: bool }
    let parts: Vec<P> = (0..c.len()).into_par_iter().with_min_len(64).map(|i| {
        let r = c.span(i); let f = len.fine.span(i); let n = r.len(); let same = || P { rows: r.clone().map(|k| (k as u32, k as u32, 0.0)).collect(), l: if bez { hl[r.clone()].to_vec() } else { vec![] }, r: if bez { hr[r.clone()].to_vec() } else { vec![] }, cut: false }; let t = len.total(i); if !sel[i] || n == 0 { return same(); }
        let (mut x, mut y) = (a[i], b[i]); if factor { x = x.clamp(0.0, 1.0) * t; y = y.clamp(0.0, 1.0) * t; } let (x, y) = (x.clamp(0.0, t), y.clamp(0.0, t)); if x <= 0.0 && y >= t { return same(); }
        let nf = f.len() as u32; let base = f.start as u32; let ends = if cyc[i] { nf } else { nf - 1 }; let place = |l: f32| -> f32 { let (p, _, u) = len.find(i, l); (p - base) as f32 + u }; let s = place(x); let mut e = place(y); let one = if cyc[i] && y < x { e += ends as f32; false } else { y <= x }; if one { e = s; } if n == 1 { return same(); }
        let nurbs = ty[i] == NURBS; let fine_row = |s: f32| -> Row { let k = s.floor(); let u = s - k; let k = k as u32 % nf; (np + base + k, np + base + (k + 1) % nf, u) }; let ctl: Vec<u32> = if nurbs { (0..nf).collect() } else { r.clone().map(|k| len.fine.at[k] - base).collect() }; let m = ctl.len(); let get = |q: usize| -> f32 { ctl[q % m] as f32 + if q >= m { ends as f32 } else { 0.0 } }; let inside: Vec<usize> = (0..if cyc[i] { 2 * m } else { m }).filter(|q| { let v = get(*q); v > s && v < e && (v - s) > 1e-5 && (e - v) > 1e-5 }).collect();
        let mut o = P { rows: vec![fine_row(s)], l: vec![], r: vec![], cut: true }; for q in &inside { let k = (*q % m) as u32; o.rows.push(if nurbs { (np + base + k, np + base + k, 0.0) } else { (r.start as u32 + k, r.start as u32 + k, 0.0) }); } if !one { o.rows.push(fine_row(e)); }
        if ty[i] == BEZIER {
            // Which stretch between control points a place is in, and how far.
            let part = |v: f32| -> (usize, f32) { let q = (0..2 * m).rev().find(|q| get(*q) <= v + 1e-6).unwrap_or(0); let q = if !cyc[i] && q >= m - 1 { m - 2 } else { q }; let (a, b) = (get(q), if q + 1 >= m && !cyc[i] { ends as f32 } else { get(q + 1) }); (q, if b > a { ((v - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 }) };
            let seg = |q: usize| { let (a, b) = (r.start + q % m, r.start + (q + 1) % m); (c.positions[a], hr[a], hl[b], c.positions[b]) }; let ((qa, ua), (qb, ub)) = (part(s), part(e)); let (p0, p1, p2, p3) = seg(qa); let ([_, left, _], pa, [y0, y1, _]) = halves(p0, p1, p2, p3, ua); for q in &inside { let k = r.start + q % m; o.l.push(hl[k]); o.r.push(hr[k]); } let k = o.l.len();
            if one { o.l.insert(0, left); o.r.insert(0, y0); }
            else if qa == qb && k == 0 { let u = if ua < 1.0 { (ub - ua) / (1.0 - ua) } else { 0.0 }; let ([z0, z1, _], _, [w0, _, _]) = halves(pa, y0, y1, p3, u); o.l = vec![left, z1]; o.r = vec![z0, w0]; }
            else { if k > 0 && ua < 1.0 { o.l[0] = y1; } let (p0, p1, p2, p3) = seg(qb); let ([z0, z1, _], _, [w0, _, _]) = halves(p0, p1, p2, p3, ub); if k > 0 { o.r[k - 1] = z0; } o.l.insert(0, left); o.r.insert(0, y0); o.l.push(z1); o.r.push(w0); }
        } else if bez { o.l = vec![Vec3::ZERO; o.rows.len()]; o.r = o.l.clone(); } o
    }).collect();
    let mut off = vec![0u32]; for p in &parts { off.push(off[off.len() - 1] + p.rows.len() as u32); } let l: Vec<Row> = parts.iter().flat_map(|p| p.rows.iter().copied()).collect(); let from: Vec<u32> = (0..c.len() as u32).collect(); let fine = len.fine.positions.clone(); let mut o = remade(c, off, &l, &from, &["handle_left", "handle_right", "handle_type_left", "handle_type_right"], &|mut x| { let f = len.fine.attr(&x); x.append(&f); x });
    let mut pp = c.positions.clone(); pp.extend(fine); if let Col::V(v) = rows(&l).pull(&Col::V(pp)) { o.positions = v; }
    if bez { let near = |k: &str| -> Col { let v = c.ints(k, Domain::Point, 0); let own = len.fine.nearest(); Col::I(l.iter().map(|x| if x.0 < np { v[x.0 as usize] } else { v[own[(if x.2 < 0.5 { x.0 } else { x.1 } - np) as usize] as usize] }).collect()) }; let (tl, tr) = (near("handle_type_left"), near("handle_type_right")); o.set("handle_type_left", Domain::Point, tl); o.set("handle_type_right", Domain::Point, tr); o.set("handle_left", Domain::Point, Col::V(parts.iter().flat_map(|p| p.l.iter().copied()).collect())); o.set("handle_right", Domain::Point, Col::V(parts.iter().flat_map(|p| p.r.iter().copied()).collect())); }
    let nt: Vec<i32> = (0..c.len()).map(|i| if parts[i].cut && ty[i] == NURBS { POLY } else { ty[i] }).collect(); if nt != ty { o.set("curve_type", CURVE, Col::I(nt)); } let nc: Vec<bool> = (0..c.len()).map(|i| cyc[i] && !parts[i].cut).collect(); if c.attributes.contains_key("cyclic") { o.set("cyclic", CURVE, Col::B(nc)); } tidy(&mut o); o
}

/// Points added between those there are, the shape kept.
fn subdivided(c: &Curves, cuts: &[i32]) -> Curves {
    let (ty, cyc) = (c.types(), c.cyclic()); let bez = ty.contains(&BEZIER); let cat = ty.contains(&CATMULL); let (hl, hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point)); let (tl, tr) = (c.ints("handle_type_left", Domain::Point, 0), c.ints("handle_type_right", Domain::Point, 0));
    #[derive(Default)] struct P { rows: Vec<Row>, w: Vec<[(u32, f32); 4]>, pos: Vec<Vec3>, l: Vec<Vec3>, r: Vec<Vec3>, tl: Vec<i32>, tr: Vec<i32> }
    let parts: Vec<P> = (0..c.len()).into_par_iter().with_min_len(64).map(|i| {
        let r = c.span(i); let n = r.len(); let mut o = P::default(); let mut next: Option<Vec3> = None; let one = |a: usize| { let a = a as u32; [(a, 1.0), (a, 0.0), (a, 0.0), (a, 0.0)] };
        for k in 0..n {
            let a = r.start + k; let at = c.positions[a]; o.rows.push((a as u32, a as u32, 0.0)); o.w.push(one(a)); o.pos.push(at); let mut t = tl[a]; o.l.push(match next.take() { Some(p) => { t = 3; p } None => hl[a] }); o.r.push(hr[a]); o.tl.push(t); o.tr.push(tr[a]);
            let b = if k + 1 < n { a + 1 } else if cyc[i] && n > 1 { r.start } else { break }; let m = cuts[a].max(0) as usize; let straight = tr[a] == VECTOR && tl[b] == VECTOR; if m == 0 { if ty[i] == BEZIER && !straight { let z = o.r.len() - 1; o.tr[z] = 3; if b == r.start { o.tl[0] = 3; } else { next = Some(hl[b]); } } continue; } let end = c.positions[b]; let (mut p0, mut p1, mut p2) = (at, hr[a], hl[b]);
            for q in 1..=m { let t = q as f32 / (m + 1) as f32; let (ua, ub) = (a as u32, b as u32); o.rows.push((ua, ub, t)); let line = [(ua, 1.0 - t), (ub, t), (ua, 0.0), (ua, 0.0)];
                if ty[i] == BEZIER { let ([z0, z1, _], x, [y0, y1, _]) = halves(p0, p1, p2, end, 1.0 / (m + 2 - q) as f32); let z = o.r.len() - 1; o.r[z] = z0; if !straight { o.tr[z] = 3; } o.pos.push(x); o.l.push(z1); o.r.push(y0); (p0, p1, p2) = (x, y0, y1); let h = if straight { VECTOR } else { 3 }; o.tl.push(h); o.tr.push(h); o.w.push(line); }
                else { o.pos.push(at.lerp(end, t)); o.l.push(Vec3::ZERO); o.r.push(Vec3::ZERO); o.tl.push(0); o.tr.push(0); let (pr, nx) = if cyc[i] { (r.start + (k + n - 1) % n, r.start + (k + 2) % n) } else { (r.start + k.saturating_sub(1), r.start + (k + 2).min(n - 1)) }; let (t2, t3) = (t * t, t * t * t); o.w.push(if ty[i] == CATMULL { [(pr as u32, 0.5 * (2.0 * t2 - t3 - t)), (ua, 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0)), (ub, 0.5 * (4.0 * t2 - 3.0 * t3 + t)), (nx as u32, 0.5 * (t3 - t2))] } else { line }); } }
            if ty[i] == BEZIER { if b == r.start { o.l[0] = p2; if !straight { o.tl[0] = 3; } } else if straight { next = None; } else { next = Some(p2); } }
        } o }).collect();
    let mut off = vec![0u32]; for p in &parts { off.push(off[off.len() - 1] + p.rows.len() as u32); } let l: Vec<Row> = parts.iter().flat_map(|p| p.rows.iter().copied()).collect(); let from: Vec<u32> = (0..c.len() as u32).collect(); let mut o = remade(c, off, &l, &from, &BEZIER_ONLY, &|x| x); let vecs = |f: fn(&P) -> &Vec<Vec3>| Col::V(parts.iter().flat_map(|p| f(p).iter().copied()).collect()); let ints = |f: fn(&P) -> &Vec<i32>| Col::I(parts.iter().flat_map(|p| f(p).iter().copied()).collect());
    if cat { let w: Vec<[(u32, f32); 4]> = parts.iter().flat_map(|p| p.w.iter().copied()).collect(); let mix = |x: &Col| -> Option<Col> { Some(match x { Col::F(v) => Col::F(w.iter().map(|r| r.iter().map(|(i, k)| v[*i as usize] * k).sum()).collect()), Col::V(v) => Col::V(w.iter().map(|r| r.iter().map(|(i, k)| v[*i as usize] * *k).sum()).collect()), Col::C(v) => Col::C(w.iter().map(|r| r.iter().map(|(i, k)| v[*i as usize] * *k).sum::<glam::Vec4>()).collect()), Col::I(v) => Col::I(w.iter().map(|r| r.iter().map(|(i, k)| v[*i as usize] as f32 * k).sum::<f32>().round() as i32).collect()), Col::B(v) => Col::B(w.iter().map(|r| r.iter().map(|(i, k)| v[*i as usize] as u8 as f32 * k).sum::<f32>() >= 0.5).collect()), _ => return None }) };
        if let Some(Col::V(p)) = mix(&Col::V(c.positions.clone())) { o.positions = p; } for (k, a) in &c.attributes { if a.domain == Domain::Point && !BEZIER_ONLY.contains(&k.as_str()) && let Some(m) = mix(&col_of(&a.data)) { o.attributes.insert(k.clone(), Attribute { domain: a.domain, data: data_of(m, super::inst::kind_of(&a.data)) }); } } }
    if bez { let mut at = 0; for (i, p) in parts.iter().enumerate() { if ty[i] == BEZIER { o.positions[at..at + p.pos.len()].copy_from_slice(&p.pos); } at += p.pos.len(); } o.set("handle_left", Domain::Point, vecs(|p| &p.l)); o.set("handle_right", Domain::Point, vecs(|p| &p.r)); o.set("handle_type_left", Domain::Point, ints(|p| &p.tl)); o.set("handle_type_right", Domain::Point, ints(|p| &p.tr)); } o
}

/// Corners rounded by arcs, or by two points with handles.
fn filleted(c: &Curves, radius: &[f32], count: &[i32], arcs: bool, limit: bool) -> Curves {
    let (ty, cyc) = (c.types(), c.cyclic()); let bez = ty.contains(&BEZIER); let (hl, hr) = (c.vecs("handle_left", Domain::Point), c.vecs("handle_right", Domain::Point)); let (tl, tr) = (c.ints("handle_type_left", Domain::Point, 0), c.ints("handle_type_right", Domain::Point, 0));
    #[derive(Default)] struct P { rows: Vec<Row>, pos: Vec<Vec3>, l: Vec<Vec3>, r: Vec<Vec3>, tl: Vec<i32>, tr: Vec<i32> }
    let parts: Vec<P> = (0..c.len()).into_par_iter().with_min_len(64).map(|i| {
        let r = c.span(i); let n = r.len(); let p = &c.positions[r.clone()]; let mut o = P::default(); let (prev, next) = (|k: usize| p[(k + n - 1) % n], |k: usize| p[(k + 1) % n]);
        // How far from its corner each arc starts.
        let mut cut: Vec<(f32, f32, f32)> = (0..n).map(|k| { let rad = radius[r.start + k]; if rad == 0.0 || n < 3 || !cyc[i] && (k == 0 || k + 1 == n) { return (0.0, 0.0, 0.0); } let (a, b) = ((prev(k) - p[k]).normalize_or_zero(), (next(k) - p[k]).normalize_or_zero()); let turn = PI - a.angle_between(b); if !turn.is_finite() || turn < 1e-6 || a == Vec3::ZERO || b == Vec3::ZERO { return (0.0, 0.0, rad); } (rad * (turn * 0.5).tan(), turn, rad) }).collect();
        if limit { let f: Vec<f32> = (0..n).map(|k| { let d = cut[k].0; if d == 0.0 { return 1.0; } let side = |j: usize| { let l = p[k].distance(p[j]); let s = d + cut[j].0; if s > l { l / s } else { 1.0 } }; side((k + n - 1) % n).min(side((k + 1) % n)) }).collect(); for (x, f) in cut.iter_mut().zip(f) { x.0 *= f; x.2 *= f; } }
        for k in 0..n { let a = r.start + k; let (d, turn, rad) = cut[k]; let row = (a as u32, a as u32, 0.0); let m = count[a].max(1) as usize; if rad == 0.0 || n < 3 || !cyc[i] && (k == 0 || k + 1 == n) { o.rows.push(row); o.pos.push(p[k]); o.l.push(hl[a]); o.r.push(hr[a]); o.tl.push(tl[a]); o.tr.push(tr[a]); continue; }
            let (u, v) = ((prev(k) - p[k]).normalize_or_zero(), (next(k) - p[k]).normalize_or_zero()); let (s, e) = (p[k] + u * d, p[k] + v * d);
            if arcs { let mid = p[k] + (u + v).normalize_or_zero() * (rad / (turn * 0.5).cos()); let ax = v.cross(u).normalize_or_zero(); for q in 0..=m { let x = if q == 0 { s } else if q == m { e } else { mid + Quat::from_axis_angle(if ax == Vec3::ZERO { Vec3::Z } else { ax }, turn * q as f32 / m as f32) * (s - mid) }; o.rows.push(row); o.pos.push(x); o.l.push(x); o.r.push(x); o.tl.push(VECTOR); o.tr.push(VECTOR); } }
            else { let h = rad * (4.0 / 3.0) * (turn * 0.25).tan(); o.rows.extend([row, row]); o.pos.extend([s, e]); o.l.extend([s, e - v * h]); o.r.extend([s - u * h, e]); o.tl.extend([VECTOR, 3]); o.tr.extend([3, VECTOR]); } } o }).collect();
    let mut off = vec![0u32]; for p in &parts { off.push(off[off.len() - 1] + p.rows.len() as u32); } let l: Vec<Row> = parts.iter().flat_map(|p| p.rows.iter().copied()).collect(); let from: Vec<u32> = (0..c.len() as u32).collect(); let mut o = remade(c, off, &l, &from, &BEZIER_ONLY, &|x| x); o.positions = parts.iter().flat_map(|p| p.pos.iter().copied()).collect();
    if bez { o.set("handle_left", Domain::Point, Col::V(parts.iter().flat_map(|p| p.l.iter().copied()).collect())); o.set("handle_right", Domain::Point, Col::V(parts.iter().flat_map(|p| p.r.iter().copied()).collect())); o.set("handle_type_left", Domain::Point, Col::I(parts.iter().flat_map(|p| p.tl.iter().copied()).collect())); o.set("handle_type_right", Domain::Point, Col::I(parts.iter().flat_map(|p| p.tr.iter().copied()).collect())); auto_handles(&mut o); } o
}

/// Point order turned round.
fn reversed(c: &Curves, sel: &[bool]) -> Curves {
    let mut ix: Vec<u32> = (0..c.positions.len() as u32).collect(); for i in 0..c.len() { if sel[i] { ix[c.span(i)].reverse(); } } let all: Vec<u32> = (0..c.len() as u32).collect(); let mut o = c.take(&ix, &all, c.offsets.clone());
    for (a, b) in [("handle_left", "handle_right"), ("handle_type_left", "handle_type_right")] { let (Some((_, mut x)), Some((_, mut y))) = (get_attr(&o.attributes, a), get_attr(&o.attributes, b)) else { continue }; let on: Vec<u32> = (0..c.len()).filter(|i| sel[*i]).flat_map(|i| c.offsets[i]..c.offsets[i + 1]).collect(); let (p, q) = (x.take(&on), y.take(&on)); x.scatter(&on, &q); y.scatter(&on, &p); o.set(a, Domain::Point, x); o.set(b, Domain::Point, y); } o
}
/// Curves as points of their own, with what fields say about direction there.
fn to_points(c: &Curves) -> Mesh { let own = c.owner(); let mut m = Mesh { positions: c.positions.clone(), materials: c.materials.clone(), ..Default::default() }; for (k, a) in &c.attributes { if k != "radius" && super::inst::BUILT_IN.contains(&k.as_str()) { continue; } m.attributes.insert(k.clone(), Attribute { domain: Domain::Point, data: if a.domain == CURVE { a.data.gather(&own) } else { a.data.clone() } }); } if !m.attributes.contains_key("radius") { m.attributes.insert("radius".into(), Attribute { domain: Domain::Point, data: AttrData::Float(vec![0.01; own.len()]) }); } m }

/// The circle through three points: middle, radius, normal, and the axes its angles count from.
fn circle3(a: Vec3, b: Vec3, c: Vec3) -> Option<(Vec3, f32, Vec3, Vec3, Vec3)> { let (u, v) = (b - a, c - b); let n = u.cross(v); if n.length_squared() < 1e-14 { return None; } let n = n.normalize(); let y = u.normalize(); let x = y.cross(n); let w = c - a; let k = u.cross(w); let mid = a + (k.cross(u) * w.length_squared() + w.cross(k) * u.length_squared()) / (2.0 * k.length_squared()); Some((mid, a.distance(mid), if n.z < 0.0 { -n } else { n }, x, y)) }
fn sweep(p: Vec3, m: Vec3, x: Vec3, y: Vec3) -> f32 { let d = p - m; d.dot(y).atan2(d.dot(x)) }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let shape: Curves = match id {
        "GeometryNodeCurvePrimitiveLine" => { let a = n.vec("Start")?; let b = if n.prop("mode") == "DIRECTION" { a + n.vec("Direction")?.normalize_or_zero() * n.f32("Length")? } else { n.vec("End")? }; made(vec![a, b], POLY, false) }
        "GeometryNodeCurvePrimitiveCircle" => {
            let k = n.i32("Resolution")?.max(3) as usize; if n.prop("mode") == "RADIUS" { let r = n.f32("Radius")?; made((0..k).map(|i| { let (s, c) = (TAU * i as f32 / k as f32).sin_cos(); Vec3::new(r * c, r * s, 0.0) }).collect(), POLY, true) }
            else { let (a, b, c) = (n.vec("Point 1")?, n.vec("Point 2")?, n.vec("Point 3")?); let Some((m, r, _, x, y)) = circle3(a, b, c) else { n.out("Curve", Geo::default())?; n.out("Center", self::k(Vec3::ZERO))?; return Ok(true) }; n.out("Center", self::k(m))?; made((0..k).map(|i| { let (s, c) = (TAU * i as f32 / k as f32).sin_cos(); m + (y * s - x * c) * r }).collect(), POLY, true) }
        }
        "GeometryNodeCurveArc" => {
            let k = n.i32("Resolution")?.max(2) as usize; let (inv, join) = (n.bool("Invert Arc")?, n.bool("Connect Center")?); let (mid, r, x, y, from, mut by) = if n.prop("mode") == "RADIUS" { let (r, a, s) = (n.f32("Radius")?, n.f32("Start Angle")?, n.f32("Sweep Angle")?); (Vec3::ZERO, r, Vec3::X, Vec3::Y, a, s) }
            else { let (a, b, c, off) = (n.vec("Start")?, n.vec("Middle")?, n.vec("End")?, n.f32("Offset Angle")?); let Some((m, r, nor, x, y)) = circle3(a, b, c) else { let mut p: Vec<Vec3> = (0..k).map(|i| a.lerp(c, i as f32 / (k - 1) as f32)).collect(); if join { p.push(a); } n.out("Center", self::k(Vec3::ZERO))?; n.out("Normal", self::k(Vec3::ZERO))?; n.out("Radius", self::k(0f32))?; n.out("Curve", Geo::of_curves(made(p, POLY, join)))?; return Ok(true) }; n.out("Center", self::k(m))?; n.out("Normal", self::k(if inv { -nor } else { nor }))?; n.out("Radius", self::k(r))?; let (s, e) = (sweep(a, m, x, y), sweep(c, m, x, y)); (m, r, x, y, s + off, (e - s).rem_euclid(TAU)) };
            if inv { by -= if by < 0.0 { -TAU } else { TAU }; } let mut p: Vec<Vec3> = (0..k).map(|i| { let (s, c) = (from + by * i as f32 / (k - 1) as f32).sin_cos(); mid + (x * c + y * s) * r }).collect(); if join { p.push(mid); } made(p, POLY, join)
        }
        "GeometryNodeCurvePrimitiveBezierSegment" => { let (a, b, c, d) = (n.vec("Start")?, n.vec("Start Handle")?, n.vec("End Handle")?, n.vec("End")?); let (b, c) = if n.prop("mode") == "OFFSET" { (a + b, d + c) } else { (b, c) }; let mut o = made(vec![a, d], BEZIER, false); o.set("resolution", CURVE, Col::I(vec![n.i32("Resolution")?.max(1)])); for (k, v) in [("handle_type_left", 3), ("handle_type_right", 3)] { o.set(k, Domain::Point, Col::I(vec![v; 2])); } o.set("handle_right", Domain::Point, Col::V(vec![b, d * 2.0 - c])); o.set("handle_left", Domain::Point, Col::V(vec![a * 2.0 - b, c])); o }
        "GeometryNodeCurvePrimitiveQuadrilateral" => {
            let v = |x: f32, y: f32| Vec3::new(x, y, 0.0); let p = match n.prop("mode") { "RECTANGLE" => { let (w, h) = (n.f32("Width")? / 2.0, n.f32("Height")? / 2.0); vec![v(w, h), v(-w, h), v(-w, -h), v(w, -h)] } "PARALLELOGRAM" => { let (w, h, o) = (n.f32("Width")? / 2.0, n.f32("Height")? / 2.0, n.f32("Offset")? / 2.0); vec![v(w + o, h), v(-w + o, h), v(-w - o, -h), v(w - o, -h)] }
                "TRAPEZOID" => { let (b, t, h, o) = (n.f32("Bottom Width")? / 2.0, n.f32("Top Width")? / 2.0, n.f32("Height")? / 2.0, n.f32("Offset")?); vec![v(t + o, h), v(-t + o, h), v(-b, -h), v(b, -h)] } "KITE" => { let (w, b, t) = (n.f32("Width")? / 2.0, n.f32("Bottom Height")?, n.f32("Top Height")?); vec![v(0.0, -b), v(w, 0.0), v(0.0, t), v(-w, 0.0)] } _ => vec![n.vec("Point 1")?, n.vec("Point 2")?, n.vec("Point 3")?, n.vec("Point 4")?] }; made(p, POLY, true)
        }
        "GeometryNodeCurveQuadraticBezier" => { let k = n.i32("Resolution")?.max(3) as usize; let (a, b, c) = (n.vec("Start")?, n.vec("Middle")?, n.vec("End")?); made((0..=k).map(|i| { let t = i as f32 / k as f32; a.lerp(b, t).lerp(b.lerp(c, t), t) }).collect(), POLY, false) }
        "GeometryNodeCurveSpiral" => { let (k, t, a, b, h, rev) = (n.i32("Resolution")?.max(1), n.f32("Rotations")?, n.f32("Start Radius")?, n.f32("End Radius")?, n.f32("Height")?, n.bool("Reverse")?); let m = ((k as f32 * t.abs()) as usize).max(1); let turn = TAU * t / m as f32 * if rev { 1.0 } else { -1.0 }; let (dr, dh) = ((b - a) / m as f32, h / m as f32); made((0..=m).map(|i| { let i = i as f32; let (s, c) = (turn * i).sin_cos(); let r = a + dr * i; Vec3::new(r * c, r * s, dh * i) }).collect(), POLY, false) }
        "GeometryNodeCurveStar" => { let (k, a, b, t) = (n.i32("Points")?.max(3) as usize, n.f32("Inner Radius")?, n.f32("Outer Radius")?, n.f32("Twist")?); let st = TAU / k as f32; let mut o = made((0..2 * k).map(|i| { let q = (i / 2) as f32; let (r, w) = if i % 2 == 0 { (b, q * st) } else { (a, q * st + st * 0.5 + t) }; let (s, c) = w.sin_cos(); Vec3::new(r * c, r * s, 0.0) }).collect(), POLY, true); if n.used("Outer Points") { let name = anonymous(); o.set(&name, Domain::Point, Col::B((0..2 * k).map(|i| i % 2 == 0).collect())); n.out("Outer Points", attr(&name, Ty::B))?; } o }
        _ => return change(n, id),
    };
    n.out("Curve", Geo::of_curves(shape))?; Ok(true)
}
fn change(n: &mut N, id: &str) -> Result<bool> {
    let v = match id {
        "GeometryNodeCurveLength" => { let g = n.geo("Curve")?; let l = g.curves.map_or(0.0, |c| { let l = Lengths::new(&c); (0..c.len()).map(|i| l.total(i)).sum() }); n.out_at(0, k(l))?; return Ok(true); }
        "GeometryNodeCurveSplineType" => { let (g, sel) = (n.geo("Curve")?, n.fld("Selection")?); let to = match n.prop("spline_type") { "CATMULL_ROM" => CATMULL, "BEZIER" => BEZIER, "NURBS" => NURBS, _ => POLY }; each_curves(g, &mut |g, c| { let s = on_curve(g, &sel)?; if s.iter().any(|x| *x) { set(g, retype(&c, &s, to)); } Ok(()) })? }
        "GeometryNodeCurveSetHandles" => {
            let (g, sel) = (n.geo("Curve")?, n.fld("Selection")?); let ty = match n.prop("handle_type") { "FREE" => 0, "AUTO" => 1, "VECTOR" => 2, _ => 3 }; let mode = n.node.props.get("mode").map(|v| format!("{v:?}")).unwrap_or_default(); let sides = [("handle_type_left", mode.contains("LEFT")), ("handle_type_right", mode.contains("RIGHT"))];
            each_curves(g, &mut |g, c| { let t = c.types(); if !t.contains(&BEZIER) { return Ok(()); } let s = on(g, Comp::Curves, Dom::Point, |e| e.bools(&sel))?.unwrap_or_default(); let own = c.owner(); let mut c = Arc::unwrap_or_clone(c); for (k, on) in sides { if on { let mut h = c.ints(k, Domain::Point, 0); for i in 0..h.len() { if s[i] && t[own[i] as usize] == BEZIER { h[i] = ty; } } c.set(k, Domain::Point, Col::I(h)); } } auto_handles(&mut c); set(g, c); Ok(()) })?
        }
        "GeometryNodeSetCurveHandlePositions" => {
            let (g, sel, p, o) = (n.geo("Curve")?, n.fld("Selection")?, n.fld("Position")?, n.fld("Offset")?); let left = n.prop("mode") != "RIGHT"; let (own, other, to, toth) = if left { ("handle_left", "handle_right", "handle_type_left", "handle_type_right") } else { ("handle_right", "handle_left", "handle_type_right", "handle_type_left") };
            each_curves(g, &mut |g, c| { let t = c.types(); if !t.contains(&BEZIER) { return Ok(()); } let Some((s, p, o)) = on(g, Comp::Curves, Dom::Point, |e| Ok((e.bools(&sel)?, e.vecs(&p)?, e.vecs(&o)?)))? else { return Ok(()) }; let ow = c.owner(); let mut c = Arc::unwrap_or_clone(c); let (mut h, mut q, mut a, mut b) = (c.vecs(own, Domain::Point), c.vecs(other, Domain::Point), c.ints(to, Domain::Point, 0), c.ints(toth, Domain::Point, 0));
                for i in 0..h.len() { if !s[i] || t[ow[i] as usize] != BEZIER { continue; } let x = c.positions[i]; h[i] = p[i] + o[i]; a[i] = match a[i] { 2 => 0, 1 => 3, k => k }; if a[i] == 3 { b[i] = match b[i] { 1 => 3, k => k }; if b[i] == 3 { let d = x - h[i]; let l = d.length(); if l > 0.0 { q[i] = x + d * ((q[i] - x).length() / l); } } } } c.set(own, Domain::Point, Col::V(h)); c.set(other, Domain::Point, Col::V(q)); c.set(to, Domain::Point, Col::I(a)); c.set(toth, Domain::Point, Col::I(b)); auto_handles(&mut c); set(g, c); Ok(()) })?
        }
        "GeometryNodeSetCurveNormal" => {
            let (g, sel) = (n.geo("Curve")?, n.fld("Selection")?); let m = match &*n.text("Mode")? { "Z Up" => 1, "Free" => 2, _ => 0 }; let v = if m == 2 { Some(n.fld("Normal")?) } else { None };
            each_curves(g, &mut |g, c| { let s = on_curve(g, &sel)?; let nor = v.as_ref().map(|v| on(g, Comp::Curves, Dom::Point, |e| e.vecs(v))).transpose()?.flatten(); let mut c = Arc::unwrap_or_clone(c); let mut k = c.ints("normal_mode", CURVE, 0); for i in 0..k.len() { if s[i] { k[i] = m; } } if let Some(nor) = nor { let mut old = c.vecs("custom_normal", Domain::Point); for i in 0..s.len() { if s[i] { for p in c.span(i) { old[p] = nor[p].normalize_or_zero(); } } } c.set("custom_normal", Domain::Point, Col::V(old)); } c.set("normal_mode", CURVE, Col::I(k)); set(g, c); Ok(()) })?
        }
        "GeometryNodeReverseCurve" => { let (g, sel) = (n.geo("Curve")?, n.fld("Selection")?); each_curves(g, &mut |g, c| { let s = on_curve(g, &sel)?; if s.iter().any(|x| *x) { set(g, reversed(&c, &s)); } Ok(()) })? }
        "GeometryNodeSubdivideCurve" => { let (g, cuts) = (n.geo("Curve")?, n.fld("Cuts")?); each_curves(g, &mut |g, c| { let s = on(g, Comp::Curves, Dom::Point, |e| e.ints(&cuts))?.unwrap_or_default(); if s.iter().any(|x| *x > 0) { set(g, subdivided(&c, &s)); } Ok(()) })? }
        "GeometryNodeFilletCurve" => {
            let (g, r, lim, mode) = (n.geo("Curve")?, n.fld("Radius")?, n.bool("Limit Radius")?, n.text("Mode")?); let arcs = &*mode == "Poly"; let count = if arcs { n.fld("Count")? } else { k(1i32) };
            each_curves(g, &mut |g, c| { let Some((r, m)) = on(g, Comp::Curves, Dom::Point, |e| Ok((e.floats(&r)?, e.ints(&count)?)))? else { return Ok(()) }; set(g, filleted(&c, &r, &m, arcs, lim)); Ok(()) })?
        }
        "GeometryNodeResampleCurve" => {
            let (g, sel, mode) = (n.geo("Curve")?, n.fld("Selection")?, n.text("Mode")?); let how = match &*mode { "Evaluated" => How::Drawn, "Length" => How::Length, _ => How::Count }; let q = match how { How::Drawn => k(0f32), How::Count => n.fld("Count")?, How::Length => n.fld("Length")? }; let keep = n.flag("keep_last_segment");
            each_curves(g, &mut |g, c| { let s = on_curve(g, &sel)?; let q = on(g, Comp::Curves, Dom::Curve, |e| e.floats(&q))?.unwrap_or_default(); if !s.iter().any(|x| *x) { return Ok(()); } let whole = s.iter().all(|x| *x); set(g, resampled(&c, if whole { None } else { Some(&s) }, how, &q, keep, false).0); Ok(()) })?
        }
        "GeometryNodeTrimCurve" => {
            let g = n.geo("Curve")?; let sel = n.fld("Selection")?; let f = n.prop("mode") == "FACTOR"; let (a, b) = if f { (n.fld("Start")?, n.fld("End")?) } else { (n.fld("Start_001")?, n.fld("End_001")?) };
            each_curves(g, &mut |g, c| { let Some((s, a, b)) = on(g, Comp::Curves, Dom::Curve, |e| Ok((e.bools(&sel)?, e.floats(&a)?, e.floats(&b)?)))? else { return Ok(()) }; if s.iter().any(|x| *x) { set(g, trimmed(&c, &s, &a, &b, f)); } Ok(()) })?
        }
        "GeometryNodeCurveToPoints" => {
            let g = n.geo("Curve")?; let (how, q) = match n.prop("mode") { "EVALUATED" => (How::Drawn, k(0f32)), "LENGTH" => (How::Length, n.fld("Length")?), _ => (How::Count, n.fld("Count")?) }; let names: Vec<Option<String>> = ["Tangent", "Normal", "Rotation"].iter().map(|k| n.used(k).then(anonymous)).collect(); let need = names.iter().any(|n| n.is_some());
            let g = Arc::new(g).each_real(&mut |g| { let Some(c) = g.curves.take() else { *g = Geo { inst: g.inst.clone(), name: g.name.clone(), ..Default::default() }; return Ok(()) }; let t = Geo { curves: Some(c.clone()), ..Default::default() }; let q = on(&t, Comp::Curves, Dom::Curve, |e| e.floats(&q))?.unwrap_or_default(); let (o, t, nor) = resampled(&c, None, how, &q, true, need); let mut m = to_points(&o); let mut put = |k: &Option<String>, d: AttrData| if let Some(k) = k { m.attributes.insert(k.clone(), Attribute { domain: Domain::Point, data: d }); };
                if need { put(&names[2], data_of(Col::Q(t.iter().zip(&nor).map(|(t, n)| Quat::from_mat3(&Mat3::from_cols(*n, t.cross(*n), *t)).normalize()).collect()), "")); put(&names[0], AttrData::Float3(t)); put(&names[1], AttrData::Float3(nor)); } *g = Geo { points: (m.verts_len() > 0).then(|| Arc::new(m)), inst: g.inst.clone(), name: g.name.clone(), ..Default::default() }; Ok(()) })?;
            for (k, (o, ty)) in names.iter().zip([("Tangent", Ty::V), ("Normal", Ty::V), ("Rotation", Ty::Q)]) { if let Some(k) = k { n.out(o, attr(k, ty))?; } } Val::Geo(g)
        }
        _ => return Ok(false),
    };
    n.out_at(0, v)?; Ok(true)
}
