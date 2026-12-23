import bpy
O, C, D = bpy.ops, bpy.context, bpy.data
m = D.meshes.new('body'); m.from_pydata([(0, 0, 0), (0, 0, 1), (0, .1, 2), (1, 0, 1.5), (-1, 0, 1.4), (3, 0, 0), (3, 0, 1)], [(0, 1), (1, 2), (1, 3), (1, 4), (5, 6)], []); o = D.objects.new('o', m); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); o.location = (1, 0, 0)
s = o.modifiers.new('S', 'SKIN')
def data(): return [[x.radius, x.use_root, x.use_loose] for x in m.skin_vertices[0].data]
def edit(*k):
    O.object.mode_set(mode='EDIT'); O.mesh.select_mode(type='VERT'); O.mesh.select_all(action='DESELECT'); O.object.mode_set(mode='OBJECT'); [setattr(m.vertices[i], 'select', True) for i in k]; O.object.mode_set(mode='EDIT')
edit(2, 6); O.object.skin_root_mark(); O.object.mode_set(mode='OBJECT'); fact('roots', data()); m.skin_vertices[0].data[1].radius = (.2, .4)
edit(1); O.object.skin_radii_equalize(); O.object.skin_loose_mark_clear(action='MARK'); O.object.mode_set(mode='OBJECT'); fact('radii', data()); edit(1); O.object.skin_loose_mark_clear(action='CLEAR'); edit(0, 5); O.object.skin_root_mark(); O.object.mode_set(mode='OBJECT'); fact('roots again', data())
O.object.skin_armature_create(modifier='S'); a = C.object; fact('armature', [a.name, a.data.name, a.location, a.mode, [(b.name, b.parent and b.parent.name, b.use_connect, b.head_local, b.tail_local) for b in a.data.bones]]); fact('armature modifier', [[(x.name, x.type) for x in o.modifiers], [g.name for g in o.vertex_groups], [[(g.group, g.weight) for g in v.groups] for v in m.vertices]])
C.view_layer.objects.active = o; O.mesh.customdata_skin_clear(); fact('cleared', len(m.skin_vertices)); O.mesh.customdata_skin_add(); fact('added', [len(m.skin_vertices), data()])
# NURBS surfaces
for n in ('curve', 'circle', 'surface', 'cylinder', 'sphere', 'torus'):
    getattr(O.surface, f'primitive_nurbs_surface_{n}_add')(radius=1.5, location=(1, 2, 3), rotation=(0, 0, 1)); o = C.object; s = o.data.splines[0]; fact('surface ' + n, [o.name, o.type, o.data.name, o.location, o.rotation_euler, [p.co for p in s.points], [getattr(s, a) for a in ('type', 'point_count_u', 'point_count_v', 'order_u', 'order_v', 'resolution_u', 'resolution_v', 'use_cyclic_u', 'use_cyclic_v', 'use_endpoint_u', 'use_endpoint_v', 'use_bezier_u', 'use_bezier_v', 'use_smooth')]]); k = o.evaluated_get(C.evaluated_depsgraph_get()).to_mesh(); fact(f'surface {n} mesh', [[v.co for v in k.vertices], [list(p.vertices) for p in k.polygons]])
O.surface.primitive_nurbs_surface_surface_add(); o = C.object; o.data.resolution_u = 6; fact('resolution', [o.data.splines[0].resolution_u, o.data.splines[0].resolution_v, len(o.evaluated_get(C.evaluated_depsgraph_get()).to_mesh().vertices)]); O.object.mode_set(mode='EDIT'); O.surface.primitive_nurbs_surface_circle_add(location=(0, 1, 0)); O.object.mode_set(mode='OBJECT'); fact('added in edit mode', [len(o.data.splines), [p.co for p in o.data.splines[-1].points]])
O.object.select_all(action='DESELECT'); o.select_set(True); O.object.convert(target='MESH'); fact('converted', [C.object.type, len(C.object.data.vertices), len(C.object.data.polygons)])
