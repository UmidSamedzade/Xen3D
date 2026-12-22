"""Armatures, constraints, drivers, keyframes and shape keys."""
import bpy, math
import numpy as np
from mathutils import Matrix, Vector, Quaternion, Euler
import kit as K


def armature(name, bones):
    a = bpy.data.armatures.new(name); o = K.link(bpy.data.objects.new(name, a)); K.only(o); bpy.ops.object.mode_set(mode='EDIT')
    for n, head, tail, parent, connect, *roll in bones:
        b = a.edit_bones.new(n); b.head, b.tail = head, tail
        if roll: b.roll = roll[0]
        if parent: b.parent = a.edit_bones[parent]; b.use_connect = connect
    bpy.ops.object.mode_set(mode='OBJECT'); return o
def chain(name='rig'): return armature(name, [('root', (0, 0, 0), (0, 0, .5), None, False), ('upper', (0, 0, .5), (.1, .3, 1.5), 'root', True, .3), ('lower', (.1, .3, 1.5), (0, 0, 2.5), 'upper', True), ('hand', (0, 0, 2.5), (0, -.3, 2.8), 'lower', True)])
def pose(name, o):
    bpy.context.view_layer.update(); e = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
    for b in e.pose.bones: K.fact(f'{name}.{b.name}', [x for r in b.matrix for x in r], 1e-4, abs=True)
def points(name, o):
    e, me = K.evaluated(o); a = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get('co', a); K.fact(name, a, 2e-4, abs=True); e.to_mesh_clear()

@K.case
def rest_matrices():
    d = [(0, 0, 1), (0, 0, -1), (0, 1, 0), (0, -1, 0), (1, 0, 0), (.3, -.5, .8), (1e-4, 0, -1), (0, 1e-7, -1)]; o = armature('r', [(f'b{i}', (i, 0, 0), (i + x, y, z), None, False, .2 * i) for i, (x, y, z) in enumerate(d)])
    for b in o.data.bones: K.fact(b.name, [x for r in b.matrix_local for x in r], 1e-5, abs=True)
@K.case
def fk_pose():
    o = chain(); p = o.pose.bones; p['upper'].rotation_mode = 'XYZ'; p['upper'].rotation_euler = (.5, .2, -.3); p['lower'].rotation_quaternion = Quaternion((0, 0, 1), .7); p['hand'].scale = (1, 2, 1); p['root'].location = (.1, .2, .3); pose('fk', o)
    p['hand'].matrix = Matrix.Translation((1, 1, 1)) @ Matrix.Rotation(.4, 4, 'Y'); pose('set matrix', o); K.fact('basis', [x for r in p['hand'].matrix_basis for x in r], 1e-4, abs=True)
@K.case
def bone_inherit():
    o = chain(); o.data.bones['lower'].use_inherit_rotation = False; o.data.bones['hand'].inherit_scale = 'NONE'; p = o.pose.bones; p['upper'].rotation_quaternion = Quaternion((1, 0, 0), .8); p['lower'].scale = (1, 1.5, .5); pose('inherit', o)
@K.case
def ik_reach():
    """The tip must reach the target; the chain's own bend may differ within IK's freedom."""
    o = chain(); t = K.link(bpy.data.objects.new('target', None)); t.location = (.6, .5, 1.6); c = o.pose.bones['lower'].constraints.new('IK'); c.target = t; c.chain_count = 2; bpy.context.view_layer.update(); e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()); K.known('tip', (e.pose.bones['lower'].tail - t.location).length + 1, 1, 2e-3); K.fact('lengths', [b.length for b in e.pose.bones], 1e-4); K.fact('elbow', e.pose.bones['lower'].head, .02, abs=True)
@K.case
def ik_pole():
    o = chain(); t, q = (K.link(bpy.data.objects.new(n, None)) for n in ('target', 'pole')); t.location = (.2, .3, 2); q.location = (3, 0, 1); c = o.pose.bones['lower'].constraints.new('IK'); c.target = t; c.pole_target = q; c.pole_angle = math.radians(-90); c.chain_count = 2; bpy.context.view_layer.update(); e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()); K.fact('elbow', e.pose.bones['lower'].head, 5e-3, abs=True); K.known('tip', (e.pose.bones['lower'].tail - t.location).length + 1, 1, 2e-3)
@K.case
def ik_unreachable():
    o = chain(); t = K.link(bpy.data.objects.new('target', None)); t.location = (5, 0, 1); c = o.pose.bones['lower'].constraints.new('IK'); c.target = t; c.chain_count = 2; bpy.context.view_layer.update(); e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()); K.fact('tip', e.pose.bones['lower'].tail, .02, abs=True)
@K.case
def constraints():
    t = K.link(bpy.data.objects.new('t', None)); t.location = (1, 2, 3); t.rotation_euler = (.3, .5, .7); t.scale = (1, 2, 1.5)
    for k, kw in (('COPY_LOCATION', {'use_y': False}), ('COPY_ROTATION', {'mix_mode': 'REPLACE'}), ('COPY_SCALE', {}), ('COPY_TRANSFORMS', {'influence': .5}), ('CHILD_OF', {}), ('TRACK_TO', {'track_axis': 'TRACK_NEGATIVE_Z', 'up_axis': 'UP_Y'}), ('DAMPED_TRACK', {'track_axis': 'TRACK_X'}), ('LOCKED_TRACK', {}), ('LIMIT_LOCATION', {'use_max_x': True, 'max_x': .1}), ('LIMIT_ROTATION', {'use_limit_z': True, 'max_z': .1}), ('LIMIT_DISTANCE', {'distance': 2.}), ('STRETCH_TO', {'rest_length': 1.})):
        o = K.link(bpy.data.objects.new(k, None)); o.location = (.5, -.4, .2); o.rotation_euler = (.1, .2, .3); c = o.constraints.new(k)
        if hasattr(c, 'target'): c.target = t
        for a, v in kw.items(): setattr(c, a, v)
        bpy.context.view_layer.update(); K.fact(k, [x for r in o.matrix_world for x in r], 1e-4, abs=True)
@K.case
def armature_constraint_bones():
    o = chain(); g = chain('gun'); g.location = (1, 0, 0); g.pose.bones['upper'].rotation_quaternion = Quaternion((1, 0, 0), .5); c = o.pose.bones['hand'].constraints.new('COPY_TRANSFORMS'); c.target = g; c.subtarget = 'hand'; pose('copy', o); d = o.pose.bones['upper'].constraints.new('DAMPED_TRACK'); d.target = g; d.subtarget = 'lower'; d.head_tail = .5; pose('track', o); m = K.link(bpy.data.objects.new('prop', None)); m.parent = o; m.parent_type = 'BONE'; m.parent_bone = 'hand'; bpy.context.view_layer.update(); K.fact('bone child', [x for r in m.matrix_world for x in r], 1e-4, abs=True)
@K.case
def skinning():
    o = chain(); b = K.uv_sphere('arm', 1.2, 16, 24, (0, 0, 1.25)); b.data.transform(Matrix.Diagonal((.2, .2, 1, 1))); z = np.array([v.co.z for v in b.data.vertices]) + 1.25
    for i, n in enumerate(('root', 'upper', 'lower')):
        g = b.vertex_groups.new(name=n); w = np.clip(1 - np.abs(z - (.25, 1, 2)[i]) / .8, 0, 1)
        for j, x in enumerate(w):
            if x > 0: g.add([j], float(x), 'REPLACE')
    m = K.mod(b, 'ARMATURE', object=o); p = o.pose.bones; p['upper'].rotation_quaternion = Quaternion((1, 0, 0), .6); p['lower'].rotation_quaternion = Quaternion((0, 1, 0), 1.2); bpy.context.view_layer.update(); points('linear', b); m.use_deform_preserve_volume = True; points('dual quaternion', b)
@K.case
def automatic_weights():
    o = chain(); b = K.uv_sphere('body', 1, 24, 24); b.data.transform(Matrix.Translation((0, .1, 1.4)) @ Matrix.Diagonal((.4, .4, 1.5, 1))); K.only(b, o); bpy.ops.object.parent_set(type='ARMATURE_AUTO'); K.fact('groups', [g.name for g in b.vertex_groups], 0); w = np.zeros((len(b.data.vertices), len(b.vertex_groups)))
    for v in b.data.vertices:
        for g in v.groups: w[v.index, g.group] = g.weight
    K.fact('sums', w.sum(1), .02, abs=True); K.fact('weights', w, .05, abs=True)
@K.case
def shape_keys():
    o = K.uv_sphere('s', 1, 12, 6); o.shape_key_add(name='Basis'); a = o.shape_key_add(name='wide'); b = o.shape_key_add(name='tall')
    for v in a.data: v.co.x *= 1.5
    for v in b.data: v.co.z *= 2
    a.value = .5; b.value = .25; points('mix', o); b.relative_key = a; points('relative', o); a.mute = True; points('muted', o); g = o.vertex_groups.new(name='top'); g.add([i for i, v in enumerate(o.data.vertices) if v.co.z > 0], .5, 'REPLACE'); a.mute = False; a.vertex_group = 'top'; points('grouped', o); K.fact('names', [k.name for k in o.data.shape_keys.key_blocks], 0)
@K.case
def drivers():
    o = K.box('b', (1, 1, 1)); c = K.link(bpy.data.objects.new('ctl', None)); c.location = (.3, 0, 0); c.rotation_euler = (0, 0, .8); c['amount'] = 2.5; o.shape_key_add(name='Basis'); k = o.shape_key_add(name='k'); [setattr(v, 'co', v.co * 2) for v in k.data]
    def drive(own, path, i, expr, vs):
        f = own.driver_add(path, i) if i is not None else own.driver_add(path); f.driver.type = 'SCRIPTED'; f.driver.expression = expr
        for n, t, tid, dp in vs:
            v = f.driver.variables.new(); v.name = n; v.type = t; v.targets[0].id = tid
            if t == 'SINGLE_PROP': v.targets[0].data_path = dp
            else: v.targets[0].transform_type = dp; v.targets[0].transform_space = 'WORLD_SPACE'
    drive(o, 'location', 0, 'x * 2 + 1', [('x', 'SINGLE_PROP', c, 'location.x')]); drive(o, 'location', 1, 'max(sin(r), 0.2) if a > 2 else 0', [('r', 'TRANSFORMS', c, 'ROT_Z'), ('a', 'SINGLE_PROP', c, '["amount"]')]); drive(o, 'scale', 2, 'clamp(a, 0, 1.5) + frame / 100', [('a', 'SINGLE_PROP', c, '["amount"]')]); drive(k, 'value', None, 'x', [('x', 'SINGLE_PROP', c, 'location.x')])
    bpy.context.scene.frame_set(10); K.fact('driven', [*o.location, *o.scale, k.value], 1e-5, abs=True); points('driven shape', o)
@K.case
def keyframes():
    o = K.box('b', (1, 1, 1))
    for f, x in ((1, 0), (11, 5), (21, -3)): o.location.x = x; o.keyframe_insert('location', index=0, frame=f)
    o.rotation_mode = 'QUATERNION'
    for f, q in ((1, (1, 0, 0, 0)), (21, (.7071, 0, .7071, 0))): o.rotation_quaternion = q; o.keyframe_insert('rotation_quaternion', frame=f)
    sc = bpy.context.scene; r = []
    for f in (-5, 1, 4, 8, 11, 15.5, 21, 40): sc.frame_set(int(f), subframe=f - math.floor(f) if f > 0 else 0); r.append([*o.matrix_world.translation, *o.matrix_world.to_quaternion()])
    K.fact('bezier', r, 1e-4, abs=True)
    from bpy_extras import anim_utils; a = o.animation_data.action; fc = [c for c in anim_utils.action_ensure_channelbag_for_slot(a, o.animation_data.action_slot).fcurves if c.data_path == 'location'][0]
    for ip in ('LINEAR', 'CONSTANT', 'BACK', 'ELASTIC', 'SINE'):
        for k in fc.keyframe_points: k.interpolation = ip
        K.fact(ip, [fc.evaluate(x) for x in (0, 3, 7, 12, 19, 30)], 1e-4, abs=True)
    fc.extrapolation = 'LINEAR'; K.fact('extrapolated', fc.evaluate(30), 1e-4); m = fc.modifiers.new('CYCLES'); K.fact('cycles', [fc.evaluate(x) for x in (25, 47)], 1e-4)
@K.case
def parenting():
    a, b, c = (K.box(n, (1, 1, 1)) for n in 'abc'); a.location = (1, 0, 0); a.rotation_euler = (0, 0, .5); a.scale = (2, 1, 1); b.parent = a; b.location = (0, 1, 0); b.rotation_euler = (.4, 0, 0); bpy.context.view_layer.update(); c.parent = b; c.matrix_parent_inverse = b.matrix_world.inverted(); bpy.context.view_layer.update()
    for o in (a, b, c): K.fact(o.name, [x for r in o.matrix_world for x in r], 1e-5, abs=True)
    c.matrix_world = Matrix.Translation((3, 2, 1)); bpy.context.view_layer.update(); K.fact('set world', [*c.location, *c.rotation_euler, *c.scale], 1e-4, abs=True)

K.main()
