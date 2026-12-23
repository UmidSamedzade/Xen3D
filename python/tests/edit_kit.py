"""What the cases of editing operators share: small uneven meshes, a selection, a call, and the mesh afterwards as a fact."""
import bpy, bmesh, math, random
from mathutils import Vector, Matrix, Euler
O, D, C = bpy.ops, bpy.data, bpy.context
BEFORE = {}


def shape(kind, seed=1, jitter=.12):
    """Vertices, loose edges, faces."""
    r = random.Random(seed); v, e, f = [], [], []
    if kind in ('grid', 'mix', 'flat', 'tri'):
        w, h = 6, 5; v = [[x - 2.5, y - 2.0, 0] for y in range(h) for x in range(w)]; q = [[y * w + x, y * w + x + 1, y * w + w + x + 1, y * w + w + x] for y in range(h - 1) for x in range(w - 1)]
        if kind == 'mix':
            i = 0
            while i < len(q):
                k = r.random()
                if k < .2: f += [[q[i][0], q[i][1], q[i][2]], [q[i][0], q[i][2], q[i][3]]]
                elif k < .35 and i % (w - 1) < w - 2: a, b = q[i], q[i + 1]; f.append([a[0], a[1], b[1], b[2], a[2], a[3]]); i += 1
                elif k > .9: pass
                else: f.append(q[i])
                i += 1
            v += [[4, 0, 0], [5, 0, .5], [4.5, 1, 0]]; e = [[30, 31]]
        elif kind == 'tri': f = [t for i, a in enumerate(q) for t in (([a[0], a[1], a[2]], [a[0], a[2], a[3]]) if i % 2 else ([a[0], a[1], a[3]], [a[1], a[2], a[3]]))]
        else: f = q
    elif kind in ('tube', 'torus'):
        n, m = 8, 5
        if kind == 'tube': v = [[math.cos(math.tau * i / n), math.sin(math.tau * i / n), j - 2] for j in range(m) for i in range(n)]; f = [[j * n + i, j * n + (i + 1) % n, j * n + n + (i + 1) % n, j * n + n + i] for j in range(m - 1) for i in range(n)]
        else: v = [[(2 + .7 * math.cos(math.tau * j / m)) * math.cos(math.tau * i / n), (2 + .7 * math.cos(math.tau * j / m)) * math.sin(math.tau * i / n), .7 * math.sin(math.tau * j / m)] for j in range(m) for i in range(n)]; f = [[j * n + i, j * n + (i + 1) % n, (j + 1) % m * n + (i + 1) % n, (j + 1) % m * n + i] for j in range(m) for i in range(n)]
    elif kind in ('cube', 'box'):
        k = 1 if kind == 'box' else 3; at = {}
        def p(*c):
            if c not in at: at[c] = len(v); v.append([2 * x / k - 1 for x in c])
            return at[c]
        for a in range(3):
            for s in (0, k):
                for i in range(k):
                    for j in range(k):
                        c = []
                        for x, y in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)): t = [0, 0, 0]; t[a] = s; t[(a + 1) % 3] = x; t[(a + 2) % 3] = y; c.append(p(*t))
                        f.append(c if s else c[::-1])
    if kind != 'flat': v = [[x + r.uniform(-jitter, jitter) for x in p] for p in v]
    return v, e, f


def make(kind, seed=1, mode='VERT', pick=(), jitter=.12, name='m'):
    """An object with that mesh, active and in edit mode, with the picked elements (of the mode's kind) selected as clicking would."""
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    for o in list(D.objects): D.objects.remove(o)
    for m in list(D.meshes): D.meshes.remove(m)
    me = D.meshes.new(name); me.from_pydata(*(shape(kind, seed, jitter) if isinstance(kind, str) else kind)); me.update(); BEFORE.clear(); BEFORE['d'] = dump(me, False); o = D.objects.new(name, me); C.collection.objects.link(o); C.view_layer.objects.active = o; o.select_set(True)
    choose(me, mode, pick); C.tool_settings.mesh_select_mode = [mode == k for k in ('VERT', 'EDGE', 'FACE')]; O.object.mode_set(mode='EDIT'); return o


def choose(me, mode, pick):
    n = {'VERT': len(me.vertices), 'EDGE': len(me.edges), 'FACE': len(me.polygons)}[mode]; on = [False] * n
    if isinstance(pick, float): r = random.Random(7); pick = [i for i in range(n) if r.random() < pick]
    elif pick == 'ALL': pick = range(n)
    for i in pick: on[i] = True
    E = [tuple(e.vertices) for e in me.edges]; F = [tuple(p.vertices) for p in me.polygons]; L = [l.edge_index for l in me.loops]; FE = [L[p.loop_start:p.loop_start + p.loop_total] for p in me.polygons]
    if mode == 'VERT': v = on; e = [v[a] and v[b] for a, b in E]; f = [all(v[i] for i in p) for p in F]
    elif mode == 'EDGE': e = on; v = [False] * len(me.vertices); [v.__setitem__(i, True) for k, p in enumerate(E) if e[k] for i in p]; f = [all(e[i] for i in p) for p in FE]
    else: f = on; v = [False] * len(me.vertices); e = [False] * len(E); [v.__setitem__(i, True) for k, p in enumerate(F) if f[k] for i in p]; [e.__setitem__(i, True) for k, p in enumerate(FE) if f[k] for i in p]
    me.vertices.foreach_set('select', v); me.edges.foreach_set('select', e); me.polygons.foreach_set('select', f)


def dump(me, sel=True):
    d = {'v': [[round(x, 6) for x in v.co] for v in me.vertices], 'e': [list(e.vertices) for e in me.edges], 'f': [list(p.vertices) for p in me.polygons]}
    if d == BEFORE.get('d'): d = {'same': True}  # only the selection is news
    if sel: d['s'] = [[v.index for v in me.vertices if v.select], [e.index for e in me.edges if e.select], [p.index for p in me.polygons if p.select]]
    return d


def say(name, call, sel=True, more=None):
    """Runs the call on the mesh in edit mode and tells the mesh that comes out, under `name#`."""
    try: r = sorted(call() or ())
    except Exception as e: r = 'raises ' + type(e).__name__ + (': ' + str(e)[:300] if 'not supported by Xen3D' in str(e) else '')
    if C.mode != 'OBJECT': O.object.mode_set(mode='OBJECT')
    d = dump(C.object.data, sel); d['r'] = r; more and d.update(x=more(C.object.data)); fact(name + '#', d)
def edit(name, kind, mode, pick, call, seed=1, sel=True, more=None): make(kind, seed, mode, pick); say(name, call, sel, more)


def bm_op(name, kind, call, seed=1, back=None):
    """A bmesh.ops call: `call(bm)` gets a mesh with tables; what it returns as elements is told by their places."""
    b = bmesh.new(); me = D.meshes.new('b'); me.from_pydata(*(shape(kind, seed) if isinstance(kind, str) else kind)); b.from_mesh(me); b.verts.ensure_lookup_table(); b.edges.ensure_lookup_table(); b.faces.ensure_lookup_table()
    try: r = call(b)
    except Exception as e: r = 'raises ' + type(e).__name__ + (': ' + str(e)[:300] if 'not supported by Xen3D' in str(e) else '')
    if isinstance(r, dict):
        for s in (b.verts, b.edges, b.faces): [x.select_set(False) for x in s]
        n = {}
        for k, l in r.items():
            for x in (l if isinstance(l, (list, tuple)) else []):
                t = type(x).__name__; n[k + '.' + t] = n.get(k + '.' + t, 0) + 1
        b.verts.index_update(); b.edges.index_update(); b.faces.index_update(); s = [set(), set(), set()]
        for l in r.values():
            for x in (l if isinstance(l, (list, tuple)) else []):
                if isinstance(x, (bmesh.types.BMVert, bmesh.types.BMEdge, bmesh.types.BMFace)) and x.is_valid: s[('BMVert', 'BMEdge', 'BMFace').index(type(x).__name__)].add(x.index)
        r = n; got = [sorted(x) for x in s]
    else: got = [[], [], []]
    b.to_mesh(me); BEFORE.clear(); d = dump(me, False); d['r'] = r; d['s'] = got; fact(name + '#', d); b.free(); D.meshes.remove(me)
