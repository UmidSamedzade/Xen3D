"""One small tree for every node, setting and menu item. Blender lists the trees (it knows which sockets take fields) and answers them; Xen3D answers the
same list; `check.py` compares. blender -b --python auto.py -- spec.json out.json [filter] ; python auto.py spec.json out.json [filter]"""
import sys, os, re, json, itertools, traceback
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy
from kit import *

BLENDER = not hasattr(bpy, '_geo'); ARGS = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else sys.argv[1:]
# What cannot be answered without a screen, a sound card or files.
SKIP = {'GeometryNodeViewer', 'NodeFrame', 'NodeReroute', 'NodeGroupInput', 'NodeGroupOutput', 'GeometryNodeGroup', 'NodeEvaluateClosure', 'NodeClosureInput', 'NodeClosureOutput', 'GeometryNodeXPBDSolver', 'GeometryNodeBake', 'GeometryNodeCustomGroup'}
SKIP_PARTS = ('Import', 'Gizmo', 'Tool', 'Repeat', 'Foreach', 'Simulation', 'GreasePencil', 'Sound', 'Layer', 'Viewport', 'SelfObject', 'ActiveCamera', 'CollectionInfo', 'CollectionChildren', 'ObjectInfo', 'CameraInfo', 'BoneInfo', 'Warning', 'EnableOutput', 'Bundle', 'Closure')
KIND = {'VALUE': 'FLOAT', 'INT': 'INT', 'BOOLEAN': 'BOOLEAN', 'VECTOR': 'FLOAT_VECTOR', 'RGBA': 'FLOAT_COLOR', 'ROTATION': 'QUATERNION', 'MATRIX': 'FLOAT4X4'}
# Settings that only change how a node looks, and those that mean something else than a mode.
QUIET = {'name', 'label', 'width', 'height', 'hide', 'mute', 'location', 'location_absolute', 'use_custom_color', 'color', 'color_tag', 'show_options', 'show_preview', 'show_texture', 'select', 'parent', 'warning_propagation', 'use_legacy_normal', 'bl_icon', 'bl_static_type', 'bl_idname', 'bl_label', 'bl_description', 'bl_width_default', 'bl_width_min', 'bl_width_max', 'bl_height_default', 'bl_height_min', 'bl_height_max', 'dimensions', 'type', 'inputs', 'outputs', 'internal_links', 'rna_type'}


def settings(n):
    e = []
    for p in n.bl_rna.properties:
        if p.identifier in QUIET or p.is_readonly or p.identifier.startswith('active_') or p.type not in ('ENUM', 'BOOLEAN'): continue
        if p.type == 'BOOLEAN': e.append((p.identifier, [False, True])); continue
        if p.is_enum_flag: e.append((p.identifier, [[x.identifier] for x in p.enum_items] + [[x.identifier for x in p.enum_items]])); continue
        v = []
        for x in [x.identifier for x in p.enum_items]:
            try: setattr(n, p.identifier, x); v.append(x)
            except Exception: pass
        if v: e.append((p.identifier, v))
    return e


def menu_items(i):
    try: i.default_value = '\0'
    except TypeError as x: return re.findall(r"'([^']*)'", str(x).split('not found in (')[1])
    return []


def spec(only):
    """[idname, settings, {input: [how, ...]}, [outputs]]: how is 'field' (a random value for each element), 'geo' or a menu item."""
    out = []; g = bpy.data.node_groups.new('S', 'GeometryNodeTree'); names = sorted(x for x in dir(bpy.types) if x.startswith(('GeometryNode', 'FunctionNode', 'ShaderNode', 'NodeCombine', 'NodeSeparate')) and x not in SKIP and not any(s in x for s in SKIP_PARTS))
    for name in names:
        if only and only not in name: continue
        try: n = g.nodes.new(name)
        except Exception: continue
        s = settings(n); total = 1
        for _, v in s: total *= len(v)
        combos = list(itertools.product(*[v for _, v in s])) if total <= 160 else [tuple(v[0] if j != i else x for j, (_, v) in enumerate(s)) for i, (_, w) in enumerate(s) for x in w]
        seen = set()
        for c in combos:
            q = g.nodes.new(name); st = dict(zip([k for k, _ in s], c)); ok = True
            for k, v in st.items():
                try: setattr(q, k, set(v) if isinstance(v, list) else v)
                except Exception: ok = False
            if not ok: g.nodes.remove(q); continue
            ins = {}; menus = {}; singles = []
            for i in q.inputs:
                if not i.enabled or i.is_inactive or i.type == 'CUSTOM': continue
                if i.type == 'GEOMETRY': ins[i.identifier] = 'geo'
                elif i.type == 'MENU': menus[i.identifier] = menu_items(i)
                elif i.type in KIND: singles += [i.identifier] if i.display_shape == 'LINE' else []; how = {'CIRCLE': 'field', 'DIAMOND': 'field', 'VOLUME_GRID': 'grid', 'LIST': 'list'}.get(i.display_shape); ins.update({i.identifier: how} if how else {})
            outs = {o.identifier: o.display_shape for o in q.outputs if o.enabled and not o.is_inactive and o.type != 'CUSTOM'}; g.nodes.remove(q)
            mv = list(menus.values()); many = 1
            for v in mv: many *= len(v)
            for m in (list(itertools.product(*mv)) if many <= 40 else [tuple(v[0] if j != i else w for j, v in enumerate(mv)) for i, vs in enumerate(mv) for w in vs]) if menus else [()]:
                x = [name, st, {**ins, **dict(zip(menus, m))}, outs, sorted(menus), singles]; key = json.dumps(x, sort_keys=True)
                if key not in seen: seen.add(key); out.append(x)
        g.nodes.remove(n)
    bpy.data.node_groups.remove(g); return out


def source(t, kind, seed):
    r = lambda k, s, a, b: t.rnd(k, s, **{'Min': (a,) * 3, 'Max': (b,) * 3} if k == 'FLOAT_VECTOR' else {'Min': a, 'Max': b})
    if kind == 'VALUE': return r('FLOAT', seed, -0.3, 1.7)
    if kind == 'INT': return r('INT', seed, -2, 5)
    if kind == 'BOOLEAN': return t.rnd('BOOLEAN', seed)
    if kind == 'VECTOR': return r('FLOAT_VECTOR', seed, -1.4, 1.6)
    if kind == 'RGBA': return t('FunctionNodeCombineColor', None, Red=r('FLOAT', seed, 0, 1), Green=r('FLOAT', seed + 1, 0, 1), Blue=r('FLOAT', seed + 2, 0, 1), Alpha=r('FLOAT', seed + 3, 0, 1))
    if kind == 'ROTATION': return t('FunctionNodeEulerToRotation', None, Euler=r('FLOAT_VECTOR', seed, -3, 3))
    return t('FunctionNodeCombineTransform', None, Translation=r('FLOAT_VECTOR', seed, -2, 2), Rotation=t('FunctionNodeEulerToRotation', None, Euler=r('FLOAT_VECTOR', seed + 1, -3, 3)), Scale=r('FLOAT_VECTOR', seed + 2, 0.4, 2))


ITEM = {'VALUE': 'FLOAT', 'INT': 'INT', 'BOOLEAN': 'BOOLEAN', 'VECTOR': 'VECTOR', 'RGBA': 'RGBA', 'ROTATION': 'ROTATION', 'MATRIX': 'MATRIX'}
def list_source(t, kind, seed, count=6):
    n = t.g.nodes.new('GeometryNodeFieldToList'); n.list_items.clear(); n.list_items.new(ITEM[kind], 'A'); n.inputs[0].default_value = count; t.g.links.new(next(o for o in source(t, kind, seed).outputs if o.enabled), n.inputs[1]); return n.outputs[0]
def grid_source(t, kind, name=''):
    box = t('GeometryNodeMeshCube', None, Size=(1.5, 1.2, 1)); d = t('GeometryNodeMeshToSDFGrid', None, Mesh=box, Voxel_Size=0.2) if 'SDF' in name else t('GeometryNodeMeshToDensityGrid', None, Mesh=box, Density=1.0, Voxel_Size=0.2, Gradient_Width=0.3)
    return t('GeometryNodeGridGradient', None, Grid=d) if kind == 'VECTOR' else t('ShaderNodeMath', {'operation': 'MULTIPLY'}, Value=d, Value_001=4.0) if kind == 'INT' else d


def decorate(t, g, kinds=(('p', 'FLOAT', 'POINT'), ('pi', 'INT', 'POINT'), ('pb', 'BOOLEAN', 'POINT'), ('pv', 'FLOAT_VECTOR', 'POINT'), ('e', 'FLOAT', 'EDGE'), ('f', 'INT', 'FACE'), ('fb', 'BOOLEAN', 'FACE'), ('c', 'FLOAT_VECTOR', 'CORNER'))):
    for i, (n, k, d) in enumerate(kinds): g = t.store(g, n, t.rnd(k, 40 + i, **({'Min': -3, 'Max': 9} if k == 'INT' else {})), k, d)
    return g


GEOMETRY = {'Points': 'points', 'Instances': 'instances', 'Curve': 'curves', 'Curves': 'curves', 'Guide Curves': 'curves', 'Profile Curve': 'profile', 'Mesh': 'mesh', 'Mesh 1': 'mesh', 'Mesh 2': 'mesh2', 'Volume': 'volume', 'Instance': 'mesh2', 'Target': 'mesh', 'Target Geometry': 'mesh'}
def geometry(t, what):
    if what == 'mesh':
        m = t('GeometryNodeMeshCube', None, Size=(2, 1.5, 1), Vertices_X=3, Vertices_Y=3, Vertices_Z=2); return decorate(t, t('GeometryNodeSetPosition', None, Geometry=m, Offset=t.rnd('FLOAT_VECTOR', 3, Min=(-0.1,) * 3, Max=(0.1,) * 3)))
    if what == 'grid': return decorate(t, t('GeometryNodeSetPosition', None, Geometry=t.grid(4, 3), Offset=t.rnd('FLOAT_VECTOR', 3, Min=(-0.1,) * 3, Max=(0.1,) * 3)))
    if what == 'mesh2': return t('GeometryNodeMeshIcoSphere', None, Radius=0.7, Subdivisions=1)
    if what == 'points': return decorate(t, t.points(12), (('p', 'FLOAT', 'POINT'), ('pi', 'INT', 'POINT'), ('pv', 'FLOAT_VECTOR', 'POINT')))
    if what in ('bezier', 'nurbs', 'catmull'):
        c = t('GeometryNodeSetSplineResolution', None, Geometry=t('GeometryNodeCurveSplineType', {'spline_type': {'bezier': 'BEZIER', 'nurbs': 'NURBS', 'catmull': 'CATMULL_ROM'}[what]}, Curve=geometry(t, 'curves')), Resolution=4)
        return t('GeometryNodeCurveSetHandles', {'handle_type': 'AUTO', 'mode': {'LEFT', 'RIGHT'}}, Curve=c) if what == 'bezier' else c
    if what == 'curves':
        # Points of two paths, so that this needs no curve primitive.
        a = t.points(11, t.rnd('FLOAT_VECTOR', 5, Min=(-1,) * 3, Max=(1,) * 3)); c = t('GeometryNodePointsToCurves', None, Points=a, Curve_Group_ID=t('FunctionNodeCompare', {'data_type': 'INT', 'operation': 'GREATER_THAN'}, A=t.index(), B=4), Weight=t.index())
        c = t('GeometryNodeSetSplineCyclic', None, Geometry=c, Cyclic=t.index()); return decorate(t, c, (('p', 'FLOAT', 'POINT'), ('pi', 'INT', 'POINT'), ('pv', 'FLOAT_VECTOR', 'POINT'), ('u', 'FLOAT', 'CURVE'), ('ui', 'INT', 'CURVE')))
    if what == 'profile': return t('GeometryNodeCurvePrimitiveCircle', None, Resolution=5, Radius=0.1)
    if what == 'instances':
        i = t('GeometryNodeInstanceOnPoints', None, Points=t.points(5), Instance=geometry(t, 'mesh2'), Rotation=source(t, 'ROTATION', 21), Scale=t.rnd('FLOAT_VECTOR', 22, Min=(0.2,) * 3)); return decorate(t, i, (('p', 'FLOAT', 'INSTANCE'), ('pi', 'INT', 'INSTANCE')))
    if what == 'volume': return t('GeometryNodeVolumeCube', None, Density=1.0, Resolution_X=8, Resolution_Y=9, Resolution_Z=7)
    raise KeyError(what)


def variants(idname, inputs, singles=()):
    v = kinds(idname, inputs); return v + [v[0] + '#'] if singles else v
def kinds(idname, inputs):
    """Kinds of geometry to give the general inputs."""
    if any(k == 'Geometry' and v == 'geo' for k, v in inputs.items()): return ['mesh', 'grid', 'curves', 'points', 'instances']
    if any(k in ('Curve', 'Curves', 'Guide Curves') and v == 'geo' for k, v in inputs.items()): return ['curves', 'bezier', 'nurbs', 'catmull']
    if 'geo' in inputs.values(): return ['mesh', 'grid'] if any(k == 'Mesh' and v == 'geo' for k, v in inputs.items()) else ['mesh']
    return ['mesh', 'curves'] + (['bezier', 'nurbs', 'catmull'] if 'Spline' in idname or 'Curve' in idname or 'Input' in idname else []) if idname.startswith('GeometryNode') and 'Primitive' not in idname and 'MeshC' not in idname else ['mesh']


def other(i):
    """Another value than the socket's own."""
    v = i.default_value
    if i.type == 'VALUE': return v * 0.8 + 0.11
    if i.type == 'INT': return v + 2 if v < 8 else v // 2 + 1
    if i.type == 'BOOLEAN': return not v
    if i.type == 'VECTOR': return [x * 0.9 + d for x, d in zip(v, (0.13, -0.21, 0.32))]
    if i.type == 'RGBA': return [0.3, 0.6, 0.2, 0.7]
    if i.type == 'ROTATION': return (0.3, 0.5, -0.2)


def build(x, var):
    name, st, ins, outs, menus, singles = x; more = var.endswith('#'); var = var.rstrip('#'); t = Tree(name); n = t.g.nodes.new(name)
    for k, v in st.items(): setattr(n, k, set(v) if isinstance(v, list) else v)
    seed = 100
    for i in n.inputs:
        how = ins.get(i.identifier)
        if how is None:
            if more and i.identifier in singles and i.type != 'MATRIX': i.default_value = other(i)
            continue
        if i.identifier in menus: i.default_value = how; continue
        if how == 'grid': t.set(n, i.identifier, grid_source(t, i.type, name + i.name)); continue
        if how == 'list': t.set(n, i.identifier, list_source(t, i.type, 200)); continue
        if how == 'geo': t.set(n, i.identifier, geometry(t, var if i.name in ('Curve', 'Curves', 'Guide Curves') or i.name == 'Mesh' and var == 'grid' else GEOMETRY.get(i.name, var))); continue
        if i.hide_value and i.type == 'VECTOR': continue
        seed += 7; t.set(n, i.identifier, source(t, i.type, seed))
    geos = [o for o in n.outputs if o.identifier in outs and o.type == 'GEOMETRY']; g = None
    if geos: g = geos[0] if len(geos) == 1 else t('GeometryNodeJoinGeometry', None, Geometry=[*geos])
    base_ = g if g is not None else geometry(t, var); bases = [('', 'POINT')]
    for o in n.outputs:
        shape = outs.get(o.identifier)
        if shape == 'VOLUME_GRID' and o.type in KIND:
            j = t('GeometryNodeGridToPoints', {'data_type': KIND[o.type].replace('FLOAT_VECTOR', 'VECTOR')}, Grid=o); q = j.outputs[0]
            for z in j.outputs[1:]:
                if z.enabled: q = t.store(q, 'out ' + o.identifier + ' ' + z.name, z, KIND[z.type])
            base_ = q; f = t('GeometryNodeGridInfo', {'data_type': KIND[o.type].replace('FLOAT_VECTOR', 'VECTOR')}, Grid=o); base_ = t.store(base_, 'out ' + o.identifier + ' background', f.outputs['Background Value'], KIND[o.type]); base_ = t.store(base_, 'out ' + o.identifier + ' transform', f.outputs['Transform'], 'FLOAT4X4'); continue
        if shape == 'LIST' and o.type in ITEM or shape == 'LIST' and o.type == 'STRING':
            z = t('GeometryNodeListGetItem', {'socket_type': {**ITEM, 'STRING': 'STRING'}[o.type]}, List=o, Index=t.index()).outputs[0]; base_ = t.store(base_, 'out ' + o.identifier + ' length', t('GeometryNodeListLength', {'data_type': {**ITEM, 'STRING': 'STRING'}[o.type]}, List=o), 'INT')
            base_ = t.store(base_, 'out ' + o.identifier, t('FunctionNodeStringLength', None, String=z), 'INT') if o.type == 'STRING' else t.store(base_, 'out ' + o.identifier, z, KIND[o.type]); continue
        if o.identifier in outs and o.type in KIND:
            for sfx, dom in ((('', 'POINT'), ('@f', 'FACE')) if var in ('mesh', 'grid') and g is None else (('', 'INSTANCE'),) if var == 'instances' and g is not None else (('', 'POINT'),)): base_ = t.store(base_, 'out ' + o.identifier + sfx, o, KIND[o.type], dom)
        if o.identifier in outs and o.type in ('STRING',): base_ = t.store(base_, 'out ' + o.identifier, t('FunctionNodeStringLength', None, String=o), 'INT')
    return t.finish(base_)


def answer(cases):
    r = {}
    for x in cases:
        for var in variants(x[0], x[2], x[5]):
            key = json.dumps([x[0], x[1], {k: x[2][k] for k in x[4]}, var], sort_keys=True); o = None
            if BLENDER is False: open(ARGS[1] + '.now', 'w').write(key)
            try: t = build(x, var); o = base(); r[key] = run(t, o)
            except BaseException as e:
                r[key] = {'error': f'{type(e).__name__}: {e}'[:300]}
                if '-v' in ARGS: traceback.print_exc()
            for o in list(bpy.data.objects): bpy.data.objects.remove(o)
            for g in list(bpy.data.node_groups): bpy.data.node_groups.remove(g)
            for m in list(bpy.data.meshes): bpy.data.meshes.remove(m)
    return r


def split(path, res, only, jobs=3):
    """Xen3D's answers by several processes; one that dies says at which tree and goes on after it."""
    import subprocess; names = sorted({x[0] for x in json.load(open(path)) if not only or any(o in x[0] for o in only.split(','))}); r = {}; todo = [names[i::jobs * 8] for i in range(jobs * 8)]; busy = []
    while todo or busy:
        while todo and len(busy) < jobs:
            l = todo.pop(); 
            if l: f = f'{res}.{len(todo)}.{len(l)}'; busy.append((l, f, subprocess.Popen([sys.executable, __file__, path, f, ','.join('=' + n for n in l), '-one'], stderr=subprocess.PIPE, text=True)))
        l, f, p = busy.pop(0); err = p.communicate()[1]
        if p.returncode == 0: r.update(json.load(open(f)))
        else:
            at = open(f + '.now').read(); r[at] = {'error': 'crash: ' + ' '.join(x for x in err.split('\n') if 'panicked' in x or 'overflow' in x or 'index' in x)[:300]}; n = json.loads(at)[0]
            if len(l) > 1: todo += [[x] for x in l if x != n]
        for x in (f, f + '.now'):
            if os.path.exists(x): os.remove(x)
    json.dump(r, open(res, 'w'))


if __name__ == '__main__':
    path, res = ARGS[0], ARGS[1]; only = next((a for a in ARGS[2:] if not a.startswith('-')), None)
    if not BLENDER and '-one' not in ARGS: split(path, res, only); sys.exit()
    if BLENDER and not os.path.exists(path): json.dump(spec(None), open(path, 'w'))
    cases = [x for x in json.load(open(path)) if not only or any(o[1:] == x[0] if o[0] == '=' else o in x[0] for o in only.split(','))]
    json.dump(answer(cases), open(res, 'w')); print(len(cases), 'cases')
