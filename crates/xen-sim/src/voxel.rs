//! Meshes on a grid: how far each cell's centre is from the surface.
use crate::{contact::Surface, grid::{sample, Dims, Span, CENTRE}};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::glam::{Mat4, Vec3};
/// How a thing on the grid moves: `back` takes a place now to where it was a frame ago, both in cells.
#[derive(Clone, Debug)]
pub struct Motion { pub back: Mat4, /// From cells a frame to metres a second, by the share that is passed on.
    pub rate: f32, pub base: Vec3, /// Speed away from the surface.
    pub normal: f32, pub distance: Arc<Vec<f32>> }
impl Motion {
    pub fn at(&self, d: Dims, p: Vec3) -> Vec3 {
        let mut v = self.base; if self.rate != 0.0 { v += (p - self.back.transform_point3(p)) * self.rate; } if self.normal != 0.0 { v += slope(d, &self.distance, p) * self.normal; } v
    }
}
/// Which way a distance grows.
pub fn slope(d: Dims, a: &[f32], p: Vec3) -> Vec3 { Vec3::from_array(std::array::from_fn(|k| { let mut e = Vec3::ZERO; e[k] = 0.5; sample(d, a, p + e, CENTRE) - sample(d, a, p - e, CENTRE) })).normalize_or_zero() }
/// Signed distance in cells, right within `band` of the surface and held at ±band beyond. `pos` is in cells, cell (x, y, z) spanning x..x+1. An open mesh has no inside.
pub fn distance(d: Dims, tris: &[[u32; 3]], pos: &[Vec3], band: f32) -> Vec<f32> {
    let mut out = vec![band; d.len()]; if tris.is_empty() { return out; } let s = Surface::new(tris.to_vec(), pos.to_vec()); let closed = s.closed(); let mut mark = vec![0u8; d.len()]; let slab = d.slab();
    // Cells a triangle's box, grown by the band, touches: sorted by slice so that slices can be filled side by side.
    let boxes: Vec<([usize; 3], [usize; 3])> = tris.iter().filter_map(|t| { let p = t.map(|i| pos[i as usize]); let lo = p[0].min(p[1]).min(p[2]) - band - 0.5; let hi = p[0].max(p[1]).max(p[2]) + band + 0.5; if !lo.is_finite() || !hi.is_finite() { return None; } let c = |v: f32, n: usize| v.clamp(0.0, n as f32) as usize; let (l, h) = ([c(lo.x, d.0[0]), c(lo.y, d.0[1]), c(lo.z, d.0[2])], [c(hi.x + 1.0, d.0[0]), c(hi.y + 1.0, d.0[1]), c(hi.z + 1.0, d.0[2])]); (0..3).all(|i| l[i] < h[i]).then_some((l, h)) }).collect(); if boxes.is_empty() && !closed { return out; }
    let (low, high) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); let mut by: Vec<Vec<u32>> = vec![vec![]; d.0[2]]; for (i, (l, h)) in boxes.iter().enumerate() { for b in &mut by[l[2]..h[2]] { b.push(i as u32); } } mark.par_chunks_mut(slab).zip(&by).for_each(|(m, l)| for i in l { let (l, h) = &boxes[*i as usize]; for y in l[1]..h[1] { m[y * d.0[0] + l[0]..y * d.0[0] + h[0]].fill(1); } });
    out.par_chunks_mut(slab).zip(mark.par_chunks(slab)).enumerate().for_each(|(z, (o, m))| for y in 0..d.0[1] { let r = y * d.0[0]..(y + 1) * d.0[0]; let mut inside: Option<bool> = if y as f32 + 0.5 < low.y || y as f32 + 0.5 > high.y || z as f32 + 0.5 < low.z || z as f32 + 0.5 > high.z { Some(false) } else { None }; let row = &m[r.clone()]; for (x, v) in o[r].iter_mut().enumerate() {
        let p = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5); if row[x] == 1 { match s.nearest(p, 1.0, band * 1.75) { Some((q, i, _)) => { let i = i && closed; *v = (p.distance(q) * if i { -1.0 } else { 1.0 }).clamp(-band, band); inside = Some(i); } None => { let i = *inside.get_or_insert_with(|| closed && s.nearest(p, 1.0, f32::INFINITY).is_some_and(|n| n.1)); *v = if i { -band } else { band }; } } }
        else { let i = *inside.get_or_insert_with(|| closed && s.nearest(p, 1.0, f32::INFINITY).is_some_and(|n| n.1)); *v = if i { -band } else { band }; } } }); out
}
/// The span of the cells below `level`.
pub fn below(d: Dims, a: &[f32], level: f32) -> Option<Span> {
    a.par_chunks(d.slab()).enumerate().filter_map(|(z, a)| { let mut s: Option<Span> = None; for y in 0..d.0[1] { let r = &a[y * d.0[0]..(y + 1) * d.0[0]]; let Some(x0) = r.iter().position(|v| *v < level) else { continue }; let x1 = r.iter().rposition(|v| *v < level).unwrap_or(x0); let n = Span { lo: [x0, y, z], hi: [x1 + 1, y + 1, z + 1] }; s = Some(match s { Some(s) => s.join(n), None => n }); } s }).reduce_with(|a, b| a.join(b))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_box_on_the_grid_has_its_distances() {
        let d = Dims([20, 18, 16]); let (lo, hi) = (Vec3::new(5.2, 4.1, 3.3), Vec3::new(14.6, 12.7, 11.9)); let p: Vec<Vec3> = (0..8).map(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })).collect();
        let t = vec![[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]]; let a = distance(d, &t, &p, 3.0); let (c, h) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        for i in 0..d.len() { let q = (Vec3::new((i % 20) as f32 + 0.5, (i / 20 % 18) as f32 + 0.5, (i / 360) as f32 + 0.5) - c).abs() - h; let e = q.max(Vec3::ZERO).length() + q.max_element().min(0.0); assert!((a[i] - e.clamp(-3.0, 3.0)).abs() < 1e-3, "{i}: {} {e}", a[i]); } let s = below(d, &a, 0.0).unwrap(); assert_eq!((s.lo, s.hi), ([5, 4, 3], [15, 13, 12]));
    }
}
