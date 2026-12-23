// The light transport, kernel by kernel: the steps and rules of xen-render's path.rs and film.rs, whose order of events and bounce
// rules follow Cycles' integrator kernels (Apache-2.0). `//#name` starts a kernel.

//#close
// Ends the filling of queues: their lengths become dispatch sizes, and those in `arg` start again from nothing.
@group(3) @binding(0) var<storage, read_write> sizes: array<u32>;
@compute @workgroup_size(1) fn main() {
  for (var q = 0u; q < 16u; q++) { if (((go.mode >> q) & 1u) == 0u) { continue; } let n = min(atomicLoad(&counts[q]), P.slots); atomicStore(&counts[16u + q], n); sizes[q * 3u] = (n + 63u) / 64u; sizes[q * 3u + 1u] = 1u; sizes[q * 3u + 2u] = 1u; if (((go.arg >> q) & 1u) != 0u) { atomicStore(&counts[q], 0u); } }
}

//#wave
// The GPU goes from wave to wave by itself, so that it need not wait for the CPU. A wave: `count` pixels of the list, `samples` samples each.
// Mode 0 begins the next one unless paths of the last are still under way, 1 opens the queue of the paths `start` made, 2 ends a wave whose paths are done.
@group(3) @binding(0) var<storage, read_write> sizes: array<u32>;
fn size(q: u32, n: u32) { sizes[q * 3u] = (n + 63u) / 64u; sizes[q * 3u + 1u] = 1u; sizes[q * 3u + 2u] = 1u; }
@compute @workgroup_size(1) fn main() {
  if (go.mode == 0u) {
    let first = atomicLoad(&counts[W_NEXT]) * go.count; let begins = atomicLoad(&counts[W_BUSY]) == 0u && first < go.arg; atomicStore(&counts[W_BEGUN], select(0u, 1u, begins)); size(Q_START, 0u); if (!begins) { return; }
    let n = min(go.count, go.arg - first); atomicStore(&counts[W_FIRST], first); atomicStore(&counts[W_COUNT], n); atomicAdd(&counts[W_NEXT], 1u); atomicStore(&counts[W_BUSY], 1u); size(Q_START, n * go.samples);
  } else if (go.mode == 1u) {
    if (atomicLoad(&counts[W_BEGUN]) == 0u) { return; } let n = min(atomicLoad(&counts[Q_TRACE_A]), P.slots); atomicStore(&counts[Q_TRACE_A], 0u); atomicStore(&counts[16u + Q_TRACE_A], n); size(Q_TRACE_A, n); atomicStore(&counts[16u + Q_SCATTER], 0u); size(Q_SCATTER, 0u);
  } else {
    let ends = atomicLoad(&counts[W_BUSY]) != 0u && atomicLoad(&counts[16u + Q_TRACE_A]) == 0u && atomicLoad(&counts[16u + Q_SCATTER]) == 0u; size(Q_GATHER, select(0u, atomicLoad(&counts[W_COUNT]), ends)); if (ends) { atomicStore(&counts[W_BUSY], 0u); atomicAdd(&counts[W_DONE], 1u); }
  }
}

//#start
// New paths: slot = position in the pixel list + count * number of the sample.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = g.x; let count = atomicLoad(&counts[W_COUNT]); if (slot >= count * go.samples) { return; } let px = pixels[atomicLoad(&counts[W_FIRST]) + slot % count]; let n = go.sample0 + slot / count; let x = P.origin.x + px % P.window.x; let y = P.origin.y + px / P.window.x;
  sums[slot] = Sum(vec3<f32>(0.0), 0.0); if (P.extra != 0u) { var e: Guide; guides[slot] = e; if (P.extra > 1u) { var x: Extra; x.depth = 1e10; extras[slot] = x; } }
  if (P.catchers != 0u) { let other = slot + P.slots / 2u; sums[other] = sums[slot]; var a: Aside; asides[slot] = a; asides[other] = a; if (P.extra != 0u) { guides[other] = guides[slot]; if (P.extra > 1u) { extras[other] = extras[slot]; } } }
  if (PASSES) { for (var k = 0u; k < plan(L_ROWS) + crypto_count() + 2u; k++) { more[slot + k * P.slots] = vec4<f32>(0.0); if (P.catchers != 0u) { more[slot + P.slots / 2u + k * P.slots] = vec4<f32>(0.0); } } }
  var rng = r_pixel_rng(x, y, n); { var q: Path; q.pixel = px; q.sample = n; ray_time = time_of(&q); } let r = camera_ray(x, y, r_get2(rng, D_FILTER), r_get2(rng, D_LENS)); if (r.tmax < 0.0) { return; } rng.offset += BOUNCE_SETS;
  var p: Path; p.o = r.o; p.tmin = r.tmin; p.d = r.d; p.tmax = r.tmax; p.thr = vec3<f32>(1.0); p.origin = r.o; p.min_pdf = 3.4028234e38; p.keep = 1.0; p.feature = vec3<f32>(1.0); p.dp = P.cam_dp; p.rng = rng; p.see = SEE_CAMERA; p.flags = F_NO_MIS | F_BACKGROUND | select(0u, F_FEATURES, P.features != 0u); p.lamp = NONE; p.pixel = px; p.on = vec2<u32>(NONE); p.sample = n; p.last = NONE;
  paths[slot] = p; if (MEDIA) { st_find(r.o + r.d * r.tmin); st_save(slot, 0u); insides[in_at(slot, 4u)] = vec4<u32>(0u, 0x3f800000u, 0u, NONE); } put(Q_TRACE_A, slot);
}

//#trace
// Moves each path to the next surface. Only what changed of a path is written back: memory is the bottleneck.
fn moved(slot: u32, p: ptr<function, Path>) { paths[slot].tmin = (*p).tmin; paths[slot].keep = (*p).keep; paths[slot].flags = (*p).flags; paths[slot].transparent = (*p).transparent; paths[slot].lamp = (*p).lamp; }
// The chance that the path lives on; along one ray through volumes it only falls, as the same number decides each time.
fn odds(p: ptr<function, Path>, slot: u32) { var sure = (*p).bounce <= P.min_light_bounces; if (p_has(p, F_PASSED)) { sure = (*p).transparent <= P.min_transparent_bounces; } (*p).keep = 1.0; if (!sure) { (*p).keep = min(sqrt(r_max3(abs((*p).thr))), 1.0); } if (MEDIA) { (*p).keep = min((*p).keep, bitcast<f32>(insides[in_at(slot, 4u)].y)); insides[in_at(slot, 4u)].y = bitcast<u32>((*p).keep); } }
fn may_glow(f: Found) -> bool { return (shaders[shader_at(f.inst, f.prim)].may & H_EMISSION) != 0u; }
// With volumes a path that is in one goes to `fog` for each stretch and comes back here with `mode` 1.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(go.from_, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); let short = p_short(&p); if (short) { p.tmax = min(p.tmax, P.fast_distance); paths[slot].tmax = p.tmax; } let back = MEDIA && go.mode == 1u; var f: Found; if (back) { f = founds[slot]; } else { f = nearest(Ray(p.o, p.tmin, p.d, p.tmax), p_sight(&p), p.on); founds[slot] = f; }
  // Lamps are seen but not in the way: the ray goes on behind.
  for (var turn = 0u; turn < 1024u && (MEDIA || P.solid_count != 0u); turn++) {
    var end = f.t; var met = NONE; if (back) { met = insides[in_at(slot, 4u)].w; end = bitcast<f32>(insides[in_at(slot, 5u)].x); } for (var i = 0u; i < P.solid_count && !back; i++) { let k = words[P.solid_lamps + i]; var l = lamps[k]; if (k == p.lamp || !p_sees(&p, l.visible)) { continue; } let x = lamp_hit(&l, p.o, p.d, p.tmin, end); if (x >= 0.0) { met = k; end = x; } }
    if (MEDIA && !back && insides[slot].x != NONE) {
      // Roulette as below, before the volume. What goes straight on is only cut short where nothing can shine through.
      odds(&p, slot); moved(slot, &p); insides[in_at(slot, 4u)].w = met; insides[in_at(slot, 5u)] = vec4<u32>(bitcast<u32>(end), select(0u, 1u, p.keep < 1.0 && r_get1(p.rng, D_TERMINATE) >= p.keep), 0u, 0u); put(Q_FOG, slot); return;
    }
    if (back && insides[in_at(slot, 5u)].y != 0u && met == NONE && f.inst != NONE && !is_hollow(vec2<u32>(f.inst, f.prim)) && !may_glow(f)) { return; } if (met == NONE) { break; }
    if (lamps[met].shader != NONE) { founds[slot] = Found(end, 0.0, 0.0, NONE - 1u, met); moved(slot, &p); put(Q_LAMP, slot); return; }
    lamp_seen(&p, slot, met, end, vec3<f32>(1.0)); p.transparent += 1u; if (p.transparent >= P.transparent_bounces) { return; } p.lamp = met; p.tmin = r_next(end); if (MEDIA) { insides[in_at(slot, 4u)].x += 1u; if (back) { moved(slot, &p); put(go.to, slot); return; } }
  }
  if (f.inst == NONE) { moved(slot, &p); put(Q_SKY, slot); return; }
  if (MEDIA && is_hollow(vec2<u32>(f.inst, f.prim))) { let me = vec2<u32>(f.inst, f.prim); st_load(slot, 0u); st_cross(medium_of(me), is_leaving(me, p.d)); st_save(slot, 0u); p.tmin = r_next(f.t); insides[in_at(slot, 4u)].x += 1u; if (insides[in_at(slot, 4u)].x > 1024u) { return; } moved(slot, &p); put(go.to, slot); return; }
  // Russian roulette, before the shader runs. Glowing surfaces still get to add their light.
  odds(&p, slot);
  if ((p.keep < 1.0 && r_get1(p.rng, D_TERMINATE) >= p.keep) || (short && (shaders[shader_at(f.inst, f.prim)].flags & SH_SEE_THROUGH) == 0u)) { if (!may_glow(f)) { return; } p.flags |= F_END_NEXT; }
  if (CATCHERS && P.catchers != 0u && p_has(&p, F_BACKGROUND) && !p_has(&p, F_CATCHER_HIT) && (insts[f.inst].flags & (INST_CATCHER | INST_HOLDOUT)) == INST_CATCHER) {
    // The path splits: one half goes on as if only the catchers were there.
    asides[slot].met += 1.0; asides[slot].matte.w += r_avg(p.thr); p.flags |= F_CATCHER_HIT; let other = slot + P.slots / 2u; founds[other] = f; var q = p; q.flags |= F_CATCHER_PASS; paths[other] = q; if (MEDIA) { for (var k = 0u; k < 5u; k++) { if (k != 2u && k != 3u) { insides[in_at(other, k)] = insides[in_at(slot, k)]; } } } put(Q_SHADE, other); if (P.transparent_film == 0u) { put(Q_TINT, slot); }
  }
  moved(slot, &p); put(Q_SHADE, slot);
}

//#behind
// The sky behind a shadow catcher; its shader's colour is in `tints`.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) { let slot = take(Q_TINT, g.x); if (slot == NONE) { return; } var p = paths[slot]; if (!p_sees(&p, P.sky_visible)) { return; } var c = P.sky_color; if (P.sky_constant == 0u) { c = tints[slot].xyz; } asides[slot].back += p_clamp(p.thr * c * p_sky(&p), true); }

//#lamp
// A lamp with nodes, met by a ray.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_LAMP, g.x); if (slot == NONE) { return; } var p = paths[slot]; let f = founds[slot]; lamp_seen(&p, slot, f.prim, f.t, tints[slot].xyz); p.transparent += 1u; if (p.transparent >= P.transparent_bounces) { return; } p.lamp = f.prim; p.tmin = r_next(f.t); if (MEDIA) { insides[in_at(slot, 4u)].x += 1u; } paths[slot] = p; put(go.to, slot);
}

//#sky
// Suns and the background, for paths that leave the scene. `arg`: only this lamp (its nodes have run), or NONE for the suns without nodes and the sky.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_SKY, g.x); if (slot == NONE) { return; } var p = paths[slot]; let tint = tints[slot].xyz;
  for (var i = 0u; i < P.sun_count; i++) { let k = words[P.suns + i]; var l = lamps[k]; if (select(l.shader != NONE, k != go.arg, go.arg != NONE) || !p_sees(&p, l.visible) || lamp_hit(&l, p.o, p.d, 0.0, p.tmax) < 0.0) { continue; } lamp_seen(&p, slot, k, R_INF, select(vec3<f32>(1.0), tint, go.arg != NONE)); }
  if (go.arg != NONE) { return; } if (PASSES && p_has(&p, F_FEATURES)) { more_add(slot, plan(L_DEPTH), vec4<f32>(R_INF, 0.0, 0.0, 0.0)); }
  if (P.transparent_film != 0u && p_has(&p, F_BACKGROUND)) { p_clear(&p, slot, r_avg(p.thr)); return; }
  if (!p_sees(&p, P.sky_visible) || P.sky_visible == 0u) { return; } var c = P.sky_color * p_sky(&p); if (P.sky_constant == 0u) { c = tint * p_sky(&p); if (P.env_w != 0u && P.sky_pick != NONE) { c *= p_weigh(&p, env_pdf(p.d), DISTANT + P.sky_pick); } }
  let l = p_add(&p, slot, p.thr * c, p.bounce <= 1u); p_book(&p, slot, l, true, sky_sets()); if (p_has(&p, F_FEATURES) && P.extra != 0u) { guides[slot].albedo += p.feature * select(l, clamp(l, vec3<f32>(0.0), vec3<f32>(1.0)), p.bounce > 0u); }
}

//#surface
// After the material has run: holdouts, light given off, the denoiser's guides and data passes.
fn drop_lobes(slot: u32, n: u32, transparent: bool) { for (var i = 0u; i < n; i++) { if ((lobes[lobe_at(slot, i)].kind == 30u) != transparent) { lobes[lobe_at(slot, i)].kind = 0u; lobes[lobe_at(slot, i)].sample_weight = 0.0; lobes[lobe_at(slot, i)].weight = vec3<f32>(0.0); } } }
fn wanted(k: u32) -> bool { let o = P.only; if (k_diffuse(k) || k_deep(k)) { return (o & 8u) != 0u; } if (k_transmission(k)) { return (o & 32u) != 0u; } if (k_glass(k)) { return (o & 48u) != 0u; } if (k == 30u || k == 0u) { return true; } return (o & 16u) != 0u; }
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_SHADE, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); var h = hits[slot]; var c = heads[slot]; let i = inst_of(h.instance); if (PASSES) { p.flags &= ~F_TELL; } c.emission = r_finite(c.emission); let n = min(c.count, P.lobes);
  if (p_has(&p, F_SCATTERED)) {
    // Out from under the skin: an even, white surface. With bump mapping its normal is the one of the subsurface lobes.
    var m = vec3<f32>(0.0); if ((shaders[shader_at(h.instance, h.prim)].flags & SH_BUMP) != 0u) { for (var k = 0u; k < n; k++) { let l = lobes[lobe_at(slot, k)]; if (k_deep(l.kind)) { m += l.normal * abs(r_avg(l.weight)); } } }
    var l: Closure; l.weight = vec3<f32>(1.0); l.kind = 1u; l.normal = r_norm_or(m, h.normal); l.sample_weight = 1.0; lobes[slot] = l; c.count = 1u; c.flags = 3u; c.normal = h.normal; c.transparent = vec3<f32>(0.0); c.emission = vec3<f32>(0.0); c.holdout = vec3<f32>(0.0); heads[slot] = c; p.flags &= ~F_SCATTERED; paths[slot] = p; put(Q_LIGHT, slot); return;
  }
  if (p_has(&p, F_END)) { drop_lobes(slot, n, true); c.flags &= ~(H_EVAL | H_BSSRDF); }
  if (P.only != 0u && p.bounce == 0u && (p.see & SEE_CAMERA) != 0u) { if ((P.only & 1u) == 0u) { c.emission = vec3<f32>(0.0); } for (var k = 0u; k < n; k++) { if (!wanted(lobes[lobe_at(slot, k)].kind)) { lobes[lobe_at(slot, k)].kind = 0u; lobes[lobe_at(slot, k)].sample_weight = 0.0; lobes[lobe_at(slot, k)].weight = vec3<f32>(0.0); } } }
  var blur = 0.0; if (P.blur_glossy > 0.0 && p.min_pdf < P.blur_glossy) { blur = sqrt(1.0 - p.min_pdf / P.blur_glossy) * 0.5; }
  for (var k = 0u; k < n; k++) {
    let at = lobe_at(slot, k); let kind = lobes[at].kind;
    if (kind == 40u && p_has(&p, F_DIFFUSE_BEFORE)) { var l: Closure; l.weight = lobes[at].weight; l.kind = 1u; l.normal = lobes[at].normal; l.sample_weight = abs(r_avg(l.weight)); lobes[at] = l; c.flags |= 3u; }
    if (blur > 0.0 && k_microfacet(kind)) { lobes[at].alpha_x = max(lobes[at].alpha_x, blur); lobes[at].alpha_y = max(lobes[at].alpha_y, blur); if (blur * blur > 5e-7) { c.flags |= H_EVAL; } }
  }
  let held = (i.flags & INST_HOLDOUT) != 0u;
  if ((held || (c.flags & H_HOLDOUT) != 0u) && p_has(&p, F_BACKGROUND)) { var q = c.holdout; if (held) { q = vec3<f32>(1.0) - c.transparent; drop_lobes(slot, n, true); c.emission = vec3<f32>(0.0); c.flags &= H_TRANSPARENT; } p_clear(&p, slot, r_avg(q * p.thr)); if (r_min3(q) >= 1.0) { return; } }
  if (any(c.emission != vec3<f32>(0.0)) && p_linked(&p, i.sets) && p_sees(&p, i.visible) && !((i.flags & INST_HIDDEN) != 0u && p_has(&p, F_CATCHER_PASS))) {
    var k = NONE; if (i.glow_base != NONE) { k = words[P.glow_of + i.glow_base + h.prim]; } var m = 1.0; if (k != NONE && !p_has(&p, F_NO_MIS)) { var j = i; m = p_weigh(&p, tri_pdf(world_tri(&j, h.prim), p.origin, p.d, h.ray_length), k); }
    if (p.bounce == 0u) { p.flags |= F_AT_START; } p_shine(&p, slot, c.emission * m, i.sets); p.flags &= ~F_AT_START;
  }
  if (p_has(&p, F_END_NEXT) || p.keep == 0.0) { return; } p.thr /= p.keep; if (RECORD) { if (PASSES) { tell(&p, slot, &h, &c, n); } record(&p, slot, &h, &c, n); } heads[slot] = c; paths[slot] = p; put(Q_LIGHT, slot);
}

//#record
// Data passes and what guides the denoiser: the colour and normal of the first surface that is not a mirror.
fn record(p: ptr<function, Path>, slot: u32, h: ptr<function, Hit>, c: ptr<function, Head>, count: u32) {
  if (p_has(p, F_CATCHER_PASS)) { return; } var shown = vec3<f32>(0.0); var n = vec3<f32>(0.0); var soft = vec3<f32>(0.0); var mirror = vec3<f32>(0.0); var clear = vec3<f32>(0.0); var sum = 0.0; var rough = 0.0; var edge = 0.0; let features = p_has(p, F_FEATURES);
  for (var k = 0u; k < count; k++) {
    var l = lobes[lobe_at(slot, k)]; if (l.kind == 0u || l.kind == 31u) { continue; } if (l.kind == 30u) { clear += l.weight; continue; } shown += l.normal * abs(r_avg(l.weight)); if (!features) { continue; }
    var a = l.weight; if (!k_deep(l.kind)) { a = xen_bsdf_albedo(&l, h, true, true); } let w = r_avg(a); n += l.normal * w; var r = 1.0; if (k_microfacet(l.kind)) { r = r_sqrt(l.alpha_x * l.alpha_y); } let d = r_smooth(r / 0.15); soft += a * d; mirror += a * (1.0 - d); sum += w; rough += w * d; edge += w * sqrt(r);
  }
  if (p_has(p, F_BACKGROUND) && !p_has(p, F_DATA_DONE)) {
    var i = inst_of((*h).instance); if (P.extra > 1u && (*p).sample == 0u) { extras[slot].depth = camera_depth((*h).position); extras[slot].position = (*h).position; extras[slot].object = i.index; extras[slot].material = shaders[words[slot_of(&i, (*h).prim)]].pass_index; }
    if (((*c).flags & (H_TRANSPARENT | H_PORTAL)) == 0u || r_avg(vec3<f32>(1.0) - (*c).transparent) >= 0.5) { if (P.extra > 1u) { extras[slot].shown += r_norm_or(shown, (*h).normal); } if (P.extra > 1u && i.uv != NONE) { let e = i.corners + (*h).prim * 3u; let d = words[i.uv + 2u]; extras[slot].uv += vec3<f32>(w_v2(d + words[e] * 2u) * (1.0 - (*h).u - (*h).v) + w_v2(d + words[e + 1u] * 2u) * (*h).u + w_v2(d + words[e + 2u] * 2u) * (*h).v, 1.0); } (*p).flags |= F_DATA_DONE; }
  }
  if (!features) { return; } if (PASSES && (*p).bounce == 0u) { more_add(slot, plan(L_SPECULAR), vec4<f32>(r_finite(mirror * (*p).feature), 0.0)); if (sum > 0.0) { more_add(slot, plan(L_ROUGHNESS), vec4<f32>(r_finite((*p).feature * (edge / sum)), 0.0)); } }
  var part = 0.0; if (sum > 0.0) { n /= sum; part = r_smooth(rough / sum * 2.0); } let all_ = sum + r_avg(clear);
  if (part > 0.0) { var k = 1.0; if (all_ > 0.0) { k = sum / all_; } guides[slot].normal += r_finite(n * (k * part * r_avg((*p).feature))); guides[slot].albedo += r_finite(soft * part * (*p).feature); }
  let rest = mirror * (1.0 - part) + clear; if (r_max3(abs(rest)) > 1e-4) { (*p).feature *= rest; } else { (*p).flags &= ~F_FEATURES; }
}

// What the first surface tells about itself for the passes of passes.wgsl. Before `record`, which marks it as done.
fn flow(h: ptr<function, Hit>) -> vec4<f32> {
  var i = insts[(*h).instance]; let l = i_lpoint(&i, (*h).position); let now = project(1u, (*h).position); var at = array<vec2<f32>, 2>(now, now);
  for (var k = 0u; k < 2u; k++) {
    var q = l; if (MOTION || i.flow == NONE) { at[k] = project(2u * k, i_point(&i, l)); continue; }
    let v = words[i.flow + k]; if (v != NONE) { let cv = words[i.flow + 2u]; let e = i.corners + (*h).prim * 3u; q = w_v3(v + 3u * words[cv + words[e]]) * (1.0 - (*h).u - (*h).v) + w_v3(v + 3u * words[cv + words[e + 1u]]) * (*h).u + w_v3(v + 3u * words[cv + words[e + 2u]]) * (*h).v; }
    at[k] = project(2u * k, view_rows(i.flow + 3u + 12u * k, q));
  }
  return vec4<f32>(at[0] - now, now - at[1]);
}
fn tell(p: ptr<function, Path>, slot: u32, h: ptr<function, Hit>, c: ptr<function, Head>, count: u32) {
  if (p_has(p, F_CATCHER_PASS)) { return; } var i = inst_of((*h).instance);
  if (p_has(p, F_FEATURES)) { more_add(slot, plan(L_DEPTH), vec4<f32>(r_avg(r_finite((*p).feature * (*h).ray_length)), 0.0, 0.0, 0.0)); }
  if (!p_has(p, F_BACKGROUND)) { return; } let solid = vec3<f32>(1.0) - (*c).transparent;
  if (!p_has(p, F_DATA_DONE)) { if (plan(L_VECTOR) != NONE && (((*c).flags & (H_TRANSPARENT | H_PORTAL)) == 0u || r_avg(solid) >= 0.5)) { more_add(slot, plan(L_VECTOR), flow(h)); } if (plan(L_AOVS) != 0u) { (*p).flags |= F_TELL; } }
  let much = r_avg((*p).thr) * (1.0 - r_avg((*c).transparent)); if (much > 0.0) {
    let half_ = plan(L_PAIRS) / 2u; let names = array<u32, 3>(i.name, words[P.names + words[slot_of(&i, (*h).prim)] * (1u + plan(L_AOVS))], i.top_name); 
    for (var t = 0u; t < 3u; t++) { let first = plan(L_CRYPTO + t); if (first == NONE) { continue; } let base = slot + (plan(L_ROWS) + first / 2u) * P.slots; for (var j = 0u; j < half_; j++) { var v = more[base + j * P.slots]; if (keep_name(&v, bitcast<f32>(names[t]), much, j + 1u == half_)) { more[base + j * P.slots] = v; break; } } }
  }
  if (plan(2u) != NONE || plan(5u) != NONE || plan(8u) != NONE) {
    var v = array<vec3<f32>, 3>();
    for (var k = 0u; k < count; k++) {
      var l = lobes[lobe_at(slot, k)]; if (l.kind == 0u || l.kind == 30u || l.kind == 31u) { continue; } if (k_deep(l.kind)) { v[0] += l.weight; continue; } if (k_diffuse(l.kind)) { v[0] += xen_bsdf_albedo(&l, h, true, true); continue; }
      let through = k_transmission(l.kind); if (!through) { v[1] += xen_bsdf_albedo(&l, h, true, false); } if (through || k_glass(l.kind)) { v[2] += xen_bsdf_albedo(&l, h, false, true); }
    }
    for (var k = 0u; k < 3u; k++) { more_add(slot, plan(3u * k + 2u), vec4<f32>(r_finite(v[k] * (*p).thr), 0.0)); }
  }
  if (plan(L_MIST) != NONE) { let m = w_v3(P.plan + 1u); let x = pow(clamp((distance(P.cam_world[3].xyz, (*h).position) - m.x) / max(m.y, 1e-20), 0.0, 1.0), m.z); more_add(slot, plan(L_MIST), vec4<f32>((1.0 - x) * r_avg((*p).thr * solid), 0.0, 0.0, 0.0)); }
}

//#aov
// Adds what the program of AOV number `arg` gave.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_LIGHT, g.x); if (slot == NONE || (paths[slot].flags & F_TELL) == 0u) { return; } let n = plan(L_AOVS); if (words[P.names + shader_at(hits[slot].instance, hits[slot].prim) * (1u + n) + 1u + go.arg] == NONE) { return; }
  more_add(slot, plan(L_LIST + plan(L_GROUPS) + go.arg), vec4<f32>(tints[slot].xyz, 1.0));
}

//#ao
// The Ambient Occlusion pass, and the light that Fast GI adds: one ray about the mean diffuse normal, followed like a shadow ray.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_LIGHT, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); if (((p.see & SEE_CAMERA) == 0u && P.fast_add == 0u) || p_has(&p, F_CATCHER_PASS)) { return; } var h = hits[slot]; var m = vec3<f32>(0.0); var all_ = m;
  for (var k = 0u; k < min(heads[slot].count, P.lobes); k++) { let l = lobes[lobe_at(slot, k)]; if (k_diffuse(l.kind)) { m += l.normal * abs(r_avg(l.weight)); all_ += l.weight; } } let d = r_cos_hemisphere(r_norm_or(m, h.normal), r_get2(p.rng, D_AO_PASS)).xyz;
  let s = smooth_offset(&h, d); var q: Direct; q.at = s.xyz; q.skip = vec2<u32>(NONE); if (s.w != 0.0) { q.at = leave(&h, s.xyz, d); q.skip = vec2<u32>(h.instance, h.prim); } q.lit = vec2<u32>(NONE); q.d = d; q.dist = select(R_INF, P.ao_distance, P.ao_distance > 0.0); q.visible = SEE_SHADOW; q.pdf = p.dp; q.value = all_; q.state = p.flags; q.pl = select(0.0, 1.0, p.bounce == 0u); q.lobe = p.see & SEE_CAMERA; q.sets = 0xffffffu;
  q.light = p.thr * clamp(vec3<f32>(1.0) - heads[slot].transparent, vec3<f32>(0.0), vec3<f32>(1.0)); if (MEDIA) { q.wo = vec3<f32>(0.0); st_beyond(slot, &h, d); st_shadow(slot, p.rng); } directs[slot] = q; put(Q_SHADOW, slot);
}

//#light
// One light chosen by the tree and one point on it. A light with nodes goes to `tint` first.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_LIGHT, g.x); if (slot == NONE) { return; } directs[slot].state = 0u; directs[slot].label = 0u; let flags = heads[slot].flags; if ((flags & H_EVAL) == 0u || P.node_count + P.distant_count == 0u) { return; }
  var p = paths[slot]; ray_time = time_of(&p); let from_ = hits[slot].position; let r = r_get3(p.rng, D_LIGHT); let through = (flags & H_TRANSMISSION) != 0u; let n = heads[slot].normal; let k = light_pick(from_, n, through, r.z); if (k.what == NONE) { return; }
  var q: Direct; q.lit = vec2<u32>(NONE); q.shader = NONE; q.state = 1u; q.sets = 0xffffffu; if (PASSES) { q.sets = sky_sets(); } var pdf = 0.0; var lamp = NONE;
  if (k.what >= DISTANT) { let i = k.what - DISTANT; if (i < P.sun_count) { lamp = words[P.suns + i]; } else { let s = env_sample(r.xy); if (s.w <= 0.0) { return; } q.d = s.xyz; q.dist = R_INF; pdf = s.w; q.at = s.xyz; q.visible = P.sky_visible | 256u; q.shader = P.sky_shader; q.light = vec3<f32>(1.0); } }
  else if (k.what < P.local_count) { lamp = words[P.local_lamps + k.what]; }
  else {
    let t = glows[k.what - P.local_count]; if (t.x == hits[slot].instance && t.y == hits[slot].prim) { return; } var i = inst_of(t.x); if ((i.flags & INST_HIDDEN) != 0u && p_has(&p, F_CATCHER_PASS)) { return; } let s = tri_sample(world_tri(&i, t.y), from_, r.xy); if (s.pdf <= 0.0) { return; }
    q.d = s.d; q.dist = s.dist; pdf = s.pdf; q.at = s.p; q.lit = t; q.uv = s.uv; q.sets = i.sets; q.visible = i.visible & SEE_ALL | 256u; let m = words[slot_of(&i, t.y)]; q.light = vec3<f32>(1.0); if ((shaders[m].flags & SH_GLOW) != 0u) { q.light = shaders[m].glow; } else { q.shader = m; }
  }
  if (lamp != NONE) {
    var l = lamps[lamp]; if ((l.flags & LAMP_HIDDEN) != 0u && p_has(&p, F_CATCHER_PASS)) { return; } let s = lamp_sample(&l, from_, n, through, r.xy); if (s.pdf <= 0.0) { return; } q.d = s.d; q.dist = s.t; pdf = s.pdf; q.at = s.p; q.light = l.strength * s.eval; q.visible = (l.visible & SEE_ALL) | select(0u, 256u, (l.flags & LAMP_SHADOW) != 0u); q.shader = l.shader; q.sets = l.sets; q.lit = vec2<u32>(NONE, lamp);
    // Bounced rays never meet lamps without a size, and leave those without shadows out.
    var sized = l.radius > 0.0; if (l.kind == LAMP_SUN) { sized = l.a > 0.0; } if (l.kind == LAMP_AREA) { sized = l.c > 0.0; } if (!sized || (l.flags & LAMP_SHADOW) == 0u) { q.visible |= 512u; }
  }
  if (LINKS) { if (!lit_by(hits[slot].instance, sets_lights(q.sets))) { return; } if (sets_shades(q.sets) != NO_SET) { q.visible |= 512u; } }
  q.pl = pdf * k.chance; if (!(q.pl > 0.0) || all(q.light == vec3<f32>(0.0))) { return; } directs[slot] = q; if (q.shader != NONE) { put(Q_TINT, slot); }
}

//#lobe
// Picks what the path goes on with: under the skin, or one lobe and a direction.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_LIGHT, g.x); if (slot == NONE) { return; } let n = min(heads[slot].count, P.lobes); var all_ = 0.0; var deep = 0.0;
  for (var k = 0u; k < n; k++) { let w = lobes[lobe_at(slot, k)].sample_weight; let kind = lobes[lobe_at(slot, k)].kind; if (kind == 0u) { continue; } all_ += w; if (k_deep(kind)) { deep += w; } } directs[slot].label = 0u; if (!(all_ > 0.0)) { return; }
  let r = r_get3(paths[slot].rng, D_BSDF); var x = r.z * all_; let under = x < deep; if (!under) { x -= deep; x = min(x, (all_ - deep) * 0.99999994); }
  var pick = NONE; var z = 0.0; for (var k = 0u; k < n; k++) { let kind = lobes[lobe_at(slot, k)].kind; let w = lobes[lobe_at(slot, k)].sample_weight; if (kind == 0u || w <= 0.0 || k_deep(kind) != under) { continue; } pick = k; z = clamp(x / w, 0.0, 0.99999994); if (x < w) { break; } x -= w; } if (pick == NONE) { return; }
  directs[slot].lobe = pick; if (under) { directs[slot].under = all_; directs[slot].label = 256u; put(Q_SCATTER, slot); return; }
  var h = hits[slot]; var c = lobes[lobe_at(slot, pick)]; let s = xen_bsdf_sample(&c, &h, heads[slot].normal, vec3<f32>(r.xy, z)); if (s.label == 0u) { return; } directs[slot].wo = s.wo; directs[slot].label = s.label; directs[slot].value = s.value * c.weight; directs[slot].pdf = s.pdf * c.sample_weight;
}

//#eval
// All lobes towards the chosen light (turn 0) and towards the new direction (turn 1); then the shadow ray and the next stretch of the path.
fn shift(c0: f32, k: f32) -> f32 { let c = min(c0, 1.0); if (c == 0.0) { return 0.0; } return max(cos(acos(clamp(c, -1.0, 1.0)) * k), 0.0) / c; }
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_LIGHT, g.x); if (slot == NONE) { return; } if (MOTION) { var m = paths[slot]; ray_time = time_of(&m); } var q = directs[slot]; let label = q.label; var h = hits[slot]; let n = min(heads[slot].count, P.lobes); let normal = heads[slot].normal; let k = insts[h.instance].shading_offset;
  let lit = q.state == 1u; let go_on = label != 0u && label != 256u; let mixed = go_on && (label & 112u) == 0u; var total = 0.0; var lv = vec3<f32>(0.0); var lp = 0.0; var bv = q.value; var bp = q.pdf; let hidden = ~q.visible; var s0 = array<vec3<f32>, 2>(); var s1 = array<vec3<f32>, 2>(); var all0 = vec3<f32>(0.0);
  if (PASSES && go_on) { let c = lobes[lobe_at(slot, q.lobe)]; if (k_diffuse(c.kind)) { s1[0] = bv; } else if (k_glossy(c.kind, c.normal, q.wo)) { s1[1] = bv; } }
  for (var j = 0u; j < 2u * n; j++) {
    let turn = j / n; let at = lobe_at(slot, j % n); let kind = lobes[at].kind; if (kind == 0u) { continue; } if (turn == 0u) { total += lobes[at].sample_weight; }
    if (kind >= 30u || (turn == 0u && !lit) || (turn == 1u && (!mixed || j % n == q.lobe))) { continue; }
    var c = lobes[at]; let e = xen_bsdf_eval(&c, &h, normal, select(q.wo, q.d, turn == 0u)); if (e.pdf == 0.0) { continue; } let v = e.value * c.weight; if (PASSES) { let g0 = !k_diffuse(kind) && k_glossy(kind, c.normal, select(q.wo, q.d, turn == 0u)); if (turn == 0u) { all0 += v; if (k_diffuse(kind)) { s0[0] += v; } else if (g0) { s0[1] += v; } } else { if (k_diffuse(kind)) { s1[0] += v; } else if (g0) { s1[1] += v; } } }
    if (turn == 1u) { bv += v; bp += e.pdf * c.sample_weight; continue; } lp += e.pdf * c.sample_weight; let gl = k_glass(kind); let tr = k_transmission(kind); let df = k_diffuse(kind);
    if ((df && (hidden & SEE_DIFFUSE) != 0u) || (tr && (hidden & SEE_TRANSMIT) != 0u) || (!df && !tr && !gl && (hidden & SEE_GLOSSY) != 0u) || (gl && (hidden & 12u) == 12u)) { continue; } var m = 1.0; if (k > 1.0) { m = shift(dot(q.d, c.normal), k); } lv += v * m;
  }
  var p = paths[slot]; if (total > 0.0) { lp /= total; bp /= total; }
  var t0 = vec4<f32>(0.0); var t1 = t0; if (PASSES) { t0 = more[trail_at(slot, 0u)]; t1 = more[trail_at(slot, 1u)]; }
  if (lit) {
    var w = 1.0; if ((q.visible & 512u) == 0u) { w = r_power(q.pl, lp); } var tint = vec3<f32>(1.0); if (q.shader != NONE) { tint = tints[slot].xyz; } let l = p.thr * lv * q.light * tint * (w / q.pl);
    if (any(l != vec3<f32>(0.0)) && r_ok3(l)) {
      if (PASSES) { var a = t0; var b = t1; if (a.w == 0.0) { a = vec4<f32>(even(s0[0], all0), 1.0); b = vec4<f32>(even(s0[1], all0), 0.0); } more[trail_at(slot, 2u)] = a; more[trail_at(slot, 3u)] = b; }
      if ((q.visible & 256u) == 0u) { let _l = p_add(&p, slot, l, p.bounce == 0u); if (PASSES && !p_has(&p, F_CATCHER_HIT | F_CATCHER_PASS)) { book(slot, _l, more[trail_at(slot, 2u)], more[trail_at(slot, 3u)], p.bounce == 0u, false, q.sets); } }
      else { let s = smooth_offset(&h, q.d); var o = s.xyz; if (q.dist < R_INF) { let w2 = q.at - o; q.dist = length(w2); q.d = w2 / max(q.dist, 1e-38); } var skip = vec2<u32>(NONE); if (s.w != 0.0) { o = leave(&h, o, q.d); skip = vec2<u32>(h.instance, h.prim); }
        directs[slot].d = q.d; directs[slot].dist = q.dist; directs[slot].light = l; directs[slot].at = o; directs[slot].skip = skip; directs[slot].layers = 0u; directs[slot].visible = select(SEE_SHADOW, SEE_SHADOW << CATCHER_SHIFT, p_has(&p, F_CATCHER_PASS)); directs[slot].pl = select(0.0, 1.0, p.bounce == 0u); directs[slot].pdf = p.dp; directs[slot].state = p.flags; if (MEDIA) { st_beyond(slot, &h, q.d); st_shadow(slot, p.rng); directs[slot].wo = vec3<f32>(0.0); } put(Q_SHADOW, slot); }
    }
  }
  if (!go_on || !(bp > 0.0)) { return; } let whole = bv; if (k > 1.0 && mixed) { bv *= shift(dot(q.wo, lobes[lobe_at(slot, q.lobe)].normal), k); }
  p.thr *= bv / bp; if (!r_ok3(p.thr) || all(p.thr == vec3<f32>(0.0))) { return; } p.on = vec2<u32>(h.instance, h.prim); p.rng.offset += BOUNCE_SETS;
  if (MEDIA) { insides[in_at(slot, 4u)].x = 0u; insides[in_at(slot, 4u)].y = 0x3f800000u; if ((label & 64u) != 0u) { st_find(lobes[lobe_at(slot, q.lobe)].c0); } else { st_beyond(slot, &h, q.wo); } st_save(slot, 0u); }
  if ((label & 96u) != 0u) {
    p.transparent += 1u; p.flags |= F_PASSED; if (p.transparent >= P.transparent_bounces) { p.flags |= F_END_NEXT; }
    if ((label & 64u) != 0u) { let c0 = lobes[lobe_at(slot, q.lobe)].c0; let away = c0 - h.position; if (dot(away, away) > 1e-9) { p.on = vec2<u32>(NONE); p.o = c0; } else { p.o = leave(&h, c0, q.wo); } p.d = q.wo; p.tmin = 0.0; p.tmax = R_INF; p.lamp = NONE; p.flags |= F_NO_MIS; p.dp += h.ray_length * P.cam_dd; } else { p.tmin = r_next(h.ray_length); }
    paths[slot] = p; put(go.to, slot); return;
  }
  // Remembers through which lobes the path leaves the first surface.
  if (PASSES && t0.w == 0.0) { var a = even(s1[0], whole); var b = even(s1[1], whole); if ((label & 16u) != 0u) { a = select(vec3<f32>(0.0), vec3<f32>(1.0), any(s1[0] != vec3<f32>(0.0))); b = select(vec3<f32>(0.0), vec3<f32>(1.0), any(s1[1] != vec3<f32>(0.0))); } more[trail_at(slot, 0u)] = vec4<f32>(a, 1.0); more[trail_at(slot, 1u)] = vec4<f32>(b, 0.0); }
  let d = normalize(q.wo); p.dp += h.ray_length * P.cam_dd; p.o = leave(&h, h.position, d); p.d = d; p.tmin = 0.0; p.tmax = R_INF; p.lamp = NONE; p.pdf = bp; p.min_pdf = min(p.min_pdf, bp); p.origin = h.position; p.normal = normal; p.last = h.instance; p.bounce += 1u;
  let held = p.flags & F_BACKGROUND; p.flags &= ~(F_REFLECT | F_SINGULAR | F_PASSED | F_NO_MIS | F_THROUGH | F_BACKGROUND);
  if ((label & 2u) == 0u && (label & 4u) == 0u) { let a = lobes[lobe_at(slot, q.lobe)]; var rough = select(1.0, 0.0, (label & 16u) != 0u); if (k_microfacet(a.kind)) { rough = a.alpha_x * a.alpha_y; } if (rough <= P.clear_glass) { p.flags |= held; } } p.see = 0u; var last = p.bounce > P.max_bounces;
  if ((label & 2u) != 0u) { p.flags |= F_REFLECT; if ((label & 4u) != 0u) { p.diffuse += 1u; last = last || p.diffuse > P.diffuse_bounces; } else { p.glossy += 1u; last = last || p.glossy > P.glossy_bounces; } } else { p.see |= SEE_TRANSMIT; p.transmission += 1u; last = last || p.transmission > P.transmission_bounces; }
  if (last) { p.flags |= F_END; } if ((label & 4u) != 0u) { p.see |= SEE_DIFFUSE; p.flags |= F_DIFFUSE_BEFORE; } else { p.see |= SEE_GLOSSY; if ((label & 16u) != 0u) { p.flags |= F_SINGULAR | F_NO_MIS; } } if ((heads[slot].flags & H_TRANSMISSION) != 0u) { p.flags |= F_THROUGH; }
  paths[slot] = p; put(go.to, slot);
}

//#shadow
// Adds the light of rays that get through. See-through surfaces are passed one at a time, their shader's colour in `tints`.
// The path itself has moved on by now: what this needs of it was kept in `directs`.
fn deliver(slot: u32, q: ptr<function, Direct>) { if (go.arg == 1u) { let v = r_finite((*q).light); if (P.extra > 1u && (*q).lobe != 0u) { extras[slot].ao += v; } if (P.fast_add != 0u) { var p: Path; p.flags = (*q).state; p.bounce = select(2u, 0u, (*q).pl == 1.0); let _l = p_add(&p, slot, v * (*q).value * P.fast_factor, (*q).pl == 1.0); } return; } if (go.arg == 2u) { sums[slot].rgb = r_finite((*q).light); return; } var p: Path; p.flags = (*q).state; p.bounce = select(2u, 0u, (*q).pl == 1.0); let l = p_add(&p, slot, (*q).light, (*q).pl == 1.0); if (PASSES && !p_has(&p, F_CATCHER_HIT | F_CATCHER_PASS)) { book(slot, l, more[trail_at(slot, 2u)], more[trail_at(slot, 3u)], (*q).pl == 1.0, false, (*q).sets); } }
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(go.from_, g.x); if (slot == NONE) { return; } if (MOTION) { var m = paths[slot]; ray_time = time_of(&m); } var q = directs[slot]; var tmin = 0.0; if (LINKS && go.arg == 0u) { shade_set = sets_shades(q.sets); }
  if (MEDIA && go.mode == 1u) { let e = founds[P.slots + slot].inst; if (e == GONE) { return; } if (e == NONE) { deliver(slot, &q); return; } }
  if (go.mode == 1u) { q.light *= r_finite(tints[slot].xyz); if (tints[slot].w != 0.0 || r_max3(tints[slot].xyz) <= 0.0) { return; } tmin = q.uv.x; }
  let clear_ = !MEDIA || insides[in_at(slot, 2u)].x == NONE; if (P.see_through == 0u && clear_) { if (!blocked(Ray(q.at, 0.0, q.d, q.dist), q.visible, q.skip, q.lit)) { deliver(slot, &q); } return; }
  // The nearest thing in the way that is neither end of the ray.
  var f = Found(0.0, 0.0, 0.0, NONE, NONE); var last = q.skip; if (HAIR && go.mode == 1u) { let b = founds[P.slots + slot]; if ((insts[b.inst].flags & INST_HAIR) != 0u) { last = vec2<u32>(b.inst, b.prim); } }  // a strand is passed once
  f = in_way(&q, tmin, last);
  if (f.inst == NONE) { if (clear_) { deliver(slot, &q); return; } founds[P.slots + slot] = f; put(go.to, slot); return; } if (MEDIA && is_hollow(vec2<u32>(f.inst, f.prim))) { founds[P.slots + slot] = f; put(go.to, slot); return; } let limit = P.transparent_bounces - min(P.transparent_bounces, hits[slot].transparent_depth); if ((shaders[shader_at(f.inst, f.prim)].flags & SH_SEE_THROUGH) == 0u || q.layers >= limit) { return; }
  q.layers += 1u; q.uv.x = r_next(f.t); directs[slot] = q; founds[P.slots + slot] = f; put(go.to, slot);
}

//#fogged
// After `fog` and the chosen light's nodes: that light, and what became of the path.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_FOG, g.x); if (slot == NONE) { return; } var p = paths[slot]; let q = directs[slot]; st_load(slot, 0u); let row = insides[in_at(slot, 6u)]; let v = bitcast<vec4<f32>>(row); let event = insides[in_at(slot, 5u)].w;
  if (q.state == 1u) {
    var l = q.light; if (q.shader != NONE) { l *= tints[slot].xyz; }
    if (any(l != vec3<f32>(0.0)) && r_ok3(l)) {
      if (PASSES) { var a = more[trail_at(slot, 0u)]; var b = more[trail_at(slot, 1u)]; if (a.w == 0.0) { a = vec4<f32>(0.0, 0.0, 0.0, 2.0); b = vec4<f32>(0.0); } more[trail_at(slot, 2u)] = a; more[trail_at(slot, 3u)] = b; }
      if ((q.visible & 256u) == 0u) { let _l = p_add(&p, slot, l, p.bounce == 0u); if (PASSES && !p_has(&p, F_CATCHER_HIT | F_CATCHER_PASS)) { book(slot, _l, more[trail_at(slot, 2u)], more[trail_at(slot, 3u)], p.bounce == 0u, false, q.sets); } }
      else { var d = q; d.light = l; d.at = hits[slot].position; d.skip = vec2<u32>(NONE); d.layers = 0u; d.visible = select(SEE_SHADOW, SEE_SHADOW << CATCHER_SHIFT, p_has(&p, F_CATCHER_PASS)); d.pl = select(0.0, 1.0, p.bounce == 0u); d.pdf = p.dp; d.state = p.flags; d.wo = vec3<f32>(0.0); directs[slot] = d; st_shadow(slot, p.rng); put(Q_SHADOW, slot); }
    }
  }
  if (event == 2u) { return; } p.thr = v.xyz; if (event == 0u) { paths[slot].thr = p.thr; put(Q_PASSED, slot); return; }
  if (PASSES && more[trail_at(slot, 0u)].w == 0.0) { more[trail_at(slot, 0u)] = vec4<f32>(0.0, 0.0, 0.0, 2.0); more[trail_at(slot, 1u)] = vec4<f32>(0.0); }
  let turn = bitcast<vec4<f32>>(insides[in_at(slot, 7u)]); p.dp += v.w * P.cam_dd; p.origin = p.o + p.d * v.w; p.o = p.origin; p.d = turn.xyz; p.tmin = 0.0; p.tmax = R_INF; p.on = vec2<u32>(NONE); p.lamp = NONE; p.pdf = turn.w; p.min_pdf = min(p.min_pdf, turn.w); p.normal = vec3<f32>(0.0); p.rng.offset += BOUNCE_SETS; p.last = st_object();
  var ways = insides[in_at(slot, 4u)]; ways.x = 0u; ways.y = 0x3f800000u; ways.z += 1u; insides[in_at(slot, 4u)] = ways; p.bounce += 1u; p.flags = (p.flags & ~(F_REFLECT | F_SINGULAR | F_PASSED | F_NO_MIS | F_BACKGROUND)) | F_THROUGH; p.see = SEE_VOLUME; if (p.bounce > P.max_bounces || ways.z > P.volume_bounces) { p.flags |= F_END; } paths[slot] = p; put(go.to, slot);
}

//#scatter
// Under the skin and out again.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_SCATTER, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); var h = hits[slot]; var c = lobes[lobe_at(slot, directs[slot].lobe)]; p.rng.offset += BOUNCE_SETS; p.thr *= c.weight * (directs[slot].under / c.sample_weight);
  if (PASSES && more[trail_at(slot, 0u)].w == 0.0) { more[trail_at(slot, 0u)] = vec4<f32>(1.0); more[trail_at(slot, 1u)] = vec4<f32>(0.0); }
  let s = scatter(&h, &c, heads[slot].normal, p.thr, p.rng); if (s.f.inst == NONE || !r_ok3(s.thr) || all(s.thr == vec3<f32>(0.0))) { return; } p.rng.offset += BOUNCE_SETS; p.thr = s.thr; p.see &= ~SEE_CAMERA; p.flags |= F_SCATTERED; p.on = vec2<u32>(s.f.inst, s.f.prim); p.d = s.d; p.o = h.position; founds[slot] = s.f; paths[slot] = p; put(Q_SHADE, slot);
}

//#gather
// Adds up the samples of a wave, pixel by pixel.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let j = g.x; let count = atomicLoad(&counts[W_COUNT]); if (j >= count) { return; } let px = pixels[atomicLoad(&counts[W_FIRST]) + j]; var c = film[px]; var u: FilmGuide; var e: FilmExtra; if (P.extra != 0u) { u = film_guides[px]; if (P.extra > 1u) { e = film_extra[px]; } } var m: Catch; if (P.catchers != 0u) { m = film_catch[px]; }
  for (var k = 0u; k < go.samples; k++) {
    let half_ = (go.sample0 + k) % 2u == 0u; c.n += 1u;
    for (var side = 0u; side <= min(P.catchers, 1u); side++) {
      let slot = j + count * k + side * (P.slots / 2u); let s = sums[slot]; c.rgb += s.rgb; c.clear += s.clear; if (half_) { c.half_ += s.rgb; } if (P.catchers != 0u) { let a = asides[slot]; m.matte += a.matte; m.catcher += a.catcher; m.n += a.met; m.back += a.back; }
      if (P.extra == 0u) { continue; } let d = guides[slot]; u.albedo += d.albedo; u.normal += d.normal; if (half_) { u.albedo_half += d.albedo; u.normal_half += d.normal; } if (P.extra < 2u) { continue; } let x = extras[slot]; e.shown += x.shown; e.emission += x.emission; e.ao += x.ao; e.uv += x.uv; if (go.sample0 + k == 0u && side == 0u) { e.position = x.position; e.depth = x.depth; e.object = x.object; e.material = x.material; }
    }
  }
  if (PASSES) {
    let rows = plan(L_ROWS); let area = P.window.x * P.window.y; let names = crypto_count(); let half_ = plan(L_PAIRS) / 2u;
    for (var k = 0u; k < rows; k++) { var v = film_more[px + k * area]; for (var n = 0u; n < go.samples; n++) { for (var side = 0u; side <= min(P.catchers, 1u); side++) { v += more[j + count * n + side * (P.slots / 2u) + k * P.slots]; } } film_more[px + k * area] = v; }
    for (var n = 0u; n < go.samples; n++) { for (var k = 0u; k < names * 2u; k++) {
      // Pair by pair into the pixel's pairs of the same kind.
      let from_ = more[j + count * n + (rows + k / 2u) * P.slots]; let x = select(from_.zw, from_.xy, k % 2u == 0u); if (x.y == 0.0) { continue; } let first = k / 2u / half_ * half_;
      for (var m = 0u; m < half_; m++) { let at = px + (rows + first + m) * area; var v = film_more[at]; if (keep_name(&v, x.x, x.y, m + 1u == half_)) { film_more[at] = v; break; } }
    } }
  }
  film[px] = c; if (P.extra != 0u) { film_guides[px] = u; if (P.extra > 1u) { film_extra[px] = e; } } if (P.catchers != 0u) { film_catch[px] = m; }
}

//#converge
// Mode 0 marks the pixels whose error estimate is small enough; 1 and 2 grow the unfinished parts by a pixel along rows and columns; 3 lists what is left.
fn is_done(at: u32, x: i32, y: i32) -> bool { if (x < 0 || y < 0 || x >= i32(P.window.x) || y >= i32(P.window.y)) { return true; } return done[at + u32(y) * P.window.x + u32(x)] != 0u; }
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let i = g.x + g.y * 4194240u; let n = P.window.x * P.window.y; if (i >= n) { return; } let x = i32(i % P.window.x); let y = i32(i / P.window.x);
  if (go.mode == 0u) { if (done[i] == 0u) { let c = film[i]; let k = P.exposure / f32(max(c.n, 1u)); let e = r_sum3(abs(c.rgb - c.half_ * 2.0)) * k; var l = r_sum3(c.rgb) * k; if (l < 1.0) { l = sqrt(max(l, 0.0)); } done[i] = select(0u, 1u, e / (0.0001 + l) < P.threshold); } return; }
  if (go.mode == 1u) { done[n + i] = select(0u, 1u, is_done(0u, x, y) && is_done(0u, x - 1, y) && is_done(0u, x + 1, y)); return; }
  if (go.mode == 2u) { done[i] = select(0u, 1u, is_done(n, x, y) && is_done(n, x, y - 1) && is_done(n, x, y + 1)); return; }
  if (done[i] == 0u) { pixels[atomicAdd(&counts[15u], 1u)] = i; }
}

//#closures
const M_SURFACE: u32 = 0u;  // surfaces met by paths: all lobes, for `surface`
const M_SKY: u32 = 1u;      // the background along the path's ray
const M_LIGHT: u32 = 2u;    // the light chosen in `directs`
const M_LAYER: u32 = 3u;    // a see-through surface met by a shadow ray
const M_LAMP: u32 = 4u;     // a lamp met by a path
const M_AOV: u32 = 6u;      // AOV number `arg` of the surface a path is on
const M_SUN: u32 = 5u;      // sun number `arg` along the path's ray
var<private> closure_at: u32;
var<private> closure_keep: bool;
var<private> pending_at: u32;
var<private> pending_count: u32;
var<private> pending_used: u32;
// Paths keep the closures of the surface they are on while other programs run for them, so those use the upper half of `hits` and `heads`.
fn closures_place(slot: u32) -> u32 { return slot + select(P.slots, 0u, closure_keep); }
fn closures_new(slot: u32, n: vec3<f32>) -> Closures { closure_at = slot; closure_keep = go.mode == M_SURFACE; pending_at = slot * P.pending; pending_count = 0u; pending_used = 0u; var c: Closures; c.normal = n; return c; }
fn closures_done(slot: u32, h: ptr<function, Hit>, c: ptr<function, Closures>) {
  if (closure_keep || pending_count > 0u) { let at = closures_place(slot); if (!DEFERRED) { hits[at] = *h; } heads[at] = Head((*c).emission, min((*c).count, P.lobes), (*c).transparent, (*c).flags, (*c).holdout, pending_count, (*c).normal, 0.0); }
  else if (P.pending > 0u) { heads[closures_place(slot)].pending = 0u; }
  if (closure_keep) { return; } if (go.mode == M_LAYER) { tints[slot] = vec4<f32>((*c).transparent, select(0.0, 1.0, ((*c).flags & H_PORTAL) != 0u)); return; } tints[slot] = vec4<f32>(r_finite((*c).emission), 0.0);
}

//#principled
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(go.from_, g.x); if (slot == NONE) { return; } var c = closures_new(slot, vec3<f32>(0.0)); let at = closures_place(slot); let n = heads[at].pending; if (n == 0u) { return; }
  let s = heads[at]; c.emission = s.emission; c.count = s.count; c.transparent = s.transparent; c.flags = s.flags; c.holdout = s.holdout; c.normal = s.normal; var h = hits[at]; 
  var a = pending_at; for (var k = 0u; k < n; k++) { principled_from(&c, &h, a); a += pending[a + 2u]; } closures_done(slot, &h, &c);
}

//#bounce
// `surface`, `light`, `lobe` and `eval` in one go, for scenes whose lamps have no node programs: what they share stays in registers.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(Q_SHADE, g.x); if (slot == NONE) { return; } now_path = paths[slot]; now_hit = hits[slot]; now_head = heads[slot]; lives = false; queued = false; shines = false;
  do_surface(slot); if (!lives) { return; } do_light(slot); do_lobe(slot); do_eval(slot); let under = now_direct.label == 256u; if (queued || under) { paths[slot] = now_path; } if (under) { heads[slot] = now_head; } if (shines || under) { directs[slot] = now_direct; }
}

//#bake
// Points to bake instead of camera rays: sample `n` of a texel, on the object's own surface or where a ray from it meets a marked object.
// The table at `go.to` of the constants: width, height, seed, flags (1 rays, 2 cage, 4 move the samples about, 8 directions keep their blended length), extrusion, reach, texels, triangles, then the object's matrix and
// its normals' (columns). A texel: number, triangle, barycentrics, spacing. A triangle: corners, texel positions, three directions or cage corners.
@group(0) @binding(11) var<storage, read> constants: array<u32>;
@group(1) @binding(15) var<storage, read_write> met: array<atomic<u32>>;
fn c_u(i: u32) -> u32 { return constants[i]; }
fn c_f(i: u32) -> f32 { return bitcast<f32>(constants[i]); }
fn c_v2(i: u32) -> vec2<f32> { return vec2<f32>(c_f(i), c_f(i + 1u)); }
fn c_v3(i: u32) -> vec3<f32> { return vec3<f32>(c_f(i), c_f(i + 1u), c_f(i + 2u)); }
fn cross2(a: vec2<f32>, b: vec2<f32>) -> f32 { return a.x * b.y - a.y * b.x; }
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = g.x; let count = atomicLoad(&counts[W_COUNT]); if (slot >= count * go.samples) { return; } let k = atomicLoad(&counts[W_FIRST]) + slot % count; let n = go.sample0 + slot / count; let b = go.to; sums[slot] = Sum(vec3<f32>(0.0), 0.0);
  let x = c_u(b + 6u) + k * 5u; let t = c_u(b + 7u) + c_u(x + 1u) * 24u; var uv = c_v2(x + 2u); let rng = Rng(n, r_hash(r_hash2(c_u(x), c_u(b + 2u))), 0u); let w = c_u(b);
  let how = c_u(b + 3u); if (n > 0u && (how & 4u) != 0u) {
    let r = r_get2(rng, D_FILTER); let q0 = c_v2(t + 9u); let e = c_v2(t + 11u); let f = c_v2(t + 13u); let c = vec2<f32>(f32(c_u(x) % w) + r.x - q0.x, f32(c_u(x) / w) + r.y - q0.y); let s = cross2(e, f);
    uv = clamp(vec2<f32>(cross2(c, f), cross2(e, c)) / s, vec2<f32>(0.0), vec2<f32>(1.0)); uv /= max(uv.x + uv.y, 1.0);
  }
  var f = Found(1.0, uv.x, uv.y, go.mode, c_u(x + 1u));
  if ((how & 1u) != 0u) {
    let l = 1.0 - uv.x - uv.y; let p = c_v3(t) * l + c_v3(t + 3u) * uv.x + c_v3(t + 6u) * uv.y; let m = mat3x3<f32>(c_v3(b + 8u), c_v3(b + 11u), c_v3(b + 14u)); let at = c_v3(b + 17u); let nm = mat3x3<f32>(c_v3(b + 20u), c_v3(b + 23u), c_v3(b + 26u));
    let q = c_v3(t + 15u) * l + c_v3(t + 18u) * uv.x + c_v3(t + 21u) * uv.y; var r = Ray(vec3<f32>(0.0), 0.0, vec3<f32>(0.0), c_f(b + 5u)); let flat_ = nm * cross(c_v3(t + 3u) - c_v3(t), c_v3(t + 6u) - c_v3(t));
    if ((how & 2u) != 0u) { r.o = q; r.d = r_norm_or(m * p + at - q, -r_norm_or(flat_, vec3<f32>(0.0, 0.0, 1.0))); } else { var v = q; if ((how & 8u) == 0u) { v = r_norm(q); } r.o = m * (p + v * c_f(b + 4u)) + at; r.d = -r_norm_or(nm * v, vec3<f32>(0.0, 0.0, 1.0)); }
    f = nearest(r, 128u, vec2<u32>(NONE)); if (f.inst == NONE) { return; } f.t = 1.0;
  }
  atomicAdd(&met[k], 1u); let s = surface(f.inst, f.prim, f.u, f.v);
  var p: Path; p.o = s.position + s.normal; p.tmin = 0.0; p.d = -s.normal; p.tmax = R_INF; p.thr = vec3<f32>(1.0); p.origin = p.o; p.min_pdf = 3.4028234e38; p.keep = 1.0; p.feature = vec3<f32>(1.0); p.dp = select(0.0, c_f(x + 4u), P.only == 0u); p.rng = rng; p.rng.offset += BOUNCE_SETS;
  p.see = SEE_CAMERA; p.flags = F_NO_MIS | F_BACKGROUND; p.lamp = NONE; p.pixel = k; p.on = vec2<u32>(f.inst, f.prim); p.sample = 1u; p.last = NONE; paths[slot] = p; if (MEDIA) { st_clear(); st_save(slot, 0u); insides[in_at(slot, 4u)] = vec4<u32>(0u, 0x3f800000u, 0u, NONE); } founds[slot] = f; put(Q_SHADE, slot);
}

//#value
// What a bake without lighting stores, by `mode`: position, UV, normal, emission, roughness, occlusion, colour of the diffuse, glossy or transmissive lobes, 10 the sky towards the point (11 once its nodes have run).
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(go.from_, g.x); if (slot == NONE) { return; } let p = paths[slot]; var v = vec3<f32>(0.0); if (go.mode == 11u) { sums[slot].rgb = r_finite(tints[slot].xyz); return; }
  if (go.mode == 10u) {
    // As the camera sees the sky; the sky's shading adds one to the number of bounces.
    if (P.sky_constant != 0u) { sums[slot].rgb = P.sky_color; return; } let h = hit_of(founds[slot], p.o, p.d, p.dp); paths[slot].d = r_norm_or(h.position, vec3<f32>(0.0, 0.0, 1.0)); paths[slot].bounce = NONE; put(Q_SKY, slot); return;
  }
  if (go.mode < 2u || go.mode == 5u) {
    var h = hit_of(founds[slot], p.o, p.d, p.dp); let i = inst_of(h.instance);
    switch (go.mode) {
      case 0u: { v = h.position; }
      case 1u: { if (i.uv != NONE) { let e = i.corners + h.prim * 3u; let d = words[i.uv + 2u]; v = vec3<f32>(w_v2(d + words[e] * 2u) * (1.0 - h.u - h.v) + w_v2(d + words[e + 1u] * 2u) * h.u + w_v2(d + words[e + 2u] * 2u) * h.v, 1.0); } }
      default: {
        hits[slot] = h; let d = r_cos_hemisphere(h.normal, r_get2(p.rng, D_AO_PASS)).xyz; let s = smooth_offset(&h, d); var q: Direct; q.at = s.xyz; q.skip = vec2<u32>(NONE); if (s.w != 0.0) { q.at = leave(&h, s.xyz, d); q.skip = vec2<u32>(h.instance, h.prim); }
        q.lit = vec2<u32>(NONE); q.d = d; q.dist = select(R_INF, P.ao_distance, P.ao_distance > 0.0); q.visible = SEE_SHADOW; q.light = vec3<f32>(1.0); if (MEDIA) { st_clear(); st_shadow(slot, p.rng); } directs[slot] = q; put(Q_SHADOW, slot); return;
      }
    }
    sums[slot].rgb = r_finite(v); return;
  }
  var h = hits[slot]; let c = heads[slot]; var total = 0.0; var sum = 0.0; if (go.mode == 3u) { sums[slot].rgb = r_finite(c.emission); return; }
  for (var j = 0u; j < min(c.count, P.lobes); j++) {
    var l = lobes[lobe_at(slot, j)]; let k = l.kind; let w = abs(r_avg(l.weight));
    if (go.mode == 2u) { if (k != 30u && k != 31u) { v += l.normal * w; } continue; }
    if (go.mode == 4u) { var r = 1.0; if (k == 2u || k == 4u) { r = l.param; } else if (k_microfacet(k)) { r = r_sqrt(r_sqrt(l.alpha_x * l.alpha_y)); } else if (k_deep(k) || k_diffuse(k)) { continue; } else if (k == 30u) { r = 0.0; } sum += r * w; total += w; continue; }
    let soft = k_diffuse(k) || k_deep(k); let through = k_transmission(k); let takes = (go.mode == 6u && soft) || (go.mode == 7u && !soft && !through && k < 30u) || (go.mode == 8u && (through || k_glass(k))); if (!takes) { continue; }
    if (k_deep(k)) { v += l.weight; } else { v += xen_bsdf_albedo(&l, &h, go.mode != 8u, go.mode != 7u); }
  }
  if (go.mode == 2u) { v = r_norm_or(v, h.normal); } if (go.mode == 4u) { v = vec3<f32>(1.0); if (total > 0.0) { v = vec3<f32>(sum / total); } } sums[slot].rgb = r_finite(v);
}
