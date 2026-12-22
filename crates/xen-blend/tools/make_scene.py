"""Makes the test scene: one of every modifier, constraint and node with its settings moved off their defaults, plus meshes, rigs, curves, hair, images and
animation. Everything is made here. The values follow from the names, so the file can be made again.
Run: blender -b --factory-startup --python tools/make_scene.py -- schema-folder tests/fixtures/scene.blend.bin"""
import bpy, json, math, os, random, sys, zlib, numpy as np
from mathutils import Matrix
SCHEMA, OUT = sys.argv[sys.argv.index('--') + 1:][:2]; load = lambda n: json.load(open(os.path.join(SCHEMA, n + '.json'))); D = bpy.data
for x in (D.objects, D.meshes, D.materials, D.lights, D.cameras, D.worlds, D.collections): [x.remove(i) for i in list(x)]
sc = bpy.context.scene; root = sc.collection
def obj(n, d, c=None): o = D.objects.new(n, d); (c or root).objects.link(o); return o
def grid(n, k=4):
    m = D.meshes.new(n); m.from_pydata([(x / k, y / k, math.sin(x * 1.7 + y) * .1) for y in range(k + 1) for x in range(k + 1)], [], [(y * (k + 1) + x, y * (k + 1) + x + 1, (y + 1) * (k + 1) + x + 1, (y + 1) * (k + 1) + x) for y in range(k) for x in range(k)]); return m
REF = {}
SKIP = {'name', 'is_runtime_data', 'type', 'show_viewport', 'show_expanded', 'show_in_editmode', 'show_on_cage', 'is_active', 'use_pin_to_last', 'node_tree', 'node_group', 'action', 'active_item', 'active_index', 'use_fake_user', 'use_extra_user', 'tag', 'file_format', 'source', 'use_nodes', 'engine', 'mode', 'socket_idname', 'preview_render_type', 'bake_directory', 'filepath', 'script', 'text', 'cache_file', 'animation_data', 'grease_pencil', 'parent', 'data', 'shape_keys', 'texture_mesh', 'texspace_location', 'texspace_size', 'joint_bindings', 'chain_count', 'action_slot_handle', 'action_slot', 'instance_type', 'instance_collection', 'hide_viewport', 'body', 'use_auto_texspace', 'matrix_inverse', 'frame_start', 'frame_end', 'frame_current', 'camera', 'world', 'dimensions'}
def shake(o, key, only=None):
    """Moves every plain property off its default, repeatably."""
    for p in o.bl_rna.properties:
        k = p.identifier
        if k in SKIP or k.startswith('bl_') or p.is_readonly or only is not None and k not in only or p.type == 'COLLECTION': continue
        r = random.Random(zlib.crc32((key + k).encode()))
        try:
            if p.type == 'POINTER':
                if p.fixed_type.identifier in REF: setattr(o, k, REF[p.fixed_type.identifier])
            elif p.type == 'BOOLEAN': setattr(o, k, [r.random() < .5 for _ in range(p.array_length)] if p.is_array else r.random() < .7)
            elif p.type == 'ENUM':
                i = [x.identifier for x in p.enum_items if x.identifier]
                if i: setattr(o, k, set(r.sample(i, max(1, len(i) // 2))) if p.is_enum_flag else r.choice(i))
            elif p.type == 'STRING': setattr(o, k, r.choice(['Group', 'left']) if 'group' in k else 'text_%d' % r.randrange(99))
            elif p.array_dimensions[1] if p.is_array else False: continue
            else:
                lo, hi = max(p.soft_min, -5), min(p.soft_max, 9); f = (lambda: r.randint(int(lo), max(int(lo), int(hi)))) if p.type == 'INT' else (lambda: r.uniform(lo, hi)); setattr(o, k, [f() for _ in range(p.array_length)] if p.is_array else f())
        except (TypeError, AttributeError, ValueError, RuntimeError): pass
tgt = obj('Target', grid('TargetMesh', 2)); REF['Object'] = tgt; REF['Material'] = D.materials.new('Red'); img = D.images.new('Gen', 8, 4, float_buffer=True); img.generated_color = (.1, .2, .3, .5); REF['Image'] = img; REF['Collection'] = D.collections.new('Parts'); root.children.link(REF['Collection'])
off = D.collections.new('Off'); off.hide_render = True; root.children.link(off); inner = D.collections.new('Inner'); off.children.link(inner); inner.instance_offset = (1, 2, 3); lay = D.collections.new('Excluded'); root.children.link(lay); bpy.context.view_layer.layer_collection.children['Excluded'].exclude = True
# Modifiers, unseen by the viewport so that nothing is evaluated.
for k, props in load('modifiers').items():
    if k in ('MULTIRES', 'MESH_SEQUENCE_CACHE', 'PARTICLE_SYSTEM', 'NODES', 'DYNAMIC_PAINT', 'FLUID') or k.startswith(('GREASE', 'LINEART')): continue
    for d in (grid('M ' + k, 1), D.curves.new('M ' + k, 'CURVE')):
        o = obj('Mod ' + k, d, inner)
        for g in ('Group', 'left'):
            if d.id_type == 'MESH': o.vertex_groups.new(name=g)
        try: m = o.modifiers.new('My ' + k.title(), k)
        except (TypeError, RuntimeError): m = None
        if m: break
        D.objects.remove(o)
    if m: m.show_viewport = False; shake(m, k)
# Constraints, on an armature.
arm = D.armatures.new('Rig'); rig = obj('RigOb', arm); bpy.context.view_layer.objects.active = rig; bpy.ops.object.mode_set(mode='EDIT'); prev = None
for i in range(6):
    b = arm.edit_bones.new('Bone.%03d' % i); b.head = (i * .3, math.sin(i) * .4, i * .5); b.tail = (i * .3 + .1, math.cos(i) * .3, i * .5 + .4); b.roll = i * 1.1 - 2; b.parent = prev; b.use_connect = False; prev = b if i != 3 else None
b = arm.edit_bones.new('Child'); b.parent = arm.edit_bones['Bone.001']; b.head = b.parent.tail; b.tail = b.head; b.tail.z += .5; b.use_connect = True
bpy.ops.object.mode_set(mode='OBJECT'); c1 = arm.collections.new('Main'); c2 = arm.collections.new('Extra'); c1.assign(arm.bones['Bone.000']); c2.assign(arm.bones['Bone.000']); c2.assign(arm.bones['Child'])
for b in arm.bones: shake(b, b.name, {'use_deform', 'inherit_scale', 'use_inherit_rotation', 'use_local_location', 'head_radius', 'tail_radius', 'envelope_distance', 'bbone_segments', 'bbone_x', 'bbone_curveinx', 'hide_select'})
arm.bones['Child']['tension'] = 2.5
for i, (k, p) in enumerate(load('constraints').items()):
    b = rig.pose.bones[i % 7]
    try: c = b.constraints.new(k)
    except (TypeError, RuntimeError): continue
    c.name = 'My ' + k.title(); shake(c, k); c.mute = i % 2 == 0
    if k == 'CHILD_OF': c.inverse_matrix = Matrix.Rotation(.5, 4, 'X') @ Matrix.Translation((1, 2, 3))
    if k == 'ARMATURE':
        for w in (.25, .75): t = c.targets.new(); t.target = rig; t.subtarget = 'Bone.000'; t.weight = w
for i, b in enumerate(rig.pose.bones): b.rotation_mode = ('QUATERNION', 'XYZ', 'ZYX', 'AXIS_ANGLE', 'YXZ')[i % 5]; b.location = (i, .5, -i); b.rotation_euler = (.1 * i, .2, .3); b.scale = (1, 1 + i, 1); shake(b, b.name, {'lock_location', 'lock_ik_x', 'ik_stretch', 'use_ik_limit_x', 'ik_min_x', 'ik_max_x', 'ik_stiffness_y', 'custom_shape_translation'})
rig.pose.bones[0]['ik'] = 1.0; rig.pose.bones[0]['deep'] = {'a': 1, 'b': {'c': 'text'}}
# Every node of both kinds.
mat = D.materials.new('AllNodes'); mat.use_nodes = True; geo = D.node_groups.new('AllGeometry', 'GeometryNodeTree'); shared = D.node_groups.new('Shared', 'ShaderNodeTree')
for n, t, io in (('Amount', 'NodeSocketFloat', 'INPUT'), ('Tint', 'NodeSocketColor', 'INPUT'), ('Way', 'NodeSocketVector', 'INPUT'), ('Out', 'NodeSocketShader', 'OUTPUT')):
    s = shared.interface.new_socket(n, socket_type=t, in_out=io)
    if n == 'Amount': s.default_value = .625; s.hide_value = True
shared.nodes.new('NodeGroupInput'); shared.nodes.new('NodeGroupOutput')
for table, tree in (('shader_nodes', mat.node_tree), ('geometry_nodes', geo)):
    for i, k in enumerate(load(table)):
        try: n = tree.nodes.new(k)
        except RuntimeError: continue
        n.location = (i % 12 * 200, -(i // 12) * 300); n.mute = i % 9 == 0; n.label = 'label %d' % i if i % 5 == 0 else ''; shake(n, k)
        for j, s in enumerate(n.inputs):
            if hasattr(s, 'default_value') and s.type in ('VALUE', 'INT', 'BOOLEAN', 'VECTOR', 'RGBA', 'STRING', 'ROTATION') and not s.is_unavailable: shake(s, k + str(j), {'default_value'})
            elif s.type == 'OBJECT': s.default_value = tgt
tr = mat.node_tree; ns = tr.nodes; g = ns.new('ShaderNodeGroup'); g.node_tree = shared; g.name = 'Uses Shared'; g.inputs['Amount'].default_value = .125
r = next(n for n in ns if n.bl_idname == 'ShaderNodeValToRGB').color_ramp; r.interpolation = 'CONSTANT'; r.elements.new(.3).color = (.9, .1, .2, .7); r.elements[0].position = .05; q = D.materials.new('Ramps'); q.use_nodes = True
for i, w in enumerate((('RGB', 'EASE', 'NEAR'), ('HSV', 'LINEAR', 'CW'), ('HSL', 'LINEAR', 'FAR'), ('RGB', 'B_SPLINE', 'NEAR'), ('RGB', 'CARDINAL', 'NEAR'))):
    x = q.node_tree.nodes.new('ShaderNodeValToRGB').color_ramp; x.color_mode = w[0]
    if w[0] == 'RGB': x.interpolation = w[1]
    else: x.hue_interpolation = w[2]
for n in ns:
    if hasattr(n, 'mapping') and isinstance(n.mapping, bpy.types.CurveMapping): c = n.mapping.curves[0]; c.points.new(.4, .7).handle_type = 'VECTOR'; c.points.new(.6, .65).handle_type = 'AUTO_CLAMPED'; n.mapping.extend = 'HORIZONTAL'; n.mapping.update()
by = {n.bl_idname: n for n in ns}
for a, o, b, i in (('ShaderNodeTexImage', 0, 'ShaderNodeBsdfPrincipled', 0), ('ShaderNodeTexCoord', 2, 'ShaderNodeMapping', 0), ('ShaderNodeMapping', 0, 'ShaderNodeTexImage', 0), ('ShaderNodeTexNoise', 0, 'ShaderNodeBump', 2)): tr.links.new(by[a].outputs[o], by[b].inputs[i])
tr.links.new(by['ShaderNodeTexVoronoi'].outputs[0], by['ShaderNodeEmission'].inputs[1]).is_muted = True; ns.active = by['ShaderNodeTexImage']
# A Geometry Nodes modifier with inputs, a menu among them.
gg = D.node_groups.new('Scatter', 'GeometryNodeTree')
for n, t in (('Geometry', 'NodeSocketGeometry'), ('Count', 'NodeSocketInt'), ('Size', 'NodeSocketFloat'), ('Around', 'NodeSocketObject'), ('Style', 'NodeSocketMenu'), ('Way', 'NodeSocketVector')): gg.interface.new_socket(n, socket_type=t, in_out='INPUT')
gi = gg.nodes.new('NodeGroupInput'); ms = gg.nodes.new('GeometryNodeMenuSwitch'); ms.enum_items.clear(); [ms.enum_items.new(x) for x in ('Round', 'Square')]; gg.links.new(gi.outputs['Style'], ms.inputs[0]); go = obj('GeoUser', grid('GeoMesh', 1)); gm = go.modifiers.new('Scatter', 'NODES'); gm.node_group = gg
for s in gg.interface.items_tree:
    if s.name in ('Count', 'Size', 'Around', 'Way'): getattr(gm.properties.inputs, s.identifier).value = {'Count': 7, 'Size': .35, 'Around': tgt, 'Way': (1, 2, 3)}[s.name]
# A mesh with every kind of attribute, weights, shape keys, custom normals and two UV maps.
me = grid('Full', 6); full = obj('Full', me); rnd = np.random.default_rng(5); me.materials.append(REF['Material']); me.materials.append(None); me.materials.append(mat); full.material_slots[2].link = 'OBJECT'; full.material_slots[2].material = q
for i, t in enumerate(('FLOAT', 'INT', 'BOOLEAN', 'FLOAT_VECTOR', 'FLOAT2', 'FLOAT_COLOR', 'BYTE_COLOR', 'INT8', 'QUATERNION', 'STRING')):
    dom = ('POINT', 'EDGE', 'FACE', 'CORNER')[i % 4]; dom = 'POINT' if t == 'FLOAT2' else dom; a = me.attributes.new('a_' + t.lower(), t, dom); n = len(a.data)
    if t == 'STRING': [setattr(x, 'value', b'item %d' % j) for j, x in enumerate(a.data)]; continue
    f, w = {'FLOAT_VECTOR': ('vector', 3), 'FLOAT2': ('vector', 2), 'FLOAT_COLOR': ('color', 4), 'BYTE_COLOR': ('color', 4), 'QUATERNION': ('value', 4)}.get(t, ('value', 1)); a.data.foreach_set(f, (rnd.random(n * w) * (50 if 'INT' in t else 1)).astype({'INT': 'i4', 'INT8': 'i4', 'BOOLEAN': 'bool'}.get(t, 'f4')) if t != 'BOOLEAN' else rnd.random(n) > .5)
for i, n in enumerate(('UVMap', 'Second')): u = me.uv_layers.new(name=n); u.uv.foreach_set('vector', rnd.random(len(me.loops) * 2).astype('f4'))
me.uv_layers.active_index = 1; me.uv_layers['Second'].active_render = True; me.polygons.foreach_set('material_index', rnd.integers(0, 3, len(me.polygons)).astype('i4')); me.polygons.foreach_set('use_smooth', rnd.random(len(me.polygons)) > .2); me.edges.foreach_set('use_edge_sharp', rnd.random(len(me.edges)) > .8); me.edges.foreach_set('use_seam', rnd.random(len(me.edges)) > .7)
for n in ('hips', 'spine', 'empty'): full.vertex_groups.new(name=n)
for v in me.vertices:
    if v.index % 3: full.vertex_groups['spine'].add([v.index], .1 + v.index / 100, 'REPLACE')
    if v.index % 4 == 0: full.vertex_groups['hips'].add([v.index], .5, 'REPLACE')
for i, n in enumerate(('Basis', 'Smile', 'Blink')):
    b = full.shape_key_add(name=n, from_mix=False)
    if i: b.value = .3 * i; b.slider_max = 2; b.vertex_group = 'spine' if i == 1 else ''; b.mute = i == 2; b.points.foreach_set('co', (np.array([v.co for v in me.vertices], 'f4') + rnd.random((len(me.vertices), 3)).astype('f4') * .1).reshape(-1))
me.shape_keys.key_blocks['Blink'].relative_key = me.shape_keys.key_blocks['Smile']
nn = np.array([n.vector for n in me.corner_normals], 'f4') + rnd.normal(0, .35, (len(me.loops), 3)); nn /= np.linalg.norm(nn, axis=1, keepdims=True); nn[::11] = 0; me.normals_split_custom_set(nn.tolist()); full.parent = rig; full.parent_type = 'BONE'; full.parent_bone = 'Bone.002'; full.matrix_parent_inverse = Matrix.Translation((.5, 0, 1)) @ Matrix.Rotation(1, 4, 'Z')
skin = obj('Skinned', grid('SkinMesh', 1)); skin.parent = rig; skin.parent_type = 'ARMATURE'; D.meshes.new('Nothing')
fold = D.meshes.new('Flip'); fold.from_pydata([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (.5, .5, 1), (3, 3, 3), (4, 4, 4)], [(5, 6)], [(0, 1, 2, 3), (0, 1, 4), (1, 2, 4), (4, 2, 3)]); obj('Flip', fold); fold.shade_smooth()
# Transforms, custom properties.
e = obj('Empty', None); e.location = (1, 2, 3); e.rotation_mode = 'ZXY'; e.rotation_euler = (.1, .2, .3); e.scale = (1, -2, 3); e.delta_location = (4, 5, 6); e.delta_rotation_euler = (.4, .5, .6); e.delta_scale = (2, 2, 2); shake(e, 'Empty', {'empty_display_type', 'empty_display_size', 'color', 'pass_index', 'hide_render', 'lock_rotation'}); shake(tgt, 'Target', {'visible_camera', 'visible_diffuse', 'visible_glossy', 'visible_transmission', 'visible_volume_scatter', 'visible_shadow', 'is_holdout', 'is_shadow_catcher', 'display_type', 'show_wire'})
e['int'] = 3; e['float'] = 1.5; e['text'] = 'héllo'; e['list'] = [1.0, 2.0, 3.0]; e['ints'] = [1, 2]; e['flag'] = True; e['who'] = tgt; e['group'] = {'x': 1, 'y': {'z': 2.0}}; inst = obj('Instancer', None); inst.instance_type = 'COLLECTION'; inst.instance_collection = REF['Collection']
# Lights, cameras, worlds.
for t in ('POINT', 'SUN', 'SPOT', 'AREA'): l = D.lights.new('L ' + t, t); shake(l, t); obj('L ' + t, l)
for i, t in enumerate(('PERSP', 'ORTHO', 'PANO')): c = D.cameras.new('Cam ' + t); shake(c, t); c.type = t; shake(c.dof, t); sc.camera = obj('Cam ' + t, c)
w = D.worlds.new('Sky'); shake(w, 'Sky'); w.node_tree.nodes[0].inputs[0].default_value = (.1, .2, .3, 1); sc.world = w; shake(D.materials['Red'], 'Red')
# Curves, text, hair.
for t in ('POLY', 'NURBS', 'BEZIER'):
    for dim in ('2D', '3D'):
        c = D.curves.new('Curve %s %s' % (t, dim), 'CURVE'); c.dimensions = dim; shake(c, t + dim); c.fill_mode = 'BOTH' if dim == '2D' else 'HALF'; s = c.splines.new(t); pts = s.bezier_points if t == 'BEZIER' else s.points; pts.add(4)
        for i, p in enumerate(pts):
            p.co = (i, math.sin(i), 0, 1)[:len(p.co)]; p.radius = 1 + i * .1; p.tilt = i * .2
            if t == 'BEZIER': p.handle_left_type = ('FREE', 'AUTO', 'VECTOR', 'ALIGNED')[i % 4]; p.handle_right_type = ('ALIGNED', 'FREE', 'AUTO', 'VECTOR')[i % 4]
        s.use_cyclic_u = dim == '2D'; s.use_endpoint_u = True; s.order_u = 3; s.resolution_u = 7; s.use_smooth = False; c.materials.append(REF['Material']); c.bevel_object = D.objects.get('Curve POLY 2D'); obj(c.name, c)
t = D.curves.new('Words', 'FONT'); shake(t, 'Words'); t.body = 'Two\nlines ü'; t.taper_object = D.objects['Curve POLY 2D']; t.follow_curve = D.objects['Curve NURBS 3D']; obj('Words', t)
D.curves['Curve BEZIER 3D'].taper_object = D.objects['Curve POLY 2D']
t = D.curves.new('Styled', 'FONT'); t.body = 'abcd'; t.body_format[1].use_bold = True; t.body_format[2].kerning = .5; obj('Styled', t); t = D.curves.new('Plain', 'FONT'); t.body = 'abcd'; obj('Plain', t)
for i in (0, 1): t = D.curves.new('Colour %d' % i, 'FONT'); t.body = 'ab'; t.materials.append(REF['Material']); t.materials.append(REF['Material']); t.body_format[1].material_index = i; obj(t.name, t)
h = D.hair_curves.new('Hair'); h.add_curves([3, 5, 2]); h.points.foreach_set('position', rnd.random(30).astype('f4')); a = h.attributes.new('radius', 'FLOAT', 'POINT'); a.data.foreach_set('value', rnd.random(10).astype('f4')); a = h.attributes.new('surface_uv_coordinate', 'FLOAT2', 'CURVE'); a.data.foreach_set('vector', rnd.random(6).astype('f4')); h.surface = full; h.surface_uv_map = 'UVMap'; h.materials.append(mat); obj('Hair', h)
# A packed image.
pk = D.images.new('Packed', 16, 8, alpha=True); pk.pixels.foreach_set(np.linspace(0, 1, 16 * 8 * 4, dtype='f4')); pk.pack(); pk.colorspace_settings.name = 'Non-Color'; pk.alpha_mode = 'CHANNEL_PACKED'; pk.use_fake_user = True
# Animation and drivers.
for f, x in ((1, 0), (10, 2), (24, 1)): e.location.x = x; e.keyframe_insert('location', index=0, frame=f, group='Move')
fc = e.animation_data.action.layers[0].strips[0].channelbags[0].fcurves[0]
for p, (i, s) in zip(fc.keyframe_points, (('BEZIER', 'AUTO'), ('ELASTIC', 'EASE_OUT'), ('CONSTANT', 'AUTO'))): p.interpolation = i; p.easing = s; p.handle_left_type = 'VECTOR'
fc.extrapolation = 'LINEAR'; act = e.animation_data.action; act.use_frame_range = True; act.frame_start = 2; act.frame_end = 20; act['note'] = 'x'
mat.node_tree.keyframe_insert('nodes["%s"].inputs[1].default_value' % by['ShaderNodeEmission'].name, frame=3)
d = full.driver_add('scale', 1); dr = d.driver; dr.type = 'SCRIPTED'; dr.expression = 'a * 2 + max(b, c)'
for n, k in (('a', 'SINGLE_PROP'), ('b', 'TRANSFORMS'), ('c', 'LOC_DIFF')):
    v = dr.variables.new(); v.name = n; v.type = k
    for x in v.targets: x.id = rig; x.bone_target = 'Bone.001'; x.data_path = 'pose.bones["Bone.000"]["ik"]' if k == 'SINGLE_PROP' else ''; x.transform_type = 'ROT_Y'; x.transform_space = 'LOCAL_SPACE'; x.rotation_mode = 'SWING_TWIST_X'
d = me.shape_keys.key_blocks['Smile'].driver_add('value'); v = d.driver.variables.new(); v.targets[0].id = full; v.targets[0].data_path = 'location.x'; d.driver.type = 'SUM'
d = tgt.driver_add('location', 2); v = d.driver.variables.new(); v.targets[0].id_type = 'KEY'; v.targets[0].id = me.shape_keys; v.targets[0].data_path = 'key_blocks["Blink"].value'; d.driver.type = 'MAX'
# Scene settings.
for n, o in (('scene', sc), ('render', sc.render), ('bake', sc.render.bake), ('image', sc.render.image_settings), ('cycles', sc.cycles), ('eevee', sc.eevee), ('view', sc.view_settings), ('units', sc.unit_settings), ('display', sc.display), ('shading', sc.display.shading)): shake(o, n)
sc.render.engine = 'CYCLES'; sc.cycles.samples = 77; sc.view_settings.view_transform = 'Filmic'; sc.view_settings.look = 'High Contrast'; sc.frame_set(12, subframe=.25); sc['project'] = 'test'; sc.render.filepath = '//out/pic'
for m in (*D.materials, *D.node_groups, *D.worlds, *D.lights, *D.cameras, *D.meshes, *D.curves): m.use_fake_user = True
tmp = OUT + '.blend'; bpy.context.preferences.filepaths.save_version = 0; bpy.ops.wm.save_as_mainfile(filepath=os.path.abspath(tmp), compress=True, relative_remap=False, copy=True); os.replace(tmp, OUT); print('SAVED', os.path.getsize(OUT))
