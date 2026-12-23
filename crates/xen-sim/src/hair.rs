//! Hair of particle systems: parents grown from the surface, their children around or between them, and what shapes both. The formulas follow from the paths Blender 5.2 gives for single settings.
use crate::{noise, particles::{Emitter, Root}, tree};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use xen_core::{glam::{Mat3, Quat, Vec2, Vec3}, Strands};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kids { None, Simple, Between }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kink { None, Curl, Radial, Wave, Braid }
#[derive(Clone, Debug)]
pub struct Style {
    pub seed: u64, /// Points a strand has: 2^step + 1.
    pub step: u32, pub smooth: bool, pub kids: Kids, pub per_parent: usize, pub show_parents: bool, pub radius: f32, pub roundness: f32, pub length: f32, pub length_threshold: f32, pub length_random: f32, pub parting: f32, pub parting_min: f32, pub parting_max: f32,
    pub clump: f32, pub clump_shape: f32, pub clump_curve: Option<[f32; 33]>, pub rough: f32, pub rough_size: f32, pub rough_random: f32, pub rough_random_size: f32, pub rough_threshold: f32, pub rough_end: f32, pub rough_end_shape: f32, pub rough_curve: Option<[f32; 33]>,
    pub kink: Kink, pub amplitude: f32, pub amplitude_clump: f32, pub amplitude_random: f32, pub flat: f32, pub frequency: f32, pub kink_shape: f32, pub kink_axis: usize, pub kink_axis_random: f32, pub twist: f32, pub twist_curve: Option<[f32; 33]>, /// Radii at root and tip in metres, and how the one becomes the other.
    pub root_radius: f32, pub tip_radius: f32, pub shape: f32, pub close_tip: bool,
}
/// Guide hairs with their roots; keys in the space the strands are wanted in.
#[derive(Clone, Debug, Default)]
pub struct Guides { pub roots: Vec<Root>, pub keys: Vec<Vec<Vec3>> }
fn curve(c: &Option<[f32; 33]>, t: f32) -> f32 { match c { Some(c) => { let x = t.clamp(0.0, 1.0) * 32.0; let i = (x as usize).min(31); c[i] + (c[i + 1] - c[i]) * (x - i as f32) } None => 1.0 } }
/// A point of the smooth curve through (or, as a B-spline, near) the keys.
pub fn along(k: &[Vec3], t: f32, spline: bool) -> Vec3 {
    let n = k.len(); if n == 0 { return Vec3::ZERO; } if n == 1 { return k[0]; } let x = t.clamp(0.0, 1.0) * (n - 1) as f32; let i = (x as usize).min(n - 2); let s = x - i as f32; let (b, c) = (k[i], k[i + 1]); let a = if i > 0 { k[i - 1] } else { b * 2.0 - c }; let d = if i + 2 < n { k[i + 2] } else { c * 2.0 - b }; let (s2, s3) = (s * s, s * s * s);
    if spline { (a * (1.0 - 3.0 * s + 3.0 * s2 - s3) + b * (4.0 - 6.0 * s2 + 3.0 * s3) + c * (1.0 + 3.0 * s + 3.0 * s2 - 3.0 * s3) + d * s3) / 6.0 } else { (b * 2.0 + (c - a) * s + (a * 2.0 - b * 5.0 + c * 4.0 - d) * s2 + (b * 3.0 - a - c * 3.0 + d) * s3) * 0.5 }
}
/// All strands to draw: the guides themselves without children or where asked for, then the children.
pub fn strands(g: &Guides, e: &Emitter, s: &Style, kids: &[Root], uv: impl Fn(&Root) -> Option<Vec2> + Sync) -> Strands {
    let points = (1usize << s.step.min(10)) + 1; let n = g.keys.len(); let base: Vec<Vec<Vec3>> = g.keys.par_iter().map(|k| (0..points).map(|i| along(k, i as f32 / (points - 1) as f32, s.smooth)).collect()).collect(); let mut out: Vec<(Vec<Vec3>, Root)> = vec![]; if s.kids == Kids::None || s.show_parents { out.extend(base.iter().cloned().zip(g.roots.iter().copied())); }
    let simple = s.kids == Kids::Simple; let total = match s.kids { Kids::None => 0, Kids::Simple => n * s.per_parent, Kids::Between => if n == 0 { 0 } else { kids.len() } };
    if total > 0 {
        let at: Vec<Vec3> = base.iter().map(|b| b[0]).collect(); let finder = (!simple).then(|| tree::Tree::new(at.iter().map(|p| tree::Bounds::of(&[*p])).collect()));
        out.par_extend((0..total).into_par_iter().filter_map(|i| {
            let c = i as u64; let seed = s.seed ^ 0xc41d; let (mut path, lead, root);
            if simple { let k = i % n; root = g.roots[k]; let (_, nor) = e.point(&root); let (x, y) = frame(nor); let r = loop3(seed, c); let flat = Vec2::new(r.x, r.y); let d = flat.normalize_or_zero() * (flat.length() + (r.length() - flat.length()) * s.roundness) * s.radius; let off = x * d.x + y * d.y; path = base[k].iter().map(|p| *p + off).collect::<Vec<_>>(); lead = k; }
            else {
                root = kids[i]; let (p, _) = e.point(&root); let near = few(finder.as_ref()?, &at, p); let first = near.first()?.0; let d0 = near[0].1.max(1e-9); let mut w: Vec<(usize, f32)> = near.iter().map(|(k, d)| (*k, 1.0 / (d + d0 * 0.05 + 1e-9))).collect();
                // Hairs that point apart part: the child follows the nearest alone.
                if s.parting > 0.0 { let t0 = (base[first][points - 1] - base[first][0]).normalize_or_zero(); for x in w.iter_mut().skip(1) { let t = (base[x.0][points - 1] - base[x.0][0]).normalize_or_zero(); let a = t.dot(t0).clamp(-1.0, 1.0).acos().to_degrees(); let (lo, hi) = (s.parting_min, s.parting_max.max(s.parting_min + 1e-3)); x.1 *= 1.0 - s.parting * ((a - lo) / (hi - lo)).clamp(0.0, 1.0); } }
                let sum: f32 = w.iter().map(|x| x.1).sum(); path = (0..points).map(|j| p + w.iter().map(|(k, w)| (base[*k][j] - base[*k][0]) * (w / sum)).sum::<Vec3>()).collect(); lead = first;
            }
            shape(&mut path, &base[lead], s, i); Some((path, root))
        }).collect::<Vec<_>>());
    }
    let mut r = Strands { offsets: Vec::with_capacity(out.len() + 1), points: Vec::with_capacity(out.len() * points), radii: vec![], material: None, root_uv: vec![] }; r.offsets.push(0); let radii: Vec<f32> = (0..points).map(|j| { let t = j as f32 / (points - 1) as f32; let e = if s.shape < 0.0 { 1.0 + s.shape } else { 1.0 / (1.0 - s.shape).max(1e-3) }; let x = s.root_radius + (s.tip_radius - s.root_radius) * t.powf(e.max(1e-3)); if s.close_tip && j + 1 == points { 0.0 } else { x } }).collect();
    let uvs: Vec<Option<Vec2>> = out.par_iter().map(|x| uv(&x.1)).collect(); if !uvs.is_empty() && uvs.iter().all(|u| u.is_some()) { r.root_uv = uvs.into_iter().flatten().collect(); } for (p, _) in out { r.points.extend(p); r.radii.extend(&radii); r.offsets.push(r.points.len() as u32); } r
}
fn frame(n: Vec3) -> (Vec3, Vec3) { let q = Quat::from_rotation_arc(Vec3::Z, n.normalize_or(Vec3::Z)); (q * Vec3::X, q * Vec3::Y) }
/// Evenly inside the unit ball.
fn loop3(seed: u64, i: u64) -> Vec3 { noise::sphere(seed, i, 0) * noise::unit(seed, i, 3).cbrt() }
fn few(t: &tree::Tree, at: &[Vec3], p: Vec3) -> Vec<(usize, f32)> {
    let mut l: Vec<(usize, f32)> = vec![]; for _ in 0..4.min(at.len()) { let Some((k, d)) = t.nearest(p, f32::INFINITY, |k| if l.iter().any(|x| x.0 == k as usize) { f32::INFINITY } else { at[k as usize].distance_squared(p) }) else { break }; if !d.is_finite() { break; } l.push((k as usize, d.sqrt())); } l
}
fn shape(path: &mut [Vec3], lead: &[Vec3], s: &Style, i: usize) {
    let c = i as u64; let seed = s.seed ^ 0x5a1e; let n = path.len(); let last = (n - 1) as f32; let along = (lead[n - 1] - lead[0]).normalize_or(Vec3::Z); let (x, y) = frame(along); let u = |k: u64| noise::unit(seed, c, k);
    // Which way it curls: against the frame's Y, or as the other axes have it.
    let mut side = match s.kink_axis { 0 => x, 1 => along, _ => -y }; if s.kink_axis_random > 0.0 { side = Quat::from_axis_angle(along, (u(5) - 0.5) * TAU * s.kink_axis_random) * side; } let turn = |a: f32| Quat::from_axis_angle(along, a); let amp = s.amplitude * (1.0 - s.amplitude_random * u(6)); let root = path[0];
    for (j, p) in path.iter_mut().enumerate() {
        let t = j as f32 / last; let mut q = *p; let l = lead[j];
        if s.twist != 0.0 { q = l + turn(TAU * s.twist * t * curve(&s.twist_curve, t)) * (q - l); }
        let pull = { let a = s.clump.abs(); if s.clump_curve.is_some() { curve(&s.clump_curve, t) } else if a > 0.0 { let e = if s.clump_shape < 0.0 { 1.0 + s.clump_shape } else { 1.0 + 9.0 * s.clump_shape }; a * (if s.clump > 0.0 { t } else { 1.0 - t }).powf(e.max(1e-3)) } else { 0.0 } };
        if s.kink != Kink::None {
            let k = { let e = if s.kink_shape < 0.0 { 1.0 + s.kink_shape } else { 1.0 / (1.0 - s.kink_shape).max(1e-3) }; t.powf(e.max(1e-3)) } * s.frequency * PI; let a = amp * (1.0 + pull * (1.0 - s.amplitude_clump) / (1.0 - pull).max(0.05)); let near = q - l; let near = near - along * near.dot(along);
            let flat = 1.0 - s.flat.clamp(0.0, 1.0) * 0.5;
            q += match s.kink { Kink::Curl => turn(k) * side * a, Kink::Wave => side * (a * k.sin()) - side * (near.dot(side) * (1.0 - flat) * 2.0), Kink::Radial => near * (a * k.sin()), Kink::Braid => { let b = k + TAU * (i % 3) as f32 / 3.0; let r = near * 0.25; side.cross(along) * (a * b.cos()) + side * (a * 0.5 * (2.0 * b).sin()) + r - near } Kink::None => Vec3::ZERO };
        }
        q += (l - q) * pull; let much = curve(&s.rough_curve, t);
        if s.rough != 0.0 { let z = s.rough_size.max(1e-3); q += (noise::perlin3((root + along * t) / z, 11) - noise::perlin3(root / z, 11)) * s.rough * much; }
        if s.rough_random != 0.0 { let deep = u(7); if deep >= s.rough_threshold { let at = noise::unit3(seed, c, 8) * 100.0; let z = s.rough_random_size.max(1e-3); q += (noise::perlin3(at + along * (t / z), 23) - noise::perlin3(at, 23)) * s.rough_random * much; } }
        if s.rough_end != 0.0 { q += (x * (u(12) * 2.0 - 1.0) + y * (u(13) * 2.0 - 1.0)) * (s.rough_end * t.powf(s.rough_end_shape) * much); } *p = q;
    }
    let keep = if u(14) < s.length_threshold { 1.0 } else { s.length } * (1.0 - s.length_random * u(15)); if keep < 1.0 { let from = path.to_vec(); for (j, p) in path.iter_mut().enumerate() { let x = j as f32 * keep; let k = (x as usize).min(n - 2); *p = from[k].lerp(from[k + 1], x - k as f32); } }
}
/// The turn of something put on a hair: its Y axis along `dir`, as Blender lays instances.
pub fn lay(dir: Vec3) -> Mat3 { let q = Quat::from_rotation_arc(Vec3::X, dir.normalize_or(Vec3::X)); Mat3::from_quat(q * Quat::from_rotation_x(PI) * Quat::from_rotation_z(-PI / 2.0)) }
