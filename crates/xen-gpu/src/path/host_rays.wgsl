// Ambient occlusion and bevel nodes: only for programs that use them.
fn xen_ao(h: ptr<function, Hit>, n0: vec3<f32>, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32 {
  if (!now.live || (*h).instance == NONE || samples == 0u) { return 1.0; } let n = select(n0, -n0, inside); var open = 0u; var tmax = R_INF; if (distance > 0.0) { tmax = distance; } let me = vec2<u32>((*h).instance, (*h).prim);
  for (var k = 0u; k < samples; k++) {
    let d = r_cos_hemisphere(n, r_branch2(now.rng, D_AO, k, samples)).xyz; let r = Ray(leave(h, (*h).position, d), 0.0, d, tmax);
    if (only_local) { if (nearest_local(r, me.x, me.y).inst == NONE) { open += 1u; } } else if (!blocked(r, SEE_SHADOW, me, me)) { open += 1u; }
  }
  return f32(open) / f32(samples);
}
fn h_quintic(xi: f32) -> f32 { var x = 0.25; for (var k = 0u; k < 10u; k++) { let x2 = x * x; let n = 1.0 - x; let f = 10.0 * x2 - 20.0 * x2 * x + 15.0 * x2 * x2 - 4.0 * x2 * x2 * x - xi; let d = 20.0 * x * n * n * n; if (abs(f) < 1e-6 || d == 0.0) { break; } x = clamp(x - f / d, 0.0, 1.0); } return x; }
fn h_cubic(x: f32, radius: f32) -> f32 { if (x >= radius) { return 0.0; } let k = 1.0 - x / radius; return k * k * k; }
// Christensen and others: probe a disk along one of three axes and average the normals found (as Cycles).
fn xen_bevel(h: ptr<function, Hit>, radius: f32, samples: u32) -> vec3<f32> {
  if ((*h).instance == NONE || !(radius > 0.0) || samples == 0u || now.sharp < 8.0 || ((*h).flags & HF_CURVE) != 0u || (insts[(*h).instance].flags & INST_HAIR) != 0u) { return (*h).normal; } var sum = vec3<f32>(0.0);
  for (var k = 0u; k < samples; k++) {
    let q = r_branch2(now.rng, D_BEVEL, k, samples); var pr = h_probe((*h).ng, q.x); let phi = R_TAU * pr.rest; let rr = h_quintic(q.y) * radius; let height = r_sqrt(radius * radius - rr * rr); let o = (*h).position + pr.a * height + (pr.b * cos(phi) + pr.c * sin(phi)) * rr; let c = h_cubic(rr, radius);
    var r = Ray(o, 0.0, -pr.a, 2.0 * height); var last = NONE;
    // One after another, nearest first.
    for (var n = 0u; n < 64u && c > 0.0; n++) { let f = nearest_local(r, (*h).instance, last); if (f.inst == NONE) { break; } let s = surface(f.inst, f.prim, f.u, f.v); sum += s.normal * (h_probe_weight(&pr, s.ng) * h_cubic(distance(s.position, (*h).position), radius) / c); r.tmin = r_next(f.t); last = f.prim; }
  }
  let n = r_norm(sum); if (all(n == vec3<f32>(0.0))) { return (*h).normal; } return select(n, -n, ((*h).flags & HF_BACK) != 0u);
}
