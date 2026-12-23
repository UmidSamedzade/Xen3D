# kit: edit_kit
"""Operators of bmesh.ops on small uneven meshes: the mesh afterwards and what they return."""
B = bmesh.ops
KINDS = ('grid', 'mix', 'cube', 'tube')
def each(name, call, kinds=KINDS):
    for k in kinds: bm_op(f'{name}.{k}', k, call)
def ge(b, *i): return [b.edges[k] for k in i]
def gf(b, *i): return [b.faces[k] for k in i]
def gv(b, *i): return [b.verts[k] for k in i]
def geom(b, f): f = gf(b, *f); return f + list(dict.fromkeys(e for x in f for e in x.edges)) + list(dict.fromkeys(v for x in f for v in x.verts))


each('rot', lambda b: B.rotate_edges(b, edges=[e for e in ge(b, 7, 20) if len(e.link_faces) == 2])); each('rotcc', lambda b: B.rotate_edges(b, edges=[e for e in ge(b, 7, 20) if len(e.link_faces) == 2], use_ccw=True))
each('concave', lambda b: B.connect_verts_concave(b, faces=b.faces[:]), ('grid', 'mix')); each('unsub', lambda b: B.unsubdivide(b, verts=b.verts[:], iterations=1), ('grid', 'cube', 'tube')); each('planar', lambda b: B.planar_faces(b, faces=gf(b, 1, 2, 7), iterations=3, factor=.5)); each('flat', lambda b: B.flatten(b, geom=geom(b, (1, 2, 7)), factor=1.0))
each('circ', lambda b: B.circularize(b, geom=geom(b, (1, 2, 6, 7)), factor=1.0, regular=True, flatten=1.0), ('grid', 'tube')); each('space', lambda b: B.space_edge_loops_evenly(b, geom=[e for e in b.edges if all(v.index in range(6, 12) for v in e.verts)], factor=1.0), ('grid',)); each('spacel', lambda b: B.space_edge_loops_evenly(b, geom=[e for e in b.edges if all(v.index in range(6, 12) for v in e.verts)], factor=1.0, interpolation='LINEAR'), ('grid',))
each('bise', lambda b: B.bisect_edges(b, edges=ge(b, 3, 7, 12), cuts=1)); each('bise3', lambda b: B.bisect_edges(b, edges=ge(b, 3, 7, 12), cuts=3)); each('bisep', lambda b: B.bisect_edges(b, edges=ge(b, 3, 7), cuts=1, edge_percents={b.edges[3]: .2, b.edges[7]: .8}))
each('solid', lambda b: B.solidify(b, geom=geom(b, (1, 2, 7)), thickness=.1), ('grid', 'cube')); each('wire', lambda b: B.wireframe(b, faces=b.faces[:], thickness=.05, use_boundary=True, use_even_offset=True, use_replace=True), ('grid', 'cube'))
def hole(b, i): B.delete(b, geom=gf(b, *i), context='FACES'); b.edges.ensure_lookup_table(); b.faces.ensure_lookup_table(); b.verts.ensure_lookup_table(); return [e for e in b.edges if len(e.link_faces) == 1]
def rim(b, i): return [e for e in hole(b, i) if not all(abs(v.co.x) > 2.2 or abs(v.co.y) > 1.7 for v in e.verts)]
def rows(l): return [e for e in l if abs(e.verts[0].co.x - e.verts[1].co.x) > .5]
each('netfill', lambda b: B.edgenet_fill(b, edges=rim(b, (6, 7)), sides=0), ('grid',)); each('trifill', lambda b: B.triangle_fill(b, edges=rim(b, (6, 7)), use_beauty=True), ('grid',)); each('gridfill', lambda b: B.grid_fill(b, edges=rows(rim(b, (6, 7, 11, 12)))), ('grid',)); each('gridsimple', lambda b: B.grid_fill(b, edges=rows(rim(b, (6, 7, 11, 12))), use_interp_simple=True), ('grid',)); each('netprep', lambda b: B.edgenet_prepare(b, edges=rim(b, (6, 7))), ('grid',))
def ring(b): return [e for e in b.edges if {v.index % 6 for v in e.verts} == {2, 3}]
each('ering', lambda b: B.subdivide_edgering(b, edges=ring(b), interp_mode='LINEAR', cuts=3), ('grid',)); each('offs', lambda b: B.offset_edgeloops(b, edges=[e for e in b.edges if all(v.index in (7, 8, 9, 10) for v in e.verts)]), ('grid',)); each('offsc', lambda b: B.offset_edgeloops(b, edges=[e for e in b.edges if all(v.index in (7, 8, 9, 10) for v in e.verts)], use_cap_endpoint=True), ('grid',))
def tri(b): return B.triangulate(b, faces=b.faces[:])
each('beaut', lambda b: (tri(b), B.beautify_fill(b, faces=b.faces[:], edges=[e for e in b.edges if len(e.link_faces) == 2]))[1], ('grid', 'cube')); each('beauta', lambda b: (tri(b), B.beautify_fill(b, faces=b.faces[:], edges=[e for e in b.edges if len(e.link_faces) == 2], method='ANGLE'))[1], ('grid', 'cube'))
for c in (False, True):
    for u in (False, True):
        for s in (False, True): each(f'region{c:d}{u:d}{s:d}', lambda b: B.region_extend(b, geom=geom(b, (7, 8, 12, 13) if c else (7, 12)), use_contract=c, use_faces=u, use_face_step=s), ('grid', 'mix'))
for n in ('uv_sphere',):
    for a in ((4, 3), (8, 6), (5, 2), (32, 16)): bm_op(f'sphere{a}.grid', 'box', lambda b: (b.clear(), B.create_uvsphere(b, u_segments=a[0], v_segments=a[1], radius=1.5))[1])


# Values of face corners.
def data(name, call):
    b = bmesh.new(); m = D.meshes.new('d'); m.from_pydata(*shape('grid')); b.from_mesh(m); b.verts.ensure_lookup_table(); b.edges.ensure_lookup_table(); b.faces.ensure_lookup_table(); u = b.loops.layers.uv.new('U'); c = b.loops.layers.float_color.new('C'); r = random.Random(4)
    for f in b.faces:
        f.material_index = f.index % 3; f.smooth = f.index % 2 == 0
        for l in f.loops: l[u].uv = (r.random(), r.random()); l[c] = (r.random(), r.random(), r.random(), 1)
    try: x = call(b); x = sorted(i.index for l in (x or {}).values() for i in l) if isinstance(x, dict) or x is None else x
    except Exception as e: x = 'raises ' + type(e).__name__
    fact('d.' + name, [x, [[f.material_index, f.smooth, [v.index for v in f.verts]] for f in b.faces], [[[round(q, 5) for q in l[u].uv], [round(q, 5) for q in l[c]]] for f in b.faces for l in f.loops]]); b.free()
for w in (False, True): data(f'ruv{w:d}', lambda b: B.rotate_uvs(b, faces=gf(b, 1, 7), use_ccw=w)); data(f'rcol{w:d}', lambda b: B.rotate_colors(b, faces=gf(b, 1, 7), use_ccw=w, color_index=0))
data('vuv', lambda b: B.reverse_uvs(b, faces=gf(b, 1, 7))); data('vcol', lambda b: B.reverse_colors(b, faces=gf(b, 1, 7), color_index=0)); data('avg', lambda b: B.average_vert_facedata(b, verts=gv(b, 7, 8, 14))); data('pm', lambda b: B.pointmerge_facedata(b, verts=gv(b, 7, 8, 14), vert_target=b.verts[8])); data('coll', lambda b: B.collapse_uvs(b, edges=ge(b, 7, 12, 20)))
def flipped(b): [f.normal_flip() for f in gf(b, 7, 8, 12)]; return gf(b, 7, 8, 12)
data('fillnor', lambda b: B.face_attribute_fill(b, faces=flipped(b), use_normals=True)); data('fillall', lambda b: B.face_attribute_fill(b, faces=b.faces[:], use_data=True, use_normals=True))
