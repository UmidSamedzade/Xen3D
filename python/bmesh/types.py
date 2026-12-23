"""`bmesh.types`: elements are light references (mesh, slot); the data lies in the native core."""
import weakref
import _xen3d as X
from mathutils import Vector, Matrix
from mathutils.kdtree import KDTree  # noqa: F401


class _Elem:
    __slots__ = ('_b', '_i', '__weakref__'); _d = 0; _hid = ''; _sel = ''; _hide = ''; _tag = ''
    def __init__(self, b, i): self._b, self._i = b, i
    def __eq__(self, o): return self is o or type(o) is type(self) and o._i == self._i and o._b is self._b
    def __hash__(self): return self._hash()
    def _hash(self): return id(self)
    is_valid = property(lambda self: self._b._c is not None and self._i >= 0 and self._b._c.alive(self._d, self._i))
    def _live(self):
        c = self._b._c
        if c is None or self._i < 0: raise ReferenceError(f'BMesh data of type {type(self).__name__} has been removed')
        return c
    @property
    def index(self): v = self._live().get_attr(self._hid, self._i); return -1 if v is None else v
    @index.setter
    def index(self, v): self._live().set_attr(self._hid, self._i, int(v), self._d)
    def _flag(self, n): return bool(self._live().get_attr(n, self._i))
    def _put(self, n, v):
        if v or self._live().get_attr(n, self._i) is not None: self._live().set_attr(n, self._i, bool(v), self._d)
    select = property(lambda self: self._flag(self._sel), lambda self, v: self.select_set(v)); hide = property(lambda self: self._flag(self._hide), lambda self, v: self._put(self._hide, v)); tag = property(lambda self: self._flag(self._tag), lambda self, v: self._put(self._tag, v))
    def select_set(self, v): self._put(self._sel, v)
    def hide_set(self, v): self._put(self._hide, v)
    def __getitem__(self, layer): return layer._get(self)
    def __setitem__(self, layer, v): layer._set(self, v)
    def __delitem__(self, layer): layer._del(self)
    def copy_from(self, o):
        """All layer values of another element of the same kind."""
        c = self._live()
        for n, k in c.layers(self._d): c.set_attr(n, self._i, o._b._c.get_attr(n, o._i))
        for n in (self._sel, self._hide): n and self._put(n, o._flag(n))
    def __repr__(self): return f'<{type(self).__name__}({id(self):#x}), index={self.index}>' if self.is_valid else f'<{type(self).__name__} dead at {id(self):#x}>'
    def _near(self, what, kind):
        b = self._b; w = b._w[kind]; out = []
        for i in self._live().near(what, self._i):
            r = w.get(i); e = r() if r is not None else None; out.append(e if e is not None and e._i == i else b._e(kind, i))
        return out


class _Seq(tuple):
    """What Blender's BMElemSeq offers over a fixed list."""
    def index_update(self): [setattr(e, 'index', i) for i, e in enumerate(self)]


class BMVert(_Elem):
    __slots__ = (); _d = 0; _hid = '_xen:iv'; _sel = '.select_vert'; _hide = '.hide_vert'; _tag = '_xen:tv'
    def _mu_get(self, k): return self._live().co(self._i)
    def _mu_set(self, k, v): self._live().set_co(self._i, list(v))
    @property
    def co(self): return X.owned('Vector', self, 'co', self._live().co(self._i))
    @co.setter
    def co(self, v): self._live().set_co(self._i, list(v))
    @property
    def normal(self): return Vector(self._live().vert_normal(self._i))
    @normal.setter
    def normal(self, v): pass  # kept by the geometry
    def normal_update(self): pass
    link_edges = property(lambda self: _Seq(self._near('ve', 1))); link_faces = property(lambda self: _Seq(self._near('vf', 2))); link_loops = property(lambda self: _Seq(self._near('vl', 3)))
    is_wire = property(lambda self: bool(e := self.link_edges) and all(x.is_wire for x in e)); is_boundary = property(lambda self: any(e.is_boundary for e in self.link_edges))
    @property
    def is_manifold(self):
        """One closed or open fan of faces, no loose edges."""
        e = self.link_edges
        if not e: return False
        n = [len(x.link_faces) for x in e]
        if any(k == 0 or k > 2 for k in n) or n.count(1) not in (0, 2): return False
        f = self.link_faces; seen = {f[0]}; st = [f[0]]; mine = set(e)
        while st:
            for x in st.pop().edges:
                if x in mine: [seen.add(g) or st.append(g) for g in x.link_faces if g not in seen]
        return len(seen) == len(f)
    def calc_edge_angle(self, fallback=None):
        e = self.link_edges
        if len(e) != 2:
            if fallback is not None: return fallback
            raise ValueError('BMVert.calc_edge_angle(): vert must connect to exactly 2 edges')
        import math
        a, b = (self.co - x.other_vert(self).co for x in e); return math.pi - a.angle(b)
    def calc_shell_factor(self):
        n = self.normal; s = a = 0.0
        for l in self.link_loops: w = l.calc_angle(); s += w / max(abs(n.dot(l.face.normal)), 1e-8); a += w
        return s / a if a else 1.0
    def copy_from_vert_interp(self, pair, f): a, b = pair; self.copy_from(a if f < 0.5 else b)
    def copy_from_face_interp(self, face): pass


class BMEdge(_Elem):
    __slots__ = (); _d = 1; _hid = '_xen:ie'; _sel = '.select_edge'; _hide = '.hide_edge'; _tag = '_xen:te'
    verts = property(lambda self: _Seq(self._near('ev', 0))); link_faces = property(lambda self: _Seq(self._near('ef', 2))); link_loops = property(lambda self: _Seq(self._near('el', 3)))
    seam = property(lambda self: self._flag('uv_seam'), lambda self, v: self._put('uv_seam', v)); smooth = property(lambda self: not self._flag('sharp_edge'), lambda self, v: self._put('sharp_edge', not v))
    def _n(self): return self._live().count('el', self._i)
    is_manifold = property(lambda self: self._n() == 2); is_boundary = property(lambda self: self._n() == 1); is_wire = property(lambda self: self._n() == 0)
    @property
    def is_contiguous(self): l = self.link_loops; return len(l) == 2 and l[0].vert != l[1].vert
    is_convex = property(lambda self: self.calc_face_angle_signed(0.0) > 0)
    def other_vert(self, v): a, b = self.verts; return b if v == a else a if v == b else None
    def calc_length(self): a, b = self.verts; return (a.co - b.co).length
    def calc_face_angle(self, fallback=None):
        f = self.link_faces
        if len(f) != 2:
            if fallback is not None: return fallback
            raise ValueError("BMEdge.calc_face_angle(): edge doesn't use 2 faces")
        return f[0].normal.angle(f[1].normal, 0.0)
    def calc_face_angle_signed(self, fallback=None):
        l = self.link_loops
        if len(l) != 2:
            if fallback is not None: return fallback
            raise ValueError("BMEdge.calc_face_angle_signed(): edge doesn't use 2 faces")
        a, b = l[0].face.normal, l[1].face.normal; ang = a.angle(b, 0.0); d = l[0].link_loop_next.vert.co - l[0].vert.co; return ang if a.cross(b).dot(d) >= 0 else -ang
    def calc_tangent(self, loop): d = loop.link_loop_next.vert.co - loop.vert.co; return loop.face.normal.cross(d).normalized()
    def normal_update(self): pass
    def select_set(self, v): self._put(self._sel, v); [x._put(x._sel, v) for x in self.verts if v or not any(e.select for e in x.link_edges)]


class BMFace(_Elem):
    __slots__ = (); _d = 2; _hid = '_xen:if'; _sel = '.select_poly'; _hide = '.hide_poly'; _tag = '_xen:tf'
    uv_select = property(lambda self: self._flag('.uv_select_face'), lambda self, v: self._put('.uv_select_face', v))
    def uv_select_set(self, v): self.uv_select = v; [l.uv_select_edge_set(v) for l in self.loops]
    verts = property(lambda self: _Seq(self._near('fv', 0))); edges = property(lambda self: _Seq(self._near('fe', 1))); loops = property(lambda self: _Seq(self._near('fl', 3)))
    @property
    def normal(self): return Vector(self._live().face_info(self._i)[0])
    @normal.setter
    def normal(self, v): pass
    material_index = property(lambda self: self._live().get_attr('material_index', self._i) or 0, lambda self, v: self._live().set_attr('material_index', self._i, int(v), 2)); smooth = property(lambda self: not self._flag('sharp_face'), lambda self, v: self._put('sharp_face', not v))
    def calc_area(self): return self._live().face_info(self._i)[2]
    def calc_center_median(self): return Vector(self._live().face_info(self._i)[1])
    def calc_center_bounds(self): c = [v.co for v in self.verts]; return Vector([(min(x) + max(x)) / 2 for x in zip(*c)])
    def calc_center_median_weighted(self): e = self.edges; w = [x.calc_length() for x in e]; v = self.verts; n = len(v); return sum((v[i].co * (w[i - 1] + w[i]) for i in range(n)), Vector((0, 0, 0))) / (2 * sum(w))
    def calc_perimeter(self): return sum(e.calc_length() for e in self.edges)
    def calc_tangent_edge(self): e = max(self.loops, key=lambda l: l.edge.calc_length()); return (e.link_loop_next.vert.co - e.vert.co).normalized()
    def normal_update(self): pass
    def normal_flip(self): self._live().flip(self._i)
    def copy(self, verts=True, edges=True):
        vs = [self._b.verts.new(v.co, v) for v in self.verts] if verts else self.verts; return self._b.faces.new(vs, self)
    def select_set(self, v): self._put(self._sel, v); [x._put(x._sel, v) for x in self.edges if v or not any(f.select for f in x.link_faces)]; [x._put(x._sel, v) for x in self.verts if v or not any(e.select for e in x.link_edges)]


class BMLoop(_Elem):
    __slots__ = (); _d = 3; _hid = '_xen:il'; _tag = '_xen:tl'; _sel = '.select_loop'
    def _one(self, w, k): return self._b._e(k, self._live().near(w, self._i))
    vert = property(lambda self: self._one('lv', 0)); edge = property(lambda self: self._one('le', 1)); face = property(lambda self: self._one('lf', 2)); link_loop_next = property(lambda self: self._one('ln', 3)); link_loop_prev = property(lambda self: self._one('lp', 3)); link_loop_radial_next = property(lambda self: self._one('lr', 3))
    link_loop_radial_prev = property(lambda self: (l := self.edge.link_loops)[l.index(self) - 1]); link_loops = property(lambda self: _Seq(l for l in self.edge.link_loops if l != self))
    def calc_angle(self): c = self.vert.co; return (self.link_loop_prev.vert.co - c).angle(self.link_loop_next.vert.co - c, 0.0)
    def calc_normal(self): c = self.vert.co; n = (c - self.link_loop_prev.vert.co).cross(self.link_loop_next.vert.co - c); return n.normalized() if n.length else self.face.normal
    def calc_tangent(self): c = self.vert.co; d = (self.link_loop_prev.vert.co - c).normalized() + (self.link_loop_next.vert.co - c).normalized(); return d.normalized()
    is_convex = property(lambda self: self.calc_normal().dot(self.face.normal) > 0)
    uv_select_vert = property(lambda self: self._flag('.uv_select_vert'), lambda self, v: self._put('.uv_select_vert', v)); uv_select_edge = property(lambda self: self._flag('.uv_select_edge'), lambda self, v: self._put('.uv_select_edge', v))
    def uv_select_vert_set(self, v): self.uv_select_vert = v
    def uv_select_edge_set(self, v): self.uv_select_edge = v; self.uv_select_vert = self.link_loop_next.uv_select_vert = v
_KINDS = (BMVert, BMEdge, BMFace, BMLoop)


# ---- layers ----
class BMLoopUV:
    __slots__ = ('_e', '_n')
    def __init__(self, e, n): self._e, self._n = e, n
    def _mu_get(self, k): return self._e._live().get_attr(self._n, self._e._i)
    def _mu_set(self, k, v): self._e._live().set_attr(self._n, self._e._i, list(v))
    uv = property(lambda self: X.owned('Vector', self, 'uv', self._mu_get('')), lambda self, v: self._mu_set('', v))
    pin_uv = property(lambda self: bool(self._e._live().get_attr('.pn.' + self._n, self._e._i)), lambda self, v: self._e._live().set_attr('.pn.' + self._n, self._e._i, bool(v), 3))
    select = select_edge = property(lambda self: self._e.face.select, lambda self, v: None)


class BMDeformVert:
    """Vertex group weights of one vertex, as a dict of group index to weight."""
    def __init__(self, v): self._v = v
    def _d(self): return dict(self._v._live().weights(self._v._i))
    def __getitem__(self, g): return self._d()[g]
    def __setitem__(self, g, w): self._v._live().set_weight(self._v._i, g, float(w))
    def __delitem__(self, g): self._v._live().set_weight(self._v._i, g, None)
    def __contains__(self, g): return g in self._d()
    def __len__(self): return len(self._d())
    def __iter__(self): return iter(self._d())
    def keys(self): return list(self._d().keys())
    def values(self): return list(self._d().values())
    def items(self): return list(self._d().items())
    def get(self, g, default=None): return self._d().get(g, default)
    def clear(self): [self._v._live().set_weight(self._v._i, g, None) for g in self._d()]


class BMLayerItem:
    def __init__(self, b, d, kind, name): self._b, self._d, self._k, self.name = b, d, kind, name
    def __eq__(self, o): return isinstance(o, BMLayerItem) and (o._b, o._k, o.name) == (self._b, self._k, self.name)
    def __hash__(self): return hash((self._k, self.name))
    def _get(self, e):
        k = self._k
        if k == 'uv': return BMLoopUV(e, self.name)
        if k == 'deform': return BMDeformVert(e)
        if k == 'shape': return _ShapeCo.of(e, self.name)
        v = e._live().get_attr(self.name, e._i)
        if v is None: raise ReferenceError('BMesh layer has been removed')
        return X.owned('Vector', _Cell(e, self.name), self.name, v) if k in ('float_vector', 'float_color', 'color') else v.encode() if k == 'string' else v
    def _set(self, e, v):
        k = self._k
        if k == 'deform': d = BMDeformVert(e); items = dict(v.items()); d.clear(); [d.__setitem__(g, w) for g, w in items.items()]; return
        if k == 'shape': e._live().shape_co(self.name, e._i, list(v)); return
        if k == 'uv': raise TypeError('BMElem[layer] = x: UV layers take values through .uv')
        e._live().set_attr(self.name, e._i, v.decode() if isinstance(v, bytes) else list(v) if k in ('float_vector', 'float_color', 'color') else v)
    def _del(self, e): self._set(e, {'deform': {}}.get(self._k, 0))
    def copy_from(self, o):
        for i in range(self._b._c.slots(self._d)): self._b._c.set_attr(self.name, i, self._b._c.get_attr(o.name, i))
class _Cell:
    def __init__(self, e, n): self._e, self._n = e, n
    def _mu_get(self, k): return self._e._live().get_attr(self._n, self._e._i)
    def _mu_set(self, k, v): self._e._live().set_attr(self._n, self._e._i, list(v))
class _ShapeCo:
    def __init__(self, e, n): self._e, self._n = e, n
    @classmethod
    def of(cls, e, n): s = cls(e, n); return X.owned('Vector', s, 'co', s._mu_get(''))
    def _mu_get(self, k): return self._e._live().shape_co(self._n, self._e._i)
    def _mu_set(self, k, v): self._e._live().shape_co(self._n, self._e._i, list(v))


class BMLayerCollection:
    def __init__(self, b, d, kind): self._b, self._d, self._k = b, d, kind
    def keys(self):
        c = self._b._c
        if self._k == 'uv': return c.uv_layers()[0]
        if self._k == 'deform': return [''] if self._b._groups else []
        if self._k == 'shape': return c.shapes()
        return [n for n, k in c.layers(self._d) if k == self._k and n[0] != '.' and n not in ('material_index', 'sharp_face', 'sharp_edge', 'uv_seam', 'custom_normal')]
    def _w(self, n): return BMLayerItem(self._b, self._d, self._k, n)
    def __len__(self): return len(self.keys())
    def __iter__(self): return iter(self.values())
    def __contains__(self, n): return n in self.keys()
    def __getitem__(self, k):
        n = self.keys()
        if isinstance(k, int): return self._w(n[k])
        if k not in n: raise KeyError(f'BMLayerCollection[key]: key "{k}" not found')
        return self._w(k)
    def get(self, k, default=None): return self._w(k) if k in self.keys() else default
    def values(self): return [self._w(n) for n in self.keys()]
    def items(self): return [(n, self._w(n)) for n in self.keys()]
    @property
    def active(self):
        n = self.keys()
        if not n: return None
        return self._w(n[min(self._b._c.uv_layers()[1], len(n) - 1) if self._k == 'uv' else 0])
    def new(self, name=''):
        if self._k == 'deform': self._b._groups = True; return self._w('')
        if self._k == 'shape': raise X.Error('not supported by Xen3D: new shape layers in BMesh; use object.shape_key_add')
        return self._w(self._b._c.add_layer(self._d, self._k, name or {'uv': 'UVMap', 'color': 'Col', 'float_color': 'Color'}.get(self._k, self._k.title())))
    def verify(self): return self.active or self.new()
    def remove(self, l):
        if self._k == 'deform': [BMDeformVert(v).clear() for v in self._b.verts]; self._b._groups = False
        else: self._b._c.drop_layer(l.name)
    is_singleton = property(lambda self: self._k == 'deform')


class BMLayerAccess:
    def __init__(self, b, d): self._b, self._d = b, d
    def __getattr__(self, k):
        ok = {0: ('deform', 'shape', 'skin'), 1: (), 2: (), 3: ('uv',)}[self._d] + ('float', 'int', 'bool', 'float_vector', 'float_color', 'color', 'string')
        if k not in ok or k == 'skin': raise AttributeError(f"'BMLayerAccess' object has no attribute '{k}'; it has: {', '.join(ok)}")
        return BMLayerCollection(self._b, self._d, k)


# ---- sequences ----
class _ElemSeq:
    _d = 0
    def __init__(self, b): self._b = b; self._table = False
    def _core(self):
        if self._b._c is None: raise ReferenceError('BMesh data of type BMesh has been removed')
        return self._b._c
    def __len__(self): return self._core().len(self._d)
    def __bool__(self): return len(self) > 0
    def __iter__(self): b, d = self._b, self._d; return iter([b._e(d, i) for i in self._core().ids(d)])
    def __getitem__(self, k):
        if isinstance(k, slice): return [self._b._e(self._d, i) for i in self._core().ids(self._d)[k]]
        if not self._table: raise IndexError('BMElemSeq[index]: outdated internal index table, run ensure_lookup_table() first')
        i = self._ids(); n = len(i)
        if not -n <= k < n: raise IndexError(f'BMElemSeq[index]: index {k} out of range')
        return self._b._e(self._d, i[k])
    def _ids(self):
        if self._table is True: self._table = self._core().ids(self._d)
        return self._table
    def __contains__(self, e): return isinstance(e, _KINDS[self._d]) and e._b is self._b and e.is_valid
    def ensure_lookup_table(self): self._table = True
    def index_update(self): self._core().number(self._d)
    def sort(self, key=None, reverse=False): raise X.Error('not supported by Xen3D: sorting BMesh elements')
    layers = property(lambda self: BMLayerAccess(self._b, self._d))
    def remove(self, e): self._need(e); self._core().kill(self._d, e._i); e._i = -1; self._b._stale()
    def _need(self, e):
        if not isinstance(e, _KINDS[self._d]): raise TypeError(f'expected a {_KINDS[self._d].__name__}, not {type(e).__name__}')
        e._live()


class BMVertSeq(_ElemSeq):
    _d = 0
    def new(self, co=(0.0, 0.0, 0.0), example=None): b = self._b; self._table = False; return b._e(0, self._core().new_vert(list(co), example._i if example is not None else None))
class BMEdgeSeq(_ElemSeq):
    _d = 1
    def _ends(self, v): v = list(v); [self._b.verts._need(x) for x in v]; return [x._i for x in v]
    def new(self, verts, example=None):
        v = self._ends(verts)
        if len(v) != 2: raise ValueError(f'edges.new(verts): expected a sequence of 2 verts, got {len(v)}')
        self._table = False; e = self._b._e(1, self._core().new_edge(*v))
        if example is not None: e.copy_from(example)
        return e
    def get(self, verts, fallback=None): i = self._core().find_edge(*self._ends(verts)); return fallback if i is None else self._b._e(1, i)
class BMFaceSeq(_ElemSeq):
    _d = 2; active = None
    def _ends(self, v): v = list(v); [self._b.verts._need(x) for x in v]; return [x._i for x in v]
    def new(self, verts, example=None): v = self._ends(verts); self._table = False; self._b.edges._table = False; return self._b._e(2, self._core().new_face(v, example._i if example is not None else None))
    def get(self, verts, fallback=None): i = self._core().find_face(self._ends(verts)); return fallback if i is None else self._b._e(2, i)
class BMLoopSeq:
    def __init__(self, b): self._b = b
    layers = property(lambda self: BMLayerAccess(self._b, 3))
    def __len__(self): return self._b._c.len(3)


class BMesh:
    """Made by `bmesh.new()` or `bmesh.from_edit_mesh()`."""
    def __init__(self, mesh=None, use_operators=True):
        self._c = X.BMeshCore(mesh); self._w = ({}, {}, {}, {}); self._groups = bool(mesh is not None and X.group_names(mesh)); self._me = None; self.select_history = SelHistory(); self.select_mode = {'VERT'}
        self.verts, self.edges, self.faces, self.loops = BMVertSeq(self), BMEdgeSeq(self), BMFaceSeq(self), BMLoopSeq(self)
    def _e(self, d, i):
        """The one wrapper of a slot while anyone holds it, so `is` and dict keys work."""
        w = self._w[d]; r = w.get(i); e = r() if r is not None else None
        if e is None or e._i != i: e = _KINDS[d](self, i); w[i] = weakref.ref(e)
        return e
    def _stale(self): self.verts._table = self.edges._table = self.faces._table = False
    def _moved(self, maps):
        """Wrappers follow their elements to new slots; those of removed elements die."""
        if maps is None: return
        for d in range(3):
            t = maps[d]; new = {}
            for i, r in self._w[d].items():
                e = r()
                if e is None or e._i < 0: continue
                j = t[i] if i < len(t) else 0xffffffff
                if j == 0xffffffff: e._i = -1
                else: e._i = j; new[j] = r
            self._w[d].clear(); self._w[d].update(new)
        for r in self._w[3].values():
            e = r()
            if e is not None: e._i = -1
        self._w[3].clear(); self._stale()
    is_valid = property(lambda self: self._c is not None); is_wrapped = property(lambda self: self._me is not None)
    def _mesh(self): m, t = self._c.finish(); self._moved(t); return m
    def from_mesh(self, mesh, face_normals=True, vertex_normals=True, use_shape_key=False, shape_key_index=0):
        src = mesh
        if use_shape_key and X.key_names(mesh): src = X.MeshData._of(mesh); X.mesh_assign(src, 'v.co', X.mesh_array(mesh, 'k.' + X.key_names(mesh)[shape_key_index]))
        self._moved(self._c.append(src)); self._groups = self._groups or bool(X.group_names(mesh)); [self._c.number(d) for d in range(4)]
    def from_object(self, object, depsgraph, cage=False, face_normals=True, vertex_normals=True): self.from_mesh(object.evaluated_get(depsgraph).data)
    def to_mesh(self, mesh):
        m = self._mesh(); names = X.group_names(mesh); X.mesh_replace(mesh, m, keep_materials=True)
        for i, n in enumerate(names):
            if i >= len(X.group_names(mesh)): X.group_new(mesh, n)
            elif X.group_names(mesh)[i] != n: X.group_rename(mesh, i, n)
    def free(self): self._c = None
    def clear(self): self._c = X.BMeshCore(); [[setattr(e, '_i', -1) for r in w.values() if (e := r()) is not None] for w in self._w]; [w.clear() for w in self._w]; self._stale()
    def copy(self): b = BMesh(); b._c = self._c.clone_core(); b._groups = self._groups; return b
    def normal_update(self): pass
    def transform(self, matrix, filter=None): self._c.transform(matrix, None if not filter else [v._i for v in self.verts if all(getattr(v, {'SELECT': 'select', 'HIDE': 'hide', 'TAG': 'tag'}[f]) for f in filter)])
    def calc_volume(self, signed=False): v, t = self._c.volume(); self._moved(t); return v if signed else abs(v)
    def calc_loop_triangles(self): t, m = self._c.tris(); self._moved(m); return [tuple(self._e(3, i) for i in x) for x in t.reshape(-1, 3).tolist()]
    def select_flush(self, select):
        for e in self.edges: e._put(e._sel, all(v.select for v in e.verts))
        for f in self.faces: f._put(f._sel, all(v.select for v in f.verts))
    def select_flush_mode(self): self.select_flush(True)
    def __repr__(self): return f'<BMesh({id(self):#x}), totvert={len(self.verts)}, totedge={len(self.edges)}, totface={len(self.faces)}, totloop={len(self.loops)}>' if self._c is not None else f'<BMesh dead at {id(self):#x}>'


class SelHistory(list):
    active = property(lambda self: self[-1] if self else None)
    def add(self, e): e in self or self.append(e)
    def discard(self, e): e in self and self.remove(e)
    def validate(self): self[:] = [e for e in self if e.is_valid and e.select]
