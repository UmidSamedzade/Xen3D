# The Huang model of Principled Hair, whose value is itself a random estimate: as make_bsdf.py, averaged over many samples, one lobe at a time.
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import *
from mathutils import Vector
P = params(23, dict(R=[(0.2, 0.9)] * 3, E=[(0.05, 1.5)] * 3))
cases = [dict(node='ShaderNodeBsdfHairPrincipled', props=dict(model='HUANG', parametrization='ABSORPTION'), inputs={'Absorption Coefficient': a, 'Roughness': 'R.x', 'Offset': o, 'R lobe': l[0], 'TT lobe': l[1], 'TRT lobe': l[2]})
         for a, o, l in [((0.0, 0.0, 0.0), 0.0, (1.0, 0.0, 0.0)), ((0.0, 0.0, 0.0), 0.0, (0.0, 1.0, 0.0)), ((0.0, 0.0, 0.0), 0.0, (0.0, 0.0, 1.0)), ('E', 0.05, (1.0, 1.0, 1.0))]]
suns = [Vector((0.35, 0.25, 0.9)).normalized(), Vector((-0.7, 0.4, 0.45)).normalized(), Vector((0.1, -0.2, -0.95)).normalized(), Vector((0.5, 0.6, -0.5)).normalized()]
res = []; dirs = []; K = len(cases)
for w in suns:
    s = reset(); s.cycles.samples = 4096; s.render.resolution_x = 8 * K; s.camera.data.ortho_scale = 8 * K; s.world = bpy.data.worlds.new("w")
    if s.world.node_tree: s.world.node_tree.nodes.clear()
    im = {k: image(k, v) for k, v in P.items()}
    for ci, c in enumerate(cases):
        o = plane(f"p{ci}"); o.location.x = 8 * ci - 4 * K + 4; m = bpy.data.materials.new(f"m{ci}"); o.data.materials.append(m); g = Graph(m.node_tree, im); n = g.node(c['node'])
        for k, v in c['props'].items(): setattr(n, k, v)
        g.set(n, c['inputs']); g.t.links.new(n.outputs[0], g.node('ShaderNodeOutputMaterial').inputs['Surface'])
    l = bpy.data.objects.new("l", bpy.data.lights.new("l", 'SUN')); l.data.angle = 0; l.data.energy = 1; l.data.use_shadow = False; l.rotation_mode = 'QUATERNION'; l.rotation_quaternion = w.to_track_quat('Z', 'Y'); s.collection.objects.link(l)
    out = render(s); dirs.append([float(x) for x in l.rotation_quaternion @ Vector((0, 0, 1))]); res.append(channel(out, 'Combined', 'RGB'))
R = np.stack(res, 0).reshape(4, 8, K, 8, 3).transpose(2, 0, 1, 3, 4)  # case, sun, row, column
save('hair', dict(points=PTS, params=list(P), suns=dirs, cases=cases), [P[k] for k in P] + [R])
