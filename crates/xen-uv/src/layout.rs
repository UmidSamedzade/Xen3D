//! A UV layout as a picture.
use xen_core::Vec2;
use rayon::prelude::*;

/// Faces filled with their colour at `opacity`, black outlines a pixel wide over them, on nothing. RGBA rows from the top. `sizes` are the
/// corner counts of the faces, `colors` a colour for each.
pub fn draw(w: usize, h: usize, uv: &[Vec2], sizes: &[usize], colors: &[[f32; 3]], opacity: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4]; if w == 0 || h == 0 { return out; } let mut faces = vec![]; let mut at = 0;
    for (&n, c) in sizes.iter().zip(colors) { let p: Vec<Vec2> = uv[at.min(uv.len())..(at + n).min(uv.len())].iter().map(|p| Vec2::new(p.x * w as f32, (1.0 - p.y) * h as f32)).collect(); at += n; if p.len() < 2 || p.iter().any(|p| !p.is_finite()) { continue; } let (a, b) = p.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y))); faces.push((a, b, p, *c)); }
    let band = 32; let mut lists: Vec<Vec<u32>> = vec![vec![]; h.div_ceil(band)]; let last = lists.len() as f32 - 1.0;
    for (i, f) in faces.iter().enumerate() { let (a, b) = ((f.0 - 1.0) / band as f32, (f.1 + 1.0) / band as f32); if b < 0.0 || a > last + 1.0 { continue; } for l in &mut lists[a.clamp(0.0, last) as usize..=b.clamp(0.0, last) as usize] { l.push(i as u32); } }
    out.par_chunks_mut(w * 4 * band).zip(&lists).enumerate().for_each(|(k, (rows, list))| {
        let n = rows.len() / 4; let mut fill = vec![[0.0f32; 4]; n]; let mut ink = vec![0.0f32; n]; let mut xs: Vec<f32> = vec![];
        for &f in list { let (_, _, p, c) = &faces[f as usize]; for row in 0..n / w {
            let y = (k * band + row) as f32 + 0.5; xs.clear(); for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); if (a.y > y) != (b.y > y) { xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)); } } xs.sort_unstable_by(f32::total_cmp);
            for s in xs.as_chunks::<2>().0.iter() { for x in (s[0] - 0.5).ceil().max(0.0) as usize..((s[1] - 0.5).ceil().max(0.0) as usize).min(w) { let d = &mut fill[row * w + x]; let a = opacity + d[3] * (1.0 - opacity); if a > 0.0 { for i in 0..3 { d[i] = (c[i] * opacity + d[i] * d[3] * (1.0 - opacity)) / a; } d[3] = a; } } }
            for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); if y < a.y.min(b.y) - 1.0 || y > a.y.max(b.y) + 1.0 { continue; } let e = b - a; let l = e.length_squared();
                // Where the line passes within a pixel of this row.
                let (mut lo, mut hi) = (a.x.min(b.x) - 1.0, a.x.max(b.x) + 1.0); if e.y.abs() > 1e-6 { let m = a.x + (y - a.y) / e.y * e.x; let r = (l.sqrt() / e.y.abs()).max(1.0) + 1.0; lo = lo.max(m - r); hi = hi.min(m + r); }
                for x in lo.floor().max(0.0) as usize..(hi.ceil().max(0.0) as usize).min(w) { let q = Vec2::new(x as f32 + 0.5, y); let t: f32 = if l > 0.0 { ((q - a).dot(e) / l).clamp(0.0, 1.0) } else { 0.0 }; let v: f32 = (1.0 - (q - a - e * t).length()).clamp(0.0, 1.0); let d = &mut ink[row * w + x]; *d = d.max(v); } }
        } }
        for (o, (f, i)) in rows.as_chunks_mut::<4>().0.iter_mut().zip(fill.iter().zip(&ink)) { let a = i + f[3] * (1.0 - i); if a > 0.0 { for c in 0..3 { o[c] = (f[c].clamp(0.0, 1.0) * f[3] * (1.0 - i) / a * 255.0).round() as u8; } o[3] = (a * 255.0).round() as u8; } }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_square_is_filled_and_outlined() {
        let s = [Vec2::new(0.25, 0.25), Vec2::new(0.75, 0.25), Vec2::new(0.75, 0.75), Vec2::new(0.25, 0.75)]; let p = draw(64, 64, &s, &[4], &[[1.0, 0.0, 0.0]], 0.5); let at = |x: usize, y: usize| { let i = (y * 64 + x) * 4; [p[i], p[i + 1], p[i + 2], p[i + 3]] };
        assert_eq!(at(32, 32), [255, 0, 0, 128]); assert_eq!(at(2, 2), [0; 4]); let e = at(16, 32); assert!(e[3] > 150 && e[0] < 128, "{e:?}");
        assert!(draw(8, 8, &[Vec2::NAN; 4], &[4], &[[1.0; 3]], 1.0).iter().all(|x| *x == 0));
    }
}
