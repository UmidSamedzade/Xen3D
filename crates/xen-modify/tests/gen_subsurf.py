import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen_lib import *
def cr(f): return edgeattr(cube(), 'crease_edge', f)
def loose():
    return obj([(0, 0, 0), (1, 0, 0), (1.5, 1, 0), (1, 2, 1), (3, 0, 0), (4, 0, 0), (4, 1, 0), (3, 1, 0.5)], [(4, 5, 6, 7)], [(0, 1), (1, 2), (2, 3)])
def nonman():
    return obj([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (0, 0, 1), (1, 0, 1), (0, -1, 0), (1, -1, .2)], [(0, 1, 2, 3), (0, 1, 5, 4), (1, 0, 6, 7)])
def knob():
    """An unwrapped lump: a grid ball with a pulled nose, five UV islands."""
    bpy.ops.mesh.primitive_cube_add(size=2); o = bpy.context.object
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.subdivide(number_cuts=3); bpy.ops.uv.smart_project(angle_limit=.9, island_margin=.03); bpy.ops.object.mode_set(mode='OBJECT')
    for v in o.data.vertices: c = v.co.normalized(); v.co = c * (1 + .5 * max(0, c.x) ** 3 + .1 * math.sin(4 * c.z)) + Vector((0, 0, .2 * c.y * c.y))
    bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.calc_center_median().z > 1.02], context='FACES'); bm.to_mesh(o.data); bm.free(); return o
def run():
    S = 'SUBSURF'; L = lambda n, **k: dict(levels=n, render_levels=n, **k)
    for n in (1, 2, 3): case('sub_cube_%d' % n, cube(), S, L(n))
    case('sub_cube_simple2', cube(), S, L(2, subdivision_type='SIMPLE'))
    case('sub_cube_nolimit', cube(), S, L(2, use_limit_surface=False))
    case('sub_monkey_1', suzanne, S, L(1)); case('sub_monkey_2', suzanne, S, L(2))
    case('sub_monkey_simple', suzanne, S, L(1, subdivision_type='SIMPLE'))
    case('sub_monkey_nolimit', suzanne, S, L(2, use_limit_surface=False))
    case('sub_ngon', prism([(0, 0), (2, 0), (2.5, 1), (1, 1.6), (-.4, 1)]), S, L(2))
    case('sub_ico', op(bpy.ops.mesh.primitive_ico_sphere_add, subdivisions=1), S, L(3))
    five = [(0, 0), (2, 0), (2.5, 1), (1, 1.6), (-.4, 1)]
    case('sub_ico_4', op(bpy.ops.mesh.primitive_ico_sphere_add, subdivisions=1), S, L(4, quality=5)); case('sub_ngon_3', prism(five), S, L(3)); case('sub_ngon_4', prism(five), S, L(4, quality=5))
    for n in (5, 6, 12):
        ring = lambda n=n: obj([(math.cos(2 * math.pi * i / n), math.sin(2 * math.pi * i / n), 0) for i in range(n)], [tuple(range(n))])
        for l in (1, 2, 3): case('sub_simple_%d_%d' % (n, l), ring, S, L(l, subdivision_type='SIMPLE'))
    case('sub_cone', op(bpy.ops.mesh.primitive_cone_add, vertices=9, end_fill_type='TRIFAN'), S, L(2))
    case('sub_grid', bumpy(3), S, L(2)); case('sub_grid_corners', bumpy(3), S, L(2, boundary_smooth='PRESERVE_CORNERS'))
    case('sub_crease_full', cr(lambda a, b: 1.0 if a.z > 0 and b.z > 0 else 0), S, L(3))
    case('sub_crease_semi', cr(lambda a, b: .55 if a.z > 0 and b.z > 0 else 0), S, L(3))
    case('sub_crease_mixed', cr(lambda a, b: .3 if a.x > 0 and b.x > 0 else (.8 if a.z > 0 and b.z > 0 else 0)), S, L(3))
    case('sub_crease_one', cr(lambda a, b: 1.0 if a.z > 0 and b.z > 0 and a.x > 0 and b.x > 0 else 0), S, L(2))
    case('sub_crease_vert', edgeattr(cube(), 'crease_vert', lambda a: .9 if a.z > 0 and a.x > 0 else .4, domain='POINT'), S, L(2))
    case('sub_crease_off', cr(lambda a, b: 1.0), S, L(2, use_creases=False))
    case('sub_loose', loose, S, L(2)); case('sub_nonman', nonman, S, L(2))
    for u in ('NONE', 'PRESERVE_CORNERS', 'PRESERVE_CORNERS_AND_JUNCTIONS', 'PRESERVE_CORNERS_JUNCTIONS_AND_CONCAVE', 'SMOOTH_ALL'): case('sub_uv_' + u.lower(), knob, S, L(1, uv_smooth=u))
    case('sub_group', grouped(cube(), lambda c: .5 + .5 * c.x), S, L(2))
    case('sub_mat', mats(cube(), lambda p: p.index % 3), S, L(1))
    case('sub_level4', cr(lambda a, b: .4 if a.z > 0 and b.z > 0 else 0), S, L(4))
    case('sub_smooth_normals', smooth(knob), S, L(1), normals=True)
main(run)
