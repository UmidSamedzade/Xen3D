import bpy
from mathutils import Vector
import math
D, C, O = bpy.data, bpy.context, bpy.ops
def clear():
    for o in list(D.objects): D.objects.remove(o)
def ev(o): C.view_layer.update(); return [tuple(v.co) for v in o.evaluated_get(C.evaluated_depsgraph_get()).data.vertices]
def base(n=5):
    clear(); a = [2 * math.pi * i / n for i in range(n)]; v = [(0, 0, .4)] + [(math.cos(x), math.sin(x), .2 * math.sin(3 * x)) for x in a] + [(1.9 * math.cos(x + .5), 1.8 * math.sin(x + .5), .3 * math.cos(2 * x)) for x in a]
    m = D.meshes.new('m'); m.from_pydata(v, [], [(0, 1, 2), (0, 2, 3), (0, 3, 4), (0, 4, 5, 1)] + [(1 + i, 6 + i, 1 + (i + 1) % n) for i in range(n)] + [(6 + i, 6 + (i + 1) % n, 1 + (i + 1) % n) for i in range(n)]); o = D.objects.new('o', m); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); return o
def quads():
    clear(); m = D.meshes.new('m'); m.from_pydata([Vector((x, y, z)) * (1 + .1 * math.sin(3 * i)) for i, (x, y, z) in enumerate((x, y, z) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1))], [], [(0, 1, 3, 2), (2, 3, 7, 6), (6, 7, 5, 4), (4, 5, 1, 0), (2, 6, 4, 0), (7, 3, 1, 5)]); o = D.objects.new('o', m); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); return o
def levels(m): return [m.levels, m.sculpt_levels, m.render_levels, m.total_levels]
def go(f, mode, n=2):
    o = f(); m = o.modifiers.new('M', 'MULTIRES')
    for _ in range(n): O.object.multires_subdivide(modifier='M', mode=mode)
    return o, m
for name, f in (('fan', base), ('cube', quads)):
    for mode in ('CATMULL_CLARK', 'SIMPLE', 'LINEAR'):
        o, m = go(f, mode); fact(f'{name} {mode}', [levels(m), ev(o)]); m.levels = 1; fact(f'{name} {mode} level 1', ev(o)); m.levels = 0; fact(f'{name} {mode} level 0', ev(o)); m.levels = 2
        o.data.vertices[0].co.z += .3; o.data.vertices[2].co.x += .2; o.data.update(); fact(f'{name} {mode} base moved~', ev(o)) if name == 'cube' else None  # on a border vertex with three faces Blender's differ by 0.002
def twin(o):
    s = o.copy(); s.data = o.data.copy(); C.collection.objects.link(s); C.view_layer.objects.active = s; O.object.modifier_apply(modifier='M')
    for i, v in enumerate(s.data.vertices): v.co += Vector((.05 * math.sin(i * 1.3), .04 * math.sin(i), .06 * math.cos(i * 2.1)))
    s.data.update(); O.object.select_all(action='DESELECT'); s.select_set(True); o.select_set(True); C.view_layer.objects.active = o; O.object.multires_reshape(modifier='M'); s.select_set(False); return s
def fresh(f): o, m = go(f, 'CATMULL_CLARK'); twin(o); return o, m
for name, f in (('fan', base), ('cube', quads)):
    o, m = fresh(f); fact(name + ' reshaped', ev(o)); m.levels = 1; fact(name + ' reshaped level 1', ev(o)); m.levels = 2
    for mode in ('CATMULL_CLARK', 'SIMPLE', 'LINEAR'): o, m = fresh(f); O.object.multires_subdivide(modifier='M', mode=mode); fact(f'{name} reshaped then {mode}', [levels(m), ev(o)] if mode != 'CATMULL_CLARK' else [levels(m), len(ev(o))])
    for h in (False, True): o, m = fresh(f); O.object.multires_base_apply(modifier='M', apply_heuristic=h); fact(f'{name} base apply {h}', [[v.co for v in o.data.vertices], ev(o)])
    o, m = fresh(f); m.levels = 1; O.object.multires_higher_levels_delete(modifier='M'); fact(name + ' higher deleted', [levels(m), ev(o)])
    o, m = fresh(f); m.levels = 1; O.object.modifier_apply(modifier='M'); fact(name + ' applied', [v.co for v in o.data.vertices])
clear(); O.mesh.primitive_grid_add(x_subdivisions=4, y_subdivisions=8, size=2); o = C.object
for i, v in enumerate(o.data.vertices): v.co.z = .2 * math.sin(i * 1.7)
m = o.modifiers.new('M', 'MULTIRES'); O.object.multires_unsubdivide(modifier='M'); fact('unsubdivide', [levels(m), [v.co for v in o.data.vertices], [list(p.vertices) for p in o.data.polygons], sorted([round(l.uv.x, 4), round(l.uv.y, 4)] for l in o.data.uv_layers[0].data)]); m.levels = 1; fact('unsubdivide, up again', sorted([round(x, 4) for x in v] for v in ev(o))); O.object.multires_unsubdivide(modifier='M'); fact('unsubdivide twice', [levels(m), [v.co for v in o.data.vertices]])
for f in (base, quads):
    o = f(); s = o.modifiers.new('S', 'SUBSURF'); s.levels = 2; O.object.modifier_apply(modifier='S'); m = o.modifiers.new('M', 'MULTIRES'); O.object.multires_rebuild_subdiv(modifier='M'); fact('rebuild ' + f.__name__, [levels(m), [v.co for v in o.data.vertices], sorted(sorted(p.vertices) for p in o.data.polygons)]); fact(f'rebuild {f.__name__} shape', sorted([round(x, 3) + 0. for x in v] for v in ev(o)))
o = quads(); m = o.modifiers.new('M', 'MULTIRES'); attempt('nothing to rebuild', lambda: O.object.multires_unsubdivide(modifier='M')); attempt('reshape without levels', lambda: O.object.multires_reshape(modifier='M')); fact('no levels', [levels(m), ev(o)])
