//! Numbers from hashes and gradient noise (Ken Perlin's published improved noise, with a hash in place of the table).
use xen_core::glam::Vec3;
pub fn hash(mut x: u64) -> u64 { x ^= x >> 32; x = x.wrapping_mul(0xd6e8_feb8_6659_fd93); x ^= x >> 32; x = x.wrapping_mul(0xd6e8_feb8_6659_fd93); x ^ (x >> 32) }
/// Uniform in 0..1 from a seed, an index and which number of it is meant: the same whatever the order they are asked for in.
pub fn unit(seed: u64, i: u64, k: u64) -> f32 { (hash(hash(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ i).wrapping_add(k.wrapping_mul(0xa076_1d64_78bd_642f))) >> 40) as f32 / (1u64 << 24) as f32 }
pub fn unit3(seed: u64, i: u64, k: u64) -> Vec3 { Vec3::new(unit(seed, i, k), unit(seed, i, k + 1), unit(seed, i, k + 2)) }
/// Evenly spread over the unit sphere's surface.
pub fn sphere(seed: u64, i: u64, k: u64) -> Vec3 { let z = unit(seed, i, k) * 2.0 - 1.0; let a = unit(seed, i, k + 1) * std::f32::consts::TAU; let r = (1.0 - z * z).max(0.0).sqrt(); Vec3::new(r * a.cos(), r * a.sin(), z) }
pub fn perlin(p: Vec3, seed: u32) -> f32 {
    let c = p.floor(); let f = p - c; let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0); let (x, y, z) = (c.x as i32, c.y as i32, c.z as i32);
    let g = |i: i32, j: i32, k: i32| {
        let h = hash((((x + i) as u32 as u64) | ((y + j) as u32 as u64) << 32) ^ (((z + k) as u32 as u64) << 16).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (seed as u64) << 40) >> 20; let d = f - Vec3::new(i as f32, j as f32, k as f32);
        match h % 12 { 0 => d.x + d.y, 1 => d.y - d.x, 2 => d.x - d.y, 3 => -d.x - d.y, 4 => d.x + d.z, 5 => d.z - d.x, 6 => d.x - d.z, 7 => -d.x - d.z, 8 => d.y + d.z, 9 => d.z - d.y, 10 => d.y - d.z, _ => -d.y - d.z }
    };
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t; l(l(l(g(0, 0, 0), g(1, 0, 0), u.x), l(g(0, 1, 0), g(1, 1, 0), u.x), u.y), l(l(g(0, 0, 1), g(1, 0, 1), u.x), l(g(0, 1, 1), g(1, 1, 1), u.x), u.y), u.z)
}
pub fn perlin3(p: Vec3, seed: u32) -> Vec3 { Vec3::new(perlin(p, seed), perlin(p + Vec3::new(31.4, 47.8, 12.2), seed ^ 0x5bd1), perlin(p + Vec3::new(-19.7, 73.1, 5.6), seed ^ 0x3c6e)) }
