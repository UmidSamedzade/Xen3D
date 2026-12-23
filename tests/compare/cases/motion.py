"""Motion blur: objects, cameras, bending shapes, hair and fog that move while the shutter is open."""
import bpy
import kit as K

def stage(shutter=.8, position='CENTER', light=True):
    s = bpy.context.scene; K.world((.3, .32, .36)); K.paint(K.box('floor', (12, 12, .1), (0, 0, -.05)), K.mat('floor', Base_Color=(.5, .5, .5), Roughness=.6))
    s.render.use_motion_blur = True; s.render.motion_blur_shutter = shutter; s.render.motion_blur_position = position; s.frame_set(10)
def key(o, path, a, b, f=(9, 11)):
    for t, v in zip(f, (a, b)): setattr(o, path, v); o.keyframe_insert(path, frame=t)
    bpy.context.scene.frame_set(10)
def shot(name, **kw): bpy.context.scene.frame_set(10); K.render(name, (160, 120), bounces=3, **kw)
def thing(name, at, color, size=(.8, .8, .8)): return K.paint(K.box(name, size, at), K.mat(name, Base_Color=color, Roughness=.5))

@K.case
def slide_and_spin():
    stage(); a = thing('a', (-1, 0, .5), (.8, .2, .1)); key(a, 'location', (-2, 0, .5), (0, 0, .5)); b = thing('b', (1.2, 0, .6), (.1, .4, .8), (1.4, .3, .3)); key(b, 'rotation_euler', (0, -.6, 0), (0, .9, .5)); K.light('SUN', (2, -2, 5), 3); K.cam((0, -6, 2.5), (0, 0, .5)); shot('a')
@K.case
def shutter_start():
    stage(1.5, 'START'); a = thing('a', (0, 0, .5), (.8, .7, .1)); key(a, 'location', (-1, 0, .5), (1, 0, .5)); key(a, 'scale', (.5, .5, .5), (1.3, 1, 1)); K.light('AREA', (2, -2, 4), 200, size=1.); K.cam((0, -6, 2.5), (0, 0, .5)); shot('a')
@K.case
def shutter_end():
    stage(1., 'END'); a = thing('a', (0, 0, .5), (.8, .7, .1)); key(a, 'location', (-1, 0, .5), (1, 0, .5)); K.light('AREA', (2, -2, 4), 200, size=1.); K.cam((0, -6, 2.5), (0, 0, .5)); shot('a')
@K.case
def camera_moves():
    stage(); thing('a', (-1, 0, .5), (.8, .2, .1)); thing('b', (1, 1, .5), (.1, .5, .2)); K.light('SUN', (2, -2, 5), 3); c = K.cam((0, -6, 2.5), (0, 0, .5)); c = bpy.context.scene.camera; r = c.rotation_euler.copy()
    key(c, 'location', (-.3, -6, 2.5), (.3, -5.6, 2.5)); key(c, 'rotation_euler', (r[0], r[1] - .05, r[2] - .04), (r[0], r[1] + .05, r[2] + .06)); shot('a')
@K.case
def steps():
    stage(1.); a = thing('arm', (0, 0, 1.2), (.7, .3, .6), (2.4, .2, .2)); a.cycles.motion_steps = 4; key(a, 'rotation_euler', (0, -1.4, 0), (0, 1.4, 0)); K.light('SUN', (2, -2, 5), 3); K.cam((0, -6, 2.5), (0, 0, 1)); shot('a')
@K.case
def bending_shape():
    stage(1.); bpy.ops.mesh.primitive_uv_sphere_add(segments=24, ring_count=12, location=(0, 0, 1)); o = bpy.context.object; bpy.ops.object.shade_smooth(); K.paint(o, K.mat('ball', Base_Color=(.2, .6, .5), Roughness=.35))
    o.shape_key_add(name='Basis'); k = o.shape_key_add(name='tall')
    for p in k.data: p.co.x *= 1.9; p.co.z *= .5
    for f, v in ((9, 0.), (11, 1.)): k.value = v; k.keyframe_insert('value', frame=f)
    K.light('AREA', (2, -3, 4), 250, size=1.); K.cam((0, -6, 2.5), (0, 0, 1)); shot('a')
@K.case
def one_stands_still():
    stage(1.); a = thing('a', (-1, 0, .5), (.8, .2, .1)); key(a, 'location', (-2, 0, .5), (0, 0, .5)); a.cycles.use_motion_blur = False; b = thing('b', (1, 0, .5), (.1, .2, .8)); key(b, 'location', (1, 0, .5), (1.6, 0, 1.)); K.light('SUN', (2, -2, 5), 3); K.cam((0, -6, 2.5), (0, 0, .5)); shot('a')
@K.case
def moving_lamp_mesh():
    stage(1.); a = thing('a', (0, 0, 1.5), (0, 0, 0), (.6, .2, .2)); m = K.mat('glow', Emission_Color=(1, .8, .5), Emission_Strength=30); K.paint(a, m); key(a, 'location', (-1.5, 0, 1.5), (1.5, 0, 1.5)); thing('post', (0, 0, .5), (.7, .7, .7), (.2, .2, 1)); K.cam((0, -6, 2.5), (0, 0, .7)); shot('a')
@K.case
def rolling():
    stage(1.); bpy.context.scene.cycles.rolling_shutter_type = 'TOP'; bpy.context.scene.cycles.rolling_shutter_duration = .2; a = thing('a', (0, 0, 1.2), (.8, .2, .1), (.3, .3, 2.4)); key(a, 'location', (-1.5, 0, 1.2), (1.5, 0, 1.2)); K.light('SUN', (2, -2, 5), 3); K.cam((0, -6, 2.5), (0, 0, 1)); shot('a')
K.main()
