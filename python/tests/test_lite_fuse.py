"""Joints with a fillet: sound at every fineness, also in the file and after the usual next steps.   python test_lite_fuse.py [test names]"""
import json, math, os, sys, tempfile, warnings
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np
import _xen3d as X
from xen3d import Error, check, mesh as M, io, scene

def rod(r, a, b, e=.001): return M.revolve([(0, a), (r, a, e), (r, b, e), (0, b)])
def hexagon(flats, r): return M.outline([(flats / math.sqrt(3) * math.cos(math.radians(60 * i)), flats / math.sqrt(3) * math.sin(math.radians(60 * i)), r) for i in range(6)])
def sound(k, what):
    "Closed, no crossing or folded faces: the mesh, and what a .glb holds of it."
    s = scene.Scene(); s.add('A', k); p = os.path.join(tempfile.mkdtemp(), 'a.glb'); io.export(s, p)
    for n, q in (('mesh', k), ('glb', M.weld(scene.Scene.open(p).mesh('A'), 1e-9))): r = json.loads(X.lint(q)); assert r['closed'] and not r['problems'], (what, n, r['problems'])
def steepest(k, near, far):
    "The sharpest inward edge no further than `far` from the points `near`."
    k = M.triangulate(k); g = -np.nan_to_num(M.edge_angles(k)); mid = M.verts(k)[M.edges(k)].mean(1); return max((float(a) for a, p in zip(g, mid) if a > 10 and np.linalg.norm(near - p, axis=1).min() < far), default=0.0)
def seam(a, b): u = M.union(a, b); return M.verts(u)[np.unique(M.edges(u)[M.edges_named(u, 'xen_cut_edge')])]
def each_detail(f):
    old = M.detail()
    try:
        for d in (2e-5, 2e-4, 1.2e-3): M.detail(d); f(d)
    finally: M.detail(old)


def test_fillet_has_the_radius_and_no_steps():
    # a post on a plate: the volume of the fillet is known exactly (its section turned about the axis)
    r, R = .006, .012; area = (1 - math.pi / 4) * r * r; mid = (r ** 3 / 2 - (math.pi / 4 * r ** 3 - r ** 3 / 3)) / area; ideal = 2 * math.pi * (R + mid) * area; off = []
    def go(d):
        plate, post = M.plate(M.rounded_rect(.12, .12, .01), .02, .002), M.transform(M.cylinder(R, .06, segments=192), move=(0, 0, .03)); f = M.fuse(plate, post, radius=r); off.append(abs((M.facts(f)['volume'] - M.facts(M.union(plate, post))['volume']) / ideal - 1)); sound(f, ('post', d)); assert steepest(f, seam(plate, post), .012) < 25
    each_detail(go); assert off[0] < .04 and off[1] < .12, off  # finer facets come nearer to the true fillet
    for tilt in (0, 50):
        for w in (.003, .006, .010):
            body, d = M.sphere(.08), np.array([math.cos(math.radians(tilt)), 0, math.sin(math.radians(tilt))]); a = np.array([.055, 0, 0 if not tilt else -.02]); tube = M.bar(a, a + d * .09, (.012, .0096), rounding=.001); f = M.fuse(body, tube, radius=w); sound(f, (tilt, w)); assert steepest(f, seam(body, tube), 3 * w) < 25, (tilt, w)
def test_flat_faces_stay_flat_and_bands_are_quads():
    f = M.fuse(M.plate(M.rounded_rect(.12, .12, .01), .02, .002), M.bar((0, 0, .01), (.01, 0, .08), .01), radius=.005); f = M.smooth(M.cut(f, M.bar((0, 0, -.01), (.01, 0, .09), .005))); n = M.normals(f); k = np.repeat(np.arange(len(f.faces)), [len(q) for q in f.faces]); c = np.asarray(X.mesh_array(f, 'l.normal')).reshape(-1, 3)
    top = (n[k, 2] > .9999) & (M.verts(f)[np.concatenate(f.faces), 2] > .0199); assert top.sum() > 50 and c[top, 2].min() > math.cos(math.radians(1)); sizes = np.array([len(q) for q in f.faces]); assert (sizes == 4).mean() > .5
def test_named_joints_at_every_detail():
    bulge = lambda k=0: M.revolve([(0, -.017 + k), (.007 - k / 2, -.0165 + k, '~'), (.0175 - k, 0, '~'), (.0095 - k, .015 - k / 2, '~'), (0, .0155 - k)])
    tap = lambda k=0: M.fuse(bulge(k), M.bar((0, 0, 0), (-.045, 0, 0), .0085 - k), M.bar((0, 0, 0), (.045, 0, 0), .0085 - k), M.bar((0, 0, .005), (0, 0, .035), .0065 - k), radius=.003 - k / 2)
    def go(d):
        with warnings.catch_warnings():
            warnings.simplefilter('ignore')
            collar = M.transform(M.plate(hexagon(.027, .0016), .009, .0012, .0012), move=(0, 0, .0155)); sound(M.fuse(rod(.0105, 0, .019), collar, radius=.0015), ('collar', d)); sound(M.fuse(rod(.0105, 0, .03), M.transform(M.extrude(hexagon(.027, 0), .009), move=(0, 0, .0105)), radius=.0015), ('sharp collar', d))
            arms = [M.bar((0, 0, .007), (.03 * math.cos(w), .03 * math.sin(w), .007), .003, rounding=.002) for w in np.radians([20, 110, 200, 290])]; sound(M.fuse(rod(.01, 0, .014, .0015), *arms, radius=.002), ('hub', d)); sound(M.smooth(M.cut(tap(), tap(.0025))), ('tap and its cavity', d))
            body = M.revolve([(0, 0), (.075, 0, .012), (.07, .15, .01), (.05, .16), (0, .16)]); can = M.fuse(body, M.tube([(.03, 0, .03), (.12, 0, .07, '~'), (.2, 0, .19)], (.017, .012, .009)), M.tube([(-.06, 0, .13), (-.13, 0, .15, .03), (-.13, 0, .04, .03), (-.06, 0, .03)], .007), radius=.008); sound(can, ('can', d))
    each_detail(go)
def test_next_steps_after_a_joint():
    for i in range(8):
        g = np.random.default_rng(i); base = M.sphere(.05) if i % 2 else M.cylinder(.04, .1); v = g.uniform(-1, 1, 3) * (1, 1, .3); v /= np.linalg.norm(v); bar = M.bar(v * .01, v * .12, .008); r = float(g.uniform(.003, .007)); f = M.fuse(base, bar, radius=r); sound(f, i)
        s = seam(base, bar); p = s[g.integers(len(s))].astype('f8'); w = g.normal(size=3); w /= np.linalg.norm(w); hollow = M.smooth(M.cut(f, M.transform(base, scale=.86))); sound(hollow, (i, 'hollow')); sound(M.smooth(M.cut(hollow, M.bar(p - w * .2, p + w * .2, .0015))), (i, 'hole through the fillet')); sound(M.drill(f, [p + v * .02], .0012, direction=-v, depth=.01, sink=.002), (i, 'drill')); sound(M.smooth(M.cut(f, M.transform(M.box((.02, .02, .004)), move=p))), (i, 'slot'))
def test_uv_and_materials_go_on():
    a, b = M.set_material(M.cylinder(.04, .1), 1), M.set_material(M.bar((0, 0, 0), (.09, 0, .01), .01), 1); f = M.fuse(M.fuse(a, M.cylinder(.012, .14), radius=.004), b, radius=.004); assert set(M.facts(f)['material_slots']) == {0, 1} and M.facts(f)['uv_maps'] and np.isfinite(M.uvs(f)).all(); assert '_xen_band' not in [k for k, *_ in X.mesh_attributes(f)]
def test_refusals_name_what_to_use():
    import time
    t = time.time()
    try: M.fuse(M.box((.1, .1, .01)), M.bar((0, 0, .005), (.1, 0, .012), .008), radius=.03)
    except Error as e: assert 'does not fit' in str(e) and 'xen3d.sdf' in str(e), e
    else: raise AssertionError('a fillet of 30 mm beside a rod of 8 mm on a plate of 10 mm')
    assert time.time() - t < 10
def test_bent_tapering_tubes():
    "A tube with a list of radii once took a fillet in one place of twelve."
    body = M.revolve([(0, 0), (.05, 0, .012), (.085, .05, '~'), (.08, .1, '~'), (.045, .135), (0, .135)]); kept = list(M._DETAIL); M._DETAIL[:] = [5e-5, 1]
    try:
        for x in (-.05, -.054):
            for seg in (None, 48, 80): q = M.fuse(body, M.tube([(x, 0, .045), (x - .03, 0, .06, '~'), (x - .055, 0, .095, '~'), (x - .075, 0, .135)], [.02, .016, .011, .008], segments=seg), radius=.006); assert check(q, closed=True, uv=False), (x, seg)
        foot = M.revolve([(0, 0), (.06, 0), (.06, .02), (.08, .05, '~'), (.07, .1, '~'), (.03, .13), (0, .13)])
        try: M.fuse(foot, M.tube([(-.0575, 0, .045), (-.0875, 0, .06, '~'), (-.1125, 0, .095, '~'), (-.1325, 0, .135)], [.02, .016, .011, .008], segments=40), radius=.006); assert 0
        except M.Error as e: assert 'near (-0.06' in str(e), e
    finally: M._DETAIL[:] = kept

if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
