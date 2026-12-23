"""Writes what Blender sees in a .blend file as flat facts: OUT.json {key: value} and OUT.bin (arrays, indexed under "arrays" in the JSON).
examples/blendfacts.rs writes the same from xen-blend; tools/compare.py compares the two.
Run: blender -b --factory-startup --python tools/facts.py -- schema-folder file.blend OUT [more file/OUT pairs]"""
import bpy, json, os, sys, time, numpy as np
A = sys.argv[sys.argv.index('--') + 1:]; SCHEMA = {n: json.load(open(os.path.join(A[0], n + '.json'))) for n in ('types', 'modifiers', 'constraints', 'shader_nodes', 'geometry_nodes', 'compositor_nodes')}
F, ARR, BIN = {}, {}, None
def val(v):
    if v is None or isinstance(v, (bool, int, str)): return v
    if isinstance(v, float): return v if v == v and abs(v) != float('inf') else (0.0 if v != v else (3.4028235e38 if v > 0 else -3.4028235e38))
    if isinstance(v, (set, frozenset)): return sorted(v)
    if isinstance(v, bpy.types.VectorFont): return v.filepath
    if isinstance(v, bpy.types.PoseBone): return v.name
    if isinstance(v, bpy.types.ID): return v.name
    if isinstance(v, bpy.types.bpy_struct): return getattr(v, 'identifier', None) or getattr(v, 'name', None)
    try: r = [val(x) for x in v]
    except TypeError: return None
    return [y for x in r for y in x] if r and isinstance(r[0], list) else r
def put(k, v): F[k] = val(v)
def arr(k, coll, attr, n, dt):
    a = np.zeros(n, dt)
    if n: coll.foreach_get(attr, a)
    raw(k, a)
def raw(k, a):
    b = a.tobytes(); ARR[k] = [BIN.tell(), len(b), a.dtype.str[1:]]; BIN.write(b)
def props(key, o, table, name, skip=()):
    for k, d in SCHEMA[table].get(name, {}).get('props', SCHEMA[table].get(name, {})).items() if table.endswith('nodes') else SCHEMA[table].get(name, {}).items():
        if d['type'] == 'COLLECTION' or k in skip or k == 'name' or d.get('readonly') or k == 'rna_type': continue
        try:
            if d['type'] != 'ENUM' or getattr(o, k) != '': put(f'{key}.{k}', getattr(o, k))  # An empty choice is one Blender itself cannot name.
        except Exception as e: put(f'{key}.{k}', '!' + type(e).__name__)
def custom(key, o):
    def group(p, g):
        for k in g.keys():
            v = g[k]
            if isinstance(v, list): v = json.dumps([x.to_dict() for x in v], sort_keys=True)
            if hasattr(v, 'keys') and not isinstance(v, bpy.types.bpy_struct): group(p + k + '.', v)
            else: put(f'{key}.custom.{p}{k}', list(v) if hasattr(v, 'to_list') else v)
    try: group('', o)
    except TypeError: pass
def anim(key, o):
    a = getattr(o, 'animation_data', None); put(key + '.action', a.action if a else None); put(key + '.slot', a.action_slot.identifier if a and a.action and a.action_slot else '')
    if a: nla(key, a)
    for i, c in enumerate(a.drivers if a else []):
        d = c.driver; k = f'{key}.driver{i}'
        for n, v in (('path', c.data_path), ('index', c.array_index), ('type', d.type), ('expression', d.expression), ('mute', c.mute)): put(f'{k}.{n}', v)
        g = [m for m in c.modifiers if m.type == 'GENERATOR' and not m.mute]; put(k + '.polynomial', list(g[0].coefficients) if g else []); put(k + '.extrapolation', c.extrapolation); keys(k, c)
        for j, v in enumerate(d.variables):
            put(f'{k}.var{j}', [v.name, v.type])
            for t, x in enumerate(v.targets):
                put(f'{k}.var{j}.{t}', [x.id.user.name if isinstance(x.id, bpy.types.Key) else x.id.name if x.id and not isinstance(x.id, bpy.types.Scene) else None, ('shape_keys.' if isinstance(x.id, bpy.types.Key) and x.data_path else '') + x.data_path, x.bone_target, x.transform_type, x.transform_space, x.rotation_mode])
def fmods(k, c):
    put(k + '.mods', [x for m in c.modifiers for x in (m.type, m.mute)])
    for i, m in enumerate(c.modifiers): props(f'{k}.mod{i}', m, 'types', 'FModifier_' + m.type, ('active', 'is_valid', 'show_expanded', 'type', 'control_points', 'name', 'blend_in', 'blend_out')); put(f'{k}.mod{i}.points', [x for p in m.control_points for x in (p.frame, p.min, p.max)]) if m.type == 'ENVELOPE' else None
def nla(key, a):
    put(key + '.nla', [x for t in a.nla_tracks for x in (t.name, t.mute, t.is_solo, len(t.strips))]); put(key + '.blend', [a.action_blend_type, a.action_extrapolation, a.action_influence, a.use_nla])
    for i, t in enumerate(a.nla_tracks):
        for j, s in enumerate(t.strips):
            k = f'{key}.nla{i}.{j}'; put(k, [s.name, s.type, s.action.name if s.action else None, s.action_slot.identifier if s.action_slot else '', s.frame_start, s.frame_end, s.action_frame_start, s.action_frame_end, s.mute])
            props(k, s, 'types', 'NlaStrip', ('active', 'action', 'action_slot', 'action_slot_handle', 'last_slot_identifier', 'frame_start', 'frame_end', 'frame_start_raw', 'frame_end_raw', 'frame_start_ui', 'frame_end_ui', 'action_frame_start', 'action_frame_end', 'select', 'mute', 'strip_time'))
def inner(k, o, t, skip=()): props(k, o, 'types', t, ('is_active', 'name', 'texture', 'tension_stiffness_max', 'rotation_estimate', 'scale_estimate', 'location_mass_center', *skip))
def nested(k, o):
    for n, t in (('rigid_body', 'RigidBodyObject'), ('rigid_body_constraint', 'RigidBodyConstraint'), ('soft_body', 'SoftBodySettings'), ('field', 'FieldSettings'), ('collision', 'CollisionSettings')):
        x = getattr(o, n)
        if x is None or n == 'field' and x.type == 'NONE': continue
        inner(f'{k}.nested.{n}', x, t, ('source_object', 'texture', 'use_max_distance') if n == 'field' else ()); w = getattr(x, 'effector_weights', None)
        if w: inner(f'{k}.nested.{n}.effector_weights', w, 'EffectorWeights')
    l = o.light_linking; put(k + '.light_linking', [x.name if x else None for x in (l.receiver_collection, l.blocker_collection)])
    put(k + '.particles', [x for p in o.particle_systems for x in (p.name, p.settings.name)])
    for i, p in enumerate(o.particle_systems): inner(f'{k}.ps{i}', p, 'ParticleSystem', ('settings', 'active_particle_target_index', 'child_seed', 'is_edited', 'is_editable', 'is_global_hair', 'has_multiple_caches'))
    for i, m in enumerate(o.modifiers):
        for n, t in (('settings', 'ClothSettings'), ('collision_settings', 'ClothCollisionSettings'), ('domain_settings', 'FluidDomainSettings'), ('flow_settings', 'FluidFlowSettings'), ('effector_settings', 'FluidEffectorSettings'), ('brush_settings', 'DynamicPaintBrushSettings')):
            x = getattr(m, n, None)
            if x is None or m.type == 'COLLISION' or m.type == 'SOFT_BODY': continue
            inner(f'{k}.modifier{i}.nested.{n}', x, t, ('color_grid', 'density_grid', 'flame_grid', 'heat_grid', 'temperature_grid', 'velocity_grid', 'cache_directory', 'use_flip_particles', 'guide_parent', 'cache_mesh_format', 'cache_particle_format', 'openvdb_data_depth', 'color_ramp_field', 'cache_frame_pause_data', 'cache_frame_pause_noise', 'cache_frame_pause_mesh', 'cache_frame_pause_particles', 'cache_frame_pause_guide', 'color_ramp', 'use_color_ramp', 'paint_ramp', 'velocity_ramp')); w = getattr(x, 'effector_weights', None)
            if w: inner(f'{k}.modifier{i}.nested.{n}.effector_weights', w, 'EffectorWeights')
        c = getattr(m, 'canvas_settings', None)
        for j, x in enumerate(c.canvas_surfaces if c else []): inner(f'{k}.modifier{i}.nested.canvas_settings.canvas_surfaces.{j}', x, 'DynamicPaintSurface', ('is_cache_user', 'show_preview', 'surface_type'))
def keys(k, c):
    n = len(c.keyframe_points); a = np.zeros((n, 6), 'f4')
    for i, f in enumerate(('co', 'handle_left', 'handle_right')):
        t = np.zeros(n * 2, 'f4')
        if n: c.keyframe_points.foreach_get(f, t)
        a[:, i * 2:i * 2 + 2] = t.reshape(-1, 2)
    raw(k + '.keys', a); put(k + '.kinds', [x for p in c.keyframe_points for x in (p.interpolation, p.easing, p.handle_left_type, p.handle_right_type)])
def cons(key, cs):
    put(key + '.constraints', [x for c in cs for x in (c.name, c.type)])
    for i, c in enumerate(cs):
        props(f'{key}.constraint{i}', c, 'constraints', c.type, ('error_location', 'error_rotation', 'is_valid', 'active', 'show_expanded', 'action_slot_handle', 'action_slot', 'joint_bindings'))
        if c.type == 'ARMATURE': put(f'{key}.constraint{i}.targets', [x for t in c.targets for x in (t.target.name if t.target else None, t.subtarget, t.weight)])
def ramp(key, r): put(key, [r.interpolation, r.color_mode, r.hue_interpolation] + [x for e in r.elements for x in (e.position, *e.color)])
def mapping(key, m): put(key, [m.use_clip, m.extend, m.clip_min_x, m.clip_min_y, m.clip_max_x, m.clip_max_y] + [x for c in m.curves for p in c.points for x in (p.location[0], p.location[1], p.handle_type)])
VALUE = ('VALUE', 'INT', 'BOOLEAN', 'VECTOR', 'RGBA', 'STRING', 'ROTATION', 'OBJECT', 'IMAGE', 'COLLECTION', 'MATERIAL', 'MENU', 'INT_VECTOR')
def tree(key, t, geometry=False, compositor=False):
    put(key + '.nodes', [n.name for n in t.nodes] if t else []); put(key + '.active', t.nodes.active.name if t and t.nodes.active else None); links = []
    for n in t.nodes if t else []:
        k = f'{key}[{n.name}]'; put(k, [n.bl_idname, n.label, n.mute]); put(k + '.location', list(n.location_absolute)) if n.parent is None else None
        table = next((x for x in (('compositor_nodes', 'shader_nodes', 'geometry_nodes') if compositor else ('geometry_nodes', 'shader_nodes') if geometry else ('shader_nodes', 'geometry_nodes')) if n.bl_idname in SCHEMA[x]), None)
        if table: props(k, n, table, n.bl_idname, ('active_item', 'active_index', 'node_tree', 'socket_idname', 'sun_direction', 'bytecode', 'bytecode_hash', 'script', 'text', 'matte_id', 'add', 'remove', 'layer', 'view', 'layer_name', 'file_name', 'directory', 'input_whitepoint', 'output_whitepoint', 'has_layers', 'has_views'))
        put(k + '.group', getattr(n, 'node_tree', None))
        if hasattr(n, 'color_ramp'): ramp(k + '.ramp', n.color_ramp)
        if hasattr(n, 'mapping') and isinstance(n.mapping, bpy.types.CurveMapping): mapping(k + '.curves', n.mapping)
        for side, ss in (('in', n.inputs), ('out', n.outputs)):
            put(f'{k}.{side}', [x for s in ss for x in (s.identifier, s.name, s.type, s.hide_value)])
            for i, s in enumerate(ss):
                if s.type in VALUE and hasattr(s, 'default_value') and not (side == 'out' and s.type == 'MENU'): put(f'{k}.{side}{i}', s.default_value)
    if t:
        ix = {s.as_pointer(): i for n in t.nodes for ss in (n.inputs, n.outputs) for i, s in enumerate(ss)}
        links = sorted(f'{l.from_node.name}|{ix[l.from_socket.as_pointer()]}|{l.to_node.name}|{ix[l.to_socket.as_pointer()]}' for l in t.links if not l.is_muted)
    put(key + '.links', links)
def mesh(m):
    k = f'mesh/{m.name}'; nv, ne, nf, nc = len(m.vertices), len(m.edges), len(m.polygons), len(m.loops); put(k, [nv, ne, nf, nc]); put(k + '.materials', [x.name if x else None for x in m.materials])
    arr(k + '.position', m.vertices, 'co', nv * 3, 'f4'); arr(k + '.edges', m.edges, 'vertices', ne * 2, 'i4'); arr(k + '.corner_vert', m.loops, 'vertex_index', nc, 'i4'); arr(k + '.corner_edge', m.loops, 'edge_index', nc, 'i4'); arr(k + '.offsets', m.polygons, 'loop_start', nf, 'i4')
    arr(k + '.corner_normals', m.corner_normals, 'vector', nc * 3, 'f4'); put(k + '.has_custom', m.has_custom_normals); uv = m.uv_layers; put(k + '.uv', [u.name for u in uv]); put(k + '.uv_active', [uv.active_index if len(uv) else 0, next((i for i, u in enumerate(uv) if u.active_render), 0)])
    T = {'FLOAT': ('value', 1, 'f4'), 'INT': ('value', 1, 'i4'), 'INT8': ('value', 1, 'i4'), 'BOOLEAN': ('value', 1, 'u1'), 'FLOAT_VECTOR': ('vector', 3, 'f4'), 'FLOAT2': ('vector', 2, 'f4'), 'FLOAT_COLOR': ('color', 4, 'f4'), 'QUATERNION': ('value', 4, 'f4'), 'BYTE_COLOR': ('color_srgb', 4, 'f4')}
    names = []
    for a in m.attributes:
        if a.name in ('position', '.edge_verts', '.corner_vert', '.corner_edge', 'custom_normal'): continue
        names.append(f'{a.name}|{a.domain}')
        if a.data_type in T: f, w, d = T[a.data_type]; b = np.zeros(len(a.data) * w, 'bool' if d == 'u1' else d); a.data.foreach_get(f, b) if len(a.data) else None; raw(f'{k}.attr.{a.name}', b.astype(d))
        elif a.data_type == 'STRING': put(f'{k}.attr.{a.name}', [x.value.decode('utf8', 'replace') if isinstance(x.value, bytes) else x.value for x in a.data])
    put(k + '.attributes', sorted(names)); put(k + '.active_color', m.color_attributes.active_color_name if m.color_attributes.active_color_name in m.attributes else None)
    w = [(v.index, g.group, g.weight) for v in m.vertices for g in v.groups]; raw(k + '.weight_index', np.array([(a, b) for a, b, _ in w], 'i4').reshape(-1)); raw(k + '.weight', np.array([c for *_, c in w], 'f4'))
    sk = m.shape_keys; put(k + '.keys', [x for b in sk.key_blocks for x in (b.name, b.value, b.slider_min, b.slider_max, b.mute, b.vertex_group, sk.key_blocks.find(b.relative_key.name))] if sk else None)
    if sk:
        put(k + '.keys.relative', [sk.use_relative, sk.eval_time]); anim(k + '.keys', sk)
        for i, b in enumerate(sk.key_blocks): arr(f'{k}.key{i}', b.points, 'co', nv * 3, 'f4')
    custom(k, m)
def dump(path, out):
    global BIN
    F.clear(); ARR.clear(); BIN = open(out + '.bin', 'wb'); t = time.perf_counter(); bpy.ops.wm.open_mainfile(filepath=path, load_ui=False); F['load_seconds'] = time.perf_counter() - t; D = bpy.data; sc = bpy.context.scene
    ID_SKIP = ('asset_data', 'tag', 'is_runtime_data', 'use_fake_user', 'use_extra_user', 'name', 'name_full', 'preview')
    groups = {}
    for o in D.objects:
        k = f'object/{o.name}'; put(k, [o.type, o.data.name if o.data else None, o.parent.name if o.parent else None, o.parent_type if o.parent else None, o.parent_bone if o.parent and o.parent_type == 'BONE' else ''])
        for n, v in (('inverse', [x for r in o.matrix_parent_inverse for x in r]), ('trs', [*o.location, *o.rotation_euler, *o.rotation_quaternion, *o.rotation_axis_angle, *o.scale]), ('rotmode', o.rotation_mode), ('delta', [*o.delta_location, *o.delta_rotation_euler, *o.delta_rotation_quaternion, *o.delta_scale])): put(f'{k}.{n}', v)
        props(k, o, 'types', 'Object', ID_SKIP + ('active_material', 'active_material_index', 'active_shape_key_index', 'data', 'parent', 'parent_type', 'parent_bone', 'location', 'rotation_euler', 'rotation_quaternion', 'rotation_axis_angle', 'rotation_mode', 'scale', 'matrix_world', 'matrix_local', 'matrix_basis', 'matrix_parent_inverse',
            'delta_location', 'delta_rotation_euler', 'delta_rotation_quaternion', 'delta_scale', 'dimensions', 'use_mesh_mirror_x', 'use_mesh_mirror_y', 'use_mesh_mirror_z', 'active_selection_set'))
        put(k + '.modifiers', [x for m in o.modifiers for x in (m.name, m.type)])
        for i, m in enumerate(o.modifiers):
            props(f'{k}.modifier{i}', m, 'modifiers', m.type, ('execution_time', 'is_active', 'persistent_uid', 'show_expanded', 'show_in_editmode', 'show_on_cage', 'use_pin_to_last', 'bake_directory', 'filepath', 'particle_system', *(['vertex_group'] if m.type == 'EXPLODE' else []), 'cache_file', 'object_paths'))
            if m.type == 'NODES' and m.node_group:
                for s in m.node_group.interface.items_tree:
                    if s.item_type == 'SOCKET' and s.in_out == 'INPUT' and hasattr(m.properties.inputs, s.identifier) and hasattr(getattr(m.properties.inputs, s.identifier), 'value'): put(f'{k}.modifier{i}.input.{s.identifier}', getattr(m.properties.inputs, s.identifier).value)
            for c in ('falloff_curve', 'map_curve'):
                if isinstance(getattr(m, c, None), bpy.types.CurveMapping): mapping(f'{k}.modifier{i}.{c}', getattr(m, c))
        nested(k, o); cons(k, o.constraints); put(k + '.slots', [x for s in o.material_slots for x in (s.link, s.material.name if s.material else None)]); custom(k, o); anim(k, o)
        if o.type == 'MESH' and o.data: groups[o.data.name] = [g.name for g in o.vertex_groups]
        for b in o.pose.bones if o.pose else []:
            q = f'{k}/bone/{b.name}'; put(q + '.trs', [*b.location, *b.rotation_euler, *b.rotation_quaternion, *b.rotation_axis_angle, *b.scale]); put(q + '.rotmode', b.rotation_mode)
            props(q, b, 'types', 'PoseBone', ('name', 'location', 'rotation_euler', 'rotation_quaternion', 'rotation_axis_angle', 'rotation_mode', 'scale', 'matrix', 'matrix_basis', 'matrix_channel', 'head', 'tail', 'length', 'bone', 'custom_shape_transform')); cons(q, b.constraints); custom(q, b)
    for m in D.meshes: mesh(m); put(f'mesh/{m.name}.groups', groups.get(m.name, []))
    for m in D.materials: k = f'material/{m.name}'; props(k, m, 'types', 'Material', ID_SKIP + ('use_nodes', 'grease_pencil', 'paint_active_slot', 'paint_clone_slot')); tree(k, m.node_tree); custom(k, m); anim(k, m) if not (m.node_tree and m.node_tree.animation_data) else None
    for w in D.worlds: k = f'world/{w.name}'; props(k, w, 'types', 'World', ID_SKIP + ('use_nodes',)); tree(k, w.node_tree); custom(k, w); anim(k, w)
    for l in D.lights: k = f'light/{l.name}'; put(k, l.type); props(k, l, 'types', 'Light_' + l.type, ID_SKIP + ('use_nodes', 'type')); tree(k, l.node_tree); custom(k, l); anim(k, l)
    for c in D.cameras: k = f'camera/{c.name}'; props(k, c, 'types', 'Camera', ID_SKIP + ('angle', 'angle_x', 'angle_y', 'custom_bytecode', 'custom_bytecode_hash')); props(k + '.dof', c.dof, 'types', 'DOF'); custom(k, c); anim(k, c)
    for g in D.node_groups:
        if g.bl_idname not in ('ShaderNodeTree', 'GeometryNodeTree', 'CompositorNodeTree'): continue
        k = f'group/{g.name}'; put(k, g.bl_idname); tree(k, g, g.bl_idname == 'GeometryNodeTree', g.bl_idname == 'CompositorNodeTree'); anim(k, g); it = [s for s in g.interface.items_tree if s.item_type == 'SOCKET']
        for side in ('INPUT', 'OUTPUT'):
            ss = [s for s in it if s.in_out == side]; put(f'{k}.{side}', [x for s in ss for x in (s.identifier, s.name)])
            for i, s in enumerate(ss):
                if hasattr(s, 'default_value'): put(f'{k}.{side}{i}', s.default_value)
        custom(k, g)
    for i in D.images: k = f'image/{i.name}'; put(k, [i.source, i.filepath, i.colorspace_settings.name, i.alpha_mode, i.packed_file.size if i.packed_file else 0]); put(k + '.size', list(i.size)) if i.source == 'GENERATED' or i.packed_file else None; custom(k, i)
    for a in D.armatures:
        k = f'armature/{a.name}'; props(k, a, 'types', 'Armature', ID_SKIP)
        for b in a.bones:
            q = f'{k}/{b.name}'; roll = bpy.types.Bone.AxisRollFromMatrix(b.matrix_local.to_3x3())[1]; put(q, [b.parent.name if b.parent else None, b.use_connect]); put(q + '.rest', [*b.head_local, *b.tail_local, roll]); put(q + '.collections', sorted(c.name for c in b.collections))
            props(q, b, 'types', 'Bone', ('name', 'head', 'tail', 'head_local', 'tail_local', 'matrix', 'matrix_local', 'parent', 'length', 'select', 'select_head', 'select_tail', 'bbone_custom_handle_start', 'bbone_custom_handle_end')); custom(q, b); put(q + '.handles', [h.name if h else None for h in (b.bbone_custom_handle_start, b.bbone_custom_handle_end)])
        custom(k, a); anim(k, a)
    for a in D.actions:
        k = f'action/{a.name}'; put(k + '.range', [a.frame_start, a.frame_end] if a.use_frame_range else None); cs = [(b.slot.identifier, c) for l in a.layers for s in l.strips for b in s.channelbags for c in b.fcurves]; put(k + '.count', len(cs))
        for i, (s, c) in enumerate(cs): put(f'{k}.{i}', [s, c.data_path, c.array_index, c.group.name if c.group else '', c.extrapolation, c.mute, c.auto_smoothing]); keys(f'{k}.{i}', c); fmods(f'{k}.{i}', c)
        custom(k, a)
    for c in D.curves:
        if any(len(s.points) and s.point_count_v > 1 for s in c.splines): continue
        k = f'curve/{c.name}'; font = isinstance(c, bpy.types.TextCurve); props(k, c, 'types', 'TextCurve' if font else 'Curve', ID_SKIP + ('texspace_location', 'texspace_size', 'bevel_object', 'active_textbox', 'shape_keys')); put(k, ['FONT' if font else 'CURVE', c.bevel_object, *[m.name if m else None for m in c.materials]]); custom(k, c); anim(k, c)
        for i, s in enumerate(c.splines):
            put(f'{k}.{i}', [s.type, s.use_cyclic_u, s.order_u, s.use_endpoint_u, s.use_bezier_u, s.resolution_u, s.use_smooth, s.material_index]); b = s.type == 'BEZIER'
            put(f'{k}.{i}.points', [x for p in (s.bezier_points if b else s.points) for x in ((*p.co, *p.handle_left, *p.handle_right, p.handle_left_type, p.handle_right_type, p.radius, p.tilt) if b else (*p.co, p.radius, p.tilt))])
    for c in D.hair_curves:
        k = f'hair/{c.name}'; n = len(c.points); arr(k + '.position', c.points, 'position', n * 3, 'f4'); put(k, [len(c.curves), n, c.surface, c.surface_uv_map, *[m.name if m else None for m in c.materials]]); l = np.zeros(len(c.curves), 'i4'); c.curves.foreach_get('points_length', l); raw(k + '.lengths', l)
        if 'radius' in c.attributes: arr(k + '.radius', c.attributes['radius'].data, 'value', n, 'f4')
    B_SKIP = ID_SKIP + ('active_material_index', 'shape_keys', 'texspace_location', 'texspace_size', 'use_auto_texspace', 'users', 'velocity_grid', 'packed_file', 'active_texture', 'active_texture_index', 'material_slot', 'active_instanceweight', 'active_instanceweight_index', 'node_tree', 'use_nodes', 'force_field_1', 'force_field_2', 'effector_weights', 'boids', 'fluid', 'clump_curve', 'roughness_curve', 'twist_curve', 'image_user')
    def block(k, o, t): props(k, o, 'types', t, B_SKIP); custom(k, o); anim(k, o)
    for l in D.lattices:
        k = f'lattice/{l.name}'; block(k, l, 'Lattice'); arr(k + '.points', l.points, 'co_deform', len(l.points) * 3, 'f4'); arr(k + '.rest', l.points, 'co', len(l.points) * 3, 'f4')
        put(k + '.weights', [x for i, p in enumerate(l.points) for g in p.groups for x in (i, g.group, g.weight)]); s = l.shape_keys
        for i, b in enumerate(s.key_blocks if s else []): put(f'{k}.key{i}', [b.name, b.value]); arr(f'{k}.key{i}.co', b.data, 'co', len(l.points) * 3, 'f4')
    for m in D.metaballs: k = f'metaball/{m.name}'; block(k, m, 'MetaBall'); put(k + '.materials', [x.name for x in m.materials]); put(k + '.elements', [x for e in m.elements for x in (e.type, *e.co, *e.rotation, e.radius, e.size_x, e.size_y, e.size_z, e.stiffness, e.use_negative, e.hide)])
    for v in D.volumes: k = f'volume/{v.name}'; block(k, v, 'Volume'); inner(k + '.render', v.render, 'VolumeRender'); inner(k + '.display', v.display, 'VolumeDisplay')
    for p in D.pointclouds: k = f'points/{p.name}'; block(k, p, 'PointCloud'); arr(k + '.position', p.points, 'co', len(p.points) * 3, 'f4'); arr(k + '.radius', p.points, 'radius', len(p.points), 'f4')
    for t in D.textures:
        k = f'texture/{t.name}'; block(k, t, 'Texture_' + t.type)
        if t.use_color_ramp: ramp(k + '.color_ramp', t.color_ramp)
    for p in D.particles:
        k = f'particles/{p.name}'; block(k, p, 'ParticleSettings'); inner(k + '.effector_weights', p.effector_weights, 'EffectorWeights')
        for n in ('force_field_1', 'force_field_2'):
            if getattr(p, n) and getattr(p, n).type != 'NONE': inner(f'{k}.{n}', getattr(p, n), 'FieldSettings', ('source_object', 'texture'))
    for t in D.texts: put(f'text/{t.name}', [t.as_string(), t.use_module])
    put('scene.compositor', sc.compositing_node_group); anim('scene', sc); w = sc.rigidbody_world
    if w: inner('scene.nested.rigidbody_world', w, 'RigidBodyWorld'); inner('scene.nested.rigidbody_world.effector_weights', w.effector_weights, 'EffectorWeights')
    for c in D.collections: put(f'collection/{c.name}.offset', c.instance_offset)
    lay = sc.view_layers[0]; hid = set()
    def walk(l):
        if l.exclude: hid.add(l.collection.name)
        for x in l.children: walk(x)
    walk(lay.layer_collection)
    for c in list(D.collections) + [sc.collection]:
        k = f'collection/{c.name}'; put(k, [*(o.name for o in c.objects), '|', *(x.name for x in c.children), '|', c.hide_render or c.name in hid, c.hide_viewport or c.name in hid]); custom(k, c)
    put('scene', [sc.name, sc.frame_current + sc.frame_subframe, sc.camera, sc.world]); custom('scene', sc)
    for t, o in (('Scene', sc), ('RenderSettings', sc.render), ('BakeSettings', sc.render.bake), ('ImageFormatSettings', sc.render.image_settings), ('CyclesRenderSettings', sc.cycles), ('EEVEE', sc.eevee), ('ColorManagedViewSettings', sc.view_settings), ('ColorManagedDisplaySettings', sc.display_settings), ('UnitSettings', sc.unit_settings), ('SceneDisplay', sc.display), ('View3DShading', sc.display.shading)):
        props('scene.' + t, o, 'types', t, ID_SKIP + ('camera', 'world', 'frame_current', 'frame_float', 'frame_subframe', 'frame_current_final', 'frame_preview_start', 'frame_preview_end', 'annotation', 'active_clip', 'background_set', 'compositing_node_group', 'use_nodes', 'sync_mode', 'white_balance_whitepoint', 'threads', 'keying_sets', 'node_tree', 'asset_data'))
    # Details kept apart, so that older facts stay as they were.
    fl = lambda v: [y for x in v for y in (fl(x) if isinstance(x, (list, tuple)) else [x])]; bits = lambda *b: sum(1 << i for i, x in enumerate(b) if x)
    for c in D.curves:
        if c.bl_rna.identifier != 'SurfaceCurve': continue
        for i, s in enumerate(c.splines):
            put(f'surface/{c.name}.{i}', [s.type, s.point_count_u, s.point_count_v, s.use_cyclic_u, s.use_cyclic_v, s.order_u, s.order_v, s.use_endpoint_u, s.use_endpoint_v, s.use_bezier_u, s.use_bezier_v, s.resolution_u, s.resolution_v, s.use_smooth, s.material_index])
            put(f'surface/{c.name}.{i}.points', [x for p in s.points for x in (*p.co, p.radius, p.tilt, bits(0, p.select, 0, p.hide))])
    for a in D.actions:
        put(f'more/{a.name}', [a.use_cyclic, sorted(s.identifier for s in a.slots), len(a.layers), *[x for m in a.pose_markers for x in (m.name, m.frame, m.select)]])
        for i, c in enumerate(c for l in a.layers for s in l.strips for b in s.channelbags for c in b.fcurves):
            put(f'more/{a.name}.{i}', [c.select, c.lock, c.hide, c.color_mode, *(c.color if c.color_mode == 'CUSTOM' else ())]); put(f'more/{a.name}.{i}.keys', [x for p in c.keyframe_points for x in (p.type, p.back, p.amplitude, p.period, bits(p.select_left_handle, p.select_control_point, p.select_right_handle))])
    for o in D.objects:
        if o.animation_data:
            put(f'more/object {o.name}.drivers', [x for c in o.animation_data.drivers for x in (c.driver.use_self, *(m.type for m in c.modifiers))]); put(f'more/object {o.name}.tracks', [x for t in o.animation_data.nla_tracks for x in (t.select, t.lock)])
    for a in D.armatures: put(f'more/armature {a.name}', sorted([c.name, c.parent.name if c.parent else '', c.is_visible, c.is_solo] for c in a.collections_all))
    for s in D.scenes:
        k = f'scenes/{s.name}'; put(k, fl([s.frame_current, s.camera, s.world, s.render.resolution_x, s.cycles.samples, sorted(o.name for o in s.collection.all_objects), len(s.animation_data.action.layers[0].strips[0].channelbags[0].fcurves) if s.animation_data and s.animation_data.action else 0])); put(k + '.markers', sorted([m.frame, m.name, m.select, m.camera.name if m.camera else ''] for m in s.timeline_markers))
        for l in s.view_layers:
            q = f'{k}/{l.name}'; put(q, fl([l.use, l.cycles.use_denoising, l.cycles.pass_debug_sample_count, [[a.name, a.type] for a in l.aovs], [g.name for g in l.lightgroups]])); props(q, l, 'types', 'ViewLayer', ('name', 'use', 'material_override', 'world_override', 'active_layer_collection', 'active_aov_index', 'active_lightgroup_index'))
    BIN.close(); json.dump({'facts': F, 'arrays': ARR}, open(out + '.json', 'w', encoding='utf8'), allow_nan=False, separators=(',', ':')); print('FACTS', len(F), len(ARR), '%.3f s to load' % F['load_seconds'], os.path.basename(out), flush=True)
for p, o in zip(A[1::2], A[2::2]): dump(p, o)
