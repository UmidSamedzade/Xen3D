import bpy
from mathutils import Vector
import math, struct
D, C, O = bpy.data, bpy.context, bpy.ops
def clear():
    for o in list(D.objects): D.objects.remove(o)
def mesh(v, e=(), f=(), n='o'):
    clear(); m = D.meshes.new(n); m.from_pydata(v, e, f); o = D.objects.new(n, m); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True); return o
def data(o): C.view_layer.update(); return o.evaluated_get(C.evaluated_depsgraph_get()).data
def shape(o): m = data(o); return [len(m.vertices), len(m.edges), len(m.polygons), [tuple(v.co) for v in m.vertices]]
def grid(n=4): clear(); O.mesh.primitive_grid_add(x_subdivisions=n, y_subdivisions=n, size=2); return C.object
# Build
o = grid(); m = o.modifiers.new('B', 'BUILD'); m.frame_start = 1; m.frame_duration = 20
for rev in (False, True):
    for rnd in (False, True):
        m.use_reverse, m.use_random_order, m.seed = rev, rnd, 3
        for f in (0, 1, 5, 11, 20, 30): C.scene.frame_set(f); e = data(o); fact(f'build {rev} {rnd} {f}', [len(e.vertices), len(e.edges), len(e.polygons), [tuple(round(x, 4) for x in p.center) for p in e.polygons]])
o = mesh([(i, 0, 0) for i in range(6)], [(i, i + 1) for i in range(5)]); m = o.modifiers.new('B', 'BUILD'); m.frame_duration = 10; C.scene.frame_set(5); fact('build edges', shape(o)); C.scene.frame_set(1)
# Mesh cache
o = grid(2); n = len(o.data.vertices); P = OUT + '/a.mdd'; Q = OUT + '/a.pc2'; fr = [[(v.co.x + .1 * k, v.co.y * (1 + .1 * k), .2 * k * math.sin(i)) for i, v in enumerate(o.data.vertices)] for k in range(5)]
with open(P, 'wb') as f: f.write(struct.pack('>2i5f', 5, n, *[k / 25 for k in range(5)])); [f.write(struct.pack('>3f', *p)) for k in fr for p in k]
with open(Q, 'wb') as f: f.write(b'POINTCACHE2\0' + struct.pack('<iiffi', 1, n, 1.0, 1.0, 5)); [f.write(struct.pack('<3f', *p)) for k in fr for p in k]
for kind, path in (('MDD', P), ('PC2', Q)):
    o.modifiers.clear(); m = o.modifiers.new('C', 'MESH_CACHE'); m.cache_format = kind; m.filepath = path
    for f in (1, 2, 3, 6, 40): C.scene.frame_set(f); fact(f'cache {kind} {f}', shape(o)[3])
    for k in (dict(factor=.5), dict(frame_start=2, frame_scale=.5), dict(interpolation='NONE', frame_scale=.3), dict(forward_axis='POS_X', up_axis='POS_Z'), dict(flip_axis=(True, False, True)), dict(play_mode='CUSTOM', time_mode='FRAME', eval_frame=2.5), dict(play_mode='CUSTOM', time_mode='FACTOR', eval_factor=.6)):
        o.modifiers.clear(); m = o.modifiers.new('C', 'MESH_CACHE'); m.cache_format = kind; m.filepath = path; [setattr(m, a, b) for a, b in k.items()]; C.scene.frame_set(4); fact(f'cache {kind} {sorted(k)}', shape(o)[3])
C.scene.frame_set(1)
# Skin
def skin(v, e, r=None, **k):
    o = mesh(v, e); m = o.modifiers.new('S', 'SKIN'); [setattr(m, a, b) for a, b in k.items()]
    if r: [setattr(s, 'radius', x) for s, x in zip(o.data.skin_vertices[0].data, r)]
    return o
o = skin([(0, 0, 0), (0, 0, 1), (.3, .2, 2)], [(0, 1), (1, 2)]); fact('skin new', [[s.radius, s.use_root, s.use_loose] for s in o.data.skin_vertices[0].data]); fact('skin chain', shape(o))
fact('skin chain, radii', shape(skin([(0, 0, 0), (0, .1, 1), (.3, .2, 2.4)], [(0, 1), (1, 2)], [(.3, .2), (.1, .15), (.2, .2)])))
fact('skin chain, smooth', shape(skin([(0, 0, 0), (0, .1, 1), (.3, .2, 2.4)], [(0, 1), (1, 2)], [(.3, .2), (.1, .15), (.2, .2)], branch_smoothing=.5, use_smooth_shade=True)))
o = skin([(0, 0, 0), (0, 0, 1), (.8, 0, 1.6), (-.7, .2, 1.7), (0, .8, 1.5)], [(0, 1), (1, 2), (1, 3), (1, 4)], [(.2, .2), (.2, .2), (.12, .12), (.15, .1), (.1, .1)]); e = data(o); fact('skin branches', [len(e.vertices), [round(x, 3) for x in Vector([max(v.co[i] for v in e.vertices) - min(v.co[i] for v in e.vertices) for i in range(3)])]])
# Volumes
def ball(): clear(); O.mesh.primitive_uv_sphere_add(segments=16, ring_count=8, radius=1); return C.object
b = ball()
def vol(**k): v = D.volumes.new('V'); V = D.objects.new('V', v); C.collection.objects.link(V); m = V.modifiers.new('a', 'MESH_TO_VOLUME'); m.object = b; [setattr(m, a, x) for a, x in k.items()]; return V
def back(V, **k): q = D.meshes.new('t'); T = D.objects.new('T', q); C.collection.objects.link(T); m = T.modifiers.new('a', 'VOLUME_TO_MESH'); m.object = V; [setattr(m, a, x) for a, x in k.items()]; e = data(T); return [len(e.vertices), len(e.polygons), [round(max(v.co[i] for v in e.vertices), 3) if len(e.vertices) else 0 for i in range(3)]]
fact('volume grid', back(vol(), resolution_mode='GRID')); fact('volume grid size', back(vol(resolution_mode='VOXEL_SIZE', voxel_size=.1), resolution_mode='GRID')); fact('volume by voxels', back(vol(), resolution_mode='VOXEL_AMOUNT', voxel_amount=16)); fact('volume threshold', back(vol(interior_band_width=.4), threshold=.5))
for d in list(D.objects): D.objects.remove(d)
O.mesh.primitive_grid_add(x_subdivisions=3, y_subdivisions=2); o = C.object
for only in (False, True):
    m = o.modifiers.new('s', 'SOLIDIFY'); m.thickness = .2; m.use_rim = True; m.use_rim_only = only; C.view_layer.update(); k = o.evaluated_get(C.evaluated_depsgraph_get()).data
    fact(f'solidify corners, rim only {only}', [[sorted(k.edges[l.edge_index].vertices) for l in k.loops], [list(p.vertices) for p in k.polygons]]); fact(f'solidify corners fit {only}', all(sorted((k.loops[c].vertex_index, k.loops[p.loop_start + (i + 1) % p.loop_total].vertex_index)) == sorted(k.edges[k.loops[c].edge_index].vertices) for p in k.polygons for i, c in enumerate(p.loop_indices))); o.modifiers.clear()
