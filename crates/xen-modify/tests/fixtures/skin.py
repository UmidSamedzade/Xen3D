"""Makes skin.json: Blender's SKIN modifier over small skeletons. Run: blender -b --factory-startup --python skin.py"""
import bpy, json, os
C = bpy.context; R = {}; r5 = lambda v: [round(x, 5) for x in v]
def skin(name, v, e, rad=None, smooth=0):
    me = bpy.data.meshes.new(name); me.from_pydata(v, e, []); o = bpy.data.objects.new(name, me); C.scene.collection.objects.link(o); C.view_layer.objects.active = o; m = o.modifiers.new('s', 'SKIN'); m.branch_smoothing = smooth; rad = [r if isinstance(r, tuple) else (r, r) for r in rad or [.25] * len(v)]
    for x, r in zip(me.skin_vertices[0].data, rad): x.radius = r
    k = o.evaluated_get(C.evaluated_depsgraph_get()).data; R[name] = dict(v=v, e=e, r=rad, smooth=smooth, out=[r5(x.co) for x in k.vertices], faces=[list(p.vertices) for p in k.polygons], same_faces=name in SAME)
SAME = ('line2', 'line3x', 'bend', 'bend2', 'single', 'two', 'loop')  # without branches the faces' order is known too
skin('line2', [(0, 0, 0), (0, 0, 1)], [(0, 1)]); skin('line3x', [(0, 0, 0), (1, 0, 0), (2, 0, 0)], [(0, 1), (1, 2)]); skin('bend', [(0, 0, 0), (0, 0, 1), (1, 0, 2)], [(0, 1), (1, 2)])
skin('bend2', [(0, 0, 0), (.2, .1, 1), (1, 0, 2), (1.5, 1, 2.2)], [(0, 1), (1, 2), (2, 3)], [.3, .2, (.1, .25), .15]); skin('single', [(0, 0, 0)], [])
for n, k in (('T', 0), ('T0', 1)): skin(n, [(0, 0, 0), (0, 0, 1), (0, 0, 2), (1, 0, 1)], [(0, 1), (1, 2), (1, 3)], smooth=k)
skin('X', [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)], [(0, 1), (0, 2), (0, 3), (0, 4)]); skin('two', [(0, 0, 0), (0, 0, 1), (3, 0, 0), (3, 1, 0)], [(0, 1), (2, 3)]); skin('loop', [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [(0, 1), (1, 2), (2, 3), (3, 0)]); skin('sym', [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1)], [(0, 1), (0, 2), (0, 3)])
skin('man', [(0, 0, 1), (0, 0, 1.6), (0, 0, 2), (.6, 0, 1.5), (-.6, 0, 1.5), (.3, 0, 0), (-.3, 0, 0), (0, 0, 2.4)], [(0, 1), (1, 2), (1, 3), (1, 4), (0, 5), (0, 6), (2, 7)], [.2, .25, .1, .08, .08, .1, .1, .2])
json.dump(R, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'skin.json'), 'w'), separators=(',', ':'))
