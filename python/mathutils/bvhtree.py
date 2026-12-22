"""`mathutils.bvhtree`."""
from _xen3d import BVHTree as _B, MeshData as _M
import _xen3d as _X


class BVHTree:
    """Finds the nearest point and ray hits on a mesh."""
    def __init__(self, t): self._t = t
    @classmethod
    def FromPolygons(cls, vertices, polygons, all_triangles=False, epsilon=0.0): return cls(_B.FromPolygons(vertices, polygons, all_triangles=all_triangles, epsilon=epsilon))
    @classmethod
    def FromObject(cls, object, depsgraph, deform=True, render=False, cage=False, epsilon=0.0): return cls(_B._of(object.evaluated_get(depsgraph).data if deform else object.data))
    @classmethod
    def FromBMesh(cls, bmesh, epsilon=0.0): return cls(_B._of(bmesh._mesh()))
    @classmethod
    def _of(cls, mesh): return cls(_B._of(mesh))
    def ray_cast(self, origin, direction, distance=1.8446744e19): return self._t.ray_cast(origin, direction, distance)
    def find_nearest(self, origin, distance=1.8446744e19): return self._t.find_nearest(origin, distance)
    def find_nearest_range(self, origin, distance=1.8446744e19): return self._t.find_nearest_range(origin, distance)
    def overlap(self, other_tree): return self._t.overlap(other_tree._t)
