"""Shapes from few numbers: sheet metal, bars, lofts, sweeps, plates, thin walls, distance fields. Run: python python/tests/test_lite_shapes.py [name ...]"""
import math, os, sys, warnings
import numpy as np
import _xen3d as X
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from xen3d import Error, check, mesh as M, sdf, uv  # noqa: E402
near = lambda a, b, tol=1e-5: np.testing.assert_allclose(a, b, atol=tol, rtol=0)
vol = lambda m: M.facts(m)['volume']
at = lambda ring, z: np.c_[ring, np.full(len(ring), z)]
Y, H = (0, 1), (1, 0)


def heard(f):
    "What a call gives, and its warnings."
    with warnings.catch_warnings(record=True) as w:
        warnings.simplefilter('always'); r = f()
    return r, ' | '.join(str(i.message) for i in w if issubclass(i.category, UserWarning))
def sound(m, **k): r = check(m, closed=True, uv=False, **k); assert r and not r['open_edges'], r.problems; return m
def refuses(*l):
    "Each call must fail with an error that says why."
    for f, *words in l:
        try: f()
        except Error as e: assert all(w in str(e) for w in words), e
        else: raise AssertionError('no error: ' + words[0])


# ---- sheet metal ----
def rect(w, d, r=0.0): return [(-w / 2, -d / 2, r), (w / 2, -d / 2, r), (w / 2, d / 2, r), (-w / 2, d / 2, r)]
def spine(t, bends, u):
    "The middle line of a sheet bent across x only, walked from x = 0: place (x, z) and direction at u of the pattern."
    way = 1 if u >= 0 else -1; x, z, h, here = 0.0, t / 2, 0.0, 0.0
    for c, a, R in sorted(((p[0], math.radians(a), r + t / 2) for p, _, a, r in bends), reverse=way < 0):
        if c * way < 0: continue
        w = R * abs(a); lo = abs(c) - w / 2; k = max(min(abs(u), lo) - here, 0); x += k * math.cos(h); z += k * math.sin(h); here += k
        if abs(u) <= lo: break
        k = min(abs(u) - lo, w); g = math.copysign(1, a); f = k / R; x += R * g * (math.sin(h + g * f) - math.sin(h)); z += R * g * (math.cos(h) - math.cos(h + g * f)); h += g * f; here = lo + k
    k = max(abs(u) - here, 0); return np.array([(x + k * math.cos(h)) * way, z + k * math.sin(h)]), h * way


def test_sheet_follows_the_bent_line():
    cases = {'flat': ((.08, .04, .005), .002, []), 'L': ((.1, .04, .004), .002, [((.02, 0), Y, 90, .002)]), 'down': ((.1, .04, .004), .002, [((.02, 0), Y, -90, .002)]), 'U': ((.12, .06, .005), .002, [((-.025, 0), Y, 90, .002), ((.025, 0), Y, 90, .002)]), 'Z': ((.12, .06, .005), .002, [((-.025, 0), Y, 90, .002), ((.025, 0), Y, -90, .002)]),
             'hat': ((.2, .04, .004), .0015, [((-.06, 0), Y, -90, .002), ((-.025, 0), Y, 90, .002), ((.025, 0), Y, 90, .002), ((.06, 0), Y, -90, .002)]), 'curl': ((.1, .05, .003), .002, [((.0405, 0), Y, 270, .003)]), 'clip': ((.14, .02, .006), .001, [((.03, 0), Y, 180, .008)]), 'tight': ((.08, .04, .004), .005, [((.02, 0), Y, 90, .001)]), 'panel': ((1, .6, .01), .001, [((-.47, 0), Y, 90, .0015), ((.47, 0), Y, 90, .0015)])}
    for n, ((w, d, r), t, bends) in cases.items():
        for edge in (0, .25 * t, .5 * t):
            holes = [(-.012, 0, .003)] if n != 'panel' else [(-.3, 0, .01)]; m, said = heard(lambda: M.sheet(rect(w, d, r), t, holes=holes, edge=edge, bends=bends)); sound(m); assert not said, (n, said)
            u = np.linspace(-w / 2, w / 2, 3000); mid = np.array([spine(t, bends, x)[0] for x in u]); q = M.verts(m).astype('f8')[:, [0, 2]]; off = np.array([np.linalg.norm(mid - p, axis=1).min() for p in q]); assert off.max() < t / 2 + (w / 3000) + t * .003, (n, edge, off.max() / t)
            o = M.outline(rect(w, d, r)); full = (abs((o[:, 0] * np.roll(o[:, 1], -1) - np.roll(o[:, 0], -1) * o[:, 1]).sum()) / 2 - math.pi * holes[0][2] ** 2) * t; assert .93 * full < vol(m) < 1.002 * full, (n, edge, vol(m) / full)
            (x, y, rad), = holes; (px, pz), g = spine(t, bends, x); ax = np.array([-math.sin(g), 0, math.cos(g)]); v = M.verts(m) - [px, y, pz]; z = v @ ax; gap = np.linalg.norm(v - z[:, None] * ax, axis=1)[abs(z) < t * .51].min(); assert abs(gap / rad - 1) < .01, (n, gap / rad)
            s = uv.stats(m); assert s['overlapping_pairs'] == 0, (n, s)


def test_sheet_flat_faces_stay_flat_in_shading():
    import _xen3d as X
    m = M.sheet(rect(.1, .04, .004), .002, edge=.0005, bends=[((.02, 0), Y, 90, .002)]); n = np.asarray(X.mesh_array(m, 'l.normal')).reshape(-1, 3); size = np.array([len(f) for f in M.faces(m)]); f = np.repeat(M.normals(m), size, 0); big = np.repeat(np.asarray(X.mesh_array(m, 'a.' + M._STRENGTH)) == 16384, size)
    assert big.sum() > 100 and (n[big] * f[big]).sum(1).min() > math.cos(math.radians(.3)) and (n * f).sum(1).min() > .6


def test_sheet_other_patterns():
    r = M.sheet([(-.05, -.03, .002), (-.012, -.03, .001), (-.012, -.05, .002), (.012, -.05, .002), (.012, -.03, .001), (.05, -.03, .002), (.05, .03, .002), (0, .035, '~'), (-.05, .03, .002)], .0015, edge=.0004, holes=[[(-.03, 0, .002), (-.01, 0, .002), (-.01, .01, .002), (-.03, .01, .002)]], bends=[((.03, 0), (.25, 1), 60, .002), ((0, -.036), H, 90, .0015, .04)]); sound(r); assert M.bounds(r)[1][2] > .013
    box = M.sheet([(-.03, -.05), (.03, -.05), (.03, -.03), (.05, -.03), (.05, .03), (.03, .03), (.03, .05), (-.03, .05), (-.03, .03), (-.05, .03), (-.05, -.03), (-.03, -.03)], .001, bends=[((-.032, 0), Y, 90, .001), ((.032, 0), Y, 90, .001), ((0, -.032), H, 90, .001), ((0, .032), H, 90, .001)]); sound(box); assert .018 < M.bounds(box)[1][2] < .02
    near(M.bounds(M.sheet(M.circle(.03, 64), .002))[1], [.03, .03, .002], 1e-6); sound(M.smooth(M.cut(M.sheet(rect(.1, .04), .002, edge=.0005, bends=[((.02, 0), Y, 90, .002)]), M.cylinder(.004, .1, center=(-.03, 0, 0)))))
    for x in (.02, .015, .014, .012, .02 - .0047):  # a hole in the bend, beside it, touching its first row
        sound(M.sheet(rect(.1, .04, .004), .002, edge=.0005, holes=[(x, 0, .003)], bends=[((.02, 0), Y, 90, .002)]))
    rng = np.random.default_rng(7); made = 0
    for _ in range(80):  # any outline, holes and bends: a sound solid or a clear error
        k = int(rng.integers(3, 9)); a = np.sort(rng.uniform(0, math.tau, k)); w = rng.uniform(.025, .06, k); t = float(rng.uniform(.0005, .004)); f = rng.uniform(0, math.pi); d = (math.cos(f), math.sin(f)); q = np.array([-d[1], d[0]])
        o = [(c * math.cos(b), c * math.sin(b), float(rng.choice([0, .002]))) for b, c in zip(a, w)]; hs = [(*rng.uniform(-.014, .014, 2), float(rng.uniform(.0015, .006))) for _ in range(rng.integers(0, 3))]; B = [(tuple(q * c), d, float(rng.uniform(5, 95)) * s, float(rng.uniform(.0005, .004))) for c, s in zip((-.018, .015)[:rng.integers(1, 3)], rng.choice([-1, 1], 2))]
        try: m, said = heard(lambda: M.sheet(o, t, holes=hs, edge=float(rng.choice([0, .2, .5]) * t), bends=B))
        except Error: continue
        made += 1; c = check(m, closed=True, uv=False); assert c or 'through each other' in said and all('cross' in p for p in c.problems), (o, c.problems)
    assert made > 25, made


def test_sheet_says_what_is_wrong():
    b = rect(.08, .04, .004); s = lambda *a, **k: lambda: M.sheet(*a, **k)
    refuses((s(b, .002, edge=.0011), 'edge', '0.001'), (s(b, .002, holes=[(.038, 0, .005)]), 'hole 1', 'crosses'), (s(b, .002, holes=[(0, 0, .005), (.09, 0, .005)]), 'hole 2', 'outside'), (s(b, .002, holes=[(0, 0, .008), (.001, 0, .003)]), 'inside'), (s(b, .002, edge=.001, holes=[(.034, 0, .005)]), 'hole 1', 'narrow'), (s(b, .002, holes=[(0, 0, -1)]), 'hole 1', 'above 0'), (s(b, .002, holes=(0, 0, .005)), 'round hole'),
            (s(b, .002, bends=[((0, 0), Y, 90, 0)]), 'bend 1', 'folds'), (s(b, .002, bends=[((0, 0), Y, 90, .002), ((0, 0), H, 90, .002)]), 'bend 2', 'bend 1'), (s(b, .002, bends=[((0, 0), Y, 90, .002), ((.003, 0), Y, -90, .002)]), 'bend 2', 'bend 1'), (s(b, .002, bends=[((.06, 0), Y, 90, .002)]), 'bend 1', 'cross'), (s(b, .002, bends=[((0, 0), Y, 90, .002, .01)]), 'length'), (s(b, .002, bends=[((0, 0), 90, .002)]), 'bend 1'), (s([(0, 0), (1, 1), (1, 0), (0, 1.2)], .01), 'itself'), (s(rect(.08, .04, .03), .002), 'outline', 'fit'))
    for a in (4, 8, 20): sound(M.sheet(b, .002, bends=[((0, 0), Y, a, .002)])); sound(M.sheet(b, .002, bends=[((0, 0), Y, a, .002)], segments=1))  # bends of a few degrees
    m, said = heard(s(rect(.2, .04), .002, bends=[((-.03, 0), Y, 120, .002), ((.03, 0), Y, 120, .002)])); assert 'through each other, near' in said


def test_sheet_keeps_to_the_triangle_limit():
    f = lambda: M.sheet(rect(.12, .06, .005), .002, edge=.0005, holes=[(a, b, .003) for a in (-.045, .045) for b in (-.02, .02)], bends=[((-.025, 0), Y, 90, .002), ((.025, 0), Y, 90, .002)]).tris; old = list(M._DETAIL)
    try:
        a = f(); M._DETAIL[1] = 4.0; b = f(); M._DETAIL[1] = 20.0; c = f(); assert a > 2 * b > 2 * c, (a, b, c)
    finally: M._DETAIL[:] = old


# ---- bars ----
def test_bar_ends_in_the_wall_it_meets():
    mug = M.revolve([(0, 0), (.04, 0), (.04, .1), (.037, .1), (.037, .004), (0, .004)]); z = .05; x = lambda m: (float(M.bounds(m)[0][0]), float(M.bounds(m)[1][0])); wall = lambda v: .037 < abs(v) < .04
    for s in (.12, .075, .07, .06, .05, .041):
        assert wall(x(M.bar((s, 0, z), (0, 0, z), .004, end_in=mug))[0]) and wall(x(M.bar((0, 0, z), (s, 0, z), .004, start_in=mug))[0]), s
    a, b = x(M.bar((0, 0, z), (.08, 0, z), .003, end_in=mug)); assert abs(a) < 1e-9 and wall(b); a, b = x(M.bar((-.08, 0, z), (.0385, 0, z), .003, end_in=mug)); assert a < -.079 and b > .037  # from inside; its point lies in the far wall
    for e in (.0385, .06): a, b = x(M.bar((-e, 0, z), (e, 0, z), .003, start_in=mug, end_in=mug)); assert a < 0 < b and wall(a) and wall(b)
    slab = M.box((.4, .4, .03)); near([M.bounds(M.bar((0, 0, a), (0, 0, b), .004, end_in=slab))[1][2] for a, b in ((-.035, .045), (-.2, .25))], [0, 0], 1e-6); near(M.bounds(M.bar((0, 0, -.1), (0, 0, 1), .004, end_in=slab, depth=.005))[1][2], -.01, 1e-6)
    refuses((lambda: M.bar((.1, 0, z), (.2, 0, z), .003, end_in=mug), 'misses', 'behind'), (lambda: M.bar((0, 0, 0), (0, 0, 1), .003, end_in=slab), 'start point lies inside'), (lambda: M.bar((0, 0, 1), (0, 0, 0), .003, end_in=M.plane(1)), 'not closed'), (lambda: M.bar((0, 0, 1), (.2, 0, 0), .05, end_in=M.box(.05, (.2, 0, 0))), 'grazes'))


def test_bar_rounding_keeps_the_radius():
    for l, r in ((.02, (.04, .005)), (.03, (.02, .008)), (.1, (.005, .02)), (.5, (.02, .02, .01))): m = sound(M.bar((0, 0, 0), (0, 0, l), r, rounding=.003, segments=64)); near(np.hypot(*M.verts(m)[:, :2].T).max(), max(r), 1e-6); near(M.facts(m)['size'][2], l, 1e-6)


# ---- lofts and sweeps ----
def test_loft_joins_what_lies_across():
    c = M.circle(.02, 32); straight = vol(M.loft([at(c, 0), at(c, .1)]))
    for k in range(4, 32, 5): near(vol(M.loft([at(c, 0), at(np.roll(c, k, 0), .1)])), straight, 1e-9); near(vol(sound(M.loft([at(c, 0), at(np.roll(c[::-1], k, 0), .1), at(c, .2)]))), 2 * straight, 1e-9)
    for w, d, r in ((.04, .04, .008), (.2, .04, .01), (.04, .2, .01), (.3, .02, .009)):  # as good as the best of all ways to number the ring
        q = M.rounded_rect(w, d, r); o = M.circle(.03, len(q)); best = max(vol(M.loft([at(q, 0), at(np.roll(o, k, 0), .1)], align=False)) for k in range(len(q))); near(vol(sound(M.loft([at(q, 0), at(o, .1)]))) / best, 1, .02); near(vol(sound(M.loft([at(o, 0), at(q, .1)]))) / best, 1, .02)
    # What is meant stays: wide against tall is no turn, and a blade that turns little from ring to ring keeps its points.
    wide, tall = c * [2.5, .5], c * [.5, 2.5]; turned = lambda a: c * [2, .3] @ np.array([[math.cos(a), math.sin(a)], [-math.sin(a), math.cos(a)]])
    for rings in ([at(wide, 0), at(tall, .1)], [at(turned(math.radians(10 * i)), .01 * i) for i in range(10)], [at(c * 0, 0), at(c, .05), at(c * 0, .1)]): assert (M.verts(M.loft(rings)) == M.verts(M.loft(rings, align=False))).all()
    refuses((lambda: M.loft([M.circle(.02), M.circle(.03)]), 'x, y, z', 'height'))


def test_sweeps_that_close_and_turn_back():
    t = np.linspace(0, math.tau, 65); ring = np.c_[.05 * np.cos(t), .05 * np.sin(t), 0 * t]; p = M.circle(.005, 16); a = M.sweep(p, ring[:-1], cyclic=True)
    for m in (M.sweep(p, ring, cyclic=True), M.sweep(p, ring), M.sweep(p, ring, scale=np.ones(65)), M.tube(ring, .005, segments=16)): sound(m); assert len(M.verts(m)) == len(M.verts(a)); near(vol(m), vol(a), 1e-10)
    sq = [(0, 0, 0, .02), (.1, 0, 0, .02), (.1, .1, 0, .02), (0, .1, 0, .02)]; near(vol(sound(M.tube(sq + sq[:1], .005, closed=True))), vol(M.tube(sq, .005, closed=True)), 1e-12); near(M.outline([(0, 0, .1), (1, 0, .1), (1, 1, .1), (0, 1, .1), (0, 0, .1)]), M.outline([(0, 0, .1), (1, 0, .1), (1, 1, .1), (0, 1, .1)]))
    hair = lambda a: [(0, 0, 0), (.1, 0, 0), (.1 + .1 * math.cos(math.radians(a)), 0, .1 * math.sin(math.radians(a)))]; sound(M.sweep(M.circle(.005), hair(149))); near(M.facts(M.sweep(M.circle(.01), [(0, 0, 0), (1, 0, 0)], scale=.5))['size'][1], .01, 1e-6)
    refuses((lambda: M.sweep(M.circle(.005), hair(155)), '155 degrees', 'radius'), (lambda: M.sweep(M.circle(.005), hair(180)), 'turns back'), (lambda: M.sweep(p, ring, twist=90), 'twist'), (lambda: M.sweep(p, ring, scale=np.linspace(1, 2, 65)), 'scale'), (lambda: M.sweep(p, [(0, 0), (1, 0)]), 'x, y, z'))


# ---- plates, outlines, extrusions ----
def test_solids_lie_on_their_surface():
    r = np.array([.07, .045, .02])
    for v in (None, .004):
        p = M.verts(sound(sdf.ellipsoid(tuple(r)).mesh(v))).astype('f8'); d = (((p / r) ** 2).sum(1) - 1) / (2 * np.linalg.norm(p / r ** 2, axis=1)); assert np.abs(d).max() < 1.5e-5, d  # they were .2 mm off, which showed as dents
    f = sdf.sphere(.04) - sdf.box(.05, center=(0, 0, .04)); m = sound(f.mesh()); d = np.abs(f.distance(M.verts(m))); assert np.sqrt((d * d).mean()) < 1e-5  # 24 before
    m = sound(sdf.box((.1, .05, .03)).mesh()); near(M.facts(m)['size'], [.1, .05, .03]); near(vol(m), 1.5e-4, 1e-8)
def test_deform_turns_the_shading_along():
    N = lambda m: np.asarray(X.mesh_array(m, 'l.normal'), 'f8').reshape(-1, 3); off = lambda a, b: np.degrees(np.arccos(np.clip((a * b).sum(1), -1, 1))).max()
    ring = [(.03 * math.cos(a), .035 * math.sin(a), 0) for a in np.arange(24) * math.tau / 24]; cone = M.revolve([(0, 0), (.02, 0), (.025, .01), (0, .015)])
    for m in (M.tube(ring, .008, closed=True), M.tube([(0, 0, 0), (.02, .01, 0), (.05, 0, .01)], .004), cone, M.smooth(cone), M.smooth(M.cylinder(.02, .03)), M.smooth(M.plate(M.rounded_rect(.1, .05, .01), .01, .002))):
        assert off(N(M.deform(m, lambda p: p * 1)), N(m)) < .1; q = M.deform(m, lambda p: p[:, [2, 0, 1]]); sound(q); assert off(N(q), N(m)[:, [2, 0, 1]]) < .1 and not check(q).warnings  # hard edges too
    m = M.tube(ring, .008, closed=True); q = sound(M.deform(m, lambda p: np.stack([p[:, 0], p[:, 1], p[:, 2] + 8 * p[:, 0] ** 2], 1)))
    n = N(m); x = M.verts(m)[np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int), 0]; n[:, 0] -= 16 * x * n[:, 2]; assert off(N(q), n / np.linalg.norm(n, axis=1, keepdims=True)) < 3  # what the bend makes of them; 38 degrees off when they stayed
def _fitted(*a, **k):
    "A plate whose radius does not fit: the plate, and the radius that the warning names."
    import warnings
    with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); m = M.plate(*a, **k)
    assert len(w) == 1 and 'it came out' in str(w[0].message), w; t = str(w[0].message); return m, 0.0 if 'came out sharp' in t else float(t.split('came out as ')[1].split(',')[0])
def test_a_radius_that_does_not_fit_gives_way():
    s = M.outline([(np.cos(a) * (.1 if i % 2 else .05), np.sin(a) * (.1 if i % 2 else .05), .004) for i, a in enumerate(np.arange(10) * np.pi / 5)])
    m, r = _fitted(s, .02, .009); sound(m); assert .0035 < r < .0045 and abs(M.facts(m)['volume'] - M.facts(M.plate(s, .02, 'fit'))['volume']) < 1e-6
    m, r = _fitted(M.rounded_rect(.1, .05, .01), .01, .008); sound(m); near(r, .0049, 1e-9); m, r = _fitted(M.rounded_rect(.1, .05, .01), .01, 0, .02); sound(m); assert .008 < r < .01
    m, r = _fitted([(0, 0), (.1, .001), (0, .002)], .02, .004); assert r == 0 and len(np.unique(M.verts(m)[:, 2])) == 2
    refuses((lambda: M.plate(s, -.02, .001), 'above 0'), (lambda: M.plate(s, .02, .003, -.1), 'below'))
def test_plates_with_points_nearly_in_one_place():
    for o in ([(0, 0), (.1, 0), (.1, .1), (2e-5, .1), (0, .1)], [(0, 0), (.1, 0), (.1, .1), (.001, .1), (0, .1)]): m = sound(M.plate(o, .01, .002)); near(M.facts(m)['size'], [.1, .1, .01], 1e-6); near(vol(m), vol(M.plate([(0, 0), (.1, 0), (.1, .1), (0, .1)], .01, .002)), 1e-7)
    for r in (.0199, .01995, .01999, .02): o = M.rounded_rect(.1, .04, r); near(M.facts(sound(M.plate(o, .01, .004)))['size'], [.1, .04, .01], 1e-5); sound(M.shell(o, .02, .002, radius=.004))
    for o in ([(0, 0), (.1, 0), (.1, .099), (.099, .1), (0, .1)], M.rounded_rect(.1, .04, .002)): m, r = _fitted(o, .01, .004); sound(m); assert .001 < r < .004  # the largest that fits, and a word about it


def test_no_face_is_folded_over():
    import json, _xen3d as X
    fold = lambda m: json.loads(X.lint(m))['folded_faces']; assert fold(M.plate(M.outline([(.7754268505284605, .08926761733569152, .05), (-.5284735471342266, .3201599431901834, '~'), (-.3537309427310238, -.43801604877721095)]), .05, .01, segments=3, grid=16)) == 0
    assert fold(M.plate(M.outline([(.4535681830265959, .18122347054562218, .05), (-.18675848913604295, .3560320134181378, .01), (-.5431290649696124, -.11682898292109274, '~'), (.2759082325989477, -.3043843042841928, '~')]), .05, .01, segments=3, grid=6)) == 0
    rng = np.random.default_rng(5); n = 0
    for i in range(60):
        k = int(rng.integers(3, 9)); a = np.linspace(0, math.tau, k, endpoint=False) + rng.random(k) * 3 / k; q = rng.uniform(.4, 1, k); p = [(math.cos(x) * y, math.sin(x) * y * .6, '~' if rng.random() < .3 else float(rng.choice([0, .01, .05]))) for x, y in zip(a, q)]; r, s, g = float(rng.choice([0, .003, .01])), int(rng.choice([1, 3])), int(rng.choice([6, 16]))
        for f in (lambda: M.plate(M.outline(p), .05, r, segments=s, grid=g), lambda: M.shell(M.outline(p), .1, .01, radius=.02, dome=.05), lambda: M.sheet(p, .02, edge=r / 2, holes=[(0, 0, .05)], bends=[((.2, 0), (math.cos(i), math.sin(i)), 60, .03)])):
            try: m = heard(f)[0]
            except Error: continue
            assert fold(m) == 0, (p, r, s, g); n += 1
    assert n > 90, n


def test_rounding_says_when_it_is_less():
    for f in (lambda: M.round_corners([(0, 0), (.4, 0), (.4, .05), (0, .05)], .04), lambda: M.rounded_rect(.4, .05, .04)): _, said = heard(f); assert '0.04 does not fit' in said and '0.025' in said, said
    for f in (lambda: M.rounded_rect(.4, .05, .025), lambda: M.round_corners([(0, 0), (1, 0), (1, .6), (0, .6)], [.02, .2, .02, 0])): assert not heard(f)[1]


def test_extrude_with_a_hole_beside_an_edge():
    rng = np.random.default_rng(0)
    for k in range(40):
        n = int(rng.integers(8, 64)); w = 10 ** rng.uniform(-5, -2); x = rng.uniform(-.3, .3); h = M.circle(.1, n) + (x, .1 + w); m = M.extrude([(-.5, 0), (.5, 0), (.5, .6), (-.5, .6)], .02, [h]); true = (.6 - n / 2 * math.sin(math.tau / n) * .01) * .02
        near(vol(m) / true, 1, 1e-4); assert not check(m, uv=False)['open_edges'] and uv.stats(m)['overlapping_pairs'] == 0, k; near(uv.stats(m)['uv_area'] / M.facts(m)['area'], 1, 1e-3)


def test_stand_bends_evenly():
    for w, h, b, g in ((.14, .6, .12, 6), (.14, .6, .12, None), (.25, .6, .3, 6), (.14, .6, -.12, 6)):
        t = .012; m = sound(M.stand(M.plate(M.outline(rect(w, h, .02)), t, .003, grid=g), bend=b)); assert not check(m, uv=False).warnings; e = M.edges(m); p = M.verts(m).astype('f8'); r = abs(b); c = np.array([0, -b]); mid = (p[e[:, 0]] + p[e[:, 1]])[:, :2] / 2; d = np.linalg.norm(mid - c, axis=1); assert r - t / 2 - .0015 < d.min() and d.max() < r + t / 2 + 1e-5, (w, b, d.min(), d.max())
    refuses((lambda: M.stand(M.plate(M.rounded_rect(.08, .1, .01), .05, .005), bend=.02), 'folds', '0.025'))


def test_stand_finds_points_in_a_leaning_plate():
    for t, l in ((.02, 10), (.02, 25), (.03, 25), (.03, 0)):
        l_ = math.radians(l); tall = .08; flat = M.plate([(-.2, 0), (.2, 0), (.2, tall), (-.2, tall)], t); s = M.verts(M.stand(flat, lean=l)).astype('f8'); h = np.array([.003, .02, .04, .077]); q = M.stand(np.c_[0 * h, h], lean=l, of=flat); up, n = np.array([0, math.sin(l_), math.cos(l_)]), np.array([0, math.cos(l_), -math.sin(l_)]); a, b = s @ up, s @ n
        near(q @ up, a.min() + h / tall * np.ptp(a), 1e-6); near(q @ n, (b.min() + b.max()) / 2, 1e-6); assert ('of=' in heard(lambda: M.stand(np.c_[0 * h, h], lean=l))[1]) == (l > 0)
    assert M.stand((.1, .03), lean=5, of=flat).shape == (3,)


# ---- turned bodies and thin walls ----
def test_revolve_says_when_it_stays_open():
    r = [(.02, 0), (.03, 0), (.03, .01), (.02, .01)]; m, said = heard(lambda: M.revolve(r)); assert 'open' in said and 'repeat the first point' in said; m, said = heard(lambda: M.revolve(r + r[:1])); assert not said; sound(m)
    p = [(0, 0), (1, 0), (1, 1), (0, 1)]; m, said = heard(lambda: M.revolve(p, angle=180, segments=64)); assert not said; near(vol(sound(m)), vol(M.revolve(p, segments=128)) / 2, 1e-4)
    for a, k in (('X', 0), ('y', 1), ('Z', 2), ((1, 0, 0), 0)): near(M.facts(M.revolve([(0, 0), (.1, 0), (0, .5)], axis=a))['size'][k], .5, 1e-6)
    refuses((lambda: M.revolve(p, axis='W'), 'axis'))


def test_walls_thicker_than_the_corner():
    for r in (0, .001, .002, .0039, .004, .0041, .008): near(vol(sound(M.revolve([(0, 0), (.05, 0, r), (.05, .08)], wall=.004))) / (math.pi * (.05 ** 2 * .08 - .046 ** 2 * .076)), 1, .04)
    for r in (0, .001, .002, .004, .006): assert 1.45e-4 < vol(sound(M.shell(M.rounded_rect(.2, .12, .02), .03, .004, radius=r))) < 1.6e-4, r
    rng = np.random.default_rng(1)
    for _ in range(80):
        p = [(0, 0), (.05, 0, float(rng.uniform(0, .01))), (float(rng.uniform(.03, .08)), .04, float(rng.uniform(0, .01))), (float(rng.uniform(.03, .08)), .08)]; w = float(rng.uniform(.001, .008))
        try: m = M.revolve(p, wall=w)
        except Error: continue
        q = M.line(p); skin = math.pi * (np.linalg.norm(np.diff(q, axis=0), axis=1) * (q[1:, 0] + q[:-1, 0])).sum(); assert .75 < vol(sound(m)) / (skin * w) < 1.05, (p, w)


def test_shell_with_a_dome_or_a_curved_rim():
    o = M.rounded_rect(.2, .12, .02)
    for wall, r, d in ((.0015, .006, .012), (.004, .002, -.012), (.002, 0, .02)):
        a, b = sound(M.shell(o, .03, wall, radius=r)), sound(M.shell(o, .03, wall, radius=r, dome=d)); lo, hi = M.bounds(b); near(lo[2], min(-d, 0), 1e-4); near(hi[2], .03, 2e-4); near(vol(b) / vol(a), 1, .09)
        p = M.verts(b); c = p[np.hypot(p[:, 0], p[:, 1]) < .012][:, 2]; near(np.ptp(c), wall, .15 * abs(d))
    f = lambda x, y: .03 + .03 * math.cos(x / .1); m = sound(M.shell(o, f, .002, radius=.005, rim=.002)); p = M.verts(m); near(M.bounds(m)[1][2], .06, 2e-4)
    for x in (-.08, 0, .05): q = p[abs(p[:, 0] - x) < .012]; k = q[q[:, 2].argmax()]; near(k[2], f(k[0], 0), 6e-4)
    refuses((lambda: M.shell(o, .03, .002, dome=.1), 'dome'), (lambda: M.shell(o, lambda x, y: x, .002), 'height function'), (lambda: M.shell(o, f, .002, side=[(0, 0), (0, 1)]), 'not both'))


def test_solids_take_a_center():
    c = (.1, -.2, .3)
    for m in (M.box(.1, c), M.cylinder(.05, .1, center=c), M.sphere(.05, center=c), M.ico(.05, center=c), M.torus(.05, .01, center=c), *(s.mesh(.01) for s in (sdf.box(.1, center=c), sdf.sphere(.05, c), sdf.cylinder(.05, .1, center=c), sdf.torus(.05, .02, center=c), sdf.ellipsoid((.05, .04, .03), center=c), sdf.cone(.05, .03, .1, center=c)))): lo, hi = M.bounds(m); near((lo + hi) / 2, c, .003)


# ---- distance fields ----
def test_sdf_finds_its_own_voxel():
    rod = sdf.sphere(.05) | sdf.capsule((0, 0, 0), (.15, .04, .03), .002); hole = sdf.box((.1, .1, .02)) - sdf.cylinder(.0015, .1, center=(.0211, .0133, 0)); wall = sdf.box((.1, .1, .05)) - sdf.box((.097, .097, .05), center=(0, 0, .002)); smooth = sdf.sphere(.05).blend(sdf.capsule((0, 0, 0), (.15, .04, .03), .02), .02)
    m, said = heard(rod.mesh); assert not said and sound(m) and check(m, uv=False)['islands'] == 1; m, said = heard(hole.mesh); assert not said; near(.0002 - vol(sound(m)), math.pi * .0015 ** 2 * .02, 1e-8); m, said = heard(wall.mesh); assert not said; near(vol(sound(m)) / (.1 * .1 * .05 - .097 * .097 * .048), 1, .02)
    for s, v in ((rod, .004), (rod, .006), (hole, .004), (wall, .0025)): _, said = heard(lambda: s.mesh(v)); assert 'too coarse' in said and 'voxel=' in said, (v, said)
    for s in (smooth, sdf.box((.1, .08, .05)), sdf.box((.1, .08, .05)).rotate((20, 30, 10)), sdf.torus(.05, .01), sdf.sphere(.05).rough(.004, .01), sdf.cone(.05, 0, .1), sdf.box((.02, .02, .1)).twist(20), sdf.sphere(.01).repeat((.03, .03, .03), (3, 3, 1))):
        for v in (None, .003): assert not heard(lambda: s.mesh(v))[1], (s._kind, v)
    a = np.abs(M.edge_angles(smooth.mesh())); assert a.max() < 25, a.max(); assert np.abs(M.edge_angles(sdf.box(.1).mesh())).max() > 80  # smooth where all is smooth, crisp where it has edges
    old = list(M._DETAIL)
    try:
        n = []
        for d in ([4.6e-5, 1.0], [4.6e-5, 4.0], [1.84e-4, 4.0]): M._DETAIL[:] = d; n.append(smooth.mesh().tris)  # the steps that xen build takes
        assert all(a > 1.8 * b for a, b in zip(n, n[1:])), n  # less than small rounds give: a skin loses its shape sooner
        assert not heard(rod.mesh)[1]
    finally: M._DETAIL[:] = old
    refuses((sdf.half_space((0, 0, 1), 0).mesh, 'unbounded'))


def test_many_points_take_no_time():
    "An outline of many points once made the grid of a plate cost the fourth power of their number."
    import time, warnings
    t = np.linspace(0, 2 * np.pi, 1200, endpoint=False); start = time.perf_counter()
    for p in (np.c_[.23 * np.cos(t), .043 * np.sin(t)], np.c_[(.1 + .01 * np.sin(6 * t)) * np.cos(t), (.1 + .01 * np.sin(6 * t)) * np.sin(t)]):
        for r in (0, .004): h = M.plate(p, .022, r); assert check(h, closed=True, uv=False) and len(M.faces(h)) < 25000
    assert time.perf_counter() - start < 12
    with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); M.outline([(np.cos(a), np.sin(a), '~') for a in t[::100]], segments=64); assert 'each stretch' in str(w[0].message)
def test_rings_of_a_repeated_point():
    import warnings
    for a, b in ((0, .004), (.003, .004), (.003, 0)):
        with warnings.catch_warnings(): warnings.simplefilter('error'); q = M.revolve([(.03, 0, a), (.05, 0, b), (.05, .02), (.03, .02), (.03, 0)])
        assert check(q, closed=True, uv=False) and abs(M.facts(q)['volume'] / (np.pi * .02 * (.05 ** 2 - .03 ** 2)) - 1) < .06
def test_round_rims_are_smooth():
    "No hard edge along the bead, at any fineness; the bead meets the wall in one."
    kept = list(M._DETAIL)
    try:
        for d in ([2e-4, 1], [2e-4, 4], [4e-5, .5]):
            M._DETAIL[:] = d
            for q in (M.revolve([(0, 0), (.04, 0, .006), (.05, .08)], wall=.002, rim=.003), M.revolve([(0, 0), (.04, 0, .006), (.05, .08)], wall=.002), M.shell(M.rounded_rect(.1, .08, .015), .08, .0015, radius=.006, rim=.003)):
                e = M.edges(q); v = M.verts(q); hard = np.array(X.mesh_array(q, 'a.sharp_edge')).astype(bool) if any(a == 'sharp_edge' for a, _, _ in X.mesh_attributes(q)) else np.zeros(len(e), bool); top = v[:, 2].max(); assert not hard[(v[e][:, :, 2] > top - .0028).all(1)].any() and check(q, closed=True, uv=False), d
    finally: M._DETAIL[:] = kept
def test_tubes_have_even_rows():
    "Rows close together leave strips on which no fillet holds."
    P = [(0, 0, 0), (.05, 0, .02, '~'), (.09, 0, .08, '~'), (.15, 0, .12)]
    for r in ([.02, .016, .011, .008], (.02, .009), .012):
        for seg in (None, 40):
            q = M.tube(P, r, segments=seg); n = len(M.faces(q)[-1]); v = M.verts(q); c = v[:len(v) // n * n].reshape(-1, n, 3).mean(1); d = np.linalg.norm(np.diff(c, axis=0), axis=1); assert check(q, closed=True, uv=False) and (np.maximum(d[1:], d[:-1]) / np.minimum(d[1:], d[:-1])).max() < 2.2, (r, seg, d)
    for r in (.01, [.01, .014, .01]): assert check(M.tube([(0, 0, 0, '~'), (.08, 0, 0, '~'), (.08, .08, 0, '~'), (0, .08, 0, '~')], r, closed=True), closed=True, uv=False)
    q = M.tube([(0, 0, 0), (.06, 0, 0), (.06, 0, .08)], [.01, .014, .01]); assert np.isclose(M.verts(q)[:, 0].max(), .06 + .012, atol=.003)  # a sharp bend stays one
def test_seats_and_sinks():
    import warnings
    q = M.sphere(.1); p, n = M.on(q, .05, .02); assert abs(np.linalg.norm(p) - .1) < 5e-4 and n @ p / np.linalg.norm(p) > .999
    b = M.box((.1, .1, .1)); assert np.allclose(M.on(b, 0, 0)[0], (0, 0, .05)) and np.allclose(M.on(b, .01, 0, below=0)[0][2], -.05); k = M.place(M.cylinder(.005, .01), *M.on(b, .02, 0)); assert np.isclose(M.bounds(k)[0][2], .045)
    try: M.on(b, 1, 1); assert 0
    except M.Error as e: assert 'no surface' in str(e)
    a = M.plate(M.rounded_rect(.1, .06, .008), .003, .0005)
    for s, deep in ((.0045, False), (.007, True)):
        with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); q = M.drill(a, [(0, 0, .003)], .0025, sink=s, segments=20); assert check(q, closed=True, uv=False) and ('goes right through' in ' '.join(str(x.message) for x in w)) == deep
    from xen3d import sdf
    assert np.isclose(M.facts(sdf.extruded(M.circle(.02), .01).mesh(voxel=.001))['volume'], np.pi * .02 ** 2 * .01, rtol=.05)
    assert check(M.tube([(0, 0, 0), (.1, 0, 0)], profile=[(-.01, 0, '~'), (.01, 0, '~'), (0, .02, '~')]), closed=True, uv=False)
def test_misfits_name_what_fits():
    import re
    for f, k in ((M.outline, [(0, 0, .03), (.05, 0, .04), (.05, .1), (0, .1)]), (M.outline, [(0, 0), (.1, 0, .2), (.1, .1), (0, .1)]), (M.outline, [(0, 0, .03), (.05, .01, '~'), (.06, .05, .05), (0, .05)]), (M.line, [(0, 0), (.05, 0, .06), (.05, .1)]), (M.path, [(0, 0, 0), (.05, 0, 0, .06), (.05, .05, 0)])):
        try: f(k); assert 0, k
        except M.Error as e: t = str(e)
        q = [list(p) for p in k]; found = re.findall(r'([\d.]+) at point (\d+)', t) or [(re.search(r': ([\d.e-]+) would fit', t)[1], 1)]
        for v, i in found: q[int(i)][-1] = float(v)
        f(q); assert all(float(v) > .3 * k[int(i)][-1] for v, i in found), t
    try: M.line([(0, 0), (.05, 0, .04), (.05, .03, .04), (0, .03)]); assert 0
    except M.Error as e: f = float(re.search(r'all radii ([\d.]+) times', str(e))[1]); M.line([(0, 0), (.05, 0, .04 * f), (.05, .03, .04 * f), (0, .03)]); assert f > .3
def test_tube_rows():
    for P in ([(-.2, .2, .4, '~'), (-.3, .25, .2, '~'), (-.25, .1, .05, '~'), (-.4, 0, .02)], [(0, 0, 0), (.1, 0, 0, .03), (.1, .1, 0)]):
        n = [len(M.verts(M.tube(P, .004, segments=8, rows=r))) // 8 for r in (12, 24, 60)]; assert all(abs(a - r - 1) <= 2 for a, r in zip(n, (12, 24, 60))), n; assert check(M.tube(P, .004, rows=40), closed=True, uv=False)
def test_plate_that_fits():
    for o, t in ((M.rounded_rect(.2, .06, .012), .02), (M.outline([(0, 0, .002), (.1, 0, .002), (.1, .05, .002), (0, .05, .002)]), .02), (M.outline([(0, 0, .003), (.1, 0, .003), (.1, .05, .003), (.09, .05, .003), (.09, .01, .004), (.01, .01, .004), (.01, .05, .003), (0, .05, .003)]), .012)):
        q = M.plate(o, t, 'fit'); assert check(q, closed=True, uv=False) and .8 * t * .5 * M.facts(M.plate(o, t))['volume'] > 0; z = np.unique(M.verts(q)[:, 2].round(6)); assert len(z) > 4 and np.isclose(z[-1], t)
    try: M.plate(o, t, 'most'); assert 0
    except M.Error as e: assert 'fit' in str(e)
    for r in (None, .0012, .002, .003): assert abs(M.bounds(M.shell(M.rounded_rect(.2, .06, .012), .13, .0012, radius=.004, rim=r))[1][2] - .13) < 1e-6
def test_a_weld_never_harms():
    import warnings
    a = M.from_arrays([(0, 0, 0), (.1, 0, 0), (.1, .1, 0), (0, .1, 0), (0, 0, 1e-4), (.1, 0, 1e-4), (.1, .1, 1e-4), (0, .1, 1e-4)], [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)])
    with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); b = M.weld(a, 2e-4); assert len(M.verts(b)) == 8 and 'left the mesh as it was' in str(w[0].message)
    assert len(M.verts(M.weld(M.join([M.box(.1)]), 1e-5))) == 8
def test_a_curve_does_not_sink_below_its_points():
    q = M.path([(0, 0, .003, '~'), (.1, 0, .003, '~'), (.2, .03, .003, '~'), (.3, .05, .05, '~'), (.3, .1, .1, '~')]); assert q[:, 2].min() >= .003 - 1e-12 and np.ptp(q[q[:, 0] < .2, 2]) < 1e-12  # a cable on the floor
    r = np.random.default_rng(1)
    for i in range(300):
        n = r.integers(3, 8); p = r.uniform(-1, 1, (n, 3)); p[:, 2] = np.where(r.random(n) < .5, 0, np.abs(p[:, 2])); q = M.path([(*map(float, k), '~') for k in p]); assert q[:, 2].min() >= p[:, 2].min() - 1e-8 and all(np.linalg.norm(q - k, axis=1).min() < 1e-9 for k in p), i
    q = M.line([(0, 0), (1, 0, '~'), (2, 0, '~'), (3, 1, '~'), (3, 2)]); assert abs(q[q[:, 0] <= 2, 1]).max() < 1e-9 and q[:, 1].min() > -1e-9  # three in a row are straight, up to the third
    d = np.diff(M.line([(0, 0), (1, 0, '~'), (2, 0, '~'), (3, 1, '~'), (3, 2)], segments=24), axis=0); d /= np.linalg.norm(d, axis=1)[:, None]; assert np.degrees(np.arccos(np.clip((d[1:] * d[:-1]).sum(1), -1, 1))).max() < 9  # and no kink
    a = np.radians(np.arange(8) * 45); q = M.outline([(np.cos(t), np.sin(t), '~') for t in a]); assert abs(np.linalg.norm(q, axis=1) - 1).max() < .02  # a round one stays round
def test_dense_outlines_cost_no_more():
    a = np.linspace(0, 2 * np.pi, 240, endpoint=False); blob = lambda n: np.c_[.1 * np.cos(a[::n]), .07 * np.sin(a[::n])] * (1 + .08 * np.cos(3 * a[::n]))[:, None]; few = M.facts(M.plate(blob(6), .02, .004))['tris']
    for n in (1, 2): q = M.plate(blob(n), .02, .004); assert check(q, closed=True, uv=False) and M.facts(q)['tris'] < 1.6 * few, (n, few, M.facts(q)['tris'])
    q, p = M.plate(M.rounded_rect(.2, .12, .02, 64), .02, .004), M.plate(M.rounded_rect(.2, .12, .02), .02, .004); assert M.facts(q)['tris'] < 1.3 * M.facts(p)['tris'] and abs(M.facts(q)['volume'] / M.facts(p)['volume'] - 1) < .003
    t, u = np.linspace(np.pi / 2, 3 * np.pi / 2, 28), .003; o = np.concatenate([[(.15, .015)], np.c_[np.cos(t) * .009, np.sin(t) * .015], [(.15, -.015), (.15, -.012)], np.c_[np.cos(t) * .006, np.sin(t) * .012][::-1], [(.15, .012)]]); kept = list(M._DETAIL)  # a book cover
    try:
        for d in (2e-4, 8e-4, 3.2e-3): M._DETAIL[:] = [d, 1]; q = M.plate(o, .22, .001); assert check(q, closed=True, uv=False) and M.facts(q)['tris'] < 900, d
    finally: M._DETAIL[:] = kept
def test_flat_bars_get_an_even_edge_at_their_ends():
    import warnings
    p = M.rounded_rect(.02, .005, .0015); m = M.tube([(0, 0, 0), (.05, 0, 0)], profile=p, rounding=.002); V = M.verts(m); assert np.allclose(np.ptp(V[V[:, 0] < 1e-7], 0), (0, .016, .001), atol=1e-6) and abs(np.ptp(V[:, 0]) - .05) < 1e-7 and check(m, closed=True, uv=False)
    with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); m = M.tube([(0, 0, 0), (.05, 0, 0)], profile=p, rounding=.004); assert .0022 < float(str(w[0].message).split('came out as ')[1].split(',')[0]) < .0025 and check(m, closed=True, uv=False)  # half the height is .0025
    r = np.random.default_rng(6)
    for i in range(60):
        w = r.uniform(.006, .02); h = w * r.uniform(.12, .5); e = h * r.uniform(.1, .48)
        if i % 3 == 0: p = M.rounded_rect(w, h, h * r.uniform(.2, .45))
        elif i % 3 == 1: p = M.outline([(-w / 2, -h / 2, h * .2), (w / 2, -h / 2, h * .2), (w / 2, h / 2, h * .2), (0, h * .1, '~'), (-w / 2, h / 2, h * .2)])
        else: p = M.outline([(-w / 2, -h / 2, h * .1), (w / 2, -h / 2, h * .1), (w / 2, -h * .1, h * .1), (-w / 2 + h * .4, -h * .1, h * .05), (-w / 2 + h * .4, w * .4, h * .1), (-w / 2, w * .4, h * .1)])
        with warnings.catch_warnings(): warnings.simplefilter('ignore'); m = M.tube([(0, 0, 0), (.05, 0, 0, .02), (.05, .04, .03, .015), (.1, .06, .03)], profile=p, rounding=e)
        assert check(m, closed=True, uv=False) and M._turned_back(m) == 0, i
def test_points_in_line_in_the_middle_of_an_s():
    turn = lambda q: (lambda d: np.degrees(np.arccos(np.clip((d[1:] * d[:-1]).sum(1), -1, 1))).max())((lambda d: d / np.linalg.norm(d, axis=1)[:, None])(np.diff(q, axis=0)))
    S = [(0, 0), (.06, .02), (.09, .08), (.12, .14), (.15, .20), (.21, .22)]; assert turn(M.line([(*p, '~') for p in S], segments=16)) < 7 and turn(M.path([(a, 0, b, '~') for a, b in S], segments=16)) < 7  # 10 as a straight stretch
def test_given_points_follow_the_size_and_a_plate_reads_corners():
    o = M.outline(M.circle(.5), size=(.011, .016)); assert len(o) < 40 and np.allclose(np.ptp(o, 0), (.011, .016), atol=1e-12)
    c = [(0, 0, .01), (.1, 0, .01), (.1, .05, .01), (0, .05, .01)]; a, b = M.plate(c, .01, .002), M.plate(M.outline(c), .01, .002); assert M.facts(a)['tris'] == M.facts(b)['tris'] and check(a, closed=True, uv=False)
    try: M.plate(M.outline(c), .01, grid=(48, 10)); assert 0
    except M.Error as e: assert 'one whole number' in str(e)

if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
