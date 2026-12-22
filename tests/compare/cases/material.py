"""Lit spheres: Principled in all its parts, the single BSDF nodes, glass, metal, transparent shadows, volume-free."""
import bpy, math
import numpy as np
import kit as K


def grid(mats, cols=4, spp=None, ground=True, tol=.02, bounces=None):
    names = list(mats); rows = -(-len(names) // cols)
    for i, n in enumerate(names):
        x, z = (i % cols - (cols - 1) / 2) * 1.1, ((rows - 1) / 2 - i // cols) * 1.1; o = K.uv_sphere(n, .48, 64, 32, (x, 0, z)); m = mats[n]() if callable(mats[n]) else mats[n]; m.name = n; K.paint(o, m)
    if ground: K.paint(K.box('back', (20, .1, 20), (0, 1.5, 0)), K.mat('wall', Base_Color=(.4, .4, .42), Roughness=.8))
    K.world((.25, .28, .32), 1); K.light('AREA', (-3, -4, 4), 300, size=1.5); K.light('AREA', (4, -3, 0), 60, size=1., color=(1, .8, .6)); c = K.cam((0, -10, 0), (0, 0, 0), 50); c.data.type = 'ORTHO'; c.data.ortho_scale = max(cols, rows) * 1.1; K.render('spheres', size=(cols * 64, rows * 64), spp=spp, tiles=[cols, rows, names], tol=tol, bounces=bounces)
def bsdf(kind, inputs=None, **kw):
    def f():
        m = bpy.data.materials.new(kind); m.use_nodes = True; t = m.node_tree; t.nodes.clear(); o = t.nodes.new('ShaderNodeOutputMaterial'); n = t.nodes.new('ShaderNode' + kind)
        for k, v in (inputs or {}).items(): n.inputs[k].default_value = v
        for k, v in kw.items(): setattr(n, k, v)
        t.links.new(n.outputs[0], o.inputs[0]); return m
    return f
P = K.mat

@K.case
def plastic_metal(): grid({**{f'plastic r{r}': (lambda r=r: P(Base_Color=(.6, .15, .1), Roughness=r)) for r in (0., .1, .4, 1.)}, **{f'metal r{r}': (lambda r=r: P(Base_Color=(.9, .65, .3), Metallic=1., Roughness=r)) for r in (.02, .15, .4, 1.)}, 'half metal': lambda: P(Base_Color=(.5, .5, .5), Metallic=.5, Roughness=.3), 'tint': lambda: P(Base_Color=(.8, .5, .3), Metallic=1., Roughness=.3, Specular_Tint=(.3, .6, 1.)), 'ior': lambda: P(Base_Color=(.1, .1, .1), IOR=2.2, Roughness=.2), 'spec level': lambda: P(Base_Color=(.2, .2, .2), Specular_IOR_Level=1., Roughness=.3)})
@K.case
def principled_layers(): grid({'coat': lambda: P(Base_Color=(.5, .05, .05), Roughness=.6, Coat_Weight=1., Coat_Roughness=.05), 'coat tint': lambda: P(Base_Color=(.7, .7, .7), Coat_Weight=1., Coat_Tint=(.9, .4, .2), Coat_IOR=1.8), 'sheen': lambda: P(Base_Color=(.05, .05, .1), Sheen_Weight=1., Sheen_Roughness=.4, Roughness=1.), 'aniso': lambda: P(Base_Color=(.8, .8, .8), Metallic=1., Roughness=.3, Anisotropic=.8), 'aniso rot': lambda: P(Base_Color=(.8, .8, .8), Metallic=1., Roughness=.3, Anisotropic=.8, Anisotropic_Rotation=.25), 'sss': lambda: P(Base_Color=(.8, .4, .3), Subsurface_Weight=1., Subsurface_Scale=.1), 'emission': lambda: P(Base_Color=(0., 0., 0.), Emission_Color=(.2, .5, 1.), Emission_Strength=1.5), 'film': lambda: P(Base_Color=(.1, .1, .1), Metallic=1., Roughness=.1, Thin_Film_Thickness=400.), 'diffuse rough': lambda: P(Base_Color=(.6, .6, .6), Diffuse_Roughness=1., Roughness=1.), 'alpha': lambda: P(Base_Color=(.2, .7, .2), Alpha=.4)}, tol=.03)
@K.case
def glass(): grid({'clear': lambda: P(Base_Color=(1., 1., 1.), Transmission_Weight=1., Roughness=0., IOR=1.45), 'frosted': lambda: P(Base_Color=(1., 1., 1.), Transmission_Weight=1., Roughness=.3), 'coloured': lambda: P(Base_Color=(.3, .8, .5), Transmission_Weight=1., Roughness=.05), 'glass node': bsdf('BsdfGlass', {'IOR': 1.6, 'Roughness': .1}), 'refraction': bsdf('BsdfRefraction', {'IOR': 1.3, 'Roughness': .1}), 'diamond': lambda: P(Base_Color=(1., 1., 1.), Transmission_Weight=1., Roughness=0., IOR=2.4)}, 3, tol=.03)
@K.case
def single_nodes(): grid({'diffuse': bsdf('BsdfDiffuse', {0: (.7, .3, .2, 1)}), 'oren nayar': bsdf('BsdfDiffuse', {0: (.7, .3, .2, 1), 'Roughness': 1.}), 'glossy ggx': bsdf('BsdfAnisotropic', {0: (.8, .8, .7, 1), 'Roughness': .3}), 'glossy beckmann': bsdf('BsdfAnisotropic', {'Roughness': .3}, distribution='BECKMANN'), 'multi ggx': bsdf('BsdfAnisotropic', {'Roughness': .7}, distribution='MULTI_GGX'), 'aniso': bsdf('BsdfAnisotropic', {'Roughness': .3, 'Anisotropy': .7}), 'translucent': bsdf('BsdfTranslucent', {0: (.7, .7, .3, 1)}), 'transparent': bsdf('BsdfTransparent', {0: (.5, .7, 1., 1)}), 'sheen': bsdf('BsdfSheen', {'Roughness': .4}), 'metallic': bsdf('BsdfMetallic', {'Roughness': .3}), 'sss': bsdf('SubsurfaceScattering', {'Scale': .1}), 'emission': bsdf('Emission', {'Strength': .7})}, tol=.03)
@K.case
def mixed():
    def mix(add):
        def f():
            m = bsdf('BsdfDiffuse', {0: (.1, .3, .7, 1)})(); t = m.node_tree; o = next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL'); d = next(n for n in t.nodes if n.type == 'BSDF_DIFFUSE'); g = t.nodes.new('ShaderNodeBsdfAnisotropic'); g.inputs['Roughness'].default_value = .2; x = t.nodes.new('ShaderNodeAddShader' if add else 'ShaderNodeMixShader')
            if not add: t.links.new(t.nodes.new('ShaderNodeFresnel').outputs[0], x.inputs[0])
            t.links.new(d.outputs[0], x.inputs[-2]); t.links.new(g.outputs[0], x.inputs[-1]); t.links.new(x.outputs[0], o.inputs[0]); return m
        return f
    def textured():
        m = P(Base_Color=(.5, .5, .5)); t = m.node_tree; b = t.nodes['Principled BSDF']; n = t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 5; bu = t.nodes.new('ShaderNodeBump'); bu.inputs['Distance'].default_value = .1; t.links.new(n.outputs['Color'], b.inputs['Base Color']); t.links.new(n.outputs[0], b.inputs['Roughness']); t.links.new(n.outputs[0], bu.inputs['Height']); t.links.new(bu.outputs[0], b.inputs['Normal']); return m
    grid({'fresnel mix': mix(False), 'add': mix(True), 'textured': textured}, 3)
@K.case
def transparent_shadow():
    f = K.box('floor', (8, 8, .2), (0, 0, -.1)); K.paint(f, K.mat('grey', Base_Color=(.6, .6, .6), Roughness=1.)); s = K.box('sheet', (2, 2, .02), (0, 0, 1.2)); m = K.mat('leaf', Base_Color=(.2, .6, .2)); t = m.node_tree; c = t.nodes.new('ShaderNodeTexChecker'); c.inputs['Scale'].default_value = 6; q = t.nodes.new('ShaderNodeTexCoord'); t.links.new(q.outputs['Object'], c.inputs[0]); t.links.new(c.outputs[1], t.nodes['Principled BSDF'].inputs['Alpha']); K.paint(s, m); g = K.uv_sphere('tint', .4, 48, 24, (1.6, -.6, .8)); K.paint(g, bsdf('BsdfTransparent', {0: (.9, .3, .2, 1)})()); K.cam((0, -6, 3.5), (0, 0, .3)); K.world((.1, .1, .1), 1); K.light('SUN', (1, -1, 3), 3, angle=.02); K.render('shadow')
@K.case
def smooth_and_flat():
    """Coarse smooth shading: the shadow line and grazing angles show terminator faults."""
    for i, (s, z) in enumerate(((True, 0), (False, 0))): o = K.uv_sphere(f's{i}', .9, 16, 8, (2 * i - 1, 0, 0), smooth=s); K.paint(o, K.mat(f'm{i}', Base_Color=(.7, .7, .7), Roughness=.25, Metallic=float(i)))
    K.cam((0, -7, 1)); K.world((0, 0, 0), 0); K.light('SUN', (3, -.6, 1), 4, angle=.01); K.render('terminator')

K.main()
