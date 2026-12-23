import bpy, random
from mathutils import Vector
D = bpy.data; random.seed(3); P = [Vector([random.uniform(-1.5, 1.5) for _ in range(3)]) for _ in range(40)]
def T(kind, **k):
    t = D.textures.new('t', kind)
    for a, b in k.items(): setattr(t, a, b)
    return t
def go(name, t): fact(name, [list(t.evaluate(p)) for p in P])
for p in ('LINEAR', 'QUADRATIC', 'EASING', 'DIAGONAL', 'SPHERICAL', 'QUADRATIC_SPHERE', 'RADIAL'):
    for f in ('HORIZONTAL', 'VERTICAL'): go(f'blend {p} {f}', T('BLEND', progression=p, use_flip_axis=f))
for d in (0, 2, 7): go(f'magic {d}', T('MAGIC', noise_depth=d, turbulence=4))
for w in ('BANDS', 'RINGS'):
    for b in ('SIN', 'SAW', 'TRI'): go(f'wood {w} {b}', T('WOOD', wood_type=w, noise_basis_2=b))
for w in ('SOFT', 'SHARP', 'SHARPER'): go(f'marble {w}', T('MARBLE', marble_type=w, turbulence=0))
for k in (dict(intensity=1.4), dict(contrast=2.), dict(contrast=2., use_clamp=True)): go(f'blend {k}', T('BLEND', progression='LINEAR', **k))
go('magic factors', T('MAGIC', factor_red=.5, factor_blue=1.5, saturation=.5)); t = T('BLEND', progression='LINEAR'); t.use_color_ramp = True; t.color_ramp.elements[0].color = (1, 0, 0, .5); go('ramp', t); t.contrast = 2; go('ramp contrast', t)
i = D.images.new('i', 8, 4, alpha=True); i.pixels = [random.random() for _ in range(128)]
for k in (dict(), dict(use_interpolation=False), dict(extension='EXTEND'), dict(extension='CLIP'), dict(extension='CHECKER'), dict(repeat_x=3, repeat_y=2), dict(repeat_x=3, use_mirror_x=True), dict(use_flip_axis=True), dict(use_alpha=False), dict(crop_min_x=.2, crop_max_x=.7), dict(use_calculate_alpha=True), dict(invert_alpha=True)): t = T('IMAGE', **k); t.image = i; go(f'image {k}' + ' ~' * ('invert_alpha' in k), t)
# Vertex parents and vertex_parent_set
C, O = bpy.context, bpy.ops; O.mesh.primitive_grid_add(x_subdivisions=4, y_subdivisions=5, location=(1, 0, 0), rotation=(.2, .1, 0)); s = C.object
for kind, v in (('VERTEX', (5, 0, 0)), ('VERTEX_3', (5, 12, 20))):
    e = D.objects.new('e', None); C.collection.objects.link(e); e.location = (.2, .1, 0); e.parent = s; e.parent_type = kind; e.parent_vertices = v; e.matrix_parent_inverse = ((1, 0, 0, 2), (0, 0, -1, 1), (0, 1, 0, 0), (0, 0, 0, 1)); C.view_layer.update(); fact('parent ' + kind, [e.matrix_world, list(e.parent_vertices)])
for sel in ((5,), (5, 12, 20), (5, 12)):
    O.object.select_all(action='DESELECT'); O.mesh.primitive_grid_add(x_subdivisions=4, y_subdivisions=5, location=(1, 0, 0)); s = C.object; e = D.objects.new('e', None); C.collection.objects.link(e); e.location = (.2, .1, 0); C.view_layer.update(); O.object.mode_set(mode='EDIT'); O.mesh.select_mode(type='VERT'); O.mesh.select_all(action='DESELECT'); O.object.mode_set(mode='OBJECT')
    for i in sel: s.data.vertices[i].select = True
    e.select_set(True); C.view_layer.objects.active = s; O.object.mode_set(mode='EDIT'); attempt(f'vertex_parent_set {len(sel)}', lambda: list(O.object.vertex_parent_set())); O.object.mode_set(mode='OBJECT'); C.view_layer.update(); fact(f'vertex parent {len(sel)}', [e.parent_type, list(e.parent_vertices), e.matrix_world, e.matrix_parent_inverse])
