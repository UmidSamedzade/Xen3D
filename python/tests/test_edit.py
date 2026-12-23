"""Editing with `xen3d.mesh`, against answers that follow from the shape, and the usual ways into edit mode."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..'))
import numpy as np
from xen3d import mesh as M


def grid(n=4): return M.plane(n, n)
def counts(m): return M.X.mesh_counts(m)[:3]
def mids(m): v = np.array(M.verts(m)); return v[np.array(M.X.mesh_array(m, 'e.vertices')).reshape(-1, 2)].mean(1)
def edge(m, p): return int(np.abs(mids(m) - p).sum(1).argmin())


def test_loops():
    g = grid(); l = M.edge_loop(g, edge(g, (0, .5, 0))); r = M.edge_ring(g, edge(g, (0, .5, 0)))
    assert len(l) == 4 and np.allclose(mids(g)[l][:, 0], 0)
    assert len(r) == 5 and np.allclose(mids(g)[r][:, 1], .5)
    c = M.loop_cut(g, edge(g, (0, .5, 0)), 2); assert counts(c) == (35, 58, 24)
    assert np.allclose(np.unique(np.round(np.array(M.verts(c))[:, 1], 4)), [-2, -1, 0, .3333, .6667, 1, 2])
    s = M.slide(g, l, .5); x = np.array(M.verts(s))[:, 0]; assert (np.isclose(abs(x), .5)).sum() == 5


def test_extrude_and_inset():
    c = M.box((2, 2, 2)); top = np.array(M.normals(c))[:, 2] > .9
    e = M.extrude_faces(c, top, 1); assert counts(e) == (12, 20, 10) and np.isclose(M.facts(e)['volume'], 12)
    a = M.extrude_faces(c, np.ones(6, bool), .5, individual=True); assert counts(a)[2] == 30
    i = M.inset(c, top, .25); assert counts(i) == (12, 20, 10) and np.isclose(M.facts(i)['volume'], 8)
    assert np.isclose(M.facts(M.inset(c, top, .25, -.5))['volume'], 8 - .5 * (4 + 2.25 + 3) / 3)


def test_topology():
    g = grid(); inner = M.edge_loop(g, edge(g, (0, .5, 0)))
    assert counts(M.dissolve_edges(g, inner)) == (20, 31, 12)
    assert counts(M.split_edges(g, inner))[0] == 30
    s = M.symmetrize(M.transform(g, move=(.5, 0, 0)), '-X'); x = np.array(M.verts(s))[:, 0]; assert np.isclose(x.min(), -1.5) and np.isclose(x.max(), 1.5)


def test_filling():
    g = grid(); f = np.array(M.X.mesh_array(g, 'p.center')).reshape(-1, 3); hole = M.delete_faces(g, np.flatnonzero((abs(f) < 1).all(1)))
    v = np.array(M.verts(hole)); e = np.array(M.edges(hole)); rim = np.flatnonzero((abs(v[e]) < 1.01).all((1, 2))); assert len(rim) == 8 and counts(hole) == (24, 36, 12)
    assert counts(M.grid_fill(hole, rim)) == (25, 40, 16)
    a = M.circle(1, 8); r = M.from_arrays([(*p, z) for z in (0, 2) for p in np.array(a)[:, :2]], (), [(k * 8 + i, k * 8 + (i + 1) % 8) for k in (0, 1) for i in range(8)]); assert counts(M.bridge(r, range(16))) == (16, 24, 8)


def test_new_primitives_are_chosen():
    import bpy
    bpy.ops.mesh.primitive_cube_add(); m = bpy.context.object.data; assert all(f.select for f in m.polygons)
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.subdivide(); bpy.ops.object.mode_set(mode='OBJECT'); assert len(bpy.context.object.data.polygons) == 24


if __name__ == '__main__':
    bad = ran = 0; names = sys.argv[1:]; names = names[names.index('--') + 1:] if '--' in names else [] if '--python' in names else names  # `xen run` passes Blender's arguments
    for n, f in list(globals().items()):
        if n.startswith('test_') and (not names or any(w in n for w in names)):  # names, or parts of names, choose tests
            ran += 1
            try: f(); print('ok  ', n)
            except Exception as e: bad += 1; import traceback; print('FAIL', n, traceback.format_exc()[-700:])
    if not ran: print('FAIL no test has such a name:', *names)
    sys.exit(bool(bad or not ran))
