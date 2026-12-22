// What the BSDF nodes put into Closures. After Cycles src/kernel/svm/closure.h, Apache-2.0, (c) Blender Foundation.
// `w` is the share the mix shaders above leave; the shading normal used by default is (*out).normal.
const NO_REFL: u32 = 2048u;
const NO_REFR: u32 = 4096u;
fn node_normal(out: ptr<function, Closures>, n: vec3<f32>) -> vec3<f32> { return safe_normalize_or(n, (*out).normal); }
fn spec_normal(hit: ptr<function, Hit>, n: vec3<f32>) -> vec3<f32> {
  let ng = (*hit).ng; if (((*hit).flags & F_BUMP) == 0u || ((*hit).flags & F_CURVE) != 0u || eq3(ng, n)) { return n; }
  let i = (*hit).incoming; let iz = dot(i, ng); let limit = min(0.9 * iz, 0.01); if (dot(ng, 2.0 * dot(n, i) * n - i) >= limit) { return n; }
  let x = safe_normalize_or(n - dot(n, ng) * ng, n); let ix = dot(i, x); let a = ix * ix + iz * iz; let b = 2.0 * (a + iz * limit); let c = sqr(limit + iz);
  let s = safe_sqrt(b * b - 4.0 * a * c); let z2 = 0.25 * (b + select(-s, s, ix < 0.0)) / a; return safe_sqrt(1.0 - z2) * x + safe_sqrt(z2) * ng;
}
fn blank(kind: u32, weight: vec3<f32>, n: vec3<f32>) -> Closure {
  let w = max(weight, v3(0.0)); return Closure(w, kind, n, avg3(w), v3(0.0), 0.0, v3(0.0), 0.0, v3(0.0), 1.0, v3(0.0), 1.0, v3(0.0), 0.0, 0.0, 0.0, 0u, 0.0);
}
fn room(out: ptr<function, Closures>, weight: vec3<f32>) -> bool { return (*out).count < XEN_MAX_CLOSURES && avg3(max(weight, v3(0.0))) >= WEIGHT_CUTOFF; }
fn push(out: ptr<function, Closures>, c: Closure, flags: u32) { let i = (*out).count; if (i < XEN_MAX_CLOSURES) { (*out).list[i] = c; (*out).count = i + 1u; (*out).flags |= flags; } }
fn layer_under(albedo: vec3<f32>, w: vec3<f32>) -> vec3<f32> { return w * saturate(1.0 - max3(safe_div3(albedo, w))); }
fn add_transparent(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: vec3<f32>) {
  let s = abs(avg3(w)); if (!(s >= WEIGHT_CUTOFF)) { return; }
  (*out).transparent += w; let n = min((*out).count, XEN_MAX_CLOSURES);
  for (var i = 0u; i < n; i++) { if ((*out).list[i].kind == K_TRANSPARENT) { (*out).list[i].weight += w; (*out).list[i].sample_weight += s; return; } }
  var c = blank(K_TRANSPARENT, w, (*out).normal); c.weight = w; c.sample_weight = s; push(out, c, 17u);
}
fn add_diffuse(out: ptr<function, Closures>, hit: ptr<function, Hit>, n: vec3<f32>, w: vec3<f32>, roughness: f32, color: vec3<f32>) {
  if (!room(out, w)) { return; } var c = blank(K_DIFFUSE, w, n);
  if (roughness >= 1e-5) { c.kind = K_OREN_NAYAR; oren_setup(&c, color, dot(n, (*hit).incoming), roughness); } push(out, c, 3u);
}
fn add_translucent(out: ptr<function, Closures>, n: vec3<f32>, w: vec3<f32>) { if (room(out, w)) { push(out, blank(K_TRANSLUCENT, w, n), 7u); } }
fn mf_flags(c: ptr<function, Closure>) -> u32 { return 1u | select(2u, 0u, is_mirror(c)) | select(0u, 4u, is_glass((*c).kind) || is_refraction((*c).kind) || (*c).kind == K_THIN_GLASS); }
fn clamp_alpha(c: ptr<function, Closure>) { (*c).alpha_x = saturate((*c).alpha_x); (*c).alpha_y = saturate((*c).alpha_y); }
fn mf_weigh(c: ptr<function, Closure>, wi: vec3<f32>) { (*c).sample_weight *= avg3(microfacet_albedo(c, wi, true, true)); }
fn schlick_setup(c: ptr<function, Closure>, wi: vec3<f32>, multi: bool) {
  (*c).fresnel = 3u; (*c).c0 = saturate((*c).c0); mf_weigh(c, wi); if (!multi) { return; }
  var fss = (*c).c3; if (is_zero3(fss)) {
    var s: f32; let e = (*c).param; if (e < 0.0) { let f0 = f0_of_ior((*c).ior); s = saturate((dielectric_fss((*c).ior) - f0) / (1.0 - f0)); } else { s = 2.0 / ((e + 3.0) * e + 2.0); }
    fss = (*c).c2 * lerp3((*c).c0, (*c).c1, s);
  }
  preserve_energy(c, wi, fss);
}
fn f82_setup(c: ptr<function, Closure>, wi: vec3<f32>, tint: vec3<f32>, multi: bool) {
  (*c).fresnel = 4u; if (eq3(tint, v3(1.0))) { (*c).c1 = v3(0.0); } else { (*c).c1 = F82_K * lerp3((*c).c0, v3(1.0), F82_5) * (v3(1.0) - tint); }
  mf_weigh(c, wi); if (multi) { preserve_energy(c, wi, f82_fss((*c).c0, (*c).c1)); }
}
fn add_sheen(out: ptr<function, Closures>, hit: ptr<function, Hit>, n: vec3<f32>, w: vec3<f32>, roughness: f32) -> vec3<f32> {
  if (!room(out, w)) { return v3(0.0); } var c = blank(K_SHEEN, w, n); let r = clamp(roughness, 1e-3, 1.0); let f = frame_safe(n, (*hit).incoming); let mu = dot(n, (*hit).incoming);
  let a = table2(mu, r, T_SHEEN, 32u, 32u); let al = table2(mu, r, T_SHEEN + 2048u, 32u, 32u); if (abs(a) < 1e-5 || al < 1e-5) { return v3(0.0); }
  c.c0 = f.x; c.c1 = f.y; c.param = a; c.extra = table2(mu, r, T_SHEEN + 1024u, 32u, 32u); c.alpha_x = r; c.alpha_y = r; c.weight *= al; c.sample_weight *= al; push(out, c, 3u); return c.weight;
}
// Fresnel of a thin sheet: x of the pair is reflection.
struct Sheet { r: vec3<f32>, t: vec3<f32> }
fn thin_sheet(refl: bool, refr: bool, rt: vec3<f32>, tt: vec3<f32>, thickness: f32, film: f32, ior: f32, ci: f32) -> Sheet {
  let a = select(v3(0.0), v3(1.0), refl); let b = select(v3(0.0), v3(1.0), refr); let f0 = f0_of_ior(ior) * rt;
  let p = schlick(f0, v3(1.0), a, b, -ior, thickness, film, ior, ci); if (is_zero3(p.r) && is_zero3(p.t)) { return Sheet(v3(0.0), v3(0.0)); } var q = p;
  if (thickness > FILM_CUTOFF) { q = schlick(f0, v3(1.0), a, b, -ior, thickness, film / ior, 1.0 / ior, -p.cos_t); }
  var c = v3(0.0); if (p.cos_t != 0.0) { let e = -1.0 / p.cos_t; c = vec3<f32>(safe_pow(tt.x, e), safe_pow(tt.y, e), safe_pow(tt.z, e)); }
  let t = safe_div3(c * p.t * q.t, v3(1.0) - sqr3(q.r * c)); return Sheet(p.r + t * q.r * c, t);
}
fn add_subsurface(out: ptr<function, Closures>, hit: ptr<function, Hit>, kind: u32, n: vec3<f32>, w0: vec3<f32>, radius0: vec3<f32>, albedo: vec3<f32>, roughness: f32, ior0: f32, anisotropy: f32) {
  let w = max(w0, v3(0.0)); if (!room(out, w)) { return; }
  var c = blank(kind, w, n); let ior = clamp(ior0, 1.01, 3.8); c.param = clamp(anisotropy, -0.99, select(0.9, 0.99, kind == 41u)); c.ior = ior; c.c1 = albedo; c.alpha_x = select(roughness, 1.0, kind == 42u);
  var r = radius0; var diffuse = v3(0.0); var left = 3.0;
  if (kind == 40u && (*hit).diffuse_depth > 0u) { left = 0.0; diffuse = w; }
  else {
    if (r.x < 1e-8) { diffuse.x = w.x; c.weight.x = 0.0; r.x = 0.0; left -= 1.0; } if (r.y < 1e-8) { diffuse.y = w.y; c.weight.y = 0.0; r.y = 0.0; left -= 1.0; } if (r.z < 1e-8) { diffuse.z = w.z; c.weight.z = 0.0; r.z = 0.0; left -= 1.0; }
  }
  if (left < 3.0) { add_diffuse(out, hit, n, diffuse, 0.0, v3(0.0)); }
  if (left > 0.0) {
    c.sample_weight = avg3(c.weight) * left;
    if (kind == 40u || kind == 43u) { r *= 0.25 * INV_PI; }
    else if (kind == 42u) {
      let e = 1.0 / ior; let fd = e * (-1.44 * e + 0.71) + 0.668 + 0.0636 * ior; let k = 4.0 / 3.0 * (1.0 + fd) / (1.0 - fd);
      r *= sqrt(3.0 * (v3(1.0) - vec3<f32>(dipole_alpha(albedo.x, k), dipole_alpha(albedo.y, k), dipole_alpha(albedo.z, k))));
    }
    c.c0 = r; push(out, c, 8u);
  }
}
fn dipole_alpha(rd: f32, k: f32) -> f32 {
  if (rd < 1e-4) { return 0.0; } if (rd >= 0.995) { return 0.999999; } var a = 0.0; var b = 1.0; var m = 0.0;
  for (var i = 0; i < 12; i++) { m = 0.5 * (a + b); let s = sqrt(3.0 * (1.0 - m)); if (0.5 * m * (1.0 + exp(-k * s)) * exp(-s) < rd) { a = m; } else { b = m; } } return m;
}
fn c_emission(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, strength: f32) {
  let e = color * strength * w; if (is_zero3(e)) { return; } (*out).emission += e; (*out).flags |= 32u;
}
fn c_holdout(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32) { if (w == 0.0) { return; } (*out).holdout += v3(w); (*out).flags |= 64u; }
fn c_transparent(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>) { if (w != 0.0) { add_transparent(out, hit, color * w); } }
fn c_portal(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, position: vec3<f32>, direction: vec3<f32>) {
  let e = color * w; let s = abs(avg3(e)); if (!(s >= WEIGHT_CUTOFF)) { return; } (*out).transparent += e;
  var c = blank(K_PORTAL, e, (*out).normal); c.sample_weight = s; c.c0 = position; if (is_zero3(direction)) { c.c1 = -(*hit).incoming; } else { c.c1 = safe_normalize(direction); } push(out, c, 129u);
}
fn c_diffuse(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, roughness: f32, n: vec3<f32>) { add_diffuse(out, hit, node_normal(out, n), color * w, roughness, color); }
fn c_translucent(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, n: vec3<f32>) { add_translucent(out, spec_normal(hit, node_normal(out, n)), color * w); }
fn c_sheen(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, roughness: f32, n0: vec3<f32>, velvet: bool) {
  let n = node_normal(out, n0); let e = color * w; if (!velvet) { let used = add_sheen(out, hit, n, e, saturate(roughness)); return; }
  if (!room(out, e)) { return; } var c = blank(K_VELVET, e, n); let s = max(saturate(roughness), 0.01); c.param = 1.0 / (s * s); push(out, c, 3u);
}
fn c_toon(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, size: f32, smooth_: f32, n: vec3<f32>, glossy: bool) {
  let e = color * w; if (!room(out, e) || (glossy && ((*hit).flags & NO_REFL) != 0u)) { return; }
  var c = blank(select(K_DIFFUSE_TOON, K_GLOSSY_TOON, glossy), e, node_normal(out, n)); c.param = clamp(size, 1e-5, 1.0) * PI * 0.5; c.extra = saturate(smooth_) * PI * 0.5; push(out, c, 3u);
}
// distribution: 0 GGX, 1 multiscatter GGX, 2 Beckmann, 3 Ashikhmin-Shirley.
fn c_glossy(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, roughness: f32, anisotropy: f32, rotation: f32, n: vec3<f32>, tangent: vec3<f32>, distribution: u32) {
  let e = color * w; if (((*hit).flags & NO_REFL) != 0u || !room(out, e)) { return; }
  var c = blank(K_GGX, e, spec_normal(hit, node_normal(out, n))); let r = sqr(saturate(roughness)); let a = clamp(anisotropy, -0.99, 0.99); c.alpha_x = r; c.alpha_y = r;
  if (abs(a) > 1e-4) { c.tangent = tangent; if (rotation != 0.0) { c.tangent = rotate_axis(tangent, c.normal, rotation * TAU); } if (a < 0.0) { c.alpha_x = r / (1.0 + a); c.alpha_y = r * (1.0 + a); } else { c.alpha_x = r * (1.0 - a); c.alpha_y = r / (1.0 - a); } }
  if (distribution == 3u) { c.kind = K_ASHIKHMIN_SHIRLEY; c.alpha_x = clamp(c.alpha_x, 1e-4, 1.0); c.alpha_y = clamp(c.alpha_y, 1e-4, 1.0); push(out, c, 3u); return; }
  clamp_alpha(&c); if (distribution == 2u) { c.kind = K_BECKMANN; } if (distribution == 1u) { preserve_energy(&c, (*hit).incoming, max(color, v3(0.0))); } push(out, c, mf_flags(&c));
}
fn c_refraction(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, roughness: f32, ior: f32, n: vec3<f32>, beckmann: bool) {
  let e = color * w; if (((*hit).flags & NO_REFR) != 0u || !room(out, e)) { return; }
  var c = blank(select(K_GGX_REFRACTION, K_BECKMANN_REFRACTION, beckmann), e, spec_normal(hit, node_normal(out, n))); let i = max(ior, 1e-5); c.ior = select(i, 1.0 / i, ((*hit).flags & F_BACK) != 0u);
  c.alpha_x = saturate(roughness * roughness); c.alpha_y = c.alpha_x; push(out, c, mf_flags(&c));
}
fn c_glass(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color0: vec3<f32>, roughness: f32, ior0: f32, n: vec3<f32>, thickness: f32, film: f32, distribution: u32) {
  let fl = (*hit).flags; if ((fl & NO_REFL) != 0u && (fl & NO_REFR) != 0u || !room(out, v3(w))) { return; }
  var c = blank(select(K_GGX_GLASS, K_BECKMANN_GLASS, distribution == 2u), v3(w), spec_normal(hit, node_normal(out, n))); let ior = max(ior0, 1e-5); let back = (fl & F_BACK) != 0u; let color = max(color0, v3(0.0));
  c.ior = select(ior, 1.0 / ior, back); c.alpha_x = sqr(saturate(roughness)); c.alpha_y = c.alpha_x; c.c0 = v3(f0_of_ior(ior)); c.c1 = v3(1.0); c.param = -ior;
  if ((fl & NO_REFL) == 0u) { c.c2 = color; } if ((fl & NO_REFR) == 0u) { c.c3 = color; } c.film_thickness = thickness; c.film_ior = max(film, 1e-5); if (back) { c.film_ior /= ior; }
  schlick_setup(&c, (*hit).incoming, distribution == 1u); push(out, c, mf_flags(&c));
}
fn c_metallic(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, base: vec3<f32>, edge: vec3<f32>, roughness: f32, anisotropy: f32, rotation: f32, n0: vec3<f32>, tangent: vec3<f32>, thickness: f32, film: f32, distribution: u32, physical: bool) {
  if (((*hit).flags & NO_REFL) != 0u || !room(out, v3(w))) { return; } let n = node_normal(out, n0); var c = blank(K_GGX, v3(w), spec_normal(hit, n));
  let r = sqr(saturate(roughness)); let a = saturate(anisotropy); c.alpha_x = r; c.alpha_y = r; if (a > 0.0) { let q = sqrt(1.0 - a * 0.9); c.alpha_x = r / q; c.alpha_y = r * q; c.tangent = tangent; if (rotation != 0.0) { c.tangent = rotate_axis(tangent, n, rotation * TAU); } }
  c.film_thickness = max(thickness, 1e-5); c.film_ior = max(film, 1e-5); clamp_alpha(&c); if (distribution == 2u) { c.kind = K_BECKMANN; } let wi = (*hit).incoming; let multi = distribution == 1u;
  if (physical) {
    c.fresnel = 2u; c.c0 = max(base, v3(0.0)); c.c1 = max(edge, v3(0.0)); mf_weigh(&c, wi);
    if (multi) { let f0 = fresnel_conductor(1.0, c.c0, c.c1); preserve_energy(&c, wi, saturate(f82_fss(f0, f82_b(f0, fresnel_conductor(1.0 / 7.0, c.c0, c.c1))))); }
  } else { c.c0 = saturate(base); f82_setup(&c, wi, saturate(edge), multi); }
  push(out, c, mf_flags(&c));
}
fn c_subsurface(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, scale: f32, radius: vec3<f32>, ior: f32, roughness: f32, anisotropy: f32, n: vec3<f32>, kind: u32) {
  add_subsurface(out, hit, kind, spec_normal(hit, node_normal(out, n)), color * w, max(radius * scale, v3(0.0)), color, saturate(roughness), ior, anisotropy);
}
fn c_hair(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, color: vec3<f32>, offset_: f32, ru: f32, rv: f32, tangent: vec3<f32>, has_tangent: bool, transmission: bool) {
  let e = color * w; if (!room(out, e)) { return; } var c = blank(select(K_HAIR_R, K_HAIR_T, transmission), e, spec_normal(hit, (*out).normal)); c.param = -offset_;
  c.alpha_x = clamp(ru, 0.001, 1.0); c.alpha_y = clamp(rv, 0.001, 1.0); if (has_tangent) { c.tangent = unit(tangent); } else if (((*hit).flags & F_CURVE) == 0u) { c.tangent = unit((*hit).dpdv); c.param = 0.0; } else { c.tangent = unit((*hit).dpdu); }
  push(out, c, select(3u, 7u, transmission));
}
// How strongly the strand absorbs. mode: 0 absorption, 1 melanin, 2 colour.
fn n_hair_sigma(mode: u32, color: vec3<f32>, melanin0: f32, redness: f32, tint: vec3<f32>, absorption: vec3<f32>, radial: f32, random_color: f32, random: f32) -> vec3<f32> {
  if (mode == 0u) { return absorption; } let k = hair_roughness_scale(radial);
  if (mode == 2u) { let s = log(max(color, v3(1e-38))) / k; return s * s; }
  let m = -log(max(1.0 - melanin0 * (1.0 + 2.0 * (random - 0.5) * saturate(random_color)), 0.0001)); let t = log(max(tint, v3(1e-38))) / k;
  return m * (1.0 - redness) * vec3<f32>(0.506, 0.841, 1.653) + m * redness * vec3<f32>(0.343, 0.733, 1.924) + t * t;
}
fn pow20(a: f32) -> f32 { let b = a * a; let c = b * b; let d = c * c; return d * d * c; }
fn c_hair_chiang(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, sigma: vec3<f32>, roughness: f32, radial: f32, coat: f32, ior: f32, offset_: f32) {
  if (!room(out, v3(w))) { return; } var c = blank(K_CHIANG, v3(w), v3(0.0)); let v = clamp(roughness, 0.001, 1.0); let s = clamp(radial, 0.001, 1.0); let m = clamp((1.0 - saturate(coat)) * v, 0.001, 1.0);
  c.alpha_x = sqr(0.726 * v + 0.812 * v * v + 3.7 * pow20(v)); c.alpha_y = (0.265 * s + 1.194 * s * s + 5.372 * pow20(s) * s * s) * 0.626657069; c.energy_scale = sqr(0.726 * m + 0.812 * m * m + 3.7 * pow20(m));
  let x = safe_normalize((*hit).dpdu); let y = safe_normalize(cross(x, (*hit).incoming)); let z = safe_normalize(cross(x, y)); c.tangent = x; c.normal = y; c.c0 = sigma; c.ior = ior; c.param = -offset_;
  if (((*hit).flags & F_CURVE) != 0u) { c.extra = -(*hit).v; } else { c.extra = clamp(dot(cross((*hit).ng, x), z), -1.0, 1.0); } push(out, c, 7u);
}
fn c_hair_huang(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, sigma: vec3<f32>, roughness: f32, ior: f32, offset_: f32, aspect: f32, lobes: vec3<f32>, thickness: f32) {
  let l = max(lobes, v3(0.0)); if (!room(out, v3(w)) || is_zero3(l)) { return; } var c = blank(K_HUANG, v3(w), v3(0.0)); let wi = (*hit).incoming; let du = (*hit).dpdu; let curve = ((*hit).flags & F_CURVE) != 0u;
  let y = safe_normalize(du); var x = safe_normalize(cross(du, wi)); c.extra = select(-dot(x, (*out).normal), -(*hit).v, curve); c.alpha_x = clamp(roughness, 0.001, 1.0); c.alpha_y = aspect; c.param = -offset_; c.ior = ior; c.c0 = sigma; c.c1 = l; c.film_ior = 1.0;
  if (curve && ((*hit).flags & 1u) != 0u && thickness > 0.0) { c.film_ior = 0.5 * (sqrt(dot((*hit).dpdx, (*hit).dpdx)) + sqrt(dot((*hit).dpdy, (*hit).dpdy))) / thickness; }
  if (aspect != 1.0 && curve) {
    let n = safe_normalize((*hit).ng); x = safe_normalize(cross(du, safe_normalize(cross(n, du))));
    if (aspect > 1.0) { c.alpha_y = 1.0 / aspect; x = safe_normalize(cross(safe_normalize(cross(du, x)), du)); }
  }
  if (is_zero3(x)) { let f = frame(y); x = f.y; c.c2 = f.x; } else { c.c2 = safe_normalize(cross(x, du)); }
  c.normal = x; c.tangent = y; c.c3 = to_local3(wi, x, y, c.c2); let i = c.c3; c.film_thickness = sqrt(1.0 - (1.0 - c.alpha_y * c.alpha_y) * safe_div(i.x * i.x, i.x * i.x + i.z * i.z));
  if (abs(c.extra) >= c.film_thickness) { add_transparent(out, hit, c.weight); return; } push(out, c, 7u);
}

// Principled, in Cycles' order. The first call does alpha, sheen, coat and emission and returns what is left for the base.
fn principled_top(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, n: vec3<f32>, alpha0: f32, sheen_weight0: f32, sheen_roughness: f32, sheen_tint: vec3<f32>,
  coat_weight0: f32, coat_roughness: f32, coat_ior0: f32, coat_tint0: vec3<f32>, coat_n: vec3<f32>, emission: vec3<f32>) -> vec3<f32> {
  var left = v3(w); let alpha = saturate(alpha0); if (alpha < 1.0) { add_transparent(out, hit, left * (1.0 - alpha)); left *= alpha; }
  let coat_weight = max(coat_weight0, 0.0); let sheen_weight = max(sheen_weight0, 0.0); let cn = node_normal(out, coat_n);
  if (sheen_weight > WEIGHT_CUTOFF) {
    let used = add_sheen(out, hit, safe_normalize(lerp3(n, cn, saturate(coat_weight))), sheen_weight * max(sheen_tint, v3(0.0)) * left, saturate(sheen_roughness)); if (!is_zero3(used)) { left = layer_under(used, left); }
  }
  if (coat_weight > WEIGHT_CUTOFF) {
    let wi = (*hit).incoming; let ior = max(coat_ior0, 1.0); let vn = spec_normal(hit, cn); let tint = max(coat_tint0, v3(0.0));
    if (((*hit).flags & NO_REFL) == 0u && room(out, coat_weight * left)) {
      var c = blank(K_GGX, coat_weight * left, vn); c.ior = ior; c.alpha_x = sqr(saturate(coat_roughness)); c.alpha_y = c.alpha_x; c.fresnel = 1u;
      mf_weigh(&c, wi); preserve_energy(&c, wi, v3(dielectric_fss(ior))); left = layer_under(c.weight * microfacet_albedo(&c, wi, true, false), left); push(out, c, mf_flags(&c));
    }
    if (!eq3(tint, v3(1.0))) {
      let mu = dot(wi, vn); let d = 1.0 / sqrt(1.0 - sqr(1.0 / ior) * (1.0 - mu * mu));
      left *= lerp3(v3(1.0), vec3<f32>(safe_pow(tint.x, d), safe_pow(tint.y, d), safe_pow(tint.z, d)), coat_weight);
    }
  }
  if (!is_zero3(emission)) { (*out).emission += emission * left; (*out).flags |= 32u; }
  return left;
}
// opts: bit 0 multiscatter GGX, bits 8.. subsurface kind.
fn c_principled(out: ptr<function, Closures>, hit: ptr<function, Hit>, w: f32, base0: vec3<f32>, metallic0: f32, roughness0: f32, ior0: f32, alpha: f32, n0: vec3<f32>, thin_wall: f32, diffuse_roughness0: f32,
  ss_weight0: f32, ss_radius: vec3<f32>, ss_scale: f32, ss_ior: f32, ss_aniso: f32, level0: f32, spec_tint0: vec3<f32>, aniso0: f32, rotation: f32, tangent: vec3<f32>, trans0: f32,
  coat_weight: f32, coat_roughness: f32, coat_ior: f32, coat_tint: vec3<f32>, coat_n: vec3<f32>, sheen_weight: f32, sheen_roughness: f32, sheen_tint: vec3<f32>, emission: vec3<f32>, strength: f32,
  thickness: f32, film0: f32, opts: u32) {
  if (w == 0.0) { return; } let n = node_normal(out, n0); let wi = (*hit).incoming; let fl = (*hit).flags; let refl = (fl & NO_REFL) == 0u; let refr = (fl & NO_REFR) == 0u; let multi = (opts & 1u) != 0u;
  var left = principled_top(out, hit, w, n, alpha, sheen_weight, sheen_roughness, sheen_tint, coat_weight, coat_roughness, coat_ior, coat_tint, coat_n, emission * strength);
  let base = max(base0, v3(0.0)); let cb = min(base, v3(1.0)); let ior = max(ior0, 1e-5); let r = sqr(saturate(roughness0)); let vn = spec_normal(hit, n); let an = saturate(aniso0); let tint = max(spec_tint0, v3(0.0));
  let film = select(0.0, max(film0, 1e-5), thickness > FILM_CUTOFF); var ax = r; var ay = r; var t = v3(0.0); let thin = thin_wall != 0.0;
  if (an > 0.0) { let q = sqrt(1.0 - an * 0.9); ax /= q; ay *= q; t = tangent; if (rotation != 0.0) { t = rotate_axis(t, n, rotation * TAU); } }
  let metallic = saturate(metallic0);
  if (metallic > WEIGHT_CUTOFF) {
    if (refl && room(out, metallic * left)) {
      var c = blank(K_GGX, metallic * left, vn); c.tangent = t; c.alpha_x = ax; c.alpha_y = ay; clamp_alpha(&c); c.c0 = cb; c.film_thickness = thickness; c.film_ior = film;
      f82_setup(&c, wi, min(tint, v3(1.0)), multi); push(out, c, mf_flags(&c));
    }
    left *= 1.0 - metallic;
  }
  let trans = saturate(trans0);
  if (trans > WEIGHT_CUTOFF) {
    if (thin && (refl || refr)) {
      let s = thin_sheet(refl, refr, tint, cb, thickness, film, ior, dot(vn, wi));
      if (!is_zero3(s.r) && room(out, s.r * trans * left)) { var c = blank(K_GGX, s.r * trans * left, vn); c.alpha_x = r; c.alpha_y = r; preserve_energy(&c, wi, tint); push(out, c, mf_flags(&c)); }
      let tw = s.t * trans * left; let tr = saturate(r * sqrt(3.4 * (ior - 1.0) * sqr(ior - 0.5) / (ior * ior * ior)));
      if (!is_zero3(s.t)) {
        if ((fl & 1u) == 0u && tr * tr <= 2e-10) { add_transparent(out, hit, tw); }
        else if (room(out, tw)) { var c = blank(K_THIN_GLASS, tw, -vn); c.alpha_x = tr; c.alpha_y = tr; preserve_energy(&c, mirror(wi, vn), v3(1.0)); push(out, c, mf_flags(&c)); }
      }
    } else if ((refl || refr) && room(out, trans * left)) {
      let back = (fl & F_BACK) != 0u; var c = blank(K_GGX_GLASS, trans * left, vn); c.alpha_x = r; c.alpha_y = r; c.ior = select(ior, 1.0 / ior, back); c.film_thickness = thickness; c.film_ior = film; if (back) { c.film_ior /= ior; }
      if (refl) { c.c2 = v3(1.0); } if (refr) { c.c3 = sqrt(cb); } c.c0 = f0_of_ior(ior) * tint; c.c1 = v3(1.0); c.param = -ior; schlick_setup(&c, wi, multi); push(out, c, mf_flags(&c));
    }
    left *= 1.0 - trans;
  }
  let level = max(level0, 0.0); var eta = ior; var f0 = f0_of_ior(eta); if (level != 0.5) { f0 *= 2.0 * level; eta = ior_of_f0(f0); if (ior < 1.0) { eta = 1.0 / eta; } }
  if (refl && (eta != 1.0 || thickness > 0.1) && room(out, left)) {
    var c = blank(K_GGX, left, vn); c.ior = eta; c.tangent = t; c.alpha_x = ax; c.alpha_y = ay; clamp_alpha(&c); c.c0 = f0 * tint; c.c1 = v3(1.0); c.param = -eta; c.c2 = v3(1.0); c.film_thickness = thickness; c.film_ior = film;
    schlick_setup(&c, wi, multi); left = layer_under(c.weight * microfacet_albedo(&c, wi, true, false), left); push(out, c, mf_flags(&c));
  }
  let ss = saturate(ss_weight0); let dr = saturate(diffuse_roughness0); var ss_used = ss;
  if (ss > WEIGHT_CUTOFF) {
    let sw = cb * ss * left;
    if (thin) {
      let a = saturate(0.5 * (1.0 - ss_aniso)) * sw; let b = saturate(0.5 * (1.0 + ss_aniso)) * sw; add_diffuse(out, hit, n, a, dr, cb);
      if (dr < 1e-5) { add_translucent(out, n, b); } else if (room(out, b)) { var c = blank(K_ROUGH_TRANSLUCENT, b, -n); oren_setup(&c, cb, dot(n, wi), dr); push(out, c, 7u); }
    } else { let kind = opts >> 8u; add_subsurface(out, hit, kind, vn, sw, max(ss_radius * ss_scale, v3(0.0)), cb, r, select(eta, ss_ior, kind == 42u), ss_aniso); }
  }
  add_diffuse(out, hit, n, base * (1.0 - ss_used) * left, dr, base);
}
