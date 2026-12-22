"""F-curves, skinning, shape keys and automatic weights measured in Blender 5.2.1, all on procedural shapes. Writes deform.json.
Run: blender -b --factory-startup --python make_deform.py"""
import bpy, json, math, os, random
R = random.Random(11); u = R.uniform; out = {'curves': [], 'skins': [], 'shapes': [], 'heat': []}
vec = lambda a: [u(-a, a) for _ in range(3)]
flat = lambda m: [round(x, 7) for r in m for x in r]
co = lambda me: [round(x, 6) for v in me.vertices for x in v.co]
def clear():
    for c in (bpy.data.objects, bpy.data.armatures, bpy.data.meshes, bpy.data.actions):
        for x in list(c): c.remove(x)
clear()
def link(o): bpy.context.scene.collection.objects.link(o); return o
# ---- curves
INTER = ['CONSTANT', 'LINEAR', 'BEZIER', 'BEZIER', 'SINE', 'QUAD', 'CUBIC', 'QUART', 'QUINT', 'EXPO', 'CIRC', 'BACK', 'BOUNCE', 'ELASTIC']
HAND = ['FREE', 'ALIGNED', 'VECTOR', 'AUTO', 'AUTO_CLAMPED']
for k in range(80):
    o = link(bpy.data.objects.new('o', None)); o.keyframe_insert('location', index=0, frame=0)
    a = o.animation_data.action; fc = a.layers[0].strips[0].channelbags[0].fcurves[0]; fc.keyframe_points.clear(); x = 0
    for i in range(1 + R.randrange(6)):
        x += u(1, 12); p = fc.keyframe_points.insert(x, u(-3, 3)); p.interpolation = 'BEZIER' if k >= 40 else INTER[(k + i) % 14]; p.easing = R.choice(['AUTO', 'EASE_IN', 'EASE_OUT', 'EASE_IN_OUT']); p.back = 1.70158
        h = R.choice(HAND) if k < 60 else R.choice(['AUTO', 'AUTO_CLAMPED']); p.handle_left_type = p.handle_right_type = h
        if k % 7 == 3: p.handle_right_type = R.choice(HAND)
        if h in ('FREE', 'ALIGNED') and k % 2: p.handle_left = (x - u(0, 20), u(-4, 4)); p.handle_right = (x + u(0, 20), u(-4, 4))
    fc.extrapolation = R.choice(['CONSTANT', 'LINEAR']); fc.auto_smoothing = 'NONE' if k % 3 == 0 else 'CONT_ACCEL'; fc.update(); cyc = k % 9 == 8 and len(fc.keyframe_points) > 1
    if cyc: fc.modifiers.new('CYCLES')
    ks = [[p.co.x, p.co.y, *p.handle_left, *p.handle_right, p.interpolation, p.easing, p.handle_left_type, p.handle_right_type] for p in fc.keyframe_points]
    lo, hi = -5, x + 8; n = 97; out['curves'].append({'keys': ks, 'extrapolation': fc.extrapolation, 'smooth': fc.auto_smoothing, 'cycles': cyc, 'from': lo, 'to': hi, 'values': [round(fc.evaluate(lo + (hi - lo) * i / (n - 1)), 7) for i in range(n)]}); clear()
# ---- shapes
def tube(n, rings, r=0.3, h=2.0, wave=0.15):
    vs = []; fs = []
    for j in range(rings):
        z = h * j / (rings - 1); s = r * (1 + wave * math.sin(j * 1.7))
        vs += [(s * math.cos(2 * math.pi * i / n), s * math.sin(2 * math.pi * i / n) * 1.3, z) for i in range(n)]
    for j in range(rings - 1):
        fs += [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for i in range(n)]
    fs += [tuple(reversed(range(n))), tuple((rings - 1) * n + i for i in range(n))]
    return vs, fs
def mesh(name, vs, fs): me = bpy.data.meshes.new(name); me.from_pydata(vs, [], fs); me.update(); return link(bpy.data.objects.new(name, me))
def rig(bones):
    o = link(bpy.data.objects.new('rig', bpy.data.armatures.new('rig'))); bpy.context.view_layer.objects.active = o; bpy.ops.object.mode_set(mode='EDIT'); e = o.data.edit_bones
    for n, p, h, t, r, c in bones: b = e.new(n); b.head = h; b.tail = t; b.roll = r; b.parent = e.get(p) if p else None; b.use_connect = c
    bpy.ops.object.mode_set(mode='OBJECT'); return o
def bones_of(o): return [{'name': b.name, 'parent': b.parent.name if b.parent else None, 'head': list(b.head_local), 'tail': list(b.tail_local), 'rest': flat(b.matrix_local), 'deform': b.use_deform, 'head_radius': b.head_radius, 'tail_radius': b.tail_radius, 'envelope': b.envelope_distance, 'weight': b.envelope_weight, 'multiply': b.use_envelope_multiply} for b in o.data.bones]
geo = lambda o: {'verts': co(o.data), 'faces': [list(p.vertices) for p in o.data.polygons]}
groups = lambda o: {'groups': [g.name for g in o.vertex_groups], 'weights': [[[g.group, round(g.weight, 7)] for g in v.groups] for v in o.data.vertices]}
# ---- skinning
for k in range(24):
    o = mesh('body', *tube(8, 9)); a = rig([('b0', None, (0, 0, 0), (0, 0, .7), u(-3, 3), False), ('b1', 'b0', (0, 0, .7), (.1, 0, 1.4), u(-3, 3), True), ('b2', 'b1', (.1, 0, 1.4), (0, .1, 2), u(-3, 3), True), ('b3', 'b0', (.3, 0, .6), (.8, 0, .6), u(-3, 3), False)])
    for b in a.data.bones: b.envelope_distance = u(.1, .5); b.head_radius = u(.05, .2); b.tail_radius = u(.05, .2); b.envelope_weight = u(.4, 1.5); b.use_envelope_multiply = k % 6 == 5
    a.location = vec(.5); a.rotation_euler = vec(.6); a.scale = (1, 1, 1) if k < 6 else [u(.7, 1.3)] * 3 if k < 12 else [u(.7, 1.3) for _ in range(3)]
    o.location = vec(.5); o.rotation_euler = vec(.6)
    for p in a.pose.bones: p.rotation_mode = 'XYZ'; p.rotation_euler = vec(1.1); p.scale = (1, 1, 1) if k % 4 < 2 else [u(.7, 1.4) for _ in range(3)]
    a.pose.bones['b0'].location = vec(.3)
    names = ['b0', 'b1', 'b2', 'b3', 'other']; R.shuffle(names)
    for n in names: o.vertex_groups.new(name=n)
    for v in o.data.vertices:
        for g in R.sample(range(5), R.randrange(4)): o.vertex_groups[g].add([v.index], u(0, 1), 'REPLACE')
    m = o.modifiers.new('A', 'ARMATURE'); m.object = a; m.use_deform_preserve_volume = k % 2 == 1; m.use_bone_envelopes = k % 6 > 3; m.use_vertex_groups = k % 12 != 4
    if k % 5 == 3: m.vertex_group = 'other'; m.invert_vertex_group = k % 2 == 0
    bpy.context.view_layer.update(); ev = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    out['skins'].append({**geo(o), **groups(o), 'bones': bones_of(a), 'pose': {p.name: flat(p.matrix) for p in a.pose.bones}, 'to': flat(o.matrix_world.inverted() @ a.matrix_world), 'dq': m.use_deform_preserve_volume, 'env': m.use_bone_envelopes, 'vg': m.use_vertex_groups, 'mask': m.vertex_group, 'invert': m.invert_vertex_group, 'result': co(ev)}); clear()
# ---- shape keys
for k in range(12):
    o = mesh('s', *tube(5, 4)); g = o.vertex_groups.new(name='g')
    for v in o.data.vertices:
        if R.random() < .7: g.add([v.index], u(0, 1), 'REPLACE')
    ks = [o.shape_key_add(name=f'k{i}') for i in range(4)]
    for s in ks[1:]:
        for p in s.data: p.co = [a + b for a, b in zip(p.co, vec(.3))]
        s.slider_min = -1; s.value = u(-1, 1); s.mute = R.random() < .15; s.vertex_group = 'g' if R.random() < .4 else ''
    ks[3].relative_key = ks[1]; sk = o.data.shape_keys; sk.use_relative = k < 8; sk.eval_time = u(-5, 40)
    bpy.context.view_layer.update(); ev = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); al = [x.name for x in sk.key_blocks]
    out['shapes'].append({**geo(o), **groups(o), 'relative': sk.use_relative, 'time': sk.eval_time, 'interpolation': [s.interpolation for s in ks], 'frames': [s.frame for s in ks], 'keys': [{'value': s.value, 'mute': s.mute, 'group': s.vertex_group, 'to': al.index(s.relative_key.name), 'co': [round(x, 6) for p in s.data for x in p.co]} for s in ks], 'result': co(ev)}); clear()
# ---- bone heat
def heat(o, a):
    bpy.ops.object.select_all(action='DESELECT'); o.select_set(True); a.select_set(True); bpy.context.view_layer.objects.active = a; bpy.ops.object.parent_set(type='ARMATURE_AUTO'); bpy.context.view_layer.update()
    o.data.calc_loop_triangles(); out['heat'].append({'tris': [list(t.vertices) for t in o.data.loop_triangles], **geo(o), **groups(o), 'bones': bones_of(a), 'to': flat(o.matrix_world.inverted() @ a.matrix_world)}); clear()
S = [('b0', None, (0, 0, .05), (0, 0, .7), 0, False), ('b1', 'b0', (0, 0, .7), (0, 0, 1.4), 0, True), ('b2', 'b1', (0, 0, 1.4), (0, 0, 1.95), 0, True)]
heat(mesh('t', *tube(12, 21)), rig(S)); heat(mesh('t', *tube(9, 14, .5, 2, .4)), rig(S))
o = mesh('t', *tube(10, 15)); a = rig([(n, p, [x * .5 for x in h], [x * .5 for x in t], r, c) for n, p, h, t, r, c in S]); a.scale = (2, 2, 2); a.data.bones['b1'].use_deform = False; heat(o, a)
# a cross: trunk with two arms
bpy.ops.mesh.primitive_cube_add(size=1); o = bpy.context.object; import bmesh
b = bmesh.new(); b.from_mesh(o.data); b.faces.ensure_lookup_table()
for f in [f for f in b.faces if abs(f.normal.x) > .5 or abs(f.normal.z) > .5]:
    for _ in range(2): r = bmesh.ops.extrude_discrete_faces(b, faces=[f]); f = r['faces'][0]; bmesh.ops.translate(b, verts=f.verts, vec=f.normal)
bmesh.ops.subdivide_edges(b, edges=b.edges, cuts=2, use_grid_fill=True); b.to_mesh(o.data); b.free()
heat(o, rig([('hip', None, (0, 0, -2.2), (0, 0, 0), 0, False), ('chest', 'hip', (0, 0, 0), (0, 0, 2.2), 0, True), ('L', 'hip', (.4, 0, 0), (2.3, 0, 0), 0, False), ('R', 'hip', (-.4, 0, 0), (-2.3, 0, 0), 0, False)]))
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'deform.json'), 'w'), separators=(',', ':')); print('MADE', {k: len(v) for k, v in out.items()})
