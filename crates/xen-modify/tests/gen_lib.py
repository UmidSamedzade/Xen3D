"""Shared by the fixture makers: runs one Blender modifier and stores input, settings and result as JSON.
Run: blender -b --factory-startup --python gen_<set>.py -- [name filter]"""
import bpy, bmesh, json, math, os, sys
import numpy as np
from mathutils import Vector, Matrix

HERE = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
FILTER = args[0] if args else ''
OUT = args[1] if len(args) > 1 else os.path.join(HERE, 'fixtures')
PRIVATE = os.path.join(HERE, '..', '..', '..', 'private', 'modify')       # results on shapes that are not ours to publish
os.makedirs(OUT, exist_ok=True); os.makedirs(PRIVATE, exist_ok=True)

def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def nums(a, k=7):
    return [float('%.*g' % (k, x)) for x in a]

SKIP = {'position', '.corner_vert', '.corner_edge', '.edge_verts', '.select_vert', '.select_edge', '.select_poly', '.uv_select_vert', '.uv_select_edge', '.uv_select_face', 'custom_normal'}
def dump(me, normals=False):
    v = np.empty(len(me.vertices) * 3, 'f'); me.vertices.foreach_get('co', v)
    d = {'v': nums(v, 9), 'e': [i for e in me.edges for i in e.vertices], 'f': [list(p.vertices) for p in me.polygons], 'attrs': {}, 'uv': [u.name for u in me.uv_layers]}
    for a in me.attributes:
        if a.name in SKIP or a.name.startswith('.'): continue
        t = a.data_type
        if t in ('FLOAT', 'INT', 'BOOLEAN'): x = [y.value for y in a.data]; x = nums(x) if t == 'FLOAT' else [int(q) for q in x]
        elif t in ('FLOAT2', 'FLOAT_VECTOR'): x = nums([q for y in a.data for q in y.vector])
        elif t in ('FLOAT_COLOR', 'BYTE_COLOR'): x = nums([q for y in a.data for q in y.color])
        else: continue
        d['attrs'][a.name] = [a.domain, t, x]
    if normals or me.has_custom_normals: d['cn'] = nums([q for n in me.corner_normals for q in n.vector]); d['custom'] = me.has_custom_normals
    return d

def groups(o, d, me=None):
    me = me or o.data
    if o.vertex_groups:
        d['groups'] = [g.name for g in o.vertex_groups]
        d['weights'] = [[v.index, g.group, float('%.7g' % g.weight)] for v in me.vertices for g in v.groups]

def case(name, make, kind, props=None, others=(), prep=None, normals=False, custom=None, save_input_normals=False, extra=None):
    """make() -> object; others: functions making objects, named in props as '@0', '@1' ...; prep(o, modifier, dg) for bind operators."""
    if FILTER and not any(x in name for x in FILTER.split(',')): return
    clear(); o = make(); ob = [f() for f in others]; bpy.context.view_layer.update()
    m = o.modifiers.new('m', kind); p = dict(props or {})
    for k, v in p.items():
        if isinstance(v, str) and v.startswith('@'): v = ob[int(v[1:])]
        if isinstance(v, list) and v and isinstance(v[0], str): v = set(v)
        if k == 'custom_profile': continue
        if k == 'width_pct' : m.offset_type = 'PERCENT'
        setattr(m, k, v)
    if custom: custom(o, m)
    if prep: prep(o, m, ob)
    dg = bpy.context.evaluated_depsgraph_get(); dg.update(); ev = o.evaluated_get(dg); r = ev.to_mesh()
    inp = dump(o.data, save_input_normals or o.data.has_custom_normals); groups(o, inp); inp['matrix'] = nums([x for q in o.matrix_world for x in q], 9)
    res = dump(r, normals); groups(o, res, r)
    c = {'name': name, 'kind': kind, 'props': p, 'input': inp, 'others': [], 'out': res}
    for b in ob:
        if b.type == 'MESH':
            x = dump(b.evaluated_get(dg).data, True); groups(b, x)
        else: x = {'v': [], 'e': [], 'f': [], 'attrs': {}, 'uv': []}
        x['matrix'] = nums([q for r_ in b.matrix_world for q in r_], 9)
        if b.type == 'CURVE': x['splines'] = [{'kind': s.type, 'cyclic': s.use_cyclic_u, 'order': s.order_u, 'endpoint': s.use_endpoint_u, 'resolution': s.resolution_u, 'points': [nums([*q.co, *q.handle_left, *q.handle_right, 1, q.radius, q.tilt]) for q in s.bezier_points] if s.type == 'BEZIER' else [nums([*q.co[:3], 0, 0, 0, 0, 0, 0, q.co[3], q.radius, q.tilt]) for q in s.points]} for s in b.data.splines]
        if b.type == 'CAMERA': x['camera'] = dict(type=b.data.type, lens=b.data.lens, sensor_width=b.data.sensor_width, ortho_scale=b.data.ortho_scale, shift_x=b.data.shift_x, shift_y=b.data.shift_y)
        c['others'].append(x)
    if extra: c.update(extra(o, m, ob))
    json.dump(c, open(os.path.join(PRIVATE if 'monkey' in name else OUT, name + '.json'), 'w'), separators=(',', ':'))
    print('CASE', name, len(r.vertices), len(r.edges), len(r.polygons), flush=True)

# ---- shapes
def obj(verts, faces, edges=(), name='o'):
    me = bpy.data.meshes.new(name); me.from_pydata([tuple(v) for v in verts], list(edges), [tuple(f) for f in faces]); me.update()
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.objects.active = o; return o
def from_bm(fn):
    def f():
        bm = bmesh.new(); fn(bm); me = bpy.data.meshes.new('o'); bm.normal_update(); bm.to_mesh(me); bm.free()
        o = bpy.data.objects.new('o', me); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.objects.active = o; return o
    return f
def op(f, **k):
    def g(): f(**k); return bpy.context.object
    return g
def cube(size=2, scale=(1, 1, 1)):
    def f():
        bpy.ops.mesh.primitive_cube_add(size=size); o = bpy.context.object; o.data.transform(Matrix.Diagonal((*scale, 1))); return o
    return f
def prism(poly, z0=0.0, z1=1.0):
    n = len(poly)
    return lambda: obj([(x, y, z0) for x, y in poly] + [(x, y, z1) for x, y in poly], [tuple(range(n))[::-1], tuple(range(n, 2 * n))] + [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)])
def boolean(a, b, how='DIFFERENCE', clean=True):
    def f():
        x = a(); y = b(); m = x.modifiers.new('b', 'BOOLEAN'); m.object = y; m.operation = how; m.solver = 'EXACT'
        bpy.context.view_layer.objects.active = x; bpy.ops.object.modifier_apply(modifier='b'); bpy.data.objects.remove(y)
        if clean:
            bm = bmesh.new(); bm.from_mesh(x.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5); bmesh.ops.dissolve_limit(bm, angle_limit=.007, verts=bm.verts, edges=bm.edges, delimit={'MATERIAL'}); bm.to_mesh(x.data); bm.free()
        return x
    return f
def moved(f, m):
    def g(): o = f(); o.data.transform(m); return o
    return g
def cyl(r=.5, d=3, n=32, rot=None, loc=(0, 0, 0)):
    def f():
        bpy.ops.mesh.primitive_cylinder_add(radius=r, depth=d, vertices=n); o = bpy.context.object
        o.data.transform(Matrix.Translation(loc) @ (Matrix.Rotation(rot[0], 4, rot[1]) if rot else Matrix())); return o
    return f
def box(x0, x1, y0, y1, z0, z1):
    return lambda: obj([(x, y, z) for z in (z0, z1) for x, y in ((x0, y0), (x1, y0), (x1, y1), (x0, y1))], [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)])
def edgeattr(make, name, fn, kind='FLOAT', domain='EDGE'):
    """fn(a, b) -> value from the end points (or the vertex)."""
    def f():
        o = make(); me = o.data; a = me.attributes.new(name, kind, domain)
        for i in range(len(a.data)):
            a.data[i].value = fn(*[me.vertices[j].co for j in me.edges[i].vertices]) if domain == 'EDGE' else fn(me.vertices[i].co)
        return o
    return f
def grouped(make, fn, name='g'):
    def f():
        o = make(); g = o.vertex_groups.new(name=name)
        for v in o.data.vertices:
            w = fn(v.co)
            if w is not None: g.add([v.index], w, 'REPLACE')
        return o
    return f
def suzanne():
    bpy.ops.mesh.primitive_monkey_add(); return bpy.context.object
def smooth(make):
    def f(): o = make(); o.data.shade_smooth(); return o
    return f
def mats(make, fn, n=3):
    def f():
        o = make()
        for i in range(n): o.data.materials.append(bpy.data.materials.new('m%d' % i))
        for p in o.data.polygons: p.material_index = fn(p)
        return o
    return f
def bumpy(n=8, amp=.2, size=2):
    def f():
        bpy.ops.mesh.primitive_grid_add(x_subdivisions=n, y_subdivisions=n, size=size); o = bpy.context.object
        for v in o.data.vertices: v.co.z = amp * (math.sin(v.co.x * 3.1) * math.cos(v.co.y * 2.3) + .3 * v.co.x * v.co.y)
        return o
    return f
def main(run):
    run(); print('DONE', flush=True)
