//! What generated.rs is written against: WGSL's builtins over f32 and glam vectors, and register access for the interpreter.
use xen_core::glam::*;
pub use crate::perlin::{perlin2, perlin3, perlin4};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty { F1, F2, F3, F4, /// Immediate unsigned, signed, flag.
    U, I, B }
impl Ty { pub fn width(self) -> usize { match self { Ty::F1 => 1, Ty::F2 => 2, Ty::F3 => 3, Ty::F4 => 4, _ => 0 } } }
#[derive(Debug)]
pub struct FnDef { pub name: &'static str, pub args: &'static [Ty], /// Field name (empty: the value itself) and type, in register order.
    pub ret: &'static [(&'static str, Ty)] }

#[inline(always)]
pub fn get<const K: usize, const L: usize>(r: &[[f32; L]], a: u32) -> [[f32; L]; K] { let s = &r[a as usize..a as usize + K]; std::array::from_fn(|i| s[i]) }
#[inline(always)]
pub fn put<const K: usize, const L: usize>(r: &mut [[f32; L]], a: u32, v: &[[f32; L]; K]) { r[a as usize..a as usize + K].copy_from_slice(v) }
#[inline(always)]
pub fn ramp(ctx: &[f32], i: u32) -> f32 { ctx.get(i as usize).copied().unwrap_or(0.0) }

pub trait V: Copy { fn map(self, f: impl Fn(f32) -> f32) -> Self; fn zip(self, o: Self, f: impl Fn(f32, f32) -> f32) -> Self; }
impl V for f32 { #[inline(always)] fn map(self, f: impl Fn(f32) -> f32) -> Self { f(self) } #[inline(always)] fn zip(self, o: Self, f: impl Fn(f32, f32) -> f32) -> Self { f(self, o) } }
impl V for Vec2 { #[inline(always)] fn map(self, f: impl Fn(f32) -> f32) -> Self { Vec2::new(f(self.x), f(self.y)) } #[inline(always)] fn zip(self, o: Self, f: impl Fn(f32, f32) -> f32) -> Self { Vec2::new(f(self.x, o.x), f(self.y, o.y)) } }
impl V for Vec3 { #[inline(always)] fn map(self, f: impl Fn(f32) -> f32) -> Self { Vec3::new(f(self.x), f(self.y), f(self.z)) } #[inline(always)] fn zip(self, o: Self, f: impl Fn(f32, f32) -> f32) -> Self { Vec3::new(f(self.x, o.x), f(self.y, o.y), f(self.z, o.z)) } }
impl V for Vec4 { #[inline(always)] fn map(self, f: impl Fn(f32) -> f32) -> Self { Vec4::new(f(self.x), f(self.y), f(self.z), f(self.w)) } #[inline(always)] fn zip(self, o: Self, f: impl Fn(f32, f32) -> f32) -> Self { Vec4::new(f(self.x, o.x), f(self.y, o.y), f(self.z, o.z), f(self.w, o.w)) } }

/// Absolute value, minimum and maximum also exist for integers.
pub trait N: Copy { fn abs_(self) -> Self; fn min_(self, o: Self) -> Self; fn max_(self, o: Self) -> Self; }
macro_rules! float { ($($t:ty),*) => { $(impl N for $t { #[inline(always)] fn abs_(self) -> Self { V::map(self, f32::abs) } #[inline(always)] fn min_(self, o: Self) -> Self { V::zip(self, o, |a, b| if b < a { b } else { a }) } #[inline(always)] fn max_(self, o: Self) -> Self { V::zip(self, o, |a, b| if a < b { b } else { a }) } })* } }
float!(f32, Vec2, Vec3, Vec4);
impl N for i32 { #[inline(always)] fn abs_(self) -> Self { self.wrapping_abs() } #[inline(always)] fn min_(self, o: Self) -> Self { Ord::min(self, o) } #[inline(always)] fn max_(self, o: Self) -> Self { Ord::max(self, o) } }
impl N for u32 { #[inline(always)] fn abs_(self) -> Self { self } #[inline(always)] fn min_(self, o: Self) -> Self { Ord::min(self, o) } #[inline(always)] fn max_(self, o: Self) -> Self { Ord::max(self, o) } }
macro_rules! intv { ($($t:ty),*) => { $(impl N for $t { #[inline(always)] fn abs_(self) -> Self { self.abs() } #[inline(always)] fn min_(self, o: Self) -> Self { self.min(o) } #[inline(always)] fn max_(self, o: Self) -> Self { self.max(o) } })* } }
intv!(IVec2, IVec3, IVec4);
#[inline(always)] pub fn abs<T: N>(a: T) -> T { a.abs_() }
#[inline(always)] pub fn min<T: N>(a: T, b: T) -> T { a.min_(b) }
#[inline(always)] pub fn max<T: N>(a: T, b: T) -> T { a.max_(b) }
#[inline(always)] pub fn clamp<T: N>(x: T, lo: T, hi: T) -> T { x.max_(lo).min_(hi) }
/// NaN becomes 0, as in Cycles.
#[inline(always)] pub fn saturate<T: V>(a: T) -> T { a.map(|x| if x > 0.0 { if x < 1.0 { x } else { 1.0 } } else { 0.0 }) }
macro_rules! unary { ($($n:ident $e:expr;)*) => { $(#[inline(always)] pub fn $n<T: V>(a: T) -> T { a.map($e) })* } }
unary! { cos f32::cos; cosh f32::cosh; sin f32::sin; sinh f32::sinh; tan f32::tan; tanh f32::tanh; acos f32::acos; asin f32::asin; atan f32::atan; ceil f32::ceil; floor f32::floor; round f32::round_ties_even; trunc f32::trunc;
  fract |x| x - x.floor(); exp f32::exp; exp2 f32::exp2; log f32::ln; log2 f32::log2; sqrt f32::sqrt; inversesqrt |x| 1.0 / x.sqrt(); sign |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }; radians f32::to_radians; degrees f32::to_degrees; }
#[inline(always)] pub fn atan2<T: V>(a: T, b: T) -> T { a.zip(b, f32::atan2) }
#[inline(always)] pub fn pow<T: V>(a: T, b: T) -> T { a.zip(b, f32::powf) }
#[inline(always)] pub fn fmod(a: f32, b: f32) -> f32 { a % b }
#[inline(always)] pub fn idiv<T: IntOps>(a: T, b: T) -> T { a.div(b) }
#[inline(always)] pub fn imod<T: IntOps>(a: T, b: T) -> T { a.rem(b) }
/// WGSL: x / 0 is x, x % 0 is 0.
pub trait IntOps { fn div(self, o: Self) -> Self; fn rem(self, o: Self) -> Self; }
impl IntOps for i32 { #[inline(always)] fn div(self, o: i32) -> i32 { if o == 0 { self } else { self.wrapping_div(o) } } #[inline(always)] fn rem(self, o: i32) -> i32 { if o == 0 { 0 } else { self.wrapping_rem(o) } } }
impl IntOps for u32 { #[inline(always)] fn div(self, o: u32) -> u32 { self.checked_div(o).unwrap_or(self) } #[inline(always)] fn rem(self, o: u32) -> u32 { self.checked_rem(o).unwrap_or(0) } }
/// The third argument may be a vector or a number.
pub trait MixT<T> { fn mix(a: T, b: T, t: Self) -> T; }
impl<T: V> MixT<T> for f32 { #[inline(always)] fn mix(a: T, b: T, t: f32) -> T { a.zip(b, |x, y| x * (1.0 - t) + y * t) } }
macro_rules! mixv { ($($t:ty),*) => { $(impl MixT<$t> for $t { #[inline(always)] fn mix(a: $t, b: $t, t: $t) -> $t { a * (<$t>::ONE - t) + b * t } })* } }
mixv!(Vec2, Vec3, Vec4);
#[inline(always)] pub fn mix<T, S: MixT<T>>(a: T, b: T, t: S) -> T { S::mix(a, b, t) }

#[allow(clippy::len_without_is_empty)] // a vector's length, as WGSL calls it
pub trait Vn: Copy { fn len(self) -> f32; fn unit(self) -> Self; fn sub(self, o: Self) -> Self; }
macro_rules! vn { ($($t:ty),*) => { $(impl Vn for $t { #[inline(always)] fn len(self) -> f32 { self.dot(self).sqrt() } #[inline(always)] fn unit(self) -> Self { self / self.dot(self).sqrt() } #[inline(always)] fn sub(self, o: Self) -> Self { self - o } })* } }
vn!(Vec2, Vec3, Vec4);
#[inline(always)] pub fn length<T: Vn>(a: T) -> f32 { a.len() }
#[inline(always)] pub fn normalize<T: Vn>(a: T) -> T { a.unit() }
#[inline(always)] pub fn distance<T: Vn>(a: T, b: T) -> f32 { a.sub(b).len() }

pub trait Bits { type F; type U; type I; fn f32s(self) -> Self::F; fn u32s(self) -> Self::U; fn i32s(self) -> Self::I; }
impl Bits for f32 { type F = f32; type U = u32; type I = i32; #[inline(always)] fn f32s(self) -> f32 { self } #[inline(always)] fn u32s(self) -> u32 { self.to_bits() } #[inline(always)] fn i32s(self) -> i32 { self.to_bits() as i32 } }
impl Bits for u32 { type F = f32; type U = u32; type I = i32; #[inline(always)] fn f32s(self) -> f32 { f32::from_bits(self) } #[inline(always)] fn u32s(self) -> u32 { self } #[inline(always)] fn i32s(self) -> i32 { self as i32 } }
impl Bits for i32 { type F = f32; type U = u32; type I = i32; #[inline(always)] fn f32s(self) -> f32 { f32::from_bits(self as u32) } #[inline(always)] fn u32s(self) -> u32 { self as u32 } #[inline(always)] fn i32s(self) -> i32 { self } }
macro_rules! bitsv { ($($t:ident $f:ident $u:ident $i:ident $n:expr;)*) => { $(impl Bits for $t { type F = $f; type U = $u; type I = $i;
  #[inline(always)] fn f32s(self) -> $f { $f::from_array(self.to_array().map(Bits::f32s)) } #[inline(always)] fn u32s(self) -> $u { $u::from_array(self.to_array().map(Bits::u32s)) } #[inline(always)] fn i32s(self) -> $i { $i::from_array(self.to_array().map(Bits::i32s)) } })* } }
bitsv! { Vec2 Vec2 UVec2 IVec2 2; Vec3 Vec3 UVec3 IVec3 3; Vec4 Vec4 UVec4 IVec4 4; UVec2 Vec2 UVec2 IVec2 2; UVec3 Vec3 UVec3 IVec3 3; UVec4 Vec4 UVec4 IVec4 4; IVec2 Vec2 UVec2 IVec2 2; IVec3 Vec3 UVec3 IVec3 3; IVec4 Vec4 UVec4 IVec4 4; }
pub trait Cast { type F; type U; type I; fn f32s(self) -> Self::F; fn u32s(self) -> Self::U; fn i32s(self) -> Self::I; }
macro_rules! castv { ($($t:ident $f:ident $u:ident $i:ident;)*) => { $(impl Cast for $t { type F = $f; type U = $u; type I = $i;
  #[inline(always)] fn f32s(self) -> $f { $f::from_array(self.to_array().map(|x| x as f32)) } #[inline(always)] fn u32s(self) -> $u { $u::from_array(self.to_array().map(|x| x as u32)) } #[inline(always)] fn i32s(self) -> $i { $i::from_array(self.to_array().map(|x| x as i32)) } })* } }
castv! { Vec2 Vec2 UVec2 IVec2; Vec3 Vec3 UVec3 IVec3; Vec4 Vec4 UVec4 IVec4; UVec2 Vec2 UVec2 IVec2; UVec3 Vec3 UVec3 IVec3; UVec4 Vec4 UVec4 IVec4; IVec2 Vec2 UVec2 IVec2; IVec3 Vec3 UVec3 IVec3; IVec4 Vec4 UVec4 IVec4; }
macro_rules! castb { ($($b:ident $f:ident $u:ident $i:ident [$($c:ident)*];)*) => { $(impl Cast for $b { type F = $f; type U = $u; type I = $i; #[inline(always)] fn f32s(self) -> $f { $f::new($(self.$c as u8 as f32),*) } #[inline(always)] fn u32s(self) -> $u { $u::new($(self.$c as u32),*) } #[inline(always)] fn i32s(self) -> $i { $i::new($(self.$c as i32),*) } })* } }
castb! { BVec2 Vec2 UVec2 IVec2 [x y]; BVec3 Vec3 UVec3 IVec3 [x y z]; BVec4 Vec4 UVec4 IVec4 [x y z w]; }

pub trait Cmp: Copy { type B; fn eq(self, o: Self) -> Self::B; fn ne(self, o: Self) -> Self::B; fn lt(self, o: Self) -> Self::B; fn le(self, o: Self) -> Self::B; fn gt(self, o: Self) -> Self::B; fn ge(self, o: Self) -> Self::B; }
pub trait Sel<T> { fn sel(self, f: T, t: T) -> T; }
macro_rules! cmpv { ($($t:ident $b:ident [$($c:ident)*];)*) => { $(impl Cmp for $t { type B = $b;
  #[inline(always)] fn eq(self, o: Self) -> $b { $b::new($(self.$c == o.$c),*) } #[inline(always)] fn ne(self, o: Self) -> $b { $b::new($(self.$c != o.$c),*) } #[inline(always)] fn lt(self, o: Self) -> $b { $b::new($(self.$c < o.$c),*) }
  #[inline(always)] fn le(self, o: Self) -> $b { $b::new($(self.$c <= o.$c),*) } #[inline(always)] fn gt(self, o: Self) -> $b { $b::new($(self.$c > o.$c),*) } #[inline(always)] fn ge(self, o: Self) -> $b { $b::new($(self.$c >= o.$c),*) } }
  impl Sel<$t> for $b { #[inline(always)] fn sel(self, f: $t, t: $t) -> $t { $t::new($(if self.$c { t.$c } else { f.$c }),*) } })* } }
cmpv! { Vec2 BVec2 [x y]; Vec3 BVec3 [x y z]; Vec4 BVec4 [x y z w]; UVec2 BVec2 [x y]; UVec3 BVec3 [x y z]; UVec4 BVec4 [x y z w]; IVec2 BVec2 [x y]; IVec3 BVec3 [x y z]; IVec4 BVec4 [x y z w]; }
#[inline(always)] pub fn sel<T, B: Sel<T>>(f: T, t: T, c: B) -> T { c.sel(f, t) }
