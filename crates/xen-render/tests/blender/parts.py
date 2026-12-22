"""A made-up instrument of ten parts, each a detailed mesh baked to a simple one with its own extrusion and ray length, all into one
picture: base colour, occlusion/roughness/metal through emission, and normals. Times Blender's bakes and writes what `compare` needs.
blender -b --factory-startup --python parts.py -- <out> [samples] [CPU|GPU]     XEN_BAKE_SIZE: side of the picture (2048)"""
import bpy, math, os, sys, time
sys.dont_write_bytecode = True; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scenes as s
SIZE = int(os.environ.get('XEN_BAKE_SIZE', 2048))
PARTS = [  # name, primitive, settings, scale, place, bevel, extrusion, longest ray
    ('case', 'primitive_cylinder_add', dict(vertices=48, radius=1, depth=.4), (1, 1, 1), (0, 0, 0), .05, .06, .16), ('ring', 'primitive_torus_add', dict(major_segments=48, minor_segments=12, major_radius=.9, minor_radius=.08), (1, 1, 1), (0, 0, .22), 0, .03, .09),
    ('face', 'primitive_cylinder_add', dict(vertices=48, radius=.8, depth=.04), (1, 1, 1), (0, 0, .2), .01, .02, .06), ('hand_a', 'primitive_cube_add', dict(size=1), (.06, .6, .02), (0, .25, .26), .004, .012, .03), ('hand_b', 'primitive_cube_add', dict(size=1), (.4, .06, .02), (.16, 0, .29), .004, .012, .03),
    ('pin', 'primitive_cylinder_add', dict(vertices=24, radius=.05, depth=.14), (1, 1, 1), (0, 0, .28), .01, .015, .04), ('crown', 'primitive_cylinder_add', dict(vertices=24, radius=.12, depth=.2), (1, 1, 1), (1.12, 0, 0), .02, .03, .08), ('lug_a', 'primitive_cube_add', dict(size=1), (.7, .4, .2), (0, 1.1, 0), .04, .05, .14),
    ('lug_b', 'primitive_cube_add', dict(size=1), (.7, .4, .2), (0, -1.1, 0), .04, .05, .14), ('back', 'primitive_cylinder_add', dict(vertices=48, radius=.85, depth=.08), (1, 1, 1), (0, 0, -.23), .02, .03, .08)]
def worn(i):
    """Emission carries the map being baked: base colour or (occlusion, roughness, metal), as scripts do it."""
    m = s.mat('high%d' % i, (.6, .5, .4)); t = m.node_tree; b = s.surface(m); add = t.nodes.new; link = t.links.new
    c = add('ShaderNodeTexCoord'); n = add('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 6 + i; n.inputs['Detail'].default_value = 6; r = add('ShaderNodeValToRGB'); r.color_ramp.elements[0].color = (.12 + .05 * i, .1, .08, 1); r.color_ramp.elements[1].color = (.75, .6 - .03 * i, .35, 1)
    a = add('ShaderNodeAmbientOcclusion'); a.samples = 16; a.inputs['Distance'].default_value = .2; j = add('ShaderNodeCombineColor'); j.inputs[2].default_value = i % 2
    link(c.outputs['Object'], n.inputs['Vector']); link(n.outputs[0], r.inputs[0]); link(a.outputs[1], j.inputs[0]); link(n.outputs[0], j.inputs[1]); b.inputs['Emission Strength'].default_value = 1; return m, r.outputs[0], j.outputs[0]
def build():
    out = []
    for i, (name, kind, kw, scale, place, bevel, extrusion, ray) in enumerate(PARTS):
        m, base, orm = worn(i); lo = s.add(kind, s.mat('low%d' % i), location=place, **kw); lo.name = name; lo.scale = scale; bpy.ops.object.shade_auto_smooth(angle=.6); bpy.ops.object.convert(target='MESH')
        hi = s.add(kind, m, location=place, **kw); hi.name = name + '_high'; hi.scale = scale; bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
        if bevel: q = hi.modifiers.new('a', 'BEVEL'); q.width = bevel; q.segments = 4; q.limit_method = 'ANGLE'
        q = hi.modifiers.new('b', 'SUBSURF'); q.subdivision_type = 'SIMPLE'; q.levels = 4 if 'cube' in kind else 2; x = bpy.data.textures.new(name, 'CLOUDS'); x.noise_scale = .06; q = hi.modifiers.new('c', 'DISPLACE'); q.texture = x; q.strength = extrusion * .4; q.mid_level = .5
        bpy.context.view_layer.objects.active = hi
        for q in 'abc':
            if q in hi.modifiers: bpy.ops.object.modifier_apply(modifier=q)
        bpy.ops.object.shade_smooth(); uv = lo.data.uv_layers[0].data
        for l in uv: l.uv = ((i % 4 + .04 + .92 * l.uv[0]) / 4, (i // 4 + .04 + .92 * l.uv[1]) / 3)
        out.append((lo, hi, m, base, orm, extrusion, ray))
    return out
def run():
    a = sys.argv[sys.argv.index('--') + 1:]; out = a[0]; samples = int(a[1]) if len(a) > 1 else 16; dev = a[2] if len(a) > 2 else 'CPU'; os.makedirs(out, exist_ok=True); sc = s.start(dev, samples); s.world((.5, .5, .5)); parts = build(); b = sc.render.bake; b.use_selected_to_active = True; b.margin = 8
    print('FACES', sum(len(p[1].data.polygons) for p in parts), 'low', sum(len(p[0].data.polygons) for p in parts), flush=True); total = 0
    for k, kind in (('p_base', 'EMIT'), ('p_orm', 'EMIT'), ('p_normal', 'NORMAL')):
        im = bpy.data.images.new(k, SIZE, SIZE, float_buffer=True, alpha=True); im.colorspace_settings.name = 'Non-Color'
        for p in parts: p[2].node_tree.links.new(p[3] if k == 'p_base' else p[4], s.surface(p[2]).inputs['Emission Color'])
        s.dump(os.path.join(out, k + '.json'), {'bake': dict(kind=kind, size=SIZE, active=parts[0][0].name, selected=[parts[0][1].name], cage=None, parts=[dict(active=p[0].name, selected=[p[1].name], extrusion=p[5], ray=p[6]) for p in parts])}); w = time.time()
        for i, p in enumerate(parts):
            for q in parts: q[0].hide_render = q[1].hide_render = q is not p
            t = p[0].active_material.node_tree; n = t.nodes.get('target') or t.nodes.new('ShaderNodeTexImage'); n.name = 'target'; n.image = im; t.nodes.active = n; bpy.ops.object.select_all(action='DESELECT'); p[1].select_set(True); p[0].select_set(True); bpy.context.view_layer.objects.active = p[0]
            b.cage_extrusion = p[5]; b.max_ray_distance = p[6]; b.use_clear = i == 0; bpy.ops.object.bake(type=kind)
        w = time.time() - w; total += w; print('DONE', k, round(w, 2), flush=True); s.save(os.path.join(out, k + '.f32'), s.pixels(im))
        for p in parts: p[0].hide_render = p[1].hide_render = False
        for p in parts: p[0].active_material.node_tree.nodes.remove(p[0].active_material.node_tree.nodes['target'])
    print('DONE total', round(total, 2), flush=True)
run()
