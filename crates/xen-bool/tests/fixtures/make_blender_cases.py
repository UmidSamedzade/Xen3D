"""Makes blender_cases.json: operands as closed rings of points, and what Blender's EXACT solver gets from them.
blender -b --factory-startup --python make_blender_cases.py"""
import bpy, bmesh, json, math, os
from math import cos, sin, pi
from mathutils import Matrix, Vector

def ring(p, h, ax='z'): return [{'z': (u, v, h), 'x': (h, u, v), 'y': (v, h, u)}[ax] for u, v in p]
def prism(p, a, b, ax='z'): return [ring(p, a, ax), ring(p, b, ax)]
def box(x0, x1, y0, y1, z0, z1): return prism([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], z0, z1)
def circle(r, n, cu=0, cv=0, t=0): return [(cu + r * cos(2 * pi * i / n + t), cv + r * sin(2 * pi * i / n + t)) for i in range(n)]
def turned(prof, n, cu=0, cv=0, ax='z', t=0): return [ring(circle(r, n, cu, cv, t), h, ax) for r, h in prof]
def ball(r, n, at=(0, 0, 0)): return [[(at[0] + x, at[1] + y, at[2] + z) for x, y, z in ring(circle(max(r * sin(pi * k / n), r * .01), 2 * n), -r * cos(pi * k / n))] for k in range(n + 1)]
def pill(cu, cv, half, r, n=10): return [(cu + s * half + r * cos(a0 + pi * i / n), cv + r * sin(a0 + pi * i / n)) for s, a0 in ((1, -pi / 2), (-1, pi / 2)) for i in range(n + 1)]
def lobes(r, n=48, k=6): return [(r * (.8 + .2 * cos(k * 2 * pi * i / n)) * cos(2 * pi * i / n), r * (.8 + .2 * cos(k * 2 * pi * i / n)) * sin(2 * pi * i / n)) for i in range(n)]
def rounded(w, h, r, n=5): return [(sx * (w - r) + r * cos(a + pi / 2 * i / n), sy * (h - r) + r * sin(a + pi / 2 * i / n)) for sx, sy, a in ((1, 1, 0), (-1, 1, pi / 2), (-1, -1, pi), (1, -1, 3 * pi / 2)) for i in range(n + 1)]
def move(s, m): return [[tuple(m @ Vector(p)) for p in r] for r in s]
def turn(s, deg, ax, at=(0, 0, 0)): return move(s, Matrix.Translation(at) @ Matrix.Rotation(math.radians(deg), 4, ax))

# A long body of changing section: flat sides, crowned top, sloped back, narrowing front (millimetres).
def body(k=9):
    rows = []
    for i in range(k + 1):
        y = -80 + 170 * i / k; s = max(0, (y - 60) / 30) ** 2 * 2.5; p = [(-14 + s, 45), (14 - s, 45), (14 - s, 59)] + [((12 - s) * cos(a), 63 + 4 * sin(a)) for a in [pi * j / 12 for j in range(13)]] + [(-14 + s, 59)]
        rows.append([(x, y + (.25 * (z - 45) if i == 0 else 0), z) for x, z in p])
    return rows
B = body(); bore = turned([(9, -7), (9, 34), (8, 36), (8, 95)], 48, 56, 0, 'y')
def groove(y, s): return [[(s * x, y + dy + .25 * (z - 45), z) for x, dy in ((17, -1), (13, -1), (13, .3), (15, 1.2), (17, 3))][::-int(s)] for z in (43, 64)]
plate = box(-5, 5, -3, 3, 0, 1); C = box(-1, 1, -1, 1, -1, 1)

D, U, I = 'DIFFERENCE', 'UNION', 'INTERSECT'; cases = []
def case(n, a, b, op=D): cases.append({'name': n, 'op': op, 'solids': [a] + b})
for op in (D, U, I):
    case('cubes, corner in', C, [box(0, 2, -.7, 1.3, -.8, 1.2)], op); case('cubes, flush sides', C, [box(0, 2, -1, 1, -1, 1)], op); case('balls', ball(1, 12), [ball(.8, 10, (.7, .31, .23))], op)
    case('ball and turned rod', ball(1, 16), [turn(turned([(.4, -2), (.4, 2)], 24), 33, 'X', (.05, .1, 0))], op); case('two turned boxes', C, [turn(C, 37, Vector((1, 2, 3)), (.4, .3, .2))], op); case('body and bore', B, [bore], op)
    case('crossed bars', box(-3, 3, -.5, .5, -.5, .5), [box(-.5, .5, -3, 3, -.5, .5)], op); case('rods crossing', turned([(1, -3), (1, 3)], 32), [turned([(1, -3), (1, 3)], 32, 0, 0, 'x')], op)
case('hole', plate, [turned([(.5, -1), (.5, 2)], 48)]); case('blind hole', plate, [turned([(.5, .4), (.5, 2)], 48)]); case('hole flush with both faces', plate, [turned([(.5, 0), (.5, 1)], 48)])
case('countersink', plate, [turned([(.3, -1), (.3, .6), (.7, 1), (.7, 2)], 40)]); case('grid of holes', plate, [turned([(.3, -1), (.3, 2)], 20, x, y) for x in range(-4, 5) for y in (-2, -1, 0, 1, 2)]); case('slots', plate, [prism(pill(0, y, 3, .25), .5, 2) for y in (-2, -1, 0, 1, 2)])
case('star socket', turned([(3, 0), (3.2, .2), (3.2, 1.8), (2.9, 2)], 60), [prism(lobes(1.8), 1, 3)]); case('overlapping cutters', plate, [box(-4 + i * .5, -3.3 + i * .5, -1, 1, .5, 2) for i in range(14)])
case('body, tunnel under the bore', B, [bore, box(-9, 9, -7, 84, 40, 56)]); case('body, grooves', B, [groove(-74 + 3.45 * i, s) for i in range(9) for s in (1, -1)]); case('body, side window', B, [prism([(y, z) for y, z in ((-7, 56), (-5, 53), (25, 53), (25, 80), (-7, 80))], -10, 30, 'x')])
case('body, everything', B, [bore, box(-9, 9, -7, 84, 40, 56), box(-8, 8, -62, -6.7, 40, 53)] + [groove(-74 + 3.45 * i, s) for i in range(9) for s in (1, -1)])
case('rounded block, screw holes', prism(rounded(14, 23, 1.2), 62, 66), [turned([(2.8, 62.5), (3, 65), (3.3, 65.5), (3.3, 70)], 40, s * 8, y) for s in (1, -1) for y in (-12, 12)]); case('ring joined to a block', turned([(8, 0), (8, 4.5)], 72), [box(-8, 8, 0, 7, 0, 4.5)], U)
case('pin through a lug', prism(rounded(4, 2, 1.9), 0, 3), [turned([(1, -1), (1, 4)], 36, 2, 0)]); case('pin fused to a lug', prism(rounded(4, 2, 1.9), 0, 3), [turned([(1, -1), (1, 4)], 36, 2, 0)], U)
case('thread-like stack', turned([(2, 0), (2, 8)], 48), [turned([(2.5, z), (1.7, z + .3), (2.5, z + .6)], 48) for z in (1, 2, 3, 4, 5, 6)]); case('millimetres in metres', [[(x / 1000, y / 1000, z / 1000) for x, y, z in r] for r in B], [[[(x / 1000, y / 1000, z / 1000) for x, y, z in r] for r in bore]])
case('L minus tilted bar', prism([(0, 0), (4, 0), (4, 1), (1, 1), (1, 4), (0, 4)], 0, 1), [turn(box(-3, 3, -.2, .2, -.2, .2), 45, 'Z', (1.5, 1.5, .5))]); case('coarse balls, one centre', ball(1, 4), [ball(.95, 5)], U)

bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
def make(s):
    n = len(s[0]); f = [list(range(n))[::-1]] + [[k * n + i, k * n + (i + 1) % n, k * n + n + (i + 1) % n, k * n + n + i] for k in range(len(s) - 1) for i in range(n)] + [[(len(s) - 1) * n + i for i in range(n)]]
    me = bpy.data.meshes.new('m'); me.from_pydata([p for r in s for p in r], [], f); me.update(); return bpy.data.objects.new('o', me)
for c in cases:
    # Ten digits are more than a float holds, so both sides read the same operands.
    c['solids'] = [[[[float('%.7g' % x) for x in p] for p in r] for r in s] for s in c['solids']]
    a, *b = [make(s) for s in c['solids']]; sc.collection.objects.link(a); col = bpy.data.collections.new('c'); sc.collection.children.link(col); [col.objects.link(o) for o in b]
    m = a.modifiers.new('b', 'BOOLEAN'); m.solver = 'EXACT'; m.operation = c['op']; m.operand_type = 'COLLECTION'; m.collection = col
    # Overlapping cutters need their own crossings cut.
    if len(b) == 1: m.operand_type = 'OBJECT'; m.object = b[0]
    me = a.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); bm = bmesh.new(); bm.from_mesh(me)
    c['blender'] = {'volume': bm.calc_volume(signed=True), 'area': sum(f.calc_area() for f in bm.faces), 'lo': [min(v.co[i] for v in bm.verts) for i in range(3)], 'hi': [max(v.co[i] for v in bm.verts) for i in range(3)], 'verts': len(bm.verts), 'edges': len(bm.edges), 'faces': len(bm.faces), 'open': sum(len(e.link_faces) != 2 for e in bm.edges)}
    bm.free(); [bpy.data.objects.remove(o) for o in [a] + b]
json.dump(cases, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'blender_cases.json'), 'w'), separators=(',', ':')); print('cases', len(cases))
