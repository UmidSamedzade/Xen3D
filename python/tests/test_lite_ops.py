"""Moving, mirroring, booleans, bevels on cut edges and the edits beside them: right results, or a word that names the cause."""
import os, sys, warnings
sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..'))
import numpy as np
import xen3d as x
from xen3d import Error, check, mesh as M
X = M.X; T = M.transform
warnings.simplefilter('ignore', ResourceWarning)


def heard(f):
    with warnings.catch_warnings(record=True) as w: warnings.simplefilter('always'); r = f()
    return r, [str(i.message) for i in w if issubclass(i.category, UserWarning)]
def quiet(f): r, w = heard(f); assert not w, w; return r
def refuses(f, *words):
    try: f()
    except x.Error as e: assert all(w in str(e) for w in words), str(e); return str(e)
    raise AssertionError('no error')
def inward(m):
    n = np.asarray(X.mesh_array(m, 'l.normal')).reshape(-1, 3); f = np.repeat(M.normals(m), [len(q) for q in M.faces(m)], axis=0); return int(((n * f).sum(1) < 0).sum())
def vol(m): return M.facts(m)['volume']
def sound(m): return M._rims(m) == (0, 0) and not X.self_crossings(m)


def test_mirrored_normals_face_out():
    p = M.plate(M.rounded_rect(.1, .06, .015), .02, .005); b = M.smooth(M.bevel(M.box(.1, (.1, 0, 0)), np.arange(12), .01))
    for q in (T(p, scale=(-1, 1, 1)), T(p, np.diag([1., -1, 1, 1])), M.mirror(b), M.outward(T(b, scale=(1, 1, -1))), M.turn(T(b, scale=(-1, 1, 1)), 30)): assert inward(q) == 0 and vol(q) > 0
    s = x.Scene(); o = s.add('Half', b, matrix=np.diag([-1., 1, 1, 1])); assert inward(s.mesh(o, world=True)) == 0
    f = M.flip(b); assert inward(f) == 0 and vol(f) < 0  # normals go with their faces


def test_seams_add_up():
    b = M.box((.1, .1, .02)); hole = lambda px: T(M.cylinder(.008, .1, 24), move=(px, 0, 0))
    c = M.cut(M.cut(b, hole(-.03)), hole(.03)); assert len(M.edges_named(c, 'xen_cut_edge')) == 96
    r = quiet(lambda: M.bevel(M.cut(b, hole(-.03)), 'xen_cut_edge', .001)); c = M.cut(r, hole(.03)); assert len(M.edges_named(c, 'xen_cut_edge')) == 48  # what is rounded already is no seam any more


def test_parts_that_share_planes_at_a_slant():
    B, r = M.box, np.random.default_rng(5); cheek = B((.02, .08, .01), (.045, 0, 0)); cheek = M.bevel(cheek, M.edges_where(cheek, angle=30), .0015)
    ring = M.cut(B((.1, .1, .02)), M.cylinder(.02, .1, 32)); peg = M.cylinder(.02, .02, 32)
    cases = [(B(.05), B(.05, (0, 0, .05)), 0), (B((.1, .02, .01)), B((.02, .1, .01), (0, 0, .01)), 0), (B(.1), B(.04, (0, 0, .03)), .04 ** 3), (B((.1, .06, .01)), cheek, None), (ring, peg, 0)]
    for a, b, both in cases:
        if both is None: both = vol(a) + vol(b) - vol(M.union(a, b))
        for _ in range(12):
            k = dict(rotate=r.uniform(0, 360, 3), move=r.uniform(-.5, .5, 3)); p, q = T(a, **k), T(b, **k); u = quiet(lambda: M.union(p, q)); assert M._rims(u) == (0, 0) and len(M.separate(u)) == 1 and abs(vol(u) - vol(a) - vol(b) + both) < 1e-4 * vol(a)
            d = heard(lambda: M.cut(p, q))[0]; assert M._rims(d) == (0, 0) and len(M.separate(d)) == 1 and abs(vol(d) - vol(a) + both) < 1e-4 * vol(a)
            i = M.boolean_report(p, q, 'INTERSECT')[0]; assert abs(vol(i) - both) < 1e-4 * vol(a) and (both > 0) == (len(M.faces(i)) > 0)


def test_booleans_without_effect_speak():
    b = M.box((.1, .1, .02)); peg = M.cylinder(.01, .05); far = T(peg, move=(1, 0, 0))
    _, w = heard(lambda: M.cut(b, peg, far)); assert len(w) == 1 and 'tool 2 of 2 misses' in w[0] and '0.94' in w[0]
    _, w = heard(lambda: M.drill(b, [(0, 0, .01), (.2, 0, .01)], .004)); assert len(w) == 1 and w[0].startswith('drill: tool 2')
    _, w = heard(lambda: M.union(b, M.box(.02, (0, 0, .0201)))); assert 'does not meet' in w[0] and '0.0001' in w[0]
    _, w = heard(lambda: M.union(b, M.box(.01))); assert 'nothing was added' in w[0]
    _, w = heard(lambda: M.intersect(b, M.box(1))); assert 'nothing was taken away' in w[0]
    for f, k in ((lambda: M.intersect(b, far), '0.94'), (lambda: M.cut(peg, M.box(.2)), 'cover')): q, w = heard(f); assert len(M.faces(q)) == 0 and len(w) == 1 and 'nothing is left' in w[0] and k in w[0]
    refuses(lambda: M.cut(b, M.delete_faces(b, np.ones(6, bool))), 'part 1', 'no faces')
    quiet(lambda: M.cut(b, peg, peg)); quiet(lambda: M.cut(M.join([b, far]), T(M.box(.2), move=(1, 0, 0))))  # a tool behind another, and one that takes a whole piece, both do something


def test_seam_bevels_reach_their_width():
    hole = lambda r, *at, seg=None, rot=(0, 0, 0): T(M.cylinder(r, .3, seg), rotate=rot, move=at); pl = M.plate(M.rounded_rect(.1, .1, .01), .02, .003); r = np.random.default_rng(1)
    vase = M.revolve([(0, 0), (.03, 0, .004), (.045, .05, '~'), (.025, .11, '~'), (.03, .13)], wall=.004); bent = M.stand(M.plate(M.rounded_rect(.2, .12, .02), .015, .004), bend=.3)
    cases = [(pl, [hole(float(r.uniform(.003, .02)), *r.uniform(-.02, .02, 2), 0, seg=32)]) for _ in range(6)] + [(pl, [M.box((.03, .02, .02), (.004, .003, .023))]), (vase, [T(M.cylinder(.008, .1), rotate=(0, 90, 13), move=(.05, .01, .06))]), (bent, [T(M.cylinder(.008, .2), rotate=(90, 0, 0), move=(q, 0, .06)) for q in (-.05, .04)]), (M.sphere(.04), [hole(.01, .003, .002, 0)])]
    cases += [(M.cylinder(.03, .1, s), [hole(q, 0, 0, .003, seg=g, rot=(90, 0, 7))]) for s in (16, 48, None) for q, g in ((.01, None), (.004, 24))] + [(M.cylinder(.03, .1), [hole(.006, 0, 0, z, rot=(90, 0, 25 * i)) for i, z in enumerate((-.03, 0, .03))])]
    for n, (c, tools) in enumerate(cases):
        for t in tools: c = M.cut(c, t)  # one after the other
        w = {7: .001, 8: .0015}.get(n, (.0005, .001, .002)[n % 3]); o = quiet(lambda: M.bevel(c, 'xen_cut_edge', w, 3)); e = M.edges_named(c, 'xen_cut_edge'); P = M.verts(c).astype('f8'); E = M.edges(c)[e]; a = np.radians(180 - M.edge_angles(c)[e]); l = np.linalg.norm(P[E[:, 0]] - P[E[:, 1]], axis=1) > 1e-4
        d = np.array([q[0] for q in M.nearest(o, P[E].mean(1))]) / (w * np.tan(a / 2) * (1 / np.sin(a / 2) - 1)); assert sound(o) and d[l].min() > .75 and d[l].max() < 1.6, (n, w, d[l].min(), d[l].max()); assert vol(o) < vol(c) and M._turned_back(o) <= M._turned_back(c), n


def test_bevels_that_do_not_fit_say_what_does():
    p = M.cut(M.box((.1, .1, .02)), T(M.cylinder(.01, .1, 32), move=(.039, 0, 0))); q, w = heard(lambda: M.bevel(p, 'xen_cut_edge', .002, 3)); assert sound(q) and M.verts(q)[:, 0].max() < .05 + 1e-7 and len(w) == 1
    fit = float(w[0].split('width=')[1].split()[0]); assert .0003 < fit < .001; quiet(lambda: M.bevel(p, 'xen_cut_edge', fit * .99, 3))
    s = M.box((.1, .1, .004)); q = quiet(lambda: M.bevel(s, np.arange(12), .002, 3)); v = M.verts(q); assert sound(q) and len(np.unique(v.round(6), axis=0)) == len(v)
    refuses(lambda: M.bevel(s, np.arange(12), 0), 'above 0'); refuses(lambda: M.bevel(s, [], .001), 'no edges')


def test_bevel_returns_a_sound_mesh_or_an_error():
    r = np.random.default_rng(4); seen = set()
    for n in range(24):
        g = int(r.choice([16, 32, 64])); at = lambda q: T(q, rotate=r.uniform(0, 180, 3), move=r.uniform(-.008, .008, 3)); a, b = [(M.box(.06), M.cylinder(.012, .15, g)), (M.sphere(.035, g, g // 2), M.cylinder(.012, .12, g)), (M.cylinder(.025, .1, g), M.sphere(.03, g, g // 2))][n % 3]
        u = heard(lambda: (M.union if n % 2 else M.cut)(a, at(b)))[0]
        try: q, w = heard(lambda: M.bevel(u, 'xen_cut_edge', .001, 3))
        except x.Error as e: assert 'width=' in str(e) or 'cannot be rounded' in str(e), e; assert n % 2 == 0 or 'm.fuse' in str(e) or 'width=' in str(e), e; seen.add('error'); continue
        assert not M._worse(u, q), n; seen.add('rounded')
    assert seen == {'error', 'rounded'}


def test_plate_holes_beside_a_grid_line():
    pl = M.plate(M.rounded_rect(.1, .1, .01), .02, .003)
    for n in (2, 33, 32, 7):  # the first two put a corner of the hole 10 and 32 um from a line of the plate's grid
        g = np.random.default_rng(n); r = float(g.uniform(.003, .02)); c = M.cut(pl, T(M.cylinder(r, .1, 32), move=(*g.uniform(-.02, .02, 2), 0))); q = quiet(lambda: M.bevel(c, 'xen_cut_edge', .001, 3)); assert sound(q) and not M._worse(c, q) and vol(q) < vol(c)


def test_flush_volumes_are_exact():
    a, b = M.box((.1, .1, .02)), M.box((.1, .1, .02), (.05, 0, 0)); assert np.isclose(vol(M.union(a, b)), .0003, rtol=1e-6) and np.isclose(vol(M.cut(a, b)), .0001, rtol=1e-6)
    r = np.random.default_rng(3); c, d = M.cylinder(.005, .005, 24), T(M.cylinder(.025, .015, 24), move=(0, 0, -.01))
    for _ in range(12): k = dict(rotate=r.uniform(0, 360, 3), move=r.uniform(-.04, .04, 3)); assert abs(vol(M.union(T(c, **k), T(d, **k))) - vol(c) - vol(d)) < 1e-4 * vol(c)


def test_mirror_gives_both_halves():
    for b in (M.sphere(.05), M.box(.1), M.plate(M.rounded_rect(.1, .1, .02), .02, .004)):
        h = T(b, move=(.045, 0, 0)); q = quiet(lambda: M.mirror(h)); assert len(M.separate(q)) == 1 and sound(q) and np.isclose(np.ptp(M.verts(q)[:, 0]), .19, atol=1e-6)
    q = quiet(lambda: M.mirror(M.box(.1, (.05, 0, 0)), 'x')); assert np.isclose(vol(q), .002) and len(M.separate(q)) == 1; assert len(M.separate(M.mirror(M.box(.1, (.1, 0, 0))))) == 2
    _, w = heard(lambda: M.mirror(M.plane(1))); assert 'over the mirror plane' in w[0]


def test_edits_say_what_is_wrong():
    b = M.box(.1, (.1, 0, 0)); c = M.cylinder(.02, .05, 12)
    assert {len(M.edges_where(q, angle=30)) for q in (c, T(c, rotate=(10, 20, 30)), T(c, rotate=(0, 77, 13)))} == {24}
    refuses(lambda: T(b, (0, 0, 1)), 'move='); refuses(lambda: T(b, rotate=90), 'rotate=(0, 0, 90)'); refuses(lambda: M.array(b, 3, .2), 'step'); refuses(lambda: M.array(b, 0, (1, 0, 0)), 'count'); refuses(lambda: M.join(b, b), '[a, b]'); refuses(lambda: M.mirror(b, 'W'), 'axis')
    assert len(M.separate(M.radial(b, 3, 'z'))) == 3 and len(M.separate(M.radial(b, 1, angle=90))) == 1
    refuses(lambda: M.symmetrize(b), '+X'); assert np.isclose(vol(M.symmetrize(b, '+X')), .002); s = M.sphere(.1, 64, 32); refuses(lambda: M.decimate(s, 500), '500 /'); assert M.facts(M.decimate(s, .5))['tris'] < 2100
    refuses(lambda: M.deform(b, lambda p: None), 'return'); refuses(lambda: M.deform(b, lambda p: p.T), 'turned round'); refuses(lambda: M.deform(b, lambda p: (p[0], p[1], p[2])), 'all points at once')
    def tall(p): p[:, 2] *= 2
    assert np.isclose(M.facts(M.deform(b, tall))['size'][2], .2)
    q, w = heard(lambda: M.weld(M.join([M.box(.1), M.box(.1, (.1, 0, 0))]))); assert 'union' in w[0] and M._rims(q) == (0, 0)


def test_walls_and_borders():
    b = M.box((.2, .1, .1)); top = M.normals(b)[:, 2] > .9; z = M.verts(M.solidify(M.delete_faces(b, top), .01))[:, 2]; assert np.isclose(np.sort(np.unique(z.round(5)))[1] + .05, .01, atol=1e-4)
    p = M.plate(M.rounded_rect(.4, .3, .05), .02, .004); on = np.flatnonzero(M.normals(p)[:, 2] > .999)
    for t in (.01, .02, .03): q = quiet(lambda: M.inset(p, on, t, -.003)); assert sound(q) and vol(q) < vol(p)
    refuses(lambda: M.inset(b, top, .2), 'does not fit', 'fits'); refuses(lambda: M.inset(b, [], .01), 'no faces')
def _as_file(m):
    "Folds, faces of no height, open and shared edges of the triangles, as a file holds them."
    t = M.triangulate(m); V = np.asarray(M.verts(t), 'f8'); F = np.asarray(M.faces(t)); P = V[F]; l = np.max([np.linalg.norm(P[:, i] - P[:, (i + 1) % 3], axis=1) for i in range(3)], 0); h = np.linalg.norm(np.cross(P[:, 1] - P[:, 0], P[:, 2] - P[:, 0]), axis=1) / l
    return M._turned_back(m), int((h < 1e-8).sum()), *M._rims(t)
def test_rounded_cut_edges_are_whole():
    "Holes, pockets and notches in bent parts, then their edges rounded: hardly any refused, and none that comes back broken, folded or with crumbs of the old edge."
    r = np.random.default_rng(5); refused = done = 0
    for i in range(48):
        k = i % 4; w = r.uniform(.0004, .0008); a = r.uniform(.003, .006)
        if k == 0: q = M.revolve([(0, 0), (.015, .002, '~'), (.03, .005), (.03, .01), (.015, .007, '~'), (0, .005)]); at = .016
        elif k == 1: q = M.revolve([(0, 0), (.03, .008), (.03, .02), (0, .014)]); at = .016
        elif k == 2: q = M.place(M.cylinder(r.uniform(.009, .014), .08, segments=int(r.integers(20, 56))), (0, 0, 0), z=(0, 1, 0)); at = .003
        else: q = M.tube([(-.04, 0, 0), (0, 0, r.uniform(.004, .012), '~'), (.04, 0, 0)], [.013, .016, .011]); at = .005
        T = [M.cylinder(a, .2, center=(at, r.uniform(-.004, .004), 0))] if i // 4 % 4 == 0 else [M.cylinder(a * .7, .2, center=(np.cos(t) * at, np.sin(t) * at, 0)) for t in np.arange(5) * 1.2566] if i // 4 % 4 == 1 else [M.cylinder(a, .2, center=(at, 0, M.bounds(q)[1][2] - .003 + .1))] if i // 4 % 4 == 2 else [M.transform(M.box((a, .2, .2), center=(0, 0, M.bounds(q)[1][2] - .004 + .1)), rotate=(0, 0, r.uniform(0, 90)))]
        c = M.cut(q, *T); x = _as_file(c); assert x[1:] == (0, 0, 0), (i, x)
        if not len(M.edges_named(c, 'xen_cut_edge')): continue
        done += 1
        with warnings.catch_warnings():
            warnings.simplefilter('ignore')
            try: b = M.bevel(c, 'xen_cut_edge', w)
            except Error: refused += 1; continue
            y = _as_file(b); assert y[0] <= x[0] and y[2:] == (0, 0) and check(b, closed=True, uv=False), (i, x, y); assert M.facts(b)['volume'] < M.facts(c)['volume'], i
            z = _as_file(M.weld(b, 1e-4)); assert z[0] <= y[0] and z[2:] == (0, 0), (i, y, z)
    assert done > 40 and refused <= 4, (refused, done)
def test_corners_of_a_notch_are_mitred():
    c = M.cut(M.place(M.cylinder(.02, .06, segments=96), (0, 0, 0), z=(0, 1, 0)), M.box((.01, .1, .02), center=(0, 0, .02))); c = M.cut(M.sphere(.02, segments=64), M.box((.008, .1, .02), center=(0, 0, .02)))
    b = M.bevel(c, 'xen_cut_edge', .0008, 3); assert check(b, closed=True, uv=False); e = M.edges(b); a = M.edge_angles(b); v = M.verts(b)[e].mean(1); out = np.linalg.norm(v, axis=1) > .0193; assert np.nanmax(a[out]) < 50, np.nanmax(a[out])  # no sharp edge left on the ball
def test_drilled_plates_are_whole_wherever_they_stand():
    "A corner in the middle of a straight side made a triangle of no height, which f32 turned over once the part had been moved: seen in the file only."
    import tempfile
    from xen3d import io
    r = np.random.default_rng(3); t, n, h = .0027, .0045, .01995; f = os.path.join(tempfile.mkdtemp(), 'a.glb')
    leaf = M.outline([(-.00665, 0), (.00665, 0), (.00665, -n, .0008), (h, -n), (h, -.024, .004), (-h, -.024, .004), (-h, -n), (-.00665, -n, .0008)])
    for i in range(12):
        if i % 2: p = M.cut(M.plate(M.rounded_rect(.05, .03, .004), t, .0006, 0), M.cylinder(r.uniform(.002, .006), .1, center=(*r.uniform(-.012, .012, 2), 0)), T(M.box((.006, .008, .1)), rotate=(0, 0, r.uniform(0, 90)), move=(0, .014, 0)))
        else: a, b = r.uniform(.0095, .0135), -r.uniform(.0085, .016); p = M.drill(M.plate(leaf, t, .0006, 0), [(a, b, t), (-a, b, t)], .0019, sink=r.uniform(.003, .0042))
        s = x.Scene(); p = M.smooth(p)
        for j in range(8): s.add(f'P{j}', T(p, rotate=tuple(r.uniform(-180, 180, 3)) if j % 2 else (-90, 0, 0), move=tuple(np.array([(j - 3.5) * .08, r.uniform(-.2, .2), r.uniform(0, .2)]) * (1, 3, 12)[j % 3])))
        io.export(s, f); c = check(x.Scene.open(f), closed=True, uv=False); assert c, (i, c.problems)
def test_slots_and_sinks_leave_few_needles():
    "In the file: a slot through the flat cap of a turned part, whose spokes all meet in its middle, and countersinks in a plate."
    import tempfile
    from xen3d import io
    f = os.path.join(tempfile.mkdtemp(), 'a.glb'); r = np.random.default_rng(4); t = .0027
    def needles(m): s = x.Scene(); s.add('A', m); io.export(s, f); c = check(x.Scene.open(f), closed=True, uv=False); assert c, c.problems; return sum(o['sliver_tris'] for o in (c['objects'] if isinstance(c['objects'], list) else c['objects'].values()))
    h = [M.revolve([(0, -.0009), (.002, -.0009), (.0036, .0009), (.0034, .0013, .0003), (0, .0013)], segments=n) for n in (16, 24, 32, 48)]; cut = [M.cut(q, T(M.box((.009, .0009, .0016), center=(0, 0, .0016)), rotate=(0, 0, r.uniform(0, 90)))) for q in h for _ in range(3)]
    n = [needles(q) for q in cut]; assert sum(n) <= 20, n  # 350 before
    n = [needles(M.smooth(M.drill(M.plate(M.rounded_rect(.05, .03, .004), t, .0006, 0), [(a * r.uniform(.012, .02), b * r.uniform(.006, .0105), t) for a in (-1, 1) for b in (-1, 1)], .0019, sink=r.uniform(.003, .0042)))) for _ in range(12)]; assert sum(n) <= 70, n  # 140 before
    q = M.cut(M.cylinder(.1, .1), M.box((.02, .3, .05), center=(0, 0, .05))); assert abs(M.facts(q)['volume'] - (M.facts(M.cylinder(.1, .1))['volume'] - M.facts(M.intersect(M.cylinder(.1, .1), M.box((.02, .3, .05), center=(0, 0, .05))))['volume'])) < 1e-9
def test_bevelled_nuts_are_whole_in_the_file():
    "Neighbouring faces that the file divides along the same line leave an edge with four faces, though the mesh is sound: seen only there, and only where the part ends up."
    import tempfile
    from xen3d import io
    r = np.random.default_rng(1); f = os.path.join(tempfile.mkdtemp(), 'a.glb'); done = 0
    for i in range(36):
        R, h, c, w = r.uniform(.006, .012), r.uniform(.004, .008), r.uniform(.0005, .0014), float(r.choice([.0002, .0003, .0004])); a = np.radians(60 * np.arange(6)); P = np.c_[R * np.cos(a), R * np.sin(a)]
        if i // 2 % 2: P = M.outline([(*p, .0004) for p in P.tolist()])
        prof = ([(0, 0), (R - c, 0), (R + .0004, c * .6)] if i % 2 else [(0, 0), (R + .0004, 0)]) + [(R + .0004, h - c * .6), (R - c, h), (0, h)]; s = x.Scene()
        with warnings.catch_warnings():
            warnings.simplefilter('ignore')
            try: q = M.smooth(M.bevel(M.intersect(M.extrude(P, h), M.revolve(prof, segments=int(r.choice([32, 48, 64])))), 'xen_cut_edge', w))
            except Error: continue
        for j in range(4): s.add(f'P{j}', T(q, rotate=tuple(r.uniform(-180, 180, 3)) if j else (0, 90, 0), move=(j * .05, r.uniform(-.1, .1), r.uniform(0, .1))))
        done += 1; io.export(s, f); k = check(x.Scene.open(f), closed=True, uv=False); assert k, (i, k.problems)
    assert done > 22, done

if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
