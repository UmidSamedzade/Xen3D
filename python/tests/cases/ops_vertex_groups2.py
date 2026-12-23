import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for x in list(D.meshes): D.meshes.remove(x)
def weights(o):
    names = [g.name for g in o.vertex_groups]
    return [names, [sorted([names[g.group], round(g.weight, 4)] for g in v.groups) for v in o.data.vertices]]
def make():
    wipe(); O.mesh.primitive_grid_add(x_subdivisions=2, y_subdivisions=1, size=2); o = C.object
    g = [o.vertex_groups.new(name=n) for n in ('a_l', 'a_r', 'mid', 'Bone_Left', 'Bone_Right', 'x.L.001')]
    n = len(o.data.vertices)
    for i in range(n): g[0].add([i], .05 * (i + 1), 'REPLACE'); g[2].add([i], .1 * (i + 1) - .01, 'REPLACE')
    g[1].add([2], .8, 'REPLACE'); g[3].add([0], .6, 'REPLACE'); g[5].add([0], .4, 'REPLACE')
    o.vertex_groups.active_index = 0; return o
def select(o, idx):
    for p in o.data.polygons: p.select = False
    for e in o.data.edges: e.select = False
    for v in o.data.vertices: v.select = v.index in idx
o = make(); fact('coords', [[round(c, 4) for c in v.co] for v in o.data.vertices]); fact('start', weights(o))
o = make(); O.object.vertex_group_mirror(); fact('m', weights(o))
o = make(); o.vertex_groups.active_index = 2; O.object.vertex_group_mirror(); fact('m_mid', weights(o))
o = make(); O.object.vertex_group_mirror(all_groups=True); fact('m_all', weights(o))
o = make(); O.object.vertex_group_mirror(mirror_weights=False); fact('m_names', weights(o))
o = make(); select(o, {0, 1}); O.object.vertex_group_mirror(); fact('m_sel_obj', weights(o))
for sel in ({0}, {0, 2}, {2}):
    o = make(); select(o, sel); O.object.mode_set(mode='EDIT'); O.mesh.select_mode(type='VERT'); O.object.vertex_group_mirror(); O.object.mode_set(mode='OBJECT'); fact('m_sel_%s' % sorted(sel), weights(o))
def names(a):
    wipe(); O.mesh.primitive_plane_add(); o = C.object
    for n in a: o.vertex_groups.new(name=n).add([0], .5, 'REPLACE')
    out = []
    for i, n in enumerate(a):
        o.vertex_groups.clear()
        o.vertex_groups.new(name=n).add([0], .5, 'REPLACE'); O.object.vertex_group_mirror(mirror_weights=False); out.append([n, [g.name for g in o.vertex_groups]])
    return out
fact('flip', names(['L', 'R', 'a.L', 'a.R.001', 'L.a', 'R_b', 'b-l', 'b r', 'left', 'Right', 'armLEFT', 'RightArm', 'leftarm', 'Lx', 'xL', 'a.left.003', 'aleftb', 'c.Left', 'l.x', 'x_r', 'LEFT_x', 'a.l.b']))
