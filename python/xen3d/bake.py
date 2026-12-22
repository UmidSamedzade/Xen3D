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


def bake(scene: Scene, low: Any, high: Iterable[Any] | None = None, maps: Sequence[str] = ('normal', 'ao', 'color'), *, size: int | tuple[int, int] = 1024, folder: str | None = None, prefix: str | None = None, samples: int = 64, margin: int = 16, cage_extrusion: float = 0.02, max_ray_distance: float = 0.0, cage: Any = None, uv_map: str = '', settings: Mapping[str, Mapping[str, Any]] | None = None) -> dict[str, Map]:
    """Bakes `maps` onto `low`, from the `high` objects if given, else from its own material. The scene is not changed.

    Maps: normal, object_normal, ao, color, roughness, metallic, emission, position, combined, shadow, glossy, transmission, uv.
    `cage_extrusion` (metres) lifts the rays' start off the low mesh; `cage` is an object used instead. `settings` changes any of size,
    samples, margin, cage_extrusion and max_ray_distance for one map, e.g. {'ao': {'samples': 256}}. With `folder`, writes
    <prefix>_<map>.png. Raises if the low mesh has no UV map or nothing was hit."""
    out = {}; name = scene._o(low).name
    for kind in maps:
        if kind not in KINDS or kind in ('height', 'curvature'): raise Error(f"map '{kind}' is not one of {', '.join(k for k in KINDS if k not in ('height', 'curvature'))}")
        o = dict(size=size, samples=samples, margin=margin, cage_extrusion=cage_extrusion, max_ray_distance=max_ray_distance); o.update((settings or {}).get(kind, {})); s = scene.copy(); lo = s[name]; hi = [s[scene._o(h).name] for h in high or ()]
        if not len(lo.data.uv_layers): raise Error(f"'{name}' has no UV map to bake on; make one with xen3d.uv.smart or xen3d.uv.unwrap")
        if kind == 'metallic': _as_emission(s, hi or [lo], 'Metallic')
        if kind == 'color': _as_emission(s, hi or [lo], 'Base Color')
        t = 'EMIT' if kind == 'color' else KINDS[kind]; r = s.settings.render.bake; r.use_selected_to_active = bool(hi); r.margin = o['margin']; r.cage_extrusion = o['cage_extrusion']; r.max_ray_distance = o['max_ray_distance']; r.normal_space = 'OBJECT' if kind == 'object_normal' else 'TANGENT'; r.use_cage = cage is not None; s.settings.cycles.samples = o['samples']
        if cage is not None: r.cage_object = s[scene._o(cage).name]
        w, h = o['size'] if isinstance(o['size'], tuple) else (o['size'], o['size']); s.doc.update(); px, hit, st = X.bake(s.doc, t, lo._h, [x._h for x in hi] + [lo._h], w, h, None, uv_map)
        if st[1] == 0: raise Error(f"baking '{kind}' covered nothing: {'the rays hit no high mesh; raise cage_extrusion' if hi else 'the UV map lies outside the unit square'}")
        px = np.asarray(px)[::-1]; m = out[kind] = Map(pixels=px, texels=st[0], covered=st[1], missed=st[2], overlapped=st[3], path=None)
        if folder:
            os.makedirs(folder, exist_ok=True); from .render import save
            c = np.clip(px, 0, 1); c = c if kind in _DATA else np.dstack([np.where(c[..., :3] <= 0.0031308, c[..., :3] * 12.92, 1.055 * np.maximum(c[..., :3], 1e-9) ** (1 / 2.4) - 0.055), c[..., 3]]); c = c.copy(); c[..., 3] = 1; m['path'] = save(os.path.join(folder, f'{prefix or name}_{kind}.png'), (c * 255 + 0.5).astype('u1'))
    return out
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
    one = next(iter(maps.values()))['pixels']; o = np.ones((*one.shape[:2], 4), 'f4')
    for i, (k, d) in enumerate((('ao', 1.0), ('roughness', 0.5), ('metallic', 0.0))): o[..., i] = maps[k]['pixels'][..., 0] if k in maps else d
    a = (np.clip(o, 0, 1) * 255 + 0.5).astype('u1')
    if path: from .render import save; save(path, a)
    return a
