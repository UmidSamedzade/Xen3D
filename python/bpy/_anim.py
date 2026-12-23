"""Animation data: actions with slots and layers, F-Curves, keyframes, drivers. A document stores one layer of curves, each naming its slot."""
from _xen3d_lazy import re
import _xen3d as X
from . import _state as S
from ._nla import memo
from ._rna import impl, cls, wrap, sub, mine, free, bpy_prop_collection, forget, reindex, kind_of, fill
from ._nla import CurveModifiers, NlaTracks, PoseMarkers, _kin, _KEYS, _shift, _unique

_ID = {'Object': 'OBJECT', 'Material': 'MATERIAL', 'World': 'WORLD', 'Light': 'LIGHT', 'Camera': 'CAMERA', 'Armature': 'ARMATURE', 'Mesh': 'KEY', 'NodeGroup': 'NODETREE', 'Curve': 'CURVE', 'Image': 'IMAGE', 'Collection': 'COLLECTION',
       'Lattice': 'LATTICE', 'MetaBall': 'META', 'Volume': 'VOLUME', 'PointCloud': 'POINTCLOUD', 'Texture': 'TEXTURE', 'ParticleSettings': 'PARTICLE'}
_PRE = {'OBJECT': 'OB', 'MATERIAL': 'MA', 'WORLD': 'WO', 'LIGHT': 'LA', 'CAMERA': 'CA', 'ARMATURE': 'AR', 'KEY': 'KE', 'NODETREE': 'NT', 'SCENE': 'SC', 'CURVE': 'CU', 'LATTICE': 'LT', 'META': 'MB', 'VOLUME': 'VO', 'POINTCLOUD': 'PT', 'TEXTURE': 'TE', 'PARTICLE': 'PA', 'MESH': 'ME', 'IMAGE': 'IM', 'COLLECTION': 'GR',
        'CURVES': 'CV', 'SPEAKER': 'SK', 'GREASEPENCIL': 'GP', 'LINESTYLE': 'LS', 'MASK': 'MS', 'MOVIECLIP': 'MC', 'CACHEFILE': 'CF', 'LIGHT_PROBE': 'LP', 'SOUND': 'SO', 'UNSPECIFIED': 'XX'}
# Settings of the scene, by the path that leads to them.
_PARTS = {'RenderSettings': 'render', 'ImageFormatSettings': 'render.image_settings', 'BakeSettings': 'render.bake', 'CyclesRenderSettings': 'cycles', 'SceneEEVEE': 'eevee', 'ColorManagedViewSettings': 'view_settings', 'UnitSettings': 'unit_settings', 'SceneDisplay': 'display'}


def owner(s):
    """The datablock that holds the animation of `s`, and the path from it to `s`."""
    if s._h is not None: return wrap(s._doc, s._h), s._repr_path()
    t = type(s).__name__
    if t not in _PARTS and t != 'Scene' and not s._repr_path(): raise TypeError(f'{t} cannot be animated')
    return S.scene(), _PARTS.get(t) or s._repr_path()


_fixed = {}
def _animatable(s, path):
    """Blender keeps some properties from being animated."""
    if not _fixed:
        import json, os
        with open(os.path.join(os.path.dirname(__file__), '_fixed.json')) as f: _fixed.update(json.load(f))
    m = re.fullmatch(r'(?:(.*)\.)?(\w+)(?:\[\d+\])?', path)
    if not m: return True
    try: o = s.path_resolve(m[1]) if m[1] else s
    except (ValueError, AttributeError): return True
    return not any(m[2] in _fixed.get(c.__name__, ()) for c in type(o).__mro__)
def _resolve(s, path, index):
    """(struct that has the property, property name, index, full path) of `path` seen from `s`."""
    from . import _path
    o, head = owner(s); full = f'{head}{"" if not head or path.startswith("[") else "."}{path}'
    m = re.fullmatch(r'(.*)\[(\d+)\]', full)
    if m and index == -1 and not m[1].endswith(('nodes', 'inputs', 'outputs', 'modifiers', 'bones', 'constraints')): full, index = m[1], int(m[2])
    return o, full, index


def id_type(o):
    """What Blender calls the kind of a datablock in slots and keying sets."""
    if o is None: return 'OBJECT'
    if o._h is None: return 'SCENE'
    k = kind_of(o._h); k = X.Struct(o._doc, o._h)._get('kind') if k == 'Block' else k
    return 'CURVES' if k == 'Curve' and X.Struct(o._doc, o._h)._get('kind') == 'HAIR' else _ID.get(k, 'UNSPECIFIED')
def _slot(o): return _PRE[id_type(o)] + (o.name if o._h is not None else 'Scene' if o.name is None else o.name)
def suitable(o, a): p = _slot(o)[:2]; return [s for s in a.slots if s.identifier[:2] in (p, 'XX')] if a else []
# An action without a slot moves nothing: "?" and the last slot's identifier are stored then.
def no_slot(last): return '?' + last.lstrip('?')
def anim_action(o, *a): h, s = X.anim_action(o, *a); return h, '' if s[:1] == '?' else s
def last_slot(o): return X.anim_action(o)[1].lstrip('?')


def fitting_slot(o, a, last='', only=True):
    """The slot an action offers a datablock: the one used before, one named after it, or (for strips and constraints) the only one of its type."""
    s = a._slots(); own = _slot(o); same = [x for x in s if x[:2] in (own[:2], 'XX')]
    return last if last in s else own if own in s else same[0] if len(same) == 1 and (only or same[0][:2] == 'XX') else ''


def _ensure_action(o):
    h, slot = anim_action(o)
    if h is None:
        h = o._doc.create('Action', ('ShapeKeys' if kind_of(o._h) == 'Mesh' else o.name) + 'Action') if o._h is not None else o._doc.create('Action', o.name + 'Action'); anim_action(o, h, _slot(o)); slot = _slot(o)
    if not slot: slot = _slot(o); anim_action(o, None, slot)
    a = wrap(o._doc, h)
    if slot not in a._kept(): a._set_slots(a._slots() + [slot] if slot not in a._slots() else a._slots())
    return a, slot


def _values(o, path, index):
    from . import _path
    v = _path.resolve(o, path)
    if hasattr(v, '__len__') and not isinstance(v, str):
        v = list(v); return list(enumerate(v)) if index == -1 else [(index, v[index])]
    if isinstance(v, str):
        items = [i.identifier for i in _path.enum_items(o, path)]; v = items.index(v) if v in items else 0
    return [(0, float(v))]


_OPTIONS = {'INSERTKEY_NEEDED', 'INSERTKEY_VISUAL', 'INSERTKEY_REPLACE', 'INSERTKEY_AVAILABLE', 'INSERTKEY_CYCLE_AWARE'}
_TRANSFORMS = ('location', 'rotation_euler', 'rotation_quaternion', 'rotation_axis_angle', 'scale')
def visual_value(s, prop):
    """A transform as it shows, with constraints and parents: what visual keying stores."""
    from mathutils import Matrix
    S.fresh(); m = s.matrix_world if type(s).__name__ != 'PoseBone' else s.id_data.convert_space(pose_bone=s, matrix=s.matrix, from_space='POSE', to_space='LOCAL')
    if prop == 'location': return list(m.to_translation())
    if prop == 'scale': return list(m.to_scale())
    if prop == 'rotation_euler': return list(m.to_euler(s.rotation_mode if len(s.rotation_mode) == 3 else 'XYZ', s.rotation_euler))
    q = m.to_quaternion()
    if prop == 'rotation_quaternion':
        q.make_compatible(s.rotation_quaternion); return list(q)
    a, t = q.to_axis_angle(); return [t, *a]
def keyframe_insert(s, path, index, frame, group, options=frozenset(), keytype='KEYFRAME'):
    bad = set(options) - _OPTIONS
    if bad: raise ValueError(f'bpy_struct.keyframe_insert() enum "{sorted(bad)[0]}" not found in {tuple(sorted(_OPTIONS))}')
    try: o, full, index = _resolve(s, path, index); vals = _values(o, full, index)
    except (AttributeError, KeyError, IndexError, ValueError) as e: raise TypeError(f'bpy_struct.keyframe_insert() property "{path}" not found: {e}') from None
    if not _animatable(s, path): raise TypeError(f'bpy_struct.keyframe_insert() property "{path}" not animatable')
    if keytype not in KEY_TYPES: raise ValueError(f'bpy_struct.keyframe_insert() keytype enum "{keytype}" not found in {KEY_TYPES}')
    if 'INSERTKEY_VISUAL' in options and full.rpartition('.')[2] in _TRANSFORMS and (type(s).__name__ == 'PoseBone' or full in _TRANSFORMS): v = visual_value(s, full.rpartition('.')[2]); vals = [(i, v[i]) for i, _ in vals]
    old = anim_action(o); still = X.anim_settle(o._doc, _any(o), False)  # keys do not move anything before the frame changes
    if options & {'INSERTKEY_AVAILABLE', 'INSERTKEY_REPLACE'}:
        if old[0] is None: return False
        a, slot = wrap(o._doc, old[0]), old[1]
    else: a, slot = _ensure_action(o)
    frame = o._doc.frame if frame is None else float(frame); done = False
    if not group: m = re.match(r'pose\.bones\["(.*?)"\]', full); group = m[1] if m else 'Object Transforms' if full in _TRANSFORMS else ''
    whole = isinstance(_first(o, full, index), (bool, str))
    for i, v in vals:
        n = X.curve_find(a, full, i, slot)
        if n is None:
            if options & {'INSERTKEY_AVAILABLE', 'INSERTKEY_REPLACE'}: continue
            n = X.curve_new(a, full, i, group, slot); tint = 'AUTO_YRGB' if full.endswith('rotation_quaternion') else 'AUTO_RGB' if len(_values(o, full, -1)) == 3 else None
            if tint: X.Struct(a._doc, a._h, ('fc', n))._set('color_mode', tint)
        c = sub(cls('FCurve'), a, ('fc', n), _a=a); f = frame
        if 'INSERTKEY_CYCLE_AWARE' in options and any(m.type == 'CYCLES' for m in c.modifiers) and len(c.keyframe_points) > 1:
            r = c.range(); f = r[0] + (f - r[0]) % (r[1] - r[0]) if not r[0] <= f <= r[1] else f
        if options:
            keys = X.key_values(c)[::2]; at = any(abs(k - f) < .01 for k in keys)
            if 'INSERTKEY_REPLACE' in options and not at: continue
            if 'INSERTKEY_NEEDED' in options and keys and abs(X.curve_eval(c, f) - v) < 1e-6: continue
        k = X.key_insert(c, f, float(v), 'CONSTANT' if whole else 'BEZIER'); done = True
        if keytype != 'KEYFRAME': X.Struct(a._doc, a._h, ('kp', n, k))._set('type', keytype)
    if still: X.anim_settle(o._doc, _any(o), True)
    return done
KEY_TYPES = ('KEYFRAME', 'BREAKDOWN', 'MOVING_HOLD', 'EXTREME', 'JITTER', 'GENERATED')


def _first(o, path, index):
    from . import _path
    v = _path.resolve(o, path); return v[0] if hasattr(v, '__len__') and not isinstance(v, str) and len(v) else v


def _any(o): return o if isinstance(o, X.Struct) else None
def keyframe_delete(s, path, index, frame):
    o, full, index = _resolve(s, path, index); h, slot = anim_action(o); frame = o._doc.frame if frame is None else frame
    if h is None: raise RuntimeError(f"Error: No animation data to delete a keyframe from on '{o.name}'")
    done = False; still = X.anim_settle(o._doc, _any(o), False)
    for c in list(_curves(wrap(o._doc, h), slot)):
        if c.data_path == full and index in (-1, c.array_index):
            for i, k in enumerate(X.key_values(c)[::2]):
                if abs(k - frame) < 0.01: X.key_remove_at(c, i); done = True; break
            if not X.key_values(c): FCurves(c._a, slot).remove(c)
    if still: X.anim_settle(o._doc, _any(o), True)
    return done


def driver_add(s, path, index):
    if not _animatable(s, path): raise TypeError(f'bpy_struct.driver_add() property "{path}" not animatable')
    o, full, index = _resolve(s, path, index); vals = _values(o, full, index); out = []
    for i, v in vals:
        n = len(X.driver_list(o)); k = X.driver_new(o, full, i)
        if k == n: X.Struct(o._doc, o._h, ('drv', k))._set('expression', repr(round(float(v), 3)))
        out.append(next(d for d in Drivers(o) if d.data_path == full and d.array_index == i))
    return out if index == -1 and len(vals) > 1 else out[0]
def driver_remove(s, path, index):
    o, full, index = _resolve(s, path, index); done = False
    for i in range(len(X.driver_list(o)) - 1, -1, -1):
        p, k = X.driver_list(o)[i]
        if p == full and index in (-1, k): Drivers(o)._remove(i); done = True
        if done and index != -1: break
    return done


# ---- AnimData ----
@impl('AnimData')
class AnimData:
    _owner = property(lambda self: wrap(self._doc, self._h) if self._h is not None else S.scene())
    @property
    def action(self): h, _ = anim_action(self); return wrap(self._doc, h) if h is not None else None
    @action.setter
    def action(self, a):
        if a is None: self._owner.__dict__['_anim'] = True; return anim_action(self, -1) and None  # the animation data stays, as in Blender
        mine(self._doc, a)
        anim_action(self, a._h, fitting_slot(self._owner, a, last_slot(self), False) or no_slot(last_slot(self) if anim_action(self)[0] is None else ''))
    @property
    def action_slot(self): a = self.action; _, s = anim_action(self); return a.slots.get(s) if a and s else None
    @action_slot.setter
    def action_slot(self, s): anim_action(self, None, s.identifier if s is not None else no_slot(last_slot(self)))
    @property
    def action_suitable_slots(self): return suitable(self._owner, self.action)
    last_slot_identifier = property(last_slot)
    def action_curves(self): a, s = self.action, self.action_slot; return _curves(a, s.identifier) if a is not None and s is not None else []
    drivers = property(lambda self: Drivers(self._owner)); nla_tracks = property(lambda self: NlaTracks(self._owner))
    def _part(i, items=None, what=''):
        def put(self, v):
            if items and v not in items: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {items}')
            a = list(X.anim_settings(self)); a[i] = type(a[i])(v); a[1] = min(max(a[1], 0.0), 1.0); X.anim_settings(self, tuple(a))
        return property(lambda self: X.anim_settings(self)[i], put)
    use_nla = _part(0); action_influence = _part(1); action_blend_type = _part(2, ('REPLACE', 'COMBINE', 'ADD', 'SUBTRACT', 'MULTIPLY')); action_extrapolation = _part(3, ('NOTHING', 'HOLD', 'HOLD_FORWARD'))
    @property
    def action_slot_handle(self): s = self.action_slot; return s.handle if s else 0
    @action_slot_handle.setter
    def action_slot_handle(self, h): self.action_slot = next((s for s in self.action.slots if s.handle == h), None) if self.action else None
    use_tweak_mode = property(lambda self: bool(memo(self._owner).get('tweak')))
    @use_tweak_mode.setter
    def use_tweak_mode(self, v): from ._ops.nla import tweak; tweak(self._owner, bool(v))
    def nla_tweak_strip_time_to_scene(self, frame, invert=False):
        """A frame of the tweaked strip's action in the scene's time; `invert` the other way."""
        t = memo(self._owner).get('tweak')
        if not t: return frame
        s = NlaTracks(self._owner)[t['at'][0]].strips[t['at'][1]]; a, k = s.action_frame_start, s.scale
        return s.frame_start + (frame - a) * k if not invert else a + (frame - s.frame_start) / k
    def fix_paths_rename_all(self, prefix='', old_name='', new_name=''):
        """Paths that name `old_name` in `prefix["old_name"]` name `new_name` from now on."""
        a, b = (f'{prefix}["{n}"]' for n in (old_name, new_name)); act = self.action; every = ([act] if act else []) + [s.action for t in self.nla_tracks for s in t.strips if s.action]
        for c in [c for x in every for l in x.layers for s in l.strips for g in s.channelbags for c in g.fcurves] + list(self.drivers):
            if a in c.data_path: c.data_path = c.data_path.replace(a, b)
        for d in self.drivers:
            for v in d.driver.variables:
                for t in v.targets:
                    if a in (t.data_path or ''): t.data_path = t.data_path.replace(a, b)


# ---- actions ----
@impl('Action')
class Action:
    """Slots that hold no curve yet are remembered beside the document's curves."""
    def _slots(self):
        out = self._kept()
        for *_, s in X.curve_list(self):
            if s and s not in out: out.append(s)
        return out
    def _kept(self): return [s for s in (self._custom_get('_xen:slots') or '').split('\n') if s]
    def _set_slots(self, s): self._custom_set('_xen:slots', '\n'.join(s))
    slots = property(lambda self: Slots(self)); layers = property(lambda self: Layers(self))
    @property
    def fcurves(self): raise AttributeError("'Action' object has no attribute 'fcurves'; Blender 5 keeps them in action.layers[0].strips[0].channelbag(slot).fcurves (bpy_extras.anim_utils.action_get_channelbag_for_slot)")
    is_empty = property(lambda self: not X.curve_list(self)); is_action_layered = True; is_action_legacy = property(lambda self: self.is_empty); pose_markers = property(lambda self: PoseMarkers(self))
    def _span(self): f = [k for i in range(len(X.curve_list(self))) for k in X.key_values(sub(cls('FCurve'), self, ('fc', i), _a=self))[::2]]; return (min(f), max(f)) if f else (0.0, 0.0)
    @property
    def curve_frame_range(self): from mathutils import Vector; return Vector(self._span())
    @property
    def frame_range(self): from mathutils import Vector; r = self._get('manual_range'); return Vector(r if r else self._span())
    @property
    def use_frame_range(self): return bool(self._get('manual_range'))
    @use_frame_range.setter
    def use_frame_range(self, v): self._set('manual_range', list(self.frame_range) if v else None)
    @property
    def frame_start(self): return self.frame_range[0]
    @frame_start.setter
    def frame_start(self, v): self.__dict__['_fs'] = v; r = self.frame_range; self._set('manual_range', [float(v), max(r[1], float(v))])
    @property
    def frame_end(self): return self.frame_range[1]
    @frame_end.setter
    def frame_end(self, v): r = self.frame_range; self._set('manual_range', [min(r[0], float(v)), float(v)])
    use_cyclic = property(lambda self: bool(self._custom_get('_xen:cyclic')), lambda self, v: self._custom_set('_xen:cyclic', bool(v)))
    def _all(self): return [sub(cls('FCurve'), self, ('fc', i), _a=self) for i in range(len(X.curve_list(self)))]
    def deselect_keys(self):
        for c in self._all(): X.curve_keys(c, [(*k[:7], 0, *k[8:]) for k in X.curve_keys(c)], False)
    def flip_with_pose(self, object):
        """Mirrors a pose or animation: channels of left bones go to right ones, turned about the armature's X axis."""
        from ._ops.slide import flip_action
        flip_action(self, object)
    def fcurve_ensure_for_datablock(self, datablock, data_path, index=0, group_name=''):
        anim_action(datablock, self._h, anim_action(datablock)[1] or _slot(datablock)); s = anim_action(datablock)[1]
        if s not in self._slots(): self._set_slots(self._slots() + [s])
        return FCurves(self, s).ensure(data_path, index=index, group_name=group_name)


class Slots(bpy_prop_collection):
    _what = 'ActionSlots'
    def __init__(self, a): self._a = a
    def _names(self): return self._a._slots()
    def _items(self):
        c = self._a.__dict__.setdefault('_sl', {}); return [c.setdefault(s, None) or c.__setitem__(s, free('ActionSlot', self._a._doc, _a=self._a, _s=s)) or c[s] for s in self._names()]
    def new(self, id_type, name):
        base = _PRE.get(id_type, 'XX') + name; s, i = base, 1; have = self._names()
        while s in have: s = f'{base}.{i:03d}'; i += 1
        self._a._set_slots(have + [s]); return self[s]
    def remove(self, slot):
        for i in range(len(X.curve_list(self._a)) - 1, -1, -1):
            if X.curve_list(self._a)[i][3] == slot._s: X.curve_remove(self._a, i); [reindex(self._a, h, i) for h in (('fc',), ('kp',), ('fmod', 'fc'), ('fpoint', 'fc'))]
        self._a._set_slots([s for s in self._names() if s != slot._s]); self._a.__dict__.get('_sl', {}).pop(slot._s, None)
    active = property(lambda self: self[0] if len(self) else None)


@impl('ActionSlot')
class ActionSlot:
    @property
    def identifier(self): return self._s
    @identifier.setter
    def identifier(self, v):
        a = self._a; old = self._s; s = [v if x == old else x for x in a._slots()]
        for i, c in enumerate(X.curve_list(a)):
            if c[3] == old: X.Struct(a._doc, a._h, ('fc', i))._set('slot', v)
        a._set_slots(s); d = a.__dict__['_sl']; d.pop(old, None); d[v] = self
        for k in a._doc.uses(a._h):
            o = wrap(a._doc, k)
            if anim_action(o)[1] == old: anim_action(o, None, v)
        self._s = v
    name_display = property(lambda self: self._s[2:], lambda self, v: setattr(self, 'identifier', self._s[:2] + v)); handle = property(lambda self: self._a._slots().index(self._s) + 1)
    target_id_type = property(lambda self: next((k for k, v in _PRE.items() if v == self._s[:2]), 'UNSPECIFIED'))
    def users(self): return [o for k in self._a._doc.uses(self._a._h) if anim_action(o := wrap(self._a._doc, k))[1] == self._s]
    def __eq__(self, o): return isinstance(o, X.Struct) and getattr(o, '_s', 0) == self._s and getattr(o, '_a', 0) == self._a
    __hash__ = object.__hash__


class Layers(bpy_prop_collection):
    _what = 'ActionLayers'
    def __init__(self, a): self._a = a
    def _names(self): return ['Layer'] if len(self) else []
    def __len__(self): return int(bool(X.curve_list(self._a)) or bool(self._a._custom_get('_xen:layer')))
    def _items(self): return [Layer(self._a)] * len(self)
    def new(self, name):
        if len(self): raise RuntimeError('Error: An Action may not have more than one layer')
        self._a._custom_set('_xen:layer', 1); return Layer(self._a)
    def remove(self, l): [X.curve_remove(self._a, 0) for _ in X.curve_list(self._a)]; self._a._custom_del('_xen:layer'); forget(self._a, ('fc',))
class Layer:
    name = 'Layer'
    def __init__(self, a): self._a = a
    strips = property(lambda self: Strips(self._a))
class Strips(bpy_prop_collection):
    _what = 'ActionStrips'
    def __init__(self, a): self._a = a
    def _names(self): return ['']
    def _items(self): return [Strip(self._a)]
    def new(self, type='KEYFRAME', start=0.0, end=0.0): return Strip(self._a)
class Strip:
    type = 'KEYFRAME'
    def __init__(self, a): self._a = a
    channelbags = property(lambda self: Bags(self._a))
    def channelbag(self, slot, ensure=False): return Bag(self._a, slot._s) if ensure or any(c[3] == slot._s for c in X.curve_list(self._a)) else None
    def key_insert(self, slot, data_path, array_index, value, time): c = FCurves(self._a, slot._s).ensure(data_path, index=array_index); c.keyframe_points.insert(time, value); return True
class Bags(bpy_prop_collection):
    _what = 'ActionChannelbags'
    def __init__(self, a): self._a = a
    def _names(self): return [''] * len(self._items())
    def _items(self): return [Bag(self._a, s) for s in dict.fromkeys(c[3] for c in X.curve_list(self._a))]
    def new(self, slot): return Bag(self._a, slot._s)
    def remove(self, b): b.fcurves.clear()
class Bag:
    def __init__(self, a, s): self._a, self._s = a, s
    slot = property(lambda self: self._a.slots.get(self._s)); slot_handle = property(lambda self: self.slot.handle); fcurves = property(lambda self: FCurves(self._a, self._s)); groups = property(lambda self: Groups(self._a, self._s))


def _curves(a, slot): return [sub(cls('FCurve'), a, ('fc', i), _a=a) for i, c in enumerate(X.curve_list(a)) if c[3] == slot]
def _find(a, path, index, slot): i = X.curve_find(a, path, index, slot); return None if i is None else sub(cls('FCurve'), a, ('fc', i), _a=a)


class FCurves(bpy_prop_collection):
    _what = 'ActionChannelbagFCurves'
    def __init__(self, a, slot): self._a, self._s = a, slot
    def _names(self): return [''] * len(self)
    def _items(self): return _curves(self._a, self._s)
    def new(self, data_path, *, index=0, group_name=''): return sub(cls('FCurve'), self._a, ('fc', X.curve_new(self._a, data_path, index, group_name, self._s)), _a=self._a)
    def ensure(self, data_path, *, index=0, group_name=''): return self.find(data_path, index=index) or self.new(data_path, index=index, group_name=group_name)
    def find(self, data_path, *, index=0): return _find(self._a, data_path, index, self._s)
    def remove(self, c): i = c._n; X.curve_remove(self._a, i); [reindex(self._a, h, i) for h in (('fc',), ('kp',), ('fmod', 'fc'), ('fpoint', 'fc'))]
    def clear(self):
        for c in reversed(self._items()): self.remove(c)


class Groups(bpy_prop_collection):
    _what = 'ActionChannelbagGroups'
    def __init__(self, a, s): self._a, self._s = a, s
    def _names(self): return list(dict.fromkeys(c[2] for c in X.curve_list(self._a) if c[3] == self._s and c[2]))
    def _items(self): return [Group(self._a, self._s, n) for n in self._names()]
    def new(self, name): return Group(self._a, self._s, name)
class Group:
    """Channels under one name; a group without channels lives only in the script."""
    def __init__(self, a, s, n): self.__dict__.update(_a=a, _s=s, _n=n)
    channels = property(lambda self: [c for c in _curves(self._a, self._s) if c._get('group') == self._n])
    @property
    def name(self): return self._n
    @name.setter
    def name(self, v): l = self.channels; [c._set('group', v) for c in l]; self.__dict__['_n'] = v
    def _flags(self): return self._a.__dict__.setdefault('_groups', {}).setdefault((self._s, self._n), {})
    def _flag(k, d): return property(lambda self: self._flags().get(k, d), lambda self, v: self._flags().__setitem__(k, v))
    select = _flag('select', True); lock = _flag('lock', False); show_expanded = _flag('show_expanded', False); show_expanded_graph = _flag('show_expanded_graph', False); use_pin = _flag('use_pin', False); color_set = _flag('color_set', 'DEFAULT')
    @property
    def mute(self): l = self.channels; return bool(l) and self._flags().get('mute', False)
    @mute.setter
    def mute(self, v): self._flags()['mute'] = bool(v); [setattr(c, 'mute', bool(v)) for c in self.channels]
    def __eq__(self, o): return isinstance(o, Group) and (o._a, o._s, o._n) == (self._a, self._s, self._n)
    __hash__ = None


@impl('FCurve')
class FCurve:
    """A curve of an action, or a driver's curve."""
    _n = property(lambda self: X.place_of(self)[-1])
    driver = None
    keyframe_points = property(lambda self: Keys(self))
    @property
    def group(self): g = self._get('group'); return Group(self._a, self._get('slot'), g) if g else None
    @group.setter
    def group(self, g): self._set('group', g.name if g is not None else '')
    modifiers = property(lambda self: CurveModifiers(self))
    is_empty = property(lambda self: not X.key_values(self) and not len(self.modifiers) and not self.sampled_points); sampled_points = property(lambda self: Samples(self))
    @property
    def is_valid(self): return self._get('is_valid') is not False
    @is_valid.setter
    def is_valid(self, v): self._set('is_valid', bool(v))
    @property
    def extrapolation(self): return self._get('extrapolation') or 'CONSTANT'
    @extrapolation.setter
    def extrapolation(self, v):
        if v not in ('CONSTANT', 'LINEAR'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'CONSTANT\', \'LINEAR\')')
        self._set('extrapolation', v); X.curve_update(self)
    def _ui(k, d, to=bool): return property(lambda self: d if (v := self._get(k)) is None else v, lambda self, v: self._set(k, to(v)) and None)
    select = _ui('select', True); lock = _ui('lock', False); hide = _ui('hide', False)
    def evaluate(self, frame): return X.curve_eval(self, frame)
    def update(self): X.curve_update(self, True)
    def range(self): from mathutils import Vector; k = X.key_values(self)[::2] or [p.co[0] for p in self.sampled_points]; return Vector((k[0], k[-1]) if k else (0, 0))
    def update_autoflags(self, data): X.curve_update(self)
    def _repr_path(self): return ''
    def bake(self, start, end, *, step=1.0, remove='IN_RANGE'):
        """Keys at every `step`, holding what the curve gave there."""
        if start >= end: raise RuntimeError(f'Error: Invalid frame range ({start} - {end})')
        t = []; f = float(start)
        while f <= end: t.append(f); f += step
        v = X.curve_sample(self, t); k = X.curve_keys(self); out = [x for x in k if remove == 'NONE' or remove == 'OUT_RANGE' and start <= x[0][0] <= end or remove == 'IN_RANGE' and not start <= x[0][0] <= end]
        have = {round(x, 2) for x in t}; X.curve_keys(self, [x for x in out if round(x[0][0], 2) not in have] + [plain_key(a, b) for a, b in zip(t, v)])
    def convert_to_samples(self, start, end):
        if start >= end: raise RuntimeError(f'Error: Invalid frame range ({start} - {end})')
        t = [float(x) for x in range(int(start), int(end))]; self._set('samples', [x for p in zip(t, X.curve_sample(self, t)) for x in p]); X.curve_keys(self, [plain_key(a, b, 'LINEAR') for a, b in zip(t, X.curve_sample(self, t))])
    def convert_to_keyframes(self, start, end):
        if start >= end: raise RuntimeError(f'Error: Invalid frame range ({start} - {end})')
        t = [float(x) for x in range(int(start), int(end))]; v = X.curve_sample(self, t); self._set('samples', None); X.curve_keys(self, [plain_key(a, b, 'LINEAR') for a, b in zip(t, v)])
def plain_key(f, v, interp='BEZIER', kind=0): return ((f, v), (f - 1, v), (f + 1, v), interp, 'AUTO', 'AUTO_CLAMPED', 'AUTO_CLAMPED', 0, kind, (1.70158, .8, 4.1))
class Samples(bpy_prop_collection):
    """A sampled curve keeps a value for each frame; it is evaluated as a straight line through them."""
    _what = 'FCurve.sampled_points'
    def __init__(self, c): v = c._get('samples') or (); self._v = [(v[i], v[i + 1]) for i in range(0, len(v), 2)]
    def _names(self): return [''] * len(self._v)
    def _items(self): return [_sample(self, p) for p in self._v]
def _sample(s, p): q = free('FCurveSample'); q._set('co', [float(x) for x in p]); return q


class Keys(bpy_prop_collection):
    _what = 'FCurveKeyframePoints'
    def __init__(self, c): self._c = c
    def __len__(self): return self._c._get('count') if not self._c._get('samples') else 0
    def _names(self): return [''] * len(self)
    def _head(self): k, *n = X.place_of(self._c); return (_KEYS[k], *n)
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return _kin(self._c, cls('Keyframe'), self._head() + (i % n,))
    def _items(self): h = self._head(); c = cls('Keyframe'); return [_kin(self._c, c, h + (i,)) for i in range(len(self))]
    def insert(self, frame, value, options=frozenset(), keyframe_type='KEYFRAME'):
        bad = set(options) - {'REPLACE', 'NEEDED', 'FAST'}
        if bad: raise TypeError(f'FCurveKeyframePoints.insert(): enum "{sorted(bad)[0]}" not found in (\'REPLACE\', \'NEEDED\', \'FAST\')')
        n = len(self)
        if options:
            t = X.key_values(self._c)[::2]; at = next((i for i, k in enumerate(t) if abs(k - frame) < .01), None)
            if 'REPLACE' in options and at is None or 'NEEDED' in options and t and abs(X.curve_eval(self._c, frame) - value) < 1e-6: return self[at] if at is not None else None
        i = X.key_insert(self._c, frame, value)
        if len(self) > n: _shift(self._c, self._head(), i, 1)
        k = self[i]
        if keyframe_type != 'KEYFRAME': k.type = keyframe_type
        return k
    def add(self, count=1): X.keys_add(self._c, count)
    def remove(self, k, fast=False): i = X.place_of(k)[-1]; X.key_remove_at(self._c, i); reindex(self._c, self._head(), i)
    def clear(self): X.curve_keys(self._c, []); forget(self._c, self._head())
    def sort(self): X.curve_update(self._c)
    handles_recalc = sort
    def deduplicate(self):
        """Of keys on one frame the last stays."""
        out = []
        for k in X.curve_keys(self._c):
            if out and k[0][0] - out[-1][0][0] <= .01: out[-1] = k
            else: out.append(k)
        X.curve_keys(self._c, out, False)
    def foreach_get(self, attr, out):
        if attr != 'co': return bpy_prop_collection.foreach_get(self, attr, out)
        import numpy as np
        fill(out, np.array(X.key_values(self._c), 'f4'), attr)
    def foreach_set(self, attr, v):
        if attr != 'co': return bpy_prop_collection.foreach_set(self, attr, v)
        X.key_values(self._c, [float(x) for x in v])


@impl('Keyframe')
class Keyframe:
    def _repr_path(self): return ''


# ---- drivers ----
class Drivers(bpy_prop_collection):
    _what = 'AnimDataDrivers'
    def __init__(self, o): self._o = o
    def _names(self): return [''] * len(self)
    def _items(self): return [sub(cls('FCurve'), self._o, ('drv', i), _o=self._o, _a=self._o, driver=self._drv(i)) for i in range(len(X.driver_list(self._o)))]
    def _drv(self, i): return sub_driver(self._o, i)
    def find(self, data_path, *, index=0): return next((d for d in self._items() if d.data_path == data_path and d.array_index == index), None)
    def new(self, data_path, *, index=0): X.driver_new(self._o, data_path, index); return self.find(data_path, index=index)
    def from_existing(self, *, src_driver=None):
        """A copy of a driver, from here or another datablock."""
        if src_driver is None: raise RuntimeError('Error: No valid driver data to create copy of')
        d = self[X.driver_new(self._o, src_driver.data_path, src_driver.array_index, True)]; a, b = src_driver.driver, d.driver; b.type = a.type; b.expression = a.expression
        while len(b.variables): b.variables.remove(b.variables[0])
        for v in a.variables:
            n = b.variables.new(); n.name = v.name; n.type = v.type
            for t, q in zip(n.targets, v.targets): t.id = q.id; [setattr(t, k, getattr(q, k)) for k in ('data_path', 'bone_target', 'transform_type', 'transform_space', 'rotation_mode')]
        X.curve_keys(d, X.curve_keys(src_driver)); [d.modifiers.remove(d.modifiers[0]) for _ in range(len(d.modifiers))]
        for m in src_driver.modifiers:
            n = d.modifiers.new(m.type); [n._set(k, m._get(k)) for k, p in m.bl_rna.properties.items() if not p.is_readonly and p.type != 'COLLECTION' and m._get(k) is not None]
        d.extrapolation = src_driver.extrapolation; return d
    def remove(self, d): self._remove(self._items().index(d))
    def _remove(self, i):
        X.driver_remove(self._o, i)
        for k in (('drv',), ('dvar',), ('dtgt',), ('dkey',), ('fmod', 'drv'), ('fpoint', 'drv')): reindex(self._o, k, i)
        self._o.__dict__.pop('_drivers', None)


_code, _busy, _failed, _gave = {}, [], set(), []
def python_drivers(doc, frame):
    if _busy: return
    any = S.scene(); own = {k for k in S.driver_namespace if k[:2] != '__'}; given = {}; _busy.append(1); _failed.clear()
    try:
        for _ in range(8):  # a driver may read what another one drives
            new = {}
            for h, i, v in X.driver_inputs(any, own, frame):
                o = wrap(doc, h) if h is not None else S.scene(); d = sub_driver(o, i); new[h, i] = _run(o, d, dict(v), frame)
            if not new:
                if _gave and not given: X.driver_given(any, []); _gave.clear()
                break
            X.driver_given(any, [(*k, v) for k, v in new.items()]); _gave.append(1)
            if new == given: break
            given = new
    finally: _busy.pop()
def _names():
    import math, sys
    from . import app
    if 'bpy' not in S.driver_namespace: _base.update({k: getattr(math, k) for k in dir(math) if k[:2] != '__'}, bpy=sys.modules['bpy'], clamp=lambda x, a=0.0, b=1.0: min(max(x, a), b), lerp=lambda a, b, t: a * (1 - t) + b * t, smoothstep=lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(min(max((x - a) / (b - a), 0.0), 1.0) if b != a else float(x >= b)))
    return {**_base, **S.driver_namespace}
_base = {}
def _run(o, d, v, frame):
    from . import _path
    e = d.expression; path = d._get('data_path'); key = (o._h, path, d._get('array_index'))
    try:
        if e not in _code: _code[e] = compile(e.strip(), '<driver>', 'eval')
        if d.use_self: h = path.rpartition('.')[0] if path[-1:] != ']' else path[:path.rfind('[')]; v['self'] = _path.resolve(o, h) if h else o
        r = float(eval(_code[e], _names(), {'frame': frame, **v})); _failed.discard(key); return r if r - r == 0 else 0.0
    except Exception as x:
        if (key, e) not in S.problems: S.problems.add((key, e)); import sys; print(f'xen3d: driver on {path!r}: {type(x).__name__}: {x} in expression {e!r}; it gives 0', file=sys.stderr)
        _failed.add(key); return 0.0


def _valid(d):
    S.fresh(); path, i = d._get('data_path'), d._get('array_index')
    if (d._o._h, path, i) in _failed: return False
    if d.type != 'SCRIPTED': return True
    try: eval(compile(d.expression.strip(), '<driver>', 'eval'), _names(), {'frame': S.doc.frame, 'self': None, **{v.name: 1.0 for v in d.variables}}); return True
    except (NameError, SyntaxError, TypeError, ZeroDivisionError) as x: return type(x) is ZeroDivisionError and len(d.variables) > 0 or type(x) is TypeError and d.use_self
    except Exception: return True
def sub_driver(o, i):
    c = o.__dict__.setdefault('_drivers', {}); d = c.get(i)
    if d is None: d = c[i] = cls('Driver')(o._doc, o._h, ('drv', i)); d._o = o; d._i = i
    return d


@impl('Driver')
class Driver:
    variables = property(lambda self: Variables(self)); is_valid = property(lambda self: _valid(self), lambda self, v: None); is_simple_expression = True
    def _repr_path(self): return ''
class Variables(bpy_prop_collection):
    _what = 'ChannelDriverVariables'
    def __init__(self, d): self._d = d
    def _names(self): return [v.name for v in self._items()]
    def _items(self): d = self._d; return [sub(cls('DriverVariable'), d._o, ('dvar', d._i, j), _o=d._o, _k=(d._i, j)) for j in range(X.driver_vars(d._o, d._i))]
    def new(self): X.driver_vars(self._d._o, self._d._i, True); return self[-1]
    def remove(self, v): X.driver_vars(self._d._o, self._d._i, False, self._items().index(v)); forget(self._d._o, ('dvar', self._d._i)); forget(self._d._o, ('dtgt', self._d._i))
@impl('DriverVariable')
class DriverVariable:
    targets = property(lambda self: [sub(cls('DriverTarget'), self._o, ('dtgt', *self._k, t)) for t in range(self._get('count'))]); is_name_valid = True
@impl('DriverTarget')
class DriverTarget:
    @property
    def id(self):
        v = self._get('id'); o = wrap(self._doc, v.h) if v else None; return o.shape_keys if o is not None and self.__dict__.get('id_type_') == 'KEY' else o
    @id.setter
    def id(self, v):
        if v is not None and v._h is None: raise X.Error('not supported by Xen3D: scene properties as driver targets; put the value on an object')
        self._set('id', v); self.__dict__['id_type_'] = v.id_type if v is not None else 'OBJECT'
    @property
    def id_type(self): return self.__dict__.get('id_type_', 'OBJECT')
    @id_type.setter
    def id_type(self, v): self.__dict__['id_type_'] = v
