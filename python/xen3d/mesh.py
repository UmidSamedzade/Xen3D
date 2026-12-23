"""Meshes as values. Every function takes meshes and returns new ones; nothing depends on a selection, a mode or a scene.

A mesh is a native `MeshData`; build one here, inspect it with `facts()`, read its arrays with `verts()`, `faces()`, `uvs()`.
Units are metres, Z is up. Points are any sequences of numbers or numpy arrays. `Edges` arguments accept a list of indices, a numpy
index array, a boolean mask, or the name of a seam or edge attribute (see `edges_where` and `edges_named`)."""
from __future__ import annotations
import json, math
from typing import Any, Callable, Iterable, Mapping, Sequence, Union
from _xen3d_lazy import np
import _xen3d as X
from . import Error

Mesh = X.MeshData
Points = Union[Sequence[Sequence[float]], 'np.ndarray']
Edges = Union[Sequence[int], 'np.ndarray', str]


# ---- plain data ----
def from_arrays(verts: Points, faces: Iterable[Sequence[int]] = (), edges: Iterable[Sequence[int]] = (), name: str = '') -> Mesh:
    """A mesh from vertex positions, faces as vertex index lists (any length of 3 or more) and loose edges."""
    return X.MeshData(_finite(verts, 'from_arrays'), [list(map(int, f)) for f in faces], [list(map(int, e)) for e in edges], name)
def _finite(p, what):
    p = np.asarray(p, 'f4').reshape(-1, 3); bad = np.flatnonzero(~np.isfinite(p).all(1))
    if len(bad): raise Error(f"{what}: vertex {bad[0]} is not finite {tuple(map(float, p[bad[0]]))}" + (f' ({len(bad)} such vertices)' if len(bad) > 1 else '') + '; look for a division by zero or a root of a negative number')
    return p
def _off(mesh): return np.append(X.mesh_array(mesh, 'p.loop_start'), X.mesh_counts(mesh)[3]).astype(int)
def copy(mesh: Mesh) -> Mesh: "An independent copy."; return X.MeshData._of(mesh)
def verts(mesh: Mesh) -> np.ndarray: "Positions, (n, 3) float32."; return np.array(X.mesh_array(mesh, 'v.co')).reshape(-1, 3)
def edges(mesh: Mesh) -> np.ndarray: "Vertex pairs, (n, 2)."; return np.array(X.mesh_array(mesh, 'e.vertices')).reshape(-1, 2)
def faces(mesh: Mesh) -> list[list[int]]: "Vertex indices of every face."; o = _off(mesh).tolist(); c = X.mesh_array(mesh, 'l.vertex_index').tolist(); return [c[a:b] for a, b in zip(o, o[1:])]
def normals(mesh: Mesh) -> np.ndarray: "Unit normals of the faces, (n, 3)."; return np.array(X.mesh_array(mesh, 'p.normal')).reshape(-1, 3)
def uvs(mesh: Mesh, name: str | None = None) -> np.ndarray:
    """UV coordinates a face corner, (corners, 2); the active map unless named."""
    n = X.mesh_uvs(mesh)[0]
    if not n: raise Error('the mesh has no UV map; make one with xen3d.uv.unwrap or xen3d.uv.smart')
    name = name or n[min(X.mesh_uvs(mesh)[1], len(n) - 1)]
    if name not in n: raise Error(f"no UV map '{name}'; it has {', '.join(n)}")
    return np.array(X.mesh_array(mesh, 'a.' + name)).reshape(-1, 2)
def move_verts(mesh: Mesh, positions: Points) -> Mesh: "The same mesh with new vertex positions."; m = copy(mesh); X.mesh_assign(m, 'v.co', _finite(positions, 'move_verts').ravel()); return _weigh(m) if _marked(m) else m
def deform(mesh: Mesh, fn: Callable[[np.ndarray], np.ndarray]) -> Mesh: "Positions passed through `fn((n, 3) array) -> (n, 3) array`."; return move_verts(mesh, fn(verts(mesh)))
def facts(mesh: Mesh) -> dict[str, Any]:
    """Counts, size, area, volume, UV maps, materials used and vertex groups: what to look at first."""
    v, e, f, c = X.mesh_counts(mesh); vol, area, box = X.mesh_measure(mesh); mi = X.mesh_array(mesh, 'p.material_index') if f else np.zeros(0, int); sizes = np.diff(_off(mesh)) if f else np.zeros(0, int)
    return {'verts': v, 'edges': e, 'faces': f, 'tris': int((sizes - 2).sum()), 'min': list(box[0]) if box else None, 'max': list(box[1]) if box else None, 'size': [b - a for a, b in zip(*box)] if box else None, 'area': area, 'volume': vol, 'uv_maps': X.mesh_uvs(mesh)[0], 'material_slots': sorted(set(np.asarray(mi).tolist())), 'groups': X.group_names(mesh)}


# ---- moving and joining ----
def matrix(move: Sequence[float] = (0, 0, 0), rotate: Sequence[float] = (0, 0, 0), scale: float | Sequence[float] = 1.0) -> np.ndarray:
    """4 x 4 matrix: scale, then turn about X, Y, Z (degrees), then move."""
    x, y, z = np.radians(np.asarray(rotate, 'f8')); cx, sx, cy, sy, cz, sz = math.cos(x), math.sin(x), math.cos(y), math.sin(y), math.cos(z), math.sin(z)
    r = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]]) @ np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]) @ np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]]); m = np.eye(4); m[:3, :3] = r * (np.asarray(scale, 'f8') if hasattr(scale, '__iter__') else float(scale)); m[:3, 3] = move; return m
def transform(mesh: Mesh, m: Any = None, *, move: Sequence[float] = (0, 0, 0), rotate: Sequence[float] = (0, 0, 0), scale: float | Sequence[float] = 1.0) -> Mesh:
    """Moved by a 4 x 4 matrix, or by move/rotate (degrees)/scale. A mirroring matrix also turns the faces, so they keep facing outward."""
    q = np.asarray(m if m is not None else matrix(move, rotate, scale), 'f8').reshape(4, 4); o = copy(mesh); X.mesh_transform(o, q.tolist())
    if np.linalg.det(q[:3, :3]) < 0: X.mesh_flip(o)
    return o
def flip(mesh: Mesh) -> Mesh: "All faces turned round."; o = copy(mesh); X.mesh_flip(o); return o
def join(meshes: Iterable[Mesh], name: str = '') -> Mesh:
    """One mesh from many. Material slot numbers are kept as they are: give parts the numbers they shall have with `set_material`."""
    l = list(meshes)
    if not l: raise Error('join needs at least one mesh')
    b = X.BMeshCore(); [b.append(m) for m in l]; o, _ = b.finish(); o._set_name(name or l[0]._get_name()); return o
def separate(mesh: Mesh, by: str = 'LOOSE') -> list[Mesh]: "Parts of a mesh by 'LOOSE' pieces or by 'MATERIAL'."; o = copy(mesh); r = X.separate(o, by); return [o, *r]
def array(mesh: Mesh, count: int, step: Sequence[float]) -> Mesh: "`count` copies in a row, each `step` further."; return join(transform(mesh, move=[s * i for s in step]) for i in range(count))
def radial(mesh: Mesh, count: int, axis: str = 'Z', angle: float = 360.0) -> Mesh: "`count` copies turned about an axis through the origin, spread over `angle` degrees."; k = 'XYZ'.index(axis); n = count if abs(angle) >= 360 else count - 1; return join(transform(mesh, rotate=[angle * i / n if a == k else 0 for a in range(3)]) for i in range(count))
def mirror(mesh: Mesh, axis: str = 'X', merge: float = 1e-5) -> Mesh:
    """The mesh and its mirror image, welded where they meet within `merge`; faces lying in the mirror plane go, so halves join into one solid."""
    k = 'XYZ'.index(axis); on = np.abs(verts(mesh)[:, k]) <= merge; f = np.array([all(on[v] for v in x) for x in faces(mesh)], bool); half = delete_faces(mesh, f) if f.any() else mesh
    return weld(join([half, transform(half, scale=[-1 if a == k else 1 for a in range(3)])]), merge)


# ---- solids ----
def box(size: float | Sequence[float] = 1.0, center: Sequence[float] = (0, 0, 0)) -> Mesh: "A box of the given full size."; s = [size] * 3 if not hasattr(size, '__iter__') else size; return transform(X.primitive('cube', {'size': 1.0}), move=center, scale=s)
def plane(size: float | Sequence[float] = 1.0, cuts: int = 1) -> Mesh: "A flat square or rectangle in XY, facing up, in `cuts` x `cuts` faces."; s = [size] * 2 if not hasattr(size, '__iter__') else size; return transform(X.primitive('grid', {'x': cuts, 'y': cuts, 'size': 1.0}), scale=[*s, 1.0])
def cylinder(radius: float = 0.5, height: float = 1.0, segments: int = 32, radius_top: float | None = None, caps: bool = True) -> Mesh: "Upright cylinder or cone about Z, centred; `radius_top` 0 makes a point."; return X.primitive('cone', {'vertices': segments, 'radius1': radius, 'radius2': radius if radius_top is None else radius_top, 'depth': height, 'cap': 'NGON' if caps else 'NOTHING'})
def sphere(radius: float = 0.5, segments: int = 32, rings: int = 16) -> Mesh: "Latitude and longitude sphere."; return X.primitive('uv_sphere', {'segments': segments, 'rings': rings, 'radius': radius})
def ico(radius: float = 0.5, subdivisions: int = 3) -> Mesh: "Sphere of even triangles."; return X.primitive('ico_sphere', {'subdivisions': subdivisions, 'radius': radius})
def torus(major: float = 0.5, minor: float = 0.1, segments: int = 48, sides: int = 16) -> Mesh: "Ring about Z."; return X.primitive('torus', {'major_segments': segments, 'minor_segments': sides, 'major_radius': major, 'minor_radius': minor})
def loft(rings: Sequence[Points], *, closed: bool = True, cyclic: bool = False, caps: bool | tuple[bool, bool] = True, chart_angle: float = 35.0) -> Mesh:
    """Skin through rings of equal point count. `closed`: each ring is a loop; `cyclic`: the last joins the first. A ring whose points coincide
    becomes a tip. UVs come out in metres, one chart a side; the face attribute "chart" numbers them."""
    a, b = (caps, caps) if isinstance(caps, bool) else caps; return X.loft(rings, closed, cyclic, a, b, math.radians(chart_angle))[0]
def revolve(profile: Points, *, segments: int = 64, angle: float = 360.0, axis: Sequence[float] = (0, 0, 1)) -> Mesh: "(radius, height) points turned about an axis through the origin; `angle` in degrees."; return X.revolve(profile, axis, math.radians(angle), segments)[0]
def sweep(profile: Points, path: Points, *, closed: bool = True, cyclic: bool = False, caps: bool = True, up: Sequence[float] | None = None, twist: float = 0.0, scale: Sequence[float] | None = None, chart_angle: float = 35.0) -> Mesh: "A 2D profile drawn along 3D points without twisting; `twist` degrees over the length, `scale` a number a path point."; return X.sweep(profile, path, closed, cyclic, caps, up, math.radians(twist), list(map(float, scale or ())), math.radians(chart_angle))[0]
def extrude(outline: Points, height: float, holes: Sequence[Points] = ()) -> Mesh: "A 2D outline, with holes, from z 0 to `height`."; return X.extrude_polygon(outline, holes, height)[0]
def charts(mesh: Mesh) -> np.ndarray: "The chart number of each face of a loft, revolve, sweep or extrusion."; return np.array(X.mesh_array(mesh, 'a.chart'))
def round_corners(points: Points, radius: float | Sequence[float], segments: int = 6) -> np.ndarray: "A closed 2D outline with its corners rounded; one radius, or one a corner."; n = len(points); return np.array(X.round_corners(points, [float(radius)] * n if not hasattr(radius, '__iter__') else list(map(float, radius)), segments))
def rounded_rect(width: float, height: float, radius: float, segments: int = 6) -> np.ndarray: "Outline of a rounded rectangle about the origin."; w, h = width / 2, height / 2; return round_corners([(-w, -h), (w, -h), (w, h), (-w, h)], radius, segments)
def outline(points: Sequence[Sequence[Any]], *, size: Sequence[float] | None = None, segments: int = 8, step: float | None = None) -> np.ndarray:
    """A closed 2D outline from few points, for `plate`, `extrude` and `sweep`. Each point is `(x, y)`, a sharp corner; `(x, y, radius)`, a corner rounded by that
    much, also between curved sides; or `(x, y, '~')`, a point that the line passes in a smooth curve (one in the middle of a side makes it swell).
    `size` = (width, depth) stretches the points so that the finished outline measures exactly that, which rounding slanted corners would else reduce.
    `segments` divides each corner and each curved stretch; `step` puts points no further apart than this along straight sides."""
    P = [(float(q[0]), float(q[1])) for q in points]; K = [q[2] if len(q) > 2 else 0.0 for q in points]; n = len(P)
    if n < 3: raise Error('outline: it needs 3 points or more')
    if any(isinstance(k, str) and k != '~' for k in K): raise Error("outline: the third number of a point is a radius or '~' for a smooth point")
    P = np.array(P); mid = (P.min(0) + P.max(0)) / 2; q = P
    for _ in range(8 if size is not None else 1):
        o = _outline(q, K, max(int(segments), 1))
        if size is None: break
        lo, hi = o.min(0), o.max(0); f = np.asarray(size, 'f8') / (hi - lo)
        if np.abs(f - 1).max() < 1e-9: break
        q = (q - (lo + hi) / 2) * f + mid
    if size is not None: lo, hi = o.min(0), o.max(0); o = (o - (lo + hi) / 2) * (np.asarray(size, 'f8') / (hi - lo)) + mid
    if step: e = np.roll(o, -1, 0) - o; m = np.maximum(np.ceil(np.linalg.norm(e, axis=1) / step - 1e-6), 1).astype(int); o = np.concatenate([a + d * (np.arange(k)[:, None] / k) for a, d, k in zip(o, e, m)])
    return o
def _through(p, closed, seg):
    "Centripetal Catmull-Rom through the points."
    n = len(p); g = np.concatenate([p[-1:], p, p[:2]]) if closed else np.concatenate([2 * p[:1] - p[1:2], p, 2 * p[-1:] - p[-2:-1]]); out = []
    for i in range(n if closed else n - 1):
        a, b, c, d = g[i:i + 4]; k = np.cumsum([0, *[max(np.linalg.norm(y - x), 1e-12) ** .5 for x, y in ((a, b), (b, c), (c, d))]]); t = (k[1] + (k[2] - k[1]) * np.arange(seg) / seg)[:, None]; L = lambda x, y, i, j: (x * (k[j] - t) + y * (t - k[i])) / (k[j] - k[i])
        u, v, w = L(a, b, 0, 1), L(b, c, 1, 2), L(c, d, 2, 3); out.append(L(L(u, v, 0, 2), L(v, w, 1, 3), 1, 2))
    return np.concatenate(out if closed else out + [p[-1:]])
def _outline(P, K, seg):
    n = len(P); C = [i for i in range(n) if not isinstance(K[i], str)]
    if not C: return _through(P, True, seg)
    S = []  # the sides, from corner to corner
    for a, b in zip(C, C[1:] + [C[0] + n]): i = [j % n for j in range(a, b + 1)]; S.append(P[i] if len(i) == 2 else _through(P[i], False, seg))
    turn = ((P[:, 0] * np.roll(P[:, 1], -1) - np.roll(P[:, 0], -1) * P[:, 1]).sum() > 0) * 2 - 1; arcs, cut = [], [[0.0, float(len(x) - 1)] for x in S]
    for i, c in enumerate(C):
        r = float(K[c]); A, B = S[i - 1], S[i]; da, db = A[-1] - A[-2], B[1] - B[0]; side = da[0] * db[1] - da[1] * db[0]
        if r <= 0 or abs(side) < 1e-9 * np.linalg.norm(da) * np.linalg.norm(db): arcs.append(P[c][None]); continue
        h = 1 if side > 0 else -1; hit = _cross(_shift(A, r * h), _shift(B, r * h))
        if hit is None: raise Error(f'outline: a radius of {r:g} does not fit at point {c} {tuple(P[c].tolist())}; its sides are too short')
        z, _, _ = hit; half = len(A) // 2 if len(C) == 1 else 0; ta, fa = _foot(A[half:], z); ta += half; tb, fb = _foot(B[:len(B) - half], z); cut[i - 1][1], cut[i][0] = ta, tb
        x, y = math.atan2(*(fa - z)[::-1]), math.atan2(*(fb - z)[::-1]); w = (y - x) * h % math.tau * h; k = np.linspace(0, 1, seg + 1); rr = np.linalg.norm(fa - z) * (1 - k) + np.linalg.norm(fb - z) * k; arcs.append(z + np.c_[np.cos(x + w * k), np.sin(x + w * k)] * rr[:, None])
    out = []
    for i, x in enumerate(S):
        a, b = cut[i]
        if a > b + 1e-9: raise Error(f'outline: the radii at points {C[i]} and {C[(i + 1) % len(C)]} do not both fit on the side between them')
        l, r = arcs[i], arcs[(i + 1) % len(C)]; gap = lambda k: np.linalg.norm(k[1] - k[0]) * .7 if len(k) > 1 else 0.0  # a hair-thin step beside an arc would look like a sharp corner
        out += [l, x[[j for j in range(1, len(x) - 1) if a + 1e-6 < j < b - 1e-6 and np.linalg.norm(x[j] - l[-1]) > gap(l) and np.linalg.norm(x[j] - r[0]) > gap(r)]]]
    o = np.concatenate(out); return o[np.linalg.norm(o - np.roll(o, 1, 0), axis=1) > np.ptp(o, 0).max() * 1e-7]
def _shift(p, r):
    "An open line moved to its left by r, its ends made longer so that two of them meet."
    e = np.diff(p, axis=0); e /= np.maximum(np.linalg.norm(e, axis=1), 1e-30)[:, None]; n = np.c_[-e[:, 1], e[:, 0]]; m = np.concatenate([n[:1], n[:-1] + n[1:], n[-1:]]); m /= np.maximum((m * np.concatenate([n[:1], n])).sum(1), .2)[:, None]; return p + m * r
def _cross(a, b):
    "Where two lines cross, nearest to the end of the first and the start of the second."
    p, r, q, s = a[:-1, None], np.diff(a, axis=0)[:, None], b[None, :-1], np.diff(b, axis=0)[None]; c = lambda x, y: x[..., 0] * y[..., 1] - x[..., 1] * y[..., 0]; w = c(r, s)
    with np.errstate(all='ignore'): t, u = c(q - p, s) / w, c(q - p, r) / w
    ok = np.isfinite(t) & (t >= -1e-9) & (t <= 1 + 1e-9) & (u >= -1e-9) & (u <= 1 + 1e-9)
    if not ok.any(): return None
    i, j = np.nonzero(ok); k = np.argmin((len(a) - i) + j); i, j = i[k], j[k]; return a[i] + (a[i + 1] - a[i]) * t[i, j], i, j
def _foot(p, z):
    "The nearest point of a line to z: where along it, and the point."
    e = np.diff(p, axis=0); t = np.clip(((z - p[:-1]) * e).sum(1) / np.maximum((e * e).sum(1), 1e-30), 0, 1); f = p[:-1] + e * t[:, None]; i = int(np.argmin(np.linalg.norm(f - z, axis=1))); return i + float(t[i]), f[i]
def circle(radius: float, segments: int = 32) -> np.ndarray: "Outline of a circle, counter-clockwise."; a = np.arange(segments) * (2 * math.pi / segments); return np.stack([np.cos(a), np.sin(a)], 1) * radius


# ---- combining ----
def boolean(a: Mesh, others: Mesh | Sequence[Mesh], op: str = 'DIFFERENCE', *, self_intersect: bool = False, tolerance: float | None = None) -> Mesh:
    """`a` minus / with / within all `others` at once: 'DIFFERENCE', 'UNION' or 'INTERSECT'. The seam is kept in the edge attribute "xen_cut_edge",
    so `bevel(result, 'xen_cut_edge', width)` rounds it. Raises if the result is left open although the inputs were closed."""
    m, r = boolean_report(a, others, op, self_intersect=self_intersect, tolerance=tolerance)
    if r['open_edges'] and not r['open_operands']: raise Error(f"the boolean left {r['open_edges']} open edges; move the operands slightly apart or set tolerance, or use boolean_report to take the result as it is")
    if r['uncertain']: import warnings; warnings.warn('the boolean could not tell inside from outside everywhere; look at the result (boolean_report tells more)', stacklevel=2)
    return m
def boolean_report(a: Mesh, others: Mesh | Sequence[Mesh], op: str = 'DIFFERENCE', *, self_intersect: bool = False, tolerance: float | None = None) -> tuple[Mesh, dict]:
    """As `boolean`, with a report and no error: new_verts, cut_edges, merged_verts, merged_slivers, slivers, backward_tris, open_edges, non_manifold_edges, open_operands, self_crossing, uncertain (inside and outside contradicted each other: look at the result)."""
    o = [others] if isinstance(others, X.MeshData) else list(others); i = np.eye(4).tolist(); return X.boolean(a, [(m, i) for m in o], op, self_intersect, False, False, tolerance)
def cut(a: Mesh, *others: Mesh) -> Mesh: "`a` with the others cut away."; return boolean(a, list(others), 'DIFFERENCE')
def union(a: Mesh, *others: Mesh) -> Mesh: "All of them as one closed skin."; return boolean(a, list(others), 'UNION')
def intersect(a: Mesh, *others: Mesh) -> Mesh: "What they have in common."; return boolean(a, list(others), 'INTERSECT')


# ---- edges ----
def edge_angles(mesh: Mesh) -> np.ndarray:
    """Angle between the faces of each edge in degrees, 0 for flat, positive outward corners, negative inward ones; NaN where an edge does not have two faces."""
    ne = X.mesh_counts(mesh)[1]; o = _off(mesh); ce = np.asarray(X.mesh_array(mesh, 'l.edge_index')); cv = np.asarray(X.mesh_array(mesh, 'l.vertex_index')); f = np.repeat(np.arange(len(o) - 1), np.diff(o)); s = np.argsort(ce, kind='stable'); n = np.bincount(ce, minlength=ne); st = np.concatenate([[0], np.cumsum(n)[:-1]]); two = np.flatnonzero(n == 2); a, b = s[st[two]], s[st[two] + 1]; N = normals(mesh).astype('f8'); P = verts(mesh).astype('f8'); E = edges(mesh)[two]
    d = P[E[:, 1]] - P[E[:, 0]]; d = np.where((cv[a] == E[:, 0])[:, None], d, -d); x = np.cross(N[f[a]], N[f[b]]); out = np.full(ne, np.nan); out[two] = np.degrees(np.arctan2(np.linalg.norm(x, axis=1), (N[f[a]] * N[f[b]]).sum(1))) * np.where((x * d).sum(1) >= 0, 1, -1); return out
def edges_where(mesh: Mesh, *, angle: float | None = None, concave: bool | None = None, inside: Sequence[Sequence[float]] | None = None, direction: Sequence[float] | None = None, test: Callable[[np.ndarray, np.ndarray], np.ndarray] | None = None) -> np.ndarray:
    """Indices of edges that meet all conditions: sharper than `angle` degrees; `concave` inward (True) or outward (False) corners;
    both ends `inside` a (min, max) box; along `direction`; `test(ends_a, ends_b) -> mask`."""
    e = edges(mesh); p = verts(mesh); a, b = p[e[:, 0]], p[e[:, 1]]; k = np.ones(len(e), bool)
    if angle is not None or concave is not None:
        g = edge_angles(mesh)
        with np.errstate(invalid='ignore'): k &= np.abs(g) > (1.0 if angle is None else angle); k &= True if concave is None else (g < 0) == concave
    if inside is not None: lo, hi = np.asarray(inside, 'f8'); k &= ((a >= lo) & (a <= hi) & (b >= lo) & (b <= hi)).all(1)
    if direction is not None: d = (b - a) / np.maximum(np.linalg.norm(b - a, axis=1), 1e-12)[:, None]; q = np.asarray(direction, 'f8'); k &= np.abs(d @ (q / np.linalg.norm(q))) > 0.999
    if test is not None: k &= np.asarray(test(a, b), bool)
    return np.flatnonzero(k)
def edges_named(mesh: Mesh, name: str) -> np.ndarray:
    """Edges marked in a named attribute ("seam" and "sharp" stand for Blender's marks)."""
    n = {'seam': 'uv_seam', 'sharp': 'sharp_edge'}.get(name, name); have = [a for a, _, d in X.mesh_attributes(mesh) if d == 'EDGE']
    if n not in have: raise Error(f"no edge attribute '{name}'; there are: {', '.join(have) or 'none'}")
    return np.flatnonzero(np.asarray(X.mesh_array(mesh, 'a.' + n)))
def name_edges(mesh: Mesh, name: str, which: Edges) -> Mesh: "Marks edges under a name that bevels, booleans and other edits carry along ('seam' and 'sharp' set Blender's marks)."; o = copy(mesh); n = {'seam': 'uv_seam', 'sharp': 'sharp_edge'}.get(name, name); k = np.zeros(X.mesh_counts(o)[1], bool); k[_edges(mesh, which)] = True; n = n if any(a == n for a, _, _ in X.mesh_attributes(o)) else X.mesh_add_attribute(o, n, 'BOOLEAN', 'EDGE', True); X.mesh_assign(o, 'a.' + n, k); return o
def _edges(mesh, w):
    if isinstance(w, str): return edges_named(mesh, w)
    a = np.asarray(w)
    return np.flatnonzero(a) if a.dtype == bool else a.astype(int)
def bevel(mesh: Mesh, which: Edges, width: float, segments: int = 2, *, profile: float = 0.5, offset_type: str = 'OFFSET', clamp: bool | str = 'local', material: int = -1, harden_normals: bool = False, mark_seam: bool = False, miter_outer: str = 'MITER_SHARP', miter_inner: str = 'MITER_SHARP') -> Mesh:
    """Rounds edges. `width` is the distance from the edge on each face; `profile` 0.5 is round, 1 keeps the corner. Where bevels would collide, `clamp` 'local'
    narrows only those beside the short edge, True narrows all of them as Blender does, False lets them cross; a clamped bevel gives a warning."""
    e = _edges(mesh, which)
    if not len(e): raise Error('bevel was given no edges')
    return X.bevel(mesh, e.tolist(), dict(width=float(width), segments=int(segments), profile=float(profile), offset_type=offset_type, use_clamp_overlap=bool(clamp), clamp_local=clamp == 'local', material=material, harden_normals=harden_normals, mark_seam=mark_seam, miter_outer=miter_outer, miter_inner=miter_inner))


# ---- edits ----
def _op(mesh, name, **k): b = X.BMeshCore(mesh); b.op(name, k); return b.finish()[0]
def weld(mesh: Mesh, distance: float = 1e-5) -> Mesh: "Vertices nearer than `distance` made one."; return _op(mesh, 'remove_doubles', dist=float(distance))
def outward(mesh: Mesh) -> Mesh: "All faces of closed pieces facing out."; return _op(mesh, 'recalc_face_normals')
def triangulate(mesh: Mesh) -> Mesh: "Only triangles."; return _op(mesh, 'triangulate')
def quads(mesh: Mesh, angle: float = 40.0) -> Mesh: "Triangles paired into quads where nearly flat."; return _op(mesh, 'join_triangles', angle_face_threshold=math.radians(angle), angle_shape_threshold=math.radians(angle))
def simplify_flat(mesh: Mesh, angle: float = 1.0, delimit: Sequence[str] = ('MATERIAL', 'SEAM', 'UV')) -> Mesh: "Flat regions merged into single faces."; return _op(mesh, 'dissolve_limit', angle_limit=math.radians(angle), delimit=list(delimit))
def fill_holes(mesh: Mesh, sides: int = 0) -> Mesh: "Closes open loops of up to `sides` edges (0: any)."; return _op(mesh, 'holes_fill', edges=list(range(X.mesh_counts(mesh)[1])), sides=sides)
def delete_faces(mesh: Mesh, which: Sequence[int] | np.ndarray) -> Mesh: "Without the given faces (indices or mask)."; a = np.asarray(which); return _op(mesh, 'delete', faces=(np.flatnonzero(a) if a.dtype == bool else a).tolist(), context='FACES')
def bisect(mesh: Mesh, point: Sequence[float], normal: Sequence[float], *, keep: str = 'both') -> Mesh: "Cut by a plane; `keep` 'both', 'front' (the normal's side) or 'back'."; return _op(mesh, 'bisect_plane', plane_co=list(map(float, point)), plane_no=list(map(float, normal)), clear_inner=keep == 'front', clear_outer=keep == 'back')
def convex_hull(mesh: Mesh) -> Mesh: "The smallest convex solid round it."; p = verts(mesh); b = X.BMeshCore(from_arrays(p)); r = b.op('convex_hull', {'verts': list(range(len(p)))}); m, _ = b.finish(); used = np.unique(X.mesh_array(m, 'l.vertex_index')); to = {int(v): i for i, v in enumerate(used)}; return from_arrays(verts(m)[used], [[to[v] for v in f] for f in faces(m)])
def smooth(mesh: Mesh, angle: float | None = 35.0, weighted: bool = True) -> Mesh:
    """Smooth shading, with edges sharper than `angle` degrees kept hard (None: all smooth). `weighted`: large faces set the normals, so flat faces beside
    small bevels stay flat instead of showing streaks; False leaves plain averaged normals. Do this last: later edits do not weigh again."""
    o = copy(mesh); X.mesh_shade(o, True) if angle is None else X.shade_smooth_by_angle(o, math.radians(angle), False)
    if angle is not None and angle < 50 and _marked(o) and any(a == 'sharp_edge' for a, _, _ in X.mesh_attributes(o)):  # the steps of a round edge stay smooth, also where bending made them steeper
        g = np.abs(edge_angles(o)); f = np.asarray(X.mesh_array(o, 'a.' + _STRENGTH)) < 0; k = np.zeros(len(g), bool); k[np.asarray(X.mesh_array(o, 'l.edge_index')).astype(int)[np.repeat(f, np.diff(_off(o)))]] = True
        a = np.array(X.mesh_array(o, 'a.sharp_edge')).astype(bool); a[k & (g < 50)] = False; X.mesh_assign(o, 'a.sharp_edge', a)
    return _weigh(o) if weighted else o
_STRENGTH = '__mod_weightednormals_faceweight'  # Blender's name: faces of 16384 set the normals, those of -16384 (round edges) follow
def _marked(m): return any(a == _STRENGTH for a, _, _ in X.mesh_attributes(m))
def _weigh(m): return modify(m, 'WEIGHTED_NORMAL', keep_sharp=True, use_face_influence=_marked(m))
def flat(mesh: Mesh) -> Mesh: "Flat shading."; o = copy(mesh); X.mesh_shade(o, False); return o
def set_material(mesh: Mesh, slot: int, which: Sequence[int] | np.ndarray | None = None) -> Mesh: "Material slot number of all faces, or of the given ones."; o = copy(mesh); a = np.array(X.mesh_array(o, 'p.material_index')); a[slice(None) if which is None else which] = slot; X.mesh_assign(o, 'p.material_index', a); return o
def modify(mesh: Mesh, kind: str, **props: Any) -> Mesh:
    """One modifier applied, by Blender's type name and property names, e.g. `modify(m, 'SUBSURF', levels=2)` or `modify(m, 'SOLIDIFY', thickness=.01)`.
    A property that refers to an object (such as MIRROR's mirror_object) needs a `xen3d.scene.Scene` instead."""
    from bpy._rna import wrap
    d = X.Doc(); o = d.create('Object', 'Object', '', d.create('Mesh', 'Mesh', '')); X.adopt_mesh(d, o, mesh); m = wrap(d, o).modifiers.new(kind.title(), kind)
    for k, v in props.items(): setattr(m, k, v)
    return X.eval_mesh(d, o)
def subdivide(mesh: Mesh, levels: int = 1, simple: bool = False) -> Mesh: "Catmull-Clark subdivision (or `simple` splitting)."; return modify(mesh, 'SUBSURF', levels=levels, subdivision_type='SIMPLE' if simple else 'CATMULL_CLARK')
def solidify(mesh: Mesh, thickness: float, offset: float = -1.0) -> Mesh: "A wall from a surface; `offset` -1 grows inward, 1 outward."; return modify(mesh, 'SOLIDIFY', thickness=thickness, offset=offset)
def decimate(mesh: Mesh, ratio: float) -> Mesh: "Fewer triangles, to about `ratio` of the count."; return modify(mesh, 'DECIMATE', ratio=ratio)
def nearest(mesh: Mesh, points: Points) -> list[tuple[float, tuple, int]]: "For each point the distance to the surface, the place and the face."; t = X.BVHTree._of(mesh); return [(d, tuple(c), f) for c, _, f, d in (t.find_nearest(p) for p in points)]
def _which(w): a = np.asarray(w); return (np.flatnonzero(a) if a.dtype == bool else a.astype(int)).tolist()
def _made(mesh, name, **k):
    """Runs an edit; gives the mesh and the faces that it made."""
    b = X.BMeshCore(mesh); r = b.op(name, k); m, _ = b.finish(); return m, np.array(r[3], int)
def edge_loop(mesh: Mesh, edge: int) -> np.ndarray:
    """The edges that go on from `edge` across every four-way vertex, as Alt-click selects them in Blender."""
    return _run(mesh, 'loops', edge)
def edge_ring(mesh: Mesh, edge: int) -> np.ndarray:
    """The edges that face `edge` across quads, one after the other: where a loop cut runs."""
    return _run(mesh, 'rings', edge)
def _run(mesh, what, edge):
    m = copy(mesh); n = X.mesh_counts(m); [X.mesh_assign(m, k, np.zeros(c, bool)) for k, c in zip(('v.select', 'e.select', 'p.select'), n)]; a = np.zeros(n[1], bool); a[int(edge)] = True; X.mesh_assign(m, 'e.select', a); X.mesh_select(m, what, (False, True, False), {}); return np.flatnonzero(X.mesh_array(m, 'e.select'))
def loop_cut(mesh: Mesh, edge: int, cuts: int = 1) -> Mesh:
    """New edge loops across the ring of `edge`, evenly spaced."""
    return _op(mesh, 'subdivide_edgering', edges=edge_ring(mesh, edge).tolist(), cuts=int(cuts), interp_mode='LINEAR')
def slide(mesh: Mesh, which: Edges, amount: float) -> Mesh:
    """Slides edge loops over the faces beside them by a share of the way, -1 to 1."""
    return _op(mesh, 'edge_slide', edges=_edges(mesh, which).tolist(), value=float(amount))
def extrude_faces(mesh: Mesh, which: Sequence[int] | np.ndarray, distance: float, *, individual: bool = False) -> Mesh:
    """Faces pulled out along their normals with walls round them; `individual` moves each face by itself. Negative goes inwards."""
    if individual: m, f = _made(mesh, 'extrude_discrete_faces', faces=_which(which))
    else: m, f = _made(mesh, 'extrude_region', verts=[], edges=[], faces=_which(which))
    n = X.mesh_array(m, 'p.loop_total').astype(int); on = np.zeros(len(n), bool); on[f] = True; lv = X.mesh_array(m, 'l.vertex_index')[np.repeat(on, n)]; face = np.repeat(np.arange(len(n)), n)[np.repeat(on, n)]; N = normals(m)[face]; p = np.array(X.mesh_array(m, 'v.co')).reshape(-1, 3); d = np.stack([np.bincount(lv, N[:, i], len(p)) for i in range(3)], 1); l = np.maximum(np.linalg.norm(d, axis=1, keepdims=True), 1e-30); d /= l
    far = np.bincount(lv, 1 / np.maximum((d[lv] * N).sum(1), .2), len(p)) / np.maximum(np.bincount(lv, minlength=len(p)), 1); p += (d * far[:, None] * distance).astype('f4'); X.mesh_assign(m, 'v.co', p.ravel()); return m
def inset(mesh: Mesh, which: Sequence[int] | np.ndarray, thickness: float, depth: float = 0.0, *, individual: bool = False) -> Mesh:
    """A border of even width inside the faces, as one region or each by itself; `depth` pushes the inner part along the normal."""
    return _op(mesh, 'inset_individual' if individual else 'inset_region', faces=_which(which), thickness=float(thickness), depth=float(depth), use_even_offset=True, use_interpolate=True, **({} if individual else {'use_boundary': True}))
def dissolve_edges(mesh: Mesh, which: Edges) -> Mesh: "Faces beside the edges joined, and vertices left on a straight run removed."; return _op(mesh, 'dissolve_edges', edges=_edges(mesh, which).tolist(), use_verts=True)
def split_edges(mesh: Mesh, which: Edges) -> Mesh: "The surface cut open along the edges."; return _op(mesh, 'split_edges', edges=_edges(mesh, which).tolist())
def bridge(mesh: Mesh, which: Edges) -> Mesh: "Faces between open edge loops."; return _op(mesh, 'bridge_loops', edges=_edges(mesh, which).tolist())
def grid_fill(mesh: Mesh, which: Edges) -> Mesh: "A closed loop of edges, or two facing lines of them, filled with a grid of quads."; return _op(mesh, 'grid_fill_span', edges=_edges(mesh, which).tolist())
def symmetrize(mesh: Mesh, direction: str = '-X', distance: float = 1e-5) -> Mesh: "The half on one side ('-X': the negative one) mirrored over the other."; return _op(mesh, 'symmetrize', direction=direction, dist=float(distance))
def to_json(mesh: Mesh) -> str: "Vertices, faces and UVs as JSON."; return json.dumps({'verts': verts(mesh).tolist(), 'faces': faces(mesh), **({'uvs': uvs(mesh).tolist()} if X.mesh_uvs(mesh)[0] else {})})


# ---- plates and bars ----
def _corners4(p):
    "Four outline points that the grid of a face gets its corners at, in order: those that stand out most at the corners of the tightest box."
    best = None
    for t in np.radians(np.arange(0, 90, 3)):
        r = np.array([[math.cos(t), math.sin(t)], [-math.sin(t), math.cos(t)]]); q = p @ r.T; s = np.ptp(q, 0); a = s[0] * s[1]
        if best is None or a < best[0] * .999: best = (a, q, s)
    _, q, s = best; q = (q - (q.max(0) + q.min(0)) / 2) / s; k = [int(np.argmax(q @ d)) for d in np.array([(-1, -1), (1, -1), (1, 1), (-1, 1)])]
    n = len(p); o = sorted(set(k)); return (o if len(o) == 4 else [i * n // 4 for i in range(4)]), np.sort(best[2])
def _nodes(p, cell):
    "The outline as a list of (points, where the inside sees them, radius): single points, and tight round corners as one with their centre."
    n = len(p); e = np.roll(p, -1, 0) - p; l = np.linalg.norm(e, axis=1); e = e / l[:, None]; b = np.roll(e, 1, 0); turn = np.degrees(np.arctan2(b[:, 0] * e[:, 1] - b[:, 1] * e[:, 0], (b * e).sum(1))); arc = (l < cell * .6) & (turn > 2.5) & (np.roll(turn, -1) > 2.5); out = []
    if arc.all() or not arc.any(): return [(p[i:i + 1], p[i], 0.0, 0.0) for i in range(n)]
    s = int(np.flatnonzero(~arc)[0]) + 1; i = 0
    while i < n:
        a = (s + i) % n; k = 0
        while k < n - 1 and arc[(a + k) % n]: k += 1
        if k >= 2 and i + k < n + 1:
            z = (a + k) % n; d, f = b[a], e[z]; x = d[0] * f[1] - d[1] * f[0]
            if x > .5 or (x > .2 and d @ f < 0):  # the normals of its two ends meet in the centre
                A, B = p[a], p[z]; u = (A - B) @ f / x; v = (A - B) @ d / x; c = A + np.array([-d[1], d[0]]) * -u
                if u < 0 and v < 0 and abs(u - v) < .25 * max(-u, -v) and -u < cell * 1.6:
                    w = -u
                    if -u < cell * .25: g, q = np.array([-d[1], d[0]]), np.array([-f[1], f[0]]); c = c + (g + q) / (1 + g @ q) * (cell * .25 + u); w = -u; u = -cell * .25  # further in, or the strip along the sides would be hair-thin
                    out.append((p[[(a + t) % n for t in range(k + 1)]], c, -u, w)); i += k + 1; continue
        out.append((p[a:a + 1], p[a], 0.0, 0.0)); i += 1
    return out
def _grid(edge, rows, cols):
    """Points of a grid of rows x cols cells inside a loop that starts at its first corner: each in the middle of its neighbours or
    blended from the four sides (Coons), whichever has the better worst corner; where the outline is hollow and both fold, by Winslow's equations, which do not."""
    g = np.zeros((rows + 1, cols + 1, 2)); g[0], g[1:, -1], g[-1, :-1], g[1:-1, 0] = edge[:cols + 1], edge[cols + 1:cols + rows + 1], edge[cols + rows + 1:2 * cols + rows + 1][::-1], edge[2 * cols + rows + 1:][::-1]
    if rows < 2 or cols < 2: return g
    b = np.zeros((rows - 1, cols - 1, 2)); b[0] += g[0, 1:-1]; b[-1] += g[-1, 1:-1]; b[:, 0] += g[1:-1, 0]; b[:, -1] += g[1:-1, -1]
    s = lambda n: (np.sin(np.pi * np.outer(np.arange(1, n), np.arange(1, n)) / n) * math.sqrt(2 / n), 2 - 2 * np.cos(np.pi * np.arange(1, n) / n))
    (u, x), (v, y) = s(rows), s(cols); g[1:-1, 1:-1] = np.einsum('ai,bj,ijk->abk', u, v, np.einsum('ai,bj,abk->ijk', u, v, b) / (x[:, None] + y[None])[..., None])
    i, j = np.arange(1, rows)[:, None, None] / rows, np.arange(1, cols)[None, :, None] / cols; h = g.copy()
    h[1:-1, 1:-1] = (1 - i) * g[:1, 1:-1] + i * g[-1:, 1:-1] + (1 - j) * g[1:-1, :1] + j * g[1:-1, -1:] - ((1 - i) * (1 - j) * g[0, 0] + (1 - i) * j * g[0, -1] + i * (1 - j) * g[-1, 0] + i * j * g[-1, -1])
    if _worst(h) > _worst(g): g = h
    if _folds(g):
        for _ in range(1500):
            e, w, n, z = g[1:-1, 2:], g[1:-1, :-2], g[2:, 1:-1], g[:-2, 1:-1]; du, dv = (e - w) / 2, (n - z) / 2; a, c, m = (dv * dv).sum(-1, keepdims=True), (du * du).sum(-1, keepdims=True), (du * dv).sum(-1, keepdims=True)
            new = (a * (e + w) + c * (n + z) - m * (g[2:, 2:] - g[2:, :-2] - g[:-2, 2:] + g[:-2, :-2]) / 2) / np.maximum(2 * (a + c), 1e-30); d = np.abs(new - g[1:-1, 1:-1]).max(); g[1:-1, 1:-1] = new
            if d < 1e-7 * np.ptp(edge): break
    return g
def _simple(p):
    "Whether a loop does not cross itself and runs counter-clockwise."
    q = np.roll(p, -1, 0); x = lambda a, b, c: (b[..., 0] - a[..., 0]) * (c[..., 1] - a[..., 1]) - (b[..., 1] - a[..., 1]) * (c[..., 0] - a[..., 0]); a, b, c, d = p[:, None], q[:, None], p[None], q[None]; n = len(p); i = np.arange(n); off = (i[:, None] - i[None]) % n
    return bool((p[:, 0] * q[:, 1] - q[:, 0] * p[:, 1]).sum() > 0 and not ((x(a, b, c) * x(a, b, d) < 0) & (x(c, d, a) * x(c, d, b) < 0) & (off > 1) & (off < n - 1)).any())
def _worst(g):
    "The sine of the sharpest or bluntest corner of any cell but the four at the ends; below 0 where it folds."
    q = np.stack([g[:-1, :-1], g[:-1, 1:], g[1:, 1:], g[1:, :-1]]); a, b = np.roll(q, -1, 0) - q, np.roll(q, 1, 0) - q; t = (a[..., 0] * b[..., 1] - a[..., 1] * b[..., 0]) / np.maximum(np.linalg.norm(a, axis=-1) * np.linalg.norm(b, axis=-1), 1e-30); t[:, 0, 0] = t[:, 0, -1] = t[:, -1, 0] = t[:, -1, -1] = 1; return float(t.min())
def _needles(g):
    "Whether a cell has a side that is hair-thin against its longest."
    q = np.stack([g[:-1, :-1], g[:-1, 1:], g[1:, 1:], g[1:, :-1]]); l = np.linalg.norm(np.roll(q, -1, 0) - q, axis=-1); return bool((l.min(0) < l.max(0) * .03).any())
def _folds(g):
    a, b, c, d = g[:-1, :-1], g[:-1, 1:], g[1:, 1:], g[1:, :-1]; x = lambda p, q, r: (q[..., 0] - p[..., 0]) * (r[..., 1] - p[..., 1]) - (q[..., 1] - p[..., 1]) * (r[..., 0] - p[..., 0]); t = np.stack([x(a, b, c), x(b, c, d), x(c, d, a), x(d, a, b)]); t[:, 0, 0] = t[:, 0, -1] = t[:, -1, 0] = t[:, -1, -1] = 1; return bool((t <= 0).any())
def plate(outline: Points, thickness: float, top_radius: float = 0.0, bottom_radius: float | None = None, *, segments: int = 4, grid: int = 12) -> Mesh:
    """A plate with rounded edges: a seat, a table top, a rail, a phone. `outline` is a closed (n, 2) line of any shape, in either direction; round its
    corners first with `round_corners`, which takes a radius a corner. It lies on z = 0 and is `thickness` high. `top_radius` and `bottom_radius` (the same
    unless given) round the two edges in `segments` steps. Both faces are even quads, about `grid` along the longer side, so that `deform` can bend the
    plate afterwards. Closed, facing out, shaded smooth over the round edge and flat on the faces."""
    p = np.asarray(outline, 'f8').reshape(-1, 2); bottom_radius = top_radius if bottom_radius is None else bottom_radius
    if not np.isfinite(p).all(): raise Error('plate: the outline has a point that is not finite')
    p = p[np.linalg.norm(p - np.roll(p, 1, 0), axis=1) > np.ptp(p, 0).max() * 1e-7]
    if len(p) < 3: raise Error('plate: the outline needs 3 points or more')
    area = (p[:, 0] * np.roll(p[:, 1], -1) - np.roll(p[:, 0], -1) * p[:, 1]).sum() / 2
    if area == 0: raise Error('plate: the outline has no area')
    if area < 0: p = p[::-1]
    if not _simple(p): raise Error('plate: the outline crosses itself')
    if thickness <= 0 or min(top_radius, bottom_radius) < 0 or top_radius + bottom_radius > thickness * (1 + 1e-6): raise Error(f'plate: the radii {top_radius} and {bottom_radius} do not fit a thickness of {thickness}')
    # The outline as nodes, one a point or one a tight round corner, whose centre stands for it: a corner of many points would make as many hair-thin rows.
    box = _corners4(p)[1]; cell = box[1] / max(int(grid), 1); cell = min(cell, max(box[0], box[1] / 60)); nodes = _nodes(p, cell); tight = any(len(x) > 1 for x, *_ in nodes)
    while len(nodes) < 4:  # a triangle of round corners: the grid needs a fourth
        i = int(np.argmax([np.linalg.norm(b[0][0] - a[0][-1]) for a, b in zip(nodes, nodes[1:] + nodes[:1])])); c = (nodes[i][0][-1] + nodes[(i + 1) % len(nodes)][0][0]) / 2; nodes.insert(i + 1, (c[None], c, 0.0, 0.0))
    core = np.array([x[1] for x in nodes]); k = _corners4(core)[0]; nodes = nodes[k[0]:] + nodes[:k[0]]; k = [i - k[0] for i in k] + [len(nodes)]; nodes.append(nodes[0]); side = []
    gap = np.array([np.linalg.norm(b[0][0] - a[0][-1]) for a, b in zip(nodes, nodes[1:])])
    for a, b in zip(k, k[1:]): side.append(np.maximum(np.round(gap[a:b] / cell), 1).astype(int))
    for a, b in ((0, 2), (1, 3)):
        while side[a].sum() != side[b].sum(): t = a if side[a].sum() < side[b].sum() else b; g = gap[k[t]:k[t + 1]]; side[t][np.argmax(g / side[t])] += 1
    cols, rows = int(side[0].sum()), int(side[1].sum()); parts = np.concatenate(side); loop, group = [], []
    for (x, *_), (y, *_), n in zip(nodes, nodes[1:], parts):
        loop += list(x); group += [(group[-1] + 1 if group else 0)] * len(x)
        for t in range(1, n): loop.append(x[-1] + (y[0] - x[-1]) * t / n); group.append(group[-1] + 1)
    loop, group = np.array(loop), np.array(group); size = len(loop)
    # Inwards along the mitre of the two edges at each point.
    e = np.roll(loop, -1, 0) - loop; l = np.linalg.norm(e, axis=1); e /= l[:, None]; nn = np.c_[-e[:, 1], e[:, 0]]; m = nn + np.roll(nn, 1, 0); m /= np.maximum((m * nn).sum(1), .05)[:, None]; most = -(((np.roll(m, -1, 0) - m) * e).sum(1)) / l; most = 1 / most.max() if most.max() > 0 else np.inf
    if max(top_radius, bottom_radius) <= most * 1.05: top_radius, bottom_radius = min(top_radius, most * .97), min(bottom_radius, most * .97)  # as round as the corner: a ball there
    else: raise Error(f'plate: an edge radius of {max(top_radius, bottom_radius):g} is too large for this outline: its tightest corner allows {most * .95:.4g}. Round the corners more (round_corners) or take a smaller radius')
    turn = np.linspace(0, np.pi / 2, max(int(segments), 1) + 1); rise = lambda r: [(r * (1 - math.sin(t)), r * (1 - math.cos(t))) for t in turn] if r > 0 else [(0.0, 0.0)]
    rim = [(i, h) for i, h in rise(bottom_radius)] + [(i, thickness - h) for i, h in rise(top_radius)[::-1]]
    if bottom_radius + top_radius >= thickness * (1 - 1e-6) and top_radius > 0 and bottom_radius > 0: rim.pop(len(turn))
    first = np.r_[0, np.flatnonzero(np.diff(group)) + 1]; last = np.r_[first[1:], size] - 1
    if tight:  # the border strip's inner side: the corners' centres, and between them points as far in
        mids = {}; at = 0
        for (x, c, r, w), n in zip(nodes, parts): mids.update({int(group[at]): (c, r, w)} if len(x) > 1 else {}); at += len(x) + n - 1
        g = np.array(sorted(mids)); along = np.r_[0, np.cumsum(np.linalg.norm(np.diff(loop[first], axis=0), axis=1))]; total = along[-1] + np.linalg.norm(loop[first[-1]] - loop[0]); depth = np.interp(along, along[g], [mids[i][1] for i in g], period=total); inner = loop[first] + m[first] * depth[:, None]
        for i, (c, *_) in mids.items(): inner[i] = c
        n = len(first)
        for a, b in zip(g, np.r_[g[1:], g[0] + n]):  # between two corners' centres: no point behind them, and spaced much as on the outline
            k = np.arange(a, b + 1) % n; q = loop[np.r_[last[a], first[k[1:]]]]; u = np.r_[0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]; U = u[-1]; h = lambda p, q, c: float((c - p) @ (q - p) / max(np.linalg.norm(q - p), 1e-30))
            x, y = h(q[0], q[1], inner[k[0]]), U - h(q[-1], q[-2], inner[k[-1]])
            if y <= x: x, y = 0.0, U
            own = (u > x) & (u < y); own[[0, -1]] = False; Q = np.concatenate([inner[k[:1]], inner[k[own]], inner[k[-1:]]]); w = np.r_[0, np.cumsum(np.linalg.norm(np.diff(Q, axis=0), axis=1))]; z = np.interp(np.clip(u, x, y), np.r_[x, u[own], y], w) * .7 + u / U * w[-1] * .3
            inner[k[1:-1]] = np.c_[np.interp(z, w, Q[:, 0]), np.interp(z, w, Q[:, 1])][1:-1]
        # A corner that the round edge leaves next to nothing of closes to one point where it meets the face; without others the strip is not needed.
        shut = [{i for i, (_, _, w) in mids.items() if inset > 0 and w - inset < cell * .25} for inset in (rim[0][0], rim[-1][0])]; strip = any(len(k) < len(mids) for k in shut); full = strip and not _simple(inner); strip = strip and not full  # in a narrow place the strips meet: then without them
    else: shut, strip, full = [set(), set()], False, False
    def border(up):  # where the round edge ends: its points, and which of them each outline point has
        q = loop + m * rim[-up][0]; keep = np.ones(size, bool); at = np.arange(size)
        for i in shut[up]: a, b = first[i], last[i]; q[a] = q[(a + b) // 2] if (b - a) % 2 == 0 else (q[(a + b) // 2] + q[(a + b) // 2 + 1]) / 2; keep[a + 1:b + 1] = False; at[a:b + 1] = a
        return q[keep], (np.cumsum(keep) - 1)[at]
    edges_ = [border(0), border(1)]
    if not all(_simple(q) for q, _ in edges_): raise Error(f'plate: an edge radius of {max(top_radius, bottom_radius):g} is too large for this outline: its sides meet in a narrow place')
    idx = np.arange((rows + 1) * (cols + 1)).reshape(rows + 1, cols + 1); around = np.r_[idx[0], idx[1:, -1], idx[-1, -2::-1], idx[-2:0:-1, 0]]; V, F, ends, at = [], [], [], 0
    for up, (inset, z) in enumerate((rim[0], rim[-1])):
        edge = inner if strip else edges_[up][0]; g = None if full else _grid(edge, rows, cols)
        if full or _worst(g) < .1 or _needles(g):  # one grid does not suit a triangle, a star or a heart
            q, faces_ = _lattice(edge, cell); V.append(np.c_[q, np.full(len(q), z)]); F += [[x + at for x in (w if up else w[::-1])] for w in faces_]; ends.append(np.arange(len(edge)) + at); at += len(q); continue
        V.append(np.c_[g.reshape(-1, 2), np.full(idx.size, z)]); c = np.stack([idx[:-1, :-1], idx[:-1, 1:], idx[1:, 1:], idx[1:, :-1]], -1); sharp = {(0, 0): 0, (0, cols - 1): 1, (rows - 1, cols - 1): 2, (rows - 1, 0): 3}
        for (i, j) in np.ndindex(rows, cols):
            f = c[i, j].tolist(); t = sharp.get((i, j)); f = f if t is None else f[t:] + f[:t]; tri = t is not None and _blunt(V[-1][f, :2]); f = [x + at for x in f]
            for w in ([f[:3], [f[0], f[2], f[3]]] if tri else [f]): F.append(w if up else w[::-1])
        ends.append(around + at); at += idx.size
    j = np.roll(np.arange(size), -1); ends = [np.asarray(e)[group if strip else edges_[up][1]] for up, e in enumerate(ends)]
    def band(a, b): return [[int(x) for k, x in enumerate(f) if x != f[k - 1]] for f in np.c_[a, a[j], b[j], b].tolist()]
    if strip:
        for up in (0, 1):
            q, to = edges_[up]; r = to + at; V.append(np.c_[q, np.full(len(q), rim[-up][1])]); at += len(q); w = [f for f in band(r, ends[up]) if len(f) > 2]; F += w if up else [f[::-1] for f in w]; ends[up] = r
    flat = len(F); rings = [ends[0]]
    for inset, z in rim[1:-1]: V.append(np.c_[loop + m * inset, np.full(size, z)]); rings.append(np.arange(size) + at); at += size
    rings.append(ends[1])
    level = [z for _, z in rim]; mark = [16384] * flat
    for a, b, lo, hi in zip(rings, rings[1:], level, level[1:]): w = [f for f in band(a, b) if len(f) > 2]; F += w; mark += [0 if lo >= bottom_radius - 1e-9 and hi <= thickness - top_radius + 1e-9 else -16384] * len(w)
    out = from_arrays(np.concatenate(V), F)
    if int(segments) > 1 and max(top_radius, bottom_radius) > 0: X.mesh_add_attribute(out, _STRENGTH, 'INT', 'FACE', True); X.mesh_assign(out, 'a.' + _STRENGTH, np.array(mark))
    if np.asarray(X.mesh_array(out, 'p.area')).min() < cell * cell * 1e-8: out = _op(out, 'dissolve_degenerate', dist=cell * 1e-4, edges=list(range(X.mesh_counts(out)[1])))
    return smooth(out, 35)
def _lattice(edge, cell):
    """Points and faces that fill a loop: a square lattice inside, and along the edge a Delaunay triangulation (Lawson's flips) paired into quads where they are good."""
    n = len(edge); lo, hi = edge.min(0), edge.max(0); k = np.maximum(np.floor((hi - lo) / cell), 0).astype(int); x, y = ((lo[i] + hi[i]) / 2 + (np.arange(k[i] + 1) - k[i] / 2) * cell for i in (0, 1)); q = np.stack(np.meshgrid(x, y), -1).reshape(-1, 2)
    a, e = edge, np.roll(edge, -1, 0) - edge; t = np.clip(((q[:, None] - a) * e).sum(-1) / (e * e).sum(-1), 0, 1); near = np.linalg.norm(q[:, None] - a - e * t[..., None], axis=-1).min(1)
    with np.errstate(all='ignore'): cross = ((a[:, 1] > q[:, None, 1]) != (np.roll(a, -1, 0)[:, 1] > q[:, None, 1])) & (q[:, None, 0] < e[:, 0] * (q[:, None, 1] - a[:, 1]) / e[:, 1] + a[:, 0])
    q = q[(cross.sum(1) % 2 == 1) & (near > cell * .45)]; P = np.concatenate([edge, q]).tolist(); tris = faces(triangulate(from_arrays(np.c_[edge, np.zeros(n)], [list(range(n))])))
    area = lambda a, b, c: (P[b][0] - P[a][0]) * (P[c][1] - P[a][1]) - (P[b][1] - P[a][1]) * (P[c][0] - P[a][0]); fixed = {(i, (i + 1) % n) for i in range(n)}; tiny = 1e-7 * cell * cell; live = {}  # every directed edge -> the corner opposite
    def add(a, b, c): live[a, b] = c; live[b, c] = a; live[c, a] = b
    def drop(a, b, c): del live[a, b], live[b, c], live[c, a]
    def legal(stack):
        while stack:
            a, b = stack.pop()
            if (a, b) in fixed or (b, a) in fixed or (a, b) not in live or (b, a) not in live: continue
            c, d = live[a, b], live[b, a]; (ax, ay), (bx, by), (cx, cy) = ((P[i][0] - P[d][0], P[i][1] - P[d][1]) for i in (a, b, c))
            flat = area(a, b, c) <= tiny or area(b, a, d) <= tiny  # three points of a straight side: turn its long edge, whatever the circles say
            if not flat and (ax * ax + ay * ay) * (bx * cy - cx * by) - (bx * bx + by * by) * (ax * cy - cx * ay) + (cx * cx + cy * cy) * (ax * by - bx * ay) <= 1e-9 * cell ** 4 or area(a, d, c) <= tiny or area(d, b, c) <= tiny: continue
            drop(a, b, c); drop(b, a, d); add(a, d, c); add(d, b, c); stack += [(a, d), (d, b), (b, c), (c, a)]
    for f in tris: add(*f)
    legal(list(live)); at = None
    for p in range(n, len(P)):
        a, b = at if at in live else next(iter(live)); seen = 0  # walk to the triangle that holds it, look everywhere if that gets lost at the outline
        while True:
            c = live[a, b]; out = next(((u, v) for u, v in ((a, b), (b, c), (c, a)) if area(u, v, p) < 0), None); seen += 1
            if out is None: break
            if out[::-1] not in live or seen > 200: a, b = next(((u, v) for (u, v), w in live.items() if area(u, v, p) >= 0 and area(v, w, p) >= 0 and area(w, u, p) >= 0), (a, b)); c = live[a, b]; break
            a, b = out[::-1]
        flat = next(((u, v, w) for u, v, w in ((a, b, c), (b, c, a), (c, a, b)) if abs(area(u, v, p)) < 1e-9 * cell * cell and (v, u) in live), None)
        if flat: u, v, w = flat; d = live[v, u]; drop(u, v, w); drop(v, u, d); add(v, w, p); add(w, u, p); add(u, d, p); add(d, v, p); legal([(v, w), (w, u), (u, d), (d, v)]); at = (v, w)
        else: drop(a, b, c); add(a, b, p); add(b, c, p); add(c, a, p); legal([(a, b), (b, c), (c, a)]); at = next((e for e in ((a, b), (b, c), (c, a)) if e in live), None)
    def off(l):  # how far the corners of a quad are from square, as a cosine
        w = 0.0
        for i in range(4):
            p, o, r = P[l[i - 1]], P[l[i]], P[l[(i + 1) % 4]]; ux, uy, vx, vy = p[0] - o[0], p[1] - o[1], r[0] - o[0], r[1] - o[1]
            if vx * uy - vy * ux <= 0: return 9.0
            w = max(w, abs(ux * vx + uy * vy) / math.hypot(ux, uy) / math.hypot(vx, vy))
        return w
    pairs = sorted((off((a, live[b, a], b, c)), a, b) for (a, b), c in live.items() if a < b and (b, a) in live); used, out = set(), []
    key = lambda *t: min(t[i:] + t[:i] for i in range(3))
    for w, a, b in pairs:
        if w > .75: break
        t, u = key(a, b, live[a, b]), key(b, a, live[b, a])
        if t not in used and u not in used: used |= {t, u}; out.append([a, live[b, a], b, live[a, b]])
    return np.array(P), out + [list(t) for t in {key(a, b, c) for (a, b), c in live.items()} - used]
def _blunt(q): a, b = q[3] - q[0], q[1] - q[0]; return float(a @ b) < -.7 * float(np.linalg.norm(a) * np.linalg.norm(b))
def bar(start: Sequence[float], end: Sequence[float], radius: float | Sequence[float] | Callable[[float], float], *, segments: int = 24, rings: int | None = None, rounding: float = 0.0, start_plane: Sequence[float] | None = None, end_plane: Sequence[float] | None = None, start_in: Mesh | None = None, end_in: Mesh | None = None, depth: float | None = None) -> Mesh:
    """A round bar between two points: a leg, a rung, a spindle, a handle. `radius` is one number, several spread evenly from start to end (a taper is
    `(.012, .018)`), or a function of 0..1; a smooth curve runs through three or more. `rounding` rounds the rims of both ends by that radius.
    `start_plane` and `end_plane` cut an end along a plane with this normal instead of square: `start_plane=(0, 0, 1)` lets a splayed leg stand flat on the floor.
    `start_in` and `end_in` name the mesh that an end goes into: the points then give the direction only, and the end stops inside that mesh, `depth` below its
    surface (or half-way through it), with its whole rim covered. An error says so if it would miss, or come out on the other side."""
    a, b = np.asarray(start, 'f8'), np.asarray(end, 'f8'); d = b - a; length = float(np.linalg.norm(d))
    if not length > 0 or not math.isfinite(length): raise Error(f'bar: it needs two different points; got {tuple(a.tolist())} and {tuple(b.tolist())}')
    d /= length
    if start_in is not None or end_in is not None:
        rad = [float(radius(t)) for t in (0.0, 1.0)] if callable(radius) else [float(np.atleast_1d(radius)[i]) for i in (0, -1)]; c = (a + b) / 2
        if end_in is not None: b = c + d * _socket(end_in, c, d, rad[1], depth, 'end')
        if start_in is not None: a = c - d * _socket(start_in, c, -d, rad[0], depth, 'start')
        length = float((b - a) @ d)
    if callable(radius): n = 12 if rings is None else rings; t = np.linspace(0, 1, max(n, 1) + 1); r = np.array([float(radius(float(x))) for x in t])
    else:
        k = np.atleast_1d(np.asarray(radius, 'f8')); k = np.repeat(k, 2) if len(k) == 1 else k; at = np.linspace(0, 1, len(k)); n = (1 if len(k) == 2 else 4 * (len(k) - 1)) if rings is None else rings; t = np.linspace(0, 1, max(n, 1) + 1); r = np.interp(t, at, k) if len(k) == 2 else _curve(at, k, t)
    if not np.isfinite(r).all() or r.min() <= 0: raise Error('bar: every radius must be a number above 0')
    if rounding < 0 or rounding > min(r[0], r[-1]) * .999 or 2 * rounding >= length: raise Error(f'bar: a rounding of {rounding} does not fit ends of radius {r[0]:g} and {r[-1]:g} and a length of {length:g}')
    s, w = t * length, r
    if rounding > 0:
        q = np.linspace(0, np.pi / 2, 5); R = lambda x: float(np.interp(x, s, r)); keep = (s > rounding * 1.5) & (s < length - rounding * 1.5); r0, r1 = R(rounding), R(length - rounding)
        s = np.r_[rounding * (1 - np.cos(q)), s[keep], length - rounding * (1 - np.cos(q[::-1]))]; w = np.r_[r0 - rounding + rounding * np.sin(q), r[keep], r1 - rounding + rounding * np.sin(q[::-1])]
    u = np.cross(d, (0, 1, 0) if abs(d[1]) < .9 else (1, 0, 0)); u /= np.linalg.norm(u); v = np.cross(d, u); c = np.arange(segments) * 2 * np.pi / segments; c = np.outer(np.cos(c), u) + np.outer(np.sin(c), v); out = []
    cut = [None if x is None else np.asarray(x, 'f8') / np.linalg.norm(x) for x in (start_plane, end_plane)]
    for x in cut:
        if x is not None and abs(x @ d) < .2: raise Error('bar: an end plane is nearly along the bar')
    for x, y in zip(s, w):
        o = c * y
        for x0, k in ((x, cut[0]), (length - x, cut[1])):
            if k is not None: o = o - np.outer(o @ k / (k @ d), d) * max(1 - max(x0 - rounding, 0) / min(4 * float(r.max()), length / 2), 0)
        out.append(a + d * x + o)
    n = len(out); i = np.arange(segments); j = (i + 1) % segments; F = [f for k in range(n - 1) for f in np.c_[k * segments + i, k * segments + j, (k + 1) * segments + j, (k + 1) * segments + i].tolist()]
    return smooth(from_arrays(np.concatenate(out), F + [i[::-1].tolist(), (i + (n - 1) * segments).tolist()]), 35)
def _socket(mesh, origin, d, radius, depth, which):
    "How far from `origin` along `d` a bar's end lies when it stops inside `mesh`, with its whole rim covered."
    t = X.BVHTree._of(mesh); u = np.cross(d, (0, 1, 0) if abs(d[1]) < .9 else (1, 0, 0)); u /= np.linalg.norm(u); v = np.cross(d, u); into, out = [], []
    for x, y in [(0, 0)] + [(math.cos(k * math.pi / 4), math.sin(k * math.pi / 4)) for k in range(8)]:
        o = origin + (u * x + v * y) * radius; h = t.ray_cast(o, d)
        if h[0] is None: continue
        e = 1e-6 + h[3] * 1e-6; k = t.ray_cast(np.asarray(h[0]) + d * e, d)
        if k[0] is not None: into.append(h[3]); out.append(h[3] + e + k[3])
    if len(into) < 9:
        n = t.find_nearest(origin + d * max((np.asarray(_mid(mesh)) - origin) @ d, 0)); raise Error(f"bar: its {which} {'only grazes' if into else 'misses'} the mesh it should go into" + ('' if n[0] is None else f'; the nearest point of that mesh to its axis is {tuple(round(float(q), 4) for q in n[0])}, aim there'))
    lo, hi = max(into), min(out)
    if hi <= lo: raise Error(f'bar: the mesh at its {which} is too thin or too slanted there to cover a rim of radius {radius:g}')
    if depth is None: return lo + min((hi - lo) / 2, 4 * radius)
    if depth <= 0 or lo + depth > hi: raise Error(f'bar: a depth of {depth:g} would let its {which} come out again; there is room for {hi - lo:.4g}')
    return lo + depth
def _mid(mesh): p = verts(mesh); return (p.min(0) + p.max(0)) / 2
def along(a: Sequence[float], b: Sequence[float], t: float | None = None, *, x: float | None = None, y: float | None = None, z: float | None = None) -> np.ndarray:
    """The point on the line from `a` to `b` at fraction `t`, or where it reaches a given x, y or z: `along(foot, top, z=.18)` is the leg's axis at that height."""
    a, b = np.asarray(a, 'f8'), np.asarray(b, 'f8'); given = [(i, v) for i, v in enumerate((x, y, z)) if v is not None]
    if (t is not None) + len(given) != 1: raise Error('along: give one of t, x, y or z')
    if t is None:
        i, v = given[0]
        if abs(b[i] - a[i]) < 1e-12: raise Error(f"along: the line never changes its {'xyz'[i]}")
        t = (v - a[i]) / (b[i] - a[i])
    return a + (b - a) * t
def _curve(x, y, t):
    "A smooth line through points that does not swing beyond them (Fritsch and Carlson 1980)."
    h = np.diff(x); s = np.diff(y) / h; g = np.r_[s[0], np.where(s[:-1] * s[1:] > 0, 2 * s[:-1] * s[1:] / np.where(s[:-1] + s[1:] == 0, 1, s[:-1] + s[1:]), 0), s[-1]]; i = np.clip(np.searchsorted(x, t, 'right') - 1, 0, len(h) - 1); u = (t - x[i]) / h[i]
    return (1 + 2 * u) * (1 - u) ** 2 * y[i] + u * (1 - u) ** 2 * h[i] * g[i] + u * u * (3 - 2 * u) * y[i + 1] + u * u * (u - 1) * h[i] * g[i + 1]
def stand(what: Mesh | Points, *, bend: float | None = None, lean: float = 0.0) -> Any:
    """Puts a flat plate upright: its x stays, its y becomes the height, its top face looks to the front (-Y), and the middle of its thickness stands on y = 0.
    `bend` is the radius it is curved with as seen from above (the ends come forward; negative: they go back), about x = 0; `lean` tips the top backwards, in
    degrees. The thickness stays square to the surface and the height comes out as drawn. Move it afterwards with `transform`.
    An array of (x, height) points instead of a mesh gives the places of these points in the middle of the thickness: where to aim a `bar`."""
    k = math.tan(math.radians(lean)); is_mesh = isinstance(what, X.MeshData)
    if bend is not None and abs(bend) < 1e-9: raise Error('stand: the bend radius cannot be 0')
    p = verts(what).astype('f8') if is_mesh else np.asarray(what, 'f8'); flat = p.ndim == 1; p = np.atleast_2d(p); u, v, w = p[:, 0], p[:, 1], (p[:, 2] - (p[:, 2].min() + p[:, 2].max()) / 2 if is_mesh else np.zeros(len(p)))
    if bend is not None and np.abs(u).max() > abs(bend) * math.pi: raise Error(f'stand: the plate is longer than a full circle of radius {abs(bend):g}')
    a = u / bend if bend is not None else np.zeros(len(u)); side = np.stack([np.sin(a), np.cos(a), -k * np.cos(a)], 1); side /= np.linalg.norm(side, axis=1)[:, None]
    def put(h): return np.stack([bend * np.sin(a) if bend is not None else u, k * h - (bend * (1 - np.cos(a)) if bend is not None else 0), h], 1) - side * w[:, None]
    h = v
    if is_mesh:
        lo, tall = v.min(), np.ptp(v)
        for _ in range(4): z = put(h)[:, 2]; h = (h - z.min()) * (tall / max(np.ptp(z), 1e-30)) + lo
        h = h + lo - put(h)[:, 2].min()
    q = put(h); return move_verts(what, q) if is_mesh else q[0] if flat else q
