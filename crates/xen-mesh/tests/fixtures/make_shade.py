"""Reference sharp edges, corner normals and tangents. blender -b --factory-startup --python make_shade.py -- shade.json"""
import bpy, bmesh, sys, json, math, random
out = []; F = lambda v: [float('%.6g' % x) for x in v]
def add(name, make, angle, keep=False, custom=False, ngons=False):
    random.seed(7); bm = bmesh.new(); uvl = bm.loops.layers.uv.new('UVMap'); make(bm, uvl); me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    if keep: me.attributes.new('sharp_edge', 'BOOLEAN', 'EDGE'); me.attributes['sharp_edge'].data[3].value = True
    v = [[float('%.9g' % x) for x in v.co] for v in me.vertices]; f = [list(p.vertices) for p in me.polygons]; e = [list(e.vertices) for e in me.edges]; uv = [[float('%.9g' % x) for x in u.uv] for u in me.uv_layers[0].data]
    o = bpy.data.objects.new(name, me); bpy.context.collection.objects.link(o); bpy.context.view_layer.objects.active = o; [x.select_set(x == o) for x in bpy.context.scene.objects]
    bpy.ops.object.shade_smooth_by_angle(angle=angle, keep_sharp_edges=keep); sharp = [i for i, e in enumerate(me.edges) if e.use_edge_sharp]; n = [[float('%.9g' % x) for x in c.vector] for c in me.corner_normals]
    t = None
    if all(len(x) < 5 for x in f): me.calc_tangents(uvmap='UVMap'); t = [F(l.tangent) + [l.bitangent_sign] for l in me.loops]
    out.append(dict(name=name, v=v, f=f, e=e, uv=uv, angle=angle, keep=keep, sharp=sharp, n=n, t=t))
def jit(bm, k):
    for v in bm.verts: v.co += __import__('mathutils').Vector([random.uniform(-k, k) for _ in range(3)])
def sphere(bm, uvl): bmesh.ops.create_uvsphere(bm, u_segments=16, v_segments=9, radius=1, calc_uvs=True); jit(bm, .06)
def ico(bm, uvl): bmesh.ops.create_icosphere(bm, subdivisions=3, radius=1, calc_uvs=True); jit(bm, .05)
def grid(bm, uvl): bmesh.ops.create_grid(bm, x_segments=9, y_segments=9, size=1, calc_uvs=True); jit(bm, .08)
def mirror(bm, uvl):
    grid(bm, uvl)
    for f in bm.faces:
        for l in f.loops: l[uvl].uv.x = abs(l[uvl].uv.x - .5)
def cube(bm, uvl): bmesh.ops.create_cube(bm, size=2, calc_uvs=True)
def mixed(bm, uvl):
    cube(bm, uvl); bmesh.ops.subdivide_edges(bm, edges=bm.edges, cuts=3, use_grid_fill=True); bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if f.index % 3 == 0]); jit(bm, .1)
    for f in bm.faces:
        for l in f.loops: l[uvl].uv = (l.vert.co.x * .3 + l.vert.co.z * .1, l.vert.co.y * .4 - l.vert.co.z * .2)
def cyl(bm, uvl): bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=True, segments=12, radius1=1, radius2=.6, depth=2, calc_uvs=True)
def nouv(bm, uvl):
    grid(bm, uvl)
    for f in bm.faces:
        if f.index % 4 == 0:
            for l in f.loops: l[uvl].uv = (.5, .5)
def ngon(bm, uvl): bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=12, radius1=1, radius2=.6, depth=2, calc_uvs=True)
for nm, m in dict(sphere=sphere, ico=ico, grid=grid, mirror=mirror, cube=cube, mixed=mixed, cyl=cyl, nouv=nouv, ngon=ngon).items():
    for a in (0, 20, 30, 60, 180): add(f'{nm} {a}', m, math.radians(a), keep=a == 60)
json.dump(out, open(sys.argv[sys.argv.index('--') + 1], 'w'), separators=(',', ':')); print('cases', len(out))
