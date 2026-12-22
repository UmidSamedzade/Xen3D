//! Computes src/tables.bin: directional albedos of GGX lobes, the share of F90 in them, thin film sensitivities, and the sheen fit
//! measured by tests/fixtures/make_sheen.py. Run: cargo run --release -p xen-shade --example tables
#![allow(clippy::chunks_exact_to_as_chunks)]
use rayon::prelude::*;
/// CIE 1931 colour matching functions, 380 to 780 nm by 5, as in Cycles (Apache-2.0).
const CIE: [[f64; 3]; 81] = [[0.0014, 0.0, 0.0065], [0.0022, 0.0001, 0.0105], [0.0042, 0.0001, 0.0201], [0.0076, 0.0002, 0.0362], [0.0143, 0.0004, 0.0679], [0.0232, 0.0006, 0.1102], [0.0435, 0.0012, 0.2074], [0.0776, 0.0022, 0.3713], [0.1344, 0.004, 0.6456], [0.2148, 0.0073, 1.0391], [0.2839, 0.0116, 1.3856], [0.3285, 0.0168, 1.623], [0.3483, 0.023, 1.7471], [0.3481, 0.0298, 1.7826], [0.3362, 0.038, 1.7721], [0.3187, 0.048, 1.7441], [0.2908, 0.06, 1.6692], [0.2511, 0.0739, 1.5281], [0.1954, 0.091, 1.2876], [0.1421, 0.1126, 1.0419], [0.0956, 0.139, 0.813], [0.058, 0.1693, 0.6162], [0.032, 0.208, 0.4652], [0.0147, 0.2586, 0.3533], [0.0049, 0.323, 0.272], [0.0024, 0.4073, 0.2123], [0.0093, 0.503, 0.1582], [0.0291, 0.6082, 0.1117], [0.0633, 0.71, 0.0782], [0.1096, 0.7932, 0.0573], [0.1655, 0.862, 0.0422], [0.2257, 0.9149, 0.0298], [0.2904, 0.954, 0.0203], [0.3597, 0.9803, 0.0134], [0.4334, 0.995, 0.0087], [0.5121, 1.0, 0.0057], [0.5945, 0.995, 0.0039], [0.6784, 0.9786, 0.0027], [0.7621, 0.952, 0.0021], [0.8425, 0.9154, 0.0018], [0.9163, 0.87, 0.0017], [0.9786, 0.8163, 0.0014], [1.0263, 0.757, 0.0011], [1.0567, 0.6949, 0.001], [1.0622, 0.631, 0.0008], [1.0456, 0.5668, 0.0006], [1.0026, 0.503, 0.0003], [0.9384, 0.4412, 0.0002], [0.8544, 0.381, 0.0002], [0.7514, 0.321, 0.0001], [0.6424, 0.265, 0.0], [0.5419, 0.217, 0.0], [0.4479, 0.175, 0.0], [0.3608, 0.1382, 0.0], [0.2835, 0.107, 0.0], [0.2187, 0.0816, 0.0], [0.1649, 0.061, 0.0], [0.1212, 0.0446, 0.0], [0.0874, 0.032, 0.0], [0.0636, 0.0232, 0.0], [0.0468, 0.017, 0.0], [0.0329, 0.0119, 0.0], [0.0227, 0.0082, 0.0], [0.0158, 0.0057, 0.0], [0.0114, 0.0041, 0.0], [0.0081, 0.0029, 0.0], [0.0058, 0.0021, 0.0], [0.0041, 0.0015, 0.0], [0.0029, 0.001, 0.0], [0.002, 0.0007, 0.0], [0.0014, 0.0005, 0.0], [0.001, 0.0004, 0.0], [0.0007, 0.0002, 0.0], [0.0005, 0.0002, 0.0], [0.0003, 0.0001, 0.0], [0.0002, 0.0001, 0.0], [0.0002, 0.0001, 0.0], [0.0001, 0.0, 0.0], [0.0001, 0.0, 0.0], [0.0001, 0.0, 0.0], [0.0, 0.0, 0.0]];
const N: usize = 1 << 14;

fn dielectric(ci: f64, eta: f64) -> (f64, f64) { let c = ci.abs(); let g = eta * eta - 1.0 + c * c; if g <= 0.0 { return (1.0, 0.0); } let g = g.sqrt(); let a = (g - c) / (g + c); let b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0); (0.5 * a * a * (1.0 + b * b), -g / eta) }
fn lambda(a2: f64, z: f64) -> f64 { (((1.0 + a2 * (1.0 / (z * z) - 1.0)).sqrt()) - 1.0) / 2.0 }
/// Averages over visible GGX normals: f(cos between view and normal, reflected G2/G1, refracted G2/G1 for `eta`).
fn over(rough: f64, mu: f64, eta: f64, mut f: impl FnMut(f64, f64, f64)) {
    let (r, mu) = (rough.max(1e-4), mu.max(1e-4)); let a = r * r; let a2 = a * a; let wi = [(1.0 - mu * mu).max(0.0).sqrt(), 0.0, mu]; let li = lambda(a2, mu);
    for i in 0..N {
        // A low-discrepancy pair (Roberts' R2) and the cap sampling of Dupuy and Benyoub.
        let u = (0.5 + (i as f64 + 1.0) * 0.754_877_666_246_692_7).fract(); let v = (0.5 + (i as f64 + 1.0) * 0.569_840_290_998_053_2).fract(); let s = [wi[0] * a, 0.0, wi[2]]; let l = (s[0] * s[0] + s[2] * s[2]).sqrt(); let s = [s[0] / l, 0.0, s[2] / l];
        let phi = std::f64::consts::TAU * u; let z = (1.0 - v) * (1.0 + s[2]) - s[2]; let q = (1.0 - z * z).max(0.0).sqrt(); let h = [(q * phi.cos() + s[0]) * a, q * phi.sin() * a, (z + s[2]).max(0.0)]; let k = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt(); if k <= 0.0 { continue; } let h = [h[0] / k, h[1] / k, h[2] / k];
        let c = wi[0] * h[0] + wi[2] * h[2]; if c <= 0.0 { f(0.0, 0.0, 0.0); continue; } let zr = 2.0 * c * h[2] - wi[2]; let gr = if zr > 0.0 { (1.0 + li) / (1.0 + li + lambda(a2, zr)) } else { 0.0 };
        let (fr, ct) = dielectric(c, eta); let gt = if fr < 1.0 { let zt = (c / eta + ct) * h[2] - wi[2] / eta; if zt < 0.0 { (1.0 + li) / (1.0 + li + lambda(a2, -zt)) } else { 0.0 } } else { 0.0 }; f(c, gr, gt);
    }
}

fn main() {
    let grid = |n: usize| (0..n * n).map(move |i| ((i % n) as f64 / (n - 1) as f64, (i / n) as f64 / (n - 1) as f64)); let ior = |z: f64| { let z = z.min(0.99); (1.0 + z * z) / (1.0 - z * z) };
    let mean = |t: &[f64], n: usize| -> Vec<f64> { (0..n).map(|x| { let e = |y: usize| t[y * n + x]; (0..n - 1).map(|y| { let (a, b) = (y as f64 / (n - 1) as f64, (y + 1) as f64 / (n - 1) as f64); let d = b - a; let (p, q) = (e(y), e(y + 1)); 2.0 * d * (a * p + (a * (q - p) + d * p) / 2.0 + d * (q - p) / 3.0) }).sum() }).collect() };
    let mut out: Vec<f64> = CIE.iter().flatten().copied().collect();
    let e: Vec<f64> = grid(32).collect::<Vec<_>>().par_iter().map(|&(r, m)| { let mut s = 0.0; over(r, m, 1.5, |_, g, _| s += g); s / N as f64 }).collect(); let avg = mean(&e, 32); out.extend(e); out.extend(avg);
    let cube = |f: &(dyn Fn(f64, f64, f64) -> f64 + Sync)| -> Vec<f64> { (0..4096usize).into_par_iter().map(|i| f((i % 16) as f64 / 15.0, (i / 16 % 16) as f64 / 15.0, (i / 256) as f64 / 15.0)).collect() };
    for inv in [false, true] {
        let t = cube(&|r, m, z| { let n = if inv { 1.0 / ior(z) } else { ior(z) }; let mut s = 0.0; over(r, m, n, |c, g, t| { let f = dielectric(c, n).0; s += f * g + (1.0 - f) * t; }); s / N as f64 });
        let a: Vec<f64> = t.chunks(256).flat_map(|t| mean(t, 16)).collect(); out.extend(t); out.extend(a);
    }
    out.extend(cube(&|r, m, z| { let n = ior(z).max(1.0 + 1e-6); let f0 = ((n - 1.0) / (n + 1.0)).powi(2); let (mut s, mut w) = (0.0, 0.0); over(r, m, n, |c, g, _| { s += g * ((dielectric(c, n).0 - f0) / (1.0 - f0)).clamp(0.0, 1.0); w += g; }); s / w.max(1e-30) }));
    out.extend(cube(&|r, m, z| { let p = 5.0 * (1.0 - z.max(1e-3)) / z.max(1e-3); let (mut s, mut w) = (0.0, 0.0); over(r, m, 1.5, |c, g, _| { s += g * (1.0 - c).max(0.0).powf(p); w += g; }); s / w.max(1e-30) }));
    let sheen = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sheen_ltc.bin")).expect("run make_sheen.py first"); out.extend(sheen.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64));
    // Rec.709 response to cos and -sin of the phase against the path difference over 0..60 um.
    let m = [[3.240_969_941_9, -1.537_383_177_6, -0.498_610_760_3], [-0.969_243_636_3, 1.875_967_501_5, 0.041_555_057_4], [0.055_630_079_7, -0.203_976_958_9, 1.056_971_514_2]];
    for part in 0..2 { for ch in m { let s: Vec<f64> = CIE.iter().map(|c| c[0] * ch[0] + c[1] * ch[1] + c[2] * ch[2]).collect(); let total: f64 = s.iter().sum(); for j in 0..512 { let k = j as f64 * 60_000.0 / 511.0; out.push(s.iter().enumerate().map(|(i, s)| { let p = k / (380.0 + 5.0 * i as f64); s * if part == 0 { p.cos() } else { -p.sin() } }).sum::<f64>() / total); } } }
    assert_eq!(out.len(), xen_shade::generated::TABLE_LEN as usize); let bytes: Vec<u8> = out.iter().flat_map(|x| (*x as f32).to_le_bytes()).collect(); std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/tables.bin"), bytes).expect("write tables.bin"); println!("{} numbers", out.len());
}
