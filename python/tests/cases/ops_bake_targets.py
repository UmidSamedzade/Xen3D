import bpy, os, tempfile
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 2) for x in v]
def emit(name, color=None):
    m = D.materials.new(name); m.use_nodes = True; t = m.node_tree; t.nodes.clear()
    e = t.nodes.new('ShaderNodeEmission'); out = t.nodes.new('ShaderNodeOutputMaterial'); t.links.new(e.outputs[0], out.inputs[0])
    if color: e.inputs[0].default_value = color
    else:
        g = t.nodes.new('ShaderNodeNewGeometry'); v = t.nodes.new('ShaderNodeVectorMath'); v.operation = 'MULTIPLY_ADD'; v.inputs[1].default_value = (.5, .5, .5); v.inputs[2].default_value = (.5, .5, .5)
        t.links.new(g.outputs['Position'], v.inputs[0]); t.links.new(v.outputs[0], e.inputs[0])
    return m
def setup():
    O.wm.read_factory_settings(); o = D.objects['Cube']; C.scene.render.engine = 'CYCLES'; C.scene.cycles.samples = 1; C.scene.cycles.device = 'CPU'; o.data.materials.clear(); return o
for domain in ('POINT', 'CORNER'):
    o = setup(); o.data.materials.append(emit('P')); a = o.data.color_attributes.new('C', 'FLOAT_COLOR', domain); o.data.color_attributes.active_color = a
    r = O.object.bake(type='EMIT', target='VERTEX_COLORS'); fact('vertex ' + domain, [sorted(r), [R(d.color) for d in o.data.color_attributes['C'].data]])
o = setup(); A = emit('A', (1, 0, 0, 1)); B = emit('B', (0, 1, 0, 1)); o.data.materials.append(A); o.data.materials.append(B)
for i, p in enumerate(o.data.polygons): p.material_index = i % 2
imgs = []
for m in (A, B):
    img = D.images.new('I' + m.name, 64, 64); n = m.node_tree.nodes.new('ShaderNodeTexImage'); n.image = img; m.node_tree.nodes.active = n; imgs.append(img)
r = O.object.bake(type='EMIT', margin=0)
def stats(img):
    p = list(img.pixels); px = [tuple(round(c, 2) for c in p[i:i + 3]) for i in range(0, len(p), 4)]
    return sorted([list(c), round(px.count(c) / len(px), 1)] for c in set(px) if px.count(c) > 50)
fact('two_images', [sorted(r), [stats(i) for i in imgs]])
# Headless Blender 5.2 keeps an "external" bake in the image and writes no file.
d = tempfile.mkdtemp(); o = setup(); m = emit('A', (1, 0, 0, 1)); o.data.materials.append(m); img = D.images.new('E', 32, 32); n = m.node_tree.nodes.new('ShaderNodeTexImage'); n.image = img; m.node_tree.nodes.active = n
r = O.object.bake(type='EMIT', save_mode='EXTERNAL', filepath=d + '/x.png'); fact('external', [sorted(r), os.listdir(d), R(img.pixels[:4])])
