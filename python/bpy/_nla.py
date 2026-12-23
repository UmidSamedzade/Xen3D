"""Animation beyond plain curves: F-Curve modifiers, NLA tracks and strips, keying sets, markers, motion paths."""
from _xen3d_lazy import json
import _xen3d as X
from . import _state as S
from ._rna import impl, cls, wrap, sub, free, bpy_prop_collection, forget, reindex, _live

_KEYS = {'fc': 'kp', 'drv': 'dkey', 'scurve': 'skey'}
def _kin(s, c, loc):
    """Another part of the datablock that `s` belongs to."""
    d = s.__dict__; w = sub(c, s, loc)
    for k in ('_a', '_o', '_owner'):
        if k in d and k not in w.__dict__: object.__setattr__(w, k, d[k])
    return w
def _shift(o, head, i, by):
    """Live wrappers of item `i` and later follow by `by` places."""
    n = len(head); moved = []
    for k, w in list(_live.items()):
        if len(k) == 3 and k[0] == id(o._doc) and k[1] == o._h and k[2][:n] == head and len(k[2]) > n and k[2][n] >= i: del _live[k]; moved.append((k[2][:n] + (k[2][n] + by,) + k[2][n + 1:], w))
    for loc, w in moved: w._move(loc); _live[(id(o._doc), o._h, loc)] = w
_KEPT = {}
def memo(x):
    """What the session remembers about a datablock or bone: wrappers come and go, this stays."""
    return _KEPT.setdefault((id(x._doc), x._h, x.name if type(x).__name__ == 'PoseBone' else ''), {})
def _unique(name, have):
    if name not in have: return name
    base = name.rsplit('.', 1)[0] if name.rsplit('.', 1)[-1].isdigit() and '.' in name else name; i = 1
    while f'{base}.{i:03d}' in have: i += 1
    return f'{base}.{i:03d}'


# ---- F-Curve modifiers ----
_MOD = {'GENERATOR': 'FModifierGenerator', 'FNGENERATOR': 'FModifierFunctionGenerator', 'ENVELOPE': 'FModifierEnvelope', 'CYCLES': 'FModifierCycles', 'NOISE': 'FModifierNoise', 'LIMITS': 'FModifierLimits', 'STEPPED': 'FModifierStepped', 'SMOOTH': 'FModifierSmooth'}
class CurveModifiers(bpy_prop_collection):
    _what = 'FCurveModifiers'
    def __init__(self, c): self._c = c
    def _head(self): return ('fmod', *X.place_of(self._c))
    def _items(self): h = self._head(); return [_kin(self._c, cls(_MOD[k]), h + (i,)) for i, k in enumerate(X.fmodifiers(self._c))]
    def __len__(self): return len(X.fmodifiers(self._c))
    def new(self, type):
        if type not in _MOD: raise TypeError(f'FCurveModifiers.new(): error with argument 1, "type" -  enum "{type}" not found in {("NULL", *_MOD)}')
        n = len(X.fmodifiers(self._c, add=type)); m = self[n - 1]; m._set('name', _unique(m._get('name'), [x.name for x in self][:-1]))
        if n == 1: m._set('active', True)
        return m
    def remove(self, m):
        if m not in self._items(): raise RuntimeError("Error: F-Curve modifier not found in F-Curve" if isinstance(m, X.Struct) else 'expected an F-Curve modifier')
        i = X.place_of(m)[-1]; h = self._head(); X.fmodifiers(self._c, remove=i); forget(self._c, ('fpoint', *h[1:], i)); reindex(self._c, h, i); reindex(self._c, ('fpoint', *h[1:]), i)
    @property
    def active(self): return next((m for m in self if m._get('active')), None)
    @active.setter
    def active(self, m): [x._set('active', x == m) for x in self]
@impl('FModifier')
class FModifier:
    type = property(lambda self: self._get('type')); is_valid = property(lambda self: self._get('is_valid'))
    @property
    def active(self): return bool(self._get('active'))
    @active.setter
    def active(self, v):
        if v:
            h = X.place_of(self)[:-1]; k = 0
            while (m := _live.get((id(self._doc), self._h, h + (k,)))) or k < 32:
                if m is not None and m is not self: m._set('active', False)
                k += 1
        self._set('active', bool(v))
@impl('FModifierGenerator')
class Generator:
    def _count(self): n = self._get('poly_order'); return 2 * n if self._get('mode') == 'POLYNOMIAL_FACTORISED' else n + 1
    def _fit(self):
        # A changed order keeps the coefficients there are; new ones are 0.
        v = list(self._get('coefficients') or ()); n = self._count(); self._set('coefficients', [float(x) for x in (v + [0.0] * n)[:n]])
    @property
    def poly_order(self): return self._get('poly_order')
    @poly_order.setter
    def poly_order(self, n): self._set('poly_order', max(1, min(100, int(n)))); self._fit()
    @property
    def mode(self): return self._get('mode')
    @mode.setter
    def mode(self, m):
        if m not in ('POLYNOMIAL', 'POLYNOMIAL_FACTORISED'): raise TypeError(f'bpy_struct: item.attr = val: enum "{m}" not found in (\'POLYNOMIAL\', \'POLYNOMIAL_FACTORISED\')')
        self._set('mode', m); self._fit()
    @property
    def coefficients(self): return Numbers(self, 'coefficients')
    @coefficients.setter
    def coefficients(self, v):
        v = [float(x) for x in v]; n = self._count()
        if len(v) != n: raise ValueError(f'bpy_struct: item.attr = val: sequences of dimension 0 should contain {n} items, not {len(v)}')
        self._set('coefficients', v)
class Numbers:
    """A list of numbers whose length may change; item assignment writes back."""
    def __init__(self, owner, key): self._o, self._k = owner, key
    def _v(self): return list(self._o._get(self._k) or ())
    def __len__(self): return len(self._v())
    def __iter__(self): return iter(self._v())
    def __getitem__(self, i): return self._v()[i]
    def __setitem__(self, i, x): v = self._v(); v[i] = x; self._o._set(self._k, [float(y) for y in v])
    def __eq__(self, o): return self._v() == list(o)
    __hash__ = None
    def __repr__(self): return f'<bpy_float[{len(self)}], {type(self._o).__name__}.{self._k}>'
@impl('FModifierEnvelope')
class Envelope: control_points = property(lambda self: EnvelopePoints(self))
class EnvelopePoints(bpy_prop_collection):
    _what = 'FModifierEnvelopeControlPoints'
    def __init__(self, m): self._m = m
    def _raw(self): v = self._m._get('points') or (); return [list(v[i:i + 3]) for i in range(0, len(v), 3)]
    def _write(self, p): self._m._set('points', [x for q in p for x in q]); forget(self._m, ('fpoint', *X.place_of(self._m)[1:]))
    def _names(self): return [''] * len(self)
    def _items(self): h = ('fpoint', *X.place_of(self._m)[1:]); return [_kin(self._m, cls('FModifierEnvelopeControlPoint'), h + (i,)) for i in range(len(self._m._get('points') or ()) // 3)]
    def add(self, frame):
        p = self._raw(); i = next((k for k, q in enumerate(p) if q[0] >= frame), len(p))
        if i < len(p) and abs(p[i][0] - frame) < .01: return None
        p.insert(i, [float(frame), -1.0, 1.0]); self._m._set('points', [x for q in p for x in q]); _shift(self._m, ('fpoint', *X.place_of(self._m)[1:]), i, 1); return self[i]
    def remove(self, q): i = X.place_of(q)[-1]; p = self._raw(); del p[i]; self._write(p)


# ---- NLA ----
class NlaTracks(bpy_prop_collection):
    _what = 'NlaTracks'
    def __init__(self, o): self._o = o
    def _names(self): return X.nla_names(self._o, [])
    def __len__(self): return len(self._names())
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return sub(cls('NlaTrack'), self._o, ('track', i % n), _owner=self._o)
    def _items(self): return [self._at(i) for i in range(len(self))]
    def new(self, prev=None): i = X.nla_track(self._o, _unique('NlaTrack', self._names()), X.place_of(prev)[1] if prev is not None else None, False); _shift(self._o, ('track',), i, 1); _shift(self._o, ('strip',), i, 1); _shift(self._o, ('scurve',), i, 1); t = self[i]; self.active = t; t._set('select', True); return t
    def remove(self, t): i = X.place_of(t)[1]; X.nla_track(self._o, '', i, True); [reindex(self._o, (h,), i) for h in ('track', 'strip', 'scurve', 'skey')]
    @property
    def active(self): return next((t for t in self if t._get('active')), None)
    @active.setter
    def active(self, t): [x._set('active', x == t) for x in self]
@impl('NlaTrack')
class NlaTrack:
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): self._set('name', _unique(v, [n for i, n in enumerate(X.nla_names(self._owner, [])) if i != self._i]))
    _i = property(lambda self: X.place_of(self)[1])
    strips = property(lambda self: NlaStrips(self._owner, (self._i,))); active = property(lambda self: bool(self._get('active')))
    select = property(lambda self: bool(self._get('select')), lambda self, v: self._set('select', bool(v)) and None); lock = property(lambda self: bool(self._get('lock')), lambda self, v: self._set('lock', bool(v)) and None)
    @property
    def is_solo(self): return self._get('is_solo')
    @is_solo.setter
    def is_solo(self, v):
        for t in NlaTracks(self._owner): t._set('is_solo', bool(v) and t == self)
    def _repr_path(self): return f'animation_data.nla_tracks["{self.name}"]'


def _all_names(o):
    def walk(l):
        for s in l: yield s['name']; yield from walk(s['strips'])
    return [n for t in json.loads(X.nla_json(o)) for n in walk(t['strips'])]
class NlaStrips(bpy_prop_collection):
    _what = 'NlaStrips'
    def __init__(self, o, p): self._o, self._p = o, tuple(p)
    def _names(self): return X.nla_names(self._o, list(self._p))
    def __len__(self): return len(self._names())
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return sub(cls('NlaStrip'), self._o, ('strip', *self._p, i % n), _owner=self._o)
    def _items(self): return [self._at(i) for i in range(len(self))]
    def new(self, name, start, action):
        from ._anim import fitting_slot
        if not isinstance(action, X.Struct): raise TypeError(f'NlaStrips.new(): error with argument 3, "action" -  Function.action expected a Action type, not {type(action).__name__}')
        i = X.nla_strip(self._o, list(self._p), _unique(name, _all_names(self._o)), float(int(start)), action._h, fitting_slot(self._o, action) or '?'); _shift(self._o, ('strip', *self._p), i, 1); _shift(self._o, ('scurve', *self._p), i, 1); s = self[i]; s._set('select', True); s._set('use_sync_length', True); return s
    def remove(self, s):
        i = X.place_of(s)[-1]
        if s not in self._items(): raise RuntimeError(f"Error: NLA strip '{s.name}' not found in track")
        X.nla_strip(self._o, list(self._p), remove=i); [reindex(self._o, (h, *self._p), i) for h in ('strip', 'scurve', 'skey')]


@impl('NlaStrip')
class NlaStrip:
    _p = property(lambda self: X.place_of(self)[1:])
    def _near(self):
        """The strips before and after in the same track."""
        *up, i = self._p; l = NlaStrips(self._owner, up); return l[i - 1] if i else None, l[i + 1] if i + 1 < len(l) else None
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): old = self.name; have = _all_names(self._owner); have.remove(old); self._set('name', _unique(v, have))
    type = property(lambda self: self._get('type')); active = property(lambda self: bool(self._get('active')))
    def _repr_path(self): t, *p = self._p; o = f'animation_data.nla_tracks["{NlaTracks(self._owner)[t].name}"]'; q = (t,); return o + ''.join(f'.strips["{NlaStrips(self._owner, (t, *p[:k]))[i].name}"]' for k, i in enumerate(p))
    strips = property(lambda self: NlaStrips(self._owner, self._p)); fcurves = property(lambda self: StripCurves(self)); modifiers = property(lambda self: StripModifiers(self))
    @property
    def action(self): v = self._get('action'); return wrap(self._doc, v.h) if v is not None else None
    @action.setter
    def action(self, a):
        from ._anim import fitting_slot
        self._set('action', a); self._set('slot', fitting_slot(self._owner, a, self.last_slot_identifier) or '?' if a is not None else '')
    @property
    def action_slot(self): a = self.action; n = self._get('slot'); return a.slots.get(n) if a and n else None
    @action_slot.setter
    def action_slot(self, s): self._set('slot', s.identifier if s is not None else '?' + self.last_slot_identifier)
    @property
    def action_slot_handle(self): s = self.action_slot; return s.handle if s else 0
    last_slot_identifier = property(lambda self: (self._get('slot') or '').lstrip('?'))
    @property
    def action_suitable_slots(self): from ._anim import suitable; return suitable(self._owner, self.action)
    # ---- time ----
    def _length(self): return abs(self._get('action_frame_end') - self._get('action_frame_start')) * self._get('scale') * self._get('repeat')
    def _scale_children(self, a, b, c, d):
        if self.type != 'META' or b <= a: return
        k = (d - c) / (b - a)
        for s in self.strips: x, y = s._get('frame_start'), s._get('frame_end'); s._set('frame_start', c + (x - a) * k); s._set('frame_end', c + (y - a) * k); s._scale_children(x, y, c + (x - a) * k, c + (y - a) * k)
    def _span(self, a, b): x, y = self._get('frame_start'), self._get('frame_end'); self._set('frame_start', float(a)); self._set('frame_end', float(b)); self._scale_children(x, y, a, b); self._beside()
    def _beside(self):
        # Transitions reach from the strip before to the one after.
        p, n = self._near()
        if self.type == 'TRANSITION': return
        if p is not None and p.type == 'TRANSITION': p._set('frame_end', self._get('frame_start'))
        if n is not None and n.type == 'TRANSITION': n._set('frame_start', self._get('frame_end'))
    def _room(self):
        p, n = self._near(); far = 1048574.0
        a = -far if p is None else p._get('frame_start') + .1 if p.type == 'TRANSITION' else p._get('frame_end'); b = far if n is None else n._get('frame_end') - .1 if n.type == 'TRANSITION' else n._get('frame_start'); return a, b
    @property
    def frame_start(self): return self._get('frame_start')
    @frame_start.setter
    def frame_start(self, v):
        # A start past the end takes the end along, up to the strip that follows.
        (a, b), e, n = self._room(), self._get('frame_end'), self._near()[1]; v = max(v, a)
        if n is not None and v > e - .1: v = min(v, b - .1); e = max(e, v + .1)
        self._span(v, e)
    @property
    def frame_end(self): return self._get('frame_end')
    @frame_end.setter
    def frame_end(self, v):
        (a, b), s, p = self._room(), self._get('frame_start'), self._near()[0]; v = min(v, b)
        if p is not None and v < s + .1: v = max(v, a + .1); s = min(s, v - .1)
        self._span(s, v)
    frame_start_raw = property(lambda self: self._get('frame_start'), lambda self, v: self._set('frame_start', float(v)) and None); frame_end_raw = property(lambda self: self._get('frame_end'), lambda self, v: self._set('frame_end', float(v)) and None)
    @property
    def frame_start_ui(self): return self._get('frame_start')
    @frame_start_ui.setter
    def frame_start_ui(self, v): a, b = self._room(); s, e = self._get('frame_start'), self._get('frame_end'); s2 = max(min(v, b - (e - s)), a); self._span(s2, s2 + e - s)
    @property
    def frame_end_ui(self): return self._get('frame_end')
    @frame_end_ui.setter
    def frame_end_ui(self, v):
        _, b = self._room(); s = self._get('frame_start'); v = max(min(v, b), s + .1)
        if self.type == 'CLIP':
            a0, a1, k = self._get('action_frame_start'), self._get('action_frame_end'), self._get('scale'); n = v - s
            if self._get('repeat') == 1.0: self._set('action_frame_end', a0 + n / k)
            else: self._set('repeat', n / k / (a1 - a0) if a1 != a0 else 1.0)
        self._span(s, v)
    def _again(self):
        """The length follows from the action; strips in the way move on."""
        s = self._get('frame_start'); e = s + self._length(); e = e if e > s else s + .1; *up, i = self._p; after = list(NlaStrips(self._owner, up))[i + 1:]; self._span(s, e)
        if after and (k := e - after[0]._get('frame_start')) > 0 and after[0].type != 'TRANSITION':
            for x in after: a, b = x._get('frame_start'), x._get('frame_end'); x._set('frame_start', a + k); x._set('frame_end', b + k); x._scale_children(a, b, a + k, b + k)
    def _timed(name, lo, hi):
        def get(self): return self._get(name)
        def put(self, v): self._set(name, float(min(max(v, lo), hi))); self._again()
        return property(get, put)
    action_frame_start = _timed('action_frame_start', -1048574.0, 1048574.0); action_frame_end = _timed('action_frame_end', -1048574.0, 1048574.0); scale = _timed('scale', .0001, 1000.0); repeat = _timed('repeat', .1, 1000.0)
    @property
    def blend_in(self): return self._get('blend_in')
    @blend_in.setter
    def blend_in(self, v): self._set('blend_in', float(max(0.0, min(v, self._get('frame_end') - self._get('frame_start') - self._get('blend_out')))))
    @property
    def blend_out(self): return self._get('blend_out')
    @blend_out.setter
    def blend_out(self, v): self._set('blend_out', float(max(0.0, min(v, self._get('frame_end') - self._get('frame_start') - self._get('blend_in')))))
    @property
    def use_auto_blend(self): return bool(self._get('use_auto_blend'))
    @use_auto_blend.setter
    def use_auto_blend(self, v):
        self._set('use_auto_blend', bool(v))
        if v: self._auto_blend()
        else: self._set('blend_in', 0.0); self._set('blend_out', 0.0)
    def _auto_blend(self):
        """Fades over what overlaps in the tracks below and above."""
        t = self._p[0]; a, b = self._get('frame_start'), self._get('frame_end'); lo = hi = None
        for k in (t - 1, t + 1):
            for s in NlaStrips(self._owner, (k,)) if 0 <= k < len(NlaTracks(self._owner)) else ():
                x, y = s._get('frame_start'), s._get('frame_end')
                if a < y < b: lo = y - a if lo is None else max(lo, y - a)
                if a < x < b: hi = b - x if hi is None else max(hi, b - x)
        self._set('blend_in', lo or 0.0); self._set('blend_out', hi or 0.0)
    def _own(self, name, curve, on):
        self._set(name, bool(on)); had = X.strip_curves(self)
        if on and curve not in had:
            X.strip_curves(self, curve)
            if curve == 'influence': X.key_insert(self.fcurves.find(curve), self._get('frame_start'), 0.0)
    use_animated_influence = property(lambda self: bool(self._get('use_animated_influence')), lambda self, v: self._own('use_animated_influence', 'influence', v)); use_animated_time = property(lambda self: bool(self._get('use_animated_time')), lambda self, v: self._own('use_animated_time', 'strip_time', v))
    def keyframe_insert(self, data_path, index=-1, frame=None, group='', options=frozenset(), keytype='KEYFRAME'):
        if data_path not in ('influence', 'strip_time'): raise TypeError(f'bpy_struct.keyframe_insert() property "{data_path}" not animatable')
        n = 'use_animated_influence' if data_path == 'influence' else 'use_animated_time'
        if not self._get(n): self._set(n, True)
        if data_path not in X.strip_curves(self): X.strip_curves(self, data_path)
        X.key_insert(self.fcurves.find(data_path), S.doc.frame if frame is None else float(frame), float(self._get(data_path))); return True


class StripCurves(bpy_prop_collection):
    _what = 'NlaStripFCurves'
    def __init__(self, s): self._s = s
    def _all(self): p = self._s._p; return [(n, sub(cls('FCurve'), self._s, ('scurve', *p, i), _a=self._s._owner, _owner=self._s._owner)) for i, n in enumerate(X.strip_curves(self._s)) if n != '_modifiers']
    def _names(self): return [''] * len(self)
    def _items(self): return [c for _, c in self._all()]
    def find(self, data_path, *, index=0): return next((c for n, c in self._all() if n == data_path), None)
class StripModifiers(CurveModifiers):
    """Modifiers of the whole strip; new ones come from `bpy.ops.nla.fmodifier_add`."""
    def __init__(self, s):
        self._s = s; n = X.strip_curves(s); self._c = None if '_modifiers' not in n else self._curve(n)
    def _curve(self, n): s = self._s; return sub(cls('FCurve'), s, ('scurve', *s._p, n.index('_modifiers')), _a=s._owner, _owner=s._owner)
    def _items(self): return super()._items() if self._c is not None else []
    def __len__(self): return super().__len__() if self._c is not None else 0
    def _add(self, kind): self._c = self._curve(X.strip_curves(self._s, '_modifiers')); return CurveModifiers.new(self, kind)
    new = property(lambda self: (_ for _ in ()).throw(AttributeError("bpy_prop_collection: attribute \"new\" not found"))); remove = property(lambda self: (_ for _ in ()).throw(AttributeError("bpy_prop_collection: attribute \"remove\" not found")))
    active = property(lambda self: next((m for m in self if m._get('active')), None))


def edit_tracks(o, f):
    """Gives `f` the tracks as plain lists, then stores what it made of them. Wrappers of tracks and strips start anew."""
    t = json.loads(X.nla_json(o)); r = f(t); X.nla_json(o, json.dumps(t))
    for h in ('track', 'strip', 'scurve', 'skey'): forget(o, (h,))
    for h in ('fmod', 'fpoint'): forget(o, (h, 'scurve'))
    return r


# ---- markers ----
class TimelineMarkers(bpy_prop_collection):
    """Named frames of the scene."""
    _what = 'TimelineMarkers'
    def __init__(self, s): self._s = s; self._c = s.__dict__.setdefault('_marks', [])
    def _raw(self): return X.markers(self._s)
    def _write(self, m): X.markers(self._s, m)
    def _names(self): return [m[0] for m in self._raw()]
    def _items(self):
        n = len(self._raw())
        while len(self._c) < n: self._c.append(None)
        del self._c[n:]
        for i, m in enumerate(self._c):
            if m is None: self._c[i] = free('TimelineMarker', self._s._doc, _all=self)
        return list(self._c)
    def new(self, name, frame=1): self._items(); self._write(self._raw() + [(name, int(frame), True, None)]); return self[-1]
    def remove(self, m):
        it = self._items(); i = next((i for i, x in enumerate(it) if x is m), None)
        if i is None: raise RuntimeError(f"Error: Timeline marker '{getattr(m, 'name', m)}' not found in scene '{self._s.name}'")
        r = self._raw(); del r[i]; del self._c[i]; self._write(r)
    def clear(self): self._c.clear(); self._write([])
class PoseMarkers(TimelineMarkers):
    """Markers of an action; `active` is the one pose operators mean."""
    _what = 'ActionPoseMarkers'
    def _raw(self): return [tuple(m) for m in json.loads(self._s._custom_get('_xen:markers') or '[]')]
    def _write(self, m): self._s._custom_set('_xen:markers', json.dumps(m))
    @property
    def active(self): i = self.active_index; it = self._items(); return it[i] if 0 <= i < len(it) else None
    @active.setter
    def active(self, m): self.active_index = next((i for i, x in enumerate(self._items()) if x is m), 0)
    active_index = property(lambda self: self._s.__dict__.get('_mark', 0), lambda self, i: self._s.__dict__.__setitem__('_mark', i))
@impl('TimelineMarker')
class TimelineMarker:
    def _part(k, to, back=lambda s, v: v):
        def get(self): i = next(i for i, x in enumerate(self._all._items()) if x is self); return back(self, self._all._raw()[i][k])
        def put(self, v): i = next(i for i, x in enumerate(self._all._items()) if x is self); r = self._all._raw(); m = list(r[i]); m[k] = to(v); r[i] = tuple(m); self._all._write(r)
        return property(get, put)
    name = _part(0, str); frame = _part(1, int); select = _part(2, bool); camera = _part(3, lambda o: o._h if o is not None else None, lambda self, h: wrap(self._all._s._doc, h))


# ---- keying sets ----
class KeyingSets(bpy_prop_collection):
    """Those a script made; they are kept in the scene. `keying_sets_all` has Blender's own ones too."""
    _what = 'KeyingSets'
    def __init__(self, s, every=False): self._s, self._every = s, every
    def _raw(self): return json.loads(self._s._custom_get('_xen:keying_sets') or '[]')
    def _write(self, k): self._s._custom_set('_xen:keying_sets', json.dumps(k))
    def _items(self):
        c = self._s.__dict__.setdefault('_ksets', {}); out = []
        for k in self._raw(): out.append(c.get(k['id']) or c.setdefault(k['id'], free('KeyingSet', self._s._doc, _s=self._s, _n=k['id'], _paths=None)))
        return out + (built_in() if self._every else [])
    def _names(self): return [k.bl_label for k in self._items()]
    def new(self, idname='KeyingSet', name='KeyingSet'):
        r = self._raw(); i = _unique(idname, [k['id'] for k in r]); r.append({'id': i, 'name': _unique(name, [k['name'] for k in r]), 'text': '', 'flags': [False] * 4, 'paths': []}); self._write(r); k = self._items()[len(r) - 1]; self.active = k; return k
    @property
    def active(self): i = self.active_index; every = KeyingSets(self._s, True)._items(); return next((k for k in every if k.bl_idname == self._s._custom_get('_xen:keying_active')), None)
    @active.setter
    def active(self, k): self._s._custom_set('_xen:keying_active', k.bl_idname if k is not None else '')
    @property
    def active_index(self): n = self._s._custom_get('_xen:keying_active'); return next((i for i, k in enumerate(self._items()) if k.bl_idname == n), -1)
    @active_index.setter
    def active_index(self, i): it = self._items(); self.active = it[i] if 0 <= i < len(it) else None
_FLAGS = ('use_insertkey_needed', 'use_insertkey_visual', 'use_insertkey_override_needed', 'use_insertkey_override_visual')
@impl('KeyingSet')
class KeyingSet:
    def _data(self, f=None):
        if self.__dict__.get('_fixed'): return self._fixed
        k = KeyingSets(self._s); r = k._raw(); d = next(x for x in r if x['id'] == self._n)
        if f is not None: v = f(d); k._write(r); return v
        return d
    def _text(key):
        def put(self, v):
            self._data(lambda d: d.__setitem__(key, v))
            if key == 'id': c = self._s.__dict__['_ksets']; c.pop(self._n, None); c[v] = self; self._n = v
        return property(lambda self: self._data()[key], put)
    bl_idname = _text('id'); bl_label = _text('name'); bl_description = _text('text'); is_path_absolute = property(lambda self: not self.__dict__.get('_fixed')); type_info = None
    def _flag(i): return property(lambda self: self._data()['flags'][i], lambda self, v: self._data(lambda d: d['flags'].__setitem__(i, bool(v))))
    use_insertkey_needed, use_insertkey_visual, use_insertkey_override_needed, use_insertkey_override_visual = _flag(0), _flag(1), _flag(2), _flag(3)
    paths = property(lambda self: KeyingPaths(self))
    def refresh(self): pass
class KeyingPaths(bpy_prop_collection):
    _what = 'KeyingSetPaths'
    def __init__(self, k): self._k = k; self._c = k.__dict__.setdefault('_wraps', [])
    def _names(self): return [''] * len(self._items())
    def _items(self):
        n = len(self._k._data()['paths'])
        while len(self._c) < n: self._c.append(free('KeyingSetPath', self._k._doc, _all=self))
        del self._c[n:]; return list(self._c)
    def add(self, target_id, data_path, index=-1, group_method='KEYINGSET', group_name=''):
        if not isinstance(target_id, X.Struct): raise TypeError('KeyingSetPaths.add(): error with argument 1, "target_id" -  expected a ID type')
        if self._k.__dict__.get('_fixed'): raise RuntimeError('Error: Keying set paths cannot be added to a built-in keying set')
        self._k._data(lambda d: d['paths'].append({'of': target_id._h, 'path': data_path, 'index': max(index, 0), 'all': index == -1, 'method': group_method, 'group': group_name})); return self[-1]
    def remove(self, p): i = next(i for i, x in enumerate(self._items()) if x is p); self._k._data(lambda d: d['paths'].pop(i)); del self._c[i]
    def clear(self): self._k._data(lambda d: d['paths'].clear()); self._c.clear()
    active_index = property(lambda self: self._k.__dict__.get('_at', len(self) - 1), lambda self, i: self._k.__dict__.__setitem__('_at', i))
    @property
    def active(self): i = self.active_index; return self[i] if 0 <= i < len(self) else None
    @active.setter
    def active(self, p): self.active_index = next(i for i, x in enumerate(self._items()) if x is p)
@impl('KeyingSetPath')
class KeyingSetPath:
    def _part(key, to=lambda v: v, back=lambda s, v: v):
        def get(self): i = next(i for i, x in enumerate(self._all._items()) if x is self); return back(self, self._all._k._data()['paths'][i].get(key))
        def put(self, v): i = next(i for i, x in enumerate(self._all._items()) if x is self); self._all._k._data(lambda d: d['paths'][i].__setitem__(key, to(v)))
        return property(get, put)
    id = _part('of', lambda o: o._h if o is not None else None, lambda self, h: wrap(self._doc, h) if h is not None else S.scene()); data_path = _part('path'); array_index = _part('index', int); use_entire_array = _part('all', bool); group_method = _part('method'); group = _part('group')
    @property
    def id_type(self): from ._anim import id_type; return id_type(self.id)
_TR = {'Location': ('location',), 'Rotation': ('rotation',), 'Scaling': ('scale',), 'LocRot': ('location', 'rotation'), 'LocScale': ('location', 'scale'), 'RotScale': ('rotation', 'scale'), 'LocRotScale': ('location', 'rotation', 'scale')}
_LABEL = {'LocRotScale': 'Location, Rotation & Scale', 'LocRot': 'Location & Rotation', 'LocScale': 'Location & Scale', 'RotScale': 'Rotation & Scale', 'Scaling': 'Scale', 'LocRotScaleCProp': 'Location, Rotation, Scale & Custom Properties', 'Available': 'Available', 'BUILTIN_KSI_DeltaLocation': 'Delta Location', 'BUILTIN_KSI_DeltaRotation': 'Delta Rotation', 'BUILTIN_KSI_DeltaScale': 'Delta Scale',
          'BUILTIN_KSI_VisualLoc': 'Visual Location', 'BUILTIN_KSI_VisualRot': 'Visual Rotation', 'BUILTIN_KSI_VisualScaling': 'Visual Scale', 'BUILTIN_KSI_VisualLocRot': 'Visual Location & Rotation', 'BUILTIN_KSI_VisualLocRotScale': 'Visual Location, Rotation & Scale', 'BUILTIN_KSI_VisualLocScale': 'Visual Location & Scale', 'BUILTIN_KSI_VisualRotScale': 'Visual Rotation & Scale', 'BUILTIN_KSI_BendyBones': 'B-Bone Shape', 'WholeCharacter': 'Whole Character', 'WholeCharacterSelected': 'Whole Character (Selected Bones Only)'}
_built = []
def built_in():
    if not _built:
        for i in ('Available', 'Location', 'Rotation', 'Scaling', 'LocRot', 'LocRotScale', 'LocRotScaleCProp', 'LocScale', 'RotScale', *(k for k in _LABEL if k.startswith('BUILTIN')), 'WholeCharacter', 'WholeCharacterSelected'): _built.append(free('KeyingSet', None, _n=i, _s=None, _fixed={'id': i, 'name': _LABEL.get(i, i), 'text': '', 'flags': [False, 'Visual' in i, False, False], 'paths': []}))
    return _built
def key_set(ks, frame, delete=False):
    """Keys what a keying set names: its own paths, or for built-in ones the selected objects or bones. How many channels were keyed."""
    from ._anim import keyframe_insert, keyframe_delete, anim_action
    from ._scene import context, selected
    n = 0
    def put(s, path, index=-1, group='', visual=False, available=False):
        nonlocal n
        if delete: n += bool(keyframe_delete(s, path, index, frame)); return
        o = {f for f, on in (('INSERTKEY_VISUAL', visual or ks.use_insertkey_visual), ('INSERTKEY_NEEDED', ks.use_insertkey_needed), ('INSERTKEY_AVAILABLE', available)) if on}; n += bool(keyframe_insert(s, path, index, frame, group, o))
    if not ks.__dict__.get('_fixed'):
        for p in ks._data()['paths']: put(wrap(S.doc, p['of']) if p['of'] is not None else S.scene(), p['path'], -1 if p['all'] else p['index'], p['group'] if p['method'] == 'NAMED' else ks.bl_label if p['method'] == 'KEYINGSET' else '')
        return n
    i = ks._n; pose = S.mode == 'POSE'; what = [b for b in context.object.pose.bones if i == 'WholeCharacter' or b.bone.select] if pose else selected()
    def rot(s): return {'QUATERNION': 'rotation_quaternion', 'AXIS_ANGLE': 'rotation_axis_angle'}.get(s.rotation_mode, 'rotation_euler')
    for s in what:
        g = s.name if pose else 'Object Transforms'
        if i == 'Available':
            o = s.id_data; h, slot = anim_action(o); pre = s._repr_path()
            for path, k, group, sl in X.curve_list(wrap(S.doc, h)) if h is not None else ():
                if sl == slot and (path.startswith(pre + '.') if pose else not path.startswith('pose.')): put(o, path, k, group, available=True)
            continue
        base = i.replace('BUILTIN_KSI_Visual', '').replace('BUILTIN_KSI_', ''); base = {'Loc': 'Location', 'Rot': 'Rotation'}.get(base, base)
        if base.startswith('Delta'): put(s, {'DeltaLocation': 'delta_location', 'DeltaRotation': 'delta_' + rot(s).replace('_axis_angle', '_euler'), 'DeltaScale': 'delta_scale'}[base], group='Delta Transforms'); continue
        if base == 'BendyBones': [put(s, k, group=g) for k in ('bbone_curveinx', 'bbone_curveoutx', 'bbone_curveinz', 'bbone_curveoutz', 'bbone_rollin', 'bbone_rollout', 'bbone_scalein', 'bbone_scaleout', 'bbone_easein', 'bbone_easeout')]; continue
        whole = base in ('LocRotScaleCProp', 'WholeCharacter', 'WholeCharacterSelected')
        for k in _TR['LocRotScale' if whole else base]:
            if whole and base != 'LocRotScaleCProp':
                # Locked channels are left out.
                lock = getattr(s, {'location': 'lock_location', 'rotation': 'lock_rotation', 'scale': 'lock_scale'}[k]); r = rot(s)
                if any(lock) and not (k == 'rotation' and r != 'rotation_euler'): [put(s, r if k == 'rotation' else k, j, g) for j in range(3) if not lock[j]]; continue
            put(s, rot(s) if k == 'rotation' else k, group=g, visual='Visual' in i)
        if whole:
            for k in s.keys():
                if isinstance(s[k], (int, float)) or hasattr(s[k], '__len__') and not isinstance(s[k], (str, dict)): put(s, f'["{k}"]', group=g)
    return n


# ---- motion paths ----
@impl('MotionPath')
class MotionPath:
    points = property(lambda self: self._pts); frame_start = property(lambda self: self._a); frame_end = property(lambda self: self._b); length = property(lambda self: len(self._pts)); use_bone_head = property(lambda self: self._head)
class MotionPoints(bpy_prop_collection):
    _what = 'MotionPath.points'
    def __init__(self, co): self._p = [free('MotionPathVert') for _ in co]; [p._set('co', [float(x) for x in c]) for p, c in zip(self._p, co)]
    def _names(self): return [''] * len(self._p)
    def _items(self): return self._p


def write_path(x, a=0, b=0, points=None, head=True):
    """Gives an object or pose bone its motion path from frame `a` to `b`, or takes it away."""
    if points is None: memo(x).pop('path', None); return
    p = free('MotionPath', x._doc); p.__dict__.update(_pts=MotionPoints(points), _a=a, _b=b + 1, _head=head); memo(x)['path'] = p


# ---- colours of bones ----
@impl('BoneColor')
class BoneColor:
    """Kept with the bone: `_b` is it."""
    palette = property(lambda self: self._b._get('color_palette') or 'DEFAULT')
    @palette.setter
    def palette(self, v):
        if v not in _PALETTES: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {_PALETTES}')
        self._b._set('color_palette', v)
    is_custom = property(lambda self: self.palette == 'CUSTOM')
    @property
    def custom(self):
        c = self.__dict__.get('_custom')
        if c is None: c = self.__dict__['_custom'] = free('ThemeBoneColorSet', self._doc, _b=self._b)
        return c
_PALETTES = ('DEFAULT', *(f'THEME{i:02d}' for i in range(1, 21)), 'CUSTOM')
@impl('ThemeBoneColorSet')
class ColorSet:
    def _c(k):
        def get(self): from mathutils import Color; return X.owned('Color', self, k, self._b._get('color_' + k) or (0, 0, 0))
        def put(self, v): self._b._set('color_' + k, [round(min(max(float(x), 0.0), 1.0) * 255) / 255 for x in v])  # bytes in the file
        return property(get, put)
    normal, select, active = _c('normal'), _c('select'), _c('active')
    def _mu_get(self, key): return self._b._get('color_' + key) or (0.0, 0.0, 0.0)
    def _mu_set(self, key, v): setattr(self, key, v)
def bone_color(b):
    c = b.__dict__.get('_color')
    if c is None: c = b.__dict__['_color'] = free('BoneColor', b._doc, _b=b)
    return c
