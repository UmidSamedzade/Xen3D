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


def check(what: Any, *, closed: bool = False, uv: bool = True, clearance: float | None = None) -> Report:
    """Checks a mesh (open and non-manifold edges, inverted or crossing faces, duplicates, loose parts, UV map) or a whole scene
    (each mesh, plus materials, scales, names, parts below ground and, with `clearance` in metres, parts that touch or come nearer).
    `closed` makes open edges a problem; `uv=False` looks at the shape only (a cut mesh wants new UVs first). Sliver triangles are counted (`thinnest_angle`, `thin_tris`, `sliver_tris`) and are warnings, not problems."""
    if isinstance(what, X.MeshData): return _mesh(what, closed, uv)
    return _scene(what, closed, clearance, uv)
def _mesh(m, closed, uvs=True):
    r = Report(json.loads(X.lint(m)))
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
def _scene(s, closed, clearance, uvs=True):
    pr, warn, objs, world = [], [], {}, {}
    for n, o in s.objects.items():
        if o.type != 'MESH': continue
        r = _mesh(s.mesh(o), closed, uvs); objs[n] = r; pr += [f"{n}: {p}" for p in r['problems']]; warn += [f"{n}: {w}" for w in r['warnings']]; k = [round(x, 5) for x in o.scale]
        if any(abs(x - 1) > 1e-4 for x in k): pr.append(f'{n}: its scale is {tuple(k)}; apply it')
        slots = [m.material for m in o.material_slots]
        if not slots or None in slots: pr.append(f'{n}: ' + ('has no material' if not slots else 'has an empty material slot'))
        if (top := max(_m.facts(s.mesh(o))['material_slots'], default=0)) >= max(len(slots), 1): pr.append(f'{n}: faces use material slot {top}, but it has {len(slots)}')
        for i in (i for m in slots if m and m.node_tree for i in (x.image for x in m.node_tree.nodes if x.type == 'TEX_IMAGE') if i is not None):
            import os
            if i.source == 'FILE' and not i.packed_file and not os.path.isfile(i.filepath_from_user() if hasattr(i, 'filepath_from_user') else i.filepath): pr.append(f"{n}: picture '{i.name}' is missing: {i.filepath}")
        if not o.hide_render: world[n] = s.mesh(o, world=True)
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
