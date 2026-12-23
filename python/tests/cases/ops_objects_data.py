import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 4) for x in v]
MW = lambda o: [R(r) for r in o.matrix_world]
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for c in (D.meshes, D.materials, D.cameras, D.lights):
        for x in list(c): c.remove(x)
def cube(name='Cube', loc=(0, 0, 0)):
    O.mesh.primitive_cube_add(size=2, location=loc); o = C.object; o.name = name; o.data.name = name; return o
def pick(*sel, active=None):
    O.object.select_all(action='DESELECT')
    for o in sel: o.select_set(True)
    C.view_layer.objects.active = active or (sel[-1] if sel else None)
def cons(o): return [[c.name, c.type, c.influence, c.target.name if getattr(c, 'target', None) else None] for c in o.constraints]
def up(): C.view_layer.update()

# constraints
wipe(); a = cube('A'); b = cube('B', (3, 0, 0)); e = D.objects.new('E', None); C.collection.objects.link(e); e.location = (0, 5, 0)
pick(a); fact('cadd', [sorted(O.object.constraint_add(type='COPY_LOCATION')), cons(a)])
a.constraints[0].target = b; O.object.constraint_add(type='LIMIT_SCALE'); O.object.constraint_add(type='COPY_LOCATION'); fact('cadd2', cons(a))
pick(b, e, a, active=a); fact('ccopy', [sorted(O.object.constraints_copy()), cons(b), cons(e)])
pick(a, b); fact('cclear', [sorted(O.object.constraints_clear()), cons(a), cons(b), cons(e)])
pick(e, b, a, active=a); fact('caddt', [sorted(O.object.constraint_add_with_targets(type='TRACK_TO')), cons(a)])
pick(a); fact('caddt1', [sorted(O.object.constraint_add_with_targets(type='COPY_ROTATION')), cons(a), [x.name for x in D.objects], C.object.name])

# clear transforms
wipe(); a = cube('A', (1, 2, 3)); a.rotation_euler = (.1, .2, .3); a.scale = (2, 3, 4); a.delta_location = (1, 0, 0); a.delta_scale = (2, 1, 1); a.delta_rotation_euler = (0, 0, .5); pick(a)
def tr(o): up(); return [R(o.location), R(o.rotation_euler), R(o.scale), R(o.delta_location), R(o.delta_rotation_euler), R(o.delta_scale), MW(o)]
fact('lclear', [sorted(O.object.location_clear()), tr(a)]); fact('rclear', [sorted(O.object.rotation_clear()), tr(a)]); fact('sclear', [sorted(O.object.scale_clear()), tr(a)])
fact('lclear_d', [sorted(O.object.location_clear(clear_delta=True)), sorted(O.object.rotation_clear(clear_delta=True)), sorted(O.object.scale_clear(clear_delta=True)), tr(a)])
a.location = (1, 2, 3); a.lock_location = (True, False, False); O.object.location_clear(); fact('lock', R(a.location))
p = cube('P', (5, 0, 0)); a.parent = p; a.matrix_parent_inverse = p.matrix_world.inverted() if (up() or True) else None; pick(a); up()
fact('oclear', [sorted(O.object.origin_clear()), tr(a)])

# deltas
wipe(); a = cube('A', (1, 2, 3)); a.rotation_euler = (.1, .2, .3); a.scale = (2, 3, 4); pick(a)
for mode in ('ALL', 'LOC', 'ROT', 'SCALE'):
    a.location = (1, 2, 3); a.rotation_euler = (.1, .2, .3); a.scale = (2, 3, 4); a.delta_location = (1, 1, 1); a.delta_scale = (2, 2, 2); a.delta_rotation_euler = (.1, 0, 0)
    fact('delta ' + mode, [sorted(O.object.transforms_to_deltas(mode=mode)), tr(a)])
    fact('delta2 ' + mode, [sorted(O.object.transforms_to_deltas(mode=mode, reset_values=False)), tr(a)])

# visual transform
wipe(); a = cube('A', (1, 0, 0)); b = cube('B', (3, 4, 0)); b.rotation_euler = (0, 0, 1); c = a.constraints.new('COPY_LOCATION'); c.target = b; up(); pick(a)
fact('visual', [sorted(O.object.visual_transform_apply()), R(a.location), MW(a), cons(a)])

# single user, links
def who(o): return [o.name, o.data.name if o.data else None, [s.material.name if s.material else None for s in o.material_slots], [s.link for s in o.material_slots]]
wipe(); m = D.materials.new('M'); n = D.materials.new('N'); a = cube('A'); a.data.materials.append(m); a.data.materials.append(n)
b = D.objects.new('B', a.data); C.collection.objects.link(b); c = D.objects.new('C', a.data); C.collection.objects.link(c); pick(a, b)
fact('single', [sorted(O.object.make_single_user(type='SELECTED_OBJECTS', obdata=True)), who(a), who(b), who(c), a.data.users, m.users])
fact('singlem', [sorted(O.object.make_single_user(type='SELECTED_OBJECTS', material=True)), who(a), who(b), who(c), [x.name for x in D.materials]])
c2 = D.objects.new('C2', c.data); C.collection.objects.link(c2); pick(c, c2)
fact('singleall', [sorted(O.object.make_single_user(type='ALL', object=True, obdata=True)), sorted(who(o)[:2] for o in D.objects), C.object.name])

wipe(); m = D.materials.new('M'); a = cube('A'); b = cube('B', (3, 0, 0)); c = cube('Cc', (6, 0, 0)); e = D.objects.new('E', None); C.collection.objects.link(e)
a.data.materials.append(m); mod = a.modifiers.new('Sub', 'SUBSURF'); mod.levels = 2; k = a.constraints.new('LIMIT_LOCATION'); k.use_min_x = True; k.min_x = -1
col = D.collections.new('Grp'); C.scene.collection.children.link(col); col.objects.link(a)
for t in ('MATERIAL', 'MODIFIERS', 'CONSTRAINTS', 'GROUPS', 'OBDATA'):
    pick(b, c, e, a, active=a); r = O.object.make_links_data(type=t)
    fact('links ' + t, [sorted(r), [who(o) for o in (a, b, c, e)], [[x.type, x.name, getattr(x, 'levels', 0)] for x in b.modifiers], cons(b), cons(e), sorted(x.name for x in col.objects), sorted(x.name for x in b.users_collection)])
pick(a, b, active=a); fact('local', [sorted(O.object.make_local(type='ALL')), sorted(O.object.make_local(type='SELECT_OBJECT'))])

# material slots
wipe(); M = [D.materials.new(n) for n in ('R', 'G', 'B')]; a = cube('A'); pick(a)
def slots(o): return [[s.material.name if s.material else None for s in o.material_slots], o.active_material_index, [p.material_index for p in o.data.polygons]]
fact('slot_add', [sorted(O.object.material_slot_add()), slots(a)]); a.active_material = M[0]; O.object.material_slot_add(); a.active_material = M[1]; O.object.material_slot_add(); a.active_material = M[2]; fact('slots3', slots(a))
def edit(sel):
    O.object.mode_set(mode='EDIT'); O.mesh.select_mode(type='FACE'); O.mesh.select_all(action='DESELECT'); O.object.mode_set(mode='OBJECT')
    for p in C.object.data.polygons: p.select = p.index in sel
    for v in C.object.data.vertices: v.select = any(v.index in C.object.data.polygons[i].vertices for i in sel)
    for e in C.object.data.edges: e.select = any(set(e.vertices) <= set(C.object.data.polygons[i].vertices) for i in sel)
    O.object.mode_set(mode='EDIT')
edit({0, 1}); a.active_material_index = 1; r = O.object.material_slot_assign(); O.object.mode_set(mode='OBJECT'); fact('assign', [sorted(r), slots(a)])
edit(set()); a.active_material_index = 1; r = O.object.material_slot_select(); O.object.mode_set(mode='OBJECT'); fact('slot_select', [sorted(r), [p.select for p in a.data.polygons]])
O.object.mode_set(mode='EDIT'); r = O.object.material_slot_deselect(); O.object.mode_set(mode='OBJECT'); fact('slot_deselect', [sorted(r), [p.select for p in a.data.polygons]])
a.active_material_index = 2; a.data.polygons[2].material_index = 2; fact('move_up', [sorted(O.object.material_slot_move(direction='UP')), slots(a)])
fact('move_down', [sorted(O.object.material_slot_move(direction='DOWN')), slots(a)]); attempt('move_end', lambda: sorted(O.object.material_slot_move(direction='DOWN')))
a.active_material_index = 0; fact('slot_remove', [sorted(O.object.material_slot_remove()), slots(a)])
O.object.material_slot_add(); O.object.material_slot_add(); a.active_material = M[0]; fact('unused', [sorted(O.object.material_slot_remove_unused()), slots(a)])
b = cube('B'); b.data.materials.append(M[2]); b.data.materials.append(None); pick(b, a, active=a); fact('slot_copy', [sorted(O.object.material_slot_copy()), slots(b), slots(a)])
pick(a); fact('remove_all', [sorted(O.object.material_slot_remove_all()), slots(a)])

# move to collections
wipe(); a = cube('A'); b = cube('B'); pick(a, b); r = D.collections.new('R'); C.scene.collection.children.link(r)
def where(): return sorted([o.name, sorted(c.name for c in o.users_collection)] for o in D.objects)
idx = lambda name: ([C.scene.collection] + list(C.scene.collection.children_recursive)).index(D.collections[name])
attempt('move_new', lambda: [sorted(O.object.move_to_collection(collection_uid=C.scene.collection.session_uid, is_new=True, new_collection_name='Fresh')), where(), [c.name for c in C.scene.collection.children]])
attempt('move_to', lambda: [sorted(O.object.move_to_collection(collection_uid=r.session_uid)), where()])
attempt('link_to', lambda: [sorted(O.object.link_to_collection(collection_uid=D.collections['Fresh'].session_uid)), where()])
