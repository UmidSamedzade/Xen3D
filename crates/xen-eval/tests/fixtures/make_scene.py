"""Evaluated scenes measured in Blender 5.2.1: transforms, modifiers, skinning, instances, focus. Writes scene.json beside this file.
Run: blender -b --factory-startup --python make_scene.py"""
import bpy, bmesh, json, math, os, random
from mathutils import Matrix, Vector
R = random.Random(5); u = R.uniform; vec = lambda a: [u(-a, a) for _ in range(3)]
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
sc = bpy.context.scene; flat = lambda m: [round(x, 7) for r in m for x in r]
def cube(name, s, at, rot=(0, 0, 0)):
    m = bpy.data.meshes.new(name); b = bmesh.new(); bmesh.ops.create_cube(b, size=s); b.to_mesh(m); b.free(); o = bpy.data.objects.new(name, m); o.location = at; o.rotation_euler = rot; sc.collection.objects.link(o); return o
def src(o): return {'verts': [x for v in o.data.vertices for x in v.co], 'faces': [list(p.vertices) for p in o.data.polygons]}
base = {}
def keep(o): base[o.name] = src(o); return o
a = keep(cube('body', 2, (.2, .1, .3), (.2, .4, -.3))); b = keep(cube('cut', 1.1, (.9, .4, .2), (.5, .1, .7))); k = keep(cube('level', 1.5, (4, 0, 0)))
p = bpy.data.objects.new('mover', None); sc.collection.objects.link(p); p.location = (.1, .2, -.1); p.rotation_euler = (.1, .3, .2); p.scale = (1.1, .9, 1.2); b.parent = p; b.matrix_parent_inverse = Matrix.Translation((.05, 0, .1))
m = a.modifiers.new('Cut', 'BOOLEAN'); m.object = b; m.solver = 'EXACT'
m = k.modifiers.new('Sub', 'SUBSURF'); m.levels = 1; m.render_levels = 2
# a limb with an armature, shape key, and a subdivision after it
vs = []; fs = []; n, rings = 8, 9
for j in range(rings): vs += [(.2 * math.cos(2 * math.pi * i / n), .25 * math.sin(2 * math.pi * i / n), 2 * j / (rings - 1)) for i in range(n)]
for j in range(rings - 1): fs += [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for i in range(n)]
me = bpy.data.meshes.new('limb'); me.from_pydata(vs, [], fs); limb = bpy.data.objects.new('limb', me); sc.collection.objects.link(limb); limb.location = (-3, 0, 0); keep(limb)
rg = bpy.data.objects.new('rig', bpy.data.armatures.new('rig')); sc.collection.objects.link(rg); rg.location = (-3, .1, 0); rg.rotation_euler = (0, 0, .4); bpy.context.view_layer.objects.active = rg; bpy.ops.object.mode_set(mode='EDIT')
e = rg.data.edit_bones; q = e.new('up'); q.head = (0, 0, 0); q.tail = (0, 0, 1); r = e.new('low'); r.head = (0, 0, 1); r.tail = (0, 0, 2); r.parent = q; r.use_connect = True; bpy.ops.object.mode_set(mode='OBJECT')
for nm in ('up', 'low'):
    g = limb.vertex_groups.new(name=nm)
    for v in me.vertices: t = min(max(v.co.z - .5, 0), 1); g.add([v.index], (1 - t) if nm == 'up' else t, 'REPLACE')
limb.shape_key_add(name='Basis'); s = limb.shape_key_add(name='fat')
for x in s.data: x.co = (x.co.x * 1.5, x.co.y * 1.3, x.co.z)
s.value = .25; d = s.driver_add('value').driver; d.type = 'SCRIPTED'; v = d.variables.new(); v.name = 'x'; v.targets[0].id = p; v.targets[0].data_path = 'location.x'; d.expression = 'x * 3 + frame / 20'
m = limb.modifiers.new('A', 'ARMATURE'); m.object = rg; m = limb.modifiers.new('S', 'SUBSURF'); m.levels = m.render_levels = 1
pb = rg.pose.bones['low']; pb.rotation_mode = 'XYZ'; pb.rotation_euler = (.9, .2, .1); pb.keyframe_insert('rotation_euler', frame=1); pb.rotation_euler = (1.4, -.2, .3); pb.keyframe_insert('rotation_euler', frame=11)
# a part held by a bone, a collection instanced twice (once inside another), a camera focused on an object
hold = keep(cube('held', .3, (0, .1, 0))); hold.parent = rg; hold.parent_type = 'BONE'; hold.parent_bone = 'low'
c1 = bpy.data.collections.new('Inner'); c2 = bpy.data.collections.new('Outer'); i1 = keep(cube('part.1', .4, (.5, 0, 0), (.3, 0, 0))); i2 = keep(cube('part.2', .2, (0, .5, 0))); sc.collection.objects.unlink(i1); sc.collection.objects.unlink(i2); c1.objects.link(i1); c2.objects.link(i2)
def inst(name, c, at, coll): o = bpy.data.objects.new(name, None); o.instance_type = 'COLLECTION'; o.instance_collection = c; o.location = at; o.rotation_euler = vec(1); coll.objects.link(o); return o
inst('nest', c1, (1, 1, 0), c2); inst('one', c1, (0, 5, 0), sc.collection); inst('two', c2, (0, 7, 0), sc.collection)
cam = bpy.data.objects.new('cam', bpy.data.cameras.new('cam')); sc.collection.objects.link(cam); cam.location = (0, -8, 1); cam.rotation_euler = (1.4, 0, .2); cam.data.dof.use_dof = True; cam.data.dof.focus_object = a; sc.camera = cam
sc.frame_set(6); dg = bpy.context.evaluated_depsgraph_get(); dg.update(); out = {'frame': 6, 'base': base, 'objects': {}, 'meshes': {}, 'instances': []}
for o in bpy.data.objects:
    if o.name in ('nest', 'part.1', 'part.2'): continue
    out['objects'][o.name] = {'world': flat(o.matrix_world), 'trs': [list(o.location), list(o.rotation_euler), list(o.scale)], 'inverse': flat(o.matrix_parent_inverse)}
for o in ('nest', 'part.1', 'part.2'): x = bpy.data.objects[o]; out['objects'][o] = {'trs': [list(x.location), list(x.rotation_euler), list(x.scale)]}
for o in (a, k, limb):
    z = o.evaluated_get(dg); q = z.to_mesh(); b = bmesh.new(); b.from_mesh(q); out['meshes'][o.name] = {'verts': [round(x, 6) for v in q.vertices for x in v.co] if o is not a else [], 'counts': [len(q.vertices), len(q.edges), len(q.polygons)], 'volume': b.calc_volume(), 'area': sum(f.calc_area() for f in b.faces)}; b.free()
for i in dg.object_instances: out['instances'].append({'name': i.object.name, 'matrix': flat(i.matrix_world), 'random': i.random_id, 'type': i.object.type, 'copy': i.is_instance})
fc = rg.animation_data.action.layers[0].strips[0].channelbags[0].fcurves
out['keys'] = [[f.array_index, [[*w.co, *w.handle_left, *w.handle_right] for w in f.keyframe_points]] for f in fc]
out['weights'] = [[[g.group, g.weight] for g in v.groups] for v in me.vertices]; out['shape'] = [x for w in s.data for x in w.co]; out['driven'] = s.value; out['bones'] = {b.name: [list(b.head_local), list(b.tail_local), flat(b.matrix_local)] for b in rg.data.bones}
def dist(): z = cam.matrix_world; return abs((a.matrix_world.translation - z.translation).dot(z.to_3x3() @ Vector((0, 0, -1))))
out['focus'] = dist(); json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'scene.json'), 'w'), separators=(',', ':')); print('MADE', len(out['instances']), out['driven'])
