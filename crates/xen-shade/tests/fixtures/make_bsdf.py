# Scattering of every shader node: planes seen straight from above, lit by exact directional lights, so that a pixel is f * cos of the
# node's lobes for its own random normal, tangent and settings. Also the colour (albedo) passes.
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import *
from mathutils import Vector
P = params(11, dict(N=[(-0.6, 0.6), (-0.6, 0.6), (0.7, 1)], M=[(-0.4, 0.4), (-0.4, 0.4), (0.8, 1)], T=[(-1, 1)] * 3, A=[(0, 1)] * 3, B=[(0, 1)] * 3, C=[(0, 1)] * 3, R=[(0.12, 1)] * 3, S=[(0, 1)] * 3, I=[(1.05, 2.4), (0.4, 0.95), (1.2, 1.7)], F=[(150, 900), (1.1, 1.9), (0, 1)], E=[(0.1, 4)] * 3))
for k in 'NMT': P[k] /= np.linalg.norm(P[k], axis=1, keepdims=True)
cases = []
def case(node, props=None, inputs=None, **extra): cases.append(dict(node='ShaderNode' + node, props=props or {}, inputs=inputs or {}, **extra))
N = {'Normal': 'N'}; NT = {'Normal': 'N', 'Tangent': 'T'}
case('BsdfDiffuse', {}, {'Color': 'A', 'Roughness': 0.0, **N}); case('BsdfDiffuse', {}, {'Color': 'A', 'Roughness': 'R.x', **N}); case('BsdfDiffuse', {}, {'Color': 'A', 'Roughness': 'R.x', **N}, correction=False)
case('BsdfTranslucent', {}, {'Color': 'A', **N}); case('BsdfSheen', dict(distribution='MICROFIBER'), {'Color': 'A', 'Roughness': 'R.x', **N}); case('BsdfSheen', dict(distribution='ASHIKHMIN'), {'Color': 'A', 'Roughness': 'R.x', **N})
for c in ['DIFFUSE', 'GLOSSY']: case('BsdfToon', dict(component=c), {'Color': 'A', 'Size': 'R.x', 'Smooth': 'S.x', **N})
for d in ['BECKMANN', 'GGX', 'ASHIKHMIN_SHIRLEY', 'MULTI_GGX']:
    case('BsdfAnisotropic', dict(distribution=d), {'Color': 'A', 'Roughness': 'R.x', **N}); case('BsdfAnisotropic', dict(distribution=d), {'Color': 'A', 'Roughness': 'R.x', 'Anisotropy': 'S.x', 'Rotation': 'S.y', **NT})
case('BsdfAnisotropic', dict(distribution='GGX'), {'Color': 'A', 'Roughness': 'R.x', 'Anisotropy': -0.6, **NT}, correction=False)
for flip in (False, True):
    for i in ('I.x', 'I.y'):
        for d in ['BECKMANN', 'GGX']: case('BsdfRefraction', dict(distribution=d), {'Color': 'A', 'Roughness': 'R.x', 'IOR': i, **N}, flip=flip)
        for d in ['BECKMANN', 'GGX', 'MULTI_GGX']: case('BsdfGlass', dict(distribution=d), {'Color': 'A', 'Roughness': 'R.x', 'IOR': i, **N}, flip=flip)
    case('BsdfGlass', dict(distribution='MULTI_GGX'), {'Color': 'A', 'Roughness': 'R.x', 'IOR': 'I.x', 'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y', **N}, flip=flip)
for d in ['BECKMANN', 'GGX', 'MULTI_GGX']:
    case('BsdfMetallic', dict(distribution=d), {'Base Color': 'A', 'Edge Tint': 'B', 'Roughness': 'R.x', 'Anisotropy': 'S.x', 'Rotation': 'S.y', **NT}); case('BsdfMetallic', dict(distribution=d, fresnel_type='PHYSICAL_CONDUCTOR'), {'IOR': 'E', 'Extinction': 'E', 'Roughness': 'R.x', **N})
case('BsdfMetallic', dict(distribution='GGX'), {'Base Color': 'A', 'Edge Tint': 'B', 'Roughness': 'R.x', 'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y', **N}); case('BsdfMetallic', dict(distribution='GGX', fresnel_type='PHYSICAL_CONDUCTOR'), {'IOR': 'E', 'Extinction': 'E', 'Roughness': 'R.x', 'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y', **N})
base = {'Base Color': 'A', 'Roughness': 'R.x', **N}
def pr(inputs, props=None, **e): case('BsdfPrincipled', dict(distribution='MULTI_GGX', **(props or {})), {**base, **inputs}, **e)
pr({}); pr({}, correction=False); case('BsdfPrincipled', dict(distribution='GGX'), base); pr({'IOR': 'I.x', 'Specular IOR Level': 'S.x', 'Specular Tint': 'B'}); pr({'IOR': 'I.y'}); pr({'Diffuse Roughness': 'S.x'}); pr({'Metallic': 1.0, 'Specular Tint': 'B'}); pr({'Metallic': 'S.x', 'Anisotropic': 'S.y', 'Anisotropic Rotation': 'S.z', 'Tangent': 'T'})
for flip in (False, True): pr({'Transmission Weight': 1.0, 'IOR': 'I.x'}, flip=flip); pr({'Transmission Weight': 'S.x', 'IOR': 'I.y', 'Specular Tint': 'B'}, flip=flip); pr({'Transmission Weight': 1.0, 'IOR': 'I.x', 'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y'}, flip=flip)
pr({'Coat Weight': 'S.x', 'Coat Roughness': 'R.y', 'Coat IOR': 'I.x', 'Coat Tint': 'B', 'Coat Normal': 'M'}); pr({'Sheen Weight': 'S.x', 'Sheen Roughness': 'R.y', 'Sheen Tint': 'B'}); pr({'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y'}); pr({'Metallic': 1.0, 'Specular Tint': 'B', 'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y'})
pr({'Alpha': 'S.x', 'Emission Color': 'B', 'Emission Strength': 'S.y'}); pr({'Emission Color': 'B', 'Emission Strength': 0.5, 'Coat Weight': 1.0, 'Coat Tint': 'C', 'Sheen Weight': 0.5})
for i in ('I.x', 'I.z'): pr({'Thin Wall': True, 'Transmission Weight': 1.0, 'IOR': i, 'Specular Tint': 'B'})
pr({'Thin Wall': True, 'Subsurface Weight': 'S.x', 'Subsurface Anisotropy': 'S.y', 'Diffuse Roughness': 'S.z'}); pr({'Thin Wall': True, 'Transmission Weight': 1.0, 'Thin Film Thickness': 'F.x', 'Thin Film IOR': 'F.y'})
pr({'Metallic': 'S.x', 'Transmission Weight': 'S.y', 'Coat Weight': 'S.z', 'Coat Normal': 'M', 'Sheen Weight': 'C.x', 'Coat Tint': 'B', 'Specular Tint': 'C', 'Diffuse Roughness': 'C.y', 'Alpha': 'B.x', 'IOR': 'I.x', 'Coat Roughness': 'R.y', 'Sheen Roughness': 'R.z', 'Emission Color': 'C', 'Emission Strength': 1.0})
for c in ['Reflection', 'Transmission']: case('BsdfHair', dict(component=c), {'Color': 'A', 'Offset': 0.1, 'RoughnessU': 'R.x', 'RoughnessV': 'R.y', 'Tangent': 'T'})
case('BsdfHairPrincipled', dict(model='CHIANG', parametrization='COLOR'), {'Color': 'A', 'Roughness': 'R.x', 'Radial Roughness': 'R.y', 'Coat': 'S.x', 'IOR': 1.55, 'Offset': 0.035, 'Random': 0.5}); case('BsdfHairPrincipled', dict(model='CHIANG', parametrization='MELANIN'), {'Melanin': 'S.x', 'Melanin Redness': 'S.y', 'Tint': 'A', 'Roughness': 'R.x', 'Radial Roughness': 'R.y', 'Random Color': 0.5, 'Random Roughness': 0.4, 'Random': 0.8})
case('BsdfHairPrincipled', dict(model='CHIANG', parametrization='ABSORPTION'), {'Absorption Coefficient': 'E', 'Roughness': 'R.x', 'Radial Roughness': 'R.y'})

suns = [Vector((0.35, 0.25, 0.9)).normalized(), Vector((-0.7, 0.4, 0.45)).normalized(), Vector((0.1, -0.2, -0.95)).normalized(), Vector((0.5, 0.6, -0.5)).normalized()]
arrays = [P[k] for k in P]; res = []; dirs = []; K = len(cases)
for si, w in enumerate(suns):
    s = reset(); s.render.resolution_x = 8 * K; s.camera.data.ortho_scale = 8 * K; vl = s.view_layers[0]; vl.use_pass_diffuse_color = vl.use_pass_glossy_color = vl.use_pass_transmission_color = True; s.world = bpy.data.worlds.new("w"); s.cycles.max_bounces = 0
    if s.world.node_tree: s.world.node_tree.nodes.clear()
    im = {k: image(k, v) for k, v in P.items()}
    for ci, c in enumerate(cases):
        o = plane(f"p{ci}"); o.location.x = 8 * ci - 4 * K + 4; m = bpy.data.materials.new(f"m{ci}"); m.cycles.use_bump_map_correction = c.get('correction', True); m.cycles.emission_sampling = 'NONE'; o.data.materials.append(m)
        if c.get('flip'): o.data.flip_normals()
        g = Graph(m.node_tree, im); n = g.node(c['node'])
        for k, v in c['props'].items(): setattr(n, k, v)
        g.set(n, c['inputs']); g.t.links.new(n.outputs[0], g.node('ShaderNodeOutputMaterial').inputs['Surface'])
    l = bpy.data.objects.new("l", bpy.data.lights.new("l", 'SUN')); l.data.angle = 0; l.data.energy = 1; l.data.use_shadow = False; l.rotation_mode = 'QUATERNION'; l.rotation_quaternion = w.to_track_quat('Z', 'Y'); s.collection.objects.link(l)
    out = render(s); dirs.append([float(x) for x in l.rotation_quaternion @ Vector((0, 0, 1))]); res.append(np.stack([channel(out, k, 'RGB') if k == 'Combined' else channel(out, k, [x for x in 'RGB']) for k in ('Combined', 'Diffuse Color', 'Glossy Color', 'Transmission Color')], 0))
R = np.stack(res, 0).reshape(4, 4, 8, K, 8, 3).transpose(3, 0, 1, 2, 4, 5)  # case, sun, pass, row, column
save('bsdf', dict(points=PTS, params=list(P), suns=dirs, cases=cases), arrays + [R])
