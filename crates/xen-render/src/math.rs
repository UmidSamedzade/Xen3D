//! Small vector and sampling helpers. The mappings follow Cycles' kernel/sample/mapping.h (Apache-2.0).
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

#[inline] pub fn sqr(x: f32) -> f32 { x * x }
#[inline] pub fn safe_sqrt(x: f32) -> f32 { x.max(0.0).sqrt() }
#[inline] pub fn avg(v: Vec3) -> f32 { (v.x + v.y + v.z) / 3.0 }
#[inline] pub fn max3(v: Vec3) -> f32 { v.x.max(v.y).max(v.z) }
#[inline] pub fn lum(v: Vec3) -> f32 { v.dot(Vec3::new(0.2126729, 0.7151522, 0.072175)) }
#[inline] pub fn safe_div(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(if b.x != 0.0 { a.x / b.x } else { 0.0 }, if b.y != 0.0 { a.y / b.y } else { 0.0 }, if b.z != 0.0 { a.z / b.z } else { 0.0 }) }
#[inline] pub fn finite(v: Vec3) -> Vec3 { if v.is_finite() { v } else { Vec3::ZERO } }
#[inline] pub fn smoothstep(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }
#[inline] pub fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

/// Two unit vectors perpendicular to `n` and to each other.
#[inline]
pub fn ortho(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.x != n.y || n.x != n.z { Vec3::new(n.z - n.y, n.x - n.z, n.y - n.x) } else { Vec3::new(n.z - n.y, n.x + n.z, -n.y - n.x) }.normalize();
    (a, n.cross(a))
}
pub fn disk(r: Vec2) -> Vec2 {
    let (a, b) = (2.0 * r.x - 1.0, 2.0 * r.y - 1.0);
    if a == 0.0 && b == 0.0 { return Vec2::ZERO; }
    let (r, phi) = if a * a > b * b { (a, FRAC_PI_4 * (b / a)) } else { (b, FRAC_PI_2 - FRAC_PI_4 * (a / b)) };
    Vec2::new(r * phi.cos(), r * phi.sin())
}
pub fn cos_hemisphere(n: Vec3, r: Vec2) -> (Vec3, f32) {
    let d = disk(r); let c = safe_sqrt(1.0 - d.length_squared()); let (t, b) = ortho(n);
    (t * d.x + b * d.y + n * c, c / PI)
}
pub fn uniform_sphere(r: Vec2) -> Vec3 { let z = 1.0 - 2.0 * r.x; let s = safe_sqrt(1.0 - z * z); let (a, b) = (TAU * r.y).sin_cos(); Vec3::new(s * b, s * a, z) }
/// Direction in the cone about `n`, cos(theta) and the density.
pub fn uniform_cone(n: Vec3, one_minus_cos: f32, r: Vec2) -> (Vec3, f32, f32) {
    if one_minus_cos <= 0.0 { return (n, 1.0, 1.0); }
    let xy = disk(r); let r2 = xy.length_squared(); let c = 1.0 - r2 * one_minus_cos;
    let xy = xy * safe_sqrt(one_minus_cos * (2.0 - one_minus_cos * r2)); let (t, b) = ortho(n);
    (t * xy.x + b * xy.y + n * c, c, 1.0 / (TAU * one_minus_cos))
}
#[inline] pub fn sin2_to_one_minus_cos(s2: f32) -> f32 { if s2 > 0.0004 { 1.0 - safe_sqrt(1.0 - s2) } else { 0.5 * s2 } }
#[inline] pub fn one_minus_cos(a: f32) -> f32 { if a > 0.02 { 1.0 - a.cos() } else { 0.5 * a * a } }
#[inline] pub fn power_heuristic(a: f32, b: f32) -> f32 { if a <= 0.0 { return 0.0; } if a.is_infinite() { return 1.0; } let r = b / a; 1.0 / (1.0 + r * r) }
#[inline] pub fn safe_normalize_len(v: Vec3) -> (Vec3, f32) { let l = v.length(); if l > 0.0 { (v / l, l) } else { (v, 0.0) } }
/// Angle between unit vectors, exact for small angles too.
#[inline] pub fn angle(a: Vec3, b: Vec3) -> f32 { 2.0 * (a - b).length().atan2((a + b).length()) }

/// Moves `p` along `n` by a few units in the last place (Waechter and Binder, Ray Tracing Gems 6).
pub fn ray_offset(p: Vec3, n: Vec3) -> Vec3 {
    let f = |p: f32, n: f32| if p.abs() < 1.0 / 32.0 { p + n / 65536.0 } else { let i = (256.0 * n) as i32; f32::from_bits((p.to_bits() as i32 + if p < 0.0 { -i } else { i }) as u32) };
    Vec3::new(f(p.x, n.x), f(p.y, n.y), f(p.z, n.z))
}
/// A distance just past `t`.
#[inline] pub fn next_t(t: f32) -> f32 { f32::from_bits(t.max(1e-30).to_bits() + 1) }

/// World direction to (u, v) of Blender's equirectangular map, and back.
pub fn dir_to_equirect(d: Vec3) -> Vec2 { if d == Vec3::ZERO { return Vec2::ZERO; } Vec2::new((d.y.atan2(d.x) - PI) / -TAU, 1.0 - d.x.hypot(d.y).atan2(d.z) / PI) }
pub fn equirect_to_dir(u: f32, v: f32) -> Vec3 { let phi = -TAU * u + PI; let (s, c) = (PI * v).sin_cos(); Vec3::new(s * phi.cos(), s * phi.sin(), -c) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mappings_invert_and_integrate() {
        for (u, v) in [(0.1, 0.2), (0.5, 0.5), (0.9, 0.77)] { let q = dir_to_equirect(equirect_to_dir(u, v)); assert!((q - Vec2::new(u, v)).length() < 1e-5, "{q}"); }
        // Mean cosine over the cosine hemisphere is 2/3.
        let n = Vec3::new(0.3, -0.5, 0.8).normalize(); let k = 256; let mut s = 0.0;
        for i in 0..k { for j in 0..k { s += cos_hemisphere(n, Vec2::new((i as f32 + 0.5) / k as f32, (j as f32 + 0.5) / k as f32)).0.dot(n); } }
        assert!((s / (k * k) as f32 - 2.0 / 3.0).abs() < 1e-3);
        for n in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE.normalize(), -Vec3::ONE.normalize()] { let (a, b) = ortho(n); assert!(a.dot(n).abs() + b.dot(n).abs() + a.dot(b).abs() < 1e-5 && (a.length() - 1.0).abs() < 1e-5 && (b.length() - 1.0).abs() < 1e-5); }
    }
    #[test]
    fn offset_moves_outward() { for p in [Vec3::new(1.0, -2.0, 0.001), Vec3::splat(1000.0)] { for n in [Vec3::X, -Vec3::Y, Vec3::Z] { assert!((ray_offset(p, n) - p).dot(n) > 0.0); } } }
}
