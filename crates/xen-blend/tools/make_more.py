"""The second test scene: settings groups (rigid bodies, cloth, fluid, particles ...), lattices, metaballs, volumes, point clouds, textures, NLA, curve
modifiers, the compositor, texts. Run: blender -b --factory-startup --python tools/make_more.py -- schema-folder tests/fixtures/more.blend.bin"""
import bpy, json, os, random, re, sys, zlib
SCHEMA, OUT = sys.argv[sys.argv.index('--') + 1:][:2]; D = bpy.data; sc = bpy.context.scene
exec(re.search(r"^REF = \{\}\n.*?(?=^\S(?!KIP|ef shake))", open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'make_scene.py'), encoding='utf8').read(), re.S | re.M).group(0).split('\n# ')[0])
for x in (D.objects, D.meshes, D.materials, D.lights, D.cameras, D.worlds, D.collections): [x.remove(i) for i in list(x)]
def mesh(n): m = D.meshes.new(n); m.from_pydata([(0, 0, 0), (1, 0, 0), (1, 1, .2), (0, 1, 0)], [], [(0, 1, 2, 3)]); return m
def obj(n, d=0):
    o = D.objects.new(n, mesh(n) if d == 0 else d); sc.collection.objects.link(o)
    if o.type == 'MESH': [o.vertex_groups.new(name=g) for g in ('Group', 'left')]
    return o
def act(o): bpy.ops.object.select_all(action='DESELECT'); bpy.context.view_layer.objects.active = o; o.select_set(True); return o
col = D.collections.new('Linked'); sc.collection.children.link(col); col.instance_offset = (1, 2, 3); tgt = obj('Target', None)
REF.update({'Object': tgt, 'Collection': col, 'Texture': D.textures.new('Ref', 'CLOUDS')})
off = {'show_viewport', 'show_render'}
r = act(obj('Rigid')); bpy.ops.rigidbody.world_add(); bpy.ops.rigidbody.object_add(); shake(r.rigid_body, 'rb'); shake(sc.rigidbody_world, 'rw', {'time_scale', 'substeps_per_frame', 'solver_iterations', 'use_split_impulse', 'enabled'}); shake(sc.rigidbody_world.effector_weights, 'rwe')
r.rigid_body.type = 'PASSIVE'; r.rigid_body.collision_shape = 'CONVEX_HULL'
for t in ('FIXED', 'HINGE', 'GENERIC_SPRING'): c = act(obj('Con ' + t, None)); bpy.ops.rigidbody.constraint_add(type=t); shake(c.rigid_body_constraint, 'rc' + t); c.rigid_body_constraint.object1 = r
for t in ('WIND', 'VORTEX', 'TURBULENCE'): f = act(obj('Field ' + t, None)); bpy.ops.object.forcefield_toggle(); f.field.type = t; shake(f.field, 'ff' + t)
c = obj('Collide'); c.modifiers.new('c', 'COLLISION'); shake(c.collision, 'col')
s = obj('Soft'); s.modifiers.new('s', 'SOFT_BODY'); shake(s.soft_body, 'sb'); shake(s.soft_body.effector_weights, 'sbe'); s.soft_body.vertex_group_goal = 'left'
s.light_linking.receiver_collection = col
m = obj('Cloth').modifiers.new('c', 'CLOTH'); shake(m.settings, 'cl'); shake(m.settings.effector_weights, 'cle'); shake(m.collision_settings, 'clc')
m = act(obj('Paint')).modifiers.new('d', 'DYNAMIC_PAINT'); bpy.ops.dpaint.type_toggle(type='CANVAS'); shake(m.canvas_settings.canvas_surfaces[0], 'dps', {'dry_speed', 'use_drying', 'effect_ui', 'frame_start', 'frame_end', 'init_color', 'spread_speed', 'brush_collection', 'use_antialiasing'}); m.canvas_settings.canvas_surfaces[0].image_output_path = '//paint'
m = act(obj('Paint Brush')).modifiers.new('d', 'DYNAMIC_PAINT'); m.ui_type = 'BRUSH'; bpy.ops.dpaint.type_toggle(type='BRUSH'); shake(m.brush_settings, 'dpb')
for t in ('DOMAIN', 'FLOW', 'EFFECTOR'):
    m = obj('Fluid ' + t).modifiers.new('f', 'FLUID'); m.fluid_type = t; x = getattr(m, t.lower() + '_settings'); m.show_viewport = False
    shake(x, 'fl' + t, None if t != 'DOMAIN' else {'resolution_max', 'domain_type', 'vorticity', 'alpha', 'beta', 'use_noise', 'noise_scale', 'time_scale', 'use_adaptive_domain', 'gravity', 'cfl_condition', 'viscosity_base', 'use_mesh', 'mesh_scale'})
    if t == 'DOMAIN': x.cache_directory = '//cache'
p = obj('Hairy'); p.modifiers.new('p', 'PARTICLE_SYSTEM'); p.modifiers.new('q', 'PARTICLE_SYSTEM'); a, b = p.particle_systems; b.name = 'Second'
a.settings.name = 'Hair'; a.settings.type = 'HAIR'; b.settings.name = 'Dust'
for i, q in enumerate((a, b)): shake(q.settings, 'ps%d' % i, {'count', 'hair_length', 'mass', 'particle_size', 'size_random', 'normal_factor', 'brownian_factor', 'drag_factor', 'child_type', 'render_type', 'child_percent', 'clump_factor', 'roughness_1', 'kink', 'kink_amplitude', 'use_rotations', 'physics_type', 'emit_from', 'lifetime', 'instance_object', 'use_modifier_stack', 'root_radius', 'tip_radius'}); shake(q.settings.effector_weights, 'pse%d' % i)
b.settings.force_field_1.type = 'CHARGE'; b.settings.force_field_1.strength = 2.5; a.vertex_group_density = 'left'; a.seed = 7
ar = D.armatures.new('Handles'); act(obj('Handles', ar)); bpy.ops.object.mode_set(mode='EDIT')
for i, n in enumerate(('Mid', 'Before', 'After')): e = ar.edit_bones.new(n); e.head = (0, 0, i); e.tail = (0, .2, i + 1)
bpy.ops.object.mode_set(mode='OBJECT'); b = ar.bones['Mid']; b.bbone_segments = 5; b.bbone_handle_type_start = 'ABSOLUTE'; b.bbone_handle_type_end = 'TANGENT'; b.bbone_custom_handle_start = ar.bones['Before']; b.bbone_custom_handle_end = ar.bones['After']
la = D.lattices.new('Lat'); la.points_u, la.points_v, la.points_w = 3, 2, 4; lo = obj('Lattice', la); la.interpolation_type_u = 'KEY_LINEAR'; la.use_outside = True
for i, q in enumerate(la.points): q.co_deform = (q.co[0] + i * .01, q.co[1], q.co[2] - i * .02)
g = lo.vertex_groups.new(name='Top'); g.add([20, 21], .5, 'REPLACE'); lo.shape_key_add(name='Basis'); k = lo.shape_key_add(name='Bulge'); k.data[3].co = (9, 8, 7); k.value = .25
mb = D.metaballs.new('Meta'); obj('Metas', mb); mb.resolution = .3; mb.threshold = .7; mb.materials.append(D.materials.new('MetaMat'))
for t in ('BALL', 'CAPSULE', 'PLANE', 'ELLIPSOID', 'CUBE'): e = mb.elements.new(type=t); shake(e, 'mb' + t)
v = D.volumes.new('Smoke'); obj('Volume', v); v.filepath = '//none.vdb'; shake(v.display, 'vd'); shake(v.render, 'vr'); v.frame_offset = 4; v.is_sequence = True
pc = D.hair_curves.new('Strand'); obj('Strands', pc); pc.add_curves([3, 2]); [setattr(q, 'position', (i, i * i, 0)) for i, q in enumerate(pc.points)]
bpy.ops.object.select_all(action='DESELECT'); cloud = act(obj('Cloud')); bpy.ops.object.convert(target='POINTCLOUD'); cloud.data.name = 'Points'; at = cloud.data.attributes.new('radius', 'FLOAT', 'POINT') if 'radius' not in cloud.data.attributes else cloud.data.attributes['radius']; [setattr(x, 'value', .1 + i) for i, x in enumerate(at.data)]
for t in ('BLEND', 'CLOUDS', 'DISTORTED_NOISE', 'MAGIC', 'MARBLE', 'MUSGRAVE', 'NOISE', 'STUCCI', 'VORONOI', 'WOOD', 'IMAGE'):
    x = D.textures.new('T ' + t, t); shake(x, 'tx' + t)
    if t in ('BLEND', 'WOOD'): x.use_color_ramp = True; x.color_ramp.elements.new(.3).color = (1, 0, .5, .7); x.color_ramp.interpolation = 'B_SPLINE'
im = D.images.new('Pixels', 4, 2); im.pixels = [i / 32 for i in range(32)]; im.pack(); D.textures['T IMAGE'].image = im
# Animation
e = obj('Mover', None)
for f, x in ((1, 0), (20, 3)): e.location.x = x; e.keyframe_insert('location', index=0, frame=f)
an = e.animation_data; A = an.action; A.name = 'Slide'; fc = A.layers[0].strips[0].channelbags[0].fcurves[0]; fc.auto_smoothing = 'NONE'
for t in ('CYCLES', 'GENERATOR', 'NOISE', 'LIMITS', 'STEPPED', 'ENVELOPE', 'FNGENERATOR'):
    q = fc.modifiers.new(t); shake(q, 'fm' + t, {'frame_start', 'frame_end', 'mode_before', 'mode_after', 'cycles_before', 'strength', 'scale', 'phase', 'min_x', 'use_min_x', 'max_y', 'use_max_y', 'frame_step', 'frame_offset', 'amplitude', 'function_type', 'use_influence', 'influence', 'reference_value', 'default_min', 'default_max', 'mute'})
    if t == 'GENERATOR': q.poly_order = 2; q.coefficients = (.5, 1, .25)
    if t == 'ENVELOPE': c = q.control_points.add(4); c.min = -2; c.max = 2; c = q.control_points.add(9); c.min = -1; c.max = 3
tr = an.nla_tracks.new(); tr.name = 'Low'; s1 = tr.strips.new('one', 5, A); s2 = tr.strips.new('two', 60, A); shake(s1, 'nla', {'blend_type', 'extrapolation', 'influence', 'repeat', 'use_reverse', 'blend_in', 'use_animated_influence'}); tr2 = an.nla_tracks.new(); tr2.mute = True; tr2.strips.new('three', 10, A); an.action = None
e2 = obj('Layered', None); e2.keyframe_insert('scale', frame=3); a2 = e2.animation_data; a2.action_blend_type = 'ADD'; a2.action_influence = .4; a2.action_extrapolation = 'NOTHING'; a2.use_nla = False
mat = D.materials.new('Both'); mat.keyframe_insert('diffuse_color', index=1, frame=2); mat.node_tree.keyframe_insert('nodes["Principled BSDF"].inputs[2].default_value', frame=4); mat.node_tree.driver_add('nodes["Principled BSDF"].inputs[1].default_value').driver.expression = '0.5'
sc.keyframe_insert('view_settings.exposure', frame=3); d = sc.driver_add('view_settings.gamma').driver; d.expression = '2'
ng = D.node_groups.new('Group', 'ShaderNodeTree'); n = ng.nodes.new('ShaderNodeValue'); n.outputs[0].default_value = 2; n.outputs[0].keyframe_insert('default_value', frame=2)
# Compositor
co = D.node_groups.new('Comp', 'CompositorNodeTree'); sc.compositing_node_group = co; x = 0
for k, d in json.load(open(os.path.join(SCHEMA, 'compositor_nodes.json'))).items():
    if k.startswith(('CompositorNodeGroup', 'NodeGroup')) and k != 'NodeGroupOutput': continue
    try: n = co.nodes.new(k)
    except Exception as ex: print('no', k, ex); continue
    n.location = (x, 0); x += 40; shake(n, k, set(d['props']) - {'from_color_space', 'to_color_space', 'layer', 'view', 'is_active_output', 'directory', 'file_name'})
    for i in n.inputs:
        if hasattr(i, 'default_value'): shake(i, k + i.identifier, {'default_value'})
no = co.nodes; co.links.new(no['Render Layers'].outputs[0], no['Blur'].inputs[0])
g = D.node_groups.new('Vol', 'GeometryNodeTree'); vm = obj('ToVolume', D.volumes.new('Empty volume')).modifiers.new('x', 'MESH_TO_VOLUME'); shake(vm, 'm2v')
t = D.texts.new('script.py'); t.write('import bpy\nprint("å")\n'); t.use_module = True
tgt['dict'] = {'a': 1, 'b': {'c': [1.5, 2]}}; tgt['ints'] = [1, 2, 3]; tgt['list'] = [{'q': 1}, {'q': 2}]; tgt['limited'] = 5; tgt.id_properties_ui('limited').update(min=0, max=10, soft_max=8, description='How many')
# Surfaces, driver and key details, markers, a second view layer and a second scene
for i, k in enumerate(('nurbs_surface_surface_add', 'nurbs_surface_torus_add')):
    getattr(bpy.ops.surface, 'primitive_' + k)(); o = bpy.context.object; o.name = o.data.name = 'Patch %d' % i; q = o.data.splines[0]; q.order_u = 3; q.order_v = 2 + i; q.resolution_u = 5; q.resolution_v = 7; q.use_endpoint_u = True; q.points[1].tilt = .5; q.points[2].radius = 1.5; q.points[3].select = False; q.points[4].hide = True
d = e.driver_add('scale', 2); d.driver.use_self = True; d.driver.expression = 'self.location.x + 1'; [d.modifiers.remove(m) for m in list(d.modifiers)]; q = d.modifiers.new('LIMITS'); q.use_max_y = True; q.max_y = 3
det = obj('Details', None)
for i, (t, m) in enumerate((('KEYFRAME', 'BEZIER'), ('BREAKDOWN', 'ELASTIC'), ('MOVING_HOLD', 'BACK'), ('EXTREME', 'BEZIER'), ('JITTER', 'BEZIER'), ('GENERATED', 'BEZIER'))): det.location.y = i * i; det.keyframe_insert('location', index=1, frame=i * 5)
B = det.animation_data.action; B.name = 'Kinds'; fk = B.layers[0].strips[0].channelbags[0].fcurves[0]; fk.lock = True; fk.hide = True; fk.color_mode = 'CUSTOM'; fk.color = (.25, .5, .75)
for i, (t, m) in enumerate((('KEYFRAME', 'BEZIER'), ('BREAKDOWN', 'ELASTIC'), ('MOVING_HOLD', 'BACK'), ('EXTREME', 'BEZIER'), ('JITTER', 'BEZIER'), ('GENERATED', 'BEZIER'))): q = fk.keyframe_points[i]; q.type = t; q.interpolation = m; q.back = 1 + i; q.amplitude = i / 2; q.period = 3 + i; q.select_control_point = i % 2 == 0; q.select_right_handle = i == 3
B.use_cyclic = True; B.slots.new('OBJECT', 'Idle'); p = B.pose_markers.new('Pose'); p.frame = 4; em = D.actions.new('Bare'); em.slots.new('OBJECT', 'Nobody'); em.layers.new('L').strips.new(type='KEYFRAME'); em.use_fake_user = True
tr.lock = True; tr.select = False
bc = [ar.collections.new('Outer'), ar.collections.new('Alone')]; bc += [ar.collections.new('In 1', parent=bc[0]), ar.collections.new('In 2', parent=bc[0])]; bc.append(ar.collections.new('Deep', parent=bc[3])); bc[2].assign(ar.bones['Mid']); bc[4].assign(ar.bones['After']); bc[1].is_visible = False; bc[3].is_solo = True
cam = obj('Cam', D.cameras.new('Cam')); sc.camera = cam; m = sc.timeline_markers.new('Cut', frame=12); m.camera = cam; m.select = False; sc.timeline_markers.new('Named', frame=-3)
vl = sc.view_layers[0]; vl.use_pass_z = True; vl.samples = 7; vl.cycles.use_denoising = False; q = vl.aovs.add(); q.name = 'Glow'; q = vl.aovs.add(); q.name = 'Mask'; q.type = 'VALUE'; vl.lightgroups.add(name='Key light')
v2 = sc.view_layers.new('Second'); v2.use_pass_normal = True; v2.use_sky = False; v2.pass_alpha_threshold = .25; v2.cycles.pass_debug_sample_count = True; v2.use = False; v2.lightgroups.add(name='Fill'); v2.layer_collection.children[0].holdout = True
s2 = D.scenes.new('Other'); s2.frame_set(33); s2.render.resolution_x = 333; s2.cycles.samples = 17; oc = D.collections.new('Only there'); s2.collection.children.link(oc); oo = D.objects.new('Lonely', None); oc.objects.link(oo); s2.collection.objects.link(cam); s2.camera = cam; s2.world = D.worlds.new('Night'); s2.timeline_markers.new('Beat', frame=5); s2.view_layers[0].name = 'Main'; s2.view_layers[0].use_pass_mist = True; s2.keyframe_insert('view_settings.exposure', frame=9)
sc.frame_set(1)
for i in (*D.materials, *D.node_groups, *D.textures, *D.volumes, *D.actions): i.use_fake_user = True
tmp = OUT + '.blend'; bpy.context.preferences.filepaths.save_version = 0; bpy.ops.wm.save_as_mainfile(filepath=os.path.abspath(tmp), compress=True, relative_remap=False, copy=True); os.replace(tmp, OUT); print('SAVED', os.path.getsize(OUT))

# File browsers in the window layout and the ends of overwritten paths remember folders of this computer: blank them.
import io, zstandard
d = zstandard.ZstdDecompressor().stream_reader(io.BytesIO(open(OUT, 'rb').read())).read()
d = re.sub(rb'[A-Z]:\\[^\0]*|\\[^\0]*\\AppData\\[^\0]*', lambda m: bytes(len(m.group(0))), d); open(OUT, 'wb').write(zstandard.compress(d, 19))
