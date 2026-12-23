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
fn tri_of(i: ptr<function, Inst>, prim: u32) -> Tri { if (bends(i)) { return Tri(bent(i, false, prim * 9u), bent(i, false, prim * 9u + 3u), bent(i, false, prim * 9u + 6u)); } let a = (*i).tris + prim * 9u; return Tri(w_v3(a), w_v3(a + 3u), w_v3(a + 6u)); }
fn world_tri(i: ptr<function, Inst>, prim: u32) -> Tri { let t = tri_of(i, prim); return Tri(i_point(i, t.a), i_point(i, t.b), i_point(i, t.c)); }
// A slot is three words: shader, where its attribute sources start, and the medium inside.
fn slot_of(i: ptr<function, Inst>, prim: u32) -> u32 { if ((*i).tri_slot == NONE) { return (*i).slots; } let w = words[(*i).tri_slot + prim / 2u]; return (*i).slots + 3u * ((w >> (16u * (prim & 1u))) & 0xffffu); }
fn shader_at(inst: u32, prim: u32) -> u32 { var i = inst_of(inst); return words[slot_of(&i, prim)]; }

fn catmull(c: array<vec4<f32>, 4>, t: f32) -> vec4<f32> { let s = 1.0 - t; return 0.5 * (c[0] * (-t * s * s) + c[1] * (2.0 + t * t * (3.0 * t - 5.0)) + c[2] * (2.0 + s * s * (3.0 * s - 5.0)) + c[3] * (-s * t * t)); }
fn catmull_d(c: array<vec4<f32>, 4>, t: f32) -> vec4<f32> { let s = 1.0 - t; return 0.5 * (c[0] * (-s * s + 2.0 * s * t) + c[1] * (2.0 * t * (3.0 * t - 5.0) + 3.0 * t * t) + c[2] * (2.0 * s * (3.0 * t + 2.0) - 3.0 * s * s) + c[3] * (-2.0 * s * t + t * t)); }
fn segment(i: u32, prim: u32) -> array<vec4<f32>, 4> { if (MOTION) { var q = insts[i]; if (bends(&q)) { let a = prim * 16u; return array<vec4<f32>, 4>(bent4(&q, a), bent4(&q, a + 4u), bent4(&q, a + 8u), bent4(&q, a + 12u)); } } let a = insts[i].tris + prim * 16u; return array<vec4<f32>, 4>(w_v4(a), w_v4(a + 4u), w_v4(a + 8u), w_v4(a + 12u)); }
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
// Hair with a round section: cylinders around ever smaller pieces, then Newton's method, as xen-render's round.rs (Embree's way, by way of
// Cycles' curve_intersect.h, Apache-2.0).
const FAR: f32 = 3.4028234e38; const EPS: f32 = 1.1920929e-7;
fn catmull_dd(c: array<vec4<f32>, 4>, t: f32) -> vec4<f32> { return 0.5 * (c[0] * (4.0 - 6.0 * t) + c[1] * (18.0 * t - 10.0) + c[2] * (8.0 - 18.0 * t) + c[3] * (6.0 * t - 2.0)); }
// Where a ray from the origin is inside the endless cylinder, and how far along the axis it enters and leaves; x > y: nowhere.
fn cylinder(a: vec3<f32>, b: vec3<f32>, r: f32, d: vec3<f32>) -> vec4<f32> {
  let no = vec4<f32>(FAR, -FAR, 0.0, 0.0); let l = 1.0 / length(b - a); let p = (b - a) * l; let dd = dot(d, d); let dz = dot(p, d); let oz = -dot(p, a); let k = dd - dz * dz; let h = 2.0 * (-dot(d, a) - dz * oz); let c = dot(a, a) - oz * oz - r * r; let q = h * h - 4.0 * k * c; if (!(q >= 0.0)) { return no; }
  if (abs(k) < 16.0 * EPS * max(abs(dd), dz * dz)) { return select(no, vec4<f32>(-FAR, FAR, 0.0, 0.0), c <= 0.0); } let w = sqrt(q); let m = 0.5 / k; let s = (-h - w) * m; let t = (-h + w) * m; return vec4<f32>(s, t, (s * dz + oz) * l, (t * dz + oz) * l);
}
// The range of a ray from the origin that lies in front of a plane.
fn half_space(p: vec3<f32>, n: vec3<f32>, d: vec3<f32>) -> vec2<f32> { let k = dot(d, n); let none = abs(k) < 1e-18; let t = dot(p, n) / select(k, 1.0, none); return vec2<f32>(select(t, -FAR, none || k < 0.0), select(t, FAR, none || k > 0.0)); }
fn from_line(p: vec3<f32>, q: vec3<f32>) -> f32 { let n = cross(p, q); return dot(n, n) / max(dot(q, q), 1e-38); }
fn polish(d: vec3<f32>, tmin: f32, tmax: f32, dt: f32, c: array<vec4<f32>, 4>, u0: f32, t0: f32) -> vec3<f32> {
  var u = u0; var t = t0; let ld = length(d); var big = 0.0; var top = 0.0; for (var i = 0u; i < 4u; i++) { let a = abs(c[i]); big = max(big, max(r_max3(a.xyz), a.w)); top = max(top, c[i].w); } let e = 16.0 * EPS; let ep = e * big; let no = vec3<f32>(-1.0, 0.0, 0.0);
  for (var k = 0u; k < 5u; k++) {
    let q = d * t; let eq = e * ld * t; let p4 = catmull(c, u); let d4 = catmull_d(c, u); let dd = catmull_dd(c, u).xyz; let dp = d4.xyz; let x = q - p4.xyz; let lx = length(x); let ex = max(eq, ep);
    let n2 = dot(dp, dp); let n1 = sqrt(n2); let dir = dp / n1; let turn = (dd * n2 - dp * dot(dp, dd)) / (n2 * n1); let f = dot(x, dir); let ef = lx * ep + ex + ep / n1 * (1.0 + lx); let fu = dot(x, turn) - dot(dp, dir); let ft = dot(d, dir);
    let m = dot(x, x) - f * f; let ku = -dot(x, dp) - f * fu; let kt = dot(x, d) - f * ft; let i = 1.0 / sqrt(m); let g = sqrt(m) - p4.w; let eg = ex + ef + e * top; let gu = ku * i - d4.w; let gt = kt * i;
    let det = 1.0 / (fu * gt - gu * ft); u -= (gt * f - ft * g) * det; t -= (fu * g - gu * f) * det;
    if (abs(f) < ef && abs(g) < eg) { let at = t + dt; if (!(at >= tmin && at <= tmax) || !(u >= 0.0 && u <= 1.0)) { return no; } let o = normalize(x); let ng = cross(cross(dp, o), o * d4.w + dp); if (dot(d, ng) > 0.0) { return no; } return vec3<f32>(at, u, 0.0); }
  }
  return no;
}
fn thick(o: vec3<f32>, d: vec3<f32>, tmin: f32, tmax0: f32, s: array<vec4<f32>, 4>) -> vec3<f32> {
  var tmax = tmax0; let mid = (s[0].xyz + s[1].xyz + s[2].xyz + s[3].xyz) * 0.25; let dt = dot(mid - o, d) / dot(d, d); let to = vec4<f32>(o + d * dt, 0.0); let c = array<vec4<f32>, 4>(s[0] - to, s[1] - to, s[2] - to, s[3] - to);
  var stack: array<vec3<f32>, 4>; var depth = 0u; var best = vec3<f32>(-1.0, 0.0, 0.0); var u0 = 0.0; var u1 = 1.0; var i = 0u;
  loop {
    while (i < 2u) {
      let step = f32(i) * 0.5; i += 1u; let span = u1 - u0; let v0 = u0 + span * step; let v1 = u0 + span * (step + 0.5); let k = span / 6.0;
      let p0 = catmull(c, v0); let p3 = catmull(c, v1); let d0 = catmull_d(c, v0) * k; let d3 = catmull_d(c, v1) * k; let p1 = p0 + d0; let p2 = p3 - d3; let axis = (p3 - p0).xyz; let off = sqrt(max(from_line(d0.xyz, axis), from_line(d3.xyz, axis)));
      let outer = (max(max(p0.w, p1.w), max(p2.w, p3.w)) + off) * (1.0 + 2.0 * EPS); let inner = max((min(min(p0.w, p1.w), min(p2.w, p3.w)) - off) * (1.0 - 2.0 * EPS), 0.0); let a = p0.xyz; let b = p3.xyz;
      let q = cylinder(a, b, outer, d); if (q.x > q.y) { continue; } let h0 = half_space(a, d0.xyz, d); let h1 = half_space(b, -d3.xyz, d); let lo = max(max(tmin - dt, q.x), max(h0.x, h1.x)); let hi = min(min(tmax - dt, q.y), min(h0.y, h1.y)); if (!(lo <= hi)) { continue; }
      let n = cylinder(a, b, inner, d); let near = vec2<f32>(lo, min(hi, n.x)); let far = vec2<f32>(max(lo, n.y), hi); let ok0 = near.x - near.y < 1e-3; let ok1 = far.x - far.y < 1e-3 && far.x + dt >= tmin && far.x + dt <= tmax; if (!ok0 && !ok1) { continue; }
      if (depth < 4u) { stack[depth] = vec3<f32>(u0, u1, f32(i)); depth += 1u; u0 = v0; u1 = v1; i = 0u; continue; }
      if (ok0) { let h = polish(d, tmin, tmax, dt, c, u0 + span * (step + clamp(q.z, 0.0, 1.0)) / 3.0, near.x); if (h.x >= 0.0) { best = h; tmax = h.x; } } if (ok1) { let h = polish(d, tmin, tmax, dt, c, u0 + span * (step + clamp(q.w, 0.0, 1.0)) / 3.0, far.y); if (h.x >= 0.0) { best = h; tmax = h.x; } }
    }
    if (depth == 0u) { break; } depth -= 1u; u0 = stack[depth].x; u1 = stack[depth].y; i = u32(stack[depth].z);
  }
  return best;
}
// The front of a sphere.
fn ball(o: vec3<f32>, d: vec3<f32>, tmin: f32, tmax: f32, p: vec4<f32>) -> vec3<f32> { let k = 1.0 / dot(d, d); let c = p.xyz - o; let m = dot(c, d) * k; let l = c - d * m; let l2 = dot(l, l); let r2 = p.w * p.w; if (!(l2 <= r2)) { return vec3<f32>(-1.0, 0.0, 0.0); } let t = m - sqrt((r2 - l2) * k); return select(vec3<f32>(-1.0, 0.0, 0.0), vec3<f32>(t, 0.0, 0.0), t >= tmin && t <= tmax); }
fn hair_test(inst: u32, prim: u32, r: Ray, tmax: f32) -> vec3<f32> {
  var i = inst_of(inst); if (MOTION && (i.flags & INST_HAIR) == 0u) { return tri_test(i_lpoint(&i, r.o), i_lvector(&i, r.d), r.tmin, tmax, tri_of(&i, prim)); }
  if ((i.flags & INST_BALL) != 0u) { return ball(i_lpoint(&i, r.o), i_lvector(&i, r.d), r.tmin, tmax, w_v4(i.tris + prim * 4u)); }
  if (ROUND && (i.flags & INST_ROUND) != 0u) { return thick(i_lpoint(&i, r.o), i_lvector(&i, r.d), r.tmin, tmax, segment(inst, prim)); } return ribbon(i_lpoint(&i, r.o), i_lvector(&i, r.d), r.tmin, tmax, segment(inst, prim)); }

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
    if (c.kind == RAY_QUERY_INTERSECTION_AABB) { if (HAIR) { let h = hair_test(c.instance_custom_data, c.primitive_index, r, best); if (h.x >= 0.0) { best = h.x; let k = rayQueryGetCommittedIntersection(&q); if (k.kind == RAY_QUERY_INTERSECTION_NONE || h.x < k.t) { rayQueryGenerateIntersection(&q, h.x); } } } }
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
  var q: ray_query; let tmax = min(r.tmax, R_INF); var best = tmax; if (!(tmax >= r.tmin)) { return Found(r.tmax, 0.0, 0.0, NONE, NONE); } rayQueryInitialize(&q, scene_tree, RayDesc(RQ_NO_OPAQUE, 64u, r.tmin, tmax, r.o, r.d));
  while (rayQueryProceed(&q)) {
    let c = rayQueryGetCandidateIntersection(&q); if (c.instance_custom_data != inst || c.primitive_index == skip) { continue; }
    if (c.kind == RAY_QUERY_INTERSECTION_TRIANGLE) { rayQueryConfirmIntersection(&q); } else if (HAIR) { let h = hair_test(inst, c.primitive_index, r, best); if (h.x >= 0.0) { best = h.x; let k = rayQueryGetCommittedIntersection(&q); if (k.kind == RAY_QUERY_INTERSECTION_NONE || h.x < k.t) { rayQueryGenerateIntersection(&q, h.x); } } }
  }
  let h = rayQueryGetCommittedIntersection(&q); if (h.kind == RAY_QUERY_INTERSECTION_NONE) { return Found(r.tmax, 0.0, 0.0, NONE, NONE); }
  if (HAIR && h.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { let s = hair_test(inst, h.primitive_index, r, tmax); return Found(h.t, s.y, s.z, inst, h.primitive_index); } return Found(h.t, h.barycentrics.x, h.barycentrics.y, inst, h.primitive_index);
}

// The front of a triangle, seen head on.
fn surface(inst: u32, prim: u32, u: f32, v: f32) -> Hit {
  var i = inst_of(inst); let t = tri_of(&i, prim); let n = i_normal(&i, r_norm(cross(t.b - t.a, t.c - t.a))); var h: Hit; h.normal = n;
  // The top bit of a triangle's face number: smooth.
  if ((words[i.faces + prim] >> 31u) != 0u) {
    let c = i.corners + prim * 3u; let a = normal_of(&i, words[c]); let b = normal_of(&i, words[c + 1u]); let d = normal_of(&i, words[c + 2u]); let w = 1.0 - u - v; var m: vec3<f32>;
    // Under uneven scale the order matters; see Inst::corners_first in xen-render.
    if ((i.flags & INST_CORNERS_FIRST) != 0u) { m = r_norm(i_normal(&i, a) * w + i_normal(&i, b) * u + i_normal(&i, d) * v); } else { m = i_normal(&i, a * w + b * u + d * v); } if (any(m != vec3<f32>(0.0))) { h.normal = m; }
  }
  h.position = i_point(&i, t.a * (1.0 - u - v) + t.b * u + t.c * v); h.ng = n; h.incoming = n; h.u = u; h.v = v; h.dpdu = i_vector(&i, t.b - t.a); h.dpdv = i_vector(&i, t.c - t.a); h.instance = inst; h.prim = prim; return h;
}
const HF_BACK: u32 = 256u; const HF_CURVE: u32 = 512u;
fn hit_of(f: Found, o: vec3<f32>, d: vec3<f32>, dp: f32) -> Hit {
  var h: Hit;
  if (HAIR && (insts[f.inst].flags & INST_BALL) != 0u) { var i = inst_of(f.inst); let at = i_point(&i, w_v3(i.tris + f.prim * 4u)); h.position = o + d * f.t; h.normal = r_norm_or(h.position - at, -d); h.ng = h.normal; h.instance = f.inst; h.prim = f.prim; }
  else if (ROUND && (insts[f.inst].flags & INST_ROUND) != 0u) {
    var i = inst_of(f.inst); let c = segment(f.inst, f.prim); let lr = i_lvector(&i, d); let p = i_lpoint(&i, o) + lr * f.t; let q = p - catmull(c, f.u).xyz; h.position = i_point(&i, p); h.normal = i_normal(&i, select(q, -normalize(lr), all(q == vec3<f32>(0.0)))); h.ng = h.normal; h.u = f.u; h.dpdu = i_vector(&i, catmull_d(c, f.u).xyz); h.dpdv = cross(h.dpdu, h.normal); h.instance = f.inst; h.prim = f.prim; h.flags = HF_CURVE;
  } else if (HAIR && (insts[f.inst].flags & INST_HAIR) != 0u) {
    var i = inst_of(f.inst); let lo = i_lpoint(&i, o); let lr = i_lvector(&i, d); let ld = normalize(lr); let tan_ = catmull_d(segment(f.inst, f.prim), f.u).xyz; let t = r_norm_or(tan_, vec3<f32>(1.0, 0.0, 0.0)); let b = r_norm_or(cross(t, -ld), r_ortho(t).a);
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
  var i = inst_of((*h).instance); if ((i.flags & INST_HAIR) != 0u) { return p; } if (starts_inside(i_lpoint(&i, p), i_lvector(&i, d), tri_of(&i, (*h).prim))) { return p; } return r_offset(p, select((*h).ng, -(*h).ng, dot(d, (*h).ng) < 0.0));
}
fn lift_near(p: vec3<f32>, q: vec3<f32>, r: vec3<f32>, n: vec3<f32>, at: vec3<f32>, side: f32) -> f32 { let top = max(max(dot((q - p) * side, n), dot((r - p) * side, n)), 0.0); return max(dot((p - at) * side, n) + top, 0.0); }
// xyz: start of a shadow ray, lifted onto the smooth surface (Cycles' terminator fix); w = 0: it may meet its own triangle.
fn smooth_offset(h: ptr<function, Hit>, d: vec3<f32>) -> vec4<f32> {
  var i = inst_of((*h).instance); let same = vec4<f32>((*h).position, 1.0); let cut = i.terminator; if ((i.flags & INST_HAIR) != 0u || cut <= 0.0) { return same; } let t = (*h).prim; if ((words[i.faces + t] >> 31u) == 0u) { return same; }
  var nl = dot((*h).normal, d); let ng = select((*h).ng, -(*h).ng, nl < 0.0); nl = abs(nl); let gl = dot(ng, d); var k = clamp(1.0 - gl / cut, 0.0, 1.0); if (nl < cut) { k = clamp(2.0 - (gl + nl) / cut, 0.0, 1.0); } if (k <= 0.0) { return same; }
  let p = tri_of(&i, t); let c = i.corners + t * 3u; let n0 = normal_of(&i, words[c]); let n1 = normal_of(&i, words[c + 1u]); let n2 = normal_of(&i, words[c + 2u]); let u = 1.0 - (*h).u - (*h).v; let v = (*h).u; let w = (*h).v;
  let at = p.a * u + p.b * v + p.c * w; let nn = n0 * u + n1 * v + n2 * w; let world = i_normal(&i, nn); if (all(world == vec3<f32>(0.0))) { return same; } let up = i_vector(&i, nn);
  let a = dot(n2 - n0, p.a - p.c); let b = dot(n2 - n1, p.b - p.c); let e = dot(n1 - n0, p.b - p.a); var lift = a * u * (u - 1.0) + (a + b + e) * u * v + b * v * (v - 1.0); let side = select(-1.0, 1.0, dot(world, ng) > 0.0);
  let m = min(min(lift_near(p.a, p.b, p.c, n0, at, side), lift_near(p.b, p.c, p.a, n1, at, side)), lift_near(p.c, p.a, p.b, n2, at, side)); if (side > 0.0) { lift = max(m, lift * 0.5); } else { lift = min(-m, lift * 0.5); }
  return vec4<f32>((*h).position + up * (lift * k), select(0.0, 1.0, gl > 0.0));
}
