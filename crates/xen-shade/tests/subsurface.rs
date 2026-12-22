//! Settings of the subsurface lobes against Blender 5.2.1 (tests/fixtures/make_subsurface.py). Blender does not show them, but light that fades across
//! the edge of a shadow depends on all of them, so this lets light wander through a flat slab with what the shader gives and compares the picture.
//! The way in, the phase function and the change from surface colour to scattering follow Cycles' kernel (Apache-2.0).
#[path = "common/fixture.rs"]
mod fixture;
use fixture::*;
use std::f32::consts::{PI, TAU};
use xen_core::{glam::{Vec2, Vec3}, nodes::NodeTree, Document};
use xen_shade::*;

struct Dice(u64);
impl Dice { fn one(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / 16_777_216.0 } fn two(&mut self) -> Vec2 { Vec2::new(self.one(), self.one()) } }
fn turn(d: Vec3, c: f32, u: f32) -> Vec3 { let a = d.any_orthonormal_vector(); let b = d.cross(a); let s = (1.0 - c * c).max(0.0).sqrt(); a * (s * (TAU * u).cos()) + b * (s * (TAU * u).sin()) + d * c }
/// A normal of the rough surface as seen from `i` (Heitz 2018).
fn facet(i: Vec3, a: f32, r: Vec2) -> Vec3 {
    let v = Vec3::new(a * i.x, a * i.y, i.z).normalize(); let l = v.x.hypot(v.y); let t1 = if l > 1e-7 { Vec3::new(-v.y, v.x, 0.0) / l } else { Vec3::X }; let t2 = v.cross(t1); let (q, phi) = (r.x.sqrt(), TAU * r.y); let (x, mut y) = (q * phi.cos(), q * phi.sin()); let s = 0.5 * (1.0 + v.z);
    y = (1.0 - s) * (1.0 - x * x).sqrt() + s * y; let n = t1 * x + t2 * y + v * (1.0 - x * x - y * y).max(0.0).sqrt(); Vec3::new(a * n.x, a * n.y, n.z.max(1e-7)).normalize()
}
/// Single scattering albedo and extinction for channel `k`.
fn medium(c: &Closure, k: usize) -> (f32, f32) {
    let (color, g, radius) = (c.c1[k], c.param, c.c0[k]);
    if c.kind == kind::BSSRDF_RANDOM_WALK { let q = (4.20863 * color - (9.59217 + 41.6808 * color + 17.7126 * color * color).sqrt() + 4.09712).powi(2); return (((1.0 - q) / (1.0 - g * q)).clamp(0.0, 0.999_999), 1.0 / radius); }
    let p = |k: [f64; 8]| k.iter().rev().fold(0.0, |s, c| s * g as f64 + c); let x = color as f64;
    let a = p([1.8260523782, -1.28451056436, -1.79904629312, 9.19393289202, -22.8215585862, 32.0234874259, -23.6264803333, 7.21067002658]); let b = 4.98511194385 + 0.127355959438 * p([0.0, 31.1491581433, -201.847017512, 841.576016723, -2018.09288505, 2731.71560286, -1935.41424244, 559.009054474]).exp();
    let c = p([1.09686102424, -0.394704063468, 1.05258115941, -8.83963712726, 28.8643230661, -46.8802913581, 38.5402837518, -12.7181042538]); let d = p([0.496310210422, 0.360146581622, -2.15139309747, 17.8896899217, -55.2984010333, 82.065982243, -58.5106008578, 15.8478295021]);
    let e = 4.23190299701 + 0.00310603949088 * p([0.0, 76.7316253952, -594.356773233, 2448.8834203, -5576.68528998, 7116.60171912, -4763.54467887, 1303.5318055]).exp(); let f = p([2.40602999408, -2.51814844609, 9.18494908356, -79.2191708682, 259.082868209, -403.613804597, 302.85712436, -87.4370473567]);
    let s = x.powf(0.25); let alpha = (1.0 - s) * a * (b * x).atan().powf(c) + s * d * (e * x).atan().powf(f); (alpha.clamp(0.0, 0.999_999) as f32, 1.0 / radius / (1.0 - g))
}
/// Where, along x, light seen at x = 0 came in, and how much of it.
fn walks(c: &Closure, k: usize, incoming: Vec3, n: usize, dice: &mut Dice) -> Vec<(f32, f32)> {
    let mut found = vec![]; if c.weight[k] == 0.0 { return found; }
    if c.kind == kind::BSSRDF_BURLEY {
        let a = c.c1[k]; let d = c.c0[k] / (1.9 - a + 3.5 * (a - 0.8).powi(2));
        while found.len() < n { let wide = if dice.one() < 0.25 { d } else { 3.0 * d }; let r = -(1.0 - dice.one()).ln() * wide; if r < 16.0 * d { found.push((r * (TAU * dice.one()).cos(), c.weight[k])); } } return found;
    }
    let (alpha, sigma) = medium(c, k); assert!(alpha > 0.2); let g0 = c.param; let thinner = 1.0 - alpha + alpha * (1.0 - g0);
    for _ in 0..n {
        let mut d = if c.kind == kind::BSSRDF_RANDOM_WALK_SKIN && dice.one() < 0.5 { let r = dice.two(); turn(-Vec3::Z, r.x.sqrt(), r.y) } else { let m = facet(incoming, c.alpha_x, dice.two()); let (e, cm) = (1.0 / c.ior, m.dot(incoming)); m * (e * cm - (1.0 - e * e * (1.0 - cm * cm)).sqrt()) - incoming * e };
        if d.z >= 0.0 { continue; } let mut at = Vec3::ZERO; let mut w = c.weight[k] / c.c1[k];
        for bounce in 0..256 {
            // After ten turns Cycles goes on with an even phase function and a thinner medium that spreads light alike.
            let (g, s, a) = if bounce <= 9 { (g0, sigma, alpha) } else { (0.0, sigma * thinner, alpha * (1.0 - g0) / thinner) };
            if bounce > 0 { let r = dice.two(); let q = if g.abs() < 1e-3 { 1.0 - 2.0 * r.x } else { (1.0 + g * g - ((1.0 - g * g) / (1.0 - g + 2.0 * g * r.x)).powi(2)) / (2.0 * g) }; d = turn(d, q.clamp(-1.0, 1.0), r.y).normalize(); }
            at += d * (-(1.0 - dice.one()).ln() / s); if at.z >= 0.0 { let back = at - d * (at.z / d.z); found.push((back.x, w)); break; } w *= a; if w < 1e-4 { break; }
        }
    }
    found
}
#[test]
fn subsurface_settings_match_blender() {
    let f = load("subsurface"); let (width, half, tilt) = (f.points, f.meta["half"].as_f64().unwrap() as f32, f.meta["tilt"].as_f64().unwrap() as f32); let incoming = Vec3::new(tilt.sin(), 0.0, tilt.cos()); let mut dice = Dice(0x9e37_79b9_7f4a_7c15); let n = 60_000; let mut bad = vec![]; let mut worst = 0.0f32;
    for (j, c) in f.meta["cases"].as_array().unwrap().iter().enumerate() {
        let mut t = NodeTree::default(); let k = node(&mut t, c); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&k, 0, &o, 0).unwrap(); let p = surface(&mut Document::new(), t); let mut h = hit(0); h.incoming = incoming; let mut out = Closures::default(); eval(&p, &h, &Params { f: &f, program: &p }, &mut out);
        let want = &f.data[j * width * 6..][..width * 6]; let list = &out.list[..out.count as usize]; let label = format!("{} {} {}", c["node"], c["props"], c["inputs"]); let through: Vec<&Closure> = list.iter().filter(|c| c.kind >= kind::BSSRDF_BURLEY).collect(); assert!(!through.is_empty(), "{label}");
        // The colour pass holds the weights of these lobes and of plain diffuse, without any noise. Principled's
        // differ by up to 6e-4, as Blender's table for the layer above was sampled and ours integrated.
        let color: Vec3 = list.iter().filter(|c| c.kind >= kind::BSSRDF_BURLEY || c.kind == kind::DIFFUSE).map(|c| c.weight).sum(); for k in 0..3 { if (color[k] - want[width * 3 + k]).abs() > 1e-3 { bad.push(format!("{label}: weight {k} is {} and in Blender {}", color[k], want[width * 3 + k])); } }
        let plain = bsdf::eval_all(&out, &h, Vec3::Z, u32::MAX).value * PI; let found: Vec<Vec<(f32, f32)>> = (0..3).map(|k| through.iter().flat_map(|c| walks(c, k, incoming, n, &mut dice)).collect()).collect(); assert_eq!(through.len(), 1);
        for i in 0..width {
            // A pixel is the mean over its width, as Cycles' box filter gives.
            let x = ((2 * i + 1) as f32 / width as f32 - 1.0) * half / tilt.cos(); let wide = 2.0 * half / tilt.cos() / width as f32;
            for k in 0..3 { let got = found[k].iter().map(|q| ((0.5 - (x + q.0) / wide).clamp(0.0, 1.0) * q.1) as f64).sum::<f64>() as f32 / n as f32 + if x < 0.0 { plain[k] } else { 0.0 }; let b = want[i * 3 + k]; let d = (got - b).abs(); worst = worst.max(d); if d > 0.012 { bad.push(format!("{label}: at {x:.2} channel {k} gives {got:.4} and Blender {b:.4}")); } }
        }
    }
    println!("worst difference {worst:.4}"); assert!(bad.is_empty(), "{}:\n{}", bad.len(), bad.join("\n"));
}
