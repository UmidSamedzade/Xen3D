# Data of rigs: nested bone collections, bone colours, pose functions, bendy bones and what they give.
import bpy, math, random
from mathutils import Vector, Matrix
D, S = bpy.data, bpy.context.scene; R = random.Random(5); u = R.uniform
def link(o): S.collection.objects.link(o); return o
a = D.armatures.new('arm'); o = link(D.objects.new('arm', a)); bpy.context.view_layer.objects.active = o; bpy.ops.object.mode_set(mode='EDIT')
def bone(n, h, t, p=None, c=False): b = a.edit_bones.new(n); b.head = h; b.tail = t; b.parent = a.edit_bones.get(p) if p else None; b.use_connect = c; return b
bone('root', (0, 0, 0), (0, 0, 1)); bone('spine', (0, 0, 1), (0, .3, 2), 'root', True); bone('arm.L', (.5, 0, 2), (1.5, 0, 2.2), 'spine'); bone('arm.R', (-.5, 0, 2), (-1.5, 0, 2.2), 'spine'); bone('hand.L', (1.5, 0, 2.2), (2, 0, 2.2), 'arm.L', True); bone('hand.R', (-1.5, 0, 2.2), (-2, 0, 2.2), 'arm.R', True)
e = a.edit_bones['spine']; fact('edit bone', [e.use_deform, e.bbone_segments, e.bbone_x, e.bbone_easein, e.bbone_handle_type_start, e.inherit_scale, e.color.palette, e.hide, e.select, e.select_head, e.select_tail]); bpy.ops.object.mode_set(mode='OBJECT')
C = a.collections
def tree(): return [(c.name, c.parent.name if c.parent else None, c.index, c.child_number, c.is_visible, c.is_visible_effectively, c.is_solo, [x.name for x in c.children], sorted(b.name for b in c.bones)) for c in a.collections_all]
fact('no collections', [len(C), C.active, C.active_index, C.active_name, C.is_solo_active]); x = C.new('Body'); fact('first', tree()); y = C.new('Arms', parent=x); z = C.new('Left', parent=y); w = C.new('Arms'); q = C.new('Hands', parent=x); fact('nested', tree()); fact('roots', [C.keys(), a.collections_all.keys(), C.active_name, C.active_index])
fact('assign', [z.assign(o.data.bones['arm.L']), z.assign(o.pose.bones['arm.L']), y.assign(o.data.bones['arm.R']), z.assign(o.data.bones['hand.L'])]); fact('bones of', tree()); fact('collections of', [[c.name for c in b.collections] for b in a.bones]); fact('unassign', [z.unassign(o.data.bones['hand.L']), z.unassign(o.data.bones['hand.L'])])
y.is_visible = False; fact('hidden', tree()); y.is_visible = True; z.is_solo = True; fact('solo', [C.is_solo_active, tree()]); z.is_solo = False; w.name = 'Legs'; q.name = 'Left'; fact('renamed', tree()); q.child_number = 0; fact('ordered', tree()); y.parent = None; fact('moved out', tree()); w.parent = y; fact('moved in', tree()); attempt('loop', lambda: setattr(y, 'parent', w))
C.active = w; fact('active', [C.active_name, C.active_index, C.active.name]); C.active_index = 0; fact('active by index', C.active_name); C.active_name = 'Left'; fact('active by name', [C.active_name, C.active_index]); C.move(1, 0); fact('moved', C.keys()); C.remove(y); fact('removed', tree()); w['p'] = 3; fact('custom', w['p'])
b = o.data.bones['spine']; p = o.pose.bones['spine']; fact('colour', [b.color.palette, b.color.is_custom, b.color.custom.normal, p.color.palette]); b.color.palette = 'THEME03'; p.color.palette = 'CUSTOM'; p.color.custom.normal = (.5, .2, .1); fact('coloured', [b.color.palette, p.color.is_custom, p.color.custom.normal, p.color.custom.select]); attempt('no such colour', lambda: setattr(b.color, 'palette', 'NOPE'))
fact('pose', [o.pose.use_mirror_x, o.pose.use_auto_ik, o.pose.use_mirror_relative, o.pose.ik_solver, a.pose_position, a.display_type, a.show_names, a.show_axes, a.use_mirror_x, a.relation_line_position])
fact('bone sets', [b.hide, b.hide_select, b.use_deform, b.envelope_distance, b.head_radius, b.show_wire, b.display_type, p.custom_shape_scale_xyz, p.use_custom_shape_bone_size, p.lock_location, p.is_in_ik_chain, p.motion_path, p.child.name if p.child else None, p.basename, [c.name for c in p.children]])
def env(): return [p.evaluate_envelope(Vector((x, y, z)) * .3) for x in (-1, 0, 1) for y in (0, 1) for z in (4, 6)] + [b.evaluate_envelope(Vector((0, .2, z / 4))) for z in range(12)]
fact('envelope', env())
# A pose from an action
act = D.actions.new('pose'); s = act.slots.new('OBJECT', 'arm'); cb = act.layers.new('l').strips.new(type='KEYFRAME').channelbag(s, ensure=True)
def key(path, i, v, f=1): cb.fcurves.ensure(path, index=i).keyframe_points.insert(f, v)
for n, r in (('arm.L', (.9, .3, .2, .1)), ('spine', (.8, .1, .1, .4))): [key(f'pose.bones["{n}"].rotation_quaternion', i, v) for i, v in enumerate(r)]
key('pose.bones["arm.L"].location', 0, .5); key('pose.bones["hand.L"].scale', 1, 2); key('pose.bones["arm.L"].location', 0, 1.5, 11)
def pose(): return [[*b.location, *b.rotation_quaternion, *b.scale] for b in o.pose.bones]
o.pose.apply_pose_from_action(act, evaluation_time=1); fact('applied', pose()); o.pose.apply_pose_from_action(act, evaluation_time=6); fact('applied later', pose()); o.pose.blend_pose_from_action(act, blend_factor=.3, evaluation_time=1); fact('blended', pose())
act.flip_with_pose(o); fact('flipped', sorted((c.data_path, c.array_index, [k.co for k in c.keyframe_points]) for c in cb.fcurves))
for b in o.pose.bones: b.matrix_basis = Matrix()
# Bendy bones
bpy.ops.object.mode_set(mode='EDIT')
for n in ('spine', 'arm.L'): a.edit_bones[n].bbone_segments = 5
bpy.ops.object.mode_set(mode='OBJECT'); P = o.pose.bones
# A mesh on them
me = D.meshes.new('tube'); n = 8; me.from_pydata([(.2 * math.cos(i * math.tau / n), .2 * math.sin(i * math.tau / n) + (max(z - 1, 0) * .3), z) for z in [j / 6 for j in range(13)] for i in range(n)], [], [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(12) for i in range(n)]); t = link(D.objects.new('tube', me))
for g in ('root', 'spine'): t.vertex_groups.new(name=g)
for v in me.vertices: w = min(max(v.co.z - .6, 0), 1); t.vertex_groups['spine'].add([v.index], w, 'REPLACE'); t.vertex_groups['root'].add([v.index], 1 - w, 'REPLACE')
m = t.modifiers.new('A', 'ARMATURE'); m.object = o
def mesh(n): e = t.evaluated_get(bpy.context.evaluated_depsgraph_get()); fact(n + '~', [v.co for v in e.data.vertices])
def seg(n, name='spine'): bpy.context.view_layer.update(); fact(n + '~', [[P[name].bbone_segment_matrix(i), P[name].bbone_segment_matrix(i, rest=True)] for i in range(6)])
seg('straight'); P['spine'].rotation_quaternion = (.9, .2, .1, .1); P['arm.L'].rotation_quaternion = (.9, .4, .1, .1); seg('turned'); P['root'].rotation_quaternion = (.8, .5, .1, .3); seg('turned root'); seg('last', 'arm.L'); mesh('bent'); m.use_deform_preserve_volume = True; mesh('bent with volume'); m.use_deform_preserve_volume = False
for k, v in (('bbone_curveinx', .3), ('bbone_curveinz', -.4), ('bbone_curveoutx', .2), ('bbone_curveoutz', .5), ('bbone_rollin', .6), ('bbone_rollout', -1), ('bbone_scalein', (1.3, .8, .7)), ('bbone_scaleout', (.6, 1.4, 1.1)), ('bbone_easein', .7), ('bbone_easeout', -.6)): setattr(P['spine'], k, v); seg(k)
b = a.bones['spine']
for k, v in (('bbone_curveinx', .2), ('bbone_curveoutz', .1), ('bbone_rollin', .3), ('bbone_rollout', .2), ('bbone_easein', 1.5), ('bbone_easeout', .5), ('bbone_scalein', (1.1, 1, .9)), ('bbone_scaleout', (1, 1.2, 1)), ('use_endroll_as_inroll', True), ('use_scale_easing', True), ('bbone_mapping_mode', 'CURVED')): setattr(b, k, v); seg('rest ' + k)
for k in ('ABSOLUTE', 'RELATIVE', 'TANGENT', 'AUTO'):
    b.bbone_handle_type_start = b.bbone_handle_type_end = k; b.bbone_custom_handle_start = a.bones['root']; b.bbone_custom_handle_end = a.bones['hand.L']; seg('handles ' + k)
b.bbone_handle_type_start = b.bbone_handle_type_end = 'ABSOLUTE'; P['root'].scale = (1.2, 1.2, 1.2); P['hand.L'].scale = (.8, 1.1, 1.4)
for k in ('bbone_handle_use_scale_start', 'bbone_handle_use_scale_end'): setattr(b, k, (True, True, True)); seg(k)
for k in ('bbone_handle_use_ease_start', 'bbone_handle_use_ease_end'): setattr(b, k, True); seg(k)
mesh('skinned'); m.use_deform_preserve_volume = True; mesh('skinned with volume'); m.use_deform_preserve_volume = False; m.use_bone_envelopes = True; m.use_vertex_groups = False; mesh('skinned by envelopes')
# Constraints that follow the bend
m.use_bone_envelopes = False; h = link(D.objects.new('h', None))
for k in ('COPY_LOCATION', 'COPY_TRANSFORMS', 'DAMPED_TRACK', 'STRETCH_TO'):
    c = h.constraints.new(k); c.target = o; c.subtarget = 'spine'; c.head_tail = .35
    for on in (False, True): c.use_bbone_shape = on; bpy.context.view_layer.update(); fact(f'{k} bend {on}~', h.matrix_world)
    h.constraints.remove(c)
