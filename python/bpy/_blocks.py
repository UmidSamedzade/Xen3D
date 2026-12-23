"""Lattices, metaballs, volumes, point clouds, textures, skin vertices, and the modifiers with settings of their own."""
import _xen3d as X
from mathutils import Vector, Matrix, Euler, Quaternion
from . import _state as S
from ._rna import impl, cls, wrap, sub, free, bpy_prop_collection, relocate, notice, fill, MISSING
from . import _data as D
from ._data import Elem, ElemCollection, Materials, Attributes, ColorAttributes, CurveMapping, ColorRamp, GroupElem, _efield, _need


def bounds(o):
    """The box around an object without faces."""
    d = o.data; k = o._get('type')
    if k == 'VOLUME':
        p = [Matrix(_rows(m)) @ Vector([(n[a] - .5 if i >> a & 1 else -.5) for a in range(3)]) for _, _, n, m, _, _ in X.volume_grids(d) if all(n) for i in range(8)]
        if not p: return (-1, -1, -1), (1, 1, 1)
        return tuple(min(q[a] for q in p) for a in range(3)), tuple(max(q[a] for q in p) for a in range(3))
    c = X.mesh_array(d, 'v.co').reshape(-1, 3)
    if not len(c): return (-1, -1, -1), (1, 1, 1)
    r = X.mesh_array(d, 'a.radius').reshape(-1, 1) if k == 'POINTCLOUD' and any(a[0] == 'radius' for a in X.mesh_attributes(d)) else 0
    return tuple((c - r).min(0).tolist()), tuple((c + r).max(0).tolist())
def _rows(m): return [m[i:i + 4] for i in range(0, 16, 4)]


# ---- lattices ----
class LatticePoint(Elem):
    __slots__ = (); _l = 'v'; _rna = 'LatticePoint'; _coll = 'points'
    co = _efield('a..rest', 3, 'Vector', True); co_deform = _efield('v.co', 3, 'Vector'); select = _efield('v.select')
    @property
    def weight_softbody(self): return X.mesh_elem(self._m, 'a.weight_softbody', self._i, 1) if _has(self._m, 'weight_softbody') else 1.0
    @weight_softbody.setter
    def weight_softbody(self, v):
        if not _has(self._m, 'weight_softbody'): X.mesh_add_attribute(self._m, 'weight_softbody', 'FLOAT', 'POINT')
        X.mesh_set_elem(self._m, 'a.weight_softbody', self._i, v)
    @property
    def groups(self): return [GroupElem(self._m, self._i, g, w) for g, w in X.vert_groups(self._m, self._i)]
def _has(m, name): return any(a[0] == name for a in X.mesh_attributes(m))
class LatticePoints(ElemCollection):
    def __init__(self, l): super().__init__(l, 'v', 0, 'Lattice.points', LatticePoint, 'POINT')
    def foreach_get(self, attr, out): fill(out, X.mesh_array(self._m, {'co': 'a..rest', 'co_deform': 'v.co'}.get(attr, 'v.' + attr)), attr)
    def foreach_set(self, attr, v):
        if attr == 'co': raise TypeError('foreach_set: LatticePoint.co is read-only; set co_deform')
        X.mesh_assign(self._m, {'co_deform': 'v.co'}.get(attr, 'v.' + attr), v)
    def add(self, count): raise AttributeError("'bpy_prop_collection' object has no attribute 'add'")
def _dim(i):
    def put(self, v):
        if self.shape_keys is not None: raise AttributeError(f'bpy_struct: attribute "points_{"uvw"[i]}" from "Lattice" is read-only')
        d = list(X.lattice_dims(self)); d[i] = min(max(int(v), 1), 64); X.lattice_dims(self, d, any(o._get('data') == X.Handle(self._h) for o in wrap_all('Object')))
    return property(lambda self: X.lattice_dims(self)[i], put)
@impl('Lattice')
class Lattice:
    points = property(lambda self: LatticePoints(self)); points_u, points_v, points_w = _dim(0), _dim(1), _dim(2)
    @property
    def shape_keys(self): return sub(cls('Key'), self, ()) if X.key_names(self) is not None else None
    is_editmode = property(lambda self: S.mode == 'EDIT' and S.active is not None and X.Struct(S.doc, S.active)._get('data') == X.Handle(self._h))
    def transform(self, matrix, shape_keys=False): X.mesh_transform(self, matrix)
    def update_gpu_tag(self): pass
    def unit_test_compare(self, lattice=None, threshold=7.1526e-06):
        import numpy as np
        return 'Same' if lattice is not None and X.lattice_dims(self) == X.lattice_dims(lattice) and np.abs(X.mesh_array(self, 'v.co') - X.mesh_array(lattice, 'v.co')).max() <= threshold else 'The lattices differ'


# ---- metaballs ----
_BALLS = ('BALL', 'CAPSULE', 'PLANE', 'ELLIPSOID', 'CUBE')
def _mfield(name, kind=None):
    if kind: return property(lambda self: X.owned(kind, self, name, X.meta_get(self._b, self._i, name)), lambda self, v: self._mu_set(name, v))
    return property(lambda self: X.meta_get(self._b, self._i, name), lambda self, v: X.meta_set(self._b, self._i, name, v))
@impl('MetaElement')
class MetaElement:
    co = _mfield('co', 'Vector'); rotation = _mfield('rotation', 'Quaternion'); radius = _mfield('radius'); size_x = _mfield('size_x'); size_y = _mfield('size_y'); size_z = _mfield('size_z'); stiffness = _mfield('stiffness'); use_negative = _mfield('use_negative'); hide = _mfield('hide')
    @property
    def type(self): return X.meta_get(self._b, self._i, 'type')
    @type.setter
    def type(self, v):
        if v not in _BALLS: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {_BALLS}')
        X.meta_set(self._b, self._i, 'type', v)
    @property
    def select(self): return self._i in self._b.__dict__.setdefault('_selected', set())
    @select.setter
    def select(self, v): s = self._b.__dict__.setdefault('_selected', set()); (s.add if v else s.discard)(self._i)
    def _mu_get(self, k): return X.meta_get(self._b, self._i, k)
    def _mu_set(self, k, v): X.meta_set(self._b, self._i, k, [float(x) for x in v])
    id_data = property(lambda self: self._b)
    def __repr__(self): return f'{self._b!r}.elements[{self._i}]'
class MetaElements(bpy_prop_collection):
    _what = 'MetaBallElements'
    def __init__(self, b): self._b = b
    def __len__(self): return X.meta_len(self._b)
    def _names(self): return [''] * len(self)
    def _items(self):
        c = self._b.__dict__.setdefault('_elems', []); n = len(self)
        while len(c) < n: c.append(free('MetaElement', self._b._doc, _b=self._b, _i=len(c)))
        del c[n:]; return list(c)
    def new(self, type='BALL'):
        if type not in _BALLS: raise TypeError(f'MetaBallElements.new(): error with keyword argument "type" -  enum "{type}" not found in {_BALLS}')
        i = X.meta_new(self._b, type); return self._items()[i]
    def remove(self, element):
        i = element._i; c = self._items(); X.meta_remove(self._b, i); del c[i]
        for k, e in enumerate(c): object.__setattr__(e, '_i', k)
        self._b.__dict__['_elems'] = c; self._b.__dict__['_selected'] = {k - (k > i) for k in self._b.__dict__.get('_selected', ()) if k != i}
    def clear(self): X.meta_remove(self._b, None); self._b.__dict__['_elems'] = []
    @property
    def active(self): i = self._b.__dict__.get('_active', -1); return self[i] if 0 <= i < len(self) else None
@impl('MetaBall')
class MetaBall:
    elements = property(lambda self: MetaElements(self)); materials = property(lambda self: Materials(self))
    is_editmode = property(lambda self: S.mode == 'EDIT' and S.active is not None and X.Struct(S.doc, S.active)._get('data') == X.Handle(self._h))
    def transform(self, matrix):
        m = Matrix(matrix); q = m.to_quaternion(); k = (sum(x * x for x in m.to_scale()) / 3) ** .5
        for e in self.elements: e.co = m @ e.co; e.rotation = q @ e.rotation; e.radius *= k; j = k ** .5 if e.type == 'ELLIPSOID' else k; e.size_x *= j; e.size_y *= j; e.size_z *= j  # as Blender does it
    def update_gpu_tag(self): pass


# ---- volumes ----
class _Grid:
    """One grid of a volume, wrapped as `VolumeGrid`."""
@impl('VolumeGrid')
class VolumeGrid(_Grid):
    def _i(self): return next(g for g in X.volume_grids(self._v) if g[0] == self._n)
    name = property(lambda self: self._n); channels = property(lambda self: self._i()[1]); data_type = property(lambda self: 'VECTOR_FLOAT' if self._i()[1] == 3 else 'FLOAT'); is_loaded = True
    matrix_object = property(lambda self: Matrix(_rows(self._i()[3])))
    def load(self): return True
    def unload(self): pass
    # Beyond Blender: the voxels themselves.
    def to_array(self):
        """The voxels as an array [x, y, z] or [x, y, z, 3]; voxel (0, 0, 0) lies at `matrix_object`'s translation."""
        g = self._i(); i = [x[0] for x in X.volume_grids(self._v)].index(self._n); a = X.volume_values(self._v, i); return a.reshape(*g[2][::-1], *((3,) if g[1] == 3 else ())).swapaxes(0, 2)
class VolumeGrids(bpy_prop_collection):
    _what = 'VolumeGrids'; is_loaded = True; error_message = ''; frame = 0; active_index = 0
    def __init__(self, v): self._v = v
    def _names(self): return [g[0] for g in X.volume_grids(self._v)]
    def _items(self): return [free('VolumeGrid', self._v._doc, _v=self._v, _n=n) for n in self._names()]
    frame_filepath = property(lambda self: self._v.filepath)
    def load(self): return True
    def unload(self): pass
    def save(self, filepath):
        f = getattr(X, 'vdb_save', None)
        if f is None: raise X.Error('not supported by Xen3D: writing .vdb files')
        f(self._v, filepath); return True
    def put(self, name, values, voxel_size=0.1, origin=(0, 0, 0), matrix=None, background=0.0, level_set=False):
        """Beyond Blender: adds or replaces a grid from an array [x, y, z] (or [x, y, z, 3])."""
        import numpy as np
        a = np.asarray(values, 'f4'); c = 3 if a.ndim == 4 else 1; m = Matrix(matrix) if matrix is not None else Matrix.Translation(origin) @ Matrix.Diagonal((voxel_size,) * 3).to_4x4()
        X.volume_put(self._v, name, a.swapaxes(0, 2).ravel(), a.shape[:3], [x for r in m for x in r], c, background, level_set); return self[name]
@impl('Volume')
class Volume:
    grids = property(lambda self: VolumeGrids(self)); materials = property(lambda self: Materials(self))
    def _part(self, name): c = self.__dict__.setdefault('_parts', {}); return c.setdefault(name, free(name, self._doc)) if name not in c else c[name]
    display = property(lambda self: self._part('VolumeDisplay')); render = property(lambda self: self._part('VolumeRender'))


# ---- point clouds ----
class Point(Elem):
    __slots__ = (); _l = 'v'; _rna = 'Point'; _coll = 'points'
    co = _efield('v.co', 3, 'Vector')
    @property
    def radius(self): return X.mesh_elem(self._m, 'a.radius', self._i, 1) if _has(self._m, 'radius') else 0.01
    @radius.setter
    def radius(self, v): _radius(self._m); X.mesh_set_elem(self._m, 'a.radius', self._i, v)
def _radius(p):
    if not _has(p, 'radius'):
        import numpy as np
        X.mesh_add_attribute(p, 'radius', 'FLOAT', 'POINT'); X.mesh_assign(p, 'a.radius', np.full(X.mesh_counts(p)[0], 0.01, 'f4'))
class Points(ElemCollection):
    def __init__(self, p): super().__init__(p, 'v', 0, 'PointCloud.points', Point, 'POINT')
    def foreach_get(self, attr, out):
        if attr == 'radius': _radius(self._m); return fill(out, X.mesh_array(self._m, 'a.radius'), attr)
        super().foreach_get(attr, out)
    def foreach_set(self, attr, v):
        if attr == 'radius': _radius(self._m); return X.mesh_assign(self._m, 'a.radius', v)
        super().foreach_set(attr, v)
    def add(self, count): raise AttributeError("'bpy_prop_collection' object has no attribute 'add'")
@impl('PointCloud')
class PointCloud:
    points = property(lambda self: Points(self)); materials = property(lambda self: Materials(self)); attributes = property(lambda self: Attributes(self)); color_attributes = property(lambda self: ColorAttributes(self))
    def resize(self, size): X.points_resize(self, int(size))
    def transform(self, matrix): X.mesh_transform(self, matrix)


# ---- textures ----
@impl('Texture')
class Texture:
    @property
    def type(self): return self._get('type')
    @type.setter
    def type(self, v):
        from ._rna import _TEX, _live
        if v not in (*_TEX, 'NONE'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {("NONE", *_TEX)}')
        X.texture_type(self, v); _live.pop((id(self._doc), self._h), None)
    color_ramp = property(lambda self: TexRamp(self) if self.use_color_ramp else None)
    node_tree = None
    users_object_modifier = property(lambda self: tuple(o for o in wrap_all('Object') for m in o.modifiers if self in (m._ref(k) for k in ('texture', 'mask_texture'))))
    def evaluate(self, value):
        import numpy as np
        a, _ = X.texture_eval(self, np.array([list(value)[:3]], 'f4')); return Vector(a.tolist())
class TexRamp(ColorRamp):
    def _d(self): return self._n._get('color_ramp') or {'stops': [(0.0, [0, 0, 0, 0]), (1.0, [1, 1, 1, 1])], 'interpolation': 'LINEAR', 'color_mode': 'RGB', 'hue_interpolation': 'NEAR'}
def wrap_all(kind): return [wrap(S.doc, h) for h in S.doc.list(kind)]
@impl('ImageTexture')
class ImageTexture:
    image_user = property(lambda self: self.__dict__.setdefault('_iu', free('ImageUser', self._doc)))
    @property
    def image(self): return _ref(self, 'image')
    @image.setter
    def image(self, i):
        _need(i, 'Image', 'ImageTexture.image'); self._set('image', i)
        if i is not None: texture_images()


# ---- modifiers with settings of their own ----
class FalloffMap(CurveMapping):
    """The curve of a hook, a warp or a weight modifier: one channel."""
    def __init__(self, m, key='falloff_curve'): self._n, self._c, self._k = m, 1, key
    def _d(self): return self._n._get(self._k) or {'curves': [[(0.0, 0.0, 'AUTO'), (1.0, 1.0, 'AUTO')]], 'use_clip': True, 'clip_min': [0.0, 0.0], 'clip_max': [1.0, 1.0], 'extend': 'EXTRAPOLATED'}
    def _put(self, **k): d = self._d(); d.update(k); self._n._set(self._k, d)
def _ref(self, k): v = self._get(k); return wrap(self._doc, v.h) if isinstance(v, X.Handle) else None
D.Modifier._ref = _ref
@impl('HookModifier')
class HookModifier:
    falloff_curve = property(lambda self: FalloffMap(self))
    @property
    def object(self): return self._ref('object')
    @object.setter
    def object(self, o):
        if o is not None: _need(o, 'Object', 'HookModifier.object')
        self._set('object', o); self._catch(o)
    @property
    def subtarget(self): return self._get('subtarget') or ''
    @subtarget.setter
    def subtarget(self, v): self._set('subtarget', v); self._catch(self.object)
    def _catch(self, o):
        """The hook starts from where its object is now."""
        if o is None: return
        S.fresh(); b = o.pose.bones.get(self.subtarget) if o.type == 'ARMATURE' and self.subtarget else None; w = o.matrix_world @ b.matrix if b else o.matrix_world; own = self._object
        m = w.inverted_safe() @ own.matrix_world; self._set('matrix_inverse', [x for r in m for x in r])
    @property
    def vertex_indices(self): import numpy as np; v = self._get('vertex_indices'); return tuple(int(x) for x in v) if v is not None and hasattr(v, '__len__') else ()
    def vertex_indices_set(self, indices):
        l = [int(i) for i in indices]; n = _count(self._object)
        if any(not 0 <= i < n for i in l): raise RuntimeError(f'Error: Vertex index out of range (total vertices {n})')
        self._set('vertex_indices', [float(i) for i in sorted(set(l))])
def _count(o):
    if o.type in ('MESH', 'LATTICE'): return X.mesh_counts(o.data)[0]
    return sum(len(s.points) + 3 * len(s.bezier_points) for s in o.data.splines)
@impl('WarpModifier')
class WarpModifier: falloff_curve = property(lambda self: FalloffMap(self))
@impl('VertexWeightEditModifier')
class VertexWeightEditModifier: map_curve = property(lambda self: FalloffMap(self, 'map_curve'))
@impl('VertexWeightProximityModifier')
class VertexWeightProximityModifier: map_curve = property(lambda self: FalloffMap(self, 'map_curve'))
@impl('MeshDeformModifier')
class MeshDeformModifier: is_bound = property(lambda self: bool(self._get('is_bound')))
@impl('LaplacianDeformModifier')
class LaplacianDeformModifier: is_bind = property(lambda self: bool(self._get('is_bind')))


# ---- skin ----
class SkinVertex(Elem):
    __slots__ = (); _l = 'v'; _rna = 'MeshSkinVertex'; _coll = 'data'
    def _mu_get(self, key): return X.mesh_elem(self._m, key, self._i, 2)
    @property
    def radius(self): return X.owned('Array', self, 'a..skin_radius', X.mesh_elem(self._m, 'a..skin_radius', self._i, 2))
    @radius.setter
    def radius(self, v): X.mesh_set_elem(self._m, 'a..skin_radius', self._i, [float(x) for x in v])
    use_root = _efield('a..skin_root'); use_loose = _efield('a..skin_loose')
class SkinVertices(ElemCollection):
    def __init__(self, m): super().__init__(m, 'v', 0, 'MeshSkinVertexLayer.data', SkinVertex, 'POINT')
    def foreach_get(self, attr, out): fill(out, X.mesh_array(self._m, _SKIN[attr]), attr)
    def foreach_set(self, attr, v): X.mesh_assign(self._m, _SKIN[attr], v)
_SKIN = {'radius': 'a..skin_radius', 'use_root': 'a..skin_root', 'use_loose': 'a..skin_loose'}
def skin_ensure(m):
    """The data a skin modifier needs a vertex: radii of 0.25, the first vertex as root."""
    if _has(m, '.skin_radius'): return
    import numpy as np
    n = X.mesh_counts(m)[0]; X.mesh_add_attribute(m, '.skin_radius', 'FLOAT2', 'POINT'); X.mesh_assign(m, 'a..skin_radius', np.full(2 * n, .25, 'f4')); X.mesh_add_attribute(m, '.skin_root', 'BOOLEAN', 'POINT'); X.mesh_add_attribute(m, '.skin_loose', 'BOOLEAN', 'POINT')
    if n: X.mesh_set_elem(m, 'a..skin_root', 0, True)
class SkinLayers(bpy_prop_collection):
    _what = 'Mesh.skin_vertices'
    def __init__(self, m): self._m = m
    def _names(self): return [''] if _has(self._m, '.skin_radius') else []
    def _items(self): return [free('MeshSkinVertexLayer', self._m._doc, _m=self._m)] if _has(self._m, '.skin_radius') else []
@impl('MeshSkinVertexLayer')
class MeshSkinVertexLayer: name = ''; data = property(lambda self: SkinVertices(self._m))
D.Mesh.skin_vertices = property(lambda self: SkinLayers(self))
_new = D.Modifiers.new
def _modifier_new(self, name, type):
    m = _new(self, name, type)
    if type == 'SKIN' and self._o.type == 'MESH': skin_ensure(self._o.data)
    return m
D.Modifiers.new = _modifier_new

def texture_images():
    """Reads the files of images that textures use: modifiers look into them. One that is missing says so when it is looked at."""
    from . import data
    for t in data.textures:
        i = t.image if t.type == 'IMAGE' else None
        if i is not None and not i._get('has_data'):
            try: X.image_load(S.doc, i._h)
            except X.Error: pass
@impl('View3DCursor')
class View3DCursor:
    @property
    def matrix(self):
        k = self.rotation_mode; r = Quaternion(self.rotation_quaternion) if k == 'QUATERNION' else Quaternion(self.rotation_axis_angle[1:], self.rotation_axis_angle[0]) if k == 'AXIS_ANGLE' else Euler(self.rotation_euler, k)
        return Matrix.LocRotScale(self.location, r, None)
    @matrix.setter
    def matrix(self, m):
        k = self.rotation_mode; m = Matrix(m); r = m.to_quaternion(); self.location = m.translation
        if k == 'QUATERNION': self.rotation_quaternion = r
        elif k == 'AXIS_ANGLE': a, t = r.to_axis_angle(); self.rotation_axis_angle = (t, *a)
        else: self.rotation_euler = m.to_euler(k)
_LATTICE = 'MESH_CACHE ARMATURE CAST CURVE HOOK LATTICE MESH_DEFORM SHRINKWRAP SIMPLE_DEFORM WARP WAVE SOFT_BODY'
_SURFACE = _LATTICE + ' SMOOTH SURFACE ARRAY BEVEL BUILD DECIMATE EDGE_SPLIT MIRROR REMESH SCREW SOLIDIFY SUBSURF TRIANGULATE WELD'
_CURVE = _SURFACE + ' MESH_SEQUENCE_CACHE NODES'
_KINDS = {k: set(v.split()) for k, v in dict(LATTICE=_LATTICE, SURFACE=_SURFACE, CURVE=_CURVE, FONT=_CURVE, VOLUME='MESH_TO_VOLUME VOLUME_DISPLACE NODES', META='', POINTCLOUD='NODES', EMPTY='NODES').items()}
def fits(kind, modifier):
    """Whether Blender lets objects of this type have the modifier."""
    k = _KINDS.get(kind); return modifier not in ('MESH_TO_VOLUME', 'VOLUME_DISPLACE', 'LINEART') if kind == 'MESH' else k is None or modifier in k
