"""Light types, world, camera models and visibility, on one simple scene."""
import bpy, math
import numpy as np
import kit as K


def stage(smooth=True):
    f = K.box('floor', (8, 8, .2), (0, 0, -.1)); K.paint(f, K.mat('grey', Base_Color=(.5, .5, .5), Roughness=.9, Specular_IOR_Level=0.)); b = K.uv_sphere('ball', .6, 64, 32, (-.7, 0, .6)); K.paint(b, K.mat('red', Base_Color=(.7, .15, .1), Roughness=.5)); c = K.box('cube', (.8, .8, .8), (.8, .3, .4)); K.paint(c, K.mat('blue', Base_Color=(.1, .3, .7), Roughness=.3)); K.cam((0, -6, 3), (0, 0, .4), 50); return f, b, c

@K.case
def point(): stage(); K.world((0, 0, 0), 0); K.light('POINT', (1.5, -2, 3), 300, shadow_soft_size=.25); K.render('point')
@K.case
def point_hard(): stage(); K.world((0, 0, 0), 0); K.light('POINT', (1.5, -2, 3), 300, shadow_soft_size=0.); K.render('point')
@K.case
def sun(): stage(); K.world((0, 0, 0), 0); K.light('SUN', (2, -3, 4), 3, angle=math.radians(3)); K.render('sun')
@K.case
def spot(): stage(); K.world((0, 0, 0), 0); K.light('SPOT', (1.5, -2, 4), 800, spot_size=math.radians(35), spot_blend=.4, shadow_soft_size=.1); K.render('spot')
@K.case
def areas():
    for shape in ('SQUARE', 'RECTANGLE', 'DISK', 'ELLIPSE'):
        bpy.ops.wm.read_factory_settings(use_empty=True); stage(); K.world((0, 0, 0), 0); K.light('AREA', (1.5, -2, 3), 150, shape=shape, size=1.5, size_y=.6, color=(1, .8, .6)); K.render(shape)
@K.case
def area_spread(): stage(); K.world((0, 0, 0), 0); K.light('AREA', (0, -1, 3), 150, size=1., spread=math.radians(60)); K.render('spread')
@K.case
def three_lights():
    stage(); K.world((.02, .03, .05), 1); K.light('AREA', (3, -3, 4), 200, size=2.); K.light('AREA', (-4, -2, 2), 60, size=1., color=(.6, .7, 1)); K.light('SPOT', (0, 4, 3), 200, spot_size=1.2); K.render('studio')
@K.case
def world_flat(): stage(); K.world((.6, .7, .9), 1.); K.render('world')
@K.case
def world_gradient():
    stage(); w = K.world(); t = w.node_tree; g = t.nodes.new('ShaderNodeTexGradient'); c = t.nodes.new('ShaderNodeTexCoord'); m = t.nodes.new('ShaderNodeMapping'); m.inputs['Rotation'].default_value = (0, math.radians(90), 0); r = t.nodes.new('ShaderNodeValToRGB'); r.color_ramp.elements[0].color = (.02, .03, .08, 1); r.color_ramp.elements[1].color = (2, 1.6, 1, 1); t.links.new(c.outputs['Generated'], m.inputs[0]); t.links.new(m.outputs[0], g.inputs[0]); t.links.new(g.outputs[0], r.inputs[0]); t.links.new(r.outputs[0], next(n for n in t.nodes if n.type == 'BACKGROUND').inputs[0]); K.render('world')
@K.case
def world_sky():
    stage(); w = K.world(); t = w.node_tree; s = t.nodes.new('ShaderNodeTexSky'); s.sun_elevation = .5; s.sun_rotation = 2.; t.links.new(s.outputs[0], next(n for n in t.nodes if n.type == 'BACKGROUND').inputs[0]); next(n for n in t.nodes if n.type == 'BACKGROUND').inputs[1].default_value = .1; K.render('sky')
@K.case
def world_image():
    """A small bright spot in the picture: needs importance sampling to be clean."""
    stage(); n = 64; y, x = np.mgrid[0:n, 0:2 * n]; p = np.full((n, 2 * n, 4), .1, np.float32); p[(x - 30) ** 2 + (y - 44) ** 2 < 9] = 150; p[..., 3] = 1; i = bpy.data.images.new('hdri', 2 * n, n, float_buffer=True); i.pixels.foreach_set(p.ravel()); i.pack(); w = K.world(strength=1.); t = w.node_tree; e = t.nodes.new('ShaderNodeTexEnvironment'); e.image = i; t.links.new(e.outputs[0], next(q for q in t.nodes if q.type == 'BACKGROUND').inputs[0]); K.render('hdri')
@K.case
def emission_mesh(): stage(); K.world((0, 0, 0), 0); o = K.box('lamp', (1, .1, 1), (0, 2, 1.5)); K.paint(o, K.mat('glow', Emission_Color=(1, .7, .4), Emission_Strength=8.)); K.render('lamp')
@K.case
def depth_of_field():
    stage(); K.world((.4, .4, .45), 1); c = bpy.context.scene.camera; c.data.dof.use_dof = True; c.data.dof.focus_distance = 5.5; c.data.dof.aperture_fstop = .4; c.data.lens = 60; K.light('AREA', (3, -3, 4), 200, size=1.); K.render('dof')
@K.case
def orthographic(): stage(); c = bpy.context.scene.camera; c.data.type = 'ORTHO'; c.data.ortho_scale = 3.; c.data.shift_x = .1; K.world((.2, .2, .2), 1); K.light('SUN', (2, -3, 4), 2); K.render('ortho')
@K.case
def shifted_and_clipped(): stage(); c = bpy.context.scene.camera; c.data.shift_y = .15; c.data.sensor_width = 24; c.data.clip_start = 6.2; K.world((.5, .5, .5), 1); K.render('shift'); K.render('portrait', size=(120, 180))
@K.case
def visibility():
    f, b, c = stage(); b.visible_shadow = False; c.visible_camera = False; K.world((.1, .1, .1), 1); K.light('AREA', (3, -3, 4), 200, size=1.); K.render('visibility')
@K.case
def transparent_film(): f, b, c = stage(); f.hide_render = True; K.world((.5, .5, .5), 1); K.render('film', transparent=True)
@K.case
def shadow_catcher(): f, b, c = stage(); f.is_shadow_catcher = True; K.world((.2, .2, .2), 1); K.light('SUN', (2, -3, 4), 3); K.render('catcher', transparent=True, tol=.03)
@K.case
def crop_and_exposure(): stage(); r = bpy.context.scene.render; r.use_border = True; r.use_crop_to_border = True; r.border_min_x, r.border_max_x, r.border_min_y, r.border_max_y = .25, .75, .2, .9; K.world((.5, .5, .5), 1); K.render('crop')
@K.case
def bounces_zero(): stage(); K.world((.3, .3, .3), 1); K.light('AREA', (3, -3, 4), 200, size=1.); K.render('direct only', bounces=0); K.render('one bounce', bounces=1)

@K.case
def light_flags():
    for n, k, e, kw in (('unnormalized point', 'POINT', 30, dict(shadow_soft_size=.3, normalize=False)), ('unnormalized area', 'AREA', 30, dict(size=1.5, normalize=False)), ('no shadow', 'AREA', 200, dict(size=1.5, use_shadow=False)), ('exposure', 'POINT', 40, dict(exposure=2.)), ('diffuse only', 'AREA', 200, dict(size=1.5, specular_factor=0.)), ('temperature', 'AREA', 200, dict(use_temperature=True, temperature=3000.))):
        bpy.ops.wm.read_factory_settings(use_empty=True); stage(); K.world((0, 0, 0), 0); K.light(k, (1.5, -2, 3), e, **kw); K.render(n)
@K.case
def instances_and_nonuniform_scale():
    f, b, c = stage(); K.world((.1, .1, .1), 1); K.light('AREA', (3, -3, 4), 200, size=1.)
    for i in range(3): o = K.link(bpy.data.objects.new(f'i{i}', b.data)); o.location = (i - 1, -1.2, .3); o.scale = (.4, .4 + .3 * i, -.4 if i == 1 else .4); o.rotation_euler = (.5 * i, .3, 0)
    K.render('instances')
@K.case
def fast_gi():
    """Few bounces, then light from the sky where nothing is near; or some light added everywhere."""
    sc = bpy.context.scene; K.world((.5, .6, .8)); w = sc.world; w.light_settings.distance = 2; w.light_settings.ao_factor = .8; K.paint(K.box('floor', (6, 6, .1), (0, 0, -.05)), K.mat('f', Base_Color=(.7, .6, .5))); K.paint(K.box('wall', (.1, 4, 3), (-1.5, 0, 1.5)), K.mat('w', Base_Color=(.8, .2, .1))); K.paint(K.box('roof', (3, 4, .1), (0, 0, 3)), K.mat('r', Base_Color=(.7, .7, .7))); K.paint(K.uv_sphere('b', .5, 48, 24, (0, 0, .5)), K.mat('b', Base_Color=(.5, .5, .5), Roughness=.2)); K.light('SUN', (4, -4, 6), 2); K.cam((2, -5, 2), (0, 0, 1))
    c = sc.cycles; c.use_fast_gi = True; c.ao_bounces_render = 1; K.render('one', (160, 120), bounces=4); c.ao_bounces_render = 2; K.render('two', (160, 120), bounces=4); c.fast_gi_method = 'ADD'; K.render('add', (160, 120), bounces=4)
@K.case
def a_thousand_lamps():
    """Small lamps of many colours over a floor with blocks: noise shows how well they are chosen."""
    import random; r = random.Random(4); K.world((0, 0, 0)); K.paint(K.box('floor', (20, 20, .1), (0, 0, -.05)), K.mat('f', Base_Color=(.7, .7, .7)))
    m = K.mat('b', Base_Color=(.6, .6, .7), Roughness=.4)
    for k in range(12): K.paint(K.box(f'b{k}', (.8, .8, 1 + k % 3), (r.uniform(-6, 6), r.uniform(-4, 6), .5 + (k % 3) / 2)), m)
    for k in range(1000): K.light(('POINT', 'SPOT')[k % 5 == 0], (r.uniform(-9, 9), r.uniform(-9, 9), r.uniform(.3, 3)), r.uniform(.2, 3), color=(r.uniform(.3, 1), r.uniform(.3, 1), r.uniform(.3, 1)), shadow_soft_size=.03)
    K.cam((0, -10, 6), (0, 0, 0)); K.render('a', (192, 144), bounces=2)
@K.case
def glowing_beads():
    """Three hundred glowing balls: forty thousand glowing triangles."""
    import random; r = random.Random(5); K.world((0, 0, 0)); K.paint(K.box('floor', (14, 14, .1), (0, 0, -.05)), K.mat('f', Base_Color=(.7, .7, .7), Roughness=.6)); m = [K.mat(f'g{k}', Base_Color=(0, 0, 0), Emission_Color=c, Emission_Strength=20.) for k, c in enumerate(((1, .5, .2), (.2, .6, 1), (.6, 1, .4)))]
    b = [K.paint(K.uv_sphere(f'g{k}', .05, 12, 6, (0, 0, -5)), m[k]) for k in range(3)]
    for k in range(300): o = b[k % 3].copy(); o.location = (r.uniform(-6, 6), r.uniform(-6, 6), r.uniform(.1, 2)); bpy.context.scene.collection.objects.link(o)
    K.paint(K.box('c', (2, 2, 2), (0, 0, 1)), K.mat('c', Base_Color=(.8, .8, .8))); K.cam((0, -9, 5), (0, 0, .4)); K.render('a', (192, 144), bounces=2)

@K.case
def panoramas():
    """All panoramic cameras, whole and with a part of the view."""
    for n, kw in {'all round': dict(panorama_type='EQUIRECTANGULAR'), 'part': dict(panorama_type='EQUIRECTANGULAR', longitude_min=-1., longitude_max=1.4, latitude_min=-.8, latitude_max=.5), 'cube face': dict(panorama_type='EQUIANGULAR_CUBEMAP_FACE'), 'mirror ball': dict(panorama_type='MIRRORBALL'), 'equidistant': dict(panorama_type='FISHEYE_EQUIDISTANT', fisheye_fov=3.), 'equisolid': dict(panorama_type='FISHEYE_EQUISOLID', fisheye_lens=9., fisheye_fov=2.8), 'polynomial': dict(panorama_type='FISHEYE_LENS_POLYNOMIAL', fisheye_fov=2.5), 'cylinder': dict(panorama_type='CENTRAL_CYLINDRICAL', central_cylindrical_range_v_min=-.8, central_cylindrical_range_v_max=.9, central_cylindrical_radius=1.1)}.items():
        bpy.ops.wm.read_factory_settings(use_empty=True); stage(); K.world((.3, .35, .5), 1); K.light('AREA', (1.5, -2, 3), 150, size=1.); c = bpy.context.scene.camera.data; c.type = 'PANO'
        for k, v in kw.items(): setattr(c, k, v)
        K.render(n)
K.main()
