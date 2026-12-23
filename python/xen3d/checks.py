"""Lint. `check(mesh)` and `check(scene)` return a `Report`: truthy when clean, and printing as plain sentences."""
from __future__ import annotations
import json
from typing import Any
from _xen3d_lazy import np
import _xen3d as X
from . import mesh as _m


class Report(dict):
    """The numbers as a dict; `problems` lists what is wrong, worst first; `warnings` what is worth a look but may be meant, such as sliver triangles or a solid inside another."""
    @property
    def problems(self) -> list[str]: return self['problems']
    @property
    def warnings(self) -> list[str]: return self.get('warnings', [])
    def __bool__(self) -> bool: return not self['problems']
    def __str__(self) -> str: return '\n'.join([*(self['problems'] or ['clean']), *('warning: ' + w for w in self.warnings)])


def check(what: Any, *, closed: bool = False, uv: bool | None = None, clearance: float | None = None, split: bool | None = None) -> Report:
    """Checks a mesh (open and non-manifold edges, inverted, crossing or folded faces, overlapping pieces, normals that point into the surface, duplicates, loose parts)
    or a whole scene (each mesh, plus materials, scales, names and, with `clearance` in metres, parts that touch or come nearer).
    `closed` makes open edges a problem. UV maps are looked at where a picture in the material uses them; `uv=True` judges every map as one for a texture of its own
    (overlap, corners outside the square, uneven density), as after `uv.smart` or before a bake; `uv=False` looks at none. Sliver triangles are counted (`thinnest_angle`, `thin_tris`, `sliver_tris`) and are warnings, not problems.
    Game formats store a vertex once for each normal, so solids look open at hard edges; `split` counts vertices in one place as one. Scenes that
    `Scene.open` or `io.load` read from such a file know that by themselves; say it for a mesh from `io.read_mesh`."""
    if isinstance(what, X.MeshData): return _mesh(what, closed, bool(uv), bool(split))
    return _scene(what, closed, clearance, uv, getattr(what, 'split', False) if split is None else split)
def _mesh(m, closed, uvs=False, split=False, pictures=False):
    "`uvs`: judge the map as one for a texture of its own; `pictures`: a picture in the material uses it."
    r = Report(json.loads(X.lint(m, split)))
    if not closed: r['problems'] = [p for p in r['problems'] if not p.endswith('the mesh is not a closed solid')]
    if not r['faces'] and not r['edges'] and not r['problems']: r['problems'].append('the mesh is empty, it has no faces')
    if r['faces'] and not (split and (r.get('sharpest_split') or 0) < 150):  # a fold that no other check sees; a blade is meant
        big = float(np.ptp(_m.verts(m), 0).max()); q = _m._op(m, 'remove_doubles', dist=big * 1e-7) if split else m; a = np.abs(_m.edge_angles(q)); a[~np.isfinite(a)] = 0; e = _m.edges(q); v = _m.verts(q); l = np.linalg.norm(v[e[:, 0]] - v[e[:, 1]], axis=1); k = np.flatnonzero((a > 150) & (l > big * 1e-3))
        if len(k): i = int(k[np.argmax(l[k])]); r['warnings'].append(f"{len(k)} edge{' turns' if len(k) == 1 else 's turn'} back by more than 150 degrees, the longest near ({', '.join(f'{x:.4g}' for x in (v[e[i, 0]] + v[e[i, 1]]) / 2)}), {a[i]:.0f} degrees: right for a blade, else a fold that a cut or a bevel left; look at it there")
    if (uvs or pictures) and r['faces']:
        if not X.mesh_uvs(m)[0]: r['problems'].append(('a picture in its material needs a UV map' if pictures else 'UVs were asked for') + ', but the mesh has no UV map; unwrap it, as with xen3d.uv.smart'); return r
        from . import uv
        s = uv.stats(m); r['uv'] = s; p, w = X.uv_verdict(s['collapsed_faces'], s['overlap'], s['out_of_bounds'], [s['texel_density_min'], s['texel_density_max']], bool(uvs)); r['problems'] += p; r['warnings'] += w
    return r
def gap(a: Any, b: Any, c: Any = None) -> dict[str, Any] | None:
    """Smallest distance between two meshes, `gap(mesh, mesh)`, or two objects of a scene where they stand, `gap(scene, 'Wheel', 'Fork')`: a dict with `distance`,
    `point_a` and `point_b`, where it is, and `penetration`, how deep one enters the other (closed meshes). Milliseconds, also for large meshes. None if either is empty."""
    if c is not None:
        s = a; s.doc.update(); l = []
        for n in (b, c):
            if isinstance(n, str) and n not in s.objects: from . import Error; raise Error(f"gap: no object '{n}'; there are: {', '.join(list(s.objects)[:20])}")
            l.append(s.mesh(n, world=True))
        a, b = l
    for q in (a, b):
        if not isinstance(q, X.MeshData): from . import Error; raise Error(f'gap: give two meshes, or a scene and the names of two objects, not a {type(q).__name__}')
    i = np.eye(4).tolist(); g = X.clearance(a, i, b, i); return None if g is None else dict(zip(('distance', 'point_a', 'point_b', 'face_a', 'face_b', 'penetration'), g))
def _mm(v): "Metres as millimetres with 3 digits that count."; return f'{_num(v * 1000)} mm'
def _num(v):
    "3 digits that count, never 1e-05, and no fewer than the whole part has."
    if not v: return '0'
    import math
    return f'{v:.{max(2 - math.floor(math.log10(abs(v))), 0)}f}' if abs(v) < 1e5 else f'{v:.0f}'
def _met(j, touch=0.0):
    "How two parts meet, in words; `j` is a joint of `_joints`."
    if j['enclosed']: return f"{j['enclosed']} lies wholly inside {j['b'] if j['enclosed'] == j['a'] else j['a']}, {_mm(j['depth'])} below its surface"
    if j['depth'] > 0: return f"{_mm(j['depth'])} deep" + (' and out again' if j['through'] else '')
    if j['crossing']: return 'crossing' + (' and out again' if j['through'] else '')
    return 'touching' if j['distance'] <= touch * .01 else f"touching, {_mm(j['distance'])} apart"
def _joints(world, closed, touch):
    "Every pair of the meshes no further apart than `touch`, and the pieces that nothing holds."
    n = list(world); r = json.loads(X.assembly([world[k] for k in n], [bool(closed[k]) for k in n], float(touch))); l = []
    for j in r['joints']: l.append({'a': n[j['a']], 'b': n[j['b']], 'through': any(j['through']), 'depth': j['depth'], 'distance': j['distance'], 'crossing': j['crossing'], 'enclosed': None if j['enclosed'] is None else n[j['enclosed']], 'at': [(x + y) / 2 for x, y in zip(j['point_a'], j['point_b'])], **{k: j[k] for k in ('point_a', 'point_b', 'face_a', 'face_b')}})
    return l, [{'pieces': [(n[p], i) for p, i in g['pieces']], 'distance': g['distance'], 'to': n[g['to'][0]]} for g in r['loose']], dict(zip(n, r['pieces']))
def _get(s, o):
    "An object's evaluated mesh without `Scene.mesh`'s update of the document, which many parts would pay for one by one: call s.doc.update() first."
    return X.eval_mesh(s.doc, o._h)
def _placed(m, o): return _m.transform(m, np.array([list(r) for r in o.matrix_world]))
def _scene(s, closed, clearance, uvs=None, split=False):
    s.doc.update(); pr, warn, objs, world, bare = [], [], {}, {}, []
    for n, o in s.objects.items():
        if o.type != 'MESH': continue
        m = _get(s, o); r = _mesh(m, closed, uvs, split, uvs is not False and X.pictures_by_uv(s.doc, o._h, m)); objs[n] = r; k = [round(x, 5) for x in o.scale]
        if o.hide_render: r['problems'] = [p for p in r['problems'] if not p.startswith('the mesh is empty')]
        pr += [f"{n}: {p}" for p in r['problems']]; warn += [f"{n}: {w}" for w in r['warnings']]
        if any(abs(x - 1) > 1e-4 for x in k): pr.append(f'{n}: its scale is {tuple(k)}; apply it')
        slots = [m.material for m in o.material_slots]
        if not slots: bare.append(n)
        elif None in slots: pr.append(f'{n}: has an empty material slot')
        if (top := max(_m.facts(m)['material_slots'], default=0)) >= max(len(slots), 1): pr.append(f'{n}: faces use material slot {top}, but it has {len(slots)}')
        for i in (i for m in slots if m and m.node_tree for i in (x.image for x in m.node_tree.nodes if x.type == 'TEX_IMAGE') if i is not None):
            import os
            if i.source == 'FILE' and not i.packed_file and not os.path.isfile(i.filepath_from_user() if hasattr(i, 'filepath_from_user') else i.filepath): pr.append(f"{n}: picture '{i.name}' is missing: {i.filepath}")
        if clearance is not None and not o.hide_render: world[n] = _placed(m, o)
    if bare: warn.append(f"{len(bare)} object{'s have' if len(bare) > 1 else ' has'} no material: {', '.join(bare[:4])}{' ...' if len(bare) > 4 else ''}")
    gaps = []
    if clearance is not None:
        world = {n: m for n, m in world.items() if objs[n]['faces']}
        for j in _joints(world, {n: objs[n]['closed'] for n in world}, clearance)[0]:
            if j['distance'] >= clearance and not j['enclosed']: continue
            gaps.append({**j, 'penetration': j['depth']}); pr.append(_met(j) if j['enclosed'] else f"{j['a']} and {j['b']} " + (f"cross, {_met(j)}" if j['depth'] > 0 else 'cross' if j['crossing'] else 'touch' if j['distance'] <= clearance * .01 else f"are {_mm(j['distance'])} apart"))
    if not any(o.type == 'CAMERA' for o in s.objects.values()): camera = False
    else: camera = s.settings.camera is not None
    return Report(problems=pr, warnings=warn, objects=objs, gaps=gaps, has_camera=camera)


def _same(l):
    "Lines 'part: words' that say the same of several parts made one; places may differ, the first is told."
    import re
    g = {}
    for t in l: n, c, w = t.partition(': '); g.setdefault(re.sub(r'-?\d[\d.e-]*', '#', w) if c else t, []).append(t)
    return [k[0] if len(k) == 1 else f"{', '.join(t.partition(': ')[0] for t in k[:3])}{f' and {len(k) - 3} more' if len(k) > 3 else ''}: {'each, as the first: ' if len(set(t.partition(': ')[2] for t in k)) > 1 else 'each: '}{k[0].partition(': ')[2]}" for k in g.values()]
class Sizes(Report):
    """What `Scene.report` returns; prints as a table."""
    def __str__(self) -> str:
        f = lambda v: ' x '.join(map(_num, v)); t = self['tris']; lim = self['max_tris']
        l = [f"{len(self['parts'])} parts, {t} triangles{f' (limit {lim})' if lim else ''}, {f(self['size'])} m, " + '  '.join(f"{c} {_num(a)}..{_num(b)}" for c, a, b in zip('xyz', self['min'], self['max']))]
        show = list(self['parts'].items()); rest = []
        if len(show) > 40: big = sorted(show, key=lambda x: (not x[1]['problems'], -float(np.linalg.norm(x[1]['size']))))[:30]; keep = {n for n, _ in big}; rest = [n for n, _ in show if n not in keep]; show = [x for x in show if x[0] in keep]
        w = max([len(n) for n, _ in show] + [4])
        for n, p in show: l.append(f"  {n:{w}}  {p['tris']:6d} tris  {f(p['size'])}  z {_num(p['min'][2])}..{_num(p['max'][2])}  {'see below' if p['problems'] else 'ok'}")
        if rest: bad = sum(bool(self['parts'][n]['problems']) for n in rest); l.append(f"  and {len(rest)} smaller parts, {sum(self['parts'][n]['tris'] for n in rest)} tris, {f'{bad} with problems' if bad else 'all ok'}")
        if self['joints']: l.append('joints: ' + ', '.join(_met(j, self['touch']) if j['enclosed'] else f"{j['a']} - {j['b']} {_met(j, self['touch'])}" for j in self['joints'][:150]) + (f" and {len(self['joints']) - 150} more" if len(self['joints']) > 150 else ''))
        if self.get('near'): l.append('near, not touching: ' + ', '.join(f"{j['a']} - {j['b']} {_mm(j['distance'])}" for j in self['near'][:12]) + (f" and {len(self['near']) - 12} more" if len(self['near']) > 12 else ''))
        for k, m in (('problem', self['problems']), ('warning', self.warnings)):
            m = _same(m); l += [f'{k}: {p}' for p in m[:20]] + ([f'{k}: and {len(m) - 20} more, in .{k}s'] if len(m) > 20 else [])
        return '\n'.join(l)


def report(s: Any, max_tris: int | None = None, *, closed: bool = True, touch: float = 1e-4) -> Sizes:
    """See `Scene.report`."""
    s.doc.update(); parts, world, warn, pr, empty = {}, {}, [], [], []; split = getattr(s, 'split', False)
    for n, o in s.objects.items():
        if o.type != 'MESH' or o.hide_render: continue
        m = _placed(_get(s, o), o); f = _m.facts(m); r = _mesh(m, closed, False, split, X.pictures_by_uv(s.doc, o._h, m)); pr += [f'{n}: {p}' for p in r['problems']]; warn += [f'{n}: {w}' for w in r['warnings']]
        if not f['faces']: empty.append(n); continue
        world[n] = m; parts[n] = {'tris': f['tris'], 'size': f['size'], 'min': f['min'], 'max': f['max'], 'volume': f['volume'], 'islands': r['islands'], 'closed': r['closed'], 'problems': r['problems'], 'warnings': r['warnings']}
    if not parts: from . import Error; raise Error('there is nothing to report on: no visible mesh has faces' + (f"; empty: {', '.join(empty[:8])}" if empty else ''))
    lo, hi = np.min([p['min'] for p in parts.values()], 0), np.max([p['max'] for p in parts.values()], 0)
    joints, loose, count = _joints(world, {n: p['closed'] for n, p in parts.items()}, touch); floating = []; near = []
    if 1 < len(world) <= 200:  # parts that nearly touch: the gap that a builder would else measure
        far = float(np.linalg.norm(hi - lo)) * .02; near = sorted(({k: j[k] for k in ('a', 'b', 'distance', 'at')} for j in _joints(world, {n: p['closed'] for n, p in parts.items()}, far)[0] if j['distance'] > touch and not j['enclosed']), key=lambda j: j['distance'])
    one = {}  # loose pieces of one part are told together
    for g in loose:
        k = {}
        for n, _ in g['pieces']: k[n] = k.get(n, 0) + 1
        whole = [n for n in k if k[n] == count[n]]
        if whole: floating.append(whole)
        if len(k) == 1 and not whole: n, c = next(iter(k.items())); o = one.setdefault(n, [0, g['distance'], g['to'], 0]); o[0] += c; o[3] += 1; o[1:3] = min((o[1], o[2]), (g['distance'], g['to'])); continue
        names = whole + [f"{k[n]} of the {count[n]} pieces of {n}" for n in k if n not in whole]; warn.append(f"{', '.join(names[:4])}{' ...' if len(names) > 4 else ''} float{'s' if len(names) == 1 else ''} free: {_mm(g['distance'])} from {'the rest of it' if g['to'] in k else g['to']}")
    for n, (c, d, to, k) in one.items(): warn.append(f"{c} of the {count[n]} pieces of {n} float{'s' if c == 1 else ''} free: {'at least ' if k > 1 else ''}{_mm(d)} from {'the rest of it' if to == n else to}")
    if empty: parts.update({n: {'tris': 0, 'size': [0.0] * 3, 'min': [0.0] * 3, 'max': [0.0] * 3, 'volume': 0.0, 'islands': 0, 'closed': False, 'problems': [p.partition(': ')[2] for p in pr if p.startswith(n + ': ')], 'warnings': []} for n in empty})
    t = sum(p['tris'] for p in parts.values())
    if max_tris and t > max_tris: pr.insert(0, f"{t} triangles are {t - max_tris} over the limit of {max_tris}; most are in {', '.join(sorted(parts, key=lambda n: -parts[n]['tris'])[:3])}")
    return Sizes(problems=pr, warnings=warn, parts=parts, tris=t, max_tris=max_tris, size=(hi - lo).tolist(), min=lo.tolist(), max=hi.tolist(), joints=joints, floating=floating, near=near, touch=touch)
