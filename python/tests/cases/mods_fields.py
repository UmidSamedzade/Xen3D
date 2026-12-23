import bpy, math
from mathutils import Matrix, Vector, Quaternion
D, C, O = bpy.data, bpy.context, bpy.ops
def put(name, data, m=None): o = D.objects.new(name, data); C.collection.objects.link(o); o.matrix_world = m or Matrix(); return o
def co(o): return [tuple(v.co) for v in o.evaluated_get(C.evaluated_depsgraph_get()).data.vertices]
def shape(n=5):
    m = D.meshes.new('S'); m.from_pydata([(-1 + 2 * i / (n - 1), -1 + 2 * j / (n - 1), .3 * math.sin(i * 2 + j)) for j in range(n) for i in range(n)], [], [(j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i) for j in range(n - 1) for i in range(n - 1)]); return m
W = Matrix.LocRotScale((.2, -.3, .4), Quaternion((1, .2, .1, .3)).normalized(), (1.2, .8, 1)); o = put('o', shape(), W); g = o.vertex_groups.new(name='G'); [g.add([i], i / 24, 'REPLACE') for i in range(3, 25)]
def mod(kind, **k):
    o.modifiers.clear(); m = o.modifiers.new('m', kind); [setattr(m, a, b) for a, b in k.items()]; C.view_layer.update(); return m
# Lattices
l = D.lattices.new('L'); fact('new lattice', [l.points_u, l.points_v, l.points_w, l.interpolation_type_u, l.use_outside, [p.co for p in l.points]]); l.points_u, l.points_v, l.points_w = 4, 3, 2; fact('resized', [[p.co, p.co_deform] for p in l.points])
L = put('L', l, Matrix.LocRotScale((.1, 0, .1), None, (2.2, 2.4, 1.5)))
for i, p in enumerate(l.points): p.co_deform += Vector((.1 * math.sin(i), .13 * math.cos(2 * i), .2 * math.sin(3 * i)))
for t in ('KEY_LINEAR', 'KEY_CARDINAL', 'KEY_CATMULL_ROM', 'KEY_BSPLINE'):
    l.interpolation_type_u = l.interpolation_type_v = l.interpolation_type_w = t; mod('LATTICE', object=L, strength=.8); fact('lattice ' + t, co(o))
mod('LATTICE', object=L, vertex_group='G', invert_vertex_group=True); fact('lattice group', co(o)); l.use_outside = True; fact('outside', co(o)); l.use_outside = False
k = L.vertex_groups.new(name='K'); k.add([0, 3, 5, 7], .5, 'REPLACE'); fact('weights', [[(g.group, g.weight) for g in p.groups] for p in l.points]); l.vertex_group = 'K'; fact('lattice own group', co(o)); l.vertex_group = ''
L.modifiers.new('w', 'WAVE').height = .3; C.scene.frame_set(20); fact('lattice with modifier', co(o)); L.modifiers.clear(); C.scene.frame_set(1)
o.modifiers.clear(); w0 = o.matrix_world.copy(); o.parent = L; o.parent_type = 'LATTICE'; o.matrix_parent_inverse = Matrix(); C.view_layer.update(); [x.update_tag() for x in (o, o.data, L, l)]; C.scene.frame_set(5); fact('parent lattice', [o.matrix_world, co(o)]); o.parent = None; o.matrix_world = w0
mod('LATTICE', object=L); l.points_u = 5; o.data.update(); fact('resized in use', [[p.co, p.co_deform] for p in l.points]); fact('resized in use, deforms', co(o))
# Blender leaves a lattice that had shape keys in an odd state, so this comes last.
l = D.lattices.new('L2'); l.points_u, l.points_v, l.points_w = 4, 3, 2; L = put('L2', l, L.matrix_world.copy())
for i, p in enumerate(l.points): p.co_deform += Vector((.1 * math.sin(i), .13 * math.cos(2 * i), .2 * math.sin(3 * i)))
mod('LATTICE', object=L)
L.shape_key_add(name='Basis'); s = L.shape_key_add(name='B'); s.data[2].co.z += 1; s.value = .5; fact('lattice key', co(o)); fact('keys', [x.name for x in l.shape_keys.key_blocks]); attempt('resize with keys', lambda: setattr(l, 'points_u', 5)); L.shape_key_clear(); fact('keys cleared', [p.co_deform for p in l.points]); O.object.select_all(action='DESELECT')
# Hooks
E = put('E', None, Matrix.LocRotScale((1, .5, .2), Quaternion((1, .1, .2, 0)).normalized(), (1, 1, 1))); C.view_layer.update()
for f in ('NONE', 'CURVE', 'SMOOTH', 'SPHERE', 'ROOT', 'INVERSE_SQUARE', 'SHARP', 'LINEAR', 'CONSTANT'):
    E.location = (1, .5, .2); C.view_layer.update(); h = mod('HOOK', object=E, falloff_type=f, falloff_radius=1.7, strength=.7); h.vertex_indices_set(list(range(0, 25, 2))); h.center = (.2, .1, 0); E.location = (1.5, .9, 1); C.view_layer.update(); fact('hook ' + f, co(o))
fact('hook inverse', h.matrix_inverse); h.use_falloff_uniform = True; fact('hook uniform', co(o)); h.vertex_group = 'G'; fact('hook group', co(o)); h.vertex_indices_set([]); o.update_tag(); C.view_layer.update(); fact('hook group only', co(o)); h.vertex_group = ''; fact('hook nothing', co(o))
a = D.armatures.new('A'); A = put('A', a, Matrix.Translation((0, 1, 0))); C.view_layer.objects.active = A; O.object.mode_set(mode='EDIT'); b = a.edit_bones.new('b'); b.head = (0, 0, 0); b.tail = (0, .3, 1); O.object.mode_set(mode='OBJECT'); h.vertex_indices_set([1, 2, 3, 12]); h.falloff_type = 'NONE'; h.subtarget = 'b'; h.object = A; C.view_layer.update(); A.pose.bones['b'].rotation_mode = 'XYZ'; A.pose.bones['b'].rotation_euler = (.5, 0, .3); C.view_layer.update(); fact('hook bone', co(o))
# Warps
F, T = put('F', None, Matrix.LocRotScale((.3, 0, .1), None, (1, 1, 1))), put('T', None, Matrix.LocRotScale((.8, .4, .9), Quaternion((1, 0, .4, .2)).normalized(), (1.3, 1, .7)))
for f in ('NONE', 'CURVE', 'SMOOTH', 'SPHERE', 'ROOT', 'INVERSE_SQUARE', 'SHARP', 'LINEAR', 'CONSTANT'): mod('WARP', object_from=F, object_to=T, falloff_type=f, falloff_radius=1.6, strength=.9); fact('warp ' + f, co(o))
mod('WARP', object_from=F, object_to=T, use_volume_preserve=True, vertex_group='G', strength=.6); fact('warp volume', co(o)); mod('WARP', object_from=F, object_to=T, strength=-.5, falloff_type='NONE'); fact('warp back', co(o)); mod('WARP', object_from=F, object_to=T, use_volume_preserve=True, falloff_type='NONE', strength=1.5); fact('warp volume far', co(o))
# Waves
for n, k in {'plain': {}, 'x': dict(use_y=False), 'y': dict(use_x=False, use_cyclic=False), 'narrow': dict(narrowness=3, width=.8), 'late': dict(time_offset=5, lifetime=4, damping_time=7), 'fall': dict(falloff_radius=1.5), 'from': dict(start_position_object=F), 'at': dict(start_position_x=.4, start_position_y=-.2, speed=.1), 'group': dict(vertex_group='G'), 'normal': dict(use_normal=True), 'normalx': dict(use_normal=True, use_normal_x=False, use_normal_z=False)}.items():
    mod('WAVE', height=.4, **k); r = []
    for f in (1, 7, 12.5, 33): C.scene.frame_set(int(f), subframe=f % 1); r.append(co(o))
    fact('wave ' + n, r)
C.scene.frame_set(9); t = D.textures.new('t', 'BLEND'); mod('WAVE', height=.4, texture=t, texture_coords='LOCAL'); fact('wave texture', co(o)); mod('WARP', object_from=F, object_to=T, texture=t, texture_coords='GLOBAL', falloff_type='NONE'); fact('warp texture', co(o))
# Displacement by texture
o.data.uv_layers.new(name='UVMap').data.foreach_set('uv', [x for l in o.data.loops for x in (o.data.vertices[l.vertex_index].co.x * .5 + .5, o.data.vertices[l.vertex_index].co.y * .5 + .5)])
for k in (dict(), dict(direction='X', texture_coords='GLOBAL'), dict(direction='NORMAL', texture_coords='OBJECT', texture_coords_object=F), dict(direction='RGB_TO_XYZ', space='GLOBAL'), dict(texture_coords='UV', uv_layer='UVMap', direction='Z', space='GLOBAL'), dict(vertex_group='G', mid_level=0)): mod('DISPLACE', texture=t, strength=.6, **k); fact('displace ' + str(k and list(k)), co(o))
l = D.lattices.new('P'); L = put('P', l, Matrix.Scale(2, 4)); l.points[0].co_deform.x -= .5; o = put('q', shape(), W); O.object.select_all(action='DESELECT'); o.select_set(True); L.select_set(True); C.view_layer.objects.active = L; O.object.parent_set(type='LATTICE'); C.view_layer.update(); fact('parent_set lattice', [o.parent_type, [(m.name, m.type) for m in o.modifiers], o.matrix_world, co(o)])
