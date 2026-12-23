"""Baking textures onto a mesh from its own material or from high-detail meshes.

    maps = bake(s, low='Body', high=['Body High'], maps=('normal', 'ao', 'color', 'roughness', 'metallic'), size=2048, folder='tex')"""
from __future__ import annotations
import os
from typing import Any, Iterable, Mapping, Sequence
from _xen3d_lazy import np
import _xen3d as X
from . import Error
from .scene import Scene, Material
from . import mesh as _m

KINDS = {'normal': 'NORMAL', 'object_normal': 'NORMAL', 'ao': 'AO', 'color': 'DIFFUSE', 'roughness': 'ROUGHNESS', 'emission': 'EMIT', 'metallic': 'EMIT', 'height': 'EMIT', 'position': 'POSITION', 'curvature': 'EMIT', 'combined': 'COMBINED', 'shadow': 'SHADOW', 'glossy': 'GLOSSY', 'transmission': 'TRANSMISSION', 'uv': 'UV'}
_DATA = {'normal', 'object_normal', 'ao', 'roughness', 'metallic', 'position', 'uv'}


class Map(dict):
    """`pixels` (height x width x 4, linear, first row at the top), `path` if written, and how many texels were covered, missed or overlapped."""


def bake(scene: Scene, low: Any, high: Any = None, maps: str | Sequence[str] = ('normal', 'ao', 'color'), *, size: int | tuple[int, int] = 1024, folder: str | None = None, prefix: str | None = None, samples: int = 64, margin: int = 16, cage_extrusion: float | None = None, max_ray_distance: float = 0.0, cage: Any = None, uv_map: str = '', settings: Mapping[str, Mapping[str, Any]] | None = None) -> dict[str, Map]:
    """Bakes `maps` onto `low`, from the `high` objects if given, else from its own material. The scene is not changed.

    Maps: normal, object_normal, ao, color, roughness, metallic, emission, position, combined, shadow, glossy, transmission, uv.
    `cage_extrusion` (metres) lifts the rays' start off the low mesh; by itself it is a little more than the high meshes stand out from the low one (see
    `reach`). Too little leaves out what stands out, too much starts rays behind the opposite wall of a slot: texels that hit nothing or face
    into the surface are counted (`missed`, `inward`) and warned of. `cage` is an object used instead. `settings` changes any of size,
    samples, margin, cage_extrusion and max_ray_distance for one map, e.g. {'ao': {'samples': 256}}. With `folder`, writes
    <prefix>_<map>.png. Raises if the low mesh has no UV map or nothing was hit."""
    maps = [maps] if isinstance(maps, str) else maps; high = [high] if isinstance(high, str) or hasattr(high, 'type') else list(high or ()); out = {}; name = scene._o(low).name; bare = set()
    if cage_extrusion is None: cage_extrusion = reach(scene, low, high) if high and cage is None else 0.02
    if high and cage is None and (q := _behind(scene, low, cage_extrusion)): _warn(f"baking onto '{name}': the rays start cage_extrusion ({cage_extrusion * 1000:.3g} mm) off the surface, but {q[0]} of its faces have another wall only {q[1] * 1000:.3g} mm in front of them: there the maps show the wrong side; keep it below that gap, or give a cage")
    for kind in maps:
        if kind not in KINDS or kind in ('height', 'curvature'): raise Error(f"map '{kind}' is not one of {', '.join(k for k in KINDS if k not in ('height', 'curvature'))}")
        o = dict(size=size, samples=samples, margin=margin, cage_extrusion=cage_extrusion, max_ray_distance=max_ray_distance); o.update((settings or {}).get(kind, {})); s = scene.copy(); lo = s[name]; hi = [s[scene._o(h).name] for h in high]
        if not len(lo.data.uv_layers): raise Error(f"'{name}' has no UV map to bake on; make one with xen3d.uv.smart or xen3d.uv.unwrap")
        if kind not in ('normal', 'object_normal', 'ao', 'position', 'uv', 'shadow'):
            for q in hi or [lo]:
                if not any(k.material for k in q.material_slots) and len(q.data.polygons):  # else it bakes black
                    c = s.material(Material('Unpainted')); bare.add(q.name)
                    if not len(q.data.materials): q.data.materials.append(c)
                    for k in q.material_slots: k.material = c
        if kind == 'metallic': _as_emission(s, hi or [lo], 'Metallic')
        if kind == 'color': _as_emission(s, hi or [lo], 'Base Color')
        t = 'EMIT' if kind == 'color' else KINDS[kind]; r = s.settings.render.bake; r.use_selected_to_active = bool(hi); r.margin = o['margin']; r.cage_extrusion = o['cage_extrusion'] / max(abs(lo.matrix_world.determinant()) ** (1 / 3), 1e-9); r.max_ray_distance = o['max_ray_distance']; r.normal_space = 'OBJECT' if kind == 'object_normal' else 'TANGENT'; r.use_cage = cage is not None; s.settings.cycles.samples = o['samples']
        if cage is not None: r.cage_object = s[scene._o(cage).name]
        w, h = o['size'] if isinstance(o['size'], tuple) else (o['size'], o['size']); s.doc.update(); px, hit, st = X.bake(s.doc, t, lo._h, [x._h for x in hi] + [lo._h], w, h, None, uv_map)
        if st[1] == 0: raise Error(f"baking '{kind}' covered nothing: {'the rays hit no high mesh; raise cage_extrusion' if hi else 'the UV map lies outside the unit square'}")
        px = np.asarray(px)[::-1]; m = out[kind] = Map(pixels=px, texels=st[0], covered=st[1], missed=st[2], overlapped=st[3], path=None)
        if hi:
            d = f"cage_extrusion ({o['cage_extrusion'] * 1000:.3g} mm)"; m['inward'] = int(((px[..., 2] < .45) & (px[..., :3].sum(-1) > .3)).sum()) if kind == 'normal' else 0
            if m['inward'] > st[1] * .002: _warn(f"baking 'normal' onto '{name}': {m['inward']} of {st[1]} texels face into the surface: something stands out further than {d}, or that reaches behind an opposite wall; set it to what the high mesh stands out, or give a cage")
            if st[2] > st[0] * .005: _warn(f"baking '{kind}' onto '{name}': {st[2]} of {st[0]} texels hit no high mesh and stay empty: raise {d}, or close the high mesh")
        if folder:
            os.makedirs(folder, exist_ok=True); from .render import save
            c = np.clip(px, 0, 1); c = c if kind in _DATA else np.dstack([np.where(c[..., :3] <= 0.0031308, c[..., :3] * 12.92, 1.055 * np.maximum(c[..., :3], 1e-9) ** (1 / 2.4) - 0.055), c[..., 3]]); c = c.copy(); c[..., 3] = 1; m['path'] = save(os.path.join(folder, f'{prefix or name}_{kind}.png'), (c * 255 + 0.5).astype('u1'))
    if bare: _warn(f"no material on {', '.join(sorted(bare))}: baked as plain light grey, roughness 0.5")
    return out
def _warn(text): import warnings; warnings.warn(text, stacklevel=3)
def _behind(scene, low, lift):
    "How many faces (of 4000 at most) have another wall nearer than `lift` in front of them, and the smallest such gap; None: too few to matter."
    a = scene.mesh(low, world=True); t = X.BVHTree._of(a); c, n, w = (np.asarray(X.mesh_array(a, 'p.' + k)) for k in ('center', 'normal', 'area')); c, n = c.reshape(-1, 3), n.reshape(-1, 3)
    i = np.arange(0, len(c), max(1, len(c) // 4000)); near = {}
    for k in i.tolist():
        if (r := t.ray_cast((c[k] + n[k] * lift * 1e-3).tolist(), n[k].tolist(), lift))[0] is not None: near[k] = r[3]
    return (len(near), min(near.values())) if near and w[list(near)].sum() > w[i].sum() * .002 else None
def reach(scene: Scene, low: Any, high: Any) -> float:
    """How far to lift the rays off the low mesh: 15 % more than the high meshes stand out from it at most, within 0.1 % and 10 % of its size."""
    a = scene.mesh(low, world=True); lo, hi = _m.verts(a).min(0), _m.verts(a).max(0); size = float(np.linalg.norm(hi - lo)); t = X.BVHTree._of(a); far = 0.0
    for h in [high] if isinstance(high, str) or hasattr(high, 'type') else high:
        v = _m.verts(scene.mesh(h, world=True)); v = v[::max(1, len(v) // 40000)]; e = size * .1; v = v[((v > lo - e) & (v < hi + e)).all(1)]
        for q in v.tolist():
            p, n, _, d = t.find_nearest(q)
            if p is not None and d > far and sum((x - y) * z for x, y, z in zip(q, p, n)) > 0: far = d
    return float(min(max(far * 1.15, size * .001), size * .1))
def _as_emission(s, objects, socket):
    """Lets a Principled input shine, so that a bake reads its value unlit."""
    for mat in {m.material.name: m.material for o in objects for m in o.material_slots if m.material}.values():
        t = mat.node_tree; b = next((n for n in t.nodes if n.type == 'BSDF_PRINCIPLED'), None); out = next((n for n in t.nodes if n.type == 'OUTPUT_MATERIAL' and n.is_active_output), None)
        if b is None or out is None: raise Error(f"material '{mat.name}' has no Principled BSDF to read '{socket}' from")
        i = b.inputs[socket]; e = t.nodes.new('ShaderNodeEmission')
        if i.is_linked: t.links.new(i.links[0].from_socket, e.inputs['Color'])
        else: v = i.default_value; e.inputs['Color'].default_value = tuple(v) if hasattr(v, '__len__') else (v, v, v, 1.0)
        t.links.new(e.outputs[0], out.inputs['Surface'])
def orm(maps: Mapping[str, Map], path: str | None = None) -> np.ndarray:
    """Occlusion, roughness and metallic from `bake` packed into red, green and blue, as glTF and most engines read them."""
    have = {k: maps[k]['pixels'] for k in ('ao', 'roughness', 'metallic') if k in maps}
    if not have: raise Error("bake.orm packs the maps 'ao', 'roughness' and 'metallic' that bake returned; there is none of them")
    h, w = max((p.shape[:2] for p in have.values()), key=lambda s: s[0] * s[1]); o = np.ones((h, w, 4), 'f4')  # smaller ones are enlarged
    def fit(p): return p if p.shape[:2] == (h, w) else p[np.arange(h) * p.shape[0] // h][:, np.arange(w) * p.shape[1] // w]
    for i, (k, d) in enumerate((('ao', 1.0), ('roughness', 0.5), ('metallic', 0.0))): o[..., i] = fit(have[k])[..., 0] if k in have else d
    a = (np.clip(o, 0, 1) * 255 + 0.5).astype('u1')
    if path: from .render import save; save(path, a)
    return a
