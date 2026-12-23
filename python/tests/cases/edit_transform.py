# kit: edit_kit
"""transform.* on mesh elements, objects, curve points and bones."""
T = O.transform; ts = C.tool_settings
def turned(o): o.matrix_world = Matrix.LocRotScale(Vector((.5, -.3, .2)), Euler((.4, .2, .7)), Vector((1.2, .8, 1.5)))
def go(name, kind, mode, pick, call, turn=True, before=None):
    o = make(kind, 1, mode, pick)
    if turn: turned(o); C.view_layer.update()
    if before: before()
    say(name, call)
def each(name, call, kinds=(('grid', 'VERT', [7, 8, 14]), ('grid', 'FACE', [1, 2, 9]), ('cube', 'FACE', [4])), **k):
    for i, (a, m, p) in enumerate(kinds): go(f'{name}.{i}', a, m, p, call, **k)
OR = ('GLOBAL', 'LOCAL', 'NORMAL', 'GIMBAL', 'VIEW', 'CURSOR', 'PARENT')
each('tr', lambda: T.translate(value=(.3, .2, .1)))
for o in OR: each(f'tr{o}', lambda: T.translate(value=(.3, .2, .1), orient_type=o)); each(f'ro{o}', lambda: T.rotate(value=.5, orient_axis='X', orient_type=o)); each(f'sc{o}', lambda: T.resize(value=(1.5, .7, 1.2), orient_type=o)); each(f'trc{o}', lambda: T.translate(value=(.3, .2, .1), orient_type=o, constraint_axis=(False, True, False))); each(f'mi{o}', lambda: T.mirror(orient_type=o, constraint_axis=(True, False, False)))
each('trn', lambda: T.translate(value=(.3, .2, .1), orient_type='NORMAL'), (('grid', 'VERT', [8]), ('grid', 'VERT', [8, 20]), ('grid', 'EDGE', [12]), ('grid', 'EDGE', [12, 14, 20]), ('grid', 'FACE', [7]), ('cube', 'VERT', [3, 9, 12, 20]), ('mix', 'FACE', [0]), ('mix', 'FACE', [0, 3, 4]), ('grid', 'VERT', [7, 8, 13]), ('grid', 'VERT', [7, 13, 14]), ('grid', 'VERT', [3, 20, 25]), ('cube', 'VERT', [5, 9, 30]), ('mix', 'FACE', [0, 1]), ('mix', 'FACE', [1]), ('cube', 'VERT', [4, 9]), ('cube', 'EDGE', [14])))
each('ro', lambda: T.rotate(value=.5)); each('sc', lambda: T.resize(value=(1.5, .7, 1.2))); each('scc', lambda: T.resize(value=(1.5, .7, 1.2), constraint_axis=(True, False, False))); each('roc', lambda: T.rotate(value=.5, orient_axis='Y', constraint_axis=(False, True, False)))
ROT = [[0, 1, 0], [-1, 0, 0], [0, 0, 1]]; each('trm', lambda: T.translate(value=(.3, .2, .1), orient_type='GLOBAL', orient_matrix=ROT)); each('trm2', lambda: T.translate(value=(.3, .2, .1), orient_type='LOCAL', orient_matrix=ROT, orient_matrix_type='LOCAL')); each('rom', lambda: T.rotate(value=.5, orient_axis='X', orient_matrix=ROT, orient_type='GLOBAL')); each('scm', lambda: T.resize(value=(2, 1, 1), orient_matrix=ROT, orient_type='GLOBAL'))
each('roco', lambda: T.rotate(value=.5, center_override=(1, 2, 3))); each('scco', lambda: T.resize(value=(2, 2, 2), center_override=(1, 2, 3)))
for p in ('BOUNDING_BOX_CENTER', 'CURSOR', 'INDIVIDUAL_ORIGINS', 'MEDIAN_POINT', 'ACTIVE_ELEMENT'):
    def b(): ts.transform_pivot_point = p; C.scene.cursor.location = (1, .5, -.4)
    each(f'pro{p}', lambda: T.rotate(value=.5, orient_axis='X'), before=b); each(f'psc{p}', lambda: T.resize(value=(1.5, .7, 1.2)), before=b)
ts.transform_pivot_point = 'MEDIAN_POINT'; C.scene.cursor.location = (0, 0, 0)
for f in ('SMOOTH', 'SPHERE', 'ROOT', 'INVERSE_SQUARE', 'SHARP', 'LINEAR', 'CONSTANT'):
    P = dict(use_proportional_edit=True, proportional_edit_falloff=f, proportional_size=1.8); each(f'p{f}', lambda: T.translate(value=(0, 0, 1), **P))
P = dict(use_proportional_edit=True, proportional_edit_falloff='SMOOTH', proportional_size=1.8)
each('pcon', lambda: T.translate(value=(0, 0, 1), use_proportional_connected=True, **P)); each('pro', lambda: T.rotate(value=.6, **P)); each('psc', lambda: T.resize(value=(1.6, 1.6, 1.6), **P)); each('prand', lambda: T.translate(value=(0, 0, 1), use_proportional_edit=True, proportional_edit_falloff='RANDOM', proportional_size=1.8), ())
for n, v in (('push_pull', .3), ('tosphere', .6), ('shrink_fatten', .25)): each(n, lambda: getattr(T, n)(value=(v,) if n == 'bend' else v)); n == 'bend' or each(n + 'p', lambda: getattr(T, n)(value=v, **P))
each('sfe', lambda: T.shrink_fatten(value=.25, use_even_offset=True)); each('track', lambda: T.trackball(value=(.3, .4))); each('warp', lambda: T.vertex_warp(warp_angle=2.0, min=-2, max=2)); 
each('rand', lambda: T.vertex_random(offset=.2, seed=3)); each('randu', lambda: T.vertex_random(offset=.2, uniform=1, seed=3)); each('randn', lambda: T.vertex_random(offset=.2, normal=1, seed=3))
each('mirg', lambda: T.mirror(constraint_axis=(True, False, True))); each('tt', lambda: T.transform(mode='TRANSLATION', value=(.1, .2, .3, 0))); each('tr4', lambda: T.transform(mode='ROTATION', value=(.4, 0, 0, 0), orient_axis='Y')); each('ts4', lambda: T.transform(mode='RESIZE', value=(2, 2, 2, 0)))
each('none', lambda: T.translate(value=(1, 0, 0)), (('grid', 'VERT', []),)); each('snap', lambda: T.translate(value=(.33, .2, .1), snap=True, snap_elements={'INCREMENT'})); each('clip', lambda: T.translate(value=(1, 0, 0), mirror=True), before=lambda: (setattr(C.object.data, 'use_mirror_x', True), setattr(C.object.data, 'use_mirror_topology', False)))
# objects
def scene():
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    [D.objects.remove(o) for o in list(D.objects)]; r = random.Random(5); l = []
    for i in range(4):
        o = D.objects.new(f'o{i}', D.meshes.new('e')); C.collection.objects.link(o); o.location = [r.uniform(-2, 2) for _ in range(3)]; o.rotation_euler = [r.uniform(-1, 1) for _ in range(3)]; o.scale = [r.uniform(.5, 1.5) for _ in range(3)]; o.select_set(i in (0, 1, 2)); l.append(o)
    l[1].parent = l[0]; l[2].parent = l[3]; l[2].rotation_mode = 'QUATERNION'; l[2].rotation_quaternion = Euler((.3, .4, .5)).to_quaternion(); C.view_layer.objects.active = l[2]; C.view_layer.update(); return l
def ob(name, call, before=None):
    l = scene(); before and before(l)
    try: r = sorted(call())
    except Exception as e: r = 'raises ' + type(e).__name__ + (str(e) if 'Xen3D' in str(e) else '')
    C.view_layer.update(); fact('o.' + name, [r] + [[list(o.location), list(o.rotation_euler) if o.rotation_mode != 'QUATERNION' else list(o.rotation_quaternion), list(o.scale)] for o in l])
for o in OR: ob('tr' + o, lambda: T.translate(value=(.3, .2, .1), orient_type=o)); ob('ro' + o, lambda: T.rotate(value=.5, orient_axis='X', orient_type=o)); ob('sc' + o, lambda: T.resize(value=(1.5, .7, 1.2), orient_type=o)); ob('mi' + o, lambda: T.mirror(orient_type=o, constraint_axis=(True, False, False)))
for p in ('BOUNDING_BOX_CENTER', 'CURSOR', 'INDIVIDUAL_ORIGINS', 'MEDIAN_POINT', 'ACTIVE_ELEMENT'):
    ts.transform_pivot_point = p; ob('ro' + p, lambda: T.rotate(value=.5)); ob('sc' + p, lambda: T.resize(value=(1.5, .7, 1.2)))
ts.transform_pivot_point = 'MEDIAN_POINT'
ob('lock', lambda: T.translate(value=(.3, .2, .1)), lambda l: setattr(l[0], 'lock_location', (True, False, False))); ob('prop', lambda: T.translate(value=(1, 0, 0), use_proportional_edit=True, proportional_size=4), lambda l: l[0].select_set(False)); ob('sphere', lambda: T.tosphere(value=.5)); ob('push', lambda: T.push_pull(value=.5)); ob('track', lambda: T.trackball(value=(.3, .4))); ob('snap', lambda: T.translate(value=(.36, .22, .1), snap=True, snap_elements={'INCREMENT'})); ob('delta', lambda: T.translate(value=(.3, 0, 0)), lambda l: setattr(l[0], 'delta_location', (1, 2, 3)))
# curves
def curve():
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    [D.objects.remove(o) for o in list(D.objects)]; c = D.curves.new('c', 'CURVE'); c.dimensions = '3D'; r = random.Random(2)
    s = c.splines.new('BEZIER'); s.bezier_points.add(3)
    for i, p in enumerate(s.bezier_points): p.co = (i, r.random(), r.random()); p.handle_left_type = p.handle_right_type = ('FREE', 'AUTO', 'ALIGNED', 'VECTOR')[i]; p.handle_left = p.co - Vector((.3, r.random() * .3, 0)); p.handle_right = p.co + Vector((.4, r.random() * .3, .1))
    n = c.splines.new('NURBS'); n.points.add(4)
    for i, p in enumerate(n.points): p.co = (i, 2 + r.random(), r.random(), 1)
    o = D.objects.new('c', c); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); turned(o); C.view_layer.update(); O.object.mode_set(mode='EDIT'); return o
def cv(name, pick, call):
    o = curve(); c = o.data
    for i, p in enumerate(c.splines[0].bezier_points): p.select_control_point = i in pick; p.select_left_handle = i in pick or i + .1 in pick; p.select_right_handle = i in pick or i + .2 in pick
    for i, p in enumerate(c.splines[1].points): p.select = i + 10 in pick
    try: r = sorted(call())
    except Exception as e: r = 'raises ' + type(e).__name__ + (str(e) if 'Xen3D' in str(e) else '')
    O.object.mode_set(mode='OBJECT'); c = o.data; fact('c.' + name, [r, [[list(p.co), list(p.handle_left), list(p.handle_right), p.tilt, p.radius] for p in c.splines[0].bezier_points], [[list(p.co), p.tilt, p.radius] for p in c.splines[1].points]])
for n, p in (('all', [0, 1, 2, 3, 10, 11, 12, 13, 14]), ('some', [1, 3, 12, 13]), ('handle', [1.1, 2.2])): cv('tr' + n, p, lambda: T.translate(value=(.3, .2, .1))); cv('ro' + n, p, lambda: T.rotate(value=.5)); cv('sc' + n, p, lambda: T.resize(value=(1.5, .7, 1.2))); cv('tilt' + n, p, lambda: T.tilt(value=.3)); cv('rad' + n, p, lambda: T.transform(mode='CURVE_SHRINKFATTEN', value=(1.5, 0, 0, 0)))
cv('prop', [1], lambda: T.translate(value=(0, 0, 1), use_proportional_edit=True, proportional_size=2))
# bones
def arm(mode):
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    [D.objects.remove(o) for o in list(D.objects)]; a = D.armatures.new('a'); o = D.objects.new('a', a); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); turned(o); C.view_layer.update(); O.object.mode_set(mode='EDIT'); p = None
    for i, (h, t, c) in enumerate((((0, 0, 0), (0, .2, 1), 0), ((0, .2, 1), (.1, .5, 1.8), 1), ((.3, .5, 2), (.6, .6, 2.7), 0), ((-1, 0, 0), (-1, 1, 0), 0))):
        b = a.edit_bones.new(f'b{i}'); b.head, b.tail = h, t; b.roll = .1 * i
        if i in (1, 2): b.parent = p; b.use_connect = bool(c)
        p = b
    return o
def eb(name, pick, call):
    o = arm('EDIT')
    for i, b in enumerate(o.data.edit_bones): b.select_head = i in pick or i + .1 in pick; b.select_tail = i in pick or i + .2 in pick; b.select = i in pick
    try: r = sorted(call())
    except Exception as e: r = 'raises ' + type(e).__name__ + (str(e) if 'Xen3D' in str(e) else '')
    fact('e.' + name, [r, [[list(b.head), list(b.tail), b.roll] for b in o.data.edit_bones]]); O.object.mode_set(mode='OBJECT')
for n, p in (('one', [1]), ('two', [0, 2]), ('tip', [.2, 1.1]), ('tip3', [3.2])): eb('tr' + n, p, lambda: T.translate(value=(.3, .2, .1))); eb('ro' + n, p, lambda: T.rotate(value=.5)); eb('sc' + n, p, lambda: T.resize(value=(1.5, .7, 1.2)))
eb('roll', [1], lambda: T.transform(mode='BONE_ROLL', value=(.4, 0, 0, 0)))
def pb(name, pick, call, before=None):
    o = arm('POSE'); O.object.mode_set(mode='POSE')
    for i, b in enumerate(o.pose.bones): b.select = i in pick; b.rotation_mode = 'QUATERNION' if i != 2 else 'XYZ'
    before and before(o); C.view_layer.update()
    try: r = sorted(call())
    except Exception as e: r = 'raises ' + type(e).__name__ + (str(e) if 'Xen3D' in str(e) else '')
    fact('p.' + name, [r, [[list(b.location), list(b.rotation_euler) if b.rotation_mode == 'XYZ' else list(b.rotation_quaternion), list(b.scale)] for b in o.pose.bones]]); O.object.mode_set(mode='OBJECT')
for n, p in (('root', [0]), ('mid', [1]), ('free', [2]), ('two', [1, 2]), ('sep', [2, 3])):
    for oo in ('GLOBAL', 'LOCAL', 'NORMAL'): pb(f'tr{n}{oo}', p, lambda: T.translate(value=(.3, .2, .1), orient_type=oo)); pb(f'ro{n}{oo}', p, lambda: T.rotate(value=.5, orient_axis='X', orient_type=oo)); pb(f'sc{n}{oo}', p, lambda: T.resize(value=(1.5, .7, 1.2), orient_type=oo))
