//! Points strewn over faces, through volumes and at the voxels of grids. Where they fall was found by comparing with Blender: the same seed gives the
//! same points.
use super::{inst::kind_of, sample::At};
use crate::{field::*, geo::*, grid::Grid, run::*, value::*};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::*;

/// The 48 bit linear congruential generator of POSIX (drand48).
pub struct Lcg(u64);
impl Lcg { pub fn new(seed: u32) -> Self { Self((seed as u64) << 16 | 0x330E) } pub fn next(&mut self) -> f32 { self.0 = self.0.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & ((1 << 48) - 1); (self.0 >> 17) as i32 as f32 / 2147483648.0 } }
/// Mersenne Twister (Matsumoto and Nishimura 1998, 32 bit), giving doubles from two numbers each.
pub struct Mt { s: [u32; 624], i: usize }
impl Mt {
    pub fn new(seed: u32) -> Self { let mut s = [seed; 624]; for i in 1..624 { s[i] = 1812433253u32.wrapping_mul(s[i - 1] ^ s[i - 1] >> 30).wrapping_add(i as u32); } Self { s, i: 624 } }
    fn word(&mut self) -> u32 { if self.i == 624 { for k in 0..624 { let y = self.s[k] & 0x80000000 | self.s[(k + 1) % 624] & 0x7fffffff; self.s[k] = self.s[(k + 397) % 624] ^ y >> 1 ^ if y & 1 == 1 { 0x9908b0df } else { 0 }; } self.i = 0; } let mut y = self.s[self.i]; self.i += 1; y ^= y >> 11; y ^= y << 7 & 0x9d2c5680; y ^= y << 15 & 0xefc60000; y ^ y >> 18 }
    pub fn next(&mut self) -> f64 { let a = self.word() as f64; let b = self.word() as f64; (a + b * 4294967296.0) / 18446744073709551616.0 }
}

/// A turn that takes Z to a normal, X kept level.
pub fn turn_to(n: Vec3) -> Quat { let n = n.normalize_or(Vec3::Z); let x = Vec3::new(-n.y, n.x, 0.0).normalize_or(Vec3::X); Quat::from_mat3(&Mat3::from_cols(x, n.cross(x), n)).normalize() }

/// Points that stay when each, in order, removes those closer than `d`.
fn apart(p: &[Vec3], d: f32) -> Vec<bool> {
    let mut on = vec![true; p.len()]; if d <= 0.0 { return on; } let cell = |v: Vec3| (v / d).floor().as_ivec3().to_array(); let mut grid: HashMap<[i32; 3], Vec<u32>, std::hash::BuildHasherDefault<crate::build::Fx>> = HashMap::default();
    // Only points that stay remove others, so each looks for an earlier one that stayed.
    for (i, v) in p.iter().enumerate() { let c = cell(*v); let mut hit = false; 'all: for x in -1..=1 { for y in -1..=1 { for z in -1..=1 { if let Some(l) = grid.get(&[c[0].saturating_add(x), c[1].saturating_add(y), c[2].saturating_add(z)]) && l.iter().any(|j| p[*j as usize].distance_squared(*v) < d * d) { hit = true; break 'all; } } } } if hit { on[i] = false; } else { grid.entry(c).or_default().push(i as u32); } } on
}
/// Takes out what does not stay by moving the last one into each gap, from the end.
fn squeeze(on: &[bool]) -> Vec<u32> { let mut l: Vec<u32> = (0..on.len() as u32).collect(); for i in (0..l.len()).rev() { if !on[l[i] as usize] { l.swap_remove(i); } } l }

struct Spread { poisson: bool, near: f32, density: Fld, factor: Fld, sel: Fld, seed: i32, legacy: bool, normal: Option<String>, turn: Option<String> }
fn on_faces(m: &Mesh, s: &Spread) -> Result<Option<Mesh>> {
    let v = MeshV::new(m); let p = Part::Mesh(&v); let e = Eval::new(&p, Dom::Corner); let r = e.many(&[&s.sel, &s.density, &s.factor])?; let (sel, den) = (bool::get(&r[0]), f32::get(&r[1])); let fac = Eval::new(&p, Dom::Point).full(&s.factor)?; let fac = f32::get(&fac); if e.n == 0 { return Ok(None); } let tris = m.loop_tris(); let seed = (s.seed as u32).wrapping_mul(5383843);
    let den = |c: u32| if at(sel, c as usize) { at(den, c as usize).max(0.0) } else { 0.0 }; let want = |t: usize| -> f32 { let c = tris[t].corners; let q = c.map(|c| m.positions[m.corner_vert[c as usize] as usize]); let d = (den(c[0]) + den(c[1]) + den(c[2])) / 3.0; let w = 0.5 * (q[1] - q[0]).cross(q[2] - q[0]).length() * d; if w.is_finite() { w } else { 0.0 } };
    let start = |t: usize| -> (Lcg, usize) { let mut r = Lcg::new(crate::join::hash2(t as i32, seed as i32) as u32); let want = want(t); let whole = want.floor(); let more = r.next() < want - whole; (r, whole as usize + more as usize) };
    if (0..tris.len()).into_par_iter().with_min_len(1024).map(|t| want(t) as f64).sum::<f64>() > (1u64 << 31) as f64 { return Err(XenError::invalid("the density asks for more than two billion points")); }
    // Of each point: the triangle, its shares, the hash of its place.
    let one = |t: usize| { let (mut r, k) = start(t); (0..k).map(move |_| { let (mut a, mut b) = (r.next(), r.next()); if a + b > 1.0 { a = 1.0 - a; b = 1.0 - b; } let w = [a, b, 1.0 - a - b]; (t as u32, w, crate::join::hash3(w.map(f32::to_bits))) }) }; let mut all: Vec<(u32, [f32; 3], u32)> = (0..tris.len()).into_par_iter().with_min_len(256).flat_map_iter(one).collect(); let place = |x: &(u32, [f32; 3], u32)| { let c = tris[x.0 as usize].corners; (0..3).map(|i| m.positions[m.corner_vert[c[i] as usize] as usize] * x.1[i]).sum::<Vec3>() };
    if s.poisson { let pos: Vec<Vec3> = all.par_iter().map(place).collect(); let mut on = apart(&pos, s.near); if !matches!(fac, [f] if *f >= 1.0) { on.par_iter_mut().zip(&all).for_each(|(o, x)| { if *o { let c = tris[x.0 as usize].corners; let f: f32 = (0..3).map(|i| at(fac, m.corner_vert[c[i] as usize] as usize) * x.1[i]).sum(); *o = x.2 as f32 / u32::MAX as f32 <= f; } }); } if on.contains(&false) { all = squeeze(&on).iter().map(|i| all[*i as usize]).collect(); } }
    if all.is_empty() { return Ok(None); } let pos: Vec<Vec3> = all.par_iter().map(place).collect(); let mut o = crate::build::points(pos, vec![0.05; all.len()]); // Made when an attribute asks for them.
    let (verts, corners, faces) = (std::cell::LazyCell::new(|| At::Mix(all.par_iter().map(|x| (tris[x.0 as usize].corners.map(|c| m.corner_vert[c as usize]), x.1)).collect())), std::cell::LazyCell::new(|| At::Mix(all.par_iter().map(|x| (tris[x.0 as usize].corners, x.1)).collect())), std::cell::LazyCell::new(|| all.par_iter().map(|x| tris[x.0 as usize].face).collect::<Vec<u32>>()));
    for (k, a) in &m.attributes { if k.starts_with('.') || a.domain == Domain::Edge || matches!(k.as_str(), "position" | "radius" | "id" | "sharp_face" | "material_index" | "custom_normal") { continue; } let data = match a.domain { Domain::Face => a.data.gather(&faces), Domain::Corner => data_of(corners.pull(&col_of(&a.data)), kind_of(&a.data)), _ => data_of(verts.pull(&col_of(&a.data)), kind_of(&a.data)) }; o.attributes.insert(k.clone(), Attribute { domain: Domain::Point, data }); }
    o.attributes.insert("id".into(), Attribute { domain: Domain::Point, data: AttrData::Int(all.par_iter().map(|x| crate::join::hash2(x.2 as i32, x.0 as i32)).collect()) });
    if s.normal.is_some() || s.turn.is_some() { let nor: Vec<Vec3> = if s.legacy { all.par_iter().map(|x| { let q = tris[x.0 as usize].corners.map(|c| m.positions[m.corner_vert[c as usize] as usize]); (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Z) }).collect() } else { Vec3::get(&corners.pull(&Col::V(v.corner_normals().to_vec()))).par_iter().map(|n| n.normalize_or(Vec3::Z)).collect() }; if let Some(k) = &s.turn { put_attr(&mut o.attributes, k, Domain::Point, Col::Q(nor.par_iter().map(|n| turn_to(*n)).collect()), ""); } if let Some(k) = &s.normal { put_attr(&mut o.attributes, k, Domain::Point, Col::V(nor), ""); } } Ok(Some(o))
}

/// Points in the set voxels of grids, as many as value times density times volume says; one series of random numbers runs through all grids.
fn random_in(gs: &[Arc<Grid>], density: f32, seed: i32) -> Vec<Vec3> {
    let mut r = Mt::new(seed as u32); let mut o = vec![]; for g in gs { let dv = g.matrix.determinant().abs() as f64; let v = f32::get(&g.values); if v.is_empty() { continue; } for i in g.in_order() { let d = v[i as usize] as f64 * density as f64 * dv; if d.is_nan() || d <= 0.0 { continue; } let mut n = d as u64; if r.next() <= d - n as f64 { n += 1; } let c = g.coord(i as usize).as_dvec3(); for _ in 0..n { let (z, y, x) = (r.next(), r.next(), r.next()); let p = c + glam::DVec3::new(x, y, z) - 0.5; o.push(g.matrix.as_dmat4().transform_point3(p).as_vec3()); if o.len() > 1 << 31 { return o; } } } } o
}
fn regular_in(gs: &[Arc<Grid>], step: Vec3, least: f32) -> Vec<Vec3> {
    let mut o = vec![]; for g in gs { let Some((lo, hi)) = g.active_box() else { continue }; let s = Vec3::new(step.x / g.matrix.x_axis.truncate().length(), step.y / g.matrix.y_axis.truncate().length(), step.z / g.matrix.z_axis.truncate().length()); if s.min_element() <= 1e-6 || !s.is_finite() { continue; } let axis = |k: usize| { let mut v = vec![]; let mut i = 0; loop { let x = lo[k] as f32 + s[k] * i as f32; if x > hi[k] as f32 + 0.5 { break; } v.push(x); i += 1; } v }; let (x, y, z) = (axis(0), axis(1), axis(2));
        o.extend(x.par_iter().flat_map_iter(|x| y.iter().flat_map({ let z = &z; move |y| z.iter().map(move |z| Vec3::new(*x, *y, *z)) })).filter(|p| g.mixed(*p) > least).map(|p| g.matrix.transform_point3(p)).collect::<Vec<_>>()); } o
}

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    match id {
        "GeometryNodeDistributePointsOnFaces" => {
            let g = n.geo("Mesh")?; let poisson = n.prop("distribute_method") == "POISSON"; let s = Spread { poisson, near: if poisson { n.f32("Distance Min")? } else { 0.0 }, density: if poisson { n.fld("Density Max")? } else { n.fld("Density")? }, factor: if poisson { n.fld("Density Factor")? } else { k(1f32) }, sel: n.fld("Selection")?, seed: n.i32("Seed")?, legacy: n.flag("use_legacy_normal"), normal: n.used("Normal").then(anonymous), turn: n.used("Rotation").then(anonymous) };
            let g = Arc::new(g).each_real(&mut |g| { let p = match g.mesh.take() { Some(m) => on_faces(&m, &s)?, None => None }; *g = Geo { points: p.map(Arc::new), inst: g.inst.clone(), name: g.name.clone(), ..Default::default() }; Ok(()) })?; if let Some(k) = &s.normal { n.out("Normal", attr(k, Ty::V))?; } if let Some(k) = &s.turn { n.out("Rotation", attr(k, Ty::Q))?; } n.out("Points", Val::Geo(g))?;
        }
        "GeometryNodeDistributePointsInVolume" => {
            let g = n.geo("Volume")?; let rnd = &*n.text("Mode")? == "Random"; let (d, seed, step, least) = if rnd { (n.f32("Density")?, n.i32("Seed")?, Vec3::ONE, 0.0) } else { (0.0, 0, n.vec("Spacing")?, n.f32("Threshold")?) };
            let g = Arc::new(g).each_real(&mut |g| { let gs: Vec<Arc<Grid>> = g.volumes.iter().flat_map(|v| v.iter()).filter(|v| v.1.ty() == Ty::F).map(|v| v.1.clone()).collect(); let p = if rnd { random_in(&gs, d, seed) } else { regular_in(&gs, step, least) }; let k = p.len(); *g = Geo { points: (k > 0).then(|| Arc::new(crate::build::points(p, vec![0.05; k]))), inst: g.inst.clone(), name: g.name.clone(), ..Default::default() }; Ok(()) })?; n.out("Points", Val::Geo(g))?;
        }
        "GeometryNodeDistributePointsInGrid" => { let Some(g) = n.grid("Grid")? else { n.out("Points", Geo::default())?; return Ok(true) }; let p = if n.prop("mode") == "DENSITY_GRID" { regular_in(&[g], n.vec("Spacing")?, n.f32("Threshold")?) } else { random_in(&[g], n.f32("Density")?, n.i32("Seed")?) }; n.out("Points", if p.is_empty() { Geo::default() } else { Geo::of_points(Mesh { positions: p, ..Default::default() }) })?; }
        _ => return Ok(false),
    } Ok(true)
}
