"""Shared by all cases; runs inside Blender and inside Xen3D's shim, so it uses only calls an agent would use, and numpy.

    @K.case
    def plate(): ...            one case; the scene is empty when it starts
    K.fact(name, value, tol)    compared with Blender's value (relative; abs=True: absolute; tol=0: equal)
    K.known(name, value, want, tol)   compared with a known answer, in both programs
    K.info(name, value)         shown, never judged
    K.better(name, value, tol, high=True)     may not be worse than Blender's
    K.mesh(name, obj)           volume, area, bounds, open edges ... of the evaluated mesh
    K.render(name)              a linear EXR a renderer
"""
import bpy, json, math, os, sys, time, traceback
import numpy as np
XEN = bool(os.environ.get('XEN_COMPARE'))
OUT = os.environ.get('COMPARE_OUT', '.'); SPP = int(os.environ.get('COMPARE_SPP', '1024'))
RENDERERS = os.environ.get('COMPARE_RENDERERS', 'CPU,GPU').split(',')
_cases = []; _now = {}


def case(f): _cases.append(f); return f
def _plain(v):
    if isinstance(v, (str, bool, int, float)) or v is None: return v
    if hasattr(v, 'tolist'): return v.tolist()
    if isinstance(v, dict): return {str(k): _plain(x) for k, x in v.items()}
    try: return [_plain(x) for x in v]
    except TypeError: return repr(v)
def _put(name, value, **kw): _now[name] = {'v': _plain(value), **kw}
def fact(name, value, tol=1e-3, abs=False): _put(name, value, kind='abs' if abs else 'rel', tol=tol)
def known(name, value, want, tol=1e-3): _put(name, value, kind='known', want=_plain(want), tol=tol)
def info(name, value): _put(name, value, kind='info')
def better(name, value, tol=.02, high=True): _put(name, value, kind='min' if high else 'max', tol=tol)


def link(o): bpy.context.scene.collection.objects.link(o); return o
def obj(name, verts, faces, at=(0, 0, 0)):
    me = bpy.data.meshes.new(name); me.from_pydata([tuple(map(float, v)) for v in verts], [], [tuple(map(int, f)) for f in faces]); me.update()
    o = link(bpy.data.objects.new(name, me)); o.location = at; return o
def box(name, size, at=(0, 0, 0), bake=False):
    x, y, z = (s / 2 for s in size); a = at if bake else (0, 0, 0)
    v = [(a[0] + x * i, a[1] + y * j, a[2] + z * k) for k in (-1, 1) for j in (-1, 1) for i in (-1, 1)]
    return obj(name, v, [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)], (0, 0, 0) if bake else at)
def cyl(name, r, h, seg=32, at=(0, 0, 0), axis='Z'):
    a = np.arange(seg) * 2 * math.pi / seg; c = np.stack([r * np.cos(a), r * np.sin(a)], 1)
    v = [(x, y, z) for z in (-h / 2, h / 2) for x, y in c]
    if axis == 'X': v = [(z, x, y) for x, y, z in v]
    if axis == 'Y': v = [(y, z, x) for x, y, z in v]
    return obj(name, v, [tuple(range(seg - 1, -1, -1)), tuple(range(seg, 2 * seg))] + [(i, (i + 1) % seg, seg + (i + 1) % seg, seg + i) for i in range(seg)], at)
def lathe(name, profile, seg=64, at=(0, 0, 0)):
    """Closed (r, z) outline turned about Z; r = 0 points become one vertex."""
    a = np.arange(seg) * 2 * math.pi / seg; v = []; ring = []
    for r, z in profile:
        if r == 0: ring.append([len(v)] * seg); v.append((0, 0, z))
        else: ring.append(list(range(len(v), len(v) + seg))); v += [(r * math.cos(t), r * math.sin(t), z) for t in a]
    f = []; n = len(profile)
    for i in range(n if profile[0][0] > 0 and profile[-1][0] > 0 else n - 1):
        p, q = ring[i], ring[(i + 1) % n]
        for j in range(seg):
            k = (j + 1) % seg; c = []
            for x in (p[j], p[k], q[k], q[j]):
                if x not in c: c.append(x)
            if len(c) > 2: f.append(c)
    return obj(name, v, f, at)
def uv_sphere(name, r=1., seg=64, rings=32, at=(0, 0, 0), smooth=True):
    p = [(r * math.sin(math.pi * i / rings), -r * math.cos(math.pi * i / rings)) for i in range(rings + 1)]; p[0] = (0, -r); p[-1] = (0, r)
    o = lathe(name, p, seg, at)
    if smooth: o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons))
    return o
def mod(o, kind, name=None, **kw):
    m = o.modifiers.new(name or kind.title(), kind)
    for k, v in kw.items(): setattr(m, k, v)
    return m
def apply_all(o):
    dg = bpy.context.evaluated_depsgraph_get(); me = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); o.modifiers.clear(); o.data = me; return o
def only(*objs):
    for o in bpy.context.scene.objects: o.select_set(o in objs)
    bpy.context.view_layer.objects.active = objs[-1]


def arrays(me):
    nv, ne, nf, nl = len(me.vertices), len(me.edges), len(me.polygons), len(me.loops)
    co = np.empty(nv * 3, np.float32); me.vertices.foreach_get('co', co)
    s = np.empty(nf, np.int32); n = np.empty(nf, np.int32); lv = np.empty(nl, np.int32); le = np.empty(nl, np.int32)
    me.polygons.foreach_get('loop_start', s); me.polygons.foreach_get('loop_total', n); me.loops.foreach_get('vertex_index', lv); me.loops.foreach_get('edge_index', le)
    return co.reshape(-1, 3).astype(float), s, n, lv, le, ne
def measure(me, matrix=None):
    co, s, n, lv, le, ne = arrays(me)
    if matrix is not None: m = np.array(matrix); co = co @ m[:3, :3].T + m[:3, 3]
    r = {'verts': len(co), 'faces': len(s), 'finite': bool(np.isfinite(co).all())}
    if not len(s): return r
    o = co.mean(0); f = np.repeat(np.arange(len(s)), n); k = np.arange(len(lv)); nx = k + 1; last = s + n - 1; nx[last] = s
    p, q = co[lv] - o, co[lv[nx]] - o; c = np.stack([np.bincount(f, p[:, i], len(s)) for i in range(3)], 1) / n[:, None]
    r['volume'] = float((c[f] * np.cross(p, q)).sum() / 6)
    d = p - c[f]; e = q - c[f]; a = np.cross(d, e); a = np.stack([np.bincount(f, a[:, i], len(s)) for i in range(3)], 1); r['area'] = float(np.linalg.norm(a, axis=1).sum() / 2)
    use = np.bincount(le, minlength=ne); r['open'] = int((use == 1).sum()); r['over'] = int((use > 2).sum()); r['loose'] = int((use == 0).sum())
    key = lv.astype(np.int64) * len(co) + lv[nx]; r['miswound'] = int(len(key) - len(np.unique(key))); r['lo'], r['hi'] = co.min(0).tolist(), co.max(0).tolist()
    r['tiny_faces'] = int((np.linalg.norm(a, axis=1) < 1e-14).sum())
    return r
def evaluated(o): e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()); return e, e.to_mesh()
def mesh(name, o, tol=1e-3, topo=False, closed=True, volume=True):
    e, me = evaluated(o); r = measure(me); size = max(np.subtract(r['hi'], r['lo'])) if 'hi' in r else 1
    for k in ('verts', 'faces'): (fact if topo else info)(f'{name}.{k}', r[k], **({'tol': 0} if topo else {}))
    known(f'{name}.finite', r['finite'], True, 0)
    if 'area' not in r: fact(f'{name}.empty', True, 0); return r
    fact(f'{name}.area', r['area'], tol)
    if volume: fact(f'{name}.volume', r['volume'], tol)
    for k in ('lo', 'hi'): fact(f'{name}.{k}', r[k], max(tol * .2, 1e-5) * size, abs=True)
    if closed: known(f'{name}.open_edges', r['open'], 0, 0); known(f'{name}.over_used_edges', r['over'], 0, 0); known(f'{name}.miswound_edges', r['miswound'], 0, 0)
    else: fact(f'{name}.open_edges', r['open'], 0) if topo else info(f'{name}.open_edges', r['open'])
    info(f'{name}.tiny_faces', r['tiny_faces']); e.to_mesh_clear(); return r


def cam(at, to=(0, 0, 0), lens=50, **kw):
    from mathutils import Vector
    c = link(bpy.data.objects.new('cam', bpy.data.cameras.new('cam'))); c.location = at; c.rotation_euler = (Vector(to) - Vector(at)).to_track_quat('-Z', 'Y').to_euler(); c.data.lens = lens
    for k, v in kw.items(): setattr(c.data, k, v)
    bpy.context.scene.camera = c; return c
def light(kind, at, energy, to=(0, 0, 0), color=(1, 1, 1), **kw):
    from mathutils import Vector
    l = bpy.data.lights.new('light', kind); l.energy = energy; l.color = color
    for k, v in kw.items(): setattr(l, k, v)
    o = link(bpy.data.objects.new('light', l)); o.location = at; o.rotation_euler = (Vector(to) - Vector(at)).to_track_quat('-Z', 'Y').to_euler(); return o
def world(color=(.05, .05, .05), strength=1.):
    w = bpy.data.worlds.new('w'); w.use_nodes = True; bpy.context.scene.world = w; b = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND')
    b.inputs['Color'].default_value = (*color, 1); b.inputs['Strength'].default_value = strength; return w
def mat(name='m', **kw):
    m = bpy.data.materials.new(name); m.use_nodes = True; b = m.node_tree.nodes['Principled BSDF']
    for k, v in kw.items(): b.inputs[k.replace('_', ' ')].default_value = (*v, 1) if isinstance(v, tuple) and len(v) == 3 else v
    return m
def paint(o, m): o.data.materials.clear(); o.data.materials.append(m); return o
def render(name, size=(192, 144), spp=None, engine='CYCLES', bounces=None, tol=.02, transparent=False, tiles=None):
    """tiles: (columns, rows, names), top left first: the picture is judged tile by tile."""
    sc = bpy.context.scene; r = sc.render; r.engine = engine; r.resolution_x, r.resolution_y = size; r.resolution_percentage = 100; r.film_transparent = transparent
    im = r.image_settings; im.file_format = 'OPEN_EXR'; im.color_mode = 'RGBA'; im.color_depth = '32'; im.exr_codec = 'ZIP'
    cy = sc.cycles; cy.samples = spp or SPP; cy.use_adaptive_sampling = False; cy.use_denoising = False
    if bounces is not None: cy.max_bounces = cy.diffuse_bounces = cy.glossy_bounces = cy.transmission_bounces = bounces
    runs = [(d.lower(), d, 0) for d in RENDERERS] if XEN else [('ref0', 'GPU', 0), ('ref1', 'GPU', 1)]; done = {}
    if any(d == 'GPU' for _, d, _ in runs):
        try:
            p = bpy.context.preferences.addons['cycles'].preferences; p.compute_device_type = 'OPTIX'; p.get_devices()
            for d in p.devices: d.use = d.type == 'OPTIX'
        except Exception as e: done['device_error'] = str(e)
    for tag, dev, seed in runs:
        cy.device = dev; cy.seed = seed; path = os.path.join(OUT, f'{_now["__case__"]}.{name}.{tag}.exr').replace('\\', '/'); r.filepath = path; t = time.perf_counter()
        try: bpy.ops.render.render(write_still=True); done[tag] = {'file': path, 'seconds': round(time.perf_counter() - t, 3)}
        except Exception as e:
            if not XEN: raise
            done[tag] = {'error': str(e)[-600:]}
    _put(f'image.{name}', done, kind='image', tol=tol, tiles=tiles)



def layers(name, passes, size=(96, 72), bounces=None, tol=.03, noise=.01):
    """Renders to a multilayer file and compares each pass as means over a grid of 8 x 6 (and what the names of its channels are)."""
    import exr
    sc = bpy.context.scene; v = sc.view_layers[0]; r = sc.render; r.engine = 'CYCLES'; r.resolution_x, r.resolution_y = size; cy = sc.cycles; cy.samples = SPP; cy.use_adaptive_sampling = False; cy.use_denoising = False; cy.device = 'CPU'
    if bounces is not None: cy.max_bounces = cy.diffuse_bounces = cy.glossy_bounces = cy.transmission_bounces = bounces
    for p in passes: setattr(v if hasattr(v, p) else v.cycles, p, True)
    im = r.image_settings; im.media_type = 'MULTI_LAYER_IMAGE'; im.file_format = 'OPEN_EXR_MULTILAYER'; im.color_depth = '32'; im.exr_codec = 'ZIP'; path = os.path.join(OUT, f'{_now["__case__"]}.{name}.{"xen" if XEN else "ref"}.ml.exr').replace('\\', '/'); r.filepath = path; bpy.ops.render.render(write_still=True)
    ch, texts = exr.parts(path); fact(f'{name}.channels', sorted(ch), 0); W, H = size[0] // 8, size[1] // 6
    for n, a in ch.items():
        if 'Crypto' in n: continue  # names and weights are compared below
        if n.endswith('Depth.Z'): a = 1 / (1 + a)  # where an edge crosses a pixel, one sample decides
        if n.endswith('Index.X'): fact(f'{name}.{n}', [float(np.median(a[y - 2:y + 3, x - 2:x + 3])) for y in range(4, a.shape[0], 12) for x in range(4, a.shape[1], 12)], 0); continue
        g = np.where(np.isfinite(a), np.minimum(a, 2) if 'irect' in n else a, 0).astype('f8').reshape(6, H, 8, W).mean((1, 3)); fact(f'{name}.{n}', [round(float(x), 5) for x in g.ravel()], noise + tol * float(np.abs(g).mean()), abs=True)
    for kind in ('Object', 'Material', 'Asset'):
        rows = sorted({n[:-2] for n in ch if f'Crypto{kind}' in n})
        if not rows: continue
        got = {}
        for q in rows:
            for i, w in (('r', 'g'), ('b', 'a')):
                ids, ws = ch[f'{q}.{i}'].view(np.uint32), ch[f'{q}.{w}']
                for u in np.unique(ids[ws > 0]): got[f'{u:08x}'] = got.get(f'{u:08x}', 0) + float(ws[ids == u].sum()) / ws.size
        for u, s in sorted(got.items()): fact(f'{name}.{kind}.{u}', s, .004, abs=True)
    fact(f'{name}.header', {k: v for k, v in sorted(texts.items()) if k.startswith('cryptomatte/') and not k.endswith('manifest')}, 0)


def tiles(items, cols, size=48):
    """One ortho picture of many small squares. items: name -> f(node tree, output socket or None) returning the socket to show as emission."""
    names = list(items); rows = -(-len(names) // cols)
    for i, n in enumerate(names):
        x, y = i % cols - (cols - 1) / 2, (rows - 1) / 2 - i // cols; o = obj(n, [(x - .5, y - .5, 0), (x + .5, y - .5, 0), (x + .5, y + .5, 0), (x - .5, y + .5, 0)], [(0, 1, 2, 3)]); l = o.data.uv_layers.new(name='UVMap'); l.data.foreach_set('uv', [0., 0, 1, 0, 1, 1, 0, 1])
        m = bpy.data.materials.new(n); m.use_nodes = True; t = m.node_tree; t.nodes.clear(); out = t.nodes.new('ShaderNodeOutputMaterial'); e = t.nodes.new('ShaderNodeEmission'); t.links.new(e.outputs[0], out.inputs['Surface']); s = items[n](t)
        if s is not None: t.links.new(s, e.inputs['Color'])
        o.data.materials.append(m)
    c = cam((0, 0, 5)); c.rotation_euler = (0, 0, 0); c.data.type = 'ORTHO'; c.data.ortho_scale = max(cols, rows); return dict(size=(cols * size, rows * size), tiles=[cols, rows, names])


def main():
    want = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
    for f in _cases:
        if want and f.__name__ not in want: continue
        bpy.ops.wm.read_factory_settings(use_empty=True); _now.clear(); _now['__case__'] = f.__name__; t = time.perf_counter(); err = None
        sys.stdout.write(f'\n@BEGIN {f.__name__}\n'); sys.stdout.flush()
        try: f()
        except BaseException as e: err = {'type': type(e).__name__, 'text': str(e)[-1500:], 'trace': traceback.format_exc()[-2500:]}
        facts = {k: v for k, v in _now.items() if k != '__case__'}
        sys.stdout.write('\n@CASE ' + json.dumps({'case': f.__name__, 'facts': facts, 'error': err, 'seconds': round(time.perf_counter() - t, 3)}) + '\n'); sys.stdout.flush()
