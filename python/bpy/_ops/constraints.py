"""Operators on constraints of the active object or bone, adding constraints to objects, and motion paths."""
from builtins import range as _frames
from .base import *
from .poses import clash
from .slide import aim


def _find(name, owner):
    """(holder, constraint)"""
    o = _active()
    if o is None: raise RuntimeError('context is incorrect (no active object)')
    if owner == 'BONE':
        b = o.data.bones.active if o.type == 'ARMATURE' else None
        if b is None: clash('Could not find constraint: no active bone')
        o = o.pose.bones[b.name]
    c = o.constraints.get(name)
    if c is None: clash(f"Could not find constraint '{name}' on '{o.name}'" if name else 'Give the name of a constraint: constraint="..."')
    return o, c
def _index(o, c): return [x.name for x in o.constraints].index(c.name)
def _simple(name):
    def deco(f):
        def run(constraint='', owner='OBJECT', **kw): kw.pop('report', None); o, c = _find(constraint, owner); r = f(o, c, **kw); S.touch(); return r
        op('constraint.' + name)(run); return f
    return deco
@_simple('delete')
def _(o, c): o.constraints.remove(c)
@_simple('copy')
def _(o, c): o.constraints.copy(c); o.constraints.move(len(o.constraints) - 1, _index(o, c) + 1)
@_simple('move_up')
def _(o, c):
    i = _index(o, c)
    if not i: return NO
    o.constraints.move(i, i - 1)
@_simple('move_down')
def _(o, c):
    i = _index(o, c)
    if i + 1 >= len(o.constraints): return NO
    o.constraints.move(i, i + 1)
@_simple('move_to_index')
def _(o, c, index=0): o.constraints.move(_index(o, c), min(max(index, 0), len(o.constraints) - 1))
@_simple('copy_to_selected')
def _(o, c):
    l = [b for b in _active().pose.bones if b.select and b.name != o.name] if type(o).__name__ == 'PoseBone' else [x for x in _sel() if x != o]
    if not l: return NO
    for x in l: x.constraints.copy(c)
@_simple('apply')
def _(o, c):
    """The transform that the constraint gives becomes the owner's own, as if it stood first in the stack."""
    from .._bake import matrices
    if c.mute or not c.influence: return NO
    bone = type(o).__name__ == 'PoseBone'; off = [(x, x.mute) for x in o.constraints if x != c]; [setattr(x, 'mute', True) for x, _ in off]; S.touch()
    m = Matrix(matrices([(o.id_data, o.name, 'local') if bone else (o, '', 'world')], [S.doc.frame])[0, 0].tolist())
    if bone: o.matrix_basis = m
    else: o.matrix_world = m
    o.constraints.remove(c); [setattr(x, 'mute', v) for x, v in off]
@_simple('childof_set_inverse')
def _(o, c):
    if c.type != 'CHILD_OF': clash('Child Of constraint not found')
    c.set_inverse_pending = True; S.touch(); S.fresh()
@_simple('childof_clear_inverse')
def _(o, c): c.inverse_matrix = Matrix()
@_simple('stretchto_reset')
def _(o, c): c.rest_length = 0.0; S.touch(); S.fresh()
@_simple('limitdistance_reset')
def _(o, c): c.distance = 0.0; S.touch(); S.fresh()
@_simple('objectsolver_set_inverse')
def _(o, c): raise RuntimeError('not supported by Xen3D: constraint.objectsolver_set_inverse() (camera tracking)')
@_simple('objectsolver_clear_inverse')
def _(o, c): c.inverse_matrix = Matrix()
@_simple('followpath_path_animate')
def _(o, c, frame_start=1, length=100):
    t = c.target
    if t is None or t.type != 'CURVE': clash('Follow Path constraint has no curve as target')
    if c.use_fixed_location:
        for f, v in ((frame_start, 0.0), (frame_start + length, 1.0)): c.offset_factor = v; c.keyframe_insert('offset_factor', frame=f)
        return
    d = t.data; d.use_path = True; a = d.animation_data_create(); d.path_duration = max(length, 1)
    if a.action is None: a.action = _data().actions.new(d.name + 'Action'); a.action.slots.new('CURVE', d.name); a.action_slot = a.action.slots[0]
    f = a.action.fcurve_ensure_for_datablock(d, 'eval_time'); [f.modifiers.remove(m) for m in list(f.modifiers)]; m = f.modifiers.new('GENERATOR'); m.poly_order = 1; m.coefficients = (-float(frame_start), 1.0)
def _armature():
    from .._scene import context
    c = getattr(context, 'constraint', None)
    if c is None:
        o = _active(); h = o.pose.bones.get(o.data.bones.active.name) if o is not None and S.mode == 'POSE' and o.data.bones.active is not None else o; c = next((x for x in h.constraints if x.type == 'ARMATURE'), None) if h is not None else None
    if c is None: raise RuntimeError('Operator failed, context is incorrect (the active object or bone has no Armature constraint)')
    return c
@op('constraint.add_target')
def _(): _armature().targets.new(); S.touch()
@op('constraint.remove_target')
def _(index=0): t = _armature().targets; t.remove(t[index]); S.touch()
@op('constraint.normalize_target_weights')
def _():
    t = list(_armature().targets); n = sum(x.weight for x in t)
    if n <= 0: return NO
    for x in t: x.weight /= n
    S.touch()
@op('constraint.disable_keep_transform')
def _():
    from .._scene import context
    c = getattr(context, 'constraint', None)
    if c is None: raise RuntimeError('context is incorrect (give a constraint with temp_override(constraint=...))')
    o = c._holder; k = 'matrix' if type(o).__name__ == 'PoseBone' else 'matrix_world'; m = getattr(o, k).copy(); c.influence = 0.0; S.touch(); S.fresh(); setattr(o, k, m); S.touch()


# ---- on objects ----
def _new(type):
    try: return _active().constraints.new(type)
    except TypeError: raise TypeError(f'Converting py args to operator properties: enum "{type}" not found in the types of constraints') from None
@op('object.constraint_add', 'ACTIVE')
def _(type=''): _new(type); S.touch()
@op('object.constraint_add_with_targets', 'ACTIVE')
def _(type=''):
    """The target is the other selected object, or a new empty where the active one is."""
    o = _active(); c = _new(type)
    if hasattr(c, 'target') and not any(x != o for x in _sel()):
        from .._scene import active_collection
        e = _data().objects.new('Empty', None); active_collection().objects.link(e); e.location = o.matrix_world.to_translation(); c.target = e; S.touch()
    else: aim(c, o)
@op('object.constraints_clear')
def _(): [o.constraints.clear() for o in _sel()]; S.touch()
@op('object.constraints_copy', 'ACTIVE')
def _():
    a = _active()
    for o in _sel():
        if o != a: o.constraints.clear(); [o.constraints.copy(c) for c in a.constraints]
    S.touch()


# ---- motion paths ----
def _span(o, vis, range_):
    from .._scene import context
    from .._rna import sub
    s = context.scene; lo, hi = (s.frame_preview_start, s.frame_preview_end) if s.use_preview_range else (s.frame_start, s.frame_end)
    if range_ == 'MANUAL': return vis.frame_start, vis.frame_end
    a = o.animation_data
    if range_ in ('KEYS_ALL', 'KEYS_SELECTED') and a is not None and a.action is not None and a.action_slot is not None:
        f = [k.co[0] for i, q in enumerate(X.curve_list(a.action)) if q[3] == a.action_slot.identifier for k in sub(cls('FCurve'), a.action, ('fc', i), _a=a.action).keyframe_points if range_ == 'KEYS_ALL' or k.select_control_point]
        if f: return int(min(f)), int(math.ceil(max(f)))
    return lo, hi
def _set_vis(v, a, b, **kw):
    v.frame_start, v.frame_end = a, b
    for k, x in kw.items(): setattr(v, k, x)
def _object_path(o, a, b):
    from .._nla import write_path
    from .._bake import matrices
    write_path(o, a, b, matrices([(o, '', 'world')], _frames(a, b + 1))[:, 0, :3, 3])
def _bone_paths(o, s, a, b, head):
    from .._nla import write_path
    from .._bake import matrices
    M = matrices([(o, '', 'world')] + [(o, x.name, 'pose') for x in s], _frames(a, b + 1)); W = M[:, 0]
    for i, x in enumerate(s): p = M[:, i + 1, :3, 3] + (0 if head else M[:, i + 1, :3, 1] * x.bone.length); write_path(x, a, b, np.einsum('fij,fj->fi', W[:, :3, :3], p) + W[:, :3, 3], head)
@op('object.paths_calculate')
def _(display_type='RANGE', range='SCENE'):
    l = list(_sel())
    if not l: return NO
    for o in l: v = o.animation_visualization.motion_path; a, b = _span(o, v, range); b = max(a, b); _set_vis(v, a, b, type=display_type, range=range); _object_path(o, a, b)
def _update():
    l = [o for o in _data().objects if o.motion_path is not None]
    for o in l: p = o.motion_path; _object_path(o, p.frame_start, p.frame_end - 1)
    return DONE if l else NO
op('object.paths_update')(_update); op('object.paths_update_visible')(_update)
@op('object.paths_clear')
def _(only_selected=False):
    from .._nla import write_path
    for o in list(_sel() if only_selected else _data().objects): write_path(o)
@op('pose.paths_calculate', 'POSE')
def _(display_type='RANGE', range='SCENE', bake_location='HEADS'):
    o = _active(); v = o.pose.animation_visualization.motion_path; a, b = _span(o, v, range); b = max(a, b); s = [x for x in o.pose.bones if x.select]
    if not s: return NO
    _set_vis(v, a, b, type=display_type, range=range, bake_location=bake_location); _bone_paths(o, s, a, b, bake_location == 'HEADS')
@op('pose.paths_update', 'POSE')
def _():
    o = _active()
    for x in o.pose.bones:
        p = x.motion_path
        if p is not None: _bone_paths(o, [x], p.frame_start, p.frame_end - 1, p.use_bone_head)
@op('pose.paths_range_update', 'POSE')
def _(): o = _active(); v = o.pose.animation_visualization.motion_path; v.frame_start, v.frame_end = _span(o, v, v.range)
@op('pose.paths_clear', 'POSE')
def _(only_selected=False):
    from .._nla import write_path
    for b in _active().pose.bones:
        if b.select or not only_selected: write_path(b)
