import bpy
from mathutils import Matrix, Euler
c = bpy.context.scene.cursor; c.location = (1, 2, 3); c.rotation_euler = (.1, .2, .3); fact('euler', c.matrix); c.matrix = Matrix.Translation((3, 1, 2)) @ Euler((.5, .3, .2)).to_matrix().to_4x4(); fact('set', [c.location, c.rotation_euler, c.matrix])
c.rotation_mode = 'QUATERNION'; c.rotation_quaternion = (.8, .6, 0, 0); fact('quaternion', c.matrix); c.rotation_mode = 'AXIS_ANGLE'; c.rotation_axis_angle = (.7, 0, 1, 0); fact('axis', c.matrix)
D = bpy.data; o = D.objects.new('g', D.meshes.new('g')); bpy.context.collection.objects.link(o)
fact('modifier types', [type(o.modifiers.new('m', k)).__name__ for k in ('LAPLACIANDEFORM', 'LAPLACIANSMOOTH', 'UV_PROJECT', 'UV_WARP', 'LATTICE', 'MULTIRES', 'OCEAN', 'MESH_CACHE', 'VERTEX_WEIGHT_MIX', 'MESH_TO_VOLUME')])
for kind, data in (('MESH', D.meshes.new('m')), ('CURVE', D.curves.new('c', 'CURVE')), ('SURFACE', D.curves.new('s', 'SURFACE')), ('FONT', D.curves.new('t', 'FONT')), ('LATTICE', D.lattices.new('l')), ('VOLUME', D.volumes.new('v')), ('META', D.metaballs.new('b')), ('EMPTY', None)):
    o = D.objects.new(kind, data); bpy.context.collection.objects.link(o); fact('modifiers of ' + kind, [k for k in ('SUBSURF', 'LATTICE', 'HOOK', 'MESH_TO_VOLUME', 'VOLUME_DISPLACE', 'VOLUME_TO_MESH', 'SKIN', 'MULTIRES', 'BUILD', 'OCEAN', 'WAVE', 'SMOOTH', 'DISPLACE', 'WARP') if o.modifiers.new('x', k)])
c = D.curves.new('r', 'CURVE'); s = c.splines.new('NURBS'); c.resolution_u = 7; fact('resolution of splines', s.resolution_u)
s = c.splines.new('NURBS'); t = c.splines.new('BEZIER'); c.resolution_v = 9; u = c.splines.new('POLY'); fact('resolution of a new spline', [[x.resolution_u, x.resolution_v] for x in (s, t, u)])
c = D.curves.new('r', 'SURFACE'); c.resolution_u = 5; s = c.splines.new('NURBS'); fact('resolution of a new surface', [s.resolution_u, s.resolution_v])
o = D.objects.new('m', None); bpy.context.collection.objects.link(o); R = ((1., 0., 0., 2.), (0., 0., -1., 1.), (0., 1., 0., 0.), (0., 0., 0., 1.))
for a in ('matrix_parent_inverse', 'matrix_world', 'matrix_basis', 'matrix_local'): setattr(o, a, R); bpy.context.view_layer.update(); fact('rows set as ' + a, getattr(o, a))
