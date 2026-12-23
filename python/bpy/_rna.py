"""Builds the classes of `bpy.types` on demand from Blender's public type table (_rna.jsonl), with hand-written behaviour from _data.py mixed in."""
import os, sys, weakref
from _xen3d_lazy import json
import _xen3d as X
from mathutils import Matrix

_FILE = open(os.path.join(os.path.dirname(__file__), '_rna.jsonl'), 'rb'); import atexit; atexit.register(_FILE.close)
_INDEX = X.json(_FILE.readline())
_BASE = _FILE.tell()
_INFO, CLASSES, IMPL = {}, {}, {}
MISSING = object()


def info(name):
    """The raw table entry of an RNA type, or None."""
    d = _INFO.get(name)
    if d is None and name in _INDEX:
        pos, n = _INDEX[name]; _FILE.seek(_BASE + pos); d = _INFO[name] = X.json(_FILE.read(n))
    return d


def names(): return _INDEX.keys()


def find_prop(cls_name, prop):
    while cls_name:
        d = info(cls_name)
        if prop in d['props']: return d['props'][prop]
        cls_name = d['base']
    return None


def all_props(cls_name):
    chain = []
    while cls_name: d = info(cls_name); chain.append(d['props']); cls_name = d['base']
    return {k: v for p in reversed(chain) for k, v in p.items()}


_GONE = {('Mesh', n): "Blender removed it in 4.1: use bpy.ops.object.shade_auto_smooth(angle=...), or mark hard edges with bpy.ops.object.shade_smooth_by_angle" for n in ('use_auto_smooth', 'auto_smooth_angle')}
_GONE.update({('Mesh', n): 'Blender removed it: normals are always up to date (corner_normals, vertex_normals, polygon.normal)' for n in ('calc_normals', 'calc_normals_split', 'create_normals_split', 'free_normals_split')})
def nearest(word, among):
    import difflib
    m = difflib.get_close_matches(word, list(among), 1, 0.6)
    return f"; did you mean '{m[0]}'?" if m else ''


# ---- notices ----
_noticed = set()
def notice(owner, prop, text='is stored, but Xen3D does not use it'):
    """Says once by name that something known has no effect here."""
    if (owner, prop) in _noticed: return
    _noticed.add((owner, prop)); print(f'xen3d: {owner}.{prop} {text}', file=sys.stderr)


class EnumItem:
    def __init__(self, i): self.identifier = i; self.name = i.replace('_', ' ').title(); self.description = ''; self.value = 0; self.icon = 'NONE'
    def __repr__(self): return f'<EnumPropertyItem {self.identifier!r}>'


class Lookup(dict):
    """A read-only collection by name that iterates over its values, as RNA collections do."""
    def __iter__(self): return iter(self.values())
    def __getitem__(self, k): return list(self.values())[k] if isinstance(k, int) else super().__getitem__(k)
    def __contains__(self, k): return dict.__contains__(self, k)


class PropInfo:
    """`bl_rna.properties[...]`."""
    def __init__(self, name, d):
        self.identifier, self.name, self.type, self.subtype = name, name.replace('_', ' ').title(), d['t'], d.get('s', 'NONE')
        self.description = ''; self.is_readonly = bool(d.get('ro')); self.is_array = 'n' in d; self.is_enum_flag = bool(d.get('flag'))
        self.array_length = 0 if 'n' not in d else __import__('math').prod(d['n']); self.default = d.get('d'); self.default_array = d.get('d') if 'n' in d else ()
        self.hard_min = self.soft_min = d.get('lo', -3.4028234663852886e+38); self.hard_max = self.soft_max = d.get('hi', 3.4028234663852886e+38)
        self.enum_items = self.enum_items_static = Lookup((i, EnumItem(i)) for i in d.get('i', ())); self.fixed_type = None if 'of' not in d else RnaInfo(d['of']) if d['of'] else None
    def __repr__(self): return f'<{self.type.title()}Property {self.identifier!r}>'


class RnaInfo:
    """`bl_rna`: what a type has."""
    def __init__(self, name): self.identifier = name; self._d = info(name) or {'props': {}, 'funcs': {}, 'base': None, 'label': name}; self.name = self._d['label']; self.description = ''
    @property
    def base(self): return RnaInfo(self._d['base']) if self._d['base'] else None
    @property
    def properties(self): return Lookup((k, PropInfo(k, v)) for k, v in (all_props(self.identifier) if self.identifier in _INDEX else {}).items())
    @property
    def functions(self):
        out, n = Lookup(), self.identifier
        while n and info(n):
            for k, f in info(n)['funcs'].items(): out.setdefault(k, FuncInfo(k, f))
            n = info(n)['base']
        return out
    def __repr__(self): return f'<bpy_struct, Struct("{self.identifier}")>'


class FuncInfo:
    def __init__(self, name, f): self.identifier = name; self.parameters = Lookup((a, PropInfo(a, d)) for a, d, _ in f['args'])


# ---- struct base ----
class Meta(type):
    """Lets scripts hang their own properties on types: `bpy.types.Object.my_value = bpy.props.IntProperty()`."""
    def __setattr__(cls, name, value):
        from . import props
        if isinstance(value, props._Def): value = value.attach(cls, name)
        type.__setattr__(cls, name, value)
    bl_rna = rna_type = property(lambda cls: RnaInfo(cls.__name__))
    def __getattr__(cls, name):
        raise AttributeError(f"type object '{cls.__name__}' has no attribute '{name}'")


def _quote(s): return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'


class bpy_struct(X.Struct, metaclass=Meta):
    """Base of everything that points into the document."""
    _path = ''

    @property
    def bl_rna(self): return RnaInfo(type(self).__name__)
    rna_type = bl_rna
    def __setattr__(self, name, value):
        if name[0] != '_' and not hasattr(type(self), name): self._unknown(name)
        if name[:6] == 'matrix' and not isinstance(value, Matrix) and len(value) == 4: value = Matrix(value).transposed()  # Blender reads plain sequences as columns
        object.__setattr__(self, name, value)
    def __getattr__(self, name):
        if name[:2] == '__' or name[0] == '_': raise AttributeError(name)
        if hasattr(type(self), name): return object.__getattribute__(self, name)  # it exists: show what went wrong inside
        self._unknown(name)
    def _unknown(self, name):
        t = type(self).__name__
        if (t, name) in _GONE: raise AttributeError(f"'{t}' object has no attribute '{name}'; {_GONE[t, name]}")
        raise AttributeError(f"'{t}' object has no attribute '{name}'{nearest(name, all_props(t) if t in _INDEX else ())}")
    @property
    def id_data(self): return wrap(self._doc, self._h) if self._h is not None else getattr(self, '_owner', None)
    def as_pointer(self): return hash((self._h, repr(self)))
    def is_property_set(self, name, ghost=True): return self._is_set(name)
    def property_unset(self, name): self._unset(name)
    def is_property_readonly(self, name): return bool((find_prop(type(self).__name__, name) or {}).get('ro'))
    def is_property_hidden(self, name): return False
    def property_overridable_library_set(self, name, on): return True
    def is_property_overridable_library(self, name): return False
    def bl_rna_get_subclass_py(self, *a): return None
    def type_recast(self): return self
    def _repr_path(self): return ''
    def path_from_id(self, prop=''):
        p = self._repr_path()
        return f'{p}.{prop}' if p and prop else prop or p
    def __repr__(self):
        t = type(self).__name__
        if not self._alive(): return f'<bpy_struct, {t} invalid>'
        if self._h is None: return f'<bpy_struct, {t} at 0x{id(self):x}>'
        o = _id_repr(self._doc, self._h); p = self._repr_path(); return f'{o}.{p}' if p else o
    def __str__(self):
        t = type(self).__name__
        if not self._alive(): return f'<bpy_struct, {t} invalid>'
        n = getattr(self, 'name', None); return f'<bpy_struct, {t}("{n}") at 0x{id(self) & 0xffffffffffff:x}>' if isinstance(n, str) else f'<bpy_struct, {t} at 0x{id(self) & 0xffffffffffff:x}>'
    def path_resolve(self, path, coerce=True):
        from . import _path
        return _path.resolve(self, path, coerce)
    # Animation goes through the owning datablock with a full path.
    def keyframe_insert(self, data_path, index=-1, frame=None, group='', options=frozenset(), keytype='KEYFRAME'):
        from . import _anim
        return _anim.keyframe_insert(self, data_path, index, frame, group, options, keytype)
    def keyframe_delete(self, data_path, index=-1, frame=None, group=''):
        from . import _anim
        return _anim.keyframe_delete(self, data_path, index, frame)
    def driver_add(self, path, index=-1):
        from . import _anim
        return _anim.driver_add(self, path, index)
    def driver_remove(self, path, index=-1):
        from . import _anim
        return _anim.driver_remove(self, path, index)
    # Values that cannot be numbers in the document (custom properties).
    def keys(self): return self._custom_keys()
    def values(self): return [self[k] for k in self.keys()]
    def items(self): return [(k, self[k]) for k in self.keys()]
    def get(self, k, default=None):
        v = self._custom_get(k); return default if v is None else _idprop_out(self, k, v)
    def __contains__(self, k): return k in self._custom_keys()
    def __getitem__(self, k):
        if not isinstance(k, str): raise TypeError('bpy_struct[key]: key must be a string')
        v = self._custom_get(k)
        if v is None: raise KeyError(f'bpy_struct[key]: key "{k}" not found')
        return _idprop_out(self, k, v)
    def __setitem__(self, k, v): self._custom_set(k, _idprop_in(v))
    def __delitem__(self, k):
        if not self._custom_del(k): raise KeyError(f'del bpy_struct[key]: key "{k}" not found')
        self._custom_del('_xen:ui:' + k)
    def pop(self, k, default=MISSING):
        v = self._custom_get(k)
        if v is None:
            if default is MISSING: raise KeyError(k)
            return default
        v = _idprop_out(self, k, v); self._custom_del(k); return v
    def id_properties_ui(self, k):
        if k not in self: raise KeyError(f'bpy_struct.id_properties_ui("{k}"): the property does not exist')
        return PropUI(self, k)
    def id_properties_ensure(self): return self
    def id_properties_clear(self):
        for k in self.keys(): del self[k]


_JSON = '\x01json:'
def _idprop_in(v):
    if isinstance(v, bool) or isinstance(v, (int, float, str, X.Struct)) or v is None: return v
    if isinstance(v, (bytes, bytearray)): return v.decode('latin-1')
    if hasattr(v, 'item') and not getattr(v, 'shape', None): return v.item()
    if hasattr(v, 'to_dict'): v = v.to_dict()
    if hasattr(v, 'tolist'): v = v.tolist()
    if isinstance(v, dict): return _JSON + json.dumps(v, default=_plain)
    v = [_plain(x) for x in v]
    if v and all(isinstance(x, float) for x in v): return v
    return _JSON + json.dumps(v)
def _plain(x):
    if isinstance(x, (bool, int, float, str, dict)) or x is None: return x
    if hasattr(x, 'item') and not getattr(x, 'shape', None): return x.item()
    return [_plain(y) for y in x]
def _idprop_out(owner, k, v):
    if isinstance(v, X.Handle): return wrap(owner._doc, v.h)
    if isinstance(v, str) and v.startswith(_JSON):
        v = json.loads(v[len(_JSON):]); return IDPropertyGroup(owner, k, v) if isinstance(v, dict) else IDPropertyArray(owner, k, v)
    return IDPropertyArray(owner, k, list(v)) if isinstance(v, tuple) else v


class IDPropertyArray:
    """A list-valued custom property; item assignment writes back."""
    def __init__(self, owner, key, v): self._o, self._k, self._v = owner, key, v
    def __len__(self): return len(self._v)
    def __iter__(self): return iter(self._v)
    def __getitem__(self, i): return self._v[i]
    def __setitem__(self, i, x): self._v[i] = x; self._o[self._k] = self._v
    def __eq__(self, o): return list(self) == list(o) if hasattr(o, '__iter__') else NotImplemented
    def to_list(self): return list(self._v)
    @property
    def typecode(self): return 'd' if any(isinstance(x, float) for x in self._v) else 'i'
    def __repr__(self): return f'<bpy id property array [{len(self._v)}]>'


class IDPropertyGroup(dict):
    """A dict-valued custom property; item assignment writes back."""
    def __init__(self, owner, key, v): dict.__init__(self, v); self._o, self._k = owner, key
    def __setitem__(self, k, v): dict.__setitem__(self, k, v); self._o[self._k] = dict(self)
    def __delitem__(self, k): dict.__delitem__(self, k); self._o[self._k] = dict(self)
    def update(self, *a, **k): dict.update(self, *a, **k); self._o[self._k] = dict(self)
    def to_dict(self): return dict(self)


class PropUI:
    """`id_properties_ui(key)`: limits, default and description of a custom property."""
    def __init__(self, owner, key): self._o, self._k = owner, '_xen:ui:' + key
    def as_dict(self): v = self._o._custom_get(self._k); return json.loads(v) if v else {}
    def update(self, **kw): d = self.as_dict(); d.update({k: _plain(v) for k, v in kw.items()}); self._o._custom_set(self._k, json.dumps(d))
    def clear(self): self._o._custom_del(self._k)
    def update_from(self, other): self._o._custom_set(self._k, json.dumps(other.as_dict()))


# ---- class factory ----
def _func(cls_name, fname, f):
    """Functions of the type table that have no behaviour here still exist: calling one says so."""
    def call(self, *a, **k): raise X.Error(f'not supported by Xen3D: {cls_name}.{fname}()')
    call.__name__ = fname; call._missing = True; return call


with open(os.path.join(os.path.dirname(__file__), '_unread.json'), 'rb') as _f: UNREAD = set(X.json(_f.read()))  # made by dev/unread.py
def make_prop(cls_name, name, d):
    t = d['t']
    if t == 'POINTER' and (str(d.get('of')).startswith('Cycles') or d.get('of') in ('ObjectLightLinking', 'WorldMistSettings', 'WorldLighting')):
        def side(self):
            if self._h is not None: return sub(cls(d['of']), self, ('side', name))
            c = self.__dict__.setdefault('_cycles', {})
            if name not in c: c[name] = free(d['of'], self._doc)
            return c[name]
        return property(side)
    if t == 'POINTER': return Pointer(cls_name, name, d.get('of'), bool(d.get('ro')))
    if t == 'COLLECTION': return property(lambda self: EmptyCollection(f'{cls_name}.{name}'))
    if t == 'ENUM' and d.get('flag'): t = 'FLAGS'
    dflt = d.get('d'); dflt = set(dflt) if t == 'FLAGS' and dflt is not None else dflt
    items = d.get('i', [])
    if t == 'ENUM' and dflt not in items: dflt = dflt or (items[0] if items else '')
    return X.Prop(name, cls_name, t, d.get('s', ''), d.get('n', []), d.get('lo'), d.get('hi'), items, bool(d.get('ro')), dflt, f'{cls_name}.{name}' not in UNREAD)


class Pointer:
    """A pointer property kept in the property bag as a datablock reference."""
    def __init__(self, owner, name, of, ro): self.owner, self.name, self.of, self.ro = owner, name, of, ro
    def __get__(self, o, t=None):
        if o is None: return self
        v = o._get(self.name); return wrap(o._doc, v.h) if isinstance(v, X.Handle) else None
    def __set__(self, o, v):
        if self.ro: raise AttributeError(f'bpy_struct: attribute "{self.name}" from "{self.owner}" is read-only')
        if v is not None and not (isinstance(v, X.Struct) and v._h is not None and (self.of is None or self.of not in _INDEX or isinstance(v, cls(self.of)))): raise TypeError(f'bpy_struct: item.attr = val: {self.owner}.{self.name} expected a {self.of} type, not {type(v).__name__}')
        if not o._set(self.name, v): notice(self.owner, self.name)


def cls(name):
    """The class for an RNA type name."""
    c = CLASSES.get(name)
    if c is not None: return c
    d = info(name)
    if d is None: raise AttributeError(f"bpy.types: RNA type '{name}' does not exist{nearest(name, _INDEX)}")
    base = cls(d['base']) if d['base'] else bpy_struct
    mix = IMPL.get(name); have = {n for c in (mix, *base.__mro__) if c in _MIXINS for n in vars(c)}
    have |= set(dir(mix)) - set(dir(object)) if mix else set()
    ns = {p: make_prop(name, p, v) for p, v in d['props'].items() if p not in have}
    ns.update({f: _func(name, f, v) for f, v in d['funcs'].items() if f not in have and not hasattr(base, f)})
    ns['__module__'] = 'bpy.types'
    c = CLASSES[name] = Meta(name, (mix, base) if mix else (base,), ns)
    return c


_MIXINS = set()
def impl(name):
    """Class decorator: this class holds the behaviour of RNA type `name`."""
    def deco(c): IMPL[name] = c; _MIXINS.update(k for k in c.__mro__ if k is not object); return c
    return deco


# ---- wrappers, one per thing pointed at while anyone holds it ----
_live = weakref.WeakValueDictionary()
_COLL = {'Object': 'objects', 'Mesh': 'meshes', 'Material': 'materials', 'Image': 'images', 'Light': 'lights', 'Camera': 'cameras', 'World': 'worlds', 'Armature': 'armatures', 'Action': 'actions', 'Curve': 'curves', 'Collection': 'collections', 'NodeGroup': 'node_groups'}
KINDS = list(_COLL)
_BLOCKS = {'Lattice': 'lattices', 'MetaBall': 'metaballs', 'Volume': 'volumes', 'PointCloud': 'pointclouds', 'Texture': 'textures', 'ParticleSettings': 'particles'}  # one pool holds all of these (tag 13)
def kind_of(h): return KINDS[h >> 56] if h >> 56 < 12 else 'Block'
_TEX = {'BLEND': 'BlendTexture', 'CLOUDS': 'CloudsTexture', 'DISTORTED_NOISE': 'DistortedNoiseTexture', 'IMAGE': 'ImageTexture', 'MAGIC': 'MagicTexture', 'MARBLE': 'MarbleTexture', 'MUSGRAVE': 'MusgraveTexture', 'NOISE': 'NoiseTexture', 'STUCCI': 'StucciTexture', 'VORONOI': 'VoronoiTexture', 'WOOD': 'WoodTexture'}
def class_for(doc, h):
    if h >> 56 == 13: b = X.Struct(doc, h)._get('kind'); return cls(_TEX.get(X.Struct(doc, h)._get('type'), 'Texture') if b == 'Texture' else b)
    k = KINDS[h >> 56]
    if k == 'Light': return cls({'POINT': 'PointLight', 'SUN': 'SunLight', 'SPOT': 'SpotLight', 'AREA': 'AreaLight'}[X.Struct(doc, h)._get('type')])
    if k == 'Curve': return cls({'FONT': 'TextCurve', 'HAIR': 'Curves', 'SURFACE': 'SurfaceCurve'}.get(X.Struct(doc, h)._get('kind'), 'Curve'))
    if k == 'NodeGroup': return cls(X.Struct(doc, h)._get('bl_idname') or 'ShaderNodeTree')
    return cls(k)
def wrap(doc, h):
    if h is None: return None
    key = (id(doc), h); w = _live.get(key)
    if w is None or not w._alive(): w = _live[key] = class_for(doc, h)(doc, h)
    return w
def mine(doc, v):
    """The datablock, if it lies in this document: a handle from another one would silently name a different thing here."""
    if v is not None and v._doc is not doc:
        n = v._get('name'); o = X.Struct(doc, v._h)
        if not o._alive() or o._get('name') != n: raise X.Error(f"'{n}' belongs to another document: bpy.data and an xen3d.Scene() of its own share no datablocks. Work in s = xen3d.Scene.current(), which is bpy's document, or make it in the scene itself")
    return v
def sub(c, owner, loc, **attrs):
    """A part of a datablock: `loc` as _xen3d.Struct takes it."""
    if owner._scene is not None and loc[:1] != ('scene',): loc = ('scene', owner._scene) + loc
    key = (id(owner._doc), owner._h, loc); w = _live.get(key)
    if w is None or not w._alive() or (type(w) is not c):
        w = _live[key] = c(owner._doc, owner._h, loc)
        for k, v in attrs.items(): object.__setattr__(w, k, v)
    return w
def relocate(owner, old, new):
    """After a rename: live wrappers of `old` follow to `new`."""
    pre = (id(owner._doc), owner._h)
    for k, w in list(_live.items()):
        if k[:2] == pre and len(k) == 3 and k[2][:len(old)] == old: loc = new + k[2][len(old):]; del _live[k]; w._move(loc); _live[pre + (loc,)] = w
def forget(owner, loc):
    for k in list(_live): 
        if len(k) == 3 and k[0] == id(owner._doc) and k[1] == owner._h and k[2][:len(loc)] == loc: _live.pop(k, None)
def reindex(owner, head, i, delta=-1):
    """After removing item `i` of a numbered list, later wrappers move down by one."""
    n = len(head); moved = []
    for k, w in list(_live.items()):
        if len(k) == 3 and k[0] == id(owner._doc) and k[1] == owner._h and k[2][:n] == head and len(k[2]) > n and isinstance(k[2][n], int):
            if k[2][n] == i: _live.pop(k, None)
            elif k[2][n] > i: _live.pop(k, None); moved.append((k[2][:n] + (k[2][n] + delta,) + k[2][n + 1:], w))
    for loc, w in moved: w._move(loc); _live[(id(owner._doc), owner._h, loc)] = w
def free(name, doc=None, **attrs):
    """A struct outside the document with values of its own (preferences, tool settings ...)."""
    w = cls(name)(doc or _main(), None, ('free',))
    for k, v in attrs.items(): object.__setattr__(w, k, v)
    return w
def _main():
    from . import _state
    return _state.doc
def _id_repr(doc, h): return f'bpy.data.{_BLOCKS[X.Struct(doc, h)._get("kind")] if h >> 56 == 13 else _COLL[KINDS[h >> 56]]}[{X.Struct(doc, h)._get("name")!r}]'


# ---- collections ----
class bpy_prop_collection:
    """Items by index or name. Subclasses give `_names()` and `_items()`."""
    _what = 'collection'
    def _items(self): return []
    def _names(self): return [getattr(x, 'name', '') for x in self._items()]
    def __len__(self): return len(self._items())
    def __bool__(self): return len(self) > 0
    def __iter__(self): return iter(self._items())
    def _named(self, k):
        n = self._names(); return self._items()[n.index(k)] if k in n else None
    def __getitem__(self, k):
        if isinstance(k, str):
            v = self._named(k)
            if v is None: raise KeyError(f'bpy_prop_collection[key]: key "{k}" not found{nearest(k, self._names())}')
            return v
        if isinstance(k, tuple): return self[k[0]]
        if isinstance(k, slice): return list(self._items())[k]
        if not hasattr(k, '__index__'): raise TypeError(f'bpy_prop_collection[key]: invalid key, must be a string or an int, not {type(k).__name__}')
        return self._at(k.__index__())
    def _at(self, i):
        it = self._items()
        if not -len(it) <= i < len(it): raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {len(it)}')
        return it[i]
    def __contains__(self, k): return k in self._names() if isinstance(k, str) else any(x == k for x in self._items())
    def keys(self): return self._names()
    def values(self): return list(self._items())
    def items(self): return list(zip(self._names(), self._items()))
    def get(self, k, default=None): v = self._named(k) if isinstance(k, str) else None; return default if v is None else v
    def find(self, k): n = self._names(); return n.index(k) if k in n else -1
    def foreach_get(self, attr, out):
        import numpy as np
        v = [getattr(x, attr) for x in self._items()]; fill(out, np.array([list(a) if hasattr(a, '__len__') else a for a in v]).ravel(), attr)
    def foreach_set(self, attr, v):
        import numpy as np
        it = self._items(); v = np.asarray(v).ravel(); n = len(it)
        if n == 0: return
        if len(v) % n: raise RuntimeError(f'foreach_set("{attr}"): {len(v)} values for {n} items')
        w = len(v) // n
        for i, x in enumerate(it): setattr(x, attr, v[i * w:(i + 1) * w].tolist() if w > 1 or hasattr(getattr(x, attr), '__len__') else v[i].item())
    @property
    def bl_rna(self): return RnaInfo(type(self).__name__)
    def __eq__(self, o): return type(self) is type(o) and self.__dict__ == o.__dict__
    __hash__ = object.__hash__
    def __repr__(self): return f'<bpy_collection[{len(self)}], {self._what}>'


class EmptyCollection(bpy_prop_collection):
    """A collection Xen3D has nothing for: always empty."""
    def __init__(self, what): self._what = what
    def new(self, *a, **k): raise X.Error(f'not supported by Xen3D: {self._what}.new()')
    def clear(self): pass


def fill(out, v, attr=''):
    """Copies an array into any mutable sequence, as foreach_get does."""
    import numpy as np
    if isinstance(out, np.ndarray):
        if out.size != v.size: raise RuntimeError(f'foreach_get("{attr}"): the sequence has {out.size} items, {v.size} needed')
        if out.flags.c_contiguous: out.reshape(-1)[:] = v
        else: out[...] = v.reshape(out.shape)
        return
    if len(out) != v.size: raise RuntimeError(f'foreach_get("{attr}"): the sequence has {len(out)} items, {v.size} needed')
    if isinstance(out, list): out[:] = v.tolist()
    else:
        for i, x in enumerate(v.tolist()): out[i] = x
