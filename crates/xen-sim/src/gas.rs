//! Smoke and fire on a grid that covers only where there is some. Lengths are in metres, times in seconds.
use crate::{grid::*, noise, voxel::Motion};
use rayon::prelude::*;
use xen_core::glam::Vec3;

#[derive(Clone, Debug)]
pub struct Rules {
    /// How strongly density and heat rise, as shares of gravity.
    pub rise: f32, pub warmth: f32, pub gravity: Vec3, pub vorticity: f32, /// Frames until smoke is gone, and whether it goes by shares.
    pub dissolve: Option<(f32, bool)>, /// Fuel burnt in a second.
    pub burn: f32, pub smoke: f32, pub flame_vorticity: f32, pub ignition: f32, pub hottest: f32, pub smoke_color: Vec3, /// Which sides are closed: -x x -y y -z z.
    pub closed: [bool; 6], pub cfl: f32, pub least: u32, pub most: u32, pub adaptive: bool, pub margin: usize, pub threshold: f32,
    /// How many times finer the detail is, its strength, its size and its speed.
    pub fine: usize, pub detail: f32, pub detail_scale: f32, pub detail_speed: f32, pub guide: Option<Guide>,
}
/// A flow to follow: speed in metres a second and how much it counts, by cell of the whole domain. A larger `lag` follows less closely; swirls smaller than `blur` cells are left alone.
#[derive(Clone, Debug)]
pub struct Guide { pub want: Vec<[f32; 4]>, pub lag: f32, pub blur: usize }
/// What pours in, by cell of the whole domain (without ghosts): shares 0 to 1.
#[derive(Clone, Debug)]
pub struct Source { pub mask: Vec<f32>, pub density: f32, pub heat: f32, pub fuel: f32, pub color: Vec3, /// Taken as it is, not only where there is less.
    pub add: bool, pub drain: bool, pub velocity: Option<Motion>, pub once: bool }
#[derive(Clone, Debug, Default)]
pub struct Wall { /// Below nought inside the wall, in cells.
    pub distance: Vec<f32>, pub velocity: Vec<Vec3> }
#[derive(Default)]
pub struct Gas {
    /// Cells of the whole domain; the window the arrays cover, in those cells; the arrays' size with ghosts.
    pub whole: [usize; 3], pub from: [usize; 3], pub d: Dims, pub dx: f32, pub u: Flow, pub density: Vec<f32>, pub heat: Vec<f32>, pub fuel: Vec<f32>, pub react: Vec<f32>, pub flame: Vec<f32>, pub color: [Vec<f32>; 3], pub fire: bool, pub colored: bool, kind: Vec<u8>, solve: Pressure, fine: Vec<f32>, fine_flame: Vec<f32>, fine_d: Dims, time: f32, poured: bool,
}
impl Gas {
    pub fn new(whole: [usize; 3], dx: f32) -> Self { let mut g = Self { whole, dx, ..Default::default() }; g.window([0; 3], [0; 3], 1); g }
    fn window(&mut self, from: [usize; 3], n: [usize; 3], k: usize) {
        let d = Dims(n.map(|n| n + 2)); if d == self.d && from == self.from && !self.density.is_empty() { return; } let (old, was) = (self.d, self.from); let shift: [i64; 3] = std::array::from_fn(|a| from[a] as i64 - was[a] as i64);
        let take = |a: &Vec<f32>, old: Dims, d: Dims, k: i64| { let mut o = vec![0.0; d.len()]; if a.is_empty() || old.is_empty() { return o; } o.par_chunks_mut(d.slab()).enumerate().for_each(|(z, o)| for y in 0..d.0[1] { for x in 0..d.0[0] { let p = [x as i64 + shift[0] * k, y as i64 + shift[1] * k, z as i64 + shift[2] * k]; if (0..3).all(|i| p[i] >= 0 && p[i] < old.0[i] as i64) { o[y * d.0[0] + x] = a[old.at(p[0] as usize, p[1] as usize, p[2] as usize)]; } } }); o };
        for a in 0..3 { self.u.0[a] = take(&self.u.0[a], old, d, 1); } for a in [&mut self.density, &mut self.heat, &mut self.fuel, &mut self.react, &mut self.flame] { *a = take(a, old, d, 1); } for a in &mut self.color { *a = take(a, old, d, 1); }
        if k > 1 { let f = Dims(n.map(|n| n * k + 2)); let of = self.fine_d; self.fine = take(&self.fine, of, f, k as i64); self.fine_flame = take(&self.fine_flame, of, f, k as i64); self.fine_d = f; } self.d = d; self.from = from; self.solve = Pressure::default();
    }
    /// The part of the domain that has gas in it or gets some.
    fn busy(&self, r: &Rules, sources: &[Source]) -> Option<Span> {
        let mut s: Option<Span> = None; let mut add = |n: Span| s = Some(match s { Some(s) => s.join(n), None => n }); let w = Dims(self.whole); for x in sources { if x.drain { continue; } let neg: Vec<f32> = x.mask.par_iter().map(|v| -v).collect(); if let Some(n) = crate::voxel::below(w, &neg, 0.0) { add(n); } }
        if !self.density.is_empty() { let low: Vec<f32> = (0..self.d.len()).into_par_iter().map(|i| -(self.density[i].max(self.fuel[i]).max(self.react[i]).max(self.heat[i].abs() * 0.1))).collect(); if let Some(n) = crate::voxel::below(self.d, &low, -r.threshold) { let n = Span { lo: std::array::from_fn(|a| (n.lo[a].max(1) + self.from[a]) - 1), hi: std::array::from_fn(|a| (n.hi[a] + self.from[a]).saturating_sub(1).min(self.whole[a])) }; add(n); } } s
    }
    /// A frame of `dt` seconds. `push` gives newtons a kilogram at a place in cells of the domain.
    pub fn step(&mut self, dt: f32, r: &Rules, sources: &[Source], wall: Option<&Wall>, push: Option<&(dyn Fn(Vec3, Vec3) -> Vec3 + Sync)>) {
        let k = r.fine.max(1); let all = Span { lo: [0; 3], hi: self.whole }; let fastest = self.u.fastest(); let steps = if r.cfl > 0.0 { ((fastest * dt / r.cfl).ceil() as u32).clamp(r.least.max(1), r.most.max(r.least).max(1)) } else { r.least.max(1) }; let dt = dt / steps as f32;
        for n in 0..steps {
            let b = if r.adaptive { self.busy(r, sources) } else { Some(all) }; let Some(b) = b else { self.window([0; 3], [0; 3], k); return; }; let grow = r.margin + (self.u.fastest() * dt).ceil().min(16.0) as usize; let b = if r.adaptive { let g = grow.max(2); Span { lo: b.lo.map(|x| x.saturating_sub(g) / 4 * 4), hi: std::array::from_fn(|a| ((b.hi[a] + g).div_ceil(4) * 4).min(self.whole[a])) } } else { b };
            self.window(b.lo, std::array::from_fn(|a| b.hi[a] - b.lo[a]), k); if self.d.0.iter().any(|n| *n < 3) { return; } self.one(dt, 1.0 / steps as f32, r, sources, wall, push, n == 0);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn one(&mut self, dt: f32, share: f32, r: &Rules, sources: &[Source], wall: Option<&Wall>, push: Option<&(dyn Fn(Vec3, Vec3) -> Vec3 + Sync)>, first: bool) {
        let d = self.d; let from = self.from; let whole = Dims(self.whole); let inner = Span::inner(d); let s = d.step(); let to = move |x: usize, y: usize, z: usize| whole.at(x - 1 + from[0], y - 1 + from[1], z - 1 + from[2]);
        // Walls: the sides of the domain where the window touches them, and things inside.
        let mut kind = vec![OPEN; d.len()]; let (n, w) = (d.0, self.whole); let closed = r.closed; kind.par_chunks_mut(d.slab()).enumerate().for_each(|(z, k)| for y in 0..n[1] { for x in 0..n[0] { let p = [x, y, z]; let mut c = FLUID; for a in 0..3 { if p[a] == 0 { c = if from[a] == 0 && closed[a * 2] { SOLID } else if c == SOLID { SOLID } else { OPEN }; } else if p[a] == n[a] - 1 { c = if from[a] + n[a] - 2 == w[a] && closed[a * 2 + 1] { SOLID } else if c == SOLID { SOLID } else { OPEN }; } } if c == FLUID && (0..3).any(|a| w[a] > 4 && (p[a] == 1 && from[a] == 0 && closed[a * 2] || p[a] == n[a] - 2 && from[a] + n[a] - 2 == w[a] && closed[a * 2 + 1])) { c = SOLID; } if c == FLUID && wall.is_some_and(|b| b.distance[to(x, y, z)] < 0.0) { c = SOLID; } k[y * n[0] + x] = c; } });
        // Everything is carried along.
        let u = self.u.clone(); if r.fine > 1 { self.finer(dt, r, &u, &kind); } for a in [&mut self.density, &mut self.heat] { *a = advect(d, inner, &u, a, CENTRE, dt, true); } if self.fire { for a in [&mut self.fuel, &mut self.react, &mut self.flame] { *a = advect(d, inner, &u, a, CENTRE, dt, true); } } if self.colored { for a in &mut self.color { *a = advect(d, inner, &u, a, CENTRE, dt, true); } } for a in 0..3 { self.u.0[a] = advect(d, inner, &u, &u.0[a], FACE[a], dt, true); }
        // What comes in.
        for src in sources { if src.once && (self.poured || !first) { continue; } let m = &src.mask; let set = |a: &mut [f32], v: f32, scale: Option<&[f32]>| each(d, inner, a, |i, x, y, z, o| { let k = m[to(x, y, z)]; if k > 0.0 { let v = v * k; if src.drain { *o *= 1.0 - k; } else if src.add { *o += v; } else if scale.is_some_and(|s| s[i] < 1e-6) || v > *o { *o = v; } } });
            if src.fuel > 0.0 || src.drain { if self.fire || src.fuel > 0.0 { self.fire = true; let before = self.fuel.clone(); set(&mut self.fuel, src.fuel, None); let f = &self.fuel; each(d, inner, &mut self.react, |i, x, y, z, o| if m[to(x, y, z)] > 0.0 { if src.drain { *o = 0.0; } else if f[i] > before[i] { *o = 1.0; } }); } }
            if self.colored || src.color != Vec3::ONE * 0.7 { if !self.colored { self.colored = true; for c in &mut self.color { c.copy_from_slice(&self.density); c.par_iter_mut().for_each(|c| *c *= 0.7); } } let den = &self.density; for (a, c) in self.color.iter_mut().enumerate() { each(d, inner, c, |i, x, y, z, o| { let k = m[to(x, y, z)] * src.density; if k > den[i] && !src.drain { *o = k * src.color[a]; } }); } }
            set(&mut self.density, src.density, None); if src.heat != 0.0 || src.drain { let h = src.heat; each(d, inner, &mut self.heat, |_, x, y, z, o| if m[to(x, y, z)] > 0.0 { *o = if src.drain { 0.0 } else if h < 0.0 { o.min(h) } else { o.max(h) }; }); }
            if let Some(v) = &src.velocity { for a in 0..3 { let dx = self.dx; let off = FACE[a]; let fr = Vec3::new(from[0] as f32, from[1] as f32, from[2] as f32) - 1.0; each(d, inner, &mut self.u.0[a], |_, x, y, z, o| { let low = [x - (a == 0) as usize, y - (a == 1) as usize, z - (a == 2) as usize]; if m[to(x, y, z)] > 0.0 || low[a] > 0 && m[to(low[0], low[1], low[2])] > 0.0 { *o = v.at(whole, Vec3::new(x as f32, y as f32, z as f32) + off + fr)[a] / dx; } }); } }
            if r.fine > 1 { let k = r.fine; let fd = self.fine_d; let den = src.density; let win = Span::inner(fd); let seed = (self.time * 1000.0) as u32; each(fd, win, &mut self.fine, |_, x, y, z, o| { let q = m[to((x - 1) / k + 1, (y - 1) / k + 1, (z - 1) / k + 1)]; if q > 0.0 { if src.drain { *o *= 1.0 - q; } else { let v = den * q * (1.0 + 0.5 * noise::perlin(Vec3::new(x as f32, y as f32, z as f32) * 0.31, seed)); if v > *o { *o = v; } } } }); }
        }
        self.poured |= first;
        // Fire: fuel burns down, and what is left of it says how hot and bright it is.
        if self.fire { let (burn, smoke) = (r.burn, r.smoke); let was = self.fuel.clone(); self.fuel.par_iter_mut().for_each(|f| *f = (*f - burn * dt).max(0.0)); let f = &self.fuel; let mut grown = vec![0.0; d.len()]; each(d, inner, &mut grown, |i, _, _, _, o| if was[i] > 1e-7 { *o = was[i] - f[i]; });
            each(d, inner, &mut self.react, |i, _, _, _, o| if was[i] > 1e-7 { *o *= f[i] / was[i]; } else { *o = 0.0; }); let q = &self.react; each(d, inner, &mut self.flame, |i, _, _, _, o| *o = if q[i] > 0.0 { q[i].sqrt() } else { 0.0 }); let fl = &self.flame; let (lo, hi) = (r.ignition, r.hottest); each(d, inner, &mut self.heat, |i, _, _, _, o| if fl[i] > 0.0 { *o = (1.0 - fl[i]) * lo + fl[i] * hi; });
            each(d, inner, &mut self.density, |i, _, _, _, o| if grown[i] > 0.0 { *o = (*o + grown[i] * smoke * 0.08).min(1.0f32.max(*o)); }); if self.colored { for (a, c) in self.color.iter_mut().enumerate() { let v = r.smoke_color[a]; each(d, inner, c, |i, _, _, _, o| *o += grown[i] * smoke * 0.08 * v); } } }
        if let Some((life, log)) = r.dissolve { let f = share / life.max(1e-3); let k = if log { 1.0 - f.min(1.0) } else { 1.0 }; let gone = |a: &mut Vec<f32>, by: Option<&[f32]>| a.par_iter_mut().enumerate().for_each(|(i, v)| *v = match by { Some(b) => *v * b[i], None => if log { *v * k } else { (*v - f).max(0.0) } }); let share: Vec<f32> = self.density.par_iter().map(|v| if *v <= 0.0 { 0.0 } else if log { k } else { (v - f).max(0.0) / v }).collect(); if self.colored { for c in &mut self.color { gone(c, Some(&share)); } } gone(&mut self.density, None); if log { self.heat.par_iter_mut().for_each(|h| *h *= k); } else { self.heat.par_iter_mut().for_each(|h| *h = h.signum() * (h.abs() - f).max(0.0)); } if r.fine > 1 { gone(&mut self.fine, None); } }
        // What pushes it.
        let g = r.gravity / self.dx; let (den, heat) = (&self.density, &self.heat); let (al, be) = (r.rise, r.warmth); for a in 0..3 { if g[a] == 0.0 { continue; } let c = -g[a] * dt; each(d, inner, &mut self.u.0[a], |i, _, _, _, o| { let j = i - s[a]; if kind[i] == FLUID && kind[j] == FLUID { *o += c * (al * (den[i] + den[j]) + be * (heat[i] + heat[j])) * 0.5; } }); }
        if r.vorticity > 0.0 || (self.fire && r.flame_vorticity > 0.0) { self.whirl(share, r, &kind); }
        if let Some(f) = push { let dx = self.dx; let old = self.u.clone(); let fr = Vec3::new(from[0] as f32, from[1] as f32, from[2] as f32) - 1.0; let den = &self.density; for a in 0..3 { let off = FACE[a]; each(d, inner, &mut self.u.0[a], |i, x, y, z, o| if kind[i] == FLUID && (den[i] > 1e-4 || den[i - s[a]] > 1e-4) { let p = Vec3::new(x as f32, y as f32, z as f32) + off; *o += f(p + fr, old.at(d, p) * dx)[a] * dt / dx; }); } }
        if let Some(g) = &r.guide { let dx = self.dx; for a in 0..3 { let mut off = vec![0.0; d.len()]; let mut on = vec![0.0; d.len()]; each(d, inner, &mut on, |_, x, y, z, o| *o = g.want[to(x, y, z)][3]); let u = &self.u.0[a]; each(d, inner, &mut off, |i, x, y, z, o| { let w = g.want[to(x, y, z)]; if w[3] > 0.0 { *o = w[a] / dx - u[i]; } }); blur(d, &mut off, g.blur); blur(d, &mut on, g.blur); let k = 1.0 / (1.0 + g.lag); each(d, inner, &mut self.u.0[a], |i, _, _, _, o| if on[i] > 1e-3 { *o += off[i] / on[i] * k * on[i].min(1.0); }); } }
        // Walls hold their speed, and what is inside them is nought.
        for a in 0..3 { let dx = self.dx; each(d, Span { lo: [1; 3], hi: d.0 }, &mut self.u.0[a], |i, x, y, z, o| if kind[i] == SOLID || kind[i - s[a]] == SOLID { *o = 0.0; if let Some(w) = wall { let cell = |x: usize, y: usize, z: usize| (x >= 1 && y >= 1 && z >= 1 && x < n[0] - 1 && y < n[1] - 1 && z < n[2] - 1).then(|| w.velocity.get(to(x, y, z)).copied().unwrap_or(Vec3::ZERO)); let q = if kind[i] == SOLID { cell(x, y, z) } else { cell(x - (a == 0) as usize, y - (a == 1) as usize, z - (a == 2) as usize) }; if let Some(q) = q { *o = q[a] / dx; } } }); }
        self.solve.project(d, &kind, &mut self.u, None, None, 1e-3); for a in 0..3 { let k = &kind; let v = self.u.0[a].clone(); each(d, inner, &mut self.u.0[a], |i, _, _, _, o| if k[i] == OPEN { *o = v[i]; }); edge(d, &mut self.u.0[a]); }
        for a in [&mut self.density, &mut self.heat, &mut self.fuel, &mut self.react, &mut self.flame] { each(d, inner, a, |i, _, _, _, o| if kind[i] == SOLID { *o = 0.0; }); } self.kind = kind; self.time += dt;
    }
    /// Gives back the small swirls that the grid wears away (Fedkiw, Stam, Jensen 2001); as strong a frame, whatever the time step, as Blender has it.
    fn whirl(&mut self, share: f32, r: &Rules, kind: &[u8]) {
        let d = self.d; let s = d.step(); let inner = Span::inner(d); let c: Vec<Vec3> = (0..d.len()).into_par_iter().map(|i| self.u.centre(d, i)).collect(); let mut w = vec![Vec3::ZERO; d.len()]; each(d, inner, &mut w, |i, _, _, _, o| { let g = |a: usize| (c[i + s[a]] - c[i - s[a]]) * 0.5; let (x, y, z) = (g(0), g(1), g(2)); *o = Vec3::new(y.z - z.y, z.x - x.z, x.y - y.x); });
        let m: Vec<f32> = w.par_iter().map(|w| w.length()).collect(); let mut f = vec![Vec3::ZERO; d.len()]; let (fl, v, fv) = (&self.flame, r.vorticity, if self.fire { r.flame_vorticity } else { 0.0 }); each(d, inner, &mut f, |i, _, _, _, o| { let n = Vec3::new(m[i + s[0]] - m[i - s[0]], m[i + s[1]] - m[i - s[1]], m[i + s[2]] - m[i - s[2]]).normalize_or_zero(); *o = n.cross(w[i]) * (v + fv * fl[i]); });
        for a in 0..3 { each(d, inner, &mut self.u.0[a], |i, _, _, _, o| { let j = i - s[a]; if kind[i] == FLUID && kind[j] == FLUID { *o += (f[i][a] + f[j][a]) * 0.5 * share; } }); }
    }
    /// The finer copy: carried by the same flow and by noise that is as strong as the flow is swirling.
    fn finer(&mut self, dt: f32, r: &Rules, u: &Flow, kind: &[u8]) {
        let (d, fd, k) = (self.d, self.fine_d, r.fine); let s = d.step(); let kf = k as f32; let curl: Vec<f32> = { let mut o = vec![0.0; d.len()]; each(d, Span::inner(d), &mut o, |i, _, _, _, o| { let g = |a: usize, b: usize| (u.0[a][i + s[b]] - u.0[a][i - s[b]]) * 0.5; *o = Vec3::new(g(2, 1) - g(1, 2), g(0, 2) - g(2, 0), g(1, 0) - g(0, 1)).length(); }); o }; let t = self.time * r.detail_speed; let z = r.detail_scale.max(0.1); let fr = Vec3::new(self.from[0] as f32, self.from[1] as f32, self.from[2] as f32);
        let speed = |p: Vec3| { let q = (p - 1.0) / kf + 1.0; let v = u.at(d, q) * kf; let e = sample(d, &curl, q, CENTRE); if e < 1e-3 || r.detail == 0.0 { return v; } let n = (q + fr) / z + Vec3::new(0.0, 0.0, t); let h = 0.2; let pot = |o: Vec3| noise::perlin3(n + o, 77) + noise::perlin3((n + o) * 2.03, 78) * 0.4; let (x, y, w) = ((pot(Vec3::X * h) - pot(-Vec3::X * h)) / (2.0 * h), (pot(Vec3::Y * h) - pot(-Vec3::Y * h)) / (2.0 * h), (pot(Vec3::Z * h) - pot(-Vec3::Z * h)) / (2.0 * h)); v + Vec3::new(y.z - w.y, w.x - x.z, x.y - y.x) * (e * r.detail * kf * 0.5) };
        let coarse = &self.density; for a in [&mut self.fine, &mut self.fine_flame] { if a.par_iter().all(|v| *v == 0.0) { continue; } let old = std::mem::take(a); let mut new = vec![0.0; fd.len()]; each(fd, Span::inner(fd), &mut new, |i, x, y, z, o| { let q = [(x - 1) / k + 1, (y - 1) / k + 1, (z - 1) / k + 1]; let c = d.at(q[0], q[1], q[2]); if kind[c] == SOLID { return; } if old[i] <= 0.0 && coarse[c] <= 1e-5 && s.iter().all(|s| coarse[c - s] <= 1e-5 && coarse[c + s] <= 1e-5) { return; } let p = Vec3::new(x as f32, y as f32, z as f32) + 0.5; let m = p - speed(p) * (dt * 0.5); let b = p - speed(m) * dt; *o = sample(fd, &old, b, CENTRE); }); *a = new; }
    }
    /// A field for whoever draws: without ghosts, cropped to the window. The finer copy where there is one.
    pub fn field(&self, name: &str) -> Option<([usize; 3], usize, Vec<f32>)> {
        let fine = self.fine_d.len() > 0 && matches!(name, "density") && !self.fine.is_empty(); let (d, a, k) = if fine { (self.fine_d, &self.fine, (self.fine_d.0[0] - 2) / (self.d.0[0] - 2).max(1)) } else { (self.d, match name { "density" => &self.density, "heat" | "temperature" => &self.heat, "flame" if self.fire => &self.flame, "fuel" if self.fire => &self.fuel, "react" if self.fire => &self.react, _ => return None }, 1) }; if d.0.iter().any(|n| *n < 3) { return Some(([0; 3], k, vec![])); }
        let n = d.0.map(|n| n - 2); let mut o = vec![0.0; n[0] * n[1] * n[2]]; o.par_chunks_mut(n[0] * n[1]).enumerate().for_each(|(z, o)| for y in 0..n[1] { o[y * n[0]..(y + 1) * n[0]].copy_from_slice(&a[d.at(1, y + 1, z + 1)..][..n[0]]); }); Some((n, k, o))
    }
    /// Speed at the cells' centres in metres a second, and colour, three values a cell.
    pub fn vectors(&self, color: bool) -> ([usize; 3], Vec<f32>) { let d = self.d; if d.0.iter().any(|n| *n < 3) { return ([0; 3], vec![]); } let n = d.0.map(|n| n - 2); (n, (0..n[0] * n[1] * n[2]).into_par_iter().flat_map_iter(|i| { let c = d.at(i % n[0] + 1, i / n[0] % n[1] + 1, i / (n[0] * n[1]) + 1); if color { let a = self.density[c].max(1e-6); [self.color[0][c] / a, self.color[1][c] / a, self.color[2][c] / a] } else { (self.u.centre(d, c) * self.dx).to_array() } }).collect()) }
}
/// The mean over a box of 2n+1 cells, by axis.
fn blur(d: Dims, a: &mut Vec<f32>, n: usize) { for s in 0..3 { let step = d.step()[s]; let old = a.clone(); let len = d.0[s]; let n = n.min(len / 2); a.par_iter_mut().enumerate().for_each(|(i, o)| { let p = i / step % len; let (lo, hi) = (p.saturating_sub(n), (p + n).min(len - 1)); let base = i - p * step; *o = (lo..=hi).map(|q| old[base + q * step]).sum::<f32>() / (2 * n + 1) as f32; }); } }
/// The outermost layer takes over from the one inside.
fn edge(d: Dims, a: &mut [f32]) { let n = d.0; let c = |v: usize, n: usize| v.clamp(1, n - 2); for z in 0..n[2] { for y in 0..n[1] { let whole = z == 0 || z == n[2] - 1 || y == 0 || y == n[1] - 1; let mut x = 0; while x < n[0] { if x == 0 || x == n[0] - 1 || whole { let i = d.at(x, y, z); let j = d.at(c(x, n[0]), c(y, n[1]), c(z, n[2])); if a[i] == 0.0 { a[i] = a[j]; } x += 1; } else { x = n[0] - 1; } } } } }
