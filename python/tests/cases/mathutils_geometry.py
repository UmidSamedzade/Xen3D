"""mathutils.geometry, kdtree and bvhtree on random shapes."""
import random, math
from mathutils import Vector, Matrix, geometry as G, kdtree, bvhtree
R = random.Random(3); r = lambda k=2.0: R.uniform(-k, k)
def v(n=3): return Vector([r() for _ in range(n)])
def poly(n, s=1.0): return [Vector((math.cos(i * math.tau / n) * s * R.uniform(.5, 1), math.sin(i * math.tau / n) * s * R.uniform(.5, 1))) for i in range(n)]
def flat(t): return None if t is None else [None if x is None else list(x) if hasattr(x, '__len__') else x for x in t] if hasattr(t, '__len__') else t
C = {'normal': lambda: G.normal(v(), v(), v()), 'normal4': lambda: G.normal([v() for _ in range(4)]), 'area_tri': lambda: G.area_tri(v(), v(), v()), 'volume': lambda: G.volume_tetrahedron(v(), v(), v(), v()),
     'plane_dist': lambda: G.distance_point_to_plane(v(), v(), v()), 'ray': lambda: G.intersect_ray_tri(v(), v(), v(), v(), v(), True), 'ray_open': lambda: G.intersect_ray_tri(v(), v(), v(), v(), v(), False),
     'line_line': lambda: G.intersect_line_line(v(), v(), v(), v()), 'line_line_2d': lambda: G.intersect_line_line_2d(v(2), v(2), v(2), v(2)), 'line_plane': lambda: G.intersect_line_plane(v(), v(), v(), v()),
     'plane_plane': lambda: G.intersect_plane_plane(v(), v(), v(), v()), 'line_sphere': lambda: G.intersect_line_sphere(v(), v(), v(), 1.5), 'line_sphere_open': lambda: G.intersect_line_sphere(v(), v(), v(), 1.5, False),
     'line_sphere_2d': lambda: G.intersect_line_sphere_2d(v(2), v(2), v(2), 1.5), 'circles': lambda: G.intersect_sphere_sphere_2d(v(2), 1.2, v(2), 1.5), 'point_line': lambda: G.intersect_point_line(v(), v(), v()),
     'point_tri': lambda: G.intersect_point_tri(v(), v(), v(), v()), 'point_tri_2d': lambda: G.intersect_point_tri_2d(v(2), v(2), v(2), v(2)), 'closest': lambda: G.closest_point_on_tri(v(), v(), v(), v()),
     'bary': lambda: G.barycentric_transform(v(), v(), v(), v(), v(), v(), v()), 'bezier': lambda: G.interpolate_bezier(v(), v(), v(), v(), 6), 'bezier_2d': lambda: G.interpolate_bezier(v(2), v(2), v(2), v(2), 4),
     'tri_tri': lambda: G.intersect_tri_tri_2d(v(2), v(2), v(2), v(2), v(2), v(2))}
for n, f in C.items():
    for i in range(12): attempt(f'{n}.{i}', lambda: flat(f()))
def area(p, t): return sum(abs((p[b] - p[a]).cross(p[c] - p[a])) / 2 for a, b, c in t)
for i in range(6):
    p = poly(5 + i); q = [x * .3 for x in reversed(p)]; t = G.tessellate_polygon([[x.to_3d() for x in p]]); fact(f'tess.{i}', [len(t), area(p, t)]); t = G.tessellate_polygon([[x.to_3d() for x in p], [x.to_3d() for x in q]]); fact(f'tess_hole.{i}', [len(t), area(p + q, t)])
    p = [v(2) for _ in range(12)]; fact(f'hull.{i}', sorted(G.convex_hull_2d(p))); a = G.box_fit_2d(p); w = [Matrix.Rotation(a, 2) @ x for x in p]; fact(f'fit.{i}', (max(x[0] for x in w) - min(x[0] for x in w)) * (max(x[1] for x in w) - min(x[1] for x in w)))
s = [Vector(n) for n in ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1), (.6, .6, .53))]; a, b = G.points_in_planes([(*n, -1.0) for n in s]); fact('planes', [sorted([round(x, 4) for x in p] for p in a), len(b)])
b = [[0, 0, R.uniform(.2, 1), R.uniform(.2, 1)] for _ in range(20)]; w, h = G.box_pack_2d(b); fact('box_pack.fits', all(x[0] >= 0 and x[0] + x[2] <= w + 1e-5 and x[1] + x[3] <= h + 1e-5 for x in b))
P = [v() for _ in range(300)]; k = kdtree.KDTree(300); [k.insert(p, i) for i, p in enumerate(P)]; k.balance(); q = [v() for _ in range(10)]
fact('kd.find', [[i, d] for _, i, d in map(k.find, q)]); fact('kd.n', [[i for _, i, _ in k.find_n(x, 5)] for x in q]); fact('kd.range', [sorted(i for _, i, _ in k.find_range(x, .6)) for x in q])
T = [tuple(R.sample(range(300), 3)) for _ in range(80)]; t = bvhtree.BVHTree.FromPolygons(P, T); fact('bvh.ray', [flat(t.ray_cast(x, y)) for x, y in zip(q, reversed(q))]); fact('bvh.near', [flat(t.find_nearest(x)) for x in q]); fact('bvh.range', [sorted(i for _, _, i, _ in t.find_nearest_range(x, .5)) for x in q])
u = bvhtree.BVHTree.FromPolygons([p + Vector((.3, 0, 0)) for p in P], T); fact('bvh.overlap', len(t.overlap(u)))
