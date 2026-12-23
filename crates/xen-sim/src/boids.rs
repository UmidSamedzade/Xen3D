//! Flocks after Craig Reynolds' published rules: each rule asks for a velocity, the first that asks loudly enough is heard.
use crate::{near::Near, noise, particles::{Rules, World}};
use rayon::prelude::*;
use xen_core::glam::Vec3;
#[derive(Clone, Debug)]
pub enum Rule { /// Towards a place; `predict`: where it will be. 
    Goal { at: Vec3, vel: Vec3, predict: bool, fear: bool, factor: f32 }, AvoidHit { look: f32 }, Separate, Flock, Follow { at: Option<(Vec3, Vec3)>, distance: f32, line: bool, queue: usize }, Speed { wander: f32, level: f32, speed: f32 }, Fight { distance: f32, flee: f32 } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judge { Fuzzy, Random, Average }
#[derive(Clone, Debug)]
pub struct Mind { pub rules: Vec<Rule>, pub judge: Judge, pub fuzzy: f32, pub speed: f32, pub speed_min: f32, /// Shares of the top speed and of half a turn, a second.
    pub acc: f32, pub turn: f32, pub space: f32, pub land: bool, pub height: f32 }
impl Mind {
    /// Holds a boid to its speeds and to how quickly it can turn.
    pub fn rein(&self, v: &mut Vec3, to: &mut Vec3, from: Vec3, dt: f32) {
        let s = v.length(); let c = s.clamp(self.speed_min, self.speed.max(self.speed_min)); if s > 1e-9 && c != s { *v *= c / s; } let step = *to - from; let l = step.length(); let most = self.speed * dt; if l > most && l > 0.0 { *to = from + step * (most / l); }
    }
}
pub fn think(m: &Mind, r: &Rules, pos: &[Vec3], vel: &[Vec3], live: &[bool], w: &World, time: f32, acc: &mut [Vec3]) {
    let size = r.size.max(1e-4); let see = (m.space * size * 2.0).max(size * 2.0); let flock = see * 5.0; let near = Near::new(pos, |i| live[i], flock); let top = m.speed.max(1e-6);
    acc.par_iter_mut().enumerate().with_min_len(64).for_each(|(i, out)| {
        if !live[i] { return; } let (p, v) = (pos[i], vel[i]); let mut wish: Vec<(Vec3, f32)> = Vec::with_capacity(m.rules.len());
        for rule in &m.rules {
            let one = match rule {
                Rule::Goal { at, vel, predict, fear, factor } => { let d = *at - p; let far = d.length(); let aim = if *predict { d + *vel * (far / top) } else { d }; let a = aim.normalize_or_zero(); if *fear { (-a * top, (factor / (1.0 + far)).min(1.0)) } else { (a * top * (far / (top * 0.5)).min(1.0), 1.0) } }
                Rule::AvoidHit { look } => { let to = p + v * *look; let hit = w.solids.iter().filter_map(|(s, _)| s.strike(p, to, size)).min_by(|a, b| a.0.total_cmp(&b.0)); match hit { Some((t, _, n, _)) => { let n = if n.dot(v) > 0.0 { -n } else { n }; ((v - n * v.dot(n) * 2.0).normalize_or(n) * top, 1.0 - t) } None => (Vec3::ZERO, 0.0) } }
                Rule::Separate => { let mut a = Vec3::ZERO; let mut most = 0f32; near.each(p, see, |j, q, d2| if j != i { let d = d2.sqrt(); let x = 1.0 - d / see; most = most.max(x); a += if d > 1e-9 { (p - q) / d } else { noise::sphere(r.seed, i as u64, 50) } * x; }); (a.normalize_or_zero() * top, most) }
                Rule::Flock => { let (mut c, mut h, mut n) = (Vec3::ZERO, Vec3::ZERO, 0.0f32); near.each(p, flock, |j, q, _| if j != i && n < 32.0 { c += q; h += vel[j]; n += 1.0; }); if n == 0.0 { (Vec3::ZERO, 0.0) } else { let to = c / n - p; (h / n + to.normalize_or_zero() * top * (to.length() / flock), 0.5) } }
                Rule::Follow { at, distance, line, queue } => { let lead = if *line && i % queue.max(&1) != 0 { let j = i - 1; live[j].then(|| (pos[j], vel[j])) } else if at.is_some() { *at } else if i != 0 { live[0].then(|| (pos[0], vel[0])) } else { None }; match lead { Some((q, u)) => { let to = q - u.normalize_or_zero() * *distance - p; (u + to / 0.5, 0.8) } None => (Vec3::ZERO, 0.0) } }
                Rule::Speed { wander, level, speed } => { let d = v.normalize_or(noise::sphere(r.seed, i as u64, 51)); let x = noise::perlin3(Vec3::new(i as f32 * 7.31, time * 0.05, 0.5), r.seed as u32) * 2.0 * *wander; let mut d = (d + x).normalize_or(d); d.z *= 1.0 - level; (d.normalize_or_zero() * top * *speed, 0.4) }
                Rule::Fight { .. } => (Vec3::ZERO, 0.0),
            }; wish.push(one);
        }
        let want = match m.judge { Judge::Fuzzy => wish.iter().find(|x| x.1 > m.fuzzy).or_else(|| wish.iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 > 0.0)).map(|x| x.0), Judge::Random => (!wish.is_empty()).then(|| wish[(noise::unit(r.seed, i as u64, 60) * wish.len() as f32) as usize % wish.len()].0), Judge::Average => (!wish.is_empty()).then(|| wish.iter().map(|x| x.0).sum::<Vec3>() / wish.len() as f32) };
        // What carries a flier also holds it against gravity.
        *out = if m.land { Vec3::ZERO } else { -w.gravity }; let Some(mut want) = want else { return }; if m.land { want.z = 0.0; } let a = (want - v) / 0.1; let most = m.acc.max(1e-3) * top * 10.0; *out += if a.length() > most { a.normalize() * most } else { a };
    });
}
