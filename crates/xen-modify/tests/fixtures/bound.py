"""Makes bound.json: what Blender's MESH_DEFORM and LAPLACIANDEFORM do. Run: blender -b --factory-startup --python bound.py"""
import bpy, json, os, math
from mathutils import Matrix
O, C = bpy.ops, bpy.context; bpy.ops.wm.read_factory_settings(use_empty=True); r5 = lambda v: [round(x, 5) for x in v]
def points(o): return [r5(v.co) for v in o.evaluated_get(C.evaluated_depsgraph_get()).data.vertices]
def faces(o): return [list(p.vertices) for p in o.data.polygons]
O.mesh.primitive_uv_sphere_add(segments=12, ring_count=8, radius=.7, location=(.1, 0, 0)); s = C.object; O.mesh.primitive_cube_add(size=2); c = C.object; C.view_layer.objects.active = s; m = s.modifiers.new('m', 'MESH_DEFORM'); m.object = c; md = dict(sphere=points(s), cage=points(c), cagef=faces(c)); v = c.data.vertices
for p in (4, 5): m.precision = p; O.object.meshdeform_bind(modifier='m'); v[7].co = (1.6, 1.5, 1.4); v[0].co.z = -1.5; md[str(p)] = points(s); v[7].co = (1, 1, 1); v[0].co.z = -1; C.view_layer.update(); O.object.meshdeform_bind(modifier='m')
O.mesh.primitive_grid_add(x_subdivisions=8, y_subdivisions=4, size=2); g = C.object
for v in g.data.vertices: v.co.z = .2 * math.sin(3 * v.co.x)
a = [v.index for v in g.data.vertices if abs(v.co.x) > .99]; lap = dict(co=[r5(v.co) for v in g.data.vertices], f=faces(g), a=a, moved={}); g.vertex_groups.new(name='A').add(a, 1, 'REPLACE'); m = g.modifiers.new('m', 'LAPLACIANDEFORM'); m.vertex_group = 'A'; O.object.laplaciandeform_bind(modifier='m'); q = Matrix.Rotation(.9, 4, 'X') @ Matrix.Translation((.3, 0, .4))
for v in g.data.vertices:
    if v.co.x > .99: v.co = q @ v.co; lap['moved'][v.index] = r5(v.co)
for i in (1, 2, 5): m.iterations = i; lap[f'it{i}'] = points(g)
json.dump(dict(meshdeform=md, lap=lap), open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'bound.json'), 'w'), separators=(',', ':'))
