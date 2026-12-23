# kit: edit_kit
"""mesh.* operators, second part: moving, cutting, copying, ordering and attributes."""
M = O.mesh; K = ('grid', 'mix', 'cube')
def each(name, mode, pick, call, kinds=K, **k):
    for i, x in enumerate(kinds): edit(f'{name}.{x if isinstance(x, str) else i}', x, mode, pick, call, **k)
V = [7, 8, 14, 15, 20]
for n, k in enumerate(({'factor': .5}, {'factor': .5, 'repeat': 3}, {'factor': 1, 'xaxis': False}, {'factor': -.3})): each(f'smooth{n}', 'VERT', 'ALL', lambda: M.vertices_smooth(**k)); each(f'smoothv{n}', 'VERT', V, lambda: M.vertices_smooth(**k))
for n, k in enumerate(({}, {'repeat': 3}, {'preserve_volume': False}, {'lambda_factor': .3, 'lambda_border': .1, 'use_x': False})): each(f'lap{n}', 'VERT', 'ALL', lambda: M.vertices_smooth_laplacian(**k)); each(f'lapv{n}', 'VERT', V, lambda: M.vertices_smooth_laplacian(**k))
each('planar', 'FACE', 'ALL', lambda: M.face_make_planar(factor=1, repeat=1)); each('planar2', 'FACE', [1, 2, 7], lambda: M.face_make_planar(factor=.5, repeat=5))
for n, k in enumerate(({}, {'factor': .5}, {'method': 'NORMAL'}, {'lock': (False, False, True)})): each(f'flatten{n}', 'FACE', [1, 2, 6], lambda: M.flatten(**k)); each(f'flattenv{n}', 'VERT', [1, 2, 7, 8, 13], lambda: M.flatten(**k))
for n, k in enumerate(({}, {'factor': .5}, {'fit_method': 'CONTRACT'}, {'regular': False}, {'flatten': 0}, {'use_custom_radius': True, 'custom_radius': .7}, {'angle': .5}, {'lock': (True, False, False)})): each(f'circ{n}', 'FACE', [1, 2, 6, 7], lambda: M.circularize(**k), ('grid', 'cube'))
for n, k in enumerate(({}, {'factor': .5}, {'interpolation': 'LINEAR'}, {'lock': (True, False, False)})): each(f'space{n}', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), M.space_edge_loops_evenly(**k))[1], ('grid', 'tube', 'cube'))
for n, k in enumerate(({}, {'use_fill': True}, {'clear_inner': True}, {'clear_outer': True, 'use_fill': True}, {'flip': True, 'clear_inner': True})): each(f'bis{n}', 'FACE', 'ALL', lambda: M.bisect(plane_co=(.1, 0, 0), plane_no=(1, .3, .2), **k))
each('bispart', 'FACE', [1, 2, 3, 6, 7, 8], lambda: M.bisect(plane_co=(.1, 0, 0), plane_no=(1, .3, .2)))
for n, k in enumerate(({}, {'dupli': True}, {'use_normal_flip': True}, {'angle': 6.283185307, 'steps': 8}, {'angle': 6.283185307, 'steps': 8, 'use_auto_merge': False})): each(f'spin{n}', 'EDGE', [1, 3, 6], lambda: M.spin(**{'steps': 4, 'angle': 1.2, 'center': (6, 0, 0), 'axis': (0, 0, 1), **k}), ('grid',)); each(f'spinf{n}', 'FACE', [1, 2], lambda: M.spin(**{'steps': 4, 'angle': 1.2, 'center': (0, -4, 0), 'axis': (1, 0, 0), **k}), ('grid', 'cube'))
LINE = ([[1, 0, 0], [1.2, 0, .3], [1, 0, .7]], [[0, 1], [1, 2]], []); each('screw', 'VERT', 'ALL', lambda: M.screw(steps=5, turns=2, center=(0, 0, 0), axis=(0, 0, 1)), (LINE,))
each('split', 'FACE', [1, 2, 6], lambda: M.split()); each('dup', 'FACE', [1, 2, 6], lambda: M.duplicate()); each('dupm', 'VERT', V, lambda: M.duplicate_move(TRANSFORM_OT_translate={'value': (0, 0, 1)})); each('esplit', 'EDGE', [7, 12, 14, 20], lambda: M.edge_split()); each('esplitv', 'VERT', [8, 14], lambda: M.edge_split(type='VERT')); each('esplit2', 'EDGE', [7, 12, 14, 20], lambda: M.edge_split(type='VERT'))
for d in ('NEGATIVE_X', 'POSITIVE_X', 'NEGATIVE_Y', 'POSITIVE_Z'): each(f'symm{d}', 'FACE', 'ALL', lambda: M.symmetrize(direction=d)); each(f'snap{d}', 'VERT', 'ALL', lambda: M.symmetry_snap(direction=d, threshold=.3)); 
each('snapf', 'VERT', 'ALL', lambda: M.symmetry_snap(threshold=.3, factor=.2, use_center=False))
for n, k in enumerate(({}, {'use_replace': False}, {'use_boundary': False}, {'use_even_offset': False}, {'use_relative_offset': True}, {'offset': .1, 'thickness': .05})): each(f'wire{n}', 'FACE', 'ALL', lambda: M.wireframe(**{'thickness': .1, **k})); each(f'wires{n}', 'FACE', [1, 2, 6], lambda: M.wireframe(**{'thickness': .1, **k}))
each('solid', 'FACE', 'ALL', lambda: M.solidify(thickness=.2)); each('solids', 'FACE', [1, 2, 6], lambda: M.solidify(thickness=.2))
for n, k in enumerate(({}, {'join_triangles': False}, {'delete_unused': False, 'join_triangles': False}, {'use_existing_faces': False, 'join_triangles': False})): each(f'hull{n}', 'VERT', 'ALL', lambda: M.convex_hull(**k))
each('flip', 'FACE', [1, 2, 6], lambda: M.flip_normals()); each('consist', 'FACE', 'ALL', lambda: (M.select_all(action='DESELECT'), M.select_random(ratio=.4), M.flip_normals(), M.select_all(action='SELECT'), M.normals_make_consistent())[-1], ('cube', 'torus')); each('consisti', 'FACE', 'ALL', lambda: M.normals_make_consistent(inside=True), ('cube', 'torus'))
each('byedges', 'EDGE', [], lambda: 0, ())
for d in (.5, .3): each(f'deci{d}', 'FACE', 'ALL', lambda: M.decimate(ratio=d), ('cube',), sel=False)
# slide, rip
for v in (.3, -.4, 1.0): each(f'eslide{v}', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), O.transform.edge_slide(value=v))[1], ('grid', 'cube', 'tube')); each(f'eslideeven{v}', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), O.transform.edge_slide(value=v, use_even=True))[1], ('grid', 'cube', 'tube'))
each('eslideone', 'EDGE', [12], lambda: O.transform.edge_slide(value=.3), ('grid', 'cube'))
each('ripe', 'EDGE', [7, 12], lambda: M.rip_edge(), ('grid',)); each('bevel', 'EDGE', [7, 12, 14], lambda: M.bevel(offset=.1)); each('bevel3', 'EDGE', [7, 12, 14], lambda: M.bevel(offset=.1, segments=3)); each('bevelv', 'VERT', [8, 14], lambda: M.bevel(offset=.1, affect='VERTICES', segments=2)); each('bevelall', 'EDGE', 'ALL', lambda: M.bevel(offset=.1), ('cube',)); each('bevelp', 'EDGE', [7, 12], lambda: M.bevel(offset_pct=20, offset_type='PERCENT'), ('cube', 'grid')); each('bevelc', 'EDGE', 'ALL', lambda: M.bevel(offset=2, clamp_overlap=True), ('box',))
# order
def order(m): return [[p.vertices[0] for p in m.polygons], [list(e.vertices) for e in m.edges], [[round(x, 4) for x in v.co] for v in m.vertices]]
for t in ('SELECTED', 'REVERSE', 'MATERIAL', 'RANDOMIZE', 'CURSOR_DISTANCE'):
    for e in ({'VERT'}, {'EDGE'}, {'FACE'}): each(f'sort{t}{sorted(e)[0]}', 'FACE', [3, 5, 9] if t == 'SELECTED' else 'ALL', lambda: M.sort_elements(type=t, elements=e, seed=2), ('grid', 'cube'), more=order)
each('flipquad', 'FACE', [1, 2, 6], lambda: M.flip_quad_tessellation(), more=order)
# attributes
def attrs(m): return {a.name: [a.domain, a.data_type, [getattr(x, 'value', None) if hasattr(x, 'value') else list(x.vector) if hasattr(x, 'vector') else list(x.color) for x in a.data]] for a in m.attributes if a.name not in ('position', '.edge_verts', '.corner_vert', '.corner_edge', '.select_vert', '.select_edge', '.select_poly')}
EM = [7, 12, 14]
for n, f in {'seam': lambda: M.mark_seam(), 'seamc': lambda: (M.mark_seam(), M.mark_seam(clear=True))[1], 'sharp': lambda: M.mark_sharp(), 'sharpv': lambda: M.mark_sharp(use_verts=True), 'crease': lambda: O.transform.edge_crease(value=.6), 'crease2': lambda: (O.transform.edge_crease(value=.6), O.transform.edge_crease(value=-.2))[1], 'bw': lambda: O.transform.edge_bevelweight(value=.4), 'free': lambda: M.mark_freestyle_edge(), 'angle': lambda: M.set_sharpness_by_angle(angle=.3), 'smooth': lambda: M.faces_shade_smooth(), 'flat': lambda: M.faces_shade_flat()}.items(): each('at' + n, 'EDGE', EM, f, ('grid', 'cube'), more=attrs)
each('atvc', 'VERT', V, lambda: O.transform.vert_crease(value=.5), ('grid',), more=attrs); each('atff', 'FACE', [1, 2], lambda: M.mark_freestyle_face(), ('grid',), more=attrs)
def uv(m): return {u.name: [[round(x, 5) for x in l.uv] for l in u.data] for u in m.uv_layers}
def withuv(f):
    def g(): M.uv_texture_add(); b = bmesh.from_edit_mesh(C.object.data); l = b.loops.layers.uv.active; r = random.Random(3); [setattr(x[l], 'uv', (r.random(), r.random())) for p in b.faces for x in p.loops]; bmesh.update_edit_mesh(C.object.data); return f()
    return g
each('uvadd', 'FACE', [1], lambda: M.uv_texture_add(), ('grid',), more=uv); each('uvrem', 'FACE', [1], lambda: (M.uv_texture_add(), M.uv_texture_add(), M.uv_texture_remove())[2], ('grid',), more=lambda m: [u.name for u in m.uv_layers])
each('uvrot', 'FACE', [1, 2, 6], withuv(lambda: M.uvs_rotate()), ('grid', 'mix'), more=uv); each('uvrotc', 'FACE', [1, 2, 6], withuv(lambda: M.uvs_rotate(use_ccw=True)), ('grid', 'mix'), more=uv); each('uvrev', 'FACE', [1, 2, 6], withuv(lambda: M.uvs_reverse()), ('grid', 'mix'), more=uv)
