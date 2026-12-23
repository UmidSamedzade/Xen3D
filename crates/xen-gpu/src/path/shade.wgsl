// Where a queue holds slots that need nothing run.
fn skip_shade(slot: u32) { if (P.pending > 0u) { heads[slot + P.slots].pending = 0u; } }
// The kernel that is made for a scene: runs the node programs of whatever a queue holds.
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let slot = take(go.from_, g.x); if (slot == NONE) { return; } var p = paths[slot]; ray_time = time_of(&p); var h: Hit; var k = P.sky_shader; now = Now(p.rng, false, 0.0, NONE, 0u);
  switch (go.mode) {
    case M_SURFACE: {
      let f = founds[slot]; let deep = p_has(&p, F_SCATTERED); h = hit_of(f, p.o, p.d, p.dp + select(f.t * P.cam_dd, 0.0, deep)); if (deep) { h.ray_length = 0.0; } p_mark(&p, &h); k = shader_at(f.inst, f.prim); now.live = true; now.sharp = p.min_pdf;
      if (deep && (shaders[k].flags & SH_BUMP) == 0u) { hits[slot] = h; heads[slot].count = 0u; heads[slot].pending = 0u; return; }
    }
    case M_LIGHT: {
      let q = directs[slot]; k = q.shader; if (MEDIA && (q.state != 1u || k == NONE)) { skip_shade(slot); return; } if (q.lit.x != NONE) { let base = hits[slot]; h = hit_of(Found(q.dist, q.uv.x, q.uv.y, q.lit.x, q.lit.y), base.position, q.d, 0.0); p_mark(&p, &h); h.ray_depth += 1u; } else if (q.lit.y != NONE) { var l = lamps[q.lit.y]; h = lamp_point(&p, &l, q.lit.y, q.at, lamp_normal_at(&l, q.at, q.d), q.d, q.dist); } else { h = sky_point(&p, q.d, 0.0); }
    }
    case M_LAYER: {
      let q = directs[slot]; let base = hits[slot]; let f = founds[P.slots + slot]; if (MEDIA && f.inst >= GONE) { skip_shade(slot); return; } h = hit_of(f, q.at, q.d, q.pdf); k = shader_at(f.inst, f.prim); h.flags |= 2u; h.ray_depth = base.ray_depth + 1u; h.diffuse_depth = base.diffuse_depth; h.glossy_depth = base.glossy_depth; h.transmission_depth = base.transmission_depth; h.transparent_depth = base.transparent_depth + q.layers - 1u; if (MEDIA) { h.transparent_depth += u32(q.wo.x); }
    }
    case M_AOV: { if (!p_has(&p, F_TELL)) { skip_shade(slot); return; } h = hits[slot]; k = words[P.names + shader_at(h.instance, h.prim) * (1u + plan(L_AOVS)) + 1u + go.arg]; if (k == NONE) { skip_shade(slot); return; } }
    case M_LAMP: { let f = founds[slot]; var l = lamps[f.prim]; let at = p.o + p.d * f.t; k = l.shader; h = lamp_point(&p, &l, f.prim, at, lamp_normal(&l, at, p.d), p.d, f.t); }
    case M_SUN: { var l = lamps[go.arg]; k = l.shader; h = lamp_point(&p, &l, go.arg, p.d, -p.d, p.d, 3.4028234e38); }
    default: { h = sky_point(&p, p.d, P.cam_dd); }
  }
  let s = shaders[k]; if (h.instance != NONE) { var i = inst_of(h.instance); now.sources = words[slot_of(&i, h.prim) + 1u]; if (go.mode == M_AOV) { let a = words[now.sources - 1u - go.arg]; if (a != NONE) { now.sources = a; } } now.attribute_base = s.bases.z; if ((s.flags & SH_BUMP_CORRECTION) != 0u) { h.flags |= 1024u; } }
  var c = closures_new(slot, h.normal); var seen = h;
  if (HAIR && (s.flags & SH_FLAT_HAIR) != 0u && h.instance != NONE) { var i = inst_of(h.instance); if ((i.flags & (INST_HAIR | INST_BALL)) == INST_HAIR) { let a = i.normals + h.prim * 6u; seen.ng = i_normal(&i, mix(w_v3(a), w_v3(a + 3u), h.u)); } }
  xen_eval(s.function, s.bases, &seen, &c); closures_done(slot, &h, &c);
}
// For a sampled point: a spherical lamp's own normal; the disk lamps face the point they light.
fn lamp_normal_at(l: ptr<function, Lamp>, at: vec3<f32>, d: vec3<f32>) -> vec3<f32> { if ((*l).kind == LAMP_AREA) { return (*l).dir; } if ((*l).kind == LAMP_SUN || ((*l).flags & LAMP_SPHERE) == 0u || (*l).radius == 0.0) { return -d; } return r_norm_or(at - (*l).co, -d); }
