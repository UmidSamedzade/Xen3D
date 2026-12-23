"""Smoke, fog and fire: what the Volume socket of materials and worlds does."""
import bpy, math
import kit as K


def fog(name, node, **kw):
    """A material with nothing but a volume."""
    m = bpy.data.materials.new(name); m.use_nodes = True; t = m.node_tree; o = next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL')
    for n in list(t.nodes):
        if n != o: t.nodes.remove(n)
    v = t.nodes.new('ShaderNode' + node); t.links.new(v.outputs[0], o.inputs['Volume'])
    for k, x in kw.items():
        k = k.replace('_', ' ')
        if k in v.inputs: v.inputs[k].default_value = (*x, 1) if isinstance(x, tuple) and len(v.inputs[k].default_value) == 4 else x
        else: setattr(v, k.replace(' ', '_'), x)
    return m, v
def stage(w=(.05, .06, .08)): K.world(w); K.paint(K.box('floor', (12, 12, .1), (0, 0, -.05)), K.mat('floor', Base_Color=(.5, .5, .5), Roughness=.6))
def shot(name, bounces=4, volume=0, **kw): bpy.context.scene.cycles.volume_bounces = volume; K.render(name, (160, 120), bounces=bounces, **kw)

@K.case
def scatter_box():
    stage(); K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.box('b', (2, 2, 1.6), (0, 0, .81)), fog('f', 'VolumeScatter', Color=(.8, .7, .5), Density=1., Anisotropy=.3)[0]); K.light('POINT', (1.8, -1, 2.4), 200, shadow_soft_size=.1); shot('a')
@K.case
def lamp_inside():
    stage((0, 0, 0)); K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.box('b', (3, 3, 2), (0, 0, 1.01)), fog('f', 'VolumeScatter', Color=(.8, .8, .8), Density=.4)[0]); K.light('POINT', (0, 0, 1), 60, shadow_soft_size=.05); shot('a')
@K.case
def absorption():
    stage((.4, .4, .4)); K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.uv_sphere('s', 1, at=(0, 0, 1.01)), fog('f', 'VolumeAbsorption', Color=(.9, .4, .2), Density=1.5)[0]); K.light('SUN', (3, -2, 5), 3); shot('a')
@K.case
def glass_and_ink():
    stage((.4, .4, .4)); K.cam((0, -6, 2.4), (0, 0, .8)); m = K.mat('g', Transmission_Weight=1., Roughness=0., IOR=1.3); t = m.node_tree; v = t.nodes.new('ShaderNodeVolumeAbsorption'); v.inputs['Color'].default_value = (.2, .5, .9, 1); v.inputs['Density'].default_value = 1.
    t.links.new(v.outputs[0], next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL').inputs['Volume']); K.paint(K.uv_sphere('s', 1, at=(0, 0, 1.01)), m); K.light('AREA', (3, -2, 5), 300, size=2.); shot('a', 8)
@K.case
def phases():
    stage((0, 0, 0)); K.cam((0, -9, 2), (0, 0, .7), lens=60)
    for i, (p, kw) in enumerate([('HENYEY_GREENSTEIN', dict(Anisotropy=.7)), ('FOURNIER_FORAND', dict(Backscatter=.05, IOR=1.2)), ('DRAINE', dict(Anisotropy=.5, Alpha=.8)), ('RAYLEIGH', {}), ('MIE', dict(Diameter=3.)), ('HENYEY_GREENSTEIN', dict(Anisotropy=-.6))]):
        K.paint(K.uv_sphere(p, .5, at=(i * 1.15 - 2.9, 0, .7)), fog(p + str(i), 'VolumeScatter', phase=p, Density=1., **kw)[0])
    K.light('SPOT', (3, 4, 3), 3000, (0, 0, .7), spot_size=1.6, shadow_soft_size=.1); shot('a')
@K.case
def mie_sizes():
    stage((0, 0, 0)); K.cam((0, -9, 2), (0, 0, .7), lens=60)
    for i, d in enumerate([.05, .8, 2., 4., 12., 40.]): K.paint(K.uv_sphere(str(i), .5, at=(i * 1.15 - 2.9, 0, .7)), fog(str(i), 'VolumeScatter', phase='MIE', Density=1., Diameter=d)[0])
    K.light('SPOT', (3, 4, 3), 3000, (0, 0, .7), spot_size=1.6, shadow_soft_size=.1); shot('a')
@K.case
def principled_fire():
    stage((0, 0, 0)); K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.box('b', (1, 1, 1.6), (-.9, 0, .81)), fog('f', 'VolumePrincipled', Color=(.5, .5, .5), Density=1., Blackbody_Intensity=1., Temperature=1500.)[0])
    K.paint(K.box('c', (1, 1, 1.6), (.9, 0, .81)), fog('g', 'VolumePrincipled', Color=(.9, .5, .3), Density=2., Anisotropy=.4, Absorption_Color=(.1, .2, .6), Emission_Strength=.3, Emission_Color=(.2, .5, 1.))[0]); K.light('POINT', (0, -2, 3), 100); shot('a')
@K.case
def coefficients():
    stage(); K.cam((0, -6, 2.4), (0, 0, .8)); m, v = fog('f', 'VolumeCoefficients', Anisotropy=.2); v.inputs['Absorption Coefficients'].default_value = (.1, .5, 1.); v.inputs['Scatter Coefficients'].default_value = (1., .6, .3); v.inputs['Emission Coefficients'].default_value = (0, .05, .1)
    K.paint(K.box('b', (2, 2, 1.6), (0, 0, .81)), m); K.light('POINT', (1.8, -1, 2.4), 200); shot('a')
def cloud(dens=6.):
    m, v = fog('cloud', 'VolumePrincipled', Color=(.8, .8, .8), Density=0., Anisotropy=.2); t = m.node_tree; n = t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 2.; r = t.nodes.new('ShaderNodeMapRange'); r.inputs['From Min'].default_value = .5; r.inputs['From Max'].default_value = .7; r.inputs['To Max'].default_value = dens
    c = t.nodes.new('ShaderNodeTexCoord'); t.links.new(c.outputs['Object'], n.inputs['Vector']); t.links.new(n.outputs[0], r.inputs['Value']); t.links.new(r.outputs[0], v.inputs['Density']); return m
@K.case
def noise_cloud():
    stage(); K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.box('b', (2.4, 2.4, 1.8), (0, 0, .95)), cloud()); K.light('SUN', (3, -2, 5), 3, angle=.05); K.light('POINT', (-2, -2, 2.5), 150); shot('a')
@K.case
def noise_cloud_deep():
    stage((.5, .6, .8)); K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.box('b', (2.4, 2.4, 1.8), (0, 0, .95)), cloud(10.)); K.light('SUN', (3, -2, 5), 3, angle=.05); shot('a', 8, 8)
@K.case
def generated_gradient():
    stage(); K.cam((0, -6, 2.4), (0, 0, .8)); m, v = fog('g', 'VolumeScatter', Color=(.7, .8, .9)); t = m.node_tree; c = t.nodes.new('ShaderNodeTexCoord'); g = t.nodes.new('ShaderNodeTexGradient'); t.links.new(c.outputs['Generated'], g.inputs['Vector']); t.links.new(g.outputs['Color'], v.inputs['Density'])
    o = K.paint(K.box('b', (2, 2, 1.6), (0, 0, .9)), m); o.rotation_euler = (0, .2, .5); o.scale = (1.2, .8, 1); K.light('POINT', (1.8, -1, 2.4), 200); shot('a')
@K.case
def world_fog():
    stage((.2, .3, .4)); w = bpy.context.scene.world; t = w.node_tree; v = t.nodes.new('ShaderNodeVolumeScatter'); v.inputs['Density'].default_value = .08; v.inputs['Anisotropy'].default_value = .5; t.links.new(v.outputs[0], next(n for n in t.nodes if n.type == 'OUTPUT_WORLD').inputs['Volume'])
    K.cam((0, -6, 2.4), (0, 0, .8)); K.paint(K.box('b', (1, 1, 1), (0, 0, .5)), K.mat('m', Base_Color=(.8, .2, .1))); K.light('SPOT', (-3, 1, 4), 1500, (0, 0, .5), spot_size=.7, shadow_soft_size=.05); shot('a')
@K.case
def overlap_and_camera_inside():
    stage(); K.cam((0, -2.4, 1.2), (0, 0, .9), lens=30); K.paint(K.box('big', (6, 6, 3), (0, 0, 1.6)), fog('f', 'VolumeScatter', Color=(.8, .8, .8), Density=.12)[0]); K.paint(K.uv_sphere('s', .7, at=(-.4, .2, 1)), fog('g', 'VolumeScatter', Color=(.9, .3, .2), Density=1.5)[0])
    K.paint(K.uv_sphere('s2', .7, at=(.4, .2, 1)), fog('h', 'VolumeAbsorption', Color=(.2, .3, .9), Density=1.5)[0]); K.light('POINT', (1.6, -.8, 2.4), 120, shadow_soft_size=.1); shot('a')
@K.case
def milk():
    stage((.5, .5, .5)); K.cam((0, -5, 2.4), (0, 0, .8)); K.paint(K.box('b', (2, 2, 1.6), (0, 0, .81)), fog('f', 'VolumeScatter', Color=(.95, .9, .8), Density=6., Anisotropy=.6)[0]); K.light('AREA', (2, -2, 4), 300, size=1.); shot('a', 16, 12)
@K.case
def sampling_choices():
    stage((0, 0, 0)); K.cam((0, -7, 2), (0, 0, .7), lens=50)
    for i, k in enumerate(('DISTANCE', 'EQUIANGULAR', 'MULTIPLE_IMPORTANCE')): m = fog(k, 'VolumeScatter', Density=1.)[0]; m.cycles.volume_sampling = k; K.paint(K.box(k, (1.2, 1.2, 1.2), (i * 1.5 - 1.5, 0, .7)), m)
    K.light('POINT', (0, -1.5, 2), 60); shot('a')
@K.case
def alpha_and_lit_mesh():
    K.world((.1, .1, .1)); K.cam((0, -6, 1), (0, 0, 0)); K.paint(K.box('b', (2, 2, 2)), fog('f', 'VolumeScatter', Density=.5)[0]); K.paint(K.box('lamp', (.6, .02, .6), (0, 2, 0)), K.mat('e', Emission_Color=(1., .6, .3), Emission_Strength=20.)); shot('a', transparent=True)

K.main()
