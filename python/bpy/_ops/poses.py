"""Operators on the bones of a pose: selection, transforms, copies, names."""
from .base import *
from .objects import _pick
from .._rigs import flip, bone_of


# ---- helpers ----
def _all(): return [b for b in _active().pose.bones if not b.hide]
def _posed(selected=True): return [b for b in _active().pose.bones if not selected or b.select and not b.hide]
def _only(names): [setattr(b, 'select', b.name in names) for b in _active().pose.bones]
def _act(): return _active().data.bones.active
def _rot(b): return {'QUATERNION': 'rotation_quaternion', 'AXIS_ANGLE': 'rotation_axis_angle'}.get(b.rotation_mode, 'rotation_euler')
def clash(m): raise RuntimeError('Error: ' + m)


# ---- selecting ----
@op('pose.select_all', 'POSE')
def _(action='TOGGLE'): _only(_pick(action, [x.name for x in _posed()], [x.name for x in _all()]))
@op('pose.select_parent', 'POSE')
def _():
    b = _act()
    if b is None or b.parent is None: return NO
    _active().pose.bones[b.parent.name].select = True; _active().data.bones.active = b.parent
@op('pose.select_hierarchy', 'POSE')
def _(direction='PARENT', extend=False):
    b = _act()
    if b is None: return NO
    n = b.parent if direction == 'PARENT' else next(iter(b.children), None)
    if n is None or n.hide: return NO
    _only({n.name} | ({x.name for x in _posed()} if extend else set())); _active().data.bones.active = n
@op('pose.select_linked', 'POSE')
def _():
    near = {}; out = {b.name for b in _posed()}; todo = list(out)
    for b in _active().data.bones:
        if b.use_connect and b.parent is not None: near.setdefault(b.name, []).append(b.parent.name); near.setdefault(b.parent.name, []).append(b.name)
    while todo:
        for n in near.get(todo.pop(), ()):
            if n not in out: out.add(n); todo.append(n)
    _only(out & {b.name for b in _all()})
@op('pose.select_mirror', 'POSE')
def _(only_active=False, extend=False):
    P = _active().pose.bones; s = {b.name for b in _posed()}; a = _act(); src = {a.name} if only_active and a is not None else s; _only({flip(x) for x in src if flip(x) != x and flip(x) in P} | (s if extend else set()))
    if a is not None and flip(a.name) in P: _active().data.bones.active = _active().data.bones[flip(a.name)]
@op('pose.select_constraint_target', 'POSE')
def _():
    n = 0
    for b in _posed():
        for c in b.constraints:
            for t in [c, *getattr(c, 'targets', ())]:
                o, s = getattr(t, 'target', None), getattr(t, 'subtarget', '')
                if o == _active() and s in o.pose.bones: o.pose.bones[s].select = True; n += 1
    return DONE if n else NO
@op('pose.select_grouped', 'POSE')
def _(type='COLLECTION', extend=False):
    o = _active(); a = _act(); l = _all(); s = _posed(); up = lambda b: b.parent.name if b.parent is not None else None
    if a is None: return NO
    if type in ('CHILDREN', 'CHILDREN_IMMEDIATE'): n = {c.name for b in s for c in (b.bone.children_recursive if type == 'CHILDREN' else b.bone.children)}
    elif type == 'PARENT': n = {up(b) for b in s}
    elif type == 'SIBLINGS': p = {up(b) for b in s}; n = {b.name for b in l if up(b) in p}
    elif type == 'COLLECTION': k = {c.name for c in a.collections}; n = {b.name for b in l if any(c.name in k for c in b.bone.collections)}
    elif type == 'COLOR': c = o.pose.bones[a.name].color.palette; n = {b.name for b in l if b.color.palette == c}
    else:
        from .._scene import context
        k = context.scene.keying_sets.active
        if k is None: clash('No active Keying Set to use')
        n = {bone_of(p.data_path)[0] for p in k.paths if p.id == o}
    _only(n & {b.name for b in l} | ({b.name for b in s} if extend else set()))
@op('pose.hide', 'POSE')
def _(unselected=False):
    for b in _all():
        if bool(b.select) != bool(unselected): b.hide = True; b.select = False
@op('pose.reveal', 'POSE')
def _(select=True):
    for b in _active().pose.bones:
        if b.hide: b.hide = False; b.select = select


# ---- transforms ----
@op('pose.loc_clear', 'POSE')
def _(): [setattr(b, 'location', [v if l else 0 for v, l in zip(b.location, b.lock_location)]) for b in _posed()]; S.touch()
@op('pose.scale_clear', 'POSE')
def _(): [setattr(b, 'scale', [v if l else 1 for v, l in zip(b.scale, b.lock_scale)]) for b in _posed()]; S.touch()
@op('pose.rot_clear', 'POSE')
def _():
    for b in _posed():
        k = list(b.lock_rotation); four = [b.lock_rotation_w, *k]; keep = lambda v, l, d: [x if q else z for x, q, z in zip(v, l, d)]
        if b.rotation_mode == 'AXIS_ANGLE': b.rotation_axis_angle = keep(b.rotation_axis_angle, four, (0, 0, 1, 0))
        elif b.rotation_mode != 'QUATERNION': b.rotation_euler = keep(b.rotation_euler, k, (0, 0, 0))
        elif b.lock_rotations_4d or not any(k): b.rotation_quaternion = keep(b.rotation_quaternion, four if b.lock_rotations_4d else [False] * 4, (1, 0, 0, 0))
        else: b.rotation_quaternion = Euler(keep(b.rotation_quaternion.to_euler(), k, (0, 0, 0))).to_quaternion()
    S.touch()
@op('pose.transforms_clear', 'POSE')
def _(): [_impl['pose.' + k + '_clear']() for k in ('loc', 'rot', 'scale')]
@op('pose.quaternions_flip', 'POSE')
def _(): [setattr(b, 'rotation_quaternion', [-x for x in b.rotation_quaternion]) for b in _posed() if b.rotation_mode == 'QUATERNION']; S.touch()
@op('pose.rotation_mode_set', 'POSE')
def _(type='QUATERNION'): [setattr(b, 'rotation_mode', type) for b in _posed()]; S.touch()
@op('pose.visual_transform_apply', 'POSE')
def _():
    """What constraints and IK make of the selected bones becomes their own transform."""
    from .._bake import matrices
    o = _active(); s = _posed()
    for b, x in zip(s, matrices([(o, b.name, 'local') for b in s], [S.doc.frame])[0] if s else ()): b.matrix_basis = Matrix(x.tolist())
    S.touch()
@op('pose.armature_apply', 'POSE')
def _(selected=False):
    """The pose becomes the rest pose. With `selected` bones that are not selected keep their place on their parent, and their pose."""
    from .._bake import matrices
    o = _active(); a = o.data; bones = list(a.bones); s = {b.name for b in _posed(selected)}; M = matrices([(o, b.name, 'pose') for b in bones], [S.doc.frame])[0]; old = {b.name: (b.matrix_local.copy(), b.length) for b in bones}; new = {}; pos = {b.name: i for i, b in enumerate(bones)}
    for b, m in zip(bones, M):
        n = b.name; r, l = old[n]; p = b.parent
        if n in s:
            m = Matrix(m.tolist())
            # On a parent that keeps its rest place, the bone lies as it now lies on the posed parent.
            if p is not None and p.name not in s: q = Matrix(M[pos[p.name]].tolist()); m = old[p.name][0] @ q.inverted() @ m
            new[n] = (m.to_translation(), _upright(m), l * m.to_scale()[1])
        elif p is None: new[n] = (r.to_translation(), r.to_3x3(), l)
        else: h, t, q = new[p.name]; rel = old[p.name][0].inverted() @ r; new[n] = (h + t @ (rel.to_translation() + Vector((0, q - old[p.name][1], 0))), t @ rel.to_3x3(), l * (q / old[p.name][1] if old[p.name][1] else 1))
    for n, (h, r, l) in new.items(): x = X.Struct(S.doc, a._h, ('bone', n)); x._set('head', list(h)); x._set('tail', list(h + r @ Vector((0, l, 0)))); x._set('roll', X.roll_from_matrix(r.to_4x4()))
    for b in o.pose.bones:
        if b.name in s: b.matrix_basis = Matrix(); b.rotation_quaternion = (1, 0, 0, 0); b.rotation_euler = (0, 0, 0)
    S.touch()
def _upright(m):
    """The rotation along Y whose X and Z are equally far from those of a sheared matrix."""
    x, y, z = (v.normalized() for v in m.to_3x3().col); x = (x - y * x.dot(y)).normalized(); z = (z - y * z.dot(y)).normalized(); x = (x + y.cross(z)).normalized()
    return Matrix((x, y, x.cross(y))).transposed()


# ---- copying ----
_TRS = ('location', 'rotation_quaternion', 'rotation_euler', 'rotation_axis_angle', 'scale')
@op('pose.copy', 'POSE')
def _():
    s = _posed()
    if not s: clash('No pose to copy')
    S.pose_copied = {b.name: ({k: list(getattr(b, k)) for k in _TRS}, b.rotation_mode, dict(b.items())) for b in s}
def mirrored(v):
    """The other side's transform: location x, and the turns that change side, get the other sign."""
    v = {k: list(x) for k, x in v.items()}
    for k, i in (('location', 0), ('rotation_quaternion', 2), ('rotation_quaternion', 3), ('rotation_euler', 1), ('rotation_euler', 2), ('rotation_axis_angle', 2), ('rotation_axis_angle', 3)): v[k][i] *= -1
    return v
@op('pose.paste', 'POSE')
def _(flipped=False, selected_mask=False):
    from mathutils import Quaternion
    c = S.__dict__.get('pose_copied')
    if not c: clash('No pose to paste')
    P = _active().pose.bones; s = {b.name for b in _posed()}
    for n, (v, mode, props) in c.items():
        n = flip(n) if flipped else n
        if n not in P or selected_mask and n not in s: continue
        b = P[n]; v = mirrored(v) if flipped else v; b.location = v['location']; b.scale = v['scale']; to = b.rotation_mode
        if mode == to: setattr(b, _rot(b), v[_rot(b)])
        else:
            q = Quaternion(v['rotation_quaternion']).normalized() if mode == 'QUATERNION' else Quaternion(v['rotation_axis_angle'][1:], v['rotation_axis_angle'][0]) if mode == 'AXIS_ANGLE' else Euler(v['rotation_euler'], mode).to_quaternion()
            if to == 'QUATERNION': b.rotation_quaternion = q
            elif to == 'AXIS_ANGLE': a, t = q.to_axis_angle(); b.rotation_axis_angle = (t, *a)
            else: b.rotation_euler = q.to_euler(to)
        for k, x in props.items():
            if k in b.keys(): b[k] = x
    S.touch()


# ---- names ----
@op('pose.flip_names', 'POSE')
def _(do_strip_numbers=False): from .armature import rename; b = _active().data.bones; rename([(b[x.name], flip(x.name, do_strip_numbers)) for x in _posed()], b)
@op('pose.autoside_names', 'POSE')
def _(axis='XAXIS'): from .armature import rename, side_name; i = 'XYZ'.index(axis[0]); b = _active().data.bones; rename([(b[x.name], side_name(x.name, axis, b[x.name].head_local[i], b[x.name].tail_local[i])) for x in _posed()], b)
