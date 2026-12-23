"""Makes src/layout.bin, what a .blend writer has to know: Blender's struct table (only the structs that are used) and what a new datablock, modifier,
constraint, node or settings group holds. It makes one of everything, saves, and reads the file through its own description of itself.
Run: blender -b --factory-startup --python tools/layout.py -- schema-folder src/layout.bin
File: zstd of: u32 length, JSON {"version", "struct table", "templates": {name: [[struct, count, offset, length, [[at, block], ...]], ...]}}, then the bytes.
The first block of a template is the thing itself. Pointers are 0 but for those listed, which lead to another block of the same template."""
import bpy, json, os, struct, sys, tempfile, zstandard
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blenddna import Blend
SCHEMA, OUT = sys.argv[sys.argv.index('--') + 1:][:2]
load = lambda n: json.load(open(os.path.join(SCHEMA, n + '.json')))
D = bpy.data; sc = bpy.context.scene
for x in (D.objects, D.meshes, D.materials, D.lights, D.cameras, D.worlds, D.collections, D.images, D.linestyles, D.palettes): [x.remove(i) for i in list(x)]
WANT = {}  # name of the template -> a function that finds its block, given the ID block of that name
def obj(n, d): o = D.objects.new(n, d); sc.collection.objects.link(o); return o
def mesh(n): m = D.meshes.new(n); m.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2)]); return m
def act(o): bpy.ops.object.select_all(action='DESELECT'); bpy.context.view_layer.objects.active = o; o.select_set(True); return o
bpy.ops.preferences.addon_enable(module='cycles')
# Datablocks
D.meshes.new('T'); obj('T', None); D.materials.new('T'); D.images.new('T', 4, 4); D.cameras.new('T'); D.armatures.new('T'); D.actions.new('T'); D.collections.new('T'); D.lattices.new('T'); D.metaballs.new('T'); D.volumes.new('T'); D.pointclouds.new('T'); D.texts.new('T'); D.hair_curves.new('T')
D.worlds.new('T'); D.curves.new('T', 'CURVE'); D.curves.new('TF', 'FONT'); D.curves.new('TS', 'SURFACE'); D.curves.new('TP', 'CURVE').bevel_mode = 'PROFILE'
D.images.new('TFile', 4, 4).source = 'FILE'
for t in ('POINT', 'SUN', 'SPOT', 'AREA'): D.lights.new('T' + t, t)
for t in load('types'):
    if t.startswith('Texture_'): D.textures.new('T' + t[8:], t[8:])
TREES = {'shader_nodes': D.node_groups.new('TShader', 'ShaderNodeTree'), 'geometry_nodes': D.node_groups.new('TGeometry', 'GeometryNodeTree'), 'compositor_nodes': D.node_groups.new('TCompositor', 'CompositorNodeTree')}
for table, tree in TREES.items():
    for k in load(table):
        try: tree.nodes.new(k).name = 'N_' + k
        except Exception as e: print('no node', table, k, e)
mt = D.materials.new('TNodes'); lt = D.lights.new('TNodes', 'POINT'); lt.use_nodes = True; wt = D.worlds.new('TNodes')
for t, k in ((mt.node_tree, 'ShaderNodeOutputMaterial'), (lt.node_tree, 'ShaderNodeOutputLight'), (wt.node_tree, 'ShaderNodeOutputWorld')): t.nodes.new(k).name = 'N_' + k
# Interface sockets of every type
it = TREES['geometry_nodes'].interface; it.new_panel('Panel')
SOCKETS = ['Float', 'Int', 'Bool', 'Vector', 'Rotation', 'Matrix', 'Color', 'Shader', 'String', 'Object', 'Image', 'Geometry', 'Collection', 'Texture', 'Material', 'Menu', 'Bundle', 'Closure', 'Font', 'IntVector']
for s in SOCKETS:
    for tr in TREES.values():
        try: tr.interface.new_socket('S_' + s, in_out='INPUT', socket_type='NodeSocket' + s); break
        except Exception as e: pass
    else: print('no socket', s)
for k in load('modifiers'):
    for d in (mesh('m_' + k), D.curves.new('c_' + k, 'CURVE'), D.volumes.new('v_' + k)):
        try: obj('M_' + k, d).modifiers.new('x', k).show_viewport = False; break
        except Exception: D.objects.remove(D.objects['M_' + k])
    else: print('no modifier', k)
arm = D.armatures.new('TBone'); ao = act(obj('TArm', arm)); bpy.ops.object.mode_set(mode='EDIT')
for n in 'AB': e = arm.edit_bones.new(n); e.head = (0, 0, 0); e.tail = (0, 0, 1)
arm.collections.new('C').assign(arm.edit_bones['A']); bpy.ops.object.mode_set(mode='OBJECT')
for k in load('constraints'): ao.pose.bones['A'].constraints.new(k).name = 'C_' + k
o = obj('TAnim', mesh('TAnim')); o.shape_key_add(name='B'); o.shape_key_add(name='K')
for f in (1, 5): o.keyframe_insert('location', frame=f)
fc = o.animation_data.action.layers[0].strips[0].channelbags[0].fcurves[0]; D.actions[-1 if len(D.actions) == 1 else D.actions.find(o.animation_data.action.name)].name = 'TAnim'
for k in load('types'):
    if k.startswith('FModifier_') and k != 'FModifier_SMOOTH' or k == 'FModifier_SMOOTH':
        try: fc.modifiers.new(k[10:])
        except Exception as e: print('no', k, e)
v = o.driver_add('hide_render').driver.variables.new(); o.animation_data.nla_tracks.new().strips.new('s', 1, o.animation_data.action)
r = act(obj('TRigid', mesh('TRigid'))); bpy.ops.rigidbody.world_add(); bpy.ops.rigidbody.object_add(); c = act(obj('TRigidCon', None)); bpy.ops.rigidbody.constraint_add()
f = act(obj('TField', None)); bpy.ops.object.forcefield_toggle(); obj('TPart', mesh('TPart')).modifiers.new('p', 'PARTICLE_SYSTEM')
f.light_linking.receiver_collection = D.collections['T']
for t in ('DOMAIN', 'FLOW', 'EFFECTOR'): m = obj('F_' + t, mesh('F_' + t)).modifiers.new('x', 'FLUID'); m.show_viewport = False; m.fluid_type = t
m = act(obj('F_PAINT', mesh('F_PAINT'))).modifiers.new('d', 'DYNAMIC_PAINT'); bpy.ops.dpaint.type_toggle(type='CANVAS'); m.ui_type = 'BRUSH'; bpy.ops.dpaint.type_toggle(type='BRUSH')
cu = D.curves['T']; nu = cu.splines.new('NURBS'); cu.splines.new('BEZIER')
D.scenes.new('TScene'); [setattr(D.particles.new('T' + t), 'physics_type', t) for t in ('FLUID', 'BOIDS')]; sc.render.filepath = '//'
TYPES = {o.data.id_type if o.data else 'EMPTY': o for o in [obj('Y' + str(i), d) for i, d in enumerate((mesh('Y'), D.curves['T'], D.curves['TF'], D.curves['TS'], D.lights['TSUN'], D.cameras['T'], D.armatures['T'], D.lattices['T'], D.metaballs['T'], D.volumes['T'], D.pointclouds['T'], D.hair_curves['T']))]}
TYPE_NAMES = {o.name: o.type for o in D.objects if o.name[0] == 'Y'}
path = os.path.join(tempfile.mkdtemp(), 'layout.blend')
for i in D.user_map(): i.use_fake_user = True
bpy.ops.wm.save_as_mainfile(filepath=path, compress=False, copy=True, relative_remap=False)
B = Blend(open(path, 'rb').read())

# --- the file's blocks as graphs
owner, blocks_of, ids = {}, {}, {}
cur = None
cstr = lambda b: b.split(b'\0')[0].decode('utf8', 'replace')
LEAVES = {}
def leaves(st):
    if st not in LEAVES: LEAVES[st] = [(p, n, off) for p, t, ptr, n, off, sz in B.leaves(st) if ptr], {p: (off, t, n, sz) for p, t, ptr, n, off, sz in B.leaves(st)}
    return LEAVES[st]
for i, (code, sdna, old, off, ln, nr) in enumerate(B.blocks):
    if code[2:] == b'\0\0': cur = i; a, t, n, sz = leaves(B.structs[sdna][0])[1]['id.name']; ids[code[:2].decode() + cstr(B.data[off + a + 2:off + a + sz])] = i; blocks_of[cur] = {}
    elif code != b'DATA': cur = None
    if cur is not None: owner[i] = cur; blocks_of[cur].setdefault(old, i)
name_of = lambda i: B.structs[B.blocks[i][1]][0]
def field(i, p, fmt=None, at=0):
    a, t, n, sz = leaves(name_of(i))[1][p]; b = B.data[B.blocks[i][3] + at + a:B.blocks[i][3] + at + a + sz]
    return struct.unpack(fmt, b)[0] if fmt else cstr(b)
def to(i, p): return blocks_of[owner[i]].get(field(i, p, '<Q'))
def items(i, p):
    i = to(i, p + '.first')
    while i is not None: yield i; i = to(i, 'next' if 'next' in leaves(name_of(i))[1] else 'modifier.next')
BLOB, TEMPLATES, USED = bytearray(), {}, set()
def template(name, start, stop=()):
    """Copies the block and what it leads to. `stop`: pointers that are not followed, by path; its own next and prev never are."""
    if start is None: print('no template', name); return
    order = [start]; at = {start: 0}; out = []; k = 0
    while k < len(order):
        i = order[k]; code, sdna, old, off, ln, nr = B.blocks[i]; st = name_of(i); data = bytearray(B.data[off:off + ln]); ptrs = []; USED.add(st); size = B.sizes[B.types.index(st)]
        for j in range(ln // size if size else 0):
            for p, n, o in leaves(st)[0]:
                for q in range(n):
                    a = j * size + o + q * 8; v = struct.unpack_from('<Q', data, a)[0]; struct.pack_into('<Q', data, a, 0); t = blocks_of[owner[start]].get(v) if v else None
                    if t is None or i == start and (p in stop or p in ('next', 'prev', 'modifier.next', 'modifier.prev')) or p.endswith('runtime') or 'sharing_info' in p or t == owner[start] and start != t: continue
                    if t not in at: at[t] = len(order); order.append(t)
                    ptrs.append([a, at[t]])
            if 'id.name' in leaves(st)[1] and i == start:  # Nothing of the ID itself but its two letters.
                a, t, n, sz = leaves(st)[1]['id.name']; keep = bytes(data[a:a + 2]); size_id = B.sizes[B.types.index('ID')]; data[:size_id] = bytes(size_id); data[a:a + 2] = keep; ptrs = [x for x in ptrs if x[0] >= size_id]
        if st == 'PointCache':  # A cache holds nothing yet; 2, 4 and 1 say that it is outdated, valid, baked.
            for q in ('simframe', 'last_exact', 'last_valid', 'cached_frames_len', 'totpoint'):
                if q in leaves(st)[1]: a, t, n, sz = leaves(st)[1][q]; data[a:a + sz] = bytes(sz)
            a, t, n, sz = leaves(st)[1]['flag']; struct.pack_into('<i', data, a, struct.unpack_from('<i', data, a)[0] & ~7)
        if size == 0 or st == 'raw_data':
            for q in range(0, ln - 7, 8): # An array of pointers is stored without a type.
                v = struct.unpack_from('<Q', data, q)[0]; t = blocks_of[owner[start]].get(v) if v > 0xFFFF else None
                if t is not None and ln % 8 == 0:
                    if t not in at: at[t] = len(order); order.append(t)
                    ptrs.append([q, at[t]]); struct.pack_into('<Q', data, q, 0)
        out.append([st, nr, len(BLOB), ln, ptrs]); BLOB.extend(data); k += 1
    TEMPLATES[name] = out
one = lambda code, n: ids[code + n]
for code, n in (('OB', 'T'), ('MA', 'T'), ('IM', 'T'), ('IM', 'TFile'), ('CA', 'T'), ('WO', 'T'), ('AR', 'T'), ('AC', 'T'), ('GR', 'T'), ('LT', 'T'), ('MB', 'T'), ('VO', 'T'), ('PT', 'T'), ('TX', 'T'), ('CV', 'T'), ('ME', 'T'), ('CU', 'T'), ('CU', 'TF'), ('CU', 'TS')): template(code + n[1:], one(code, n), ('adt', 'nodetree', 'nurb.first', 'nurb.last', 'def'))
for i in ids:
    if i[:3] == 'LAT' and i != 'LATNodes': template('LA/' + i[3:], ids[i], ('nodetree',))
    if i[:3] == 'TET': template('TE/' + i[3:], ids[i])
template('VF', ids[next(i for i in ids if i[:2] == 'VF')], ('packedfile',)); template('PA', ids[next(i for i in ids if i[:2] == 'PA' and i not in ('PATFLUID', 'PATBOIDS'))]); template('Particles/FLUID', to(one('PA', 'TFLUID'), 'fluid')); template('Particles/BOIDS', to(one('PA', 'TBOIDS'), 'boids')); template('CurveProfile', to(one('CU', 'TP'), 'bevel_profile')); template('SC', one('SC', 'TScene'), ('adt',))
TREE_STOP = ('nodes.first', 'nodes.last', 'links.first', 'links.last', 'tree_interface.root_panel.items_array')
def nodes(table, tree):
    for n in items(tree, 'nodes'):
        k = field(n, 'name')[2:]
        if field(n, 'name').startswith('N_') and f'{table}/{k}' not in TEMPLATES: template(f'{table}/{k}', n, ('parent',))
for table, t in TREES.items(): i = one('NT', t.name); template('NT/' + t.bl_idname, i, TREE_STOP); nodes(table, i)
for c, n in (('MA', 'TNodes'), ('LA', 'TNodes'), ('WO', 'TNodes')): nodes('shader_nodes', to(one(c, n), 'nodetree'))
template('NT/embedded', to(one('MA', 'TNodes'), 'nodetree'), TREE_STOP)
for tr in TREES.values():
    root = one('NT', tr.name); a = to(root, 'tree_interface.root_panel.items_array')
    if a is None: continue
    for q in range(field(root, 'tree_interface.root_panel.items_num', '<i')):
        i = blocks_of[root].get(struct.unpack_from('<Q', B.data, B.blocks[a][3] + 8 * q)[0]); k = name_of(i)
        if k == 'bNodeTreeInterfacePanel': template('InterfacePanel', i, ('items_array',)); continue
        s = to(i, 'socket_type'); template('Interface/' + cstr(B.data[B.blocks[s][3]:B.blocks[s][3] + B.blocks[s][4]]), i)
for i in ids:
    if i[:4] == 'OBM_': template('modifiers/' + i[4:], to(ids[i], 'modifiers.first'), ('psys',))
    if i[:4] == 'OBF_': template('Fluid/' + i[4:] if i != 'OBF_PAINT' else 'DynamicPaint', to(ids[i], 'modifiers.first'))
arm = one('OB', 'TArm'); pose = to(arm, 'pose'); template('Pose', pose, ('chanbase.first', 'chanbase.last', 'chan_array')); ch = to(pose, 'chanbase.first'); template('PoseChannel', ch, ('constraints.first', 'constraints.last', 'bone', 'parent', 'child', 'custom'))
for c in items(ch, 'constraints'): template('constraints/' + field(c, 'name')[2:], c)
bn = to(one('AR', 'TBone'), 'bonebase.first'); template('Bone', bn, ('childbase.first', 'childbase.last', 'parent')); template('BoneCollection', next(i for i in owner if name_of(i) == 'BoneCollection'), ('next', 'prev', 'bones.first', 'bones.last'))
an = one('OB', 'TAnim'); adt = to(an, 'adt'); template('AnimData', adt, ('drivers.first', 'drivers.last', 'nla_tracks.first', 'nla_tracks.last')); tr = to(adt, 'nla_tracks.first'); template('NlaTrack', tr, ('strips.first', 'strips.last')); template('NlaStrip', to(tr, 'strips.first'))
d = to(adt, 'drivers.first'); template('DriverCurve', d, ('driver', 'bezt', 'rna_path')); template('Driver', to(d, 'driver'), ('variables.first', 'variables.last', 'expr_comp')); template('DriverVar', to(to(d, 'driver'), 'variables.first'))
ac = one('AC', 'TAnim'); fcs = [i for i in owner if owner[i] == ac and name_of(i) == 'FCurve']; template('FCurve', fcs[0], ('modifiers.first', 'modifiers.last', 'bezt', 'rna_path', 'grp'))
FM = {str(e.value): e.identifier for e in bpy.types.FModifier.bl_rna.properties['type'].enum_items}
for i in items(fcs[0], 'modifiers'): template('FModifier_' + FM[str(field(i, 'type', '<h'))], i, ('curve',))
for st in ('ActionSlot', 'ActionLayer', 'ActionStrip', 'ActionStripKeyframeData', 'ActionChannelBag', 'bActionGroup'): template(st, next((i for i in owner if owner[i] == ac and name_of(i) == st), None), tuple(p for p, *_ in leaves(st)[0]) if st in B.by_name else ())
i = next(i for i in owner if owner[i] == ac and name_of(i) == 'BezTriple'); template('BezTriple', i)
kx = to(one('ME', 'TAnim'), 'key'); kx = kx if kx is not None else next(i for i in ids.values() if name_of(i) == 'Key'); template('KE', kx, ('block.first', 'block.last', 'refkey')); template('KeyBlock', to(kx, 'block.first'), ('data',))
nb = list(items(one('CU', 'T'), 'nurb')); template('Nurb', nb[0], ('bp', 'bezt', 'knotsu', 'knotsv'))
template('RigidBodyOb', to(one('OB', 'TRigid'), 'rigidbody_object')); template('RigidBodyCon', to(one('OB', 'TRigidCon'), 'rigidbody_constraint')); template('RigidBodyWorld', to(one('SC', 'Scene'), 'rigidbody_world'))
template('PartDeflect', to(one('OB', 'TField'), 'pd')); template('LightLinking', to(one('OB', 'TField'), 'light_linking')); template('SoftBody', to(one('OB', 'M_SOFT_BODY'), 'soft')); template('ParticleSystem', to(one('OB', 'TPart'), 'particlesystem.first'), ('particles',))
view = to(one('SC', 'TScene'), 'view_layers.first'); template('ViewLayer', view, ('object_bases.first', 'object_bases.last', 'basact', 'layer_collections.first', 'layer_collections.last', 'active_collection')); template('LayerCollection', to(view, 'layer_collections.first'), ('layer_collections.first', 'layer_collections.last'))
g = next(i for i, b in enumerate(B.blocks) if b[0] == b'GLOB'); cur = g; owner[g] = g; blocks_of[g] = {}; template('GLOB', g)
t = TEMPLATES['GLOB'][0]; f = B.leaves('FileGlobal'); a, n = next((x[4], x[5]) for x in f if x[0] == 'filename'); BLOB[t[2] + a:t[2] + a + n] = bytes(n)
# Structs the writer fills from nothing.
USED |= {'raw_data', 'IDProperty', 'Attribute', 'AttributeArray', 'AttributeSingle', 'CustomDataLayer', 'MDeformVert', 'MDeformWeight', 'bDeformGroup', 'BPoint', 'BezTriple', 'bNodeLink', 'bNodeSocket', 'MetaElem', 'KeyBlock', 'PackedFile', 'ImagePackedFile', 'CollectionObject', 'CollectionChild', 'Base',
    'BoneCollectionMember', 'TextLine', 'TextBox', 'CharInfo', 'FCM_EnvelopeData', 'CurveMapPoint', 'CBData', 'Library', 'VFont', 'Material', 'bConstraintTarget', 'DynamicPaintSurface', 'LightgroupMembership', 'CurveProfilePoint', 'CurveMapping', 'ColorBand', 'ViewLayer', 'NodeEnumItem', 'bPoseChannel', 'FPoint', 'TimeMarker', 'ViewLayerAOV', 'ViewLayerLightgroup'}
USED |= {name for name, _ in B.structs if name.startswith(('bNodeSocketValue', 'NodeGeometry'))}
USED |= {'IDPropertyUIDataInt', 'IDPropertyUIDataFloat'}
missing = [u for u in USED if u not in B.by_name]; print('MISSING', missing); USED -= set(missing)
while True:
    more = {f.type for u in USED for f in B.structs[B.by_name[u]][1] if not f.ptr and f.type in B.by_name} - USED
    if not more: break
    USED |= more
order = ['raw_data'] + sorted(USED - {'raw_data'})
TABLE = [[u, [[f.type, f.full] for f in B.structs[B.by_name[u]][1]]] for u in order]
sizes = {t: s for t, s in zip(B.types, B.sizes)}
used_types = {f[0] for _, fs in TABLE for f in fs} | set(order)
OBJECT = {}
for n, t in TYPE_NAMES.items(): OBJECT[t] = field(one('OB', n), 'type', '<h')
for l in TEMPLATES.values():  # Folders of this computer, such as a cache's.
    for st, nr, a, ln, _ in l:
        for p, (off, t, n, sz) in (leaves(st)[1].items() if st != 'raw_data' else ()):
            if t == 'char' and n > 100 and b'Users' in BLOB[a + off:a + off + sz]: BLOB[a + off:a + off + sz] = bytes(sz)
small = bytearray(); seen = {}
for l in TEMPLATES.values():
    for x in l:
        b = bytes(BLOB[x[2]:x[2] + x[3]])
        if b not in seen: seen[b] = len(small); small.extend(b)
        x[2] = seen[b]
BLOB = small
head = json.dumps({'header': B.header.decode(), 'structs': TABLE, 'sizes': {t: sizes[t] for t in sorted(used_types)}, 'object types': OBJECT, 'templates': TEMPLATES}, separators=(',', ':')).encode()
data = struct.pack('<I', len(head)) + head + bytes(BLOB)
for w in (b'Users\\', b'Users/', b'AppData', os.environ.get('USERNAME', '\0?').encode()): assert w not in data, w
open(OUT, 'wb').write(zstandard.ZstdCompressor(level=19, write_content_size=True).compress(data)); print('LAYOUT', len(TEMPLATES), 'templates,', len(order), 'structs,', len(data), 'bytes,', os.path.getsize(OUT), 'packed', OBJECT)
