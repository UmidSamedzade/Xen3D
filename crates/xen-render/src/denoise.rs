//! Denoising: OpenImageDenoise when its library is at hand, else joint non-local means guided by prefiltered albedo and normals
//! (after Rousselle, Manzi and Zwicker 2013, and Bitterli and others 2016), on light alone so that textures stay sharp.
use crate::film::*;
use crate::options::Pass;
use glam::Vec3;
use rayon::prelude::*;
use xen_core::{Result, XenError};

/// Cleans the combined pass. The frame must have been rendered with `denoise`, which keeps the guides this needs.
pub fn denoise(f: &mut Frame) -> Result<()> {
    let start = std::time::Instant::now(); let g = f.guides.take().ok_or_else(|| XenError::invalid("this frame has no denoising data: render it with denoise = true"))?; let (w, h) = (f.width as usize, f.height as usize);
    let Some(c) = f.passes.get(&Pass::Combined) else { return Err(XenError::invalid("the frame has no combined pass")) }; let color: Vec<Vec3> = c.iter().map(|c| Vec3::new(c[0], c[1], c[2])).collect();
    let (out, how) = match crate::oidn::run(w, h, &color, &g)? { Some(o) => (o, "openimagedenoise"), None => (filter(w, h, &color, &g), "xen") };
    let c = f.passes.get_mut(&Pass::Combined).expect("looked up above"); for (c, o) in c.iter_mut().zip(out) { if o.is_finite() { [c[0], c[1], c[2]] = o.max(Vec3::ZERO).to_array(); } } f.stats.denoiser = Some(how); f.stats.denoise = start.elapsed(); Ok(())
}
struct Img { w: usize, h: usize }
impl Img {
    fn map<T: Send + Default + Clone>(&self, f: impl Fn(usize, usize) -> T + Sync) -> Vec<T> { let mut o = vec![T::default(); self.w * self.h]; o.par_chunks_mut(self.w).enumerate().for_each(|(y, r)| for (x, v) in r.iter_mut().enumerate() { *v = f(x, y); }); o }
    /// Mean over a square of side 2r + 1, cut at the borders.
    fn blur(&self, v: &[Vec3], r: usize) -> Vec<Vec3> {
        let (w, h) = (self.w, self.h); let a = self.map(|x, y| { let (l, u) = (x.saturating_sub(r), (x + r + 1).min(w)); v[y * w + l..y * w + u].iter().copied().sum::<Vec3>() / (u - l) as f32 }); self.map(|x, y| { let (l, u) = (y.saturating_sub(r), (y + r + 1).min(h)); (l..u).map(|k| a[k * w + x]).sum::<Vec3>() / (u - l) as f32 })
    }
    /// Non-local means: every list of `values` averaged with the same weights, from patches of `guide` (variance `var`) and an extra
    /// factor a pair of pixels. Bands of rows go through all offsets on one thread, with buffers that stay in its cache.
    fn means<const N: usize>(&self, values: [&[Vec3]; N], guide: &[Vec3], var: &[Vec3], radius: isize, patch: usize, k: f32, extra: &(dyn Fn(usize, usize) -> f32 + Sync)) -> [Vec<Vec3>; N] {
        const BAND: usize = 16; let (w, h) = (self.w, self.h); let mut out: [Vec<Vec3>; N] = std::array::from_fn(|_| Vec::with_capacity(w * h));
        let bands: Vec<Vec<[Vec3; N]>> = (0..h.div_ceil(BAND)).into_par_iter().map(|b| {
            let (y0, y1) = (b * BAND, ((b + 1) * BAND).min(h)); let (p0, p1) = (y0.saturating_sub(patch), (y1 + patch).min(h)); let n = (y1 - y0) * w; let mut sum = vec![[Vec3::ZERO; N]; n]; let mut weight = vec![0.0f32; n]; let mut line = vec![0.0f32; w]; let mut wide = vec![0.0f32; (p1 - p0) * w];
            for dy in -radius..=radius { for dx in -radius..=radius {
                let (x0, x1) = ((-dx).max(0) as usize, (w as isize - dx.max(0)).max(0) as usize); if x0 >= x1 { continue; }
                // Squared differences less what noise explains, summed over the patch: along the rows, then down the columns.
                for y in p0..p1 {
                    let r = &mut wide[(y - p0) * w..(y - p0 + 1) * w]; let yy = y as isize + dy; if yy < 0 || yy >= h as isize { r.fill(1e4); continue; } line.fill(1e4); let (row, other) = (y * w, yy as usize * w);
                    for x in x0..x1 { let (i, j) = (row + x, other + (x as isize + dx) as usize); let (vi, vj) = (var[i], var[j]); let e = guide[i] - guide[j]; line[x] = ((e * e - (vi + vi.min(vj))) / (Vec3::splat(1e-8) + (vi + vj) * (k * k))).element_sum() / 3.0; }
                    for (x, r) in r.iter_mut().enumerate() { let (l, u) = (x.saturating_sub(patch), (x + patch + 1).min(w)); *r = line[l..u].iter().sum::<f32>() / (u - l) as f32; }
                }
                for y in y0..y1 {
                    let yy = y as isize + dy; if yy < 0 || yy >= h as isize { continue; } let (l, u) = (y.saturating_sub(patch), (y + patch + 1).min(h));
                    for x in x0..x1 {
                        let mut e = 0.0; for q in l..u { e += wide[(q - p0) * w + x]; } let e = e / (u - l) as f32; if e > 9.2 { continue; } let (i, j) = (y * w + x, yy as usize * w + (x as isize + dx) as usize);
                        let v = (-e.max(0.0)).exp() * extra(i, j); if v > 1e-4 { let t = (y - y0) * w + x; for (s, f) in sum[t].iter_mut().zip(&values) { *s += f[j] * v; } weight[t] += v; }
                    }
                }
            } }
            for (t, s) in sum.iter_mut().enumerate() { for (s, f) in s.iter_mut().zip(&values) { *s = if weight[t] > 0.0 { *s / weight[t] } else { f[y0 * w + t] }; } } sum
        }).collect();
        for v in bands.iter().flatten() { for (o, v) in out.iter_mut().zip(v) { o.push(*v); } } out
    }
}
fn filter(w: usize, h: usize, color: &[Vec3], g: &Guides) -> Vec<Vec3> {
    let im = Img { w, h }; let mean = |v: &[[Vec3; 2]]| -> Vec<Vec3> { v.iter().map(|x| (x[0] + x[1]) * 0.5).collect() }; let var = |v: &[[Vec3; 2]]| -> Vec<Vec3> { im.blur(&v.iter().map(|x| (x[0] - x[1]) * (x[0] - x[1]) * 0.25).collect::<Vec<_>>(), 1) };
    // The guides carry noise of their own (depth of field, soft edges): clean them first.
    let guide = |v: &[[Vec3; 2]]| { let (m, s) = (mean(v), var(v)); let [o] = im.means([&m], &m, &s, 3, 1, 0.8, &|_, _| 1.0); let left = im.blur(&m.iter().zip(&o).zip(&s).map(|((a, b), s)| ((*a - *b) * (*a - *b)).min(*s)).collect::<Vec<_>>(), 1); (o, left) };
    let ((al, av), (no, nv)) = rayon::join(|| guide(&g.albedo), || guide(&g.normal));
    // Light = colour / albedo, so that the texture is not blurred with the noise.
    let base: Vec<Vec3> = al.iter().map(|a| Vec3::select(a.cmplt(Vec3::splat(0.01)), Vec3::ONE, *a)).collect(); let split = |v: &[Vec3]| -> Vec<Vec3> { v.iter().zip(&base).map(|(c, b)| *c / *b).collect() }; let light = split(color); let (a, b) = (split(&g.a), split(&g.b));
    let raw: Vec<Vec3> = a.iter().zip(&b).map(|(a, b)| (*a - *b) * (*a - *b) * 0.25).collect(); let v = im.blur(&raw, 3);
    let fits = |i: usize, j: usize| { let e = |x: &[Vec3], v: &[Vec3], floor: f32| { let d = x[i] - x[j]; ((d * d - (v[i] + v[i].min(v[j]))).max(Vec3::ZERO) / (v[i].max(v[j]) * 0.36 + Vec3::splat(floor))).max_element() }; (-(e(&al, &av, 2e-3).max(e(&no, &nv, 4e-3)))).exp() };
    let [first, fa, fb] = im.means([&light, &a, &b], &light, &v, 7, 3, 0.5, &fits);
    // Where the two halves, filtered alike, still differ, noise is left: a second, narrower pass on the result.
    let left = im.blur(&fa.iter().zip(&fb).map(|(a, b)| (*a - *b) * (*a - *b) * 0.25).collect::<Vec<_>>(), 2); let [second] = im.means([&first], &first, &left, 3, 1, 1.0, &fits);
    second.iter().zip(&base).map(|(l, b)| *l * *b).collect()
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
        let out = filter(w, h, &color, &g); let rmse = |v: &[Vec3]| (v.iter().zip(&truth).map(|(a, b)| ((a.x - b) / (b + 0.01)).powi(2)).sum::<f32>() / v.len() as f32).sqrt(); let (before, after) = (rmse(&color), rmse(&out));
        assert!(after < before * 0.35, "{before} -> {after}"); let edge: f32 = (0..h).map(|y| (out[y * w + 46].x / clean(46, y).0) / (out[y * w + 49].x / clean(49, y).0)).sum::<f32>() / h as f32; assert!((edge - 4.0).abs() < 0.8, "{edge}");
    }
}
