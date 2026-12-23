# kit: edit_kit
"""mesh.select_* and its relatives."""
M = O.mesh; K = ('grid', 'mix', 'cube'); ts = C.tool_settings
def each(name, mode, pick, call, kinds=K, **k):
    for x in kinds: edit(f'{name}.{x}', x, mode, pick, call, **k)
for mode in ('VERT', 'EDGE', 'FACE'):
    for step in (True, False):
        each(f'more{step}.{mode}', mode, .12, lambda: M.select_more(use_face_step=step)); each(f'less{step}.{mode}', mode, .8, lambda: M.select_less(use_face_step=step))
    each(f'linked.{mode}', mode, [3], lambda: M.select_linked(delimit=set()))
    each(f'loose.{mode}', mode, [0], lambda: M.select_loose()); each(f'random.{mode}', mode, [], lambda: M.select_random(ratio=.4, seed=3)); each(f'random1.{mode}', mode, [1], lambda: M.select_random(ratio=.5, seed=0, action='DESELECT'))
    each(f'axis.{mode}', mode, [4], lambda: M.select_mirror(axis={'X'}), seed=1)
    each(f'invert.{mode}', mode, .4, lambda: M.select_all(action='INVERT')); each(f'toggle.{mode}', mode, .4, lambda: M.select_all(action='TOGGLE'))
    each(f'hide.{mode}', mode, .2, lambda: (M.hide(), M.reveal(select=True))[1]); each(f'hideun.{mode}', mode, .4, lambda: (M.hide(unselected=True), M.select_all(action='SELECT'))[1]); each(f'hide0.{mode}', mode, .2, lambda: (M.hide(), M.select_all(action='INVERT'), M.reveal(select=False))[2])
    each(f'ungrouped.{mode}', mode, [2], lambda: M.select_ungrouped())
    for t in ('VERT', 'EDGE', 'FACE'):
        for ex in (False, True): each(f'mode{ex}.{mode}{t}', mode, .4, lambda: M.select_mode(type=t, use_extend=False, use_expand=ex), ('grid', 'mix'))
for mode in ('VERT', 'EDGE'):
    each(f'nonman.{mode}', mode, [0], lambda: M.select_non_manifold()); each(f'nonman2.{mode}', mode, [0], lambda: M.select_non_manifold(extend=False, use_wire=False, use_boundary=False))
each('nonman3', 'VERT', [], lambda: M.select_non_manifold(use_verts=False), ('mix',))
for e in (7, 12, 20, 33):
    each(f'loops.{e}', 'EDGE', [e], lambda: M.select_edge_loop_multi(), K + ('tube', 'tri')); each(f'rings.{e}', 'EDGE', [e], lambda: M.select_edge_ring_multi(), K + ('tube', 'tri')); each(f'bound.{e}', 'EDGE', [e], lambda: M.select_boundary_loop_multi(), ('grid', 'mix', 'tube'))
each('sides', 'FACE', [], lambda: M.select_face_by_sides(number=4, type='EQUAL')); each('sides3', 'FACE', [1], lambda: M.select_face_by_sides(number=4, type='NOTEQUAL', extend=False))
each('sidesv', 'VERT', [], lambda: M.select_face_by_sides(number=4, type='LESS'))
each('poles', 'VERT', [], lambda: M.select_by_pole_count()); each('poles3', 'VERT', [0], lambda: M.select_by_pole_count(pole_count=3, type='EQUAL', exclude_nonmanifold=False, extend=True))
each('sharp', 'EDGE', [], lambda: M.edges_select_sharp(sharpness=.2)); each('flat', 'FACE', [5], lambda: M.faces_select_linked_flat(sharpness=.35)); each('interior', 'FACE', [], lambda: M.select_interior_faces())
each('tolo', 'FACE', .5, lambda: M.region_to_loop()); each('region', 'EDGE', [], lambda: (M.select_all(action='DESELECT'), M.loop_to_region())[1])
for b in (False, True): each(f'loopregion{b}', 'FACE', [1, 2, 6, 7], lambda: (M.region_to_loop(), M.loop_to_region(select_bigger=b))[1])
for a in 'XYZ':
    for s in ('POS', 'NEG', 'ALIGN'):
        def f():
            b = bmesh.from_edit_mesh(C.object.data); b.verts.ensure_lookup_table(); [v.select_set(False) for v in b.verts]; b.select_history.clear(); v = b.verts[12]; v.select_set(True); b.select_history.add(v); bmesh.update_edit_mesh(C.object.data); return M.select_axis(axis=a, sign=s, threshold=.2)
        each(f'axis{a}{s}', 'VERT', [], f, ('grid', 'cube'))
def path(kind, i, j, **k):
    def f():
        b = bmesh.from_edit_mesh(C.object.data); s = {'VERT': b.verts, 'EDGE': b.edges, 'FACE': b.faces}[kind]; s.ensure_lookup_table(); [x.select_set(True) for x in (s[i], s[j])]; bmesh.update_edit_mesh(C.object.data); return M.shortest_path_select(**k)
    return f
for kind, i, j in (('VERT', 0, 28), ('VERT', 3, 25), ('EDGE', 2, 40), ('FACE', 0, 11), ('FACE', 2, 14)):
    for n, k in enumerate(({}, {'use_face_step': True}, {'use_topology_distance': True}, {'use_fill': True}, {'use_face_step': True, 'use_topology_distance': True})): each(f'path{kind}{i}.{n}', kind, [], path(kind, i, j, **k))
SIM = {'VERT': ('VERT_NORMAL', 'VERT_FACES', 'VERT_EDGES'), 'EDGE': ('EDGE_LENGTH', 'EDGE_DIR', 'EDGE_FACES', 'EDGE_FACE_ANGLE'), 'FACE': ('FACE_AREA', 'FACE_SIDES', 'FACE_PERIMETER', 'FACE_NORMAL', 'FACE_COPLANAR', 'FACE_SMOOTH', 'FACE_MATERIAL')}
for mode, l in SIM.items():
    for t in l:
        for c in ('EQUAL', 'GREATER', 'LESS'): each(f'similar.{t}.{c}', mode, [5, 9], lambda: M.select_similar(type=t, compare=c, threshold=.1))
each('nth', 'VERT', 'ALL', lambda: M.select_nth()); each('delim', 'FACE', [6], lambda: (M.mark_seam(), M.select_linked(delimit={'SEAM'}))[1])
def nth(**k):
    def f():
        b = bmesh.from_edit_mesh(C.object.data); b.faces.ensure_lookup_table(); [x.select_set(True) for x in b.faces]; b.faces.active = b.faces[0]; b.select_history.clear(); b.select_history.add(b.faces[0]); bmesh.update_edit_mesh(C.object.data); return M.select_nth(**k)
    return f
for n, k in enumerate(({}, {'skip': 2, 'nth': 1}, {'skip': 1, 'nth': 2, 'offset': 1})): each(f'nth{n}', 'FACE', [], nth(**k))
