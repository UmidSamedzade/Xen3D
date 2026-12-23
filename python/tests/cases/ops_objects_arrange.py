import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 3) for x in v]
def MW(o): C.view_layer.update(); return [R(r) for r in o.matrix_world]
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for c in (D.meshes, D.materials, D.cameras, D.lights, D.collections, D.curves):
        for x in list(c): c.remove(x)
def mesh(name, loc=(0, 0, 0), size=2, rot=(0, 0, 0)):
    O.mesh.primitive_cube_add(size=size, location=loc, rotation=rot); o = C.object; o.name = name; o.data.name = name; return o
def pick(*sel, active=None):
    O.object.select_all(action='DESELECT')
    for o in sel: o.select_set(True)
    C.view_layer.objects.active = active or (sel[-1] if sel else None)
def locs(): C.view_layer.update(); return {o.name: [R(o.location), R(o.rotation_euler), R(o.scale)] for o in D.objects}
def three():
    wipe(); a = mesh('A', (1, 2, 3)); b = mesh('B', (5, -1, 0), 1, (0, 0, .6)); c = mesh('Cc', (-4, 6, 2), 3); b.scale = (1, 2, 1); C.scene.cursor.location = (2, 2, 2); pick(a, b, c, active=b); C.view_layer.update(); return a, b, c
for mode in ('OPT_1', 'OPT_2', 'OPT_3'):
    for rel in ('OPT_1', 'OPT_2', 'OPT_3', 'OPT_4'):
        three(); fact('align %s %s' % (mode, rel), [sorted(O.object.align(align_mode=mode, relative_to=rel, align_axis={'X', 'Y'})), locs()])
three(); fact('align_noqual', [sorted(O.object.align(bb_quality=False, align_axis={'Z'})), locs()])
for seed in (0, 1, 5):
    three(); fact('random %d' % seed, sorted(O.object.randomize_transform(random_seed=seed, loc=(1, 2, 3), rot=(.5, .25, 0), scale=(2, 1.5, 1))))
three(); fact('random_even', sorted(O.object.randomize_transform(random_seed=2, scale=(3, 1, 1), scale_even=True, use_loc=False, use_rot=False)))
three(); fact('random_delta', sorted(O.object.randomize_transform(random_seed=2, loc=(1, 1, 1), use_delta=True)))
def col_names(): return sorted([c.name, sorted(o.name for o in c.objects), sorted(x.name for x in c.children)] for c in [C.scene.collection] + list(D.collections))
a, b, c = three(); fact('col_create', [sorted(O.collection.create(name='G')), col_names()])
fact('col_objects_select', [sorted(O.object.collection_objects_select()) if pick(a) is None else 0, sorted(o.name for o in C.selected_objects)])
fact('col_add', [sorted(O.object.collection_add()), col_names()])
attempt('col_link', lambda: [sorted(O.object.collection_link(collection='G')), col_names()])
attempt('col_remove', lambda: [sorted(O.object.collection_remove()), col_names()])
a, b, c = three(); O.collection.create(name='G'); pick(a, b, active=a); attempt('col_unlink', lambda: [sorted(O.object.collection_unlink()), col_names()])
a, b, c = three(); O.collection.create(name='G'); pick(a, b, active=a); attempt('col_objects_remove', lambda: [sorted(O.collection.objects_remove(collection='G')), col_names()])
a, b, c = three(); O.collection.create(name='G'); d = mesh('D'); pick(d, a, active=a); attempt('col_objects_add_active', lambda: [sorted(O.collection.objects_add_active(collection='G')), col_names()])
attempt('col_objects_remove_active', lambda: [sorted(O.collection.objects_remove_active(collection='G')), col_names()])
attempt('col_objects_remove_all', lambda: [sorted(O.collection.objects_remove_all()), col_names()])
a, b, c = three(); O.collection.create(name='G'); G = D.collections['G']
fact('instance_add', [sorted(O.object.collection_instance_add(collection='G', location=(1, 0, 0))), [C.object.name, C.object.instance_type, C.object.instance_collection.name, C.object.users_collection[0].name]])
fact('realize', [sorted(O.object.duplicates_make_real()), sorted([o.name, R(o.location), o.instance_type, o.parent.name if o.parent else None, o.select_get()] for o in D.objects), C.object.name])
a, b, c = three(); O.collection.create(name='G'); C.scene.cursor.location = (1, 1, 1); G = D.collections['G']; pick(a)
fact('offset_cursor', [sorted(O.object.instance_offset_from_cursor()), R(G.instance_offset)])
attempt('offset_object', lambda: [sorted(O.object.instance_offset_from_object()), R(G.instance_offset)])
attempt('offset_to_cursor', lambda: [sorted(O.object.instance_offset_to_cursor()), R(C.scene.cursor.location)])
a, b, c = three(); pick(a, b, active=a); fact('subset', [sorted(O.object.subdivision_set(level=2)), [[m.type, m.name, m.levels, m.render_levels] for o in (a, b, c) for m in o.modifiers]]); fact('subrel', [sorted(O.object.subdivision_set(level=1, relative=True)), [[o.name, m.levels, m.render_levels] for o in (a, b, c) for m in o.modifiers]])
fact('sub0', [sorted(O.object.subdivision_set(level=0)), [[o.name, m.levels] for o in (a, b, c) for m in o.modifiers]])
a, b, c = three(); me = a.data; fact('data_add', [sorted(O.object.data_instance_add(type='MESH', name='B', location=(0, 0, 9))), C.object.name, C.object.data.name])
a, b, c = three(); uvn = a.data.uv_layers[0].data
for l in b.data.uv_layers[0].data: l.uv = (l.uv[0] * .5, l.uv[1] * .5)
pick(a, b, active=b); fact('join_uvs', [sorted(O.object.join_uvs()), R(a.data.uv_layers[0].data[2].uv)])
a, b, c = three(); a.data.remesh_voxel_size = .5; pick(a); fact('voxel', [sorted(O.object.voxel_remesh()), [len(a.data.vertices), len(a.data.polygons), [round(v, 2) for v in a.dimensions]]])
wipe(); a = mesh('A'); cu = D.curves.new('cu', 'CURVE'); cu.bevel_depth = .1; s = cu.splines.new('POLY'); s.points.add(1); s.points[1].co = (1, 0, 0, 1); k = D.objects.new('K', cu); C.collection.objects.link(k); e = D.objects.new('E', None); C.collection.objects.link(e); pick(a, k, e, active=a)
fact('visual_geo', [sorted(O.object.visual_geometry_to_objects()), sorted([o.name, o.type, o.data.name if o.data else None, len(o.data.polygons) if o.type == 'MESH' else 0, o.select_get()] for o in D.objects), C.object.name])
wipe(); a = mesh('A'); im = D.images.new('pic', 4, 2); attempt('img_empty', lambda: [sorted(O.object.empty_image_add(filepath='')), C.object.type])
o = D.objects.new('img', None); C.collection.objects.link(o); o.empty_display_type = 'IMAGE'; o.data = im; fact('img_data', [o.type, o.data.name if o.data else None, o.empty_display_size])
