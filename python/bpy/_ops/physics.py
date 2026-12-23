from .base import *
from .._scene import depsgraph


def _scn(): return S.scene()
def _world(make=True):
    s = _scn()
    if s.rigidbody_world is None and make: X.group_new(s, 'rigidbody_world')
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
    X.sim_keep(S.doc, False, bodies=True); X.group_remove(_scn(), 'rigidbody_world')
def _body(o, type):
    if o.type not in ('MESH', 'EMPTY'): raise RuntimeError("Error: Can't add Rigid Body to non mesh object")
    if o.rigid_body is None: X.group_new(o, 'rigid_body')
    o.rigid_body.type = type; _join(o, 'collection', 'RigidBodyWorld')
@op('rigidbody.object_add', 'ACTIVE')
def _(type='ACTIVE'): _body(_active(), type)
@op('rigidbody.objects_add', 'ACTIVE')
def _(type='ACTIVE'):
    for o in _sel():
        if o.type == 'MESH': _body(o, type)
def _unbody(o): _leave(o, 'collection'); X.group_remove(o, 'rigid_body')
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
            X.group_new(o, 'rigid_body', a)
@op('rigidbody.constraint_add', 'ACTIVE')
def _(type='FIXED'):
    o = _active()
    if o.rigid_body_constraint is None: X.group_new(o, 'rigid_body_constraint')
    o.rigid_body_constraint.type = type; _join(o, 'constraints', 'RigidBodyConstraints')
@op('rigidbody.constraint_remove', 'ACTIVE')
def _():
    o = _active()
    if o.rigid_body_constraint is None: raise RuntimeError('Error: Object has no Rigid Body Constraint to remove')
    _leave(o, 'constraints'); X.group_remove(o, 'rigid_body_constraint')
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
        X.group_new(e, 'rigid_body_constraint'); c = e.rigid_body_constraint; c.type = con_type; c.object1 = p; c.object2 = q; _join(e, 'constraints', 'RigidBodyConstraints')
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

# ---- fields ----
@op('object.forcefield_toggle', 'ACTIVE')
def _():
    o = _active()
    if o.field is None: X.group_new(o, 'field')
    o.field.type = 'FORCE' if o.field.type == 'NONE' else 'NONE'
_NAMES = {'GUIDE': 'CurveGuide', 'LENNARDJ': 'Lennard-Jones', 'TEXTURE': 'TextureField', 'FLUID': 'FluidField', 'FLUID_FLOW': 'FluidField'}
def field(o, type):
    """Gives an object a field with the values Blender starts that kind with."""
    X.group_new(o, 'field'); f = o.field; f.type = 'FLUID_FLOW' if type == 'FLUID' else type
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
