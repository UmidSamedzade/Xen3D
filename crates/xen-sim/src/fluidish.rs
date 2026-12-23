//! Particle fluids by double density relaxation with springs (Clavet, Beaudoin, Poulin: Particle-based viscoelastic fluid simulation, 2005).
use crate::{near::Near, particles::Rules};
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::glam::Vec3;
#[derive(Clone, Copy, Debug)]
pub struct Liquid { pub radius: f32, pub rest: f32, pub stiffness: f32, pub repulsion: f32, pub viscosity: f32, pub thick: f32, pub buoyancy: f32, /// Strength of springs between neighbours, their length as a share of the radius, how far they stretch before they give, and how fast they do.
    pub spring: f32, pub length: f32, pub give: f32, pub plastic: f32 }
/// Springs between neighbours: pair to length.
pub type Springs = HashMap<(u32, u32), f32>;
#[allow(clippy::too_many_arguments)]
pub fn press(l: &Liquid, r: &Rules, pos: &[Vec3], vel: &[Vec3], live: &[bool], dt: f32, springs: &mut Springs, acc: &mut [Vec3]) {
    let h = l.radius.max(1e-5); let near = Near::new(pos, |i| live[i], h); let mass = r.mass.max(1e-6);
    let dens: Vec<(f32, f32)> = (0..pos.len()).into_par_iter().with_min_len(128).map(|i| { if !live[i] { return (0.0, 0.0); } let (mut a, mut b) = (0.0, 0.0); near.each(pos[i], h, |j, _, d2| if j != i { let q = 1.0 - d2.sqrt() / h; a += q * q; b += q * q * q; }); (a, b) }).collect();
    acc.par_iter_mut().enumerate().with_min_len(128).for_each(|(i, out)| {
        if !live[i] { return; } let press = l.stiffness * (dens[i].0 - l.rest); let close = l.repulsion * dens[i].1; let mut f = Vec3::ZERO;
        near.each(pos[i], h, |j, x, d2| { if j == i { return; } let d = d2.sqrt(); let q = 1.0 - d / h; let way = if d > 1e-9 { (pos[i] - x) / d } else { crate::noise::sphere(r.seed, (i.min(j)) as u64, 70) * if i < j { 1.0 } else { -1.0 } };
            let both = press + l.stiffness * (dens[j].0 - l.rest); let bc = close + l.repulsion * dens[j].1; f += way * (both * q + bc * q * q) * 0.5; let u = (vel[j] - vel[i]).dot(way); if u > 0.0 { return f += way * (q * (l.thick * u + l.viscosity * u * u)).min(u / dt.max(1e-6) * 0.25); } f += way * (q * (l.thick * u - l.viscosity * u * u)).max(u / dt.max(1e-6) * 0.25); });
        if l.buoyancy != 0.0 { f.z += l.buoyancy * (dens[i].0 - l.rest).max(0.0); } *out = f / mass;
    });
    if l.spring > 0.0 {
        let mut want: Vec<(u32, u32, f32)> = (0..pos.len()).into_par_iter().filter(|i| live[*i]).flat_map_iter(|i| { let mut v = vec![]; near.each(pos[i], h, |j, _, d2| if j > i { v.push((i as u32, j as u32, d2.sqrt())); }); v }).collect(); want.par_sort_unstable_by_key(|x| (x.0, x.1)); let mut next = Springs::with_capacity(want.len());
        for (i, j, d) in want { let mut len = springs.get(&(i, j)).copied().unwrap_or(l.length * h); let t = l.give * len; if d > len + t { len += dt * l.plastic * (d - len - t); } else if d < len - t { len -= dt * l.plastic * (len - t - d); } if len > h { continue; } next.insert((i, j), len); let way = (pos[j as usize] - pos[i as usize]).normalize_or_zero(); let f = way * (l.spring * (1.0 - len / h) * (d - len)) / mass; acc[i as usize] += f; acc[j as usize] -= f; } *springs = next;
    }
}
