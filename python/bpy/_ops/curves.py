"""`curve.*`: primitives, and what edits the splines of a curve in edit mode."""
from .base import *
from .objects import _new_object

FREE, AUTO, VEC, ALI, CLAMP = range(5)
WIDE = {'co': 4, 'left': 3, 'right': 3}


class Sp(dict):
    """A spline as arrays: co (x y z w), left, right, tl, tr, radius, tilt, flags, and its settings."""
    n = property(lambda s: len(s['co'])); bez = property(lambda s: s['kind'] == 'BEZIER')
    def __init__(self, d): super().__init__(d); [self.__setitem__(k, np.asarray(d[k], 'f8').reshape(-1, w)) for k, w in WIDE.items()]
    on = property(lambda s: ((s['flags'] & 7 if s.bez else s['flags'] & 2) > 0) & (s['flags'] & 8 == 0))  # any part of the point chosen
    full = property(lambda s: (s['flags'] & 2 > 0) & (s['flags'] & 8 == 0))
    def take(self, i, **k):
        """The points numbered, as a spline of its own."""
        i = np.asarray(i, 'i8'); r = Sp({a: v[i] if isinstance(v, np.ndarray) else v for a, v in self.items()}); r.update(k)
        if not r.bez and len(i): r['order'] = max(min(r['order'], len(i)), 2)
        return r
    def pick(self, on): f = self['flags'] & 8; self['flags'] = np.where(np.broadcast_to(on, f.shape) & (f == 0), 7 if self.bez else 2, f).astype('u1'); return self
    def back(self):
        i = np.arange(self.n)[::-1]; r = self.take(i, order=self['order']); r.update(left=self['right'][i], right=self['left'][i], tl=self['tr'][i], tr=self['tl'][i], tilt=-self['tilt'][i]); f = r['flags']; r['flags'] = ((f & 10) | (f & 1) << 2 | (f & 4) >> 2).astype('u1'); return r


def _curve():
    o = _active(); return o.data
def _splines(c): return [Sp(d) for d in X.splines_read(c)]
def _save(c, l): X.splines_write(c, [handles(s) if s.bez else s for s in l])
def join(o, rest):
    """The splines of other curve objects put into the curve of `o`, where they are."""
    c = o.data; out = _splines(c); inv = o.matrix_world.inverted_safe()
    for b in rest:
        x = np.array(inv @ b.matrix_world)
        for s in _splines(b.data):
            for k in WIDE: s[k][:, :3] = s[k][:, :3] @ x[:3, :3].T + x[:3, 3]
            out.append(s)  # Blender keeps the numbers and takes no materials over
    _save(c, out)
def _cat(a, b): return Sp({k: np.concatenate([v, b[k]]) if isinstance(v, np.ndarray) else v for k, v in a.items()})
def _unit(v): n = np.linalg.norm(v, axis=1, keepdims=True); return v / np.maximum(n, 1e-30) * (n > 1e-30)
def _around(s):
    """The points before and after each; past an open end the neighbour is mirrored."""
    p = s['co'][:, :3]; a, b = np.roll(p, 1, 0), np.roll(p, -1, 0)
    if s.n == 1: return p - (1, 0, 0), p + (1, 0, 0)
    if not s['cyclic']: a[0] = 2 * p[0] - p[1]; b[-1] = 2 * p[-1] - p[-2]
    return a, b
def _auto(s):
    p = s['co'][:, :3]; a, b = _around(s)
    if s.n == 1: return a, b
    la, lb = np.linalg.norm(p - a, axis=1, keepdims=True), np.linalg.norm(b - p, axis=1, keepdims=True); t = _unit(b - p) + _unit(p - a); k = np.maximum(np.linalg.norm(t, axis=1, keepdims=True) * 2.5614, 1e-30); return p - t * la / k, p + t * lb / k
def handles(s):
    """Places the computed handles again; aligned ones follow the other side."""
    tl, tr = s['tl'], s['tr']
    if not ((tl > 0) | (tr > 0)).any(): return s
    p = s['co'][:, :3]; a, b = _around(s); L, R = _auto(s); left, right = s['left'].copy(), s['right'].copy()
    for t, h, q, w in ((tl, left, L, a), (tr, right, R, b)):
        i = (t == AUTO) | (t == CLAMP); h[i] = q[i]; i = t == VEC; h[i] = p[i] + (w - p)[i] / 3
    def turn(h, o, i): d = _unit(p - o); n = np.linalg.norm(h - p, axis=1, keepdims=True); ok = i & (np.linalg.norm(d, axis=1) > 0); h[ok] = (p + d * n)[ok]
    fixed = lambda t: (t == VEC) | (t == AUTO) | (t == CLAMP)
    lead = s.pop('lead', np.zeros(s.n, bool)) & (tl == ALI) & (tr == ALI); turn(left, right, (tl == ALI) & (fixed(tr) | (tr == FREE)) | lead); turn(right, left, ~lead & (tr == ALI) & ((tl == ALI) | fixed(tl) | (tl == FREE)) & ~((tl == ALI) & fixed(tr))); s['left'], s['right'] = left, right; return s


# ---- primitives ----
def _blank(kind, co, **k):
    co = np.asarray(co, 'f8'); n = len(co); co = np.c_[co, np.ones(n)] if co.shape[1] == 3 else co
    return Sp({'kind': kind, 'cyclic': False, 'order': 4, 'endpoint': False, 'bezier': False, 'resolution': 12, 'smooth': True, 'material': 0, 'co': co, 'left': co[:, :3], 'right': co[:, :3], 'tl': np.zeros(n, 'u1'), 'tr': np.zeros(n, 'u1'), 'radius': np.ones(n), 'tilt': np.zeros(n), 'flags': np.full(n, 7 if kind == 'BEZIER' else 2, 'u1'), **k})
def _bezier(r):
    co = np.array([[-1, 0, 0], [1, 0, 0]], 'f8') * r; t = np.full(2, ALI, 'u1'); return _blank('BEZIER', co, left=np.array([[-1.5, -.5, 0], [0, 0, 0]]) * r, right=np.array([[-.5, .5, 0], [2, 0, 0]]) * r, tl=t, tr=t)
def _circle(r): t = np.full(4, AUTO, 'u1'); return _blank('BEZIER', np.array([[-1, 0, 0], [0, 1, 0], [1, 0, 0], [0, -1, 0]], 'f8') * r, cyclic=True, tl=t, tr=t)
def _ncircle(r): w = math.sqrt(.5); return _blank('NURBS', np.array([[0, -r, 0, 1], [-r, -r, 0, w], [-r, 0, 0, 1], [-r, r, 0, w], [0, r, 0, 1], [r, r, 0, w], [r, 0, 0, 1], [r, -r, 0, w]]), cyclic=True, order=3, endpoint=True, bezier=True)
PRIMS = {'bezier_curve': ('BézierCurve', _bezier), 'bezier_circle': ('BézierCircle', _circle), 'nurbs_curve': ('NurbsCurve', lambda r: _blank('NURBS', np.array([[-1.5, 0, 0], [-1, 1, 0], [1, 1, 0], [1.5, 0, 0]]) * r)), 'nurbs_circle': ('NurbsCircle', _ncircle), 'nurbs_path': ('NurbsPath', lambda r: _blank('NURBS', np.array([[i, 0, 0] for i in (-2, -1, 0, 1, 2)], 'f8') * r, order=5, endpoint=True))}
def _add(kind):
    name, make = PRIMS[kind]
    def f(radius=1.0, enter_editmode=False, align='WORLD', location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1)):
        s = make(radius)
        if s.bez: s['order'] = 0  # as Blender leaves it
        if S.mode == 'EDIT' and _active() is not None and _active().type == 'CURVE':
            c = _curve(); M = np.array(_active().matrix_world.inverted_safe() @ Matrix.LocRotScale(Vector(location), Euler(rotation), None)); s = handles(s); l = [x.pick(False) for x in _splines(c)]
            for k in ('co', 'left', 'right'): s[k][:, :3] = s[k][:, :3] @ M[:3, :3].T + M[:3, 3]
            _save(c, l + [s]); return
        c = _data().curves.new(name, 'CURVE'); c.dimensions = '3D'; _save(c, [s])
        if kind == 'nurbs_path': c.use_path = True
        _new_object(name, c, location=location, rotation=rotation, align=align)
        if enter_editmode: S.mode = 'EDIT'
    return f
for _k in PRIMS: op(f'curve.primitive_{_k}_add')(_add(_k))


# ---- choosing ----
def _edit(name):
    """An operator that changes each spline by itself; `f(s, ...)` gives None to keep it, or the spline(s) that take its place."""
    def deco(f):
        @op('curve.' + name, 'EDIT_CURVE')
        def g(**k):
            c = _curve(); out = []
            for s in _splines(c): r = f(s, **k); out += [s] if r is None else r if isinstance(r, list) else [r]
            _save(c, out)
        return f
    return deco
@op('curve.select_all', 'EDIT_CURVE')
def _(action='TOGGLE'):
    c = _curve(); l = _splines(c); a = ('DESELECT' if any(s.on.any() for s in l) else 'SELECT') if action == 'TOGGLE' else action
    for s in l: s.pick(~s.on if a == 'INVERT' else a == 'SELECT')
    _save(c, l)
def _spread(s, on, step): n = np.roll(on, step); s['cyclic'] and (step > 0 or not s.bez) or n.__setitem__(0 if step > 0 else -1, False); return n
@_edit('de_select_first')
def _(s): return _ends(s, 0)
@_edit('de_select_last')
def _(s): return _ends(s, -1)
def _ends(s, i): on = s.on.copy(); on[i] = not on[i]; return s.pick(on)
@_edit('select_next')
def _(s): return s.pick(s.on | _spread(s, s.on, 1))
@_edit('select_previous')
def _(s): return s.pick(s.on | _spread(s, s.on, -1))
@_edit('select_more')
def _(s): return s.pick(s.on | _spread(s, s.on, 1) | _spread(s, s.on, -1))
@_edit('select_less')
def _(s): return s.pick(s.on & _spread(s, s.on, 1) & _spread(s, s.on, -1))
@_edit('select_linked')
def _(s): return s.pick(s.on.any())
@op('curve.select_nth', 'EDIT_CURVE')
def _(skip=1, nth=1, offset=0):
    c = _curve(); l = _splines(c)
    for s in l:
        if s.on.any(): i = np.arange(s.n); s.pick(s.on & ((i + offset) % (skip + nth) >= skip)); break
    _save(c, l)
@op('curve.select_random', 'EDIT_CURVE')
def _(ratio=.5, seed=0, action='SELECT'):
    c = _curve(); l = _splines(c); r = X.random_units(sum(s.n for s in l), seed); k = 0
    for s in l: i = r[k:k + s.n] < ratio; k += s.n; s.pick((s.on | i) if action == 'SELECT' else s.on & ~i)
    _save(c, l)
@op('curve.select_similar', 'EDIT_CURVE')
def _(type='WEIGHT', compare='EQUAL', threshold=.1):
    c = _curve(); l = _splines(c); kinds = {s['kind'] for s in l if s.on.any()}
    if type == 'TYPE': [s.pick(s.on | (s['kind'] in kinds)) for s in l]; _save(c, l); return
    if type == 'DIRECTION': raise RuntimeError('not supported by Xen3D: curve.select_similar by direction')
    val = lambda s: s['radius'] if type == 'RADIUS' else s['co'][:, 3]; w = np.concatenate([val(s)[s.on] for s in l]); 
    if not len(w): return NO
    for s in l: d = val(s)[:, None] - w[None]; s.pick(s.on | ((d > -threshold if compare == 'GREATER' else d < threshold if compare == 'LESS' else np.abs(d) <= threshold).any(1)))
    _save(c, l)
@_edit('hide')
def _(s, unselected=False): h = (~s.on if unselected else s.on); s['flags'] = np.where(h, 8, s['flags']).astype('u1'); return s
@_edit('reveal')
def _(s, select=True): h = s['flags'] & 8 > 0; s['flags'] = np.where(h, (7 if s.bez else 2) if select else 0, s['flags']).astype('u1'); return s


# ---- handles and types ----
@_edit('handle_type_set')
def _(s, type='AUTOMATIC'):
    if not s.bez: return
    l, r = (s['flags'] & 3 > 0) & (s['flags'] & 8 == 0), (s['flags'] & 6 > 0) & (s['flags'] & 8 == 0); t = {'AUTOMATIC': AUTO, 'VECTOR': VEC, 'ALIGNED': ALI, 'FREE_ALIGN': FREE, 'TOGGLE_FREE_ALIGN': FREE}[type]
    if type == 'TOGGLE_FREE_ALIGN' and not ((s['tl'][l] > 0).any() or (s['tr'][r] > 0).any()): t = ALI
    s['tl'] = np.where(l, t, s['tl']); s['tr'] = np.where(r, t, s['tr'])
@_edit('normals_make_consistent')
def _(s, calc_length=False):
    if not s.bez: return
    L, R = _auto(s); p = s['co'][:, :3]; i = s.on
    for k, h in (('left', L), ('right', R)): h = h if calc_length else p + _unit(h - p) * np.linalg.norm(s[k] - p, axis=1, keepdims=True); s[k] = np.where(i[:, None], h, s[k])
@_edit('spline_type_set')
def _(s, type='POLY', use_handles=False):
    if not s.on.any() or s['kind'] == type: return
    n = s.n
    if s.bez:
        if use_handles: co = np.stack([s['left'], s['co'][:, :3], s['right']], 1).reshape(-1, 3); r = np.repeat(s['radius'], 3)
        else: co = s['co'][:, :3]; r = s['radius']
        new = _blank(type, co, radius=r)
        if type == 'NURBS': new['bezier'] = True
    elif type == 'BEZIER' and s['kind'] == 'POLY': t = np.full(n, VEC, 'u1'); new = _blank('BEZIER', s['co'][:, :3], radius=s['radius'], tl=t, tr=t)
    elif type == 'BEZIER':
        k = n // 3
        if not k: raise RuntimeError('Error: No conversion possible')
        p = s['co'][:3 * k, :3].reshape(k, 3, 3); new = _blank('BEZIER', p[:, 1], left=p[:, 0], right=p[:, 2], radius=s['radius'][2:3 * k:3])
    else: s['kind'] = type; return
    for k in ('cyclic', 'resolution', 'smooth', 'material'): new[k] = s[k]
    new['order'] = s['order'] or 4
    return new
@_edit('cyclic_toggle')
def _(s, direction='CYCLIC_U'):
    if s.on.any(): s['cyclic'] = not s['cyclic']
@_edit('switch_direction')
def _(s): return s.back() if s.on.any() else None
@_edit('radius_set')
def _(s, radius=1.0): s['radius'] = np.where(s.on, radius, s['radius'])
@_edit('spline_weight_set')
def _(s, weight=1.0): raise RuntimeError('not supported by Xen3D: curve.spline_weight_set sets soft body weights; points[i].co[3] is the weight in a NURBS curve')
@_edit('tilt_clear')
def _(s): s['tilt'] = np.where(s.on, 0, s['tilt'])
@_edit('shade_smooth')
def _(s): s.on.any() and s.update(smooth=True)
@_edit('shade_flat')
def _(s): s.on.any() and s.update(smooth=False)


# ---- smoothing ----
@_edit('smooth')
def _(s):
    if s.n < 3: return
    p = s['co'][:, :3]; i = s.full.copy(); d = ((np.roll(p, 1, 0) + np.roll(p, -1, 0)) / 2 - p) / 6
    if not s['cyclic']: i[[0, -1]] = False
    d[~i] = 0; s['co'][:, :3] = p + d
    if s.bez: s['left'] += d; s['right'] += d
def _level(key, get, put):
    """Runs of chosen points take values between those beside the run."""
    @_edit('smooth_' + key)
    def f(s):
        on = s.on; v = get(s).astype('f8').copy(); n = s.n
        if on.all() or not on.any(): return
        off = np.flatnonzero(~on); i = np.flatnonzero(on)
        if s['cyclic']: x = np.r_[off - n, off, off + n]; y = np.tile(v[off], 3)
        else: x, y = off, v[off]
        v[i] = np.interp(i, x, y); put(s, v)
_level('radius', lambda s: s['radius'], lambda s, v: s.update(radius=v)); _level('tilt', lambda s: s['tilt'], lambda s, v: s.update(tilt=v)); _level('weight', lambda s: s['co'][:, 3], lambda s, v: s.bez or s['co'].__setitem__((slice(None), 3), v))


# ---- cutting, copying, joining ----
def _runs(s, on):
    """Unbroken stretches of points, round the end of a closed spline too."""
    i = np.flatnonzero(on)
    if not len(i): return []
    r = np.split(i, np.flatnonzero(np.diff(i) > 1) + 1)
    if s['cyclic'] and len(r) > 1 and r[0][0] == 0 and r[-1][-1] == s.n - 1: r = [np.r_[r[-1], r[0]]] + r[1:-1]
    return r
def _copies(s): on = s.on; return [s.take(r, cyclic=s['cyclic'] and bool(on.all())).pick(True) for r in _runs(s, on)]
def _segments(s):
    """Without the stretches between two chosen neighbours; points that lose both sides go."""
    on = s.on; n = s.n
    if n == 1: return [] if on[0] else [s]
    cut = on & np.roll(on, -1)
    if not s['cyclic']: cut[-1] = True
    k = np.flatnonzero(cut)
    if not len(k): return [s]
    if not s['cyclic']: k = np.r_[-1, k[:-1]]; e = np.r_[k[1:], n - 1]
    else: e = np.r_[k[1:], k[0] + n]
    return [s.take((np.arange(a, b) + 1) % n, cyclic=False) for a, b in zip(k, e) if b - a > 1]
@_edit('delete')
def _(s, type='VERT'):
    if type == 'SEGMENT': return _segments(s)
    i = np.flatnonzero(~s.on); return s if len(i) == s.n else [s.take(i)] if len(i) else []
@_edit('dissolve_verts')
def _(s): i = np.flatnonzero(~s.on); return s if len(i) == s.n else [s.take(i)] if len(i) else []
@op('curve.duplicate', 'EDIT_CURVE')
def _(): c = _curve(); l = _splines(c); new = [x for s in l for x in _copies(s)]; _save(c, [s.pick(False) for s in l] + new)
@op('curve.split', 'EDIT_CURVE')
def _():
    c = _curve(); l = _splines(c); new = [x for s in l for x in _copies(s)]
    if not new: return NO
    _save(c, [x.pick(False) for s in l for x in _segments(s)] + new)
@op('curve.separate', 'EDIT_CURVE')
def _():
    c = _curve(); o = _active(); l = _splines(c); new = [x for s in l for x in _copies(s)]
    if not new: raise RuntimeError('Error: No point was selected')
    if all(s.on.all() for s in l): raise RuntimeError('Error: Cannot separate all of the curve')
    n = o.copy(); d = c.copy(); d.name = c.name; n._set('data', d); [k.objects.link(n) for k in o.users_collection]; _save(d, new); _save(c, [x.pick(False) for s in l for x in _segments(s)]); S.touch()
@_edit('extrude')
def _(s, mode='TRANSLATION'):
    on = s.on; n = s.n
    if not on.any(): return
    if not s['cyclic'] and (on[0] or on[-1]) or (not s.bez and on[-1]):
        i = np.arange(n); a, b = on[0] and not s['cyclic'], on[-1]; i = np.r_[[0] if a else [], i, [n - 1] if b else []].astype(int); k = np.zeros(len(i), bool); k[0] = a; k[-1] = b; return s.take(i, order=s['order']).pick(k)
    i, k = [], []
    for r in _runs(s, on): e = r[-1]; i.append((r[0], r, e))
    out, pick, at = [], [], 0
    for a, r, e in i: out += [*range(at, a + 1), *r, e]; pick += [False] * (a + 1 - at) + [True] * len(r) + [False]; at = e + 1
    out += range(at, n); pick += [False] * (n - at)
    if s['cyclic'] and on[-1]: out, pick = out[-1:] + out[:-1], pick[-1:] + pick[:-1]
    return s.take(out, order=s['order']).pick(np.array(pick))
def _moving(first):
    def f(TRANSFORM_OT_translate=None, **k):
        if _impl['curve.' + first](**next(iter(k.values()), {})) == NO: return NO
        if TRANSFORM_OT_translate: _impl['transform.translate'](**TRANSFORM_OT_translate)
    return f
op('curve.extrude_move', 'EDIT_CURVE')(_moving('extrude')); op('curve.duplicate_move', 'EDIT_CURVE')(_moving('duplicate'))
@_edit('subdivide')
def _(s, number_cuts=1):
    n = s.n; on = s.on; seg = on & np.roll(on, -1)
    if not s['cyclic']: seg[-1] = False
    if n < 2 or not seg.any(): return
    k = number_cuts; step = np.where(seg, k + 1, 1); at = np.r_[0, np.cumsum(step)[:-1]]; N = int(step.sum()); src = np.repeat(np.arange(n), step); t = (np.arange(N) - at[src]) / (k + 1); nx = (src + 1) % n; u = t[:, None]; out = s.take(src, order=s['order']); new = t > 0
    for a in ('co', 'radius', 'tilt'): v = s[a]; w = u if v.ndim == 2 else t; out[a] = v[src] * (1 - w) + v[nx] * w
    if s.bez:
        g = np.flatnonzero(seg); A, B, C2, E = s['co'][g, :3], s['right'][g], s['left'][(g + 1) % n], s['co'][(g + 1) % n, :3]; h = 1 / (k + 1); out['co'][:, :3] = np.where(new[:, None], 0, s['co'][src, :3])
        def at_(t): return ((1 - t) ** 3 * A + 3 * t * (1 - t) ** 2 * B + 3 * t * t * (1 - t) * C2 + t ** 3 * E, (3 * (1 - t) ** 2 * (B - A) + 6 * t * (1 - t) * (C2 - B) + 3 * t * t * (E - C2)) * h / 3)
        for j in range(k + 2):
            p, d = at_(j * h); i = at[g] + j if j <= k else at[(g + 1) % n]
            if 0 < j <= k: out['co'][i, :3] = p
            if j <= k: out['right'][i] = p + d
            if j: out['left'][i] = p - d
        for a in ('tl', 'tr'): out[a] = np.where(new, FREE, out[a])
    return out.pick(on[src] | new)
@op('curve.make_segment', 'EDIT_CURVE')
def _():
    c = _curve(); l = _splines(c); e = [(i, k) for i, s in enumerate(l) if not s['cyclic'] for k in ((0, -1) if s.n > 1 else (0,)) if s.on[k]]
    if len(e) == 2 and e[0][0] == e[1][0]: l[e[0][0]]['cyclic'] = True; _save(c, l); return
    if len({i for i, _ in e}) == 1 and l[e[0][0]].on.all(): l[e[0][0]]['cyclic'] = True; _save(c, l); return
    if len({i for i, _ in e}) != 2: raise RuntimeError("Error: Cannot make segment" if e else 'Error: No selected end points')
    i, j = sorted({i for i, _ in e}); ka, kb = next(k for q, k in e if q == i), next(k for q, k in e if q == j); a, b = l[i], l[j]
    if a['kind'] != b['kind']: raise RuntimeError('Error: Cannot make segment')
    l[i] = _cat(a, b if kb == 0 else b.back()) if ka == -1 else _cat(b if kb == -1 else b.back(), a); l[i]['order'] = a['order']; del l[j]; _save(c, l)
@op('curve.vertex_add', 'EDIT_CURVE')
def _(location=(0, 0, 0)):
    """A point after (or before) the chosen end of a spline, else a new spline of one point."""
    c = _curve(); l = _splines(c); p = np.array(_active().matrix_world.inverted_safe() @ Vector(location)); done = False
    for k, s in enumerate(l):
        if not done and not s['cyclic'] and (s.on[0] or s.on[-1]):
            tail = bool(s.on[-1]); i = np.r_[np.arange(s.n), s.n - 1] if tail else np.r_[0, np.arange(s.n)]; j = -1 if tail else 0; s = s.take(i, order=s['order']); s['co'][j, :3] = p; q = _auto(s); s['left'][j], s['right'][j] = q[0][j], q[1][j]; on = np.zeros(s.n, bool); on[j] = True; l[k] = s.pick(on); done = True
        else: s.pick(False)
    if not done: t = np.full(1, AUTO, 'u1'); s = _blank('BEZIER', p[None], tl=t, tr=t); s['left'], s['right'] = _around(s); l.append(s.pick(True))
    _save(c, l)
@op('curve.match_texture_space', 'EDIT_CURVE')
def _(): raise RuntimeError('not supported by Xen3D: bpy.ops.curve.match_texture_space()')
