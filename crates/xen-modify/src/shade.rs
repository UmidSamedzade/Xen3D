//! Modifiers that set normals or open edges for shading.
use crate::{ModCtx, util::*};
use rayon::prelude::*;
use xen_core::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeightBy { Area, Angle, AreaAngle }
#[derive(Clone, Debug)]
pub struct WeightedNormal { pub by: WeightBy, /// 1 to 100; 50: plain weights, above: the largest faces count for more, below: for less.
    pub weight: i32, /// Faces whose weights differ by less count as equals.
    pub thresh: f32, pub keep_sharp: bool, pub face_influence: bool }
impl Default for WeightedNormal { fn default() -> Self { Self { by: WeightBy::Area, weight: 50, thresh: 0.01, keep_sharp: false, face_influence: false } } }

/// The smooth fan each corner belongs to: corners at a vertex joined across edges for which `open` is false. Fans are named by their lowest corner.
pub fn fans(m: &Mesh, open: impl Fn(usize) -> bool) -> Vec<u32> {
    let ring = Rings::new(m); let mut p: Vec<u32> = (0..m.corners_len() as u32).collect(); fn root(p: &mut [u32], mut i: u32) -> u32 { while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; } i }
    for (e, ([a, b], n)) in m.edge_corners().into_iter().enumerate() {
        if n != 2 || open(e) || m.corner_vert[a as usize] == m.corner_vert[b as usize] { continue; }
        for (x, y) in [(a, ring.next(b)), (ring.next(a), b)] { let (x, y) = (root(&mut p, x), root(&mut p, y)); if x != y { p[x.max(y) as usize] = x.min(y); } }
    }
    (0..p.len() as u32).map(|c| root(&mut p, c)).collect()
}
/// Custom normals from the faces round each vertex, weighted by area, corner angle or both.
pub fn weighted_normal(m: &Mesh, o: &WeightedNormal, on: &Option<Vec<bool>>) -> Result<Mesh> {
    if m.faces_len() == 0 { return Ok(m.clone()); } let nc = m.corners_len(); let face = m.corner_faces(); let fnorm = m.face_normals(); let area: Vec<f32> = (0..m.faces_len()).into_par_iter().with_min_len(1024).map(|f| m.face_area(f) as f32).collect();
    let sharp = m.bools("sharp_edge", Domain::Edge); let flat = m.bools("sharp_face", Domain::Face); let ec = m.edge_corners();
    // Without keep_sharp every corner of a vertex shares one normal.
    let fan = if o.keep_sharp { fans(m, |e| sharp.is_some_and(|s| s[e]) || flat.is_some_and(|f| { let c = ec[e].0; f[face[c[0] as usize] as usize] || f[face[c[1] as usize] as usize] })) } else { let mut first = vec![NONE; m.verts_len()]; m.corner_vert.iter().enumerate().map(|(c, &v)| { if first[v as usize] == NONE { first[v as usize] = c as u32; } first[v as usize] }).collect() };
    let rank = if o.face_influence { m.ints(crate::bevel::FACE_STRENGTH, Domain::Face) } else { None };
    let k = o.weight.clamp(1, 100); let k = if k == 100 { 32767.0 } else if k == 1 { 1.0 / 32767.0 } else { let x = k as f64 / 50.0; if (x - 1.0) * 25.0 > 1.0 { (x - 1.0) * 25.0 } else { x } };
    let lists = Csr::new(nc, fan.iter().enumerate().map(|(c, &f)| (f, c as u32)));
    let new: Vec<Vec3> = (0..nc).into_par_iter().with_min_len(1024).map(|f| {
        let l = lists.get(f); if l.is_empty() { return Vec3::ZERO; } let top = rank.map(|r| l.iter().map(|&c| r[face[c as usize] as usize]).max().unwrap_or(0));
        let mut v: SmallVec<[(f32, u32); 8]> = l.iter().filter(|&&c| top.is_none() || rank.map(|r| r[face[c as usize] as usize]) == top).map(|&c| { let g = face[c as usize] as usize; (match o.by { WeightBy::Area => area[g], WeightBy::Angle => m.corner_angle(&m.face(g), c as usize), WeightBy::AreaAngle => area[g] * m.corner_angle(&m.face(g), c as usize) }, c) }).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let (mut cur, mut div, mut n) = (v[0].0, 1.0f64, DVec3::ZERO); for (x, c) in v { if cur - x > o.thresh { cur = x; div *= k; } n += fnorm[face[c as usize] as usize].as_dvec3() * (x as f64 / div); }
        n.normalize_or_zero().as_vec3()
    }).collect();
    let old = if on.is_some() { m.corner_normals() } else { vec![] };
    let set = (0..nc).map(|c| { let n = new[fan[c] as usize]; if n == Vec3::ZERO { return fnorm[face[c] as usize]; } if on.as_ref().is_some_and(|x| !x[m.corner_vert[c] as usize]) { return old[c]; } n }).collect();
    let mut out = m.clone(); out.set_attr("custom_normal", Domain::Corner, AttrData::Float3(set))?; Ok(out)
}
pub fn weighted_normal_from(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    // Being in the group counts, whatever the weight.
    let inv = p.bool("invert_vertex_group"); let on = m.vertex_groups.iter().position(|n| n == p.str("vertex_group")).map(|g| (0..m.verts_len()).map(|v| m.weights.get(v).is_some_and(|w| w.iter().any(|x| x.0 as usize == g)) != inv).collect::<Vec<bool>>());
    weighted_normal(m, &WeightedNormal { by: match p.str("mode") { "CORNER_ANGLE" => WeightBy::Angle, "FACE_AREA_WITH_ANGLE" => WeightBy::AreaAngle, _ => WeightBy::Area }, weight: p.i32("weight"), thresh: p.f32("thresh"), keep_sharp: p.bool("keep_sharp"), face_influence: p.bool("use_face_influence") }, &on)
}

/// Normals that fan out from a point or ellipsoid, or run toward a target.
pub fn normal_edit(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some((lo, hi)) = m.bounds() else { return Ok(m.clone()) }; if m.faces_len() == 0 { return Ok(m.clone()); }
    let target = p.object("target").map(|t| ctx.own_matrix().inverse() * ctx.object_matrix(t)); let off = Vec3::from(p.floats::<3>("offset")); let w = group_of(m, p); let dir = p.str("mode") == "DIRECTIONAL";
    if dir && target.is_none() { return Ok(m.clone()); }
    let new: Vec<Vec3> = if dir {
        let to = target.map_or(Vec3::ZERO, |t| t.transform_point3(Vec3::ZERO)) ; let away = to - off;
        if p.bool("use_direction_parallel") { vec![away.normalize_or(Vec3::Z); m.verts_len()] } else { m.positions.iter().map(|v| (to * 2.0 - *v).normalize_or(Vec3::Z)).collect() }
    } else {
        // An ellipsoid through the bounds, its axes in the bounds' proportions; its gradient gives the normal.
        let (mid, size) = match target { Some(t) => (t.transform_point3(Vec3::ZERO), Vec3::new(t.x_axis.length(), t.y_axis.length(), t.z_axis.length())), None => (off, hi - lo) };
        let (a, b, c) = ((size.x * 0.5).max(1e-6), (size.y * 0.5).max(1e-6), (size.z * 0.5).max(1e-6)); let (qb, qc) = ((a / b) * (a / b), (a / c) * (a / c)); m.positions.iter().map(|v| { let d = *v - mid; Vec3::new(d.x, d.y * qb, d.z * qc).normalize_or(Vec3::Z) }).collect()
    };
    let old = m.corner_normals(); let (mode, fac, lim) = (p.str("mix_mode"), p.f32("mix_factor"), p.f32("mix_limit")); let mut out = m.clone();
    let mut n: Vec<Vec3> = (0..m.corners_len()).map(|c| {
        let v = m.corner_vert[c] as usize; let (a, b) = (old[c], new[v]); let k = fac * w.as_ref().map_or(1.0, |w| w[v]); let to = match mode { "ADD" => (a + b).normalize_or(a), "SUB" => (b - a).normalize_or(a), "MUL" => (a * b).normalize_or(a), _ => b };
        let ang = a.cross(to).length().atan2(a.dot(to)); let t = if ang > lim { if ang > 0.0 { k * lim / ang } else { k } } else { k }; let s = ang.sin(); if t >= 1.0 { to } else if t <= 0.0 { a } else if s < 1e-5 { (a + (to - a) * t).normalize_or(a) } else { ((a * ((1.0 - t) * ang).sin() + to * (t * ang).sin()) / s).normalize_or(a) }
    }).collect();
    if !p.bool("no_polynors_fix") {
        // Faces that would shade inside out turn round.
        let fnorm = m.face_normals(); let turn: Vec<bool> = (0..m.faces_len()).map(|f| { let s: Vec3 = m.face(f).map(|c| n[c]).sum(); s.dot(fnorm[f]) < 0.0 }).collect();
        if turn.iter().any(|t| *t) { out.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n))?; out.flip_faces(Some(&turn)); n = out.vec3s("custom_normal", Domain::Corner).map(|v| v.to_vec()).unwrap_or_default(); for (f, t) in turn.iter().enumerate() { if *t { for c in out.face(f) { n[c] = -n[c]; } } } }
    }
    out.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n))?; Ok(out)
}

/// Opens edges that are sharp or bend more than `angle`.
pub fn edge_split(m: &Mesh, angle: Option<f32>, sharp: bool) -> Result<Mesh> {
    let ec = m.edge_corners(); let face = m.corner_faces(); let n = if angle.is_some() { m.face_normals() } else { vec![] }; let marks = if sharp { m.bools("sharp_edge", Domain::Edge) } else { None };
    let cut: Vec<u32> = (0..m.edges_len()).filter(|&e| marks.is_some_and(|s| s[e]) || angle.is_some_and(|a| ec[e].1 == 2 && { let (x, y) = (n[face[ec[e].0[0] as usize] as usize], n[face[ec[e].0[1] as usize] as usize]); x.cross(y).length().atan2(x.dot(y)) > a })).map(|e| e as u32).collect();
    let mut o = m.clone(); if !cut.is_empty() { xen_mesh::ops::split_edges(&mut o, &cut)?; } Ok(o)
}
