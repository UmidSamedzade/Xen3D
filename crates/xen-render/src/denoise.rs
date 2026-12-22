//! Denoising: OpenImageDenoise when its library is at hand, else joint non-local means guided by prefiltered albedo and normals
//! (after Rousselle, Knaus and Zwicker 2012, and Rousselle, Manzi and Zwicker 2013), on light alone so that textures stay sharp.
use crate::film::*;
use crate::options::Pass;
use glam::Vec3;
use rayon::prelude::*;
use xen_core::{Result, XenError};

/// Cleans the combined pass. The frame must have been rendered with `denoise`, which keeps the guides this needs.
pub fn denoise(f: &mut Frame) -> Result<()> {
    let start = std::time::Instant::now(); let g = f.guides.take().ok_or_else(|| XenError::invalid("this frame has no denoising data: render it with denoise = true"))?; let (w, h) = (f.width as usize, f.height as usize);
    let Some(c) = f.passes.get(&Pass::Combined) else { return Err(XenError::invalid("the frame has no combined pass")) }; let color: Vec<Vec3> = c.iter().map(|c| Vec3::new(c[0], c[1], c[2])).collect();
    let (out, how) = match crate::oidn::run(w, h, &color, &g)? { Some(o) => (o, "openimagedenoise"), None => (filter(w, h, &g), "xen") };
    let c = f.passes.get_mut(&Pass::Combined).expect("looked up above"); for (c, o) in c.iter_mut().zip(out) { if o.is_finite() { [c[0], c[1], c[2]] = o.max(Vec3::ZERO).to_array(); } } f.stats.denoiser = Some(how); f.stats.denoise = start.elapsed(); Ok(())
}
/// Three numbers a pixel, in planes: that is what vector instructions like.
#[derive(Clone)]
struct Map([Vec<f32>; 3]);
impl Map {
    fn of(v: &[Vec3]) -> Self { Self(std::array::from_fn(|c| v.iter().map(|v| v[c]).collect())) }
    fn zip(&self, o: &Map, f: impl Fn(f32, f32) -> f32 + Sync) -> Self { Self(std::array::from_fn(|c| self.0[c].par_iter().with_min_len(4096).zip(&o.0[c]).map(|(a, b)| f(*a, *b)).collect())) }
}
/// Mean over a square of side 2r + 1; the borders repeat.
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let n = 1.0 / (2 * r + 1) as f32; let mut a = vec![0.0; w * h];
    a.par_chunks_mut(w).zip(v.par_chunks(w)).for_each(|(a, v)| for (x, a) in a.iter_mut().enumerate() { *a = if x >= r && x + r < w { v[x - r..=x + r].iter().sum::<f32>() } else { (0..=2 * r).map(|o| v[(x + o).saturating_sub(r).min(w - 1)]).sum() } * n; });
    let mut o = vec![0.0; w * h]; o.par_chunks_mut(w).enumerate().for_each(|(y, o)| for k in 0..=2 * r { let y = (y + k).saturating_sub(r).min(h - 1); for (o, a) in o.iter_mut().zip(&a[y * w..(y + 1) * w]) { *o += a * n; } }); o
}
impl Map { fn blur(&self, w: usize, h: usize, r: usize) -> Self { Self(std::array::from_fn(|c| blur(&self.0[c], w, h, r))) } }

/// Non-local means: `value` averaged over a window with weights from how alike the patches of `guide` (variance `var`) are, and how
/// alike the `features` (with their variances and smallest spreads) of the two pixels.
struct Means<'a> { w: usize, h: usize, value: &'a Map, guide: &'a Map, var: &'a Map, features: &'a [(&'a Map, &'a Map, f32)], radius: isize, patch: usize, k: f32 }
const BAND: usize = 16;
impl Means<'_> {
    fn run(&self) -> Map {
        let wide = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
        let bands: Vec<[Vec<f32>; 3]> = (0..self.h.div_ceil(BAND)).into_par_iter().map(|b| if wide {
            // SAFETY: the processor has these instructions, as asked above.
            unsafe { self.band_wide(b) } } else { self.band(b) }).collect();
        Map(std::array::from_fn(|c| bands.iter().flat_map(|b| b[c].iter().copied()).collect()))
    }
    #[target_feature(enable = "avx2,fma")]
    fn band_wide(&self, b: usize) -> [Vec<f32>; 3] { self.band(b) }
    /// Sixteen rows go through all offsets, with buffers that stay in the cache. Plain loops over slices, for the compiler to widen.
    #[inline(always)]
    fn band(&self, b: usize) -> [Vec<f32>; 3] {
        let (w, h, p) = (self.w, self.h, self.patch); let y0 = b * BAND; let n = BAND.min(h - y0); let k2 = self.k * self.k; let scale = 1.0 / ((2 * p + 1) * (2 * p + 1) * 3) as f32;
        let mut sum = [vec![0.0f32; n * w], vec![0.0f32; n * w], vec![0.0f32; n * w]]; let mut total = vec![0.0f32; n * w]; let mut line = vec![0.0f32; w + 2 * p]; let mut rows = vec![0.0f32; (n + 2 * p) * w]; let mut t = vec![0.0f32; w]; let mut most = vec![0.0f32; w];
        for dy in -self.radius..=self.radius { for dx in -self.radius..=self.radius {
            let (x0, x1) = ((-dx).max(0) as usize, w as isize - dx.max(0)); if x1 <= x0 as isize { continue; } let x1 = x1 as usize; let xj = (x0 as isize + dx) as usize; let len = x1 - x0;
            // Squared differences less what noise explains, summed over the patch: along the rows, then down the columns.
            for r in 0..n + 2 * p {
                let y = (y0 + r).saturating_sub(p).min(h - 1); let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize; let (i, j) = (y * w + x0, yy * w + xj);
                let l = &mut line[p + x0..p + x1]; l.fill(0.0);
                for c in 0..3 {
                    let (gi, gj, vi, vj) = (&self.guide.0[c][i..i + len], &self.guide.0[c][j..j + len], &self.var.0[c][i..i + len], &self.var.0[c][j..j + len]);
                    for x in 0..len { let d = gi[x] - gj[x]; let v = vi[x] + vj[x]; l[x] += (d * d - (vi[x] + vi[x].min(vj[x]))) / (1e-8 + v * k2); }
                }
                let (a, z) = (line[p + x0], line[p + x1 - 1]); line[..p + x0].fill(a); line[p + x1..].fill(z);
                let o = &mut rows[r * w..(r + 1) * w]; o.copy_from_slice(&line[..w]); for q in 1..=2 * p { let l = &line[q..q + w]; for x in 0..w { o[x] += l[x]; } }
            }
            for r in 0..n {
                let y = y0 + r; let yy = y as isize + dy; if yy < 0 || yy >= h as isize { continue; } let (i, j) = (y * w + x0, yy as usize * w + xj);
                let t = &mut t[..len]; t.fill(0.0); for q in 0..=2 * p { let o = &rows[(r + q) * w + x0..(r + q) * w + x1]; for x in 0..len { t[x] += o[x]; } }
                let most = &mut most[..len]; most.fill(0.0);
                for (f, v, floor) in self.features { for c in 0..3 {
                    let (fi, fj, vi, vj) = (&f.0[c][i..i + len], &f.0[c][j..j + len], &v.0[c][i..i + len], &v.0[c][j..j + len]);
                    for x in 0..len { let d = fi[x] - fj[x]; let e = (d * d - (vi[x] + vi[x].min(vj[x]))) / (vi[x].max(vj[x]) * 0.36 + floor); most[x] = most[x].max(e); }
                } }
                // (1 - x / 8)^8 stands for exp(-x) and ends at zero.
                for x in 0..len { let v = (1.0 - ((t[x] * scale).max(0.0) + most[x]) * 0.125).max(0.0); let v = v * v; let v = v * v; t[x] = v * v; }
                let o = r * w + x0; for c in 0..3 { let (s, v) = (&mut sum[c][o..o + len], &self.value.0[c][j..j + len]); for x in 0..len { s[x] += v[x] * t[x]; } } let a = &mut total[o..o + len]; for x in 0..len { a[x] += t[x]; }
            }
        } }
        for (c, s) in sum.iter_mut().enumerate() { let v = &self.value.0[c][y0 * w..(y0 + n) * w]; for x in 0..n * w { s[x] = if total[x] > 0.0 { s[x] / total[x] } else { v[x] }; } } sum
    }
}
/// Stray bright samples end up in one half only: no pixel may outshine all of its neighbourhood in the other half.
/// Keeps `a` within what `b` holds around each pixel: detail is in both halves, a stray sample only in one.
fn within(a: &Map, b: &Map, w: usize, h: usize) -> Map {
    Map(std::array::from_fn(|c| (0..w * h).into_par_iter().map(|i| { let (x, y) = (i % w, i / w); let (mut lo, mut hi) = (f32::MAX, f32::MIN); for v in y.saturating_sub(1)..(y + 2).min(h) { for u in x.saturating_sub(1)..(x + 2).min(w) { let q = b.0[c][v * w + u]; lo = lo.min(q); hi = hi.max(q); } } a.0[c][i].max(lo).min(hi) }).collect()))
}
fn despike(a: &Map, b: &Map, w: usize, h: usize) -> Map {
    let bright = |m: &Map, i: usize| m.0[0][i] + m.0[1][i] + m.0[2][i];
    let k: Vec<f32> = (0..w * h).into_par_iter().map(|i| { let (x, y) = (i % w, i / w); let mut most = 0.0f32; for v in y.saturating_sub(1)..(y + 2).min(h) { for u in x.saturating_sub(1)..(x + 2).min(w) { most = most.max(bright(b, v * w + u)); } } let own = bright(a, i); if own > most { most / own } else { 1.0 } }).collect();
    Map(std::array::from_fn(|c| a.0[c].iter().zip(&k).map(|(a, k)| a * k).collect()))
}
/// Added to the albedo, so that dark pixels go over into black ones without a step.
const LEAST: f32 = 0.003;
fn filter(w: usize, h: usize, g: &Guides) -> Vec<Vec3> {
    // The guides carry noise of their own (depth of field, soft edges): clean them first.
    let guide = |v: &[[Vec3; 2]]| {
        let two: [Map; 2] = std::array::from_fn(|k| Map(std::array::from_fn(|c| v.iter().map(|v| v[k][c]).collect()))); let m = two[0].zip(&two[1], |a, b| (a + b) * 0.5); let s = two[0].zip(&two[1], |a, b| (a - b) * (a - b) * 0.25).blur(w, h, 1);
        let o = Means { w, h, value: &m, guide: &m, var: &s, features: &[], radius: 3, patch: 1, k: 0.8 }.run(); let left = m.zip(&o, |a, b| (a - b) * (a - b)).zip(&s, f32::min).blur(w, h, 1); (o, left)
    };
    let ((al, av), (no, nv)) = (guide(&g.albedo), guide(&g.normal)); let features = [(&al, &av, 2e-3), (&no, &nv, 4e-3)];
    // Light = colour / albedo, so that the texture is not blurred with the noise.
    // Each half goes by its own albedo: at edges and in blurred parts the noise of the two is the same and falls out.
    let own = |k: usize| Map(std::array::from_fn(|c| g.albedo.iter().map(|v| v[k][c].max(0.0) + LEAST).collect()));
    let mean = Map(std::array::from_fn(|c| g.albedo.iter().map(|v| ((v[0][c] + v[1][c]) * 0.5).max(0.0) + LEAST).collect()));
    let base = mean;
    let (a, b) = (Map::of(&g.a).zip(&own(0), |c, b| c / b), Map::of(&g.b).zip(&own(1), |c, b| c / b)); let (mut ga, mut gb) = (a.clone(), b.clone()); if g.a.iter().zip(&g.b).any(|(a, b)| a != b) { (ga, gb) = (despike(&a, &b, w, h), despike(&b, &a, w, h)); } let light = a.zip(&b, |a, b| (a + b) * 0.5);
    // Each half is averaged with weights from the other one, so that noise cannot vouch for itself.
    let var = ga.zip(&gb, |a, b| (a - b) * (a - b) * 0.5).blur(w, h, 3); let apart = a.zip(&b, |a, b| (a - b) * (a - b));
    let tries: Vec<[Map; 2]> = [(7, 3, 0.5), (3, 1, 0.5)].iter().map(|&(radius, patch, k)| {
        let one = [(&a, &gb), (&b, &ga)].map(|(value, guide)| Means { w, h, value, guide, var: &var, features: &features, radius: 3, patch, k }.run());
        // Again, told by the first result of the other half: what is left of the noise no longer hides who is alike.
        let left = one[0].zip(&one[1], |a, b| (a - b) * (a - b) * 0.5).blur(w, h, 3); let two = [(&a, &one[1]), (&b, &one[0])].map(|(value, guide)| Means { w, h, value, guide, var: &left, features: &features, radius, patch, k: 1.0 }.run()); [within(&two[0], &two[1], w, h), within(&two[1], &two[0], w, h)]
    }).collect();
    // How wrong each one is shows against the other half, whose noise is known. Where all of them are, the pixel stays as it is:
    // sharp reflections and highlights that no guide tells of survive.
    let wrong = |m: Map| -> Vec<f32> { blur(&(0..w * h).map(|i| m.0[0][i] + m.0[1][i] + m.0[2][i]).collect::<Vec<_>>(), w, h, 3) };
    let errors: Vec<Vec<f32>> = tries.iter().map(|[fa, fb]| wrong(fa.zip(&b, |x, y| (x - y) * (x - y) * 0.5).zip(&fb.zip(&a, |x, y| (x - y) * (x - y) * 0.5), |x, y| x + y).zip(&apart, |e, d| e - d * 0.5).zip(&fa.zip(fb, |x, y| (x - y) * (x - y) * 0.25), |e, d| e - d))).chain([wrong(apart.zip(&apart, |d, _| d * 0.25))]).collect();
    (0..w * h).into_par_iter().map(|i| {
        let l = |c: usize| light.0[c][i]; let tiny = 1e-5 * (l(0) + l(1) + l(2)).powi(2) + 1e-12; let (mut s, mut n) = (Vec3::ZERO, 0.0);
        for (k, e) in errors.iter().enumerate() { let e = 1.0 / (e[i].max(0.0) + tiny); let v = e * e; let q = |c: usize| tries.get(k).map_or(l(c), |[a, b]| (a.0[c][i] + b.0[c][i]) * 0.5); s += Vec3::new(q(0), q(1), q(2)) * v; n += v; }
        s / n * Vec3::new(base.0[0][i], base.0[1][i], base.0[2][i])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    #[test]
    fn noise_goes_and_edges_stay() {
        let (w, h) = (96, 64); let clean = |x: usize, y: usize| { let tex = if (x / 4 + y / 4).is_multiple_of(2) { 0.8 } else { 0.2 }; let light = if x < 48 { 1.0 } else { 0.25 } * (0.6 + 0.4 * (y as f32 * 0.05).sin()); (tex, light) };
        let mut g = Guides::default(); let (mut color, mut truth) = (vec![], vec![]);
        for y in 0..h { for x in 0..w { let (t, l) = clean(x, y); let r = |k: u32| { let q = Rng::from_seed((y * w + x) as u32, k).get2(0); 1.0 + 0.4 * (-2.0 * q.x.max(1e-6).ln()).sqrt() * (std::f32::consts::TAU * q.y).cos() }; let (a, b) = (Vec3::splat(t * l * r(0)), Vec3::splat(t * l * r(1))); g.a.push(a); g.b.push(b); color.push((a + b) * 0.5); truth.push(t * l); g.albedo.push([Vec3::splat(t); 2]); g.normal.push([Vec3::Z; 2]); } }
        let out = filter(w, h, &g); let rmse = |v: &[Vec3]| (v.iter().zip(&truth).map(|(a, b)| ((a.x - b) / (b + 0.01)).powi(2)).sum::<f32>() / v.len() as f32).sqrt(); let (before, after) = (rmse(&color), rmse(&out));
        assert!(after < before * 0.35, "{before} -> {after}"); let edge: f32 = (0..h).map(|y| (out[y * w + 46].x / clean(46, y).0) / (out[y * w + 49].x / clean(49, y).0)).sum::<f32>() / h as f32; assert!((edge - 4.0).abs() < 0.8, "{edge}");
    }
}
