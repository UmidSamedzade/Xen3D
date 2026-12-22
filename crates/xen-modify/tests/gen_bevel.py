import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen_lib import *
def P(w, seg=1, angle=30, limit='ANGLE', **k): return dict(width=w, segments=seg, limit_method=limit, angle_limit=math.radians(angle), **k)
def ww(make, fn): return edgeattr(make, 'bevel_weight_edge', fn)
L = [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)]
star = [((1 if i % 2 else .45) * math.cos(math.pi * i / 5), (1 if i % 2 else .45) * math.sin(math.pi * i / 5)) for i in range(10)]
cross = [(1, 0), (2, 0), (2, 1), (3, 1), (3, 2), (2, 2), (2, 3), (1, 3), (1, 2), (0, 2), (0, 1), (1, 1)]
stairs = [(0, 0), (3, 0), (3, 1), (2, 1), (2, 2), (1, 2), (1, 3), (0, 3)]
hexa = [(math.cos(math.pi * i / 3), math.sin(math.pi * i / 3)) for i in range(6)]
def pyramid(n, h=1.0): return lambda: obj([(math.cos(2 * math.pi * i / n), math.sin(2 * math.pi * i / n), 0) for i in range(n)] + [(0, 0, h)], [tuple(range(n))[::-1]] + [(i, (i + 1) % n, n) for i in range(n)])
def flat(n=4): return op(bpy.ops.mesh.primitive_grid_add, x_subdivisions=n, y_subdivisions=n, size=n)
def near(a, b, c, d): return (a - Vector(c)).length < 1e-4 and (b - Vector(d)).length < 1e-4 or (b - Vector(c)).length < 1e-4 and (a - Vector(d)).length < 1e-4
corner3 = boolean(box(0, 2, 0, 2, 0, 2), box(1, 3, 1, 3, 1, 3))                 # a cube with a corner cut out: every kind of corner
def fold(ang): c, s = math.cos(ang), math.sin(ang); return lambda: obj([(0, -1, 0), (0, 0, 0), (0, 1, 0), (1, -1, 0), (1, 0, 0), (1, 1, 0), (-c, -1, s), (-c, 0, s), (-c, 1, s)], [(0, 3, 4, 1), (1, 4, 5, 2), (6, 0, 1, 7), (7, 1, 2, 8)])
def openbox():
    o = cube()(); bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.normal.z > .9], context='FACES'); bm.to_mesh(o.data); bm.free(); return o
def tee(): return boolean(box(-2, 2, -.5, .5, -.5, .5), box(-.4, .4, 0, 2, -.4, .4), 'UNION')()
def uvcube():
    o = cube()(); return o
def run():
    B = 'BEVEL'; case('bev_straight_on', straight_on, B, P(.02, 1, 45))
    for s in (1, 2, 3, 4, 5, 8): case('bev_cube_s%d' % s, cube(), B, P(.2, s))
    for n, pr in (('025', .25), ('07', .7), ('1', 1.0), ('015', .15), ('0', 0.0)):
        case('bev_cube_p%s_s4' % n, cube(), B, P(.3, 4, profile=pr)); case('bev_cube_p%s_s3' % n, cube(), B, P(.3, 3, profile=pr))
    one = lambda a, b: 1.0 if near(a, b, (1, 1, -1), (1, 1, 1)) else 0
    two = lambda a, b: 1.0 if near(a, b, (1, 1, -1), (1, 1, 1)) or near(a, b, (1, 1, 1), (-1, 1, 1)) else 0
    three = lambda a, b: 1.0 if near(a, b, (1, 1, -1), (1, 1, 1)) or near(a, b, (1, 1, 1), (-1, 1, 1)) or near(a, b, (1, 1, 1), (1, -1, 1)) else 0
    mixed = lambda a, b: .25 if near(a, b, (1, 1, -1), (1, 1, 1)) else (.6 if near(a, b, (1, 1, 1), (-1, 1, 1)) else (1.0 if near(a, b, (1, 1, 1), (1, -1, 1)) else 0))
    for n, w in (('one', one), ('two', two), ('three', three), ('mixed', mixed)):
        for s in (1, 4): case('bev_w_%s_s%d' % (n, s), ww(cube(), w), B, P(.3, s, limit='WEIGHT'))
    case('bev_w_all_mixed', ww(cube(), lambda a, b: .5 + .2 * (a.x + b.y) * .5 + .15 * a.z), B, P(.3, 3, limit='WEIGHT'))
    case('bev_L', prism(L), B, P(.15, 3)); case('bev_L_s1', prism(L), B, P(.15, 1))
    for m in ('PATCH', 'ARC'):
        for s in (1, 3, 4): case('bev_L_%s_s%d' % (m.lower(), s), prism(L), B, P(.15, s, miter_outer='MITER_' + m))
        case('bev_corner_' + m.lower(), corner3, B, P(.12, 3, miter_outer='MITER_' + m)); case('bev_star_' + m.lower(), prism(star, 0, .5), B, P(.05, 3, miter_outer='MITER_' + m))
    case('bev_L_inner_arc', prism(L), B, P(.12, 3, miter_inner='MITER_ARC', spread=.1)); case('bev_L_both_arc', prism(L), B, P(.12, 3, miter_inner='MITER_ARC', miter_outer='MITER_ARC', spread=.07))
    case('bev_star', prism(star, 0, .5), B, P(.05, 3)); case('bev_cross', prism(cross), B, P(.15, 2)); case('bev_stairs', prism(stairs), B, P(.2, 3))
    case('bev_hex', prism(hexa), B, P(.1, 3)); case('bev_hex_s4', prism(hexa), B, P(.1, 4)); case('bev_tri', prism([(0, 0), (2, 0), (.5, 1)]), B, P(.1, 4))
    case('bev_cyl', cyl(1, 2, 32), B, P(.15, 3)); case('bev_cyl_s1', cyl(1, 2, 32), B, P(.15, 1)); case('bev_cone', op(bpy.ops.mesh.primitive_cone_add, vertices=16), B, P(.1, 3, 50))
    for n in (3, 4, 5, 8): case('bev_pyr%d' % n, pyramid(n), B, P(.08, 4, 5)); case('bev_pyr%d_s3' % n, pyramid(n), B, P(.08, 3, 5)); case('bev_pyr%d_s1' % n, pyramid(n), B, P(.08, 1, 5))
    case('bev_tetra', obj_tetra, B, P(.1, 5)); case('bev_ico', op(bpy.ops.mesh.primitive_ico_sphere_add, subdivisions=1), B, P(.05, 3, 5)); case('bev_ico2', op(bpy.ops.mesh.primitive_ico_sphere_add, subdivisions=2), B, P(.03, 2, 5))
    case('bev_dodeca', dodeca, B, P(.08, 4))
    case('bev_corner', corner3, B, P(.12, 3)); case('bev_corner_s1', corner3, B, P(.12, 1)); case('bev_corner_s4', corner3, B, P(.12, 4))
    for s in (1, 4):
        case('bev_grid_one_s%d' % s, ww(flat(), lambda a, b: 1.0 if near(a, b, (0, 0, 0), (1, 0, 0)) else 0), B, P(.2, s, limit='WEIGHT'))
        case('bev_grid_line_s%d' % s, ww(flat(), lambda a, b: 1.0 if abs(a.y) + abs(b.y) < 1e-4 else 0), B, P(.2, s, limit='WEIGHT'))
        case('bev_grid_L_s%d' % s, ww(flat(), lambda a, b: 1.0 if near(a, b, (0, 0, 0), (1, 0, 0)) or near(a, b, (0, 0, 0), (0, 1, 0)) else 0), B, P(.2, s, limit='WEIGHT'))
        case('bev_grid_T_s%d' % s, ww(flat(), lambda a, b: 1.0 if near(a, b, (0, 0, 0), (1, 0, 0)) or near(a, b, (0, 0, 0), (0, 1, 0)) or near(a, b, (0, 0, 0), (-1, 0, 0)) else 0), B, P(.2, s, limit='WEIGHT'))
        case('bev_grid_X_s%d' % s, ww(flat(), lambda a, b: 1.0 if max(abs(a.x), abs(a.y), abs(b.x), abs(b.y)) < 1.1 and min(a.length, b.length) < .1 else 0), B, P(.2, s, limit='WEIGHT'))
        case('bev_fold_s%d' % s, fold(1.0), B, P(.2, s)); case('bev_openbox_s%d' % s, openbox, B, P(.2, s))
        case('bev_tee_s%d' % s, tee, B, P(.06, s)); case('bev_hole_s%d' % s, boolean(cube(), cyl(.5, 3, 32)), B, P(.1, s))
        case('bev_ico_one_s%d' % s, ww(op(bpy.ops.mesh.primitive_ico_sphere_add, subdivisions=1), lambda a, b: 1.0 if a.z > .9 or b.z > .9 else 0), B, P(.1, s, limit='WEIGHT'))
        case('bev_ico_end_s%d' % s, ww(op(bpy.ops.mesh.primitive_ico_sphere_add, subdivisions=1), lambda a, b: 1.0 if (a + b).x > .8 and max(a.z, b.z) > .9 else 0), B, P(.1, s, limit='WEIGHT'))
    case('bev_slot', boolean(cube(), box(-.3, .3, -2, 2, .5, 2)), B, P(.1, 3)); case('bev_notch', boolean(cube(), box(-.3, .3, -.3, .4, .5, 2)), B, P(.1, 3)); case('bev_notch_arc', boolean(cube(), box(-.3, .3, -.3, .4, .5, 2)), B, P(.1, 3, miter_outer='MITER_ARC'))
    case('bev_two_holes', boolean(boolean(cube(2, (2, 1, .4)), cyl(.4, 3, 24, loc=(-1, 0, 0))), cyl(.5, 3, 40, loc=(.8, .1, 0))), B, P(.05, 3)); case('bev_cross_holes', boolean(boolean(cube(), cyl(.5, 3, 24)), cyl(.35, 3, 20, (math.pi / 2, 'X'))), B, P(.04, 2))
    case('bev_ball_cut', boolean(cube(), op(bpy.ops.mesh.primitive_uv_sphere_add, radius=1.25, segments=24, ring_count=12)), B, P(.03, 2)); case('bev_union_ball', boolean(cube(), op(bpy.ops.mesh.primitive_uv_sphere_add, radius=1.25, segments=24, ring_count=12), 'UNION'), B, P(.03, 2))
    case('bev_wedge_cut', boolean(cube(), moved(cube(), Matrix.Translation((1, .3, 1)) @ Matrix.Rotation(.6, 4, 'Y') @ Matrix.Rotation(.4, 4, 'Z'))), B, P(.06, 3)); case('bev_wedge_union', boolean(cube(), moved(cube(1.2), Matrix.Translation((1, .3, 1)) @ Matrix.Rotation(.6, 4, 'Y') @ Matrix.Rotation(.4, 4, 'Z')), 'UNION'), B, P(.06, 3))
    for t in ('WIDTH', 'DEPTH', 'PERCENT', 'ABSOLUTE'):
        k = dict(offset_type=t); w = .2
        if t == 'PERCENT': k['width_pct'] = 20.0
        case('bev_type_' + t.lower(), prism([(0, 0), (2, 0), (.5, 1)]), B, P(w if t != 'DEPTH' else .08, 2, **k)); case('bev_type_%s_hole' % t.lower(), boolean(cube(), cyl(.5, 3, 16)), B, P(.1 if t != 'DEPTH' else .05, 2, **k))
    case('bev_vert_cube', cube(), B, P(.3, 1, affect='VERTICES')); case('bev_vert_cube_s4', cube(), B, P(.3, 4, affect='VERTICES')); case('bev_vert_grid', flat(3), B, P(.2, 3, affect='VERTICES')); case('bev_vert_pyr', pyramid(5), B, P(.2, 4, affect='VERTICES'))
    case('bev_vert_group', grouped(cube(), lambda c: (1.0 if c.x > 0 else 0)), B, P(.3, 2, affect='VERTICES', limit='VGROUP', vertex_group='g'))
    case('bev_group', grouped(cube(), lambda c: 1.0 if c.z > 0 else None), B, P(.2, 3, limit='VGROUP', vertex_group='g')); case('bev_group_inv', grouped(cube(), lambda c: 1.0 if c.z > 0 else None), B, P(.2, 3, limit='VGROUP', vertex_group='g', invert_vertex_group=True)); case('bev_group_part', grouped(cube(), lambda c: .5 + .3 * c.x), B, P(.2, 3, limit='VGROUP', vertex_group='g'))
    case('bev_none', op(bpy.ops.mesh.primitive_uv_sphere_add, segments=12, ring_count=8), B, P(.02, 2, limit='NONE'))
    case('bev_clamp_cube', cube(), B, P(3, 3)); case('bev_clamp_L', prism(L), B, P(3, 2)); case('bev_clamp_thin', cube(2, (1, 1, .05)), B, P(.3, 3)); case('bev_clamp_hole', boolean(cube(), box(-.9, .9, -.9, .8, -2, 2)), B, P(.3, 3)); case('bev_clamp_tri', prism([(0, 0), (2, 0), (.5, 1)], 0, .3), B, P(1, 3)); case('bev_clamp_cyl', cyl(1, 2, 32), B, P(1.5, 2)); case('bev_clamp_corner', corner3, B, P(2, 3))
    case('bev_clamp_stairs', prism([(0, 0), (3, 0), (3, .1), (2, .1), (2, 2), (0, 2)]), B, P(.5, 2)); case('bev_noclamp_L', prism(L), B, P(.3, 2, use_clamp_overlap=False)); case('bev_clamp_verts', prism(L), B, P(3, 2, affect='VERTICES'))
    case('bev_noslide_wedge', ww(prism([(0, 0), (2, 0), (.5, 1)]), lambda a, b: 1.0 if abs(a.y) + abs(b.y) + abs(a.z - 1) + abs(b.z - 1) < 1e-4 or abs(a.z - 1) + abs(b.z - 1) + abs(a.x - 2) + abs(b.x - .5) < 1e-4 or abs(a.z - 1) + abs(b.z - 1) + abs(b.x - 2) + abs(a.x - .5) < 1e-4 else 0), B, P(.15, 3, limit='WEIGHT', loop_slide=False))
    case('bev_mat', mats(cube(), lambda p: p.index % 3), B, P(.2, 3)); case('bev_mat_set', mats(cube(), lambda p: p.index % 3), B, P(.2, 3, material=1))
    case('bev_smooth', smooth(cube()), B, P(.2, 3), normals=True); case('bev_harden', smooth(cube()), B, P(.2, 3, harden_normals=True), normals=True); case('bev_harden_cyl', smooth(cyl(1, 2, 32)), B, P(.1, 3, harden_normals=True), normals=True)
    for f in ('NEW', 'AFFECTED', 'ALL'): case('bev_fstr_' + f.lower(), prism(L), B, P(.1, 2, face_strength_mode='FSTR_' + f))
    case('bev_marks', edgeattr(edgeattr(cube(), 'sharp_edge', lambda a, b: a.z + b.z > 1.9, 'BOOLEAN'), 'uv_seam', lambda a, b: a.x + b.x > 1.9, 'BOOLEAN'), B, P(.2, 2, mark_seam=True, mark_sharp=True))
    case('bev_marks_off', edgeattr(edgeattr(cube(), 'sharp_edge', lambda a, b: a.z + b.z > 1.9, 'BOOLEAN'), 'uv_seam', lambda a, b: a.x + b.x > 1.9, 'BOOLEAN'), B, P(.2, 2))
    case('bev_marks_one', edgeattr(edgeattr(cube(), 'sharp_edge', lambda a, b: a.z + b.z > 1.9 and a.x + b.x > 1.9, 'BOOLEAN'), 'uv_seam', lambda a, b: a.x + b.x > 1.9 and a.y + b.y > -1.9, 'BOOLEAN'), B, P(.2, 2, mark_seam=True, mark_sharp=True))
    def plate(n):
        def f():
            bpy.ops.mesh.primitive_cube_add(size=1); a = bpy.context.object; a.data.transform(Matrix.Diagonal((2, 1.2, .06, 1))); bm = bmesh.new()
            for i in range(n):
                for j in range(n): bmesh.ops.create_cone(bm, cap_ends=True, segments=32, radius1=.04, radius2=.04, depth=.2, matrix=Matrix.Translation(((i + 1) / (n + 1) * 2 - 1, (j + 1) / (n + 1) * 1.2 - .6, 0)))
            me = bpy.data.meshes.new('c'); bm.to_mesh(me); bm.free(); b = bpy.data.objects.new('c', me); bpy.context.scene.collection.objects.link(b); m = a.modifiers.new('b', 'BOOLEAN'); m.object = b; m.solver = 'EXACT'
            bpy.context.view_layer.objects.active = a; bpy.ops.object.modifier_apply(modifier='b'); bpy.data.objects.remove(b); return a
        return f
    case('bev_plate', plate(3), B, P(.005, 3)); case('bev_plate_free', plate(3), B, P(.005, 3, use_clamp_overlap=False)); case('bev_plate_s1', plate(4), B, P(.005, 1))
    case('bev_cutoff', cube(), B, P(.2, 3, vmesh_method='CUTOFF')); case('bev_cutoff_L', prism(L), B, P(.12, 4, vmesh_method='CUTOFF'))
# A subdivided cube cut by a slanted plane: corners where two bevelled edges run almost straight on in a bent face.
def straight_on(): return obj([(-0.125,-0.125,-0.125),(0.125,-0.125,-0.125),(0.125,-0.125,0.125),(0.125,0.125,-0.125),(-0.15239199,0.0,-0.15239199),(-0.15239199,-0.15239199,0.0),(0.0,0.15239199,-0.15239199),(0.15239199,0.15239199,0.0),(0.15239199,0.0,-0.15239199),(0.15239199,0.0,0.15239199),(0.15239199,-0.15239199,0.0),(0.0,-0.15239199,-0.15239199),(0.0,-0.15239199,0.15239199),(0.20987654,0.0,0.0),(0.0,-0.20987654,0.0),(0.0,0.0,-0.20987654),(0.065749764,0.18507473,0.0),(0.12694553,0.12694553,0.11612186),(0.12750065,0.11358854,0.12750065),(0.12751032,0.12130298,0.12130298),(0.089669324,0.0,0.17605191),(0.035252172,0.18593988,-0.035252172),(0.0,0.18254296,-0.0724615),(0.051750854,-0.051750854,0.17473707),(0.0,-0.1145717,0.16665837),(-0.10865071,0.10865071,-0.13610137),(-0.08861397,0.13297348,-0.13297348),(-0.16670762,0.0,-0.11444111),(-0.13708743,0.06984046,-0.13708743),(-0.09082156,-0.14820758,0.09082156),(-0.04100207,-0.14340696,0.14340696),(-0.15986931,-0.13256952,0.0),(-0.14662458,-0.14662458,0.02631882),(-0.16678712,-0.06345897,-0.06345897)], [(0,5,31,33,27,4),(31,5,32),(4,27,28),(22,6,26),(7,16,17),(7,3,6,22,21,16),(3,7,13,8),(9,13,7,17,19,18),(13,9,2,10),(8,13,10,1),(1,10,14,11),(10,2,12,14),(14,12,30,29,32,5),(11,14,5,0),(6,15,4,28,25,26),(6,3,8,15),(15,8,1,11),(4,15,11,0),(9,18,20),(12,24,30),(2,9,20,23,24,12),(21,22,26,25,28,27,33,31,32,29,30,24,23,20,18,19,17,16)])
def obj_tetra(): return obj([(1, 1, 1), (-1, -1, 1), (-1, 1, -1), (1, -1, -1)], [(0, 2, 1), (0, 1, 3), (0, 3, 2), (1, 2, 3)])
def dodeca():
    f = (1 + 5 ** .5) / 2; bm = bmesh.new(); pts = [(x, y, z) for x in (1, -1) for y in (1, -1) for z in (1, -1)] + [q for a in (1 / f, -1 / f) for b in (f, -f) for q in ((0, a, b), (a, b, 0), (b, 0, a))]
    for p in pts: bm.verts.new(p)
    bmesh.ops.convex_hull(bm, input=bm.verts); bmesh.ops.dissolve_limit(bm, angle_limit=.01, verts=bm.verts, edges=bm.edges); me = bpy.data.meshes.new('d'); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new('d', me); bpy.context.scene.collection.objects.link(o); return o
main(run)
