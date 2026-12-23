"""What changes the shape or the data of the mesh in edit mode."""
from .base import *
from .mesh import _mesh, _picked
from .select import KINDS, _mode, _low, _step, _get, _hidden, _live, _history, _active_of, _put, _ev, _co, _loops, _edge_faces, _column

SELS = ('v.select', 'e.select', 'p.select')
def _none(): return NO
def _chosen(m): return {k: np.flatnonzero(_get(m, s)) for k, s in zip(('verts', 'edges', 'faces'), SELS)}
def _do(name, m=None, **k):
    """An operator of `bmesh.ops` straight on the mesh. Gives the new vertices, edges, faces and a count."""
    return X.mesh_edit(m or _mesh(), name, {a: v.astype('i4') if hasattr(v, 'astype') else v for a, v in k.items() if v is not None})
def _pick_only(m, v=(), e=(), f=()):
    """Chooses exactly these elements, with what belongs to them, whatever the selection mode."""
    n = X.mesh_counts(m); s = [np.zeros(c, bool) for c in n[:3]]
    for a, i in zip(s, (v, e, f)):
        if len(i): a[np.asarray(i, 'i8')] = True
    lv, le, c, lf = _loops(m); on = s[2][lf]; s[0][lv[on]] = True; s[1][le[on]] = True; s[0][_ev(m)[s[1]].ravel()] = True
    for k, a in zip(SELS, s): X.mesh_assign(m, k, a)
    if _low() < 2: _step('flush', m)  # in face mode vertices and edges stay chosen without a face, as in Blender
def _ends(ev, e): return np.unique(ev[np.asarray(e, 'i8')])
def _raise(m):
    """Chooses what lies wholly between chosen vertices."""
    v = _get(m, SELS[0]).astype(bool); X.mesh_assign(m, SELS[1], v[_ev(m)].all(1)); lv, _, n, lf = _loops(m); X.mesh_assign(m, SELS[2], np.bincount(lf, ~v[lv], len(n)) == 0)
def _unpick(m): [X.mesh_assign(m, k, np.zeros(c, bool)) for k, c in zip(SELS, X.mesh_counts(m))]


# ---- moving what was made ----
def _then(k, name):
    """The second half of a macro such as extrude_region_move: its transform with the values given for it."""
    v = dict(k or {}); return _impl['transform.' + name](**v)
def _move(first, **own):
    def f(**k):
        a = {n: v for n, v in k.items() if n[:10] != 'TRANSFORM_'}; r = _impl['mesh.' + first](**{**next(iter(a.values()), {}), **own})
        if r == NO: return NO
        for n, v in k.items():
            if n[:10] == 'TRANSFORM_': _then(v, n.split('_OT_')[1])
    return f


# ---- extrude, inset, bevel ----
def _extrude(use_normal_flip=False, use_dissolve_ortho_edges=False, mirror=False, **k):
    m = _mesh(); c = _chosen(m)
    if not len(c['verts']): return NO
    v, e, f, _ = _do('extrude_region', m, **c, use_normal_flip=use_normal_flip, use_keep_orig=False); _pick_only(m, v, e, f)
op('mesh.extrude_region', 'EDIT_MESH')(_extrude); op('mesh.extrude_context', 'EDIT_MESH')(_extrude)
for _n in ('extrude_region_move', 'extrude_context_move', 'extrude_region_shrink_fatten', 'extrude_manifold'): op('mesh.' + _n, 'EDIT_MESH')(_move('extrude_region'))
@op('mesh.extrude_faces_indiv', 'EDIT_MESH')
def _(**k): m = _mesh(); _, _, f, _ = _do('extrude_discrete_faces', m, faces=_picked(m, SELS[2])); _pick_only(m, f=f)
@op('mesh.extrude_edges_indiv', 'EDIT_MESH')
def _(use_normal_flip=False, **k): m = _mesh(); _, e, f, _ = _do('extrude_edge_only', m, edges=_picked(m, SELS[1]), use_normal_flip=use_normal_flip); _pick_only(m, e=e)
@op('mesh.extrude_verts_indiv', 'EDIT_MESH')
def _(**k): m = _mesh(); v, _, _, _ = _do('extrude_vert_indiv', m, verts=_picked(m, SELS[0])); _pick_only(m, v=v)
op('mesh.extrude_faces_move', 'EDIT_MESH')(_move('extrude_faces_indiv')); op('mesh.extrude_edges_move', 'EDIT_MESH')(_move('extrude_edges_indiv')); op('mesh.extrude_vertices_move', 'EDIT_MESH')(_move('extrude_verts_indiv'))
@op('mesh.extrude_repeat', 'EDIT_MESH')
def _(steps=10, offset=(0, 0, 0), scale_offset=1.0):
    m = _mesh(); d = np.array(offset, 'f8') * scale_offset
    for i in range(steps):
        _extrude(); p = _co(m).copy(); v = _get(m, SELS[0]).astype(bool); p[v] += d; X.mesh_assign(m, 'v.co', p.astype('f4').ravel())
@op('mesh.inset', 'EDIT_MESH')
def _(use_boundary=True, use_even_offset=True, use_relative_offset=False, use_edge_rail=False, thickness=0.0, depth=0.0, use_outset=False, use_select_inset=False, use_individual=False, use_interpolate=True, **k):
    if use_edge_rail: raise RuntimeError('not supported by Xen3D: mesh.inset with use_edge_rail')
    m = _mesh(); f = _picked(m, SELS[2])
    if not len(f): return NO
    n = 'inset_individual' if use_individual else 'inset_region'; more = {} if use_individual else {'use_boundary': use_boundary, 'use_outset': use_outset, 'use_edge_rail': use_edge_rail}
    was = np.zeros(X.mesh_counts(m)[2], bool); was[f] = True; X.mesh_add_attribute(m, '_xen:was', 'BOOLEAN', 'FACE'); X.mesh_assign(m, 'a._xen:was', was)
    _, _, new, _ = _do(n, m, faces=f, use_even_offset=use_even_offset, use_interpolate=use_interpolate, use_relative_offset=use_relative_offset, thickness=thickness, depth=depth, **more)
    w = X.mesh_array(m, 'a._xen:was').astype(bool).copy(); X.mesh_remove_attribute(m, '_xen:was'); w[np.asarray(new, 'i8')] = False
    _pick_only(m, f=new if use_select_inset else np.flatnonzero(w))
@op('mesh.bevel', 'EDIT_MESH')
def _(offset_type='OFFSET', offset=0.0, profile_type='SUPERELLIPSE', offset_pct=0.0, segments=1, profile=0.5, affect='EDGES', clamp_overlap=False, loop_slide=True, mark_seam=False, mark_sharp=False, material=-1, harden_normals=False, face_strength_mode='NONE', miter_outer='SHARP', miter_inner='SHARP', spread=0.1, vmesh_method='ADJ', **k):
    if profile_type == 'CUSTOM': raise RuntimeError('not supported by Xen3D: mesh.bevel with a custom profile')
    m = _mesh(); c = X.BMeshCore(m); e, v = _picked(m, SELS[1]), _picked(m, SELS[0])
    if not len(e if affect == 'EDGES' else v): return NO
    e_ends = _ev(m).copy(); was = _co(m).copy(); (nv, _, _), _f = c.bevel(v.tolist(), e.tolist() if affect == 'EDGES' else [], {'width': offset, 'width_pct': offset_pct, 'offset_type': offset_type, 'segments': max(segments, 1), 'profile': profile, 'affect': affect, 'use_clamp_overlap': clamp_overlap, 'material': material, 'loop_slide': loop_slide, 'mark_seam': mark_seam, 'mark_sharp': mark_sharp, 'harden_normals': harden_normals, 'face_strength_mode': 'FSTR_' + face_strength_mode, 'miter_outer': 'MITER_' + miter_outer, 'miter_inner': 'MITER_' + miter_inner, 'spread': spread, 'vmesh_method': vmesh_method}); n, _ = c.finish(); X.mesh_replace(m, n, keep_materials=True); _unpick(m); nv = np.asarray(nv, 'u4'); s = np.ones(X.mesh_counts(m)[0], bool); at = np.zeros(len(nv), bool); at[_ends(e_ends, e) if affect == 'EDGES' else v] = True; k = nv != 0xffffffff; at[k] &= (was[k] != _co(m)[nv[k]]).any(1); s[nv[k & ~at]] = False; X.mesh_assign(m, SELS[0], s); _raise(m)


# ---- removing ----
@op('mesh.delete', 'EDIT_MESH')
def _(type='VERT'):
    m = _mesh(); c, k = {'VERT': ('VERTS', 0), 'EDGE': ('EDGES', 1), 'FACE': ('FACES', 2), 'EDGE_FACE': ('EDGES_FACES', 1), 'ONLY_FACE': ('FACES_ONLY', 2)}[type]; on = _picked(m, SELS[k])
    if not len(on): return NO
    _do('delete', m, context=c, **{('verts', 'edges', 'faces')[k]: on}); _unpick(m)
@op('mesh.delete_loose', 'EDIT_MESH')
def _(use_verts=True, use_edges=True, use_faces=False):
    m = _mesh()
    if use_faces: lv, le, n, lf = _loops(m); e = _edge_faces(m); f = np.flatnonzero(_get(m, SELS[2]).astype(bool) & (np.bincount(lf, e[le] > 1, len(n)) == 0)); len(f) and _do('delete', m, faces=f, context='FACES')
    if use_edges: e = np.flatnonzero(_get(m, SELS[1]).astype(bool) & (_edge_faces(m) == 0)); len(e) and _do('delete', m, edges=e, context='EDGES')
    if use_verts: v = np.flatnonzero(_get(m, SELS[0]).astype(bool) & (np.bincount(_ev(m).ravel(), minlength=X.mesh_counts(m)[0]) == 0)); len(v) and _do('delete', m, verts=v, context='VERTS')
    _unpick(m)
@op('mesh.dissolve_verts', 'EDIT_MESH')
def _(use_face_split=False, use_boundary_tear=False): m = _mesh(); v = _picked(m, SELS[0]); return _do('dissolve_verts', m, verts=v, use_face_split=use_face_split, use_boundary_tear=use_boundary_tear) and None if len(v) else NO
@op('mesh.dissolve_edges', 'EDIT_MESH')
def _(use_verts=True, angle_threshold=math.pi, use_face_split=False, use_preserve_quads=True): m = _mesh(); e = _picked(m, SELS[1]); return (_do('dissolve_edges', m, edges=e, use_verts=use_verts, use_face_split=use_face_split, angle_threshold=angle_threshold, use_preserve_quads=use_preserve_quads),)[1:] and None if len(e) else NO
@op('mesh.dissolve_faces', 'EDIT_MESH')
def _(use_verts=False): m = _mesh(); f = _picked(m, SELS[2]); return _do('dissolve_faces', m, faces=f, use_verts=use_verts) and None if len(f) else NO
@op('mesh.dissolve_mode', 'EDIT_MESH')
def _(use_verts=False, use_face_split=False, use_boundary_tear=False, angle_threshold=math.pi, use_preserve_quads=True):
    d = _low()
    if d == 0: return _impl['mesh.dissolve_verts'](use_face_split, use_boundary_tear)
    if d == 1: return _impl['mesh.dissolve_edges'](use_verts, angle_threshold, use_face_split, use_preserve_quads)
    return _impl['mesh.dissolve_faces'](use_verts)
@op('mesh.delete_edgeloop', 'EDIT_MESH')
def _(use_face_split=True):
    m = _mesh(); e = _picked(m, SELS[1])
    if not len(e): return NO
    _, _, f, _ = _do('dissolve_edges', m, edges=e, use_verts=True, use_face_split=False, angle_threshold=math.pi, use_preserve_quads=False); _pick_only(m, f=f)
@op('mesh.edge_collapse', 'EDIT_MESH')
def _(): m = _mesh(); e = _picked(m, SELS[1]); return _do('collapse', m, edges=e) and None if len(e) else NO
@op('mesh.unsubdivide', 'EDIT_MESH')
def _(iterations=2): m = _mesh(); _do('unsubdivide', m, verts=_picked(m, SELS[0]), iterations=iterations); _step('flush')
@op('mesh.decimate', 'EDIT_MESH')
def _(ratio=1.0, use_vertex_group=False, vertex_group_factor=1.0, invert_vertex_group=False, use_symmetry=False, symmetry_axis='Y'):
    m = _mesh(); on = _get(m, SELS[2]).astype(bool)
    if use_vertex_group: raise RuntimeError('not supported by Xen3D: mesh.decimate with a vertex group')
    from xen3d.mesh import modify
    if not on.any(): return NO
    if not on.all(): raise RuntimeError('not supported by Xen3D: mesh.decimate on part of the mesh')
    X.mesh_replace(m, modify(m, 'DECIMATE', ratio=ratio, use_symmetry=use_symmetry, symmetry_axis=symmetry_axis), keep_materials=True)


# ---- merging ----
@op('mesh.merge', 'EDIT_MESH')
def _(type='CENTER', uvs=False):
    m = _mesh(); v = _picked(m, SELS[0]); h = [i for k, i in _history(m) if k == 0]
    if not len(v): return NO
    if type == 'COLLAPSE':
        e = _picked(m, SELS[1])
        if not len(e): return NO
        _do('collapse', m, edges=e); _raise(m); return
    p = _co(m)
    if type in ('FIRST', 'LAST') and not h: raise TypeError(f'Converting py args to operator properties: enum "{type}" not found in (\'CENTER\', \'CURSOR\', \'COLLAPSE\')')
    if type == 'CENTER': c = p[v].mean(0); keep = v[0]
    elif type == 'CURSOR': c = np.array(_active().matrix_world.inverted_safe() @ S.scene().cursor.location); keep = v[0]
    else: keep = h[0 if type == 'FIRST' else -1]; c = p[keep]
    p = p.copy(); p[keep] = c; X.mesh_assign(m, 'v.co', p.astype('f4').ravel()); t = np.arange(len(p), dtype='i4'); t[v] = keep; _do('weld_verts', m, target=t); _raise(m)
@op('mesh.remove_doubles', 'EDIT_MESH')
def _(threshold=1e-4, use_centroid=True, use_unselected=False, use_sharp_edge_from_normals=False, **k):
    m = _mesh(); v = _picked(m, SELS[0])
    if not len(v): return NO
    if use_unselected: _do('automerge', m, verts=v, dist=threshold, centroid=use_centroid)
    else: _do('remove_doubles', m, verts=v, dist=threshold, centroid=use_centroid)
    _step('flush')
@op('mesh.symmetrize', 'EDIT_MESH')
def _(direction='NEGATIVE_X', threshold=1e-4):
    m = _mesh(); a = _get(m, SELS[0]).astype(bool)
    if not a.any(): return NO
    v, e, f, _ = _do('symmetrize', m, direction=('-' if direction[0] == 'N' else '') + direction[-1], dist=threshold, **({} if a.all() else _chosen(m))); a.all() and _pick_only(m, range(X.mesh_counts(m)[0]), range(X.mesh_counts(m)[1]), range(X.mesh_counts(m)[2]))
@op('mesh.symmetry_snap', 'EDIT_MESH')
def _(direction='NEGATIVE_X', threshold=0.05, factor=0.5, use_center=True, use_topology=False):
    """Pulls the chosen vertices of one side to where their partners of the other mirror to."""
    if use_topology: raise RuntimeError('not supported by Xen3D: mesh.symmetry_snap by topology')
    m = _mesh(); X.mesh_symmetry_snap(m, _picked(m, SELS[0]), 'XYZ'.index(direction[-1]), direction[0] == 'N', threshold, factor, use_center)


# ---- dividing ----
@op('mesh.subdivide', 'EDIT_MESH')
def _(number_cuts=1, smoothness=0.0, ngon=True, quadcorner='STRAIGHT_CUT', fractal=0.0, fractal_along_normal=0.0, seed=0):
    m = _mesh(); e = _picked(m, SELS[1])
    if not len(e): return NO
    if fractal: raise RuntimeError('not supported by Xen3D: mesh.subdivide with fractal')
    old = _picked(m, SELS[0]); v, _, _, _ = _do('subdivide_edges', m, edges=e, cuts=number_cuts, smooth=smoothness, use_grid_fill=True, use_only_quads=False, use_single_edge=not ngon, quad_corner_type='INNERVERT' if not ngon and quadcorner == 'STRAIGHT_CUT' else quadcorner); _unpick(m); s = np.zeros(X.mesh_counts(m)[0], bool); s[old] = True; s[np.asarray(v, 'i8')] = True; X.mesh_assign(m, SELS[0], s); _raise(m)
@op('mesh.poke', 'EDIT_MESH')
def _(offset=0.0, use_relative_offset=False, center_mode='MEDIAN_WEIGHTED'): m = _mesh(); f = _picked(m, SELS[2]); return NO if not len(f) else _pick_only(m, *(lambda r: (r[0], r[1], r[2]))(_do('poke', m, faces=f, offset=offset, use_relative_offset=use_relative_offset, center_mode=center_mode.replace('MEDIAN', 'MEAN'))))
@op('mesh.bisect', 'EDIT_MESH')
def _(plane_co=(0, 0, 0), plane_no=(0, 0, 0), use_fill=False, clear_inner=False, clear_outer=False, threshold=1e-4, flip=False, **k):
    m = _mesh(); c = _chosen(m); W = _active().matrix_world
    if not len(c['verts']): return NO
    co = W.inverted_safe() @ Vector(plane_co); no = (W.to_3x3().transposed() @ Vector(plane_no)).normalized()
    if not no.length: raise RuntimeError('Error: The plane of mesh.bisect needs a normal')
    v, e, f, _ = _do('bisect', m, **c, plane_co=co, plane_no=no, dist=threshold, clear_inner=clear_inner, clear_outer=clear_outer, use_fill=use_fill); _pick_only(m, v, e, f)
@op('mesh.vert_connect', 'EDIT_MESH')
def _():
    m = _mesh(); v = _picked(m, SELS[0]); n = X.mesh_counts(m); _do('connect_vert_pair' if len(v) == 2 else 'connect_verts', m, verts=v)
    if X.mesh_counts(m)[1] == n[1]: return NO
    _step('flush')
@op('mesh.vert_connect_path', 'EDIT_MESH')
def _():
    m = _mesh(); h = [i for k, i in _history(m) if k == 0]
    if len(h) < 2: h = _picked(m, SELS[0]).tolist()
    if len(h) < 2: raise RuntimeError('Error: Invalid selection order')
    v, e, _, _ = _do('connect_path', m, verts=np.array(h)); 
    if not len(e): return NO
    _pick_only(m, v=np.r_[_picked(m, SELS[0]), v].astype(int), e=e)
@op('mesh.vert_connect_concave', 'EDIT_MESH')
def _(): m = _mesh(); _do('connect_verts_concave', m, faces=_picked(m, SELS[2])); _step('flush')
@op('mesh.vert_connect_nonplanar', 'EDIT_MESH')
def _(angle_limit=0.0872665): m = _mesh(); _do('connect_verts_nonplanar', m, faces=_picked(m, SELS[2]), angle_limit=angle_limit); _step('flush')
@op('mesh.edge_rotate', 'EDIT_MESH')
def _(use_ccw=False):
    m = _mesh(); e = _picked(m, SELS[1])
    if not len(e): raise RuntimeError('Error: Could not find any selected edges that can be rotated')
    _, e, _, _ = _do('rotate_edges', m, edges=e, use_ccw=use_ccw); _pick_only(m, e=e)
@op('mesh.beautify_fill', 'EDIT_MESH')
def _(angle_limit=math.pi):
    m = _mesh(); f = _get(m, SELS[2]).astype(bool)
    if not f.any(): return NO
    _do('beautify', m, faces=np.flatnonzero(f), angle_limit=angle_limit); _step('flush')
@op('mesh.loopcut', 'EDIT_MESH')
def _(number_cuts=1, smoothness=0.0, falloff='INVERSE_SQUARE', object_index=-1, edge_index=-1, **k):
    """Cuts across the ring of the edge given by index (or of the chosen edges)."""
    m = _mesh(); e = [edge_index] if edge_index >= 0 else _picked(m, SELS[1])
    if not len(e): return NO
    _unpick(m); s = np.zeros(X.mesh_counts(m)[1], bool); s[np.asarray(e)] = True; X.mesh_assign(m, SELS[1], s); X.mesh_select(m, 'rings', (False, True, False), {}); ring = _picked(m, SELS[1])
    v, e, f, _ = _do('subdivide_edgering', m, edges=ring, cuts=number_cuts, smooth=smoothness, interp_mode='LINEAR', profile_shape=falloff); _pick_only(m, e=e)
@op('mesh.loopcut_slide', 'EDIT_MESH')
def _(MESH_OT_loopcut=None, TRANSFORM_OT_edge_slide=None):
    if _impl['mesh.loopcut'](**(MESH_OT_loopcut or {})) == NO: return NO
    if (MESH_OT_loopcut or {}).get('number_cuts', 1) == 1 and TRANSFORM_OT_edge_slide: return _then(TRANSFORM_OT_edge_slide, 'edge_slide')
@op('mesh.offset_edge_loops', 'EDIT_MESH')
def _(use_cap_endpoint=False): m = _mesh(); _, e, _, _ = _do('offset_edgeloops', m, edges=_picked(m, SELS[1]), use_cap_endpoint=use_cap_endpoint); _pick_only(m, e=e)
@op('mesh.offset_edge_loops_slide', 'EDIT_MESH')
def _(MESH_OT_offset_edge_loops=None, TRANSFORM_OT_edge_slide=None): _impl['mesh.offset_edge_loops'](**(MESH_OT_offset_edge_loops or {})); return _then({'single_side': True, **(TRANSFORM_OT_edge_slide or {})}, 'edge_slide')
@op('mesh.subdivide_edgering', 'EDIT_MESH')
def _(number_cuts=10, interpolation='PATH', smoothness=1.0, profile_shape_factor=0.0, profile_shape='SMOOTH'):
    m = _mesh(); e = _picked(m, SELS[1])
    if not len(e): return NO
    v, e, f, _ = _do('subdivide_edgering', m, edges=e, cuts=number_cuts, interp_mode=interpolation, smooth=smoothness, profile_shape=profile_shape, profile_shape_factor=profile_shape_factor, select=True); _step('flush')


# ---- filling ----
@op('mesh.edge_face_add', 'EDIT_MESH')
def _():
    m = _mesh(); c = _chosen(m); n = X.mesh_counts(m); v, e, f, _ = _do('contextual_create', m, **c)
    if X.mesh_counts(m)[:3] == n[:3]: return NO
    _pick_only(m, v=_picked(m, SELS[0]), e=np.r_[_picked(m, SELS[1]), e].astype(int), f=np.r_[_picked(m, SELS[2]), f].astype(int))
@op('mesh.fill_holes', 'EDIT_MESH')
def _(sides=4):
    m = _mesh(); _, _, f, _ = _do('holes_fill', m, edges=_picked(m, SELS[1]), sides=sides); f and _pick_only(m, v=_picked(m, SELS[0]), e=_picked(m, SELS[1]), f=np.r_[_picked(m, SELS[2]), f].astype(int))
@op('mesh.fill', 'EDIT_MESH')
def _(use_beauty=True):
    m = _mesh(); e = _picked(m, SELS[1])
    if not len(e): return NO
    v, n, f, _ = _do('triangle_fill', m, edges=e, use_beauty=use_beauty)
    if not len(f): raise RuntimeError('Warning: No faces filled')
    _pick_only(m, v=_picked(m, SELS[0]), e=np.r_[_picked(m, SELS[1]), n].astype(int), f=np.r_[_picked(m, SELS[2]), f].astype(int))
@op('mesh.fill_grid', 'EDIT_MESH')
def _(span=1, offset=0, use_interp_simple=False):
    m = _mesh(); e = _picked(m, SELS[1]); a = _active_of(m, 1); a = _active_of(m, 0) if a is None else a
    v, n, f, _ = _do('grid_fill_span', m, edges=e, offset=offset, use_interp_simple=use_interp_simple, active=a, **({'span': span} if span != 1 else {})); _pick_only(m, f=f)
@op('mesh.bridge_edge_loops', 'EDIT_MESH')
def _(type='SINGLE', use_merge=False, merge_factor=0.5, twist_offset=0, number_cuts=0, interpolation='PATH', smoothness=1.0, profile_shape_factor=0.0, profile_shape='SMOOTH'):
    m = _mesh(); e = _picked(m, SELS[1]); f = _picked(m, SELS[2])
    if len(f): e = _rim_of(m, f); _do_keep = np.zeros(X.mesh_counts(m)[1], bool); _do_keep[e] = True; X.mesh_add_attribute(m, '_xen:rim', 'BOOLEAN', 'EDGE'); X.mesh_assign(m, 'a._xen:rim', _do_keep); _do('delete', m, faces=f, context='FACES'); e = np.flatnonzero(X.mesh_array(m, 'a._xen:rim')); X.mesh_remove_attribute(m, '_xen:rim')
    if not len(e): raise RuntimeError('Error: Select at least two edge loops')
    _, ne, nf, _ = _do('bridge_loops', m, edges=e, use_pairs=type == 'PAIRS', use_cyclic=type == 'CLOSED', use_merge=use_merge, merge_factor=merge_factor, twist_offset=twist_offset)
    if use_merge: return _step('flush') and None
    if number_cuts: _, _, nf, _ = _do('subdivide_edgering', m, edges=np.asarray(ne, 'i4'), cuts=number_cuts, interp_mode=interpolation, smooth=smoothness, profile_shape=profile_shape, profile_shape_factor=profile_shape_factor)
    _pick_only(m, f=nf)
def _rim_of(m, f): lv, le, n, lf = _loops(m); on = np.zeros(len(n), bool); on[f] = True; return np.flatnonzero(np.bincount(le, on[lf], X.mesh_counts(m)[1]) == 1)
@op('mesh.convex_hull', 'EDIT_MESH')
def _(delete_unused=True, use_existing_faces=True, make_holes=False, join_triangles=True, face_threshold=0.698132, shape_threshold=0.698132, topology_influence=0.0, uvs=False, vcols=False, seam=False, sharp=False, materials=False, **k):
    m = _mesh(); c = _chosen(m)
    if not len(c['verts']): return NO
    if make_holes: raise RuntimeError('not supported by Xen3D: mesh.convex_hull with make_holes')
    v, e, f, _ = _do('convex_hull', m, verts=c['verts']); _pick_only(m, v=v, f=f)
    if delete_unused:  # what was chosen and the hull does not touch
        s = _get(m, SELS[0]).astype(bool); gone = np.setdiff1d(c['verts'], np.flatnonzero(s)); X.mesh_add_attribute(m, '_xen:hull', 'BOOLEAN', 'FACE'); a = np.zeros(X.mesh_counts(m)[2], bool); a[np.asarray(f, 'i8')] = True; X.mesh_assign(m, 'a._xen:hull', a); o = np.zeros(len(a), bool); o[c['faces']] = True; o &= ~a
        if o.any(): _do('delete', m, faces=np.flatnonzero(o), context='FACES_ONLY')
        if len(gone): _do('delete', m, verts=gone, context='VERTS')
        f = np.flatnonzero(X.mesh_array(m, 'a._xen:hull')); X.mesh_remove_attribute(m, '_xen:hull'); lv, le, _, lf = _loops(m); w = np.flatnonzero(_get(m, SELS[1]).astype(bool) & (_edge_faces(m) == 0)); len(w) and _do('delete', m, edges=w, context='EDGES')
    if join_triangles: X.mesh_edit(m, 'join_triangles', {'faces': np.asarray(f, 'i4'), 'angle_face_threshold': face_threshold, 'angle_shape_threshold': shape_threshold, 'cmp_uvs': uvs, 'cmp_vcols': vcols, 'cmp_seam': seam, 'cmp_sharp': sharp, 'cmp_materials': materials}); _step('flush')


# ---- copies ----
@op('mesh.split', 'EDIT_MESH')
def _(): m = _mesh(); c = _chosen(m); return NO if not len(c['verts']) else _pick_only(m, *_do('split', m, **c)[:3])
@op('mesh.duplicate', 'EDIT_MESH')
def _(mode=1): m = _mesh(); c = _chosen(m); return NO if not len(c['verts']) else _pick_only(m, *_do('duplicate', m, **c)[:3])
op('mesh.duplicate_move', 'EDIT_MESH')(_move('duplicate'))
@op('mesh.edge_split', 'EDIT_MESH')
def _(type='EDGE'):
    m = _mesh(); e = _picked(m, SELS[1])
    if type == 'VERT' and _low() == 0: _do('split_verts', m, verts=_picked(m, SELS[0]))
    elif not len(e): return NO
    elif type == 'VERT': _do('split_verts', m, verts=_picked(m, SELS[0]))
    else: _do('split_edges', m, edges=e)
    _raise(m)
@op('mesh.spin', 'EDIT_MESH')
def _(steps=12, dupli=False, angle=math.pi / 2, use_auto_merge=True, use_normal_flip=False, center=(0, 0, 0), axis=(0, 0, 0)):
    m = _mesh(); c = _chosen(m); W = _active().matrix_world; ax = W.to_3x3().inverted_safe() @ Vector(axis)
    if not len(c['verts']): return NO
    v, e, f, _ = _do('spin', m, **c, cent=W.inverted_safe() @ Vector(center), axis=ax, angle=-angle, steps=steps, use_merge=use_auto_merge, use_duplicate=dupli, use_normal_flip=use_normal_flip)
    if use_auto_merge and not dupli and abs(abs(angle) - math.tau) < 1e-4: v, e, f = c['verts'], c['edges'], c['faces']  # it came round to where it began
    _pick_only(m, v, e, f if len(c['faces']) else ())
@op('mesh.screw', 'EDIT_MESH')
def _(steps=9, turns=1, center=(0, 0, 0), axis=(0, 0, 0)):
    """The chosen open line of edges wound round the axis; it climbs by the distance between its ends each turn."""
    m = _mesh(); c = _chosen(m); W = _active().matrix_world; ev = _ev(m)[c['edges']]; n = np.bincount(ev.ravel(), minlength=X.mesh_counts(m)[0]); ends = np.flatnonzero(n == 1)
    if len(ends) != 2 or (n > 2).any(): raise RuntimeError('Error: You have to select a string of connected vertices too')
    ax = (W.to_3x3().inverted_safe() @ Vector(axis)).normalized(); p = _co(m); a, b = p[ends[0]], p[ends[1]]; d = Vector((b - a).tolist()); d = -d if d.dot(ax) >= 0 else d  # downwards, as Blender does
    v, e, f, _ = _do('spin', m, **c, cent=W.inverted_safe() @ Vector(center), axis=ax, dvec=d / steps, angle=math.tau * turns, steps=turns * steps, use_merge=False, use_duplicate=False); _pick_only(m, v, e)
@op('mesh.wireframe', 'EDIT_MESH')
def _(use_boundary=True, use_even_offset=True, use_relative_offset=False, use_replace=True, thickness=0.01, offset=0.01, use_crease=False, crease_weight=0.01):
    m = _mesh(); f = _picked(m, SELS[2]); return NO if not len(f) else _pick_only(m, f=_do('wireframe', m, faces=f, thickness=thickness, offset=offset, use_replace=use_replace, use_boundary=use_boundary, use_even_offset=use_even_offset, use_relative_offset=use_relative_offset, use_crease=use_crease, crease_weight=crease_weight)[2])
@op('mesh.solidify', 'EDIT_MESH')
def _(thickness=0.01): m = _mesh(); f = _picked(m, SELS[2]); return NO if not len(f) else _pick_only(m, f=_do('solidify', m, faces=f, thickness=thickness)[2])
@op('mesh.rip', 'EDIT_MESH')
def _(use_fill=False, **k): raise RuntimeError("not supported by Xen3D: mesh.rip needs the mouse; use mesh.edge_split(type='VERT') or bmesh.ops.split_edges")


# ---- placing ----
@op('mesh.vertices_smooth', 'EDIT_MESH')
def _(factor=0.0, repeat=1, xaxis=True, yaxis=True, zaxis=True, **k): m = _mesh(); v = _picked(m, SELS[0]); return NO if not len(v) else [_do('smooth_vert', m, verts=v, factor=factor, use_axis_x=xaxis, use_axis_y=yaxis, use_axis_z=zaxis, repeat=repeat)] and None
@op('mesh.vertices_smooth_laplacian', 'EDIT_MESH')
def _(repeat=1, lambda_factor=1.0, lambda_border=5e-5, use_x=True, use_y=True, use_z=True, preserve_volume=True): m = _mesh(); v = _picked(m, SELS[0]); return NO if not len(v) else [_do('smooth_laplacian_vert', m, verts=v, lambda_factor=lambda_factor, lambda_border=lambda_border, use_x=use_x, use_y=use_y, use_z=use_z, preserve_volume=preserve_volume) for _ in range(repeat)] and None
@op('mesh.face_make_planar', 'EDIT_MESH')
def _(factor=1.0, repeat=1): m = _mesh(); f = _picked(m, SELS[2]); return NO if not len(f) else _do('planar_faces', m, faces=f, factor=factor, iterations=repeat) and None
@op('mesh.flatten', 'EDIT_MESH')
def _(factor=1.0, method='BEST_FIT', lock=(False,) * 3): m = _mesh(); _do('flatten', m, **_chosen(m), factor=factor, method=method, lock_x=lock[0], lock_y=lock[1], lock_z=lock[2])
@op('mesh.circularize', 'EDIT_MESH')
def _(factor=1.0, custom_radius=1.0, use_custom_radius=False, angle=0.0, fit_method='LEAST_SQUARE', flatten=1.0, regular=True, lock=(False,) * 3): m = _mesh(); _do('circularize', m, **_chosen(m), factor=factor, custom_radius=custom_radius if use_custom_radius else 0.0, angle=angle, fit_method=fit_method, flatten=flatten, regular=regular, lock_x=lock[0], lock_y=lock[1], lock_z=lock[2])
@op('mesh.space_edge_loops_evenly', 'EDIT_MESH')
def _(factor=1.0, interpolation='CUBIC', lock=(False,) * 3): m = _mesh(); _do('space_edge_loops_evenly', m, edges=_picked(m, SELS[1]), factor=factor, interpolation=interpolation, lock_x=lock[0], lock_y=lock[1], lock_z=lock[2])


# ---- order ----
@op('mesh.sort_elements', 'EDIT_MESH')
def _(type='VIEW_ZAXIS', elements={'VERT'}, reverse=False, seed=0):
    m = _mesh(); o = _active(); todo = []; W = np.array(o.matrix_world); lv, le, n, lf = _loops(m); co = _co(m).astype('f8')
    for d, name in enumerate(('VERT', 'EDGE', 'FACE')):
        if name not in elements: continue
        c = X.mesh_counts(m)[d]; on = np.flatnonzero(_get(m, SELS[d])); p = (co, co[_ev(m)].mean(1), np.stack([np.bincount(lf, co[lv][:, i], len(n)) / n for i in range(3)], 1))[d]
        if type == 'SELECTED': order = np.r_[on, np.setdiff1d(np.arange(c), on)]; todo.append((d, order)); continue
        if not len(on): continue
        if type == 'MATERIAL':
            if d != 2: todo.append((d, np.arange(c))); continue
            key = _get(m, 'p.material_index')[on].astype('f8')
        elif type == 'CURSOR_DISTANCE': key = np.linalg.norm(p[on] @ W[:3, :3].T + W[:3, 3] - np.array(S.scene().cursor.location), axis=1)
        elif type == 'RANDOMIZE': key = X.random_units(len(on), seed).astype('f8')
        elif type == 'REVERSE': key = -np.arange(len(on), dtype='f8')
        else: key = -(p[on] @ W[:3, :3].T + W[:3, 3])[:, 2 if type == 'VIEW_ZAXIS' else 0]
        s = on[np.argsort(-key if reverse else key, kind='stable')]; order = np.arange(c); order[on] = s; todo.append((d, order))
    if not todo: return NO
    for d, order in todo: X.mesh_reorder(m, d, order.astype('i4'))
@op('mesh.reorder_vertices_spatial', 'EDIT_MESH')
def _(): m = _mesh(); p = _co(m); lo, hi = p.min(0), p.max(0); q = ((p - lo) / np.maximum((hi - lo).max(), 1e-30) * 1023).astype('u8'); k = sum(((q[:, a] >> b) & 1) << np.uint64(3 * b + a) for a in range(3) for b in range(10)); X.mesh_reorder(m, 0, np.argsort(k, kind='stable').astype('i4'))
@op('mesh.flip_quad_tessellation', 'EDIT_MESH')
def _(): m = _mesh(); _do('flip_quad_tessellation', m, faces=_picked(m, SELS[2]))


# ---- normals of face corners ----
def _corner(m): return np.array(X.mesh_array(m, 'l.normal')).reshape(-1, 3).astype('f8')
def _weights(m, how):
    """What each corner counts for its vertex: its angle or the area of its face."""
    lv, _, n, lf = _loops(m)
    if how == 'FACE_AREA': return X.mesh_array(m, 'p.area').astype('f8')[lf]
    st = np.cumsum(n) - n; i = np.arange(len(lf)); k = i - st[lf]; co = _co(m).astype('f8'); p = co[lv]; a = co[lv[st[lf] + (k - 1) % n[lf]]] - p; b = co[lv[st[lf] + (k + 1) % n[lf]]] - p; c = (a * b).sum(1) / np.maximum(np.linalg.norm(a, axis=1) * np.linalg.norm(b, axis=1), 1e-30); return np.arccos(np.clip(c, -1, 1))
def _set_normals(m, N, on): C = _corner(m); C[on] = N[on]; m.normals_split_custom_set((C / np.maximum(np.linalg.norm(C, axis=1, keepdims=True), 1e-30)).tolist())
def _at_vertex(lv, A, n): s = np.stack([np.bincount(lv, A[:, i], n) for i in range(3)], 1); return s / np.maximum(np.linalg.norm(s, axis=1, keepdims=True), 1e-30)
def _faces_n(m): return X.mesh_array(m, 'p.normal').reshape(-1, 3).astype('f8')
def _normals(name):
    """An operator that gives the corners at the chosen vertices new normals; `f(m, lv, lf, on, n)` returns one a corner."""
    def deco(f):
        @op('mesh.' + name, 'EDIT_MESH')
        def g(**k):
            m = _mesh(); lv, _, _, lf = _loops(m); on = _get(m, SELS[0]).astype(bool)[lv]
            if not on.any(): return NO
            N = f(m, lv, lf, on, X.mesh_counts(m)[0], **k); N is None or _set_normals(m, N, on)
        return f
    return deco
@op('mesh.customdata_custom_splitnormals_add')
def _(): m = _active().data; _set_normals(m, _corner(m), np.zeros(X.mesh_counts(m)[3], bool))
@op('mesh.customdata_custom_splitnormals_clear')
def _():
    m = _active().data
    if not m.has_custom_normals: return NO
    X.mesh_remove_attribute(m, 'custom_normal')
@_normals('set_normals_from_faces')
def _(m, lv, lf, on, n, keep_sharp=False):
    if keep_sharp: raise RuntimeError('not supported by Xen3D: mesh.set_normals_from_faces with keep_sharp')
    f = _get(m, SELS[2]).astype(bool)[lf]
    if not f.any(): raise RuntimeError('Error: No face is chosen')
    a = np.where(f[:, None], _faces_n(m)[lf] * _weights(m, 'CORNER_ANGLE')[:, None], 0); s = _at_vertex(lv, a, n); has = np.bincount(lv, f, n) > 0; return np.where(has[lv][:, None], s[lv], _corner(m))
@_normals('average_normals')
def _(m, lv, lf, on, n, average_type='CUSTOM_NORMAL', weight=50, threshold=.01):
    if average_type == 'CUSTOM_NORMAL': return _at_vertex(lv, _corner(m), n)[lv]
    if weight != 50: raise RuntimeError('not supported by Xen3D: mesh.average_normals with a weight other than 50')
    return _at_vertex(lv, _faces_n(m)[lf] * _weights(m, average_type)[:, None], n)[lv]
@_normals('merge_normals')
def _(m, lv, lf, on, n): return _at_vertex(lv, _corner(m), n)[lv]
@_normals('split_normals')
def _(m, lv, lf, on, n):
    """Chosen edges part the corners at a vertex; those that stay together share a normal."""
    le = _get(m, 'l.edge_index'); st = _get(m, 'p.loop_start').astype('i8')[lf]; c = np.arange(len(lf)); k = _get(m, 'p.loop_total')[lf]; nx = st + (c - st + 1) % k; o = np.argsort(le, kind='stable'); w = np.flatnonzero(le[o][1:] == le[o][:-1]); i, j = o[w], o[w + 1]; go = ~_get(m, SELS[1]).astype(bool)[le[i]]; i, j = i[go], j[go]; same = lv[i] == lv[j]
    g = X.components(len(lf), np.concatenate([np.stack([i, np.where(same, j, nx[j])], 1), np.stack([nx[i], np.where(same, nx[j], j)], 1)]).astype('i4').ravel()); return _at_vertex(g, _faces_n(m)[lf], len(lf))[g]
@_normals('point_normals')
def _(m, lv, lf, on, n, mode='COORDINATES', invert=False, align=False, target_location=(0, 0, 0), spherize=False, spherize_strength=.1):
    if spherize or mode != 'COORDINATES': raise RuntimeError('not supported by Xen3D: mesh.point_normals by the mouse or spherized')
    t = np.array(_active().matrix_world.inverted_safe() @ Vector(target_location)); d = t - (_co(m)[np.unique(lv[on])].mean(0) if align else _co(m)[lv]); return np.broadcast_to(-d if invert else d, (len(lv), 3))
@op('mesh.intersect_boolean', 'EDIT_MESH')
def _(operation='DIFFERENCE', use_swap=False, use_self=False, threshold=1e-6, solver='EXACT'):
    """The chosen faces as one solid against the rest: what is not chosen is cut, or joined, by what is."""
    from xen3d.mesh import boolean, _op as run
    m = _mesh(); f = _get(m, SELS[2]).astype(bool)
    if not f.any() or f.all(): raise RuntimeError('Error: No intersections found')
    part = lambda gone: run(X.MeshData._of(m), 'delete', faces=np.flatnonzero(gone).tolist(), context='FACES'); a, b = part(f), part(~f); a, b = (b, a) if use_swap else (a, b); X.mesh_replace(m, boolean(a, b, operation, self_intersect=use_self), keep_materials=True); _unpick(m)
@op('mesh.select_by_attribute', 'EDIT_MESH')
def _():
    m = _mesh(); a = m.attributes.active
    if a is None or a.data_type != 'BOOLEAN' or a.domain not in ('POINT', 'EDGE', 'FACE'): raise RuntimeError('Operator bpy.ops.mesh.select_by_attribute.poll() failed, the active attribute must be a boolean of vertices, edges or faces')
    d = ('POINT', 'EDGE', 'FACE').index(a.domain); v = _get(m, SELS[d]).astype(bool) | X.mesh_array(m, 'a.' + a.name).astype(bool); X.mesh_assign(m, SELS[d], v)
    if d == 0: _raise(m)
    else: _step('flush')


# ---- data ----
def _set_attr(m, name, kind, domain, a):
    if not any(x[0] == name for x in X.mesh_attributes(m)): X.mesh_add_attribute(m, name, kind, domain)
    X.mesh_assign(m, 'a.' + name, a)
def _flagged(name, d):
    def f(clear=False): m = _mesh(); s = _get(m, SELS[d]).astype(bool); a = _column(m, name, X.mesh_counts(m)[d]).astype(bool); s.any() and _set_attr(m, name, 'BOOLEAN', ('POINT', 'EDGE', 'FACE')[d], a & ~s if clear else a | s)
    return f
op('mesh.mark_freestyle_edge', 'EDIT_MESH')(_flagged('freestyle_edge', 1)); op('mesh.mark_freestyle_face', 'EDIT_MESH')(_flagged('freestyle_face', 2))
@op('mesh.set_sharpness_by_angle', 'EDIT_MESH')
def _(angle=0.523599, extend=False):
    from .select import _turns
    m = _mesh(); t = _turns(m); on = _get(m, SELS[1]).astype(bool); s = _get(m, 'e.use_edge_sharp').astype(bool); new = t > angle; X.mesh_assign(m, 'e.use_edge_sharp', np.where(on, new | (s & extend), s))
@op('mesh.uv_texture_add', 'EDIT_MESH')
def _():
    m = _mesh()
    if len(X.mesh_uvs(m)[0]) >= 8: return NO
    m.uv_layers.new(name='UVMap'); m.uv_layers.active_index = len(m.uv_layers) - 1; k = 'a.' + m.uv_layers.active.name; f = np.repeat(_get(m, SELS[2]).astype(bool), _get(m, 'p.loop_total')); a = X.mesh_array(m, k).reshape(-1, 2).copy(); a[~f] = 0; X.mesh_assign(m, k, a.ravel())  # only chosen faces get the square
@op('mesh.uv_texture_remove', 'EDIT_MESH')
def _():
    m = _mesh(); a = m.uv_layers.active
    if a is None: return NO
    m.uv_layers.remove(a)
def _around(kind, turn):
    """Moves UVs or colours round each chosen face, or turns their order about."""
    def f(use_ccw=False):
        m = _mesh(); names = [m.uv_layers.active.name] if kind == 'uv' and m.uv_layers.active else [m.color_attributes.active_color.name] if kind == 'color' and m.color_attributes.active_color else []; f = _picked(m, SELS[2])
        if not names or not len(f): return NO
        n = X.mesh_uvs(m)[0]; a = X.mesh_array(m, 'a.' + names[0]); w = a.reshape(X.mesh_counts(m)[3], -1).copy(); st, c = _get(m, 'p.loop_start')[f], _get(m, 'p.loop_total')[f]; i = np.repeat(st, c); at = np.arange(len(i)) - np.repeat(np.cumsum(c) - c, c); c = np.repeat(c, c); to = i + ((at + (1 if use_ccw else -1)) % c if turn else (c - 1 - at)); src = i + at; w[src] = w[to]; X.mesh_assign(m, 'a.' + names[0], w.ravel().astype(a.dtype))
    return f
op('mesh.uvs_rotate', 'EDIT_MESH')(_around('uv', True)); op('mesh.uvs_reverse', 'EDIT_MESH')(_around('uv', False)); op('mesh.colors_rotate', 'EDIT_MESH')(_around('color', True)); op('mesh.colors_reverse', 'EDIT_MESH')(_around('color', False))
@op('mesh.attribute_set', 'EDIT_MESH')
def _(**v):
    m = _mesh(); a = m.attributes.active
    if a is None: raise RuntimeError('Error: No active attribute')
    k = {'FLOAT': 'value_float', 'FLOAT2': 'value_float_vector_2d', 'FLOAT_VECTOR': 'value_float_vector_3d', 'INT': 'value_int', 'BOOLEAN': 'value_bool', 'FLOAT_COLOR': 'value_color', 'BYTE_COLOR': 'value_color', 'QUATERNION': 'value_float_vector_4d', 'INT32_2D': 'value_int_vector_2d'}.get(a.data_type)
    if k is None: raise RuntimeError(f'not supported by Xen3D: mesh.attribute_set of {a.data_type}')
    x = np.atleast_1d(np.asarray(v.get(k, 0 if a.data_type != 'FLOAT_COLOR' else (1, 1, 1, 1)))); n = X.mesh_counts(m); d = {'POINT': 0, 'EDGE': 1, 'FACE': 2, 'CORNER': 3}[a.domain]
    on = _get(m, SELS[d]).astype(bool) if d < 3 else (_get(m, SELS[2]).astype(bool)[_loops(m)[3]] if _low() == 2 else _get(m, SELS[0]).astype(bool)[_loops(m)[0]])
    o = X.mesh_array(m, 'a.' + a.name); w = o.reshape(n[d], -1).copy(); w[on] = x; X.mesh_assign(m, 'a.' + a.name, w.ravel().astype(o.dtype))
@op('mesh.shape_propagate_to_all', 'EDIT_MESH')
def _():
    m = _mesh(); k = X.key_names(m); v = _get(m, SELS[0]).astype(bool); p = _co(m)
    if not k: return NO
    for n in k: a = X.mesh_array(m, 'k.' + n).reshape(-1, 3).copy(); a[v] = p[v]; X.mesh_assign(m, 'k.' + n, a.ravel())
@op('mesh.blend_from_shape', 'EDIT_MESH')
def _(shape='', blend=1.0, add=True):
    m = _mesh(); k = X.key_names(m) or []; shape = shape or (k[0] if k else '')
    if shape not in k: raise RuntimeError('Error: Active mesh does not have shape keys')
    v = _get(m, SELS[0]).astype(bool); p = _co(m).copy(); a = X.mesh_array(m, 'k.' + shape).reshape(-1, 3); ref = X.mesh_array(m, 'k.' + k[0]).reshape(-1, 3); p[v] = p[v] + blend * (a - ref)[v] if add else p[v] + (a[v] - p[v]) * blend; X.mesh_assign(m, 'v.co', p.astype('f4').ravel())
