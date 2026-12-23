// What moves while the shutter is open. Every path has a moment of its own, found again from its pixel and sample. Moving objects are boxes to the
// hardware, one around everywhere each triangle, hair or point gets to; what is in them is tested here at the ray's moment. As xen-render's
// motion.rs, whose blending of matrices follows Cycles (util/transform.h, Apache-2.0).
var<private> ray_time: f32 = 0.0;
// The stretch between two keys, and how far along it.
struct Key { i: u32, k: f32 }
fn key_at(n: u32, times: u32) -> Key { var i = 0u; while (i + 2u < n && w_f(times + i + 1u) <= ray_time) { i += 1u; } let a = w_f(times + i); let b = w_f(times + i + 1u); if (b > a) { return Key(i, clamp((ray_time - a) / (b - a), 0.0, 1.0)); } return Key(i, 0.0); }
fn turned(q: vec4<f32>) -> mat3x3<f32> { let a = q.xyz * 2.0; let xx = q.x * a.x; let yy = q.y * a.y; let zz = q.z * a.z; let xy = q.x * a.y; let xz = q.x * a.z; let yz = q.y * a.z; let w = a * q.w; return mat3x3<f32>(1.0 - yy - zz, xy + w.z, xz - w.y, xy - w.z, 1.0 - xx - zz, yz + w.x, xz + w.y, yz - w.x, 1.0 - xx - yy); }
struct Pose { m: mat3x3<f32>, at: vec3<f32> }
// A track: number of keys, where their times and their parts are; a part is a turn, a place and the rest of the matrix.
fn track_at(track: u32) -> Pose {
  let key = key_at(words[track], words[track + 1u]); let a = words[track + 2u] + 16u * key.i; let b = a + 16u; let t = key.k; let p = w_v4(a); let o = w_v4(b); let c = dot(p, o); var q: vec4<f32>;
  if (c > 0.9995) { q = normalize(p * (1.0 - t) + o * t); } else { let th = acos(clamp(c, -1.0, 1.0)); q = p * cos(th * t) + normalize(o - p * c) * sin(th * t); }
  let x = mat3x3<f32>(w_v3(a + 7u), w_v3(a + 10u), w_v3(a + 13u)); let y = mat3x3<f32>(w_v3(b + 7u), w_v3(b + 10u), w_v3(b + 13u)); return Pose(turned(q) * (x * (1.0 - t) + y * t), mix(w_v3(a + 4u), w_v3(b + 4u), t));
}
// An object at the ray's moment.
fn inst_of(k: u32) -> Inst {
  var i = insts[k]; if (!MOTION || i.flow == NONE || words[i.flow] == 0u) { return i; } let p = track_at(i.flow); let r = transpose(p.m); i.w0 = vec4<f32>(r[0], p.at.x); i.w1 = vec4<f32>(r[1], p.at.y); i.w2 = vec4<f32>(r[2], p.at.z);
  let a = p.m[0]; let b = p.m[1]; let c = p.m[2]; let x = cross(b, c); let y = cross(c, a); let z = cross(a, b); let d = 1.0 / dot(a, x); i.l0 = vec4<f32>(x * d, -dot(x, p.at) * d); i.l1 = vec4<f32>(y * d, -dot(y, p.at) * d); i.l2 = vec4<f32>(z * d, -dot(z, p.at) * d); return i;
}
fn bends(i: ptr<function, Inst>) -> bool { return MOTION && (*i).flow != NONE && words[(*i).flow + 3u] != 0u; }
// A shape that changes: number of keys, their times, the first key's numbers and how many each has, the same of the corner normals.
fn bent(i: ptr<function, Inst>, normals: bool, at: u32) -> vec3<f32> { let f = (*i).flow; let key = key_at(words[f + 3u], words[f + 4u]); let a = words[f + select(5u, 7u, normals)]; let n = words[f + select(6u, 8u, normals)]; let q = a + n * key.i + at; return mix(w_v3(q), w_v3(q + n), key.k); }
fn bent4(i: ptr<function, Inst>, at: u32) -> vec4<f32> { let f = (*i).flow; let key = key_at(words[f + 3u], words[f + 4u]); let q = words[f + 5u] + words[f + 6u] * key.i + at; return mix(w_v4(q), w_v4(q + words[f + 6u]), key.k); }
fn normal_of(i: ptr<function, Inst>, corner: u32) -> vec3<f32> { if (bends(i)) { return bent(i, true, corner * 3u); } return w_v3((*i).normals + corner * 3u); }
fn cam_now() -> mat4x4<f32> { if (!MOTION || P.cam_way == NONE) { return P.cam_world; } let p = track_at(P.cam_way); return mat4x4<f32>(vec4<f32>(p.m[0], 0.0), vec4<f32>(p.m[1], 0.0), vec4<f32>(p.m[2], 0.0), vec4<f32>(p.at, 1.0)); }
// A triangle as xen-render's bvh.rs tests it (Woop and others 2013): distance and the weights of the second and third corner, or -1.
fn tri_test(o: vec3<f32>, d: vec3<f32>, tmin: f32, tmax: f32, t: Tri) -> vec3<f32> {
  let no = vec3<f32>(-1.0, 0.0, 0.0); let m = abs(d); var z = 2u; if (m.x > m.y) { if (m.x > m.z) { z = 0u; } } else if (m.y > m.z) { z = 1u; } let x = (z + 1u) % 3u; let y = (z + 2u) % 3u; let s = vec3<f32>(d[x] / d[z], d[y] / d[z], 1.0 / d[z]);
  let p = t.a - o; let q = t.b - o; let r = t.c - o; let a = vec3<f32>(p[x] - s.x * p[z], p[y] - s.y * p[z], p[z]); let b = vec3<f32>(q[x] - s.x * q[z], q[y] - s.y * q[z], q[z]); let c = vec3<f32>(r[x] - s.x * r[z], r[y] - s.y * r[z], r[z]);
  let u = c.x * b.y - c.y * b.x; let v = a.x * c.y - a.y * c.x; let w = b.x * a.y - b.y * a.x; if (!((u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0))) { return no; } let det = u + v + w; if (det == 0.0) { return no; }
  let k = 1.0 / det; let at = (u * a.z + v * b.z + w * c.z) * s.z * k; if (!(at >= tmin && at <= tmax)) { return no; } return vec3<f32>(at, v * k, w * k);
}
