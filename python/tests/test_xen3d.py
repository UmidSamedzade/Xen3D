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
    n = 32; hole = M.cut(M.box((2, 2, .5)), M.cylinder(.5, 2, n)); near(vol(hole), .5 * (4 - n / 2 * .25 * math.sin(math.tau / n))); assert check(hole, closed=True) and 'used twice' in str(check(hole, uv=True))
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
            assert r and not r.warnings and r['islands'] == 1, (k, top, r); near(f['size'], [*size, .02], 1e-5); assert max(f3) == 4 and f3.count(3) < .3 * len(f3) and .8 * area * .02 < f['volume'] <= area * .02 * 1.00001, (k, top, f, area * .02)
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


def test_outlines():
    size = lambda o: np.ptp(o, 0); o = M.outline([(-.22, -.2, .06), (0, -.21, '~'), (.22, -.2, .06), (.2, .2, .05), (-.2, .2, .05)], size=(.44, .42), step=.02)
    near(size(o), [.44, .42], 1e-9); assert np.linalg.norm(o - np.roll(o, 1, 0), axis=1).max() <= .0201; near(M.outline([(0, 0), (1, 0), (1, 1), (0, 1)]), [(0, 0), (1, 0), (1, 1), (0, 1)])
    r = M.outline([(0, 0, .1), (1, 0, .1), (1, 1, .1), (0, 1, .1)], segments=32); near(abs((r[:, 0] * np.roll(r[:, 1], -1) - np.roll(r[:, 0], -1) * r[:, 1]).sum()) / 2, 1 - (4 - math.pi) * .01, 1e-4)
    c = M.outline([(math.cos(a), math.sin(a), '~') for a in np.linspace(0, math.tau, 12, endpoint=False)]); near(np.linalg.norm(c, axis=1), np.ones(len(c)), .003); assert len(M.outline([(0, 0, .1), (1, .2, '~'), (.5, 1, '~')])) > 20
    for f in (lambda: M.outline([(0, 0), (1, 0)]), lambda: M.outline([(0, 0, .6), (1, 0, .6), (1, 1), (0, 1)]), lambda: M.outline([(0, 0, 'x'), (1, 0), (1, 1)])):
        try: f(); raise AssertionError('no error')
        except Error: pass


def test_any_outline_makes_a_plate():
    star = [(math.cos(i * math.pi / 5) * (1 if i % 2 else .4), math.sin(i * math.pi / 5) * (1 if i % 2 else .4)) for i in range(10)]; heart = M.outline([(0, 0, .05), (.5, .5, '~'), (.4, .85, '~'), (.15, .85, '~'), (0, .7), (-.15, .85, '~'), (-.4, .85, '~'), (-.5, .5, '~')])
    ring = M.round_corners([(-1, -1), (1, -1), (1, 1), (.2, 1), (.2, .6), (.6, .6), (.6, -.6), (-.6, -.6), (-.6, .6), (-.2, .6), (-.2, 1), (-1, 1)], .05, 5); area = lambda o: abs((o[:, 0] * np.roll(o[:, 1], -1) - np.roll(o[:, 0], -1) * o[:, 1]).sum()) / 2
    for o in (star, heart, ring, M.outline([(0, 0, .05), (1, 0, .05), (.4, .7, .08)]), [(0, 0), (1, 0), (.3, .8)]):
        for r in (0, .01):
            m = M.plate(o, .05, r, grid=16); assert check(m, closed=True, uv=False), check(m, uv=False).problems; assert .93 * area(np.asarray(o)) * .05 < vol(m) < area(np.asarray(o)) * .050001
    rng = np.random.default_rng(5)
    for _ in range(60):  # shapes that nobody would draw: a sound mesh or a clear error
        n = int(rng.integers(3, 9)); a = np.linspace(0, math.tau, n, endpoint=False) + rng.random(n) * 3 / n; q = rng.uniform(.4, 1, n); pts = [(math.cos(x) * y, math.sin(x) * y * .6, '~' if rng.random() < .3 else float(rng.choice([0, .01, .05]))) for x, y in zip(a, q)]
        try: m = M.plate(M.outline(pts), .05, float(rng.choice([0, .003, .01])), segments=int(rng.choice([1, 3])), grid=int(rng.choice([6, 16])))
        except Error: continue
        assert check(m, closed=True, uv=False), (pts, check(m, uv=False).problems)
    try: M.plate([(0, 0), (1, 1), (1, 0), (0, 1)], .1); raise AssertionError('no error')
    except Error as e: assert 'area' in str(e) or 'crosses' in str(e)


def test_stand_and_shading():
    flat = M.plate(M.outline([(-.23, 0, .014), (.23, 0, .014), (.23, .073, .024), (0, .085, '~'), (-.23, .073, .024)]), .022, .004, segments=3, grid=24); r = M.stand(flat, bend=.95, lean=12.7); near(M.facts(r)['size'][2], M.facts(flat)['size'][1], 1e-5); near(M.facts(r)['min'][2], 0, 1e-6)
    assert check(r, closed=True, uv=False); near(vol(r), vol(flat), vol(flat) * .02); p = M.stand([(0, 0), (.2, .04)], bend=.95); near(p, [(0, 0, 0), (.2, -.95 * (1 - math.cos(math.asin(.2 / .95))), .04)]); near(M.facts(r)['size'][0], .46, 1e-5); assert M.stand((.1, .1)).shape == (3,)
    # Without a bend the front faces -Y, and the large faces' normals are not pulled over by the round edges.
    import _xen3d as X
    s = M.stand(flat); n = np.asarray(X.mesh_array(s, 'l.normal')).reshape(-1, 3); f = np.repeat(M.normals(s)[:, 1] < -.9999, [len(q) for q in M.faces(s)]); assert f.any() and n[f, 1].max() < -.9999
    # Bending does not turn the steps of the round edge hard.
    assert not any(a == 'sharp_edge' for a, _, _ in X.mesh_attributes(r)) or not np.asarray(X.mesh_array(M.smooth(r), 'a.sharp_edge')).any()


def test_bars_into_things():
    seat = M.transform(M.plate(M.rounded_rect(.4, .4, .05), .03, .005), move=(0, 0, .4)); foot, top = (.2, -.2, 0), (.14, -.14, .43); leg = M.bar(foot, top, (.012, .018), start_plane=(0, 0, 1), end_in=seat); z = M.facts(leg)['max'][2]; assert .405 < z < .43
    a, b = M.transform(leg, move=(-.4, 0, 0)), leg; at = M.along(foot, top, z=.2); near(at[2], .2); rung = M.bar(at - (.4, 0, 0), at, .008, start_in=a, end_in=b); f = M.facts(rung); assert f['min'][0] > at[0] - .4 - .016 and f['max'][0] < at[0] + .016
    s = scene.Scene(); s.add('Seat', seat); s.add('Left', a); s.add('Right', b); s.add('Rung', rung); r = s.report(); assert r and len(r['joints']) == 3 and not r['floating'] and all(j['depth'] > .004 for j in r['joints']), r
    assert not any(j['through'] for j in r['joints']); s.add('Axle', M.bar((0, 0, .3), (0, 0, .5), .005)); r = s.report(); assert [j['through'] for j in r['joints'] if 'Axle' in (j['a'], j['b'])] == [True] and 'out again' in str(r); s.remove('Axle')
    s.add('Lost', M.transform(M.sphere(.01), move=(0, 0, 1))); r = s.report(100); assert not r and 'over the limit' in r.problems[0] and any('Lost floats free' in w for w in r.warnings) and 'joints' in str(r)
    for f, w in ((lambda: M.bar((0, 0, 1), (0, 0, .5), .01, end_in=seat, depth=.05), 'room'), (lambda: M.bar((1, 0, 1), (1, 0, .5), .01, end_in=seat), 'misses'), (lambda: M.bar((.2, 0, 1), (.2, 0, .5), .01, end_in=seat), 'grazes'), (lambda: M.along((0, 0, 0), (1, 0, 0), z=1), 'never')):
        try: f(); raise AssertionError('no error')
        except Error as e: assert w in str(e), e


def test_files_that_split_vertices():
    d = tempfile.mkdtemp(); s = scene.Scene(); s.add('Box', M.smooth(M.bevel(M.box(), M.edges_where(M.box(), angle=30), .05, 1), 30))
    for e in ('glb', 'fbx', 'stl', 'obj'): p = os.path.join(d, 'a.' + e); io.export(s, p); t = scene.Scene.open(p); r = check(t, closed=True, uv=False); assert r, (e, r.problems); q = next(iter(r['objects'].values())); assert q['closed'] and (e != 'glb' or q['split_verts'] > 20 and 40 < q['sharpest_split'] < 50), (e, q)
    hole = scene.Scene(); hole.add('Open', M.delete_faces(M.box(), [0])); p = os.path.join(d, 'o.glb'); io.export(hole, p); assert not check(scene.Scene.open(p), closed=True, uv=False)


def test_review():
    from xen3d import review
    d = tempfile.mkdtemp(); s = scene.Scene(); s.add('Body', M.plate(M.outline([(0, 0, .1), (1, 0, .1), (.8, .5, .1), (0, .5, .1)]), .2, .02)); s.add('Post', M.bar((.2, .2, 1), (.2, .2, .1), .05, end_in=s.mesh('Body'))); ref = os.path.join(d, 'ref.png')
    a = render.preview(s, [(40, 22)], size=(300, 260), background=(1, 1, 1))[0]; a[200:203, 4:6, :3] = 0; render.save(ref, a); assert (review.read_picture(ref)[..., :3] == a[..., :3]).all()  # with a speck of dirt
    r = review.review(s, os.path.join(d, 'r.png'), ref=ref, size=160); assert abs(r['angle'][0] - 40) < 6 and abs(r['angle'][1] - 22) < 6 and r['likeness'] > .85, (r['angle'], r['likeness']); assert os.path.getsize(os.path.join(d, 'r.png')) > 5000 and any('Post' in x for x in r['legend'])
    assert review.main([]) == 2 and review.main(['x.glb', '--nope']) == 2 and review.main([os.path.join(d, 'none.glb')]) == 3; p = os.path.join(d, 's.xen'); s.save(p); import contextlib, io as txt
    with contextlib.redirect_stdout(txt.StringIO()) as o: assert review.main([p, '--max-tris', '10', '--size', '100', '--out', os.path.join(d, 'q.png')]) == 1
    assert 'over the limit' in o.getvalue() and 'Body - Post' in o.getvalue()


def refuses(*l):
    "Each call must fail with an error that says why."
    for f, w in l:
        try: f(); raise AssertionError('no error: ' + w)
        except Error as e: assert w in str(e), e


def test_joints_with_a_fillet():
    import warnings
    body = M.cylinder(.04, .1); arm = M.bar((0, 0, -.02), (.09, 0, .03), .008); f = M.fuse(body, arm, radius=.006); r = check(f, closed=True, uv=False); assert r and r['islands'] == 1, r.problems
    extra = vol(f) - vol(M.union(body, arm)); assert .3e-6 < extra < 1.5e-6, extra  # what the fillet adds
    hollow = M.cut(f, M.transform(M.cylinder(.036, .1), move=(0, 0, .004)), M.bar((0, 0, -.02), (.1, 0, .0356), .005)); assert check(hollow, closed=True, uv=False) and vol(hollow) < .5 * vol(f)
    rng = np.random.default_rng(2); d = tempfile.mkdtemp(); made = 0
    for i in range(24):  # any direction: a sound solid, also as triangles in a file, or a clear error
        a, b = rng.uniform(-.015, .015, 3), rng.uniform(-1, 1, 3); base = M.sphere(.05) if i % 2 else M.plate(M.rounded_rect(.14, .1, .01), .03, .004)
        with warnings.catch_warnings():
            warnings.simplefilter('ignore')
            try: k = M.fuse(base, M.bar(a, b / np.linalg.norm(b) * .11, .008), radius=.004)
            except Error: continue
        s = scene.Scene(); s.add('A', k); p = os.path.join(d, 'a.glb'); io.export(s, p); assert check(scene.Scene.open(p), closed=True, uv=False), i; made += 1
    assert made > 12, made; refuses((lambda: M.fuse(body, M.transform(arm, move=(1, 0, 0)), radius=.01), 'do not meet'), (lambda: M.fuse(body, arm, radius=0), 'above 0'))


def test_thin_walls():
    pot = M.revolve([(0, 0), (.05, 0, .01), (.05, .08)], wall=.003); r = check(pot, closed=True, uv=False); assert r and r['islands'] == 1; near(M.facts(pot)['size'], [.1, .1, .08], 2e-4); near(vol(pot), math.pi * (.05 ** 2 * .08 - .047 ** 2 * .077), 6e-6)
    for f in (lambda: M.revolve([(.1, 0), (.05, .12)], wall=.001), lambda: M.revolve([(0, .1), (.03, .1, .01), (.06, 0)], wall=.003), lambda: M.revolve([(0, 0), (.1, 0, .02), (.12, .05)], wall=.002, rim=.004), lambda: M.shell(M.rounded_rect(.2, .12, .02), .05, .002, side=[(0, 0, .005), (.008, .04, .004), (.02, .04)]), lambda: M.shell(M.outline([(0, 0, .03), (.2, 0, .03), (.1, .15, '~')]), .04, .002, radius=.004, rim=.003)): assert (r := check(f(), closed=True, uv=False)) and r['islands'] == 1, r.problems
    t = M.shell(M.rounded_rect(.2, .12, .02), .03, .003, radius=.006); near(M.facts(t)['size'], [.2, .12, .03], 2e-4); near(M.facts(t)['min'][2], 0, 1e-6); assert check(t, closed=True, uv=False) and .2 * .12 * .003 < vol(t) < .2 * .12 * .03 * .3
    refuses((lambda: M.revolve([(0, 0), (.1, 0), (0, .1)], wall=.01), 'open end'), (lambda: M.shell(M.rounded_rect(.1, .1, .005), .03, .004, radius=.01), 'tightest corner'))


def test_lines_tubes_and_holes():
    p = M.path([(0, 0, 0), (0, 0, .1, .03), (.1, 0, .1)]); near(p[[0, -1]], [(0, 0, 0), (.1, 0, .1)]); near(np.linalg.norm(p[1:-1] - (.03, 0, .07), axis=1), np.full(len(p) - 2, .03)); near(M.line([(0, 0), (1, 0), (1, 1)]), [(0, 0), (1, 0), (1, 1)])
    t = M.tube([(0, 0, 0), (0, 0, .1, .03), (.1, 0, .1)], .01, rounding=.01); assert check(t, closed=True, uv=False); near(M.facts(t)['max'], [.1, .01, .11], 3e-4); assert check(M.tube([(0, 0, 0, .02), (.1, 0, 0, .02), (.1, .06, 0, .02), (0, .06, 0, .02)], .004, closed=True), closed=True, uv=False)
    strip = M.tube([(0, 0, 0), (.08, 0, 0, .01), (.08, 0, .06)], profile=M.rounded_rect(.003, .03, .0014), up=(0, 1, 0)); assert check(strip, closed=True, uv=False); near(M.facts(strip)['size'][1], .03, 1e-6)
    solid = M.plate(M.rounded_rect(.1, .06, .01), .006, .001); h = M.drill(solid, [(-.04, -.02, .006), (.04, .02, .006)], .0025, sink=.005); assert check(h, closed=True, uv=False); near(vol(solid) - vol(h), 2 * (math.pi * .0025 ** 2 * .006 + math.pi / 3 * .0025 * (.005 ** 2 + .005 * .0025 - 2 * .0025 ** 2)), 3e-8)
    b = M.drill(M.box((.05, .05, .05)), [(0, -.025, 0)], .01, direction=(0, 1, 0), depth=.02); near(vol(b), .05 ** 3 - math.pi * .01 ** 2 * .02, 2.5e-7)
    q = M.place(M.cylinder(.01, .1), (1, 2, 3), z=(1, 0, 0)); near(M.facts(q)['size'][0], .1, 1e-6); near((np.array(M.facts(q)['min']) + M.facts(q)['max']) / 2, (1, 2, 3), 1e-6); lid = M.turn([M.box((.1, .1, .01))], 90, axis=(1, 0, 0), about=(0, .05, 0))[0]; near(M.facts(lid)['size'], [.1, .01, .1], 1e-6); near(M.facts(lid)['max'][1], .055, 1e-6)
    refuses((lambda: M.path([(0, 0, 0), (0, 0, .01, .03), (.1, 0, .1)]), 'does not fit'), (lambda: M.tube([(0, 0, 0), (1, 0, 0)], .1, rounding=.2), 'rounding'))
    m = M.box(.1); assert m.verts.shape == (8, 3) and len(m.faces) == 6 and m.tris == 12 and 'vertices' in repr(m); near(m.size, (.1,) * 3, 1e-6); near(m.bounds[0], (-.05,) * 3, 1e-6)


def test_detail_follows_size():
    n = M.cylinder(.05, .1).tris; small = M.cylinder(.0005, .1).tris; old = M.detail()
    try: M.detail(2e-5); fine = M.cylinder(.05, .1).tris
    finally: M.detail(old)
    assert small < n < fine and M.cylinder(.05, .1, 7).tris == 4 * 7 - 4 and M.cylinder(.05, .1).tris == n


def test_build():
    from xen3d import build
    import contextlib, io as txt
    d = tempfile.mkdtemp(); p = os.path.join(d, 'made.py'); body = """import xen3d as x
from xen3d import mesh as m
print('hello'); s = x.Scene(max_tris=2500)
s.add('Pot', m.revolve([(0, 0), (.05, 0, .01), (.05, .08)], wall=.003), materials=[x.Material('Clay', '#a65')])
s.add('Lid', m.transform(m.sphere(.05), scale=(1, 1, .3), move=(0, 0, .08)))
"""
    def run(text, *a):
        open(p, 'w').write(text); o, e = txt.StringIO(), txt.StringIO()
        with contextlib.redirect_stdout(o), contextlib.redirect_stderr(e): c = build.main([p, '--size', '120x90', '--spp', '1', *a])
        return c, o.getvalue(), e.getvalue()
    old = list(M._DETAIL); argv, path = list(sys.argv), list(sys.path); c, o, e = run(body); assert c == 0 and 'OK' in o and o.count('hello') == 1 and 'made coarser' in o and 'Lid - Pot' in o, (c, o, e); assert M._DETAIL == old
    for f in ('made.xen', 'made.glb', 'made_review.png', 'made_final.png'): assert os.path.getsize(os.path.join(d, f)) > 500, f
    s = scene.Scene.open(os.path.join(d, 'made.glb')); assert sum(s.mesh(n).tris for n in ('Pot', 'Lid')) <= 2500
    c, o, e = run(body + "s.add('Far', m.delete_faces(m.box(.01), [0]))\n", '--no-render'); assert c == 1 and 'NOT OK' in o and 'Far' in o
    c, o, e = run(body + "m.bar((0, 0, 0), (0, 0, 0), 1)\n"); assert c == 1 and 'made.py:6' in e and 'two different points' in e and 'Traceback' not in e, e
    c, o, e = run('import xen3d'); assert c == 1 and 'made no scene' in e, e
    assert sys.argv == argv and sys.path == path and M._DETAIL == old  # nothing of a script stays behind
    with contextlib.redirect_stderr(txt.StringIO()): assert build.main([]) == 2 and build.main(['x.py', '--nope']) == 2


def test_guide_matches():
    "The signatures in the agents' guide are the real ones, and its examples build without a problem."
    import inspect, re
    from xen3d import build, sdf
    import contextlib, io as txt
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..'); t = open(next(p for p in (os.path.join(root, 'docs', 'AGENTS_LITE.md'), os.path.join(root, 'AGENTS.md')) if os.path.exists(p)), encoding='utf8').read(); block = next(b for b in t.split('```')[1::2] if 'm.outline(points' in b); seen = 0
    for name, args in re.findall(r'\bm\.(\w+)\(((?:[^()]|\((?:[^()]|\([^()]*\))*\))*)\)', block):
        if 'which = m.' + name in block: continue
        p = inspect.signature(getattr(M, name)).parameters; seen += 1
        for n, eq, v in re.findall(r'(?:^|, )\*?([a-z_]+)(=((?:[^,()]|\([^()]*\))*))?', args):
            assert n in p, (name, n)
            if v == '...': assert p[n].default is inspect.Parameter.empty, (name, n)  # must be given, by name
            elif eq: assert eval(v) == p[n].default, (name, n, v, p[n].default)
            else: assert p[n].kind is not inspect.Parameter.KEYWORD_ONLY, (name, n, 'goes by name only')
    organic = next(b for b in t.split('```')[1::2] if 'sdf.sphere(radius)' in b); solid = type(sdf.sphere(1))
    for name, args in re.findall(r'(?<![\w])\.?(\w+)\(((?:[^()]|\([^()]*\))*)\)', organic.replace('sdf.', '')):
        f = getattr(sdf, name, None) if name in ('sphere', 'box', 'cylinder', 'cone', 'torus', 'ellipsoid', 'capsule', 'extruded', 'revolved', 'from_mesh') else getattr(solid, name); p = inspect.signature(f).parameters; seen += 1
        for n, v in re.findall(r'(?:^|, )([a-z_]+)=([^,()]+)', args): assert eval(v) == p[n].default, (name, n, v, p[n].default)
        assert len([q for q in p.values() if q.default is q.empty and q.name != 'self']) <= len(re.sub(r'\([^()]*\)', '0', args).split(',')), (name, args)
    assert seen > 45, seen; bracket = M.sheet(M.rounded_rect(.04, .12, .006), .002, holes=[(0, .04, .003)], edge=.0005, bends=[((0, 0), (1, 0), 90, .002)]); assert check(bracket, closed=True, uv=False) and bracket.size[2] > .05
    d = tempfile.mkdtemp()
    for i, b in enumerate(re.findall(r'```python\n(.*?)```', t, re.S)):
        p = os.path.join(d, f'e{i}.py'); open(p, 'w', encoding='utf8').write(b); o = txt.StringIO()
        with contextlib.redirect_stdout(o): assert build.main([p, '--no-render', '--max-tris', '30000']) == 0, o.getvalue()


def test_slow_scripts_are_named():
    import subprocess
    d = tempfile.mkdtemp(); p = os.path.join(d, 'slow.py'); body = "import time\nimport xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene(); s.add('A', m.box(1))\ntime.sleep(%g)\n"
    run = lambda t, *a: (open(p, 'w').write(body % t), subprocess.run([sys.executable, '-c', 'import sys; from xen3d import build; sys.exit(build.main(sys.argv[1:]))', p, '--no-render', *a], capture_output=True, text=True, env={**os.environ, 'PYTHONPATH': sys.path[0]}))[1]
    r = run(20, '--timeout', '4'); assert r.returncode == 3 and 'slow.py:5: time.sleep(20)' in r.stderr and '--timeout' in r.stderr, (r.returncode, r.stderr)
    r = run(5.3); assert r.returncode == 0 and 'in line 5: time.sleep' in r.stdout, (r.stdout, r.stderr)


def test_triangle_limit():
    "Close under the limit, things rounder than the tolerance asks for coarser before large outlines, and never a failure because of a facet size the build chose itself."
    from xen3d import build
    import contextlib, io as txt
    d = tempfile.mkdtemp(); p = os.path.join(d, 'many.py'); body = """import xen3d as x
from xen3d import mesh as m
s = x.Scene(); s.add('Big', m.revolve([(0, 0), (.1, 0, .02), (.08, .1, '~'), (.1, .2)], wall=.004))
s.add('Small', m.join([m.transform(m.sphere(.001), move=(.12 + .003 * i, 0, 0)) for i in range(40)]))
"""
    def made(text, *a):
        open(p, 'w').write(text); o, e = txt.StringIO(), txt.StringIO()
        with contextlib.redirect_stdout(o), contextlib.redirect_stderr(e): c = build.main([p, '--no-render', *a])
        s = scene.Scene.open(os.path.join(d, 'many.glb')) if c == 0 else None; return c, [s.mesh(n).tris for n in ('Big', 'Small')] if s else [], o.getvalue() + e.getvalue()
    c, full, o = made(body); assert c == 0, o; n = sum(full)
    for share in (.8, .5, .3):
        c, t, o = made(body, '--max-tris', str(int(n * share))); assert c == 0 and .7 * n * share <= sum(t) <= n * share, (share, t, n, o)
        assert t[1] / full[1] <= t[0] / full[0] + .02, (share, t, full)
    c, t, o = made(body + "if m._DETAIL[1] > 1.2 and m._DETAIL[1] < 2.2: raise x.Error('only this facet size fails')\n", '--max-tris', str(n // 2)); assert c == 0 and sum(t) <= n // 2 and 'left out' in o, o
    c, t, o = made(body, '--max-tris', '200'); assert c == 1 and 'over the limit' in o and 'stops here' in o, o
    ang = """import xen3d as x
from xen3d import mesh as m
s = x.Scene(); s.add('Ball', m.sphere(.05)); s.add('Block', m.transform(m.cut(m.box((.08, .08, .04)), m.cylinder(.025, .2)), move=(.12, 0, 0))); s.add('Fixed', m.transform(m.sphere(.03, segments=32), move=(0, .12, 0)))
"""
    c, t, o = made(ang.replace('Ball', 'Big').replace('Fixed', 'Small'), '--max-tris', '1600'); assert t[0] >= 360 and t[1] == 960 and 'corners show in the round outlines of' in o and 'Big' in o.split('outlines of')[1] and 'OK, but' in o, (t, o)
    c, t, o = made(ang.replace('Ball', 'Big').replace('Fixed', 'Small')); assert c == 0 and 'corners show' not in o, o


def test_booleans_keep_their_volume():
    "The cleaning after a boolean must not change the shape: flush boxes once lost a third of their volume."
    a = M.box((.1, .1, .02))
    for axis in range(3):
        for d in (.01, .05, .09):
            mv = [0, 0, 0]; mv[axis] = d if axis < 2 else d / 5; b = M.transform(a, move=mv); over = (.1 - d) * .1 * .02 if axis < 2 else .01 * (.02 - d / 5)
            near([vol(M.union(a, b)), vol(M.cut(a, b)), vol(M.intersect(a, b))], [2 * vol(a) - over, vol(a) - over, over], 1e-9); assert check(M.union(a, b), closed=True, uv=False)
    rng = np.random.default_rng(4); S = [lambda: M.box((.1, .1, .02)), lambda: M.cylinder(.03, .05, 24), lambda: M.plate(M.rounded_rect(.1, .08, .01), .02, .003), lambda: M.extrude([(0, 0), (.08, 0), (.08, .03), (.03, .03), (.03, .08), (0, .08)], .02)]
    for i in range(150):
        p, q = S[rng.integers(4)](), M.transform(S[rng.integers(4)](), move=rng.integers(-4, 5, 3) * .01, rotate=(0, 0, float(rng.choice([0, 90, 180, 37])))); op = ('UNION', 'DIFFERENCE', 'INTERSECT')[i % 3]
        near(vol(M.boolean(p, q, op)), vol(M.boolean_report(p, q, op)[0]), 2e-9)


def test_holes_close_to_the_edge():
    rng = np.random.default_rng(1)
    for i in range(150):
        w, h = rng.uniform(.05, 1, 2); r = rng.uniform(.05, .45) * min(w, h); gap = 10 ** rng.uniform(-4, -1.5) * h
        if 2 * r + gap > h: continue
        c = M.circle(r, int(rng.choice([16, 24, 64]))) + [w / 2, r + gap]; d = np.roll(c, -1, 0); a = abs((c[:, 0] * d[:, 1] - c[:, 1] * d[:, 0]).sum() / 2)
        near(vol(M.extrude([(0, 0), (w, 0), (w, h), (0, h)], .02, holes=[c])) / ((w * h - a) * .02), 1, 1e-5)


def test_no_name_twice():
    "A second function of the same name replaces the first without a word."
    import collections, glob, re
    for p in glob.glob(os.path.join(os.path.dirname(os.path.abspath(M.__file__)), '*.py')):
        c = collections.Counter(re.findall(r'^(?:def|class) (\w+)', open(p, encoding='utf8').read(), re.M)); assert max(c.values(), default=0) < 2, (p, [n for n, k in c.items() if k > 1])


if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
