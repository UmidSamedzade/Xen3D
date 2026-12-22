from .base import *
from .objects import _pick


# ---- mesh primitives ----
def _prim(name, kind, args, calc_uvs=True, enter_editmode=False, align='WORLD', **k):
    """In edit mode a primitive joins the mesh being edited, as in Blender."""
    p = X.primitive(kind, args)
    if not calc_uvs: [X.mesh_remove_attribute(p, u) for u in X.mesh_uvs(p)[0]]
    if S.mode == 'EDIT' and _active().type == 'MESH':
        o = _active(); X.mesh_transform(p, o.matrix_world.inverted_safe() @ Matrix.LocRotScale(Vector(k.get('location', (0, 0, 0))), Euler(k.get('rotation', (0, 0, 0))), Vector([s or 1.0 for s in k.get('scale', (1, 1, 1))])))
        _select(o.data, lambda a: False); d = X.MeshData._of(o.data); n = X.mesh_counts(p); X.mesh_assign(p, 'v.select', np.ones(n[0], bool)); X.mesh_assign(p, 'e.select', np.ones(n[1], bool)); X.mesh_assign(p, 'p.select', np.ones(n[2], bool)); d._append(p); X.mesh_replace(o.data, d); return
    m = _data().meshes.new(name); X.mesh_replace(m, p); _new_object(name, m, **k)
    if enter_editmode: S.mode = 'EDIT'
@op('mesh.primitive_cube_add')
def _(size=2.0, **k): _prim('Cube', 'cube', {'size': size}, **k)
@op('mesh.primitive_plane_add')
def _(size=2.0, **k): _prim('Plane', 'plane', {'size': size}, **k)
@op('mesh.primitive_grid_add')
def _(size=2.0, x_subdivisions=10, y_subdivisions=10, **k): _prim('Grid', 'grid', {'x': x_subdivisions, 'y': y_subdivisions, 'size': size}, **k)
@op('mesh.primitive_uv_sphere_add')
def _(segments=32, ring_count=16, radius=1.0, **k): _prim('Sphere', 'uv_sphere', {'segments': segments, 'rings': ring_count, 'radius': radius}, **k)
@op('mesh.primitive_ico_sphere_add')
def _(subdivisions=2, radius=1.0, **k): _prim('Icosphere', 'ico_sphere', {'subdivisions': subdivisions, 'radius': radius}, **k)
@op('mesh.primitive_cylinder_add')
def _(vertices=32, radius=1.0, depth=2.0, end_fill_type='NGON', **k): _prim('Cylinder', 'cone', {'vertices': vertices, 'radius1': radius, 'radius2': radius, 'depth': depth, 'cap': end_fill_type}, **k)
@op('mesh.primitive_cone_add')
def _(vertices=32, radius1=1.0, radius2=0.0, depth=2.0, end_fill_type='NGON', **k): _prim('Cone', 'cone', {'vertices': vertices, 'radius1': radius1, 'radius2': radius2, 'depth': depth, 'cap': end_fill_type}, **k)
@op('mesh.primitive_circle_add')
def _(vertices=32, radius=1.0, fill_type='NOTHING', **k): _prim('Circle', 'circle', {'vertices': vertices, 'radius': radius, 'cap': fill_type}, **k)
@op('mesh.primitive_torus_add')
def _(major_radius=1.0, minor_radius=0.25, major_segments=48, minor_segments=12, mode='MAJOR_MINOR', abso_major_rad=1.25, abso_minor_rad=0.75, generate_uvs=True, **k):
    if mode == 'EXT_INT': minor_radius = (abso_major_rad - abso_minor_rad) / 2; major_radius = abso_minor_rad + minor_radius
    _prim('Torus', 'torus', {'major_segments': major_segments, 'minor_segments': minor_segments, 'major_radius': major_radius, 'minor_radius': minor_radius}, calc_uvs=generate_uvs, **k)


# ---- mesh edit mode ----
def _mesh(): return _active().data
def _edited():
    """The objects whose meshes are in edit mode: the active one, then the other selected ones; a shared mesh counts once."""
    a = _active(); out = [a]; seen = {a.data._h}
    for o in _sel():
        if o.type == 'MESH' and o.data._h not in seen: seen.add(o.data._h); out.append(o)
    return out
def _select(m, f):
    n = X.mesh_counts(m)
    for k, c in (('v.select', n[0]), ('e.select', n[1]), ('p.select', n[2])): X.mesh_assign(m, k, np.full(c, bool(f(k))))
def _picked(m, k): return np.nonzero(X.mesh_array(m, k))[0]
def _bm(name, m, **k):
    from bmesh import _bmesh_op
    return _bmesh_op(name, m, k)
@op('mesh.select_all', 'EDIT_MESH')
def _(action='TOGGLE'):
    m = _mesh(); now = X.mesh_array(m, 'v.select'); total = _pick(action, [1] if now.any() else [], [1])
    if action == 'INVERT':
        for k in ('v.select', 'e.select', 'p.select'): X.mesh_assign(m, k, ~X.mesh_array(m, k))
    else: _select(m, lambda k: bool(total))
@op('mesh.select_mode', 'EDIT_MESH')
def _(type='VERT', **k): S.scene().tool_settings.mesh_select_mode = [type == t for t in ('VERT', 'EDGE', 'FACE')]
@op('mesh.normals_make_consistent', 'EDIT_MESH')
def _(inside=False):
    m = _mesh(); f = _picked(m, 'p.select'); _bm('recalc_face_normals', m, faces=f)
    if inside: w = np.zeros(X.mesh_counts(m)[2], bool); w[f] = True; X.mesh_flip(m, w)
@op('mesh.flip_normals', 'EDIT_MESH')
def _(**k): m = _mesh(); X.mesh_flip(m, X.mesh_array(m, 'p.select'))
@op('mesh.remove_doubles', 'EDIT_MESH')
def _(threshold=1e-4, use_unselected=False, **k): m = _mesh(); _bm('remove_doubles', m, verts=_picked(m, 'v.select'), dist=threshold)
@op('mesh.quads_convert_to_tris', 'EDIT_MESH')
def _(quad_method='BEAUTY', ngon_method='BEAUTY'): m = _mesh(); _bm('triangulate', m, faces=_picked(m, 'p.select'), quad_method=quad_method, ngon_method=ngon_method)
@op('mesh.tris_convert_to_quads', 'EDIT_MESH')
def _(face_threshold=0.698132, shape_threshold=0.698132, uvs=False, vcols=False, seam=False, sharp=False, materials=False, **k): m = _mesh(); _bm('join_triangles', m, faces=_picked(m, 'p.select'), angle_face_threshold=face_threshold, angle_shape_threshold=shape_threshold, cmp_uvs=uvs, cmp_vcols=vcols, cmp_seam=seam, cmp_sharp=sharp, cmp_materials=materials)
@op('mesh.dissolve_limited', 'EDIT_MESH')
def _(angle_limit=0.0872665, use_dissolve_boundaries=False, delimit={'NORMAL'}): m = _mesh(); _bm('dissolve_limit', m, angle_limit=angle_limit, use_dissolve_boundaries=use_dissolve_boundaries, verts=_picked(m, 'v.select'), edges=_picked(m, 'e.select'), delimit=delimit)
@op('mesh.dissolve_degenerate', 'EDIT_MESH')
def _(threshold=1e-4): m = _mesh(); _bm('dissolve_degenerate', m, edges=_picked(m, 'e.select'), dist=threshold)
@op('mesh.delete', 'EDIT_MESH')
def _(type='VERT'): m = _mesh(); c = {'VERT': ('VERTS', 'v'), 'EDGE': ('EDGES', 'e'), 'FACE': ('FACES', 'p'), 'EDGE_FACE': ('EDGES_FACES', 'e'), 'ONLY_FACE': ('FACES_ONLY', 'p')}[type]; _bm('delete', m, **{{'v': 'verts', 'e': 'edges', 'p': 'faces'}[c[1]]: _picked(m, c[1] + '.select')}, context=c[0])
@op('mesh.fill_holes', 'EDIT_MESH')
def _(sides=4): m = _mesh(); _bm('holes_fill', m, edges=_picked(m, 'e.select'), sides=sides)
@op('mesh.subdivide', 'EDIT_MESH')
def _(number_cuts=1, smoothness=0.0, **k):
    if smoothness: raise RuntimeError('not supported by Xen3D: mesh.subdivide smoothness; use a subdivision surface modifier')
    m = _mesh(); _bm('subdivide_edges', m, edges=_picked(m, 'e.select'), cuts=number_cuts, use_grid_fill=True)
@op('mesh.faces_shade_smooth', 'EDIT_MESH')
def _(): m = _mesh(); X.mesh_assign(m, 'p.use_smooth', X.mesh_array(m, 'p.use_smooth') | X.mesh_array(m, 'p.select'))
@op('mesh.faces_shade_flat', 'EDIT_MESH')
def _(): m = _mesh(); X.mesh_assign(m, 'p.use_smooth', X.mesh_array(m, 'p.use_smooth') & ~X.mesh_array(m, 'p.select'))
def _edge_flag(key):
    def f(clear=False, use_verts=False): m = _mesh(); s = X.mesh_array(m, 'e.select'); a = X.mesh_array(m, key); X.mesh_assign(m, key, a & ~s if clear else a | s)
    return f
op('mesh.mark_seam', 'EDIT_MESH')(_edge_flag('e.use_seam')); op('mesh.mark_sharp', 'EDIT_MESH')(_edge_flag('e.use_edge_sharp'))
@op('mesh.separate')
def _(type='SELECTED'):
    from .._scene import active_collection
    for o in ([_active()] if S.mode == 'EDIT' else _sel()):
        if o.type != 'MESH': continue
        m = o.data
        for part in X.separate(m, type):
            d = _data().meshes.new(m.name); X.mesh_replace(d, part); n = o.copy(); n._set('data', d); [c.objects.link(n) for c in o.users_collection]; S.selected[n._h] = True
    S.touch()
