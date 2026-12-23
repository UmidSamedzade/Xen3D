"""object.*: constraints, clearing transforms, single users and links, material slots, vertex groups, shape keys, modifiers."""
import re
from .base import *


def _on(m): return [o for o in _sel() if o.type == m]
def _done(x): return DONE if x else NO


# ---- constraints ----
@op('object.constraint_add', 'ACTIVE')
def _(type=''): _active().constraints.new(type); S.touch()
@op('object.constraint_add_with_targets', 'ACTIVE')
def _(type=''):
    """The target is the other selected object, or a new empty where the active one is."""
    o = _active(); other = next((x for x in _sel() if x != o), None); c = o.constraints.new(type)
    if other is None:
        from .._scene import active_collection
        other = _data().objects.new('Empty', None); active_collection().objects.link(other); other.location = o.matrix_world.to_translation()
    if hasattr(c.__class__, "target"): c.target = other
    S.touch()
@op('object.constraints_clear', 'ACTIVE')
def _():
    for o in _sel() or [_active()]: o.constraints.clear()
    S.touch()
@op('object.constraints_copy', 'ACTIVE')
def _():
    a = _active()
    for o in _sel():
        if o == a: continue
        o.constraints.clear()
        for c in a.constraints: X.constraint_clone(a, c.name, o)
    S.touch()


# ---- clearing transforms ----
def _clear(prop, to, lock, clear_delta, delta, delta_to):
    for o in _sel():
        v = getattr(o, prop)
        for i, l in enumerate(getattr(o, lock)):
            if not l: v[i] = to
        setattr(o, prop, v)
        if clear_delta: setattr(o, delta, delta_to)
    S.touch()
@op('object.location_clear', 'OBJECT')
def _(clear_delta=False): _clear('location', 0.0, 'lock_location', clear_delta, 'delta_location', (0, 0, 0))
@op('object.scale_clear', 'OBJECT')
def _(clear_delta=False): _clear('scale', 1.0, 'lock_scale', clear_delta, 'delta_scale', (1, 1, 1))
@op('object.rotation_clear', 'OBJECT')
def _(clear_delta=False):
    for o in _sel():
        if not any(o.lock_rotation): o.rotation_euler = (0, 0, 0); o.rotation_quaternion = (1, 0, 0, 0); o.rotation_axis_angle = (0, 0, 1, 0)
        else:
            e = o.rotation_euler
            for i, l in enumerate(o.lock_rotation):
                if not l: e[i] = 0.0
            o.rotation_euler = e
        if clear_delta: o.delta_rotation_euler = (0, 0, 0); o.delta_rotation_quaternion = (1, 0, 0, 0)
    S.touch()
@op('object.origin_clear', 'OBJECT')
def _():
    for o in _sel():
        if o.parent:
            m = o.matrix_parent_inverse.copy(); m.translation = m.to_3x3() @ -o.location; o.matrix_parent_inverse = m
    S.touch()


# ---- users and links ----
@op('object.make_local', 'OBJECT')
def _(type='SELECT_OBJECT'): pass  # everything here is local already
@op('object.make_single_user', 'OBJECT')
def _(type='SELECTED_OBJECTS', object=False, obdata=False, material=False, animation=False, obdata_animation=False):
    picked = list(S.scene().objects) if type == 'ALL' else _sel()
    for o in picked:
        d = o.data
        if obdata and d is not None and d.users > 1: o.data = d = d.copy()
        if material and d is not None:
            for s in o.material_slots:
                if s.material and s.material.users > 1: s.material = s.material.copy()
        for x in ([o] if animation else []) + ([d] if obdata_animation and d is not None else []):
            a = x.animation_data
            if a and a.action and a.action.users > 1: a.action = a.action.copy()
    S.touch()
@op('object.make_links_data', 'ACTIVE')
def _(type='OBDATA'):
    a = _active(); others = [o for o in _sel() if o != a]; done = False
    if type in ('EFFECTS', 'FONTS', 'LIGHT_LINKING', 'SHADOW_LINKING'): raise RuntimeError(f'not supported by Xen3D: object.make_links_data type {type}')
    for o in others:
        if type == 'OBDATA':
            if a.data is None or o.type != a.type: continue
            o.data = a.data
        elif type == 'MATERIAL':
            if o.data is None or a.data is None or not hasattr(o.data, 'materials'): continue
            m = [s.material for s in a.material_slots]
            o.data.materials.clear()
            for x in m: o.data.materials.append(x)
        elif type == 'ANIMATION':
            ad = a.animation_data
            if ad is None: o.animation_data_clear()
            else:
                o.animation_data_create().action = ad.action
        elif type == 'GROUPS':
            for c in a.users_collection:
                if c != S.scene().collection and o.name not in c.objects: c.objects.link(o)
        elif type == 'DUPLICOLLECTION': o.instance_type = a.instance_type; o.instance_collection = a.instance_collection
        elif type == 'MODIFIERS':
            if o.type != a.type: continue
            o.modifiers.clear()
            for m in a.modifiers: X.modifier_clone(a, m.name, o)
        elif type == 'CONSTRAINTS':
            o.constraints.clear()
            for c in a.constraints: X.constraint_clone(a, c.name, o)
        done = True
    S.touch(); return _done(done)


# ---- material slots ----
def _slot_object():
    o = _active()
    if o.type not in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'CURVES') or o.data is None: raise RuntimeError(f"Error: Object '{o.name}' cannot have material slots")
    return o
def _slot_index(o): return max(min(o.active_material_index, len(o.material_slots) - 1), 0)
def _face_slots(d):
    """The material indices of a mesh or curve, and how to write them back."""
    if hasattr(d, 'polygons'):
        v = np.empty(len(d.polygons), 'i4'); d.polygons.foreach_get('material_index', v); return v, lambda x: d.polygons.foreach_set('material_index', x)
    s = getattr(d, 'splines', ())
    return np.array([x.material_index for x in s], 'i4'), lambda x: [setattr(a, 'material_index', int(b)) for a, b in zip(s, x)]
def _relay(o, order):
    """Slots of the object's data become `order` (old indices, None for a new empty one); faces and object-linked slots follow."""
    d = o.data; users = [x for x in _data().objects if x.data == d]
    old = [x for x in d.materials]; links = {x: [(s.link, s.material) for s in x.material_slots] for x in users}
    idx, write = _face_slots(d)
    d.materials.clear()
    for i in order: d.materials.append(None if i is None else old[i])
    for x in users:
        for i in range(len(old)): X.slot_override(x, i, None, True)
        for new, i in enumerate(order):
            if i is not None and links[x][i][0] == 'OBJECT': s = x.material_slots[new]; s.link = 'OBJECT'; s.material = links[x][i][1]
    return idx, write
@op('object.material_slot_add', 'ACTIVE')
def _(): o = _slot_object(); o.data.materials.append(None); o.active_material_index = len(o.material_slots) - 1
@op('object.material_slot_remove', 'ACTIVE')
def _():
    o = _slot_object(); n = len(o.material_slots)
    if not n: return NO
    i = _slot_index(o); idx, write = _relay(o, [k for k in range(n) if k != i])
    write(np.clip(idx - (idx > i), 0, max(n - 2, 0)).astype('i4')); o.active_material_index = max(min(i, n - 2), 0); S.touch()
@op('object.material_slot_remove_all', 'ACTIVE')
def _():
    o = _slot_object(); n = len(o.material_slots)
    if not n: return NO
    idx, write = _relay(o, []); write(idx * 0); o.active_material_index = 0; S.touch()
@op('object.material_slot_remove_unused', 'ACTIVE')
def _():
    done = False
    for o in [x for x in (_sel() or [_active()]) if x.data is not None and x.type in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'CURVES')]:
        n = len(o.material_slots); idx, _w = _face_slots(o.data); used = set(np.clip(idx, 0, max(n - 1, 0)).tolist()) if n else set()
        keep = [k for k in range(n) if k in used]
        if len(keep) == n: continue
        at = o.active_material_index; idx, write = _relay(o, keep); new = np.zeros(max(n, 1), 'i4')
        for a, k in enumerate(keep): new[k] = a
        write(new[np.clip(idx, 0, n - 1)]); o.active_material_index = max(min(at, len(keep) - 1), 0); done = True
    S.touch(); return _done(done)
@op('object.material_slot_move', 'ACTIVE')
def _(direction='UP'):
    o = _slot_object(); n = len(o.material_slots); i = _slot_index(o); j = i - 1 if direction == 'UP' else i + 1
    if not 0 <= j < n: return NO
    order = list(range(n)); order[i], order[j] = j, i; idx, write = _relay(o, order)
    new = idx.copy(); new[idx == i] = j; new[idx == j] = i; write(new); o.active_material_index = j; S.touch()
@op('object.material_slot_copy', 'ACTIVE')
def _():
    a = _slot_object(); mats = [s.material for s in a.material_slots]; done = False
    for o in _sel():
        if o == a or o.data is None or o.data == a.data or o.type not in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'CURVES'): continue
        o.data.materials.clear()
        for m in mats: o.data.materials.append(m)
        o.active_material_index = a.active_material_index; done = True
    S.touch(); return _done(done)
def _edit_mesh():
    o = _active()
    if S.mode != 'EDIT' or o.type != 'MESH': raise RuntimeError('Operator bpy.ops.object.material_slot_assign.poll() failed, context is incorrect')
    return o
def _flags(seq):
    v = np.empty(len(seq), bool); seq.foreach_get('select', v); return v
@op('object.material_slot_assign', 'ACTIVE')
def _():
    o = _edit_mesh(); m = o.data; idx, write = _face_slots(m); idx[_flags(m.polygons)] = _slot_index(o); write(idx); S.touch()
def _pick_faces(on):
    o = _edit_mesh(); m = o.data; idx, _w = _face_slots(m); hit = idx == _slot_index(o)
    if not hit.any(): return
    off, cv = X.mesh_array(m, 'p.loop_start'), X.mesh_array(m, 'l.vertex_index'); total = X.mesh_array(m, 'p.loop_total'); corners = np.repeat(hit, total)
    f = _flags(m.polygons); f[hit] = on; m.polygons.foreach_set('select', f)
    v = _flags(m.vertices); v[cv[corners]] = on; m.vertices.foreach_set('select', v)
    e = _flags(m.edges); e[X.mesh_array(m, 'l.edge_index')[corners]] = on; m.edges.foreach_set('select', e)
    S.touch()
@op('object.material_slot_select', 'ACTIVE')
def _(): _pick_faces(True)
@op('object.material_slot_deselect', 'ACTIVE')
def _(): _pick_faces(False)


# ---- vertex groups ----
def _groups():
    o = _active()
    if o.type != 'MESH': raise RuntimeError(f"Error: Object '{o.name}' cannot have vertex groups")
    return o, o.vertex_groups, o.data
def _deform_bones(o, selected):
    a = o.find_armature()
    return set() if a is None else {b.name for b in a.data.bones if b.use_deform and (not selected or b.select)}
def _chosen(o, mode, default):
    """The group indices a `group_select_mode` means; locked groups are left alone."""
    g = o.vertex_groups; mode = mode or default
    if not len(g): return []
    if mode == 'ACTIVE': pick = [g.active_index]
    elif mode == 'ALL': pick = list(range(len(g)))
    else: names = _deform_bones(o, mode == 'BONE_SELECT'); pick = [i for i, x in enumerate(g) if x.name in names]
    return [i for i in pick if not g[i].lock_weight]
def _op(kind, mode, default, args, mask=None):
    o, g, m = _groups(); pick = _chosen(o, mode, default)
    if not pick: return NO
    X.vgroup_op(m, kind, pick, args, mask); S.touch()
def _mask():
    """Selected vertices in edit mode, all of them otherwise."""
    return _flags(_active().data.vertices) if S.mode == 'EDIT' else None
@op('object.vertex_group_levels', 'ACTIVE')
def _(group_select_mode='', offset=0.0, gain=1.0): return _op('levels', group_select_mode, 'ACTIVE', [offset, gain], _mask())
@op('object.vertex_group_quantize', 'ACTIVE')
def _(group_select_mode='', steps=4): return _op('quantize', group_select_mode, 'ACTIVE', [steps], _mask())
@op('object.vertex_group_invert', 'ACTIVE')
def _(group_select_mode='', auto_assign=True, auto_remove=True): return _op('invert', group_select_mode, 'ACTIVE', [auto_assign, auto_remove], _mask())
@op('object.vertex_group_normalize', 'ACTIVE')
def _(): return _op('normalize', 'ACTIVE', 'ACTIVE', [])
@op('object.vertex_group_normalize_all', 'ACTIVE')
def _(group_select_mode='', lock_active=True):
    o, g, m = _groups()
    if not len(g): return NO
    locked = [i for i, x in enumerate(g) if x.lock_weight or lock_active and i == g.active_index]
    pick = list(range(len(g))) if (group_select_mode or 'ALL') == 'ALL' else _chosen(o, group_select_mode, 'ALL')
    X.vgroup_op(m, 'normalize_all', pick, locked); S.touch()
@op('object.vertex_group_clean', 'ACTIVE')
def _(group_select_mode='', limit=0.0, keep_single=False): return _op('clean', group_select_mode, 'ACTIVE', [limit, keep_single], _mask())
@op('object.vertex_group_limit_total', 'ACTIVE')
def _(group_select_mode='', limit=4): return _op('limit', group_select_mode, 'ALL', [limit], _mask())
@op('object.vertex_group_smooth', 'ACTIVE')
def _(group_select_mode='', factor=0.5, repeat=1, expand=0.0):
    if S.mode not in ('EDIT', 'WEIGHT_PAINT'): raise RuntimeError('Operator bpy.ops.object.vertex_group_smooth.poll() failed, context is incorrect')
    return _op('smooth', group_select_mode, 'ACTIVE', [factor, repeat, expand], _mask() if S.mode == 'EDIT' else None)
_SIDES = (('left', 'right'), ('Left', 'Right'), ('LEFT', 'RIGHT'))
def flip_name(name):
    """The name of the other side: a suffix or prefix letter L/R set off by . _ - or a space, or the word left/right at an end."""
    num = re.search(r'\.\d+$', name); n = num[0] if num else ''; b = name[:len(name) - len(n)]
    if len(b) < 3: return name
    other = dict(zip('lrLR', 'rlRL'))
    if b[-2] in '._- ' and b[-1] in other: return b[:-1] + other[b[-1]] + n
    if b[1] in '._- ' and b[0] in other: return other[b[0]] + b[1:] + n
    for pair in _SIDES:
        for x, y in (pair, pair[::-1]):
            if len(b) > len(x) and b.endswith(x): return b[:-len(x)] + y + n
            if len(b) > len(x) and b.startswith(x): return y + b[len(x):] + n
    return name
@op('object.vertex_group_mirror', 'ACTIVE')
def _(mirror_weights=True, flip_group_names=True, all_groups=False, use_topology=False):
    if use_topology: raise RuntimeError('not supported by Xen3D: vertex_group_mirror(use_topology=True)')
    o, g, m = _groups()
    if not len(g): return NO
    names = [x.name for x in g]; pairs = []
    for i, n in enumerate(names):
        f = flip_name(n)
        if f != n and f in names: pairs += [i, names.index(f)]
    pick = list(range(len(g))) if all_groups else [g.active_index]
    X.vgroup_op(m, 'mirror', pick, [mirror_weights, flip_group_names, all_groups, *pairs], _mask()); S.touch()
def _need_edit(name):
    if S.mode != 'EDIT': raise RuntimeError(f'Operator bpy.ops.object.{name}.poll() failed, context is incorrect')
@op('object.vertex_group_assign', 'ACTIVE')
def _():
    _need_edit('vertex_group_assign'); o, g, m = _groups()
    if not len(g): g.new(name='Group')
    g.active.add(np.flatnonzero(_flags(m.vertices)), S.scene().tool_settings.vertex_group_weight, 'REPLACE'); S.touch()
@op('object.vertex_group_assign_new', 'ACTIVE')
def _():
    _need_edit('vertex_group_assign_new'); o, g, m = _groups(); g.new(name='Group'); return _impl['object.vertex_group_assign']()
@op('object.vertex_group_remove_from', 'ACTIVE')
def _(use_all_groups=False, use_all_verts=False):
    o, g, m = _groups()
    if not use_all_verts: _need_edit('vertex_group_remove_from')
    pick = _chosen(o, 'ALL' if use_all_groups else 'ACTIVE', '')
    if not pick: return NO
    X.vgroup_op(m, 'remove', pick, [], None if use_all_verts else _flags(m.vertices)); S.touch()
def _pick_group(on):
    _need_edit('vertex_group_select' if on else 'vertex_group_deselect'); o, g, m = _groups()
    if not len(g): return NO
    hit = X.weights_array(m, g.active_index, True) >= 0
    v = _flags(m.vertices); v[hit] = on; m.vertices.foreach_set('select', v)
    ev = X.mesh_array(m, 'e.vertices').reshape(-1, 2); e = v[ev].all(1); m.edges.foreach_set('select', e)
    if len(m.polygons): start = X.mesh_array(m, 'p.loop_start'); m.polygons.foreach_set('select', np.logical_and.reduceat(v[X.mesh_array(m, 'l.vertex_index')], start))
    S.touch()
@op('object.vertex_group_select', 'ACTIVE')
def _(): return _pick_group(True)
@op('object.vertex_group_deselect', 'ACTIVE')
def _(): return _pick_group(False)
@op('object.vertex_group_copy', 'ACTIVE')
def _():
    o, g, m = _groups()
    if not len(g): return NO
    g.active_index = X.vgroup_copy(m, g.active_index); S.touch()
@op('object.vertex_group_copy_to_selected', 'ACTIVE')
def _():
    o, g, m = _groups(); done = False
    names, w = X.group_names(m), X.weights_array(m, None, True)
    for x in _sel():
        if x == o or x.type != 'MESH' or x.data == m or len(x.data.vertices) != len(m.vertices): continue
        for _i in range(len(x.vertex_groups)): X.group_remove(x.data, 0)
        for i, n in enumerate(names):
            X.group_new(x.data, n); inside = np.flatnonzero(w[:, i] >= 0); X.group_assign(x.data, i, inside, w[inside, i], 'REPLACE')
        x.vertex_groups.active_index = g.active_index; done = True
    S.touch(); return _done(done)
def _ordered(order):
    o, g, m = _groups(); active = g.active.name; X.vgroup_order(m, order); m.__dict__.pop('_vg', None); g.active_index = X.group_names(m).index(active); S.touch()
@op('object.vertex_group_sort', 'ACTIVE')
def _(sort_type='NAME'):
    o, g, m = _groups(); names = X.group_names(m)
    if len(names) < 2: return NO
    if sort_type == 'NAME': key = lambda i: names[i].lower()
    else:
        a = o.find_armature()
        if a is None: raise RuntimeError('Error: the object has no armature to sort by')
        walk = []
        def visit(b): walk.append(b.name); [visit(c) for c in b.children]
        [visit(b) for b in a.data.bones if b.parent is None]
        key = lambda i: (walk.index(names[i]) if names[i] in walk else len(walk), i)
    _ordered(sorted(range(len(names)), key=key))
@op('object.vertex_group_move', 'ACTIVE')
def _(direction='UP'):
    o, g, m = _groups(); n = len(g)
    if n < 2: return NO
    i = g.active_index; j = (i - 1 if direction == 'UP' else i + 1) % n; order = list(range(n)); order.insert(j, order.pop(i)); _ordered(order)
@op('object.vertex_group_set_active', 'ACTIVE')
def _(group=''):
    o, g, m = _groups()
    if group not in X.group_names(m): raise TypeError(f'Converting py args to operator properties: enum "{group}" not found in {tuple(X.group_names(m))}')
    g.active_index = X.group_names(m).index(group)
@op('object.vertex_group_lock', 'ACTIVE')
def _(action='TOGGLE', mask='ALL'):
    o, g, m = _groups(); names = X.group_names(m)
    if not names: return NO
    picked = _deform_bones(o, True)
    chosen = [x for x in g if mask == 'ALL' or (x.name in picked) == (mask == 'SELECTED')]
    if action == 'TOGGLE': action = 'UNLOCK' if any(x.lock_weight for x in chosen) else 'LOCK'
    for x in chosen: x.lock_weight = not x.lock_weight if action == 'INVERT' else action == 'LOCK'
@op('object.vertex_group_remove', 'ACTIVE')
def _(all=False, all_unlocked=False):
    o, g, m = _groups()
    if not len(g): return NO
    if all or all_unlocked:
        for i in range(len(g) - 1, -1, -1):
            if all or not g[i].lock_weight: g.remove(g[i])
    else: g.remove(g.active)
    S.touch()


# ---- shape keys ----
def _keys():
    o = _active(); k = o.data.shape_keys if o.type == 'MESH' else None
    return o, o.data, k.key_blocks if k else None
def _co(m, name): return X.mesh_array(m, 'k.' + name).reshape(-1, 3).astype('f4')
@op('object.shape_key_add', 'ACTIVE')
def _(from_mix=True): o = _active(); k = o.shape_key_add(from_mix=from_mix); o.active_shape_key_index = o.data.shape_keys.key_blocks.find(k.name)
@op('object.shape_key_remove', 'ACTIVE')
def _(all=False, apply_mix=False):
    o, m, keys = _keys()
    if keys is None: return NO
    if all:
        mixed = X.mesh_array(X.eval_mesh(_only(o, None), o._h), 'v.co').copy() if apply_mix else None
        o.shape_key_clear()
        if apply_mix: X.mesh_assign(m, 'v.co', mixed)
        o.active_shape_key_index = 0
    else:
        i = o.active_shape_key_index; o.shape_key_remove(keys[i]); o.active_shape_key_index = max(i - 1, 0)
    S.touch()
def _only(o, modifier):
    """A copy of the document in which `o` has just this modifier (or none)."""
    doc = S.doc.snapshot(); x = wrap(doc, o._h)
    for name in [n for n, _k in X.modifier_names(x) if n != modifier]: X.modifier_remove(x, name)
    return doc
def _move_key(o, keys, order, active):
    X.key_order(o.data, order); o.active_shape_key_index = active; S.touch()
@op('object.shape_key_move', 'ACTIVE')
def _(type='TOP'):
    o, m, keys = _keys()
    if keys is None: return NO
    n, i = len(keys), o.active_shape_key_index
    j = {'TOP': 1, 'UP': i - 1, 'DOWN': i + 1, 'BOTTOM': n - 1}[type]
    if i == 0 or not 1 <= j < n or j == i: return NO
    order = list(range(n)); order.insert(j, order.pop(i)); _move_key(o, keys, order, j)
@op('object.shape_key_make_basis', 'ACTIVE')
def _():
    o, m, keys = _keys()
    if keys is None or o.active_shape_key_index == 0: return NO
    i = o.active_shape_key_index; old = keys[0].name; new = keys[i].name; follow = [k.name for k in keys if k.relative_key.name == old or k.name == new]
    order = [i] + [k for k in range(len(keys)) if k != i]; X.key_order(m, order)
    keys = m.shape_keys.key_blocks
    for n in follow: keys[n].relative_key = keys[new]
    o.active_shape_key_index = 0; S.touch()
@op('object.shape_key_apply_to_basis', 'ACTIVE')
def _():
    o, m, keys = _keys()
    if keys is None or o.active_shape_key_index == 0: return NO
    k = keys[o.active_shape_key_index]; delta = (_co(m, k.name) - _co(m, k.relative_key.name)) * k.value; basis = keys[0].name; gone = k.name
    changed = [x.name for x in keys if x.name != gone and (x.name == basis or x.relative_key.name in (basis, gone))]
    for n in changed: X.mesh_assign(m, 'k.' + n, (_co(m, n) + delta).ravel())
    X.mesh_assign(m, 'v.co', _co(m, basis).ravel())
    for x in keys:
        if x.relative_key.name == gone: x.relative_key = keys[basis]
    o.shape_key_remove(k); o.active_shape_key_index = 0; S.touch()
@op('object.shape_key_clear', 'ACTIVE')
def _():
    o, m, keys = _keys()
    if keys is None: return NO
    for k in keys: k.value = 0.0
    S.touch()
@op('object.shape_key_lock', 'ACTIVE')
def _(action='LOCK'):
    o, m, keys = _keys()
    if keys is None: return NO
    for k in keys: k.lock_shape = action == 'LOCK'
@op('object.shape_key_copy', 'ACTIVE')
def _():
    o, m, keys = _keys()
    if keys is None: return NO
    i = o.active_shape_key_index; src = keys[i]; data = _co(m, src.name); value, rel, lo, hi, mute, group = src.value, src.relative_key.name, src.slider_min, src.slider_max, src.mute, src.vertex_group
    name = X.key_add(m, src.name, False); keys = m.shape_keys.key_blocks; k = keys[name]
    X.mesh_assign(m, 'k.' + name, data.ravel()); k.slider_min = lo; k.slider_max = hi; k.value = value; k.mute = mute; k.vertex_group = group; k.relative_key = keys[rel]
    order = list(range(len(keys) - 1)); order.insert(i + 1, len(keys) - 1); _move_key(o, keys, order, i + 1)
def _partners(co):
    """For each point the one at its mirror image across X, or -1."""
    from mathutils.kdtree import KDTree
    t = KDTree(len(co))
    for i, p in enumerate(co.tolist()): t.insert(p, i)
    t.balance(); out = np.full(len(co), -1, 'i8')
    for i, (x, y, z) in enumerate(co.tolist()):
        _p, j, d = t.find((-x, y, z))
        if d is not None and d <= 1e-4: out[i] = j
    return out
@op('object.shape_key_mirror', 'ACTIVE')
def _(use_topology=False):
    if use_topology: raise RuntimeError('not supported by Xen3D: shape_key_mirror(use_topology=True)')
    o, m, keys = _keys()
    if keys is None or o.active_shape_key_index == 0: return NO
    name = keys[o.active_shape_key_index].name; old = _co(m, name); j = _partners(_co(m, keys[0].name)); new = old.copy(); has = j >= 0
    new[has] = old[j[has]] * np.array([-1, 1, 1], 'f4'); X.mesh_assign(m, 'k.' + name, new.ravel()); S.touch()
@op('object.shape_key_retime', 'ACTIVE')
def _():
    o, m, keys = _keys()
    if keys is None: return NO
@op('object.shape_key_transfer', 'ACTIVE')
def _(mode='OFFSET', use_clamp=False):
    if mode != 'OFFSET': raise RuntimeError(f'not supported by Xen3D: shape_key_transfer mode {mode}; OFFSET is supported')
    o = _active(); m = o.data; done = False
    for src in _sel():
        if src == o or src.type != 'MESH': continue
        k = src.active_shape_key
        if k is None: continue
        if len(src.data.vertices) != len(m.vertices): raise RuntimeError('Error: Selected meshes must have equal numbers of vertices')
        delta = _co(src.data, k.name) - _co(src.data, src.data.shape_keys.key_blocks[0].name)
        if m.shape_keys is None: o.shape_key_add(name='Basis', from_mix=False)
        name = X.key_add(m, k.name, False); keys = m.shape_keys.key_blocks
        X.mesh_assign(m, 'k.' + name, (_co(m, keys[0].name) + delta).ravel()); keys[name].value = 0.0; o.active_shape_key_index = keys.find(name); done = True
    S.touch(); return _done(done)


# ---- modifiers ----
def _modifier(name):
    o = _active(); m = o.modifiers.get(name)
    return o, m
@op('object.modifier_copy', 'ACTIVE')
def _(modifier='', use_selected_objects=False):
    done = False
    for o in (_sel() if use_selected_objects else [_active()]):
        i = o.modifiers.find(modifier)
        if i < 0: continue
        n = X.modifier_clone(o, modifier, o); o.modifiers.move(len(o.modifiers) - 1, i + 1); o.modifiers.active = o.modifiers[n]; done = True
    S.touch(); return _done(done)
def _step(name, d):
    o, m = _modifier(name)
    if m is None: return NO
    i = o.modifiers.find(name)
    if not 0 <= i + d < len(o.modifiers): return NO
    act = o.modifiers.active.name; o.modifiers.move(i, i + d); o.modifiers.active = o.modifiers[act]; S.touch()
@op('object.modifier_move_up', 'ACTIVE')
def _(modifier=''): return _step(modifier, -1)
@op('object.modifier_move_down', 'ACTIVE')
def _(modifier=''): return _step(modifier, 1)
@op('object.modifier_set_active', 'ACTIVE')
def _(modifier=''):
    o, m = _modifier(modifier)
    if m is None: return NO
    o.modifiers.active = m
@op('object.modifiers_clear', 'ACTIVE')
def _():
    for o in _sel() or [_active()]: o.modifiers.clear()
    S.touch()
def _copy_to_selected(names):
    a = _active(); done = False
    for o in _sel():
        if o == a or o.type != a.type: continue
        for n in names:
            new = X.modifier_clone(a, n, o); o.modifiers.active = o.modifiers[new]; done = True
    S.touch(); return _done(done)
@op('object.modifiers_copy_to_selected', 'ACTIVE')
def _(): return _copy_to_selected([m.name for m in _active().modifiers])
@op('object.modifier_copy_to_selected', 'ACTIVE')
def _(modifier=''): o, m = _modifier(modifier); return NO if m is None else _copy_to_selected([m.name])
@op('object.modifier_apply_as_shapekey', 'ACTIVE')
def _(modifier='', keep_modifier=False, report=False, use_selected_objects=False):
    done = False
    for o in (_sel() if use_selected_objects else [_active()]):
        m = o.modifiers.get(modifier)
        if m is None or o.type != 'MESH': continue
        d = o.data; doc = _only(o, modifier); plain = wrap(doc, d._h); X.key_clear(plain)
        out = X.eval_mesh(doc, o._h)
        co = X.mesh_array(out, 'v.co')
        if len(co) != 3 * len(d.vertices): raise RuntimeError('Error: Only deforming modifiers can be applied to shape keys')
        if d.shape_keys is None: o.shape_key_add(name='Basis', from_mix=False).value = 0.0; o.active_shape_key_index = 0
        n = X.key_add(d, modifier, False); X.mesh_assign(d, 'k.' + n, co); d.shape_keys.key_blocks[n].value = 0.0
        if not keep_modifier: o.modifiers.remove(m)
        done = True
    S.touch(); return _done(done)


# ---- data transfer ----
_TRANSFER = {'VGROUP_WEIGHTS': 'verts', 'BEVEL_WEIGHT_VERT': 'verts', 'COLOR_VERTEX': 'verts', 'SHARP_EDGE': 'edges', 'SEAM': 'edges', 'CREASE': 'edges', 'BEVEL_WEIGHT_EDGE': 'edges', 'CUSTOM_NORMAL': 'loops', 'UV': 'loops', 'COLOR_CORNER': 'loops', 'SMOOTH': 'polys'}
def _layout(src, dst, data_type, select_src, select_dst):
    """Makes the layers `dst` lacks, so that a transfer has somewhere to write."""
    s, d = src.data, dst.data
    if data_type == 'VGROUP_WEIGHTS':
        names = X.group_names(s)
        if not names: return
        if select_src == 'ACTIVE': names = [src.vertex_groups.active.name]
        elif select_src in ('BONE_SELECT', 'BONE_DEFORM'): keep = _deform_bones(src, select_src == 'BONE_SELECT'); names = [n for n in names if n in keep]
        if select_dst == 'INDEX':
            while len(dst.vertex_groups) < len(X.group_names(s)): dst.vertex_groups.new()
        else:
            for n in names:
                if n not in X.group_names(d): dst.vertex_groups.new(name=n)
    elif data_type == 'UV':
        for u in ([s.uv_layers.active] if select_src == 'ACTIVE' else s.uv_layers):
            if u is not None and u.name not in d.uv_layers.keys(): d.uv_layers.new(name=u.name)
    elif data_type in ('COLOR_VERTEX', 'COLOR_CORNER'):
        want = 'POINT' if data_type == 'COLOR_VERTEX' else 'CORNER'
        for a in s.color_attributes:
            if a.domain == want and a.name not in d.attributes.keys(): d.attributes.new(a.name, a.data_type, want)
    elif data_type != 'CUSTOM_NORMAL' and data_type != 'SMOOTH':
        name, domain, kind = {'BEVEL_WEIGHT_VERT': ('bevel_weight_vert', 'POINT', 'FLOAT'), 'SHARP_EDGE': ('sharp_edge', 'EDGE', 'BOOLEAN'), 'SEAM': ('uv_seam', 'EDGE', 'BOOLEAN'), 'CREASE': ('crease_edge', 'EDGE', 'FLOAT'), 'BEVEL_WEIGHT_EDGE': ('bevel_weight_edge', 'EDGE', 'FLOAT')}[data_type]
        if name in s.attributes.keys() and name not in d.attributes.keys(): d.attributes.new(name, kind, domain)
@op('object.data_transfer', 'ACTIVE')
def _(data_type='VGROUP_WEIGHTS', use_create=True, vert_mapping='NEAREST', edge_mapping='NEAREST', loop_mapping='NEAREST_POLYNOR', poly_mapping='NEAREST', use_object_transform=True, use_max_distance=False, max_distance=1.0,
      ray_radius=0.0, islands_precision=0.1, layers_select_src='ACTIVE', layers_select_dst='ACTIVE', mix_mode='REPLACE', mix_factor=1.0, use_reverse_transfer=False, use_freeze=False):
    if use_reverse_transfer: raise RuntimeError('not supported by Xen3D: data_transfer(use_reverse_transfer=True); make the source the active object')
    kind = _TRANSFER.get(data_type)
    if kind is None: raise RuntimeError(f'not supported by Xen3D: data_transfer of {data_type}')
    src = _active(); done = False
    if src.type != 'MESH': raise RuntimeError('Error: the active object is not a mesh')
    for o in _sel():
        if o == src or o.type != 'MESH' or o.data == src.data: continue
        if use_create: _layout(src, o, data_type, layers_select_src, layers_select_dst)
        m = o.modifiers.new('_transfer', 'DATA_TRANSFER')
        try:
            m.object = src; m.use_object_transform = use_object_transform; m.use_max_distance = use_max_distance; m.max_distance = max_distance; m.mix_mode = mix_mode; m.mix_factor = mix_factor
            setattr(m, {'verts': 'use_vert_data', 'edges': 'use_edge_data', 'loops': 'use_loop_data', 'polys': 'use_poly_data'}[kind], True); setattr(m, 'data_types_' + kind, {data_type})
            setattr(m, {'verts': 'vert_mapping', 'edges': 'edge_mapping', 'loops': 'loop_mapping', 'polys': 'poly_mapping'}[kind], {'verts': vert_mapping, 'edges': edge_mapping, 'loops': loop_mapping, 'polys': poly_mapping}[kind])
            doc = _only(o, m.name); X.key_clear(wrap(doc, o.data._h)); X.mesh_take_layers(o.data, X.eval_mesh(doc, o._h)); done = True
        finally: o.modifiers.remove(m)
    S.touch(); return _done(done)
@op('object.datalayout_transfer', 'ACTIVE')
def _(modifier='', data_type='', use_delete=False, layers_select_src='ACTIVE', layers_select_dst='ACTIVE'):
    src = _active()
    if modifier:
        m = src.modifiers.get(modifier)
        if m is None or m.type != 'DATA_TRANSFER' or m.object is None: return NO
        for kind, t in (('use_vert_data', 'data_types_verts'), ('use_edge_data', 'data_types_edges'), ('use_loop_data', 'data_types_loops')):
            if getattr(m, kind):
                for d in getattr(m, t): _layout(m.object, src, d, m.layers_vgroup_select_src if d == 'VGROUP_WEIGHTS' else 'ALL', 'NAME')
    S.touch()
