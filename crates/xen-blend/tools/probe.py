"""Measures where Blender keeps each public property: sets it through Python, looks at which bytes of its struct change, and names them with
the struct table every .blend file carries. Writes src/map.json. No Blender source is involved.
Run: blender -b --factory-startup --python tools/probe.py -- schema-folder src/map.json"""
import bpy, ctypes, json, math, os, struct, sys, tempfile
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blenddna import Blend
SCHEMA, OUT = sys.argv[sys.argv.index('--') + 1:][:2]
load = lambda n: json.load(open(os.path.join(SCHEMA, n + '.json')))
sc = bpy.context.scene; D = bpy.data

# --- one of everything
def obj(name, data): o = D.objects.new(name, data); sc.collection.objects.link(o); return o
def mesh(n):
    me = D.meshes.new(n); me.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2)])
    for u in ('xq7', 'xq8a'): me.uv_layers.new(name=u)
    return me
arm = D.armatures.new('PArm'); ao = obj('PArmOb', arm); bpy.context.view_layer.objects.active = ao; bpy.ops.object.mode_set(mode='EDIT')
for n in ('A', 'B'): e = arm.edit_bones.new(n); e.head = (0, 0, 0); e.tail = (0, 0, 1)
bpy.ops.object.mode_set(mode='OBJECT')
tex = D.textures.new('PTex', 'CLOUDS')
IDS = {'Object': [obj('PTgt', mesh('PTgtM')), ao, obj('PCurveOb', D.curves.new('PCrv', 'CURVE')), obj('PCam', D.cameras.new('PCam')), obj('PLight', D.lights.new('PL', 'POINT')), obj('PEmpty', None), obj('PLat', D.lattices.new('PLat'))],
    'Material': [D.materials.new('PMat')], 'Image': [D.images.new('PImg', 4, 4)], 'Texture': [tex], 'Collection': [D.collections.new('PCol')], 'World': [D.worlds.new('PWorld')], 'Text': [D.texts.new('PText')],
    'NodeTree': [D.node_groups.new('PGeo', 'GeometryNodeTree'), D.node_groups.new('PSh', 'ShaderNodeTree'), D.node_groups.new('PCo', 'CompositorNodeTree')], 'Action': [D.actions.new('PAct')], 'Mesh': [D.meshes['PTgtM']], 'VectorFont': list(D.fonts), 'Camera': [D.cameras['PCam']], 'Light': [D.lights['PL']]}
sc.collection.children.link(IDS['Collection'][0])
for i in (*IDS['Material'], *IDS['NodeTree']): i.use_fake_user = True
mods, cons = {}, {}
for k in load('modifiers'):
    for d in (mesh('m_' + k), D.curves.new('c_' + k, 'CURVE'), D.volumes.new('v_' + k)):
        try: mods[k] = obj('MOD_' + k, d).modifiers.new('x', k)
        except Exception: mods[k] = None
        if mods[k]:
            mods[k].show_viewport = mods[k].show_render = False  # Nothing here is meant to be evaluated.
            if d.id_type == 'MESH': [mods[k].id_data.vertex_groups.new(name=g) for g in ('xq7', 'xq8a')]
            break
for k in load('constraints'):
    # Pose constraints offer more settings than object ones.
    c = ao.pose.bones['A'].constraints.new(k) if k in ('IK', 'SPLINE_IK', 'ARMATURE', 'PIVOT', 'ACTION') else obj('CON_' + k, None).constraints.new(k)
    c.name = 'CON_' + k; cons[k] = c
attrs = mesh('PAttr'); obj('PAttrOb', attrs)
for k in bpy.types.Attribute.bl_rna.properties['data_type'].enum_items:
    try: attrs.attributes.new('T_' + k.identifier, k.identifier, 'POINT')
    except Exception as e: print('no attribute', k.identifier, e)
for k in bpy.types.Attribute.bl_rna.properties['domain'].enum_items:
    try: attrs.attributes.new('D_' + k.identifier, 'FLOAT', k.identifier)
    except Exception as e: print('no domain', k.identifier, e)
TREE = {'shader_nodes': IDS['Material'][0].node_tree, 'geometry_nodes': IDS['NodeTree'][0], 'compositor_nodes': IDS['NodeTree'][2]}; trees = {}
for table, tree in TREE.items():
    trees[table] = {}
    for k in load(table):
        try: n = tree.nodes.new(k); n.name = 'NODE_' + k; trees[table][k] = n.name
        except Exception as e: print('no node', k, e)
path = os.path.join(tempfile.mkdtemp(), 'probe.blend'); bpy.ops.wm.save_as_mainfile(filepath=path, compress=False, copy=True)
B = Blend(open(path, 'rb').read())

# --- which struct each datablock's private storage is, from the saved file
def cstr(b): return b.split(b'\0')[0].decode('utf8', 'replace')
by_old = {b[2]: b for b in B.blocks}
def leaf(st, p): return next(l for l in B.leaves(st) if l[0] == p)
def fget(st, off, p): l = leaf(st, p); return B.data[off + l[4]:off + l[4] + l[5]]
storage, con_struct, mod_struct = {}, {}, {}
for code, sdna, old, off, ln, nr in B.blocks:
    st = B.structs[sdna][0]
    if st == 'bNode':
        s = by_old.get(struct.unpack('<Q', fget(st, off, 'storage'))[0])
        if s: storage[cstr(fget(st, off, 'name'))] = B.structs[s[1]][0]
    elif st == 'bConstraint':
        s = by_old.get(struct.unpack('<Q', fget(st, off, 'data'))[0])
        if s: con_struct[cstr(fget(st, off, 'name'))] = B.structs[s[1]][0]
    elif st == 'Object' and cstr(fget(st, off, 'id.name')).startswith('OBMOD_'):
        s = by_old.get(struct.unpack('<Q', fget(st, off, 'modifiers.first'))[0])
        if s: mod_struct[cstr(fget(st, off, 'id.name'))[6:].split('.')[0]] = B.structs[s[1]][0]

FMT = {'char': 'B', 'uchar': 'B', 'bool': 'B', 'int8_t': 'b', 'short': 'h', 'ushort': 'H', 'int': 'i', 'uint32_t': 'I', 'int64_t': 'q', 'uint64_t': 'Q', 'float': 'f', 'double': 'd'}
leaves_of = {}
def snapshot(regions):
    """{(path, index): value} for every number, pointer and text of the regions: (prefix, struct, address function)."""
    r = {}
    for prefix, st, addr in regions:
        a = addr()
        if not a: continue
        if st not in leaves_of: leaves_of[st] = [l for l in B.leaves(st) if not l[0].startswith(('id.', 'runtime')) and '_pad' not in l[0]]
        size = B.sizes[B.types.index(st)]; raw = ctypes.string_at(a, size)
        for p, t, ptr, n, off, sz in leaves_of[st]:
            if ptr: vals = struct.unpack_from('<%dQ' % n, raw, off)
            elif t in FMT: vals = struct.unpack_from('<%d%s' % (n, FMT[t]), raw, off)
            else: continue
            for i, v in enumerate(vals): r[prefix + p, i] = v
            if t in ('char', 'uchar') and not ptr and n >= 8: r[prefix + p, 'str'] = cstr(raw[off:off + n])
            if ptr: r[prefix + p, 'ptr'] = vals[0]
    return r
def diff(a, b): return {k for k in b if a.get(k) != b[k] and not (isinstance(b[k], float) and b[k] != b[k])}

def number_samples(p, integer):
    lo, hi = (p.hard_min, p.hard_max); lo, hi = max(lo, -1e6), min(hi, 1e6)
    c = [1, 2, 3, 5, 7, 0, 12, 40, 100, -1] if integer else [0.25, 0.5, 0.75, 0.125, 1.5, 2.5, 7.0, 0.01, -0.5, 30.0]
    c = [x for x in c if lo <= x <= hi]
    if len(c) < 3: c = [lo, hi, (lo + hi) / 2] if not integer else sorted({int(lo), int(hi), int(lo) + 1})
    return c[:4]
def fit(vs, raws):
    """raw = k * v + b, or None."""
    if all(abs(r - v) <= 1e-6 * max(1, abs(v)) for v, r in zip(vs, raws)): return 1, 0
    i = max(range(len(vs)), key=lambda i: abs(vs[i] - vs[0]))
    if vs[i] == vs[0]: return None
    k = (raws[i] - raws[0]) / (vs[i] - vs[0]); b = raws[0] - k * vs[0]
    if k == 0 or any(abs(r - (k * v + b)) > 1e-5 * max(1, abs(r)) for v, r in zip(vs, raws)): return None
    n = lambda x: round(x) if abs(x - round(x)) < 1e-6 * max(1, abs(x)) else x
    return n(k), n(b)
def flagged(t, f):  # (path, index), mask, inverted
    m = t ^ f; return {'mask': m, **({'inv': 1} if not (t & m) else {})} if (t & m) in (0, m) else {'mask': m, 'on': t & m}

def probe_prop(o, p, regions):
    k = p.identifier; snap = lambda: snapshot(regions); get = lambda: getattr(o, k)
    if p.type in ('FLOAT', 'INT') and not p.is_array:
        old = get(); vs, ss = [], []
        for v in number_samples(p, p.type == 'INT'):
            setattr(o, k, v); vs.append(get()); ss.append(snap())
        setattr(o, k, old)
        if len(set(vs)) < 2: return 'cannot be varied'
        best = None
        for key in set().union(*[diff(ss[0], s) for s in ss[1:]]):
            if key[1] in ('str', 'ptr') or not all(key in s for s in ss): continue
            f = fit(vs, [s[key] for s in ss])
            if f and (best is None or (f != (1, 0), key[0], key[1]) < best[0]): best = ((f != (1, 0), key[0], key[1]), key, f)
        if not best: return 'no field follows it'
        (path, i), (a, b) = best[1:]; return {'t': 'i' if p.type == 'INT' else 'f', 'f': path, **({'i': i} if i else {}), **({'k': a, 'b': b} if (a, b) != (1, 0) else {})}
    if p.type in ('FLOAT', 'INT'):
        n = p.array_length; old = [x for r in get() for x in r] if p.array_dimensions[1] else list(get())
        if p.array_dimensions[1]: return 'matrix'
        base = number_samples(p, p.type == 'INT'); vs, ss = [], []
        for j in range(3):
            v = [base[(i + j) % len(base)] if p.type == 'INT' else min(p.hard_max, max(p.hard_min, 0.1 + 0.07 * i + 0.21 * j)) for i in range(n)]
            setattr(o, k, v); vs.append(list(get())); ss.append(snap())
        setattr(o, k, old); keys = set().union(*[diff(ss[0], s) for s in ss[1:]]); a = []; used = set()
        for i in range(n):
            c = [key for key in keys if key not in used and key[1] not in ('str', 'ptr') and all(key in s and abs(s[key] - v[i]) < 1e-6 for v, s in zip(vs, ss))]
            if not c: return 'array element %d has no field' % i
            c = min(c, key=lambda x: (x[0], x[1])); used.add(c); a.append(c)
        t = 'I' if p.type == 'INT' else 'F'
        if all(x[0] == a[0][0] and x[1] == a[0][1] + i for i, x in enumerate(a)): return {'t': t, 'f': a[0][0], 'n': n, **({'i': a[0][1]} if a[0][1] else {})}
        return {'t': t, 'a': [list(x) for x in a]}
    def boolean(on, off):
        on(); t = snap(); off(); f = snap(); on(); t2 = snap()
        c = [(bin(int(t[k]) ^ int(f[k])).count('1'), k[0], k[1]) for k in diff(f, t) if k[1] not in ('str', 'ptr') and isinstance(t[k], int) and t[k] == t2.get(k)]
        if not c: return None
        _, path, i = min(c, key=lambda x: (x[0], str(x[1]))); return {'f': path, **({'i': i} if i else {}), **flagged(t[path, i], f[path, i])}
    if p.type == 'BOOLEAN' and not p.is_array:
        old = get(); r = boolean(lambda: setattr(o, k, True), lambda: setattr(o, k, False)); setattr(o, k, old)
        return {'t': 'b', **r} if r else 'no bit follows it'
    if p.type == 'BOOLEAN':
        if p.array_dimensions[1]: return 'matrix'
        n = p.array_length; old = list(get()); a = []
        for i in range(n):
            # Another element stays on, since some properties refuse to be all off.
            other = [n > 1 and j == (i + 1) % n for j in range(n)]
            r = boolean(lambda: setattr(o, k, [j == i or other[j] for j in range(n)]), lambda: setattr(o, k, other))
            if not r: return 'array element %d has no bit' % i
            a.append(r)
        setattr(o, k, old); return {'t': 'B', 'a': a}
    if p.type == 'ENUM':
        old = get(); items = [i for i in p.enum_items if i.identifier]; ss = {}
        if k in DYNAMIC: items = [Item(i) for i in DYNAMIC[k]]
        for it in items:
            try: setattr(o, k, {it.identifier} if p.is_enum_flag else it.identifier)
            except TypeError: continue
            if get() == ({it.identifier} if p.is_enum_flag else it.identifier): ss[it.identifier] = snap()
        if p.is_enum_flag:
            try: setattr(o, k, set())
            except TypeError: pass
            zero = snap()
        try: setattr(o, k, old)
        except TypeError: pass
        if len(ss) < 2 and k in POKE:
            # Its values depend on other data: write each number into the field and see what Python then calls it.
            path, i = POKE[k]; l = leaf(regions[0][1], path); f = FMT[l[1]]; a = regions[0][2]() + l[4] + i * struct.calcsize(f); keep = ctypes.string_at(a, struct.calcsize(f)); e = {}
            for it in items:
                b = struct.pack(f, it.value); ctypes.memmove(a, b, len(b)); v = o.bl_rna.properties[k].enum_items
                if snap()[path, i] == it.value and (o.path_resolve(k) in ('', it.identifier)): e[str(it.value)] = it.identifier
            ctypes.memmove(a, keep, len(keep)); return {'t': 'e', 'f': path, 'e': e, **({'i': i} if i else {})}
        if len(ss) < 2 and not p.is_enum_flag: return 'only %d of %d values can be set' % (len(ss), len(items))
        best = None; first = zero if p.is_enum_flag else next(iter(ss.values())); vals = {i.identifier: i.value for i in items}
        for key in set().union(*[diff(first, s) for s in ss.values()]):
            if key[1] == 'ptr' or not all(key in s for s in ss.values()): continue
            raw = {n: s[key] for n, s in ss.items()}
            if key[1] == 'str':
                if len(set(raw.values())) == len(raw) and not p.is_enum_flag:
                    if all(a == b for a, b in raw.items()) or best is None: best = ((-1, key[0]) if all(a == b for a, b in raw.items()) else (1, key[0]), {'t': 'e', 'f': key[0], 's': 1} if all(a == b for a, b in raw.items()) else {'t': 'e', 'f': key[0], 's': 1, 'e': {b: a for a, b in raw.items()}})
                continue
            if not all(isinstance(v, int) for v in raw.values()): continue
            if p.is_enum_flag:
                if all(v ^ first[key] for v in raw.values()): best = ((0, key[0]), {'t': 'E', 'f': key[0], **({'i': key[1]} if key[1] else {}), 'e': {n: v & ~first[key] for n, v in raw.items()}})
                continue
            mask = 0; r0 = next(iter(raw.values()))
            for v in raw.values(): mask |= v ^ r0
            if len({v & mask for v in raw.values()}) != len(raw): continue
            same = all(raw[n] == vals[n] for n in raw)
            if same: raw = {**vals, **raw}
            e = {'t': 'e', 'f': key[0], **({'i': key[1]} if key[1] else {}), 'e': {str(v if same else v & mask): n for n, v in raw.items()}}
            # A flag field also holds other settings: compare the varying bits only.
            whole = 'flag' not in key[0] and (same and len(items) > 2 or all(v & ~mask == 0 for v in raw.values()))
            if not whole: e['mask'] = mask; e['e'] = {str(v & mask): n for n, v in raw.items()}
            missing = [i.identifier for i in items if i.identifier not in raw]
            if missing: e['missing'] = missing
            if best is None or (0 if same else 0.5, key[0], key[1]) < best[0]: best = ((0 if same else 0.5, key[0], key[1]), e)
        return best[1] if best else 'no field tells its values apart'
    if p.type == 'STRING':
        old = get(); setattr(o, k, 'xq7'); s = snap(); v = get(); r = 'no text field follows it'
        if v != 'xq7': setattr(o, k, old); return 'cannot be varied'
        for key, x in s.items():
            if key[1] == 'str' and x == 'xq7': r = {'t': 's', 'f': key[0]}
        if isinstance(r, str):
            setattr(o, k, 'xq8a'); s2 = snap()
            for key in s2:
                if key[1] == 'ptr' and s2[key] and (key in diff(s, s2) or s2[key] == s[key]):
                    try:
                        if s2[key] > 0x10000 and key in diff(s, s2) and ctypes.string_at(s2[key], 5) == b'xq8a\0': r = {'t': 's', 'f': key[0]}
                    except OSError: pass
            for key in s2:  # A vertex group kept by number, from 1.
                if isinstance(r, str) and isinstance(key[1], int) and s.get(key) == 1 and s2[key] == 2 and isinstance(s2[key], int): r = {'t': 'g', 'f': key[0], **({'i': key[1]} if key[1] else {})}
        setattr(o, k, old); return r
    if p.type == 'POINTER':
        t = p.fixed_type.identifier
        if t not in IDS: return 'points to ' + t
        old = get()
        for x in IDS[t]:
            try: setattr(o, k, x)
            except Exception: continue
            if get() != x: continue
            s = snap(); a = x.as_pointer(); setattr(o, k, old)
            c = sorted(key[0] for key in s if key[1] == 'ptr' and s[key] == a)
            c2 = [y for y in c if snapshot(regions).get((y, 'ptr')) != a]
            return {'t': 'p', 'f': c2[0]} if c2 else 'no pointer follows it'
        return 'cannot be varied'
    return p.type

SKIP = {'rna_type', 'name', 'type', 'is_active', 'show_expanded', 'show_in_editmode', 'show_on_cage', 'use_pin_to_last', 'execution_time', 'persistent_uid', 'is_valid', 'is_proxy_local', 'is_override_data'}
class Item:
    def __init__(self, i): self.identifier = i; self.value = None
# Lists that Blender only makes when asked, so the type does not hold them.
DYNAMIC = {'length_unit': ['ADAPTIVE', 'KILOMETERS', 'METERS', 'CENTIMETERS', 'MILLIMETERS', 'MICROMETERS'], 'mass_unit': ['ADAPTIVE', 'TONNES', 'KILOGRAMS', 'GRAMS', 'MILLIGRAMS'], 'time_unit': ['ADAPTIVE', 'DAYS', 'HOURS', 'MINUTES', 'SECONDS', 'MILLISECONDS'],
    'temperature_unit': ['ADAPTIVE', 'KELVIN', 'CELSIUS'], 'engine': ['BLENDER_EEVEE', 'BLENDER_WORKBENCH', 'CYCLES'], 'view_transform': ['Standard', 'AgX', 'Filmic', 'Raw'], 'look': ['AgX - High Contrast', 'AgX - Punchy', 'None'], 'display_device': ['sRGB', 'Display P3'],
    'studio_light': ['paint.sl', 'rim.sl', 'outdoor.sl'], 'parent_type': ['OBJECT', 'ARMATURE', 'LATTICE', 'BONE', 'VERTEX', 'VERTEX_3']}
POKE = {'mix_mode': ('mix_mode', 0), 'layers_vgroup_select_src': ('layers_select_src', 0), 'layers_uv_select_src': ('layers_select_src', 1), 'layers_vcol_vert_select_src': ('layers_select_src', 2), 'layers_vcol_loop_select_src': ('layers_select_src', 3)}
MAP, LOG = {}, []
def probe(key, o, regions, only, skip=()):
    r = {}
    for p in list(o.bl_rna.properties):
        k = p.identifier
        if k not in only or k in SKIP and not (k == 'type' and key in ('types/Camera', 'types/View3DShading', 'types/FieldSettings', 'types/RigidBodyObject', 'types/RigidBodyConstraint', 'types/ParticleSettings', 'types/MetaElement', 'types/ViewLayer')) or k in skip or p.is_readonly or p.type == 'COLLECTION': continue
        if '-v' in sys.argv: print('probe', key, k, flush=True)
        try: e = probe_prop(o, p, regions)
        except Exception as x: e = 'failed: %s %s' % (type(x).__name__, str(x)[:120])
        if isinstance(e, str): LOG.append('%s.%s (%s): %s' % (key, k, p.type, e))
        else:
            r[k] = e
            if 'missing' in e: LOG.append('%s.%s: values %s not seen' % (key, k, e.pop('missing')))
    MAP[key] = {'struct': [x[1] for x in regions], 'props': r}
S = load('modifiers')
for k, m in mods.items():
    if m is None or k not in mod_struct: LOG.append('modifier %s could not be made' % k); continue
    probe('modifiers/' + k, m, [('', mod_struct[k], m.as_pointer)], S[k])
S = load('constraints')
at = lambda base, st, p: struct.unpack('<Q', ctypes.string_at(base + leaf(st, p)[4], 8))[0]
for k, c in cons.items():
    reg = [('', 'bConstraint', c.as_pointer)]
    if c.name in con_struct: reg.append(('data>', con_struct[c.name], lambda c=c: at(c.as_pointer(), 'bConstraint', 'data')))
    probe('constraints/' + k, c, reg, S[k])
for table, names in trees.items():
    S = load(table); tree = TREE[table]
    for k, n in names.items():
        nd = tree.nodes[n]; reg = [('', 'bNode', nd.as_pointer)]
        if n in storage: reg.append(('storage>', storage[n], lambda nd=nd: at(nd.as_pointer(), 'bNode', 'storage')))
        probe(table + '/' + k, nd, reg, S[k]['props'], ('from_color_space', 'to_color_space'))  # Blender crashes when these are changed in a loop.
        for q in S[k]['props'].values():
            if q['type'] in ('POINTER', 'COLLECTION') and 'readonly' in q and q['target'] not in ('Node',): LOG.append('%s/%s: sub-struct %s' % (table, k, q['target']))
for t in ('shader_nodes', 'geometry_nodes'):  # A lone output node cannot be switched off.
    for k, v in MAP.items():
        if k.startswith(t + '/') and 'is_active_output' in load(t)[k.split('/')[1]]['props']: v['props'].setdefault('is_active_output', MAP['shader_nodes/ShaderNodeOutputMaterial']['props'].get('is_active_output'))
S = load('types'); cam = D.cameras['PCam']; scene = [('', 'Scene', sc.as_pointer)]
whole = lambda st, o: [('', st, o.as_pointer)]
STRUCTURAL = {'camera', 'world', 'collection', 'node_tree', 'data', 'parent', 'parent_bone', 'materials', 'action', 'location', 'rotation_euler', 'rotation_quaternion', 'rotation_axis_angle', 'rotation_mode', 'scale', 'matrix_world', 'matrix_local', 'matrix_basis', 'matrix_parent_inverse',
    'delta_location', 'delta_rotation_euler', 'delta_rotation_quaternion', 'delta_scale', 'active_material', 'active_material_index', 'active_shape_key_index', 'frame_current', 'frame_float', 'frame_subframe', 'frame_current_final', 'shape_keys', 'pixels', 'dimensions', 'tag', 'use_fake_user', 'use_extra_user', 'name_full'}
crv = D.curves.new('TCrv', 'CURVE'); txt = D.curves.new('TTxt', 'FONT')
T = [('Scene', sc, scene), ('RenderSettings', sc.render, scene), ('BakeSettings', sc.render.bake, scene), ('ImageFormatSettings', sc.render.image_settings, scene), ('EEVEE', sc.eevee, scene), ('ColorManagedViewSettings', sc.view_settings, scene),
    ('ColorManagedDisplaySettings', sc.display_settings, scene), ('UnitSettings', sc.unit_settings, scene), ('SceneDisplay', sc.display, scene), ('View3DShading', sc.display.shading, scene), ('Object', IDS['Object'][0], whole('Object', IDS['Object'][0])),
    ('Mesh', D.meshes['PTgtM'], whole('Mesh', D.meshes['PTgtM'])), ('Material', IDS['Material'][0], whole('Material', IDS['Material'][0])), ('Armature', arm, whole('bArmature', arm)), ('Camera', cam, whole('Camera', cam)), ('DOF', cam.dof, whole('Camera', cam)),
    ('World', IDS['World'][0], whole('World', IDS['World'][0])), ('Curve', crv, whole('Curve', crv)), ('TextCurve', txt, whole('Curve', txt)), ('Image', IDS['Image'][0], whole('Image', IDS['Image'][0])), ('Bone', arm.bones['A'], whole('Bone', arm.bones['A'])),
    ('PoseBone', ao.pose.bones['B'], whole('bPoseChannel', ao.pose.bones['B']))]
for t in ('POINT', 'SUN', 'SPOT', 'AREA'): l = D.lights.new('T' + t, t); T.append(('Light_' + t, l, whole('Light' if 'Light' in B.by_name else 'Lamp', l)))
for k, o, reg in T: probe('types/' + k, o, reg, S[k], STRUCTURAL - ({'dimensions'} if 'Curve' in k else set()))
imp = MAP['types/UnitSettings']['props']; sc.unit_settings.system = 'IMPERIAL'; us = sc.unit_settings
for k, ids in (('length_unit', ('MILES', 'FEET', 'INCHES', 'THOU')), ('mass_unit', ('CENTUM_WEIGHTS', 'STONES', 'POUNDS', 'OUNCES')), ('temperature_unit', ('FAHRENHEIT',))):
    for i in ids: setattr(us, k, i); imp[k].setdefault('imperial', {})[str(snapshot(scene)[imp[k]['f'], 0])] = i
c3 = D.curves.new('TCrv3', 'CURVE'); c3.dimensions = '3D'
for k in ('types/Curve', 'types/TextCurve'): MAP[k]['props'].pop('fill_mode')  # Its names depend on the dimensions.
for dim in ('2D', '3D'):
    c3.dimensions = dim; e = {}
    for i in ('FULL', 'NONE', 'FRONT', 'BACK', 'BOTH', 'HALF'):
        try: c3.fill_mode = i; e[str(snapshot(whole('Curve', c3))['flag', 0] & 6)] = c3.fill_mode
        except TypeError: pass
    MAP['parts/Fill' + dim] = {'struct': ['Curve'], 'props': {'fill_mode': {'t': 'e', 'f': 'flag', 'mask': 6, 'e': e}}}; print('FILL', dim, e)
# Parts of datablocks, for their enum numbers and flags.
class Every:
    def __contains__(self, k): return True
ramp = IDS['Material'][0].node_tree.nodes['NODE_ShaderNodeValToRGB']; crv_node = IDS['Material'][0].node_tree.nodes['NODE_ShaderNodeRGBCurve']
o = IDS['Object'][0]; o.shape_key_add(name='Basis'); o.shape_key_add(name='K'); key = o.data.shape_keys
o.keyframe_insert('location', frame=1); o.keyframe_insert('location', frame=5); fc = o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves[0]
dr = o.driver_add('hide_render').driver; dv = dr.variables.new(); dv.type = 'TRANSFORMS'
nu = c3.splines.new('NURBS'); nu.points.add(3); bz = crv.splines.new('BEZIER')
for k, x, st in (('ColorRamp', ramp.color_ramp, 'ColorBand'), ('CurveMapping', crv_node.mapping, 'CurveMapping'), ('CurveMapPoint', crv_node.mapping.curves[0].points[0], 'CurveMapPoint'), ('Keyframe', fc.keyframe_points[0], 'BezTriple'), ('FCurve', fc, 'FCurve'), ('Driver', dr, 'ChannelDriver'),
        ('DriverVariable', dv, 'DriverVar'), ('DriverTarget', dv.targets[0], 'DriverTarget'), ('Spline', nu, 'Nurb'), ('BezierSplinePoint', bz.bezier_points[0], 'BezTriple'), ('SplinePoint', nu.points[0], 'BPoint'), ('ShapeKey', key.key_blocks[1], 'KeyBlock'), ('Key', key, 'Key'), ('Collection', IDS['Collection'][0], 'Collection'),
        ('ImageUser', IDS['Material'][0].node_tree.nodes['NODE_ShaderNodeTexImage'].image_user, 'ImageUser'), ('TexMapping', IDS['Material'][0].node_tree.nodes['NODE_ShaderNodeTexImage'].texture_mapping, 'TexMapping'), ('ColorMapping', IDS['Material'][0].node_tree.nodes['NODE_ShaderNodeTexImage'].color_mapping, 'ColorMapping'),
        ('Node', ramp, 'bNode'), ('NodeSocket', ramp.inputs[0], 'bNodeSocket')): probe('parts/' + k, x, whole(st, x), Every())
# "type" is skipped elsewhere because it cannot be set; these can.
for k, x, st in (('Driver', dr, 'ChannelDriver'), ('DriverVariable', dv, 'DriverVar')):
    MAP['parts/' + k]['props']['type'] = probe_prop(x, x.bl_rna.properties['type'], whole(st, x))
probe('parts/AnimData', o.animation_data, whole('AnimData', o.animation_data), Every()); lc = bpy.context.view_layer.layer_collection.children[0]; probe('parts/LayerCollection', lc, whole('LayerCollection', lc), Every())
e = lambda t, p: {'t': 'e', 'f': 'type', 'e': {str(i.value): i.identifier for i in t.bl_rna.properties[p].enum_items}}
MAP['parts/NodeSocket']['props']['type'] = e(bpy.types.NodeSocket, 'type'); MAP['parts/Spline']['props']['type'] = e(bpy.types.Spline, 'type')
MAP['parts/Modifier'] = {'struct': [], 'props': {'type': e(bpy.types.Modifier, 'type')}}; MAP['parts/Constraint'] = {'struct': [], 'props': {'type': e(bpy.types.Constraint, 'type')}}; MAP['parts/FModifier'] = {'struct': [], 'props': {'type': e(bpy.types.FModifier, 'type')}}
MAP['parts/Light'] = {'struct': [], 'props': {'type': e(bpy.types.Light, 'type')}}
# Attribute type and domain numbers, from the saved file.
ty, dom = {}, {}
for code, sdna, old, off, ln, nr in B.blocks:
    if B.structs[sdna][0] != 'Attribute': continue
    for i in range(nr):
        a = off + i * B.sizes[B.types.index('Attribute')]; n = by_old.get(struct.unpack('<Q', fget('Attribute', a, 'name'))[0]); n = cstr(B.data[n[3]:n[3] + n[4]]) if n else ''
        if n.startswith('T_'): ty[str(struct.unpack('<h', fget('Attribute', a, 'data_type'))[0])] = n[2:]
        if n.startswith('D_'): dom[str(fget('Attribute', a, 'domain')[0])] = n[2:]
MAP['parts/Attribute'] = {'struct': ['Attribute'], 'props': {'data_type': {'t': 'e', 'f': 'data_type', 'e': ty}, 'domain': {'t': 'e', 'f': 'domain', 'e': dom}}}
# Known by name, where Blender would not let them be varied here.
for t, k, v in (('modifiers/MULTIRES', 'levels', {'t': 'i', 'f': 'lvl'}), ('modifiers/MULTIRES', 'render_levels', {'t': 'i', 'f': 'renderlvl'}), ('modifiers/MULTIRES', 'sculpt_levels', {'t': 'i', 'f': 'sculptlvl'}), ('types/RenderSettings', 'threads', {'t': 'i', 'f': 'r.threads'}),
        ('types/Object', 'instance_collection', {'t': 'p', 'f': 'dup_group'}), ('types/Object', 'lightgroup', {'t': 's', 'f': 'lightgroup>name'}), ('types/World', 'lightgroup', {'t': 's', 'f': 'lightgroup>name'}), ('types/TextCurve', 'body', {'t': 's', 'f': 'str'}), ('compositor_nodes/CompositorNodeConvertColorSpace', 'from_color_space', {'t': 'e', 's': 1, 'f': 'storage>from_color_space'}), ('compositor_nodes/CompositorNodeConvertColorSpace', 'to_color_space', {'t': 'e', 's': 1, 'f': 'storage>to_color_space'}),
        ('geometry_nodes/FunctionNodeInputString', 'string', {'t': 's', 'f': 'storage>string'}), ('geometry_nodes/FunctionNodeInputVector', 'vector', {'t': 'F', 'f': 'storage>vector', 'n': 3}), ('geometry_nodes/GeometryNodeInputFont', 'font', {'t': 'p', 'f': 'id'}), ('constraints/GEOMETRY_ATTRIBUTE', 'attribute_name', {'t': 's', 'f': 'data>attribute_name'})):
    path = v['f']; st = MAP[t]['struct'][-1] if '>' in path and not path.startswith('light') else MAP[t]['struct'][0]
    assert path.startswith('light') or any(l[0] == path.split('>')[-1] for l in B.leaves(st)), (t, path)
    MAP[t]['props'][k] = v
# Cycles keeps its settings as named values; only enum numbers need names.
MAP['types/CyclesRenderSettings'] = {'struct': [], 'props': {p.identifier: {'t': 'idp', 'e': {str(i.value): i.identifier for i in p.enum_items}} for p in sc.cycles.bl_rna.properties if p.type == 'ENUM'}}
import re
for k in [k for k, v in MAP['types/CyclesRenderSettings']['props'].items() if not v['e']]:  # Made when asked; the error for a wrong name lists them.
    try: setattr(sc.cycles, k, '?')
    except TypeError as x: ids = re.findall(r"'([A-Z0-9_]+)'", str(x).split('not found in', 1)[-1])
    for i in ids:
        try: setattr(sc.cycles, k, i)
        except TypeError: continue
        MAP['types/CyclesRenderSettings']['props'][k]['e'][str(sc.bl_system_properties_get()['cycles'][k])] = i
MAP['types/Object']['props']['instance_type'] = {'t': 'e', 'f': 'transflag', 'mask': 784, 'e': {'0': 'NONE', '16': 'VERTS', '512': 'FACES', '256': 'COLLECTION'}}
u = MAP['constraints/COPY_ROTATION']['props']['use_offset']; c = cons['COPY_ROTATION']  # Follows from the mix mode.
r = {}
for v, i in MAP['constraints/COPY_ROTATION']['props']['mix_mode']['e'].items(): c.mix_mode = i; r[v] = c.use_offset
MAP['constraints/COPY_ROTATION']['props']['use_offset'] = {'t': 'b', 'f': 'data>mix_mode', 'any': [int(v) for v in r if r[v]]}
# Menu sockets hold a number; the names come from the message Blender gives for a wrong one.
import re
for table, names in trees.items():
    tree = TREE[table]
    for k, n in names.items():
        for q in tree.nodes[n].inputs:
            if q.type != 'MENU': continue
            try: q.default_value = '?'
            except TypeError as x: ids = re.findall(r"'((?:[^'\\\\]|\\\\.)*)'", str(x).split('not found in', 1)[-1])
            tb = {}
            for i in ids:
                try: q.default_value = i
                except TypeError: continue
                tb[str(ctypes.c_int.from_address(at(q.as_pointer(), 'bNodeSocket', 'default_value')).value)] = i
            if tb: MAP[table + '/' + k]['props']['menu:' + q.identifier] = {'t': 'menu', 'f': '', 'e': tb}
t = IDS['NodeTree'][0]; q = t.interface.new_socket('S', in_out='INPUT', socket_type='NodeSocketFloat'); probe('parts/InterfaceSocket', q, whole('bNodeTreeInterfaceSocket', q), {'hide_value', 'hide_in_modifier', 'force_non_field'})
tm = IDS['Material'][0].node_tree; l = tm.links.new(tm.nodes['NODE_ShaderNodeRGB'].outputs[0], tm.nodes['NODE_ShaderNodeEmission'].inputs[0]); probe('parts/Link', l, whole('bNodeLink', l), {'is_muted'}); print('LINK', MAP['parts/Link'])
a, b = list(t.nodes)[:2]; probe('parts/ActiveNode', a, whole('bNode', a), set()); fl = lambda n: snapshot(whole('bNode', n))['flag', 0]
t.nodes.active = b; f0 = fl(a); t.nodes.active = a; f1 = fl(a); MAP['parts/ActiveNode']['props']['active'] = {'t': 'b', 'f': 'flag', 'mask': (f0 ^ f1) & ~1}
# Settings groups and the rarer datablocks. Each is a struct of its own, so its paths start there.
def round2():
    def nw(n): x = obj(n, mesh(n + 'M')); [x.vertex_groups.new(name=g) for g in ('xq7', 'xq8a')]; return x
    def act(o): bpy.ops.object.select_all(action='DESELECT'); bpy.context.view_layer.objects.active = o; o.select_set(True); return o
    r = act(nw('RB')); bpy.ops.rigidbody.world_add(); bpy.ops.rigidbody.object_add(); yield 'RigidBodyObject', r.rigid_body, 'RigidBodyOb'; yield 'RigidBodyWorld', sc.rigidbody_world, 'RigidBodyWorld'
    c = act(nw('RC')); bpy.ops.rigidbody.constraint_add(); yield 'RigidBodyConstraint', c.rigid_body_constraint, 'RigidBodyCon'
    f = act(nw('FF')); bpy.ops.object.forcefield_toggle(); f.modifiers.new('c', 'COLLISION'); yield 'FieldSettings', f.field, 'PartDeflect'; yield 'CollisionSettings', f.collision, 'PartDeflect'
    s = nw('SB'); s.modifiers.new('s', 'SOFT_BODY'); yield 'SoftBodySettings', s.soft_body, 'SoftBody'; yield 'SoftBodySettings#Object', s.soft_body, ('Object', s.as_pointer()); yield 'EffectorWeights', s.soft_body.effector_weights, 'EffectorWeights'; yield 'PointCache', s.modifiers[0].point_cache, 'PointCache'
    m = nw('CL').modifiers.new('c', 'CLOTH'); yield 'ClothSettings', m.settings, 'ClothSimSettings'; yield 'ClothCollisionSettings', m.collision_settings, 'ClothCollSettings'
    m = act(nw('DP')).modifiers.new('d', 'DYNAMIC_PAINT'); bpy.ops.dpaint.type_toggle(type='CANVAS'); yield 'DynamicPaintSurface', m.canvas_settings.canvas_surfaces[0], 'DynamicPaintSurface'
    m.ui_type = 'BRUSH'; bpy.ops.dpaint.type_toggle(type='BRUSH'); yield 'DynamicPaintBrushSettings', m.brush_settings, 'DynamicPaintBrushSettings'
    for t, st in (('DOMAIN', 'FluidDomainSettings'), ('FLOW', 'FluidFlowSettings'), ('EFFECTOR', 'FluidEffectorSettings')): m = nw('FL' + t).modifiers.new('f', 'FLUID'); m.fluid_type = t; yield st, getattr(m, t.lower() + '_settings'), st
    p = nw('PS'); p.modifiers.new('p', 'PARTICLE_SYSTEM'); yield 'ParticleSystem', p.particle_systems[0], 'ParticleSystem'; yield 'ParticleSettings', p.particle_systems[0].settings, 'ParticleSettings'
    la = D.lattices.new('L2'); obj('L2O', la); yield 'Lattice', la, 'Lattice'
    mb = D.metaballs.new('MB'); e = mb.elements.new(); yield 'MetaBall', mb, 'MetaBall'; yield 'MetaElement', e, 'MetaElem'
    v = D.volumes.new('VO'); yield 'Volume', v, 'Volume'; yield 'VolumeDisplay', v.display, 'VolumeDisplay'; yield 'VolumeRender', v.render, 'VolumeRender'
    yield 'PointCloud', D.pointclouds.new('PC'), 'PointCloud'
    for t in ('NONE', 'BLEND', 'CLOUDS', 'DISTORTED_NOISE', 'IMAGE', 'MAGIC', 'MARBLE', 'MUSGRAVE', 'NOISE', 'STUCCI', 'VORONOI', 'WOOD'): yield 'Texture_' + t, D.textures.new('T' + t, t), 'Tex'
    for t in ('GENERATOR', 'FNGENERATOR', 'ENVELOPE', 'CYCLES', 'NOISE', 'LIMITS', 'STEPPED', 'SMOOTH'):
        try: yield 'FModifier_' + t, fc.modifiers.new(t), ('FModifier', {'GENERATOR': 'FMod_Generator', 'FNGENERATOR': 'FMod_FunctionGenerator', 'ENVELOPE': 'FMod_Envelope', 'CYCLES': 'FMod_Cycles', 'NOISE': 'FMod_Noise', 'LIMITS': 'FMod_Limits', 'STEPPED': 'FMod_Stepped', 'SMOOTH': 'FMod_Smooth'}[t])
        except (TypeError, RuntimeError, KeyError) as x: LOG.append('FModifier %s: %s' % (t, x))
    tr = o.animation_data.nla_tracks.new(); st = tr.strips.new('s', 1, o.animation_data.action); yield 'NlaTrack', tr, 'NlaTrack'; yield 'NlaStrip', st, 'NlaStrip'
    yield 'ViewLayer', sc.view_layers[0], 'ViewLayer'; yield 'ToolSettings', sc.tool_settings, 'ToolSettings'
S = load('types')
for k, x, st in round2():
    if x is None: LOG.append('no ' + k); continue
    reg = [('', st, x.as_pointer)] if isinstance(st, str) else [('', st[0], lambda st=st: st[1])] if isinstance(st[1], int) else [('', st[0], x.as_pointer)] + ([('data>', st[1], lambda x=x: at(x.as_pointer(), 'FModifier', 'data'))] if st[1] in B.by_name else [])
    probe('types/' + k, x, reg, S[k.split('#')[0]], {'use_nla'} | (STRUCTURAL if k in ('Lattice', 'MetaBall', 'Volume', 'PointCloud', 'ParticleSettings') or 'Texture' in k else set()))
MAP['types/SoftBodySettings#Object']['props'] = {k: v for k, v in MAP['types/SoftBodySettings#Object']['props'].items() if k not in MAP['types/SoftBodySettings']['props']}
MAP['types/ParticleSystem']['props'].setdefault('settings', {'t': 'p', 'f': 'part'})
MAP['types/Texture']  = {'struct': ['Tex'], 'props': {'type': e(bpy.types.Texture, 'type')}}; MAP['parts/NlaStrip'] = {'struct': [], 'props': {'type': e(bpy.types.NlaStrip, 'type')}}; MAP['parts/Texture'] = MAP.pop('types/Texture')
for k, f in (('tension_stiffness_max', 'max_tension'), ('compression_stiffness_max', 'max_compression'), ('shear_stiffness_max', 'max_shear'), ('internal_tension_stiffness_max', 'max_internal_tension'), ('internal_compression_stiffness_max', 'max_internal_compression')): MAP['types/ClothSettings']['props'][k] = {'t': 'f', 'f': f}  # Setting one may move the other.
for k in ('RLayers', 'CryptomatteV2'): MAP['compositor_nodes/CompositorNode' + k]['props']['scene'] = {'t': 'p', 'f': 'id'}  # There was one scene to choose from.
d = MAP['types/FluidDomainSettings']['props']; d['domain_type'] = {'t': 'e', 'f': 'type', 'e': {'0': 'GAS', '1': 'LIQUID'}}  # It moves the particle switches too, and a flow's source depends on the object.
for k, b in (('spray', 2), ('bubble', 4), ('foam', 8)): d[f'use_{k}_particles'] = {'t': 'b', 'f': 'particle_type', 'mask': b}
MAP['types/FluidFlowSettings']['props']['flow_source'] = {'t': 'e', 'f': 'source', 'e': {'0': 'PARTICLES', '1': 'MESH'}}
for k in ('uv_layer_clone_index', 'uv_layer_stencil_index'): MAP['types/Mesh']['props'].pop(k, None)  # Pointers that happened to move.
json.dump(MAP, open(OUT, 'w', newline='\n'), separators=(',', ':'), sort_keys=True)
print('MAPPED', sum(len(v['props']) for v in MAP.values()), 'properties of', len(MAP), 'types; not mapped:', len(LOG))
print('\n'.join('LOG ' + l for l in LOG))
