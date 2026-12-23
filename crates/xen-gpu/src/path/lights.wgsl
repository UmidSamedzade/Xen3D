// Lamps, glowing triangles, the background's importance map and the light tree, as xen-render's light.rs, tree.rs and path.rs
// (lamp formulas after Cycles' kernel/light, Apache-2.0; the tree after Conty Estevez and Kulla 2018).
struct Lamp {
  co: vec3<f32>, kind: u32, strength: vec3<f32>, eval: f32, dir: vec3<f32>, visible: u32,
  u: vec3<f32>, lu: f32, v: vec3<f32>, lv: f32, w: vec3<f32>, radius: f32,       // spot: u, v, w are the columns of its world-to-lamp matrix
  a: f32, b: f32, c: f32, d: f32,                                              // spot: cos_half, smooth, spread; area: tan_half, norm, 1 / area; sun: angle, 1 - cos, pdf
  flags: u32, shader: u32, emitter: u32, sets: u32,
  w0: vec4<f32>, w1: vec4<f32>, w2: vec4<f32>, l0: vec4<f32>, l1: vec4<f32>, l2: vec4<f32>,  // rows to the world and to the lamp, for its nodes
}
const LAMP_POINT: u32 = 0u; const LAMP_SPOT: u32 = 1u; const LAMP_AREA: u32 = 2u; const LAMP_SUN: u32 = 3u;
const LAMP_SPHERE: u32 = 1u; const LAMP_ROUND: u32 = 2u; const LAMP_SHADOW: u32 = 4u; const LAMP_HIDDEN: u32 = 8u;  // hidden: not there when only shadow catchers are looked at
struct Node { lo: vec3<f32>, power: f32, hi: vec3<f32>, spread: f32, axis: vec3<f32>, falloff: f32, cos: f32, sin: f32, kid: u32, parent: u32 }
struct Distant { dir: vec3<f32>, irradiance: f32, angle: f32, aimed: u32, pad0: u32, pad1: u32 }
@group(0) @binding(5) var<storage, read> lamps: array<Lamp>;
@group(0) @binding(6) var<storage, read> nodes: array<Node>;
@group(0) @binding(7) var<storage, read> distants: array<Distant>;
@group(0) @binding(8) var<storage, read> glows: array<vec2<u32>>;

struct LampSample { p: vec3<f32>, t: f32, ng: vec3<f32>, pdf: f32, d: vec3<f32>, eval: f32 }  // pdf 0: none
fn no_light() -> LampSample { return LampSample(vec3<f32>(0.0), 0.0, vec3<f32>(0.0), 0.0, vec3<f32>(0.0), 0.0); }
fn to_solid(ng: vec3<f32>, i: vec3<f32>, t: f32) -> f32 { let c = dot(ng, i); if (c <= 0.0) { return 0.0; } return t * t / c; }
fn lamp_spot_fall(l: ptr<function, Lamp>, d: vec3<f32>) -> f32 {
  if ((*l).kind != LAMP_SPOT) { return 1.0; } let r = r_norm((*l).u * d.x + (*l).v * d.y + (*l).w * d.z); let x = -r.z - (*l).a; if ((*l).b >= R_INF) { return select(0.0, 1.0, x > 0.0); } return r_smooth(x * (*l).b);
}
fn lamp_spread_fall(l: ptr<function, Lamp>, d: vec3<f32>) -> f32 {
  if ((*l).b == 0.0) { return 1.0; } let c = -dot(d, (*l).dir); let t = r_sqrt(1.0 - c * c) / max(c, 1e-20); if ((*l).a == 0.0) { return select(R_PI, 0.0, t > 1e-5); } return max(((*l).a - t) * (*l).b, 0.0);
}
struct RectSample { p: vec3<f32>, pdf: f32 }
// Uniform over the solid angle of a rectangle (Urena, Fajardo and King 2013).
fn rect_sample(p: vec3<f32>, c: vec3<f32>, x: vec3<f32>, lu: f32, y: vec3<f32>, lv: f32, r: vec2<f32>, draw: bool) -> RectSample {
  var z = cross(x, y); let dir = c - p; var z0 = dot(dir, z); if (z0 > 0.0) { z = -z; z0 = -z0; }
  let xc = dot(dir, x); let yc = dot(dir, y); let x0 = xc - 0.5 * lu; let x1 = xc + 0.5 * lu; let y0 = yc - 0.5 * lv; let y1 = yc + 0.5 * lv;
  let e = vec4<f32>(-y0, x1, y1, -x0); let n = e / sqrt(e * e + z0 * z0); let g = asin(clamp(vec4<f32>(-n.x * n.y, -n.y * n.z, -n.z * n.w, -n.w * n.x), vec4<f32>(-1.0), vec4<f32>(1.0))); let s = -(g.x + g.y + g.z + g.w); var q = c;
  if (draw) {
    let b0 = n.x; let b1 = n.z; let au = r.x * s + g.z + g.w; let sa = sin(au); var fu = 0.0; if (sa != 0.0) { fu = (cos(au) * b0 + b1) / sa; }
    let cu = clamp(select(-1.0, 1.0, fu >= 0.0) / sqrt(fu * fu + b0 * b0), -1.0, 1.0); let xu = clamp(-(cu * z0) / max(sqrt(max(1.0 - cu * cu, 0.0)), 1e-7), x0, x1);
    let d2 = xu * xu + z0 * z0; let h0 = y0 / sqrt(d2 + y0 * y0); let h1 = y1 / sqrt(d2 + y1 * y1); let hv = h0 + r.y * (h1 - h0); var yv = y1; if (hv * hv < 1.0 - 1e-6) { yv = hv * sqrt(d2 / (1.0 - hv * hv)); }
    q = p + x * xu + y * yv + z * z0;
  }
  // Tiny or edge-on: the plain area formula is more exact.
  let n2 = n * n; if (s < 1e-5 || min(min(n2.x, n2.y), min(n2.z, n2.w)) > 0.99999) { let t = length(dir); let den = z0 * lu * lv; if (den == 0.0) { return RectSample(q, 0.0); } return RectSample(q, -t * t * t / den); }
  return RectSample(q, 1.0 / s);
}
struct AreaSample { p: vec3<f32>, pdf: f32, by_area: bool }  // pdf 0: none
fn lamp_area(l: ptr<function, Lamp>, p: vec3<f32>, r: vec2<f32>, draw: bool) -> AreaSample {
  var u = (*l).u; var v = (*l).v; var lu = (*l).lu; var lv = (*l).lv; var c = (*l).co; var rect = ((*l).flags & LAMP_ROUND) == 0u; let dir = (*l).dir; let no = AreaSample(vec3<f32>(0.0), 0.0, false);
  if ((*l).b > 0.0) {
    // Only the part of the lamp whose spread reaches the point is sampled.
    let t = dot(dir, p - c); let near = p - dir * t; let rs = t * (*l).a; let su = dot(u, near - c); let sv = dot(v, near - c); let circle = !rect && lu == lv; var spot = rs == 0.0;
    if (circle && !spot) {
      let dist = length(vec2<f32>(su, sv)); let r1 = lu * 0.5; if (dist >= r1 + rs) { return no; } spot = dist <= abs(r1 - rs) && rs < r1;
      if (dist > abs(r1 - rs)) {
        let a = r1 + rs - dist; var b = 2.0 * min(r1, rs); if (abs(r1 * r1 - rs * rs) < dist * dist) { b = r_sqrt(r_sqr(2.0 * rs) - r_sqr(dist + (rs * rs - r1 * r1) / dist)); }
        let ca = R_PI * r1 * r1; let sa = R_PI * rs * rs;
        if (a * b < min(ca, sa)) { u = r_norm_or(c - near, u); v = cross(dir, u); c = 0.5 * (c + near + u * (rs - r1)); lu = a; lv = b; rect = true; spot = false; } else { spot = sa < ca; }
      }
    } else if (!circle && !spot) {
      let a = max(su - rs, -lu * 0.5); let b = min(su + rs, lu * 0.5); let e = max(sv - rs, -lv * 0.5); let f = min(sv + rs, lv * 0.5); if (a >= b || e >= f) { return no; }
      let ra = (b - a) * (f - e); var ea = R_INF; if (!rect) { ea = R_PI * 0.25 * lu * lv; } let sa = R_PI * rs * rs;
      if (rect || ra < min(ea, sa)) { rect = true; c += u * (0.5 * (a + b)) + v * (0.5 * (e + f)); lu = b - a; lv = f - e; } else { spot = sa < ea; }
    }
    if (spot) { rect = false; c += u * su + v * sv; lu = rs * 2.0; lv = lu; }
  }
  if (rect) { let q = rect_sample(p, c, u, lu, v, lv, r, draw); return AreaSample(q.p, q.pdf, false); }
  if ((*l).a == 0.0) { return AreaSample(c, 1.0, false); }
  if (draw) { let d = r_disk(r); c += u * (lu * 0.5 * d.x) + v * (lv * 0.5 * d.y); }
  return AreaSample(c, 4.0 / (R_PI * lu * lv), true);
}
fn lamp_sample(l: ptr<function, Lamp>, p: vec3<f32>, n: vec3<f32>, through: bool, r: vec2<f32>) -> LampSample {
  var s = no_light(); s.eval = (*l).eval; let kind = (*l).kind; let co = (*l).co; let radius = (*l).radius;
  if (kind == LAMP_SUN) { let q = r_cone(co, (*l).b, r); return LampSample(q.d, R_INF, -q.d, q.pdf, q.d, (*l).eval); }
  if (kind == LAMP_AREA) {
    if (dot(co - p, (*l).dir) >= 0.0) { return no_light(); }
    let q = lamp_area(l, p, r, true); if (q.pdf <= 0.0) { return no_light(); } let w = q.p - p; let t = length(w); if (t == 0.0) { return no_light(); } let d = w / t; var pdf = q.pdf; if (q.by_area) { pdf *= to_solid((*l).dir, -d, t); }
    let off = q.p - co; let x = dot(off, (*l).u) / ((*l).lu * 0.500001 + 1e-6); let y = dot(off, (*l).v) / ((*l).lv * 0.500001 + 1e-6); var out = abs(x) > 1.0 || abs(y) > 1.0; if (((*l).flags & LAMP_ROUND) != 0u) { out = x * x + y * y > 1.0; }
    if (out) { return no_light(); } s = LampSample(q.p, t, (*l).dir, pdf, d, (*l).eval * lamp_spread_fall(l, d));
  } else {
    let away = p - co; let d = length(away); if (d == 0.0) { return no_light(); } let ln = away / d; let d2 = d * d; let r2 = radius * radius;
    if (((*l).flags & LAMP_SPHERE) != 0u && radius > 0.0) {
      var c = 0.0; var cone = false;
      if (d2 > r2) {
        let omc = r_omc_of_sin2(r2 / d2);
        // Close to a big spot its cone is the smaller target.
        if (kind == LAMP_SPOT && omc >= 1.0 - (*l).c) { let q = r_cone(-(*l).dir, 1.0 - (*l).c, r); s.d = q.d; s.pdf = q.pdf; } else { let q = r_cone(-ln, omc, r); s.d = q.d; s.pdf = q.pdf; c = q.cos; cone = true; }
      } else if (through) { s.d = r_sphere(r); s.pdf = 0.25 / R_PI; } else { let q = r_cos_hemisphere(n, r); s.d = q.xyz; s.pdf = q.w; }
      if (!cone) { c = -dot(s.d, ln); } let disc = r2 - d2 + d2 * c * c; if (disc < 0.0 && !cone) { return no_light(); }
      s.t = d * c - select(-1.0, 1.0, d2 - r2 >= 0.0) * r_sqrt(disc); if (s.t <= 0.0) { return no_light(); }
      s.ng = r_norm_or(p + s.d * s.t - co, ln); s.p = co + s.ng * radius; if (d2 > r2) { s.eval *= lamp_spot_fall(l, -s.d); }
    } else {
      s.p = co; if (r2 > 0.0) { let q = r_disk(r); let f = r_ortho(ln); s.p += (f.a * q.x + f.b * q.y) * radius; }
      let w = s.p - p; s.t = length(w); s.d = w / max(s.t, 1e-38); s.ng = -s.d; s.eval *= lamp_spot_fall(l, -s.d); s.pdf = to_solid(ln, -s.d, s.t); if (r2 > 0.0) { s.pdf /= r2 * R_PI; }
    }
  }
  if (!(s.pdf > 0.0) || !(s.eval > 0.0) || !r_ok(s.pdf)) { return no_light(); } return s;
}
// Distance at which a ray meets the lamp, or -1.
fn lamp_hit(l: ptr<function, Lamp>, o: vec3<f32>, d: vec3<f32>, tmin: f32, tmax: f32) -> f32 {
  let kind = (*l).kind; let co = (*l).co; let radius = (*l).radius; var t = -1.0;
  if (kind == LAMP_SUN) { if ((*l).a > 0.0 && tmax >= R_INF && r_angle(co, d) <= (*l).a) { return R_INF; } return -1.0; }
  if (kind == LAMP_AREA) {
    let c = dot(d, (*l).dir); if ((*l).c == 0.0 || c >= 0.0) { return -1.0; } t = dot(co - o, (*l).dir) / c; if (!(t > tmin && t < tmax)) { return -1.0; }
    let q = o + d * t - co; let x = dot(q, (*l).u) / (*l).lu; let y = dot(q, (*l).v) / (*l).lv; var inside = abs(x) <= 0.5 && abs(y) <= 0.5; if (((*l).flags & LAMP_ROUND) != 0u) { inside = x * x + y * y <= 0.25; } return select(-1.0, t, inside);
  }
  if (radius == 0.0 || (kind == LAMP_SPOT && dot(d, o - co) >= 0.0)) { return -1.0; }
  let w = co - o; let d2 = dot(w, w); let r2 = radius * radius; let dc = dot(w, d);
  if (((*l).flags & LAMP_SPHERE) != 0u) { if (d2 > r2 && dc < 0.0) { return -1.0; } let q = w - d * dc; let s2 = dot(q, q); if (s2 > r2) { return -1.0; } t = dc - select(-1.0, 1.0, d2 - r2 >= 0.0) * r_sqrt(r2 - s2); }
  else { let n = r_norm(-w); let c = -dot(n, d); let dp = dot(-w, n); if (dp * c <= 0.0) { return -1.0; } t = dp / c; let q = o + d * t - co; if (dot(q, q) >= r2) { return -1.0; } }
  return select(-1.0, t, t > tmin && t < tmax);
}
// Radiance factor and sampling density of a ray that met the lamp.
fn lamp_eval(l: ptr<function, Lamp>, o: vec3<f32>, d: vec3<f32>, t: f32, n: vec3<f32>, through: bool) -> vec2<f32> {
  if ((*l).kind == LAMP_SUN) { return vec2<f32>((*l).eval, (*l).c); }
  if ((*l).kind == LAMP_AREA) { let q = lamp_area(l, o, vec2<f32>(0.0), false); if (q.pdf == 0.0) { return vec2<f32>(0.0); } var pdf = q.pdf; if (q.by_area) { pdf *= to_solid((*l).dir, -d, t); } return vec2<f32>((*l).eval * lamp_spread_fall(l, d), pdf); }
  let away = o - (*l).co; let d2 = dot(away, away); let ln = r_norm(away); let r2 = (*l).radius * (*l).radius; let sphere = ((*l).flags & LAMP_SPHERE) != 0u; var pdf = 0.0;
  if (sphere) {
    if (d2 > r2) { var omc = r_omc_of_sin2(r2 / d2); if ((*l).kind == LAMP_SPOT) { omc = min(omc, 1.0 - (*l).c); } pdf = 1.0 / (R_TAU * omc); } else if (through) { pdf = 0.25 / R_PI; } else { pdf = max(dot(n, d), 0.0) / R_PI; }
  } else { pdf = 1.0 / (r2 * R_PI) * to_solid(ln, -d, t); }
  var e = (*l).eval; if (!sphere || d2 > r2) { e *= lamp_spot_fall(l, -d); } return vec2<f32>(e, pdf);
}
fn lamp_uv(l: ptr<function, Lamp>, p: vec3<f32>) -> vec2<f32> { if ((*l).kind != LAMP_AREA) { return vec2<f32>(0.0); } let q = p - (*l).co; return clamp(vec2<f32>(dot(q, (*l).u) / (*l).lu, dot(q, (*l).v) / (*l).lv), vec2<f32>(-0.5), vec2<f32>(0.5)) + 0.5; }

// Background map.
fn env_density(x: u32, y: u32, s: f32) -> f32 { if (s <= 0.0) { return 0.0; } return tab[P.env_value + y * P.env_w + x] / (P.env_total * R_TAU * R_PI * s); }
// The last of n + 1 rising entries that is not above u, and how far u is towards the next.
fn env_find(at: u32, n: u32, u: f32) -> vec2<f32> {
  var lo = 0u; var hi = n + 1u; for (var k = 0u; k < 24u && lo < hi; k++) { let m = (lo + hi) / 2u; if (tab[at + m] <= u) { lo = m + 1u; } else { hi = m; } }
  let i = min(max(lo, 1u) - 1u, n - 1u); let a = tab[at + i]; return vec2<f32>(f32(i), clamp((u - a) / max(tab[at + i + 1u] - a, 1e-20), 0.0, 1.0));
}
fn env_sample(r: vec2<f32>) -> vec4<f32> {
  let y = env_find(P.env_rows, P.env_h, r.y); let yi = u32(y.x); let x = env_find(P.env_cols + yi * (P.env_w + 1u), P.env_w, r.x); let u = (x.x + x.y) / f32(P.env_w); let v = (y.x + y.y) / f32(P.env_h);
  return vec4<f32>(r_equirect_to_dir(u, v), env_density(u32(x.x), yi, sin(R_PI * v)));
}
fn env_pdf(d: vec3<f32>) -> f32 { let q = max(r_dir_to_equirect(d), vec2<f32>(0.0)); return env_density(min(u32(q.x * f32(P.env_w)), P.env_w - 1u), min(u32(q.y * f32(P.env_h)), P.env_h - 1u), sin(R_PI * q.y)); }

// The tree. Picks: emitter number (lamps that are not suns, then glowing triangles), or DISTANT + number.
const DISTANT: u32 = 0x80000000u;
// Mean of the cosine over the visible part of a ball, as `rise` in xen-render's tree.rs.
fn node_rise(c: f32, s: f32) -> f32 { if (c >= s) { return c; } if (c <= -s) { return 0.0; } return (c + s) * (c + s) / (4.0 * s); }
// Upper and lower estimates of the light a node throws on the point.
fn node_span(i: u32, p: vec3<f32>, n: vec3<f32>, through: bool) -> vec2<f32> {
  let q = nodes[i]; let c = (q.lo + q.hi) * 0.5; let half_ = (q.hi - q.lo) * 0.5; let to = c - p; let r2 = dot(half_, half_); let d2 = dot(to, to);
  if (!through && dot(n, to) + dot(abs(n), half_) <= 0.0) { return vec2<f32>(0.0); }
  let w = to / max(sqrt(d2), 1e-38); var cu = -1.0; var su = 0.0; if (d2 > r2) { let s2 = r2 / d2; cu = r_sqrt(1.0 - s2); su = sqrt(s2); } var sr = su; if (cu < 0.0) { sr = 1.0; }
  var ci = dot(n, w); if (through) { ci = abs(ci); } let si = r_sqrt(1.0 - ci * ci); var inc = node_rise(ci, sr); if (i == 0u) { inc = 1.0; if (ci < cu) { inc = max(ci * cu + si * su, 0.0); } }
  let ct = clamp(dot(q.axis, -w), -1.0, 1.0); let st = r_sqrt(1.0 - ct * ct); var a = 1.0; if (ct < cu) { a = ct * cu + st * su; }
  var out = 1.0; if (!(ct >= cu || a >= q.cos)) { let k = a * q.cos + r_sqrt(1.0 - a * a) * q.sin; if (q.spread + q.falloff < R_PI && a <= cos(q.spread + q.falloff)) { return vec2<f32>(0.0); } out = max(k, 0.0); }
  if (i != 0u && out != 0.0 && q.falloff >= R_PI * 0.5 - 1e-4) { if (ct >= q.cos) { out = 1.0; } else { let m = min(node_rise(ct, sr), 1.0); out = min(m * q.cos + r_sqrt(1.0 - m * m) * q.sin, out); } }
  var low = ct * cu - st * su; if (q.falloff < q.spread || ct < 0.0 || cu < 0.0 || low < cos(q.falloff - q.spread)) { low = 0.0; } else { low = max(low * q.cos - r_sqrt(1.0 - low * low) * q.sin, 0.0) * max(ci * cu - si * su, 0.0); }
  let k = q.power / max(max(d2, r2 * 0.25), 1e-20); return vec2<f32>(k * (inc + 1e-3) * (out + 1e-3), k * low);
}
fn node_weight(i: u32, p: vec3<f32>, n: vec3<f32>, through: bool) -> f32 { return node_span(i, p, n, through).x; }
fn far_span(i: u32, n: vec3<f32>, through: bool) -> vec2<f32> {
  let q = distants[i]; if (q.aimed == 0u) { return vec2<f32>(q.irradiance, 0.0); } var c = dot(n, q.dir); if (through) { c = abs(c); } let t = acos(clamp(c, -1.0, 1.0)); if (t - q.angle >= R_PI * 0.5) { return vec2<f32>(0.0); }
  return q.irradiance * vec2<f32>(cos(max(t - q.angle, 0.0)) + 1e-3, max(cos(min(t + q.angle, R_PI)), 0.0));
}
// The share of one distant light in the sum of all.
fn far_share(a: vec2<f32>, sum: vec2<f32>) -> f32 { if (sum.x <= 0.0) { return 0.0; } let hi = a.x / sum.x; var lo = hi; if (sum.y > 0.0) { lo = a.y / sum.y; } return 0.5 * (hi + lo); }
// The distant lights together and the chance of the near ones: the mean of what the upper and what the lower estimates say, as in Cycles. No light can arrive: -1.
struct Split { far: vec2<f32>, near: f32 }
fn light_split(p: vec3<f32>, n: vec3<f32>, through: bool) -> Split {
  var far = vec2<f32>(0.0); for (var i = 0u; i < P.distant_count; i++) { far += far_span(i, n, through); } var near = vec2<f32>(0.0); if (P.node_count != 0u) { near = node_span(0u, p, n, through); }
  let sum = near + far; if (!(sum.x > 0.0) || !r_ok(sum.x)) { return Split(far, -1.0); } var lo = 0.5 * (select(0.0, 1.0, near.x > 0.0) + select(0.0, 1.0, far.x == 0.0)); if (sum.y > 0.0) { lo = near.y / sum.y; } return Split(far, 0.5 * (near.x / sum.x + lo));
}
struct Pick { what: u32, chance: f32 }
fn light_pick(p: vec3<f32>, n: vec3<f32>, through: bool, u0: f32) -> Pick {
  let no = Pick(NONE, 0.0); let s = light_split(p, n, through); if (s.near < 0.0) { return no; }
  if (u0 >= s.near) {
    var x = (u0 - s.near) / (1.0 - s.near); var last = no; for (var i = 0u; i < P.distant_count; i++) { let w = far_share(far_span(i, n, through), s.far); if (w <= 0.0) { continue; } last = Pick(DISTANT + i, w * (1.0 - s.near)); if (x < w) { break; } x -= w; } return last;
  }
  var pdf = s.near; var u = min(u0 / s.near, 0.9999999); var i = 0u;
  for (var step = 0u; step < 4096u; step++) {
    let kid = nodes[i].kid; if ((kid >> 31u) == 1u) { return Pick(kid & 0x7fffffffu, pdf); }
    let a = node_weight(kid, p, n, through); let b = node_weight(kid + 1u, p, n, through); if (a + b <= 0.0) { return no; } let l = a / (a + b);
    if (u < l) { i = kid; pdf *= l; u /= l; } else { i = kid + 1u; pdf *= 1.0 - l; u = (u - l) / (1.0 - l); } u = min(u, 0.9999999);
  }
  return no;
}
fn light_chance(p: vec3<f32>, n: vec3<f32>, through: bool, what: u32) -> f32 {
  let s = light_split(p, n, through); if (s.near < 0.0) { return 0.0; } if (what >= DISTANT) { return far_share(far_span(what - DISTANT, n, through), s.far) * (1.0 - s.near); }
  var i = words[P.leaf_of + what]; if (i == NONE) { return 0.0; } var pdf = s.near;
  for (var step = 0u; step < 4096u && i != 0u; step++) {
    let up = nodes[i].parent; let k = nodes[up].kid; let w = node_weight(i, p, n, through); let o = node_weight(select(k, k + 1u, i == k), p, n, through); if (w <= 0.0) { return 0.0; } pdf *= w / (w + o); i = up;
  }
  return pdf;
}

// Glowing triangles.
struct Tri { a: vec3<f32>, b: vec3<f32>, c: vec3<f32> }
// Watertight ray-triangle test (Woop, Benthin and Wald 2013): distance and barycentrics, or -1.
fn tri_hit(o: vec3<f32>, d: vec3<f32>, tmin: f32, tmax: f32, tri: Tri) -> vec3<f32> {
  let no = vec3<f32>(-1.0, 0.0, 0.0); let ad = abs(d); var kz = 0u; if (ad.y > ad.x) { kz = 1u; } if (ad.z > max(ad.x, ad.y)) { kz = 2u; } var kx = (kz + 1u) % 3u; var ky = (kx + 1u) % 3u; if (d[kz] < 0.0) { let s = kx; kx = ky; ky = s; }
  let s = vec3<f32>(d[kx] / d[kz], d[ky] / d[kz], 1.0 / d[kz]); let pa = tri.a - o; let pb = tri.b - o; let pc = tri.c - o;
  let a = vec3<f32>(pa[kx] - s.x * pa[kz], pa[ky] - s.y * pa[kz], pa[kz]); let b = vec3<f32>(pb[kx] - s.x * pb[kz], pb[ky] - s.y * pb[kz], pb[kz]); let c = vec3<f32>(pc[kx] - s.x * pc[kz], pc[ky] - s.y * pc[kz], pc[kz]);
  let u = c.x * b.y - c.y * b.x; let v = a.x * c.y - a.y * c.x; let w = b.x * a.y - b.y * a.x; if (!((u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0))) { return no; }
  let det = u + v + w; if (det == 0.0) { return no; } let k = 1.0 / det; let t = (u * a.z + v * b.z + w * c.z) * s.z * k; if (!(t >= tmin && t <= tmax)) { return no; } return vec3<f32>(t, v * k, w * k);
}
fn tri_solid(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> f32 { return 2.0 * atan2(abs(dot(a, cross(b, c))), 1.0 + dot(b, c) + dot(a, c) + dot(a, b)); }
// Big or near triangles are sampled by solid angle, small far ones by area (Cycles' rule).
fn tri_near(t: Tri, n: vec3<f32>, p: vec3<f32>) -> bool { let x = t.b - t.a; let y = t.c - t.a; let z = t.c - t.b; let long = max(max(dot(x, x), dot(y, y)), dot(z, z)); let h = dot(n, t.a - p) / max(length(n), 1e-30); return long > h * h; }
fn tri_pdf(t: Tri, p: vec3<f32>, d: vec3<f32>, dist: f32) -> f32 {
  let n = cross(t.b - t.a, t.c - t.a); let l = length(n); if (l == 0.0) { return 0.0; }
  if (tri_near(t, n, p)) { let w = tri_solid(r_norm(t.a - p), r_norm(t.b - p), r_norm(t.c - p)); if (w > 0.0) { return 1.0 / w; } return 0.0; }
  let c = abs(dot(n, d)) / l; if (c == 0.0) { return 0.0; } return dist * dist / (c * 0.5 * l);
}
struct TriSample { p: vec3<f32>, dist: f32, d: vec3<f32>, pdf: f32, uv: vec2<f32> }  // pdf 0: none
fn tri_sample(t: Tri, p: vec3<f32>, r: vec2<f32>) -> TriSample {
  let no = TriSample(vec3<f32>(0.0), 0.0, vec3<f32>(0.0), 0.0, vec2<f32>(0.0)); let n = cross(t.b - t.a, t.c - t.a); if (all(n == vec3<f32>(0.0))) { return no; }
  if (tri_near(t, n, p)) {
    let a = r_norm(t.a - p); let b = r_norm(t.b - p); let c = r_norm(t.c - p); let w = tri_solid(a, b, c); if (w <= 0.0) { return no; } let cb = dot(a, c); let cc = dot(a, b); let ca = clamp(dot(r_norm(cross(a, b)), r_norm(cross(a, c))), -1.0, 1.0); let sa = r_sqrt(1.0 - ca * ca);
    let phi = r.x * w - acos(ca); let sp = sin(phi); let cp = cos(phi); let u = cp - ca; let v = sp + sa * cc; let num = (v * cp - u * sp) * ca - v; let den = (v * sp + u * cp) * sa; var q = 1.0; if (den != 0.0) { q = clamp(num / den, -1.0, 1.0); }
    let e = r_norm(a * q + r_norm(c - a * cb) * r_sqrt(1.0 - q * q)); let z = 1.0 - r.y * (1.0 - dot(e, b)); let d = r_norm(b * z + r_norm(e - b * dot(e, b)) * r_sqrt(1.0 - z * z));
    // Rounding can put the direction just beside a small triangle: take its nearest point there instead of losing the sample.
    let den2 = dot(d, n); if (den2 == 0.0) { return no; } let m = p + d * (dot(t.a - p, n) / den2) - t.a; let nn = dot(n, n); var b1 = max(dot(cross(m, t.c - t.a), n) / nn, 0.0); var b2 = max(dot(cross(t.b - t.a, m), n) / nn, 0.0); let over = max(b1 + b2, 1.0); b1 /= over; b2 /= over;
    let at = t.a * (1.0 - b1 - b2) + t.b * b1 + t.c * b2; let e2 = at - p; let far = length(e2); if (far == 0.0) { return no; } return TriSample(at, far, e2 / far, 1.0 / w, vec2<f32>(b1, b2));
  }
  var u = r.x; var v = r.y; if (v > u) { u *= 0.5; v -= u; } else { v *= 0.5; u -= v; }
  let at = t.a * (1.0 - u - v) + t.b * u + t.c * v; let w = at - p; let dist = length(w); if (dist == 0.0) { return no; } let d = w / dist; return TriSample(at, dist, d, tri_pdf(t, p, d, dist), vec2<f32>(u, v));
}
