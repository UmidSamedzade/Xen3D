//! What cloth, soft bodies and hair dynamics share: points joined by springs and hinges, stepped implicitly (Baraff and Witkin 1998), with contacts afterwards.
//! Time is counted in frames of the cloth clock, in which gravity of 9.81 is 0.00981; the caller scales.
use crate::contact::{Contacts, Surface};
use rayon::prelude::*;
use xen_core::glam::Vec3;

/// `pull` works against stretching, `push` against shortening; force a unit of length, and damping a unit of speed.
#[derive(Clone, Copy, Debug)]
pub struct Spring { pub a: u32, pub b: u32, pub rest: f32, pub pull: f32, pub push: f32, pub damp: f32, /// The greatest force; infinite: any.
    pub most: f32 }
/// Two triangles over the edge (v[0], v[1]) with the far corners v[2] and v[3]; torque a radian, and its damping.
#[derive(Clone, Copy, Debug)]
pub struct Hinge { pub v: [u32; 4], pub rest: f32, pub stiff: f32, pub damp: f32 }

/// What touches what, and what the last step leaves for the next.
#[derive(Clone, Debug, Default)]
pub struct Net { links: Vec<u32>, link: Vec<(u32, u32)>, hlinks: Vec<u32>, hlink: Vec<(u32, u8)>, last: Vec<Vec3>, held: Vec<Vec3>, contacts: Contacts }
#[derive(Clone, Debug, Default)]
pub struct Fabric {
    pub pos: Vec<Vec3>, pub vel: Vec<Vec3>, pub mass: Vec<f32>, pub springs: Vec<Spring>, pub hinges: Vec<Hinge>, pub tris: Vec<[u32; 3]>,
    /// Moved by the outside.
    pub fixed: Vec<bool>, /// Pull towards the target, a unit of length; empty: none.
    pub goal: Vec<f32>, pub goal_damp: f32, /// Drag a unit of speed on every point.
    pub drag: f32,
    /// Contacts among its own triangles: distance and friction.
    pub own: Option<(f32, f32)>, /// Points that own contacts leave out; empty: none.
    pub own_skip: Vec<bool>, pub skip: Vec<bool>, /// Distance kept from others beside their own thickness, friction, rounds.
    pub gap: f32, pub friction: f32, pub rounds: u32, /// The greatest change of speed a contact gives; infinite: any.
    pub impulse: f32,
    /// Made by `link`.
    pub net: Net,
}
const CHUNK: usize = 2048;
type Sym = [f32; 6];
fn mul(m: &Sym, v: Vec3) -> Vec3 { Vec3::new(m[0] * v.x + m[1] * v.y + m[2] * v.z, m[1] * v.x + m[3] * v.y + m[4] * v.z, m[2] * v.x + m[4] * v.y + m[5] * v.z) }
fn add(m: &mut Sym, o: &Sym) { for (a, b) in m.iter_mut().zip(o) { *a += b; } }
/// a * identity + b * d d'
fn sym(a: f32, b: f32, d: Vec3) -> Sym { let e = d * b; [a + e.x * d.x, e.x * d.y, e.x * d.z, a + e.y * d.y, e.y * d.z, a + e.z * d.z] }
fn invert(m: &Sym) -> Sym {
    let [a, b, c, d, e, f] = *m; let (x, y, z) = (d * f - e * e, c * e - b * f, b * e - c * d); let k = a * x + b * y + c * z; if k.abs() < 1e-30 { return [0.0; 6]; } let k = 1.0 / k; [x * k, y * k, z * k, (a * f - c * c) * k, (b * c - a * e) * k, (a * d - b * b) * k]
}
/// Summed in fixed pieces, so that the threads do not show in the result.
fn dot(a: &[Vec3], b: &[Vec3]) -> f64 { let s: Vec<f64> = a.par_chunks(CHUNK).zip(b.par_chunks(CHUNK)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.dot(*b) as f64).sum()).collect(); s.iter().sum() }
fn each<T: Send>(out: &mut [T], f: impl Fn(usize, &mut T) + Sync) { out.par_chunks_mut(CHUNK).enumerate().for_each(|(c, o)| for (i, o) in o.iter_mut().enumerate() { f(c * CHUNK + i, o); }); }
/// Which entries touch each point, in order.
fn incidence<T: Copy + Default>(n: usize, items: impl Iterator<Item = (u32, T)> + Clone) -> (Vec<u32>, Vec<T>) {
    let mut at = vec![0u32; n + 1]; for (v, _) in items.clone() { at[v as usize + 1] += 1; } for i in 0..n { at[i + 1] += at[i]; } let mut next = at.clone(); let mut o = vec![T::default(); at[n] as usize]; for (v, x) in items { let k = &mut next[v as usize]; o[*k as usize] = x; *k += 1; } (at, o)
}
/// The angle by which the two triangles are folded, and its change with each corner.
pub fn fold(p: [Vec3; 4]) -> Option<(f32, [Vec3; 4])> {
    let e = p[1] - p[0]; let l = e.length(); let (n1, n2) = (e.cross(p[2] - p[0]), (p[3] - p[0]).cross(e)); let (a, b) = (n1.length_squared(), n2.length_squared()); if l < 1e-12 || a < 1e-24 || b < 1e-24 { return None; } let (u, w) = (n1 / a, n2 / b);
    let angle = (n1.cross(n2).dot(e) / l).atan2(n1.dot(n2)); let (g2, g3) = (u * -l, w * -l); let (s, t) = ((p[2] - p[0]).dot(e) / (l * l), (p[3] - p[0]).dot(e) / (l * l));
    Some((angle, [-g2 * (1.0 - s) - g3 * (1.0 - t), -g2 * s - g3 * t, g2, g3]))
}

impl Fabric {
    /// After springs, hinges or the number of points changed.
    pub fn link(&mut self) {
        let n = self.pos.len(); let s = &self.springs; (self.net.links, self.net.link) = incidence(n, s.iter().enumerate().flat_map(|(i, s)| [(s.a, (s.b, i as u32)), (s.b, (s.a, i as u32))]));
        (self.net.hlinks, self.net.hlink) = incidence(n, self.hinges.iter().enumerate().flat_map(|(i, h)| (0..4).map(move |k| (h.v[k as usize], (i as u32, k as u8)))));
        self.net.last = vec![Vec3::ZERO; n]; self.net.held = vec![Vec3::ZERO; n]; self.vel.resize(n, Vec3::ZERO); self.fixed.resize(n, false); let own = self.own; self.net.contacts = Contacts::new(&self.tris, n, &self.pos, own.map(|o| o.0));
    }
    /// Contacts among the fabric's own triangles are looked for only where they were further apart at rest.
    pub fn rest_shape(&mut self, rest: &[Vec3]) { let own = self.own; self.net.contacts = Contacts::new(&self.tris, self.pos.len(), rest, own.map(|o| o.0)); }
    /// One step of length `h`. `target`: where fixed and drawn points are at its end. `forces`: from outside, for places and speeds. `solid`: what stands in the way, over this step.
    pub fn step(&mut self, h: f32, target: &[Vec3], forces: &mut dyn FnMut(&[Vec3], &[Vec3], &mut [Vec3]), solid: &[Surface]) {
        let n = self.pos.len(); if n == 0 || h <= 0.0 { return; } let hh = h * h; let mut f = vec![Vec3::ZERO; n]; forces(&self.pos, &self.vel, &mut f);
        let (pos, vel, springs) = (&self.pos, &self.vel, &self.springs);
        // Force at once and matrix of each spring; what would make the matrix indefinite is left out.
        let sp: Vec<(Vec3, Sym)> = springs.par_iter().with_min_len(1024).map(|s| {
            let (a, b) = (s.a as usize, s.b as usize); let d = pos[b] - pos[a]; let l = d.length(); if l < 1e-12 { return (Vec3::ZERO, sym(hh * s.pull + h * s.damp, 0.0, Vec3::ZERO)); } let u = d / l; let x = l - s.rest; let k = if x > 0.0 { s.pull } else { s.push };
            let slope = if k * x > s.most { 0.0 } else { k }; let force = (k * x).min(s.most); let side = if x > 0.0 { force / l } else { 0.0 }; let v = (vel[b] - vel[a]).dot(u);
            // At the end of the step: the springs as they will be, seen from here.
            (u * (force + s.damp * v + h * slope * v) + (vel[b] - vel[a] - u * v) * (h * side), sym(hh * side, hh * (slope - side) + h * s.damp, u))
        }).collect();
        let hi: Vec<([Vec3; 4], f32, f32)> = self.hinges.par_iter().with_min_len(512).map(|q| {
            let Some((a, g)) = fold(q.v.map(|v| pos[v as usize])) else { return ([Vec3::ZERO; 4], 0.0, 0.0) }; let mut x = a - q.rest; if x > std::f32::consts::PI { x -= std::f32::consts::TAU; } else if x < -std::f32::consts::PI { x += std::f32::consts::TAU; }
            let w: f32 = (0..4).map(|k| g[k].dot(vel[q.v[k] as usize])).sum(); (g, -(q.stiff * (x + h * w) + q.damp * w), hh * q.stiff + h * q.damp)
        }).collect();
        let (goal, fixed, mass, links, link, hlinks, hlink) = (&self.goal, &self.fixed, &self.mass, &self.net.links, &self.net.link, &self.net.hlinks, &self.net.hlink); let (gd, drag) = (self.goal_damp, self.drag);
        let own = |i: usize| -> f32 { let g = goal.get(i).copied().unwrap_or(0.0); mass[i] + h * drag + if g > 0.0 { hh * g + h * gd } else { 0.0 } };
        let mut rhs = vec![Vec3::ZERO; n]; each(&mut rhs, |i, r| {
            if fixed[i] { return; } let mut s = f[i] - vel[i] * drag; if let Some(&g) = goal.get(i) && g > 0.0 { s += (target[i] - pos[i]) * g - vel[i] * (gd + h * g); }
            for &(o, k) in &link[links[i] as usize..links[i + 1] as usize] { let _ = o; let q = springs[k as usize].a as usize == i; let e = sp[k as usize].0; s += if q { e } else { -e }; } for &(k, c) in &hlink[hlinks[i] as usize..hlinks[i + 1] as usize] { let q = &hi[k as usize]; s += q.0[c as usize] * q.1; } *r = s * h;
        });
        // The diagonal, inverted: the preconditioner.
        let mut inv = vec![[0f32; 6]; n]; each(&mut inv, |i, m| {
            if fixed[i] { return; } let mut d = sym(own(i), 0.0, Vec3::ZERO); for &(_, k) in &link[links[i] as usize..links[i + 1] as usize] { add(&mut d, &sp[k as usize].1); } for &(k, c) in &hlink[hlinks[i] as usize..hlinks[i + 1] as usize] { let q = &hi[k as usize]; add(&mut d, &sym(0.0, q.2, q.0[c as usize])); } *m = invert(&d);
        });
        let held = &self.net.held; let free = |i: usize, v: Vec3| if fixed[i] { Vec3::ZERO } else { v - held[i] * held[i].dot(v) };
        let mut turn = vec![0f32; hi.len()]; let hinges = &self.hinges;
        // y = matrix * x, and x . y with it: few and large parallel pieces, since every one costs a wait.
        let mut apply = |x: &[Vec3], y: &mut [Vec3]| -> f64 {
            turn.par_chunks_mut(CHUNK * 2).enumerate().for_each(|(c, t)| for (k, t) in t.iter_mut().enumerate() { let k = k + c * CHUNK * 2; let (g, _, s) = &hi[k]; let v = &hinges[k].v; *t = s * (0..4).map(|c| g[c].dot(x[v[c] as usize])).sum::<f32>(); });
            let turn = &turn; let s: Vec<f64> = y.par_chunks_mut(CHUNK).enumerate().map(|(c, o)| { let mut sum = 0.0; for (k, y) in o.iter_mut().enumerate() { let i = c * CHUNK + k; if fixed[i] { *y = Vec3::ZERO; continue; } let xi = x[i]; let mut s = xi * own(i); for &(o, k) in &link[links[i] as usize..links[i + 1] as usize] { s += mul(&sp[k as usize].1, xi - x[o as usize]); } for &(k, c) in &hlink[hlinks[i] as usize..hlinks[i + 1] as usize] { s += hi[k as usize].0[c as usize] * turn[k as usize]; } *y = free(i, s); sum += y.dot(xi) as f64; } sum }).collect(); s.iter().sum()
        };
        // Conjugate gradients from the last step's answer. What must move so (fixed points) is put in first.
        let mut dv = std::mem::take(&mut self.net.last); each(&mut dv, |i, d| *d = if fixed[i] { (target[i] - pos[i]) / h - vel[i] } else { free(i, *d) });
        let mut ax = vec![Vec3::ZERO; n]; apply(&dv, &mut ax); let mut r = rhs.clone(); each(&mut r, |i, r| *r = if fixed[i] { Vec3::ZERO } else { free(i, *r) - ax[i] });
        let mut z = vec![Vec3::ZERO; n]; each(&mut z, |i, z| *z = free(i, mul(&inv[i], r[i]))); let mut p = z.clone(); let mut rz = dot(&r, &z); each(&mut ax, |i, a| *a = free(i, mul(&inv[i], free(i, rhs[i])))); let stop = dot(&rhs, &ax).abs().max(1e-30) * 1e-6;
        for _ in 0..400 {
            if rz.is_nan() || rz <= stop { break; } let pa = apply(&p, &mut ax); if pa.is_nan() || pa <= 0.0 { break; } let a = (rz / pa) as f32;
            let next: Vec<f64> = dv.par_chunks_mut(CHUNK).zip(r.par_chunks_mut(CHUNK)).zip(z.par_chunks_mut(CHUNK)).enumerate().map(|(c, ((dv, r), z))| { let mut s = 0.0; for k in 0..dv.len() { let i = c * CHUNK + k; if fixed[i] { continue; } dv[k] += p[i] * a; r[k] -= ax[i] * a; z[k] = free(i, mul(&inv[i], r[k])); s += r[k].dot(z[k]) as f64; } s }).collect();
            let next: f64 = next.iter().sum(); let b = (next / rz) as f32; rz = next; each(&mut p, |i, p| *p = z[i] + *p * b);
        }
        // What presses a held point against its surface; without pressure it is let go.
        let press: Vec<f32> = if self.net.held.iter().any(|h| *h != Vec3::ZERO) { let keep = std::mem::replace(&mut self.net.held, vec![Vec3::ZERO; n]); let mut ax = vec![Vec3::ZERO; n]; let hi = &hi; let turn: Vec<f32> = hi.iter().zip(&self.hinges).map(|((g, _, s), q)| s * (0..4).map(|c| g[c].dot(dv[q.v[c] as usize])).sum::<f32>()).collect();
            each(&mut ax, |i, y| if keep[i] != Vec3::ZERO { let mut s = dv[i] * own(i) - rhs[i]; for &(o, k) in &link[links[i] as usize..links[i + 1] as usize] { s += mul(&sp[k as usize].1, dv[i] - dv[o as usize]); } for &(k, c) in &hlink[hlinks[i] as usize..hlinks[i + 1] as usize] { s += hi[k as usize].0[c as usize] * turn[k as usize]; } *y = s; });
            let p = (0..n).map(|i| keep[i].dot(ax[i]) / mass[i]).collect(); self.net.held = keep; p } else { vec![] };
        let start = &self.vel; let mut v = vec![Vec3::ZERO; n]; each(&mut v, |i, v| *v = start[i] + dv[i]);
        self.net.last = dv; let weight = |i: usize| if self.fixed[i] { 0.0 } else { 1.0 / self.mass[i] }; let w: Vec<f32> = (0..n).map(weight).collect();
        if !solid.is_empty() || self.own.is_some() { self.net.held = self.net.contacts.solve(h, &self.pos, &mut v, &w, &self.tris, solid, &press, crate::contact::Rules { own: self.own, own_skip: &self.own_skip, skip: &self.skip, gap: self.gap, friction: self.friction, rounds: self.rounds.max(1) * 4, most: self.impulse }); }
        for v in &mut v { if !v.is_finite() { *v = Vec3::ZERO; } } let fixed = &self.fixed; each(&mut self.pos, |i, p| if fixed[i] { *p = target[i]; } else { *p += v[i] * h; }); self.vel = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fold_knows_its_angle_and_slope() {
        let p = [Vec3::ZERO, Vec3::X, Vec3::new(0.3, 1.0, 0.0), Vec3::new(0.6, -0.8, 0.5)]; let (a, g) = fold(p).unwrap(); let flat = fold([p[0], p[1], p[2], Vec3::new(0.6, -0.8, 0.0)]).unwrap().0; assert!(flat.abs() < 1e-6); assert!((a.abs() - (0.5f32 / 0.8).atan()).abs() < 1e-5);
        for i in 0..4 { for k in 0..3 { let e = 1e-3; let mut q = p; q[i][k] += e; let mut r = p; r[i][k] -= e; let d = (fold(q).unwrap().0 - fold(r).unwrap().0) / (2.0 * e); assert!((d - g[i][k]).abs() < 2e-3, "corner {i} axis {k}: {d} not {}", g[i][k]); } }
    }
}
