# Operators of the graph and action editors on one set of curves: what they leave behind. Each starts from the same keys.
import bpy, contextlib, random, math
D, C = bpy.data, bpy.context; S = C.scene
def editor(kind):
    w = C.window_manager.windows
    if not len(w) or not w[0].screen: return contextlib.nullcontext()
    a = max(w[0].screen.areas, key=lambda a: a.width * a.height); a.type = kind
    if kind == 'DOPESHEET_EDITOR': a.spaces[0].mode = 'ACTION'
    return C.temp_override(window=w[0], area=a, region=[r for r in a.regions if r.type == 'WINDOW'][0])
o = D.objects['Cube']; R = random.Random(4)
def fresh(keys=None, sel=None):
    a = o.animation_data_create(); old = a.action; a.action = None
    if old: D.actions.remove(old)
    ks = keys or [[(1, 0), (6, 3), (11, 2.5), (16, -4), (21, -4), (30, 1)], [(1, 1), (8, 2), (9, 2.001), (10, 2), (24, 8)]]
    for i, l in enumerate(ks):
        for f, v in l: o.location[i] = v; o.keyframe_insert('location', index=i, frame=f)
    o.animation_data.action.layers[0].strips[0].channelbags[0]; cs = curves()
    for c in cs:
        for j, k in enumerate(c.keyframe_points): b = sel is None or j in sel; k.select_control_point = k.select_left_handle = k.select_right_handle = b
        c.select = True
    return cs
def curves(): return list(o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves) if o.animation_data.action and len(o.animation_data.action.layers) and len(o.animation_data.action.layers[0].strips[0].channelbags) else []
def show(n, full=True):
    r = []
    for c in curves(): r.append([c.data_path, c.array_index, c.extrapolation, [[*k.co, *k.handle_left, *k.handle_right, k.interpolation, k.handle_left_type, k.easing, k.type, k.select_control_point] for k in c.keyframe_points] if full else [[*k.co, k.select_control_point] for k in c.keyframe_points]])
    fact(n + ('~' if 'samples_per_frame' in n else ''), r)
def run(name, kw={}, sel=None, full=True, keys=None, label='', frame=12):
    fresh(keys, sel); S.frame_set(frame); g, f = name.split('.')
    with editor('GRAPH_EDITOR' if g == 'graph' else 'DOPESHEET_EDITOR'):
        try: getattr(getattr(bpy.ops, g), f)(**kw)
        except (RuntimeError, TypeError) as e: fact(f'{name} {kw} {label} fails', type(e).__name__)
    show(f'{name} {kw} {sel} {label}', full)
A = {0, 2, 3}
for g in ('graph', 'action'):
    for t in ('CONSTANT', 'LINEAR', 'BEZIER', 'BOUNCE', 'SINE'): run(g + '.interpolation_type', {'type': t}, A)
    for t in ('AUTO', 'EASE_IN', 'EASE_OUT', 'EASE_IN_OUT'): run(g + '.easing_type', {'type': t}, A)
    for t in ('FREE', 'ALIGNED', 'VECTOR', 'AUTO', 'AUTO_CLAMPED'): run(g + '.handle_type', {'type': t}, A)
    for t in ('CONSTANT', 'LINEAR', 'MAKE_CYCLIC', 'CLEAR_CYCLIC'): run(g + '.extrapolation_type', {'type': t}, A)
    for t in ('CFRA', 'NEAREST_FRAME', 'NEAREST_SECOND', 'NEAREST_MARKER'): run(g + '.snap', {'type': t}, A, keys=[[(1.3, 0), (6.7, 3), (11, 2), (16.2, 5)]])
    for t in ('CFRA', 'XAXIS'): run(g + '.mirror', {'type': t}, A)
    for t in ('SELECT', 'DESELECT', 'INVERT', 'TOGGLE'): run(g + '.select_all', {'action': t}, A, False)
    for t in ('KEYS', 'CFRA', 'MARKERS_COLUMN'): run(g + '.select_column', {'mode': t}, {1}, False, frame=6)
    for t in ('LEFT', 'RIGHT', 'CHECK'): run(g + '.select_leftright', {'mode': t}, {1}, False)
    run(g + '.select_leftright', {'mode': 'RIGHT', 'extend': True}, {1}, False)
    for f in ('select_more', 'select_less'): run(f'{g}.{f}', {}, {1, 2, 3}, False)
    run(g + '.select_linked', {}, {1}, False); run(g + '.delete', {}, A); run(g + '.duplicate', {}, A); run(g + '.clean', {}, None); run(g + '.clean', {'threshold': .6}, None); run(g + '.clean', {'threshold': .6}, A); run(g + '.clean', {'channels': True}, None, keys=[[(1, 5), (8, 5), (12, 5)], [(1, 0), (5, 2)]]); run(g + '.bake_keys', {}, {1, 2, 3}); run(g + '.bake_keys', {}, None, keys=[[(1, 0), (4, 6), (9, 2)]])
    for t in ('ALL', 'SEL'): run(g + '.keyframe_insert', {'type': t}, A)
for t in ('BREAKDOWN', 'EXTREME'): run('action.keyframe_type', {'type': t}, A); run('action.select_by_type', {'type': t}, A, False)
for t in ('VALUE', 'HORIZONTAL'): run('graph.snap', {'type': t}, A)
for t in ('YAXIS', 'VALUE'): run('graph.mirror', {'type': t}, A)
# copy and paste
fresh(None, {1, 2})
with editor('GRAPH_EDITOR'): bpy.ops.graph.copy()
for kw in ({}, {'offset': 'NONE'}, {'offset': 'END'}, {'offset': 'RELATIVE'}, {'merge': 'OVER_ALL'}, {'merge': 'OVER_RANGE'}, {'merge': 'OVER_RANGE_ALL'}, {'value_offset': 'CFRA'}, {'value_offset': 'LEFT_KEY'}, {'value_offset': 'RIGHT_KEY'}): run('graph.paste', kw, frame=18)
for kw in ({}, {'offset': 'NONE', 'merge': 'OVER_ALL'}): run('action.paste', kw, frame=18)
# shaping
N = [[(i, math.sin(i * .7) * 3 + R.uniform(-1, 1)) for i in range(1, 31)]]; M = [[(1, 0), (4, 2), (8, 5), (10, 3), (15, 3.5), (22, -1), (24, 0)]]
run('graph.smooth', {}, None, keys=N); run('graph.smooth', {}, {2, 3, 4}, keys=M)
for kw in ({}, {'sigma': 1.5, 'filter_width': 4}, {'factor': .4}): run('graph.gaussian_smooth', kw, None, keys=N); run('graph.gaussian_smooth', kw, {2, 3, 4}, keys=M)
for kw in ({}, {'cutoff_frequency': 2, 'filter_order': 3}, {'samples_per_frame': 2, 'blend': .5}): run('graph.butterworth_smooth', kw, None, keys=N)
# Which keys go is each program's own choice: the number left is what was asked for.
for kw in ({'mode': 'RATIO', 'factor': .5}, {'mode': 'RATIO', 'factor': .8}, {'mode': 'ERROR', 'remove_error_margin': .5}, {'mode': 'ERROR', 'remove_error_margin': 2}):
    for keys, sel in ((N, None), (M, {1, 2, 3, 4, 5})):
        c = fresh(keys, sel); n = [len(x.keyframe_points) for x in c]
        with editor('GRAPH_EDITOR'): bpy.ops.graph.decimate(**kw)
        c = curves(); fact(f'decimate {kw} {sel}', [len(x.keyframe_points) for x in c] if kw['mode'] == 'RATIO' else [1 < len(x.keyframe_points) < k for x, k in zip(c, n)])
for f in ('breakdown', 'blend_to_neighbor', 'blend_to_default', 'ease', 'blend_offset', 'blend_to_ease', 'match_slope', 'shear', 'push_pull', 'scale_average', 'time_offset', 'scale_from_neighbor'):
    p = {'time_offset': 'frame_offset'}.get(f, 'factor')
    for v in ((3, -2) if f == 'time_offset' else (.3, -.6, 1.5)): run('graph.' + f, {p: v}, {2, 3, 4}, keys=M)
run('graph.shear', {'factor': .5, 'direction': 'FROM_RIGHT'}, {2, 3, 4}, keys=M); run('graph.scale_from_neighbor', {'factor': .5, 'anchor': 'RIGHT'}, {2, 3, 4}, keys=M); run('graph.ease', {'factor': .5, 'sharpness': 4}, {2, 3, 4}, keys=M)
for s in ('LEFT', 'RIGHT', 'BOTH'):
    for fl in (False, True): run('graph.equalize_handles', {'side': s, 'handle_length': 3, 'flatten': fl}, {1, 2, 4}, keys=M)
for s in ({'left_handle_action': 'SELECT', 'right_handle_action': 'KEEP', 'key_action': 'DESELECT'}, {'left_handle_action': 'DESELECT', 'right_handle_action': 'KEEP', 'key_action': 'KEEP'}):
    fresh(M, {1, 2}); 
    with editor('GRAPH_EDITOR'): bpy.ops.graph.select_key_handles(**s)
    fact(f'handles {s}', [[k.select_left_handle, k.select_control_point, k.select_right_handle] for k in curves()[0].keyframe_points])
# Euler angles that jump
a = o.animation_data; act = a.action; a.action = None; D.actions.remove(act)
for f, e in ((1, (0, 0, 0)), (5, (3, .2, 3)), (9, (-3, .1, -3)), (13, (.2, 2.9, .1)), (17, (3.3, .3, 3.2)), (21, (-2.9, .1, 3))): o.rotation_euler = e; o.keyframe_insert('rotation_euler', frame=f)
with editor('GRAPH_EDITOR'): bpy.ops.graph.euler_filter()
show('euler')
# modifiers
for k in ('NOISE', 'CYCLES'):
    fresh()
    with editor('GRAPH_EDITOR'): bpy.ops.graph.fmodifier_add(type=k)
    fact('modifiers ' + k, [[m.type for m in c.modifiers] for c in curves()])
with editor('GRAPH_EDITOR'):
    curves()[0].modifiers[0].cycles_after = 3; bpy.ops.graph.fmodifier_copy(); fresh(); bpy.ops.graph.fmodifier_paste(); fact('pasted', [[(m.type, m.cycles_after) for m in c.modifiers] for c in curves()]); bpy.ops.graph.fmodifier_paste(replace=True, only_active=False); fact('pasted again', [[m.type for m in c.modifiers] for c in curves()])
    bpy.ops.graph.fmodifier_delete(); fact('deleted', [[m.type for m in c.modifiers] for c in curves()]); fresh(); bpy.ops.graph.keys_to_samples(); fact('samples', [[len(c.keyframe_points), len(c.sampled_points)] for c in curves()]); bpy.ops.graph.samples_to_keys(); show('from samples')
    fresh(); S.frame_set(3); bpy.ops.graph.frame_jump(); fact('jumped', [S.frame_current, S.frame_float]); S.frame_set(3); r = []
    for n in (True, True, False): bpy.ops.graph.keyframe_jump(next=n); r.append(S.frame_current)
    fact('key by key', r)
