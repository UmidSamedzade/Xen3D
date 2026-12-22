import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
def wipe(): O.object.select_all(action='SELECT'); O.object.delete(); [D.meshes.remove(m) for m in list(D.meshes)]
def geo(o, ev=True):
    e = o.evaluated_get(C.evaluated_depsgraph_get()) if ev else o; m = e.data; v = [x.co for x in m.vertices]
    return [len(m.vertices), len(m.edges), len(m.polygons), round(sum(p.area for p in m.polygons), 4)] + ([[round(min(c[i] for c in v), 4) for i in range(3)], [round(max(c[i] for c in v), 4) for i in range(3)]] if v else [])
wipe(); fact('wiped', [len(D.objects), C.object])
for n, f, k in (('cube', O.mesh.primitive_cube_add, dict(size=1)), ('plane', O.mesh.primitive_plane_add, dict(size=3)), ('grid', O.mesh.primitive_grid_add, dict(x_subdivisions=4, y_subdivisions=3)), ('uv', O.mesh.primitive_uv_sphere_add, dict(segments=12, ring_count=7)), ('ico', O.mesh.primitive_ico_sphere_add, dict(subdivisions=3)), ('cyl', O.mesh.primitive_cylinder_add, dict(vertices=9, radius=.5, depth=3)), ('cone', O.mesh.primitive_cone_add, dict(vertices=8, radius1=2, radius2=.5)), ('torus', O.mesh.primitive_torus_add, dict(major_segments=10, minor_segments=6)), ('circle', O.mesh.primitive_circle_add, dict(vertices=5, fill_type='NGON'))):
    r = f(location=(1, 2, 3), rotation=(0, 0, .3), **k); o = C.object; fact('prim ' + n, [sorted(r), o.name, o.data.name, o.location, o.rotation_euler, geo(o, False), [p.use_smooth for p in o.data.polygons][0], [u.name for u in o.data.uv_layers]])
wipe(); O.mesh.primitive_cube_add(size=2); o = C.object
for kind, k in (('BEVEL', dict(width=.2, segments=3)), ('SUBSURF', dict(levels=2)), ('MIRROR', dict()), ('ARRAY', dict(count=3)), ('SOLIDIFY', dict(thickness=.1)), ('TRIANGULATE', {}), ('SCREW', dict(steps=6)), ('WIREFRAME', dict(thickness=.05)), ('WEIGHTED_NORMAL', {}), ('EDGE_SPLIT', {}), ('DISPLACE', dict(strength=.2)), ('CAST', dict(factor=.5)), ('SIMPLE_DEFORM', dict(deform_method='TWIST', angle=1)), ('SMOOTH', dict(iterations=2)), ('BUILD', None), ('WELD', dict(merge_threshold=.1)), ('DECIMATE', dict(ratio=.5))):
    if k is None: continue
    m = o.modifiers.new(kind, kind); [setattr(m, a, b) for a, b in k.items()]; fact('mod ' + kind, [m.name, m.type, m.show_viewport, geo(o)]); o.modifiers.remove(m)
b = D.objects.new('Cut', D.meshes['Cube'].copy()); C.collection.objects.link(b); b.location = (1, 1, 1); m = o.modifiers.new('B', 'BOOLEAN'); m.object = b; m.operation = 'DIFFERENCE'; C.view_layer.update(); fact('bool', geo(o)); C.view_layer.objects.active = o; fact('apply', [sorted(O.object.modifier_apply(modifier='B')), len(o.modifiers), geo(o, False)])
b.select_set(True); o.select_set(True); fact('join', [sorted(O.object.join()), geo(o, False), len(D.objects), C.object.name])
o.scale = (2, 1, 1); o.location = (5, 0, 0); O.object.transform_apply(location=False, rotation=False, scale=True); fact('tapply', [o.scale, o.location, o.dimensions])
O.object.duplicate(); fact('dup', [C.object.name, C.object.data.name, [x.name for x in C.selected_objects]]); O.object.shade_smooth(); fact('smooth', all(p.use_smooth for p in C.object.data.polygons))
O.object.mode_set(mode='EDIT'); O.mesh.select_all(action='SELECT'); O.mesh.quads_convert_to_tris(); O.object.mode_set(mode='OBJECT'); fact('tris', len(C.object.data.polygons))
O.object.empty_add(type='ARROWS', location=(0, 0, 1)); fact('empty', [C.object.name, C.object.empty_display_type]); O.object.light_add(type='SUN'); fact('sun', [C.object.name, C.object.data.type]); O.object.camera_add(); fact('camadd', C.object.name)
O.object.text_add(); fact('text', [C.object.type, C.object.name, C.object.data.body])
attempt('poll', lambda: O.object.modifier_apply(modifier='nope')); attempt('noop', lambda: O.object.no_such_op()); fact('polls', [O.object.mode_set.poll(), O.mesh.select_all.poll()])
