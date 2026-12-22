//! Owen-scrambled Sobol points (Burley 2020, "Practical Hash-based Owen Scrambling"), shared between pixels along a scrambled
//! Morton curve so that the error is spread as blue noise (Ahmed and Wonka 2020). Hash constants as in Cycles (Apache-2.0).
use glam::{Vec2, Vec3};
use std::sync::LazyLock;

/// Direction vectors of the first four Sobol dimensions, applied a byte at a time to a bit-reversed index.
pub static SOBOL: LazyLock<Box<[[[u32; 256]; 4]; 4]>> = LazyLock::new(|| {
    let params: [(usize, u32, &[u32]); 3] = [(1, 0, &[1]), (2, 1, &[1, 3]), (3, 1, &[1, 3, 1])];
    let mut v = [[0u32; 32]; 4];
    for (i, x) in v[0].iter_mut().enumerate() { *x = 1 << (31 - i); }
    for (d, (s, a, m)) in params.iter().enumerate() {
        let w = &mut v[d + 1];
        for i in 0..32 {
            w[i] = if i < *s { m[i] << (31 - i) } else { let mut x = w[i - s] ^ (w[i - s] >> s); for k in 1..*s { if (a >> (s - 1 - k)) & 1 == 1 { x ^= w[i - k]; } } x };
        }
    }
    let mut t = Box::new([[[0u32; 256]; 4]; 4]);
    for d in 0..4 { for byte in 0..4 { for n in 0..256usize { let mut x = 0; for bit in 0..8 { if n >> bit & 1 == 1 { x ^= v[d][byte * 8 + bit]; } } t[d][byte][n] = x; } } }
    t
});
#[inline] fn sobol(index: u32, dim: usize) -> u32 { let t = &SOBOL[dim]; t[0][(index & 255) as usize] ^ t[1][(index >> 8 & 255) as usize] ^ t[2][(index >> 16 & 255) as usize] ^ t[3][(index >> 24) as usize] }
#[inline] pub fn hash(mut i: u32) -> u32 { i ^= i >> 16; i = i.wrapping_mul(0x21f0aaad); i ^= i >> 15; i = i.wrapping_mul(0xd35a2d97); i ^= i >> 15; i ^ 0xe6fe3beb }
#[inline] pub fn hash2(i: u32, seed: u32) -> u32 { hash(i ^ seed ^ (seed << 19)) }
/// Owen scrambling of a bit-reversed number.
#[inline] fn owen(mut n: u32, seed: u32) -> u32 { n ^= n.wrapping_mul(0x3d20adea); n = n.wrapping_add(seed); n = n.wrapping_mul((seed >> 16) | 1); n ^= n.wrapping_mul(0x05526c56); n ^ n.wrapping_mul(0x53a22864) }
#[inline] fn unit(x: u32) -> f32 { (x >> 8) as f32 * (1.0 / 16777216.0) }

/// One path's random numbers. Every `set` is an independent, well-spread sequence over the samples.
#[derive(Clone, Copy, Debug)]
pub struct Rng { pub index: u32, pub seed: u32, /// Raised at each bounce.
    pub offset: u32 }
pub const BOUNCE_SETS: u32 = 32;

/// Chooses between one sequence for the whole picture and one a pixel (when the picture times samples is too much for 32 bits).
#[derive(Clone, Copy, Debug)]
pub struct Pattern { pub seed: u32, pub bits: u32, pub shared: bool }
impl Pattern {
    pub fn new(width: u32, height: u32, samples: u32, seed: u32) -> Self {
        let bits = samples.max(1).next_power_of_two().trailing_zeros(); let side = width.max(height).max(1).next_power_of_two().trailing_zeros();
        Self { seed: hash(seed), bits, shared: bits + 2 * side <= 32 }
    }
    pub fn rng(&self, x: u32, y: u32, sample: u32) -> Rng {
        if self.shared { let m = scramble4(morton(x, y), self.seed); Rng { index: (m << self.bits).wrapping_add(sample), seed: self.seed, offset: 0 } }
        else { Rng { index: sample, seed: hash2(hash2(x, 0x9e3779b9) ^ y, self.seed), offset: 0 } }
    }
}
fn morton(x: u32, y: u32) -> u32 { let s = |mut v: u32| { v &= 0xffff; v = (v | v << 8) & 0x00ff00ff; v = (v | v << 4) & 0x0f0f0f0f; v = (v | v << 2) & 0x33333333; (v | v << 1) & 0x55555555 }; s(x) | s(y) << 1 }
/// Permutes every base-4 digit by a hash of the digits above it: neighbours stay neighbours on the curve.
fn scramble4(x: u32, seed: u32) -> u32 {
    const P: [[u8; 4]; 24] = { let mut p = [[0u8; 4]; 24]; let mut n = 0; let mut i = 0; while i < 256 { let d = [(i & 3) as u8, (i >> 2 & 3) as u8, (i >> 4 & 3) as u8, (i >> 6 & 3) as u8]; if d[0] != d[1] && d[0] != d[2] && d[0] != d[3] && d[1] != d[2] && d[1] != d[3] && d[2] != d[3] { p[n] = d; n += 1; } i += 1; } p };
    let mut out = 0;
    for k in (0..16).rev() { let s = 2 * k; let above = if k == 15 { 0 } else { x >> (s + 2) }; let h = hash2(above.wrapping_add((k as u32) << 27), seed); out |= (P[(h % 24) as usize][(x >> s & 3) as usize] as u32) << s; }
    out
}
impl Rng {
    pub fn from_seed(seed: u32, sample: u32) -> Self { Self { index: sample, seed: hash(seed), offset: 0 } }
    #[inline] pub fn next_bounce(&mut self) { self.offset += BOUNCE_SETS; }
    #[inline]
    fn raw<const N: usize>(&self, set: u32, index: u32, shuffle: u32, keys: [u32; N]) -> [f32; N] {
        let seed = self.seed ^ hash(self.offset + set); let i = owen(index.reverse_bits(), seed ^ shuffle).reverse_bits();
        let mut o = [0.0; N];
        for d in 0..N { o[d] = unit(owen(sobol(i, d).reverse_bits(), seed ^ keys[d]).reverse_bits()); }
        o
    }
    #[inline] pub fn get1(&self, set: u32) -> f32 { self.raw(set, self.index, 0xbff95bfe, [0x635c77bd])[0] }
    #[inline] pub fn get2(&self, set: u32) -> Vec2 { Vec2::from_array(self.raw(set, self.index, 0xf8ade99a, [0xe0aaaf76, 0x94964d4e])) }
    #[inline] pub fn get3(&self, set: u32) -> Vec3 { Vec3::from_array(self.raw(set, self.index, 0xcaa726ac, [0x9e78e391, 0x67c33241, 0x78c395c5])) }
    /// Point `branch` of `n` drawn at this same path vertex (AO and bevel nodes).
    #[inline] pub fn branch2(&self, set: u32, branch: u32, n: u32) -> Vec2 { Vec2::from_array(self.raw(set, self.index.wrapping_mul(n).wrapping_add(branch), 0xf8ade99a, [0xe0aaaf76, 0x94964d4e])) }
    /// A different, still well-spread, family of sets.
    pub fn scramble(&mut self, seed: u32) { self.offset = hash2(self.offset, seed) & !(BOUNCE_SETS - 1); }
    pub fn key(&self) -> u32 { hash2(self.index, self.seed ^ self.offset) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sobol_is_a_0_2_sequence() {
        // Any 2^k points of the scrambled 2D set put one point in each elementary interval.
        let r = |i| Rng { index: i, seed: 1234, offset: 64 };
        for (a, b) in [(1, 256), (4, 64), (16, 16), (64, 4), (256, 1)] {
            let mut seen = vec![0; 256];
            for i in 0..256 { let p = r(i).get2(3); seen[(p.x * a as f32) as usize * b + (p.y * b as f32) as usize] += 1; }
            assert!(seen.iter().all(|&c| c == 1), "{a}x{b}");
        }
    }
    #[test]
    fn integrates_fast() {
        // x*y*z over the unit cube is 1/8; 4096 points should be far better than random (about 0.002).
        let s: f32 = (0..4096).map(|i| { let p = Rng { index: i, seed: 7, offset: 0 }.get3(1); p.x * p.y * p.z }).sum::<f32>() / 4096.0;
        assert!((s - 0.125).abs() < 3e-4, "{s}");
    }
    #[test]
    fn pixels_get_disjoint_runs() {
        let p = Pattern::new(64, 64, 16, 5); let mut seen = std::collections::HashSet::new();
        for y in 0..64 { for x in 0..64 { for s in 0..16 { assert!(seen.insert(p.rng(x, y, s).index)); } } }
        assert!(!Pattern::new(8192, 8192, 4096, 0).shared);
    }
}
