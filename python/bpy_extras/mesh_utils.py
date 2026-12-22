"""`bpy_extras.mesh_utils`."""
def mesh_linked_triangles(mesh): raise NotImplementedError('not supported by Xen3D: mesh_linked_triangles')
def edge_face_count_dict(mesh):
    d = {}
    for p in mesh.polygons:
        for k in p.edge_keys: d[k] = d.get(k, 0) + 1
    return d
def edge_face_count(mesh): d = edge_face_count_dict(mesh); return [d.get(e.key, 0) for e in mesh.edges]
def triangle_random_points(num_points, loop_triangles):
    import random
    from mathutils import Vector
    out = []
    for t in loop_triangles:
        a, b, c = (t.id_data.vertices[i].co for i in t.vertices)
        for _ in range(num_points):
            u, v = random.random(), random.random()
            if u + v > 1: u, v = 1 - u, 1 - v
            out.append(a + u * (b - a) + v * (c - a))
    return out
def mesh_linked_uv_islands(mesh): import _xen3d as X; return X.uv_islands(mesh)
