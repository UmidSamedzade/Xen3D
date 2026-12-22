"""Instanced collections with offsets, and driver curves beyond their ends, in Blender 5.2.1. Writes offset.json beside this file.
Run: blender -b --factory-startup --python make_offset.py"""
import bpy, json, os
from mathutils import Euler
for c in (bpy.data.objects, bpy.data.meshes):
    for x in list(c): c.remove(x)
S = bpy.context.scene; out = {}
def new(name, coll, at, rot=(0, 0, 0), size=(1, 1, 1)): o = bpy.data.objects.new(name, None); coll.objects.link(o); o.location = at; o.rotation_euler = rot; o.scale = size; return o
a = bpy.data.collections.new('a'); b = bpy.data.collections.new('b'); a.instance_offset = (1, 2, -.5); b.instance_offset = (-.3, .4, 2)
me = bpy.data.meshes.new('m'); me.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2)]); t = bpy.data.objects.new('t', me); a.objects.link(t); t.location = (.7, .1, .2); t.rotation_euler = (.3, .2, .1)
def inst(name, coll, c, *p): o = new(name, coll, *p); o.instance_type = 'COLLECTION'; o.instance_collection = c; return o
inst('inner', b, a, (.5, -1, 1), (.2, .5, .9), (1, 2, .5)); inst('one', S.collection, a, (3, 0, 0), (0, .4, 0), (2, 1, 1)); inst('two', S.collection, b, (0, 5, 0), (1, 0, .3))
bpy.context.view_layer.update(); D = bpy.context.evaluated_depsgraph_get()
out['at'] = sorted([i.parent.original.name if i.parent else '', [x for r in i.matrix_world for x in r]] for i in D.object_instances if i.is_instance and i.object.type == 'MESH')
out['drivers'] = []; e = new('e', S.collection, (0, 0, 0))
for ext in ('LINEAR', 'CONSTANT'):
    f = e.driver_add('location', 0); f.driver.type = 'SCRIPTED'; f.driver.expression = 'frame'
    for m in list(f.modifiers): f.modifiers.remove(m)
    f.keyframe_points.clear()
    for x, y in ((2, 1), (6, 4), (9, 3)): f.keyframe_points.insert(x, y).interpolation = 'LINEAR'
    f.extrapolation = ext; vals = []
    for fr in (-3, 2, 4, 8, 9, 15): S.frame_set(fr); vals.append([fr, e.evaluated_get(bpy.context.evaluated_depsgraph_get()).location.x])
    out['drivers'].append([ext, [[*k.co, *k.handle_left, *k.handle_right] for k in f.keyframe_points], vals]); e.driver_remove('location', 0)
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'offset.json'), 'w'), separators=(',', ':')); print('MADE', out)
