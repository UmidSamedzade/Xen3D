"""Reference results of bmesh.ops: blender -b --factory-startup --python make_ops.py -- out.json"""
import bpy, bmesh, json, math, random, sys
from mathutils import Matrix, Vector, noise
OP = bmesh.ops; cases = []; R = random.Random(7)

def grid(x, y, bump=0.0, scale=1.0):
    b = bmesh.new(); OP.create_grid(b, x_segments=x, y_segments=y, size=1)
    for v in b.verts: v.co.z = bump * noise.noise(v.co * 3); v.co *= scale
    return b
def cube(cuts=0):
    b = bmesh.new(); OP.create_cube(b, size=2)
    if cuts: OP.subdivide_edges(b, edges=b.edges[:], cuts=cuts, use_grid_fill=True)
    return b
def cyl(n, tri=False, r2=1.0):
    b = bmesh.new(); OP.create_cone(b, cap_ends=True, cap_tris=tri, segments=n, radius1=1, radius2=r2, depth=2); return b
def sphere(u, v, jit=0.0):
    b = bmesh.new(); OP.create_uvsphere(b, u_segments=u, v_segments=v, radius=1)
    for x in b.verts: x.co *= 1 + jit * (R.random() - .5)
    return b
def star(n):
    b = bmesh.new(); b.faces.new([b.verts.new((math.cos(2 * math.pi * i / n) * (1 if i % 2 else .45), math.sin(2 * math.pi * i / n) * (1 if i % 2 else .45), 0)) for i in range(n)]); return b
def ell():
    b = bmesh.new(); P = [(0, 0), (3, 0), (3, 1), (1, 1), (1, 3), (0, 3)]; A = [b.verts.new((x, y, 0)) for x, y in P]; B = [b.verts.new((x, y, 1)) for x, y in P]
    b.faces.new(A[::-1]); b.faces.new(B)
    for i in range(6): j = (i + 1) % 6; b.faces.new((A[i], A[j], B[j], B[i]))
    return b
def soup(b):
    """Every face on its own vertices."""
    OP.split_edges(b, edges=b.edges[:]); return b
def dirty(b, n):
    fs = b.faces[:]; R.shuffle(fs); OP.reverse_faces(b, faces=fs[:n]); return b
def slivers(n):
    """A strip whose lower side has extra points that nearly touch the edge above: caps, needles, near-duplicates."""
    b = grid(n, 1); OP.triangulate(b, faces=b.faces[:])
    for e in R.sample(b.edges[:], n // 2):
        _, v = bmesh.utils.edge_split(e, e.verts[0], .5)
    OP.triangulate(b, faces=b.faces[:]); return b

def prep(b, seams=True):
    uv = b.loops.layers.uv.new('UVMap')
    for i, f in enumerate(b.faces):
        f.material_index = 1 if f.calc_center_median().x > .1 else 0
        for l in f.loops: l[uv].uv = (l.vert.co.x * .3 + l.vert.co.z * .2 + (i % 3 if seams else 0), l.vert.co.y * .4 + .1 * l.vert.co.z)
    b.normal_update(); b.verts.index_update(); b.edges.index_update(); b.faces.index_update(); b.verts.ensure_lookup_table(); b.edges.ensure_lookup_table(); b.faces.ensure_lookup_table(); return b
def dump(b):
    uv = b.loops.layers.uv.active; b.verts.index_update()
    return dict(v=[round(c, 7) for v in b.verts for c in v.co], e=[v.index for e in b.edges for v in e.verts], n=[len(f.verts) for f in b.faces], c=[v.index for f in b.faces for v in f.verts], uv=[round(c, 7) for f in b.faces for l in f.loops for c in l[uv].uv], m=[f.material_index for f in b.faces])
def measure(b):
    b.normal_update(); uv = b.loops.layers.uv.active; area = [0, 0]; uva = 0; s = Vector()
    for f in b.faces:
        a = f.calc_area(); area[f.material_index] += a; s += f.normal * a; p = [l[uv].uv for l in f.loops]; uva += sum(p[i - 1].cross(p[i]) for i in range(len(p))) / 2
    return dict(verts=len(b.verts), edges=len(b.edges), faces=len(b.faces), open=sum(e.is_boundary for e in b.edges), wire=sum(e.is_wire for e in b.edges), area=area, volume=b.calc_volume(signed=True), uv_area=uva, normal=list(s))
def case(name, b, op, free=False, pick=None, **k):
    """`pick`: element kind -> predicate or list. free: Blender's choice between equal options is arbitrary there; compare measures, not counts."""
    prep(b, op != 'holes_fill'); inp = dump(b); args = dict(k); sel = {}
    for kind, p in (pick or {}).items():
        q = [x for x in getattr(b, kind) if (p(x) if callable(p) else x.index in p)]; sel[kind] = [x.index for x in q]; args[kind] = q
    geom = args.pop('geom_all', None) and b.verts[:] + b.edges[:] + b.faces[:]
    if geom: args['input' if op == 'symmetrize' else 'geom'] = geom
    if op in ('duplicate', 'split'): args = dict(geom=args['faces'])
    if op == 'delete': args = dict(geom=args.get('verts', []) + args.get('edges', []) + args.get('faces', []), context=k['context'])
    if op == 'extrude_face_region': fs = args['faces']; args = dict(geom=fs + list({e for f in fs for e in f.edges}) + list({v for f in fs for v in f.verts}))
    if op == 'poke' and 'center_mode' not in args: args['center_mode'] = 'MEAN_WEIGHTED'
    r = getattr(OP, op)(b, **args)
    if op == 'extrude_face_region': [setattr(x, 'co', x.co + Vector((.1, .2, .5))) for x in r['geom'] if isinstance(x, bmesh.types.BMVert)]
    if op == 'extrude_discrete_faces': [setattr(v, 'co', v.co + f.normal * .1) for f in r['faces'] for v in f.verts]
    if op == 'extrude_edge_only': [setattr(x, 'co', x.co + Vector((0, 0, 1))) for x in r['geom'] if isinstance(x, bmesh.types.BMVert)]
    p = {a: (sorted(x) if isinstance(x, set) else list(x) if isinstance(x, (Vector, tuple)) else x) for a, x in k.items() if a != 'geom_all'}
    cases.append(dict(name=name, op=op, args=p, sel=sel, mesh=inp, want=measure(b), free=free)); b.free()

allv, alle, allf = dict(verts=lambda x: 1), dict(edges=lambda x: 1), dict(faces=lambda x: 1); ve = {**allv, **alle}
for nm, b in (('cube', cube(3)), ('cylinder', cyl(24)), ('sphere', sphere(16, 8, .2)), ('grid', grid(9, 7, .3)), ('ell', ell())): case('weld ' + nm, soup(b), 'remove_doubles', pick=allv, dist=.0001)
b = grid(12, 12, .2)
for v in b.verts: v.co += Vector((R.random(), R.random(), 0)) * .002
case('weld tiny', b, 'remove_doubles', pick=allv, dist=.0001)
b = grid(10, 10)
for v in b.verts: v.co.x = round(v.co.x * 2.5) / 2.5
case('weld columns', b, 'remove_doubles', pick=allv, dist=.001)
for nm, b in (('cube', cube(3)), ('sphere', sphere(16, 8, .2)), ('ell', ell()), ('cylinder', cyl(16)), ('bump grid', grid(8, 8, .5)), ('open cup', None)):
    if b is None:
        b = sphere(16, 8); OP.delete(b, geom=[v for v in b.verts if v.co.z > .3], context='VERTS')
    case('recalc ' + nm, dirty(b, len(b.faces) // 3), 'recalc_face_normals', pick=allf)
b = cube(1); c = cube(1); me = bpy.data.meshes.new('t'); OP.scale(c, vec=(.5, .5, .5), verts=c.verts); c.to_mesh(me); b.from_mesh(me); case('recalc nested', dirty(b, 20), 'recalc_face_normals', pick=allf)
for a in (.0174, .1, .3):
    for nm, mk in (('cube', lambda: cube(4)), ('ell', ell), ('cylinder', lambda: cyl(24, True)), ('grid', lambda: grid(8, 8))): case('limit %s %.3f' % (nm, a), mk(), 'dissolve_limit', pick=ve, angle_limit=a)
    case('limit material %.3f' % a, cube(4), 'dissolve_limit', pick=ve, angle_limit=a, delimit={'MATERIAL'}); case('limit uv %.3f' % a, cube(4), 'dissolve_limit', pick=ve, angle_limit=a, delimit={'UV'})
case('limit bumpy', grid(20, 20, .15), 'dissolve_limit', free=True, pick=ve, angle_limit=.12); case('limit sphere', sphere(32, 16), 'dissolve_limit', free=True, pick=ve, angle_limit=.25)
case('limit tiny', grid(6, 6, scale=1e-5), 'dissolve_limit', pick=ve, angle_limit=.01)
for i in range(3): case('degenerate %d' % i, slivers(12), 'dissolve_degenerate', pick=alle, dist=.0001)
b = grid(8, 8, .2)
for v in list(b.verts)[::5]: v.co = (Vector(v.co) + (v.link_edges[0].other_vert(v).co - v.co) * .9999)
case('degenerate short', b, 'dissolve_degenerate', pick=alle, dist=.001)
case('dissolve verts', grid(6, 6), 'dissolve_verts', pick=dict(verts=lambda v: v.index in (8, 10, 24, 3))); case('dissolve edges', grid(6, 6), 'dissolve_edges', pick=dict(edges=lambda e: e.index % 7 == 0)); case('dissolve edges verts', grid(6, 6), 'dissolve_edges', pick=dict(edges=lambda e: abs(e.verts[0].co.x) < .01 and abs(e.verts[1].co.x) < .01), use_verts=True)
case('dissolve faces', grid(6, 6), 'dissolve_faces', pick=dict(faces=lambda f: f.index < 9)); case('dissolve faces verts', cube(3), 'dissolve_faces', pick=dict(faces=lambda f: f.normal.z > .9), use_verts=True)
def warped():
    b = grid(7, 7, .15)
    for v in b.verts: v.co += Vector((R.random() - .5, R.random() - .5, 0)) * .12
    return b
for q in ('BEAUTY', 'FIXED', 'ALTERNATE', 'SHORT_EDGE', 'LONG_EDGE'): case('triangulate ' + q, warped(), 'triangulate', pick=allf, quad_method=q)
for g in ('BEAUTY', 'EAR_CLIP'): case('triangulate star ' + g, star(40), 'triangulate', pick=allf, ngon_method=g); case('triangulate ell ' + g, ell(), 'triangulate', pick=allf, ngon_method=g)
b = cube(2); OP.triangulate(b, faces=b.faces[:]); case('join', b, 'join_triangles', pick=allf, angle_face_threshold=.7, angle_shape_threshold=.7)
b = warped(); OP.triangulate(b, faces=b.faces[:]); case('join loose', b, 'join_triangles', free=True, pick=allf, angle_face_threshold=.7, angle_shape_threshold=.7)
for c in ('VERTS', 'EDGES', 'FACES_ONLY', 'EDGES_FACES', 'FACES', 'FACES_KEEP_BOUNDARY'):
    k = 'verts' if c == 'VERTS' else 'edges' if c in ('EDGES', 'EDGES_FACES') else 'faces'; case('delete ' + c, grid(6, 6, .2), 'delete', pick={k: lambda x: x.index % 5 == 0}, context=c); case('delete cube ' + c, cube(2), 'delete', pick={k: lambda x: x.index < 14}, context=c)
for inner, outer in ((0, 0), (1, 0), (0, 1)):
    for nm, mk in (('cube', lambda: cube(3)), ('sphere', lambda: sphere(16, 9, .2)), ('ell', ell), ('star', lambda: star(36))): case('bisect %s %d%d' % (nm, inner, outer), mk(), 'bisect_plane', geom_all=True, dist=1e-5, plane_co=Vector((.13, .21, .0)), plane_no=Vector((.6, .75, .2)), clear_inner=bool(inner), clear_outer=bool(outer))
case('split edges', grid(6, 6, .2), 'split_edges', pick=dict(edges=lambda e: e.index % 3 == 0)); case('split edges all', cube(2), 'split_edges', pick=alle)
up = dict(faces=lambda f: f.normal.z > .9); some = dict(faces=lambda f: f.index % 5 < 2)
case('extrude cube', cube(2), 'extrude_face_region', pick=up); case('extrude plane', grid(3, 3), 'extrude_face_region', pick=allf); case('extrude patchy', grid(6, 6, .1), 'extrude_face_region', pick=some)
case('extrude discrete', cube(1), 'extrude_discrete_faces', pick=allf); case('extrude edges', grid(3, 3), 'extrude_edge_only', pick=dict(edges=lambda e: e.is_boundary))
for even in (False, True):
    for nm, mk, s in (('cube', lambda: cube(2), up), ('sphere', lambda: sphere(12, 8), up), ('patchy', lambda: grid(6, 6), some), ('ell', ell, up), ('cylinder', lambda: cyl(12), up)):
        case('inset region %s %d' % (nm, even), mk(), 'inset_region', pick=s, thickness=.05, depth=.02, use_even_offset=even, use_boundary=True); case('inset individual %s %d' % (nm, even), mk(), 'inset_individual', pick=s, thickness=.05, depth=.02, use_even_offset=even)
case('inset no boundary', grid(4, 4), 'inset_region', pick=allf, thickness=.05, use_even_offset=True); case('inset outset', grid(6, 6), 'inset_region', pick=dict(faces=lambda f: f.index in (14, 15, 20, 21)), thickness=.05, use_even_offset=True, use_boundary=True, use_outset=True)
case('inset interpolate', cube(2), 'inset_region', pick=up, thickness=.05, use_even_offset=True, use_interpolate=True, use_boundary=True)
def rings(a, b_, turn=0, z=1):
    b = bmesh.new()
    for n, h in ((a, 0), (b_, z)):
        V = [b.verts.new((math.cos(2 * math.pi * i / n + turn * h), math.sin(2 * math.pi * i / n + turn * h), h)) for i in range(n)]; [b.edges.new((V[i], V[(i + 1) % n])) for i in range(n)]
    return b
case('bridge equal', rings(12, 12), 'bridge_loops', pick=alle); case('bridge turned', rings(12, 12, .2), 'bridge_loops', pick=alle); case('bridge unequal', rings(12, 7), 'bridge_loops', free=True, pick=alle)
def tube(n=12):
    b = cyl(n); OP.delete(b, geom=[f for f in b.faces if abs(f.normal.z) > .9], context='FACES_ONLY'); return b
b = tube(); c = tube(); OP.translate(c, vec=(0, 0, 3), verts=c.verts); c.to_mesh(me); b.from_mesh(me); case('bridge tubes', b, 'bridge_loops', pick=dict(edges=lambda e: e.is_boundary and .5 < e.verts[0].co.z < 2.5))
case('holes', tube(), 'holes_fill', pick=alle, sides=0); b = cube(2); OP.delete(b, geom=[f for f in b.faces if f.index % 9 == 4], context='FACES'); case('holes small', b, 'holes_fill', pick=alle, sides=4)
case('loop fill', tube(), 'edgeloop_fill', pick=dict(edges=lambda e: e.is_boundary))
for cuts in (1, 2, 3): case('subdivide grid %d' % cuts, cube(1), 'subdivide_edges', pick=alle, cuts=cuts, use_grid_fill=True)
b = grid(3, 3, .2); OP.triangulate(b, faces=b.faces[:]); case('subdivide tris', b, 'subdivide_edges', pick=alle, cuts=1, use_grid_fill=True); b = grid(3, 3, .2); OP.triangulate(b, faces=b.faces[:]); case('subdivide tris 3', b, 'subdivide_edges', pick=alle, cuts=3, use_grid_fill=True)
case('subdivide row', grid(4, 4), 'subdivide_edges', pick=dict(edges=lambda e: abs(e.verts[0].co.y - e.verts[1].co.y) < .01), cuts=2); case('subdivide some', grid(5, 5), 'subdivide_edges', pick=dict(edges=lambda e: e.index % 4 == 0), cuts=1); case('subdivide star', star(12), 'subdivide_edges', pick=alle, cuts=2, use_grid_fill=True)
for c in ('MEAN_WEIGHTED', 'MEAN', 'BOUNDS'): case('poke ' + c, ell(), 'poke', pick=dict(faces=lambda f: len(f.verts) == 4), offset=.2, center_mode=c)
case('connect', grid(5, 5), 'connect_verts', pick=dict(verts=lambda v: (v.index // 6 + v.index % 6) % 3 == 0)); case('connect star', star(12), 'connect_verts', pick=dict(verts=lambda v: v.index % 4 == 0))
b = sphere(12, 8, .3); OP.convex_hull(b, input=b.verts[:]); b.free()
for d in ('X', '-X', 'Y', '-Y', 'Z', '-Z'):
    b = sphere(12, 7); OP.translate(b, vec=(.2, .15, .1), verts=b.verts); case('symmetrize ' + d, b, 'symmetrize', direction=d, dist=.0001, geom_all=True)
case('duplicate', cube(1), 'duplicate', pick=up); case('split', cube(2), 'split', pick=up)
json.dump(cases, open(sys.argv[sys.argv.index('--') + 1], 'w'), separators=(',', ':')); print(len(cases), 'cases')
