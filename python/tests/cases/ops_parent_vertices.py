import bpy, math
bpy.ops.wm.read_factory_settings(use_empty=True)
def r(m): return [round(x, 5) for row in m for x in row]
def child(p, kind, at):
    bpy.ops.object.empty_add(location=at); o = bpy.context.object; o.rotation_euler = (0.2, 0.5, -0.3)
    bpy.ops.object.select_all(action='DESELECT'); o.select_set(True); p.select_set(True); bpy.context.view_layer.objects.active = p; bpy.context.view_layer.update()
    bpy.ops.object.parent_set(type=kind); bpy.context.view_layer.update(); return o
for kind in ('VERTEX', 'VERTEX_TRI'):
    bpy.ops.mesh.primitive_cube_add(size=2, location=(1, 2, 3), rotation=(0.3, 0.1, 0.7)); p = bpy.context.object; p.scale = (1, 2, 0.5)
    p.data.vertices[0].co.x -= 0.3; bpy.context.view_layer.update()
    o = child(p, kind, (2.2, 3.7, 3.9))
    fact(kind + '.type', o.parent_type); fact(kind + '.n', sorted(o.parent_vertices[:3 if kind != 'VERTEX' else 1])); fact(kind + '.world~', r(o.matrix_world))
    p.location.z += 1.5; p.rotation_euler.x += 0.8; bpy.context.view_layer.update(); fact(kind + '.moved~', r(o.matrix_world))
    for i in o.parent_vertices[:1]: p.data.vertices[i].co.z += 0.4
    p.data.update(); bpy.context.view_layer.update(); fact(kind + '.bent~', r(o.matrix_world))
# A surface keeps its second direction while its points are edited.
bpy.ops.surface.primitive_nurbs_surface_sphere_add(radius=1.0); s = bpy.context.object
def size(): s_ = s.data.splines[0]; return [s_.point_count_u, s_.point_count_v, s_.order_u, s_.order_v, s_.use_cyclic_u, s_.use_cyclic_v]
fact('surf.before', size())
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.curve.select_all(action='SELECT'); bpy.ops.transform.translate(value=(0, 0, 1)); bpy.ops.object.mode_set(mode='OBJECT')
fact('surf.after', size()); fact('surf.z', round(max(p.co[2] for p in s.data.splines[0].points), 5))
