"""Times each deform and generate modifier on a grid of half a million vertices. Run it in Blender (blender -b --factory-startup --python) and with PYTHONPATH=python."""
import bpy, time, sys
O, C, D = bpy.ops, bpy.context, bpy.data; only = [a for a in sys.argv[1:] if a.isupper()]
for o in list(D.objects): D.objects.remove(o)
O.mesh.primitive_grid_add(x_subdivisions=707, y_subdivisions=707, size=2); g = C.object
l = D.lattices.new('L'); L = D.objects.new('L', l); C.collection.objects.link(L); l.points_u = l.points_v = l.points_w = 4; L.scale = (2.2, 2.2, 2); l.points[5].co_deform.z += .4
e = D.objects.new('E', None); C.collection.objects.link(e); e.location = (.3, .2, .4); f = D.objects.new('F', None); C.collection.objects.link(f); f.location = (1, 1, 1); O.mesh.primitive_cube_add(size=2.4); cage = C.object
v = g.vertex_groups.new(name='V'); n = len(g.data.vertices); v.add(range(0, n, 2), .5, 'REPLACE'); t = D.textures.new('T', 'CLOUDS'); w = g.vertex_groups.new(name='W'); w.add(range(n), .7, 'REPLACE')
def go(name, kind, on=g, **k):
    if only and kind not in only: return
    m = on.modifiers.new('m', kind)
    for a, b in k.items(): setattr(m, a, b)
    C.view_layer.update(); best = 1e9
    for i in range(3):
        on.data.vertices[0].co.z = .001 * i; on.data.update(); s = time.perf_counter(); C.view_layer.update(); r = on.evaluated_get(C.evaluated_depsgraph_get()).data; c = len(r.vertices); best = min(best, time.perf_counter() - s)
    on.modifiers.clear(); print(f'@ {name:24} {best * 1000:9.1f} ms  {c} vertices', flush=True)
go('nothing', 'MASK', show_viewport=False); go('lattice', 'LATTICE', object=L); go('hook', 'HOOK', object=e, falloff_radius=1, falloff_type='SMOOTH', strength=.5); go('warp', 'WARP', object_from=e, object_to=f, falloff_radius=1); go('wave', 'WAVE', height=.2)
go('displace texture', 'DISPLACE', texture=t); go('solidify complex', 'SOLIDIFY', solidify_mode='NON_MANIFOLD', nonmanifold_boundary_mode='NONE'); go('solidify', 'SOLIDIFY'); go('build', 'BUILD', frame_duration=1); go('weight mix texture', 'VERTEX_WEIGHT_MIX', vertex_group_a='V', vertex_group_b='W', mix_set='ALL', mask_texture=t); go('ocean', 'OCEAN', geometry_mode='DISPLACE', viewport_resolution=16); go('decimate', 'DECIMATE', ratio=.5)
if not only or 'SKIN' in only:
    m = D.meshes.new('s'); k = 5000; m.from_pydata([(i * .1, (i % 7) * .02, 0) for i in range(k)], [(i, i + 1) for i in range(k - 1)], []); s = D.objects.new('s', m); C.collection.objects.link(s); C.view_layer.objects.active = s; go('skin, 5000 joints', 'SKIN', s)
if not only or 'BIND' in only:
    O.mesh.primitive_grid_add(x_subdivisions=100, y_subdivisions=100, size=2); q = C.object; m = q.modifiers.new('m', 'MESH_DEFORM'); m.object = cage; m.precision = 5; s = time.perf_counter(); O.object.meshdeform_bind(modifier='m'); C.view_layer.update(); len(q.evaluated_get(C.evaluated_depsgraph_get()).data.vertices); print(f'@ mesh deform bind 10k     {(time.perf_counter() - s) * 1000:9.1f} ms'); q.modifiers.clear()
    a = q.vertex_groups.new(name='A'); a.add([v.index for v in q.data.vertices if abs(v.co.x) > .95], 1, 'REPLACE'); m = q.modifiers.new('m', 'LAPLACIANDEFORM'); m.vertex_group = 'A'; s = time.perf_counter(); O.object.laplaciandeform_bind(modifier='m'); 
    for v in q.data.vertices:
        if v.co.x > .95: v.co.z += .5
    C.view_layer.update(); len(q.evaluated_get(C.evaluated_depsgraph_get()).data.vertices); print(f'@ laplacian deform 10k     {(time.perf_counter() - s) * 1000:9.1f} ms')
if not only or 'MULTIRES' in only:
    O.mesh.primitive_uv_sphere_add(segments=32, ring_count=16); q = C.object; m = q.modifiers.new('m', 'MULTIRES'); s = time.perf_counter()
    for i in range(5): O.object.multires_subdivide(modifier='m')
    C.view_layer.update(); c = len(q.evaluated_get(C.evaluated_depsgraph_get()).data.vertices); print(f'@ multires 5 levels        {(time.perf_counter() - s) * 1000:9.1f} ms  {c} vertices')
if 'PLANAR' in only: only.append('DECIMATE'); go('decimate planar', 'DECIMATE', decimate_type='DISSOLVE')  # minutes in Blender
