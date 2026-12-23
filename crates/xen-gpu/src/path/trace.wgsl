// Ray queries and what they hit, as xen-render's scene.rs and bvh.rs. Triangles are opaque to the hardware; hair is boxes whose
// ribbons are tested here ("Rounded Ribbons" with Blender's default subdivision).
@group(0) @binding(9) var scene_tree: acceleration_structure;
@group(0) @binding(10) var catcher_tree: acceleration_structure;  // only the shadow catchers

struct Found { t: f32, u: f32, v: f32, inst: u32, prim: u32 }
const RQ_NO_OPAQUE: u32 = 2u; const RQ_FIRST: u32 = 4u;
fn i_point(i: ptr<function, Inst>, p: vec3<f32>) -> vec3<f32> { let q = vec4<f32>(p, 1.0); return vec3<f32>(dot((*i).w0, q), dot((*i).w1, q), dot((*i).w2, q)); }
fn i_vector(i: ptr<function, Inst>, p: vec3<f32>) -> vec3<f32> { return vec3<f32>(dot((*i).w0.xyz, p), dot((*i).w1.xyz, p), dot((*i).w2.xyz, p)); }
fn i_lpoint(i: ptr<function, Inst>, p: vec3<f32>) -> vec3<f32> { let q = vec4<f32>(p, 1.0); return vec3<f32>(dot((*i).l0, q), dot((*i).l1, q), dot((*i).l2, q)); }
fn i_lvector(i: ptr<function, Inst>, p: vec3<f32>) -> vec3<f32> { return vec3<f32>(dot((*i).l0.xyz, p), dot((*i).l1.xyz, p), dot((*i).l2.xyz, p)); }
fn i_normal(i: ptr<function, Inst>, n: vec3<f32>) -> vec3<f32> { return r_norm((*i).l0.xyz * n.x + (*i).l1.xyz * n.y + (*i).l2.xyz * n.z); }
fn tri_of(i: ptr<function, Inst>, prim: u32) -> Tri { let a = (*i).tris + prim * 9u; return Tri(w_v3(a), w_v3(a + 3u), w_v3(a + 6u)); }
fn world_tri(i: ptr<function, Inst>, prim: u32) -> Tri { let t = tri_of(i, prim); return Tri(i_point(i, t.a), i_point(i, t.b), i_point(i, t.c)); }
// A slot is two words: shader, and where its attribute sources start.
fn slot_of(i: ptr<function, Inst>, prim: u32) -> u32 { if ((*i).tri_slot == NONE) { return (*i).slots; } let w = words[(*i).tri_slot + prim / 2u]; return (*i).slots + 2u * ((w >> (16u * (prim & 1u))) & 0xffffu); }
fn shader_at(inst: u32, prim: u32) -> u32 { var i = insts[inst]; return words[slot_of(&i, prim)]; }

fn catmull(c: array<vec4<f32>, 4>, t: f32) -> vec4<f32> { let s = 1.0 - t; return 0.5 * (c[0] * (-t * s * s) + c[1] * (2.0 + t * t * (3.0 * t - 5.0)) + c[2] * (2.0 + s * s * (3.0 * s - 5.0)) + c[3] * (-s * t * t)); }
fn catmull_d(c: array<vec4<f32>, 4>, t: f32) -> vec4<f32> { let s = 1.0 - t; return 0.5 * (c[0] * (-s * s + 2.0 * s * t) + c[1] * (2.0 * t * (3.0 * t - 5.0) + 3.0 * t * t) + c[2] * (2.0 * s * (3.0 * t + 2.0) - 3.0 * s * s) + c[3] * (-2.0 * s * t + t * t)); }
fn segment(i: u32, prim: u32) -> array<vec4<f32>, 4> { let a = insts[i].tris + prim * 16u; return array<vec4<f32>, 4>(w_v4(a), w_v4(a + 4u), w_v4(a + 8u), w_v4(a + 12u)); }
fn ribbon_side(d0: vec4<f32>, p: vec4<f32>, q: vec4<f32>, eps: f32) -> vec3<f32> { var d = d0; if (r_max3(abs(d.xyz)) < eps) { d = q - p; } let n = r_norm(vec3<f32>(d.y, -d.x, 0.0)); return select(n, vec3<f32>(1.0, 0.0, 0.0), all(n == vec3<f32>(0.0))); }
fn cross_z(a: vec3<f32>, b: vec3<f32>) -> f32 { return a.x * b.y - a.y * b.x; }
fn ribbon_quad(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>, tmin: f32, tmax: f32) -> vec3<f32> {
  let no = vec3<f32>(-1.0, 0.0, 0.0); let half_ = cross_z(d, b - d) <= 0.0; let v0 = select(c, a, half_); let v1 = select(d, b, half_); let v2 = select(b, d, half_); let e0 = v2 - v0; let e1 = v0 - v1;
  let u = cross_z(v0, e0); let v = cross_z(v1, e1); if (max(u, v) > 0.0) { return no; } let ng = cross(e1, e0); if (ng.z == 0.0) { return no; }
  let k = 1.0 / ng.z; let t = k * dot(v0, ng); if (!(t >= tmin && t <= tmax)) { return no; } let q = vec2<f32>(u, v) * k; return vec3<f32>(t, select(1.0 - q, q, half_));
}
// Object space ray against a segment: distance, u along it, v across it (-1..1); or -1.
fn ribbon(o: vec3<f32>, rd: vec3<f32>, tmin: f32, tmax: f32, s0: array<vec4<f32>, 4>) -> vec3<f32> {
  var s = s0; let il = 1.0 / length(rd); let d = rd * il; let dx0 = vec3<f32>(0.0, d.z, -d.y); let dx1 = vec3<f32>(-d.z, 0.0, d.x); let x = normalize(select(dx1, dx0, dot(dx0, dx0) > dot(dx1, dx1))); let y = normalize(cross(d, x)); let z = d * il;
  var c: array<vec4<f32>, 4>; var m = 0.0; for (var i = 0u; i < 4u; i++) { let q = s[i].xyz - o; c[i] = vec4<f32>(dot(x, q), dot(y, q), dot(z, q), s[i].w); m = max(m, max(r_max3(abs(c[i].xyz)), abs(c[i].w))); }
  let eps = 4.0 * 1.1920929e-7 * m; var p0 = catmull(c, 0.0); var w0 = ribbon_side(catmull_d(c, 0.0), p0, catmull(c, 0.25), eps) * p0.w;
  for (var i = 0u; i < 4u; i++) {
    let u = f32(i) * 0.25; let p1 = catmull(c, u + 0.25); let w1 = ribbon_side(catmull_d(c, u + 0.25), p0, p1, eps) * p1.w; let dp = p1.xy - p0.xy; let num = dp.x * p0.y - dp.y * p0.x; let rad = max(p0.w, p1.w);
    if (num * num <= rad * rad * dot(dp, dp)) { let h = ribbon_quad(p0.xyz + w0, p1.xyz + w1, p1.xyz - w1, p0.xyz - w0, tmin, tmax); if (h.x >= 0.0 && h.x > 2.0 * mix(p0.w, p1.w, h.y) * il) { return vec3<f32>(h.x, u + h.y * 0.25, 2.0 * h.z - 1.0); } }
    p0 = p1; w0 = w1;
  }
  return vec3<f32>(-1.0, 0.0, 0.0);
}
fn hair_test(inst: u32, prim: u32, r: Ray, tmax: f32) -> vec3<f32> { var i = insts[inst]; return ribbon(i_lpoint(&i, r.o), i_lvector(&i, r.d), r.tmin, tmax, segment(inst, prim)); }

// Nearest hit for rays of the kinds in `visible` (its upper half asks for shadow catchers only); triangle `skip` is passed by.
// The fast way lets the hardware take every triangle; only when it gives back `skip` itself is each candidate looked at.
fn nearest(r: Ray, visible: u32, skip: vec2<u32>) -> Found {
  if (LINKS && shade_set != NO_SET) { return nearest_with(r, visible, skip, RQ_NO_OPAQUE); }
  let first = nearest_with(r, visible, vec2<u32>(NONE), 0u); if (skip.x == NONE || first.inst != skip.x || first.prim != skip.y) { return first; } return nearest_with(r, visible, skip, RQ_NO_OPAQUE);
}
fn nearest_with(r: Ray, visible: u32, skip: vec2<u32>, flags: u32) -> Found {
  var q: ray_query; let tmax = min(r.tmax, R_INF); if (!(tmax >= r.tmin)) { return Found(r.tmax, 0.0, 0.0, NONE, NONE); }
  if (CATCHERS && visible >= 65536u) { rayQueryInitialize(&q, catcher_tree, RayDesc(flags, visible >> CATCHER_SHIFT, r.tmin, tmax, r.o, r.d)); } else { rayQueryInitialize(&q, scene_tree, RayDesc(flags, visible & 191u, r.tmin, tmax, r.o, r.d)); }
  var best = tmax;
  while (rayQueryProceed(&q)) {
    let c = rayQueryGetCandidateIntersection(&q); if ((c.instance_custom_data == skip.x && c.primitive_index == skip.y) || (LINKS && !in_set(insts[c.instance_custom_data].shades_in, shade_set))) { continue; }
    if (c.kind == RAY_QUERY_INTERSECTION_AABB) { if (HAIR) { let h = hair_test(c.instance_custom_data, c.primitive_index, r, best); if (h.x >= 0.0) { best = h.x; rayQueryGenerateIntersection(&q, h.x); } } }
    else { rayQueryConfirmIntersection(&q); }
  }
  let h = rayQueryGetCommittedIntersection(&q); if (h.kind == RAY_QUERY_INTERSECTION_NONE) { return Found(r.tmax, 0.0, 0.0, NONE, NONE); }
  if (HAIR && h.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { let s = hair_test(h.instance_custom_data, h.primitive_index, r, tmax); return Found(h.t, s.y, s.z, h.instance_custom_data, h.primitive_index); }
  return Found(h.t, h.barycentrics.x, h.barycentrics.y, h.instance_custom_data, h.primitive_index);
}
// Whether anything but the two skipped triangles is in the way.
fn blocked(r: Ray, visible: u32, skip: vec2<u32>, skip2: vec2<u32>) -> bool {
  if (LINKS && shade_set != NO_SET) { return blocked_with(r, visible, skip, skip2, RQ_FIRST | RQ_NO_OPAQUE).x != NONE; }
  let a = blocked_with(r, visible, vec2<u32>(NONE), vec2<u32>(NONE), RQ_FIRST); if (a.x == NONE) { return false; }
  if (!(all(a == skip) || all(a == skip2))) { return true; } return blocked_with(r, visible, skip, skip2, RQ_FIRST | RQ_NO_OPAQUE).x != NONE;
}
fn blocked_with(r: Ray, visible: u32, skip: vec2<u32>, skip2: vec2<u32>, flags: u32) -> vec2<u32> {
  var q: ray_query; let tmax = min(r.tmax, R_INF); if (!(tmax >= r.tmin)) { return vec2<u32>(NONE); }
  if (CATCHERS && visible >= 65536u) { rayQueryInitialize(&q, catcher_tree, RayDesc(flags, visible >> CATCHER_SHIFT, r.tmin, tmax, r.o, r.d)); } else { rayQueryInitialize(&q, scene_tree, RayDesc(flags, visible & 191u, r.tmin, tmax, r.o, r.d)); }
  while (rayQueryProceed(&q)) {
    let c = rayQueryGetCandidateIntersection(&q); let me = vec2<u32>(c.instance_custom_data, c.primitive_index); if (all(me == skip) || all(me == skip2) || (LINKS && !in_set(insts[me.x].shades_in, shade_set))) { continue; }
    if (c.kind == RAY_QUERY_INTERSECTION_AABB) { if (HAIR) { let h = hair_test(me.x, me.y, r, tmax); if (h.x >= 0.0) { rayQueryGenerateIntersection(&q, h.x); } } } else { rayQueryConfirmIntersection(&q); }
  }
  let h = rayQueryGetCommittedIntersection(&q); if (h.kind == RAY_QUERY_INTERSECTION_NONE) { return vec2<u32>(NONE); } return vec2<u32>(h.instance_custom_data, h.primitive_index);
}
// Nearest triangle of one object; mask bit 64 marks the objects that this is ever asked of.
fn nearest_local(r: Ray, inst: u32, skip: u32) -> Found {
  var q: ray_query; let tmax = min(r.tmax, R_INF); if (!(tmax >= r.tmin)) { return Found(r.tmax, 0.0, 0.0, NONE, NONE); } rayQueryInitialize(&q, scene_tree, RayDesc(RQ_NO_OPAQUE, 64u, r.tmin, tmax, r.o, r.d));
  while (rayQueryProceed(&q)) { let c = rayQueryGetCandidateIntersection(&q); if (c.kind == RAY_QUERY_INTERSECTION_TRIANGLE && c.instance_custom_data == inst && c.primitive_index != skip) { rayQueryConfirmIntersection(&q); } }
  let h = rayQueryGetCommittedIntersection(&q); if (h.kind == RAY_QUERY_INTERSECTION_NONE) { return Found(r.tmax, 0.0, 0.0, NONE, NONE); } return Found(h.t, h.barycentrics.x, h.barycentrics.y, inst, h.primitive_index);
}

// The front of a triangle, seen head on.
fn surface(inst: u32, prim: u32, u: f32, v: f32) -> Hit {
  var i = insts[inst]; let t = tri_of(&i, prim); let n = i_normal(&i, r_norm(cross(t.b - t.a, t.c - t.a))); var h: Hit; h.normal = n;
  // The top bit of a triangle's face number: smooth.
  if ((words[i.faces + prim] >> 31u) != 0u) {
    let c = i.corners + prim * 3u; let a = w_v3(i.normals + words[c] * 3u); let b = w_v3(i.normals + words[c + 1u] * 3u); let d = w_v3(i.normals + words[c + 2u] * 3u); let w = 1.0 - u - v; var m: vec3<f32>;
    // Under uneven scale the order matters; see Inst::corners_first in xen-render.
    if ((i.flags & INST_CORNERS_FIRST) != 0u) { m = r_norm(i_normal(&i, a) * w + i_normal(&i, b) * u + i_normal(&i, d) * v); } else { m = i_normal(&i, a * w + b * u + d * v); } if (any(m != vec3<f32>(0.0))) { h.normal = m; }
  }
  h.position = i_point(&i, t.a * (1.0 - u - v) + t.b * u + t.c * v); h.ng = n; h.incoming = n; h.u = u; h.v = v; h.dpdu = i_vector(&i, t.b - t.a); h.dpdv = i_vector(&i, t.c - t.a); h.instance = inst; h.prim = prim; return h;
}
const HF_BACK: u32 = 256u; const HF_CURVE: u32 = 512u;
fn hit_of(f: Found, o: vec3<f32>, d: vec3<f32>, dp: f32) -> Hit {
  var h: Hit;
  if (HAIR && (insts[f.inst].flags & INST_HAIR) != 0u) {
    var i = insts[f.inst]; let lo = i_lpoint(&i, o); let lr = i_lvector(&i, d); let ld = normalize(lr); let tan_ = catmull_d(segment(f.inst, f.prim), f.u).xyz; let t = r_norm_or(tan_, vec3<f32>(1.0, 0.0, 0.0)); let b = r_norm_or(cross(t, -ld), r_ortho(t).a);
    h.position = i_point(&i, lo + lr * f.t); h.normal = i_normal(&i, r_norm_or(b * f.v - r_norm(cross(t, b)) * r_sqrt(1.0 - f.v * f.v), -ld)); h.ng = -d; h.u = f.u; h.v = f.v; h.dpdu = i_vector(&i, tan_); h.dpdv = cross(h.dpdu, -d); h.instance = f.inst; h.prim = f.prim; h.flags = HF_CURVE;
  } else { h = surface(f.inst, f.prim, f.u, f.v); }
  h.incoming = -d; h.ray_length = f.t; if ((h.flags & HF_CURVE) == 0u && dot(h.ng, d) > 0.0) { h.flags |= HF_BACK; h.ng = -h.ng; h.normal = -h.normal; h.dpdu = -h.dpdu; h.dpdv = -h.dpdv; }
  if (dp > 0.0) { let f2 = r_ortho(h.ng); h.dpdx = f2.a * dp; h.dpdy = f2.b * dp; } return h;
}
fn sky_hit(d: vec3<f32>, dd: f32) -> Hit { let f = r_ortho(-d); var h: Hit; h.position = d; h.ray_length = 3.4028234e38; h.normal = -d; h.ng = -d; h.incoming = -d; h.dpdu = f.a; h.dpdv = f.b; h.dpdx = f.a * dd; h.dpdy = f.b * dd; h.instance = NONE; h.prim = NONE; return h; }
// Whether a ray that starts on this triangle clearly passes through it: then leaving the triangle out is safe.
fn starts_inside(o: vec3<f32>, d: vec3<f32>, t: Tri) -> bool {
  let v0 = t.a - o; let v1 = t.b - o; let v2 = t.c - o; let u = dot(cross(v2 + v0, v2 - v0), d); let v = dot(cross(v0 + v1, v0 - v1), d); let w = dot(cross(v1 + v2, v1 - v2), d); let eps = 1.1920929e-7 * abs(u + v + w); return min(min(u, v), w) >= eps || max(max(u, v), w) <= -eps;
}
fn leave(h: ptr<function, Hit>, p: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
  var i = insts[(*h).instance]; if ((i.flags & INST_HAIR) != 0u) { return p; } if (starts_inside(i_lpoint(&i, p), i_lvector(&i, d), tri_of(&i, (*h).prim))) { return p; } return r_offset(p, select((*h).ng, -(*h).ng, dot(d, (*h).ng) < 0.0));
}
fn lift_near(p: vec3<f32>, q: vec3<f32>, r: vec3<f32>, n: vec3<f32>, at: vec3<f32>, side: f32) -> f32 { let top = max(max(dot((q - p) * side, n), dot((r - p) * side, n)), 0.0); return max(dot((p - at) * side, n) + top, 0.0); }
// xyz: start of a shadow ray, lifted onto the smooth surface (Cycles' terminator fix); w = 0: it may meet its own triangle.
fn smooth_offset(h: ptr<function, Hit>, d: vec3<f32>) -> vec4<f32> {
  var i = insts[(*h).instance]; let same = vec4<f32>((*h).position, 1.0); let cut = i.terminator; if ((i.flags & INST_HAIR) != 0u || cut <= 0.0) { return same; } let t = (*h).prim; if ((words[i.faces + t] >> 31u) == 0u) { return same; }
  var nl = dot((*h).normal, d); let ng = select((*h).ng, -(*h).ng, nl < 0.0); nl = abs(nl); let gl = dot(ng, d); var k = clamp(1.0 - gl / cut, 0.0, 1.0); if (nl < cut) { k = clamp(2.0 - (gl + nl) / cut, 0.0, 1.0); } if (k <= 0.0) { return same; }
  let p = tri_of(&i, t); let c = i.corners + t * 3u; let n0 = w_v3(i.normals + words[c] * 3u); let n1 = w_v3(i.normals + words[c + 1u] * 3u); let n2 = w_v3(i.normals + words[c + 2u] * 3u); let u = 1.0 - (*h).u - (*h).v; let v = (*h).u; let w = (*h).v;
  let at = p.a * u + p.b * v + p.c * w; let nn = n0 * u + n1 * v + n2 * w; let world = i_normal(&i, nn); if (all(world == vec3<f32>(0.0))) { return same; } let up = i_vector(&i, nn);
  let a = dot(n2 - n0, p.a - p.c); let b = dot(n2 - n1, p.b - p.c); let e = dot(n1 - n0, p.b - p.a); var lift = a * u * (u - 1.0) + (a + b + e) * u * v + b * v * (v - 1.0); let side = select(-1.0, 1.0, dot(world, ng) > 0.0);
  let m = min(min(lift_near(p.a, p.b, p.c, n0, at, side), lift_near(p.b, p.c, p.a, n1, at, side)), lift_near(p.c, p.a, p.b, n2, at, side)); if (side > 0.0) { lift = max(m, lift * 0.5); } else { lift = min(-m, lift * 0.5); }
  return vec4<f32>((*h).position + up * (lift * k), select(0.0, 1.0, gl > 0.0));
}
