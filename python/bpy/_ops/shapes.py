"""Operators of lattices, metaballs, volumes and point clouds, hooks, binding, and copies made real."""
from .base import *
from .base import _ctx, _active, _sel, _data, _new_object, _drop, _impl


# ---- adding ----
def _add(name, what):
    def f(radius=1.0, enter_editmode=False, **k):
        o = _new_object(*what(radius), **k)
        if enter_editmode: S.mode = 'EDIT'
        return DONE
    _impl[name] = f; f._mode = None; return f
_empty = _impl['object.empty_add']
@op('object.add')
def _(type='EMPTY', radius=1.0, enter_editmode=False, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), align='WORLD', **k):
    d = _data(); at = dict(location=location, rotation=rotation, scale=scale)
    if type == 'EMPTY': return _empty(type='PLAIN_AXES', radius=radius, **at)
    if type == 'LATTICE': at['scale'] = [radius * x for x in scale]
    if type == 'META': return _impl['object.metaball_add'](radius=2.0 * radius, **at)
    if type == 'CAMERA': return _impl['object.camera_add'](**at)
    if type == 'ARMATURE': return _impl['object.armature_add'](radius=radius, **at)
    if type == 'FONT': return _impl['object.text_add'](radius=radius, **at)
    if type == 'LIGHT': return _impl['object.light_add'](**at)
    make = {'MESH': ('Mesh', lambda: d.meshes.new('Mesh')), 'CURVE': ('Curve', lambda: d.curves.new('Curve', 'CURVE')), 'SURFACE': ('Surf', lambda: d.curves.new('Surf', 'SURFACE')), 'LATTICE': ('Lattice', lambda: d.lattices.new('Lattice')), 'VOLUME': ('Volume', lambda: d.volumes.new('Volume')), 'POINTCLOUD': ('PointCloud', lambda: d.pointclouds.new('PointCloud'))}.get(type)
    if make is None: raise RuntimeError(f'not supported by Xen3D: object.add type {type}')
    _new_object(make[0], make[1](), **at)
    if enter_editmode: S.mode = 'EDIT'
@op('object.lattice_add_to_selected', 'OBJECT')
def _(fit_to_selected=True, radius=1.0, margin=0.0, add_modifiers=True, resolution_u=2, resolution_v=2, resolution_w=2, enter_editmode=False, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), align='WORLD', **k):
    l = [o for o in _sel() if o.type in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'CURVES', 'LATTICE')]; size = [radius * x for x in scale]
    if fit_to_selected and l:
        p = np.array([list(o.matrix_world @ Vector(c)) for o in l for c in (o.bound_box if o.type != 'LATTICE' else [(0, 0, 0)])]); lo, hi = p.min(0) - margin, p.max(0) + margin; location = ((lo + hi) / 2).tolist(); size = [x if x > 1e-6 else 1.0 for x in (hi - lo).tolist()]; rotation = (0, 0, 0)
    n = _new_object('Lattice', _data().lattices.new('Lattice'), location, rotation, size); X.lattice_dims(n.data, [resolution_u, resolution_v, resolution_w], True)
    if add_modifiers:
        for o in l: o.modifiers.new('Lattice', 'LATTICE').object = n
@op('object.metaball_add')
def _(type='BALL', radius=2.0, enter_editmode=False, align='WORLD', location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1)):
    o = _active()
    if not (S.mode == 'EDIT' and o and o.type == 'META'): o = _new_object('Mball', _data().metaballs.new('Mball'), location, rotation, scale); at = None; o.data.resolution = .2 * radius; o.data.render_resolution = .1 * radius
    else: at = o.matrix_world.inverted_safe() @ Matrix.LocRotScale(Vector(location), Euler(rotation), None)
    e = o.data.elements.new(type); k = radius / 2; e.radius = radius; o.data.__dict__['_active'] = e._i
    if type != 'ELLIPSOID': e.size_x = e.size_y = e.size_z = k
    if at: e.co = at.translation; e.rotation = at.to_quaternion()
    [setattr(x, 'select', x == e) for x in o.data.elements]
    if enter_editmode: S.mode = 'EDIT'
@op('object.volume_add')
def _(enter_editmode=False, align='WORLD', location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1)): _new_object('Volume', _data().volumes.new('Volume'), location, rotation, scale)
@op('object.pointcloud_random_add')
def _(align='WORLD', location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), **k):
    p = _data().pointclouds.new('PointCloud'); p.resize(400); r = np.random.RandomState(0); p.points.foreach_set('co', r.uniform(-1, 1, 1200).astype('f4')); p.points.foreach_set('radius', r.uniform(0, .05, 400).astype('f4')); _new_object('PointCloud', p, location, rotation, scale)


# ---- copies made real ----
@op('object.duplicates_make_real', 'OBJECT')
def _(use_base_parent=False, use_hierarchy=False):
    tops = [o for o in _sel() if o.instance_type != 'NONE']
    if not tops: return NO
    rows = X.shown(S.doc, False); view = _ctx().scene.collection
    for top in tops:
        made = {}; colls = top.users_collection or (view,)
        for h, m, path, _ in rows:
            if not path or path[0][0] != top._h: continue
            src = wrap(S.doc, h); n = src.copy(); n.parent = None; n.parent_type = 'OBJECT'; n.constraints.clear() if len(n.constraints) else None; n.instance_type = 'NONE'; n.animation_data_clear(); made[(tuple(map(tuple, path)), h)] = (n, src, Matrix((m[:4], m[4:8], m[8:12], m[12:])))
            for c in colls: c.objects.link(n)
            S.selected[n._h] = True
        for (path, h), (n, src, m) in made.items():
            up = None
            if use_hierarchy:
                q = src.parent
                while q is not None and up is None:  # the copy, from the same instance, of what the original hangs on
                    # In a collection each member has a number of its own.
                    up = next((made[k][0] for k in made if k[1] == q._h and len(k[0]) == len(path) and k[0][:-1] == path[:-1] and (wrap(S.doc, path[-1][0]).instance_type == 'COLLECTION' or k[0] == path)), None); q = q.parent
                if up is None and len(path) > 1: up = made.get((path[:-1], path[-1][0]), (None,))[0]
            if up is None and use_base_parent: up = top
            n.parent = up; pm = (made[next(k for k in made if made[k][0] == up)][2] if up is not None and up != top else top.matrix_world) if up is not None else Matrix()
            n.matrix_parent_inverse = Matrix(); n.matrix_basis = pm.inverted_safe() @ m
        top.instance_type = 'NONE'; S.selected.pop(top._h, None)
    S.touch()


# ---- hooks ----
def _picked(o):
    """The selected points of the object being edited, and their middle."""
    if o.type not in ('MESH', 'LATTICE'): raise RuntimeError(f'not supported by Xen3D: hooks on a {o.type.lower()} in edit mode; use HookModifier.vertex_indices_set')
    s = np.flatnonzero(X.mesh_array(o.data, 'v.select'))
    if not len(s): raise RuntimeError('Error: Requires selected vertices or active vertex group')
    return s.tolist(), Vector(X.mesh_array(o.data, 'v.co').reshape(-1, 3)[s].mean(0, dtype='f8').tolist())
def _hookable(): o = _active(); return o if o and S.mode == 'EDIT' and o.type in ('MESH', 'LATTICE', 'CURVE', 'SURFACE') else None
def _need_edit():
    o = _hookable()
    if o is None: raise RuntimeError('Operator bpy.ops.object.hook.poll() failed, context is incorrect')
    return o
def _hook(o, target, bone=''):
    i, c = _picked(o); m = o.modifiers.new('Hook-' + target.name, 'HOOK')
    # In front of the first modifier that is not a deforming one, as Blender puts them.
    at = next((k for k, x in enumerate(o.modifiers) if x.type not in ('HOOK', 'ARMATURE')), len(o.modifiers) - 1)
    if at < len(o.modifiers) - 1 and o.modifiers[at] != m: o.modifiers.move(len(o.modifiers) - 1, at); m = o.modifiers[at]
    m.center = c; m.vertex_indices_set(i); m.subtarget = bone; m.object = target; return c, m
@op('object.hook_add_newob')
def _():
    o = _need_edit(); _, c = _picked(o); mode = S.mode; keep, act = dict(S.selected), S.active
    e = _new_object('Empty', None, o.matrix_world @ c); e.empty_display_type = 'PLAIN_AXES'; S.selected.clear(); S.selected.update(keep); S.active = act; S.mode = mode; S.touch(); _hook(o, e)
@op('object.hook_add_selob')
def _(use_bone=False):
    o = _need_edit(); t = next((x for x in _sel() if x != o), None)
    if t is None: raise RuntimeError('Error: Cannot add hook with no other selected objects')
    b = ''
    if use_bone:
        if t.type != 'ARMATURE': raise RuntimeError('Error: Cannot add hook bone for a non armature object')
        a = t.data.bones.active
        if a is None: raise RuntimeError('Error: Cannot add hook bone without an active bone')
        b = a.name
    _hook(o, t, b)
def _mod(name, o=None):
    o = o or _active(); m = o.modifiers.get(name) if name else next((m for m in o.modifiers if m.type == 'HOOK'), None)
    if m is None or m.type != 'HOOK': raise RuntimeError('Error: Could not find hook modifier')
    return o, m
@op('object.hook_remove')
def _(modifier=''): o, m = _mod(modifier, _need_edit()); o.modifiers.remove(m)
@op('object.hook_reset')
def _(modifier=''): o, m = _mod(modifier, _need_edit()); m._catch(m.object)
@op('object.hook_recenter')
def _(modifier=''): o, m = _mod(modifier, _need_edit()); m.center = o.matrix_world.inverted_safe() @ S.scene().cursor.location
@op('object.hook_assign')
def _(modifier=''): o, m = _mod(modifier, _need_edit()); i, c = _picked(o); m.vertex_indices_set(i); m.center = c
@op('object.hook_select')
def _(modifier=''):
    o, m = _mod(modifier, _need_edit()); a = X.mesh_array(o.data, 'v.select').copy(); a[list(m.vertex_indices)] = True; X.mesh_assign(o.data, 'v.select', a)


# ---- binding ----
def _bind(kind, flag):
    def f(modifier=''):
        o = _active(); m = o.modifiers.get(modifier)
        if m is None or m.type != kind: return NO
        if getattr(m, flag): m._set(flag, False); [m._unset(k) for k in ('bind_rest', 'bind_target')]
        else: X.bind_modifier(S.doc, o._h, modifier)
        S.touch(); return DONE
    return f
_impl['object.meshdeform_bind'] = f = _bind('MESH_DEFORM', 'is_bound'); f._mode = 'ACTIVE'
_impl['object.laplaciandeform_bind'] = f = _bind('LAPLACIANDEFORM', 'is_bind'); f._mode = 'ACTIVE'


# ---- lattices ----
def _lattice():
    o = _active()
    if o is None or o.type != 'LATTICE' or S.mode != 'EDIT': raise RuntimeError('Operator bpy.ops.lattice.poll() failed, context is incorrect')
    return o.data
def _sget(l): return X.mesh_array(l, 'v.select').copy()
def _grid(l): u, v, w = X.lattice_dims(l); return w, v, u
@op('lattice.select_all')
def _(action='TOGGLE'): l = _lattice(); s = _sget(l); X.mesh_assign(l, 'v.select', ~s if action == 'INVERT' else np.full(len(s), action == 'SELECT' or action == 'TOGGLE' and not s.any()))
def _near(s): o = s.copy(); [np.logical_or(o[tuple(slice(1, None) if a == k else slice(None) for a in range(3))], s[tuple(slice(None, -1) if a == k else slice(None) for a in range(3))], out=o[tuple(slice(1, None) if a == k else slice(None) for a in range(3))]) for k in range(3)]; [np.logical_or(o[tuple(slice(None, -1) if a == k else slice(None) for a in range(3))], s[tuple(slice(1, None) if a == k else slice(None) for a in range(3))], out=o[tuple(slice(None, -1) if a == k else slice(None) for a in range(3))]) for k in range(3)]; return o
@op('lattice.select_more')
def _(): l = _lattice(); X.mesh_assign(l, 'v.select', _near(_sget(l).reshape(_grid(l))).ravel())
@op('lattice.select_less')
def _(): l = _lattice(); X.mesh_assign(l, 'v.select', ~_near(~_sget(l).reshape(_grid(l))).ravel())
@op('lattice.select_mirror')
def _(axis={'X'}, extend=False):
    l = _lattice(); s = _sget(l).reshape(_grid(l)); o = s.copy() if extend else np.zeros_like(s)
    for a in ({axis} if isinstance(axis, str) else axis): o |= np.flip(s, 2 - 'XYZ'.index(a))
    X.mesh_assign(l, 'v.select', o.ravel())
@op('lattice.select_random')
def _(ratio=0.5, seed=0, action='SELECT'): l = _lattice(); s = _sget(l); s[np.random.RandomState(seed).rand(len(s)) < ratio] = action == 'SELECT'; X.mesh_assign(l, 'v.select', s)
@op('lattice.select_ungrouped')
def _(extend=False): l = _lattice(); s = _sget(l) if extend else np.zeros(len(l.points), bool); s |= np.array([not p.groups for p in l.points]); X.mesh_assign(l, 'v.select', s)
@op('lattice.make_regular')
def _():
    o = _active()
    if o is None or o.type != 'LATTICE': raise RuntimeError('Operator bpy.ops.lattice.make_regular.poll() failed, context is incorrect')
    for o in ([o] if S.mode == 'EDIT' else _sel()):
        if o.type == 'LATTICE': X.lattice_regular(o.data)
@op('lattice.flip')
def _(axis='U'):
    l = _lattice(); k = 'UVW'.index(axis); p = X.mesh_array(l, 'v.co').reshape(*_grid(l), 3); q = np.flip(p, 2 - k).copy(); q[..., k] *= -1; X.mesh_assign(l, 'v.co', q.ravel())


# ---- metaballs ----
def _balls():
    o = _active()
    if o is None or o.type != 'META' or S.mode != 'EDIT': raise RuntimeError('Operator bpy.ops.mball.poll() failed, context is incorrect')
    return o.data
@op('mball.select_all')
def _(action='TOGGLE'):
    e = list(_balls().elements); any_ = any(x.select for x in e)
    for x in e: x.select = not x.select if action == 'INVERT' else action == 'SELECT' or action == 'TOGGLE' and not any_
@op('mball.delete_metaelems')
def _(confirm=True): b = _balls(); [b.elements.remove(e) for e in [e for e in b.elements if e.select]]
@op('mball.duplicate_metaelems')
def _(mode='TRANSLATION'):
    b = _balls()
    for e in [e for e in b.elements if e.select]:
        n = b.elements.new(e.type); e.select = False; n.select = True
        for k in ('co', 'rotation', 'radius', 'size_x', 'size_y', 'size_z', 'stiffness', 'use_negative', 'hide'): setattr(n, k, getattr(e, k))
@op('mball.duplicate_move')
def _(MBALL_OT_duplicate_metaelems=None, TRANSFORM_OT_translate=None):
    _impl['mball.duplicate_metaelems']()
    for e in _balls().elements:
        if e.select: e.co = Vector(e.co) + Vector((TRANSFORM_OT_translate or {}).get('value', (0, 0, 0)))
@op('mball.hide_metaelems')
def _(unselected=False):
    for e in _balls().elements:
        if e.select != unselected: e.hide = True; e.select = False
@op('mball.reveal_metaelems')
def _(select=True):
    for e in _balls().elements:
        if e.hide: e.hide = False; e.select = select
@op('mball.select_random_metaelems')
def _(ratio=0.5, seed=0, action='SELECT'):
    r = np.random.RandomState(seed)
    for e in _balls().elements:
        if r.rand() < ratio: e.select = action == 'SELECT'
@op('mball.select_similar')
def _(type='TYPE', threshold=0.1):
    b = _balls(); s = [e for e in b.elements if e.select]; q = lambda e: e.rotation @ Vector((1, 0, 0))
    f = {'TYPE': lambda a, c: a.type == c.type, 'RADIUS': lambda a, c: abs(a.radius - c.radius) <= threshold * max(a.radius, c.radius), 'STIFFNESS': lambda a, c: abs(a.stiffness - c.stiffness) <= threshold * max(a.stiffness, c.stiffness, 1e-9), 'ROTATION': lambda a, c: q(a).angle(q(c)) / 3.141592653589793 <= threshold}[type]
    for e in b.elements: e.select = e.select or any(f(e, x) for x in s)


# ---- point clouds ----
def _cloud():
    o = _active()
    if o is None or o.type != 'POINTCLOUD' or S.mode != 'EDIT': raise RuntimeError('Operator bpy.ops.pointcloud.poll() failed, context is incorrect')
    return o
@op('pointcloud.select_all')
def _(action='TOGGLE'): l = _cloud().data; s = _sget(l); X.mesh_assign(l, 'v.select', ~s if action == 'INVERT' else np.full(len(s), action == 'SELECT' or action == 'TOGGLE' and not s.any()))
@op('pointcloud.select_random')
def _(seed=0, probability=0.5): l = _cloud().data; X.mesh_assign(l, 'v.select', _sget(l) & (np.random.RandomState(seed).rand(len(l.points)) < probability))
@op('pointcloud.delete')
def _(): l = _cloud().data; X.points_keep(l, ~_sget(l), False)
@op('pointcloud.duplicate')
def _(): l = _cloud().data; X.points_keep(l, _sget(l), True)
@op('pointcloud.duplicate_move')
def _(POINTCLOUD_OT_duplicate=None, TRANSFORM_OT_translate=None):
    l = _cloud().data; X.points_keep(l, _sget(l), True); s = _sget(l); c = X.mesh_array(l, 'v.co').reshape(-1, 3).copy(); c[s] += np.array((TRANSFORM_OT_translate or {}).get('value', (0, 0, 0)), 'f4'); X.mesh_assign(l, 'v.co', c.ravel())
@op('pointcloud.separate')
def _():
    o = _cloud(); l = o.data; s = _sget(l)
    if not s.any(): return NO
    n = o.copy(); n.data = l.copy(); X.points_keep(n.data, s, False); X.points_keep(l, ~s, False); [c.objects.link(n) for c in o.users_collection]; S.selected[n._h] = True


# ---- conversion ----
_convert = _impl['object.convert']
@op('object.convert', 'OBJECT')
def _(target='MESH', keep_original=False, **k):
    l = _sel(); dg = _ctx().evaluated_depsgraph_get(); rest = []; gone = []
    for o in l:
        if target == 'POINTCLOUD' and o.type == 'MESH':
            m = _data().meshes.new_from_object(o.evaluated_get(dg)); d = _data().pointclouds.new(o.data.name); X.points_from_mesh(d, m); _data().meshes.remove(m)
        elif target == 'MESH' and o.type == 'POINTCLOUD': d = _data().meshes.new(o.data.name); X.points_to_mesh(d, o.data)
        elif target == 'MESH' and o.type == 'META':
            # The surface belongs to the first of the family; the others go.
            m = _data().meshes.new_from_object(o.evaluated_get(dg)); base = o.name.rstrip('0123456789').rstrip('.') if '.' in o.name else o.name
            if not len(m.vertices) and any(x is not o and x.type == 'META' and (x.name == base or x.name.startswith(base + '.')) for x in S.scene().objects): _data().meshes.remove(m); keep_original or gone.append(o); continue
            m.name = 'Mesh'; n = _data().objects.new(o.name, m); n.matrix_world = o.matrix_world; [c.objects.link(n) for c in o.users_collection]; S.selected.pop(o._h, None); S.selected[n._h] = True
            if S.active == o._h: S.active = n._h
            if not keep_original: gone.append(o)
            continue
        elif target == 'MESH' and o.type in ('LATTICE', 'VOLUME', 'EMPTY', 'ARMATURE', 'CAMERA', 'LIGHT'): continue
        else: rest.append(o); continue
        n = o.copy() if keep_original else o; n._set('data', d); n.modifiers.clear()
        if keep_original: [c.objects.link(n) for c in o.users_collection]; S.selected.pop(o._h, None); S.selected[n._h] = True
    for o in gone: _drop(o)
    if rest:
        keep = dict(S.selected); S.selected.clear(); S.selected.update({o._h: True for o in rest})
        try: _convert(target=target, keep_original=keep_original, **k)
        finally: now = dict(S.selected); S.selected.clear(); S.selected.update({**{h: v for h, v in keep.items() if h not in {o._h for o in rest}}, **now})
