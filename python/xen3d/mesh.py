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
    return X.MeshData(np.asarray(verts, 'f4').reshape(-1, 3), [list(map(int, f)) for f in faces], [list(map(int, e)) for e in edges], name)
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
def move_verts(mesh: Mesh, positions: Points) -> Mesh: "The same mesh with new vertex positions."; m = copy(mesh); X.mesh_assign(m, 'v.co', np.asarray(positions, 'f4').ravel()); return m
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
    return modify(o, 'WEIGHTED_NORMAL', keep_sharp=True) if weighted else o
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
