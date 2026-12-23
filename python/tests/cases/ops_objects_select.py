import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 3) for x in v]
def MW(o): C.view_layer.update(); return [R(r) for r in o.matrix_world]
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for c in (D.meshes, D.materials, D.cameras, D.lights, D.collections, D.armatures, D.curves):
        for x in list(c): c.remove(x)
def mesh(name, loc=(0, 0, 0), parent=None, size=2):
    O.mesh.primitive_cube_add(size=size, location=loc); o = C.object; o.name = name; o.data.name = name
    if parent: o.parent = parent
    return o
def obj(name, data=None, loc=(0, 0, 0), parent=None):
    o = D.objects.new(name, data); C.collection.objects.link(o); o.location = loc
    if parent: o.parent = parent
    return o
def pick(*sel, active=None):
    O.object.select_all(action='DESELECT')
    for o in sel: o.select_set(True)
    C.view_layer.objects.active = active or (sel[-1] if sel else None)
def sel(): return [sorted(o.name for o in C.selected_objects), C.view_layer.objects.active.name if C.view_layer.objects.active else None]
def family():
    wipe()
    m = D.materials.new('M')
    a = mesh('A'); a.data.materials.append(m); b = mesh('B', (3, 0, 0), a); c = mesh('C', (6, 0, 0), b); d = mesh('D.L', (2, 2, 0), a); e = mesh('D.R', (-2, 2, 0)); e.data.materials.append(m)
    f = obj('F', a.data, (9, 0, 0)); cam = obj('Cam', D.cameras.new('Cam')); l = obj('Lamp', D.lights.new('Lamp', 'POINT')); l2 = obj('Sun', D.lights.new('Sun', 'SUN')); l3 = obj('Lamp2', D.lights.new('Lamp2', 'POINT'))
    col = D.collections.new('Col'); C.scene.collection.children.link(col); col.objects.link(a); col.objects.link(e)
    a.color = (1, 0, 0, 1); b.color = (1, 0, 0, 1); a.pass_index = 3; c.pass_index = 3
    return a, b, c, d, e
for dr in ('PARENT', 'CHILD'):
    for ext in (False, True):
        a, b, c, d, e = family(); pick(b); r = O.object.select_hierarchy(direction=dr, extend=ext); fact('hier %s %s' % (dr, ext), [sorted(r), sel()])
for t in ('OBDATA', 'MATERIAL'):
    a, b, c, d, e = family(); pick(a); fact('linked ' + t, [sorted(O.object.select_linked(type=t)), sel()])
    a, b, c, d, e = family(); pick(b, active=a); fact('linked_noext ' + t, [sorted(O.object.select_linked(type=t)), sel()])
for ext in (False, True):
    a, b, c, d, e = family(); pick(d, b); fact('mirror %s' % ext, [sorted(O.object.select_mirror(extend=ext)), sel()])
for name in ('more', 'less'):
    a, b, c, d, e = family(); pick(b, c) if name == 'less' else pick(b); fact(name, [sorted(getattr(O.object, 'select_' + name)()), sel()])
a, b, c, d, e = family(); pick(a, b, c); fact('less3', [sorted(O.object.select_less()), sel()])
for seed, ratio in ((0, .5), (3, .3), (7, .8)):
    a, b, c, d, e = family(); pick(); fact('random %d' % seed, sorted(O.object.select_random(seed=seed, ratio=ratio)))
a, b, c, d, e = family(); O.object.select_all(action='SELECT'); fact('random_d', sorted(O.object.select_random(seed=1, ratio=.5, action='DESELECT')))
a, b, c, d, e = family(); C.scene.camera = D.objects['Cam']; pick(a); fact('camera', [sorted(O.object.select_camera()), sel()]); pick(a); fact('camera_ext', [sorted(O.object.select_camera(extend=True)), sel()])
a, b, c, d, e = family(); pick(a); fact('same_col', [sorted(O.object.select_same_collection(collection='Col')), sel()])

# parents
def pm(o): return [o.parent.name if o.parent else None, o.parent_type, o.parent_bone, [R(r) for r in o.matrix_parent_inverse], R(o.location), MW(o)]
def two():
    wipe(); p = mesh('P', (1, 2, 3)); p.rotation_euler = (0, 0, .5); p.scale = (2, 2, 2); c = mesh('C', (4, 0, 0), size=1); C.view_layer.update(); pick(c, p, active=p); return p, c
p, c = two(); fact('noinv', [sorted(O.object.parent_no_inverse_set()), pm(c)])
p, c = two(); fact('noinv_keep', [sorted(O.object.parent_no_inverse_set(keep_transform=True)), pm(c)])
p, c = two(); O.object.parent_set(); fact('inv_apply', [sorted(O.object.parent_inverse_apply()), pm(c)])
p, c = two(); O.object.parent_set(keep_transform=True); fact('set_keep', pm(c))
p, c = two(); attempt('vparent', lambda: [sorted(O.object.parent_set(type='VERTEX')), pm(c), c.parent_type, list(c.parent_vertices)])
p, c = two(); c.parent = p; c.parent_type = 'VERTEX'; c.parent_vertices = (7, 0, 0); fact('vparent_manual', pm(c))
p.data.vertices[7].co = (2, 2, 2); fact('vparent_moved', MW(c))
def curve():
    cu = D.curves.new('path', 'CURVE'); s = cu.splines.new('POLY'); s.points.add(2)
    for i, x in enumerate(((0, 0, 0), (5, 0, 0), (5, 5, 0))): s.points[i].co = (*x, 1)
    cu.dimensions = '3D'; return obj('Path', cu, (1, 1, 0))
for t in ('PATH_CONST', 'CURVE'):
    wipe(); c = mesh('C', (4, 0, 0), size=1); p = curve(); C.view_layer.update(); pick(c, p, active=p)
    attempt('parent ' + t, lambda: [sorted(O.object.parent_set(type=t)), pm(c), [[x.type, x.target.name if x.target else None, x.use_curve_follow if x.type == 'FOLLOW_PATH' else None, x.use_fixed_location if x.type == 'FOLLOW_PATH' else None] for x in c.constraints], [[m.type, m.object.name] for m in c.modifiers], p.data.use_path])
def rig():
    wipe(); O.object.armature_add(location=(0, 0, 1)); a = C.object; c = mesh('C', (4, 0, 0), size=1); a.data.bones.active = a.data.bones[0]; C.view_layer.update(); pick(c, a, active=a); return a, c
a, c = rig(); attempt('bone_rel', lambda: [sorted(O.object.parent_set(type='BONE_RELATIVE')), pm(c), a.data.bones[0].use_relative_parent])
a, c = rig(); attempt('bone', lambda: [sorted(O.object.parent_set(type='BONE')), pm(c)])
a, c = rig(); attempt('arm_env', lambda: [sorted(O.object.parent_set(type='ARMATURE_ENVELOPE')), pm(c), [[m.type, m.use_bone_envelopes, m.use_vertex_groups] for m in c.modifiers], [g.name for g in c.vertex_groups]])

# tracking
for t in ('DAMPTRACK', 'TRACKTO', 'LOCKTRACK'):
    wipe(); a = mesh('A', (3, 0, 0)); b = mesh('B', (0, 4, 1)); pick(a, b, active=b)
    fact('track ' + t, [sorted(O.object.track_set(type=t)), [[c.type, c.target.name, c.track_axis, getattr(c, 'up_axis', None), getattr(c, 'lock_axis', None)] for c in a.constraints], MW(a)])
    pick(a); fact('track_clear ' + t, [sorted(O.object.track_clear()), len(a.constraints), MW(a)])
    a.constraints.new('TRACK_TO').target = b; C.view_layer.update(); pick(a); fact('track_clear_keep ' + t, [sorted(O.object.track_clear(type='CLEAR_KEEP_TRANSFORM')), len(a.constraints), MW(a)])

# hide
wipe(); a = mesh('A'); b = mesh('B', (3, 0, 0)); a.hide_render = True; fact('hide_render_clear', [sorted(O.object.hide_render_clear_all()), a.hide_render])
a = D.objects['A']; wipe(); cam = obj('Cam', D.cameras.new('c'), (3, 0, 0)); lamp = obj('L', D.lights.new('l', 'SPOT'), (0, 3, 0)); b = mesh('B', (0, 4, 1)); e = obj('E', None, (1, 1, 1))
for t in ('DAMPTRACK', 'TRACKTO', 'LOCKTRACK'):
    pick(cam, lamp, e, b, active=b); O.object.track_set(type=t); fact('track_types ' + t, [[o.name, [[c.type, c.track_axis, getattr(c, 'up_axis', None), getattr(c, 'lock_axis', None)] for c in o.constraints]] for o in (cam, lamp, e)]); [o.constraints.clear() for o in (cam, lamp, e)]
