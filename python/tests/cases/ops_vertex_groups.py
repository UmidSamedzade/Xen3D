import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for c in (D.meshes, D.armatures):
        for x in list(c): c.remove(x)
def weights(o):
    names = [g.name for g in o.vertex_groups]
    return [names, o.vertex_groups.active_index, [sorted([names[g.group], round(g.weight, 4)] for g in v.groups) for v in o.data.vertices]]
def make(groups=True):
    wipe(); O.mesh.primitive_grid_add(x_subdivisions=2, y_subdivisions=2, size=2); o = C.object
    if groups:
        a = o.vertex_groups.new(name='arm.L'); b = o.vertex_groups.new(name='arm.R'); c = o.vertex_groups.new(name='root')
        for i in range(len(o.data.vertices)):
            x, y, z = o.data.vertices[i].co
            if x < 0: a.add([i], .2 + .1 * (y + 1), 'REPLACE')
            if x > 0: b.add([i], .9 - .2 * (y + 1), 'REPLACE')
            if y >= 0: c.add([i], .33, 'REPLACE')
        o.vertex_groups.active_index = 0
    return o
def select(o, idx):
    for p in o.data.polygons: p.select = False
    for e in o.data.edges: e.select = False
    for v in o.data.vertices: v.select = v.index in idx
def edit(): O.object.mode_set(mode='EDIT'); O.mesh.select_mode(type='VERT')
def done(): O.object.mode_set(mode='OBJECT')
def sel(o): return [v.index for v in o.data.vertices if v.select]
o = make(); fact('start', weights(o)); fact('coords', [[round(c, 4) for c in v.co] for v in o.data.vertices])
select(o, {0, 1, 4}); edit(); bpy.context.scene.tool_settings.vertex_group_weight = .7; r = O.object.vertex_group_assign(); done(); fact('assign', [sorted(r), weights(o)])
o = make(); select(o, {0, 4}); edit(); r = O.object.vertex_group_assign_new(); done(); fact('assign_new', [sorted(r), weights(o)])
o = make(); select(o, {0, 4, 8}); edit(); r = O.object.vertex_group_remove_from(); done(); fact('remove_from', [sorted(r), weights(o)])
o = make(); select(o, {0, 4, 8}); edit(); r = O.object.vertex_group_remove_from(use_all_groups=True); done(); fact('remove_from_all', [sorted(r), weights(o)])
o = make(); edit(); r = O.object.vertex_group_remove_from(use_all_verts=True); done(); fact('remove_from_verts', [sorted(r), weights(o)])
o = make(); select(o, {}); edit(); r = O.object.vertex_group_select(); done(); fact('select', [sorted(r), sel(o)])
o = make(); select(o, set(range(9))); edit(); r = O.object.vertex_group_deselect(); done(); fact('deselect', [sorted(r), sel(o)])
o = make(); fact('copy', [sorted(O.object.vertex_group_copy()), weights(o)]); fact('copy2', [sorted(O.object.vertex_group_copy()), [g.name for g in o.vertex_groups]])
o = make(); fact('invert', [sorted(O.object.vertex_group_invert()), weights(o)])
o = make(); fact('invert2', [sorted(O.object.vertex_group_invert(auto_assign=False, auto_remove=False, group_select_mode='ALL')), weights(o)])
o = make(); fact('levels', [sorted(O.object.vertex_group_levels(offset=.1, gain=2)), weights(o)])
o = make(); fact('levels_all', [sorted(O.object.vertex_group_levels(offset=-.3, gain=1.5, group_select_mode='ALL')), weights(o)])
o = make(); fact('quantize', [sorted(O.object.vertex_group_quantize(steps=3, group_select_mode='ALL')), weights(o)])
o = make(); fact('normalize', [sorted(O.object.vertex_group_normalize()), weights(o)])
o = make(); fact('normalize_all', [sorted(O.object.vertex_group_normalize_all(lock_active=False)), weights(o)])
o = make(); fact('normalize_lock', [sorted(O.object.vertex_group_normalize_all()), weights(o)])
o = make(); o.vertex_groups['root'].lock_weight = True; fact('normalize_lockg', [sorted(O.object.vertex_group_normalize_all(lock_active=False)), weights(o)])
o = make(); fact('clean', [sorted(O.object.vertex_group_clean(limit=.35, group_select_mode='ALL')), weights(o)])
o = make(); fact('limit', [sorted(O.object.vertex_group_limit_total(limit=1)), weights(o)])
o = make(); select(o, set(range(9))); edit(); r = sorted(O.object.vertex_group_smooth(factor=.5, repeat=2, group_select_mode='ALL')); done(); fact('smooth', [r, weights(o)])
o = make(); select(o, set(range(9))); edit(); r = sorted(O.object.vertex_group_smooth(factor=1, repeat=1, expand=.5)); done(); fact('smooth_exp', [r, weights(o)])
o = make(); select(o, set(range(9))); edit(); r = sorted(O.object.vertex_group_smooth(factor=.6, repeat=1, expand=-.5)); done(); fact('smooth_exp2', [r, weights(o)])
o = make(); fact('mirror', [sorted(O.object.vertex_group_mirror()), weights(o)])
o = make(); o.vertex_groups.active_index = 2; fact('mirror_root', [sorted(O.object.vertex_group_mirror()), weights(o)])
o = make(); fact('mirror_all', [sorted(O.object.vertex_group_mirror(all_groups=True)), weights(o)])
o = make(); fact('mirror_noflip', [sorted(O.object.vertex_group_mirror(flip_group_names=False)), weights(o)])
o = make(); fact('mirror_names', [sorted(O.object.vertex_group_mirror(mirror_weights=False, all_groups=True)), weights(o)])
o = make(); o.vertex_groups.new(name='Zed'); o.vertex_groups.new(name='abc'); o.vertex_groups.active_index = 0; fact('sort', [sorted(O.object.vertex_group_sort()), weights(o)])
o = make(); o.vertex_groups.active_index = 2; fact('move', [sorted(O.object.vertex_group_move(direction='UP')), weights(o)]); fact('move2', [sorted(O.object.vertex_group_move(direction='DOWN')), [g.name for g in o.vertex_groups], o.vertex_groups.active_index])
fact('set_active', [sorted(O.object.vertex_group_set_active(group='arm.R')), o.vertex_groups.active_index])
o = make(); fact('lock', [sorted(O.object.vertex_group_lock(action='LOCK', mask='ALL')), [g.lock_weight for g in o.vertex_groups], sorted(O.object.vertex_group_lock(action='TOGGLE')), [g.lock_weight for g in o.vertex_groups]])
o = make(); attempt('locked_remove', lambda: [sorted(O.object.vertex_group_lock(action='LOCK')), sorted(O.object.vertex_group_remove(all_unlocked=True)), [g.name for g in o.vertex_groups]])
o = make(); d = o.copy(); d.data = o.data.copy(); C.collection.objects.link(d); d.name = 'D'; d.vertex_groups.clear(); d.select_set(True); fact('to_selected', [sorted(O.object.vertex_group_copy_to_selected()), weights(d)])
o = make(); select(o, {4, 1}); edit(); r = sorted(O.object.vertex_group_smooth(factor=.8, repeat=1, group_select_mode='ALL')); done(); fact('smooth_sel', [r, weights(o)])
