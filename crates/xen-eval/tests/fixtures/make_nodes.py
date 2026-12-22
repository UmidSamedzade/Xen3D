"""Hair under small Geometry Nodes graphs, evaluated in Blender 5.2.1. Writes nodes.json beside this file.
Run: blender -b --factory-startup --python make_nodes.py"""
import bpy, json, math, os
import numpy as np
R = np.random.default_rng(3)
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
sc = bpy.context.scene; F = lambda a: [float('%.9g' % x) for x in np.asarray(a, 'f4').ravel()]
# the surface: a bent grid, moved
me = bpy.data.meshes.new('surface'); n = 6; me.from_pydata([(x / 5, y / 5, .2 * math.sin(x + y * .7)) for y in range(n) for x in range(n)], [], [(y * n + x, y * n + x + 1, y * n + x + n + 1, y * n + x + n) for y in range(n - 1) for x in range(n - 1)])
su = bpy.data.objects.new('surface', me); sc.collection.objects.link(su); su.location = (.3, -.2, .1); su.rotation_euler = (.2, .3, -.4); su.scale = (1.2, .9, 1.1)
sizes = [int(x) for x in R.integers(2, 9, 24)]; N = sum(sizes); C = len(sizes); roots = R.uniform(-1, 1, (C, 3)); P = np.vstack([r + np.cumsum(R.uniform(-.05, .2, (k, 3)), 0) for r, k in zip(roots, sizes)])
hc = bpy.data.hair_curves.new('hair'); hc.add_curves(sizes); hc.set_types(type='POLY'); hc.attributes['position'].data.foreach_set('vector', P.astype('f4').ravel()); rad = R.uniform(.001, .02, N).astype('f4')
ra = hc.attributes.get('radius') or hc.attributes.new('radius', 'FLOAT', 'POINT'); ra.data.foreach_set('value', rad); q = R.normal(size=(C, 4)); q /= np.linalg.norm(q, axis=1)[:, None]
attrs = {'cf': ('FLOAT', 'CURVE', R.uniform(0, 1, C)), 'pf': ('FLOAT', 'POINT', R.uniform(-1, 1, N)), 'cv': ('FLOAT_VECTOR', 'CURVE', R.uniform(-1, 1, (C, 3))), 'pv': ('FLOAT_VECTOR', 'POINT', R.uniform(-1, 1, (N, 3))), 'cq': ('QUATERNION', 'CURVE', q), 'ci': ('INT', 'CURVE', R.integers(-2, 40, C)), 'pi': ('INT', 'POINT', R.integers(0, 36, N))}
for k, (t, d, v) in attrs.items(): hc.attributes.new(k, t, d).data.foreach_set('vector' if t == 'FLOAT_VECTOR' else 'value', np.asarray(v, 'i4' if t == 'INT' else 'f4').ravel())
ob = bpy.data.objects.new('hair', hc); sc.collection.objects.link(ob); ob.location = (-.1, .2, .3); ob.rotation_euler = (.1, -.2, .3)
cases = []
class G:
    """A graph under construction; `end` evaluates it."""
    def __init__(s, name): s.name = name; s.g = bpy.data.node_groups.new(name, 'GeometryNodeTree'); I = s.g.interface; I.new_socket('Geometry', in_out='OUTPUT', socket_type='NodeSocketGeometry'); I.new_socket('Geometry', in_out='INPUT', socket_type='NodeSocketGeometry'); I.new_socket('Object', in_out='INPUT', socket_type='NodeSocketObject'); x = I.new_socket('Amount', in_out='INPUT', socket_type='NodeSocketFloat'); x.default_value = .5; s.i = s.g.nodes.new('NodeGroupInput'); s.o = s.g.nodes.new('NodeGroupOutput'); s.geo, s.obj, s.amount = s.i.outputs[0], s.i.outputs[1], s.i.outputs[2]
    def n(s, kind, *ins, out=0, **kw):
        x = s.g.nodes.new(kind); named = kw.pop('named', {})
        for k, v in kw.items(): setattr(x, k, v)
        en = [i for i in x.inputs if i.enabled]
        for i, v in [*enumerate(ins), *[(next(j for j, e in enumerate(en) if e.name == k), v) for k, v in named.items()]]:
            if v is None: continue
            if isinstance(v, bpy.types.NodeSocket): s.g.links.new(v, en[i])
            else: en[i].default_value = v
        eo = [o for o in x.outputs if o.enabled]; return eo[out] if isinstance(out, int) else next(o for o in eo if o.name == out)
    def a(s, k, out=0): return s.n('GeometryNodeInputNamedAttribute', k, data_type=attrs[k][0] if k in attrs else 'FLOAT', out=out)
    def m(s, op, *v): return s.n('ShaderNodeMath', *v, operation=op)
    def v(s, op, *v, **k): return s.n('ShaderNodeVectorMath', *v, operation=op, **k)
    def xyz(s, *v): return s.n('ShaderNodeCombineXYZ', *v)
    def scale(s, v, f): return s.v('SCALE', v, f)
    def pos(s, geo, p=None, off=None, sel=None): return s.n('GeometryNodeSetPosition', geo, sel, p, off)
    def end(s, geo):
        s.g.links.new(geo, s.o.inputs[0]); md = ob.modifiers.new('N', 'NODES'); md.node_group = s.g; ids = {i.name: i.identifier for i in s.g.interface.items_tree if i.in_out == 'INPUT'}
        getattr(md.properties.inputs, ids['Object']).value = su; getattr(md.properties.inputs, ids['Amount']).value = .7; bpy.context.view_layer.update(); e = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
        k = len(e.points); p = np.zeros(3 * k, 'f4'); e.attributes['position'].data.foreach_get('vector', p); r = np.zeros(k, 'f4'); e.points.foreach_get('radius', r); z = np.zeros(len(e.curves), 'i4'); e.curves.foreach_get('points_length', z)
        def val(x): return x.name if isinstance(x, bpy.types.ID) else list(x) if hasattr(x, '__len__') and not isinstance(x, str) else x
        nodes = {}
        for x in s.g.nodes:
            keep = {}
            for q in x.bl_rna.properties:
                if q.identifier in ('data_type', 'domain', 'operation', 'mode', 'input_type', 'primary_axis', 'secondary_axis', 'transform_space', 'component', 'feature', 'voronoi_dimensions', 'distance', 'use_clamp', 'clamp', 'keep_last_segment', 'normalize', 'rotation_space') and not q.is_readonly: keep[q.identifier] = getattr(x, q.identifier)
            nodes[x.name] = {'kind': x.bl_idname, 'props': keep, 'in': [[i.identifier, i.name, i.type, val(getattr(i, 'default_value', None)), i.enabled] for i in x.inputs], 'out': [[i.identifier, i.name, i.type, i.enabled] for i in x.outputs]}
        ix = lambda L, k: next(i for i, y in enumerate(L) if y == k); links = [[l.from_node.name, ix(l.from_node.outputs, l.from_socket), l.to_node.name, ix(l.to_node.inputs, l.to_socket)] for l in s.g.links]
        cases.append({'name': s.name, 'nodes': nodes, 'links': links, 'inputs': {ids['Object']: 'surface', ids['Amount']: .7}, 'sizes': z.tolist(), 'pos': F(p), 'radius': F(r), 'warn': [str(w.message) for w in getattr(md, 'node_warnings', [])]}); ob.modifiers.remove(md)
P0 = lambda g: g.n('GeometryNodeInputPosition')
for ops in (['ADD', 'SUBTRACT', 'MULTIPLY'], ['DIVIDE', 'POWER', 'MINIMUM'], ['MAXIMUM', 'LESS_THAN', 'GREATER_THAN'], ['SINE', 'COSINE', 'TANGENT'], ['ABSOLUTE', 'SQRT', 'EXPONENT'], ['ROUND', 'FLOOR', 'CEIL'], ['TRUNC', 'FRACT', 'MODULO'], ['FLOORED_MODULO', 'SNAP', 'PINGPONG'], ['WRAP', 'MULTIPLY_ADD', 'COMPARE'], ['SMOOTH_MIN', 'SMOOTH_MAX', 'SIGN'], ['ARCSINE', 'ARCCOSINE', 'ARCTANGENT'], ['ARCTAN2', 'SINH', 'COSH'], ['TANH', 'RADIANS', 'DEGREES'], ['LOGARITHM', 'INVERSE_SQRT', 'ADD']):
    g = G('math ' + ' '.join(ops)); A, B = g.m('MULTIPLY', g.a('pf'), 3.0), g.a('cf'); g.end(g.pos(g.geo, g.xyz(*[g.m(o, A, B, .3) if o in ('WRAP', 'MULTIPLY_ADD', 'COMPARE', 'SMOOTH_MIN', 'SMOOTH_MAX') else g.m(o, A) if o in ('SINE', 'COSINE', 'TANGENT', 'ABSOLUTE', 'SQRT', 'EXPONENT', 'ROUND', 'FLOOR', 'CEIL', 'TRUNC', 'FRACT', 'SIGN', 'ARCSINE', 'ARCCOSINE', 'ARCTANGENT', 'SINH', 'COSH', 'TANH', 'RADIANS', 'DEGREES', 'INVERSE_SQRT') else g.m(o, A, B) for o in ops])))
for op in ('ADD', 'SUBTRACT', 'MULTIPLY', 'DIVIDE', 'CROSS_PRODUCT', 'PROJECT', 'REFLECT', 'NORMALIZE', 'ABSOLUTE', 'MINIMUM', 'MAXIMUM', 'FLOOR', 'FRACTION'): g = G('vector ' + op); one = op in ('NORMALIZE', 'ABSOLUTE', 'FLOOR', 'FRACTION'); g.end(g.pos(g.geo, g.v(op, g.a('pv'), *([] if one else [g.a('cv')]))))
g = G('vector to value'); g.end(g.pos(g.geo, None, g.xyz(g.v('DOT_PRODUCT', g.a('pv'), g.a('cv')), g.v('LENGTH', g.a('pv')), g.v('DISTANCE', g.a('pv'), g.a('cv')))))
g = G('scale'); g.end(g.pos(g.geo, None, g.scale(g.a('pv'), g.amount)))
g = G('conversions'); s = g.n('ShaderNodeSeparateXYZ', g.a('pv')).node.outputs; g.end(g.pos(g.geo, g.a('ci'), g.xyz(s[1], g.a('ci'), g.m('ADD', g.a('pv'), 0.0))))
g = G('selection'); g.end(g.pos(g.geo, None, (0, 0, 1), g.n('FunctionNodeCompare', g.a('pf'), .1, data_type='FLOAT', operation='GREATER_THAN')))
g = G('delete strands'); g.end(g.n('GeometryNodeDeleteGeometry', g.geo, g.n('FunctionNodeCompare', g.a('cf'), g.amount, data_type='FLOAT', operation='GREATER_EQUAL'), domain='CURVE'))
g = G('delete strands by points'); g.end(g.n('GeometryNodeDeleteGeometry', g.geo, g.n('FunctionNodeCompare', g.a('pf'), -.5, data_type='FLOAT', operation='GREATER_THAN'), domain='CURVE'))
g = G('delete points'); g.end(g.n('GeometryNodeDeleteGeometry', g.geo, g.n('FunctionNodeCompare', g.a('pf'), .1, data_type='FLOAT', operation='GREATER_THAN'), domain='POINT'))
g = G('radius'); g.end(g.n('GeometryNodeSetCurveRadius', g.geo, None, g.m('MULTIPLY', g.n('GeometryNodeInputRadius'), g.a('cf'))))
for k, (a, b) in enumerate(((0., .7), (.2, .8), (.35, 1.), (.6, .4), (0., 1.))): g = G('trim %d' % k); t = g.n('GeometryNodeTrimCurve', g.geo, named={'Start': a, 'End': b}); g.end(g.pos(t, None, g.scale(g.a('pv'), .1)))
g = G('trim by field'); g.end(g.n('GeometryNodeTrimCurve', g.geo, named={'End': g.a('cf')}))
for k in (1, 2, 5, 22): g = G('resample %d' % k); t = g.n('GeometryNodeResampleCurve', g.geo, named={'Count': k}); g.end(g.pos(t, None, g.scale(g.a('pv'), .1)))
g = G('resample by field'); g.end(g.n('GeometryNodeResampleCurve', g.geo, named={'Count': g.a('ci')}))
g = G('parameter'); s = g.n('GeometryNodeSplineParameter').node.outputs; g.end(g.pos(g.geo, None, g.xyz(s[0], s[1], s[2])))
g = G('viewport'); g.end(g.pos(g.geo, None, g.xyz(g.n('GeometryNodeSwitch', g.n('GeometryNodeIsViewport'), 1.0, 2.0, input_type='FLOAT'), g.n('GeometryNodeSwitch', g.a('cf', 'Exists'), 1.0, 2.0, input_type='FLOAT'), g.n('GeometryNodeSwitch', g.a('nothing', 'Exists'), 1.0, 2.0, input_type='FLOAT'))))
g = G('missing attribute'); g.end(g.pos(g.geo, None, g.xyz(g.a('nothing'), 1.0, 0.0)))
for op in ('LESS_THAN', 'LESS_EQUAL', 'EQUAL', 'NOT_EQUAL'): g = G('compare ' + op); g.end(g.pos(g.geo, None, g.xyz(g.n('FunctionNodeCompare', g.a('ci'), 11, data_type='INT', operation=op), g.n('FunctionNodeCompare', g.a('pf'), g.a('cf'), data_type='FLOAT', operation=op), 0.0)))
g = G('voronoi'); s = g.n('ShaderNodeTexVoronoi', g.a('pv'), named={'Scale': 7.3}, feature='F1').node.outputs; g.end(g.pos(g.geo, s['Color'], s['Position']))
g = G('voronoi distance'); s = g.n('ShaderNodeTexVoronoi', g.a('cv'), named={'Scale': 40.0, 'Randomness': .6}, feature='F1').node.outputs; g.end(g.pos(g.geo, None, g.xyz(s['Distance'], 0.0, 0.0)))
info = lambda g, space='RELATIVE', out='Geometry': g.n('GeometryNodeObjectInfo', g.obj, transform_space=space, out=out)
for space in ('RELATIVE', 'ORIGINAL'):
    for d, t in (('CURVE', 'ci'), ('POINT', 'pi')): g = G(f'sample {space} {d}'); g.end(g.pos(g.geo, None, g.n('GeometryNodeSampleIndex', info(g, space), P0(g), g.a(t), data_type='FLOAT_VECTOR', domain='POINT')))
g = G('sample clamped'); g.end(g.pos(g.geo, None, g.n('GeometryNodeSampleIndex', info(g), P0(g), g.a('ci'), data_type='FLOAT_VECTOR', domain='POINT', clamp=True)))
g = G('object place'); g.end(g.pos(g.geo, info(g, 'RELATIVE', 'Location'), info(g, 'RELATIVE', 'Scale')))
for a, b in (('Z', 'X'), ('X', 'Y'), ('Y', 'X')): g = G(f'axes {a}{b}'); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', g.a('pv'), g.n('FunctionNodeAxesToRotation', g.a('cv'), g.v('CROSS_PRODUCT', g.a('cv'), (.3, .2, .9)), primary_axis=a, secondary_axis=b))))
g = G('axes skewed'); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', g.a('pv'), g.n('FunctionNodeAxesToRotation', g.a('cv'), (.3, .2, .9), primary_axis='Z', secondary_axis='X'))))
g = G('rotate'); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', P0(g), g.a('cq'))))
def cap(g, geo, domain, *items):
    c = g.g.nodes.new('GeometryNodeCaptureAttribute'); c.domain = domain
    for i, (t, v) in enumerate(items): c.capture_items.new(t, 'c%d' % i); g.g.links.new(v, c.inputs['c%d' % i])
    g.g.links.new(geo, c.inputs[0]); return [c.outputs[0]] + [c.outputs['c%d' % i] for i in range(len(items))]
for d in ('CURVE', 'POINT'): g = G('capture ' + d); c, p, r = cap(g, g.geo, d, ('VECTOR', P0(g)), ('ROTATION', g.a('cq'))); g.end(g.pos(g.pos(c, (0, 0, 0)), g.n('FunctionNodeRotateVector', p, r)))
own = lambda g: g.n('GeometryNodeCurveOfPoint')
for k in (0, 1, -1): g = G('point of curve %d' % k); g.end(g.pos(g.geo, None, g.n('GeometryNodeFieldAtIndex', g.n('GeometryNodePointsOfCurve', own(g), None, k), P0(g), data_type='FLOAT_VECTOR', domain='POINT')))
g = G('curve numbers'); g.end(g.pos(g.geo, None, g.xyz(own(g), g.n('GeometryNodeCurveOfPoint', out=1), g.n('GeometryNodePointsOfCurve', own(g), out=1))))
for d, i, v in (('CURVE', 'ci', 'cq'), ('CURVE', 'ci', 'cv'), ('POINT', 'pi', 'pv')): t = attrs[v][0]; q = lambda g: g.n('GeometryNodeFieldAtIndex', g.a(v), g.a(i), data_type=t, domain=d); g = G('value at index ' + v); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', P0(g), q(g)) if v == 'cq' else q(g)))
# links that no conversion covers count as the type's default
g = G('number as rotation'); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', P0(g), g.a('ci'))))
g = G('rotation as number'); g.end(g.pos(g.geo, None, g.xyz(g.a('cq'), g.n('GeometryNodeFieldAtIndex', g.a('pf'), g.a('cq'), data_type='FLOAT', domain='POINT'), 0.0)))
g = G('rotation as vector'); g.end(g.pos(g.geo, g.v('ADD', g.a('cq'), (0, 0, 0))))
g = G('missing rotation'); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', P0(g), g.n('GeometryNodeInputNamedAttribute', 'nothing', data_type='QUATERNION'))))
g = G('vector as rotation'); g.end(g.pos(g.geo, g.n('FunctionNodeRotateVector', P0(g), g.a('cv'))))
for k, w in ((1, 1.0), (8, 1.0), (3, .4)): g = G('blur %d %g' % (k, w)); g.end(g.pos(g.geo, g.n('GeometryNodeBlurAttribute', P0(g), k, w, data_type='FLOAT_VECTOR')))
g = G('blur weights'); g.end(g.pos(g.geo, g.n('GeometryNodeBlurAttribute', P0(g), 2, g.a('cf'), data_type='FLOAT_VECTOR')))
g = G('domain size'); s = g.n('GeometryNodeAttributeDomainSize', info(g), component='MESH').node.outputs; g.end(g.n('GeometryNodeSwitch', g.n('FunctionNodeCompare', s[0], 0, data_type='INT', operation='GREATER_THAN'), g.geo, g.pos(g.geo, None, g.xyz(s[0], s[1], s[2])), input_type='GEOMETRY'))
# all of it together: strands thinned, trimmed, resampled, wound and carried by the surface
g = G('together'); t = g.n('GeometryNodeDeleteGeometry', g.geo, g.n('FunctionNodeCompare', g.a('cf'), g.amount, data_type='FLOAT', operation='GREATER_EQUAL'), domain='CURVE'); t = g.n('GeometryNodeTrimCurve', t, named={'End': .8}); t = g.n('GeometryNodeResampleCurve', t, named={'Count': 12}); s = g.n('GeometryNodeSplineParameter').node.outputs; w = g.m('MULTIPLY', s[1], 30.0); t = g.pos(t, None, g.scale(g.xyz(g.m('SINE', w), g.m('COSINE', w), 0.0), .02))
A = [g.n('GeometryNodeSampleIndex', info(g), P0(g), g.m('ADD', g.a('ci'), k), data_type='FLOAT_VECTOR', domain='POINT') for k in (3.0, 4.0, 10.0)]; r = g.n('FunctionNodeAxesToRotation', g.v('CROSS_PRODUCT', g.v('SUBTRACT', A[1], A[0]), g.v('SUBTRACT', A[2], A[0])), g.v('SUBTRACT', A[1], A[0]), primary_axis='Z', secondary_axis='X')
c, o, r = cap(g, t, 'CURVE', ('VECTOR', A[0]), ('ROTATION', r)); g.end(g.pos(c, g.v('ADD', o, g.n('FunctionNodeRotateVector', g.v('SUBTRACT', P0(g), g.a('cv')), r))))
mat = lambda o: F([x for r in o.matrix_world for x in r])
json.dump({'sizes': sizes, 'pos': F(P), 'radius': F(rad), 'attrs': {k: [t, d, F(v)] for k, (t, d, v) in attrs.items()}, 'hair': [list(ob.location), list(ob.rotation_euler), list(ob.scale)], 'surface': [list(su.location), list(su.rotation_euler), list(su.scale)], 'mesh': {'verts': F([x for v in me.vertices for x in v.co]), 'faces': [list(p.vertices) for p in me.polygons]}, 'cases': cases}, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'nodes.json'), 'w'), separators=(',', ':')); print('MADE', len(cases), [a.name for a in hc.attributes])
