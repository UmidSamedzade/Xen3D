// What the node programs ask the renderer, as `Shading` in xen-render's scene.rs. The kernel sets `now` before it runs a program.
struct Now { rng: Rng, live: bool, sharp: f32, sources: u32, attribute_base: u32 }  // sources NONE: no surface, so no attributes
var<private> now: Now;
var<private> now_medium: u32 = 0xffffffffu;  // the volume whose program runs
@group(0) @binding(11) var<storage, read> constants: array<f32>;
@group(0) @binding(12) var<storage, read> other_objects: array<ObjectInfo>;
@group(0) @binding(13) var<storage, read> picture_table: array<vec4<u32>>;  // which, width, height, filter | wrap << 4
@group(2) @binding(0) var pictures: binding_array<texture_2d<f32>>;

// The hash of the strand's number that Hair Info shows as Random: hash2(x, 0) of the shader library, which is only here when a material uses it.
fn strand_rot(x: u32, k: u32) -> u32 { return (x << k) | (x >> (32u - k)); }
fn strand_final(ia: u32, ib: u32, ic: u32) -> u32 {
  var a = ia; var b = ib; var c = ic;
  c ^= b; c -= strand_rot(b, 14u); a ^= c; a -= strand_rot(c, 11u); b ^= a; b -= strand_rot(a, 25u); c ^= b; c -= strand_rot(b, 16u);
  a ^= c; a -= strand_rot(c, 4u); b ^= a; b -= strand_rot(a, 14u); c ^= b; c -= strand_rot(b, 24u);
  return c;
}
fn strand_hash(x: u32) -> u32 { let k = 0xdeadbeefu + 21u; return strand_final(k + x, k, k); }
fn xen_data(i: u32) -> f32 { return constants[i]; }
fn h_number(at: u32, n: u32, k: u32) -> vec4<f32> {
  let i = at + n * k; let a = w_f(i); if (n == 1u) { return vec4<f32>(a, a, a, 1.0); } if (n == 2u) { return vec4<f32>(a, w_f(i + 1u), 0.0, 1.0); } if (n == 3u) { return vec4<f32>(w_v3(i), 1.0); } return w_v4(i);
}
// Barycentrics after moving by `o` pixels in the triangle's plane.
fn h_moved(h: ptr<function, Hit>, o: vec2<f32>) -> vec2<f32> {
  let here = vec2<f32>((*h).u, (*h).v); if (all(o == vec2<f32>(0.0))) { return here; } let m = (*h).dpdx * o.x + (*h).dpdy * o.y; let a = (*h).dpdu; let b = (*h).dpdv; let aa = dot(a, a); let ab = dot(a, b); let bb = dot(b, b); let det = aa * bb - ab * ab; if (det <= 0.0) { return here; }
  let ma = dot(m, a); let mb = dot(m, b); return here + vec2<f32>(ma * bb - mb * ab, mb * aa - ma * ab) / det;
}
// Fields of a volume: 10 the place in its box, 11 a grid of numbers, whose record is its size, channels, the way to its cells, what is around it, whether it is smooth, and its values.
fn h_cell(g: u32, p: vec3<i32>) -> vec3<f32> {
  let n = vec3<i32>(vec3<u32>(words[g], words[g + 1u], words[g + 2u])); if (any(p < vec3<i32>(0)) || any(p >= n)) { return vec3<f32>(w_f(g + 16u)); } let ch = words[g + 3u]; let i = words[g + 18u] + u32((p.z * n.y + p.y) * n.x + p.x) * ch; if (ch >= 3u) { return w_v3(i); } return vec3<f32>(w_f(i));
}
fn h_grid(g: u32, p: vec3<f32>) -> vec3<f32> {
  let o = vec4<f32>(p, 1.0); let q = vec3<f32>(dot(w_v4(g + 4u), o), dot(w_v4(g + 8u), o), dot(w_v4(g + 12u), o)); let n = vec3<f32>(vec3<u32>(words[g], words[g + 1u], words[g + 2u])); let f = floor(q); if (!all(f >= vec3<f32>(-2.0)) || !all(f <= n + 1.0)) { return vec3<f32>(w_f(g + 16u)); } let i = vec3<i32>(f); let t = q - f;
  if (words[g + 17u] == 0u) { var e: array<vec3<f32>, 2>; for (var z = 0; z < 2; z++) { let a = mix(h_cell(g, i + vec3<i32>(0, 0, z)), h_cell(g, i + vec3<i32>(1, 0, z)), t.x); let b = mix(h_cell(g, i + vec3<i32>(0, 1, z)), h_cell(g, i + vec3<i32>(1, 1, z)), t.x); e[z] = mix(a, b, t.y); } return mix(e[0], e[1], t.z); }
  var a = h_spline(t.x); var b = h_spline(t.y); var c = h_spline(t.z); var s = vec3<f32>(0.0); for (var z = 0; z < 4; z++) { for (var y = 0; y < 4; y++) { for (var x = 0; x < 4; x++) { s += h_cell(g, i + vec3<i32>(x - 1, y - 1, z - 1)) * (a[x] * b[y] * c[z]); } } } return s;
}
fn h_field(at: u32, h: ptr<function, Hit>) -> vec4<f32> { var p = (*h).position; if ((*h).instance != NONE) { var i = inst_of((*h).instance); p = i_lpoint(&i, p); } if (words[at] == 10u) { return vec4<f32>((p - w_v3(at + 4u)) * w_v3(at + 8u), 1.0); } return vec4<f32>(h_grid(words[at + 1u], p), 1.0); }
// One source record of twelve words; see `upload` in scene.rs.
fn h_source(at: u32, h: ptr<function, Hit>, offset: vec2<f32>) -> vec4<f32> {
  let kind = words[at]; if (kind == 0u) { return w_v4(at + 4u); } if (MEDIA && now_medium != NONE) { return h_field(at, h); } var i = inst_of((*h).instance); let prim = (*h).prim;
  if (HAIR && (i.flags & INST_BALL) != 0u) {
    let p = w_v4(i.tris + prim * 4u); if (kind == 8u) { return vec4<f32>(i_point(&i, p.xyz), length(i_vector(&i, vec3<f32>(p.w / sqrt(3.0))))); } if (kind == 9u) { return vec4<f32>(f32(strand_hash(prim)) / 4294967295.0); }
    if (kind == 2u) { return h_number(words[at + 2u], words[at + 1u], prim); } if (kind == 4u) { return vec4<f32>((w_v3(words[at + 2u] + 3u * prim) - w_v3(at + 4u)) * w_v3(at + 8u), 1.0); } return vec4<f32>(0.0);
  }
  if (HAIR && (i.flags & INST_HAIR) != 0u) {
    let p = i.corners + prim * 4u; if (kind == 6u) { if (i.strands == NONE) { return vec4<f32>(0.0); } return vec4<f32>(w_v2(i.strands + words[p] * 2u), 0.0, 1.0); }
    if (kind == 5u) { return vec4<f32>((f32(words[p + 1u]) + (*h).u) / f32(words[p + 2u]), w_f(p + 3u), f32(strand_hash(words[p])) / 4294967295.0, 2.0 * catmull(segment((*h).instance, prim), (*h).u).w); } return vec4<f32>(0.0);
  }
  let n = words[at + 1u]; let data = words[at + 2u]; if (kind == 3u) { return h_number(data, n, words[i.faces + prim] & 0x7fffffffu); } if (kind == 5u || kind == 6u) { return vec4<f32>(0.0); }
  let c = i.corners + prim * 3u; var e = vec3<u32>(words[c], words[c + 1u], words[c + 2u]); if (kind == 2u || kind == 4u) { let m = words[at + 3u]; e = vec3<u32>(words[m + e.x], words[m + e.y], words[m + e.z]); }
  let q = h_moved(h, offset); let first = h_number(data, n, e.x); var r = first * (1.0 - q.x - q.y) + h_number(data, n, e.y) * q.x + h_number(data, n, e.z) * q.y;
  if (kind == 4u) { r = vec4<f32>((r.xyz - w_v3(at + 4u)) * w_v3(at + 8u), 1.0); } if (kind == 7u) { r.w = first.w; } return r;
}
fn xen_attribute(h: ptr<function, Hit>, i: u32, offset: vec2<f32>) -> vec4<f32> { if ((*h).instance == NONE && !(MEDIA && now_medium != NONE)) { return vec4<f32>((*h).position, 1.0); } if (now.sources == NONE) { return vec4<f32>(0.0); } return h_source(now.sources + (i - now.attribute_base) * 12u, h, offset); }

fn h_wrap(x: i32, n: i32, mode: u32) -> i32 { if (mode == 0u) { return ((x % n) + n) % n; } if (mode == 3u) { let m = ((x % (2 * n)) + 2 * n) % (2 * n); return select(m, 2 * n - 1 - m, m >= n); } return clamp(x, 0, n - 1); }
fn h_texel(t: vec4<u32>, x: i32, y: i32) -> vec4<f32> {
  let mode = t.w >> 4u; let w = i32(t.y); let h = i32(t.z); if (mode == 2u && (x < 0 || y < 0 || x >= w || y >= h)) { return vec4<f32>(0.0); }
  return textureLoad(pictures[t.x], vec2<i32>(h_wrap(x, w, mode), h_wrap(y, h, mode)), 0);
}
fn h_spline(a: f32) -> vec4<f32> { return vec4<f32>(a * (a * (3.0 - a) - 3.0) + 1.0, a * a * (3.0 * a - 6.0) + 4.0, a * (a * (3.0 - 3.0 * a) + 3.0) + 1.0, a * a * a) / 6.0; }
fn xen_texture(i: u32, uv0: vec2<f32>) -> vec4<f32> {
  if (!r_ok(uv0.x) || !r_ok(uv0.y)) { return vec4<f32>(0.0); } let t = picture_table[i]; let mode = t.w >> 4u; let kind = t.w & 15u; var uv = uv0;
  // Keeps the pixel numbers small enough for exact fractions; beyond three pixels outside nothing changes any more.
  if (mode == 0u) { uv -= floor(uv); } else if (mode == 3u) { uv -= floor(uv * 0.5) * 2.0; } else { let edge = 3.0 / vec2<f32>(t.yz); uv = clamp(uv, -edge, edge + 1.0); }
  let p0 = uv * vec2<f32>(t.yz); if (kind == 0u) { let q = vec2<i32>(floor(p0)); return h_texel(t, q.x, q.y); }
  let p = p0 - 0.5; let f = floor(p); let k = p - f; let x = i32(f.x); let y = i32(f.y);
  if (kind == 1u) { return mix(mix(h_texel(t, x, y), h_texel(t, x + 1, y), k.x), mix(h_texel(t, x, y + 1), h_texel(t, x + 1, y + 1), k.x), k.y); }
  var u = h_spline(k.x); var v = h_spline(k.y); var o = vec4<f32>(0.0);
  for (var j = 0; j < 4; j++) { var r = vec4<f32>(0.0); for (var l = 0; l < 4; l++) { r += h_texel(t, x + l - 1, y + j - 1) * u[l]; } o += r * v[j]; } return o;
}
fn xen_object(h: ptr<function, Hit>) -> ObjectInfo {
  var o: ObjectInfo; o.to_world = mat4x4<f32>(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0); o.to_object = o.to_world; o.color = vec4<f32>(1.0); let l = vec4<f32>(0.0, 0.0, 0.0, 1.0);
  if ((*h).instance == NONE) { if ((*h).prim != NONE) { let k = (*h).prim; o.to_world = transpose(mat4x4<f32>(lamps[k].w0, lamps[k].w1, lamps[k].w2, l)); o.to_object = transpose(mat4x4<f32>(lamps[k].l0, lamps[k].l1, lamps[k].l2, l)); } return o; } let i = inst_of((*h).instance);
  o.to_world = transpose(mat4x4<f32>(i.w0, i.w1, i.w2, l)); o.to_object = transpose(mat4x4<f32>(i.l0, i.l1, i.l2, l)); o.color = i.color; o.index = i.index; o.random = i.random; return o;
}
fn xen_other_object(i: u32) -> ObjectInfo { return other_objects[i]; }
fn xen_camera() -> CameraInfo { return CameraInfo(P.cam_local, P.cam_world, P.cam_window); }
fn xen_wireframe(h: ptr<function, Hit>, size: f32, pixels: bool, offset: vec2<f32>) -> bool {
  if ((*h).instance == NONE || (MEDIA && now_medium != NONE)) { return false; } var i = inst_of((*h).instance); if ((i.flags & INST_HAIR) != 0u) { return false; } let t = world_tri(&i, (*h).prim); let p = (*h).position + (*h).dpdx * offset.x + (*h).dpdy * offset.y;
  var width = size * 0.5; if (pixels) { width = size * (length((*h).dpdx) + length((*h).dpdy)) * 0.25; } return h_edge(p, t.a, t.b, width) || h_edge(p, t.b, t.c, width) || h_edge(p, t.c, t.a, width);
}
fn h_edge(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, width: f32) -> bool { let e = b - a; let c = cross(p - a, e); return dot(c, c) < dot(e, e) * width * width; }
// Probe direction for bevels and Burley scattering: the normal half the time, else one of the tangents.
struct Probe { a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, chance: vec3<f32>, rest: f32 }
fn h_probe(n: vec3<f32>, u: f32) -> Probe {
  let f = r_ortho(n); if (u < 0.5) { return Probe(n, f.a, f.b, vec3<f32>(0.5, 0.25, 0.25), u * 2.0); } if (u < 0.75) { return Probe(f.a, n, f.b, vec3<f32>(0.25, 0.5, 0.25), (u - 0.5) * 4.0); } return Probe(f.b, f.a, n, vec3<f32>(0.25, 0.25, 0.5), (u - 0.75) * 4.0);
}
fn h_probe_weight(q: ptr<function, Probe>, n: vec3<f32>) -> f32 { let p = (*q).chance * vec3<f32>(abs(dot((*q).a, n)), abs(dot((*q).b, n)), abs(dot((*q).c, n))); return p.x / max(dot(p, p), 1e-20); }
