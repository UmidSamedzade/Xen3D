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


def test_options():
    clean(); d = os.path.dirname(tmp('x')); bpy.ops.mesh.primitive_cube_add(); o = bpy.context.object; o.name = 'Sec ond.1'
    bpy.ops.wm.stl_export(filepath=d + '/file.stl', use_batch=True); assert os.listdir(d) == ['fileSec_ond.1.stl']
    # Sizes and properties as Blender 5.2.1 writes them.
    m = o.modifiers.new('s', 'SUBSURF'); m.levels = 1; m.render_levels = 2; size = lambda: (os.path.getsize(d + '/a.stl') - 84) // 50
    bpy.ops.wm.stl_export(filepath=d + '/a.stl'); assert size() == 192; bpy.ops.wm.stl_export(filepath=d + '/a.stl', evaluation_mode='DAG_EVAL_VIEWPORT'); assert size() == 48
    o.modifiers.clear(); a = o.data.attributes.new('foo', 'FLOAT', 'POINT'); o.data.attributes.new('vec', 'FLOAT_VECTOR', 'POINT')
    def ply(**k): bpy.ops.wm.ply_export(filepath=d + '/a.ply', ascii_format=True, **k); return [l.split()[-1] for l in open(d + '/a.ply').read().split('end_header')[0].splitlines() if l.startswith('property float')]
    assert ply() == ['x', 'y', 'z', 's', 't', 'foo', 'vec_x', 'vec_y', 'vec_z'] and ply(export_attributes=False) == ['x', 'y', 'z', 's', 't']
    # The filters of the scene exporters.
    c = bpy.data.collections.new('C'); bpy.context.scene.collection.children.link(c); e = bpy.data.objects.new('Em', None); c.objects.link(e); e.hide_render = True
    def names(**k): import json; bpy.ops.export_scene.gltf(filepath=d + '/g.gltf', export_format='GLTF_SEPARATE', **k); return sorted(n['name'] for n in json.load(open(d + '/g.gltf')).get('nodes', []))
    assert names() == ['Em', 'Sec ond.1'] and names(use_renderable=True) == ['Sec ond.1'] and names(collection='C') == ['Em']
    try: bpy.ops.object.shade_flat(nonsense=1)
    except TypeError: pass
    else: raise AssertionError('an unknown keyword passed')
    try: bpy.ops.wm.obj_export(filepath=d + '/a.obj', export_animation=True)
    except RuntimeError as x: assert 'export_animation' in str(x)
    else: raise AssertionError('no error')


def test_blend():
    clean(); bpy.ops.mesh.primitive_cube_add(size=2, location=(1, 2, 3)); p = tmp('c.blend'); import xen3d; xen3d.save_blend(p); assert open(p, 'rb').read(4) in (b'BLEN', b'\x28\xb5\x2f\xfd')
    try: xen3d.save_blend(p)
    except Exception as e: assert 'exist' in str(e)
    else: raise AssertionError('an existing file was replaced')
    xen3d.save_blend(p, overwrite=True); clean(); bpy.ops.wm.open_mainfile(filepath=p); near(bpy.data.objects['Cube'].location, (1, 2, 3))
    with bpy.data.libraries.load(p) as (a, b): b.meshes = a.meshes
    assert len(b.meshes[0].vertices) == 8


def test_blend_keeps_scenes():
    clean(); D = bpy.data; sc = bpy.context.scene; bpy.ops.mesh.primitive_cube_add(); cube = bpy.context.object; import xen3d
    m = sc.timeline_markers.new('Cut', frame=12); m.select = False; vl = sc.view_layers[0]; vl.name = 'First'; vl.use_pass_z = True; vl.aovs.add().name = 'Glow'; v2 = sc.view_layers.new('Second'); v2.use_pass_normal = True; v2.use = False; v2.cycles.use_denoising = False
    s2 = D.scenes.new('Other'); s2.render.resolution_x = 333; lone = D.objects.new('Lonely', None); s2.collection.objects.link(lone); s2.timeline_markers.new('Beat', frame=5)
    bpy.ops.surface.primitive_nurbs_surface_surface_add(); n = [(tuple(q.co), q.select) for q in bpy.context.object.data.splines[0].points]
    a = D.actions.new('Idle'); a.slots.new('OBJECT', 'Nobody'); a.use_cyclic = True; a.use_fake_user = True; a.pose_markers.new('Pose').frame = 4
    d = cube.driver_add('scale', 2).driver; d.use_self = True; d.expression = 'self.location.x + 2'
    ar = D.armatures.new('Rig'); o = D.objects.new('Rig', ar); sc.collection.objects.link(o); c = ar.collections.new('Outer'); ar.collections.new('Inner', parent=c).is_visible = False
    p = tmp('s.blend'); xen3d.save_blend(p); clean(); bpy.ops.wm.open_mainfile(filepath=p); D = bpy.data; sc = bpy.context.scene
    assert [(m.name, m.frame, m.select) for m in sc.timeline_markers] == [('Cut', 12, False)]; assert [(v.name, v.use, v.use_pass_z, v.use_pass_normal, v.cycles.use_denoising) for v in sc.view_layers] == [('First', True, True, False, True), ('Second', False, False, True, False)]; assert [v.name for v in sc.view_layers[0].aovs] == ['Glow']
    s2 = D.scenes['Other']; assert len(D.scenes) == 2 and s2.render.resolution_x == 333 and [o.name for o in s2.objects] == ['Lonely'] and s2.timeline_markers[0].name == 'Beat' and 'Lonely' not in sc.objects
    q = next(c for c in D.curves if c.splines).splines[0]; assert (q.point_count_u, q.point_count_v) == (4, 4) and [(tuple(x.co), x.select) for x in q.points] == n
    a = D.actions['Idle']; assert a.use_cyclic and [s.identifier for s in a.slots] == ['OBNobody'] and [(m.name, m.frame) for m in a.pose_markers] == [('Pose', 4)]
    d = D.objects['Cube'].animation_data.drivers[0].driver; assert d.use_self and d.expression == 'self.location.x + 2'
    ar = D.armatures['Rig']; assert sorted((c.name, c.parent.name if c.parent else None, c.is_visible) for c in ar.collections_all) == [('Inner', 'Outer', False), ('Outer', None, True)]


if __name__ == '__main__':
    bad = 0
    for n, f in list(globals().items()):
        if n.startswith('test_'):
            try: f(); print('ok  ', n)
            except Exception as e: import traceback; traceback.print_exc(); bad += 1; print('FAIL', n)
    sys.exit(bad)
