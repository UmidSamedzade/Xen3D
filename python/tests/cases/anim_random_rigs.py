# Whole rigs put together at random: bones that inherit in every way, stacks of constraints between rigs and objects, IK, drivers, keys.
import bpy, random, math
D, C, O = bpy.data, bpy.context, bpy.ops; S = C.scene
for o in list(D.objects): D.objects.remove(o)
V = lambda R, a: [R.uniform(-a, a) for _ in range(3)]
SPACES = ('WORLD', 'LOCAL', 'POSE', 'LOCAL_WITH_PARENT')
def stack(R, x, bone, targets):
    kinds = ['COPY_LOCATION', 'COPY_ROTATION', 'COPY_SCALE', 'COPY_TRANSFORMS', 'LIMIT_LOCATION', 'LIMIT_ROTATION', 'LIMIT_SCALE', 'LIMIT_DISTANCE', 'DAMPED_TRACK', 'LOCKED_TRACK', 'STRETCH_TO', 'TRACK_TO', 'TRANSFORM', 'MAINTAIN_VOLUME', 'CHILD_OF', 'FLOOR', 'PIVOT', 'ARMATURE']
    for k in R.sample(kinds, R.choice((1, 1, 2, 3))):
        c = x.constraints.new(k); c.influence = R.choice((1, 1, .3, .7)); spaces = SPACES if bone else SPACES[:2]
        flag = lambda *n: [setattr(c, a, R.random() < .5) for a in n]; pick = lambda a, *v: setattr(c, a, R.choice(v))
        if hasattr(c, 'owner_space') and k not in ('CHILD_OF', 'ARMATURE', 'PIVOT', 'DAMPED_TRACK', 'LOCKED_TRACK', 'STRETCH_TO', 'TRACK_TO', 'LIMIT_DISTANCE', 'FLOOR'): pick('owner_space', *spaces)
        o, b = R.choice(targets)
        if k == 'ARMATURE':
            for o, b in R.sample(targets, 2): t = c.targets.new(); t.target, t.subtarget, t.weight = o, b, R.uniform(.2, 1)
            c.use_deform_preserve_volume = R.random() < .5; continue
        if hasattr(c, 'target'):
            c.target = o
            if b: c.subtarget = b
            if b and hasattr(c, 'head_tail'): c.head_tail = R.choice((0, 0, .5, 1))
            if k.startswith('COPY') or k == 'TRANSFORM': pick('target_space', *(SPACES if b else SPACES[:2]), *(['LOCAL_OWNER_ORIENT'] if b and bone else []))
        if k in ('COPY_LOCATION', 'COPY_ROTATION', 'COPY_SCALE'): flag('use_x', 'use_y', 'use_z', *([] if k == 'COPY_SCALE' else ['invert_x', 'invert_y', 'invert_z']))
        if k in ('COPY_LOCATION', 'COPY_SCALE'): flag('use_offset')
        if k == 'COPY_ROTATION': pick('mix_mode', 'REPLACE', 'ADD', 'BEFORE', 'AFTER'); pick('euler_order', 'AUTO', 'XYZ', 'ZXY')
        if k == 'COPY_SCALE': c.power = R.choice((1, 2, .5)); flag('use_add', 'use_make_uniform')
        if k == 'COPY_TRANSFORMS': pick('mix_mode', 'REPLACE', 'BEFORE_FULL', 'BEFORE', 'BEFORE_SPLIT', 'AFTER_FULL', 'AFTER', 'AFTER_SPLIT')
        if k in ('LIMIT_LOCATION', 'LIMIT_SCALE'):
            flag('use_min_x', 'use_min_y', 'use_min_z', 'use_max_x', 'use_max_y', 'use_max_z')
            for a in 'xyz': setattr(c, 'min_' + a, R.uniform(.2, .9)); setattr(c, 'max_' + a, R.uniform(.9, 1.4))
        if k == 'LIMIT_ROTATION':
            flag('use_limit_x', 'use_limit_y', 'use_limit_z')
            for a in 'xyz': setattr(c, 'min_' + a, R.uniform(-.6, 0)); setattr(c, 'max_' + a, R.uniform(0, .6))
        if k == 'LIMIT_DISTANCE': c.distance = R.uniform(.5, 3); pick('limit_mode', 'LIMITDIST_INSIDE', 'LIMITDIST_OUTSIDE', 'LIMITDIST_ONSURFACE')
        if k == 'DAMPED_TRACK': pick('track_axis', 'TRACK_X', 'TRACK_Y', 'TRACK_NEGATIVE_Z')
        if k == 'LOCKED_TRACK': pick('track_axis', 'TRACK_X', 'TRACK_NEGATIVE_X'); pick('lock_axis', 'LOCK_Y', 'LOCK_Z')
        if k == 'TRACK_TO': pick('track_axis', 'TRACK_Y', 'TRACK_NEGATIVE_Y'); pick('up_axis', 'UP_X', 'UP_Z'); flag('use_target_z')
        if k == 'STRETCH_TO': c.rest_length = R.uniform(.5, 2); c.bulge = R.uniform(.5, 1.5); pick('volume', 'VOLUME_XZX', 'VOLUME_X', 'NO_VOLUME'); pick('keep_axis', 'PLANE_X', 'PLANE_Z', 'SWING_Y')
        if k == 'TRANSFORM':
            pick('map_from', 'LOCATION', 'ROTATION', 'SCALE'); pick('map_to', 'LOCATION', 'ROTATION', 'SCALE'); f = {'LOCATION': '', 'ROTATION': '_rot', 'SCALE': '_scale'}; s, t = f[c.map_from], f[c.map_to]; flag('use_motion_extrapolate')
            for a in 'xyz': setattr(c, f'from_min_{a}{s}', R.uniform(-.5, .5)); setattr(c, f'from_max_{a}{s}', R.uniform(.6, 1.5)); setattr(c, f'to_min_{a}{t}', R.uniform(.3, .8)); setattr(c, f'to_max_{a}{t}', R.uniform(.8, 1.5)); setattr(c, f'map_to_{a}_from', R.choice('XYZ'))
        if k == 'MAINTAIN_VOLUME': pick('mode', 'STRICT', 'UNIFORM', 'SINGLE_AXIS'); pick('free_axis', 'SAMEVOL_X', 'SAMEVOL_Y'); c.volume = R.uniform(.5, 1.5)
        if k == 'CHILD_OF': flag('use_scale_x', 'use_scale_y', 'use_scale_z', 'use_rotation_x', 'use_location_y'); C.view_layer.update()
        if k == 'FLOOR': c.offset = R.uniform(-.3, .3); pick('floor_location', 'FLOOR_X', 'FLOOR_Z', 'FLOOR_NEGATIVE_Y'); flag('use_rotation')
        if k == 'PIVOT': c.offset = V(R, .5); pick('rotation_range', 'ALWAYS_ACTIVE', 'NX', 'Z')
for seed in range(24):
    R = random.Random(seed + 100)
    a = D.armatures.new('a'); r = D.objects.new('r', a); e = [D.objects.new(f'e{i}', None) for i in range(3)]
    for o in (r, *e): S.collection.objects.link(o); o.location = V(R, 2); o.rotation_mode = R.choice(('XYZ', 'ZYX', 'QUATERNION')); o.rotation_euler = V(R, 1); o.rotation_quaternion = (1, *V(R, .5)); o.scale = [R.uniform(.7, 1.4)] * 3 if R.random() < .7 else [R.uniform(.6, 1.4) for _ in range(3)]
    e[1].parent = e[0]; C.view_layer.objects.active = r; O.object.mode_set(mode='EDIT'); names = []
    for i in range(R.randint(4, 10)):
        b = a.edit_bones.new(f'b{i}'); names.append(b.name)
        if i and R.random() < .85: b.parent = a.edit_bones[R.choice(names[:-1][-3:])]; b.head = b.parent.tail if R.random() < .6 else [x + y for x, y in zip(b.parent.tail, V(R, .4))]; b.use_connect = (b.head - b.parent.tail).length < 1e-6
        else: b.head = V(R, 1)
        b.tail = b.head + type(b.head)([R.uniform(-.6, .6), R.uniform(-.6, .6), R.uniform(.3, 1)]); b.roll = R.uniform(-3, 3); b.use_inherit_rotation = R.random() < .85; b.inherit_scale = R.choice(('FULL', 'FULL', 'FIX_SHEAR', 'ALIGNED', 'AVERAGE', 'NONE', 'NONE_LEGACY')); b.use_local_location = R.random() < .8
    O.object.mode_set(mode='OBJECT'); P = r.pose.bones; names = [b.name for b in P]
    for b in P: b.rotation_mode = R.choice(('QUATERNION', 'QUATERNION', 'XYZ', 'YZX')); b.location = V(R, .3); b.rotation_quaternion = (1, *V(R, .4)); b.rotation_euler = V(R, .7); b.scale = [R.uniform(.8, 1.2) for _ in range(3)] if R.random() < .4 else (1, 1, 1)
    # Bones only look at bones before them and at objects that look at nothing: no loops.
    for i, n in enumerate(names):
        if R.random() < .5: stack(R, P[n], True, [(e[0], ''), (e[1], ''), *((r, m) for m in names[:i])])
    if R.random() < .6:
        b = next((b for b in reversed(P) if len(b.parent_recursive) > 1), None)
        if b is not None and not len(b.constraints):
            # A chain whose bones look at bones hanging from it would be a loop, and under uneven scale the solver of Blender is not reproduced.
            for x in (b, *b.parent_recursive): x.scale = (1, 1, 1); [x.constraints.remove(k) for k in list(x.constraints)]
            c = b.constraints.new('IK'); c.target = e[0]; c.chain_count = R.choice((0, 2, 3)); c.use_stretch = R.random() < .5
    stack(R, e[2], False, [(e[0], ''), (e[1], ''), (r, names[0]), (r, names[-1])])
    r.keyframe_insert('location', frame=1); P[names[1]].keyframe_insert('rotation_quaternion', frame=1); P[names[1]].rotation_quaternion = (1, *V(R, .6)); P[names[1]].keyframe_insert('rotation_quaternion', frame=11)
    d = P[names[0]].driver_add('location', 1).driver; d.expression = 'v * .3 + frame / 50'; q = d.variables.new(); q.name = 'v'; q.type = 'TRANSFORMS'; q.targets[0].id = e[1]; q.targets[0].transform_type = R.choice(('LOC_X', 'ROT_Z', 'SCALE_Y')); q.targets[0].transform_space = R.choice(('WORLD_SPACE', 'LOCAL_SPACE', 'TRANSFORM_SPACE'))
    if seed == 0: [P['b7'].constraints.remove(k) for k in list(P['b7'].constraints)]  # gives nan in Blender
    # The first evaluation of Child Of only notes its inverse.
    C.view_layer.update()
    for x in (r, *e): x.location = x.location.copy()
    for f in (1, 7):
        S.frame_set(f)
        for b in P: fact(f'rig {seed} frame {f} {b.name} {[c.type for c in b.constraints]}~', [list(x) for x in b.matrix])
        fact(f'rig {seed} frame {f} object {[c.type for c in e[2].constraints]}~', [list(x) for x in e[2].matrix_world])
    for o in (r, *e): D.objects.remove(o)
