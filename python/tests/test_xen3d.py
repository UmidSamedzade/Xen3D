"""The native package against known answers. Run: python python/tests/test_xen3d.py (or pytest)."""
import math, os, sys, tempfile
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from xen3d import Error, bake, check, io, mesh as M, render, rig, scene, sdf, uv  # noqa: E402
near = lambda a, b, tol=1e-5: np.testing.assert_allclose(a, b, atol=tol, rtol=0)
vol = lambda m: M.facts(m)['volume']


def test_booleans():
    a = M.box((2, 2, 2)); b = M.transform(a, move=(1, 1, 1))
    near([vol(M.cut(a, b)), vol(M.union(a, b)), vol(M.intersect(a, b))], [7, 15, 1])
    n = 32; hole = M.cut(M.box((2, 2, .5)), M.cylinder(.5, 2, n)); near(vol(hole), .5 * (4 - n / 2 * .25 * math.sin(math.tau / n))); assert check(hole, closed=True, uv=False) and 'used twice' in str(check(hole))
    _, r = M.boolean_report(a, b); assert r['open_edges'] == 0 and not r['uncertain']


def test_bevel():
    a = .1; b = M.bevel(M.box((1, 1, 1)), M.edges_where(M.box((1, 1, 1)), angle=30), a, 1); w = 1 - 2 * a
    near(vol(b), 1 - 12 * w * a * a / 2 - 8 * (a ** 3 * 5 / 6), 2e-5); assert check(b, closed=True)


def test_shapes():
    near(vol(M.extrude([(0, 0), (2, 0), (2, 1), (0, 1)], .5)), 1); near(vol(M.revolve([(0, 0), (1, 0), (1, 2), (0, 2)], segments=64)), 64 / 2 * math.sin(math.tau / 64) * 2, 1e-4)
    near(vol(M.loft([[(x, y, z) for x, y in M.circle(1, 32)] for z in (0, 1)])), 16 * math.sin(math.tau / 32), 1e-4)
    p = M.bisect(M.box((2, 2, 2)), (0, 0, .5), (0, 0, 1), keep='back'); near(vol(M.fill_holes(p)), 6)
    h = M.mirror(M.transform(M.box((1, 1, 1)), move=(.5, 0, 0))); near(vol(h), 2); assert check(h, closed=True, uv=False)


def test_sdf():
    m = sdf.sphere(1).mesh(.05); near(vol(m), 4 / 3 * math.pi, .02); assert check(m, closed=True)
    near(vol((sdf.box((2, 2, 2)) - sdf.box((1, 1, 3))).mesh(.05)), 6, .05)


def test_uv():
    m = M.box((1, 1, 1)); s = uv.stats(uv.smart(m)); assert s['overlapping_pairs'] == 0 and s['out_of_bounds'] == 0 and s['islands'] == 6 and s['coverage'] > .6
    near(uv.stats(uv.project(m, 'cube'))['uv_area'], 6, 1e-4)


def test_errors():
    for f in (lambda: M.boolean(M.box(), M.box(), 'MINUS'), lambda: M.modify(M.box(), 'BEVEL', widht=1), lambda: scene.Scene()['nope']):
        try: f()
        except (Error, AttributeError, ValueError) as e: assert len(str(e)) > 10
        else: raise AssertionError('no error')
    assert not check(M.plane(1), closed=True)


def test_scene_files_and_rig():
    s = scene.Scene(); s.add('Bar', M.transform(M.box((.2, .2, 2)), move=(0, 0, 1)), materials=[scene.Material('Red', (.8, .1, .1))]); d = tempfile.mkdtemp()
    for x in ('xen', 'glb', 'fbx', 'obj', 'ply', 'stl'):
        f = os.path.join(d, 'a.' + x); s.save(f) if x == 'xen' else io.export(s, f); m = scene.Scene.open(f).mesh('Bar') if x == 'xen' else io.read_mesh(f); near(sorted(M.facts(m)['size']), [.2, .2, 2], 1e-4)
    rig.armature(s, 'Rig', {'a': {'head': (0, 0, 0), 'tail': (0, 0, 1)}, 'b': {'head': (0, 0, 1), 'tail': (0, 0, 2), 'parent': 'a', 'connected': True}}); rig.pose(s, 'Rig', {'b': {'rotate': (90, 0, 0)}})
    near(np.abs(rig.bones(s, 'Rig')['b']['tail']), (0, 1, 1), 1e-5)
    rig.animate(s, 'Bar', 'location', {1: (0, 0, 0), 11: (2, 0, 0)}); rig.set_frame(s, 6); near(s['Bar'].location[:], (1, 0, 0), 1e-5)


def test_bake_and_pictures():
    s = scene.Scene(); s.add('Low', uv.smart(M.plane(2)), materials=[scene.Material('Red', (.8, .1, .1), roughness=.3)])
    r = bake.bake(s, 'Low', (), ('color', 'roughness'), size=32, samples=4); near(r['roughness']['pixels'][16, 16, 0], .3, .01); a = render.preview(s, ['top'], size=(64, 48))[0]; b = render.preview(s, ['top'], size=(64, 48))[0]
    assert a.shape == (48, 64, 4) and (a == b).all(); c = a[24, 32]; assert c[0] > 2 * c[1]


def test_damaged_meshes_are_not_written():
    import subprocess
    import bpy
    nan = float('nan'); d = tempfile.mkdtemp()
    for f in (lambda: M.from_arrays([(0, 0, 0), (1, 0, 0), (0, nan, 0)], [(0, 1, 2)]), lambda: M.deform(M.box(), lambda p: p * np.where(p[:, :1] > 0, np.inf, 1))):
        try: f(); raise AssertionError('no error')
        except Error as e: assert 'vertex 2 is not finite' in str(e) or 'vertex 4 is not finite' in str(e) or 'not finite' in str(e), e
    def spoil(how):
        bpy.ops.wm.read_factory_settings(use_empty=True); me = bpy.data.meshes.new('Seat'); me.from_pydata([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [], [(0, 1, 2, 3)]); o = bpy.data.objects.new('Chair seat', me); bpy.context.scene.collection.objects.link(o)
        if how == 'vertex': me.vertices[2].co = (1, nan, 0)
        elif how == 'index': me.loops[1].vertex_index = 99
        elif how == 'place': o.location.x = nan
        elif how == 'modifier': m = o.modifiers.new('D', 'DISPLACE'); m.strength = 3e38; m.mid_level = 0; me.vertices[2].co.z = 3e38
        return o
    ops = bpy.ops; ways = {'xen': lambda p: ops.wm.save_as_mainfile(filepath=p), 'glb': lambda p: ops.export_scene.gltf(filepath=p), 'gltf': lambda p: ops.export_scene.gltf(filepath=p, export_format='GLTF_SEPARATE'), 'fbx': lambda p: ops.export_scene.fbx(filepath=p),
            'obj': lambda p: ops.wm.obj_export(filepath=p), 'ply': lambda p: ops.wm.ply_export(filepath=p), 'stl': lambda p: ops.wm.stl_export(filepath=p)}
    for how, says in (('vertex', 'vertex 2'), ('index', '99'), ('place', 'location'), ('modifier', 'vertex')):
        for ext, save in ways.items():
            if how == 'modifier' and ext == 'xen': continue  # the file holds the mesh before its modifiers, which is sound
            p = os.path.join(d, f'{how}.{ext}'); open(p, 'w').write('old'); spoil(how); before = set(os.listdir(d))
            for f in (save, lambda p: scene.Scene.current().save(p) if ext == 'xen' else io.export(scene.Scene.current(), p)):
                try: f(p); raise AssertionError(f'{how} {ext}: it was written')
                except (Error, RuntimeError, ValueError) as e: assert 'Chair seat' in str(e) and says in str(e), (how, ext, e)
                assert open(p).read() == 'old' and set(os.listdir(d)) == before, (how, ext, 'files changed')
    spoil(None); [w(os.path.join(d, 'good.' + e)) for e, w in ways.items()]; assert all(os.path.getsize(os.path.join(d, 'good.' + e)) > 80 for e in ways)
    # A script that does not catch it ends with an error.
    r = subprocess.run([sys.executable, '-c', f"import sys; sys.path.insert(0, {sys.path[0]!r}); import bpy; m = bpy.data.meshes.new('M'); m.from_pydata([(0, 0, float('nan'))], [], []); bpy.context.scene.collection.objects.link(bpy.data.objects.new('Bad', m)); bpy.ops.wm.save_as_mainfile(filepath={os.path.join(d, 'x.xen')!r})"], capture_output=True, text=True); assert r.returncode and "'Bad'" in r.stderr and not os.path.exists(os.path.join(d, 'x.xen')), r


def test_slivers():
    n = lambda m: check(m, uv=False)['sliver_tris']
    fan = M.from_arrays([(0, 0, 0), (1, 0, 0)] + [(math.cos(a), math.sin(a), 0) for a in np.linspace(.002, .02, 10)], [(0, i, i + 1) for i in range(1, 11)]); r = check(fan, uv=False); assert r['sliver_tris'] == 10 and r['thinnest_angle'] < .2 and 'sliver' in r.warnings[0] and 'sliver' in str(r) and not any('sliver' in p for p in r.problems)
    rod = M.cylinder(.01, 2, 64); assert check(rod, uv=False)['thinnest_angle'] < .1 and n(rod) == 0 and n(M.triangulate(rod)) == 0 and n(M.sphere(1, 128, 64)) == 0 and n(M.bevel(M.box(), M.edges_where(M.box(), angle=30), .0005, 2)) == 0
    assert bool(check(M.plate([(0, 0), (1, 0), (1, 1), (0, 1)], .1, .01), closed=True, uv=False)) and not check(rod, uv=False).warnings
    s = scene.Scene(); s.add('Fan', fan); assert any(w.startswith('Fan: ') for w in check(s, uv=False).warnings)


def test_plates_and_bars():
    a = np.linspace(0, math.tau, 80, endpoint=False); L = [(0, 0), (1, 0), (1, .4), (.4, .4), (.4, 1), (0, 1)]
    outlines = {'seat': M.round_corners([(-.22, -.21), (.22, -.21), (.206, .21), (-.206, .21)], [.075, .075, .095, .095], 12), 'square': [(0, 0), (1, 0), (1, 1), (0, 1)], 'circle': M.circle(.3, 48), 'turned': M.circle(.3, 48)[::-1], 'triangle': M.round_corners([(0, 0), (1, 0), (.5, .8)], .1, 8), 'L': M.round_corners(L, .06, 5),
                'waist': np.c_[np.cos(a), np.sin(a) * .5 * (1 - .5 * np.exp(-(np.cos(a) / .3) ** 2))], 'door': M.rounded_rect(.8, 2, .005), 'strip': M.rounded_rect(2, .05, .01), 'mixed': M.round_corners([(0, 0), (1, 0), (1, .6), (0, .6)], [.02, .2, .02, 0])}
    for k, o in outlines.items():
        o = np.asarray(o); size = np.ptp(o, 0); area = abs((o[:, 0] * np.roll(o[:, 1], -1) - np.roll(o[:, 0], -1) * o[:, 1]).sum()) / 2
        for top, bottom in ((0, 0), (.004, .002), (.01, .01), (.004, 0)):
            if k == 'door' and top > .004: continue
            m = M.plate(o, .02, top, bottom); r = check(m, closed=True, uv=False); f = M.facts(m); f3 = [len(q) for q in M.faces(m)]
            assert r and not r.warnings and r['islands'] == 1, (k, top, r); near(f['size'], [*size, .02], 1e-5); assert max(f3) == 4 and f3.count(3) < .2 * len(f3) and .8 * area * .02 < f['volume'] <= area * .02 * 1.00001, (k, top, f, area * .02)
            if k != 'waist': assert r['thinnest_angle'] > .2, (k, top, r['thinnest_angle'])
    near(vol(M.plate(outlines['square'], .1)), .1); c = M.verts(M.plate(M.circle(1, 256), .5, .1, segments=16)); near(np.linalg.norm(c[:, :2], axis=1).max(), 1, 1e-4)
    for f in (lambda: M.plate([(0, 0), (1, 0)], .1), lambda: M.plate(M.rounded_rect(1, 1, .02), .2, .05), lambda: M.plate([(0, 0), (1, 0), (2, 0)], .1), lambda: M.plate(M.circle(1), .1, .08), lambda: M.bar((0, 0, 0), (0, 0, 0), .1), lambda: M.bar((0, 0, 0), (0, 0, 1), (.1, 0)), lambda: M.bar((0, 0, 0), (0, 0, 1), .01, rounding=.02)):
        try: f(); raise AssertionError('no error')
        except Error: pass
    b = M.bar((0, 0, 0), (0, 0, 2), .1, segments=64); near(vol(b), 32 * math.sin(math.tau / 64) * .01 * 2, 1e-6); n = np.linalg.norm(M.verts(M.bar((0, 0, 0), (0, 0, 1), (.05, .1), rings=4))[:, :2], axis=1); near([n.min(), n.max()], [.05, .1])
    leg = M.bar((.2, -.19, 0), (.14, -.13, .437), (.012, .0165, .018), rounding=.003, start_plane=(0, 0, 1)); assert check(leg, closed=True, uv=False) and not check(leg, uv=False).warnings; z = np.sort(M.verts(leg)[:, 2]); near(z[:24], z[0], 1e-6); near(z[0], 0, 1e-6)


def test_studio_light():
    s = scene.Scene(); s.add('Ball', M.smooth(M.ico(.5, 4), None)); shot = lambda **k: render.render(s, ['left34'], size=(120, 120), samples=16, device='cpu', **k)[0][..., :3].astype(float)
    a = shot(); ball, back = a[45:55, 50:60].mean(), a[4:12, 4:12].mean(); assert 170 < ball < 235 and ball - back > 45 and a.max() < 245, (ball, back, a.max())
    dark, light = shot(backdrop='dark'), shot(backdrop='light'); assert dark[4:12, 4:12].mean() < 60 and light[4:12, 4:12].mean() > 180 and abs(dark[45:55, 50:60].mean() - ball) < 15
    under = render.render(s, ['bottom'], size=(60, 60), samples=8, device='cpu')[0]; assert np.ptp(under[..., 0].astype(int)) > 25  # the floor does not hide it


if __name__ == '__main__':
    bad = 0
    for n, f in list(globals().items()):
        if n.startswith('test_'):
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    sys.exit(bool(bad))
