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
            keep = src.matrix_parent_inverse.copy() if up is top and src.parent == top else Matrix(); n.matrix_parent_inverse = keep; n.matrix_basis = (pm @ keep).inverted_safe() @ m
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


# ---- multires ----
def _multires(name, need=0):
    o = _active(); m = o.modifiers.get(name) if o is not None and o.type == 'MESH' else None
    if m is None or m.type != 'MULTIRES': return None, None
    return o, m
def _mr(o, m, what, arg=0, src=None):
    X.multires(S.doc, o._h, m.name, what, int(arg), src._h if src is not None else None); S.touch(); return DONE
@op('object.multires_subdivide', 'ACTIVE')
def _(modifier='', mode='CATMULL_CLARK'):
    o, m = _multires(modifier); return NO if m is None else _mr(o, m, 'subdivide', ('CATMULL_CLARK', 'SIMPLE', 'LINEAR').index(mode))
@op('object.multires_reshape', 'ACTIVE')
def _(modifier=''):
    o, m = _multires(modifier)
    if m is None: return NO
    s = next((x for x in _sel() if x != o and x.type == 'MESH'), None)
    if s is None: raise RuntimeError('Error: Second selected mesh object required to copy shape from')
    if m.total_levels == 0: raise RuntimeError('Error: Objects do not have the same number of vertices')
    try: return _mr(o, m, 'reshape', 0, s)
    except X.Error as e:
        if 'vertices given' in str(e): raise RuntimeError('Error: Objects do not have the same number of vertices') from None
        raise
@op('object.multires_base_apply', 'ACTIVE')
def _(modifier='', apply_heuristic=True): o, m = _multires(modifier); return NO if m is None else _mr(o, m, 'base_apply', apply_heuristic)
@op('object.multires_higher_levels_delete', 'ACTIVE')
def _(modifier=''): o, m = _multires(modifier); return NO if m is None else _mr(o, m, 'delete_higher', m.sculpt_levels if S.mode == 'SCULPT' else m.levels)
def _un(modifier, every):
    o, m = _multires(modifier)
    if m is None: return NO
    try: return _mr(o, m, 'unsubdivide', every)
    except X.Error as e:
        if 'not one that was subdivided' in str(e): raise RuntimeError('Error: No valid subdivisions found to rebuild lower levels' if every else 'Error: No valid subdivisions found to rebuild a lower level') from None
        raise
@op('object.multires_unsubdivide', 'ACTIVE')
def _(modifier=''): return _un(modifier, False)
@op('object.multires_rebuild_subdiv', 'ACTIVE')
def _(modifier=''): return _un(modifier, True)


# ---- surfaces ----
_R = 2 ** -.5
_SIDE = [(0, -1, 1), (-1, -1, _R), (-1, 0, 1), (-1, 1, _R), (0, 1, 1), (1, 1, _R), (1, 0, 1), (1, -1, _R)]  # a circle as a square of weighted points
def _surf(kind):
    """Points of a primitive of radius 1 as rows, and what its two directions are like."""
    round_ = dict(order=3, cyclic=True, use_endpoint=True, use_bezier=True)
    if kind == 'curve': return [[(-1.5, 0, 0, 1), (-1, 1, 0, 1), (1, 1, 0, 1), (1.5, 0, 0, 1)]], dict(order=4), {}
    if kind == 'circle': return [[(x, y, 0, w) for x, y, w in _SIDE]], round_, {}
    if kind == 'surface': return [[(1.5 * (2 * i / 3 - 1), 1.5 * (2 * j / 3 - 1), float(i in (1, 2) and j in (1, 2)), 1) for j in range(4)] for i in range(4)], dict(order=4), dict(order=4)
    if kind == 'cylinder': return [[(x, y, z, w) for x, y, w in _SIDE] for z in (-1, 1)], round_, dict(order=2)
    if kind == 'sphere': half = [(0, -1, 1), (1, -1, _R), (1, 0, 1), (1, 1, _R), (0, 1, 1)]; return [[(-r * c, -r * s if r else 0., z, w * v) for r, z, w in half] for s, c, v in ((0, 1, 1), (1, 1, _R), (1, 0, 1), (1, -1, _R), (0, -1, 1), (-1, -1, _R), (-1, 0, 1), (-1, 1, _R))], dict(round_, cyclic=False), round_
    tube = [(.75, -.25, 1), (1, -.25, _R), (1, 0, 1), (1, .25, _R), (.75, .25, 1), (.5, .25, _R), (.5, 0, 1), (.5, -.25, _R)]
    return [[(-r * c, -r * s, z, w * v) for r, z, w in tube] for s, c, v in ((0, 1, 1), (1, 1, _R), (1, 0, 1), (1, -1, _R), (0, -1, 1), (-1, -1, _R), (-1, 0, 1), (-1, 1, _R))], round_, round_
def _surface(kind, name):
    def f(radius=1.0, enter_editmode=False, align='WORLD', location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1)):
        rows, u, v = _surf(kind); o = _active(); own = o is not None and o.type == 'SURFACE' and S.mode == 'EDIT'; to = None
        if own: to = o.matrix_world.inverted_safe() @ Matrix.LocRotScale(location, Euler(rotation), None); c = o.data
        else: c = _data().curves.new(name, 'SURFACE'); c.dimensions = '3D'
        s = c.splines.new('NURBS'); n = len(rows[0]); s.points.add(n * len(rows) - 1); s._set('.rows', len(rows)); p = [(radius * x, radius * y, radius * z, w) for r in rows for x, y, z, w in r]
        if to: p = [(*(to @ Vector(q[:3])), q[3]) for q in p]
        s.points.foreach_set('co', [x for q in p for x in q])
        for k, side in (('u', u), ('v', v)):
            if k == 'v' and len(rows) == 1: s._set('order_v', 0); continue
            for a, x in side.items(): setattr(s, f'use_{a}_{k}' if a == 'cyclic' else f'{a}_{k}', x)
        if not own:
            _new_object(name, c, location=location, rotation=rotation)
            if enter_editmode: S.mode = 'EDIT'
        S.touch(); return DONE
    _impl[f'surface.primitive_nurbs_surface_{kind}_add'] = f; f._mode = None
for k, n in dict(curve='SurfCurve', circle='SurfCircle', surface='SurfPatch', cylinder='SurfCylinder', sphere='SurfSphere', torus='SurfTorus').items(): _surface(k, n)


# ---- skin ----
def _skin():
    o = _active()
    if o is None or o.type != 'MESH' or not len(o.data.skin_vertices): raise RuntimeError('Operator bpy.ops.object.skin_*.poll() failed, context is incorrect')
    return o, o.data, X.mesh_array(o.data, 'v.select').astype(bool), X.mesh_array(o.data, 'e.vertices').reshape(-1, 2)
def _parts(n, e):
    """For each vertex the lowest vertex that edges lead to."""
    p = list(range(n))
    def top(i):
        while p[i] != i: p[i] = p[p[i]]; i = p[i]
        return i
    for a, b in e.tolist():
        a, b = top(a), top(b)
        if a != b: p[max(a, b)] = min(a, b)
    return np.array([top(i) for i in range(n)])
@op('object.skin_root_mark')
def _():
    o, m, sel, e = _skin(); part = _parts(len(sel), e); root = X.mesh_array(m, 'a..skin_root').astype(bool); seen = set()
    for v in np.flatnonzero(sel).tolist():
        if part[v] not in seen: seen.add(part[v]); root[part == part[v]] = False; root[v] = True
    X.mesh_assign(m, 'a..skin_root', root); S.touch()
@op('object.skin_loose_mark_clear')
def _(action='MARK'):
    o, m, sel, _e = _skin(); a = X.mesh_array(m, 'a..skin_loose').astype(bool); a[sel] = action == 'MARK'; X.mesh_assign(m, 'a..skin_loose', a); S.touch()
@op('object.skin_radii_equalize')
def _():
    o, m, sel, _e = _skin(); a = X.mesh_array(m, 'a..skin_radius').reshape(-1, 2).copy(); a[sel] = a[sel].mean(1, keepdims=True); X.mesh_assign(m, 'a..skin_radius', a.reshape(-1)); S.touch()
@op('mesh.customdata_skin_add')
def _():
    from .._blocks import skin_ensure
    m = _active().data
    if len(m.skin_vertices): return NO
    skin_ensure(m); S.touch()
@op('mesh.customdata_skin_clear')
def _():
    m = _active().data
    if not len(m.skin_vertices): return NO
    for k in ('.skin_radius', '.skin_root', '.skin_loose'): X.mesh_remove_attribute(m, k)
    S.touch()
@op('object.skin_armature_create', 'ACTIVE')
def _(modifier=''):
    """An armature with a bone for each edge, from the root outwards."""
    o = _active(); m = o.data; me = o.modifiers.get(modifier)
    if me is None or me.type != 'SKIN': return NO
    e = X.mesh_array(m, 'e.vertices').reshape(-1, 2).tolist(); near = {}
    for i, (a, b) in enumerate(e): near.setdefault(a, []).append(b); near.setdefault(b, []).append(a)
    roots = [i for i, r in enumerate(X.mesh_array(m, 'a..skin_root').tolist()) if r]
    part = _parts(len(m.vertices), np.array(e, 'i4').reshape(-1, 2)); have = {part[r] for r in roots}; roots += [i for i in range(len(part)) if part[i] == i and i in near and i not in have]
    co = [v.co.copy() for v in m.vertices]; arm = _data().armatures.new('Armature'); a = _new_object('Armature', arm); a.matrix_world = o.matrix_world.copy(); arm.display_type = 'STICK'; a.show_in_front = True; S.mode = 'EDIT'; n = 0; seen = set()
    for r in roots:
        left = [(r, None)]; seen.add(r)
        while left:
            v, up = left.pop()
            for w in near.get(v, ()):
                if w in seen: continue
                seen.add(w); b = arm.edit_bones.new(f'Bone.{n:02d}'); n += 1; b.head, b.tail = co[v], co[w]; b.use_connect = up is not None; b.parent = up; g = o.vertex_groups.new(name=b.name); g.add([v, w], 1.0, 'REPLACE'); left.append((w, b))
    S.mode = 'OBJECT'; k = o.modifiers.new('Armature', 'ARMATURE'); k.object = a; o.modifiers.move(len(o.modifiers) - 1, o.modifiers.find(modifier) + 1); S.touch()


@op('object.vertex_parent_set', 'ACTIVE')
def _():
    p = _active()
    if p.type != 'MESH' or S.mode != 'EDIT': raise RuntimeError('Operator bpy.ops.object.vertex_parent_set.poll() failed, context is incorrect')
    v = np.flatnonzero(X.mesh_array(p.data, 'v.select')).tolist()
    if len(v) not in (1, 3): raise RuntimeError('Error: Select either 1 or 3 vertices to parent to')
    for o in _sel():
        if o == p: continue
        o.parent = p; o.parent_type = 'VERTEX' if len(v) == 1 else 'VERTEX_3'; o.parent_vertices = (v + [0, 0])[:3]; o.matrix_parent_inverse = Matrix(); S.touch()
        o.matrix_parent_inverse = (o.matrix_world @ o.matrix_basis.inverted_safe()).inverted_safe()
    S.touch()
