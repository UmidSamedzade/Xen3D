"""The one open document behind `bpy`: open, save, reset, undo snapshots, running code.

Everything here changes process-wide state; the rest of `xen3d` does not. Not for use from several threads at once.
After open, reset, from_bytes and restore, `bpy` objects fetched earlier are invalid: look them up again by name.
"""
import os


def _b(): import bpy; return bpy


def open(path):
    """Opens a .blend or .xen file. A .xen beside the .blend that is at least as new is preferred."""
    from bpy import _files; _b(); _files.open_file(os.fspath(path))


def save(path=None):
    """Writes the document and returns the path of the .xen written. x.blend writes x.xen beside it; a .blend itself is never touched (see save_blend)."""
    b = _b(); from bpy import _files; return _files.save_file(os.fspath(path) if path is not None else b.data.filepath)


def save_blend(path, overwrite=False, compress=False):
    """Writes the document as a real .blend for Blender 5.2, without needing Blender, and returns its path. A .blend that is there stays unless
    overwrite=True. What a .blend cannot hold is named on stderr. Relative "//" paths are turned to fit the new folder."""
    _b(); from bpy import _files; return _files.save_blend(os.fspath(path), overwrite, compress)


def reset(empty=True):
    """Starts over: with nothing, or with Blender's default cube, light and camera (empty=False)."""
    _b(); from bpy import _files; _files.reset(empty)


def to_bytes():
    """The document as the bytes of a .xen file."""
    import _xen3d as X; from bpy import _state as S; S.save_state(); return bytes(X.doc_to_bytes(S.doc))


def from_bytes(data):
    """Replaces the document with one from `to_bytes`."""
    import _xen3d as X; from bpy import _files, _state as S; _files._swap(X.doc_from_bytes(bytes(data)), S.shown_path); S.load_state(); S.touch()


class Snapshot:
    """A document kept in memory. Meshes and pixels are shared with the live one until either changes."""
    def __init__(self, doc, path): self._doc, self._path = doc, path


def snapshot():
    """Keeps the present state, cheaply, for `restore`."""
    _b(); from bpy import _state as S; S.save_state(); return Snapshot(S.doc.snapshot(), S.shown_path)


def restore(snap):
    """Goes back to a snapshot; it can be restored again later."""
    from bpy import _files, _state as S; _files._swap(snap._doc.snapshot(), snap._path); S.load_state(); S.touch()


def run(code, namespace=None, filename='<xen>'):
    """Executes Python source in `namespace` (kept between calls if you pass the same dict) and returns the namespace. Exceptions propagate."""
    b = _b(); ns = namespace if namespace is not None else {}
    ns.setdefault('__name__', '__main__'); ns.setdefault('bpy', b); exec(compile(code, filename, 'exec'), ns); return ns


_READ = {'.obj': 'wm.obj_import', '.ply': 'wm.ply_import', '.stl': 'wm.stl_import', '.glb': 'import_scene.gltf', '.gltf': 'import_scene.gltf', '.fbx': 'import_scene.fbx'}
_WRITE = {'.obj': 'obj', '.ply': 'ply', '.stl': 'stl', '.fbx': 'fbx', '.glb': 'gltf', '.gltf': 'gltf'}


def import_file(path, **opts):
    """Adds the contents of an .obj, .ply, .stl, .glb, .gltf or .fbx file; returns the new objects' names. Options are the Blender operator's."""
    b = _b(); p = os.path.abspath(os.fspath(path)); e = os.path.splitext(p)[1].lower()
    if e not in _READ: raise ValueError(f'cannot import {e or "a file without extension"}; known: {", ".join(_READ)}')
    m, n = _READ[e].split('.'); getattr(getattr(b.ops, m), n)(filepath=p, **opts); return [o.name for o in b.context.selected_objects]


def export_file(path, objects=None, **opts):
    """Writes the named objects (all when None) to .obj, .ply, .stl, .gltf, .glb or .fbx. Options are the Blender operator's."""
    import _xen3d as X; b = _b(); from bpy import _state as S; p = os.path.abspath(os.fspath(path)); e = os.path.splitext(p)[1].lower()
    if e not in _WRITE: raise ValueError(f'cannot export {e or "a file without extension"}; known: {", ".join(_WRITE)}')
    os.makedirs(os.path.dirname(p), exist_ok=True); o = b.data.objects if objects is None else [b.data.objects[x] if isinstance(x, str) else x for x in objects]
    X.export_file(S.doc, _WRITE[e], p, [x._h for x in o], opts); return p
