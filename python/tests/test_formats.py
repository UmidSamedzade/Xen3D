"""bpy's operators for files, and openvdb. Run: python python/tests/test_formats.py (or pytest)."""
import os, sys, tempfile, warnings
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE)); DATA = os.path.join(HERE, '..', '..', 'crates', 'xen-files', 'tests', 'data')
import bpy, openvdb  # noqa: E402
warnings.simplefilter('ignore')
near = lambda a, b, tol=1e-4: np.testing.assert_allclose(a, b, atol=tol, rtol=0)
def tmp(n): return os.path.join(tempfile.mkdtemp(), n)
def clean(): bpy.ops.wm.read_factory_settings(use_empty=True)
def corner(name):
    o = bpy.data.objects[name].evaluated_get(bpy.context.evaluated_depsgraph_get()); return list(o.matrix_world @ o.data.vertices[0].co)


def test_usd():
    clean(); bpy.ops.wm.usd_import(filepath=os.path.join(DATA, 'skin.usda')); near(corner('Cylinder'), [3.1969, 1.1578, 0.2407], 2e-4)
    for e in ('usda', 'usdc', 'usdz'):
        p = tmp('a.' + e); bpy.ops.wm.usd_export(filepath=p); clean(); bpy.ops.wm.usd_import(filepath=p); near(corner('Cylinder'), [3.1969, 1.1578, 0.2407], 2e-4)


def test_alembic():
    clean(); bpy.ops.wm.alembic_import(filepath=os.path.join(DATA, 'scene.abc')); s = bpy.context.scene; assert (s.frame_start, s.frame_end) == (1, 5)
    p = tmp('a.abc'); want = []
    for f in (1, 4): s.frame_set(f); want.append(corner('Child'))
    bpy.ops.wm.alembic_export(filepath=p); clean(); bpy.ops.wm.alembic_import(filepath=p)
    for f, w in zip((1, 4), want): bpy.context.scene.frame_set(f); near(corner('Child'), w)
    assert abs(want[0][0] - want[1][0]) > .1


def test_svg_and_others():
    clean(); bpy.ops.import_curve.svg(filepath=os.path.join(DATA, 'shapes.svg')); c = bpy.data.collections['shapes.svg']; assert len(c.objects) == 12 and c.objects['c1'].data.splines[0].use_cyclic_u
    clean(); bpy.ops.mesh.primitive_cube_add(size=2, location=(1, 2, 3)); p = tmp('a.3mf'); bpy.ops.export_mesh.threemf(filepath=p); clean(); bpy.ops.import_mesh.threemf(filepath=p); o = bpy.data.objects[0]; near(o.location, (1, 2, 3)); near(o.dimensions, (2, 2, 2)); assert len(o.data.polygons) == 12
    bpy.ops.export.dxf(filepath=(d := tmp('a.dxf'))); assert open(d).read().count('3DFACE') == 12
    try: bpy.ops.wm.grease_pencil_export_svg(filepath=tmp('x.svg'))
    except RuntimeError as e: assert 'not supported by Xen3D' in str(e)
    else: raise AssertionError('no error')


def test_openvdb():
    g, _ = openvdb.readAll(os.path.join(DATA, 'grids.vdb')); g = {x.name: x for x in g}; assert set(g) == {'density', 'sdf', 'vel', 'mask', 'half'}; assert g['sdf'].gridClass == 'level set'; near(g['density'].transform.indexToWorld((1, 1, 1)), (1.1, 2.1, 3.1))
    a = np.zeros((27, 19, 22), 'f4'); g['density'].copyToArray(a, ijk=(-3, 5, 2)); near(a.sum(), 1511.1912, 1e-2)
    p = tmp('b.vdb'); f = openvdb.FloatGrid(); f.name = 'd'; r = np.random.default_rng(0).random((9, 10, 11), dtype='f4'); f.copyFromArray(r, ijk=(-4, 0, 3)); f.transform = openvdb.createLinearTransform([[.5, 0, 0, 0], [0, .25, 0, 0], [0, .1, 1, 0], [1, 2, 3, 1]]); openvdb.write(p, [f, g['vel']])
    b = openvdb.read(p, 'd'); assert b.transform == f.transform and b.activeVoxelCount() == 990; c = np.zeros_like(r); b.copyToArray(c, ijk=(-4, 0, 3)); assert (c == r).all(); near(openvdb.read(p, 'vel')._a, g['vel']._a)
    clean(); bpy.ops.object.volume_import(filepath=p); o = bpy.context.object; assert o.type == 'VOLUME'


def test_blend():
    clean(); bpy.ops.mesh.primitive_cube_add(size=2, location=(1, 2, 3)); p = tmp('c.blend'); import xen3d; xen3d.save_blend(p); assert open(p, 'rb').read(4) in (b'BLEN', b'\x28\xb5\x2f\xfd')
    try: xen3d.save_blend(p)
    except Exception as e: assert 'exist' in str(e)
    else: raise AssertionError('an existing file was replaced')
    xen3d.save_blend(p, overwrite=True); clean(); bpy.ops.wm.open_mainfile(filepath=p); near(bpy.data.objects['Cube'].location, (1, 2, 3))
    with bpy.data.libraries.load(p) as (a, b): b.meshes = a.meshes
    assert len(b.meshes[0].vertices) == 8


if __name__ == '__main__':
    bad = 0
    for n, f in list(globals().items()):
        if n.startswith('test_'):
            try: f(); print('ok  ', n)
            except Exception as e: import traceback; traceback.print_exc(); bad += 1; print('FAIL', n)
    sys.exit(bad)
