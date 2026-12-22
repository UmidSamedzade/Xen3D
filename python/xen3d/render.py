"""Pictures. `preview` and what builds on it (contact sheets, rulers, before/after) rasterise in milliseconds; `render` path traces.

Pictures are numpy arrays, height x width x 4 bytes, first row at the top; pass `path` to write them too."""
from __future__ import annotations
import os
from typing import Any, Iterable, Mapping, Sequence, Union
from _xen3d_lazy import np
import _xen3d as X
from . import Error
from . import mesh as _m
from .scene import Scene, look_at

View = Union[str, tuple, Mapping[str, Any]]
AXES = ('front', 'back', 'right', 'left', 'top', 'bottom')
SHEET = ('hero', 'front', 'right', 'back', 'top', 'low')
_ORBITS = {'hero': (-35, 25), 'hero2': (145, 25), 'low': (-35, -20), 'iso': (45, 35.264)}


def _view(s, v):
    if isinstance(v, Mapping): return dict(v)
    if isinstance(v, tuple): return {'azimuth': float(v[0]), 'elevation': float(v[1])}
    if v in AXES: return {'axis': v}
    if v in _ORBITS: a, e = _ORBITS[v]; return {'azimuth': float(a), 'elevation': float(e), 'ortho': v == 'iso'}
    if v == 'camera': return {}
    o = s.objects.get(v)
    if o is None or o.type != 'CAMERA': raise Error(f"view '{v}' is not a camera of the scene nor one of: camera, {', '.join((*AXES, *_ORBITS))}, (azimuth, elevation) or a dict")
    return {'camera': o._h}
def _as_scene(x):
    if isinstance(x, Scene): return x
    if isinstance(x, X.MeshData): s = Scene(); s.add(x._get_name() or 'Mesh', x); return s
    raise Error(f'expected a Scene or a mesh, not {type(x).__name__}')
def save(path: str, picture: np.ndarray, quality: int = 90) -> str:
    "Writes a picture by its file ending: png, jpg, webp, tga, bmp or tif."
    k = {'.png': 'PNG', '.jpg': 'JPEG', '.jpeg': 'JPEG', '.webp': 'WEBP', '.tga': 'TARGA', '.bmp': 'BMP', '.tif': 'TIFF', '.tiff': 'TIFF'}; e = os.path.splitext(path)[1].lower()
    if e not in k: raise Error(f"'{path}': cannot write '{e}' pictures; use {', '.join(k)}")
    d = os.path.dirname(os.path.abspath(path)); os.makedirs(d, exist_ok=True); a = np.asarray(picture, 'u1'); a = np.dstack([a, np.full(a.shape[:2], 255, 'u1')]) if a.shape[2] == 3 else a; X.write_picture(os.path.abspath(path), np.ascontiguousarray(a[::-1]), k[e], 'RGB' if e in ('.jpg', '.jpeg') or (a[..., 3] == 255).all() else 'RGBA', quality); return path


def preview(scene: Scene | _m.Mesh, views: Sequence[View] = ('hero',), *, size: tuple[int, int] = (1280, 960), style: str = 'material', overlays: Sequence[str] = (), only: Iterable[Any] = (), frame: Iterable[Any] = (), zoom: float = 1.0, **options: Any) -> list[np.ndarray]:
    """One raster picture a view. Views: front back right left top bottom (orthographic), hero hero2 low iso, 'camera', a camera's name,
    (azimuth, elevation) in degrees, or {'matrix': 4 x 4, 'size': degrees}. Styles: material solid clay metal zebra wire normals orientation uv
    albedo id material_id depth. Overlays: wire sharp seam open axes grid ruler bounds names. `only` draws just these objects, `frame` fills the
    picture with these. Options: supersample cavity outline xray background line_width show_hidden bounds."""
    s = _as_scene(scene); s.doc.update(); h = lambda l: [s._o(o)._h for o in l]; r = X.preview(s.doc, [_view(s, v) for v in views], dict(width=size[0], height=size[1], style=style, overlays=list(overlays), only=h(only), frame=h(frame), zoom=float(zoom), **options)); return [a[::-1] for a in r]
def sheet(pictures: Sequence[np.ndarray], columns: int = 3, gap: int = 4, path: str | None = None) -> np.ndarray:
    "Pictures of one size side by side."
    p = list(pictures); h, w = p[0].shape[:2]; c = min(columns, len(p)); r = -(-len(p) // c); o = np.full((r * h + (r - 1) * gap, c * w + (c - 1) * gap, 4), 255, 'u1')
    for i, a in enumerate(p): y, x = i // c * (h + gap), i % c * (w + gap); o[y:y + h, x:x + w] = a
    if path: save(path, o)
    return o
def contact_sheet(scene: Scene | _m.Mesh, path: str | None = None, *, views: Sequence[View] = SHEET, size: tuple[int, int] = (640, 480), columns: int = 3, style: str = 'material', **options: Any) -> np.ndarray: "Several views on one picture."; return sheet(preview(scene, views, size=size, style=style, **options), columns, path=path)
def ruler(scene: Scene | _m.Mesh, view: str = 'front', path: str | None = None, *, size: tuple[int, int] = (1600, 1200), style: str = 'solid', **options: Any) -> np.ndarray:
    "Orthographic picture with a scale along its edges and the box's dimensions."
    a = preview(scene, [view], size=size, style=style, overlays=('ruler', 'grid', 'bounds'), **options)[0]
    if path: save(path, a)
    return a
def clay(scene: Scene | _m.Mesh, views: Sequence[View] = ('hero',), **options: Any) -> list[np.ndarray]: "Shape only: one clay look on everything."; return preview(scene, views, style='clay', **options)
def compare(before: Scene | _m.Mesh, after: Scene | _m.Mesh, path: str | None = None, *, views: Sequence[View] = ('hero', 'front'), size: tuple[int, int] = (800, 600), **options: Any) -> np.ndarray:
    "Before on the left, after on the right, a row a view, framed the same."
    a, b = _as_scene(before), _as_scene(after); (l1, h1), (l2, h2) = a.bounds(), b.bounds(); box = [np.minimum(l1, l2).tolist(), np.maximum(h1, h2).tolist()]; p, q = preview(a, views, size=size, bounds=box, **options), preview(b, views, size=size, bounds=box, **options); return sheet([x for y in zip(p, q) for x in y], 2, path=path)
def difference(a: np.ndarray, b: np.ndarray) -> dict[str, float]: "Mean and largest difference of two pictures (0 to 255) and the changed part."; d = np.abs(np.asarray(a, 'i2')[..., :3] - np.asarray(b, 'i2')[..., :3]); return {'mean': float(d.mean()), 'max': float(d.max()), 'changed': float((d.max(2) > 2).mean())}


def studio(scene: Scene, *, exposure: float = 1.0, floor: bool = True, background: float = 0.05) -> Scene:
    """A copy of the scene with studio lighting fitted to its size: key, fill and rim area lamps, a soft world and a floor."""
    s = scene.copy(); lo, hi = s.bounds(); c = (lo + hi) / 2; r = max(float(np.linalg.norm(hi - lo)) / 2, 1e-6)
    for n, d, w, z in (('Key', (-1.0, -1.2, 1.3), 90, 1.2), ('Fill', (1.6, -0.9, 0.5), 25, 2.0), ('Rim', (0.6, 1.6, 1.2), 70, 1.0)): v = np.array(d); p = c + v / np.linalg.norm(v) * r * 4; s.light('Studio ' + n, 'AREA', power=w * r * r * exposure, location=p, target=c, size=z * r)
    w = s._w(s.doc.create('World', 'Studio', '')); w.use_nodes = True; b = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND'); b.inputs['Color'].default_value = (background,) * 3 + (1.0,); s.settings.world = w
    if floor: from .scene import Material; s.add('Studio Floor', _m.transform(_m.plane(r * 40), move=(c[0], c[1], lo[2])), materials=[Material('Studio Floor', 0.18, roughness=0.6)])
    return s
def render(scene: Scene | _m.Mesh, views: Sequence[View] = ('hero',), *, size: tuple[int, int] = (1280, 960), samples: int = 128, lighting: str = 'studio', path: str | None = None, lens: float = 50.0, device: str = 'auto') -> list[np.ndarray]:
    """Path-traced pictures, one a view, on the 'gpu', the 'cpu', or whichever is there ('auto'). `lighting` 'studio' adds the ready-made lamps (`studio`), 'scene' uses only the scene's own.
    With `path`, 'x.png' becomes x.png for one view and x_<view>.png for several."""
    src = _as_scene(scene); lo, hi = src.bounds()
    if lighting not in ('studio', 'scene'): raise Error(f"lighting '{lighting}' is not one of studio, scene")
    s = studio(src) if lighting == 'studio' else src.copy(); c = (lo + hi) / 2; r = float(np.linalg.norm(hi - lo)) / 2; out = []
    axis = {'front': (0, -1, 0), 'back': (0, 1, 0), 'right': (1, 0, 0), 'left': (-1, 0, 0), 'top': (0, 0, 1), 'bottom': (0, 0, -1)}
    for i, v in enumerate(views):
        q = _view(s, v); asp = size[0] / size[1]
        if 'camera' in q: s.settings.camera = s._w(q['camera'])
        elif 'axis' in q:
            d = np.array(axis[q['axis']], 'f8'); m = look_at(c + d * r * 3, c); e = np.abs(m[:3, :2].T) @ (hi - lo); s.camera('View', location=c + d * r * 3, target=c, ortho=float(max(e[0], e[1] * asp) * 1.1) if asp >= 1 else float(max(e[1], e[0] / asp) * 1.1))
        elif 'azimuth' in q:
            a, el = np.radians([q['azimuth'], q['elevation']]); d = np.array([np.sin(a) * np.cos(el), -np.cos(a) * np.cos(el), np.sin(el)]); half = np.arctan(18 / lens / max(asp, 1 / asp)); k = r / np.sin(half) * 1.02; s.camera('View', location=c + d * k, target=c, lens=lens)
        elif 'matrix' in q: o = s.camera('View', lens=lens); from mathutils import Matrix; o.matrix_world = Matrix(np.asarray(q['matrix'], 'f8').tolist())
        elif s.settings.camera is None: raise Error('the scene has no active camera; add one with Scene.camera or choose another view')
        cam = s.settings.camera.data; r > 0 and setattr(cam, 'clip_start', min(cam.clip_start, r * 0.01)); s.doc.update(); _, px = X.render(s.doc, samples, size[0], size[1], device != 'cpu'); a = np.asarray(px)[::-1]; out.append(a)
        if path: b, e = os.path.splitext(path); save(path if len(views) == 1 else f"{b}_{v if isinstance(v, str) else i}{e}", a)
    return out
