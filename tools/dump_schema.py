"""Dumps Blender's public API defaults (node sockets, modifier/constraint/settings props, operator params) to schema/*.json.
Run: blender -b --factory-startup --python tools/dump_schema.py -- schema"""
import bpy, json, sys, os, re
out = sys.argv[sys.argv.index('--') + 1]
def val(v):
    if isinstance(v, float) and v in (float('inf'), float('-inf')): return 3.4028235e38 if v > 0 else -3.4028235e38
    if isinstance(v, float) and v != v: return 0.0
    if isinstance(v, str) and (':\\' in v or v.startswith('/tmp')): return ''   # this machine's temp folder
    if v is None or isinstance(v, (bool, int, float, str)): return v
    if isinstance(v, (set, frozenset)): return sorted(v)
    try: return [val(x) for x in v]
    except TypeError: return None
def static(p):
    '''A property's enum items without an object to ask, and its fixed list.'''
    return list(dict.fromkeys(i.identifier for q in (p.enum_items, p.enum_items_static) for i in q if i.identifier))
def offered(o, p):
    '''What Blender accepts for this property now: `enum_items` does not look at the object, the error for a wrong value does.'''
    if p.is_readonly: return ()
    try: setattr(o, p.identifier, {'?'} if p.is_enum_flag else '?')
    except TypeError as e:
        m = re.search(r"not found in \((.*)\)$", str(e), re.S)
        return tuple(re.findall(r"'([^']*)'", m[1])) if m else ()
    except Exception: return ()
    return ()
def union(o, skip):
    '''Enum items of all of o's properties over the states of the others, one property changed at a time (and pairs, for the ones that change others).'''
    ps = [p for p in o.bl_rna.properties if p.identifier not in skip and p.identifier != 'rna_type']; es = [p for p in ps if p.type == 'ENUM']; seen = {p.identifier: dict.fromkeys(static(p)) for p in es}
    look = lambda: tuple(offered(o, p) for p in es)
    def note():
        now = look()
        for p, q in zip(es, now):
            for i in q:
                if i: seen[p.identifier].setdefault(i)
        return now
    start = note(); moves = []
    for p in ps:
        if p.is_readonly or p.type not in ('ENUM', 'BOOLEAN') or getattr(p, 'is_array', False) or p.identifier in ('type', 'mode', 'is_editmode', 'use_nodes'): continue
        try: old = getattr(o, p.identifier)
        except Exception: continue
        if isinstance(old, set): continue
        for v in ([True, False] if p.type == 'BOOLEAN' else list(seen[p.identifier])):
            try: setattr(o, p.identifier, v)
            except Exception: continue
            if note() != start: moves.append((p.identifier, v))
        try: setattr(o, p.identifier, old)
        except Exception: pass
    for a, v in moves[:64]:
        for b, w in moves[:64]:
            if a == b: continue
            old = getattr(o, a), getattr(o, b)
            try: setattr(o, a, v); setattr(o, b, w); note()
            except Exception: pass
            for k, x in ((b, old[1]), (a, old[0])):
                try: setattr(o, k, x)
                except Exception: pass
    for p in es:
        if len(seen[p.identifier]) > len(p.enum_items): print('DYNAMIC', o.bl_rna.identifier, p.identifier, [i.identifier for i in p.enum_items], '->', list(seen[p.identifier]))
    return {k: list(v) for k, v in seen.items()}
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
    for k, v in union(o, skip).items():
        if k in r: r[k]['items'] = v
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
save('compositor_nodes', nodes(bpy.data.node_groups.new('c', 'CompositorNodeTree'), ('CompositorNode', 'ShaderNodeMath', 'ShaderNodeVectorMath', 'ShaderNodeMix', 'ShaderNodeMapRange', 'ShaderNodeValToRGB', 'ShaderNodeRGBCurve', 'ShaderNodeCombine', 'ShaderNodeSeparate', 'ShaderNodeClamp', 'ShaderNodeFloatCurve', 'ShaderNodeVectorCurve', 'ShaderNodeGamma', 'ShaderNodeHueSaturation', 'ShaderNodeTex', 'ShaderNodeBlackbody', 'NodeReroute', 'NodeGroupInput', 'NodeGroupOutput', 'NodeFrame')))
me = bpy.data.meshes.new('m'); o = bpy.data.objects.new('o', me); bpy.context.scene.collection.objects.link(o)
r = {}
for i in bpy.types.Modifier.bl_rna.properties['type'].enum_items:
    try: x = o.modifiers.new('x', i.identifier)
    except Exception: x = None
    if x: r[i.identifier] = props(x); o.modifiers.remove(x)
vo = bpy.data.objects.new('vo', bpy.data.volumes.new('vo'))
for i in ('MESH_TO_VOLUME', 'VOLUME_DISPLACE'):   # these go on volume objects
    x = vo.modifiers.new('x', i); r[i] = props(x)
save('modifiers', r)
r = {}
for i in bpy.types.Constraint.bl_rna.properties['type'].enum_items:
    try: x = o.constraints.new(i.identifier); r[i.identifier] = props(x); o.constraints.remove(x)
    except Exception as e: print(i.identifier, e)
save('constraints', r)
sc = bpy.context.scene; d = {}; o = bpy.data.objects.new('p', me)   # a fresh one: fluid domains and such change their object's display
arm = bpy.data.armatures.new('a'); ao = bpy.data.objects.new('ao', arm); sc.collection.objects.link(ao); bpy.context.view_layer.objects.active = ao
bpy.ops.object.mode_set(mode='EDIT'); eb = arm.edit_bones.new('b'); eb.tail = (0, 0, 1); d['EditBone'] = props(eb); bpy.ops.object.mode_set(mode='OBJECT')
d['Bone'] = props(arm.bones[0]); d['PoseBone'] = props(ao.pose.bones[0])
for k, v in {'Scene': sc, 'RenderSettings': sc.render, 'BakeSettings': sc.render.bake, 'ImageFormatSettings': sc.render.image_settings, 'CyclesRenderSettings': sc.cycles, 'EEVEE': sc.eevee, 'ColorManagedViewSettings': sc.view_settings, 'ColorManagedDisplaySettings': sc.display_settings,
    'SceneDisplay': sc.display, 'View3DShading': sc.display.shading, 'Object': o, 'Mesh': me, 'Material': m, 'Armature': arm, 'UnitSettings': sc.unit_settings,
    'Camera': bpy.data.cameras.new('c'), 'DOF': bpy.data.cameras[0].dof, 'World': bpy.data.worlds.new('w'), 'Curve': bpy.data.curves.new('c', 'CURVE'), 'TextCurve': bpy.data.curves.new('t', 'FONT'),
    'Image': bpy.data.images.new('i', 4, 4), 'ViewLayer': bpy.context.view_layer, **{'Light_' + t: bpy.data.lights.new(t, t) for t in ('POINT', 'SUN', 'SPOT', 'AREA')}}.items(): d[k] = props(v)
def type_props(name):
    """A type nothing can be made of here: the defaults of its definition."""
    r = {}
    for p in getattr(bpy.types, name).bl_rna.properties:
        if p.identifier == 'rna_type': continue
        q = {'type': p.type}
        if p.is_readonly: q['readonly'] = True
        if p.type in ('POINTER', 'COLLECTION'): q['target'] = p.fixed_type.identifier if p.fixed_type else None
        else:
            q['default'] = val(p.default_array) if getattr(p, 'is_array', False) else sorted(p.default_flag) if p.type == 'ENUM' and p.is_enum_flag else val(p.default)
            if p.type == 'ENUM': q['items'] = static(p)
        r[p.identifier] = q
    return r
D = bpy.data; mb = D.metaballs.new('m'); d['MetaElement'] = props(mb.elements.new())
for k, v in {'Lattice': D.lattices.new('l'), 'MetaBall': mb, 'Volume': D.volumes.new('v'), 'PointCloud': D.pointclouds.new('p') if hasattr(D.pointclouds, 'new') else None, 'ParticleSettings': D.particles.new('p')}.items(): d[k] = props(v) if v else type_props(k)
for i in bpy.types.Texture.bl_rna.properties['type'].enum_items: d['Texture_' + i.identifier] = props(D.textures.new('t', i.identifier))
cu = o.animation_data_create(); ac = D.actions.new('a'); st = ac.slots.new('OBJECT', 'o'); ch = ac.layers.new('l').strips.new(type='KEYFRAME').channelbag(st, ensure=True); fc = ch.fcurves.new('location', index=0); fc.keyframe_points.insert(1, 0)
for i in bpy.types.FModifier.bl_rna.properties['type'].enum_items:
    try: d['FModifier_' + i.identifier] = props(fc.modifiers.new(i.identifier))
    except Exception as e: print('no f-curve modifier', i.identifier, e)
tr = cu.nla_tracks.new(); d['NlaTrack'] = props(tr); d['NlaStrip'] = props(tr.strips.new('s', 1, ac))
for t in ('RigidBodyObject', 'RigidBodyWorld', 'RigidBodyConstraint', 'CollisionSettings', 'FieldSettings', 'EffectorWeights', 'ClothSettings', 'ClothCollisionSettings', 'SoftBodySettings', 'FluidDomainSettings', 'FluidFlowSettings', 'FluidEffectorSettings', 'PointCache', 'ParticleSystem', 'DynamicPaintCanvasSettings', 'DynamicPaintBrushSettings', 'DynamicPaintSurface', 'ToolSettings', 'Brush', 'VolumeRender', 'VolumeDisplay', 'CyclesLightSettings', 'CyclesObjectSettings', 'CyclesMaterialSettings', 'CyclesWorldSettings', 'CyclesVisibilitySettings', 'CyclesCameraSettings', 'CyclesCurveRenderSettings'):
    if hasattr(bpy.types, t): d[t] = type_props(t)
    else: print('no type', t)
save('types', d)
r = {}
for mod in sorted(m for m in dir(bpy.ops) if m[0] != '_'):
    for n in dir(getattr(bpy.ops, mod)):
        try: t = getattr(getattr(bpy.ops, mod), n).get_rna_type()
        except Exception: continue
        q = {}
        for p in t.properties:
            if p.identifier == 'rna_type': continue
            q[p.identifier] = {'type': p.type, 'default': (val(p.default_array) if getattr(p, 'is_array', False) else val(getattr(p, 'default', None))) if p.type not in ('POINTER', 'COLLECTION') else None}
            if p.type == 'ENUM': q[p.identifier]['items'] = static(p)
        r[mod + '.' + n] = q
save('operators', r)
import bmesh
save('bmesh_ops', sorted(n for n in dir(bmesh.ops) if not n.startswith('_')))
