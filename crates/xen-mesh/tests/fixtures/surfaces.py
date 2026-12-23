"""Makes surfaces.json: Blender's NURBS surfaces as meshes. Run: blender -b --factory-startup --python surfaces.py"""
import bpy, json, os
O = bpy.ops; C = bpy.context; D = bpy.data; out = []; KEYS = [a + b for a in ('point_count_', 'order_', 'resolution_', 'use_cyclic_', 'use_endpoint_', 'use_bezier_') for b in 'uv']
CASES = [(n, {}) for n in ('curve', 'circle', 'surface', 'cylinder', 'sphere', 'torus')] + [('surface', k) for k in (dict(use_endpoint_u=True, use_endpoint_v=True), dict(use_endpoint_u=True), dict(use_cyclic_u=True), dict(use_cyclic_v=True), dict(order_u=3, order_v=2), dict(resolution_u=2, resolution_v=3))]
for n, k in CASES:
    for o in list(D.objects): D.objects.remove(o)
    getattr(O.surface, f'primitive_nurbs_surface_{n}_add')(); o = C.object; s = o.data.splines[0]
    for a, b in k.items(): setattr(s, a, b)
    C.view_layer.update(); m = o.evaluated_get(C.evaluated_depsgraph_get()).to_mesh(); r = lambda v: [round(x, 5) for x in v]
    out.append(dict(name=f'{n} {k}', p=[r(p.co) for p in s.points], v=[r(v.co) for v in m.vertices], ne=len(m.edges), f=[list(p.vertices) for p in m.polygons], uv=[r(l.uv) for l in m.uv_layers[0].data] if m.polygons else [], **{a: getattr(s, a) for a in KEYS}))
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'surfaces.json'), 'w'), separators=(',', ':'))
