"""`mathutils.interpolate`."""
from . import Vector


def poly_3d_calc(veclist, pt):
    """Mean value weights of a point in a polygon: one a corner, adding up to 1."""
    p = Vector(pt); v = [Vector(x) - p for x in veclist]; n = len(v)
    if n == 0: return []
    d = [x.length for x in v]
    for i in range(n):
        if d[i] < 1e-10: return [float(k == i) for k in range(n)]
    for i in range(n):  # on an edge: straight between its ends
        j = (i + 1) % n; e = v[j] - v[i]; l = e.length
        if l > 1e-10 and v[i].cross(v[j]).length <= 1e-6 * l * l and v[i].dot(v[j]) < 0: return [d[j] / (d[i] + d[j]) if k == i else d[i] / (d[i] + d[j]) if k == j else 0.0 for k in range(n)]
    t = [v[i].cross(v[(i + 1) % n]).length / (d[i] * d[(i + 1) % n] + v[i].dot(v[(i + 1) % n])) for i in range(n)]; w = [(t[i - 1] + t[i]) / d[i] for i in range(n)]; s = sum(w); return [x / s for x in w]
