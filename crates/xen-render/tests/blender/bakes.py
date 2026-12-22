"""Bakes a small high poly to low poly set-up with Cycles in many ways; same output as scenes.py, plus a "bake" entry.
blender -b --factory-startup --python bakes.py -- <out> [samples] [CPU|GPU] [name ...]"""
import bpy, math, os, sys, time
sys.dont_write_bytecode = True; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scenes as s
SIZE = int(os.environ.get('XEN_BAKE_SIZE', 256))
def low(smooth):
    o = s.add('primitive_cube_add', s.mat('low', (.5, .6, .7)), size=1, location=(.1, -.2, .7), rotation=(.2, .1, .4)); o.name = 'low'; o.scale = (1.2, .9, .8)
    if smooth: bpy.ops.object.shade_smooth()
    # The default cross layout, shrunk so that every island has room for a margin.
    for p in o.data.polygons:
        c = [sum(o.data.uv_layers[0].data[l].uv[k] for l in p.loop_indices) / 4 for k in (0, 1)]
        for l in p.loop_indices: u = o.data.uv_layers[0].data[l].uv; u[0], u[1] = c[0] + (u[0] - c[0]) * .8, c[1] + (u[1] - c[1]) * .8
    return o
def high():
    m = s.mat('high', (.8, .3, .2), Roughness=.4, Specular_IOR_Level=.5); t = m.node_tree; n = t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 3; b = s.surface(m); t.links.new(n.outputs[1], b.inputs['Base Color']); t.links.new(n.outputs[0], b.inputs['Roughness']); t.links.new(n.outputs[1], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = .2
    o = s.add('primitive_cube_add', m, size=1, location=(.1, -.2, .7), rotation=(.2, .1, .4)); o.name = 'high'; o.scale = (1.2, .9, .8)
    a = o.modifiers.new('a', 'BEVEL'); a.width = .08; a.segments = 4; b = o.modifiers.new('b', 'SUBSURF'); b.subdivision_type = 'SIMPLE'; b.levels = 4
    x = bpy.data.textures.new('x', 'CLOUDS'); x.noise_scale = .25; d = o.modifiers.new('d', 'DISPLACE'); d.texture = x; d.strength = .06
    for k in ('a', 'b', 'd'): bpy.ops.object.modifier_apply(modifier=k)
    bpy.ops.object.shade_smooth(); return o
def knob(): o = s.add('primitive_uv_sphere_add', s.mat('knob', (.2, .8, .3)), True, radius=.15, location=(.1, -.2, 1.12), segments=32, ring_count=16); o.name = 'knob'; return o
def setup(kind, smooth=True, own=False, cage=None, filters=None, sky=False, **kw):
    if sky: s.env(False)
    else: s.world((.4, .45, .5))
    s.camera(); s.key(); l = low(smooth); sources = [] if own else [high(), knob()]; s.add('primitive_plane_add', s.mat('ground'), size=6); b = bpy.context.scene.render.bake
    b.use_selected_to_active = not own; b.cage_extrusion = .1; b.margin = 6
    for k, v in kw.items(): setattr(b, k, v)
    if cage:
        c = l.copy(); c.data = l.data.copy(); bpy.context.collection.objects.link(c); c.name = 'cage'; c.hide_render = True; b.use_cage = True; b.cage_object = c
        for v in c.data.vertices: v.co *= 1.25
    im = bpy.data.images.new('target', SIZE, SIZE, float_buffer=True, alpha=True); im.colorspace_settings.name = 'Non-Color'; t = l.active_material.node_tree; n = t.nodes.new('ShaderNodeTexImage'); n.image = im
    if kind == 'UV':
        # Blender's UV bake is black unless a material reads the UV map.
        for o in [l] + sources: q = o.active_material.node_tree; u, c = q.nodes.new('ShaderNodeUVMap'), q.nodes.new('ShaderNodeTexChecker'); q.links.new(u.outputs[0], c.inputs[0]); q.links.new(c.outputs[0], s.surface(o.active_material).inputs['Emission Color'])
    t.nodes.active = n
    return dict(kind=kind, active='low', selected=[o.name for o in sources], size=SIZE, cage='cage' if cage else None, filters=filters), l, sources, im
B = {}
def bake(name, kind, **kw): B[name] = lambda: setup(kind, **kw)
bake('b_normal', 'NORMAL'); bake('b_normal_flat', 'NORMAL', smooth=False); bake('b_normal_use_cage', 'NORMAL', use_cage=True); bake('b_normal_flat_use_cage', 'NORMAL', smooth=False, use_cage=True); bake('b_normal_cage', 'NORMAL', cage=True)
bake('b_normal_object', 'NORMAL', normal_space='OBJECT'); bake('b_normal_swizzle', 'NORMAL', normal_g='NEG_Y', normal_r='POS_Z', normal_b='NEG_X'); bake('b_normal_distance', 'NORMAL', max_ray_distance=.12); bake('b_normal_extend', 'NORMAL', margin_type='EXTEND')
bake('b_emit', 'EMIT'); bake('b_emit_extend', 'EMIT', margin_type='EXTEND', margin=20); bake('b_emit_adjacent', 'EMIT', margin=20); bake('b_ao', 'AO'); bake('b_roughness', 'ROUGHNESS'); bake('b_position', 'POSITION'); bake('b_uv', 'UV'); bake('b_combined', 'COMBINED')
bake('b_diffuse_color', 'DIFFUSE', filters=['COLOR']); bake('b_diffuse', 'DIFFUSE'); bake('b_diffuse_direct', 'DIFFUSE', filters=['DIRECT']); bake('b_diffuse_indirect', 'DIFFUSE', filters=['INDIRECT', 'COLOR']); bake('b_glossy', 'GLOSSY')
bake('b_own_ao', 'AO', own=True); bake('b_own_combined', 'COMBINED', own=True); bake('b_own_normal', 'NORMAL', own=True); bake('b_own_position', 'POSITION', own=True); bake('b_own_uv', 'UV', own=True)
bake('b_shadow', 'SHADOW'); bake('b_own_shadow', 'SHADOW', own=True); bake('b_environment', 'ENVIRONMENT', sky=True); bake('b_own_environment', 'ENVIRONMENT', own=True, sky=True); bake('b_own_environment_flat', 'ENVIRONMENT', own=True, smooth=False, sky=True); bake('b_transmission', 'TRANSMISSION')
def run():
    a = sys.argv[sys.argv.index('--') + 1:]; out = a[0]; samples = int(a[1]) if len(a) > 1 else 1024; dev = a[2] if len(a) > 2 else 'GPU'; os.makedirs(out, exist_ok=True)
    for n in a[3:] or B:
        sc = s.start(dev, samples); info, l, src, im = B[n](); b = sc.render.bake; f = info['filters']
        if info['kind'] in ('POSITION', 'UV'): sc.cycles.samples = 1  # Blender adds these up over the samples
        if f:
            for k in ('emit', 'direct', 'indirect', 'color', 'diffuse', 'glossy', 'transmission'): setattr(b, 'use_pass_' + k, k.upper() in f)
        # The empty image node that receives the bake is no part of the scene.
        t = l.active_material.node_tree; s.dump(os.path.join(out, n + '.json'), {'bake': info}); bpy.ops.object.select_all(action='DESELECT')
        for o in src: o.select_set(True)
        l.select_set(True); bpy.context.view_layer.objects.active = l; w = time.time(); bpy.ops.object.bake(type=info['kind']); w = time.time() - w; s.save(os.path.join(out, n + '.f32'), s.pixels(im)); print('DONE', n, round(w, 2), flush=True)
run()
