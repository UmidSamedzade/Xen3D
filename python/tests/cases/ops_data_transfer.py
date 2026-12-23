import bpy
D, C, O = bpy.data, bpy.context, bpy.ops
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for x in list(D.meshes): D.meshes.remove(x)
def weights(o):
    names = [g.name for g in o.vertex_groups]
    return [names, [sorted([names[g.group], round(g.weight, 3)] for g in v.groups) for v in o.data.vertices]]
def make(keys=False):
    wipe(); O.mesh.primitive_grid_add(x_subdivisions=4, y_subdivisions=4, size=2); s = C.object; s.name = 'Src'
    a = s.vertex_groups.new(name='a'); b = s.vertex_groups.new(name='b')
    for v in s.data.vertices: a.add([v.index], (v.co.x + 1) / 2, 'REPLACE'); b.add([v.index], (v.co.y + 1) / 2, 'REPLACE')
    O.mesh.primitive_grid_add(x_subdivisions=3, y_subdivisions=3, size=1.7); d = C.object; d.name = 'Dst'
    if keys: d.shape_key_add(name='Basis'); d.shape_key_add(name='K', from_mix=False)
    O.object.select_all(action='DESELECT'); d.select_set(True); s.select_set(True); C.view_layer.objects.active = s
    return s, d
for k, kw in (('all', dict(layers_select_src='ALL', layers_select_dst='NAME')), ('active', dict()), ('poly', dict(layers_select_src='ALL', layers_select_dst='NAME', vert_mapping='POLYINTERP_NEAREST'))):
    s, d = make(); fact(k, [sorted(O.object.data_transfer(data_type='VGROUP_WEIGHTS', **kw)), weights(d), [m.name for m in d.modifiers]])
s, d = make(True); fact('keys', [sorted(O.object.data_transfer(data_type='VGROUP_WEIGHTS', layers_select_src='ALL', layers_select_dst='NAME')), weights(d), [k.name for k in d.data.shape_keys.key_blocks]])
s, d = make(); fact('layout', [sorted(O.object.datalayout_transfer(data_type='VGROUP_WEIGHTS', layers_select_src='ALL', layers_select_dst='NAME')), weights(d)])
