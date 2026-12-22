//! Light under the skin: random walks through the object (Christensen 2015, guided after Krivanek and d'Eon 2014) and Burley's
//! diffusion profile on a disk. Follows Cycles' subsurface kernels (Apache-2.0).
use crate::{bvh::*, math::*, path::dim, rng::Rng, scene::*};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use xen_shade::{Closure, Hit, flag, kind};

fn local(s: &Prepared, inst: u32, r: &Ray, skip: u32) -> Option<Found> {
    let i = &s.insts[inst as usize]; let l = Ray { o: i.to_local.transform_point3(r.o), d: i.to_local.transform_vector3(r.d), ..*r }; let mut best = None;
    intersect(i.tree(), &l, |h| { if h.prim == skip { return Reply::Ignore; } best = Some(Found { t: h.t, u: h.u, v: h.v, inst, prim: h.prim }); Reply::Keep }); best
}
/// Where the light comes out, the direction that looks at that spot from outside, and the new throughput.
pub fn scatter(s: &Prepared, h: &Hit, c: &Closure, n: Vec3, thr: Vec3, rng: &Rng) -> Option<(Found, Vec3, Vec3)> { if c.kind == kind::BSSRDF_BURLEY { disk_walk(s, h, c, thr, rng) } else { random_walk(s, h, c, n, thr, rng) } }

/// Visible normals of a GGX surface (Heitz 2018), in the frame of the normal.
fn visible_normal(i: Vec3, a: f32, r: Vec2) -> Vec3 {
    let v = Vec3::new(a * i.x, a * i.y, i.z).normalize(); let l = v.x * v.x + v.y * v.y; let t1 = if l > 1e-14 { Vec3::new(-v.y, v.x, 0.0) / l.sqrt() } else { Vec3::X }; let t2 = v.cross(t1);
    let p = disk(r); let k = 0.5 * (1.0 + v.z); let y = (1.0 - k) * safe_sqrt(1.0 - p.x * p.x) + k * p.y; let n = t1 * p.x + t2 * y + v * safe_sqrt(1.0 - p.x * p.x - y * y); Vec3::new(a * n.x, a * n.y, n.z.max(1e-7)).normalize()
}
fn entry(h: &Hit, c: &Closure, mut r: Vec2) -> Option<Vec3> {
    if c.kind == kind::BSSRDF_RANDOM_WALK_SKIN { if r.x < 0.5 { r.x *= 2.0; return Some(cos_hemisphere(-c.normal, r).0); } r.x = 2.0 * (r.x - 0.5); }
    let (z, i) = (c.normal, h.incoming); let ci = z.dot(i); if ci <= 0.0 { return None; } let (x, y) = ortho(z); let m = visible_normal(Vec3::new(x.dot(i), y.dot(i), ci), c.alpha_x.max(1e-4), r); let m = x * m.x + y * m.y + z * m.z;
    let eta = 1.0 / c.ior.max(1.0); let cm = m.dot(i); let k = eta * cm - safe_sqrt(1.0 - eta * eta * (1.0 - cm * cm)).max(1e-7); Some((m * k - i * eta).normalize())
}
/// Single scattering albedo that gives the wanted surface colour, for a whole walk with anisotropy g; and extinction.
fn invert(albedo: f32, radius: f32, g: f32) -> (f32, f32) {
    let poly = |k: [f32; 8]| k.iter().rev().fold(0.0, |a, c| a * g + c); let ex = |a: f32, b: f32, k: [f32; 8]| a + b * poly(k).exp();
    let a = poly([1.826_052_4, -1.284_510_6, -1.799_046_3, 9.193_933, -22.821_558, 32.023_487, -23.626_48, 7.210_67]);
    let b = ex(4.985_112, 0.127_355_96, [0.0, 31.149_158, -201.847_02, 841.576, -2_018.092_9, 2_731.715_6, -1_935.414_2, 559.009_05]);
    let c = poly([1.096_861, -0.394_704_07, 1.052_581_2, -8.839_637, 28.864_323, -46.880_29, 38.540_283, -12.718_104]);
    let d = poly([0.496_310_2, 0.360_146_58, -2.151_393, 17.889_69, -55.298_4, 82.065_98, -58.510_6, 15.847_829_5]);
    let e = ex(4.231_903, 0.003_106_039_5, [0.0, 76.731_625, -594.356_8, 2_448.883_4, -5_576.685_3, 7_116.601_7, -4_763.544_7, 1_303.531_8]);
    let f = poly([2.406_03, -2.518_148_4, 9.184_949, -79.219_17, 259.082_86, -403.613_8, 302.857_12, -87.437_05]);
    let k = albedo.max(0.0).powf(0.25); let al = (1.0 - k) * a * (b * albedo).atan().max(0.0).powf(c) + k * d * (e * albedo).atan().max(0.0).powf(f); (al.clamp(0.0, 0.999_999), 1.0 / radius.max(1e-16) / (1.0 - g))
}
fn henyey(c: f32, g: f32) -> f32 { let k = 1.0 + g * g - 2.0 * g * c; (1.0 - g * g) / (4.0 * PI * k * k.max(1e-12).sqrt()) }
fn turn(d: Vec3, c: f32, u: f32) -> Vec3 { let (a, b) = ortho(d); let s = safe_sqrt(1.0 - c * c); let (sp, cp) = (TAU * u).sin_cos(); a * (s * cp) + b * (s * sp) + d * c }
fn vexp(v: Vec3) -> Vec3 { Vec3::new(v.x.exp(), v.y.exp(), v.z.exp()) }

fn random_walk(s: &Prepared, h: &Hit, c: &Closure, n: Vec3, mut thr: Vec3, rng: &Rng) -> Option<(Found, Vec3, Vec3)> {
    let mut d = entry(h, c, rng.get2(dim::SSS_BSDF))?; if h.ng.dot(d) >= 0.0 { return None; } let g = c.param; let (mut sigma_t, mut alpha) = (Vec3::ZERO, Vec3::ZERO);
    if c.kind == kind::BSSRDF_RANDOM_WALK {
        // van de Hulst's similarity relation.
        for i in 0..3 { let a = c.c1[i]; let q = sqr(4.20863 * a - (9.59217 + 41.6808 * a + 17.7126 * a * a).sqrt() + 4.09712); alpha[i] = ((1.0 - q) / (1.0 - g * q)).clamp(0.0, 0.999_999); sigma_t[i] = 1.0 / c.c0[i].max(1e-16); }
    } else { for i in 0..3 { (alpha[i], sigma_t[i]) = invert(c.c1[i], c.c0[i], g); } }
    thr = safe_div(thr, c.c1); for i in 0..3 { if alpha[i] < 0.2 { thr[i] *= alpha[i] / 0.2; alpha[i] = 0.2; } }
    let sigma_s = sigma_t * alpha; let am = max3(alpha); let v = 1.0 / (1.0 - am.powf(2.44294 - 0.0215813 * am + 0.578637 / am)).max(1e-20).sqrt(); if v <= 1.0 { return None; } let plog = ((v + 1.0) / (v - 1.0)).ln(); let guide = |c: f32| 1.0 / ((v - c) * plog);
    let mut rng = *rng; rng.scramble(0xdeadbeef); let guided = 1.0 - 0.5f32.max(g.abs().powf(0.125)); let ss2 = sigma_s * (1.0 - g); let st2 = sigma_t - sigma_s + ss2; let from = h.position; let mut at = from; let mut far = None;
    for bounce in 0..256 {
        rng.next_bounce(); let (g, guided, ss, st) = if bounce <= 9 { (g, guided, sigma_s, sigma_t) } else { (0.0, 0.75, ss2, st2) };
        let w = (thr * alpha).abs(); let sum = w.element_sum(); let pick = if sum > 0.0 { w / sum } else { Vec3::splat(1.0 / 3.0) }; let x = rng.get1(dim::SSS_CHANNEL); let ch = if x < pick.x { 0 } else if x < pick.x + pick.y { 1 } else { 2 }; let mut st1 = st[ch]; let (mut fwd, mut back, mut fs, mut bs, mut bf) = (0.0, 0.0, 1.0, 1.0, 0.0);
        if bounce > 0 {
            let use_guide = rng.get1(dim::SSS_GUIDE) < guided; let mut reverse = false; if let Some(l) = far { let l: f32 = l; let x = (at - from).dot(-n).clamp(0.0, l.max(0.0)); bf = 1.0 / (1.0 + ((l - 2.0 * x) / v).exp()); reverse = rng.get1(dim::SSS_SIDE) < bf; }
            let r = rng.get2(dim::SSS_BSDF); let (ct, new) = if use_guide { let c = v - (v + 1.0) * (-r.x * plog).exp(); let c = if reverse { -c } else { c }; (c, turn(n, c, r.y)) } else { let c = if g.abs() < 1e-3 { 1.0 - 2.0 * r.x } else { let k = (1.0 - g * g) / (1.0 - g + 2.0 * g * r.x); (1.0 + g * g - k * k) / (2.0 * g) }.clamp(-1.0, 1.0); let q = turn(d, c, r.y); (q.dot(n), q) };
            let hg = henyey(d.dot(new), g); d = new.normalize(); fwd = guide(ct) / (TAU * hg); back = guide(-ct) / (TAU * hg); fs = 1.0 - ct / v; bs = 1.0 + ct / v; if use_guide { st1 *= if reverse { bs } else { fs }; }
        }
        let mut t = -(1.0 - rng.get1(dim::SSS_DISTANCE)).ln() / st1; let tmax = if bounce == 0 { t.max(10.0 / st.min_element()) } else { t }; let f = local(s, h.instance, &Ray { o: at, d, tmin: 0.0, tmax }, if bounce == 0 { h.prim } else { NONE });
        if bounce == 0 && let Some(f) = &f { far = Some((at + d * f.t - from).dot(-n)); } let f = f.filter(|f| f.t < t || bounce > 0); if let Some(f) = &f { t = f.t; } at += d * t;
        let pdf = |k: f32| { let q = vexp(-st * (k * t)); if f.is_some() { q } else { st * k * q } }; let tr = vexp(-st * t); let mut p = pdf(1.0);
        if bounce > 0 { let mut q = pdf(fs) * fwd; if far.is_some() { q = q * (1.0 - bf) + pdf(bs) * (back * bf); } p = p * (1.0 - guided) + q * guided; }
        let den = pick.dot(p); if den.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) { return None; } thr *= if f.is_some() { tr } else { ss * tr } / den; if let Some(f) = f { return Some((f, -d, thr)); } if max3(thr) < 1e-6 { return None; }
    }
    None
}

/// Burley's profile: density over the disk for mean free path d.
fn burley(d: f32, r: f32) -> f32 { if d <= 0.0 || r <= 0.0 || r >= 16.0 * d { return 0.0; } let e = (-r / (3.0 * d)).exp(); (e * e * e + e) / (4.0 * d) / 0.996_379 }
fn disk_walk(s: &Prepared, h: &Hit, c: &Closure, thr: Vec3, rng: &Rng) -> Option<(Found, Vec3, Vec3)> {
    let q = rng.get2(dim::SSS_DISK); let (axes, chance, u) = probe_axes(h.ng, q.y); let rad = c.c0; let on: Vec<f32> = rad.to_array().into_iter().filter(|r| *r > 0.0).collect(); if on.is_empty() { return None; }
    let x = q.x * on.len() as f32; let k = (x as usize).min(on.len() - 1); let d = on[k]; let xi = (x - k as f32) * 0.996_379; let mut r = if xi <= 0.9 { (xi * xi * 2.4).exp() - 1.0 } else { 15.0 };
    for _ in 0..10 { let e = (-r / 3.0f32).exp(); let e3 = e * e * e; let f = 1.0 - 0.25 * e3 - 0.75 * e - xi; let g = 0.25 * (e3 + e); if f.abs() < 1e-6 || g == 0.0 { break; } r = (r - f / g).max(0.0); }
    let r = r * d; let height = safe_sqrt(sqr(16.0 * d) - r * r); let (sp, cp) = (TAU * u).sin_cos(); let o = h.position + axes[0] * height + (axes[1] * cp + axes[2] * sp) * r; let i = &s.insts[h.instance as usize]; let l = Ray { o: i.to_local.transform_point3(o), d: i.to_local.transform_vector3(-axes[0]), tmin: 0.0, tmax: 2.0 * height };
    let eval = |x: f32| Vec3::new(burley(rad.x, x), burley(rad.y, x), burley(rad.z, x)); let pdf = eval(r).element_sum() / on.len() as f32; if pdf <= 0.0 { return None; }
    let mut hits = vec![]; intersect(i.tree(), &l, |f| { hits.push(f); Reply::Ignore }); hits.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.prim.cmp(&b.prim)));
    let back = if h.flags & flag::BACKFACING != 0 { -1.0 } else { 1.0 }; let w: Vec<(Vec3, Vec3)> = hits.iter().map(|f| { let q = s.surface(h.instance, f.prim, f.u, f.v); let a = [0, 1, 2].map(|j| chance[j] * axes[j].dot(q.ng).abs()); (eval(q.position.distance(h.position)) * (a[0] / a.iter().map(|x| x * x).sum::<f32>().max(1e-20) / pdf), q.ng * back) }).collect();
    let sum: f32 = w.iter().map(|x| avg(x.0)).sum(); if sum <= 0.0 { return None; } let mut x = rng.get1(dim::SSS_PICK) * sum; for (f, (w, n)) in hits.iter().zip(&w) { let k = avg(*w); if x < k { return Some((Found { t: f.t, u: f.u, v: f.v, inst: h.instance, prim: f.prim }, -*n, thr * *w * (sum / k))); } x -= k; } None
}
