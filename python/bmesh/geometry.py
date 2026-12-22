"""`bmesh.geometry`."""
def intersect_face_point(face, point):
    """Whether the point lies over the face, seen along its normal."""
    import mathutils.geometry as g
    from mathutils import Vector
    n = face.normal; q = n.rotation_difference(Vector((0, 0, 1))); p = (q @ Vector(point)).to_2d(); c = [(q @ v.co).to_2d() for v in face.verts]; inside = False
    for a, b in zip(c, c[1:] + c[:1]):
        if (a.y > p.y) != (b.y > p.y) and p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x: inside = not inside
    return inside
