# kit: edit_kit
"""Custom normals and booleans in edit mode."""
def nor(name, call, pick=(1, 2, 7), smooth=True):
    o = make('grid', 1, 'FACE', pick, jitter=.25); O.object.mode_set(mode='OBJECT'); [setattr(p, 'use_smooth', smooth) for p in o.data.polygons]; O.object.mode_set(mode='EDIT')
    try: r = sorted(call() or ())
    except Exception as e: r = 'raises ' + type(e).__name__
    O.object.mode_set(mode='OBJECT'); m = o.data; fact('n.' + name, [r, m.has_custom_normals, [[round(x + .0037, 2) for x in n.vector] for n in m.corner_normals]])
M = O.mesh
nor('add', lambda: M.customdata_custom_splitnormals_add()); nor('clear', lambda: (M.customdata_custom_splitnormals_add(), M.customdata_custom_splitnormals_clear())[1]); nor('clear0', lambda: M.customdata_custom_splitnormals_clear()); nor('faces', lambda: M.set_normals_from_faces()); nor('facesflat', lambda: M.set_normals_from_faces(), smooth=False)
for t in ('CUSTOM_NORMAL', 'FACE_AREA', 'CORNER_ANGLE'): nor('avg' + t, lambda: M.average_normals(average_type=t)); nor('avgflat' + t, lambda: M.average_normals(average_type=t), smooth=False)
nor('split', lambda: M.split_normals()); nor('merge', lambda: M.merge_normals()); nor('mergesplit', lambda: (M.split_normals(), M.merge_normals())[1]); nor('point', lambda: M.point_normals(target_location=(0, 0, 3))); nor('pointinv', lambda: M.point_normals(target_location=(1, 0, 3), invert=True)); nor('pointal', lambda: M.point_normals(target_location=(1, 0, 3), align=True))


def two(name, call):
    """A box with another one, chosen, through its side."""
    a = [[x, y, z] for z in (-1, 1) for y in (-1, 1) for x in (-1, 1)]; q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
    v = a + [[x * .5 + .9, y * .4 + .1, z * .6 + .05] for x, y, z in a]; o = make((v, [], q + [[i + 8 for i in f] for f in q]), 1, 'FACE', range(6, 12)); b = None
    try: r = sorted(call())
    except Exception as e: r = 'raises ' + type(e).__name__
    O.object.mode_set(mode='OBJECT'); b = bmesh.new(); b.from_mesh(o.data); bmesh.ops.recalc_face_normals(b, faces=b.faces[:]); fact('b.' + name, [r, round(b.calc_volume(), 5), round(sum(f.calc_area() for f in b.faces), 5), all(e.is_manifold for e in b.edges), len(b.verts)]); b.free()
for k in ('DIFFERENCE', 'UNION', 'INTERSECT'): two(k, lambda: M.intersect_boolean(operation=k, solver='EXACT')); two(k + 'swap', lambda: M.intersect_boolean(operation=k, use_swap=True, solver='EXACT'))
