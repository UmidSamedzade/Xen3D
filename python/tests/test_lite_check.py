"""Tests of check, report, review and build (round 0.6).  PYTHONPATH=python python python/tests/test_lite_check.py [name ...]"""
import contextlib, io as txt, json, math, os, sys, tempfile, time
import numpy as np
import _xen3d as X
import xen3d as x
from xen3d import Error, build, check, checks, io, mesh as M, render, review, scene, uv

T = M.transform
def words(m, **k): r = check(m, **{'closed': True, **k}); return ' '.join([*r.problems, *r.warnings])
def two(a, b, **k): s = scene.Scene(); s.add('A', a); s.add('B', b); return s.report(**k)
def turned(m):
    s = scene.Scene(); d = s.add('P', M.smooth(m)).data; d.normals_split_custom_set([tuple(-x for x in q.vector) for q in d.corner_normals]); return s


def test_normals_into_the_surface():
    s = turned(M.box(.1)); d = tempfile.mkdtemp()
    for g in (s, s.report, lambda: review.review(s, os.path.join(d, 'r.png'), size=80)): r = check(s) if g is s else g(); assert not r and 'into the surface' in r.problems[0] and 'near (' in r.problems[0], r.problems
    p = os.path.join(d, 'a.glb'); io.export(s, p); r = check(scene.Scene.open(p)); assert not r and 'into the surface' in r.problems[0], r.problems
    assert check(M.smooth(s.mesh('P')), closed=True)  # the cure it names
    for m in (M.smooth(M.box(.1), None), M.smooth(M.cylinder(.001, 1, 8, radius_top=0), None), M.smooth(M.box((1, 1, .001)), None), M.sphere(.1, 6, 3), M.bar((0, 0, 0), (0, 0, .1), .01, rounding=.002), M.flip(M.smooth(M.box(.1)))):
        s = scene.Scene(); s.add('A', m); p = os.path.join(d, 'b.glb'); io.export(s, p); assert check(m)['inward_normals'] == 0 and all(o['inward_normals'] == 0 for o in check(scene.Scene.open(p))['objects'].values())
def test_folded_faces():
    P = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (.5, .0005, 0), (.503, .003, 0)]  # a small triangle turned back over the large face
    r = check(M.from_arrays(P, [(0, 1, 2, 3, 4), (0, 4, 5)][:1] + [(4, 3, 5)])); assert r['folded_faces'] == 1 and 'folded back' in str(r), str(r)
    assert all(check(m)['folded_faces'] == 0 for m in (M.box(.1), M.cylinder(.1, .001), M.cylinder(.01, 1, 32, radius_top=0), M.sphere(.1), M.torus(.1, .01), M.bevel(M.box(.1), M.edges_where(M.box(.1), angle=30), .01, 4)))
def test_overlap_without_crossing():
    b = M.box((.1, .1, .02)); cases = [M.join([b, T(b, move=(.05, 0, 0))]), M.join([M.box((3, 1, 1)), M.box((1, 3, 1))]), *(M.join([h, T(h, scale=(-1, 1, 1))]) for h in (T(M.cylinder(.02, .1, 32), move=(.01, 0, 0)), T(M.sphere(.05), move=(.03, 0, 0)), M.box((.05, .1, .02), (.02, 0, 0))))]
    for i, g in enumerate(cases):
        for q in (g, T(g, rotate=(20, 30, 40), move=(3, 1, 2)), T(g, scale=.001)): assert 'overlap' in words(q) or 'cross' in words(q), i
        u = M.union(*M.separate(T(g, rotate=(20, 30, 40)))); assert check(u, closed=True) and M.facts(u)['volume'] < M.facts(g)['volume'] * .95, i  # the cure it names
    shell = M.join([M.sphere(.1), M.flip(M.sphere(.09))])
    for i, g in enumerate((M.join([b, T(b, move=(.2, 0, 0))]), M.join([b, T(M.box((.1, .05, .02)), move=(0, 0, .02))]), M.join([b, T(M.box((.02, .02, .02)), move=(0, 0, .02))]), shell, M.join([shell, M.sphere(.02)]))):
        for q in (g, T(g, rotate=(20, 30, 40))): assert check(q, closed=True) and not [w for w in check(q).warnings if 'sliver' not in w], (i, str(check(q)))
    assert 'wholly inside' in words(M.join([M.sphere(.1), M.sphere(.02)]))
def test_no_alarm_at_flush_contact():
    b, c = M.box((.1, .1, .02)), M.cylinder(.02, .02, 32)
    for i in range(30): r = np.random.default_rng(i).uniform(0, 360, 3); assert 'cross' not in words(M.cut(T(b, rotate=r), T(c, rotate=r))), i
    assert 'cross' in words(M.join([b, T(b, rotate=(0, 0, 30), move=(0, 0, .0199))]))
def test_places_are_named():
    b = M.box(.1); fan = M.from_arrays([(0, 0, 0), (0, 0, 1), (1, 0, 0), (0, 1, 0), (-1, 0, 0)], [(0, 1, 2), (0, 1, 3), (0, 1, 4)])
    for m in (fan, M.delete_faces(b, [0]), M.join([b, b]), M.join([b, T(b, move=(.05, .05, .05))]), M.from_arrays([*M.verts(b), (1, 1, 1)], M.faces(b))):
        for p in check(m, closed=True).problems: assert 'near (' in p, p


def test_joint_words():
    b = M.box(.1); near = lambda a, c, e=.05: abs(a - c) <= e * c
    for m in (T(b, move=(0, 0, .1)), T(M.cylinder(.02, .04), move=(0, 0, .07)), T(M.box(.04), move=(0, 0, .07))):
        for q in ((0, 0, 0), (20, 30, 40)): r = two(T(b, rotate=q), T(m, np.block([[np.eye(4)]])) if q == (0, 0, 0) else T(m, rotate=q)); j = r['joints'][0]; assert j['depth'] == 0 and not j['through'] and 'touching' in str(r) and not r['floating'], str(r)
    for a, c, d in ((M.box((.3, .02, .02)), M.box((.02, .3, .02), (0, 0, .01)), .01), (M.box((.04, .04, 1)), M.box((.5, .2, .02), (.265, 0, .1)), .005), (b, M.box(.04, (0, 0, .065)), .005), (M.box((.4, .4, .03)), T(M.cylinder(.015, .4), move=(.1, .1, -.205)), .01)):
        r = two(a, c); j = r['joints'][0]; assert near(j['depth'], d) and not j['through'] and f'{d * 1000:.3g}' in str(r), (j, str(r)); assert near(checks.gap(a, c)['penetration'], d)
    for a, c in ((M.cylinder(.05, .005), M.cylinder(.01, .5)), (M.box((.06, .06, .003)), M.cylinder(.005, .2)), (b, M.box((.3, .02, .02)))): r = two(a, c); assert r['joints'][0]['through'] and 'out again' in str(r), str(r)
    r = two(b, M.box((.02, .02, .05))); assert r['joints'][0]['enclosed'] == 'B' and 'wholly inside A' in str(r) and not r.warnings[:-1] and not r['floating'], str(r)
    s = scene.Scene(); s.add('A', b); s.add('B', T(b, move=(0, 0, .1))); s.add('C', T(b, move=(0, 0, .25))); r = check(s, clearance=.001); assert 'A and B touch' in r.problems and not any('C' in p for p in r.problems), r.problems
def test_loose_and_empty():
    top = M.box((.4, .4, .03), (0, 0, .415)); at = [(a, b) for a in (-.15, .15) for b in (-.15, .15)]
    r = two(top, M.join([M.bar((a, b, 0), (a, b, .35 if a < 0 else .41), .015) for a, b in at])); assert any('2 of the 4 pieces of B float free' in w and '50.0 mm from A' in w for w in r.warnings), r.warnings
    r = two(top, M.join([M.bar((a, b, 0), (a, b, .41), .015) for a, b in at])); assert not any('free' in w for w in r.warnings) and len(r['joints']) == 1, r.warnings
    b = M.box(.1); r = two(b, M.delete_faces(b, np.ones(6, bool))); assert not r and 'B: the mesh is empty, it has no faces' in r.problems and 'B' in r['parts']
def test_many_parts_are_fast():
    import time
    s = scene.Scene(); g = M.sphere(.01, 16, 8)
    for i in range(1200): s.add(f'R{i}', T(g, move=(i % 40 * .05, i // 40 * .05, 0)))
    a = time.perf_counter(); r = s.report(); c = check(s); t = time.perf_counter() - a; assert t < 6 and c and len(r['floating']) == 1199 and len(str(r).splitlines()) < 60, (t, len(str(r).splitlines()))


def test_open_and_uv():
    p = M.plane(.1); s = scene.Scene(); s.add('P', p); assert check(p) and check(s) and s.report(closed=False) and not s.report() and not check(p, closed=True); d = tempfile.mkdtemp(); f = os.path.join(d, 'o.xen'); s.save(f)
    with contextlib.redirect_stdout(txt.StringIO()): assert [review.main([f, o, '--size', '80', '--out', os.path.join(d, 'o.png')]) for o in ('--open', '--allow-open')] == [0, 0]
    hole = M.cut(M.box(.1), M.cylinder(.02, .3)); assert check(hole, closed=True) and 'used twice' in str(check(hole, uv=True)) and check(uv.smart(hole), closed=True, uv=True)
    pic = os.path.join(d, 'p.png'); render.save(pic, np.full((8, 8, 4), 200, 'u1')); mat = scene.Material('Pic', texture=pic)
    s = scene.Scene(); s.add('P', M.plate(M.rounded_rect(.1, .1, .01), .01), materials=[mat]); assert any('needs a UV map' in q for q in check(s).problems) and any('needs a UV map' in q for q in s.report().problems) and check(s, uv=False)
    s = scene.Scene(); s.add('P', uv.smart(M.box(.1)), materials=[mat]); assert check(s) and 'uv' in check(s)['objects']['P']


def test_reference_side():
    s = scene.Scene(); s.add('Body', M.box((4, 1.8, .7), (0, 0, .7)), materials=[scene.Material('R', '#b02020')]); s.add('Cab', M.box((2, 1.6, .6), (.3, 0, 1.3)), materials=[scene.Material('R', '#b02020')])
    for i, (a, b) in enumerate([(-1.3, -.9), (1.3, -.9), (-1.3, .9), (1.3, .9)]): s.add(f'W{i}', T(M.cylinder(.38, .25, 32), rotate=(90, 0, 0), move=(a, b, .38)), materials=[scene.Material('K', '#111111')])
    off = lambda a, b: max(abs((a[0] - b[0] + 180) % 360 - 180), abs(a[1] - b[1])); d = tempfile.mkdtemp(); p = os.path.join(d, 'r.png')
    a = render.render(s, [(-35., 20.)], size=(480, 400), samples=4, lens=70, backdrop='light')[0]; f = review.match(s, a); assert off(f, (-35, 20)) <= 8, f  # with its shadow on the floor
    for side in ((-35., -30.), (176., 20.)): f = review.match(s, render.preview(s, [side], size=(300, 260), background='transparent')[0]); assert off(f, side) <= 8 and -180 <= f[0] <= 180, (side, f)
    render.save(p, render.preview(s, [(-35., 20.)], size=(300, 260), background='transparent')[0]); wide = scene.Scene(); wide.add('All', T(M.join(s.mesh(o) for o in s.objects), scale=(1, 1, 1.4)))
    r = review.review(wide, None, ref=p, angle=(-35, 20), size=100); assert r['proportion'] < .9 and any('proportions differ' in n for n in r['legend']), r['legend']
    r = review.review(s, None, ref=p, angle=(-35, 20), size=100); assert abs(r['proportion'] - 1) < .04 and not any('proportions' in n for n in r['legend']) and r['likeness'] > .95, r['legend']
def test_every_kind_of_joint():
    for L in (.3, .02):
        s = scene.Scene(); s.add('Base', M.box((L, L, L * .1)))
        for i in range(6): s.add(f'Pin{i}', T(M.cylinder(L * (.01 + .01 * i), L * .3, 24), move=(L * (-.4 + .16 * i), 0, L * .15)))
        s.add('Twin', T(M.cylinder(L * .01, L * .3, 24), move=(L * -.4, L * .3, L * .15))); s.add('Deep', T(M.cylinder(L * .01, L * .3, 24), move=(L * -.4, -L * .3, L * .11)))
        t = ' '.join(review.review(s, None, size=80)['legend']); assert all(f'Pin{i}' in t for i in range(1, 6)) and '1 alike' in t and 'Deep' in t, t


def test_build_leaves_nothing_old():
    d = tempfile.mkdtemp(); p = os.path.join(d, 'a.py'); good = "import xen3d as x, warnings\nfrom xen3d import mesh as m\ns = x.Scene(); s.add('Box', m.box(.1), materials=[x.Material('A')])\n"; ls = lambda: sorted(os.listdir(d))
    def run(text, *a):
        open(p, 'w').write(text); o, e = txt.StringIO(), txt.StringIO()
        with contextlib.redirect_stdout(o), contextlib.redirect_stderr(e): c = build.main([p, '--size', '120x90', '--spp', '1', *a])
        return c, o.getvalue(), e.getvalue()
    four = ['a.glb', 'a.py', 'a.xen', 'a_final.png', 'a_review.png']; assert run(good)[0] == 0 and ls() == four; review.read_picture(os.path.join(d, 'a_review.png'))
    for bad in (good + 'm.box(', good + 'raise ValueError(1)\n', good + "m.bar((0, 0, 0), (0, 0, 0), 1)\n"): c, o, e = run(bad); assert c == 1 and ls() == four and 'NOT of this script' in e, (ls(), e)  # the last good files stay, and it says whose they are
    assert run(good, '--no-render')[0] == 0 and ls() == ['a.glb', 'a.py', 'a.xen', 'a_review.png'], ls()
    open(os.path.join(d, 'a.glb'), 'ab').write(b'mine'); c, o, e = run(good + 'raise ValueError(1)\n'); assert c == 1 and 'a.glb' in ls() and 'NOT the result' in e, e  # changed by somebody: not touched, but named
    c, o, e = run(good + "warnings.warn('look here')\n"); assert c == 0 and 'read the warnings' in o and 'a.py:4: look here' in o, o


def test_joint_views_see_the_seam():
    "The camera of a joint's close-up has most of the line where the parts meet before it, and near."
    cup = M.revolve([(0, 0), (.035, 0, .006), (.04, .09)], wall=.002); top = T(M.plate(M.rounded_rect(.6, .4, .05), .03, .008), move=(0, 0, -.03))
    for a, b, ends in ((cup, M.tube([(.038, 0, .02), (.07, 0, .02, .012), (.07, 0, .07, .012), (.038, 0, .07)], .004), [(.038, 0, .02), (.0385, 0, .07)]), (top, T(M.sphere(.012), move=(0, -.2, -.015)), [(0, -.2, -.015)]), (top, M.bar((.2, .1, -.4), (.2, .1, -.01), .014), [(.2, .1, -.03)]), (top, cup, [(0, 0, 0)])):
        s = scene.Scene(); s.add('A', a); s.add('B', b); r = s.report(); j = r['joints'][0]; P = [X.BVHTree._of(M.triangulate(q)) for q in (a, b)]; V = [M.verts(q)[np.asarray(X.mesh_array(q, 'l.vertex_index')).reshape(-1, 3).astype(int)] for q in map(M.triangulate, (a, b))]
        size = sorted(M.facts(b)['size']); eye, at, _ = review._crease((P[0], V[0]), (P[1], V[1]), np.array(j['at']), size[0], float(np.linalg.norm(size)), float(np.linalg.norm(r['size'])), X.BVHTree._of(M.join([a, b])))
        assert min(np.linalg.norm(at - np.array(e)) for e in ends) < .035, (at, ends); assert np.linalg.norm(eye - at) < .45
        h = X.BVHTree._of(M.join([a, b])).ray_cast(eye.tolist(), ((at - eye) / np.linalg.norm(at - eye)).tolist()); assert h[0] is not None
def test_room_in_the_limit_is_used():
    "Small rounds get finer when much of the limit is free, coarser when it is not; sizes given by hand stay."
    d = tempfile.mkdtemp(); p = os.path.join(d, 'k.py'); open(p, 'w').write("import xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene(); s.add('Pin', m.bar((0, 0, 0), (0, 0, .3), .004)); s.add('Own', m.transform(m.cylinder(.004, .3, segments=10), move=(.1, 0, 0)))\n")
    n = [build.build(p, max_tris=k, final=False, size=(64, 48)) for k in (100, 20000)]; pin = [r['parts']['Pin']['tris'] for r in n]; assert pin[1] > pin[0] * 1.5 and n[1]['parts']['Own']['tris'] == n[0]['parts']['Own']['tris'] and 'made finer' in ' '.join(n[1]['notes']), pin
def test_folds_are_warned_of():
    "An edge that turns back is a warning: right for a blade, else a fold."
    wedge = M.from_arrays([(0, 0, 0), (.1, 0, 0), (.1, .1, 0), (0, .1, 0), (0, 0, .02), (.1, 0, .02)], [(0, 3, 2, 1), (0, 1, 5, 4), (4, 5, 2, 3), (0, 4, 3), (1, 2, 5)]); r = check(wedge, closed=True); assert r and 'more than 150' in ' '.join(r.warnings), r
    assert all('more than 150' not in ' '.join(check(q).warnings) for q in (M.box(.1), M.cylinder(.05, .1), M.plate(M.rounded_rect(.1, .06, .01), .01, .005)))
def test_fixed_parts_over_the_limit_are_named():
    d = tempfile.mkdtemp(); p = os.path.join(d, 'k.py'); open(p, 'w').write("import xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene(); s.add('Ball', m.sphere(.1, segments=128)); s.add('Leg', m.bar((0, 0, .5), (0, 0, .2), .02))\n")
    r = build.build(p, max_tris=4000, final=False); assert not r and any('Ball' in n and 'stay the same' in n for n in r['notes']), r['notes']
def test_a_corner_turned_inward_is_righted():
    m = M.smooth(M.cut(M.box((.1, .1, .02)), M.cylinder(.02, .1))); n = np.array(X.mesh_array(m, 'l.normal'), 'f8').reshape(-1, 3); good = n.copy(); n[7] = -n[7]; X.set_custom_normals(m, n.tolist(), False); assert check(m, closed=True)['inward_normals'] == 1
    q = M._righted(m); assert check(q, closed=True); o = np.array(X.mesh_array(q, 'l.normal'), 'f8').reshape(-1, 3); assert np.abs(np.delete(o - good, 7, 0)).max() < 1e-3 and o[7] @ good[7] > .7
CHAIR = """import xen3d as x
from xen3d import mesh as m
s = x.Scene()
s.add('Seat', m.transform(m.plate(m.rounded_rect(.44, .42, .06), .05, .018), move=(0, 0, .45)))
s.add('Pad', m.transform(m.revolve([(0, 0), (.09, 0, .02), (.09, .06, .025), (0, .06)]), move=(0, 0, .499)))
for i, (u, v) in enumerate([(-.18, -.17), (.18, -.17), (-.18, .17), (.18, .17)]): s.add(f'Leg {i}', m.bar((u, v, .46), (u * 1.15, v * 1.15, 0), .016, rounding=.004))
for i in (-1, 1): s.add(f'Rail {i}', m.bar((.19 * i, -.19, .25), (.19 * i, .19, .25), .009))
"""
def _widest(m, least):
    "The widest angle between facets that show, of round shapes only."
    a = np.abs(M.edge_angles(m)); E, V = M.edges(m), M.verts(m).astype('f8'); l = np.linalg.norm(V[E[:, 0]] - V[E[:, 1]], axis=1); return float(np.nanmax(np.where((a < 62) & (l > least), a, 0)))
def test_the_limit_is_used():
    "With room left, facets that show get narrower until the limit is nearly full; under a tight one no part falls to corners while others have plenty."
    d = tempfile.mkdtemp(); p = os.path.join(d, 'c.py'); open(p, 'w').write(CHAIR); got = {}
    for lim in (20000, 12000, 5000, 3000):
        r = build.build(p, max_tris=lim, final=False); s = scene.Scene.open(os.path.join(d, 'c.xen')); got[lim] = max(_widest(s.mesh(o), .008) for o in s.objects.values()); n = r['triangles'] if 'triangles' in r else build._count(s)
        assert r and .75 * lim <= n <= lim, (lim, n, r['problems'])
    assert got[20000] < 12 and got[5000] < 31 and got[20000] <= got[12000] <= got[5000] <= got[3000], got
    assert M._SPEND == [] and M._DETAIL == [2e-4, 1.0]
def test_a_full_graphics_card_costs_no_model():
    from xen3d import render as R, Error as E
    d = tempfile.mkdtemp(); p = os.path.join(d, 'k.py'); open(p, 'w').write("import xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene(); s.add('B', m.box(.1))\n"); kept = R.render, R.preview
    def none(*a, device='auto', **k):
        if device == 'cpu': return kept[0](*a, device='cpu', **k)
        raise E('rendering needs 0.37 GB of video memory, but this has 0.30 GB free')
    try:
        R.render = none; r = build.build(p, size=(80, 60), samples=1); assert r and any('reduced one from the CPU' in n for n in r['notes']) and os.path.isfile(os.path.join(d, 'k_final.png'))
        R.preview = none; r = build.build(p, size=(80, 60), samples=1); assert r and any('no review picture' in n for n in r['notes']) and scene.Scene.open(os.path.join(d, 'k.glb')).objects, r['notes']
    finally: R.render, R.preview = kept
def test_joints_inside_a_case_are_seen():
    s = scene.Scene(); s.add('Case', M.box((.12, .12, .12))); s.add('Core', M.cylinder(.012, .05, center=(0, 0, .02))); s.add('Disc', M.cylinder(.03, .006, center=(0, 0, .02)))
    t = '; '.join(review.review(s, None, size=80)['legend']); assert 'Core - Disc, without the parts before it' in t, t
def test_the_limit_search_wants_a_sound_version():
    "A script whose part breaks at some facet sizes gets another one that fits."
    d = tempfile.mkdtemp(); p = os.path.join(d, 'k.py'); open(p, 'w').write("""import xen3d as x
from xen3d import mesh as m
s = x.Scene(); b = m.sphere(.1); n = b.tris
if m._SPEND and .5 < m._SPEND[1] < 2.6: b = m.delete_faces(b, [0])
s.add('Ball', b); [s.add(f'Pin {i}', m.transform(m.cylinder(.01, .1), move=(.09 * (-1) ** i, .02 * i - .05, 0))) for i in range(4)]
""")
    r = build.build(p, max_tris=2400, final=False); assert r, r['problems']
def test_build_takes_close_ups():
    import contextlib, io as text
    d = tempfile.mkdtemp(); p = os.path.join(d, 'k.py'); open(p, 'w').write("import xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene(); s.add('A', m.box(.1))\n")
    def run(*a):
        o = text.StringIO()
        with contextlib.redirect_stdout(o), contextlib.redirect_stderr(o): c = build.main([p, '--no-render', *a])
        return c, o.getvalue()
    c, o = run('--look', 'top=.3,0,.3 0,0,0 25', '--look=.3,.1,0 0,0,0'); assert c == 0 and 'from the left: top, look2' in o and os.path.getsize(os.path.join(d, 'k_look.png')) > 1000, o
    c, o = run('--look', '1,2 3'); assert c == 2 and 'eye, target' in o, o
def test_gaps_are_told():
    s = x.Scene(); s.add('Wheel', M.cylinder(.05, .03)); s.add('Fork', M.transform(M.box((.02, .1, .1)), move=(.0615, 0, 0))); s.add('Peg', M.transform(M.box(.01), move=(0, 0, .02)))
    g = x.gap(s, 'Wheel', 'Fork'); assert abs(g['distance'] - .0015) < 1e-6 and abs(x.gap(s.mesh('Wheel', world=True), s.mesh('Fork', world=True))['distance'] - .0015) < 1e-6
    r = s.report(); assert [(j['a'], j['b']) for j in r['near']] in ([('Wheel', 'Fork')], [('Fork', 'Wheel')]) and 'near, not touching' in str(r) and '1.50 mm' in str(r), r['near']  # the peg touches
    for a in (('Wheel', 'Frok'), (3,)):
        try: x.gap(s, *a); assert 0
        except x.Error as e: assert 'gap:' in str(e)
def _built(text, *a):
    import subprocess
    d = tempfile.mkdtemp(); p = os.path.join(d, 'k.py'); open(p, 'w').write(text); t = time.time()
    r = subprocess.run([*([os.environ['XEN'], 'build'] if os.environ.get('XEN') else [sys.executable, '-W', 'ignore', '-c', 'import sys; from xen3d import build; sys.exit(build.main(sys.argv[1:]))']), p, *a], capture_output=True, text=True, env={**os.environ, 'PYTHONPATH': os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + os.pathsep + os.environ.get('PYTHONPATH', '')}); return r.returncode, r.stdout + r.stderr, time.time() - t, d
def test_the_timeout_holds_for_all_runs_together():
    text = "import time, xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene()\nfor i in range(6): s.add(f'S{i}', m.transform(m.sphere(.05), move=(i * .1, 0, 0)))\nt = time.time()\nwhile time.time() - t < 2: sum(range(1000))\n"
    c, o, t, d = _built(text, '--no-render', '--max-tris', '2500', '--timeout', '3'); assert c == 1 and 'for all runs were up' in o and 'belong to parts' not in o and t < 12 and os.path.isfile(os.path.join(d, 'k.glb')), (c, o, t)  # the first version is there all the same
    c, o, t, d = _built(text.replace('< 2:', '< 60:'), '--no-render', '--timeout', '2'); assert c == 3 and 'stopped after' in o and t < 12, (c, o, t)
def test_large_pictures_wait_for_a_sound_model():
    from PIL import Image
    import _xen3d
    if not _xen3d.gpu_devices(): return
    text = "import xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene(); b = m.box(.1); s.add('A', b)\n"
    for t, size in ((text, (1600, 1200)), (text.replace("s.add('A', b)", "s.add('A', m.delete_faces(b, [0]))"), (1200, 900))): c, o, _, d = _built(t, '--size', '1600x1200'); assert Image.open(os.path.join(d, 'k_final.png')).size == size and ('once the verdict is OK' in o) == (size[0] == 1200), o


if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
