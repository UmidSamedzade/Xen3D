"""Builds small test scenes, renders them with Cycles and writes each as <out>/<name>.json (the scene) and <out>/<name>.f32 (linear pixels,
RGBA, bottom to top) for examples/render_compare.rs.
blender -b --factory-startup --python scenes.py -- <out> [samples] [CPU|GPU] [name ...]"""
import bpy, json, math, os, sys, time
import numpy as np
from mathutils import Matrix, Vector

SCENES = {}
def scene(f): SCENES[f.__name__] = f; return f

# ---- writing a scene down ----
def value(v):
    if isinstance(v, (bool, int, float, str)): return v
    if isinstance(v, set): return sorted(v)
    if hasattr(v, '__len__'): return [value(x) for x in v]
    return None
def props(o, skip=()):
    r = {}
    for p in o.bl_rna.properties:
        if p.identifier in skip or p.type in ('POINTER', 'COLLECTION') or p.identifier.startswith(('bl_', 'rna')): continue
        try: v = value(getattr(o, p.identifier))
        except Exception: continue
        if v is not None: r[p.identifier] = v
    return r
NODE_SKIP = ('name', 'label', 'location', 'width', 'height', 'dimensions', 'select', 'parent', 'color', 'use_custom_color', 'hide', 'show_options', 'show_preview', 'show_texture', 'type', 'location_absolute', 'warning_propagation', 'mute')
def tree(t, images):
    nodes = []
    for n in t.nodes:
        d = {'name': n.name, 'idname': n.bl_idname, 'mute': n.mute, 'props': props(n, NODE_SKIP), 'inputs': [value(s.default_value) if hasattr(s, 'default_value') else None for s in n.inputs]}
        if getattr(n, 'image', None):
            if n.image.name not in [i['name'] for i in images]:
                images.append({'name': n.image.name, 'size': list(n.image.size), 'colorspace': n.image.colorspace_settings.name, 'float': n.image.is_float, 'pixels': [round(float(x), 6) for x in pixels(n.image)]})
            d['image'] = [i['name'] for i in images].index(n.image.name)
        if hasattr(n, 'color_ramp'): d['ramp'] = {'interpolation': n.color_ramp.interpolation, 'color_mode': n.color_ramp.color_mode, 'hue': n.color_ramp.hue_interpolation, 'stops': [[e.position, list(e.color)] for e in n.color_ramp.elements]}
        nodes.append(d)
    ix = lambda c, s: [x.as_pointer() for x in c].index(s.as_pointer())
    return {'nodes': nodes, 'links': [[l.from_node.name, ix(l.from_node.outputs, l.from_socket), l.to_node.name, ix(l.to_node.inputs, l.to_socket)] for l in t.links]}
def dump(path, extra={}):
    sc = bpy.context.scene; bpy.context.view_layer.update(); images = []; mats = list(bpy.data.materials)
    d = {'settings': {'RenderSettings': props(sc.render), 'CyclesRenderSettings': props(sc.cycles), 'BakeSettings': props(sc.render.bake)}, 'materials': [{'name': m.name, 'props': props(m), 'tree': tree(m.node_tree, images) if m.node_tree else None} for m in mats], 'objects': [], 'camera': sc.camera.name if sc.camera else None, **extra}
    if sc.world: d['world'] = tree(sc.world.node_tree, images); d['world_visibility'] = {k: getattr(sc.world.cycles_visibility, k) for k in ('camera', 'diffuse', 'glossy', 'transmission', 'scatter')}
    for o in sc.objects:
        e = {'name': o.name, 'type': o.type, 'matrix': [list(r) for r in o.matrix_world], 'props': props(o), 'materials': [mats.index(s.material) if s.material else None for s in o.material_slots]}
        if o.type == 'MESH':
            m = o.data; e['mesh'] = {'positions': [list(v.co) for v in m.vertices], 'faces': [list(p.vertices) for p in m.polygons], 'sharp': [not p.use_smooth for p in m.polygons], 'sharp_edges': [list(x.vertices) for x in m.edges if x.use_edge_sharp], 'material_index': [p.material_index for p in m.polygons], 'uv': {u.name: [list(x.uv) for x in u.data] for u in m.uv_layers}}
        elif o.type == 'LIGHT': e['light'] = {'kind': o.data.type, 'props': props(o.data), 'tree': tree(o.data.node_tree, images) if o.data.use_nodes and o.data.node_tree else None}
        elif o.type == 'CAMERA': f = o.data.dof; e['camera'] = {'props': props(o.data), 'dof': props(f), 'focus': f.focus_distance if f.use_dof else None}
        elif o.type == 'CURVES': c = o.data; e['strands'] = {'offsets': [s.first_point_index for s in c.curves] + [len(c.points)], 'points': [list(p.position) for p in c.points], 'radii': [p.radius for p in c.points]}
        d['objects'].append(e)
    d['images'] = images
    with open(path, 'w') as f: json.dump(d, f)
def save(path, px): px.astype('<f4').tofile(path)
def pixels(im): a = np.empty(len(im.pixels), np.float32); im.pixels.foreach_get(a); return a

# ---- building ----
def surface(m): return next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
def mat(name='m', color=(.8, .8, .8), **kw):
    """A Principled material; keywords set its inputs (_ for space)."""
    m = bpy.data.materials.new(name); m.use_nodes = True; b = surface(m); b.inputs['Base Color'].default_value = (*color, 1); b.inputs['Roughness'].default_value = 0.9; b.inputs['Specular IOR Level'].default_value = 0.0
    for k, v in kw.items(): b.inputs[k.replace('_', ' ')].default_value = v
    return m
def node_mat(kind, name='m', settings={}, **kw):
    m = bpy.data.materials.new(name); m.use_nodes = True; t = m.node_tree; t.nodes.clear(); o = t.nodes.new('ShaderNodeOutputMaterial'); n = t.nodes.new(kind)
    for k, v in settings.items(): setattr(n, k, v)
    for k, v in kw.items(): n.inputs[k.replace('_', ' ')].default_value = v
    t.links.new(n.outputs[0], o.inputs[0]); return m
def add(op, m=None, smooth=False, **kw):
    getattr(bpy.ops.mesh, op)(**kw); o = bpy.context.object
    if m: o.data.materials.append(m)
    if smooth: bpy.ops.object.shade_smooth()
    return o
def link(name, d, loc=(0, 0, 0)): o = bpy.data.objects.new(name, d); bpy.context.collection.objects.link(o); o.location = loc; return o
def light(kind, loc, **kw):
    o = link(kind, bpy.data.lights.new(kind, kind), loc)
    for k, v in kw.items(): setattr(o if k.startswith('visible_') else o.data, k, v)
    return o
def aim(o, at): o.rotation_euler = (Vector(at) - o.location).to_track_quat('-Z', 'Y').to_euler(); return o
def camera(loc=(3.2, -4.2, 2.8), at=(0, 0, .5), **kw):
    o = aim(link('cam', bpy.data.cameras.new('cam'), loc), at); bpy.context.scene.camera = o; d = o.data
    for k, v in kw.items(): setattr(d.dof if k.startswith(('aperture', 'use_dof', 'focus')) else d, k, v)
    return o
def world(color=(0, 0, 0), strength=1.0):
    w = bpy.data.worlds.new('w'); bpy.context.scene.world = w; w.use_nodes = True; b = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND'); b.inputs[0].default_value = (*color, 1); b.inputs[1].default_value = strength; return w
def base(floor=None, box=None, ball=None):
    add('primitive_plane_add', floor or mat('floor', (.7, .7, .7)), size=8); c = add('primitive_cube_add', box or mat('box', (.8, .2, .1)), size=1, location=(-.8, .3, .5), rotation=(0, 0, .5))
    return c, add('primitive_uv_sphere_add', ball or mat('ball', (.1, .35, .8)), True, radius=.6, location=(.7, -.1, .6), segments=48, ring_count=24)
def cfg(**kw):
    s = bpy.context.scene
    for k, v in kw.items(): setattr(s.cycles if hasattr(s.cycles, k) else s.render, k, v)
def dark(*a, **kw): base(*a, **kw); camera(); world()
def key(energy=150, size=1): return aim(light('AREA', (1.5, -1.5, 3), energy=energy, size=size), (0, 0, 0))
def lit(*a, **kw): r = base(*a, **kw); world((.3, .3, .35)); key(); return r

# ---- lights ----
@scene
def area_square(): dark(); key(200)
@scene
def area_rect_spread(): dark(); aim(light('AREA', (1.5, -1.5, 3), energy=200, shape='RECTANGLE', size=1.4, size_y=.4, spread=math.radians(70)), (0, 0, 0))
@scene
def area_disk(): dark(); aim(light('AREA', (1.5, -1.5, 3), energy=200, shape='DISK', size=1.2), (0, 0, 0))
@scene
def area_ellipse_spread(): dark(); aim(light('AREA', (1.5, -1.5, 3), energy=200, shape='ELLIPSE', size=1.4, size_y=.6, spread=math.radians(40)), (0, 0, 0)).scale = (1.3, .8, 1)
@scene
def sun(): dark(); aim(light('SUN', (2, -1, 3), energy=3, angle=.15), (0, 0, 0))
@scene
def sun_sharp(): dark(); aim(light('SUN', (2, -1, 3), energy=3, angle=0), (0, 0, 0))
@scene
def point(): dark(); light('POINT', (.2, -1.2, 2.2), energy=150, shadow_soft_size=.25)
@scene
def point_zero(): dark(); light('POINT', (.2, -1.2, 2.2), energy=150, shadow_soft_size=0)
@scene
def point_ball(): dark(); light('POINT', (.2, -1.2, 1.7), energy=150, shadow_soft_size=.35, use_soft_falloff=False)
@scene
def spot(): dark(); aim(light('SPOT', (1.8, -1.5, 3), energy=500, spot_size=math.radians(50), spot_blend=.4, shadow_soft_size=.1), (0, 0, .3))
@scene
def spot_ball(): dark(); aim(light('SPOT', (1.8, -1.5, 3), energy=500, spot_size=math.radians(60), spot_blend=.15, shadow_soft_size=.3, use_soft_falloff=False), (0, 0, .3)).scale = (1, .5, 1)
@scene
def light_options():
    dark(); aim(light('AREA', (-2, -1.5, 2), energy=40, size=.7, use_temperature=True, temperature=3200, exposure=1.0, color=(.7, 1, .8)), (0, 0, 0)); light('POINT', (.2, -1.2, 2.2), energy=60, shadow_soft_size=.1, use_shadow=False)
    aim(light('AREA', (2, 2, 2), energy=8, size=.7, normalize=False), (0, 0, 0)); light('POINT', (2, 0, 1), energy=1, shadow_soft_size=.2, normalize=False); aim(light('SUN', (0, 0, 4), energy=2, angle=.4, normalize=False), (1, 1, 0))
@scene
def light_hidden():
    base(floor=mat('f', (.8, .8, .8), Metallic=1.0, Roughness=.2)); camera(); world((.05, .05, .05)); aim(light('AREA', (-1.5, 2, 1.8), energy=80, size=1, visible_glossy=False), (0, 0, .5))
    aim(light('AREA', (1.5, 2, 1.8), energy=80, size=1, visible_camera=False), (0, 0, .5)); aim(light('AREA', (0, -2, 2.5), energy=50, size=.6, visible_diffuse=False), (0, 0, .5))
@scene
def many_lights():
    dark()
    for i in range(24): a = i * .9; light('POINT', (2.4 * math.cos(a), 2.4 * math.sin(a), .4 + .1 * (i % 9)), energy=6 + 4 * (i % 3), shadow_soft_size=.04, color=[(1, .4, .3), (.4, 1, .4), (.4, .5, 1)][i % 3])
@scene
def glow(): dark(ball=mat('g', (0, 0, 0), Emission_Color=(1, .6, .3, 1), Emission_Strength=6.0)); add('primitive_plane_add', node_mat('ShaderNodeEmission', Color=(.4, .6, 1, 1), Strength=15.0), size=.5, location=(-1.2, -1.2, 2), rotation=(.5, -.4, 0))
@scene
def light_nodes():
    dark(); o = aim(light('SPOT', (1.8, -1.5, 3), energy=300, spot_size=1.2, shadow_soft_size=.05), (0, 0, .3)); o.data.use_nodes = True; t = o.data.node_tree; e = next(n for n in t.nodes if n.type == 'EMISSION')
    f = t.nodes.new('ShaderNodeLightFalloff'); f.inputs[0].default_value = 1.5; f.inputs[1].default_value = .5; t.links.new(f.outputs['Linear'], e.inputs[1]); e.inputs[0].default_value = (1, .7, .4, 1)
# ---- world ----
@scene
def world_plain(): base(); camera(); world((.4, .6, 1), 1.2)
def env(sun=True):
    im = bpy.data.images.new('env', 64, 32, float_buffer=True); a = np.zeros((32, 64, 4), np.float32); y, x = np.mgrid[0:32, 0:64]; a[..., 0] = .2 + .3 * (y / 31); a[..., 1] = .25 + .4 * (y / 31); a[..., 2] = .3 + .7 * (y / 31); a[..., 3] = 1
    if sun: a[22:24, 40:43, :3] = (300, 260, 200)
    im.pixels.foreach_set(a.ravel()); im.update(); t = world().node_tree; n = t.nodes.new('ShaderNodeTexEnvironment'); n.image = im; t.links.new(n.outputs[0], next(x for x in t.nodes if x.type == 'BACKGROUND').inputs[0])
@scene
def world_image(): base(); camera(); env()
@scene
def world_sky():
    base(); camera(); t = world(strength=.1).node_tree; n = t.nodes.new('ShaderNodeTexSky'); n.sun_elevation = .5; n.sun_rotation = 2; t.links.new(n.outputs[0], next(x for x in t.nodes if x.type == 'BACKGROUND').inputs[0])
# ---- cameras ----
@scene
def cam_ortho(): lit(); camera(type='ORTHO', ortho_scale=4.5, shift_x=.05)
@scene
def cam_shift(): lit(); camera(lens=35, shift_x=.12, shift_y=-.08, sensor_fit='VERTICAL', sensor_height=20)
@scene
def cam_clip(): lit(); camera(clip_start=4.9, clip_end=6.0)
def pano(kind, **kw): lit(); camera((0, -1.6, 1), (0, 0, .7), type='PANO', panorama_type=kind, **kw)
@scene
def cam_equirect(): pano('EQUIRECTANGULAR')
@scene
def cam_fisheye(): pano('FISHEYE_EQUIDISTANT', fisheye_fov=3.0)
@scene
def cam_equisolid(): pano('FISHEYE_EQUISOLID', fisheye_lens=10.5, fisheye_fov=3.14)
@scene
def cam_mirrorball(): pano('MIRRORBALL')
@scene
def cam_cylinder(): pano('CENTRAL_CYLINDRICAL')
@scene
def cam_cubemap(): pano('EQUIANGULAR_CUBEMAP_FACE')
@scene
def cam_polynomial(): pano('FISHEYE_LENS_POLYNOMIAL')
@scene
def dof(): lit(); add('primitive_uv_sphere_add', node_mat('ShaderNodeEmission', Strength=40.0), radius=.03, location=(-1.5, 2.5, 1.2)); camera(use_dof=True, focus_distance=4.6, aperture_fstop=.12, aperture_blades=5, aperture_rotation=.4, aperture_ratio=1.5)
@scene
def dof_round(): lit(); camera(use_dof=True, focus_distance=6.0, aperture_fstop=.2)
# ---- materials ----
def checker():
    m = mat('floor'); t = m.node_tree; n = t.nodes.new('ShaderNodeTexChecker'); n.inputs['Scale'].default_value = 16; n.inputs[1].default_value = (.8, .8, .8, 1); n.inputs[2].default_value = (.2, .25, .3, 1)
    c = t.nodes.new('ShaderNodeTexCoord'); t.links.new(c.outputs['UV'], n.inputs[0]); t.links.new(n.outputs[0], surface(m).inputs[0]); return m
def shown(ball, box=None):
    # Off the floor: with two faces in one plane it is chance which a ray meets first.
    lit(ball=ball, box=box, floor=checker())[0].location.z += .01; camera()
@scene
def metal(): shown(mat('a', (.9, .7, .4), Metallic=1.0, Roughness=.25), mat('b', (.8, .8, .8), Metallic=1.0, Roughness=.0))
@scene
def plastic(): shown(mat('a', (.1, .4, .8), Roughness=.3, Specular_IOR_Level=.5), mat('b', (.7, .1, .1), Roughness=.6, Specular_IOR_Level=.5, Coat_Weight=1.0, Coat_Roughness=.05))
@scene
def glass(): shown(node_mat('ShaderNodeBsdfGlass', 'g', Roughness=0.0, IOR=1.45), node_mat('ShaderNodeBsdfGlass', 'r', Roughness=.3, IOR=1.3, Color=(.6, .9, .7, 1)))
@scene
def sss(): shown(mat('s', (.8, .4, .3), Subsurface_Weight=1.0, Subsurface_Scale=.2, Roughness=1.0), mat('t', (.9, .9, .9), Subsurface_Weight=.6, Subsurface_Scale=.05))
def sss_kind(k): shown(node_mat('ShaderNodeSubsurfaceScattering', 's', dict(falloff=k), Scale=.15, Color=(.8, .5, .4, 1)), node_mat('ShaderNodeSubsurfaceScattering', 't', dict(falloff=k), Scale=.03, Color=(.4, .8, .5, 1)))
@scene
def sss_burley(): sss_kind('BURLEY')
@scene
def sss_skin(): sss_kind('RANDOM_WALK_SKIN')
@scene
def translucent(): shown(node_mat('ShaderNodeBsdfTranslucent', 't', Color=(.8, .5, .2, 1)), node_mat('ShaderNodeBsdfDiffuse', 'd', Roughness=1.0, Color=(.8, .5, .2, 1)))
@scene
def cutout():
    m = mat('a', (.2, .7, .2), Alpha=.4); shown(m, node_mat('ShaderNodeBsdfTransparent', 't', Color=(.9, .4, .4, 1)))
    for i in range(5): add('primitive_plane_add', m, size=.8, location=(0, -1.2, .5 + .2 * i))
@scene
def bump():
    m = mat('b', (.6, .6, .6), Roughness=.4, Specular_IOR_Level=.5); t = m.node_tree; n = t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 6; b = t.nodes.new('ShaderNodeBump'); b.inputs['Distance'].default_value = .1
    t.links.new(n.outputs[0], b.inputs['Height']); t.links.new(b.outputs[0], surface(m).inputs['Normal']); shown(m)
def from_node(kind, out, settings={}, **kw):
    m = node_mat('ShaderNodeEmission', 'n'); t = m.node_tree; n = t.nodes.new(kind)
    for k, v in settings.items(): setattr(n, k, v)
    for k, v in kw.items(): n.inputs[k.replace('_', ' ')].default_value = v
    t.links.new(n.outputs[out], next(x for x in t.nodes if x.type == 'EMISSION').inputs[0]); return m
@scene
def ao_node(): dark(from_node('ShaderNodeAmbientOcclusion', 'Color', dict(samples=8), Distance=1.0), from_node('ShaderNodeAmbientOcclusion', 'Color', dict(samples=8, only_local=True, inside=True), Distance=.4), mat('x'))
@scene
def bevel_node():
    m = mat('b', (.6, .6, .6), Roughness=.3, Metallic=1.0); t = m.node_tree; n = t.nodes.new('ShaderNodeBevel'); n.samples = 8; n.inputs[0].default_value = .08; t.links.new(n.outputs[0], surface(m).inputs['Normal']); shown(m, m)
def strands(material):
    c = bpy.data.hair_curves.new('h'); n = 60; c.add_curves([6] * n)
    for i in range(n):
        a = i / n * 6.283
        for j in range(6): p = c.points[i * 6 + j]; r = .5 + .12 * j; p.position = (r * math.cos(a + .05 * j * j), r * math.sin(a + .05 * j * j), .1 + .25 * j - .03 * j * j); p.radius = .02 * (1 - j / 6)
    link('h', c); c.materials.append(material); add('primitive_plane_add', mat('f'), size=8); camera((2.2, -3, 2), (0, 0, .5)); world((.3, .3, .35)); key()
@scene
def hair(): strands(mat('h', (.5, .3, .15), Roughness=.5))
@scene
def hair_reflection(): strands(node_mat('ShaderNodeBsdfHair', 'h', dict(component='Reflection'), Color=(.8, .5, .3, 1), Offset=.1, RoughnessU=.2, RoughnessV=.6))
@scene
def hair_transmission(): strands(node_mat('ShaderNodeBsdfHair', 'h', dict(component='Transmission'), Color=(.8, .5, .3, 1), Offset=.1, RoughnessU=.2, RoughnessV=.6))
@scene
def hair_chiang(): strands(node_mat('ShaderNodeBsdfHairPrincipled', 'h', dict(model='CHIANG', parametrization='COLOR'), Color=(.6, .35, .15, 1), Roughness=.3, Radial_Roughness=.4))
@scene
def hair_melanin(): strands(node_mat('ShaderNodeBsdfHairPrincipled', 'h', dict(model='CHIANG', parametrization='MELANIN'), Melanin=.4, Melanin_Redness=.7, Roughness=.2, Coat=.3))
@scene
def hair_huang(): strands(node_mat('ShaderNodeBsdfHairPrincipled', 'h', dict(model='HUANG', parametrization='COLOR'), Color=(.6, .35, .15, 1), Roughness=.3, Aspect_Ratio=.7))
# ---- film and shading rules ----
@scene
def terminator():
    add('primitive_plane_add', mat('f'), size=8); m = mat('s')
    for i, (s, r) in enumerate(((8, 4), (16, 8), (32, 16))): add('primitive_uv_sphere_add', m, True, radius=.6, segments=s, ring_count=r, location=(-1.4 + 1.4 * i, 0, .6))
    camera(); world(); aim(light('SUN', (3, -.6, .8), energy=3, angle=.01), (0, 0, 0))
@scene
def film_holdout(): lit()[0].is_holdout = True; camera(); cfg(film_transparent=True)
@scene
def catcher(): lit(); bpy.data.objects['Plane'].is_shadow_catcher = True; camera(); cfg(film_transparent=True)
@scene
def catcher_sky(): base(); bpy.data.objects['Plane'].is_shadow_catcher = True; camera(); env(False); key()
@scene
def ray_visibility(): c, s = lit(floor=mat('f', (.8, .8, .8), Metallic=1.0, Roughness=.1)); c.location.z += .01; c.visible_camera = False; s.visible_shadow = False; s.visible_glossy = False; camera()
@scene
def clamped(): shown(mat('a', (.9, .9, .9), Metallic=1.0, Roughness=.1)); env(); cfg(sample_clamp_direct=2.0, sample_clamp_indirect=.5)
@scene
def glass_film():
    shown(node_mat('ShaderNodeBsdfGlass', 'g', Roughness=0.0, IOR=1.45), node_mat('ShaderNodeBsdfGlass', 'r', Roughness=.3, IOR=1.3, Color=(.6, .9, .7, 1))); bpy.data.objects.remove(bpy.data.objects['Plane']); cfg(film_transparent=True, film_transparent_glass=True, film_transparent_roughness=.1)
def seen(**kw):
    shown(mat('a', (.9, .9, .9), Metallic=1.0, Roughness=.1), node_mat('ShaderNodeBsdfGlass', 'g', Roughness=0.0)); v = bpy.context.scene.world.cycles_visibility
    for k, x in kw.items(): setattr(v, k, x)
@scene
def world_no_camera(): seen(camera=False)
@scene
def world_no_diffuse(): seen(diffuse=False)
@scene
def world_no_glossy(): seen(glossy=False)
@scene
def world_no_transmission(): seen(transmission=False); env()
@scene
def filter_glossy(): shown(mat('a', (.9, .7, .4), Metallic=1.0, Roughness=.1), mat('b', (.8, .8, .8), Metallic=1.0, Roughness=.0)); cfg(blur_glossy=3.0)
@scene
def bounces(): shown(mat('a', (.9, .9, .9), Metallic=1.0, Roughness=.1), node_mat('ShaderNodeBsdfGlass', 'g', Roughness=0.0)); cfg(max_bounces=3, diffuse_bounces=1, glossy_bounces=1, transmission_bounces=2)
@scene
def millimetres():
    """The same objects a thousand times smaller: half a millimetre high."""
    lit(); camera(clip_start=1e-6); bpy.context.view_layer.update()
    for o in bpy.context.scene.objects: o.matrix_world = Matrix.Scale(1e-3, 4) @ o.matrix_world
@scene
def furnace(): add('primitive_uv_sphere_add', mat('w', (1, 1, 1), Metallic=1.0, Roughness=.5), True, radius=1); add('primitive_cube_add', mat('d', (1, 1, 1), Roughness=.5), size=1, location=(1.8, 1, 0)); camera(at=(0, 0, 0)); world((.5, .5, .5)); cfg(max_bounces=64, diffuse_bounces=64, glossy_bounces=64)
@scene
def skin(): shown(mat('s', (.8, .5, .4), Subsurface_Weight=.5, Subsurface_Scale=.1, Roughness=.4, Specular_IOR_Level=.5), mat('t', (.9, .9, .9), Subsurface_Weight=.5, Subsurface_Scale=.3, Roughness=.6, Specular_IOR_Level=.5)); world((.5, .5, .5))
@scene
def speed(): shown(mat('a', (.1, .4, .8), Roughness=.3, Specular_IOR_Level=.5), mat('b', (.9, .7, .4), Metallic=1.0, Roughness=.25)); cfg(resolution_x=400, resolution_y=288)

def start(dev, samples):
    bpy.ops.wm.read_homefile(use_empty=True, use_factory_startup=True); sc = bpy.context.scene; sc.render.engine = 'CYCLES'; c = sc.cycles; c.samples = samples; c.use_adaptive_sampling = False; c.use_denoising = False; c.sample_clamp_indirect = 0; c.blur_glossy = 0; c.device = dev
    if dev == 'GPU':
        p = bpy.context.preferences.addons['cycles'].preferences
        for k in ('OPTIX', 'CUDA'):
            try: p.compute_device_type = k; break
            except TypeError: pass
        p.get_devices()
        for d in p.devices: d.use = d.type == p.compute_device_type
    sc.render.resolution_x = 240; sc.render.resolution_y = 176; sc.render.resolution_percentage = 100; sc.view_settings.view_transform = 'Raw'; return sc
def run():
    a = sys.argv[sys.argv.index('--') + 1:]; out = a[0]; samples = int(a[1]) if len(a) > 1 else 4096; dev = a[2] if len(a) > 2 else 'GPU'; os.makedirs(out, exist_ok=True)
    for n in a[3:] or [n for n in SCENES if n != 'speed']:
        sc = start(dev, samples); SCENES[n](); f = sc.render.image_settings; f.file_format = 'OPEN_EXR'; f.color_depth = '32'; f.color_mode = 'RGBA'; dump(os.path.join(out, n + '.json')); sc.render.filepath = os.path.join(out, n + '.exr')
        t = time.time(); bpy.ops.render.render(write_still=True); t = time.time() - t; im = bpy.data.images.load(sc.render.filepath); save(os.path.join(out, n + '.f32'), pixels(im)); os.remove(sc.render.filepath); print('DONE', n, round(t, 2), flush=True)
if __name__ == '__main__': run()
