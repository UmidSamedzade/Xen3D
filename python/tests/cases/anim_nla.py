# NLA: tracks, strips, blending, extrapolation, strip time, solo and mute, the action on top; then random stacks.
import bpy, random
R = random.Random(11); u = R.uniform; S = bpy.context.scene
def act(name, keys, interp='LINEAR'):
    a = bpy.data.actions.new(name); s = a.slots.new('OBJECT', 'o'); cb = a.layers.new('l').strips.new(type='KEYFRAME').channelbag(s, ensure=True)
    for (p, i), ks in keys.items():
        c = cb.fcurves.new(p, index=i)
        for f, v in ks: c.keyframe_points.insert(f, v).interpolation = interp
    return a
def ob(n): o = bpy.data.objects.new(n, None); S.collection.objects.link(o); return o
def st(s): return [s.name, s.type, s.frame_start, s.frame_end, s.action_frame_start, s.action_frame_end, s.scale, s.repeat, s.extrapolation, s.blend_type, s.blend_in, s.blend_out, s.influence, s.strip_time, s.mute, s.use_reverse, s.select, s.active]
def run(n, o, T):
    r = []
    for t in T: S.frame_set(int(t // 1), subframe=t % 1); r.append([*o.location, *o.scale, *o.rotation_euler])
    fact(n, r)
A = act('A', {('location', 0): [(1, 0), (11, 10)], ('location', 1): [(1, 2), (6, 4)]}); B = act('B', {('location', 0): [(5, 3), (15, -5)], ('scale', 0): [(5, 2), (15, 3)]})
o = ob('o'); d = o.animation_data_create(); fact('settings', [d.use_nla, d.action_influence, d.action_blend_type, d.action_extrapolation, d.use_tweak_mode])
t = d.nla_tracks.new(); fact('track', [t.name, t.is_solo, t.mute, t.lock, t.select, t.active, len(t.strips), d.nla_tracks.active == t])
s = t.strips.new('one', 10, A); fact('strip', st(s)); fact('strip slot', [s.action == A, s.action_slot.identifier, s.last_slot_identifier, len(s.action_suitable_slots), s.use_sync_length, s.use_animated_influence, s.use_animated_time, s.use_auto_blend])
T = [1, 9, 10, 12.5, 15, 20, 20.5, 25, 33, 40, 50]; run('one', o, T); q = t.strips.new('one', 30, B); fact('second', [st(x) for x in t.strips]); run('two', o, T)
attempt('no room', lambda: t.strips.new('x', 25, A)); fact('strips', t.strips.keys())
for e in ('NOTHING', 'HOLD_FORWARD', 'HOLD'): s.extrapolation = e; run('extrapolation ' + e, o, T)
s.frame_start = 2; fact('frame_start', st(s)); s.frame_end = 50; fact('frame_end', st(s)); s.frame_end = 1; fact('frame_end low', st(s)); s.frame_end = 12; s.frame_start_ui = 6; fact('start ui', st(s)); s.frame_end_ui = 20; fact('end ui', st(s)); s.frame_start_ui = 90; fact('start ui far', st(s)); s.frame_start_ui = 1
s.action_frame_end = 11; fact('action end', st(s)); s.scale = 1.5; fact('scale', st(s)); run('scaled', o, T); s.repeat = 1.7; fact('repeat', st(s)); run('repeated', o, T); s.frame_end_ui = 22; fact('repeat by end', st(s)); s.scale = 5; fact('scale too much', st(s)); s.scale = .5; s.repeat = 2; s.use_reverse = True; run('reversed', o, T); s.action_frame_start = 4; fact('action start', st(s)); run('part', o, T)
s.use_reverse = False; s.blend_in = 3; s.blend_out = 4; fact('fades', st(s)); s.blend_in = 100; fact('fade long', st(s)); s.blend_in = 2; s.blend_out = 3; run('faded', o, [*T, 2, 3, 6, 7])
s.mute = True; run('strip off', o, T); s.mute = False; t.mute = True; run('track off', o, T); t.mute = False
t2 = d.nla_tracks.new(); fact('names', d.nla_tracks.keys()); z = t2.strips.new('one', 6, act('C', {('location', 0): [(1, 1), (21, 2)], ('scale', 0): [(1, 1.5), (21, .5)], ('rotation_euler', 2): [(1, 0), (21, 1)]})); fact('unique', z.name)
for b in ('REPLACE', 'ADD', 'SUBTRACT', 'MULTIPLY', 'COMBINE'): z.blend_type = b; run('blend ' + b, o, T)
z.use_animated_influence = True; fact('own curve', [(c.data_path, c.array_index, [tuple(k.co) for k in c.keyframe_points]) for c in z.fcurves]); c = z.fcurves.find('influence'); c.keyframe_points.insert(6, .2); c.keyframe_points.insert(26, .9); run('own influence', o, T)
z.use_animated_time = True; c = z.fcurves.find('strip_time'); fact('time curve', [tuple(k.co) for k in c.keyframe_points]); c.keyframe_points.insert(6, 3); c.keyframe_points.insert(26, 30); run('own time', o, T); z.use_animated_time_cyclic = True; run('own time cyclic', o, T)
d.action = B; run('action', o, T); d.action_influence = .3; run('action weak', o, T)
for b in ('ADD', 'SUBTRACT', 'MULTIPLY', 'COMBINE'): d.action_blend_type = b; run('action ' + b, o, T)
for e in ('NOTHING', 'HOLD_FORWARD'): d.action_extrapolation = e; run('action ' + e, o, T)
t.is_solo = True; fact('solo', [x.is_solo for x in d.nla_tracks]); run('solo', o, T); t.is_solo = False; d.use_nla = False; run('no nla', o, T); d.use_nla = True
t3 = d.nla_tracks.new(prev=t); fact('new after', d.nla_tracks.keys()); d.nla_tracks.remove(t3); t.strips.remove(q); fact('removed', [t.strips.keys(), d.nla_tracks.keys()]); run('fewer', o, T)
def quat(n, o, T):
    r = []
    for t in T: S.frame_set(t); r.append(o.matrix_basis.to_quaternion())
    fact(n, r)
def rot(name): return act(name, {('rotation_quaternion', i): [(1, u(-1, 1)), (11, u(-1, 1)), (21, u(-1, 1))] for i in range(4)})
o = ob('q'); o.rotation_mode = 'QUATERNION'; d = o.animation_data_create(); a = d.nla_tracks.new().strips.new('a', 1, rot('q1')); b = d.nla_tracks.new().strips.new('b', 6, rot('q2'))
for m in ('REPLACE', 'COMBINE'):
    for f in (0, 9): b.blend_type = m; b.blend_in = f; quat(f'quaternions {m} {f}', o, [1, 6, 9, 11, 16, 26, 30])
P = [('location', 0), ('location', 1), ('location', 2), ('scale', 0), ('scale', 1), ('scale', 2), ('rotation_euler', 0), ('rotation_euler', 1), ('rotation_euler', 2)]
for n in range(25):
    o = ob(f'r{n}'); d = o.animation_data_create(); acts = [act(f'r{n}{k}', {p: sorted((round(u(1, 30)), abs(u(-2, 3)) if p[0] == 'scale' else u(-2, 3)) for _ in range(R.randrange(1, 5))) for p in R.sample(P, R.randrange(1, 6))}, R.choice(('LINEAR', 'BEZIER'))) for k in range(4)]
    for k in range(R.randrange(1, 5)):
        t = d.nla_tracks.new(); f = R.randrange(1, 10)
        for j in range(R.randrange(1, 4)):
            s = t.strips.new('s', f, R.choice(acts)); s.scale = R.choice((1, .5, 1.3)); s.repeat = R.choice((1, 1, 2, 1.4)); s.blend_type = R.choice(('REPLACE', 'REPLACE', 'ADD', 'SUBTRACT', 'MULTIPLY', 'COMBINE')); s.extrapolation = R.choice(('HOLD', 'HOLD', 'NOTHING', 'HOLD_FORWARD')); s.use_reverse = R.random() < .2
            if R.random() < .5: s.blend_in = u(0, 6); s.blend_out = u(0, 6)
            f = int(s.frame_end) + R.randrange(1, 9)
        if R.random() < .1: t.mute = True
    if R.random() < .5: d.action = R.choice(acts); d.action_influence = u(0, 1); d.action_blend_type = R.choice(('REPLACE', 'ADD', 'MULTIPLY', 'COMBINE')); d.action_extrapolation = R.choice(('HOLD', 'NOTHING', 'HOLD_FORWARD'))
    fact(f'random strips {n}', [st(s) for t in d.nla_tracks for s in t.strips]); run(f'random {n}', o, [1, 3.5, 8, 11, 17.25, 24, 31, 44, 60])
