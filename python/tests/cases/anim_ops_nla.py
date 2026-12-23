# Operators of the NLA editor, of markers, and baking with visual keying.
import bpy, contextlib, math
D, C = bpy.data, bpy.context; S = C.scene
def editor(kind='NLA_EDITOR'):
    w = C.window_manager.windows
    if not len(w) or not w[0].screen: return contextlib.nullcontext()
    a = max(w[0].screen.areas, key=lambda a: a.width * a.height); a.type = kind
    return C.temp_override(window=w[0], area=a, region=[r for r in a.regions if r.type == 'WINDOW'][0])
def act(name, keys):
    a = D.actions.new(name); s = a.slots.new('OBJECT', 'Cube'); cb = a.layers.new('l').strips.new(type='KEYFRAME').channelbag(s, ensure=True)
    for i, ks in enumerate(keys):
        c = cb.fcurves.new('location', index=i)
        for f, v in ks: c.keyframe_points.insert(f, v)
    return a
o = D.objects['Cube']; n0 = [0]
def fresh():
    n0[0] += 1; o.animation_data_clear(); d = o.animation_data_create(); [D.actions.remove(a) for a in list(D.actions)]
    A, B = act('A', [[(1, 0), (11, 5)]]), act('B', [[(1, 2), (21, 0)], [(1, 0), (6, 3)]])
    t = d.nla_tracks.new(); t.name = 'low'; s1 = t.strips.new('a', 5, A); s2 = t.strips.new('b', 20, B); t2 = d.nla_tracks.new(); t2.name = 'high'; s3 = t2.strips.new('c', 12, A)
    for t in d.nla_tracks: t.select = False
    return d
def pick(d, *names):
    for t in d.nla_tracks:
        for s in t.strips: s.select = s.name in names
def show(n, d=None):
    d = o.animation_data
    f = lambda s: [s.name, s.type, round(s.frame_start, 3), round(s.frame_end, 3), s.action.name if s.action else None, round(s.action_frame_start, 3), round(s.action_frame_end, 3), round(s.scale, 4), round(s.repeat, 3), s.mute, s.select, s.extrapolation, s.blend_type, [f(x) for x in s.strips]]
    fact(n, [d.action.name if d.action else None, d.use_tweak_mode, [[t.name, t.mute, t.is_solo, t.lock, [f(s) for s in t.strips]] for t in d.nla_tracks]])
def run(name, names=(), label='', prep=None, frame=15, **kw):
    d = fresh(); pick(d, *names); S.frame_set(frame); prep and prep(d)
    with editor():
        try: getattr(bpy.ops.nla, name)(**kw)
        except (RuntimeError, TypeError) as e: fact(f'{name} {names} {label} {kw} fails', type(e).__name__)
    show(f'{name} {names} {label} {kw}')
run('delete', ('b',)); run('delete', ('a', 'c')); run('duplicate', ('a',)); run('duplicate', ('a',), linked=True); run('mute_toggle', ('a', 'b')); run('mute_toggle', ('a',), 'muted', lambda d: setattr(d.nla_tracks[0].strips[0], 'mute', True))
run('split', ('b',), frame=30); run('split', ('a', 'b', 'c'), frame=17); run('split', ('b',), 'scaled', lambda d: (setattr(d.nla_tracks[0].strips[1], 'scale', 2), setattr(d.nla_tracks[0].strips[1], 'blend_out', 5)), frame=30); run('split', ('b',), 'repeated', lambda d: setattr(d.nla_tracks[0].strips[1], 'repeat', 3), frame=50)
run('swap', ('a', 'b')); run('swap', ('a',)); run('move_up', ('a',)); run('move_down', ('c',)); run('move_down', ('c',), 'full', frame=1); run('move_up', ('c',))
run('meta_add', ('a', 'b')); run('meta_add', ('b',)); run('transition_add', ('a', 'b')); run('transition_add', ('a', 'c'))
def metas(d):
    pick(d, 'a', 'b')
    with editor(): bpy.ops.nla.meta_add()
run('meta_remove', (), 'made', metas)
run('apply_scale', ('b',), 'scaled', lambda d: setattr(d.nla_tracks[0].strips[1], 'scale', 2)); fact('keys applied', [[a.name, [[tuple(k.co) for k in c.keyframe_points] for c in a.layers[0].strips[0].channelbags[0].fcurves]] for a in D.actions])
run('clear_scale', ('b',), 'scaled', lambda d: setattr(d.nla_tracks[0].strips[1], 'scale', 2)); run('snap', ('a',), type='CFRA'); run('snap', ('b',), type='CFRA', frame=25); run('snap', ('a',), 'near', lambda d: setattr(d.nla_tracks[0].strips[0], 'frame_start_raw', 5.4), type='NEAREST_FRAME'); run('snap', ('a',), type='NEAREST_SECOND')
for a in ('SELECT', 'DESELECT', 'INVERT', 'TOGGLE'): run('select_all', ('a',), action=a)
for m in ('LEFT', 'RIGHT', 'CHECK'): run('select_leftright', ('a',), mode=m, frame=14)
run('select_leftright', ('a',), mode='RIGHT', extend=True, frame=14); run('make_single_user', ('a', 'c'), confirm=False); fact('actions', sorted(a.name for a in D.actions))
def tr(d): d.nla_tracks[0].select = True
run('tracks_add', (), 'one selected', tr); run('tracks_add', (), 'above', tr, above_selected=True); run('tracks_delete', (), 'one selected', tr)
def mods(d): pass
run('fmodifier_add', ('a',), type='NOISE', only_active=False); fact('strip modifiers', [[m.type for m in s.modifiers] for t in o.animation_data.nla_tracks for s in t.strips])
def own(d): d.action = D.actions['B']
for i in (0, 1, 2): run('action_pushdown', (), f'track {i}', own, track_index=i)
run('action_unlink', (), 'own', own); run('actionclip_add', (), 'selected', tr, action='B'); run('actionclip_add', (), 'selected, no room', tr, action='B', frame=1); run('previewrange_set', ('a',)); fact('preview', [S.use_preview_range, S.frame_preview_start, S.frame_preview_end]); S.use_preview_range = False
def longer(d): c = D.actions['A'].layers[0].strips[0].channelbags[0].fcurves[0]; c.keyframe_points.insert(31, 0)
run('action_sync_length', ('a',), 'longer', longer, active=False)
def tweak(d):
    s = d.nla_tracks[1].strips[0]; pick(d, 'c'); S.frame_set(15)
d = fresh(); pick(d, 'c'); S.frame_set(15)
for t in d.nla_tracks: t.select = t.name == 'high'
try: d.use_tweak_mode = True; show('tweak by property')
except Exception as e: fact('tweak by property', type(e).__name__)
try: d.use_tweak_mode = False; show('tweak off by property')
except Exception as e: fact('tweak off', type(e).__name__)
# Action editor: pushing down and stashing
def aed(n, f, own_=True):
    d = fresh(); S.frame_set(15); d.action = D.actions['B'] if own_ else None
    with editor('DOPESHEET_EDITOR'):
        try: C.area and setattr(C.area.spaces[0], 'mode', 'ACTION')
        except Exception: pass
        try: f()
        except RuntimeError as e: fact(n + ' fails', type(e).__name__)
    show(n); fact(n + ' actions', sorted([a.name, a.users, a.use_fake_user] for a in D.actions))
aed('push_down', bpy.ops.action.push_down); aed('stash', bpy.ops.action.stash); aed('stash only', lambda: bpy.ops.action.stash(create_new=False)); aed('stash_and_create', bpy.ops.action.stash_and_create); aed('new', bpy.ops.action.new); aed('new without', bpy.ops.action.new, False); aed('unlink', bpy.ops.action.unlink)
# Markers
M = S.timeline_markers; marks = lambda n: fact(n, [[m.name, m.frame, m.select, m.camera and m.camera.name] for m in M]); S.frame_set(7)
with editor('DOPESHEET_EDITOR'):
    bpy.ops.marker.add(); S.frame_set(12); bpy.ops.marker.add(); marks('added'); bpy.ops.marker.rename(name='cut'); marks('renamed'); bpy.ops.marker.move(frames=5); marks('moved'); bpy.ops.marker.duplicate(frames=10); marks('duplicated'); bpy.ops.marker.select_all(action='INVERT'); marks('inverted')
    for a in ('SELECT', 'DESELECT', 'TOGGLE'): bpy.ops.marker.select_all(action=a); marks('all ' + a)
    bpy.ops.marker.select_leftright(mode='RIGHT', extend=False); marks('right'); bpy.ops.marker.delete(confirm=False); marks('deleted'); S.frame_set(7)
    bpy.ops.marker.add(); marks('same frame')
    cam = D.objects['Camera']; C.view_layer.objects.active = cam; bpy.ops.marker.camera_bind(); marks('bound'); fact('scene camera', S.camera.name)
    o2 = D.objects.new('c2', D.cameras[0]); S.collection.objects.link(o2); C.view_layer.objects.active = o2; S.frame_set(20); bpy.ops.marker.camera_bind(); marks('bound again'); r = []
    for f in (1, 7, 19, 20, 40): S.frame_set(f); r.append(S.camera.name)
    fact('cameras', r); T = D.scenes.new('other'); bpy.ops.marker.select_all(action='SELECT'); bpy.ops.marker.make_links_scene(scene='other'); fact('linked', [[m.name, m.frame] for m in T.timeline_markers])
# Baking
o.animation_data_clear(); bpy.ops.object.select_all(action='DESELECT'); p = D.objects.new('p', None); S.collection.objects.link(p); o.parent = p; p.rotation_euler = (.2, .3, .4); p.location = (1, 2, 3); p.keyframe_insert('location', frame=1); p.location = (4, 0, 3); p.keyframe_insert('location', frame=9); c = o.constraints.new('LIMIT_LOCATION'); c.use_max_z = True; c.max_z = 3.2; o.location = (0, 0, 1); o.select_set(True); C.view_layer.objects.active = o
def baked(n, x):
    a = x.animation_data.action; fact(n, [a is not None, a and sorted([c.data_path, c.array_index, c.group.name if c.group else None, [[*k.co, k.interpolation] for k in c.keyframe_points]] for c in a.layers[0].strips[0].channelbags[0].fcurves), len(x.constraints), x.parent and x.parent.name])
def cube(l): o.animation_data_clear(); o.location = (0, 0, 1); o.rotation_euler = (0, 0, 0); o.scale = (1, 1, 1)
bpy.ops.nla.bake(frame_start=1, frame_end=9, step=4, bake_types={'OBJECT'}, channel_types={'LOCATION', 'ROTATION', 'SCALE'}); baked('bake plain', o); cube(0)
bpy.ops.nla.bake(frame_start=1, frame_end=9, step=4, visual_keying=True, bake_types={'OBJECT'}, channel_types={'LOCATION', 'ROTATION'}); baked('bake visual', o); cube(0)
bpy.ops.nla.bake(frame_start=1, frame_end=9, step=2, visual_keying=True, clean_curves=True, bake_types={'OBJECT'}, channel_types={'LOCATION', 'ROTATION', 'SCALE'}); baked('bake clean', o); cube(0)
bpy.ops.nla.bake(frame_start=1, frame_end=9, step=4, visual_keying=True, clear_constraints=True, clear_parents=True, bake_types={'OBJECT'}, channel_types={'LOCATION', 'ROTATION', 'SCALE'}); baked('bake and free', o)
a = D.armatures.new('a'); r = D.objects.new('r', a); S.collection.objects.link(r); bpy.ops.object.select_all(action='DESELECT'); r.select_set(True); C.view_layer.objects.active = r; bpy.ops.object.mode_set(mode='EDIT'); q = None
for i in range(3): b = a.edit_bones.new(f'b{i}'); b.head = (0, i * .3, i); b.tail = (0, i * .3 + .3, i + 1); b.parent = q; q = b
bpy.ops.object.mode_set(mode='POSE'); t = D.objects.new('t', None); S.collection.objects.link(t); t.location = (1, 0, 2); t.keyframe_insert('location', frame=1); t.location = (-1, 1, 2); t.keyframe_insert('location', frame=9); k = r.pose.bones['b1'].constraints.new('DAMPED_TRACK'); k.target = t; r.pose.bones['b2'].rotation_mode = 'XYZ'; r.pose.bones['b0'].scale = (1, 1.2, 1)
for b in r.pose.bones: b.select = b.name != 'b0'
for kw in (dict(visual_keying=True), dict(visual_keying=True, only_selected=False), dict(only_selected=False), dict(visual_keying=True, clear_constraints=True, only_selected=False)):
    r.animation_data_clear(); bpy.ops.nla.bake(frame_start=1, frame_end=9, step=8, bake_types={'POSE'}, channel_types={'LOCATION', 'ROTATION', 'SCALE'}, **kw)
    ac = r.animation_data.action; fact(f'pose bake {kw}', [sorted([c.data_path, c.array_index, c.group.name if c.group else None, [tuple(k.co) for k in c.keyframe_points]] for c in ac.layers[0].strips[0].channelbags[0].fcurves), [len(b.constraints) for b in r.pose.bones]]); S.frame_set(9); fact(f'pose after {kw}', [b.matrix for b in r.pose.bones])
