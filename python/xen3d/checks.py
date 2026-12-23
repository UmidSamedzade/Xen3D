"""Lint. `check(mesh)` and `check(scene)` return a `Report`: truthy when clean, and printing as plain sentences."""
from __future__ import annotations
import itertools, json
from typing import Any
from _xen3d_lazy import np
import _xen3d as X
from . import mesh as _m


class Report(dict):
    """The numbers as a dict; `problems` lists what is wrong, worst first; `warnings` what is worth a look but may be meant, such as sliver triangles."""
    @property
    def problems(self) -> list[str]: return self['problems']
    @property
    def warnings(self) -> list[str]: return self.get('warnings', [])
    def __bool__(self) -> bool: return not self['problems']
    def __str__(self) -> str: return '\n'.join([*(self['problems'] or ['clean']), *('warning: ' + w for w in self.warnings)])


def check(what: Any, *, closed: bool = False, uv: bool = True, clearance: float | None = None, split: bool | None = None) -> Report:
    """Checks a mesh (open and non-manifold edges, inverted or crossing faces, duplicates, loose parts, UV map) or a whole scene
    (each mesh, plus materials, scales, names, parts below ground and, with `clearance` in metres, parts that touch or come nearer).
    `closed` makes open edges a problem; `uv=False` looks at the shape only (a cut mesh wants new UVs first). Sliver triangles are counted (`thinnest_angle`, `thin_tris`, `sliver_tris`) and are warnings, not problems.
    Game formats store a vertex once for each normal, so solids look open at hard edges; `split` counts vertices in one place as one. Scenes that
    `Scene.open` or `io.load` read from such a file know that by themselves; say it for a mesh from `io.read_mesh`."""
    if isinstance(what, X.MeshData): return _mesh(what, closed, uv, bool(split))
    return _scene(what, closed, clearance, uv, getattr(what, 'split', False) if split is None else split)
def _mesh(m, closed, uvs=True, split=False):
    r = Report(json.loads(X.lint(m, split)))
    if closed and r['open_edges'] and not any('open' in p for p in r['problems']): r['problems'].append(f"{r['open_edges']} open edges, but the mesh should be closed")
    if not closed: r['problems'] = [p for p in r['problems'] if not (r['open_edges'] and p.startswith(f"{r['open_edges']} open"))]
    if uvs and X.mesh_uvs(m)[0] and r['faces']:
        from . import uv
        s = uv.stats(m); r['uv'] = s
        if s['collapsed_faces']: r['problems'].append(f"{s['collapsed_faces']} faces have no usable area in the UV map")
        if s['overlap'] > 0.001: r['problems'].append(f"{s['overlap'] * 100:.1f}% of the UV map is used twice")
        if s['out_of_bounds']: r['problems'].append(f"{s['out_of_bounds']} UV corners lie outside the unit square")
        if s['texel_density_min'] > 0 and s['texel_density_max'] / s['texel_density_min'] > 4: r['problems'].append(f"texel density differs by a factor of {s['texel_density_max'] / s['texel_density_min']:.1f} between UV islands")
    return r
def gap(a: _m.Mesh, b: _m.Mesh) -> dict[str, Any] | None:
    """Smallest distance between two meshes, where it is, and how deep one enters the other (closed meshes). None if either is empty."""
    i = np.eye(4).tolist(); g = X.clearance(a, i, b, i); return None if g is None else dict(zip(('distance', 'point_a', 'point_b', 'face_a', 'face_b', 'penetration'), g))
def _scene(s, closed, clearance, uvs=True, split=False):
    pr, warn, objs, world, bare = [], [], {}, {}, []
    for n, o in s.objects.items():
        if o.type != 'MESH': continue
        r = _mesh(s.mesh(o), closed, uvs, split); objs[n] = r; pr += [f"{n}: {p}" for p in r['problems']]; warn += [f"{n}: {w}" for w in r['warnings']]; k = [round(x, 5) for x in o.scale]
        if any(abs(x - 1) > 1e-4 for x in k): pr.append(f'{n}: its scale is {tuple(k)}; apply it')
        slots = [m.material for m in o.material_slots]
        if not slots: bare.append(n)
        elif None in slots: pr.append(f'{n}: has an empty material slot')
        if (top := max(_m.facts(s.mesh(o))['material_slots'], default=0)) >= max(len(slots), 1): pr.append(f'{n}: faces use material slot {top}, but it has {len(slots)}')
        for i in (i for m in slots if m and m.node_tree for i in (x.image for x in m.node_tree.nodes if x.type == 'TEX_IMAGE') if i is not None):
            import os
            if i.source == 'FILE' and not i.packed_file and not os.path.isfile(i.filepath_from_user() if hasattr(i, 'filepath_from_user') else i.filepath): pr.append(f"{n}: picture '{i.name}' is missing: {i.filepath}")
        if not o.hide_render: world[n] = s.mesh(o, world=True)
    if bare: warn.append(f"{len(bare)} object{'s have' if len(bare) > 1 else ' has'} no material: {', '.join(bare[:4])}{' ...' if len(bare) > 4 else ''}")
    gaps = []
    if clearance is not None:
        box = {n: _m.facts(m) for n, m in world.items()}
        for a, b in itertools.combinations(world, 2):
            p, q = box[a], box[b]
            if p['min'] is None or q['min'] is None or any(p['min'][i] > q['max'][i] + clearance or q['min'][i] > p['max'][i] + clearance for i in range(3)): continue
            g = gap(world[a], world[b])
            if g and g['distance'] < clearance: gaps.append({'a': a, 'b': b, **g}); pr.append(f"{a} and {b} " + (f"cross, {g['penetration'] * 1000:.2f} mm deep" if g['distance'] == 0 else f"are {g['distance'] * 1000:.2f} mm apart"))
    if not any(o.type == 'CAMERA' for o in s.objects.values()): camera = False
    else: camera = s.settings.camera is not None
    return Report(problems=pr, warnings=warn, objects=objs, gaps=gaps, has_camera=camera)


class Sizes(Report):
    """What `Scene.report` returns; prints as a table."""
    def __str__(self) -> str:
        f = lambda v: ' x '.join(f'{x:.4f}' for x in v); w = max([len(n) for n in self['parts']] + [4]); t = self['tris']; lim = self['max_tris']
        l = [f"{len(self['parts'])} parts, {t} triangles{f' (limit {lim})' if lim else ''}, {f(self['size'])} m, x {self['min'][0]:.4f}..{self['max'][0]:.4f}  y {self['min'][1]:.4f}..{self['max'][1]:.4f}  z {self['min'][2]:.4f}..{self['max'][2]:.4f}"]
        for n, p in self['parts'].items(): l.append(f"  {n:{w}}  {p['tris']:6d} tris  {f(p['size'])}  z {p['min'][2]:.4f}..{p['max'][2]:.4f}  {'; '.join(p['problems']) or 'ok'}")
        if self['joints']: l.append('joints: ' + ', '.join(f"{j['a']} - {j['b']} " + (f"{j['depth'] * 1000:.1f} mm deep" if j['depth'] > 0 else 'crossing' if j['through'] else 'touching') + (' and out again' if j['through'] else '') for j in self['joints']))
        l += ['problem: ' + p for p in self['problems']] + ['warning: ' + p for p in self.warnings]; return '\n'.join(l)


def report(s: Any, max_tris: int | None = None, *, closed: bool = True, touch: float = 1e-4) -> Sizes:
    """See `Scene.report`."""
    s.doc.update(); parts, world, warn, pr = {}, {}, [], []; split = getattr(s, 'split', False)
    for n, o in s.objects.items():
        if o.type != 'MESH' or o.hide_render: continue
        m = s.mesh(o, world=True); f = _m.facts(m)
        if not f['faces']: continue
        r = _mesh(m, closed, False, split); world[n] = m; parts[n] = {'tris': f['tris'], 'size': f['size'], 'min': f['min'], 'max': f['max'], 'volume': f['volume'], 'islands': r['islands'], 'closed': r['closed'], 'problems': r['problems'], 'warnings': r['warnings']}; pr += [f'{n}: {p}' for p in r['problems']]; warn += [f'{n}: {w}' for w in r['warnings']]
    if not parts: from . import Error; raise Error('there is nothing to report on: no visible mesh has faces')
    lo, hi = np.min([p['min'] for p in parts.values()], 0), np.max([p['max'] for p in parts.values()], 0); names = list(parts); group = {n: n for n in names}; joints, near, rough = [], {}, set()
    welded = {}
    def whole(n):  # as one skin, also where the file doubled its vertices
        if not split: return world[n]
        if n not in welded: welded[n] = _m.weld(world[n], max(max(parts[n]['size']) * 1e-8, 1e-12))
        return welded[n]
    def root(n):
        while group[n] != n: n = group[n]
        return n
    for a, b in itertools.combinations(names, 2):
        p, q = parts[a], parts[b]; far = max(max(p['min'][i] - q['max'][i], q['min'][i] - p['max'][i]) for i in range(3))
        if far > touch: near[a, b] = far; rough.add((a, b)); continue
        g = gap(world[a], world[b])
        if g is None: continue
        if g['distance'] > touch: near[a, b] = g['distance']; continue
        # The smaller part of the two is what goes in; a rung that is split by a leg comes out of it again.
        thin, body = (a, b) if np.linalg.norm(p['size']) * abs(p['volume']) <= np.linalg.norm(q['size']) * abs(q['volume']) else (b, a)
        joints.append({'a': a, 'b': b, 'through': bool(g['distance'] == 0 and parts[body]['closed'] and X.outside_pieces(whole(thin), whole(body)) > max(parts[thin]['islands'], 1)), 'depth': g['penetration'], 'at': [(x + y) / 2 for x, y in zip(g['point_a'], g['point_b'])]}); group[root(a)] = root(b)
    sets = {}
    for n in names: sets.setdefault(root(n), []).append(n)
    loose = sorted(sets.values(), key=lambda l: -sum(abs(parts[n]['volume']) for n in l))[1:]
    for l in loose:
        d, a, b = min((v, *k) for k, v in near.items() if (k[0] in l) != (k[1] in l)); warn.append(f"{', '.join(l[:4])}{' ...' if len(l) > 4 else ''} float{'s' if len(l) == 1 else ''} free: {'about ' if (a, b) in rough else ''}{d * 1000:.1f} mm from {b if a in l else a}")
    t = sum(p['tris'] for p in parts.values())
    if max_tris and t > max_tris: pr.insert(0, f"{t} triangles are {t - max_tris} over the limit of {max_tris}; most are in {', '.join(sorted(parts, key=lambda n: -parts[n]['tris'])[:3])}")
    return Sizes(problems=pr, warnings=warn, parts=parts, tris=t, max_tris=max_tris, size=(hi - lo).tolist(), min=lo.tolist(), max=hi.tolist(), joints=joints, floating=loose)
