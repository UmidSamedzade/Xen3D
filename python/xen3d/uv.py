"""UV maps: unwrap, pack, measure. Meshes in, new meshes out."""
from __future__ import annotations
import json, math
from typing import Any, Sequence
from _xen3d_lazy import np
import _xen3d as X
from . import Error
from . import mesh as _m


def _do(mesh, op, faces=None, **k):
    o = _m.copy(mesh)
    if not X.mesh_uvs(o)[0]: X.default_uv(o, 'UVMap')
    if faces is not None: f = np.asarray(faces); a = np.zeros(X.mesh_counts(o)[2], bool); a[f] = True; faces = a
    X.uv_op(o, op, faces, k); return o
def smart(mesh: _m.Mesh, angle: float = 66.0, margin: float = 0.002) -> _m.Mesh: "Charts by face direction, packed: quick, for hard surfaces without seams. `margin` is the gap between charts as a fraction of the square's side, as in `pack`."; return pack(_do(mesh, 'smart_project', angle_limit=math.radians(angle), island_margin=margin), margin)
def unwrap(mesh: _m.Mesh, method: str = 'ANGLE_BASED', margin: float = 0.002, auto_seams: bool = True) -> _m.Mesh:
    """Unfolds along the seams (mark them with `mesh.name_edges(m, 'seam', edges)`). Methods: ANGLE_BASED, CONFORMAL, MINIMUM_STRETCH.
    `margin` is the gap between islands as in `pack`. With `auto_seams` islands that cannot lie flat are cut. `unwrap_report` also tells which islands still overlap."""
    o, r = unwrap_report(mesh, method, margin, auto_seams)
    if r['collapsed_faces'] or r['stretch'] > 1.35:
        import warnings; warnings.warn(f"uv.unwrap: {r['collapsed_faces']} faces have no area" if r['collapsed_faces'] else f"uv.unwrap: the map is stretched ({r['stretch']:.2f}, 1 is none): the shape does not lie flat along its seams; mark more with mesh.name_edges(m, 'seam', edges), or use uv.smart", stacklevel=2)
    return o
def unwrap_report(mesh: _m.Mesh, method: str = 'ANGLE_BASED', margin: float = 0.002, auto_seams: bool = True) -> tuple[_m.Mesh, dict[str, Any]]:
    """As `unwrap`, with islands, auto_cut, cut_edges, problem_islands, flipped_faces, collapsed_faces and stretch (1: none). Where ANGLE_BASED folds faces flat CONFORMAL is tried, and used if it does better (`method`)."""
    o = _m.copy(mesh)
    if not X.mesh_uvs(o)[0]: X.default_uv(o, 'UVMap')
    def run(o, how): r = json.loads(X.uv_op(o, 'unwrap', None, dict(method=how, margin=margin, auto_seams=auto_seams))); o = pack(o, margin); s = stats(o, 256); r.update(method=how, collapsed_faces=s['collapsed_faces'], stretch=s['l2_stretch']); return o, r
    a = run(_m.copy(o), method)
    if a[1]['collapsed_faces'] and method == 'ANGLE_BASED' and (b := run(o, 'CONFORMAL'))[1]['collapsed_faces'] < a[1]['collapsed_faces']: return b
    return a
def project(mesh: _m.Mesh, shape: str = 'cube', *, size: float = 1.0, matrix: Any = None, fit: bool = False) -> _m.Mesh:
    """Projects from a 'cube' (`size` metres to one UV unit), 'cylinder' or 'sphere' about Z; `matrix` moves the mesh into the projector's space, `fit` scales the result into the unit square."""
    if shape not in ('cube', 'cylinder', 'sphere'): raise Error(f"projection '{shape}' is not one of cube, cylinder, sphere")
    return _do(mesh, shape, cube_size=size, scale_to_bounds=fit, blender_compatible=False, **({'matrix': np.asarray(matrix, 'f8').tolist()} if matrix is not None else {}))
def pack(mesh: _m.Mesh, margin: float = 0.002, rotate: bool = True, scale: bool = True, quality: str = 'BALANCED') -> _m.Mesh: "Islands arranged in the unit square; `margin` is a fraction of its side; quality FAST, BALANCED or BEST."; return _do(mesh, 'pack', margin=margin, rotate=rotate, scale=scale, margin_method='FRACTION', quality=quality)
def even(mesh: _m.Mesh) -> _m.Mesh: "Islands scaled to the same density."; return _do(mesh, 'average')
def islands(mesh: _m.Mesh) -> list[list[int]]: "Faces of each island."; return X.uv_islands(mesh)
def stats(mesh: _m.Mesh, resolution: int = 1024) -> dict[str, Any]:
    """Coverage, overlap, flipped and collapsed faces, texel density and stretch of the active map, for a texture of `resolution` pixels."""
    return json.loads(X.uv_stats(mesh, resolution))
