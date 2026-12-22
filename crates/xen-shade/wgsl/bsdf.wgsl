// Scattering. After Cycles src/kernel/closure/*.h: Apache-2.0, (c) Blender Foundation; microfacet, hair, velvet and Fresnel parts
// BSD-3-Clause, (c) 2009-2010 Sony Pictures Imageworks Inc. et al. (adapted from Open Shading Language).
const F_BACK: u32 = 256u;
const F_CURVE: u32 = 512u;
const F_BUMP: u32 = 1024u;
const K_DIFFUSE: u32 = 1u;
const K_OREN_NAYAR: u32 = 2u;
const K_TRANSLUCENT: u32 = 3u;
const K_ROUGH_TRANSLUCENT: u32 = 4u;
const K_SHEEN: u32 = 5u;
const K_VELVET: u32 = 6u;
const K_DIFFUSE_TOON: u32 = 7u;
const K_GGX: u32 = 10u;
const K_GGX_REFRACTION: u32 = 11u;
const K_GGX_GLASS: u32 = 12u;
const K_BECKMANN: u32 = 13u;
const K_BECKMANN_REFRACTION: u32 = 14u;
const K_BECKMANN_GLASS: u32 = 15u;
const K_THIN_GLASS: u32 = 16u;
const K_ASHIKHMIN_SHIRLEY: u32 = 17u;
const K_GLOSSY_TOON: u32 = 18u;
const K_HAIR_R: u32 = 20u;
const K_HAIR_T: u32 = 21u;
const K_CHIANG: u32 = 22u;
const K_HUANG: u32 = 23u;
const K_TRANSPARENT: u32 = 30u;
const K_PORTAL: u32 = 31u;
const K_BSSRDF: u32 = 40u;
const WEIGHT_CUTOFF: f32 = 1e-5;
const FILM_CUTOFF: f32 = 0.1;

struct Frame { x: vec3<f32>, y: vec3<f32> }
fn frame(n: vec3<f32>) -> Frame {
  var a: vec3<f32>;
  if (n.x != n.y || n.x != n.z) { a = vec3<f32>(n.z - n.y, n.x - n.z, n.y - n.x); } else { a = vec3<f32>(n.z - n.y, n.x + n.z, -n.y - n.x); }
  a = unit(a); return Frame(a, cross(n, a));
}
fn frame_tangent(n: vec3<f32>, t: vec3<f32>) -> Frame { let y = unit(cross(n, t)); return Frame(cross(y, n), y); }
fn frame_safe(n: vec3<f32>, t: vec3<f32>) -> Frame { let y = safe_normalize(cross(n, t)); if (dot(y, y) < 0.99) { return frame(n); } return Frame(cross(y, n), y); }
fn to_world3(p: vec3<f32>, x: vec3<f32>, y: vec3<f32>, z: vec3<f32>) -> vec3<f32> { return p.x * x + p.y * y + p.z * z; }
fn to_local3(p: vec3<f32>, x: vec3<f32>, y: vec3<f32>, z: vec3<f32>) -> vec3<f32> { return vec3<f32>(dot(p, x), dot(p, y), dot(p, z)); }
fn mirror(v: vec3<f32>, n: vec3<f32>) -> vec3<f32> { return v - 2.0 * dot(n, v) * n; }
fn sample_disk(r: vec2<f32>) -> vec2<f32> {
  let a = 2.0 * r.x - 1.0; let b = 2.0 * r.y - 1.0; if (a == 0.0 && b == 0.0) { return vec2<f32>(0.0); }
  if (a * a > b * b) { let p = PI * 0.25 * (b / a); return vec2<f32>(a * cos(p), a * sin(p)); }
  let p = PI * 0.5 - PI * 0.25 * (a / b); return vec2<f32>(b * cos(p), b * sin(p));
}
fn sin_of_cos(c: f32) -> f32 { return safe_sqrt(1.0 - c * c); }
fn sample_hemisphere(n: vec3<f32>, r: vec2<f32>) -> vec4<f32> {
  let d = sample_disk(r); let z = safe_sqrt(1.0 - dot(d, d)); let f = frame(n);
  return vec4<f32>(d.x * f.x + d.y * f.y + z * n, z * INV_PI);
}
fn one_minus_cos(a: f32) -> f32 { return select(0.5 * a * a, 1.0 - cos(a), a > 0.02); }

fn table1(x0: f32, at: u32, n: u32) -> f32 {
  let x = saturate(x0) * f32(n - 1u); let i = min(u32(x), n - 1u); let j = min(i + 1u, n - 1u); let t = x - f32(i);
  return (1.0 - t) * xen_data(at + i) + t * xen_data(at + j);
}
fn table2(x: f32, y0: f32, at: u32, nx: u32, ny: u32) -> f32 {
  let y = saturate(y0) * f32(ny - 1u); let i = min(u32(y), ny - 1u); let j = min(i + 1u, ny - 1u); let t = y - f32(i);
  return (1.0 - t) * table1(x, at + nx * i, nx) + t * table1(x, at + nx * j, nx);
}
fn table3(x: f32, y: f32, z0: f32, at: u32) -> f32 {
  let z = saturate(z0) * 15.0; let i = min(u32(z), 15u); let j = min(i + 1u, 15u); let t = z - f32(i);
  return (1.0 - t) * table2(x, y, at + 256u * i, 16u, 16u) + t * table2(x, y, at + 256u * j, 16u, 16u);
}

// Fresnel.
struct Polar { r: vec2<f32>, phase: vec2<f32>, cos_t: f32 }
fn fresnel_polar(c0: f32, eta: f32) -> Polar {
  let q = eta * eta - (1.0 - c0 * c0); if (q <= 0.0) { return Polar(vec2<f32>(1.0), vec2<f32>(1.0), 0.0); }
  let c = abs(c0); let t = -sqrt(q) / eta;
  let rs = (c + eta * t) / (c - eta * t); let rp = (t + eta * c) / (eta * c - t);
  return Polar(vec2<f32>(rs * rs, rp * rp), vec2<f32>(select(-1.0, 1.0, rs >= 0.0), select(-1.0, 1.0, rp >= 0.0)), t);
}
fn fresnel_avg(p: Polar) -> f32 { return (p.r.x + p.r.y) * 0.5; }
fn refract_cos(i: vec3<f32>, n: vec3<f32>, cos_t: f32, inv_eta: f32) -> vec3<f32> { return (inv_eta * dot(n, i) + cos_t) * n - inv_eta * i; }
fn dielectric_fss(eta: f32) -> f32 { if (eta < 1.0) { return 0.997118 + eta * (0.1014 - eta * (0.965241 + eta * 0.130607)); } return (eta - 1.0) / (4.08567 + 1.00071 * eta); }
fn f0_of_ior(ior: f32) -> f32 { return sqr((ior - 1.0) / (ior + 1.0)); }
fn ior_of_f0(f0: f32) -> f32 { let s = sqrt(clamp(f0, 0.0, 0.99)); return (1.0 + s) / (1.0 - s); }
const F82_5: f32 = 0.462664366;  // (6/7)^5
const F82_K: f32 = 17.651291;  // 7 / (6/7)^6
fn f82_fss(f0: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return lerp3(f0, v3(1.0), 1.0 / 21.0) - b * (1.0 / 126.0); }
fn f82_b(f0: vec3<f32>, f82: vec3<f32>) -> vec3<f32> { return F82_K * (lerp3(f0, v3(1.0), F82_5) - f82); }
fn f82_eval(c: f32, f0: vec3<f32>, b: vec3<f32>) -> vec3<f32> { let s = saturate(1.0 - c); let s5 = s * s * s * s * s; return saturate(lerp3(f0, v3(1.0), s5) - b * (c * s5 * s)); }
struct Conductor { r: vec2<f32>, s: vec2<f32>, p: vec2<f32> }
fn conductor_polar(c: f32, e1: f32, n: f32, k: f32, f82: f32) -> Conductor {
  let e1q = e1 * e1; let nq = n * n; let kq = k * k; let nk = 2.0 * n * k;
  let t1 = nq - kq - e1q * (1.0 - c * c); let t2 = sqrt(t1 * t1 + nk * nk); let uq = max(0.5 * (t2 + t1), 0.0); let vq = max(0.5 * (t2 - t1), 0.0); let u = sqrt(uq); let v = sqrt(vq);
  var r: vec2<f32>;
  if (f82 >= 0.0) {
    let m = n / e1; let kk = sqr(k / e1); let f0 = (sqr(m - 1.0) + kk) / (sqr(m + 1.0) + kk);
    let b = F82_K * (lerp1(f0, 1.0, F82_5) - f82); let s = saturate(1.0 - c); let s5 = s * s * s * s * s; r = vec2<f32>(clamp(lerp1(f0, 1.0, s5) - b * c * s5 * s, 0.0, 1.0));
  } else {
    let t3 = (nq - kq) * c; let t4 = nk * c;
    r = vec2<f32>(safe_div(sqr(e1 * c - u) + vq, sqr(e1 * c + u) + vq), safe_div(sqr(t3 - e1 * u) + sqr(t4 - e1 * v), sqr(t3 + e1 * u) + sqr(t4 + e1 * v)));
  }
  let rs = -uq - vq + sqr(e1 * c); let is = -2.0 * e1 * c * v; let ms = sqrt(rs * rs + is * is);
  let rp = sqr((nq + kq) * c) - e1q * (uq + vq); let ip = 2.0 * e1 * c * (nk * u - (nq - kq) * v); let mp = sqrt(rp * rp + ip * ip);
  var s = vec2<f32>(1.0, 0.0); if (ms != 0.0) { s = vec2<f32>(rs, is) / ms; } var p = vec2<f32>(1.0, 0.0); if (mp != 0.0) { p = vec2<f32>(rp, ip) / mp; }
  return Conductor(r, s, p);
}
fn fresnel_conductor(c: f32, n: vec3<f32>, k: vec3<f32>) -> vec3<f32> {
  let x = conductor_polar(c, 1.0, n.x, k.x, -1.0).r; let y = conductor_polar(c, 1.0, n.y, k.y, -1.0).r; let z = conductor_polar(c, 1.0, n.z, k.z, -1.0).r;
  return vec3<f32>(x.x + x.y, y.x + y.y, z.x + z.y) * 0.5;
}
// Thin film, after Belcour and Barla, "A Practical Extension to Microfacet Theory for the Modeling of Varying Iridescence".
fn airy(ch: u32, r12: f32, r23: f32, opd: f32, phase: vec2<f32>) -> f32 {
  let t121 = 1.0 - r12; let r123 = r12 * r23; let rt = sqrt(r123); let rs = t121 * t121 * r23 / (1.0 - r123);
  var acc = phase; var r = rs + r12; var cm = rs - t121;
  for (var m = 1; m < 4; m++) {
    cm *= rt; let x = TAU * (f32(m) * opd) / 60000.0;
    r += cm * 2.0 * (acc.x * table1(x, T_FILM + ch * 512u, 512u) + acc.y * table1(x, T_FILM + (ch + 3u) * 512u, 512u));
    acc = vec2<f32>(acc.x * phase.x - acc.y * phase.y, acc.x * phase.y + acc.y * phase.x);
  }
  return r;
}
// x: reflectance, y: cosine of the refracted ray (dielectrics).
fn iridescence(ch: u32, thickness: f32, film0: f32, n: f32, k: f32, f82: f32, c1: f32, conductive: bool) -> vec2<f32> {
  var film = film0; if (thickness < 1.0) { film = lerp1(1.0, film, smooth01(thickness)); }
  let a = fresnel_polar(c1, film); if (a.r.x == 1.0 && a.r.y == 1.0) { return vec2<f32>(1.0, 0.0); }
  var r23: vec2<f32>; var ps: vec2<f32>; var pp: vec2<f32>; var c3 = 0.0;
  if (conductive) { let q = conductor_polar(-a.cos_t, film, n, k, f82); r23 = q.r; ps = q.s; pp = q.p; }
  else { let q = fresnel_polar(-a.cos_t, n / film); if (q.r.x == 1.0 && q.r.y == 1.0) { return vec2<f32>(1.0, 0.0); } r23 = q.r; ps = vec2<f32>(q.phase.x, 0.0); pp = vec2<f32>(q.phase.y, 0.0); c3 = q.cos_t; }
  let opd = -2.0 * film * thickness * a.cos_t;
  return vec2<f32>(saturate(0.5 * (airy(ch, a.r.x, r23.x, opd, ps * -a.phase.x) + airy(ch, a.r.y, r23.y, opd, pp * -a.phase.y))), c3);
}
struct Fres { r: vec3<f32>, t: vec3<f32>, cos_t: f32 }
// Generalised Schlick; a negative exponent means the real dielectric curve remapped to f0..f90.
fn schlick(f0: vec3<f32>, f90: vec3<f32>, rt: vec3<f32>, tt: vec3<f32>, expo: f32, thickness: f32, film: f32, ior: f32, c: f32) -> Fres {
  var f: vec3<f32>; var cos_t = 0.0;
  if (thickness > FILM_CUTOFF) {
    let a = iridescence(0u, thickness, film, ior, 0.0, -1.0, c, false); let b = iridescence(1u, thickness, film, ior, 0.0, -1.0, c, false); let d = iridescence(2u, thickness, film, ior, 0.0, -1.0, c, false);
    f = vec3<f32>(a.x, b.x, d.x); cos_t = a.y; let real = f0_of_ior(ior);
    if (real > 1e-5 && !eq3(f, v3(1.0))) { let s = saturate((f - v3(1.0)) / (real - 1.0)); f *= v3(1.0) + s * (f0 / real - v3(1.0)); }
  } else if (expo < 0.0) {
    let p = fresnel_polar(c, ior); cos_t = p.cos_t; let real = f0_of_ior(ior); f = lerp3(f0, f90, saturate((fresnel_avg(p) - real) / (1.0 - real)));
  } else {
    let q = 1.0 - (1.0 - c * c) / (ior * ior); if (q <= 0.0) { return Fres(rt, v3(0.0), 0.0); }
    cos_t = sqrt(q); f = lerp3(f0, f90, safe_pow(1.0 - select(c, cos_t, ior < 1.0), expo));
  }
  return Fres(f * rt, (v3(1.0) - f) * tt, cos_t);
}
fn is_refraction(k: u32) -> bool { return k == K_GGX_REFRACTION || k == K_BECKMANN_REFRACTION; }
fn is_glass(k: u32) -> bool { return k == K_GGX_GLASS || k == K_BECKMANN_GLASS; }
fn is_microfacet(k: u32) -> bool { return k >= K_GGX && k <= K_ASHIKHMIN_SHIRLEY; }
// Closure::fresnel: 0 none, 1 dielectric, 2 conductor (c0 n, c1 k), 3 Schlick (c0 f0, c1 f90, c2 and c3 tints, param exponent), 4 F82 (c0 f0, c1 b).
fn microfacet_fresnel(c: ptr<function, Closure>, cos_hi: f32) -> Fres {
  let refl = !is_refraction((*c).kind); let trans = is_glass((*c).kind) || !refl; var f: Fres;
  switch ((*c).fresnel) {
    case 1u: { let p = fresnel_polar(cos_hi, (*c).ior); let a = fresnel_avg(p); f = Fres(v3(a), v3(1.0 - a), p.cos_t); }
    case 2u: {
      let n = (*c).c0; let k = (*c).c1; let d = (*c).film_thickness; let m = (*c).film_ior;
      if (d > FILM_CUTOFF) { f = Fres(vec3<f32>(iridescence(0u, d, m, n.x, k.x, -1.0, cos_hi, true).x, iridescence(1u, d, m, n.y, k.y, -1.0, cos_hi, true).x, iridescence(2u, d, m, n.z, k.z, -1.0, cos_hi, true).x), v3(0.0), 0.0); }
      else { f = Fres(fresnel_conductor(cos_hi, n, k), v3(0.0), 0.0); }
    }
    case 3u: { f = schlick((*c).c0, (*c).c1, (*c).c2, (*c).c3, (*c).param, (*c).film_thickness, (*c).film_ior, (*c).ior, cos_hi); }
    case 4u: {
      if ((*c).film_thickness > FILM_CUTOFF) {
        let r = min((*c).c0, v3(0.999)); let g = f82_eval(1.0 / 7.0, (*c).c0, (*c).c1); let s = sqrt(r);
        let a = (v3(1.0) + s) / (v3(1.0) - s); let n = a + g * ((v3(1.0) - r) / (v3(1.0) + r) - a); let k = sqrt(max((r * sqr3(n + v3(1.0)) - sqr3(n - v3(1.0))) / (v3(1.0) - r), v3(0.0)));
        let d = (*c).film_thickness; let m = (*c).film_ior;
        f = Fres(vec3<f32>(iridescence(0u, d, m, n.x, k.x, g.x, cos_hi, true).x, iridescence(1u, d, m, n.y, k.y, g.y, cos_hi, true).x, iridescence(2u, d, m, n.z, k.z, g.z, cos_hi, true).x), v3(0.0), 0.0);
      } else { f = Fres(f82_eval(cos_hi, (*c).c0, (*c).c1), v3(0.0), 0.0); }
    }
    default: { f = Fres(v3(1.0), v3(1.0), 0.0); if (trans) { let p = fresnel_polar(cos_hi, (*c).ior); f.cos_t = p.cos_t; if (fresnel_avg(p) == 1.0) { f.t = v3(0.0); } } }
  }
  if (!refl) { f.r = v3(0.0); } if (!trans) { f.t = v3(0.0); }
  return f;
}
fn closure_rough(c: ptr<function, Closure>) -> f32 { return sqrt(sqrt((*c).alpha_x * (*c).alpha_y)); }
fn ior_z(ior: f32) -> f32 { return sqrt(abs((ior - 1.0) / (ior + 1.0))); }
fn preserve_energy(c: ptr<function, Closure>, wi: vec3<f32>, fss: vec3<f32>) {
  let mu = dot(wi, (*c).normal); let rough = closure_rough(c); var e: f32; var avg: f32;
  if ((*c).kind == K_GGX_GLASS) {
    let inv = (*c).ior < 1.0; let z = ior_z((*c).ior);
    e = table3(rough, mu, z, select(T_GLASS_E, T_INV_E, inv)); avg = table2(rough, z, select(T_GLASS_EAVG, T_INV_EAVG, inv), 16u, 16u);
  } else { e = table2(rough, mu, T_GGX_E, 32u, 32u); avg = table1(rough, T_GGX_EAVG, 32u); }
  let missing = (1.0 - e) / e; (*c).energy_scale = 1.0 + missing;
  if (!eq3(fss, v3(1.0))) {
    let fms = fss * avg / (v3(1.0) - fss * (1.0 - avg)); let dark = (v3(1.0) + fms * missing) / (*c).energy_scale;
    (*c).weight *= dark; (*c).sample_weight *= avg3(dark);
  }
}
fn microfacet_albedo(c: ptr<function, Closure>, wi: vec3<f32>, reflection: bool, transmission: bool) -> vec3<f32> {
  let mu = dot(wi, (*c).normal); let film = (*c).film_thickness > FILM_CUTOFF; let er = select(0.0, 1.0, reflection); let et = select(0.0, 1.0, transmission); let fr = (*c).fresnel;
  if (fr == 3u && !film) {
    var s: f32; if ((*c).param < 0.0) { s = table3(closure_rough(c), mu, ior_z((*c).ior), T_IOR_S); } else { s = table3(closure_rough(c), mu, 1.0 / (0.2 * (*c).param + 1.0), T_SCHLICK_S); }
    let f = lerp3((*c).c0, (*c).c1, s); return f * (*c).c2 * er + (v3(1.0) - f) * (*c).c3 * et;
  }
  if (fr == 4u && !film) { return lerp3((*c).c0, v3(1.0), table3(closure_rough(c), mu, 0.5, T_SCHLICK_S)) * er; }
  if (fr == 1u && (*c).ior > 1.0) {
    let f = lerp1(f0_of_ior((*c).ior), 1.0, table3(closure_rough(c), mu, ior_z((*c).ior), T_IOR_S)); return v3(f * er + select(0.0, (1.0 - f) * et, is_glass((*c).kind)));
  }
  if ((*c).kind == K_THIN_GLASS) { return v3(et); }
  let f = microfacet_fresnel(c, mu); return f.r * er + f.t * et;
}

// Microfacet distribution and shadowing.
fn smith(ggx: bool, t: f32) -> f32 {
  if (ggx) { return 0.5 * (sqrt(1.0 + t) - 1.0); }
  if (t < 0.39) { return 0.0; } let a = 1.0 / sqrt(t); return ((0.396 * a - 1.259) * a + 1.0) / ((2.181 * a + 3.535) * a);
}
fn smith_iso(ggx: bool, a2: f32, c: f32) -> f32 { return smith(ggx, a2 * max(1.0 / (c * c) - 1.0, 0.0)); }
fn smith_aniso(ggx: bool, ax: f32, ay: f32, v: vec3<f32>) -> f32 { return smith(ggx, (sqr(ax * v.x) + sqr(ay * v.y)) / (v.z * v.z)); }
fn dist_iso(ggx: bool, a2: f32, c: f32) -> f32 {
  let c2 = min(c * c, 1.0); let s2 = 1.0 - c2;
  if (ggx) { return a2 / (PI * sqr(s2 + a2 * c2)); } return 1.0 / (exp(s2 / (c2 * a2)) * PI * a2 * c2 * c2);
}
fn dist_aniso(ggx: bool, ax: f32, ay: f32, h0: vec3<f32>) -> f32 {
  let h = h0 / vec3<f32>(ax, ay, 1.0); let c2 = h.z * h.z; let a2 = ax * ay;
  if (ggx) { return INV_PI / (a2 * sqr(dot(h, h))); } return exp(-(h.x * h.x + h.y * h.y) / c2) / (PI * a2 * c2 * c2);
}
fn is_mirror(c: ptr<function, Closure>) -> bool { return (*c).alpha_x * (*c).alpha_y <= 2e-10; }
fn is_ggx(k: u32) -> bool { return k <= K_GGX_GLASS || k == K_THIN_GLASS; }
const NO_EVAL: BsdfEval = BsdfEval(vec3<f32>(0.0, 0.0, 0.0), 0.0);
fn microfacet_eval(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>) -> BsdfEval {
  let n = (*c).normal; let ci = dot(n, wi); let co = dot(n, wo); let refl = !is_refraction((*c).kind); let trans = is_glass((*c).kind) || !refl; let through = co < 0.0;
  if (ci <= 0.0 || is_mirror(c) || (through && !trans) || (!through && !refl)) { return NO_EVAL; }
  var h = wi + wo; if (through) { h = -((*c).ior * wo + wi); } let inv = safe_div(1.0, sqrt(dot(h, h))); h *= inv;
  let hi = dot(h, wi); let f = microfacet_fresnel(c, hi); if (is_zero3(f.r) && is_zero3(f.t)) { return NO_EVAL; }
  let nh = dot(n, h); let ax = (*c).alpha_x; let ay = (*c).alpha_y; let ggx = is_ggx((*c).kind); var d: f32; var li: f32; var lo: f32;
  if (ax == ay || through) { let a2 = ax * ay; d = dist_iso(ggx, a2, nh); li = smith_iso(ggx, a2, ci); lo = smith_iso(ggx, a2, co); }
  else {
    let b = frame_tangent(n, (*c).tangent);
    d = dist_aniso(ggx, ax, ay, vec3<f32>(dot(b.x, h), dot(b.y, h), nh)); li = smith_aniso(ggx, ax, ay, vec3<f32>(dot(b.x, wi), dot(b.y, wi), ci)); lo = smith_aniso(ggx, ax, ay, vec3<f32>(dot(b.x, wo), dot(b.y, wo), co));
  }
  var scale = d / ci * 0.25; if (through) { scale = d / ci * sqr((*c).ior * inv) * abs(hi * dot(h, wo)); }
  let pr = avg3(f.r) / avg3(f.r + f.t); let es = select(1.0, (*c).energy_scale, ggx);
  return BsdfEval(select(f.r, f.t, through) * (es * scale / (1.0 + lo + li)), scale * select(pr, 1.0 - pr, through) / (1.0 + li));
}
// Heitz, "Sampling the GGX Distribution of Visible Normals", JCGT 2018.
fn sample_vndf_ggx(wi: vec3<f32>, ax: f32, ay: f32, r: vec2<f32>) -> vec3<f32> {
  let w = unit(vec3<f32>(ax * wi.x, ay * wi.y, wi.z)); let l = w.x * w.x + w.y * w.y; var t1 = vec3<f32>(1.0, 0.0, 0.0); var t2 = vec3<f32>(0.0, 1.0, 0.0);
  if (l > 1e-7) { t1 = vec3<f32>(-w.y, w.x, 0.0) / sqrt(l); t2 = cross(w, t1); }
  var t = sample_disk(r); t.y = lerp1(safe_sqrt(1.0 - t.x * t.x), t.y, 0.5 * (1.0 + w.z));
  let h = t.x * t1 + t.y * t2 + safe_sqrt(1.0 - dot(t, t)) * w; return unit(vec3<f32>(ax * h.x, ay * h.y, max(0.0, h.z)));
}
// Fast error functions of Cycles' util/math_fast.h (from OpenImageIO, Apache-2.0).
fn erf1(x: f32) -> f32 {
  let a = abs(x); if (a >= 12.3) { return sign1(x); }
  let r = ((((((0.0000430638 * a + 0.0002765672) * a + 0.0001520143) * a + 0.0092705272) * a + 0.0422820123) * a + 0.0705230784) * a) + 1.0;
  let r2 = r * r; let r4 = r2 * r2; let r8 = r4 * r4; return sign1(x) * (1.0 - 1.0 / (r8 * r8));
}
fn inv_erf(x: f32) -> f32 {
  let a = min(abs(x), 0.99999994); var w = -log((1.0 - a) * (1.0 + a)); var p: f32;
  if (w < 5.0) {
    w -= 2.5; p = 2.81022636e-08; p = p * w + 3.43273939e-07; p = p * w - 3.5233877e-06; p = p * w - 4.39150654e-06; p = p * w + 0.00021858087; p = p * w - 0.00125372503; p = p * w - 0.00417768164; p = p * w + 0.246640727; p = p * w + 1.50140941;
  } else {
    w = sqrt(w) - 3.0; p = -0.000200214257; p = p * w + 0.000100950558; p = p * w + 0.00134934322; p = p * w - 0.00367342844; p = p * w + 0.00573950773; p = p * w - 0.0076224613; p = p * w + 0.00943887047; p = p * w + 1.00167406; p = p * w + 2.83297682;
  }
  return p * x;
}
// Heitz and d'Eon, EGSR 2014, with Jakob's improved root finding.
fn sample_vndf_beckmann(wi: vec3<f32>, ax: f32, ay: f32, r: vec2<f32>) -> vec3<f32> {
  let w = unit(vec3<f32>(ax * wi.x, ay * wi.y, wi.z)); var s: vec2<f32>; var cp = 1.0; var sp = 0.0;
  if (w.z >= 0.99999) { let q = sqrt(-log(max(r.x, 1e-38))); let p = TAU * r.y; s = vec2<f32>(q * cos(p), q * sin(p)); }
  else {
    let st = sin_of_cos(w.z); let tt = st / w.z; let ct = 1.0 / tt; let ea = erf1(ct); let e2 = exp(-ct * ct); cp = w.x / st; sp = w.y / st;
    let k = tt * 0.56418958354; let ya = r.x * (1.0 + ea + k * (1.0 - ea * ea)); let ye = r.x * (1.0 + ea + k * e2);
    var b = ya - 1.0; if (k > 0.0) { b = (0.5 - sqrt(k * (k - ya + 1.0) + 0.25)) / k; }
    var ie = inv_erf(b); var lo = vec2<f32>(-1.0, -ye); var hi = ea; var cur = vec2<f32>(b, 1.0 + b + k * exp(-ie * ie) - ye);
    for (var i = 0; i < 3; i++) {
      if (abs(cur.y) <= 1e-6) { break; }
      if (sign1(lo.y) == sign1(cur.y)) { lo = cur; } else { hi = cur.x; }
      let nx = cur.x - cur.y / (1.0 - ie * tt); cur.x = select(0.5 * (lo.x + hi), nx, nx >= lo.x && nx <= hi); ie = inv_erf(cur.x); cur.y = 1.0 + cur.x + k * exp(-ie * ie) - ye;
    }
    s = vec2<f32>(ie, inv_erf(2.0 * r.y - 1.0));
  }
  return unit(vec3<f32>(-(cp * s.x - sp * s.y) * ax, -(sp * s.x + cp * s.y) * ay, 1.0));
}
fn no_sample() -> BsdfSample { return BsdfSample(v3(0.0), 0u, v3(0.0), 0.0, vec2<f32>(1.0), 1.0, 0u); }
fn microfacet_sample(c: ptr<function, Closure>, ng: vec3<f32>, wi: vec3<f32>, r: vec3<f32>) -> BsdfSample {
  let n = (*c).normal; let ci = dot(n, wi); if (ci <= 0.0) { return no_sample(); }
  let ax = (*c).alpha_x; let ay = (*c).alpha_y; var mirror_like = is_mirror(c); let ggx = is_ggx((*c).kind); let inv = safe_div(1.0, (*c).ior);
  var h = n; var lh = vec3<f32>(0.0, 0.0, 1.0); var li = vec3<f32>(0.0, 0.0, 1.0);
  if (!mirror_like) {
    var b: Frame; if (ax == ay) { b = frame(n); } else { b = frame_tangent(n, (*c).tangent); }
    li = vec3<f32>(dot(b.x, wi), dot(b.y, wi), ci); if (ggx) { lh = sample_vndf_ggx(li, ax, ay, r.xy); } else { lh = sample_vndf_beckmann(li, ax, ay, r.xy); }
    h = to_world3(lh, b.x, b.y, n);
  }
  let hi = dot(h, wi); let f = microfacet_fresnel(c, hi); if (is_zero3(f.r) && is_zero3(f.t)) { return no_sample(); }
  let pr = avg3(f.r) / avg3(f.r + f.t); let through = r.z >= pr;
  var wo = 2.0 * hi * h - wi; if (through) { wo = refract_cos(wi, h, f.cos_t, inv); }
  let co = dot(n, wo); if ((dot(ng, wo) < 0.0) != through || (co < 0.0) != through) { return no_sample(); }
  var pdf = select(pr, 1.0 - pr, through); var value = select(f.r, f.t, through); if (through) { mirror_like = mirror_like || abs((*c).ior - 1.0) < 1e-4; }
  if (mirror_like) { pdf *= 1e6; value *= 1e6; }
  else {
    var d: f32; var lo: f32; var ll: f32;
    if (ax == ay || through) { let a2 = ax * ay; d = dist_iso(ggx, a2, lh.z); lo = smith_iso(ggx, a2, co); ll = smith_iso(ggx, a2, ci); }
    else { d = dist_aniso(ggx, ax, ay, lh); lo = smith_aniso(ggx, ax, ay, 2.0 * hi * lh - li); ll = smith_aniso(ggx, ax, ay, li); }
    var scale = d / ci * 0.25; if (through) { scale = d / ci * abs(hi * f.cos_t) / sqr(f.cos_t + hi * inv); }
    pdf *= scale / (1.0 + ll); value *= scale / (1.0 + ll + lo);
  }
  if (ggx) { value *= (*c).energy_scale; }
  return BsdfSample(wo, select(2u, 1u, through) | select(8u, 16u, mirror_like), value, pdf, vec2<f32>(ax, ay), select(1.0, (*c).ior, through), 0u);
}

// Oren-Nayar after Fujii with OpenPBR's energy compensation: alpha_x and alpha_y hold a and b, c0 the multiple scattering term.
fn oren_g(c: f32) -> f32 {
  if (c < 1e-6) { return PI * 0.5 - 2.0 / 3.0 - c; }
  let s = sin_of_cos(c); let t = acos(clamp(c, -1.0, 1.0)); return s * (t - 2.0 / 3.0 - s * c) + 2.0 / 3.0 * (s / c) * (1.0 - s * s * s);
}
fn oren_setup(c: ptr<function, Closure>, color: vec3<f32>, nv: f32, roughness: f32) {
  let sigma = saturate(roughness); let a = 1.0 / (PI + sigma * (PI * 0.5 - 2.0 / 3.0)); let b = sigma * a; let rho = saturate(color);
  let avg = a * PI + ((TAU - 5.6) / 3.0) * b; let ems = INV_PI * rho * rho * (avg / (1.0 - avg)) / (v3(1.0) - rho * (1.0 - avg));
  (*c).alpha_x = a; (*c).alpha_y = b; (*c).param = roughness; (*c).c0 = ems * (1.0 - (a * PI + b * oren_g(max(nv, 0.0))));
}
fn oren_eval(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>) -> BsdfEval {
  let n = (*c).normal; let nl = dot(n, wo); if (nl <= 0.0) { return NO_EVAL; } let b = (*c).alpha_y;
  if (b <= 0.0) { return BsdfEval(v3(nl * INV_PI), nl * INV_PI); }
  let nv = max(dot(n, wi), 0.0); var t = dot(wo, wi) - nl * nv; if (t > 0.0) { t /= max(nl, nv) + 1.17549435e-38; }
  return BsdfEval(nl * (v3((*c).alpha_x + b * t) + (*c).c0 * (1.0 - ((*c).alpha_x * PI + b * oren_g(nl)))), nl * INV_PI);
}
// Sheen as a linearly transformed cosine, Zeltner et al. 2022: c0, c1 tangents, param and extra the transform.
fn sheen_eval(c: ptr<function, Closure>, wo: vec3<f32>) -> BsdfEval {
  let o = to_local3(wo, (*c).c0, (*c).c1, (*c).normal); let a = (*c).param; let l = sqr(a * o.x + (*c).extra * o.z) + sqr(a * o.y) + o.z * o.z;
  let v = INV_PI * max(o.z, 0.0) * sqr(a / l); return BsdfEval(v3(v), v);
}
// 0 when the pair of directions has no value.
fn velvet_value(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>) -> f32 {
  let n = (*c).normal; let ci = dot(n, wi); let co = dot(n, wo); if (!(ci > 0.0 && co > 0.0)) { return 0.0; }
  let h = unit(wi + wo); let nh = dot(n, h); let hi = abs(dot(wi, h)); if (!(abs(nh) < 1.0 - 1e-5 && hi > 1e-5)) { return 0.0; }
  let q = max(nh / hi, 1e-5); let s2 = 1.0 - nh * nh; let k = (*c).param;
  return 0.25 * (exp(-(nh * nh) / s2 * k) * k * INV_PI / (s2 * s2) * min(1.0, min(2.0 * abs(q * ci), 2.0 * abs(q * co)))) / ci;
}
fn toon_level(size: f32, smooth_: f32, a: f32) -> f32 { if (a < size) { return 1.0; } if (a < size + smooth_ && smooth_ != 0.0) { return 1.0 - (a - size) / smooth_; } return 0.0; }
fn toon_eval(c: ptr<function, Closure>, cosine: f32) -> BsdfEval {
  let a = acos(clamp(cosine, 0.0, 1.0)); let sa = min((*c).param + (*c).extra, PI * 0.5); if (a >= sa) { return NO_EVAL; }
  let pdf = 1.0 / (TAU * one_minus_cos(sa)); return BsdfEval(v3(pdf * toon_level((*c).param, (*c).extra, a)), pdf);
}
fn toon_dir(c: ptr<function, Closure>, axis: vec3<f32>, r: vec2<f32>) -> vec3<f32> {
  let m = one_minus_cos(min((*c).param + (*c).extra, PI * 0.5)); let d = sample_disk(r); let r2 = dot(d, d); let k = safe_sqrt(m * (2.0 - r2 * m)); let f = frame(axis);
  return unit(k * d.x * f.x + k * d.y * f.y + (1.0 - r2 * m) * axis);
}
fn as_exponent(r: f32) -> f32 { return 2.0 / (r * r) - 2.0; }
fn shirley_eval(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>) -> BsdfEval {
  let n = (*c).normal; let ni0 = dot(n, wi); let no0 = dot(n, wo); if (max((*c).alpha_x, (*c).alpha_y) <= 1e-4 || ni0 < 0.0 || no0 < 0.0) { return NO_EVAL; }
  let ni = max(ni0, 1e-6); let no = max(no0, 1e-6); let h = unit(wi + wo); let hi = max(abs(dot(h, wi)), 1e-6); let hn = max(dot(h, n), 1e-6);
  let pump = 1.0 / max(1e-6, hi * max(ni, no)); let nx = as_exponent((*c).alpha_x); let ny = as_exponent((*c).alpha_y); var lobe: f32; var norm: f32;
  if (nx == ny) { lobe = pow(hn, nx); norm = (nx + 1.0) / (8.0 * PI); }
  else { let b = frame_tangent(n, (*c).tangent); lobe = 1.0; if (hn < 1.0) { lobe = pow(hn, (nx * sqr(dot(h, b.x)) + ny * sqr(dot(h, b.y))) / (1.0 - hn * hn)); } norm = sqrt((nx + 1.0) * (ny + 1.0)) / (8.0 * PI); }
  return BsdfEval(v3(no * norm * lobe * pump), norm * lobe / hi);
}
fn shirley_half(c: ptr<function, Closure>, r0: vec2<f32>) -> vec3<f32> {
  let n = (*c).normal; let nx = as_exponent((*c).alpha_x); let ny = as_exponent((*c).alpha_y); var phi: f32; var ct: f32; var b: Frame;
  if (nx == ny) { b = frame(n); phi = TAU * r0.x; ct = safe_pow(r0.y, 1.0 / (nx + 1.0)); }
  else {
    b = frame_tangent(n, (*c).tangent); let q = min(floor(r0.x * 4.0), 3.0); var x = r0.x * 4.0 - q; if (q == 1.0 || q == 3.0) { x = 1.0 - x; }
    phi = atan(sqrt((nx + 1.0) / (ny + 1.0)) * tan(PI * 0.5 * x)); ct = safe_pow(r0.y, 1.0 / (nx * sqr(cos(phi)) + ny * sqr(sin(phi)) + 1.0));
    if (q == 1.0) { phi = PI - phi; } else if (q == 2.0) { phi = PI + phi; } else if (q == 3.0) { phi = TAU - phi; }
  }
  let s = sin_of_cos(ct); return to_world3(vec3<f32>(s * cos(phi), s * sin(phi), ct), b.x, b.y, n);
}
// Simple hair, both lobes.
struct HairAngles { a: f32, b: f32, theta_r: f32, y: vec3<f32> }
fn hair_angles(c: ptr<function, Closure>, wi: vec3<f32>) -> HairAngles {
  let t = (*c).tangent; let iz = dot(t, wi); let tr = PI * 0.5 - acos(clamp(iz, -1.0, 1.0)); let inv = 1.0 / (*c).alpha_x;
  return HairAngles(atan(((PI * 0.5 + tr) * 0.5 - (*c).param) * inv), atan(((-PI * 0.5 + tr) * 0.5 - (*c).param) * inv), tr, unit(wi - t * iz));
}
fn hair_eval(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>) -> BsdfEval {
  let trans = (*c).kind == K_HAIR_T; if ((dot((*c).normal, wo) < 0.0) != trans) { return NO_EVAL; }
  let g = hair_angles(c, wi); let t = (*c).tangent; let oz = dot(t, wo); let oy = unit(wo - t * oz); let ti = PI * 0.5 - acos(clamp(oz, -1.0, 1.0)); let cp = dot(oy, g.y);
  if (PI * 0.5 - abs(ti) < 0.001 || (!trans && cp < 0.0)) { return NO_EVAL; }
  let r1 = (*c).alpha_x; let r2 = (*c).alpha_y; let d = (ti + g.theta_r) * 0.5 - (*c).param; let theta = r1 / (2.0 * (d * d + r1 * r1) * (g.a - g.b) * cos(ti)); let ph = acos(clamp(cp, -1.0, 1.0)); var p: f32;
  if (trans) { let q = PI - abs(ph); p = r2 / (2.0 * atan(PI * 0.5 / r2) * (q * q + r2 * r2)); } else { p = cos(min(ph / r2, PI) * 0.5) * 0.25 / r2; }
  return BsdfEval(v3(p * theta), p * theta);
}
fn hair_sample(c: ptr<function, Closure>, wi: vec3<f32>, r: vec2<f32>) -> BsdfSample {
  let trans = (*c).kind == K_HAIR_T; let g = hair_angles(c, wi); let tg = (*c).tangent; let r1 = (*c).alpha_x; let r2 = (*c).alpha_y; let x = cross(g.y, tg);
  let t = r1 * tan(r.x * (g.a - g.b) + g.b); let ti = 2.0 * (t + (*c).param) - g.theta_r; let ct = cos(ti); let theta = r1 / (2.0 * (t * t + r1 * r1) * (g.a - g.b) * ct); var phi: f32; var p: f32;
  if (trans) { let ctt = 2.0 * atan(PI * 0.5 / r2); let q = r2 * tan(ctt * (r.y - 0.5)); phi = q + PI; p = r2 / (ctt * (q * q + r2 * r2)); }
  else { phi = 2.0 * asin(clamp(1.0 - 2.0 * r.y, -1.0, 1.0)) * r2; p = cos(phi * 0.5) * 0.25 / r2; }
  var pdf = abs(p * theta); if (PI * 0.5 - abs(ti) < 0.001) { pdf = 0.0; }
  return BsdfSample(cos(phi) * ct * g.y - sin(phi) * ct * x + sin(ti) * tg, select(2u, 1u, trans) | 8u, v3(pdf), pdf, vec2<f32>(r1, r2), 1.0, 0u);
}

// Principled hair, Chiang et al. 2016 (after pbrt): c0 absorption, alpha_x v, alpha_y s, energy_scale v of the first bounce, param tilt, extra h.
fn wrap_angle(a: f32) -> f32 { return (a + PI) - TAU * floor((a + PI) / TAU) - PI; }
fn logistic_cdf(x: f32, s: f32) -> f32 { let a = -x / s; if (a > 88.0) { return 0.0; } return 1.0 / (1.0 + exp(a)); }
fn trimmed_logistic(x: f32, s: f32) -> f32 { let v = exp(-abs(x) / s); return safe_div(v / (s * sqr(1.0 + v)), 1.0 - 2.0 * logistic_cdf(-PI, s)); }
fn bessel_i0(x0: f32) -> f32 {
  let x = x0 * x0; var v = 1.0 + 0.25 * x; var p = x * x; var f = 1.0; var q = 16.0;
  for (var i = 2; i < 10; i++) { f *= f32(i * i); v += p / (q * f); p *= x; q *= 4.0; } return v;
}
fn longitudinal(si: f32, ci: f32, so: f32, co: f32, v: f32) -> f32 {
  let iv = 1.0 / v; let ca = ci * co * iv; let sa = si * so * iv;
  if (v <= 0.1) { var l: f32; if (ca > 12.0) { l = ca + 0.5 * (1.0 / (8.0 * ca) - 1.8378770664093454 - log(ca)); } else { l = log(bessel_i0(ca)); } return exp(l - sa - iv + 0.6931 + log(0.5 * iv)); }
  return exp(-sa) * bessel_i0(ca) / (sinh(iv) * 2.0 * v);
}
struct Chiang { x: vec3<f32>, z: vec3<f32>, so: f32, co: f32, phi_o: f32, go: f32, gt: f32, a0: vec3<f32>, a1: vec3<f32>, a2: vec3<f32>, a3: vec3<f32>, e: vec4<f32>, sines: vec4<f32>, cosines: vec4<f32> }
fn chiang_setup(c: ptr<function, Closure>, wi: vec3<f32>) -> Chiang {
  let x = (*c).tangent; let y = (*c).normal; let z = safe_normalize(cross(x, y)); let o = to_local3(wi, x, y, z); let so = o.x; let co = sin_of_cos(so); let eta = (*c).ior; let h = (*c).extra;
  let sgt = h * co / sqrt(eta * eta - so * so); let t = exp(-(*c).c0 * (2.0 * sin_of_cos(sgt) / sin_of_cos(so / eta))); let f = fresnel_cos(co * sin_of_cos(h), eta);
  let a1 = sqr(1.0 - f) * t; let a2 = a1 * t * f; let a3 = a2 * safe_div3(t * f, v3(1.0) - t * f); var e = vec4<f32>(f, lum(a1), lum(a2), lum(a3)); e *= safe_div(1.0, e.x + e.y + e.z + e.w);
  let s1 = sin((*c).param); let c1 = sin_of_cos(s1); let s2 = 2.0 * s1 * c1; let c2 = c1 * c1 - s1 * s1; let s4 = 2.0 * s2 * c2; let c4 = c2 * c2 - s2 * s2;
  return Chiang(x, z, so, co, atan2(o.z, o.y), asin(clamp(h, -1.0, 1.0)), asin(clamp(sgt, -1.0, 1.0)), v3(f), a1, a2, a3, e,
    vec4<f32>(so * c2 - co * s2, so * c1 + co * s1, so * c4 + co * s4, so), vec4<f32>(abs(co * c2 + so * s2), abs(co * c1 - so * s1), abs(co * c4 - so * s4), co));
}
fn delta_phi(p: f32, go: f32, gt: f32) -> f32 { return 2.0 * p * gt - 2.0 * go + p * PI; }
fn chiang_sum(c: ptr<function, Closure>, k: Chiang, si: f32, ci: f32, phi: f32) -> BsdfEval {
  let v = (*c).alpha_x; let s = (*c).alpha_y;
  let m0 = longitudinal(si, ci, k.sines.x, k.cosines.x, (*c).energy_scale) * trimmed_logistic(wrap_angle(phi - delta_phi(0.0, k.go, k.gt)), s);
  let m1 = longitudinal(si, ci, k.sines.y, k.cosines.y, 0.25 * v) * trimmed_logistic(wrap_angle(phi - delta_phi(1.0, k.go, k.gt)), s);
  let m2 = longitudinal(si, ci, k.sines.z, k.cosines.z, 4.0 * v) * trimmed_logistic(wrap_angle(phi - delta_phi(2.0, k.go, k.gt)), s);
  let m3 = longitudinal(si, ci, k.so, k.co, 4.0 * v) / TAU;
  return BsdfEval(k.a0 * m0 + k.a1 * m1 + k.a2 * m2 + k.a3 * m3, dot(k.e, vec4<f32>(m0, m1, m2, m3)));
}
fn chiang_eval(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>) -> BsdfEval {
  let k = chiang_setup(c, wi); let i = to_local3(wo, k.x, (*c).normal, k.z); return chiang_sum(c, k, i.x, sin_of_cos(i.x), atan2(i.z, i.y) - k.phi_o);
}
fn chiang_sample(c: ptr<function, Closure>, wi: vec3<f32>, r: vec3<f32>) -> BsdfSample {
  let k = chiang_setup(c, wi); var p = 0u; var z = r.z; var e = k.e.x; var v = (*c).alpha_x; var st = k.sines.x; var ct = k.cosines.x;
  if (z >= e) { z -= e; p = 1u; e = k.e.y; v *= 0.25; st = k.sines.y; ct = k.cosines.y; if (z >= e) { z -= e; p = 2u; e = k.e.z; v *= 16.0; st = k.sines.z; ct = k.cosines.z; if (z >= e) { z -= e; p = 3u; e = k.e.w; st = k.so; ct = k.co; } } }
  z = clamp(safe_div(z, e), 1e-5, 1.0); let f = 1.0 + v * log(z + (1.0 - z) * exp(-2.0 / v)); let si = -f * st + sin_of_cos(f) * cos(TAU * r.y) * ct; let ci = sin_of_cos(si); var phi = TAU * r.x;
  if (p < 3u) { let q = logistic_cdf(-PI, (*c).alpha_y); phi = delta_phi(f32(p), k.go, k.gt) + clamp(-(*c).alpha_y * log(1.0 / (r.x * (1.0 - 2.0 * q) + q) - 1.0), -PI, PI); }
  let q = chiang_sum(c, k, si, ci, phi); let pi_ = k.phi_o + phi;
  return BsdfSample(si * k.x + ci * cos(pi_) * (*c).normal + ci * sin(pi_) * k.z, 8u | select(1u, 2u, p == 0u), q.value, q.pdf, vec2<f32>((*c).energy_scale), 1.0, 0u);
}
fn hair_roughness_scale(x: f32) -> f32 { return (((((0.245 * x) + 5.574) * x - 10.73) * x + 2.532) * x - 0.215) * x + 5.969; }

// Keeps light from leaking through faces under bump maps; Conty Estevez et al., "A Microfacet-Based Shadowing Function to Solve the Bump Terminator Problem".
fn bump_shadow(c: ptr<function, Closure>, flags: u32, n: vec3<f32>, wo: vec3<f32>, evaluating: bool) -> f32 {
  let m = (*c).normal; if (eq3(m, n) || (flags & F_CURVE) != 0u) { return 1.0; }
  let ni = dot(n, wo); let nn = dot(n, m); let diffuse = (*c).kind < K_GGX && (*c).kind != K_VELVET; if (ni * nn * dot(m, wo) < 0.0 && (evaluating || diffuse)) { return 0.0; }
  if (!diffuse || (flags & F_BUMP) == 0u) { return 1.0; }
  let ci = abs(ni); let cd = abs(nn); if (cd >= 1.0 || ci >= 1.0) { return 1.0; } if (ci < 1e-6) { return 0.0; }
  return 1.0 / (1.0 + smith_iso(true, saturate(0.125 * (1.0 / (cd * cd) - 1.0)), ci));
}

// Principled hair, Huang et al. 2022, "A Microfacet-based Hair Scattering Model": c0 absorption, c1 strengths of R, TT and TRT, c2 z axis, c3 the
// viewer in the strand's frame (normal, tangent, c2), alpha_x roughness, alpha_y aspect, param tilt, extra h, film_thickness radius, film_ior pixel cover.
fn lcg(s: ptr<function, u32>) -> f32 { *s = 1103515245u * *s + 12345u; return f32(*s) * (1.0 / 4294967295.0); }
fn cos_th(w: vec3<f32>) -> f32 { return safe_sqrt(w.x * w.x + w.z * w.z); }
fn to_phi(g: f32, b: f32) -> f32 { if (b == 1.0) { return g; } return atan2(b * sin(g), cos(g)); }
fn phi_to_h(p: f32, b: f32, wi: vec3<f32>) -> f32 { if (b == 1.0) { return -sin(p); } let g = atan2(sin(p), b * cos(p)); let c = cos_th(wi); return -(wi.z / c) * sin(g) + b * (wi.x / c) * cos(g); }
fn h_to_gamma(h: f32, b: f32, wi: vec3<f32>) -> f32 { if (b == 1.0) { return -asin(h); } return atan2(wi.z, -b * wi.x) - acos(-h); }
fn dgamma_dh(wi: vec3<f32>, g: f32, b: f32) -> f32 { if (b == 1.0) { return safe_div(1.0, cos(g)); } let c = cos_th(wi); return safe_div(1.0, wi.z / c * cos(g) + b * (wi.x / c) * sin(g)); }
fn hair_dir(theta: f32, g: f32, b: f32) -> vec3<f32> {
  var sp = sin(g); var cp = cos(g); if (b != 1.0 && abs(cp) >= 1e-6) { let t = b * (sp / cp); cp = sign1(cp) / sqrt(t * t + 1.0); sp = cp * t; }
  let ct = cos(theta); return vec3<f32>(sp * ct, sin(theta), cp * ct);
}
fn arc(b: f32, g: f32) -> f32 { return sqrt(1.0 - (1.0 - b * b) * sqr(sin(g))); }
fn chord(a: f32, c: f32, b: f32) -> f32 { let d = vec2<f32>(sin(a) - sin(c), b * (cos(a) - cos(c))); return sqrt(dot(d, d)); }
fn huang_scale(mu: f32, rough: f32, ior: f32) -> f32 { return 1.0 / table3(rough, mu, ior_z(ior), select(T_GLASS_E, T_INV_E, ior < 1.0)); }
fn sample_wh(rough: f32, wi: vec3<f32>, wm: vec3<f32>, r: vec2<f32>) -> vec3<f32> { let f = frame(wm); let h = sample_vndf_ggx(to_local3(wi, f.x, f.y, wm), rough, rough, r); return to_world3(h, f.x, f.y, wm); }
fn sees(v: vec3<f32>, m: vec3<f32>, h: vec3<f32>) -> bool { return dot(v, h) > 0.0 && dot(v, m) > 0.0; }
fn smith_out(a2: f32, ci: f32, co: f32) -> f32 { let l = smith_iso(true, a2, ci); return (1.0 + l) / (1.0 + l + smith_iso(true, a2, co)); }
fn smith_both(a2: f32, ci: f32, co: f32) -> f32 { return 1.0 / (1.0 + smith_iso(true, a2, ci) + smith_iso(true, a2, co)); }
fn huang_r(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>, h0: f32, h1: f32) -> f32 {
  if ((*c).c1.x <= 0.0) { return 0.0; }
  let b = (*c).alpha_y; let wh = unit(wi + wo); let rough = (*c).alpha_x; let r2 = rough * rough; let n = 2u * u32(ceil((h1 - h0) / (rough * 0.7) * 0.5)); let res = (h1 - h0) / f32(n); var sum = 0.0;
  for (var i = 0u; i <= n; i++) {
    let g = h_to_gamma(h0 + f32(i) * res, b, wi); let wm = hair_dir((*c).param, g, b); let flat_ = vec3<f32>(wm.x, 0.0, wm.z);
    if (sees(wi, flat_, wh) && sees(wo, flat_, wh)) {
      let w = select(f32(i % 2u + 1u), 0.5, i == 0u || i == n) * dgamma_dh(wi, g, b); let ci = dot(wm, wi);
      sum += w * dist_iso(true, r2, dot(wm, wh)) * smith_both(r2, ci, dot(wm, wo)) * arc(b, g) * huang_scale(ci, sqrt(rough), (*c).ior);
    }
  }
  return (*c).c1.x * 0.25 * fresnel_cos(dot(wi, wh), (*c).ior) * sum * (2.0 / 3.0 * res);
}
fn huang_beyond(t: f32, r: f32, a: vec3<f32>) -> vec3<f32> { let q = max(1.0 - r, 1e-5); return t * r * r * q * a * a * a / (v3(1.0) - a * (1.0 - q)); }
fn huang_residual(c: ptr<function, Closure>, wi: vec3<f32>, wo: vec3<f32>, h0: f32, h1: f32, rng: ptr<function, u32>) -> vec3<f32> {
  let tt = (*c).c1.y; let trt = (*c).c1.z; if (tt <= 0.0 && trt <= 0.0) { return v3(0.0); }
  let b = (*c).alpha_y; let mu = (*c).c0; let eta = (*c).ior; let inv = 1.0 / eta; let rough = (*c).alpha_x; let r2 = rough * rough; let sr = sqrt(rough); let tilt = (*c).param;
  let n = 2u * u32(ceil((h1 - h0) / (rough * 0.8) * 0.5)); let res = (h1 - h0) / f32(n); var s2 = v3(0.0); var s3 = v3(0.0); var s4 = v3(0.0);
  for (var i = 0u; i <= n; i++) {
    let gi = h_to_gamma(h0 + f32(i) * res, b, wi); let mi = hair_dir(tilt, gi, b); let mi_ = hair_dir(0.0, gi, b);
    let a1 = lcg(rng); let a2 = lcg(rng); let wh1 = sample_wh(rough, wi, mi, vec2<f32>(a1, a2)); let chi1 = dot(wi, wh1); if (!(chi1 > 0.0)) { continue; }
    let cmi1 = dot(wi, mi); let f1 = fresnel_polar(chi1, eta); let t1 = 1.0 - fresnel_avg(f1); let e1 = huang_scale(cmi1, sr, eta);
    let wt = refract_cos(wi, wh1, f1.cos_t, inv); let pt = atan2(wt.x, wt.z); let gt = 2.0 * to_phi(pt, b) - gi; let mt = hair_dir(-tilt, gt, b); let mt_ = hair_dir(0.0, gt, b);
    let cmo1 = dot(-wt, mi); let cmi2 = dot(-wt, mt); let g1 = smith_out(r2, cmi1, cmo1);
    if (!sees(wi, mi, wh1) || !sees(-wt, mi, wh1) || !sees(wi, mi_, wh1) || !sees(-wt, mi_, wh1)) { continue; }
    let w = select(f32(i % 2u + 1u), 0.5, i == 0u || i == n) * dgamma_dh(wi, gi, b);
    var path: f32; if (b == 1.0) { path = 2.0 * cos(gi - pt); } else { path = -chord(gi, gt + PI, b); }
    let at = exp(mu / cos_th(wt) * path); let e2 = huang_scale(cmi2, sr, inv);
    if (tt > 0.0 && dot(wo, wt) >= inv - 1e-5) {
      var wh2 = -wt + inv * wo; let rn = 1.0 / sqrt(dot(wh2, wh2)); wh2 *= rn; let mh = dot(mt, wh2);
      if (mh >= 0.0) {
        let chi = dot(-wt, wh2); let cho = dot(-wo, wh2); let t2 = (1.0 - fresnel_cos(chi, inv)) * e2;
        let q = w * t1 * e1 * t2 * dist_iso(true, r2, mh) * g1 * smith_both(r2, cmi2, dot(-wo, mt)) * at / cmo1 * cmi1 * chi * cho * rn * rn;
        if (abs(q.x + q.y + q.z) < 1e30) { s2 += tt * q * arc(b, gt); }
      }
    }
    if (trt > 0.0) {
      let a3 = lcg(rng); let a4 = lcg(rng); let wh2 = sample_wh(rough, -wt, mt, vec2<f32>(a3, a4)); let chi2 = dot(-wt, wh2); if (!(chi2 > 0.0)) { continue; }
      let f2 = fresnel_cos(chi2, inv); let wtr = -mirror(wt, wh2); if (dot(-wtr, wo) < inv - 1e-5) { s4 += w * huang_beyond(t1, f2, at); continue; }
      if (!sees(-wt, mt, wh2) || !sees(-wtr, mt, wh2) || !sees(-wt, mt_, wh2) || !sees(-wtr, mt_, wh2)) { continue; }
      let ptr_ = atan2(wtr.x, wtr.z); let gr = gi - 2.0 * (to_phi(pt, b) - to_phi(ptr_, b)) + PI; let mr = hair_dir(-tilt, gr, b); let mr_ = hair_dir(0.0, gr, b);
      var wh3 = wtr + inv * wo; let rn = 1.0 / sqrt(dot(wh3, wh3)); wh3 *= rn; let mh = dot(mr, wh3);
      if (mh < 0.0 || !sees(wtr, mr, wh3) || !sees(-wo, mr, wh3) || !sees(wtr, mr_, wh3) || !sees(-wo, mr_, wh3)) { s4 += w * huang_beyond(t1, f2, at); continue; }
      let chi3 = dot(wh3, wtr); let cho3 = dot(wh3, -wo); let cmi3 = dot(mr, wtr); let t3 = (1.0 - fresnel_cos(chi3, inv)) * huang_scale(cmi3, sr, inv);
      if (b == 1.0) { path = -2.0 * abs(cos(ptr_ - gt)); } else { path = -chord(gr, gt, b); } let ar = exp(mu / cos_th(wtr) * path); let cmo2 = dot(mt, -wtr);
      let q = w * t1 * e1 * f2 * e2 * t3 * dist_iso(true, r2, mh) * g1 * smith_out(r2, cmi2, cmo2) * smith_both(r2, cmi3, dot(mr, -wo)) * at * ar / (cmo1 * cmo2) * cmi1 * cmi2 * chi3 * cho3 * rn * rn;
      if (abs(q.x + q.y + q.z) < 1e30) { s3 += trt * q * arc(b, gr); }
      s4 += w * huang_beyond(t1, f2, at);
    }
  }
  let m = longitudinal(wi.y, cos_th(wi), wo.y, cos_th(wo), 4.0 * rough);
  return ((s2 + s3) * inv * inv + s4 * m / TAU * (2.0 / PI)) * (2.0 / 3.0 * res);
}
fn huang_eval(c: ptr<function, Closure>, hit: ptr<function, Hit>, wo0: vec3<f32>) -> BsdfEval {
  let wi = (*c).c3; let wo = to_local3(wo0, (*c).normal, (*c).tangent, (*c).c2); let tt = tan((*c).param); let zero = BsdfEval(v3(0.0), 1.0);
  if (tt * wo.y / cos_th(wo) < -1.0) { return zero; } let k = max(-tt * wi.y / cos_th(wi), 0.0); if (!(k <= 1.0)) { return zero; } let span = acos(k);
  let r = (*c).film_thickness; let b = (*c).alpha_y; var p = 0.0; if (b != 1.0) { p = atan2(wi.x, wi.z); }
  var h0 = phi_to_h(p + span, b, wi); var h1 = phi_to_h(p - span, b, wi); var dh = 2.0; let px = (*c).film_ior;
  if (r > px) { let n0 = max(-r, (*c).extra - px); let n1 = min(r, (*c).extra + px); dh = (n1 - n0) / r; h0 = max(h0, n0); h1 = min(h1, n1); }
  h0 = max(h0 / r, -0.999); h1 = min(h1 / r, 0.999); if (!(h0 < h1)) { return zero; }
  var rng = hash2((*hit).seed, bitcast<u32>(wo0.x) ^ bitcast<u32>(wo0.y)); let area = cos_th(wi) * dh;
  return BsdfEval((v3(huang_r(c, wi, wo, h0, h1)) + huang_residual(c, wi, wo, h0, h1, &rng)) / area, 1.0);
}
fn huang_sample(c: ptr<function, Closure>, hit: ptr<function, Hit>, r: vec3<f32>) -> BsdfSample {
  let wi = (*c).c3; let b = (*c).alpha_y; let rough = (*c).alpha_x; let r2 = rough * rough; let sr = sqrt(rough); let eta = (*c).ior; let inv = 1.0 / eta; let tilt = (*c).param;
  var rng = hash2((*hit).seed, bitcast<u32>(r.x) ^ bitcast<u32>(r.y)); let a0 = lcg(&rng); let a1 = lcg(&rng); let a2 = lcg(&rng); let a3 = lcg(&rng); let a4 = lcg(&rng);
  let gi = h_to_gamma(select(r.y * 2.0 - 1.0, (*c).extra / (*c).film_thickness, (*c).film_thickness > (*c).film_ior), b, wi);
  let mi_ = hair_dir(0.0, gi, b); let mi = vec3<f32>(mi_.x * cos(tilt), sin(tilt), mi_.z * cos(tilt)); let cmi1 = dot(mi, wi); if (cmi1 < 0.0 || dot(mi_, wi) < 0.0) { return no_sample(); }
  let wh1 = sample_wh(rough, wi, mi, vec2<f32>(r.z, a0)); let wr = -mirror(wi, wh1); if (!sees(wi, mi_, wh1)) { return no_sample(); }
  let f1 = fresnel_polar(dot(wi, wh1), eta); let r1 = fresnel_avg(f1); let e1 = huang_scale(cmi1, sr, eta); var er = 0.0; if (sees(wr, mi_, wh1)) { er = (*c).c1.x * r1 * e1 * smith_out(r2, cmi1, dot(mi, wr)); }
  let wt = refract_cos(wi, wh1, f1.cos_t, inv); let pt = atan2(wt.x, wt.z); let gt = 2.0 * to_phi(pt, b) - gi; let mt = hair_dir(-tilt, gt, b); let mt_ = hair_dir(0.0, gt, b);
  let wh2 = sample_wh(rough, -wt, mt, vec2<f32>(a1, a2)); let wtr = -mirror(wt, wh2); var wtt = v3(0.0); var wtrt = v3(0.0); var wrest = v3(0.0); var ett = v3(0.0); var etrt = v3(0.0); var erest = v3(0.0); let cmi2 = dot(-wt, mt);
  if (cmi2 > 0.0 && sees(-wt, mi_, wh1) && sees(-wt, mt_, wh2)) {
    let mu = (*c).c0; var path: f32; if (b == 1.0) { path = 2.0 * cos(pt - gi); } else { path = -chord(gi, gt + PI, b); } let at = exp(mu / cos_th(wt) * path);
    let f2 = fresnel_polar(dot(-wt, wh2), inv); let rr2 = fresnel_avg(f2); let t1 = (1.0 - r1) * e1 * smith_out(r2, cmi1, dot(mi, -wt)); let t2 = 1.0 - rr2; let e2 = huang_scale(cmi2, sr, inv);
    wtt = refract_cos(-wt, wh2, f2.cos_t, eta); if (dot(mt, -wtt) > 0.0 && t2 > 0.0 && sees(-wtt, mt_, wh2)) { ett = (*c).c1.y * t1 * at * t2 * e2 * smith_out(r2, cmi2, dot(mt, -wtt)); }
    let pr = atan2(wtr.x, wtr.z); let gr = gi - 2.0 * (to_phi(pt, b) - to_phi(pr, b)) + PI; let mr = hair_dir(-tilt, gr, b); let wh3 = sample_wh(rough, wtr, mr, vec2<f32>(a3, a4));
    let f3 = fresnel_polar(dot(wtr, wh3), inv); let rr3 = fresnel_avg(f3); wtrt = refract_cos(wtr, wh3, f3.cos_t, eta); let cmi3 = dot(mr, wtr);
    if (cmi3 > 0.0) {
      if (b == 1.0) { path = -2.0 * abs(cos(pr - gt)); } else { path = -chord(gt, gr, b); } let ar = exp(mu / cos_th(wtr) * path);
      let tr = t1 * rr2 * e2 * at * ar * huang_scale(cmi3, sr, inv) * smith_out(r2, cmi2, dot(mt, -wtr)); let t3 = 1.0 - rr3; let flat_ = vec3<f32>(mr.x, 0.0, mr.z);
      if (t3 > 0.0 && sees(wtr, flat_, wh3) && sees(-wtrt, flat_, wh3)) { etrt = (*c).c1.z * tr * t3 * smith_out(r2, cmi3, dot(mr, -wtrt)); }
      let z = max(lcg(&rng), 1e-5); let f = 1.0 + 4.0 * rough * log(z + (1.0 - z) * exp(-0.5 / rough)); let a5 = lcg(&rng); let a6 = lcg(&rng);
      let so = -f * wi.y + sin_of_cos(f) * cos(TAU * a5) * cos_th(wi); let co = sin_of_cos(so); wrest = vec3<f32>(sin(TAU * a6) * co, so, cos(TAU * a6) * co);
      let aa = sqrt(at * ar); let ta = max(0.5 * (t2 + t3), 1e-5); erest = tr * rr3 * (aa * ta / (v3(1.0) - aa * (1.0 - ta))) * smith_out(r2, cmi3, dot(mr, -mirror(wtr, wh3)));
    }
  }
  let tt = avg3(ett); let trt = avg3(etrt); let rest = avg3(erest); let total = er + tt + trt + rest; if (!(total > 0.0)) { return no_sample(); }
  let x = r.x * total; var o = wr; var v = v3(total);
  if (x >= er) { if (x < er + tt) { o = wtt; v = ett / tt * total; } else if (x < er + tt + trt) { o = wtrt; v = etrt / trt * total; } else { if (rest <= 0.0) { return no_sample(); } o = wrest; v = erest / rest * total; } }
  return BsdfSample(to_world3(o, (*c).normal, (*c).tangent, (*c).c2), 10u, v, 1.0, vec2<f32>(rough), 1.0, 0u);
}
fn huang_albedo(c: ptr<function, Closure>) -> vec3<f32> {
  let m = vec3<f32>((*c).extra, 0.0, sin_of_cos((*c).extra)); let f = fresnel_polar(dot(m, (*c).c3), (*c).ior); let q = fresnel_avg(f); let wt = refract_cos((*c).c3, m, f.cos_t, 1.0 / (*c).ior);
  let a = exp(2.0 * (*c).c0 * f.cos_t / (1.0 - wt.y * wt.y)); return safe_div3(a - 2.0 * q * a + v3(q), v3(1.0) - q * a);
}

// `n` is Closures.normal. Value holds |cos| but not the closure's weight.
fn xen_bsdf_eval(c: ptr<function, Closure>, hit: ptr<function, Hit>, n: vec3<f32>, wo: vec3<f32>) -> BsdfEval {
  let shade = bump_shadow(c, (*hit).flags, n, wo, true); if (shade == 0.0) { return NO_EVAL; }
  let wi = (*hit).incoming; var r = NO_EVAL; let m = (*c).normal;
  switch ((*c).kind) {
    case 1u: { let v = max(dot(m, wo), 0.0) * INV_PI; r = BsdfEval(v3(v), v); }
    case 2u: { r = oren_eval(c, wi, wo); }
    case 3u: { let v = max(-dot(m, wo), 0.0) * INV_PI; r = BsdfEval(v3(v), v); }
    case 4u: { r = oren_eval(c, mirror(wi, m), wo); }
    case 5u: { r = sheen_eval(c, wo); }
    case 6u: { let v = velvet_value(c, wi, wo); if (v > 0.0) { r = BsdfEval(v3(v), 1.0 / TAU); } }
    case 7u: { let k = dot(m, wo); if (k >= 0.0) { r = toon_eval(c, k); } }
    case 10u, 11u, 12u, 13u, 14u, 15u: { r = microfacet_eval(c, wi, wo); }
    case 16u: { r = microfacet_eval(c, mirror(wi, m), wo); }
    case 17u: { r = shirley_eval(c, wi, wo); }
    case 18u: { let k = dot(m, wi); if (k > 0.0 && dot(m, wo) > 0.0) { r = toon_eval(c, dot(2.0 * k * m - wi, wo)); } }
    case 20u, 21u: { r = hair_eval(c, wi, wo); }
    case 22u: { r = chiang_eval(c, wi, wo); }
    case 23u: { r = huang_eval(c, hit, wo); }
    default: {}
  }
  r.value *= shade; return r;
}
fn with_eval(wo: vec3<f32>, label: u32, e: BsdfEval) -> BsdfSample { if (e.pdf == 0.0) { return no_sample(); } return BsdfSample(wo, label, e.value, e.pdf, vec2<f32>(1.0), 1.0, 0u); }
fn xen_bsdf_sample(c: ptr<function, Closure>, hit: ptr<function, Hit>, n: vec3<f32>, r: vec3<f32>) -> BsdfSample {
  let wi = (*hit).incoming; let m = (*c).normal; var ng = (*hit).ng; if (((*hit).flags & F_CURVE) != 0u) { ng = m; } var s = no_sample();
  switch ((*c).kind) {
    case 1u: { let d = sample_hemisphere(m, r.xy); if (dot(ng, d.xyz) > 0.0) { s = with_eval(d.xyz, 6u, BsdfEval(v3(d.w), d.w)); } }
    case 2u: { let d = sample_hemisphere(m, r.xy); if (dot(ng, d.xyz) > 0.0) { s = with_eval(d.xyz, 6u, oren_eval(c, wi, d.xyz)); } }
    case 3u: { let d = sample_hemisphere(-m, r.xy); if (dot(ng, d.xyz) < 0.0) { s = with_eval(d.xyz, 5u, BsdfEval(v3(d.w), d.w)); } }
    case 4u: { let d = sample_hemisphere(m, r.xy); if (dot(ng, d.xyz) < 0.0) { s = with_eval(d.xyz, 5u, oren_eval(c, mirror(wi, m), d.xyz)); } }
    case 5u: {
      let d = sample_disk(r.xy); let z = safe_sqrt(1.0 - dot(d, d)); let wo = to_world3(unit(vec3<f32>(d.x - z * (*c).extra, d.y, z * (*c).param)), (*c).c0, (*c).c1, m);
      if (dot(ng, wo) > 0.0) { s = with_eval(wo, 6u, sheen_eval(c, wo)); }
    }
    case 6u: {
      let d0 = sample_disk(r.xy); let z = 1.0 - dot(d0, d0); let d = d0 * safe_sqrt(z + 1.0); let f = frame(m); let wo = d.x * f.x + d.y * f.y + z * m;
      if (dot(ng, wo) > 0.0) { let v = velvet_value(c, wi, wo); if (v > 0.0) { s = with_eval(wo, 6u, BsdfEval(v3(v), 1.0 / TAU)); } }
    }
    case 7u: { let wo = toon_dir(c, m, r.xy); if (dot(ng, wo) > 0.0) { s = with_eval(wo, 6u, toon_eval(c, dot(m, wo))); } }
    case 10u, 11u, 12u, 13u, 14u, 15u: { s = microfacet_sample(c, ng, wi, r); }
    case 16u: {
      if (is_mirror(c)) { s = BsdfSample(-wi, 17u, v3(1e6), 1e6, vec2<f32>(0.0), 1.0, 0u); }
      else { s = microfacet_sample(c, -ng, mirror(wi, m), r); if (s.label != 0u) { s.label = 9u; } }
    }
    case 17u: {
      if (dot(m, wi) > 0.0) {
        let h = shirley_half(c, r.xy); let wo = 2.0 * dot(h, wi) * h - wi;
        if (dot(ng, wo) >= 0.0) { if (max((*c).alpha_x, (*c).alpha_y) <= 1e-4) { s = BsdfSample(wo, 18u, v3(1e6), 1e6, vec2<f32>(0.0), 1.0, 0u); } else { s = with_eval(wo, 10u, shirley_eval(c, wi, wo)); s.roughness = vec2<f32>((*c).alpha_x, (*c).alpha_y); } }
      }
    }
    case 18u: { let k = dot(m, wi); if (k > 0.0) { let q = 2.0 * k * m - wi; let wo = toon_dir(c, q, r.xy); if (dot(ng, wo) > 0.0 && dot(m, wo) > 0.0) { s = with_eval(wo, 10u, toon_eval(c, dot(q, wo))); } } }
    case 20u, 21u: { s = hair_sample(c, wi, r.xy); }
    case 22u: { s = chiang_sample(c, wi, r); }
    case 23u: { s = huang_sample(c, hit, r); }
    case 30u: { s = BsdfSample(-wi, 33u, v3(1e6), 1e6, vec2<f32>(0.0), 1.0, 0u); }
    case 31u: { s = BsdfSample((*c).c1, 65u, v3(1e6), 1e6, vec2<f32>(0.0), 1.0, 0u); }
    default: {}
  }
  if ((s.label & 2u) != 0u) { s.value *= bump_shadow(c, (*hit).flags, n, s.wo, false); }
  return s;
}
fn xen_bsdf_albedo(c: ptr<function, Closure>, hit: ptr<function, Hit>, reflection: bool, transmission: bool) -> vec3<f32> {
  let w = (*c).weight; let k = (*c).kind;
  if (is_microfacet(k)) { return w * microfacet_albedo(c, (*hit).incoming, reflection, transmission); }
  if (k == K_CHIANG) { let co = sin_of_cos(dot((*hit).incoming, (*c).tangent)); return w * (exp(-sqrt((*c).c0) * hair_roughness_scale((*c).alpha_x)) + v3(fresnel_cos(co * sin_of_cos((*c).extra), (*c).ior))); }
  if (k == K_HUANG) { return w * huang_albedo(c); }
  return w;
}
// All lobes with their weights; the pdf is that of picking a lobe by sample_weight (BSSRDFs included) and sampling it.
fn xen_bsdf_eval_all(cl: ptr<function, Closures>, hit: ptr<function, Hit>, wo: vec3<f32>, skip: u32) -> BsdfEval {
  var sum = NO_EVAL; var total = 0.0; let count = min((*cl).count, XEN_MAX_CLOSURES); let n = (*cl).normal;
  for (var i = 0u; i < count; i++) {
    var c = (*cl).list[i]; total += c.sample_weight; if (i == skip || c.kind >= K_TRANSPARENT) { continue; }
    let e = xen_bsdf_eval(&c, hit, n, wo); if (e.pdf != 0.0) { sum.value += e.value * c.weight; sum.pdf += e.pdf * c.sample_weight; }
  }
  if (total > 0.0) { sum.pdf /= total; } return sum;
}
fn xen_bsdf_sample_all(cl: ptr<function, Closures>, hit: ptr<function, Hit>, r: vec3<f32>) -> BsdfSample {
  var total = 0.0; var all = 0.0; let count = min((*cl).count, XEN_MAX_CLOSURES); let n = (*cl).normal;
  for (var i = 0u; i < count; i++) { let w = (*cl).list[i].sample_weight; all += w; if ((*cl).list[i].kind < K_BSSRDF) { total += w; } }
  if (total <= 0.0) { return no_sample(); }
  let at = r.z * total; var sum = 0.0; var pick = 0u; var z = 0.0;
  for (var i = 0u; i < count; i++) {
    if ((*cl).list[i].kind >= K_BSSRDF) { continue; } let w = (*cl).list[i].sample_weight; pick = i; z = saturate((at - sum) / max(w, 1e-38)); if (at < sum + w) { break; } sum += w;
  }
  var c = (*cl).list[pick]; var s = xen_bsdf_sample(&c, hit, n, vec3<f32>(r.xy, min(z, 0.99999994))); s.lobe = pick; if (s.label == 0u) { return s; }
  s.value *= c.weight; s.pdf *= c.sample_weight;
  if ((s.label & 112u) == 0u && count > 1u) {
    for (var i = 0u; i < count; i++) {
      if (i == pick) { continue; } var d = (*cl).list[i]; if (d.kind >= K_TRANSPARENT) { continue; }
      let e = xen_bsdf_eval(&d, hit, n, s.wo); if (e.pdf != 0.0) { s.value += e.value * d.weight; s.pdf += e.pdf * d.sample_weight; }
    }
  }
  s.pdf /= all; return s;
}
