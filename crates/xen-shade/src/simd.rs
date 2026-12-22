//! Eight points at a time with AVX2 for what procedural materials spend their time on, when the processor has it. Every operation is done in the
//! order of the WGSL source without fused multiply-add, so results equal the plain version's to the bit; tests/simd.rs holds them to that.

use crate::{generated::{self, Fn, WEIGHT_CUTOFF}, types::{Closure, Closures, Hit, MAX_CLOSURES}};
use std::arch::x86_64::*;
use xen_core::glam::{Vec3, Vec4};

// SAFETY: the intrinsics need AVX2. This macro is used only by the inlined helpers below, which are reached only through `run`'s call of
// `lanes`, made after asking the processor. Loads and stores are given arrays of eight.
macro_rules! avx { ($e:expr) => { unsafe { $e } } }
#[derive(Clone, Copy)]
struct F(__m256);
#[derive(Clone, Copy)]
struct I(__m256i);
/// All bits of a lane set, or none.
#[derive(Clone, Copy)]
struct M(__m256);
impl F {
    #[inline(always)] fn of(a: f32) -> Self { F(avx!(_mm256_set1_ps(a))) }
    #[inline(always)] fn load(a: &[f32; 8]) -> Self { F(avx!(_mm256_loadu_ps(a.as_ptr()))) }
    #[inline(always)] fn to(self) -> [f32; 8] { let mut o = [0.0; 8]; avx!(_mm256_storeu_ps(o.as_mut_ptr(), self.0)); o }
    #[inline(always)] fn min(self, o: Self) -> Self { F(avx!(_mm256_min_ps(o.0, self.0))) }
    #[inline(always)] fn max(self, o: Self) -> Self { F(avx!(_mm256_max_ps(o.0, self.0))) }
    #[inline(always)] fn abs(self) -> Self { F(avx!(_mm256_andnot_ps(_mm256_set1_ps(-0.0), self.0))) }
    #[inline(always)] fn floor(self) -> Self { F(avx!(_mm256_floor_ps(self.0))) }
    /// Between 0 and 1, NaN being 0.
    #[inline(always)] fn saturate(self) -> Self { F(avx!(_mm256_min_ps(_mm256_max_ps(self.0, _mm256_setzero_ps()), _mm256_set1_ps(1.0)))) }
    #[inline(always)] fn lt(self, o: Self) -> M { M(avx!(_mm256_cmp_ps::<_CMP_LT_OQ>(self.0, o.0))) }
    #[inline(always)] fn le(self, o: Self) -> M { M(avx!(_mm256_cmp_ps::<_CMP_LE_OQ>(self.0, o.0))) }
    #[inline(always)] fn ne(self, o: Self) -> M { M(avx!(_mm256_cmp_ps::<_CMP_NEQ_UQ>(self.0, o.0))) }
    #[inline(always)] fn flip(self, s: I) -> Self { F(avx!(_mm256_xor_ps(self.0, _mm256_castsi256_ps(s.0)))) }
    #[inline(always)] fn mix(self, o: Self, t: Self) -> Self { self * (F::of(1.0) - t) + o * t }
    /// Towards zero, for values that fit.
    #[inline(always)] fn int(self) -> I { I(avx!(_mm256_cvttps_epi32(self.0))) }
}
impl M {
    #[inline(always)] fn pick(self, yes: F, no: F) -> F { F(avx!(_mm256_blendv_ps(no.0, yes.0, self.0))) }
    #[inline(always)] fn and(self, o: M) -> M { M(avx!(_mm256_and_ps(self.0, o.0))) }
    #[inline(always)] fn any(self) -> bool { avx!(_mm256_movemask_ps(self.0)) != 0 }
    #[inline(always)] fn all(self) -> bool { avx!(_mm256_movemask_ps(self.0)) == 255 }
}
macro_rules! op { ($($t:ident $f:ident $i:ident;)*) => { $(impl std::ops::$t for F { type Output = F; #[inline(always)] fn $f(self, o: F) -> F { F(avx!($i(self.0, o.0))) } })* } }
op! { Add add _mm256_add_ps; Sub sub _mm256_sub_ps; Mul mul _mm256_mul_ps; Div div _mm256_div_ps; }
impl I {
    #[inline(always)] fn of(a: u32) -> Self { I(avx!(_mm256_set1_epi32(a as i32))) }
    #[inline(always)] fn add(self, o: Self) -> Self { I(avx!(_mm256_add_epi32(self.0, o.0))) }
    #[inline(always)] fn sub(self, o: Self) -> Self { I(avx!(_mm256_sub_epi32(self.0, o.0))) }
    #[inline(always)] fn xor(self, o: Self) -> Self { I(avx!(_mm256_xor_si256(self.0, o.0))) }
    #[inline(always)] fn and(self, k: u32) -> Self { I(avx!(_mm256_and_si256(self.0, Self::of(k).0))) }
    #[inline(always)] fn rot<const L: i32, const R: i32>(self) -> Self { I(avx!(_mm256_or_si256(_mm256_slli_epi32::<L>(self.0), _mm256_srli_epi32::<R>(self.0)))) }
    #[inline(always)] fn less(self, k: u32) -> M { M(avx!(_mm256_castsi256_ps(_mm256_cmpgt_epi32(Self::of(k).0, self.0)))) }
    #[inline(always)] fn is(self, k: u32) -> M { M(avx!(_mm256_castsi256_ps(_mm256_cmpeq_epi32(self.0, Self::of(k).0)))) }
    #[inline(always)] fn sign<const B: i32>(self) -> Self { I(avx!(_mm256_slli_epi32::<31>(_mm256_srli_epi32::<B>(self.0)))) }
    #[inline(always)] fn float(self) -> F { F(avx!(_mm256_cvtepi32_ps(self.0))) }
}

// Perlin noise; see perlin.rs. Here the lanes are points and the corners are taken one after another.
const K: u32 = 0xdead_beef;
#[inline]
#[target_feature(enable = "avx2")]
fn hash(a: I, b: I, c: I) -> I { hash_rest(a, b, hash_start(b, c)) }
/// The part that two corners differing only in `a` share.
#[inline]
#[target_feature(enable = "avx2")]
fn hash_start(b: I, c: I) -> I { c.xor(b).sub(b.rot::<14, 18>()) }
#[inline]
#[target_feature(enable = "avx2")]
fn hash_rest(mut a: I, mut b: I, mut c: I) -> I {
    a = a.xor(c).sub(c.rot::<11, 21>()); b = b.xor(a).sub(a.rot::<25, 7>()); c = c.xor(b).sub(b.rot::<16, 16>());
    a = a.xor(c).sub(c.rot::<4, 28>()); b = b.xor(a).sub(a.rot::<14, 18>()); c.xor(b).sub(b.rot::<24, 8>())
}
#[inline]
#[target_feature(enable = "avx2")]
fn hash4(x: I, y: I, z: I, w: I) -> I {
    let k = I::of(K.wrapping_add(29)); let (mut a, mut b, mut c) = (k.add(x), k.add(y), k.add(z));
    a = a.sub(c).xor(c.rot::<4, 28>()); c = c.add(b); b = b.sub(a).xor(a.rot::<6, 26>()); a = a.add(c); c = c.sub(b).xor(b.rot::<8, 24>()); b = b.add(a);
    a = a.sub(c).xor(c.rot::<16, 16>()); c = c.add(b); b = b.sub(a).xor(a.rot::<19, 13>()); a = a.add(c); c = c.sub(b).xor(b.rot::<4, 28>()); b = b.add(a);
    hash(a.add(w), b, c)
}
#[inline]
#[target_feature(enable = "avx2")]
fn cell(p: F) -> (I, F) { let i = p.floor(); (i.int(), p - i) }
#[inline]
#[target_feature(enable = "avx2")]
fn fade(t: F) -> F { t * t * t * (t * (t * F::of(6.0) - F::of(15.0)) + F::of(10.0)) }
#[inline]
#[target_feature(enable = "avx2")]
fn perlin2(p: [F; 4]) -> F {
    let k = I::of(K.wrapping_add(21)); let ((x, fx), (y, fy)) = (cell(p[0]), cell(p[1])); let one = F::of(1.0); let (x, y) = (x.add(k), y.add(k)); let (x1, y1, gx, gy) = (x.add(I::of(1)), y.add(I::of(1)), fx - one, fy - one);
    let g = |x: I, y: I, a: F, b: F| { let h = hash(x, y, k).and(7); let c = h.less(4); let s = c.pick(b, a); c.pick(a, b).flip(h.sign::<0>()) + (s + s).flip(h.sign::<1>()) };
    let (u, v) = (fade(fx), fade(fy)); g(x, y, fx, fy).mix(g(x1, y, gx, fy), u).mix(g(x, y1, fx, gy).mix(g(x1, y1, gx, gy), u), v)
}
#[inline]
#[target_feature(enable = "avx2")]
fn perlin3(p: [F; 4]) -> F {
    let k = I::of(K.wrapping_add(25)); let ((x, fx), (y, fy), (z, fz)) = (cell(p[0]), cell(p[1]), cell(p[2])); let (x, y, z) = (x.add(k), y.add(k), z.add(k)); let (n, one) = (I::of(1), F::of(1.0)); let (x1, y1, z1, gx, gy, gz) = (x.add(n), y.add(n), z.add(n), fx - one, fy - one, fz - one); let u = fade(fx);
    let g = |x: I, y: I, s: I, a: F, b: F, c: F| { let h = hash_rest(x, y, s).and(15); h.less(8).pick(a, b).flip(h.sign::<0>()) + h.less(4).pick(b, h.and(13).is(12).pick(a, c)).flip(h.sign::<1>()) };
    let e = |y: I, z: I, b: F, c: F| { let s = hash_start(y, z); g(x, y, s, fx, b, c).mix(g(x1, y, s, gx, b, c), u) }; let v = fade(fy);
    e(y, z, fy, fz).mix(e(y1, z, gy, fz), v).mix(e(y, z1, fy, gz).mix(e(y1, z1, gy, gz), v), fade(fz))
}
#[inline]
#[target_feature(enable = "avx2")]
fn perlin4(p: [F; 4]) -> F {
    let ((x, fx), (y, fy), (z, fz), (w, fw)) = (cell(p[0]), cell(p[1]), cell(p[2]), cell(p[3])); let (n, one) = (I::of(1), F::of(1.0)); let (x1, y1, z1, w1, gx, gy, gz, gw) = (x.add(n), y.add(n), z.add(n), w.add(n), fx - one, fy - one, fz - one, fw - one); let (u, s) = (fade(fx), fade(fw));
    let g = |x: I, y: I, z: I, w: I, a: F, b: F, c: F, d: F| { let h = hash4(x, y, z, w).and(31); h.less(24).pick(a, b).flip(h.sign::<0>()) + h.less(16).pick(b, c).flip(h.sign::<1>()) + h.less(8).pick(c, d).flip(h.sign::<2>()) };
    let e = |y: I, z: I, b: F, c: F| g(x, y, z, w, fx, b, c, fw).mix(g(x1, y, z, w, gx, b, c, fw), u).mix(g(x, y, z, w1, fx, b, c, gw).mix(g(x1, y, z, w1, gx, b, c, gw), u), s); let v = fade(fy);
    e(y, z, fy, fz).mix(e(y1, z, gy, fz), v).mix(e(y, z1, fy, gz).mix(e(y1, z1, gy, gz), v), fade(fz))
}
#[inline]
#[target_feature(enable = "avx2")]
fn far(p: F) -> F { if p.abs().lt(F::of(100000.0)).all() { p } else { F::load(&p.to().map(generated::far1)) } }
#[inline]
#[target_feature(enable = "avx2")]
fn snoise<const D: usize>(p: [F; 4]) -> F {
    match D { 2 => perlin2([far(p[0]), far(p[1]), p[2], p[3]]) * F::of(0.6616), 3 => perlin3([far(p[0]), far(p[1]), far(p[2]), p[3]]) * F::of(0.9820), _ => perlin4([far(p[0]), far(p[1]), far(p[2]), far(p[3])]) * F::of(0.8344) }
}
/// Settings of a fractal, a value for each point.
#[derive(Clone, Copy)]
struct Set { detail: F, roughness: F, lacunarity: F, off: F, gain: F }
#[inline]
#[target_feature(enable = "avx2")]
fn scaled(p: [F; 4], k: F) -> [F; 4] { [p[0] * k, p[1] * k, p[2] * k, p[3] * k] }
#[inline]
#[target_feature(enable = "avx2")]
fn held(m: M, a: [F; 4], b: [F; 4]) -> [F; 4] { [m.pick(a[0], b[0]), m.pick(a[1], b[1]), m.pick(a[2], b[2]), m.pick(a[3], b[3])] }
/// `noise_kind`: points whose octaves are used up keep their sums while others go on.
#[inline]
#[target_feature(enable = "avx2")]
fn fractal<const D: usize>(q: [F; 4], s: &Set, kind: u32, normalize: bool) -> F {
    let (zero, one, half) = (F::of(0.0), F::of(1.0), F::of(0.5)); let whole = s.detail.floor(); let rest = s.detail - whole; let more = rest.ne(zero); let n = whole.to().iter().fold(0.0f32, |a, b| a.max(*b)) as u32; let on = |i: u32| F::of(i as f32).le(whole); let mut p = q;
    match kind {
        1 => {
            let (mut scale, mut amp, mut top, mut sum) = (one, one, zero, zero);
            for i in 0..=n { let m = on(i); sum = m.pick(sum + snoise::<D>(scaled(q, scale)) * amp, sum); top = m.pick(top + amp, top); amp = m.pick(amp * s.roughness, amp); scale = m.pick(scale * s.lacunarity, scale); }
            let plain = if normalize { half * sum / top + half } else { sum }; if !more.any() { return plain; }
            let sum2 = sum + snoise::<D>(scaled(q, scale)) * amp; more.pick(if normalize { plain.mix(half * sum2 / (top + amp) + half, rest) } else { sum.mix(sum2, rest) }, plain)
        }
        0 => {
            let (mut value, mut pwr) = (one, one);
            for i in 0..=n { let m = on(i); value = m.pick(value * (pwr * snoise::<D>(p) + one), value); pwr = m.pick(pwr * s.roughness, pwr); p = held(m, scaled(p, s.lacunarity), p); }
            if more.any() { value = more.pick(value * (rest * pwr * snoise::<D>(p) + one), value); } value
        }
        2 => {
            let (mut pwr, mut value, mut weight) = (one, zero, one); let low = F::of(0.001); let mut go = one.le(one);
            for i in 0..=n {
                go = go.and(on(i)).and(low.lt(weight)); if !go.any() { break; } let w = weight.min(one); let v = (snoise::<D>(p) + s.off) * pwr; pwr = go.pick(pwr * s.roughness, pwr); value = go.pick(value + w * v, value); weight = go.pick(w * (s.gain * v), weight);
                p = held(go, scaled(p, s.lacunarity), p);
            }
            let last = more.and(low.lt(weight)); if last.any() { value = last.pick(value + rest * weight.min(one) * ((snoise::<D>(p) + s.off) * pwr), value); } value
        }
        3 => {
            let mut pwr = s.roughness; let mut v = s.off - snoise::<D>(p).abs(); v = v * v; let mut value = v;
            for i in 1..=n { let m = on(i); p = scaled(p, s.lacunarity); let w = (v * s.gain).saturate(); v = s.off - snoise::<D>(p).abs(); v = v * v; v = v * w; value = m.pick(value + v * pwr, value); pwr = pwr * s.roughness; } value
        }
        _ => {
            let mut pwr = s.roughness; let mut value = s.off + snoise::<D>(p); p = scaled(p, s.lacunarity);
            for i in 1..=n { let m = on(i); value = m.pick(value + (snoise::<D>(p) + s.off) * pwr * value, value); pwr = m.pick(pwr * s.roughness, pwr); p = held(m, scaled(p, s.lacunarity), p); }
            if more.any() { value = more.pick(value + rest * ((snoise::<D>(p) + s.off) * pwr * value), value); } value
        }
    }
}
#[inline]
#[target_feature(enable = "avx2")]
fn moved(p: [F; 4], o: Vec4) -> [F; 4] { [p[0] + F::of(o.x), p[1] + F::of(o.y), p[2] + F::of(o.z), p[3] + F::of(o.w)] }
#[target_feature(enable = "avx2")]
fn noise<const D: usize, const COLOR: bool>(a: &[u32], to: u32, r: &mut [[f32; 32]], n: usize) {
    let (kind, normalize) = (a[10], a[11] != 0); let seeds: [Vec4; 6] = std::array::from_fn(|i| if (i as u32) < D as u32 + 2 { generated::seed_offset(i as f32, D as u32) } else { Vec4::ZERO });
    for at in (0..n).step_by(8) {
        let get = |i: usize, k: usize| F::load(r[a[i] as usize + k][at..at + 8].first_chunk().unwrap()); let scale = get(2, 0); let mut p = [get(0, 0) * scale, get(0, 1) * scale, get(0, 2) * scale, get(1, 0) * scale];
        let s = Set { detail: get(3, 0).max(F::of(0.0)).min(F::of(15.0)), roughness: get(4, 0).max(F::of(0.0)), lacunarity: get(5, 0), off: get(6, 0), gain: get(7, 0) };
        let bent = get(8, 0); let on = bent.ne(F::of(0.0)); if on.any() { let q = p; for k in 0..D { p[k] = on.pick(q[k] + snoise::<D>(moved(q, seeds[k])) * bent, q[k]); } }
        let v = fractal::<D>(p, &s, kind, normalize); let mut put = |k: usize, v: F| r[to as usize + k][at..at + 8].copy_from_slice(&v.to());
        if COLOR { let (g, b) = (fractal::<D>(moved(p, seeds[D]), &s, kind, normalize), fractal::<D>(moved(p, seeds[D + 1]), &s, kind, normalize)); put(1, g); put(2, b); put(3, v); } put(0, v);
    }
}

// Principled without its rarer layers. Names follow wgsl/bsdf.wgsl and closure.wgsl.
type V = [F; 3];
#[inline]
#[target_feature(enable = "avx2")]
fn table1(x: F, at: I, n: u32) -> F {
    let x = x.saturate() * F::of((n - 1) as f32); let i = x.int(); let j = i.add(I::of(1)); let j = I(_mm256_min_epi32(j.0, I::of(n - 1).0)); let t = x - i.float(); let all = crate::tables::all();
    // SAFETY: i and j lie in 0..n, and callers give the start of a table of the length they name, inside `all`.
    let get = |i: I| unsafe { F(_mm256_i32gather_ps::<4>(all.as_ptr(), at.add(i).0)) }; (F::of(1.0) - t) * get(i) + t * get(j)
}
/// Two rows of a table of `n` by `n` starting at each point's `at`.
#[inline]
#[target_feature(enable = "avx2")]
fn table2(x: F, y: F, at: I, n: u32) -> F {
    let y = y.saturate() * F::of((n - 1) as f32); let i = y.int(); let j = I(_mm256_min_epi32(i.add(I::of(1)).0, I::of(n - 1).0)); let t = y - i.float(); let row = |i: I| at.add(I(_mm256_mullo_epi32(i.0, I::of(n).0)));
    (F::of(1.0) - t) * table1(x, row(i), n) + t * table1(x, row(j), n)
}
#[inline]
#[target_feature(enable = "avx2")]
fn table3(x: F, y: F, z: F, at: u32) -> F {
    let z = z.saturate() * F::of(15.0); let i = z.int(); let j = I(_mm256_min_epi32(i.add(I::of(1)).0, I::of(15).0)); let t = z - i.float(); let sheet = |i: I| I::of(at).add(I(_mm256_slli_epi32::<8>(i.0)));
    (F::of(1.0) - t) * table2(x, y, sheet(i), 16) + t * table2(x, y, sheet(j), 16)
}
#[inline]
#[target_feature(enable = "avx2")]
fn avg3(c: V) -> F { (c[0] + c[1] + c[2]) * F::of(0.333_333_34) }
#[inline]
#[target_feature(enable = "avx2")]
fn root(x: F) -> F { F(_mm256_sqrt_ps(x.0)) }
#[inline]
#[target_feature(enable = "avx2")]
fn f0_of_ior(x: F) -> F { let q = (x - F::of(1.0)) / (x + F::of(1.0)); q * q }
/// `preserve_energy` for reflection: scale, and what weight and sample weight are multiplied by.
#[inline]
#[target_feature(enable = "avx2")]
fn energy(e: F, avg: F, fss: V) -> (F, V, F) {
    let one = F::of(1.0); let missing = (one - e) / e; let scale = one + missing; let whole = same(fss[0], one).and(same(fss[1], one)).and(same(fss[2], one));
    let dark = |f: F| (one + f * avg / (one - f * (one - avg)) * missing) / scale; let d = [dark(fss[0]), dark(fss[1]), dark(fss[2])]; let a = avg3(d); (scale, [whole.pick(one, d[0]), whole.pick(one, d[1]), whole.pick(one, d[2])], whole.pick(one, a))
}
#[inline]
#[target_feature(enable = "avx2")]
fn same(a: F, b: F) -> M { M(_mm256_cmp_ps::<_CMP_EQ_OQ>(a.0, b.0)) }
#[inline]
#[target_feature(enable = "avx2")]
fn bits(m: M) -> u32 { _mm256_movemask_ps(m.0) as u32 }
/// Turns eight fields of eight points into eight points of eight fields.
#[inline]
#[target_feature(enable = "avx2")]
fn turned(r: [F; 8]) -> [__m256; 8] {
    let lo = |a: F, b: F| _mm256_unpacklo_ps(a.0, b.0); let hi = |a: F, b: F| _mm256_unpackhi_ps(a.0, b.0); let (a, b, c, d, e, f, g, h) = (lo(r[0], r[1]), hi(r[0], r[1]), lo(r[2], r[3]), hi(r[2], r[3]), lo(r[4], r[5]), hi(r[4], r[5]), lo(r[6], r[7]), hi(r[6], r[7]));
    let s = [_mm256_shuffle_ps::<0x44>(a, c), _mm256_shuffle_ps::<0xee>(a, c), _mm256_shuffle_ps::<0x44>(b, d), _mm256_shuffle_ps::<0xee>(b, d)]; let t = [_mm256_shuffle_ps::<0x44>(e, g), _mm256_shuffle_ps::<0xee>(e, g), _mm256_shuffle_ps::<0x44>(f, h), _mm256_shuffle_ps::<0xee>(f, h)];
    let (l, u) = (|a, b| _mm256_permute2f128_ps::<0x20>(a, b), |a, b| _mm256_permute2f128_ps::<0x31>(a, b)); [l(s[0], t[0]), l(s[1], t[1]), l(s[2], t[2]), l(s[3], t[3]), u(s[0], t[0]), u(s[1], t[1]), u(s[2], t[2]), u(s[3], t[3])]
}
#[inline]
#[target_feature(enable = "avx2")]
fn dot(a: V, b: V) -> F { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
#[inline]
#[target_feature(enable = "avx2")]
fn cross(a: V, b: V) -> V { [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1]] }
/// n_bump.
#[target_feature(enable = "avx2")]
fn bump(a: &[u32], to: u32, r: &mut [[f32; 32]], n: usize) {
    let (zero, one) = (F::of(0.0), F::of(1.0));
    for at in (0..n).step_by(8) {
        let get = |i: usize| F::load(r[a[i] as usize][at..at + 8].first_chunk().unwrap()); let get3 = |i: usize| -> V { let k = a[i] as usize; [F::load(r[k][at..at + 8].first_chunk().unwrap()), F::load(r[k + 1][at..at + 8].first_chunk().unwrap()), F::load(r[k + 2][at..at + 8].first_chunk().unwrap())] };
        let (n, dx, dy, h) = (get3(0), get3(1), get3(2), get(3)); let (rx, ry) = (cross(dy, n), cross(n, dx)); let det = dot(dx, rx); let (kx, ky) = (get(4) - h, get(5) - h); let d = get(7); let d = if a[9] != 0 { d.flip(I::of(1 << 31)) } else { d }; let s = get(6).max(zero);
        let (k, q) = (get(8) * det.abs(), d * det.lt(zero).pick(F::of(-1.0), one)); let v = [k * n[0] - q * (kx * rx[0] + ky * ry[0]), k * n[1] - q * (kx * rx[1] + ky * ry[1]), k * n[2] - q * (kx * rx[2] + ky * ry[2])];
        let len = root(dot(v, v)); let some = len.ne(zero); let j = one / len; let v = [some.pick(v[0] * j, v[0]), some.pick(v[1] * j, v[1]), some.pick(v[2] * j, v[2])]; let none = same(v[0], zero).and(same(v[1], zero)).and(same(v[2], zero));
        let t = one - s; let u = [s * v[0] + t * n[0], s * v[1] + t * n[1], s * v[2] + t * n[2]]; let len = root(dot(u, u).max(F::of(1e-38))); for k in 0..3 { r[to as usize + k][at..at + 8].copy_from_slice(&none.pick(n[k], u[k] / len).to()); }
    }
}
/// A lobe for the points in `on`, its fields in the order of `Closure`.
#[inline]
#[target_feature(enable = "avx2")]
fn push(out: &mut [Closures], on: u32, fields: [[F; 8]; 4], smooth: u32) {
    let rows = [turned(fields[0]), turned(fields[1]), turned(fields[2]), turned(fields[3])];
    for (l, o) in out.iter_mut().enumerate() { if on >> l & 1 != 0 && let Some(c) = o.list.get_mut(o.count as usize) {
        // SAFETY: a Closure is 32 plain floats and integers without gaps (Pod), four times eight.
        unsafe { let c = std::ptr::from_mut(c).cast::<f32>(); for (k, r) in rows.iter().enumerate() { _mm256_storeu_ps(c.add(k * 8), r[l]); } } o.count += 1; o.flags |= if smooth >> l & 1 != 0 { 1 } else { 3 };
    } }
}
const _: () = assert!(size_of::<Closure>() == 128);
/// Points `at..` of c_principled, at most eight. False, with nothing done, if any of them needs more than metal, specular and diffuse.
#[target_feature(enable = "avx2")]
fn principled(a: &[u32], r: &[[f32; 32]], at: usize, hits: &[Hit], out: &mut [Closures]) -> bool {
    let get = |i: usize| F::load(r[a[i] as usize][at..at + 8].first_chunk().unwrap()); let get3 = |i: usize| -> V { let k = a[i] as usize; [F::load(r[k][at..at + 8].first_chunk().unwrap()), F::load(r[k + 1][at..at + 8].first_chunk().unwrap()), F::load(r[k + 2][at..at + 8].first_chunk().unwrap())] };
    let (zero, one, cut) = (F::of(0.0), F::of(1.0), F::of(WEIGHT_CUTOFF)); let all = (1u32 << hits.len()) - 1; let (w, glow, strength) = (get(0), get3(28), get(29));
    let plain = w.ne(zero).and(one.le(get(5))).and(same(get(7), zero)).and(get(8).lt(F::of(1e-5))).and(get(9).le(zero)).and(get(16).le(zero)).and(get(19).le(cut)).and(get(20).le(cut)).and(get(25).le(cut)).and(get(30).le(F::of(generated::FILM_CUTOFF)))
        .and(same(glow[0] * strength, zero)).and(same(glow[1] * strength, zero)).and(same(glow[2] * strength, zero));
    if bits(plain) & all != all || hits.iter().any(|h| h.flags & generated::NO_REFL != 0) || out.iter().any(|o| o.count + 3 > MAX_CLOSURES as u32) { return false; }
    let mut v = [[0.0f32; 8]; 9]; for (l, (h, o)) in hits.iter().zip(out.iter()).enumerate() { for (v, x) in v.iter_mut().zip([h.ng.x, h.ng.y, h.ng.z, h.incoming.x, h.incoming.y, h.incoming.z, o.normal.x, o.normal.y, o.normal.z]) { v[l] = x; } }
    let (ng, wi) = ([F::load(&v[0]), F::load(&v[1]), F::load(&v[2])], [F::load(&v[3]), F::load(&v[4]), F::load(&v[5])]); let n = get3(6); let len = root(dot(n, n)); let some = len.ne(zero); let k = one / len; let normal = [some.pick(n[0] * k, F::load(&v[6])), some.pick(n[1] * k, F::load(&v[7])), some.pick(n[2] * k, F::load(&v[8]))];
    // A bumped normal that would reflect into the surface has to be bent, which is rare and done one by one.
    let mut sn = normal; let k = F::of(2.0) * dot(normal, wi); let up = dot(ng, [k * normal[0] - wi[0], k * normal[1] - wi[1], k * normal[2] - wi[2]]); let limit = (F::of(0.9) * dot(wi, ng)).min(F::of(0.01));
    if bits(limit.le(up)) & all != all && hits.iter().any(|h| h.flags & generated::F_BUMP != 0) {
        let x = [normal[0].to(), normal[1].to(), normal[2].to()]; let mut y = [[0.0f32; 8]; 3]; for (l, h) in hits.iter().enumerate() { let s = generated::spec_normal(h, Vec3::new(x[0][l], x[1][l], x[2][l])); (y[0][l], y[1][l], y[2][l]) = (s.x, s.y, s.z); } sn = [F::load(&y[0]), F::load(&y[1]), F::load(&y[2])];
    }
    let mu = dot(wi, sn);
    let multi = a[32] & 1 != 0; let max0 = |c: V| -> V { [c[0].max(zero), c[1].max(zero), c[2].max(zero)] }; let min1 = |c: V| -> V { [c[0].min(one), c[1].min(one), c[2].min(one)] }; let each = |c: V, k: F| -> V { [c[0] * k, c[1] * k, c[2] * k] }; let mul = |a: V, b: V| -> V { [a[0] * b[0], a[1] * b[1], a[2] * b[2]] };
    let toward = |a: V, b: F, t: F| -> V { [a[0] + t * (b - a[0]), a[1] + t * (b - a[1]), a[2] + t * (b - a[2])] }; let int = |x: u32| F::of(f32::from_bits(x));
    let base = max0(get3(1)); let color = min1(base); let ior = get(4).max(F::of(1e-5)); let q = get(3).saturate(); let alpha = q * q; let alpha = alpha.saturate(); let tint = max0(get3(15)); let film = get(30); let rough = root(root(alpha * alpha)); let smooth = bits((alpha * alpha).le(F::of(2e-10)));
    let (e, avg) = if multi { (table2(rough, mu, I::of(generated::T_GGX_E), 32), table1(rough, I::of(generated::T_GGX_EAVG), 32)) } else { (one, one) }; let mut left = w; let metallic = get(2).saturate(); let metal = cut.lt(metallic);
    if bits(metal) & all != 0 {
        let m = (metallic * left).max(zero); let on = bits(metal.and(cut.le(avg3([m, m, m])))) & all;
        if on != 0 {
            let t = min1(tint); let white = same(t[0], one).and(same(t[1], one)).and(same(t[2], one)); let k = toward(color, one, F::of(generated::F82_5)); let bend = |k: F, t: F| white.pick(zero, F::of(generated::F82_K) * k * (one - t)); let c1 = [bend(k[0], t[0]), bend(k[1], t[1]), bend(k[2], t[2])];
            let mut sample = avg3([m, m, m]) * avg3(toward(color, one, table3(rough, mu, F::of(0.5), generated::T_SCHLICK_S))); let mut weight = [m, m, m]; let mut scale = one;
            if multi { let f = toward(color, one, F::of(0.047_619_05)); let g = F::of(0.007_936_508); let (s, d, k) = energy(e, avg, [f[0] - c1[0] * g, f[1] - c1[1] * g, f[2] - c1[2] * g]); scale = s; weight = mul(weight, d); sample = sample * k; }
            push(out, on, [[weight[0], weight[1], weight[2], int(generated::K_GGX), sn[0], sn[1], sn[2], sample], [zero, zero, zero, alpha, color[0], color[1], color[2], alpha], [c1[0], c1[1], c1[2], one, zero, zero, zero, scale], [zero, zero, zero, zero, film, zero, int(4), zero]], smooth);
        }
        left = metal.pick(left * (one - metallic), left);
    }
    let level = get(14).max(zero); let half = same(level, F::of(0.5)); let f0 = f0_of_ior(ior); let raised = f0 * (F::of(2.0) * level); let f0 = half.pick(f0, raised); let s = root(raised.max(zero).min(F::of(0.99))); let other = (one + s) / (one - s); let eta = half.pick(ior, ior.lt(one).pick(one / other, other));
    let m = left.max(zero); let on = bits(eta.ne(one).and(cut.le(avg3([m, m, m])))) & all;
    if on != 0 {
        let c0 = each(tint, f0); let c0 = [c0[0].saturate(), c0[1].saturate(), c0[2].saturate()]; let z = root(((eta - one) / (eta + one)).abs()); let albedo = toward(c0, one, table3(rough, mu, z, generated::T_IOR_S)); let mut sample = avg3([m, m, m]) * avg3(albedo); let mut weight = [m, m, m]; let mut scale = one;
        if multi {
            let f = f0_of_ior(eta); let low = F::of(0.997118) + eta * (F::of(0.1014) - eta * (F::of(0.965241) + eta * F::of(0.130607))); let high = (eta - one) / (F::of(4.08567) + F::of(1.00071) * eta); let fss = eta.lt(one).pick(low, high);
            let (s, d, k) = energy(e, avg, toward(c0, one, ((fss - f) / (one - f)).saturate())); scale = s; weight = mul(weight, d); sample = sample * k;
        }
        push(out, on, [[weight[0], weight[1], weight[2], int(generated::K_GGX), sn[0], sn[1], sn[2], sample], [zero, zero, zero, alpha, c0[0], c0[1], c0[2], alpha], [one, one, one, eta, one, one, one, scale], [zero, zero, zero, zero - eta, film, zero, int(3), zero]], smooth);
        let took = mul(weight, albedo); let share = (took[0] / left).max((took[1] / left).max(took[2] / left)); let under = left * (one - share).saturate(); let lanes = I(_mm256_and_si256(_mm256_sllv_epi32(_mm256_set1_epi32(on as i32), _mm256_set_epi32(24, 25, 26, 27, 28, 29, 30, 31)), _mm256_set1_epi32(i32::MIN))); left = M(_mm256_castsi256_ps(lanes.0)).pick(under, left);
    }
    let d = max0(each(base, left)); let share = avg3(d); push(out, bits(cut.le(share)) & all, [[d[0], d[1], d[2], int(generated::K_DIFFUSE), normal[0], normal[1], normal[2], share], [zero; 8], [zero, zero, zero, one, zero, zero, zero, one], [zero; 8]], 0); true
}

/// n_map_range.
#[target_feature(enable = "avx2")]
fn map_range(a: &[u32], to: u32, r: &mut [[f32; 32]], n: usize) {
    let (zero, one, mode) = (F::of(0.0), F::of(1.0), a[6]);
    for at in (0..n).step_by(8) {
        let get = |i: usize| F::load(r[a[i] as usize][at..at + 8].first_chunk().unwrap()); let (x, a0, b0, lo, hi) = (get(0), get(1), get(2), get(3), get(4));
        let f = match mode {
            0 => (x - a0) / (b0 - a0), 1 => { let s = get(5); zero.lt(s).pick(((x - a0) / (b0 - a0) * (s + one)).floor() / s, zero) }
            _ => { let l = a0.min(b0); let t = ((x - l) / (a0.max(b0) - l)).saturate(); let f = if mode == 2 { (F::of(3.0) - F::of(2.0) * t) * (t * t) } else { t * t * t * (t * (t * F::of(6.0) - F::of(15.0)) + F::of(10.0)) }; b0.lt(a0).pick(one - f, f) }
        };
        let v = lo + f * (hi - lo); let v = if a[7] != 0 && mode < 2 { v.max(lo.min(hi)).min(lo.max(hi)) } else { v }; r[to as usize][at..at + 8].copy_from_slice(&same(a0, b0).pick(zero, v).to());
    }
}
/// n_color_ramp. `table` holds a[2] colours.
#[target_feature(enable = "avx2")]
fn color_ramp(a: &[u32], to: u32, r: &mut [[f32; 32]], n: usize, table: &[f32]) {
    let last = a[2] - 1; assert!(a[2] > 0 && a[2] < 1 << 20 && table.len() >= a[2] as usize * 4);
    for at in (0..n).step_by(8) {
        let f = F::load(r[a[0] as usize][at..at + 8].first_chunk().unwrap()).saturate() * F::of(last as f32); let i = I(_mm256_min_epi32(f.int().0, I::of(last).0)); let j = I(_mm256_min_epi32(i.add(I::of(1)).0, I::of(last).0)); let t = f - i.float(); let blend = F::of(0.0).lt(t);
        for k in 0..4 {
            // SAFETY: i and j are at most a[2] - 1 and not negative, and the table holds four numbers for each, as asserted.
            let get = |i: I| unsafe { F(_mm256_i32gather_ps::<4>(table.as_ptr(), I(_mm256_slli_epi32::<2>(i.0)).add(I::of(k)).0)) }; let c = get(i); let c = if a[3] != 0 { blend.pick((F::of(1.0) - t) * c + t * get(j), c) } else { c };
            r[to as usize + k as usize][at..at + 8].copy_from_slice(&c.to());
        }
    }
}
/// Runs an op for points 0..n if there is a fast version of it here.
#[allow(clippy::too_many_arguments)]
pub fn run(f: Fn, a: &[u32], to: u32, r: &mut [[f32; 32]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) -> bool {
    if !std::arch::is_x86_feature_detected!("avx2") { return false; }
    if f == Fn::CPrincipled {
        for at in (0..n).step_by(8) {
            let end = (at + 8).min(n);
            // SAFETY: the processor has AVX2, as asked above.
            if !unsafe { principled(a, r, at, &hits[at..end], &mut out[at..end]) } {
                // One point of the eight is out of the ordinary: they go through the general code.
                let mut own: [[f32; 8]; 64] = [[0.0; 8]; 64]; let mut b = [0u32; 33]; let mut used = 0; for (i, t) in generated::DEFS[f as usize].args.iter().enumerate() { let k = t.width(); if k == 0 { b[i] = a[i]; continue; } b[i] = used as u32; for c in 0..k { own[used + c].copy_from_slice(&r[a[i] as usize + c][at..at + 8]); } used += k; }
                generated::run::<8>(f, &b, 0, &mut own, end - at, &[], &hits[at..end], &mut out[at..end]);
            }
        }
        return true;
    }
    if f == Fn::MapRange {
        // SAFETY: the processor has AVX2, as asked above.
        unsafe { map_range(a, to, r, n) }; return true;
    }
    if f == Fn::ColorRamp {
        let Some(table) = ctx.get(a[1] as usize..).filter(|t| a[2] > 0 && a[2] < 1 << 20 && t.len() >= a[2] as usize * 4) else { return false };
        // SAFETY: the processor has AVX2, as asked above.
        unsafe { color_ramp(a, to, r, n, table) }; return true;
    }
    if f == Fn::Bump {
        // SAFETY: the processor has AVX2, as asked above.
        unsafe { bump(a, to, r, n) }; return true;
    }
    let color = match f { Fn::NoiseValue => false, Fn::NoiseColor => true, _ => return false };
    let go = match (a[9], color) { (2, false) => noise::<2, false>, (3, false) => noise::<3, false>, (4, false) => noise::<4, false>, (2, true) => noise::<2, true>, (3, true) => noise::<3, true>, (4, true) => noise::<4, true>, _ => return false };
    // SAFETY: the processor has AVX2, as asked above.
    unsafe { go(a, to, r, n) }; true
}
