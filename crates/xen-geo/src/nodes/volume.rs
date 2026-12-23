//! Grids of voxels: made from meshes, points and fields, filtered, measured, and turned into meshes and points. What a filter does to a voxel follows
//! OpenVDB (Apache-2.0, https://www.openvdb.org), whose behaviour Blender shows; the code is written anew for dense boxes with a mask of set voxels.
use crate::{field::*, geo::*, grid::*, run::*, value::*};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::{glam::IVec3, *};

const MOST: usize = 400_000_000;
fn boxed(lo: Vec3, hi: Vec3) -> Result<(IVec3, [usize; 3])> { let (a, b) = (lo.floor().as_ivec3(), hi.ceil().as_ivec3()); let d = (b - a + 1).max(IVec3::ZERO); let n = d.x as f64 * d.y as f64 * d.z as f64; if n > MOST as f64 || !lo.is_finite() || !hi.is_finite() { return Err(XenError::invalid(format!("a grid of {n:.2e} voxels is too large; use larger voxels"))); } Ok((a, [d.x as usize, d.y as usize, d.z as usize])) }
fn scale(v: f32) -> Mat4 { Mat4::from_scale(Vec3::splat(v)) }
/// Distance to a mesh, minus inside, at whole multiples of the voxel size; set within `out` outside and `inn` inside, `far` beyond.
fn band(m: &Mesh, voxel: f32, out: f32, inn: f32) -> Result<Option<Grid>> {
    if !(voxel > 0.0 && voxel.is_finite()) || m.faces_len() == 0 { return Ok(None); } let far = out.max(inn).max(voxel); let g = xen_sdf::mesh_to_sdf_at(m, voxel, far, true)?; let origin = (g.origin / voxel).round().as_ivec3(); let active = g.values.par_iter().map(|d| if *d >= 0.0 { *d < out || *d == 0.0 } else { -*d < inn }).collect();
    Ok(Some(Grid { dims: g.dims, origin, matrix: scale(voxel), values: Col::F(g.values), active, background: Col::F(vec![far]), level_set: true }))
}
/// Density from the outline inwards, full `width` below it.
fn fog(m: &Mesh, voxel: f32, density: f32, width: f32) -> Result<Option<Grid>> {
    let w = width.max(1e-6).max(voxel); let edge = voxel * 1e-4; // Blender's own values are this hair larger, which shows where they are cut to whole numbers.
    let Some(mut g) = band(m, voxel, 0.0, w.max(voxel) * 1.0001)? else { return Ok(None) }; let Col::F(v) = &mut g.values else { return Ok(None) }; g.active = v.par_iter().map(|d| *d <= edge).collect(); v.par_iter_mut().for_each(|d| *d = if *d <= edge { density * (-*d / w + 3.5e-7).clamp(0.0, 1.0) } else { 0.0 }); g.background = Col::F(vec![0.0]); g.level_set = false; Ok(Some(g.cropped()))
}
/// Distance to balls, set within `reach`.
fn balls(p: &[Vec3], r: &[f32], voxel: f32, reach: f32) -> Result<Option<Grid>> {
    let l: Vec<usize> = (0..p.len()).filter(|i| r[*i] > 0.0 && p[*i].is_finite() && r[*i].is_finite()).collect(); if l.is_empty() || !(voxel > 0.0 && voxel.is_finite()) { return Ok(None); } let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for i in &l { let e = Vec3::splat(r[*i] + reach + voxel); lo = lo.min(p[*i] - e); hi = hi.max(p[*i] + e); } let (origin, dims) = boxed(lo / voxel, hi / voxel)?; let [nx, ny, nz] = dims; let mut v = vec![reach; nx * ny * nz];
    // Balls by the layers they touch, so layers are done side by side.
    let mut by: Vec<Vec<u32>> = vec![vec![]; nz]; for i in &l { let e = r[*i] + reach; let a = ((p[*i].z - e) / voxel).floor() as i32 - origin.z; let b = ((p[*i].z + e) / voxel).ceil() as i32 - origin.z; for z in a.max(0)..=b.min(nz as i32 - 1) { by[z as usize].push(*i as u32); } }
    v.par_chunks_mut(nx * ny).enumerate().for_each(|(z, s)| for i in &by[z] { let (c, r) = (p[*i as usize], r[*i as usize]); let e = r + reach; let dz = (z as i32 + origin.z) as f32 * voxel - c.z; let (ya, yb) = (((c.y - e) / voxel).floor() as i32 - origin.y, ((c.y + e) / voxel).ceil() as i32 - origin.y); let (xa, xb) = (((c.x - e) / voxel).floor() as i32 - origin.x, ((c.x + e) / voxel).ceil() as i32 - origin.x); for y in ya.max(0)..=yb.min(ny as i32 - 1) { let dy = (y + origin.y) as f32 * voxel - c.y; for x in xa.max(0)..=xb.min(nx as i32 - 1) { let dx = (x + origin.x) as f32 * voxel - c.x; let d = (dx * dx + dy * dy + dz * dz).sqrt() - r; let o = &mut s[y as usize * nx + x as usize]; if d < *o { *o = d; } } } });
    let active = v.par_iter().map(|d| d.abs() < reach).collect(); Ok(Some(Grid { dims, origin, matrix: scale(voxel), values: Col::F(v), active, background: Col::F(vec![reach]), level_set: true }))
}

/// Values of a box, the background round it.
struct View<'a, T> { g: &'a Grid, v: &'a [T], b: T }
impl<T: Copy> View<'_, T> { #[inline] fn at(&self, p: IVec3) -> T { self.g.find(p).map_or(self.b, |i| self.v[i]) } }
fn view<T: Copy + Elem>(g: &Grid) -> View<'_, T> { View { g, v: T::get(&g.values), b: T::get(&g.background)[0] } }
/// A new value for every set voxel.
fn each<U: Copy + Send + Sync>(g: &Grid, off: impl Fn(usize) -> U + Sync, f: impl Fn(IVec3, usize) -> U + Sync) -> Vec<U> { (0..g.len()).into_par_iter().with_min_len(1024).map(|i| if g.on(i) { f(g.coord(i), i) } else { off(i) }).collect() }
const AXES: [IVec3; 3] = [IVec3::X, IVec3::Y, IVec3::Z];
fn sizes(g: &Grid) -> Vec3 { Vec3::new(g.matrix.x_axis.truncate().length(), g.matrix.y_axis.truncate().length(), g.matrix.z_axis.truncate().length()) }
fn with(g: &Grid, values: Col) -> Grid { let t = values.ty(); Grid { values, background: Col::zeros(t, 1), level_set: false, ..g.clone() } }

fn gradient(g: &Grid) -> Grid { let v = view::<f32>(g); let to = Mat3::from_mat4(g.matrix).inverse().transpose(); with(g, Col::V(each(g, |_| Vec3::ZERO, |p, _| to * (Vec3::from_array(AXES.map(|a| v.at(p + a) - v.at(p - a))) * 0.5)))) }
fn slopes(v: &View<Vec3>, p: IVec3, h: Vec3) -> [Vec3; 3] { [0, 1, 2].map(|k| (v.at(p + AXES[k]) - v.at(p - AXES[k])) / (2.0 * h[k])) }
fn divergence(g: &Grid) -> Grid { let v = view::<Vec3>(g); let h = sizes(g); with(g, Col::F(each(g, |_| 0.0, |p, _| { let d = slopes(&v, p, h); d[0].x + d[1].y + d[2].z }))) }
fn curl(g: &Grid) -> Grid { let v = view::<Vec3>(g); let h = sizes(g); with(g, Col::V(each(g, |_| Vec3::ZERO, |p, _| { let d = slopes(&v, p, h); Vec3::new(d[1].z - d[2].y, d[2].x - d[0].z, d[0].y - d[1].x) }))) }
fn laplacian(g: &Grid) -> Grid { let v = view::<f32>(g); let h = sizes(g); with(g, Col::F(each(g, |_| 0.0, |p, i| (0..3).map(|k| (v.at(p + AXES[k]) + v.at(p - AXES[k]) - 2.0 * v.v[i]) / (h[k] * h[k])).sum()))) }

trait Mean: Copy + Send + Sync + Elem { const Z: Self; fn add(self, v: Self) -> Self; fn part(self, n: f32) -> Self; }
impl Mean for f32 { const Z: f32 = 0.0; fn add(self, v: f32) -> f32 { self + v } fn part(self, n: f32) -> f32 { self * n } }
impl Mean for i32 { const Z: i32 = 0; fn add(self, v: i32) -> i32 { self.wrapping_add(v) } fn part(self, n: f32) -> i32 { (self as f32 * n) as i32 } }
impl Mean for Vec3 { const Z: Vec3 = Vec3::ZERO; fn add(self, v: Vec3) -> Vec3 { self + v } fn part(self, n: f32) -> Vec3 { self * n } }
/// Averages along one axis after the other, `times` over.
fn mean<T: Mean>(g: &Grid, width: i32, times: i32) -> Vec<T> {
    let w = width.clamp(1, 1000); let b = T::get(&g.background)[0]; let mut v = T::get(&g.values).to_vec(); let n = 1.0 / (2 * w + 1) as f32; for _ in 0..times.max(0) { for a in AXES { let s = View { g, v: &v, b }; let o = each(g, |i| v[i], |p, _| (-w..=w).fold(T::Z, |t, k| t.add(s.at(p + a * k))).part(n)); v = o; } } v
}
/// The middle value of a cube round each voxel. Vectors are ordered by x, then y, then z.
fn median<T: Copy + Send + Sync + Elem, K: PartialOrd + Copy + Send>(g: &Grid, width: i32, times: i32, key: impl Fn(T) -> K + Sync, back: impl Fn(K) -> T + Sync) -> Vec<T> {
    let w = width.clamp(1, 100); let b = T::get(&g.background)[0]; let mut v = T::get(&g.values).to_vec(); for _ in 0..times.max(0) { let s = View { g, v: &v, b }; let o: Vec<T> = (0..g.len()).into_par_iter().with_min_len(256).map_init(Vec::new, |l, i| { if !g.on(i) { return v[i]; } let p = g.coord(i); l.clear(); for x in -w..=w { for y in -w..=w { for z in -w..=w { l.push(key(s.at(p + IVec3::new(x, y, z)))); } } } let m = l.len() / 2; back(*l.select_nth_unstable_by(m, |a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)).1) }).collect(); v = o; } v
}
fn median_f(g: &Grid, w: i32, t: i32) -> Vec<f32> { median(g, w, t, |v: f32| v, |v| v) }

/// Sets voxels next to set ones, or (minus) clears those next to unset ones. `reach`: 1 faces, 2 also edges, 3 also corners.
fn dilate(g: &Grid, steps: i32, reach: i32) -> Grid {
    if steps == 0 || g.is_empty() { return g.clone(); } let near: Vec<IVec3> = (0..27).map(|i| IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1)).filter(|v| { let n = v.x.abs() + v.y.abs() + v.z.abs(); n > 0 && n <= reach }).collect(); let mut g = if steps > 0 { let Some((lo, hi)) = g.active_box() else { return g.clone() }; let (lo, hi) = ((lo - steps).min(g.origin), (hi + steps).max(g.origin + IVec3::new(g.dims[0] as i32, g.dims[1] as i32, g.dims[2] as i32) - 1)); let d = hi - lo + 1; g.boxed(lo, [d.x as usize, d.y as usize, d.z as usize]) } else { g.clone() };
    if g.active.is_empty() { g.active = vec![true; g.len()]; } for _ in 0..steps.unsigned_abs() { let on = |p: IVec3| g.find(p).is_some_and(|i| g.active[i]); let a = (0..g.len()).into_par_iter().with_min_len(1024).map(|i| if steps > 0 { g.active[i] || { let p = g.coord(i); near.iter().any(|d| on(p + *d)) } } else { g.active[i] && { let p = g.coord(i); near.iter().all(|d| on(p + *d)) } }).collect(); g.active = a; } g
}

// ---------------------------------------------------------------- distance grids

/// Steps towards slope one near the surface, as OpenVDB's LevelSetTracker does (first order, Godunov's scheme), then the band is cut to its width again.
fn track(g: &mut Grid) {
    let h = sizes(g).x; let far = f32::get(&g.background)[0].abs(); let wide = (far / h).ceil().max(1.0) as i32; *g = dilate(g, 1, 1); for _ in 0..wide {
        let v = view::<f32>(g); let dt = 0.3 * h; let o = each(g, |i| v.v[i], |p, i| { let c = v.v[i]; let mut s = 0.0; for a in AXES { let (m, q) = ((c - v.at(p - a)) / h, (v.at(p + a) - c) / h); s += if c > 0.0 { m.max(0.0).powi(2).max(q.min(0.0).powi(2)) } else { m.min(0.0).powi(2).max(q.max(0.0).powi(2)) }; } let sign = c / (c * c + s * h * h).sqrt().max(1e-20); c - dt * sign * (s.sqrt() - 1.0) }); g.values = Col::F(o); }
    let Col::F(v) = &mut g.values else { return }; if g.active.is_empty() { g.active = vec![true; v.len()]; } for (v, a) in v.iter_mut().zip(&mut g.active) { if v.abs() >= far { *v = far.copysign(*v); *a = false; } }
}
fn filtered(g: &Grid, times: i32, f: impl Fn(&Grid) -> Vec<f32>) -> Grid { let mut g = g.clone(); for _ in 0..times.max(0) { g.values = Col::F(f(&g)); track(&mut g); } g }
/// Mean curvature.
fn bend(v: &View<f32>, p: IVec3, h: f32) -> f32 {
    let d = |a: IVec3| (v.at(p + a) - v.at(p - a)) * 0.5; let c = v.at(p); let dd = |a: IVec3| v.at(p + a) - 2.0 * c + v.at(p - a); let x = |a: IVec3, b: IVec3| 0.25 * (v.at(p + a + b) - v.at(p + a - b) - v.at(p - a + b) + v.at(p - a - b)); let [ax, ay, az] = AXES; let (dx, dy, dz) = (d(ax), d(ay), d(az)); let q = dx * dx + dy * dy + dz * dz; if q < 1e-14 { return 0.0; }
    let n = dx * dx * (dd(ay) + dd(az)) + dy * dy * (dd(ax) + dd(az)) + dz * dz * (dd(ax) + dd(ay)) - 2.0 * (dx * dy * x(ax, ay) + dx * dz * x(ax, az) + dy * dz * x(ay, az)); 0.5 * n / q / (h * h)
}

// ---------------------------------------------------------------- sampling and surfaces

/// How a place between voxels is read.
#[derive(Clone, Copy, PartialEq)]
pub enum Way { Nearest, Linear, Quadratic }
fn read<T: Copy>(v: &View<T>, p: Vec3, way: Way, mix: &impl Fn(T, T, f32) -> T, quad: &impl Fn([T; 3], f32) -> T) -> T {
    match way { Way::Nearest => v.at((p + 0.5).floor().as_ivec3()), Way::Linear => { let f = p.floor(); let (t, c) = (p - f, f.as_ivec3()); let g = |x: i32, y: i32| mix(v.at(c + IVec3::new(x, y, 0)), v.at(c + IVec3::new(x, y, 1)), t.z); mix(mix(g(0, 0), g(0, 1), t.y), mix(g(1, 0), g(1, 1), t.y), t.x) }
        Way::Quadratic => { let f = p.floor(); let (t, c) = (p - f, f.as_ivec3()); let three = |f: &dyn Fn(i32) -> T, t: f32| quad([f(-1), f(0), f(1)], t); three(&|x| three(&|y| three(&|z| v.at(c + IVec3::new(x, y, z)), t.z), t.y), t.x) } }
}
fn go<T: Copy + Send + Sync + Elem>(g: &Grid, at: &[Vec3], way: Way, mix: impl Fn(T, T, f32) -> T + Sync, quad: impl Fn([T; 3], f32) -> T + Sync) -> Vec<T> { let v = view::<T>(g); let to = g.matrix.inverse(); at.par_iter().with_min_len(2048).map(|p| read(&v, to.transform_point3(*p), way, &mix, &quad)).collect() }
fn parabola(v: [f32; 3], t: f32) -> f32 { let (a, b) = (0.5 * (v[0] + v[2]) - v[1], 0.5 * (v[2] - v[0])); t * (t * a + b) + v[1] }
pub fn sampled(g: &Grid, at: &[Vec3], way: Way) -> Col {
    match &g.values {
        Col::F(_) => Col::F(go(g, at, way, |a: f32, b, t| a + (b - a) * t, parabola)), Col::V(_) => Col::V(go(g, at, way, |a: Vec3, b, t| a + (b - a) * t, |v: [Vec3; 3], t| Vec3::from_array([0, 1, 2].map(|k| parabola(v.map(|v| v[k]), t))))),
        Col::I(_) => Col::I(go(g, at, way, |a: i32, b, t| (a as f32 + (b - a) as f32 * t) as i32, |v: [i32; 3], t| parabola(v.map(|v| v as f32), t) as i32)), Col::B(_) => Col::B(go(g, at, Way::Nearest, |a: bool, _, _| a, |v: [bool; 3], _| v[1])), c => Col::zeros(c.ty(), at.len()),
    }
}

/// The surface where a grid passes `iso`: within it are larger densities, or smaller distances.
fn surface(g: &Grid, iso: f32, adaptivity: f32) -> Result<Option<Mesh>> {
    let g = Grid { level_set: g.level_set, ..g.cast(Ty::F) }; if g.is_empty() { return Ok(None); } let sign = if g.level_set { 1.0 } else { -1.0 }; let v = f32::get(&g.values); let b = f32::get(&g.background)[0];
    // One voxel of background all round, so that the surface closes where the background is outside.
    let d = g.dims; let pad = [d[0] + 2, d[1] + 2, d[2] + 2]; let mut o = vec![b * sign; pad[0] * pad[1] * pad[2]]; o.par_chunks_mut(pad[0]).enumerate().for_each(|(i, r)| { let (y, z) = (i % pad[1], i / pad[1]); if y == 0 || z == 0 || y > d[1] || z > d[2] { return; } let a = d[0] * (y - 1 + d[1] * (z - 1)); for (x, v) in v[a..a + d[0]].iter().enumerate() { r[x + 1] = v * sign; } });
    let q = xen_sdf::Grid::new(g.origin.as_vec3() - 1.0, 1.0, pad, o)?; let mut m = xen_sdf::to_quads(&q, iso * sign, adaptivity.clamp(0.0, 1.0))?; if m.faces_len() == 0 { return Ok(None); } m.positions.par_iter_mut().for_each(|p| *p = g.matrix.transform_point3(*p)); if g.matrix.determinant() < 0.0 { m.flip_faces(None); } if m.edges.is_empty() { crate::build::calc_edges(&mut m, vec![]); } m.attributes.shift_remove("sharp_face"); Ok(Some(m))
}
/// The same grid with voxels of another size.
fn resized(g: &Grid, voxel: f32) -> Result<Grid> { let Some((lo, hi)) = g.active_box() else { return Ok(g.clone()) }; if !(voxel > 0.0 && voxel.is_finite()) { return Ok(g.clone()); } let (a, b) = (g.matrix.transform_point3(lo.as_vec3()), g.matrix.transform_point3(hi.as_vec3())); let (origin, dims) = boxed(a.min(b) / voxel, a.max(b) / voxel)?; let mut o = Grid { dims, origin, matrix: scale(voxel), values: Col::F(vec![]), active: vec![], ..g.clone() }; let at: Vec<Vec3> = (0..o.len()).into_par_iter().map(|i| o.coord(i).as_vec3() * voxel).collect(); o.values = sampled(g, &at, Way::Linear); Ok(o) }
fn diagonal(p: &[Vec3], more: f32) -> f32 { let b = p.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); if p.is_empty() { 0.0 } else { (b.1 - b.0).length() + more } }

/// `a + (b - c) * k`.
fn mend(a: &Col, b: &Col, c: &Col, k: f32) -> Col { match (a, b, c) { (Col::F(a), Col::F(b), Col::F(c)) => Col::F(a.iter().zip(b).zip(c).map(|((a, b), c)| a + (b - c) * k).collect()), (Col::V(a), Col::V(b), Col::V(c)) => Col::V(a.iter().zip(b).zip(c).map(|((a, b), c)| *a + (*b - *c) * k).collect()), _ => a.clone() } }
/// Values carried along by a velocity.
fn advect(g: &Grid, by: &Grid, dt: f32, scheme: &str, limit: &str) -> Grid {
    let (to, from) = (g.matrix, g.matrix.inverse()); let speed = |p: Vec3| match sampled(by, &[p], Way::Linear) { Col::V(v) => v[0], _ => Vec3::ZERO }; let back = |p: Vec3, dt: f32| -> Vec3 { let v0 = speed(p); match scheme { "Midpoint" => p - speed(p - v0 * (0.5 * dt)) * dt, "Runge-Kutta 3" => { let v1 = speed(p - v0 * (0.5 * dt)); let v2 = speed(p - (v1 * 2.0 - v0) * dt); p - (v0 + v1 * 4.0 + v2) * (dt / 6.0) } "Runge-Kutta 4" => { let v1 = speed(p - v0 * (0.5 * dt)); let v2 = speed(p - v1 * (0.5 * dt)); let v3 = speed(p - v2 * dt); p - (v0 + (v1 + v2) * 2.0 + v3) * (dt / 6.0) } _ => p - v0 * dt } };
    let wide = (Vec3::get(&by.values).iter().map(|v| v.length()).fold(0.0, f32::max) * dt.abs() / sizes(g).min_element()).ceil().min(64.0) as i32; let o = dilate(g, wide + 1, 3); let places = |dt: f32| -> Vec<Vec3> { (0..o.len()).into_par_iter().map(|i| back(to.transform_point3(o.coord(i).as_vec3()), dt)).collect() }; let p = places(dt); let first = sampled(g, &p, Way::Linear);
    let values = if !matches!(scheme, "MacCormack" | "BFECC") { first } else {
        // The error of going there and back again corrects the first guess.
        let once = Grid { values: first.clone(), ..o.clone() }; let again = sampled(&once, &places(-dt), Way::Linear); let own = g.boxed(o.origin, o.dims).values; let second = if scheme == "MacCormack" { mend(&first, &own, &again, 0.5) } else { sampled(&Grid { values: mend(&own, &own, &again, 0.5), ..o.clone() }, &p, Way::Linear) };
        // Not beyond the values round the place it came from.
        let near = |p: &Vec3| -> [Option<usize>; 8] { let c = from.transform_point3(*p).floor().as_ivec3(); std::array::from_fn(|i| { let i = i as i32; g.find(c + IVec3::new(i & 1, i >> 1 & 1, i >> 2)) }) };
        match (second, &first) { (s, _) if limit == "None" => s, (Col::F(s), Col::F(f)) => { let (v, b) = (f32::get(&g.values), f32::get(&g.background)[0]); Col::F((0..s.len()).into_par_iter().map(|i| { let q = near(&p[i]).map(|i| i.map_or(b, |i| v[i])); let (a, b) = (q.iter().copied().fold(f32::MAX, f32::min), q.iter().copied().fold(f32::MIN, f32::max)); if limit == "Clamp" { s[i].clamp(a, b) } else if s[i] < a || s[i] > b { f[i] } else { s[i] } }).collect()) }
            (Col::V(s), Col::V(f)) => { let (v, b) = (Vec3::get(&g.values), Vec3::get(&g.background)[0]); Col::V((0..s.len()).into_par_iter().map(|i| { let q = near(&p[i]).map(|i| i.map_or(b, |i| v[i])); let (a, b) = (q.iter().copied().fold(Vec3::MAX, Vec3::min), q.iter().copied().fold(Vec3::MIN, Vec3::max)); if limit == "Clamp" { s[i].clamp(a, b) } else if s[i].cmplt(a).any() || s[i].cmpgt(b).any() { f[i] } else { s[i] } }).collect()) } (s, _) => s }
    };
    let mut o = Grid { values, ..o }; let far = o.background.clone(); o.active = (0..o.len()).map(|i| o.values.at(i) != far).collect(); o.cropped()
}
/// Two distance grids as one.
fn combined(a: &Grid, b: &Grid, how: &str) -> Result<Grid> {
    let b = if b.matrix == a.matrix { b.clone() } else { moved(b, &a.matrix)? }; let end = |g: &Grid| g.origin + IVec3::new(g.dims[0] as i32, g.dims[1] as i32, g.dims[2] as i32); let (lo, hi) = (a.origin.min(b.origin), end(a).max(end(&b))); let d = (hi - lo).to_array().map(|x| x as usize); let (mut x, y) = (a.boxed(lo, d), b.boxed(lo, d)); let (p, q) = (f32::get(&x.values).to_vec(), f32::get(&y.values)); let sign = if how == "DIFFERENCE" { -1.0 } else { 1.0 };
    let first = |i: usize| match how { "UNION" => p[i] <= q[i], "INTERSECT" => p[i] >= q[i], _ => p[i] >= -q[i] }; let active = (0..p.len()).into_par_iter().map(|i| if first(i) { x.on(i) } else { y.on(i) }).collect(); x.values = Col::F((0..p.len()).into_par_iter().map(|i| if first(i) { p[i] } else { sign * q[i] }).collect()); x.active = active; Ok(x)
}
/// A distance grid read at the voxels of another.
fn moved(g: &Grid, to: &Mat4) -> Result<Grid> { let Some((lo, hi)) = g.active_box() else { return Ok(Grid { matrix: *to, ..g.clone() }) }; let m = to.inverse() * g.matrix; let c = (0..8).map(|i| m.transform_point3(Vec3::new([lo.x, hi.x][i & 1] as f32, [lo.y, hi.y][i >> 1 & 1] as f32, [lo.z, hi.z][i >> 2] as f32))).fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(p), b.1.max(p))); let (origin, dims) = boxed(c.0, c.1)?; let mut o = Grid { origin, dims, matrix: *to, active: vec![], values: Col::F(vec![]), ..g.clone() }; let at: Vec<Vec3> = (0..o.len()).into_par_iter().map(|i| to.transform_point3(o.coord(i).as_vec3())).collect(); o.values = sampled(g, &at, Way::Linear); let far = f32::get(&g.background)[0]; o.active = f32::get(&o.values).iter().map(|v| v.abs() < far).collect(); Ok(o) }

fn volume(g: Option<Grid>) -> Geo { match g { Some(g) if g.count() > 0 => Geo { volumes: Some(Arc::new(vec![("density".into(), Arc::new(g))])), ..Default::default() }, _ => Geo::default() } }
fn only(g: &Geo) -> Geo { Geo { name: g.name.clone(), inst: g.inst.clone(), ..Default::default() } }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let kind = |n: &N, i: usize| n.node.outputs.get(i).and_then(|o| ty_of(&o.kind)).unwrap_or(Ty::F); let none = |n: &N| arc(Grid::empty(n.node.outputs.first().and_then(|o| ty_of(&o.kind)).unwrap_or(Ty::F), Mat4::IDENTITY));
    macro_rules! grid { ($k:expr) => { match n.grid($k)? { Some(g) if !g.is_empty() => g, _ => { let v = none(n); n.out_at(0, v)?; return Ok(true) } } } }
    macro_rules! sdf { ($k:expr) => {{ let g = grid!($k); if !g.level_set { n.note("Grid is not a signed distance field".into()); let v = none(n); n.out_at(0, v)?; return Ok(true); } g }} }
    match id {
        "GeometryNodeVolumeCube" | "GeometryNodeCubeGridTopology" => {
            let cube = id == "GeometryNodeVolumeCube"; let (lo, hi) = if cube { (n.vec("Min")?, n.vec("Max")?) } else { (n.vec("Bounds Min")?, n.vec("Bounds Max")?) }; let r = IVec3::new(n.i32("Resolution X")?, n.i32("Resolution Y")?, n.i32("Resolution Z")?); let origin = if cube { IVec3::ZERO } else { IVec3::new(n.i32("Min X")?, n.i32("Min Y")?, n.i32("Min Z")?) }; let size = hi - lo;
            if cube && (r.min_element() < 2 || size.min_element() <= 0.0) || r.min_element() < 1 { n.note("Resolution must be greater than 1 and bounds must have a volume".into()); let v = if cube { Val::from(Geo::default()) } else { none(n) }; n.out_at(0, v)?; return Ok(true); } if r.x as f64 * r.y as f64 * r.z as f64 > MOST as f64 { return Err(XenError::invalid("the volume has too many voxels")); }
            let step = if cube { size / (r - 1).as_vec3() } else { size / r.as_vec3() }; let start = if cube { lo } else { lo }; let matrix = Mat4::from_translation(start) * Mat4::from_scale(step) * Mat4::from_translation(-origin.as_vec3()); let dims = [r.x as usize, r.y as usize, r.z as usize]; let mut g = Grid { dims, origin, matrix, values: Col::B(vec![true; dims[0] * dims[1] * dims[2]]), active: vec![], background: Col::B(vec![false]), level_set: false };
            if cube { let (d, b) = (n.fld("Density")?, n.f32("Background")?); g = g.fill(&d)?; g.active = f32::get(&g.values).par_iter().map(|v| *v != b).collect(); g.background = Col::F(vec![b]); n.out_at(0, volume(Some(g)))?; } else { n.out_at(0, arc(g))?; }
        }
        "GeometryNodeMeshToVolume" => {
            let g = n.geo("Mesh")?; let (d, by) = (n.f32("Density")?, &*n.text("Resolution Mode")? == "Amount"); let v = if by { n.f32("Voxel Amount")? } else { n.f32("Voxel Size")? }; let w = n.f32("Interior Band Width")?;
            let g = Arc::new(g).each_real(&mut |g| { let r = match &g.mesh { Some(m) if v > 0.0 => fog(m, if by { diagonal(&m.positions, 0.0) / v } else { v }, d, w)?, _ => None }; *g = Geo { volumes: volume(r).volumes, ..only(g) }; Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodePointsToVolume" => {
            let g = n.geo("Points")?; let (d, by) = (n.f32("Density")?, &*n.text("Resolution Mode")? == "Amount"); let v = if by { n.f32("Voxel Amount")? } else { n.f32("Voxel Size")? }; let rad = n.fld("Radius")?;
            let g = Arc::new(g).each_real(&mut |g| {
                let q = if v > 0.0 { super::attrs::on(g, super::attrs::Comp::Points, Dom::Point, |e| Ok((e.vecs(&position())?, e.floats(&rad)?)))? } else { None }; let r = match q { Some((p, r)) => { let v = if by { diagonal(&p, 2.0 * r.iter().copied().fold(0.0, f32::max)) / v } else { v }; balls(&p, &r, v, v)?.map(|mut g| { if let Col::F(x) = &mut g.values { g.active = x.par_iter().map(|d| *d <= 0.0).collect(); x.par_iter_mut().for_each(|x| *x = if *x <= 0.0 { d * (-*x / v).min(1.0) } else { 0.0 }); } g.background = Col::F(vec![0.0]); g.level_set = false; g.cropped() }) } None => None };
                *g = Geo { volumes: volume(r).volumes, ..only(g) }; Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodeMeshToDensityGrid" => { let g = n.geo("Mesh")?; let (d, v, w) = (n.f32("Density")?, n.f32("Voxel Size")?, n.f32("Gradient Width")?); let r = match &g.mesh { Some(m) => fog(m, v, d, w)?, None => None }; let e = none(n); n.out_at(0, r.map_or(e, arc))?; }
        "GeometryNodeMeshToSDFGrid" => { let g = n.geo("Mesh")?; let (v, w) = (n.f32("Voxel Size")?, n.i32("Band Width")?.max(1) as f32); let r = match &g.mesh { Some(m) => band(m, v, v * w, v * w)?, None => None }; let e = none(n); n.out_at(0, r.map_or(e, arc))?; }
        // Distances counted in voxels, which is what Blender gives here.
        "GeometryNodePointsToSDFGrid" => { let g = n.geo("Points")?; let (r, v) = (n.fld("Radius")?, n.f32("Voxel Size")?); let r = super::attrs::on(&g, super::attrs::Comp::Points, Dom::Point, |e| Ok((e.vecs(&position())?, e.floats(&r)?)))?; let r = match r { Some((p, r)) => balls(&p, &r, v, v)?, None => None }; let e = none(n); n.out_at(0, r.map_or(e, |mut g| { if let Col::F(x) = &mut g.values { x.par_iter_mut().for_each(|x| *x /= v); } g.background = Col::F(vec![1.0]); arc(g) }))?; }
        "GeometryNodeGridToMesh" => { let g = n.grid("Grid")?; let (t, a) = (n.f32("Threshold")?, n.f32("Adaptivity")?); let m = match g { Some(g) => surface(&g, t, a)?, None => None }; n.out_at(0, m.map_or(Geo::default(), Geo::of_mesh))?; }
        "GeometryNodeVolumeToMesh" => {
            let g = n.geo("Volume")?; let (mode, t, a) = (n.text("Resolution Mode")?, n.f32("Threshold")?, n.f32("Adaptivity")?); let v = match &*mode { "Amount" => n.f32("Voxel Amount")?, "Size" => n.f32("Voxel Size")?, _ => 0.0 };
            let g = Arc::new(g).each_real(&mut |g| {
                let mut l = vec![]; for (_, x) in g.volumes.iter().flat_map(|v| v.iter()) { if x.ty() != Ty::F { continue; } let size = match &*mode { "Grid" => None, "Size" => Some(v), _ => { let Some((lo, hi)) = x.active_box() else { continue }; Some(if v > 0.0 { (Mat3::from_mat4(x.matrix) * (hi - lo + 1).as_vec3()).abs().max_element() / v } else { 0.0 }) } }; let m = match size { None => surface(x, t, a)?, Some(v) if v > 0.0 => surface(&resized(x, v)?, t, a)?, _ => None }; if let Some(m) = m { l.push(crate::join::Piece { g: Arc::new(Geo::of_mesh(m)), m: Mat4::IDENTITY, from: None }); } }
                *g = Geo { mesh: if l.is_empty() { None } else { crate::join::join(l, &vec![])?.mesh }, ..only(g) }; Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodeGridToPoints" => {
            let Some(g) = n.grid("Grid")?.filter(|g| g.count() > 0) else { n.out_at(0, Geo::default())?; for i in 1..n.node.outputs.len() { let t = kind(n, i); n.out_at(i, konst(Col::zeros(t, 1)))?; } return Ok(true) }; let ix = g.in_order(); let at: Vec<IVec3> = ix.par_iter().map(|i| g.coord(*i as usize)).collect(); let mut m = Mesh { positions: at.par_iter().map(|c| g.matrix.transform_point3(c.as_vec3())).collect(), ..Default::default() };
            let mut mark = |n: &mut N, key: &str, c: &dyn Fn() -> Col| -> Result<()> { if n.used(key) { let c = c(); let (name, ty) = (anonymous(), c.ty()); put_attr(&mut m.attributes, &name, Domain::Point, c, ""); n.out(key, attr(&name, ty))?; } Ok(()) }; mark(n, "Value", &|| g.values.take(&ix))?; for (i, key) in ["X", "Y", "Z"].iter().enumerate() { mark(n, key, &|| Col::I(at.iter().map(|c| c[i]).collect()))?; } mark(n, "Is Tile", &|| Col::B(vec![false; at.len()]))?; mark(n, "Extent", &|| Col::I(vec![1; at.len()]))?; n.out_at(0, Geo::of_points(m))?;
        }
        "GeometryNodeGetNamedGrid" => { let mut g = n.geo("Volume")?; let (name, rm) = (n.text("Name")?, n.bool("Remove")?); let r = g.volumes.as_ref().and_then(|v| v.iter().find(|v| v.0 == *name)).map(|v| v.1.clone()); if rm && r.is_some() && let Some(v) = &mut g.volumes { Arc::make_mut(v).retain(|v| v.0 != *name); if v.is_empty() { g.volumes = None; } } let ty = kind(n, 1); n.out("Grid", r.map_or_else(|| arc(Grid::empty(ty, Mat4::IDENTITY)), |r| if r.ty() == ty { Val::Grid(r) } else { arc(r.cast(ty)) }))?; n.out("Volume", g)?; }
        "GeometryNodeStoreNamedGrid" => { let mut g = n.geo("Volume")?; let name = n.text("Name")?.to_string(); if let Some(x) = n.grid("Grid")? { let v = Arc::make_mut(g.volumes.get_or_insert_default()); v.retain(|v| v.0 != name); v.push((name, x)); } n.out_at(0, g)?; }
        "GeometryNodeGridInfo" => { let g = n.grid("Grid")?; let ty = kind(n, 1); let (m, b) = g.map_or((Mat4::IDENTITY, Col::zeros(ty, 1)), |g| (g.matrix, g.background.clone())); n.out("Transform", konst(Col::M(vec![m])))?; n.out("Background Value", konst(b))?; }
        "GeometryNodeSetGridTransform" => { let g = grid!("Grid"); let m: Mat4 = n.one("Transform")?; let ok = m.is_finite() && m.determinant().abs() > 1e-12; n.out("Is Valid", k(ok))?; n.out("Grid", if ok { arc(Grid { matrix: m, ..(*g).clone() }) } else { Val::Grid(g) })?; }
        "GeometryNodeSetGridBackground" => { let g = grid!("Grid"); let ty = g.ty(); let b = match n.val("Background")? { Val::Fld(f) => { let p = Part::Plain; let c = Eval::plain(&p, 1).full(&f)?; cast(&c, ty) } _ => Col::zeros(ty, 1) }; let mut g = (*g).clone(); if !g.active.is_empty() { let off: Vec<u32> = (0..g.len() as u32).filter(|i| !g.active[*i as usize]).collect(); let old = g.values.take(&off); let bg = g.background.clone(); let same: Vec<u32> = (0..off.len()).filter(|i| old.at(*i) == bg).map(|i| off[i]).collect(); g.values.scatter(&same, &b.clone().full(same.len())); } g.background = b; n.out_at(0, arc(g))?; }
        "GeometryNodeGridClip" => { let g = grid!("Grid"); let lo = IVec3::new(n.i32("Min X")?, n.i32("Min Y")?, n.i32("Min Z")?); let hi = IVec3::new(n.i32("Max X")?, n.i32("Max Y")?, n.i32("Max Z")?); let mut o = (*g).clone(); o.active = (0..g.len()).into_par_iter().map(|i| { let c = g.coord(i); g.on(i) && c.cmpge(lo).all() && c.cmple(hi).all() }).collect(); let off: Vec<u32> = (0..o.len() as u32).filter(|i| !o.active[*i as usize]).collect(); let b = o.background.clone().full(off.len()); o.values.scatter(&off, &b); n.out_at(0, arc(o.cropped()))?; }
        // Grids here have no tiles, so there is nothing to join or split.
        "GeometryNodeGridPrune" | "GeometryNodeGridVoxelize" => { let g = grid!("Grid"); n.out_at(0, Val::Grid(g))?; }
        "GeometryNodeGridDilateAndErode" => { let g = grid!("Grid"); let r = match &*n.text("Connectivity")? { "Face" => 1, "Edge" => 2, _ => 3 }; let s = n.i32("Steps")?; n.out_at(0, arc(dilate(&g, s.clamp(-1000, 1000), r)))?; }
        "GeometryNodeGridGradient" => { let g = grid!("Grid"); n.out_at(0, arc(gradient(&g)))?; }
        "GeometryNodeGridLaplacian" => { let g = grid!("Grid"); n.out_at(0, arc(laplacian(&g)))?; }
        "GeometryNodeGridDivergence" => { let g = grid!("Grid"); n.out_at(0, arc(divergence(&g)))?; }
        "GeometryNodeGridCurl" => { let g = grid!("Grid"); n.out_at(0, arc(curl(&g)))?; }
        "GeometryNodeGridMean" => { let g = grid!("Grid"); let (w, t) = (n.i32("Width")?, n.i32("Iterations")?); let values = match g.ty() { Ty::F => Col::F(mean(&g, w, t)), Ty::I => Col::I(mean(&g, w, t)), Ty::V => Col::V(mean(&g, w, t)), _ => g.values.clone() }; n.out_at(0, arc(Grid { values, ..(*g).clone() }))?; }
        "GeometryNodeGridMedian" => { let g = grid!("Grid"); let (w, t) = (n.i32("Width")?, n.i32("Iterations")?); let values = match g.ty() { Ty::F => Col::F(median_f(&g, w, t)), Ty::I => Col::I(median(&g, w, t, |v: i32| v, |v| v)), Ty::V => Col::V(median(&g, w, t, |v: Vec3| v.to_array(), Vec3::from_array)), _ => g.values.clone() }; n.out_at(0, arc(Grid { values, ..(*g).clone() }))?; }
        "GeometryNodeGridAdvect" => { let g = grid!("Grid"); let v = n.grid("Velocity")?; let (dt, s, l) = (n.f32("Time Step")?, n.text("Integration Scheme")?, n.text("Limiter")?); n.out_at(0, match v { Some(v) if !v.is_empty() => arc(advect(&g, &v, dt, &s, &l)), _ => Val::Grid(g) })?; }
        "GeometryNodeSDFGridBoolean" => { let how = n.prop("operation"); let mut o: Option<Grid> = None; if how == "DIFFERENCE" { o = Some((*sdf!("Grid 1")).clone()); } for v in n.vals("Grid 2")? { if let Val::Grid(g) = v && !g.is_empty() { if !g.level_set { n.note("Grid is not a signed distance field".into()); let v = none(n); n.out_at(0, v)?; return Ok(true); } o = Some(match &o { Some(a) => combined(a, &g, how)?, None => (*g).clone() }); } } let e = none(n); n.out_at(0, o.map_or(e, arc))?; }
        "GeometryNodeSDFGridOffset" => { let g = sdf!("Grid"); let mut left = n.f32("Distance")?; let h = sizes(&g).x; let far = f32::get(&g.background)[0]; let mut o = (*g).clone(); if !left.is_finite() || left.abs() > 1000.0 * h { return Err(XenError::invalid("the distance is more than a thousand voxels")); } while left != 0.0 { let s = left.clamp(-0.5 * h, 0.5 * h); left -= s; o.values = Col::F(f32::get(&o.values).par_iter().map(|v| if v.abs() >= far { *v } else { v - s }).collect()); track(&mut o); } n.out_at(0, arc(o))?; }
        "GeometryNodeSDFGridMean" => { let g = sdf!("Grid"); let (w, t) = (n.i32("Width")?, n.i32("Iterations")?); n.out_at(0, arc(filtered(&g, t, |g| mean(g, w, 1))))?; }
        "GeometryNodeSDFGridMedian" => { let g = sdf!("Grid"); let (w, t) = (n.i32("Width")?, n.i32("Iterations")?); n.out_at(0, arc(filtered(&g, t, |g| median_f(g, w, 1))))?; }
        "GeometryNodeSDFGridLaplacian" => { let g = sdf!("Grid"); let t = n.i32("Iterations")?; n.out_at(0, arc(filtered(&g, t, |g| { let v = view::<f32>(g); each(g, |i| v.v[i], |p, i| v.v[i] + (AXES.iter().map(|a| v.at(p + *a) + v.at(p - *a)).sum::<f32>() - 6.0 * v.v[i]) / 6.0) })))?; }
        "GeometryNodeSDFGridMeanCurvature" => { let g = sdf!("Grid"); let t = n.i32("Iterations")?; n.out_at(0, arc(filtered(&g, t, |g| { let v = view::<f32>(g); let h = sizes(g).x; each(g, |i| v.v[i], |p, i| v.v[i] + h * h / 3.0 * bend(&v, p, h)) })))?; }
        "GeometryNodeSDFGridFillet" => return n.unsupported("SDF Grid Fillet"),
        "GeometryNodeSampleGrid" => { let ty = kind(n, 0); let Some(g) = n.grid("Grid")?.filter(|g| !g.is_empty()) else { n.out_at(0, konst(Col::zeros(ty, 1)))?; return Ok(true) }; let p = n.fld("Position")?; let way = match &*n.text("Interpolation")? { "Nearest Neighbor" => Way::Nearest, "Trilinear" => Way::Linear, _ => Way::Quadratic }; let f = call(&[ty], vec![p], move |c, _| vec![cast(&sampled(&g, Vec3::get(c[0]), way), ty)])[0].clone(); n.out_at(0, f)?; }
        "GeometryNodeSampleGridIndex" => { let ty = kind(n, 0); let Some(g) = n.grid("Grid")?.filter(|g| !g.is_empty()) else { n.out_at(0, konst(Col::zeros(ty, 1)))?; return Ok(true) }; let (x, y, z) = (n.fld("X")?, n.fld("Y")?, n.fld("Z")?); let f = call(&[ty], vec![x, y, z], move |c, n| { let (x, y, z) = (i32::get(c[0]), i32::get(c[1]), i32::get(c[2])); let w = width(c, n); vec![g.at_voxels(&Voxels { at: (0..w).map(|i| IVec3::new(at(x, i), at(y, i), at(z, i))).collect(), matrix: g.matrix })] })[0].clone(); n.out_at(0, f)?; }
        "GeometryNodeFieldToGrid" => { let t = n.grid("Topology")?; for i in 1..n.node.inputs.len() { if n.node.inputs[i].kind == "CUSTOM" { continue; } let ty = ty_of(&n.node.inputs[i].kind).unwrap_or(Ty::F); let f = n.fld_at(i)?; let v = match &t { Some(t) if !t.is_empty() => t.fill(&f)?, _ => Grid::empty(ty, Mat4::IDENTITY) }; n.out_at(i - 1, arc(v))?; } }
        _ => return Ok(false),
    } Ok(true)
}
