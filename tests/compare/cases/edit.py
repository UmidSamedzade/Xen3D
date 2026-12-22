"""bmesh, operators, queries and numpy access."""
import bpy, bmesh, math
import numpy as np
from mathutils import Vector, Matrix
import kit as K


def bm_of(o): bm = bmesh.new(); bm.from_mesh(o.data); return bm
def done(bm, o): bm.normal_update(); bm.to_mesh(o.data); bm.free(); o.data.update(); return o

@K.case
def cleanup_chain():
    """What scripts do after joining parts: weld, dissolve, recalc."""
    v, f = [], []
    for i in range(4):
        b = len(v); v += [(x + i, y, z) for z in (0, 1) for y in (0, 1) for x in (0, 1)]; f += [tuple(b + k for k in q) for q in ((0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5))]
    f[7] = f[7][::-1]; o = K.obj('row', v, f); bm = bm_of(o); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5); K.fact('welded', [len(bm.verts), len(bm.edges), len(bm.faces)], 0)
    inner = [f for f in bm.faces if abs(f.normal.x) > .9 and .5 < f.calc_center_median().x < 3.5]; K.fact('inner', len(inner), 0); bmesh.ops.delete(bm, geom=inner, context='FACES'); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); K.known('volume', bm.calc_volume(signed=True), 4, 1e-6)
    bmesh.ops.dissolve_limit(bm, angle_limit=.01, verts=bm.verts, edges=bm.edges); K.fact('dissolved', [len(bm.verts), len(bm.faces)], 0); done(bm, o); K.mesh('row', o, 1e-5, topo=True)
@K.case
def primitives():
    for n, f in (('cube', lambda b: bmesh.ops.create_cube(b, size=2)), ('uv', lambda b: bmesh.ops.create_uvsphere(b, u_segments=16, v_segments=8, radius=1)), ('ico', lambda b: bmesh.ops.create_icosphere(b, subdivisions=3, radius=1)), ('cone', lambda b: bmesh.ops.create_cone(b, segments=12, radius1=1, radius2=.5, depth=2, cap_ends=True, cap_tris=True)), ('grid', lambda b: bmesh.ops.create_grid(b, x_segments=4, y_segments=3, size=1)), ('circle', lambda b: bmesh.ops.create_circle(b, segments=9, radius=1, cap_ends=True))):
        o = K.obj(n, [], []); bm = bmesh.new(); r = f(bm); K.fact(n + '.returned', len(r['verts']), 0); done(bm, o); K.mesh(n, o, 1e-5, topo=True, closed=n in ('cube', 'uv', 'ico', 'cone')); co = np.array([v.co for v in o.data.vertices]); K.fact(n + '.order', co[:12], 1e-5, abs=True)
@K.case
def primitive_operators():
    for n, kw in (('cube', {}), ('uv_sphere', {'segments': 24, 'ring_count': 12}), ('ico_sphere', {'subdivisions': 2}), ('cylinder', {'vertices': 20, 'depth': 3}), ('cone', {'radius2': .3}), ('torus', {'major_segments': 24, 'minor_segments': 8}), ('plane', {'size': 3})):  # the monkey is Blender's own GPL mesh: not offered
        getattr(bpy.ops.mesh, f'primitive_{n}_add')(location=(1, 2, 3), **kw); o = bpy.context.object; K.fact(n + '.at', o.location, 1e-6); K.mesh(n, o, 1e-4, topo=True, closed=n != 'plane'); K.fact(n + '.uv', [len(o.data.uv_layers), o.data.uv_layers.active.name if o.data.uv_layers else ''], 0)
        if o.data.uv_layers: uv = np.empty(len(o.data.loops) * 2, np.float32); o.data.uv_layers.active.data.foreach_get('uv', uv); K.fact(n + '.uv mean', uv.reshape(-1, 2).mean(0), 1e-3, abs=True)
@K.case
def extrude_inset_tower():
    o = K.box('b', (2, 2, 1)); bm = bm_of(o)
    for i in range(3):
        bm.normal_update(); top = max(bm.faces, key=lambda f: f.calc_center_median().z); bmesh.ops.inset_region(bm, faces=[top], thickness=.2, depth=0); r = bmesh.ops.extrude_face_region(bm, geom=[top]); bmesh.ops.translate(bm, vec=(0, 0, .5), verts=[g for g in r['geom'] if isinstance(g, bmesh.types.BMVert)]); bmesh.ops.delete(bm, geom=[top], context='FACES') if top.is_valid else None
    done(bm, o); K.mesh('tower', o, 1e-5, topo=True)
@K.case
def inset_individual():
    o = K.uv_sphere('s', 1, 12, 6, smooth=False); bm = bm_of(o); bmesh.ops.inset_individual(bm, faces=bm.faces[:], thickness=.05, depth=.03, use_even_offset=True); done(bm, o); K.mesh('s', o, topo=True)
@K.case
def bisect_and_cap():
    o = K.uv_sphere('s', 1, 32, 16); bm = bm_of(o); r = bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(.1, .2, .1), plane_no=(.3, .5, 1), clear_outer=True, dist=1e-6); e = [x for x in r['geom_cut'] if isinstance(x, bmesh.types.BMEdge)]; K.fact('cut edges', len(e), 0); bmesh.ops.contextual_create(bm, geom=e); done(bm, o); K.mesh('half', o)
@K.case
def bridge_two_rings():
    bm = bmesh.new(); a = bmesh.ops.create_circle(bm, segments=16, radius=1); b = bmesh.ops.create_circle(bm, segments=16, radius=.5); bmesh.ops.translate(bm, vec=(0, 0, 1), verts=b['verts']); r = bmesh.ops.bridge_loops(bm, edges=bm.edges[:]); K.fact('faces', len(r['faces']), 0); o = K.obj('t', [], []); done(bm, o); K.mesh('tube', o, 1e-4, closed=False, volume=False)
@K.case
def bevel_op():
    o = K.box('c', (2, 2, 2)); bm = bm_of(o); e = [x for x in bm.edges if abs((x.verts[0].co - x.verts[1].co).z) > 1]; bmesh.ops.bevel(bm, geom=e, offset=.3, offset_type='OFFSET', segments=4, profile=.5, affect='EDGES'); done(bm, o); K.mesh('c', o, topo=True)
@K.case
def spin_screw():
    bm = bmesh.new(); v = [bm.verts.new(p) for p in ((1, 0, 0), (1.5, 0, 0), (1.5, 0, .5), (1, 0, .5))]; e = [bm.edges.new((v[i], v[(i + 1) % 4])) for i in range(4)]; bmesh.ops.spin(bm, geom=v + e, cent=(0, 0, 0), axis=(0, 0, 1), angle=2 * math.pi, steps=24, use_merge=True); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); o = K.obj('r', [], []); done(bm, o); K.mesh('ring', o, topo=True)
@K.case
def more_ops():
    def run(n, f, closed=True, **k): o = K.uv_sphere(n, 1, 12, 6, smooth=False); bm = bm_of(o); f(bm); done(bm, o); K.mesh(n, o, closed=closed, **k)
    run('subdivide', lambda b: bmesh.ops.subdivide_edges(b, edges=b.edges[:], cuts=2, use_grid_fill=True), topo=True)
    run('poke', lambda b: bmesh.ops.poke(b, faces=b.faces[:], offset=.1), topo=True)
    run('triangulate', lambda b: bmesh.ops.triangulate(b, faces=b.faces[:]), topo=True)
    run('hull', lambda b: bmesh.ops.convex_hull(b, input=b.verts[:]), closed=False)
    run('solidify', lambda b: bmesh.ops.solidify(b, geom=b.faces[:], thickness=.1))
    run('split_edges', lambda b: bmesh.ops.split_edges(b, edges=b.edges[:]), closed=False, topo=True)
    run('dissolve_edges', lambda b: bmesh.ops.dissolve_edges(b, edges=[e for e in b.edges if abs(e.verts[0].co.z) < 1e-6 and abs(e.verts[1].co.z) < 1e-6], use_verts=True), topo=True)
    run('reverse', lambda b: bmesh.ops.reverse_faces(b, faces=b.faces[:]), topo=True)
    run('symmetrize', lambda b: bmesh.ops.symmetrize(b, input=b.verts[:] + b.edges[:] + b.faces[:], direction='X', dist=1e-5))
    run('holes', lambda b: (b.faces.ensure_lookup_table(), bmesh.ops.delete(b, geom=[b.faces[20], b.faces[40]], context='FACES'), bmesh.ops.holes_fill(b, edges=b.edges[:], sides=4)), topo=True)
    run('degenerate', lambda b: (b.verts.ensure_lookup_table(), setattr(b.verts[5], 'co', b.verts[6].co.copy()), bmesh.ops.dissolve_degenerate(b, dist=1e-4, edges=b.edges[:])))
@K.case
def bmesh_walk():
    o = K.uv_sphere('s', 1, 10, 5); bm = bm_of(o); bm.verts.ensure_lookup_table(); bm.edges.ensure_lookup_table(); bm.faces.ensure_lookup_table(); v = bm.verts[7]
    K.fact('valence', [len(x.link_edges) for x in bm.verts], 0); K.fact('normal', v.normal, 1e-5); K.fact('face angles', [e.calc_face_angle(0) for e in bm.edges[:20]], 1e-5); K.fact('other', sorted(e.other_vert(v).index for e in v.link_edges), 0); K.fact('median', bm.faces[3].calc_center_median(), 1e-5); K.fact('shell', v.calc_shell_factor(), 1e-4); K.fact('boundary', sum(e.is_boundary for e in bm.edges), 0)
    l = bm.loops.layers.uv.new('UV'); bm.faces[0].loops[0][l].uv = (.25, .75); d = bm.verts.layers.float.new('w'); bm.verts[2][d] = .5; g = bm.verts.layers.deform.verify(); bm.verts[1][g][0] = .7; done(bm, o); K.fact('uv kept', o.data.uv_layers['UV'].data[o.data.polygons[0].loop_start].uv, 1e-6); K.fact('layer kept', o.data.attributes['w'].data[2].value, 1e-6)
@K.case
def queries():
    from mathutils.bvhtree import BVHTree; from mathutils.kdtree import KDTree
    o = K.uv_sphere('s', 1, 32, 16); dg = bpy.context.evaluated_depsgraph_get(); t = BVHTree.FromObject(o, dg); K.fact('ray', t.ray_cast(Vector((3, .1, .2)), Vector((-1, 0, 0)))[0], 1e-5); K.fact('ray distance', t.ray_cast(Vector((3, .1, .2)), Vector((-1, 0, 0)))[3], 1e-5); K.fact('miss', t.ray_cast(Vector((3, 3, 3)), Vector((1, 0, 0)))[0]); K.fact('nearest', t.find_nearest(Vector((.3, 2, 1)))[0], 1e-5)
    k = KDTree(len(o.data.vertices)); [k.insert(v.co, v.index) for v in o.data.vertices]; k.balance(); K.fact('kd', k.find((0, .3, .9))[1], 0); K.fact('kd n', [round(x[2], 5) for x in k.find_n((0, .3, .9), 5)], 1e-4); K.fact('kd range', len(k.find_range((0, .3, .9), .4)), 0)
    r = o.ray_cast((0, 0, 5), (0, 0, -1)); K.fact('object ray', [r[0], *r[1]], 1e-5); r = bpy.context.scene.ray_cast(dg, (0, 5, .05), (0, -1, 0)); K.fact('scene ray', [r[0], *r[1], *r[2]], 1e-4); K.fact('overlap', len(t.overlap(BVHTree.FromObject(K.box('b', (1, 1, 1), (1, 0, 0)), bpy.context.evaluated_depsgraph_get()))) > 0, 0)
@K.case
def normals_numpy():
    o = K.cyl('c', 1, 2, 12); me = o.data; me.polygons.foreach_set('use_smooth', [True] * len(me.polygons)); me.set_sharp_from_angle(angle=math.radians(40)); a = np.empty(len(me.loops) * 3, np.float32); me.corner_normals.foreach_get('vector', a); K.fact('corner normals', a, 1e-4, abs=True); me.calc_loop_triangles(); K.fact('triangles', len(me.loop_triangles), 0); t = np.empty(len(me.loop_triangles) * 3, np.int32); me.loop_triangles.foreach_get('vertices', t); K.fact('all corners used', len(set(t.tolist())), 0)
    n = np.empty(len(me.vertices) * 3, np.float32); me.vertex_normals.foreach_get('vector', n); K.fact('vertex normals', n, 1e-4, abs=True); me.normals_split_custom_set([(0, 0, 1)] * len(me.loops)); me.corner_normals.foreach_get('vector', a); K.fact('custom', a, 2e-3, abs=True)
@K.case
def join_transform_modes():
    a = K.box('a', (1, 1, 1), (1, 0, 0)); b = K.box('b', (1, 1, 1), (0, 3, 0)); b.rotation_euler = (0, 0, .5); b.scale = (1, 2, 1); K.only(b, a); bpy.ops.object.join(); K.fact('count', len(bpy.context.scene.objects), 0); K.mesh('joined', a, 1e-5, topo=True); a.scale = (2, 1, 1); a.rotation_euler = (.2, 0, 0); K.only(a); bpy.ops.object.transform_apply(location=True, rotation=True, scale=True); K.mesh('applied', a, 1e-5); K.fact('scale', a.scale, 0)
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.subdivide(number_cuts=1); bpy.ops.mesh.normals_make_consistent(inside=False); bpy.ops.object.mode_set(mode='OBJECT'); K.mesh('subdivided', a, 1e-5, topo=True); bpy.ops.object.shade_smooth(); bpy.ops.object.origin_set(type='ORIGIN_GEOMETRY'); K.fact('origin', a.location, 1e-4); bpy.ops.object.duplicate(); K.fact('names', sorted(o.name for o in bpy.data.objects), 0)
@K.case
def apply_modifier_op():
    o = K.box('a', (1, 1, 1)); K.mod(o, 'SUBSURF', levels=2); K.mod(o, 'BOOLEAN', name='cut', object=K.cyl('c', .2, 3, 16), operation='DIFFERENCE'); K.only(o); bpy.ops.object.modifier_apply(modifier='Subsurf'); K.fact('left', [m.name for m in o.modifiers], 0); bpy.ops.object.modifier_apply(modifier='cut'); K.fact('verts', len(o.data.vertices), .1); K.mesh('a', o)
@K.case
def errors_are_errors():
    """A wrong call must raise, and as the same kind of exception."""
    def kind(f):
        try: f()
        except Exception as e: return type(e).__name__
        return 'nothing raised'
    o = K.box('a', (1, 1, 1)); K.only(o); import bpy.ops as ops
    K.fact('missing modifier', kind(lambda: ops.object.modifier_apply(modifier='no')), 0); K.fact('unknown property', kind(lambda: setattr(o.modifiers.new('m', 'BEVEL'), 'segmnts', 2)), 0); K.fact('unknown enum', kind(lambda: setattr(o.modifiers['m'], 'limit_method', 'NOPE')), 0); K.fact('missing object', kind(lambda: bpy.data.objects['zz']), 0); K.fact('wrong keyword', kind(lambda: ops.mesh.primitive_cube_add(sizes=2)), 0)
    K.fact('bad length', kind(lambda: o.data.vertices.foreach_set('co', [0.] * 5)), 0); K.fact('get length', kind(lambda: o.data.vertices.foreach_get('co', np.empty(5, np.float32))), 0); K.fact('read-only', kind(lambda: setattr(o.data.polygons[0], 'area', 2)), 0); K.fact('no file', kind(lambda: bpy.ops.wm.obj_import(filepath='D:/none.obj')), 0); K.fact('bad node', kind(lambda: K.mat().node_tree.nodes.new('ShaderNodeNope')), 0); K.fact('bad type', kind(lambda: setattr(o, 'location', (1, 2))), 0); K.fact('bad op', kind(lambda: ops.mesh.nothing_here()), 0)

K.main()
