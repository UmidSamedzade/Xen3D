"""Every mathutils method on random and special values."""
import random, math
import numpy as np
from mathutils import Vector, Matrix, Quaternion, Euler, Color
R = random.Random(7); r = lambda k=3.0: R.uniform(-k, k); ORD = ('XYZ', 'XZY', 'YXZ', 'YZX', 'ZXY', 'ZYX')
def v(n=3): return Vector([r() for _ in range(n)])
def rot(n=3): return Matrix.Rotation(r(), n, v())
def canon(q): return [-x for x in q] if next((x for x in q if abs(x) > 1e-4), 1) < 0 else list(q)
v0, m0 = Vector((.1, 2, 3)), Matrix.Rotation(.5, 4, 'X')
for i, s in enumerate(['v0', 'str(v0)', 'm0', 'str(m0)', 'v0*2', '2*v0', 'v0+(1,2,3)', 'v0==(.1,2,3)', 'v0.xy', 'v0.zyx', 'v0[0:2]', 'type(m0[0:2])', 'Vector((1,))', 'Vector(5)', 'Vector((1,2)).z', 'Vector((1,2)).cross((3,4))', 'm0[0].is_wrapped', 'hash(v0)', 'str(Euler((.1,.2,.3),"XZY"))',
        'Euler((.1,.2,.3),"XZY")', 'str(Quaternion())', 'Color((.1,.5,.9))', 'str(Color((.1,.5,.9)))', 'Vector((1e-7,1e20,-0.0))', 'Vector((1e16,123456789,1e-5))', 'v0.to_tuple(1)', 'np.array(m0).shape', 'np.array(m0).dtype', 'np.array([v0,v0]).dtype', 'Vector([1,2,3,4,5])', '2/v0', '-m0', 'v0/0', 'bool(Vector((0,0,0)))',
        'Matrix(((1,0),(0,0))).inverted()', 'Matrix((1,2,3))', 'Matrix.Rotation(.5,3)', 'v0@v0', 'v0*v0', 'm0*m0', 'len(m0)', 'Vector.Fill(3,.1)', 'Vector.Range(1,4)', 'Vector.Linspace(0,1,4)', 'Vector.Repeat((1,2,3),7)', 'm0==m0.copy()', 'm0 != m0', 'v0 in [v0]', 'Quaternion()==Quaternion()', 'Vector((1,0,0)).angle((0,0,0))', 'Vector((1,0,0)).angle((0,0,0),7)', 'float("%.6f" % sum(v0))']):
    try: x = repr(eval(s))
    except Exception as e: x = 'raises ' + type(e).__name__
    fact(f'repr {s}', x)
for i in range(60):
    a, b, m, n = v(), v(), rot(), rot(); o = ORD[i % 6]; o2 = ORD[(i * 5 + 1) % 6]
    fact(f'{i} vec', [a.cross(b), a.dot(b), a.angle(b), a.length, a.length_squared, a.normalized(), a.lerp(b, .3), a.slerp(b, .3), a.project(b), a.reflect(b), a.orthogonal(), a.to_4d(), a + b, a - b, a * 1.7, a / 1.7, a * b, -a, a.resized(5), a @ b, a < b, a >= b])
    fact(f'{i} rotdiff', canon(a.rotation_difference(b)))
    fact(f'{i} vec2', [a.xy.angle_signed(b.xy), a.xy.orthogonal(), a.xy.cross(b.xy), a.xy.angle(b.xy)])
    for t in ('X', 'Y', 'Z', '-X', '-Y', '-Z'):
        for u in 'XYZ':
            if t != u: fact(f'{i} track {t}{u}', canon(a.to_track_quat(t, u)))
    fact(f'{i} mat', [m @ n, m @ a, a @ m, m.to_euler(o), m.determinant(), m.transposed(), m.inverted(), m.to_4x4(), (m * 1.3).to_scale(), m.is_orthogonal, m.lerp(n, .4), m.adjugated()])
    fact(f'{i} quat', canon(m.to_quaternion()))
    q, p = m.to_quaternion(), n.to_quaternion()
    fact(f'{i} quat2', [canon(q @ p), q @ a, canon(q.slerp(p, .3)), q.dot(p) ** 2, q.to_matrix(), q.to_euler(o), canon(q.rotation_difference(p)), q.to_exponential_map(), canon(q.inverted()), canon(q.to_swing_twist('XYZ'[i % 3])[0]), q.to_swing_twist('XYZ'[i % 3])[1]])
    fact(f'{i} axis~', [q.to_axis_angle(), q.angle, q.axis])
    e = Euler([r(6) for _ in range(3)], o); f = Euler([r(6) for _ in range(3)], o)
    fact(f'{i} euler', [e.to_matrix(), canon(e.to_quaternion()), e.to_matrix().to_euler(o2), e.to_matrix().to_euler(o, f)])
    g = e.copy(); g.rotate(m); fact(f'{i} euler rotate', g.to_matrix())
    g = e.copy(); g.rotate_axis('XYZ'[i % 3], .4); fact(f'{i} euler rotate_axis', g.to_matrix())
    g = e.copy(); g.make_compatible(f); fact(f'{i} euler compatible', g)
    s = Vector([R.uniform(.2, 3) for _ in range(3)]); w = Matrix.LocRotScale(a, e, s)
    d = w.decompose(); fact(f'{i} trs', [w, d[0], canon(d[1]), d[2], w.to_translation(), w.to_scale(), w.inverted(), w.normalized(), w.median_scale, w @ a, w.to_3x3() @ a, (w @ m0).to_3x3().to_euler(o)])
    c = a.copy(); c.rotate(q); fact(f'{i} rotate', c)
    neg = Matrix.LocRotScale(a, e, Vector((-1.5, 1, 2))); fact(f'{i} mirrored', [neg.decompose()[2], canon(neg.decompose()[1]), neg.to_euler(), neg.is_negative])
    k = Color([abs(r(1)) for _ in range(3)]); fact(f'{i} colour', [k.hsv, k.from_srgb_to_scene_linear(), k.from_scene_linear_to_xyz_d65(), k * 2]); fact(f'{i} srgb~', k.from_scene_linear_to_srgb())
    k.h = .3; fact(f'{i} set h', k); k.hsv = (.7, .4, .9); fact(f'{i} set hsv', k)
    fact(f'{i} gamut~', [k.from_scene_linear_to_rec2020_linear(), k.from_scene_linear_to_aces(), k.from_scene_linear_to_acescg(), k.from_aces_to_scene_linear(), k.from_acescg_to_scene_linear()])
for h in (math.pi / 2, -math.pi / 2):
    for o in ORD: fact(f'gimbal {h:.1f} {o}', [Euler((h, h, .3), o).to_matrix().to_euler(o).to_matrix(), Euler((h, h, .3), o).to_matrix()])
m = m0.copy(); m[0][3] = 5; m.translation.y = 2; m.col[2][0] = .5; m[1] = (1, 2, 3, 4); m.translation += Vector((1, 1, 1)); fact('write through', m)
m.row[0].xyz = (7, 8, 9); m[2][0:2] = (1, 1); fact('write swizzle', m)
a = Vector((1, 2, 3)); b = a; b += Vector((1, 1, 1)); b *= 2; b -= a * .5; b /= 3; fact('inplace alias', [a, b]); a.xy = (9, 8); a.zx = 4, 5; a.length = 2; fact('swizzle set', a)
a.resize_4d(); a.negate(); a.resize_2d(); fact('resize', a); a.zero(); fact('zero', a)
fact('scale', [Matrix.Scale(2, 4, (1, 0, 1)), Matrix.Scale(.5, 3), Matrix.Shear('XY', 4, (2, 3)), Matrix.Shear('XZ', 3, (2, 3)), Matrix.Shear('YZ', 3, (2, 3)), Matrix.Shear('Y', 2, .5), Matrix.OrthoProjection('XZ', 3), Matrix.OrthoProjection((1, 1, 0), 4), Matrix.Diagonal((1, 2, 3, 4)), Matrix.Identity(2)])
for d in ((0, 0, 1), (0, 0, -1), (0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0)):
    for t in ('X', 'Y', 'Z', '-X', '-Y', '-Z'):
        for u in 'XYZ': attempt(f'track {d} {t}{u}', lambda: [[round(x, 4) + 0. for x in w] for w in Vector(d).to_track_quat(t, u).to_matrix()])
