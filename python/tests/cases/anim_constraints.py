# Constraints whose parts the rig tests do not reach: Spline IK, Action, Clamp To, Geometry Attribute, target spaces of bendy bones, transform locks of the Limit constraints.
import bpy, random, math
from mathutils import Vector, Matrix, Euler
R = random.Random(7); u = R.uniform; S = bpy.context.scene; D = bpy.data
def link(o): S.collection.objects.link(o); return o
def empty(n, loc=(0, 0, 0), rot=(0, 0, 0), sc=(1, 1, 1)): o = link(D.objects.new(n, None)); o.location = loc; o.rotation_euler = rot; o.scale = sc; return o
def upd(): bpy.context.view_layer.update()
def curve(name, pts, kind='BEZIER', cyc=False, rad=None):
    cu = D.curves.new(name, 'CURVE'); cu.dimensions = '3D'; sp = cu.splines.new(kind)
    if kind == 'BEZIER':
        sp.bezier_points.add(len(pts) - 1)
        for i, (p, q) in enumerate(zip(sp.bezier_points, pts)): p.handle_left_type = p.handle_right_type = 'FREE'; p.co = q; h = (Vector(pts[(i + 1) % len(pts)]) - Vector(pts[i - 1])) * .2; p.handle_left = p.co - h; p.handle_right = p.co + h; p.radius = rad[i] if rad else 1
    else:
        sp.points.add(len(pts) - 1)
        for i, (p, q) in enumerate(zip(sp.points, pts)): p.co = (*q, 1); p.radius = rad[i] if rad else 1
        if kind == 'NURBS': sp.use_endpoint_u = True; sp.order_u = 4
    sp.use_cyclic_u = cyc; return link(D.objects.new(name, cu))
def rig(name, heads, rolls=None, gap=None):
    a = D.armatures.new(name); o = link(D.objects.new(name, a)); bpy.context.view_layer.objects.active = o; bpy.ops.object.mode_set(mode='EDIT'); prev = None
    for i in range(len(heads) - 1):
        b = a.edit_bones.new(f'b{i}'); b.head = heads[i] if i != gap else Vector(heads[i]) + Vector((.1, .2, 0)); b.tail = heads[i + 1]; b.roll = rolls[i] if rolls else 0
        if prev: b.parent = prev; b.use_connect = i != gap
        prev = b
    bpy.ops.object.mode_set(mode='OBJECT'); return o
def show(n, o): upd(); fact(n + '~', [b.matrix for b in o.pose.bones])
def put(c, **kw):
    for k, v in kw.items(): setattr(c, k, v)
    return c
# Spline IK
pts = [(1, 0, 0), (2, 2, 0), (4, 1, 1), (5, 0, 3)]; H = [(0, 0, 0), (0, 0, .7), (.1, 0, 1.8), (0, .2, 2.3), (.3, .2, 3)]
for kind, cyc in (('POLY', 0), ('BEZIER', 0), ('NURBS', 0), ('POLY', 1)):
    c = curve(f'c{kind}{cyc}', pts, kind, bool(cyc), [1, .5, 2, 1]); o = rig(f'r{kind}{cyc}', H, [.3, 1, -2, .5]); k = o.pose.bones[-1].constraints.new('SPLINE_IK'); k.target = c; k.chain_count = 4; show(f'spline {kind} {cyc}', o)
    for y in ('NONE', 'BONE_ORIGINAL', 'FIT_CURVE'):
        for x in ('NONE', 'BONE_ORIGINAL', 'INVERSE_PRESERVE', 'VOLUME_PRESERVE'): put(k, y_scale_mode=y, xz_scale_mode=x, use_curve_radius=False); show(f'spline {kind} {cyc} {y} {x}', o)
fact('spline settings', [k.chain_count, k.use_original_scale, k.bulge, len(k.joint_bindings)])
for n in range(12):
    c = curve(f's{n}', [(u(-3, 3), u(-3, 3), u(-3, 3)) for _ in range(R.randrange(2, 6))], R.choice(('BEZIER', 'POLY')), False, [u(.5, 2) for _ in range(6)]); c.location = (u(-1, 1), 0, 1); c.scale = (1.3, 1, .8)
    o = rig(f'q{n}', [Vector(h) + Vector((u(-.2, .2), u(-.2, .2), 0)) for h in H], [u(-3, 3) for _ in range(4)], R.choice((None, 2))); o.location = (u(-1, 1), 1, 0); o.rotation_euler.z = 1
    for b in o.pose.bones: b.rotation_mode = 'QUATERNION'; b.rotation_quaternion = (1, u(-.4, .4), u(-.4, .4), u(-.4, .4)); b.scale = (u(.7, 1.4), u(.7, 1.4), u(.7, 1.4)); b.location = (u(-.1, .1), 0, 0)
    k = put(o.pose.bones[-1].constraints.new('SPLINE_IK'), target=c, chain_count=R.choice((2, 3, 4)), influence=R.choice((1, 1, .4)), use_even_divisions=R.random() < .3, use_chain_offset=R.random() < .3, use_curve_radius=R.random() < .5, use_original_scale=R.random() < .7, y_scale_mode=R.choice(('FIT_CURVE', 'FIT_CURVE', 'NONE', 'BONE_ORIGINAL')), xz_scale_mode=R.choice(('NONE', 'BONE_ORIGINAL', 'INVERSE_PRESERVE', 'VOLUME_PRESERVE')), bulge=u(.5, 2))
    if R.random() < .5: put(k, use_bulge_min=True, use_bulge_max=True, bulge_min=.8, bulge_max=1.2, bulge_smooth=R.choice((0, .5, 1)))
    show(f'random spline {n}', o)
# Action
def act(name, idt, keys):
    a = D.actions.new(name); s = a.slots.new(idt, 'o'); cb = a.layers.new('l').strips.new(type='KEYFRAME').channelbag(s, ensure=True)
    for (p, i), ks in keys.items():
        c = cb.fcurves.new(p, index=i)
        for f, v in ks: c.keyframe_points.insert(f, v).interpolation = 'LINEAR'
    return a
A = act('A', 'OBJECT', {('location', 0): [(1, 0), (20, 4)], ('rotation_euler', 2): [(1, 0), (20, 2)], ('scale', 1): [(1, 1), (20, 2)], ('pose.bones["b1"].rotation_quaternion', 0): [(1, 1), (20, .5)], ('pose.bones["b1"].rotation_quaternion', 1): [(1, 0), (20, .7)], ('pose.bones["b1"].location', 2): [(1, 0), (20, 1)], ('pose.bones["b1"].scale', 0): [(1, 1), (20, .5)]})
t = empty('t', (.5, 0, 0), (.4, .2, .3)); o = empty('o', (1, 2, 3), (.1, .5, .3), (1, 2, 1)); k = o.constraints.new('ACTION'); fact('action settings', [k.transform_channel, k.mix_mode, k.frame_start, k.frame_end, k.min, k.max, k.use_eval_time, k.eval_time, k.use_bone_object_action, k.target_space, k.owner_space])
put(k, target=t, action=A, frame_start=1, frame_end=20, min=0, max=1); fact('action slot', k.action_slot.identifier if k.action_slot else None)
def world(n, o): upd(); fact(n + '~', o.matrix_world)
for ch in ('LOCATION_X', 'LOCATION_Z', 'ROTATION_X', 'ROTATION_Z', 'SCALE_X'): put(k, transform_channel=ch, min=0, max=30 if ch[0] == 'R' else 1); world('action ' + ch, o)
put(k, transform_channel='LOCATION_X', max=1)
for m in ('BEFORE_FULL', 'BEFORE', 'BEFORE_SPLIT', 'AFTER_FULL', 'AFTER', 'AFTER_SPLIT'): k.mix_mode = m; world('action mix ' + m, o)
for v in (-1, 0, .3, 5): t.location.x = v; world(f'action at {v}', o)
k.use_eval_time = True; k.eval_time = .35; world('action by time', o); k.influence = .5; world('action half', o); k.target = None; world('action without target', o)
r = rig('ar', H); r.pose.bones['b1'].rotation_quaternion = (.9, .2, .3, 0); t.location.x = .6; k = put(r.pose.bones['b1'].constraints.new('ACTION'), target=t, action=A, frame_start=1, frame_end=20, max=1, transform_channel='LOCATION_X', target_space='WORLD')
for m in ('BEFORE_FULL', 'BEFORE', 'BEFORE_SPLIT', 'AFTER_FULL', 'AFTER', 'AFTER_SPLIT'): k.mix_mode = m; show('bone action ' + m, r)
k.use_bone_object_action = True; show('bone object action', r)
# Clamp To
for kind, cyc in (('BEZIER', 0), ('POLY', 0), ('BEZIER', 1), ('NURBS', 0)):
    c = curve(f'k{kind}{cyc}', [(-3, 0, 0), (0, 1, 1), (2, -1, .5), (4, 0, 2)], kind, bool(cyc)); c.location = (0, .5, 0); c.rotation_euler.z = .2; o = empty(f'cl{kind}{cyc}', (.7, 3, 1), (.3, 0, .5)); k = put(o.constraints.new('CLAMP_TO'), target=c)
    for m in ('CLAMPTO_AUTO', 'CLAMPTO_X', 'CLAMPTO_Y', 'CLAMPTO_Z'):
        k.main_axis = m
        for x in (-9, -2, .7, 3.4, 9): o.location = (x, x / 3, x / 4); k.use_cyclic = False; world(f'clamp {kind} {cyc} {m} {x}', o); k.use_cyclic = True; world(f'clamp {kind} {cyc} {m} {x} cyclic', o)
# Geometry Attribute
me = D.meshes.new('g'); me.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0), (2, 1, 1)], [], [(0, 1, 2), (1, 3, 2)]); g = link(D.objects.new('g', me)); g.location = (1, 1, 1); g.rotation_euler = (.3, .2, .1); g.scale = (1, 2, 1)
a = me.attributes.new('v', 'FLOAT_VECTOR', 'POINT'); a.data.foreach_set('vector', [u(-1, 1) for _ in range(12)]); a = me.attributes.new('q', 'QUATERNION', 'FACE'); a.data.foreach_set('value', [1, 0, .5, 0, .5, .5, .5, .5]); me.update(); o = empty('go', (.5, .6, .7), (.1, .9, .2), (1.5, 1, 1)); k = put(o.constraints.new('GEOMETRY_ATTRIBUTE'), target=g); fact('attribute settings', [k.attribute_name, k.data_type, k.domain, k.sample_index, k.apply_target_transform, k.mix_loc, k.mix_rot, k.mix_scl, k.mix_mode])
for i in (0, 2, 9): k.sample_index = i; world(f'attribute position {i}', o)
k.sample_index = 1; k.attribute_name = 'v'; world('attribute v', o); put(k, attribute_name='q', data_type='QUATERNION', domain='FACE'); world('attribute q', o)
for dt, n, d in (('VECTOR', 'v', 'POINT'), ('QUATERNION', 'q', 'FACE')):
    put(k, attribute_name=n, data_type=dt, domain=d)
    for tf in (0, 1):
        for m in ('REPLACE', 'BEFORE_FULL', 'BEFORE_SPLIT', 'AFTER_FULL', 'AFTER_SPLIT'): k.mix_mode = m; k.apply_target_transform = bool(tf); world(f'attribute {dt} mix {m} {tf}', o)
k.mix_mode = 'REPLACE'
for f in ('mix_loc', 'mix_rot', 'mix_scl'): setattr(k, f, False); world('attribute without ' + f, o); setattr(k, f, True)
k.apply_target_transform = False; world('attribute untransformed', o); k.influence = .3; world('attribute weak', o); k.attribute_name = 'nope'; world('attribute missing', o)
