"""`mathutils.geometry`, written from the textbook formulas."""
import math
from _xen3d_lazy import np
import _xen3d as _X
from . import Vector, Matrix


def _v(p, n=3): p = list(p); return Vector((p + [0.0] * n)[:n])
def _c2(a, b): return a[0] * b[1] - a[1] * b[0]


def normal(*pts):
    """Unit normal of a polygon given as vectors or one sequence of them."""
    p = [_v(x) for x in (pts[0] if len(pts) == 1 else pts)]
    if len(p) < 3: raise ValueError('normal(): expected 3 or more vectors')
    n = Vector((0, 0, 0))
    if len(p) == 3: n = (p[0] - p[1]).cross(p[1] - p[2])
    else:
        for a, b in zip([p[-1]] + p[:-1], p): n += Vector(((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)))
    return n.normalized()
def area_tri(a, b, c): a, b, c = _v(a), _v(b), _v(c); return (b - a).cross(c - a).length / 2
def volume_tetrahedron(a, b, c, d): a, b, c, d = map(_v, (a, b, c, d)); return abs((a - b).dot((b - c).cross(c - d))) / 6
def distance_point_to_plane(pt, plane_co, plane_no): return (_v(pt) - _v(plane_co)).dot(_v(plane_no).normalized())
def intersect_ray_tri(v1, v2, v3, ray, orig, clip=True):
    a, b, c, d, o = map(_v, (v1, v2, v3, ray, orig)); e1, e2 = b - a, c - a; d.normalize(); p = d.cross(e2); det = e1.dot(p)
    if abs(det) < 1e-8: return None
    t = o - a; u = t.dot(p) / det; q = t.cross(e1); v = d.dot(q) / det
    if clip and (u < 0 or v < 0 or u + v > 1): return None
    k = e2.dot(q) / det; return None if k < 0 else o + d * k
def intersect_line_line(v1, v2, v3, v4):
    """The nearest points of two endless lines, or None when they are parallel."""
    a, b, c, d = map(_v, (v1, v2, v3, v4)); u, v, w = b - a, d - c, a - c; uu, uv, vv = u.dot(u), u.dot(v), v.dot(v); det = uu * vv - uv * uv
    if uu == 0 or vv == 0 or det <= 1e-12 * uu * vv: return None
    s = (uv * v.dot(w) - vv * u.dot(w)) / det; t = (uu * v.dot(w) - uv * u.dot(w)) / det; return a + u * s, c + v * t
def intersect_line_line_2d(a, b, c, d):
    a, b, c, d = (_v(x, 2) for x in (a, b, c, d)); r, s = b - a, d - c; k = _c2(r, s)
    if k == 0: return None
    t, u = _c2(c - a, s) / k, _c2(c - a, r) / k; return a + r * t if -1e-6 <= t <= 1 + 1e-6 and -1e-6 <= u <= 1 + 1e-6 else None
def intersect_line_plane(line_a, line_b, plane_co, plane_no, no_flip=False):
    a, b, c, n = map(_v, (line_a, line_b, plane_co, plane_no)); u = b - a; d = n.dot(u); return a + u * (n.dot(c - a) / d) if abs(d) > 1e-6 else None
def intersect_plane_plane(a_co, a_no, b_co, b_no):
    p, n, q, m = map(_v, (a_co, a_no, b_co, b_no)); d = n.cross(m); l = d.length_squared
    return (None, None) if l < 1e-12 else ((m.cross(d) * n.dot(p) + d.cross(n) * m.dot(q)) / l, d.normalized())
def _roots(a, b, r2, c, clip):
    d = b - a; f = a - c; q = d.dot(d); h = f.dot(d); s = h * h - q * (f.dot(f) - r2)
    if q == 0 or s < 0: return None, None
    s = math.sqrt(s); t = ((-h + s) / q, (-h - s) / q if s else math.nan); return tuple(a + d * k if k == k and (not clip or 0 <= k <= 1) else None for k in t)
def intersect_line_sphere(line_a, line_b, sphere_co, sphere_radius, clip=True): return _roots(_v(line_a), _v(line_b), sphere_radius ** 2, _v(sphere_co), clip)
def intersect_line_sphere_2d(line_a, line_b, sphere_co, sphere_radius, clip=True): return _roots(_v(line_a, 2), _v(line_b, 2), sphere_radius ** 2, _v(sphere_co, 2), clip)
def intersect_sphere_sphere_2d(p_a, radius_a, p_b, radius_b):
    a, b = _v(p_a, 2), _v(p_b, 2); d = b - a; l = d.length
    if l == 0 or l > radius_a + radius_b or l < abs(radius_a - radius_b): return None, None
    k = (radius_a ** 2 - radius_b ** 2 + l * l) / (2 * l); h = math.sqrt(max(radius_a ** 2 - k * k, 0)); m = a + d * (k / l); o = Vector((d.y, -d.x)) * (h / l); return m + o, m - o
def intersect_point_line(pt, line_a, line_b):
    """The nearest point of an endless line and how far along it lies (0 to 1 between the ends)."""
    p, a, b = _v(pt), _v(line_a), _v(line_b); u = b - a; q = u.dot(u); t = u.dot(p - a) / q if q else 0.0; r = a + u * t; return (r if len(list(pt)) > 2 or len(list(line_a)) > 2 else r), t
def intersect_point_tri(pt, tri_p1, tri_p2, tri_p3):
    """The point dropped on the triangle's plane if it lies inside, else None."""
    p, a, b, c = map(_v, (pt, tri_p1, tri_p2, tri_p3)); n = (b - a).cross(c - a)
    if n.length_squared == 0: return None
    q = p - n * (n.dot(p - a) / n.length_squared); return q if all(n.dot((y - x).cross(q - x)) >= 0 for x, y in ((a, b), (b, c), (c, a))) else None
def intersect_point_tri_2d(pt, tri_p1, tri_p2, tri_p3):
    p, a, b, c = (_v(x, 2) for x in (pt, tri_p1, tri_p2, tri_p3)); s = [_c2(y - x, p - x) for x, y in ((a, b), (b, c), (c, a))]; return 1 if all(x >= 0 for x in s) else -1 if all(x <= 0 for x in s) else 0
def intersect_point_quad_2d(pt, quad_p1, quad_p2, quad_p3, quad_p4): a, b, c, d = quad_p1, quad_p2, quad_p3, quad_p4; return intersect_point_tri_2d(pt, a, b, c) or intersect_point_tri_2d(pt, a, c, d)
def intersect_tri_tri_2d(a1, a2, a3, b1, b2, b3):
    p, q = ([_v(x, 2) for x in t] for t in ((a1, a2, a3), (b1, b2, b3)))
    for t in (p, q):
        for i in range(3):
            e = t[i] - t[i - 1]; n = Vector((-e.y, e.x)); u, v = [n.dot(x) for x in p], [n.dot(x) for x in q]
            if max(u) < min(v) or max(v) < min(u): return False
    return True
def closest_point_on_tri(pt, tri_p1, tri_p2, tri_p3):
    p, a, b, c = map(_v, (pt, tri_p1, tri_p2, tri_p3)); q = intersect_point_tri(p, a, b, c)
    if q is not None: return q
    out = []
    for x, y in ((a, b), (b, c), (c, a)): d = y - x; l = d.dot(d); out.append(x + d * (min(max(d.dot(p - x) / l, 0.0), 1.0) if l else 0.0))
    return min(out, key=lambda r: (r - p).length_squared)
def barycentric_transform(point, tri_a1, tri_a2, tri_a3, tri_b1, tri_b2, tri_b3):
    """Moves a point from one triangle's space to another's, keeping its height scaled by their sizes."""
    p, a, b, c, d, e, f = map(_v, (point, tri_a1, tri_a2, tri_a3, tri_b1, tri_b2, tri_b3)); n, m = (b - a).cross(c - a), (e - d).cross(f - d); l = n.length
    if l == 0: raise ValueError('barycentric_transform(): the first triangle has no area')
    h = n.dot(p - a) / l; q = p - n * (h / l); u, v = n.dot((c - b).cross(q - b)) / (l * l), n.dot((a - c).cross(q - c)) / (l * l); r = d * u + e * v + f * (1 - u - v); return r + m.normalized() * (h * math.sqrt(m.length / l))
def points_in_planes(planes, epsilon_coplanar=1e-4, epsilon_isect=1e-6):
    """Corners of the region behind all the planes, and which planes made them."""
    pl = [_v(p, 4) for p in planes]; out, used = [], set()
    for i in range(len(pl)):
        for j in range(i + 1, len(pl)):
            n1, n2 = pl[i].xyz, pl[j].xyz; x = n1.cross(n2)
            if x.length_squared <= epsilon_coplanar: continue
            for k in range(j + 1, len(pl)):
                n3 = pl[k].xyz; d = x.dot(n3)
                if abs(d) <= epsilon_coplanar: continue
                p = (n2.cross(n3) * -pl[i].w + n3.cross(n1) * -pl[j].w + x * -pl[k].w) / d
                if all(q.xyz.dot(p) + q.w <= epsilon_isect for q in pl): out.append(p); used |= {i, j, k}
    return out, sorted(used)
def interpolate_bezier(knot1, handle1, handle2, knot2, resolution):
    if resolution <= 1: raise ValueError('resolution must be 2 or over')
    p = [Vector(x) for x in (knot1, handle1, handle2, knot2)]; out = []
    for i in range(resolution): t = i / (resolution - 1); s = 1 - t; out.append(p[0] * (s ** 3) + p[1] * (3 * s * s * t) + p[2] * (3 * s * t * t) + p[3] * (t ** 3))
    return out
def tessellate_polygon(polylines):
    """Fills outlines (the later ones may be holes) with triangles; indices run over all points in order."""
    loops = [[_v(p) for p in l] for l in polylines]; pts = [p for l in loops for p in l]
    if not loops or len(loops[0]) < 3: return []
    n = normal(loops[0]); q = n.rotation_difference(Vector((0, 0, 1))) if n.length else None; flat = [(q @ p).to_2d() if q else p.to_2d() for p in pts]
    if len(loops) == 1: return [tuple(t) for t in _X.fill_polygon([tuple(p) for p in flat], [])]
    ends = []; k = 0
    for l in loops[:-1]: k += len(l); ends.append(k)
    return [tuple(t) for t in _X.fill_polygon([tuple(p) for p in flat], ends)]
def convex_hull_2d(points):
    """Indices of the hull's corners, counter-clockwise."""
    p = [tuple(map(float, x))[:2] for x in points]; o = sorted(range(len(p)), key=lambda i: (p[i][1], p[i][0]))
    if len(o) < 3: return o
    def half(o):
        h = []
        for i in o:
            while len(h) > 1 and _c2((p[h[-1]][0] - p[h[-2]][0], p[h[-1]][1] - p[h[-2]][1]), (p[i][0] - p[h[-2]][0], p[i][1] - p[h[-2]][1])) <= 0: h.pop()
            h.append(i)
        return h
    a, b = half(o), half(o[::-1]); return a[:-1] + b[:-1]
def box_fit_2d(points):
    """Angle that turns the points into their tightest axis-aligned box."""
    p = np.array([list(x)[:2] for x in points], 'f8'); h = convex_hull_2d(p); best = (math.inf, 0.0)
    for i in range(len(h)):
        d = p[h[i]] - p[h[i - 1]]; a = -math.atan2(d[1], d[0]); c, s = math.cos(a), math.sin(a); q = p[h] @ np.array([[c, s], [-s, c]]); w = np.ptp(q, axis=0); best = min(best, (w[0] * w[1], a))
    return best[1]
def box_pack_2d(boxes):
    """Places [x, y, width, height, ...] boxes without overlap by writing x and y; returns the total (width, height)."""
    o = sorted(range(len(boxes)), key=lambda i: (-boxes[i][3], -boxes[i][2], i)); area = sum(b[2] * b[3] for b in boxes); W = max([math.sqrt(area) * 1.05] + [b[2] for b in boxes]); x = y = h = tw = 0.0
    for i in o:
        b = boxes[i]
        if x and x + b[2] > W: y += h; x = h = 0.0
        b[0], b[1] = x, y; x += b[2]; h = max(h, b[3]); tw = max(tw, x)
    return tw, y + h
def delaunay_2d_cdt(vert_coords, edges, faces, output_type, epsilon, need_ids=True): raise _X.Error('not supported by Xen3D: mathutils.geometry.delaunay_2d_cdt(); use tessellate_polygon or xen3d.mesh.fill')
