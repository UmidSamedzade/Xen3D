"""Dumps Blender's public API defaults (node sockets, modifier/constraint/settings props, operator params) to schema/*.json.
Run: blender -b --factory-startup --python tools/dump_schema.py -- schema"""
import bpy, json, sys, os
out = sys.argv[sys.argv.index('--') + 1]
def val(v):
    if isinstance(v, float) and v in (float('inf'), float('-inf')): return 3.4028235e38 if v > 0 else -3.4028235e38
    if isinstance(v, float) and v != v: return 0.0
    if isinstance(v, str) and (':\\' in v or v.startswith('/tmp')): return ''   # this machine's temp folder
    if v is None or isinstance(v, (bool, int, float, str)): return v
    if isinstance(v, (set, frozenset)): return sorted(v)
    try: return [val(x) for x in v]
    except TypeError: return None
def props(o, base=None):
    skip = {q.identifier for q in base.bl_rna.properties} if base else set()
    r = {}
    for p in o.bl_rna.properties:
        if p.identifier in skip or p.identifier == 'rna_type': continue
        d = {'type': p.type}
        if p.is_readonly: d['readonly'] = True
        if p.type in ('POINTER', 'COLLECTION'): d['target'] = p.fixed_type.identifier if p.fixed_type else None
        else:
            try: d['default'] = val(getattr(o, p.identifier))
            except Exception: d['default'] = val(getattr(p, 'default', None))
            if p.type == 'ENUM': d['items'] = [i.identifier for i in p.enum_items]
        r[p.identifier] = d
    return r
def sock(s):
    d = {'name': s.name, 'id': s.identifier, 'type': s.type, 'enabled': s.enabled, 'hide_value': s.hide_value}
    if hasattr(s, 'default_value'): d['default'] = val(s.default_value) if s.type not in ('OBJECT', 'IMAGE', 'MATERIAL', 'COLLECTION') else None
    return d
def nodes(tree, prefixes):
    r = {}
    for n in sorted(dir(bpy.types)):
        if not n.startswith(prefixes): continue
        try: x = tree.nodes.new(n)
        except Exception: continue
        r[n] = {'label': x.bl_label, 'type': x.type, 'inputs': [sock(s) for s in x.inputs], 'outputs': [sock(s) for s in x.outputs], 'props': props(x, bpy.types.Node)}
        tree.nodes.remove(x)
    return r
def save(n, d): json.dump(d, open(os.path.join(out, n + '.json'), 'w'), indent=0, sort_keys=True, allow_nan=False); print('DUMP', n, len(d))
m = bpy.data.materials.new('m'); m.use_nodes = True
save('shader_nodes', nodes(m.node_tree, ('ShaderNode', 'NodeReroute', 'NodeGroupInput', 'NodeGroupOutput', 'NodeFrame')))
save('geometry_nodes', nodes(bpy.data.node_groups.new('g', 'GeometryNodeTree'), ('GeometryNode', 'FunctionNode', 'ShaderNodeMath', 'ShaderNodeVectorMath', 'ShaderNodeMix', 'ShaderNodeMapRange')))
me = bpy.data.meshes.new('m'); o = bpy.data.objects.new('o', me); bpy.context.scene.collection.objects.link(o)
r = {}
for i in bpy.types.Modifier.bl_rna.properties['type'].enum_items:
    try: x = o.modifiers.new('x', i.identifier)
    except Exception: x = None
    if x: r[i.identifier] = props(x); o.modifiers.remove(x)
save('modifiers', r)
r = {}
for i in bpy.types.Constraint.bl_rna.properties['type'].enum_items:
    try: x = o.constraints.new(i.identifier); r[i.identifier] = props(x); o.constraints.remove(x)
    except Exception as e: print(i.identifier, e)
save('constraints', r)
sc = bpy.context.scene; d = {}
arm = bpy.data.armatures.new('a'); ao = bpy.data.objects.new('ao', arm); sc.collection.objects.link(ao); bpy.context.view_layer.objects.active = ao
bpy.ops.object.mode_set(mode='EDIT'); eb = arm.edit_bones.new('b'); eb.tail = (0, 0, 1); d['EditBone'] = props(eb); bpy.ops.object.mode_set(mode='OBJECT')
d['Bone'] = props(arm.bones[0]); d['PoseBone'] = props(ao.pose.bones[0])
for k, v in {'Scene': sc, 'RenderSettings': sc.render, 'BakeSettings': sc.render.bake, 'ImageFormatSettings': sc.render.image_settings, 'CyclesRenderSettings': sc.cycles, 'EEVEE': sc.eevee, 'ColorManagedViewSettings': sc.view_settings, 'ColorManagedDisplaySettings': sc.display_settings,
    'SceneDisplay': sc.display, 'View3DShading': sc.display.shading, 'Object': o, 'Mesh': me, 'Material': m, 'Armature': arm, 'UnitSettings': sc.unit_settings,
    'Camera': bpy.data.cameras.new('c'), 'DOF': bpy.data.cameras[0].dof, 'World': bpy.data.worlds.new('w'), 'Curve': bpy.data.curves.new('c', 'CURVE'), 'TextCurve': bpy.data.curves.new('t', 'FONT'),
    'Image': bpy.data.images.new('i', 4, 4), 'ViewLayer': bpy.context.view_layer, **{'Light_' + t: bpy.data.lights.new(t, t) for t in ('POINT', 'SUN', 'SPOT', 'AREA')}}.items(): d[k] = props(v)
save('types', d)
r = {}
for mod in ('object', 'mesh', 'uv', 'wm', 'import_scene', 'export_scene', 'render', 'pose', 'armature', 'transform', 'curve', 'image', 'anim', 'geometry', 'file', 'outliner'):
    for n in dir(getattr(bpy.ops, mod)):
        try: t = getattr(getattr(bpy.ops, mod), n).get_rna_type()
        except Exception: continue
        q = {}
        for p in t.properties:
            if p.identifier == 'rna_type': continue
            q[p.identifier] = {'type': p.type, 'default': (val(p.default_array) if getattr(p, 'is_array', False) else val(getattr(p, 'default', None))) if p.type not in ('POINTER', 'COLLECTION') else None}
            if p.type == 'ENUM': q[p.identifier]['items'] = [i.identifier for i in p.enum_items]
        r[mod + '.' + n] = q
save('operators', r)
import bmesh
save('bmesh_ops', sorted(n for n in dir(bmesh.ops) if not n.startswith('_')))
