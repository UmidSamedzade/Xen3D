"""Operators on curves in edit mode: primitives, selection, handles, cutting and joining, types. Facts are the splines afterwards."""
import bpy, random
O, D, C = bpy.ops, bpy.data, bpy.context
U = O.curve


def guard(f):
    try: return f()
    except Exception as e: return 'raises ' + type(e).__name__
def r(x): return round(float(x), 5)
def state(ob):
    out = []
    for s in ob.data.splines:
        d = {'t': s.type, 'c': [s.use_cyclic_u, s.use_endpoint_u, s.use_bezier_u], 'o': s.order_u, 'res': s.resolution_u, 'sm': s.use_smooth}
        if s.type == 'BEZIER': d['p'] = [[r(x) for x in (*p.handle_left, *p.co, *p.handle_right)] for p in s.bezier_points]; d['h'] = [[p.handle_left_type, p.handle_right_type] for p in s.bezier_points]; d['s'] = [[p.select_left_handle, p.select_control_point, p.select_right_handle, p.hide] for p in s.bezier_points]; q = s.bezier_points
        else: d['p'] = [[r(x) for x in p.co] for p in s.points]; d['s'] = [[p.select, p.hide] for p in s.points]; q = s.points
        d['rt'] = [[r(p.radius), r(p.tilt)] for p in q]; out.append(d)
    return out


def make(kinds, pick, cyclic=()):
    """A curve with the given splines ('BEZIER:5', with a handle type 'BEZIER:5:AUTO'); `pick` holds (spline, point) pairs, or 'ALL'."""
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    for o in list(D.objects): D.objects.remove(o)
    for c in list(D.curves): D.curves.remove(c)
    R = random.Random(3); c = D.curves.new('c', 'CURVE'); c.dimensions = '3D'
    for k, kind in enumerate(kinds):
        t, n, *h = kind.split(':'); n = int(n); s = c.splines.new(t); P = [(i + R.uniform(-.3, .3), k * 3 + R.uniform(-1, 1), R.uniform(-.5, .5)) for i in range(n)]
        if t == 'BEZIER':
            s.bezier_points.add(n - 1)
            for i, (p, a) in enumerate(zip(s.bezier_points, P)): p.co = a; p.handle_left = [a[0] - .3, a[1] - .1, a[2]]; p.handle_right = [a[0] + .35, a[1] + .2, a[2] + .1]; p.handle_left_type = p.handle_right_type = h[0] if h else 'FREE'; p.radius = 1 + .1 * i; p.tilt = .2 * i
        else:
            s.points.add(n - 1)
            for i, (p, a) in enumerate(zip(s.points, P)): p.co = (*a, 1); p.radius = 1 + .1 * i; p.tilt = .2 * i
        s.use_cyclic_u = k in cyclic
    o = D.objects.new('c', c); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); O.object.mode_set(mode='EDIT'); O.curve.select_all(action='DESELECT')
    for k, s in enumerate(c.splines):
        for i, p in enumerate(s.bezier_points if s.type == 'BEZIER' else s.points):
            on = pick == 'ALL' or (k, i) in pick
            if s.type == 'BEZIER': p.select_control_point = p.select_left_handle = p.select_right_handle = on
            else: p.select = on
    return o


def run(name, kinds, pick, f, cyclic=()):
    o = make(kinds, pick, cyclic)
    def go(): x = f(); return [sorted(x) if isinstance(x, set) else x, state(C.object if C.object else o)]
    fact('c.' + name, guard(go))


def obj(name, f):
    def go(): O.object.select_all(action='DESELECT'); x = f(); ob = C.object; return [sorted(x), ob.type, ob.data.dimensions, [r(v) for v in (*ob.location, *ob.rotation_euler, *ob.scale)], state(ob)]
    make(['POLY:2'], []); O.object.mode_set(mode='OBJECT'); fact('p.' + name, guard(go))
for n in ('bezier_curve', 'bezier_circle', 'nurbs_curve', 'nurbs_circle', 'nurbs_path'): op = getattr(U, f'primitive_{n}_add'); obj(n, lambda: op()); obj(n + '.at', lambda: op(radius=2.5, location=(1, 2, 3), rotation=(.3, .4, .5))); obj(n + '.edit', lambda: op(enter_editmode=True, scale=(1, 2, 3)))
run('padd', ['BEZIER:3'], [(0, 1)], lambda: U.primitive_bezier_circle_add(radius=2, location=(1, 0, 0)))
B, P, N = 'BEZIER:6', 'POLY:6', 'NURBS:6'; ALL3 = [B, P, N]; MID = [(k, i) for k in range(3) for i in (2, 3)]; END = [(k, 5) for k in range(3)]; ONE = [(k, 2) for k in range(3)]
for a in ('SELECT', 'DESELECT', 'INVERT', 'TOGGLE'): run('all' + a, ALL3, MID, lambda: U.select_all(action=a))
for n in ('de_select_first', 'de_select_last', 'select_next', 'select_previous', 'select_more', 'select_linked'): run(n, ALL3, MID, lambda: getattr(U, n)()); run(n + '.c', ALL3, MID + [(0, 0), (1, 4)], lambda: getattr(U, n)(), cyclic=(0, 1, 2))
for n in ('de_select_first', 'de_select_last'): run(n + '.all', ALL3, 'ALL', lambda: getattr(U, n)())
for t in ('AUTOMATIC', 'VECTOR', 'ALIGNED', 'FREE_ALIGN', 'TOGGLE_FREE_ALIGN'):
    for h in ('FREE', 'AUTO', 'VECTOR'): run(f'handle{t}.{h}', [f'BEZIER:6:{h}'], [(0, 0), (0, 2), (0, 3)], lambda: U.handle_type_set(type=t))
    run(f'handle{t}.c', ['BEZIER:5'], 'ALL', lambda: U.handle_type_set(type=t), cyclic=(0,))
for c in ((), (0, 1, 2)):
    k = 'c' if c else 'o'
    for t in ('VERT', 'SEGMENT'): run(f'del{t}.{k}', ALL3, MID, lambda: U.delete(type=t), c); run(f'del{t}1.{k}', ALL3, ONE, lambda: U.delete(type=t), c); run(f'del{t}all.{k}', ALL3, 'ALL', lambda: U.delete(type=t), c); c or run(f'del{t}2.{k}', ALL3, MID + END, lambda: U.delete(type=t), c)
    run(f'diss.{k}', [P, N], [(0, 2), (0, 3), (1, 2)], lambda: U.dissolve_verts(), c); run(f'cyc.{k}', ALL3, MID, lambda: U.cyclic_toggle(), c); run(f'switch.{k}', ALL3, MID, lambda: U.switch_direction(), c); run(f'dup.{k}', ALL3, MID, lambda: U.duplicate(), c); run(f'dupall.{k}', ALL3, 'ALL', lambda: U.duplicate(), c)
    run(f'split.{k}', ALL3, MID, lambda: U.split(), c); run(f'ext.{k}', ALL3, END, lambda: U.extrude(), c); run(f'extmid.{k}', ALL3, ONE, lambda: U.extrude(), c)
    for n in (1, 3): run(f'sub{n}.{k}', ALL3 if n == 1 else [B], MID, lambda: U.subdivide(number_cuts=n), c); run(f'suball{n}.{k}', ALL3 if n == 1 else [B], 'ALL', lambda: U.subdivide(number_cuts=n), c)
    for a in ('BEZIER', 'POLY', 'NURBS'):
        for b in ('BEZIER', 'POLY', 'NURBS'): run(f'type{a}{b}.{k}', [a + ':6'], 'ALL', lambda: U.spline_type_set(type=b), c); run(f'type{a}{b}h.{k}', [a + ':6'], 'ALL', lambda: U.spline_type_set(type=b, use_handles=True), c)
    for n in ('smooth', 'smooth_weight', 'smooth_radius', 'smooth_tilt'): run(f'{n}.{k}', ALL3, MID, lambda: getattr(U, n)(), c); run(f'{n}all.{k}', ALL3, 'ALL', lambda: getattr(U, n)(), c)
    run(f'hide.{k}', ALL3, MID, lambda: U.hide(), c); run(f'hideun.{k}', ALL3, MID, lambda: U.hide(unselected=True), c); run(f'reveal.{k}', ALL3, MID, lambda: (U.hide(), U.reveal())[1], c)
run('extmove', ALL3, END, lambda: U.extrude_move(TRANSFORM_OT_translate={'value': (1, 0, .5)})); run('extfirst', ALL3, [(0, 0), (1, 0), (2, 0)], lambda: U.extrude()); run('dupmove', ALL3, 'ALL', lambda: U.duplicate_move(TRANSFORM_OT_translate={'value': (0, 0, 1)}))
for a in ('BEZIER', 'POLY', 'NURBS'):
    for i, e in enumerate((((0, 5), (1, 0)), ((0, 0), (1, 0)), ((0, 5), (1, 3)), ((0, 0), (1, 3)))): run(f'seg{a}{i}', [a + ':6', a + ':4'], e, lambda: U.make_segment())
    run(f'segself{a}', [a + ':6'], [(0, 0), (0, 5)], lambda: U.make_segment())
run('segmix', ['BEZIER:3', 'POLY:4'], [(0, 2), (1, 0)], lambda: U.make_segment()); run('radius', ALL3, MID, lambda: U.radius_set(radius=2.5)); run('tilt', ALL3, MID, lambda: U.tilt_clear()); run('flat', ALL3, 'ALL', lambda: U.shade_flat()); run('smoothsh', ALL3, 'ALL', lambda: (U.shade_flat(), U.shade_smooth())[1]); run('normals', ALL3, MID, lambda: U.normals_make_consistent()); run('normalsh', ALL3, MID, lambda: U.normals_make_consistent(calc_length=True))
run('nth', ALL3, 'ALL', lambda: U.select_nth(skip=1, nth=1)); run('vadd', ALL3, [(0, 5)], lambda: U.vertex_add(location=(7, 1, 0))); run('vaddp', ALL3, [(1, 5)], lambda: U.vertex_add(location=(7, 1, 0))); run('vaddn', ALL3, [], lambda: U.vertex_add(location=(7, 1, 0)))
def sep(): x = U.separate(); O.object.mode_set(mode='OBJECT'); fact('c.sepall', [[o.name, state(o)] for o in sorted(D.objects, key=lambda o: o.name)]); return x
run('sep', ALL3, [(1, 2), (2, 3)], sep)


# joining objects: splines go to where they are, materials are put together
def joined():
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    for o in list(D.objects): D.objects.remove(o)
    ms = [D.materials.new(n) for n in 'xyz']; obs = []
    for k, (f, at, slots) in enumerate(((U.primitive_bezier_curve_add, (1, 2, 3), ms[:1]), (U.primitive_nurbs_circle_add, (-1, 0, 2), ms[1:]), (U.primitive_bezier_circle_add, (0, 3, 0), ms[:2]))):
        f(location=at, rotation=(.3 * k, .2, .5)); o = C.object; o.scale = (1, 1 + k, .5); [o.data.materials.append(m) for m in slots]; o.data.splines[0].material_index = len(slots) - 1; obs.append(o)
    for o in obs: o.select_set(True)
    C.view_layer.objects.active = obs[0]; C.view_layer.update(); x = O.object.join(); return [sorted(x), state(obs[0]), [m.name for m in obs[0].data.materials], [s.material_index for s in obs[0].data.splines], len(D.objects)]
fact('c.join', joined())
