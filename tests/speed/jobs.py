"""Typical agent jobs, timed. Runs unchanged in Blender and in Xen3D's shim: the same file is the speed contest.
  blender -b --factory-startup --python tests/speed/jobs.py -- out/speed_blender.json [job ...]
Each time is the best of up to 3 runs."""
import bpy, bmesh, sys, time, json, math, os
import numpy as np
a = sys.argv[sys.argv.index('--') + 1:]; out, only = a[0], a[1:]
R = {}
def best(name, make, run, n=3):
    if only and name not in only: return
    t = []
    for _ in range(n):
        clear(); s = make(); t0 = time.perf_counter(); r = run(s); t.append(time.perf_counter() - t0)
        if sum(t) > 20: break
    R[name] = {'seconds': min(t), 'fact': r}; print('JOB %-22s %9.4f s  %s' % (name, min(t), r), flush=True)
def clear():
    for c in (bpy.data.objects, bpy.data.meshes, bpy.data.materials):
        for x in list(c): c.remove(x)
def obj(me): o = bpy.data.objects.new('o', me); bpy.context.scene.collection.objects.link(o); return o
def sphere(seg, rings, r=1.0, at=(0, 0, 0)):
    u = np.arange(seg) * 2 * math.pi / seg; v = np.arange(1, rings) * math.pi / rings
    p = np.stack([np.outer(np.sin(v), np.cos(u)), np.outer(np.sin(v), np.sin(u)), np.outer(np.cos(v), np.ones(seg))], -1).reshape(-1, 3) * r
    p = np.vstack([p, [[0, 0, r], [0, 0, -r]]]) + np.array(at); n = len(p); f = []
    for i in range(rings - 2):
        for j in range(seg): k = (j + 1) % seg; f.append((i * seg + j, (i + 1) * seg + j, (i + 1) * seg + k, i * seg + k))
    f += [(n - 2, j, (j + 1) % seg) for j in range(seg)] + [(n - 1, (rings - 2) * seg + (j + 1) % seg, (rings - 2) * seg + j) for j in range(seg)]
    me = bpy.data.meshes.new('s'); me.from_pydata(p.tolist(), [], f); return obj(me)
def box(x, y, z, at=(0, 0, 0)):
    p = [(at[0] + x * i, at[1] + y * j, at[2] + z * k) for k in (-1, 1) for j in (-1, 1) for i in (-1, 1)]
    me = bpy.data.meshes.new('b'); me.from_pydata(p, [], [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)]); return obj(me)
def apply(o, kind, **kw):
    m = o.modifiers.new('m', kind)
    for k, v in kw.items(): setattr(m, k, v)
    e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); r = [len(e.vertices), len(e.polygons)]; o.modifiers.remove(m); return r
best('bool_spheres_65k', lambda: (sphere(256, 128), sphere(256, 128, 1, (.3, .2, .1))), lambda s: apply(s[0], 'BOOLEAN', object=s[1], operation='DIFFERENCE', solver='EXACT'))
def plate():
    o = box(1, 1, .05); bm = bmesh.new()
    for i in range(200):
        x, y = -.95 + 1.9 * (i % 20) / 19, -.9 + 1.8 * (i // 20) / 9; g = bmesh.ops.create_cone(bm, segments=24, radius1=.03, radius2=.03, depth=.3, cap_ends=True)
        bmesh.ops.translate(bm, vec=(x, y, 0), verts=g['verts'])
    me = bpy.data.meshes.new('c'); bm.to_mesh(me); bm.free(); return o, obj(me)
best('bool_200_holes', plate, lambda s: apply(s[0], 'BOOLEAN', object=s[1], operation='DIFFERENCE', solver='EXACT'))
best('bevel_holes', lambda: (lambda s: (s, apply(s[0], 'BOOLEAN', object=s[1], operation='DIFFERENCE', solver='EXACT')))(plate())[0], lambda s: (lambda m: apply(s[0], 'BEVEL', width=.002, segments=3, limit_method='ANGLE'))(s[0].modifiers.new('b', 'BOOLEAN').__setattr__('object', s[1])))
best('subsurf_3_from_8k', lambda: sphere(128, 64), lambda o: apply(o, 'SUBSURF', levels=3))
best('decimate_131k', lambda: sphere(512, 256), lambda o: apply(o, 'DECIMATE', ratio=.1))
def weld(o): bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bm.to_mesh(o.data); r = len(bm.verts); bm.free(); return r
best('bmesh_weld_131k', lambda: sphere(512, 256), weld)
def uvs(o):
    bpy.context.view_layer.objects.active = o; o.select_set(True); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.smart_project(island_margin=.003); bpy.ops.object.mode_set(mode='OBJECT'); return len(o.data.uv_layers)
best('smart_project_8k', lambda: sphere(128, 64), uvs)
def render(spp, size, denoise, gpu):
    def run(_):
        sc = bpy.context.scene; sc.render.engine = 'CYCLES'; pr = bpy.context.preferences.addons['cycles'].preferences
        if gpu:
            pr.compute_device_type = 'OPTIX'; pr.get_devices()
            for d in pr.devices: d.use = d.type == 'OPTIX'
        sc.cycles.device = 'GPU' if gpu else 'CPU'; sc.cycles.samples = spp; sc.cycles.use_denoising = denoise; sc.cycles.use_adaptive_sampling = False
        sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = size, int(size * .72), 100; sc.render.filepath = os.path.abspath(out) + '.%d_%d%s.png' % (size, spp, '' if gpu else '_cpu'); bpy.ops.render.render(write_still=True); return os.path.getsize(sc.render.filepath) > 1000
    return run
def studio():
    sc = bpy.context.scene; b = box(3, 3, .05, (0, 0, -1.05)); s = sphere(512, 256)
    for o, c, r, mt in ((b, (.3, .3, .32, 1), .6, 0), (s, (.8, .25, .08, 1), .25, 1)):
        m = bpy.data.materials.new('m'); m.use_nodes = True; p = m.node_tree.nodes['Principled BSDF']; p.inputs['Base Color'].default_value = c; p.inputs['Roughness'].default_value = r; p.inputs['Metallic'].default_value = mt; o.data.materials.append(m); o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons))
    for at, e in (((3, -3, 4), 400), ((-4, -2, 2), 150)):
        l = bpy.data.lights.new('l', 'AREA'); l.energy = e; l.size = 2; o = bpy.data.objects.new('l', l); sc.collection.objects.link(o); o.location = at; from mathutils import Vector; o.rotation_euler = (-Vector(at)).to_track_quat('-Z', 'Y').to_euler()
    c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(c); sc.camera = c; c.location = (0, -6, 2); c.rotation_euler = (math.radians(72), 0, 0); c.data.lens = 60
best('render_gpu_1600_96', studio, render(96, 1600, True, True), 2)
best('render_gpu_400_16', studio, render(16, 400, True, True), 2)
best('render_cpu_400_32', studio, render(32, 400, False, False), 1)
def parts():
    """A model of ten parts, each a smooth low shape with a detailed one (130k triangles, a worn material) above it, all on one sheet."""
    pairs = []; hi = bpy.data.materials.new('worn'); hi.use_nodes = True; t = hi.node_tree; b = t.nodes['Principled BSDF']; n = t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 6; r = t.nodes.new('ShaderNodeValToRGB'); r.color_ramp.elements[0].color = (.05, .12, .3, 1); r.color_ramp.elements[1].color = (.8, .6, .3, 1); g = t.nodes.new('ShaderNodeBump'); g.inputs['Strength'].default_value = .4; g.inputs['Distance'].default_value = .02
    for x, y in ((n.outputs[0], r.inputs[0]), (r.outputs[0], b.inputs['Base Color']), (n.outputs[0], b.inputs['Roughness']), (n.outputs[0], g.inputs['Height']), (g.outputs[0], b.inputs['Normal'])): t.links.new(x, y)
    lo = bpy.data.materials.new('low'); lo.use_nodes = True
    for i in range(10):
        at = np.array((i % 5 * 3., i // 5 * 3., 0)); h = sphere(512, 128, 1, at); c = np.empty(len(h.data.vertices) * 3); h.data.vertices.foreach_get('co', c); c = c.reshape(-1, 3) - at; c *= 1 + .03 * np.sin(c[:, :1] * (9 + i)) * np.sin(c[:, 1:2] * 11) * np.sin(c[:, 2:] * 8); h.data.vertices.foreach_set('co', (c + at).ravel())
        l = sphere(48, 24, 1, at); u = l.data.uv_layers.new(name='UVMap'); v = np.empty(len(l.data.vertices) * 3); l.data.vertices.foreach_get('co', v); v = v.reshape(-1, 3) - at; k = np.empty(len(l.data.loops), 'i4'); l.data.loops.foreach_get('vertex_index', k); n0 = np.empty(len(l.data.polygons), 'i4'); l.data.polygons.foreach_get('loop_start', n0); f = np.repeat(np.arange(len(n0)), np.diff(np.append(n0, len(k))))
        a = np.arctan2(v[k, 1], v[k, 0]) / (2 * math.pi) % 1; a += (a < .25) & (np.maximum.reduceat(a, n0)[f] > .75); w = np.stack([a, np.arccos(np.clip(v[k, 2], -1, 1)) / math.pi], 1); w = w * (.92, .96) + .02; w = (w + (i % 2, i // 2)) / (2, 5); u.data.foreach_set('uv', w.astype('f4').ravel())
        for o, m in ((h, hi), (l, lo)): o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons)); o.data.materials.append(m)
        pairs.append((h, l))
    l = bpy.data.lights.new('l', 'SUN'); l.energy = 3; l.angle = .3; o = bpy.data.objects.new('l', l); bpy.context.scene.collection.objects.link(o); o.rotation_euler = (.7, .4, 0); return pairs, lo
def bake(gpu, size, maps):
    def run(s):
        pairs, lo = s; sc = bpy.context.scene; sc.render.engine = 'CYCLES'; pr = bpy.context.preferences.addons['cycles'].preferences
        if gpu:
            pr.compute_device_type = 'OPTIX'; pr.get_devices()
            for d in pr.devices: d.use = d.type == 'OPTIX'
        sc.cycles.device = 'GPU' if gpu else 'CPU'; fact = []; t = lo.node_tree
        for kind, spp in maps:
            i = bpy.data.images.new(kind, size, size, float_buffer=True); i.colorspace_settings.name = 'Non-Color'; n = t.nodes.new('ShaderNodeTexImage'); n.image = i; t.nodes.active = n; sc.cycles.samples = spp
            for k, (h, l) in enumerate(pairs):
                for o, _ in pairs: o.hide_render = o != h
                for o in bpy.context.selected_objects: o.select_set(False)
                h.select_set(True); l.select_set(True); bpy.context.view_layer.objects.active = l; bpy.ops.object.bake(type=kind, use_selected_to_active=True, cage_extrusion=.1, max_ray_distance=.3, use_clear=k == 0, margin=8, **({'pass_filter': {'COLOR'}} if kind == 'DIFFUSE' else {}))
            p = np.empty(size * size * 4, 'f4'); i.pixels.foreach_get(p); fact.append([round(float(x), 3) for x in p.reshape(-1, 4)[:, :3].mean(0)]); i.filepath_raw = os.path.abspath(out) + '.%s.png' % kind; i.file_format = 'PNG'; i.save()
        return fact
    return run
MAPS = (('NORMAL', 16), ('AO', 64), ('DIFFUSE', 16), ('ROUGHNESS', 16))
best('bake_ten_parts', parts, bake(True, 2048, MAPS), 2)
best('bake_ten_parts_lit', parts, bake(True, 1024, (('COMBINED', 64),)), 2)
json.dump(R, open(out, 'w'), indent=1)
