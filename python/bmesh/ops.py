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
    if isinstance(l, _ElemSeq): return l._core().ids(l._d)  # all of them: no wrappers needed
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
_OUT = {'bisect_plane': {'geom_cut': 've', 'geom': 'vef'}, 'duplicate': {'geom': 'vef'}, 'split': {'geom': 'vef'}, 'extrude_face_region': {'geom': 'vef'}, 'extrude_edge_only': {'geom': 'vef'}, 'extrude_discrete_faces': {'faces': 'f'}, 'extrude_vert_indiv': {'edges': 'e', 'verts': 'v'}, 'spin': {'geom_last': 'vef'}, 'bridge_loops': {'faces': 'f', 'edges': 'e'}, 'holes_fill': {'faces': 'f'}, 'edgeloop_fill': {'faces': 'f'}, 'contextual_create': {'faces': 'f', 'edges': 'e'}, 'inset_individual': {'faces': 'f'}, 'inset_region': {'faces': 'f'}, 'poke': {'verts': 'v', 'faces': 'f'}, 'connect_verts': {'edges': 'e'}, 'connect_vert_pair': {'edges': 'e'}, 'convex_hull': {'geom': 'vef'}, 'mirror': {'geom': 'vef'}, 'subdivide_edges': {'geom_inner': 'vef', 'geom_split': 'e', 'geom': 'vef'}}
_NONE = ('remove_doubles', 'recalc_face_normals', 'reverse_faces', 'dissolve_degenerate', 'delete', 'dissolve_verts', 'dissolve_edges', 'collapse', 'split_edges')


def _run(bm, name, kw):
    if not isinstance(bm, BMesh): raise TypeError(f'bmesh.ops.{name}(): argument 1, expected a BMesh, not {type(bm).__name__}')
    if name == 'triangulate':
        given = list(kw.get('faces', ())); v, e, f, _ = _call(bm, name, {**kw, 'faces': given}); return {'edges': [], 'faces': [x for x in given if x.is_valid], 'face_map': {}, 'face_map_double': {}}
    if name in ('join_triangles', 'dissolve_limit', 'dissolve_faces'): given = list(kw.get('faces', ())); _call(bm, name, kw); return {'faces': [x for x in given if x.is_valid]} if name != 'dissolve_limit' else {'region': []}
    if name == 'extrude_face_region': kw = {**kw, 'geom': list(kw.get('geom', ()))}; kw['use_keep_orig'] = kw.get('use_keep_orig', False) or all(isinstance(x, BMFace) for x in kw['geom'])  # Blender drops the old faces only when their edges are given too
    v, e, f, n = _call(bm, name, kw)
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
    maps, faces = bm._c.bevel(v, e, {'width': offset, 'offset_type': offset_type, 'segments': max(segments, 1), 'profile': profile, 'affect': affect, 'use_clamp_overlap': clamp_overlap, 'material': material, 'loop_slide': loop_slide, 'mark_seam': mark_seam, 'mark_sharp': mark_sharp, 'harden_normals': harden_normals, 'face_strength_mode': 'FSTR_NONE' if face_strength_mode == 'NONE' else 'FSTR_' + face_strength_mode.replace('FSTR_', ''), 'miter_outer': 'MITER_' + miter_outer, 'miter_inner': 'MITER_' + miter_inner, 'spread': spread, 'vmesh_method': vmesh_method})
    bm._moved(maps); f = [bm._e(2, i) for i in faces]; return {'faces': f, 'edges': list({x for y in f for x in y.edges}), 'verts': list({x for y in f for x in y.verts})}
def object_load_bmesh(bm, *, scene=None, object=None): object.data and bm.from_mesh(object.data)
def mesh_to_bmesh(bm, *, mesh=None, object=None, use_add_key_index=False): bm.from_mesh(mesh)
def bmesh_to_mesh(bm, *, mesh=None, object=None): bm.to_mesh(mesh)
def solidify(bm, *, geom=(), thickness=0.0):
    g = [x for x in geom if isinstance(x, BMFace)]
    if len(g) < len(bm.faces): raise X.Error('not supported by Xen3D: bmesh.ops.solidify on part of the mesh')
    from xen3d.mesh import modify
    m = modify(bm._mesh(), 'SOLIDIFY', thickness=thickness, use_even_offset=True); bm.clear(); bm._moved(bm._c.append(m)); return {'geom': [*bm.verts, *bm.edges, *bm.faces]}
def rotate_edges(bm, *, edges=(), use_ccw=False): raise X.Error('not supported by Xen3D: bmesh.ops.rotate_edges')
def region_extend(bm, *, geom=(), use_contract=False, use_faces=False, use_face_step=False): raise X.Error('not supported by Xen3D: bmesh.ops.region_extend')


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
