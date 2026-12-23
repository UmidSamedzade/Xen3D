// What the kernels hand to each other. A path lives in a slot of its own; queues hold slot numbers.
struct Path {
  o: vec3<f32>, tmin: f32, d: vec3<f32>, tmax: f32, thr: vec3<f32>, pdf: f32, origin: vec3<f32>, min_pdf: f32, normal: vec3<f32>, keep: f32, feature: vec3<f32>, dp: f32,
  rng: Rng, see: u32, flags: u32, bounce: u32, diffuse: u32, glossy: u32, transmission: u32, transparent: u32, lamp: u32, pixel: u32, on: vec2<u32>, sample: u32, last: u32,  // last: the object it bounced off
}
struct Head { emission: vec3<f32>, count: u32, transparent: vec3<f32>, flags: u32, holdout: vec3<f32>, pending: u32, normal: vec3<f32>, pad2: f32 }
// The light chosen for a slot and the lobe its path goes on with; then the shadow ray.
struct Direct { d: vec3<f32>, dist: f32, light: vec3<f32>, pl: f32, at: vec3<f32>, state: u32, lit: vec2<u32>, visible: u32, lobe: u32, wo: vec3<f32>, label: u32, value: vec3<f32>, pdf: f32, skip: vec2<u32>, layers: u32, shader: u32, uv: vec2<f32>, under: f32, sets: u32 }
struct Sum { rgb: vec3<f32>, clear: f32 }
struct Aside { matte: vec4<f32>, catcher: vec3<f32>, met: f32, back: vec3<f32>, pad: f32 }  // only with shadow catchers
struct Guide { albedo: vec3<f32>, pad: f32, normal: vec3<f32>, pad1: f32 }                // only when P.extra > 0
struct Extra { shown: vec3<f32>, depth: f32, emission: vec3<f32>, object: f32, ao: vec3<f32>, material: f32, uv: vec3<f32>, pad: f32, position: vec3<f32>, pad1: f32 }  // only when P.extra > 1

@group(1) @binding(0) var<storage, read_write> paths: array<Path>;
@group(1) @binding(1) var<storage, read_write> founds: array<Found>;
@group(1) @binding(2) var<storage, read_write> hits: array<Hit>;
@group(1) @binding(3) var<storage, read_write> heads: array<Head>;
@group(1) @binding(4) var<storage, read_write> lobes: array<Closure>;
@group(1) @binding(5) var<storage, read_write> directs: array<Direct>;
@group(1) @binding(6) var<storage, read_write> sums: array<Sum>;
@group(1) @binding(7) var<storage, read_write> extras: array<Extra>;
@group(1) @binding(17) var<storage, read_write> asides: array<Aside>;
@group(1) @binding(18) var<storage, read_write> guides: array<Guide>;
@group(1) @binding(8) var<storage, read_write> tints: array<vec4<f32>>;
@group(1) @binding(9) var<storage, read_write> queue: array<u32>;
@group(1) @binding(10) var<storage, read_write> counts: array<atomic<u32>>;  // 0..16: being filled; 16..32: length when last closed; then W_*
@group(1) @binding(11) var<storage, read_write> pixels: array<u32>;          // those still being sampled

struct Core { rgb: vec3<f32>, clear: f32, half_: vec3<f32>, n: u32 }
struct FilmGuide { albedo: vec3<f32>, pad: f32, normal: vec3<f32>, pad1: f32, albedo_half: vec3<f32>, pad2: f32, normal_half: vec3<f32>, pad3: f32 }
struct FilmExtra { shown: vec3<f32>, depth: f32, emission: vec3<f32>, object: f32, ao: vec3<f32>, material: f32, uv: vec3<f32>, pad: f32, position: vec3<f32>, pad1: f32 }
struct Catch { matte: vec4<f32>, catcher: vec3<f32>, n: f32, back: vec3<f32>, pad: f32 }
@group(1) @binding(12) var<storage, read_write> film: array<Core>;
@group(1) @binding(13) var<storage, read_write> film_extra: array<FilmExtra>;
@group(1) @binding(19) var<storage, read_write> film_guides: array<FilmGuide>;
@group(1) @binding(14) var<storage, read_write> film_catch: array<Catch>;
@group(1) @binding(15) var<storage, read_write> done: array<u32>;
@group(1) @binding(16) var<storage, read_write> pending: array<u32>;         // arguments of Principled BSDFs, see principled.rs

const Q_TRACE_A: u32 = 0u; const Q_TRACE_B: u32 = 1u; const Q_SKY: u32 = 2u; const Q_SHADE: u32 = 3u; const Q_LIGHT: u32 = 4u; const Q_SHADOW: u32 = 5u; const Q_SCATTER: u32 = 6u; const Q_LAMP: u32 = 7u; const Q_TINT: u32 = 8u; const Q_LAYER_A: u32 = 9u; const Q_LAYER_B: u32 = 10u;
const Q_FOG: u32 = 13u; const Q_PASSED: u32 = 14u;  // paths in volumes, and those that came through
const Q_START: u32 = 11u; const Q_GATHER: u32 = 12u;  // only their sizes
// The wave under way, in `counts`.
const W_NEXT: u32 = 32u; const W_BUSY: u32 = 33u; const W_FIRST: u32 = 34u; const W_COUNT: u32 = 35u; const W_DONE: u32 = 36u; const W_BEGUN: u32 = 37u;
struct Go { mode: u32, from_: u32, to: u32, arg: u32, first: u32, count: u32, samples: u32, sample0: u32 }
var<immediate> go: Go;
fn put(q: u32, slot: u32) { let k = atomicAdd(&counts[q], 1u); queue[q * P.slots + k] = slot; }
fn lobe_at(slot: u32, k: u32) -> u32 { return slot + k * P.slots; }
// The slot for invocation i of the queue being worked on, or NONE.
fn take(q: u32, i: u32) -> u32 { if (i >= atomicLoad(&counts[16u + q])) { return NONE; } return queue[q * P.slots + i]; }

const F_REFLECT: u32 = 1u; const F_SINGULAR: u32 = 2u; const F_NO_MIS: u32 = 4u; const F_BACKGROUND: u32 = 8u; const F_THROUGH: u32 = 16u; const F_PASSED: u32 = 32u; const F_END: u32 = 64u; const F_END_NEXT: u32 = 128u;
const F_FEATURES: u32 = 256u; const F_DATA_DONE: u32 = 512u; const F_CATCHER_HIT: u32 = 1024u; const F_CATCHER_PASS: u32 = 2048u; const F_DIFFUSE_BEFORE: u32 = 4096u; const F_AT_START: u32 = 8192u; const F_SCATTERED: u32 = 16384u; const F_TELL: u32 = 32768u;  // its AOVs are wanted
const H_EVAL: u32 = 2u; const H_TRANSMISSION: u32 = 4u; const H_BSSRDF: u32 = 8u; const H_TRANSPARENT: u32 = 16u; const H_EMISSION: u32 = 32u; const H_HOLDOUT: u32 = 64u; const H_PORTAL: u32 = 128u;

fn k_diffuse(k: u32) -> bool { return k >= 1u && k <= 7u; }
fn k_deep(k: u32) -> bool { return k >= 40u && k <= 43u; }
fn k_microfacet(k: u32) -> bool { return k >= 10u && k <= 17u; }
fn k_transmission(k: u32) -> bool { return k == 11u || k == 14u || k == 16u || k == 21u; }
fn k_glass(k: u32) -> bool { return k == 12u || k == 15u || k == 22u || k == 23u; }

// The moment of a path: always the same for its pixel and sample.
fn time_of(p: ptr<function, Path>) -> f32 {
  if (!MOTION || P.moving == 0u) { return 0.0; } let y = P.origin.y + (*p).pixel / P.window.x; var t = r_get1(r_pixel_rng(P.origin.x + (*p).pixel % P.window.x, y, (*p).sample), D_TIME);
  if (P.rolling >= 0.0) { let row = 1.0 - f32(y) / f32(P.size.y); if (P.rolling != 0.0) { t = (t - 0.5) * P.rolling + (row - 0.5) * (1.0 - P.rolling) + 0.5; } else { t = row; } } return P.opens + (P.closes - P.opens) * t;
}
fn p_has(p: ptr<function, Path>, f: u32) -> bool { return ((*p).flags & f) != 0u; }
fn p_sight(p: ptr<function, Path>) -> u32 { var v = (*p).see; if ((v & SEE_TRANSMIT) != 0u) { v &= ~(SEE_DIFFUSE | SEE_GLOSSY); } if (p_has(p, F_CATCHER_PASS)) { v <<= CATCHER_SHIFT; } return v; }
// Whether a lamp or the sky that only the kinds of rays in `mask` see shows on this path.
fn p_sees(p: ptr<function, Path>, mask: u32) -> bool {
  if ((mask & SEE_ALL) == SEE_ALL) { return true; } let h = ~mask & (*p).see; return !((h & SEE_DIFFUSE) != 0u || ((h & SEE_GLOSSY) != 0u && p_has(p, F_REFLECT)) || (h & SEE_TRANSMIT) != 0u || (h & (SEE_CAMERA | SEE_VOLUME)) != 0u);
}
// Fills in the parts of a hit that tell where the path has been.
fn p_mark(p: ptr<function, Path>, h: ptr<function, Hit>) {
  let s = (*p).see; var f = (*h).flags; if ((s & SEE_CAMERA) != 0u) { f |= 1u; } if ((s & SEE_DIFFUSE) != 0u) { f |= 4u; } if ((s & SEE_GLOSSY) != 0u) { f |= 8u; } if ((s & SEE_TRANSMIT) != 0u) { f |= 64u; } if ((s & SEE_VOLUME) != 0u) { f |= 128u; } if (p_has(p, F_REFLECT)) { f |= 32u; } if (p_has(p, F_SINGULAR)) { f |= 16u; }
  if ((s & SEE_DIFFUSE) != 0u) { if ((P.caustics & 1u) == 0u) { f |= 2048u; } if ((P.caustics & 2u) == 0u) { f |= 4096u; } }
  (*h).flags = f; (*h).ray_depth = (*p).bounce; (*h).diffuse_depth = (*p).diffuse; (*h).glossy_depth = (*p).glossy; (*h).transmission_depth = (*p).transmission; (*h).transparent_depth = (*p).transparent;
}
fn p_clamp(l0: vec3<f32>, direct: bool) -> vec3<f32> { let l = r_finite(l0); let limit = select(P.clamp_indirect, P.clamp_direct, direct) * 3.0; let s = r_sum3(abs(l)); if (limit > 0.0 && s > limit) { return l * (limit / s); } return l; }
const ONLY_DIRECT: u32 = 2u; const ONLY_ON: u32 = 64u;
fn p_add(p: ptr<function, Path>, slot: u32, light: vec3<f32>, direct: bool) -> vec3<f32> {
  if (P.only != 0u && (P.only & ONLY_DIRECT) == 0u && direct && (*p).bounce <= 1u && !p_has(p, F_AT_START)) { return vec3<f32>(0.0); }
  let l = p_clamp(light, direct); if (CATCHERS && P.catchers != 0u) { if (!p_has(p, F_CATCHER_HIT)) { asides[slot].matte += vec4<f32>(l, 0.0); } if (p_has(p, F_CATCHER_PASS)) { asides[slot].catcher += l; return l; } }
  sums[slot].rgb += l; return l;
}
fn p_clear(p: ptr<function, Path>, slot: u32, amount: f32) { if (CATCHERS && P.catchers != 0u) { if (!p_has(p, F_CATCHER_HIT)) { asides[slot].matte.w += amount; } if (p_has(p, F_CATCHER_PASS)) { return; } } sums[slot].clear += amount; }
// Weight of light found by a bounce when the light could also have been chosen directly with `pdf`.
fn p_weigh(p: ptr<function, Path>, pdf: f32, what: u32) -> f32 { if (p_has(p, F_NO_MIS)) { return 1.0; } return r_power((*p).pdf, pdf * light_chance((*p).origin, (*p).normal, p_has(p, F_THROUGH), what)); }
// Fast GI: the path's next stretch only asks whether something is near; the sky then shines by this much.
fn p_short(p: ptr<function, Path>) -> bool { if (P.fast_bounces == NONE) { return false; } let off = (*p).transmission + select(0u, 1u, (*p).glossy > 0u); return (*p).bounce + 1u - min(off, (*p).bounce + 1u) > P.fast_bounces; }
fn p_sky(p: ptr<function, Path>) -> f32 { return select(1.0, P.fast_factor, p_short(p)); }
// Whether the last surface is to get this light by a bounce. Light with shadows of its own is only ever sent straight.
fn p_linked(p: ptr<function, Path>, sets: u32) -> bool { return !LINKS || ((p_has(p, F_NO_MIS) || sets_shades(sets) == NO_SET) && lit_by((*p).last, sets_lights(sets))); }
fn p_book(p: ptr<function, Path>, slot: u32, l: vec3<f32>, sky: bool, sets: u32) { if (PASSES && !p_has(p, F_CATCHER_HIT | F_CATCHER_PASS)) { book(slot, l, more[trail_at(slot, 0u)], more[trail_at(slot, 1u)], (*p).bounce == 1u, sky, sets); } }
fn p_shine(p: ptr<function, Path>, slot: u32, l0: vec3<f32>, sets: u32) { let l = p_add(p, slot, (*p).thr * l0, (*p).bounce <= 1u); p_book(p, slot, l, false, sets); if (P.extra != 0u && (*p).bounce == 0u) { if (P.extra > 1u) { extras[slot].emission += l; } if (p_has(p, F_FEATURES)) { guides[slot].albedo += (*p).feature * l; } } }
// The shading point on a lamp, for its nodes.
fn lamp_point(p: ptr<function, Path>, l: ptr<function, Lamp>, k: u32, at: vec3<f32>, ng: vec3<f32>, d: vec3<f32>, dist: f32) -> Hit { let uv = lamp_uv(l, at); let f = r_ortho(ng); var h: Hit; h.position = at; h.ray_length = min(dist, 3.4028234e38); h.normal = ng; h.ng = ng; h.incoming = -d; h.u = uv.x; h.v = uv.y; h.dpdu = f.a; h.dpdv = f.b; h.instance = NONE; h.prim = k; p_mark(p, &h); h.ray_depth += 1u; return h; }
fn lamp_normal(l: ptr<function, Lamp>, at: vec3<f32>, d: vec3<f32>) -> vec3<f32> { if ((*l).kind == LAMP_AREA) { return (*l).dir; } return r_norm_or(at - (*l).co, -d); }
fn sky_point(p: ptr<function, Path>, d: vec3<f32>, dd: f32) -> Hit { var h = sky_hit(d, dd); p_mark(p, &h); h.ray_depth += 1u; return h; }
// A lamp met by a ray: what it adds.
fn lamp_seen(p: ptr<function, Path>, slot: u32, k: u32, dist: f32, tint: vec3<f32>) {
  // A lamp that shines through things is left to direct light: a bounced ray would lose what is in between.
  var l = lamps[k]; if (((l.flags & LAMP_HIDDEN) != 0u && p_has(p, F_CATCHER_PASS)) || !p_linked(p, l.sets)) { return; } if ((l.flags & LAMP_SHADOW) == 0u && !p_has(p, F_NO_MIS)) { return; } let e = lamp_eval(&l, (*p).origin, (*p).d, dist, (*p).normal, p_has(p, F_THROUGH) && l.kind != LAMP_SUN); if (e.x == 0.0) { return; } var what = l.emitter; if (l.kind == LAMP_SUN) { for (var i = 0u; i < P.sun_count; i++) { if (words[P.suns + i] == k) { what = DISTANT + i; } } }
  p_shine(p, slot, l.strength * tint * (e.x * p_weigh(p, e.y, what)), l.sets);
}
