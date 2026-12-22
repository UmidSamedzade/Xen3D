'''How Blender splits polygons for drawing (loop_triangles). blender -b --factory-startup --python make_ngons.py -- ngons.json'''
import bpy, sys, json, random, math
from mathutils import Matrix, Euler
R = random.Random(8); T = math.tau; out = []
def go(name, pts, turn=False):
    p = [(x, y, 0.0) for x, y in pts]
    if turn: M = Euler([R.uniform(-3, 3) for _ in range(3)]).to_matrix(); p = [tuple(M @ __import__('mathutils').Vector(q)) for q in p]
    m = bpy.data.meshes.new('m'); m.from_pydata(p, [], [list(range(len(p)))]); m.calc_loop_triangles()
    out.append(dict(name=name, v=[[float('%.9g' % x) for x in v.co] for v in m.vertices], t=[list(t.vertices) for t in m.loop_triangles]))
def shapes(n, turn):
    s = lambda k, *a: go(f'{k} {n} {turn}', *a, turn)
    s('round', [(math.cos(T * i / n), math.sin(T * i / n)) for i in range(n)]); s('oval', [(3 * math.cos(T * i / n), math.sin(T * i / n)) for i in range(n)])
    s('star', [((1 + i % 2) * math.cos(T * i / n), (1 + i % 2) * math.sin(T * i / n)) for i in range(n)]); s('rough', [((r := R.uniform(.3, 1)) * math.cos(T * i / n), r * math.sin(T * i / n)) for i in range(n)])
    s('back', [((r := R.uniform(.3, 1)) * math.cos(-T * i / n), r * math.sin(-T * i / n)) for i in range(n)])
    s('comb', [(i, (i % 2) * 3 + 1) for i in range(n - 2)] + [(n - 3, 0), (0, 0)]); s('comb up', [(0, 0), (n - 3, 0)] + [(n - 3 - i, 3 - (i % 2) * 2) for i in range(n - 2)])
    k = n // 4 + 1; q = [(i, 0) for i in range(k)] + [(k, i) for i in range(k)] + [(k - i, k) for i in range(k)] + [(0, k - i) for i in range(k)]; s('straight', q)                 # corners in line
    a = [(math.cos(i * .35) * (1 + i * .1), math.sin(i * .35) * (1 + i * .1)) for i in range(n)]; b = [(x * 1.02, y * 1.02) for x, y in a]; s('spiral', b + a[::-1])
    s('crossed', [(R.uniform(-1, 1), R.uniform(-1, 1)) for _ in range(n)])
for n in (5, 6, 7, 8, 9, 10, 12, 16, 23, 32, 33, 40, 64, 65, 150):
    for t in (False, True): shapes(n, t)
for i in range(120): go(f'lattice {i} False', [(R.randrange(5), R.randrange(5)) for _ in range(R.randrange(5, 12))])
for i in range(60):
    n = R.randrange(6, 20); a = sorted(R.uniform(0, T) for _ in range(n)); go(f'lattice round {i} False', [(round(3 * math.cos(x) * (r := R.uniform(.4, 1.2))), round(3 * math.sin(x) * r)) for x in a])
go('L', [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)]); go('hole', [(0, 0), (4, 0), (4, 4), (0, 4), (0, 0), (1, 1), (1, 3), (3, 3), (3, 1), (1, 1)]); go('flat', [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0)]); go('double', [(0, 0), (1, 0), (1, 0), (1, 1), (0, 1)]); go('point', [(1, 1)] * 6)
json.dump(out, open(sys.argv[sys.argv.index('--') + 1], 'w'), separators=(',', ':')); print('cases', len(out))
