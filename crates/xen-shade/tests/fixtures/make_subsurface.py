# Subsurface settings: a deep slab seen at an angle with sunlight straight from above, whose half x > 0 lies in the shadow of a sheet that the
# camera does not see. How light fades across that edge depends on every setting of the lobe, and the values far from it on its weight.
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import *
import math
W, H, TILT, HALF = 16, 64, 0.8, 1.2
SSS = {'Color': [0.8, 0.5, 0.25], 'Radius': [1.0, 0.5, 0.25], 'Scale': 0.4}
PR = {'Base Color': [0.8, 0.5, 0.25], 'Subsurface Weight': 1.0, 'Subsurface Radius': [1.0, 0.5, 0.25], 'Subsurface Scale': 0.4, 'Roughness': 0.5}
cases = []
def case(node, props, inputs): cases.append(dict(node='ShaderNode' + node, props=props, inputs=inputs))
case('SubsurfaceScattering', dict(falloff='BURLEY'), SSS); case('SubsurfaceScattering', dict(falloff='BURLEY'), {**SSS, 'Radius': [1.0, 0.0, 0.25]})
for a in (0.0, 0.6): case('SubsurfaceScattering', dict(falloff='RANDOM_WALK'), {**SSS, 'Roughness': 0.3, 'IOR': 1.4, 'Anisotropy': a})
case('SubsurfaceScattering', dict(falloff='RANDOM_WALK'), {**SSS, 'Roughness': 1.0, 'IOR': 2.5}); case('SubsurfaceScattering', dict(falloff='RANDOM_WALK'), {**SSS, 'Radius': [0.0, 1.0, 0.5], 'Roughness': 0.3})
for i in (1.2, 2.0): case('SubsurfaceScattering', dict(falloff='RANDOM_WALK_SKIN'), {**SSS, 'IOR': i, 'Anisotropy': 0.4})
P = lambda m, **k: case('BsdfPrincipled', dict(distribution='MULTI_GGX', subsurface_method=m), {**PR, **{n.replace('_', ' '): v for n, v in k.items()}})
P('BURLEY'); P('RANDOM_WALK'); P('RANDOM_WALK', Subsurface_Weight=0.6, IOR=2.0, Subsurface_Anisotropy=0.5, Roughness=0.8); P('RANDOM_WALK', Subsurface_IOR=3.0); P('RANDOM_WALK_SKIN', Subsurface_IOR=1.4, IOR=1.8); P('RANDOM_WALK_SKIN', Subsurface_IOR=2.5, Subsurface_Anisotropy=0.7, Metallic=0.3)
P('RANDOM_WALK', Coat_Weight=1.0, Coat_Roughness=0.4, Coat_Tint=[0.9, 0.7, 0.5], Base_Color=[1.5, 0.5, 0.25])
res = []
for c in cases:
    s = reset(); s.world = bpy.data.worlds.new("w"); s.render.resolution_x = W; s.render.resolution_y = H; s.cycles.samples = 512; s.cycles.max_bounces = 4; s.cycles.diffuse_bounces = 4; s.view_layers[0].use_pass_diffuse_color = True
    if s.world.node_tree: s.world.node_tree.nodes.clear()
    s.camera.data.ortho_scale = 2 * HALF * H / W; s.camera.rotation_euler = (0, TILT, 0); s.camera.location = (30 * math.sin(TILT), 0, 30 * math.cos(TILT)); s.camera.data.clip_end = 1000
    bpy.ops.mesh.primitive_cube_add(size=200, location=(0, 0, -100)); o = bpy.context.object; m = bpy.data.materials.new("m"); o.data.materials.append(m); g = Graph(m.node_tree, {}); n = g.node(c['node'])
    for k, v in c['props'].items(): setattr(n, k, v)
    g.set(n, c['inputs']); g.t.links.new(n.outputs[0], g.node('ShaderNodeOutputMaterial').inputs['Surface'])
    bpy.ops.mesh.primitive_plane_add(size=100, location=(50, 0, 2)); o = bpy.context.object; o.visible_camera = False; m = bpy.data.materials.new("black"); o.data.materials.append(m); g = Graph(m.node_tree, {}); g.t.links.new(g.node('ShaderNodeEmission').outputs[0], g.node('ShaderNodeOutputMaterial').inputs['Surface']); m.node_tree.nodes['Emission'].inputs['Strength'].default_value = 0
    l = bpy.data.objects.new("l", bpy.data.lights.new("l", 'SUN')); l.data.angle = 0; l.data.energy = math.pi; s.collection.objects.link(l)
    out = render(s); res.append(np.stack([channel(out, k, 'RGB').reshape(H, W, 3).mean(0) for k in ('Combined', 'Diffuse Color')], 0))
save('subsurface', dict(points=W, params=[], half=HALF, tilt=TILT, cases=cases), [np.stack(res, 0)])
