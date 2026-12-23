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


if __name__ == '__main__':
    bad = 0; names = sys.argv[1:]
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):
            try: f(); print('ok  ', n)
            except Exception: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-900:])
    sys.exit(bool(bad))
