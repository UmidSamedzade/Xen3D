"""`mathutils.noise`. The functions, arguments and ranges are Blender's, the numbers are not: they come from Xen3D's own
generator (gradient noise after Cycles, Apache-2.0), because Blender's lookup tables are under the GPL. A note says so once."""
import math, sys
from _xen3d_lazy import random as _r
import _xen3d as _X
from . import Vector, Matrix

_rng = _r.Random(0); _told = False
_BASES = ('BLENDER', 'PERLIN_ORIGINAL', 'PERLIN_NEW', 'VORONOI_F1', 'VORONOI_F2', 'VORONOI_F3', 'VORONOI_F4', 'VORONOI_F2F1', 'VORONOI_CRACKLE', 'CELLNOISE')


def _say():
    global _told
    if not _told: _told = True; print("xen3d: mathutils.noise gives the same kind of noise as Blender but other numbers", file=sys.stderr)
def _h(i, j, k, s):
    x = (i * 0x8da6b343 ^ j * 0xd8163841 ^ k * 0xcb1ab31f ^ s * 0x9e3779b9) & 0xffffffff; x ^= x >> 16; x = x * 0x21f0aaad & 0xffffffff; x ^= x >> 15; x = x * 0xd35a2d97 & 0xffffffff; return (x ^ x >> 15) / 0x100000000
def _noise(p, b='PERLIN_ORIGINAL'):
    _say()
    if b not in _BASES: raise ValueError(f'"{b}" is not a noise basis; expected one of {_BASES}')
    if b == 'BLENDER': return _X.noise3([x * 1.0 + 0.5 for x in p]) * 0.5 + 0.5
    if b[:6] == 'PERLIN': return _X.noise3(list(p))
    if b == 'CELLNOISE': return cell(p) * 2 - 1
    d = voronoi(p)[0]; return {'VORONOI_F1': d[0], 'VORONOI_F2': d[1], 'VORONOI_F3': d[2], 'VORONOI_F4': d[3], 'VORONOI_F2F1': d[1] - d[0], 'VORONOI_CRACKLE': min(1.0, 10 * (d[1] - d[0]))}[b] * 2 - 1
def noise(position, noise_basis='PERLIN_ORIGINAL', **_k): return _noise([*position][:3], noise_basis)
def noise_vector(position, noise_basis='PERLIN_ORIGINAL'): x, y, z = [*position][:3]; return Vector((_noise((x + 9.321, y - 1.531, z - 7.951), noise_basis), _noise((x, y, z), noise_basis), _noise((x + 6.327, y + 0.1671, z - 2.672), noise_basis)))
def cell(position): _say(); return _h(*(math.floor(x) for x in [*position][:3]), 0)
def cell_vector(position): _say(); c = [math.floor(x) for x in [*position][:3]]; return Vector([_h(*c, s) for s in range(3)])
def voronoi(position, distance_metric='DISTANCE', exponent=2.5):
    """The four nearest feature points: their distances and places."""
    _say(); p = [*position][:3]; c = [math.floor(x) for x in p]; out = []
    f = {'DISTANCE': lambda d: math.sqrt(sum(x * x for x in d)), 'DISTANCE_SQUARED': lambda d: sum(x * x for x in d), 'MANHATTAN': lambda d: sum(map(abs, d)), 'CHEBYCHEV': lambda d: max(map(abs, d)), 'MINKOVSKY': lambda d: sum(abs(x) ** exponent for x in d) ** (1 / exponent), 'MINKOVSKY_HALF': lambda d: sum(abs(x) ** 0.5 for x in d) ** 2, 'MINKOVSKY_FOUR': lambda d: sum(x ** 4 for x in d) ** 0.25}[distance_metric]
    for i in range(c[0] - 1, c[0] + 2):
        for j in range(c[1] - 1, c[1] + 2):
            for k in range(c[2] - 1, c[2] + 2): q = (i + _h(i, j, k, 1), j + _h(i, j, k, 2), k + _h(i, j, k, 3)); out.append((f([a - b for a, b in zip(p, q)]), q))
    out.sort(); return [d for d, _ in out[:4]], [Vector(q) for _, q in out[:4]]
def turbulence(position, octaves, hard, noise_basis='PERLIN_ORIGINAL', amplitude_scale=0.5, frequency_scale=2.0):
    p = [*position][:3]; a = 1.0; o = 0.0
    for _ in range(octaves): v = _noise(p, noise_basis); o += a * (abs(v) if hard else v); a *= amplitude_scale; p = [x * frequency_scale for x in p]
    return o
def turbulence_vector(position, octaves, hard, noise_basis='PERLIN_ORIGINAL', amplitude_scale=0.5, frequency_scale=2.0):
    p = [*position][:3]; a = 1.0; o = Vector((0, 0, 0))
    for _ in range(octaves): v = noise_vector(p, noise_basis); o += a * (Vector([abs(x) for x in v]) if hard else v); a *= amplitude_scale; p = [x * frequency_scale for x in p]
    return o
# Musgrave's terrain functions, after "Texturing and Modeling: A Procedural Approach".
def _oct(p, H, lac, octaves, basis):
    p = [*p][:3]; w = 1.0; k = lac ** -H
    for i in range(math.ceil(octaves)): yield min(1.0, octaves - i), w, _noise(p, basis); w *= k; p = [x * lac for x in p]
def fractal(position, H, lacunarity, octaves, noise_basis='PERLIN_ORIGINAL'): return sum(f * w * v for f, w, v in _oct(position, H, lacunarity, octaves, noise_basis))
def multi_fractal(position, H, lacunarity, octaves, noise_basis='PERLIN_ORIGINAL'):
    o = 1.0
    for f, w, v in _oct(position, H, lacunarity, octaves, noise_basis): o *= f * w * v + 1.0
    return o
def hetero_terrain(position, H, lacunarity, octaves, offset, noise_basis='PERLIN_ORIGINAL'):
    o = None
    for f, w, v in _oct(position, H, lacunarity, octaves, noise_basis): o = offset + v if o is None else o + f * (v + offset) * w * o
    return o or 0.0
def hybrid_multi_fractal(position, H, lacunarity, octaves, offset, gain, noise_basis='PERLIN_ORIGINAL'):
    o = 0.0; k = 1.0
    for f, w, v in _oct(position, H, lacunarity, octaves, noise_basis): s = (v + offset) * w; o += f * min(k, 1.0) * s; k = min(k, 1.0) * gain * s
    return o
def ridged_multi_fractal(position, H, lacunarity, octaves, offset, gain, noise_basis='PERLIN_ORIGINAL'):
    o = 0.0; k = 1.0
    for f, w, v in _oct(position, H, lacunarity, octaves, noise_basis): s = (offset - abs(v)) ** 2 * k; o += f * s * w; k = min(max(s * gain, 0.0), 1.0)
    return o
def variable_lacunarity(position, distortion, noise_type1='PERLIN_ORIGINAL', noise_type2='PERLIN_ORIGINAL'): p = [*position][:3]; d = noise_vector([x + 13.5 for x in p], noise_type1) * distortion; return _noise([a + b for a, b in zip(p, d)], noise_type2)
def seed_set(seed): _rng.seed(seed if seed else None)
def random(): return _rng.random()
def random_unit_vector(size=3): v = Vector([_rng.gauss(0, 1) for _ in range(size)]); return v.normalized()
def random_vector(size=3): return Vector([2 * _rng.random() - 1 for _ in range(size)])
