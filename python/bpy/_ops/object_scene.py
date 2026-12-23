"""object.* and collection.*: deltas and visual transforms, parents, tracking, selection, arranging, collections and instances."""
import random
from .base import *
from .object_data import flip_name


def _all(): return list(S.scene().objects)
def _visible(): return [o for o in _all() if o.visible_get() and not o.hide_select]
def _select(objects, on=True):
    for o in objects:
        if on: S.selected[o._h] = True
        else: S.selected.pop(o._h, None)
def _done(x): return DONE if x else NO
def _geo(o):
    """World-space corners of what an object covers: its evaluated vertices, else its origin."""
    m = o.matrix_world
    if o.type in ('MESH', 'CURVE', 'SURFACE', 'FONT'):
        # A mesh that nothing deforms is read as it is: evaluating one object at a time is what makes thousands slow.
        plain = o.type == 'MESH' and not len(o.modifiers) and not o.data.shape_keys
        me = o.data if plain else o.evaluated_get(_ctx().evaluated_depsgraph_get()).to_mesh(); v = X.mesh_array(me, 'v.co').reshape(-1, 3)
        if len(v): a = np.array(m, 'f8'); return v.astype('f8') @ a[:3, :3].T + a[:3, 3]
    return np.array([m.to_translation()], 'f8')


# ---- transforms ----
@op('object.transforms_to_deltas', 'OBJECT')
def _(mode='ALL', reset_values=True):
    for o in _sel():
        if mode in ('ALL', 'LOC'):
            o.delta_location += o.location
            if reset_values: o.location = (0, 0, 0)
        if mode in ('ALL', 'ROT'):
            if o.rotation_mode == 'QUATERNION':
                o.delta_rotation_quaternion = o.delta_rotation_quaternion @ o.rotation_quaternion
                if reset_values: o.rotation_quaternion = (1, 0, 0, 0)
            elif o.rotation_mode == 'AXIS_ANGLE': raise RuntimeError('not supported by Xen3D: transforms_to_deltas with axis-angle rotation')
            else:
                order = o.rotation_mode
                o.delta_rotation_euler = (o.delta_rotation_euler.to_quaternion() @ o.rotation_euler.to_quaternion()).to_euler(order)
                if reset_values: o.rotation_euler = (0, 0, 0)
        if mode in ('ALL', 'SCALE'):
            o.delta_scale = [a * b for a, b in zip(o.delta_scale, o.scale)]
            if reset_values: o.scale = (1, 1, 1)
    S.touch()
@op('object.visual_transform_apply', 'OBJECT')
def _():
    for o, m in [(o, o.matrix_world.copy()) for o in _sel()]: o.matrix_world = m
    S.touch()


# ---- parents ----
def _without_scale(o):
    """The parent inverse that takes the parent's scale away, and the child's own transform that keeps it where it is."""
    p = o.parent
    base = o.matrix_world @ (o.matrix_parent_inverse @ o.matrix_basis).inverted_safe()
    inv = Matrix.Diagonal([1 / s if s else 1.0 for s in base.to_scale()] + [1.0]); return base, inv
def _renew(o, keep):
    w = o.matrix_world.copy(); base, inv = _without_scale(o); o.matrix_parent_inverse = inv
    if keep: o.matrix_basis = (base @ inv).inverted_safe() @ w
    else: o.location = (0, 0, 0)
@op('object.parent_no_inverse_set', 'OBJECT')
def _(keep_transform=False):
    p = _active(); done = False
    for o in _sel():
        if o == p: continue
        w = o.matrix_world.copy(); o.parent = p; o.matrix_parent_inverse = Matrix(); S.touch()
        if keep_transform: o.matrix_world = w; S.touch(); _renew(o, True)
        else: o.location = (0, 0, 0)
        done = True
    S.touch(); return _done(done)
@op('object.parent_inverse_apply', 'OBJECT')
def _():
    done = False
    for o in _sel():
        if o.parent: _renew(o, True); done = True
    S.touch(); return _done(done)


# ---- tracking ----
_TRACK = {'DAMPTRACK': 'DAMPED_TRACK', 'TRACKTO': 'TRACK_TO', 'LOCKTRACK': 'LOCKED_TRACK'}
@op('object.track_set', 'OBJECT')
def _(type='DAMPTRACK'):
    a = _active(); done = False
    for o in _sel():
        if o == a: continue
        c = o.constraints.new(_TRACK[type]); c.target = a; aims = o.type in ('CAMERA', 'LIGHT')
        if type == 'TRACKTO': c.track_axis = 'TRACK_NEGATIVE_Z'; c.up_axis = 'UP_Y'
        else:
            c.track_axis = 'TRACK_NEGATIVE_Z' if aims else 'TRACK_Y'
            if type == 'LOCKTRACK': c.lock_axis = 'LOCK_Y' if aims else 'LOCK_Z'
        done = True
    S.touch(); return _done(done)
@op('object.track_clear', 'OBJECT')
def _(type='CLEAR'):
    for o in _sel():
        w = o.matrix_world.copy()
        for c in [c for c in o.constraints if c.type in _TRACK.values()]: o.constraints.remove(c)
        if type == 'CLEAR_KEEP_TRANSFORM': S.touch(); o.matrix_world = w
    S.touch()


# ---- selection ----
def _start(extend):
    if not extend: S.selected.clear()
@op('object.select_grouped', 'ACTIVE')
def _(extend=False, type='CHILDREN_RECURSIVE'):
    a = _active(); everything = _visible(); p = a.parent
    if type in ('HOOK', 'KEYINGSET'): raise RuntimeError(f'not supported by Xen3D: object.select_grouped type {type}')
    if type == 'CHILDREN': found = list(a.children)
    elif type == 'CHILDREN_RECURSIVE': found = list(a.children_recursive)
    elif type == 'PARENT': found = [p] if p else []
    elif type == 'SIBLINGS': found = [o for o in everything if p and o.parent == p]
    elif type == 'TYPE': found = [o for o in everything if o.type == a.type]
    elif type == 'COLLECTION':
        mine = [c for c in a.users_collection]; found = [o for o in everything if any(o.name in c.objects for c in mine)]
    elif type == 'PASS': found = [o for o in everything if o.pass_index == a.pass_index]
    elif type == 'COLOR': found = [o for o in everything if all(abs(x - y) < 1e-6 for x, y in zip(o.color, a.color))]
    elif type == 'LIGHT_TYPE':
        if a.type != 'LIGHT': raise RuntimeError('Error: Active object must be a light')
        found = [o for o in everything if o.type == 'LIGHT' and o.data.type == a.data.type]
    before = set(S.selected); _start(extend); _select([o for o in found if o in everything])
    if type == 'PARENT' and p: S.active = p._h
    return _done(set(S.selected) != before)
@op('object.select_hierarchy', 'ACTIVE')
def _(direction='PARENT', extend=False):
    a = _active(); picked = _sel() or [a]; vis = _visible()
    found = [o.parent for o in picked if o.parent] if direction == 'PARENT' else [c for o in picked for c in o.children]
    found = [o for o in found if o in vis]
    if not found: return NO
    next_active = a.parent if direction == 'PARENT' else next(iter(a.children), None)
    _start(extend); _select(found)
    if next_active and next_active in vis: S.active = next_active._h
@op('object.select_linked', 'ACTIVE')
def _(extend=False, type='OBDATA'):
    a = _active()
    if type == 'OBDATA': match = (lambda o: a.data is not None and o.data == a.data)
    elif type == 'MATERIAL': match = (lambda o: a.active_material is not None and any(s.material == a.active_material for s in o.material_slots))
    elif type == 'DUPGROUP': match = (lambda o: a.instance_collection is not None and o.instance_collection == a.instance_collection)
    else: raise RuntimeError(f'not supported by Xen3D: object.select_linked type {type}')
    found = [o for o in _visible() if match(o)]
    if not found: return NO
    _start(extend); _select(found)
@op('object.select_mirror', 'OBJECT')
def _(extend=False):
    by = {o.name: o for o in _visible()}
    found = [by[f] for o in _sel() if (f := flip_name(o.name)) != o.name and f in by]
    _start(extend); _select(found)
@op('object.select_more', 'OBJECT')
def _():
    picked = _sel(); _select([o.parent for o in picked if o.parent] + [c for o in picked for c in o.children])
@op('object.select_less', 'OBJECT')
def _():
    had = set(S.selected)
    _select([o for o in _sel() if o.parent and o.parent._h not in had or any(c._h not in had for c in o.children)], False)
@op('object.select_random', 'OBJECT')
def _(ratio=0.5, seed=0, action='SELECT'):
    """The same seed picks the same objects, though not the ones Blender would."""
    r = random.Random(seed)
    _select([o for o in _visible() if r.random() < ratio], action == 'SELECT')
@op('object.select_camera', 'OBJECT')
def _(extend=False):
    c = S.scene().camera
    if c is None: raise RuntimeError('Warning: No camera found')
    _start(extend); _select([c]); S.active = c._h
@op('object.select_same_collection', 'OBJECT')
def _(collection=''):
    names = [collection] if collection else [c.name for c in _active().users_collection]
    _select([o for o in _visible() if any(c.name in names for c in o.users_collection)])
@op('object.hide_render_clear_all', 'OBJECT')
def _():
    for o in _all(): o.hide_render = False
    S.touch()


# ---- arranging ----
@op('object.align', 'OBJECT')
def _(bb_quality=True, align_mode='OPT_2', relative_to='OPT_4', align_axis=frozenset()):
    def box(o):
        v = _geo(o) if bb_quality else np.array([o.matrix_world @ Vector(c) for c in o.bound_box] if o.type != 'EMPTY' else [o.matrix_world.to_translation()], 'f8')
        return v.min(0), v.max(0)
    def point(b): return b[0] if align_mode == 'OPT_1' else b[1] if align_mode == 'OPT_3' else (b[0] + b[1]) / 2
    picked = _sel(); boxes = [box(o) for o in picked]
    if not picked: return NO
    if relative_to == 'OPT_1': to = np.zeros(3)
    elif relative_to == 'OPT_2': to = np.array(S.scene().cursor.location, 'f8')
    elif relative_to == 'OPT_3': to = (np.min([b[0] for b in boxes], 0) + np.max([b[1] for b in boxes], 0)) / 2
    else:
        a = _active()
        if a is None: raise RuntimeError('Error: No active object')
        to = point(box(a))
    for o, b in zip(picked, boxes):
        d = to - point(b); step = Vector([float(d[i]) if 'XYZ'[i] in align_axis else 0.0 for i in range(3)])
        if o.parent is None: o.location += step
        else: o.matrix_world = Matrix.Translation(step) @ o.matrix_world
    S.touch()
@op('object.randomize_transform', 'OBJECT')
def _(random_seed=0, use_delta=False, use_loc=True, loc=(0, 0, 0), use_rot=True, rot=(0, 0, 0), use_scale=True, scale_even=False, scale=(1, 1, 1)):
    """The same seed gives the same result, though not the numbers Blender would."""
    r = random.Random(random_seed); spread = lambda w: [(2 * r.random() - 1) * x for x in w]
    for o in _sel():
        if use_loc:
            d = Vector(spread(loc))
            if use_delta: o.delta_location += d
            else: o.location += d
        if use_rot:
            d = spread(rot); p = 'delta_rotation_euler' if use_delta else 'rotation_euler'; setattr(o, p, [a + b for a, b in zip(getattr(o, p), d)])
        if use_scale:
            # A factor between 1 and the given one, either way round.
            f = [1 + (s - 1) * (2 * r.random() - 1) if s != 1 else 1.0 for s in scale]
            if scale_even: f = [f[0]] * 3
            p = 'delta_scale' if use_delta else 'scale'; setattr(o, p, [a * b for a, b in zip(getattr(o, p), f)])
    S.touch()


# ---- collections ----
def _collections(): return [S.scene().collection, *_data().collections]
def _by_uid(uid):
    if uid < 0: return S.scene().collection
    c = next((c for c in _collections() if c.session_uid == uid), None)
    if c is None: raise RuntimeError('Error: Collection not found')
    return c
def _new_collection(name): return _data().collections.new(name)
def _unlink_all(o):
    for c in o.users_collection: c.objects.unlink(o)
def _move(collection_uid, is_new, new_collection_name, link):
    target = _by_uid(collection_uid); picked = _sel()
    if not picked: raise RuntimeError('Error: No objects selected')
    if is_new:
        c = _new_collection(new_collection_name or 'Collection'); target.children.link(c); target = c
    for o in picked:
        if link and o.name in target.objects: continue
        if not link: _unlink_all(o)
        target.objects.link(o); S.selected[o._h] = True
    S.touch()
@op('object.move_to_collection', 'OBJECT')
def _(collection_uid=-1, is_new=False, new_collection_name=''): _move(collection_uid, is_new, new_collection_name, False)
@op('object.link_to_collection', 'OBJECT')
def _(collection_uid=-1, is_new=False, new_collection_name=''): _move(collection_uid, is_new, new_collection_name, True)
def _named(name):
    c = _data().collections.get(name)
    if c is None: raise RuntimeError(f"Error: Collection '{name}' not found")
    return c
def _link(c, objects):
    have = {o._h for o in c.objects}
    for o in objects:
        if o._h not in have: c.objects.link(o); have.add(o._h)
@op('collection.create')
def _(name='Collection'):
    if not _sel(): return NO
    _link(_new_collection(name), _sel()); S.touch()
@op('collection.objects_remove_all')
def _():
    for o in _sel(): _unlink_all(o)
    S.selected.clear(); S.touch()
@op('collection.objects_remove')
def _(collection=''):
    c = _named(collection)
    for o in _sel():
        if o.name in c.objects: c.objects.unlink(o)
    S.touch()
@op('collection.objects_add_active')
def _(collection=''):
    _link(_named(collection), _sel()); S.touch()
@op('collection.objects_remove_active')
def _(collection=''):
    c = _named(collection)
    for o in _sel():
        if o.name in c.objects: c.objects.unlink(o)
    S.touch()
@op('object.collection_add', 'ACTIVE')
def _(): _link(_new_collection('Collection'), [_active()]); S.touch()
@op('object.collection_link', 'ACTIVE')
def _(collection=''): _link(_named(collection), [_active()]); S.touch()
def _in_context():
    """The collection a button stands for: only a context override gives one here."""
    from .._scene import Context
    return Context._over.get('collection')
@op('object.collection_objects_select', 'ACTIVE')
def _():
    c = _in_context()
    if c is None: return NO
    _select([o for o in _visible() if o.name in c.objects])
@op('object.collection_remove', 'ACTIVE')
def _():
    c = _in_context()
    if c is None: return NO
    _drop(c); S.touch()
@op('object.collection_unlink', 'ACTIVE')
def _():
    c = _in_context()
    if c is None: raise RuntimeError('Operator bpy.ops.object.collection_unlink.poll() failed, context is incorrect')
    c.objects.unlink(_active()); S.touch()
@op('object.collection_instance_add', 'OBJECT')
def _(name='Collection', collection='', session_uid=0, location=(0, 0, 0), rotation=(0, 0, 0), **k):
    c = _by_uid(session_uid) if session_uid else _named(collection or name)
    o = _new_object(c.name, None, location, rotation); o.instance_type = 'COLLECTION'; o.instance_collection = c; S.touch()
@op('object.data_instance_add', 'OBJECT')
def _(name='', type='MESH', session_uid=0, location=(0, 0, 0), rotation=(0, 0, 0), **k):
    kinds = {'MESH': 'meshes', 'CURVE': 'curves', 'CAMERA': 'cameras', 'LIGHT': 'lights', 'ARMATURE': 'armatures', 'LATTICE': 'lattices', 'META': 'metaballs', 'VOLUME': 'volumes', 'CURVES': 'hair_curves', 'POINTCLOUD': 'pointclouds'}
    if type not in kinds: raise RuntimeError(f'not supported by Xen3D: object.data_instance_add type {type}')
    all_ = getattr(_data(), kinds[type]); d = next((x for x in all_ if x.session_uid == session_uid), None) if session_uid else all_.get(name)
    if d is None: raise RuntimeError(f"Error: {type.title()} '{name}' not found")
    _new_object(d.name, d, location, rotation); S.touch()
@op('object.duplicates_make_real', 'OBJECT')
def _(use_base_parent=False, use_hierarchy=False):
    done = False
    for e in _sel():
        if e.instance_type in ('VERTS', 'FACES'): raise RuntimeError(f'not supported by Xen3D: duplicates_make_real of {e.instance_type.lower()} instances')
        c = e.instance_collection
        if e.instance_type != 'COLLECTION' or c is None: continue
        base = e.matrix_world @ Matrix.Translation(-c.instance_offset); made = {}
        for o in c.all_objects:
            n = o.copy(); made[o] = (n, base @ o.matrix_world)
            for target in e.users_collection: target.objects.link(n)
        for o, (n, w) in made.items():
            n.parent = None; n.matrix_parent_inverse = Matrix()
        for o, (n, w) in made.items():
            if use_hierarchy and o.parent in made:
                p, pw = made[o.parent]; n.parent = p; n.matrix_parent_inverse = Matrix(); n.matrix_basis = pw.inverted_safe() @ w
            elif use_base_parent: n.parent = e; n.matrix_parent_inverse = e.matrix_world.inverted_safe(); n.matrix_basis = w
            else: n.matrix_basis = w
            S.selected[n._h] = True
        e.instance_type = 'NONE'; e.instance_collection = None; S.selected.pop(e._h, None); done = True
    S.touch(); return _done(done)
@op('object.instance_offset_from_cursor', 'ACTIVE')
def _():
    c = _offset_collection(); c.instance_offset = S.scene().cursor.location
def _offset_collection():
    from .._scene import active_collection
    return active_collection()
@op('object.instance_offset_from_object', 'ACTIVE')
def _(): _offset_collection().instance_offset = _active().matrix_world.to_translation()
@op('object.instance_offset_to_cursor', 'ACTIVE')
def _(): S.scene().cursor.location = _offset_collection().instance_offset


# ---- data of several objects ----
@op('object.subdivision_set', 'ACTIVE')
def _(level=1, relative=False, ensure_modifier=True):
    done = False
    for o in _sel() or [_active()]:
        if o.type not in ('MESH', 'CURVE', 'SURFACE', 'FONT'): continue
        m = next((m for m in o.modifiers if m.type == 'SUBSURF'), None)
        if m is None:
            if not ensure_modifier or relative and level <= 0: continue
            m = o.modifiers.new('Subdivision', 'SUBSURF'); m.levels = max(level, 0)
        else: m.levels = max(m.levels + level if relative else level, 0)
        done = True
    S.touch(); return _done(done)
@op('object.voxel_remesh', 'ACTIVE')
def _():
    o = _active()
    if o.type != 'MESH': return NO
    d = o.data
    if d.remesh_voxel_size <= 0: raise RuntimeError('Error: Voxel remesher cannot run with a voxel size of 0.0')
    if d.shape_keys is not None: raise RuntimeError('Error: Voxel remesher cannot run with shape keys')
    tmp = _data().meshes.new('remesh'); X.mesh_replace(tmp, d); t = _data().objects.new('remesh', tmp)
    try:
        from .._scene import active_collection
        active_collection().objects.link(t); m = t.modifiers.new('Remesh', 'REMESH'); m.mode = 'VOXEL'; m.voxel_size = d.remesh_voxel_size; m.adaptivity = d.remesh_voxel_adaptivity; m.use_smooth_shade = False
        S.touch(); X.mesh_replace(d, X.eval_mesh(S.doc, t._h), True)
    finally: _drop(t); _drop(tmp)
    S.touch()
@op('object.join_uvs', 'ACTIVE')
def _():
    a = _active(); done = False
    if a.type != 'MESH': raise RuntimeError('Error: Active object is not a mesh')
    src = a.data.uv_layers.active
    if src is None: return NO
    uv = np.empty(2 * len(a.data.loops), 'f4'); src.data.foreach_get('uv', uv); counts = X.mesh_array(a.data, 'p.loop_total')
    for o in _sel():
        if o == a or o.type != 'MESH' or o.data == a.data: continue
        d = o.data
        if len(d.vertices) != len(a.data.vertices) or len(d.loops) != len(a.data.loops) or not np.array_equal(X.mesh_array(d, 'p.loop_total'), counts): raise RuntimeError(f"Warning: Object '{o.name}' has a different topology")
        (d.uv_layers.active or d.uv_layers.new(name=src.name)).data.foreach_set('uv', uv); done = True
    S.touch(); return _done(done)
@op('object.visual_geometry_to_objects', 'ACTIVE')
def _():
    dg = _ctx().evaluated_depsgraph_get(); made = []
    for o in _sel():
        if o.type not in ('MESH', 'CURVE', 'SURFACE', 'FONT'): continue
        e = o.evaluated_get(dg); me = _data().meshes.new_from_object(e, depsgraph=dg)
        if not len(me.vertices): _drop(me); continue
        me.name = o.data.name if o.type == 'MESH' else o.name
        if o.type == 'MESH': n = o.copy(); n.modifiers.clear(); n.constraints.clear(); n.animation_data_clear(); n._set('data', me)
        else: n = _data().objects.new(o.name, me); n.matrix_world = o.matrix_world
        for c in o.users_collection: c.objects.link(n)
        made.append((o, n))
    if not made: return NO
    a = _active(); S.selected.clear()
    for o, n in made:
        S.selected[n._h] = True
        if o == a: S.active = n._h
    S.touch()
@op('object.empty_image_add', 'OBJECT')
def _(filepath='', name='', session_uid=0, background=False, location=(0, 0, 0), rotation=(0, 0, 0), **k):
    images = _data().images
    i = images.load(filepath, check_existing=True) if filepath else next((i for i in images if i.session_uid == session_uid), None) if session_uid else images.get(name)
    if i is None: raise RuntimeError('Error: No image given: pass filepath or name')
    o = _new_object('Empty', None, location, rotation); o.empty_display_type = 'IMAGE'; o.data = i; S.touch()


# ---- what a view or a render shows ----
@op('object.isolate_type_render', 'ACTIVE')
def _():
    a = _active()
    for o in _all():
        if o == a or o.type == a.type: o.hide_render = not (o._h in S.selected)
    S.touch()
@op('object.hide_collection', 'OBJECT')
def _(collection_index=-1, toggle=False, extend=False):
    layer = _ctx().view_layer.layer_collection.children
    if not 0 < collection_index <= len(layer): return NO
    pick = layer[collection_index - 1]
    if toggle: pick.hide_viewport = not pick.hide_viewport
    else:
        for c in layer: c.hide_viewport = c.collection != pick.collection and not (extend and not c.hide_viewport)
    S.touch()
@op('object.drop_named_material', 'ACTIVE')
def _(name='', session_uid=0):
    m = next((m for m in _data().materials if m.session_uid == session_uid), None) if session_uid else _data().materials.get(name)
    if m is None: return NO
    _active().active_material = m; S.touch()
@op('object.duplicate_move_linked', 'OBJECT')
def _(**k):
    r = _impl['object.duplicate'](linked=True)
    for o in _sel(): o.location += Vector((k.get('TRANSFORM_OT_translate') or {}).get('value', (0, 0, 0)))
    S.touch(); return r
