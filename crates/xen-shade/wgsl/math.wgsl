// Small helpers. After Cycles src/util/{math_base,hash,color}.h, Apache-2.0, (c) Blender Foundation.
const PI: f32 = 3.14159265358979;
const TAU: f32 = 6.28318530717959;
const INV_PI: f32 = 0.318309886183791;
fn sqr(x: f32) -> f32 { return x * x; }
fn sqr3(x: vec3<f32>) -> vec3<f32> { return x * x; }
fn avg3(c: vec3<f32>) -> f32 { return (c.x + c.y + c.z) * (1.0 / 3.0); }
fn max3(c: vec3<f32>) -> f32 { return max(c.x, max(c.y, c.z)); }
fn is_zero3(c: vec3<f32>) -> bool { return c.x == 0.0 && c.y == 0.0 && c.z == 0.0; }
fn eq3(a: vec3<f32>, b: vec3<f32>) -> bool { return a.x == b.x && a.y == b.y && a.z == b.z; }
fn v3(x: f32) -> vec3<f32> { return vec3<f32>(x, x, x); }
fn lerp1(a: f32, b: f32, t: f32) -> f32 { return a + t * (b - a); }
fn lerp3(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> { return a + t * (b - a); }
fn safe_sqrt(x: f32) -> f32 { return sqrt(max(x, 0.0)); }
fn safe_div(a: f32, b: f32) -> f32 { if (b != 0.0) { return a / b; } return 0.0; }
fn safe_div3(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return vec3<f32>(safe_div(a.x, b.x), safe_div(a.y, b.y), safe_div(a.z, b.z)); }
fn inverse_lerp(a: f32, b: f32, x: f32) -> f32 { return (x - a) / (b - a); }
fn sign1(x: f32) -> f32 { return select(1.0, -1.0, x < 0.0); }
fn safe_normalize(v: vec3<f32>) -> vec3<f32> { let t = sqrt(dot(v, v)); if (t != 0.0) { return v * (1.0 / t); } return v; }
fn safe_normalize_or(v: vec3<f32>, f: vec3<f32>) -> vec3<f32> { let t = sqrt(dot(v, v)); if (t != 0.0) { return v * (1.0 / t); } return f; }
// normalize() without the division by zero that WGSL leaves undefined.
fn unit(v: vec3<f32>) -> vec3<f32> { return v / sqrt(max(dot(v, v), 1e-38)); }
fn safe_pow(a: f32, b: f32) -> f32 {
  if (b == 0.0) { return 1.0; }
  if (a == 0.0) { return 0.0; }
  if (a < 0.0) { if (b != trunc(b)) { return 0.0; } let r = pow(-a, b); return select(r, -r, abs(b % 2.0) == 1.0); }
  return pow(a, b);
}
fn safe_log(a: f32, b: f32) -> f32 { if (a <= 0.0 || b <= 0.0) { return 0.0; } return safe_div(log(a), log(b)); }
fn wrap1(v: f32, hi: f32, lo: f32) -> f32 { let r = hi - lo; if (r != 0.0) { return v - r * floor((v - lo) / r); } return lo; }
fn smooth01(x: f32) -> f32 { let t = saturate(x); return t * t * (3.0 - 2.0 * t); }
fn lum(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126390059, 0.7151686788, 0.0721923154)); }
fn rotate_axis(p: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
  let c = cos(angle); let s = sin(angle);
  return p * c + cross(axis, p) * s + axis * (dot(axis, p) * (1.0 - c));
}
// Blender's XYZ Euler: about X first.
fn euler_matrix(e: vec3<f32>) -> mat3x3<f32> {
  let c = cos(e); let s = sin(e);
  return mat3x3<f32>(
    vec3<f32>(c.y * c.z, c.y * s.z, -s.y),
    vec3<f32>(s.y * s.x * c.z - c.x * s.z, s.y * s.x * s.z + c.x * c.z, c.y * s.x),
    vec3<f32>(s.y * c.x * c.z + s.x * s.z, s.y * c.x * s.z - s.x * c.z, c.y * c.x));
}
fn srgb_to_linear1(c: f32) -> f32 { if (c < 0.04045) { return max(c, 0.0) * (1.0 / 12.92); } return pow((c + 0.055) * (1.0 / 1.055), 2.4); }

fn rot(x: u32, k: u32) -> u32 { return (x << k) | (x >> (32u - k)); }
fn rot4(x: vec4<u32>, k: u32) -> vec4<u32> { return (x << vec4<u32>(k)) | (x >> vec4<u32>(32u - k)); }
// Bob Jenkins' lookup3 (public domain), final mix.
fn jenkins_final(ia: u32, ib: u32, ic: u32) -> u32 {
  var a = ia; var b = ib; var c = ic;
  c ^= b; c -= rot(b, 14u); a ^= c; a -= rot(c, 11u); b ^= a; b -= rot(a, 25u); c ^= b; c -= rot(b, 16u);
  a ^= c; a -= rot(c, 4u); b ^= a; b -= rot(a, 14u); c ^= b; c -= rot(b, 24u);
  return c;
}
fn jenkins_final4(ia: vec4<u32>, ib: vec4<u32>, ic: vec4<u32>) -> vec4<u32> {
  var a = ia; var b = ib; var c = ic;
  c ^= b; c -= rot4(b, 14u); a ^= c; a -= rot4(c, 11u); b ^= a; b -= rot4(a, 25u); c ^= b; c -= rot4(b, 16u);
  a ^= c; a -= rot4(c, 4u); b ^= a; b -= rot4(a, 14u); c ^= b; c -= rot4(b, 24u);
  return c;
}
fn hash1(x: u32) -> u32 { let k = 0xdeadbeefu + 17u; return jenkins_final(k + x, k, k); }
fn hash2(x: u32, y: u32) -> u32 { let k = 0xdeadbeefu + 21u; return jenkins_final(k + x, k + y, k); }
fn hash3(x: u32, y: u32, z: u32) -> u32 { let k = 0xdeadbeefu + 25u; return jenkins_final(k + x, k + y, k + z); }
fn hash4(x: u32, y: u32, z: u32, w: u32) -> u32 {
  let k = 0xdeadbeefu + 29u; var a = k + x; var b = k + y; var c = k + z;
  a -= c; a ^= rot(c, 4u); c += b; b -= a; b ^= rot(a, 6u); a += c; c -= b; c ^= rot(b, 8u); b += a;
  a -= c; a ^= rot(c, 16u); c += b; b -= a; b ^= rot(a, 19u); a += c; c -= b; c ^= rot(b, 4u); b += a;
  return jenkins_final(a + w, b, c);
}
fn u01(h: u32) -> f32 { return f32(h) * (1.0 / 4294967295.0); }
fn hf1(k: f32) -> f32 { return u01(hash1(bitcast<u32>(k))); }
fn hf2(k: vec2<f32>) -> f32 { return u01(hash2(bitcast<u32>(k.x), bitcast<u32>(k.y))); }
fn hf3(k: vec3<f32>) -> f32 { return u01(hash3(bitcast<u32>(k.x), bitcast<u32>(k.y), bitcast<u32>(k.z))); }
fn hf4(k: vec4<f32>) -> f32 { return u01(hash4(bitcast<u32>(k.x), bitcast<u32>(k.y), bitcast<u32>(k.z), bitcast<u32>(k.w))); }
fn hf1_3(k: f32) -> vec3<f32> { return vec3<f32>(hf1(k), hf2(vec2<f32>(k, 1.0)), hf2(vec2<f32>(k, 2.0))); }
fn hf2_3(k: vec2<f32>) -> vec3<f32> { return vec3<f32>(hf2(k), hf3(vec3<f32>(k, 1.0)), hf3(vec3<f32>(k, 2.0))); }
fn hf3_3(k: vec3<f32>) -> vec3<f32> { return vec3<f32>(hf3(k), hf4(vec4<f32>(k, 1.0)), hf4(vec4<f32>(k, 2.0))); }
fn hf4_3(k: vec4<f32>) -> vec3<f32> { return vec3<f32>(hf4(k), hf4(k.zxwy), hf4(k.wzyx)); }
fn hf3_2(k: vec3<f32>) -> vec2<f32> { return vec2<f32>(hf3(k), hf3(k.zxy)); }
// PCG hashes, after Jarzynski and Olano, "Hash Functions for GPU Rendering", JCGT 2020.
fn pcg2(k: vec2<i32>) -> vec2<f32> {
  var v = bitcast<vec2<u32>>(k) * vec2<u32>(1664525u) + vec2<u32>(1013904223u);
  v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  v ^= bitcast<vec2<u32>>(bitcast<vec2<i32>>(v) >> vec2<u32>(16u));
  v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  return vec2<f32>(v & vec2<u32>(0x7fffffffu)) * (1.0 / 2147483647.0);
}
fn pcg3(k: vec3<i32>) -> vec3<f32> {
  var v = bitcast<vec3<u32>>(k) * vec3<u32>(1664525u) + vec3<u32>(1013904223u);
  v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  v ^= bitcast<vec3<u32>>(bitcast<vec3<i32>>(v) >> vec3<u32>(16u));
  v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  return vec3<f32>(v & vec3<u32>(0x7fffffffu)) * (1.0 / 2147483647.0);
}
fn pcg4(k: vec4<i32>) -> vec4<f32> {
  var v = bitcast<vec4<u32>>(k) * vec4<u32>(1664525u) + vec4<u32>(1013904223u);
  v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
  v ^= bitcast<vec4<u32>>(bitcast<vec4<i32>>(v) >> vec4<u32>(16u));
  v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
  return vec4<f32>(v & vec4<u32>(0x7fffffffu)) * (1.0 / 2147483647.0);
}

fn rgb_to_hsv(c: vec3<f32>) -> vec3<f32> {
  let hi = max3(c); let d = hi - min(c.x, min(c.y, c.z));
  var h = 0.0; var s = 0.0;
  if (hi != 0.0) { s = d / hi; }
  if (s != 0.0) {
    let k = (v3(hi) - c) / d;
    if (c.x == hi) { h = k.z - k.y; } else if (c.y == hi) { h = 2.0 + k.x - k.z; } else { h = 4.0 + k.y - k.x; }
    h /= 6.0; if (h < 0.0) { h += 1.0; }
  }
  return vec3<f32>(h, s, hi);
}
fn hsv_to_rgb(c: vec3<f32>) -> vec3<f32> {
  let v = c.z; if (c.y == 0.0) { return v3(v); }
  let h = select(c.x, 0.0, c.x == 1.0) * 6.0; let i = floor(h); let f = h - i;
  let p = v * (1.0 - c.y); let q = v * (1.0 - c.y * f); let t = v * (1.0 - c.y * (1.0 - f));
  if (i == 0.0) { return vec3<f32>(v, t, p); } if (i == 1.0) { return vec3<f32>(q, v, p); } if (i == 2.0) { return vec3<f32>(p, v, t); }
  if (i == 3.0) { return vec3<f32>(p, q, v); } if (i == 4.0) { return vec3<f32>(t, p, v); } return vec3<f32>(v, p, q);
}
fn rgb_to_hsl(c: vec3<f32>) -> vec3<f32> {
  let hi = max3(c); let lo = min(c.x, min(c.y, c.z)); let l = min(1.0, (hi + lo) / 2.0);
  if (hi == lo) { return vec3<f32>(0.0, 0.0, l); }
  let d = hi - lo; var s = d / (hi + lo); if (l > 0.5) { s = d / (2.0 - hi - lo); }
  var h: f32;
  if (hi == c.x) { h = (c.y - c.z) / d + select(0.0, 6.0, c.y < c.z); } else if (hi == c.y) { h = (c.z - c.x) / d + 2.0; } else { h = (c.x - c.y) / d + 4.0; }
  return vec3<f32>(h / 6.0, s, l);
}
fn hsl_to_rgb(c: vec3<f32>) -> vec3<f32> {
  let h = c.x * 6.0; let n = saturate(vec3<f32>(abs(h - 3.0) - 1.0, 2.0 - abs(h - 2.0), 2.0 - abs(h - 4.0)));
  return (n - v3(0.5)) * ((1.0 - abs(2.0 * c.z - 1.0)) * c.y) + v3(c.z);
}
