// Light under the skin, as xen-render's subsurface.rs (after Cycles' subsurface kernels, Apache-2.0; Christensen 2015, Krivanek and d'Eon 2014).
struct Scattered { f: Found, d: vec3<f32>, thr: vec3<f32> }  // f.inst NONE: lost
const S_BURLEY: u32 = 40u; const S_WALK: u32 = 41u; const S_SKIN: u32 = 42u;
fn s_none() -> Scattered { return Scattered(Found(0.0, 0.0, 0.0, NONE, NONE), vec3<f32>(0.0), vec3<f32>(0.0)); }
// Visible normals of a GGX surface (Heitz 2018), in the frame of the normal.
fn s_visible(i: vec3<f32>, a: f32, r: vec2<f32>) -> vec3<f32> {
  let v = normalize(vec3<f32>(a * i.x, a * i.y, i.z)); let l = v.x * v.x + v.y * v.y; var t1 = vec3<f32>(1.0, 0.0, 0.0); if (l > 1e-14) { t1 = vec3<f32>(-v.y, v.x, 0.0) / sqrt(l); } let t2 = cross(v, t1);
  let p = r_disk(r); let k = 0.5 * (1.0 + v.z); let y = (1.0 - k) * r_sqrt(1.0 - p.x * p.x) + k * p.y; let n = t1 * p.x + t2 * y + v * r_sqrt(1.0 - p.x * p.x - y * y); return normalize(vec3<f32>(a * n.x, a * n.y, max(n.z, 1e-7)));
}
fn s_entry(h: ptr<function, Hit>, c: ptr<function, Closure>, r0: vec2<f32>) -> vec4<f32> {
  var r = r0; if ((*c).kind == S_SKIN) { if (r.x < 0.5) { r.x *= 2.0; return vec4<f32>(r_cos_hemisphere(-(*c).normal, r).xyz, 1.0); } r.x = 2.0 * (r.x - 0.5); }
  let z = (*c).normal; let i = (*h).incoming; let ci = dot(z, i); if (ci <= 0.0) { return vec4<f32>(0.0); } let f = r_ortho(z); let q = s_visible(vec3<f32>(dot(f.a, i), dot(f.b, i), ci), max((*c).alpha_x, 1e-4), r); let m = f.a * q.x + f.b * q.y + z * q.z;
  let eta = 1.0 / max((*c).ior, 1.0); let cm = dot(m, i); let k = eta * cm - max(r_sqrt(1.0 - eta * eta * (1.0 - cm * cm)), 1e-7); return vec4<f32>(normalize(m * k - i * eta), 1.0);
}
fn s_poly(a: array<f32, 8>, g: f32) -> f32 { var k = a; var r = 0.0; for (var i = 8u; i > 0u; i--) { r = r * g + k[i - 1u]; } return r; }
// Single scattering albedo that gives the wanted surface colour, for a whole walk with anisotropy g; and extinction.
fn s_invert(albedo: f32, radius: f32, g: f32) -> vec2<f32> {
  let a = s_poly(array<f32, 8>(1.8260524, -1.2845106, -1.7990463, 9.193933, -22.821558, 32.023487, -23.62648, 7.21067), g);
  let b = 4.985112 + 0.12735596 * exp(s_poly(array<f32, 8>(0.0, 31.149158, -201.84702, 841.576, -2018.0929, 2731.7156, -1935.4142, 559.00905), g));
  let c = s_poly(array<f32, 8>(1.096861, -0.39470407, 1.0525812, -8.839637, 28.864323, -46.88029, 38.540283, -12.718104), g);
  let d = s_poly(array<f32, 8>(0.4963102, 0.36014658, -2.151393, 17.88969, -55.2984, 82.06598, -58.5106, 15.8478295), g);
  let e = 4.231903 + 0.0031060395 * exp(s_poly(array<f32, 8>(0.0, 76.731625, -594.3568, 2448.8834, -5576.6853, 7116.6017, -4763.5447, 1303.5318), g));
  let f = s_poly(array<f32, 8>(2.40603, -2.5181484, 9.184949, -79.21917, 259.08286, -403.6138, 302.85712, -87.43705), g);
  let k = pow(max(albedo, 0.0), 0.25); let al = (1.0 - k) * a * pow(max(atan(b * albedo), 0.0), c) + k * d * pow(max(atan(e * albedo), 0.0), f); return vec2<f32>(clamp(al, 0.0, 0.999999), 1.0 / max(radius, 1e-16) / (1.0 - g));
}
fn s_henyey(c: f32, g: f32) -> f32 { let k = 1.0 + g * g - 2.0 * g * c; return (1.0 - g * g) / (4.0 * R_PI * k * sqrt(max(k, 1e-12))); }
fn s_turn(d: vec3<f32>, c: f32, u: f32) -> vec3<f32> { let f = r_ortho(d); let s = r_sqrt(1.0 - c * c); let a = R_TAU * u; return f.a * (s * cos(a)) + f.b * (s * sin(a)) + d * c; }
fn s_pdf(st: vec3<f32>, k: f32, t: f32, met: bool) -> vec3<f32> { let q = exp(-st * (k * t)); return select(st * k * q, q, met); }
fn s_walk(h: ptr<function, Hit>, c: ptr<function, Closure>, n: vec3<f32>, thr0: vec3<f32>, rng0: Rng) -> Scattered {
  var thr = thr0; let e = s_entry(h, c, r_get2(rng0, D_SSS_BSDF)); if (e.w == 0.0 || dot((*h).ng, e.xyz) >= 0.0) { return s_none(); } var d = e.xyz; let g0 = (*c).param; var sigma_t: vec3<f32>; var alpha: vec3<f32>;
  // van de Hulst's similarity relation, or the fitted inversion.
  for (var i = 0u; i < 3u; i++) {
    let al = (*c).c1[i]; if ((*c).kind == S_WALK) { let q = r_sqr(4.20863 * al - sqrt(9.59217 + 41.6808 * al + 17.7126 * al * al) + 4.09712); alpha[i] = clamp((1.0 - q) / (1.0 - g0 * q), 0.0, 0.999999); sigma_t[i] = 1.0 / max((*c).c0[i], 1e-16); } else { let q = s_invert(al, (*c).c0[i], g0); alpha[i] = q.x; sigma_t[i] = q.y; }
  }
  thr = r_div3(thr, (*c).c1); for (var i = 0u; i < 3u; i++) { if (alpha[i] < 0.2) { thr[i] *= alpha[i] / 0.2; alpha[i] = 0.2; } }
  let sigma_s = sigma_t * alpha; let am = r_max3(alpha); let v = 1.0 / sqrt(max(1.0 - pow(am, 2.44294 - 0.0215813 * am + 0.578637 / am), 1e-20)); if (v <= 1.0) { return s_none(); } let plog = log((v + 1.0) / (v - 1.0));
  var rng = r_scramble(rng0, 0xdeadbeefu); let guided0 = 1.0 - max(0.5, pow(abs(g0), 0.125)); let ss2 = sigma_s * (1.0 - g0); let st2 = sigma_t - sigma_s + ss2; let start = (*h).position; var at = start; var far = 0.0; var has_far = false;
  for (var bounce = 0u; bounce < 256u; bounce++) {
    rng.offset += BOUNCE_SETS; var g = g0; var guided = guided0; var ss = sigma_s; var st = sigma_t; if (bounce > 9u) { g = 0.0; guided = 0.75; ss = ss2; st = st2; }
    let w = abs(thr * alpha); let sum = r_sum3(w); var pick = vec3<f32>(1.0 / 3.0); if (sum > 0.0) { pick = w / sum; } let x = r_get1(rng, D_SSS_CHANNEL); var ch = 2u; if (x < pick.x) { ch = 0u; } else if (x < pick.x + pick.y) { ch = 1u; } var st1 = st[ch]; var fwd = 0.0; var back = 0.0; var fs = 1.0; var bs = 1.0; var bf = 0.0;
    if (bounce > 0u) {
      let use_guide = r_get1(rng, D_SSS_GUIDE) < guided; var reverse = false; if (has_far) { let y = clamp(dot(at - start, -n), 0.0, max(far, 0.0)); bf = 1.0 / (1.0 + exp(min((far - 2.0 * y) / v, 80.0))); reverse = r_get1(rng, D_SSS_SIDE) < bf; }
      let r = r_get2(rng, D_SSS_BSDF); var ct: f32; var next: vec3<f32>;
      if (use_guide) { ct = v - (v + 1.0) * exp(-r.x * plog); if (reverse) { ct = -ct; } next = s_turn(n, ct, r.y); }
      else { var k = 1.0 - 2.0 * r.x; if (abs(g) >= 1e-3) { let q = (1.0 - g * g) / (1.0 - g + 2.0 * g * r.x); k = (1.0 + g * g - q * q) / (2.0 * g); } next = s_turn(d, clamp(k, -1.0, 1.0), r.y); ct = dot(next, n); }
      let hg = s_henyey(dot(d, next), g); d = normalize(next); fwd = 1.0 / ((v - ct) * plog) / (R_TAU * hg); back = 1.0 / ((v + ct) * plog) / (R_TAU * hg); fs = 1.0 - ct / v; bs = 1.0 + ct / v; if (use_guide) { st1 *= select(fs, bs, reverse); }
    }
    var t = -log(1.0 - r_get1(rng, D_SSS_DISTANCE)) / st1; var tmax = t; if (bounce == 0u) { tmax = max(t, 10.0 / r_min3(st)); } let f = nearest_local(Ray(at, 0.0, d, tmax), (*h).instance, select(NONE, (*h).prim, bounce == 0u));
    if (bounce == 0u && f.inst != NONE) { far = dot(at + d * f.t - start, -n); has_far = true; } let met = f.inst != NONE && (f.t < t || bounce > 0u); if (met) { t = f.t; } at += d * t;
    let tr = exp(-st * t); var p = s_pdf(st, 1.0, t, met);
    if (bounce > 0u) { var q = s_pdf(st, fs, t, met) * fwd; if (has_far) { q = q * (1.0 - bf) + s_pdf(st, bs, t, met) * (back * bf); } p = p * (1.0 - guided) + q * guided; }
    let den = dot(pick, p); if (!(den > 0.0)) { return s_none(); } if (met) { return Scattered(f, -d, thr * tr / den); } thr *= ss * tr / den; if (r_max3(thr) < 1e-6) { return s_none(); }
  }
  return s_none();
}
// Burley's profile: density over the disk for mean free path d.
fn s_burley(d: f32, r: f32) -> f32 { if (d <= 0.0 || r <= 0.0 || r >= 16.0 * d) { return 0.0; } let e = exp(-r / (3.0 * d)); return (e * e * e + e) / (4.0 * d) / 0.996379; }
fn s_burley3(d: vec3<f32>, r: f32) -> vec3<f32> { return vec3<f32>(s_burley(d.x, r), s_burley(d.y, r), s_burley(d.z, r)); }
fn s_disk(h: ptr<function, Hit>, c: ptr<function, Closure>, thr: vec3<f32>, rng: Rng) -> Scattered {
  let q = r_get2(rng, D_SSS_DISK); var pr = h_probe((*h).ng, q.y); let rad = (*c).c0; var on: array<f32, 3>; var count = 0u; for (var i = 0u; i < 3u; i++) { if (rad[i] > 0.0) { on[count] = rad[i]; count += 1u; } } if (count == 0u) { return s_none(); }
  let x = q.x * f32(count); let k = min(u32(x), count - 1u); let d = on[k]; let xi = (x - f32(k)) * 0.996379; var r = 15.0; if (xi <= 0.9) { r = exp(xi * xi * 2.4) - 1.0; }
  for (var i = 0u; i < 10u; i++) { let e = exp(-r / 3.0); let e3 = e * e * e; let f = 1.0 - 0.25 * e3 - 0.75 * e - xi; let g = 0.25 * (e3 + e); if (abs(f) < 1e-6 || g == 0.0) { break; } r = max(r - f / g, 0.0); }
  r *= d; let height = r_sqrt(r_sqr(16.0 * d) - r * r); let phi = R_TAU * pr.rest; let o = (*h).position + pr.a * height + (pr.b * cos(phi) + pr.c * sin(phi)) * r; let pdf = r_sum3(s_burley3(rad, r)) / f32(count); if (pdf <= 0.0) { return s_none(); }
  // Every surface along the probe counts: once to add up their weights, once more to pick one.
  var sum = 0.0; let back = select(1.0, -1.0, ((*h).flags & HF_BACK) != 0u);
  for (var turn = 0u; turn < 2u; turn++) {
    var ray = Ray(o, 0.0, -pr.a, 2.0 * height); var last = NONE; var pick = r_get1(rng, D_SSS_PICK) * sum;
    for (var n = 0u; n < 64u; n++) {
      let f = nearest_local(ray, (*h).instance, last); if (f.inst == NONE) { break; } let s = surface(f.inst, f.prim, f.u, f.v); let w = s_burley3(rad, distance(s.position, (*h).position)) * (h_probe_weight(&pr, s.ng) / pdf); let a = r_avg(w);
      if (turn == 0u) { sum += a; } else if (pick < a) { return Scattered(f, -s.ng * back, thr * w * (sum / a)); } else { pick -= a; } ray.tmin = r_next(f.t); last = f.prim;
    }
    if (sum <= 0.0) { return s_none(); }
  }
  return s_none();
}
fn scatter(h: ptr<function, Hit>, c: ptr<function, Closure>, n: vec3<f32>, thr: vec3<f32>, rng: Rng) -> Scattered { if ((*c).kind == S_BURLEY) { return s_disk(h, c, thr, rng); } return s_walk(h, c, n, thr, rng); }
