"""The part of `openvdb` that modelling scripts use: dense float volumes turned into quads, over Xen3D's own mesher.
Volumes are held as dense blocks, not as OpenVDB trees; .vdb files are read and written."""
import math
from _xen3d_lazy import np
import _xen3d as _X


class GridClass:
    UNKNOWN, LEVEL_SET, FOG_VOLUME, STAGGERED = 'unknown', 'level set', 'fog volume', 'staggered'


class Transform:
    """Index to world, a 4x4 matrix."""
    def __init__(self, voxelSize=1.0, offset=(0.0, 0.0, 0.0)): self._m = np.diag([float(voxelSize)] * 3 + [1.0]); self._m[:3, 3] = offset
    @property
    def _s(self):
        """The voxel size where it is the same along unturned axes, else None."""
        m = self._m[:3, :3]; s = float(m[0, 0]); return s if s > 0 and np.allclose(m, np.eye(3) * s, rtol=1e-9, atol=abs(s) * 1e-9) else None
    typeName = 'LinearTransform'; isLinear = True
    def voxelSize(self, *a): return tuple(np.linalg.norm(self._m[:3, :3], axis=0).tolist())
    def voxelVolume(self, *a): return abs(float(np.linalg.det(self._m[:3, :3])))
    def indexToWorld(self, p): return tuple((self._m[:3, :3] @ np.asarray(p, 'f8') + self._m[:3, 3]).tolist())
    def worldToIndex(self, p): return tuple(np.linalg.solve(self._m[:3, :3], np.asarray(p, 'f8') - self._m[:3, 3]).tolist())
    def worldToIndexCellCentered(self, p): return tuple(int(math.floor(x + 0.5)) for x in self.worldToIndex(p))
    def worldToIndexNodeCentered(self, p): return tuple(int(math.floor(x)) for x in self.worldToIndex(p))
    def postScale(self, s): self._m = np.diag([*np.broadcast_to(np.asarray(s, 'f8'), 3), 1.0]) @ self._m
    def postTranslate(self, v): self._m[:3, 3] += np.asarray(v, 'f8')
    def preScale(self, s): self._m = self._m @ np.diag([*np.broadcast_to(np.asarray(s, 'f8'), 3), 1.0])
    def preTranslate(self, v): self._m[:3, 3] += self._m[:3, :3] @ np.asarray(v, 'f8')
    scale = postScale; translate = postTranslate
    def deepCopy(self): t = Transform(); t._m = self._m.copy(); return t
    def __eq__(self, o): return isinstance(o, Transform) and np.allclose(self._m, o._m)
def createLinearTransform(voxelSize=1.0):
    """From a voxel size, or from a matrix whose last row is the offset, as OpenVDB has it."""
    if not hasattr(voxelSize, '__iter__'): return Transform(voxelSize)
    t = Transform(); t._m = np.array(voxelSize, 'f8').T
    if t._m.shape != (4, 4): raise ValueError('expected a 4x4 matrix')
    return t


class FloatGrid:
    def __init__(self, background=0.0): self.background = float(background); self.name = ''; self.gridClass = GridClass.UNKNOWN; self.transform = Transform(); self.metadata = {}; self._a = None; self._lo = np.zeros(3, int)
    def copyFromArray(self, array, ijk=(0, 0, 0), tolerance=0.0):
        """Places an array indexed [x, y, z] with its first sample at index `ijk`."""
        a = np.asarray(array)
        if a.ndim != 3: raise ValueError(f'expected 3-dimensional array, found {a.ndim}-dimensional array')
        a = a.astype('f4'); ijk = np.array(ijk, int)
        if self._a is None: self._a, self._lo = a, ijk; return
        lo = np.minimum(self._lo, ijk); hi = np.maximum(self._lo + self._a.shape, ijk + a.shape); n = np.full(hi - lo, self.background, 'f4')
        for b, o in ((self._a, self._lo - lo), (a, ijk - lo)): n[tuple(slice(i, i + k) for i, k in zip(o, b.shape))] = b
        self._a, self._lo = n, lo
    def copyToArray(self, array, ijk=(0, 0, 0)):
        array[...] = self.background
        if self._a is None: return
        o = self._lo - np.array(ijk, int); s = [(max(0, k), min(n, k + m)) for k, n, m in zip(o, array.shape, self._a.shape)]
        if all(a < b for a, b in s): array[tuple(slice(a, b) for a, b in s)] = self._a[tuple(slice(a - k, b - k) for (a, b), k in zip(s, o))]
    def _active(self): return np.argwhere(self._a != np.float32(self.background)) + self._lo if self._a is not None else np.zeros((0, 3), int)
    def activeVoxelCount(self): return 0 if self._a is None else int((self._a != np.float32(self.background)).sum())
    def empty(self): return self.activeVoxelCount() == 0
    def evalActiveVoxelBoundingBox(self): p = self._active(); return (tuple(p.min(0).tolist()), tuple(p.max(0).tolist())) if len(p) else ((0, 0, 0), (0, 0, 0))
    def evalActiveVoxelDim(self): a, b = self.evalActiveVoxelBoundingBox(); return tuple(j - i + 1 for i, j in zip(a, b)) if not self.empty() else (0, 0, 0)
    def evalMinMax(self): p = self._a[self._a != np.float32(self.background)]; return float(p.min()), float(p.max())
    def convertToPolygons(self, isovalue=0.0, adaptivity=0.0):
        """(points, triangles, quads) of the isosurface."""
        if self._a is None: return np.zeros((0, 3), 'f4'), np.zeros((0, 3), 'u4'), np.zeros((0, 4), 'u4')
        t = self.transform; u = t._s; m = _X.volume_to_mesh(np.ascontiguousarray(self._a), t.indexToWorld(self._lo) if u else tuple(map(float, self._lo)), u or 1.0, float(isovalue), float(adaptivity)); p = _X.mesh_array(m, 'v.co').reshape(-1, 3).copy(); p = p if u else (p @ t._m[:3, :3].T + t._m[:3, 3]).astype('f4'); off, cv = np.append(_X.mesh_array(m, 'p.loop_start'), _X.mesh_counts(m)[3]).astype(int), _X.mesh_array(m, 'l.vertex_index'); n = np.diff(off); s = off[:-1]
        # Blender's scripts expect OpenVDB's winding, which faces towards smaller values.
        t = [np.stack([cv[s[n == k] + i] for i in range(k)][::-1], 1).astype('u4') if (n == k).any() else np.zeros((0, k), 'u4') for k in (3, 4)]; return p, t[0], t[1]
    def convertToQuads(self, isovalue=0.0): p, _, q = self.convertToPolygons(isovalue); return p, q
    @classmethod
    def createLevelSetFromPolygons(cls, points, triangles=None, quads=None, transform=None, halfWidth=3.0):
        t = transform or Transform()
        if t._s is None: raise _X.Error('not supported by Xen3D: a level set from polygons in voxels that are not cubes along the axes')
        f = [*map(list, triangles if triangles is not None else ()), *map(list, quads if quads is not None else ())]; m = _X.MeshData.from_pydata([tuple(map(float, p)) for p in points], [], f); a, o = _X.mesh_to_volume(m, t._s, halfWidth * t._s); g = cls(halfWidth * t._s); g.gridClass = GridClass.LEVEL_SET; g.transform = Transform(t._s, o); g.copyFromArray(a); return g
    def deepCopy(self): import copy; return copy.deepcopy(self)
    def __repr__(self): return f'FloatGrid({self.activeVoxelCount()} active voxels)'
class Vec3SGrid(FloatGrid):
    """Vectors of three numbers: arrays are indexed [x, y, z, component]."""
    valueTypeName = 'vec3s'
    def __init__(self, background=(0.0, 0.0, 0.0)): FloatGrid.__init__(self); self.background = tuple(map(float, background))
    def copyFromArray(self, array, ijk=(0, 0, 0), tolerance=0.0):
        a = np.asarray(array).astype('f4')
        if a.ndim != 4 or a.shape[3] != 3: raise ValueError(f'expected an array of shape (x, y, z, 3), found {a.shape}')
        if self._a is not None: raise _X.Error('not supported by Xen3D: copying a second array into a Vec3SGrid')
        self._a, self._lo = a, np.array(ijk, int)
    def _on(self): return (self._a != np.asarray(self.background, 'f4')).any(-1)
    def _active(self): return np.argwhere(self._on()) + self._lo if self._a is not None else np.zeros((0, 3), int)
    def activeVoxelCount(self): return 0 if self._a is None else int(self._on().sum())
    def evalMinMax(self): p = self._a[self._on()]; return tuple(p.min(0).tolist()), tuple(p.max(0).tolist())
    def convertToPolygons(self, *a, **k): raise TypeError('only grids of single numbers have an isosurface')
    convertToQuads = convertToPolygons


def _grid(d):
    b = d['background']; g = FloatGrid(b[0]) if len(b) == 1 else Vec3SGrid(b); g.name = d['name']; g.gridClass = d['class'] or GridClass.UNKNOWN; g.transform._m = np.array(d['matrix']).reshape(4, 4).T.copy(); g.metadata = {k: v for k, v in d['meta'] if not k.startswith('file_')}
    if 'values' in d and d['values'].size: g._a = d['values']; g._lo = np.array(d['origin'], int)
    return g
def readAll(filename):
    """(grids, metadata) of a .vdb file. Whole numbers and doubles become floats; grids are held as dense blocks."""
    return [_grid(d) for d in _X.vdb_read(filename, None, True)], {}
def read(filename, gridname):
    l = _X.vdb_read(filename, gridname, True)
    if not l: raise KeyError(f"file {filename} has no grid named \"{gridname}\"")
    return _grid(l[0])
def readAllGridMetadata(filename): return [_grid(d) for d in _X.vdb_read(filename, None, False)]
def readGridMetadata(filename, gridname):
    l = _X.vdb_read(filename, gridname, False)
    if not l: raise KeyError(f"file {filename} has no grid named \"{gridname}\"")
    return _grid(l[0])
def write(filename, grids, metadata=None):
    """One grid or a sequence of them, compressed as OpenVDB does by default; as half floats when the first grid says `saveFloatAsHalf`."""
    l = list(grids) if hasattr(grids, '__iter__') else [grids]; out = []
    for g in l:
        v = isinstance(g, Vec3SGrid); a = g._a if g._a is not None else np.zeros((0, 0, 0, 3) if v else (0, 0, 0), 'f4')
        out.append({'name': g.name, 'class': '' if g.gridClass == GridClass.UNKNOWN else g.gridClass, 'background': list(g.background) if v else [g.background], 'matrix': g.transform._m.T.ravel().tolist(), 'origin': [int(x) for x in g._lo] if g._a is not None else [0, 0, 0], 'values': np.ascontiguousarray(a, 'f4'), 'meta': [(k, str(x)) for k, x in g.metadata.items()]})
    _X.vdb_write(filename, out, 'BLOSC', any(getattr(g, 'saveFloatAsHalf', False) for g in l))


def __getattr__(n):
    if n[:2] == '__': raise AttributeError(n)
    raise AttributeError(f'not supported by Xen3D: openvdb.{n}; FloatGrid, Vec3SGrid, GridClass, createLinearTransform, read, readAll and write are')
