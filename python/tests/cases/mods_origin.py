import bpy
from mathutils import Matrix, Euler, Vector
D, C, O = bpy.data, bpy.context, bpy.ops
KINDS = {}
def lat(): O.object.add(type='LATTICE'); l = C.object.data; l.points_u = 3; l.points[2].co_deform.x += .7; return lambda d: [p.co_deform for p in d.points]
def meta(): O.object.metaball_add(type='ELLIPSOID'); e = C.object.data.elements[0]; e.co = (.5, .2, 0); n = C.object.data.elements.new(type='CAPSULE'); n.co = (2, 0, 1); n.rotation = Euler((.4, .2, 0)).to_quaternion(); return lambda d: [[e.co, e.radius, e.size_x, e.size_y, e.size_z, [abs(x) for x in e.rotation]] for e in d.elements]
def surf(): O.surface.primitive_nurbs_surface_surface_add(); return lambda d: [p.co for p in d.splines[0].points]
def cur():
    c = D.curves.new('c', 'CURVE'); c.dimensions = '3D'; o = D.objects.new('c', c); C.collection.objects.link(o); o.select_set(True); C.view_layer.objects.active = o; s = c.splines.new('BEZIER'); s.bezier_points.add(1)
    for p, x in zip(s.bezier_points, ((-1, 0, 0), (1, .5, 0))): p.co = x; p.handle_left_type = p.handle_right_type = 'FREE'; p.handle_left = (x[0] - .5, .3, .1); p.handle_right = (x[0] + .4, -.2, 0)
    return lambda d: [[p.co, p.handle_left, p.handle_right] for p in d.splines[0].bezier_points]
def cloud(): O.object.pointcloud_random_add(count=3) if hasattr(O.object, 'pointcloud_random_add') else None; [setattr(p, 'co', (i, i * i, 1)) for i, p in enumerate(C.object.data.points)]; return lambda d: [p.co for p in d.points]
def go(name, make, what, f):
    O.object.select_all(action='DESELECT'); show = make(); o = C.object; o.location, o.rotation_euler, o.scale = (1, 2, 3), (.3, .5, .7), (2, 2, 2); C.view_layer.update()
    try: r = list(f())
    except RuntimeError: r = 'raises'
    C.view_layer.update(); fact(f'{name} {what}', [r, o.matrix_world, show(o.data)])
C.scene.cursor.location = (.5, 1, 1.5)
for name, make in (('lattice', lat), ('meta', meta), ('surface', surf), ('curve', cur)):
    go(name, make, 'apply all', lambda: O.object.transform_apply()); go(name, make, 'apply scale', lambda: O.object.transform_apply(location=False, rotation=False)); go(name, make, 'apply rotation', lambda: O.object.transform_apply(location=False, scale=False))
    for t in ('GEOMETRY_ORIGIN', 'ORIGIN_GEOMETRY', 'ORIGIN_CURSOR'):
        for c in ('MEDIAN', 'BOUNDS'): go(name, make, f'{t} {c}', lambda: O.object.origin_set(type=t, center=c))
meta(); C.object.data.transform(Matrix.Diagonal((3, 2, 1, 1))); fact('meta transform', [[e.co, e.radius, e.size_x, e.size_y, e.size_z] for e in C.object.data.elements])
