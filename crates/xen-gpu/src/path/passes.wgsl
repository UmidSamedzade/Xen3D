// Passes beyond the picture itself: light by the way it took, colours, mist, motion, light groups, AOVs and Cryptomatte. The same as
// xen-render's passes.rs, which follows Cycles' film kernels (Apache-2.0). A slot has rows of its own in `more`, then Cryptomatte's names
// and weights two pairs a row, then how light gets here: the shares of diffuse and glossy lobes the path left the first surface
// by (w of the first: 0 not yet, 1 lobes, 2 volume), and the same two for the light chosen in `directs`.
@group(1) @binding(20) var<storage, read_write> more: array<vec4<f32>>;
@group(1) @binding(21) var<storage, read_write> film_more: array<vec4<f32>>;
fn plan(i: u32) -> u32 { return words[P.plan + 4u + i]; }
const L_ENVIRONMENT: u32 = 11u; const L_MIST: u32 = 12u; const L_VECTOR: u32 = 13u; const L_DEPTH: u32 = 14u; const L_SPECULAR: u32 = 15u; const L_ROUGHNESS: u32 = 16u; const L_CRYPTO: u32 = 17u; const L_PAIRS: u32 = 20u; const L_GROUPS: u32 = 21u; const L_AOVS: u32 = 22u; const L_ROWS: u32 = 23u; const L_LIST: u32 = 24u;
fn crypto_count() -> u32 { var n = 0u; for (var k = 0u; k < 3u; k++) { if (plan(L_CRYPTO + k) != NONE) { n += 1u; } } return n * plan(L_PAIRS) / 2u; }
fn trail_at(slot: u32, k: u32) -> u32 { return slot + (plan(L_ROWS) + crypto_count() + k) * P.slots; }
fn more_add(slot: u32, row: u32, v: vec4<f32>) { if (row != NONE) { more[slot + row * P.slots] += v; } }
fn sky_sets() -> u32 { return 0xffffu | (words[P.plan] << 16u); }
// Books light that has just been added to the picture. `direct`: straight from where it is given off; `sky`: from the background.
fn book(slot: u32, l: vec3<f32>, a: vec4<f32>, b: vec4<f32>, direct: bool, sky: bool, sets: u32) {
  if (all(l == vec3<f32>(0.0))) { return; } let g = (sets >> 16u) & 255u; if (g < plan(L_GROUPS)) { more_add(slot, plan(L_LIST + g), vec4<f32>(l, 0.0)); } let k = select(1u, 0u, direct);
  if (a.w == 0.0) { if (sky) { more_add(slot, plan(L_ENVIRONMENT), vec4<f32>(l, 0.0)); } }
  else if (a.w == 1.0) { more_add(slot, plan(k), vec4<f32>(l * a.xyz, 0.0)); more_add(slot, plan(3u + k), vec4<f32>(l * b.xyz, 0.0)); more_add(slot, plan(6u + k), vec4<f32>(l * (vec3<f32>(1.0) - a.xyz - b.xyz), 0.0)); }
  else { more_add(slot, plan(9u + k), vec4<f32>(l, 0.0)); }
}
fn even(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return select(a / b, vec3<f32>(0.0), b == vec3<f32>(0.0)); }
fn k_glossy(k: u32, n: vec3<f32>, d: vec3<f32>) -> bool { if (k_glass(k)) { return dot(n, d) > 0.0; } return !k_transmission(k); }
// Adds to the pair with this name, or takes a free one; the last also takes what no longer fits.
fn keep_name(v: ptr<function, vec4<f32>>, id: f32, w: f32, last: bool) -> bool {
  if ((*v).y == 0.0) { (*v).x = id; (*v).y = w; return true; } if (bitcast<u32>((*v).x) == bitcast<u32>(id)) { (*v).y += w; return true; }
  if ((*v).w == 0.0) { (*v).z = id; (*v).w = w; return true; } if (last || bitcast<u32>((*v).z) == bitcast<u32>(id)) { (*v).w += w; return true; } return false;
}
fn view_rows(at: u32, p: vec3<f32>) -> vec3<f32> { let q = vec4<f32>(p, 1.0); return vec3<f32>(dot(w_v4(at), q), dot(w_v4(at + 4u), q), dot(w_v4(at + 8u), q)); }
// Where a point shows in the picture, in pixels; `k`: camera a frame before, now, or a frame after.
fn project(k: u32, p: vec3<f32>) -> vec2<f32> {
  let q = view_rows(P.views + 12u * k, p) * vec3<f32>(1.0, 1.0, -1.0); var s = q.xy; let size = vec2<f32>(P.size);
  if (P.cam_kind == 0u) { if (q.z == 0.0) { return vec2<f32>(0.0); } s = q.xy / q.z; } else if (P.cam_kind == 2u) { let d = r_norm_or(q, vec3<f32>(0.0)); let r = P.cam_pano[0]; return vec2<f32>((atan2(-d.x, d.z) - r.y) / r.x, (acos(clamp(d.y, -1.0, 1.0)) - r.w) / r.z) * size; } else if (P.cam_kind != 1u) { return vec2<f32>(0.0); }
  return ((s - P.cam_center) / P.cam_half * 0.5 + 0.5) * size;
}
