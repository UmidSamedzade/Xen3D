// Joint non-local means, step for step as xen-render's denoise.rs. Everything lives in planes of one buffer, four numbers a pixel.
struct Go { mode: u32, w: u32, h: u32, a: u32, b: u32, c: u32, d: u32, to: u32, radius: u32, patch_: u32, first: u32, k: f32 }
@group(0) @binding(0) var<storage, read_write> px: array<vec4<f32>>;
struct Core { rgb: vec3<f32>, clear: f32, half_: vec3<f32>, n: u32 }
struct FilmGuide { albedo: vec3<f32>, pad: f32, normal: vec3<f32>, pad1: f32, albedo_half: vec3<f32>, pad2: f32, normal_half: vec3<f32>, pad3: f32 }
@group(0) @binding(1) var<storage, read_write> film: array<Core>;
@group(0) @binding(2) var<storage, read_write> film_guides: array<FilmGuide>;
var<immediate> go: Go;
// Planes with a fixed place, as in denoise.rs.
// Added to the albedo that light is divided by. A cut-off would make barely covered edge pixels jump.
const DARK: f32 = 0.003;
const LIGHT: u32 = 4u; const HALF: u32 = 5u; const BASE: u32 = 18u;
fn at(plane: u32, i: u32) -> u32 { return plane * go.w * go.h + i; }
fn pixel(plane: u32, i: u32) -> vec3<f32> { return px[at(plane, i)].xyz; }
// Offset number n of the window, and whether it lies in it.
fn offset_of(n: u32) -> vec3<i32> { let side = 2u * go.radius + 1u; return vec3<i32>(i32(n % side) - i32(go.radius), i32(n / side) - i32(go.radius), select(0, 1, n < side * side)); }
fn other(g: vec2<u32>, o: vec3<i32>) -> i32 { let q = vec2<i32>(g) + o.xy; if (o.z == 0 || any(q < vec2<i32>(0)) || any(q >= vec2<i32>(vec2<u32>(go.w, go.h)))) { return -1; } return q.y * i32(go.w) + q.x; }

//#point
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= go.w || g.y >= go.h) { return; } let i = g.y * go.w + g.x; let a = pixel(go.a, i); let b = pixel(go.b, i); var o = vec3<f32>(0.0);
  switch (go.mode) {
    case 0u: { o = (a + b) * 0.5; }
    case 1u: { o = (a - b) * (a - b) * 0.25; }
    case 2u: { o = min((a - b) * (a - b), pixel(go.c, i)); }
    case 3u: { o = a / (max(b, vec3<f32>(0.0)) + DARK); }
    case 4u: { o = max((a + b) * 0.5, vec3<f32>(0.0)) + DARK; }
    case 5u: { let s = px[at(go.a, i)]; o = b; if (s.w > 0.0) { o = s.xyz / s.w; } }
    case 6u: { o = (a - b) * (a - b) * 0.5; }
    // Stray bright samples end up in one half only: no pixel of `a` may outshine all of its neighbourhood in `b`.
    case 9u: { let own = a.x + a.y + a.z; var most = 0.0; for (var y = max(g.y, 1u) - 1u; y < min(g.y + 2u, go.h); y++) { for (var x = max(g.x, 1u) - 1u; x < min(g.x + 2u, go.w); x++) { let q = pixel(go.b, y * go.w + x); most = max(most, q.x + q.y + q.z); } } o = a; if (own > most) { o = a * (most / own); } }
    // Keeps `a` within what `b` holds around each pixel: detail is in both halves, a stray sample only in one.
    case 10u: { var lo = vec3<f32>(3.4e38); var hi = vec3<f32>(-3.4e38); for (var y = max(g.y, 1u) - 1u; y < min(g.y + 2u, go.h); y++) { for (var x = max(g.x, 1u) - 1u; x < min(g.x + 2u, go.w); x++) { let q = pixel(go.b, y * go.w + x); lo = min(lo, q); hi = max(hi, q); } } o = min(max(a, lo), hi); }
    case 11u: { o = a; }
    // How wrong the two tries (planes `a` to `a` + 3, each the two halves) and the untouched picture are, told by the other half.
    case 7u: { let p = pixel(HALF, i); let q = pixel(HALF + 1u, i); let one = vec3<f32>(1.0); let d = (p - q) * (p - q); for (var k = 0u; k < 2u; k++) { let x = pixel(go.a + 2u * k, i); let y = pixel(go.a + 2u * k + 1u, i); o[k] = dot(one, ((x - q) * (x - q) + (y - p) * (y - p)) * 0.5 - d * 0.5 - (x - y) * (x - y) * 0.25); } o.z = dot(one, d) * 0.25; }
    // The three weighed by those errors (plane `b`), times the albedo.
    case 8u: {
      let l = pixel(LIGHT, i); let bright = l.x + l.y + l.z; let e = vec3<f32>(1.0) / (max(b, vec3<f32>(0.0)) + 1e-5 * bright * bright + 1e-12); let v = e * e;
      o = ((pixel(go.a, i) + pixel(go.a + 1u, i)) * (0.5 * v.x) + (pixel(go.a + 2u, i) + pixel(go.a + 3u, i)) * (0.5 * v.y) + l * v.z) / (v.x + v.y + v.z) * pixel(BASE, i);
    }
    default: {}
  }
  px[at(go.to, i)] = vec4<f32>(o, 0.0);
}

//#blur
// Mean over 2 `patch_` + 1 pixels along rows (mode 0) or columns (mode 1); the borders repeat.
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= go.w || g.y >= go.h) { return; } let along = select(g.x, g.y, go.mode == 1u); let size = select(go.w, go.h, go.mode == 1u); let step_ = select(1u, go.w, go.mode == 1u); let i = g.y * go.w + g.x; let first = i - along * step_; var s = vec4<f32>(0.0);
  for (var k = 0u; k <= 2u * go.patch_; k++) { let j = min(max(along + k, go.patch_) - go.patch_, size - 1u); s += px[at(go.a, first + j * step_)]; } px[at(go.to, i)] = s / f32(2u * go.patch_ + 1u);
}

//#distance
// How unlike the pixels at four offsets are: guide `a` with variance `b`. Where the other pixel lies outside, the nearest pair that does not counts.
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= go.w || g.y >= go.h) { return; } let size = vec2<i32>(vec2<u32>(go.w, go.h)); var o = vec4<f32>(0.0);
  for (var c = 0u; c < 4u; c++) {
    let q = offset_of(go.first + c); if (q.z == 0 || abs(q.x) >= size.x) { continue; } let x = clamp(i32(g.x), max(-q.x, 0), size.x - 1 - max(q.x, 0)); let i = g.y * go.w + u32(x); let j = u32(clamp(i32(g.y) + q.y, 0, size.y - 1) * size.x + x + q.x);
    let vi = pixel(go.b, i); let vj = pixel(go.b, j); let e = pixel(go.a, i) - pixel(go.a, j); let d = (e * e - (vi + min(vi, vj))) / (vec3<f32>(1e-8) + (vi + vj) * go.k * go.k); o[c] = (d.x + d.y + d.z) / 3.0;
  }
  px[at(go.to, g.y * go.w + g.x)] = o;
}

//#gather
// Weighs the pixels at four offsets by the patch distances (rows summed already, in plane `c`) and adds up those of plane `a` in plane `to`. With mode 1 the
// guides in planes 0 to 3 must fit too.
fn unlike(x: u32, v: u32, i: u32, j: u32, floor_: f32) -> f32 { let d = pixel(x, i) - pixel(x, j); let vi = pixel(v, i); let vj = pixel(v, j); let q = (d * d - (vi + min(vi, vj))) / (max(vi, vj) * 0.36 + vec3<f32>(floor_)); return max(max(q.x, 0.0), max(q.y, q.z)); }
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= go.w || g.y >= go.h) { return; } let i = g.y * go.w + g.x; var e = vec4<f32>(0.0); for (var k = 0u; k <= 2u * go.patch_; k++) { e += px[at(go.c, min(max(g.y + k, go.patch_) - go.patch_, go.h - 1u) * go.w + g.x)]; } e = max(e / f32(2u * go.patch_ + 1u), vec4<f32>(0.0)); var sum = vec4<f32>(0.0);
  for (var c = 0u; c < 4u; c++) {
    let j = other(g.xy, offset_of(go.first + c)); if (j < 0 || e[c] >= 8.0) { continue; } var x = e[c]; if (go.mode == 1u) { x += max(unlike(0u, 1u, i, u32(j), 2e-3), unlike(2u, 3u, i, u32(j), 4e-3)); }
    // (1 - x / 8)^8 stands for exp(-x) and ends at zero.
    var v = max(1.0 - x * 0.125, 0.0); v *= v; v *= v; v *= v; sum += vec4<f32>(pixel(go.a, u32(j)), 1.0) * v;
  }
  if (go.first == 0u) { px[at(go.to, i)] = sum; } else { px[at(go.to, i)] += sum; }
}

//#load
// Takes what is needed from the film, whose first pixel here is number `d`: both halves of the albedo (mode 0), the normal (1) or the light (2) to
// planes `to` and `b`. Mode 4 finishes the picture: the cleaned colour with the film's alpha. `k` is the exposure.
struct Halves { a: vec3<f32>, b: vec3<f32> }
fn halves(sum: vec3<f32>, half_: vec3<f32>, n: u32) -> Halves { let b = n / 2u; let a = n - b; if (b == 0u) { let m = sum / f32(max(a, 1u)); return Halves(m, m); } return Halves(half_ / f32(a), (sum - half_) / f32(b)); }
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= go.w || g.y >= go.h) { return; } let i = g.y * go.w + g.x; let c = film[go.d + i]; let whole = c.rgb * go.k / f32(max(c.n, 1u)); var o: Halves;
  switch (go.mode) {
    case 0u: { let e = film_guides[go.d + i]; o = halves(e.albedo, e.albedo_half, c.n); }
    case 1u: { let e = film_guides[go.d + i]; o = halves(e.normal, e.normal_half, c.n); }
    case 2u: { o = halves(c.rgb * go.k, c.half_ * go.k, c.n); }
    default: { let v = pixel(go.a, i); let fine = all(abs(v) < vec3<f32>(3e38)); px[at(go.to, i)] = vec4<f32>(select(whole, max(v, vec3<f32>(0.0)), fine), clamp(1.0 - c.clear / f32(max(c.n, 1u)), 0.0, 1.0)); return; }
  }
  px[at(go.to, i)] = vec4<f32>(o.a, 0.0); px[at(go.b, i)] = vec4<f32>(o.b, 0.0);
}
