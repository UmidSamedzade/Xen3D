# The data layer of animation: keys, slots, scene, node and camera animation, keying sets, markers, drivers of every kind of datablock.
import bpy, math
D, S = bpy.data, bpy.context.scene
o = D.objects['Cube']; fact('nothing', [o.animation_data, S.animation_data])
fact('insert', o.keyframe_insert('location', frame=1)); a = o.animation_data.action; fact('action', [a.name, [(s.identifier, s.target_id_type, s.name_display) for s in a.slots], a.is_action_layered, a.is_empty, [l.name for l in a.layers], [s.type for s in a.layers[0].strips], len(a.layers[0].strips[0].channelbags)])
g = a.layers[0].strips[0].channelbag(a.slots[0]); c = g.fcurves[0]; k = c.keyframe_points[0]
fact('curve', [c.data_path, c.array_index, c.extrapolation, c.color_mode, c.select, c.lock, c.mute, c.hide, c.auto_smoothing, c.is_valid, c.is_empty, c.group.name, c.driver, len(c.sampled_points)]); fact('key', [k.co, k.handle_left, k.handle_right, k.interpolation, k.easing, k.handle_left_type, k.handle_right_type, k.type, k.back, k.amplitude, k.period, k.select_control_point, k.select_left_handle, k.select_right_handle])
fact('group', [(x.name, len(x.channels), x.select, x.lock, x.mute, x.show_expanded, x.color_set) for x in g.groups])
def keys(c): return [(tuple(k.co), k.interpolation, k.type) for k in c.keyframe_points]
o.location.x = 5; fact('type', o.keyframe_insert('location', index=0, frame=11, keytype='EXTREME')); fact('keys', keys(c)); fact('needed no', o.keyframe_insert('location', index=0, frame=11, options={'INSERTKEY_NEEDED'})); o.location.x = 6; fact('needed yes', o.keyframe_insert('location', index=0, frame=11, options={'INSERTKEY_NEEDED'})); fact('replace', o.keyframe_insert('location', index=0, frame=12, options={'INSERTKEY_REPLACE'})); fact('available', [o.keyframe_insert('scale', frame=3, options={'INSERTKEY_AVAILABLE'}), len(g.fcurves)]); fact('keys after', keys(c))
attempt('bad option', lambda: o.keyframe_insert('location', options={'NOPE'})); attempt('bad path', lambda: o.keyframe_insert('nope')); attempt('bad type', lambda: o.keyframe_insert('location', keytype='NOPE'))
p = c.keyframe_points.insert(6, 3); fact('inserted', [p.co, p.select_control_point, p.interpolation, p.type]); p = c.keyframe_points.insert(6, 4, options={'REPLACE'}); fact('replaced', keys(c)); p = c.keyframe_points.insert(8, 4, options={'REPLACE'}); fact('not there', keys(c)); fact('nothing back', p is None)
for k in c.keyframe_points: k.interpolation = 'BEZIER'
k = c.keyframe_points[1]; k.co_ui = (7, 5); fact('co_ui', [k.co, k.handle_left, k.handle_right]); k.co.x = 5; fact('co', [k.co, k.handle_left]); c.update(); fact('updated', [k.co, k.handle_left, k.handle_right]); fact('range', [c.range(), a.frame_range, a.curve_frame_range, a.use_frame_range, a.use_cyclic])
for i in ('BOUNCE', 'BACK', 'ELASTIC', 'SINE', 'QUAD', 'CUBIC', 'QUART', 'QUINT', 'EXPO', 'CIRC'):
    for e in ('AUTO', 'EASE_IN', 'EASE_OUT', 'EASE_IN_OUT'):
        for k in c.keyframe_points: k.interpolation = i; k.easing = e; k.back = 2.5; k.amplitude = 1.7; k.period = 2.2
        fact(f'ease {i} {e}', [c.evaluate(t / 2) for t in range(0, 26)])
c.keyframe_points[0].co = (20, 0); fact('unsorted', keys(c)); c.keyframe_points.sort(); fact('sorted', keys(c)); c.keyframe_points.add(2); fact('added', keys(c)); c.keyframe_points.deduplicate(); fact('deduplicated', keys(c)); c.keyframe_points.remove(c.keyframe_points[0]); fact('removed', keys(c)); c.keyframe_points.clear(); fact('cleared', [len(c.keyframe_points), c.is_empty, len(g.fcurves)])
for t, v in ((1, 0), (5, 3), (12, -2)): c.keyframe_points.insert(t, v)
c.bake(1, 12, step=3); fact('baked', [keys(c)[0], [tuple(k.co) for k in c.keyframe_points]]); c.bake(0, 6, step=1, remove='ALL'); fact('baked all', [tuple(k.co) for k in c.keyframe_points]); c.convert_to_samples(1, 8); fact('samples', [len(c.keyframe_points), [tuple(p.co) for p in c.sampled_points], c.evaluate(3.5), c.evaluate(20)]); c.convert_to_keyframes(1, 8); fact('from samples', [keys(c), len(c.sampled_points)]); attempt('bake range', lambda: c.bake(5, 1))
fact('delete', [o.keyframe_delete('location', index=1, frame=1), len(g.fcurves), o.keyframe_delete('location', index=1, frame=1)])
s2 = a.slots.new('OBJECT', 'Second'); s3 = a.slots.new('MATERIAL', 'Second'); fact('slots', [(s.identifier, s.handle > 0, s.target_id_type, s.active, s.select) for s in a.slots]); g2 = a.layers[0].strips[0].channelbag(s2, ensure=True); g2.fcurves.new('location', index=1).keyframe_points.insert(1, 9); attempt('same curve', lambda: g2.fcurves.new('location', index=1)); fact('ensure', g2.fcurves.ensure('location', index=1) == g2.fcurves[0])
e = D.objects.new('E', None); S.collection.objects.link(e); d = e.animation_data_create(); d.action = a; fact('no slot fits by itself', [d.action_slot, [s.identifier for s in d.action_suitable_slots]]); d.action_slot = s2; S.frame_set(1); fact('slot used', [e.location, [x.name for x in s2.users()]]); s2.name_display = 'Zwei'; fact('renamed', [s2.identifier, d.last_slot_identifier]); a.slots.remove(s2); fact('slot removed', [len(a.slots), d.action_slot])
a.use_frame_range = True; fact('manual range', [a.frame_range, a.frame_start]); a.frame_end = 40; a.frame_start = -5; fact('set range', [a.frame_range, a.curve_frame_range])
# every kind of datablock
m = D.materials[0]; m.use_nodes = True; cam = D.cameras[0]; w = S.world; l = D.lights[0]
def anim(x, path, v1, v2, set_, index=-1):
    set_(v1); x.keyframe_insert(path, index=index, frame=1); set_(v2); x.keyframe_insert(path, index=index, frame=11)
b = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED').inputs['Roughness']; anim(b, 'default_value', .2, .8, lambda v: setattr(b, 'default_value', v))
anim(cam, 'lens', 20, 80, lambda v: setattr(cam, 'lens', v)); anim(cam.dof, 'focus_distance', 1, 5, lambda v: setattr(cam.dof, 'focus_distance', v)); anim(l, 'energy', 10, 1000, lambda v: setattr(l, 'energy', v)); anim(l, 'color', (1, 0, 0), (0, 1, .5), lambda v: setattr(l, 'color', v))
bg = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND').inputs[1]; anim(bg, 'default_value', 0, 2, lambda v: setattr(bg, 'default_value', v)); anim(m, 'metallic', 0, 1, lambda v: setattr(m, 'metallic', v)); attempt('not animatable', lambda: S.render.keyframe_insert('resolution_percentage')); anim(S.render, 'simplify_subdivision', 0, 6, lambda v: setattr(S.render, 'simplify_subdivision', v)); anim(S.view_settings, 'exposure', -1, 1, lambda v: setattr(S.view_settings, 'exposure', v)); anim(S.cycles, 'samples', 16, 128, lambda v: setattr(S.cycles, 'samples', v))
S['val'] = 1.0; anim(S, '["val"]', 0, 4, lambda v: S.__setitem__('val', float(v)))
ng = D.node_groups.new('NG', 'ShaderNodeTree'); v = ng.nodes.new('ShaderNodeValue'); anim(v.outputs[0], 'default_value', 3, 5, lambda x: setattr(v.outputs[0], 'default_value', x))
S.frame_set(6); fact('all animated', [b.default_value, cam.lens, cam.dof.focus_distance, l.energy, l.color, bg.default_value, m.metallic, S.render.simplify_subdivision, S.view_settings.exposure, S.cycles.samples, S['val'], v.outputs[0].default_value])
def curves(x): return [(c.data_path, c.array_index, len(c.keyframe_points)) for b in x.animation_data.action.layers[0].strips[0].channelbags for c in b.fcurves]
fact('scene curves', curves(S)); fact('scene action', [S.animation_data.action.name, S.animation_data.action_slot.identifier]); fact('group curves', curves(ng)); fact('camera action', [cam.animation_data.action.name, cam.animation_data.action_slot.identifier])
# drivers
d = S.render.driver_add('simplify_child_particles'); d.driver.expression = 'frame/20'; f = o.driver_add('scale'); fact('three drivers', len(f)); t = f[0].driver; t.type = 'SUM'; q = t.variables.new(); fact('variable', [q.name, q.type, q.is_name_valid, len(q.targets), q.targets[0].id_type, q.targets[0].data_path]); q.targets[0].id = e; q.targets[0].data_path = 'location.x'; e.location.x = 2.5
f[1].driver.expression = 'max(frame, 3)/2'; S.frame_set(8); fact('driven', [S.render.simplify_child_particles, o.scale]); x = o.animation_data.drivers.from_existing(src_driver=f[1]); fact('copied', [x.data_path, x.array_index, x.driver.expression])
fact('driver', [f[1].driver.is_valid, f[1].driver.type, f[1].driver.use_self]); fact('removed driver', [o.driver_remove('scale', 1), len(o.animation_data.drivers), o.driver_remove('scale'), len(o.animation_data.drivers)])
# markers
fact('no markers', len(S.timeline_markers)); k = S.timeline_markers.new('A', frame=5); c2 = D.objects.new('C2', D.cameras.new('C2')); S.collection.objects.link(c2); k2 = S.timeline_markers.new('B', frame=10); k2.camera = c2; fact('markers', [(x.name, x.frame, x.select, x.camera and x.camera.name) for x in S.timeline_markers]); S.frame_set(12); fact('camera by marker', S.camera.name); k3 = S.timeline_markers.new('C', frame=3); k3.camera = D.objects['Camera']; S.frame_set(4); fact('camera back', S.camera.name); S.frame_set(1); fact('camera before all', S.camera.name); S.timeline_markers.remove(k); fact('left', S.timeline_markers.keys()); S.timeline_markers.clear(); fact('no more', len(S.timeline_markers))
pm = a.pose_markers.new('pose'); pm.frame = 7; fact('pose marker', [pm.name, pm.frame, len(a.pose_markers), a.pose_markers.active_index])
# keying sets
fact('keying sets', [len(S.keying_sets), S.keying_sets.active, [k.bl_label for k in S.keying_sets_all]]); k = S.keying_sets.new(idname='mine', name='Mine'); fact('mine', [k.bl_idname, k.bl_label, k.is_path_absolute, S.keying_sets.active == k, S.keying_sets.active_index]); p = k.paths.add(e, 'location'); p2 = k.paths.add(e, 'scale', index=1, group_method='NAMED', group_name='G'); fact('paths', [(p.data_path, p.array_index, p.use_entire_array, p.group_method, p.group, p.id_type, p.id.name) for p in k.paths])
e.animation_data_clear(); fact('all clear', e.animation_data); S.frame_set(3)
w = bpy.context.window_manager.windows
w = dict(window=w[0], area=w[0].screen.areas[0]) if len(w) and w[0].screen else {}
for x in S.objects: x.select_set(False)
e.select_set(True); bpy.context.view_layer.objects.active = e
with bpy.context.temp_override(**w): bpy.ops.anim.keyframe_insert()
fact('by the set', curves(e)); fact('groups', [c.group.name for c in e.animation_data.action.layers[0].strips[0].channelbags[0].fcurves]); k.paths.remove(p); fact('one path', len(k.paths)); k.paths.clear()
