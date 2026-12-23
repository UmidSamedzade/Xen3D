//! Staggered grids for gas and liquid, and the pressure that keeps what is in them from being squeezed: conjugate gradients with a multigrid V-cycle before every step (after McAdams, Sifakis, Teran 2010).
//! Every grid has one layer of ghost cells around it. `u[i]` is the speed through the face between cell i and the one before it along that axis.
use rayon::prelude::*;
use xen_core::glam::Vec3;

pub const FLUID: u8 = 0;
/// Nothing flows in or out.
pub const SOLID: u8 = 1;
/// Pressure is nought.
pub const OPEN: u8 = 2;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Dims(pub [usize; 3]);
impl Dims {
    pub fn len(&self) -> usize { self.0[0] * self.0[1] * self.0[2] }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn slab(&self) -> usize { self.0[0] * self.0[1] }
    pub fn at(&self, x: usize, y: usize, z: usize) -> usize { (z * self.0[1] + y) * self.0[0] + x }
    pub fn step(&self) -> [usize; 3] { [1, self.0[0], self.0[0] * self.0[1]] }
}
/// Which cells a loop goes over: from..to by axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span { pub lo: [usize; 3], pub hi: [usize; 3] }
impl Span {
    pub fn inner(d: Dims) -> Self { Self { lo: [1; 3], hi: d.0.map(|n| n - 1) } }
    pub fn grow(self, by: usize, d: Dims) -> Self { Self { lo: self.lo.map(|x| x.saturating_sub(by).max(1)), hi: std::array::from_fn(|i| (self.hi[i] + by).min(d.0[i] - 1)) } }
    pub fn join(self, o: Self) -> Self { Self { lo: std::array::from_fn(|i| self.lo[i].min(o.lo[i])), hi: std::array::from_fn(|i| self.hi[i].max(o.hi[i])) } }
    pub fn is_empty(&self) -> bool { (0..3).any(|i| self.hi[i] <= self.lo[i]) }
    pub fn cells(&self) -> usize { if self.is_empty() { 0 } else { (0..3).map(|i| self.hi[i] - self.lo[i]).product() } }
}
/// Runs `f(index, x, y, z, value)` over the cells of a span, slices in parallel.
pub fn each<T: Send>(d: Dims, s: Span, a: &mut [T], f: impl Fn(usize, usize, usize, usize, &mut T) + Sync) {
    if s.is_empty() { return; } a.par_chunks_mut(d.slab()).enumerate().skip(s.lo[2]).take(s.hi[2] - s.lo[2]).for_each(|(z, a)| for y in s.lo[1]..s.hi[1] { let row = y * d.0[0]; for x in s.lo[0]..s.hi[0] { f(z * d.slab() + row + x, x, y, z, &mut a[row + x]); } });
}
/// The value at a place in cells, mixed from the eight around it: `off` is where in its cell a value sits (0.5 centre, 0 on the lower face).
pub fn sample(d: Dims, a: &[f32], p: Vec3, off: Vec3) -> f32 {
    let q = p - off; let c = |v: f32, n: usize| { let v = v.clamp(0.0, (n - 2) as f32 + 0.9999); let i = v as usize; (i, v - i as f32) }; let (x, fx) = c(q.x, d.0[0]); let (y, fy) = c(q.y, d.0[1]); let (z, fz) = c(q.z, d.0[2]); let i = d.at(x, y, z); let [_, sy, sz] = d.step();
    let l = |i: usize| { let a = &a[i..i + 2]; a[0] + (a[1] - a[0]) * fx }; let (a0, a1) = (l(i), l(i + sy)); let (b0, b1) = (l(i + sz), l(i + sy + sz)); let (a, b) = (a0 + (a1 - a0) * fy, b0 + (b1 - b0) * fy); a + (b - a) * fz
}
/// As `sample`, with the least and greatest of the eight.
pub fn bounds(d: Dims, a: &[f32], p: Vec3, off: Vec3) -> (f32, f32) {
    let q = p - off; let c = |v: f32, n: usize| v.clamp(0.0, (n - 2) as f32 + 0.9999) as usize; let i = d.at(c(q.x, d.0[0]), c(q.y, d.0[1]), c(q.z, d.0[2])); let [_, sy, sz] = d.step(); let mut r = (f32::MAX, f32::MIN); for k in [i, i + sy, i + sz, i + sy + sz] { for v in &a[k..k + 2] { r = (r.0.min(*v), r.1.max(*v)); } } r
}
pub const CENTRE: Vec3 = Vec3::splat(0.5);
pub const FACE: [Vec3; 3] = [Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.0)];
/// Speeds in cells a second, one array an axis.
#[derive(Clone, Debug, Default)]
pub struct Flow(pub [Vec<f32>; 3]);
impl Flow {
    pub fn new(d: Dims) -> Self { Self(std::array::from_fn(|_| vec![0.0; d.len()])) }
    pub fn at(&self, d: Dims, p: Vec3) -> Vec3 { Vec3::new(sample(d, &self.0[0], p, FACE[0]), sample(d, &self.0[1], p, FACE[1]), sample(d, &self.0[2], p, FACE[2])) }
    pub fn centre(&self, d: Dims, i: usize) -> Vec3 { let s = d.step(); Vec3::from_array(std::array::from_fn(|a| (self.0[a][i] + self.0[a].get(i + s[a]).copied().unwrap_or(0.0)) * 0.5)) }
    pub fn fastest(&self) -> f32 { self.0.iter().map(|a| a.par_iter().map(|v| v.abs()).reduce(|| 0.0, f32::max)).fold(0.0, f32::max) }
}
/// Where what is now at `p` was `dt` ago, by two half steps.
pub fn trace(d: Dims, u: &Flow, p: Vec3, dt: f32) -> Vec3 { let m = p - u.at(d, p) * (dt * 0.5); p - u.at(d, m) * dt }
/// Moves a field with the flow; `sharp` undoes the blur of the plain way where that brings nothing new in (MacCormack, Selle and others 2008).
pub fn advect(d: Dims, s: Span, u: &Flow, a: &[f32], off: Vec3, dt: f32, sharp: bool) -> Vec<f32> {
    let place = |x: usize, y: usize, z: usize| Vec3::new(x as f32, y as f32, z as f32) + off; let mut first = a.to_vec(); each(d, s, &mut first, |_, x, y, z, o| *o = sample(d, a, trace(d, u, place(x, y, z), dt), off)); if !sharp { return first; }
    let mut out = first.clone(); each(d, s, &mut out, |i, x, y, z, o| { let p = place(x, y, z); let back = sample(d, &first, trace(d, u, p, -dt), off); let was = trace(d, u, p, dt); let (lo, hi) = bounds(d, a, was, off); let v = first[i] + (a[i] - back) * 0.5; *o = if v < lo || v > hi { first[i] } else { v }; }); out
}

struct Level { d: Dims, kind: Vec<u8>, /// Neighbours that are not solid.
    diag: Vec<f32>, x: Vec<f32>, b: Vec<f32>, r: Vec<f32> }
impl Level {
    fn new(d: Dims, kind: Vec<u8>) -> Self { let n = d.len(); let mut diag = vec![0.0; n]; let s = d.step(); each(d, Span::inner(d), &mut diag, |i, _, _, _, o| if kind[i] == FLUID { *o = s.iter().map(|s| (kind[i - s] != SOLID) as u8 as f32 + (kind[i + s] != SOLID) as u8 as f32).sum(); }); Self { d, kind, diag, x: vec![0.0; n], b: vec![0.0; n], r: vec![0.0; n] } }
    fn coarse(&self) -> Self {
        let n = self.d.0.map(|n| (n - 2).div_ceil(2) + 2); let d = Dims(n); let mut kind = vec![SOLID; d.len()]; let fine = self.d;
        kind.par_chunks_mut(d.slab()).enumerate().for_each(|(z, k)| for y in 0..n[1] { for x in 0..n[0] { let c = |v: usize, m: usize, n: usize| -> [usize; 2] { if v == 0 { [0, 0] } else if v == n - 1 { [m - 1, m - 1] } else { [(v * 2 - 1).min(m - 1), (v * 2).min(m - 1)] } }; let mut out = SOLID; for z in c(z, fine.0[2], n[2]) { for y in c(y, fine.0[1], n[1]) { for x in c(x, fine.0[0], n[0]) { match self.kind[fine.at(x, y, z)] { OPEN => out = OPEN, FLUID if out != OPEN => out = FLUID, _ => {} } } } } k[y * n[0] + x] = out; } });
        // The outermost layer has no unknowns.
        for i in 0..d.len() { let (x, y, z) = (i % n[0], i / n[0] % n[1], i / d.slab()); if (x == 0 || y == 0 || z == 0 || x == n[0] - 1 || y == n[1] - 1 || z == n[2] - 1) && kind[i] == FLUID { kind[i] = OPEN; } } Self::new(d, kind)
    }
    /// One pass over the cells of a colour, in place: a cell's neighbours all have the other one.
    fn relax(&mut self, colour: usize) {
        let d = self.d; let slab = d.slab(); let (kind, diag, b) = (&self.kind, &self.diag, &self.b); let nx = d.0[0]; let p = Shared(self.x.as_mut_ptr());
        (1..d.0[2] - 1).into_par_iter().for_each(|z| { let p = &p; for y in 1..d.0[1] - 1 { let row = z * slab + y * nx; let mut x = 1 + (y + z + colour + 1) % 2; while x < nx - 1 { let i = row + x; if kind[i] == FLUID && diag[i] > 0.0 {
            // Safe: cells of one colour are written, cells of the other read, and every index lies inside.
            let s: f32 = unsafe { let g = |j: usize| if kind[j] == FLUID { *p.0.add(j) } else { 0.0 }; g(i - 1) + g(i + 1) + g(i - nx) + g(i + nx) + g(i - slab) + g(i + slab) }; unsafe { *p.0.add(i) = (b[i] + s) / diag[i]; } } x += 2; } } });
    }
    fn residual(&mut self) { let d = self.d; let (k, x, b, g) = (&self.kind, &self.x, &self.b, &self.diag); let s = d.step(); each(d, Span::inner(d), &mut self.r, |i, _, _, _, o| *o = if k[i] == FLUID { b[i] - g[i] * x[i] + s.iter().map(|s| x[i - s] + x[i + s]).sum::<f32>() } else { 0.0 }); }
}
struct Shared(*mut f32);
unsafe impl Sync for Shared {}
/// The pressure of one flow; keeps its levels while the walls stay.
#[derive(Default)]
pub struct Pressure { levels: Vec<Level>, pub p: Vec<f32>, pub steps: u32 }
impl Pressure {
    /// Takes the divergence out of `u`. Cells of kind SOLID keep the speeds their faces have. `rho` weights a face at the edge of the liquid: None, or for each open cell beside a fluid one how far the surface is (0 to 1).
    pub fn project(&mut self, d: Dims, kind: &[u8], u: &mut Flow, extra: Option<&[f32]>, near: Option<&[f32]>, tol: f32) {
        if self.levels.first().is_none_or(|l| l.d != d || l.kind != kind) { self.levels = vec![Level::new(d, kind.to_vec())]; while { let n = self.levels[self.levels.len() - 1].d.0; n.iter().all(|n| *n > 6) && self.levels.len() < 8 } { let c = self.levels[self.levels.len() - 1].coarse(); self.levels.push(c); } if self.p.len() != d.len() { self.p = vec![0.0; d.len()]; } }
        let n = d.len(); let s = d.step(); let inner = Span::inner(d); let mut b = vec![0.0; n]; let v = &u.0; each(d, inner, &mut b, |i, _, _, _, o| if kind[i] == FLUID { *o = -(0..3).map(|a| v[a][i + s[a]] - v[a][i]).sum::<f32>() + extra.map_or(0.0, |e| e[i]); });
        // Cells that no open one is joined to can only be solved if as much goes in as out.
        closed(d, kind, &mut b); let diag = { let mut g = self.levels[0].diag.clone(); if let Some(t) = near { each(d, inner, &mut g, |i, _, _, _, o| if kind[i] == FLUID { for s in s { for j in [i - s, i + s] { if kind[j] == OPEN { *o += 1.0 / t[j].clamp(0.05, 1.0) - 1.0; } } } }); } g };
        let apply = |x: &[f32], o: &mut Vec<f32>| each(d, inner, o, |i, _, _, _, o| *o = if kind[i] == FLUID { diag[i] * x[i] - s.iter().map(|s| x[i - s] + x[i + s]).sum::<f32>() } else { 0.0 });
        self.p.par_iter_mut().zip(kind).for_each(|(p, k)| if *k != FLUID { *p = 0.0; }); let mut x = std::mem::take(&mut self.p); let mut q = vec![0.0; n]; apply(&x, &mut q); let mut r: Vec<f32> = b.par_iter().zip(&q).map(|(b, q)| b - q).collect(); let most = b.par_iter().map(|v| v.abs()).reduce(|| 0.0, f32::max); let worst = |r: &[f32]| r.par_iter().map(|v| v.abs()).reduce(|| 0.0, f32::max); self.steps = 0;
        if most > 1e-9 && worst(&r) > tol * most {
            let mut z = self.cycle(&r); let mut dir = z.clone(); let mut rz = dot(d, &r, &z);
            for _ in 0..80 { self.steps += 1; apply(&dir, &mut q); let dq = dot(d, &dir, &q); if dq.abs() < 1e-30 { break; } let a = (rz / dq) as f32; x.par_iter_mut().zip(&dir).for_each(|(x, d)| *x += a * d); r.par_iter_mut().zip(&q).for_each(|(r, q)| *r -= a * q); if worst(&r) <= tol * most { break; } z = self.cycle(&r); let new = dot(d, &r, &z); let k = (new / rz) as f32; rz = new; if !k.is_finite() { break; } dir.par_iter_mut().zip(&z).for_each(|(d, z)| *d = z + k * *d); }
        }
        for a in 0..3 { each(d, Span { lo: [1; 3], hi: std::array::from_fn(|k| if k == a { d.0[k] } else { d.0[k] - 1 }) }, &mut u.0[a], |i, _, _, _, o| { let (l, h) = (i - s[a], i); let (kl, kh) = (kind[l], kind[h]); if kl == SOLID || kh == SOLID || (kl != FLUID && kh != FLUID) { return; } let w = |j: usize| near.map_or(1.0, |t| 1.0 / t[j].clamp(0.05, 1.0)); *o -= if kl == OPEN { x[h] * w(l) } else if kh == OPEN { -x[l] * w(h) } else { x[h] - x[l] }; }); } self.p = x;
    }
    fn cycle(&mut self, r: &[f32]) -> Vec<f32> {
        self.levels[0].b.copy_from_slice(r); let n = self.levels.len(); for k in 0..n - 1 { let l = &mut self.levels[k]; l.x.par_iter_mut().for_each(|x| *x = 0.0); for _ in 0..2 { l.relax(0); l.relax(1); } l.residual(); let (a, b) = self.levels.split_at_mut(k + 1); down(&a[k], &mut b[0]); }
        let l = &mut self.levels[n - 1]; l.x.par_iter_mut().for_each(|x| *x = 0.0); for _ in 0..12 { l.relax(0); l.relax(1); } for _ in 0..12 { l.relax(1); l.relax(0); } for k in (0..n - 1).rev() { let (a, b) = self.levels.split_at_mut(k + 1); up(&b[0], &mut a[k]); let l = &mut a[k]; for _ in 0..2 { l.relax(1); l.relax(0); } } self.levels[0].x.clone()
    }
}
fn dot(d: Dims, a: &[f32], b: &[f32]) -> f64 { let v: Vec<f64> = a.par_chunks(d.slab()).zip(b.par_chunks(d.slab())).map(|(a, b)| a.iter().zip(b).map(|(a, b)| *a as f64 * *b as f64).sum()).collect(); v.iter().sum() }
/// Fine cells sum into the coarse cell they lie in: the transpose of `up`, but for a factor that suits the wider cells.
fn down(f: &Level, c: &mut Level) { let (fd, cd) = (f.d, c.d); let (r, kind) = (&f.r, &c.kind); each(cd, Span::inner(cd), &mut c.b, |i, x, y, z, o| { *o = 0.0; if kind[i] != FLUID { return; } let mut s = 0.0; for z in [z * 2 - 1, z * 2] { for y in [y * 2 - 1, y * 2] { for x in [x * 2 - 1, x * 2] { if x < fd.0[0] - 1 && y < fd.0[1] - 1 && z < fd.0[2] - 1 { s += r[fd.at(x, y, z)]; } } } } *o = s * 0.5; }); }
fn up(c: &Level, f: &mut Level) { let (fd, cd) = (f.d, c.d); let (x0, kind) = (&c.x, &f.kind); each(fd, Span::inner(fd), &mut f.x, |i, x, y, z, o| if kind[i] == FLUID { *o += x0[cd.at(x.div_ceil(2), y.div_ceil(2), z.div_ceil(2))]; }); }
/// Balances what flows into pockets without an open cell.
fn closed(d: Dims, kind: &[u8], b: &mut [f32]) {
    let s = d.step(); if kind.par_iter().all(|k| *k != OPEN) { let (sum, n) = b.par_chunks(d.slab()).zip(kind.par_chunks(d.slab())).map(|(b, k)| b.iter().zip(k).filter(|x| *x.1 == FLUID).fold((0f64, 0usize), |a, x| (a.0 + *x.0 as f64, a.1 + 1))).collect::<Vec<_>>().into_iter().fold((0.0, 0), |a, b| (a.0 + b.0, a.1 + b.1)); if n > 0 { let m = (sum / n as f64) as f32; b.par_iter_mut().zip(kind).for_each(|(b, k)| if *k == FLUID { *b -= m; }); } return; }
    // Which cells the open ones reach, by spreading from them.
    let mut seen: Vec<bool> = vec![false; d.len()]; let mut left: Vec<u32> = vec![]; let inside = |i: usize| { let (x, y, z) = (i % d.0[0], i / d.0[0] % d.0[1], i / d.slab()); x > 0 && y > 0 && z > 0 && x < d.0[0] - 1 && y < d.0[1] - 1 && z < d.0[2] - 1 };
    for i in 0..d.len() { if kind[i] == FLUID && inside(i) && s.iter().any(|s| kind[i - s] == OPEN || kind[i + s] == OPEN) { seen[i] = true; left.push(i as u32); } } let spread = |left: &mut Vec<u32>, seen: &mut Vec<bool>, all: &mut Vec<u32>| while let Some(i) = left.pop() { all.push(i); let i = i as usize; for s in s { for j in [i - s, i + s] { if kind[j] == FLUID && !seen[j] && inside(j) { seen[j] = true; left.push(j as u32); } } } };
    let mut all = vec![]; spread(&mut left, &mut seen, &mut all); for i in 0..d.len() { if kind[i] == FLUID && !seen[i] && inside(i) { seen[i] = true; let mut own = vec![]; spread(&mut vec![i as u32], &mut seen, &mut own); let m = own.iter().map(|i| b[*i as usize] as f64).sum::<f64>() / own.len() as f64; for i in own { b[i as usize] -= m as f32; } } }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn worst(d: Dims, kind: &[u8], u: &Flow) -> f32 { let s = d.step(); let mut m = 0f32; for i in 0..d.len() { if kind[i] == FLUID { m = m.max((0..3).map(|a| u.0[a][i + s[a]] - u.0[a][i]).sum::<f32>().abs()); } } m }
    fn room(n: [usize; 3], top: u8) -> (Dims, Vec<u8>) { let d = Dims(n.map(|n| n + 2)); let mut k = vec![FLUID; d.len()]; for i in 0..d.len() { let (x, y, z) = (i % d.0[0], i / d.0[0] % d.0[1], i / d.slab()); if x == 0 || y == 0 || z == 0 || x == d.0[0] - 1 || y == d.0[1] - 1 { k[i] = SOLID; } if z == d.0[2] - 1 { k[i] = top; } if (x as f32 - 12.0).hypot(y as f32 - 9.0).hypot(z as f32 - 14.0) < 4.0 { k[i] = SOLID; } } (d, k) }
    #[test]
    fn projection_leaves_no_divergence_in_few_steps() {
        for (n, top) in [([24, 20, 33], OPEN), ([24, 20, 33], SOLID), ([40, 40, 40], OPEN)] {
            let (d, k) = room(n, top); let mut u = Flow::new(d); let s = d.step(); for a in 0..3 { for i in 0..d.len() { if i >= s[a] && k[i] != SOLID && k[i - s[a]] != SOLID { u.0[a][i] = crate::noise::unit(3, i as u64, a as u64) - 0.5; } } }
            let before = worst(d, &k, &u); let mut p = Pressure::default(); p.project(d, &k, &mut u, None, None, 1e-4); let after = worst(d, &k, &u); assert!(before > 1.0 && after < 1e-3 * before, "{before} {after}"); assert!(p.steps < 25, "{} steps", p.steps);
        }
    }
    #[test]
    fn a_field_carried_round_and_back_stays() {
        let d = Dims([42, 42, 6]); let mut u = Flow::new(d); for i in 0..d.len() { let (x, y) = ((i % 42) as f32, (i / 42 % 42) as f32); u.0[0][i] = -(y + 0.5 - 21.0); u.0[1][i] = x + 0.5 - 21.0; } let blob = |x: f32, y: f32| (1.0 - ((x - 28.0).hypot(y - 21.0) / 5.0)).max(0.0); let a: Vec<f32> = (0..d.len()).map(|i| blob((i % 42) as f32 + 0.5, (i / 42 % 42) as f32 + 0.5)).collect();
        let run = |sharp| { let mut b = a.clone(); for _ in 0..64 { b = advect(d, Span::inner(d), &u, &b, CENTRE, std::f32::consts::TAU / 64.0, sharp); } b.iter().zip(&a).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.iter().sum::<f32>() }; let (soft, sharp) = (run(false), run(true)); assert!(sharp < 0.4 && sharp < soft * 0.6, "{sharp} {soft}");
    }
}
