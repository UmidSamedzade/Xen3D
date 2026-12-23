// The volumes that paths are in, as xen-render's volume.rs (after Cycles' integrator, Apache-2.0). A slot has rows in `insides`:
// 0 and 1 the media around the path, 2 and 3 those around its shadow ray, 4 the stretches since the last bounce, the least chance to live
// on among them, scatterings in volumes and the lamp met; 5 the end of the stretch, whether to only go straight on, the shadow ray's random numbers and
// what became of the path (0 passed, 1 scattered, 2 ended); 6 its throughput and where it is, 7 its new direction and the density.
@group(1) @binding(22) var<storage, read_write> insides: array<vec4<u32>>;
fn in_at(slot: u32, k: u32) -> u32 { return slot + k * P.slots; }
// A medium takes 24 words: shader, object, sources, 1 varies | 2 by distance | 4 equiangular, scale, group; its cells: corner, cells a unit, how many, where, lowest and highest of all; a box in the world.
fn m_at(m: u32) -> u32 { return P.media + 1u + 24u * m; }
fn medium_of(f: vec2<u32>) -> u32 { var i = insts[f.x]; return words[slot_of(&i, f.y) + 2u]; }
fn is_hollow(f: vec2<u32>) -> bool { return (shaders[shader_at(f.x, f.y)].flags & SH_HOLLOW) != 0u; }
var<private> st: array<u32, 8>;
fn st_clear() { for (var k = 0u; k < 8u; k++) { st[k] = NONE; } }
fn st_load(slot: u32, row: u32) { let a = insides[in_at(slot, row)]; let b = insides[in_at(slot, row + 1u)]; for (var k = 0u; k < 4u; k++) { st[k] = a[k]; st[k + 4u] = b[k]; } }
fn st_save(slot: u32, row: u32) { insides[in_at(slot, row)] = vec4<u32>(st[0], st[1], st[2], st[3]); insides[in_at(slot, row + 1u)] = vec4<u32>(st[4], st[5], st[6], st[7]); }
fn st_enter(m: u32) { for (var k = 0u; k < 8u; k++) { if (st[k] == m) { return; } if (st[k] == NONE) { st[k] = m; return; } } }
fn st_exit(m: u32) { for (var k = 0u; k < 8u; k++) { if (st[k] == m) { for (var j = k; j < 7u; j++) { st[j] = st[j + 1u]; } st[7] = NONE; return; } } }
fn st_cross(m: u32, out: bool) { if (m == NONE) { return; } if (out) { st_exit(m); } else { st_enter(m); } }
fn st_object() -> u32 { if (st[0] == NONE) { return NONE; } return words[m_at(st[0]) + 1u]; }
fn is_leaving(f: vec2<u32>, d: vec3<f32>) -> bool { var i = inst_of(f.x); let t = world_tri(&i, f.y); let flipped = dot(cross(i.w0.xyz, i.w1.xyz), i.w2.xyz) < 0.0; return (dot(cross(t.b - t.a, t.c - t.a), d) > 0.0) != flipped; }
// The volumes around a point: those objects that a ray upwards leaves before it enters them.
fn st_find(p: vec3<f32>) {
  st_clear(); if (P.world_medium != NONE) { st_enter(P.world_medium); } let n = words[P.media]; var near = false;
  for (var m = 0u; m < n && !near; m++) { let a = m_at(m); near = words[a + 1u] != NONE && all(p >= w_v3(a + 18u)) && all(p <= w_v3(a + 21u)); } if (!near) { return; }
  let up = vec3<f32>(0.0, 0.0, 1.0); var r = Ray(p, 0.0, up, R_INF); var last = vec2<u32>(NONE);
  for (var k = 0u; k < 4096u; k++) {
    let f = nearest(r, SEE_CAMERA, last); if (f.inst == NONE) { return; } let me = vec2<u32>(f.inst, f.prim); last = me; r.tmin = r_next(f.t); if ((insts[f.inst].flags & INST_HAIR) != 0u) { continue; } let m = medium_of(me); if (m == NONE || !is_leaving(me, up)) { continue; }
    var q = Ray(p, 0.0, up, R_INF); var skip = NONE; var first = true; for (var j = 0u; j < 4096u; j++) { let g = nearest_local(q, f.inst, skip); if (g.inst == NONE || g.prim == f.prim || g.t >= f.t) { break; } if (medium_of(vec2<u32>(g.inst, g.prim)) != NONE) { first = false; break; } skip = g.prim; q.tmin = r_next(g.t); }
    if (first) { st_enter(m); }
  }
}
// The media on the side of the surface that `d` leads to.
fn st_beyond(slot: u32, h: ptr<function, Hit>, d: vec3<f32>) { st_load(slot, 0u); if (dot(d, (*h).ng) < 0.0) { st_cross(medium_of(vec2<u32>((*h).instance, (*h).prim)), ((*h).flags & HF_BACK) != 0u); } }
// What a shadow ray needs of the path it leaves; the media are those in `st`.
fn st_shadow(slot: u32, rng: Rng) { st_save(slot, 2u); insides[in_at(slot, 5u)].z = r_scramble(rng, D_FADE).offset; }
// The nearest thing in a shadow ray's way that is neither end of it.
fn in_way(q: ptr<function, Direct>, tmin0: f32, last0: vec2<u32>) -> Found {
  var f = Found(0.0, 0.0, 0.0, NONE, NONE); var tmin = tmin0; var last = last0;
  for (var k = 0u; k < 4u; k++) { f = nearest(Ray((*q).at, tmin, (*q).d, (*q).dist), (*q).visible, last); if (f.inst == NONE || !(all(vec2<u32>(f.inst, f.prim) == (*q).lit) || all(vec2<u32>(f.inst, f.prim) == (*q).skip))) { break; } tmin = r_next(f.t); last = vec2<u32>(f.inst, f.prim); } return f;
}
