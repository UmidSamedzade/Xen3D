"""Zones, closures, bundles and lists: hand-made trees run in both programs. `zones.py out.json [filter]`, then check.py compares."""
import bpy, json, os, sys, traceback
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import *

CASES = {}
def case(f): CASES[f.__name__] = f; return f
def zone(t, kind):
    a, b = {'repeat': ('GeometryNodeRepeatInput', 'GeometryNodeRepeatOutput'), 'each': ('GeometryNodeForeachGeometryElementInput', 'GeometryNodeForeachGeometryElementOutput'), 'sim': ('GeometryNodeSimulationInput', 'GeometryNodeSimulationOutput'), 'closure': ('NodeClosureInput', 'NodeClosureOutput')}[kind]
    a, b = t(a), t(b); a.pair_with_output(b); return a, b
def link(t, a, b): t.g.links.new(a, b)
def tagged(t, g):
    for n, d in (('pi', 'POINT'), ('ei', 'EDGE'), ('fi', 'FACE'), ('ci', 'CORNER')): g = t.store(g, n, t.index(), 'INT', d)
    return g
def odd(t): return t('FunctionNodeCompare', {'data_type': 'INT', 'operation': 'NOT_EQUAL'}, A=t.index(), B=2)
def single(t, v, kind='FLOAT', n=3): return run(t.finish(t.store(t.points(n), 'v', v, kind)))

def repeat(count):
    t = Tree(); a, b = zone(t, 'repeat'); b.repeat_items.new('FLOAT', 'x'); b.repeat_items.new('INT', 'n'); a.inputs[0].default_value = count; link(t, t.grid(3, 2).outputs[0], a.inputs[1]); a.inputs['x'].default_value = 1.5
    link(t, t.math('ADD', a.outputs['x'], t.math('MULTIPLY', a.outputs['Iteration'], 0.5)).outputs[0], b.inputs['x']); link(t, t.math('ADD', a.outputs['n'], t.index()).outputs[0], b.inputs['n'])
    e = t('GeometryNodeExtrudeMesh', None, Mesh=a.outputs[1], Offset_Scale=0.5); link(t, t('GeometryNodeSetPosition', None, Geometry=e, Offset=(0, 0.1, 0)).outputs[0], b.inputs[0])
    return run(t.finish(t.store(t.store(b.outputs[0], 'x', b.outputs['x']), 'n', b.outputs['n'], 'INT')))
for c in (-1, 0, 1, 3): CASES[f'repeat_{c}'] = lambda c=c: repeat(c)
@case
def repeat_nested():
    t = Tree(); a, b = zone(t, 'repeat'); c, d = zone(t, 'repeat'); a.inputs[0].default_value = 2; c.inputs[0].default_value = 3; link(t, a.outputs[1], c.inputs[1]); link(t, t.points(4).outputs[0], a.inputs[1])
    link(t, t('GeometryNodeSetPosition', None, Geometry=c.outputs[1], Offset=t('ShaderNodeCombineXYZ', None, X=t.math('ADD', a.outputs[0], 0.1), Y=c.outputs[0])).outputs[0], d.inputs[0]); link(t, d.outputs[0], b.inputs[0]); return run(t.finish(b))

def each(domain, src='mesh', grow='element', selected=True):
    t = Tree(); g = tagged(t, t.grid(3, 3)) if src == 'mesh' else t.store(t.points(5), 'pi', t.index(), 'INT') if src == 'points' else t.store(t('GeometryNodeCurvePrimitiveCircle', None, Resolution=4), 'pi', t.index(), 'INT') if src == 'curves' else t('GeometryNodeInstanceOnPoints', None, Points=t.points(4), Instance=t('GeometryNodeMeshCube'))
    if src == 'curves': g = t('GeometryNodeJoinGeometry', None, Geometry=[g, t('GeometryNodeCurvePrimitiveLine')])
    a, b = zone(t, 'each'); b.domain = domain; b.input_items.new('FLOAT', 'x'); b.main_items.new('FLOAT', 'm'); b.generation_items.new('INT', 'k'); b.generation_items[-1].domain = 'POINT'
    link(t, g.outputs[0], a.inputs['Geometry']); link(t, t.math('MULTIPLY', t.index(), 0.25).outputs[0], a.inputs['x']); 
    if selected: link(t, odd(t).outputs[0], a.inputs['Selection'])
    link(t, t.math('ADD', a.outputs['x'], t.math('MULTIPLY', a.outputs['Index'], 10.0)).outputs[0], next(s for s in b.inputs if s.name == 'm')); e = next((s for s in a.outputs if s.name == 'Element' and s.enabled), t('GeometryNodeMeshLine', None, Count=2).outputs[0])
    if grow == 'cube': e = t('GeometryNodeTransform', None, Geometry=t('GeometryNodeMeshCube', None, Size=(0.2, 0.2, 0.2)), Translation=t('ShaderNodeCombineXYZ', None, X=a.outputs['Index'])).outputs[0]
    gen = [s for s in b.inputs if s.name in ('Geometry', 'k')]; link(t, e, gen[0]); link(t, t.math('ADD', t.index(), a.outputs['Index']).outputs[0], gen[1])
    outs = {(s.name, i): s for i, s in enumerate(b.outputs)}; geos = [s for s in b.outputs if s.name == 'Geometry']; m = next(s for s in b.outputs if s.name == 'm'); k = next(s for s in b.outputs if s.name == 'k')
    r = {}; t.finish(t.store(geos[0], 'm', m, 'FLOAT', domain)); r = {'main': run(t)}
    t.g.links.new(t.store(geos[1], 'k', k, 'INT', 'POINT').outputs[0], t.o.inputs[0]); r['generated'] = run(t); return r
for dom in ('POINT', 'EDGE', 'FACE', 'CORNER'): CASES[f'each_mesh_{dom}'] = lambda dom=dom: each(dom)
CASES['each_points'] = lambda: each('POINT', 'points'); CASES['each_curve_points'] = lambda: each('POINT', 'curves'); CASES['each_curves'] = lambda: each('CURVE', 'curves'); CASES['each_instances'] = lambda: each('INSTANCE', 'instances'); CASES['each_cube'] = lambda: each('FACE', 'mesh', 'cube', False)
CASES['each_cube_selected'] = lambda: each('POINT', 'points', 'cube')

@case
def simulation():
    t = Tree(); a, b = zone(t, 'sim'); b.state_items.new('FLOAT', 'x'); link(t, t.grid(3, 2).outputs[0], a.inputs[0]); a.inputs['x'].default_value = 1.0
    link(t, t('GeometryNodeSetPosition', None, Geometry=a.outputs[1], Offset=t('ShaderNodeCombineXYZ', None, Z=a.outputs['Delta Time'])).outputs[0], b.inputs[1]); link(t, t.math('MULTIPLY', a.outputs['x'], 2.0).outputs[0], b.inputs['x'])
    t.finish(t.store(b.outputs[0], 'x', b.outputs['x'])); o = base(); m = o.modifiers.new('GN', 'NODES'); m.node_group = t.g; r = {}
    for f in (1, 2, 3, 4, 6): bpy.context.scene.frame_set(f); r[str(f)] = evaluated(o)
    bpy.context.scene.frame_set(1); return r
@case
def simulation_skip():
    t = Tree(); a, b = zone(t, 'sim'); b.state_items.new('FLOAT', 'x'); link(t, t.points(3).outputs[0], a.inputs[0]); link(t, a.outputs[1], b.inputs[1]); link(t, t.math('ADD', a.outputs['x'], 1.0).outputs[0], b.inputs['x']); link(t, t('FunctionNodeCompare', None, A=t('GeometryNodeInputSceneTime').outputs[1], B=2.5).outputs[0], b.inputs['Skip'])
    t.finish(t.store(b.outputs[0], 'x', b.outputs['x'])); o = base(); m = o.modifiers.new('GN', 'NODES'); m.node_group = t.g; r = {}
    for f in (1, 2, 3, 4, 5): bpy.context.scene.frame_set(f); r[str(f)] = evaluated(o)
    bpy.context.scene.frame_set(1); return r

def closure(t, op='MULTIPLY', name='y'):
    a, b = zone(t, 'closure'); b.input_items.new('FLOAT', 'x'); b.output_items.new('FLOAT', name); link(t, t.math(op, a.outputs['x'], t.math('ADD', t.index(), 2.0)).outputs[0], b.inputs[name]); return b.outputs[0]
@case
def closure_field():
    t = Tree(); e = t('NodeEvaluateClosure'); e.input_items.new('FLOAT', 'x'); e.output_items.new('FLOAT', 'y'); link(t, closure(t), e.inputs[0]); link(t, t.math('ADD', t.index(), 1.0).outputs[0], e.inputs['x']); return single(t, e.outputs['y'])
@case
def closure_missing():
    t = Tree(); e = t('NodeEvaluateClosure'); e.input_items.new('FLOAT', 'q'); e.output_items.new('FLOAT', 'z'); link(t, closure(t), e.inputs[0]); e.inputs['q'].default_value = 3.0; return single(t, e.outputs['z'])
@case
def closure_none():
    t = Tree(); e = t('NodeEvaluateClosure'); e.input_items.new('FLOAT', 'x'); e.output_items.new('FLOAT', 'x'); e.inputs['x'].default_value = 3.0; return single(t, e.outputs['x'])
@case
def closure_twice():
    t = Tree(); c = closure(t, 'ADD'); v = 1.0
    for _ in range(3):
        e = t('NodeEvaluateClosure'); e.input_items.new('FLOAT', 'x'); e.output_items.new('FLOAT', 'y'); link(t, c, e.inputs[0]); t.set(e, 'x', v); v = e.outputs['y']
    return single(t, v)

def bundle(t, *items):
    n = t('NodeCombineBundle')
    for kind, name, v in items: n.bundle_items.new(kind, name); t.set(n, name, v)
    return n
def separate(t, b, *items):
    n = t('NodeSeparateBundle'); 
    for kind, name in items: n.bundle_items.new(kind, name)
    link(t, b, n.inputs[0]); return n
@case
def bundle_plain():
    t = Tree(); s = separate(t, bundle(t, ('FLOAT', 'a', t.index()), ('INT', 'b', 7), ('GEOMETRY', 'g', t.grid(3, 2))).outputs[0], ('INT', 'b'), ('FLOAT', 'a'), ('GEOMETRY', 'g'), ('FLOAT', 'zz')); g = t.store(s.outputs['g'], 'a', s.outputs['a']); g = t.store(g, 'b', s.outputs['b']); return run(t.finish(t.store(g, 'z', s.outputs['zz'])))
@case
def bundle_path():
    t = Tree(); b = bundle(t, ('BUNDLE', 'in', bundle(t, ('FLOAT', 'a', 4.0)))); g = t.points(3)
    for i, p in enumerate(('in/a', 'a', 'in', 'in/b')): x = t('NodeGetBundleItem', {'socket_type': 'FLOAT'}, Bundle=b, Path=p); g = t.store(t.store(g, f'v{i}', x.outputs['Item']), f'e{i}', x.outputs['Exists'], 'BOOLEAN')
    s = t('NodeStoreBundleItem', {'socket_type': 'FLOAT'}, Bundle=b, Path='in/c/d', Item=9.0); x = t('NodeGetBundleItem', {'socket_type': 'FLOAT'}, Bundle=s, Path='in/c/d'); g = t.store(g, 'w', x.outputs['Item'])
    r = t('NodeGetBundleItem', {'socket_type': 'FLOAT'}, Bundle=b, Path='in/a', Remove=True); x = t('NodeGetBundleItem', {'socket_type': 'FLOAT'}, Bundle=r.outputs['Bundle'], Path='in/a'); return run(t.finish(t.store(t.store(g, 'rv', r.outputs['Item']), 're', x.outputs['Exists'], 'BOOLEAN')))
@case
def bundle_join():
    t = Tree(); j = t('NodeJoinBundle', None, Bundle=[bundle(t, ('FLOAT', 'a', 1.0), ('FLOAT', 'b', 2.0)).outputs[0], bundle(t, ('FLOAT', 'b', 3.0), ('FLOAT', 'c', 4.0)).outputs[0]]); s = separate(t, j.outputs[0], ('FLOAT', 'a'), ('FLOAT', 'b'), ('FLOAT', 'c')); g = t.points(2)
    for k in 'abc': g = t.store(g, k, s.outputs[k])
    return run(t.finish(g))

def to_list(t, n, v, kind='FLOAT'):
    l = t('GeometryNodeFieldToList', None, Count=n)
    while len(l.list_items): l.list_items.remove(l.list_items[0])
    l.list_items.new(kind, 'v'); t.set(l, 'v', v); return l.outputs['v']
def pick(t, l, i, kind='FLOAT'): return t('GeometryNodeListGetItem', {'socket_type': kind}, List=l, Index=i).outputs[0]
def rn(t, seed=3): return t.rnd('FLOAT', seed)
@case
def list_get():
    t = Tree(); l = to_list(t, 5, rn(t)); return single(t, pick(t, l, t.math('SUBTRACT', t.index(), 2.0)), n=9)
@case
def list_length():
    t = Tree(); g = t.points(2)
    for i, c in enumerate((-2, 0, 1, 6)): g = t.store(g, f'n{i}', t('GeometryNodeListLength', {'data_type': 'FLOAT'}, List=to_list(t, c, 1.0)), 'INT')
    return run(t.finish(g))
@case
def list_math():
    t = Tree(); l = t.math('ADD', to_list(t, 5, rn(t)), to_list(t, 3, t.index())); g = t.store(t.points(7), 'v', pick(t, l.outputs[0], t.index())); return run(t.finish(t.store(g, 'n', t('GeometryNodeListLength', {'data_type': 'FLOAT'}, List=l), 'INT')))
@case
def list_filter():
    t = Tree(); f = t('GeometryNodeFilterList', {'socket_type': 'FLOAT'}, List=to_list(t, 8, rn(t)), Selection=odd(t)); g = t.points(9)
    for i, o in enumerate(f.outputs[:2]): g = t.store(t.store(g, f'v{i}', pick(t, o, t.index())), f'n{i}', t('GeometryNodeListLength', {'data_type': 'FLOAT'}, List=o), 'INT')
    return run(t.finish(g))
@case
def list_sort():
    t = Tree(); l = to_list(t, 8, rn(t)); g = t.points(9)
    for i, kw in enumerate((dict(Sort_Weight=l), dict(Sort_Weight=rn(t, 5)), dict(Sort_Weight=rn(t, 5), Selection=odd(t)), dict(Sort_Weight=rn(t, 5), Group_ID=t.math('MODULO', t.index(), 2.0)))): g = t.store(g, f'v{i}', pick(t, t('GeometryNodeSortList', {'socket_type': 'FLOAT'}, List=l, **kw).outputs[0], t.index()))
    return run(t.finish(g))
@case
def list_closure():
    t = Tree(); a, b = zone(t, 'closure'); b.input_items.new('INT', 'Index'); b.output_items.new('FLOAT', 'v'); link(t, t.math('MULTIPLY', a.outputs['Index'], 1.5).outputs[0], b.inputs['v']); l = t('GeometryNodeClosureToList', None, Count=4)
    while len(l.list_items): l.list_items.remove(l.list_items[0])
    l.list_items.new('FLOAT', 'v'); link(t, b.outputs[0], l.inputs['Closure']); return single(t, pick(t, l.outputs['v'], t.index()), n=6)
@case
def list_geometry():
    t = Tree(); l = to_list(t, 3, rn(t)); return run(t.finish(t.store(t('GeometryNodeJoinGeometry', None, Geometry=[t.points(2), t.grid(2, 2)]), 'v', pick(t, l, 1))))

# ---- the scene around the nodes, groups and modifiers ----
def other(name='Other', loc=(3, 0, 1)): o = base(name); o.location = loc; o.rotation_euler = (0.3, 0, 0.5); o.scale = (1, 2, 1); bpy.context.view_layer.update(); return o
def placed(t, *a): o = base('P'); o.location = (0, 1, 0); o.rotation_euler = (0, 0, 0.7); bpy.context.view_layer.update(); return run(t, o)
def object_info(space, instance):
    t = Tree(); n = t('GeometryNodeObjectInfo', {'transform_space': space}, Object=other(), As_Instance=instance); g = n.outputs['Geometry'] if not instance else t('GeometryNodeRealizeInstances', None, Geometry=n.outputs['Geometry'])
    return placed(t.finish(t.store(t.store(t.store(g, 'l', n.outputs['Location'], 'FLOAT_VECTOR'), 'r', n.outputs['Rotation'], 'QUATERNION'), 's', n.outputs['Scale'], 'FLOAT_VECTOR')))
for sp in ('ORIGINAL', 'RELATIVE'):
    for i in (False, True): CASES[f'object_info_{sp}_{i}'] = lambda sp=sp, i=i: object_info(sp, i)
def collection_info(space, separate, reset):
    c = bpy.data.collections.new('Col'); bpy.context.scene.collection.children.link(c); d = bpy.data.collections.new('Sub'); c.children.link(d); a, b, e = other('Bb', (1, 0, 0)), other('Aa', (0, 2, 0)), other('Cc', (0, 0, 4)); [c.objects.link(x) for x in (a, b)]; d.objects.link(e)
    t = Tree(); n = t('GeometryNodeCollectionInfo', {'transform_space': space}, Collection=c, Separate_Children=separate, Reset_Children=reset); i = t.store(n.outputs[0], 'k', t.index(), 'INT', 'INSTANCE'); return placed(t.finish(t('GeometryNodeRealizeInstances', None, Geometry=i)))
for sp, a, b in (('ORIGINAL', False, False), ('ORIGINAL', True, False), ('ORIGINAL', True, True), ('RELATIVE', False, False), ('RELATIVE', True, False), ('RELATIVE', True, True)): CASES[f'collection_info_{sp}_{a}_{b}'] = lambda sp=sp, a=a, b=b: collection_info(sp, a, b)
@case
def self_object():
    t = Tree(); n = t('GeometryNodeObjectInfo', {'transform_space': 'ORIGINAL'}, Object=t('GeometryNodeSelfObject')); return placed(t.finish(t.store(t.points(1), 'l', n.outputs['Location'], 'FLOAT_VECTOR')))
@case
def camera():
    s = bpy.context.scene; c = bpy.data.cameras.new('Cam'); c.lens = 35; o = bpy.data.objects.new('Cam', c); s.collection.objects.link(o); s.camera = o; t = Tree(); n = t('GeometryNodeCameraInfo', None, Camera=t('GeometryNodeInputActiveCamera')); g = t.points(1)
    for k in n.outputs:
        if k.type in ('VALUE', 'BOOLEAN', 'MATRIX', 'VECTOR'): g = t.store(g, k.identifier, k, {'VALUE': 'FLOAT', 'BOOLEAN': 'BOOLEAN', 'MATRIX': 'FLOAT4X4', 'VECTOR': 'FLOAT_VECTOR'}[k.type])
    return placed(t.finish(g))
def inner():
    t = Tree('Inner'); s = t.g.interface.new_socket('V', in_out='INPUT', socket_type='NodeSocketFloat'); s.default_value = 1.5; q = t.g.interface.new_socket('Out', in_out='OUTPUT', socket_type='NodeSocketFloat')
    t.finish(t('GeometryNodeSetPosition', None, Geometry=t.geo, Offset=t('ShaderNodeCombineXYZ', None, Z=t.i.outputs['V']))); t.g.links.new(t.math('MULTIPLY', t.i.outputs['V'], 2.0).outputs[0], t.o.inputs['Out']); return t.g
def group(linked):
    g = inner(); t = Tree(); n = t('GeometryNodeGroup'); n.node_tree = g; t.set(n, n.inputs[0].identifier, t.points(4))
    if linked: t.set(n, 'V', t.index())
    m = t('GeometryNodeGroup'); m.node_tree = g; t.set(m, m.inputs[0].identifier, n.outputs[0]); t.set(m, 'V', n.outputs['Out']); return run(t.finish(t.store(m.outputs[0], 'o', m.outputs['Out'])))
CASES['group_default'] = lambda: group(False); CASES['group_field'] = lambda: group(True)
@case
def modifier_inputs():
    t = Tree(); s = t.g.interface.new_socket('V', in_out='INPUT', socket_type='NodeSocketFloat'); s.default_value = 1.5; q = t.g.interface.new_socket('Vec', in_out='INPUT', socket_type='NodeSocketVector'); q.default_value = (1, 2, 3)
    return run(t.finish(t.store(t.store(t.geo, 'v', t.i.outputs['V']), 'w', t.i.outputs['Vec'], 'FLOAT_VECTOR')))
@case
def muted():
    t = Tree(); a = t.math('MULTIPLY', t.index(), 5.0); a.mute = True; b = t('GeometryNodeExtrudeMesh', None, Mesh=t.geo); b.mute = True; c = t('ShaderNodeCombineXYZ', None, X=1.0, Y=t.index()); c.mute = True; return run(t.finish(t.store(t.store(b, 'a', a), 'c', c, 'FLOAT_VECTOR')))
@case
def conversions():
    t = Tree(); g = t.points(9); src = {'f': t.math('SUBTRACT', t.math('MULTIPLY', t.index(), 0.7), 2.5), 'i': t.math('SUBTRACT', t.index(), 3.0), 'v': t('ShaderNodeCombineXYZ', None, X=t.index(), Y=-1.5, Z=0.25), 'b': odd(t), 'c': t('FunctionNodeCombineColor', None, Red=t.math('MULTIPLY', t.index(), .1), Green=0.5, Blue=0.75, Alpha=0.5), 'r': t('FunctionNodeEulerToRotation', None, Euler=t('ShaderNodeCombineXYZ', None, X=t.index(), Y=0.5))}
    for a, x in src.items():
        for k in ('FLOAT', 'INT', 'BOOLEAN', 'FLOAT_VECTOR', 'FLOAT_COLOR', 'QUATERNION', 'FLOAT2', 'BYTE_COLOR'):
            if (a in 'fibc' and k == 'QUATERNION') or (a == 'r' and k in ('FLOAT', 'INT', 'BOOLEAN', 'FLOAT_COLOR', 'FLOAT2', 'INT8', 'BYTE_COLOR')): continue
            g = t.store(g, a + k, x, k)
    return run(t.finish(g))
@case
def stacked():
    t = Tree(); t.finish(t('GeometryNodeJoinGeometry', None, Geometry=[t.geo, t.grid(2, 2, 6.0)])); o = base(); m = o.modifiers.new('GN', 'NODES'); m.node_group = t.g; m = o.modifiers.new('S', 'SUBSURF'); m.levels = 1
    u = Tree('U'); u.finish(u.store(u.geo, 'z', u.pos(), 'FLOAT_VECTOR')); m = o.modifiers.new('GN2', 'NODES'); m.node_group = u.g; return evaluated(o)
@case
def materials():
    a, b = bpy.data.materials.new('MA'), bpy.data.materials.new('MB'); t = Tree(); g = t('GeometryNodeSetMaterial', None, Geometry=t.grid(4, 3), Selection=odd(t), Material=a); g = t('GeometryNodeSetMaterial', None, Geometry=g, Selection=t('GeometryNodeMaterialSelection', None, Material=a), Material=b); return run(t.finish(g))

if __name__ == '__main__':
    a = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else sys.argv[1:]; res = {}
    for k, f in CASES.items():
        if len(a) > 1 and a[1] not in k: continue
        try: res[k] = f()
        except Exception as e: res[k] = {'error': repr(e)[:300]}; print(k, repr(e)[:200], traceback.extract_tb(e.__traceback__)[-1].lineno)
    json.dump(res, open(a[0], 'w')); print(len(res), 'cases')
