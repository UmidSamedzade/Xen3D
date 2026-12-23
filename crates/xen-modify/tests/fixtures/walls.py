"""Makes walls.json: Solidify's complex mode in Blender. Run: blender -b --factory-startup --python walls.py"""
import bpy, json, os
C = bpy.context; D = bpy.data
quad = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)]; cube = [(x, y, z) for x in (0, 1) for y in (0, 1) for z in (0, 1)]; sides = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
heights = [0, .3, -.2, .5, .1, -.4, .2, .6, -.1, .35, .15, -.3, .05, .4, -.25, .2]
SHAPES = {'quad': (quad, [(0, 1, 2, 3)]), 'bend': (quad + [(1, 0, 1), (1, 1, 1)], [(0, 1, 2, 3), (1, 4, 5, 2)]), 'tee': (quad + [(1.5, 0, 1), (1.5, 1, 1), (2, 0, -.5), (2, 1, -.5)], [(0, 1, 2, 3), (1, 4, 5, 2), (1, 6, 7, 2)]), 'cube': (cube, sides), 'box': (cube, sides[:-1]), 'wall': (cube, sides + [(0, 1, 7, 6)]), 'grid': ([(i, j, heights[(i * 7 + j * 3) % 16]) for j in range(3) for i in range(3)], [(j * 3 + i, j * 3 + i + 1, j * 3 + i + 4, j * 3 + i + 3) for j in range(2) for i in range(2)])}
out = []
for n, (v, f) in SHAPES.items():
    for k in [dict(nonmanifold_thickness_mode=t) for t in ('FIXED', 'EVEN', 'CONSTRAINTS')] + [dict(offset=0.), dict(offset=1.), dict(use_rim=False), dict(use_rim_only=True), dict(use_flip_normals=True)]:
        for o in list(D.objects): D.objects.remove(o)
        m = D.meshes.new('m'); m.from_pydata(v, [], f); o = D.objects.new('o', m); C.collection.objects.link(o); s = o.modifiers.new('S', 'SOLIDIFY'); s.solidify_mode = 'NON_MANIFOLD'; s.thickness = .1
        for a, b in k.items(): setattr(s, a, b)
        e = o.evaluated_get(C.evaluated_depsgraph_get()).data; out.append(dict(n=n, k=k, v=v, f=f, ov=[[round(x, 5) for x in p.co] for p in e.vertices], of=[list(p.vertices) for p in e.polygons], oe=len(e.edges)))
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'walls.json'), 'w'), separators=(',', ':'))
