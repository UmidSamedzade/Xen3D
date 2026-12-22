"""The part of `openvdb` that modelling scripts use: dense float volumes turned into quads, over Xen3D's own mesher.
Volumes are held as dense blocks, not as OpenVDB trees; .vdb files are not read or written."""
import math
from _xen3d_lazy import np
import _xen3d as _X


class GridClass:
    UNKNOWN, LEVEL_SET, FOG_VOLUME, STAGGERED = 'unknown', 'level set', 'fog volume', 'staggered'


class Transform:
    """Uniform scaling with an offset: index to world."""
    def __init__(self, voxelSize=1.0, offset=(0.0, 0.0, 0.0)): self._s = float(voxelSize); self._o = np.array(offset, 'f8')
    def voxelSize(self, *a): return (self._s,) * 3
    def indexToWorld(self, p): return tuple((np.asarray(p, 'f8') * self._s + self._o).tolist())
    def worldToIndex(self, p): return tuple(((np.asarray(p, 'f8') - self._o) / self._s).tolist())
    def worldToIndexCellCentered(self, p): return tuple(int(math.floor(x + 0.5)) for x in self.worldToIndex(p))
    def scale(self, s):
        if hasattr(s, '__iter__'):
            if len(set(s)) != 1: raise _X.Error('not supported by Xen3D: openvdb transforms with different scales an axis')
            s = s[0]
        self._s *= s; self._o = self._o * s
    def translate(self, v): self._o = self._o + np.asarray(v, 'f8')
    postScale = scale; postTranslate = translate
    def deepCopy(self): return Transform(self._s, self._o)
def createLinearTransform(voxelSize=1.0):
    if hasattr(voxelSize, '__iter__'): raise _X.Error('not supported by Xen3D: openvdb.createLinearTransform with a matrix; give a voxel size')
    return Transform(voxelSize)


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
        m = _X.volume_to_mesh(np.ascontiguousarray(self._a), self.transform.indexToWorld(self._lo), self.transform._s, float(isovalue), float(adaptivity)); p = _X.mesh_array(m, 'v.co').reshape(-1, 3).copy(); off, cv = np.append(_X.mesh_array(m, 'p.loop_start'), _X.mesh_counts(m)[3]).astype(int), _X.mesh_array(m, 'l.vertex_index'); n = np.diff(off); s = off[:-1]
        # Blender's scripts expect OpenVDB's winding, which faces towards smaller values.
        t = [np.stack([cv[s[n == k] + i] for i in range(k)][::-1], 1).astype('u4') if (n == k).any() else np.zeros((0, k), 'u4') for k in (3, 4)]; return p, t[0], t[1]
    def convertToQuads(self, isovalue=0.0): p, _, q = self.convertToPolygons(isovalue); return p, q
    @classmethod
    def createLevelSetFromPolygons(cls, points, triangles=None, quads=None, transform=None, halfWidth=3.0):
        t = transform or Transform(); f = [*map(list, triangles if triangles is not None else ()), *map(list, quads if quads is not None else ())]; m = _X.MeshData.from_pydata([tuple(map(float, p)) for p in points], [], f); a, o = _X.mesh_to_volume(m, t._s, halfWidth * t._s); g = cls(halfWidth * t._s); g.gridClass = GridClass.LEVEL_SET; g.transform = Transform(t._s, o); g.copyFromArray(a); return g
    def deepCopy(self): import copy; return copy.deepcopy(self)
    def __repr__(self): return f'FloatGrid({self.activeVoxelCount()} active voxels)'
def __getattr__(n):
    if n[:2] == '__': raise AttributeError(n)
    raise AttributeError(f'not supported by Xen3D: openvdb.{n}; FloatGrid, GridClass and createLinearTransform are')
