"""Hard-surface modelling with modifiers, the way agents build parts."""
import bpy, math
import numpy as np
import kit as K


def cutters(n, r, seg, w, h, depth):
    from bpy import data
    v, f = [], []; a = np.arange(seg) * 2 * math.pi / seg
    for i in range(n):
        for j in range(n):
            x, y = (-.5 + (i + .5) / n) * w, (-.5 + (j + .5) / n) * h; b = len(v)
            v += [(x + r * math.cos(t), y + r * math.sin(t), z) for z in (-depth, depth) for t in a]
            f += [tuple(b + k for k in range(seg - 1, -1, -1)), tuple(b + seg + k for k in range(seg))] + [(b + k, b + (k + 1) % seg, b + seg + (k + 1) % seg, b + seg + k) for k in range(seg)]
    return K.obj('cut', v, f)
def boolean(o, other, op='DIFFERENCE', **kw): return K.mod(o, 'BOOLEAN', object=other, operation=op, solver='EXACT', **kw)

@K.case
def plate_holes():
    o = K.box('plate', (.2, .12, .006)); boolean(o, cutters(6, .004, 32, .2, .12, .01)); r = K.mesh('plate', o)
    hole = .5 * 32 * .004 ** 2 * math.sin(2 * math.pi / 32); K.known('exact volume', r['volume'], (.2 * .12 - 36 * hole) * .006, 1e-5)
@K.case
def plate_holes_bevel():
    o = K.box('plate', (.2, .12, .006)); boolean(o, cutters(6, .004, 32, .2, .12, .01)); K.mod(o, 'BEVEL', width=.0005, segments=3, limit_method='ANGLE', angle_limit=math.radians(30)); K.mesh('plate', o, .005)
@K.case
def plate_countersink():
    o = K.box('plate', (.1, .1, .01)); k = K.lathe('sink', [(0, -.01), (.004, -.01), (.004, .001), (.008, .005), (.008, .008), (0, .008)], 48); boolean(o, k); K.mesh('plate', o)
@K.case
def slot_flush():
    """The cutter's faces lie in the plate's own faces: coplanar on three sides."""
    o = K.box('plate', (1, 1, .2)); boolean(o, K.box('slot', (.5, .4, .2), (.25, 0, 0))); r = K.mesh('slot', o); K.known('volume', r['volume'], .2 - .5 * .4 * .2, 1e-5)
@K.case
def stacked_union():
    """Boxes that share whole faces."""
    o = K.box('a', (1, 1, 1)); boolean(o, K.box('b', (1, 1, 1), (1, 0, 0)), 'UNION'); boolean(o, K.box('c', (.5, .5, .5), (0, 0, .75)), 'UNION'); r = K.mesh('stack', o); K.known('volume', r['volume'], 2.125, 1e-5)
@K.case
def nested_booleans():
    a = K.uv_sphere('a', 1, 48, 24); b = K.box('b', (1.2, 1.2, 3)); boolean(b, K.cyl('c', .4, 4, 40)); boolean(a, b); boolean(a, K.cyl('d', .3, 4, 32, axis='X'), 'UNION'); K.mesh('nested', a)
@K.case
def bool_intersect():
    a = K.uv_sphere('a', 1, 64, 32); boolean(a, K.box('b', (1.5, 1.5, 1.5)), 'INTERSECT'); K.mesh('lens', a)
@K.case
def bool_rotated_scaled():
    a = K.box('a', (2, 2, 2), (1, 2, 3)); a.rotation_euler = (.3, .4, .5); b = K.cyl('b', .5, 6, 24, (1, 2, 3)); b.scale = (1, 1.5, 1); b.rotation_euler = (.1, .9, 0); boolean(a, b); K.mesh('cut', a)
@K.case
def bool_mirrored_cutter():
    a = K.box('a', (2, 2, 2)); b = K.cyl('b', .5, 3, 24, (.2, .1, 0)); b.scale = (-1, 1, 1); boolean(a, b); r = K.mesh('cut', a); K.known('volume', r['volume'], 8 - 2 * 12 * .25 * math.sin(2 * math.pi / 24), 1e-5)
@K.case
def bool_open_plane():
    """An open cutter: Blender leaves the box whole or cuts it, but must not blow up."""
    a = K.box('a', (1, 1, 1)); p = K.obj('p', [(-1, -1, .1), (1, -1, .1), (1, 1, .1), (-1, 1, .1)], [(0, 1, 2, 3)]); boolean(a, p); K.mesh('cut', a, closed=False)
@K.case
def bool_materials():
    a = K.box('a', (1, 1, 1)); b = K.cyl('b', .3, 2, 16)
    for o, n in ((a, 'steel'), (b, 'brass')): o.data.materials.append(bpy.data.materials.new(n))
    boolean(a, b, material_mode='TRANSFER'); e, me = K.evaluated(a); area = {}
    for p in me.polygons: n = me.materials[p.material_index].name; area[n] = area.get(n, 0) + p.area
    K.fact('area by material', area); K.mesh('cut', a)
@K.case
def thin_shell_tenth_mm():
    """A 0.1 mm wall on a 40 mm box, in metres, with a window cut through it."""
    o = K.box('case', (.04, .03, .01)); K.mod(o, 'SOLIDIFY', thickness=.0001, offset=-1, use_even_offset=True); boolean(o, K.box('window', (.02, .01, .01), (0, 0, .005))); r = K.mesh('case', o)
    K.known('volume', r['volume'], .04 * .03 * .01 - .0398 * .0298 * .0098 - .02 * .01 * .0001, 1e-3)
@K.case
def thin_gap_tenth_mm():
    """Two coaxial cylinders 0.1 mm apart cut one after the other."""
    o = K.cyl('rod', .01, .02, 64); t = K.lathe('ring', [(.0050, -.02), (.0051, -.02), (.0051, .02), (.0050, .02)], 64); boolean(o, t); K.mesh('rod', o)
@K.case
def lathe_watch_case():
    o = K.lathe('case', [(.0170, 0), (.0195, .0005), (.0205, .0025), (.0205, .0060), (.0190, .0085), (.0175, .0090), (.0165, .0080), (.0165, .0015)], 128); K.mod(o, 'BEVEL', width=.0002, segments=2, limit_method='ANGLE', angle_limit=math.radians(25)); K.mesh('case', o, .005)
@K.case
def loft_grip():
    """Outline rings joined to a body with n-gon caps."""
    v, f, n = [], [], 40
    for i in range(12):
        t = i / 11; a = np.arange(n) * 2 * math.pi / n; w, h = .014 + .004 * math.sin(3 * t), .026 - .006 * t; q = np.sign(np.cos(a)) * np.abs(np.cos(a)) ** .7 * w, np.sign(np.sin(a)) * np.abs(np.sin(a)) ** .7 * h
        v += [(x, y + .03 * t * t, -.1 * t) for x, y in zip(*q)]
    f = [((i + 1) * n + j, (i + 1) * n + (j + 1) % n, i * n + (j + 1) % n, i * n + j) for i in range(11) for j in range(n)] + [tuple(range(n)), tuple(range(12 * n - 1, 11 * n - 1, -1))]
    o = K.obj('grip', v, f); boolean(o, K.cyl('pin', .003, .1, 24, (0, .01, -.03), 'X')); K.mod(o, 'BEVEL', width=.0006, segments=2, limit_method='ANGLE', angle_limit=math.radians(40)); K.mesh('grip', o, .005)

@K.case
def bevel_cube():
    for seg in (1, 2, 3, 6): o = K.box('c', (2, 2, 2)); K.mod(o, 'BEVEL', width=.2, segments=seg, limit_method='NONE'); K.mesh(f'seg{seg}', o, .001, topo=True)
@K.case
def bevel_profiles():
    for p in (.25, .5, .7, 1.): o = K.box('c', (2, 2, 2)); K.mod(o, 'BEVEL', width=.2, segments=4, limit_method='NONE', profile=p); K.mesh(f'profile{p}', o, .003, topo=True)
@K.case
def bevel_offset_types():
    for t in ('OFFSET', 'WIDTH', 'DEPTH', 'PERCENT', 'ABSOLUTE'): o = K.cyl('c', 1, 1, 6); K.mod(o, 'BEVEL', **({"width_pct": 10} if t == "PERCENT" else {"width": .1}), segments=2, offset_type=t, limit_method='ANGLE'); K.mesh(t, o, .002, topo=True)
@K.case
def bevel_concave():
    p = [(0, 0), (3, 0), (3, 1), (1, 1), (1, 3), (0, 3)]; v = [(x, y, z) for z in (0, 1) for x, y in p]; o = K.obj('L', v, [(5, 4, 3, 2, 1, 0), (6, 7, 8, 9, 10, 11)] + [(i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i) for i in range(6)])
    for m in ('MITER_SHARP', 'MITER_ARC'): o.modifiers.clear(); K.mod(o, 'BEVEL', width=.15, segments=3, limit_method='ANGLE', miter_inner=m); K.mesh(m, o, .005)
@K.case
def bevel_clamped():
    """A width larger than half the thickness: clamping has to hold the plate together."""
    o = K.box('plate', (1, 1, .05)); K.mod(o, 'BEVEL', width=.1, segments=2, limit_method='NONE', use_clamp_overlap=True); K.mesh('plate', o, .005)
@K.case
def bevel_weights():
    o = K.box('c', (2, 2, 2)); a = o.data.attributes.new('bevel_weight_edge', 'FLOAT', 'EDGE'); a.data.foreach_set('value', [1., .5] + [0.] * 10); K.mod(o, 'BEVEL', width=.3, segments=3, limit_method='WEIGHT'); K.mesh('c', o, .005)
@K.case
def bevel_vertices():
    o = K.box('c', (2, 2, 2)); K.mod(o, 'BEVEL', width=.4, segments=2, affect='VERTICES', limit_method='NONE'); K.mesh('c', o, .005)
@K.case
def bevel_harden():
    o = K.box('c', (2, 2, 2)); o.data.polygons.foreach_set('use_smooth', [True] * 6); K.mod(o, 'BEVEL', width=.2, segments=3, limit_method='NONE', harden_normals=True); e, me = K.evaluated(o); n = np.array([c.vector for c in me.corner_normals]); K.fact('flat corners', int((np.abs(n).max(1) > .99999).sum()), 0); K.fact('mean |normal|', np.abs(n).mean(0), 1e-3)

@K.case
def subsurf_plain():
    for l in (1, 2, 3): o = K.box('c', (2, 2, 2)); K.mod(o, 'SUBSURF', levels=l); K.mesh(f'level{l}', o, 1e-4, topo=True)
@K.case
def subsurf_creases():
    for w in (.3, .7, 1.):
        o = K.box('c', (2, 2, 1)); a = o.data.attributes.new('crease_edge', 'FLOAT', 'EDGE'); a.data.foreach_set('value', [w if i < 4 else 0. for i in range(12)]); K.mod(o, 'SUBSURF', levels=3); K.mesh(f'crease{w}', o, 1e-3, topo=True)
@K.case
def subsurf_open_ngons():
    o = K.obj('patch', [(math.cos(t), math.sin(t), .2 * math.sin(2 * t)) for t in np.arange(7) * 2 * math.pi / 7] + [(2, 0, 0), (2, 1, .3)], [tuple(range(7)), (0, 7, 8, 1)]); K.mod(o, 'SUBSURF', levels=3); K.mesh('patch', o, 1e-3, topo=True, closed=False, volume=False)
@K.case
def subsurf_simple(): o = K.uv_sphere('s', 1, 12, 6); K.mod(o, 'SUBSURF', levels=2, subdivision_type='SIMPLE'); K.mesh('s', o, 1e-4, topo=True)

@K.case
def mirror_half():
    """Half a body, its open side on the plane; the seam must be welded."""
    o = K.box('half', (1, 1, 1), (.5, 0, 0), bake=True); o.data.transform; import bmesh; bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if abs(f.calc_center_median().x) < 1e-6], context='FACES_ONLY'); bm.to_mesh(o.data); bm.free()
    K.mod(o, 'MIRROR', use_clip=True, merge_threshold=1e-4); r = K.mesh('body', o, topo=True); K.known('volume', r['volume'], 2, 1e-6)
@K.case
def mirror_bisect():
    o = K.uv_sphere('s', 1, 32, 16, (0, 0, 0)); o.data.vertices.foreach_set('co', (np.array([v.co for v in o.data.vertices]) + [.3, 0, 0]).ravel()); m = K.mod(o, 'MIRROR'); m.use_axis = (True, False, False); m.use_bisect_axis = (True, False, False); K.mesh('s', o)
@K.case
def array_offsets():
    o = K.box('link', (1, .5, .2)); m = K.mod(o, 'ARRAY', count=7, use_relative_offset=True); m.relative_offset_displace = (1.2, 0, 0); m.use_constant_offset = True; m.constant_offset_displace = (0, .1, 0); K.mesh('chain', o, topo=True)
@K.case
def solidify_modes():
    o = K.uv_sphere('dome', 1, 32, 16)
    for off in (-1, 0, 1): o.modifiers.clear(); K.mod(o, 'SOLIDIFY', thickness=.05, offset=off, use_even_offset=True); K.mesh(f'offset{off}', o, topo=True)
@K.case
def solidify_open_rim():
    v = [(x * .1, y * .1, .05 * math.sin(x * .7)) for y in range(8) for x in range(8)]; o = K.obj('sheet', v, [(y * 8 + x, y * 8 + x + 1, y * 8 + x + 9, y * 8 + x + 8) for y in range(7) for x in range(7)]); K.mod(o, 'SOLIDIFY', thickness=.01); K.mesh('sheet', o, topo=True)
@K.case
def screw_thread():
    o = K.obj('profile', [(.0, 0, 0), (.0, 0, .1), (.0, 0, .2)], []); me = bpy.data.meshes.new('p'); me.from_pydata([(.4, 0, 0), (.5, 0, .05), (.4, 0, .1)], [(0, 1), (1, 2)], []); o.data = me; K.mod(o, 'SCREW', steps=24, render_steps=24, screw_offset=.1, iterations=4, use_merge_vertices=True); K.mesh('thread', o, closed=False, volume=False)
@K.case
def wireframe_cage(): o = K.uv_sphere('s', 1, 12, 8, smooth=False); K.mod(o, 'WIREFRAME', thickness=.03); K.mesh('cage', o, topo=True)
@K.case
def decimate_collapse():
    o = K.uv_sphere('s', 1, 128, 64); K.mod(o, 'DECIMATE', ratio=.1); e, me = K.evaluated(o); r = K.measure(me); d = np.abs(np.linalg.norm(K.arrays(me)[0], axis=1) - 1); K.fact('triangles', sum(len(p.vertices) - 2 for p in me.polygons), .01); K.known('open', r['open'], 0, 0); K.fact('volume', r['volume'], .005); K.better('largest distance from the sphere', d.max(), .3, high=False)
@K.case
def decimate_planar(): o = K.box('c', (2, 2, 2)); K.mod(o, 'SUBSURF', levels=3, subdivision_type='SIMPLE'); K.mod(o, 'DECIMATE', decimate_type='DISSOLVE', angle_limit=math.radians(5)); K.mesh('c', o, topo=True)
@K.case
def weighted_normal():
    o = K.box('c', (2, 2, 1)); K.mod(o, 'BEVEL', width=.1, segments=2, limit_method='NONE'); o.data.polygons.foreach_set('use_smooth', [True] * 6); K.mod(o, 'WEIGHTED_NORMAL', keep_sharp=True); e, me = K.evaluated(o); n = np.array([c.vector for c in me.corner_normals]); big = sorted((p.area, p.index) for p in me.polygons)[-6:]
    K.fact('flat faces stay flat', max(float(1 - n[l].dot(me.polygons[i].normal)) for _, i in big for l in me.polygons[i].loop_indices), 1e-4, abs=True); K.fact('mean |normal|', np.abs(n).mean(0), 2e-3)
@K.case
def remesh_voxel():
    o = K.box('c', (2, 1, 1)); K.mod(o, 'REMESH', mode='VOXEL', voxel_size=.05); K.mesh('c', o, .02)
@K.case
def triangulate_ngons(): o = K.box('p', (.2, .12, .006)); boolean(o, cutters(4, .004, 16, .2, .12, .01)); K.mod(o, 'TRIANGULATE'); K.mesh('p', o)
@K.case
def weld_and_smooth():
    o = K.uv_sphere('s', 1, 24, 12); K.mod(o, 'WELD', merge_threshold=.05); K.mod(o, 'SMOOTH', factor=.5, iterations=5); K.mesh('s', o, closed=False)
@K.case
def displace_shrinkwrap():
    s = K.uv_sphere('s', 1, 32, 16); g = K.uv_sphere('g', 1.3, 32, 16); K.mod(g, 'SHRINKWRAP', target=s, offset=.02); K.mesh('wrap', g); K.mod(s, 'DISPLACE', strength=.1, mid_level=0); K.mesh('displace', s)
@K.case
def simple_deforms():
    for m, a in (('TWIST', 1.), ('BEND', .8), ('TAPER', .5), ('STRETCH', .4)):
        o = K.box('c', (.4, .4, 2)); K.mod(o, 'SUBSURF', levels=3, subdivision_type='SIMPLE'); d = K.mod(o, 'SIMPLE_DEFORM', deform_method=m, deform_axis='Z'); setattr(d, 'angle' if m in ('TWIST', 'BEND') else 'factor', a); K.mesh(m, o)
@K.case
def lattice_curve_deform():
    c = bpy.data.curves.new('path', 'CURVE'); c.dimensions = '3D'; s = c.splines.new('BEZIER'); s.bezier_points.add(1)
    for p, x, l, r in zip(s.bezier_points, ((0, 0, 0), (3, 1, 0)), ((-1, 0, 0), (2, 1, 0)), ((1, 0, 0), (4, 1, 0))): p.co, p.handle_left, p.handle_right = x, l, r
    k = K.link(bpy.data.objects.new('path', c)); o = K.box('c', (3, .2, .2), (1.5, 0, 0), bake=True); K.mod(o, 'SUBSURF', levels=4, subdivision_type='SIMPLE'); K.mod(o, 'CURVE', object=k, deform_axis='POS_X'); K.mesh('bent', o)
@K.case
def curve_pipe():
    c = bpy.data.curves.new('pipe', 'CURVE'); c.dimensions = '3D'; c.bevel_depth = .05; c.bevel_resolution = 4; c.use_fill_caps = True; s = c.splines.new('POLY'); s.points.add(3)
    for p, x in zip(s.points, ((0, 0, 0), (1, 0, 0), (1, 1, 0), (1, 1, 1))): p.co = (*x, 1)
    K.mesh('pipe', K.link(bpy.data.objects.new('pipe', c)), .005, closed=False)

K.main()
