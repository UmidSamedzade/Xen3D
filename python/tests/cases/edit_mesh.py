# kit: edit_kit
"""mesh.* operators that change the shape: topology, places and what is selected afterwards."""
M = O.mesh; K = ('grid', 'mix', 'cube')
def each(name, mode, pick, call, kinds=K, **k):
    for i, x in enumerate(kinds): edit(f'{name}.{x if isinstance(x, str) else i}', x, mode, pick, call, **k)
UP = {'value': (0, 0, .7)}
# extrude
FP = [1, 2, 6, 9]
each('exreg', 'FACE', FP, lambda: M.extrude_region_move(TRANSFORM_OT_translate=UP)); each('exreg0', 'FACE', FP, lambda: M.extrude_region()); each('exregall', 'FACE', 'ALL', lambda: M.extrude_region_move(TRANSFORM_OT_translate=UP), ('grid', 'mix'))
each('exregn', 'FACE', [1, 2], lambda: M.extrude_region_move(MESH_OT_extrude_region={'use_normal_flip': True}, TRANSFORM_OT_translate={'value': (0, 0, .5), 'orient_type': 'NORMAL', 'constraint_axis': (False, False, True)}), ('grid', 'cube'))
each('exsf', 'FACE', FP, lambda: M.extrude_region_shrink_fatten(TRANSFORM_OT_shrink_fatten={'value': .4})); each('exsfe', 'FACE', FP, lambda: M.extrude_region_shrink_fatten(TRANSFORM_OT_shrink_fatten={'value': .4, 'use_even_offset': True}))
each('exrege', 'EDGE', [3, 8, 14], lambda: M.extrude_region_move(TRANSFORM_OT_translate=UP)); each('exregv', 'VERT', [3, 8, 14], lambda: M.extrude_region_move(TRANSFORM_OT_translate=UP))
each('exfaces', 'FACE', FP, lambda: M.extrude_faces_move(TRANSFORM_OT_shrink_fatten={'value': .3})); each('exedges', 'EDGE', [3, 8, 14], lambda: M.extrude_edges_move(TRANSFORM_OT_translate=UP)); each('exverts', 'VERT', [3, 8], lambda: M.extrude_vertices_move(TRANSFORM_OT_translate=UP))
each('excontext', 'FACE', FP, lambda: M.extrude_context_move(TRANSFORM_OT_translate=UP)); each('exrepeat', 'FACE', [2, 3], lambda: M.extrude_repeat(steps=3, offset=(0, 0, .4), scale_offset=1.1)); each('exmani', 'FACE', [4], lambda: M.extrude_manifold(TRANSFORM_OT_translate={'value': (0, 0, -.2)}), ('cube',))
# inset
for n, k in enumerate(({}, {'use_individual': True}, {'depth': .2}, {'use_boundary': False}, {'use_outset': True}, {'use_even_offset': False}, {'use_relative_offset': True}, {'use_select_inset': True}, {'use_edge_rail': True}, {'use_individual': True, 'depth': .1, 'use_even_offset': False})): each(f'inset{n}', 'FACE', [1, 2, 7], lambda: M.inset(thickness=.1, **k))
# delete and dissolve
for t in ('VERT', 'EDGE', 'FACE', 'EDGE_FACE', 'ONLY_FACE'):
    for mode in ('VERT', 'EDGE', 'FACE'): each(f'del{t}{mode}', mode, .15, lambda: M.delete(type=t), ('grid', 'mix'))
each('loose', 'VERT', 'ALL', lambda: M.delete_loose(use_faces=True)); each('looser', 'VERT', 'ALL', lambda: (M.delete(type='ONLY_FACE'), M.delete_loose())[1])
each('deloop', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), M.delete_edgeloop())[1], ('grid', 'cube', 'tube')); each('deloop1', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), M.delete_edgeloop(use_face_split=False))[1], ('grid',))
for v in ([8], [8, 9, 14], [0, 3, 20], .2): each(f'dv{v}', 'VERT', v, lambda: M.dissolve_verts()); each(f'dvs{v}', 'VERT', v, lambda: M.dissolve_verts(use_face_split=True, use_boundary_tear=True))
for v in ([7], [7, 12, 20], [3, 6, 9, 30, 31], .2):
    for n, k in enumerate(({}, {'use_verts': False}, {'use_face_split': True}, {'angle_threshold': .3})): each(f'de{v}.{n}', 'EDGE', v, lambda: M.dissolve_edges(**k))
for v in ([1, 2], [1, 2, 6, 7, 11], .5): each(f'df{v}', 'FACE', v, lambda: M.dissolve_faces()); each(f'dfv{v}', 'FACE', v, lambda: M.dissolve_faces(use_verts=True))
for mode in ('VERT', 'EDGE', 'FACE'): each(f'dmode{mode}', mode, [7, 8], lambda: M.dissolve_mode())
each('dlim', 'FACE', 'ALL', lambda: M.dissolve_limited(angle_limit=.4)); each('degen', 'EDGE', 'ALL', lambda: M.dissolve_degenerate(threshold=.9), ('grid', 'mix'))
each('collapse', 'EDGE', [7, 8, 30], lambda: M.edge_collapse())
# merge
def hist(ids):
    def f():
        b = bmesh.from_edit_mesh(C.object.data); b.verts.ensure_lookup_table(); b.select_history.clear(); [(b.verts[i].select_set(True), b.select_history.add(b.verts[i])) for i in ids]; bmesh.update_edit_mesh(C.object.data)
    return f
for t in ('CENTER', 'COLLAPSE', 'FIRST', 'LAST', 'CURSOR'): each(f'merge{t}', 'VERT', [], lambda: (hist([8, 9, 15, 3])(), M.merge(type=t))[1])
each('rdoubles', 'VERT', 'ALL', lambda: M.remove_doubles(threshold=.93), ('grid', 'cube')); each('rdoublesu', 'VERT', [8, 14], lambda: M.remove_doubles(threshold=.95, use_unselected=True), ('grid',))
# subdivide
for n, k in enumerate(({}, {'number_cuts': 2}, {'smoothness': 1.0}, {'number_cuts': 3, 'smoothness': .5}, {'ngon': False}, {'quadcorner': 'INNERVERT'}, {'quadcorner': 'PATH'}, {'quadcorner': 'FAN', 'number_cuts': 2}, {'quadcorner': 'INNERVERT', 'number_cuts': 2})):
    each(f'sub{n}', 'FACE', [1, 2, 7], lambda: M.subdivide(**k)); each(f'sube{n}', 'EDGE', [7, 12, 14, 20], lambda: M.subdivide(**k)); n > 3 or each(f'suball{n}', 'EDGE', 'ALL', lambda: M.subdivide(**k))
each('unsub', 'FACE', 'ALL', lambda: M.unsubdivide(iterations=1), ('grid', 'cube', 'torus', 'tube')); each('unsub2', 'FACE', 'ALL', lambda: M.unsubdivide(iterations=2), ('grid', 'cube', 'torus', 'tube')); each('unsubs', 'FACE', 'ALL', lambda: (M.subdivide(), M.unsubdivide())[1], ('cube', 'mix', 'grid'))
for t in ('MEDIAN_WEIGHTED', 'MEDIAN', 'BOUNDS'): each(f'poke{t}', 'FACE', [1, 2, 7], lambda: M.poke(offset=.3, center_mode=t))
# triangles
for q in ('BEAUTY', 'FIXED', 'FIXED_ALTERNATE', 'SHORTEST_DIAGONAL', 'LONGEST_DIAGONAL'):
    for g in ('BEAUTY', 'CLIP'): each(f'tri{q}{g}', 'FACE', 'ALL', lambda: M.quads_convert_to_tris(quad_method=q, ngon_method=g), ('mix', 'cube'))
each('quads', 'FACE', 'ALL', lambda: M.tris_convert_to_quads(), ('tri', 'mix')); each('quads2', 'FACE', 'ALL', lambda: M.tris_convert_to_quads(face_threshold=3.14, shape_threshold=3.14), ('tri', 'mix')); each('beautify', 'FACE', 'ALL', lambda: M.beautify_fill(), ('tri', 'mix')); each('beautify2', 'FACE', 'ALL', lambda: M.beautify_fill(angle_limit=.3), ('tri', 'mix'))
# connecting and turning
each('conn', 'VERT', [8, 15], lambda: M.vert_connect()); each('conn2', 'VERT', [7, 8, 14, 15, 20], lambda: M.vert_connect())
def cpath(ids): return lambda: (hist(ids)(), M.vert_connect_path())[1]
each('cpath', 'VERT', [], cpath([1, 26]), ('grid', 'cube')); each('cpath2', 'VERT', [], cpath([7, 15, 20]), ('grid', 'cube')); each('cpath3', 'VERT', [], cpath([0, 29]), ('grid',))
each('concave', 'FACE', 'ALL', lambda: M.vert_connect_concave()); each('nonplanar', 'FACE', 'ALL', lambda: M.vert_connect_nonplanar(angle_limit=.1)); each('rot', 'EDGE', [12, 30], lambda: M.edge_rotate()); each('rotcc', 'EDGE', [12, 30], lambda: M.edge_rotate(use_ccw=True)); each('rot', 'EDGE', [12, 30], lambda: M.edge_rotate(), ('tri',))
# fill
RIM = lambda: (M.select_all(action='SELECT'), M.region_to_loop())
each('eface', 'VERT', [30, 31, 32], lambda: M.edge_face_add(), ('mix',)); each('eface2', 'VERT', [8, 15], lambda: M.edge_face_add()); each('eface3', 'EDGE', [0, 40], lambda: M.edge_face_add(), ('tube',))
def hole(pick):
    def f(): M.select_mode(type='FACE'); m = C.object.data; b = bmesh.from_edit_mesh(m); b.faces.ensure_lookup_table(); [x.select_set(x.index in pick) for x in b.faces]; bmesh.update_edit_mesh(m); M.delete(type='FACE'); M.select_mode(type='EDGE'); M.select_all(action='DESELECT'); M.select_non_manifold(extend=False, use_boundary=True, use_wire=False)
    return f
each('efacehole', 'EDGE', [], lambda: (hole([4])(), M.edge_face_add())[1], ('cube',)); each('fillh', 'EDGE', [], lambda: (hole([4, 5])(), M.fill_holes(sides=0))[1], ('cube',)); each('fill', 'EDGE', [], lambda: (hole([4, 5, 7])(), M.fill())[1], ('cube',)); each('fillnb', 'EDGE', [], lambda: (hole([4, 5, 7])(), M.fill(use_beauty=False))[1], ('cube',)); each('fillann', 'EDGE', [], lambda: (RIM(), M.fill())[1], ('tube',))
for sp, of in ((1, 0), (2, 0), (2, 1), (3, 2)):
    for s in (False, True): each(f'fgrid{sp}{of}{s}', 'EDGE', [], lambda: (hole([4])(), M.fill_grid(span=sp, offset=of, use_interp_simple=s))[1], ('cube',)); each(f'fgridt{sp}{of}{s}', 'EDGE', list(range(0, 8)), lambda: M.fill_grid(span=sp, offset=of, use_interp_simple=s), (( [[math.cos(math.tau * i / 8), math.sin(math.tau * i / 8) * 1.4, .1 * (i % 3)] for i in range(8)], [[i, (i + 1) % 8] for i in range(8)], []),))
RI = lambda n, z, r, tw=0, x=0: [[x + r * math.cos(math.tau * (i + tw) / n), r * math.sin(math.tau * (i + tw) / n), z] for i in range(n)]
LP = lambda n, s: [[s + i, s + (i + 1) % n] for i in range(n)]
TWO = (RI(8, 0, 1) + RI(8, 2, 1.3, .3), LP(8, 0) + LP(8, 8), []); ODD = (RI(8, 0, 1) + RI(6, 2, 1.3, .3), LP(8, 0) + LP(6, 8), []); THREE = (RI(8, 0, 1) + RI(8, 2, 1.3, .3) + RI(8, 3, .6, .1, .5), LP(8, 0) + LP(8, 8) + LP(8, 16), [])
def bridge(n, mesh, **k): edit(f'bridge{n}', mesh, 'EDGE', 'ALL', lambda: M.bridge_edge_loops(**k))
bridge('two', TWO); bridge('odd', ODD); bridge('three', THREE); bridge('closed', THREE, type='CLOSED'); bridge('twist', TWO, twist_offset=2); bridge('merge', TWO, use_merge=True, merge_factor=.3)
for i in ('LINEAR', 'PATH', 'SURFACE'): bridge(f'cuts{i}', TWO, number_cuts=2, interpolation=i); bridge(f'cuts{i}s', TWO, number_cuts=3, interpolation=i, smoothness=.5, profile_shape='SPHERE', profile_shape_factor=.3)
for i in ('LINEAR', 'PATH', 'SURFACE'): each(f'ering{i}', 'EDGE', [12], lambda: (M.select_edge_ring_multi(), M.subdivide_edgering(number_cuts=2, interpolation=i))[1], ('grid', 'tube')); each(f'eringp{i}', 'EDGE', [12], lambda: (M.select_edge_ring_multi(), M.subdivide_edgering(number_cuts=2, interpolation=i, profile_shape_factor=.4))[1], ('tube',))
each('offl', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), M.offset_edge_loops())[1], ('grid', 'tube', 'cube')); each('offlc', 'EDGE', [12, 13], lambda: M.offset_edge_loops(use_cap_endpoint=True), ('grid', 'cube')); each('offls', 'EDGE', [12], lambda: (M.select_edge_loop_multi(), M.offset_edge_loops_slide(TRANSFORM_OT_edge_slide={'value': .3}))[1], ('grid', 'tube'))
