"""Poses between keyed poses, constraints of bones by operator, mirrored actions, pose assets."""
from .base import *
from .poses import _posed, _act, _rot, _TRS, clash
from .. import _rigs
from .._rna import sub
from .._rigs import flip, bone_of, slerp
from ..utils import escape_identifier


# ---- sliding ----
def curves_of(o):
    """{(bone, property): {index: curve}} of the pose's animated channels."""
    a = o.animation_data; out = {}
    if a is None or a.action is None or a.action_slot is None: return out
    act = a.action; slot = a.action_slot.identifier
    for i, (p, k, _g, s) in enumerate(X.curve_list(act)):
        n, prop = bone_of(p)
        if s == slot and n is not None: out.setdefault((n, prop), {})[k] = sub(cls('FCurve'), act, ('fc', i), _a=act)
    return out
def _read(b, p): v = b.path_resolve(p); return list(v) if hasattr(v, '__len__') else [v]
def set_channel(b, p, v):
    old = b.path_resolve(p); new = [v.get(i, x) for i, x in enumerate(old)] if hasattr(old, '__len__') else v.get(0, old)
    if isinstance(old, (int, bool)): new = type(old)(new)
    if p[:1] == '[': b[json.loads(p[1:-1])] = new
    elif '.' in p: h, _, l = p.rpartition('.'); setattr(b.path_resolve(h), l, new)
    else: setattr(b, p, new)
KINDS = {'LOC': ('location',), 'ROT': ('rotation_quaternion', 'rotation_euler', 'rotation_axis_angle'), 'SIZE': ('scale',)}
def _slide(how):
    def run(factor=.5, prev_frame=0, next_frame=0, channels='ALL', axis_lock='FREE'):
        o = _active(); now = S.doc.frame; s = {b.name: b for b in _posed()}; hit = 0
        if not s: return NO
        for (n, p), l in curves_of(o).items():
            if n not in s: continue
            b = s[n]; kind = next((k for k, v in KINDS.items() if p in v), 'BBONE' if p[:6] == 'bbone_' else 'CUSTOM')
            if channels not in ('ALL', kind) or kind == 'ROT' and p != _rot(b): continue
            f = [k.co[0] for c in l.values() for k in c.keyframe_points]; a, z = (prev_frame, next_frame) if prev_frame or next_frame else (max((x for x in f if x < now), default=None), min((x for x in f if x > now), default=None))
            if a is None or z is None:
                if how != 'rest': continue
                a = z = now
            cur = _read(b, p); at = lambda t: [l[i].evaluate(t) if i in l else x for i, x in enumerate(cur)]; A, Z = at(a), at(z); hit += 1; q = p == 'rotation_quaternion'
            if q: u = lambda v: [x / (math.sqrt(sum(y * y for y in v)) or 1) for x in v]; A, Z, cur = u(A), u(Z), u(cur); mix = slerp
            else: mix = lambda x, y, t: [i + (j - i) * t for i, j in zip(x, y)]
            mid = mix(A, Z, factor if how == 'breakdown' or z == a else (now - a) / (z - a))
            if how == 'breakdown': r = mid
            elif how == 'relax': r = mix(cur, mid, factor)
            # Blender's push of a quaternion is a relaxation the other way round.
            elif how == 'push': r = mix(cur, mid, 1 - factor) if q else mix(cur, mid, -factor)
            elif how == 'neighbor': r = mix(cur, A, 1 - 2 * factor) if factor < .5 else mix(cur, Z, 2 * factor - 1)
            else: r = mix(cur, [1.0, 0, 0, 0] if q else [1.0] * len(cur) if p == 'scale' or p.startswith('bbone_scale') else [0.0] * len(cur), factor)
            set_channel(b, p, {i: x for i, x in enumerate(r) if axis_lock == 'FREE' or len(r) != 3 or i == 'XYZ'.index(axis_lock)})
        S.touch()
        if not hit: clash('No keyframes to slide between')
    return run
for _n, _h in (('push', 'push'), ('relax', 'relax'), ('breakdown', 'breakdown'), ('blend_with_rest', 'rest'), ('blend_to_neighbor', 'neighbor')): op('pose.' + _n, 'POSE')(_slide(_h))
@op('pose.user_transforms_clear', 'POSE')
def _(only_selected=True):
    """What was changed since the last frame change goes: animated channels show their curves again, others the rest pose."""
    o = _active(); C = curves_of(o)
    if not C: return
    for b in _posed(only_selected):
        b.matrix_basis = Matrix()
        for (n, p), l in C.items():
            if n == b.name: set_channel(b, p, {i: f.evaluate(S.doc.frame) for i, f in l.items()})
    S.touch()
@op('pose.propagate', 'POSE')
def _(mode='NEXT_KEY', end_frame=250.0):
    """Copies the pose's values at this frame to later keys."""
    from .._scene import context
    now = S.doc.frame; s = {b.name for b in _posed()}; m = [float(x.frame) for x in context.scene.timeline_markers if x.select]; o = _active(); still = X.anim_settle(S.doc, o, False)
    for (n, _p), l in curves_of(_active()).items():
        if n not in s: continue
        for f in l.values():
            v = f.evaluate(now)
            if mode == 'SELECTED_MARKERS': [f.keyframe_points.insert(t, v) for t in m]; continue
            K = [list(k) for k in X.curve_keys(f)]; k = [x for x in K if x[0][0] > now + .01]
            k = k[:1] if mode == 'NEXT_KEY' else k[-1:] if mode == 'LAST_KEY' else [x for x in k if x[7] & 2] if mode == 'SELECTED_KEYS' else [x for x in k if x[0][0] <= (end_frame if mode == 'BEFORE_FRAME' else context.scene.frame_end)]
            for x in k: d = v - x[0][1]; x[0], x[1], x[2] = [(t, y + d) for t, y in x[:3]]
            X.curve_keys(f, [tuple(x) for x in K])
    if still: X.anim_settle(S.doc, o, True)
    S.touch()


# ---- constraints of bones ----
def aim(c, o, bone=''):
    """Fills in what is selected beside the owner as target."""
    if hasattr(c, 'target'):
        t = next((x for x in _sel() if x != o), None)
        if t is not None:
            c.target = t
            if t.type == 'ARMATURE' and t.data.bones.active is not None and hasattr(c, 'subtarget') and S.mode == 'POSE': c.subtarget = t.data.bones.active.name
        elif bone:
            b = next((b for b in _posed() if b.name != bone), None)
            if b is not None: c.target, c.subtarget = o, b.name
    S.touch()
def _owner():
    a = _act()
    if a is None: clash('No active bone')
    return _active().pose.bones[a.name]
def _new(b, type):
    try: return b.constraints.new(type)
    except TypeError: raise TypeError(f'Converting py args to operator properties: enum "{type}" not found in the types of constraints') from None
@op('pose.constraint_add', 'POSE')
def _(type='CHILD_OF'): _new(_owner(), type); S.touch()
@op('pose.constraint_add_with_targets', 'POSE')
def _(type='CHILD_OF'): b = _owner(); aim(_new(b, type), _active(), b.name)
@op('pose.constraints_clear', 'POSE')
def _(): [b.constraints.clear() for b in _posed()]; S.touch()
@op('pose.constraints_copy', 'POSE')
def _():
    src = _owner()
    for b in _posed():
        if b.name != src.name: b.constraints.clear(); [b.constraints.copy(c) for c in src.constraints]
    S.touch()
@op('pose.ik_add', 'POSE')
def _(with_targets=True):
    from .._scene import active_collection
    b = _owner(); o = _active()
    if any(c.type == 'IK' for c in b.constraints): clash('Bone already has an IK constraint')
    c = b.constraints.new('IK')
    if with_targets:
        aim(c, o, b.name)
        if c.target is None: S.fresh(); e = _data().objects.new('Empty', None); active_collection().objects.link(e); e.location = o.matrix_world @ b.tail; c.target = e
    S.touch()
@op('pose.ik_clear', 'POSE')
def _():
    for b in _posed(): [b.constraints.remove(c) for c in list(b.constraints) if c.type == 'IK']
    S.touch()


# ---- actions ----
def flip_action(action, o):
    """Mirrors an action's poses: each bone's curves go to the other side, with location x and the turns that change side negated."""
    from .keys import _turns
    quats = {}
    for i, (p, k, g, _s) in enumerate(X.curve_list(action)):
        if p.endswith('rotation_quaternion'): quats.setdefault((p, _s), []).append(sub(cls('FCurve'), action, ('fc', i), _a=action))
    for l in quats.values():  # comes out normalised
        if len(l) < 4: continue
        size = {t: sum(X.curve_eval(f, t) ** 2 for f in l) ** .5 or 1.0 for t in {q[0][0] for f in l for q in X.curve_keys(f)}}
        for f in l: X.curve_keys(f, [(*[(x, y + q[0][1] * (1 / size[q[0][0]] - 1)) for x, y in q[:3]], *q[3:]) for q in X.curve_keys(f)])
    for i, (p, k, g, _s) in enumerate(X.curve_list(action)):
        n, prop = bone_of(p)
        if n is None: continue
        f = sub(cls('FCurve'), action, ('fc', i), _a=action); m = flip(n)
        if _turns('.' + prop, k): X.curve_keys(f, [(*[(x, -y) for x, y in q[:3]], *q[3:]) for q in X.curve_keys(f)])
        if m != n: f._set('data_path', p.replace(f'["{escape_identifier(n)}"]', f'["{escape_identifier(m)}"]', 1)); f._set('group', m if g == n else g)
    S.touch()


# ---- pose assets ----
def _asset(kw):
    """The pose asset an operator is given: by identifier (`Action/name`), or the one in the context."""
    from .._scene import context
    i = kw.get('relative_asset_identifier') or ''; a = _data().actions.get(i.replace('\\', '/').rpartition('/')[2]) if i else getattr(context, 'pose_asset', None)
    if i and a is None or kw.get('asset_library_type', 'LOCAL') not in ('LOCAL', 'ALL'): raise RuntimeError(f"not supported by Xen3D: pose assets from other files; link or append the action, then give 'Action/name' ({i!r} is not in this file)")
    if a is None: clash('No pose asset given: set relative_asset_identifier to "Action/name"')
    return a
def _apply(a, factor, flipped):
    o = _active(); t = a.copy() if flipped else a
    if flipped: flip_action(t, o)
    _rigs.apply_action(o, t, factor, t.frame_range[0])
    if flipped: _data().actions.remove(t)
@op('poselib.apply_pose_asset', 'POSE')
def _(blend_factor=1.0, flipped=False, **kw): _apply(_asset(kw), blend_factor, flipped)
@op('poselib.blend_pose_asset', 'POSE')
def _(blend_factor=0.0, flipped=False, release_confirm=False, **kw): _apply(_asset(kw), blend_factor, flipped)
def _channels(b, more=()): h = f'pose.bones["{escape_identifier(b.name)}"]'; return [(h + p if p[:1] == '[' else f'{h}.{p}', i, b.name, [float(v)]) for p in ('location', _rot(b), 'scale', *more) for i, v in enumerate(_read(b, p)) if isinstance(v, (int, float))]
@op('poselib.create_pose_asset', 'POSE')
def _(pose_name='', asset_library_reference='LOCAL', catalog_path=''):
    if asset_library_reference not in ('LOCAL', ''): raise RuntimeError('not supported by Xen3D: poselib.create_pose_asset() into another library')
    o = _active(); s = _posed()
    if not s: clash('No bones selected')
    a = _data().actions.new(pose_name or o.name); slot = a.slots.new('OBJECT', o.name); old = curves_of(o)
    X.keys_bake(a, slot.identifier, [float(S.doc.frame)], [c for b in s for c in _channels(b, [p for n, p in old if n == b.name and p not in _TRS])], 'BEZIER'); a.use_fake_user = True
    if hasattr(a, 'asset_mark'): a.asset_mark()
    if catalog_path: print(f'xen3d: catalogues of assets are not kept ({catalog_path!r})')
@op('poselib.pose_asset_select_bones', 'POSE')
def _(select=True, flipped=False):
    n = {bone_of(p)[0] for p, *_x in X.curve_list(_asset({}))}
    for b in _active().pose.bones:
        if (flip(b.name) if flipped else b.name) in n: b.select = select
@op('poselib.asset_modify', 'POSE')
def _(mode='ADJUST'):
    a = _asset({}); s = _posed(); slot = _rigs.slot_of(a, _active()); f = a.frame_range[0]; have = {(p, i) for p, i, _g, q in X.curve_list(a) if q == slot}; names = {b.name for b in s}
    bag = next(b for b in a.layers[0].strips[0].channelbags if b.slot.identifier == slot)
    if mode in ('REPLACE', 'REMOVE'):
        for c in list(bag.fcurves):
            if mode == 'REPLACE' or bone_of(c.data_path)[0] in names: bag.fcurves.remove(c)
        if mode == 'REMOVE': return
    X.keys_bake(a, slot, [float(f)], [c for b in s for c in _channels(b) if mode != 'ADJUST' or (c[0], c[1]) in have], 'BEZIER')
@op('poselib.asset_delete')
def _(): _data().actions.remove(_asset({}))
@op('poselib.restore_previous_action')
def _(): raise RuntimeError('not supported by Xen3D: poselib.restore_previous_action()')
