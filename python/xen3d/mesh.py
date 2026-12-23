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
Mesh.verts = property(lambda s: verts(s)); Mesh.faces = property(lambda s: faces(s)); Mesh.edges = property(lambda s: edges(s)); Mesh.bounds = property(lambda s: bounds(s)); Mesh.size = property(lambda s: bounds(s)[1] - bounds(s)[0])
Mesh.tris = property(lambda s: facts(s)['tris']); Mesh.__repr__ = lambda s: f"<Mesh of {X.mesh_counts(s)[0]} vertices and {X.mesh_counts(s)[2]} faces; .verts .faces .edges .bounds .size .tris>"
Points = Union[Sequence[Sequence[float]], 'np.ndarray']
Edges = Union[Sequence[int], 'np.ndarray', str]


# ---- how finely round things are divided ----
_SPEND = []  # while `xen build` fits a triangle limit: the size of the object, and its step x (see build._level)
_DETAIL = [2e-4, 1.0]  # the distance in metres that a facet may lie off the true curve, and how much coarser than usual small round things may be
def detail(tolerance: float | None = None) -> float:
    """Sets how far a facet may lie off the true curve, in metres (.0002 at first), for all round shapes made afterwards without `segments` of their own,
    and returns it. `xen build` sets it by the size of the object and the triangle limit."""
    if tolerance is not None:
        if not tolerance > 0: raise Error('detail: the tolerance must be above 0')
        _DETAIL[0] = float(tolerance)
    return _DETAIL[0]
def _far(r):
    "How much coarser than usual a round shape of radius r may be: under a triangle limit the hardly visible ones give way first, those of a thirtieth of the object and more last."
    if not _SPEND or _SPEND[1] <= 0: return _DETAIL[1]
    size, x = _SPEND; late = np.clip(np.log10(np.maximum(r, 1e-12) / (.0035 * size)), 0, 1); return 2 ** np.clip((x - 3 * late) * (2 - late), 0, 2)
def _sag(r, rough=.02):
    """How far a facet of an arc of radius r lies off it, as a share of r: as the tolerance asks, but not over `rough`. With room in the limit the widest angles
    between facets get narrower first, all alike, down to those of 64 steps; what is small beside the object may keep wider ones."""
    t, k = _DETAIL; r = np.maximum(np.abs(r), 1e-12); s = np.minimum(np.minimum(t / r, rough * np.maximum(_far(r), 1)), .5)
    if _SPEND and _SPEND[1] < 0: return np.minimum(s, np.maximum(.08 * 2 ** _SPEND[1] * np.maximum(np.sqrt(.01 * _SPEND[0] / r), 1), .0012))
    return np.maximum(s * k, np.minimum(s, .0012)) if k < 1 else s
def _steps(r, angle=2 * math.pi, rough=.02):
    "Into how many steps an arc is divided (see `_sag`)."
    n = min(math.pi / math.acos(1 - float(_sag(r, rough))), 128) * abs(angle) / (2 * math.pi)
    return max(int(math.ceil(n / 4 - 1e-6)) * 4, 6 if _far(r) > 3 else 8) if abs(angle) > 6.28 else max(int(math.ceil(n - 1e-6)), 1)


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
def bounds(mesh: Mesh) -> tuple[np.ndarray, np.ndarray]:
    "(lowest corner, highest corner) of its box."
    b = X.mesh_measure(mesh)[2]
    if not b: raise Error('the mesh has no vertices')
    return np.array(b[0]), np.array(b[1])
def _axis(axis, what):
    a = str(axis).strip().upper()
    if a not in ('X', 'Y', 'Z'): raise Error(f"{what}: the axis is {axis!r}; it must be 'X', 'Y' or 'Z'")
    return 'XYZ'.index(a)
def _three(v, what, hint):
    "Three finite numbers, or an error that shows how to write them."
    try: a = np.asarray(v, 'f8')
    except (TypeError, ValueError): a = None
    if a is None or a.shape != (3,) or not np.isfinite(a).all(): raise Error(f'{what}: {v!r} is not three numbers x, y, z; write {hint}')
    return a
def move_verts(mesh: Mesh, positions: Points) -> Mesh:
    "The same mesh with new vertex positions, one row x, y, z a vertex."
    n = X.mesh_counts(mesh)[0]; q = np.asarray(positions, 'f4')
    if q.shape != (n, 3) and q.size != n * 3 or q.ndim == 2 and q.shape[0] == 3 != n: raise Error(f'move_verts: positions have the shape {q.shape}; the mesh needs ({n}, 3), one row x, y, z a vertex' + (': turn the array round with .T' if q.shape == (3, n) else ''))
    m = copy(mesh); X.mesh_assign(m, 'v.co', _finite(positions, 'move_verts').ravel())
    if _marked(m): return _weigh(m)
    return _carried(mesh, m) if any(a == 'custom_normal' for a, _, _ in X.mesh_attributes(mesh)) and X.mesh_counts(mesh)[2] else m
def _carried(old, new):
    """`new`, the mesh `old` with its points moved, with the shading normals that `old` keeps, turned along with the surface. They are vectors in space, which moving
    points leaves as they are: each is taken as its turn away from the plain averaged normal of its corner, between the same hard edges, and that turn is made on the new shape."""
    N = np.asarray(X.mesh_array(old, 'l.normal'), 'f8').reshape(-1, 3); off = _off(old); n = len(N); after = np.arange(1, n + 1); after[off[1:] - 1] = off[:-1]; before = np.empty(n, int); before[after] = np.arange(n)
    e, v = (np.asarray(X.mesh_array(old, k)).astype(int) for k in ('l.edge_index', 'l.vertex_index')); o = np.argsort(e, kind='stable'); two = np.flatnonzero(np.bincount(e) == 2); i = o[np.searchsorted(e[o], two)]; j = o[np.searchsorted(e[o], two) + 1]
    same = v[i] == v[j]; differ = lambda a, b: (N[a] * N[b]).sum(1) < .9998  # over 1 degree at both ends: a hard edge
    hard = np.zeros(X.mesh_counts(old)[1], bool); hard[two] = differ(i, np.where(same, j, after[j])) & differ(after[i], np.where(same, after[j], j))
    def frame(m):
        q = copy(m); X.mesh_remove_attribute(q, 'custom_normal'); k = hard
        if any(a == 'sharp_edge' for a, _, _ in X.mesh_attributes(q)): k = k | np.asarray(X.mesh_array(q, 'a.sharp_edge')).astype(bool)
        else: X.mesh_add_attribute(q, 'sharp_edge', 'BOOLEAN', 'EDGE', True)
        X.mesh_assign(q, 'a.sharp_edge', k); a = np.asarray(X.mesh_array(q, 'l.normal'), 'f8').reshape(-1, 3); p = verts(q).astype('f8')[v]; return a, p[after] - p, p[before] - p
    A, B = frame(old), frame(new); l = lambda x: np.linalg.norm(x, axis=1, keepdims=True); flat = lambda n, t: t - n * (n * t).sum(1, keepdims=True)
    s, t = [flat(q[0], q[1]) for q in (A, B)], [flat(q[0], q[2]) for q in (A, B)]; use = np.minimum(l(s[0]), l(s[1])) >= np.minimum(l(t[0]), l(t[1])) * .1; a, b = (np.where(use, x, y) for x, y in zip(s, t))
    ok = (np.minimum(l(a), l(b)) > 1e-12)[:, 0]; a, b = (x / np.maximum(l(x), 1e-30) for x in (a, b)); part = lambda x: (N * x).sum(1, keepdims=True)
    R = np.where(ok[:, None], B[0] * part(A[0]) + b * part(a) + np.cross(B[0], b) * part(np.cross(A[0], a)), B[0]); X.set_custom_normals(new, (R / np.maximum(l(R), 1e-30)).tolist(), False); return _righted(new)
def deform(mesh: Mesh, fn: Callable[[np.ndarray], np.ndarray]) -> Mesh:
    """Positions passed through `fn((n, 3) array) -> (n, 3) array`, all points at once: x is `p[:, 0]`. A function that changes its array in place need not return it.
    To fold a plate sharply use `sheet`, to curve one `stand`. Too few points along a bend stay straight between them: `subdivide(mesh, 2, simple=True)` first."""
    p = verts(mesh); old = p.copy(); q = fn(p); n = len(old)
    if q is None:
        if (p == old).all(): raise Error('deform: the function returned nothing (None) and changed nothing; end it with `return p`')
        q = p
    try: shape = np.asarray(q, 'f4').shape
    except (TypeError, ValueError): shape = 'uneven rows'
    if shape != (n, 3): raise Error(f'deform: the function returned {shape} but must return an array of ({n}, 3), all points at once: x is p[:, 0]; ' + ('it is turned round, use np.stack([x, y, z], 1)' if shape == (3, n) else 'np.stack([x, y, z], 1) puts columns together'))
    return move_verts(mesh, q)
def facts(mesh: Mesh) -> dict[str, Any]:
    """Counts, size, area, volume, UV maps, materials used and vertex groups: what to look at first."""
    v, e, f, c = X.mesh_counts(mesh); vol, area, box = X.mesh_measure(mesh); mi = X.mesh_array(mesh, 'p.material_index') if f else np.zeros(0, int); sizes = np.diff(_off(mesh)) if f else np.zeros(0, int)
    return {'verts': v, 'edges': e, 'faces': f, 'tris': int((sizes - 2).sum()), 'min': list(box[0]) if box else None, 'max': list(box[1]) if box else None, 'size': [b - a for a, b in zip(*box)] if box else None, 'area': area, 'volume': vol, 'uv_maps': X.mesh_uvs(mesh)[0], 'material_slots': sorted(set(np.asarray(mi).tolist())), 'groups': X.group_names(mesh)}


# ---- moving and joining ----
def matrix(move: Sequence[float] = (0, 0, 0), rotate: Sequence[float] = (0, 0, 0), scale: float | Sequence[float] = 1.0) -> np.ndarray:
    """4 x 4 matrix: scale, then turn about X, Y, Z (degrees), then move."""
    rotate, move = _three(rotate, 'rotate', 'rotate=(0, 0, 90), degrees about X, Y and Z'), _three(move, 'move', 'move=(0, 0, .1)')
    if hasattr(scale, '__iter__'): _three(scale, 'scale', 'scale=2 or scale=(1, 1, 2)')
    x, y, z = np.radians(np.asarray(rotate, 'f8')); cx, sx, cy, sy, cz, sz = math.cos(x), math.sin(x), math.cos(y), math.sin(y), math.cos(z), math.sin(z)
    r = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]]) @ np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]) @ np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]]); m = np.eye(4); m[:3, :3] = r * (np.asarray(scale, 'f8') if hasattr(scale, '__iter__') else float(scale)); m[:3, 3] = move; return m
def transform(mesh: Mesh, m: Any = None, *, move: Sequence[float] = (0, 0, 0), rotate: Sequence[float] = (0, 0, 0), scale: float | Sequence[float] = 1.0) -> Mesh:
    """Moved by a 4 x 4 matrix, or by move/rotate (degrees)/scale. A mirroring matrix also turns the faces, so they keep facing outward."""
    q = matrix(move, rotate, scale) if m is None else np.asarray(m, 'f8')
    if q.shape == (16,): q = q.reshape(4, 4)
    if q.shape != (4, 4) or not np.isfinite(q).all(): raise Error(f'transform: the second argument is a finite 4 x 4 matrix, not {m!r}'[:200] + '; to move, turn or scale name it: transform(mesh, move=(0, 0, .1), rotate=(0, 0, 90), scale=2)')
    o = copy(mesh); X.mesh_transform(o, q.tolist())
    if np.linalg.det(q[:3, :3]) < 0: X.mesh_flip(o)
    return o
def place(what: Any, origin: Sequence[float] = (0, 0, 0), z: Sequence[float] = (0, 0, 1), x: Sequence[float] | None = None) -> Any:
    """Puts a mesh (or each of a list) from the origin to `origin`, with its Z axis along `z` and its X axis as near to `x` as that allows. Model a part
    flat and upright at the origin, then place it: `place(cylinder(.004, .03), (0, .1, .2), z=(1, 0, 0))`."""
    c = np.asarray(z, 'f8'); c = c / np.linalg.norm(c); a = np.asarray(x if x is not None else ((1, 0, 0) if abs(c[0]) < .9 else (0, 0, -1) if c[0] > 0 else (0, 0, 1)), 'f8'); a = a - c * (a @ c)
    if np.linalg.norm(a) < 1e-6: raise Error('place: x and z point the same way')
    a = a / np.linalg.norm(a); m = np.eye(4); m[:3, 0], m[:3, 1], m[:3, 2], m[:3, 3] = a, np.cross(c, a), c, origin; return transform(what, m) if isinstance(what, X.MeshData) else [transform(q, m) for q in what]
def on(mesh: Mesh, x: float, y: float, *, below: float | None = None) -> tuple[np.ndarray, np.ndarray]:
    """Where a mesh's surface is above the point (x, y), and which way it looks there: (point, direction outwards), as `place` takes them. The topmost place, or the
    topmost under the height `below`: `place(knob, *on(lid, .02, 0))` seats a part on a curved skin."""
    lo, hi = bounds(mesh); top = float(hi[2] + np.ptp([lo, hi], 0).max() * .01) if below is None else float(below); h = X.BVHTree._of(smooth(mesh, 50)).ray_cast((float(x), float(y), top), (0.0, 0.0, -1.0))
    if h[0] is None: raise Error(f'on: no surface of the mesh is ' + ('there' if below is None else f'below {top:g}') + f' at ({x:g}, {y:g}); it reaches from ({lo[0]:.4g}, {lo[1]:.4g}) to ({hi[0]:.4g}, {hi[1]:.4g})')
    p, n, _ = _Skin(mesh)(h[0]); return np.array(h[0]), n if n[2] > 0 or below is not None else -n
def turn(what: Any, angle: float, axis: Sequence[float] = (0, 0, 1), about: Sequence[float] = (0, 0, 0)) -> Any:
    "A mesh, or each of a list as one group, turned by `angle` degrees about an axis through the point `about` (counter-clockwise seen against the axis): a lid on its hinge."
    k = np.asarray(axis, 'f8'); k = k / np.linalg.norm(k); w = math.radians(angle); K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]]); m = np.eye(4); m[:3, :3] = np.eye(3) + math.sin(w) * K + (1 - math.cos(w)) * K @ K; m[:3, 3] = np.asarray(about, 'f8') - m[:3, :3] @ np.asarray(about, 'f8')
    return transform(what, m) if isinstance(what, X.MeshData) else [transform(q, m) for q in what]
def flip(mesh: Mesh) -> Mesh: "All faces turned round."; o = copy(mesh); X.mesh_flip(o); return o
def join(meshes: Iterable[Mesh], name: str = '') -> Mesh:
    """One mesh from many. Material slot numbers are kept as they are: give parts the numbers they shall have with `set_material`."""
    if isinstance(meshes, X.MeshData): raise Error('join takes one list: join([a, b])')
    l = list(meshes)
    if not l: raise Error('join needs at least one mesh')
    b = X.BMeshCore(); [b.append(m) for m in l]; o, _ = b.finish(); o._set_name(name or l[0]._get_name()); return o
def separate(mesh: Mesh, by: str = 'LOOSE') -> list[Mesh]: "Parts of a mesh by 'LOOSE' pieces or by 'MATERIAL'."; o = copy(mesh); r = X.separate(o, by); return [o, *r]
def _count(n, what):
    if int(n) != n or n < 1: raise Error(f'{what}: count is {n!r}; it must be a whole number of 1 or more')
    return int(n)
def array(mesh: Mesh, count: int, step: Sequence[float]) -> Mesh: "`count` copies in a row, each `step` = (x, y, z) further."; count = _count(count, 'array'); step = _three(step, 'array: step', 'step=(.1, 0, 0)'); return join(transform(mesh, move=[s * i for s in step]) for i in range(count))
def radial(mesh: Mesh, count: int, axis: str = 'Z', angle: float = 360.0) -> Mesh:
    "`count` copies turned about an axis ('X', 'Y' or 'Z') through the origin, spread over `angle` degrees: the first stays, at less than 360 the last stands at `angle`."
    k = _axis(axis, 'radial'); count = _count(count, 'radial'); n = count if abs(angle) >= 360 else max(count - 1, 1); return join(transform(mesh, rotate=[angle * i / n if a == k else 0 for a in range(3)]) for i in range(count))
def mirror(mesh: Mesh, axis: str = 'X', merge: float = 1e-5) -> Mesh:
    """Returns BOTH: the mesh together with its mirror image in the plane through the origin square to `axis`, as one mesh; do not join the original again. The image
    alone is `transform(mesh, scale=(-1, 1, 1))`. The two are welded where they meet within `merge`; faces lying in the mirror plane go, so halves join into one solid.
    A closed piece that reaches over the plane is united with its image."""
    k = _axis(axis, 'mirror'); flip3 = [-1 if a == k else 1 for a in range(3)]; c = verts(mesh)[:, k]
    if len(c) and c.min() < -merge and c.max() > merge:
        over, rest = [], []
        for q in separate(mesh): z = verts(q)[:, k]; (over if z.min() < -merge and z.max() > merge else rest).append(q)
        if over:
            solid = [_rims(q) == (0, 0) for q in over]
            if not all(solid): _warn(f"mirror: an open piece reaches {min(-c.min(), c.max()):.4g} over the mirror plane, so it and its image cross; cut it there first: bisect(mesh, (0, 0, 0), {tuple(int(a == k) for a in range(3))}, keep='front')")
            out = []
            for q, ok in zip(over, solid): i = transform(q, scale=flip3); out.append(_plain(boolean_report(q, i, 'UNION')[0]) if ok else join([q, i]))
            return join(out + ([mirror(join(rest), 'XYZ'[k], merge)] if rest else []), mesh._get_name())
    on = np.abs(c) <= merge; f = np.array([all(on[v] for v in x) for x in faces(mesh)], bool); half = delete_faces(mesh, f) if f.any() else mesh
    return _op(join([half, transform(half, scale=flip3)]), 'remove_doubles', dist=float(merge))
def _plain(m):
    "A boolean's result without the marks of this one."
    a = np.array(X.mesh_array(m, 'a.xen_cut_edge')).astype(bool) & (np.asarray(X.mesh_array(m, 'a.xen_cut_id')) < 0); X.mesh_assign(m, 'a.xen_cut_edge', a); return m

# ---- solids ----
def box(size: float | Sequence[float] = 1.0, center: Sequence[float] = (0, 0, 0)) -> Mesh: "A box of the given full size."; s = [size] * 3 if not hasattr(size, '__iter__') else size; return transform(X.primitive('cube', {'size': 1.0}), move=center, scale=s)
def plane(size: float | Sequence[float] = 1.0, cuts: int = 1) -> Mesh: "A flat square or rectangle in XY, facing up, in `cuts` x `cuts` faces."; s = [size] * 2 if not hasattr(size, '__iter__') else size; return transform(X.primitive('grid', {'x': cuts, 'y': cuts, 'size': 1.0}), scale=[*s, 1.0])
def _round(m, angle=None): "Shades a round shape smooth, edges above `angle` degrees hard."; X.mesh_shade(m, True) if angle is None else X.shade_smooth_by_angle(m, math.radians(angle), False); return m
def _at(m, c): "Moved from the origin to c."; return m if not np.any(c) else transform(m, move=c)
def cylinder(radius: float = 0.5, height: float = 1.0, segments: int | None = None, radius_top: float | None = None, caps: bool = True, center: Sequence[float] = (0, 0, 0)) -> Mesh: "Upright cylinder or cone about Z, its middle at `center`; `radius_top` 0 makes a point."; return _at(_round(X.primitive('cone', {'vertices': segments or _steps(max(radius, radius_top or 0)), 'radius1': radius, 'radius2': radius if radius_top is None else radius_top, 'depth': height, 'cap': 'NGON' if caps else 'NOTHING'}), 35 if segments else 50), center)
def sphere(radius: float = 0.5, segments: int | None = None, rings: int | None = None, center: Sequence[float] = (0, 0, 0)) -> Mesh: "Latitude and longitude sphere."; segments = segments or _steps(radius); rings = rings or max(segments // 2, 3); return _at(_round(X.primitive('uv_sphere', {'segments': segments, 'rings': rings, 'radius': radius})), center)
def ico(radius: float = 0.5, subdivisions: int = 3, center: Sequence[float] = (0, 0, 0)) -> Mesh: "Sphere of even triangles."; return _at(_round(X.primitive('ico_sphere', {'subdivisions': subdivisions, 'radius': radius})), center)
def torus(major: float = 0.5, minor: float = 0.1, segments: int | None = None, sides: int | None = None, center: Sequence[float] = (0, 0, 0)) -> Mesh: "Ring about Z."; segments, sides = segments or _steps(major + minor), sides or _steps(minor); return _at(_round(X.primitive('torus', {'major_segments': segments, 'minor_segments': sides, 'major_radius': major, 'minor_radius': minor})), center)
def loft(rings: Sequence[Points], *, closed: bool = True, cyclic: bool = False, caps: bool | tuple[bool, bool] = True, chart_angle: float = 35.0, align: bool = True) -> Mesh:
    """Skin through rings of equal point count, each point (x, y, z). `closed`: each ring is a loop; `cyclic`: the last joins the first. A ring whose points
    coincide becomes a tip. Where a loop starts and which way it runs does not matter: one that stands turned by more than 40 degrees (a circle: a step) against the one before
    is joined at the points that lie across from each other (`align=False`: always point i to point i). UVs come out in metres, one chart a side; the face
    attribute "chart" numbers them."""
    a, b = (caps, caps) if isinstance(caps, bool) else caps; rings = [np.asarray(q, 'f8') for q in rings]
    for i, q in enumerate(rings):
        if q.ndim != 2 or q.shape[1] != 3: raise Error(f'loft: ring {i} is not a list of (x, y, z) points but has the shape {q.shape}' + ('; give a 2D outline its height: np.c_[ring, np.full(len(ring), z)]' if q.ndim == 2 and q.shape[1] == 2 else ''))
    return X.loft(_aligned(rings, cyclic) if align and closed and len({len(q) for q in rings}) == 1 and len(rings[0]) > 2 else rings, closed, cyclic, a, b, math.radians(chart_angle))[0]
def _aligned(rings, cyclic):
    "Loops started anew and turned round where point i of one does not lie across from point i of the one before."
    def shape(q):  # its plane, and its points in the middle of it stretched to an even spread, so that wide against tall does not count as turned
        q = q - q.mean(0); n = np.cross(q, np.roll(q, -1, 0)).sum(0); l = np.linalg.norm(n); return None if l < 1e-9 * max((q * q).sum(), 1e-300) else (n / l, q)
    def even(q, u, v): p = np.c_[q @ u, q @ v]; w, e = np.linalg.eigh(p.T @ p); p = p @ (e / np.sqrt(np.maximum(w, w[1] * 1e-9))) @ e.T; return (p[:, 0] + 1j * p[:, 1]) / np.maximum(np.linalg.norm(p, axis=1), 1e-30)
    def turned(a, b):  # how the second must be numbered: its points in the new order, or None
        (n, p), (m, q) = a, b; k = np.arange(len(q)); back = float(n @ m) < -.7
        if back: m = -m; k = k[::-1]
        u = np.cross(n, (1, 0, 0) if abs(n[0]) < .8 else (0, 1, 0)); u /= np.linalg.norm(u); v = np.cross(n, u); t = n + m; go = lambda x: x - t * (x @ t) / (1 + n @ m) + 2 * m * (x @ n)  # turns n into m the shortest way
        f, g = even(p, u, v), even(q, go(u), go(v))[k]; fit = np.fft.ifft(np.fft.fft(f).conj() * np.fft.fft(g)) / len(k); now = fit[0]; s = int(np.argmax(fit.real))
        round_ = all(np.ptp(x) < .01 * x.mean() for x in (np.linalg.norm(p, axis=1), np.linalg.norm(q, axis=1)))  # on circles any start is as good as another
        if abs(np.angle(now)) < (3.8 / len(k) if round_ else math.radians(40)) and abs(now) > 1e-9 or fit[s].real < now.real + .02: s = 0
        return np.roll(k, -s) if s or back else None
    out = [rings[0]]; last = shape(rings[0])
    for q in rings[1:]:
        h = shape(q)
        if h and last and (k := turned(last, h)) is not None: q = q[k]; h = shape(q)
        out.append(q); last = h or last
    if cyclic and last and (h := shape(out[0])) and turned(last, h) is not None: import warnings; warnings.warn('loft: the last ring meets the first one turned; the skin twists there. Start all rings on the same side', stacklevel=3)
    return out
def _along_axis(axis, what):
    "An axis given as a letter or a direction."
    if not isinstance(axis, str): return axis
    if axis.upper() not in ('X', 'Y', 'Z'): raise Error(f"{what}: the axis '{axis}' is not X, Y, Z or a direction such as (0, 0, 1)")
    return tuple(float(axis.upper() == k) for k in 'XYZ')
def revolve(profile: Sequence[Sequence[Any]], *, wall: float | None = None, rim: float | None = None, segments: int | None = None, angle: float = 360.0, axis: str | Sequence[float] = (0, 0, 1)) -> Mesh:
    """(radius, height) points turned about an axis through the origin (a direction or 'X', 'Y', 'Z'); `angle` in degrees. Points may carry a third entry as in `outline`: a corner radius or '~'.
    `wall` makes a thin-walled vessel: the points are then its outside only, one open line from the middle of the bottom to the rim (or from rim to rim of
    a tube or shade), and the inside follows at that distance. Its rims come out round; `rim` above half the wall rolls them to a bead of that radius
    about the middle of the wall, which stands out by rim - wall / 2 on both sides. With `wall` it is closed, faces outward and is shaded; without, the line should start and end on the axis to give a closed solid, or repeat its first
    point to give a ring; any other line gives an open surface, with a warning."""
    axis = _along_axis(axis, 'revolve'); profile = [tuple(q) for q in profile]; ring = wall is None and len(profile) > 3 and _again(np.array([q[:2] for q in profile], 'f8')); at = None
    if any(len(q) > 2 for q in profile): p = outline(profile) if ring else line(profile); p = np.concatenate([p, p[:1]]) if ring else p
    else: p = np.asarray(profile, 'f8')
    if wall is not None: p, at = _hollow(p, float(wall), rim)
    elif len(p) > 1 and np.linalg.norm(p[0] - p[-1]) > (eps := float(np.ptp(p, 0).max()) * 1e-6):
        off = [i for i in (0, -1) if abs(p[i, 0]) > eps]
        if off: import warnings; warnings.warn(f"revolve: the profile {'starts' if off[0] == 0 else 'ends'} off the axis at ({p[off[0], 0]:g}, {p[off[0], 1]:g}), so the surface is open there: repeat the first point at the end for a ring, start and end at radius 0 for a solid, or give wall= for a vessel", stacklevel=2)
        elif abs(angle) < 360 - 1e-3: p = np.concatenate([p, p[:1]])  # a slice of a solid gets its two cut faces
    m = X.revolve(p, axis, math.radians(angle), segments or max(_steps(float(np.abs(p[:, 0]).max()), rough=.01), 12))[0]
    if wall is None: return m
    m = outward(m); a = np.asarray(axis, 'f8'); a = a / np.linalg.norm(a); v = verts(m).astype('f8'); h = v @ a; r = np.linalg.norm(v - np.outer(h, a), axis=1); k = np.array([np.hypot(p[:, 0] - x, p[:, 1] - y).argmin() for x, y in np.c_[r, h].tolist()])
    lv = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int); o = _off(m); part = np.minimum.reduceat(np.isin(k, at)[lv].astype(int), o[:-1])  # the round rims: their steps are no edges
    if part.any(): X.mesh_add_attribute(m, _STRENGTH, 'INT', 'FACE', True); X.mesh_assign(m, 'a.' + _STRENGTH, (part * -16384).astype('i4'))
    return smooth(m, 35)
def _hollow(p, w, rim):
    "The closed section of a wall whose outside is the open line p, and which of its points belong to the round rims."
    if not w > 0: raise Error('the wall must be thicker than 0')
    p = np.array(p, 'f8'); size = np.ptp(p, 0).max(); eps = size * 1e-6; p = p[np.r_[True, np.linalg.norm(np.diff(p, axis=0), axis=1) > eps]]; on = [abs(p[i, 0]) < eps for i in (0, -1)]
    if on[0] and on[1]: raise Error('a wall needs an open end: the line of the outside starts and ends on the axis')
    if on[1] or (not on[0] and p[0, 1] > p[-1, 1]): p = p[::-1]; on = on[::-1]
    R = max(float(rim or 0), w / 2); tip = math.sqrt(max(R * R - w * w / 4, 0)) + R  # the round rim ends where the line does
    for i, j in ((-1, -2), (0, 1))[:1 if on[0] else 2]:
        t = p[i] - p[j]; l = float(np.linalg.norm(t))
        if l > tip * 1.05: p[i] = p[i] - t / l * tip
    a, b = _shift(p, w), _shift(p, -w); q = _beside(p, w if a[:, 0].mean() <= b[:, 0].mean() + eps else -w)
    if on[0]: q[0, 0] = 0.0
    e = np.diff(p, axis=0); d = np.array([min(np.linalg.norm(np.clip(((x - p[:-1]) * e).sum(1) / (e * e).sum(1), 0, 1)[:, None] * e + p[:-1] - x, axis=1)) for x in q]); keep = d > w * .97; keep[[0, -1]] = True; q = q[keep & (q[:, 0] > -eps)]; q[:, 0] = np.maximum(q[:, 0], 0); k = [0]
    for i in range(1, len(q)):  # a corner as tight as the wall leaves its points in one place
        if np.linalg.norm(q[i] - q[k[-1]]) > w * .02: k.append(i)
    if k[-1] != len(q) - 1: k[-1] = len(q) - 1
    q = q[k]
    def end(x, y, t):  # round from x to y about their middle, bulging along t
        h = (y - x) / 2; r = max(float(rim or 0), w / 2 * (1 + 1e-9)); back = math.sqrt(r * r - w * w / 4); c = x + h + t * back; f = math.asin(min(w / 2 / r, 1)) if back > w * 1e-3 else math.pi / 2; n = max(_steps(r, 2 * math.pi - 2 * f, .06), math.ceil((2 * math.pi - 2 * f) / .8)); n += n % 2; k = np.linspace(math.pi + (math.pi / 2 - f), -(math.pi / 2 - f), n + 1)[1:-1]; u = h / (w / 2)
        return c + np.outer(np.cos(k), u) * r + np.outer(np.sin(k), t) * r
    t = p[-1] - p[-2]; out = [p, end(p[-1], q[-1], t / np.linalg.norm(t)), q[::-1]]; n = np.cumsum([len(x) for x in out]); at = list(range(n[0] - 1, n[1] + 1))
    if not on[0]: t = p[0] - p[1]; out += [end(q[0], p[0], t / np.linalg.norm(t)), p[:1]]; at += [*range(n[2] - 1, n[2] + len(out[3])), 0]
    return np.concatenate(out), np.array(at)
def _beside(p, w):
    "The open line at the distance w to the left of p. Sides that a corner tighter than that uses up go, and their neighbours meet."
    e = np.diff(p, axis=0); e = e / np.linalg.norm(e, axis=1)[:, None]; n = np.c_[-e[:, 1], e[:, 0]]; keep = np.arange(len(e))
    def corners(k, d):
        a, b = k[:-1], k[1:]; x = e[a, 0] * e[b, 1] - e[a, 1] * e[b, 0]; u = p[b] + n[b] * d - p[a] - n[a] * d; near = np.abs(x) < 1e-7; t = np.where(near, 0, (u[:, 0] * e[b, 1] - u[:, 1] * e[b, 0]) / np.where(near, 1, x)); q = np.where(near[:, None], p[b] + n[b] * d, p[a] + n[a] * d + e[a] * t[:, None])
        return np.concatenate([[p[0] + n[k[0]] * d], q, [p[-1] + n[k[-1]] * d]])
    while len(keep) > 2:
        l0, l1 = ((np.diff(corners(keep, d), axis=0) * e[keep]).sum(1) for d in (0, w)); when = np.where(l1 <= 0, l0 / np.maximum(l0 - l1, 1e-30), np.inf); when[[0, -1]] = np.inf; i = int(np.argmin(when))
        if when[i] == np.inf: break
        keep = np.delete(keep, i)
    return corners(keep, w)
def sweep(profile: Points, path: Points, *, closed: bool = True, cyclic: bool = False, caps: bool = True, up: Sequence[float] | None = None, twist: float = 0.0, scale: float | Sequence[float] | None = None, chart_angle: float = 35.0) -> Mesh:
    """A 2D profile drawn along 3D points without twisting; `twist` degrees over the length, `scale` one number or one a path point. A path whose last point
    is its first again is closed, as with `cyclic`. Give bends beyond 150 degrees a radius: see `path`."""
    p = np.asarray(path, 'f8')
    if p.ndim != 2 or p.shape[1] != 3 or not np.isfinite(p).all(): raise Error('sweep: the path must be a list of finite (x, y, z) points')
    k = [] if scale is None else np.asarray(scale, 'f8').ravel().tolist(); k = k * len(p) if len(k) == 1 else k
    if len(p) > 3 and _again(p):
        if not cyclic and (abs(twist / 360 - round(twist / 360)) > 1e-6 or len(k) == len(p) and abs(k[0] - k[-1]) > 1e-6 * abs(k[0])): raise Error('sweep: the path ends where it starts, but twist or scale do not: make the twist whole turns and the first and last scale equal, or end the path a little earlier')
        cyclic = True; k = k[:-1] if len(k) == len(p) else k; p = p[:-1]
    q = p[np.r_[True, np.linalg.norm(np.diff(p, axis=0), axis=1) > 0]]; d = np.diff(np.concatenate([q, q[:1]]) if cyclic else q, axis=0); d /= np.maximum(np.linalg.norm(d, axis=1), 1e-30)[:, None]; e = np.roll(d, -1, 0) if cyclic else d[1:]; c = (d[:len(e)] * e).sum(1)
    if len(c) and c.min() < -.875:  # there the mitre would have to stick out by more than four times the profile
        i = int(c.argmin()); raise Error(f'sweep: the path turns back by {math.degrees(math.acos(max(float(c[i]), -1))):.0f} degrees at {tuple(q[(i + 1) % len(q)].round(4).tolist())}, too sharp for a corner: give that point a bend radius, sweep(profile, path([(x, y, z), (x, y, z, radius), ...])), or two points beside each other')
    return X.sweep(profile, p, closed, cyclic, caps, up, math.radians(twist), k, math.radians(chart_angle))[0]
def _again(p): "Whether a line ends where it starts."; return bool(np.linalg.norm(p[0] - p[-1]) <= 1e-6 * np.ptp(p, 0).max())
def extrude(outline: Points, height: float, holes: Sequence[Points] = ()) -> Mesh: "A 2D outline, with holes, from z 0 to `height`."; return _extruded(np.asarray(outline, 'f8'), [np.asarray(h, 'f8') for h in holes], height)
def _extruded(o, holes, height):
    try: return X.extrude_polygon(o, holes, height)[0]
    except Error as e:
        if 'degenerate' not in str(e): raise
    # The native fill can fail where a hole comes very near a side that runs along x or y (its outer triangle's corners are searched one way only): turned, it does not.
    c, k = math.cos(.7), math.sin(.7); R = np.array([[c, k], [-k, c]]); m = X.extrude_polygon(o @ R, [h @ R for h in holes], height)[0]; v = verts(m).astype('f8'); v[:, :2] = v[:, :2] @ R.T; P = np.concatenate([o, *holes]); near_ = np.array([int(((P - q) ** 2).sum(1).argmin()) for q in v[:, :2]]); v[:, :2] = P[near_]; m = move_verts(m, v)
    at = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int); face = np.repeat(np.arange(X.mesh_counts(m)[2]), np.diff(_off(m))); n = normals(m)[face][:, 2]; u = uvs(m); left = float(u[abs(n) < .5, 0].max())
    for up in (-1, 1): f = n * up > .5; q = v[at[f], :2] * [up, 1]; q -= q.min(0); left += float(np.ptp(q[:, 0])) * .02; u[f] = q + [left, 0]; left += float(np.ptp(q[:, 0]))
    X.mesh_assign(m, 'a.' + X.mesh_uvs(m)[0][0], u.astype('f4').ravel()); return m
def charts(mesh: Mesh) -> np.ndarray: "The chart number of each face of a loft, revolve, sweep or extrusion."; return np.array(X.mesh_array(mesh, 'a.chart'))
def round_corners(points: Points, radius: float | Sequence[float], segments: int | None = None) -> np.ndarray:
    "A closed 2D outline with its corners rounded; one radius, or one a corner. One that does not fit its sides comes out smaller, with a warning."
    n = len(points); segments = segments or max(_steps(float(np.max(radius)), math.pi / 2), 2); R = [float(radius)] * n if not hasattr(radius, '__iter__') else list(map(float, radius)); out = np.array(X.round_corners(points, R, segments)); P = np.asarray(points, 'f8')[:, :2]
    a, b = np.roll(P, 1, 0) - P, np.roll(P, -1, 0) - P; la, lb = np.linalg.norm(a, axis=1), np.linalg.norm(b, axis=1); g = np.arctan2(np.abs(a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]), (a * b).sum(1)); on = (np.array(R) > 0) & (g > 1e-6) & (g < math.pi - 1e-4); want = np.where(on, np.array(R) / np.tan(np.where(on, g, 1) / 2), 0)
    fit = np.minimum(la / np.maximum(want + np.roll(want, 1), 1e-30), lb / np.maximum(want + np.roll(want, -1), 1e-30)); i = int(np.argmin(np.where(on, fit, 9)))
    if on[i] and fit[i] < .999: import sys, warnings; warnings.warn(f"round_corners: a radius of {R[i]:g} does not fit at corner {i} {tuple(P[i].round(4).tolist())}: its sides are too short, and it came out as {R[i] * fit[i]:.4g}", stacklevel=3 if sys._getframe(1).f_code.co_name == 'rounded_rect' else 2)
    return out
def rounded_rect(width: float, height: float, radius: float, segments: int | None = None) -> np.ndarray: "Outline of a rounded rectangle about the origin."; w, h = width / 2, height / 2; return round_corners([(-w, -h), (w, -h), (w, h), (-w, h)], radius, segments)
def outline(points: Sequence[Sequence[Any]], *, size: Sequence[float] | None = None, segments: int | None = None, step: float | None = None) -> np.ndarray:
    """A closed 2D outline from few points, for `plate`, `extrude` and `sweep`. Each point is `(x, y)`, a sharp corner; `(x, y, radius)`, a corner rounded by that
    much, also between curved sides; or `(x, y, '~')`, a point that the line passes in a smooth curve (one in the middle of a side makes it swell).
    `size` = (width, depth) stretches the points so that the finished outline measures exactly that, which rounding slanted corners would else reduce.
    `segments` divides each corner and each curved stretch (by itself as `detail` asks); `step` puts points no further apart than this along straight sides."""
    P = [(float(q[0]), float(q[1])) for q in points]; K = [q[2] if len(q) > 2 else 0.0 for q in points]; n = len(P)
    if n < 3: raise Error('outline: it needs 3 points or more')
    if any(isinstance(k, str) and k != '~' for k in K): raise Error("outline: the third number of a point is a radius or '~' for a smooth point")
    if n > 3 and _again(np.array(P)): K[0] = K[0] or K[-1]; P, K, n = P[:-1], K[:-1], n - 1  # the first point again
    P = np.array(P); mid = (P.min(0) + P.max(0)) / 2; q = P
    for _ in range(8 if size is not None else 1):
        try: o = _outline(q, K, segments and max(int(segments), 1))
        except Error as e: raise Error(str(e) + _smaller(q, K, e)) from None
        if size is None: break
        lo, hi = o.min(0), o.max(0); f = np.asarray(size, 'f8') / (hi - lo)
        if np.abs(f - 1).max() < 1e-9: break
        q = (q - (lo + hi) / 2) * f + mid
    if size is not None:
        fill = lambda o: (o - (o.min(0) + o.max(0)) / 2) * (np.asarray(size, 'f8') / np.ptp(o, 0)) + mid; o = fill(o)
        if not segments: o = fill(_thinned(o))  # points given for a larger shape
    if step: e = np.roll(o, -1, 0) - o; m = np.maximum(np.ceil(np.linalg.norm(e, axis=1) / step - 1e-6), 1).astype(int); o = np.concatenate([a + d * (np.arange(k)[:, None] / k) for a, d, k in zip(o, e, m)])
    if segments and len(o) > 400: _warn(f'outline: {len(o)} points: segments={segments} counts for each round corner and each stretch between two points; leave it out for as many as the size asks for')
    return o
def line(points: Sequence[Sequence[Any]], *, segments: int | None = None) -> np.ndarray:
    """An open 2D line written like `outline`: `(x, y)`, `(x, y, radius)` or `(x, y, '~')`. For the profile of `revolve` or the side of `shell`."""
    P = np.array([(float(q[0]), float(q[1])) for q in points]); K = [q[2] if len(q) > 2 else 0.0 for q in points]
    if len(P) < 2: raise Error('line: it needs 2 points or more')
    if any(isinstance(k, str) and k != '~' for k in K): raise Error("line: the third number of a point is a radius or '~' for a smooth point")
    try: return _outline(P, K, segments, False)
    except Error as e: raise Error(str(e).replace('outline:', 'line:') + _smaller(P, K, e, False)) from None
def path(points: Sequence[Sequence[Any]], *, closed: bool = False, segments: int | None = None) -> np.ndarray:
    """A 3D line for `tube` and `sweep`: `(x, y, z)` is a sharp bend, `(x, y, z, radius)` a round one, `(x, y, z, '~')` a point passed in a smooth curve."""
    P = np.array([[float(v) for v in q[:3]] for q in points]); K = [q[3] if len(q) > 3 else 0.0 for q in points]; n = len(P)
    if n < 2 or P.shape[1] != 3: raise Error('path: it needs 2 points or more of x, y, z')
    if any(isinstance(k, str) and k != '~' for k in K): raise Error("path: the fourth entry of a point is a bend radius or '~' for a smooth point")
    if closed and n > 3 and _again(P): K[0] = K[0] or K[-1]; P, K, n = P[:-1], K[:-1], n - 1
    if closed and not any(isinstance(k, str) for k in K): Q = np.concatenate([P[-1:], P, P[:1]]); R = [0, *K, 0]
    elif closed:
        if not all(isinstance(k, str) for k in K): raise Error("path: a closed one has bends with radii only, or '~' at every point")
        return _through(P, True, segments)
    else: Q, R = P, K
    out = [] if closed else [Q[:1]]; i, last = 1, 0
    ends = [i for i in range(len(Q)) if not isinstance(R[i], str) or i in (0, len(Q) - 1)]; used = np.zeros(len(Q))
    for s, (a, b) in enumerate(zip(ends, ends[1:])):
        if b - a > 1: out.append(_through(Q[a:b + 1], False, segments)[1:-1])
        if b == len(Q) - 1:
            if not closed: out.append(Q[b:])
            break
        c = ends[s + 2]; r = float(R[b]) if not isinstance(R[b], str) else 0.0; u, v = Q[b - 1] - Q[b], Q[b + 1] - Q[b]; lu, lv = np.linalg.norm(u), np.linalg.norm(v); u, v = u / lu, v / lv; w = math.acos(max(min(float(u @ v), 1), -1))
        if r <= 0 or w > math.pi - 1e-4: out.append(Q[b:b + 1]); continue
        if b - a > 1 or c - b > 1: raise Error(f'path: point {b} has a bend radius beside a smooth point; make it smooth too, or put a sharp point between')
        cut = r / math.tan(w / 2); used[b] = cut
        if cut > lv + 1e-9 or used[b - 1] + cut > lu + 1e-9: raise Error(f'path: a bend radius of {r:g} does not fit at point {b - closed} {tuple(Q[b].tolist())}; its sides are too short' + (f': {_cut3(most)} would fit' if (most := min(lv, lu - used[b - 1]) * math.tan(w / 2)) > 0 else ', for the bend before takes them up'))
        m = (u + v) / np.linalg.norm(u + v); c0 = Q[b] + m * r / math.sin(w / 2); A, B = Q[b] + u * cut - c0, Q[b] + v * cut - c0; t = math.pi - w; k = np.linspace(0, 1, (segments or max(_steps(r, t), 2)) + 1)[:, None]; out.append(c0 + (A * np.sin((1 - k) * t) + B * np.sin(k * t)) / math.sin(t))
    o = np.concatenate(out); return o[np.r_[True, np.linalg.norm(np.diff(o, axis=0), axis=1) > np.ptp(o, 0).max() * 1e-7]]
def _smaller(P, K, e, closed=True):
    "What would fit: the largest radii at the points that an error of `_outline` names, all made smaller alike."
    at = getattr(e, 'at', ()); every = [i for i, k in enumerate(K) if not isinstance(k, str) and k]
    if not at: return ''
    for these in (at, every):  # where others are too large as well, all
        lo, hi = 0.0, 1.0
        for _ in range(14):
            f = (lo + hi) / 2
            try: _outline(P, [k * f if i in these else k for i, k in enumerate(K)], 4, closed); lo = f
            except Error: hi = f
        if lo > .01: return '; ' + (' and '.join(f'{_cut3(K[i] * lo)} at point {i}' for i in at if K[i]) + ' would fit' if these is at else f'all radii {_cut3(lo)} times as large would fit')
    return ''
def _cut3(x): f = 10 ** (2 - math.floor(math.log10(x))); return f'{math.floor(x * f) / f:g}'
def _misfit(text, *at): e = Error(text); e.at = at; return e
def _through(p, closed, seg):
    """Centripetal Catmull-Rom through the points; without `seg` as finely as the tolerance asks. Three points or more in a row are a straight stretch and stay one up to its end, unless the line bends to
    opposite sides at its two ends: then they are the middle of an S,
    and an open 3D line never sinks below its lowest point: a cable that lies on the floor does not dip into it."""
    if seg is None:
        q = _through(p, closed, 8); k = len(p) if closed else len(p) - 1; off = 0.0; q = np.concatenate([q, q[:1]]) if closed else q
        for i in range(k): s = q[i * 8:i * 8 + 9]; d = s[-1] - s[0]; l = max(float(np.linalg.norm(d)), 1e-30); d = d / l; e = s - s[0]; off = max(off, float(np.linalg.norm(e - np.outer(e @ d, d), axis=1).max()) / l * l)
        seg = min(max(int(math.ceil(math.sqrt(off / _DETAIL[0] / min(_DETAIL[1], 1)))), 2), 32)
    n = len(p); g = np.concatenate([p[-1:], p, p[:2]]) if closed else np.concatenate([2 * p[:1] - p[1:2], p, 2 * p[-1:] - p[-2:-1]]); out = []; own = _tangents(p, g, closed)
    for i in range(n if closed else n - 1):
        a, b, c, d = g[i:i + 4]; k = np.cumsum([0, *[max(np.linalg.norm(y - x), 1e-12) ** .5 for x, y in ((a, b), (b, c), (c, d))]]); t = (k[1] + (k[2] - k[1]) * np.arange(seg) / seg)[:, None]; L = lambda x, y, i, j: (x * (k[j] - t) + y * (t - k[i])) / (k[j] - k[i])
        if i in own or (i + 1) % n in own:  # the same curve, written with its directions at both ends
            h = k[2] - k[1]; t = (t - k[1]) / h; m = lambda x, y, z, i, j, l: (y - x) / (k[j] - k[i]) - (z - x) / (k[l] - k[i]) + (z - y) / (k[l] - k[j]); r, q = own.get(i, m(a, b, c, 0, 1, 2)) * h, own.get((i + 1) % n, m(b, c, d, 1, 2, 3)) * h
            out.append(b + r * t + (3 * (c - b) - 2 * r - q) * t ** 2 + (2 * (b - c) + r + q) * t ** 3); continue
        u, v, w = L(a, b, 0, 1), L(b, c, 1, 2), L(c, d, 2, 3); out.append(L(L(u, v, 0, 2), L(v, w, 1, 3), 1, 2))
    return np.concatenate(out if closed else out + [p[-1:]])
def _tangents(p, g, closed):
    "The directions at the points of `_through` that are not those of Catmull-Rom, by point."
    n = len(p); e = np.diff(g, axis=0); l = np.maximum(np.linalg.norm(e, axis=1), 1e-12); k = l ** .5; u = e / l[:, None]; own = {}; bent = set(); at = range(n) if closed else range(1, n - 1)  # e[i] comes before point i
    row = {i for i in at if np.linalg.norm(u[i] - u[i + 1]) < 1e-6}; of = lambda i: i % n if closed else i
    if len(row) < n:  # the middle of an S is no straight stretch
        for i in sorted(row):
            a = b = i
            while a in row: a = of(a - 1)
            while b in row: b = of(b + 1)
            if (closed or 0 < a and b < n - 1) and (u[a + 1] - u[a]) @ (u[b + 1] - u[b]) < 0: bent.add(i)
        row -= bent
    for i in at:
        if i in row: continue
        a, b = of(i - 1) in row, of(i + 1) in row
        if a != b: j = i if a else i + 1; own[i] = e[j] / k[j]  # one end of a straight stretch
    if not closed and p.shape[1] == 3 and n > 2:
        z = p[:, 2]; least = float(z.min()); eps = float(np.ptp(p, axis=0).max()) * 1e-9; low = z - least <= eps; t = np.arange(1, 32) / 32; m = np.zeros(n)
        way = lambda i: own[i] if i in own else e[i] / k[i] - (g[i + 2] - g[i]) / (k[i] + k[i + 1]) + e[i + 1] / k[i + 1]
        for i in range(n):
            x = way(i); m[i] = 0.0 if low[i] and 0 < i < n - 1 else x[2]
            if m[i] != x[2]: own[i] = np.array([x[0], x[1], m[i]])
        for i in [*range(n - 1), *range(n - 2, -1, -1), *range(n - 1)]:  # not so steep at a point that the curve goes below the lowest one; one stretch acts on the next
            for _ in range(40):
                a, b, h = z[i], z[i + 1], k[i + 1]; q = a + m[i] * h * (t - 2 * t ** 2 + t ** 3) + (b - a) * (3 * t ** 2 - 2 * t ** 3) + m[i + 1] * h * (t ** 3 - t ** 2)
                if q.min() >= least - eps: break
                for j, bad in ((i, m[i] < 0), (i + 1, m[i + 1] > 0)):
                    if bad: m[j] *= .8; x = way(j); own[j] = np.array([x[0], x[1], m[j]])
    return own
def _outline(P, K, seg, closed=True):
    n = len(P); C = [i for i in range(n) if not isinstance(K[i], str) or (not closed and i in (0, n - 1))]
    if not C: return _through(P, True, seg)
    S = []  # the sides, from corner to corner
    for a, b in zip(C, C[1:] + ([C[0] + n] if closed else [])): i = [j % n for j in range(a, b + 1)]; S.append(P[i] if len(i) == 2 else _through(P[i], False, seg))
    turn = ((P[:, 0] * np.roll(P[:, 1], -1) - np.roll(P[:, 0], -1) * P[:, 1]).sum() > 0) * 2 - 1; arcs, cut = [], [[0.0, float(len(x) - 1)] for x in S]
    for i, c in enumerate(C):
        if not closed and c in (0, n - 1): arcs.append(P[c][None]); continue
        r = float(K[c]); A, B = S[i - 1], S[i]; da, db = A[-1] - A[-2], B[1] - B[0]; side = da[0] * db[1] - da[1] * db[0]
        if r <= 0 or abs(side) < 1e-9 * np.linalg.norm(da) * np.linalg.norm(db): arcs.append(P[c][None]); continue
        h = 1 if side > 0 else -1; hit = _cross(_shift(A, r * h), _shift(B, r * h))
        if hit is None: raise _misfit(f'outline: a radius of {r:g} does not fit at point {c} {tuple(P[c].tolist())}; its sides are too short', c)
        z, _, _ = hit; half = len(A) // 2 if len(C) == 1 else 0; ta, fa = _foot(A[half:], z); ta += half; tb, fb = _foot(B[:len(B) - half], z); cut[i - 1][1], cut[i][0] = ta, tb
        x, y = math.atan2(*(fa - z)[::-1]), math.atan2(*(fb - z)[::-1]); w = (y - x) * h % math.tau * h; k = np.linspace(0, 1, (seg or max(_steps(r, w), 1 if _far(r) > 3 else 2)) + 1); rr = np.linalg.norm(fa - z) * (1 - k) + np.linalg.norm(fb - z) * k; arcs.append(z + np.c_[np.cos(x + w * k), np.sin(x + w * k)] * rr[:, None])
    out = []
    for i, x in enumerate(S):
        a, b = cut[i]
        if a > b + 1e-9: raise _misfit(f'outline: the radii at points {C[i]} and {C[(i + 1) % len(C)]} do not both fit on the side between them', C[i], C[(i + 1) % len(C)])
        l, r = arcs[i], arcs[(i + 1) % len(C)]; own = float(np.linalg.norm(np.diff(x, axis=0), axis=1).mean()) * .3; gap = lambda k: max(np.linalg.norm(k[1] - k[0]) * .7 if len(k) > 1 else 0.0, own)  # a hair-thin step beside an arc would look like a sharp corner
        out += [l, x[[j for j in range(1, len(x) - 1) if a + 1e-6 < j < b - 1e-6 and np.linalg.norm(x[j] - l[-1]) > gap(l) and np.linalg.norm(x[j] - r[0]) > gap(r)]]]
    if not closed: out.append(arcs[-1])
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
def circle(radius: float, segments: int | None = None) -> np.ndarray: "Outline of a circle, counter-clockwise."; segments = segments or _steps(radius); a = np.arange(segments) * (2 * math.pi / segments); return np.stack([np.cos(a), np.sin(a)], 1) * radius


# ---- combining ----
def boolean(a: Mesh, others: Mesh | Sequence[Mesh], op: str = 'DIFFERENCE', *, self_intersect: bool = False, tolerance: float | None = None) -> Mesh:
    """`a` minus / with / within all `others` at once: 'DIFFERENCE', 'UNION' or 'INTERSECT'. The seam is kept in the edge attribute "xen_cut_edge", together with
    the seams of earlier booleans, so `bevel(result, 'xen_cut_edge', width)` rounds them all. Raises if nothing is left, or if the result is open although the inputs
    were closed; warns about a part that has no effect: a tool that misses, a part that touches no other."""
    return _boolean({'DIFFERENCE': 'cut', 'UNION': 'union', 'INTERSECT': 'intersect'}.get(op, 'boolean'), a, others, op, self_intersect, tolerance)
def _spokes(m):
    """The mesh with one face in place of each flat fan, as on the cap of a turned part: a slot through its middle would cut all the spokes and leave a row of points
    hardly apart, with needles between them."""
    o = _off(m); c = np.diff(o)
    if not (c == 3).any(): return m
    lv = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int); f = np.repeat(np.arange(len(c)), c); n = X.mesh_counts(m)[0]; many = np.bincount(lv, minlength=n); odd = np.bincount(lv[c[f] != 3], minlength=n); hub = np.flatnonzero((many >= 8) & (odd == 0))
    if not len(hub): return m
    on = np.zeros(n, bool); on[hub] = True; k = np.flatnonzero(on[lv]); P = verts(m).astype('f8'); T = P[lv[o[f[k]][:, None] + np.arange(3)]]; N = np.cross(T[:, 1] - T[:, 0], T[:, 2] - T[:, 0]); L = np.linalg.norm(N, axis=1); s = np.zeros((n, 3)); np.add.at(s, lv[k], N); s /= np.maximum(np.linalg.norm(s, axis=1), 1e-30)[:, None]
    bent = np.zeros(n); np.maximum.at(bent, lv[k], np.linalg.norm(N / np.maximum(L, 1e-30)[:, None] - s[lv[k]], axis=1)); mat = np.asarray(X.mesh_array(m, 'a.material_index')).astype(int) if any(x == 'material_index' for x, _, d in X.mesh_attributes(m)) else np.zeros(len(c), int)
    lo, hi = np.full(n, 1 << 30), np.full(n, -1); np.minimum.at(lo, lv[k], mat[f[k]]); np.maximum.at(hi, lv[k], mat[f[k]]); good = (bent < 1e-4) & (lo == hi)
    for name, t, d in X.mesh_attributes(m):  # a picture on it must lie flat there too: the middle has one place in it
        if t == 'FLOAT2' and d == 'CORNER': u = np.asarray(X.mesh_array(m, 'a.' + name), 'f8').reshape(-1, 2)[k]; a, b = np.full((n, 2), np.inf), np.full((n, 2), -np.inf); np.minimum.at(a, lv[k], u); np.maximum.at(b, lv[k], u); good[hub] &= (b[hub] - a[hub]).max(1) < 1e-6
    hub = hub[good[hub]]
    if not len(hub): return m
    try: q = _op(m, 'dissolve_verts', verts=hub.tolist())
    except (Error, RuntimeError, ValueError): return m
    x, y = facts(m), facts(q); return q if abs(x['volume'] - y['volume']) <= 1e-6 * x['area'] ** 1.5 and abs(x['area'] - y['area']) <= 1e-5 * x['area'] and _rims(q) == _rims(m) else m
def _boolean(name, a, others, op, self_intersect=False, tolerance=None):
    o = [others] if isinstance(others, X.MeshData) else list(others)
    for i, q in enumerate([a, *o]):
        if not isinstance(q, X.MeshData): raise Error(f'{name}: part {i} is a {type(q).__name__}, not a mesh; give the parts one by one, a list as *parts')
        if not X.mesh_counts(q)[2]: raise Error(f'{name}: ' + (f'part {i}' if i else 'the first mesh') + ' has no faces: something before this left it empty')
    a, *o = map(_spokes, [a, *o]); m, r = boolean_report(a, o, op, self_intersect=self_intersect, tolerance=tolerance)
    if not o: return _sound(m)
    I = np.eye(4).tolist(); box = lambda q: ' to '.join('(' + ', '.join(f'{v:.4g}' for v in c) + ')' for c in bounds(q)); word = 'tool' if op == 'DIFFERENCE' else 'part'
    def apart(x, y):
        g = X.clearance(x, I, y, I); d = g[0] if g else 0.0; c = '(' + ', '.join(f'{v:.4g}' for v in g[1]) + ')' if g else ''
        return (f'the nearest distance is {d:.3g}, at {c}' if d > 0 else 'they only touch') + f'; boxes {box(x)} and {box(y)}'
    def meet(x, y): lo, hi = bounds(x); l, h = bounds(y); return bool((lo < h).all() and (l < hi).all()) and X.mesh_counts(boolean_report(x, y, 'INTERSECT')[0])[2] > 0
    if not X.mesh_counts(m)[2]:
        if op == 'INTERSECT':
            for i, q in enumerate(o, 1):
                if not meet(a, q): _warn(f'intersect: nothing is left, the mesh is empty: part {i} and the first mesh have nothing in common; {apart(a, q)}'); return m
            _warn('intersect: nothing is left, the mesh is empty: no place lies in all parts at once; boxes ' + ', '.join(box(q) for q in [a, *o][:6]))
        else: _warn(f'{name}: nothing is left, the mesh is empty: the tools cover the whole of it; boxes {box(a)} and ' + ', '.join(box(q) for q in o[:6]))
        return m
    src = np.asarray(X.mesh_array(m, 'a.xen_cut_face')).astype(int); seen = np.bincount(src + 1, minlength=len(o) + 1) > 0
    if op == 'UNION':
        ce = np.asarray(X.mesh_array(m, 'l.edge_index')).astype(int); f = np.repeat(src, np.diff(_off(m))) + 1; k = np.argsort(ce, kind='stable'); e, f = ce[k], f[k]; same = np.flatnonzero((e[1:] == e[:-1]) & (f[1:] != f[:-1])); up = list(range(len(o) + 1))
        def top(i):
            while up[i] != i: i = up[i]
            return i
        for x, y in np.unique(np.stack([f[same], f[same + 1]], 1), axis=0).tolist(): up[top(x)] = top(y)
        L = [a, *o]; g = {}; [g.setdefault(top(i), []).append(i) for i in range(len(L)) if seen[i]]
        if len(g) > 1:
            main = max(g.values(), key=len); main = next((v for v in g.values() if 0 in v and len(v) == len(main)), main); far = [i for v in g.values() if v is not main for i in v]; i = far[0]; near = min(main, key=lambda j: (X.clearance(L[i], I, L[j], I) or (0,))[0]) if len(main) <= 64 else main[0]
            _warn(f'union: part {i} (counted from 0) does not meet the others' + (f', nor do {len(far) - 1} more' if len(far) > 1 else '') + f', so the result is in loose pieces; to part {near} {apart(L[near], L[i])}. Let the parts reach into each other')
        if not seen[1:].any(): _warn(f'union: nothing was added: every other part lies inside the first mesh; boxes {box(a)} and ' + ', '.join(box(q) for q in o[:4]))
    elif op == 'DIFFERENCE':
        gone = [i for i in range(1, len(o) + 1) if not seen[i] and not meet(a, o[i - 1])]
        if gone: i = gone[0]; _warn(f'{name}: {word} {i} of {len(o)} misses' + (f', and {len(gone) - 1} more' if len(gone) > 1 else '') + f': it takes nothing from the mesh; {apart(a, o[i - 1])}')
    elif op == 'INTERSECT' and seen[0] and not seen[1:].any(): _warn(f'intersect: nothing was taken away: the first mesh lies wholly inside the other parts; boxes {box(a)} and ' + ', '.join(box(q) for q in o[:4]))
    if r['open_edges'] and not r['open_operands']: raise Error(f"the boolean left {r['open_edges']} open edges; move the operands slightly apart or set tolerance, or use boolean_report to take the result as it is")
    small = min(float(np.ptp(verts(m), 0).max()) * 1e-4, _DETAIL[0] * .1); e = edges(m); v = verts(m); short = bool((np.linalg.norm(v[e[:, 0]] - v[e[:, 1]], axis=1) < small).any())  # sides of no length make faces of no area
    if r['uncertain']: _warn('the boolean could not tell inside from outside everywhere; look at the result (boolean_report tells more)')
    m = _mend(_sound(m, 0.0, small if short else 0.0), 'xen_cut_edge'); n = _rims(m)[1]
    if n and n > sum(_rims(q)[1] for q in [a, *o]): _warn(f'{name}: {n} edges are shared by more than two faces: the parts meet along an edge only, or lie almost in one place; let them overlap clearly or move them apart')
    return m
def boolean_report(a: Mesh, others: Mesh | Sequence[Mesh], op: str = 'DIFFERENCE', *, self_intersect: bool = False, tolerance: float | None = None) -> tuple[Mesh, dict]:
    """As `boolean`, with a report and no error: new_verts, cut_edges, merged_verts, merged_slivers, slivers, backward_tris, open_edges, non_manifold_edges, open_operands, self_crossing, uncertain (inside and outside contradicted each other: look at the result)."""
    o = [others] if isinstance(others, X.MeshData) else list(others); i = np.eye(4).tolist(); return X.boolean(a, [(m, i) for m in o], op, self_intersect, False, False, tolerance)
def cut(a: Mesh, *others: Mesh) -> Mesh: "`a` with the others cut away; a warning names a tool that misses."; return boolean(a, list(others), 'DIFFERENCE')
def union(a: Mesh, *others: Mesh) -> Mesh: "All of them as one closed skin; they may meet face to face. A warning names a part that touches no other."; return boolean(a, list(others), 'UNION')
def intersect(a: Mesh, *others: Mesh) -> Mesh: "What they have in common."; return boolean(a, list(others), 'INTERSECT')

def fuse(a: Mesh, *others: Mesh, radius: float, segments: int | None = None) -> Mesh:
    """All of them as one closed skin with a soft fillet of `radius` in every corner where they meet: a spout or a handle on a body, a boss on a plate.
    The fillet is as wide as asked however small the faces beside it are (where `bevel` would clamp). For a hollow thing fuse the solid outsides first,
    then `cut` the insides away, so that the wall keeps its thickness. Shaded smooth. Where the radius does not fit it comes out smaller, with a warning;
    where the fillet would run over a rounded or sharp rim of a part, or the parts meet at a very flat angle, there is an error: blend `xen3d.sdf` shapes there."""
    if not radius > 0: raise Error('fuse: the radius must be above 0; without a fillet use union')
    if not others: raise Error('fuse needs two meshes or more')
    for b in others: a = _fuse(a, b, float(radius), segments)
    return a
def _loops(mesh, which):
    "Closed chains of vertices along the edges."
    e = edges(mesh)[which]; to = {}
    for x, y in e.tolist(): to.setdefault(x, []).append(y); to.setdefault(y, []).append(x)
    out = []
    while to:
        s = next(iter(to)); l = [s]; at = s
        while to.get(at):
            n = to[at].pop(); to[n].remove(at); at = n
            if at == s: break
            l.append(at)
        [to.pop(k) for k in l if not to.get(k) and k in to]
        if at == s and len(l) > 2: out.append(l)
    return out
def _even(p, step, shift=0.0):
    "A closed line as points at an even distance, the first one `shift` steps on."
    q = np.concatenate([p, p[:1]]); s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]; n = max(int(math.ceil(s[-1] / step)), 8); t = (np.arange(n) + shift) / n * s[-1]; return np.stack([np.interp(t, s, q[:, i]) for i in range(3)], 1)
def _fuse(a, b, r, segments):
    u, rep = boolean_report(a, b, 'UNION'); seam = edges_named(u, 'xen_cut_edge') if any(n == 'xen_cut_edge' for n, _, _ in X.mesh_attributes(u)) else []
    if not len(seam): raise Error('fuse: the parts do not meet; let one reach into the other')
    P = verts(u).astype('f8'); size = float(np.ptp(P, axis=0).max()); trees = _Skin(a), _Skin(b); eps = size * 2e-4; E = edges(u)[np.asarray(seam)]
    on = {int(v): all(t(P[v])[2] <= eps for t in trees) for v in np.unique(E)}; seam = [e for e, (v, w) in zip(seam, E.tolist()) if on[v] and on[w]]  # an earlier cut left its mark too
    if not len(seam): raise Error('fuse: the parts do not meet; let one reach into the other')
    loops = _loops(u, seam); why = None
    if sum(map(len, loops)) != len(seam): raise Error('fuse: the line where the parts meet is not closed: they touch along a face or an edge. Let one reach clearly into the other')
    loops = [P[l] for l in loops]; plain = facts(u)['volume']
    ways = (.45, 0.0, 1, True), (.36, .5, 1, True), (.55, .25, 1, True), (.45, .3, .3, False), (.27, .3, 0, False)  # how far apart and from where on, how far onto the round surface, with skirts or without
    for q, tries in ((r, 5), (r * .75, 1), (r * .5, 1)):
        for step, shift, lift, skirts in ways[:tries]:
            try: m = _band(u, [_roll(l, trees, q, step, shift) for l in loops], q, segments, plain, lift, skirts)
            except Error as e: why = why or e; continue
            if q < r: import warnings; warnings.warn(f'fuse: a fillet of {r:g} does not fit everywhere between these parts; it came out with {q:g}', stacklevel=3)
            return m
    raise Error(str(why) + '; for such a place use a blend of distance fields instead: xen3d.sdf shapes, a.blend(b, radius), then .mesh()')
class _Skin:
    "The nearest place of a solid's surface to a point, the shading normal there and the distance; `flat` is then the face's own normal."
    def __init__(self, mesh):
        t = triangulate(smooth(mesh, 50)); k = np.linalg.norm(normals(t), axis=1) > .5; t = t if k.all() else delete_faces(t, ~k); self.t = X.BVHTree._of(t); self.p = verts(t).astype('f8')[np.asarray(X.mesh_array(t, 'l.vertex_index')).reshape(-1, 3)]; self.n = np.array(X.mesh_array(t, 'l.normal'), 'f8').reshape(-1, 3, 3)
        p, n = self.p, self.n; u, v = p[:, 1] - p[:, 0], p[:, 2] - p[:, 0]; x, y, z = (u * u).sum(1), (u * v).sum(1), (v * v).sum(1); k = np.maximum(x * z - y * y, 1e-40)[:, None]; F = normals(t).astype('f8')[:, None]
        self.g = np.stack([p[:, 0], (u * z[:, None] - v * y[:, None]) / k, (v * x[:, None] - u * y[:, None]) / k, n[:, 0], n[:, 1] - n[:, 0], n[:, 2] - n[:, 0]], 1).reshape(-1, 18).tolist(); self.level = ((n * F).sum(2).min(1) > .99998).tolist()
    def __call__(self, c):
        q, n, i, d = self.t.find_nearest(c); x, y, z = q; self.flat = np.array((n[0], n[1], n[2])); self.i = i; self.even = self.level[i]; a, b, e, ux, uy, uz, vx, vy, vz, nx, ny, nz, px, py, pz, qx, qy, qz = self.g[i]; a, b, e = x - a, y - b, z - e
        s = a * ux + b * uy + e * uz; t = a * vx + b * vy + e * vz; nx += px * s + qx * t; ny += py * s + qy * t; nz += pz * s + qz * t; k = 1 / max(math.sqrt(nx * nx + ny * ny + nz * nz), 1e-30); return np.array((x, y, z)), np.array((nx * k, ny * k, nz * k)), d
    def rise(self, c):
        "From a place on the surface to the round one that its shading stands for, and whether the face there is a flat one."
        q, _, _ = self(c); p, n = self.p[self.i], self.n[self.i]; k = np.linalg.solve(np.array([p[1] - p[0], p[2] - p[0], self.flat]).T, q - p[0]); w = 1 - k[0] - k[1], k[0], k[1]; return .5 * sum(f * ((x - q) @ m) * m for f, x, m in zip(w, p, n)), self.even
def _say(p): return '(' + ', '.join(f'{float(v):.4g}' for v in p) + ')'
def _spot(m, t):
    "The first place that a report of `lint` names, or None."
    for k in ('self_intersections_at', 'folded_faces_at', 'duplicate_faces_at', 'zero_area_faces_at'):
        if t.get(k): return verts(m)[faces(m)[int(np.ravel(t[k][0])[0])]].mean(0)
    for k in ('open_edges_at', 'non_manifold_edges_at', 'inconsistent_edges_at'):
        if t.get(k): return verts(m)[edges(m)[int(t[k][0])]].mean(0)
def _roll(l, trees, r, step, shift=0.0):
    "The path of a ball of radius r along a closed seam, touching both sides: per place the seam point, the ball's middle, where it touches and the directions from there to the middle."
    def near(t, c):  # as if the surface were as round as it is shaded: the place whose shading normal points at c
        q, n, d = t(c); v = c - q; k = math.sqrt(v @ v); s = 1.0 if v @ t.flat >= 0 else -1.0
        if k < r * 1e-4: return q, 0.0, n
        g = v * s / k; q0 = q; off = v - n * (v @ n); w = math.sqrt(off @ off) / k
        if w < 1e-3 or w > .8: return q, k * s, g
        f = .3
        for _ in range(12):
            y, ny, _ = t(q + off * f); vy = c - y; ky = math.sqrt(vy @ vy); oy = vy - ny * (vy @ ny); wy = math.sqrt(oy @ oy) / ky
            if wy < w: a, e = float(off @ off), float(oy @ off); q, off, k, w = y, oy, ky, wy; f = min(max(f * a / max(a - e, a * .1), .02), 2.0)
            else: f *= .4
            if w < 1e-3: break
        return (q, k * s, (c - q) * s / k) if w < .02 else (q0, math.sqrt(v @ v) * s, g)
    ta, tb = trees; unit = lambda v: v / max(float(np.linalg.norm(v)), 1e-30)
    def rest(x, t, c=None):
        na, nb = near(ta, x)[2], near(tb, x)[2]; best = None
        if c is None: c = x + (na + nb) * r / max(1 + na @ nb, .2)
        for g in range(60):  # on facets the ball can swing between two places: smaller and smaller steps, and the best place counts
            (qa, da, ga), (qb, db, gb) = near(ta, c), near(tb, c); e = max(abs(da - r), abs(db - r))
            if best is None or e < best[0]: best = e, c, qa, qb, ga, gb
            s = np.linalg.pinv(np.stack([ga, gb, t]), rcond=1e-3) @ np.array([r - da, r - db, (x - c) @ t]); w = float(np.linalg.norm(s)); c = c + s * min(1, r / max(w, 1e-30)) * (1 if g < 12 else .5 if g < 30 else .25)
            if w < r * 1e-5 or (g > 14 and best[0] > r * .3): break
        if best[0] > r * .03: raise Error(f'fuse: a fillet of {r:g} does not fit near {tuple(x.round(4).tolist())}: the corner there is too narrow or the parts too small; take a smaller radius')
        return (x, *best[1:], t)
    p = _even(l, r * step, shift); n = len(p); o = [rest(p[i], unit(p[(i + 1) % n] - p[i - 1])) for i in range(n)]
    for _ in range(3):  # a place that leaps out of the line, though those beside it agree
        d = [min(o[i - 1][k] @ o[(i + 1) % len(o)][k] - max(o[i][k] @ o[i - 1][k], o[i][k] @ o[(i + 1) % len(o)][k]) for k in (j,)) for j in (4, 5) for i in range(len(o))]; n = len(o); d = [max(d[i], d[i + n]) for i in range(n)]
        o = [z for i, z in enumerate(o) if not (d[i] > 2e-3 and d[i] >= max(d[i - 1], d[(i + 1) % n]))]
        if len(o) == n: break
    for _ in range(5):  # closer together where the seam or a side turns
        out = []; more = False
        for s, z in zip(o, o[1:] + o[:1]):
            out.append(s)
            turn = min(s[4] @ z[4], s[5] @ z[5]); far = max(np.linalg.norm(z[2] - s[2]), np.linalg.norm(z[3] - s[3]))
            if turn < .965 or (turn < .998 and far * math.acos(max(turn, -1)) / 8 > _DETAIL[0] * _DETAIL[1]) or np.linalg.norm(z[1] - s[1]) > r * step * 2: out.append(rest((s[0] + z[0]) / 2, unit(s[6] + z[6]))); more = True
        o = out
        if not more: break
        if len(o) > n * 4 + 64: raise Error(f'fuse: a fillet of {r:g} does not fit: beside a sharp edge of the parts, near {_say(o[-1][0])}, the ball leaps; move the parts apart from that edge or take a smaller radius')
    x, c, qa, qb, na, nb, t = (np.array(k) for k in zip(*o)); f = np.roll(t, -1, 0) + t; lim = r * -.02
    for k in (c, qa, qb):
        back = ((np.roll(k, -1, 0) - k) * f).sum(1)
        if (back < lim).any(): raise Error(f'fuse: a fillet of {r:g} does not fit: near {_say(x[int(back.argmin())])} the ball would turn back on itself; take a smaller radius, or move the parts so that the seam turns less sharply there')
    return x, c, qa, qb, na, nb, ta, tb
_BAND = '_xen_band'
def _band(u, rolls, r, segments, plain, lift, skirts):
    """The union with the corner along each seam cut out as far as the ball touches, and the gap closed by a band of quads that follows the ball. The lines where it
    touches lie on the round surfaces that the parts' shading stands for; there the facets round about give way to a skirt of triangles from their outline to that line."""
    no = lambda s, at=None: Error(f'fuse: a fillet of {r:g} does not fit: {s}' + (f', near {_say(at)}' if at is not None else '') + '; move the parts a little, or take a smaller radius if an edge, a rim or a hole of theirs is beside that place'); fine = _DETAIL[1] <= 2; tools = []
    for x, c, qa, qb, na, nb, ta, tb in rolls:
        d = na + nb; low = x - d * r * .12 / np.maximum((d * d).sum(1) / 2, .06)[:, None]
        def under(q, n, t):  # straight below the surface, and along it only where it is hollow
            o = []
            for f in (.25, .5, .75):
                row = []
                for a, b in zip(q - n * r * .12, low):
                    z = a + (b - a) * f; p, k, w = t(z); row.append(z if (z - p) @ t.flat < 0 and w > r * .05 else p - k * r * .12)
                o.append(np.array(row))
            return o
        g = outward(loft(list(np.stack([qa + na * r * .3, qa - na * r * .12, *under(qa, na, ta), low, *under(qb, nb, tb)[::-1], qb - nb * r * .12, qb + nb * r * .3], 1)), cyclic=True, caps=False)); tools.append(g)
    m = boolean_report(u, tools, 'DIFFERENCE', self_intersect=True)[0]; m = delete_faces(m, np.asarray(X.mesh_array(m, 'a.xen_cut_face')) >= 0); P = verts(m).astype('f8'); n0 = n = len(P); le, corner = (np.asarray(X.mesh_array(m, k)).astype(int) for k in ('l.edge_index', 'l.vertex_index')); use = np.bincount(le, minlength=X.mesh_counts(m)[1]); rim = np.flatnonzero(use == 1); loops = _loops(m, rim); touch = 'beside the seam it would touch another edge of the parts'
    if (use > 2).any() or sum(map(len, loops)) != len(rim) or len(loops) != 2 * len(rolls):
        k = np.unique(edges(m)[use != 2]); d = np.min([np.linalg.norm(P[k][None] - z[::max(len(z) // 200, 1), None], axis=2).min(0) for roll in rolls for z in roll[2:4]], 0) if len(k) else None; raise no(touch, None if d is None else P[k[int(d.argmax())]])
    face = np.repeat(np.arange(len(_off(m)) - 1), np.diff(_off(m))); even = np.zeros(n0, bool); names = X.mesh_uvs(m)[0]; uv = [uvs(m, k).astype('f8') for k in names]; slot = np.asarray(X.mesh_array(m, 'p.material_index')); gone = np.zeros(len(slot), bool); pull = {}; V, F, kind, mat, UV = [], [], [], [], [[] for _ in names]
    rise = [[np.array(k) for k in zip(*[t.rise(q) for q in p])] for x, c, qa, qb, na, nb, ta, tb in rolls for p, t in ((qa, ta), (qb, tb))]; lift *= min(1, r * .15 / max(max(float(np.linalg.norm(k, axis=1).max()) for k, _ in rise), 1e-30)); look = X.BVHTree._of(m), le, corner, face
    for g, (x, c, qa, qb, na, nb, ta, tb) in enumerate(rolls):
        N = len(x); chain = []
        for z, q in enumerate((qa, qb)):
            up, flat = rise[2 * g + z]; l = np.array(loops[min(range(len(loops)), key=lambda k: np.linalg.norm(P[loops[k]] - q[0], axis=1).min())]); D = np.linalg.norm(P[l][None] - q[:, None], axis=2); at = D.argmin(1); L = len(l)
            if D.min(1).max() > r * .02: raise no(touch, q[int(D.min(1).argmax())])
            if ((np.roll(at, -1) - at) % L).sum() != L: l = l[::-1]; at = L - 1 - at
            gap = (np.roll(at, -1) - at) % L; ids = l[at]
            if gap.sum() != L: raise no('the line where the ball touches crosses itself', q[int(gap.argmax())])
            even[ids[flat]] = True; skirt = _skirt(m, look, l, ids, q, q + up * lift, r, z and tb or ta, uv, slot) if skirts and not flat.any() and gap.min() else None; P[ids] = q + up * lift; e = []
            if skirt: gone[skirt[0]] = True; F += skirt[1]; kind += [0] * len(skirt[1]); mat += [skirt[2]] * len(skirt[1]); [k.append(w) for k, w in zip(UV, skirt[3])]
            for i in range(N):  # the line from each place to the next; what lies too close to a place is pulled into it, the rest put straight
                line = [int(l[(at[i] + j) % L]) for j in range(gap[i] + 1)]; a, b = P[line[0]], P[line[-1]]; d = b - a; k = max(float(d @ d), 1e-30); keep, last = [(line[0], 0.0)], 0.0
                for v in [] if skirt else line[1:-1]:
                    f = float((P[v] - a) @ d) / k
                    if f - last > .12 and f < .88: keep.append((v, f)); last = f; P[v] = a + d * f
                    else: pull[v] = keep[-1][0] if f < .88 else line[-1]
                e.append(keep + [(line[-1], 1.0)] if gap[i] else keep)
            chain.append((ids, e))
        (ia, ea), (ib, eb) = chain; ca, cb = P[ia] + na * r, P[ib] + nb * r; w = np.arccos(np.clip((na * nb).sum(1), -1, 1)); s = np.maximum(np.sin(w), 1e-6)[:, None]; W = float(w.max()); edge = min(.07 / max(W, 1e-3), .15)  # a narrow row at each side carries the direction of the sides
        seg = max(segments or max(_steps(r, W, .012), int(math.ceil(W / (.36 if fine else .5)))), 2); k = np.r_[edge, np.linspace(edge, 1 - edge, seg + 1)[1:-1], 1 - edge] if fine else np.linspace(0, 1, seg + 1)[1:-1]
        V += [ca * (1 - f) + cb * f - (na * np.sin((1 - f) * w)[:, None] + nb * np.sin(f * w)[:, None]) / s * r for f in k]; base = n; R = len(k); n += N * R; along = np.r_[0, np.cumsum(np.linalg.norm(np.roll(x, -1, 0) - x, axis=1))]; t = np.r_[k, 0, 1] * float(np.median(w)) * r
        A = lambda i, d, j: (base + j * N + (i + d) % N, along[i + d], t[j]); B = lambda i, e, j: [(v, along[i] + (along[i + 1] - along[i]) * f, t[j]) for v, f in e]
        def side(i, e, j):  # between a loop and the band's first row
            p, q, k = A(i, 0, j), A(i, 1, j), len(e) // 2; return [[p, *e, q]] if len(e) < 3 else [[p, e[z], e[z + 1]] for z in range(k)] + [[p, e[k], q]] + [[q, e[z], e[z + 1]] for z in range(k, len(e) - 1)]
        fs = []; turn = 0.0
        for i in range(N): a, b = side(i, B(i, ea[i], R), 0), side(i, B(i, eb[i], R + 1), R - 1); fs += [z[::-1] for z in a] + [[A(i, 0, j + 1), A(i, 1, j + 1), A(i, 1, j), A(i, 0, j)] for j in range(R - 1)] + b; kind += [2] * len(a) + [1] * (R - 1) + [2] * len(b)
        Q = np.concatenate([P, *V])
        for f in fs: z = Q[[k[0] for k in f]]; turn += np.cross(z[1] - z[0], z[2] - z[0]) @ (c[0] - z[0]) if f[0][1] <= along[1] and f[1][1] <= along[1] else 0
        fs = [z[::-1] for z in fs] if turn < 0 else fs; F += [[k[0] for k in z] for z in fs]; mat += [int(np.bincount(slot[face[np.isin(corner, ia)]]).argmax())] * len(fs); [k.append(np.array([w[1:] for z in fs for w in z])) for k in UV]
    X.mesh_assign(m, 'v.co', P.astype('f4').ravel()); W = np.concatenate([P, *V]); used = sorted({v for f in F for v in f}); pos = {v: i for i, v in enumerate(used)}; band = from_arrays(W[used], [[pos[v] for v in f] for f in F]); goal = list(range(n0)) + [v if v < n0 else n0 + i for i, v in enumerate(used)]; kind = np.array(kind, 'i4')
    for v, w in pull.items(): goal[v] = w
    def put(q, name, type_, dom, val):
        if not any(k == name for k, _, _ in X.mesh_attributes(q)): X.mesh_add_attribute(q, name, type_, dom, True)
        X.mesh_assign(q, 'a.' + name, val)
    k = np.array(X.mesh_array(m, 'a.' + _STRENGTH)) if _marked(m) else np.zeros(len(slot), 'i4'); k[face[even[corner]]] = 16384; put(m, _STRENGTH, 'INT', 'FACE', k)  # flat faces and the narrow rows set the normals
    put(band, _STRENGTH, 'INT', 'FACE', np.array([0, -16384, 16384 if fine else -16384], 'i4')[kind]); put(band, _BAND, 'INT', 'FACE', kind); X.mesh_assign(band, 'p.material_index', np.array(mat, 'i4')); [put(band, k, 'FLOAT2', 'CORNER', np.concatenate(w).astype('f4').ravel()) for k, w in zip(names, UV)]
    put(m, _BAND, 'INT', 'FACE', -gone.astype('i4')); m = join([m, band]); m = _op(m, 'weld_verts', target=goal); k = np.asarray(X.mesh_array(m, 'a.' + _BAND)) < 0; m = _sound(delete_faces(m, k) if k.any() else m); t = json.loads(X.lint(m))
    if not t['closed'] or t['problems'] or X.shared_diagonals(m) or not t['volume'] > plain: raise no('the band would run into the parts', _spot(m, t))
    def steps(q): k = np.asarray(X.mesh_array(q, 'l.edge_index')).astype(int); e = np.zeros(X.mesh_counts(q)[1], bool); e[k[np.repeat(np.asarray(X.mesh_array(q, 'a.' + _BAND)) > 0, 3)]] = True; return e & (np.abs(edge_angles(q)) > 40), k
    q = triangulate(m); e = steps(q)[0]
    if e.any(): raise no('beside the seam lies a sharp edge', verts(q)[edges(q)[int(e.argmax())]].mean(0))
    for _ in range(3):  # a file divides bent faces along another line; where that makes a step, the better line is put in here
        q = copy(m); X.mesh_add_attribute(q, '_xen_from', 'INT', 'FACE', True); X.mesh_assign(q, 'a._xen_from', np.arange(X.mesh_counts(q)[2], dtype='i4')); q = _op(q, 'triangulate', quad_method='FIXED', ngon_method='EAR_CLIP'); e, k = steps(q); at = np.unique(np.asarray(X.mesh_array(q, 'a._xen_from'))[np.flatnonzero(e[k]) // 3]); at = at[np.diff(_off(m))[at] > 3]
        if not len(at): break
        m = _op(m, 'triangulate', faces=at.tolist())
    t = json.loads(X.lint(m))
    if e.any() or t['problems'] or not t['closed'] or X.shared_diagonals(m): raise no('beside the seam lies a sharp edge', verts(q)[edges(q)[int(e.argmax())]].mean(0) if e.any() else _spot(m, t))
    X.mesh_remove_attribute(m, _BAND); X.mesh_remove_attribute(m, 'xen_cut_edge'); return smooth(m, 40)
def _skirt(m, look, l, ids, q, to, r, skin, uv, slot):
    """The faces of a round side near the line l go, and triangles take their place from their outline to the line's points `ids`, now at `to`: (faces, triangles, slot, UVs); None where
    hard edges, flat faces or another outline than a single loop stand against it."""
    tree, le, corner, face = look; mid = np.concatenate([q, (q + np.roll(q, -1, 0)) / 2]); far = float(np.linalg.norm(np.roll(q, -1, 0) - q, axis=1).mean()) * .5; far = max(far, 3 * float(np.linalg.norm(to - q, axis=1).max())); near = {h[2] for p in mid for h in tree.find_nearest_range(p, far)} | set(face[np.isin(corner, l)].tolist()); near = np.array(sorted(near)); inn = np.zeros(len(slot), bool); inn[near] = True; k = inn[face]
    count = np.bincount(le[k], minlength=le.max() + 1); own = np.zeros(corner.max() + 1, bool); own[l] = True; E = edges(m); open_ = np.bincount(le, minlength=len(count)) == 1; out = np.flatnonzero((count == 1) & ~open_); g = np.abs(edge_angles(m)); O = _loops(m, out)
    if len(np.unique(slot[near])) > 1 or len(O) != 1 or len(O[0]) != len(out) or (g[count == 2] > 50).any() or own[E[out]].any() or not own[E[(count == 1) & open_]].all(): return None
    P = verts(m).astype('f8'); o = np.array(O[0]); A, B = to, P[o]; na, nb = (np.array([skin(p)[1] for p in k]) for k in (q, B)); D = np.linalg.norm(A[:, None] - B[None], axis=2); i, j = np.unravel_index(D.argmin(), D.shape); a = np.roll(np.arange(len(A)), -i); b = np.roll(np.arange(len(o)), -j); best = None
    def cost(p, q, s, n, up):  # short edges, and facing the way the surface does
        c = np.cross(q - p, s - p); k = np.linalg.norm(c, axis=-1); f = up * (c * n).sum(-1) / np.maximum(k * np.linalg.norm(n, axis=-1), 1e-30); return np.linalg.norm(q - s, axis=-1) + np.linalg.norm(p - s, axis=-1) + (np.linalg.norm(q - s, axis=-1) + r) * (1 - f) * 40
    for w, up in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        bb = b if w > 0 else np.r_[b[:1], b[:0:-1]]; I, J = np.r_[a, a[:1]], np.r_[bb, bb[:1]]; na_, nb_ = na[I], nb[J]; a_, b_ = A[I], B[J]
        ca = cost(a_[:-1, None], a_[1:, None], b_[None], na_[:-1, None] + na_[1:, None] + nb_[None], up).tolist(); cb = cost(b_[None, 1:], b_[None, :-1], a_[:, None], nb_[None, :-1] + nb_[None, 1:] + na_[:, None], up).tolist(); n, k = len(a), len(b); T = [[0.0] * (k + 1) for _ in range(n + 1)]; S = [[0] * (k + 1) for _ in range(n + 1)]
        for i in range(n + 1):
            for j in range(k + 1):
                if i or j: x = T[i - 1][j] + ca[i - 1][j] if i else 1e30; y = T[i][j - 1] + cb[i][j - 1] if j else 1e30; T[i][j], S[i][j] = (x, 1) if x <= y else (y, 0)
        if best is None or T[n][k] < best[0]: best = T[n][k], S, I, J
    _, S, I, J = best; i, j = len(a), len(b); tri = []
    while i or j:
        if S[i][j]: tri.append((int(ids[I[i - 1]]), int(ids[I[i]]), int(o[J[j]]))); i -= 1
        else: tri.append((int(o[J[j]]), int(o[J[j - 1]]), int(ids[I[i]]))); j -= 1
    W = dict(zip(o.tolist(), B)); W.update(zip(ids.tolist(), A)); N = dict(zip(o.tolist(), nb)); N.update(zip(ids.tolist(), na)); s = sum(np.cross(W[y] - W[x], W[z] - W[x]) @ (N[x] + N[y] + N[z]) for x, y, z in tri); tri = tri if s > 0 else [t[::-1] for t in tri]; U = []
    z_ = inn[face]
    for w in uv:  # a corner beside a UV seam has two places: the one near the other corners counts
        at = {}; [at.setdefault(v, []).append(p) for v, p in zip(corner[z_].tolist(), w[z_])]; jump = max((p - v[0] for v in at.values() for p in v), key=lambda d: d @ d); row = []
        for t in tri:
            z = at[t[0]][0]
            for v in t: c = [p + jump * f for p in at[v] for f in (0, 1, -1)]; row.append(min(c, key=lambda p: (p - z) @ (p - z)))
        U.append(np.array(row))
    return near, [list(t) for t in tri], int(slot[near[0]]), U
def _sound(m, d=0.0, short=0.0):
    """A boolean's result without what trips up a triangulation: edges shorter than `short`, vertices between two faces only that lie within `d` of a straight
    line, and with faces beside each other as triangles where both would else be cut along the same line, which leaves the exported file open. Whatever would harm the mesh is left out."""
    bad = lambda q: X.defects(q)[:8]; first, had = m, []; f0 = facts(m); slack = 1e-6 * f0['area'] ** 1.5 + max(d, short) * f0['area'] * .1; wide = 1e-4 + 20 * max(d, short) / max(f0['area'] ** .5, 1e-30)
    same = lambda q: (lambda f: abs(f['volume'] - f0['volume']) <= slack and abs(f['area'] - f0['area']) <= wide * f0['area'])(facts(q))  # cleaning must not change the shape
    def step(q, name, **k):
        try: n = _op(q, name, **k)
        except (Error, RuntimeError, ValueError): return q
        if n is q or not same(n): return q
        if not had: had.extend(bad(first))
        return n if all(y <= x for x, y in zip(had, bad(n))) else q
    folds = lambda q: len(X.folds(q))
    def lone(q):
        "Vertices with two edges, their neighbours and how far they lie off the line between these."
        e = edges(q); n = X.mesh_counts(q)[0]; v = np.concatenate([e[:, 0], e[:, 1]]); w = np.concatenate([e[:, 1], e[:, 0]]); o = np.argsort(v, kind='stable'); c = np.bincount(v, minlength=n); at = np.r_[0, np.cumsum(c)[:-1]]; k = np.flatnonzero(c == 2); a, b = w[o[at[k]]], w[o[at[k] + 1]]
        P = verts(q).astype('f8'); u = P[b] - P[a]; l = np.maximum(np.linalg.norm(u, axis=1), 1e-30); return k, a, b, np.linalg.norm(np.cross(P[k] - P[a], u), axis=1) / l, l
    if short > 0:
        for f in (1, .5, .2):
            n = step(m, 'dissolve_degenerate', dist=short * f, edges=list(range(X.mesh_counts(m)[1])))
            if n is not m: m = n; break
    for _ in range(4):
        k, a, b, off, l = lone(m); size = np.zeros(X.mesh_counts(m)[0], int) + 99; lv = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int); np.minimum.at(size, lv, np.repeat(np.diff(_off(m)), np.diff(_off(m)))); take, near = [], set()
        for v, x, y, f in zip(k.tolist(), a.tolist(), b.tolist(), (off <= np.maximum(d, l * 1e-5)).tolist()):
            if f and size[v] > 3 and x not in near and y not in near and v not in near: take.append(v); near |= {v, x, y}
        if not take: break
        n = step(m, 'dissolve_verts', verts=take)
        if n is m: break
        m = n
    if X.shared_diagonals(m):  # by itself first all at once, then one after the other
        n = step(m, 'triangulate', faces=X.shared_diagonals(m)); m = n
        for _ in range(60):
            f = X.shared_diagonals(m)
            if not f: break
            for g in f[:12]:
                n = next((n for n in (step(m, 'triangulate', faces=[g]), step(m, 'poke', faces=[g])) if n is not m and len(X.shared_diagonals(n)) < len(f)), None)
                if n is not None: m = n; break
            else: break
    o = _off(m); c = np.diff(o); many = np.flatnonzero(c > 4)
    if len(many):  # a bent face of many sides: the next cut could split it another way, into triangles that cross
        P = verts(m).astype('f8'); lv = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int); lim = float(np.ptp(P, axis=0).max()) * 1e-6; bent = []
        for f in many.tolist():
            q = P[lv[o[f]:o[f + 1]]]; q = q - q.mean(0)
            if np.linalg.svd(q, compute_uv=False)[-1] > lim: bent.append(f)
        if bent: n = step(m, 'triangulate', faces=bent); m = n if len(X.shared_diagonals(n)) <= len(X.shared_diagonals(m)) and folds(n) <= folds(m) else m
    def unfold(q):
        "Without one of the tiny faces that lie folded over a neighbour: its shortest edge goes."
        r = X.folds(q); F = faces(q); P = verts(q)
        for f in r[:6]:
            v = F[f]; l = np.linalg.norm(P[v] - P[np.roll(v, -1)], axis=1)
            for g in ([f], [i for i, w in enumerate(F) if len(w) > 3 and not set(v).isdisjoint(w)]):
                n = step(q, 'triangulate', faces=g) if g else q
                if n is not q and folds(n) < len(r) and len(X.shared_diagonals(n)) <= len(X.shared_diagonals(q)): return n
            for i in np.argsort(l)[:2].tolist():
                for x, y in ((v[i], v[(i + 1) % len(v)]), (v[(i + 1) % len(v)], v[i])):
                    t = np.arange(len(P)); t[x] = y; n = step(q, 'weld_verts', target=t.tolist())
                    if n is not q and folds(n) < len(r) and len(X.shared_diagonals(n)) <= len(X.shared_diagonals(q)): return n
        return q
    for _ in range(12):
        n = unfold(m) if folds(m) else m
        if n is m: break
        m = n
    def filed(q):
        "How many triangles come out folded or backward when a file divides the faces, which it does along other lines than `triangulate`, and the faces to blame."
        c = copy(q); X.mesh_add_attribute(c, '_xen_from', 'INT', 'FACE', True); X.mesh_assign(c, 'a._xen_from', np.arange(X.mesh_counts(c)[2], dtype='i4')); at, n, N = set(), 0, normals(q)
        for way in ('BEAUTY', 'EAR_CLIP'):
            t = _op(c, 'triangulate', quad_method='FIXED', ngon_method=way); f = np.asarray(X.mesh_array(t, 'a._xen_from')); back = (normals(t) * N[f]).sum(1) < 0; k = X.folds(t); n += len(k) + int(back.sum()); at |= set(f[back].tolist())
            if k: o, lv = _off(t), np.asarray(X.mesh_array(t, 'l.vertex_index')).astype(int); v = np.isin(lv, np.concatenate([lv[o[g]:o[g + 1]] for g in k])); at |= set(f[np.unique(np.repeat(np.arange(len(o) - 1), np.diff(o))[v])].tolist())
        c = np.diff(_off(q)); return n, [g for g in at if c[g] > 3]
    n, at = filed(m)
    for _ in range(3):  # there the better line is put in here
        q = step(m, 'triangulate', faces=at) if at else m
        if q is m or folds(q) > folds(m) or len(X.shared_diagonals(q)) > len(X.shared_diagonals(m)): break
        k, at = filed(q)
        if k >= n: break
        m, n = q, k
    return _apart(m)
def drill(mesh: Mesh, points: Points, radius: float, *, direction: Sequence[float] = (0, 0, -1), depth: float | None = None, sink: float | None = None, segments: int | None = None) -> Mesh:
    """Round holes at points on the surface, along `direction` (into the material): right through, or `depth` deep. `sink` is the radius of a countersink for a
    screw head, 45 degrees steep; a warning says so where it goes right through a thin part. All holes are cut at once."""
    d = np.asarray(direction, 'f8'); d = d / np.linalg.norm(d); p = np.asarray(points, 'f8').reshape(-1, 3); v = verts(mesh); far = float(np.linalg.norm(np.ptp(v, 0))) * 1.1; L = far if depth is None else float(depth); up = far * .01 if depth is None else min(far * .01, L * .2)
    if sink is not None and sink <= radius: raise Error('drill: the countersink must be wider than the hole')
    s = [(0, -L), (radius, -L), (radius, up)] if sink is None else [(0, -L), (radius, -L), (radius, radius - sink), (sink + up, up)]; tool = outward(revolve(s + [(0, up)], segments=segments or _steps(sink or radius)))
    if sink is not None and len(v):
        tree = X.BVHTree._of(mesh)
        for q in p:
            h = tree.ray_cast((q + d * far * 1e-4).tolist(), d.tolist())
            if h[0] is not None and h[3] + far * 1e-4 <= sink - radius: _warn(f'drill: the countersink at {_say(q)} is {sink - radius:.4g} deep, but the part only {h[3] + far * 1e-4:.4g} thick there, so it goes right through and the hole gets wider than {radius:g}; at most sink={radius + (h[3] + far * 1e-4) * .8:.4g} fits'); break
    return smooth(_boolean('drill', mesh, [place(tool, q, z=-d) for q in p], 'DIFFERENCE'), 35)


# ---- edges ----
def edge_angles(mesh: Mesh) -> np.ndarray:
    """Angle between the faces of each edge in degrees, 0 for flat, positive outward corners, negative inward ones; NaN where an edge does not have two faces."""
    ne = X.mesh_counts(mesh)[1]; o = _off(mesh); ce = np.asarray(X.mesh_array(mesh, 'l.edge_index')); cv = np.asarray(X.mesh_array(mesh, 'l.vertex_index')); f = np.repeat(np.arange(len(o) - 1), np.diff(o)); s = np.argsort(ce, kind='stable'); n = np.bincount(ce, minlength=ne); st = np.concatenate([[0], np.cumsum(n)[:-1]]); two = np.flatnonzero(n == 2); a, b = s[st[two]], s[st[two] + 1]; N = normals(mesh).astype('f8'); P = verts(mesh).astype('f8'); E = edges(mesh)[two]
    d = P[E[:, 1]] - P[E[:, 0]]; d = np.where((cv[a] == E[:, 0])[:, None], d, -d); x = np.cross(N[f[a]], N[f[b]]); out = np.full(ne, np.nan); out[two] = np.degrees(np.arctan2(np.linalg.norm(x, axis=1), (N[f[a]] * N[f[b]]).sum(1))) * np.where((x * d).sum(1) >= 0, 1, -1); return out
def edges_where(mesh: Mesh, *, angle: float | None = None, concave: bool | None = None, inside: Sequence[Sequence[float]] | None = None, direction: Sequence[float] | None = None, test: Callable[[np.ndarray, np.ndarray], np.ndarray] | None = None) -> np.ndarray:
    """Indices of edges that meet all conditions: sharper than `angle` degrees (by .05, so that rounding never decides about sides that meet at just that angle); `concave` inward (True) or outward (False) corners;
    both ends `inside` a (min, max) box; along `direction`; `test(ends_a, ends_b) -> mask`."""
    e = edges(mesh); p = verts(mesh); a, b = p[e[:, 0]], p[e[:, 1]]; k = np.ones(len(e), bool)
    if angle is not None or concave is not None:
        g = edge_angles(mesh)
        with np.errstate(invalid='ignore'): k &= np.abs(g) > (1.0 if angle is None else angle) + .05; k &= True if concave is None else (g < 0) == concave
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
    """Rounds edges. `width` is the distance from the edge on each face; `profile` 0.5 is round, 1 keeps the corner. Flat leftovers beside the edges, such as the grid
    of a plate, give way, and a closed seam on finely divided or bent surfaces is rounded by a ball, so the width is reached all along. Where it does not fit,
    `clamp` 'local' narrows that whole run of edges evenly and a warning tells the width that fits and the place; True narrows all edges as Blender does, False lets them cross.
    A result with holes, folds or crossings that were not there before is never returned with 'local': an Error names the width that holds. The rounded edges lose their mark "xen_cut_edge", so that a later cut and bevel leave them alone."""
    e = np.unique(_edges(mesh, which))
    if not len(e): raise Error('bevel was given no edges')
    if not (width > 0 and math.isfinite(width)): raise Error(f'bevel: the width is {width}; it must be above 0')
    k = dict(width=float(width), segments=int(segments), profile=float(profile), offset_type=offset_type, material=material, harden_normals=harden_normals, mark_seam=mark_seam, miter_outer=miter_outer, miter_inner=miter_inner)
    m = _unmark(mesh, e); before = len(X.self_crossings(mesh))
    if clamp != 'local':
        r = X.bevel(m, e.tolist(), dict(k, use_clamp_overlap=bool(clamp), clamp_local=False))
        if len(X.self_crossings(r)) > before: _warn(f'bevel: faces cross after a bevel of {width:g}: it is wider than the material beside the edges; take a smaller width or clamp=\'local\'')
        return r
    r, said = _bevel_all(m, e, k, before); r = _apart(r); why = _worse(mesh, r)
    if why:
        for t in (.7, .5, .35, .25, .15, .1, .05):
            try: q, w = _bevel_all(m, e, dict(k, width=width * t), before); q = _apart(q)
            except Error: continue
            if not w and not _worse(mesh, q): fit = f'width={width * t:.3g} holds'; break
        else: fit = 'no width down to a twentieth of it holds: the faces beside these edges are too narrow. For a soft joint between parts use m.fuse or a smooth union of m.sdf in place of the union and the bevel'
        raise Error(f'bevel: a width of {width:g} breaks the mesh ({why}); {fit}')
    if said: _warn(said)
    v = verts(r); E = edges(r); short = min(float(np.ptp(v, 0).max()) * 1e-4, width * .02)
    if len(E) and np.linalg.norm(v[E[:, 0]] - v[E[:, 1]], axis=1).min() < short:  # crumbs that rounding to f32 turns over somewhere else
        q = _sound(r, 0.0, short)
        if not _worse(r, q): r = q
    return r
def _apart(m):
    """The mesh with triangles in place of neighbouring faces that a file would divide along the same line, which leaves that edge with more than two faces there
    although the mesh is sound; `triangulate` finds other lines. For what goes into a file: only the place where a part ends up decides how its faces are divided."""
    for _ in range(4):
        f = X.shared_diagonals(m)
        if not f: break
        try: n = _op(m, 'triangulate', faces=list(f))
        except (Error, RuntimeError, ValueError): break
        if len(X.shared_diagonals(n)) >= len(f) or _rims(n) != _rims(m) or len(X.folds(n)) > len(X.folds(m)): break
        m = n
    return m
def _worse(a, b):
    "What the lint finds in `b` and not, or less of, in `a`; empty if nothing."
    x, y = json.loads(X.lint(a)), json.loads(X.lint(b)); p, q = triangulate(a), triangulate(b); i, j = X.defects(p), X.defects(q)  # as the file will have it
    for n, k in (('open_edges', 0), ('non_manifold_edges', 1), ('zero_area_faces', 5)): x[n], y[n] = max(x.get(n, 0), i[k]), max(y.get(n, 0), j[k])
    x['non_manifold_edges'] += len(X.shared_diagonals(a)); y['non_manifold_edges'] += len(X.shared_diagonals(b))
    x['back'], y['back'] = _turned_back(p), _turned_back(q); return ', '.join(f'{y[n]} {t}' for n, t in (('open_edges', 'open edges'), ('non_manifold_edges', 'edges shared by more than two faces'), ('inconsistent_edges', 'edges between faces that look opposite ways'), ('self_intersections', 'pairs of faces that cross'), ('duplicate_faces', 'double faces'), ('zero_area_faces', 'faces without area'), ('folded_faces', 'faces folded back'), ('inverted_shells', 'pieces inside out'), ('back', 'edges that turn back')) if y.get(n, 0) > x.get(n, 0))
def _bevel_all(m, e, k, before):
    "The bevel with clamp 'local' and the warning that belongs to it."
    width, segments, profile, offset_type = (k[n] for n in ('width', 'segments', 'profile', 'offset_type'))
    ridge = _ridges(m, e)
    if len(ridge):  # tools that overlap: first their outline on the surface, then the ridges between them, where these have room
        r, said = _bevel_all(name_edges(m, '__ridge', ridge), np.setdiff1d(e, ridge), k, before); e = edges_named(r, '__ridge'); done = 0.0
        for t in (1, .6, .35, .2) if len(e) else ():
            q, b = _bevel(r, e, None, dict(k, width=width * t), len(X.self_crossings(r)))
            if not b and not _worse(r, q): r = q; done = width * t; break
        if '__ridge' in [n for n, _, _ in X.mesh_attributes(r)]: X.mesh_remove_attribute(r, '__ridge')
        if len(e) and done < width: said = (said + '. ' if said else 'bevel: ') + f'The ridges where the tools meet each other ' + (f'came out {done:.3g} wide' if done else 'stay sharp: they have no room for it')
        return r, said
    r, bad = _bevel(m, e, None, k, before); clean = lambda q, b: q is not None and not b and _turned_back(q) <= _turned_back(m)
    if clean(r, bad): return r, ''
    if not bad: bad = list(range(len(_runs(m, e))))  # it left folds, nobody knows where: each run by itself
    n, f = _clear_flat(m, e, width)  # flat leftovers beside the edges out of the way
    if n is not None:
        q, b = _bevel(n, f, None, k, before)
        if clean(q, b): return q, ''
        if q is not None and (r is None or not b or len(b) <= len(bad)): m, e, bad = n, f, b or list(range(len(_runs(n, f))))
    runs = _runs(m, e); bad = set(bad); good = [r for i, r in enumerate(runs) if i not in bad and r[1]]; loose = [x for i, r in enumerate(runs) if not r[1] for x in r[0]]; todo = [x for i, r in enumerate(runs) if i in bad and r[1] for x in r[0]]
    said = []; done = [x for r in good for x in r[0]]
    if done and _turned_back(_bevel(m, np.array(done), None, k, before)[0]) > _turned_back(m): todo += done; good = []; done = []
    m = name_edges(m, '__bevel', todo) if todo else m; P = verts(m)
    if done or loose:  # runs that branch or end stay with the plain bevel, each stretch as wide as it can be
        E = edges(m); share = {x: 1.0 for x in done + loose}; part = [r for r in _stretches(m, loose)] if loose else []
        for _ in range(12):
            l = sorted(share); q, w = _bevel(m, np.array(l), np.array([share[x] for x in l]), k, before, spots=True)
            if not w: break
            for v, t in w:
                hit = [r for r in part + [g[0] for g in good] if any(E[x][0] in v or E[x][1] in v for x in r)] or part + [g[0] for g in good]
                for r in hit:
                    for x in r: share[x] = max(min(share[x], share[x] * t * .995), 1e-3)
        for r in part + [g[0] for g in good]:
            t = min(share[x] for x in r)
            if t < .99: said.append((width * t, P[E[r[int(np.argmin([np.linalg.norm(P[E[x][0]] - P[E[x][1]]) for x in r]))]]].mean(0)))
        m = q
    for _ in range(len(_runs(m, todo)) if todo and not (done or loose) else len(_runs(m, edges_named(m, '__bevel'))) if todo else 0):
        l = _runs(m, edges_named(m, '__bevel'))
        if not l: break
        x, ring = l[0]; at = verts(m)[edges(m)[x]].mean((0, 1)); r = None; now = len(X.self_crossings(m))
        for t in (1, .85, .7, .55, .4, .3, .2, .1, .05):
            if offset_type == 'OFFSET' and profile == .5 and ring: r = _ball(m, x, ring, width * t, int(segments), now)
            if r is None: r, b = _bevel(m, np.array(x), None, dict(k, width=width * t), now); r = r if clean(r, b) else None
            if r is not None: break
        if r is None: m = _unmark(m, np.array(x), '__bevel'); said.append((0.0, at)); continue
        if t < 1: said.append((width * t, at))
        m = _mend(r, '__bevel')
        if not any(n == '__bevel' for n, _, _ in X.mesh_attributes(m)): break
    if any(n == '__bevel' for n, _, _ in X.mesh_attributes(m)): X.mesh_remove_attribute(m, '__bevel')
    if said:
        w, at = min(said, key=lambda x: x[0]); at = '(' + ', '.join(f'{v:.4f}' for v in at) + ')'
        if not w: hollow = edge_angles(m)[e].min() < 0; raise Error(f'bevel: the edges near {at} cannot be rounded with {width:g}, nor with a twentieth of it: the faces beside them are too narrow or meet too flat. ' + ('For a soft joint between parts use m.fuse in place of the union and the bevel, or a smooth union of m.sdf' if hollow else 'Give the parts more or fewer segments, move the cut, or leave these edges out'))
        said = f'bevel: a width of {width:g} does not fit everywhere; {len(said)} of the runs of edges came out evenly narrower, the narrowest with {w:.3g}, near {at}: short edges, a tight curve or thin material leave no more room there. width={w:.3g} fits everywhere'
    return m, said or ''
def _warn(text):
    "A warning that points at the script's own line."
    import sys, warnings; f, n = sys._getframe(1), 2; here = __file__.replace('\\', '/').rsplit('/', 1)[0]
    while f.f_back is not None and f.f_code.co_filename.replace('\\', '/').rsplit('/', 1)[0] == here: f = f.f_back; n += 1
    warnings.warn(text, stacklevel=n - 1)
def _unmark(mesh, e, name='xen_cut_edge'):
    if not any(n == name for n, _, _ in X.mesh_attributes(mesh)): return mesh
    o = copy(mesh); a = np.array(X.mesh_array(o, 'a.' + name)).astype(bool); a[e] = False; X.mesh_assign(o, 'a.' + name, a); return o
def _runs(mesh, e):
    "Connected runs of edges: (edges, the vertices in order round it if it is one closed loop, else None)."
    E = edges(mesh); e = [int(x) for x in e]; to = {}
    for x in e:
        for v in E[x].tolist(): to.setdefault(v, []).append(x)
    seen, out = set(), []
    for s in e:
        if s in seen: continue
        seen.add(s); l = [s]
        for x in l:
            for v in E[x].tolist():
                for y in to[v]:
                    if y not in seen: seen.add(y); l.append(y)
        ring = None
        if len(l) > 2 and all(len(to[v]) == 2 for x in l for v in E[x].tolist()):
            a, b = E[s].tolist(); ring = [a]; x = s
            while b != ring[0]: ring.append(b); x = to[b][0] if to[b][1] == x else to[b][1]; b = int(E[x].sum()) - b
        out.append((l, ring))
    return out
def _ridges(m, e):
    "Edges among `e` between the faces of two tools, where the others are closed loops without them."
    if 'xen_cut_face' not in [n for n, _, _ in X.mesh_attributes(m)]: return []
    c = np.asarray(X.mesh_array(m, 'a.xen_cut_face')).astype(int); ce = np.asarray(X.mesh_array(m, 'l.edge_index')).astype(int); low = np.full(X.mesh_counts(m)[1], 1 << 30); np.minimum.at(low, ce, np.repeat(c, np.diff(_off(m)))); r = e[low[e] >= 0]
    return r if 0 < len(r) < len(e) and any(not x[1] for x in _runs(m, e)) and all(x[1] for x in _runs(m, np.setdiff1d(e, r))) else []
def _mend(m, name):
    "Marked runs that lost a piece where two edges became one: that one is marked as well."
    e = edges_named(m, name)
    if not len(e): return m
    E = edges(m); n = np.bincount(E[e].ravel(), minlength=X.mesh_counts(m)[0]); gap = np.flatnonzero((n[E] == 1).all(1) & ~np.isin(np.arange(len(E)), e)); a = np.abs(np.nan_to_num(edge_angles(m)))
    gap = [x for x in gap.tolist() if a[x] > 15]; return name_edges(m, name, np.r_[e, gap].astype(int)) if gap else m
def _stretches(mesh, e):
    "Edges in stretches from one branching or end to the next."
    E = edges(mesh); to = {}; up = {x: x for x in e}
    def top(x):
        while up[x] != x: x = up[x]
        return x
    for x in e: [to.setdefault(v, []).append(x) for v in E[x].tolist()]
    P = verts(mesh)
    for v, l in to.items():
        if len(l) == 2:
            a, b = (P[int(E[x].sum()) - v] - P[v] for x in l)
            if a @ b < -.8 * np.linalg.norm(a) * np.linalg.norm(b): up[top(l[0])] = top(l[1])
    g = {}; [g.setdefault(top(x), []).append(x) for x in e]; return list(g.values())
def _bevel(m, e, share, k, before, spots=False):
    """The plain bevel, and what is wrong with it: the runs that came out narrow or crossing, by number, or with `spots` (vertices, share of the width that fits)."""
    share = np.ones(len(e)) if share is None else share
    r, used, lim = X.bevel_report(m, np.asarray(e).tolist(), share.tolist(), dict(k, use_clamp_overlap=True, clamp_local=True)); w = k['width']; tight = [(v, t) for _, v, t in lim if t < .99]; E = edges(m); P = verts(m).astype('f8'); near = []
    if lim:  # bevels that meet stop a hair apart: one vertex then
        a = _rims(r); n = _op(r, 'remove_doubles', dist=float(np.abs(P).max()) * 5e-6); b = _rims(n)
        if b[0] <= a[0] and b[1] <= a[1]: r = n
    c = X.self_crossings(r); lo, hi = P.min(0), P.max(0); Q = verts(r); out = np.flatnonzero(((Q < lo - (hi - lo).max() * 2e-6) | (Q > hi + (hi - lo).max() * 2e-6)).any(1)); at = []
    if len(c) > before: F = faces(r); at += [Q[F[f]].mean(0) for x in c for f in x][:400]
    at += [Q[v] for v in out[:400]]
    g = edge_angles(m)[e]; far = float((hi - lo).max())
    long = np.linalg.norm(P[E[e][:, 0]] - P[E[e][:, 1]], axis=1) > w * .05; g = np.nan_to_num(g, nan=90.0)  # a hair's length has no sure angle
    if len(Q) < 60000 and long.any() and (g[long] > 1).all():  # rounding an outward edge only takes away: no vertex may come out into the air, and none of the edge may be left
        t = X.BVHTree._of(m); old = set(map(tuple, P.astype('f4').tolist()))
        for q in Q[[tuple(x) not in old for x in Q.tolist()]]:
            c, n, _, d = t.find_nearest(q)
            if d > far * 2e-6 and (q - np.asarray(c)) @ np.asarray(n) > d * .5: at.append(q)
        if k['profile'] == .5 and k['offset_type'] == 'OFFSET':
            t = X.BVHTree._of(r); th = np.radians(180 - g); full = w * share * np.tan(th / 2) * (1 / np.sin(th / 2) - 1); l = np.linalg.norm(P[E[e][:, 0]] - P[E[e][:, 1]], axis=1); mid = P[E[e]].mean(1)
            at += [mid[i] for i in np.flatnonzero((l > w * .3) & (g > 15)) if t.find_nearest(mid[i])[3] < full[i] * .6]
    if at:
        A, B = P[E[e][:, 0]], P[E[e][:, 1]] - P[E[e][:, 0]]; ll = np.maximum((B * B).sum(1), 1e-30)
        for q in at: t = np.clip(((q - A) * B).sum(1) / ll, 0, 1); near.append(int(np.argmin(np.linalg.norm(A + B * t[:, None] - q, axis=1))))
    if spots: return r, tight + [(tuple(E[e[i]].tolist()), .85) for i in sorted(set(near))]
    if not tight and not near: return r, []
    vs = {v for x, _ in tight for v in x} | {v for i in near for v in E[e[i]].tolist()}; return r, [i for i, (l, _) in enumerate(_runs(m, e)) if vs & set(E[l].ravel().tolist())]
def _rims(m): n = np.bincount(np.asarray(X.mesh_array(m, 'l.edge_index')).astype(int), minlength=1); return int((n == 1).sum()), int((n > 2).sum())
def _clear_flat(mesh, e, width):
    "The mesh without edges in flat places that end near the edges `e`, and these edges in it; (None, None) if there is nothing to clear."
    ang = np.abs(edge_angles(mesh)); E = edges(mesh); P = verts(mesh).astype('f8'); on = np.zeros(len(E), bool); on[e] = True; vs = np.zeros(len(P), bool); vs[E[e].ravel()] = True
    A, B = P[E[e][:, 0]], P[E[e][:, 1]] - P[E[e][:, 0]]; ll = np.maximum((B * B).sum(1), 1e-30); flat = np.nan_to_num(ang, nan=99) < .05; far = np.full(len(P), np.inf); R = width * 2.5
    for v in np.unique(E[flat & ~on]): t = np.clip(((P[v] - A) * B).sum(1) / ll, 0, 1); far[v] = np.linalg.norm(A + B * t[:, None] - P[v], axis=1).min()
    o = name_edges(mesh, '__run', e); L = np.linalg.norm(P[E[:, 0]] - P[E[:, 1]], axis=1); pick = flat & ~on & (far[E].min(1) < R)
    if not pick.any() and not (L[e] < width * .05).any(): return None, None
    o = name_edges(o, '__go', pick); d = ['MATERIAL', 'SEAM'] + (['UV'] if X.mesh_uvs(mesh)[0] else [])
    for f in (1.0, np.inf):  # short ones first, so that a long one stays where one has to
        g = edges_named(o, '__go'); Q = verts(o)[edges(o)[g]]; g = g[np.linalg.norm(Q[:, 0] - Q[:, 1], axis=1) < R * f]
        if len(g): v = np.unique(edges(o)[g]); o = _op(o, 'dissolve_limit', angle_limit=math.radians(.05), delimit=d, edges=g.tolist(), verts=v.tolist())
    r = edges_named(o, '__run'); Q = verts(o)[edges(o)[r]]; tiny = r[np.linalg.norm(Q[:, 0] - Q[:, 1], axis=1) < width * .05]
    if len(tiny):  # crumbs in the run itself, where another line passes close by a corner, leave a bevel no room: their ends join
        q = _op(o, 'remove_doubles', verts=np.unique(edges(o)[tiny]).tolist(), dist=width * .05); a, b = facts(o), facts(q)
        if not _worse(o, q) and abs(a['volume'] - b['volume']) < width * .05 * a['area'] * .01: o = q; r = edges_named(o, '__run')
    [X.mesh_remove_attribute(o, n) for n in ('__run', '__go')]; return (o, r) if len(r) and _rims(o) == _rims(mesh) else (None, None)
def _tidy(r, w):
    "`_sound` with its small repairs, or with fewer where these fold a face over itself, which shows in the area."
    size = facts(r)['area']
    for q in (_sound(r, w * .002, w * .01), _sound(r)):
        if abs(facts(q)['area'] - size) < size * 1e-5: return q
    return r
def _ball(m, e, loop, w, seg, before, dense=False):
    """A closed loop of outward edges rounded as by a ball that rolls inside the material and touches both sides `w` from the edge: what lies outside it is cut
    away. None where that does not come out clean."""
    P = verts(m).astype('f8'); E = edges(m); g = edge_angles(m)
    long = np.linalg.norm(P[E[e][:, 0]] - P[E[e][:, 1]], axis=1) > w * .05
    if not long.any() or not (g[e][long] > 6).all(): return None
    # The two sides: faces that hang together beside the loop, without crossing it or a sharp edge.
    o = _off(m); ce = np.asarray(X.mesh_array(m, 'l.edge_index')).astype(int); cv = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int); f = np.repeat(np.arange(len(o) - 1), np.diff(o)); s = np.argsort(ce, kind='stable'); at = np.searchsorted(ce[s], np.arange(len(E) + 1)); stop = np.zeros(len(E), bool); stop[e] = True; stop |= ~(np.abs(g) < 62); stop |= np.isnan(g); step = {(a, b): i for i, (a, b) in enumerate(zip(loop, loop[1:] + loop[:1]))}; mid = P[loop].mean(0); d = P[E[:, 1]] - P[E[:, 0]]; near = np.linalg.norm(P[E[:, 0]] + d * np.clip(((mid - P[E[:, 0]]) * d).sum(1) / np.maximum((d * d).sum(1), 1e-30), 0, 1)[:, None] - mid, axis=1) < np.linalg.norm(P[loop] - mid, axis=1).max() + w * 8
    side = [set(), set()]; own = {}
    for x in e:
        for c in s[at[x]:at[x + 1]]: a = int(cv[c]); b = int(E[x].sum()) - a; k = 0 if (a, b) in step else 1; side[k].add(int(f[c])); own[k, step.get((a, b), step.get((b, a)))] = int(f[c])
    for q in side:
        l = list(q)
        for y in l:
            for x in ce[o[y]:o[y + 1]]:
                if stop[x] or not near[x]: continue
                for z in f[s[at[x]:at[x + 1]]].tolist():
                    if z not in q: q.add(z); l.append(z)
    if side[0] & side[1]: return None
    def patch(q): k = np.ones(len(o) - 1, bool); k[list(q)] = False; return X.BVHTree._of(triangulate(delete_faces(m, k)) if k.any() else triangulate(m))
    trees = [patch(q) for q in side]; rim = []; walls = {}
    def wall(k, i):  # that side beside edge i of the loop alone, up to where it turns sharply
        y = own.get((k, i % len(loop)))
        if y is None: return trees[k]
        if (k, y) not in walls:
            q = {y}; l = [y]
            for y_ in l:
                for x in ce[o[y_]:o[y_ + 1]]:
                    if not stop[x]: new = [z for z in f[s[at[x]:at[x + 1]]].tolist() if z in side[k] and z not in q]; q.update(new); l += new
            t = trees[k] if len(q) == len(side[k]) else patch(q); walls.update({(k, z): t for z in q})
        return walls[k, y]
    for q in side: k = np.zeros(len(o) - 1, bool); k[list(q)] = True; n = np.bincount(ce[k[f]], minlength=len(E)); n[e] = 0; z = E[n == 1]; rim.append((P[z[:, 0]], P[z[:, 1]] - P[z[:, 0]]))
    def ends(i, q):  # the place where the ball touches is where that side stops
        a, d = rim[i]
        if not len(a): return False
        t = np.clip(((q - a) * d).sum(1) / np.maximum((d * d).sum(1), 1e-30), 0, 1); return bool(np.linalg.norm(a + d * t[:, None] - q, axis=1).min() < w * .02)
    def look(t, c):  # how deep c lies in the material under this side, the way deeper, the nearest place
        h = t.find_nearest(c); q = np.asarray(h[0], 'f8'); n = np.asarray(h[1], 'f8'); d = c - q; k = float(np.linalg.norm(d)); inside = d @ n <= 0; return (k if inside else -k), ((d / k if inside else -d / k) if k > w * 1e-3 else -n), q, n
    p = P[loop]; keep = list(range(len(p)))  # corners that are none, and points that crowd, out of the way
    while len(keep) > 6:
        q = p[keep]; a, b = np.roll(q, 1, 0), np.roll(q, -1, 0); d = b - a; off = np.linalg.norm(np.cross(q - a, d), axis=1) / np.maximum(np.linalg.norm(d, axis=1), 1e-30); l = np.linalg.norm(q - a, axis=1); lim = np.where(np.minimum(l, np.roll(l, -1)) < w * .3, w * .04, w * .004); i = int(np.argmin(off / lim))
        if off[i] > lim[i]: break
        del keep[i]
    p = p[keep]; n = len(p); d = np.roll(p, -1, 0) - p; l = np.linalg.norm(d, axis=1); d /= l[:, None]; most = max(w * 4, l.sum() / 48); pts = []; corner = {}
    for i in range(n):  # sections: at each corner, at a sharp one round it, and along straight stretches
        a, b = d[i - 1], d[i]; turn = math.degrees(math.atan2(np.linalg.norm(np.cross(a, b)), a @ b))
        if turn > 50 and turn < 145: pts += [(p[i], a, b - a, turn)]; corner[len(pts) - 1] = keep[i]
        else: pts.append((p[i], (a + b) / max(np.linalg.norm(a + b), 1e-12), None, 0))
        c = int(math.ceil(l[i] / most)); c = c * 2 if dense and l[i] > w * .3 else c; pts += [(p[i] + d[i] * l[i] * j / c, d[i], None, 0) for j in range(1, c)]
    def section(x, t, trees=trees):
        na, nb = look(trees[0], x)[3], look(trees[1], x)[3]
        th = math.pi - math.atan2(np.linalg.norm(np.cross(na, nb)), na @ nb); r = w * math.tan(min(max(th, .25), 2.95) / 2); c = x - (na + nb) * r / max(1 + na @ nb, .15)
        for turn in range(5):  # facets beside the edge change its angle: until the ball touches `w` from it
            best = None
            for g in range(50):
                (da, ga, qa, _), (db, gb, qb, _) = look(trees[0], c), look(trees[1], c); err = max(abs(da - r), abs(db - r))
                if best is None or err < best[0]: best = err, c, qa, qb
                if err < r * 1e-4: break
                z = np.linalg.pinv(np.stack([ga, gb, t]), rcond=1e-6) @ np.array([r - da, r - db, (x - c) @ t]); k = float(np.linalg.norm(z)); c = c + z * min(1, r / max(k, 1e-30)) * (1 if g < 12 else .5 if g < 30 else .25)
            err, c, qa, qb = best; k = w * 2 / max(float(np.linalg.norm(qa - x) + np.linalg.norm(qb - x)), w * .2)
            if err > r * .04 or abs(k - 1) < .03 or turn == 4: break
            k = min(max(k, .5), 2); k = min(k, w * 5 / r); c = x + (c - x) * k; r = r * k
        if err > r * .04 or ends(0, qa) or ends(1, qb) or min(np.linalg.norm(qa - x), np.linalg.norm(qb - x)) < w * .2: return None  # a side that ends before the ball touches it
        ea, eb = qa - c, qb - c; ra, rb = np.linalg.norm(ea), np.linalg.norm(eb); ea, eb = ea / ra, eb / rb; a = math.acos(max(min(ea @ eb, 1), -1))
        if a < .15: return None
        v = eb - ea * (ea @ eb); v /= np.linalg.norm(v); f = np.linspace(0, a, seg + 1); q = c + (np.outer(np.cos(f), ea) + np.outer(np.sin(f), v)) * np.linspace(ra, rb, seg + 1)[:, None]; a, b = q[0] - q[1], q[-1] - q[-2]; q[0] = q[0] + a * .35; q[-1] = q[-1] + b * .35
        u = x - c; return np.r_[q, [x + u / max(np.linalg.norm(u), 1e-30) * r * .5], [ea, eb]], c
    S, mitre, tried = [], [], False
    for j, (x, t, more, turn) in enumerate(pts):
        if more is not None:  # a sharp corner, as where the wall of a notch meets its floor: both arcs run on to the plane between them, like the corner of a frame
            u = t + more; h = w * .3; i = corner[j]; before_, after = section(x - t * h, t, [wall(0, i - 1), wall(1, i - 1)]), section(x + u * h, u, [wall(0, i), wall(1, i)])
            if before_ is not None and after is not None:
                b = t + u; b = b / np.linalg.norm(b); A, B = before_[0][-2:], after[0][-2:]; k = int(A[1] @ B[1] < A[0] @ B[0]); rim_ = np.cross(A[k], B[k])
                if np.linalg.norm(rim_) > .3:  # that plane holds the line where the two walls meet
                    z = np.cross(rim_, u - t); z = z / max(np.linalg.norm(z), 1e-30) * (1 if z @ b > 0 else -1)
                    if z @ t > .3 and z @ u > .3: b = z
                on = lambda s, d: s - np.outer((s - x) @ b, d) / (d @ b); S.append(np.r_[(on(before_[0][:-2], t) + on(after[0][:-2], u)) / 2, before_[0][-2:] + after[0][-2:]]); mitre.append(True); continue
        h = section(x, t)
        if h is None: return None
        if more is None: S.append(h[0]); mitre.append(False); continue
        if (h[1] - x) @ more > 0: return None  # the ball would have to go through the corner
        k = max(int(math.ceil(turn / 22)), 2)
        for j in range(k + 1):
            v = t + more * j / k; h = section(x, v / np.linalg.norm(v))
            if h is None: return None
            S.append(h[0]); mitre.append(False)
    for clear, far_ in ((.4, .6), (.4, 0), (.15, .3), (.08, 0), (0, 0)):  # how far the tool stands off both sides, so that no crumb of the edge stays between facets, and runs on past where it touches
        L, kept, i = [], list(mitre), 0
        for q in S: a, b = (q[0] - q[1]) * far_, (q[-4] - q[-5]) * far_; L.append(np.r_[[q[0] + a], q[1:-4], [q[-4] + b], [q[-4] + b + q[-1] * w * clear], [q[-3]], [q[0] + a + q[-2] * w * clear]] if clear else q[:-2])
        while i < len(L) and len(L) > 6:  # sections that cross their neighbour go, but not those at a sharp corner
            a, b = L[i - 1], L[i]; d = b - a; way = d[:seg + 1].mean(0)
            if (d @ way > 0).all() or kept[i] and kept[i - 1]: i += 1; continue
            k = i - 1 if kept[i] else i; del L[k], kept[k]; i = max(i - 1, 0)
        try: ring = outward(loft(L, cyclic=True, caps=False))
        except (Error, RuntimeError, ValueError): continue
        if X.self_crossings(ring) or _rims(ring) != (0, 0): continue
        r = _rolled(m, e, ring, side[0], w, l.sum(), before, P, E, g); tried = True
        if r is not None: return r
    return _ball(m, e, loop, w, seg, before, True) if tried and not dense else None  # creases between the sections: twice as many
def _rolled(m, e, ring, side, w, length, before, P, E, g):
    "The mesh without what the ring of `_ball` takes, or None if that does not come out clean."
    if 'sharp_face' not in [a for a, _, _ in X.mesh_attributes(m)] or not np.asarray(X.mesh_array(m, 'a.sharp_face')).all(): X.mesh_shade(ring, True)
    mi = np.asarray(X.mesh_array(m, 'p.material_index')).astype(int)[list(side)]; ring = set_material(ring, int(np.bincount(mi).argmax())); body = copy(m)
    if any(a == 'custom_normal' for a, _, _ in X.mesh_attributes(body)): X.mesh_remove_attribute(body, 'custom_normal')
    r, rep = boolean_report(body, ring, 'DIFFERENCE')
    if rep['open_edges'] > _rims(m)[0] or rep['uncertain']: return None
    r = _tidy(r, w); a = np.array(X.mesh_array(r, 'a.xen_cut_edge')).astype(bool) & (np.asarray(X.mesh_array(r, 'a.xen_cut_id')) < 0); X.mesh_assign(r, 'a.xen_cut_edge', a); a, b = _rims(m), _rims(r)
    if b[0] > a[0] or b[1] > a[1] or len(X.self_crossings(r)) > before: return None
    t = X.BVHTree._of(r); th = np.radians(180 - g[e]); l0 = np.linalg.norm(P[E[e][:, 0]] - P[E[e][:, 1]], axis=1)  # rounded all along?
    if any(t.find_nearest(P[E[x]].mean(0))[3] < w * math.tan(a / 2) * (1 / math.sin(a / 2) - 1) * .5 for x, a, y in zip(e, th, l0) if y > w * .1): return None
    gone = facts(m)['volume'] - facts(r)['volume']; return r if 0 < gone < w * w * length * 4 and _turned_back(r) <= _turned_back(m) and len(X.folds(r)) <= len(X.folds(m)) else None
def _turned_back(m):
    "How many edges, faces as triangles, turn back by more than 150 degrees; crumbs and folds do."
    return int((np.abs(np.nan_to_num(edge_angles(triangulate(m)))) > 150).sum())

# ---- edits ----
def _op(mesh, name, **k): b = X.BMeshCore(mesh); b.op(name, k); return b.finish()[0]
def _whole(old, new, what, cure):
    "The new mesh, or the old one with a warning where the edit would break a closed shell."
    a = _rims(old)
    if a != (0, 0): return new
    b = _rims(new)
    if b == (0, 0) and X.mesh_counts(new)[2]: return new
    _warn(f'{what}: left the mesh as it was: it is closed and would have ' + (f'{b[0]} open edges and {b[1]} edges with more than two faces' if X.mesh_counts(new)[2] else 'no faces left') + f'; {cure}'); return old
def weld(mesh: Mesh, distance: float = 1e-5) -> Mesh:
    "Vertices nearer than `distance` made one. A closed mesh that this would break, fold or make cross itself stays as it is, with a warning."
    o = _whole(mesh, _op(mesh, 'remove_doubles', dist=float(distance)), 'weld', 'take a smaller distance; parts that stand wall to wall need union')
    if o is mesh or X.mesh_counts(o)[0] == X.mesh_counts(mesh)[0] or _rims(mesh) != (0, 0): return o
    why = _worse(mesh, o)
    if why: _warn(f'weld: left the mesh as it was: {distance:g} would leave {why}; needles in a flat face do no harm, so mostly no weld is needed after a cut'); return mesh
    return o
def outward(mesh: Mesh) -> Mesh: "All faces of closed pieces facing out."; return _op(mesh, 'recalc_face_normals')
def triangulate(mesh: Mesh) -> Mesh: "Only triangles."; return _op(mesh, 'triangulate')
def quads(mesh: Mesh, angle: float = 40.0) -> Mesh: "Triangles paired into quads where nearly flat."; return _op(mesh, 'join_triangles', angle_face_threshold=math.radians(angle), angle_shape_threshold=math.radians(angle))
def simplify_flat(mesh: Mesh, angle: float = 1.0, delimit: Sequence[str] = ('MATERIAL', 'SEAM', 'UV')) -> Mesh: "Flat regions merged into single faces."; return _whole(mesh, _op(mesh, 'dissolve_limit', angle_limit=math.radians(angle), delimit=list(delimit)), 'simplify_flat', 'take a smaller angle')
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
    return _righted(_weigh(o)) if weighted else o
def _righted(m):
    "Corners whose weighted normal points into the surface, as a needle beside a cut can leave one, get that of their face."
    if not X.mesh_counts(m)[2]: return m
    N, F = np.asarray(X.mesh_array(m, 'l.normal'), 'f8').reshape(-1, 3), normals(m).astype('f8'); f = np.repeat(np.arange(len(F)), np.diff(_off(m))); k = (N * F[f]).sum(1) < -.1
    if k.any() and (r := json.loads(X.lint(m)))['inward_normals']:
        k &= np.isin(f, r['inward_normals_at']); N[k] = F[f[k]]; m = copy(m); X.set_custom_normals(m, N.tolist(), False)
    return m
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
def solidify(mesh: Mesh, thickness: float, offset: float = -1.0) -> Mesh:
    "A wall from a surface, as thick in the corners as on the flats; `offset` -1 grows inward, 1 outward. A warning tells where the wall is too thick for the shape."
    r = modify(mesh, 'SOLIDIFY', thickness=thickness, offset=offset, use_even_offset=True); c = X.self_crossings(r)
    if len(c) > len(X.self_crossings(mesh)): f = faces(r)[c[0][0]]; _warn(f'solidify: a wall of {thickness:g} runs through itself near ({", ".join(f"{v:.4f}" for v in verts(r)[f].mean(0))}): the surface bends more tightly than that; take a thinner wall or a rounder shape')
    return r
def decimate(mesh: Mesh, ratio: float) -> Mesh:
    "Fewer triangles, to about `ratio` of the count, above 0 and up to 1."
    n = facts(mesh)['tris']
    if not 0 < ratio <= 1: raise Error(f'decimate: the ratio is {ratio:g}; it is the share of the triangles to keep, above 0 and up to 1' + (f'. For {ratio:g} of these {n} triangles: ratio={ratio:g} / {n}' if 1 < ratio < n else ''))
    return modify(mesh, 'DECIMATE', ratio=ratio)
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
    """A border of even width inside the faces, as one region or each by itself; `depth` pushes the inner part along the normal. Where the inner edges of a flat
    region are in the way of a wide border, they give way. Raises if the border is wider than the faces have room for, and tells what fits."""
    q = _which(which); had = len(X.self_crossings(mesh)); F = faces(mesh)
    if not q: raise Error('inset was given no faces')
    V = verts(mesh); N = normals(mesh)[q]; flat = (N @ N[0] > .99999).all()
    def run(m, f, t, d):
        r = _op(m, 'inset_individual' if individual else 'inset_region', faces=f, thickness=float(t), depth=float(d), use_even_offset=True, use_interpolate=True, **({} if individual else {'use_boundary': True})); c = len(X.self_crossings(r)) > had
        if flat and not c and thickness > 0:  # nothing may come out beside the faces
            p = verts(r); lo, hi = V.min(0), V.max(0); e = float((hi - lo).max()) * 1e-5; far = np.maximum(lo - p, p - hi).max(0); far = far - np.abs(N[0]) * abs(d); c = bool((far > e).any())
        return None if c else r
    r = run(mesh, q, thickness, depth)
    if r is not None: return r
    m, f = mesh, q
    if flat and not individual and len(q) > 1:
        k = np.zeros(len(F), bool); k[q] = True; ce = np.asarray(X.mesh_array(mesh, 'l.edge_index')).astype(int); fc = np.repeat(k, np.diff(_off(mesh))); inner = np.flatnonzero(np.bincount(ce[fc], minlength=X.mesh_counts(mesh)[1]) == 2)
        o = copy(mesh); X.mesh_add_attribute(o, '__in', 'BOOLEAN', 'FACE', True); X.mesh_assign(o, 'a.__in', k); m = _op(o, 'dissolve_edges', edges=inner.tolist(), use_verts=True); f = np.flatnonzero(np.asarray(X.mesh_array(m, 'a.__in'))).tolist(); X.mesh_remove_attribute(m, '__in'); r = run(m, f, thickness, depth) if f else None
        if r is not None: return r
        if not f: m, f = mesh, q
    fit = 0.0; lo, hi = 0.0, float(thickness)
    for _ in range(9):
        t = (lo + hi) / 2
        if run(m, f, t, depth) is not None: lo = fit = t
        else: hi = t
    raise Error(f'inset: a border of {thickness:g} does not fit in these faces: it folds over itself; up to about {fit:.3g} fits' + ('' if fit else ' nothing: the depth goes through the other side, or the faces cross already'))
def dissolve_edges(mesh: Mesh, which: Edges) -> Mesh: "Faces beside the edges joined, and vertices left on a straight run removed."; return _op(mesh, 'dissolve_edges', edges=_edges(mesh, which).tolist(), use_verts=True)
def split_edges(mesh: Mesh, which: Edges) -> Mesh: "The surface cut open along the edges."; return _op(mesh, 'split_edges', edges=_edges(mesh, which).tolist())
def bridge(mesh: Mesh, which: Edges) -> Mesh: "Faces between open edge loops."; return _op(mesh, 'bridge_loops', edges=_edges(mesh, which).tolist())
def grid_fill(mesh: Mesh, which: Edges) -> Mesh: "A closed loop of edges, or two facing lines of them, filled with a grid of quads."; return _op(mesh, 'grid_fill_span', edges=_edges(mesh, which).tolist())
def symmetrize(mesh: Mesh, direction: str = '-X', distance: float = 1e-5) -> Mesh:
    "The half on one side ('-X': the negative one) mirrored over the other."
    d = str(direction).upper().replace('POSITIVE_', '+').replace('NEGATIVE_', '-'); d = d if d[:1] in '+-' else '+' + d
    if d[1:] not in ('X', 'Y', 'Z'): raise Error(f"symmetrize: the direction is {direction!r}; it must be '-X', '+X', '-Y', '+Y', '-Z' or '+Z', the side that is kept")
    c = verts(mesh)[:, 'XYZ'.index(d[1])] * (1 if d[0] == '+' else -1)
    if not len(c) or c.max() <= distance: raise Error(f"symmetrize: the mesh has nothing on the side {d} that is kept; it lies wholly on the other: direction='{'-' if d[0] == '+' else '+'}{d[1]}', or `mirror`")
    return _op(mesh, 'symmetrize', direction=d.lstrip('+'), dist=float(distance))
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
def _nodes(p, cell, near=False):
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
                    if near: P, D = p, e * l[:, None]; h = np.clip(((c - P) * D).sum(1) / (l * l), 0, 1); h = np.linalg.norm(P + D * h[:, None] - c, axis=1); h[(a + np.arange(-1, k + 1)) % n] = np.inf
                    if not near or h.min() > w * .75: out.append((p[[(a + t) % n for t in range(k + 1)]], c, -u, w)); i += k + 1; continue  # not where the centre lies behind the other side of a thin wall
        out.append((p[a:a + 1], p[a], 0.0, 0.0)); i += 1
    return out
def _grid(edge, rows, cols):
    """Points of a grid of rows x cols cells inside a loop that starts at its first corner: each in the middle of its neighbours or
    blended from the four sides (Coons), whichever has the better worst corner; where the outline is hollow and both fold, by Winslow's equations, which do not."""
    g = np.zeros((rows + 1, cols + 1, 2)); g[0], g[1:, -1], g[-1, :-1], g[1:-1, 0] = edge[:cols + 1], edge[cols + 1:cols + rows + 1], edge[cols + rows + 1:2 * cols + rows + 1][::-1], edge[2 * cols + rows + 1:][::-1]
    if rows < 2 or cols < 2: return g
    b = np.zeros((rows - 1, cols - 1, 2)); b[0] += g[0, 1:-1]; b[-1] += g[-1, 1:-1]; b[:, 0] += g[1:-1, 0]; b[:, -1] += g[1:-1, -1]
    s = lambda n: (np.sin(np.pi * np.outer(np.arange(1, n), np.arange(1, n)) / n) * math.sqrt(2 / n), 2 - 2 * np.cos(np.pi * np.arange(1, n) / n))
    (u, x), (v, y) = s(rows), s(cols); g[1:-1, 1:-1] = np.stack([u @ (u.T @ b[..., k] @ v / (x[:, None] + y[None])) @ v.T for k in (0, 1)], -1)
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
    "The sine of the sharpest or bluntest corner of any cell, of the four at the ends only where it folds or nearly does; below 0 where it folds."
    q = np.stack([g[:-1, :-1], g[:-1, 1:], g[1:, 1:], g[1:, :-1]]); a, b = np.roll(q, -1, 0) - q, np.roll(q, 1, 0) - q; t = (a[..., 0] * b[..., 1] - a[..., 1] * b[..., 0]) / np.maximum(np.linalg.norm(a, axis=-1) * np.linalg.norm(b, axis=-1), 1e-30); return float(_ends(t, .02).min())
def _over_turned(a, b, c, d, cell):
    "Whether one of the quads a b c d is folded, whichever way it is split."
    x = lambda p, q, r: (q[:, 0] - p[:, 0]) * (r[:, 1] - p[:, 1]) - (q[:, 1] - p[:, 1]) * (r[:, 0] - p[:, 0]); return bool((np.maximum(np.minimum(x(a, b, c), x(a, c, d)), np.minimum(x(a, b, d), x(b, c, d))) < -1e-9 * cell * cell).any())
def _ends(t, least):
    "Corner values of all cells (which corner first) without the outline's own four corners, which may be as flat as they are, and what is good enough beside them."
    for k, i, j in ((0, 0, 0), (1, 0, -1), (2, -1, -1), (3, -1, 0)): t[k, i, j] = 1; c = t[:, i, j]; c[c > least] = 1
    return t
def _needles(g):
    "Whether a cell has a side that is hair-thin against its longest."
    q = np.stack([g[:-1, :-1], g[:-1, 1:], g[1:, 1:], g[1:, :-1]]); l = np.linalg.norm(np.roll(q, -1, 0) - q, axis=-1); return bool((l.min(0) < l.max(0) * .03).any())
def _folds(g):
    a, b, c, d = g[:-1, :-1], g[:-1, 1:], g[1:, 1:], g[1:, :-1]; x = lambda p, q, r: (q[..., 0] - p[..., 0]) * (r[..., 1] - p[..., 1]) - (q[..., 1] - p[..., 1]) * (r[..., 0] - p[..., 0]); t = np.stack([x(a, b, c), x(b, c, d), x(c, d, a), x(d, a, b)]); return bool((_ends(t[[3, 0, 1, 2]], 0) <= 0).any())
def plate(outline: Points, thickness: float, top_radius: float | str = 0.0, bottom_radius: float | None = None, *, segments: int | None = None, grid: int | None = None) -> Mesh:
    """A plate with rounded edges: a seat, a table top, a rail, a phone. `outline` is a closed (n, 2) line of any shape, in either direction; round its
    corners first with `round_corners`, which takes a radius a corner. It lies on z = 0 and is `thickness` high. `top_radius` and `bottom_radius` (the same
    unless given) round the two edges, each in `segments` steps for its quarter round; one that the outline or the thickness does not allow comes out as the largest that fits, with a warning; `top_radius='fit'` takes that at once. Both faces are even quads, about `grid` along the longer side, so that `deform` and `stand` can bend
    the plate afterwards; by themselves both numbers follow the size of the plate and `detail`. Closed, facing out, shaded smooth over the round edge and flat on the faces."""
    if grid is not None and not isinstance(grid, (int, np.integer)): raise Error(f'plate: grid is one whole number, about as many cells as go along the longer side, not {grid!r}')
    if not isinstance(outline, np.ndarray) and any(len(q) > 2 for q in outline): outline = globals()['outline'](outline)  # written as for `outline`
    if isinstance(top_radius, str) and top_radius != 'fit': raise Error(f"plate: top_radius is a number or 'fit', not {top_radius!r}")
    asked = top_radius != 'fit'; make = lambda r, b: _plate_of(outline, thickness, r, b, segments, grid); why = None
    if asked:
        big = max(top_radius, bottom_radius or 0)
        try: return make(top_radius, bottom_radius)
        except Error as e:
            if not hasattr(e, 'radius'): raise
            why = e.radius
        part = lambda f: make(top_radius * f, None if bottom_radius is None else bottom_radius * f); most = min(1.0, thickness * .98 / max(top_radius + (top_radius if bottom_radius is None else bottom_radius), 1e-30))
    else: big = thickness * .49 if bottom_radius is None else thickness * .98 - bottom_radius; part = lambda f: make(big * f, bottom_radius); most = 1.0
    low, out, f, least = 0.0, None, most, most * .02
    while low < most * .93:  # the largest share of it that fits
        try: out = part(f); low = f
        except Error as e:
            if not hasattr(e, 'radius'): raise
            most = f
            if most < least: break
        f = (low + most) / 2 if low else f * .7
    if out is None: out = part(0.0)
    if asked: _warn(f'plate: an edge radius of {big:g} {why}: ' + (f'it came out as {big * low:.3g}, the largest that fits' if low else 'it came out sharp, for none fits'))
    return out
def _tight(r, why): e = Error(f'plate: an edge radius of {r:g} {why}'); e.radius = why; return e
def _plate_of(outline, thickness, top_radius, bottom_radius, segments, grid):
    "`plate` with these radii or an Error, whose `radius` tells that smaller ones may do."
    p = np.asarray(outline, 'f8').reshape(-1, 2); bottom_radius = top_radius if bottom_radius is None else bottom_radius
    if not np.isfinite(p).all(): raise Error('plate: the outline has a point that is not finite')
    segments = segments or max(_steps(max(top_radius, bottom_radius), math.pi / 2, .08), 1 if _far(max(top_radius, bottom_radius)) > 2 else 2); far = float(np.ptp(p, 0).max()); grid = grid or min(max(int(round(far / math.sqrt(8 * max(far, 1e-9) * _DETAIL[0] * max(_DETAIL[1], 1)))), 2), 16); p = p[np.linalg.norm(p - np.roll(p, 1, 0), axis=1) > far * 1e-4]  # nearer points are one: they would make a corner of no size
    if len(p) < 3: raise Error('plate: the outline needs 3 points or more')
    area = (p[:, 0] * np.roll(p[:, 1], -1) - np.roll(p[:, 0], -1) * p[:, 1]).sum() / 2
    if area == 0: raise Error('plate: the outline has no area')
    if area < 0: p = p[::-1]
    if not _simple(p): raise Error('plate: the outline crosses itself')
    if not thickness > 0 or not min(top_radius, bottom_radius) >= 0: raise Error(f'plate: the thickness must be above 0 and no radius below it, not {thickness:g}, {top_radius:g} and {bottom_radius:g}')
    if top_radius + bottom_radius > thickness * (1 + 1e-6): raise _tight(max(top_radius, bottom_radius), f'does not fit a thickness of {thickness:g}')
    err = None; few = _thinned(p)
    for q, near in ((few, False), (few, True), *(((p, False), (p, True)) if few is not p else ())):  # the lightest way that holds
        try: return _plate(q, thickness, top_radius, bottom_radius, segments, grid, far, near)
        except Error as e: err = err or e
    raise err
def _plate(p, thickness, top_radius, bottom_radius, segments, grid, far, near):
    "`plate` of a checked outline; `near`: a round corner counts as one only where its circle lies inside."
    p = _eased(p, max(top_radius, bottom_radius) * 1.05, far)
    # The outline as nodes, one a point or one a tight round corner, whose centre stands for it: a corner of many points would make as many hair-thin rows.
    box = _corners4(p)[1]; cell = box[1] / max(int(grid), 1); cell = min(cell, max(box[0], box[1] / 60)); nodes = _nodes(p, cell, near); tight = any(len(x) > 1 for x, *_ in nodes)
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
    e = np.roll(loop, -1, 0) - loop; l = np.linalg.norm(e, axis=1); e /= l[:, None]; nn = np.c_[-e[:, 1], e[:, 0]]; m = nn + np.roll(nn, 1, 0); m /= np.maximum((m * nn).sum(1), .05)[:, None]; most = -(((np.roll(m, -1, 0) - m) * e).sum(1)) / l; tight_at = loop[int(np.argmax(most))]; most = 1 / most.max() if most.max() > 0 else np.inf
    if max(top_radius, bottom_radius) <= most * 1.05: top_radius, bottom_radius = min(top_radius, most * .97), min(bottom_radius, most * .97)  # as round as the corner: a ball there
    else: raise _tight(max(top_radius, bottom_radius), f'is too large for the corner near ({tight_at[0]:.4f}, {tight_at[1]:.4f}){_close(p, tight_at, max(top_radius, bottom_radius))}; round the corners more (round_corners) for a larger one')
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
        shut = [{i for i, (_, _, w) in mids.items() if inset > 0 and w - inset < cell * .25} for inset in (rim[0][0], rim[-1][0])]; strip = any(len(k) < len(mids) for k in shut); full = strip and (not _simple(inner) or float(np.linalg.norm(inner - np.roll(inner, 1, 0), axis=1).min()) < cell * .05); strip = strip and not full  # in a narrow place the strips meet: then without them
    else: shut, strip, full = [set(), set()], False, False
    def border(up):  # where the round edge ends: its points, and which of them each outline point has
        q = loop + m * rim[-up][0]; keep = np.ones(size, bool); at = np.arange(size)
        for i in shut[up]: a, b = first[i], last[i]; q[a] = q[(a + b) // 2] if (b - a) % 2 == 0 else (q[(a + b) // 2] + q[(a + b) // 2 + 1]) / 2; keep[a + 1:b + 1] = False; at[a:b + 1] = a
        return q[keep], (np.cumsum(keep) - 1)[at]
    edges_ = [border(0), border(1)]
    if not all(_simple(q) for q, _ in edges_): raise _tight(max(top_radius, bottom_radius), 'is too large where the sides of the outline meet in a narrow place')
    if strip and any(_over_turned(q[to], np.roll(q[to], -1, 0), np.roll(inner[group], -1, 0), inner[group], cell) for q, to in edges_): strip, full = False, True
    idx = np.arange((rows + 1) * (cols + 1)).reshape(rows + 1, cols + 1); around = np.r_[idx[0], idx[1:, -1], idx[-1, -2::-1], idx[-2:0:-1, 0]]; V, F, ends, at = [], [], [], 0
    if cols * rows > max(1600, 6 * box[0] * box[1] / cell ** 2): strip, full = False, True  # an outline of many points asks for no finer face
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
def _thinned(p):
    """An outline whose round stretches have twice the points that `detail` asks for, or more, with as many as it asks for: each would cost a row of faces
    around the edge. Corners, points on straight sides and what turns the other way stay; the others are picked from the given ones."""
    n = len(p); e = np.roll(p, -1, 0) - p; l = np.linalg.norm(e, axis=1); e = e / l[:, None]; b, bl = np.roll(e, 1, 0), np.roll(l, 1); t = np.arctan2(b[:, 0] * e[:, 1] - b[:, 1] * e[:, 0], (b * e).sum(1)); a = np.abs(t)
    need = a / (2 * np.arccos(1 - _sag((l + bl) / 2 / np.maximum(a, 1e-9)))); soft = (a > .004) & (a < .35) & (need < .75) & (np.maximum(l, bl) < 3 * np.minimum(l, bl))
    if soft.sum() < 4: return p
    keep = np.ones(n, bool); s = int(np.flatnonzero(~soft)[0]) if not soft.all() else 0; i = 1 if not soft.all() else 0
    while i < n:
        j = (s + i) % n; k = 0
        if soft[j]:
            while i + k < n and soft[(j + k) % n] and t[(j + k) % n] * t[j] > 0: k += 1
            at = (j + np.arange(k)) % n; c = np.cumsum(need[at]); m = max(int(math.ceil(c[-1] + need[at[0]] - 1e-6)), 8 if k == n else 1)  # so many facets
            if k >= 2 * m: keep[at] = False; keep[at[np.unique(np.abs(c[:, None] - c[-1] * np.arange(0 if k == n else 1, m) / m).argmin(0))] if m > 1 or k == n else []] = True
        i += max(k, 1)
    q = p[keep]; return q if len(q) >= 3 and _simple(q) else p
def _eased(p, need, far):
    """An outline without the short sides that would leave no room for an edge of radius `need` although the line hardly turns there: two points in nearly one
    place, a point beside a corner, the gap between two round corners. The sides beside it are made longer until they meet, if that moves the line by next to nothing."""
    off = np.zeros(len(p)); lim = min(far * 5e-4, need * .05)
    while len(p) > 4 and need > 0:
        e = np.roll(p, -1, 0) - p; l = np.linalg.norm(e, axis=1); e = e / l[:, None]; b = np.roll(e, 1, 0); t = np.tan(np.arctan2(b[:, 0] * e[:, 1] - b[:, 1] * e[:, 0], (b * e).sum(1)) / 2); room = l / np.maximum(t + np.roll(t, -1), 1e-30); hit = None
        for i in np.argsort(room).tolist():
            if room[i] >= need: break
            j = (i + 1) % len(p); a, d = b[i], e[j]; x = a[0] * d[1] - a[1] * d[0]; w = p[j] - p[i]
            if abs(x) < 1e-3: q = (p[i] + p[j]) / 2; h = l[i] / 2
            else: q = p[i] + a * ((w[0] * d[1] - w[1] * d[0]) / x); u = q - p[i]; along = min(max(float(u @ e[i]), 0), l[i]); h = float(np.linalg.norm(u - e[i] * along))
            m = (p[i] + p[j]) / 2; far_ = lambda x, y, z: abs((y[0] - x[0]) * (z[1] - x[1]) - (y[1] - x[1]) * (z[0] - x[0])) / max(float(np.linalg.norm(y - x)), 1e-30); g = max(far_(p[i - 1], m, p[i]), far_(p[(j + 1) % len(p)], m, p[j]))
            if g < h: q, h = m, g
            h += max(off[i], off[j])
            if h <= lim: hit = i, j, q, h; break
        if hit is None: break
        i, j, q, h = hit; p, off = p.copy(), off.copy(); p[i] = q; off[i] = h; p, off = np.delete(p, j, 0), np.delete(off, j)
    return p
def _close(p, at, r):
    "What to say about a tight place whose cause is two points close together."
    d = np.linalg.norm(np.roll(p, -1, 0) - p, axis=1); i = int(np.argmin(np.linalg.norm(p - at, axis=1))); l = float(d[i]); return f' because two of its points lie only {l:.3g} apart there' if l < r / 4 and l < min(d[i - 1], d[(i + 1) % len(p)]) / 2 else ''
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
def bar(start: Sequence[float], end: Sequence[float], radius: float | Sequence[float] | Callable[[float], float], *, segments: int | None = None, rings: int | None = None, rounding: float = 0.0, start_plane: Sequence[float] | None = None, end_plane: Sequence[float] | None = None, start_in: Mesh | None = None, end_in: Mesh | None = None, depth: float | None = None) -> Mesh:
    """A round bar between two points: a leg, a rung, a spindle, a handle. `radius` is one number, several spread evenly from start to end (a taper is
    `(.012, .018)`), or a function of 0..1; a smooth curve runs through three or more. `rounding` rounds the rims of both ends by that radius.
    `start_plane` and `end_plane` cut an end along a plane with this normal instead of square: `start_plane=(0, 0, 1)` lets a splayed leg stand flat on the floor.
    `start_in` and `end_in` name the mesh that an end goes into: that end then stops inside it, `depth` below its surface (or half-way through), with its whole
    rim covered. It goes into the first wall that the bar meets on its way from the other end; if its own point lies in a wall further on, into that one. An
    error says so if it would miss, or come out on the other side."""
    a, b = np.asarray(start, 'f8'), np.asarray(end, 'f8'); d = b - a; length = float(np.linalg.norm(d))
    if not length > 0 or not math.isfinite(length): raise Error(f'bar: it needs two different points; got {tuple(a.tolist())} and {tuple(b.tolist())}')
    d /= length
    if start_in is not None or end_in is not None:
        rad = [float(radius(t)) for t in (0.0, 1.0)] if callable(radius) else [float(np.atleast_1d(radius)[i]) for i in (0, -1)]; both = start_in is end_in; p, q = a, b
        if end_in is not None: b = p + d * _socket(end_in, p, d, rad[1], depth, 'end', length, length / 2 if both else 0)
        if start_in is not None: a = q - d * _socket(start_in, q, -d, rad[0], depth, 'start', length, length / 2 if both else 0)
        length = float((b - a) @ d)
        if not length > 0: raise Error('bar: nothing is left between its two ends: the meshes that they go into lie in each other there')
    if callable(radius): n = 12 if rings is None else rings; t = np.linspace(0, 1, max(n, 1) + 1); r = np.array([float(radius(float(x))) for x in t])
    else:
        k = np.atleast_1d(np.asarray(radius, 'f8')); k = np.repeat(k, 2) if len(k) == 1 else k; at = np.linspace(0, 1, len(k)); n = (1 if len(k) == 2 else 4 * (len(k) - 1)) if rings is None else rings; t = np.linspace(0, 1, max(n, 1) + 1); r = np.interp(t, at, k) if len(k) == 2 else _curve(at, k, t)
    segments = segments or _steps(float(np.max(r)))
    if not np.isfinite(r).all() or r.min() <= 0: raise Error('bar: every radius must be a number above 0')
    if rounding < 0 or rounding > min(r[0], r[-1]) * .999 or 2 * rounding >= length: raise Error(f'bar: a rounding of {rounding} does not fit ends of radius {r[0]:g} and {r[-1]:g} and a length of {length:g}')
    s, w = t * length, r
    if rounding > 0:
        q = np.linspace(0, np.pi / 2, 5); R = lambda x: float(np.interp(x, s, r)); keep = (s > rounding * 1.5) & (s < length - rounding * 1.5); r0, r1 = float(r[0]), float(r[-1])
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
def _rows(q, s, of, wide, rows=None):
    """Where along a line of small steps `q` (at the lengths `s`) a tube gets its rows: closer where it bends or its radius does, with the distance changing little from one to the
    next, and one at every sharp corner. `of` gives the radius at a length."""
    L = float(s[-1]); e = np.diff(q, axis=0) / np.maximum(np.diff(s), 1e-30)[:, None]; turn = np.r_[0, np.arccos(np.clip((e[1:] * e[:-1]).sum(1), -1, 1)), 0]; hard = np.flatnonzero(turn > .35); turn[hard] = 0; tol, k = _DETAIL
    n = 800; x = np.linspace(0, L, n + 1); r = of(x) * wide; big = float(r.max()); bend = np.gradient(np.interp(x, s, np.cumsum(turn)), x); near = max(big, L / 60)
    box = max(int(near / 2 / (L / n)), 1); smooth_ = lambda v: np.convolve(np.pad(v, box, 'edge'), np.ones(2 * box + 1) / (2 * box + 1), 'valid'); bend = np.maximum(smooth_(bend), 0); hollow = np.abs(np.gradient(np.gradient(r, x), x)); hollow[[0, 1, -2, -1]] = hollow[2], hollow[2], hollow[-3], hollow[-3]
    R = 1 / np.maximum(bend, 1e-9) + r; step = 2 * np.arccos(1 - _sag(R)); each = np.maximum(np.maximum(bend / step, np.sqrt(smooth_(hollow) / (8 * tol * k))), 1 / (6 * r))
    for _ in range(3): each = np.maximum(each, smooth_(each))  # no sudden change
    sum_ = np.r_[0, np.cumsum((each[1:] + each[:-1]) / 2 * (L / n))]; sum_ = sum_ * (rows / sum_[-1]) if rows else sum_; stops = np.r_[0, s[hard], L]; out = [np.zeros(1)]
    for a, b in zip(stops, stops[1:]):
        if b - a < L * 1e-6: continue
        u, v = np.interp([a, b], x, sum_); c = max(int(math.ceil(v - u - 1e-6)), 1); out.append(np.r_[np.interp(np.linspace(u, v, c + 1)[1:-1], sum_, x), b])
    return np.concatenate(out)
def _shrunk(p, depths, close=.06):
    """An outline moved inwards by each of these distances, its points kept in number and order: where a side has shrunk to nothing its two ends go on as one.
    None from the distance on where it would fall apart or vanish."""
    way = 1 if (p[:, 0] * np.roll(p[:, 1], -1) - np.roll(p[:, 0], -1) * p[:, 1]).sum() > 0 else -1; q = p[::way].astype('f8').copy(); who = np.arange(len(q)); at = 0.0; out = []; todo = sorted(set(depths)); got = {}
    size = float(np.ptp(q, 0).max())
    for d in todo:
        while q is not None and len(q) > 2:
            e = np.roll(q, -1, 0) - q; l = np.linalg.norm(e, axis=1)
            if d > 0 and l.min() < max(size * 1e-7, close * at):  # these two are one from here on
                i = int(l.argmin()); j = (i + 1) % len(q); who = np.where(who == j, i, who); who = np.where(who > j, who - 1, who); q = np.delete(q, j, 0); continue
            if at >= d - size * 1e-12: break
            e = e / l[:, None]; b = np.roll(e, 1, 0); c = (b * e).sum(1)
            if c.min() < -.98: q = None; break  # a spike: nothing is left of the width there
            m = (np.c_[-e[:, 1], e[:, 0]] + np.c_[-b[:, 1], b[:, 0]]) / (1 + c)[:, None]; gone = -((np.roll(m, -1, 0) - m) * e).sum(1); step = min(float((l[gone > 1e-12] / gone[gone > 1e-12]).min()) if (gone > 1e-12).any() else np.inf, d - at); q = q + m * step; at += step
        if q is None or len(q) < 3 or (q[:, 0] * np.roll(q[:, 1], -1) - np.roll(q[:, 0], -1) * q[:, 1]).sum() <= 0 or not _simple(q): break
        g = np.linalg.norm(q[:, None] - q[None], axis=2); np.fill_diagonal(g, np.inf)
        if d > 0 and g.min() < size * 1e-5: break  # two sides meet there
        got[d] = q[who][::way], who[::way]
    return [got.get(d) for d in depths]
def _end_caps(m, prof, scale, rounding, w, count):
    "The swept bar with its end rings moved inwards by the same distance all round, as a rounded edge has it; what came together there is one point."
    n = len(prof); V = verts(m).astype('f8').copy(); join = np.arange(len(V)); A = np.c_[prof, np.ones(n)]
    for end in (0, 1):
        s = scale[end]; rings = _shrunk(prof * s, [rounding * (1 - math.sin(x)) for x in w])
        for i, got in enumerate(rings):
            r = i if end == 0 else count - 1 - i; ids = np.arange(n) + r * n; F = np.linalg.lstsq(A, V[ids], rcond=None)[0]; q, who = got; V[ids] = np.c_[q / s, np.ones(n)] @ F; first = {}
            for a, b in zip(ids.tolist(), who.tolist()):
                if first.setdefault(b, a) != a: join[a] = first[b]
    m = move_verts(m, V); return _op(m, 'weld_verts', target=join.tolist()) if (join != np.arange(len(V))).any() else m
def tube(points: Sequence[Sequence[Any]], radius: float | Sequence[float] | None = None, *, profile: Points | None = None, rounding: float = 0.0, closed: bool = False, segments: int | None = None, rows: int | None = None, up: Sequence[float] | None = None) -> Mesh:
    """A bent bar, wire, pipe or strip along 3D points, written as in `path`: `(x, y, z)`, `(x, y, z, bend radius)`, `(x, y, z, '~')`. `radius` is one number, or
    several spread evenly over the length. `profile` takes the place of the circle: a closed 2D outline, written as in `outline`, for a strip of sheet or a square bar; `radius` then scales
    it (1 when left out), and `up` is the direction that its y axis keeps to. `rounding` rounds the ends, up to a half ball. `closed` joins the end to the start.
    `segments` counts the steps round it, `rows` those along it, which lie closer where it bends; both by themselves as `detail` asks."""
    if profile is not None: profile = outline(profile) if any(len(p) > 2 for p in profile) else np.asarray(profile, 'f8')
    k = np.atleast_1d(np.asarray(1.0 if radius is None else radius, 'f8')); free = len(k) > 2 or any(len(p) > 3 and p[3] == '~' for p in points) or rows is not None; kept = list(_DETAIL), list(_SPEND)
    try:
        if free: _DETAIL[:] = [kept[0][0] / 30, min(kept[0][1], 1)]; _SPEND.clear()  # the line itself first; its rows follow below
        q = path(points, closed=closed, segments=None)
    finally: _DETAIL[:], _SPEND[:] = kept
    if not closed and len(q) > 3 and _again(q) and k[0] == k[-1]: closed = True; q = q[:-1]
    if free and closed: q = np.concatenate([q, q[:1]])
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]; L = float(s[-1])
    if radius is None and profile is None: raise Error('tube: give a radius or a profile')
    if not (k > 0).all(): raise Error('tube: every radius must be above 0')
    of = (lambda x: np.full(np.shape(x), k[0])) if len(k) == 1 else (lambda x: np.interp(x, np.linspace(0, L, len(k)), k) if len(k) == 2 else _curve(np.linspace(0, L, len(k)), k, np.asarray(x)))
    if free:
        t = _rows(q, s, of, 1.0 if profile is None else float(np.linalg.norm(np.asarray(profile, 'f8'), axis=1).max()), rows)
        if closed: t = t[:-1]
    else: t = s
    r = of(t)
    if rounding > 0 and not closed:
        half = 1.0 if profile is None else float(np.abs(np.asarray(profile, 'f8')).min(0).max()) or 1.0; a, b = float(r[0]), float(r[-1])
        if rounding > min(a, b) * (1 if profile is None else half) * 1.0001 and profile is None: raise Error(f'tube: a rounding of {rounding:g} is more than the radius of its ends')
        if 2 * rounding >= L: raise Error('tube: the rounding is longer than the tube')
        if profile is not None:
            rungs = 1 - np.sin(np.linspace(0, math.pi / 2, max(_steps(rounding, math.pi / 2, .04), 2) + 1)); fits = lambda x: all(q is not None for s in (a, b) for q in _shrunk(np.asarray(profile, 'f8') * s, [x * float(k) for k in rungs])); asked = rounding
            if not fits(rounding * 1.03):  # a hair of the flat end has to stay
                lo, hi = 0.0, rounding
                for _ in range(20): lo, hi = ((lo + hi) / 2, hi) if fits((lo + hi) / 2) else (lo, (lo + hi) / 2)
                rounding = next((q for q in (lo * .97, lo * .95, lo * .9, lo * .8) if fits(q)), lo)
                if rounding < asked * .9: _warn(f'tube: the ends are too narrow for a rounding of {asked:g}; it came out as {rounding:.3g}, the most that this profile takes')
        w = np.linspace(0, math.pi / 2, max(_steps(rounding, math.pi / 2, .04), 2) + 1) if profile is None else np.arcsin(1 - rungs); size = lambda e: e; f = lambda e: np.maximum(1 - rounding * (1 - np.sin(w)) / size(e), .02) if profile is None else np.ones(len(w)); keep = (t > rounding * 1.02) & (t < L - rounding * 1.02)
        t, r = np.r_[rounding * (1 - np.cos(w)), t[keep], (L - rounding * (1 - np.cos(w)))[::-1]], np.r_[f(a) * of(rounding), r[keep], (f(b) * of(L - rounding))[::-1]]
    q = np.stack([np.interp(t, s, q[:, i]) for i in range(3)], 1)
    c = circle(1.0, segments or _steps(float(k.max()))) if profile is None else profile
    m = sweep(c, q, cyclic=closed, scale=r, up=up)
    if profile is not None and rounding > 0 and not closed: m = _end_caps(m, np.asarray(c, 'f8'), (float(r[0]), float(r[-1])), rounding, w, len(q))
    return smooth(outward(m), 40)
def sheet(outline: Sequence[Sequence[Any]], thickness: float, *, holes: Sequence[Any] = (), edge: float = 0.0, bends: Sequence[Sequence[Any]] = (), segments: int | None = None) -> Mesh:
    """Bent sheet metal from its flat pattern: a bracket, a fork, a clip, a hinge leaf, a cover. `outline` is written as in `outline`; each hole is a closed line of
    the same kind, or `(x, y, radius)` for a round one. `edge` rounds all rims on both faces, up to half the thickness. Each bend is `(point, direction, angle, radius)`:
    the line on the pattern that it follows, in the middle of the bend; degrees, positive folds up (+z), negative down, whichever way the line runs; the radius of
    the inside. A line bends all that it crosses; a fifth number, its length centred on the point, keeps it to one tab. The part nearest the origin of the pattern
    stays where it is, z = 0..thickness, the others move with their bends. Lengths are those of the middle of the sheet: a bend takes angle * (radius + thickness / 2)
    of the pattern (90 degrees: 1.57 times that). Holes and thickness stay as drawn. `segments` divides each bend. Closed, facing out, shaded, its UVs the
    flat pattern in metres. Warns where bent parts go through each other."""
    from ._sheet import sheet as make; return make(outline, thickness, holes, edge, bends, segments)
def shell(outline: Points, height: float | Callable[[float, float], float], wall: float, *, radius: float = 0.0, rim: float | None = None, side: Sequence[Sequence[Any]] | None = None, dome: float = 0.0, grid: int | None = None) -> Mesh:
    """A thin-walled body over any outline, open at the top: a tray, a tin, a housing, a lid (turn it over). It stands on z = 0; `radius` rounds its bottom edge
    outside, and the inside follows at the distance `wall`. The rim comes out round; `rim` above half the wall rolls it to a bead of that radius.
    `side` replaces the straight wall by a line from the bottom up of (outwards from the outline, height) points, written as in `line`: slanted walls, a flange, a step.
    `height` may be a function of the outline's (x, y) for a rim that rises and falls. `dome` bulges the bottom outwards by that much in its middle (negative:
    inwards), as pressed sheet; it then reaches below z = 0. Closed, facing out, shaded. Round the outline's corners by more than `radius` and the wall."""
    p = np.asarray(outline, 'f8').reshape(-1, 2); far = float(np.ptp(p, 0).max()); p = p[np.linalg.norm(p - np.roll(p, 1, 0), axis=1) > far * 1e-4]; p = p if (p[:, 0] * np.roll(p[:, 1], -1) - np.roll(p[:, 0], -1) * p[:, 1]).sum() > 0 else p[::-1]
    if len(p) < 3 or not _simple(p): raise Error('shell: the outline crosses itself or has no area')
    narrow = float(_corners4(p)[1][0]); bow = min(far, narrow * narrow / 8 / abs(dome)) if dome else far
    if abs(dome) > narrow / 2: raise Error(f'shell: a dome of {dome:g} is more than half the width {narrow:.4g}; it can be {narrow / 2:.4g} at most')
    n = math.sqrt(8 * bow * _DETAIL[0] * _DETAIL[1]); cell = far / (grid or min(max(int(round(far / n)), 6 if dome else 2), 24 if dome else 16)); tall = None
    if callable(height):
        q, d = p, np.roll(p, -1, 0) - p; k = np.maximum(np.ceil(np.linalg.norm(d, axis=1) / cell - 1e-6), 1).astype(int); p = np.concatenate([a + b * (np.arange(c)[:, None] / c) for a, b, c in zip(q, d, k)]); of = height; tall = np.array([float(of(float(x), float(y))) for x, y in p]); height = float(tall.min())
        if side: raise Error('shell: give a height function or a side line, not both')
        if not np.isfinite(tall).all() or height <= max(radius, wall) + max(rim or 0, wall / 2) * 2: raise Error(f'shell: the height function gives {height:.4g} at its lowest, which leaves no wall above the bottom')
    base = side[0] if side else (0, 0)
    prof = line([(base[0] - max(cell, radius * 2, wall * 3), base[1]), (base[0], base[1], radius), *(side[1:] if side else [(0, height)])]); far_in = prof[0, 0]; prof, at = _hollow(prof - [far_in, 0], float(wall), rim); keep = prof[:, 0] > far * 1e-6; round_ = np.isin(np.arange(len(prof)), at)[keep]; prof = prof[keep] + [far_in, 0]; p = p if tall is not None else _eased(p, -float(prof[:, 0].min()) * 1.05, far)
    e = np.roll(p, -1, 0) - p; l = np.linalg.norm(e, axis=1); m = e / np.maximum(l, 1e-30)[:, None]; nn = np.c_[-m[:, 1], m[:, 0]]; o = nn + np.roll(nn, 1, 0); o /= np.maximum((o * nn).sum(1), .05)[:, None]; most = -(((np.roll(o, -1, 0) - o) * m).sum(1)) / l; at = int(np.argmax(most)); most = 1 / most[at] if most[at] > 0 else np.inf; need = -float(prof[:, 0].min())
    if need > most * .97: raise Error(f'shell: wall and bottom radius reach {need:.4g} in from the outline, but its tightest corner, near ({p[at, 0]:.4f}, {p[at, 1]:.4f}), allows {most * .95:.4g}; round that corner more or take smaller numbers')
    N = len(p); low = max(radius, wall); up_ = lambda z: np.full(N, z) if tall is None else z + (tall - height) * min(max((z - low) / max(height - 2 * max(rim or 0, wall / 2) - low, 1e-12), 0), 1); V = [np.c_[p - o * x, up_(z)] for x, z in prof]; i = np.arange(N); skin = None; j = (i + 1) % N; F = [f for a in range(len(prof) - 1) for f in np.c_[a * N + i, a * N + j, (a + 1) * N + j, (a + 1) * N + i].tolist()]; top = len(V) * N
    for ring, up in ((0, False), (len(prof) - 1, True)):
        q, faces_ = _lattice(V[ring][:, :2], cell); to = np.r_[np.arange(N) + ring * N, np.arange(len(q) - N) + top]; z = np.full(len(q), prof[ring, 1])
        if dome: skin = skin or _bulge(q, faces_, N); z -= dome * _over(q, *skin); V[ring][:, 2] = z[:N]
        V.append(np.c_[q[N:], z[N:]]); top += len(q) - N; F += [[int(to[x]) for x in (f if up else f[::-1])] for f in faces_]
    out = from_arrays(np.concatenate(V), F); k = np.zeros(len(F), 'i4'); k[:(len(prof) - 1) * N] = np.repeat(round_[1:] & round_[:-1], N) * -16384  # the steps of the round rim are no edges
    X.mesh_add_attribute(out, _STRENGTH, 'INT', 'FACE', True); X.mesh_assign(out, 'a.' + _STRENGTH, k); return smooth(out, 35)
def _bulge(q, faces_, n):
    "A flat mesh as an evenly pressed skin held at its first n points: its triangles, and how high each point rises, 1 at most (linear finite elements)."
    T = np.array([(f[0], f[i], f[i + 1]) for f in faces_ for i in range(1, len(f) - 1)]); A = np.zeros((len(q), len(q))); b = np.zeros(len(q)); P = q[T]; g = np.roll(P, -1, 1) - np.roll(P, -2, 1); a = np.abs(g[:, 0, 0] * g[:, 1, 1] - g[:, 0, 1] * g[:, 1, 0]) / 2
    for i in range(3):
        np.add.at(b, T[:, i], a / 3)
        for j in range(3): np.add.at(A, (T[:, i], T[:, j]), (g[:, i] * g[:, j]).sum(1) / np.maximum(4 * a, 1e-30))
    h = np.zeros(len(q)); h[n:] = np.linalg.solve(A[n:, n:], b[n:]) if len(q) > n else 0; return q, T, h / max(h.max(), 1e-30)
def _over(x, q, T, h):
    "The height of such a skin at other points."
    a, b, c = (q[T[:, i]] for i in range(3)); w = lambda u, v, p: (v[:, 0] - u[:, 0]) * (p[:, None, 1] - u[:, 1]) - (v[:, 1] - u[:, 1]) * (p[:, None, 0] - u[:, 0]); k = np.stack([w(b, c, x), w(c, a, x), w(a, b, x)], -1); k = k / np.maximum(np.abs(k.sum(-1, keepdims=True)), 1e-30); i = k.min(-1).argmax(1); k = np.clip(k[np.arange(len(x)), i], 0, 1); return (h[T[i]] * k).sum(1) / k.sum(1)
def _socket(mesh, origin, d, radius, depth, which, drawn, skip):
    "How far from `origin`, the bar's other point, along `d` its end lies when it stops inside `mesh`, with its whole rim covered. `drawn`: where its own point is; `skip`: walls before this do not count unless that lies in them."
    t = X.BVHTree._of(mesh); u = np.cross(d, (0, 1, 0) if abs(d[1]) < .9 else (1, 0, 0)); u /= np.linalg.norm(u); v = np.cross(d, u); far = float(np.linalg.norm(np.ptp(verts(mesh), 0)))
    def walls(o):  # the stretches of the line from o that lie inside: (in, out)
        hits, at = [], 0.0
        while len(hits) < 200:
            h = t.ray_cast(o + d * at, d)
            if h[0] is None: break
            hits.append((at + h[3], 1 if np.asarray(h[1]) @ d < 0 else -1)); at = hits[-1][0] + 1e-6 * far
        k = -sum(s for _, s in hits); out, begin = [], 0.0
        for x, s in hits:
            if k <= 0 < k + s: begin = x
            if k > 0 >= k + s: out.append((begin, x))
            k += s
        return out, bool(hits)
    axis, met = walls(origin); rim = [walls(origin + (u * math.cos(k * math.pi / 4) + v * math.sin(k * math.pi / 4)) * radius)[0] for k in range(8)]; ahead = [w for w in axis if w[0] > 0]; own = [w for w in ahead if w[0] <= drawn <= w[1]]; pick = own or [w for w in ahead if w[0] > skip] or ahead; other = 'start' if which == 'end' else 'end'
    if not pick:
        if axis: raise Error(f'bar: its {other} point lies inside the mesh that its {which} should go into; put that point outside')
        if any(rim): raise Error(f'bar: its {which} only grazes the mesh it should go into; aim nearer to its middle, {tuple(_mid(mesh).round(4).tolist())}')
        if met: raise Error(f'bar: its {which} meets a mesh that is not closed there, so it has no inside to stop in')
        n = t.find_nearest(origin + d * max((np.asarray(_mid(mesh)) - origin) @ d, 0)); behind = t.ray_cast(origin, -d)[0] is not None
        raise Error(f'bar: its {which} misses the mesh it should go into' + (f': that lies behind its {other} point' if behind else '' if n[0] is None else f'; the nearest point of that mesh to its axis is {tuple(round(float(q), 4) for q in n[0])}, aim there'))
    x, y = pick[0]; rim = [next((w for w in l if w[0] < y and w[1] > x), None) for l in rim]
    if None in rim: raise Error(f'bar: its {which} only grazes the mesh it should go into; aim nearer to its middle, {tuple(_mid(mesh).round(4).tolist())}')
    lo, hi = max(x, *(w[0] for w in rim)), min(y, *(w[1] for w in rim))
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
def stand(what: Mesh | Points, *, bend: float | None = None, lean: float = 0.0, of: Mesh | None = None) -> Any:
    """Puts a flat plate upright: its x stays, its y becomes the height, its top face looks to the front (-Y), and the middle of its thickness stands on y = 0.
    `bend` is the radius it is curved with as seen from above (the ends come forward; negative: they go back), about x = 0; `lean` tips the top backwards, in
    degrees. The thickness stays square to the surface; width and height come out as drawn. Move it afterwards with `transform`.
    An array of (x, height) points instead of a mesh gives the places of these points in the middle of the thickness: where to aim a `bar`; with `lean`,
    give the flat plate as `of` too, for its thickness and height count. A plate too coarse for its bend is divided further. To fold sheet along a line use `sheet`."""
    k = math.tan(math.radians(lean)); is_mesh = isinstance(what, X.MeshData)
    if bend is not None and abs(bend) < 1e-9: raise Error('stand: the bend radius cannot be 0')
    base = what if is_mesh else of
    if base is not None and bend is not None:
        t = float(np.ptp(verts(base)[:, 2]))
        if abs(bend) < t * .51: raise Error(f'stand: a bend radius of {abs(bend):g} to the middle of a plate {t:g} thick folds its inner side; take more than {t / 2:g}')
        if is_mesh: what = _finer(what, abs(bend))
    if not is_mesh and lean and of is None: import warnings; warnings.warn('stand: how high points come to lie in a leaning plate depends on its thickness and height; give it too: stand(points, lean=, of=flat_plate)', stacklevel=2)
    p = verts(what).astype('f8') if is_mesh else np.asarray(what, 'f8'); flat = p.ndim == 1; p = np.atleast_2d(p); own = len(p)
    if not is_mesh and of is not None: q = verts(of).astype('f8'); mid = (q[:, 2].min() + q[:, 2].max()) / 2; p = np.concatenate([q, np.c_[p[:, :2], np.full(own, mid)]]); is_mesh = True  # they go where the plate's own points go
    u, v, w = p[:, 0], p[:, 1], (p[:, 2] - (p[:, 2].min() + p[:, 2].max()) / 2 if is_mesh else np.zeros(len(p)))
    if bend is not None and np.abs(u).max() > abs(bend) * math.pi: raise Error(f'stand: the plate is longer than a full circle of radius {abs(bend):g}')
    near = bend is not None and np.abs(u).max() < abs(bend) * .95  # then x stays x, else it is the length along the curve
    def lay(u):
        a = (np.arcsin(np.clip(u / bend, -1, 1)) if near else u / bend) if bend is not None else np.zeros(len(u)); side = np.stack([np.sin(a), np.cos(a), -k * np.cos(a)], 1); side /= np.linalg.norm(side, axis=1)[:, None]; return a, side
    a, side = lay(u)
    def put(h): return np.stack([bend * np.sin(a) if bend is not None else u, k * h - (bend * (1 - np.cos(a)) if bend is not None else 0), h], 1) - side * w[:, None]
    h = v
    if is_mesh:
        body = slice(None) if of is None or isinstance(what, X.MeshData) else slice(len(p) - own); lo, tall = v[body].min(), np.ptp(v[body])
        if near:
            wide, mid, k0 = np.ptp(u[body]), (u[body].max() + u[body].min()) / 2, 1.0
            for _ in range(5): k0 *= wide / np.ptp(put(h)[body, 0]); a, side = lay(mid + (u - mid) * k0)
        for _ in range(4): z = put(h)[body, 2]; h = (h - z.min()) * (tall / max(np.ptp(z), 1e-30)) + lo
        h = h + lo - put(h)[body, 2].min()
    q = put(h)
    if isinstance(what, X.MeshData): return move_verts(what, q)
    q = q[-own:]; return q[0] if flat else q
def _finer(mesh, r):
    "Cut across x where faces are too wide for a bend of radius r."
    P = verts(mesh).astype('f8'); x = P[:, 0]; whole = float(np.ptp(x)); step = whole / max(_steps(r, min(whole / r, 6.2)), 1); e = edges(mesh); a, b = np.sort(x[e], 1).T; long = b - a > step * 1.3
    if not long.any(): return mesh
    at = np.sort(np.r_[a[long], b[long], x.min(), x.max()]); at = at[np.r_[True, np.diff(at) > step * .3]]  # the columns that are there already
    for c, d in zip(at, at[1:]):
        n = int(math.ceil((d - c) / step - .3))
        for k in range(1, n): mesh = _op(mesh, 'bisect_plane', plane_co=[c + (d - c) * k / n, 0, 0], plane_no=[1, 0, 0], dist=step * .02)
    return mesh
