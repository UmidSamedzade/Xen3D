"""`bmesh.ops`: operators on a BMesh. Names and arguments are Blender's; results come back as dicts of elements."""
import json, os
from _xen3d_lazy import np
import _xen3d as X
from mathutils import Matrix, Vector
from .types import BMesh, BMVert, BMEdge, BMFace, BMLoop, _ElemSeq


def _split(g):
    v, e, f = [], [], []
    for x in g: (v if isinstance(x, BMVert) else e if isinstance(x, BMEdge) else f).append(x._live() and x._i)
    return v, e, f
def _ids(l):
    if isinstance(l, _ElemSeq): return l._core().all(l._d)  # all of them: no wrappers needed
    out = []
    for x in l: x._live(); out.append(x._i)
    return out


def _call(bm, name, kw):
    a = {}
    for k, v in kw.items():
        if k in ('geom', 'input'): a['verts'], a['edges'], a['faces'] = _split(v)
        elif k in ('verts', 'edges', 'faces', 'loops') : a[k] = _ids(v)
        elif k == 'delimit': a[k] = sorted(v)
        else: a[k] = v
    maps, v, e, f, n = bm._c.op(name, a); bm._moved(maps)
    if name == 'extrude_face_region' and not a['use_keep_orig']:
        for x in kw['geom']:  # replaced by the new cap, not moved
            if isinstance(x, BMFace): x._i = -1
    [bm._c.number(d) for d in range(3)]
    return [bm._e(0, i) for i in v], [bm._e(1, i) for i in e], [bm._e(2, i) for i in f], n


# How each operator names its results: key -> which of vertices, edges, faces.
_OUT = {'bisect_plane': {'geom_cut': 've', 'geom': 'vef'}, 'duplicate': {'geom': 'vef'}, 'split': {'geom': 'vef'}, 'extrude_face_region': {'geom': 'vef'}, 'extrude_edge_only': {'geom': 'vef'}, 'extrude_discrete_faces': {'faces': 'f'}, 'extrude_vert_indiv': {'edges': 'e', 'verts': 'v'}, 'spin': {'geom_last': 'vef'}, 'bridge_loops': {'faces': 'f', 'edges': 'e'}, 'holes_fill': {'faces': 'f'}, 'edgeloop_fill': {'faces': 'f'}, 'contextual_create': {'faces': 'f', 'edges': 'e'}, 'inset_individual': {'faces': 'f'}, 'inset_region': {'faces': 'f'}, 'poke': {'verts': 'v', 'faces': 'f'}, 'connect_verts': {'edges': 'e'}, 'connect_vert_pair': {'edges': 'e'}, 'convex_hull': {'geom': 'vef'}, 'mirror': {'geom': 'vef'}, 'connect_verts_concave': {'edges': 'e', 'faces': 'f'}, 'connect_verts_nonplanar': {'edges': 'e', 'faces': 'f'}, 'edgenet_fill': {'faces': 'f'}, 'edgenet_prepare': {'edges': 'e'}, 'grid_fill': {'faces': 'f'}, 'offset_edgeloops': {'edges': 'e'}, 'planar_faces': {'geom': 'vef'}, 'subdivide_edgering': {'faces': 'f'}, 'triangle_fill': {'geom': 'vef'}, 'wireframe': {'faces': 'f'}, 'subdivide_edges': {'geom_inner': 'vef', 'geom_split': 'e', 'geom': 'vef'}}
_NONE = ('remove_doubles', 'recalc_face_normals', 'reverse_faces', 'dissolve_degenerate', 'delete', 'dissolve_verts', 'dissolve_edges', 'collapse', 'split_edges', 'circularize', 'flatten', 'flip_quad_tessellation', 'smooth_laplacian_vert', 'space_edge_loops_evenly', 'unsubdivide')


class Result(dict):
    "What an operator gives back; a slot of Blender's that is not filled here says so."
    def __init__(self, name, d): super().__init__(d); self._n = name
    def __missing__(self, k): raise KeyError(f"bmesh.ops.{self._n} gives no '{k}' in Xen3D; it gives: {', '.join(self)}")


def _copies(old, new):
    "Blender's maps from each element to its copy and back."
    return {a: b for x, y in zip(old, new) for a, b in ((x, y), (y, x))}
def _run(bm, name, kw):
    if name == 'duplicate' and kw.get('dest') is None or name == 'convex_hull': kw = {**kw, **{k: list(kw[k]) for k in ('geom', 'input') if k in kw}}; given = kw.get('geom', kw.get('input', []))
    if name == 'duplicate' and kw.get('dest') is None: return Result(name, _duplicate(bm, kw, given))
    if name == 'convex_hull': return Result(name, _hull(bm, kw, given))
    r = _result(bm, name, kw); return r if type(r) is not dict else Result(name, r)
def _duplicate(bm, kw, given):
    kind = lambda l, c: [x for x in l if isinstance(x, c)]; v, e, f = (kind(given, c) for c in (BMVert, BMEdge, BMFace)); inside = set(f); edge = [x for x in e if x.link_faces and any(y not in inside for y in x.link_faces) and any(y in inside for y in x.link_faces)]
    ends = {y for x in e for y in x.verts}; lone = [x for x in v if x not in ends]; geom = _result(bm, 'duplicate', kw)['geom']; nv, ne, nf = (kind(geom, c) for c in (BMVert, BMEdge, BMFace)); out = {'geom_orig': given, 'geom': geom}
    # The copies come in the order of the elements, not of the list.
    order = lambda l: sorted({x.index: x for x in l}.values(), key=lambda x: x.index); known = [(order(a), order(b)) for a, b in ((v, nv), (e, ne), (f, nf))]
    if all(len(a) == len(b) for a, b in known):
        vm, em, fm = (_copies(a, b) for a, b in known)
        if all(vm[a].co == a.co for a in known[0][0]) and all({vm[p] for p in a.verts if p in vm} <= set(m[a].verts) for m, (l, _) in ((em, known[1]), (fm, known[2])) for a in l): out.update(vert_map=vm, edge_map=em, face_map=fm, boundary_map={x: em[x] for x in edge}, isovert_map={x: vm[x] for x in lone})
    return out
def _hull(bm, kw, given):
    g = _result(bm, 'convex_hull', kw)['geom']; on = set(g); inner = [x for x in given if x.is_valid and x not in on]; inn = set(inner)
    # Unused: what may be deleted without breaking a face or edge that was not given.
    free = lambda x: all(y in inn for y in (*getattr(x, 'link_edges', ()), *getattr(x, 'link_faces', ())))
    return {'geom': g, 'geom_interior': inner, 'geom_unused': [x for x in inner if free(x)], 'geom_holes': [x for x in given if x.is_valid and x in on and not isinstance(x, BMVert)]}
def _result(bm, name, kw):
    if not isinstance(bm, BMesh): raise TypeError(f'bmesh.ops.{name}(): argument 1, expected a BMesh, not {type(bm).__name__}')
    if name == 'triangulate':
        given = list(kw.get('faces', ())); v, e, f, _ = _call(bm, name, {**kw, 'faces': given}); return {'edges': [], 'faces': [x for x in given if x.is_valid], 'face_map': {}, 'face_map_double': {}}
    if name in ('join_triangles', 'dissolve_limit', 'dissolve_faces'): given = list(kw.get('faces', ())); _call(bm, name, kw); return {'faces': [x for x in given if x.is_valid]} if name != 'dissolve_limit' else {'region': []}
    if name == 'extrude_face_region': kw = {**kw, 'geom': list(kw.get('geom', ()))}; kw['use_keep_orig'] = kw.get('use_keep_orig', False) or all(isinstance(x, BMFace) for x in kw['geom'])  # Blender drops the old faces only when their edges are given too
    if name == 'edgenet_prepare': given = list(kw.get('edges', ())); kw = {**kw, 'edges': given}
    v, e, f, n = _call(bm, name, kw)
    if name == 'edgenet_prepare': e = [*(x for x in given if x.is_valid), *e]
    if name not in _OUT: return None  # as Blender: no slots, no dict
    return {k: (v if 'v' in w else []) + (e if 'e' in w else []) + (f if 'f' in w else []) for k, w in _OUT.get(name, {}).items()}


def _add(bm, kind, args, matrix, calc_uvs, key='verts'):
    p = X.primitive(kind, args)
    if matrix is not None: X.mesh_transform(p, matrix)
    if not calc_uvs: [X.mesh_remove_attribute(p, u) for u in X.mesh_uvs(p)[0]]
    n = [bm._c.len(d) for d in range(3)]; bm._moved(bm._c.append(p)); [bm._c.number(d) for d in range(3)]; c = X.mesh_counts(p); r = [[bm._e(d, i) for i in range(n[d], n[d] + c[d])] for d in range(3)]
    return {'verts': r[0], 'faces': r[2]} if key == 'faces' else {'verts': r[0]}
def create_cube(bm, *, size=0.0, matrix=None, calc_uvs=False): return _add(bm, 'cube', {'size': size}, matrix, calc_uvs)
def create_grid(bm, *, x_segments=1, y_segments=1, size=0.0, matrix=None, calc_uvs=False): return _add(bm, 'grid', {'x': x_segments, 'y': y_segments, 'size': 2 * size}, matrix, calc_uvs)
def create_uvsphere(bm, *, u_segments=0, v_segments=0, radius=0.0, matrix=None, calc_uvs=False): return _add(bm, 'uv_sphere', {'segments': u_segments, 'rings': v_segments, 'radius': radius}, matrix, calc_uvs)
def create_icosphere(bm, *, subdivisions=0, radius=0.0, matrix=None, calc_uvs=False): return _add(bm, 'ico_sphere', {'subdivisions': subdivisions, 'radius': radius}, matrix, calc_uvs)
def _cap(ends, tris): return 'NOTHING' if not ends else 'TRIFAN' if tris else 'NGON'
def create_cone(bm, *, cap_ends=False, cap_tris=False, segments=0, radius1=0.0, radius2=0.0, depth=0.0, matrix=None, calc_uvs=False): return _add(bm, 'cone', {'vertices': segments, 'radius1': radius1, 'radius2': radius2, 'depth': depth, 'cap': _cap(cap_ends, cap_tris)}, matrix, calc_uvs)
def create_circle(bm, *, cap_ends=False, cap_tris=False, segments=0, radius=0.0, matrix=None, calc_uvs=False): return _add(bm, 'circle', {'vertices': segments, 'radius': radius, 'cap': _cap(cap_ends, cap_tris)}, matrix, calc_uvs)
def create_vert(bm, *, co=(0, 0, 0)): return {'vert': [bm.verts.new(co)]}
def _pts(verts): v = list(verts); return v, np.array([x.co[:] for x in v], 'f8').reshape(-1, 3)
def _move(v, p): [setattr(x, 'co', q) for x, q in zip(v, p.tolist())]
def translate(bm, *, vec=(0, 0, 0), space=None, verts=(), use_shapekey=False): transform(bm, matrix=Matrix.Translation(vec), space=space, verts=verts)
def scale(bm, *, vec=(1, 1, 1), space=None, verts=(), use_shapekey=False): transform(bm, matrix=Matrix.Diagonal((*vec, 1.0)), space=space, verts=verts)
def rotate(bm, *, cent=(0, 0, 0), matrix=None, verts=(), space=None, use_shapekey=False): c = Matrix.Translation(cent); transform(bm, matrix=c @ Matrix(matrix).to_4x4() @ c.inverted(), space=space, verts=verts)
def transform(bm, *, matrix=None, space=None, verts=(), use_shapekey=False):
    m = Matrix(matrix).to_4x4()
    if space is not None and len(space) == 4: m = Matrix(space).inverted() @ m @ Matrix(space)
    bm._c.transform(m, _ids(verts))
def smooth_vert(bm, *, verts=(), factor=0.5, mirror_clip_x=False, mirror_clip_y=False, mirror_clip_z=False, clip_dist=0.0, use_axis_x=False, use_axis_y=False, use_axis_z=False):
    new = {}
    for v in verts:
        e = v.link_edges
        if e: c = sum((x.other_vert(v).co for x in e), Vector((0, 0, 0))) / len(e); o = v.co; new[v] = [o[i] + (c[i] - o[i]) * factor if a else o[i] for i, a in enumerate((use_axis_x, use_axis_y, use_axis_z))]
    for v, c in new.items(): v.co = c
def pointmerge(bm, *, verts=(), merge_co=(0, 0, 0)):
    v = list(verts)
    if len(v) < 1: return
    for x in v: x.co = merge_co
    weld_verts(bm, targetmap={x: v[0] for x in v[1:]})
def weld_verts(bm, *, targetmap={}, use_centroid=False):
    _ = bm._mesh(); t = list(range(len(bm.verts)))
    for a, b in targetmap.items(): t[a._i] = b._i
    maps, *_x = bm._c.op('weld_verts', {'target': t}); bm._moved(maps)
def find_doubles(bm, *, verts=(), keep_verts=(), use_connected=False, dist=0.0):
    from mathutils.kdtree import KDTree
    v = list(verts); keep = set(keep_verts); t = KDTree(len(v)); [t.insert(x.co, i) for i, x in enumerate(v)]; t.balance(); out = {}
    for i, x in enumerate(v):
        if x in out: continue
        for _, j, _d in t.find_range(x.co, dist):
            if j > i and v[j] not in out and v[j] not in keep and v[j] not in out.values(): out[v[j]] = x
    return {'targetmap': out}
def bevel(bm, *, geom=(), offset=0.0, offset_type='OFFSET', profile_type='SUPERELLIPSE', segments=0, profile=0.5, affect='VERTICES', clamp_overlap=False, material=-1, loop_slide=False, mark_seam=False, mark_sharp=False, harden_normals=False, face_strength_mode='NONE', miter_outer='SHARP', miter_inner='SHARP', spread=0.1, custom_profile=None, vmesh_method='ADJ'):
    from bpy import _state as S
    if custom_profile is not None or profile_type == 'CUSTOM': raise X.Error('not supported by Xen3D: bmesh.ops.bevel with a custom profile')
    v, e, _f = _split(geom); m = bm._mesh(); v, e, _f = _split([x for x in geom if x.is_valid]); n = X.mesh_counts(m)
    maps, faces = bm._c.bevel(v, e, {'width': offset, 'width_pct': offset, 'offset_type': offset_type, 'segments': max(segments, 1), 'profile': profile, 'affect': affect, 'use_clamp_overlap': clamp_overlap, 'material': material, 'loop_slide': loop_slide, 'mark_seam': mark_seam, 'mark_sharp': mark_sharp, 'harden_normals': harden_normals, 'face_strength_mode': 'FSTR_NONE' if face_strength_mode == 'NONE' else 'FSTR_' + face_strength_mode.replace('FSTR_', ''), 'miter_outer': 'MITER_' + miter_outer, 'miter_inner': 'MITER_' + miter_inner, 'spread': spread, 'vmesh_method': vmesh_method})
    bm._moved(maps); f = [bm._e(2, i) for i in faces]; return {'faces': f, 'edges': list({x for y in f for x in y.edges}), 'verts': list({x for y in f for x in y.verts})}
def object_load_bmesh(bm, *, scene=None, object=None): object.data and bm.from_mesh(object.data)
def mesh_to_bmesh(bm, *, mesh=None, object=None, use_add_key_index=False): bm.from_mesh(mesh)
def bmesh_to_mesh(bm, *, mesh=None, object=None): bm.to_mesh(mesh)
def rotate_edges(bm, *, edges=(), use_ccw=False): _, e, _, _ = _call(bm, 'rotate_edges', {'edges': edges, 'use_ccw': use_ccw}); return {'edges': e}
def solidify(bm, *, geom=(), thickness=0.0): v, e, f, _ = _call(bm, 'solidify', {'faces': [x for x in geom if isinstance(x, BMFace)], 'thickness': thickness}); return {'geom': [*v, *e, *f]}
def beautify_fill(bm, *, faces=(), edges=(), use_restrict_tag=False, method='AREA'):
    _, e, _, _ = _call(bm, 'beautify_fill', {'faces': faces, 'edges': edges, 'method': method, 'use_restrict_tag': use_restrict_tag}); return {'geom': [*e, *dict.fromkeys(f for x in e for f in x.link_faces)]}
def bisect_edges(bm, *, edges=(), cuts=0, edge_percents={}):
    """Puts `cuts` vertices on each edge; with one cut at the share given for it."""
    from .utils import edge_split
    out = []
    for e in list(edges):
        a = e.verts[0]; left = e; v = a
        for i in range(cuts):
            t = edge_percents.get(e, .5) if cuts == 1 else 1 / (cuts + 1 - i); new, v = edge_split(left, v, t); left = new if v in new.verts and a not in new.verts else left; out += [v, new]
            left = next(x for x in v.link_edges if a not in x.verts); a = v
        if cuts: out.append(left)
    return {'geom_split': out}


# ---- data of face corners ----
def _loop_layers(bm, kinds=('uv', 'float_color', 'color')): return [l for k in kinds for l in getattr(bm.loops.layers, k).values()]
def _get(l, k): v = l[k]; return v.uv.copy() if hasattr(v, 'uv') else v[:]
def _put(l, k, v):
    if hasattr(l[k], 'uv'): l[k].uv = v
    else: l[k] = v
def _turn(bm, faces, layer, step):
    """The values of each face move on by `step` corners; None turns their order round."""
    if layer is None: return
    for f in faces: l = list(f.loops); n = len(l); v = [_get(x, layer) for x in l]; [_put(x, layer, v[(i - step) % n] if step is not None else v[n - 1 - i]) for i, x in enumerate(l)]
def _colors(bm, i): c = _loop_layers(bm, ('float_color', 'color')); return c[i] if i < len(c) else None
def rotate_uvs(bm, *, faces=(), use_ccw=False): _turn(bm, faces, bm.loops.layers.uv.active, -1 if use_ccw else 1)
def reverse_uvs(bm, *, faces=()): _turn(bm, faces, bm.loops.layers.uv.active, None)
def rotate_colors(bm, *, faces=(), use_ccw=False, color_index=0): _turn(bm, faces, _colors(bm, color_index), -1 if use_ccw else 1)
def reverse_colors(bm, *, faces=(), color_index=0): _turn(bm, faces, _colors(bm, color_index), None)
def average_vert_facedata(bm, *, verts=()):
    """All corners at the vertices take the middle of the range of their values."""
    l = [x for v in verts for x in v.link_loops]
    for k in _loop_layers(bm) if l else ():
        m = [(min(c) + max(c)) / 2 for c in zip(*(_get(x, k) for x in l))]; [_put(x, k, m) for x in l]
def pointmerge_facedata(bm, *, verts=(), vert_target=None):
    """The corners at the vertices take the mean of those at the target vertex."""
    t = list(vert_target.link_loops) if vert_target is not None else []
    for k in _loop_layers(bm) if t else (): m = [sum(c) / len(t) for c in zip(*(_get(x, k) for x in t))]; [_put(l, k, m) for v in verts for l in v.link_loops]
def collapse_uvs(bm, *, edges=()):
    """The UVs along the edges come together, each group of joined corners in its mean."""
    e = list(edges); up = {}
    def root(x):
        while up.setdefault(x, x) != x: x = up[x]
        return x
    for x in e:
        for l in x.link_loops: up[root(l)] = root(l.link_loop_next)
    vert = {}
    for k in _loop_layers(bm):
        groups = {}
        for l in list(up): groups.setdefault(root(l), []).append(l)
        for g in groups.values(): a = [_get(l, k) for l in g]; m = [(min(c) + max(c)) / 2 for c in zip(*a)]; [_put(l, k, m) for l in g]
def face_attribute_fill(bm, *, faces=(), use_normals=False, use_data=False):
    """Faces take direction and data after the neighbours that are not in the list, from the border inwards."""
    todo = dict.fromkeys(faces); wave = [(f, l) for f in todo for l in reversed(f.loops) if any(x.face not in todo for x in l.edge.link_loops if x != l)]; kinds = _loop_layers(bm)
    while wave:
        after = []; turn = []
        for f, l in wave:
            if f not in todo: continue
            o = next((x for x in l.edge.link_loops if x != l and x.face not in todo), None)
            if o is None: continue
            after.append(f)
            if use_data:
                f.material_index = o.face.material_index; f.smooth = o.face.smooth; at = {o.vert: o, o.link_loop_next.vert: o.link_loop_next}
                for x in f.loops:
                    s = at.get(x.vert) or min((o, o.link_loop_next), key=lambda y: (y.vert.co - x.vert.co).length)
                    for k in kinds: _put(x, k, _get(s, k))
            if use_normals and o.vert == l.vert: f.normal_flip()
            todo.pop(f)
        wave = [(g, l) for f in after for e in f.edges for g in e.link_faces if g in todo for l in g.loops if l.edge == e]
    return {'faces_fail': list(todo)}
def region_extend(bm, *, geom=(), use_contract=False, use_faces=False, use_face_step=False):
    """What a step outwards (or inwards) adds to the region (or takes from it)."""
    on = set(geom); v = {x for x in on if isinstance(x, BMVert)}; e = {x for x in on if isinstance(x, BMEdge)}; f = {x for x in on if isinstance(x, BMFace)}; out = {}
    v = sorted(v, key=lambda x: x._i)
    if use_faces:
        near = lambda x: (g for w in x.verts for g in w.link_faces) if use_face_step else (g for w in x.edges for g in w.link_faces)
        if use_contract: out = dict.fromkeys(x for x in f if any(g not in f for g in near(x)))
        else: out = dict.fromkeys(g for x in f for g in near(x) if g not in f)
        return {'geom': list(out)}
    if use_contract:
        for x in v:
            if any(g not in f for g in x.link_faces) if use_face_step else any(y not in e for y in x.link_edges): out[x] = None; out.update(dict.fromkeys(x.link_edges))
        return {'geom': list(out)}
    for x in v:  # Blender gives the members of the region that a step meets as well
        if use_face_step:
            for g in x.link_faces: g in out or out.update(dict.fromkeys([g, *g.verts, *g.edges]))
        for y in x.link_edges:
            if y not in out: out[y] = None; out.setdefault(y.other_vert(x))
    return {'geom': list(out)}

_names = None
def __getattr__(n):
    global _names
    if n[:2] == '__': raise AttributeError(n)
    if n not in _OUT and n not in _NONE and n not in ('triangulate', 'join_triangles', 'dissolve_limit', 'dissolve_faces', 'symmetrize'):
        if _names is None: _names = json.load(open(os.path.join(os.path.dirname(__file__), '_ops.json')))
        if n not in _names:
            from bpy._rna import nearest
            raise AttributeError(f"bmesh.ops has no operator '{n}'{nearest(n, _names)}")
        raise X.Error(f'not supported by Xen3D: bmesh.ops.{n}()')
    def f(bm, **kw): return _run(bm, n, kw)
    f.__name__ = n; globals()[n] = f; return f
