// Generated from wgsl/*.wgsl by tests/translate.rs (XEN_UPDATE=1 cargo test -p xen-shade --test translate). Do not edit.
#![allow(clippy::all, unused, non_snake_case)]
use crate::{bsdf::*, rt::{self, get, put, FnDef, Ty}, types::*};
use serde::{Deserialize, Serialize};
use xen_core::glam::*;
#[derive(Clone, Copy, Debug, Default)] pub struct VoroOut { pub distance: f32, pub color: Vec3, pub position: Vec4 }
#[derive(Clone, Copy, Debug, Default)] pub struct VoronoiOut { pub distance: f32, pub color: Vec3, pub position: Vec3, pub w: f32, pub radius: f32 }
#[derive(Clone, Copy, Debug, Default)] pub struct GaborOut { pub value: f32, pub phase: f32, pub intensity: f32 }
#[derive(Clone, Copy, Debug, Default)] pub struct Frame { pub x: Vec3, pub y: Vec3 }
#[derive(Clone, Copy, Debug, Default)] pub struct Polar { pub r: Vec2, pub phase: Vec2, pub cos_t: f32 }
#[derive(Clone, Copy, Debug, Default)] pub struct Conductor { pub r: Vec2, pub s: Vec2, pub p: Vec2 }
#[derive(Clone, Copy, Debug, Default)] pub struct Fres { pub r: Vec3, pub t: Vec3, pub cos_t: f32 }
#[derive(Clone, Copy, Debug, Default)] pub struct HairAngles { pub a: f32, pub b: f32, pub theta_r: f32, pub y: Vec3 }
#[derive(Clone, Copy, Debug, Default)] pub struct Chiang { pub x: Vec3, pub z: Vec3, pub so: f32, pub co: f32, pub phi_o: f32, pub go: f32, pub gt: f32, pub a0: Vec3, pub a1: Vec3, pub a2: Vec3, pub a3: Vec3, pub e: Vec4, pub sines: Vec4, pub cosines: Vec4 }
#[derive(Clone, Copy, Debug, Default)] pub struct Sheet { pub r: Vec3, pub t: Vec3 }
pub const XEN_MAX_CLOSURES: u32 = 16u32;
pub const T_CIE: u32 = 0u32;
pub const T_GGX_E: u32 = 243u32;
pub const T_GGX_EAVG: u32 = 1267u32;
pub const T_GLASS_E: u32 = 1299u32;
pub const T_GLASS_EAVG: u32 = 5395u32;
pub const T_INV_E: u32 = 5651u32;
pub const T_INV_EAVG: u32 = 9747u32;
pub const T_IOR_S: u32 = 10003u32;
pub const T_SCHLICK_S: u32 = 14099u32;
pub const T_SHEEN: u32 = 18195u32;
pub const T_FILM: u32 = 21267u32;
pub const TABLE_LEN: u32 = 24339u32;
pub const PI: f32 = 3.1415927f32;
pub const TAU: f32 = 6.2831855f32;
pub const INV_PI: f32 = 0.31830987f32;
pub const F_BACK: u32 = 256u32;
pub const F_CURVE: u32 = 512u32;
pub const F_BUMP: u32 = 1024u32;
pub const K_DIFFUSE: u32 = 1u32;
pub const K_OREN_NAYAR: u32 = 2u32;
pub const K_TRANSLUCENT: u32 = 3u32;
pub const K_ROUGH_TRANSLUCENT: u32 = 4u32;
pub const K_SHEEN: u32 = 5u32;
pub const K_VELVET: u32 = 6u32;
pub const K_DIFFUSE_TOON: u32 = 7u32;
pub const K_GGX: u32 = 10u32;
pub const K_GGX_REFRACTION: u32 = 11u32;
pub const K_GGX_GLASS: u32 = 12u32;
pub const K_BECKMANN: u32 = 13u32;
pub const K_BECKMANN_REFRACTION: u32 = 14u32;
pub const K_BECKMANN_GLASS: u32 = 15u32;
pub const K_THIN_GLASS: u32 = 16u32;
pub const K_ASHIKHMIN_SHIRLEY: u32 = 17u32;
pub const K_GLOSSY_TOON: u32 = 18u32;
pub const K_HAIR_R: u32 = 20u32;
pub const K_HAIR_T: u32 = 21u32;
pub const K_CHIANG: u32 = 22u32;
pub const K_HUANG: u32 = 23u32;
pub const K_TRANSPARENT: u32 = 30u32;
pub const K_PORTAL: u32 = 31u32;
pub const K_BSSRDF: u32 = 40u32;
pub const WEIGHT_CUTOFF: f32 = 1e-5f32;
pub const FILM_CUTOFF: f32 = 0.1f32;
pub const F82_5: f32 = 0.46266437f32;
pub const F82_K: f32 = 17.65129f32;
pub const NO_EVAL: BsdfEval = BsdfEval { value: Vec3::new(0.0f32, 0.0f32, 0.0f32), pdf: 0.0f32 };
pub const NO_REFL: u32 = 2048u32;
pub const NO_REFR: u32 = 4096u32;
pub const K_VOLUME_HG: u32 = 50u32;
pub const K_VOLUME_RAYLEIGH: u32 = 51u32;
pub const K_VOLUME_DRAINE: u32 = 52u32;
pub const K_VOLUME_FOURNIER: u32 = 53u32;
#[inline]
pub fn sqr(a_x: f32) -> f32 {
 return (a_x * a_x);
}
#[inline]
pub fn sqr3(a_x: Vec3) -> Vec3 {
 return (a_x * a_x);
}
#[inline]
pub fn avg3(a_c: Vec3) -> f32 {
 return (((a_c.x + a_c.y) + a_c.z) * 0.33333334f32);
}
#[inline]
pub fn max3(a_c: Vec3) -> f32 {
 return rt::max(a_c.x, rt::max(a_c.y, a_c.z));
}
#[inline]
pub fn is_zero3(a_c: Vec3) -> bool {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 if (a_c.x == 0.0f32) {
 v0_ = (a_c.y == 0.0f32);
 } else {
 v0_ = false;
 }
 let e10 = v0_;
 if e10 {
 v1_ = (a_c.z == 0.0f32);
 } else {
 v1_ = false;
 }
 let e17 = v1_;
 return e17;
}
#[inline]
pub fn eq3(a_a: Vec3, a_b: Vec3) -> bool {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 if (a_a.x == a_b.x) {
 v0_ = (a_a.y == a_b.y);
 } else {
 v0_ = false;
 }
 let e11 = v0_;
 if e11 {
 v1_ = (a_a.z == a_b.z);
 } else {
 v1_ = false;
 }
 let e18 = v1_;
 return e18;
}
#[inline]
pub fn v3(a_x: f32) -> Vec3 {
 return Vec3::new(a_x, a_x, a_x);
}
#[inline]
pub fn lerp1(a_a: f32, a_b: f32, a_t: f32) -> f32 {
 return (a_a + (a_t * (a_b - a_a)));
}
#[inline]
pub fn lerp3(a_a: Vec3, a_b: Vec3, a_t: f32) -> Vec3 {
 return (a_a + (a_t * (a_b - a_a)));
}
#[inline]
pub fn safe_sqrt(a_x: f32) -> f32 {
 return rt::sqrt(rt::max(a_x, 0.0f32));
}
#[inline]
pub fn safe_div(a_a: f32, a_b: f32) -> f32 {
 if (a_b != 0.0f32) {
 return (a_a / a_b);
 }
 return 0.0f32;
}
#[inline]
pub fn safe_div3(a_a: Vec3, a_b: Vec3) -> Vec3 {
 let e4 = safe_div(a_a.x, a_b.x);
 let e7 = safe_div(a_a.y, a_b.y);
 let e10 = safe_div(a_a.z, a_b.z);
 return Vec3::new(e4, e7, e10);
}
#[inline]
pub fn inverse_lerp(a_a: f32, a_b: f32, a_x: f32) -> f32 {
 return ((a_x - a_a) / (a_b - a_a));
}
#[inline]
pub fn sign1(a_x: f32) -> f32 {
 return (if (a_x < 0.0f32) { (-1.0f32) } else { 1.0f32 });
}
#[inline]
pub fn safe_normalize(a_v: Vec3) -> Vec3 {
 let e2 = rt::sqrt((a_v).dot(a_v));
 if (e2 != 0.0f32) {
 return (a_v * (1.0f32 / e2));
 }
 return a_v;
}
#[inline]
pub fn safe_normalize_or(a_v: Vec3, a_f: Vec3) -> Vec3 {
 let e3 = rt::sqrt((a_v).dot(a_v));
 if (e3 != 0.0f32) {
 return (a_v * (1.0f32 / e3));
 }
 return a_f;
}
#[inline]
pub fn unit(a_v: Vec3) -> Vec3 {
 return (a_v / Vec3::splat(rt::sqrt(rt::max((a_v).dot(a_v), 1e-38f32))));
}
#[inline]
pub fn safe_pow(a_a: f32, a_b: f32) -> f32 {
 if (a_b == 0.0f32) {
 return 1.0f32;
 }
 if (a_a == 0.0f32) {
 return 0.0f32;
 }
 if (a_a < 0.0f32) {
 if (a_b != rt::trunc(a_b)) {
 return 0.0f32;
 }
 let e14 = rt::pow((-a_a), a_b);
 return (if (rt::abs(rt::fmod(a_b, 2.0f32)) == 1.0f32) { (-e14) } else { e14 });
 }
 return rt::pow(a_a, a_b);
}
#[inline]
pub fn safe_log(a_a: f32, a_b: f32) -> f32 {
 let mut v0_: bool = false;
 if (!(a_a <= 0.0f32)) {
 v0_ = (a_b <= 0.0f32);
 } else {
 v0_ = true;
 }
 let e10 = v0_;
 if e10 {
 return 0.0f32;
 }
 let e14 = safe_div(rt::log(a_a), rt::log(a_b));
 return e14;
}
#[inline]
pub fn wrap1(a_v: f32, a_hi: f32, a_lo: f32) -> f32 {
 let e3 = (a_hi - a_lo);
 if (e3 != 0.0f32) {
 return (a_v - (e3 * rt::floor(((a_v - a_lo) / e3))));
 }
 return a_lo;
}
#[inline]
pub fn smooth01(a_x: f32) -> f32 {
 let e1 = rt::saturate(a_x);
 return ((e1 * e1) * (3.0f32 - (2.0f32 * e1)));
}
#[inline]
pub fn lum(a_c: Vec3) -> f32 {
 return (a_c).dot(Vec3::new(0.212639f32, 0.71516865f32, 0.07219232f32));
}
#[inline]
pub fn rotate_axis(a_p: Vec3, a_axis: Vec3, a_angle: f32) -> Vec3 {
 let e3 = rt::cos(a_angle);
 return (((a_p * e3) + ((a_axis).cross(a_p) * rt::sin(a_angle))) + (a_axis * ((a_axis).dot(a_p) * (1.0f32 - e3))));
}
#[inline]
pub fn euler_matrix(a_e: Vec3) -> Mat3 {
 let e1 = rt::cos(a_e);
 let e2 = rt::sin(a_e);
 let e5 = (e1.y * e1.z);
 let e8 = (e1.y * e2.z);
 let e10 = (-e2.y);
 let e11 = Vec3::new(e5, e8, e10);
 let e20 = (((e2.y * e2.x) * e1.z) - (e1.x * e2.z));
 let e29 = (((e2.y * e2.x) * e2.z) + (e1.x * e1.z));
 let e32 = (e1.y * e2.x);
 let e33 = Vec3::new(e20, e29, e32);
 let e42 = (((e2.y * e1.x) * e1.z) + (e2.x * e2.z));
 let e51 = (((e2.y * e1.x) * e2.z) - (e2.x * e1.z));
 let e54 = (e1.y * e1.x);
 let e55 = Vec3::new(e42, e51, e54);
 return Mat3::from_cols(e11, e33, e55);
}
#[inline]
pub fn srgb_to_linear1(a_c: f32) -> f32 {
 if (a_c < 0.04045f32) {
 return (rt::max(a_c, 0.0f32) * 0.07739938f32);
 }
 return rt::pow(((a_c + 0.055f32) * 0.9478673f32), 2.4f32);
}
#[inline]
pub fn rot(a_x: u32, a_k: u32) -> u32 {
 return ((a_x << a_k) | (a_x >> (32u32).wrapping_sub(a_k)));
}
#[inline]
pub fn rot4(a_x: UVec4, a_k: u32) -> UVec4 {
 return ((a_x << UVec4::splat(a_k)) | (a_x >> UVec4::splat((32u32).wrapping_sub(a_k))));
}
#[inline]
pub fn jenkins_final(a_ia: u32, a_ib: u32, a_ic: u32) -> u32 {
 let mut v0_a: u32 = 0u32;
 let mut v1_b: u32 = 0u32;
 let mut v2_c: u32 = 0u32;
 v0_a = a_ia;
 v1_b = a_ib;
 v2_c = a_ic;
 let e6 = v2_c;
 let e7 = v1_b;
 v2_c = (e6 ^ e7);
 let e9 = v2_c;
 let e10 = v1_b;
 let e12 = rot(e10, 14u32);
 v2_c = (e9).wrapping_sub(e12);
 let e14 = v0_a;
 let e15 = v2_c;
 v0_a = (e14 ^ e15);
 let e17 = v0_a;
 let e18 = v2_c;
 let e20 = rot(e18, 11u32);
 v0_a = (e17).wrapping_sub(e20);
 let e22 = v1_b;
 let e23 = v0_a;
 v1_b = (e22 ^ e23);
 let e25 = v1_b;
 let e26 = v0_a;
 let e28 = rot(e26, 25u32);
 v1_b = (e25).wrapping_sub(e28);
 let e30 = v2_c;
 let e31 = v1_b;
 v2_c = (e30 ^ e31);
 let e33 = v2_c;
 let e34 = v1_b;
 let e36 = rot(e34, 16u32);
 v2_c = (e33).wrapping_sub(e36);
 let e38 = v0_a;
 let e39 = v2_c;
 v0_a = (e38 ^ e39);
 let e41 = v0_a;
 let e42 = v2_c;
 let e44 = rot(e42, 4u32);
 v0_a = (e41).wrapping_sub(e44);
 let e46 = v1_b;
 let e47 = v0_a;
 v1_b = (e46 ^ e47);
 let e49 = v1_b;
 let e50 = v0_a;
 let e52 = rot(e50, 14u32);
 v1_b = (e49).wrapping_sub(e52);
 let e54 = v2_c;
 let e55 = v1_b;
 v2_c = (e54 ^ e55);
 let e57 = v2_c;
 let e58 = v1_b;
 let e60 = rot(e58, 24u32);
 v2_c = (e57).wrapping_sub(e60);
 let e62 = v2_c;
 return e62;
}
#[inline]
pub fn jenkins_final4(a_ia: UVec4, a_ib: UVec4, a_ic: UVec4) -> UVec4 {
 let mut v0_a: UVec4 = UVec4::ZERO;
 let mut v1_b: UVec4 = UVec4::ZERO;
 let mut v2_c: UVec4 = UVec4::ZERO;
 v0_a = a_ia;
 v1_b = a_ib;
 v2_c = a_ic;
 let e6 = v2_c;
 let e7 = v1_b;
 v2_c = (e6 ^ e7);
 let e9 = v2_c;
 let e10 = v1_b;
 let e12 = rot4(e10, 14u32);
 v2_c = (e9).wrapping_sub(e12);
 let e14 = v0_a;
 let e15 = v2_c;
 v0_a = (e14 ^ e15);
 let e17 = v0_a;
 let e18 = v2_c;
 let e20 = rot4(e18, 11u32);
 v0_a = (e17).wrapping_sub(e20);
 let e22 = v1_b;
 let e23 = v0_a;
 v1_b = (e22 ^ e23);
 let e25 = v1_b;
 let e26 = v0_a;
 let e28 = rot4(e26, 25u32);
 v1_b = (e25).wrapping_sub(e28);
 let e30 = v2_c;
 let e31 = v1_b;
 v2_c = (e30 ^ e31);
 let e33 = v2_c;
 let e34 = v1_b;
 let e36 = rot4(e34, 16u32);
 v2_c = (e33).wrapping_sub(e36);
 let e38 = v0_a;
 let e39 = v2_c;
 v0_a = (e38 ^ e39);
 let e41 = v0_a;
 let e42 = v2_c;
 let e44 = rot4(e42, 4u32);
 v0_a = (e41).wrapping_sub(e44);
 let e46 = v1_b;
 let e47 = v0_a;
 v1_b = (e46 ^ e47);
 let e49 = v1_b;
 let e50 = v0_a;
 let e52 = rot4(e50, 14u32);
 v1_b = (e49).wrapping_sub(e52);
 let e54 = v2_c;
 let e55 = v1_b;
 v2_c = (e54 ^ e55);
 let e57 = v2_c;
 let e58 = v1_b;
 let e60 = rot4(e58, 24u32);
 v2_c = (e57).wrapping_sub(e60);
 let e62 = v2_c;
 return e62;
}
#[inline]
pub fn hash1(a_x: u32) -> u32 {
 let e3 = jenkins_final((3735928576u32).wrapping_add(a_x), 3735928576u32, 3735928576u32);
 return e3;
}
#[inline]
pub fn hash2(a_x: u32, a_y: u32) -> u32 {
 let e5 = jenkins_final((3735928580u32).wrapping_add(a_x), (3735928580u32).wrapping_add(a_y), 3735928580u32);
 return e5;
}
#[inline]
pub fn hash3(a_x: u32, a_y: u32, a_z: u32) -> u32 {
 let e7 = jenkins_final((3735928584u32).wrapping_add(a_x), (3735928584u32).wrapping_add(a_y), (3735928584u32).wrapping_add(a_z));
 return e7;
}
#[inline]
pub fn hash4(a_x: u32, a_y: u32, a_z: u32, a_w: u32) -> u32 {
 let mut v0_a: u32 = 0u32;
 let mut v1_b: u32 = 0u32;
 let mut v2_c: u32 = 0u32;
 v0_a = (3735928588u32).wrapping_add(a_x);
 v1_b = (3735928588u32).wrapping_add(a_y);
 v2_c = (3735928588u32).wrapping_add(a_z);
 let e11 = v0_a;
 let e12 = v2_c;
 v0_a = (e11).wrapping_sub(e12);
 let e14 = v0_a;
 let e15 = v2_c;
 let e17 = rot(e15, 4u32);
 v0_a = (e14 ^ e17);
 let e19 = v2_c;
 let e20 = v1_b;
 v2_c = (e19).wrapping_add(e20);
 let e22 = v1_b;
 let e23 = v0_a;
 v1_b = (e22).wrapping_sub(e23);
 let e25 = v1_b;
 let e26 = v0_a;
 let e28 = rot(e26, 6u32);
 v1_b = (e25 ^ e28);
 let e30 = v0_a;
 let e31 = v2_c;
 v0_a = (e30).wrapping_add(e31);
 let e33 = v2_c;
 let e34 = v1_b;
 v2_c = (e33).wrapping_sub(e34);
 let e36 = v2_c;
 let e37 = v1_b;
 let e39 = rot(e37, 8u32);
 v2_c = (e36 ^ e39);
 let e41 = v1_b;
 let e42 = v0_a;
 v1_b = (e41).wrapping_add(e42);
 let e44 = v0_a;
 let e45 = v2_c;
 v0_a = (e44).wrapping_sub(e45);
 let e47 = v0_a;
 let e48 = v2_c;
 let e50 = rot(e48, 16u32);
 v0_a = (e47 ^ e50);
 let e52 = v2_c;
 let e53 = v1_b;
 v2_c = (e52).wrapping_add(e53);
 let e55 = v1_b;
 let e56 = v0_a;
 v1_b = (e55).wrapping_sub(e56);
 let e58 = v1_b;
 let e59 = v0_a;
 let e61 = rot(e59, 19u32);
 v1_b = (e58 ^ e61);
 let e63 = v0_a;
 let e64 = v2_c;
 v0_a = (e63).wrapping_add(e64);
 let e66 = v2_c;
 let e67 = v1_b;
 v2_c = (e66).wrapping_sub(e67);
 let e69 = v2_c;
 let e70 = v1_b;
 let e72 = rot(e70, 4u32);
 v2_c = (e69 ^ e72);
 let e74 = v1_b;
 let e75 = v0_a;
 v1_b = (e74).wrapping_add(e75);
 let e77 = v0_a;
 let e79 = v1_b;
 let e80 = v2_c;
 let e81 = jenkins_final((e77).wrapping_add(a_w), e79, e80);
 return e81;
}
#[inline]
pub fn u01(a_h: u32) -> f32 {
 return (((a_h) as f32) * 2.3283064e-10f32);
}
#[inline]
pub fn hf1(a_k: f32) -> f32 {
 let e2 = hash1(rt::Bits::u32s(a_k));
 let e3 = u01(e2);
 return e3;
}
#[inline]
pub fn hf2(a_k: Vec2) -> f32 {
 let e5 = hash2(rt::Bits::u32s(a_k.x), rt::Bits::u32s(a_k.y));
 let e6 = u01(e5);
 return e6;
}
#[inline]
pub fn hf3(a_k: Vec3) -> f32 {
 let e7 = hash3(rt::Bits::u32s(a_k.x), rt::Bits::u32s(a_k.y), rt::Bits::u32s(a_k.z));
 let e8 = u01(e7);
 return e8;
}
#[inline]
pub fn hf4(a_k: Vec4) -> f32 {
 let e9 = hash4(rt::Bits::u32s(a_k.x), rt::Bits::u32s(a_k.y), rt::Bits::u32s(a_k.z), rt::Bits::u32s(a_k.w));
 let e10 = u01(e9);
 return e10;
}
#[inline]
pub fn hf1_3(a_k: f32) -> Vec3 {
 let e1 = hf1(a_k);
 let e4 = hf2(Vec2::new(a_k, 1.0f32));
 let e7 = hf2(Vec2::new(a_k, 2.0f32));
 return Vec3::new(e1, e4, e7);
}
#[inline]
pub fn hf2_3(a_k: Vec2) -> Vec3 {
 let e1 = hf2(a_k);
 let e4 = hf3(Vec3::new((a_k).x, (a_k).y, 1.0f32));
 let e7 = hf3(Vec3::new((a_k).x, (a_k).y, 2.0f32));
 return Vec3::new(e1, e4, e7);
}
#[inline]
pub fn hf3_3(a_k: Vec3) -> Vec3 {
 let e1 = hf3(a_k);
 let e4 = hf4(Vec4::new((a_k).x, (a_k).y, (a_k).z, 1.0f32));
 let e7 = hf4(Vec4::new((a_k).x, (a_k).y, (a_k).z, 2.0f32));
 return Vec3::new(e1, e4, e7);
}
#[inline]
pub fn hf4_3(a_k: Vec4) -> Vec3 {
 let e1 = hf4(a_k);
 let e3 = hf4(Vec4::new(a_k.z, a_k.x, a_k.w, a_k.y));
 let e5 = hf4(Vec4::new(a_k.w, a_k.z, a_k.y, a_k.x));
 return Vec3::new(e1, e3, e5);
}
#[inline]
pub fn hf3_2(a_k: Vec3) -> Vec2 {
 let e1 = hf3(a_k);
 let e3 = hf3(Vec3::new(a_k.z, a_k.x, a_k.y));
 return Vec2::new(e1, e3);
}
#[inline]
pub fn pcg2(a_k: IVec2) -> Vec2 {
 let mut v0_v: UVec2 = UVec2::ZERO;
 v0_v = ((rt::Bits::u32s(a_k)).wrapping_mul(UVec2::splat(1664525u32))).wrapping_add(UVec2::splat(1013904223u32));
 let e10 = v0_v.x;
 let e12 = v0_v.y;
 v0_v.x = (e10).wrapping_add((e12).wrapping_mul(1664525u32));
 let e17 = v0_v.y;
 let e19 = v0_v.x;
 v0_v.y = (e17).wrapping_add((e19).wrapping_mul(1664525u32));
 let e23 = v0_v;
 let e24 = v0_v;
 v0_v = (e23 ^ rt::Bits::u32s((rt::Bits::i32s(e24) >> UVec2::splat(16u32))));
 let e32 = v0_v.x;
 let e34 = v0_v.y;
 v0_v.x = (e32).wrapping_add((e34).wrapping_mul(1664525u32));
 let e39 = v0_v.y;
 let e41 = v0_v.x;
 v0_v.y = (e39).wrapping_add((e41).wrapping_mul(1664525u32));
 let e45 = v0_v;
 return (rt::Cast::f32s((e45 & UVec2::splat(2147483647u32))) * 4.656613e-10f32);
}
#[inline]
pub fn pcg3(a_k: IVec3) -> Vec3 {
 let mut v0_v: UVec3 = UVec3::ZERO;
 v0_v = ((rt::Bits::u32s(a_k)).wrapping_mul(UVec3::splat(1664525u32))).wrapping_add(UVec3::splat(1013904223u32));
 let e10 = v0_v.x;
 let e12 = v0_v.y;
 let e14 = v0_v.z;
 v0_v.x = (e10).wrapping_add((e12).wrapping_mul(e14));
 let e18 = v0_v.y;
 let e20 = v0_v.z;
 let e22 = v0_v.x;
 v0_v.y = (e18).wrapping_add((e20).wrapping_mul(e22));
 let e26 = v0_v.z;
 let e28 = v0_v.x;
 let e30 = v0_v.y;
 v0_v.z = (e26).wrapping_add((e28).wrapping_mul(e30));
 let e33 = v0_v;
 let e34 = v0_v;
 v0_v = (e33 ^ rt::Bits::u32s((rt::Bits::i32s(e34) >> UVec3::splat(16u32))));
 let e42 = v0_v.x;
 let e44 = v0_v.y;
 let e46 = v0_v.z;
 v0_v.x = (e42).wrapping_add((e44).wrapping_mul(e46));
 let e50 = v0_v.y;
 let e52 = v0_v.z;
 let e54 = v0_v.x;
 v0_v.y = (e50).wrapping_add((e52).wrapping_mul(e54));
 let e58 = v0_v.z;
 let e60 = v0_v.x;
 let e62 = v0_v.y;
 v0_v.z = (e58).wrapping_add((e60).wrapping_mul(e62));
 let e65 = v0_v;
 return (rt::Cast::f32s((e65 & UVec3::splat(2147483647u32))) * 4.656613e-10f32);
}
#[inline]
pub fn pcg4(a_k: IVec4) -> Vec4 {
 let mut v0_v: UVec4 = UVec4::ZERO;
 v0_v = ((rt::Bits::u32s(a_k)).wrapping_mul(UVec4::splat(1664525u32))).wrapping_add(UVec4::splat(1013904223u32));
 let e10 = v0_v.x;
 let e12 = v0_v.y;
 let e14 = v0_v.w;
 v0_v.x = (e10).wrapping_add((e12).wrapping_mul(e14));
 let e18 = v0_v.y;
 let e20 = v0_v.z;
 let e22 = v0_v.x;
 v0_v.y = (e18).wrapping_add((e20).wrapping_mul(e22));
 let e26 = v0_v.z;
 let e28 = v0_v.x;
 let e30 = v0_v.y;
 v0_v.z = (e26).wrapping_add((e28).wrapping_mul(e30));
 let e34 = v0_v.w;
 let e36 = v0_v.y;
 let e38 = v0_v.z;
 v0_v.w = (e34).wrapping_add((e36).wrapping_mul(e38));
 let e41 = v0_v;
 let e42 = v0_v;
 v0_v = (e41 ^ rt::Bits::u32s((rt::Bits::i32s(e42) >> UVec4::splat(16u32))));
 let e50 = v0_v.x;
 let e52 = v0_v.y;
 let e54 = v0_v.w;
 v0_v.x = (e50).wrapping_add((e52).wrapping_mul(e54));
 let e58 = v0_v.y;
 let e60 = v0_v.z;
 let e62 = v0_v.x;
 v0_v.y = (e58).wrapping_add((e60).wrapping_mul(e62));
 let e66 = v0_v.z;
 let e68 = v0_v.x;
 let e70 = v0_v.y;
 v0_v.z = (e66).wrapping_add((e68).wrapping_mul(e70));
 let e74 = v0_v.w;
 let e76 = v0_v.y;
 let e78 = v0_v.z;
 v0_v.w = (e74).wrapping_add((e76).wrapping_mul(e78));
 let e81 = v0_v;
 return (rt::Cast::f32s((e81 & UVec4::splat(2147483647u32))) * 4.656613e-10f32);
}
#[inline]
pub fn rgb_to_hsv(a_c: Vec3) -> Vec3 {
 let mut v0_h: f32 = 0.0f32;
 let mut v1_s: f32 = 0.0f32;
 let e1 = max3(a_c);
 let e7 = (e1 - rt::min(a_c.x, rt::min(a_c.y, a_c.z)));
 if (e1 != 0.0f32) {
 v1_s = (e7 / e1);
 }
 let e15 = v1_s;
 if (e15 != 0.0f32) {
 let e18 = v3(e1);
 let e21 = ((e18 - a_c) / Vec3::splat(e7));
 if (a_c.x == e1) {
 v0_h = (e21.z - e21.y);
 } else {
 if (a_c.y == e1) {
 v0_h = ((2.0f32 + e21.x) - e21.z);
 } else {
 v0_h = ((4.0f32 + e21.y) - e21.x);
 }
 }
 let e39 = v0_h;
 v0_h = (e39 / 6.0f32);
 let e42 = v0_h;
 if (e42 < 0.0f32) {
 let e45 = v0_h;
 v0_h = (e45 + 1.0f32);
 }
 }
 let e48 = v0_h;
 let e49 = v1_s;
 return Vec3::new(e48, e49, e1);
}
#[inline]
pub fn hsv_to_rgb(a_c: Vec3) -> Vec3 {
 let e1 = a_c.z;
 if (a_c.y == 0.0f32) {
 let e5 = v3(e1);
 return e5;
 }
 let e13 = ((if (a_c.x == 1.0f32) { 0.0f32 } else { a_c.x }) * 6.0f32);
 let e14 = rt::floor(e13);
 let e15 = (e13 - e14);
 let e19 = (e1 * (1.0f32 - a_c.y));
 let e24 = (e1 * (1.0f32 - (a_c.y * e15)));
 let e31 = (e1 * (1.0f32 - (a_c.y * (1.0f32 - e15))));
 if (e14 == 0.0f32) {
 return Vec3::new(e1, e31, e19);
 }
 if (e14 == 1.0f32) {
 return Vec3::new(e24, e1, e19);
 }
 if (e14 == 2.0f32) {
 return Vec3::new(e19, e1, e31);
 }
 if (e14 == 3.0f32) {
 return Vec3::new(e19, e24, e1);
 }
 if (e14 == 4.0f32) {
 return Vec3::new(e31, e19, e1);
 }
 return Vec3::new(e1, e19, e24);
}
#[inline]
pub fn rgb_to_hsl(a_c: Vec3) -> Vec3 {
 let mut v0_s: f32 = 0.0f32;
 let mut v1_h: f32 = 0.0f32;
 let e1 = max3(a_c);
 let e6 = rt::min(a_c.x, rt::min(a_c.y, a_c.z));
 let e11 = rt::min(1.0f32, ((e1 + e6) / 2.0f32));
 if (e1 == e6) {
 return Vec3::new(0.0f32, 0.0f32, e11);
 }
 let e16 = (e1 - e6);
 v0_s = (e16 / (e1 + e6));
 if (e11 > 0.5f32) {
 v0_s = (e16 / ((2.0f32 - e1) - e6));
 }
 if (e1 == a_c.x) {
 v1_h = (((a_c.y - a_c.z) / e16) + (if (a_c.y < a_c.z) { 6.0f32 } else { 0.0f32 }));
 } else {
 if (e1 == a_c.y) {
 v1_h = (((a_c.z - a_c.x) / e16) + 2.0f32);
 } else {
 v1_h = (((a_c.x - a_c.y) / e16) + 4.0f32);
 }
 }
 let e54 = v1_h;
 let e56 = (e54 / 6.0f32);
 let e57 = v0_s;
 return Vec3::new(e56, e57, e11);
}
#[inline]
pub fn hsl_to_rgb(a_c: Vec3) -> Vec3 {
 let e3 = (a_c.x * 6.0f32);
 let e8 = (rt::abs((e3 - 3.0f32)) - 1.0f32);
 let e13 = (2.0f32 - rt::abs((e3 - 2.0f32)));
 let e18 = (2.0f32 - rt::abs((e3 - 4.0f32)));
 let e22 = v3(0.5f32);
 let e36 = v3(a_c.z);
 return (((rt::saturate(Vec3::new(e8, e13, e18)) - e22) * ((1.0f32 - rt::abs(((2.0f32 * a_c.z) - 1.0f32))) * a_c.y)) + e36);
}
#[inline]
pub fn fade4(a_t: Vec4) -> Vec4 {
 return (((a_t * a_t) * a_t) * ((a_t * ((a_t * 6.0f32) - Vec4::splat(15.0f32))) + Vec4::splat(10.0f32)));
}
#[inline]
pub fn flip4(a_v: Vec4, a_h: UVec4, a_bit: u32) -> Vec4 {
 return rt::Bits::f32s((rt::Bits::u32s(a_v) ^ ((a_h >> UVec4::splat(a_bit)) << UVec4::splat(31u32))));
}
#[inline]
pub fn grad2(a_h7: UVec4, a_x: Vec4, a_y: Vec4) -> Vec4 {
 let e5 = (a_h7 & UVec4::splat(7u32));
 let e8 = rt::Cmp::lt(e5, UVec4::splat(4u32));
 let e11 = flip4(rt::sel(a_y, a_x, e8), e5, 0u32);
 let e16 = flip4((2.0f32 * rt::sel(a_x, a_y, e8)), e5, 1u32);
 return (e11 + e16);
}
#[inline]
pub fn grad3(a_hh: UVec4, a_x: Vec4, a_y: Vec4, a_z: Vec4) -> Vec4 {
 let e6 = (a_hh & UVec4::splat(15u32));
 let e19 = flip4(rt::sel(a_y, a_x, rt::Cmp::lt(e6, UVec4::splat(8u32))), e6, 0u32);
 let e25 = flip4(rt::sel(rt::sel(a_z, a_x, rt::Cmp::eq((e6 & UVec4::splat(13u32)), UVec4::splat(12u32))), a_y, rt::Cmp::lt(e6, UVec4::splat(4u32))), e6, 1u32);
 return (e19 + e25);
}
#[inline]
pub fn grad4(a_hh: UVec4, a_x: Vec4, a_y: Vec4, a_z: Vec4, a_w: Vec4) -> Vec4 {
 let e7 = (a_hh & UVec4::splat(31u32));
 let e13 = flip4(rt::sel(a_y, a_x, rt::Cmp::lt(e7, UVec4::splat(24u32))), e7, 0u32);
 let e19 = flip4(rt::sel(a_z, a_y, rt::Cmp::lt(e7, UVec4::splat(16u32))), e7, 1u32);
 let e26 = flip4(rt::sel(a_w, a_z, rt::Cmp::lt(e7, UVec4::splat(8u32))), e7, 2u32);
 return ((e13 + e19) + e26);
}
#[inline]
pub fn grad1(a_hh: u32, a_x: f32) -> f32 {
 let e3 = (a_hh & 15u32);
 let e8 = (1.0f32 + (((e3 & 7u32)) as f32));
 return ((if ((e3 & 8u32) != 0u32) { (-e8) } else { e8 }) * a_x);
}
#[inline]
pub fn perlin1(a_p: f32) -> f32 {
 let e1 = rt::floor(a_p);
 let e2 = (a_p - e1);
 let e4 = rt::Bits::u32s(((e1) as i32));
 let e15 = hash1(e4);
 let e16 = grad1(e15, e2);
 let e19 = hash1((e4).wrapping_add(1u32));
 let e22 = grad1(e19, (e2 - 1.0f32));
 return rt::mix(e16, e22, (((e2 * e2) * e2) * ((e2 * ((e2 * 6.0f32) - 15.0f32)) + 10.0f32)));
}
#[inline]
pub fn bilerp(a_g: Vec4, a_a: f32, a_b: f32) -> f32 {
 let e5 = rt::mix(Vec2::new(a_g.x, a_g.y), Vec2::new(a_g.z, a_g.w), a_a);
 return rt::mix(e5.x, e5.y, a_b);
}
pub use crate::rt::perlin2;
pub use crate::rt::perlin3;
#[inline]
pub fn hash4x4(a_x: u32, a_y: UVec4, a_z: UVec4, a_w: u32) -> UVec4 {
 let mut v0_a: UVec4 = UVec4::ZERO;
 let mut v1_b: UVec4 = UVec4::ZERO;
 let mut v2_c: UVec4 = UVec4::ZERO;
 let e5 = UVec4::splat(3735928588u32);
 v0_a = (e5).wrapping_add(UVec4::splat(a_x));
 v1_b = (e5).wrapping_add(a_y);
 v2_c = (e5).wrapping_add(a_z);
 let e13 = v0_a;
 let e14 = v2_c;
 v0_a = (e13).wrapping_sub(e14);
 let e16 = v0_a;
 let e17 = v2_c;
 let e19 = rot4(e17, 4u32);
 v0_a = (e16 ^ e19);
 let e21 = v2_c;
 let e22 = v1_b;
 v2_c = (e21).wrapping_add(e22);
 let e24 = v1_b;
 let e25 = v0_a;
 v1_b = (e24).wrapping_sub(e25);
 let e27 = v1_b;
 let e28 = v0_a;
 let e30 = rot4(e28, 6u32);
 v1_b = (e27 ^ e30);
 let e32 = v0_a;
 let e33 = v2_c;
 v0_a = (e32).wrapping_add(e33);
 let e35 = v2_c;
 let e36 = v1_b;
 v2_c = (e35).wrapping_sub(e36);
 let e38 = v2_c;
 let e39 = v1_b;
 let e41 = rot4(e39, 8u32);
 v2_c = (e38 ^ e41);
 let e43 = v1_b;
 let e44 = v0_a;
 v1_b = (e43).wrapping_add(e44);
 let e46 = v0_a;
 let e47 = v2_c;
 v0_a = (e46).wrapping_sub(e47);
 let e49 = v0_a;
 let e50 = v2_c;
 let e52 = rot4(e50, 16u32);
 v0_a = (e49 ^ e52);
 let e54 = v2_c;
 let e55 = v1_b;
 v2_c = (e54).wrapping_add(e55);
 let e57 = v1_b;
 let e58 = v0_a;
 v1_b = (e57).wrapping_sub(e58);
 let e60 = v1_b;
 let e61 = v0_a;
 let e63 = rot4(e61, 19u32);
 v1_b = (e60 ^ e63);
 let e65 = v0_a;
 let e66 = v2_c;
 v0_a = (e65).wrapping_add(e66);
 let e68 = v2_c;
 let e69 = v1_b;
 v2_c = (e68).wrapping_sub(e69);
 let e71 = v2_c;
 let e72 = v1_b;
 let e74 = rot4(e72, 4u32);
 v2_c = (e71 ^ e74);
 let e76 = v1_b;
 let e77 = v0_a;
 v1_b = (e76).wrapping_add(e77);
 let e79 = v0_a;
 let e82 = v1_b;
 let e83 = v2_c;
 let e84 = jenkins_final4((e79).wrapping_add(UVec4::splat(a_w)), e82, e83);
 return e84;
}
pub use crate::rt::perlin4;
#[inline]
pub fn far1(a_p: f32) -> f32 {
 if (rt::abs(a_p) < 100000.0f32) {
 return a_p;
 }
 return (rt::fmod(a_p, 100000.0f32) + (if (rt::abs(a_p) >= 1000000.0f32) { 0.5f32 } else { 0.0f32 }));
}
#[inline]
pub fn snoise(a_p: Vec4, a_dim: u32) -> f32 {
 if (a_dim == 3u32) {
 let e5 = far1(a_p.x);
 let e7 = far1(a_p.y);
 let e9 = far1(a_p.z);
 let e11 = perlin3(Vec3::new(e5, e7, e9));
 return (e11 * 0.982f32);
 }
 if (a_dim == 2u32) {
 let e17 = far1(a_p.x);
 let e19 = far1(a_p.y);
 let e21 = perlin2(Vec2::new(e17, e19));
 return (e21 * 0.6616f32);
 }
 if (a_dim == 1u32) {
 let e27 = far1(a_p.x);
 let e28 = perlin1(e27);
 return (e28 * 0.25f32);
 }
 let e32 = far1(a_p.x);
 let e34 = far1(a_p.y);
 let e36 = far1(a_p.z);
 let e38 = far1(a_p.w);
 let e40 = perlin4(Vec4::new(e32, e34, e36, e38));
 return (e40 * 0.8344f32);
}
#[inline]
pub fn noise_fbm(a_p: Vec4, a_dim: u32, a_detail: f32, a_roughness: f32, a_lacunarity: f32, a_normalize_it: bool) -> f32 {
 let mut v0_fscale: f32 = 1.0f32;
 let mut v1_amp: f32 = 1.0f32;
 let mut v2_maxamp: f32 = 0.0f32;
 let mut v3_sum: f32 = 0.0f32;
 let mut v4_i: i32 = 0i32;
 'l1: loop { 'c1: {
   let e17 = v4_i;
   if (e17 <= ((a_detail) as i32)) {
   } else {
   break 'l1;
   }
   let e19 = v3_sum;
   let e20 = v0_fscale;
   let e22 = snoise((e20 * a_p), a_dim);
   let e23 = v1_amp;
   v3_sum = (e19 + (e22 * e23));
   let e26 = v2_maxamp;
   let e27 = v1_amp;
   v2_maxamp = (e26 + e27);
   let e29 = v1_amp;
   v1_amp = (e29 * a_roughness);
   let e31 = v0_fscale;
   v0_fscale = (e31 * a_lacunarity);
 }
   let e34 = v4_i;
   v4_i = (e34).wrapping_add(1i32);
 }
 let e37 = (a_detail - rt::floor(a_detail));
 if (e37 != 0.0f32) {
 let e40 = v3_sum;
 let e41 = v0_fscale;
 let e43 = snoise((e41 * a_p), a_dim);
 let e44 = v1_amp;
 let e46 = (e40 + (e43 * e44));
 if a_normalize_it {
 let e47 = v3_sum;
 let e50 = v2_maxamp;
 let e56 = v2_maxamp;
 let e57 = v1_amp;
 return rt::mix((((0.5f32 * e47) / e50) + 0.5f32), (((0.5f32 * e46) / (e56 + e57)) + 0.5f32), e37);
 }
 let e63 = v3_sum;
 return rt::mix(e63, e46, e37);
 }
 if a_normalize_it {
 let e65 = v3_sum;
 let e68 = v2_maxamp;
 return (((0.5f32 * e65) / e68) + 0.5f32);
 }
 let e72 = v3_sum;
 return e72;
}
#[inline]
pub fn noise_kind(a_q: Vec4, a_dim: u32, a_detail: f32, a_roughness: f32, a_lacunarity: f32, a_off: f32, a_gain: f32, a_kind: u32, a_normalize_it: bool) -> f32 {
 let mut v0_p: Vec4 = Vec4::ZERO;
 let mut v1_value: f32 = 1.0f32;
 let mut v2_pwr: f32 = 1.0f32;
 let mut v3_i: i32 = 0i32;
 let mut v4_pwr: f32 = 1.0f32;
 let mut v5_value: f32 = 0.0f32;
 let mut v6_weight: f32 = 1.0f32;
 let mut v7_i: i32 = 0i32;
 let mut v8_: bool = false;
 let mut v9_: bool = false;
 let mut v10_pwr: f32 = 0.0f32;
 let mut v11_s: f32 = 0.0f32;
 let mut v12_value: f32 = 0.0f32;
 let mut v13_i: i32 = 1i32;
 let mut v14_pwr: f32 = 0.0f32;
 let mut v15_value: f32 = 0.0f32;
 let mut v16_i: i32 = 1i32;
 if (a_kind == 1u32) {
 let e11 = noise_fbm(a_q, a_dim, a_detail, a_roughness, a_lacunarity, a_normalize_it);
 return e11;
 }
 v0_p = a_q;
 let e13 = ((a_detail) as i32);
 let e15 = (a_detail - rt::floor(a_detail));
 if (a_kind == 0u32) {
 'l1: loop { 'c1: {
   let e24 = v3_i;
   if (e24 <= e13) {
   } else {
   break 'l1;
   }
   let e26 = v1_value;
   let e27 = v2_pwr;
   let e28 = v0_p;
   let e29 = snoise(e28, a_dim);
   v1_value = (e26 * ((e27 * e29) + 1.0f32));
   let e34 = v2_pwr;
   v2_pwr = (e34 * a_roughness);
   let e36 = v0_p;
   v0_p = (e36 * a_lacunarity);
 }
   let e39 = v3_i;
   v3_i = (e39).wrapping_add(1i32);
 }
 if (e15 != 0.0f32) {
 let e43 = v1_value;
 let e44 = v2_pwr;
 let e46 = v0_p;
 let e47 = snoise(e46, a_dim);
 v1_value = (e43 * (((e15 * e44) * e47) + 1.0f32));
 }
 let e52 = v1_value;
 return e52;
 }
 if (a_kind == 2u32) {
 'l2: loop { 'c2: {
   let e63 = v6_weight;
   if (e63 > 0.001f32) {
   let e68 = v7_i;
   v8_ = (e68 <= e13);
   } else {
   v8_ = false;
   }
   let e71 = v8_;
   if e71 {
   } else {
   break 'l2;
   }
   let e72 = v6_weight;
   v6_weight = rt::min(e72, 1.0f32);
   let e75 = v0_p;
   let e76 = snoise(e75, a_dim);
   let e78 = v4_pwr;
   let e79 = ((e76 + a_off) * e78);
   let e80 = v4_pwr;
   v4_pwr = (e80 * a_roughness);
   let e82 = v5_value;
   let e83 = v6_weight;
   v5_value = (e82 + (e83 * e79));
   let e86 = v6_weight;
   v6_weight = (e86 * (a_gain * e79));
   let e89 = v0_p;
   v0_p = (e89 * a_lacunarity);
 }
   let e92 = v7_i;
   v7_i = (e92).wrapping_add(1i32);
 }
 if (e15 != 0.0f32) {
 let e98 = v6_weight;
 v9_ = (e98 > 0.001f32);
 } else {
 v9_ = false;
 }
 let e102 = v9_;
 if e102 {
 let e103 = v6_weight;
 v6_weight = rt::min(e103, 1.0f32);
 let e106 = v5_value;
 let e107 = v6_weight;
 let e109 = v0_p;
 let e110 = snoise(e109, a_dim);
 let e112 = v4_pwr;
 v5_value = (e106 + ((e15 * e107) * ((e110 + a_off) * e112)));
 }
 let e116 = v5_value;
 return e116;
 }
 if (a_kind == 3u32) {
 v10_pwr = a_roughness;
 let e120 = v0_p;
 let e121 = snoise(e120, a_dim);
 v11_s = (a_off - rt::abs(e121));
 let e125 = v11_s;
 let e126 = v11_s;
 v11_s = (e125 * e126);
 let e128 = v11_s;
 v12_value = e128;
 'l3: loop { 'c3: {
   let e132 = v13_i;
   if (e132 <= e13) {
   } else {
   break 'l3;
   }
   let e134 = v0_p;
   v0_p = (e134 * a_lacunarity);
   let e136 = v11_s;
   let e139 = v0_p;
   let e140 = snoise(e139, a_dim);
   v11_s = (a_off - rt::abs(e140));
   let e143 = v11_s;
   let e144 = v11_s;
   v11_s = (e143 * e144);
   let e146 = v11_s;
   v11_s = (e146 * rt::saturate((e136 * a_gain)));
   let e148 = v12_value;
   let e149 = v11_s;
   let e150 = v10_pwr;
   v12_value = (e148 + (e149 * e150));
   let e153 = v10_pwr;
   v10_pwr = (e153 * a_roughness);
 }
   let e156 = v13_i;
   v13_i = (e156).wrapping_add(1i32);
 }
 let e158 = v12_value;
 return e158;
 }
 v14_pwr = a_roughness;
 let e160 = v0_p;
 let e161 = snoise(e160, a_dim);
 v15_value = (a_off + e161);
 let e164 = v0_p;
 v0_p = (e164 * a_lacunarity);
 'l4: loop { 'c4: {
   let e168 = v16_i;
   if (e168 <= e13) {
   } else {
   break 'l4;
   }
   let e170 = v15_value;
   let e171 = v0_p;
   let e172 = snoise(e171, a_dim);
   let e174 = v14_pwr;
   let e176 = v15_value;
   v15_value = (e170 + (((e172 + a_off) * e174) * e176));
   let e179 = v14_pwr;
   v14_pwr = (e179 * a_roughness);
   let e181 = v0_p;
   v0_p = (e181 * a_lacunarity);
 }
   let e184 = v16_i;
   v16_i = (e184).wrapping_add(1i32);
 }
 if (e15 != 0.0f32) {
 let e188 = v15_value;
 let e189 = v0_p;
 let e190 = snoise(e189, a_dim);
 let e192 = v14_pwr;
 let e194 = v15_value;
 v15_value = (e188 + (e15 * (((e190 + a_off) * e192) * e194)));
 }
 let e198 = v15_value;
 return e198;
}
#[inline]
pub fn seed_offset(a_seed: f32, a_dim: u32) -> Vec4 {
 let mut v0_o: Vec4 = Vec4::ZERO;
 if (a_dim == 1u32) {
 let e4 = hf1(a_seed);
 let e8 = (100.0f32 + (e4 * 100.0f32));
 return Vec4::new(e8, 0.0f32, 0.0f32, 0.0f32);
 }
 let e15 = hf2(Vec2::new(a_seed, 0.0f32));
 let e19 = (100.0f32 + (e15 * 100.0f32));
 let e22 = hf2(Vec2::new(a_seed, 1.0f32));
 let e26 = (100.0f32 + (e22 * 100.0f32));
 v0_o = Vec4::new(e19, e26, 0.0f32, 0.0f32);
 if (a_dim > 2u32) {
 let e36 = hf2(Vec2::new(a_seed, 2.0f32));
 v0_o.z = (100.0f32 + (e36 * 100.0f32));
 }
 if (a_dim > 3u32) {
 let e46 = hf2(Vec2::new(a_seed, 3.0f32));
 v0_o.w = (100.0f32 + (e46 * 100.0f32));
 }
 let e51 = v0_o;
 return e51;
}
#[inline]
pub fn noise_point(a_v: Vec3, a_w: f32, a_scale: f32, a_distortion: f32, a_dim: u32) -> Vec4 {
 let mut v0_p: Vec4 = Vec4::ZERO;
 let mut v1_d: Vec4 = Vec4::splat(0.0f32);
 let e5 = (a_v * a_scale);
 let e6 = (a_w * a_scale);
 v0_p = Vec4::new((e5).x, (e5).y, (e5).z, e6);
 if (a_dim == 1u32) {
 let e12 = v0_p.w;
 v0_p = Vec4::new(e12, 0.0f32, 0.0f32, 0.0f32);
 }
 if (a_distortion != 0.0f32) {
 let e23 = v0_p;
 let e25 = seed_offset(0.0f32, a_dim);
 let e27 = snoise((e23 + e25), a_dim);
 v1_d.x = e27;
 if (a_dim > 1u32) {
 let e31 = v0_p;
 let e33 = seed_offset(1.0f32, a_dim);
 let e35 = snoise((e31 + e33), a_dim);
 v1_d.y = e35;
 }
 if (a_dim > 2u32) {
 let e39 = v0_p;
 let e41 = seed_offset(2.0f32, a_dim);
 let e43 = snoise((e39 + e41), a_dim);
 v1_d.z = e43;
 }
 if (a_dim > 3u32) {
 let e47 = v0_p;
 let e49 = seed_offset(3.0f32, a_dim);
 let e51 = snoise((e47 + e49), a_dim);
 v1_d.w = e51;
 }
 let e52 = v0_p;
 let e53 = v1_d;
 v0_p = (e52 + (e53 * a_distortion));
 }
 let e56 = v0_p;
 return e56;
}
#[inline]
pub fn n_noise_value(a_v: Vec3, a_w: f32, a_scale: f32, a_detail: f32, a_roughness: f32, a_lacunarity: f32, a_off: f32, a_gain: f32, a_distortion: f32, a_dim: u32, a_kind: u32, a_normalize_it: bool) -> f32 {
 let e12 = noise_point(a_v, a_w, a_scale, a_distortion, a_dim);
 let e18 = noise_kind(e12, a_dim, rt::clamp(a_detail, 0.0f32, 15.0f32), rt::max(a_roughness, 0.0f32), a_lacunarity, a_off, a_gain, a_kind, a_normalize_it);
 return e18;
}
#[inline]
pub fn n_noise_color(a_v: Vec3, a_w: f32, a_scale: f32, a_detail0: f32, a_roughness0: f32, a_lacunarity: f32, a_off: f32, a_gain: f32, a_distortion: f32, a_dim: u32, a_kind: u32, a_normalize_it: bool) -> Vec4 {
 let e12 = noise_point(a_v, a_w, a_scale, a_distortion, a_dim);
 let e15 = rt::clamp(a_detail0, 0.0f32, 15.0f32);
 let e17 = rt::max(a_roughness0, 0.0f32);
 let e18 = ((a_dim) as f32);
 let e19 = noise_kind(e12, a_dim, e15, e17, a_lacunarity, a_off, a_gain, a_kind, a_normalize_it);
 let e20 = seed_offset(e18, a_dim);
 let e22 = noise_kind((e12 + e20), a_dim, e15, e17, a_lacunarity, a_off, a_gain, a_kind, a_normalize_it);
 let e25 = seed_offset((e18 + 1.0f32), a_dim);
 let e27 = noise_kind((e12 + e25), a_dim, e15, e17, a_lacunarity, a_off, a_gain, a_kind, a_normalize_it);
 return Vec4::new(e19, e22, e27, e19);
}
#[inline]
pub fn n_white_noise(a_v: Vec3, a_w: f32, a_dim: u32) -> Vec4 {
 let mut v0_c: Vec3 = Vec3::ZERO;
 's1: { match a_dim {
    1 => {
    let e4 = hf1_3(a_w);
    v0_c = e4;
    }
    2 => {
    let e6 = hf2_3(Vec2::new(a_v.x, a_v.y));
    v0_c = e6;
    }
    3 => {
    let e7 = hf3_3(a_v);
    v0_c = e7;
    }
    _ => {
    let e9 = hf4_3(Vec4::new((a_v).x, (a_v).y, (a_v).z, a_w));
    v0_c = e9;
    }
 } }
 let e10 = v0_c;
 let e12 = v0_c.x;
 return Vec4::new((e10).x, (e10).y, (e10).z, e12);
}
#[inline]
pub fn voro_point(a_cell: Vec4, a_dim: u32) -> Vec4 {
 if (a_dim == 3u32) {
 let e6 = pcg3(rt::Cast::i32s(Vec3::new(a_cell.x, a_cell.y, a_cell.z)));
 return Vec4::new((e6).x, (e6).y, (e6).z, 0.0f32);
 }
 if (a_dim == 2u32) {
 let e13 = pcg2(rt::Cast::i32s(Vec2::new(a_cell.x, a_cell.y)));
 return Vec4::new((e13).x, (e13).y, 0.0f32, 0.0f32);
 }
 if (a_dim == 1u32) {
 let e20 = hf1(a_cell.x);
 return Vec4::new(e20, 0.0f32, 0.0f32, 0.0f32);
 }
 let e26 = pcg4(rt::Cast::i32s(a_cell));
 return e26;
}
#[inline]
pub fn voro_color(a_cell: Vec4, a_dim: u32) -> Vec3 {
 if (a_dim == 3u32) {
 let e6 = pcg3(rt::Cast::i32s(Vec3::new(a_cell.x, a_cell.y, a_cell.z)));
 return e6;
 }
 if (a_dim == 2u32) {
 let e10 = rt::Cast::i32s(Vec2::new(a_cell.x, a_cell.y));
 let e13 = pcg3(IVec3::new((e10).x, (e10).y, 0i32));
 return e13;
 }
 if (a_dim == 1u32) {
 let e17 = hf1_3(a_cell.x);
 return e17;
 }
 let e19 = pcg4(rt::Cast::i32s(a_cell));
 return Vec3::new(e19.x, e19.y, e19.z);
}
#[inline]
pub fn voro_dist(a_a: Vec4, a_b: Vec4, a_metric: u32, a_expo: f32) -> f32 {
 let e5 = rt::abs((a_a - a_b));
 if (a_metric == 0u32) {
 return rt::sqrt((e5).dot(e5));
 }
 if (a_metric == 1u32) {
 return (((e5.x + e5.y) + e5.z) + e5.w);
 }
 if (a_metric == 2u32) {
 return rt::max(rt::max(e5.x, e5.y), rt::max(e5.z, e5.w));
 }
 let e29 = safe_pow(e5.x, a_expo);
 let e31 = safe_pow(e5.y, a_expo);
 let e34 = safe_pow(e5.z, a_expo);
 let e37 = safe_pow(e5.w, a_expo);
 let e41 = safe_pow((((e29 + e31) + e34) + e37), (1.0f32 / a_expo));
 return e41;
}
#[inline]
pub fn voro_bound(a_a: Vec4, a_b: Vec4, a_metric: u32, a_expo: f32) -> f32 {
 let e5 = rt::abs((a_a - a_b));
 if (a_metric == 0u32) {
 return (e5).dot(e5);
 }
 if (a_metric == 1u32) {
 return (((e5.x + e5.y) + e5.z) + e5.w);
 }
 if (a_metric == 2u32) {
 return rt::max(rt::max(e5.x, e5.y), rt::max(e5.z, e5.w));
 }
 let e28 = safe_pow(e5.x, a_expo);
 let e30 = safe_pow(e5.y, a_expo);
 let e33 = safe_pow(e5.z, a_expo);
 let e36 = safe_pow(e5.w, a_expo);
 return (((e28 + e30) + e33) + e36);
}
#[inline]
pub fn voro_span(a_dim: u32) -> IVec3 {
 let e5 = (if (a_dim > 1u32) { 1i32 } else { 0i32 });
 let e10 = (if (a_dim > 2u32) { 1i32 } else { 0i32 });
 let e15 = (if (a_dim > 3u32) { 1i32 } else { 0i32 });
 return IVec3::new(e5, e10, e15);
}
#[inline]
pub fn voro_f1(a_p: Vec4, a_dim: u32, a_metric: u32, a_expo: f32, a_random: f32) -> VoroOut {
 let mut v0_best: f32 = 3.4e38f32;
 let mut v1_off: Vec4 = Vec4::splat(0.0f32);
 let mut v2_at: Vec4 = Vec4::splat(0.0f32);
 let mut v3_u: i32 = 0i32;
 let mut v4_k: i32 = 0i32;
 let mut v5_j: i32 = 0i32;
 let mut v6_i: i32 = 0i32;
 let e5 = rt::floor(a_p);
 let e6 = (a_p - e5);
 let e7 = voro_span(a_dim);
 v3_u = (e7.z).wrapping_neg();
 'l1: loop { 'c1: {
   let e19 = v3_u;
   if (e19 <= e7.z) {
   } else {
   break 'l1;
   }
   v4_k = (e7.y).wrapping_neg();
   'l2: loop { 'c2: {
     let e25 = v4_k;
     if (e25 <= e7.y) {
     } else {
     break 'l2;
     }
     v5_j = (e7.x).wrapping_neg();
     'l3: loop { 'c3: {
       let e31 = v5_j;
       if (e31 <= e7.x) {
       } else {
       break 'l3;
       }
       v6_i = (-1i32);
       'l4: loop { 'c4: {
         let e36 = v6_i;
         if (e36 <= 1i32) {
         } else {
         break 'l4;
         }
         let e39 = v6_i;
         let e40 = ((e39) as f32);
         let e41 = v5_j;
         let e42 = ((e41) as f32);
         let e43 = v4_k;
         let e44 = ((e43) as f32);
         let e45 = v3_u;
         let e46 = ((e45) as f32);
         let e47 = Vec4::new(e40, e42, e44, e46);
         let e49 = voro_point((e5 + e47), a_dim);
         let e51 = (e47 + (e49 * a_random));
         let e52 = voro_bound(e51, e6, a_metric, a_expo);
         let e53 = v0_best;
         if (e52 < e53) {
         v0_best = e52;
         v1_off = e47;
         v2_at = e51;
         }
       }
         let e56 = v6_i;
         v6_i = (e56).wrapping_add(1i32);
       }
     }
       let e59 = v5_j;
       v5_j = (e59).wrapping_add(1i32);
     }
   }
     let e62 = v4_k;
     v4_k = (e62).wrapping_add(1i32);
   }
 }
   let e65 = v3_u;
   v3_u = (e65).wrapping_add(1i32);
 }
 let e67 = v2_at;
 let e68 = voro_dist(e67, e6, a_metric, a_expo);
 let e69 = v1_off;
 let e71 = voro_color((e5 + e69), a_dim);
 let e72 = v2_at;
 let e73 = (e72 + e5);
 return VoroOut { distance: e68, color: e71, position: e73 };
}
#[inline]
pub fn voro_f2(a_p: Vec4, a_dim: u32, a_metric: u32, a_expo: f32, a_random: f32) -> VoroOut {
 let mut v0_d1: f32 = 3.4e38f32;
 let mut v1_d2: f32 = 3.4e38f32;
 let mut v2_o1: Vec4 = Vec4::splat(0.0f32);
 let mut v3_o2: Vec4 = Vec4::splat(0.0f32);
 let mut v4_p1: Vec4 = Vec4::splat(0.0f32);
 let mut v5_p2: Vec4 = Vec4::splat(0.0f32);
 let mut v6_u: i32 = 0i32;
 let mut v7_k: i32 = 0i32;
 let mut v8_j: i32 = 0i32;
 let mut v9_i: i32 = 0i32;
 let e5 = rt::floor(a_p);
 let e7 = voro_span(a_dim);
 v6_u = (e7.z).wrapping_neg();
 'l1: loop { 'c1: {
   let e27 = v6_u;
   if (e27 <= e7.z) {
   } else {
   break 'l1;
   }
   v7_k = (e7.y).wrapping_neg();
   'l2: loop { 'c2: {
     let e33 = v7_k;
     if (e33 <= e7.y) {
     } else {
     break 'l2;
     }
     v8_j = (e7.x).wrapping_neg();
     'l3: loop { 'c3: {
       let e39 = v8_j;
       if (e39 <= e7.x) {
       } else {
       break 'l3;
       }
       v9_i = (-1i32);
       'l4: loop { 'c4: {
         let e44 = v9_i;
         if (e44 <= 1i32) {
         } else {
         break 'l4;
         }
         let e47 = v9_i;
         let e48 = ((e47) as f32);
         let e49 = v8_j;
         let e50 = ((e49) as f32);
         let e51 = v7_k;
         let e52 = ((e51) as f32);
         let e53 = v6_u;
         let e54 = ((e53) as f32);
         let e55 = Vec4::new(e48, e50, e52, e54);
         let e57 = voro_point((e5 + e55), a_dim);
         let e59 = (e55 + (e57 * a_random));
         let e60 = voro_dist(e59, (a_p - e5), a_metric, a_expo);
         let e61 = v0_d1;
         if (e60 < e61) {
         let e63 = v0_d1;
         v1_d2 = e63;
         v0_d1 = e60;
         let e64 = v2_o1;
         v3_o2 = e64;
         v2_o1 = e55;
         let e65 = v4_p1;
         v5_p2 = e65;
         v4_p1 = e59;
         } else {
         let e66 = v1_d2;
         if (e60 < e66) {
         v1_d2 = e60;
         v3_o2 = e55;
         v5_p2 = e59;
         }
         }
       }
         let e69 = v9_i;
         v9_i = (e69).wrapping_add(1i32);
       }
     }
       let e72 = v8_j;
       v8_j = (e72).wrapping_add(1i32);
     }
   }
     let e75 = v7_k;
     v7_k = (e75).wrapping_add(1i32);
   }
 }
   let e78 = v6_u;
   v6_u = (e78).wrapping_add(1i32);
 }
 let e80 = v1_d2;
 let e81 = v3_o2;
 let e83 = voro_color((e5 + e81), a_dim);
 let e84 = v5_p2;
 let e85 = (e84 + e5);
 return VoroOut { distance: e80, color: e83, position: e85 };
}
#[inline]
pub fn voro_smooth(a_p: Vec4, a_dim: u32, a_metric: u32, a_expo: f32, a_random: f32, a_smoothness: f32) -> VoroOut {
 let mut v0_sd: f32 = 0.0f32;
 let mut v1_sc: Vec3 = Vec3::splat(0.0f32);
 let mut v2_sp: Vec4 = Vec4::splat(0.0f32);
 let mut v3_first: bool = true;
 let mut v4_u: i32 = 0i32;
 let mut v5_k: i32 = 0i32;
 let mut v6_j: i32 = 0i32;
 let mut v7_i: i32 = 0i32;
 let mut v8_h: f32 = 0.0f32;
 let mut v9_c: f32 = 0.0f32;
 let e6 = rt::floor(a_p);
 let e8 = voro_span(a_dim);
 let e11 = (e8).wrapping_mul(IVec3::splat(2i32));
 v4_u = (e11.z).wrapping_neg();
 'l1: loop { 'c1: {
   let e25 = v4_u;
   if (e25 <= e11.z) {
   } else {
   break 'l1;
   }
   v5_k = (e11.y).wrapping_neg();
   'l2: loop { 'c2: {
     let e31 = v5_k;
     if (e31 <= e11.y) {
     } else {
     break 'l2;
     }
     v6_j = (e11.x).wrapping_neg();
     'l3: loop { 'c3: {
       let e37 = v6_j;
       if (e37 <= e11.x) {
       } else {
       break 'l3;
       }
       v7_i = (-2i32);
       'l4: loop { 'c4: {
         let e42 = v7_i;
         if (e42 <= 2i32) {
         } else {
         break 'l4;
         }
         let e45 = v7_i;
         let e46 = ((e45) as f32);
         let e47 = v6_j;
         let e48 = ((e47) as f32);
         let e49 = v5_k;
         let e50 = ((e49) as f32);
         let e51 = v4_u;
         let e52 = ((e51) as f32);
         let e53 = Vec4::new(e46, e48, e50, e52);
         let e55 = voro_point((e6 + e53), a_dim);
         let e57 = (e53 + (e55 * a_random));
         let e58 = voro_dist(e57, (a_p - e6), a_metric, a_expo);
         v8_h = 1.0f32;
         let e61 = v3_first;
         if (!e61) {
         let e63 = v0_sd;
         let e70 = smooth01((0.5f32 + ((0.5f32 * (e63 - e58)) / a_smoothness)));
         v8_h = e70;
         }
         v3_first = false;
         let e72 = v8_h;
         let e74 = v8_h;
         v9_c = ((a_smoothness * e72) * (1.0f32 - e74));
         let e79 = v0_sd;
         let e80 = v8_h;
         let e82 = v9_c;
         v0_sd = (rt::mix(e79, e58, e80) - e82);
         let e84 = v9_c;
         v9_c = (e84 / (1.0f32 + (3.0f32 * a_smoothness)));
         let e90 = v1_sc;
         let e92 = voro_color((e6 + e53), a_dim);
         let e93 = v8_h;
         let e95 = v9_c;
         let e96 = v3(e95);
         v1_sc = (rt::mix(e90, e92, e93) - e96);
         let e98 = v2_sp;
         let e99 = v8_h;
         let e101 = v9_c;
         v2_sp = (rt::mix(e98, e57, e99) - Vec4::splat(e101));
       }
         let e105 = v7_i;
         v7_i = (e105).wrapping_add(1i32);
       }
     }
       let e108 = v6_j;
       v6_j = (e108).wrapping_add(1i32);
     }
   }
     let e111 = v5_k;
     v5_k = (e111).wrapping_add(1i32);
   }
 }
   let e114 = v4_u;
   v4_u = (e114).wrapping_add(1i32);
 }
 let e116 = v0_sd;
 let e117 = v1_sc;
 let e118 = v2_sp;
 let e119 = (e6 + e118);
 return VoroOut { distance: e116, color: e117, position: e119 };
}
#[inline]
pub fn voro_edge(a_p: Vec4, a_dim: u32, a_random: f32) -> f32 {
 let mut v0_best: f32 = 3.4e38f32;
 let mut v1_near: Vec4 = Vec4::splat(0.0f32);
 let mut v2_u: i32 = 0i32;
 let mut v3_k: i32 = 0i32;
 let mut v4_j: i32 = 0i32;
 let mut v5_i: i32 = 0i32;
 let mut v6_u: i32 = 0i32;
 let mut v7_k: i32 = 0i32;
 let mut v8_j: i32 = 0i32;
 let mut v9_i: i32 = 0i32;
 let e3 = rt::floor(a_p);
 let e4 = (a_p - e3);
 let e5 = voro_span(a_dim);
 if (a_dim == 1u32) {
 let e9 = hf1(e3.x);
 let e10 = (e9 * a_random);
 let e14 = hf1((e3.x - 1.0f32));
 let e21 = hf1((e3.x + 1.0f32));
 return rt::min(rt::abs((((e10 + ((-1.0f32) + (e14 * a_random))) / 2.0f32) - e4.x)), rt::abs((((e10 + (1.0f32 + (e21 * a_random))) / 2.0f32) - e4.x)));
 }
 v2_u = (e5.z).wrapping_neg();
 'l1: loop { 'c1: {
   let e46 = v2_u;
   if (e46 <= e5.z) {
   } else {
   break 'l1;
   }
   v3_k = (e5.y).wrapping_neg();
   'l2: loop { 'c2: {
     let e52 = v3_k;
     if (e52 <= e5.y) {
     } else {
     break 'l2;
     }
     v4_j = (e5.x).wrapping_neg();
     'l3: loop { 'c3: {
       let e58 = v4_j;
       if (e58 <= e5.x) {
       } else {
       break 'l3;
       }
       v5_i = (-1i32);
       'l4: loop { 'c4: {
         let e63 = v5_i;
         if (e63 <= 1i32) {
         } else {
         break 'l4;
         }
         let e66 = v5_i;
         let e67 = ((e66) as f32);
         let e68 = v4_j;
         let e69 = ((e68) as f32);
         let e70 = v3_k;
         let e71 = ((e70) as f32);
         let e72 = v2_u;
         let e73 = ((e72) as f32);
         let e74 = Vec4::new(e67, e69, e71, e73);
         let e76 = voro_point((e3 + e74), a_dim);
         let e79 = ((e74 + (e76 * a_random)) - e4);
         let e80 = (e79).dot(e79);
         let e81 = v0_best;
         if (e80 < e81) {
         v0_best = e80;
         v1_near = e79;
         }
       }
         let e84 = v5_i;
         v5_i = (e84).wrapping_add(1i32);
       }
     }
       let e87 = v4_j;
       v4_j = (e87).wrapping_add(1i32);
     }
   }
     let e90 = v3_k;
     v3_k = (e90).wrapping_add(1i32);
   }
 }
   let e93 = v2_u;
   v2_u = (e93).wrapping_add(1i32);
 }
 v0_best = 3.4e38f32;
 v6_u = (e5.z).wrapping_neg();
 'l5: loop { 'c5: {
   let e99 = v6_u;
   if (e99 <= e5.z) {
   } else {
   break 'l5;
   }
   v7_k = (e5.y).wrapping_neg();
   'l6: loop { 'c6: {
     let e105 = v7_k;
     if (e105 <= e5.y) {
     } else {
     break 'l6;
     }
     v8_j = (e5.x).wrapping_neg();
     'l7: loop { 'c7: {
       let e111 = v8_j;
       if (e111 <= e5.x) {
       } else {
       break 'l7;
       }
       v9_i = (-1i32);
       'l8: loop { 'c8: {
         let e116 = v9_i;
         if (e116 <= 1i32) {
         } else {
         break 'l8;
         }
         let e119 = v9_i;
         let e120 = ((e119) as f32);
         let e121 = v8_j;
         let e122 = ((e121) as f32);
         let e123 = v7_k;
         let e124 = ((e123) as f32);
         let e125 = v6_u;
         let e126 = ((e125) as f32);
         let e127 = Vec4::new(e120, e122, e124, e126);
         let e129 = voro_point((e3 + e127), a_dim);
         let e132 = ((e127 + (e129 * a_random)) - e4);
         let e133 = v1_near;
         let e134 = (e132 - e133);
         let e135 = (e134).dot(e134);
         if (e135 > 0.0001f32) {
         let e138 = v0_best;
         let e139 = v1_near;
         v0_best = rt::min(e138, (((e139 + e132) / Vec4::splat(2.0f32))).dot((e134 / Vec4::splat(rt::sqrt(e135)))));
         }
       }
         let e150 = v9_i;
         v9_i = (e150).wrapping_add(1i32);
       }
     }
       let e153 = v8_j;
       v8_j = (e153).wrapping_add(1i32);
     }
   }
     let e156 = v7_k;
     v7_k = (e156).wrapping_add(1i32);
   }
 }
   let e159 = v6_u;
   v6_u = (e159).wrapping_add(1i32);
 }
 let e161 = v0_best;
 return e161;
}
#[inline]
pub fn voro_radius(a_p: Vec4, a_dim: u32, a_random: f32) -> f32 {
 let mut v0_best: f32 = 3.4e38f32;
 let mut v1_near: Vec4 = Vec4::splat(0.0f32);
 let mut v2_no: Vec4 = Vec4::splat(0.0f32);
 let mut v3_u: i32 = 0i32;
 let mut v4_k: i32 = 0i32;
 let mut v5_j: i32 = 0i32;
 let mut v6_i: i32 = 0i32;
 let mut v7_other: Vec4 = Vec4::splat(0.0f32);
 let mut v8_u: i32 = 0i32;
 let mut v9_k: i32 = 0i32;
 let mut v10_j: i32 = 0i32;
 let mut v11_i: i32 = 0i32;
 let mut v12_: bool = false;
 let mut v13_: bool = false;
 let mut v14_: bool = false;
 let e3 = rt::floor(a_p);
 let e5 = voro_span(a_dim);
 v3_u = (e5.z).wrapping_neg();
 'l1: loop { 'c1: {
   let e17 = v3_u;
   if (e17 <= e5.z) {
   } else {
   break 'l1;
   }
   v4_k = (e5.y).wrapping_neg();
   'l2: loop { 'c2: {
     let e23 = v4_k;
     if (e23 <= e5.y) {
     } else {
     break 'l2;
     }
     v5_j = (e5.x).wrapping_neg();
     'l3: loop { 'c3: {
       let e29 = v5_j;
       if (e29 <= e5.x) {
       } else {
       break 'l3;
       }
       v6_i = (-1i32);
       'l4: loop { 'c4: {
         let e34 = v6_i;
         if (e34 <= 1i32) {
         } else {
         break 'l4;
         }
         let e37 = v6_i;
         let e38 = ((e37) as f32);
         let e39 = v5_j;
         let e40 = ((e39) as f32);
         let e41 = v4_k;
         let e42 = ((e41) as f32);
         let e43 = v3_u;
         let e44 = ((e43) as f32);
         let e45 = Vec4::new(e38, e40, e42, e44);
         let e47 = voro_point((e3 + e45), a_dim);
         let e49 = (e45 + (e47 * a_random));
         let e50 = (e49 - (a_p - e3));
         let e51 = (e50).dot(e50);
         let e52 = v0_best;
         if (e51 < e52) {
         v0_best = e51;
         v1_near = e49;
         v2_no = e45;
         }
       }
         let e55 = v6_i;
         v6_i = (e55).wrapping_add(1i32);
       }
     }
       let e58 = v5_j;
       v5_j = (e58).wrapping_add(1i32);
     }
   }
     let e61 = v4_k;
     v4_k = (e61).wrapping_add(1i32);
   }
 }
   let e64 = v3_u;
   v3_u = (e64).wrapping_add(1i32);
 }
 v0_best = 3.4e38f32;
 v8_u = (e5.z).wrapping_neg();
 'l5: loop { 'c5: {
   let e73 = v8_u;
   if (e73 <= e5.z) {
   } else {
   break 'l5;
   }
   v9_k = (e5.y).wrapping_neg();
   'l6: loop { 'c6: {
     let e79 = v9_k;
     if (e79 <= e5.y) {
     } else {
     break 'l6;
     }
     v10_j = (e5.x).wrapping_neg();
     'l7: loop { 'c7: {
       let e85 = v10_j;
       if (e85 <= e5.x) {
       } else {
       break 'l7;
       }
       v11_i = (-1i32);
       'l8: loop { 'c8: {
         let e90 = v11_i;
         if (e90 <= 1i32) {
         } else {
         break 'l8;
         }
         let e93 = v11_i;
         if (e93 == 0i32) {
         let e98 = v10_j;
         v12_ = (e98 == 0i32);
         } else {
         v12_ = false;
         }
         let e102 = v12_;
         if e102 {
         let e105 = v9_k;
         v13_ = (e105 == 0i32);
         } else {
         v13_ = false;
         }
         let e109 = v13_;
         if e109 {
         let e112 = v8_u;
         v14_ = (e112 == 0i32);
         } else {
         v14_ = false;
         }
         let e116 = v14_;
         if e116 {
         break 'c8;
         }
         let e117 = v11_i;
         let e118 = ((e117) as f32);
         let e119 = v10_j;
         let e120 = ((e119) as f32);
         let e121 = v9_k;
         let e122 = ((e121) as f32);
         let e123 = v8_u;
         let e124 = ((e123) as f32);
         let e126 = v2_no;
         let e127 = (Vec4::new(e118, e120, e122, e124) + e126);
         let e129 = voro_point((e3 + e127), a_dim);
         let e131 = (e127 + (e129 * a_random));
         let e132 = v1_near;
         let e133 = (e132 - e131);
         let e134 = (e133).dot(e133);
         let e135 = v0_best;
         if (e134 < e135) {
         v0_best = e134;
         v7_other = e131;
         }
       }
         let e138 = v11_i;
         v11_i = (e138).wrapping_add(1i32);
       }
     }
       let e141 = v10_j;
       v10_j = (e141).wrapping_add(1i32);
     }
   }
     let e144 = v9_k;
     v9_k = (e144).wrapping_add(1i32);
   }
 }
   let e147 = v8_u;
   v8_u = (e147).wrapping_add(1i32);
 }
 let e149 = v7_other;
 let e150 = v1_near;
 let e151 = (e149 - e150);
 return (rt::sqrt((e151).dot(e151)) / 2.0f32);
}
#[inline]
pub fn n_voronoi(a_v: Vec3, a_w: f32, a_scale: f32, a_detail0: f32, a_roughness0: f32, a_lacunarity: f32, a_smoothness0: f32, a_expo: f32, a_random0: f32, a_dim: u32, a_feature: u32, a_metric0: u32, a_normalize_it: bool) -> VoronoiOut {
 let mut v0_p: Vec4 = Vec4::ZERO;
 let mut v1_amp: f32 = 1.0f32;
 let mut v2_sc: f32 = 1.0f32;
 let mut v3_: bool = false;
 let mut v4_maxamp: f32 = 0.0f32;
 let mut v5_dist: f32 = 8.0f32;
 let mut v6_i: i32 = 0i32;
 let mut v7_maxamp: f32 = 0.0f32;
 let mut v8_r: VoroOut = VoroOut::default();
 let mut v9_i: i32 = 0i32;
 let mut v10_o: VoroOut = VoroOut::default();
 let mut v11_: bool = false;
 let mut v12_q: Vec4 = Vec4::splat(0.0f32);
 let e15 = rt::clamp(a_detail0, 0.0f32, 15.0f32);
 let e16 = rt::saturate(a_roughness0);
 let e17 = rt::saturate(a_random0);
 let e22 = rt::clamp((a_smoothness0 / 2.0f32), 0.0f32, 0.5f32);
 let e23 = (a_v * a_scale);
 let e24 = (a_w * a_scale);
 v0_p = Vec4::new((e23).x, (e23).y, (e23).z, e24);
 if (a_dim == 1u32) {
 let e30 = v0_p.w;
 v0_p = Vec4::new(e30, 0.0f32, 0.0f32, 0.0f32);
 } else {
 if (a_dim == 2u32) {
 let e37 = v0_p;
 let e38 = Vec2::new(e37.x, e37.y);
 v0_p = Vec4::new((e38).x, (e38).y, 0.0f32, 0.0f32);
 } else {
 if (a_dim == 3u32) {
 v0_p.w = 0.0f32;
 }
 }
 }
 let e49 = (if (a_dim == 1u32) { 0u32 } else { a_metric0 });
 let e53 = (0.5f32 + (0.5f32 * e17));
 if (a_feature == 4u32) {
 let e57 = v3(0.0f32);
 let e59 = v3(0.0f32);
 let e60 = v0_p;
 let e61 = voro_radius(e60, a_dim, e17);
 return VoronoiOut { distance: 0.0f32, color: e57, position: e59, w: 0.0f32, radius: e61 };
 }
 if (!(e15 == 0.0f32)) {
 v3_ = (e16 == 0.0f32);
 } else {
 v3_ = true;
 }
 let e77 = v3_;
 let e79 = ((rt::ceil(e15)) as i32);
 let e81 = (e15 - rt::floor(e15));
 if (a_feature == 3u32) {
 v4_maxamp = e53;
 'l1: loop { 'c1: {
   let e89 = v6_i;
   if (e89 <= e79) {
   } else {
   break 'l1;
   }
   let e91 = v0_p;
   let e92 = v2_sc;
   let e94 = voro_edge((e91 * e92), a_dim, e17);
   if e77 {
   v5_dist = e94;
   break 'l1;
   }
   let e95 = v6_i;
   if (((e95) as f32) <= e15) {
   let e98 = v4_maxamp;
   let e99 = v2_sc;
   let e101 = v1_amp;
   v4_maxamp = rt::mix(e98, (e53 / e99), e101);
   let e103 = v5_dist;
   let e104 = v5_dist;
   let e105 = v2_sc;
   let e108 = v1_amp;
   v5_dist = rt::mix(e103, rt::min(e104, (e94 / e105)), e108);
   let e110 = v2_sc;
   v2_sc = (e110 * a_lacunarity);
   let e112 = v1_amp;
   v1_amp = (e112 * e16);
   } else {
   if (e81 != 0.0f32) {
   let e116 = v4_maxamp;
   let e117 = v4_maxamp;
   let e118 = v2_sc;
   let e120 = v1_amp;
   v4_maxamp = rt::mix(e116, rt::mix(e117, (e53 / e118), e120), e81);
   let e123 = v5_dist;
   let e124 = v5_dist;
   let e125 = v5_dist;
   let e126 = v5_dist;
   let e127 = v2_sc;
   let e130 = v1_amp;
   v5_dist = rt::mix(e123, rt::min(e124, rt::mix(e125, rt::min(e126, (e94 / e127)), e130)), e81);
   }
   }
 }
   let e135 = v6_i;
   v6_i = (e135).wrapping_add(1i32);
 }
 if a_normalize_it {
 let e137 = v5_dist;
 let e138 = v4_maxamp;
 v5_dist = (e137 / e138);
 }
 let e140 = v5_dist;
 let e142 = v3(0.0f32);
 let e144 = v3(0.0f32);
 return VoronoiOut { distance: e140, color: e142, position: e144, w: 0.0f32, radius: 0.0f32 };
 }
 let e151 = (if (a_dim > 1u32) { e53 } else { 0.0f32 });
 let e155 = (if (a_dim > 2u32) { e53 } else { 0.0f32 });
 let e159 = (if (a_dim > 3u32) { e53 } else { 0.0f32 });
 let e163 = voro_dist(Vec4::splat(0.0f32), Vec4::new(e53, e151, e155, e159), e49, a_expo);
 let e173 = v3(0.0f32);
 let e175 = Vec4::splat(0.0f32);
 v8_r = VoroOut { distance: 0.0f32, color: e173, position: e175 };
 'l2: loop { 'c2: {
   let e181 = v9_i;
   if (e181 <= e79) {
   } else {
   break 'l2;
   }
   v10_o = VoroOut::default();
   if (a_feature == 1u32) {
   let e187 = v0_p;
   let e188 = v2_sc;
   let e190 = voro_f2((e187 * e188), a_dim, e49, a_expo, e17);
   v10_o = e190;
   } else {
   if (a_feature == 2u32) {
   v11_ = (e22 != 0.0f32);
   } else {
   v11_ = false;
   }
   let e198 = v11_;
   if e198 {
   let e199 = v0_p;
   let e200 = v2_sc;
   let e202 = voro_smooth((e199 * e200), a_dim, e49, a_expo, e17, e22);
   v10_o = e202;
   } else {
   let e203 = v0_p;
   let e204 = v2_sc;
   let e206 = voro_f1((e203 * e204), a_dim, e49, a_expo, e17);
   v10_o = e206;
   }
   }
   if e77 {
   v7_maxamp = 1.0f32;
   let e208 = v10_o;
   v8_r = e208;
   break 'l2;
   }
   let e209 = v9_i;
   if (((e209) as f32) <= e15) {
   let e212 = v7_maxamp;
   let e213 = v1_amp;
   v7_maxamp = (e212 + e213);
   let e216 = v8_r.distance;
   let e218 = v10_o.distance;
   let e219 = v1_amp;
   v8_r.distance = (e216 + (e218 * e219));
   let e223 = v8_r.color;
   let e225 = v10_o.color;
   let e226 = v1_amp;
   v8_r.color = (e223 + (e225 * e226));
   let e231 = v8_r.position;
   let e233 = v10_o.position;
   let e234 = v2_sc;
   let e237 = v1_amp;
   v8_r.position = rt::mix(e231, (e233 / Vec4::splat(e234)), e237);
   let e239 = v2_sc;
   v2_sc = (e239 * a_lacunarity);
   let e241 = v1_amp;
   v1_amp = (e241 * e16);
   } else {
   if (e81 != 0.0f32) {
   let e245 = v7_maxamp;
   let e246 = v7_maxamp;
   let e247 = v1_amp;
   v7_maxamp = rt::mix(e245, (e246 + e247), e81);
   let e252 = v8_r.distance;
   let e254 = v8_r.distance;
   let e256 = v10_o.distance;
   let e257 = v1_amp;
   v8_r.distance = rt::mix(e252, (e254 + (e256 * e257)), e81);
   let e263 = v8_r.color;
   let e265 = v8_r.color;
   let e267 = v10_o.color;
   let e268 = v1_amp;
   v8_r.color = rt::mix(e263, (e265 + (e267 * e268)), e81);
   let e274 = v8_r.position;
   let e276 = v8_r.position;
   let e278 = v10_o.position;
   let e279 = v2_sc;
   let e282 = v1_amp;
   v8_r.position = rt::mix(e274, rt::mix(e276, (e278 / Vec4::splat(e279)), e282), e81);
   }
   }
 }
   let e286 = v9_i;
   v9_i = (e286).wrapping_add(1i32);
 }
 if a_normalize_it {
 let e289 = v8_r.distance;
 let e290 = v7_maxamp;
 v8_r.distance = (e289 / (e290 * (e163 * (if (a_feature == 1u32) { 2.0f32 } else { 1.0f32 }))));
 let e294 = v8_r.color;
 let e295 = v7_maxamp;
 v8_r.color = (e294 / Vec3::splat(e295));
 }
 if (a_scale != 0.0f32) {
 let e304 = v8_r.position;
 v12_q = (e304 / Vec4::splat(a_scale));
 }
 if (a_dim == 1u32) {
 let e310 = v12_q.x;
 v12_q = Vec4::new(0.0f32, 0.0f32, 0.0f32, e310);
 } else {
 if (a_dim == 2u32) {
 let e317 = v12_q;
 let e318 = Vec2::new(e317.x, e317.y);
 v12_q = Vec4::new((e318).x, (e318).y, 0.0f32, 0.0f32);
 } else {
 if (a_dim == 3u32) {
 v12_q.w = 0.0f32;
 }
 }
 }
 let e327 = v8_r.distance;
 let e329 = v8_r.color;
 let e330 = v12_q;
 let e331 = Vec3::new(e330.x, e330.y, e330.z);
 let e333 = v12_q.w;
 return VoronoiOut { distance: e327, color: e329, position: e331, w: e333, radius: 0.0f32 };
}
#[inline]
pub fn gabor_kernel(a_d: f32, a_angle: f32) -> Vec2 {
 let e12 = (rt::exp(((-3.1415927f32) * a_d)) * (0.5f32 + (0.5f32 * rt::cos((PI * a_d)))));
 let e14 = (e12 * rt::cos(a_angle));
 let e16 = (e12 * rt::sin(a_angle));
 return Vec2::new(e14, e16);
}
#[inline]
pub fn gabor2(a_p: Vec2, a_frequency: f32, a_isotropy: f32, a_orientation: f32) -> Vec2 {
 let mut v0_sum: Vec2 = Vec2::splat(0.0f32);
 let mut v1_j: i32 = (-1i32);
 let mut v2_i: i32 = 0i32;
 let mut v3_n: i32 = 0i32;
 let e4 = rt::floor(a_p);
 'l1: loop { 'c1: {
   let e11 = v1_j;
   if (e11 <= 1i32) {
   } else {
   break 'l1;
   }
   v2_i = (-1i32);
   'l2: loop { 'c2: {
     let e16 = v2_i;
     if (e16 <= 1i32) {
     } else {
     break 'l2;
     }
     let e19 = v2_i;
     let e20 = ((e19) as f32);
     let e21 = v1_j;
     let e22 = ((e21) as f32);
     let e23 = Vec2::new(e20, e22);
     let e24 = (e4 + e23);
     v3_n = 0i32;
     'l3: loop { 'c3: {
       let e28 = v3_n;
       if (e28 < 8i32) {
       } else {
       break 'l3;
       }
       let e31 = v3_n;
       let e34 = (((e31).wrapping_mul(3i32)) as f32);
       let e36 = (e34 + 1.0f32);
       let e38 = hf3_2(Vec3::new((e24).x, (e24).y, e36));
       let e39 = (((a_p - e4) - e23) - e38);
       let e40 = (e39).dot(e39);
       if (e40 >= 1.0f32) {
       break 'c3;
       }
       let e44 = hf3(Vec3::new((e24).x, (e24).y, e34));
       let e50 = (a_orientation + (((e44 - 0.5f32) * PI) * a_isotropy));
       let e51 = v0_sum;
       let e53 = (e34 + 2.0f32);
       let e55 = hf3(Vec3::new((e24).x, (e24).y, e53));
       let e63 = (a_frequency * rt::cos(e50));
       let e65 = (a_frequency * rt::sin(e50));
       let e69 = gabor_kernel(e40, (6.2831855f32 * (e39).dot(Vec2::new(e63, e65))));
       v0_sum = (e51 + ((if (e55 < 0.5f32) { (-1.0f32) } else { 1.0f32 }) * e69));
     }
       let e73 = v3_n;
       v3_n = (e73).wrapping_add(1i32);
     }
   }
     let e76 = v2_i;
     v2_i = (e76).wrapping_add(1i32);
   }
 }
   let e79 = v1_j;
   v1_j = (e79).wrapping_add(1i32);
 }
 let e81 = v0_sum;
 return e81;
}
#[inline]
pub fn gabor3(a_p: Vec3, a_frequency: f32, a_isotropy: f32, a_dir: Vec3) -> Vec2 {
 let mut v0_sum: Vec2 = Vec2::splat(0.0f32);
 let mut v1_k: i32 = (-1i32);
 let mut v2_j: i32 = 0i32;
 let mut v3_i: i32 = 0i32;
 let mut v4_n: i32 = 0i32;
 let mut v5_w: Vec3 = Vec3::ZERO;
 let e4 = rt::floor(a_p);
 let e15 = sign1(a_dir.y);
 'l1: loop { 'c1: {
   let e35 = v1_k;
   if (e35 <= 1i32) {
   } else {
   break 'l1;
   }
   v2_j = (-1i32);
   'l2: loop { 'c2: {
     let e40 = v2_j;
     if (e40 <= 1i32) {
     } else {
     break 'l2;
     }
     v3_i = (-1i32);
     'l3: loop { 'c3: {
       let e45 = v3_i;
       if (e45 <= 1i32) {
       } else {
       break 'l3;
       }
       let e48 = v3_i;
       let e49 = ((e48) as f32);
       let e50 = v2_j;
       let e51 = ((e50) as f32);
       let e52 = v1_k;
       let e53 = ((e52) as f32);
       let e54 = Vec3::new(e49, e51, e53);
       let e55 = (e4 + e54);
       v4_n = 0i32;
       'l4: loop { 'c4: {
         let e59 = v4_n;
         if (e59 < 8i32) {
         } else {
         break 'l4;
         }
         let e62 = v4_n;
         let e65 = (((e62).wrapping_mul(3i32)) as f32);
         let e67 = (e65 + 1.0f32);
         let e69 = hf4_3(Vec4::new((e55).x, (e55).y, (e55).z, e67));
         let e70 = (((a_p - e4) - e54) - e69);
         let e71 = (e70).dot(e70);
         if (e71 >= 1.0f32) {
         break 'c4;
         }
         v5_w = a_dir;
         if (a_isotropy != 0.0f32) {
         let e77 = Vec4::new((e55).x, (e55).y, (e55).z, e65);
         let e78 = hf4(e77);
         let e82 = (rt::acos(rt::clamp(a_dir.z, (-1.0f32), 1.0f32)) + ((e78 * PI) * a_isotropy));
         let e84 = hf4(Vec4::new(e77.z, e77.x, e77.w, e77.y));
         let e88 = ((e15 * rt::acos(rt::clamp((a_dir.x / rt::sqrt(rt::max(((a_dir.x * a_dir.x) + (a_dir.y * a_dir.y)), 1e-38f32))), (-1.0f32), 1.0f32))) + ((e84 * PI) * a_isotropy));
         let e91 = (rt::sin(e82) * rt::cos(e88));
         let e94 = (rt::sin(e82) * rt::sin(e88));
         let e95 = rt::cos(e82);
         v5_w = Vec3::new(e91, e94, e95);
         }
         let e97 = v0_sum;
         let e99 = (e65 + 2.0f32);
         let e101 = hf4(Vec4::new((e55).x, (e55).y, (e55).z, e99));
         let e108 = v5_w;
         let e112 = gabor_kernel(e71, (6.2831855f32 * (e70).dot((a_frequency * e108))));
         v0_sum = (e97 + ((if (e101 < 0.5f32) { (-1.0f32) } else { 1.0f32 }) * e112));
       }
         let e116 = v4_n;
         v4_n = (e116).wrapping_add(1i32);
       }
     }
       let e119 = v3_i;
       v3_i = (e119).wrapping_add(1i32);
     }
   }
     let e122 = v2_j;
     v2_j = (e122).wrapping_add(1i32);
   }
 }
   let e125 = v1_k;
   v1_k = (e125).wrapping_add(1i32);
 }
 let e127 = v0_sum;
 return e127;
}
#[inline]
pub fn n_gabor(a_v: Vec3, a_scale: f32, a_frequency0: f32, a_anisotropy: f32, a_orientation2: f32, a_orientation3: Vec3, a_three: bool) -> GaborOut {
 let mut v0_ph: Vec2 = Vec2::ZERO;
 let mut v1_sd: f32 = 1.0f32;
 let mut v2_phase: f32 = 0.5f32;
 let mut v3_: bool = false;
 let e7 = (a_v * a_scale);
 let e10 = (1.0f32 - rt::saturate(a_anisotropy));
 let e12 = rt::max(0.001f32, a_frequency0);
 if a_three {
 let e16 = unit(a_orientation3);
 let e17 = gabor3(e7, e12, e10, e16);
 v0_ph = e17;
 v1_sd = 0.8408964f32;
 } else {
 let e20 = gabor2(Vec2::new(e7.x, e7.y), e12, e10, a_orientation2);
 v0_ph = e20;
 }
 let e21 = v1_sd;
 let e23 = (6.0f32 * e21);
 let e27 = v0_ph.x;
 if (!(e27 != 0.0f32)) {
 let e34 = v0_ph.y;
 v3_ = (e34 != 0.0f32);
 } else {
 v3_ = true;
 }
 let e38 = v3_;
 if e38 {
 let e40 = v0_ph.y;
 let e42 = v0_ph.x;
 v2_phase = ((rt::atan2(e40, e42) + PI) / 6.2831855f32);
 }
 let e49 = v0_ph.y;
 let e54 = (((e49 / e23) * 0.5f32) + 0.5f32);
 let e55 = v2_phase;
 let e56 = v0_ph;
 let e57 = v0_ph;
 let e60 = (rt::sqrt((e56).dot(e57)) / e23);
 return GaborOut { value: e54, phase: e55, intensity: e60 };
}
#[inline]
pub fn n_wave(a_v: Vec3, a_scale: f32, a_distortion: f32, a_detail: f32, a_dscale: f32, a_droughness: f32, a_phase: f32, a_kind: u32, a_axis: u32, a_profile: u32) -> f32 {
 let mut v0_n: f32 = 0.0f32;
 let mut v1_r: Vec3 = Vec3::ZERO;
 let e12 = v3(1e-6f32);
 let e15 = (((a_v * a_scale) + e12) * 0.999999f32);
 if (a_kind == 0u32) {
 if (a_axis == 0u32) {
 v0_n = (e15.x * 20.0f32);
 } else {
 if (a_axis == 1u32) {
 v0_n = (e15.y * 20.0f32);
 } else {
 if (a_axis == 2u32) {
 v0_n = (e15.z * 20.0f32);
 } else {
 v0_n = (((e15.x + e15.y) + e15.z) * 10.0f32);
 }
 }
 }
 } else {
 v1_r = e15;
 if (a_axis == 0u32) {
 v1_r.x = 0.0f32;
 } else {
 if (a_axis == 1u32) {
 v1_r.y = 0.0f32;
 } else {
 if (a_axis == 2u32) {
 v1_r.z = 0.0f32;
 }
 }
 }
 let e54 = v1_r;
 let e55 = v1_r;
 v0_n = (rt::sqrt((e54).dot(e55)) * 20.0f32);
 }
 let e60 = v0_n;
 v0_n = (e60 + a_phase);
 if (a_distortion != 0.0f32) {
 let e64 = v0_n;
 let e65 = (e15 * a_dscale);
 let e74 = noise_fbm(Vec4::new((e65).x, (e65).y, (e65).z, 0.0f32), 3u32, rt::clamp(a_detail, 0.0f32, 15.0f32), a_droughness, 2.0f32, true);
 v0_n = (e64 + (a_distortion * ((e74 * 2.0f32) - 1.0f32)));
 }
 if (a_profile == 0u32) {
 let e83 = v0_n;
 return (0.5f32 + (0.5f32 * rt::sin((e83 - 1.5707964f32))));
 }
 let e91 = v0_n;
 v0_n = (e91 / TAU);
 if (a_profile == 1u32) {
 let e96 = v0_n;
 let e97 = v0_n;
 return (e96 - rt::floor(e97));
 }
 let e100 = v0_n;
 let e101 = v0_n;
 return (rt::abs((e100 - rt::floor((e101 + 0.5f32)))) * 2.0f32);
}
#[inline]
pub fn n_magic(a_v: Vec3, a_scale: f32, a_distortion: f32, a_n: u32) -> Vec3 {
 let mut v0_x: f32 = 0.0f32;
 let mut v1_y: f32 = 0.0f32;
 let mut v2_z: f32 = 0.0f32;
 let e7 = rt::fmod((a_v.x * a_scale), TAU);
 let e11 = rt::fmod((a_v.y * a_scale), TAU);
 let e15 = rt::fmod((a_v.z * a_scale), TAU);
 let e16 = Vec3::new(e7, e11, e15);
 v0_x = rt::sin((((e16.x + e16.y) + e16.z) * 5.0f32));
 v1_y = rt::cos(((((-e16.x) + e16.y) - e16.z) * 5.0f32));
 v2_z = (-rt::cos(((((-e16.x) - e16.y) + e16.z) * 5.0f32)));
 if (a_n > 0u32) {
 let e49 = v0_x;
 v0_x = (e49 * a_distortion);
 let e51 = v1_y;
 v1_y = (e51 * a_distortion);
 let e53 = v2_z;
 v2_z = (e53 * a_distortion);
 let e55 = v0_x;
 let e56 = v1_y;
 let e58 = v2_z;
 v1_y = ((-rt::cos(((e55 - e56) + e58))) * a_distortion);
 }
 if (a_n > 1u32) {
 let e65 = v0_x;
 let e66 = v1_y;
 let e68 = v2_z;
 v0_x = (rt::cos(((e65 - e66) - e68)) * a_distortion);
 }
 if (a_n > 2u32) {
 let e74 = v0_x;
 let e76 = v1_y;
 let e78 = v2_z;
 v2_z = (rt::sin((((-e74) - e76) - e78)) * a_distortion);
 }
 if (a_n > 3u32) {
 let e84 = v0_x;
 let e86 = v1_y;
 let e88 = v2_z;
 v0_x = ((-rt::cos((((-e84) + e86) - e88))) * a_distortion);
 }
 if (a_n > 4u32) {
 let e95 = v0_x;
 let e97 = v1_y;
 let e99 = v2_z;
 v1_y = ((-rt::sin((((-e95) + e97) + e99))) * a_distortion);
 }
 if (a_n > 5u32) {
 let e106 = v0_x;
 let e108 = v1_y;
 let e110 = v2_z;
 v1_y = ((-rt::cos((((-e106) + e108) + e110))) * a_distortion);
 }
 if (a_n > 6u32) {
 let e117 = v0_x;
 let e118 = v1_y;
 let e120 = v2_z;
 v0_x = (rt::cos(((e117 + e118) + e120)) * a_distortion);
 }
 if (a_n > 7u32) {
 let e126 = v0_x;
 let e127 = v1_y;
 let e129 = v2_z;
 v2_z = (rt::sin(((e126 + e127) - e129)) * a_distortion);
 }
 if (a_n > 8u32) {
 let e135 = v0_x;
 let e137 = v1_y;
 let e139 = v2_z;
 v0_x = ((-rt::cos((((-e135) - e137) + e139))) * a_distortion);
 }
 if (a_n > 9u32) {
 let e146 = v0_x;
 let e147 = v1_y;
 let e149 = v2_z;
 v1_y = ((-rt::sin(((e146 - e147) + e149))) * a_distortion);
 }
 if (a_distortion != 0.0f32) {
 let e156 = v0_x;
 v0_x = (e156 / (2.0f32 * a_distortion));
 let e160 = v1_y;
 v1_y = (e160 / (2.0f32 * a_distortion));
 let e164 = v2_z;
 v2_z = (e164 / (2.0f32 * a_distortion));
 }
 let e168 = v0_x;
 let e170 = (0.5f32 - e168);
 let e171 = v1_y;
 let e173 = (0.5f32 - e171);
 let e174 = v2_z;
 let e176 = (0.5f32 - e174);
 return Vec3::new(e170, e173, e176);
}
#[inline]
pub fn n_gradient(a_p: Vec3, a_kind: u32) -> f32 {
 let mut v0_: bool = false;
 if (a_kind == 0u32) {
 return rt::saturate(a_p.x);
 }
 if (a_kind == 1u32) {
 let e10 = rt::max(a_p.x, 0.0f32);
 return rt::saturate((e10 * e10));
 }
 if (a_kind == 2u32) {
 let e16 = rt::saturate(a_p.x);
 return rt::saturate((((3.0f32 * e16) * e16) - (((2.0f32 * e16) * e16) * e16)));
 }
 if (a_kind == 3u32) {
 return rt::saturate(((a_p.x + a_p.y) * 0.5f32));
 }
 if (a_kind == 4u32) {
 if (a_p.x == 0.0f32) {
 v0_ = (a_p.y == 0.0f32);
 } else {
 v0_ = false;
 }
 let e45 = v0_;
 if e45 {
 return 0.5f32;
 }
 return rt::saturate(((rt::atan2(a_p.y, a_p.x) / TAU) + 0.5f32));
 }
 let e60 = rt::max((0.999999f32 - rt::sqrt((a_p).dot(a_p))), 0.0f32);
 if (a_kind == 5u32) {
 return rt::saturate((e60 * e60));
 }
 return rt::saturate(e60);
}
#[inline]
pub fn n_checker(a_v: Vec3, a_scale: f32) -> f32 {
 let e4 = v3(1e-6f32);
 let e10 = rt::abs(rt::Cast::i32s(rt::floor((((a_v * a_scale) + e4) * 0.999999f32))));
 return (if ((rt::imod(e10.x, 2i32) == rt::imod(e10.y, 2i32)) == (rt::imod(e10.z, 2i32) != 0i32)) { 1.0f32 } else { 0.0f32 });
}
#[inline]
pub fn brick_noise(a_k: i32) -> f32 {
 let mut v0_n: u32 = 0u32;
 v0_n = ((rt::Bits::u32s(a_k)).wrapping_add(1013u32) & 2147483647u32);
 let e7 = v0_n;
 let e10 = v0_n;
 v0_n = ((e7 >> 13u32) ^ e10);
 let e12 = v0_n;
 let e13 = v0_n;
 let e14 = v0_n;
 return (0.5f32 * ((((((e12).wrapping_mul((((e13).wrapping_mul(e14)).wrapping_mul(60493u32)).wrapping_add(19990303u32))).wrapping_add(1376312589u32) & 2147483647u32)) as f32) / 1073741800.0f32));
}
#[inline]
pub fn n_brick(a_v: Vec3, a_scale: f32, a_mortar_size: f32, a_mortar_smooth: f32, a_bias: f32, a_width: f32, a_row: f32, a_offset_amount: f32, a_offset_every: i32, a_squash: f32, a_squash_every: i32) -> Vec2 {
 let mut v0_w: f32 = 0.0f32;
 let mut v1_o: f32 = 0.0f32;
 let mut v2_: bool = false;
 let mut v3_m: f32 = 0.0f32;
 let e11 = (a_v * a_scale);
 let e15 = ((rt::floor((e11.y / a_row))) as i32);
 v0_w = a_width;
 if (a_offset_every != 0i32) {
 v2_ = (a_squash_every != 0i32);
 } else {
 v2_ = false;
 }
 let e26 = v2_;
 if e26 {
 if (rt::imod(e15, a_squash_every) == 0i32) {
 let e30 = v0_w;
 v0_w = (e30 * a_squash);
 }
 if (rt::imod(e15, a_offset_every) == 0i32) {
 let e35 = v0_w;
 v1_o = (e35 * a_offset_amount);
 }
 }
 let e38 = v1_o;
 let e40 = v0_w;
 let e43 = ((rt::floor(((e11.x + e38) / e40))) as i32);
 let e45 = v1_o;
 let e47 = v0_w;
 let e50 = ((e11.x + e45) - (e47 * ((e43) as f32)));
 let e54 = (e11.y - (a_row * ((e15) as f32)));
 let e60 = brick_noise(((e15 << 16u32)).wrapping_add((e43 & 65535i32)));
 let e62 = rt::saturate((e60 + a_bias));
 let e64 = v0_w;
 let e68 = rt::min(rt::min(e50, e54), rt::min((e64 - e50), (a_row - e54)));
 if (e68 < a_mortar_size) {
 if (a_mortar_smooth == 0.0f32) {
 v3_m = 1.0f32;
 } else {
 let e79 = smooth01(((1.0f32 - (e68 / a_mortar_size)) / a_mortar_smooth));
 v3_m = e79;
 }
 }
 let e80 = v3_m;
 return Vec2::new(e62, e80);
}
#[inline]
pub fn n_brick_color(a_tm: Vec2, a_a: Vec3, a_b: Vec3, a_mortar: Vec3) -> Vec3 {
 let mut v0_c: Vec3 = Vec3::ZERO;
 v0_c = a_a;
 if (a_tm.y != 1.0f32) {
 v0_c = (((1.0f32 - a_tm.x) * a_a) + (a_tm.x * a_b));
 }
 let e15 = v0_c;
 return ((e15 * (1.0f32 - a_tm.y)) + (a_mortar * a_tm.y));
}
#[inline]
pub fn n_image_uv(a_p: Vec3, a_projection: u32) -> Vec2 {
 let mut v0_u: f32 = 0.0f32;
 let mut v1_: bool = false;
 if (a_projection == 0u32) {
 return Vec2::new(a_p.x, a_p.y);
 }
 let e6 = v3(0.5f32);
 let e9 = ((a_p - e6) * 2.0f32);
 if (a_projection == 1u32) {
 let e12 = (e9).dot(e9);
 if (e12 <= 0.0f32) {
 return Vec2::splat(0.0f32);
 }
 if (!(e9.x != 0.0f32)) {
 v1_ = (e9.y != 0.0f32);
 } else {
 v1_ = true;
 }
 let e29 = v1_;
 if e29 {
 v0_u = (0.5f32 - (rt::atan2(e9.x, e9.y) / TAU));
 }
 let e37 = v0_u;
 let e48 = (1.0f32 - (rt::acos(rt::clamp((e9.z / rt::sqrt(e12)), (-1.0f32), 1.0f32)) * INV_PI));
 return Vec2::new(e37, e48);
 }
 let e57 = rt::sqrt(((e9.x * e9.x) + (e9.y * e9.y)));
 if (e57 <= 0.0f32) {
 return Vec2::splat(0.0f32);
 }
 let e72 = ((1.0f32 - (rt::atan2((e9.x / e57), (e9.y / e57)) / PI)) * 0.5f32);
 let e77 = ((e9.z + 1.0f32) * 0.5f32);
 return Vec2::new(e72, e77);
}
#[inline]
pub fn n_env_uv(a_v: Vec3, a_mirror_ball: bool) -> Vec2 {
 let mut v0_d: Vec3 = Vec3::ZERO;
 let mut v1_a: f32 = 0.0f32;
 let mut v2_: bool = false;
 let e2 = safe_normalize(a_v);
 v0_d = e2;
 if a_mirror_ball {
 let e5 = v0_d.y;
 v0_d.y = (e5 - 1.0f32);
 let e9 = v0_d.y;
 let e16 = (2.0f32 * rt::sqrt(rt::max(((-0.5f32) * e9), 0.0f32)));
 if (e16 > 0.0f32) {
 let e19 = v0_d;
 v0_d = (e19 / Vec3::splat(e16));
 }
 let e23 = v0_d.x;
 let e27 = (0.5f32 * (e23 + 1.0f32));
 let e29 = v0_d.z;
 let e33 = (0.5f32 * (e29 + 1.0f32));
 return Vec2::new(e27, e33);
 }
 let e35 = v0_d;
 let e36 = is_zero3(e35);
 if e36 {
 return Vec2::splat(0.0f32);
 }
 let e42 = v0_d.x;
 if (!(e42 != 0.0f32)) {
 let e49 = v0_d.y;
 v2_ = (e49 != 0.0f32);
 } else {
 v2_ = true;
 }
 let e53 = v2_;
 if e53 {
 let e55 = v0_d.y;
 let e57 = v0_d.x;
 v1_a = rt::atan2(e55, e57);
 }
 let e59 = v1_a;
 let e63 = ((e59 - PI) / (-6.2831855f32));
 let e65 = v0_d.z;
 let e66 = v0_d;
 let e67 = v0_d;
 let e78 = ((rt::acos(rt::clamp((e65 / rt::sqrt((e66).dot(e67))), (-1.0f32), 1.0f32)) - PI) / (-3.1415927f32));
 return Vec2::new(e63, e78);
}
#[inline]
pub fn n_box_weights(a_object_normal: Vec3, a_blend: f32) -> Vec3 {
 let mut v0_n: Vec3 = Vec3::ZERO;
 let mut v1_w: Vec3 = Vec3::splat(0.0f32);
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 let mut v4_: bool = false;
 v0_n = rt::abs(a_object_normal);
 let e4 = v0_n;
 let e6 = v0_n.x;
 let e8 = v0_n.y;
 let e11 = v0_n.z;
 v0_n = (e4 / Vec3::splat(((e6 + e8) + e11)));
 let e18 = (0.5f32 * (1.0f32 + a_blend));
 let e23 = v0_n.x;
 let e25 = v0_n.x;
 let e27 = v0_n.y;
 if (e23 > (e18 * (e25 + e27))) {
 let e34 = v0_n.x;
 let e36 = v0_n.x;
 let e38 = v0_n.z;
 v2_ = (e34 > (e18 * (e36 + e38)));
 } else {
 v2_ = false;
 }
 let e43 = v2_;
 if e43 {
 v1_w.x = 1.0f32;
 } else {
 let e47 = v0_n.y;
 let e49 = v0_n.x;
 let e51 = v0_n.y;
 if (e47 > (e18 * (e49 + e51))) {
 let e58 = v0_n.y;
 let e60 = v0_n.y;
 let e62 = v0_n.z;
 v3_ = (e58 > (e18 * (e60 + e62)));
 } else {
 v3_ = false;
 }
 let e67 = v3_;
 if e67 {
 v1_w.y = 1.0f32;
 } else {
 let e71 = v0_n.z;
 let e73 = v0_n.x;
 let e75 = v0_n.z;
 if (e71 > (e18 * (e73 + e75))) {
 let e82 = v0_n.z;
 let e84 = v0_n.y;
 let e86 = v0_n.z;
 v4_ = (e82 > (e18 * (e84 + e86)));
 } else {
 v4_ = false;
 }
 let e91 = v4_;
 if e91 {
 v1_w.z = 1.0f32;
 } else {
 if (a_blend > 0.0f32) {
 let e97 = v0_n.z;
 let e101 = v0_n.y;
 let e103 = v0_n.x;
 if (e97 < ((1.0f32 - e18) * (e101 + e103))) {
 let e109 = v0_n.x;
 let e111 = v0_n.x;
 let e113 = v0_n.y;
 v1_w.x = rt::saturate((((e109 / (e111 + e113)) - (0.5f32 * (1.0f32 - a_blend))) / a_blend));
 let e125 = v1_w.x;
 v1_w.y = (1.0f32 - e125);
 } else {
 let e129 = v0_n.x;
 let e133 = v0_n.y;
 let e135 = v0_n.z;
 if (e129 < ((1.0f32 - e18) * (e133 + e135))) {
 let e141 = v0_n.y;
 let e143 = v0_n.y;
 let e145 = v0_n.z;
 v1_w.y = rt::saturate((((e141 / (e143 + e145)) - (0.5f32 * (1.0f32 - a_blend))) / a_blend));
 let e157 = v1_w.y;
 v1_w.z = (1.0f32 - e157);
 } else {
 let e161 = v0_n.y;
 let e165 = v0_n.x;
 let e167 = v0_n.z;
 if (e161 < ((1.0f32 - e18) * (e165 + e167))) {
 let e173 = v0_n.x;
 let e175 = v0_n.x;
 let e177 = v0_n.z;
 v1_w.x = rt::saturate((((e173 / (e175 + e177)) - (0.5f32 * (1.0f32 - a_blend))) / a_blend));
 let e189 = v1_w.x;
 v1_w.z = (1.0f32 - e189);
 } else {
 let e194 = v0_n;
 let e198 = v3((e18 - 1.0f32));
 v1_w = ((((2.0f32 - e18) * e194) + e198) / Vec3::splat(((2.0f32 * e18) - 1.0f32)));
 }
 }
 }
 } else {
 v1_w.x = 1.0f32;
 }
 }
 }
 }
 let e208 = v1_w;
 return e208;
}
#[inline]
pub fn n_box_uv(a_p: Vec3, a_n: Vec3, a_axis: u32) -> Vec2 {
 if (a_axis == 0u32) {
 let e12 = (if (a_n.x < 0.0f32) { (1.0f32 - a_p.y) } else { a_p.y });
 let e13 = a_p.z;
 return Vec2::new(e12, e13);
 }
 if (a_axis == 1u32) {
 let e24 = (if (a_n.y > 0.0f32) { (1.0f32 - a_p.x) } else { a_p.x });
 let e25 = a_p.z;
 return Vec2::new(e24, e25);
 }
 let e34 = (if (a_n.z > 0.0f32) { (1.0f32 - a_p.y) } else { a_p.y });
 let e35 = a_p.x;
 return Vec2::new(e34, e35);
}
#[inline]
pub fn n_image_decode(a_c0: Vec4, a_unassociate: bool, a_srgb: bool) -> Vec4 {
 let mut v0_c: Vec4 = Vec4::ZERO;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 v0_c = a_c0;
 if a_unassociate {
 let e7 = v0_c.w;
 v1_ = (e7 != 1.0f32);
 } else {
 v1_ = false;
 }
 let e11 = v1_;
 if e11 {
 let e15 = v0_c.w;
 v2_ = (e15 != 0.0f32);
 } else {
 v2_ = false;
 }
 let e19 = v2_;
 if e19 {
 let e20 = v0_c;
 let e23 = v0_c.w;
 let e25 = (Vec3::new(e20.x, e20.y, e20.z) / Vec3::splat(e23));
 let e27 = v0_c.w;
 v0_c = Vec4::new((e25).x, (e25).y, (e25).z, e27);
 }
 if a_srgb {
 let e30 = v0_c.x;
 let e31 = srgb_to_linear1(e30);
 let e33 = v0_c.y;
 let e34 = srgb_to_linear1(e33);
 let e36 = v0_c.z;
 let e37 = srgb_to_linear1(e36);
 let e39 = v0_c.w;
 v0_c = Vec4::new(e31, e34, e37, e39);
 }
 let e41 = v0_c;
 return e41;
}
#[inline]
pub fn n_box_mix(a_a: Vec4, a_b: Vec4, a_c: Vec4, a_w: Vec3) -> Vec4 {
 return (((a_a * a_w.x) + (a_b * a_w.y)) + (a_c * a_w.z));
}
#[inline]
pub fn n_add(a_a: f32, a_b: f32) -> f32 {
 return (a_a + a_b);
}
#[inline]
pub fn n_sub(a_a: f32, a_b: f32) -> f32 {
 return (a_a - a_b);
}
#[inline]
pub fn n_mul(a_a: f32, a_b: f32) -> f32 {
 return (a_a * a_b);
}
#[inline]
pub fn n_div(a_a: f32, a_b: f32) -> f32 {
 let e2 = safe_div(a_a, a_b);
 return e2;
}
#[inline]
pub fn n_madd(a_a: f32, a_b: f32, a_c: f32) -> f32 {
 return ((a_a * a_b) + a_c);
}
#[inline]
pub fn n_min(a_a: f32, a_b: f32) -> f32 {
 return rt::min(a_a, a_b);
}
#[inline]
pub fn n_max(a_a: f32, a_b: f32) -> f32 {
 return rt::max(a_a, a_b);
}
#[inline]
pub fn n_pow(a_a: f32, a_b: f32) -> f32 {
 let e2 = safe_pow(a_a, a_b);
 return e2;
}
#[inline]
pub fn n_less(a_a: f32, a_b: f32) -> f32 {
 return (if (a_a < a_b) { 1.0f32 } else { 0.0f32 });
}
#[inline]
pub fn n_greater(a_a: f32, a_b: f32) -> f32 {
 return (if (a_a > a_b) { 1.0f32 } else { 0.0f32 });
}
#[inline]
pub fn n_abs(a_a: f32) -> f32 {
 return rt::abs(a_a);
}
#[inline]
pub fn n_sqrt(a_a: f32) -> f32 {
 let e1 = safe_sqrt(a_a);
 return e1;
}
#[inline]
pub fn n_floor(a_a: f32) -> f32 {
 return rt::floor(a_a);
}
#[inline]
pub fn n_fract(a_a: f32) -> f32 {
 return (a_a - rt::floor(a_a));
}
#[inline]
pub fn n_sine(a_a: f32) -> f32 {
 return rt::sin(a_a);
}
#[inline]
pub fn n_cosine(a_a: f32) -> f32 {
 return rt::cos(a_a);
}
#[inline]
pub fn n_saturate(a_a: f32) -> f32 {
 return rt::saturate(a_a);
}
#[inline]
pub fn smooth_min(a_a: f32, a_b: f32, a_k: f32) -> f32 {
 if (a_k != 0.0f32) {
 let e10 = (rt::max((a_k - rt::abs((a_a - a_b))), 0.0f32) / a_k);
 return (rt::min(a_a, a_b) - ((((e10 * e10) * e10) * a_k) * 0.16666667f32));
 }
 return rt::min(a_a, a_b);
}
#[inline]
pub fn n_math(a_a: f32, a_b: f32, a_c: f32, a_op: u32) -> f32 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 's1: { match a_op {
    0 => {
    let e4 = safe_log(a_a, a_b);
    return e4;
    }
    1 => {
    if (a_a > 0.0f32) {
    return (1.0f32 / rt::sqrt(a_a));
    }
    return 0.0f32;
    }
    2 => {
    return rt::exp(a_a);
    }
    3 => {
    return rt::sign(a_a);
    }
    4 => {
    if (!(a_a == a_b)) {
    v0_ = (rt::abs((a_a - a_b)) <= rt::max(a_c, 1.1920929e-7f32));
    } else {
    v0_ = true;
    }
    let e23 = v0_;
    return (if e23 { 1.0f32 } else { 0.0f32 });
    }
    5 => {
    let e27 = smooth_min(a_a, a_b, a_c);
    return e27;
    }
    6 => {
    let e30 = smooth_min((-a_a), (-a_b), a_c);
    return (-e30);
    }
    7 => {
    return rt::floor((a_a + 0.5f32));
    }
    8 => {
    return rt::ceil(a_a);
    }
    9 => {
    return rt::trunc(a_a);
    }
    10 => {
    if (a_b != 0.0f32) {
    return rt::fmod(a_a, a_b);
    }
    return 0.0f32;
    }
    11 => {
    if (a_b != 0.0f32) {
    return (a_a - (rt::floor((a_a / a_b)) * a_b));
    }
    return 0.0f32;
    }
    12 => {
    let e48 = wrap1(a_a, a_b, a_c);
    return e48;
    }
    13 => {
    let e49 = safe_div(a_a, a_b);
    return (rt::floor(e49) * a_b);
    }
    14 => {
    if (a_b != 0.0f32) {
    let e57 = ((a_a - a_b) / (a_b * 2.0f32));
    return rt::abs(((((e57 - rt::floor(e57)) * a_b) * 2.0f32) - a_b));
    }
    return 0.0f32;
    }
    15 => {
    return rt::tan(a_a);
    }
    16 => {
    return rt::asin(rt::clamp(a_a, (-1.0f32), 1.0f32));
    }
    17 => {
    return rt::acos(rt::clamp(a_a, (-1.0f32), 1.0f32));
    }
    18 => {
    return rt::atan(a_a);
    }
    19 => {
    if (a_a == 0.0f32) {
    v1_ = (a_b == 0.0f32);
    } else {
    v1_ = false;
    }
    let e83 = v1_;
    if e83 {
    return 0.0f32;
    }
    return rt::atan2(a_a, a_b);
    }
    20 => {
    return rt::sinh(a_a);
    }
    21 => {
    return rt::cosh(a_a);
    }
    22 => {
    return rt::tanh(a_a);
    }
    23 => {
    return (a_a * 0.017453292f32);
    }
    24 => {
    return (a_a * 57.295776f32);
    }
    _ => {
    return 0.0f32;
    }
 } }
 unreachable!()
}
#[inline]
pub fn n_vadd(a_a: Vec3, a_b: Vec3) -> Vec3 {
 return (a_a + a_b);
}
#[inline]
pub fn n_vsub(a_a: Vec3, a_b: Vec3) -> Vec3 {
 return (a_a - a_b);
}
#[inline]
pub fn n_vmul(a_a: Vec3, a_b: Vec3) -> Vec3 {
 return (a_a * a_b);
}
#[inline]
pub fn n_vmadd(a_a: Vec3, a_b: Vec3, a_c: Vec3) -> Vec3 {
 return ((a_a * a_b) + a_c);
}
#[inline]
pub fn n_vscale(a_a: Vec3, a_k: f32) -> Vec3 {
 return (a_a * a_k);
}
#[inline]
pub fn n_vnormalize(a_a: Vec3) -> Vec3 {
 let e1 = safe_normalize(a_a);
 return e1;
}
#[inline]
pub fn n_vdot(a_a: Vec3, a_b: Vec3) -> f32 {
 return (a_a).dot(a_b);
}
#[inline]
pub fn n_vlength(a_a: Vec3) -> f32 {
 return rt::sqrt((a_a).dot(a_a));
}
#[inline]
pub fn n_vdistance(a_a: Vec3, a_b: Vec3) -> f32 {
 let e2 = (a_a - a_b);
 return rt::sqrt((e2).dot(e2));
}
#[inline]
pub fn n_vabs(a_a: Vec3) -> Vec3 {
 return rt::abs(a_a);
}
#[inline]
pub fn n_vmath(a_a: Vec3, a_b: Vec3, a_c: Vec3, a_k: f32, a_op: u32) -> Vec3 {
 's1: { match a_op {
    0 => {
    let e5 = safe_div3(a_a, a_b);
    return e5;
    }
    1 => {
    return (a_a).cross(a_b);
    }
    2 => {
    let e7 = (a_b).dot(a_b);
    if (e7 != 0.0f32) {
    return (a_b * ((a_a).dot(a_b) / e7));
    }
    let e14 = v3(0.0f32);
    return e14;
    }
    3 => {
    let e15 = safe_normalize(a_b);
    return (a_a - (e15 * (2.0f32 * (a_a).dot(e15))));
    }
    4 => {
    let e21 = safe_normalize(a_b);
    let e22 = (e21).dot(a_a);
    let e29 = (1.0f32 - ((a_k * a_k) * (1.0f32 - (e22 * e22))));
    if (e29 < 0.0f32) {
    let e33 = v3(0.0f32);
    return e33;
    }
    return ((a_k * a_a) - (((a_k * e22) + rt::sqrt(e29)) * e21));
    }
    5 => {
    if ((a_c).dot(a_b) < 0.0f32) {
    return a_a;
    }
    return (-a_a);
    }
    6 => {
    let e44 = safe_div3(a_a, a_b);
    return (rt::floor(e44) * a_b);
    }
    7 => {
    let e48 = v3(0.5f32);
    return rt::floor((a_a + e48));
    }
    8 => {
    return rt::floor(a_a);
    }
    9 => {
    return rt::ceil(a_a);
    }
    10 => {
    let e57 = n_math(a_a.x, a_b.x, 0.0f32, 10u32);
    let e62 = n_math(a_a.y, a_b.y, 0.0f32, 10u32);
    let e67 = n_math(a_a.z, a_b.z, 0.0f32, 10u32);
    return Vec3::new(e57, e62, e67);
    }
    11 => {
    let e72 = wrap1(a_a.x, a_b.x, a_c.x);
    let e76 = wrap1(a_a.y, a_b.y, a_c.y);
    let e80 = wrap1(a_a.z, a_b.z, a_c.z);
    return Vec3::new(e72, e76, e80);
    }
    12 => {
    return (a_a - rt::floor(a_a));
    }
    13 => {
    let e86 = safe_pow(a_a.x, a_b.x);
    let e89 = safe_pow(a_a.y, a_b.y);
    let e92 = safe_pow(a_a.z, a_b.z);
    return Vec3::new(e86, e89, e92);
    }
    14 => {
    return rt::sign(a_a);
    }
    15 => {
    return rt::min(a_a, a_b);
    }
    16 => {
    return rt::max(a_a, a_b);
    }
    17 => {
    return rt::sin(a_a);
    }
    18 => {
    return rt::cos(a_a);
    }
    19 => {
    return rt::tan(a_a);
    }
    _ => {
    let e101 = v3(0.0f32);
    return e101;
    }
 } }
 unreachable!()
}
#[inline]
pub fn n_vec(a_x: f32, a_y: f32, a_z: f32) -> Vec3 {
 return Vec3::new(a_x, a_y, a_z);
}
#[inline]
pub fn n_splat(a_x: f32) -> Vec3 {
 let e1 = v3(a_x);
 return e1;
}
#[inline]
pub fn n_average(a_c: Vec3) -> f32 {
 let e1 = avg3(a_c);
 return e1;
}
#[inline]
pub fn n_luminance(a_c: Vec3) -> f32 {
 let e1 = lum(a_c);
 return e1;
}
#[inline]
pub fn n_mix(a_t: f32, a_a: f32, a_b: f32) -> f32 {
 return ((a_a * (1.0f32 - a_t)) + (a_b * a_t));
}
#[inline]
pub fn n_vmix(a_t: f32, a_a: Vec3, a_b: Vec3) -> Vec3 {
 return ((a_a * (1.0f32 - a_t)) + (a_b * a_t));
}
#[inline]
pub fn n_vmix3(a_t: Vec3, a_a: Vec3, a_b: Vec3) -> Vec3 {
 let e4 = v3(1.0f32);
 return ((a_a * (e4 - a_t)) + (a_b * a_t));
}
#[inline]
pub fn n_vsaturate(a_c: Vec3) -> Vec3 {
 return rt::saturate(a_c);
}
#[inline]
pub fn overlay1(a_t: f32, a_a: f32, a_b: f32) -> f32 {
 if (a_a < 0.5f32) {
 return (a_a * ((1.0f32 - a_t) + ((2.0f32 * a_t) * a_b)));
 }
 return (1.0f32 - (((1.0f32 - a_t) + ((2.0f32 * a_t) * (1.0f32 - a_b))) * (1.0f32 - a_a)));
}
#[inline]
pub fn divide1(a_t: f32, a_a: f32, a_b: f32) -> f32 {
 if (a_b != 0.0f32) {
 return (((1.0f32 - a_t) * a_a) + ((a_t * a_a) / a_b));
 }
 return a_a;
}
#[inline]
pub fn dodge1(a_t: f32, a_a: f32, a_b: f32) -> f32 {
 if (a_a == 0.0f32) {
 return a_a;
 }
 let e7 = (1.0f32 - (a_t * a_b));
 if (e7 <= 0.0f32) {
 return 1.0f32;
 }
 return rt::min((a_a / e7), 1.0f32);
}
#[inline]
pub fn burn1(a_t: f32, a_a: f32, a_b: f32) -> f32 {
 let e6 = ((1.0f32 - a_t) + (a_t * a_b));
 if (e6 <= 0.0f32) {
 return 0.0f32;
 }
 return rt::saturate((1.0f32 - ((1.0f32 - a_a) / e6)));
}
#[inline]
pub fn n_blend(a_t: f32, a_a: Vec3, a_b: Vec3, a_mode: u32) -> Vec3 {
 's1: { match a_mode {
    0 => {
    let e4 = lerp3(a_a, a_b, a_t);
    return e4;
    }
    1 => {
    let e6 = lerp3(a_a, rt::min(a_a, a_b), a_t);
    return e6;
    }
    2 => {
    let e8 = lerp3(a_a, (a_a * a_b), a_t);
    return e8;
    }
    3 => {
    let e11 = burn1(a_t, a_a.x, a_b.x);
    let e14 = burn1(a_t, a_a.y, a_b.y);
    let e17 = burn1(a_t, a_a.z, a_b.z);
    return Vec3::new(e11, e14, e17);
    }
    4 => {
    let e20 = lerp3(a_a, rt::max(a_a, a_b), a_t);
    return e20;
    }
    5 => {
    let e22 = v3(1.0f32);
    let e25 = v3((1.0f32 - a_t));
    let e27 = v3(1.0f32);
    let e32 = v3(1.0f32);
    return (e22 - ((e25 + (a_t * (e27 - a_b))) * (e32 - a_a)));
    }
    6 => {
    let e38 = dodge1(a_t, a_a.x, a_b.x);
    let e41 = dodge1(a_t, a_a.y, a_b.y);
    let e44 = dodge1(a_t, a_a.z, a_b.z);
    return Vec3::new(e38, e41, e44);
    }
    7 => {
    let e47 = lerp3(a_a, (a_a + a_b), a_t);
    return e47;
    }
    8 => {
    let e50 = overlay1(a_t, a_a.x, a_b.x);
    let e53 = overlay1(a_t, a_a.y, a_b.y);
    let e56 = overlay1(a_t, a_a.z, a_b.z);
    return Vec3::new(e50, e53, e56);
    }
    9 => {
    let e59 = v3(1.0f32);
    let e61 = v3(1.0f32);
    let e64 = v3(1.0f32);
    let e72 = v3(1.0f32);
    return (((1.0f32 - a_t) * a_a) + (a_t * ((((e72 - a_a) * a_b) * a_a) + (a_a * (e59 - ((e61 - a_b) * (e64 - a_a)))))));
    }
    10 => {
    let e83 = v3(1.0f32);
    return (a_a + (a_t * ((2.0f32 * a_b) - e83)));
    }
    11 => {
    let e89 = lerp3(a_a, rt::abs((a_a - a_b)), a_t);
    return e89;
    }
    12 => {
    let e95 = lerp3(a_a, ((a_a + a_b) - ((2.0f32 * a_a) * a_b)), a_t);
    let e97 = v3(0.0f32);
    return rt::max(e95, e97);
    }
    13 => {
    let e100 = lerp3(a_a, (a_a - a_b), a_t);
    return e100;
    }
    14 => {
    let e103 = divide1(a_t, a_a.x, a_b.x);
    let e106 = divide1(a_t, a_a.y, a_b.y);
    let e109 = divide1(a_t, a_a.z, a_b.z);
    return Vec3::new(e103, e106, e109);
    }
    15 => {
    let e111 = rgb_to_hsv(a_b);
    if (e111.y == 0.0f32) {
    return a_a;
    }
    let e115 = rgb_to_hsv(a_a);
    let e116 = e111.x;
    let e117 = e115.y;
    let e118 = e115.z;
    let e120 = hsv_to_rgb(Vec3::new(e116, e117, e118));
    let e121 = lerp3(a_a, e120, a_t);
    return e121;
    }
    16 => {
    let e122 = rgb_to_hsv(a_a);
    if (e122.y == 0.0f32) {
    return a_a;
    }
    let e126 = e122.x;
    let e131 = rgb_to_hsv(a_b);
    let e134 = (((1.0f32 - a_t) * e122.y) + (a_t * e131.y));
    let e135 = e122.z;
    let e137 = hsv_to_rgb(Vec3::new(e126, e134, e135));
    return e137;
    }
    17 => {
    let e138 = rgb_to_hsv(a_b);
    if (e138.y == 0.0f32) {
    return a_a;
    }
    let e142 = rgb_to_hsv(a_a);
    let e143 = e138.x;
    let e144 = e138.y;
    let e145 = e142.z;
    let e147 = hsv_to_rgb(Vec3::new(e143, e144, e145));
    let e148 = lerp3(a_a, e147, a_t);
    return e148;
    }
    18 => {
    let e149 = rgb_to_hsv(a_a);
    let e150 = e149.x;
    let e151 = e149.y;
    let e156 = rgb_to_hsv(a_b);
    let e159 = (((1.0f32 - a_t) * e149.z) + (a_t * e156.z));
    let e161 = hsv_to_rgb(Vec3::new(e150, e151, e159));
    return e161;
    }
    _ => {
    return a_a;
    }
 } }
 unreachable!()
}
#[inline]
pub fn clamp_either(a_x: f32, a_a: f32, a_b: f32) -> f32 {
 return rt::clamp(a_x, rt::min(a_a, a_b), rt::max(a_a, a_b));
}
#[inline]
pub fn n_clamp(a_x: f32, a_a: f32, a_b: f32, a_range: bool) -> f32 {
 if a_range {
 let e4 = clamp_either(a_x, a_a, a_b);
 return e4;
 }
 return rt::min(rt::max(a_x, a_a), a_b);
}
#[inline]
pub fn n_map_range(a_x: f32, a_a: f32, a_b: f32, a_lo: f32, a_hi: f32, a_steps: f32, a_mode: u32, a_clamp_it: bool) -> f32 {
 let mut v0_f: f32 = 0.0f32;
 let mut v1_: bool = false;
 if (a_a == a_b) {
 return 0.0f32;
 }
 if (a_mode == 0u32) {
 v0_f = ((a_x - a_a) / (a_b - a_a));
 } else {
 if (a_mode == 1u32) {
 v0_f = ((a_x - a_a) / (a_b - a_a));
 if (a_steps > 0.0f32) {
 let e23 = v0_f;
 v0_f = (rt::floor((e23 * (a_steps + 1.0f32))) / a_steps);
 } else {
 v0_f = 0.0f32;
 }
 } else {
 let e30 = rt::min(a_a, a_b);
 let e35 = rt::saturate(((a_x - e30) / (rt::max(a_a, a_b) - e30)));
 if (a_mode == 2u32) {
 v0_f = ((3.0f32 - (2.0f32 * e35)) * (e35 * e35));
 } else {
 v0_f = (((e35 * e35) * e35) * ((e35 * ((e35 * 6.0f32) - 15.0f32)) + 10.0f32));
 }
 if (a_a > a_b) {
 let e55 = v0_f;
 v0_f = (1.0f32 - e55);
 }
 }
 }
 let e58 = v0_f;
 let e61 = (a_lo + (e58 * (a_hi - a_lo)));
 if a_clamp_it {
 v1_ = (a_mode < 2u32);
 } else {
 v1_ = false;
 }
 let e67 = v1_;
 if e67 {
 let e68 = clamp_either(e61, a_lo, a_hi);
 return e68;
 }
 return e61;
}
#[inline]
pub fn n_vmap_range(a_x: Vec3, a_a: Vec3, a_b: Vec3, a_lo: Vec3, a_hi: Vec3, a_steps: Vec3, a_mode: u32, a_clamp_it: bool) -> Vec3 {
 let mut v0_f: Vec3 = Vec3::ZERO;
 let mut v1_: bool = false;
 let e10 = safe_div3((a_x - a_a), (a_b - a_a));
 v0_f = e10;
 if (a_mode == 1u32) {
 let e15 = v0_f.x;
 let e22 = safe_div(rt::floor((e15 * (a_steps.x + 1.0f32))), a_steps.x);
 let e27 = (if (a_steps.x > 0.0f32) { e22 } else { 0.0f32 });
 let e29 = v0_f.y;
 let e36 = safe_div(rt::floor((e29 * (a_steps.y + 1.0f32))), a_steps.y);
 let e41 = (if (a_steps.y > 0.0f32) { e36 } else { 0.0f32 });
 let e43 = v0_f.z;
 let e50 = safe_div(rt::floor((e43 * (a_steps.z + 1.0f32))), a_steps.z);
 let e55 = (if (a_steps.z > 0.0f32) { e50 } else { 0.0f32 });
 v0_f = Vec3::new(e27, e41, e55);
 } else {
 if (a_mode == 2u32) {
 let e59 = v0_f;
 v0_f = rt::saturate(e59);
 let e62 = v3(3.0f32);
 let e63 = v0_f;
 let e67 = v0_f;
 let e68 = v0_f;
 v0_f = ((e62 - (2.0f32 * e63)) * (e67 * e68));
 } else {
 if (a_mode == 3u32) {
 let e73 = v0_f;
 v0_f = rt::saturate(e73);
 let e75 = v0_f;
 let e76 = v0_f;
 let e78 = v0_f;
 let e80 = v0_f;
 let e81 = v0_f;
 let e85 = v3(15.0f32);
 let e89 = v3(10.0f32);
 v0_f = (((e75 * e76) * e78) * ((e80 * ((e81 * 6.0f32) - e85)) + e89));
 }
 }
 }
 let e92 = v0_f;
 let e95 = (a_lo + (e92 * (a_hi - a_lo)));
 if a_clamp_it {
 v1_ = (a_mode < 2u32);
 } else {
 v1_ = false;
 }
 let e101 = v1_;
 if e101 {
 return rt::clamp(e95, rt::min(a_lo, a_hi), rt::max(a_lo, a_hi));
 }
 return e95;
}
#[inline]
pub fn n_bright_contrast(a_c: Vec3, a_bright: f32, a_contrast: f32) -> Vec3 {
 let e9 = v3((a_bright - (a_contrast * 0.5f32)));
 let e12 = v3(0.0f32);
 return rt::max((((1.0f32 + a_contrast) * a_c) + e9), e12);
}
#[inline]
pub fn gamma1(a_x: f32, a_g: f32) -> f32 {
 if (a_x > 0.0f32) {
 return rt::pow(a_x, a_g);
 }
 return a_x;
}
#[inline]
pub fn n_gamma(a_c: Vec3, a_g: f32) -> Vec3 {
 if (a_g == 0.0f32) {
 let e5 = v3(1.0f32);
 return e5;
 }
 let e7 = gamma1(a_c.x, a_g);
 let e9 = gamma1(a_c.y, a_g);
 let e11 = gamma1(a_c.z, a_g);
 return Vec3::new(e7, e9, e11);
}
#[inline]
pub fn n_invert(a_f: f32, a_c: Vec3) -> Vec3 {
 let e3 = v3(1.0f32);
 return ((a_f * (e3 - a_c)) + ((1.0f32 - a_f) * a_c));
}
#[inline]
pub fn n_hue_sat(a_c0: Vec3, a_hue: f32, a_sat: f32, a_val: f32, a_f: f32) -> Vec3 {
 let mut v0_c: Vec3 = Vec3::ZERO;
 let e5 = rgb_to_hsv(a_c0);
 v0_c = e5;
 let e8 = v0_c.x;
 let e11 = ((e8 + a_hue) + 0.5f32);
 let e13 = (e11 - rt::floor(e11));
 let e15 = v0_c.y;
 let e17 = rt::saturate((e15 * a_sat));
 let e19 = v0_c.z;
 let e20 = (e19 * a_val);
 let e22 = hsv_to_rgb(Vec3::new(e13, e17, e20));
 v0_c = e22;
 let e23 = v0_c;
 let e30 = v3(0.0f32);
 return rt::max(((a_f * e23) + ((1.0f32 - a_f) * a_c0)), e30);
}
#[inline]
pub fn n_to_rgb(a_c: Vec3, a_mode: u32) -> Vec3 {
 if (a_mode == 1u32) {
 let e4 = hsv_to_rgb(a_c);
 return e4;
 }
 if (a_mode == 2u32) {
 let e7 = hsl_to_rgb(a_c);
 return e7;
 }
 return a_c;
}
#[inline]
pub fn n_from_rgb(a_c: Vec3, a_mode: u32) -> Vec3 {
 if (a_mode == 1u32) {
 let e4 = rgb_to_hsv(a_c);
 return e4;
 }
 if (a_mode == 2u32) {
 let e7 = rgb_to_hsl(a_c);
 return e7;
 }
 return a_c;
}
#[inline]
pub fn scene_rgb(a_c: Vec3) -> Vec3 {
 let e5 = (Vec3::new(1.0001591f32, (-2.3866038e-8f32), (-1.6853136e-8f32))).dot(a_c);
 let e10 = (Vec3::new((-2.58746e-9f32), 0.99997693f32, 1.4423839e-8f32)).dot(a_c);
 let e15 = (Vec3::new(9.662695e-9f32, (-1.1919434e-11f32), 0.99976003f32)).dot(a_c);
 let e18 = v3(0.0f32);
 return rt::max(Vec3::new(e5, e10, e15), e18);
}
#[inline]
pub fn blackbody_fit(a_t: f32) -> Vec3 {
 let mut v0_r: Vec3 = Vec3::ZERO;
 let mut v1_g: Vec3 = Vec3::ZERO;
 let mut v2_b: Vec4 = Vec4::ZERO;
 if (a_t >= 12000.0f32) {
 return Vec3::new(0.8262955f32, 0.994508f32, 1.5663077f32);
 }
 if (a_t < 800.0f32) {
 return Vec3::new(5.4132943f32, (-0.2031939f32), (-0.08225352f32));
 }
 if (a_t >= 6365.0f32) {
 v0_r = Vec3::new(3787.1746f32, 9.359078e-6f32, 0.39907587f32);
 v1_g = Vec3::new((-500.79956f32), (-4.59832e-6f32), 1.0909877f32);
 v2_b = Vec4::new(6.726503e-13f32, (-2.730788e-8f32), 0.00042409825f32, (-0.75233567f32));
 } else {
 if (a_t >= 3315.0f32) {
 v0_r = Vec3::new(4595.092f32, 2.8749564e-5f32, 0.15034503f32);
 v1_g = Vec3::new((-1175.5482f32), (-2.1637805e-5f32), 1.3040802f32);
 v2_b = Vec4::new((-1.6199795e-13f32), (-1.64216e-8f32), 0.00038621627f32, (-0.7380774f32));
 } else {
 if (a_t >= 1902.0f32) {
 v0_r = Vec3::new(4670.2803f32, 2.912582e-5f32, 0.12670344f32);
 v1_g = Vec3::new((-1425.2933f32), (-4.0115043e-5f32), 1.4397278f32);
 v2_b = Vec4::new((-1.9707574e-11f32), 1.7535935e-7f32, (-0.00025054283f32), (-0.022278327f32));
 } else {
 if (a_t >= 1449.0f32) {
 v0_r = Vec3::new(4094.6174f32, (-0.00012744658f32), 0.7257316f32);
 v1_g = Vec3::new((-1265.7131f32), 4.873409e-6f32, 1.270545f32);
 v2_b = Vec4::new((-3.6146086e-11f32), 2.8482202e-7f32, (-0.0004932113f32), 0.15672344f32);
 } else {
 if (a_t >= 1167.0f32) {
 v0_r = Vec3::new(3341.432f32, (-0.0004865512f32), 1.7648677f32);
 v1_g = Vec3::new((-1023.6398f32), 0.00012022347f32, 0.9366623f32);
 v2_b = Vec4::new((-1.40949735e-11f32), 1.8987897e-7f32, (-0.00035663284f32), 0.09107678f32);
 } else {
 if (a_t >= 965.0f32) {
 v0_r = Vec3::new(2488.4546f32, (-0.0011133091f32), 3.2262154f32);
 v1_g = Vec3::new((-755.99426f32), 0.0003167301f32, 0.47830614f32);
 v2_b = Vec4::new(2.4043037e-11f32, 5.5502106e-8f32, (-0.00019850371f32), 0.028931286f32);
 } else {
 v0_r = Vec3::new(1619.191f32, (-0.0020501092f32), 5.029958f32);
 v1_g = Vec3::new((-488.99976f32), 0.00060433074f32, (-0.07558075f32));
 v2_b = Vec4::new(5.9694534e-11f32, (-4.857429e-8f32), (-9.706223e-5f32), (-0.0040793614f32));
 }
 }
 }
 }
 }
 }
 let e120 = v0_r.x;
 let e123 = v0_r.y;
 let e127 = v0_r.z;
 let e128 = (((e120 / a_t) + (e123 * a_t)) + e127);
 let e130 = v1_g.x;
 let e133 = v1_g.y;
 let e137 = v1_g.z;
 let e138 = (((e130 / a_t) + (e133 * a_t)) + e137);
 let e140 = v2_b.x;
 let e143 = v2_b.y;
 let e147 = v2_b.z;
 let e151 = v2_b.w;
 let e152 = ((((((e140 * a_t) + e143) * a_t) + e147) * a_t) + e151);
 return Vec3::new(e128, e138, e152);
}
#[inline]
pub fn n_blackbody(a_t: f32) -> Vec3 {
 let e1 = blackbody_fit(a_t);
 let e2 = scene_rgb(e1);
 return e2;
}
#[inline]
pub fn n_blackbody_plain(a_t: f32) -> Vec3 {
 let e1 = blackbody_fit(a_t);
 let e3 = v3(0.0f32);
 return rt::max(e1, e3);
}
#[inline]
pub fn xyz_to_rec709(a_c: Vec3) -> Vec3 {
 let e5 = (Vec3::new(3.24097f32, (-1.5373832f32), (-0.49861076f32))).dot(a_c);
 let e10 = (Vec3::new((-0.96924365f32), 1.8759675f32, 0.04155506f32)).dot(a_c);
 let e15 = (Vec3::new(0.05563008f32, (-0.20397696f32), 1.0569715f32)).dot(a_c);
 return Vec3::new(e5, e10, e15);
}
#[inline]
pub fn n_wavelength(a_nm: f32) -> Vec3 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let e4 = ((a_nm - 380.0f32) * 0.2f32);
 let e5 = ((e4) as i32);
 if (!(e5 < 0i32)) {
 v0_ = (e5 >= 80i32);
 } else {
 v0_ = true;
 }
 let e14 = v0_;
 if (!e14) {
 v1_ = (!(e4 > (-1.0f32)));
 } else {
 v1_ = true;
 }
 let e22 = v1_;
 if e22 {
 let e24 = v3(0.0f32);
 return e24;
 }
 let e29 = (T_CIE).wrapping_add((((e5) as u32)).wrapping_mul(3u32));
 let e32 = crate::tables::data(e29);
 let e35 = crate::tables::data((e29).wrapping_add(1u32));
 let e38 = crate::tables::data((e29).wrapping_add(2u32));
 let e42 = crate::tables::data((e29).wrapping_add(3u32));
 let e45 = crate::tables::data((e29).wrapping_add(4u32));
 let e48 = crate::tables::data((e29).wrapping_add(5u32));
 let e50 = lerp3(Vec3::new(e32, e35, e38), Vec3::new(e42, e45, e48), (e4 - ((e5) as f32)));
 let e51 = xyz_to_rec709(e50);
 let e55 = v3(0.0f32);
 return rt::max((e51 * 0.3968254f32), e55);
}
#[inline]
pub fn ramp1(ctx: &[f32], a_base: u32, a_size: u32, a_stride: u32, a_x: f32, a_interpolate: bool, a_extrapolate: bool) -> f32 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 let e7 = (a_size).wrapping_sub(1u32);
 if a_extrapolate {
 v0_ = (a_x < 0.0f32);
 } else {
 v0_ = false;
 }
 let e13 = v0_;
 if e13 {
 let e14 = rt::ramp(ctx, a_base);
 let e16 = rt::ramp(ctx, (a_base).wrapping_add(a_stride));
 return (e14 + (((e14 - e16) * (-a_x)) * ((e7) as f32)));
 }
 if a_extrapolate {
 v1_ = (a_x > 1.0f32);
 } else {
 v1_ = false;
 }
 let e28 = v1_;
 if e28 {
 let e31 = rt::ramp(ctx, (a_base).wrapping_add((e7).wrapping_mul(a_stride)));
 let e36 = rt::ramp(ctx, (a_base).wrapping_add(((e7).wrapping_sub(1u32)).wrapping_mul(a_stride)));
 return (e31 + (((e31 - e36) * (a_x - 1.0f32)) * ((e7) as f32)));
 }
 let e46 = (rt::saturate(a_x) * ((e7) as f32));
 let e48 = rt::min(((e46) as u32), e7);
 let e50 = (e46 - ((e48) as f32));
 let e53 = rt::ramp(ctx, (a_base).wrapping_add((e48).wrapping_mul(a_stride)));
 if a_interpolate {
 v2_ = (e50 > 0.0f32);
 } else {
 v2_ = false;
 }
 let e59 = v2_;
 if e59 {
 let e67 = rt::ramp(ctx, (a_base).wrapping_add(((e48).wrapping_add(1u32)).wrapping_mul(a_stride)));
 return (((1.0f32 - e50) * e53) + (e50 * e67));
 }
 return e53;
}
#[inline]
pub fn n_color_ramp(ctx: &[f32], a_x: f32, a_base: u32, a_size: u32, a_interpolate: bool) -> Vec4 {
 let e6 = ramp1(ctx, a_base, a_size, 4u32, a_x, a_interpolate, false);
 let e11 = ramp1(ctx, (a_base).wrapping_add(1u32), a_size, 4u32, a_x, a_interpolate, false);
 let e16 = ramp1(ctx, (a_base).wrapping_add(2u32), a_size, 4u32, a_x, a_interpolate, false);
 let e21 = ramp1(ctx, (a_base).wrapping_add(3u32), a_size, 4u32, a_x, a_interpolate, false);
 return Vec4::new(e6, e11, e16, e21);
}
#[inline]
pub fn n_curves(ctx: &[f32], a_f: f32, a_c: Vec3, a_lo: f32, a_hi: f32, a_base: u32, a_size: u32, a_extrapolate: bool) -> Vec3 {
 let e7 = v3(a_lo);
 let e11 = ((a_c - e7) / Vec3::splat((a_hi - a_lo)));
 let e18 = ramp1(ctx, a_base, a_size, 4u32, e11.x, true, a_extrapolate);
 let e24 = ramp1(ctx, (a_base).wrapping_add(1u32), a_size, 4u32, e11.y, true, a_extrapolate);
 let e30 = ramp1(ctx, (a_base).wrapping_add(2u32), a_size, 4u32, e11.z, true, a_extrapolate);
 return (((1.0f32 - a_f) * a_c) + (a_f * Vec3::new(e18, e24, e30)));
}
#[inline]
pub fn ies_cubic(a_a: f32, a_b: f32, a_c: f32, a_d: f32, a_t: f32) -> f32 {
 return (((0.5f32 * ((((((a_d + (3.0f32 * (a_b - a_c))) - a_a) * a_t) + ((((2.0f32 * a_a) - (5.0f32 * a_b)) + (4.0f32 * a_c)) - a_d)) * a_t) + (a_c - a_a))) * a_t) + a_b);
}
#[inline]
pub fn ies_down(ctx: &[f32], a_at: u32, a_i: u32, a_n: u32, a_t: f32, a_low: bool) -> f32 {
 let mut v0_a: f32 = 0.0f32;
 let mut v1_d: f32 = 0.0f32;
 let e6 = rt::ramp(ctx, (a_at).wrapping_add(a_i));
 let e10 = rt::ramp(ctx, ((a_at).wrapping_add(a_i)).wrapping_add(1u32));
 v0_a = e6;
 v1_d = e10;
 if (a_i > 0u32) {
 let e18 = rt::ramp(ctx, ((a_at).wrapping_add(a_i)).wrapping_sub(1u32));
 v0_a = e18;
 } else {
 if a_low {
 v0_a = e10;
 }
 }
 if ((a_i).wrapping_add(2u32) < a_n) {
 let e25 = rt::ramp(ctx, ((a_at).wrapping_add(a_i)).wrapping_add(2u32));
 v1_d = e25;
 }
 let e26 = v0_a;
 let e27 = v1_d;
 let e28 = ies_cubic(e26, e6, e10, e27, a_t);
 return e28;
}
#[inline]
pub fn n_ies(ctx: &[f32], a_p: Vec3, a_strength: f32, a_base: u32) -> f32 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 let mut v3_i: u32 = 0u32;
 let mut v4_top: u32 = 0u32;
 let mut v5_k: u32 = 0u32;
 let mut v6_j: u32 = 0u32;
 let mut v7_k: u32 = 0u32;
 let mut v8_a: f32 = 0.0f32;
 let mut v9_d: f32 = 0.0f32;
 let e3 = rt::length(a_p);
 if (!(e3 > 0.0f32)) {
 return 0.0f32;
 }
 let e14 = rt::acos(rt::clamp(((-a_p.z) / e3), (-1.0f32), 1.0f32));
 let e19 = (rt::atan2(a_p.x, a_p.y) + 3.1415927f32);
 let e20 = rt::ramp(ctx, a_base);
 let e21 = ((e20) as u32);
 let e24 = rt::ramp(ctx, (a_base).wrapping_add(1u32));
 let e25 = ((e24) as u32);
 let e27 = (a_base).wrapping_add(2u32);
 let e28 = (e27).wrapping_add(e21);
 let e29 = rt::ramp(ctx, e28);
 if (!(e14 < e29)) {
 let e37 = rt::ramp(ctx, ((e28).wrapping_add(e25)).wrapping_sub(1u32));
 v0_ = (e14 >= e37);
 } else {
 v0_ = true;
 }
 let e40 = v0_;
 if (!e40) {
 let e44 = rt::ramp(ctx, e27);
 v1_ = (e19 < e44);
 } else {
 v1_ = true;
 }
 let e47 = v1_;
 if (!e47) {
 let e54 = rt::ramp(ctx, ((e27).wrapping_add(e21)).wrapping_sub(1u32));
 v2_ = (e19 >= e54);
 } else {
 v2_ = true;
 }
 let e57 = v2_;
 if e57 {
 return 0.0f32;
 }
 v4_top = (e21).wrapping_sub(1u32);
 'l1: loop { 'c1: {
   let e66 = v5_k;
   if (e66 < 32u32) {
   } else {
   break 'l1;
   }
   let e69 = v4_top;
   let e70 = v3_i;
   if ((e69).wrapping_sub(e70) <= 1u32) {
   break 'l1;
   }
   let e74 = v3_i;
   let e75 = v4_top;
   let e78 = rt::idiv((e74).wrapping_add(e75), 2u32);
   let e80 = rt::ramp(ctx, (e27).wrapping_add(e78));
   if (e80 < e19) {
   v3_i = e78;
   } else {
   v4_top = e78;
   }
 }
   let e83 = v5_k;
   v5_k = (e83).wrapping_add(1u32);
 }
 v4_top = (e25).wrapping_sub(1u32);
 'l2: loop { 'c2: {
   let e91 = v7_k;
   if (e91 < 32u32) {
   } else {
   break 'l2;
   }
   let e94 = v4_top;
   let e95 = v6_j;
   if ((e94).wrapping_sub(e95) <= 1u32) {
   break 'l2;
   }
   let e99 = v6_j;
   let e100 = v4_top;
   let e103 = rt::idiv((e99).wrapping_add(e100), 2u32);
   let e105 = rt::ramp(ctx, (e28).wrapping_add(e103));
   if (e105 < e14) {
   v6_j = e103;
   } else {
   v4_top = e103;
   }
 }
   let e108 = v7_k;
   v7_k = (e108).wrapping_add(1u32);
 }
 let e110 = v3_i;
 let e112 = rt::ramp(ctx, (e27).wrapping_add(e110));
 let e114 = v3_i;
 let e118 = rt::ramp(ctx, ((e27).wrapping_add(e114)).wrapping_add(1u32));
 let e119 = v3_i;
 let e121 = rt::ramp(ctx, (e27).wrapping_add(e119));
 let e124 = v6_j;
 let e126 = rt::ramp(ctx, (e28).wrapping_add(e124));
 let e128 = v6_j;
 let e132 = rt::ramp(ctx, ((e28).wrapping_add(e128)).wrapping_add(1u32));
 let e133 = v6_j;
 let e135 = rt::ramp(ctx, (e28).wrapping_add(e133));
 let e137 = ((e14 - e126) / (e132 - e135));
 let e138 = (e28).wrapping_add(e25);
 let e140 = (e29 < 1e-7f32);
 let e141 = v3_i;
 let e144 = v6_j;
 let e145 = ies_down(ctx, (e138).wrapping_add((e141).wrapping_mul(e25)), e144, e25, e137, e140);
 let e146 = v3_i;
 let e151 = v6_j;
 let e152 = ies_down(ctx, (e138).wrapping_add(((e146).wrapping_add(1u32)).wrapping_mul(e25)), e151, e25, e137, e140);
 v8_a = e145;
 v9_d = e145;
 let e155 = v3_i;
 if (e155 > 0u32) {
 let e158 = v3_i;
 let e163 = v6_j;
 let e164 = ies_down(ctx, (e138).wrapping_add(((e158).wrapping_sub(1u32)).wrapping_mul(e25)), e163, e25, e137, e140);
 v8_a = e164;
 }
 let e165 = v3_i;
 if ((e165).wrapping_add(2u32) < e21) {
 let e169 = v3_i;
 let e174 = v6_j;
 let e175 = ies_down(ctx, (e138).wrapping_add(((e169).wrapping_add(2u32)).wrapping_mul(e25)), e174, e25, e137, e140);
 v9_d = e175;
 }
 let e176 = v8_a;
 let e177 = v9_d;
 let e178 = ies_cubic(e176, e145, e152, e177, ((e19 - e112) / (e118 - e121)));
 return (a_strength * rt::max(e178, 0.0f32));
}
#[inline]
pub fn n_float_curve(ctx: &[f32], a_f: f32, a_x: f32, a_lo: f32, a_hi: f32, a_base: u32, a_size: u32, a_extrapolate: bool) -> f32 {
 let e15 = ramp1(ctx, a_base, a_size, 1u32, ((a_x - a_lo) / (a_hi - a_lo)), true, a_extrapolate);
 return (((1.0f32 - a_f) * a_x) + (a_f * e15));
}
#[inline]
pub fn n_mapping(a_v: Vec3, a_loc: Vec3, a_euler: Vec3, a_scale: Vec3, a_kind: u32) -> Vec3 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 if (a_kind != 1u32) {
 v0_ = (a_euler.x == 0.0f32);
 } else {
 v0_ = false;
 }
 let e13 = v0_;
 if e13 {
 v1_ = (a_euler.y == 0.0f32);
 } else {
 v1_ = false;
 }
 let e20 = v1_;
 if e20 {
 v2_ = (a_euler.z == 0.0f32);
 } else {
 v2_ = false;
 }
 let e27 = v2_;
 if e27 {
 v3_ = (a_kind != 3u32);
 } else {
 v3_ = false;
 }
 let e33 = v3_;
 if e33 {
 if (a_kind == 0u32) {
 return ((a_v * a_scale) + a_loc);
 }
 return (a_v * a_scale);
 }
 let e39 = euler_matrix(a_euler);
 's1: { match a_kind {
    0 => {
    return ((e39 * (a_v * a_scale)) + a_loc);
    }
    1 => {
    let e46 = safe_div3(((e39).transpose() * (a_v - a_loc)), a_scale);
    return e46;
    }
    2 => {
    return (e39 * (a_v * a_scale));
    }
    _ => {
    let e49 = safe_div3(a_v, a_scale);
    let e51 = safe_normalize((e39 * e49));
    return e51;
    }
 } }
 unreachable!()
}
#[inline]
pub fn n_rotate_euler(a_v: Vec3, a_center: Vec3, a_euler: Vec3, a_inv: bool) -> Vec3 {
 let e4 = euler_matrix(a_euler);
 if a_inv {
 return (((e4).transpose() * (a_v - a_center)) + a_center);
 }
 return ((e4 * (a_v - a_center)) + a_center);
}
#[inline]
pub fn n_rotate_axis(a_v: Vec3, a_center: Vec3, a_axis: Vec3, a_angle: f32, a_inv: bool) -> Vec3 {
 let e6 = rt::sqrt((a_axis).dot(a_axis));
 if (e6 == 0.0f32) {
 return a_v;
 }
 let e14 = rotate_axis((a_v - a_center), (a_axis / Vec3::splat(e6)), (if a_inv { (-a_angle) } else { a_angle }));
 return (e14 + a_center);
}
#[inline]
pub fn n_transform_point(a_p: Vec3, a_r0: Vec4, a_r1: Vec4, a_r2: Vec4) -> Vec3 {
 let e5 = Vec4::new((a_p).x, (a_p).y, (a_p).z, 1.0f32);
 let e6 = (a_r0).dot(e5);
 let e7 = (a_r1).dot(e5);
 let e8 = (a_r2).dot(e5);
 return Vec3::new(e6, e7, e8);
}
#[inline]
pub fn n_transform_dir(a_p: Vec3, a_r0: Vec4, a_r1: Vec4, a_r2: Vec4) -> Vec3 {
 let e5 = (Vec3::new(a_r0.x, a_r0.y, a_r0.z)).dot(a_p);
 let e7 = (Vec3::new(a_r1.x, a_r1.y, a_r1.z)).dot(a_p);
 let e9 = (Vec3::new(a_r2.x, a_r2.y, a_r2.z)).dot(a_p);
 return Vec3::new(e5, e7, e9);
}
#[inline]
pub fn n_transform_normal(a_n: Vec3, a_r0: Vec4, a_r1: Vec4, a_r2: Vec4) -> Vec3 {
 let e15 = unit((((Vec3::new(a_r0.x, a_r0.y, a_r0.z) * a_n.x) + (Vec3::new(a_r1.x, a_r1.y, a_r1.z) * a_n.y)) + (Vec3::new(a_r2.x, a_r2.y, a_r2.z) * a_n.z)));
 return e15;
}
#[inline]
pub fn n_window(a_p: Vec3, a_r0: Vec4, a_r1: Vec4, a_r3: Vec4) -> Vec3 {
 let e5 = Vec4::new((a_p).x, (a_p).y, (a_p).z, 1.0f32);
 let e6 = (a_r3).dot(e5);
 let e8 = safe_div((a_r0).dot(e5), e6);
 let e10 = safe_div((a_r1).dot(e5), e6);
 return Vec3::new(e8, e10, 0.0f32);
}
#[inline]
pub fn n_reflection(a_incoming: Vec3, a_n: Vec3) -> Vec3 {
 return ((a_n * (2.0f32 * (a_incoming).dot(a_n))) - a_incoming);
}
#[inline]
pub fn n_flag(a_flags: f32, a_bit: u32) -> f32 {
 return (if ((((a_flags) as u32) & a_bit) != 0u32) { 1.0f32 } else { 0.0f32 });
}
#[inline]
pub fn n_negate_back(a_n: Vec3, a_flags: f32) -> Vec3 {
 return (if ((((a_flags) as u32) & 256u32) != 0u32) { (-a_n) } else { a_n });
}
#[inline]
pub fn fresnel_cos(a_c0: f32, a_eta: f32) -> f32 {
 let mut v0_g: f32 = 0.0f32;
 let e2 = rt::abs(a_c0);
 v0_g = (((a_eta * a_eta) - 1.0f32) + (e2 * e2));
 let e9 = v0_g;
 if (e9 <= 0.0f32) {
 return 1.0f32;
 }
 let e13 = v0_g;
 v0_g = rt::sqrt(e13);
 let e15 = v0_g;
 let e17 = v0_g;
 let e19 = ((e15 - e2) / (e17 + e2));
 let e20 = v0_g;
 let e25 = v0_g;
 let e30 = (((e2 * (e20 + e2)) - 1.0f32) / ((e2 * (e25 - e2)) + 1.0f32));
 return (((0.5f32 * e19) * e19) * (1.0f32 + (e30 * e30)));
}
#[inline]
pub fn n_fresnel(a_ior: f32, a_n: Vec3, a_incoming: Vec3, a_flags: f32) -> f32 {
 let e5 = rt::max(a_ior, 1e-5f32);
 let e15 = fresnel_cos((a_incoming).dot(a_n), (if ((((a_flags) as u32) & 256u32) != 0u32) { (1.0f32 / e5) } else { e5 }));
 return e15;
}
#[inline]
pub fn n_layer_fresnel(a_blend: f32, a_n: Vec3, a_incoming: Vec3, a_flags: f32) -> f32 {
 let e7 = rt::max((1.0f32 - a_blend), 1e-5f32);
 let e17 = fresnel_cos((a_incoming).dot(a_n), (if ((((a_flags) as u32) & 256u32) != 0u32) { e7 } else { (1.0f32 / e7) }));
 return e17;
}
#[inline]
pub fn n_layer_facing(a_blend: f32, a_n: Vec3, a_incoming: Vec3) -> f32 {
 let mut v0_f: f32 = 0.0f32;
 v0_f = rt::abs((a_incoming).dot(a_n));
 if (a_blend != 0.5f32) {
 let e10 = rt::clamp(a_blend, 0.0f32, 0.99999f32);
 let e11 = v0_f;
 let e21 = safe_pow(e11, (if (e10 < 0.5f32) { (2.0f32 * e10) } else { (0.5f32 / (1.0f32 - e10)) }));
 v0_f = e21;
 }
 let e22 = v0_f;
 return (1.0f32 - e22);
}
#[inline]
pub fn n_radial_tangent(a_g: Vec3, a_axis: u32) -> Vec3 {
 if (a_axis == 0u32) {
 let e6 = (0.5f32 - a_g.z);
 let e9 = (a_g.y - 0.5f32);
 return Vec3::new(0.0f32, e6, e9);
 }
 if (a_axis == 1u32) {
 let e16 = (0.5f32 - a_g.z);
 let e19 = (a_g.x - 0.5f32);
 return Vec3::new(e16, 0.0f32, e19);
 }
 let e24 = (0.5f32 - a_g.y);
 let e27 = (a_g.x - 0.5f32);
 return Vec3::new(e24, e27, 0.0f32);
}
#[inline]
pub fn n_orthogonal_tangent(a_n: Vec3, a_t: Vec3) -> Vec3 {
 let e3 = unit((a_t).cross(a_n));
 return (a_n).cross(e3);
}
#[inline]
pub fn n_normal_map_tangent(a_c0: Vec3, a_strength: f32, a_tangent: Vec4, a_object_normal: Vec3, a_invert_green: bool) -> Vec4 {
 let mut v0_c: Vec3 = Vec3::ZERO;
 if (a_tangent.w == 0.0f32) {
 return Vec4::splat(0.0f32);
 }
 let e10 = safe_normalize(a_object_normal);
 let e12 = v3(0.5f32);
 v0_c = (2.0f32 * (a_c0 - e12));
 if a_invert_green {
 let e19 = v0_c.y;
 v0_c.y = (-e19);
 }
 let e22 = v0_c.x;
 let e23 = (e22 * a_strength);
 let e25 = v0_c.y;
 let e26 = (e25 * a_strength);
 let e28 = v0_c.z;
 let e31 = rt::mix(1.0f32, e28, rt::saturate(a_strength));
 v0_c = Vec3::new(e23, e26, e31);
 let e35 = v0_c.x;
 let e42 = v0_c.y;
 let e46 = v0_c.z;
 let e49 = safe_normalize((((Vec3::new(a_tangent.x, a_tangent.y, a_tangent.z) * e35) + ((a_tangent.w * (e10).cross(Vec3::new(a_tangent.x, a_tangent.y, a_tangent.z))) * e42)) + (e10 * e46)));
 return Vec4::new((e49).x, (e49).y, (e49).z, 1.0f32);
}
#[inline]
pub fn n_or_normal(a_v: Vec3, a_ok: f32, a_n: Vec3) -> Vec3 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 if (!(a_ok == 0.0f32)) {
 let e8 = is_zero3(a_v);
 v0_ = e8;
 } else {
 v0_ = true;
 }
 let e10 = v0_;
 if (!e10) {
 v1_ = (!((a_v).dot(a_v) < 1e30f32));
 } else {
 v1_ = true;
 }
 let e19 = v1_;
 if e19 {
 return a_n;
 }
 return a_v;
}
#[inline]
pub fn n_normal_map_vector(a_c: Vec3, a_blender: bool) -> Vec3 {
 let e3 = v3(0.5f32);
 let e6 = (2.0f32 * (a_c - e3));
 if a_blender {
 let e7 = e6.x;
 let e9 = (-e6.y);
 let e11 = (-e6.z);
 return Vec3::new(e7, e9, e11);
 }
 return e6;
}
#[inline]
pub fn n_normal_strength(a_v: Vec3, a_n: Vec3, a_strength: f32) -> Vec3 {
 if (a_strength == 1.0f32) {
 return a_v;
 }
 let e10 = safe_normalize((a_n + ((a_v - a_n) * rt::max(a_strength, 0.0f32))));
 return e10;
}
#[inline]
pub fn n_bump(a_n: Vec3, a_dx: Vec3, a_dy: Vec3, a_h: f32, a_hx: f32, a_hy: f32, a_strength0: f32, a_distance: f32, a_filter_width: f32, a_inv: bool) -> Vec3 {
 let e10 = (a_dy).cross(a_n);
 let e12 = (a_dx).dot(e10);
 let e21 = rt::max(a_strength0, 0.0f32);
 let e25 = sign1(e12);
 let e29 = safe_normalize((((a_filter_width * rt::abs(e12)) * a_n) - (((if a_inv { (-a_distance) } else { a_distance }) * e25) * (((a_hx - a_h) * e10) + ((a_hy - a_h) * (a_n).cross(a_dx))))));
 let e30 = is_zero3(e29);
 if e30 {
 return a_n;
 }
 let e36 = unit(((e21 * e29) + ((1.0f32 - e21) * a_n)));
 return e36;
}
#[inline]
pub fn n_light_falloff(a_strength0: f32, a_smoothing: f32, a_t: f32, a_kind: u32) -> f32 {
 let mut v0_s: f32 = 0.0f32;
 if (a_t >= 3.4e38f32) {
 return a_strength0;
 }
 v0_s = a_strength0;
 if (a_kind == 1u32) {
 let e9 = v0_s;
 v0_s = (e9 * a_t);
 } else {
 if (a_kind == 2u32) {
 let e13 = v0_s;
 v0_s = (e13 * (a_t * a_t));
 }
 }
 if (a_smoothing > 0.0f32) {
 let e18 = v0_s;
 v0_s = (e18 * ((a_t * a_t) / (a_smoothing + (a_t * a_t))));
 }
 let e24 = v0_s;
 return e24;
}
#[inline]
pub fn n_or_vector(a_a: Vec4, a_fallback: Vec3) -> Vec3 {
 if (a_a.w == 0.0f32) {
 return a_fallback;
 }
 return Vec3::new(a_a.x, a_a.y, a_a.z);
}
#[inline]
pub fn xen_shift_uv(a_du: Vec3, a_dv: Vec3, a_d: Vec3) -> Vec2 {
 let e3 = (a_du).dot(a_du);
 let e4 = (a_du).dot(a_dv);
 let e5 = (a_dv).dot(a_dv);
 let e8 = ((e3 * e5) - (e4 * e4));
 if (e8 == 0.0f32) {
 return Vec2::splat(0.0f32);
 }
 let e13 = (a_d).dot(a_du);
 let e14 = (a_d).dot(a_dv);
 let e17 = ((e5 * e13) - (e4 * e14));
 let e20 = ((e3 * e14) - (e4 * e13));
 return (Vec2::new(e17, e20) / Vec2::splat(e8));
}
#[inline]
pub fn perez(ctx: &[f32], a_base: u32, a_theta: f32, a_gamma: f32) -> f32 {
 let e3 = rt::cos(a_gamma);
 let e4 = rt::ramp(ctx, a_base);
 let e7 = rt::ramp(ctx, (a_base).wrapping_add(1u32));
 let e16 = rt::ramp(ctx, (a_base).wrapping_add(2u32));
 let e19 = rt::ramp(ctx, (a_base).wrapping_add(3u32));
 let e27 = rt::ramp(ctx, (a_base).wrapping_add(4u32));
 return ((1.0f32 + (e4 * rt::exp((e7 / rt::cos(a_theta))))) * ((1.0f32 + (e16 * rt::exp((e19 * a_gamma)))) + ((e27 * e3) * e3)));
}
#[inline]
pub fn sky_dir(a_v: Vec3) -> Vec2 {
 let mut v0_p: f32 = 0.0f32;
 let mut v1_: bool = false;
 if (!(a_v.x != 0.0f32)) {
 v1_ = (a_v.y != 0.0f32);
 } else {
 v1_ = true;
 }
 let e13 = v1_;
 if e13 {
 v0_p = rt::atan2(a_v.x, a_v.y);
 }
 let e21 = rt::acos(rt::clamp(a_v.z, (-1.0f32), 1.0f32));
 let e22 = v0_p;
 return Vec2::new(e21, e22);
}
#[inline]
pub fn n_sky_preetham(ctx: &[f32], a_v: Vec3, a_base: u32) -> Vec3 {
 let e2 = sky_dir(a_v);
 let e5 = rt::ramp(ctx, (a_base).wrapping_add(18u32));
 let e8 = rt::ramp(ctx, (a_base).wrapping_add(19u32));
 let e9 = Vec2::new(e5, e8);
 let e29 = rt::acos(rt::clamp((((rt::sin(e2.x) * rt::sin(e9.x)) * rt::cos((e9.y - e2.y))) + (rt::cos(e2.x) * rt::cos(e9.x))), (-1.0f32), 1.0f32));
 let e32 = rt::min(e2.x, 1.5697963f32);
 let e35 = rt::ramp(ctx, (a_base).wrapping_add(15u32));
 let e36 = perez(ctx, a_base, e32, e29);
 let e37 = (e35 * e36);
 let e40 = rt::ramp(ctx, (a_base).wrapping_add(16u32));
 let e43 = perez(ctx, (a_base).wrapping_add(5u32), e32, e29);
 let e44 = (e40 * e43);
 let e47 = rt::ramp(ctx, (a_base).wrapping_add(17u32));
 let e50 = perez(ctx, (a_base).wrapping_add(10u32), e32, e29);
 let e51 = (e47 * e50);
 if (e51 == 0.0f32) {
 let e55 = v3(0.0f32);
 return e55;
 }
 let e57 = ((e44 / e51) * e37);
 let e62 = ((((1.0f32 - e44) - e51) / e51) * e37);
 let e64 = xyz_to_rec709(Vec3::new(e57, e37, e62));
 let e66 = v3(0.0f32);
 return rt::max(e64, e66);
}
#[inline]
pub fn sky_texel(ctx: &[f32], a_base: u32, a_x: u32, a_y: u32, a_w: u32) -> Vec3 {
 let e8 = (a_base).wrapping_add((3u32).wrapping_mul(((a_y).wrapping_mul(a_w)).wrapping_add(a_x)));
 let e9 = rt::ramp(ctx, e8);
 let e12 = rt::ramp(ctx, (e8).wrapping_add(1u32));
 let e15 = rt::ramp(ctx, (e8).wrapping_add(2u32));
 return Vec3::new(e9, e12, e15);
}
#[inline]
pub fn n_sky_nishita(ctx: &[f32], a_v: Vec3, a_base: u32, a_w: u32, a_h: u32) -> Vec3 {
 let mut v0_c: Vec3 = Vec3::ZERO;
 let mut v1_: bool = false;
 let e4 = sky_dir(a_v);
 let e7 = (1.5707964f32 - e4.x);
 let e8 = rt::ramp(ctx, a_base);
 let e11 = rt::ramp(ctx, (a_base).wrapping_add(1u32));
 let e14 = rt::ramp(ctx, (a_base).wrapping_add(2u32));
 let e16 = v3(0.0f32);
 v0_c = e16;
 if (e14 >= 0.0f32) {
 let e24 = rt::ramp(ctx, (a_base).wrapping_add(4u32));
 v1_ = (e7 > e24);
 } else {
 v1_ = false;
 }
 let e27 = v1_;
 if e27 {
 let e31 = ((-rt::cos(e8)) * rt::sin(e11));
 let e34 = (rt::cos(e8) * rt::cos(e11));
 let e35 = rt::sin(e8);
 let e36 = Vec3::new(e31, e34, e35);
 let e37 = (a_v - e36);
 let e38 = (a_v + e36);
 let e45 = (2.0f32 * rt::atan2(rt::sqrt((e37).dot(e37)), rt::sqrt((e38).dot(e38))));
 if (e45 < (0.5f32 * e14)) {
 let e52 = (((e7 - e8) / e14) + 0.5f32);
 let e55 = (e45 / (0.5f32 * e14));
 let e58 = rt::ramp(ctx, (a_base).wrapping_add(5u32));
 let e61 = rt::ramp(ctx, (a_base).wrapping_add(6u32));
 let e64 = rt::ramp(ctx, (a_base).wrapping_add(7u32));
 let e68 = rt::ramp(ctx, (a_base).wrapping_add(8u32));
 let e71 = rt::ramp(ctx, (a_base).wrapping_add(9u32));
 let e74 = rt::ramp(ctx, (a_base).wrapping_add(10u32));
 let e83 = rt::ramp(ctx, (a_base).wrapping_add(3u32));
 v0_c = ((((Vec3::new(e58, e61, e64) * (1.0f32 - e52)) + (Vec3::new(e68, e71, e74) * e52)) * e83) * (1.0f32 - (0.6f32 * (1.0f32 - rt::sqrt(rt::max((1.0f32 - (e55 * e55)), 0.0f32))))));
 }
 }
 let e103 = (((e4.y - PI) + e11) / TAU);
 let e109 = (((e103 - rt::floor(e103)) * ((a_w) as f32)) - 0.5f32);
 let e134 = rt::clamp((((((rt::sqrt(((rt::abs(e7) * 2.0f32) / PI)) * (if (e7 < 0.0f32) { (-1.0f32) } else { 1.0f32 })) * 0.5f32) + 0.5f32) * ((a_h) as f32)) - 0.5f32), 0.0f32, (((a_h) as f32) - 1.0f32));
 let e136 = ((rt::floor(e109)) as i32);
 let e137 = ((e134) as u32);
 let e139 = (e109 - ((e136) as f32));
 let e141 = (e134 - ((e137) as f32));
 let e146 = ((rt::imod((e136).wrapping_add(((a_w) as i32)), ((a_w) as i32))) as u32);
 let e151 = ((rt::imod((e136).wrapping_add(1i32), ((a_w) as i32))) as u32);
 let e156 = rt::min((e137).wrapping_add(1u32), (a_h).wrapping_sub(1u32));
 let e158 = (a_base).wrapping_add(12u32);
 let e159 = v0_c;
 let e160 = sky_texel(ctx, e158, e146, e137, a_w);
 let e164 = sky_texel(ctx, e158, e151, e137, a_w);
 let e170 = sky_texel(ctx, e158, e146, e156, a_w);
 let e174 = sky_texel(ctx, e158, e151, e156, a_w);
 v0_c = (e159 + ((((e160 * (1.0f32 - e139)) + (e164 * e139)) * (1.0f32 - e141)) + (((e170 * (1.0f32 - e139)) + (e174 * e139)) * e141)));
 let e180 = v0_c;
 let e181 = xyz_to_rec709(e180);
 let e183 = v3(0.0f32);
 return rt::max(e181, e183);
}
#[inline]
pub fn frame(a_n: Vec3) -> Frame {
 let mut v0_a: Vec3 = Vec3::ZERO;
 let mut v1_: bool = false;
 if (!(a_n.x != a_n.y)) {
 v1_ = (a_n.x != a_n.z);
 } else {
 v1_ = true;
 }
 let e12 = v1_;
 if e12 {
 let e15 = (a_n.z - a_n.y);
 let e18 = (a_n.x - a_n.z);
 let e21 = (a_n.y - a_n.x);
 v0_a = Vec3::new(e15, e18, e21);
 } else {
 let e25 = (a_n.z - a_n.y);
 let e28 = (a_n.x + a_n.z);
 let e32 = ((-a_n.y) - a_n.x);
 v0_a = Vec3::new(e25, e28, e32);
 }
 let e34 = v0_a;
 let e35 = unit(e34);
 v0_a = e35;
 let e36 = v0_a;
 let e37 = v0_a;
 let e38 = (a_n).cross(e37);
 return Frame { x: e36, y: e38 };
}
#[inline]
pub fn frame_tangent(a_n: Vec3, a_t: Vec3) -> Frame {
 let e3 = unit((a_n).cross(a_t));
 let e4 = (e3).cross(a_n);
 return Frame { x: e4, y: e3 };
}
#[inline]
pub fn frame_safe(a_n: Vec3, a_t: Vec3) -> Frame {
 let e3 = safe_normalize((a_n).cross(a_t));
 if ((e3).dot(e3) < 0.99f32) {
 let e7 = frame(a_n);
 return e7;
 }
 let e8 = (e3).cross(a_n);
 return Frame { x: e8, y: e3 };
}
#[inline]
pub fn to_world3(a_p: Vec3, a_x: Vec3, a_y: Vec3, a_z: Vec3) -> Vec3 {
 return (((a_p.x * a_x) + (a_p.y * a_y)) + (a_p.z * a_z));
}
#[inline]
pub fn to_local3(a_p: Vec3, a_x: Vec3, a_y: Vec3, a_z: Vec3) -> Vec3 {
 let e4 = (a_p).dot(a_x);
 let e5 = (a_p).dot(a_y);
 let e6 = (a_p).dot(a_z);
 return Vec3::new(e4, e5, e6);
}
#[inline]
pub fn mirror(a_v: Vec3, a_n: Vec3) -> Vec3 {
 return (a_v - ((2.0f32 * (a_n).dot(a_v)) * a_n));
}
#[inline]
pub fn sample_disk(a_r: Vec2) -> Vec2 {
 let mut v0_: bool = false;
 let e5 = ((2.0f32 * a_r.x) - 1.0f32);
 let e10 = ((2.0f32 * a_r.y) - 1.0f32);
 if (e5 == 0.0f32) {
 v0_ = (e10 == 0.0f32);
 } else {
 v0_ = false;
 }
 let e18 = v0_;
 if e18 {
 return Vec2::splat(0.0f32);
 }
 if ((e5 * e5) > (e10 * e10)) {
 let e26 = (0.7853982f32 * (e10 / e5));
 let e28 = (e5 * rt::cos(e26));
 let e30 = (e5 * rt::sin(e26));
 return Vec2::new(e28, e30);
 }
 let e36 = (1.5707964f32 - (0.7853982f32 * (e5 / e10)));
 let e38 = (e10 * rt::cos(e36));
 let e40 = (e10 * rt::sin(e36));
 return Vec2::new(e38, e40);
}
#[inline]
pub fn sin_of_cos(a_c: f32) -> f32 {
 let e4 = safe_sqrt((1.0f32 - (a_c * a_c)));
 return e4;
}
#[inline]
pub fn sample_hemisphere(a_n: Vec3, a_r: Vec2) -> Vec4 {
 let e2 = sample_disk(a_r);
 let e6 = safe_sqrt((1.0f32 - (e2).dot(e2)));
 let e7 = frame(a_n);
 let e16 = (((e2.x * e7.x) + (e2.y * e7.y)) + (e6 * a_n));
 let e18 = (e6 * INV_PI);
 return Vec4::new((e16).x, (e16).y, (e16).z, e18);
}
#[inline]
pub fn one_minus_cos(a_a: f32) -> f32 {
 return (if (a_a > 0.02f32) { (1.0f32 - rt::cos(a_a)) } else { ((0.5f32 * a_a) * a_a) });
}
#[inline]
pub fn table1(a_x0: f32, a_at: u32, a_n: u32) -> f32 {
 let e7 = (rt::saturate(a_x0) * (((a_n).wrapping_sub(1u32)) as f32));
 let e11 = rt::min(((e7) as u32), (a_n).wrapping_sub(1u32));
 let e18 = (e7 - ((e11) as f32));
 let e22 = crate::tables::data((a_at).wrapping_add(e11));
 let e25 = crate::tables::data((a_at).wrapping_add(rt::min((e11).wrapping_add(1u32), (a_n).wrapping_sub(1u32))));
 return (((1.0f32 - e18) * e22) + (e18 * e25));
}
#[inline]
pub fn table2(a_x: f32, a_y0: f32, a_at: u32, a_nx: u32, a_ny: u32) -> f32 {
 let e9 = (rt::saturate(a_y0) * (((a_ny).wrapping_sub(1u32)) as f32));
 let e13 = rt::min(((e9) as u32), (a_ny).wrapping_sub(1u32));
 let e20 = (e9 - ((e13) as f32));
 let e25 = table1(a_x, (a_at).wrapping_add((a_nx).wrapping_mul(e13)), a_nx);
 let e29 = table1(a_x, (a_at).wrapping_add((a_nx).wrapping_mul(rt::min((e13).wrapping_add(1u32), (a_ny).wrapping_sub(1u32)))), a_nx);
 return (((1.0f32 - e20) * e25) + (e20 * e29));
}
#[inline]
pub fn table3(a_x: f32, a_y: f32, a_z0: f32, a_at: u32) -> f32 {
 let e6 = (rt::saturate(a_z0) * 15.0f32);
 let e9 = rt::min(((e6) as u32), 15u32);
 let e15 = (e6 - ((e9) as f32));
 let e23 = table2(a_x, a_y, (a_at).wrapping_add((256u32).wrapping_mul(e9)), 16u32, 16u32);
 let e30 = table2(a_x, a_y, (a_at).wrapping_add((256u32).wrapping_mul(rt::min((e9).wrapping_add(1u32), 15u32))), 16u32, 16u32);
 return (((1.0f32 - e15) * e23) + (e15 * e30));
}
#[inline]
pub fn fresnel_polar(a_c0: f32, a_eta: f32) -> Polar {
 let e6 = ((a_eta * a_eta) - (1.0f32 - (a_c0 * a_c0)));
 if (e6 <= 0.0f32) {
 let e10 = Vec2::splat(1.0f32);
 let e12 = Vec2::splat(1.0f32);
 return Polar { r: e10, phase: e12, cos_t: 0.0f32 };
 }
 let e15 = rt::abs(a_c0);
 let e18 = ((-rt::sqrt(e6)) / a_eta);
 let e23 = ((e15 + (a_eta * e18)) / (e15 - (a_eta * e18)));
 let e28 = ((e18 + (a_eta * e15)) / ((a_eta * e15) - e18));
 let e29 = (e23 * e23);
 let e30 = (e28 * e28);
 let e31 = Vec2::new(e29, e30);
 let e36 = (if (e23 >= 0.0f32) { 1.0f32 } else { (-1.0f32) });
 let e41 = (if (e28 >= 0.0f32) { 1.0f32 } else { (-1.0f32) });
 let e42 = Vec2::new(e36, e41);
 return Polar { r: e31, phase: e42, cos_t: e18 };
}
#[inline]
pub fn fresnel_avg(a_p: Polar) -> f32 {
 return ((a_p.r.x + a_p.r.y) * 0.5f32);
}
#[inline]
pub fn refract_cos(a_i: Vec3, a_n: Vec3, a_cos_t: f32, a_inv_eta: f32) -> Vec3 {
 return ((((a_inv_eta * (a_n).dot(a_i)) + a_cos_t) * a_n) - (a_inv_eta * a_i));
}
#[inline]
pub fn dielectric_fss(a_eta: f32) -> f32 {
 if (a_eta < 1.0f32) {
 return (0.997118f32 + (a_eta * (0.1014f32 - (a_eta * (0.965241f32 + (a_eta * 0.130607f32))))));
 }
 return ((a_eta - 1.0f32) / (4.08567f32 + (1.00071f32 * a_eta)));
}
#[inline]
pub fn f0_of_ior(a_ior: f32) -> f32 {
 let e6 = sqr(((a_ior - 1.0f32) / (a_ior + 1.0f32)));
 return e6;
}
#[inline]
pub fn ior_of_f0(a_f0: f32) -> f32 {
 let e4 = rt::sqrt(rt::clamp(a_f0, 0.0f32, 0.99f32));
 return ((1.0f32 + e4) / (1.0f32 - e4));
}
#[inline]
pub fn f82_fss(a_f0: Vec3, a_b: Vec3) -> Vec3 {
 let e3 = v3(1.0f32);
 let e5 = lerp3(a_f0, e3, 0.04761905f32);
 return (e5 - (a_b * 0.007936508f32));
}
#[inline]
pub fn f82_b(a_f0: Vec3, a_f82: Vec3) -> Vec3 {
 let e4 = v3(1.0f32);
 let e6 = lerp3(a_f0, e4, F82_5);
 return (F82_K * (e6 - a_f82));
}
#[inline]
pub fn f82_eval(a_c: f32, a_f0: Vec3, a_b: Vec3) -> Vec3 {
 let e5 = rt::saturate((1.0f32 - a_c));
 let e9 = ((((e5 * e5) * e5) * e5) * e5);
 let e11 = v3(1.0f32);
 let e12 = lerp3(a_f0, e11, e9);
 return rt::saturate((e12 - (a_b * ((a_c * e9) * e5))));
}
#[inline]
pub fn conductor_polar(a_c: f32, a_e1: f32, a_n: f32, a_k: f32, a_f82: f32) -> Conductor {
 let mut v0_r: Vec2 = Vec2::ZERO;
 let mut v1_s: Vec2 = Vec2::new(1.0f32, 0.0f32);
 let mut v2_p: Vec2 = Vec2::new(1.0f32, 0.0f32);
 let e5 = (a_e1 * a_e1);
 let e6 = (a_n * a_n);
 let e7 = (a_k * a_k);
 let e10 = ((2.0f32 * a_n) * a_k);
 let e16 = ((e6 - e7) - (e5 * (1.0f32 - (a_c * a_c))));
 let e20 = rt::sqrt(((e16 * e16) + (e10 * e10)));
 let e25 = rt::max((0.5f32 * (e20 + e16)), 0.0f32);
 let e30 = rt::max((0.5f32 * (e20 - e16)), 0.0f32);
 let e31 = rt::sqrt(e25);
 let e32 = rt::sqrt(e30);
 if (a_f82 >= 0.0f32) {
 let e36 = (a_n / a_e1);
 let e38 = sqr((a_k / a_e1));
 let e41 = sqr((e36 - 1.0f32));
 let e45 = sqr((e36 + 1.0f32));
 let e47 = ((e41 + e38) / (e45 + e38));
 let e51 = lerp1(e47, 1.0f32, F82_5);
 let e56 = rt::saturate((1.0f32 - a_c));
 let e60 = ((((e56 * e56) * e56) * e56) * e56);
 let e62 = lerp1(e47, 1.0f32, e60);
 v0_r = Vec2::splat(rt::clamp((e62 - ((((F82_K * (e51 - a_f82)) * a_c) * e60) * e56)), 0.0f32, 1.0f32));
 } else {
 let e72 = ((e6 - e7) * a_c);
 let e73 = (e10 * a_c);
 let e76 = sqr(((a_e1 * a_c) - e31));
 let e80 = sqr(((a_e1 * a_c) + e31));
 let e82 = safe_div((e76 + e30), (e80 + e30));
 let e85 = sqr((e72 - (a_e1 * e31)));
 let e88 = sqr((e73 - (a_e1 * e32)));
 let e92 = sqr((e72 + (a_e1 * e31)));
 let e95 = sqr((e73 + (a_e1 * e32)));
 let e97 = safe_div((e85 + e88), (e92 + e95));
 v0_r = Vec2::new(e82, e97);
 }
 let e102 = sqr((a_e1 * a_c));
 let e103 = (((-e25) - e30) + e102);
 let e107 = ((((-2.0f32) * a_e1) * a_c) * e32);
 let e111 = rt::sqrt(((e103 * e103) + (e107 * e107)));
 let e114 = sqr(((e6 + e7) * a_c));
 let e117 = (e114 - (e5 * (e25 + e30)));
 let e125 = (((2.0f32 * a_e1) * a_c) * ((e10 * e31) - ((e6 - e7) * e32)));
 let e129 = rt::sqrt(((e117 * e117) + (e125 * e125)));
 if (e111 != 0.0f32) {
 v1_s = (Vec2::new(e103, e107) / Vec2::splat(e111));
 }
 if (e129 != 0.0f32) {
 v2_p = (Vec2::new(e117, e125) / Vec2::splat(e129));
 }
 let e148 = v0_r;
 let e149 = v1_s;
 let e150 = v2_p;
 return Conductor { r: e148, s: e149, p: e150 };
}
#[inline]
pub fn fresnel_conductor(a_c: f32, a_n: Vec3, a_k: Vec3) -> Vec3 {
 let e7 = conductor_polar(a_c, 1.0f32, a_n.x, a_k.x, (-1.0f32));
 let e8 = e7.r;
 let e13 = conductor_polar(a_c, 1.0f32, a_n.y, a_k.y, (-1.0f32));
 let e14 = e13.r;
 let e19 = conductor_polar(a_c, 1.0f32, a_n.z, a_k.z, (-1.0f32));
 let e20 = e19.r;
 let e23 = (e8.x + e8.y);
 let e26 = (e14.x + e14.y);
 let e29 = (e20.x + e20.y);
 return (Vec3::new(e23, e26, e29) * 0.5f32);
}
#[inline]
pub fn airy(a_ch: u32, a_r12: f32, a_r23: f32, a_opd: f32, a_phase: Vec2) -> f32 {
 let mut v0_acc: Vec2 = Vec2::ZERO;
 let mut v1_r: f32 = 0.0f32;
 let mut v2_cm: f32 = 0.0f32;
 let mut v3_m: i32 = 1i32;
 let e6 = (1.0f32 - a_r12);
 let e7 = (a_r12 * a_r23);
 let e13 = (((e6 * e6) * a_r23) / (1.0f32 - e7));
 v0_acc = a_phase;
 v1_r = (e13 + a_r12);
 v2_cm = (e13 - e6);
 'l1: loop { 'c1: {
   let e21 = v3_m;
   if (e21 < 4i32) {
   } else {
   break 'l1;
   }
   let e24 = v2_cm;
   v2_cm = (e24 * rt::sqrt(e7));
   let e27 = v3_m;
   let e32 = ((TAU * (((e27) as f32) * a_opd)) / 60000.0f32);
   let e33 = v1_r;
   let e34 = v2_cm;
   let e38 = v0_acc.x;
   let e44 = table1(e32, (T_FILM).wrapping_add((a_ch).wrapping_mul(512u32)), 512u32);
   let e47 = v0_acc.y;
   let e55 = table1(e32, (T_FILM).wrapping_add(((a_ch).wrapping_add(3u32)).wrapping_mul(512u32)), 512u32);
   v1_r = (e33 + ((e34 * 2.0f32) * ((e38 * e44) + (e47 * e55))));
   let e61 = v0_acc.x;
   let e65 = v0_acc.y;
   let e68 = ((e61 * a_phase.x) - (e65 * a_phase.y));
   let e70 = v0_acc.x;
   let e74 = v0_acc.y;
   let e77 = ((e70 * a_phase.y) + (e74 * a_phase.x));
   v0_acc = Vec2::new(e68, e77);
 }
   let e80 = v3_m;
   v3_m = (e80).wrapping_add(1i32);
 }
 let e82 = v1_r;
 return e82;
}
#[inline]
pub fn iridescence(a_ch: u32, a_thickness: f32, a_film0: f32, a_n: f32, a_k: f32, a_f82: f32, a_c1: f32, a_conductive: bool) -> Vec2 {
 let mut v0_film: f32 = 0.0f32;
 let mut v1_: bool = false;
 let mut v2_r23: Vec2 = Vec2::ZERO;
 let mut v3_ps: Vec2 = Vec2::ZERO;
 let mut v4_pp: Vec2 = Vec2::ZERO;
 let mut v5_c3: f32 = 0.0f32;
 let mut v6_: bool = false;
 v0_film = a_film0;
 if (a_thickness < 1.0f32) {
 let e12 = v0_film;
 let e13 = smooth01(a_thickness);
 let e14 = lerp1(1.0f32, e12, e13);
 v0_film = e14;
 }
 let e15 = v0_film;
 let e16 = fresnel_polar(a_c1, e15);
 if (e16.r.x == 1.0f32) {
 v1_ = (e16.r.y == 1.0f32);
 } else {
 v1_ = false;
 }
 let e28 = v1_;
 if e28 {
 return Vec2::new(1.0f32, 0.0f32);
 }
 if a_conductive {
 let e39 = v0_film;
 let e40 = conductor_polar((-e16.cos_t), e39, a_n, a_k, a_f82);
 v2_r23 = e40.r;
 v3_ps = e40.s;
 v4_pp = e40.p;
 } else {
 let e46 = v0_film;
 let e48 = fresnel_polar((-e16.cos_t), (a_n / e46));
 if (e48.r.x == 1.0f32) {
 v6_ = (e48.r.y == 1.0f32);
 } else {
 v6_ = false;
 }
 let e60 = v6_;
 if e60 {
 return Vec2::new(1.0f32, 0.0f32);
 }
 v2_r23 = e48.r;
 let e66 = e48.phase.x;
 v3_ps = Vec2::new(e66, 0.0f32);
 let e70 = e48.phase.y;
 v4_pp = Vec2::new(e70, 0.0f32);
 v5_c3 = e48.cos_t;
 }
 let e74 = v0_film;
 let e79 = ((((-2.0f32) * e74) * a_thickness) * e16.cos_t);
 let e83 = v2_r23.x;
 let e84 = v3_ps;
 let e89 = airy(a_ch, e16.r.x, e83, e79, (e84 * (-e16.phase.x)));
 let e93 = v2_r23.y;
 let e94 = v4_pp;
 let e99 = airy(a_ch, e16.r.y, e93, e79, (e94 * (-e16.phase.y)));
 let e103 = rt::saturate((0.5f32 * (e89 + e99)));
 let e104 = v5_c3;
 return Vec2::new(e103, e104);
}
#[inline]
pub fn schlick(a_f0: Vec3, a_f90: Vec3, a_rt: Vec3, a_tt: Vec3, a_expo: f32, a_thickness: f32, a_film: f32, a_ior: f32, a_c: f32) -> Fres {
 let mut v0_f: Vec3 = Vec3::ZERO;
 let mut v1_cos_t: f32 = 0.0f32;
 let mut v2_: bool = false;
 if (a_thickness > FILM_CUTOFF) {
 let e18 = iridescence(0u32, a_thickness, a_film, a_ior, 0.0f32, (-1.0f32), a_c, false);
 let e23 = iridescence(1u32, a_thickness, a_film, a_ior, 0.0f32, (-1.0f32), a_c, false);
 let e28 = iridescence(2u32, a_thickness, a_film, a_ior, 0.0f32, (-1.0f32), a_c, false);
 let e29 = e18.x;
 let e30 = e23.x;
 let e31 = e28.x;
 v0_f = Vec3::new(e29, e30, e31);
 v1_cos_t = e18.y;
 let e34 = f0_of_ior(a_ior);
 if (e34 > 1e-5f32) {
 let e39 = v0_f;
 let e41 = v3(1.0f32);
 let e42 = eq3(e39, e41);
 v2_ = (!e42);
 } else {
 v2_ = false;
 }
 let e45 = v2_;
 if e45 {
 let e46 = v0_f;
 let e48 = v3(1.0f32);
 let e55 = v0_f;
 let e57 = v3(1.0f32);
 let e61 = v3(1.0f32);
 v0_f = (e55 * (e57 + (rt::saturate(((e46 - e48) / Vec3::splat((e34 - 1.0f32)))) * ((a_f0 / Vec3::splat(e34)) - e61))));
 }
 } else {
 if (a_expo < 0.0f32) {
 let e68 = fresnel_polar(a_c, a_ior);
 v1_cos_t = e68.cos_t;
 let e70 = f0_of_ior(a_ior);
 let e71 = fresnel_avg(e68);
 let e77 = lerp3(a_f0, a_f90, rt::saturate(((e71 - e70) / (1.0f32 - e70))));
 v0_f = e77;
 } else {
 let e84 = (1.0f32 - ((1.0f32 - (a_c * a_c)) / (a_ior * a_ior)));
 if (e84 <= 0.0f32) {
 let e88 = v3(0.0f32);
 return Fres { r: a_rt, t: e88, cos_t: 0.0f32 };
 }
 v1_cos_t = rt::sqrt(e84);
 let e92 = v1_cos_t;
 let e98 = safe_pow((1.0f32 - (if (a_ior < 1.0f32) { e92 } else { a_c })), a_expo);
 let e99 = lerp3(a_f0, a_f90, e98);
 v0_f = e99;
 }
 }
 let e100 = v0_f;
 let e101 = (e100 * a_rt);
 let e103 = v3(1.0f32);
 let e104 = v0_f;
 let e106 = ((e103 - e104) * a_tt);
 let e107 = v1_cos_t;
 return Fres { r: e101, t: e106, cos_t: e107 };
}
#[inline]
pub fn is_refraction(a_k: u32) -> bool {
 let mut v0_: bool = false;
 if (!(a_k == K_GGX_REFRACTION)) {
 v0_ = (a_k == K_BECKMANN_REFRACTION);
 } else {
 v0_ = true;
 }
 let e9 = v0_;
 return e9;
}
#[inline]
pub fn is_glass(a_k: u32) -> bool {
 let mut v0_: bool = false;
 if (!(a_k == K_GGX_GLASS)) {
 v0_ = (a_k == K_BECKMANN_GLASS);
 } else {
 v0_ = true;
 }
 let e9 = v0_;
 return e9;
}
#[inline]
pub fn is_microfacet(a_k: u32) -> bool {
 let mut v0_: bool = false;
 if (a_k >= K_GGX) {
 v0_ = (a_k <= K_ASHIKHMIN_SHIRLEY);
 } else {
 v0_ = false;
 }
 let e8 = v0_;
 return e8;
}
#[inline]
pub fn microfacet_fresnel(a_c: &Closure, a_cos_hi: f32) -> Fres {
 let mut v0_: bool = false;
 let mut v1_f: Fres = Fres::default();
 let e3 = (*a_c).kind;
 let e4 = is_refraction(e3);
 let e5 = (!e4);
 let e7 = (*a_c).kind;
 let e8 = is_glass(e7);
 if (!e8) {
 v0_ = (!e5);
 } else {
 v0_ = true;
 }
 let e14 = v0_;
 let e17 = (*a_c).fresnel;
 's1: { match e17 {
    1 => {
    let e19 = (*a_c).ior;
    let e20 = fresnel_polar(a_cos_hi, e19);
    let e21 = fresnel_avg(e20);
    let e22 = v3(e21);
    let e25 = v3((1.0f32 - e21));
    let e26 = e20.cos_t;
    v1_f = Fres { r: e22, t: e25, cos_t: e26 };
    }
    2 => {
    let e29 = (*a_c).c0;
    let e31 = (*a_c).c1;
    let e33 = (*a_c).film_thickness;
    let e35 = (*a_c).film_ior;
    if (e33 > FILM_CUTOFF) {
    let e43 = iridescence(0u32, e33, e35, e29.x, e31.x, (-1.0f32), a_cos_hi, true);
    let e44 = e43.x;
    let e50 = iridescence(1u32, e33, e35, e29.y, e31.y, (-1.0f32), a_cos_hi, true);
    let e51 = e50.x;
    let e57 = iridescence(2u32, e33, e35, e29.z, e31.z, (-1.0f32), a_cos_hi, true);
    let e58 = e57.x;
    let e59 = Vec3::new(e44, e51, e58);
    let e61 = v3(0.0f32);
    v1_f = Fres { r: e59, t: e61, cos_t: 0.0f32 };
    } else {
    let e64 = fresnel_conductor(a_cos_hi, e29, e31);
    let e66 = v3(0.0f32);
    v1_f = Fres { r: e64, t: e66, cos_t: 0.0f32 };
    }
    }
    3 => {
    let e70 = (*a_c).c0;
    let e72 = (*a_c).c1;
    let e74 = (*a_c).c2;
    let e76 = (*a_c).c3;
    let e78 = (*a_c).param;
    let e80 = (*a_c).film_thickness;
    let e82 = (*a_c).film_ior;
    let e84 = (*a_c).ior;
    let e85 = schlick(e70, e72, e74, e76, e78, e80, e82, e84, a_cos_hi);
    v1_f = e85;
    }
    4 => {
    let e87 = (*a_c).film_thickness;
    if (e87 > FILM_CUTOFF) {
    let e91 = (*a_c).c0;
    let e93 = v3(0.999f32);
    let e94 = rt::min(e91, e93);
    let e97 = (*a_c).c0;
    let e99 = (*a_c).c1;
    let e100 = f82_eval(0.14285715f32, e97, e99);
    let e101 = rt::sqrt(e94);
    let e103 = v3(1.0f32);
    let e106 = v3(1.0f32);
    let e108 = ((e103 + e101) / (e106 - e101));
    let e110 = v3(1.0f32);
    let e113 = v3(1.0f32);
    let e118 = (e108 + (e100 * (((e110 - e94) / (e113 + e94)) - e108)));
    let e120 = v3(1.0f32);
    let e122 = sqr3((e118 + e120));
    let e125 = v3(1.0f32);
    let e127 = sqr3((e118 - e125));
    let e130 = v3(1.0f32);
    let e134 = v3(0.0f32);
    let e136 = rt::sqrt(rt::max((((e94 * e122) - e127) / (e130 - e94)), e134));
    let e138 = (*a_c).film_thickness;
    let e140 = (*a_c).film_ior;
    let e146 = iridescence(0u32, e138, e140, e118.x, e136.x, e100.x, a_cos_hi, true);
    let e147 = e146.x;
    let e153 = iridescence(1u32, e138, e140, e118.y, e136.y, e100.y, a_cos_hi, true);
    let e154 = e153.x;
    let e160 = iridescence(2u32, e138, e140, e118.z, e136.z, e100.z, a_cos_hi, true);
    let e161 = e160.x;
    let e162 = Vec3::new(e147, e154, e161);
    let e164 = v3(0.0f32);
    v1_f = Fres { r: e162, t: e164, cos_t: 0.0f32 };
    } else {
    let e168 = (*a_c).c0;
    let e170 = (*a_c).c1;
    let e171 = f82_eval(a_cos_hi, e168, e170);
    let e173 = v3(0.0f32);
    v1_f = Fres { r: e171, t: e173, cos_t: 0.0f32 };
    }
    }
    _ => {
    let e177 = v3(1.0f32);
    let e179 = v3(1.0f32);
    v1_f = Fres { r: e177, t: e179, cos_t: 0.0f32 };
    if e14 {
    let e183 = (*a_c).ior;
    let e184 = fresnel_polar(a_cos_hi, e183);
    v1_f.cos_t = e184.cos_t;
    let e187 = fresnel_avg(e184);
    if (e187 == 1.0f32) {
    let e192 = v3(0.0f32);
    v1_f.t = e192;
    }
    }
    }
 } }
 if (!e5) {
 let e196 = v3(0.0f32);
 v1_f.r = e196;
 }
 if (!e14) {
 let e200 = v3(0.0f32);
 v1_f.t = e200;
 }
 let e201 = v1_f;
 return e201;
}
#[inline]
pub fn closure_rough(a_c: &Closure) -> f32 {
 let e2 = (*a_c).alpha_x;
 let e4 = (*a_c).alpha_y;
 return rt::sqrt(rt::sqrt((e2 * e4)));
}
#[inline]
pub fn ior_z(a_ior: f32) -> f32 {
 return rt::sqrt(rt::abs(((a_ior - 1.0f32) / (a_ior + 1.0f32))));
}
#[inline]
pub fn preserve_energy(a_c: &mut Closure, a_wi: Vec3, a_fss: Vec3) {
 let mut v0_e: f32 = 0.0f32;
 let mut v1_avg: f32 = 0.0f32;
 let e4 = (*a_c).normal;
 let e5 = (a_wi).dot(e4);
 let e6 = closure_rough(&*a_c);
 let e10 = (*a_c).kind;
 if (e10 == K_GGX_GLASS) {
 let e14 = (*a_c).ior;
 let e16 = (e14 < 1.0f32);
 let e18 = (*a_c).ior;
 let e19 = ior_z(e18);
 let e23 = table3(e6, e5, e19, (if e16 { T_INV_E } else { T_GLASS_E }));
 v0_e = e23;
 let e29 = table2(e6, e19, (if e16 { T_INV_EAVG } else { T_GLASS_EAVG }), 16u32, 16u32);
 v1_avg = e29;
 } else {
 let e33 = table2(e6, e5, T_GGX_E, 32u32, 32u32);
 v0_e = e33;
 let e36 = table1(e6, T_GGX_EAVG, 32u32);
 v1_avg = e36;
 }
 let e37 = v0_e;
 let e40 = v0_e;
 let e41 = ((1.0f32 - e37) / e40);
 (*a_c).energy_scale = (1.0f32 + e41);
 let e46 = v3(1.0f32);
 let e47 = eq3(a_fss, e46);
 if (!e47) {
 let e49 = v1_avg;
 let e52 = v3(1.0f32);
 let e53 = v1_avg;
 let e60 = v3(1.0f32);
 let e64 = (*a_c).energy_scale;
 let e66 = ((e60 + (((a_fss * e49) / (e52 - (a_fss * (1.0f32 - e53)))) * e41)) / Vec3::splat(e64));
 let e68 = (*a_c).weight;
 (*a_c).weight = (e68 * e66);
 let e71 = (*a_c).sample_weight;
 let e72 = avg3(e66);
 (*a_c).sample_weight = (e71 * e72);
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn microfacet_albedo(a_c: &Closure, a_wi: Vec3, a_reflection: bool, a_transmission: bool) -> Vec3 {
 let mut v0_: bool = false;
 let mut v1_s: f32 = 0.0f32;
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 let e5 = (*a_c).normal;
 let e6 = (a_wi).dot(e5);
 let e8 = (*a_c).film_thickness;
 let e10 = (e8 > FILM_CUTOFF);
 let e13 = (if a_reflection { 1.0f32 } else { 0.0f32 });
 let e16 = (if a_transmission { 1.0f32 } else { 0.0f32 });
 let e18 = (*a_c).fresnel;
 if (e18 == 3u32) {
 v0_ = (!e10);
 } else {
 v0_ = false;
 }
 let e25 = v0_;
 if e25 {
 let e28 = (*a_c).param;
 if (e28 < 0.0f32) {
 let e31 = closure_rough(&*a_c);
 let e33 = (*a_c).ior;
 let e34 = ior_z(e33);
 let e36 = table3(e31, e6, e34, T_IOR_S);
 v1_s = e36;
 } else {
 let e37 = closure_rough(&*a_c);
 let e39 = (*a_c).param;
 let e47 = table3(e37, e6, (1.0f32 / ((0.2f32 * e39) + 1.0f32)), T_SCHLICK_S);
 v1_s = e47;
 }
 let e49 = (*a_c).c0;
 let e51 = (*a_c).c1;
 let e52 = v1_s;
 let e53 = lerp3(e49, e51, e52);
 let e55 = (*a_c).c2;
 let e59 = v3(1.0f32);
 let e62 = (*a_c).c3;
 return (((e53 * e55) * e13) + (((e59 - e53) * e62) * e16));
 }
 if (e18 == 4u32) {
 v2_ = (!e10);
 } else {
 v2_ = false;
 }
 let e72 = v2_;
 if e72 {
 let e74 = (*a_c).c0;
 let e76 = v3(1.0f32);
 let e77 = closure_rough(&*a_c);
 let e80 = table3(e77, e6, 0.5f32, T_SCHLICK_S);
 let e81 = lerp3(e74, e76, e80);
 return (e81 * e13);
 }
 if (e18 == 1u32) {
 let e88 = (*a_c).ior;
 v3_ = (e88 > 1.0f32);
 } else {
 v3_ = false;
 }
 let e92 = v3_;
 if e92 {
 let e94 = (*a_c).ior;
 let e95 = f0_of_ior(e94);
 let e97 = closure_rough(&*a_c);
 let e99 = (*a_c).ior;
 let e100 = ior_z(e99);
 let e102 = table3(e97, e6, e100, T_IOR_S);
 let e103 = lerp1(e95, 1.0f32, e102);
 let e109 = (*a_c).kind;
 let e110 = is_glass(e109);
 let e114 = v3(((e103 * e13) + (if e110 { ((1.0f32 - e103) * e16) } else { 0.0f32 })));
 return e114;
 }
 let e116 = (*a_c).kind;
 if (e116 == K_THIN_GLASS) {
 let e119 = v3(e16);
 return e119;
 }
 let e120 = microfacet_fresnel(&*a_c, e6);
 return ((e120.r * e13) + (e120.t * e16));
}
#[inline]
pub fn smith(a_ggx: bool, a_t: f32) -> f32 {
 if a_ggx {
 return (0.5f32 * (rt::sqrt((1.0f32 + a_t)) - 1.0f32));
 }
 if (a_t < 0.39f32) {
 return 0.0f32;
 }
 let e14 = (1.0f32 / rt::sqrt(a_t));
 return (((((0.396f32 * e14) - 1.259f32) * e14) + 1.0f32) / (((2.181f32 * e14) + 3.535f32) * e14));
}
#[inline]
pub fn smith_iso(a_ggx: bool, a_a2: f32, a_c: f32) -> f32 {
 let e11 = smith(a_ggx, (a_a2 * rt::max(((1.0f32 / (a_c * a_c)) - 1.0f32), 0.0f32)));
 return e11;
}
#[inline]
pub fn smith_aniso(a_ggx: bool, a_ax: f32, a_ay: f32, a_v: Vec3) -> f32 {
 let e6 = sqr((a_ax * a_v.x));
 let e9 = sqr((a_ay * a_v.y));
 let e15 = smith(a_ggx, ((e6 + e9) / (a_v.z * a_v.z)));
 return e15;
}
#[inline]
pub fn dist_iso(a_ggx: bool, a_a2: f32, a_c: f32) -> f32 {
 let e5 = rt::min((a_c * a_c), 1.0f32);
 let e7 = (1.0f32 - e5);
 if a_ggx {
 let e11 = sqr((e7 + (a_a2 * e5)));
 return (a_a2 / (PI * e11));
 }
 return (1.0f32 / ((((rt::exp((e7 / (e5 * a_a2))) * PI) * a_a2) * e5) * e5));
}
#[inline]
pub fn dist_aniso(a_ggx: bool, a_ax: f32, a_ay: f32, a_h0: Vec3) -> f32 {
 let e6 = (a_h0 / Vec3::new(a_ax, a_ay, 1.0f32));
 let e9 = (e6.z * e6.z);
 let e10 = (a_ax * a_ay);
 if a_ggx {
 let e13 = sqr((e6).dot(e6));
 return (INV_PI / (e10 * e13));
 }
 return (rt::exp(((-((e6.x * e6.x) + (e6.y * e6.y))) / e9)) / (((PI * e10) * e9) * e9));
}
#[inline]
pub fn is_mirror(a_c: &Closure) -> bool {
 let e2 = (*a_c).alpha_x;
 let e4 = (*a_c).alpha_y;
 return ((e2 * e4) <= 2e-10f32);
}
#[inline]
pub fn is_ggx(a_k: u32) -> bool {
 let mut v0_: bool = false;
 if (!(a_k <= K_GGX_GLASS)) {
 v0_ = (a_k == K_THIN_GLASS);
 } else {
 v0_ = true;
 }
 let e9 = v0_;
 return e9;
}
#[inline]
pub fn microfacet_eval(a_c: &Closure, a_wi: Vec3, a_wo: Vec3) -> BsdfEval {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 let mut v4_: bool = false;
 let mut v5_: bool = false;
 let mut v6_h: Vec3 = Vec3::ZERO;
 let mut v7_: bool = false;
 let mut v8_d: f32 = 0.0f32;
 let mut v9_li: f32 = 0.0f32;
 let mut v10_lo: f32 = 0.0f32;
 let mut v11_: bool = false;
 let mut v12_scale: f32 = 0.0f32;
 let e4 = (*a_c).normal;
 let e5 = (e4).dot(a_wi);
 let e6 = (e4).dot(a_wo);
 let e8 = (*a_c).kind;
 let e9 = is_refraction(e8);
 let e10 = (!e9);
 let e12 = (*a_c).kind;
 let e13 = is_glass(e12);
 if (!e13) {
 v0_ = (!e10);
 } else {
 v0_ = true;
 }
 let e19 = v0_;
 let e21 = (e6 < 0.0f32);
 if (!(e5 <= 0.0f32)) {
 let e27 = is_mirror(&*a_c);
 v1_ = e27;
 } else {
 v1_ = true;
 }
 let e29 = v1_;
 if (!e29) {
 if e21 {
 v3_ = (!e19);
 } else {
 v3_ = false;
 }
 let e37 = v3_;
 v2_ = e37;
 } else {
 v2_ = true;
 }
 let e39 = v2_;
 if (!e39) {
 if (!e21) {
 v5_ = (!e10);
 } else {
 v5_ = false;
 }
 let e48 = v5_;
 v4_ = e48;
 } else {
 v4_ = true;
 }
 let e50 = v4_;
 if e50 {
 return NO_EVAL;
 }
 v6_h = (a_wi + a_wo);
 if e21 {
 let e55 = (*a_c).ior;
 v6_h = (-((e55 * a_wo) + a_wi));
 }
 let e60 = v6_h;
 let e61 = v6_h;
 let e64 = safe_div(1.0f32, rt::sqrt((e60).dot(e61)));
 let e65 = v6_h;
 v6_h = (e65 * e64);
 let e67 = v6_h;
 let e68 = (e67).dot(a_wi);
 let e69 = microfacet_fresnel(&*a_c, e68);
 let e71 = is_zero3(e69.r);
 if e71 {
 let e75 = is_zero3(e69.t);
 v7_ = e75;
 } else {
 v7_ = false;
 }
 let e77 = v7_;
 if e77 {
 return NO_EVAL;
 }
 let e79 = v6_h;
 let e80 = (e4).dot(e79);
 let e82 = (*a_c).alpha_x;
 let e84 = (*a_c).alpha_y;
 let e86 = (*a_c).kind;
 let e87 = is_ggx(e86);
 if (!(e82 == e84)) {
 v11_ = e21;
 } else {
 v11_ = true;
 }
 let e96 = v11_;
 if e96 {
 let e97 = (e82 * e84);
 let e98 = dist_iso(e87, e97, e80);
 v8_d = e98;
 let e99 = smith_iso(e87, e97, e5);
 v9_li = e99;
 let e100 = smith_iso(e87, e97, e6);
 v10_lo = e100;
 } else {
 let e102 = (*a_c).tangent;
 let e103 = frame_tangent(e4, e102);
 let e105 = v6_h;
 let e106 = (e103.x).dot(e105);
 let e108 = v6_h;
 let e109 = (e103.y).dot(e108);
 let e111 = dist_aniso(e87, e82, e84, Vec3::new(e106, e109, e80));
 v8_d = e111;
 let e113 = (e103.x).dot(a_wi);
 let e115 = (e103.y).dot(a_wi);
 let e117 = smith_aniso(e87, e82, e84, Vec3::new(e113, e115, e5));
 v9_li = e117;
 let e119 = (e103.x).dot(a_wo);
 let e121 = (e103.y).dot(a_wo);
 let e123 = smith_aniso(e87, e82, e84, Vec3::new(e119, e121, e6));
 v10_lo = e123;
 }
 let e124 = v8_d;
 v12_scale = ((e124 / e5) * 0.25f32);
 if e21 {
 let e129 = v8_d;
 let e132 = (*a_c).ior;
 let e134 = sqr((e132 * e64));
 let e136 = v6_h;
 v12_scale = (((e129 / e5) * e134) * rt::abs((e68 * (e136).dot(a_wo))));
 }
 let e142 = avg3(e69.r);
 let e146 = avg3((e69.r + e69.t));
 let e147 = (e142 / e146);
 let e149 = (*a_c).energy_scale;
 let e155 = v12_scale;
 let e157 = v10_lo;
 let e160 = v9_li;
 let e163 = ((if e21 { e69.t } else { e69.r }) * (((if e87 { e149 } else { 1.0f32 }) * e155) / ((1.0f32 + e157) + e160)));
 let e164 = v12_scale;
 let e169 = v9_li;
 let e172 = ((e164 * (if e21 { (1.0f32 - e147) } else { e147 })) / (1.0f32 + e169));
 return BsdfEval { value: e163, pdf: e172 };
}
#[inline]
pub fn sample_vndf_ggx(a_wi: Vec3, a_ax: f32, a_ay: f32, a_r: Vec2) -> Vec3 {
 let mut v0_t1: Vec3 = Vec3::new(1.0f32, 0.0f32, 0.0f32);
 let mut v1_t2: Vec3 = Vec3::new(0.0f32, 1.0f32, 0.0f32);
 let mut v2_t: Vec2 = Vec2::ZERO;
 let e5 = (a_ax * a_wi.x);
 let e7 = (a_ay * a_wi.y);
 let e8 = a_wi.z;
 let e10 = unit(Vec3::new(e5, e7, e8));
 let e17 = ((e10.x * e10.x) + (e10.y * e10.y));
 if (e17 > 1e-7f32) {
 let e31 = (-e10.y);
 let e32 = e10.x;
 v0_t1 = (Vec3::new(e31, e32, 0.0f32) / Vec3::splat(rt::sqrt(e17)));
 let e38 = v0_t1;
 v1_t2 = (e10).cross(e38);
 }
 let e40 = sample_disk(a_r);
 v2_t = e40;
 let e44 = v2_t.x;
 let e46 = v2_t.x;
 let e50 = safe_sqrt((1.0f32 - (e44 * e46)));
 let e52 = v2_t.y;
 let e58 = lerp1(e50, e52, (0.5f32 * (1.0f32 + e10.z)));
 v2_t.y = e58;
 let e60 = v2_t.x;
 let e61 = v0_t1;
 let e64 = v2_t.y;
 let e65 = v1_t2;
 let e68 = v2_t;
 let e69 = v2_t;
 let e73 = safe_sqrt((1.0f32 - (e68).dot(e69)));
 let e75 = (((e60 * e61) + (e64 * e65)) + (e73 * e10));
 let e77 = (a_ax * e75.x);
 let e79 = (a_ay * e75.y);
 let e82 = rt::max(0.0f32, e75.z);
 let e84 = unit(Vec3::new(e77, e79, e82));
 return e84;
}
#[inline]
pub fn erf1(a_x: f32) -> f32 {
 let e1 = rt::abs(a_x);
 if (e1 >= 12.3f32) {
 let e4 = sign1(a_x);
 return e4;
 }
 let e23 = ((((((((((((4.30638e-5f32 * e1) + 0.0002765672f32) * e1) + 0.0001520143f32) * e1) + 0.009270527f32) * e1) + 0.04228201f32) * e1) + 0.070523076f32) * e1) + 1.0f32);
 let e24 = (e23 * e23);
 let e25 = (e24 * e24);
 let e26 = (e25 * e25);
 let e27 = sign1(a_x);
 return (e27 * (1.0f32 - (1.0f32 / (e26 * e26))));
}
#[inline]
pub fn inv_erf(a_x: f32) -> f32 {
 let mut v0_w: f32 = 0.0f32;
 let mut v1_p: f32 = 0.0f32;
 let e3 = rt::min(rt::abs(a_x), 0.99999994f32);
 v0_w = (-rt::log(((1.0f32 - e3) * (1.0f32 + e3))));
 let e13 = v0_w;
 if (e13 < 5.0f32) {
 let e16 = v0_w;
 v0_w = (e16 - 2.5f32);
 v1_p = 2.8102264e-8f32;
 let e20 = v1_p;
 let e21 = v0_w;
 v1_p = ((e20 * e21) + 3.4327394e-7f32);
 let e25 = v1_p;
 let e26 = v0_w;
 v1_p = ((e25 * e26) - 3.5233877e-6f32);
 let e30 = v1_p;
 let e31 = v0_w;
 v1_p = ((e30 * e31) - 4.3915065e-6f32);
 let e35 = v1_p;
 let e36 = v0_w;
 v1_p = ((e35 * e36) + 0.00021858087f32);
 let e40 = v1_p;
 let e41 = v0_w;
 v1_p = ((e40 * e41) - 0.001253725f32);
 let e45 = v1_p;
 let e46 = v0_w;
 v1_p = ((e45 * e46) - 0.0041776816f32);
 let e50 = v1_p;
 let e51 = v0_w;
 v1_p = ((e50 * e51) + 0.24664073f32);
 let e55 = v1_p;
 let e56 = v0_w;
 v1_p = ((e55 * e56) + 1.5014094f32);
 } else {
 let e60 = v0_w;
 v0_w = (rt::sqrt(e60) - 3.0f32);
 v1_p = (-0.00020021426f32);
 let e65 = v1_p;
 let e66 = v0_w;
 v1_p = ((e65 * e66) + 0.00010095056f32);
 let e70 = v1_p;
 let e71 = v0_w;
 v1_p = ((e70 * e71) + 0.0013493432f32);
 let e75 = v1_p;
 let e76 = v0_w;
 v1_p = ((e75 * e76) - 0.0036734284f32);
 let e80 = v1_p;
 let e81 = v0_w;
 v1_p = ((e80 * e81) + 0.0057395077f32);
 let e85 = v1_p;
 let e86 = v0_w;
 v1_p = ((e85 * e86) - 0.0076224613f32);
 let e90 = v1_p;
 let e91 = v0_w;
 v1_p = ((e90 * e91) + 0.0094388705f32);
 let e95 = v1_p;
 let e96 = v0_w;
 v1_p = ((e95 * e96) + 1.001674f32);
 let e100 = v1_p;
 let e101 = v0_w;
 v1_p = ((e100 * e101) + 2.8329768f32);
 }
 let e105 = v1_p;
 return (e105 * a_x);
}
#[inline]
pub fn sample_vndf_beckmann(a_wi: Vec3, a_ax: f32, a_ay: f32, a_r: Vec2) -> Vec3 {
 let mut v0_s: Vec2 = Vec2::ZERO;
 let mut v1_cp: f32 = 1.0f32;
 let mut v2_sp: f32 = 0.0f32;
 let mut v3_b: f32 = 0.0f32;
 let mut v4_ie: f32 = 0.0f32;
 let mut v5_lo: Vec2 = Vec2::ZERO;
 let mut v6_hi: f32 = 0.0f32;
 let mut v7_cur: Vec2 = Vec2::ZERO;
 let mut v8_i: i32 = 0i32;
 let mut v9_: bool = false;
 let e5 = (a_ax * a_wi.x);
 let e7 = (a_ay * a_wi.y);
 let e8 = a_wi.z;
 let e10 = unit(Vec3::new(e5, e7, e8));
 if (e10.z >= 0.99999f32) {
 let e24 = rt::sqrt((-rt::log(rt::max(a_r.x, 1e-38f32))));
 let e27 = (TAU * a_r.y);
 let e29 = (e24 * rt::cos(e27));
 let e31 = (e24 * rt::sin(e27));
 v0_s = Vec2::new(e29, e31);
 } else {
 let e34 = sin_of_cos(e10.z);
 let e36 = (e34 / e10.z);
 let e38 = (1.0f32 / e36);
 let e39 = erf1(e38);
 v1_cp = (e10.x / e34);
 v2_sp = (e10.y / e34);
 let e48 = (e36 * 0.5641896f32);
 let e57 = (a_r.x * ((1.0f32 + e39) + (e48 * (1.0f32 - (e39 * e39)))));
 let e63 = (a_r.x * ((1.0f32 + e39) + (e48 * rt::exp(((-e38) * e38)))));
 v3_b = (e57 - 1.0f32);
 if (e48 > 0.0f32) {
 v3_b = ((0.5f32 - rt::sqrt(((e48 * ((e48 - e57) + 1.0f32)) + 0.25f32))) / e48);
 }
 let e79 = v3_b;
 let e80 = inv_erf(e79);
 v4_ie = e80;
 let e82 = (-e63);
 v5_lo = Vec2::new((-1.0f32), e82);
 v6_hi = e39;
 let e87 = v3_b;
 let e88 = v3_b;
 let e91 = v4_ie;
 let e93 = v4_ie;
 let e98 = (((1.0f32 + e88) + (e48 * rt::exp(((-e91) * e93)))) - e63);
 v7_cur = Vec2::new(e87, e98);
 'l1: loop { 'c1: {
   let e103 = v8_i;
   if (e103 < 3i32) {
   } else {
   break 'l1;
   }
   let e107 = v7_cur.y;
   if (rt::abs(e107) <= 1e-6f32) {
   break 'l1;
   }
   let e112 = v5_lo.y;
   let e113 = sign1(e112);
   let e115 = v7_cur.y;
   let e116 = sign1(e115);
   if (e113 == e116) {
   let e118 = v7_cur;
   v5_lo = e118;
   } else {
   let e120 = v7_cur.x;
   v6_hi = e120;
   }
   let e122 = v7_cur.x;
   let e124 = v7_cur.y;
   let e125 = v4_ie;
   let e130 = (e122 - (e124 / (1.0f32 - (e125 * e36))));
   let e133 = v5_lo.x;
   let e134 = v6_hi;
   let e139 = v5_lo.x;
   if (e130 >= e139) {
   let e143 = v6_hi;
   v9_ = (e130 <= e143);
   } else {
   v9_ = false;
   }
   let e146 = v9_;
   v7_cur.x = (if e146 { e130 } else { (0.5f32 * (e133 + e134)) });
   let e149 = v7_cur.x;
   let e150 = inv_erf(e149);
   v4_ie = e150;
   let e153 = v7_cur.x;
   let e156 = v4_ie;
   let e158 = v4_ie;
   v7_cur.y = (((1.0f32 + e153) + (e48 * rt::exp(((-e156) * e158)))) - e63);
 }
   let e165 = v8_i;
   v8_i = (e165).wrapping_add(1i32);
 }
 let e167 = v4_ie;
 let e173 = inv_erf(((2.0f32 * a_r.y) - 1.0f32));
 v0_s = Vec2::new(e167, e173);
 }
 let e175 = v1_cp;
 let e177 = v0_s.x;
 let e179 = v2_sp;
 let e181 = v0_s.y;
 let e185 = ((-((e175 * e177) - (e179 * e181))) * a_ax);
 let e186 = v2_sp;
 let e188 = v0_s.x;
 let e190 = v1_cp;
 let e192 = v0_s.y;
 let e196 = ((-((e186 * e188) + (e190 * e192))) * a_ay);
 let e199 = unit(Vec3::new(e185, e196, 1.0f32));
 return e199;
}
#[inline]
pub fn no_sample() -> BsdfSample {
 let e1 = v3(0.0f32);
 let e4 = v3(0.0f32);
 let e6 = Vec2::splat(1.0f32);
 return BsdfSample { wo: e1, label: 0u32, value: e4, pdf: 0.0f32, roughness: e6, eta: 1.0f32, lobe: 0u32 };
}
#[inline]
pub fn microfacet_sample(a_c: &Closure, a_ng: Vec3, a_wi: Vec3, a_r: Vec3) -> BsdfSample {
 let mut v0_mirror_like: bool = false;
 let mut v1_h: Vec3 = Vec3::ZERO;
 let mut v2_lh: Vec3 = Vec3::new(0.0f32, 0.0f32, 1.0f32);
 let mut v3_li: Vec3 = Vec3::new(0.0f32, 0.0f32, 1.0f32);
 let mut v4_b: Frame = Frame::default();
 let mut v5_: bool = false;
 let mut v6_wo: Vec3 = Vec3::ZERO;
 let mut v7_: bool = false;
 let mut v8_pdf: f32 = 0.0f32;
 let mut v9_value: Vec3 = Vec3::ZERO;
 let mut v10_: bool = false;
 let mut v11_d: f32 = 0.0f32;
 let mut v12_lo: f32 = 0.0f32;
 let mut v13_ll: f32 = 0.0f32;
 let mut v14_: bool = false;
 let mut v15_scale: f32 = 0.0f32;
 let e5 = (*a_c).normal;
 let e6 = (e5).dot(a_wi);
 if (e6 <= 0.0f32) {
 let e9 = no_sample();
 return e9;
 }
 let e11 = (*a_c).alpha_x;
 let e13 = (*a_c).alpha_y;
 let e14 = is_mirror(&*a_c);
 v0_mirror_like = e14;
 let e17 = (*a_c).kind;
 let e18 = is_ggx(e17);
 let e21 = (*a_c).ior;
 let e22 = safe_div(1.0f32, e21);
 v1_h = e5;
 let e34 = v0_mirror_like;
 if (!e34) {
 if (e11 == e13) {
 let e38 = frame(e5);
 v4_b = e38;
 } else {
 let e40 = (*a_c).tangent;
 let e41 = frame_tangent(e5, e40);
 v4_b = e41;
 }
 let e43 = v4_b.x;
 let e44 = (e43).dot(a_wi);
 let e46 = v4_b.y;
 let e47 = (e46).dot(a_wi);
 v3_li = Vec3::new(e44, e47, e6);
 if e18 {
 let e49 = v3_li;
 let e51 = sample_vndf_ggx(e49, e11, e13, Vec2::new(a_r.x, a_r.y));
 v2_lh = e51;
 } else {
 let e52 = v3_li;
 let e54 = sample_vndf_beckmann(e52, e11, e13, Vec2::new(a_r.x, a_r.y));
 v2_lh = e54;
 }
 let e55 = v2_lh;
 let e57 = v4_b.x;
 let e59 = v4_b.y;
 let e60 = to_world3(e55, e57, e59, e5);
 v1_h = e60;
 }
 let e61 = v1_h;
 let e62 = (e61).dot(a_wi);
 let e63 = microfacet_fresnel(&*a_c, e62);
 let e65 = is_zero3(e63.r);
 if e65 {
 let e69 = is_zero3(e63.t);
 v5_ = e69;
 } else {
 v5_ = false;
 }
 let e71 = v5_;
 if e71 {
 let e72 = no_sample();
 return e72;
 }
 let e74 = avg3(e63.r);
 let e78 = avg3((e63.r + e63.t));
 let e79 = (e74 / e78);
 let e81 = (a_r.z >= e79);
 let e84 = v1_h;
 v6_wo = (((2.0f32 * e62) * e84) - a_wi);
 if e81 {
 let e88 = v1_h;
 let e90 = refract_cos(a_wi, e88, e63.cos_t, e22);
 v6_wo = e90;
 }
 let e91 = v6_wo;
 let e92 = (e5).dot(e91);
 let e93 = v6_wo;
 if (!(((a_ng).dot(e93) < 0.0f32) != e81)) {
 v7_ = ((e92 < 0.0f32) != e81);
 } else {
 v7_ = true;
 }
 let e105 = v7_;
 if e105 {
 let e106 = no_sample();
 return e106;
 }
 v8_pdf = (if e81 { (1.0f32 - e79) } else { e79 });
 v9_value = (if e81 { e63.t } else { e63.r });
 if e81 {
 let e115 = v0_mirror_like;
 if (!e115) {
 let e120 = (*a_c).ior;
 v10_ = (rt::abs((e120 - 1.0f32)) < 0.0001f32);
 } else {
 v10_ = true;
 }
 let e127 = v10_;
 v0_mirror_like = e127;
 }
 let e128 = v0_mirror_like;
 if e128 {
 let e129 = v8_pdf;
 v8_pdf = (e129 * 1000000.0f32);
 let e132 = v9_value;
 v9_value = (e132 * 1000000.0f32);
 } else {
 if (!(e11 == e13)) {
 v14_ = e81;
 } else {
 v14_ = true;
 }
 let e143 = v14_;
 if e143 {
 let e144 = (e11 * e13);
 let e146 = v2_lh.z;
 let e147 = dist_iso(e18, e144, e146);
 v11_d = e147;
 let e148 = smith_iso(e18, e144, e92);
 v12_lo = e148;
 let e149 = smith_iso(e18, e144, e6);
 v13_ll = e149;
 } else {
 let e150 = v2_lh;
 let e151 = dist_aniso(e18, e11, e13, e150);
 v11_d = e151;
 let e154 = v2_lh;
 let e156 = v3_li;
 let e158 = smith_aniso(e18, e11, e13, (((2.0f32 * e62) * e154) - e156));
 v12_lo = e158;
 let e159 = v3_li;
 let e160 = smith_aniso(e18, e11, e13, e159);
 v13_ll = e160;
 }
 let e161 = v11_d;
 v15_scale = ((e161 / e6) * 0.25f32);
 if e81 {
 let e166 = v11_d;
 let e175 = sqr((e63.cos_t + (e62 * e22)));
 v15_scale = (((e166 / e6) * rt::abs((e62 * e63.cos_t))) / e175);
 }
 let e177 = v8_pdf;
 let e178 = v15_scale;
 let e179 = v13_ll;
 v8_pdf = (e177 * (e178 / (1.0f32 + e179)));
 let e184 = v9_value;
 let e185 = v15_scale;
 let e186 = v13_ll;
 let e189 = v12_lo;
 v9_value = (e184 * (e185 / ((1.0f32 + e186) + e189)));
 }
 if e18 {
 let e193 = v9_value;
 let e195 = (*a_c).energy_scale;
 v9_value = (e193 * e195);
 }
 let e197 = v6_wo;
 let e203 = v0_mirror_like;
 let e205 = ((if e81 { 1u32 } else { 2u32 }) | (if e203 { 16u32 } else { 8u32 }));
 let e206 = v9_value;
 let e207 = v8_pdf;
 let e208 = Vec2::new(e11, e13);
 let e210 = (*a_c).ior;
 let e212 = (if e81 { e210 } else { 1.0f32 });
 return BsdfSample { wo: e197, label: e205, value: e206, pdf: e207, roughness: e208, eta: e212, lobe: 0u32 };
}
#[inline]
pub fn oren_g(a_c: f32) -> f32 {
 if (a_c < 1e-6f32) {
 return (0.9041297f32 - a_c);
 }
 let e5 = sin_of_cos(a_c);
 return ((e5 * ((rt::acos(rt::clamp(a_c, (-1.0f32), 1.0f32)) - 0.6666667f32) - (e5 * a_c))) + ((0.6666667f32 * (e5 / a_c)) * (1.0f32 - ((e5 * e5) * e5))));
}
#[inline]
pub fn oren_setup(a_c: &mut Closure, a_color: Vec3, a_nv: f32, a_roughness: f32) {
 let e4 = rt::saturate(a_roughness);
 let e10 = (1.0f32 / (PI + (e4 * 0.9041297f32)));
 let e11 = (e4 * e10);
 let e12 = rt::saturate(a_color);
 let e17 = ((e10 * PI) + (0.22772853f32 * e11));
 let e26 = v3(1.0f32);
 (*a_c).alpha_x = e10;
 (*a_c).alpha_y = e11;
 (*a_c).param = a_roughness;
 let e40 = oren_g(rt::max(a_nv, 0.0f32));
 (*a_c).c0 = (((((INV_PI * e12) * e12) * (e17 / (1.0f32 - e17))) / (e26 - (e12 * (1.0f32 - e17)))) * (1.0f32 - ((e10 * PI) + (e11 * e40))));
 return ;
}
#[inline]
pub fn oren_eval(a_c: &Closure, a_wi: Vec3, a_wo: Vec3) -> BsdfEval {
 let mut v0_t: f32 = 0.0f32;
 let e4 = (*a_c).normal;
 let e5 = (e4).dot(a_wo);
 if (e5 <= 0.0f32) {
 return NO_EVAL;
 }
 let e10 = (*a_c).alpha_y;
 if (e10 <= 0.0f32) {
 let e15 = v3((e5 * INV_PI));
 let e17 = (e5 * INV_PI);
 return BsdfEval { value: e15, pdf: e17 };
 }
 let e21 = rt::max((e4).dot(a_wi), 0.0f32);
 v0_t = ((a_wo).dot(a_wi) - (e5 * e21));
 let e26 = v0_t;
 if (e26 > 0.0f32) {
 let e29 = v0_t;
 v0_t = (e29 / (rt::max(e5, e21) + 1.1754944e-38f32));
 }
 let e35 = (*a_c).alpha_x;
 let e36 = v0_t;
 let e39 = v3((e35 + (e10 * e36)));
 let e41 = (*a_c).c0;
 let e43 = (*a_c).alpha_x;
 let e46 = oren_g(e5);
 let e53 = (e5 * (e39 + (e41 * (1.0f32 - ((e43 * PI) + (e10 * e46))))));
 let e55 = (e5 * INV_PI);
 return BsdfEval { value: e53, pdf: e55 };
}
#[inline]
pub fn sheen_eval(a_c: &Closure, a_wo: Vec3) -> BsdfEval {
 let e3 = (*a_c).c0;
 let e5 = (*a_c).c1;
 let e7 = (*a_c).normal;
 let e8 = to_local3(a_wo, e3, e5, e7);
 let e10 = (*a_c).param;
 let e14 = (*a_c).extra;
 let e18 = sqr(((e10 * e8.x) + (e14 * e8.z)));
 let e21 = sqr((e10 * e8.y));
 let e33 = sqr((e10 / ((e18 + e21) + (e8.z * e8.z))));
 let e34 = ((INV_PI * rt::max(e8.z, 0.0f32)) * e33);
 let e35 = v3(e34);
 return BsdfEval { value: e35, pdf: e34 };
}
#[inline]
pub fn velvet_value(a_c: &Closure, a_wi: Vec3, a_wo: Vec3) -> f32 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let e4 = (*a_c).normal;
 let e5 = (e4).dot(a_wi);
 let e6 = (e4).dot(a_wo);
 if (e5 > 0.0f32) {
 v0_ = (e6 > 0.0f32);
 } else {
 v0_ = false;
 }
 let e14 = v0_;
 if (!e14) {
 return 0.0f32;
 }
 let e18 = unit((a_wi + a_wo));
 let e19 = (e4).dot(e18);
 let e21 = rt::abs((a_wi).dot(e18));
 if (rt::abs(e19) < 0.99999f32) {
 v1_ = (e21 > 1e-5f32);
 } else {
 v1_ = false;
 }
 let e30 = v1_;
 if (!e30) {
 return 0.0f32;
 }
 let e35 = rt::max((e19 / e21), 1e-5f32);
 let e38 = (1.0f32 - (e19 * e19));
 let e40 = (*a_c).param;
 return ((0.25f32 * ((((rt::exp((((-(e19 * e19)) / e38) * e40)) * e40) * INV_PI) / (e38 * e38)) * rt::min(1.0f32, rt::min((2.0f32 * rt::abs((e35 * e5))), (2.0f32 * rt::abs((e35 * e6))))))) / e5);
}
#[inline]
pub fn toon_level(a_size: f32, a_smooth_: f32, a_a: f32) -> f32 {
 let mut v0_: bool = false;
 if (a_a < a_size) {
 return 1.0f32;
 }
 if (a_a < (a_size + a_smooth_)) {
 v0_ = (a_smooth_ != 0.0f32);
 } else {
 v0_ = false;
 }
 let e12 = v0_;
 if e12 {
 return (1.0f32 - ((a_a - a_size) / a_smooth_));
 }
 return 0.0f32;
}
#[inline]
pub fn toon_eval(a_c: &Closure, a_cosine: f32) -> BsdfEval {
 let e5 = rt::acos(rt::clamp(a_cosine, 0.0f32, 1.0f32));
 let e7 = (*a_c).param;
 let e9 = (*a_c).extra;
 let e12 = rt::min((e7 + e9), 1.5707964f32);
 if (e5 >= e12) {
 return NO_EVAL;
 }
 let e16 = one_minus_cos(e12);
 let e19 = (1.0f32 / (TAU * e16));
 let e21 = (*a_c).param;
 let e23 = (*a_c).extra;
 let e24 = toon_level(e21, e23, e5);
 let e26 = v3((e19 * e24));
 return BsdfEval { value: e26, pdf: e19 };
}
#[inline]
pub fn toon_dir(a_c: &Closure, a_axis: Vec3, a_r: Vec2) -> Vec3 {
 let e4 = (*a_c).param;
 let e6 = (*a_c).extra;
 let e10 = one_minus_cos(rt::min((e4 + e6), 1.5707964f32));
 let e11 = sample_disk(a_r);
 let e12 = (e11).dot(e11);
 let e17 = safe_sqrt((e10 * (2.0f32 - (e12 * e10))));
 let e18 = frame(a_axis);
 let e33 = unit(((((e17 * e11.x) * e18.x) + ((e17 * e11.y) * e18.y)) + ((1.0f32 - (e12 * e10)) * a_axis)));
 return e33;
}
#[inline]
pub fn as_exponent(a_r: f32) -> f32 {
 return ((2.0f32 / (a_r * a_r)) - 2.0f32);
}
#[inline]
pub fn shirley_eval(a_c: &Closure, a_wi: Vec3, a_wo: Vec3) -> BsdfEval {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_lobe: f32 = 0.0f32;
 let mut v3_norm: f32 = 0.0f32;
 let e4 = (*a_c).normal;
 let e5 = (e4).dot(a_wi);
 let e6 = (e4).dot(a_wo);
 let e8 = (*a_c).alpha_x;
 let e10 = (*a_c).alpha_y;
 if (!(rt::max(e8, e10) <= 0.0001f32)) {
 v0_ = (e5 < 0.0f32);
 } else {
 v0_ = true;
 }
 let e20 = v0_;
 if (!e20) {
 v1_ = (e6 < 0.0f32);
 } else {
 v1_ = true;
 }
 let e27 = v1_;
 if e27 {
 return NO_EVAL;
 }
 let e32 = rt::max(e6, 1e-6f32);
 let e34 = unit((a_wi + a_wo));
 let e38 = rt::max(rt::abs((e34).dot(a_wi)), 1e-6f32);
 let e41 = rt::max((e34).dot(e4), 1e-6f32);
 let e49 = (*a_c).alpha_x;
 let e50 = as_exponent(e49);
 let e52 = (*a_c).alpha_y;
 let e53 = as_exponent(e52);
 if (e50 == e53) {
 v2_lobe = rt::pow(e41, e50);
 v3_norm = ((e50 + 1.0f32) / 25.132742f32);
 } else {
 let e63 = (*a_c).tangent;
 let e64 = frame_tangent(e4, e63);
 v2_lobe = 1.0f32;
 if (e41 < 1.0f32) {
 let e70 = sqr((e34).dot(e64.x));
 let e74 = sqr((e34).dot(e64.y));
 v2_lobe = rt::pow(e41, (((e50 * e70) + (e53 * e74)) / (1.0f32 - (e41 * e41))));
 }
 v3_norm = (rt::sqrt(((e50 + 1.0f32) * (e53 + 1.0f32))) / 25.132742f32);
 }
 let e90 = v3_norm;
 let e92 = v2_lobe;
 let e95 = v3((((e32 * e90) * e92) * (1.0f32 / rt::max(1e-6f32, (e38 * rt::max(rt::max(e5, 1e-6f32), e32))))));
 let e96 = v3_norm;
 let e97 = v2_lobe;
 let e99 = ((e96 * e97) / e38);
 return BsdfEval { value: e95, pdf: e99 };
}
#[inline]
pub fn shirley_half(a_c: &Closure, a_r0: Vec2) -> Vec3 {
 let mut v0_phi: f32 = 0.0f32;
 let mut v1_ct: f32 = 0.0f32;
 let mut v2_b: Frame = Frame::default();
 let mut v3_x: f32 = 0.0f32;
 let mut v4_: bool = false;
 let e3 = (*a_c).normal;
 let e5 = (*a_c).alpha_x;
 let e6 = as_exponent(e5);
 let e8 = (*a_c).alpha_y;
 let e9 = as_exponent(e8);
 if (e6 == e9) {
 let e14 = frame(e3);
 v2_b = e14;
 v0_phi = (TAU * a_r0.x);
 let e23 = safe_pow(a_r0.y, (1.0f32 / (e6 + 1.0f32)));
 v1_ct = e23;
 } else {
 let e25 = (*a_c).tangent;
 let e26 = frame_tangent(e3, e25);
 v2_b = e26;
 let e32 = rt::min(rt::floor((a_r0.x * 4.0f32)), 3.0f32);
 v3_x = ((a_r0.x * 4.0f32) - e32);
 if (!(e32 == 1.0f32)) {
 v4_ = (e32 == 3.0f32);
 } else {
 v4_ = true;
 }
 let e46 = v4_;
 if e46 {
 let e47 = v3_x;
 v3_x = (1.0f32 - e47);
 }
 let e57 = v3_x;
 v0_phi = rt::atan((rt::sqrt(((e6 + 1.0f32) / (e9 + 1.0f32))) * rt::tan((1.5707964f32 * e57))));
 let e63 = v0_phi;
 let e65 = sqr(rt::cos(e63));
 let e67 = v0_phi;
 let e69 = sqr(rt::sin(e67));
 let e76 = safe_pow(a_r0.y, (1.0f32 / (((e6 * e65) + (e9 * e69)) + 1.0f32)));
 v1_ct = e76;
 if (e32 == 1.0f32) {
 let e80 = v0_phi;
 v0_phi = (PI - e80);
 } else {
 if (e32 == 2.0f32) {
 let e85 = v0_phi;
 v0_phi = (PI + e85);
 } else {
 if (e32 == 3.0f32) {
 let e90 = v0_phi;
 v0_phi = (TAU - e90);
 }
 }
 }
 }
 let e92 = v1_ct;
 let e93 = sin_of_cos(e92);
 let e94 = v0_phi;
 let e96 = (e93 * rt::cos(e94));
 let e97 = v0_phi;
 let e99 = (e93 * rt::sin(e97));
 let e100 = v1_ct;
 let e103 = v2_b.x;
 let e105 = v2_b.y;
 let e106 = to_world3(Vec3::new(e96, e99, e100), e103, e105, e3);
 return e106;
}
#[inline]
pub fn hair_angles(a_c: &Closure, a_wi: Vec3) -> HairAngles {
 let e3 = (*a_c).tangent;
 let e4 = (e3).dot(a_wi);
 let e10 = (1.5707964f32 - rt::acos(rt::clamp(e4, (-1.0f32), 1.0f32)));
 let e12 = (*a_c).alpha_x;
 let e14 = (1.0f32 / e12);
 let e20 = (*a_c).param;
 let e23 = rt::atan(((((1.5707964f32 + e10) * 0.5f32) - e20) * e14));
 let e29 = (*a_c).param;
 let e32 = rt::atan((((((-1.5707964f32) + e10) * 0.5f32) - e29) * e14));
 let e35 = unit((a_wi - (e3 * e4)));
 return HairAngles { a: e23, b: e32, theta_r: e10, y: e35 };
}
#[inline]
pub fn hair_eval(a_c: &Closure, a_wi: Vec3, a_wo: Vec3) -> BsdfEval {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_p: f32 = 0.0f32;
 let e4 = (*a_c).kind;
 let e6 = (e4 == K_HAIR_T);
 let e8 = (*a_c).normal;
 if (((e8).dot(a_wo) < 0.0f32) != e6) {
 return NO_EVAL;
 }
 let e14 = hair_angles(&*a_c, a_wi);
 let e16 = (*a_c).tangent;
 let e17 = (e16).dot(a_wo);
 let e20 = unit((a_wo - (e16 * e17)));
 let e26 = (1.5707964f32 - rt::acos(rt::clamp(e17, (-1.0f32), 1.0f32)));
 let e28 = (e20).dot(e14.y);
 if (!((1.5707964f32 - rt::abs(e26)) < 0.001f32)) {
 if (!e6) {
 v1_ = (e28 < 0.0f32);
 } else {
 v1_ = false;
 }
 let e43 = v1_;
 v0_ = e43;
 } else {
 v0_ = true;
 }
 let e45 = v0_;
 if e45 {
 return NO_EVAL;
 }
 let e48 = (*a_c).alpha_x;
 let e50 = (*a_c).alpha_y;
 let e56 = (*a_c).param;
 let e57 = (((e26 + e14.theta_r) * 0.5f32) - e56);
 let e69 = (e48 / (((2.0f32 * ((e57 * e57) + (e48 * e48))) * (e14.a - e14.b)) * rt::cos(e26)));
 let e73 = rt::acos(rt::clamp(e28, (-1.0f32), 1.0f32));
 if e6 {
 let e77 = (PI - rt::abs(e73));
 v2_p = (e50 / ((2.0f32 * rt::atan((1.5707964f32 / e50))) * ((e77 * e77) + (e50 * e50))));
 } else {
 v2_p = ((rt::cos((rt::min((e73 / e50), PI) * 0.5f32)) * 0.25f32) / e50);
 }
 let e97 = v2_p;
 let e99 = v3((e97 * e69));
 let e100 = v2_p;
 let e101 = (e100 * e69);
 return BsdfEval { value: e99, pdf: e101 };
}
#[inline]
pub fn hair_sample(a_c: &Closure, a_wi: Vec3, a_r: Vec2) -> BsdfSample {
 let mut v0_phi: f32 = 0.0f32;
 let mut v1_p: f32 = 0.0f32;
 let mut v2_pdf: f32 = 0.0f32;
 let e4 = (*a_c).kind;
 let e6 = (e4 == K_HAIR_T);
 let e7 = hair_angles(&*a_c, a_wi);
 let e9 = (*a_c).tangent;
 let e11 = (*a_c).alpha_x;
 let e13 = (*a_c).alpha_y;
 let e24 = (e11 * rt::tan(((a_r.x * (e7.a - e7.b)) + e7.b)));
 let e26 = (*a_c).param;
 let e31 = ((2.0f32 * (e24 + e26)) - e7.theta_r);
 let e32 = rt::cos(e31);
 if e6 {
 let e50 = (2.0f32 * rt::atan((1.5707964f32 / e13)));
 let e56 = (e13 * rt::tan((e50 * (a_r.y - 0.5f32))));
 v0_phi = (e56 + PI);
 v1_p = (e13 / (e50 * ((e56 * e56) + (e13 * e13))));
 } else {
 v0_phi = ((2.0f32 * rt::asin(rt::clamp((1.0f32 - (2.0f32 * a_r.y)), (-1.0f32), 1.0f32))) * e13);
 let e76 = v0_phi;
 v1_p = ((rt::cos((e76 * 0.5f32)) * 0.25f32) / e13);
 }
 let e83 = v1_p;
 v2_pdf = rt::abs((e83 * (e11 / (((2.0f32 * ((e24 * e24) + (e11 * e11))) * (e7.a - e7.b)) * e32))));
 if ((1.5707964f32 - rt::abs(e31)) < 0.001f32) {
 v2_pdf = 0.0f32;
 }
 let e93 = v0_phi;
 let e98 = v0_phi;
 let e105 = ((((rt::cos(e93) * e32) * e7.y) - ((rt::sin(e98) * e32) * (e7.y).cross(e9))) + (rt::sin(e31) * e9));
 let e110 = ((if e6 { 1u32 } else { 2u32 }) | 8u32);
 let e111 = v2_pdf;
 let e112 = v3(e111);
 let e113 = v2_pdf;
 let e114 = Vec2::new(e11, e13);
 return BsdfSample { wo: e105, label: e110, value: e112, pdf: e113, roughness: e114, eta: 1.0f32, lobe: 0u32 };
}
#[inline]
pub fn wrap_angle(a_a: f32) -> f32 {
 return (((a_a + PI) - (TAU * rt::floor(((a_a + PI) / TAU)))) - PI);
}
#[inline]
pub fn logistic_cdf(a_x: f32, a_s: f32) -> f32 {
 let e3 = ((-a_x) / a_s);
 if (e3 > 88.0f32) {
 return 0.0f32;
 }
 return (1.0f32 / (1.0f32 + rt::exp(e3)));
}
#[inline]
pub fn trimmed_logistic(a_x: f32, a_s: f32) -> f32 {
 let e5 = rt::exp(((-rt::abs(a_x)) / a_s));
 let e8 = sqr((1.0f32 + e5));
 let e12 = logistic_cdf((-3.1415927f32), a_s);
 let e17 = safe_div((e5 / (a_s * e8)), (1.0f32 - (2.0f32 * e12)));
 return e17;
}
#[inline]
pub fn bessel_i0(a_x0: f32) -> f32 {
 let mut v0_v: f32 = 0.0f32;
 let mut v1_p: f32 = 0.0f32;
 let mut v2_f: f32 = 1.0f32;
 let mut v3_q: f32 = 16.0f32;
 let mut v4_i: i32 = 2i32;
 let e1 = (a_x0 * a_x0);
 v0_v = (1.0f32 + (0.25f32 * e1));
 v1_p = (e1 * e1);
 'l1: loop { 'c1: {
   let e15 = v4_i;
   if (e15 < 10i32) {
   } else {
   break 'l1;
   }
   let e18 = v2_f;
   let e19 = v4_i;
   let e20 = v4_i;
   v2_f = (e18 * (((e19).wrapping_mul(e20)) as f32));
   let e24 = v0_v;
   let e25 = v1_p;
   let e26 = v3_q;
   let e27 = v2_f;
   v0_v = (e24 + (e25 / (e26 * e27)));
   let e31 = v1_p;
   v1_p = (e31 * e1);
   let e33 = v3_q;
   v3_q = (e33 * 4.0f32);
 }
   let e37 = v4_i;
   v4_i = (e37).wrapping_add(1i32);
 }
 let e39 = v0_v;
 return e39;
}
#[inline]
pub fn longitudinal(a_si: f32, a_ci: f32, a_so: f32, a_co: f32, a_v: f32) -> f32 {
 let mut v0_l: f32 = 0.0f32;
 let e6 = (1.0f32 / a_v);
 let e8 = ((a_ci * a_co) * e6);
 let e10 = ((a_si * a_so) * e6);
 if (a_v <= 0.1f32) {
 if (e8 > 12.0f32) {
 v0_l = (e8 + (0.5f32 * (((1.0f32 / (8.0f32 * e8)) - 1.837877f32) - rt::log(e8))));
 } else {
 let e27 = bessel_i0(e8);
 v0_l = rt::log(e27);
 }
 let e29 = v0_l;
 return rt::exp(((((e29 - e10) - e6) + 0.6931f32) + rt::log((0.5f32 * e6))));
 }
 let e41 = bessel_i0(e8);
 return ((rt::exp((-e10)) * e41) / ((rt::sinh(e6) * 2.0f32) * a_v));
}
#[inline]
pub fn chiang_setup(a_c: &Closure, a_wi: Vec3) -> Chiang {
 let mut v0_e: Vec4 = Vec4::ZERO;
 let e3 = (*a_c).tangent;
 let e5 = (*a_c).normal;
 let e7 = safe_normalize((e3).cross(e5));
 let e8 = to_local3(a_wi, e3, e5, e7);
 let e9 = e8.x;
 let e10 = sin_of_cos(e9);
 let e12 = (*a_c).ior;
 let e14 = (*a_c).extra;
 let e20 = ((e14 * e10) / rt::sqrt(((e12 * e12) - (e9 * e9))));
 let e22 = (*a_c).c0;
 let e24 = sin_of_cos(e20);
 let e28 = sin_of_cos((e9 / e12));
 let e31 = rt::exp(((-e22) * ((2.0f32 * e24) / e28)));
 let e32 = sin_of_cos(e14);
 let e34 = fresnel_cos((e10 * e32), e12);
 let e37 = sqr((1.0f32 - e34));
 let e38 = (e37 * e31);
 let e40 = ((e38 * e31) * e34);
 let e43 = v3(1.0f32);
 let e46 = safe_div3((e31 * e34), (e43 - (e31 * e34)));
 let e47 = (e40 * e46);
 let e48 = lum(e38);
 let e49 = lum(e40);
 let e50 = lum(e47);
 v0_e = Vec4::new(e34, e48, e49, e50);
 let e53 = v0_e;
 let e56 = v0_e.x;
 let e58 = v0_e.y;
 let e61 = v0_e.z;
 let e64 = v0_e.w;
 let e66 = safe_div(1.0f32, (((e56 + e58) + e61) + e64));
 v0_e = (e53 * e66);
 let e69 = (*a_c).param;
 let e70 = rt::sin(e69);
 let e71 = sin_of_cos(e70);
 let e74 = ((2.0f32 * e70) * e71);
 let e77 = ((e71 * e71) - (e70 * e70));
 let e80 = ((2.0f32 * e74) * e77);
 let e83 = ((e77 * e77) - (e74 * e74));
 let e86 = rt::atan2(e8.z, e8.y);
 let e90 = rt::asin(rt::clamp(e14, (-1.0f32), 1.0f32));
 let e94 = rt::asin(rt::clamp(e20, (-1.0f32), 1.0f32));
 let e95 = v3(e34);
 let e96 = v0_e;
 let e99 = ((e9 * e77) - (e10 * e74));
 let e102 = ((e9 * e71) + (e10 * e70));
 let e105 = ((e9 * e83) + (e10 * e80));
 let e106 = Vec4::new(e99, e102, e105, e9);
 let e110 = rt::abs(((e10 * e77) + (e9 * e74)));
 let e114 = rt::abs(((e10 * e71) - (e9 * e70)));
 let e118 = rt::abs(((e10 * e83) - (e9 * e80)));
 let e119 = Vec4::new(e110, e114, e118, e10);
 return Chiang { x: e3, z: e7, so: e9, co: e10, phi_o: e86, go: e90, gt: e94, a0: e95, a1: e38, a2: e40, a3: e47, e: e96, sines: e106, cosines: e119 };
}
#[inline]
pub fn delta_phi(a_p: f32, a_go: f32, a_gt: f32) -> f32 {
 return ((((2.0f32 * a_p) * a_gt) - (2.0f32 * a_go)) + (a_p * PI));
}
#[inline]
pub fn chiang_sum(a_c: &Closure, a_k: Chiang, a_si: f32, a_ci: f32, a_phi: f32) -> BsdfEval {
 let e6 = (*a_c).alpha_x;
 let e8 = (*a_c).alpha_y;
 let e14 = (*a_c).energy_scale;
 let e15 = longitudinal(a_si, a_ci, a_k.sines.x, a_k.cosines.x, e14);
 let e19 = delta_phi(0.0f32, a_k.go, a_k.gt);
 let e21 = wrap_angle((a_phi - e19));
 let e22 = trimmed_logistic(e21, e8);
 let e23 = (e15 * e22);
 let e30 = longitudinal(a_si, a_ci, a_k.sines.y, a_k.cosines.y, (0.25f32 * e6));
 let e34 = delta_phi(1.0f32, a_k.go, a_k.gt);
 let e36 = wrap_angle((a_phi - e34));
 let e37 = trimmed_logistic(e36, e8);
 let e38 = (e30 * e37);
 let e45 = longitudinal(a_si, a_ci, a_k.sines.z, a_k.cosines.z, (4.0f32 * e6));
 let e49 = delta_phi(2.0f32, a_k.go, a_k.gt);
 let e51 = wrap_angle((a_phi - e49));
 let e52 = trimmed_logistic(e51, e8);
 let e53 = (e45 * e52);
 let e58 = longitudinal(a_si, a_ci, a_k.so, a_k.co, (4.0f32 * e6));
 let e60 = (e58 / TAU);
 let e71 = ((((a_k.a0 * e23) + (a_k.a1 * e38)) + (a_k.a2 * e53)) + (a_k.a3 * e60));
 let e74 = (a_k.e).dot(Vec4::new(e23, e38, e53, e60));
 return BsdfEval { value: e71, pdf: e74 };
}
#[inline]
pub fn chiang_eval(a_c: &Closure, a_wi: Vec3, a_wo: Vec3) -> BsdfEval {
 let e3 = chiang_setup(&*a_c, a_wi);
 let e6 = (*a_c).normal;
 let e8 = to_local3(a_wo, e3.x, e6, e3.z);
 let e11 = sin_of_cos(e8.x);
 let e17 = chiang_sum(&*a_c, e3, e8.x, e11, (rt::atan2(e8.z, e8.y) - e3.phi_o));
 return e17;
}
#[inline]
pub fn chiang_sample(a_c: &Closure, a_wi: Vec3, a_r: Vec3) -> BsdfSample {
 let mut v0_p: u32 = 0u32;
 let mut v1_z: f32 = 0.0f32;
 let mut v2_e: f32 = 0.0f32;
 let mut v3_v: f32 = 0.0f32;
 let mut v4_st: f32 = 0.0f32;
 let mut v5_ct: f32 = 0.0f32;
 let mut v6_phi: f32 = 0.0f32;
 let e3 = chiang_setup(&*a_c, a_wi);
 v1_z = a_r.z;
 v2_e = e3.e.x;
 let e12 = (*a_c).alpha_x;
 v3_v = e12;
 v4_st = e3.sines.x;
 v5_ct = e3.cosines.x;
 let e20 = v1_z;
 let e21 = v2_e;
 if (e20 >= e21) {
 let e23 = v1_z;
 let e24 = v2_e;
 v1_z = (e23 - e24);
 v0_p = 1u32;
 v2_e = e3.e.y;
 let e29 = v3_v;
 v3_v = (e29 * 0.25f32);
 v4_st = e3.sines.y;
 v5_ct = e3.cosines.y;
 let e36 = v1_z;
 let e37 = v2_e;
 if (e36 >= e37) {
 let e39 = v1_z;
 let e40 = v2_e;
 v1_z = (e39 - e40);
 v0_p = 2u32;
 v2_e = e3.e.z;
 let e45 = v3_v;
 v3_v = (e45 * 16.0f32);
 v4_st = e3.sines.z;
 v5_ct = e3.cosines.z;
 let e52 = v1_z;
 let e53 = v2_e;
 if (e52 >= e53) {
 let e55 = v1_z;
 let e56 = v2_e;
 v1_z = (e55 - e56);
 v0_p = 3u32;
 v2_e = e3.e.w;
 v4_st = e3.so;
 v5_ct = e3.co;
 }
 }
 }
 let e63 = v1_z;
 let e64 = v2_e;
 let e65 = safe_div(e63, e64);
 v1_z = rt::clamp(e65, 1e-5f32, 1.0f32);
 let e69 = v3_v;
 let e70 = v1_z;
 let e71 = v1_z;
 let e74 = v3_v;
 let e83 = (1.0f32 + (e69 * rt::log((e70 + ((1.0f32 - e71) * rt::exp(((-2.0f32) / e74)))))));
 let e85 = v4_st;
 let e87 = sin_of_cos(e83);
 let e93 = v5_ct;
 let e95 = (((-e83) * e85) + ((e87 * rt::cos((TAU * a_r.y))) * e93));
 let e96 = sin_of_cos(e95);
 v6_phi = (TAU * a_r.x);
 let e101 = v0_p;
 if (e101 < 3u32) {
 let e106 = (*a_c).alpha_y;
 let e107 = logistic_cdf((-3.1415927f32), e106);
 let e108 = v0_p;
 let e112 = delta_phi(((e108) as f32), e3.go, e3.gt);
 let e114 = (*a_c).alpha_y;
 v6_phi = (e112 + rt::clamp(((-e114) * rt::log(((1.0f32 / ((a_r.x * (1.0f32 - (2.0f32 * e107))) + e107)) - 1.0f32))), (-3.1415927f32), PI));
 }
 let e133 = v6_phi;
 let e134 = chiang_sum(&*a_c, e3, e95, e96, e133);
 let e136 = v6_phi;
 let e137 = (e3.phi_o + e136);
 let e143 = (*a_c).normal;
 let e150 = (((e95 * e3.x) + ((e96 * rt::cos(e137)) * e143)) + ((e96 * rt::sin(e137)) * e3.z));
 let e154 = v0_p;
 let e158 = (8u32 | (if (e154 == 0u32) { 2u32 } else { 1u32 }));
 let e159 = e134.value;
 let e160 = e134.pdf;
 let e162 = (*a_c).energy_scale;
 let e163 = Vec2::splat(e162);
 return BsdfSample { wo: e150, label: e158, value: e159, pdf: e160, roughness: e163, eta: 1.0f32, lobe: 0u32 };
}
#[inline]
pub fn hair_roughness_scale(a_x: f32) -> f32 {
 return ((((((((((0.245f32 * a_x) + 5.574f32) * a_x) - 10.73f32) * a_x) + 2.532f32) * a_x) - 0.215f32) * a_x) + 5.969f32);
}
#[inline]
pub fn bump_shadow(a_c: &Closure, a_flags: u32, a_n: Vec3, a_wo: Vec3, a_evaluating: bool) -> f32 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 let mut v4_: bool = false;
 let mut v5_: bool = false;
 let e6 = (*a_c).normal;
 let e7 = eq3(e6, a_n);
 if (!e7) {
 v0_ = ((a_flags & F_CURVE) != 0u32);
 } else {
 v0_ = true;
 }
 let e16 = v0_;
 if e16 {
 return 1.0f32;
 }
 let e18 = (a_n).dot(a_wo);
 let e19 = (a_n).dot(e6);
 let e21 = (*a_c).kind;
 if (e21 < K_GGX) {
 let e27 = (*a_c).kind;
 v1_ = (e27 != K_VELVET);
 } else {
 v1_ = false;
 }
 let e31 = v1_;
 if (((e18 * e19) * (e6).dot(a_wo)) < 0.0f32) {
 if (!a_evaluating) {
 v3_ = e31;
 } else {
 v3_ = true;
 }
 let e43 = v3_;
 v2_ = e43;
 } else {
 v2_ = false;
 }
 let e45 = v2_;
 if e45 {
 return 0.0f32;
 }
 if (!(!e31)) {
 v4_ = ((a_flags & F_BUMP) == 0u32);
 } else {
 v4_ = true;
 }
 let e56 = v4_;
 if e56 {
 return 1.0f32;
 }
 let e58 = rt::abs(e18);
 let e59 = rt::abs(e19);
 if (!(e59 >= 1.0f32)) {
 v5_ = (e58 >= 1.0f32);
 } else {
 v5_ = true;
 }
 let e68 = v5_;
 if e68 {
 return 1.0f32;
 }
 if (e58 < 1e-6f32) {
 return 0.0f32;
 }
 let e82 = smith_iso(true, rt::saturate((0.125f32 * ((1.0f32 / (e59 * e59)) - 1.0f32))), e58);
 return (1.0f32 / (1.0f32 + e82));
}
#[inline]
pub fn lcg(a_s: &mut u32) -> f32 {
 let e2 = (*a_s);
 (*a_s) = ((1103515245u32).wrapping_mul(e2)).wrapping_add(12345u32);
 let e6 = (*a_s);
 return (((e6) as f32) * 2.3283064e-10f32);
}
#[inline]
pub fn cos_th(a_w: Vec3) -> f32 {
 let e8 = safe_sqrt(((a_w.x * a_w.x) + (a_w.z * a_w.z)));
 return e8;
}
#[inline]
pub fn to_phi(a_g: f32, a_b: f32) -> f32 {
 if (a_b == 1.0f32) {
 return a_g;
 }
 return rt::atan2((a_b * rt::sin(a_g)), rt::cos(a_g));
}
#[inline]
pub fn phi_to_h(a_p: f32, a_b: f32, a_wi: Vec3) -> f32 {
 if (a_b == 1.0f32) {
 return (-rt::sin(a_p));
 }
 let e10 = rt::atan2(rt::sin(a_p), (a_b * rt::cos(a_p)));
 let e11 = cos_th(a_wi);
 return (((-(a_wi.z / e11)) * rt::sin(e10)) + ((a_b * (a_wi.x / e11)) * rt::cos(e10)));
}
#[inline]
pub fn h_to_gamma(a_h: f32, a_b: f32, a_wi: Vec3) -> f32 {
 if (a_b == 1.0f32) {
 return (-rt::asin(a_h));
 }
 return (rt::atan2(a_wi.z, ((-a_b) * a_wi.x)) - rt::acos((-a_h)));
}
#[inline]
pub fn dgamma_dh(a_wi: Vec3, a_g: f32, a_b: f32) -> f32 {
 if (a_b == 1.0f32) {
 let e7 = safe_div(1.0f32, rt::cos(a_g));
 return e7;
 }
 let e8 = cos_th(a_wi);
 let e20 = safe_div(1.0f32, (((a_wi.z / e8) * rt::cos(a_g)) + ((a_b * (a_wi.x / e8)) * rt::sin(a_g))));
 return e20;
}
#[inline]
pub fn hair_dir(a_theta: f32, a_g: f32, a_b: f32) -> Vec3 {
 let mut v0_sp: f32 = 0.0f32;
 let mut v1_cp: f32 = 0.0f32;
 let mut v2_: bool = false;
 v0_sp = rt::sin(a_g);
 v1_cp = rt::cos(a_g);
 if (a_b != 1.0f32) {
 let e11 = v1_cp;
 v2_ = (rt::abs(e11) >= 1e-6f32);
 } else {
 v2_ = false;
 }
 let e16 = v2_;
 if e16 {
 let e17 = v0_sp;
 let e18 = v1_cp;
 let e20 = (a_b * (e17 / e18));
 let e21 = v1_cp;
 let e22 = sign1(e21);
 v1_cp = (e22 / rt::sqrt(((e20 * e20) + 1.0f32)));
 let e28 = v1_cp;
 v0_sp = (e28 * e20);
 }
 let e30 = rt::cos(a_theta);
 let e31 = v0_sp;
 let e32 = (e31 * e30);
 let e33 = rt::sin(a_theta);
 let e34 = v1_cp;
 let e35 = (e34 * e30);
 return Vec3::new(e32, e33, e35);
}
#[inline]
pub fn arc(a_b: f32, a_g: f32) -> f32 {
 let e6 = sqr(rt::sin(a_g));
 return rt::sqrt((1.0f32 - ((1.0f32 - (a_b * a_b)) * e6)));
}
#[inline]
pub fn chord(a_a: f32, a_c: f32, a_b: f32) -> f32 {
 let e5 = (rt::sin(a_a) - rt::sin(a_c));
 let e9 = (a_b * (rt::cos(a_a) - rt::cos(a_c)));
 let e10 = Vec2::new(e5, e9);
 return rt::sqrt((e10).dot(e10));
}
#[inline]
pub fn huang_scale(a_mu: f32, a_rough: f32, a_ior: f32) -> f32 {
 let e3 = ior_z(a_ior);
 let e9 = table3(a_rough, a_mu, e3, (if (a_ior < 1.0f32) { T_INV_E } else { T_GLASS_E }));
 return (1.0f32 / e9);
}
#[inline]
pub fn sample_wh(a_rough: f32, a_wi: Vec3, a_wm: Vec3, a_r: Vec2) -> Vec3 {
 let e4 = frame(a_wm);
 let e7 = to_local3(a_wi, e4.x, e4.y, a_wm);
 let e8 = sample_vndf_ggx(e7, a_rough, a_rough, a_r);
 let e11 = to_world3(e8, e4.x, e4.y, a_wm);
 return e11;
}
#[inline]
pub fn sees(a_v: Vec3, a_m: Vec3, a_h: Vec3) -> bool {
 let mut v0_: bool = false;
 if ((a_v).dot(a_h) > 0.0f32) {
 v0_ = ((a_v).dot(a_m) > 0.0f32);
 } else {
 v0_ = false;
 }
 let e12 = v0_;
 return e12;
}
#[inline]
pub fn smith_out(a_a2: f32, a_ci: f32, a_co: f32) -> f32 {
 let e4 = smith_iso(true, a_a2, a_ci);
 let e10 = smith_iso(true, a_a2, a_co);
 return ((1.0f32 + e4) / ((1.0f32 + e4) + e10));
}
#[inline]
pub fn smith_both(a_a2: f32, a_ci: f32, a_co: f32) -> f32 {
 let e4 = smith_iso(true, a_a2, a_ci);
 let e8 = smith_iso(true, a_a2, a_co);
 return (1.0f32 / ((1.0f32 + e4) + e8));
}
#[inline]
pub fn huang_r(a_c: &Closure, a_wi: Vec3, a_wo: Vec3, a_h0: f32, a_h1: f32) -> f32 {
 let mut v0_sum: f32 = 0.0f32;
 let mut v1_i: u32 = 0u32;
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 let e7 = (*a_c).c1.x;
 if (e7 <= 0.0f32) {
 return 0.0f32;
 }
 let e12 = (*a_c).alpha_y;
 let e14 = unit((a_wi + a_wo));
 let e16 = (*a_c).alpha_x;
 let e17 = (e16 * e16);
 let e27 = (2u32).wrapping_mul(((rt::ceil((((a_h1 - a_h0) / (e16 * 0.7f32)) * 0.5f32))) as u32));
 let e30 = ((a_h1 - a_h0) / ((e27) as f32));
 'l1: loop { 'c1: {
   let e35 = v1_i;
   if (e35 <= e27) {
   } else {
   break 'l1;
   }
   let e37 = v1_i;
   let e41 = h_to_gamma((a_h0 + (((e37) as f32) * e30)), e12, a_wi);
   let e43 = (*a_c).param;
   let e44 = hair_dir(e43, e41, e12);
   let e45 = e44.x;
   let e46 = e44.z;
   let e48 = Vec3::new(e45, 0.0f32, e46);
   let e49 = sees(a_wi, e48, e14);
   if e49 {
   let e52 = sees(a_wo, e48, e14);
   v2_ = e52;
   } else {
   v2_ = false;
   }
   let e54 = v2_;
   if e54 {
   let e55 = v1_i;
   let e61 = v1_i;
   if (!(e61 == 0u32)) {
   let e67 = v1_i;
   v3_ = (e67 == e27);
   } else {
   v3_ = true;
   }
   let e70 = v3_;
   let e73 = dgamma_dh(a_wi, e41, e12);
   let e75 = (e44).dot(a_wi);
   let e76 = v0_sum;
   let e79 = dist_iso(true, e17, (e44).dot(e14));
   let e82 = smith_both(e17, e75, (e44).dot(a_wo));
   let e84 = arc(e12, e41);
   let e88 = (*a_c).ior;
   let e89 = huang_scale(e75, rt::sqrt(e16), e88);
   v0_sum = (e76 + ((((((if e70 { 0.5f32 } else { (((rt::imod(e55, 2u32)).wrapping_add(1u32)) as f32) }) * e73) * e79) * e82) * e84) * e89));
   }
 }
   let e93 = v1_i;
   v1_i = (e93).wrapping_add(1u32);
 }
 let e97 = (*a_c).c1.x;
 let e102 = (*a_c).ior;
 let e103 = fresnel_cos((a_wi).dot(e14), e102);
 let e105 = v0_sum;
 return ((((e97 * 0.25f32) * e103) * e105) * (0.6666667f32 * e30));
}
#[inline]
pub fn huang_beyond(a_t: f32, a_r: f32, a_a: Vec3) -> Vec3 {
 let e6 = rt::max((1.0f32 - a_r), 1e-5f32);
 let e14 = v3(1.0f32);
 return (((((((a_t * a_r) * a_r) * e6) * a_a) * a_a) * a_a) / (e14 - (a_a * (1.0f32 - e6))));
}
#[inline]
pub fn huang_residual(a_c: &Closure, a_wi: Vec3, a_wo: Vec3, a_h0: f32, a_h1: f32, a_rng: &mut u32) -> Vec3 {
 let mut v0_: bool = false;
 let mut v1_s2: Vec3 = Vec3::ZERO;
 let mut v2_s3: Vec3 = Vec3::ZERO;
 let mut v3_s4: Vec3 = Vec3::ZERO;
 let mut v4_i: u32 = 0u32;
 let mut v5_: bool = false;
 let mut v6_: bool = false;
 let mut v7_: bool = false;
 let mut v8_: bool = false;
 let mut v9_path: f32 = 0.0f32;
 let mut v10_: bool = false;
 let mut v11_wh2: Vec3 = Vec3::ZERO;
 let mut v12_: bool = false;
 let mut v13_: bool = false;
 let mut v14_: bool = false;
 let mut v15_wh3: Vec3 = Vec3::ZERO;
 let mut v16_: bool = false;
 let mut v17_: bool = false;
 let mut v18_: bool = false;
 let mut v19_: bool = false;
 let e8 = (*a_c).c1.y;
 let e11 = (*a_c).c1.z;
 if (e8 <= 0.0f32) {
 v0_ = (e11 <= 0.0f32);
 } else {
 v0_ = false;
 }
 let e19 = v0_;
 if e19 {
 let e21 = v3(0.0f32);
 return e21;
 }
 let e23 = (*a_c).alpha_y;
 let e25 = (*a_c).c0;
 let e27 = (*a_c).ior;
 let e29 = (1.0f32 / e27);
 let e31 = (*a_c).alpha_x;
 let e32 = (e31 * e31);
 let e33 = rt::sqrt(e31);
 let e35 = (*a_c).param;
 let e45 = (2u32).wrapping_mul(((rt::ceil((((a_h1 - a_h0) / (e31 * 0.8f32)) * 0.5f32))) as u32));
 let e48 = ((a_h1 - a_h0) / ((e45) as f32));
 let e50 = v3(0.0f32);
 v1_s2 = e50;
 let e53 = v3(0.0f32);
 v2_s3 = e53;
 let e56 = v3(0.0f32);
 v3_s4 = e56;
 'l1: loop { 'c1: {
   let e60 = v4_i;
   if (e60 <= e45) {
   } else {
   break 'l1;
   }
   let e62 = v4_i;
   let e66 = h_to_gamma((a_h0 + (((e62) as f32) * e48)), e23, a_wi);
   let e67 = hair_dir(e35, e66, e23);
   let e69 = hair_dir(0.0f32, e66, e23);
   let e70 = lcg(a_rng);
   let e71 = lcg(a_rng);
   let e73 = sample_wh(e31, a_wi, e67, Vec2::new(e70, e71));
   let e74 = (a_wi).dot(e73);
   if (!(e74 > 0.0f32)) {
   break 'c1;
   }
   let e78 = (a_wi).dot(e67);
   let e79 = fresnel_polar(e74, e27);
   let e80 = fresnel_avg(e79);
   let e82 = (1.0f32 - e80);
   let e83 = huang_scale(e78, e33, e27);
   let e85 = refract_cos(a_wi, e73, e79.cos_t, e29);
   let e88 = rt::atan2(e85.x, e85.z);
   let e89 = to_phi(e88, e23);
   let e92 = ((2.0f32 * e89) - e66);
   let e94 = hair_dir((-e35), e92, e23);
   let e96 = hair_dir(0.0f32, e92, e23);
   let e98 = ((-e85)).dot(e67);
   let e100 = ((-e85)).dot(e94);
   let e101 = smith_out(e32, e78, e98);
   let e102 = sees(a_wi, e67, e73);
   if (!(!e102)) {
   let e108 = sees((-e85), e67, e73);
   v5_ = (!e108);
   } else {
   v5_ = true;
   }
   let e111 = v5_;
   if (!e111) {
   let e115 = sees(a_wi, e69, e73);
   v6_ = (!e115);
   } else {
   v6_ = true;
   }
   let e118 = v6_;
   if (!e118) {
   let e123 = sees((-e85), e69, e73);
   v7_ = (!e123);
   } else {
   v7_ = true;
   }
   let e126 = v7_;
   if e126 {
   break 'c1;
   }
   let e127 = v4_i;
   let e133 = v4_i;
   if (!(e133 == 0u32)) {
   let e139 = v4_i;
   v8_ = (e139 == e45);
   } else {
   v8_ = true;
   }
   let e142 = v8_;
   let e145 = dgamma_dh(a_wi, e66, e23);
   let e146 = ((if e142 { 0.5f32 } else { (((rt::imod(e127, 2u32)).wrapping_add(1u32)) as f32) }) * e145);
   v9_path = 0.0f32;
   if (e23 == 1.0f32) {
   v9_path = (2.0f32 * rt::cos((e66 - e88)));
   } else {
   let e157 = chord(e66, (e92 + PI), e23);
   v9_path = (-e157);
   }
   let e159 = cos_th(e85);
   let e162 = v9_path;
   let e164 = rt::exp(((e25 / Vec3::splat(e159)) * e162));
   let e165 = huang_scale(e100, e33, e29);
   if (e8 > 0.0f32) {
   v10_ = ((a_wo).dot(e85) >= (e29 - 1e-5f32));
   } else {
   v10_ = false;
   }
   let e175 = v10_;
   if e175 {
   v11_wh2 = ((-e85) + (e29 * a_wo));
   let e180 = v11_wh2;
   let e181 = v11_wh2;
   let e185 = (1.0f32 / rt::sqrt((e180).dot(e181)));
   let e186 = v11_wh2;
   v11_wh2 = (e186 * e185);
   let e188 = v11_wh2;
   let e189 = (e94).dot(e188);
   if (e189 >= 0.0f32) {
   let e193 = v11_wh2;
   let e194 = ((-e85)).dot(e193);
   let e196 = v11_wh2;
   let e198 = fresnel_cos(e194, e29);
   let e206 = dist_iso(true, e32, e189);
   let e211 = smith_both(e32, e100, ((-a_wo)).dot(e94));
   let e220 = (((((((((((((e146 * e82) * e83) * ((1.0f32 - e198) * e165)) * e206) * e101) * e211) * e164) / Vec3::splat(e98)) * e78) * e194) * ((-a_wo)).dot(e196)) * e185) * e185);
   if (rt::abs(((e220.x + e220.y) + e220.z)) < 1e30f32) {
   let e229 = v1_s2;
   let e231 = arc(e23, e92);
   v1_s2 = (e229 + ((e8 * e220) * e231));
   }
   }
   }
   if (e11 > 0.0f32) {
   let e236 = lcg(a_rng);
   let e237 = lcg(a_rng);
   let e240 = sample_wh(e31, (-e85), e94, Vec2::new(e236, e237));
   let e242 = ((-e85)).dot(e240);
   if (!(e242 > 0.0f32)) {
   break 'c1;
   }
   let e246 = fresnel_cos(e242, e29);
   let e247 = mirror(e85, e240);
   let e248 = (-e247);
   if (((-e248)).dot(a_wo) < (e29 - 1e-5f32)) {
   let e254 = v3_s4;
   let e255 = huang_beyond(e82, e246, e164);
   v3_s4 = (e254 + (e146 * e255));
   break 'c1;
   }
   let e259 = sees((-e85), e94, e240);
   if (!(!e259)) {
   let e265 = sees((-e248), e94, e240);
   v12_ = (!e265);
   } else {
   v12_ = true;
   }
   let e268 = v12_;
   if (!e268) {
   let e273 = sees((-e85), e96, e240);
   v13_ = (!e273);
   } else {
   v13_ = true;
   }
   let e276 = v13_;
   if (!e276) {
   let e281 = sees((-e248), e96, e240);
   v14_ = (!e281);
   } else {
   v14_ = true;
   }
   let e284 = v14_;
   if e284 {
   break 'c1;
   }
   let e287 = rt::atan2(e248.x, e248.z);
   let e288 = to_phi(e88, e23);
   let e289 = to_phi(e287, e23);
   let e295 = ((e66 - (2.0f32 * (e288 - e289))) + PI);
   let e297 = hair_dir((-e35), e295, e23);
   let e299 = hair_dir(0.0f32, e295, e23);
   v15_wh3 = (e248 + (e29 * a_wo));
   let e303 = v15_wh3;
   let e304 = v15_wh3;
   let e308 = (1.0f32 / rt::sqrt((e303).dot(e304)));
   let e309 = v15_wh3;
   v15_wh3 = (e309 * e308);
   let e311 = v15_wh3;
   let e312 = (e297).dot(e311);
   if (!(e312 < 0.0f32)) {
   let e318 = v15_wh3;
   let e319 = sees(e248, e297, e318);
   v16_ = (!e319);
   } else {
   v16_ = true;
   }
   let e322 = v16_;
   if (!e322) {
   let e327 = v15_wh3;
   let e328 = sees((-a_wo), e297, e327);
   v17_ = (!e328);
   } else {
   v17_ = true;
   }
   let e331 = v17_;
   if (!e331) {
   let e335 = v15_wh3;
   let e336 = sees(e248, e299, e335);
   v18_ = (!e336);
   } else {
   v18_ = true;
   }
   let e339 = v18_;
   if (!e339) {
   let e344 = v15_wh3;
   let e345 = sees((-a_wo), e299, e344);
   v19_ = (!e345);
   } else {
   v19_ = true;
   }
   let e348 = v19_;
   if e348 {
   let e349 = v3_s4;
   let e350 = huang_beyond(e82, e246, e164);
   v3_s4 = (e349 + (e146 * e350));
   break 'c1;
   }
   let e353 = v15_wh3;
   let e354 = (e353).dot(e248);
   let e355 = v15_wh3;
   let e358 = (e297).dot(e248);
   let e359 = fresnel_cos(e354, e29);
   let e362 = huang_scale(e358, e33, e29);
   if (e23 == 1.0f32) {
   v9_path = ((-2.0f32) * rt::abs(rt::cos((e287 - e92))));
   } else {
   let e371 = chord(e295, e92, e23);
   v9_path = (-e371);
   }
   let e373 = cos_th(e248);
   let e376 = v9_path;
   let e380 = (e94).dot((-e248));
   let e387 = dist_iso(true, e32, e312);
   let e390 = smith_out(e32, e100, e380);
   let e394 = smith_both(e32, e358, (e297).dot((-a_wo)));
   let e406 = ((((((((((((((((((e146 * e82) * e83) * e246) * e165) * ((1.0f32 - e359) * e362)) * e387) * e101) * e390) * e394) * e164) * rt::exp(((e25 / Vec3::splat(e373)) * e376))) / Vec3::splat((e98 * e380))) * e78) * e100) * e354) * (e355).dot((-a_wo))) * e308) * e308);
   if (rt::abs(((e406.x + e406.y) + e406.z)) < 1e30f32) {
   let e415 = v2_s3;
   let e417 = arc(e23, e295);
   v2_s3 = (e415 + ((e11 * e406) * e417));
   }
   let e420 = v3_s4;
   let e421 = huang_beyond(e82, e246, e164);
   v3_s4 = (e420 + (e146 * e421));
   }
 }
   let e425 = v4_i;
   v4_i = (e425).wrapping_add(1u32);
 }
 let e428 = cos_th(a_wi);
 let e430 = cos_th(a_wo);
 let e433 = longitudinal(a_wi.y, e428, a_wo.y, e430, (4.0f32 * e31));
 let e434 = v1_s2;
 let e435 = v2_s3;
 let e439 = v3_s4;
 return (((((e434 + e435) * e29) * e29) + (((e439 * e433) / Vec3::splat(6.2831855f32)) * 0.63661975f32)) * (0.6666667f32 * e48));
}
#[inline]
pub fn huang_eval(a_c: &Closure, a_hit: &Hit, a_wo0: Vec3) -> BsdfEval {
 let mut v0_p: f32 = 0.0f32;
 let mut v1_h0: f32 = 0.0f32;
 let mut v2_h1: f32 = 0.0f32;
 let mut v3_dh: f32 = 2.0f32;
 let mut v4_rng: u32 = 0u32;
 let e4 = (*a_c).c3;
 let e6 = (*a_c).normal;
 let e8 = (*a_c).tangent;
 let e10 = (*a_c).c2;
 let e11 = to_local3(a_wo0, e6, e8, e10);
 let e13 = (*a_c).param;
 let e14 = rt::tan(e13);
 let e16 = v3(0.0f32);
 let e18 = BsdfEval { value: e16, pdf: 1.0f32 };
 let e21 = cos_th(e11);
 if (((e14 * e11.y) / e21) < (-1.0f32)) {
 return e18;
 }
 let e28 = cos_th(e4);
 let e31 = rt::max((((-e14) * e4.y) / e28), 0.0f32);
 if (!(e31 <= 1.0f32)) {
 return e18;
 }
 let e35 = rt::acos(e31);
 let e37 = (*a_c).film_thickness;
 let e39 = (*a_c).alpha_y;
 if (e39 != 1.0f32) {
 v0_p = rt::atan2(e4.x, e4.z);
 }
 let e47 = v0_p;
 let e49 = phi_to_h((e47 + e35), e39, e4);
 v1_h0 = e49;
 let e51 = v0_p;
 let e53 = phi_to_h((e51 - e35), e39, e4);
 v2_h1 = e53;
 let e58 = (*a_c).film_ior;
 if (e37 > e58) {
 let e62 = (*a_c).extra;
 let e64 = rt::max((-e37), (e62 - e58));
 let e66 = (*a_c).extra;
 let e68 = rt::min(e37, (e66 + e58));
 v3_dh = ((e68 - e64) / e37);
 let e71 = v1_h0;
 v1_h0 = rt::max(e71, e64);
 let e73 = v2_h1;
 v2_h1 = rt::min(e73, e68);
 }
 let e75 = v1_h0;
 v1_h0 = rt::max((e75 / e37), (-0.999f32));
 let e79 = v2_h1;
 v2_h1 = rt::min((e79 / e37), 0.999f32);
 let e83 = v1_h0;
 let e84 = v2_h1;
 if (!(e83 < e84)) {
 return e18;
 }
 let e88 = (*a_hit).seed;
 let e94 = hash2(e88, (rt::Bits::u32s(a_wo0.x) ^ rt::Bits::u32s(a_wo0.y)));
 v4_rng = e94;
 let e96 = cos_th(e4);
 let e97 = v3_dh;
 let e99 = v1_h0;
 let e100 = v2_h1;
 let e101 = huang_r(&*a_c, e4, e11, e99, e100);
 let e102 = v3(e101);
 let e103 = v1_h0;
 let e104 = v2_h1;
 let e105 = huang_residual(&*a_c, e4, e11, e103, e104, &mut v4_rng);
 let e108 = ((e102 + e105) / Vec3::splat((e96 * e97)));
 return BsdfEval { value: e108, pdf: 1.0f32 };
}
#[inline]
pub fn huang_sample(a_c: &Closure, a_hit: &Hit, a_r: Vec3) -> BsdfSample {
 let mut v0_rng: u32 = 0u32;
 let mut v1_: bool = false;
 let mut v2_er: f32 = 0.0f32;
 let mut v3_wtt: Vec3 = Vec3::ZERO;
 let mut v4_wtrt: Vec3 = Vec3::ZERO;
 let mut v5_wrest: Vec3 = Vec3::ZERO;
 let mut v6_ett: Vec3 = Vec3::ZERO;
 let mut v7_etrt: Vec3 = Vec3::ZERO;
 let mut v8_erest: Vec3 = Vec3::ZERO;
 let mut v9_: bool = false;
 let mut v10_: bool = false;
 let mut v11_path: f32 = 0.0f32;
 let mut v12_: bool = false;
 let mut v13_: bool = false;
 let mut v14_: bool = false;
 let mut v15_: bool = false;
 let mut v16_o: Vec3 = Vec3::ZERO;
 let mut v17_v: Vec3 = Vec3::ZERO;
 let e4 = (*a_c).c3;
 let e6 = (*a_c).alpha_y;
 let e8 = (*a_c).alpha_x;
 let e9 = (e8 * e8);
 let e10 = rt::sqrt(e8);
 let e12 = (*a_c).ior;
 let e14 = (1.0f32 / e12);
 let e16 = (*a_c).param;
 let e18 = (*a_hit).seed;
 let e24 = hash2(e18, (rt::Bits::u32s(a_r.x) ^ rt::Bits::u32s(a_r.y)));
 v0_rng = e24;
 let e26 = lcg(&mut v0_rng);
 let e27 = lcg(&mut v0_rng);
 let e28 = lcg(&mut v0_rng);
 let e29 = lcg(&mut v0_rng);
 let e30 = lcg(&mut v0_rng);
 let e37 = (*a_c).extra;
 let e39 = (*a_c).film_thickness;
 let e42 = (*a_c).film_thickness;
 let e44 = (*a_c).film_ior;
 let e47 = h_to_gamma((if (e42 > e44) { (e37 / e39) } else { ((a_r.y * 2.0f32) - 1.0f32) }), e6, e4);
 let e49 = hair_dir(0.0f32, e47, e6);
 let e52 = (e49.x * rt::cos(e16));
 let e53 = rt::sin(e16);
 let e56 = (e49.z * rt::cos(e16));
 let e57 = Vec3::new(e52, e53, e56);
 let e58 = (e57).dot(e4);
 if (!(e58 < 0.0f32)) {
 v1_ = ((e49).dot(e4) < 0.0f32);
 } else {
 v1_ = true;
 }
 let e68 = v1_;
 if e68 {
 let e69 = no_sample();
 return e69;
 }
 let e70 = a_r.z;
 let e72 = sample_wh(e8, e4, e57, Vec2::new(e70, e26));
 let e73 = mirror(e4, e72);
 let e74 = (-e73);
 let e75 = sees(e4, e49, e72);
 if (!e75) {
 let e77 = no_sample();
 return e77;
 }
 let e79 = fresnel_polar((e4).dot(e72), e12);
 let e80 = fresnel_avg(e79);
 let e81 = huang_scale(e58, e10, e12);
 let e84 = sees(e74, e49, e72);
 if e84 {
 let e87 = (*a_c).c1.x;
 let e91 = smith_out(e9, e58, (e57).dot(e74));
 v2_er = (((e87 * e80) * e81) * e91);
 }
 let e94 = refract_cos(e4, e72, e79.cos_t, e14);
 let e97 = rt::atan2(e94.x, e94.z);
 let e98 = to_phi(e97, e6);
 let e101 = ((2.0f32 * e98) - e47);
 let e103 = hair_dir((-e16), e101, e6);
 let e105 = hair_dir(0.0f32, e101, e6);
 let e108 = sample_wh(e8, (-e94), e103, Vec2::new(e27, e28));
 let e109 = mirror(e94, e108);
 let e110 = (-e109);
 let e112 = v3(0.0f32);
 v3_wtt = e112;
 let e115 = v3(0.0f32);
 v4_wtrt = e115;
 let e118 = v3(0.0f32);
 v5_wrest = e118;
 let e121 = v3(0.0f32);
 v6_ett = e121;
 let e124 = v3(0.0f32);
 v7_etrt = e124;
 let e127 = v3(0.0f32);
 v8_erest = e127;
 let e130 = ((-e94)).dot(e103);
 if (e130 > 0.0f32) {
 let e136 = sees((-e94), e49, e72);
 v9_ = e136;
 } else {
 v9_ = false;
 }
 let e138 = v9_;
 if e138 {
 let e142 = sees((-e94), e105, e108);
 v10_ = e142;
 } else {
 v10_ = false;
 }
 let e144 = v10_;
 if e144 {
 let e146 = (*a_c).c0;
 if (e6 == 1.0f32) {
 v11_path = (2.0f32 * rt::cos((e97 - e47)));
 } else {
 let e156 = chord(e47, (e101 + PI), e6);
 v11_path = (-e156);
 }
 let e158 = cos_th(e94);
 let e161 = v11_path;
 let e163 = rt::exp(((e146 / Vec3::splat(e158)) * e161));
 let e166 = fresnel_polar(((-e94)).dot(e108), e14);
 let e167 = fresnel_avg(e166);
 let e173 = smith_out(e9, e58, (e57).dot((-e94)));
 let e174 = (((1.0f32 - e80) * e81) * e173);
 let e176 = (1.0f32 - e167);
 let e177 = huang_scale(e130, e10, e14);
 let e180 = refract_cos((-e94), e108, e166.cos_t, e12);
 v3_wtt = e180;
 let e181 = v3_wtt;
 if ((e103).dot((-e181)) > 0.0f32) {
 v12_ = (e176 > 0.0f32);
 } else {
 v12_ = false;
 }
 let e191 = v12_;
 if e191 {
 let e194 = v3_wtt;
 let e196 = sees((-e194), e105, e108);
 v13_ = e196;
 } else {
 v13_ = false;
 }
 let e198 = v13_;
 if e198 {
 let e201 = (*a_c).c1.y;
 let e206 = v3_wtt;
 let e209 = smith_out(e9, e130, (e103).dot((-e206)));
 v6_ett = (((((e201 * e174) * e163) * e176) * e177) * e209);
 }
 let e213 = rt::atan2(e110.x, e110.z);
 let e214 = to_phi(e97, e6);
 let e215 = to_phi(e213, e6);
 let e221 = ((e47 - (2.0f32 * (e214 - e215))) + PI);
 let e223 = hair_dir((-e16), e221, e6);
 let e225 = sample_wh(e8, e110, e223, Vec2::new(e29, e30));
 let e227 = fresnel_polar((e110).dot(e225), e14);
 let e228 = fresnel_avg(e227);
 let e230 = refract_cos(e110, e225, e227.cos_t, e12);
 v4_wtrt = e230;
 let e231 = (e223).dot(e110);
 if (e231 > 0.0f32) {
 if (e6 == 1.0f32) {
 v11_path = ((-2.0f32) * rt::abs(rt::cos((e213 - e101))));
 } else {
 let e241 = chord(e101, e221, e6);
 v11_path = (-e241);
 }
 let e243 = cos_th(e110);
 let e246 = v11_path;
 let e248 = rt::exp(((e146 / Vec3::splat(e243)) * e246));
 let e253 = huang_scale(e231, e10, e14);
 let e257 = smith_out(e9, e130, (e103).dot((-e110)));
 let e258 = ((((((e174 * e167) * e177) * e163) * e248) * e253) * e257);
 let e260 = (1.0f32 - e228);
 let e261 = e223.x;
 let e262 = e223.z;
 let e264 = Vec3::new(e261, 0.0f32, e262);
 if (e260 > 0.0f32) {
 let e269 = sees(e110, e264, e225);
 v14_ = e269;
 } else {
 v14_ = false;
 }
 let e271 = v14_;
 if e271 {
 let e274 = v4_wtrt;
 let e276 = sees((-e274), e264, e225);
 v15_ = e276;
 } else {
 v15_ = false;
 }
 let e278 = v15_;
 if e278 {
 let e281 = (*a_c).c1.z;
 let e284 = v4_wtrt;
 let e287 = smith_out(e9, e231, (e223).dot((-e284)));
 v7_etrt = (((e281 * e258) * e260) * e287);
 }
 let e289 = lcg(&mut v0_rng);
 let e291 = rt::max(e289, 1e-5f32);
 let e304 = (1.0f32 + ((4.0f32 * e8) * rt::log((e291 + ((1.0f32 - e291) * rt::exp(((-0.5f32) / e8)))))));
 let e305 = lcg(&mut v0_rng);
 let e306 = lcg(&mut v0_rng);
 let e310 = sin_of_cos(e304);
 let e315 = cos_th(e4);
 let e317 = (((-e304) * e4.y) + ((e310 * rt::cos((TAU * e305))) * e315));
 let e318 = sin_of_cos(e317);
 let e322 = (rt::sin((TAU * e306)) * e318);
 let e326 = (rt::cos((TAU * e306)) * e318);
 v5_wrest = Vec3::new(e322, e317, e326);
 let e329 = rt::sqrt((e163 * e248));
 let e334 = rt::max((0.5f32 * (e176 + e260)), 1e-5f32);
 let e338 = v3(1.0f32);
 let e345 = mirror(e110, e225);
 let e348 = smith_out(e9, e231, (e223).dot((-e345)));
 v8_erest = (((e258 * e228) * ((e329 * e334) / (e338 - (e329 * (1.0f32 - e334))))) * e348);
 }
 }
 let e350 = v6_ett;
 let e351 = avg3(e350);
 let e352 = v7_etrt;
 let e353 = avg3(e352);
 let e354 = v8_erest;
 let e355 = avg3(e354);
 let e356 = v2_er;
 let e359 = (((e356 + e351) + e353) + e355);
 if (!(e359 > 0.0f32)) {
 let e363 = no_sample();
 return e363;
 }
 let e365 = (a_r.x * e359);
 v16_o = e74;
 let e367 = v3(e359);
 v17_v = e367;
 let e369 = v2_er;
 if (e365 >= e369) {
 let e371 = v2_er;
 if (e365 < (e371 + e351)) {
 let e374 = v3_wtt;
 v16_o = e374;
 let e375 = v6_ett;
 v17_v = ((e375 / Vec3::splat(e351)) * e359);
 } else {
 let e379 = v2_er;
 if (e365 < ((e379 + e351) + e353)) {
 let e383 = v4_wtrt;
 v16_o = e383;
 let e384 = v7_etrt;
 v17_v = ((e384 / Vec3::splat(e353)) * e359);
 } else {
 if (e355 <= 0.0f32) {
 let e390 = no_sample();
 return e390;
 }
 let e391 = v5_wrest;
 v16_o = e391;
 let e392 = v8_erest;
 v17_v = ((e392 / Vec3::splat(e355)) * e359);
 }
 }
 }
 let e396 = v16_o;
 let e398 = (*a_c).normal;
 let e400 = (*a_c).tangent;
 let e402 = (*a_c).c2;
 let e403 = to_world3(e396, e398, e400, e402);
 let e405 = v17_v;
 let e406 = Vec2::splat(e8);
 return BsdfSample { wo: e403, label: 10u32, value: e405, pdf: 1.0f32, roughness: e406, eta: 1.0f32, lobe: 0u32 };
}
#[inline]
pub fn huang_albedo(a_c: &Closure) -> Vec3 {
 let e2 = (*a_c).extra;
 let e4 = (*a_c).extra;
 let e5 = sin_of_cos(e4);
 let e7 = Vec3::new(e2, 0.0f32, e5);
 let e9 = (*a_c).c3;
 let e12 = (*a_c).ior;
 let e13 = fresnel_polar((e7).dot(e9), e12);
 let e14 = fresnel_avg(e13);
 let e16 = (*a_c).c3;
 let e19 = (*a_c).ior;
 let e22 = refract_cos(e16, e7, e13.cos_t, (1.0f32 / e19));
 let e24 = (*a_c).c0;
 let e36 = rt::exp((((2.0f32 * e24) * e13.cos_t) / Vec3::splat((1.0f32 - (e22.y * e22.y)))));
 let e41 = v3(e14);
 let e44 = v3(1.0f32);
 let e47 = safe_div3(((e36 - ((2.0f32 * e14) * e36)) + e41), (e44 - (e14 * e36)));
 return e47;
}
#[inline]
pub fn xen_bsdf_eval(a_c: &Closure, a_hit: &Hit, a_n: Vec3, a_wo: Vec3) -> BsdfEval {
 let mut v0_r: BsdfEval = NO_EVAL;
 let mut v1_: bool = false;
 let e5 = (*a_hit).flags;
 let e7 = bump_shadow(&*a_c, e5, a_n, a_wo, true);
 if (e7 == 0.0f32) {
 return NO_EVAL;
 }
 let e12 = (*a_hit).incoming;
 let e16 = (*a_c).normal;
 let e18 = (*a_c).kind;
 's1: { match e18 {
    1 => {
    let e23 = (rt::max((e16).dot(a_wo), 0.0f32) * INV_PI);
    let e24 = v3(e23);
    v0_r = BsdfEval { value: e24, pdf: e23 };
    }
    2 => {
    let e26 = oren_eval(&*a_c, e12, a_wo);
    v0_r = e26;
    }
    3 => {
    let e32 = (rt::max((-(e16).dot(a_wo)), 0.0f32) * INV_PI);
    let e33 = v3(e32);
    v0_r = BsdfEval { value: e33, pdf: e32 };
    }
    4 => {
    let e35 = mirror(e12, e16);
    let e36 = oren_eval(&*a_c, e35, a_wo);
    v0_r = e36;
    }
    5 => {
    let e37 = sheen_eval(&*a_c, a_wo);
    v0_r = e37;
    }
    6 => {
    let e38 = velvet_value(&*a_c, e12, a_wo);
    if (e38 > 0.0f32) {
    let e41 = v3(e38);
    v0_r = BsdfEval { value: e41, pdf: 0.15915494f32 };
    }
    }
    7 => {
    let e44 = (e16).dot(a_wo);
    if (e44 >= 0.0f32) {
    let e47 = toon_eval(&*a_c, e44);
    v0_r = e47;
    }
    }
    10 | 11 | 12 | 13 | 14 | 15 => {
    let e48 = microfacet_eval(&*a_c, e12, a_wo);
    v0_r = e48;
    }
    16 => {
    let e49 = mirror(e12, e16);
    let e50 = microfacet_eval(&*a_c, e49, a_wo);
    v0_r = e50;
    }
    17 => {
    let e51 = shirley_eval(&*a_c, e12, a_wo);
    v0_r = e51;
    }
    18 => {
    let e52 = (e16).dot(e12);
    if (e52 > 0.0f32) {
    v1_ = ((e16).dot(a_wo) > 0.0f32);
    } else {
    v1_ = false;
    }
    let e61 = v1_;
    if e61 {
    let e67 = toon_eval(&*a_c, ((((2.0f32 * e52) * e16) - e12)).dot(a_wo));
    v0_r = e67;
    }
    }
    20 | 21 => {
    let e68 = hair_eval(&*a_c, e12, a_wo);
    v0_r = e68;
    }
    22 => {
    let e69 = chiang_eval(&*a_c, e12, a_wo);
    v0_r = e69;
    }
    23 => {
    let e70 = huang_eval(&*a_c, &*a_hit, a_wo);
    v0_r = e70;
    }
    _ => {
    }
 } }
 let e72 = v0_r.value;
 v0_r.value = (e72 * e7);
 let e74 = v0_r;
 return e74;
}
#[inline]
pub fn with_eval(a_wo: Vec3, a_label: u32, a_e: BsdfEval) -> BsdfSample {
 if (a_e.pdf == 0.0f32) {
 let e6 = no_sample();
 return e6;
 }
 let e7 = a_e.value;
 let e8 = a_e.pdf;
 let e10 = Vec2::splat(1.0f32);
 return BsdfSample { wo: a_wo, label: a_label, value: e7, pdf: e8, roughness: e10, eta: 1.0f32, lobe: 0u32 };
}
#[inline]
pub fn xen_bsdf_sample(a_c: &Closure, a_hit: &Hit, a_n: Vec3, a_r: Vec3) -> BsdfSample {
 let mut v0_ng: Vec3 = Vec3::ZERO;
 let mut v1_s: BsdfSample = BsdfSample::default();
 let mut v2_: bool = false;
 let e5 = (*a_hit).incoming;
 let e7 = (*a_c).normal;
 let e9 = (*a_hit).ng;
 v0_ng = e9;
 let e12 = (*a_hit).flags;
 if ((e12 & F_CURVE) != 0u32) {
 v0_ng = e7;
 }
 let e17 = no_sample();
 v1_s = e17;
 let e20 = (*a_c).kind;
 's1: { match e20 {
    1 => {
    let e22 = sample_hemisphere(e7, Vec2::new(a_r.x, a_r.y));
    let e23 = v0_ng;
    if ((e23).dot(Vec3::new(e22.x, e22.y, e22.z)) > 0.0f32) {
    let e31 = v3(e22.w);
    let e32 = e22.w;
    let e34 = with_eval(Vec3::new(e22.x, e22.y, e22.z), 6u32, BsdfEval { value: e31, pdf: e32 });
    v1_s = e34;
    }
    }
    2 => {
    let e36 = sample_hemisphere(e7, Vec2::new(a_r.x, a_r.y));
    let e37 = v0_ng;
    if ((e37).dot(Vec3::new(e36.x, e36.y, e36.z)) > 0.0f32) {
    let e45 = oren_eval(&*a_c, e5, Vec3::new(e36.x, e36.y, e36.z));
    let e46 = with_eval(Vec3::new(e36.x, e36.y, e36.z), 6u32, e45);
    v1_s = e46;
    }
    }
    3 => {
    let e49 = sample_hemisphere((-e7), Vec2::new(a_r.x, a_r.y));
    let e50 = v0_ng;
    if ((e50).dot(Vec3::new(e49.x, e49.y, e49.z)) < 0.0f32) {
    let e58 = v3(e49.w);
    let e59 = e49.w;
    let e61 = with_eval(Vec3::new(e49.x, e49.y, e49.z), 5u32, BsdfEval { value: e58, pdf: e59 });
    v1_s = e61;
    }
    }
    4 => {
    let e63 = sample_hemisphere(e7, Vec2::new(a_r.x, a_r.y));
    let e64 = v0_ng;
    if ((e64).dot(Vec3::new(e63.x, e63.y, e63.z)) < 0.0f32) {
    let e71 = mirror(e5, e7);
    let e73 = oren_eval(&*a_c, e71, Vec3::new(e63.x, e63.y, e63.z));
    let e74 = with_eval(Vec3::new(e63.x, e63.y, e63.z), 5u32, e73);
    v1_s = e74;
    }
    }
    5 => {
    let e76 = sample_disk(Vec2::new(a_r.x, a_r.y));
    let e80 = safe_sqrt((1.0f32 - (e76).dot(e76)));
    let e83 = (*a_c).extra;
    let e85 = (e76.x - (e80 * e83));
    let e86 = e76.y;
    let e88 = (*a_c).param;
    let e89 = (e80 * e88);
    let e91 = unit(Vec3::new(e85, e86, e89));
    let e93 = (*a_c).c0;
    let e95 = (*a_c).c1;
    let e96 = to_world3(e91, e93, e95, e7);
    let e97 = v0_ng;
    if ((e97).dot(e96) > 0.0f32) {
    let e102 = sheen_eval(&*a_c, e96);
    let e103 = with_eval(e96, 6u32, e102);
    v1_s = e103;
    }
    }
    6 => {
    let e105 = sample_disk(Vec2::new(a_r.x, a_r.y));
    let e108 = (1.0f32 - (e105).dot(e105));
    let e111 = safe_sqrt((e108 + 1.0f32));
    let e112 = (e105 * e111);
    let e113 = frame(e7);
    let e122 = (((e112.x * e113.x) + (e112.y * e113.y)) + (e108 * e7));
    let e123 = v0_ng;
    if ((e123).dot(e122) > 0.0f32) {
    let e127 = velvet_value(&*a_c, e5, e122);
    if (e127 > 0.0f32) {
    let e131 = v3(e127);
    let e134 = with_eval(e122, 6u32, BsdfEval { value: e131, pdf: 0.15915494f32 });
    v1_s = e134;
    }
    }
    }
    7 => {
    let e136 = toon_dir(&*a_c, e7, Vec2::new(a_r.x, a_r.y));
    let e137 = v0_ng;
    if ((e137).dot(e136) > 0.0f32) {
    let e143 = toon_eval(&*a_c, (e7).dot(e136));
    let e144 = with_eval(e136, 6u32, e143);
    v1_s = e144;
    }
    }
    10 | 11 | 12 | 13 | 14 | 15 => {
    let e145 = v0_ng;
    let e146 = microfacet_sample(&*a_c, e145, e5, a_r);
    v1_s = e146;
    }
    16 => {
    let e147 = is_mirror(&*a_c);
    if e147 {
    let e148 = (-e5);
    let e151 = v3(1000000.0f32);
    let e153 = Vec2::splat(0.0f32);
    v1_s = BsdfSample { wo: e148, label: 17u32, value: e151, pdf: 1000000.0f32, roughness: e153, eta: 1.0f32, lobe: 0u32 };
    } else {
    let e158 = v0_ng;
    let e160 = mirror(e5, e7);
    let e161 = microfacet_sample(&*a_c, (-e158), e160, a_r);
    v1_s = e161;
    let e163 = v1_s.label;
    if (e163 != 0u32) {
    v1_s.label = 9u32;
    }
    }
    }
    17 => {
    if ((e7).dot(e5) > 0.0f32) {
    let e172 = shirley_half(&*a_c, Vec2::new(a_r.x, a_r.y));
    let e177 = (((2.0f32 * (e172).dot(e5)) * e172) - e5);
    let e178 = v0_ng;
    if ((e178).dot(e177) >= 0.0f32) {
    let e183 = (*a_c).alpha_x;
    let e185 = (*a_c).alpha_y;
    if (rt::max(e183, e185) <= 0.0001f32) {
    let e191 = v3(1000000.0f32);
    let e193 = Vec2::splat(0.0f32);
    v1_s = BsdfSample { wo: e177, label: 18u32, value: e191, pdf: 1000000.0f32, roughness: e193, eta: 1.0f32, lobe: 0u32 };
    } else {
    let e199 = shirley_eval(&*a_c, e5, e177);
    let e200 = with_eval(e177, 10u32, e199);
    v1_s = e200;
    let e203 = (*a_c).alpha_x;
    let e205 = (*a_c).alpha_y;
    v1_s.roughness = Vec2::new(e203, e205);
    }
    }
    }
    }
    18 => {
    let e207 = (e7).dot(e5);
    if (e207 > 0.0f32) {
    let e213 = (((2.0f32 * e207) * e7) - e5);
    let e215 = toon_dir(&*a_c, e213, Vec2::new(a_r.x, a_r.y));
    let e216 = v0_ng;
    if ((e216).dot(e215) > 0.0f32) {
    v2_ = ((e7).dot(e215) > 0.0f32);
    } else {
    v2_ = false;
    }
    let e226 = v2_;
    if e226 {
    let e229 = toon_eval(&*a_c, (e213).dot(e215));
    let e230 = with_eval(e215, 10u32, e229);
    v1_s = e230;
    }
    }
    }
    20 | 21 => {
    let e232 = hair_sample(&*a_c, e5, Vec2::new(a_r.x, a_r.y));
    v1_s = e232;
    }
    22 => {
    let e233 = chiang_sample(&*a_c, e5, a_r);
    v1_s = e233;
    }
    23 => {
    let e234 = huang_sample(&*a_c, &*a_hit, a_r);
    v1_s = e234;
    }
    30 => {
    let e235 = (-e5);
    let e238 = v3(1000000.0f32);
    let e240 = Vec2::splat(0.0f32);
    v1_s = BsdfSample { wo: e235, label: 33u32, value: e238, pdf: 1000000.0f32, roughness: e240, eta: 1.0f32, lobe: 0u32 };
    }
    31 => {
    let e246 = (*a_c).c1;
    let e249 = v3(1000000.0f32);
    let e251 = Vec2::splat(0.0f32);
    v1_s = BsdfSample { wo: e246, label: 65u32, value: e249, pdf: 1000000.0f32, roughness: e251, eta: 1.0f32, lobe: 0u32 };
    }
    _ => {
    }
 } }
 let e257 = v1_s.label;
 if ((e257 & 2u32) != 0u32) {
 let e263 = v1_s.value;
 let e265 = (*a_hit).flags;
 let e267 = v1_s.wo;
 let e269 = bump_shadow(&*a_c, e265, a_n, e267, false);
 v1_s.value = (e263 * e269);
 }
 let e271 = v1_s;
 return e271;
}
#[inline]
pub fn xen_bsdf_albedo(a_c: &Closure, a_hit: &Hit, a_reflection: bool, a_transmission: bool) -> Vec3 {
 let e5 = (*a_c).weight;
 let e7 = (*a_c).kind;
 let e8 = is_microfacet(e7);
 if e8 {
 let e10 = (*a_hit).incoming;
 let e11 = microfacet_albedo(&*a_c, e10, a_reflection, a_transmission);
 return (e5 * e11);
 }
 if (e7 == K_CHIANG) {
 let e16 = (*a_hit).incoming;
 let e18 = (*a_c).tangent;
 let e20 = sin_of_cos((e16).dot(e18));
 let e22 = (*a_c).c0;
 let e26 = (*a_c).alpha_x;
 let e27 = hair_roughness_scale(e26);
 let e31 = (*a_c).extra;
 let e32 = sin_of_cos(e31);
 let e35 = (*a_c).ior;
 let e36 = fresnel_cos((e20 * e32), e35);
 let e37 = v3(e36);
 return (e5 * (rt::exp(((-rt::sqrt(e22)) * e27)) + e37));
 }
 if (e7 == K_HUANG) {
 let e42 = huang_albedo(&*a_c);
 return (e5 * e42);
 }
 return e5;
}
#[inline]
pub fn xen_bsdf_eval_all(a_cl: &Closures, a_hit: &Hit, a_wo: Vec3, a_skip: u32) -> BsdfEval {
 let mut v0_sum: BsdfEval = NO_EVAL;
 let mut v1_total: f32 = 0.0f32;
 let mut v2_i: u32 = 0u32;
 let mut v3_c: Closure = Closure::default();
 let mut v4_: bool = false;
 let e9 = (*a_cl).count;
 let e13 = (*a_cl).normal;
 'l1: loop { 'c1: {
   let e16 = v2_i;
   if (e16 < rt::min(e9, XEN_MAX_CLOSURES)) {
   } else {
   break 'l1;
   }
   let e19 = v2_i;
   let e21 = (*a_cl).list[e19 as usize];
   v3_c = e21;
   let e23 = v1_total;
   let e25 = v3_c.sample_weight;
   v1_total = (e23 + e25);
   let e27 = v2_i;
   if (!(e27 == a_skip)) {
   let e33 = v3_c.kind;
   v4_ = (e33 >= K_TRANSPARENT);
   } else {
   v4_ = true;
   }
   let e37 = v4_;
   if e37 {
   break 'c1;
   }
   let e38 = xen_bsdf_eval(&v3_c, &*a_hit, e13, a_wo);
   if (e38.pdf != 0.0f32) {
   let e43 = v0_sum.value;
   let e46 = v3_c.weight;
   v0_sum.value = (e43 + (e38.value * e46));
   let e50 = v0_sum.pdf;
   let e53 = v3_c.sample_weight;
   v0_sum.pdf = (e50 + (e38.pdf * e53));
   }
 }
   let e57 = v2_i;
   v2_i = (e57).wrapping_add(1u32);
 }
 let e59 = v1_total;
 if (e59 > 0.0f32) {
 let e63 = v0_sum.pdf;
 let e64 = v1_total;
 v0_sum.pdf = (e63 / e64);
 }
 let e66 = v0_sum;
 return e66;
}
#[inline]
pub fn xen_bsdf_sample_all(a_cl: &Closures, a_hit: &Hit, a_r: Vec3) -> BsdfSample {
 let mut v0_total: f32 = 0.0f32;
 let mut v1_all: f32 = 0.0f32;
 let mut v2_i: u32 = 0u32;
 let mut v3_sum: f32 = 0.0f32;
 let mut v4_pick: u32 = 0u32;
 let mut v5_z: f32 = 0.0f32;
 let mut v6_i: u32 = 0u32;
 let mut v7_c: Closure = Closure::default();
 let mut v8_s: BsdfSample = BsdfSample::default();
 let mut v9_: bool = false;
 let mut v10_i: u32 = 0u32;
 let mut v11_d: Closure = Closure::default();
 let e8 = (*a_cl).count;
 let e10 = rt::min(e8, XEN_MAX_CLOSURES);
 let e12 = (*a_cl).normal;
 'l1: loop { 'c1: {
   let e15 = v2_i;
   if (e15 < e10) {
   } else {
   break 'l1;
   }
   let e18 = v2_i;
   let e21 = (*a_cl).list[e18 as usize].sample_weight;
   let e22 = v1_all;
   v1_all = (e22 + e21);
   let e25 = v2_i;
   let e28 = (*a_cl).list[e25 as usize].kind;
   if (e28 < K_BSSRDF) {
   let e31 = v0_total;
   v0_total = (e31 + e21);
   }
 }
   let e34 = v2_i;
   v2_i = (e34).wrapping_add(1u32);
 }
 let e36 = v0_total;
 if (e36 <= 0.0f32) {
 let e39 = no_sample();
 return e39;
 }
 let e41 = v0_total;
 let e42 = (a_r.z * e41);
 'l2: loop { 'c2: {
   let e51 = v6_i;
   if (e51 < e10) {
   } else {
   break 'l2;
   }
   let e54 = v6_i;
   let e57 = (*a_cl).list[e54 as usize].kind;
   if (e57 >= K_BSSRDF) {
   break 'c2;
   }
   let e61 = v6_i;
   let e64 = (*a_cl).list[e61 as usize].sample_weight;
   let e65 = v6_i;
   v4_pick = e65;
   let e66 = v3_sum;
   v5_z = rt::saturate(((e42 - e66) / rt::max(e64, 1e-38f32)));
   let e72 = v3_sum;
   if (e42 < (e72 + e64)) {
   break 'l2;
   }
   let e75 = v3_sum;
   v3_sum = (e75 + e64);
 }
   let e78 = v6_i;
   v6_i = (e78).wrapping_add(1u32);
 }
 let e81 = v4_pick;
 let e83 = (*a_cl).list[e81 as usize];
 v7_c = e83;
 let e85 = Vec2::new(a_r.x, a_r.y);
 let e86 = v5_z;
 let e88 = rt::min(e86, 0.99999994f32);
 let e90 = xen_bsdf_sample(&v7_c, &*a_hit, e12, Vec3::new((e85).x, (e85).y, e88));
 v8_s = e90;
 let e93 = v4_pick;
 v8_s.lobe = e93;
 let e95 = v8_s.label;
 if (e95 == 0u32) {
 let e98 = v8_s;
 return e98;
 }
 let e100 = v8_s.value;
 let e102 = v7_c.weight;
 v8_s.value = (e100 * e102);
 let e105 = v8_s.pdf;
 let e107 = v7_c.sample_weight;
 v8_s.pdf = (e105 * e107);
 let e110 = v8_s.label;
 if ((e110 & 112u32) == 0u32) {
 v9_ = (e10 > 1u32);
 } else {
 v9_ = false;
 }
 let e120 = v9_;
 if e120 {
 'l3: loop { 'c3: {
   let e123 = v10_i;
   if (e123 < e10) {
   } else {
   break 'l3;
   }
   let e125 = v10_i;
   let e126 = v4_pick;
   if (e125 == e126) {
   break 'c3;
   }
   let e129 = v10_i;
   let e131 = (*a_cl).list[e129 as usize];
   v11_d = e131;
   let e134 = v11_d.kind;
   if (e134 >= K_TRANSPARENT) {
   break 'c3;
   }
   let e138 = v8_s.wo;
   let e139 = xen_bsdf_eval(&v11_d, &*a_hit, e12, e138);
   if (e139.pdf != 0.0f32) {
   let e144 = v8_s.value;
   let e147 = v11_d.weight;
   v8_s.value = (e144 + (e139.value * e147));
   let e151 = v8_s.pdf;
   let e154 = v11_d.sample_weight;
   v8_s.pdf = (e151 + (e139.pdf * e154));
   }
 }
   let e158 = v10_i;
   v10_i = (e158).wrapping_add(1u32);
 }
 }
 let e161 = v8_s.pdf;
 let e162 = v1_all;
 v8_s.pdf = (e161 / e162);
 let e164 = v8_s;
 return e164;
}
#[inline]
pub fn node_normal(a_out: &Closures, a_n: Vec3) -> Vec3 {
 let e3 = (*a_out).normal;
 let e4 = safe_normalize_or(a_n, e3);
 return e4;
}
#[inline]
pub fn spec_normal(a_hit: &Hit, a_n: Vec3) -> Vec3 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let e3 = (*a_hit).ng;
 let e5 = (*a_hit).flags;
 if (!((e5 & F_BUMP) == 0u32)) {
 let e14 = (*a_hit).flags;
 v0_ = ((e14 & F_CURVE) != 0u32);
 } else {
 v0_ = true;
 }
 let e20 = v0_;
 if (!e20) {
 let e24 = eq3(e3, a_n);
 v1_ = e24;
 } else {
 v1_ = true;
 }
 let e26 = v1_;
 if e26 {
 return a_n;
 }
 let e28 = (*a_hit).incoming;
 let e29 = (e28).dot(e3);
 let e33 = rt::min((0.9f32 * e29), 0.01f32);
 if ((e3).dot((((2.0f32 * (a_n).dot(e28)) * a_n) - e28)) >= e33) {
 return a_n;
 }
 let e44 = safe_normalize_or((a_n - ((a_n).dot(e3) * e3)), a_n);
 let e45 = (e28).dot(e44);
 let e48 = ((e45 * e45) + (e29 * e29));
 let e52 = (2.0f32 * (e48 + (e29 * e33)));
 let e54 = sqr((e33 + e29));
 let e60 = safe_sqrt(((e52 * e52) - ((4.0f32 * e48) * e54)));
 let e68 = ((0.25f32 * (e52 + (if (e45 < 0.0f32) { e60 } else { (-e60) }))) / e48);
 let e71 = safe_sqrt((1.0f32 - e68));
 let e73 = safe_sqrt(e68);
 return ((e71 * e44) + (e73 * e3));
}
#[inline]
pub fn blank(a_kind: u32, a_weight: Vec3, a_n: Vec3) -> Closure {
 let e4 = v3(0.0f32);
 let e5 = rt::max(a_weight, e4);
 let e6 = avg3(e5);
 let e8 = v3(0.0f32);
 let e10 = v3(0.0f32);
 let e12 = v3(0.0f32);
 let e14 = v3(0.0f32);
 let e16 = v3(0.0f32);
 return Closure { weight: e5, kind: a_kind, normal: a_n, sample_weight: e6, tangent: e8, alpha_x: 0.0f32, c0: e10, alpha_y: 0.0f32, c1: e12, ior: 1.0f32, c2: e14, energy_scale: 1.0f32, c3: e16, param: 0.0f32, film_thickness: 0.0f32, film_ior: 0.0f32, fresnel: 0u32, extra: 0.0f32 };
}
#[inline]
pub fn room(a_out: &Closures, a_weight: Vec3) -> bool {
 let mut v0_: bool = false;
 let e3 = (*a_out).count;
 if (e3 < XEN_MAX_CLOSURES) {
 let e9 = v3(0.0f32);
 let e11 = avg3(rt::max(a_weight, e9));
 v0_ = (e11 >= WEIGHT_CUTOFF);
 } else {
 v0_ = false;
 }
 let e15 = v0_;
 return e15;
}
#[inline]
pub fn push(a_out: &mut Closures, a_c: Closure, a_flags: u32) {
 let e4 = (*a_out).count;
 if (e4 < XEN_MAX_CLOSURES) {
 (*a_out).list[e4 as usize] = a_c;
 (*a_out).count = (e4).wrapping_add(1u32);
 let e13 = (*a_out).flags;
 (*a_out).flags = (e13 | a_flags);
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn layer_under(a_albedo: Vec3, a_w: Vec3) -> Vec3 {
 let e2 = safe_div3(a_albedo, a_w);
 let e3 = max3(e2);
 return (a_w * rt::saturate((1.0f32 - e3)));
}
#[inline]
pub fn add_transparent(a_out: &mut Closures, a_hit: &Hit, a_w: Vec3) {
 let mut v0_i: u32 = 0u32;
 let mut v1_c: Closure = Closure::default();
 let e3 = avg3(a_w);
 let e4 = rt::abs(e3);
 if (!(e4 >= WEIGHT_CUTOFF)) {
 return ;
 }
 let e9 = (*a_out).transparent;
 (*a_out).transparent = (e9 + a_w);
 let e12 = (*a_out).count;
 'l1: loop { 'c1: {
   let e17 = v0_i;
   if (e17 < rt::min(e12, XEN_MAX_CLOSURES)) {
   } else {
   break 'l1;
   }
   let e20 = v0_i;
   let e23 = (*a_out).list[e20 as usize].kind;
   if (e23 == K_TRANSPARENT) {
   let e27 = v0_i;
   let e30 = (*a_out).list[e27 as usize].weight;
   (*a_out).list[e27 as usize].weight = (e30 + a_w);
   let e33 = v0_i;
   let e36 = (*a_out).list[e33 as usize].sample_weight;
   (*a_out).list[e33 as usize].sample_weight = (e36 + e4);
   return ;
   }
 }
   let e39 = v0_i;
   v0_i = (e39).wrapping_add(1u32);
 }
 let e43 = (*a_out).normal;
 let e44 = blank(K_TRANSPARENT, a_w, e43);
 v1_c = e44;
 v1_c.weight = a_w;
 v1_c.sample_weight = e4;
 let e48 = v1_c;
 push(a_out, e48, 17u32);
 return ;
}
#[inline]
pub fn add_diffuse(a_out: &mut Closures, a_hit: &Hit, a_n: Vec3, a_w: Vec3, a_roughness: f32, a_color: Vec3) {
 let mut v0_c: Closure = Closure::default();
 let e6 = room(&*a_out, a_w);
 if (!e6) {
 return ;
 }
 let e9 = blank(K_DIFFUSE, a_w, a_n);
 v0_c = e9;
 if (a_roughness >= 1e-5f32) {
 v0_c.kind = K_OREN_NAYAR;
 let e16 = (*a_hit).incoming;
 oren_setup(&mut v0_c, a_color, (a_n).dot(e16), a_roughness);
 }
 let e18 = v0_c;
 push(a_out, e18, 3u32);
 return ;
}
#[inline]
pub fn add_translucent(a_out: &mut Closures, a_n: Vec3, a_w: Vec3) {
 let e3 = room(&*a_out, a_w);
 if e3 {
 let e5 = blank(K_TRANSLUCENT, a_w, a_n);
 push(a_out, e5, 7u32);
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn mf_flags(a_c: &Closure) -> u32 {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let e4 = is_mirror(&*a_c);
 let e10 = (*a_c).kind;
 let e11 = is_glass(e10);
 if (!e11) {
 let e16 = (*a_c).kind;
 let e17 = is_refraction(e16);
 v0_ = e17;
 } else {
 v0_ = true;
 }
 let e19 = v0_;
 if (!e19) {
 let e24 = (*a_c).kind;
 v1_ = (e24 == K_THIN_GLASS);
 } else {
 v1_ = true;
 }
 let e28 = v1_;
 return ((1u32 | (if e4 { 0u32 } else { 2u32 })) | (if e28 { 4u32 } else { 0u32 }));
}
#[inline]
pub fn clamp_alpha(a_c: &mut Closure) {
 let e3 = (*a_c).alpha_x;
 (*a_c).alpha_x = rt::saturate(e3);
 let e7 = (*a_c).alpha_y;
 (*a_c).alpha_y = rt::saturate(e7);
 return ;
}
#[inline]
pub fn mf_weigh(a_c: &mut Closure, a_wi: Vec3) {
 let e3 = (*a_c).sample_weight;
 let e6 = microfacet_albedo(&*a_c, a_wi, true, true);
 let e7 = avg3(e6);
 (*a_c).sample_weight = (e3 * e7);
 return ;
}
#[inline]
pub fn schlick_setup(a_c: &mut Closure, a_wi: Vec3, a_multi: bool) {
 let mut v0_fss: Vec3 = Vec3::ZERO;
 let mut v1_s: f32 = 0.0f32;
 (*a_c).fresnel = 3u32;
 let e7 = (*a_c).c0;
 (*a_c).c0 = rt::saturate(e7);
 mf_weigh(a_c, a_wi);
 if (!a_multi) {
 return ;
 }
 let e11 = (*a_c).c3;
 v0_fss = e11;
 let e13 = v0_fss;
 let e14 = is_zero3(e13);
 if e14 {
 let e17 = (*a_c).param;
 if (e17 < 0.0f32) {
 let e21 = (*a_c).ior;
 let e22 = f0_of_ior(e21);
 let e24 = (*a_c).ior;
 let e25 = dielectric_fss(e24);
 v1_s = rt::saturate(((e25 - e22) / (1.0f32 - e22)));
 } else {
 v1_s = (2.0f32 / (((e17 + 3.0f32) * e17) + 2.0f32));
 }
 let e39 = (*a_c).c2;
 let e41 = (*a_c).c0;
 let e43 = (*a_c).c1;
 let e44 = v1_s;
 let e45 = lerp3(e41, e43, e44);
 v0_fss = (e39 * e45);
 }
 let e47 = v0_fss;
 preserve_energy(a_c, a_wi, e47);
 return ;
}
#[inline]
pub fn f82_setup(a_c: &mut Closure, a_wi: Vec3, a_tint: Vec3, a_multi: bool) {
 (*a_c).fresnel = 4u32;
 let e7 = v3(1.0f32);
 let e8 = eq3(a_tint, e7);
 if e8 {
 let e11 = v3(0.0f32);
 (*a_c).c1 = e11;
 } else {
 let e15 = (*a_c).c0;
 let e17 = v3(1.0f32);
 let e19 = lerp3(e15, e17, F82_5);
 let e22 = v3(1.0f32);
 (*a_c).c1 = ((F82_K * e19) * (e22 - a_tint));
 }
 mf_weigh(a_c, a_wi);
 if a_multi {
 let e26 = (*a_c).c0;
 let e28 = (*a_c).c1;
 let e29 = f82_fss(e26, e28);
 preserve_energy(a_c, a_wi, e29);
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn add_sheen(a_out: &mut Closures, a_hit: &Hit, a_n: Vec3, a_w: Vec3, a_roughness: f32) -> Vec3 {
 let mut v0_c: Closure = Closure::default();
 let mut v1_: bool = false;
 let e5 = room(&*a_out, a_w);
 if (!e5) {
 let e8 = v3(0.0f32);
 return e8;
 }
 let e10 = blank(K_SHEEN, a_w, a_n);
 v0_c = e10;
 let e14 = rt::clamp(a_roughness, 0.001f32, 1.0f32);
 let e16 = (*a_hit).incoming;
 let e17 = frame_safe(a_n, e16);
 let e19 = (*a_hit).incoming;
 let e20 = (a_n).dot(e19);
 let e24 = table2(e20, e14, T_SHEEN, 32u32, 32u32);
 let e28 = table2(e20, e14, 20243u32, 32u32, 32u32);
 if (!(rt::abs(e24) < 1e-5f32)) {
 v1_ = (e28 < 1e-5f32);
 } else {
 v1_ = true;
 }
 let e38 = v1_;
 if e38 {
 let e40 = v3(0.0f32);
 return e40;
 }
 v0_c.c0 = e17.x;
 v0_c.c1 = e17.y;
 v0_c.param = e24;
 let e50 = table2(e20, e14, 19219u32, 32u32, 32u32);
 v0_c.extra = e50;
 v0_c.alpha_x = e14;
 v0_c.alpha_y = e14;
 let e54 = v0_c.weight;
 v0_c.weight = (e54 * e28);
 let e57 = v0_c.sample_weight;
 v0_c.sample_weight = (e57 * e28);
 let e59 = v0_c;
 push(a_out, e59, 3u32);
 let e62 = v0_c.weight;
 return e62;
}
#[inline]
pub fn thin_sheet(a_refl: bool, a_refr: bool, a_rt: Vec3, a_tt: Vec3, a_thickness: f32, a_film: f32, a_ior: f32, a_ci: f32) -> Sheet {
 let mut v0_: bool = false;
 let mut v1_q: Fres = Fres::default();
 let mut v2_c: Vec3 = Vec3::ZERO;
 let e9 = v3(0.0f32);
 let e11 = v3(1.0f32);
 let e12 = (if a_refl { e11 } else { e9 });
 let e14 = v3(0.0f32);
 let e16 = v3(1.0f32);
 let e17 = (if a_refr { e16 } else { e14 });
 let e18 = f0_of_ior(a_ior);
 let e19 = (e18 * a_rt);
 let e21 = v3(1.0f32);
 let e23 = schlick(e19, e21, e12, e17, (-a_ior), a_thickness, a_film, a_ior, a_ci);
 let e25 = is_zero3(e23.r);
 if e25 {
 let e29 = is_zero3(e23.t);
 v0_ = e29;
 } else {
 v0_ = false;
 }
 let e31 = v0_;
 if e31 {
 let e33 = v3(0.0f32);
 let e35 = v3(0.0f32);
 return Sheet { r: e33, t: e35 };
 }
 v1_q = e23;
 if (a_thickness > FILM_CUTOFF) {
 let e41 = v3(1.0f32);
 let e48 = schlick(e19, e41, e12, e17, (-a_ior), a_thickness, (a_film / a_ior), (1.0f32 / a_ior), (-e23.cos_t));
 v1_q = e48;
 }
 let e50 = v3(0.0f32);
 v2_c = e50;
 if (e23.cos_t != 0.0f32) {
 let e57 = ((-1.0f32) / e23.cos_t);
 let e59 = safe_pow(a_tt.x, e57);
 let e61 = safe_pow(a_tt.y, e57);
 let e63 = safe_pow(a_tt.z, e57);
 v2_c = Vec3::new(e59, e61, e63);
 }
 let e65 = v2_c;
 let e69 = v1_q.t;
 let e72 = v3(1.0f32);
 let e74 = v1_q.r;
 let e75 = v2_c;
 let e77 = sqr3((e74 * e75));
 let e79 = safe_div3(((e65 * e23.t) * e69), (e72 - e77));
 let e82 = v1_q.r;
 let e84 = v2_c;
 let e86 = (e23.r + ((e79 * e82) * e84));
 return Sheet { r: e86, t: e79 };
}
#[inline]
pub fn dipole_alpha(a_rd: f32, a_k: f32) -> f32 {
 let mut v0_a: f32 = 0.0f32;
 let mut v1_b: f32 = 1.0f32;
 let mut v2_m: f32 = 0.0f32;
 let mut v3_i: i32 = 0i32;
 if (a_rd < 0.0001f32) {
 return 0.0f32;
 }
 if (a_rd >= 0.995f32) {
 return 0.999999f32;
 }
 'l1: loop { 'c1: {
   let e16 = v3_i;
   if (e16 < 12i32) {
   } else {
   break 'l1;
   }
   let e19 = v0_a;
   let e20 = v1_b;
   v2_m = (0.5f32 * (e19 + e20));
   let e24 = v2_m;
   let e29 = rt::sqrt((3.0f32 * (1.0f32 - e24)));
   let e30 = v2_m;
   if ((((0.5f32 * e30) * (1.0f32 + rt::exp(((-a_k) * e29)))) * rt::exp((-e29))) < a_rd) {
   let e43 = v2_m;
   v0_a = e43;
   } else {
   let e44 = v2_m;
   v1_b = e44;
   }
 }
   let e46 = v3_i;
   v3_i = (e46).wrapping_add(1i32);
 }
 let e48 = v2_m;
 return e48;
}
#[inline]
pub fn add_subsurface(a_out: &mut Closures, a_hit: &Hit, a_kind: u32, a_n: Vec3, a_w0: Vec3, a_radius0: Vec3, a_albedo: Vec3, a_roughness: f32, a_ior0: f32, a_anisotropy: f32) {
 let mut v0_c: Closure = Closure::default();
 let mut v1_r: Vec3 = Vec3::ZERO;
 let mut v2_diffuse: Vec3 = Vec3::ZERO;
 let mut v3_left: f32 = 3.0f32;
 let mut v4_: bool = false;
 let mut v5_: bool = false;
 let e11 = v3(0.0f32);
 let e12 = rt::max(a_w0, e11);
 let e13 = room(&*a_out, e12);
 if (!e13) {
 return ;
 }
 let e15 = blank(a_kind, e12, a_n);
 v0_c = e15;
 let e19 = rt::clamp(a_ior0, 1.01f32, 3.8f32);
 v0_c.param = rt::clamp(a_anisotropy, (-0.99f32), (if (a_kind == 41u32) { 0.99f32 } else { 0.9f32 }));
 v0_c.ior = e19;
 v0_c.c1 = a_albedo;
 v0_c.alpha_x = (if (a_kind == 42u32) { 1.0f32 } else { a_roughness });
 v1_r = a_radius0;
 let e37 = v3(0.0f32);
 v2_diffuse = e37;
 if (a_kind == 40u32) {
 let e46 = (*a_hit).diffuse_depth;
 v4_ = (e46 > 0u32);
 } else {
 v4_ = false;
 }
 let e50 = v4_;
 if e50 {
 v3_left = 0.0f32;
 v2_diffuse = e12;
 } else {
 let e53 = v1_r.x;
 if (e53 < 1e-8f32) {
 v2_diffuse.x = e12.x;
 v0_c.weight.x = 0.0f32;
 v1_r.x = 0.0f32;
 let e63 = v3_left;
 v3_left = (e63 - 1.0f32);
 }
 let e67 = v1_r.y;
 if (e67 < 1e-8f32) {
 v2_diffuse.y = e12.y;
 v0_c.weight.y = 0.0f32;
 v1_r.y = 0.0f32;
 let e77 = v3_left;
 v3_left = (e77 - 1.0f32);
 }
 let e81 = v1_r.z;
 if (e81 < 1e-8f32) {
 v2_diffuse.z = e12.z;
 v0_c.weight.z = 0.0f32;
 v1_r.z = 0.0f32;
 let e91 = v3_left;
 v3_left = (e91 - 1.0f32);
 }
 }
 let e94 = v3_left;
 if (e94 < 3.0f32) {
 let e97 = v2_diffuse;
 let e100 = v3(0.0f32);
 add_diffuse(a_out, &*a_hit, a_n, e97, 0.0f32, e100);
 }
 let e101 = v3_left;
 if (e101 > 0.0f32) {
 let e106 = v0_c.weight;
 let e107 = avg3(e106);
 let e108 = v3_left;
 v0_c.sample_weight = (e107 * e108);
 if (!(a_kind == 40u32)) {
 v5_ = (a_kind == 43u32);
 } else {
 v5_ = true;
 }
 let e118 = v5_;
 if e118 {
 let e119 = v1_r;
 v1_r = (e119 * 0.07957747f32);
 } else {
 if (a_kind == 42u32) {
 let e125 = (1.0f32 / e19);
 let e135 = (((e125 * (((-1.44f32) * e125) + 0.71f32)) + 0.668f32) + (0.0636f32 * e19));
 let e142 = ((1.3333334f32 * (1.0f32 + e135)) / (1.0f32 - e135));
 let e143 = v1_r;
 let e145 = v3(1.0f32);
 let e147 = dipole_alpha(a_albedo.x, e142);
 let e149 = dipole_alpha(a_albedo.y, e142);
 let e151 = dipole_alpha(a_albedo.z, e142);
 v1_r = (e143 * rt::sqrt((3.0f32 * (e145 - Vec3::new(e147, e149, e151)))));
 }
 }
 let e159 = v1_r;
 v0_c.c0 = e159;
 let e160 = v0_c;
 push(a_out, e160, 8u32);
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn c_emission(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_strength: f32) {
 let e6 = ((a_color * a_strength) * a_w);
 let e7 = is_zero3(e6);
 if e7 {
 return ;
 }
 let e9 = (*a_out).emission;
 (*a_out).emission = (e9 + e6);
 let e12 = (*a_out).flags;
 (*a_out).flags = (e12 | 32u32);
 return ;
}
#[inline]
pub fn c_holdout(a_out: &mut Closures, a_hit: &Hit, a_w: f32) {
 if (a_w == 0.0f32) {
 return ;
 }
 let e6 = (*a_out).holdout;
 let e7 = v3(a_w);
 (*a_out).holdout = (e6 + e7);
 let e10 = (*a_out).flags;
 (*a_out).flags = (e10 | 64u32);
 return ;
}
#[inline]
pub fn c_transparent(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3) {
 if (a_w != 0.0f32) {
 add_transparent(a_out, &*a_hit, (a_color * a_w));
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn c_portal(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_position: Vec3, a_direction: Vec3) {
 let mut v0_c: Closure = Closure::default();
 let e6 = (a_color * a_w);
 let e7 = avg3(e6);
 let e8 = rt::abs(e7);
 if (!(e8 >= WEIGHT_CUTOFF)) {
 return ;
 }
 let e13 = (*a_out).transparent;
 (*a_out).transparent = (e13 + e6);
 let e17 = (*a_out).normal;
 let e18 = blank(K_PORTAL, e6, e17);
 v0_c = e18;
 v0_c.sample_weight = e8;
 v0_c.c0 = a_position;
 let e22 = is_zero3(a_direction);
 if e22 {
 let e25 = (*a_hit).incoming;
 v0_c.c1 = (-e25);
 } else {
 let e28 = safe_normalize(a_direction);
 v0_c.c1 = e28;
 }
 let e29 = v0_c;
 push(a_out, e29, 129u32);
 return ;
}
#[inline]
pub fn c_diffuse(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_roughness: f32, a_n: Vec3) {
 let e6 = node_normal(&*a_out, a_n);
 add_diffuse(a_out, &*a_hit, e6, (a_color * a_w), a_roughness, a_color);
 return ;
}
#[inline]
pub fn c_translucent(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_n: Vec3) {
 let e5 = node_normal(&*a_out, a_n);
 let e6 = spec_normal(&*a_hit, e5);
 add_translucent(a_out, e6, (a_color * a_w));
 return ;
}
#[inline]
pub fn c_sheen(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_roughness: f32, a_n0: Vec3, a_velvet: bool) {
 let mut v0_c: Closure = Closure::default();
 let e7 = node_normal(&*a_out, a_n0);
 let e8 = (a_color * a_w);
 if (!a_velvet) {
 let e11 = add_sheen(a_out, &*a_hit, e7, e8, rt::saturate(a_roughness));
 return ;
 }
 let e12 = room(&*a_out, e8);
 if (!e12) {
 return ;
 }
 let e15 = blank(K_VELVET, e8, e7);
 v0_c = e15;
 let e19 = rt::max(rt::saturate(a_roughness), 0.01f32);
 v0_c.param = (1.0f32 / (e19 * e19));
 let e24 = v0_c;
 push(a_out, e24, 3u32);
 return ;
}
#[inline]
pub fn c_toon(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_size: f32, a_smooth_: f32, a_n: Vec3, a_glossy: bool) {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_c: Closure = Closure::default();
 let e8 = (a_color * a_w);
 let e9 = room(&*a_out, e8);
 if (!(!e9)) {
 if a_glossy {
 let e17 = (*a_hit).flags;
 v1_ = ((e17 & NO_REFL) != 0u32);
 } else {
 v1_ = false;
 }
 let e23 = v1_;
 v0_ = e23;
 } else {
 v0_ = true;
 }
 let e25 = v0_;
 if e25 {
 return ;
 }
 let e29 = node_normal(&*a_out, a_n);
 let e30 = blank((if a_glossy { K_GLOSSY_TOON } else { K_DIFFUSE_TOON }), e8, e29);
 v2_c = e30;
 v2_c.param = ((rt::clamp(a_size, 1e-5f32, 1.0f32) * PI) * 0.5f32);
 v2_c.extra = ((rt::saturate(a_smooth_) * PI) * 0.5f32);
 let e46 = v2_c;
 push(a_out, e46, 3u32);
 return ;
}
#[inline]
pub fn c_glossy(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_roughness: f32, a_anisotropy: f32, a_rotation: f32, a_n: Vec3, a_tangent: Vec3, a_distribution: u32) {
 let mut v0_: bool = false;
 let mut v1_c: Closure = Closure::default();
 let e10 = (a_color * a_w);
 let e12 = (*a_hit).flags;
 if (!((e12 & NO_REFL) != 0u32)) {
 let e20 = room(&*a_out, e10);
 v0_ = (!e20);
 } else {
 v0_ = true;
 }
 let e23 = v0_;
 if e23 {
 return ;
 }
 let e25 = node_normal(&*a_out, a_n);
 let e26 = spec_normal(&*a_hit, e25);
 let e27 = blank(K_GGX, e10, e26);
 v1_c = e27;
 let e30 = sqr(rt::saturate(a_roughness));
 let e33 = rt::clamp(a_anisotropy, (-0.99f32), 0.99f32);
 v1_c.alpha_x = e30;
 v1_c.alpha_y = e30;
 if (rt::abs(e33) > 0.0001f32) {
 v1_c.tangent = a_tangent;
 if (a_rotation != 0.0f32) {
 let e44 = v1_c.normal;
 let e47 = rotate_axis(a_tangent, e44, (a_rotation * TAU));
 v1_c.tangent = e47;
 }
 if (e33 < 0.0f32) {
 v1_c.alpha_x = (e30 / (1.0f32 + e33));
 v1_c.alpha_y = (e30 * (1.0f32 + e33));
 } else {
 v1_c.alpha_x = (e30 * (1.0f32 - e33));
 v1_c.alpha_y = (e30 / (1.0f32 - e33));
 }
 }
 if (a_distribution == 3u32) {
 v1_c.kind = K_ASHIKHMIN_SHIRLEY;
 let e72 = v1_c.alpha_x;
 v1_c.alpha_x = rt::clamp(e72, 0.0001f32, 1.0f32);
 let e78 = v1_c.alpha_y;
 v1_c.alpha_y = rt::clamp(e78, 0.0001f32, 1.0f32);
 let e82 = v1_c;
 push(a_out, e82, 3u32);
 return ;
 }
 clamp_alpha(&mut v1_c);
 if (a_distribution == 2u32) {
 v1_c.kind = K_BECKMANN;
 }
 if (a_distribution == 1u32) {
 let e91 = (*a_hit).incoming;
 let e93 = v3(0.0f32);
 preserve_energy(&mut v1_c, e91, rt::max(a_color, e93));
 }
 let e95 = v1_c;
 let e96 = mf_flags(&v1_c);
 push(a_out, e95, e96);
 return ;
}
#[inline]
pub fn c_refraction(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_roughness: f32, a_ior: f32, a_n: Vec3, a_beckmann: bool) {
 let mut v0_: bool = false;
 let mut v1_c: Closure = Closure::default();
 let e8 = (a_color * a_w);
 let e10 = (*a_hit).flags;
 if (!((e10 & NO_REFR) != 0u32)) {
 let e18 = room(&*a_out, e8);
 v0_ = (!e18);
 } else {
 v0_ = true;
 }
 let e21 = v0_;
 if e21 {
 return ;
 }
 let e25 = node_normal(&*a_out, a_n);
 let e26 = spec_normal(&*a_hit, e25);
 let e27 = blank((if a_beckmann { K_BECKMANN_REFRACTION } else { K_GGX_REFRACTION }), e8, e26);
 v1_c = e27;
 let e30 = rt::max(a_ior, 1e-5f32);
 let e35 = (*a_hit).flags;
 v1_c.ior = (if ((e35 & F_BACK) != 0u32) { (1.0f32 / e30) } else { e30 });
 v1_c.alpha_x = rt::saturate((a_roughness * a_roughness));
 let e46 = v1_c.alpha_x;
 v1_c.alpha_y = e46;
 let e47 = v1_c;
 let e48 = mf_flags(&v1_c);
 push(a_out, e47, e48);
 return ;
}
#[inline]
pub fn c_glass(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color0: Vec3, a_roughness: f32, a_ior0: f32, a_n: Vec3, a_thickness: f32, a_film: f32, a_distribution: u32) {
 let mut v0_: bool = false;
 let mut v1_: bool = false;
 let mut v2_c: Closure = Closure::default();
 let e11 = (*a_hit).flags;
 if ((e11 & NO_REFL) != 0u32) {
 v0_ = ((e11 & NO_REFR) != 0u32);
 } else {
 v0_ = false;
 }
 let e23 = v0_;
 if (!e23) {
 let e27 = v3(a_w);
 let e28 = room(&*a_out, e27);
 v1_ = (!e28);
 } else {
 v1_ = true;
 }
 let e31 = v1_;
 if e31 {
 return ;
 }
 let e37 = v3(a_w);
 let e38 = node_normal(&*a_out, a_n);
 let e39 = spec_normal(&*a_hit, e38);
 let e40 = blank((if (a_distribution == 2u32) { K_BECKMANN_GLASS } else { K_GGX_GLASS }), e37, e39);
 v2_c = e40;
 let e43 = rt::max(a_ior0, 1e-5f32);
 let e47 = ((e11 & F_BACK) != 0u32);
 let e49 = v3(0.0f32);
 let e50 = rt::max(a_color0, e49);
 v2_c.ior = (if e47 { (1.0f32 / e43) } else { e43 });
 let e57 = sqr(rt::saturate(a_roughness));
 v2_c.alpha_x = e57;
 let e60 = v2_c.alpha_x;
 v2_c.alpha_y = e60;
 let e62 = f0_of_ior(e43);
 let e63 = v3(e62);
 v2_c.c0 = e63;
 let e66 = v3(1.0f32);
 v2_c.c1 = e66;
 v2_c.param = (-e43);
 if ((e11 & NO_REFL) == 0u32) {
 v2_c.c2 = e50;
 }
 if ((e11 & NO_REFR) == 0u32) {
 v2_c.c3 = e50;
 }
 v2_c.film_thickness = a_thickness;
 v2_c.film_ior = rt::max(a_film, 1e-5f32);
 if e47 {
 let e84 = v2_c.film_ior;
 v2_c.film_ior = (e84 / e43);
 }
 let e87 = (*a_hit).incoming;
 schlick_setup(&mut v2_c, e87, (a_distribution == 1u32));
 let e90 = v2_c;
 let e91 = mf_flags(&v2_c);
 push(a_out, e90, e91);
 return ;
}
#[inline]
pub fn c_metallic(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_base: Vec3, a_edge: Vec3, a_roughness: f32, a_anisotropy: f32, a_rotation: f32, a_n0: Vec3, a_tangent: Vec3, a_thickness: f32, a_film: f32, a_distribution: u32, a_physical: bool) {
 let mut v0_: bool = false;
 let mut v1_c: Closure = Closure::default();
 let e15 = (*a_hit).flags;
 if (!((e15 & NO_REFL) != 0u32)) {
 let e23 = v3(a_w);
 let e24 = room(&*a_out, e23);
 v0_ = (!e24);
 } else {
 v0_ = true;
 }
 let e27 = v0_;
 if e27 {
 return ;
 }
 let e28 = node_normal(&*a_out, a_n0);
 let e30 = v3(a_w);
 let e31 = spec_normal(&*a_hit, e28);
 let e32 = blank(K_GGX, e30, e31);
 v1_c = e32;
 let e35 = sqr(rt::saturate(a_roughness));
 let e36 = rt::saturate(a_anisotropy);
 v1_c.alpha_x = e35;
 v1_c.alpha_y = e35;
 if (e36 > 0.0f32) {
 let e45 = rt::sqrt((1.0f32 - (e36 * 0.9f32)));
 v1_c.alpha_x = (e35 / e45);
 v1_c.alpha_y = (e35 * e45);
 v1_c.tangent = a_tangent;
 if (a_rotation != 0.0f32) {
 let e56 = rotate_axis(a_tangent, e28, (a_rotation * TAU));
 v1_c.tangent = e56;
 }
 }
 v1_c.film_thickness = rt::max(a_thickness, 1e-5f32);
 v1_c.film_ior = rt::max(a_film, 1e-5f32);
 clamp_alpha(&mut v1_c);
 if (a_distribution == 2u32) {
 v1_c.kind = K_BECKMANN;
 }
 let e68 = (*a_hit).incoming;
 let e70 = (a_distribution == 1u32);
 if a_physical {
 v1_c.fresnel = 2u32;
 let e75 = v3(0.0f32);
 v1_c.c0 = rt::max(a_base, e75);
 let e79 = v3(0.0f32);
 v1_c.c1 = rt::max(a_edge, e79);
 mf_weigh(&mut v1_c, e68);
 if e70 {
 let e83 = v1_c.c0;
 let e85 = v1_c.c1;
 let e86 = fresnel_conductor(1.0f32, e83, e85);
 let e89 = v1_c.c0;
 let e91 = v1_c.c1;
 let e92 = fresnel_conductor(0.14285715f32, e89, e91);
 let e93 = f82_b(e86, e92);
 let e94 = f82_fss(e86, e93);
 preserve_energy(&mut v1_c, e68, rt::saturate(e94));
 }
 } else {
 v1_c.c0 = rt::saturate(a_base);
 f82_setup(&mut v1_c, e68, rt::saturate(a_edge), e70);
 }
 let e99 = v1_c;
 let e100 = mf_flags(&v1_c);
 push(a_out, e99, e100);
 return ;
}
#[inline]
pub fn c_subsurface(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_scale: f32, a_radius: Vec3, a_ior: f32, a_roughness: f32, a_anisotropy: f32, a_n: Vec3, a_kind: u32) {
 let e11 = node_normal(&*a_out, a_n);
 let e12 = spec_normal(&*a_hit, e11);
 let e16 = v3(0.0f32);
 add_subsurface(a_out, &*a_hit, a_kind, e12, (a_color * a_w), rt::max((a_radius * a_scale), e16), a_color, rt::saturate(a_roughness), a_ior, a_anisotropy);
 return ;
}
#[inline]
pub fn c_hair(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_offset_: f32, a_ru: f32, a_rv: f32, a_tangent: Vec3, a_has_tangent: bool, a_transmission: bool) {
 let mut v0_c: Closure = Closure::default();
 let e10 = (a_color * a_w);
 let e11 = room(&*a_out, e10);
 if (!e11) {
 return ;
 }
 let e17 = (*a_out).normal;
 let e18 = spec_normal(&*a_hit, e17);
 let e19 = blank((if a_transmission { K_HAIR_T } else { K_HAIR_R }), e10, e18);
 v0_c = e19;
 v0_c.param = (-a_offset_);
 v0_c.alpha_x = rt::clamp(a_ru, 0.001f32, 1.0f32);
 v0_c.alpha_y = rt::clamp(a_rv, 0.001f32, 1.0f32);
 if a_has_tangent {
 let e32 = unit(a_tangent);
 v0_c.tangent = e32;
 } else {
 let e34 = (*a_hit).flags;
 if ((e34 & F_CURVE) == 0u32) {
 let e41 = (*a_hit).dpdv;
 let e42 = unit(e41);
 v0_c.tangent = e42;
 v0_c.param = 0.0f32;
 } else {
 let e47 = (*a_hit).dpdu;
 let e48 = unit(e47);
 v0_c.tangent = e48;
 }
 }
 let e49 = v0_c;
 push(a_out, e49, (if a_transmission { 7u32 } else { 3u32 }));
 return ;
}
#[inline]
pub fn n_hair_sigma(a_mode: u32, a_color: Vec3, a_melanin0: f32, a_redness: f32, a_tint: Vec3, a_absorption: Vec3, a_radial: f32, a_random_color: f32, a_random: f32) -> Vec3 {
 if (a_mode == 0u32) {
 return a_absorption;
 }
 let e11 = hair_roughness_scale(a_radial);
 if (a_mode == 2u32) {
 let e15 = v3(1e-38f32);
 let e19 = (rt::log(rt::max(a_color, e15)) / Vec3::splat(e11));
 return (e19 * e19);
 }
 let e35 = (-rt::log(rt::max((1.0f32 - (a_melanin0 * (1.0f32 + ((2.0f32 * (a_random - 0.5f32)) * rt::saturate(a_random_color))))), 0.0001f32)));
 let e37 = v3(1e-38f32);
 let e41 = (rt::log(rt::max(a_tint, e37)) / Vec3::splat(e11));
 return ((((e35 * (1.0f32 - a_redness)) * Vec3::new(0.506f32, 0.841f32, 1.653f32)) + ((e35 * a_redness) * Vec3::new(0.343f32, 0.733f32, 1.924f32))) + (e41 * e41));
}
#[inline]
pub fn pow20(a_a: f32) -> f32 {
 let e1 = (a_a * a_a);
 let e2 = (e1 * e1);
 let e3 = (e2 * e2);
 return ((e3 * e3) * e2);
}
#[inline]
pub fn c_hair_chiang(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_sigma: Vec3, a_roughness: f32, a_radial: f32, a_coat: f32, a_ior: f32, a_offset_: f32) {
 let mut v0_c: Closure = Closure::default();
 let e9 = v3(a_w);
 let e10 = room(&*a_out, e9);
 if (!e10) {
 return ;
 }
 let e13 = v3(a_w);
 let e15 = v3(0.0f32);
 let e16 = blank(K_CHIANG, e13, e15);
 v0_c = e16;
 let e20 = rt::clamp(a_roughness, 0.001f32, 1.0f32);
 let e23 = rt::clamp(a_radial, 0.001f32, 1.0f32);
 let e30 = rt::clamp(((1.0f32 - rt::saturate(a_coat)) * e20), 0.001f32, 1.0f32);
 let e38 = pow20(e20);
 let e42 = sqr((((0.726f32 * e20) + ((0.812f32 * e20) * e20)) + (3.7f32 * e38)));
 v0_c.alpha_x = e42;
 let e50 = pow20(e23);
 v0_c.alpha_y = ((((0.265f32 * e23) + ((1.194f32 * e23) * e23)) + (((5.372f32 * e50) * e23) * e23)) * 0.62665707f32);
 let e65 = pow20(e30);
 let e69 = sqr((((0.726f32 * e30) + ((0.812f32 * e30) * e30)) + (3.7f32 * e65)));
 v0_c.energy_scale = e69;
 let e71 = (*a_hit).dpdu;
 let e72 = safe_normalize(e71);
 let e74 = (*a_hit).incoming;
 let e76 = safe_normalize((e72).cross(e74));
 let e78 = safe_normalize((e72).cross(e76));
 v0_c.tangent = e72;
 v0_c.normal = e76;
 v0_c.c0 = a_sigma;
 v0_c.ior = a_ior;
 v0_c.param = (-a_offset_);
 let e86 = (*a_hit).flags;
 if ((e86 & F_CURVE) != 0u32) {
 let e93 = (*a_hit).v;
 v0_c.extra = (-e93);
 } else {
 let e97 = (*a_hit).ng;
 v0_c.extra = rt::clamp(((e97).cross(e72)).dot(e78), (-1.0f32), 1.0f32);
 }
 let e103 = v0_c;
 push(a_out, e103, 7u32);
 return ;
}
#[inline]
pub fn c_hair_huang(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_sigma: Vec3, a_roughness: f32, a_ior: f32, a_offset_: f32, a_aspect: f32, a_lobes: Vec3, a_thickness: f32) {
 let mut v0_: bool = false;
 let mut v1_c: Closure = Closure::default();
 let mut v2_x: Vec3 = Vec3::ZERO;
 let mut v3_: bool = false;
 let mut v4_: bool = false;
 let mut v5_: bool = false;
 let e11 = v3(0.0f32);
 let e12 = rt::max(a_lobes, e11);
 let e13 = v3(a_w);
 let e14 = room(&*a_out, e13);
 if (!(!e14)) {
 let e19 = is_zero3(e12);
 v0_ = e19;
 } else {
 v0_ = true;
 }
 let e21 = v0_;
 if e21 {
 return ;
 }
 let e23 = v3(a_w);
 let e25 = v3(0.0f32);
 let e26 = blank(K_HUANG, e23, e25);
 v1_c = e26;
 let e29 = (*a_hit).incoming;
 let e31 = (*a_hit).dpdu;
 let e33 = (*a_hit).flags;
 let e37 = ((e33 & F_CURVE) != 0u32);
 let e38 = safe_normalize(e31);
 let e40 = safe_normalize((e31).cross(e29));
 v2_x = e40;
 let e43 = v2_x;
 let e45 = (*a_out).normal;
 let e49 = (*a_hit).v;
 v1_c.extra = (if e37 { (-e49) } else { (-(e43).dot(e45)) });
 v1_c.alpha_x = rt::clamp(a_roughness, 0.001f32, 1.0f32);
 v1_c.alpha_y = a_aspect;
 v1_c.param = (-a_offset_);
 v1_c.ior = a_ior;
 v1_c.c0 = a_sigma;
 v1_c.c1 = e12;
 v1_c.film_ior = 1.0f32;
 if e37 {
 let e67 = (*a_hit).flags;
 v3_ = ((e67 & 1u32) != 0u32);
 } else {
 v3_ = false;
 }
 let e73 = v3_;
 if e73 {
 v4_ = (a_thickness > 0.0f32);
 } else {
 v4_ = false;
 }
 let e79 = v4_;
 if e79 {
 let e82 = (*a_hit).dpdx;
 let e84 = (*a_hit).dpdx;
 let e88 = (*a_hit).dpdy;
 let e90 = (*a_hit).dpdy;
 v1_c.film_ior = ((0.5f32 * (rt::sqrt((e82).dot(e84)) + rt::sqrt((e88).dot(e90)))) / a_thickness);
 }
 if (a_aspect != 1.0f32) {
 v5_ = e37;
 } else {
 v5_ = false;
 }
 let e102 = v5_;
 if e102 {
 let e104 = (*a_hit).ng;
 let e105 = safe_normalize(e104);
 let e107 = safe_normalize((e105).cross(e31));
 let e109 = safe_normalize((e31).cross(e107));
 v2_x = e109;
 if (a_aspect > 1.0f32) {
 v1_c.alpha_y = (1.0f32 / a_aspect);
 let e115 = v2_x;
 let e117 = safe_normalize((e31).cross(e115));
 let e119 = safe_normalize((e117).cross(e31));
 v2_x = e119;
 }
 }
 let e120 = v2_x;
 let e121 = is_zero3(e120);
 if e121 {
 let e122 = frame(e38);
 v2_x = e122.y;
 v1_c.c2 = e122.x;
 } else {
 let e127 = v2_x;
 let e129 = safe_normalize((e127).cross(e31));
 v1_c.c2 = e129;
 }
 let e131 = v2_x;
 v1_c.normal = e131;
 v1_c.tangent = e38;
 let e134 = v2_x;
 let e136 = v1_c.c2;
 let e137 = to_local3(e29, e134, e38, e136);
 v1_c.c3 = e137;
 let e139 = v1_c.c3;
 let e142 = v1_c.alpha_y;
 let e144 = v1_c.alpha_y;
 let e158 = safe_div((e139.x * e139.x), ((e139.x * e139.x) + (e139.z * e139.z)));
 v1_c.film_thickness = rt::sqrt((1.0f32 - ((1.0f32 - (e142 * e144)) * e158)));
 let e164 = v1_c.extra;
 let e167 = v1_c.film_thickness;
 if (rt::abs(e164) >= e167) {
 let e170 = v1_c.weight;
 add_transparent(a_out, &*a_hit, e170);
 return ;
 }
 let e171 = v1_c;
 push(a_out, e171, 7u32);
 return ;
}
#[inline]
pub fn principled_top(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_n: Vec3, a_alpha0: f32, a_sheen_weight0: f32, a_sheen_roughness: f32, a_sheen_tint: Vec3, a_coat_weight0: f32, a_coat_roughness: f32, a_coat_ior0: f32, a_coat_tint0: Vec3, a_coat_n: Vec3, a_emission: Vec3) -> Vec3 {
 let mut v0_left: Vec3 = Vec3::ZERO;
 let mut v1_: bool = false;
 let mut v2_c: Closure = Closure::default();
 let e14 = v3(a_w);
 v0_left = e14;
 let e16 = rt::saturate(a_alpha0);
 if (e16 < 1.0f32) {
 let e19 = v0_left;
 add_transparent(a_out, &*a_hit, (e19 * (1.0f32 - e16)));
 let e23 = v0_left;
 v0_left = (e23 * e16);
 }
 let e26 = rt::max(a_coat_weight0, 0.0f32);
 let e28 = rt::max(a_sheen_weight0, 0.0f32);
 let e29 = node_normal(&*a_out, a_coat_n);
 if (e28 > WEIGHT_CUTOFF) {
 let e33 = lerp3(a_n, e29, rt::saturate(e26));
 let e34 = safe_normalize(e33);
 let e36 = v3(0.0f32);
 let e39 = v0_left;
 let e42 = add_sheen(a_out, &*a_hit, e34, ((e28 * rt::max(a_sheen_tint, e36)) * e39), rt::saturate(a_sheen_roughness));
 let e43 = is_zero3(e42);
 if (!e43) {
 let e45 = v0_left;
 let e46 = layer_under(e42, e45);
 v0_left = e46;
 }
 }
 if (e26 > WEIGHT_CUTOFF) {
 let e50 = (*a_hit).incoming;
 let e52 = rt::max(a_coat_ior0, 1.0f32);
 let e53 = spec_normal(&*a_hit, e29);
 let e55 = v3(0.0f32);
 let e56 = rt::max(a_coat_tint0, e55);
 let e58 = (*a_hit).flags;
 if ((e58 & NO_REFL) == 0u32) {
 let e65 = v0_left;
 let e67 = room(&*a_out, (e26 * e65));
 v1_ = e67;
 } else {
 v1_ = false;
 }
 let e69 = v1_;
 if e69 {
 let e71 = v0_left;
 let e73 = blank(K_GGX, (e26 * e71), e53);
 v2_c = e73;
 v2_c.ior = e52;
 let e78 = sqr(rt::saturate(a_coat_roughness));
 v2_c.alpha_x = e78;
 let e81 = v2_c.alpha_x;
 v2_c.alpha_y = e81;
 v2_c.fresnel = 1u32;
 mf_weigh(&mut v2_c, e50);
 let e84 = dielectric_fss(e52);
 let e85 = v3(e84);
 preserve_energy(&mut v2_c, e50, e85);
 let e87 = v2_c.weight;
 let e90 = microfacet_albedo(&v2_c, e50, true, false);
 let e92 = v0_left;
 let e93 = layer_under((e87 * e90), e92);
 v0_left = e93;
 let e94 = v2_c;
 let e95 = mf_flags(&v2_c);
 push(a_out, e94, e95);
 }
 let e97 = v3(1.0f32);
 let e98 = eq3(e56, e97);
 if (!e98) {
 let e100 = (e50).dot(e53);
 let e103 = sqr((1.0f32 / e52));
 let e112 = (1.0f32 / rt::sqrt((1.0f32 - (e103 * (1.0f32 - (e100 * e100))))));
 let e113 = v0_left;
 let e115 = v3(1.0f32);
 let e117 = safe_pow(e56.x, e112);
 let e119 = safe_pow(e56.y, e112);
 let e121 = safe_pow(e56.z, e112);
 let e123 = lerp3(e115, Vec3::new(e117, e119, e121), e26);
 v0_left = (e113 * e123);
 }
 }
 let e125 = is_zero3(a_emission);
 if (!e125) {
 let e128 = (*a_out).emission;
 let e129 = v0_left;
 (*a_out).emission = (e128 + (a_emission * e129));
 let e133 = (*a_out).flags;
 (*a_out).flags = (e133 | 32u32);
 }
 let e136 = v0_left;
 return e136;
}
#[inline]
pub fn c_principled(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_base0: Vec3, a_metallic0: f32, a_roughness0: f32, a_ior0: f32, a_alpha: f32, a_n0: Vec3, a_thin_wall: f32, a_diffuse_roughness0: f32, a_ss_weight0: f32, a_ss_radius: Vec3, a_ss_scale: f32, a_ss_ior: f32, a_ss_aniso: f32, a_level0: f32, a_spec_tint0: Vec3, a_aniso0: f32, a_rotation: f32, a_tangent: Vec3, a_trans0: f32, a_coat_weight: f32, a_coat_roughness: f32, a_coat_ior: f32, a_coat_tint: Vec3, a_coat_n: Vec3, a_sheen_weight: f32, a_sheen_roughness: f32, a_sheen_tint: Vec3, a_emission: Vec3, a_strength: f32, a_thickness: f32, a_film0: f32, a_opts: u32) {
 let mut v0_left: Vec3 = Vec3::ZERO;
 let mut v1_ax: f32 = 0.0f32;
 let mut v2_ay: f32 = 0.0f32;
 let mut v3_t: Vec3 = Vec3::ZERO;
 let mut v4_: bool = false;
 let mut v5_c: Closure = Closure::default();
 let mut v6_: bool = false;
 let mut v7_: bool = false;
 let mut v8_: bool = false;
 let mut v9_c: Closure = Closure::default();
 let mut v10_: bool = false;
 let mut v11_c: Closure = Closure::default();
 let mut v12_: bool = false;
 let mut v13_: bool = false;
 let mut v14_c: Closure = Closure::default();
 let mut v15_eta: f32 = 0.0f32;
 let mut v16_f0: f32 = 0.0f32;
 let mut v17_: bool = false;
 let mut v18_: bool = false;
 let mut v19_: bool = false;
 let mut v20_c: Closure = Closure::default();
 let mut v21_ss_used: f32 = 0.0f32;
 let mut v22_c: Closure = Closure::default();
 if (a_w == 0.0f32) {
 return ;
 }
 let e37 = node_normal(&*a_out, a_n0);
 let e39 = (*a_hit).incoming;
 let e41 = (*a_hit).flags;
 let e45 = ((e41 & NO_REFL) == 0u32);
 let e49 = ((e41 & NO_REFR) == 0u32);
 let e53 = ((a_opts & 1u32) != 0u32);
 let e55 = principled_top(a_out, &*a_hit, a_w, e37, a_alpha, a_sheen_weight, a_sheen_roughness, a_sheen_tint, a_coat_weight, a_coat_roughness, a_coat_ior, a_coat_tint, a_coat_n, (a_emission * a_strength));
 v0_left = e55;
 let e58 = v3(0.0f32);
 let e59 = rt::max(a_base0, e58);
 let e61 = v3(1.0f32);
 let e62 = rt::min(e59, e61);
 let e64 = rt::max(a_ior0, 1e-5f32);
 let e66 = sqr(rt::saturate(a_roughness0));
 let e67 = spec_normal(&*a_hit, e37);
 let e68 = rt::saturate(a_aniso0);
 let e70 = v3(0.0f32);
 let e71 = rt::max(a_spec_tint0, e70);
 let e77 = (if (a_thickness > FILM_CUTOFF) { rt::max(a_film0, 1e-5f32) } else { 0.0f32 });
 v1_ax = e66;
 v2_ay = e66;
 let e81 = v3(0.0f32);
 v3_t = e81;
 let e84 = (a_thin_wall != 0.0f32);
 if (e68 > 0.0f32) {
 let e91 = rt::sqrt((1.0f32 - (e68 * 0.9f32)));
 let e92 = v1_ax;
 v1_ax = (e92 / e91);
 let e94 = v2_ay;
 v2_ay = (e94 * e91);
 v3_t = a_tangent;
 if (a_rotation != 0.0f32) {
 let e98 = v3_t;
 let e101 = rotate_axis(e98, e37, (a_rotation * TAU));
 v3_t = e101;
 }
 }
 let e102 = rt::saturate(a_metallic0);
 if (e102 > WEIGHT_CUTOFF) {
 if e45 {
 let e107 = v0_left;
 let e109 = room(&*a_out, (e102 * e107));
 v4_ = e109;
 } else {
 v4_ = false;
 }
 let e111 = v4_;
 if e111 {
 let e113 = v0_left;
 let e115 = blank(K_GGX, (e102 * e113), e67);
 v5_c = e115;
 let e118 = v3_t;
 v5_c.tangent = e118;
 let e120 = v1_ax;
 v5_c.alpha_x = e120;
 let e122 = v2_ay;
 v5_c.alpha_y = e122;
 clamp_alpha(&mut v5_c);
 v5_c.c0 = e62;
 v5_c.film_thickness = a_thickness;
 v5_c.film_ior = e77;
 let e127 = v3(1.0f32);
 f82_setup(&mut v5_c, e39, rt::min(e71, e127), e53);
 let e129 = v5_c;
 let e130 = mf_flags(&v5_c);
 push(a_out, e129, e130);
 }
 let e131 = v0_left;
 v0_left = (e131 * (1.0f32 - e102));
 }
 let e135 = rt::saturate(a_trans0);
 if (e135 > WEIGHT_CUTOFF) {
 if e84 {
 if (!e45) {
 v7_ = e49;
 } else {
 v7_ = true;
 }
 let e144 = v7_;
 v6_ = e144;
 } else {
 v6_ = false;
 }
 let e146 = v6_;
 if e146 {
 let e148 = thin_sheet(e45, e49, e71, e62, a_thickness, e77, e64, (e67).dot(e39));
 let e150 = is_zero3(e148.r);
 if (!e150) {
 let e156 = v0_left;
 let e158 = room(&*a_out, ((e148.r * e135) * e156));
 v8_ = e158;
 } else {
 v8_ = false;
 }
 let e160 = v8_;
 if e160 {
 let e164 = v0_left;
 let e166 = blank(K_GGX, ((e148.r * e135) * e164), e67);
 v9_c = e166;
 v9_c.alpha_x = e66;
 v9_c.alpha_y = e66;
 preserve_energy(&mut v9_c, e39, e71);
 let e170 = v9_c;
 let e171 = mf_flags(&v9_c);
 push(a_out, e170, e171);
 }
 let e174 = v0_left;
 let e175 = ((e148.t * e135) * e174);
 let e182 = sqr((e64 - 0.5f32));
 let e189 = rt::saturate((e66 * rt::sqrt((((3.4f32 * (e64 - 1.0f32)) * e182) / ((e64 * e64) * e64)))));
 let e191 = is_zero3(e148.t);
 if (!e191) {
 if ((e41 & 1u32) == 0u32) {
 v10_ = ((e189 * e189) <= 2e-10f32);
 } else {
 v10_ = false;
 }
 let e203 = v10_;
 if e203 {
 add_transparent(a_out, &*a_hit, e175);
 } else {
 let e204 = room(&*a_out, e175);
 if e204 {
 let e207 = blank(K_THIN_GLASS, e175, (-e67));
 v11_c = e207;
 v11_c.alpha_x = e189;
 v11_c.alpha_y = e189;
 let e211 = mirror(e39, e67);
 let e213 = v3(1.0f32);
 preserve_energy(&mut v11_c, e211, e213);
 let e214 = v11_c;
 let e215 = mf_flags(&v11_c);
 push(a_out, e214, e215);
 }
 }
 }
 } else {
 if (!e45) {
 v12_ = e49;
 } else {
 v12_ = true;
 }
 let e220 = v12_;
 if e220 {
 let e223 = v0_left;
 let e225 = room(&*a_out, (e135 * e223));
 v13_ = e225;
 } else {
 v13_ = false;
 }
 let e227 = v13_;
 if e227 {
 let e231 = ((e41 & F_BACK) != 0u32);
 let e233 = v0_left;
 let e235 = blank(K_GGX_GLASS, (e135 * e233), e67);
 v14_c = e235;
 v14_c.alpha_x = e66;
 v14_c.alpha_y = e66;
 v14_c.ior = (if e231 { (1.0f32 / e64) } else { e64 });
 v14_c.film_thickness = a_thickness;
 v14_c.film_ior = e77;
 if e231 {
 let e246 = v14_c.film_ior;
 v14_c.film_ior = (e246 / e64);
 }
 if e45 {
 let e250 = v3(1.0f32);
 v14_c.c2 = e250;
 }
 if e49 {
 v14_c.c3 = rt::sqrt(e62);
 }
 let e254 = f0_of_ior(e64);
 v14_c.c0 = (e254 * e71);
 let e258 = v3(1.0f32);
 v14_c.c1 = e258;
 v14_c.param = (-e64);
 schlick_setup(&mut v14_c, e39, e53);
 let e261 = v14_c;
 let e262 = mf_flags(&v14_c);
 push(a_out, e261, e262);
 }
 }
 let e263 = v0_left;
 v0_left = (e263 * (1.0f32 - e135));
 }
 let e268 = rt::max(a_level0, 0.0f32);
 v15_eta = e64;
 let e270 = v15_eta;
 let e271 = f0_of_ior(e270);
 v16_f0 = e271;
 if (e268 != 0.5f32) {
 let e275 = v16_f0;
 v16_f0 = (e275 * (2.0f32 * e268));
 let e279 = v16_f0;
 let e280 = ior_of_f0(e279);
 v15_eta = e280;
 if (e64 < 1.0f32) {
 let e283 = v15_eta;
 v15_eta = (1.0f32 / e283);
 }
 }
 if e45 {
 let e288 = v15_eta;
 if (!(e288 != 1.0f32)) {
 v18_ = (a_thickness > 0.1f32);
 } else {
 v18_ = true;
 }
 let e297 = v18_;
 v17_ = e297;
 } else {
 v17_ = false;
 }
 let e299 = v17_;
 if e299 {
 let e302 = v0_left;
 let e303 = room(&*a_out, e302);
 v19_ = e303;
 } else {
 v19_ = false;
 }
 let e305 = v19_;
 if e305 {
 let e307 = v0_left;
 let e308 = blank(K_GGX, e307, e67);
 v20_c = e308;
 let e311 = v15_eta;
 v20_c.ior = e311;
 let e313 = v3_t;
 v20_c.tangent = e313;
 let e315 = v1_ax;
 v20_c.alpha_x = e315;
 let e317 = v2_ay;
 v20_c.alpha_y = e317;
 clamp_alpha(&mut v20_c);
 let e319 = v16_f0;
 v20_c.c0 = (e319 * e71);
 let e323 = v3(1.0f32);
 v20_c.c1 = e323;
 let e325 = v15_eta;
 v20_c.param = (-e325);
 let e329 = v3(1.0f32);
 v20_c.c2 = e329;
 v20_c.film_thickness = a_thickness;
 v20_c.film_ior = e77;
 schlick_setup(&mut v20_c, e39, e53);
 let e333 = v20_c.weight;
 let e336 = microfacet_albedo(&v20_c, e39, true, false);
 let e338 = v0_left;
 let e339 = layer_under((e333 * e336), e338);
 v0_left = e339;
 let e340 = v20_c;
 let e341 = mf_flags(&v20_c);
 push(a_out, e340, e341);
 }
 let e342 = rt::saturate(a_ss_weight0);
 let e343 = rt::saturate(a_diffuse_roughness0);
 v21_ss_used = e342;
 if (e342 > WEIGHT_CUTOFF) {
 let e348 = v0_left;
 let e349 = ((e62 * e342) * e348);
 if e84 {
 let e361 = (rt::saturate((0.5f32 * (1.0f32 + a_ss_aniso))) * e349);
 add_diffuse(a_out, &*a_hit, e37, (rt::saturate((0.5f32 * (1.0f32 - a_ss_aniso))) * e349), e343, e62);
 if (e343 < 1e-5f32) {
 add_translucent(a_out, e37, e361);
 } else {
 let e364 = room(&*a_out, e361);
 if e364 {
 let e367 = blank(K_ROUGH_TRANSLUCENT, e361, (-e37));
 v22_c = e367;
 oren_setup(&mut v22_c, e62, (e37).dot(e39), e343);
 let e370 = v22_c;
 push(a_out, e370, 7u32);
 }
 }
 } else {
 let e373 = (a_opts >> 8u32);
 let e376 = v3(0.0f32);
 let e378 = v15_eta;
 add_subsurface(a_out, &*a_hit, e373, e67, e349, rt::max((a_ss_radius * a_ss_scale), e376), e62, e66, (if (e373 == 42u32) { a_ss_ior } else { e378 }), a_ss_aniso);
 }
 }
 let e382 = v21_ss_used;
 let e386 = v0_left;
 add_diffuse(a_out, &*a_hit, e37, ((e59 * (1.0f32 - e382)) * e386), e343, e59);
 return ;
}
#[inline]
pub fn inv_cbrt(a_x: f32) -> f32 {
 return rt::pow(rt::max(a_x, 1e-38f32), (-0.33333334f32));
}
#[inline]
pub fn phase_hg(a_c: f32, a_g: f32) -> f32 {
 if (rt::abs(a_g) < 0.001f32) {
 return 0.07957747f32;
 }
 let e11 = (1.0f32 + (a_g * (a_g - (2.0f32 * a_c))));
 let e17 = safe_sqrt(e11);
 return ((1.0f32 - (a_g * a_g)) / ((12.566371f32 * e11) * e17));
}
#[inline]
pub fn phase_rayleigh(a_c: f32) -> f32 {
 return (0.059683103f32 * (1.0f32 + (a_c * a_c)));
}
#[inline]
pub fn phase_draine(a_c: f32, a_g: f32, a_a: f32) -> f32 {
 let mut v0_: bool = false;
 if (rt::abs(a_g) < 0.001f32) {
 v0_ = (a_a > 0.999f32);
 } else {
 v0_ = false;
 }
 let e11 = v0_;
 if e11 {
 let e12 = phase_rayleigh(a_c);
 return e12;
 }
 if (rt::abs(a_a) < 0.001f32) {
 let e16 = phase_hg(a_c, a_g);
 return e16;
 }
 let e17 = (a_g * a_g);
 let e23 = ((1.0f32 + e17) - ((2.0f32 * a_g) * a_c));
 return (((1.0f32 - e17) * (1.0f32 + ((a_a * a_c) * a_c))) / ((((1.0f32 + ((a_a * (1.0f32 + (2.0f32 * e17))) * 0.33333334f32)) * 12.566371f32) * e23) * rt::sqrt(e23)));
}
#[inline]
pub fn fournier_delta(a_n: f32, a_s2: f32) -> f32 {
 let e6 = sqr((a_n - 1.0f32));
 return ((4.0f32 * a_s2) / (3.0f32 * e6));
}
#[inline]
pub fn fournier_setup(a_b: f32, a_n: f32) -> Vec3 {
 let e3 = fournier_delta(a_n, 0.5f32);
 let e5 = fournier_delta(a_n, 1.0f32);
 let e16 = ((-rt::log((((2.0f32 * a_b) * (e3 - 1.0f32)) + 1.0f32))) / rt::log(e3));
 let e23 = ((rt::pow(e5, (-e16)) - 1.0f32) / (e5 - 1.0f32));
 return Vec3::new(a_n, e16, e23);
}
#[inline]
pub fn fournier_at(a_c: f32, a_delta: f32, a_dv: f32, a_v: f32, a_s2: f32, a_k: f32) -> f32 {
 let mut v0_p: f32 = 0.0f32;
 let e7 = (1.0f32 - a_delta);
 let e9 = (1.0f32 - a_dv);
 if (rt::abs(e7) < 0.001f32) {
 v0_p = (((a_v * ((a_v - 1.0f32) - ((a_v + 1.0f32) / a_s2))) * 0.039788734f32) + ((((a_v * (a_v + 1.0f32)) * e7) * ((2.0f32 * (a_v - 1.0f32)) - (((2.0f32 * a_v) + 1.0f32) / a_s2))) * 0.013262912f32));
 } else {
 v0_p = ((((a_v * e7) - e9) + (((a_delta * e9) - (a_v * e7)) / a_s2)) / (((12.566371f32 * e7) * e7) * a_dv));
 }
 let e53 = v0_p;
 return (e53 + (a_k * (((3.0f32 * a_c) * a_c) - 1.0f32)));
}
#[inline]
pub fn phase_fournier(a_c: f32, a_k: Vec3) -> f32 {
 if (rt::abs(a_c) >= 1.0f32) {
 return 0.0f32;
 }
 let e9 = (0.5f32 * (1.0f32 - a_c));
 let e11 = fournier_delta(a_k.x, e9);
 let e18 = fournier_at(a_c, e11, rt::pow(e11, a_k.y), a_k.y, e9, (a_k.z * 0.019894367f32));
 return e18;
}
#[inline]
pub fn fournier_cos(a_u: f32, a_k: Vec3) -> f32 {
 let mut v0_c: f32 = 0.64278764f32;
 let mut v1_i: u32 = 0u32;
 let mut v2_f: f32 = 0.0f32;
 let mut v3_n: f32 = 0.0f32;
 let mut v4_: bool = false;
 let e2 = a_k.y;
 'l1: loop { 'c1: {
   let e7 = v1_i;
   if (e7 < 20u32) {
   } else {
   break 'l1;
   }
   let e10 = v0_c;
   let e14 = (0.5f32 * (1.0f32 - e10));
   let e16 = fournier_delta(a_k.x, e14);
   let e17 = rt::pow(e16, e2);
   let e19 = (1.0f32 - e16);
   v2_f = 0.0f32;
   if (rt::abs(e19) < 0.001f32) {
   v2_f = (1.0f32 + ((e2 * (1.0f32 - e14)) * (1.0f32 - ((0.5f32 * (e2 + 1.0f32)) * e19))));
   } else {
   v2_f = (((1.0f32 - (e17 * e16)) - ((1.0f32 - e17) * e14)) / (e19 * e17));
   }
   let e47 = v2_f;
   let e51 = v0_c;
   let e53 = v0_c;
   let e54 = v0_c;
   v2_f = (e47 + (((a_k.z * 0.125f32) * e51) * (1.0f32 - (e53 * e54))));
   let e60 = v0_c;
   let e61 = v2_f;
   let e65 = v0_c;
   let e69 = fournier_at(e65, e16, e17, e2, e14, (a_k.z * 0.019894367f32));
   v3_n = (e60 + ((0.15915494f32 * (e61 - a_u)) / e69));
   let e73 = v3_n;
   if (e73 >= 1.0f32) {
   let e76 = v0_c;
   let e79 = lerp1(e76, 1.0f32, 0.5f32);
   v3_n = rt::max(e79, 0.99f32);
   }
   let e82 = v0_c;
   let e83 = v3_n;
   if (!(rt::abs((e82 - e83)) < 1e-6f32)) {
   let e91 = v3_n;
   v4_ = (e91 == 1.0f32);
   } else {
   v4_ = true;
   }
   let e95 = v4_;
   if e95 {
   let e96 = v3_n;
   return e96;
   }
   let e97 = v3_n;
   v0_c = e97;
 }
   let e99 = v1_i;
   v1_i = (e99).wrapping_add(1u32);
 }
 let e101 = v0_c;
 return e101;
}
#[inline]
pub fn draine_cos(a_g: f32, a_a: f32, a_u: f32) -> f32 {
 if (rt::abs(a_g) < 0.01f32) {
 let e7 = (1.0f32 / a_a);
 let e13 = (((3.0f32 + a_a) * e7) * (0.5f32 - a_u));
 let e20 = inv_cbrt((e13 + rt::sqrt(((e13 * e13) + ((e7 * e7) * e7)))));
 let e21 = (-e20);
 return ((1.0f32 / e21) - (e21 / a_a));
 }
 let e26 = (a_g * a_g);
 let e28 = (e26 * e26);
 let e32 = sqr((1.0f32 + e26));
 let e35 = (a_a * (e28 - 1.0f32));
 let e75 = (((3.0f32 * e26) * (1.0f32 + (a_g * ((2.0f32 * a_u) - 1.0f32)))) + (a_a * ((2.0f32 + e26) + (((a_g * e26) * (1.0f32 + (2.0f32 * e26))) * ((2.0f32 * a_u) - 1.0f32)))));
 let e86 = (((432.0f32 * ((e35 * e35) * e35)) + (((((-1296.0f32) * (e26 - 1.0f32)) * (a_a - (a_a * e26))) * e35) * ((4.0f32 * e26) + (a_a * e32)))) + (((432.0f32 * (a_a * (1.0f32 - e26))) * e75) * e75));
 let e91 = (a_a * (((2.0f32 * e28) - e26) - (e26 * e28)));
 let e93 = (144.0f32 * e91);
 let e100 = safe_sqrt((((((-4.0f32) * e93) * e93) * e93) + (e86 * e86)));
 let e102 = inv_cbrt((e86 + e100));
 let e120 = ((((2.0f32 * e35) + (((48.0f32 * 1.2599211f32) * e91) * e102)) + (1.0f32 / ((3.0f32 * 1.2599211f32) * e102))) / (a_a * (1.0f32 - e26)));
 let e125 = ((6.0f32 * (1.0f32 + e26)) + e120);
 let e135 = safe_sqrt(e125);
 let e142 = safe_sqrt((((6.0f32 * (1.0f32 + e26)) - ((8.0f32 * e75) / ((a_a * (e26 - 1.0f32)) * e135))) - e120));
 let e143 = safe_sqrt(e125);
 let e145 = sqr((e142 - e143));
 return (((1.0f32 + e26) - (0.25f32 * e145)) / (2.0f32 * a_g));
}
#[inline]
pub fn xen_phase_eval(a_c: &Closure, a_x: f32) -> f32 {
 let e3 = (*a_c).kind;
 if (e3 == K_VOLUME_HG) {
 let e7 = (*a_c).param;
 let e8 = phase_hg(a_x, e7);
 return e8;
 }
 if (e3 == K_VOLUME_RAYLEIGH) {
 let e11 = phase_rayleigh(a_x);
 return e11;
 }
 if (e3 == K_VOLUME_DRAINE) {
 let e15 = (*a_c).param;
 let e17 = (*a_c).extra;
 let e18 = phase_draine(a_x, e15, e17);
 return e18;
 }
 if (e3 == K_VOLUME_FOURNIER) {
 let e22 = (*a_c).c0;
 let e23 = phase_fournier(a_x, e22);
 return e23;
 }
 return 0.0f32;
}
#[inline]
pub fn hg_cos(a_g: f32, a_u: f32) -> f32 {
 let e5 = (1.0f32 - (2.0f32 * a_u));
 if (rt::abs(a_g) < 0.001f32) {
 return e5;
 }
 let e15 = ((1.0f32 - (a_g * a_g)) / (1.0f32 - (a_g * e5)));
 return (((1.0f32 + (a_g * a_g)) - (e15 * e15)) / (2.0f32 * a_g));
}
#[inline]
pub fn rayleigh_cos(a_u: f32) -> f32 {
 let e4 = (2.0f32 - (4.0f32 * a_u));
 let e10 = inv_cbrt((rt::sqrt((1.0f32 + (e4 * e4))) + e4));
 let e11 = (-e10);
 return ((1.0f32 / e11) - e11);
}
#[inline]
pub fn xen_phase_cos(a_c: &Closure, a_u: f32) -> f32 {
 let mut v0_x: f32 = 1.0f32;
 let mut v1_: bool = false;
 let mut v2_: bool = false;
 let mut v3_: bool = false;
 let mut v4_: bool = false;
 let mut v5_: bool = false;
 let e3 = (*a_c).kind;
 let e5 = (*a_c).param;
 let e7 = (*a_c).extra;
 if (!(e3 == K_VOLUME_RAYLEIGH)) {
 if (e3 == K_VOLUME_DRAINE) {
 v2_ = (rt::abs(e5) < 0.001f32);
 } else {
 v2_ = false;
 }
 let e23 = v2_;
 if e23 {
 v3_ = (e7 > 0.999f32);
 } else {
 v3_ = false;
 }
 let e29 = v3_;
 v1_ = e29;
 } else {
 v1_ = true;
 }
 let e31 = v1_;
 if e31 {
 let e32 = rayleigh_cos(a_u);
 v0_x = e32;
 } else {
 if (!(e3 == K_VOLUME_HG)) {
 if (e3 == K_VOLUME_DRAINE) {
 v5_ = (rt::abs(e7) < 0.001f32);
 } else {
 v5_ = false;
 }
 let e46 = v5_;
 v4_ = e46;
 } else {
 v4_ = true;
 }
 let e48 = v4_;
 if e48 {
 let e49 = hg_cos(e5, a_u);
 v0_x = e49;
 } else {
 if (e3 == K_VOLUME_DRAINE) {
 let e52 = draine_cos(e5, e7, a_u);
 v0_x = e52;
 } else {
 if (e3 == K_VOLUME_FOURNIER) {
 let e56 = (*a_c).c0;
 let e57 = fournier_cos(a_u, e56);
 v0_x = e57;
 }
 }
 }
 }
 let e58 = v0_x;
 return rt::clamp(e58, (-1.0f32), 1.0f32);
}
#[inline]
pub fn keep_g(a_g: f32) -> f32 {
 let e1 = sign1(a_g);
 return (e1 * rt::min(rt::abs(a_g), 0.999f32));
}
#[inline]
pub fn phase_lobe(a_out: &mut Closures, a_w: Vec3, a_kind: u32, a_g: f32, a_a: f32, a_k: Vec3) {
 let mut v0_c: Closure = Closure::default();
 let e6 = room(&*a_out, a_w);
 if (!e6) {
 return ;
 }
 let e9 = (*a_out).normal;
 let e10 = blank(a_kind, a_w, e9);
 v0_c = e10;
 let e13 = keep_g(a_g);
 v0_c.param = e13;
 v0_c.extra = a_a;
 v0_c.c0 = a_k;
 let e16 = v0_c;
 push(a_out, e16, 3u32);
 return ;
}
#[inline]
pub fn mie_fit(a_d0: f32) -> Vec4 {
 let e2 = rt::max(a_d0, 0.0f32);
 if (e2 <= 0.1f32) {
 let e7 = ((13.8f32 * e2) * e2);
 let e13 = ((1.1456f32 * e2) * rt::sin((9.29044f32 * e2)));
 let e19 = (0.252977f32 - (312.983f32 * rt::pow(e2, 4.3f32)));
 return Vec4::new(e7, e13, 250.0f32, e19);
 }
 let e22 = rt::log(e2);
 if (e2 < 1.5f32) {
 let e47 = (0.862f32 - ((0.143f32 * e22) * e22));
 let e52 = ((0.379685f32 * rt::cos((((1.19692f32 * rt::cos((((e22 - 0.238604f32) * (e22 + 1.00667f32)) / (0.507522f32 - (0.15677f32 * e22))))) + (1.37932f32 * e22)) + 0.0625835f32))) + 0.344213f32);
 let e64 = (((0.146209f32 * rt::cos(((3.38707f32 * e22) + 2.11193f32))) + 0.316072f32) + (0.0778917f32 * e22));
 return Vec4::new(e47, e52, 250.0f32, e64);
 }
 if (e2 < 5.0f32) {
 let e69 = rt::log(e22);
 let e73 = ((0.0604931f32 * e69) + 0.940256f32);
 let e83 = (0.500411f32 - (0.081287f32 / ((((-2.0f32) * e22) + rt::tan(e22)) + 1.27551f32)));
 let e87 = ((7.30354f32 * e22) + 6.31675f32);
 let e97 = ((0.026914f32 * (e22 - rt::cos((5.68947f32 * (e69 - 0.0292149f32))))) + 0.3764f32);
 return Vec4::new(e73, e83, e87, e97);
 }
 let e103 = rt::exp(((-0.0990567f32) / (e2 - 1.67154f32)));
 let e110 = rt::exp((((-2.20679f32) / (e2 + 3.91029f32)) - 0.428934f32));
 let e117 = rt::exp((3.62489f32 - (8.29288f32 / (e2 + 5.52825f32))));
 let e124 = rt::exp((((-0.599085f32) / (e2 - 0.641583f32)) - 0.665888f32));
 return Vec4::new(e103, e110, e117, e124);
}
#[inline]
pub fn add_phase(a_out: &mut Closures, a_w: Vec3, a_model: u32, a_p: f32, a_q: f32) {
 let e6 = v3(0.0f32);
 if (a_model == 0u32) {
 phase_lobe(a_out, a_w, K_VOLUME_HG, a_p, 0.0f32, e6);
 return ;
 } else {
 if (a_model == 1u32) {
 let e21 = fournier_setup(rt::min(rt::abs(a_p), 0.499f32), rt::max(a_q, 1.001f32));
 phase_lobe(a_out, a_w, K_VOLUME_FOURNIER, 0.0f32, 0.0f32, e21);
 return ;
 } else {
 if (a_model == 2u32) {
 phase_lobe(a_out, a_w, K_VOLUME_DRAINE, a_p, a_q, e6);
 return ;
 } else {
 if (a_model == 3u32) {
 phase_lobe(a_out, a_w, K_VOLUME_RAYLEIGH, 0.0f32, 0.0f32, e6);
 return ;
 } else {
 let e30 = mie_fit(a_p);
 phase_lobe(a_out, (a_w * (1.0f32 - e30.w)), K_VOLUME_HG, e30.x, 0.0f32, e6);
 phase_lobe(a_out, (a_w * e30.w), K_VOLUME_DRAINE, e30.y, e30.z, e6);
 return ;
 }
 }
 }
 }
}
#[inline]
pub fn c_volume_scatter(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_density: f32, a_model: u32, a_p: f32, a_q: f32) {
 let e11 = (a_color * (a_w * rt::max(a_density, 0.0f32)));
 add_phase(a_out, e11, a_model, a_p, a_q);
 let e13 = (*a_out).transparent;
 (*a_out).transparent = (e13 + e11);
 return ;
}
#[inline]
pub fn c_volume_absorb(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_density: f32) {
 let e6 = (*a_out).transparent;
 let e8 = v3(1.0f32);
 (*a_out).transparent = (e6 + ((e8 - a_color) * (a_w * rt::max(a_density, 0.0f32))));
 return ;
}
#[inline]
pub fn c_volume_coefficients(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_absorb: Vec3, a_scatter: Vec3, a_emit: Vec3, a_model: u32, a_p: f32, a_q: f32) {
 let e9 = is_zero3(a_scatter);
 if (!e9) {
 add_phase(a_out, (a_scatter * a_w), a_model, a_p, a_q);
 }
 let e13 = (*a_out).transparent;
 (*a_out).transparent = (e13 + ((a_absorb + a_scatter) * a_w));
 let e17 = is_zero3(a_emit);
 if (!e17) {
 let e20 = (*a_out).emission;
 (*a_out).emission = (e20 + (a_emit * a_w));
 let e24 = (*a_out).flags;
 (*a_out).flags = (e24 | 32u32);
 return ;
 } else {
 return ;
 }
}
#[inline]
pub fn c_volume_principled(a_out: &mut Closures, a_hit: &Hit, a_w: f32, a_color: Vec3, a_density0: f32, a_g: f32, a_absorption: Vec3, a_strength: f32, a_tint: Vec3, a_blackbody: f32, a_warm: Vec3, a_kelvin: f32) {
 let e14 = (a_w * rt::max(a_density0, 0.0f32));
 if (e14 > 0.0f32) {
 add_phase(a_out, (a_color * e14), 0u32, a_g, 0.0f32);
 let e21 = v3(0.0f32);
 let e25 = (*a_out).transparent;
 let e27 = v3(1.0f32);
 let e30 = v3(0.0f32);
 let e33 = v3(1.0f32);
 let e36 = v3(0.0f32);
 (*a_out).transparent = (e25 + ((a_color + (rt::max((e27 - a_color), e30) * rt::max((e33 - rt::sqrt(rt::max(a_absorption, e21))), e36))) * e14));
 }
 if (a_strength > 0.0f32) {
 let e45 = (*a_out).emission;
 (*a_out).emission = (e45 + (a_tint * (a_strength * a_w)));
 let e50 = (*a_out).flags;
 (*a_out).flags = (e50 | 32u32);
 }
 if (a_blackbody > 0.0f32) {
 let e56 = rt::max(a_kelvin, 0.0f32);
 let e61 = lerp1(1.0f32, (((e56 * e56) * e56) * e56), a_blackbody);
 let e63 = (1.804936e-14f32 * e61);
 if (e63 > 0.0f32) {
 let e67 = (*a_out).emission;
 let e68 = n_blackbody(e56);
 (*a_out).emission = (e67 + ((a_warm * e68) * (e63 * a_w)));
 let e74 = (*a_out).flags;
 (*a_out).flags = (e74 | 32u32);
 return ;
 } else {
 return ;
 }
 } else {
 return ;
 }
}
#[inline]
pub fn tiling_uneven(a_unit: u32, a_sides: f32, a_roundness: f32, a_coord: Vec2, a_l_coord: f32) -> Vec4 {
 let mut v0_x_axis_A_coord: f32 = 0.0f32;
 let mut v1_edge_A_mid: f32 = 0.0f32;
 let mut v2_edge_A_next_edge: f32 = 0.0f32;
 let mut v3_segment_id: f32 = 0.0f32;
 let mut v4_edge_A_coord: f32 = 0.0f32;
 let mut v5_edge_A_bevel_start: f32 = 0.0f32;
 let mut v6_last_mid_A_x_axis: f32 = 0.0f32;
 let mut v7_last_edge_A_x_axis: f32 = 0.0f32;
 let mut v8_inner_last_bevel_start_A_x_axis: f32 = 0.0f32;
 let mut v9_l_last_circle_radius: f32 = 0.0f32;
 let mut v10_last_circle_center: Vec2 = Vec2::ZERO;
 let mut v11_outer_last_bevel_start: Vec2 = Vec2::ZERO;
 let mut v12_x_axis_A_outer_last_bevel_start: f32 = 0.0f32;
 let mut v13_outer_last_bevel_start_A_mid: f32 = 0.0f32;
 let mut v14_: bool = false;
 let mut v15_bevel_start_A_mid: f32 = 0.0f32;
 let mut v16_: bool = false;
 let mut v17_: bool = false;
 let mut v18_: bool = false;
 let mut v19_l_mid: f32 = 0.0f32;
 let mut v20_along: f32 = 0.0f32;
 let mut v21_most: f32 = 0.0f32;
 let mut v22_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v23_: bool = false;
 let mut v24_bend: f32 = 0.0f32;
 let mut v25_spline_start_outer_last_bevel_start: f32 = 0.0f32;
 let mut v26_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v27_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v28_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v29_: bool = false;
 let mut v30_bend: f32 = 0.0f32;
 let mut v31_spline_start_outer_last_bevel_start: f32 = 0.0f32;
 let mut v32_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v33_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v34_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v35_nearest_edge_SA_coord: f32 = 0.0f32;
 let mut v36_l_mid: f32 = 0.0f32;
 let mut v37_along: f32 = 0.0f32;
 let mut v38_most: f32 = 0.0f32;
 let mut v39_l_circle_center: f32 = 0.0f32;
 let mut v40_l_coord_R_l_bevel_start: f32 = 0.0f32;
 let mut v41_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v42_coord_A_bevel_start: f32 = 0.0f32;
 let mut v43_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v44_normalize_based_on_l_coord: f32 = 0.0f32;
 let mut v45_inner_last_bevel_start_A_last_mid: f32 = 0.0f32;
 let mut v46_: bool = false;
 let mut v47_l_mid: f32 = 0.0f32;
 let mut v48_along: f32 = 0.0f32;
 let mut v49_most: f32 = 0.0f32;
 let mut v50_l_mid_R_l_last_mid: f32 = 0.0f32;
 let mut v51_l_last_mid: f32 = 0.0f32;
 let mut v52_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v53_normalize_based_on_l_l_mid: f32 = 0.0f32;
 let mut v54_nearest_edge_MSA_coord: f32 = 0.0f32;
 let mut v55_: bool = false;
 let mut v56_l_mid: f32 = 0.0f32;
 let mut v57_along: f32 = 0.0f32;
 let mut v58_most: f32 = 0.0f32;
 let mut v59_x_axis_A_mid: f32 = 0.0f32;
 let mut v60_l_coord_R_l_last_mid: f32 = 0.0f32;
 let mut v61_l_mid_R_l_last_mid: f32 = 0.0f32;
 let mut v62_l_last_mid: f32 = 0.0f32;
 let mut v63_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v64_coord_A_bevel_start: f32 = 0.0f32;
 let mut v65_normalize_based_on_l_l_mid: f32 = 0.0f32;
 let mut v66_normalize_based_on_l_coord: f32 = 0.0f32;
 let mut v67_bend: f32 = 0.0f32;
 let mut v68_spline_start_outer_last_bevel_start: f32 = 0.0f32;
 let mut v69_coord_A_bevel_start: f32 = 0.0f32;
 let mut v70_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v71_normalize_based_on_l_coord: f32 = 0.0f32;
 let mut v72_bevel_start_A_mid: f32 = 0.0f32;
 let mut v73_spline_start_A_bevel_start: f32 = 0.0f32;
 v0_x_axis_A_coord = (rt::atan2(a_coord.y, a_coord.x) + ((if (a_coord.y < 0.0f32) { 1.0f32 } else { 0.0f32 }) * TAU));
 v1_edge_A_mid = (PI / a_sides);
 let e21 = v1_edge_A_mid;
 v2_edge_A_next_edge = (2.0f32 * e21);
 let e25 = v0_x_axis_A_coord;
 let e26 = v2_edge_A_next_edge;
 v3_segment_id = rt::floor((e25 / e26));
 let e30 = v0_x_axis_A_coord;
 let e31 = v3_segment_id;
 let e32 = v2_edge_A_next_edge;
 v4_edge_A_coord = (e30 - (e31 * e32));
 let e36 = v1_edge_A_mid;
 let e39 = v1_edge_A_mid;
 v5_edge_A_bevel_start = (e36 - rt::atan(((1.0f32 - a_roundness) * rt::tan(e39))));
 let e47 = v1_edge_A_mid;
 v6_last_mid_A_x_axis = (PI - (rt::floor(a_sides) * e47));
 let e51 = v6_last_mid_A_x_axis;
 v7_last_edge_A_x_axis = (2.0f32 * e51);
 let e55 = v6_last_mid_A_x_axis;
 let e58 = v6_last_mid_A_x_axis;
 v8_inner_last_bevel_start_A_x_axis = (e55 - rt::atan(((1.0f32 - a_roundness) * rt::tan(e58))));
 let e64 = v6_last_mid_A_x_axis;
 let e67 = v1_edge_A_mid;
 let e68 = v6_last_mid_A_x_axis;
 v9_l_last_circle_radius = ((a_roundness * rt::tan(e64)) / rt::tan((0.5f32 * (e67 + e68))));
 let e75 = v8_inner_last_bevel_start_A_x_axis;
 let e77 = v6_last_mid_A_x_axis;
 let e78 = v8_inner_last_bevel_start_A_x_axis;
 let e82 = v9_l_last_circle_radius;
 let e83 = v6_last_mid_A_x_axis;
 let e86 = ((rt::cos(e75) / rt::cos((e77 - e78))) - (e82 * rt::cos(e83)));
 let e87 = v9_l_last_circle_radius;
 let e88 = v6_last_mid_A_x_axis;
 let e91 = v8_inner_last_bevel_start_A_x_axis;
 let e93 = v6_last_mid_A_x_axis;
 let e94 = v8_inner_last_bevel_start_A_x_axis;
 let e98 = ((e87 * rt::sin(e88)) - (rt::sin(e91) / rt::cos((e93 - e94))));
 v10_last_circle_center = Vec2::new(e86, e98);
 let e101 = v10_last_circle_center;
 let e102 = v9_l_last_circle_radius;
 let e103 = v1_edge_A_mid;
 let e104 = rt::cos(e103);
 let e105 = v1_edge_A_mid;
 let e106 = rt::sin(e105);
 v11_outer_last_bevel_start = (e101 + (e102 * Vec2::new(e104, e106)));
 let e112 = v11_outer_last_bevel_start.y;
 let e114 = v11_outer_last_bevel_start.x;
 v12_x_axis_A_outer_last_bevel_start = rt::atan((e112 / e114));
 let e118 = v1_edge_A_mid;
 let e119 = v12_x_axis_A_outer_last_bevel_start;
 v13_outer_last_bevel_start_A_mid = (e118 - e119);
 let e122 = v0_x_axis_A_coord;
 let e123 = v12_x_axis_A_outer_last_bevel_start;
 if (e122 >= e123) {
 let e127 = v0_x_axis_A_coord;
 let e129 = v7_last_edge_A_x_axis;
 let e131 = v12_x_axis_A_outer_last_bevel_start;
 v14_ = (e127 < ((TAU - e129) - e131));
 } else {
 v14_ = false;
 }
 let e135 = v14_;
 if e135 {
 let e136 = v1_edge_A_mid;
 let e137 = v5_edge_A_bevel_start;
 v15_bevel_start_A_mid = (e136 - e137);
 let e140 = v4_edge_A_coord;
 let e141 = v5_edge_A_bevel_start;
 if (e140 >= e141) {
 let e145 = v4_edge_A_coord;
 let e146 = v2_edge_A_next_edge;
 let e147 = v5_edge_A_bevel_start;
 v16_ = (e145 < (e146 - e147));
 } else {
 v16_ = false;
 }
 let e151 = v16_;
 if (!e151) {
 let e155 = v0_x_axis_A_coord;
 let e157 = v7_last_edge_A_x_axis;
 let e159 = v5_edge_A_bevel_start;
 v17_ = (e155 >= ((TAU - e157) - e159));
 } else {
 v17_ = true;
 }
 let e163 = v17_;
 if (!e163) {
 let e167 = v0_x_axis_A_coord;
 let e168 = v5_edge_A_bevel_start;
 v18_ = (e167 < e168);
 } else {
 v18_ = true;
 }
 let e171 = v18_;
 if e171 {
 let e178 = v1_edge_A_mid;
 let e179 = v4_edge_A_coord;
 v19_l_mid = (a_l_coord * rt::cos((e178 - e179)));
 let e185 = v5_edge_A_bevel_start;
 v22_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e185);
 let e188 = v0_x_axis_A_coord;
 let e190 = v7_last_edge_A_x_axis;
 let e192 = v1_edge_A_mid;
 if (!(e188 >= ((TAU - e190) - e192))) {
 let e198 = v0_x_axis_A_coord;
 let e199 = v1_edge_A_mid;
 v23_ = (e198 < e199);
 } else {
 v23_ = true;
 }
 let e202 = v23_;
 if e202 {
 let e203 = v1_edge_A_mid;
 let e204 = v12_x_axis_A_outer_last_bevel_start;
 let e207 = v1_edge_A_mid;
 v24_bend = (1.0f32 - (rt::tan((e203 - e204)) / rt::tan(e207)));
 let e213 = v24_bend;
 let e216 = v12_x_axis_A_outer_last_bevel_start;
 v25_spline_start_outer_last_bevel_start = ((1.0f32 - e213) * e216);
 let e219 = v19_l_mid;
 let e220 = v1_edge_A_mid;
 let e221 = v4_edge_A_coord;
 v20_along = (e219 * rt::tan(rt::abs((e220 - e221))));
 let e226 = v4_edge_A_coord;
 let e227 = v1_edge_A_mid;
 if (e226 < e227) {
 let e229 = v20_along;
 v20_along = (e229 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e234 = v19_l_mid;
 let e235 = v13_outer_last_bevel_start_A_mid;
 let e238 = v25_spline_start_outer_last_bevel_start;
 let e239 = v19_l_mid;
 let e246 = v24_bend;
 let e247 = v12_x_axis_A_outer_last_bevel_start;
 v26_normalize_based_on_l_mid = (((e234 * rt::tan(e235)) + (e238 * ((0.5f32 * e239) + 0.5f32))) + (e246 * e247));
 let e251 = v20_along;
 let e252 = v26_normalize_based_on_l_mid;
 v20_along = (e251 / e252);
 }
 } else {
 let e256 = v5_edge_A_bevel_start;
 v27_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e256);
 let e259 = v19_l_mid;
 let e260 = v1_edge_A_mid;
 let e261 = v4_edge_A_coord;
 v20_along = (e259 * rt::tan(rt::abs((e260 - e261))));
 let e266 = v4_edge_A_coord;
 let e267 = v1_edge_A_mid;
 if (e266 < e267) {
 let e269 = v20_along;
 v20_along = (e269 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e274 = v19_l_mid;
 let e275 = v15_bevel_start_A_mid;
 let e278 = v27_spline_start_A_bevel_start;
 let e279 = v19_l_mid;
 let e286 = v5_edge_A_bevel_start;
 v28_normalize_based_on_l_mid = (((e274 * rt::tan(e275)) + (e278 * ((0.5f32 * e279) + 0.5f32))) + (a_roundness * e286));
 let e290 = v20_along;
 let e291 = v28_normalize_based_on_l_mid;
 v20_along = (e290 / e291);
 }
 }
 let e293 = v19_l_mid;
 let e294 = v1_edge_A_mid;
 let e295 = v4_edge_A_coord;
 v20_along = (e293 * rt::tan(rt::abs((e294 - e295))));
 let e300 = v4_edge_A_coord;
 let e301 = v1_edge_A_mid;
 if (e300 < e301) {
 let e303 = v20_along;
 v20_along = (e303 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e308 = v0_x_axis_A_coord;
 let e310 = v7_last_edge_A_x_axis;
 let e312 = v1_edge_A_mid;
 if (!(e308 >= ((TAU - e310) - e312))) {
 let e318 = v0_x_axis_A_coord;
 let e319 = v1_edge_A_mid;
 v29_ = (e318 < e319);
 } else {
 v29_ = true;
 }
 let e322 = v29_;
 if e322 {
 let e323 = v1_edge_A_mid;
 let e324 = v12_x_axis_A_outer_last_bevel_start;
 let e327 = v1_edge_A_mid;
 v30_bend = (1.0f32 - (rt::tan((e323 - e324)) / rt::tan(e327)));
 let e333 = v30_bend;
 let e336 = v12_x_axis_A_outer_last_bevel_start;
 v31_spline_start_outer_last_bevel_start = ((1.0f32 - e333) * e336);
 let e339 = v19_l_mid;
 let e340 = v13_outer_last_bevel_start_A_mid;
 let e343 = v31_spline_start_outer_last_bevel_start;
 let e344 = v19_l_mid;
 let e351 = v30_bend;
 let e352 = v12_x_axis_A_outer_last_bevel_start;
 v32_normalize_based_on_l_mid = (((e339 * rt::tan(e340)) + (e343 * ((0.5f32 * e344) + 0.5f32))) + (e351 * e352));
 let e356 = v20_along;
 let e357 = v32_normalize_based_on_l_mid;
 v20_along = (e356 / e357);
 } else {
 let e361 = v5_edge_A_bevel_start;
 v33_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e361);
 let e364 = v19_l_mid;
 let e365 = v15_bevel_start_A_mid;
 let e368 = v33_spline_start_A_bevel_start;
 let e369 = v19_l_mid;
 let e376 = v5_edge_A_bevel_start;
 v34_normalize_based_on_l_mid = (((e364 * rt::tan(e365)) + (e368 * ((0.5f32 * e369) + 0.5f32))) + (a_roundness * e376));
 let e380 = v20_along;
 let e381 = v34_normalize_based_on_l_mid;
 v20_along = (e380 / e381);
 }
 }
 let e383 = v15_bevel_start_A_mid;
 let e385 = v22_spline_start_A_bevel_start;
 let e387 = v5_edge_A_bevel_start;
 v21_most = ((rt::tan(e383) + e385) + (a_roundness * e387));
 let e390 = v19_l_mid;
 let e391 = v20_along;
 let e392 = v21_most;
 let e393 = v3_segment_id;
 let e394 = v2_edge_A_next_edge;
 let e396 = v1_edge_A_mid;
 let e397 = ((e393 * e394) + e396);
 return Vec4::new(e390, e391, e392, e397);
 } else {
 let e399 = v4_edge_A_coord;
 let e400 = v4_edge_A_coord;
 let e401 = v1_edge_A_mid;
 let e406 = v2_edge_A_next_edge;
 v35_nearest_edge_SA_coord = (e399 - ((if (e400 > e401) { 1.0f32 } else { 0.0f32 }) * e406));
 let e418 = v1_edge_A_mid;
 v39_l_circle_center = ((1.0f32 - a_roundness) / rt::cos(e418));
 let e422 = v35_nearest_edge_SA_coord;
 let e424 = v39_l_circle_center;
 let e426 = v35_nearest_edge_SA_coord;
 let e428 = v39_l_circle_center;
 let e430 = sqr((rt::cos(e426) * e428));
 let e431 = sqr(a_roundness);
 let e433 = v39_l_circle_center;
 let e434 = sqr(e433);
 v40_l_coord_R_l_bevel_start = ((rt::cos(e422) * e424) + rt::sqrt(((e430 + e431) - e434)));
 let e439 = v40_l_coord_R_l_bevel_start;
 v36_l_mid = (a_l_coord / e439);
 let e443 = v5_edge_A_bevel_start;
 v41_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e443);
 let e446 = v5_edge_A_bevel_start;
 let e447 = v35_nearest_edge_SA_coord;
 v42_coord_A_bevel_start = (e446 - rt::abs(e447));
 let e451 = v15_bevel_start_A_mid;
 v37_along = (a_l_coord * rt::sin(e451));
 let e454 = v42_coord_A_bevel_start;
 let e455 = v41_spline_start_A_bevel_start;
 if (e454 < e455) {
 let e457 = v37_along;
 let e458 = v15_bevel_start_A_mid;
 let e461 = v42_coord_A_bevel_start;
 let e463 = v15_bevel_start_A_mid;
 let e470 = v42_coord_A_bevel_start;
 let e471 = sqr(e470);
 let e473 = v41_spline_start_A_bevel_start;
 v37_along = (e457 + (((a_l_coord * rt::cos(e458)) * e461) + (((0.5f32 * (1.0f32 - (a_l_coord * rt::cos(e463)))) * e471) / e473)));
 } else {
 let e477 = v37_along;
 let e478 = v41_spline_start_A_bevel_start;
 let e481 = v15_bevel_start_A_mid;
 let e487 = v42_coord_A_bevel_start;
 v37_along = (e477 + ((e478 * (((0.5f32 * a_l_coord) * rt::cos(e481)) - 0.5f32)) + e487));
 }
 let e490 = v4_edge_A_coord;
 let e491 = v1_edge_A_mid;
 if (e490 < e491) {
 let e493 = v37_along;
 v37_along = (e493 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e498 = v36_l_mid;
 let e499 = v15_bevel_start_A_mid;
 let e502 = v41_spline_start_A_bevel_start;
 let e503 = v36_l_mid;
 let e510 = v5_edge_A_bevel_start;
 v43_normalize_based_on_l_mid = (((e498 * rt::tan(e499)) + (e502 * ((0.5f32 * e503) + 0.5f32))) + (a_roundness * e510));
 let e514 = v15_bevel_start_A_mid;
 let e517 = v41_spline_start_A_bevel_start;
 let e520 = v15_bevel_start_A_mid;
 let e527 = v5_edge_A_bevel_start;
 v44_normalize_based_on_l_coord = (((a_l_coord * rt::sin(e514)) + (e517 * (((0.5f32 * a_l_coord) * rt::cos(e520)) + 0.5f32))) + (a_roundness * e527));
 let e531 = v37_along;
 let e532 = v43_normalize_based_on_l_mid;
 let e533 = v44_normalize_based_on_l_coord;
 let e534 = v42_coord_A_bevel_start;
 let e535 = v5_edge_A_bevel_start;
 v37_along = (e531 / rt::mix(e532, e533, (e534 / e535)));
 }
 let e539 = v15_bevel_start_A_mid;
 let e541 = v41_spline_start_A_bevel_start;
 let e543 = v5_edge_A_bevel_start;
 v38_most = ((rt::tan(e539) + e541) + (a_roundness * e543));
 let e546 = v36_l_mid;
 let e547 = v37_along;
 let e548 = v38_most;
 let e549 = v3_segment_id;
 let e550 = v2_edge_A_next_edge;
 let e552 = v1_edge_A_mid;
 let e553 = ((e549 * e550) + e552);
 return Vec4::new(e546, e547, e548, e553);
 }
 } else {
 let e555 = v6_last_mid_A_x_axis;
 let e556 = v8_inner_last_bevel_start_A_x_axis;
 v45_inner_last_bevel_start_A_last_mid = (e555 - e556);
 let e559 = v0_x_axis_A_coord;
 let e561 = v7_last_edge_A_x_axis;
 let e563 = v8_inner_last_bevel_start_A_x_axis;
 if (e559 >= ((TAU - e561) + e563)) {
 let e568 = v0_x_axis_A_coord;
 let e570 = v8_inner_last_bevel_start_A_x_axis;
 v46_ = (e568 < (TAU - e570));
 } else {
 v46_ = false;
 }
 let e574 = v46_;
 if e574 {
 let e581 = v1_edge_A_mid;
 let e583 = v6_last_mid_A_x_axis;
 v50_l_mid_R_l_last_mid = (rt::cos(e581) / rt::cos(e583));
 let e587 = v6_last_mid_A_x_axis;
 let e588 = v4_edge_A_coord;
 v51_l_last_mid = (a_l_coord * rt::cos((e587 - e588)));
 let e593 = v50_l_mid_R_l_last_mid;
 let e594 = v51_l_last_mid;
 v47_l_mid = (e593 * e594);
 let e598 = v8_inner_last_bevel_start_A_x_axis;
 v52_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e598);
 let e601 = v50_l_mid_R_l_last_mid;
 let e602 = v51_l_last_mid;
 let e604 = v6_last_mid_A_x_axis;
 let e605 = v4_edge_A_coord;
 v48_along = ((e601 * e602) * rt::tan(rt::abs((e604 - e605))));
 let e610 = v4_edge_A_coord;
 let e611 = v6_last_mid_A_x_axis;
 if (e610 < e611) {
 let e613 = v48_along;
 v48_along = (e613 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e618 = v50_l_mid_R_l_last_mid;
 let e619 = v51_l_last_mid;
 let e620 = v45_inner_last_bevel_start_A_last_mid;
 let e623 = v52_spline_start_A_bevel_start;
 let e624 = v51_l_last_mid;
 let e631 = v8_inner_last_bevel_start_A_x_axis;
 v53_normalize_based_on_l_l_mid = (e618 * (((e619 * rt::tan(e620)) + (e623 * ((0.5f32 * e624) + 0.5f32))) + (a_roundness * e631)));
 let e636 = v48_along;
 let e637 = v53_normalize_based_on_l_l_mid;
 v48_along = (e636 / e637);
 }
 let e639 = v45_inner_last_bevel_start_A_last_mid;
 let e641 = v50_l_mid_R_l_last_mid;
 let e642 = v52_spline_start_A_bevel_start;
 let e643 = v50_l_mid_R_l_last_mid;
 let e649 = v8_inner_last_bevel_start_A_x_axis;
 v49_most = (rt::tan(e639) + (e641 * ((e642 * ((0.5f32 / e643) + 0.5f32)) + (a_roundness * e649))));
 let e654 = v47_l_mid;
 let e655 = v48_along;
 let e656 = v49_most;
 let e657 = v3_segment_id;
 let e658 = v2_edge_A_next_edge;
 let e660 = v6_last_mid_A_x_axis;
 let e661 = ((e657 * e658) + e660);
 return Vec4::new(e654, e655, e656, e661);
 } else {
 v54_nearest_edge_MSA_coord = rt::atan2(a_coord.y, a_coord.x);
 let e667 = v0_x_axis_A_coord;
 let e669 = v7_last_edge_A_x_axis;
 let e671 = v12_x_axis_A_outer_last_bevel_start;
 if (e667 >= ((TAU - e669) - e671)) {
 let e676 = v0_x_axis_A_coord;
 let e678 = v6_last_mid_A_x_axis;
 v55_ = (e676 < (TAU - e678));
 } else {
 v55_ = false;
 }
 let e682 = v55_;
 if e682 {
 let e683 = v54_nearest_edge_MSA_coord;
 let e684 = v7_last_edge_A_x_axis;
 v54_nearest_edge_MSA_coord = (e683 + e684);
 let e686 = v54_nearest_edge_MSA_coord;
 v54_nearest_edge_MSA_coord = (e686 * (-1.0f32));
 }
 let e697 = v54_nearest_edge_MSA_coord;
 let e700 = v10_last_circle_center.y;
 let e702 = v54_nearest_edge_MSA_coord;
 let e705 = v10_last_circle_center.x;
 let e708 = v54_nearest_edge_MSA_coord;
 let e711 = v10_last_circle_center.y;
 let e713 = v54_nearest_edge_MSA_coord;
 let e716 = v10_last_circle_center.x;
 let e719 = sqr(((rt::sin(e708) * e711) + (rt::cos(e713) * e716)));
 let e720 = v9_l_last_circle_radius;
 let e721 = sqr(e720);
 let e724 = v10_last_circle_center.x;
 let e725 = sqr(e724);
 let e728 = v10_last_circle_center.y;
 let e729 = sqr(e728);
 v60_l_coord_R_l_last_mid = (((rt::sin(e697) * e700) + (rt::cos(e702) * e705)) + rt::sqrt((((e719 + e721) - e725) - e729)));
 let e734 = v1_edge_A_mid;
 let e736 = v6_last_mid_A_x_axis;
 v61_l_mid_R_l_last_mid = (rt::cos(e734) / rt::cos(e736));
 let e740 = v60_l_coord_R_l_last_mid;
 v62_l_last_mid = (a_l_coord / e740);
 let e743 = v61_l_mid_R_l_last_mid;
 let e744 = v62_l_last_mid;
 v56_l_mid = (e743 * e744);
 let e746 = v54_nearest_edge_MSA_coord;
 if (e746 < 0.0f32) {
 let e751 = v8_inner_last_bevel_start_A_x_axis;
 v63_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e751);
 let e754 = v8_inner_last_bevel_start_A_x_axis;
 let e755 = v54_nearest_edge_MSA_coord;
 v64_coord_A_bevel_start = (e754 - rt::abs(e755));
 let e759 = v61_l_mid_R_l_last_mid;
 let e761 = v45_inner_last_bevel_start_A_last_mid;
 v57_along = ((e759 * a_l_coord) * rt::sin(e761));
 let e764 = v64_coord_A_bevel_start;
 let e765 = v63_spline_start_A_bevel_start;
 if (e764 < e765) {
 let e767 = v57_along;
 let e768 = v61_l_mid_R_l_last_mid;
 let e769 = v45_inner_last_bevel_start_A_last_mid;
 let e772 = v64_coord_A_bevel_start;
 let e774 = v45_inner_last_bevel_start_A_last_mid;
 let e781 = v64_coord_A_bevel_start;
 let e782 = sqr(e781);
 let e784 = v63_spline_start_A_bevel_start;
 v57_along = (e767 + (e768 * (((a_l_coord * rt::cos(e769)) * e772) + (((0.5f32 * (1.0f32 - (a_l_coord * rt::cos(e774)))) * e782) / e784))));
 } else {
 let e789 = v57_along;
 let e790 = v61_l_mid_R_l_last_mid;
 let e791 = v63_spline_start_A_bevel_start;
 let e794 = v45_inner_last_bevel_start_A_last_mid;
 let e800 = v64_coord_A_bevel_start;
 v57_along = (e789 + (e790 * ((e791 * (((0.5f32 * a_l_coord) * rt::cos(e794)) - 0.5f32)) + e800)));
 }
 let e804 = v4_edge_A_coord;
 let e805 = v6_last_mid_A_x_axis;
 if (e804 < e805) {
 let e807 = v57_along;
 v57_along = (e807 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e812 = v62_l_last_mid;
 let e813 = v45_inner_last_bevel_start_A_last_mid;
 let e816 = v63_spline_start_A_bevel_start;
 let e817 = v62_l_last_mid;
 let e824 = v8_inner_last_bevel_start_A_x_axis;
 v65_normalize_based_on_l_l_mid = (((e812 * rt::tan(e813)) + (e816 * ((0.5f32 * e817) + 0.5f32))) + (a_roundness * e824));
 let e828 = v45_inner_last_bevel_start_A_last_mid;
 let e831 = v63_spline_start_A_bevel_start;
 let e834 = v45_inner_last_bevel_start_A_last_mid;
 let e841 = v8_inner_last_bevel_start_A_x_axis;
 v66_normalize_based_on_l_coord = (((a_l_coord * rt::sin(e828)) + (e831 * (((0.5f32 * a_l_coord) * rt::cos(e834)) + 0.5f32))) + (a_roundness * e841));
 let e845 = v57_along;
 let e846 = v61_l_mid_R_l_last_mid;
 let e847 = v65_normalize_based_on_l_l_mid;
 let e848 = v66_normalize_based_on_l_coord;
 let e849 = v64_coord_A_bevel_start;
 let e850 = v8_inner_last_bevel_start_A_x_axis;
 v57_along = (e845 / (e846 * rt::mix(e847, e848, (e849 / e850))));
 }
 let e855 = v45_inner_last_bevel_start_A_last_mid;
 let e857 = v61_l_mid_R_l_last_mid;
 let e858 = v63_spline_start_A_bevel_start;
 let e859 = v61_l_mid_R_l_last_mid;
 let e865 = v8_inner_last_bevel_start_A_x_axis;
 v58_most = (rt::tan(e855) + (e857 * ((e858 * ((0.5f32 / e859) + 0.5f32)) + (a_roundness * e865))));
 let e870 = v3_segment_id;
 let e871 = v2_edge_A_next_edge;
 let e873 = v6_last_mid_A_x_axis;
 v59_x_axis_A_mid = ((e870 * e871) + e873);
 } else {
 let e875 = v1_edge_A_mid;
 let e876 = v12_x_axis_A_outer_last_bevel_start;
 let e879 = v1_edge_A_mid;
 v67_bend = (1.0f32 - (rt::tan((e875 - e876)) / rt::tan(e879)));
 let e885 = v67_bend;
 let e888 = v12_x_axis_A_outer_last_bevel_start;
 v68_spline_start_outer_last_bevel_start = ((1.0f32 - e885) * e888);
 let e891 = v12_x_axis_A_outer_last_bevel_start;
 let e892 = v54_nearest_edge_MSA_coord;
 v69_coord_A_bevel_start = (e891 - rt::abs(e892));
 let e896 = v13_outer_last_bevel_start_A_mid;
 v57_along = (a_l_coord * rt::sin(e896));
 let e899 = v69_coord_A_bevel_start;
 let e900 = v68_spline_start_outer_last_bevel_start;
 if (e899 < e900) {
 let e902 = v57_along;
 let e903 = v13_outer_last_bevel_start_A_mid;
 let e906 = v69_coord_A_bevel_start;
 let e908 = v13_outer_last_bevel_start_A_mid;
 let e915 = v69_coord_A_bevel_start;
 let e916 = sqr(e915);
 let e918 = v68_spline_start_outer_last_bevel_start;
 v57_along = (e902 + (((a_l_coord * rt::cos(e903)) * e906) + (((0.5f32 * (1.0f32 - (a_l_coord * rt::cos(e908)))) * e916) / e918)));
 } else {
 let e922 = v57_along;
 let e923 = v68_spline_start_outer_last_bevel_start;
 let e926 = v13_outer_last_bevel_start_A_mid;
 let e932 = v69_coord_A_bevel_start;
 v57_along = (e922 + ((e923 * (((0.5f32 * a_l_coord) * rt::cos(e926)) - 0.5f32)) + e932));
 }
 let e935 = v4_edge_A_coord;
 let e936 = v1_edge_A_mid;
 if (e935 < e936) {
 let e938 = v57_along;
 v57_along = (e938 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e943 = v56_l_mid;
 let e944 = v13_outer_last_bevel_start_A_mid;
 let e947 = v68_spline_start_outer_last_bevel_start;
 let e948 = v56_l_mid;
 let e955 = v67_bend;
 let e956 = v12_x_axis_A_outer_last_bevel_start;
 v70_normalize_based_on_l_mid = (((e943 * rt::tan(e944)) + (e947 * ((0.5f32 * e948) + 0.5f32))) + (e955 * e956));
 let e960 = v13_outer_last_bevel_start_A_mid;
 let e963 = v68_spline_start_outer_last_bevel_start;
 let e966 = v13_outer_last_bevel_start_A_mid;
 let e973 = v67_bend;
 let e974 = v12_x_axis_A_outer_last_bevel_start;
 v71_normalize_based_on_l_coord = (((a_l_coord * rt::sin(e960)) + (e963 * (((0.5f32 * a_l_coord) * rt::cos(e966)) + 0.5f32))) + (e973 * e974));
 let e978 = v57_along;
 let e979 = v70_normalize_based_on_l_mid;
 let e980 = v71_normalize_based_on_l_coord;
 let e981 = v69_coord_A_bevel_start;
 let e982 = v12_x_axis_A_outer_last_bevel_start;
 v57_along = (e978 / rt::mix(e979, e980, (e981 / e982)));
 }
 let e986 = v1_edge_A_mid;
 let e987 = v5_edge_A_bevel_start;
 v72_bevel_start_A_mid = (e986 - e987);
 let e992 = v5_edge_A_bevel_start;
 v73_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e992);
 let e995 = v72_bevel_start_A_mid;
 let e997 = v73_spline_start_A_bevel_start;
 let e999 = v5_edge_A_bevel_start;
 v58_most = ((rt::tan(e995) + e997) + (a_roundness * e999));
 let e1002 = v3_segment_id;
 let e1003 = v2_edge_A_next_edge;
 let e1005 = v1_edge_A_mid;
 v59_x_axis_A_mid = ((e1002 * e1003) + e1005);
 }
 let e1007 = v56_l_mid;
 let e1008 = v57_along;
 let e1009 = v58_most;
 let e1010 = v59_x_axis_A_mid;
 return Vec4::new(e1007, e1008, e1009, e1010);
 }
 }
 unreachable!()
}
#[inline]
pub fn n_radial_tiling(a_unit: u32, a_sides: f32, a_roundness: f32, a_coord: Vec2) -> Vec4 {
 let mut v0_l_coord: f32 = 0.0f32;
 let mut v1_r: Vec4 = Vec4::splat(0.0f32);
 let mut v2_x_axis_A_coord: f32 = 0.0f32;
 let mut v3_edge_A_mid: f32 = 0.0f32;
 let mut v4_edge_A_next_edge: f32 = 0.0f32;
 let mut v5_segment_id: f32 = 0.0f32;
 let mut v6_edge_A_coord: f32 = 0.0f32;
 let mut v7_l_mid: f32 = 0.0f32;
 let mut v8_along: f32 = 0.0f32;
 let mut v9_most: f32 = 0.0f32;
 let mut v10_: bool = false;
 let mut v11_along: f32 = 0.0f32;
 let mut v12_edge_A_bevel_start: f32 = 0.0f32;
 let mut v13_bevel_start_A_mid: f32 = 0.0f32;
 let mut v14_: bool = false;
 let mut v15_nearest_edge_SA_coord: f32 = 0.0f32;
 let mut v16_l_mid: f32 = 0.0f32;
 let mut v17_along: f32 = 0.0f32;
 let mut v18_most: f32 = 0.0f32;
 let mut v19_l_circle_center: f32 = 0.0f32;
 let mut v20_l_coord_R_l_bevel_start: f32 = 0.0f32;
 let mut v21_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v22_coord_A_bevel_start: f32 = 0.0f32;
 let mut v23_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v24_normalize_based_on_l_coord: f32 = 0.0f32;
 let mut v25_l_mid: f32 = 0.0f32;
 let mut v26_along: f32 = 0.0f32;
 let mut v27_most: f32 = 0.0f32;
 let mut v28_spline_start_A_bevel_start: f32 = 0.0f32;
 let mut v29_normalize_based_on_l_mid: f32 = 0.0f32;
 let mut v30_x_axis_A_coord: f32 = 0.0f32;
 let mut v31_edge_A_mid: f32 = 0.0f32;
 let mut v32_edge_A_next_edge: f32 = 0.0f32;
 let mut v33_segment_id: f32 = 0.0f32;
 let mut v34_edge_A_coord: f32 = 0.0f32;
 let mut v35_last_mid_A_x_axis: f32 = 0.0f32;
 let mut v36_last_edge_A_x_axis: f32 = 0.0f32;
 let mut v37_l_mid: f32 = 0.0f32;
 let mut v38_along: f32 = 0.0f32;
 let mut v39_most: f32 = 0.0f32;
 let mut v40_l_mid: f32 = 0.0f32;
 let mut v41_along: f32 = 0.0f32;
 let mut v42_most: f32 = 0.0f32;
 let mut v43_l_mid_R_l_last_mid: f32 = 0.0f32;
 let mut v44_l_last_mid: f32 = 0.0f32;
 let mut v45_: bool = false;
 let e5 = sqr(a_coord.x);
 let e7 = sqr(a_coord.y);
 v0_l_coord = rt::sqrt((e5 + e7));
 if (rt::fract(a_sides) == 0.0f32) {
 v2_x_axis_A_coord = (rt::atan2(a_coord.y, a_coord.x) + ((if (a_coord.y < 0.0f32) { 1.0f32 } else { 0.0f32 }) * TAU));
 v3_edge_A_mid = (PI / a_sides);
 let e33 = v3_edge_A_mid;
 v4_edge_A_next_edge = (2.0f32 * e33);
 let e37 = v2_x_axis_A_coord;
 let e38 = v4_edge_A_next_edge;
 v5_segment_id = rt::floor((e37 / e38));
 let e42 = v2_x_axis_A_coord;
 let e43 = v5_segment_id;
 let e44 = v4_edge_A_next_edge;
 v6_edge_A_coord = (e42 - (e43 * e44));
 if (a_roundness == 0.0f32) {
 let e56 = v0_l_coord;
 let e57 = v3_edge_A_mid;
 let e58 = v6_edge_A_coord;
 v7_l_mid = (e56 * rt::cos((e57 - e58)));
 let e62 = v7_l_mid;
 let e63 = v3_edge_A_mid;
 let e64 = v6_edge_A_coord;
 v8_along = (e62 * rt::tan(rt::abs((e63 - e64))));
 let e69 = v6_edge_A_coord;
 let e70 = v3_edge_A_mid;
 if (e69 < e70) {
 let e72 = v8_along;
 v8_along = (e72 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 v10_ = (a_sides != 2.0f32);
 } else {
 v10_ = false;
 }
 let e82 = v10_;
 if e82 {
 let e83 = v8_along;
 let e84 = v7_l_mid;
 let e85 = v3_edge_A_mid;
 v8_along = (e83 / (e84 * rt::tan(e85)));
 }
 let e89 = v3_edge_A_mid;
 v9_most = (if (a_sides != 2.0f32) { rt::tan(e89) } else { 0.0f32 });
 let e95 = v7_l_mid;
 let e96 = v8_along;
 let e97 = v9_most;
 let e98 = v5_segment_id;
 let e99 = v4_edge_A_next_edge;
 let e101 = v3_edge_A_mid;
 let e102 = ((e98 * e99) + e101);
 v1_r = Vec4::new(e95, e96, e97, e102);
 } else {
 if (a_roundness == 1.0f32) {
 let e108 = v3_edge_A_mid;
 let e109 = v6_edge_A_coord;
 v11_along = rt::abs((e108 - e109));
 let e112 = v6_edge_A_coord;
 let e113 = v3_edge_A_mid;
 if (e112 < e113) {
 let e115 = v11_along;
 v11_along = (e115 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e120 = v11_along;
 let e121 = v3_edge_A_mid;
 v11_along = (e120 / e121);
 }
 let e123 = v0_l_coord;
 let e124 = v11_along;
 let e125 = v3_edge_A_mid;
 let e126 = v5_segment_id;
 let e127 = v4_edge_A_next_edge;
 let e129 = v3_edge_A_mid;
 let e130 = ((e126 * e127) + e129);
 v1_r = Vec4::new(e123, e124, e125, e130);
 } else {
 let e132 = v3_edge_A_mid;
 let e135 = v3_edge_A_mid;
 v12_edge_A_bevel_start = (e132 - rt::atan(((1.0f32 - a_roundness) * rt::tan(e135))));
 let e141 = v3_edge_A_mid;
 let e142 = v12_edge_A_bevel_start;
 v13_bevel_start_A_mid = (e141 - e142);
 let e145 = v6_edge_A_coord;
 let e146 = v4_edge_A_next_edge;
 let e147 = v12_edge_A_bevel_start;
 if (!(e145 >= (e146 - e147))) {
 let e153 = v6_edge_A_coord;
 let e154 = v12_edge_A_bevel_start;
 v14_ = (e153 < e154);
 } else {
 v14_ = true;
 }
 let e157 = v14_;
 if e157 {
 let e158 = v6_edge_A_coord;
 let e159 = v6_edge_A_coord;
 let e160 = v3_edge_A_mid;
 let e165 = v4_edge_A_next_edge;
 v15_nearest_edge_SA_coord = (e158 - ((if (e159 > e160) { 1.0f32 } else { 0.0f32 }) * e165));
 let e177 = v3_edge_A_mid;
 v19_l_circle_center = ((1.0f32 - a_roundness) / rt::cos(e177));
 let e181 = v15_nearest_edge_SA_coord;
 let e183 = v19_l_circle_center;
 let e185 = v15_nearest_edge_SA_coord;
 let e187 = v19_l_circle_center;
 let e189 = sqr((rt::cos(e185) * e187));
 let e190 = sqr(a_roundness);
 let e192 = v19_l_circle_center;
 let e193 = sqr(e192);
 v20_l_coord_R_l_bevel_start = ((rt::cos(e181) * e183) + rt::sqrt(((e189 + e190) - e193)));
 let e198 = v0_l_coord;
 let e199 = v20_l_coord_R_l_bevel_start;
 v16_l_mid = (e198 / e199);
 let e203 = v12_edge_A_bevel_start;
 v21_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e203);
 let e206 = v12_edge_A_bevel_start;
 let e207 = v15_nearest_edge_SA_coord;
 v22_coord_A_bevel_start = (e206 - rt::abs(e207));
 let e211 = v0_l_coord;
 let e212 = v13_bevel_start_A_mid;
 v17_along = (e211 * rt::sin(e212));
 let e215 = v22_coord_A_bevel_start;
 let e216 = v21_spline_start_A_bevel_start;
 if (e215 < e216) {
 let e218 = v17_along;
 let e219 = v0_l_coord;
 let e220 = v13_bevel_start_A_mid;
 let e223 = v22_coord_A_bevel_start;
 let e225 = v0_l_coord;
 let e226 = v13_bevel_start_A_mid;
 let e233 = v22_coord_A_bevel_start;
 let e234 = sqr(e233);
 let e236 = v21_spline_start_A_bevel_start;
 v17_along = (e218 + (((e219 * rt::cos(e220)) * e223) + (((0.5f32 * (1.0f32 - (e225 * rt::cos(e226)))) * e234) / e236)));
 } else {
 let e240 = v17_along;
 let e241 = v21_spline_start_A_bevel_start;
 let e242 = v0_l_coord;
 let e245 = v13_bevel_start_A_mid;
 let e251 = v22_coord_A_bevel_start;
 v17_along = (e240 + ((e241 * (((0.5f32 * e242) * rt::cos(e245)) - 0.5f32)) + e251));
 }
 let e254 = v6_edge_A_coord;
 let e255 = v3_edge_A_mid;
 if (e254 < e255) {
 let e257 = v17_along;
 v17_along = (e257 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e262 = v16_l_mid;
 let e263 = v13_bevel_start_A_mid;
 let e266 = v21_spline_start_A_bevel_start;
 let e267 = v16_l_mid;
 let e274 = v12_edge_A_bevel_start;
 v23_normalize_based_on_l_mid = (((e262 * rt::tan(e263)) + (e266 * ((0.5f32 * e267) + 0.5f32))) + (a_roundness * e274));
 let e278 = v0_l_coord;
 let e279 = v13_bevel_start_A_mid;
 let e282 = v21_spline_start_A_bevel_start;
 let e283 = v0_l_coord;
 let e286 = v13_bevel_start_A_mid;
 let e293 = v12_edge_A_bevel_start;
 v24_normalize_based_on_l_coord = (((e278 * rt::sin(e279)) + (e282 * (((0.5f32 * e283) * rt::cos(e286)) + 0.5f32))) + (a_roundness * e293));
 let e297 = v17_along;
 let e298 = v23_normalize_based_on_l_mid;
 let e299 = v24_normalize_based_on_l_coord;
 let e300 = v22_coord_A_bevel_start;
 let e301 = v12_edge_A_bevel_start;
 v17_along = (e297 / rt::mix(e298, e299, (e300 / e301)));
 }
 let e305 = v13_bevel_start_A_mid;
 let e307 = v21_spline_start_A_bevel_start;
 let e309 = v12_edge_A_bevel_start;
 v18_most = ((rt::tan(e305) + e307) + (a_roundness * e309));
 let e312 = v16_l_mid;
 let e313 = v17_along;
 let e314 = v18_most;
 let e315 = v5_segment_id;
 let e316 = v4_edge_A_next_edge;
 let e318 = v3_edge_A_mid;
 let e319 = ((e315 * e316) + e318);
 v1_r = Vec4::new(e312, e313, e314, e319);
 } else {
 let e327 = v0_l_coord;
 let e328 = v3_edge_A_mid;
 let e329 = v6_edge_A_coord;
 v25_l_mid = (e327 * rt::cos((e328 - e329)));
 let e335 = v12_edge_A_bevel_start;
 v28_spline_start_A_bevel_start = ((1.0f32 - a_roundness) * e335);
 let e338 = v25_l_mid;
 let e339 = v3_edge_A_mid;
 let e340 = v6_edge_A_coord;
 v26_along = (e338 * rt::tan(rt::abs((e339 - e340))));
 let e345 = v6_edge_A_coord;
 let e346 = v3_edge_A_mid;
 if (e345 < e346) {
 let e348 = v26_along;
 v26_along = (e348 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e353 = v25_l_mid;
 let e354 = v13_bevel_start_A_mid;
 let e357 = v28_spline_start_A_bevel_start;
 let e358 = v25_l_mid;
 let e365 = v12_edge_A_bevel_start;
 v29_normalize_based_on_l_mid = (((e353 * rt::tan(e354)) + (e357 * ((0.5f32 * e358) + 0.5f32))) + (a_roundness * e365));
 let e369 = v26_along;
 let e370 = v29_normalize_based_on_l_mid;
 v26_along = (e369 / e370);
 }
 let e372 = v13_bevel_start_A_mid;
 let e374 = v28_spline_start_A_bevel_start;
 let e376 = v12_edge_A_bevel_start;
 v27_most = ((rt::tan(e372) + e374) + (a_roundness * e376));
 let e379 = v25_l_mid;
 let e380 = v26_along;
 let e381 = v27_most;
 let e382 = v5_segment_id;
 let e383 = v4_edge_A_next_edge;
 let e385 = v3_edge_A_mid;
 let e386 = ((e382 * e383) + e385);
 v1_r = Vec4::new(e379, e380, e381, e386);
 }
 }
 }
 } else {
 if (a_roundness == 0.0f32) {
 v30_x_axis_A_coord = (rt::atan2(a_coord.y, a_coord.x) + ((if (a_coord.y < 0.0f32) { 1.0f32 } else { 0.0f32 }) * TAU));
 v31_edge_A_mid = (PI / a_sides);
 let e406 = v31_edge_A_mid;
 v32_edge_A_next_edge = (2.0f32 * e406);
 let e410 = v30_x_axis_A_coord;
 let e411 = v32_edge_A_next_edge;
 v33_segment_id = rt::floor((e410 / e411));
 let e415 = v30_x_axis_A_coord;
 let e416 = v33_segment_id;
 let e417 = v32_edge_A_next_edge;
 v34_edge_A_coord = (e415 - (e416 * e417));
 let e423 = v31_edge_A_mid;
 v35_last_mid_A_x_axis = (PI - (rt::floor(a_sides) * e423));
 let e427 = v35_last_mid_A_x_axis;
 v36_last_edge_A_x_axis = (2.0f32 * e427);
 let e431 = v30_x_axis_A_coord;
 let e433 = v36_last_edge_A_x_axis;
 if (e431 < (TAU - e433)) {
 let e442 = v0_l_coord;
 let e443 = v31_edge_A_mid;
 let e444 = v34_edge_A_coord;
 v37_l_mid = (e442 * rt::cos((e443 - e444)));
 let e448 = v37_l_mid;
 let e449 = v31_edge_A_mid;
 let e450 = v34_edge_A_coord;
 v38_along = (e448 * rt::tan(rt::abs((e449 - e450))));
 let e455 = v34_edge_A_coord;
 let e456 = v31_edge_A_mid;
 if (e455 < e456) {
 let e458 = v38_along;
 v38_along = (e458 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e463 = v38_along;
 let e464 = v37_l_mid;
 let e465 = v31_edge_A_mid;
 v38_along = (e463 / (e464 * rt::tan(e465)));
 }
 let e469 = v31_edge_A_mid;
 v39_most = rt::tan(e469);
 let e471 = v37_l_mid;
 let e472 = v38_along;
 let e473 = v39_most;
 let e474 = v33_segment_id;
 let e475 = v32_edge_A_next_edge;
 let e477 = v31_edge_A_mid;
 let e478 = ((e474 * e475) + e477);
 v1_r = Vec4::new(e471, e472, e473, e478);
 } else {
 let e486 = v31_edge_A_mid;
 let e488 = v35_last_mid_A_x_axis;
 v43_l_mid_R_l_last_mid = (rt::cos(e486) / rt::cos(e488));
 let e492 = v0_l_coord;
 let e493 = v35_last_mid_A_x_axis;
 let e494 = v34_edge_A_coord;
 v44_l_last_mid = (e492 * rt::cos((e493 - e494)));
 let e499 = v43_l_mid_R_l_last_mid;
 let e500 = v44_l_last_mid;
 v40_l_mid = (e499 * e500);
 let e502 = v43_l_mid_R_l_last_mid;
 let e503 = v44_l_last_mid;
 let e505 = v35_last_mid_A_x_axis;
 let e506 = v34_edge_A_coord;
 v41_along = ((e502 * e503) * rt::tan(rt::abs((e505 - e506))));
 let e511 = v34_edge_A_coord;
 let e512 = v35_last_mid_A_x_axis;
 if (e511 < e512) {
 let e514 = v41_along;
 v41_along = (e514 * (-1.0f32));
 }
 if (a_unit != 0u32) {
 let e519 = v41_along;
 let e520 = v43_l_mid_R_l_last_mid;
 let e521 = v44_l_last_mid;
 let e523 = v35_last_mid_A_x_axis;
 v41_along = (e519 / ((e520 * e521) * rt::tan(e523)));
 }
 let e527 = v35_last_mid_A_x_axis;
 v42_most = rt::tan(e527);
 let e529 = v40_l_mid;
 let e530 = v41_along;
 let e531 = v42_most;
 let e532 = v33_segment_id;
 let e533 = v32_edge_A_next_edge;
 let e535 = v35_last_mid_A_x_axis;
 let e536 = ((e532 * e533) + e535);
 v1_r = Vec4::new(e529, e530, e531, e536);
 }
 } else {
 let e538 = v0_l_coord;
 let e539 = tiling_uneven(a_unit, a_sides, a_roundness, a_coord, e538);
 v1_r = e539;
 }
 }
 if (a_coord.x == 0.0f32) {
 v45_ = (a_coord.y == 0.0f32);
 } else {
 v45_ = false;
 }
 let e549 = v45_;
 if e549 {
 v1_r.y = 0.0f32;
 }
 if (a_unit != 0u32) {
 let e556 = v1_r.y;
 v1_r.y = ((0.5f32 * e556) + 0.5f32);
 } else {
 let e562 = v1_r.x;
 v1_r.x = (e562 - 1.0f32);
 }
 let e565 = v1_r;
 return e565;
}
#[inline]
pub fn n_radial_segment(a_sides: f32, a_coord: Vec2) -> f32 {
 return rt::floor((a_sides * ((rt::atan2(a_coord.y, a_coord.x) / TAU) + (if (a_coord.y < 0.0f32) { 1.0f32 } else { 0.0f32 }))));
}
/// Every function a program can call, in the order of `DEFS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum Fn { NoiseValue, NoiseColor, WhiteNoise, Voronoi, Gabor, Wave, Magic, Gradient, Checker, Brick, BrickColor, ImageUv, EnvUv, BoxWeights, BoxUv, ImageDecode, BoxMix, Add, Sub, Mul, Div, Madd, Min, Max, Pow, Less, Greater, Abs, Sqrt, Floor, Fract, Sine, Cosine, Saturate, Math, Vadd, Vsub, Vmul, Vmadd, Vscale, Vnormalize, Vdot, Vlength, Vdistance, Vabs, Vmath, Vec, Splat, Average, Luminance, Mix, Vmix, Vmix3, Vsaturate, Blend, Clamp, MapRange, VmapRange, BrightContrast, Gamma, Invert, HueSat, ToRgb, FromRgb, Blackbody, BlackbodyPlain, Wavelength, ColorRamp, Curves, Ies, FloatCurve, Mapping, RotateEuler, RotateAxis, TransformPoint, TransformDir, TransformNormal, Window, Reflection, Flag, NegateBack, Fresnel, LayerFresnel, LayerFacing, RadialTangent, OrthogonalTangent, NormalMapTangent, OrNormal, NormalMapVector, NormalStrength, Bump, LightFalloff, OrVector, SkyPreetham, SkyNishita, CEmission, CHoldout, CTransparent, CPortal, CDiffuse, CTranslucent, CSheen, CToon, CGlossy, CRefraction, CGlass, CMetallic, CSubsurface, CHair, HairSigma, CHairChiang, CHairHuang, CPrincipled, CVolumeScatter, CVolumeAbsorb, CVolumeCoefficients, CVolumePrincipled, RadialTiling, RadialSegment }
pub static DEFS: &[FnDef] = &[
    FnDef { name: "n_noise_value", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::U, Ty::U, Ty::B], ret: &[("", Ty::F1)] },
    FnDef { name: "n_noise_color", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::U, Ty::U, Ty::B], ret: &[("", Ty::F4)] },
    FnDef { name: "n_white_noise", args: &[Ty::F3, Ty::F1, Ty::U], ret: &[("", Ty::F4)] },
    FnDef { name: "n_voronoi", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::U, Ty::U, Ty::U, Ty::B], ret: &[("distance", Ty::F1), ("color", Ty::F3), ("position", Ty::F3), ("w", Ty::F1), ("radius", Ty::F1)] },
    FnDef { name: "n_gabor", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::B], ret: &[("value", Ty::F1), ("phase", Ty::F1), ("intensity", Ty::F1)] },
    FnDef { name: "n_wave", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::U, Ty::U, Ty::U], ret: &[("", Ty::F1)] },
    FnDef { name: "n_magic", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_gradient", args: &[Ty::F3, Ty::U], ret: &[("", Ty::F1)] },
    FnDef { name: "n_checker", args: &[Ty::F3, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_brick", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::I, Ty::F1, Ty::I], ret: &[("", Ty::F2)] },
    FnDef { name: "n_brick_color", args: &[Ty::F2, Ty::F3, Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_image_uv", args: &[Ty::F3, Ty::U], ret: &[("", Ty::F2)] },
    FnDef { name: "n_env_uv", args: &[Ty::F3, Ty::B], ret: &[("", Ty::F2)] },
    FnDef { name: "n_box_weights", args: &[Ty::F3, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_box_uv", args: &[Ty::F3, Ty::F3, Ty::U], ret: &[("", Ty::F2)] },
    FnDef { name: "n_image_decode", args: &[Ty::F4, Ty::B, Ty::B], ret: &[("", Ty::F4)] },
    FnDef { name: "n_box_mix", args: &[Ty::F4, Ty::F4, Ty::F4, Ty::F3], ret: &[("", Ty::F4)] },
    FnDef { name: "n_add", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_sub", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_mul", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_div", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_madd", args: &[Ty::F1, Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_min", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_max", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_pow", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_less", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_greater", args: &[Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_abs", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_sqrt", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_floor", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_fract", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_sine", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_cosine", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_saturate", args: &[Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_math", args: &[Ty::F1, Ty::F1, Ty::F1, Ty::U], ret: &[("", Ty::F1)] },
    FnDef { name: "n_vadd", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vsub", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vmul", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vmadd", args: &[Ty::F3, Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vscale", args: &[Ty::F3, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vnormalize", args: &[Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vdot", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F1)] },
    FnDef { name: "n_vlength", args: &[Ty::F3], ret: &[("", Ty::F1)] },
    FnDef { name: "n_vdistance", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F1)] },
    FnDef { name: "n_vabs", args: &[Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vmath", args: &[Ty::F3, Ty::F3, Ty::F3, Ty::F1, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vec", args: &[Ty::F1, Ty::F1, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_splat", args: &[Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_average", args: &[Ty::F3], ret: &[("", Ty::F1)] },
    FnDef { name: "n_luminance", args: &[Ty::F3], ret: &[("", Ty::F1)] },
    FnDef { name: "n_mix", args: &[Ty::F1, Ty::F1, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_vmix", args: &[Ty::F1, Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vmix3", args: &[Ty::F3, Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_vsaturate", args: &[Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_blend", args: &[Ty::F1, Ty::F3, Ty::F3, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_clamp", args: &[Ty::F1, Ty::F1, Ty::F1, Ty::B], ret: &[("", Ty::F1)] },
    FnDef { name: "n_map_range", args: &[Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::U, Ty::B], ret: &[("", Ty::F1)] },
    FnDef { name: "n_vmap_range", args: &[Ty::F3, Ty::F3, Ty::F3, Ty::F3, Ty::F3, Ty::F3, Ty::U, Ty::B], ret: &[("", Ty::F3)] },
    FnDef { name: "n_bright_contrast", args: &[Ty::F3, Ty::F1, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_gamma", args: &[Ty::F3, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_invert", args: &[Ty::F1, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_hue_sat", args: &[Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_to_rgb", args: &[Ty::F3, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_from_rgb", args: &[Ty::F3, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_blackbody", args: &[Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_blackbody_plain", args: &[Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_wavelength", args: &[Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_color_ramp", args: &[Ty::F1, Ty::U, Ty::U, Ty::B], ret: &[("", Ty::F4)] },
    FnDef { name: "n_curves", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::U, Ty::U, Ty::B], ret: &[("", Ty::F3)] },
    FnDef { name: "n_ies", args: &[Ty::F3, Ty::F1, Ty::U], ret: &[("", Ty::F1)] },
    FnDef { name: "n_float_curve", args: &[Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::U, Ty::U, Ty::B], ret: &[("", Ty::F1)] },
    FnDef { name: "n_mapping", args: &[Ty::F3, Ty::F3, Ty::F3, Ty::F3, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_rotate_euler", args: &[Ty::F3, Ty::F3, Ty::F3, Ty::B], ret: &[("", Ty::F3)] },
    FnDef { name: "n_rotate_axis", args: &[Ty::F3, Ty::F3, Ty::F3, Ty::F1, Ty::B], ret: &[("", Ty::F3)] },
    FnDef { name: "n_transform_point", args: &[Ty::F3, Ty::F4, Ty::F4, Ty::F4], ret: &[("", Ty::F3)] },
    FnDef { name: "n_transform_dir", args: &[Ty::F3, Ty::F4, Ty::F4, Ty::F4], ret: &[("", Ty::F3)] },
    FnDef { name: "n_transform_normal", args: &[Ty::F3, Ty::F4, Ty::F4, Ty::F4], ret: &[("", Ty::F3)] },
    FnDef { name: "n_window", args: &[Ty::F3, Ty::F4, Ty::F4, Ty::F4], ret: &[("", Ty::F3)] },
    FnDef { name: "n_reflection", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_flag", args: &[Ty::F1, Ty::U], ret: &[("", Ty::F1)] },
    FnDef { name: "n_negate_back", args: &[Ty::F3, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_fresnel", args: &[Ty::F1, Ty::F3, Ty::F3, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_layer_fresnel", args: &[Ty::F1, Ty::F3, Ty::F3, Ty::F1], ret: &[("", Ty::F1)] },
    FnDef { name: "n_layer_facing", args: &[Ty::F1, Ty::F3, Ty::F3], ret: &[("", Ty::F1)] },
    FnDef { name: "n_radial_tangent", args: &[Ty::F3, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_orthogonal_tangent", args: &[Ty::F3, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_normal_map_tangent", args: &[Ty::F3, Ty::F1, Ty::F4, Ty::F3, Ty::B], ret: &[("", Ty::F4)] },
    FnDef { name: "n_or_normal", args: &[Ty::F3, Ty::F1, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_normal_map_vector", args: &[Ty::F3, Ty::B], ret: &[("", Ty::F3)] },
    FnDef { name: "n_normal_strength", args: &[Ty::F3, Ty::F3, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "n_bump", args: &[Ty::F3, Ty::F3, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::B], ret: &[("", Ty::F3)] },
    FnDef { name: "n_light_falloff", args: &[Ty::F1, Ty::F1, Ty::F1, Ty::U], ret: &[("", Ty::F1)] },
    FnDef { name: "n_or_vector", args: &[Ty::F4, Ty::F3], ret: &[("", Ty::F3)] },
    FnDef { name: "n_sky_preetham", args: &[Ty::F3, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "n_sky_nishita", args: &[Ty::F3, Ty::U, Ty::U, Ty::U], ret: &[("", Ty::F3)] },
    FnDef { name: "c_emission", args: &[Ty::F1, Ty::F3, Ty::F1], ret: &[] },
    FnDef { name: "c_holdout", args: &[Ty::F1], ret: &[] },
    FnDef { name: "c_transparent", args: &[Ty::F1, Ty::F3], ret: &[] },
    FnDef { name: "c_portal", args: &[Ty::F1, Ty::F3, Ty::F3, Ty::F3], ret: &[] },
    FnDef { name: "c_diffuse", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F3], ret: &[] },
    FnDef { name: "c_translucent", args: &[Ty::F1, Ty::F3, Ty::F3], ret: &[] },
    FnDef { name: "c_sheen", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F3, Ty::B], ret: &[] },
    FnDef { name: "c_toon", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::B], ret: &[] },
    FnDef { name: "c_glossy", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F3, Ty::U], ret: &[] },
    FnDef { name: "c_refraction", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::B], ret: &[] },
    FnDef { name: "c_glass", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::U], ret: &[] },
    FnDef { name: "c_metallic", args: &[Ty::F1, Ty::F3, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F3, Ty::F1, Ty::F1, Ty::U, Ty::B], ret: &[] },
    FnDef { name: "c_subsurface", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::U], ret: &[] },
    FnDef { name: "c_hair", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::B, Ty::B], ret: &[] },
    FnDef { name: "n_hair_sigma", args: &[Ty::U, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::F3, Ty::F1, Ty::F1, Ty::F1], ret: &[("", Ty::F3)] },
    FnDef { name: "c_hair_chiang", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F1], ret: &[] },
    FnDef { name: "c_hair_huang", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F1], ret: &[] },
    FnDef { name: "c_principled", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::F1, Ty::F3, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::F3, Ty::F1, Ty::F1, Ty::F1, Ty::U], ret: &[] },
    FnDef { name: "c_volume_scatter", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::U, Ty::F1, Ty::F1], ret: &[] },
    FnDef { name: "c_volume_absorb", args: &[Ty::F1, Ty::F3, Ty::F1], ret: &[] },
    FnDef { name: "c_volume_coefficients", args: &[Ty::F1, Ty::F3, Ty::F3, Ty::F3, Ty::U, Ty::F1, Ty::F1], ret: &[] },
    FnDef { name: "c_volume_principled", args: &[Ty::F1, Ty::F3, Ty::F1, Ty::F1, Ty::F3, Ty::F1, Ty::F3, Ty::F1, Ty::F3, Ty::F1], ret: &[] },
    FnDef { name: "n_radial_tiling", args: &[Ty::U, Ty::F1, Ty::F1, Ty::F2], ret: &[("", Ty::F4)] },
    FnDef { name: "n_radial_segment", args: &[Ty::F1, Ty::F2], ret: &[("", Ty::F1)] },
];
// One function each, which keeps their buffers out of one common stack frame.
#[inline(never)]
fn run_n_noise_value<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let a9 = a[9]; let a10 = a[10]; let a11 = a[11] != 0; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_noise_value(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6[0][l], a7[0][l], a8[0][l], a9, a10, a11); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_noise_color<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let a9 = a[9]; let a10 = a[10]; let a11 = a[11] != 0; let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_noise_color(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6[0][l], a7[0][l], a8[0][l], a9, a10, a11); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_white_noise<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = a[2]; let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_white_noise(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_voronoi<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let a9 = a[9]; let a10 = a[10]; let a11 = a[11]; let a12 = a[12] != 0; let mut o = [[0.0f32; L]; 9]; for l in 0..n { let x = n_voronoi(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6[0][l], a7[0][l], a8[0][l], a9, a10, a11, a12); o[0][l] = x.distance; o[1][l] = x.color.x; o[2][l] = x.color.y; o[3][l] = x.color.z; o[4][l] = x.position.x; o[5][l] = x.position.y; o[6][l] = x.position.z; o[7][l] = x.w; o[8][l] = x.radius; } put(r, to, &o); }
#[inline(never)]
fn run_n_gabor<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<3, L>(r, a[5]); let a6 = a[6] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_gabor(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l], Vec3::new(a5[0][l], a5[1][l], a5[2][l]), a6); o[0][l] = x.value; o[1][l] = x.phase; o[2][l] = x.intensity; } put(r, to, &o); }
#[inline(never)]
fn run_n_wave<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = a[7]; let a8 = a[8]; let a9 = a[9]; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_wave(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6[0][l], a7, a8, a9); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_magic<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = a[3]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_magic(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_gradient<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_gradient(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_checker<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_checker(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_brick<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = a[8] as i32; let a9 = get::<1, L>(r, a[9]); let a10 = a[10] as i32; let mut o = [[0.0f32; L]; 2]; for l in 0..n { let x = n_brick(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6[0][l], a7[0][l], a8, a9[0][l], a10); o[0][l] = x.x; o[1][l] = x.y; } put(r, to, &o); }
#[inline(never)]
fn run_n_brick_color<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<2, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_brick_color(Vec2::new(a0[0][l], a0[1][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_image_uv<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 2]; for l in 0..n { let x = n_image_uv(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; } put(r, to, &o); }
#[inline(never)]
fn run_n_env_uv<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1] != 0; let mut o = [[0.0f32; L]; 2]; for l in 0..n { let x = n_env_uv(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; } put(r, to, &o); }
#[inline(never)]
fn run_n_box_weights<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_box_weights(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_box_uv<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = a[2]; let mut o = [[0.0f32; L]; 2]; for l in 0..n { let x = n_box_uv(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2); o[0][l] = x.x; o[1][l] = x.y; } put(r, to, &o); }
#[inline(never)]
fn run_n_image_decode<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<4, L>(r, a[0]); let a1 = a[1] != 0; let a2 = a[2] != 0; let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_image_decode(Vec4::new(a0[0][l], a0[1][l], a0[2][l], a0[3][l]), a1, a2); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_box_mix<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<4, L>(r, a[0]); let a1 = get::<4, L>(r, a[1]); let a2 = get::<4, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_box_mix(Vec4::new(a0[0][l], a0[1][l], a0[2][l], a0[3][l]), Vec4::new(a1[0][l], a1[1][l], a1[2][l], a1[3][l]), Vec4::new(a2[0][l], a2[1][l], a2[2][l], a2[3][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_add<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_add(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_sub<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_sub(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_mul<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_mul(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_div<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_div(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_madd<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_madd(a0[0][l], a1[0][l], a2[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_min<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_min(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_max<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_max(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_pow<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_pow(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_less<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_less(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_greater<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_greater(a0[0][l], a1[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_abs<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_abs(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_sqrt<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_sqrt(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_floor<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_floor(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_fract<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_fract(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_sine<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_sine(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_cosine<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_cosine(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_saturate<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_saturate(a0[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_math<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = a[3]; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_math(a0[0][l], a1[0][l], a2[0][l], a3); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_vadd<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vadd(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vsub<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vsub(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vmul<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vmul(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vmadd<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vmadd(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vscale<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vscale(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vnormalize<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vnormalize(Vec3::new(a0[0][l], a0[1][l], a0[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vdot<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_vdot(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_vlength<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_vlength(Vec3::new(a0[0][l], a0[1][l], a0[2][l])); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_vdistance<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_vdistance(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_vabs<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vabs(Vec3::new(a0[0][l], a0[1][l], a0[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vmath<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = a[4]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vmath(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3[0][l], a4); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vec<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vec(a0[0][l], a1[0][l], a2[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_splat<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_splat(a0[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_average<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_average(Vec3::new(a0[0][l], a0[1][l], a0[2][l])); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_luminance<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_luminance(Vec3::new(a0[0][l], a0[1][l], a0[2][l])); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_mix<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_mix(a0[0][l], a1[0][l], a2[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_vmix<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vmix(a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vmix3<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vmix3(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_vsaturate<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vsaturate(Vec3::new(a0[0][l], a0[1][l], a0[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_blend<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = a[3]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_blend(a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_clamp<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = a[3] != 0; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_clamp(a0[0][l], a1[0][l], a2[0][l], a3); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_map_range<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = a[6]; let a7 = a[7] != 0; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_map_range(a0[0][l], a1[0][l], a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6, a7); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_vmap_range<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let a4 = get::<3, L>(r, a[4]); let a5 = get::<3, L>(r, a[5]); let a6 = a[6]; let a7 = a[7] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_vmap_range(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l]), Vec3::new(a4[0][l], a4[1][l], a4[2][l]), Vec3::new(a5[0][l], a5[1][l], a5[2][l]), a6, a7); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_bright_contrast<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_bright_contrast(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_gamma<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_gamma(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_invert<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_invert(a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_hue_sat<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_hue_sat(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2[0][l], a3[0][l], a4[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_to_rgb<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_to_rgb(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_from_rgb<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_from_rgb(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_blackbody<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_blackbody(a0[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_blackbody_plain<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_blackbody_plain(a0[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_wavelength<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_wavelength(a0[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_color_ramp<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = a[1]; let a2 = a[2]; let a3 = a[3] != 0; let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_color_ramp(ctx, a0[0][l], a1, a2, a3); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_curves<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = a[4]; let a5 = a[5]; let a6 = a[6] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_curves(ctx, a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], a4, a5, a6); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_ies<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = a[2]; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_ies(ctx, Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], a2); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_float_curve<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = a[4]; let a5 = a[5]; let a6 = a[6] != 0; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_float_curve(ctx, a0[0][l], a1[0][l], a2[0][l], a3[0][l], a4, a5, a6); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_mapping<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let a4 = a[4]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_mapping(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l]), a4); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_rotate_euler<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = a[3] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_rotate_euler(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_rotate_axis<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = a[4] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_rotate_axis(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3[0][l], a4); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_transform_point<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<4, L>(r, a[1]); let a2 = get::<4, L>(r, a[2]); let a3 = get::<4, L>(r, a[3]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_transform_point(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec4::new(a1[0][l], a1[1][l], a1[2][l], a1[3][l]), Vec4::new(a2[0][l], a2[1][l], a2[2][l], a2[3][l]), Vec4::new(a3[0][l], a3[1][l], a3[2][l], a3[3][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_transform_dir<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<4, L>(r, a[1]); let a2 = get::<4, L>(r, a[2]); let a3 = get::<4, L>(r, a[3]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_transform_dir(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec4::new(a1[0][l], a1[1][l], a1[2][l], a1[3][l]), Vec4::new(a2[0][l], a2[1][l], a2[2][l], a2[3][l]), Vec4::new(a3[0][l], a3[1][l], a3[2][l], a3[3][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_transform_normal<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<4, L>(r, a[1]); let a2 = get::<4, L>(r, a[2]); let a3 = get::<4, L>(r, a[3]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_transform_normal(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec4::new(a1[0][l], a1[1][l], a1[2][l], a1[3][l]), Vec4::new(a2[0][l], a2[1][l], a2[2][l], a2[3][l]), Vec4::new(a3[0][l], a3[1][l], a3[2][l], a3[3][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_window<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<4, L>(r, a[1]); let a2 = get::<4, L>(r, a[2]); let a3 = get::<4, L>(r, a[3]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_window(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec4::new(a1[0][l], a1[1][l], a1[2][l], a1[3][l]), Vec4::new(a2[0][l], a2[1][l], a2[2][l], a2[3][l]), Vec4::new(a3[0][l], a3[1][l], a3[2][l], a3[3][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_reflection<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_reflection(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_flag<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_flag(a0[0][l], a1); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_negate_back<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_negate_back(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_fresnel<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_fresnel(a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_layer_fresnel<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_layer_fresnel(a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3[0][l]); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_layer_facing<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_layer_facing(a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l])); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_radial_tangent<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_radial_tangent(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_orthogonal_tangent<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_orthogonal_tangent(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_normal_map_tangent<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<4, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let a4 = a[4] != 0; let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_normal_map_tangent(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], Vec4::new(a2[0][l], a2[1][l], a2[2][l], a2[3][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l]), a4); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_or_normal<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_or_normal(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1[0][l], Vec3::new(a2[0][l], a2[1][l], a2[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_normal_map_vector<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_normal_map_vector(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_normal_strength<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_normal_strength(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_bump<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let a9 = a[9] != 0; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_bump(Vec3::new(a0[0][l], a0[1][l], a0[2][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3[0][l], a4[0][l], a5[0][l], a6[0][l], a7[0][l], a8[0][l], a9); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_light_falloff<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = a[3]; let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_light_falloff(a0[0][l], a1[0][l], a2[0][l], a3); o[0][l] = x; } put(r, to, &o); }
#[inline(never)]
fn run_n_or_vector<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<4, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_or_vector(Vec4::new(a0[0][l], a0[1][l], a0[2][l], a0[3][l]), Vec3::new(a1[0][l], a1[1][l], a1[2][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_sky_preetham<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_sky_preetham(ctx, Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_n_sky_nishita<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<3, L>(r, a[0]); let a1 = a[1]; let a2 = a[2]; let a3 = a[3]; let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_sky_nishita(ctx, Vec3::new(a0[0][l], a0[1][l], a0[2][l]), a1, a2, a3); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_c_emission<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); for l in 0..n { c_emission(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l]); } }
#[inline(never)]
fn run_c_holdout<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); for l in 0..n { c_holdout(&mut out[l], &hits[l], a0[0][l]); } }
#[inline(never)]
fn run_c_transparent<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); for l in 0..n { c_transparent(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l])); } }
#[inline(never)]
fn run_c_portal<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); for l in 0..n { c_portal(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l])); } }
#[inline(never)]
fn run_c_diffuse<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); for l in 0..n { c_diffuse(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], Vec3::new(a3[0][l], a3[1][l], a3[2][l])); } }
#[inline(never)]
fn run_c_translucent<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); for l in 0..n { c_translucent(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l])); } }
#[inline(never)]
fn run_c_sheen<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let a4 = a[4] != 0; for l in 0..n { c_sheen(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], Vec3::new(a3[0][l], a3[1][l], a3[2][l]), a4); } }
#[inline(never)]
fn run_c_toon<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<3, L>(r, a[4]); let a5 = a[5] != 0; for l in 0..n { c_toon(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], Vec3::new(a4[0][l], a4[1][l], a4[2][l]), a5); } }
#[inline(never)]
fn run_c_glossy<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<3, L>(r, a[5]); let a6 = get::<3, L>(r, a[6]); let a7 = a[7]; for l in 0..n { c_glossy(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], a4[0][l], Vec3::new(a5[0][l], a5[1][l], a5[2][l]), Vec3::new(a6[0][l], a6[1][l], a6[2][l]), a7); } }
#[inline(never)]
fn run_c_refraction<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<3, L>(r, a[4]); let a5 = a[5] != 0; for l in 0..n { c_refraction(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], Vec3::new(a4[0][l], a4[1][l], a4[2][l]), a5); } }
#[inline(never)]
fn run_c_glass<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<3, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = a[7]; for l in 0..n { c_glass(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], Vec3::new(a4[0][l], a4[1][l], a4[2][l]), a5[0][l], a6[0][l], a7); } }
#[inline(never)]
fn run_c_metallic<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<3, L>(r, a[6]); let a7 = get::<3, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let a9 = get::<1, L>(r, a[9]); let a10 = a[10]; let a11 = a[11] != 0; for l in 0..n { c_metallic(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), a3[0][l], a4[0][l], a5[0][l], Vec3::new(a6[0][l], a6[1][l], a6[2][l]), Vec3::new(a7[0][l], a7[1][l], a7[2][l]), a8[0][l], a9[0][l], a10, a11); } }
#[inline(never)]
fn run_c_subsurface<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<3, L>(r, a[7]); let a8 = a[8]; for l in 0..n { c_subsurface(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], Vec3::new(a3[0][l], a3[1][l], a3[2][l]), a4[0][l], a5[0][l], a6[0][l], Vec3::new(a7[0][l], a7[1][l], a7[2][l]), a8); } }
#[inline(never)]
fn run_c_hair<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<3, L>(r, a[5]); let a6 = a[6] != 0; let a7 = a[7] != 0; for l in 0..n { c_hair(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], a4[0][l], Vec3::new(a5[0][l], a5[1][l], a5[2][l]), a6, a7); } }
#[inline(never)]
fn run_n_hair_sigma<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = a[0]; let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<3, L>(r, a[4]); let a5 = get::<3, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let mut o = [[0.0f32; L]; 3]; for l in 0..n { let x = n_hair_sigma(a0, Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], Vec3::new(a4[0][l], a4[1][l], a4[2][l]), Vec3::new(a5[0][l], a5[1][l], a5[2][l]), a6[0][l], a7[0][l], a8[0][l]); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; } put(r, to, &o); }
#[inline(never)]
fn run_c_hair_chiang<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); for l in 0..n { c_hair_chiang(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], a4[0][l], a5[0][l], a6[0][l]); } }
#[inline(never)]
fn run_c_hair_huang<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<3, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); for l in 0..n { c_hair_huang(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], a4[0][l], a5[0][l], Vec3::new(a6[0][l], a6[1][l], a6[2][l]), a7[0][l]); } }
#[inline(never)]
fn run_c_principled<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<3, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<1, L>(r, a[8]); let a9 = get::<1, L>(r, a[9]); let a10 = get::<3, L>(r, a[10]); let a11 = get::<1, L>(r, a[11]); let a12 = get::<1, L>(r, a[12]); let a13 = get::<1, L>(r, a[13]); let a14 = get::<1, L>(r, a[14]); let a15 = get::<3, L>(r, a[15]); let a16 = get::<1, L>(r, a[16]); let a17 = get::<1, L>(r, a[17]); let a18 = get::<3, L>(r, a[18]); let a19 = get::<1, L>(r, a[19]); let a20 = get::<1, L>(r, a[20]); let a21 = get::<1, L>(r, a[21]); let a22 = get::<1, L>(r, a[22]); let a23 = get::<3, L>(r, a[23]); let a24 = get::<3, L>(r, a[24]); let a25 = get::<1, L>(r, a[25]); let a26 = get::<1, L>(r, a[26]); let a27 = get::<3, L>(r, a[27]); let a28 = get::<3, L>(r, a[28]); let a29 = get::<1, L>(r, a[29]); let a30 = get::<1, L>(r, a[30]); let a31 = get::<1, L>(r, a[31]); let a32 = a[32]; for l in 0..n { c_principled(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], a4[0][l], a5[0][l], Vec3::new(a6[0][l], a6[1][l], a6[2][l]), a7[0][l], a8[0][l], a9[0][l], Vec3::new(a10[0][l], a10[1][l], a10[2][l]), a11[0][l], a12[0][l], a13[0][l], a14[0][l], Vec3::new(a15[0][l], a15[1][l], a15[2][l]), a16[0][l], a17[0][l], Vec3::new(a18[0][l], a18[1][l], a18[2][l]), a19[0][l], a20[0][l], a21[0][l], a22[0][l], Vec3::new(a23[0][l], a23[1][l], a23[2][l]), Vec3::new(a24[0][l], a24[1][l], a24[2][l]), a25[0][l], a26[0][l], Vec3::new(a27[0][l], a27[1][l], a27[2][l]), Vec3::new(a28[0][l], a28[1][l], a28[2][l]), a29[0][l], a30[0][l], a31[0][l], a32); } }
#[inline(never)]
fn run_c_volume_scatter<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = a[3]; let a4 = get::<1, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); for l in 0..n { c_volume_scatter(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3, a4[0][l], a5[0][l]); } }
#[inline(never)]
fn run_c_volume_absorb<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); for l in 0..n { c_volume_absorb(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l]); } }
#[inline(never)]
fn run_c_volume_coefficients<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<3, L>(r, a[2]); let a3 = get::<3, L>(r, a[3]); let a4 = a[4]; let a5 = get::<1, L>(r, a[5]); let a6 = get::<1, L>(r, a[6]); for l in 0..n { c_volume_coefficients(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), Vec3::new(a2[0][l], a2[1][l], a2[2][l]), Vec3::new(a3[0][l], a3[1][l], a3[2][l]), a4, a5[0][l], a6[0][l]); } }
#[inline(never)]
fn run_c_volume_principled<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<3, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<1, L>(r, a[3]); let a4 = get::<3, L>(r, a[4]); let a5 = get::<1, L>(r, a[5]); let a6 = get::<3, L>(r, a[6]); let a7 = get::<1, L>(r, a[7]); let a8 = get::<3, L>(r, a[8]); let a9 = get::<1, L>(r, a[9]); for l in 0..n { c_volume_principled(&mut out[l], &hits[l], a0[0][l], Vec3::new(a1[0][l], a1[1][l], a1[2][l]), a2[0][l], a3[0][l], Vec3::new(a4[0][l], a4[1][l], a4[2][l]), a5[0][l], Vec3::new(a6[0][l], a6[1][l], a6[2][l]), a7[0][l], Vec3::new(a8[0][l], a8[1][l], a8[2][l]), a9[0][l]); } }
#[inline(never)]
fn run_n_radial_tiling<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = a[0]; let a1 = get::<1, L>(r, a[1]); let a2 = get::<1, L>(r, a[2]); let a3 = get::<2, L>(r, a[3]); let mut o = [[0.0f32; L]; 4]; for l in 0..n { let x = n_radial_tiling(a0, a1[0][l], a2[0][l], Vec2::new(a3[0][l], a3[1][l])); o[0][l] = x.x; o[1][l] = x.y; o[2][l] = x.z; o[3][l] = x.w; } put(r, to, &o); }
#[inline(never)]
fn run_n_radial_segment<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) { let a0 = get::<1, L>(r, a[0]); let a1 = get::<2, L>(r, a[1]); let mut o = [[0.0f32; L]; 1]; for l in 0..n { let x = n_radial_segment(a0[0][l], Vec2::new(a1[0][l], a1[1][l])); o[0][l] = x; } put(r, to, &o); }
/// Runs one call for lanes 0..n. `a`: a register, or the value itself for integers and flags.
pub fn run<const L: usize>(f: Fn, a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) {
    let n = n.min(L);
    match f {
        Fn::NoiseValue => run_n_noise_value::<L>(a, to, r, n, ctx, hits, out),
        Fn::NoiseColor => run_n_noise_color::<L>(a, to, r, n, ctx, hits, out),
        Fn::WhiteNoise => run_n_white_noise::<L>(a, to, r, n, ctx, hits, out),
        Fn::Voronoi => run_n_voronoi::<L>(a, to, r, n, ctx, hits, out),
        Fn::Gabor => run_n_gabor::<L>(a, to, r, n, ctx, hits, out),
        Fn::Wave => run_n_wave::<L>(a, to, r, n, ctx, hits, out),
        Fn::Magic => run_n_magic::<L>(a, to, r, n, ctx, hits, out),
        Fn::Gradient => run_n_gradient::<L>(a, to, r, n, ctx, hits, out),
        Fn::Checker => run_n_checker::<L>(a, to, r, n, ctx, hits, out),
        Fn::Brick => run_n_brick::<L>(a, to, r, n, ctx, hits, out),
        Fn::BrickColor => run_n_brick_color::<L>(a, to, r, n, ctx, hits, out),
        Fn::ImageUv => run_n_image_uv::<L>(a, to, r, n, ctx, hits, out),
        Fn::EnvUv => run_n_env_uv::<L>(a, to, r, n, ctx, hits, out),
        Fn::BoxWeights => run_n_box_weights::<L>(a, to, r, n, ctx, hits, out),
        Fn::BoxUv => run_n_box_uv::<L>(a, to, r, n, ctx, hits, out),
        Fn::ImageDecode => run_n_image_decode::<L>(a, to, r, n, ctx, hits, out),
        Fn::BoxMix => run_n_box_mix::<L>(a, to, r, n, ctx, hits, out),
        Fn::Add => run_n_add::<L>(a, to, r, n, ctx, hits, out),
        Fn::Sub => run_n_sub::<L>(a, to, r, n, ctx, hits, out),
        Fn::Mul => run_n_mul::<L>(a, to, r, n, ctx, hits, out),
        Fn::Div => run_n_div::<L>(a, to, r, n, ctx, hits, out),
        Fn::Madd => run_n_madd::<L>(a, to, r, n, ctx, hits, out),
        Fn::Min => run_n_min::<L>(a, to, r, n, ctx, hits, out),
        Fn::Max => run_n_max::<L>(a, to, r, n, ctx, hits, out),
        Fn::Pow => run_n_pow::<L>(a, to, r, n, ctx, hits, out),
        Fn::Less => run_n_less::<L>(a, to, r, n, ctx, hits, out),
        Fn::Greater => run_n_greater::<L>(a, to, r, n, ctx, hits, out),
        Fn::Abs => run_n_abs::<L>(a, to, r, n, ctx, hits, out),
        Fn::Sqrt => run_n_sqrt::<L>(a, to, r, n, ctx, hits, out),
        Fn::Floor => run_n_floor::<L>(a, to, r, n, ctx, hits, out),
        Fn::Fract => run_n_fract::<L>(a, to, r, n, ctx, hits, out),
        Fn::Sine => run_n_sine::<L>(a, to, r, n, ctx, hits, out),
        Fn::Cosine => run_n_cosine::<L>(a, to, r, n, ctx, hits, out),
        Fn::Saturate => run_n_saturate::<L>(a, to, r, n, ctx, hits, out),
        Fn::Math => run_n_math::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vadd => run_n_vadd::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vsub => run_n_vsub::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vmul => run_n_vmul::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vmadd => run_n_vmadd::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vscale => run_n_vscale::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vnormalize => run_n_vnormalize::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vdot => run_n_vdot::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vlength => run_n_vlength::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vdistance => run_n_vdistance::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vabs => run_n_vabs::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vmath => run_n_vmath::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vec => run_n_vec::<L>(a, to, r, n, ctx, hits, out),
        Fn::Splat => run_n_splat::<L>(a, to, r, n, ctx, hits, out),
        Fn::Average => run_n_average::<L>(a, to, r, n, ctx, hits, out),
        Fn::Luminance => run_n_luminance::<L>(a, to, r, n, ctx, hits, out),
        Fn::Mix => run_n_mix::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vmix => run_n_vmix::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vmix3 => run_n_vmix3::<L>(a, to, r, n, ctx, hits, out),
        Fn::Vsaturate => run_n_vsaturate::<L>(a, to, r, n, ctx, hits, out),
        Fn::Blend => run_n_blend::<L>(a, to, r, n, ctx, hits, out),
        Fn::Clamp => run_n_clamp::<L>(a, to, r, n, ctx, hits, out),
        Fn::MapRange => run_n_map_range::<L>(a, to, r, n, ctx, hits, out),
        Fn::VmapRange => run_n_vmap_range::<L>(a, to, r, n, ctx, hits, out),
        Fn::BrightContrast => run_n_bright_contrast::<L>(a, to, r, n, ctx, hits, out),
        Fn::Gamma => run_n_gamma::<L>(a, to, r, n, ctx, hits, out),
        Fn::Invert => run_n_invert::<L>(a, to, r, n, ctx, hits, out),
        Fn::HueSat => run_n_hue_sat::<L>(a, to, r, n, ctx, hits, out),
        Fn::ToRgb => run_n_to_rgb::<L>(a, to, r, n, ctx, hits, out),
        Fn::FromRgb => run_n_from_rgb::<L>(a, to, r, n, ctx, hits, out),
        Fn::Blackbody => run_n_blackbody::<L>(a, to, r, n, ctx, hits, out),
        Fn::BlackbodyPlain => run_n_blackbody_plain::<L>(a, to, r, n, ctx, hits, out),
        Fn::Wavelength => run_n_wavelength::<L>(a, to, r, n, ctx, hits, out),
        Fn::ColorRamp => run_n_color_ramp::<L>(a, to, r, n, ctx, hits, out),
        Fn::Curves => run_n_curves::<L>(a, to, r, n, ctx, hits, out),
        Fn::Ies => run_n_ies::<L>(a, to, r, n, ctx, hits, out),
        Fn::FloatCurve => run_n_float_curve::<L>(a, to, r, n, ctx, hits, out),
        Fn::Mapping => run_n_mapping::<L>(a, to, r, n, ctx, hits, out),
        Fn::RotateEuler => run_n_rotate_euler::<L>(a, to, r, n, ctx, hits, out),
        Fn::RotateAxis => run_n_rotate_axis::<L>(a, to, r, n, ctx, hits, out),
        Fn::TransformPoint => run_n_transform_point::<L>(a, to, r, n, ctx, hits, out),
        Fn::TransformDir => run_n_transform_dir::<L>(a, to, r, n, ctx, hits, out),
        Fn::TransformNormal => run_n_transform_normal::<L>(a, to, r, n, ctx, hits, out),
        Fn::Window => run_n_window::<L>(a, to, r, n, ctx, hits, out),
        Fn::Reflection => run_n_reflection::<L>(a, to, r, n, ctx, hits, out),
        Fn::Flag => run_n_flag::<L>(a, to, r, n, ctx, hits, out),
        Fn::NegateBack => run_n_negate_back::<L>(a, to, r, n, ctx, hits, out),
        Fn::Fresnel => run_n_fresnel::<L>(a, to, r, n, ctx, hits, out),
        Fn::LayerFresnel => run_n_layer_fresnel::<L>(a, to, r, n, ctx, hits, out),
        Fn::LayerFacing => run_n_layer_facing::<L>(a, to, r, n, ctx, hits, out),
        Fn::RadialTangent => run_n_radial_tangent::<L>(a, to, r, n, ctx, hits, out),
        Fn::OrthogonalTangent => run_n_orthogonal_tangent::<L>(a, to, r, n, ctx, hits, out),
        Fn::NormalMapTangent => run_n_normal_map_tangent::<L>(a, to, r, n, ctx, hits, out),
        Fn::OrNormal => run_n_or_normal::<L>(a, to, r, n, ctx, hits, out),
        Fn::NormalMapVector => run_n_normal_map_vector::<L>(a, to, r, n, ctx, hits, out),
        Fn::NormalStrength => run_n_normal_strength::<L>(a, to, r, n, ctx, hits, out),
        Fn::Bump => run_n_bump::<L>(a, to, r, n, ctx, hits, out),
        Fn::LightFalloff => run_n_light_falloff::<L>(a, to, r, n, ctx, hits, out),
        Fn::OrVector => run_n_or_vector::<L>(a, to, r, n, ctx, hits, out),
        Fn::SkyPreetham => run_n_sky_preetham::<L>(a, to, r, n, ctx, hits, out),
        Fn::SkyNishita => run_n_sky_nishita::<L>(a, to, r, n, ctx, hits, out),
        Fn::CEmission => run_c_emission::<L>(a, to, r, n, ctx, hits, out),
        Fn::CHoldout => run_c_holdout::<L>(a, to, r, n, ctx, hits, out),
        Fn::CTransparent => run_c_transparent::<L>(a, to, r, n, ctx, hits, out),
        Fn::CPortal => run_c_portal::<L>(a, to, r, n, ctx, hits, out),
        Fn::CDiffuse => run_c_diffuse::<L>(a, to, r, n, ctx, hits, out),
        Fn::CTranslucent => run_c_translucent::<L>(a, to, r, n, ctx, hits, out),
        Fn::CSheen => run_c_sheen::<L>(a, to, r, n, ctx, hits, out),
        Fn::CToon => run_c_toon::<L>(a, to, r, n, ctx, hits, out),
        Fn::CGlossy => run_c_glossy::<L>(a, to, r, n, ctx, hits, out),
        Fn::CRefraction => run_c_refraction::<L>(a, to, r, n, ctx, hits, out),
        Fn::CGlass => run_c_glass::<L>(a, to, r, n, ctx, hits, out),
        Fn::CMetallic => run_c_metallic::<L>(a, to, r, n, ctx, hits, out),
        Fn::CSubsurface => run_c_subsurface::<L>(a, to, r, n, ctx, hits, out),
        Fn::CHair => run_c_hair::<L>(a, to, r, n, ctx, hits, out),
        Fn::HairSigma => run_n_hair_sigma::<L>(a, to, r, n, ctx, hits, out),
        Fn::CHairChiang => run_c_hair_chiang::<L>(a, to, r, n, ctx, hits, out),
        Fn::CHairHuang => run_c_hair_huang::<L>(a, to, r, n, ctx, hits, out),
        Fn::CPrincipled => run_c_principled::<L>(a, to, r, n, ctx, hits, out),
        Fn::CVolumeScatter => run_c_volume_scatter::<L>(a, to, r, n, ctx, hits, out),
        Fn::CVolumeAbsorb => run_c_volume_absorb::<L>(a, to, r, n, ctx, hits, out),
        Fn::CVolumeCoefficients => run_c_volume_coefficients::<L>(a, to, r, n, ctx, hits, out),
        Fn::CVolumePrincipled => run_c_volume_principled::<L>(a, to, r, n, ctx, hits, out),
        Fn::RadialTiling => run_n_radial_tiling::<L>(a, to, r, n, ctx, hits, out),
        Fn::RadialSegment => run_n_radial_segment::<L>(a, to, r, n, ctx, hits, out),
    }
}
