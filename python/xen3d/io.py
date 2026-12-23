"""Files in and out of explicit scenes: .obj .ply .stl .gltf .glb .fbx .usd(a/c/z) .abc .3mf in and out, .svg and .vdb in, .dxf out;
.xen and .blend by Scene.open, Scene.save and Scene.save_blend."""
from __future__ import annotations
import os
from typing import Any, Iterable
import _xen3d as X
from . import Error
from .scene import Scene
from . import mesh as _m

_IN = {'.obj': 'obj', '.ply': 'ply', '.stl': 'stl', '.glb': 'gltf', '.gltf': 'gltf', '.fbx': 'fbx', '.usd': 'usd', '.usda': 'usd', '.usdc': 'usd', '.usdz': 'usd', '.abc': 'abc', '.svg': 'svg', '.vdb': 'vdb', '.3mf': '3mf'}
_OUT = {'.obj': 'obj', '.ply': 'ply', '.stl': 'stl', '.fbx': 'fbx', '.glb': 'gltf', '.gltf': 'gltf', '.usd': 'usd', '.usda': 'usd', '.usdc': 'usd', '.usdz': 'usd', '.abc': 'abc', '.3mf': '3mf', '.dxf': 'dxf'}
_NEW = {'usd', 'abc', 'svg', 'vdb', '3mf', 'dxf'}


def load(path: str, scene: Scene | None = None, **options: Any) -> list[Any]:
    """Imports a file into `scene` and returns the list of new objects. For a file as a scene of its own use `Scene.open(path)`.
    Options carry the names of Blender's importers (global_scale, forward_axis ...)."""
    e = os.path.splitext(path)[1].lower()
    if e not in _IN: raise Error(f"'{path}': cannot import '{e}'; use {', '.join(_IN)}; Scene.open reads these and .blend and .xen")
    s = scene or Scene(); r = (X.format_import if _IN[e] in _NEW else X.import_file)(s.doc, _IN[e], os.path.abspath(path), options); s.split = True; s.doc.update(); return [s._w(h) for h in r]
def read_mesh(path: str, **options: Any) -> _m.Mesh: "All geometry of a file as one mesh in world space."; s = Scene(); o = [x for x in load(path, s, **options) if x.type == 'MESH']; return _m.join(s.mesh(x, world=True) for x in o)
def export(what: Scene | _m.Mesh, path: str, objects: Iterable[Any] | None = None, **options: Any) -> str:
    """Writes a scene, some of its objects, or one mesh. Options carry the names of Blender's exporters."""
    e = os.path.splitext(path)[1].lower(); s = what
    if e not in _OUT: raise Error(f"'{path}': cannot export '{e}'; use {', '.join(_OUT)}, or Scene.save for .xen")
    if isinstance(what, X.MeshData): s = Scene(); s.add(what._get_name() or 'Mesh', what)
    s.doc.update(); os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True); (X.format_export if _OUT[e] in _NEW else X.export_file)(s.doc, _OUT[e], os.path.abspath(path), [s._o(o)._h for o in objects] if objects is not None else s.doc.scene_objects(), options); return path
