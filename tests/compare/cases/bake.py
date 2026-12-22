"""High to low bakes as asset scripts do them, one image a map, read back as pixels."""
import bpy, math, os
import numpy as np
import kit as K


def share(o):
    """Bakes are judged on the very mesh Blender made, in triangles, so that a boolean's face layout and the splitting of polygons do not count here."""
    f = os.path.join(os.path.dirname(K.OUT), 'blender', 'high.npz')
    if not K.XEN: o.data.calc_loop_triangles(); np.savez(f, co=[v.co[:] for v in o.data.vertices], t=[t.vertices[:] for t in o.data.loop_triangles])
    d = np.load(f); me = bpy.data.meshes.new('high'); me.from_pydata(d['co'].tolist(), [], d['t'].tolist()); o.data = me
def pair():
    """A chamfered plate with a rounded pad and a groove, and its plain box."""
    h = K.box('high', (2, 1.4, .3)); K.mod(h, 'BOOLEAN', object=K.uv_sphere('pad', .35, 48, 24, (-.5, 0, .15)), operation='UNION'); K.mod(h, 'BOOLEAN', name='groove', object=K.box('g', (.15, 1.6, .1), (.4, 0, .15)), operation='DIFFERENCE'); K.mod(h, 'BEVEL', width=.03, segments=3, limit_method='ANGLE'); K.apply_all(h); share(h); h.data.polygons.foreach_set('use_smooth', [True] * len(h.data.polygons)); h.data.set_sharp_from_angle(angle=math.radians(40)); m = K.mat('hi', Base_Color=(.2, .5, .8), Roughness=.35); K.paint(h, m)
    for n in ('pad', 'g'): bpy.data.objects[n].hide_render = True; bpy.data.objects[n].hide_set(True)
    l = K.box('low', (2, 1.4, .3)); u = l.data.uv_layers.new(name='UVMap'); a = []
    for p in range(6): x, y = p % 3 / 3, p // 3 / 2; a += [x + .02, y + .02, x + .31, y + .02, x + .31, y + .48, x + .02, y + .48]
    u.data.foreach_set('uv', np.array(a, np.float32)); l.data.polygons.foreach_set('use_smooth', [True] * 6); l.data.materials.append(K.mat('lo')); return h, l
def bake(name, kind, h, l, size=192, spp=16, judge=None, space='Non-Color', **kw):
    i = bpy.data.images.new(name, size, size, float_buffer=True); i.colorspace_settings.name = space; t = l.data.materials[0].node_tree; n = t.nodes.new('ShaderNodeTexImage'); n.image = i; t.nodes.active = n; n.select = True; sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = spp; sc.cycles.device = 'CPU'; K.only(*([h, l] if h else [l]))
    bpy.ops.object.bake(type=kind, use_selected_to_active=bool(h), margin=4, **kw); p = np.empty(size * size * 4, np.float32); i.pixels.foreach_get(p); p = p.reshape(size, size, 4)[..., :3].astype(float); K.known(name + '.finite', bool(np.isfinite(p).all()), True, 0); return p
def inside(size): y, x = np.mgrid[0:size, 0:size]; fx, fy = (x + .5) / size * 3 % 1 / 3, (y + .5) / size * 2 % 1 / 2; return (fx > .03) & (fx < .30) & (fy > .03) & (fy < .47)
def keep(name, p): np.save(K.OUT + f'/{name}.npy', p.astype(np.float32))
def normals(name, p):  # inside the islands; margins have a case of their own
    m = inside(len(p)); n = p[m] * 2 - 1; n /= np.maximum(np.linalg.norm(n, axis=1), 1e-6)[:, None]; keep(name, p); K.fact(name + '.mean', n.mean(0), .004, abs=True); q = np.where(m[..., None], p, 0); K.fact(name + '.blocks', q.reshape(16, 12, 16, 12, 3).mean((1, 3)).ravel(), .03, abs=True); return n

@K.case
def normal_extrusion(): h, l = pair(); normals('normal', bake('normal', 'NORMAL', h, l, cage_extrusion=.2, max_ray_distance=.5))
@K.case
def normal_cage():
    h, l = pair(); c = K.box('cage', (2.3, 1.7, .9)); c.hide_render = True; normals('normal', bake('normal', 'NORMAL', h, l, use_cage=True, cage_object='cage'))
@K.case
def normal_object_and_flip(): h, l = pair(); normals('object', bake('object', 'NORMAL', h, l, cage_extrusion=.2, normal_space='OBJECT')); normals('dx', bake('dx', 'NORMAL', h, l, cage_extrusion=.2, normal_g='NEG_Y'))
@K.case
def emit_colour():
    h, l = pair(); m = h.data.materials[0]; t = m.node_tree; e = t.nodes.new('ShaderNodeEmission'); c = t.nodes.new('ShaderNodeTexCoord'); t.links.new(c.outputs['Object'], e.inputs[0]); t.links.new(e.outputs[0], next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL').inputs[0]); p = bake('emit', 'EMIT', h, l, cage_extrusion=.2) * inside(192)[..., None]; keep('emit', p); K.fact('emit.blocks', p.reshape(16, 12, 16, 12, 3).mean((1, 3)).ravel(), .01, abs=True)
@K.case
def emit_ao():
    h, l = pair(); m = h.data.materials[0]; t = m.node_tree; e = t.nodes.new('ShaderNodeEmission'); a = t.nodes.new('ShaderNodeAmbientOcclusion'); a.samples = 16; a.inputs['Distance'].default_value = .3; t.links.new(a.outputs['AO'], e.inputs[0]); t.links.new(e.outputs[0], next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL').inputs[0]); p = bake('ao', 'EMIT', h, l, cage_extrusion=.2, spp=64) * inside(192)[..., None]; keep('ao', p); K.fact('ao.blocks', p.reshape(16, 12, 16, 12, 3).mean((1, 3)).ravel(), .03, abs=True)
@K.case
def material_passes():
    h, l = pair(); r = bake('rough', 'ROUGHNESS', h, l, cage_extrusion=.2); K.fact('roughness', r[inside(192)].mean(0), .005, abs=True); d = bake('colour', 'DIFFUSE', h, l, cage_extrusion=.2, pass_filter={'COLOR'}); K.fact('colour', d[inside(192)].mean(0), .005, abs=True)
@K.case
def own_ao_combined():
    h, l = pair(); h.hide_render = True; K.box('wall', (.1, 2, 2), (1.3, 0, .8)); K.world((1, 1, 1), 1); a = bake('ao', 'AO', None, l, spp=256) * inside(192)[..., None]; K.fact('ao', a.reshape(16, 12, 16, 12, 3).mean((1, 3)).ravel(), .03, abs=True); c = bake('combined', 'COMBINED', None, l, spp=256) * inside(192)[..., None]; K.fact('combined', c.reshape(16, 12, 16, 12, 3).mean((1, 3)).ravel(), .03, abs=True)

@K.case
def margins():
    h, l = pair(); e = h.data.materials[0].node_tree; q = e.nodes.new('ShaderNodeEmission'); c = e.nodes.new('ShaderNodeTexCoord'); e.links.new(c.outputs['Generated'], q.inputs[0]); e.links.new(q.outputs[0], next(n for n in e.nodes if n.type == 'OUTPUT_MATERIAL').inputs[0])
    for t in ('EXTEND', 'ADJACENT_FACES'): p = bake(t, 'EMIT', h, l, cage_extrusion=.2, margin_type=t); keep(t, p); K.fact(t + '.empty', float((p.sum(-1) == 0).mean()), .002, abs=True); K.fact(t + '.blocks', p.reshape(32, 6, 32, 6, 3).mean((1, 3)).ravel(), .06, abs=True)

K.main()
