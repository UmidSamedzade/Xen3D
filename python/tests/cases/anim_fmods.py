# F-curve modifiers of every kind: alone, stacked, with influence and restricted ranges.
import bpy, random
R = random.Random(3); u = R.uniform
a = bpy.data.actions.new('a'); s = a.slots.new('OBJECT', 'o'); cb = a.layers.new('l').strips.new(type='KEYFRAME').channelbag(s, ensure=True)
def cv(keys=((1, 0), (11, 5), (21, -3)), interp='LINEAR'):
    for c in list(cb.fcurves): cb.fcurves.remove(c)
    c = cb.fcurves.new('location', index=0)
    for f, v in keys: c.keyframe_points.insert(f, v).interpolation = interp
    return c
T = [-60, -59, -39.5, -20, -19, -13.3, 0, 1, 5.5, 11, 14, 21, 21.1, 22.25, 31, 40.7, 41, 41.1, 61, 62, 81, 85.5]
def show(n, c): fact(n, [c.evaluate(t) for t in T])
def put(m, **kw):
    for k, v in kw.items(): setattr(m, k, v)
    return m
for M in ('REPEAT', 'REPEAT_OFFSET', 'MIRROR', 'NONE'):
    for n in range(4): c = cv(); put(c.modifiers.new('CYCLES'), mode_before=M, mode_after=M, cycles_before=n, cycles_after=n); show(f'cycles {M} {n}', c)
c = cv(); c.extrapolation = 'LINEAR'; put(c.modifiers.new('CYCLES'), cycles_after=1, mode_before='NONE'); show('cycles on a linear curve', c)
c = cv(((5, 2),)); c.modifiers.new('CYCLES'); show('cycles of one key', c)
c = cv(); m = c.modifiers.new('GENERATOR'); fact('generator', [m.name, m.type, m.is_valid, m.active, m.poly_order, list(m.coefficients), m.use_additive, m.influence, m.mode]); m.poly_order = 2; fact('order 2', list(m.coefficients)); m.coefficients = (1, 2, .5); show('generator 2', c); m.use_additive = True; show('generator added', c)
c = cv(); m = put(c.modifiers.new('GENERATOR'), mode='POLYNOMIAL_FACTORISED', poly_order=2); fact('factorised', list(m.coefficients)); m.coefficients = (1, 2, 3, 4); show('factorised values', c)
for f in ('SIN', 'COS', 'TAN', 'SQRT', 'LN', 'SINC'):
    for add in (False, True): c = cv(); put(c.modifiers.new('FNGENERATOR'), function_type=f, amplitude=2, phase_multiplier=.7, phase_offset=.3, value_offset=.1, use_additive=add); show(f'function {f} {add}', c)
c = cv(); m = c.modifiers.new('ENVELOPE'); show('empty envelope', c); p = m.control_points.add(5); fact('new point', [p.frame, p.min, p.max]); p.min = -2; p.max = 3; show('envelope 1', c); p = m.control_points.add(15); p.min = -4; p.max = 1; m.reference_value = 1; show('envelope 2', c)
p = m.control_points.add(9); put(p, min=-1, max=7); fact('points', [(p.frame, p.min, p.max) for p in m.control_points]); show('envelope 3', c); m.control_points.remove(m.control_points[0]); fact('points left', len(m.control_points)); show('envelope 4', c)
c = cv(); put(c.modifiers.new('LIMITS'), use_min_x=True, use_max_x=True, use_min_y=True, use_max_y=True, min_x=3, max_x=17, min_y=-.5, max_y=2); show('limits', c)
c = cv(); m = c.modifiers.new('STEPPED'); show('stepped', c); put(m, frame_step=5, frame_offset=2); show('stepped 5 2', c); put(m, use_frame_start=True, frame_start=4, use_frame_end=True, frame_end=15); show('stepped range', c)
for bt in ('REPLACE', 'ADD', 'SUBTRACT', 'MULTIPLY'): c = cv(); put(c.modifiers.new('NOISE'), blend_type=bt); show(f'noise {bt}', c)
for i, kw in enumerate((dict(scale=3.), dict(phase=2.5), dict(offset=4.5), dict(depth=1), dict(depth=2, lacunarity=1.7, roughness=.8), dict(strength=3.), dict(depth=3, scale=7.7, phase=-3.3, offset=11))): c = cv(); put(c.modifiers.new('NOISE'), **kw); show(f'noise {i}', c)
c = cv(); m = put(c.modifiers.new('GENERATOR'), coefficients=(10, 0), use_influence=True, influence=.25); show('influence', c); put(m, use_restricted_range=True, frame_start=3, frame_end=17, blend_in=4, blend_out=5); show('influence in a range', c); m.use_influence = False; show('range', c); m.mute = True; show('muted', c)
c = cv(); m = put(c.modifiers.new('CYCLES'), use_restricted_range=True, frame_start=15, frame_end=50, blend_out=10); show('cycles in a range', c); put(m, use_influence=True, influence=.5); show('half cycles', c); put(m, mode_before='REPEAT_OFFSET', mode_after='REPEAT_OFFSET'); show('half cycles with offset', c)
c = cv(); m = c.modifiers.new('SMOOTH'); fact('smooth', [m.is_valid, m.sigma, m.filter_width]); show('smooth 0', c); m.sigma = 2; show('smooth 1', c); m.filter_width = 20; show('smooth 2', c)
c = cv(); c.modifiers.new('GENERATOR'); c.modifiers.new('CYCLES'); c.modifiers.new('SMOOTH'); fact('valid', [(m.type, m.is_valid) for m in c.modifiers]); show('out of place', c)
c = cv(); c.keyframe_points.clear(); put(c.modifiers.new('GENERATOR'), coefficients=(1, 2)); show('no keys', c); fact('is_empty', c.is_empty)
KIN = ['GENERATOR', 'FNGENERATOR', 'LIMITS', 'STEPPED', 'NOISE', 'ENVELOPE']
for n in range(30):
    c = cv([(i * u(3, 9), u(-4, 4)) for i in range(5)], R.choice(('BEZIER', 'LINEAR', 'BOUNCE', 'ELASTIC', 'BACK')))
    if R.random() < .5: put(c.modifiers.new('CYCLES'), mode_before=R.choice(('REPEAT', 'REPEAT_OFFSET', 'MIRROR')), mode_after=R.choice(('REPEAT', 'REPEAT_OFFSET', 'MIRROR', 'NONE')), cycles_after=R.randrange(3))
    for i in range(R.randrange(1, 4)):
        k = R.choice(KIN); m = c.modifiers.new(k)
        if k == 'GENERATOR': put(m, coefficients=(u(-1, 1), u(-.2, .2)), use_additive=True)
        if k == 'FNGENERATOR': put(m, amplitude=u(0, 2), phase_multiplier=u(.1, 1), use_additive=True)
        if k == 'LIMITS': put(m, use_min_y=True, min_y=u(-3, 0), use_max_x=True, max_x=u(5, 50))
        if k == 'STEPPED': put(m, frame_step=u(1, 6), frame_offset=u(-3, 3))
        if k == 'NOISE': put(m, scale=u(1, 9), depth=R.randrange(3), blend_type=R.choice(('REPLACE', 'ADD', 'MULTIPLY')))
        if k == 'ENVELOPE': q = m.control_points.add(u(0, 5)); put(q, min=-2, max=1.5); q = m.control_points.add(u(10, 20)); put(q, min=-1, max=3)
        if R.random() < .4: put(m, use_influence=True, influence=u(0, 1))
        if R.random() < .4: put(m, use_restricted_range=True, frame_start=u(-10, 10), frame_end=u(15, 60), blend_in=u(0, 5), blend_out=u(0, 9))
    show(f'stack {n}', c)
o = bpy.data.objects.new('o', None); bpy.context.collection.objects.link(o); ad = o.animation_data_create(); ad.action = a; ad.action_slot = s
c = cv(); put(c.modifiers.new('CYCLES'), mode_after='REPEAT_OFFSET'); r = []
for f in (5, 30, 55): bpy.context.scene.frame_set(f); r.append(o.location.x)
fact('on an object', r)
d = o.driver_add('location', 1); fact('driver curve', [[tuple(k.co) for k in d.keyframe_points], d.extrapolation, [m.type for m in d.modifiers]]); d.driver.expression = 'frame'
F = bpy.context.scene.frame_set
F(7); fact('driven', o.location.y); m = d.modifiers.new('GENERATOR'); m.coefficients = (1, 2); F(8); fact('driven through a line', o.location.y)
d.modifiers.remove(m); F(9); fact('driven plain', o.location.y); put(d.modifiers.new('LIMITS'), use_max_y=True, max_y=3); F(10); fact('driven to a limit', o.location.y); d.modifiers.remove(d.modifiers[0]); d.keyframe_points.clear(); F(11); fact('driven without keys', o.location.y)
d.keyframe_points.insert(0, 5); d.keyframe_points.insert(10, 7); F(5); fact('driven through keys', o.location.y); F(20); fact('driven past keys', o.location.y)
# Handles of the end keys of repeating curves
for i in range(16):
    o = bpy.data.objects.new('ends', None); bpy.context.collection.objects.link(o)
    for f, v in ((3.36, -.19), (9.28, 2.96), (12.53, -.7), (21.13, -.82 if i % 2 else -.19)): o.location.x = v; o.keyframe_insert('location', index=0, frame=f)
    c = o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves[0]; k = c.keyframe_points; kinds = ('AUTO', 'AUTO_CLAMPED'); a, z = kinds[i // 2 % 2], kinds[i // 4 % 2]
    k[0].handle_left_type = k[0].handle_right_type = a; k[3].handle_left_type = k[3].handle_right_type = z
    if i >= 8: c.auto_smoothing = 'NONE'
    c.modifiers.new('CYCLES'); c.update(); fact(f'ends {i} {a} {z} {c.auto_smoothing}~', [[*p.handle_left, *p.handle_right] for p in k])
