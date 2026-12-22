// Perlin noise and its fractals. After Cycles src/kernel/svm/{noise,fractal_noise,noisetex}.h: the gradient noise is BSD-3-Clause,
// (c) 2009-2010 Sony Pictures Imageworks Inc., et al.; the rest Apache-2.0, (c) Blender Foundation. Four corners at a time.
fn fade4(t: vec4<f32>) -> vec4<f32> { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
fn flip4(v: vec4<f32>, h: vec4<u32>, bit: u32) -> vec4<f32> { return bitcast<vec4<f32>>(bitcast<vec4<u32>>(v) ^ ((h >> vec4<u32>(bit)) << vec4<u32>(31u))); }
fn grad2(h7: vec4<u32>, x: vec4<f32>, y: vec4<f32>) -> vec4<f32> {
  let h = h7 & vec4<u32>(7u); let c = h < vec4<u32>(4u);
  return flip4(select(y, x, c), h, 0u) + flip4(2.0 * select(x, y, c), h, 1u);
}
fn grad3(hh: vec4<u32>, x: vec4<f32>, y: vec4<f32>, z: vec4<f32>) -> vec4<f32> {
  let h = hh & vec4<u32>(15u);
  let u = select(y, x, h < vec4<u32>(8u));
  let vt = select(z, x, (h & vec4<u32>(13u)) == vec4<u32>(12u));
  return flip4(u, h, 0u) + flip4(select(vt, y, h < vec4<u32>(4u)), h, 1u);
}
fn grad4(hh: vec4<u32>, x: vec4<f32>, y: vec4<f32>, z: vec4<f32>, w: vec4<f32>) -> vec4<f32> {
  let h = hh & vec4<u32>(31u);
  return flip4(select(y, x, h < vec4<u32>(24u)), h, 0u) + flip4(select(z, y, h < vec4<u32>(16u)), h, 1u) + flip4(select(w, z, h < vec4<u32>(8u)), h, 2u);
}
fn grad1(hh: u32, x: f32) -> f32 { let h = hh & 15u; let g = 1.0 + f32(h & 7u); return select(g, -g, (h & 8u) != 0u) * x; }
fn perlin1(p: f32) -> f32 {
  let i = floor(p); let f = p - i; let k = bitcast<u32>(i32(i));
  let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(grad1(hash1(k), f), grad1(hash1(k + 1u), f - 1.0), u);
}
// Corners in the order (0,0) (0,1) (1,0) (1,1) of the last two axes given.
fn bilerp(g: vec4<f32>, a: f32, b: f32) -> f32 { let t = mix(g.xy, g.zw, a); return mix(t.x, t.y, b); }
fn perlin2(p: vec2<f32>) -> f32 {
  let i = floor(p); let f = p - i; let k = bitcast<vec2<u32>>(vec2<i32>(i)); let u = fade4(vec4<f32>(f, 0.0, 0.0));
  let kk = 0xdeadbeefu + 21u;
  let h = jenkins_final4(vec4<u32>(k.x, k.x, k.x + 1u, k.x + 1u) + vec4<u32>(kk), vec4<u32>(k.y, k.y + 1u, k.y, k.y + 1u) + vec4<u32>(kk), vec4<u32>(kk));
  return bilerp(grad2(h, vec4<f32>(f.x, f.x, f.x - 1.0, f.x - 1.0), vec4<f32>(f.y, f.y - 1.0, f.y, f.y - 1.0)), u.x, u.y);
}
fn perlin3(p: vec3<f32>) -> f32 {
  let i = floor(p); let f = p - i; let k = bitcast<vec3<u32>>(vec3<i32>(i)); let u = fade4(vec4<f32>(f, 0.0));
  let kk = 0xdeadbeefu + 25u;
  let y = vec4<u32>(k.y, k.y, k.y + 1u, k.y + 1u) + vec4<u32>(kk); let z = vec4<u32>(k.z, k.z + 1u, k.z, k.z + 1u) + vec4<u32>(kk);
  let fy = vec4<f32>(f.y, f.y, f.y - 1.0, f.y - 1.0); let fz = vec4<f32>(f.z, f.z - 1.0, f.z, f.z - 1.0);
  let a = grad3(jenkins_final4(vec4<u32>(k.x + kk), y, z), vec4<f32>(f.x), fy, fz);
  let b = grad3(jenkins_final4(vec4<u32>(k.x + 1u + kk), y, z), vec4<f32>(f.x - 1.0), fy, fz);
  return bilerp(mix(a, b, u.x), u.y, u.z);
}
fn hash4x4(x: u32, y: vec4<u32>, z: vec4<u32>, w: u32) -> vec4<u32> {
  let k = vec4<u32>(0xdeadbeefu + 29u); var a = k + vec4<u32>(x); var b = k + y; var c = k + z;
  a -= c; a ^= rot4(c, 4u); c += b; b -= a; b ^= rot4(a, 6u); a += c; c -= b; c ^= rot4(b, 8u); b += a;
  a -= c; a ^= rot4(c, 16u); c += b; b -= a; b ^= rot4(a, 19u); a += c; c -= b; c ^= rot4(b, 4u); b += a;
  return jenkins_final4(a + vec4<u32>(w), b, c);
}
fn perlin4(p: vec4<f32>) -> f32 {
  let i = floor(p); let f = p - i; let k = bitcast<vec4<u32>>(vec4<i32>(i)); let u = fade4(f);
  let y = vec4<u32>(k.y, k.y, k.y + 1u, k.y + 1u); let z = vec4<u32>(k.z, k.z + 1u, k.z, k.z + 1u);
  let fy = vec4<f32>(f.y, f.y, f.y - 1.0, f.y - 1.0); let fz = vec4<f32>(f.z, f.z - 1.0, f.z, f.z - 1.0);
  let x0 = vec4<f32>(f.x); let x1 = vec4<f32>(f.x - 1.0); let w0 = vec4<f32>(f.w); let w1 = vec4<f32>(f.w - 1.0);
  let a = mix(grad4(hash4x4(k.x, y, z, k.w), x0, fy, fz, w0), grad4(hash4x4(k.x + 1u, y, z, k.w), x1, fy, fz, w0), u.x);
  let b = mix(grad4(hash4x4(k.x, y, z, k.w + 1u), x0, fy, fz, w1), grad4(hash4x4(k.x + 1u, y, z, k.w + 1u), x1, fy, fz, w1), u.x);
  return bilerp(mix(a, b, u.w), u.y, u.z);
}
// Repeats every 100000 to keep precision, as Cycles.
fn far1(p: f32) -> f32 { if (abs(p) < 100000.0) { return p; } return p % 100000.0 + select(0.0, 0.5, abs(p) >= 1000000.0); }
// Signed noise in the first `dim` components of p; a 1D point is in p.x.
fn snoise(p: vec4<f32>, dim: u32) -> f32 {
  if (dim == 3u) { return perlin3(vec3<f32>(far1(p.x), far1(p.y), far1(p.z))) * 0.9820; }
  if (dim == 2u) { return perlin2(vec2<f32>(far1(p.x), far1(p.y))) * 0.6616; }
  if (dim == 1u) { return perlin1(far1(p.x)) * 0.2500; }
  return perlin4(vec4<f32>(far1(p.x), far1(p.y), far1(p.z), far1(p.w))) * 0.8344;
}
fn noise_fbm(p: vec4<f32>, dim: u32, detail: f32, roughness: f32, lacunarity: f32, normalize_it: bool) -> f32 {
  var fscale = 1.0; var amp = 1.0; var maxamp = 0.0; var sum = 0.0; let n = i32(detail);
  for (var i = 0; i <= n; i++) { sum += snoise(fscale * p, dim) * amp; maxamp += amp; amp *= roughness; fscale *= lacunarity; }
  let rmd = detail - floor(detail);
  if (rmd != 0.0) {
    let sum2 = sum + snoise(fscale * p, dim) * amp;
    if (normalize_it) { return mix(0.5 * sum / maxamp + 0.5, 0.5 * sum2 / (maxamp + amp) + 0.5, rmd); }
    return mix(sum, sum2, rmd);
  }
  if (normalize_it) { return 0.5 * sum / maxamp + 0.5; }
  return sum;
}
// kind: 0 multifractal, 1 fBM, 2 hybrid, 3 ridged, 4 hetero terrain.
fn noise_kind(q: vec4<f32>, dim: u32, detail: f32, roughness: f32, lacunarity: f32, off: f32, gain: f32, kind: u32, normalize_it: bool) -> f32 {
  if (kind == 1u) { return noise_fbm(q, dim, detail, roughness, lacunarity, normalize_it); }
  var p = q; let n = i32(detail); let rmd = detail - floor(detail);
  if (kind == 0u) {
    var value = 1.0; var pwr = 1.0;
    for (var i = 0; i <= n; i++) { value *= pwr * snoise(p, dim) + 1.0; pwr *= roughness; p *= lacunarity; }
    if (rmd != 0.0) { value *= rmd * pwr * snoise(p, dim) + 1.0; }
    return value;
  }
  if (kind == 2u) {
    var pwr = 1.0; var value = 0.0; var weight = 1.0;
    for (var i = 0; weight > 0.001 && i <= n; i++) {
      weight = min(weight, 1.0); let s = (snoise(p, dim) + off) * pwr; pwr *= roughness; value += weight * s; weight *= gain * s; p *= lacunarity;
    }
    if (rmd != 0.0 && weight > 0.001) { weight = min(weight, 1.0); value += rmd * weight * ((snoise(p, dim) + off) * pwr); }
    return value;
  }
  if (kind == 3u) {
    var pwr = roughness; var s = off - abs(snoise(p, dim)); s *= s; var value = s;
    for (var i = 1; i <= n; i++) { p *= lacunarity; let w = saturate(s * gain); s = off - abs(snoise(p, dim)); s *= s; s *= w; value += s * pwr; pwr *= roughness; }
    return value;
  }
  var pwr = roughness; var value = off + snoise(p, dim); p *= lacunarity;
  for (var i = 1; i <= n; i++) { value += (snoise(p, dim) + off) * pwr * value; pwr *= roughness; p *= lacunarity; }
  if (rmd != 0.0) { value += rmd * ((snoise(p, dim) + off) * pwr * value); }
  return value;
}
// Offsets of 100..200 that stand in for a seed.
fn seed_offset(seed: f32, dim: u32) -> vec4<f32> {
  if (dim == 1u) { return vec4<f32>(100.0 + hf1(seed) * 100.0, 0.0, 0.0, 0.0); }
  var o = vec4<f32>(100.0 + hf2(vec2<f32>(seed, 0.0)) * 100.0, 100.0 + hf2(vec2<f32>(seed, 1.0)) * 100.0, 0.0, 0.0);
  if (dim > 2u) { o.z = 100.0 + hf2(vec2<f32>(seed, 2.0)) * 100.0; }
  if (dim > 3u) { o.w = 100.0 + hf2(vec2<f32>(seed, 3.0)) * 100.0; }
  return o;
}
fn noise_point(v: vec3<f32>, w: f32, scale: f32, distortion: f32, dim: u32) -> vec4<f32> {
  var p = vec4<f32>(v * scale, w * scale); if (dim == 1u) { p = vec4<f32>(p.w, 0.0, 0.0, 0.0); }
  if (distortion != 0.0) {
    var d = vec4<f32>(0.0); d.x = snoise(p + seed_offset(0.0, dim), dim);
    if (dim > 1u) { d.y = snoise(p + seed_offset(1.0, dim), dim); }
    if (dim > 2u) { d.z = snoise(p + seed_offset(2.0, dim), dim); }
    if (dim > 3u) { d.w = snoise(p + seed_offset(3.0, dim), dim); }
    p += d * distortion;
  }
  return p;
}
fn n_noise_value(v: vec3<f32>, w: f32, scale: f32, detail: f32, roughness: f32, lacunarity: f32, off: f32, gain: f32, distortion: f32, dim: u32, kind: u32, normalize_it: bool) -> f32 {
  return noise_kind(noise_point(v, w, scale, distortion, dim), dim, clamp(detail, 0.0, 15.0), max(roughness, 0.0), lacunarity, off, gain, kind, normalize_it);
}
fn n_noise_color(v: vec3<f32>, w: f32, scale: f32, detail0: f32, roughness0: f32, lacunarity: f32, off: f32, gain: f32, distortion: f32, dim: u32, kind: u32, normalize_it: bool) -> vec4<f32> {
  let p = noise_point(v, w, scale, distortion, dim); let detail = clamp(detail0, 0.0, 15.0); let roughness = max(roughness0, 0.0); let d = f32(dim);
  let r = noise_kind(p, dim, detail, roughness, lacunarity, off, gain, kind, normalize_it);
  let g = noise_kind(p + seed_offset(d, dim), dim, detail, roughness, lacunarity, off, gain, kind, normalize_it);
  let b = noise_kind(p + seed_offset(d + 1.0, dim), dim, detail, roughness, lacunarity, off, gain, kind, normalize_it);
  return vec4<f32>(r, g, b, r);
}
fn n_white_noise(v: vec3<f32>, w: f32, dim: u32) -> vec4<f32> {
  var c: vec3<f32>;
  switch (dim) { case 1u: { c = hf1_3(w); } case 2u: { c = hf2_3(v.xy); } case 3u: { c = hf3_3(v); } default: { c = hf4_3(vec4<f32>(v, w)); } }
  return vec4<f32>(c, c.x);
}
