# Whole rigs put together at random: bones that inherit in every way, stacks of constraints between rigs and objects, IK, drivers, keys.
import bpy, random, math
D, C, O = bpy.data, bpy.context, bpy.ops; S = C.scene
for o in list(D.objects): D.objects.remove(o)
V = lambda R, a: [R.uniform(-a, a) for _ in range(3)]
SPACES = ('WORLD', 'LOCAL', 'POSE', 'LOCAL_WITH_PARENT')
def stack(R, x, bone, targets, only=None):
    kinds = ['COPY_LOCATION', 'COPY_ROTATION', 'COPY_SCALE', 'COPY_TRANSFORMS', 'LIMIT_LOCATION', 'LIMIT_ROTATION', 'LIMIT_SCALE', 'LIMIT_DISTANCE', 'DAMPED_TRACK', 'LOCKED_TRACK', 'STRETCH_TO', 'TRACK_TO', 'TRANSFORM', 'MAINTAIN_VOLUME', 'CHILD_OF', 'FLOOR', 'PIVOT', 'ARMATURE']
    for k in ([only] if only else R.sample(kinds, R.choice((1, 1, 2, 3)))):
        c = x.constraints.new(k); c.influence = R.choice((1, 1, 1, .7)); spaces = SPACES if bone else SPACES[:2]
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

KINDS=['COPY_LOCATION', 'COPY_ROTATION', 'COPY_SCALE', 'COPY_TRANSFORMS', 'LIMIT_LOCATION', 'LIMIT_ROTATION', 'LIMIT_SCALE', 'LIMIT_DISTANCE', 'DAMPED_TRACK', 'LOCKED_TRACK', 'STRETCH_TO', 'TRACK_TO', 'TRANSFORM', 'MAINTAIN_VOLUME', 'CHILD_OF', 'FLOOR', 'PIVOT', 'ARMATURE']
def info(c):
    d={}
    for p in c.bl_rna.properties:
        if p.identifier in ('rna_type','name','type','is_valid','active','show_expanded','error_location','error_rotation','is_override_data','enabled','mute'): continue
        v=getattr(c,p.identifier)
        if isinstance(v,(int,float,str,bool)) and v!=getattr(p,'default',None): d[p.identifier]=round(v,2) if isinstance(v,float) else v
    return d
INFO=[]
for k in KINDS:
  for seed in range(8):
    R=random.Random(sum(map(ord,k))*8+seed)
    a = D.armatures.new('a'); r = D.objects.new('r', a); e = [D.objects.new(f'e{i}', None) for i in range(3)]
    for o in (r, *e): S.collection.objects.link(o); o.location = V(R, 2); o.rotation_euler = V(R, 1); o.scale = [R.uniform(.7, 1.4)] * 3 if seed%2 else [R.uniform(.6, 1.4) for _ in range(3)]
    if seed<4: r.location=r.rotation_euler=(0,0,0); r.scale=(1,1,1)
    e[1].parent=e[0]; C.view_layer.objects.active = r; O.object.mode_set(mode='EDIT')
    for i in range(4):
        b = a.edit_bones.new(f'b{i}'); b.head=V(R,1) if i in(0,3) else a.edit_bones[i-1].tail; b.tail=b.head+type(b.head)([R.uniform(-.6,.6),R.uniform(-.6,.6),R.uniform(.3,1)]); b.roll=R.uniform(-3,3)
        if i in (1,2): b.parent=a.edit_bones[i-1]; b.use_connect=seed%3==0
    O.object.mode_set(mode='OBJECT'); P=r.pose.bones
    for b in P: b.location=V(R,.3); b.rotation_quaternion=(1,*V(R,.4)); b.scale=[R.uniform(.8,1.2) for _ in range(3)] if seed%2 else (1,1,1)
    stack(R,P[2],True,[(e[0],''),(e[1],''),(r,'b0'),(r,'b3')],k); C.view_layer.update(); [setattr(x,'location',x.location.copy()) for x in (r,*e)]; C.view_layer.update(); fact(f'{k} {seed} bone~',[list(x) for x in P[2].matrix])
    INFO.append((f'{k} {seed} bone~',info(P[2].constraints[0])))
    if k not in(): stack(R,e[2],False,[(e[0],''),(e[1],''),(r,'b0'),(r,'b3')],k); C.view_layer.update(); [setattr(x,'location',x.location.copy()) for x in (r,*e)]; C.view_layer.update(); fact(f'{k} {seed} object~',[list(x) for x in e[2].matrix_world]); INFO.append((f'{k} {seed} object~',info(e[2].constraints[0])))
    for o in (r,*e): D.objects.remove(o)
fact('info',INFO)
