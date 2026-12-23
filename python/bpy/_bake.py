"""Baking motion into plain keys: `nla.bake`, `anim_utils.bake_action`. All frames are evaluated at once, natively."""
import math
import _xen3d as X
from _xen3d_lazy import np
from mathutils import Matrix, Euler, Quaternion
from . import _state as S
from ._rna import wrap

BBONE = ('bbone_curveinx', 'bbone_curveinz', 'bbone_curveoutx', 'bbone_curveoutz', 'bbone_rollin', 'bbone_rollout', 'bbone_scalein', 'bbone_scaleout', 'bbone_easein', 'bbone_easeout')


def matrices(items, frames):
    """float64 array (frames, items, 4, 4) for items of (object, bone name or '', kind); see `_xen3d.matrices_over`."""
    S.fresh(); frames = [float(f) for f in frames]
    if not items or not frames: return np.zeros((len(frames), len(items), 4, 4))
    l = [(o._h, n, k) for o, n, k in items]
    if S.driver_namespace and X.has_drivers(S.doc):
        parts = []
        for f in frames: S.python_drivers(f); parts.append(X.matrices_over(items[0][0], l, [f]))
        S.python_drivers(); b = b''.join(p for p, _ in parts); said = dict.fromkeys(m for _, s in parts for m in s)
    else: b, said = X.matrices_over(items[0][0], l, frames)
    for m in said: print('xen3d:', m)
    return np.frombuffer(b, np.float64).reshape(len(frames), len(items), 4, 4)
def _turns(ms, mode, now):
    """Rotations of matrices in a rotation mode, each kept close to the one before."""
    out = []; last = now
    for m in ms:
        if mode == 'QUATERNION':
            q = m.to_quaternion(); q.make_compatible(last) if last is not None else None; out.append(list(q)); last = q
        elif mode == 'AXIS_ANGLE':
            a, t = m.to_quaternion().to_axis_angle()
            if last is not None and sum(x * y for x, y in zip(a, last)) < 0: a, t = -a, -t
            out.append([t, *a]); last = a
        else: e = m.to_euler(mode, last) if last is not None else m.to_euler(mode); out.append(list(e)); last = e
    return out
PATH = {'QUATERNION': 'rotation_quaternion', 'AXIS_ANGLE': 'rotation_axis_angle'}
def _channels(ms, x, head, group, channels):
    """(path, index, group, values) of location, rotation and scale."""
    from ._anim import _ensure_action
    l = [Matrix(m.tolist()) for m in ms]; out = []; add = lambda p, v: out.extend((head + p, i, group, [float(q[i]) for q in v]) for i in range(len(v[0])))
    if 'LOCATION' in channels: add('location', [m.to_translation() for m in l])
    if 'ROTATION' in channels: add(PATH.get(x.rotation_mode, 'rotation_euler'), _turns(l, x.rotation_mode, None))
    if 'SCALE' in channels: add('scale', [m.to_scale() for m in l])
    return out
def _custom(x): return [(k, v) for k, v in x.items() if k[:1] != '_' and (isinstance(v, (bool, int, float)) or hasattr(v, '__len__') and not isinstance(v, (str, dict)) and len(v) and all(isinstance(q, (int, float)) for q in v))]
def _tidy(frames, v, eps=1e-4):
    keep = [i for i in range(len(v)) if i in (0, len(v) - 1) or abs(v[i] - v[i - 1]) > eps or abs(v[i] - v[i + 1]) > eps]
    return [frames[i] for i in keep], [v[i] for i in keep]


def bake(objects, frames, pose=True, obj=False, only_selected=True, visual=False, clear_constraints=False, clear_parents=False, reuse=False, clean=False, channels=frozenset(('LOCATION', 'ROTATION', 'SCALE')), actions=None):
    """Keys on every frame for what the objects and their bones do there. Gives the actions, one an object."""
    from ._anim import _slot
    from .utils import escape_identifier
    frames = [float(f) for f in frames]; items, plan = [], []
    def value(o, path): items.append((o, path, 'value')); return len(items) - 1
    for o in objects:
        parts = []
        if pose and o.type == 'ARMATURE' and o.pose:
            for b in o.pose.bones:
                if only_selected and not b.bone.select: continue
                head = f'pose.bones["{escape_identifier(b.name)}"].'; items.append((o, b.name, 'local' if visual else 'basis')); parts.append((b, head, b.name, len(items) - 1, _extras(o, b, head, channels, value)))
        if obj:
            items.append((o, '', 'world' if visual else 'basis')); at = len(items) - 1; up = None
            if visual and not clear_parents and o.parent is not None: items.append((o.parent, o.parent_bone if o.parent_type == 'BONE' else '', 'pose')); up = len(items) - 1
            parts.append((o, '', 'Action Bake', (at, up), _extras(o, o, '', channels, value)))
        plan.append((o, parts))
    n = sum(len(p) for _, p in plan)
    if not n: return []
    M = matrices(items, frames); made = []
    for k, (o, parts) in enumerate(plan):
        if not parts: made.append(None); continue
        curves = []
        for x, head, group, at, extra in parts:
            if isinstance(at, tuple):
                ms = M[:, at[0]]
                if at[1] is not None: ms = np.linalg.inv(M[:, at[1]] if not (o.parent_type == 'BONE') else _tail(o, M[:, at[1]], frames)) @ ms
            else: ms = M[:, at]
            curves += _channels(ms, x, head, group, channels); curves += [(p, i, group, M[:, c, 0, 0].tolist()) for p, i, c in extra]
        d = o.animation_data_create(); act = actions[k] if actions else None
        if act is None: act = d.action if reuse and d.action is not None else wrap(o._doc, o._doc.create('Action', 'Action'))
        if d.action != act: d.action = act
        slot = d.action_slot
        if slot is None: slot = next((s for s in act.slots if s.identifier == _slot(o)), None) or act.slots.new('OBJECT', o.name); d.action_slot = slot
        if clean:
            for p, i, g, v in curves: f, v = _tidy(frames, v); X.keys_bake(act, slot.identifier, f, [(p, i, g, v)], 'LINEAR')
        else: X.keys_bake(act, slot.identifier, frames, curves, 'LINEAR')
        made.append(act)
        if clear_constraints:
            for x, *_ in parts: [x.constraints.remove(c) for c in list(x.constraints)]
        if clear_parents and obj: o.parent = None; o.matrix_parent_inverse = Matrix()
    S.touch(); return made
def _tail(o, poses, frames):
    """Where children of a bone hang: its tail, in the world."""
    w = matrices([(o.parent, '', 'world')], frames)[:, 0]; l = o.parent.data.bones[o.parent_bone].length; m = w @ poses; m[:, :3, 3] += m[:, :3, 1] * l; return m
def _extras(o, x, head, channels, value):
    out = []
    if 'BBONE' in channels and head and x.bone.bbone_segments > 1: out += [(head + p, 0, value(o, head + p)) for p in BBONE if not hasattr(getattr(x, p), '__len__')] + [(head + p, i, value(o, f'{head}{p}[{i}]')) for p in BBONE if hasattr(getattr(x, p), '__len__') for i in range(3)]
    if 'PROPS' in channels:
        for k, v in _custom(x):
            p = f'{head[:-1]}["{k}"]'; out += [(p, i, value(o, f'{p}[{i}]')) for i in range(len(v))] if hasattr(v, '__len__') else [(p, 0, value(o, p))]
    return out
