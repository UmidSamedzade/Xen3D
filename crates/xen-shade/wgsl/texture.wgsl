// Procedural textures. After Cycles src/kernel/svm/{voronoi,gabor,wave,magic,gradient,checker,brick,sky,image}.h, Apache-2.0,
// (c) Blender Foundation; Voronoi is MIT, (c) 2013 Inigo Quilez.
// Voronoi: points live in the first `dim` components (1D: x only).
struct VoroOut { distance: f32, color: vec3<f32>, position: vec4<f32> }
struct VoronoiOut { distance: f32, color: vec3<f32>, position: vec3<f32>, w: f32, radius: f32 }
fn voro_point(cell: vec4<f32>, dim: u32) -> vec4<f32> {
  if (dim == 3u) { return vec4<f32>(pcg3(vec3<i32>(cell.xyz)), 0.0); }
  if (dim == 2u) { return vec4<f32>(pcg2(vec2<i32>(cell.xy)), 0.0, 0.0); }
  if (dim == 1u) { return vec4<f32>(hf1(cell.x), 0.0, 0.0, 0.0); }
  return pcg4(vec4<i32>(cell));
}
fn voro_color(cell: vec4<f32>, dim: u32) -> vec3<f32> {
  if (dim == 3u) { return pcg3(vec3<i32>(cell.xyz)); }
  if (dim == 2u) { return pcg3(vec3<i32>(vec2<i32>(cell.xy), 0)); }
  if (dim == 1u) { return hf1_3(cell.x); }
  return pcg4(vec4<i32>(cell)).xyz;
}
// metric: 0 Euclidean, 1 Manhattan, 2 Chebychev, 3 Minkowski.
fn voro_dist(a: vec4<f32>, b: vec4<f32>, metric: u32, expo: f32) -> f32 {
  let d = abs(a - b);
  if (metric == 0u) { return sqrt(dot(d, d)); }
  if (metric == 1u) { return d.x + d.y + d.z + d.w; }
  if (metric == 2u) { return max(max(d.x, d.y), max(d.z, d.w)); }
  return safe_pow(safe_pow(d.x, expo) + safe_pow(d.y, expo) + safe_pow(d.z, expo) + safe_pow(d.w, expo), 1.0 / expo);
}
fn voro_bound(a: vec4<f32>, b: vec4<f32>, metric: u32, expo: f32) -> f32 {
  let d = abs(a - b);
  if (metric == 0u) { return dot(d, d); }
  if (metric == 1u) { return d.x + d.y + d.z + d.w; }
  if (metric == 2u) { return max(max(d.x, d.y), max(d.z, d.w)); }
  return safe_pow(d.x, expo) + safe_pow(d.y, expo) + safe_pow(d.z, expo) + safe_pow(d.w, expo);
}
fn voro_span(dim: u32) -> vec3<i32> { return vec3<i32>(select(0, 1, dim > 1u), select(0, 1, dim > 2u), select(0, 1, dim > 3u)); }
fn voro_f1(p: vec4<f32>, dim: u32, metric: u32, expo: f32, random: f32) -> VoroOut {
  let cell = floor(p); let f = p - cell; let s = voro_span(dim);
  var best = 3.4e38; var off = vec4<f32>(0.0); var at = vec4<f32>(0.0);
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)); let q = o + voro_point(cell + o, dim) * random; let d = voro_bound(q, f, metric, expo);
    if (d < best) { best = d; off = o; at = q; }
  } } } }
  return VoroOut(voro_dist(at, f, metric, expo), voro_color(cell + off, dim), at + cell);
}
fn voro_f2(p: vec4<f32>, dim: u32, metric: u32, expo: f32, random: f32) -> VoroOut {
  let cell = floor(p); let f = p - cell; let s = voro_span(dim);
  var d1 = 3.4e38; var d2 = 3.4e38; var o1 = vec4<f32>(0.0); var o2 = vec4<f32>(0.0); var p1 = vec4<f32>(0.0); var p2 = vec4<f32>(0.0);
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)); let q = o + voro_point(cell + o, dim) * random; let d = voro_dist(q, f, metric, expo);
    if (d < d1) { d2 = d1; d1 = d; o2 = o1; o1 = o; p2 = p1; p1 = q; } else if (d < d2) { d2 = d; o2 = o; p2 = q; }
  } } } }
  return VoroOut(d2, voro_color(cell + o2, dim), p2 + cell);
}
fn voro_smooth(p: vec4<f32>, dim: u32, metric: u32, expo: f32, random: f32, smoothness: f32) -> VoroOut {
  let cell = floor(p); let f = p - cell; let s = voro_span(dim) * vec3<i32>(2);
  var sd = 0.0; var sc = vec3<f32>(0.0); var sp = vec4<f32>(0.0); var first = true;
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -2; i <= 2; i++) {
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)); let q = o + voro_point(cell + o, dim) * random; let d = voro_dist(q, f, metric, expo);
    var h = 1.0; if (!first) { h = smooth01(0.5 + 0.5 * (sd - d) / smoothness); } first = false;
    var c = smoothness * h * (1.0 - h); sd = mix(sd, d, h) - c; c /= 1.0 + 3.0 * smoothness;
    sc = mix(sc, voro_color(cell + o, dim), h) - v3(c); sp = mix(sp, q, h) - vec4<f32>(c);
  } } } }
  return VoroOut(sd, sc, cell + sp);
}
fn voro_edge(p: vec4<f32>, dim: u32, random: f32) -> f32 {
  let cell = floor(p); let f = p - cell; let s = voro_span(dim);
  if (dim == 1u) {
    let m = hf1(cell.x) * random; let l = -1.0 + hf1(cell.x - 1.0) * random; let r = 1.0 + hf1(cell.x + 1.0) * random;
    return min(abs((m + l) / 2.0 - f.x), abs((m + r) / 2.0 - f.x));
  }
  var best = 3.4e38; var near = vec4<f32>(0.0);
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)); let q = o + voro_point(cell + o, dim) * random - f; let d = dot(q, q);
    if (d < best) { best = d; near = q; }
  } } } }
  best = 3.4e38;
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)); let q = o + voro_point(cell + o, dim) * random - f; let e = q - near; let l = dot(e, e);
    if (l > 0.0001) { best = min(best, dot((near + q) / 2.0, e / sqrt(l))); }
  } } } }
  return best;
}
fn voro_radius(p: vec4<f32>, dim: u32, random: f32) -> f32 {
  let cell = floor(p); let f = p - cell; let s = voro_span(dim);
  var best = 3.4e38; var near = vec4<f32>(0.0); var no = vec4<f32>(0.0);
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)); let q = o + voro_point(cell + o, dim) * random; let e = q - f; let d = dot(e, e);
    if (d < best) { best = d; near = q; no = o; }
  } } } }
  best = 3.4e38; var other = vec4<f32>(0.0);
  for (var u = -s.z; u <= s.z; u++) { for (var k = -s.y; k <= s.y; k++) { for (var j = -s.x; j <= s.x; j++) { for (var i = -1; i <= 1; i++) {
    if (i == 0 && j == 0 && k == 0 && u == 0) { continue; }
    let o = vec4<f32>(f32(i), f32(j), f32(k), f32(u)) + no; let q = o + voro_point(cell + o, dim) * random; let e = near - q; let d = dot(e, e);
    if (d < best) { best = d; other = q; }
  } } } }
  let e = other - near; return sqrt(dot(e, e)) / 2.0;
}
// feature: 0 F1, 1 F2, 2 smooth F1, 3 distance to edge, 4 n-sphere radius.
fn n_voronoi(v: vec3<f32>, w: f32, scale: f32, detail0: f32, roughness0: f32, lacunarity: f32, smoothness0: f32, expo: f32, random0: f32, dim: u32, feature: u32, metric0: u32, normalize_it: bool) -> VoronoiOut {
  let detail = clamp(detail0, 0.0, 15.0); let roughness = saturate(roughness0); let random = saturate(random0); let smoothness = clamp(smoothness0 / 2.0, 0.0, 0.5);
  var p = vec4<f32>(v * scale, w * scale);
  if (dim == 1u) { p = vec4<f32>(p.w, 0.0, 0.0, 0.0); } else if (dim == 2u) { p = vec4<f32>(p.xy, 0.0, 0.0); } else if (dim == 3u) { p.w = 0.0; }
  let metric = select(metric0, 0u, dim == 1u); let half_cell = 0.5 + 0.5 * random;
  if (feature == 4u) { return VoronoiOut(0.0, v3(0.0), v3(0.0), 0.0, voro_radius(p, dim, random)); }
  var amp = 1.0; var sc = 1.0; let plain = detail == 0.0 || roughness == 0.0; let last = i32(ceil(detail)); let rmd = detail - floor(detail);
  if (feature == 3u) {
    var maxamp = half_cell; var dist = 8.0;
    for (var i = 0; i <= last; i++) {
      let o = voro_edge(p * sc, dim, random);
      if (plain) { dist = o; break; }
      if (f32(i) <= detail) { maxamp = mix(maxamp, half_cell / sc, amp); dist = mix(dist, min(dist, o / sc), amp); sc *= lacunarity; amp *= roughness; }
      else if (rmd != 0.0) { maxamp = mix(maxamp, mix(maxamp, half_cell / sc, amp), rmd); dist = mix(dist, min(dist, mix(dist, min(dist, o / sc), amp)), rmd); }
    }
    if (normalize_it) { dist /= maxamp; }
    return VoronoiOut(dist, v3(0.0), v3(0.0), 0.0, 0.0);
  }
  let corner = vec4<f32>(half_cell, select(0.0, half_cell, dim > 1u), select(0.0, half_cell, dim > 2u), select(0.0, half_cell, dim > 3u));
  let maxdist = voro_dist(vec4<f32>(0.0), corner, metric, expo) * select(1.0, 2.0, feature == 1u);
  var maxamp = 0.0; var r = VoroOut(0.0, v3(0.0), vec4<f32>(0.0));
  for (var i = 0; i <= last; i++) {
    var o: VoroOut;
    if (feature == 1u) { o = voro_f2(p * sc, dim, metric, expo, random); }
    else if (feature == 2u && smoothness != 0.0) { o = voro_smooth(p * sc, dim, metric, expo, random, smoothness); }
    else { o = voro_f1(p * sc, dim, metric, expo, random); }
    if (plain) { maxamp = 1.0; r = o; break; }
    if (f32(i) <= detail) {
      maxamp += amp; r.distance += o.distance * amp; r.color += o.color * amp; r.position = mix(r.position, o.position / sc, amp); sc *= lacunarity; amp *= roughness;
    } else if (rmd != 0.0) {
      maxamp = mix(maxamp, maxamp + amp, rmd); r.distance = mix(r.distance, r.distance + o.distance * amp, rmd); r.color = mix(r.color, r.color + o.color * amp, rmd);
      r.position = mix(r.position, mix(r.position, o.position / sc, amp), rmd);
    }
  }
  if (normalize_it) { r.distance /= maxamp * maxdist; r.color /= maxamp; }
  var q = vec4<f32>(0.0); if (scale != 0.0) { q = r.position / scale; }
  if (dim == 1u) { q = vec4<f32>(0.0, 0.0, 0.0, q.x); } else if (dim == 2u) { q = vec4<f32>(q.xy, 0.0, 0.0); } else if (dim == 3u) { q.w = 0.0; }
  return VoronoiOut(r.distance, r.color, q.xyz, q.w, 0.0);
}

struct GaborOut { value: f32, phase: f32, intensity: f32 }
fn gabor_kernel(d: f32, angle: f32) -> vec2<f32> { let e = exp(-PI * d) * (0.5 + 0.5 * cos(PI * d)); return vec2<f32>(e * cos(angle), e * sin(angle)); }
fn gabor2(p: vec2<f32>, frequency: f32, isotropy: f32, orientation: f32) -> vec2<f32> {
  let cell0 = floor(p); let f = p - cell0; var sum = vec2<f32>(0.0);
  for (var j = -1; j <= 1; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec2<f32>(f32(i), f32(j)); let cell = cell0 + o; let q = f - o;
    for (var n = 0; n < 8; n++) {
      let k = f32(n * 3); let d = q - hf3_2(vec3<f32>(cell, k + 1.0)); let l = dot(d, d); if (l >= 1.0) { continue; }
      let a = orientation + (hf3(vec3<f32>(cell, k)) - 0.5) * PI * isotropy;
      sum += select(1.0, -1.0, hf3(vec3<f32>(cell, k + 2.0)) < 0.5) * gabor_kernel(l, 2.0 * PI * dot(d, vec2<f32>(frequency * cos(a), frequency * sin(a))));
    }
  } }
  return sum;
}
fn gabor3(p: vec3<f32>, frequency: f32, isotropy: f32, dir: vec3<f32>) -> vec2<f32> {
  let cell0 = floor(p); let f = p - cell0; var sum = vec2<f32>(0.0);
  let incl = acos(clamp(dir.z, -1.0, 1.0)); let azim = sign1(dir.y) * acos(clamp(dir.x / sqrt(max(dir.x * dir.x + dir.y * dir.y, 1e-38)), -1.0, 1.0));
  for (var k = -1; k <= 1; k++) { for (var j = -1; j <= 1; j++) { for (var i = -1; i <= 1; i++) {
    let o = vec3<f32>(f32(i), f32(j), f32(k)); let cell = cell0 + o; let q = f - o;
    for (var n = 0; n < 8; n++) {
      let s = f32(n * 3); let d = q - hf4_3(vec4<f32>(cell, s + 1.0)); let l = dot(d, d); if (l >= 1.0) { continue; }
      var w = dir;
      if (isotropy != 0.0) {
        let h = vec4<f32>(cell, s); let a = incl + hf4(h) * PI * isotropy; let b = azim + hf4(h.zxwy) * PI * isotropy;
        w = vec3<f32>(sin(a) * cos(b), sin(a) * sin(b), cos(a));
      }
      sum += select(1.0, -1.0, hf4(vec4<f32>(cell, s + 2.0)) < 0.5) * gabor_kernel(l, 2.0 * PI * dot(d, frequency * w));
    }
  } } }
  return sum;
}
fn n_gabor(v: vec3<f32>, scale: f32, frequency0: f32, anisotropy: f32, orientation2: f32, orientation3: vec3<f32>, three: bool) -> GaborOut {
  let p = v * scale; let iso = 1.0 - saturate(anisotropy); let frequency = max(0.001, frequency0);
  var ph: vec2<f32>; var sd = 1.0;
  if (three) { ph = gabor3(p, frequency, iso, unit(orientation3)); sd = 0.840896415; } else { ph = gabor2(p.xy, frequency, iso, orientation2); }
  let norm = 6.0 * sd; var phase = 0.5; if (ph.x != 0.0 || ph.y != 0.0) { phase = (atan2(ph.y, ph.x) + PI) / (2.0 * PI); }
  return GaborOut(ph.y / norm * 0.5 + 0.5, phase, sqrt(dot(ph, ph)) / norm);
}

// kind 0 bands, 1 rings; axis 0 x, 1 y, 2 z, 3 diagonal or spherical; profile 0 sine, 1 saw, 2 triangle.
fn n_wave(v: vec3<f32>, scale: f32, distortion: f32, detail: f32, dscale: f32, droughness: f32, phase: f32, kind: u32, axis: u32, profile: u32) -> f32 {
  let p = (v * scale + v3(0.000001)) * 0.999999; var n: f32;
  if (kind == 0u) { if (axis == 0u) { n = p.x * 20.0; } else if (axis == 1u) { n = p.y * 20.0; } else if (axis == 2u) { n = p.z * 20.0; } else { n = (p.x + p.y + p.z) * 10.0; } }
  else { var r = p; if (axis == 0u) { r.x = 0.0; } else if (axis == 1u) { r.y = 0.0; } else if (axis == 2u) { r.z = 0.0; } n = sqrt(dot(r, r)) * 20.0; }
  n += phase;
  if (distortion != 0.0) { n += distortion * (noise_fbm(vec4<f32>(p * dscale, 0.0), 3u, clamp(detail, 0.0, 15.0), droughness, 2.0, true) * 2.0 - 1.0); }
  if (profile == 0u) { return 0.5 + 0.5 * sin(n - 0.5 * PI); }
  n /= TAU; if (profile == 1u) { return n - floor(n); }
  return abs(n - floor(n + 0.5)) * 2.0;
}
fn n_magic(v: vec3<f32>, scale: f32, distortion: f32, n: u32) -> vec3<f32> {
  let p = vec3<f32>((v.x * scale) % TAU, (v.y * scale) % TAU, (v.z * scale) % TAU);
  var x = sin((p.x + p.y + p.z) * 5.0); var y = cos((-p.x + p.y - p.z) * 5.0); var z = -cos((-p.x - p.y + p.z) * 5.0); let d = distortion;
  if (n > 0u) { x *= d; y *= d; z *= d; y = -cos(x - y + z) * d; }
  if (n > 1u) { x = cos(x - y - z) * d; }
  if (n > 2u) { z = sin(-x - y - z) * d; }
  if (n > 3u) { x = -cos(-x + y - z) * d; }
  if (n > 4u) { y = -sin(-x + y + z) * d; }
  if (n > 5u) { y = -cos(-x + y + z) * d; }
  if (n > 6u) { x = cos(x + y + z) * d; }
  if (n > 7u) { z = sin(x + y - z) * d; }
  if (n > 8u) { x = -cos(-x - y + z) * d; }
  if (n > 9u) { y = -sin(x - y + z) * d; }
  if (d != 0.0) { x /= 2.0 * d; y /= 2.0 * d; z /= 2.0 * d; }
  return vec3<f32>(0.5 - x, 0.5 - y, 0.5 - z);
}
// kind: 0 linear, 1 quadratic, 2 easing, 3 diagonal, 4 radial, 5 quadratic sphere, 6 spherical.
fn n_gradient(p: vec3<f32>, kind: u32) -> f32 {
  if (kind == 0u) { return saturate(p.x); }
  if (kind == 1u) { let r = max(p.x, 0.0); return saturate(r * r); }
  if (kind == 2u) { let r = saturate(p.x); return saturate(3.0 * r * r - 2.0 * r * r * r); }
  if (kind == 3u) { return saturate((p.x + p.y) * 0.5); }
  if (kind == 4u) { if (p.x == 0.0 && p.y == 0.0) { return 0.5; } return saturate(atan2(p.y, p.x) / TAU + 0.5); }
  let r = max(0.999999 - sqrt(dot(p, p)), 0.0);
  if (kind == 5u) { return saturate(r * r); } return saturate(r);
}
fn n_checker(v: vec3<f32>, scale: f32) -> f32 {
  let i = abs(vec3<i32>(floor((v * scale + v3(0.000001)) * 0.999999)));
  return select(0.0, 1.0, ((i.x % 2) == (i.y % 2)) == ((i.z % 2) != 0));
}
fn brick_noise(k: i32) -> f32 {
  var n = (bitcast<u32>(k) + 1013u) & 0x7fffffffu; n = (n >> 13u) ^ n;
  let nn = (n * (n * n * 60493u + 19990303u) + 1376312589u) & 0x7fffffffu; return 0.5 * (f32(nn) / 1073741824.0);
}
// x: tint between the two brick colours, y: mortar.
fn n_brick(v: vec3<f32>, scale: f32, mortar_size: f32, mortar_smooth: f32, bias: f32, width: f32, row: f32, offset_amount: f32, offset_every: i32, squash: f32, squash_every: i32) -> vec2<f32> {
  let p = v * scale; let r = i32(floor(p.y / row)); var w = width; var o = 0.0;
  if (offset_every != 0 && squash_every != 0) { if (r % squash_every == 0) { w *= squash; } if (r % offset_every == 0) { o = w * offset_amount; } }
  let b = i32(floor((p.x + o) / w)); let x = p.x + o - w * f32(b); let y = p.y - row * f32(r);
  let tint = saturate(brick_noise((r << 16u) + (b & 0xFFFF)) + bias);
  let d = min(min(x, y), min(w - x, row - y)); var m = 0.0;
  if (d < mortar_size) { if (mortar_smooth == 0.0) { m = 1.0; } else { m = smooth01((1.0 - d / mortar_size) / mortar_smooth); } }
  return vec2<f32>(tint, m);
}
fn n_brick_color(tm: vec2<f32>, a: vec3<f32>, b: vec3<f32>, mortar: vec3<f32>) -> vec3<f32> {
  var c = a; if (tm.y != 1.0) { c = (1.0 - tm.x) * a + tm.x * b; } return c * (1.0 - tm.y) + mortar * tm.y;
}

// projection: 0 flat, 1 sphere, 2 tube.
fn n_image_uv(p: vec3<f32>, projection: u32) -> vec2<f32> {
  if (projection == 0u) { return p.xy; }
  let c = (p - v3(0.5)) * 2.0;
  if (projection == 1u) {
    let l = dot(c, c); if (l <= 0.0) { return vec2<f32>(0.0); }
    var u = 0.0; if (c.x != 0.0 || c.y != 0.0) { u = 0.5 - atan2(c.x, c.y) / TAU; }
    return vec2<f32>(u, 1.0 - acos(clamp(c.z / sqrt(l), -1.0, 1.0)) * INV_PI);
  }
  let l = sqrt(c.x * c.x + c.y * c.y); if (l <= 0.0) { return vec2<f32>(0.0); }
  return vec2<f32>((1.0 - atan2(c.x / l, c.y / l) / PI) * 0.5, (c.z + 1.0) * 0.5);
}
fn n_env_uv(v: vec3<f32>, mirror_ball: bool) -> vec2<f32> {
  var d = safe_normalize(v);
  if (mirror_ball) { d.y -= 1.0; let k = 2.0 * sqrt(max(-0.5 * d.y, 0.0)); if (k > 0.0) { d /= k; } return vec2<f32>(0.5 * (d.x + 1.0), 0.5 * (d.z + 1.0)); }
  if (is_zero3(d)) { return vec2<f32>(0.0); }
  var a = 0.0; if (d.x != 0.0 || d.y != 0.0) { a = atan2(d.y, d.x); }
  return vec2<f32>((a - PI) / -TAU, (acos(clamp(d.z / sqrt(dot(d, d)), -1.0, 1.0)) - PI) / -PI);
}
fn n_box_weights(object_normal: vec3<f32>, blend: f32) -> vec3<f32> {
  var n = abs(object_normal); n /= n.x + n.y + n.z; let limit = 0.5 * (1.0 + blend); var w = vec3<f32>(0.0);
  if (n.x > limit * (n.x + n.y) && n.x > limit * (n.x + n.z)) { w.x = 1.0; }
  else if (n.y > limit * (n.x + n.y) && n.y > limit * (n.y + n.z)) { w.y = 1.0; }
  else if (n.z > limit * (n.x + n.z) && n.z > limit * (n.y + n.z)) { w.z = 1.0; }
  else if (blend > 0.0) {
    if (n.z < (1.0 - limit) * (n.y + n.x)) { w.x = saturate((n.x / (n.x + n.y) - 0.5 * (1.0 - blend)) / blend); w.y = 1.0 - w.x; }
    else if (n.x < (1.0 - limit) * (n.y + n.z)) { w.y = saturate((n.y / (n.y + n.z) - 0.5 * (1.0 - blend)) / blend); w.z = 1.0 - w.y; }
    else if (n.y < (1.0 - limit) * (n.x + n.z)) { w.x = saturate((n.x / (n.x + n.z) - 0.5 * (1.0 - blend)) / blend); w.z = 1.0 - w.x; }
    else { w = ((2.0 - limit) * n + v3(limit - 1.0)) / (2.0 * limit - 1.0); }
  } else { w.x = 1.0; }
  return w;
}
fn n_box_uv(p: vec3<f32>, n: vec3<f32>, axis: u32) -> vec2<f32> {
  if (axis == 0u) { return vec2<f32>(select(p.y, 1.0 - p.y, n.x < 0.0), p.z); }
  if (axis == 1u) { return vec2<f32>(select(p.x, 1.0 - p.x, n.y > 0.0), p.z); }
  return vec2<f32>(select(p.y, 1.0 - p.y, n.z > 0.0), p.x);
}
// Undoes premultiplication and the sRGB curve, after filtering as Cycles does.
fn n_image_decode(c0: vec4<f32>, unassociate: bool, srgb: bool) -> vec4<f32> {
  var c = c0; if (unassociate && c.w != 1.0 && c.w != 0.0) { c = vec4<f32>(c.xyz / c.w, c.w); }
  if (srgb) { c = vec4<f32>(srgb_to_linear1(c.x), srgb_to_linear1(c.y), srgb_to_linear1(c.z), c.w); }
  return c;
}
fn n_box_mix(a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, w: vec3<f32>) -> vec4<f32> { return a * w.x + b * w.y + c * w.z; }
