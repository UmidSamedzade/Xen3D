import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
def grid():
    for o in list(D.objects): D.objects.remove(o)
    O.mesh.primitive_grid_add(x_subdivisions=6, y_subdivisions=6, size=2); o = C.object; a, b = o.vertex_groups.new(name='A'), o.vertex_groups.new(name='B')
    for i in range(len(o.data.vertices)): a.add([i], (i % 11) / 10, 'REPLACE'); b.add([i], (i % 7) / 6, 'REPLACE')
    return o
def weights(o): C.view_layer.update(); m = o.evaluated_get(C.evaluated_depsgraph_get()).data; return [[(g.group, round(g.weight, 5)) for g in v.groups] for v in m.vertices]
o = grid(); m = o.modifiers.new('w', 'VERTEX_WEIGHT_EDIT'); m.vertex_group = 'A'; m.falloff_type = 'CURVE'; c = m.map_curve.curves[0]; c.points[0].location = (0, .8); c.points[1].location = (1, .1); c.points.new(.4, .9); m.map_curve.update(); fact('edit curve ~', weights(o)); m.invert_falloff = True; fact('edit curve inverted ~', weights(o))
t = D.textures.new('T', 'BLEND'); t.progression = 'LINEAR'; r = D.textures.new('R', 'BLEND'); r.use_color_ramp = True; e = r.color_ramp.elements; e[0].color = (1, .2, 0, .3); e[1].color = (0, .4, .9, 1)
for ch in ('INT', 'RED', 'GREEN', 'BLUE', 'HUE', 'SAT', 'VAL', 'ALPHA'):
    for x in (t, r)[ch == 'ALPHA':]:  # a texture without colours leaves alpha undefined in Blender
        o = grid(); m = o.modifiers.new('w', 'VERTEX_WEIGHT_MIX'); m.vertex_group_a = 'A'; m.vertex_group_b = 'B'; m.mix_set = 'ALL'; m.mask_texture = x; m.mask_tex_use_channel = ch; m.mask_constant = .9; fact(f'mix {x.name} {ch}', weights(o))
for co in ('LOCAL', 'GLOBAL', 'UV', 'OBJECT'):
    o = grid(); o.location = (.3, .2, 0); q = D.objects.new('q', None); C.collection.objects.link(q); q.location = (.5, 0, 0); q.scale = (2, 1, 1); m = o.modifiers.new('w', 'VERTEX_WEIGHT_EDIT'); m.vertex_group = 'A'; m.falloff_type = 'SHARP'; m.mask_texture = t; m.mask_tex_mapping = co; m.mask_tex_map_object = q; fact('edit mapped ' + co, weights(o))
o = grid(); q = D.objects.new('q', None); C.collection.objects.link(q); q.location = (.5, 0, 1); m = o.modifiers.new('w', 'VERTEX_WEIGHT_PROXIMITY'); m.vertex_group = 'A'; m.target = q; m.max_dist = 3; m.mask_texture = t; fact('proximity', weights(o)); m.falloff_type = 'CURVE'; fact('proximity curve', weights(o))
