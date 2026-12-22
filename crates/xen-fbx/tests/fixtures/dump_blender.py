# Dumps the facts Blender's import_scene.fbx produces, for comparison with Xen3D (tests/fixtures/compare.py).
# blender -b --factory-startup --python dump_blender.py -- list.json outdir
# list.json: [{"name":..., "path":..., "options":{...}}]. Full dumps hold model data: keep outdir outside the repository.
import bpy, sys, json, time, os

argv = sys.argv[sys.argv.index('--') + 1:]
jobs, outdir = json.load(open(argv[0], encoding='utf-8')), argv[1]

def m(x): return [c for r in x for c in r]
def v(x): return [float(c) for c in x]

def plain(val):
    if isinstance(val, (bool, int, float, str)): return val
    try: return [float(x) for x in val]
    except Exception: return str(val)

def custom(idb):
    return {k: plain(idb[k]) for k in idb.keys() if k not in ('cycles', 'cycles_visibility')}

def mesh(me, ob):
    d = {'name': me.name, 'verts': [c for p in me.vertices for c in p.co],
         'edges': [i for e in me.edges for i in e.vertices],
         'faces': [list(p.vertices) for p in me.polygons],
         'normals': [c for n in me.corner_normals for c in n.vector],
         'sharp_face': [int(not p.use_smooth) for p in me.polygons],
         'sharp_edge': [int(e.use_edge_sharp) for e in me.edges],
         'custom_normals': me.has_custom_normals,
         'material_index': [p.material_index for p in me.polygons],
         'materials': [s.name if s else None for s in me.materials],
         'uvs': [[u.name, [c for l in u.uv for c in l.vector]] for u in me.uv_layers],
         'active_uv': me.uv_layers.active.name if me.uv_layers.active else None,
         'colors': [[a.name, a.domain, a.data_type, [c for x in a.data for c in x.color]] for a in me.color_attributes],
         'groups': [g.name for g in ob.vertex_groups],
         'weights': [[[g.group, g.weight] for g in p.groups] for p in me.vertices],
         'keys': None, 'custom': custom(me)}
    if me.shape_keys:
        d['keys'] = [{'name': k.name, 'value': k.value, 'min': k.slider_min, 'max': k.slider_max, 'group': k.vertex_group, 'co': [c for p in k.data for c in p.co]} for k in me.shape_keys.key_blocks]
    return d

def material(mt):
    d = {'name': mt.name, 'custom': custom(mt), 'nodes': [], 'links': []}
    t = mt.node_tree
    if t:
        for n in t.nodes:
            nd = {'name': n.name, 'type': n.bl_idname, 'inputs': {}}
            for s in n.inputs:
                if hasattr(s, 'default_value') and not s.is_linked and s.enabled: nd['inputs'][s.identifier] = plain(s.default_value)
            if n.bl_idname == 'ShaderNodeTexImage' and n.image:
                nd['image'] = [n.image.name, os.path.basename(n.image.filepath.replace('\\', '/')), n.image.colorspace_settings.name, list(n.image.size) != [0, 0]]
                nd['extension'] = n.extension
            if n.bl_idname == 'ShaderNodeMapping':
                nd['vector_type'] = n.vector_type
            d['nodes'].append(nd)
        for l in t.links: d['links'].append([l.from_node.name, l.from_socket.identifier, l.to_node.name, l.to_socket.identifier])
    d['diffuse'] = v(mt.diffuse_color); d['metallic'] = mt.metallic; d['roughness'] = mt.roughness
    return d

def curves(a):
    out = []
    for layer in a.layers:
        for strip in layer.strips:
            for bag in strip.channelbags:
                slot = next((s.identifier for s in a.slots if s.handle == bag.slot_handle), '')
                for c in bag.fcurves:
                    out.append({'slot': slot, 'path': c.data_path, 'index': c.array_index, 'group': c.group.name if c.group else '',
                                'interp': sorted({k.interpolation for k in c.keyframe_points}),
                                'keys': [x for k in c.keyframe_points for x in k.co]})
    return out

def anim(idb):
    ad = idb.animation_data
    if not ad or not ad.action: return None
    return [ad.action.name, ad.action_slot.identifier if ad.action_slot else '']

def dump():
    out = {'objects': [], 'meshes': [], 'armatures': [], 'materials': [], 'actions': [], 'lights': [], 'cameras': []}
    for o in sorted(bpy.data.objects, key=lambda o: o.name):
        d = {'name': o.name, 'type': o.type, 'data': o.data.name if o.data else None, 'parent': o.parent.name if o.parent else None,
             'parent_type': o.parent_type, 'parent_bone': o.parent_bone, 'world': m(o.matrix_world), 'basis': m(o.matrix_basis),
             'parent_inverse': m(o.matrix_parent_inverse), 'location': v(o.location), 'scale': v(o.scale), 'rotation_mode': o.rotation_mode,
             'euler': v(o.rotation_euler), 'modifiers': [[md.type, md.name, md.object.name if getattr(md, 'object', None) else None] + ([md.levels, md.render_levels] if md.type == 'SUBSURF' else []) for md in o.modifiers],
             'anim': anim(o), 'custom': custom(o), 'pose': []}
        if o.type == 'ARMATURE':
            d['pose'] = [{'name': p.name, 'basis': m(p.matrix_basis), 'mode': p.rotation_mode, 'custom': custom(p)} for p in o.pose.bones]
        out['objects'].append(d)
        if o.type == 'MESH': out['meshes'].append(mesh(o.data, o))
    for a in sorted(bpy.data.armatures, key=lambda a: a.name):
        out['armatures'].append({'name': a.name, 'bones': [{'name': b.name, 'parent': b.parent.name if b.parent else None, 'connect': b.use_connect,
            'head': v(b.head_local), 'tail': v(b.tail_local), 'matrix': m(b.matrix_local), 'inherit_scale': b.inherit_scale, 'custom': custom(b)} for b in a.bones]})
    out['materials'] = [material(x) for x in sorted(bpy.data.materials, key=lambda x: x.name)]
    for a in sorted(bpy.data.actions, key=lambda a: a.name):
        out['actions'].append({'name': a.name, 'curves': curves(a), 'range': list(a.frame_range)})
    for o in sorted(bpy.data.objects, key=lambda o: o.name):
        if o.type == 'LIGHT':
            l = o.data
            out['lights'].append({'name': l.name, 'type': l.type, 'color': v(l.color), 'energy': l.energy, 'spot_size': getattr(l, 'spot_size', 0.0), 'spot_blend': getattr(l, 'spot_blend', 0.0), 'use_shadow': l.use_shadow})
        if o.type == 'CAMERA':
            c = o.data
            out['cameras'].append({'name': c.name, 'type': c.type, 'lens': c.lens, 'sensor_width': c.sensor_width, 'sensor_height': c.sensor_height, 'clip_start': c.clip_start, 'clip_end': c.clip_end, 'ortho_scale': c.ortho_scale, 'shift_x': c.shift_x, 'shift_y': c.shift_y, 'sensor_fit': c.sensor_fit})
    s = bpy.context.scene
    out['scene'] = {'fps': s.render.fps, 'fps_base': s.render.fps_base, 'frame_start': s.frame_start, 'frame_end': s.frame_end, 'frame': s.frame_current}
    return out

for j in jobs:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    t = time.perf_counter()
    try:
        bpy.ops.import_scene.fbx(filepath=j['path'], **j.get('options', {}))
    except Exception as e:
        json.dump({'error': str(e)}, open(os.path.join(outdir, j['name'] + '.blender.json'), 'w'))
        print('FAIL', j['name'], e); continue
    dt = time.perf_counter() - t
    d = dump(); d['seconds'] = dt
    json.dump(d, open(os.path.join(outdir, j['name'] + '.blender.json'), 'w'))
    print('OK %s %.3f s objects %d' % (j['name'], dt, len(d['objects'])))
