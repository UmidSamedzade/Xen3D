// Shared by all kernels: scene buffers, small maths and random numbers. The mathematics is that of xen-render (math.rs, rng.rs, geom.rs),
// which follows Cycles (Apache-2.0), so both renderers draw the same numbers for the same path.
const NONE: u32 = 0xffffffffu;
const R_PI: f32 = 3.14159265358979;
const R_TAU: f32 = 6.28318530717959;
const R_INF: f32 = 1e30;  // stands for infinity: WGSL may assume there are none

const SEE_CAMERA: u32 = 1u; const SEE_DIFFUSE: u32 = 2u; const SEE_GLOSSY: u32 = 4u; const SEE_TRANSMIT: u32 = 8u; const SEE_SHADOW: u32 = 16u; const SEE_VOLUME: u32 = 32u; const SEE_ALL: u32 = 63u; const CATCHER_SHIFT: u32 = 16u;

struct Params {
  size: vec2<u32>, origin: vec2<u32>,
  window: vec2<u32>, samples: u32, seed: u32,           // seed: already hashed
  bits: u32, shared_pattern: u32, features: u32, extra: u32,
  max_bounces: u32, diffuse_bounces: u32, glossy_bounces: u32, transmission_bounces: u32,
  transparent_bounces: u32, min_light_bounces: u32, min_transparent_bounces: u32, caustics: u32,  // 1 reflective, 2 refractive
  clamp_direct: f32, clamp_indirect: f32, blur_glossy: f32, ao_distance: f32,
  transparent_film: u32, sky_shader: u32, sky_constant: u32, sky_visible: u32,
  sky_color: vec3<f32>, catchers: u32,
  // Offsets into `words`.
  sobol: u32, local_lamps: u32, solid_lamps: u32, suns: u32,
  lamp_count: u32, solid_count: u32, sun_count: u32, glow_of: u32,
  leaf_of: u32, node_count: u32, distant_count: u32, sky_pick: u32,
  // Offsets into `tab`.
  env_rows: u32, env_cols: u32, env_value: u32, env_w: u32,
  env_h: u32, env_total: f32, exposure: f32, threshold: f32,
  // Camera.
  cam_world: mat4x4<f32>, cam_local: mat4x4<f32>, cam_window: mat4x4<f32>,
  cam_center: vec2<f32>, cam_half: vec2<f32>,
  cam_near: f32, cam_length: f32, cam_focus: f32, cam_aperture: f32,
  cam_blades: f32, cam_rotation: f32, cam_squeeze: f32, cam_kind: u32,
  cam_pano: array<vec4<f32>, 2>,
  cam_dp: f32, cam_dd: f32, see_through: u32, local_count: u32,
  only: u32, slots: u32, lobes: u32, pending: u32,                // bakes: which light to keep (0: all); how many paths and closures a path there is room for
  clear_glass: f32, plan: u32, names: u32, views: u32,             // places of what passes.wgsl reads; glass up to this roughness (to the fourth) shows a transparent film
  fast_bounces: u32, fast_add: u32, fast_distance: f32, fast_factor: f32,  // Fast GI: after so many bounces only the sky counts (NONE: never), or some light is added everywhere
  opens: f32, closes: f32, rolling: f32, moving: u32, cam_way: u32, media: u32, world_medium: u32, volume_bounces: u32,  // volumes, see inside.wgsl; motion blur: the shutter in frames, share of the time a row is exposed or -1; the camera's track
}
struct Inst {
  w0: vec4<f32>, w1: vec4<f32>, w2: vec4<f32>,          // rows: object to world
  l0: vec4<f32>, l1: vec4<f32>, l2: vec4<f32>,          // rows: world to object
  color: vec4<f32>,
  index: f32, random: f32, terminator: f32, shading_offset: f32,
  tris: u32, corners: u32, faces: u32, normals: u32,    // offsets into `words`; for hair `tris` are the segments and `corners` their places
  slots: u32, tri_slot: u32, glow_base: u32, visible: u32,
  flags: u32, strands: u32, uv: u32, corner_vert: u32,
  lit_in: vec2<u32>, shades_in: vec2<u32>, sets: u32, name: u32, top_name: u32, flow: u32,  // flow: where it is a frame before and after, or how it moves under the shutter; the linking sets that hold it; as a light: `sets_lights` and others; for passes.wgsl
}
const INST_HOLDOUT: u32 = 1u; const INST_CATCHER: u32 = 2u; const INST_HAIR: u32 = 4u; const INST_CORNERS_FIRST: u32 = 8u; const INST_HIDDEN: u32 = 16u; const INST_ROUND: u32 = 32u; const INST_BALL: u32 = 64u; const INST_MOVES: u32 = 128u;  // round hair; points as spheres, which count as hair too
struct Shader { function: u32, flags: u32, pass_index: f32, attributes: u32, bases: vec4<u32>, glow: vec3<f32>, may: u32 }
const SH_SEE_THROUGH: u32 = 1u; const SH_GLOW: u32 = 2u; const SH_BUMP_CORRECTION: u32 = 4u; const SH_BUMP: u32 = 8u; const SH_FLAT_HAIR: u32 = 16u; const SH_HOLLOW: u32 = 32u;

@group(0) @binding(0) var<storage, read> P: Params;
@group(0) @binding(1) var<storage, read> words: array<u32>;
@group(0) @binding(2) var<storage, read> insts: array<Inst>;
@group(0) @binding(3) var<storage, read> shaders: array<Shader>;
@group(0) @binding(4) var<storage, read> tab: array<f32>;

// Light linking: sets of objects by number, NO_SET for all.
const NO_SET: u32 = 255u;
fn sets_lights(s: u32) -> u32 { return s & 255u; }
fn sets_shades(s: u32) -> u32 { return (s >> 8u) & 255u; }
fn in_set(m: vec2<u32>, k: u32) -> bool { return k == NO_SET || ((select(m.y, m.x, k < 32u) >> (k & 31u)) & 1u) != 0u; }
fn lit_by(inst: u32, k: u32) -> bool { return k == NO_SET || inst == NONE || in_set(insts[inst].lit_in, k); }
var<private> shade_set: u32 = 255u;  // the objects that rays meet now

fn w_f(i: u32) -> f32 { return bitcast<f32>(words[i]); }
fn w_v2(i: u32) -> vec2<f32> { return bitcast<vec2<f32>>(vec2<u32>(words[i], words[i + 1u])); }
fn w_v3(i: u32) -> vec3<f32> { return bitcast<vec3<f32>>(vec3<u32>(words[i], words[i + 1u], words[i + 2u])); }
fn w_v4(i: u32) -> vec4<f32> { return bitcast<vec4<f32>>(vec4<u32>(words[i], words[i + 1u], words[i + 2u], words[i + 3u])); }

fn r_sqr(x: f32) -> f32 { return x * x; }
fn r_sqrt(x: f32) -> f32 { return sqrt(max(x, 0.0)); }
fn r_avg(v: vec3<f32>) -> f32 { return (v.x + v.y + v.z) / 3.0; }
fn r_max3(v: vec3<f32>) -> f32 { return max(v.x, max(v.y, v.z)); }
fn r_min3(v: vec3<f32>) -> f32 { return min(v.x, min(v.y, v.z)); }
fn r_sum3(v: vec3<f32>) -> f32 { return v.x + v.y + v.z; }
fn r_norm(v: vec3<f32>) -> vec3<f32> { let l = dot(v, v); if (l > 1e-38) { return v * inverseSqrt(l); } let w = v * 1e18; let k = dot(w, w); if (k > 1e-38) { return w * inverseSqrt(k); } return vec3<f32>(0.0); }
fn r_norm_or(v: vec3<f32>, o: vec3<f32>) -> vec3<f32> { let n = r_norm(v); return select(n, o, all(n == vec3<f32>(0.0))); }
// By the bits: comparisons against infinity may be optimised away.
fn r_ok(x: f32) -> bool { return (bitcast<u32>(x) & 0x7f800000u) != 0x7f800000u; }
fn r_ok3(v: vec3<f32>) -> bool { return r_ok(v.x) && r_ok(v.y) && r_ok(v.z); }
fn r_finite(v: vec3<f32>) -> vec3<f32> { if (r_ok3(v)) { return v; } return vec3<f32>(0.0); }
fn r_smooth(x0: f32) -> f32 { let x = clamp(x0, 0.0, 1.0); return x * x * (3.0 - 2.0 * x); }
fn r_div3(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return select(a / select(b, vec3<f32>(1.0), b == vec3<f32>(0.0)), vec3<f32>(0.0), b == vec3<f32>(0.0)); }
struct Axes { a: vec3<f32>, b: vec3<f32> }
fn r_ortho(n: vec3<f32>) -> Axes {
  var a: vec3<f32>; if (n.x != n.y || n.x != n.z) { a = vec3<f32>(n.z - n.y, n.x - n.z, n.y - n.x); } else { a = vec3<f32>(n.z - n.y, n.x + n.z, -n.y - n.x); }
  a = normalize(a); return Axes(a, cross(n, a));
}
fn r_disk(r: vec2<f32>) -> vec2<f32> {
  let a = 2.0 * r.x - 1.0; let b = 2.0 * r.y - 1.0; if (a == 0.0 && b == 0.0) { return vec2<f32>(0.0); }
  if (a * a > b * b) { let p = R_PI * 0.25 * (b / a); return a * vec2<f32>(cos(p), sin(p)); } let p = R_PI * 0.5 - R_PI * 0.25 * (a / b); return b * vec2<f32>(cos(p), sin(p));
}
fn r_cos_hemisphere(n: vec3<f32>, r: vec2<f32>) -> vec4<f32> { let d = r_disk(r); let c = r_sqrt(1.0 - dot(d, d)); let f = r_ortho(n); return vec4<f32>(f.a * d.x + f.b * d.y + n * c, c / R_PI); }
fn r_sphere(r: vec2<f32>) -> vec3<f32> { let z = 1.0 - 2.0 * r.x; let s = r_sqrt(1.0 - z * z); let a = R_TAU * r.y; return vec3<f32>(s * cos(a), s * sin(a), z); }
struct Cone { d: vec3<f32>, cos: f32, pdf: f32 }
fn r_cone(n: vec3<f32>, omc: f32, r: vec2<f32>) -> Cone {
  if (omc <= 0.0) { return Cone(n, 1.0, 1.0); }
  let xy = r_disk(r); let r2 = dot(xy, xy); let c = 1.0 - r2 * omc; let q = xy * r_sqrt(omc * (2.0 - omc * r2)); let f = r_ortho(n);
  return Cone(f.a * q.x + f.b * q.y + n * c, c, 1.0 / (R_TAU * omc));
}
fn r_omc_of_sin2(s2: f32) -> f32 { return select(0.5 * s2, 1.0 - r_sqrt(1.0 - s2), s2 > 0.0004); }
fn r_power(a: f32, b: f32) -> f32 { if (a <= 0.0) { return 0.0; } if (!r_ok(a)) { return 1.0; } let r = b / a; return 1.0 / (1.0 + r * r); }
fn r_angle(a: vec3<f32>, b: vec3<f32>) -> f32 { return 2.0 * atan2(length(a - b), length(a + b)); }
fn r_offset1(p: f32, n: f32) -> f32 { if (abs(p) < 1.0 / 32.0) { return p + n / 65536.0; } let i = i32(256.0 * n); return bitcast<f32>(bitcast<i32>(p) + select(i, -i, p < 0.0)); }
fn r_offset(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> { return vec3<f32>(r_offset1(p.x, n.x), r_offset1(p.y, n.y), r_offset1(p.z, n.z)); }
fn r_next(t: f32) -> f32 { return bitcast<f32>(bitcast<u32>(max(t, 1e-30)) + 1u); }
fn r_dir_to_equirect(d: vec3<f32>) -> vec2<f32> { if (all(d == vec3<f32>(0.0))) { return vec2<f32>(0.0); } return vec2<f32>((atan2(d.y, d.x) - R_PI) / -R_TAU, 1.0 - atan2(length(d.xy), d.z) / R_PI); }
fn r_equirect_to_dir(u: f32, v: f32) -> vec3<f32> { let phi = -R_TAU * u + R_PI; let s = sin(R_PI * v); return vec3<f32>(s * cos(phi), s * sin(phi), -cos(R_PI * v)); }

// Random numbers.
struct Rng { index: u32, seed: u32, offset: u32 }
const BOUNCE_SETS: u32 = 32u;
const D_FILTER: u32 = 0u; const D_LENS: u32 = 1u; const D_TERMINATE: u32 = 2u; const D_LIGHT: u32 = 3u; const D_BSDF: u32 = 4u; const D_AO: u32 = 5u; const D_BEVEL: u32 = 6u;
const D_SSS_BSDF: u32 = 7u; const D_SSS_CHANNEL: u32 = 8u; const D_SSS_DISTANCE: u32 = 9u; const D_SSS_GUIDE: u32 = 10u; const D_SSS_SIDE: u32 = 11u; const D_SSS_DISK: u32 = 12u; const D_SSS_PICK: u32 = 13u; const D_AO_PASS: u32 = 14u; const D_TIME: u32 = 19u; const D_FADE: u32 = 18u; const GONE: u32 = 0xfffffffeu;  // GONE: a shadow ray that was stopped
fn r_hash(i0: u32) -> u32 { var i = i0; i ^= i >> 16u; i *= 0x21f0aaadu; i ^= i >> 15u; i *= 0xd35a2d97u; i ^= i >> 15u; return i ^ 0xe6fe3bebu; }
fn r_hash2(i: u32, seed: u32) -> u32 { return r_hash(i ^ seed ^ (seed << 19u)); }
fn r_owen(n0: u32, seed: u32) -> u32 { var n = n0; n ^= n * 0x3d20adeau; n += seed; n *= (seed >> 16u) | 1u; n ^= n * 0x05526c56u; return n ^ (n * 0x53a22864u); }
fn r_unit(x: u32) -> f32 { return f32(x >> 8u) * (1.0 / 16777216.0); }
// Bit-reversed second Sobol dimension: its matrix is Pascal's triangle modulo 2, a sum over supersets of bit numbers.
fn r_sobol1(x0: u32) -> u32 { var x = x0; x ^= (x >> 1u) & 0x55555555u; x ^= (x >> 2u) & 0x33333333u; x ^= (x >> 4u) & 0x0f0f0f0fu; x ^= (x >> 8u) & 0x00ff00ffu; x ^= (x >> 16u) & 0x0000ffffu; return x; }
// Third dimension, by table (already bit-reversed).
fn r_sobol2(i: u32) -> u32 { let t = P.sobol; return words[t + (i & 255u)] ^ words[t + 256u + ((i >> 8u) & 255u)] ^ words[t + 512u + ((i >> 16u) & 255u)] ^ words[t + 768u + (i >> 24u)]; }
fn r_shuffled(seed: u32, index: u32, key: u32) -> u32 { return reverseBits(r_owen(reverseBits(index), seed ^ key)); }
fn r_get1(r: Rng, set_: u32) -> f32 { let s = r.seed ^ r_hash(r.offset + set_); let i = r_shuffled(s, r.index, 0xbff95bfeu); return r_unit(reverseBits(r_owen(i, s ^ 0x635c77bdu))); }
fn r_two(r: Rng, set_: u32, index: u32) -> vec2<f32> { let s = r.seed ^ r_hash(r.offset + set_); let i = r_shuffled(s, index, 0xf8ade99au); return vec2<f32>(r_unit(reverseBits(r_owen(i, s ^ 0xe0aaaf76u))), r_unit(reverseBits(r_owen(r_sobol1(i), s ^ 0x94964d4eu)))); }
fn r_get2(r: Rng, set_: u32) -> vec2<f32> { return r_two(r, set_, r.index); }
fn r_get3(r: Rng, set_: u32) -> vec3<f32> { let s = r.seed ^ r_hash(r.offset + set_); let i = r_shuffled(s, r.index, 0xcaa726acu); return vec3<f32>(r_unit(reverseBits(r_owen(i, s ^ 0x9e78e391u))), r_unit(reverseBits(r_owen(r_sobol1(i), s ^ 0x67c33241u))), r_unit(reverseBits(r_owen(r_sobol2(i), s ^ 0x78c395c5u)))); }
fn r_branch2(r: Rng, set_: u32, branch: u32, n: u32) -> vec2<f32> { return r_two(r, set_, r.index * n + branch); }
fn r_scramble(r: Rng, seed: u32) -> Rng { return Rng(r.index, r.seed, r_hash2(r.offset, seed) & ~(BOUNCE_SETS - 1u)); }
fn r_spread_bits(v0: u32) -> u32 { var v = v0 & 0xffffu; v = (v | (v << 8u)) & 0x00ff00ffu; v = (v | (v << 4u)) & 0x0f0f0f0fu; v = (v | (v << 2u)) & 0x33333333u; return (v | (v << 1u)) & 0x55555555u; }
fn r_scramble4(x: u32, seed: u32) -> u32 {
  // The 24 orders of four digits, two bits a digit, in the order rng.rs lists them.
  var p = array<u32, 24>(ORDER_TABLE); var o = 0u;
  for (var k = 0u; k < 16u; k++) { let s = 2u * k; var above = 0u; if (k < 15u) { above = x >> (s + 2u); } let h = r_hash2(above + (k << 27u), seed); o |= ((p[h % 24u] >> (2u * ((x >> s) & 3u))) & 3u) << s; }
  return o;
}
fn r_pixel_rng(x: u32, y: u32, n: u32) -> Rng {
  if (P.shared_pattern != 0u) { let m = r_scramble4(r_spread_bits(x) | (r_spread_bits(y) << 1u), P.seed); return Rng((m << P.bits) + n, P.seed, 0u); }
  return Rng(n, r_hash2(r_hash2(x, 0x9e3779b9u) ^ y, P.seed), 0u);
}
