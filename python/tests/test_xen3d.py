"""The native package against known answers. Run: python python/tests/test_xen3d.py (or pytest)."""
import math, os, sys, tempfile
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from _xen3d import LITE  # noqa: E402
from xen3d import Error, bake, check, io, mesh as M, render, scene, sdf, uv  # noqa: E402
if not LITE: from xen3d import rig  # noqa: E402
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
    if LITE: return  # the rest is not in it
    rig.armature(s, 'Rig', {'a': {'head': (0, 0, 0), 'tail': (0, 0, 1)}, 'b': {'head': (0, 0, 1), 'tail': (0, 0, 2), 'parent': 'a', 'connected': True}}); rig.pose(s, 'Rig', {'b': {'rotate': (90, 0, 0)}})
    near(np.abs(rig.bones(s, 'Rig')['b']['tail']), (0, 1, 1), 1e-5)
    rig.animate(s, 'Bar', 'location', {1: (0, 0, 0), 11: (2, 0, 0)}); rig.set_frame(s, 6); near(s['Bar'].location[:], (1, 0, 0), 1e-5)


def test_bake_and_pictures():
    s = scene.Scene(); s.add('Low', uv.smart(M.plane(2)), materials=[scene.Material('Red', (.8, .1, .1), roughness=.3)])
    r = bake.bake(s, 'Low', (), ('color', 'roughness'), size=32, samples=4); near(r['roughness']['pixels'][16, 16, 0], .3, .01); a = render.preview(s, ['top'], size=(64, 48))[0]; b = render.preview(s, ['top'], size=(64, 48))[0]
    assert a.shape == (48, 64, 4) and (a == b).all(); c = a[24, 32]; assert c[0] > 2 * c[1]


if __name__ == '__main__':
    bad = 0
    for n, f in list(globals().items()):
        if n.startswith('test_'):
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    sys.exit(bool(bad))
