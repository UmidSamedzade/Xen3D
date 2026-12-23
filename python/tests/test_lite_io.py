"""Files, pictures, MCP, the command line and the bpy operators around them, against what the scene shows. Run: python python/tests/test_lite_io.py [names]."""
import json, os, struct, subprocess, sys, tempfile, time, warnings
import numpy as np
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); sys.path.insert(0, os.path.join(ROOT, 'python'))
import xen3d as x  # noqa: E402
from xen3d import bake, mesh as M, render, rig, uv  # noqa: E402
near = lambda a, b, tol=1e-5: np.testing.assert_allclose(a, b, atol=tol, rtol=0)
TMP = tempfile.mkdtemp(prefix='lite_io_'); P = lambda n: os.path.join(TMP, n)
XEN = next((p for p in (os.environ.get('XEN'), *(os.path.join(ROOT, d, 'xen' + e) for d in ('out', 'target/release', '.') for e in ('.exe', ''))) if p and os.path.isfile(p)), None)


def said(f, *a, **k):
    "Result and warnings."
    with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); r = f(*a, **k)
    return r, ' '.join(str(i.message) for i in w)
def cli(*a, **k):
    env = {**os.environ, 'XEN_PYTHONPATH': os.path.join(ROOT, 'python')}; r = subprocess.run([XEN, *map(str, a)], cwd=TMP, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, env=env, timeout=60, **k); return r.returncode, r.stdout.decode('utf8', 'replace')
def raises(f, *words):
    try: f()
    except Exception as e: assert all(w in str(e) for w in words), str(e); return str(e)
    raise AssertionError('no error')
class Glb:
    def __init__(self, path):
        b = open(path, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; self.j = json.loads(b[20:20 + n]); self.b = b[28 + n:]
    def get(self, i):
        a = self.j['accessors'][i]; v = self.j['bufferViews'][a['bufferView']]; k = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}[a['type']]
        return np.frombuffer(self.b, {5126: '<f4', 5123: '<u2', 5125: '<u4'}[a['componentType']], a['count'] * k, v['byteOffset']).reshape(-1, k)
    def tris(self): return sum(self.j['accessors'][p['indices']]['count'] // 3 for n in self.j['nodes'] if 'mesh' in n for p in self.j['meshes'][n['mesh']]['primitives'])
    def names(self): return [n['name'] for n in self.j['nodes'] if 'mesh' in n]
    def clips(self):
        "{clip: {(node, path): values}}"
        return {a['name']: {(self.j['nodes'][c['target']['node']]['name'], c['target']['path']): self.get(a['samplers'][c['sampler']]['output']) for c in a['channels']} for a in self.j.get('animations', [])}
def out(s, name, **k): r, t = said(x.export, s, P(name), **k); return Glb(r), t
def tris(m): return M.facts(m)['tris']


def test_files_hold_what_is_seen():
    s = x.Scene(); s.add('Shown', M.box((.1, .1, .1))); s.modifier('Shown', 'ARRAY', count=3); s.add('Cutter', M.box((.05, .05, .3))); s.modifier('Shown', 'BOOLEAN', object='Cutter', operation='DIFFERENCE'); s['Cutter'].hide_render = True
    want = tris(s.mesh('Shown')); g, t = out(s, 'a.glb'); assert g.tris() == want > 12 and g.names() == ['Shown'] and not t, (g.tris(), want, g.names(), t)
    for e in ('fbx', 'obj', 'stl', 'ply'): _, t = said(x.export, s, P('a.' + e)); r = x.Scene.open(P('a.' + e)); assert sum(tris(o.data) for o in r.objects.values()) == want and not t, (e, t)
    s.add('Spare', M.box(.2)); s['Spare'].hide_viewport = True; g, t = out(s, 'b.glb'); assert g.names() == ['Shown'] and 'Spare' in t and 'Cutter' not in t, t
    g, t = out(s, 'c.glb', objects=['Spare', 'Cutter']); assert sorted(g.names()) == ['Cutter', 'Spare'] and not t
    g, _ = out(s, 'd.glb', export_apply=False); assert g.tris() == 12
    raises(lambda: x.export(s, P('e.glb'), export_aply=True), 'export_aply', 'export_apply'); s.save(P('s.xen'))
    if XEN: c, t = cli('convert', 's.xen', 's.glb'); assert not c and Glb(P('s.glb')).tris() == want and 'Spare' in t, t
def test_hidden_skeleton_goes_along():
    s = x.Scene(); s.add('Leg', M.box((.2, .2, 1), center=(0, 0, .5))); rig.armature(s, 'Rig', {'b': {'head': (0, 0, 0), 'tail': (0, 0, 1)}}); rig.skin(s, 'Leg', 'Rig', 'b'); s['Rig'].hide_render = s['Rig'].hide_viewport = True
    g, t = out(s, 'h.glb'); assert len(g.j['skins']) == 1 and 'Rig' in [n['name'] for n in g.j['nodes']] and not t
def test_skinned_with_modifiers():
    s = x.Scene(); s.add('Arm', M.box((.3, .3, 2), center=(0, 0, 1))); s.modifier('Arm', 'SUBSURF', levels=2); rig.armature(s, 'Rig', {'u': {'head': (0, 0, 0), 'tail': (0, 0, 1)}, 'f': {'head': (0, 0, 1), 'tail': (0, 0, 2), 'parent': 'u'}}); rig.skin(s, 'Arm', 'Rig', 'auto')
    rig.pose(s, 'Rig', {'f': {'rotate': (60, 0, 0)}}); g, _ = out(s, 'k.glb'); assert g.tris() == tris(s.mesh('Arm')); a = M.facts(s.mesh('Arm', world=True)); r = x.Scene.open(P('k.glb')); b = M.facts(r.mesh(next(n for n, o in r.objects.items() if o.type == 'MESH' and 'Arm' in n), world=True)); near(a['min'], b['min'], 2e-3); near(a['max'], b['max'], 2e-3)
def test_shape_keys_stay():
    s = x.Scene(); o = s.add('F', M.box(1)); o.shape_key_add(name='Basis'); k = o.shape_key_add(name='Up'); k.data[0].co.z -= .5; s.modifier('F', 'SUBSURF'); g, t = out(s, 'm.glb'); assert len(g.j['meshes'][0]['weights']) == 1 and 'shape keys' in t and 'F' in t
def test_first_frame():
    s = x.Scene(); s.add('Door', M.box(.1)); rig.animate(s, 'Door', 'location', {1: (0, 0, 0), 21: (5, 0, 0)}); assert s.doc.frame == 1
    v = next(iter(out(s, 'f.glb')[0].clips().values()))['Door', 'translation']; near(v[0], 0); near(v[-1], (5, 0, 0)); x.export(s, P('f.fbx')); r = x.Scene.open(P('f.fbx')); rig.set_frame(r, 1); near(r['Door'].matrix_world.translation[:], 0, 1e-3)
def two_clips():
    s = x.Scene(); s.add('Arm', M.box((.3, .3, 2), center=(0, 0, 1))); a = rig.armature(s, 'Rig', {'u': {'head': (0, 0, 0), 'tail': (0, 0, 1)}, 'f': {'head': (0, 0, 1), 'tail': (0, 0, 2), 'parent': 'u'}}); rig.skin(s, 'Arm', 'Rig', 'auto')
    rig.animate(s, 'Rig', 'pose.bones["f"].rotation_quaternion', {1: (1, 0, 0, 0), 21: (.7071, .7071, 0, 0)}); one = a.animation_data.action; one.name = 'Bend'; one.use_fake_user = True
    a.animation_data.action = None; a.animation_data_create(); rig.animate(s, 'Rig', 'pose.bones["u"].rotation_quaternion', {1: (1, 0, 0, 0), 11: (.966, 0, 0, .259)}); two = a.animation_data.action; two.name = 'Wave'; two.use_fake_user = True; return s, a, one, two
def test_all_clips():
    s, a, one, two = two_clips(); near_rest = lambda g: ('f', 'rotation') not in g.clips()['Wave'] or np.abs(g.clips()['Wave']['f', 'rotation'][:, :3]).max() < 1e-4
    g, _ = out(s, 'two.glb'); assert set(g.clips()) == {'Bend', 'Wave'} and near_rest(g); assert set(out(s, 'act.glb', export_animation_mode='ACTIVE_ACTIONS')[0].clips()) == {'Wave'}
    for t in (one, two): a.animation_data.nla_tracks.new().strips.new(t.name, 1, t)
    a.animation_data.action = None; g, _ = out(s, 'nla.glb'); assert set(g.clips()) == {'Bend', 'Wave'} and near_rest(g); v = g.clips()['Bend']['f', 'rotation']; near(v[0], (0, 0, 0, 1), 1e-3); near(np.abs(v[-1]), (.707, 0, 0, .707), 1e-2)
    x.export(s, P('nla.fbx')); r = x.Scene.open(P('nla.fbx')); assert {c.split('|')[-1] for c in (r._w(h).name for h in r.doc.list('Action'))} >= {'Bend', 'Wave'}
def test_plain_object_on_tracks():
    s = x.Scene(); o = s.add('Door', M.box(.1)); rig.animate(s, 'Door', 'location', {1: (0, 0, 0), 11: (1, 0, 0)}); a = o.animation_data.action; o.animation_data.nla_tracks.new().strips.new('S', 1, a); o.animation_data.action = None
    assert len(out(s, 'o.glb')[0].clips()) == 1; x.export(s, P('o.fbx')); assert len(x.Scene.open(P('o.fbx')).doc.list('Action'))
def test_occlusion_and_what_gltf_lacks():
    p = P('orm.png'); a = np.zeros((8, 8, 4), 'u1'); a[..., :3] = (100, 150, 200); a[..., 3] = 255; render.save(p, a); s = x.Scene(); s.add('A', uv.smart(M.box(1)), materials=[x.Material('Orm', orm=p, coat=.7)])
    m = out(s, 'orm.glb')[0].j['materials'][0]; assert m['occlusionTexture']['index'] == m['pbrMetallicRoughness']['metallicRoughnessTexture']['index']; near(m['extensions']['KHR_materials_clearcoat']['clearcoatFactor'], .7)
    b = next(n for n in x.Scene.open(P('orm.glb')).get_material('Orm').node_tree.nodes if n.type == 'BSDF_PRINCIPLED'); near(b.inputs['Coat Weight'].default_value, .7)
    def nodes(t): n = t.nodes.new('ShaderNodeTexNoise'); t.links.new(n.outputs['Color'], t.nodes['Principled BSDF'].inputs['Base Color'])
    s = x.Scene(); s.add('B', M.box(1), materials=[x.Material('Rust', .25, nodes=nodes, bump=.2)]); g, t = out(s, 'n.glb'); assert all(w in t for w in ('Rust', 'Base Color', 'TexNoise', 'Normal', 'bake')), t; near(g.j['materials'][0]['pbrMetallicRoughness']['baseColorFactor'][:3], .25)
def test_same_recipe_same_material():
    s = x.Scene(); k = lambda c='#888888', **q: x.Material('Steel', c, metallic=1., **q); [s.add(f'P{i}', M.box(.1), materials=[k()]) for i in range(5)]; s.add('Q', M.box(.1), materials=[k('#ff0000')]); s.add('R', M.box(.1), materials=[k(inputs={'Sheen Weight': .5})]); s.add('S', M.box(.1), materials=[k(inputs={'Sheen Weight': .5})])
    assert len(s.doc.list('Material')) == 3; c = s.copy(); c.add('T', M.box(.1), materials=[k()]); assert len(c.doc.list('Material')) == 3
def test_collection_instances():
    import bpy; from xen3d import session; session.reset(); c = bpy.data.collections.new('Lib'); s = x.Scene.current(); o = s.add('Leg', M.box((.1, .1, .5)), materials=[x.Material('Wood', '#885522')]); bpy.context.scene.collection.objects.unlink(o); c.objects.link(o); o.location.z = .25; o.modifiers.new('B', 'BEVEL').segments = 1
    for i in range(4): e = bpy.data.objects.new(f'I{i}', None); e.instance_type = 'COLLECTION'; e.instance_collection = c; e.location.x = i; e.scale = (1, 1, 1 + i); bpy.context.scene.collection.objects.link(e)
    bpy.context.view_layer.update(); n = tris(s.mesh('Leg'))
    for e in ('glb', 'fbx', 'obj', 'stl'):
        x.export(s, P('i.' + e)); r = x.Scene.open(P('i.' + e)); m = M.join(r.mesh(q, world=True) for q in r.objects.values() if q.type == 'MESH'); f = M.facts(m); assert f['tris'] == 4 * n, (e, f['tris'], n); near(f['min'], (-.05, -.05, 0), 1e-4); near(f['max'], (3.05, .05, 2), 1e-4)
    said(bpy.ops.export_scene.gltf, filepath=P('ib.glb')); assert Glb(P('ib.glb')).tris() == 4 * n and len(Glb(P('ib.glb')).j['meshes']) == 1; assert bpy.data.objects['I0'].instance_type == 'COLLECTION' and len(bpy.data.objects) == 5; session.reset()
def test_bpy_exporters_keep_defaults_and_say_so():
    import bpy; from xen3d import session; session.reset(); bpy.ops.mesh.primitive_cube_add(); bpy.context.object.modifiers.new('A', 'ARRAY'); bpy.ops.mesh.primitive_cube_add(); bpy.context.object.name = 'Cut'; bpy.context.object.hide_render = True
    _, t = said(bpy.ops.export_scene.gltf, filepath=P('d.glb')); assert Glb(P('d.glb')).tris() == 24 and 'ARRAY' in t and 'export_apply' in t and 'Cut' in t
    _, t = said(bpy.ops.export_scene.gltf, filepath=P('d2.glb'), export_apply=True, use_renderable=True); assert Glb(P('d2.glb')).tris() == 24 and Glb(P('d2.glb')).names() == ['Cube'] and not t; session.reset()
def test_clay_and_backdrops():
    s = x.Scene(); s.add('B', M.box((.4, .2, .3))); m = {n: (o.data.materials[0].name if len(o.data.materials) else None) for n, o in render.studio(s, backdrop='light').objects.items() if o.type == 'MESH'}; assert m['B'] == 'Studio Clay' and not len(s['B'].data.materials)
    s = x.Scene(); s.add('W', M.box(.1), materials=[x.Material('White', .9)]); assert 'stand out' in said(render.studio, s, backdrop='light')[1] and not said(render.studio, s)[1]
def test_quick_picture_says_what_it_leaves_out():
    s = x.Scene(); s.add('W', M.box(.1), materials=[x.Material('Lacquer', .5, coat=1, bump=.3)]); _, t = said(render.preview, s, size=(64, 64)); assert all(w in t for w in ('Lacquer', 'coat', 'bump', 'render')); assert not said(render.preview, s, size=(64, 64), style='clay')[1]
def test_command_line():
    if not XEN: return
    s = x.Scene(); s.add('W', M.box(.1), materials=[x.Material('Lacquer', .5, coat=1)]); s.save(P('w.xen')); c, t = cli('sheet', 'w.xen', '--style', 'material', '--size', '80x80'); assert not c and 'Lacquer' in t and 'xen render' in t
    c, t = cli('render', 'w.xen', '--engine', 'cpu', '--style', 'wire', '--size', '64x64'); assert c == 2 and '--style' in t and 'preview' in t
    c, t = cli('run', 'none.py'); assert c and 'no such file' in t and 'Traceback' not in t; c, t = cli('run', 'none.xen', '--expr', '1'); assert c and 'no such file' in t and 'Traceback' not in t
    open(P('bad.py'), 'w').write('print("one")\nraise ValueError("two")\n'); c, t = cli('run', 'bad.py'); assert c == 1 and t.index('one') < t.index('Traceback')
def test_mcp_sees_the_scene():
    if not XEN: return
    p = subprocess.Popen([XEN, 'mcp'], cwd=TMP, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1, env={**os.environ, 'XEN_PYTHONPATH': os.path.join(ROOT, 'python')})
    def tool(n, **a): p.stdin.write(json.dumps(dict(jsonrpc='2.0', id=1, method='tools/call', params=dict(name=n, arguments=a))) + '\n'); p.stdin.flush(); return ' '.join(c.get('text', '') for c in json.loads(p.stdout.readline())['result']['content'])
    try:
        assert 'Scene.current' in tool('run_python', code='from xen3d import mesh as m\ns = xen3d.Scene(); s.add("One", m.box(.1)); None'); assert 'One' in tool('scene_info'); tool('run_python', code='print(1)'); assert 'One' in tool('scene_info')
        tool('run_python', code='s.add("Two", m.box(.2)); None'); assert 'Two' in tool('scene_info'); t = tool('export_file', path=P('mcp.glb')); assert 'wrote' in t and len(Glb(P('mcp.glb')).names()) == 2
        assert 'both' in tool('run_python', code='bpy.ops.mesh.primitive_cube_add(); s.add("Three", m.box(.2)); None'); assert 'Cube' in tool('scene_info')
        tool('reset'); assert 'gone' in tool('run_python', code='from xen3d import mesh as m\ndef f(): q = xen3d.Scene(); q.add("L", m.box(1))\nf()'); tool('run_python', code='xen3d.Scene.current().add("Here", m.box(1)); None'); assert 'Here' in tool('scene_info')
    finally:
        p.stdin.close()
        try: p.wait(5)
        except subprocess.TimeoutExpired: p.kill()
def test_bpy_centre_and_collections():
    import bpy, math; from xen3d import session; session.reset(); bpy.ops.mesh.primitive_cube_add(size=1, location=(1, 0, 0)); o = bpy.context.object; bpy.ops.transform.rotate(value=math.radians(90), orient_axis='Z', center_override=(0, 0, 0)); near(np.abs(o.location[:]), (0, 1, 0), 1e-5)
    bpy.ops.transform.resize(value=(2, 2, 2), center_override=(0, 0, 0)); near(np.abs(o.location[:]), (0, 2, 0), 1e-5)
    session.reset(empty=False); assert bpy.context.collection.name == 'Collection'
    for c in list(bpy.data.collections): bpy.data.collections.remove(c)
    p = bpy.data.collections.new('Parts'); bpy.context.scene.collection.children.link(p); assert bpy.context.collection == bpy.context.scene.collection; bpy.ops.mesh.primitive_cube_add(); p.objects.link(bpy.context.object)
    bpy.context.view_layer.active_layer_collection = bpy.context.view_layer.layer_collection.children['Parts']; assert bpy.context.collection.name == 'Parts'; session.from_bytes(session.to_bytes()); assert bpy.context.collection.name == 'Parts'; session.reset()
def test_bpy_curves_and_repair():
    import bpy; from xen3d import session; session.reset(); c = bpy.data.curves.new('Plate', 'CURVE'); c.dimensions = '3D'; raises(lambda: setattr(c, 'fill_mode', 'BOTH'), 'HALF'); c.dimensions = '2D'; c.extrude = .1; s = c.splines.new('POLY'); s.points.add(3); s.use_cyclic_u = True
    for p, q in zip(s.points, ((-1, -1), (1, -1), (1, 1), (-1, 1))): p.co = (*q, 0, 1)
    o = bpy.data.objects.new('Plate', c); bpy.context.collection.objects.link(o)
    for k, n in (('BOTH', 4), ('FRONT', 2), ('NONE', 0)): c.fill_mode = k; assert c.fill_mode == k; bpy.context.view_layer.update(); assert sum(abs(p.normal.z) > .9 for p in o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh().polygons) == n, k
    raises(lambda: setattr(c, 'fill_mode', 'FULL'), 'BOTH'); m = bpy.data.meshes.new('v'); m.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2), (1, 2, 0)]); assert m.validate() and len(m.polygons) == 1 and not m.validate(); m.edges.add(1); assert m.validate() and len(m.edges) == 3; session.reset()
def test_auto_smooth_is_a_modifier():
    import bpy, math; from xen3d import session; session.reset(); bpy.ops.mesh.primitive_plane_add(size=1); o = bpy.context.object; bpy.ops.object.shade_auto_smooth(angle=math.radians(30)); m = o.modifiers['Smooth by Angle']; near(m['Input_1'], math.radians(30)); o.modifiers.new('S', 'SOLIDIFY').thickness = .1; assert [i.name for i in o.modifiers] == ['S', 'Smooth by Angle']
    off = lambda: max(math.degrees(e.corner_normals[l].vector.angle(p.normal)) for e in [o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()] for p in e.polygons for l in p.loop_indices); assert off() < .1; m['Input_1'] = 3.2; o.update_tag(); bpy.context.view_layer.update(); assert off() > 40; bpy.ops.object.shade_auto_smooth(angle=math.radians(30)); assert len(o.modifiers) == 2 and off() < .1
    said(bpy.ops.export_scene.gltf, filepath=P('as.glb'), export_apply=True); g = Glb(P('as.glb')); assert g.tris() == 12 and g.j['accessors'][g.j['meshes'][0]['primitives'][0]['attributes']['POSITION']]['count'] == 24; bpy.ops.object.shade_smooth(); assert [i.name for i in o.modifiers] == ['S']; session.reset()
def test_fbx_pictures_and_curves():
    import bpy; from xen3d import session; session.reset(); p = P('red.png'); render.save(p, np.full((4, 4, 3), 200, 'u1')); s = x.Scene.current(); s.add('B', uv.smart(M.box(1)), materials=[x.Material('T', texture=p)])
    c = bpy.data.curves.new('Tube', 'CURVE'); c.dimensions = '3D'; c.bevel_depth = .1; c.splines.new('POLY').points.add(1); c.splines[0].points[1].co = (0, 0, 1, 1); o = bpy.data.objects.new('Tube', c); bpy.context.collection.objects.link(o)
    os.makedirs(P('f'), exist_ok=True); said(bpy.ops.export_scene.fbx, filepath=P('f/a.fbx'), path_mode='COPY'); assert os.path.isfile(P('f/red.png')); r = x.Scene.open(P('f/a.fbx')); assert r['Tube'].type == 'MESH' and len(r['Tube'].data.polygons) > 4 and o.type == 'CURVE'
    said(bpy.ops.export_scene.fbx, filepath=P('f/b.fbx'), path_mode='COPY', embed_textures=True); assert open(p, 'rb').read() in open(P('f/b.fbx'), 'rb').read(); session.reset()
def test_bmesh_slots():
    import bmesh; b = bmesh.new(); bmesh.ops.create_cube(b, size=1); v = b.verts.new((0, 0, 0)); r = bmesh.ops.convex_hull(b, input=b.verts[:]); assert r['geom_interior'] == [v] == r['geom_unused']; bmesh.ops.delete(b, geom=r['geom_interior'], context='VERTS'); assert len(b.verts) == 8
    old = [*b.verts, *b.edges, *b.faces]; r = bmesh.ops.duplicate(b, geom=old[::-1]); assert all(r['vert_map'][a].co == a.co and r['vert_map'][r['vert_map'][a]] == a for a in old if isinstance(a, bmesh.types.BMVert)) and len(r['face_map']) == 2 * sum(isinstance(a, bmesh.types.BMFace) for a in old) and all((r['face_map'][a].calc_center_median() - a.calc_center_median()).length < 1e-6 for a in r['face_map']); raises(lambda: r['nothing'], 'geom')
    import bpy; b = bmesh.new(); bmesh.ops.create_cube(b); d = b.verts.layers.deform.verify(); b.verts.ensure_lookup_table(); b.verts[0][d][0] = .5; m = bpy.data.meshes.new('m'); b.to_mesh(m); c = bmesh.new(); c.from_mesh(m); c.from_mesh(m); assert len(c.verts) == 16; bpy.data.meshes.remove(m)
def test_old_names():
    import bpy; m = bpy.data.meshes.new('o'); raises(lambda: m.use_auto_smooth, 'shade_auto_smooth'); raises(lambda: m.calc_normals(), 'up to date'); raises(lambda: bpy.ops.export_scene.obj(filepath='a'), 'wm.obj_export'); bpy.data.meshes.remove(m)
def test_two_documents():
    import bpy; from xen3d import session; session.reset(empty=False); s = x.Scene(); s.add('Arm', M.box(1)); a = bpy.data.actions.new('Wave'); rig.animate(s, 'Arm', 'location', {1: (0, 0, 0), 9: (1, 0, 0)})
    for f in (lambda: setattr(s['Arm'].animation_data, 'action', a), lambda: s['Arm'].evaluated_get(bpy.context.evaluated_depsgraph_get()), lambda: setattr(s['Arm'], 'parent', bpy.data.objects['Camera']), lambda: setattr(s.modifier('Arm', 'BOOLEAN'), 'object', bpy.data.objects['Cube'])): assert 'Scene.current()' in raises(f)
    session.reset()
def test_rig_keeps_places_and_modes():
    s = x.Scene(); o = s.add('B', M.box((.2, .2, 1), center=(0, 0, .5)), matrix=[[1, 0, 0, 3], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]); a = rig.armature(s, 'Rig', {'b': {'head': (0, 0, 0), 'tail': (0, 0, 1)}, 'n': {'head': (0, 0, 0), 'tail': (0, 0, 1), 'deform': False}}, matrix=[[.5, 0, 0, 3], [0, .5, 0, 0], [0, 0, .5, 0], [0, 0, 0, 1]]); was = M.facts(s.mesh('B', world=True))
    rig.skin(s, 'B', 'Rig', 'b'); now = M.facts(s.mesh('B', world=True)); near(was['min'], now['min'], 1e-5); near(was['max'], now['max'], 1e-5); raises(lambda: rig.skin(s, 'B', 'Rig', 'n'), 'deform'); raises(lambda: rig.pose(s, 'Rig', {'b': {'rotation': (1, 0, 0)}}), 'rotate')
    top = lambda: rig.bones(s, 'Rig')['b']['tail']; t = top(); rig.pose(s, 'Rig', {'b': {'rotate': (90, 0, 0)}}); assert np.linalg.norm(np.subtract(top(), t)) > .5; rig.rest(s, 'Rig'); near(top(), t)
    rig.animate(s, 'Rig', 'pose.bones["b"].rotation_euler', {1: (0, 0, 0), 11: (1.5, 0, 0)}, clip='Nod', interpolation='LINEAR'); rig.set_frame(s, 11); assert np.linalg.norm(np.subtract(top(), t)) > .5; raises(lambda: rig.animate(s, 'Rig', 'pose.bones["b"].rotation_quaternion', {1: (1, 0, 0, 0)}), 'already')
    rig.animate(s, 'Rig', 'pose.bones["b"].rotation_euler', {1: (0, 0, 0), 5: (0, 0, 1)}, clip='Turn'); assert set(out(s, 'clips.glb')[0].clips()) == {'Nod', 'Turn'}; rig.animate(s, 'Rig', 'location', {1: (3, 0, 0), 11: (4, 0, 0)}, clip='Nod'); assert len(s.doc.list('Action')) == 2
    raises(lambda: rig.armature(s, 'R', {'a': {'head': (0, 0, 0), 'tail': (0, 0, 1), 'parent': 'b'}, 'b': {'head': (0, 0, 1), 'tail': (0, 0, 2), 'parent': 'a'}}), 'circle'); raises(lambda: rig.armature(s, 'R', {'a': {'head': (0, 0, 0), 'tail': (0, 0, 1)}, 'b': {'head': (0, 0, 2), 'tail': (0, 0, 3), 'parent': 'a', 'connected': True}}), 'connected')
def test_shape_key_interpolation():
    s = x.Scene(); o = s.add('F', M.box(1)); o.shape_key_add(name='Basis'); o.shape_key_add(name='Up'); rig.animate(s, 'F', 'data.shape_keys.key_blocks["Up"].value', {1: 0., 11: 1.}, interpolation='LINEAR'); assert {k.interpolation for c in rig._curves(o.data.shape_keys.key_blocks['Up']) for k in c.keyframe_points} == {'LINEAR'}
def test_cage_fits_the_part():
    base = M.box((1, 1, .1)); low = uv.smart(base, margin=.008); hi = M.union(base, M.transform(M.box((.5, .5, .13)), move=(0, 0, .015))); s = x.Scene(); s.add('Low', low); s.add('High', hi, materials=[x.Material('p', '#ffffff')])
    r, t = said(bake.bake, s, 'Low', 'High', 'normal', size=128); assert not t and r['normal']['inward'] == 0, t; near(bake.reach(s, 'Low', 'High'), .03 * 1.15, 1e-3); r, t = said(bake.bake, s, 'Low', ['High'], ('normal',), size=128, cage_extrusion=.01); assert 'cage_extrusion' in t and r['normal']['inward'] > 100
    big = x.Scene(); k = np.diag([.1, .1, .1, 1.]).tolist(); big.add('Low', low, matrix=k); big.add('High', hi, matrix=k); r, t = said(bake.bake, big, 'Low', 'High', 'normal', size=128); assert not t and r['normal']['inward'] == 0, t  # metres also on a scaled object
    slot = M.cut(M.box((.02, .02, .02)), M.transform(M.box((.01, .04, .02)), move=(0, 0, .006))); s.add('Slot', uv.smart(slot)); s.add('Fine', slot); assert 'another wall' in said(bake.bake, s, 'Slot', 'Fine', 'normal', size=64, cage_extrusion=.02)[1]
    s.add('Bare', base); r, t = said(bake.bake, s, 'Low', 'Bare', ('color', 'roughness'), size=64); assert 'Bare' in t and 'no material' in t; c = r['color']['pixels']; near(c[..., 0].max(), .8, .02); near(r['roughness']['pixels'][..., 0].max(), .5, .02)
def test_orm_of_two_sizes():
    p = lambda n, v: bake.Map(pixels=np.full((n, n, 4), v, 'f4')); o = bake.orm({'ao': p(4, .2), 'roughness': p(8, .6)}); assert o.shape == (8, 8, 4); near(o[0, 0], (51, 153, 0, 255)); raises(lambda: bake.orm({}), 'ao')
def test_unwrap_margin_and_seams():
    gap = lambda m: min(min(c.min(), 1 - c.max()) for c in [np.asarray(X.mesh_array(m, 'a.' + X.mesh_uvs(m)[0][0]))])
    import _xen3d as X; b = M.box((.2, .1, .05)); near(gap(uv.smart(b, margin=.01)), gap(uv.pack(uv.smart(b), margin=.01)), 2e-3); assert gap(uv.smart(b, margin=.01)) > .004
    c = M.cylinder(.05, .2, 48); c = M.name_edges(c, 'seam', M.edges_where(c, angle=30)); m, r = uv.unwrap_report(c); assert not uv.stats(m)['collapsed_faces'] and r['method'] == 'CONFORMAL'; assert 'stretched' in said(uv.unwrap, b)[1]


if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
