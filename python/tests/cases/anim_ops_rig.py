# Operators on armatures, poses and constraints: names, selections, transforms and matrices they leave.
import bpy, math
from mathutils import Vector, Matrix
D, C, O = bpy.data, bpy.context, bpy.ops; S = C.scene
def rig():
    O.object.mode_set(mode='OBJECT') if C.object and C.object.mode != 'OBJECT' else None
    for o in list(D.objects): D.objects.remove(o)
    a = D.armatures.new('a'); o = D.objects.new('r', a); S.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); O.object.mode_set(mode='EDIT')
    def b(n, h, t, p=None, c=False, r=0.0): e = a.edit_bones.new(n); e.head = h; e.tail = t; e.parent = a.edit_bones.get(p) if p else None; e.use_connect = c; e.roll = r; return e
    b('root', (0, 0, 0), (0, 0, 1)); b('spine', (0, 0, 1), (0, .1, 2), 'root', True, .3); b('arm.L', (.3, 0, 1.8), (1, .1, 1.8), 'spine', False, .2); b('hand.L', (1, .1, 1.8), (1.5, .1, 1.7), 'arm.L', True, -.4); b('leg.L', (.2, 0, 0), (.2, 0, -1), 'root'); b('leg.R', (-.2, 0, 0), (-.2, 0, -1), 'root')
    return o, a
def turn(r): r = round(math.remainder(r, 2 * math.pi), 4); return abs(r) if abs(r) > 3.141 else r  # half a turn either way is one place
def eshow(n, a): fact(n, [[e.name, [*e.head], [*e.tail], turn(e.roll), e.parent and e.parent.name, e.use_connect, e.select, e.select_head, e.select_tail] for e in sorted(a.edit_bones, key=lambda e: e.name)])
def pick(a, *names, parts=None):
    for e in a.edit_bones: e.select = e.select_head = e.select_tail = False
    for n in names: e = a.edit_bones[n]; e.select = e.select_head = e.select_tail = True
    a.edit_bones.active = a.edit_bones[names[0]] if names else None
def edit(name, names, label='', prep=None, **kw):
    o, a = rig(); pick(a, *names); prep and prep(a)
    try: getattr(O.armature, name)(**kw)
    except (RuntimeError, TypeError) as e: fact(f'{name} {names} {label} {kw} fails', type(e).__name__)
    if o.mode == 'EDIT': eshow(f'{name} {names} {label} {kw}', a)
    return o, a
edit('duplicate', ('arm.L', 'hand.L')); edit('duplicate', ('arm.L',), do_flip_names=True); edit('delete', ('spine',)); edit('delete', ('arm.L', 'hand.L')); edit('dissolve', ('arm.L',)); edit('dissolve', ('spine',)); edit('subdivide', ('spine',)); edit('subdivide', ('spine', 'arm.L'), number_cuts=3); edit('split', ('arm.L',)); edit('switch_direction', ('arm.L', 'hand.L')); edit('switch_direction', ('spine',))
edit('symmetrize', ('arm.L', 'hand.L')); edit('symmetrize', ('leg.L', 'leg.R')); edit('symmetrize', ('arm.L', 'hand.L'), direction='POSITIVE_X'); edit('flip_names', ('arm.L', 'leg.L')); edit('flip_names', ('leg.L', 'leg.R')); edit('fill', ('leg.L', 'leg.R'), 'heads', lambda a: [setattr(a.edit_bones[n], k, False) for n in ('leg.L', 'leg.R') for k in ('select', 'select_head')])
def tips(*n):
    def f(a):
        pick(a)
        for x in n: a.edit_bones[x].select_tail = True
        a.edit_bones.active = a.edit_bones[n[0]]
    return f
edit('extrude', (), 'tip', tips('hand.L')); edit('extrude', (), 'two tips', tips('hand.L', 'leg.R')); edit('extrude', (), 'forked', tips('hand.L'), forked=True); edit('extrude', ('spine',)); edit('extrude_move', (), 'moved', tips('hand.L'), TRANSFORM_OT_translate={'value': (0, 0, .5)}); edit('fill', (), 'tips', tips('leg.L', 'leg.R')); edit('fill', (), 'one', tips('hand.L'))
for t in ('CONNECTED', 'OFFSET'): edit('parent_set', ('leg.L', 'leg.R', 'hand.L'), type=t)
for t in ('CLEAR', 'DISCONNECT'): edit('parent_clear', ('hand.L', 'spine'), type=t)
for t in ('POS_X', 'POS_Z', 'NEG_Y', 'GLOBAL_POS_X', 'GLOBAL_POS_Y', 'GLOBAL_POS_Z', 'GLOBAL_NEG_Z', 'ACTIVE', 'CURSOR'): edit('calculate_roll', ('arm.L', 'spine', 'leg.L'), type=t)
edit('calculate_roll', ('arm.L', 'spine'), type='GLOBAL_POS_Z', axis_flip=True); edit('calculate_roll', ('arm.L',), type='GLOBAL_POS_X', axis_only=True); edit('roll_clear', ('arm.L', 'spine')); edit('roll_clear', ('arm.L',), roll=.5); edit('align', ('arm.L', 'leg.L')); edit('bone_primitive_add', (), 'default')
for t in ('XAXIS', 'YAXIS', 'ZAXIS'): edit('autoside_names', ('arm.L', 'leg.R', 'spine'), type=t)
for d in ('PARENT', 'CHILD'): edit('select_hierarchy', ('arm.L',), direction=d); edit('select_hierarchy', ('arm.L',), direction=d, extend=True)
edit('select_more', ('arm.L',)); edit('select_less', ('arm.L', 'spine', 'hand.L')); edit('select_linked', ('hand.L',)); edit('select_linked', ('hand.L',), all_forks=True); edit('select_mirror', ('leg.L',)); edit('select_mirror', ('leg.L',), extend=True)
for t in ('CHILDREN', 'CHILDREN_IMMEDIATE', 'SIBLINGS', 'LENGTH', 'DIRECTION', 'PREFIX', 'SUFFIX'): edit('select_similar', ('arm.L',), type=t, threshold=.3)
for a_ in ('SELECT', 'DESELECT', 'INVERT', 'TOGGLE'): edit('select_all', ('arm.L',), action=a_)
o, a = edit('hide', ('arm.L',)); fact('hidden', [[b.name, b.hide] for b in a.edit_bones]); O.armature.reveal(); fact('revealed', sorted([b.name, b.hide, b.select] for b in a.edit_bones)); o, a = edit('hide', ('arm.L',), unselected=True); fact('hidden others', sorted([b.name, b.hide] for b in a.edit_bones))
o, a = edit('separate', ('arm.L', 'hand.L')); O.object.mode_set(mode='OBJECT'); fact('separated', [[x.name, sorted(b.name for b in x.data.bones)] for x in sorted(D.objects, key=lambda x: x.name)])
# Bone collections
o, a = rig(); pick(a, 'arm.L', 'hand.L'); O.armature.collection_create_and_assign(name='Arms'); O.armature.collection_add(); c = lambda n: fact(n, [[x.name, sorted(b.name for b in x.bones), x.is_visible, x.is_solo] for x in a.collections_all]); c('collections'); O.armature.collection_assign(name='Bones'); c('assigned'); O.armature.collection_unassign(name='Arms'); c('unassigned'); a.collections.active_index = 0; O.armature.collection_move(direction='DOWN'); c('moved')
O.armature.collection_unassign_named(name='Bones', bone_name='arm.L'); c('unassigned named'); O.armature.collection_remove_unused(); c('unused gone'); pick(a, 'leg.L'); O.armature.assign_to_collection(collection_index=0); c('assigned by index'); O.armature.move_to_collection(collection_index=-1, new_collection_name='New'); c('moved to a new one'); O.armature.collection_select(); fact('selected of', sorted(b.name for b in a.edit_bones if b.select)); O.armature.collection_deselect(); fact('deselected', sorted(b.name for b in a.edit_bones if b.select)); O.armature.collection_remove(); c('removed')
# Poses
import random; R = random.Random(5); u = R.uniform
def posed(*names):
    o, a = rig(); O.object.mode_set(mode='POSE')
    for i, b in enumerate(o.pose.bones): b.location = (.1 * i, .2, -.1); b.rotation_quaternion = (.9, .1 * i, .2, -.1); b.rotation_quaternion.normalize(); b.scale = (1, 1.1, .9); b.select = b.name in names
    a.bones.active = a.bones[names[0]] if names else None; b = o.pose.bones['leg.R']; b.rotation_mode = 'XYZ'; b.rotation_euler = (.2, .3, .4); return o, a
def pshow(n, o): C.view_layer.update(); fact(n, [[b.name, [*b.location], [*b.rotation_quaternion], [*b.rotation_euler], [*b.scale], b.rotation_mode, b.select] for b in o.pose.bones]); fact(n + ' matrices', [b.matrix for b in o.pose.bones])
def pose(name, names, label='', prep=None, **kw):
    o, a = posed(*names); prep and prep(o)
    try: getattr(O.pose, name)(**kw)
    except (RuntimeError, TypeError) as e: fact(f'pose {name} {names} {label} {kw} fails', type(e).__name__)
    pshow(f'pose {name} {names} {label} {kw}', o); return o, a
def even(o): [setattr(b, 'scale', (1.1, 1.1, 1.1)) for b in o.pose.bones]  # without shear: how it is taken out of a roll differs by up to .01
for f in ('loc_clear', 'rot_clear', 'scale_clear', 'transforms_clear', 'quaternions_flip', 'visual_transform_apply'): pose(f, ('arm.L', 'leg.R'))
def con(o): even(o); c = o.pose.bones['arm.L'].constraints.new('LIMIT_ROTATION'); c.use_limit_x = True; c.max_x = .1; c.owner_space = 'LOCAL'; c = o.pose.bones['leg.R'].constraints.new('COPY_ROTATION'); c.target = o; c.subtarget = 'spine'
pose('visual_transform_apply', ('arm.L', 'leg.R'), 'constrained', con)
for m in ('XYZ', 'ZYX', 'AXIS_ANGLE', 'QUATERNION'): o, a = pose('rotation_mode_set', ('arm.L', 'leg.R'), type=m); fact('axis angle ' + m, [[*b.rotation_axis_angle] for b in o.pose.bones])
for fl in (False, True):
    o, a = posed('arm.L', 'leg.L'); O.pose.copy(); O.pose.transforms_clear(); O.pose.paste(flipped=fl); pshow(f'pasted {fl}', o)
o, a = posed('arm.L', 'leg.L'); O.pose.copy(); O.pose.select_all(action='SELECT'); O.pose.transforms_clear(); [setattr(b, 'select', b.name == 'leg.L') for b in o.pose.bones]; O.pose.paste(selected_mask=True); pshow('pasted on selected', o)
def rest(n, a): O.object.mode_set(mode='EDIT'); [(setattr(e, 'select', False), setattr(e, 'select_head', False), setattr(e, 'select_tail', False)) for e in a.edit_bones]; eshow(n, a)
o, a = pose('armature_apply', ('arm.L',), 'even', even); rest('applied rest', a); o, a = pose('armature_apply', ('arm.L',), 'even', even, selected=True); rest('applied rest of one', a)
o, a = pose('flip_names', ('arm.L', 'leg.L')); fact('names', [b.name for b in a.bones]); o, a = pose('autoside_names', ('spine', 'arm.L'), axis='XAXIS'); fact('sides', [b.name for b in a.bones])
for t in ('CHILDREN', 'CHILDREN_IMMEDIATE', 'PARENT', 'SIBLINGS', 'LENGTH', 'COLLECTION', 'SHAPE'):
    o, a = posed('spine')
    try: O.pose.select_grouped(type=t)
    except (RuntimeError, TypeError) as e: fact('grouped fails ' + t, type(e).__name__)
    fact('grouped ' + t, [b.name for b in o.pose.bones if b.select])
def sel(n, names, f, prep=None, **kw): o, a = posed(*names); prep and prep(o); getattr(O.pose, f)(**kw); fact(n, [b.name for b in o.pose.bones if b.select])
sel('parent', ('arm.L',), 'select_parent'); sel('hierarchy up', ('arm.L',), 'select_hierarchy', direction='PARENT'); sel('hierarchy down', ('spine',), 'select_hierarchy', direction='CHILD'); sel('hierarchy down more', ('spine',), 'select_hierarchy', direction='CHILD', extend=True); sel('linked', ('hand.L',), 'select_linked'); sel('mirrored', ('leg.L',), 'select_mirror'); sel('mirrored too', ('leg.L',), 'select_mirror', extend=True); sel('constraint target', ('leg.R',), 'select_constraint_target', con)
for a_ in ('SELECT', 'DESELECT', 'INVERT', 'TOGGLE'): sel('pose all ' + a_, ('arm.L',), 'select_all', action=a_)
o, a = posed('arm.L'); O.pose.hide(); fact('pose hidden', [[b.name, b.hide, b.select] for b in o.pose.bones]); O.pose.reveal(); fact('pose revealed', [[b.name, b.hide, b.select] for b in o.pose.bones])
# Keyed poses: sliding between them
def keyed(o):
    for f, k in ((1, 0), (11, 1)):
        for b in o.pose.bones: b.location = (k, .5, 0); b.rotation_quaternion = (1, .5 * k, 0, 0); b.scale = (1 + k, 1, 1); b.keyframe_insert('location', frame=f); b.keyframe_insert('rotation_quaternion', frame=f); b.keyframe_insert('scale', frame=f)
        o.pose.bones['leg.R'].rotation_euler = (k, 0, .2); o.pose.bones['leg.R'].keyframe_insert('rotation_euler', frame=f)
    S.frame_set(4)
for f in ('push', 'relax', 'breakdown', 'blend_with_rest', 'blend_to_neighbor'):
    for v in (.3, .8): pose(f, ('arm.L', 'leg.R'), 'keyed', keyed, factor=v, prev_frame=1, next_frame=11)
pose('breakdown', ('arm.L',), 'location only', keyed, factor=.3, prev_frame=1, next_frame=11, channels='LOC'); pose('breakdown', ('arm.L',), 'x only', keyed, factor=.3, prev_frame=1, next_frame=11, channels='LOC', axis_lock='X')
def moved(o): keyed(o); o.pose.bones['arm.L'].location = (5, 5, 5)
pose('user_transforms_clear', ('arm.L',), 'moved', moved); keys = lambda o, n: fact(n, [[c.data_path, c.array_index, [tuple(k.co) for k in c.keyframe_points]] for c in o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves if 'arm.L' in c.data_path])
for m in ('NEXT_KEY', 'LAST_KEY', 'BEFORE_FRAME', 'BEFORE_END'): o, a = pose('propagate', ('arm.L',), 'moved', moved, mode=m, end_frame=20); keys(o, 'propagated ' + m)
# IK and constraints by operator
o, a = pose('ik_add', ('hand.L',), 'even', even, with_targets=True); fact('ik', [[k.type, k.name, k.target and k.target.name, k.subtarget] for b in o.pose.bones for k in b.constraints]); fact('ik target', [[x.name, x.type, [*x.matrix_world.translation]] for x in D.objects]); O.pose.ik_clear(); fact('ik cleared', [len(b.constraints) for b in o.pose.bones])
o, a = posed('leg.L', 'leg.R'); O.pose.constraint_add(type='COPY_LOCATION'); O.pose.constraint_add_with_targets(type='COPY_ROTATION'); cs = lambda n: fact(n, [[b.name, [[k.type, k.name, getattr(k, 'target', None) and k.target.name, getattr(k, 'subtarget', '')] for k in b.constraints]] for b in o.pose.bones]); cs('constraints'); O.pose.constraints_copy(); cs('constraints copied'); O.pose.constraints_clear(); cs('constraints cleared')
def two():
    O.object.mode_set(mode='OBJECT') if C.object and C.object.mode != 'OBJECT' else None
    for x in list(D.objects): D.objects.remove(x)
    t = D.objects.new('t', None); o = D.objects.new('o', None); q = D.objects.new('q', None); [S.collection.objects.link(x) for x in (t, o, q)]; t.location = (1, 2, 3); t.rotation_euler = (.3, .4, .5); o.location = (2, 0, 1); o.rotation_euler = (.1, .2, 0); o.select_set(True); q.select_set(True); C.view_layer.objects.active = o; return t, o, q
t, o, q = two(); O.object.constraint_add(type='CHILD_OF'); k = o.constraints[0]; k.target = t; W = lambda n, *x: (C.view_layer.update(), fact(n, [y.matrix_world for y in x])); W('child of new', o); O.constraint.childof_set_inverse(constraint=k.name, owner='OBJECT'); W('inverse set', o); fact('inverse', k.inverse_matrix); O.constraint.childof_clear_inverse(constraint=k.name, owner='OBJECT'); W('inverse cleared', o)
t, o, q = two(); a = o.constraints.new('COPY_LOCATION'); a.target = t; b = o.constraints.new('LIMIT_LOCATION'); b.use_max_z = True; b.max_z = 1.5; c = o.constraints.new('COPY_ROTATION'); c.target = t; c.influence = .5; L = lambda n: fact(n, [[x.name, [[k.name, k.type, k.influence] for k in x.constraints]] for x in (o, q)]); L('stack'); O.constraint.move_down(constraint=a.name, owner='OBJECT'); L('down'); O.constraint.move_up(constraint=c.name, owner='OBJECT'); L('up'); O.constraint.move_to_index(constraint=o.constraints[0].name, owner='OBJECT', index=2); L('to index'); O.constraint.copy(constraint=o.constraints[1].name, owner='OBJECT'); L('copied'); W('before apply', o); O.constraint.apply(constraint=o.constraints[0].name, owner='OBJECT'); L('applied'); W('after apply', o); O.constraint.copy_to_selected(constraint=o.constraints[0].name, owner='OBJECT'); L('copied to selected'); O.constraint.delete(constraint=o.constraints[0].name, owner='OBJECT'); L('deleted'); O.object.constraints_copy(); L('all copied'); O.object.constraints_clear(); L('cleared')
t, o, q = two(); t.select_set(True); C.view_layer.objects.active = o; O.object.constraint_add_with_targets(type='TRACK_TO'); fact('with targets', [[k.type, k.target and k.target.name] for k in o.constraints])
t, o, q = two(); k = o.constraints.new('STRETCH_TO'); k.target = t; W('stretched', o); k.rest_length = 5; O.constraint.stretchto_reset(constraint=k.name, owner='OBJECT'); W('stretch reset', o); fact('rest length', k.rest_length); k = o.constraints.new('LIMIT_DISTANCE'); k.target = t; C.view_layer.update(); k.distance = 9; O.constraint.limitdistance_reset(constraint=k.name, owner='OBJECT'); W('distance reset', o); fact('distance', k.distance)
