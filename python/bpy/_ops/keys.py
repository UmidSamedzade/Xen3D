"""Operators of the graph and action editors: they work on the keys of the animation that the selected objects have.
Curves that are locked keep their keys; in the graph editor hidden curves are left alone too."""
from .base import *
from .. import _anim
from .._rna import sub

L, C_, R = 1, 2, 4
KINDS = ['KEYFRAME', 'BREAKDOWN', 'MOVING_HOLD', 'EXTREME', 'JITTER', 'GENERATED']


# ---- what is edited ----
def owners(objects=None):
    """Datablocks whose animation the editors show: the selected objects, what they use, the scene and its world."""
    from .._scene import context
    out, seen = [], set()
    def take(x):
        if x is None: return
        k = (type(x).__name__, getattr(x, '_h', None), repr(getattr(x, '_l', '')))
        if k in seen: return
        seen.add(k); out.append(x)
    sel = list(_sel()) if objects is None else list(objects); a = _active()
    if objects is None and a is not None and a not in sel: sel.append(a)
    for o in sel:
        take(o); d = o.data; take(d)
        if d is not None and getattr(d, 'shape_keys', None) is not None: take(d.shape_keys)
        for s in getattr(o, 'material_slots', ()):
            m = s.material
            if m is not None: take(m); take(m.node_tree)
        for m in getattr(o, 'modifiers', ()):
            if m.type == 'NODES' and m.node_group is not None: take(m.node_group)
    if objects is None:
        s = context.scene; take(s); take(s.world)
        if s.world is not None: take(s.world.node_tree)
    return out
class Curve:
    """One curve with its keys taken out as lists: point, left and right handle, interpolation, easing, handle types, selection, kind, extras."""
    __slots__ = ('fc', 'k', 'owner', 'path', 'index', 'old')
    def __init__(self, fc, owner, path, index): self.fc = fc; self.owner = owner; self.path = path; self.index = index; self.old = None; self.k = [list(x) for x in X.curve_keys(fc)]
    def save(self, update=True): X.curve_keys(self.fc, [tuple(x) for x in self.k], update)
    def at(self, frames, keys_only=False): return X.curve_sample(self.fc, [float(x) for x in frames], keys_only)
    def runs(self):
        """Stretches of selected keys side by side, as (first, last + 1)."""
        out = []; n = len(self.k); i = 0
        while i < n:
            if not self.k[i][7] & C_: i += 1; continue
            j = i
            while j < n and self.k[j][7] & C_: j += 1
            out.append((i, j)); i = j
        return out
    def default(self):
        try: v = self.owner.path_resolve(self.path)
        except (ValueError, KeyError, IndexError, AttributeError): return 0.0
        head, _, last = self.path.rpartition('.'); o = self.owner.path_resolve(head) if head else self.owner; p = getattr(getattr(o, 'bl_rna', None), 'properties', {}); p = p.get(last) if hasattr(p, 'get') else None
        if p is None: return 0.0
        d = p.default_array if getattr(p, 'is_array', False) else p.default
        return float(d[self.index]) if hasattr(d, '__len__') and not isinstance(d, str) else float(d) if isinstance(d, (int, float)) else 0.0
def raw(graph=True, objects=None, drivers=False):
    """(curve, owner, path, index) of every curve in view."""
    from .. import _rigs
    out = []; seen = set(); pose = {}
    for o in owners(objects):
        h, slot = _anim.anim_action(o) if hasattr(o, 'animation_data') else (None, '')
        if h is None or not slot or (h, slot) in seen: continue
        seen.add((h, slot)); a = wrap(S.doc, h); bones = {b.name: b.bone.select for b in o.pose.bones} if getattr(o, 'type', '') == 'ARMATURE' and o.pose else {}
        for i, (path, k, _g, s) in enumerate(X.curve_list(a)):
            if s != slot: continue
            if bones and graph:
                n, _ = _rigs.bone_of(path)
                if n in bones and not bones[n] and S.mode == 'POSE': continue
            f = sub(cls('FCurve'), a, ('fc', i), _a=a)
            if f.lock or graph and f.hide: continue
            out.append((f, o, path, k))
    return out
def curves(graph=True, objects=None): return [Curve(*c) for c in raw(graph, objects)]
def shift(k, dt=0.0, dv=0.0): k[0] = (k[0][0] + dt, k[0][1] + dv); k[1] = (k[1][0] + dt, k[1][1] + dv); k[2] = (k[2][0] + dt, k[2][1] + dv)
def put(k, v): shift(k, 0.0, v - k[0][1])
def merge(c):
    """Keys moved onto one frame: the selected ones become their mean, others give way."""
    c.k.sort(key=lambda k: k[0][0]); out = []; i = 0
    while i < len(c.k):
        j = i + 1
        while j < len(c.k) and c.k[j][0][0] - c.k[i][0][0] < .01: j += 1
        g = c.k[i:j]; s = [k for k in g if k[7] & C_]
        if len(g) > 1 and s: m = s[-1]; put(m, sum(k[0][1] for k in s) / len(s)); out.append(m)
        else: out += g
        i = j
    c.k = out
def clash(n): raise RuntimeError(f'Error: {n}')
def fps(): from .._scene import context; r = context.scene.render; return r.fps / r.fps_base
def now(): return S.doc.frame
def marks(): from .._scene import context; return [m.frame for m in context.scene.timeline_markers]
def group_marks(): from .._scene import context; return [m.frame for m in context.scene.timeline_markers if m.select]


def both(name, action=True, graph=True):
    """One implementation for both editors; it learns which one it runs in."""
    def deco(f):
        for g in ([True] if graph else []) + ([False] if action else []):
            def run(*, _g=g, **kw): r = f(_g, **kw); S.touch(); return r
            op(('graph.' if g else 'action.') + name)(run)
        return f
    return deco


# ---- types ----
@both('interpolation_type')
def _(g, type='CONSTANT'):
    for c in curves(g):
        for k in c.k:
            if k[7] & C_: k[3] = type
        c.save()
@both('easing_type')
def _(g, type='AUTO'):
    for c in curves(g):
        for k in c.k:
            if k[7] & C_: k[4] = type
        c.save()
@both('handle_type')
def _(g, type='FREE'):
    for c in curves(g):
        for k in c.k:
            # In the action editor, and with the key itself selected, both sides change.
            if k[7] & (C_ | L) if g else k[7] & C_: k[5] = type
            if k[7] & (C_ | R) if g else k[7] & C_: k[6] = type
        c.save()
@op('action.keyframe_type')
def _(type='KEYFRAME'):
    for c in curves(False):
        for k in c.k:
            if k[7] & C_: k[8] = KINDS.index(type)
        c.save(False)
@both('extrapolation_type')
def _(g, type='CONSTANT'):
    for f, *_ in raw(g):
        if g and not f.select: continue
        m = [x for x in f.modifiers if x.type == 'CYCLES']
        if type == 'MAKE_CYCLIC':
            if not m: f.modifiers.new('CYCLES')
        elif type == 'CLEAR_CYCLIC': [f.modifiers.remove(x) for x in m]
        else: f.extrapolation = type
        X.curve_update(f)


# ---- moving ----
@both('snap')
def _(g, type='CFRA'):
    f = fps(); t = now(); ms = marks()
    def frame(x):
        if type == 'CFRA': return float(t)
        if type == 'NEAREST_FRAME': return math.floor(x + .5)
        if type == 'NEAREST_SECOND': return math.floor(x / f + .5) * f
        return float(min(ms, key=lambda m: abs(m - x))) if ms else x
    for c in curves(g):
        for k in c.k:
            if not k[7] & C_: continue
            if type == 'VALUE': put(k, S.__dict__.get('cursor_value', 0.0))
            elif type == 'HORIZONTAL':
                k[1] = (k[1][0], k[0][1]); k[2] = (k[2][0], k[0][1]); k[5], k[6] = ['ALIGNED' if x in ('AUTO', 'AUTO_CLAMPED', 'VECTOR') else x for x in k[5:7]]
            else: shift(k, frame(k[0][0]) - k[0][0])
        if type == 'NEAREST_MARKER' and not ms: continue
        merge(c); c.save()
@both('mirror')
def _(g, type='CFRA'):
    ms = group_marks()
    if type == 'MARKER' and not ms: return DONE
    axis = {'CFRA': now(), 'MARKER': ms[0] if ms else 0, 'YAXIS': 0.0}.get(type); v = S.__dict__.get('cursor_value', 0.0) if type == 'VALUE' else 0.0
    for c in curves(g):
        for k in c.k:
            if not k[7] & C_: continue
            if axis is not None: k[0], k[1], k[2] = [(2 * axis - k[i][0], k[i][1]) for i in (0, 2, 1)]; k[5], k[6] = k[6], k[5]
            else: k[0], k[1], k[2] = [(k[i][0], 2 * v - k[i][1]) for i in range(3)]
        merge(c); c.save()


# ---- selecting ----
def choose(c, f):
    for k in c.k: k[7] = 7 if f(k) else 0
    c.save(False)
@both('select_all')
def _(g, action='TOGGLE'):
    l = curves(g)
    if action == 'TOGGLE': action = 'DESELECT' if any(k[7] & (7 if g else C_) for c in l for k in c.k) else 'SELECT'
    for c in l:
        choose(c, (lambda k: not k[7] & C_) if action == 'INVERT' else (lambda k: action == 'SELECT'))
        if g: c.fc.select = any(k[7] for k in c.k) if action == 'INVERT' else action == 'SELECT'
@both('select_column')
def _(g, mode='KEYS'):
    l = curves(g); t = now(); m = group_marks()
    if mode == 'MARKERS_BETWEEN':
        lo, hi = (min(m), max(m)) if m else (0, 0)
        for c in l: choose(c, lambda k: k[7] & C_ or lo <= k[0][0] <= hi)
        return
    frames = {round(k[0][0], 2) for c in l for k in c.k if k[7] & C_} if mode == 'KEYS' else {float(t)} if mode == 'CFRA' else {float(x) for x in m}
    for c in l: choose(c, lambda k: (mode == 'KEYS' and k[7] & C_) or any(abs(k[0][0] - x) < .01 for x in frames) if len(frames) < 8 else round(k[0][0], 2) in frames)
@both('select_leftright')
def _(g, mode='CHECK', extend=False):
    if mode == 'CHECK': return NO
    t = now()
    for c in curves(g): choose(c, lambda k: extend and k[7] & C_ or (k[0][0] < t + .1 if mode == 'LEFT' else k[0][0] > t - .1))
@both('select_more')
def _(g):
    for c in curves(g): s = [k[7] & C_ for k in c.k]; [k.__setitem__(7, 7 if any(s[max(i - 1, 0):i + 2]) else 0) for i, k in enumerate(c.k)]; c.save(False)
@both('select_less')
def _(g):
    for c in curves(g): s = [bool(k[7] & C_) for k in c.k]; n = len(s); [k.__setitem__(7, 7 if s[i] and (i == 0 or s[i - 1]) and (i == n - 1 or s[i + 1]) else 0) for i, k in enumerate(c.k)]; c.save(False)
@both('select_linked')
def _(g):
    for c in curves(g):
        if any(k[7] for k in c.k): choose(c, lambda k: True)
@op('action.select_by_type')
def _(type='KEYFRAME', extend=False):
    for c in curves(False): choose(c, lambda k: k[8] == KINDS.index(type) or extend and k[7])
@op('graph.select_key_handles')
def _(left_handle_action='SELECT', right_handle_action='SELECT', key_action='KEEP'):
    for c in curves():
        for k in c.k:
            if not k[7]: continue
            for bit, a in ((L, left_handle_action), (R, right_handle_action), (C_, key_action)):
                if a != 'KEEP': k[7] = k[7] | bit if a == 'SELECT' else k[7] & ~bit
        c.save(False)
@op('graph.hide')
def _(unselected=False):
    for f, *_ in raw():
        if f.select != unselected: f.hide = True; f.select = False
@op('graph.reveal')
def _(select=True):
    for f, *_ in raw(False):
        if f.hide: f.hide = False; f.select = select


# ---- adding and taking away ----
@both('delete')
def _(g, confirm=True):
    for c in curves(g): n = len(c.k); c.k = [k for k in c.k if not k[7] & C_]; emptied(c) if n and not c.k else c.save() if len(c.k) != n else None
def emptied(c):
    """A curve without keys and modifiers goes away."""
    c.save()
    if not len(c.fc.modifiers):
        a = c.fc._a; slot = X.curve_list(a)[X.place_of(c.fc)[1]][3]
        for b in a.layers[0].strips[0].channelbags if len(a.layers) else ():
            if b.slot.identifier == slot: b.fcurves.remove(c.fc); return
@both('duplicate')
def _(g, mode='DUPLICATE', **_kw):
    for c in curves(g):
        out = []
        for k in c.k:
            if k[7] & C_: n = list(k); k[7] = 0; out += [k, n]
            else: out.append(k)
        c.k = out; c.save(False)
@both('duplicate_move')
def _(g, **kw):
    t = kw.get('TRANSFORM_OT_transform') or kw.get('TRANSFORM_OT_translate') or {}; v = t.get('value', (0, 0, 0, 0)); _impl[('graph' if g else 'action') + '.duplicate']()
    for c in curves(g):
        for k in c.k:
            if k[7] & C_: shift(k, v[0], v[1] if g else 0.0)
        merge(c); c.save()
@both('keyframe_insert')
def _(g, type='ALL'):
    t = float(now())
    for f, o, path, i in raw(g):
        if type == 'SEL' and not f.select or type == 'CURSOR_ACTIVE': continue
        if type == 'GROUP' and not (f.group is not None and f.group.select): continue
        for k in f.keyframe_points: k.select_control_point = k.select_left_handle = k.select_right_handle = False
        k = f.keyframe_points.insert(t, f.evaluate(t)); k.select_control_point = k.select_left_handle = k.select_right_handle = True; f.update()
@op('graph.click_insert')
def _(frame=1.0, value=1.0, extend=False):
    l = [f for f, *_ in raw() if f.active] or [f for f, *_ in raw() if f.select]
    if not l: return NO
    f = l[0]
    if not extend:
        for c in curves(): choose(c, lambda k: False)
    k = f.keyframe_points.insert(frame, value); k.select_control_point = k.select_left_handle = k.select_right_handle = True; f.update(); S.touch()
def tidy(c, eps, channels=False):
    """Drops keys that repeat the value before and after them."""
    if len(c.k) < 2:
        if channels and len(c.k) == 1 and not len(c.fc.modifiers) and abs(c.k[0][0][1] - c.default()) < eps: c.k = []
        return
    old = c.k; out = [old[0]]
    for i, k in enumerate(old[1:], 1):
        last = out[-1]
        if not k[7] & C_: out.append(k); continue
        if k[0][0] - last[0][0] < 1e-6 and k[0][0] == last[0][0]: out[-1] = k if i == len(old) - 1 else last; continue
        same = abs(k[0][1] - last[0][1]) < eps
        if i == len(old) - 1:
            if not same or not channels and len(out) == 0: out.append(k)
        elif not (same and abs(old[i + 1][0][1] - k[0][1]) < eps): out.append(k)
    c.k = out
    if channels and len(out) == 1: tidy(c, eps, True)
@both('clean')
def _(g, threshold=.001, channels=False):
    for c in curves(g):
        n = len(c.k); tidy(c, threshold, channels)
        if not c.k and n: emptied(c)
        elif len(c.k) != n: c.save()
@both('bake_keys')
def _(g):
    """A key on every frame between selected ones."""
    for c in curves(g):
        t = []; add = []
        for i, j in c.runs():
            for a, b in zip(c.k[i:j], c.k[i + 1:j]): t += [float(x) for x in range(int(a[0][0]) + 1, math.ceil(b[0][0] - .01)) if x - a[0][0] > .01]
        if not t: continue
        for x, v in zip(t, c.at(t, True)): k = list(_anim.plain_key(x, v)); k[7] = 7; k[8] = 1; add.append(k)
        c.k = sorted(c.k + add, key=lambda k: k[0][0]); c.save()
@op('graph.keys_to_samples')
def _():
    from .._scene import context
    s = context.scene
    for f, *_ in raw():
        if f.select and len(f.keyframe_points): f.convert_to_samples(s.frame_start, s.frame_end)
@op('graph.samples_to_keys')
def _():
    for f, *_ in raw():
        n = len(f.sampled_points)
        if f.select and n:
            a = f.sampled_points[0].co[0]; f.convert_to_keyframes(a, f.sampled_points[n - 1].co[0])
            c = X.curve_keys(f); X.curve_keys(f, [(*k[:7], 7, *k[8:]) for k in c])


# ---- copying ----
@both('copy')
def _(g):
    l = []; bones = _bone_names()
    for c in curves(g):
        s = [list(k) for k in c.k if k[7] & C_]
        if s: l.append((_id_kind(c.owner), getattr(c.owner, 'name', ''), c.path, c.index, s))
    if not l: clash('No keyframes copied to the internal clipboard')
    f = [k[0][0] for x in l for k in x[4]]; S.keys_copied = {'curves': l, 'first': min(f), 'last': max(f), 'frame': now()}
def _bone_names(): return None
def _id_kind(o): return _anim.id_type(o)
@both('paste')
def _(g, offset='START', value_offset='NONE', merge='MIX', flipped=False):
    from .._rigs import flip
    b = S.__dict__.get('keys_copied')
    if not b: clash('No data in the internal clipboard to paste')
    dt = {'START': now() - b['first'], 'END': now() - b['last'], 'RELATIVE': now() - b['frame'], 'NONE': 0.0}[offset]; to = curves(g); one = len(b['curves']) == 1; used = 0; wide = (b['first'] + dt, b['last'] + dt)
    if any(c.fc.select for c in to) and g: to = [c for c in to if c.fc.select]
    def name(p): from .._rigs import bone_of; n, _ = bone_of(p); return p.replace(f'["{n}"]', f'["{flip(n)}"]', 1) if n and flipped else p
    for c in to:
        # The same property on the same datablock, else on another; with one copied curve any will do.
        m = [x for x in b['curves'] if name(x[2]) == c.path and x[3] == c.index]; m = [x for x in m if x[1] == getattr(c.owner, 'name', '')] or m or (b['curves'] if one else [])
        for k in c.k: k[7] = 0
        if not m: c.save(False); continue
        used += 1; new = [list(k) for k in m[0][4]]; mirror = flipped and _turns(c.path, c.index); dv = 0.0
        for k in new:
            shift(k, dt); k[7] = 7
            if mirror: k[0], k[1], k[2] = [(p[0], -p[1]) for p in k[:3]]
        if value_offset == 'CURSOR_VALUE': dv = S.__dict__.get('cursor_value', 0.0) - new[0][0][1]
        elif value_offset == 'CURRENT_FRAME': dv = c.at([now()])[0] - new[0][0][1]
        elif value_offset == 'LEFT_KEY': l = [k for k in c.k if k[0][0] <= new[0][0][0]]; dv = l[-1][0][1] - new[0][0][1] if l else 0.0
        elif value_offset == 'RIGHT_KEY': l = [k for k in c.k if k[0][0] >= new[-1][0][0]] if offset == 'END' else [k for k in c.k if k[0][0] >= now()]; dv = l[0][0][1] - new[-1][0][1] if l else 0.0
        for k in new: shift(k, 0.0, dv)
        lo, hi = wide if merge == 'OVER_RANGE_ALL' else (new[0][0][0], new[-1][0][0]); f = [k[0][0] for k in new]
        if merge == 'OVER_ALL': c.k = []
        elif merge != 'MIX': c.k = [k for k in c.k if not lo - .01 < k[0][0] < hi + .01]
        have = {round(x, 2) for x in f}; c.k = sorted([k for k in c.k if round(k[0][0], 2) not in have] + new, key=lambda k: k[0][0]); c.save()
    if not used: clash('No selected F-Curves to paste into')
def _turns(path, i):
    """Whether a channel changes its sign when the pose is mirrored."""
    p = path.rpartition('.')[2]; return p == 'location' and i == 0 or p == 'rotation_quaternion' and i in (2, 3) or p == 'rotation_euler' and i in (1, 2) or p == 'rotation_axis_angle' and i in (2, 3)


# ---- shaping ----
def sides(c, i, j):
    """The keys before and after a stretch, or its own ends."""
    return c.k[i - 1][0] if i else c.k[i][0], c.k[j][0] if j < len(c.k) else c.k[j - 1][0]
def slider(name, **defaults):
    """An operator that gives every key of every selected stretch a new value: f(curve, i, j, left, right, **options) returns them."""
    def deco(f):
        def run(**kw):
            for c in curves():
                new = []
                for i, j in c.runs(): v = f(c, i, j, *sides(c, i, j), **{**defaults, **kw}); new += zip(range(i, j), v) if v is not None else ()
                if new: [put(c.k[i], v) for i, v in new]; c.save()
            S.touch()
        op('graph.' + name)(run); return f
    return deco
def vals(c, i, j): return [k[0][1] for k in c.k[i:j]]
def curve_s(t): return t / math.sqrt(1 + t * t)
@slider('breakdown', factor=0.0)
def _(c, i, j, a, b, factor): t = (factor + 1) / 2; return [a[1] + (b[1] - a[1]) * t] * (j - i)
@slider('blend_to_neighbor', factor=0.0)
def _(c, i, j, a, b, factor): g = (b if factor > 0 else a)[1]; return [v + abs(factor) * (g - v) for v in vals(c, i, j)]
@slider('blend_to_default', factor=0.0)
def _(c, i, j, a, b, factor): d = c.default(); return [v + factor * (d - v) for v in vals(c, i, j)]
@slider('blend_offset', factor=0.0)
def _(c, i, j, a, b, factor): v = vals(c, i, j); d = abs(factor) * (b[1] - v[-1] if factor > 0 else a[1] - v[0]); return [x + d for x in v]
@slider('ease', factor=0.0, sharpness=2.0)
def _(c, i, j, a, b, factor, sharpness):
    w = b[0] - a[0]; lo, hi = curve_s(sharpness * (factor - 1)), curve_s(sharpness * (factor + 1))
    if w == 0 or hi == lo: return None
    return [a[1] + (b[1] - a[1]) * (curve_s(sharpness * (2 * (k[0][0] - a[0]) / w - 1 + factor)) - lo) / (hi - lo) for k in c.k[i:j]]
@slider('blend_to_ease', factor=0.0)
def _(c, i, j, a, b, factor):
    w = b[0] - a[0]
    if w == 0: return None
    e = lambda u: u ** 3 / (1 + 3 * (1 - u) ** 2); out = []
    for k in c.k[i:j]: u = (k[0][0] - a[0]) / w; t = 1 - e(1 - u) if factor > 0 else e(u); out.append(k[0][1] + abs(factor) * (a[1] + (b[1] - a[1]) * t - k[0][1]))
    return out
@slider('match_slope', factor=0.0)
def _(c, i, j, a, b, factor):
    if factor > 0:
        if j + 1 >= len(c.k): return None
        p, q = c.k[j][0], c.k[j + 1][0]
    else:
        if i < 2: return None
        p, q = c.k[i - 1][0], c.k[i - 2][0]
    if q[0] == p[0]: return None
    s = (q[1] - p[1]) / (q[0] - p[0]); return [k[0][1] + abs(factor) * (p[1] + (k[0][0] - p[0]) * s - k[0][1]) for k in c.k[i:j]]
@slider('shear', factor=0.0, direction='FROM_LEFT')
def _(c, i, j, a, b, factor, direction):
    w = b[0] - a[0]
    if w == 0: return None
    s = (b[1] - a[1]) / w; return [k[0][1] + factor * s * (k[0][0] - a[0] if direction == 'FROM_LEFT' else b[0] - k[0][0]) for k in c.k[i:j]]
@slider('push_pull', factor=1.0)
def _(c, i, j, a, b, factor):
    w = b[0] - a[0]
    if w == 0: return None
    l = lambda x: a[1] + (b[1] - a[1]) * (x - a[0]) / w; return [l(k[0][0]) + (k[0][1] - l(k[0][0])) * factor for k in c.k[i:j]]
@slider('scale_average', factor=1.0)
def _(c, i, j, a, b, factor): v = vals(c, i, j); m = sum(v) / len(v); return [m + (x - m) * factor for x in v]
@slider('scale_from_neighbor', factor=0.0, anchor='LEFT')
def _(c, i, j, a, b, factor, anchor): r = (a if anchor == 'LEFT' else b)[1]; return [r + (v - r) * factor for v in vals(c, i, j)]
@slider('time_offset', frame_offset=0.0)
def _(c, i, j, a, b, frame_offset):
    p, q = c.k[0][0], c.k[-1][0]; w = q[0] - p[0]
    if w <= 0: return None
    # Past the ends the curve goes on from the other end.
    t = [k[0][0] + frame_offset - p[0] for k in c.k[i:j]]; n = [math.floor(x / w) if x < 0 or x > w else 0 for x in t]; return [v + r * (q[1] - p[1]) for v, r in zip(c.at([p[0] + x - r * w for x, r in zip(t, n)], True), n)]
@slider('smooth')
def _(c, i, j, a, b):
    v = np.array(vals(c, i, j)); n = len(v)
    if n < 3: return None
    e = np.r_[v[0], v[0], v, v[-1], v[-1]]; r = e[:-4] / 6 + e[1:-3] / 4 + e[2:-2] / 6 + e[3:-1] / 4 + e[4:] / 6; r[0] = v[0]; r[-1] = v[-1]; return r.tolist()
@slider('gaussian_smooth', factor=1.0, sigma=.33, filter_width=6)
def _(c, i, j, a, b, factor, sigma, filter_width):
    s = np.arange(-filter_width, filter_width + 1); w = np.exp(-(s / filter_width / sigma) ** 2 / 2); w /= w.sum(); x = np.array([k[0][0] for k in c.k[i:j]]); v = np.array(vals(c, i, j))
    y = np.array(c.at((x[:, None] + s).ravel(), True)).reshape(len(x), -1) @ w; return (v + (y - v) * factor).tolist()
@slider('butterworth_smooth', cutoff_frequency=3.0, filter_order=4, samples_per_frame=1, blend=1.0, blend_in_out=1)
def _(c, i, j, a, b, cutoff_frequency, filter_order, samples_per_frame, blend, blend_in_out):
    if blend_in_out > 1: raise RuntimeError('not supported by Xen3D: graph.butterworth_smooth(blend_in_out=...) above 1')
    x0, x1 = c.k[i][0][0], c.k[j - 1][0][0]; rate = fps() * samples_per_frame
    if x1 <= x0: return None
    if cutoff_frequency >= rate / 2: clash(f'Cutoff frequency {cutoff_frequency} is not below half the sample rate of {rate}')
    n = int((x1 - x0) * samples_per_frame) + 1; y = np.array(c.at([x0 + q / samples_per_frame for q in range(n)], True)); q = math.tan(math.pi * cutoff_frequency / rate); q2 = q * q; pad = int(rate / cutoff_frequency * 12)
    y = np.r_[np.full(pad, y[0]), y, np.full(pad, y[-1])].tolist()
    for _pass in range(2):  # forwards and backwards: no shift in time
        for s in range(filter_order):
            r = math.sin(math.pi * (2 * s + 1) / (4 * filter_order)); d = q2 + 2 * q * r + 1; g, d1, d2 = q2 / d, 2 * (1 - q2) / d, -(q2 - 2 * q * r + 1) / d; w1 = w2 = y[0] / (1 - d1 - d2)
            for m, v in enumerate(y): w0 = v + d1 * w1 + d2 * w2; y[m] = g * (w0 + 2 * w1 + w2); w2 = w1; w1 = w0
        y.reverse()
    y = y[pad:pad + n]; out = []
    for k in c.k[i:j]: f = (k[0][0] - x0) * samples_per_frame; m = min(int(f), n - 1); v = y[m] + (y[min(m + 1, n - 1)] - y[m]) * (f - m); out.append(k[0][1] + (v - k[0][1]) * blend)
    out[0] = c.k[i][0][1]; out[-1] = c.k[j - 1][0][1]; return out
@op('graph.decimate')
def _(mode='RATIO', factor=1 / 3, remove_error_margin=0.0):
    for c in curves():
        for i, j in reversed(c.runs()):
            # The keys around the selected ones hold the curve's ends.
            a, b = max(i - 1, 0), min(j + 1, len(c.k)); most = int((j - i) * factor + 1e-6) if mode == 'RATIO' else b - a
            if b - a < 3: continue
            new = []
            for at, hl, hr in X.keys_decimate([tuple(p for q in k[:3] for p in q) for k in c.k[a:b]], most, remove_error_margin if mode == 'ERROR' else math.inf):
                k = c.k[a + at]
                if math.dist(hl, k[1]) > 1e-5 or math.dist(hr, k[2]) > 1e-5: k[1], k[2] = hl, hr; k[5], k[6] = [t if t == 'FREE' else 'ALIGNED' for t in k[5:7]]
                new.append(k)
            c.k[a:b] = new
        c.save()
    S.touch()
@op('graph.equalize_handles')
def _(side='LEFT', handle_length=5.0, flatten=False):
    for c in curves():
        for k in c.k:
            if not k[7] & C_: continue
            for s, h in ((1, 'LEFT'), (2, 'RIGHT')):
                if side not in (h, 'BOTH'): continue
                p, q = k[0], k[s]; d = (q[0] - p[0], 0.0 if flatten else q[1] - p[1]); l = math.hypot(*d) or 1.0
                if flatten: d = (-1.0 if s == 1 else 1.0, 0.0); l = 1.0
                k[s] = (p[0] + d[0] / l * handle_length, p[1] + d[1] / l * handle_length)
            if k[5] in ('AUTO', 'AUTO_CLAMPED', 'VECTOR'): k[5] = 'ALIGNED'
            if k[6] in ('AUTO', 'AUTO_CLAMPED', 'VECTOR'): k[6] = 'ALIGNED'
        c.save()
    S.touch()
@op('graph.euler_filter')
def _():
    """Takes out jumps of whole turns in Euler angles."""
    g = {}
    for c in curves():
        if c.path.rpartition('.')[2] in ('rotation_euler', 'delta_rotation_euler'): g.setdefault((repr(c.owner), c.path), {})[c.index] = c
    if not g: raise RuntimeError('Error: No Euler Rotation F-Curves to fix up')
    pi = math.pi; done = 0
    for l in g.values():
        if len(l) == 3 and len({tuple(round(k[0][0], 4) for k in c.k) for c in l.values()}) == 1:
            last = None
            for q in zip(*(l[i].k for i in range(3))):
                e = [k[0][1] for k in q]
                if last is not None:
                    turn = lambda x: [a + 2 * pi * round((b - a) / (2 * pi)) for a, b in zip(x, last)]; a = turn(e); b = turn([e[0] + pi, pi - e[1], e[2] + pi]); e = min((a, b), key=lambda x: sum(abs(p - r) for p, r in zip(x, last)))
                    for k, v in zip(q, e): put(k, v)
                last = e
        else:
            for c in l.values():
                for a, b in zip(c.k, c.k[1:]): put(b, b[0][1] + 2 * pi * round((a[0][1] - b[0][1]) / (2 * pi)))
        for c in l.values(): c.save(); done += 1
    S.touch()


# ---- time ----
@both('frame_jump')
def _(g):
    f = [k[0][0] for c in curves(g) for k in c.k if k[7] & C_]
    if not f: return NO
    from .._scene import context
    context.scene.frame_set(int(math.floor(sum(f) / len(f) + .5)))
@op('graph.keyframe_jump')
def _(next=True):
    from .._scene import context
    t = now(); f = [k[0][0] for c in curves() for k in c.k if (k[0][0] > t + .01 if next else k[0][0] < t - .01)]
    if not f: return NO
    context.scene.frame_set(int(min(f) if next else max(f)))
@op('graph.cursor_set')
def _(frame=0.0, value=0.0):
    from .._scene import context
    S.cursor_value = value; context.scene.frame_set(int(math.floor(frame)), subframe=frame % 1)
@op('graph.snap_cursor_value')
def _():
    v = [k[0][1] for c in curves() for k in c.k if k[7] & C_]
    if not v: return NO
    S.cursor_value = sum(v) / len(v)
@both('previewrange_set')
def _(g):
    from .._scene import context
    f = [k[0][0] for c in curves(g) for k in c.k]
    if not f: return NO
    s = context.scene; s.use_preview_range = True; s.frame_preview_start = int(math.floor(min(f) + .5)); s.frame_preview_end = int(math.floor(max(f) + .5))


# ---- modifiers and drivers ----
def _mods(only): return [f for f, *_ in raw() if f.select and (not only or f.active)]
@op('graph.fmodifier_add')
def _(type='NULL', only_active=False):
    for f in _mods(only_active):
        try: f.modifiers.new(type)
        except RuntimeError as e: raise RuntimeError(f'Error: Modifier could not be added ({e})') from None
    S.touch()
@op('graph.fmodifier_delete')
def _(mode='ALL', type='GENERATOR'):
    for f in _mods(False):
        for m in reversed(list(f.modifiers)[:1] if mode == 'FIRST' else [m for m in f.modifiers if mode == 'ALL' or m.type == type]): f.modifiers.remove(m)
    S.touch()
def _get(f): return json.loads(X.modifiers_json(f))
def copy_mods(l):
    if not l: clash('No F-Modifiers available to be copied')
    S.modifiers_copied = l
def paste_mods(f, replace):
    l = S.__dict__.get('modifiers_copied')
    if not l: clash('No F-Modifiers to paste')
    X.modifiers_json(f, json.dumps(([] if replace else _get(f)) + l))
@op('graph.fmodifier_copy')
def _(): l = [f for f in _mods(False) if len(f.modifiers)]; copy_mods(_get(next((f for f in l if f.active), l[0])) if l else [])
@op('graph.fmodifier_paste')
def _(only_active=False, replace=False): [paste_mods(f, replace) for f in _mods(only_active)]; S.touch()
def _driven(): return [d for o in owners() if hasattr(o, 'animation_data') and o.animation_data for d in o.animation_data.drivers]
@op('graph.driver_delete_invalid')
def _():
    for o in owners():
        a = o.animation_data if hasattr(o, 'animation_data') else None
        for d in reversed(list(a.drivers) if a else []):
            try: o.path_resolve(d.data_path)
            except (ValueError, KeyError, IndexError, AttributeError): a.drivers.remove(d)
    S.touch()


# ---- the action ----
def _assigned():
    o = _active(); a = o.animation_data if o is not None else None
    if a is None or a.action is None: raise RuntimeError('Operator failed, context is incorrect (the active object has no action)')
    return o, a
@op('action.new', 'ACTIVE')
def _():
    o = _active(); a = o.animation_data_create(); old = a.action; n = old.copy() if old is not None else _data().actions.new('Action'); a.action = n
    if old is None: n.slots.new('OBJECT', o.name); a.action_slot = n.slots[0]
    n.use_fake_user = True
def stash(o, a, name='[Action Stash]'):
    """The action goes to a muted track at the bottom, where it is kept and moves nothing."""
    act = a.action; slot = a.action_slot
    if any(s.action == act and s.action_slot == slot for t in a.nla_tracks if t.mute for s in t.strips): return
    t = a.nla_tracks.new(prev=None); s = t.strips.new(act.name, int(act.frame_range[0]), act); s.action_slot = slot; t.name = name; t.mute = True; t.lock = True; s.extrapolation = 'NOTHING'
@op('action.stash', 'ACTIVE')
def _(create_new=True):
    o, a = _assigned(); act = a.action; stash(o, a); a.action = None
    if create_new: _impl['action.new'](); a.action = a.action
@op('action.stash_and_create', 'ACTIVE')
def _():
    o = _active(); a = o.animation_data_create()
    if a.action is not None: stash(o, a); a.action = None
    _impl['action.new']()
@op('action.push_down', 'ACTIVE')
def _(): o, a = _assigned(); from .nla import push; push(o, a)
@op('action.unlink', 'ACTIVE')
def _(force_delete=False):
    o, a = _assigned(); act = a.action; a.action = None
    if force_delete: act.use_fake_user = False
    S.touch()
@op('action.markers_make_local', 'ACTIVE')
def _():
    from .._scene import context
    o, a = _assigned(); m = context.scene.timeline_markers; l = [x for x in m if x.select]
    if not l: return NO
    for x in l: n = a.action.pose_markers.new(x.name); n.frame = x.frame; m.remove(x)


# ---- the view ----
for _n in ('graph.view_all', 'graph.view_frame', 'graph.view_selected', 'graph.clickselect', 'graph.select_box', 'graph.select_circle', 'graph.select_lasso', 'graph.local_view', 'graph.ghost_curves_create', 'graph.ghost_curves_clear', 'action.view_all', 'action.view_frame', 'action.view_selected', 'action.clickselect', 'action.select_box', 'action.select_circle', 'action.select_lasso',
           'nla.view_all', 'nla.view_frame', 'nla.view_selected', 'nla.click_select', 'nla.select_box', 'nla.channels_click', 'marker.select', 'marker.select_box'): op(_n)(lambda **_kw: NO)  # they need a window: what it shows, or places on it
