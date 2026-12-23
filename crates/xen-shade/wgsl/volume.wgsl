// Volume shaders and phase functions. After Cycles src/kernel/closure/volume*.h and svm/closure.h, Apache-2.0, (c) Blender Foundation.
// A volume program leaves in Closures: `transparent` the extinction and `emission` the light given off, both a metre, and one lobe a phase
// function whose weight is its share of the scattering. Mie follows Jendersie and d'Eon 2023.
const K_VOLUME_HG: u32 = 50u;
const K_VOLUME_RAYLEIGH: u32 = 51u;
const K_VOLUME_DRAINE: u32 = 52u;
const K_VOLUME_FOURNIER: u32 = 53u;
fn inv_cbrt(x: f32) -> f32 { return pow(max(x, 1e-38), -1.0 / 3.0); }
fn phase_hg(c: f32, g: f32) -> f32 { if (abs(g) < 1e-3) { return 0.07957747154594767; } let f = 1.0 + g * (g - 2.0 * c); return (1.0 - g * g) / (12.566370614359172 * f * safe_sqrt(f)); }
fn phase_rayleigh(c: f32) -> f32 { return 0.05968310365946075 * (1.0 + c * c); }
fn phase_draine(c: f32, g: f32, a: f32) -> f32 {
  if (abs(g) < 1e-3 && a > 0.999) { return phase_rayleigh(c); } if (abs(a) < 1e-3) { return phase_hg(c, g); }
  let g2 = g * g; let f = 1.0 + g2 - 2.0 * g * c; return ((1.0 - g2) * (1.0 + a * c * c)) / ((1.0 + a * (1.0 + 2.0 * g2) * (1.0 / 3.0)) * 12.566370614359172 * f * sqrt(f));
}
fn fournier_delta(n: f32, s2: f32) -> f32 { return 4.0 * s2 / (3.0 * sqr(n - 1.0)); }
fn fournier_setup(b: f32, n: f32) -> vec3<f32> { let d90 = fournier_delta(n, 0.5); let d180 = fournier_delta(n, 1.0); let v = -log(2.0 * b * (d90 - 1.0) + 1.0) / log(d90); return vec3<f32>(n, v, (pow(d180, -v) - 1.0) / (d180 - 1.0)); }
fn fournier_at(c: f32, delta: f32, dv: f32, v: f32, s2: f32, k: f32) -> f32 {
  let m = 1.0 - delta; let q = 1.0 - dv; var p: f32;
  if (abs(m) < 1e-3) { p = v * ((v - 1.0) - (v + 1.0) / s2) * 0.039788735772973836 + v * (v + 1.0) * m * (2.0 * (v - 1.0) - (2.0 * v + 1.0) / s2) * 0.013262911924324612; }
  else { p = (v * m - q + (delta * q - v * m) / s2) / (12.566370614359172 * m * m * dv); }
  return p + k * (3.0 * c * c - 1.0);
}
fn phase_fournier(c: f32, k: vec3<f32>) -> f32 { if (abs(c) >= 1.0) { return 0.0; } let s2 = 0.5 * (1.0 - c); let d = fournier_delta(k.x, s2); return fournier_at(c, d, pow(d, k.y), k.y, s2, k.z * 0.019894367886486918); }
fn fournier_cos(u: f32, k: vec3<f32>) -> f32 {
  let v = k.y; var c = 0.64278760968;
  for (var i = 0u; i < 20u; i++) {
    let s2 = 0.5 * (1.0 - c); let d = fournier_delta(k.x, s2); let dv = pow(d, v); let m = 1.0 - d; let q = 1.0 - dv; var f: f32;
    if (abs(m) < 1e-3) { f = 1.0 + v * (1.0 - s2) * (1.0 - 0.5 * (v + 1.0) * m); } else { f = (1.0 - dv * d - q * s2) / (m * dv); }
    f += k.z * 0.125 * c * (1.0 - c * c); var n = c + 0.15915494309189535 * (f - u) / fournier_at(c, d, dv, v, s2, k.z * 0.019894367886486918);
    if (n >= 1.0) { n = max(lerp1(c, 1.0, 0.5), 0.99); } if (abs(c - n) < 1e-6 || n == 1.0) { return n; } c = n;
  }
  return c;
}
fn draine_cos(g: f32, a: f32, u: f32) -> f32 {
  if (abs(g) < 1e-2) { let ia = 1.0 / a; let b = (3.0 + a) * ia * (0.5 - u); let w = -inv_cbrt(b + sqrt(b * b + ia * ia * ia)); return 1.0 / w - w / a; }
  let g2 = g * g; let g3 = g * g2; let g4 = g2 * g2; let g6 = g2 * g4; let p2 = sqr(1.0 + g2); let t1 = a * (g4 - 1.0); let t1c = t1 * t1 * t1;
  let t2 = -1296.0 * (g2 - 1.0) * (a - a * g2) * t1 * (4.0 * g2 + a * p2); let t9 = 2.0 + g2 + g3 * (1.0 + 2.0 * g2) * (2.0 * u - 1.0); let t3 = 3.0 * g2 * (1.0 + g * (2.0 * u - 1.0)) + a * t9;
  let t4a = 432.0 * t1c + t2 + 432.0 * (a * (1.0 - g2)) * t3 * t3; let t10 = a * (2.0 * g4 - g2 - g6); let t4b = 144.0 * t10; let t4 = t4a + safe_sqrt(-4.0 * t4b * t4b * t4b + t4a * t4a); let r = inv_cbrt(t4);
  let cb = 1.2599210498948732; let t6 = (2.0 * t1 + 48.0 * cb * t10 * r + 1.0 / (3.0 * cb * r)) / (a * (1.0 - g2)); let t5 = 6.0 * (1.0 + g2) + t6; let t7 = 6.0 * (1.0 + g2) - (8.0 * t3) / (a * (g2 - 1.0) * safe_sqrt(t5)) - t6;
  return (1.0 + g2 - 0.25 * sqr(safe_sqrt(t7) - safe_sqrt(t5))) / (2.0 * g);
}
// Density per solid angle of turning by an angle with cosine `c`; the phase functions integrate to one.
fn xen_phase_eval(c: ptr<function, Closure>, x: f32) -> f32 {
  let k = (*c).kind; if (k == K_VOLUME_HG) { return phase_hg(x, (*c).param); } if (k == K_VOLUME_RAYLEIGH) { return phase_rayleigh(x); } if (k == K_VOLUME_DRAINE) { return phase_draine(x, (*c).param, (*c).extra); } if (k == K_VOLUME_FOURNIER) { return phase_fournier(x, (*c).c0); } return 0.0;
}
fn hg_cos(g: f32, u: f32) -> f32 { let c = 1.0 - 2.0 * u; if (abs(g) < 1e-3) { return c; } let k = (1.0 - g * g) / (1.0 - g * c); return (1.0 + g * g - k * k) / (2.0 * g); }
fn rayleigh_cos(u: f32) -> f32 { let a = 2.0 - 4.0 * u; let w = -inv_cbrt(sqrt(1.0 + a * a) + a); return 1.0 / w - w; }
fn xen_phase_cos(c: ptr<function, Closure>, u: f32) -> f32 {
  let k = (*c).kind; let g = (*c).param; let a = (*c).extra; var x = 1.0;
  if (k == K_VOLUME_RAYLEIGH || (k == K_VOLUME_DRAINE && abs(g) < 1e-3 && a > 0.999)) { x = rayleigh_cos(u); } else if (k == K_VOLUME_HG || (k == K_VOLUME_DRAINE && abs(a) < 1e-3)) { x = hg_cos(g, u); } else if (k == K_VOLUME_DRAINE) { x = draine_cos(g, a, u); } else if (k == K_VOLUME_FOURNIER) { x = fournier_cos(u, (*c).c0); }
  return clamp(x, -1.0, 1.0);
}
fn keep_g(g: f32) -> f32 { return sign1(g) * min(abs(g), 0.999); }
fn phase_lobe(out: ptr<function, Closures>, w: vec3<f32>, kind: u32, g: f32, a: f32, k: vec3<f32>) { if (!room(out, w)) { return; } var c = blank(kind, w, (*out).normal); c.param = keep_g(g); c.extra = a; c.c0 = k; push(out, c, 3u); }
// Diameter to the mix of Henyey-Greenstein and Draine: g of both, alpha, share of Draine.
fn mie_fit(d0: f32) -> vec4<f32> {
  let d = max(d0, 0.0); if (d <= 0.1) { return vec4<f32>(13.8 * d * d, 1.1456 * d * sin(9.29044 * d), 250.0, 0.252977 - 312.983 * pow(d, 4.3)); }
  let l = log(d); if (d < 1.5) { let a = (l - 0.238604) * (l + 1.00667); let b = 0.507522 - 0.15677 * l; let c = 1.19692 * cos(a / b) + 1.37932 * l + 0.0625835; return vec4<f32>(0.862 - 0.143 * l * l, 0.379685 * cos(c) + 0.344213, 250.0, 0.146209 * cos(3.38707 * l + 2.11193) + 0.316072 + 0.0778917 * l); }
  if (d < 5.0) { let m = log(l); return vec4<f32>(0.0604931 * m + 0.940256, 0.500411 - (0.081287 / (-2.0 * l + tan(l) + 1.27551)), 7.30354 * l + 6.31675, 0.026914 * (l - cos(5.68947 * (m - 0.0292149))) + 0.3764); }
  return vec4<f32>(exp(-0.0990567 / (d - 1.67154)), exp(-2.20679 / (d + 3.91029) - 0.428934), exp(3.62489 - 8.29288 / (d + 5.52825)), exp(-0.599085 / (d - 0.641583) - 0.665888));
}
// Models: 0 Henyey-Greenstein (g), 1 Fournier-Forand (backscatter, ior), 2 Draine (g, alpha), 3 Rayleigh, 4 Mie (diameter).
fn add_phase(out: ptr<function, Closures>, w: vec3<f32>, model: u32, p: f32, q: f32) {
  let z = v3(0.0); if (model == 0u) { phase_lobe(out, w, K_VOLUME_HG, p, 0.0, z); } else if (model == 1u) { phase_lobe(out, w, K_VOLUME_FOURNIER, 0.0, 0.0, fournier_setup(min(abs(p), 0.499), max(q, 1.001))); } else if (model == 2u) { phase_lobe(out, w, K_VOLUME_DRAINE, p, q, z); }
  else if (model == 3u) { phase_lobe(out, w, K_VOLUME_RAYLEIGH, 0.0, 0.0, z); } else { let m = mie_fit(p); phase_lobe(out, w * (1.0 - m.w), K_VOLUME_HG, m.x, 0.0, z); phase_lobe(out, w * m.w, K_VOLUME_DRAINE, m.y, m.z, z); }
}
fn c_volume_scatter(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, density: f32, model: u32, p: f32, q: f32) { let s = color * (w * max(density, 0.0)); add_phase(out, s, model, p, q); (*out).transparent += s; }
fn c_volume_absorb(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, density: f32) { (*out).transparent += (v3(1.0) - color) * (w * max(density, 0.0)); }
fn c_volume_coefficients(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, absorb: vec3<f32>, scatter: vec3<f32>, emit: vec3<f32>, model: u32, p: f32, q: f32) { if (!is_zero3(scatter)) { add_phase(out, scatter * w, model, p, q); } (*out).transparent += (absorb + scatter) * w; if (!is_zero3(emit)) { (*out).emission += emit * w; (*out).flags |= 32u; } }
fn c_volume_principled(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, density0: f32, g: f32, absorption: vec3<f32>, strength: f32, tint: vec3<f32>, blackbody: f32, warm: vec3<f32>, kelvin: f32) {
  let density = w * max(density0, 0.0); if (density > 0.0) { add_phase(out, color * density, 0u, g, 0.0); let a = sqrt(max(absorption, v3(0.0))); (*out).transparent += (color + max(v3(1.0) - color, v3(0.0)) * max(v3(1.0) - a, v3(0.0))) * density; }
  if (strength > 0.0) { (*out).emission += tint * (strength * w); (*out).flags |= 32u; }
  if (blackbody > 0.0) { let t = max(kelvin, 0.0); let i = 1.8049360796757206e-14 * lerp1(1.0, t * t * t * t, blackbody); if (i > 0.0) { (*out).emission += warm * n_blackbody(t) * (i * w); (*out).flags |= 32u; } }
}
