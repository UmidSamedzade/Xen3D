"""Fixtures for every other modifier. Run: blender -b --factory-startup --python gen_rest.py -- [name filter]"""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen_lib import *
L = [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)]
def flat(n=4, size=2): return op(bpy.ops.mesh.primitive_grid_add, x_subdivisions=n, y_subdivisions=n, size=size)
def ball(seg=16, rings=8, r=1): return op(bpy.ops.mesh.primitive_uv_sphere_add, segments=seg, ring_count=rings, radius=r)
def knob():
    """An unwrapped lump with a pulled nose and a hole on top."""
    bpy.ops.mesh.primitive_cube_add(size=2); o = bpy.context.object
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.subdivide(number_cuts=3); bpy.ops.uv.smart_project(angle_limit=.9, island_margin=.03); bpy.ops.object.mode_set(mode='OBJECT')
    for v in o.data.vertices: c = v.co.normalized(); v.co = c * (1 + .5 * max(0, c.x) ** 3 + .1 * math.sin(4 * c.z)) + Vector((0, 0, .2 * c.y * c.y))
    bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.calc_center_median().z > 1.02], context='FACES'); bm.to_mesh(o.data); bm.free(); return o
gknob = grouped(knob, lambda c: max(0, min(1, .5 + .5 * c.x))); half = grouped(knob, lambda c: 1.0 if c.x > 0 else None)
def openbox():
    o = cube()(); bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.normal.z > .9], context='FACES'); bm.to_mesh(o.data); bm.free(); return o
def placed(make, loc=(0, 0, 0), rot=(0, 0, 0), scale=(1, 1, 1)):
    def f(): o = make(); o.location = loc; o.rotation_euler = rot; o.scale = scale; return o
    return f
def empty(): o = bpy.data.objects.new('e', None); bpy.context.scene.collection.objects.link(o); return o
def curve(points, kind='BEZIER', cyclic=False, res=12):
    def f():
        c = bpy.data.curves.new('c', 'CURVE'); c.dimensions = '3D'; c.resolution_u = res; s = c.splines.new(kind); s.use_cyclic_u = cyclic
        if kind == 'BEZIER':
            s.bezier_points.add(len(points) - 1)
            for p, q in zip(s.bezier_points, points): p.co = q; p.handle_left_type = p.handle_right_type = 'AUTO'
        else:
            s.points.add(len(points) - 1)
            for p, q in zip(s.points, points): p.co = (*q, 1)
        o = bpy.data.objects.new('c', c); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.update(); return o
    return f
def chain(points, edges, cyclic=False): return lambda: obj(points, [], edges)
def run():
    K = dict(normals=True)
    # shading
    W = 'WEIGHTED_NORMAL'
    def wn(n, make, **p): case('wn_' + n, make, W, p, normals=True)
    beveled = lambda: applied(smooth(prism(L)), 'BEVEL', width=.1, segments=2, limit_method='ANGLE', angle_limit=.5)
    for m in ('FACE_AREA', 'CORNER_ANGLE', 'FACE_AREA_WITH_ANGLE'): wn(m.lower(), beveled, mode=m)
    wn('w10', beveled, weight=10); wn('w90', beveled, weight=90); wn('thresh', beveled, thresh=1.0); wn('knob', smooth(gknob), vertex_group='g'); wn('knob_inv', smooth(gknob), vertex_group='g', invert_vertex_group=True)
    sharp = edgeattr(beveled, 'sharp_edge', lambda a, b: a.z > .95 and b.z > .95, 'BOOLEAN'); wn('sharp', sharp, keep_sharp=True); wn('sharp_off', sharp)
    wn('influence', lambda: applied(smooth(prism(L)), 'BEVEL', width=.1, segments=2, limit_method='ANGLE', angle_limit=.5, face_strength_mode='FSTR_AFFECTED'), use_face_influence=True); wn('flat', prism(L))
    N = 'NORMAL_EDIT'
    case('ne_radial', smooth(knob), N, {}, **K); case('ne_radial_off', smooth(knob), N, dict(offset=(.3, .1, -.5)), **K); case('ne_mix', smooth(knob), N, dict(mix_factor=.4), **K); case('ne_limit', smooth(knob), N, dict(mix_limit=.3), **K)
    for m in ('ADD', 'SUB', 'MUL'): case('ne_' + m.lower(), smooth(knob), N, dict(mix_mode=m), **K)
    case('ne_dir', smooth(knob), N, dict(mode='DIRECTIONAL', target='@0'), [placed(empty, (.5, -.7, 4))], **K); case('ne_dir_par', smooth(knob), N, dict(mode='DIRECTIONAL', target='@0', use_direction_parallel=True), [placed(empty, (.5, -.7, 4))], **K)
    case('ne_rad_target', smooth(knob), N, dict(target='@0'), [placed(empty, (.5, -.7, 4), scale=(1, 2, 1))], **K); case('ne_group', smooth(gknob), N, dict(vertex_group='g'), **K)
    # thickness
    S = 'SOLIDIFY'
    for n, mk in (('grid', bumpy(4)), ('box', openbox), ('knob', knob), ('cube', cube()), ('L', prism(L)), ('nonflat', lambda: obj([(0, 0, 0), (1, 0, 0), (1, 1, .4), (0, 1, 0), (2, 0, .3), (2, 1, 0)], [(0, 1, 2, 3), (1, 4, 5, 2)]))):
        case('sol_%s' % n, mk, S, dict(thickness=.1)); case('sol_%s_even' % n, mk, S, dict(thickness=.1, use_even_offset=True)); case('sol_%s_quality' % n, mk, S, dict(thickness=.1, use_even_offset=True, use_quality_normals=True))
    case('sol_off0', openbox, S, dict(thickness=.2, offset=0, use_even_offset=True)); case('sol_off1', openbox, S, dict(thickness=.2, offset=1, use_even_offset=True)); case('sol_off03', openbox, S, dict(thickness=.2, offset=.3))
    case('sol_norim', openbox, S, dict(thickness=.2, use_rim=False)); case('sol_rimonly', openbox, S, dict(thickness=.2, use_rim_only=True)); case('sol_flip', openbox, S, dict(thickness=.2, use_flip_normals=True)); case('sol_neg', openbox, S, dict(thickness=-.2))
    case('sol_crease', openbox, S, dict(thickness=.2, edge_crease_inner=.3, edge_crease_outer=.6, edge_crease_rim=.9)); case('sol_mat', mats(openbox, lambda p: p.index % 2, 3), S, dict(thickness=.2, material_offset=1, material_offset_rim=2))
    case('sol_group', gknob, S, dict(thickness=.2, vertex_group='g')); case('sol_group_f', gknob, S, dict(thickness=.2, vertex_group='g', thickness_vertex_group=.3)); case('sol_group_inv', gknob, S, dict(thickness=.2, vertex_group='g', invert_vertex_group=True, use_even_offset=True))
    case('sol_clamp2', gknob, S, dict(thickness=.6, thickness_clamp=1.5)); case('sol_clamp2_angle', gknob, S, dict(thickness=.6, thickness_clamp=1.5, use_thickness_angle_clamp=True)); case('sol_clamp3_angle', openbox, S, dict(thickness=2, thickness_clamp=2, use_thickness_angle_clamp=True)); case('sol_concave', knob, S, dict(thickness=.1, bevel_convex=-.5)); case('sol_group_off', gknob, S, dict(thickness=.2, offset=0, vertex_group='g', thickness_vertex_group=.3)); case('sol_grid_groups', flat(3), S, dict(thickness=.1, edge_crease_rim=.5, edge_crease_outer=.25, edge_crease_inner=.75))
    def cut(make, k):
        def f():
            o = make(); bm = bmesh.new(); bm.from_mesh(o.data); bm.faces.ensure_lookup_table(); bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.index % k == 0 and f.index < 40], context='FACES'); bm.to_mesh(o.data); bm.free(); return o
        return f
    def marked(o):
        for n, v in (('crease_edge', .3), ('bevel_weight_edge', .4)): o.data.attributes.new(n, 'FLOAT', 'EDGE').data.foreach_set('value', [v] * len(o.data.edges))
        return o
    case('sol_crease_pre', lambda: marked(openbox()), S, dict(thickness=.2, edge_crease_inner=.5, edge_crease_outer=.8, edge_crease_rim=.1, bevel_convex=.3)); case('sol_even_clamp', gknob, S, dict(thickness=.6, thickness_clamp=1.5, use_even_offset=True)); case('sol_angle_L_up', prism(L), S, dict(thickness=2, thickness_clamp=1, offset=1, use_thickness_angle_clamp=True)); case('sol_flat_f', cut(gknob, 7), S, dict(thickness=.3, vertex_group='g', use_flat_faces=True, thickness_vertex_group=.2)); case('sol_flat_plain', cut(gknob, 7), S, dict(thickness=.3, vertex_group='g', thickness_vertex_group=.2))
    case('sol_open_quality', cut(knob, 7), S, dict(thickness=.1, use_quality_normals=True)); case('sol_open_even', cut(knob, 7), S, dict(thickness=.1, use_even_offset=True)); case('sol_convex', cut(knob, 7), S, dict(thickness=.1, bevel_convex=.5)); case('sol_convex_L', cut(prism(L), 5), S, dict(thickness=.1, bevel_convex=.5)); case('sol_concave_L', cut(prism(L), 5), S, dict(thickness=.1, bevel_convex=-.5, offset=0))
    case('sol_angle_up', gknob, S, dict(thickness=.6, thickness_clamp=1.5, offset=1, use_thickness_angle_clamp=True)); case('sol_angle_mid', gknob, S, dict(thickness=.6, thickness_clamp=1.5, offset=0, use_thickness_angle_clamp=True)); case('sol_angle_even', gknob, S, dict(thickness=.6, thickness_clamp=1.5, use_even_offset=True, use_thickness_angle_clamp=True)); case('sol_angle_L', prism(L), S, dict(thickness=2, thickness_clamp=1, use_thickness_angle_clamp=True))
    case('sol_clamp', openbox, S, dict(thickness=2, thickness_clamp=.4)); case('sol_clamp_angle', openbox, S, dict(thickness=2, thickness_clamp=.4, use_thickness_angle_clamp=True)); case('sol_bevel', openbox, S, dict(thickness=.2, bevel_convex=.5)); case('sol_flatfaces', gknob, S, dict(thickness=.2, vertex_group='g', use_flat_faces=True))
    case('sol_smooth', smooth(openbox), S, dict(thickness=.2), **K); case('sol_groups_out', gknob, S, dict(thickness=.1, shell_vertex_group='g', rim_vertex_group='g'))
    tee = lambda: obj([(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0), (-1, 0, .2), (-1, 1, .2), (0, 0, 1), (0, 1, 1)], [(0, 2, 3, 1), (4, 0, 1, 5), (0, 1, 7, 6)])
    for t in ('FIXED', 'EVEN', 'CONSTRAINTS'): case('sol_nm_tee_' + t.lower(), tee, S, dict(thickness=.1, solidify_mode='NON_MANIFOLD', nonmanifold_thickness_mode=t)); case('sol_nm_grid_' + t.lower(), bumpy(3), S, dict(thickness=.1, solidify_mode='NON_MANIFOLD', nonmanifold_thickness_mode=t))
    F = 'WIREFRAME'
    case('wire_knob_open', cut(knob, 7), F, dict(thickness=.1, use_boundary=True, offset=.4)); case('wire_knob_open_plain', cut(knob, 7), F, dict(thickness=.1, use_boundary=True, use_even_offset=False)); case('wire_open_nob', cut(knob, 7), F, dict(thickness=.1))
    for n, mk in (('cube', cube()), ('grid', flat(3)), ('knob', knob), ('L', prism(L))): case('wire_' + n, mk, F, dict(thickness=.1)); case('wire_%s_plain' % n, mk, F, dict(thickness=.1, use_even_offset=False))
    case('wire_boundary', flat(3), F, dict(thickness=.1, use_boundary=True)); case('wire_knob_b', knob, F, dict(thickness=.05, use_boundary=True)); case('wire_keep', cube(), F, dict(thickness=.1, use_replace=False)); case('wire_off', cube(), F, dict(thickness=.1, offset=.5)); case('wire_off1', cube(), F, dict(thickness=.1, offset=-1))
    case('wire_rel', prism(L), F, dict(thickness=.1, use_relative_offset=True)); case('wire_crease', cube(), F, dict(thickness=.1, use_crease=True, crease_weight=.7)); case('wire_mat', mats(cube(), lambda p: p.index % 2, 3), F, dict(thickness=.1, material_offset=1)); case('wire_group', gknob, F, dict(thickness=.1, vertex_group='g')); case('wire_group_f', gknob, F, dict(thickness=.1, vertex_group='g', thickness_vertex_group=.4))
    # copies
    M = 'MIRROR'; off = moved(knob, Matrix.Translation((1.2, .3, 0))); cut = moved(knob, Matrix.Translation((.2, .1, 0)))
    case('mir_x', off, M, {}); case('mir_xyz', off, M, dict(use_axis=(True, True, True))); case('mir_merge', cube(2), M, dict(merge_threshold=.01)); case('mir_seam', moved(flat(4), Matrix.Translation((1, 0, 0))), M, {}); case('mir_seam_nomerge', moved(flat(4), Matrix.Translation((1, 0, 0))), M, dict(use_mirror_merge=False)); case('mir_y', moved(openbox, Matrix.Translation((0, 1, 0))), M, dict(use_axis=(False, True, False)))
    case('mir_bisect', cut, M, dict(use_bisect_axis=(True, False, False))); case('mir_bisect_flip', cut, M, dict(use_bisect_axis=(True, False, False), use_bisect_flip_axis=(True, False, False))); case('mir_bisect_xy', cut, M, dict(use_axis=(True, True, False), use_bisect_axis=(True, True, False)))
    case('mir_near', moved(flat(4), Matrix.Translation((1.0003, 0, 0))), M, {}); case('mir_past', moved(flat(4), Matrix.Translation((.9998, 0, 0))), M, {})
    case('mir_object', off, M, dict(mirror_object='@0'), [placed(empty, (.5, .2, .1), (.3, .2, .5))]); case('mir_uv', off, M, dict(use_mirror_u=True, use_mirror_v=True, mirror_offset_u=.1, offset_u=.05, offset_v=-.2)); case('mir_smooth', smooth(off), M, {}, **K)
    def lr():
        o = off(); a = o.vertex_groups.new(name='arm.L'); b = o.vertex_groups.new(name='arm.R'); c = o.vertex_groups.new(name='mid'); a.add([0, 1, 2, 3, 4], .5, 'REPLACE'); b.add([5, 6], .25, 'REPLACE'); c.add([7, 8], 1, 'REPLACE'); return o
    case('mir_groups', lr, M, {}); case('mir_groups_off', lr, M, dict(use_mirror_vertex_groups=False)); case('mir_custom', lambda: applied(smooth(off), 'WEIGHTED_NORMAL'), M, {}, **K)
    A = 'ARRAY'
    case('arr_rel', knob, A, dict(count=3)); case('arr_const', knob, A, dict(count=4, use_relative_offset=False, use_constant_offset=True, constant_offset_displace=(1, 2, .5))); case('arr_both', cube(), A, dict(count=3, use_constant_offset=True, constant_offset_displace=(.5, 0, 0), relative_offset_displace=(1, .5, 0)))
    case('arr_merge', cube(), A, dict(count=4, use_merge_vertices=True)); case('arr_merge_open', openbox, A, dict(count=3, use_merge_vertices=True)); case('arr_length', cube(1), A, dict(fit_type='FIT_LENGTH', fit_length=5.2)); case('arr_curve', cube(.5), A, dict(fit_type='FIT_CURVE', curve='@0'), [curve([(0, 0, 0), (2, 1, 0), (4, 0, 1)])])
    case('arr_object', cube(1), A, dict(count=6, use_relative_offset=False, use_object_offset=True, offset_object='@0'), [placed(empty, (1.5, 0, .2), (0, 0, .4), (.9, .9, .9))]); case('arr_ring', moved(openbox, Matrix.Translation((4, 0, 0)) @ Matrix.Diagonal((.5, 1, 1, 1))), A, dict(count=8, use_relative_offset=False, use_object_offset=True, offset_object='@0'), [placed(empty, (0, 0, 0), (0, 0, math.pi / 4))])
    case('arr_caps', cube(1), A, dict(count=3, start_cap='@0', end_cap='@1'), [ball(8, 4, .3), cube(.6)]); case('arr_caps_merge', cube(1), A, dict(count=3, start_cap='@0', end_cap='@1', use_merge_vertices=True), [moved(openbox, Matrix.Scale(.5, 4)), moved(cube(1), Matrix())]); case('arr_uv', cube(), A, dict(count=3, offset_u=.2, offset_v=-.1)); case('arr_first_last', moved(openbox, Matrix.Rotation(1.5708, 4, 'Y')), A, dict(count=3, use_merge_vertices=True, use_merge_vertices_cap=True, relative_offset_displace=(1, 0, 0)))
    # fewer or other faces
    D = 'DECIMATE'
    dense = ball(48, 24); torus = op(bpy.ops.mesh.primitive_torus_add, major_segments=48, minor_segments=16)
    for r in (.5, .2, .05): case('dec_ball_%g' % r, dense, D, dict(ratio=r)); case('dec_torus_%g' % r, torus, D, dict(ratio=r)); case('dec_bumpy_%g' % r, bumpy(24), D, dict(ratio=r))
    case('dec_cyl', cyl(1, 2, 64), D, dict(ratio=.5)); case('dec_mats', mats(bumpy(24), lambda p: int(p.center.x > .1)), D, dict(ratio=.2)); case('dec_tris', dense, D, dict(ratio=.3, use_collapse_triangulate=True)); case('dec_group', grouped(dense, lambda c: 1.0 if c.z > 0 else 0.0), D, dict(ratio=.4, vertex_group='g')); case('dec_sym', dense, D, dict(ratio=.3, use_symmetry=True))
    case('dec_planar', boolean(cube(), cyl(.5, 3, 32), clean=False), D, dict(decimate_type='DISSOLVE', angle_limit=.01)); case('dec_planar_ball', dense, D, dict(decimate_type='DISSOLVE', angle_limit=.2)); case('dec_planar_flat', mats(flat(6), lambda p: int(p.center.x > 0)), D, dict(decimate_type='DISSOLVE')); case('dec_planar_mat', mats(flat(6), lambda p: int(p.center.x > 0)), D, dict(decimate_type='DISSOLVE', delimit=['MATERIAL'])); case('dec_planar_all', mats(flat(6), lambda p: int(p.center.x > 0)), D, dict(decimate_type='DISSOLVE', use_dissolve_boundaries=True))
    for i in (1, 2, 4): case('dec_un_%d' % i, flat(8), D, dict(decimate_type='UNSUBDIV', iterations=i)); case('dec_un_sub_%d' % i, lambda: applied(knob, 'SUBSURF', levels=1), D, dict(decimate_type='UNSUBDIV', iterations=i))
    R = 'REMESH'
    case('rem_voxel', knobc, R, dict(voxel_size=.15)); case('rem_voxel_cube', cube(), R, dict(voxel_size=.1)); case('rem_voxel_torus', torus, R, dict(voxel_size=.08)); case('rem_voxel_smooth', cube(), R, dict(voxel_size=.2, use_smooth_shade=True)); case('rem_voxel_adapt', cube(), R, dict(voxel_size=.1, adaptivity=.05)); case('rem_voxel_open', openbox, R, dict(voxel_size=.1))
    for m in ('BLOCKS', 'SMOOTH', 'SHARP'):
        for n, mk in (('cube', cube()), ('knob', knobc), ('L', prism(L)), ('torus', torus)): case('rem_%s_%s' % (m.lower(), n), mk, R, dict(mode=m, octree_depth=4))
    case('rem_sharp_d5', prism(L), R, dict(mode='SHARP', octree_depth=5, scale=.7)); case('rem_parts', lambda: two(cube(), moved(cube(.3), Matrix.Translation((2, 0, 0)))), R, dict(mode='BLOCKS', octree_depth=5, threshold=.5))
    T = 'TRIANGULATE'
    for n, mk in (('knob', knob), ('L', prism(L)), ('hole', boolean(cube(), cyl(.5, 3, 16)))):
        case('tri_' + n, mk, T, {}); case('tri_%s_clip' % n, mk, T, dict(ngon_method='CLIP'))
    for q in ('BEAUTY', 'FIXED', 'FIXED_ALTERNATE', 'LONGEST_DIAGONAL'): case('tri_q_' + q.lower(), knob, T, dict(quad_method=q))
    case('tri_min5', prism(L), T, dict(min_vertices=5)); case('tri_custom', lambda: applied(smooth(knob), 'WEIGHTED_NORMAL'), T, dict(keep_custom_normals=True), **K)
    E = 'EDGE_SPLIT'
    case('es_cube', cube(), E, {}); case('es_cyl', smooth(cyl(1, 2, 16)), E, dict(split_angle=.5), **K); case('es_sharp', edgeattr(knob, 'sharp_edge', lambda a, b: a.x > .3 and b.x > .3, 'BOOLEAN'), E, dict(use_edge_angle=False)); case('es_knob', knob, E, dict(split_angle=.4)); case('es_none', cube(), E, dict(use_edge_angle=False))
    G = 'WELD'
    split = lambda: applied(knob, 'EDGE_SPLIT', split_angle=.1)
    case('weld_split', split, G, {}); case('weld_far', knob, G, dict(merge_threshold=.3)); case('weld_conn', knob, G, dict(merge_threshold=.3, mode='CONNECTED')); case('weld_conn_loose', knob, G, dict(merge_threshold=.3, mode='CONNECTED', loose_edges=True)); case('weld_group', grouped(knob, lambda c: 1.0 if c.x > 0 else None), G, dict(merge_threshold=.3, vertex_group='g')); case('weld_thin', cube(2, (1, 1, .001)), G, dict(merge_threshold=.01))
    # moving points
    H = 'SMOOTH'
    case('smo_1', knob, H, {}); case('smo_5', knob, H, dict(iterations=5, factor=1.0)); case('smo_big', knob, H, dict(factor=2.0)); case('smo_x', knob, H, dict(iterations=3, use_x=False)); case('smo_group', gknob, H, dict(iterations=3, vertex_group='g')); case('smo_inv', gknob, H, dict(iterations=3, vertex_group='g', invert_vertex_group=True)); case('smo_loose', chain([(0, 0, 0), (1, 1, 0), (2, 0, 0), (3, 1, 1)], [(0, 1), (1, 2), (2, 3)]), H, {})
    case('lap_1', knob, 'LAPLACIANSMOOTH', dict(lambda_factor=1.0)); case('lap_border', knob, 'LAPLACIANSMOOTH', dict(lambda_factor=1.0, lambda_border=1.0, iterations=2)); case('lap_plain', knob, 'LAPLACIANSMOOTH', dict(lambda_factor=.5, use_volume_preserve=False)); case('lap_unnorm', knob, 'LAPLACIANSMOOTH', dict(lambda_factor=.5, use_normalized=False)); case('lap_group', gknob, 'LAPLACIANSMOOTH', dict(lambda_factor=1.0, vertex_group='g')); case('lap_x', knob, 'LAPLACIANSMOOTH', dict(lambda_factor=1.0, use_x=False)); case('lap_closed', ball(), 'LAPLACIANSMOOTH', dict(lambda_factor=2.0, iterations=3))
    C = 'CORRECTIVE_SMOOTH'
    def bent(o, m, ob): pass
    case('cor_only', knob, C, dict(use_only_smooth=True)); case('cor_only_len', knob, C, dict(use_only_smooth=True, smooth_type='LENGTH_WEIGHTED')); case('cor_pin', knob, C, dict(use_only_smooth=True, use_pin_boundary=True, iterations=8)); case('cor_group', gknob, C, dict(use_only_smooth=True, vertex_group='g')); case('cor_same', knob, C, {})
    case('cor_bind', knob, C, dict(iterations=5), prep=bind_then_bend, extra=rest_of); case('cor_bind_len', knob, C, dict(iterations=5, smooth_type='LENGTH_WEIGHTED', scale=1.0), prep=bind_then_bend, extra=rest_of); case('cor_bind_scale', knob, C, dict(iterations=5, scale=.5), prep=bind_then_bend, extra=rest_of)
    V = 'SIMPLE_DEFORM'; tall = lambda: moved(lambda: applied(cube(), 'SUBSURF', levels=3, subdivision_type='SIMPLE'), Matrix.Translation((.1, .2, .3)) @ Matrix.Diagonal((.4, .5, 1.5, 1)))
    for t, p in (('TWIST', dict(angle=1.5)), ('BEND', dict(angle=1.5)), ('TAPER', dict(factor=.7)), ('STRETCH', dict(factor=.7))):
        for a in 'XYZ': case('sd_%s_%s' % (t.lower(), a.lower()), tall(), V, dict(deform_method=t, deform_axis=a, **p))
        case('sd_%s_lim' % t.lower(), tall(), V, dict(deform_method=t, deform_axis='Z', limits=(.25, .7), **p)); case('sd_%s_origin' % t.lower(), tall(), V, dict(deform_method=t, deform_axis='Z', origin='@0', **p), [placed(empty, (.3, .2, .5), (.2, .4, .1), (1.2, 1, .8))])
    case('sd_lock', tall(), V, dict(deform_method='TWIST', deform_axis='Z', angle=1.0, lock_x=True)); case('sd_lock_t', tall(), V, dict(deform_method='TAPER', deform_axis='Z', factor=.5, lock_x=True, lock_y=True)); case('sd_group', grouped(tall(), lambda c: max(0, min(1, .5 + c.z * .3))), V, dict(deform_method='BEND', deform_axis='Z', angle=1.0, vertex_group='g'))
    X = 'CAST'
    for t in ('SPHERE', 'CYLINDER', 'CUBOID'): case('cast_' + t.lower(), knob, X, dict(cast_type=t)); case('cast_%s_r' % t.lower(), knob, X, dict(cast_type=t, radius=1.2, factor=.8)); case('cast_%s_s' % t.lower(), knob, X, dict(cast_type=t, size=1.5, use_radius_as_size=False)); case('cast_%s_o' % t.lower(), knob, X, dict(cast_type=t, object='@0', use_transform=True), [placed(empty, (.2, .3, .1), (.3, .2, .1), (1.3, 1, 1))]); case('cast_%s_oo' % t.lower(), knob, X, dict(cast_type=t, object='@0'), [placed(empty, (.2, .3, .1), (.3, .2, .1))])
    case('cast_g', gknob, X, dict(factor=1.0, vertex_group='g', use_y=False)); case('cast_lim', knob, X, dict(factor=1.0, radius=1.1))
    I = 'DISPLACE'
    for d in ('NORMAL', 'X', 'Y', 'Z', 'CUSTOM_NORMAL', 'RGB_TO_XYZ'): case('dis_' + d.lower(), smooth(knob), I, dict(direction=d, strength=.3))
    case('dis_mid', knob, I, dict(strength=.5, mid_level=.2)); case('dis_group', gknob, I, dict(strength=.5, vertex_group='g', mid_level=0)); case('dis_global', placed(knob, (1, 0, 0), (.4, .5, .6), (1, 2, 1)), I, dict(direction='X', space='GLOBAL', strength=.4))
    J = 'SHRINKWRAP'; tgt = placed(ball(24, 12, 1.3), (.1, .2, 0), (.2, .3, 0)); small = placed(ball(24, 12, .6), (.1, .1, 0))
    for w in ('NEAREST_SURFACEPOINT', 'NEAREST_VERTEX', 'TARGET_PROJECT'): case('sw_' + w.lower(), knob, J, dict(wrap_method=w, target='@0'), [tgt])
    for w in ('INSIDE', 'OUTSIDE', 'OUTSIDE_SURFACE', 'ABOVE_SURFACE'): case('sw_mode_' + w.lower(), knob, J, dict(wrap_mode=w, target='@0', offset=.1), [tgt])
    case('sw_offset', knob, J, dict(target='@0', offset=.2), [tgt]); case('sw_group', gknob, J, dict(target='@0', vertex_group='g'), [small]); case('sw_smooth', knob, J, dict(target='@0', offset=.1, wrap_mode='ABOVE_SURFACE'), [placed(smooth(ball(24, 12, .6)), (.1, .1, 0))])
    pg = moved(flat(10, 3), Matrix.Translation((0, 0, 2)))
    case('sw_project', smooth(knob), J, dict(wrap_method='PROJECT', target='@0'), [tgt]); case('sw_project_neg', smooth(knob), J, dict(wrap_method='PROJECT', target='@0', use_negative_direction=True), [tgt]); case('sw_project_z', pg, J, dict(wrap_method='PROJECT', target='@0', use_project_z=True, use_negative_direction=True, use_positive_direction=False), [tgt]); case('sw_project_z_off', pg, J, dict(wrap_method='PROJECT', target='@0', use_project_z=True, use_negative_direction=True, offset=.1), [tgt])
    case('sw_project_lim', pg, J, dict(wrap_method='PROJECT', target='@0', use_project_z=True, use_negative_direction=True, project_limit=1.0), [tgt]); case('sw_project_cull', pg, J, dict(wrap_method='PROJECT', target='@0', use_project_z=True, use_negative_direction=True, cull_face='BACK'), [tgt]); case('sw_project_front', pg, J, dict(wrap_method='PROJECT', target='@0', use_project_z=True, use_negative_direction=True, cull_face='FRONT'), [tgt])
    case('sdf_flat', moved(knob, Matrix.Translation((0, 0, .8)) @ Matrix.Scale(.5, 4)), 'SURFACE_DEFORM', dict(target='@0'), [bumpy(6, 0, 3)], prep=bind_target, extra=rest_of); case('sdf_ngon', moved(knob, Matrix.Scale(.5, 4)), 'SURFACE_DEFORM', dict(target='@0', strength=.7), [prism([(-1, -1), (1.3, -1), (1.6, .3), (0, 1.5), (-1.4, .4)], -1, 1)], prep=bind_target, extra=rest_of)
    case('crv_x', moved(tall(), Matrix.Rotation(1.5708, 4, 'Y')), 'CURVE', dict(object='@0'), [curve([(-2, 0, 0), (0, 1, .5), (2, 0, 0), (3, -1, 1)])]); case('crv_z', tall(), 'CURVE', dict(object='@0', deform_axis='POS_Z'), [curve([(-2, 0, 0), (0, 1, .5), (2, 0, 0), (3, -1, 1)])]); case('crv_poly', moved(tall(), Matrix.Rotation(1.5708, 4, 'Y')), 'CURVE', dict(object='@0', deform_axis='NEG_X'), [curve([(-2, 0, 0), (0, 1, .5), (2, 0, 0), (3, -1, 1)], 'POLY')]); case('crv_cyc', moved(tall(), Matrix.Rotation(1.5708, 4, 'Y')), 'CURVE', dict(object='@0'), [curve([(-2, 0, 0), (0, 2, 0), (2, 0, 0), (0, -2, 0)], cyclic=True)])
    case('crv_y', moved(tall(), Matrix.Rotation(1.5708, 4, 'X')), 'CURVE', dict(object='@0', deform_axis='POS_Y'), [placed(curve([(-2, 0, 0), (0, 1, .5), (2, 0, 0), (3, -1, 1)]), (.5, 0, 0), (.3, 0, 0))])
    # data
    Q = 'MASK'
    case('mask', half, Q, dict(vertex_group='g')); case('mask_inv', half, Q, dict(vertex_group='g', invert_vertex_group=True)); case('mask_t', gknob, Q, dict(vertex_group='g', threshold=.6)); case('mask_smooth', gknob, Q, dict(vertex_group='g', threshold=.6, use_smooth=True))
    U = 'VERTEX_WEIGHT_EDIT'
    for f in ('LINEAR', 'SHARP', 'SMOOTH', 'ROOT', 'ICON_SPHERECURVE', 'STEP'): case('vwe_' + f.lower(), gknob, U, dict(vertex_group='g', falloff_type=f))
    case('vwe_inv', gknob, U, dict(vertex_group='g', invert_falloff=True)); case('vwe_add', half, U, dict(vertex_group='g', use_add=True, default_weight=.4, add_threshold=.3)); case('vwe_rem', gknob, U, dict(vertex_group='g', use_remove=True, remove_threshold=.5)); case('vwe_norm', grouped(knob, lambda c: .3 + .1 * c.y), U, dict(vertex_group='g', normalize=True)); case('vwe_mask', gknob, U, dict(vertex_group='g', falloff_type='STEP', mask_constant=.3))
    two_g = grouped(grouped(knob, lambda c: .4 + .3 * c.x if c.z > -.3 else None, 'a'), lambda c: .3 + .25 * c.y if c.z < .5 else None, 'b')
    for x in ('SET', 'ADD', 'SUB', 'MUL', 'DIV', 'DIF', 'AVG', 'MIN', 'MAX'): case('vwm_' + x.lower(), two_g, 'VERTEX_WEIGHT_MIX', dict(vertex_group_a='a', vertex_group_b='b', mix_mode=x))
    for x in ('ALL', 'A', 'B', 'OR'): case('vwm_on_' + x.lower(), two_g, 'VERTEX_WEIGHT_MIX', dict(vertex_group_a='a', vertex_group_b='b', mix_mode='ADD', mix_set=x, default_weight_a=.2, default_weight_b=.1))
    case('vwp_object', gknob, 'VERTEX_WEIGHT_PROXIMITY', dict(vertex_group='g', target='@0', min_dist=.5, max_dist=2.0), [placed(cube(.5), (1.5, 0, 0))])
    for x in ('VERTEX', 'EDGE', 'FACE'): case('vwp_' + x.lower(), gknob, 'VERTEX_WEIGHT_PROXIMITY', dict(vertex_group='g', target='@0', proximity_mode='GEOMETRY', proximity_geometry=[x], min_dist=0.0, max_dist=1.5), [placed(cube(.5), (1.5, 0, 0))])
    case('uvw', knob, 'UV_WARP', dict(offset=(.1, .2), scale=(2, .5), rotation=.5, center=(.3, .4))); case('uvw_obj', knob, 'UV_WARP', dict(object_from='@0', object_to='@1'), [empty, placed(empty, (.2, .3, 0), (0, 0, .5), (1.5, 1, 1))]); case('uvw_g', gknob, 'UV_WARP', dict(offset=(.1, .2), vertex_group='g'))
    case('uvp', knob, 'UV_PROJECT', dict(aspect_x=2.0, scale_x=1.5), [placed(empty, (0, 0, 3), (.2, .1, 0))], custom=projectors); case('uvp_two', knob, 'UV_PROJECT', {}, [placed(empty, (0, 0, 3)), placed(empty, (3, 0, 0), (0, 1.5708, 0))], custom=projectors)
    def cam(**k):
        def f():
            c = bpy.data.cameras.new('c'); o = bpy.data.objects.new('cam', c); bpy.context.scene.collection.objects.link(o)
            for a, b in k.items(): setattr(c, a, b)
            return o
        return f
    at = lambda c: [placed(c, (.3, .2, 5), (.1, .05, .2))]
    case('uvp_cam', knob, 'UV_PROJECT', {}, at(cam(lens=35)), custom=projectors); case('uvp_cam_aspect', knob, 'UV_PROJECT', dict(aspect_x=2.0, aspect_y=1.0, scale_x=1.5, scale_y=.7), at(cam(lens=35)), custom=projectors); case('uvp_cam_ortho', knob, 'UV_PROJECT', dict(aspect_x=1.0, aspect_y=1.6), at(cam(type='ORTHO', ortho_scale=3)), custom=projectors)
    case('ne_dir_off', smooth(knob), N, dict(mode='DIRECTIONAL', target='@0', offset=(.3, .4, 1)), [placed(empty, (.5, -.7, 4))], **K); case('ne_dir_par_off', smooth(knob), N, dict(mode='DIRECTIONAL', target='@0', offset=(.3, .4, 1), use_direction_parallel=True), [placed(empty, (.5, -.7, 4))], **K)
    dst = moved(ball(20, 10, 1.0), Matrix.Rotation(.1, 4, 'X')); src = lambda: weighted(applied(smooth(gknob), 'WEIGHTED_NORMAL'))
    def dt(n, d=dst, s=(src,), **p): case('dt_' + n, d, 'DATA_TRANSFER', dict(object='@0', **p), s, normals=True)
    for x in ('NEAREST', 'EDGE_NEAREST', 'EDGEINTERP_NEAREST', 'POLY_NEAREST', 'POLYINTERP_NEAREST', 'POLYINTERP_VNORPROJ'): dt('v_' + x.lower(), use_vert_data=True, data_types_verts=['VGROUP_WEIGHTS', 'BEVEL_WEIGHT_VERT'], vert_mapping=x)
    for x in ('NEAREST_NORMAL', 'NEAREST_POLYNOR', 'NEAREST_POLY', 'POLYINTERP_NEAREST', 'POLYINTERP_LNORPROJ'): dt('ln_' + x.lower(), smooth(dst), use_loop_data=True, data_types_loops=['CUSTOM_NORMAL'], loop_mapping=x); dt('luv_' + x.lower(), use_loop_data=True, data_types_loops=['UV'], loop_mapping=x)
    for x in ('VERT_NEAREST', 'NEAREST', 'POLY_NEAREST'): dt('e_' + x.lower(), use_edge_data=True, data_types_edges=['SHARP_EDGE', 'SEAM', 'CREASE', 'BEVEL_WEIGHT_EDGE'], edge_mapping=x)
    for x in ('NEAREST', 'NORMAL', 'POLYINTERP_PNORPROJ'): dt('p_' + x.lower(), use_poly_data=True, data_types_polys=['SMOOTH'], poly_mapping=x)
    def full(o):
        o.vertex_groups.new(name='g')
        for n, d, k in (('bevel_weight_vert', 'POINT', 'FLOAT'), ('crease_edge', 'EDGE', 'FLOAT'), ('bevel_weight_edge', 'EDGE', 'FLOAT'), ('sharp_edge', 'EDGE', 'BOOLEAN'), ('uv_seam', 'EDGE', 'BOOLEAN')): o.data.attributes.new(n, k, d)
        return o
    dstf = lambda: full(dst())
    for x in ('NEAREST', 'EDGE_NEAREST', 'EDGEINTERP_NEAREST', 'POLY_NEAREST', 'POLYINTERP_NEAREST', 'POLYINTERP_VNORPROJ'): dt('fv_' + x.lower(), dstf, use_vert_data=True, data_types_verts=['VGROUP_WEIGHTS', 'BEVEL_WEIGHT_VERT'], vert_mapping=x)
    for x in ('VERT_NEAREST', 'NEAREST', 'POLY_NEAREST'): dt('fe_' + x.lower(), dstf, use_edge_data=True, data_types_edges=['SHARP_EDGE', 'SEAM', 'CREASE', 'BEVEL_WEIGHT_EDGE'], edge_mapping=x)
    for x in ('ADD', 'SUB', 'MUL', 'MIX', 'ABOVE_THRESHOLD'): dt('fm_' + x.lower(), grouped(dst, lambda c: .5 + .3 * c.x), use_vert_data=True, data_types_verts=['VGROUP_WEIGHTS'], mix_mode=x, mix_factor=.6)
    dt('topo', smooth(knob), use_vert_data=True, data_types_verts=['VGROUP_WEIGHTS'], vert_mapping='TOPOLOGY', use_loop_data=True, data_types_loops=['CUSTOM_NORMAL', 'UV'], loop_mapping='TOPOLOGY'); dt('mix', smooth(dst), use_loop_data=True, data_types_loops=['CUSTOM_NORMAL'], loop_mapping='POLYINTERP_NEAREST', mix_factor=.5); dt('max', smooth(dst), use_loop_data=True, data_types_loops=['CUSTOM_NORMAL'], loop_mapping='POLYINTERP_NEAREST', use_max_distance=True, max_distance=.1); dt('group', grouped(smooth(dst), lambda c: 1.0 if c.x > 0 else 0.0), use_loop_data=True, data_types_loops=['CUSTOM_NORMAL'], loop_mapping='POLYINTERP_NEAREST', vertex_group='g')
    Y = 'SCREW'; prof = chain([(.5, 0, 0), (1, 0, .2), (.8, 0, .5)], [(0, 1), (1, 2)]); ring = lambda: obj([(1 + .2 * math.cos(a), 0, .2 * math.sin(a)) for a in [i * math.pi / 3 for i in range(6)]], [], [(i, (i + 1) % 6) for i in range(6)]); axis = chain([(0, 0, 0), (1, 0, .2), (.8, 0, .5), (0, 0, .9)], [(0, 1), (1, 2), (2, 3)])
    case('scr_prof', prof, Y, dict(steps=12)); case('scr_ring', ring, Y, dict(steps=12)); case('scr_merge', axis, Y, dict(steps=12, use_merge_vertices=True)); case('scr_spring', ring, Y, dict(steps=8, iterations=3, screw_offset=.6)); case('scr_half', prof, Y, dict(steps=6, angle=math.pi)); case('scr_x', prof, Y, dict(steps=6, axis='X', angle=2)); case('scr_face', moved(flat(2, .4), Matrix.Translation((1.5, 0, 0)) @ Matrix.Rotation(1.5708, 4, 'X')), Y, dict(steps=6, angle=2)); case('scr_flip', prof, Y, dict(steps=6, use_normal_flip=True, use_smooth_shade=False)); case('scr_calc', prof, Y, dict(steps=6, use_normal_calculate=True)); case('scr_uv', prof, Y, dict(steps=6, use_stretch_u=True, use_stretch_v=True)); case('scr_obj', prof, Y, dict(steps=6, object='@0', angle=3), [placed(empty, (.2, .1, 0), (.3, 0, 0))])
    Z = 'SKIN'
    for n, p, e in (('line', [(0, 0, 0), (0, 0, 1), (0, .3, 2)], [(0, 1), (1, 2)]), ('tee', [(0, 0, 0), (0, 0, 1), (0, 1, 2), (0, -1, 2)], [(0, 1), (1, 2), (1, 3)]), ('cross', [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1)], [(0, i) for i in range(1, 6)]), ('ring', [(math.cos(i), math.sin(i), 0) for i in [k * math.pi / 3 for k in range(6)]], [(i, (i + 1) % 6) for i in range(6)])): case('skin_' + n, chain(p, e), Z, {}, custom=lambda o, m: bpy.ops.object.skin_root_mark if False else None)
def applied(make, kind, **p):
    o = make(); m = o.modifiers.new('a', kind)
    for k, v in p.items(): setattr(m, k, v)
    bpy.context.view_layer.objects.active = o; bpy.ops.object.modifier_apply(modifier='a'); return o
def two(a, b):
    x, y = a(), b(); bm = bmesh.new(); bm.from_mesh(x.data); bm.from_mesh(y.data); bm.to_mesh(x.data); bm.free(); bpy.data.objects.remove(y); return x
def knobc():
    o = knob(); bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.holes_fill(bm, edges=bm.edges, sides=0); bm.to_mesh(o.data); bm.free(); return o
def weighted(o):
    for n, d, k in (('bevel_weight_vert', 'POINT', 'FLOAT'), ('crease_edge', 'EDGE', 'FLOAT'), ('bevel_weight_edge', 'EDGE', 'FLOAT'), ('sharp_edge', 'EDGE', 'BOOLEAN'), ('uv_seam', 'EDGE', 'BOOLEAN'), ('sharp_face', 'FACE', 'BOOLEAN')):
        a = o.data.attributes.get(n) or o.data.attributes.new(n, k, d)
        for i in range(len(a.data)): a.data[i].value = (i * 7 % 10) / 10 if k == 'FLOAT' else i % 3 == 0
    return o
def projectors(o, m):
    n = [x for x in bpy.context.scene.objects if x.type in ('EMPTY', 'CAMERA')]; m.projector_count = len(n)
    for p, x in zip(m.projectors, n): p.object = x
REST = {}
def bend(co): return Vector((co.x, co.y + .3 * co.x * co.x, co.z * (1 + .3 * co.x) + .4 * co.y))
def bind_then_bend(o, m, ob):
    REST['v'] = nums([x for v in o.data.vertices for x in v.co], 9); m.rest_source = 'BIND'; bpy.context.view_layer.objects.active = o; bpy.ops.object.correctivesmooth_bind(modifier='m')
    for v in o.data.vertices: v.co = bend(v.co)
def bind_target(o, m, ob):
    t = ob[0]; REST['v'] = nums([x for v in o.data.vertices for x in v.co], 9); REST['t'] = nums([x for v in t.data.vertices for x in v.co], 9); bpy.context.view_layer.objects.active = o; bpy.ops.object.surfacedeform_bind(modifier='m'); assert m.is_bound
    for v in t.data.vertices: v.co = bend(v.co)
def rest_of(o, m, ob): r = dict(rest=REST.copy()); REST.clear(); return r
main(run)
