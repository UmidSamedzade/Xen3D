import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 4) for x in v]
def wipe():
    for x in list(D.objects): D.objects.remove(x)
    for x in list(D.meshes): D.meshes.remove(x)
def cube(name='Cube', loc=(0, 0, 0)):
    O.mesh.primitive_cube_add(size=2, location=loc); o = C.object; o.name = name; o.data.name = name; return o
def pick(*sel, active=None):
    O.object.select_all(action='DESELECT')
    for o in sel: o.select_set(True)
    C.view_layer.objects.active = active or (sel[-1] if sel else None)
def keys(o):
    k = o.data.shape_keys
    if not k: return None
    return [[b.name, round(b.value, 4), b.relative_key.name, b.mute, b.lock_shape, R(b.data[0].co), R(b.data[6].co)] for b in k.key_blocks] + [o.active_shape_key_index]
def make():
    wipe(); o = cube(); pick(o)
    o.shape_key_add(name='Basis', from_mix=False)
    a = o.shape_key_add(name='A.L', from_mix=False); a.data[0].co.x -= 1; a.value = .5
    b = o.shape_key_add(name='B', from_mix=False); b.data[6].co.z += 2; b.value = .25; b.relative_key = a
    o.active_shape_key_index = 1
    return o
def co(o): return [R(v.co) for v in o.data.vertices]
o = make(); fact('start', [keys(o), co(o)])
for d in ('TOP', 'UP', 'DOWN', 'BOTTOM'):
    for i in (0, 1, 2):
        o = make(); o.active_shape_key_index = i; attempt('move %s %d' % (d, i), lambda: [sorted(O.object.shape_key_move(type=d)), keys(o)])
o = make(); fact('lock', [sorted(O.object.shape_key_lock(action='LOCK')), keys(o)])
o = make(); fact('clear', [sorted(O.object.shape_key_clear()), keys(o)])
o = make(); fact('copy', [sorted(O.object.shape_key_copy()), keys(o)])
o = make(); fact('mirror', [sorted(O.object.shape_key_mirror()), keys(o), [R(p.co) for p in o.data.shape_keys.key_blocks[1].data]])
o = make(); fact('make_basis', [sorted(O.object.shape_key_make_basis()), keys(o), co(o)])
o = make(); fact('apply_to_basis', [sorted(O.object.shape_key_apply_to_basis()), keys(o), co(o)])
o = make(); o.active_shape_key_index = 2; fact('apply_to_basis2', [sorted(O.object.shape_key_apply_to_basis()), keys(o), co(o)])
o = make(); fact('remove_mix', [sorted(O.object.shape_key_remove(all=True, apply_mix=True)), keys(o), co(o)])
o = make(); fact('remove_active_mix', [sorted(O.object.shape_key_remove(apply_mix=True)), keys(o), co(o)])
o = make(); fact('retime', [sorted(O.object.shape_key_retime()), o.data.shape_keys.eval_time, [round(k.frame, 3) for k in o.data.shape_keys.key_blocks]])
for mode in ('OFFSET',):
    o = make(); p = cube('Target'); p.data.vertices[0].co.x -= .5; p.scale = (1, 1, 1); pick(p, o, active=p); attempt('transfer ' + mode, lambda: [sorted(O.object.shape_key_transfer(mode=mode)), keys(p), co(p)])

# modifiers
def mods(o): return [[m.name, m.type, getattr(m, 'levels', None), round(getattr(m, 'width', 0), 3), m.show_viewport, getattr(m, 'is_active', None)] for m in o.modifiers]
def stack():
    wipe(); o = cube(); o.modifiers.new('Sub', 'SUBSURF').levels = 2; b = o.modifiers.new('Bev', 'BEVEL'); b.width = .2; o.modifiers.new('Tri', 'TRIANGULATE'); pick(o); return o
o = stack(); fact('mcopy', [sorted(O.object.modifier_copy(modifier='Sub')), mods(o)])
o = stack(); fact('mup', [sorted(O.object.modifier_move_up(modifier='Tri')), mods(o), sorted(O.object.modifier_move_down(modifier='Sub')), mods(o)])
o = stack(); attempt('mup_first', lambda: sorted(O.object.modifier_move_up(modifier='Sub')))
o = stack(); fact('mactive', [sorted(O.object.modifier_set_active(modifier='Sub')), mods(o)])
o = stack(); fact('mclear', [sorted(O.object.modifiers_clear()), mods(o)])
o = stack(); p = cube('P'); p.modifiers.new('Sub', 'SUBSURF').levels = 4; e = D.objects.new('E', None); C.collection.objects.link(e); pick(p, e, o, active=o); fact('mcopy_sel', [sorted(O.object.modifiers_copy_to_selected()), mods(p)])
o = stack(); p = cube('P'); p.modifiers.new('Sub', 'SUBSURF').levels = 4; pick(p, o, active=o); fact('mcopy_one', [sorted(O.object.modifier_copy_to_selected(modifier='Bev')), mods(p)])
o = stack(); p = cube('P'); p.modifiers.new('Sub', 'SUBSURF').levels = 4; pick(p, o, active=o); fact('mlink', [sorted(O.object.make_links_data(type='MODIFIERS')), mods(p)])
o = stack(); p = cube('P'); p.constraints.new('LIMIT_SCALE'); o.constraints.new('COPY_SCALE'); pick(p, o, active=o); fact('clink', [sorted(O.object.make_links_data(type='CONSTRAINTS')), [c.name for c in p.constraints], sorted(O.object.constraints_copy()), [c.name for c in p.constraints]])
o = stack(); fact('mconvert', [sorted(O.object.modifier_convert(modifier='Sub')) if False else None])
def apsk(keep):
    o = stack(); m = o.modifiers.new('S', 'SIMPLE_DEFORM'); m.deform_method = 'TAPER'; m.factor = .5
    r = sorted(O.object.modifier_apply_as_shapekey(modifier='S', keep_modifier=keep)); return [r, keys_all(o), [m.name for m in o.modifiers], co(o)]
def keys_all(o):
    k = o.data.shape_keys
    return [[b.name, b.value, [R(p.co) for p in b.data]] for b in k.key_blocks] + [o.active_shape_key_index]
fact('apply_key', apsk(False)); fact('apply_key_keep', apsk(True))
attempt('apply_key_sub', lambda: (stack(), sorted(O.object.modifier_apply_as_shapekey(modifier='Sub')))[1])

# new shape key operators
o = make(); fact('add_op', [sorted(O.object.shape_key_add(from_mix=True)), keys(o)])
o = make(); fact('remove_op', [sorted(O.object.shape_key_remove()), keys(o)])

# make single animation
wipe(); o = cube(); o.location = (1, 0, 0); o.keyframe_insert('location', frame=1); p = o.copy(); p.name = 'P'; C.collection.objects.link(p); pick(p); fact('single_anim', [o.animation_data.action.users, sorted(O.object.make_single_user(animation=True)), o.animation_data.action.name, p.animation_data.action.name])

wipe(); o = cube(); s = D.materials.new('S'); o.data.materials.append(s); pick(o); fact('origin_clear_noparent', [sorted(O.object.origin_clear())])
