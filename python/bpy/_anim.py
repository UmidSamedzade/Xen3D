"""Animation data: actions with slots and layers, F-Curves, keyframes, drivers. A document stores one layer of curves, each naming its slot."""
import re
import _xen3d as X
from . import _state as S
from ._rna import impl, cls, wrap, sub, free, bpy_prop_collection, EmptyCollection, forget, reindex, kind_of, fill, _live

_ID = {'Object': 'OBJECT', 'Material': 'MATERIAL', 'World': 'WORLD', 'Light': 'LIGHT', 'Camera': 'CAMERA', 'Armature': 'ARMATURE', 'Mesh': 'KEY', 'NodeGroup': 'NODETREE', 'Curve': 'CURVE'}
_PRE = {'OBJECT': 'OB', 'MATERIAL': 'MA', 'WORLD': 'WO', 'LIGHT': 'LA', 'CAMERA': 'CA', 'ARMATURE': 'AR', 'KEY': 'KE', 'NODETREE': 'NT', 'SCENE': 'SC', 'CURVE': 'CU', 'UNSPECIFIED': 'XX'}


def owner(s):
    """The datablock that holds the animation of `s`, and the path from it to `s`."""
    o = s.id_data if s._h is None or not hasattr(s, '_holder') else wrap(s._doc, s._h)
    t = type(s).__name__
    if s._h is None and t != 'Scene' and not hasattr(s, '_repr_path'): raise TypeError(f'{t} cannot be animated')
    return wrap(s._doc, s._h) if s._h is not None else S.scene(), s._repr_path()


def _resolve(s, path, index):
    """(struct that has the property, property name, index, full path) of `path` seen from `s`."""
    from . import _path
    o, head = owner(s); full = f'{head}{"" if not head or path.startswith("[") else "."}{path}'
    m = re.fullmatch(r'(.*)\[(\d+)\]', full)
    if m and index == -1 and not m[1].endswith(('nodes', 'inputs', 'outputs', 'modifiers', 'bones', 'constraints')): full, index = m[1], int(m[2])
    return o, full, index


def _slot(o): return (_PRE[_ID.get(kind_of(o._h), 'UNSPECIFIED')] if o._h is not None else 'SC') + (o.name if o._h is not None else 'Scene')


def _ensure_action(o, frame_name=None):
    h, slot = X.anim_action(o)
    if h is None:
        h = o._doc.create('Action', ('ShapeKeys' if kind_of(o._h) == 'Mesh' else o.name) + 'Action'); X.anim_action(o, h, _slot(o)); slot = _slot(o)
    if not slot: slot = _slot(o); X.anim_action(o, None, slot)
    return wrap(o._doc, h), slot


def _values(o, path, index):
    from . import _path
    v = _path.resolve(o, path)
    if hasattr(v, '__len__') and not isinstance(v, str):
        v = list(v); return list(enumerate(v)) if index == -1 else [(index, v[index])]
    if isinstance(v, str):
        items = [i.identifier for i in _path.enum_items(o, path)]; v = items.index(v) if v in items else 0
    return [(0, float(v))]


def keyframe_insert(s, path, index, frame, group):
    if s._h is None: raise X.Error(f'not supported by Xen3D: keyframes on {type(s).__name__}; animate an object, armature, material, light, camera or shape key')
    o, full, index = _resolve(s, path, index)
    try: vals = _values(o, full, index)
    except (AttributeError, KeyError, IndexError) as e: raise TypeError(f'bpy_struct.keyframe_insert() property "{path}" not found: {e}') from None
    a, slot = _ensure_action(o); frame = o._doc.frame if frame is None else float(frame)
    if not group: m = re.match(r'pose\.bones\["(.*?)"\]', full); group = m[1] if m else 'Object Transforms' if full in ('location', 'rotation_euler', 'rotation_quaternion', 'rotation_axis_angle', 'scale') else ''
    whole = isinstance(_first(o, full, index), (int, bool, str))
    for i, v in vals:
        c = _find(a, full, i, slot); n = c._n if c is not None else X.curve_new(a, full, i, group, slot)
        X.key_insert(sub(cls('FCurve'), a, ('fc', n), _a=a), frame, float(v), 'CONSTANT' if whole else 'BEZIER')
    return True


def _first(o, path, index):
    from . import _path
    v = _path.resolve(o, path); return v[0] if hasattr(v, '__len__') and not isinstance(v, str) and len(v) else v


def keyframe_delete(s, path, index, frame):
    o, full, index = _resolve(s, path, index); h, slot = X.anim_action(o); frame = o._doc.frame if frame is None else frame
    if h is None: raise RuntimeError(f"Error: No animation data to delete a keyframe from on '{o.name}'")
    done = False
    for c in list(_curves(wrap(o._doc, h), slot)):
        if c.data_path == full and index in (-1, c.array_index):
            for i, k in enumerate(X.key_values(c)[::2]):
                if abs(k - frame) < 0.01: X.key_remove_at(c, i); done = True; break
            if not X.key_values(c): FCurves(c._a, slot).remove(c)
    return done


def driver_add(s, path, index):
    o, full, index = _resolve(s, path, index); vals = _values(o, full, index); out = []
    for i, _ in vals: X.driver_new(o, full, i); out.append(next(d for d in Drivers(o) if d.data_path == full and d.array_index == i))
    return out if index == -1 and len(vals) > 1 else out[0]
def driver_remove(s, path, index):
    o, full, index = _resolve(s, path, index); done = False
    for i in range(len(X.driver_list(o)) - 1, -1, -1):
        p, k = X.driver_list(o)[i]
        if p == full and index in (-1, k): Drivers(o)._remove(i); done = True
    return done


# ---- AnimData ----
@impl('AnimData')
class AnimData:
    _owner = property(lambda self: wrap(self._doc, self._h) if self._h is not None else S.scene())
    @property
    def action(self): h, _ = X.anim_action(self); return wrap(self._doc, h) if h is not None else None
    @action.setter
    def action(self, a):
        if a is None: return X.anim_action(self, -1) and None
        # As Blender: the slot used before, else one named after this datablock, else the only one of this type.
        _, last = X.anim_action(self); s = a._slots(); own = _slot(self._owner); pre = own[:2]; same = [x for x in s if x[:2] in (pre, 'XX')]
        X.anim_action(self, a._h, last if last in s else own if own in s else same[0] if len(same) == 1 else '')
        if not s: X.anim_action(self, None, '')
    @property
    def action_slot(self): a = self.action; _, s = X.anim_action(self); return a.slots.get(s) if a and s else None
    @action_slot.setter
    def action_slot(self, s): X.anim_action(self, None, s.identifier if s is not None else '')
    @property
    def action_suitable_slots(self): a = self.action; p = _slot(self._owner)[:2]; return [s for s in a.slots if s.identifier[:2] in (p, 'XX')] if a else []
    last_slot_identifier = property(lambda self: X.anim_action(self)[1])
    drivers = property(lambda self: Drivers(self._owner)); nla_tracks = property(lambda self: NlaTracks())


class NlaTracks(EmptyCollection):
    def __init__(self): self._what = 'NlaTracks'


# ---- actions ----
@impl('Action')
class Action:
    """Slots that hold no curve yet are remembered beside the document's curves."""
    def _slots(self):
        out = [s for s in self.get('_xen_slots', [])] if False else list((self._custom_get('_xen:slots') or '').split('\n')); out = [s for s in out if s]
        for *_, s in X.curve_list(self):
            if s and s not in out: out.append(s)
        return out
    def _set_slots(self, s): self._custom_set('_xen:slots', '\n'.join(s))
    slots = property(lambda self: Slots(self)); layers = property(lambda self: Layers(self))
    @property
    def fcurves(self): raise AttributeError("'Action' object has no attribute 'fcurves'; Blender 5 keeps them in action.layers[0].strips[0].channelbag(slot).fcurves (bpy_extras.anim_utils.action_get_channelbag_for_slot)")
    is_empty = property(lambda self: not X.curve_list(self)); is_action_layered = True; is_action_legacy = property(lambda self: self.is_empty); pose_markers = property(lambda self: EmptyCollection('Action.pose_markers'))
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
    def fcurve_ensure_for_datablock(self, datablock, data_path, index=0, group_name=''):
        X.anim_action(datablock, self._h, X.anim_action(datablock)[1] or _slot(datablock)); s = X.anim_action(datablock)[1]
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
            if X.curve_list(self._a)[i][3] == slot._s: X.curve_remove(self._a, i); reindex(self._a, ('fc',), i)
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
            if X.anim_action(o)[1] == old: X.anim_action(o, None, v)
        self._s = v
    name_display = property(lambda self: self._s[2:], lambda self, v: setattr(self, 'identifier', self._s[:2] + v)); handle = property(lambda self: self._a._slots().index(self._s) + 1)
    target_id_type = property(lambda self: next((k for k, v in _PRE.items() if v == self._s[:2]), 'UNSPECIFIED'))
    def users(self): return [o for k in self._a._doc.uses(self._a._h) if X.anim_action(o := wrap(self._a._doc, k))[1] == self._s]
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
def _find(a, path, index, slot): return next((c for c in _curves(a, slot) if c.data_path == path and c.array_index == index), None)


class FCurves(bpy_prop_collection):
    _what = 'ActionChannelbagFCurves'
    def __init__(self, a, slot): self._a, self._s = a, slot
    def _names(self): return [''] * len(self)
    def _items(self): return _curves(self._a, self._s)
    def new(self, data_path, *, index=0, group_name=''): return sub(cls('FCurve'), self._a, ('fc', X.curve_new(self._a, data_path, index, group_name, self._s)), _a=self._a)
    def ensure(self, data_path, *, index=0, group_name=''): return self.find(data_path, index=index) or self.new(data_path, index=index, group_name=group_name)
    def find(self, data_path, *, index=0): return _find(self._a, data_path, index, self._s)
    def remove(self, c): i = c._n; X.curve_remove(self._a, i); forget(self._a, ('kp', i)); reindex(self._a, ('fc',), i); reindex(self._a, ('kp',), i)
    def clear(self):
        for c in reversed(self._items()): self.remove(c)


class Groups(bpy_prop_collection):
    _what = 'ActionChannelbagGroups'
    def __init__(self, a, s): self._a, self._s = a, s
    def _names(self): return list(dict.fromkeys(c[2] for c in X.curve_list(self._a) if c[3] == self._s and c[2]))
    def _items(self): return [Group(self._a, self._s, n) for n in self._names()]
    def new(self, name): return Group(self._a, self._s, name)
class Group:
    def __init__(self, a, s, n): self._a, self._s, self.name = a, s, n
    channels = property(lambda self: [c for c in _curves(self._a, self._s) if c._get('group') == self.name])


@impl('FCurve')
class FCurve:
    """A curve of an action, or a driver's curve."""
    @property
    def _n(self):
        # The position moves when curves before it are removed, so it is asked for each time.
        for i in range(len(X.curve_list(self._a))):
            if _live.get((id(self._doc), self._h, ('fc', i))) is self: return i
        raise ReferenceError('the F-Curve has been removed')
    driver = None
    keyframe_points = property(lambda self: Keys(self))
    @property
    def group(self): g = self._get('group'); return Group(self._a, self._get('slot'), g) if g else None
    @group.setter
    def group(self, g): self._set('group', g.name if g is not None else '')
    @property
    def modifiers(self): return CurveModifiers(self)
    is_valid = True; is_empty = property(lambda self: not X.key_values(self))
    @property
    def extrapolation(self): return self._get('extrapolation') or 'CONSTANT'
    @extrapolation.setter
    def extrapolation(self, v):
        if v not in ('CONSTANT', 'LINEAR'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'CONSTANT\', \'LINEAR\')')
        self._set('extrapolation', v); X.curve_update(self)
    def evaluate(self, frame): return X.curve_eval(self, frame)
    def update(self): X.curve_update(self)
    def range(self): from mathutils import Vector; k = X.key_values(self)[::2]; return Vector((k[0], k[-1]) if k else (0, 0))
    def _repr_path(self): return ''


class CurveModifiers(bpy_prop_collection):
    """Only endless repetition (CYCLES) exists."""
    _what = 'FCurveModifiers'
    def __init__(self, c): self._c = c
    def _names(self): return ['Cycles'] * len(self)
    def __len__(self): return int(bool(self._c._get('cycles')))
    def _items(self): return [CyclesModifier(self._c)] * len(self)
    def new(self, type):
        if type != 'CYCLES': raise X.Error(f'not supported by Xen3D: F-Curve modifier {type}; bake it to keyframes')
        self._c._set('cycles', True); X.curve_update(self._c); return self[0]
    def remove(self, m): self._c._set('cycles', False); X.curve_update(self._c)
class CyclesModifier:
    type, name, mode_before, mode_after = 'CYCLES', 'Cycles', 'REPEAT', 'REPEAT'
    def __init__(self, c): pass


class Keys(bpy_prop_collection):
    _what = 'FCurveKeyframePoints'
    def __init__(self, c): self._c = c
    def __len__(self): return self._c._get('count')
    def _names(self): return [''] * len(self)
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return sub(cls('Keyframe'), self._c._a, ('kp', self._c._n, i % n))
    def _items(self): return [self._at(i) for i in range(len(self))]
    def insert(self, frame, value, options=frozenset(), keyframe_type='KEYFRAME'): return self[X.key_insert(self._c, frame, value)]
    def add(self, count=1): X.keys_add(self._c, count)
    def remove(self, k, fast=False): i = self._items().index(k); X.key_remove_at(self._c, i); forget(self._c._a, ('kp', self._c._n))
    def clear(self):
        while len(self): X.key_remove_at(self._c, 0)
        forget(self._c._a, ('kp', self._c._n))
    def sort(self): X.curve_update(self._c)
    handles_recalc = deduplicate = sort
    def foreach_get(self, attr, out):
        if attr != 'co': return bpy_prop_collection.foreach_get(self, attr, out)
        import numpy as np
        fill(out, np.array(X.key_values(self._c), 'f4'), attr)
    def foreach_set(self, attr, v):
        if attr != 'co': return bpy_prop_collection.foreach_set(self, attr, v)
        X.key_values(self._c, [float(x) for x in v])


@impl('Keyframe')
class Keyframe:
    select_control_point = select_left_handle = select_right_handle = False; type = 'KEYFRAME'
    def _repr_path(self): return ''


# ---- drivers ----
class Drivers(bpy_prop_collection):
    _what = 'AnimDataDrivers'
    def __init__(self, o): self._o = o
    def _names(self): return [''] * len(self)
    def _items(self): return [sub(cls('FCurve'), self._o, ('drv', i), _o=self._o, driver=self._drv(i)) for i in range(len(X.driver_list(self._o)))]
    def _drv(self, i): return sub_driver(self._o, i)
    def find(self, data_path, *, index=0): return next((d for d in self._items() if d.data_path == data_path and d.array_index == index), None)
    def new(self, data_path, *, index=0): X.driver_new(self._o, data_path, index); return self.find(data_path, index=index)
    def remove(self, d): self._remove(self._items().index(d))
    def _remove(self, i):
        X.driver_remove(self._o, i)
        for k in ('drv', 'dvar', 'dtgt'): reindex(self._o, (k,), i)
        self._o.__dict__.pop('_drivers', None)


def sub_driver(o, i):
    c = o.__dict__.setdefault('_drivers', {}); d = c.get(i)
    if d is None: d = c[i] = cls('Driver')(o._doc, o._h, ('drv', i)); d._o = o; d._i = i
    return d


@impl('Driver')
class Driver:
    variables = property(lambda self: Variables(self)); is_valid = True; is_simple_expression = True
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
