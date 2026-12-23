//! Faces of different operands that lie in one plane but for float rounding, as every turned part has them: butt joints, a plug in its hole, flush tops.
//! Taken literally they cross at random, which leaves films, flakes and shared walls. Here the later operand's face moves by a little more than the
//! rounding to the side that settles it: parts to be united reach into each other, a flush tool cuts through, one that only touches stays outside.
//! Only grid positions move, by about the distance under which the result is merged anyway; the vertices of the result keep their input positions.
use crate::{bvh::*, geom::*, hash::*, tri::ear_clip, world::{polygon_uv, Op}, BoolOp};
use rayon::prelude::*;
use xen_core::{DVec3, SmallVec};

/// What was moved: how far at most, and the tolerance the result needs, both in scene units.
pub struct Settled { pub pad: f64, pub tol: f64, /// Each moved face, by operand and number, with the way it went.
    pub moved: Map<(u32, u32), DVec3> }
impl Settled {
    /// The way back for a new vertex on these faces, so that it lies in their planes as they came.
    pub fn back(&self, on: &[DVec3]) -> DVec3 { let mut d = DVec3::ZERO; for _ in 0..12 { for w in on { let l = w.length(); let n = *w / l; d -= n * (l + d.dot(n)); } } d.clamp_length_max(self.pad) }
}
struct Hit { op: u32, face: u32, on: u32, against: bool, exact: bool }
/// A plane by its normal and a point, or none for a face without area.
#[derive(Clone, Copy)]
struct Flat { n: DVec3, p: DVec3 }

fn flat(q: &[DVec3]) -> Option<Flat> { let p = q.iter().sum::<DVec3>() / q.len() as f64; let mut n = DVec3::ZERO; for i in 0..q.len() { n += (q[i] - p).cross(q[(i + 1) % q.len()] - p); } Some(Flat { n: n.try_normalize()?, p }) }
/// The part of triangle `a` inside triangle `b`, both in the plane's own axes and `b` counter-clockwise.
fn clip(a: [[f64; 2]; 3], b: [[f64; 2]; 3]) -> SmallVec<[[f64; 2]; 8]> {
    let mut l: SmallVec<[[f64; 2]; 8]> = SmallVec::from_slice(&a);
    for i in 0..3 {
        let (p, q) = (b[i], b[(i + 1) % 3]); let side = |x: [f64; 2]| (q[0] - p[0]) * (x[1] - p[1]) - (q[1] - p[1]) * (x[0] - p[0]); let mut o: SmallVec<[[f64; 2]; 8]> = SmallVec::new();
        for k in 0..l.len() { let (x, y) = (l[k], l[(k + 1) % l.len()]); let (s, t) = (side(x), side(y)); if s >= 0.0 { o.push(x); } if (s >= 0.0) != (t >= 0.0) { let u = s / (s - t); o.push([x[0] + (y[0] - x[0]) * u, x[1] + (y[1] - x[1]) * u]); } }
        l = o; if l.is_empty() { break; }
    }
    l
}

/// Moves `ip`. None: no two faces share a plane, or all that do share it exactly, which the arrangement handles as it is.
pub fn settle(ops: &[Op], ip: &mut [V3], scale: f64, big: f64, kind: BoolOp) -> Option<Settled> {
    let eps = big * 6e-7; let at = |o: usize, v: u32| DVec3::from(ip[(ops[o].v0 + v) as usize].map(|c| c as f64 / scale));
    let bb = |o: usize, f: usize| { let m = &*ops[o].mesh; let mut b = Bb::EMPTY; for &v in m.face_verts(f) { let p = m.positions[v as usize].to_array(); b.grow(&Bb { lo: p, hi: p }); } let e = eps as f32; Bb { lo: b.lo.map(|x| x - e), hi: b.hi.map(|x| x + e) } };
    let whole: Vec<Bb> = ops.iter().map(|o| { let mut b = Bb::EMPTY; for p in &o.mesh.positions { let p = p.to_array(); b.grow(&Bb { lo: p, hi: p }); } let e = eps as f32; Bb { lo: b.lo.map(|x| x - e), hi: b.hi.map(|x| x + e) } }).collect();
    let mut near: Vec<(usize, usize)> = vec![]; let mut zone = vec![Bb::EMPTY; ops.len()];
    let mut ord: Vec<usize> = (0..ops.len()).filter(|&i| ops[i].mesh.faces_len() > 0).collect(); ord.sort_by(|&a, &b| whole[a].lo[0].total_cmp(&whole[b].lo[0])); let mut live: Vec<usize> = vec![];
    for i in ord { live.retain(|&j| whole[j].hi[0] >= whole[i].lo[0]); for &j in &live { if whole[i].hit(&whole[j]) { near.push((i.min(j), i.max(j))); zone[i].grow(&whole[j]); zone[j].grow(&whole[i]); } } live.push(i); }
    if near.is_empty() { return None; } near.sort_unstable();
    let trees: Vec<Option<Bvh>> = (0..ops.len()).into_par_iter().map(|o| (zone[o] != Bb::EMPTY).then(|| Bvh::new((0..ops[o].mesh.faces_len()).into_par_iter().with_min_len(2048).filter_map(|f| { let b = bb(o, f); b.hit(&zone[o]).then_some((b, f as u32)) }).collect()))).collect();
    let normals: Vec<Vec<DVec3>> = ops.par_iter().zip(&trees).map(|(o, t)| if t.is_some() { (0..o.mesh.faces_len()).into_par_iter().with_min_len(2048).map(|f| xen_core::newell(o.mesh.face_verts(f).iter().map(|&v| o.mesh.positions[v as usize])).normalize_or_zero()).collect() } else { vec![] }).collect();
    let tris = |o: usize, f: usize| -> SmallVec<[[u32; 3]; 2]> { let v = ops[o].mesh.face_verts(f); if v.len() == 3 { return SmallVec::from_slice(&[[v[0], v[1], v[2]]]); } let q: Vec<V3> = v.iter().map(|&v| ip[(ops[o].v0 + v) as usize]).collect(); let (a, b) = polygon_uv(&q); let q: Vec<[i64; 2]> = q.iter().map(|p| [p[a], p[b]]).collect(); ear_clip(&q).0.into_iter().map(|t| t.map(|i| v[i as usize])).collect() };
    let hits: Vec<Hit> = near.par_iter().flat_map_iter(|&(a, b)| {
        let mut l = vec![]; if let (Some(x), Some(y)) = (&trees[a], &trees[b]) { x.pairs(y, &mut l); }
        l.retain(|&(f, g)| normals[a][f as usize].dot(normals[b][g as usize]).abs() > 0.99);
        l.into_par_iter().with_min_len(64).filter_map(|(f, g)| {
            let pts = |o: usize, f: u32| -> SmallVec<[DVec3; 8]> { ops[o].mesh.face_verts(f as usize).iter().map(|&v| at(o, v)).collect() }; let (p, q) = (pts(a, f), pts(b, g)); let (fp, fq) = (flat(&p)?, flat(&q)?);
            let even = |f: &Flat, p: &[DVec3]| p.iter().all(|x| (*x - f.p).dot(f.n).abs() <= eps); let (ep, eq) = (even(&fp, &p), even(&fq, &q));
            // Whole faces far apart are most of what comes here.
            if ep && eq && q.iter().all(|x| (*x - fp.p).dot(fp.n) > eps * 4.0) || ep && eq && q.iter().all(|x| (*x - fp.p).dot(fp.n) < -eps * 4.0) { return None; }
            let u = fp.n.any_orthonormal_vector(); let v = fp.n.cross(u); let to = |x: DVec3| [(x - fp.p).dot(u), (x - fp.p).dot(v)]; let height = |k: &Flat, x: [f64; 2]| { let r = fp.p + u * x[0] + v * x[1]; (k.p - r).dot(k.n) / fp.n.dot(k.n) };
            let ta = tris(a, f as usize); let tb = tris(b, g as usize); let mut met = false;
            'all: for s in &ta { let s3 = s.map(|v| at(a, v)); let ks = if ep { fp } else { match flat(&s3) { Some(k) => k, None => continue } }; let mut s2 = s3.map(to); let area = (s2[1][0] - s2[0][0]) * (s2[2][1] - s2[0][1]) - (s2[1][1] - s2[0][1]) * (s2[2][0] - s2[0][0]); if area < 0.0 { s2.swap(1, 2); }
                for t in &tb { let t3 = t.map(|v| at(b, v)); let kt = if eq { fq } else { match flat(&t3) { Some(k) => k, None => continue } }; let c = clip(t3.map(to), s2); if c.len() < 3 { continue; }
                    let mut area = 0.0; let mut wide = 0.0f64; for i in 1..c.len() { wide = wide.max((c[i][0] - c[0][0]).hypot(c[i][1] - c[0][1])); if i + 1 < c.len() { area += (c[i][0] - c[0][0]) * (c[i + 1][1] - c[0][1]) - (c[i][1] - c[0][1]) * (c[i + 1][0] - c[0][0]); } }
                    if area.abs() <= wide * eps * 8.0 { continue; } if c.iter().all(|&x| (height(&ks, x) - height(&kt, x)).abs() <= eps) { met = true; break 'all; } } }
            if !met { return None; }
            let g3 = |o: usize, t: &[u32; 3]| t.map(|v| ip[(ops[o].v0 + v) as usize]); let pl = ta.iter().map(|t| { let [x, y, z] = g3(a, t); Plane::new(x, y, z) }).find(|k| k.n != [0; 3])?;
            let on = |o: usize, f: u32| ops[o].mesh.face_verts(f as usize).iter().all(|&v| pl.eval(ip[(ops[o].v0 + v) as usize]) == 0); let exact = on(a, f) && on(b, g);
            Some(Hit { op: b as u32, face: g, on: a as u32, against: normals[a][f as usize].dot(normals[b][g as usize]) < 0.0, exact })
        }).collect::<Vec<_>>()
    }).collect();
    if hits.iter().all(|h| h.exact) { return None; }
    // Operands that share a plane move by different steps, so that they do not meet again where they were moved to.
    let mut level = vec![0u32; ops.len()]; let mut meets: Vec<Vec<u32>> = vec![vec![]; ops.len()]; for h in &hits { if !meets[h.op as usize].contains(&h.on) { meets[h.op as usize].push(h.on); } }
    for o in 0..ops.len() { if meets[o].is_empty() { continue; } let mut l = 1; while meets[o].iter().any(|&m| level[m as usize] == l) { l += 1; } level[o] = l; }
    let step = eps * 1.5; let most = level.iter().copied().max().unwrap_or(1) as f64;
    // A face that touches the body from outside and another tool as well follows the tool: apart from both it could not be.
    let mut want: Map<(u32, u32), f64> = Map::default();
    for h in &hits { let away = h.against && match kind { BoolOp::Union => false, BoolOp::Intersect => true, BoolOp::Difference => h.on == 0 }; let d = level[h.op as usize] as f64 * step * if away { -1.0 } else { 1.0 }; let e = want.entry((h.op, h.face)).or_insert(d); *e = e.max(d); }
    let mut pull: Map<u32, SmallVec<[(DVec3, f64); 3]>> = Map::default(); let mut faces: Vec<_> = want.into_iter().collect(); faces.sort_unstable_by_key(|x| x.0);
    let mut moved: Map<(u32, u32), DVec3> = Map::default();
    for ((o, f), d) in faces { let n = normals[o as usize][f as usize]; if n != DVec3::ZERO { moved.insert((o, f), n * d); } for &v in ops[o as usize].mesh.face_verts(f as usize) { let l = pull.entry(ops[o as usize].v0 + v).or_default(); if !l.iter().any(|x| x.0.dot(n) > 0.99999 && x.1 == d) { l.push((n, d)); } } }
    let mut pad = 0.0f64;
    for (v, l) in pull { let mut d = DVec3::ZERO; for _ in 0..12 { for (n, w) in &l { d += *n * (w - d.dot(*n)); } } let d = d.clamp_length_max(most * step * 2.0); pad = pad.max(d.length()); for k in 0..3 { ip[v as usize][k] += (d[k] * scale).round() as i64; } }
    Some(Settled { pad, tol: most * step * 2.2, moved })
}
