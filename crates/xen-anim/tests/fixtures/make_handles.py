"""F-curve handles before and after `FCurve.update()` in Blender 5.2.1, over all pairs of handle types. Writes handles.json beside this file.
Run: blender -b --factory-startup --python make_handles.py"""
import bpy, json, os, random
R = random.Random(8); u = R.uniform; T = ['AUTO', 'AUTO_CLAMPED', 'VECTOR', 'ALIGNED', 'FREE']; out = []
ob = bpy.data.objects.new('o', None); bpy.context.scene.collection.objects.link(ob)
state = lambda fc: [[*k.co, *k.handle_left, *k.handle_right] for k in fc.keyframe_points]
for i in range(700):
    ob.animation_data_clear(); ob.keyframe_insert('location', index=0, frame=1); fc = ob.animation_data.action.layers[0].strips[0].channelbags[0].fcurves[0]; fc.keyframe_points.clear()
    n = [1, 2, 3, 3, 4, 6][i % 6]; x = u(-3, 3); mixed = i % 5 != 0
    for k in range(n): x += u(.5, 9); fc.keyframe_points.insert(x, round(u(-3, 3), 1) if i % 4 else R.choice([-1., 0., 1.]))
    smooth = ['CONT_ACCEL', 'NONE'][i % 3 == 0]; fc.auto_smoothing = smooth; fc.extrapolation = ['CONSTANT', 'LINEAR'][i // 2 % 2]; cyc = i % 7 == 6 and n > 1
    if cyc: fc.modifiers.new('CYCLES')
    for k in fc.keyframe_points:
        k.interpolation = R.choice(['BEZIER', 'BEZIER', 'BEZIER', 'LINEAR', 'SINE', 'CONSTANT']) if i % 2 else 'BEZIER'
        k.handle_left_type = R.choice(T); k.handle_right_type = R.choice(T) if mixed else k.handle_left_type
        k.handle_left = (k.co[0] - u(.2, 5), k.co[1] + u(-3, 3)); k.handle_right = (k.co[0] + u(.2, 5), k.co[1] + u(-3, 3))
    types = [[k.handle_left_type, k.handle_right_type, k.interpolation] for k in fc.keyframe_points]; before = state(fc); fc.update()
    if [[k.handle_left_type, k.handle_right_type, k.interpolation] for k in fc.keyframe_points] != types: print('CHANGED', i)
    out.append({'smooth': smooth, 'extrapolation': fc.extrapolation, 'cycles': cyc, 'types': types, 'before': before, 'after': state(fc)})
d = ob.driver_add('location', 1); print('DRIVER', d.extrapolation, len(d.keyframe_points), d.auto_smoothing)
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'handles.json'), 'w'), separators=(',', ':')); print('MADE', len(out))
