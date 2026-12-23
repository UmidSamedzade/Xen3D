"""Files in and out of explicit scenes: .obj .ply .stl .gltf .glb .fbx in, .obj .ply .stl .gltf .glb .fbx out, .xen both ways, .blend in."""
from __future__ import annotations
import os
from typing import Any, Iterable
import _xen3d as X
from . import Error
from .scene import Scene
from . import mesh as _m

_IN = {'.obj': 'obj', '.ply': 'ply', '.stl': 'stl', '.glb': 'gltf', '.gltf': 'gltf', '.fbx': 'fbx'}
_OUT = {'.obj': 'obj', '.ply': 'ply', '.stl': 'stl', '.fbx': 'fbx', '.glb': 'gltf', '.gltf': 'gltf'}


def load(path: str, scene: Scene | None = None, **options: Any) -> list[Any]:
    """Imports a file into `scene` and returns the list of new objects. For a file as a scene of its own use `Scene.open(path)`.
    Options carry the names of Blender's importers (global_scale, forward_axis ...)."""
    e = os.path.splitext(path)[1].lower()
    if e not in _IN: raise Error(f"'{path}': cannot import '{e}'; use {', '.join(_IN)}; Scene.open reads these and .blend and .xen")
    s = scene or Scene(); r = X.import_file(s.doc, _IN[e], os.path.abspath(path), options); s.split = True; s.doc.update(); return [s._w(h) for h in r]
def read_mesh(path: str, **options: Any) -> _m.Mesh: "All geometry of a file as one mesh in world space."; s = Scene(); o = [x for x in load(path, s, **options) if x.type == 'MESH']; return _m.join(s.mesh(x, world=True) for x in o)
def export(what: Scene | _m.Mesh, path: str, objects: Iterable[Any] | None = None, **options: Any) -> str:
    """Writes what the scene shows, some of its objects, or one mesh: modifiers are applied, hidden objects left out (those named in `objects` are written, hidden
    or not), the copies of collection instances are objects. In .glb and .fbx skeletons, weights, shape keys and every clip go along. What a format
    cannot hold comes as a warning. Options carry the names of Blender's exporters; .glb: export_apply=False writes meshes without their modifiers."""
    e = os.path.splitext(path)[1].lower(); s = what
    if e not in _OUT: raise Error(f"'{path}': cannot export '{e}'; use {', '.join(_OUT)}, or Scene.save for .xen")
    if isinstance(what, X.MeshData): s = Scene(X.Doc()); s.add(what._get_name() or 'Mesh', what)
    if isinstance(objects, str): objects = [objects]
    for k in ('use_visible', 'use_renderable'): options.pop(k, None)  # hidden objects stay out by themselves
    s.doc.update(); os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True); X.export_file(s.doc, _OUT[e], os.path.abspath(path), [s._o(o)._h for o in objects] if objects is not None else None, {**options, 'seen': True}); return path
