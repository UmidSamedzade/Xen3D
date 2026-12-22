"""Builds small geometry node trees and reads what they give, with nothing but `bpy`: the same file runs in Blender and in Xen3D."""
import bpy, json, sys


class Tree:
    """t('ShaderNodeMath', {'operation': 'ADD'}, Value=1.0, Value_001=other) adds a node; keys are socket identifiers with '_' for ' ' (or exact, in the dict).
    A value that is a node or an output is linked; a list links each."""
    def __init__(s, name='G'):
        s.g = bpy.data.node_groups.new(name, 'GeometryNodeTree'); s.out_socket = s.g.interface.new_socket('Geometry', in_out='OUTPUT', socket_type='NodeSocketGeometry'); s.in_socket = s.g.interface.new_socket('Geometry', in_out='INPUT', socket_type='NodeSocketGeometry')
        s.i = s.g.nodes.new('NodeGroupInput'); s.o = s.g.nodes.new('NodeGroupOutput'); s.geo = s.i.outputs[0]
    def __call__(s, idname, settings=None, **inputs):
        n = s.g.nodes.new(idname); sockets = {}
        for k, v in (settings or {}).items():
            if hasattr(type(n), k) or k in n.bl_rna.properties: setattr(n, k, v)
            else: sockets[k] = v
        for k, v in inputs.items(): sockets[k] = v
        for k, v in sockets.items(): s.set(n, k, v)
        return n
    def socket(s, n, k):
        for x in n.inputs:
            if x.identifier == k or x.identifier.replace(' ', '_') == k: return x
        for x in n.inputs:
            if x.enabled and (x.name == k or x.name.replace(' ', '_') == k): return x
        raise KeyError(f'{n.bl_idname} has no input {k!r}: {[x.identifier for x in n.inputs]}')
    def set(s, n, k, v):
        i = s.socket(n, k)
        for x in v if isinstance(v, list) else [v]:
            if isinstance(x, bpy.types.Node): x = next(o for o in x.outputs if o.enabled)
            if isinstance(x, bpy.types.NodeSocket): s.g.links.new(x, i)
            else: i.default_value = x
    def store(s, geo, name, value, kind='FLOAT', domain='POINT'): return s('GeometryNodeStoreNamedAttribute', {'data_type': kind, 'domain': domain}, Geometry=geo, Name=name, Value=value)
    def named(s, name, kind='FLOAT'): return s('GeometryNodeInputNamedAttribute', {'data_type': kind}, Name=name)
    def index(s): return s('GeometryNodeInputIndex')
    def pos(s): return s('GeometryNodeInputPosition')
    def rnd(s, kind='FLOAT', seed=0, **k): return s('FunctionNodeRandomValue', {'data_type': kind}, Seed=seed, **k)
    def math(s, op, a, b=0.0, c=0.0): return s('ShaderNodeMath', {'operation': op}, Value=a, Value_001=b, Value_002=c)
    def grid(s, x=4, y=3, size=2.0): return s('GeometryNodeMeshGrid', Size_X=size, Size_Y=size, Vertices_X=x, Vertices_Y=y)
    def points(s, n=20, position=None): return s('GeometryNodePoints', Count=n, Position=s.rnd('FLOAT_VECTOR', 7) if position is None else position)
    def finish(s, v): s.set(s.o, 'Geometry', v); return s


def out(n, k):
    for x in n.outputs:
        if x.identifier == k or x.identifier.replace(' ', '_') == k: return x
    for x in n.outputs:
        if x.enabled and x.name.replace(' ', '_') == k: return x
    raise KeyError(f'{n.bl_idname} has no output {k!r}: {[x.identifier for x in n.outputs]}')


def base(name='A', shape='cube'):
    """A mesh object: 'cube', 'empty' or a (verts, edges, faces) triple."""
    m = bpy.data.meshes.new(name)
    if shape == 'cube': shape = ([(x, y, z) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)], [], [(0, 1, 3, 2), (2, 3, 7, 6), (6, 7, 5, 4), (4, 5, 1, 0), (2, 6, 4, 0), (7, 3, 1, 5)])
    if shape != 'empty': m.from_pydata(*shape); m.update()
    o = bpy.data.objects.new(name, m); bpy.context.scene.collection.objects.link(o); return o


def run(t, o=None, **inputs):
    o = o or base(); m = o.modifiers.new('GN', 'NODES'); m.node_group = t.g
    for k, v in inputs.items(): m[k] = v
    return evaluated(o)
def evaluated(o):
    dg = bpy.context.evaluated_depsgraph_get(); dg.update(); return dump(o.evaluated_get(dg).evaluated_geometry())


READ = {'FLOAT': 'value', 'INT': 'value', 'BOOLEAN': 'value', 'INT8': 'value', 'FLOAT_VECTOR': 'vector', 'FLOAT2': 'vector', 'FLOAT_COLOR': 'color', 'BYTE_COLOR': 'color', 'QUATERNION': 'value', 'FLOAT4X4': 'value', 'STRING': 'value', 'INT32_2D': 'value', 'INT16_2D': 'value'}
def plain(v):
    if isinstance(v, (bool, int, str)): return v
    if isinstance(v, float): return float('%.7g' % v)
    if isinstance(v, bytes): return v.decode()
    return [y for x in v for y in (plain(x) if hasattr(x, '__len__') else [plain(x)])]
def attributes(d, skip=()):
    r = {}
    for a in d.attributes:
        if a.name.startswith('.') or a.name in skip: continue
        r[a.name] = [a.domain, a.data_type, [plain(getattr(x, READ[a.data_type])) for x in a.data]]
    return r
def dump(g, depth=0):
    r = {}
    if g.mesh is not None and len(g.mesh.vertices):
        m = g.mesh; r['mesh'] = {'edges': [list(e.vertices) for e in m.edges], 'faces': [list(p.vertices) for p in m.polygons], 'attributes': attributes(m), 'materials': [x and x.name for x in m.materials]}
    if g.curves is not None and len(g.curves.curves): r['curves'] = {'lengths': [c.points_length for c in g.curves.curves], 'attributes': attributes(g.curves)}
    if g.pointcloud is not None and len(g.pointcloud.points): r['points'] = {'attributes': attributes(g.pointcloud)}
    i = g.instances_pointcloud()
    if i is not None and len(i.points): r['instances'] = {'attributes': attributes(i, ('position',)), 'references': [dump(x, depth + 1) if isinstance(x, bpy.types.GeometrySet) else x.name if x else None for x in g.instance_references()]}
    if g.volume is not None: r['volume'] = sorted(x.name for x in g.volume.grids)
    return r
