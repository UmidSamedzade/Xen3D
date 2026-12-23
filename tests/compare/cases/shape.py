"""What changes a surface on its way to the renderer: true displacement, adaptive subdivision, hair with a round section."""
import bpy, math
import kit as K

def stage(): K.world((.2, .22, .26)); K.light('AREA', (3, -3, 4), 260, size=.6); K.cam((0, -5, 2.6), (0, 0, .4))
def bumpy(method, scale=.35, node='Displacement', space='OBJECT'):
    m = K.mat('bumpy', Base_Color=(.7, .5, .3), Roughness=.5); m.displacement_method = method; t = m.node_tree; o = next(n for n in t.nodes if n.type == 'OUTPUT_MATERIAL'); n = t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 2.5; n.inputs['Detail'].default_value = 1; g = t.nodes.new('ShaderNodeTexCoord'); t.links.new(g.outputs['Generated'], n.inputs['Vector'])
    d = t.nodes.new('ShaderNode' + node); d.inputs['Scale'].default_value = scale; d.space = space; t.links.new(n.outputs['Color' if node == 'VectorDisplacement' else 0], d.inputs['Vector' if node == 'VectorDisplacement' else 'Height']); t.links.new(d.outputs[0], o.inputs['Displacement']); return m
def ground(n=120):
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=n, y_subdivisions=n, size=4); o = bpy.context.object; bpy.ops.object.shade_smooth(); return o
@K.case
def displaced_ground(): stage(); K.paint(ground(), bumpy('DISPLACEMENT', .8)); K.render('a', (160, 120), bounces=2)
@K.case
def displaced_and_bumped(): stage(); K.paint(ground(30), bumpy('BOTH', .8)); K.render('a', (160, 120), bounces=2)
@K.case
def displaced_ball():
    stage(); o = K.paint(K.uv_sphere('b', 1., 96, 48, (0, 0, .6)), bumpy('DISPLACEMENT', .6, space='WORLD')); o.scale = (1.4, 1, .8); K.render('a', (160, 120), bounces=2)
@K.case
def displaced_by_vectors(): stage(); K.paint(ground(), bumpy('DISPLACEMENT', .7, 'VectorDisplacement')); K.render('a', (160, 120), bounces=2)
@K.case
def adaptive():
    stage(); o = ground(2); m = o.modifiers.new('s', 'SUBSURF'); m.subdivision_type = 'SIMPLE'; m.use_adaptive_subdivision = True; m.adaptive_pixel_size = 2; K.paint(o, bumpy('DISPLACEMENT', .8)); K.render('a', (160, 120), bounces=2)
def hairs(shape, by=None):
    stage(); bpy.context.scene.cycles_curves.shape = shape; c = bpy.data.hair_curves.new('h'); c.add_curves([4] * 9); p, r = [], []
    for i in range(9):
        x = i * .35 - 1.4
        for j in range(4): p += [x + .1 * math.sin(j * 1.7 + i), .3 * math.cos(i + j), j * .5]; r.append(.09 - .02 * j)
    c.attributes['position'].data.foreach_set('vector', p); a = c.attributes.get('radius') or c.attributes.new('radius', 'FLOAT', 'POINT'); a.data.foreach_set('value', r); o = bpy.data.objects.new('h', c); bpy.context.scene.collection.objects.link(o)
    m = K.mat('hair', Base_Color=(.7, .3, .1), Roughness=.3); c.materials.append(m)
    if by: t = m.node_tree; n = t.nodes.new('ShaderNodeHairInfo'); b = next(x for x in t.nodes if x.type == 'BSDF_PRINCIPLED'); t.links.new(n.outputs[by], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1; b.inputs['Base Color'].default_value = (0, 0, 0, 1)
    K.paint(K.box('floor', (6, 6, .1), (0, 0, -.05)), K.mat('f', Base_Color=(.5, .5, .5))); K.render('a', (160, 120), bounces=3)
@K.case
def round_hair(): hairs('THICK')
@K.case
def hair_random(): hairs('RIBBONS', 'Random')
@K.case
def ribbon_hair(): hairs('RIBBONS')
def points():
    c = bpy.data.pointclouds.new('p'); c.resize(60); p, r = [], []
    for i in range(60): p += [(i % 10) * .32 - 1.45, (i // 10) * .4 - .8, .2 + .15 * math.sin(i * 1.3)]; r.append(.06 + .012 * (i % 7))
    c.points.foreach_set('co', p); c.points.foreach_set('radius', r); o = bpy.data.objects.new('p', c); bpy.context.scene.collection.objects.link(o); K.paint(K.box('floor', (6, 6, .1), (0, 0, -.05)), K.mat('f', Base_Color=(.5, .5, .5))); return o
@K.case
def balls(): stage(); o = points(); o.data.materials.append(K.mat('m', Base_Color=(.7, .3, .1), Roughness=.3)); K.render('a', (160, 120), bounces=3)
@K.case
def ball_facts():
    stage(); o = points(); o.scale = (1, .8, 1.4); m = K.mat('m', Base_Color=(0, 0, 0), Emission_Strength=1.); t = m.node_tree; n = t.nodes.new('ShaderNodePointInfo'); a = t.nodes.new('ShaderNodeVectorMath'); a.operation = 'MULTIPLY_ADD'; a.inputs[1].default_value = (.3, .3, .3); c = t.nodes.new('ShaderNodeCombineXYZ'); g = t.nodes.new('ShaderNodeMath'); g.operation = 'MULTIPLY'; g.inputs[1].default_value = 5
    t.links.new(n.outputs['Position'], a.inputs[0]); t.links.new(n.outputs['Random'], c.inputs[0]); t.links.new(n.outputs['Radius'], g.inputs[0]); t.links.new(g.outputs[0], c.inputs[1]); t.links.new(c.outputs[0], a.inputs[2]); b = next(x for x in t.nodes if x.type == 'BSDF_PRINCIPLED'); t.links.new(a.outputs[0], b.inputs['Emission Color']); o.data.materials.append(m); K.render('a', (160, 120), bounces=1)

K.main()
