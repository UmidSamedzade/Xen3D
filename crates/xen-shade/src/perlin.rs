//! Perlin noise with its corners four at a time, to the same bits as wgsl/noise.wgsl, from which it is translated by hand (originally Open Shading
//! Language's, BSD-3-Clause, as in Cycles; the hash is Bob Jenkins' lookup3, public domain). Noise is where procedural materials spend their time.
use xen_core::glam::{Vec2, Vec3, Vec4};

/// Four lanes in an SSE2 register, which every x86-64 has.
#[cfg(target_arch = "x86_64")]
mod sse {
    use std::arch::x86_64::*;
    // SAFETY: these intrinsics only need SSE2, which is part of x86-64 itself, and none of them touches memory.
    macro_rules! sse { ($e:expr) => { unsafe { $e } } }
    #[derive(Clone, Copy)]
    pub struct F(__m128);
    #[derive(Clone, Copy)]
    pub struct U(__m128i);
    impl U {
        #[inline(always)] pub fn new(a: u32, b: u32, c: u32, d: u32) -> Self { sse!(Self(_mm_set_epi32(d as i32, c as i32, b as i32, a as i32))) }
        #[inline(always)] pub fn splat(a: u32) -> Self { sse!(Self(_mm_set1_epi32(a as i32))) }
        #[inline(always)] pub fn add(self, o: Self) -> Self { sse!(Self(_mm_add_epi32(self.0, o.0))) }
        #[inline(always)] pub fn sub(self, o: Self) -> Self { sse!(Self(_mm_sub_epi32(self.0, o.0))) }
        #[inline(always)] pub fn xor(self, o: Self) -> Self { sse!(Self(_mm_xor_si128(self.0, o.0))) }
        #[inline(always)] pub fn and(self, k: u32) -> Self { sse!(Self(_mm_and_si128(self.0, Self::splat(k).0))) }
        /// Left by L; R is 32 - L.
        #[inline(always)] pub fn rot<const L: i32, const R: i32>(self) -> Self { sse!(Self(_mm_or_si128(_mm_slli_epi32::<L>(self.0), _mm_srli_epi32::<R>(self.0)))) }
        /// For values below 2^31.
        #[inline(always)] pub fn less(self, k: u32) -> Self { sse!(Self(_mm_cmplt_epi32(self.0, Self::splat(k).0))) }
        #[inline(always)] pub fn is(self, k: u32) -> Self { sse!(Self(_mm_cmpeq_epi32(self.0, Self::splat(k).0))) }
        /// Bit B as a float's sign.
        #[inline(always)] pub fn sign<const B: i32>(self) -> Self { sse!(Self(_mm_slli_epi32::<31>(_mm_srli_epi32::<B>(self.0)))) }
        #[inline(always)] pub fn pick(self, yes: F, no: F) -> F { sse!({ let m = _mm_castsi128_ps(self.0); F(_mm_or_ps(_mm_and_ps(m, yes.0), _mm_andnot_ps(m, no.0))) }) }
    }
    impl F {
        #[inline(always)] pub fn new(a: f32, b: f32, c: f32, d: f32) -> Self { sse!(Self(_mm_set_ps(d, c, b, a))) }
        #[inline(always)] pub fn splat(a: f32) -> Self { sse!(Self(_mm_set1_ps(a))) }
        #[inline(always)] pub fn add(self, o: Self) -> Self { sse!(Self(_mm_add_ps(self.0, o.0))) }
        #[inline(always)] pub fn flip(self, s: U) -> Self { sse!(Self(_mm_xor_ps(self.0, _mm_castsi128_ps(s.0)))) }
        #[inline(always)] pub fn mix(self, o: Self, t: f32) -> Self { sse!(Self(_mm_add_ps(_mm_mul_ps(self.0, _mm_set1_ps(1.0 - t)), _mm_mul_ps(o.0, _mm_set1_ps(t))))) }
        #[inline(always)] pub fn bilerp(self, a: f32, b: f32) -> f32 { sse!({ let t = Self(self.0).mix(Self(_mm_movehl_ps(self.0, self.0)), a).0; _mm_cvtss_f32(t) * (1.0 - b) + _mm_cvtss_f32(_mm_shuffle_ps::<1>(t, t)) * b }) }
    }
}
/// The same in plain Rust for other processors, and to check the above.
#[cfg(any(test, not(target_arch = "x86_64")))]
mod plain {
    #[derive(Clone, Copy)]
    pub struct F([f32; 4]);
    #[derive(Clone, Copy)]
    pub struct U([u32; 4]);
    impl U {
        fn zip(self, o: Self, f: impl Fn(u32, u32) -> u32) -> Self { Self(std::array::from_fn(|i| f(self.0[i], o.0[i]))) }
        pub fn new(a: u32, b: u32, c: u32, d: u32) -> Self { Self([a, b, c, d]) }
        pub fn splat(a: u32) -> Self { Self([a; 4]) }
        pub fn add(self, o: Self) -> Self { self.zip(o, u32::wrapping_add) }
        pub fn sub(self, o: Self) -> Self { self.zip(o, u32::wrapping_sub) }
        pub fn xor(self, o: Self) -> Self { self.zip(o, |a, b| a ^ b) }
        pub fn and(self, k: u32) -> Self { Self(self.0.map(|a| a & k)) }
        pub fn rot<const L: i32, const R: i32>(self) -> Self { Self(self.0.map(|a| a.rotate_left(L as u32))) }
        pub fn less(self, k: u32) -> Self { Self(self.0.map(|a| if a < k { u32::MAX } else { 0 })) }
        pub fn is(self, k: u32) -> Self { Self(self.0.map(|a| if a == k { u32::MAX } else { 0 })) }
        pub fn sign<const B: i32>(self) -> Self { Self(self.0.map(|a| (a >> B) << 31)) }
        pub fn pick(self, yes: F, no: F) -> F { F(std::array::from_fn(|i| if self.0[i] != 0 { yes.0[i] } else { no.0[i] })) }
    }
    impl F {
        pub fn new(a: f32, b: f32, c: f32, d: f32) -> Self { Self([a, b, c, d]) }
        pub fn splat(a: f32) -> Self { Self([a; 4]) }
        pub fn add(self, o: Self) -> Self { Self(std::array::from_fn(|i| self.0[i] + o.0[i])) }
        pub fn flip(self, s: U) -> Self { Self(std::array::from_fn(|i| f32::from_bits(self.0[i].to_bits() ^ s.0[i]))) }
        pub fn mix(self, o: Self, t: f32) -> Self { Self(std::array::from_fn(|i| self.0[i] * (1.0 - t) + o.0[i] * t)) }
        pub fn bilerp(self, a: f32, b: f32) -> f32 { let g = self.0; let x = g[0] * (1.0 - a) + g[2] * a; let y = g[1] * (1.0 - a) + g[3] * a; x * (1.0 - b) + y * b }
    }
}
/// Cell and place in it. Coordinates have been brought into the range of i32 before.
#[inline(always)]
fn cell(p: f32) -> (u32, f32) { let i = p as i32; let i = if i as f32 > p { i.wrapping_sub(1) } else { i }; (i as u32, p - i as f32) }
#[inline(always)]
fn fade(t: f32) -> f32 { t * t * t * (t * (t * 6.0 - 15.0) + 10.0) }
macro_rules! noise { ($name:ident, $lanes:ident) => { mod $name {
    use super::{cell, fade, $lanes::{F, U}, Vec2, Vec3, Vec4};
    const K: u32 = 0xdead_beef;
    #[inline(always)]
    fn hash(mut a: U, mut b: U, mut c: U) -> U {
        c = c.xor(b).sub(b.rot::<14, 18>()); a = a.xor(c).sub(c.rot::<11, 21>()); b = b.xor(a).sub(a.rot::<25, 7>()); c = c.xor(b).sub(b.rot::<16, 16>());
        a = a.xor(c).sub(c.rot::<4, 28>()); b = b.xor(a).sub(a.rot::<14, 18>()); c.xor(b).sub(b.rot::<24, 8>())
    }
    #[inline(always)]
    fn hash4(x: u32, y: U, z: U, w: u32) -> U {
        let k = U::splat(K.wrapping_add(29)); let (mut a, mut b, mut c) = (k.add(U::splat(x)), k.add(y), k.add(z));
        a = a.sub(c).xor(c.rot::<4, 28>()); c = c.add(b); b = b.sub(a).xor(a.rot::<6, 26>()); a = a.add(c); c = c.sub(b).xor(b.rot::<8, 24>()); b = b.add(a);
        a = a.sub(c).xor(c.rot::<16, 16>()); c = c.add(b); b = b.sub(a).xor(a.rot::<19, 13>()); a = a.add(c); c = c.sub(b).xor(b.rot::<4, 28>()); b = b.add(a);
        hash(a.add(U::splat(w)), b, c)
    }
    #[inline(always)]
    fn slope3(h: U, x: F, y: F, z: F) -> F { let h = h.and(15); h.less(8).pick(x, y).flip(h.sign::<0>()).add(h.less(4).pick(y, h.and(13).is(12).pick(x, z)).flip(h.sign::<1>())) }
    #[inline(always)]
    fn slope4(h: U, x: F, y: F, z: F, w: F) -> F { let h = h.and(31); h.less(24).pick(x, y).flip(h.sign::<0>()).add(h.less(16).pick(y, z).flip(h.sign::<1>())).add(h.less(8).pick(z, w).flip(h.sign::<2>())) }
    pub fn perlin2(p: Vec2) -> f32 {
        let k = K.wrapping_add(21); let ((x, fx), (y, fy)) = (cell(p.x), cell(p.y)); let (x, y) = (x.wrapping_add(k), y.wrapping_add(k)); let (x1, y1) = (x.wrapping_add(1), y.wrapping_add(1));
        let h = hash(U::new(x, x, x1, x1), U::new(y, y1, y, y1), U::splat(k)).and(7); let c = h.less(4); let (a, b) = (F::new(fx, fx, fx - 1.0, fx - 1.0), F::new(fy, fy - 1.0, fy, fy - 1.0)); let s = c.pick(b, a);
        c.pick(a, b).flip(h.sign::<0>()).add(s.add(s).flip(h.sign::<1>())).bilerp(fade(fx), fade(fy))
    }
    pub fn perlin3(p: Vec3) -> f32 {
        let k = K.wrapping_add(25); let ((x, fx), (y, fy), (z, fz)) = (cell(p.x), cell(p.y), cell(p.z)); let (x, y, z) = (x.wrapping_add(k), y.wrapping_add(k), z.wrapping_add(k)); let (y1, z1) = (y.wrapping_add(1), z.wrapping_add(1));
        let (y, z) = (U::new(y, y, y1, y1), U::new(z, z1, z, z1)); let (b, c) = (F::new(fy, fy, fy - 1.0, fy - 1.0), F::new(fz, fz - 1.0, fz, fz - 1.0));
        slope3(hash(U::splat(x), y, z), F::splat(fx), b, c).mix(slope3(hash(U::splat(x.wrapping_add(1)), y, z), F::splat(fx - 1.0), b, c), fade(fx)).bilerp(fade(fy), fade(fz))
    }
    pub fn perlin4(p: Vec4) -> f32 {
        let ((x, fx), (y, fy), (z, fz), (w, fw)) = (cell(p.x), cell(p.y), cell(p.z), cell(p.w)); let (x1, y1, z1, w1) = (x.wrapping_add(1), y.wrapping_add(1), z.wrapping_add(1), w.wrapping_add(1));
        let (y, z) = (U::new(y, y, y1, y1), U::new(z, z1, z, z1)); let (b, c) = (F::new(fy, fy, fy - 1.0, fy - 1.0), F::new(fz, fz - 1.0, fz, fz - 1.0)); let (a0, a1, d0, d1, u) = (F::splat(fx), F::splat(fx - 1.0), F::splat(fw), F::splat(fw - 1.0), fade(fx));
        let near = slope4(hash4(x, y, z, w), a0, b, c, d0).mix(slope4(hash4(x1, y, z, w), a1, b, c, d0), u); let far = slope4(hash4(x, y, z, w1), a0, b, c, d1).mix(slope4(hash4(x1, y, z, w1), a1, b, c, d1), u); near.mix(far, fade(fw)).bilerp(fade(fy), fade(fz))
    }
} } }
#[cfg(target_arch = "x86_64")]
noise!(fast, sse);
#[cfg(any(test, not(target_arch = "x86_64")))]
noise!(slow, plain);
#[cfg(target_arch = "x86_64")]
pub use fast::{perlin2, perlin3, perlin4};
#[cfg(not(target_arch = "x86_64"))]
pub use slow::{perlin2, perlin3, perlin4};

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;
    #[test]
    fn sse_and_plain_agree_to_the_bit() {
        let mut s = 1u64; let mut r = || { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((s >> 40) as f32 / 16777216.0 - 0.5) * [2.0, 60.0, 9000.0, 190000.0][(s >> 33) as usize & 3] };
        for _ in 0..100_000 { let p = Vec4::new(r(), r(), r(), r().floor()); assert_eq!(fast::perlin4(p).to_bits(), slow::perlin4(p).to_bits(), "{p}"); assert_eq!(fast::perlin3(p.truncate()).to_bits(), slow::perlin3(p.truncate()).to_bits(), "{p}"); let q = Vec2::new(p.x, p.y); assert_eq!(fast::perlin2(q).to_bits(), slow::perlin2(q).to_bits(), "{p}"); }
    }
}
