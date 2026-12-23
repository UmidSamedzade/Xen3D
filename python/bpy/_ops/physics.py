from .base import *
from .._scene import depsgraph


def _scn(): return S.scene()
def _world(make=True):
    s = _scn()
    if s.rigidbody_world is None and make: X.settings_new(s, 'rigidbody_world')
    return s.rigidbody_world
def _join(o, prop, name):
    """Puts an object into the world's collection of bodies or constraints, made when first needed."""
    w = _world(); c = getattr(w, prop)
    if c is None: c = _data().collections.new(name); setattr(w, prop, c)
    if o.name not in c.objects: c.objects.link(o)
def _leave(o, prop):
    w = _world(False); c = getattr(w, prop) if w else None
    if c is not None and o.name in c.objects: c.objects.unlink(o)
def _bodies(): return [o for o in _sel() if o.rigid_body]

# ---- rigid bodies ----
@op('rigidbody.world_add')
def _(): _world()
@op('rigidbody.world_remove')
def _():
    if _world(False) is None: return NO
    X.sim_keep(S.doc, False, bodies=True); X.settings_remove(_scn(), 'rigidbody_world')
def _body(o, type):
    if o.type not in ('MESH', 'EMPTY'): raise RuntimeError("Error: Can't add Rigid Body to non mesh object")
    if o.rigid_body is None: X.settings_new(o, 'rigid_body')
    o.rigid_body.type = type; _join(o, 'collection', 'RigidBodyWorld')
@op('rigidbody.object_add', 'ACTIVE')
def _(type='ACTIVE'): _body(_active(), type)
@op('rigidbody.objects_add', 'ACTIVE')
def _(type='ACTIVE'):
    for o in _sel():
        if o.type == 'MESH': _body(o, type)
def _unbody(o): _leave(o, 'collection'); X.settings_remove(o, 'rigid_body')
@op('rigidbody.object_remove', 'ACTIVE')
def _():
    o = _active()
    if o.rigid_body is None: raise RuntimeError('Error: Object has no Rigid Body settings to remove')
    _unbody(o)
@op('rigidbody.objects_remove', 'ACTIVE')
def _(): [_unbody(o) for o in _bodies()]
@op('rigidbody.shape_change', 'ACTIVE')
def _(type='MESH'):
    for o in _bodies(): o.rigid_body.collision_shape = type
@op('rigidbody.mass_calculate', 'ACTIVE')
def _(material='DEFAULT', density=1.0):
    d = X.density(material); d = density if d is None else d
    for o in _bodies():
        if o.type != 'MESH': continue
        import bmesh
        b = bmesh.new(); b.from_mesh(o.evaluated_get(depsgraph()).data); b.transform(o.matrix_world); o.rigid_body.mass = max(abs(b.calc_volume()) * d, 0.001); b.free()
@op('rigidbody.object_settings_copy', 'ACTIVE')
def _():
    a = _active()
    if a.rigid_body is None: return NO
    for o in _sel():
        if o != a and o.type == 'MESH':
            if o.rigid_body is None: _body(o, a.rigid_body.type)
            X.settings_new(o, 'rigid_body', a)
@op('rigidbody.constraint_add', 'ACTIVE')
def _(type='FIXED'):
    o = _active()
    if o.rigid_body_constraint is None: X.settings_new(o, 'rigid_body_constraint')
    o.rigid_body_constraint.type = type; _join(o, 'constraints', 'RigidBodyConstraints')
@op('rigidbody.constraint_remove', 'ACTIVE')
def _():
    o = _active()
    if o.rigid_body_constraint is None: raise RuntimeError('Error: Object has no Rigid Body Constraint to remove')
    _leave(o, 'constraints'); X.settings_remove(o, 'rigid_body_constraint')
@op('rigidbody.connect', 'ACTIVE')
def _(con_type='FIXED', pivot_type='CENTER', connection_pattern='SELECTED_TO_ACTIVE'):
    a = _active(); l = [o for o in _sel() if o.type == 'MESH']; pairs = []
    if len(l) < 2: raise RuntimeError('Error: No objects selected')
    if connection_pattern == 'CHAIN_DISTANCE':
        left = [o for o in l if o != a]; at = a
        while left: n = min(left, key=lambda o: (o.matrix_world.translation - at.matrix_world.translation).length); left.remove(n); pairs.append((at, n)); at = n
    else: pairs = [(a, o) for o in l if o != a]
    keep = list(S.selected.items()), S.active
    for p, q in pairs:
        u, v = p.matrix_world.translation, q.matrix_world.translation; e = _new_object('Constraint', None, u if pivot_type == 'ACTIVE' else v if pivot_type == 'SELECTED' else (u + v) / 2); e.empty_display_type = 'ARROWS'; e.empty_display_size = 1.0
        X.settings_new(e, 'rigid_body_constraint'); c = e.rigid_body_constraint; c.type = con_type; c.object1 = p; c.object2 = q; _join(e, 'constraints', 'RigidBodyConstraints')
        for o in (p, q):
            if o.rigid_body is None: _body(o, 'ACTIVE')
    S.selected.clear(); S.selected.update(keep[0]); S.active = keep[1]
@op('rigidbody.bake_to_keyframes', 'ACTIVE')
def _(frame_start=1, frame_end=250, step=1):
    """The movement becomes keys, straight between them, and the objects are bodies no more."""
    from mathutils import Matrix
    s = _scn(); l = [o for o in _bodies()]; back = s.frame_current
    if not l: return NO
    frames = list(range(frame_start, frame_end + 1, step)); seen = {o._h: [] for o in l}; first = s.rigidbody_world.point_cache.frame_start
    for f in range(min(first, frame_start), frame_end + 1):
        s.frame_set(f)
        if f in frames:
            for o in l: seen[o._h].append(o.matrix_world.copy())
    for o in l:
        _unbody(o); p = o.parent; old = None
        for f, m in zip(frames, seen[o._h]):
            if p is not None: s.frame_set(f); m = o.matrix_parent_inverse.inverted() @ p.matrix_world.inverted() @ m
            o.location = m.to_translation(); q = m.to_quaternion(); mode = o.rotation_mode
            if mode == 'QUATERNION':
                if old is not None and old.dot(q) < 0: q.negate()
                o.rotation_quaternion = old = q; path = 'rotation_quaternion'
            elif mode == 'AXIS_ANGLE': a, r = q.to_axis_angle(); o.rotation_axis_angle = (r, *a); path = 'rotation_axis_angle'
            else: old = o.rotation_euler = q.to_euler(mode, old) if old is not None else q.to_euler(mode); path = 'rotation_euler'
            o.keyframe_insert('location', frame=f); o.keyframe_insert(path, frame=f)
        for c in _curves(o):
            if c.data_path not in ('location', path): continue
            k = c.keyframe_points; [setattr(x, 'interpolation', 'LINEAR') for x in k]; v = [x.co[1] for x in k]
            for i in range(len(v) - 2, 0, -1):  # keys that say nothing new
                if abs(v[i - 1] - v[i]) < 1e-4 and abs(v[i + 1] - v[i]) < 1e-4: k.remove(k[i])
    s.frame_set(back)
def _curves(o): a = o.animation_data; s = a.action_slot; return [f for l in a.action.layers for st in l.strips for b in st.channelbags if b.slot == s for f in b.fcurves]

# ---- caches ----
def _say(l):
    import sys
    for p in l:
        if p not in S.problems: S.problems.add(p); print(f'xen3d: {p}', file=sys.stderr)
def _bake(which, bake):
    """Goes through all frames of the caches from the first and keeps them."""
    r = X.sim_range(S.doc, **which)
    if r is None: return NO
    X.sim_keep(S.doc, False, **which); _say(X.sim_run(S.doc, **which))
    if bake: X.sim_keep(S.doc, True, **which)
    S.touch()
@op('ptcache.bake_all')
def _(bake=True): return _bake({}, bake)
@op('ptcache.free_bake_all')
def _(): X.sim_keep(S.doc, False); S.touch()
def _cache():
    c = getattr(_ctx(), 'point_cache', None)
    if c is None: raise RuntimeError('Operator bpy.ops.ptcache.bake.poll() failed, context is incorrect (give the cache with bpy.context.temp_override(point_cache=...))')
    return c._which()
@op('ptcache.bake')
def _(bake=False): return _bake(_cache(), bake)
@op('ptcache.bake_from_cache')
def _(): X.sim_keep(S.doc, True, **_cache())
@op('ptcache.free_bake')
def _(): X.sim_keep(S.doc, False, **_cache()); S.touch()

# ---- fluids ----
def _domain():
    o = _active(); m = next((m for m in o.modifiers if m.type == 'FLUID' and m.fluid_type == 'DOMAIN'), None)
    if m is None: raise RuntimeError('Error: Bake failed: the active object has no fluid domain')
    return dict(object=o._h, name=m.name)
for _n in ('all', 'data'): op('fluid.bake_' + _n, 'ACTIVE')(lambda: _bake(_domain(), True))
# Everything of a fluid is worked out in one go, so its parts are there once the data is.
def _part():
    w = _domain()
    if not (X.sim_info(S.doc, **w) or (0, False))[1]: return _bake(w, True)
for _n in ('noise', 'mesh', 'particles', 'guides'): op('fluid.bake_' + _n, 'ACTIVE')(_part)
def _dry(): X.sim_keep(S.doc, False, **_domain()); S.touch()
for _n in ('all', 'data', 'noise', 'mesh', 'particles', 'guides'): op('fluid.free_' + _n, 'ACTIVE')(_dry)

def _around(l, up):
    """A box round objects with room to move, as the quick effects make it."""
    from mathutils import Vector
    p = [o.matrix_world @ Vector(c) for o in l for c in o.bound_box]; lo, hi = [Vector(f(q[i] for q in p) for i in range(3)) for f in (min, max)]; lo -= Vector((1, 1, 1 if up else 3)); hi += Vector((1, 1, 3 if up else 1)); return (lo + hi) / 2, (hi - lo) / 2
def _tank(name, l, up):
    import bpy
    at, half = _around(l, up); bpy.ops.mesh.primitive_cube_add(location=at); d = _active(); d.name = name; d.scale = half; m = d.modifiers.new('Fluid', 'FLUID'); m.fluid_type = 'DOMAIN'; return d, m.domain_settings
def _look(d, name): m = _data().materials.new(name + ' Material'); m.use_nodes = True; d.data.materials.append(m); t = m.node_tree; [t.nodes.remove(n) for n in list(t.nodes) if n.type != 'OUTPUT_MATERIAL']; return t, next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL')
def _flows(l, kind, **k):
    for o in l:
        m = next((m for m in o.modifiers if m.type == 'FLUID'), None) or o.modifiers.new('Fluid', 'FLUID'); m.fluid_type = 'FLOW'; o.display_type = 'WIRE'; f = m.flow_settings; f.flow_type = kind
        for a, v in k.items(): setattr(f, a, v)
def _meshes():
    l = [o for o in _sel() if o.type == 'MESH']
    if not l: raise RuntimeError('Error: Select at least one mesh object')
    return l
@op('object.quick_smoke')
def _(style='SMOKE', show_flows=False):
    l = _meshes(); _flows(l, style, flow_behavior='INFLOW'); d, s = _tank('Smoke Domain', l, True)
    if show_flows: [setattr(o, 'display_type', 'TEXTURED') for o in l]
    t, out = _look(d, 'Smoke Domain'); v = t.nodes.new('ShaderNodeVolumePrincipled'); v.location = (100, 200); t.links.new(v.outputs[0], out.inputs['Volume']); v.inputs['Density'].default_value = 5.0
    if style != 'SMOKE': v.inputs['Blackbody Intensity'].default_value = 1.0
@op('object.quick_liquid')
def _(show_flows=False):
    l = _meshes(); _flows(l, 'LIQUID', flow_behavior='GEOMETRY', surface_distance=0.0); d, s = _tank('Liquid Domain', l, False); s.domain_type = 'LIQUID'; d.data.polygons.foreach_set('use_smooth', [True] * len(d.data.polygons))
    if show_flows: [setattr(o, 'display_type', 'TEXTURED') for o in l]
    t, out = _look(d, 'Liquid Domain'); g = t.nodes.new('ShaderNodeBsdfGlass'); a = t.nodes.new('ShaderNodeVolumeAbsorption'); t.links.new(g.outputs[0], out.inputs['Surface']); t.links.new(a.outputs[0], out.inputs['Volume']); g.inputs['IOR'].default_value = 1.33; g.inputs['Roughness'].default_value = 0.0; a.inputs['Color'].default_value = (0.8, 0.9, 1.0, 1.0)

@op('object.quick_explode')
def _(style='EXPLODE', amount=100, frame_duration=50, frame_start=1, frame_end=10, velocity=1.0, fade=True):
    for o in _meshes():
        m = o.modifiers.new('ParticleSystem', 'PARTICLE_SYSTEM'); s = m.particle_system.settings; s.count = amount; s.frame_start = frame_start; s.frame_end = frame_end - frame_duration if frame_end > frame_duration else frame_start; s.lifetime = frame_duration; s.normal_factor = velocity; s.render_type = 'NONE'
        if style == 'EXPLODE': s.factor_random = velocity
        e = o.modifiers.new('Explode', 'EXPLODE'); e.use_edge_cut = False; e.show_unborn = e.show_alive = True; e.show_dead = not fade
        if fade:
            uv = o.data.uv_layers.new(name='Explode fade').name; e.particle_uv = uv; t, out = _look(o, 'Explode Fade'); o.data.materials[-1].name = 'Explode Fade'; n = t.nodes.new; p, x, c, r, q, u = [n('ShaderNode' + k) for k in ('BsdfPrincipled', 'MixShader', 'BsdfTransparent', 'ValToRGB', 'SeparateXYZ', 'UVMap')]; u.uv_map = uv
            r.color_ramp.elements[0].position = 0.8; r.color_ramp.elements[0].color = (1, 1, 1, 1); r.color_ramp.elements[1].color = (1, 1, 1, 0); l = t.links.new; l(u.outputs['UV'], q.inputs[0]); l(q.outputs['X'], r.inputs[0]); l(r.outputs['Alpha'], x.inputs[0]); l(c.outputs[0], x.inputs[1]); l(p.outputs[0], x.inputs[2]); l(x.outputs[0], out.inputs['Surface'])

# ---- dynamic paint ----
def _paint():
    m = next((m for m in _active().modifiers if m.type == 'DYNAMIC_PAINT'), None)
    if m is None: raise RuntimeError('Error: The active object has no Dynamic Paint modifier')
    return m
def _surface():
    m = _paint(); c = m.canvas_settings
    if c is None or c.canvas_surfaces.active is None: raise RuntimeError('Error: The active object is no canvas with a surface')
    return c.canvas_surfaces.active
@op('dpaint.type_toggle', 'ACTIVE')
def _(type='CANVAS'):
    m = _paint(); k = 'canvas_settings' if type == 'CANVAS' else 'brush_settings'
    if X.settings_has(m, k): X.settings_remove(m, k)
    else:
        X.settings_new(m, k)
        if type == 'CANVAS': m.canvas_settings.canvas_surfaces.add(name='Surface')
@op('dpaint.surface_slot_add', 'ACTIVE')
def _():
    c = _paint().canvas_settings
    if c is None: return NO
    l = c.canvas_surfaces; names = [s.name for s in l]; n = 'Surface'; i = 0
    while n in names: i += 1; n = f'Surface.{i:03}'
    l.add(name=n); l.active_index = len(l) - 1
@op('dpaint.surface_slot_remove', 'ACTIVE')
def _(): l = _paint().canvas_settings.canvas_surfaces; i = l.active_index; l.drop(i); l.active_index = max(i - 1, 0)
@op('dpaint.output_toggle', 'ACTIVE')
def _(output='A'):
    o = _active(); s = _surface(); n = s.output_name_a if output == 'A' else s.output_name_b
    if s.surface_format != 'VERTEX' or not n: return NO
    if s.surface_type == 'WEIGHT':
        g = o.vertex_groups.get(n); o.vertex_groups.remove(g) if g else o.vertex_groups.new(name=n); return
    a = o.data.color_attributes; c = a.get(n)
    if c: a.remove(c)
    else: a.new(n, 'BYTE_COLOR', 'CORNER')
@op('dpaint.bake', 'ACTIVE')
def _():
    if _surface().surface_format == 'IMAGE': raise RuntimeError('not supported by Xen3D: dynamic paint with an image sequence as surface format')
    return _bake(dict(object=_active()._h, name=_paint().name), True)

# ---- fields ----
@op('object.forcefield_toggle', 'ACTIVE')
def _():
    o = _active()
    if o.field is None: X.settings_new(o, 'field')
    o.field.type = 'FORCE' if o.field.type == 'NONE' else 'NONE'
_NAMES = {'GUIDE': 'CurveGuide', 'LENNARDJ': 'Lennard-Jones', 'TEXTURE': 'TextureField', 'FLUID': 'FluidField', 'FLUID_FLOW': 'FluidField'}
def field(o, type):
    """Gives an object a field with the values Blender starts that kind with."""
    X.settings_new(o, 'field'); f = o.field; f.type = 'FLUID_FLOW' if type == 'FLUID' else type
    for k, v in {'WIND': {'shape': 'PLANE', 'flow': 1.0, 'wind_factor': 1.0}, 'VORTEX': {'shape': 'PLANE'}, 'FLUID_FLOW': {'flow': 1.0}}.get(f.type, {}).items(): setattr(f, k, v)
@op('object.effector_add', 'OBJECT')
def _(type='FORCE', radius=1.0, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), **_k):
    if type == 'GUIDE':
        import bpy
        bpy.ops.curve.primitive_nurbs_path_add(radius=radius, location=location, rotation=rotation); o = _active(); o.name = o.data.name = 'CurveGuide'; o.data.use_path = True
    else: o = _new_object(_NAMES.get(type, type.capitalize()), None, location, rotation, scale); o.empty_display_size = radius; o.empty_display_type = 'SINGLE_ARROW' if type in ('WIND', 'VORTEX') else 'PLAIN_AXES'
    field(o, type)

# ---- particle systems ----
@op('object.particle_system_add', 'ACTIVE')
def _():
    o = _active()
    if o.type != 'MESH': return NO
    o.modifiers.new('ParticleSystem', 'PARTICLE_SYSTEM'); o.particle_systems.active_index = len(o.particle_systems) - 1
@op('object.particle_system_remove', 'ACTIVE')
def _():
    o = _active(); i = o.particle_systems.active_index
    if not len(o.particle_systems): return NO
    o.modifiers.remove([m for m in o.modifiers if m.type == 'PARTICLE_SYSTEM'][i])
def _ps(): o = _active(); p = o.particle_systems.active if o else None; return p
def _need_ps():
    p = _ps()
    if p is None: raise RuntimeError('Error: the active object has no particle system')
    return p
@op('particle.new', 'ACTIVE')
def _(): p = _need_ps(); s = p.settings; p.settings = s.copy() if s else _data().particles.new('ParticleSettings')
@op('particle.new_target', 'ACTIVE')
def _(): p = _need_ps(); p.targets.add(); p.active_particle_target_index = len(p.targets) - 1
@op('particle.target_remove', 'ACTIVE')
def _():
    p = _need_ps(); i = p.active_particle_target_index
    if not len(p.targets): return NO
    p.targets.drop(i); p.active_particle_target_index = max(i - 1, 0)
def _shift(l, i, d, put):
    if not 0 <= i + d < len(l): return NO
    l.move(i, i + d); put(i + d)
@op('particle.target_move_up', 'ACTIVE')
def _(): p = _need_ps(); return _shift(p.targets, p.active_particle_target_index, -1, lambda i: setattr(p, 'active_particle_target_index', i))
@op('particle.target_move_down', 'ACTIVE')
def _(): p = _need_ps(); return _shift(p.targets, p.active_particle_target_index, 1, lambda i: setattr(p, 'active_particle_target_index', i))
@op('particle.dupliob_refresh', 'ACTIVE')
def _(): _need_ps()
@op('particle.particle_system_remove_all', 'ACTIVE')
def _():
    o = _active()
    for m in [m for m in o.modifiers if m.type == 'PARTICLE_SYSTEM']: o.modifiers.remove(m)
@op('particle.duplicate_particle_system', 'ACTIVE')
def _(use_duplicate_settings=False): _copy_psys(_need_ps(), _active(), use_duplicate_settings)
def _copy_psys(p, to, fresh=False):
    m = to.modifiers.new(p.name, 'PARTICLE_SYSTEM'); q = m.particle_system; old = q.settings; q.settings = p.settings.copy() if fresh else p.settings; _drop(old)
    from .._rna import all_props
    for k, d in all_props('ParticleSystem').items():
        if not d.get('ro') and d['t'] not in ('COLLECTION', 'POINTER') and k not in ('name', 'active_particle_target_index') and p._is_set(k): q._set(k, p._get(k))
    q.targets.refill([p.targets._values(i) for i in range(len(p.targets))]); return q
@op('particle.copy_particle_systems', 'ACTIVE')
def _(space='OBJECT', remove_target_particles=True, use_active=False):
    a = _active(); l = [a.particle_systems.active] if use_active and len(a.particle_systems) else list(a.particle_systems); to = [o for o in _sel() if o != a and o.type == 'MESH']
    if not l or not to: return NO
    for o in to:
        if remove_target_particles:
            for m in [m for m in o.modifiers if m.type == 'PARTICLE_SYSTEM']: o.modifiers.remove(m)
        for p in l: _copy_psys(p, o)
def _state(): return _need_ps().settings.boids.active_boid_state
@op('boid.rule_add', 'ACTIVE')
def _(type='GOAL'): s = _state(); s.rules.add(type=type, name=type.replace('_', ' ').title()); s.active_boid_rule_index = len(s.rules) - 1
@op('boid.rule_del', 'ACTIVE')
def _(): s = _state(); i = s.active_boid_rule_index; s.rules.drop(i); s.active_boid_rule_index = max(i - 1, 0)
@op('boid.rule_move_up', 'ACTIVE')
def _(): s = _state(); return _shift(s.rules, s.active_boid_rule_index, -1, lambda i: setattr(s, 'active_boid_rule_index', i))
@op('boid.rule_move_down', 'ACTIVE')
def _(): s = _state(); return _shift(s.rules, s.active_boid_rule_index, 1, lambda i: setattr(s, 'active_boid_rule_index', i))
