"""`bpy.props`: properties scripts define on types, operators and property groups. Values are kept as custom properties of the owner, as in Blender."""
import _xen3d as X


class _Def:
    """What `IntProperty(...)` returns; it becomes a descriptor when attached to a class."""
    def __init__(self, kind, **kw): self.kind, self.kw = kind, kw
    def attach(self, cls, name): return _Bound(self.kind, name, self.kw)
    function = property(lambda self: self); keywords = property(lambda self: self.kw)


_DEFAULT = {'INT': 0, 'FLOAT': 0.0, 'BOOLEAN': False, 'STRING': ''}
class _Bound:
    def __init__(self, kind, name, kw):
        self.kind, self.name, self.kw = kind, name, kw; self.size = kw.get('size') if kind.endswith('V') else None
    def default(self, o=None):
        d = self.kw.get('default'); k = self.kind
        if k == 'ENUM':
            flag = 'ENUM_FLAG' in self.kw.get('options', ())
            if d is not None and not isinstance(d, int): return set(d) if flag else d
            i = self.items(o); return set() if flag else i[d or 0][0] if i else ''
        if self.size is not None: base = k[:-1]; return tuple(d) if d is not None else (_DEFAULT[base],) * self.size
        return d if d is not None else _DEFAULT.get(k)
    def items(self, o):
        i = self.kw.get('items') or (); return [tuple(x) for x in (i(o, __import__('bpy').context) if callable(i) else i) if x]
    def __get__(self, o, t=None):
        if o is None: return self
        g = self.kw.get('get')
        if g: return g(o)
        if self.kind == 'COLLECTION': return PropCollection(o, self)
        if self.kind == 'GROUP': return _group(o, self)
        v = _load(o, self.name)
        if v is None: v = self.default(o)
        if self.kind == 'POINTER': from ._rna import wrap; return wrap(o._doc, v.h) if isinstance(v, X.Handle) else v
        if isinstance(v, str) and v[:6] == '\x01json:': import json; v = json.loads(v[6:])
        if self.kind == 'ENUM' and isinstance(v, (list, tuple)): return set(v)
        if self.size is not None:
            v = tuple(v); s = self.kw.get('subtype', 'NONE')
            if self.kind == 'FLOATV': import mathutils as m; c = {'COLOR': m.Color, 'COLOR_GAMMA': m.Color, 'EULER': m.Euler, 'QUATERNION': m.Quaternion}.get(s) or (m.Vector if s in ('TRANSLATION', 'DIRECTION', 'VELOCITY', 'ACCELERATION', 'XYZ', 'XYZ_LENGTH') else None); return X.owned(c.__name__, o, self.name, v) if c in (m.Vector, m.Color, m.Quaternion) and not (c is m.Color and len(v) != 3) else v if c is None else c(v)
            return tuple((bool if self.kind == 'BOOLEANV' else int)(x) for x in v)
        return v
    def __set__(self, o, v):
        k = self.kind; what = f'bpy_struct: item.attr = val: {type(o).__name__}.{self.name}'
        s = self.kw.get('set')
        if k in ('INT', 'FLOAT'):
            if not isinstance(v, (int, float)) and not hasattr(v, '__float__') or k == 'INT' and isinstance(v, float): raise TypeError(f'{what} expected {"an int" if k == "INT" else "a float"} type, not {type(v).__name__}')
            v = max(self.kw.get('min', v), min(self.kw.get('max', v), v)); v = int(v) if k == 'INT' else X.Error and _f32(v)
        elif k == 'BOOLEAN': v = bool(v)
        elif k == 'STRING':
            if not isinstance(v, str): raise TypeError(f'{what} expected a string type, not {type(v).__name__}')
        elif k == 'ENUM':
            ids = [i[0] for i in self.items(o)]; bad = [x for x in (v if isinstance(v, (set, frozenset, list)) else [v]) if ids and x not in ids]
            if bad: raise TypeError(f'bpy_struct: item.attr = val: enum "{bad[0]}" not found in {tuple(ids)}')
            v = sorted(v) if isinstance(v, (set, frozenset)) else v
        elif self.size is not None:
            v = list(v)
            if len(v) != self.size: raise ValueError(f'bpy_struct: item.attr = val: sequences of dimension 0 should contain {self.size} items, not {len(v)}')
            v = [(_f32 if k == 'FLOATV' else bool if k == 'BOOLEANV' else int)(x) for x in v]
        elif k in ('GROUP', 'COLLECTION'): raise AttributeError(f'bpy_struct: attribute "{self.name}" from "{type(o).__name__}" is read-only')
        if s: s(o, v)
        else: _store(o, self.name, v)
        u = self.kw.get('update')
        if u: u(o, __import__('bpy').context)


def _f32(v): from mathutils import Vector; return Vector((float(v), 0.0))[0]
def _load(o, n): return o._custom_get(n) if hasattr(o, '_custom_get') else o.__dict__.get('_values', {}).get(n)
def _store(o, n, v):
    if hasattr(o, '_custom_set'): from ._rna import _idprop_in; o._custom_set(n, _idprop_in(v))
    else: o.__dict__.setdefault('_values', {})[n] = v


# ---- property groups ----
class PropertyGroup:
    """Values live in the owner's custom property, one nested dict a group."""
    def __init__(self, owner=None, key=None, index=None): self.__dict__.update(_owner=owner, _key=key, _index=index, _values={})
    def _root(self):
        o = self._owner
        if o is None: return self._values
        import json
        v = _load(o, self._key); return json.loads(v[6:]) if isinstance(v, str) and v[:6] == '\x01json:' else {} if self._index is None else []
    def _custom_get(self, n): d = self._root(); d = d if self._index is None else d[self._index]; v = d.get(n); return _unhandle(v)
    def _custom_set(self, n, v):
        d = self._root(); e = d if self._index is None else d[self._index]; e[n] = {'\x01ref': v._h} if isinstance(v, X.Struct) else v
        if self._owner is None: return
        import json
        self._owner._custom_set(self._key, '\x01json:' + json.dumps(d))
    def _custom_keys(self): d = self._root(); return list(d if self._index is None else d[self._index])
    def _custom_del(self, n): d = self._root(); e = d if self._index is None else d[self._index]; had = e.pop(n, None) is not None; import json; self._owner is not None and self._owner._custom_set(self._key, '\x01json:' + json.dumps(d)); return had
    _doc = property(lambda self: self._owner._doc if self._owner is not None else __import__('bpy')._state.doc)
    id_data = property(lambda self: getattr(self._owner, 'id_data', None))
    def keys(self): return self._custom_keys()
    def get(self, k, default=None): v = self._custom_get(k); return default if v is None else v
    def __getitem__(self, k): return self._custom_get(k)
    def __setitem__(self, k, v): self._custom_set(k, v)
    def __contains__(self, k): return k in self.keys()
    def property_unset(self, n): self._custom_del(n)
    def is_property_set(self, n, ghost=True): return n in self.keys()
    @property
    def bl_rna(self):
        from ._rna import RnaInfo
        return RnaInfo(type(self).__name__)
    def _mu_get(self, k): return list(getattr(self, k))
    def _mu_set(self, k, v): setattr(self, k, v)
    def __setattr__(self, n, v):
        if n[0] != '_' and not hasattr(type(self), n): raise AttributeError(f"'{type(self).__name__}' object has no attribute '{n}'")
        object.__setattr__(self, n, v)
PropertyGroup.name = _Bound('STRING', 'name', {})
def _unhandle(v): return X.Handle(v['\x01ref']) if isinstance(v, dict) and '\x01ref' in v else v


def _group(o, p): return p.kw['type'](o, p.name)
class PropCollection:
    def __init__(self, o, p): self._o, self._p = o, p
    def _l(self): import json; v = _load(self._o, self._p.name); return json.loads(v[6:]) if isinstance(v, str) and v[:6] == '\x01json:' else v if isinstance(v, list) else []
    def _w(self, l): import json; self._o._custom_set(self._p.name, '\x01json:' + json.dumps(l))
    def __len__(self): return len(self._l())
    def _at(self, i): return self._p.kw['type'](self._o, self._p.name, i)
    def __iter__(self): return iter([self._at(i) for i in range(len(self))])
    def __getitem__(self, k):
        n = len(self)
        if isinstance(k, str):
            i = self.find(k)
            if i < 0: raise KeyError(f'bpy_prop_collection[key]: key "{k}" not found')
            return self._at(i)
        if isinstance(k, slice): return list(self)[k]
        if not -n <= k < n: raise IndexError(f'bpy_prop_collection[index]: index {k} out of range, size {n}')
        return self._at(k % n)
    def keys(self): return [x.get('name', '') for x in self._l()]
    def values(self): return list(self)
    def items(self): return list(zip(self.keys(), self))
    def find(self, k): n = self.keys(); return n.index(k) if k in n else -1
    def get(self, k, default=None): i = self.find(k); return self._at(i) if i >= 0 else default
    def __contains__(self, k): return k in self.keys()
    def add(self): self._w(self._l() + [{}]); return self[-1]
    def remove(self, i): l = self._l(); del l[i]; self._w(l)
    def move(self, a, b): l = self._l(); l.insert(b, l.pop(a)); self._w(l)
    def clear(self): self._w([])


def _make(kind):
    def f(**kw): return _Def(kind, **kw)
    return f
def _makev(kind):
    def f(**kw): kw.setdefault('size', len(kw['default']) if 'default' in kw else 3); return _Def(kind, **kw)
    return f
IntProperty, FloatProperty, BoolProperty, StringProperty, EnumProperty = map(_make, ('INT', 'FLOAT', 'BOOLEAN', 'STRING', 'ENUM'))
IntVectorProperty, FloatVectorProperty, BoolVectorProperty = map(_makev, ('INTV', 'FLOATV', 'BOOLEANV'))
def CollectionProperty(*, type=None, **kw): return _Def('COLLECTION', type=type, **kw)
def PointerProperty(*, type=None, **kw): return _Def('GROUP' if isinstance(type, __builtins__['type'] if isinstance(__builtins__, dict) else __builtins__.type) and issubclass(type, PropertyGroup) else 'POINTER', type=type, **kw)
def RemoveProperty(cls, *, attr): delattr(cls, attr)
