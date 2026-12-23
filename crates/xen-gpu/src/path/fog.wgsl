// Light in volumes, with the scene's volume programs: null-scattering tracking with local majorants, lamps lit by distance and
// equiangularly, transmittance by telescoping. The same as xen-render's volume.rs, ported from Cycles' kernel/integrator/shade_volume.h (Apache-2.0).
const D_FOG_LIGHT: u32 = 15u; const D_FOG_AIM: u32 = 16u; const D_FOG_SCATTER: u32 = 17u;
// The scene's programs are called from as few places as can be: drivers copy them to each, and compiling them is what takes long.
const FAR_AWAY: f32 = 1e29;
var<private> closure_at: u32; var<private> closure_keep: bool; var<private> fog_count: u32; var<private> fog_sum: vec3<f32>; var<private> fog_slot: u32;
struct Coef { t: vec3<f32>, s: vec3<f32>, e: vec3<f32> }  // extinction, scattering, emission a metre
fn expm1(x: f32) -> f32 { if (abs(x) < 0.4) { return x * (1.0 + x * (0.5 + x * (1.0 / 6.0 + x * (1.0 / 24.0 + x * (1.0 / 120.0 + x * (1.0 / 720.0 + x / 5040.0)))))); } return exp(x) - 1.0; }
fn ln1p(x: f32) -> f32 { if (abs(x) < 0.4) { let z = x / (2.0 + x); let q = z * z; return 2.0 * z * (1.0 + q * (1.0 / 3.0 + q * (0.2 + q * (1.0 / 7.0 + q * (1.0 / 9.0 + q / 11.0))))); } return log(1.0 + x); }
fn even3(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return select(a / select(b, vec3<f32>(1.0), b == vec3<f32>(0.0)), vec3<f32>(0.0), b == vec3<f32>(0.0)); }
fn fog_hit(p: vec3<f32>, d: vec3<f32>) -> Hit { let f = r_ortho(-d); var h: Hit; h.position = p; h.normal = -d; h.ng = -d; h.incoming = -d; h.dpdu = f.a; h.dpdv = f.b; h.instance = NONE; h.prim = NONE; return h; }
// One medium at a point. With `closure_keep` its phase functions go behind the `fog_count` that are in `lobes` already.
fn fog_one(m: u32, h: ptr<function, Hit>) -> Coef {
  let a = m_at(m); let s = shaders[words[a]]; let k = w_f(a + 4u); (*h).instance = words[a + 1u]; now_medium = m; now.sources = words[a + 2u]; now.attribute_base = s.bases.z; closure_at = lobe_at(fog_slot, fog_count); fog_sum = vec3<f32>(0.0);
  var c: Closures; c.normal = (*h).normal; xen_eval(s.function, s.bases, h, &c);
  if (closure_keep) { let n = min(fog_count + c.count, P.lobes); if (k != 1.0) { for (var i = fog_count; i < n; i++) { lobes[lobe_at(fog_slot, i)].sample_weight *= k; } } fog_count = n; }
  return Coef(max(r_finite(c.transparent * k), vec3<f32>(0.0)), r_finite(fog_sum * k), r_finite(c.emission * k));
}
fn fog_shown(m: u32) -> bool { let i = words[m_at(m) + 1u]; return i == NONE || (insts[i].visible & SEE_SHADOW) != 0u; }
fn fog_varies(m: u32) -> bool { if (!VARIES) { return false; } if (!EVEN) { return true; } return (words[m_at(m) + 3u] & 1u) != 0u; }
// All media of the stack; `which`: 0 all, 1 those that vary, 2 those that do not; `shade`: only those that cast shadows.
fn fog_coefs(h: ptr<function, Hit>, which: u32, shade: bool, keep: bool) -> Coef {
  var o: Coef; fog_count = 0u; closure_keep = keep; for (var k = 0u; k < 8u && st[k] != NONE; k++) { let m = st[k]; if ((which == 1u && !fog_varies(m)) || (which == 2u && fog_varies(m)) || (shade && !fog_shown(m))) { continue; } let c = fog_one(m, h); o.t += c.t; o.s += c.s; o.e += c.e; } return o;
}
fn fog_phase(x: f32) -> f32 { var v = 0.0; var w = 0.0; for (var k = 0u; k < fog_count; k++) { var l = lobes[lobe_at(fog_slot, k)]; v += l.sample_weight * xen_phase_eval(&l, x); w += l.sample_weight; } return select(0.0, v / w, w > 0.0); }
// Cosine of the turn, and its density; a density of zero: none.
fn fog_bend(u: f32, pick: f32) -> vec2<f32> {
  var all_ = 0.0; for (var k = 0u; k < fog_count; k++) { all_ += lobes[lobe_at(fog_slot, k)].sample_weight; } if (!(all_ > 0.0)) { return vec2<f32>(0.0); } let r = clamp(pick, 0.0, 1.0) * all_; var before = 0.0; var i = 0u;
  for (var k = 0u; k < fog_count; k++) { let w = lobes[lobe_at(fog_slot, k)].sample_weight; if (w <= 0.0) { continue; } i = k; before += w; if (r < before) { break; } } var l = lobes[lobe_at(fog_slot, i)]; let c = xen_phase_cos(&l, u); return vec2<f32>(c, fog_phase(c));
}

// Ways through the cells of the media that vary: stretches with their joint bounds.
struct Walk { o: vec3<f32>, end: f32, d: vec3<f32>, m: u32, range: vec2<f32> }
var<private> walks: array<Walk, 8>; var<private> walk_count: u32; var<private> way: vec2<f32>;
fn walk_go(k: u32, t: f32) {
  let w = walks[k]; let a = m_at(w.m); let q = w.o + w.d * t; let n = vec3<i32>(vec3<u32>(words[a + 12u], words[a + 13u], words[a + 14u])); let lim = vec3<f32>(n); var near = -R_INF; var far = R_INF; let outside = w_v2(a + 16u);
  for (var j = 0u; j < 3u; j++) { if (w.d[j] == 0.0) { if (q[j] < 0.0 || q[j] >= lim[j]) { near = R_INF; } } else { let x = (0.0 - w.o[j]) / w.d[j]; let y = (lim[j] - w.o[j]) / w.d[j]; near = max(near, min(x, y)); far = min(far, max(x, y)); } }
  if (near >= far || t >= far) { walks[k].range = outside; walks[k].end = R_INF; return; } if (t < near) { walks[k].range = outside; walks[k].end = near; return; }
  var i = vec3<i32>(0); var end = R_INF;
  for (var j = 0u; j < 3u; j++) { let o = w.o[j]; let d = w.d[j]; let up = select(0, 1, d > 0.0); var c = clamp(i32(floor(q[j])), 0, n[j] - 1); if (d != 0.0) { var x = (f32(c + up) - o) / d; if (x <= t) { let next = c + select(-1, 1, d > 0.0); if (next >= 0 && next < n[j]) { c = next; } x = (f32(c + up) - o) / d; } if (x > t) { end = min(end, x); } } i[j] = c; }
  walks[k].range = w_v2(words[a + 15u] + 2u * u32((i.z * n.y + i.y) * n.x + i.x)); walks[k].end = select(end, r_next(t), end >= FAR_AWAY);
}
fn march_begin(r: Ray, shade: bool) {
  walk_count = 0u; way = vec2<f32>(r.tmin, r.tmax);
  for (var k = 0u; k < 8u && st[k] != NONE; k++) { let m = st[k]; if (!fog_varies(m) || (shade && !fog_shown(m))) { continue; } let a = m_at(m); var o = r.o; var d = r.d; if (words[a + 1u] != NONE) { var i = inst_of(words[a + 1u]); o = i_lpoint(&i, o); d = i_lvector(&i, d); } walks[walk_count] = Walk((o - w_v3(a + 6u)) * w_v3(a + 9u), r.tmin, d * w_v3(a + 9u), m, vec2<f32>(0.0)); walk_count += 1u; }
}
// Start and end, lowest and highest extinction; an end below the start: none left.
fn march() -> vec4<f32> {
  if (way.x >= way.y) { return vec4<f32>(1.0, 0.0, 0.0, 0.0); } let a = way.x; var b = way.y; var r = vec2<f32>(0.0);
  for (var k = 0u; k < walk_count; k++) { if (walks[k].end <= a) { walk_go(k, a); } b = min(b, walks[k].end); r += walks[k].range; } way.x = b; return vec4<f32>(a, b, r);
}

// Light that gets through along `r`. An estimate where the media vary (without bias: Kettunen and others 2021).
fn fog_fade(r: Ray, h: ptr<function, Hit>, rng: Rng) -> vec3<f32> {
  var t = vec3<f32>(1.0); let len = r.tmax - r.tmin; if (!(len > 0.0)) { return t; } if (EVEN) { (*h).position = r.o; let c = fog_coefs(h, 2u, true, false); t = select(exp(-c.t * len), vec3<f32>(1.0), c.t == vec3<f32>(0.0)); if (all(t == vec3<f32>(0.0))) { return t; } } if (!VARIES) { return t; }
  march_begin(r, true); if (walk_count == 0u) { return t; } var q = r_scramble(rng, 0x8647ace4u); var from_ = r.tmin; var lo = R_INF; var hi = 0.0;
  // Whole stretches of about one step each.
  loop {
    let s = march(); if (s.y < s.x) { break; } lo = min(lo, s.z); hi = max(hi, s.w); let range = hi - lo; let last = s.y >= r.tmax; if (!last && range * (s.y - from_) < 1.0) { continue; }
    if (hi != 0.0) { if (s.y >= FAR_AWAY) { return vec3<f32>(0.0); } t *= fog_stretch(r, from_, s.y, range, h, q); if (r_max3(abs(t)) < 1e-6) { return vec3<f32>(0.0); } q.offset += BOUNCE_SETS; } from_ = s.y; lo = R_INF; hi = 0.0; if (last) { break; }
  } return t;
}
fn fog_stretch(r: Ray, a: f32, b: f32, range: f32, h: ptr<function, Hit>, q: Rng) -> vec3<f32> {
  let len = b - a; let k = clamp(u32(round(range * len)), 1u, 1024u); let r2 = r_get2(q, D_FADE); var e = 0u; var u = r2.x; var pmf = 0.9;
  // How far the correction goes: 2^n estimates with chance 0.9 * 0.1^n.
  if (range > 0.0) { while (u >= 0.9 && e < 4u) { u = (u - 0.9) / 0.1; e += 1u; pmf *= 0.1; } if (e == 4u) { pmf = 1e-4; } } let n = 1u << e; let count = n * k; let step = len / f32(count); var parts: array<vec3<f32>, 16>;
  for (var i = 0u; i < count; i++) { (*h).position = r.o + r.d * min(a + (r2.y + f32(i)) * step, b); parts[i % n] += fog_coefs(h, 1u, true, false).t; }
  var all_ = vec3<f32>(0.0); var odd = vec3<f32>(0.0); var mean = vec3<f32>(0.0); for (var i = 0u; i < n; i++) { all_ += parts[i]; if ((i & 1u) != 0u) { odd += parts[i]; } mean += exp(-parts[i] * (step * f32(n))); }
  let whole = exp(-all_ * step); if (n == 1u) { return whole; } return mean / f32(n) + (whole - (exp(-(all_ - odd) * (step * 2.0)) + exp(-odd * (step * 2.0))) * 0.5) / pmf;
}

// Equiangular sampling (Kulla and Fajardo 2012).
struct Fan { delta: f32, dist: f32, a: f32, b: f32, lo: f32, hi: f32 }  // dist 0: none
fn fan_new(r: Ray, lo: f32, hi: f32, c: vec3<f32>) -> Fan { let delta = dot(c - r.o, r.d); let dist = length(c - r.o - r.d * delta); if (!(dist > 0.0) || dist >= FAR_AWAY) { return Fan(0.0, 0.0, 0.0, 0.0, 0.0, 0.0); } return Fan(delta, dist, atan2(lo - delta, dist), atan2(hi - delta, dist), lo, hi); }
fn fan_sample(f: Fan, u: f32) -> vec2<f32> { let w = f.b - f.a; if (w < 1e-6) { if (f.hi < FAR_AWAY && f.hi > f.lo) { return vec2<f32>(f.lo + (f.hi - f.lo) * u, 1.0 / (f.hi - f.lo)); } return vec2<f32>(f.lo, 0.0); } let t = f.dist * tan(f.a + (f.b - f.a) * u); return vec2<f32>(clamp(f.delta + t, f.lo, f.hi), f.dist / (w * (f.dist * f.dist + t * t))); }
fn fan_pdf(f: Fan, t0: f32) -> f32 { let w = f.b - f.a; if (w < 1e-6) { if (f.hi > f.lo && f.hi < FAR_AWAY) { return 1.0 / (f.hi - f.lo); } return 0.0; } let t = t0 - f.delta; return f.dist / (w * (f.dist * f.dist + t * t)); }

// The part of a ray that a lamp can light; x > y: none.
fn cone_part(n: vec3<f32>, p: vec3<f32>, d0: vec3<f32>, c2: f32, r: vec2<f32>) -> vec2<f32> {
  let no = vec2<f32>(1.0, 0.0); let k = 1.0 / length(d0); let d = d0 * k; let ad = dot(n, d); let ap = dot(n, p); let a = ad * ad - c2; let b = 2.0 * (ad * ap - c2 * dot(d, p)); let c = ap * ap - c2 * dot(p, p); var t0: f32; var t1: f32;
  if (abs(a) < 1e-12) { if (b == 0.0) { return no; } t0 = -c / b; t1 = t0; } else { var q = b * b - 4.0 * a * c; if (q < 0.0) { return no; } q = -0.5 * (b + select(sqrt(q), -sqrt(q), b < 0.0)); let x = q / a; var y = x; if (q != 0.0) { y = c / q; } t0 = min(x, y); t1 = max(x, y); }
  // Only the half of the double cone ahead of the lamp counts.
  let v0 = ap + t0 * ad > 0.0; let v1 = ap + t1 * ad > 0.0; if (!v0 && !v1) { return no; } if (!v1) { t1 = t0; t0 = -R_INF; } else if (!v0) { t0 = t1; t1 = R_INF; } let o = vec2<f32>(max(r.x, t0 * k), min(r.y, t1 * k)); return select(no, o, o.x < o.y);
}
fn lamp_reach(l: ptr<function, Lamp>, o: vec3<f32>, d: vec3<f32>, r0: vec2<f32>) -> vec2<f32> {
  if ((*l).kind == LAMP_SPOT && (*l).a > 0.02) { let c = (*l).a; let m = mat3x3<f32>((*l).u, (*l).v, (*l).w); let apex = (*l).co - (*l).dir * ((*l).radius / max(r_sqrt(1.0 - c * c), 1e-3)); return cone_part(vec3<f32>(0.0, 0.0, -1.0), m * (o - apex), m * d, c * c, r0); }
  if ((*l).kind != LAMP_AREA) { return r0; } let no = vec2<f32>(1.0, 0.0); let n = (*l).dir; let p = o - (*l).co; let a = dot(n, p); let b = dot(n, d); var r = r0;
  if (b == 0.0) { if (!(a > 0.0)) { return no; } } else { if (b > 0.0) { r.x = max(r.x, -a / b); } else { r.y = min(r.y, -a / b); } if (!(r.x < r.y)) { return no; } }
  let th = (*l).a; if (th > 50.0 || th < 1e-3) { return r; } var big = 0.5 * length(vec2<f32>((*l).lu, (*l).lv)); if (((*l).flags & LAMP_ROUND) != 0u) { big = 0.5 * max((*l).lu, (*l).lv); } return cone_part(n, p + n * (big / th), d, 1.0 / (1.0 + th * th), r);
}
// A light for a stretch of a ray: nearer to it, more likely.
fn along_weight(i: u32, r: Ray) -> f32 { let n = nodes[i]; let c = (n.lo + n.hi) * 0.5; let near = dot(c - r.o, r.d); let h = length(c - r.o - r.d * near); let w = atan2(r.tmax - near, h) - atan2(r.tmin - near, h); return n.power * max(w, 1e-6) / max(max(h, length(n.hi - n.lo) * 0.25), 1e-10); }
fn pick_along(r: Ray, u0: f32) -> Pick {
  let no = Pick(NONE, 0.0); var near = 0.0; if (P.node_count != 0u) { near = along_weight(0u, r); } let len = select(r.tmax - r.tmin, 1.0, r.tmax >= FAR_AWAY); var far = 0.0; for (var i = 0u; i < P.distant_count; i++) { far += distants[i].irradiance * len; } let all_ = near + far; if (!(all_ > 0.0) || !r_ok(all_)) { return no; }
  var x = u0 * all_; if (x >= near) { x -= near; if (P.distant_count == 0u) { return no; } var i = 0u; for (; i + 1u < P.distant_count; i++) { x -= distants[i].irradiance * len; if (x <= 0.0) { break; } } return Pick(DISTANT + i, distants[i].irradiance * len / all_); }
  var u = x / near; var i = 0u; var pdf = near / all_; for (var n = 0u; n < 4096u; n++) { let kid = nodes[i].kid; if ((kid >> 31u) == 1u) { return Pick(kid & 0x7fffffffu, pdf); } let a = along_weight(kid, r); let b = along_weight(kid + 1u, r); var l = 0.5; if (a + b > 0.0) { l = a / (a + b); } if (u < l) { i = kid; u /= l; pdf *= l; } else { i = kid + 1u; u = (u - l) / max(1.0 - l, 1e-20); pdf *= 1.0 - l; } } return no;
}
struct Source { what: u32, chance: f32, lo: f32, hi: f32, fan: Fan }  // what NONE: none
fn fog_source(rng: Rng, r: Ray, aimed: bool) -> Source {
  var o = Source(NONE, 0.0, r.tmin, r.tmax, Fan(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)); if (P.node_count + P.distant_count == 0u) { return o; } let q = r_get3(rng, D_FOG_LIGHT); let k = pick_along(r, q.z); if (k.what == NONE || !(k.chance > 0.0)) { return o; } var at: vec3<f32>;
  if (k.what >= DISTANT) { o.what = k.what; o.chance = k.chance; return o; }
  if (k.what < P.local_count) {
    var l = lamps[words[P.local_lamps + k.what]]; if ((l.visible & SEE_VOLUME) == 0u) { return o; } let w = lamp_reach(&l, r.o, r.d, vec2<f32>(r.tmin, r.tmax)); if (!(w.x < w.y)) { return o; } o.lo = w.x; o.hi = w.y; at = l.co;
    if (l.kind == LAMP_AREA) { var e = q.xy - 0.5; if ((l.flags & LAMP_ROUND) != 0u) { e = r_disk(q.xy) * 0.5; } at += l.u * (e.x * l.lu) + l.v * (e.y * l.lv); }
  } else { let t = glows[k.what - P.local_count]; var i = inst_of(t.x); let w = world_tri(&i, t.y); let s = sqrt(q.x); let u = s * (1.0 - q.y); let v = s * q.y; at = w.a * (1.0 - u - v) + w.b * u + w.c * v; }
  o.what = k.what; o.chance = k.chance; if (aimed) { o.fan = fan_new(r, o.lo, o.hi, at); } return o;
}

// Exponential distribution cut off at `len`: distance, and density for each colour.
fn cut_exp(u: f32, s: f32, len: f32) -> f32 { if (s * len < 1e-4) { return select(0.0, u * len, len < FAR_AWAY); } let k = -expm1(-s * len); return min(-ln1p(-u * k) / s, len); }
fn cut_exp_pdf(t: f32, s: vec3<f32>, len: f32) -> vec3<f32> { var o: vec3<f32>; for (var i = 0u; i < 3u; i++) { if (s[i] * len < 1e-4) { o[i] = select(0.0, 1.0 / len, len < FAR_AWAY); } else { o[i] = s[i] * exp(-s[i] * t) / -expm1(-s[i] * len); } } return o; }
fn share(w0: vec3<f32>) -> vec3<f32> { let w = abs(w0); let s = r_sum3(w); if (s > 0.0 && r_ok(s)) { return w / s; } return vec3<f32>(1.0 / 3.0); }
fn channel(w: vec3<f32>, u: ptr<function, f32>) -> u32 { for (var i = 0u; i < 2u; i++) { if (*u < w[i]) { *u /= w[i]; return i; } *u = (*u - w[i]) / max(1.0 - w[i], 1e-20); } return 2u; }
fn faded(s: vec3<f32>, len: f32) -> vec3<f32> { var o: vec3<f32>; for (var i = 0u; i < 3u; i++) { if (s[i] == 0.0) { o[i] = select(0.0, len, len < FAR_AWAY); } else if (s[i] * len < 1e-4) { o[i] = len * (1.0 - 0.5 * s[i] * len); } else { o[i] = -expm1(-s[i] * len) / s[i]; } } return o; }
fn albedo_of(c: Coef, none: f32) -> vec3<f32> { return select(vec3<f32>(none), c.s / select(vec3<f32>(1.0), c.t, c.t > vec3<f32>(0.0)), c.t > vec3<f32>(0.0)); }

// What a stretch does to a path: 0 passed, 1 scattered at `at`, 2 ended; and the point that is lit (`lit_t` < 0: none). With `fan_m` >= 0 `lit` is only what
// arrives there, by a way with the density `fan_d` and the majorant `fan_m`.
struct Fogged { event: u32, at: f32, thr: vec3<f32>, lit_t: f32, lit: vec3<f32>, fan_d: f32, fan_m: f32 }
struct Aim { fan: bool, t: f32, pdf: f32, mis: bool }
fn glow_in(p: ptr<function, Path>, slot: u32, e: vec3<f32>) { if (all(e == vec3<f32>(0.0))) { return; } let l = p_add(p, slot, e, (*p).bounce <= 1u); p_book(p, slot, l, false, 0xffffu | (words[m_at(st[0]) + 5u] << 16u)); }
// The denoiser sees a volume as a surface of its scattering colour.
fn fog_features(p: ptr<function, Path>, slot: u32, albedo: vec3<f32>) { if (p_has(p, F_FEATURES)) { if (P.extra != 0u) { guides[slot].albedo += r_finite((*p).feature * albedo); } (*p).flags &= ~F_FEATURES; paths[slot].flags = (*p).flags; } }
fn fog_even(p: ptr<function, Path>, slot: u32, r: Ray, src: Source, through: bool, aim: Aim, h: ptr<function, Hit>, q: vec3<f32>, rng: Rng) -> Fogged {
  let len = r.tmax - r.tmin; let c = fog_coefs(h, 0u, false, true); let start = (*p).thr; if (any(c.e != vec3<f32>(0.0))) { glow_in(p, slot, start * c.e * select(faded(c.t, len), vec3<f32>(0.0), c.e == vec3<f32>(0.0))); }
  let none = c.t == vec3<f32>(0.0); let tr = select(exp(-c.t * len), vec3<f32>(1.0), none); var o = Fogged(0u, 0.0, start * tr, -1.0, vec3<f32>(0.0), 0.0, -1.0); if (through || all(c.s == vec3<f32>(0.0))) { if (r_max3(abs(o.thr)) < 1e-6) { o.event = 2u; } return o; }
  let albedo = min(albedo_of(c, 0.0), vec3<f32>(1.0));
  if (src.what != NONE) {
    // The density by distance is the same whichever way the point was found.
    let by = share(start * albedo); let skip = src.lo - r.tmin; let part = src.hi - src.lo; var x: f32; var k = 0.0;
    if (aim.fan) { x = aim.t - r.tmin; if (aim.pdf > 1e-8) { k = 1.0; if (aim.mis) { k = 2.0 * r_power(aim.pdf, dot(cut_exp_pdf(x - skip, c.t, part), by)); } k /= aim.pdf; } }
    else { var u = q.x; let i = channel(by, &u); x = skip + cut_exp(u, c.t[i], part); let pdf = dot(cut_exp_pdf(x - skip, c.t, part), by); if (pdf > 0.0) { k = 1.0 / pdf; if (src.fan.dist > 0.0) { k *= 2.0 * r_power(pdf, fan_pdf(src.fan, r.tmin + x)); } } }
    let l = start * c.s * select(exp(-c.t * x), vec3<f32>(1.0), none) * (k / (*p).keep); if (any(l != vec3<f32>(0.0)) && r_ok3(l)) { o.lit_t = r.tmin + x; o.lit = l; }
  }
  let sc = albedo * (vec3<f32>(1.0) - tr); let ps = abs(start); let chance = r_sum3(ps * sc) / max(r_sum3(ps * (sc + tr)), 1e-30); let u = r_get3(rng, D_FOG_SCATTER);
  if (u.x < chance) {
    let w = share(ps * sc); var uy = u.y; let i = channel(w, &uy); let x = cut_exp(uy, c.t[i], len); let pdf = dot(cut_exp_pdf(x, c.t, len), w) * chance; if (!(pdf > 0.0)) { o.event = 2u; return o; }
    fog_features(p, slot, sc); o.thr = start * c.s * select(exp(-c.t * x), vec3<f32>(1.0), none) / (pdf * (*p).keep); o.at = r.tmin + x; o.event = 1u;
  } else { o.thr = start * tr / (1.0 - chance); if (r_max3(abs(o.thr)) == 0.0) { o.event = 2u; } } return o;
}
fn fog_uneven(p: ptr<function, Path>, slot: u32, r: Ray, src: Source, through: bool, aim: Aim, h: ptr<function, Hit>, rng: Rng) -> Fogged {
  var top = 0.0; if (EVEN) { let c = fog_coefs(h, 2u, false, false); top = max(r_max3(c.t), r_max3(c.e)); } march_begin(r, false); var q = r_scramble(rng, 0x3c6ef372u); let begin = r_max3(abs((*p).thr)); var thr = (*p).thr; var trans = 1.0; var glow = vec3<f32>(0.0); var albedo = vec3<f32>(0.0);
  var o = Fogged(0u, 0.0, vec3<f32>(0.0), -1.0, vec3<f32>(0.0), 0.0, -1.0); var scattered = false; var dead = false; var met = false; var fan_l = vec3<f32>(0.0); var fan_d = 0.0; var fan_m = 0.0; var waiting = aim.fan && aim.pdf > 1e-8 && aim.mis; var u = r_get3(q, D_FOG_AIM); var depth = -log(1.0 - u.x); var steps = 0u; var stop = false;
  while (!stop) {
    let w = march(); if (w.y < w.x) { break; } let b = w.y; let m = w.w + top; var at = w.x; if (m == 0.0) { if (waiting && aim.t < b) { waiting = false; } if (scattered && !waiting) { break; } continue; }
    loop {
      let next = at + depth / m; if (waiting && aim.t < min(next, b)) { waiting = false; met = true; fan_l = thr * trans; fan_d = trans * m; fan_m = m; if (scattered) { stop = true; break; } }
      if (next >= b) { depth = max(depth - (b - at) * m, 0.0); break; } at = next; steps += 1u; if (steps > 4096u) { dead = true; stop = true; break; }
      // Little is left: go on with a chance only.
      let left = r_max3(abs(thr)) / max(begin, 1e-30); if (left < 0.05) { let k = left * 20.0; if (u.z >= k) { dead = true; stop = true; break; } thr /= k; }
      (*h).position = r.o + r.d * at; let c = fog_coefs(h, 0u, false, false); let null_ = vec3<f32>(m) - c.t; thr /= m; if (!scattered) { glow += thr * c.e; }
      if (all(c.s == vec3<f32>(0.0)) || through) { thr *= null_; }
      else {
        if (!scattered) { albedo += thr * c.s; }
        // Which colour decides: those that scatter much and still matter.
        let ps = clamp(dot(even3(c.s, c.s + abs(null_)), share(albedo_of(c, 1.0) * thr)), 0.0, 1.0);
        if (!scattered && u.y < ps) {
          scattered = true; o.at = at; o.thr = thr * c.s / ps; if (!aim.fan && src.what != NONE) { o.lit_t = at; o.lit = o.thr; if (src.fan.dist > 0.0) { o.lit *= 2.0 * r_power(trans * ps * m, fan_pdf(src.fan, at)); } }
          if (!waiting) { stop = true; break; }
        }
        if (ps < 1.0) { thr *= null_ / (1.0 - ps); } else { thr = vec3<f32>(0.0); } trans *= 1.0 - ps;
      }
      if (all(thr == vec3<f32>(0.0))) { dead = true; stop = true; break; } q.offset += BOUNCE_SETS; u = r_get3(q, D_FOG_AIM); depth = -log(1.0 - u.x);
    }
  }
  glow_in(p, slot, glow);
  if (aim.fan && aim.pdf > 1e-8 && !through) {
    // What arrives there: from the way just gone, or worked out on its own.
    if (EQUIANGULAR && !aim.mis) { var g = fog_hit(r.o, r.d); g.flags = 2u; g.ray_depth = (*h).ray_depth + 1u; g.diffuse_depth = (*h).diffuse_depth; g.glossy_depth = (*h).glossy_depth; g.transmission_depth = (*h).transmission_depth; g.transparent_depth = (*h).transparent_depth; fan_l = (*p).thr * fog_fade(Ray(r.o, r.tmin, r.d, aim.t), &g, rng); met = true; }
    if (met) { o.lit_t = aim.t; o.lit = fan_l; o.fan_d = fan_d; o.fan_m = fan_m; }
  }
  o.lit /= (*p).keep; if (all(o.lit == vec3<f32>(0.0)) || !r_ok3(o.lit)) { o.lit_t = -1.0; }
  if (scattered) { fog_features(p, slot, even3(albedo, (*p).thr)); o.thr /= (*p).keep; o.event = select(2u, 1u, r_ok3(o.thr)); return o; } if (dead || !r_ok3(thr)) { o.event = 2u; return o; } o.thr = thr; return o;
}

// The chosen light as it shines on a point of the volume; `directs` gets it for `fogged`, before its node program has run.
fn fog_lit(p: ptr<function, Path>, slot: u32, r: Ray, l: Fogged, src: Source, h: ptr<function, Hit>, rng: Rng) {
  if (fog_count == 0u || l.lit_t < src.lo || l.lit_t > src.hi) { return; } let at = r.o + r.d * l.lit_t; let u = r_get3(rng, D_LIGHT); let no = vec3<f32>(0.0); var q: Direct; q.lit = vec2<u32>(NONE); q.shader = NONE; q.state = 1u; q.sets = sky_sets(); var pdf = 0.0; var lamp = NONE; var mask = 0u; var meets = true; q.visible = 256u;
  if (src.what >= DISTANT) { let i = src.what - DISTANT; if (i < P.sun_count) { lamp = words[P.suns + i]; } else { let s = env_sample(u.xy); if (s.w <= 0.0) { return; } q.d = s.xyz; q.dist = R_INF; pdf = s.w; q.at = s.xyz; mask = P.sky_visible; q.shader = P.sky_shader; q.light = vec3<f32>(1.0); } }
  else if (src.what < P.local_count) { lamp = words[P.local_lamps + src.what]; }
  else {
    let t = glows[src.what - P.local_count]; var i = inst_of(t.x); if ((i.flags & INST_HIDDEN) != 0u && p_has(p, F_CATCHER_PASS)) { return; } let s = tri_sample(world_tri(&i, t.y), at, u.xy); if (s.pdf <= 0.0) { return; } q.d = s.d; q.dist = s.dist; pdf = s.pdf; q.at = s.p; q.lit = t; q.uv = s.uv; q.sets = i.sets; mask = i.visible;
    let m = words[slot_of(&i, t.y)]; q.light = vec3<f32>(1.0); if ((shaders[m].flags & SH_GLOW) != 0u) { q.light = shaders[m].glow; } else { q.shader = m; }
  }
  if (lamp != NONE) {
    var k = lamps[lamp]; if ((k.flags & LAMP_HIDDEN) != 0u && p_has(p, F_CATCHER_PASS)) { return; } let s = lamp_sample(&k, at, no, true, u.xy); if (s.pdf <= 0.0) { return; } q.d = s.d; q.dist = s.t; pdf = s.pdf; q.at = s.p; q.light = k.strength * s.eval; mask = k.visible; q.shader = k.shader; q.sets = k.sets; q.lit = vec2<u32>(NONE, lamp);
    var sized = k.radius > 0.0; if (k.kind == LAMP_SUN) { sized = k.a > 0.0; } if (k.kind == LAMP_AREA) { sized = k.c > 0.0; } let shadow = (k.flags & LAMP_SHADOW) != 0u; meets = sized && shadow; if (!shadow) { q.visible = 0u; }
  }
  if (sets_shades(q.sets) != NO_SET) { meets = false; } if ((mask & SEE_VOLUME) == 0u || (LINKS && !lit_by(st_object(), sets_lights(q.sets)))) { return; }
  let ph = fog_phase(dot(r.d, q.d)); var k = 1.0; if (meets) { k = r_power(pdf * light_chance(at, no, true, src.what), ph); } q.light *= l.lit * (ph * k / (pdf * src.chance)); if (all(q.light == no) || !r_ok3(q.light)) { return; } (*h).position = at; (*h).instance = NONE; hits[slot] = *h; directs[slot] = q;
}

//#fog
// Takes a path through the volumes it is in, up to the end of its stretch.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_FOG, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); st_load(slot, 0u); fog_slot = slot; directs[slot].state = 0u; directs[slot].shader = NONE; let row = insides[in_at(slot, 5u)]; let r = Ray(p.o, p.tmin, p.d, bitcast<f32>(row.x)); now = Now(p.rng, false, 0.0, NONE, 0u);
  if (r.tmax <= r.tmin) { insides[in_at(slot, 5u)].w = 0u; insides[in_at(slot, 6u)] = bitcast<vec4<u32>>(vec4<f32>(p.thr, 0.0)); return; }
  let through = row.y != 0u || p_has(&p, F_END | F_END_NEXT); var ways = 0u; for (var k = 0u; k < 8u && st[k] != NONE; k++) { ways |= words[m_at(st[k]) + 3u]; } let both = (ways & 6u) == 6u; let equi = (ways & 6u) == 4u;
  var h = fog_hit(r.o, r.d); p_mark(&p, &h); var rng = p.rng; let leg = insides[in_at(slot, 4u)].x; if (leg > 0u) { rng = r_scramble(rng, leg * 0x9e3779b9u); } let q = r_get3(rng, D_FOG_AIM);
  var src = Source(NONE, 0.0, 0.0, 0.0, Fan(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)); if (!through) { src = fog_source(rng, r, equi || both); } var aim = Aim(false, 0.0, 0.0, false); if (src.fan.dist > 0.0 && (equi || (both && q.y < 0.5))) { let f = fan_sample(src.fan, q.x); aim = Aim(true, f.x, f.y, both); }
  var o: Fogged; let varies = VARIES && (!EVEN || (ways & 1u) != 0u); if (varies) { if (VARIES) { o = fog_uneven(&p, slot, r, src, through, aim, &h, rng); } } else if (EVEN) { o = fog_even(&p, slot, r, src, through, aim, &h, q, rng); }
  // The phase functions at the lit point, then at the one the path turns at.
  var kept = -1.0;
  for (var k = 0u; k < 2u; k++) {
    let at = select(o.at, o.lit_t, k == 0u); if (select(o.event != 1u, o.lit_t < 0.0, k == 0u)) { continue; } var c: Coef; if (VARIES && varies && kept != at) { h.position = r.o + r.d * at; c = fog_coefs(&h, 0u, false, true); kept = at; }
    if (k == 0u) {
      if (VARIES && o.fan_m >= 0.0) { if (all(c.s == vec3<f32>(0.0))) { continue; } var m = 1.0; if (aim.mis) { m = 2.0 * r_power(aim.pdf, o.fan_d * dot(even3(c.s, c.s + abs(vec3<f32>(o.fan_m) - c.t)), share(albedo_of(c, 1.0) * o.lit))); } o.lit *= c.s * (m / aim.pdf); }
      fog_lit(&p, slot, r, o, src, &h, rng); continue;
    }
    let u = r_get3(p.rng, D_BSDF); let b = fog_bend(u.x, u.z); if (!(b.y > 0.0)) { o.event = 2u; } else { let f = r_ortho(r.d); let a = R_TAU * u.y; let s = r_sqrt(1.0 - b.x * b.x); insides[in_at(slot, 7u)] = bitcast<vec4<u32>>(vec4<f32>(normalize(f.a * (s * cos(a)) + f.b * (s * sin(a)) + r.d * b.x), b.y)); }
  }
  insides[in_at(slot, 5u)].w = o.event; insides[in_at(slot, 6u)] = bitcast<vec4<u32>>(vec4<f32>(o.thr, o.at));
}

//#fade
// What volumes leave of a shadow ray's light on the way to the next surface with a colour of its own, whose shader runs afterwards. Skins that only hold volumes are passed here.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(go.from_, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); var q = directs[slot]; var f = founds[P.slots + slot]; if (LINKS && go.arg == 0u) { shade_set = sets_shades(q.sets); } st_load(slot, 2u); fog_slot = slot; now = Now(p.rng, false, 0.0, NONE, 0u);
  var rng = Rng(p.rng.index, p.rng.seed, insides[in_at(slot, 5u)].z); let base = hits[slot]; var h = fog_hit(q.at, q.d); h.flags = 2u; h.ray_depth = base.ray_depth + 1u; h.diffuse_depth = base.diffuse_depth; h.glossy_depth = base.glossy_depth; h.transmission_depth = base.transmission_depth; h.transparent_depth = base.transparent_depth; let limit = P.transparent_bounces - min(P.transparent_bounces, base.transparent_depth);
  for (var turn = 0u; turn < 4096u; turn++) {
    if (st[0] != NONE) { q.light *= fog_fade(Ray(q.at, q.wo.y, q.d, select(f.t, q.dist, f.inst == NONE)), &h, rng); rng.offset += BOUNCE_SETS; if (all(q.light == vec3<f32>(0.0))) { f.inst = GONE; break; } }
    if (f.inst == NONE) { break; } let me = vec2<u32>(f.inst, f.prim); var m = NONE; if ((insts[f.inst].flags & INST_HAIR) == 0u) { m = medium_of(me); } if (m != NONE) { st_cross(m, is_leaving(me, q.d)); } q.wo.y = f.t; if (!is_hollow(me)) { break; }
    q.wo.x += 1.0; f = in_way(&q, r_next(f.t), me); if (f.inst == NONE) { continue; } let s = shaders[shader_at(f.inst, f.prim)].flags; if ((s & SH_SEE_THROUGH) == 0u) { f.inst = GONE; break; } if ((s & SH_HOLLOW) == 0u) { if (q.layers >= limit) { f.inst = GONE; break; } q.layers += 1u; q.uv.x = r_next(f.t); }
  }
  directs[slot] = q; founds[P.slots + slot] = f; st_save(slot, 2u); insides[in_at(slot, 5u)].z = rng.offset;
}
