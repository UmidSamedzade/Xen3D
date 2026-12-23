from .base import *


def _edited(): from .mesh import _edited as f; return f()


# ---- modes and selection ----
def _leave():
    o = _active(); b = sys.modules.get('bmesh')
    if b and b._edit and S.mode == 'EDIT' and o is not None and o.type == 'MESH':
        for x in _edited(): b._leave(x.data)
    if S.mode == 'EDIT' and o is not None and o.type == 'ARMATURE':
        X.bones_finish(o.data); X.bones_in_order(o.data); names = {n for n, _ in X.bone_names(o.data)}; o.data.__dict__.pop('_edit', None); s = S.bones_selected.get(o.data._h, {})
        for n in list(s): n in names or s.pop(n)
        S.touch()
@op('object.mode_set', 'ACTIVE')
def _(mode='OBJECT', toggle=False):
    o = _active(); ok = {'MESH': ('OBJECT', 'EDIT', 'SCULPT', 'VERTEX_PAINT', 'WEIGHT_PAINT', 'TEXTURE_PAINT'), 'ARMATURE': ('OBJECT', 'EDIT', 'POSE'), 'CURVE': ('OBJECT', 'EDIT'), 'SURFACE': ('OBJECT', 'EDIT'), 'FONT': ('OBJECT', 'EDIT'), 'CURVES': ('OBJECT', 'EDIT', 'SCULPT_CURVES'), 'LATTICE': ('OBJECT', 'EDIT', 'WEIGHT_PAINT'), 'META': ('OBJECT', 'EDIT'), 'POINTCLOUD': ('OBJECT', 'EDIT')}.get(o.type, ('OBJECT',))
    if mode not in ok: raise TypeError(f'Converting py args to operator properties: enum "{mode}" not found in {ok}')
    if toggle and S.mode == mode: mode = 'OBJECT'
    if mode == S.mode: return DONE
    _leave(); S.mode = mode; S.selected[o._h] = True
    if mode == 'EDIT' and o.type == 'ARMATURE': S.__dict__.setdefault('edit_collections', {})[o.data._h] = {c.name: [b.name for b in c._members()] for c in o.data.collections_all}
@op('object.editmode_toggle', 'ACTIVE')
def _(): return _impl['object.mode_set'](mode='OBJECT' if S.mode == 'EDIT' else 'EDIT')
@op('object.posemode_toggle', 'ACTIVE')
def _(): return _impl['object.mode_set'](mode='OBJECT' if S.mode == 'POSE' else 'POSE')
def _pick(action, now, total): return {'SELECT': set(total), 'DESELECT': set(), 'INVERT': set(total) - set(now), 'TOGGLE': set() if now else set(total)}[action]
@op('object.select_all', 'OBJECT')
def _(action='TOGGLE'):
    v = [o._h for o in S.scene().objects if o.visible_get() and not o.hide_select]; new = _pick(action, [h for h in v if h in S.selected], v); S.selected.clear(); S.selected.update((h, True) for h in v if h in new)
@op('object.select_by_type', 'OBJECT')
def _(type='MESH', extend=False):
    if not extend: S.selected.clear()
    S.selected.update((o._h, True) for o in S.scene().objects if o.type == type)
@op('object.select_pattern', 'OBJECT')
def _(pattern='*', case_sensitive=False, extend=True):
    import fnmatch
    if not extend: S.selected.clear()
    S.selected.update((o._h, True) for o in S.scene().objects if (fnmatch.fnmatchcase if case_sensitive else lambda a, b: fnmatch.fnmatchcase(a.lower(), b.lower()))(o.name, pattern))
@op('object.hide_view_clear')
def _(select=True): [select and S.selected.setdefault(h, True) for h in S.hidden]; S.hidden.clear()
@op('object.hide_view_set')
def _(unselected=False): s = {o._h for o in _sel()}; S.hidden.update(h for h in S.doc.scene_objects() if (h in s) != unselected); [S.selected.pop(h, None) for h in S.hidden]


# ---- objects ----
@op('object.delete', 'OBJECT')
def _(use_global=False, confirm=True): s = _sel(); [_drop(o) for o in s]; S.touch(); return DONE if s else NO
@op('object.add')
@op('object.empty_add')
def _(type='PLAIN_AXES', radius=1.0, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), align='WORLD', **k): o = _new_object('Empty', None, location, rotation, scale); o.empty_display_type = type if type != 'EMPTY' else 'PLAIN_AXES'; o.empty_display_size = radius
@op('object.light_add')
def _(type='POINT', radius=1.0, **k):
    l = _data().lights.new(type.title(), type); o = _new_object(type.title(), l, **k)
    if type == 'AREA': l.size = radius
    elif type != 'SUN': l.shadow_soft_size = radius
@op('object.camera_add')
def _(enter_editmode=False, **k): _new_object('Camera', _data().cameras.new('Camera'), **k)
@op('object.armature_add')
def _(radius=1.0, enter_editmode=False, **k):
    a = _data().armatures.new('Armature'); o = _new_object('Armature', a, **k); X.bone_new(a, 'Bone'); X.Struct(S.doc, a._h, ('bone', 'Bone'))._set('tail', [0.0, 0.0, radius])
    if enter_editmode: S.mode = 'EDIT'
@op('object.text_add')
def _(radius=1.0, enter_editmode=False, **k): c = _data().curves.new('Text', 'FONT'); c.size = radius; c.body = 'Text'; _new_object('Text', c, **k)
@op('object.duplicate', 'OBJECT')
def _(linked=False, mode=''):
    from .._scene import active_collection
    old = _sel(); act = _active(); made = {}
    for o in old:
        n = o.copy(); made[o] = n; d = o._get('data')
        if d is not None and not linked and not (o.type in ('LIGHT', 'CAMERA') and False): n._set('data', o.data.copy())
        for c in o.users_collection or (active_collection(),): c.objects.link(n)
    for o, n in made.items():
        if o.parent in made: n.parent = made[o.parent]; n.matrix_parent_inverse = o.matrix_parent_inverse
        for m in n.modifiers:
            t = m._get('object')
            if t and wrap(S.doc, t.h) in made: m._set('object', made[wrap(S.doc, t.h)])
    S.selected.clear(); S.selected.update((n._h, True) for n in made.values())
    if act in made: S.active = made[act]._h
    S.touch(); return DONE if made else NO
@op('object.duplicate_move', 'OBJECT')
def _(**k):
    r = _impl['object.duplicate'](**(k.get('OBJECT_OT_duplicate') or {}))
    for o in _sel(): o.location += Vector((k.get('TRANSFORM_OT_translate') or {}).get('value', (0, 0, 0)))
    S.touch(); return r
def _shift(o, m):
    """Moves the points of the object's data by `m`."""
    d = o.data
    if d is None: return
    if o.type == 'ARMATURE': d.transform(m)
    elif hasattr(d, 'transform'): d.transform(m)
@op('object.transform_apply', 'OBJECT')
def _(location=True, rotation=True, scale=True, properties=True, isolate_users=False, corrective_flip_normals=True):
    done = False
    for o in _sel():
        d = o.data
        if d is not None and o.type not in ('MESH', 'ARMATURE', 'CURVE', 'SURFACE', 'FONT', 'CURVES', 'LATTICE', 'META'):
            if location or rotation and o.type != 'EMPTY': raise RuntimeError(f"Error: Objects have no data to transform" if d is None else f"Error: Can't apply to a {o.type.lower()} object '{o.name}'")
            continue
        if d is None: raise RuntimeError('Error: Objects have no data to transform')
        if d.users > 1:
            if not isolate_users: raise RuntimeError(f"Error: Cannot apply to a multi user: Object \"{o.name}\", {type(d).__name__} \"{d.name}\", aborting")
            o.data = d = d.copy()
        l, r, s = o.matrix_basis.decompose(); s = Vector(s); R, SC = r.to_matrix().to_4x4(), Matrix.Diagonal((*o.scale, 1.0)); R = o.matrix_basis.to_3x3() @ SC.to_3x3().inverted_safe(); R = R.to_4x4(); T = Matrix.Translation(o.location)
        m = (T if location else Matrix()) @ (R if rotation else Matrix()) @ (SC if scale else Matrix())
        if not rotation and scale: m = (T if location else Matrix()) @ SC
        kids = [(c, o.matrix_world @ c.matrix_parent_inverse) for c in o.children if False]; _shift(o, m)
        if o.type == 'MESH' and corrective_flip_normals and m.to_3x3().determinant() < 0: X.mesh_flip(d)
        rest = (Matrix() if location else T) @ (Matrix() if rotation else R) @ (Matrix() if scale else SC)
        # Children keep their place: what left the parent's matrix goes into their inverse.
        gone = rest.inverted_safe() @ o.matrix_basis
        for c in o.children:
            if c.parent_type == 'OBJECT': c.matrix_parent_inverse = gone @ c.matrix_parent_inverse
        if location: o.location = (0, 0, 0)
        if rotation:
            o.rotation_euler = (0, 0, 0); o.rotation_quaternion = (1, 0, 0, 0); o.rotation_axis_angle = (0, 0, 1, 0)
        if scale: o.scale = (1, 1, 1)
        done = True
    S.touch(); return DONE if done else NO
@op('object.parent_set', 'OBJECT')
def _(type='OBJECT', xmirror=False, keep_transform=False):
    p = _active()
    if p is None: raise RuntimeError('Error: Operation requires an active object')
    if type == 'PATH_CONST' or type == 'CURVE':
        if p.type != 'CURVE': raise RuntimeError('Error: the active object must be a curve')
        for o in _sel():
            if o == p: continue
            if type == 'PATH_CONST':
                o.location -= p.location; o.constraints.new('FOLLOW_PATH').target = p; p.data.use_path = True
            else:
                w = o.matrix_world.copy(); o.parent = p; o.matrix_parent_inverse = p.matrix_world.inverted_safe()
                if keep_transform: o.matrix_world = w
                o.modifiers.new('CurveDeform', 'CURVE').object = p
        S.touch(); return
    if type not in ('OBJECT', 'ARMATURE', 'ARMATURE_NAME', 'ARMATURE_AUTO', 'ARMATURE_ENVELOPE', 'BONE', 'BONE_RELATIVE', 'VERTEX', 'VERTEX_TRI', 'LATTICE'): raise RuntimeError(f'not supported by Xen3D: object.parent_set type {type}')
    if type.startswith('VERTEX'):
        if p.type != 'MESH': raise RuntimeError(f'not supported by Xen3D: vertex parents on {p.type.lower()} objects')
        e = p.evaluated_get(_ctx().evaluated_depsgraph_get()).data; co = X.mesh_array(e, 'v.co').reshape(-1, 3)
        if len(co) < (3 if type == 'VERTEX_TRI' else 1): raise RuntimeError('Error: the parent does not have enough vertices')
        m = np.array(p.matrix_world, 'f8'); at = co @ m[:3, :3].T + m[:3, 3]
    if type.startswith('ARMATURE') and p.type != 'ARMATURE': raise RuntimeError('Error: the active object must be an armature')
    if type == 'LATTICE' and p.type != 'LATTICE': raise RuntimeError('Error: the active object must be a lattice')
    for o in _sel():
        if o == p: continue
        w = o.matrix_world.copy(); o.parent = p; o.parent_type = 'OBJECT'
        if type.startswith('VERTEX'):
            near = np.argsort(((at - np.array(o.matrix_world.to_translation())) ** 2).sum(1), kind='stable')
            o.parent_type = 'VERTEX' if type == 'VERTEX' else 'VERTEX_3'; o.parent_vertices = [int(near[0]), 0, 0] if type == 'VERTEX' else [int(x) for x in near[:3]]
            o.matrix_parent_inverse = Matrix(); S.touch(); o.matrix_parent_inverse = (o.matrix_world @ o.matrix_basis.inverted_safe()).inverted_safe()
        elif type == 'BONE_RELATIVE':
            b = p.data.bones.active
            if b is None: raise RuntimeError('Error: No active bone')
            b.use_relative_parent = True; o.parent_type = 'BONE'; o.parent_bone = b.name; o.matrix_parent_inverse = p.matrix_world.inverted_safe()
        elif type == 'BONE':
            b = p.data.bones.active
            if b is None: raise RuntimeError('Error: No active bone')
            o.parent_type = 'BONE'; o.parent_bone = b.name; pb = p.pose.bones[b.name]; o.matrix_parent_inverse = (p.matrix_world @ pb.matrix @ Matrix.Translation((0, b.length, 0))).inverted_safe()
        else: o.matrix_parent_inverse = p.matrix_world.inverted_safe()
        if keep_transform: o.matrix_world = w
        if type == 'LATTICE' and o.type in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'LATTICE') and not any(m.type == 'LATTICE' and m.object == p for m in o.modifiers): o.modifiers.new('Lattice', 'LATTICE').object = p
        if type.startswith('ARMATURE') and o.type == 'MESH':
            if not any(m.type == 'ARMATURE' and m.object == p for m in o.modifiers): o.modifiers.new(p.name, 'ARMATURE').object = p
            if type != 'ARMATURE':
                for b in p.data.bones: b.use_deform and b.name not in o.vertex_groups and o.vertex_groups.new(name=b.name)
            if type == 'ARMATURE_AUTO': X.automatic_weights(S.doc, o._h, p._h)
    S.touch()
@op('object.parent_clear', 'OBJECT')
def _(type='CLEAR'):
    for o in _sel():
        w = o.matrix_world.copy()
        if type == 'CLEAR_INVERSE': o.matrix_parent_inverse = Matrix(); continue
        o.parent = None; o.matrix_parent_inverse = Matrix()
        if type == 'CLEAR_KEEP_TRANSFORM': o.matrix_world = w
    S.touch()
def _spots(o, handles=False):
    """The points of an object's data; with the handles of Bezier curves too."""
    d = o.data; k = o.type
    if k == 'MESH': return X.mesh_array(d, 'v.co').reshape(-1, 3)
    if k == 'LATTICE': p = [q.co_deform for q in d.points]
    elif k == 'META': p = [e.co for e in d.elements]
    elif k in ('CURVE', 'SURFACE'): p = [c for s in d.splines for c in ((c for q in s.bezier_points for c in ((q.co, q.handle_left, q.handle_right) if handles else (q.co,))) if s.type == 'BEZIER' else (q.co[:3] for q in s.points))]
    else: raise RuntimeError(f'not supported by Xen3D: object.origin_set on a {k.lower()} object')
    return np.array([tuple(c) for c in p], 'f8').reshape(-1, 3)
@op('object.origin_set', 'OBJECT')
def _(type='GEOMETRY_ORIGIN', center='MEDIAN'):
    for o in _sel():
        co = _spots(o)
        if not len(co): continue
        if type == 'ORIGIN_CURSOR': c = o.matrix_world.inverted_safe() @ S.scene().cursor.location
        elif o.type == 'MESH' and type in ('ORIGIN_CENTER_OF_MASS', 'ORIGIN_CENTER_OF_VOLUME'): c = Vector(X.mesh_center(o.data, type.endswith('VOLUME')))
        else: c = Vector((co.min(0) + co.max(0)) / 2 if center == 'BOUNDS' or o.type == 'META' else (co if o.type == 'MESH' else _spots(o, True)).mean(0, dtype='f8'))
        o.data.transform(Matrix.Translation(-c))
        if type != 'GEOMETRY_ORIGIN':
            o.location = o.matrix_basis @ c
            for k in o.children: k.matrix_parent_inverse = Matrix.Translation(-c) @ k.matrix_parent_inverse
    S.touch()
@op('object.join', 'ACTIVE')
def _():
    a = _active(); rest = [o for o in _sel() if o != a and o.type == a.type]
    if a.type == 'CURVE':
        from .curves import join
        if a not in _sel(): raise RuntimeError('Error: Active object is not a selected curve')
        join(a, rest); [_drop(o) for o in rest]; S.touch(); return
    if a.type != 'MESH': raise RuntimeError(f'not supported by Xen3D: joining {a.type.lower()} objects')
    if a not in _sel(): raise RuntimeError('Error: Active object is not a selected mesh')
    m = a.data; inv = a.matrix_world.inverted_safe(); slots = list(X.material_slots(m)); groups = X.group_names(m); full = X.MeshData._of(m)
    if not slots and rest: slots = [None] if any(len(o.material_slots) for o in rest) else slots
    for o in rest:
        p = X.MeshData._of(o.data); x = inv @ o.matrix_world; X.mesh_transform(p, x)
        if x.to_3x3().determinant() < 0: X.mesh_flip(p)
        X.material_slots(p, [s.material._h if s.material else None for s in o.material_slots]); full._append(p)
    X.mesh_replace(m, full)
    for o in rest: _drop(o)  # their meshes stay behind without users, as in Blender
    S.touch()
@op('object.join_shapes', 'ACTIVE')
def _():
    a = _active(); n = len(a.data.vertices); done = False
    for o in _sel():
        if o == a or o.type != 'MESH' or len(o.data.vertices) != n: continue
        if a.data.shape_keys is None: a.shape_key_add(name='Basis', from_mix=False)
        k = a.shape_key_add(name=o.name, from_mix=False); X.mesh_assign(a.data, 'k.' + k.name, X.mesh_array(o.data, 'v.co')); done = True
    return DONE if done else NO
@op('object.convert', 'OBJECT')
def _(target='MESH', keep_original=False, **k):
    if target != 'MESH': raise RuntimeError(f'not supported by Xen3D: object.convert to {target}')
    for o in _sel():
        if o.type not in ('MESH', 'CURVE', 'SURFACE', 'FONT'): continue
        m = _data().meshes.new_from_object(o.evaluated_get(_ctx().evaluated_depsgraph_get())); n = o.copy() if keep_original else o; n._set('data', m); n.modifiers.clear()
        if keep_original: [c.objects.link(n) for c in o.users_collection]
    S.touch()
def _by_angle(o): return next((m for m in o.modifiers if m.type == 'NODES' and m.node_group is not None and m.node_group.name.startswith('Smooth by Angle')), None)
def _shade(f, keep=False):
    s = [o for o in _sel() if o.type == 'MESH'] or [o for o in [_active()] if o and o.type == 'MESH']
    for o in s:
        f(o.data); m = _by_angle(o)
        if m is not None and not keep: o.modifiers.remove(m)
    S.touch(); return DONE if s else NO
@op('object.shade_smooth')
def _(keep_sharp_edges=True): return _shade(lambda m: (X.mesh_shade(m, True), keep_sharp_edges or X.mesh_remove_attribute(m, 'sharp_edge')))
@op('object.shade_flat')
def _(keep_sharp_edges=True): return _shade(lambda m: X.mesh_shade(m, False))
@op('object.shade_smooth_by_angle')
def _(angle=0.5235987901687622, keep_sharp_edges=True): return _shade(lambda m: X.shade_smooth_by_angle(m, angle, keep_sharp_edges))
@op('object.shade_auto_smooth')
def _(use_auto_smooth=True, angle=0.5235987901687622):
    "As Blender: smooth faces, and a modifier that stays last and finds the hard edges of the finished shape."
    r = _shade(lambda m: X.mesh_shade(m, use_auto_smooth), keep=use_auto_smooth)
    if use_auto_smooth:
        for o in [o for o in _sel() if o.type == 'MESH'] or [o for o in [_active()] if o and o.type == 'MESH']:
            m = _by_angle(o)
            if m is None:
                m = o.modifiers.new('Smooth by Angle', 'NODES'); g = _data().node_groups.get('Smooth by Angle') or _data().node_groups.new('Smooth by Angle', 'GeometryNodeTree'); m.node_group = g; m['Socket_1'] = False; m.use_pin_to_last = True
            m['Input_1'] = angle
    S.touch(); return r
