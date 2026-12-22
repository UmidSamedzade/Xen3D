"""Random procedural rigs measured in Blender 5.2.1. Writes rigs.json beside this file.
Run: blender -b --factory-startup --python make_rigs.py"""
import bpy, json, math, os, random
from mathutils import Matrix
R = random.Random(7)
u = R.uniform
MODES = ['QUATERNION', 'AXIS_ANGLE', 'XYZ', 'XZY', 'YXZ', 'YZX', 'ZXY', 'ZYX']
EUL = MODES[2:]
INH = ['FULL', 'FIX_SHEAR', 'ALIGNED', 'AVERAGE', 'NONE', 'NONE_LEGACY']
vec = lambda a: [u(-a, a) for _ in range(3)]
cases = []

def clear():
    for c in (bpy.data.objects, bpy.data.armatures, bpy.data.curves, bpy.data.meshes, bpy.data.actions):
        for x in list(c): c.remove(x)

def link(o): bpy.context.scene.collection.objects.link(o); return o

def pose(t, mode=None, scale=0.0, loc=0.5):
    t.rotation_mode = mode or R.choice(MODES)
    t.location = vec(loc)
    if t.rotation_mode == 'QUATERNION': t.rotation_quaternion = [u(-1, 1) for _ in range(4)]
    elif t.rotation_mode == 'AXIS_ANGLE': t.rotation_axis_angle = [u(-3, 3)] + vec(1)
    else: t.rotation_euler = vec(1.4)
    t.scale = [1 + u(-scale, scale) for _ in range(3)]

def empty(name, scale=0.0, loc=2): o = link(bpy.data.objects.new(name, None)); pose(o, scale=scale, loc=loc); return o

def rig(name, bones):
    """bones: (name, parent, head, tail, roll, connect)"""
    a = bpy.data.armatures.new(name); o = link(bpy.data.objects.new(name, a)); bpy.context.view_layer.objects.active = o
    bpy.ops.object.mode_set(mode='EDIT')
    for n, p, h, t, r, c in bones:
        b = a.edit_bones.new(n); b.head, b.tail, b.roll = h, t, r
        if p: b.parent = a.edit_bones[p]; b.use_connect = c
    bpy.ops.object.mode_set(mode='OBJECT'); return o

def tree(n, connect=0.4):
    out = []
    for i in range(n):
        p = R.randrange(i) if i else None; c = p is not None and R.random() < connect
        h = out[p][3] if c else vec(1.0); out.append((f'b{i}', f'b{p}' if p is not None else None, h, [a + b for a, b in zip(h, vec(0.8))], u(-3.2, 3.2), c))
    return out

def chain(n, bend=0.25, name='c', off=(0, 0, 0)):
    out, h = [], list(off)
    for i in range(n):
        t = [h[0] + u(-bend, bend), h[1] + u(-bend, bend), h[2] + u(0.5, 0.9)]; out.append((f'{name}{i}', f'{name}{i-1}' if i else None, h, t, u(-3.2, 3.2), i > 0)); h = t
    return out

def val(v):
    if v is None or isinstance(v, (bool, int, str)): return v
    if isinstance(v, float): return float(f'{v:.8g}')
    if isinstance(v, bpy.types.Object): return {'object': v.name}
    if isinstance(v, Matrix): return [float(f'{x:.8g}') for r in v for x in r]
    try: return [val(x) for x in v]
    except TypeError: return None

BASE = {p.identifier for p in bpy.types.Constraint.bl_rna.properties} - {'owner_space', 'target_space', 'space_object', 'space_subtarget'}
SCHEMA = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../../../schema/constraints.json')))
def same(kind, key, v):   # leave out what the property tables give anyway
    d = SCHEMA[kind].get(key, {}).get('default'); flat = lambda x: [z for y in x for z in flat(y)] if isinstance(x, list) else [x]
    return v is None or flat(d) == flat(v) or (isinstance(v, float) and isinstance(d, (int, float)) and abs(d - v) < 1e-7)
def con(c):
    d = {'name': c.name, 'kind': c.type, 'mute': c.mute, 'influence': c.influence, 'props': {p.identifier: val(getattr(c, p.identifier)) for p in c.bl_rna.properties if p.identifier not in BASE and p.type != 'COLLECTION' and not p.is_readonly and not same(c.type, p.identifier, val(getattr(c, p.identifier)))}}
    if c.type == 'ARMATURE': d['targets'] = [[t.target.name if t.target else None, t.subtarget, t.weight] for t in c.targets]
    return d
def trs(t): return {'mode': t.rotation_mode, 'loc': val(t.location), 'scale': val(t.scale), 'rot': val(t.rotation_quaternion if t.rotation_mode == 'QUATERNION' else t.rotation_axis_angle if t.rotation_mode == 'AXIS_ANGLE' else t.rotation_euler)}
def drv(ad):
    out = []
    for f in ad.drivers if ad else []:
        d = f.driver; g = [m for m in f.modifiers if m.type == 'GENERATOR']
        out.append({'path': f.data_path, 'index': f.array_index, 'kind': d.type, 'expr': d.expression, 'poly': val(g[0].coefficients) if g else [], 'keys': [val(k.co) for k in f.keyframe_points], 'vars': [{'name': v.name, 'kind': v.type, 'targets': [{'id': t.id.name if t.id else None, 'path': t.data_path, 'bone': t.bone_target, 'type': t.transform_type, 'space': t.transform_space, 'rot': t.rotation_mode} for t in v.targets]} for v in d.variables]})
    return out

def record(name, frame=1):
    sc = bpy.context.scene; sc.frame_set(frame); bpy.context.view_layer.update(); sc.frame_set(frame); objs = []
    for o in bpy.data.objects:
        d = {'name': o.name, 'type': o.type, 'trs': trs(o), 'parent': o.parent.name if o.parent else None, 'parent_bone': o.parent_bone if o.parent_type == 'BONE' else '', 'inverse': val(o.matrix_parent_inverse), 'cons': [con(c) for c in o.constraints], 'drivers': drv(o.animation_data), 'custom': {k: val(v) for k, v in o.items() if isinstance(v, (int, float))}, 'world': val(o.matrix_world)}
        dl = {'loc': val(o.delta_location), 'eul': val(o.delta_rotation_euler), 'scale': val(o.delta_scale)}
        if any(dl['loc']) or any(dl['eul']) or dl['scale'] != [1, 1, 1]: d['delta'] = dl
        if o.type == 'ARMATURE':
            d['bones'] = [{'name': b.name, 'parent': b.parent.name if b.parent else None, 'connect': b.use_connect, 'head': val(b.head_local), 'tail': val(b.tail_local), 'rest': val(b.matrix_local), 'inherit': b.inherit_scale, 'rot': b.use_inherit_rotation, 'local': b.use_local_location} for b in o.data.bones]
            d['pose'] = {p.name: {'trs': trs(p), 'cons': [con(c) for c in p.constraints], 'ik': {k: val(getattr(p, k)) for k in ('lock_ik_x', 'lock_ik_y', 'lock_ik_z', 'ik_stiffness_x', 'ik_stiffness_y', 'ik_stiffness_z', 'ik_stretch', 'use_ik_limit_x', 'use_ik_limit_y', 'use_ik_limit_z', 'ik_min_x', 'ik_max_x', 'ik_min_y', 'ik_max_y', 'ik_min_z', 'ik_max_z') if abs(getattr(p, k) - p.bl_rna.properties[k].default) > 1e-6}, 'custom': {k: val(v) for k, v in p.items() if isinstance(v, (int, float))}, 'matrix': val(p.matrix)} for p in o.pose.bones}
        if o.type == 'CURVE':
            c = o.data; d['curve'] = {'path_duration': c.path_duration, 'eval_time': c.eval_time, 'use_path_clamp': c.use_path_clamp, 'splines': [{'kind': s.type, 'cyclic': s.use_cyclic_u, 'order': s.order_u, 'endpoint': s.use_endpoint_u, 'bezier': s.use_bezier_u, 'res': s.resolution_u, 'points': [[val(p.co), val(p.handle_left), val(p.handle_right), p.radius, p.tilt] for p in s.bezier_points] if s.type == 'BEZIER' else [[val(p.co), 0, 0, p.radius, p.tilt] for p in s.points]} for s in c.splines]}
        objs.append(d)
    cases.append({'name': name, 'frame': frame, 'objects': [{k: v for k, v in o.items() if v not in (None, '', [], {})} for o in objs]}); clear()

# ---- poses: roll, inheritance, parents
for k in range(24):
    o = rig('rig', tree(8)); pose(o, scale=0.4)
    for b in o.data.bones:
        if k >= 6: b.inherit_scale = R.choice(INH)
        if k >= 12: b.use_inherit_rotation = R.random() < 0.6
        if k >= 6: b.use_local_location = R.random() < 0.6
    for p in o.pose.bones: pose(p, scale=0.0 if k < 3 else 0.35, loc=0.4)
    e = empty('child', 0.3); e.parent = o; e.parent_type = 'BONE'; e.parent_bone = f'b{R.randrange(8)}'
    if k % 2: e.matrix_parent_inverse = Matrix.Translation(vec(1)) @ Matrix.Rotation(u(-2, 2), 4, 'X')
    g = empty('grand', 0.3); g.parent = e; g.delta_location = vec(1); g.delta_rotation_euler = vec(1); g.delta_scale = (1.2, 0.9, 1.1)
    record(f'pose{k}')
# straight up, straight down and nearly so: where the roll convention has its seam
o = rig('rig', [(f'b{i}', None, (0, 0, 0), t, r, False) for i, (t, r) in enumerate([((0, 1, 0), 0), ((0, -1, 0), 0), ((0, -1, 0), 1), ((1e-3, -1, 0), 0.5), ((0, -1, 2e-2), 0), ((1e-4, -1, 1e-4), 0), ((0, 0, 1), 0), ((0, 0, -1), 0)])]); record('roll_seam')

# ---- the features rigs need most: IK of two bones with a pole, added local rotations, driven influence
def ik_rig(n, scale=0.0, free=0.0):
    b = chain(n) ; tip = b[-1][3]
    b = [('root', None, (0, 0, -0.5), (0.1, 0.2, 0), 0.3, False)] + [(x[0], x[1] or 'root', *x[2:]) for x in b] + [('hand', None, [a + d for a, d in zip(tip, vec(0.5))], [a + d for a, d in zip(tip, (0.1, 0.4, 0.2))], u(-3, 3), False), ('pole', None, [u(-1, 1), 2.0, 0.5], [0, 2.4, 0.6], 0, False)]
    o = rig('rig', b); pose(o, scale=scale)
    for p in o.pose.bones: p.rotation_mode = R.choice(MODES); p.rotation_euler = vec(0.3); p.rotation_quaternion = (1, *vec(0.2)); p.rotation_axis_angle = [u(-.4, .4)] + vec(1); p.location = vec(free)
    return o
def ik(o, bone, **kw):
    c = o.pose.bones[bone].constraints.new('IK'); c.target = o; c.subtarget = 'hand'
    for k, v in kw.items(): setattr(c, k, v)
    return c
def pole(c, o): c.pole_target = o; c.pole_subtarget = 'pole'; c.pole_angle = u(-3.1, 3.1)
for k in range(16):
    o = ik_rig(2); c = ik(o, 'c1', chain_count=2); pole(c, o)
    if k > 7: c.influence = u(0.1, 0.9)
    if k > 11:
        o['blend'] = u(0.2, 1.0); d = c.driver_add('influence').driver; d.type = 'AVERAGE'; v = d.variables.new(); v.name = 'k'; v.targets[0].id = o; v.targets[0].data_path = '["blend"]'
    record(f'must_ik_pole{k}')
for k in range(16):
    o = rig('rig', tree(6)); pose(o)
    for p in o.pose.bones: pose(p, scale=0.2 if k > 9 else 0, mode=R.choice(EUL) if k % 2 else None)
    for t in R.sample(range(5), 2):
        c = o.pose.bones['b5'].constraints.new('COPY_ROTATION'); c.target = o; c.subtarget = f'b{t}'; c.mix_mode = 'ADD'; c.owner_space = c.target_space = 'LOCAL'; c.use_y = k % 3 == 0; c.use_z = R.random() < 0.5
        if k > 5:
            o.pose.bones['b0']['grip'] = u(0, 1); d = c.driver_add('influence').driver; d.type = 'SCRIPTED'; v = d.variables.new(); v.name = 'w'; v.targets[0].id = o; v.targets[0].data_path = 'pose.bones["b0"]["grip"]'; d.expression = '1 - w * 0.5'
    record(f'must_add_rotation{k}')

# ---- other IK
for k in range(30):
    n = 1 + k % 4; o = ik_rig(n, scale=0.3 if k % 5 == 4 else 0, free=0.1 if k % 3 == 0 else 0); c = ik(o, f'c{n-1}', chain_count=R.choice([0, n]))
    if k % 2: pole(c, o)
    if k >= 10 and k < 15: c.influence = u(0.2, 0.9)
    if k >= 15 and k < 20: c.use_rotation = True; c.orient_weight = u(0.3, 1)
    if k >= 20 and k < 23 and n > 1: c.use_tail = False
    if k >= 23:
        for p in o.pose.bones: p.scale = [1 + u(-.3, .3)] * 3
    record(f'ik{k}')
for k in range(12):
    n = 2 + k % 2; o = ik_rig(n); c = ik(o, f'c{n-1}', chain_count=n)
    for p in o.pose.bones:
        if p.name[0] != 'c': continue
        if k < 6: p.lock_ik_y = True; p.lock_ik_z = p.name != 'c0' and k % 2 == 0
        elif k < 9: p.ik_stiffness_x = u(0, .8); p.ik_stiffness_z = u(0, .8)
        else: p.ik_stretch = u(0.05, 0.3)
    record(['ik_lock', 'ik_stiff', 'ik_stretch'][0 if k < 6 else 1 if k < 9 else 2] + str(k))

# ---- every other constraint, on objects and bones, in several spaces
AX = ['X', 'Y', 'Z']; flag = lambda: R.random() < 0.6
TR = ['TRACK_X', 'TRACK_Y', 'TRACK_Z', 'TRACK_NEGATIVE_X', 'TRACK_NEGATIVE_Y', 'TRACK_NEGATIVE_Z']
def axes(c, pre, every=False):
    for a in 'xyz': setattr(c, f'{pre}_{a}', every or flag())
def ranges(c, a, pre='', post=''):
    for x in 'xyz':
        lo = u(-a, a); setattr(c, f'min_{x}', lo); setattr(c, f'max_{x}', lo + u(0, a))
def setup(kind, c, k):
    if kind == 'COPY_LOCATION': axes(c, 'use'); axes(c, 'invert'); c.use_offset = flag(); c.head_tail = u(0, 1)
    if kind == 'COPY_ROTATION': axes(c, 'use', k % 2 == 0); axes(c, 'invert'); c.mix_mode = R.choice(['REPLACE', 'ADD', 'BEFORE', 'AFTER']); c.euler_order = R.choice(['AUTO'] + EUL)
    if kind == 'COPY_SCALE': axes(c, 'use'); c.power = u(0.5, 2); c.use_make_uniform = flag(); c.use_offset = flag(); c.use_add = flag()
    if kind == 'COPY_TRANSFORMS': c.mix_mode = R.choice(['REPLACE', 'BEFORE_FULL', 'BEFORE', 'BEFORE_SPLIT', 'AFTER_FULL', 'AFTER', 'AFTER_SPLIT']); c.remove_target_shear = flag(); c.head_tail = u(0, 1)
    if kind == 'CHILD_OF':
        for w in ('location', 'rotation', 'scale'): axes(c, 'use_' + w, k % 2 == 0)
        c.inverse_matrix = Matrix.Translation(vec(1)) @ Matrix.Rotation(u(-2, 2), 4, 'Y'); c.set_inverse_pending = False
    if kind == 'DAMPED_TRACK': c.track_axis = R.choice(TR); c.head_tail = u(0, 1)
    if kind == 'TRACK_TO': c.track_axis = R.choice(TR); c.up_axis = 'UP_' + R.choice([a for a in AX if a != c.track_axis[-1]]); c.use_target_z = flag()
    if kind == 'LOCKED_TRACK': c.track_axis = R.choice(TR); c.lock_axis = 'LOCK_' + R.choice([a for a in AX if a != c.track_axis[-1]])
    if kind == 'STRETCH_TO':
        c.rest_length = u(0.5, 3); c.bulge = u(0, 2); c.volume = R.choice(['VOLUME_XZX', 'VOLUME_X', 'VOLUME_Z', 'NO_VOLUME']); c.keep_axis = R.choice(['PLANE_X', 'PLANE_Z', 'SWING_Y']); c.use_bulge_min = flag(); c.use_bulge_max = flag(); c.bulge_min = u(0.4, 1); c.bulge_max = u(1, 1.6); c.bulge_smooth = R.choice([0, u(0, 1)])
    if kind == 'LIMIT_LOCATION': ranges(c, 0.6); axes(c, 'use_min'); axes(c, 'use_max')
    if kind == 'LIMIT_SCALE':
        axes(c, 'use_min'); axes(c, 'use_max')
        for x in 'xyz': setattr(c, 'min_' + x, u(0.6, 1)); setattr(c, 'max_' + x, u(1, 1.3))
    if kind == 'LIMIT_ROTATION': ranges(c, 0.9); axes(c, 'use_limit'); c.use_legacy_behavior = flag(); c.euler_order = R.choice(['AUTO'] + EUL)
    if kind == 'LIMIT_DISTANCE': c.distance = u(0.3, 3); c.limit_mode = R.choice(['LIMITDIST_INSIDE', 'LIMITDIST_OUTSIDE', 'LIMITDIST_ONSURFACE']); c.head_tail = u(0, 1)
    if kind == 'MAINTAIN_VOLUME': c.volume = u(0.5, 2); c.mode = R.choice(['STRICT', 'UNIFORM', 'SINGLE_AXIS']); c.free_axis = 'SAMEVOL_' + R.choice(AX)
    if kind == 'FLOOR': c.floor_location = 'FLOOR_' + R.choice(['X', 'Y', 'Z', 'NEGATIVE_X', 'NEGATIVE_Y', 'NEGATIVE_Z']); c.offset = u(-1, 1); c.use_rotation = flag()
    if kind == 'PIVOT':
        c.offset = vec(1); c.rotation_range = R.choice(['ALWAYS_ACTIVE', 'NX', 'NY', 'NZ', 'X', 'Y', 'Z']); c.use_relative_location = flag()
        if k % 3 == 0: c.target = None
    if kind == 'TRANSFORM':
        c.map_from = R.choice(['LOCATION', 'ROTATION', 'SCALE']); c.map_to = R.choice(['LOCATION', 'ROTATION', 'SCALE']); c.use_motion_extrapolate = flag(); c.from_rotation_mode = R.choice(['AUTO', *EUL, 'QUATERNION', 'SWING_TWIST_X', 'SWING_TWIST_Y', 'SWING_TWIST_Z']); c.to_euler_order = R.choice(['AUTO'] + EUL)
        c.mix_mode = R.choice(['REPLACE', 'ADD']); c.mix_mode_rot = R.choice(['REPLACE', 'ADD', 'BEFORE', 'AFTER']); c.mix_mode_scale = R.choice(['REPLACE', 'MULTIPLY'])
        for i, x in enumerate('xyz'):
            setattr(c, f'map_to_{x}_from', R.choice(AX))
            for s, a in (('', 1), ('_rot', 1.2)): setattr(c, f'from_min_{x}{s}', u(-a, 0)); setattr(c, f'from_max_{x}{s}', u(0.1, a)); setattr(c, f'to_min_{x}{s}', u(-a, 0)); setattr(c, f'to_max_{x}{s}', u(0, a))
            setattr(c, f'from_min_{x}_scale', u(.6, .9)); setattr(c, f'from_max_{x}_scale', u(1, 1.4)); setattr(c, f'to_min_{x}_scale', u(.6, .9)); setattr(c, f'to_max_{x}_scale', u(1, 1.4))
KINDS = ['COPY_LOCATION', 'COPY_ROTATION', 'COPY_SCALE', 'COPY_TRANSFORMS', 'CHILD_OF', 'DAMPED_TRACK', 'TRACK_TO', 'LOCKED_TRACK', 'STRETCH_TO', 'LIMIT_LOCATION', 'LIMIT_ROTATION', 'LIMIT_SCALE', 'LIMIT_DISTANCE', 'MAINTAIN_VOLUME', 'TRANSFORM', 'FLOOR', 'PIVOT']
for kind in KINDS:
    for k in range(16):
        o = rig('rig', tree(4)); pose(o, scale=0.2 if k % 4 == 3 else 0)
        for p in o.pose.bones: pose(p, scale=0.3 if k % 2 else 0)
        t = empty('target', 0.3 if k % 2 else 0); t.parent = empty('holder', 0.2 if k % 4 == 1 else 0) if k % 3 else None; s = empty('space')
        for own, sub in ((o.pose.bones['b3'], 'b0' if o.pose.bones['b3'].parent != o.pose.bones['b0'] or True else 'b1'), (empty('owner', 0.3 if k % 2 else 0), '')):
            c = own.constraints.new(kind); bone = own != bpy.data.objects.get('owner')
            if hasattr(c, 'target') and kind != 'ARMATURE':
                if bone and k % 2: c.target = o; c.subtarget = f'b{R.randrange(3)}'
                else: c.target = t
            if not bone and k % 5 == 2: own.parent = bpy.data.objects['space']
            setup(kind, c, k); sp = ['WORLD', 'CUSTOM', 'POSE', 'LOCAL_WITH_PARENT', 'LOCAL'] if bone else ['WORLD', 'CUSTOM', 'LOCAL']
            if k > 3 and kind != 'CHILD_OF':
                c.owner_space = R.choice(sp)
                if getattr(c, 'target', None): c.target_space = R.choice(['WORLD', 'CUSTOM', 'POSE', 'LOCAL_WITH_PARENT', 'LOCAL', 'LOCAL_OWNER_ORIENT'] if c.target == o else ['WORLD', 'CUSTOM', 'LOCAL'])
                if 'CUSTOM' in (c.owner_space, c.target_space): c.space_object = s
            if k > 11: c.influence = u(0.1, 0.9)
        record(f'{kind}{k}')
for k in range(12):
    o = rig('rig', tree(5)); pose(o)
    for p in o.pose.bones: pose(p, scale=0.2 if k % 2 else 0)
    e = empty('owner', 0.2)
    for own in (o.pose.bones['b4'], e):
        c = own.constraints.new('ARMATURE'); c.use_deform_preserve_volume = k % 3 == 1; c.use_current_location = k % 4 == 3; c.use_bone_envelopes = k > 9
        for b in R.sample(range(4), 1 + k % 3): t = c.targets.new(); t.target = o; t.subtarget = f'b{b}'; t.weight = u(0.1, 1)
        if k == 8: c.influence = 0.4
    record(f'ARMATURE{k}')
for k in range(18):
    cu = bpy.data.curves.new('path', 'CURVE'); cu.dimensions = '3D'; kind = ['POLY', 'BEZIER', 'NURBS'][k % 3]; s = cu.splines.new(kind); pts = s.bezier_points if kind == 'BEZIER' else s.points; pts.add(4)
    for i, p in enumerate(pts):
        co = [i * 0.7 + u(-.2, .2), u(-.6, .6), u(-.6, .6)]; p.radius = u(.6, 1.4)
        if kind == 'BEZIER': p.co = co; p.handle_left_type = p.handle_right_type = 'FREE'; p.handle_left = [co[0] - .25, co[1] + u(-.2, .2), co[2]]; p.handle_right = [co[0] + .25, co[1], co[2] + u(-.2, .2)]
        else: p.co = (*co, 1)
    s.use_cyclic_u = k % 6 > 3; s.use_endpoint_u = k > 8; s.order_u = R.choice([3, 4]); cu.use_path = True; cu.eval_time = u(5, 95); cu.path_duration = 100
    t = link(bpy.data.objects.new('path', cu)); pose(t, scale=0.2 if k > 14 else 0); e = empty('owner', 0.2, 0.3); c = e.constraints.new('FOLLOW_PATH'); c.target = t; c.use_fixed_location = k % 2 == 0; c.offset_factor = u(0, 1); c.offset = u(-20, 20); c.use_curve_radius = k > 11
    if k > 5: c.use_curve_follow = True; c.forward_axis = R.choice(['FORWARD_X', 'FORWARD_Y', 'FORWARD_Z', 'TRACK_NEGATIVE_Y']); c.up_axis = 'UP_' + R.choice([a for a in AX if a != c.forward_axis[-1]])
    record(f'FOLLOW_PATH_{kind}{k}')

# ---- drivers
for k in range(20):
    o = rig('rig', tree(4)); pose(o)
    for p in o.pose.bones: pose(p, scale=0.2)
    a = empty('a', 0.2); b = empty('b', 0.2); b.parent = a; e = empty('owner'); e['p'] = 0.5; b['q'] = u(0, 2)
    for i in range(3):
        d = e.driver_add('location', i).driver; f = e.animation_data.drivers[-1]
        if k % 4 != 3:
            for m in list(f.modifiers): f.modifiers.remove(m)
        if k % 2: f.keyframe_points.clear()
        d.type = R.choice(['AVERAGE', 'SUM', 'MIN', 'MAX', 'SCRIPTED', 'SCRIPTED'])
        for j in range(1 + R.randrange(3)):
            v = d.variables.new(); v.name = 'xyz'[j]; v.type = R.choice(['SINGLE_PROP', 'TRANSFORMS', 'TRANSFORMS', 'ROTATION_DIFF', 'LOC_DIFF'])
            for t in v.targets:
                if v.type == 'SINGLE_PROP': t.id, t.data_path = R.choice([(b, '["q"]'), (a, 'rotation_euler[1]'), (o, 'pose.bones["b1"].location[2]'), (o, 'pose.bones["b2"].scale.x')]); t.data_path = t.data_path.replace('.scale.x', '.scale[0]')
                else:
                    t.id = R.choice([o, a, b]); t.transform_space = R.choice(['WORLD_SPACE', 'TRANSFORM_SPACE', 'LOCAL_SPACE'])
                    if t.id == o: t.bone_target = f'b{R.randrange(4)}'
                    if v.type == 'TRANSFORMS': t.transform_type = R.choice(['LOC_X', 'LOC_Y', 'LOC_Z', 'ROT_X', 'ROT_Y', 'ROT_Z', 'ROT_W', 'SCALE_X', 'SCALE_Y', 'SCALE_Z', 'SCALE_AVG']); t.rotation_mode = R.choice(['AUTO', *EUL, 'QUATERNION', 'SWING_TWIST_X', 'SWING_TWIST_Y', 'SWING_TWIST_Z']); t.rotation_mode = 'QUATERNION' if t.transform_type == 'ROT_W' else t.rotation_mode
        if d.type == 'SCRIPTED': n = [v.name for v in d.variables]; d.expression = R.choice(['{0} * 0.5 + frame / 10', 'max({0}, -0.3) if {0} < 1 else sin({0})', 'clamp({0}, 0, 1) ** 2 - {0} % 0.7']).format(n[0]) + (f' + {n[-1]}' if len(n) > 1 else '')
    record(f'driver{k}', frame=7)

json.dump(cases, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'rigs.json'), 'w'), separators=(',', ':'))
print('CASES', len(cases))
