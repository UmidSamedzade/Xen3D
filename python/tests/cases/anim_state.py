# When animation is applied and when values set by hand stay; drivers with own functions; anim.* operators; motion paths.
import bpy
D, C, O = bpy.data, bpy.context, bpy.ops; S = C.scene; U = C.view_layer.update
o = D.objects['Cube']; L = D.objects['Light']; p = lambda n: fact(n, [[*o.location], [*o.matrix_world.translation], o.rotation_euler.x])
S.frame_set(6); o.location = (1, 1, 1); o.keyframe_insert('location', frame=1); U(); p('first key'); o.location.x = 5; U(); p('moved'); o.keyframe_insert('location', frame=11); U(); p('second key'); o.location.y = 3; p('not updated'); U(); p('updated')
o.keyframe_insert('location', frame=21); o.rotation_euler.x = .5; U(); p('third key'); C.collection.objects.link(D.objects.new('n', None)); U(); p('object linked'); o.modifiers.new('a', 'SUBSURF'); U(); p('modifier'); L.location.x = 2; L.keyframe_insert('location', frame=2); U(); p('another animated')
c = o.constraints.new('COPY_ROTATION'); c.target = L; U(); p('constraint'); o.constraints.remove(c); o.keyframe_delete('location', frame=21); U(); p('key deleted'); S.frame_set(6); p('frame set'); o.location.x = 9; O.object.mode_set(mode='EDIT'); O.object.mode_set(mode='OBJECT'); p('modes'); fact('evaluated', o.evaluated_get(C.evaluated_depsgraph_get()).location)
o.animation_data.action_influence = .5; U(); p('influence'); o.animation_data.action_influence = 1; S.frame_set(6); f = o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves[0]; o.location.x = 8; f.keyframe_points[0].co.y = 1.5; f.update(); U(); p('curve edited'); a = o.animation_data.action.copy(); o.location.x = 7; o.animation_data.action = a; U(); p('assigned')
o.animation_data_clear(); U(); p('cleared'); d = o.driver_add('location', 0); d.driver.expression = 'frame+0.5'; U(); p('driver'); o.location.x = 9; p('by hand'); U(); p('driver again'); o.driver_remove('location'); U(); p('driver removed')
a = D.armatures.new('a'); r = D.objects.new('r', a); C.collection.objects.link(r); C.view_layer.objects.active = r; O.object.mode_set(mode='EDIT'); b = a.edit_bones.new('b'); b.tail = (0, 0, 1); O.object.mode_set(mode='OBJECT'); b = r.pose.bones[0]; w = lambda n: fact(n, [[*b.location], [*b.matrix.translation]])
b.location = (1, 0, 0); b.keyframe_insert('location', frame=1); b.location = (5, 0, 0); b.keyframe_insert('location', frame=11); U(); w('pose keys'); S.frame_set(6); w('pose at 6'); b.location.x = 9; U(); w('pose by hand'); r.location.x = 1; U(); w('object moved')
# Own functions in drivers
N = bpy.app.driver_namespace; N['twice'] = lambda x: x * 2; N['look'] = lambda s, f: s.location.y + f
o.location = (0, 5, 0); d = o.driver_add('location', 0).driver; d.expression = 'twice(frame) + 1'; e = o.driver_add('scale', 0).driver; e.use_self = True; e.expression = 'look(self, frame)'; U(); fact('own functions', [o.location[0], o.scale[0], d.is_valid])
for x in ('nope(frame)', '[frame, 3][1]', '1 / 0', 'len("abc") + True', 'min(frame, 2) ** 2', 'frame if frame > 3 else -1'): d.expression = x; U(); fact('expression ' + x, [o.location[0], d.is_valid])
S.frame_set(9); fact('at 9', [o.location[0], o.scale[0]]); o.driver_remove('location'); o.driver_remove('scale')
# Operators
for x in D.objects: x.select_set(x == o)
C.view_layer.objects.active = o; o.animation_data_clear(); o.location = (1, 2, 3); o.scale = (1, 1, 1)
def keys(n): fact(n, sorted([c.data_path, c.array_index, c.group.name if c.group else None, [[*k.co] for k in c.keyframe_points]] for c in o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves) if o.animation_data and o.animation_data.action and len(o.animation_data.action.layers) and len(o.animation_data.action.layers[0].strips[0].channelbags) else [])
def op(n, f):
    w = C.window_manager.windows
    if not len(w) or not w[0].screen: f()
    else:
        a = max(w[0].screen.areas, key=lambda a: a.width * a.height); a.type = 'VIEW_3D'
        with C.temp_override(window=w[0], area=a, region=[r for r in a.regions if r.type == 'WINDOW'][0]): f()
    keys(n)
for t in ('Location', 'LocRotScale', 'BUILTIN_KSI_VisualLoc', 'Scaling'): op('insert ' + t, lambda: O.anim.keyframe_insert_by_name(type=t))
S.frame_set(20); op('insert Available', lambda: O.anim.keyframe_insert_by_name(type='Available')); op('delete by name', lambda: O.anim.keyframe_delete_by_name(type='Scaling')); op('delete here', lambda: O.anim.keyframe_delete_v3d()); op('clear', lambda: O.anim.keyframe_clear_v3d())
# Motion paths
o.animation_data_clear()
for f in (1, 11): o.location = (f, 0, 1); o.keyframe_insert('location', frame=f)
v = o.animation_visualization.motion_path; v.type = 'RANGE'; O.object.paths_calculate(display_type='RANGE', range='SCENE'); m = o.motion_path; fact('path', [m.frame_start, m.frame_end, m.length, [[*q.co] for q in m.points][:12:3]]); O.object.paths_clear(); fact('no path', o.motion_path)
