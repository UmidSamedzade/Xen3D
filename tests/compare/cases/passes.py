"""Render passes in multilayer files, light groups, AOVs, Cryptomatte, and lamps that light only some objects."""
import bpy
import kit as K

LIGHT = [f'use_pass_{a}_{b}' for a in ('diffuse', 'glossy', 'transmission') for b in ('direct', 'indirect', 'color')] + ['use_pass_emit', 'use_pass_environment']
DATA = ['use_pass_z', 'use_pass_mist', 'use_pass_position', 'use_pass_normal', 'use_pass_uv', 'use_pass_object_index', 'use_pass_material_index', 'use_pass_ambient_occlusion']
def stage():
    K.world((.25, .3, .4)); f = K.paint(K.box('floor', (8, 8, .1), (0, 0, -.05)), K.mat('floor', Base_Color=(.6, .5, .4), Roughness=.4)); a = K.paint(K.uv_sphere('ball', .7, 48, 24, (-1.2, 0, .7)), K.mat('red', Base_Color=(.8, .1, .05), Roughness=.25))
    b = K.paint(K.uv_sphere('glass', .6, 48, 24, (.3, -.4, .6)), K.mat('glass', Base_Color=(.8, .95, .9), Transmission_Weight=1., Roughness=.1)); c = K.paint(K.box('metal', (.9, .9, .9), (1.7, .5, .45)), K.mat('metal', Metallic=1., Base_Color=(.9, .7, .3), Roughness=.3)); g = K.paint(K.box('glow', (.4, .4, .4), (0, 1.6, 1.6)), K.mat('glow', Emission_Color=(.4, .7, 1), Emission_Strength=6., Base_Color=(0, 0, 0)))
    f.pass_index, a.pass_index, b.pass_index, c.pass_index = 1, 2, 3, 4; a.active_material.pass_index = 7; b.parent = a; b.matrix_parent_inverse = a.matrix_world.inverted()
    l = K.light('AREA', (3, -3, 4), 300, color=(1, .9, .8), size=1.); K.cam((0, -6, 3), (0, 0, .6)); return f, a, b, c, g, l
@K.case
def light_passes(): stage(); K.layers('a', LIGHT, bounces=6, noise=.03)
@K.case
def data_passes():
    stage(); m = bpy.context.scene.world.mist_settings; m.start, m.depth, m.falloff = 4, 6, 'LINEAR'; K.layers('a', DATA, bounces=2, noise=.03)
@K.case
def mist_curves():
    stage(); m = bpy.context.scene.world.mist_settings; m.start, m.depth = 3, 9; K.layers('quadratic', ['use_pass_mist'], bounces=1); m.falloff = 'INVERSE_QUADRATIC'; K.layers('root', ['use_pass_mist'], bounces=1)
@K.case
def cryptomatte(): stage(); K.layers('a', ['use_pass_cryptomatte_object', 'use_pass_cryptomatte_material', 'use_pass_cryptomatte_asset'], bounces=1)
@K.case
def volume_passes():
    f, *_ = stage(); m = bpy.data.materials.new('fog'); m.use_nodes = True; t = m.node_tree; t.nodes.clear(); o = t.nodes.new('ShaderNodeOutputMaterial'); v = t.nodes.new('ShaderNodeVolumePrincipled'); v.inputs['Density'].default_value = .4; t.links.new(v.outputs[0], o.inputs['Volume']); K.paint(K.box('fog', (6, 3, 2.4), (0, 0, 1.3)), m)
    bpy.context.scene.cycles.volume_bounces = 2; K.layers('a', ['use_pass_volume_direct', 'use_pass_volume_indirect', 'use_pass_diffuse_direct', 'use_pass_diffuse_indirect'], bounces=4)
@K.case
def light_groups():
    f, a, b, c, g, l = stage(); v = bpy.context.scene.view_layers[0]
    for n in ('key', 'glow', 'sky'): v.lightgroups.add(name=n)
    l.lightgroup, g.lightgroup = 'key', 'glow'; bpy.context.scene.world.lightgroup = 'sky'; K.layers('a', [], bounces=4)
@K.case
def aovs():
    f, a, *_ = stage(); v = bpy.context.scene.view_layers[0]
    for n, k in (('Mask', 'VALUE'), ('Tint', 'COLOR')): x = v.aovs.add(); x.name = n; x.type = k
    for o in (f, a):
        t = o.active_material.node_tree; g = t.nodes.new('ShaderNodeTexCoord'); n = t.nodes.new('ShaderNodeOutputAOV'); n.aov_name = 'Tint'; t.links.new(g.outputs['Generated'], n.inputs['Color']); n = t.nodes.new('ShaderNodeOutputAOV'); n.aov_name = 'Mask'; n.inputs['Value'].default_value = .5
    K.layers('a', [], bounces=1)
@K.case
def vector():
    f, a, b, c, g, l = stage(); s = bpy.context.scene; s.frame_set(5)
    for t, x in ((4, -1.6), (5, -1.2), (6, -.5)): a.location.x = x; a.keyframe_insert('location', frame=t); c.rotation_euler.z = x; c.keyframe_insert('rotation_euler', frame=t)
    k = s.camera
    for t, x in ((4, -.2), (6, .3)): k.location.x = x; k.keyframe_insert('location', frame=t)
    s.frame_set(5); K.layers('a', ['use_pass_vector'], bounces=1)
@K.case
def denoising_data(): stage(); K.layers('a', ['denoising_store_passes'], bounces=3)
@K.case
def shadow_catcher():
    f, *_ = stage(); f.is_shadow_catcher = True; K.layers('a', ['use_pass_shadow_catcher'], bounces=3, noise=.05)

def link(o, name, *members, blocker=False):
    c = bpy.data.collections.new(name)
    for m in members: c.objects.link(m)
    setattr(o.light_linking, 'blocker_collection' if blocker else 'receiver_collection', c); return c
@K.case
def lit_only():
    f, a, b, c, g, l = stage(); link(l, 'lit', f, a); link(g, 'glowed', c); K.render('a', (160, 120), bounces=4)
@K.case
def shaded_only():
    f, a, b, c, g, l = stage(); link(l, 'shades', c, blocker=True); link(g, 'none', a, blocker=True); K.render('a', (160, 120), bounces=4)
@K.case
def excluded():
    f, a, b, c, g, l = stage(); k = link(l, 'but', a, c)
    for x in k.collection_objects: x.light_linking.link_state = 'EXCLUDE'
    K.render('a', (160, 120), bounces=4)

K.main()
