"""Shrinkwrap constraints and IK chains that share bones, measured in Blender 5.2.1. Writes extra.json beside this file.
Run: blender -b --factory-startup --python make_extra.py"""
import bpy, json, os, random
R = random.Random(11); u = R.uniform; vec = lambda a: [u(-a, a) for _ in range(3)]; flat = lambda m: [x for r in m for x in r]
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
sc = bpy.context.scene; out = {'wrap': [], 'ik': []}
bpy.ops.mesh.primitive_uv_sphere_add(segments=16, ring_count=8, radius=1); g = bpy.context.object; g.name = 'ground'
for v in g.data.vertices: v.co *= u(.85, 1.15)
for p in g.data.polygons: p.use_smooth = p.index % 3 == 0
g.location = (.2, -.1, .3); g.rotation_euler = (.3, .5, -.2); g.scale = (1.3, .8, 1.1)
out['ground'] = {'verts': [x for v in g.data.vertices for x in v.co], 'faces': [list(p.vertices) for p in g.data.polygons], 'smooth': [p.use_smooth for p in g.data.polygons], 'trs': [list(g.location), list(g.rotation_euler), list(g.scale)]}
modes = ['ON_SURFACE', 'INSIDE', 'OUTSIDE', 'OUTSIDE_SURFACE', 'ABOVE_SURFACE']
for i in range(150):
    o = bpy.data.objects.new('w%d' % i, None); sc.collection.objects.link(o); o.location = vec([2, .7][i % 7 == 0]); o.rotation_euler = vec(3); o.scale = [u(.5, 2) for _ in range(3)]
    c = o.constraints.new('SHRINKWRAP'); c.target = g; c.shrinkwrap_type = ['NEAREST_SURFACE', 'NEAREST_VERTEX', 'PROJECT'][i % 3]; c.distance = R.choice([0, .15]); c.wrap_mode = modes[i % 5]; c.influence = R.choice([1, 1, .6])
    c.project_axis = R.choice(['POS_X', 'POS_Y', 'POS_Z', 'NEG_X', 'NEG_Y', 'NEG_Z']); c.project_axis_space = R.choice(['LOCAL', 'WORLD']); c.use_project_opposite = R.random() < .5
    # half of the rays are aimed at the target
    if i % 6 == 2: c.project_axis_space = 'LOCAL'; o.rotation_euler = (g.location - o.location).to_track_quat(c.project_axis.replace('POS_', '').replace('NEG_', '-'), 'X' if 'X' not in c.project_axis else 'Y').to_euler()
    if i % 4 == 0: c.use_track_normal = True; c.track_axis = R.choice(['TRACK_X', 'TRACK_Y', 'TRACK_Z', 'TRACK_NEGATIVE_X', 'TRACK_NEGATIVE_Z'])
    bpy.context.view_layer.update(); keys = ['shrinkwrap_type', 'distance', 'wrap_mode', 'project_axis', 'project_axis_space', 'use_project_opposite', 'use_track_normal', 'track_axis', 'influence']
    out['wrap'].append({'trs': [list(o.location), list(o.rotation_euler), list(o.scale)], 'props': {k: getattr(c, k) for k in keys}, 'world': flat(o.matrix_world)})
for i in range(10):
    a = bpy.data.objects.new('r%d' % i, bpy.data.armatures.new('r')); sc.collection.objects.link(a); bpy.context.view_layer.objects.active = a; bpy.ops.object.mode_set(mode='EDIT'); e = a.data.edit_bones
    def bone(n, p, h, t): b = e.new(n); b.head = h; b.tail = t; b.roll = u(-3, 3); b.parent = e[p] if p else None; b.use_connect = bool(p) and tuple(h) == tuple(e[p].tail); return b
    bone('s0', None, (0, 0, 0), (.1, 0, 1)); bone('s1', 's0', (.1, 0, 1), (0, .1, 2))
    for k, x in (('L', 1), ('R', -1)): bone('a' + k, 's1', (0, .1, 2), (x * .8, .2, 2.3)); bone('b' + k, 'a' + k, (x * .8, .2, 2.3), (x * 1.6, 0, 2.2))
    for k, x in (('L', 1), ('R', -1)): t = [x * 1.4 + u(-.4, .4), u(-.6, .6), 2 + u(-.5, .6)]; bone('t' + k, None, t, [t[0], t[1], t[2] + .3])
    bpy.ops.object.mode_set(mode='OBJECT'); w = [round(u(.3, 1), 3), round(u(.3, 1), 3)]; n = [0, [0, 3, 4][i % 3]]
    for j, k in enumerate('LR'): c = a.pose.bones['b' + k].constraints.new('IK'); c.target = a; c.subtarget = 't' + k; c.weight = w[j]; c.chain_count = n[j]
    bpy.context.view_layer.update()
    out['ik'].append({'bones': [{'name': b.name, 'parent': b.parent.name if b.parent else None, 'connect': b.use_connect, 'head': list(b.head_local), 'tail': list(b.tail_local), 'rest': flat(b.matrix_local)} for b in a.data.bones], 'weight': w, 'count': n, 'pose': {b.name: flat(b.matrix) for b in a.pose.bones}})
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'extra.json'), 'w'), separators=(',', ':')); print('MADE')
