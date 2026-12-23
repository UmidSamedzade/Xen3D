//! Where the vertices go that cut a ring of edges: straight, along a curve between the two rims, or along the surface.
//! A cubic Bezier curve joins two ends with directions; its handles are 3/8 of the way when both point the same way and 2/3 at a right angle.
//! Rims ride along it turned the shortest way from step to step. Found by fitting results of Blender on small rings (error below 1e-6).
use crate::live::*;
use std::collections::{HashMap, HashSet, VecDeque};
use xen_core::*;
use xen_mesh::ops::Falloff;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route { #[default] Linear, Path, Surface }
#[derive(Clone, Copy, Debug)]
pub struct Loft { pub route: Route, pub smooth: f64, /// How much the middle bulges out (or in, below 0), as a part of the radius.
    pub bulge: f64, pub falloff: Falloff }
/// Edges side by side: each from the first rim to the second.
struct Ring { rows: Vec<(u32, u32, u32)>, closed: bool }

fn rings(l: &Live, edges: &[u32]) -> Vec<Ring> {
    let on: HashSet<u32> = edges.iter().copied().collect(); let mut seen = HashSet::new(); let mut out = vec![];
    // The edge across a face, its ends on the sides of (a, b).
    let over = |f: u32, e: u32, a: u32| -> Option<(u32, u32, u32)> {
        let r = &l.faces[f as usize]; let n = r.len(); let at: SmallVec<[usize; 4]> = (0..n).filter(|&i| on.contains(&r[i].e)).collect(); if at.len() != 2 { return None; } let (i, j) = if r[at[0]].e == e { (at[0], at[1]) } else { (at[1], at[0]) };
        let (first, last) = (r[j].v, r[(j + 1) % n].v); Some(if r[i].v == a { (r[j].e, last, first) } else { (r[j].e, first, last) })
    };
    for &s in edges {
        if !seen.insert(s) { continue; } let [a, b] = l.ends[s as usize]; let mut rows = VecDeque::from([(s, a, b)]); let mut closed = false;
        for (side, &f) in l.ef[s as usize].iter().take(2).enumerate() {
            let (mut f, mut cur) = (f, (s, a, b));
            while let Some(n) = over(f, cur.0, cur.1) { if n.0 == s { closed = true; break; } if !seen.insert(n.0) { break; } if side == 0 { rows.push_back(n); } else { rows.push_front(n); } cur = n; let next = &l.ef[n.0 as usize]; match next.iter().find(|&&g| g != f) { Some(&g) if next.len() == 2 => f = g, _ => break } }
            if closed { break; }
        }
        out.push(Ring { rows: rows.into(), closed });
    }
    out
}
/// Middle of a rim, by the length of its sides; one that is open counts the way back too.
fn middle(p: &[DVec3]) -> DVec3 { let n = p.len(); let (mut s, mut w) = (DVec3::ZERO, 0.0); for i in 0..n { let q = p[(i + 1) % n]; let k = p[i].distance(q); s += (p[i] + q) * (0.5 * k); w += k; } if w > 0.0 { s / w } else { p.iter().sum::<DVec3>() / n.max(1) as f64 } }
/// The way a rim faces, towards the other one.
fn facing(p: &[DVec3], c: DVec3, to: DVec3) -> DVec3 {
    let n = p.len(); let s: DVec3 = (0..n).map(|i| (p[i] - c).cross(p[(i + 1) % n] - c)).sum(); let size = p.iter().map(|q| q.distance_squared(c)).fold(0.0, f64::max);
    if s.length() > size * 1e-6 { let s = s.normalize(); return if s.dot(to) < 0.0 { -s } else { s }; }
    let along = (p[n - 1] - p[0]).normalize_or_zero(); (to - along * to.dot(along)).try_normalize().unwrap_or_else(|| to.normalize_or(DVec3::Z))
}
fn curve(a: DVec3, na: DVec3, b: DVec3, nb: DVec3, smooth: f64, t: f64) -> DVec3 {
    let line = b - a; let turn = na.cross(nb).normalize_or_zero(); let flat = (line - turn * line.dot(turn)).length(); let h = flat * smooth * (2.0 / 3.0 - (2.0 / 3.0 - 0.375) * na.dot(nb)); let s = 1.0 - t;
    a * (s * s * s) + (a + na * h) * (3.0 * s * s * t) + (b - nb * h) * (3.0 * s * t * t) + b * (t * t * t)
}
/// Places for `cuts` new vertices on each edge, counted from its first end.
pub fn places(l: &Live, edges: &[u32], cuts: u32, o: &Loft) -> HashMap<u32, Vec<DVec3>> {
    let mut out = HashMap::new(); let k = cuts as usize; let step = 1.0 / (k + 1) as f64;
    for ring in rings(l, edges) {
        let n = ring.rows.len(); let (a, b): (Vec<DVec3>, Vec<DVec3>) = ring.rows.iter().map(|r| (l.p(r.1), l.p(r.2))).unzip(); let (ca, cb) = (middle(&a), middle(&b)); let (na, nb) = (facing(&a, ca, cb - ca), facing(&b, cb, cb - ca));
        let spine: Vec<DVec3> = (0..k + 2).map(|i| { let t = i as f64 * step; if o.route == Route::Linear { ca.lerp(cb, t) } else { curve(ca, na, cb, nb, o.smooth, t) } }).collect();
        let mut at: Vec<Vec<DVec3>> = match o.route {
            Route::Linear => (0..n).map(|i| (1..=k).map(|j| a[i].lerp(b[i], j as f64 * step)).collect()).collect(),
            Route::Path => {
                let mut way = vec![na]; for i in 1..=k { way.push(((spine[i] - spine[i - 1]).normalize_or_zero() + (spine[i + 1] - spine[i]).normalize_or_zero()).try_normalize().unwrap_or(way[i - 1])); } way.push(nb);
                // Shapes carried from both ends, blended.
                let mut from = vec![DQuat::IDENTITY]; for i in 1..=k { from.push(DQuat::from_rotation_arc(way[i - 1], way[i]) * from[i - 1]); } let mut back = vec![DQuat::IDENTITY; k + 2]; for i in (1..=k).rev() { back[i] = DQuat::from_rotation_arc(way[i + 1], way[i]) * back[i + 1]; }
                (0..n).map(|i| (1..=k).map(|j| spine[j] + (from[j] * (a[i] - ca)).lerp(back[j] * (b[i] - cb), j as f64 * step)).collect()).collect()
            }
            Route::Surface => {
                // Each end leaves square to the rim in the faces beside: those outside the ring when there are any.
                let inside: HashSet<u32> = ring.rows.iter().flat_map(|r| l.ef[r.0 as usize].iter().copied()).collect();
                let leave = |second: bool| -> Vec<DVec3> {
                    let rim: Vec<u32> = ring.rows.iter().map(|r| if second { r.2 } else { r.1 }).collect(); let mut own = vec![DVec3::ZERO; n]; let mut outer = vec![DVec3::ZERO; n];
                    for i in 0..if ring.closed { n } else { n - 1 } { let j = (i + 1) % n; let Some(e) = l.find(rim[i], rim[j]) else { continue }; for &f in &l.ef[e as usize] { let r = &l.faces[f as usize]; let s = l.side(f, e); let d = l.p(r[(s + 1) % r.len()].v) - l.p(r[s].v); let into = l.normal(f).cross(d).normalize_or_zero(); if inside.contains(&f) { own[i] += into; own[j] += into; } else { outer[i] -= into; outer[j] -= into; } } }
                    (0..n).map(|i| { let v = if outer[i] != DVec3::ZERO { outer[i] } else { own[i] }; v.try_normalize().map_or((b[i] - a[i]).normalize_or_zero(), |v| if second { -v } else { v }) }).collect()
                };
                let (da, db) = (leave(false), leave(true)); (0..n).map(|i| (1..=k).map(|j| curve(a[i], da[i], b[i], db[i], o.smooth, j as f64 * step)).collect()).collect()
            }
        };
        if o.bulge != 0.0 { for r in &mut at { for (j, p) in r.iter_mut().enumerate() { let t = (j + 1) as f64 * step; let c = spine[j + 1]; *p = c + (*p - c) * (1.0 + o.bulge * o.falloff.at(1.0 - (2.0 * t - 1.0).abs())); } } }
        for ((e, a, _), mut p) in ring.rows.into_iter().zip(at) { if l.ends[e as usize][0] != a { p.reverse(); } out.insert(e, p); }
    }
    out
}
