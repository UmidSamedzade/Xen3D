"""Blender's `bmesh`, backed by Xen3D."""
import weakref
import _xen3d as X
from . import types, ops, utils, geometry
from .types import BMesh

_edit = weakref.WeakKeyDictionary()


def new(*, use_operators=True): return BMesh()
def from_edit_mesh(mesh):
    """The mesh being edited. Changes reach it through update_edit_mesh."""
    if not mesh.is_editmode: raise ValueError('The mesh must be in editmode')
    b = _edit.get(mesh)
    if b is None or not b.is_valid or b._stamp != X.mesh_stamp(mesh): b = _edit[mesh] = BMesh(mesh); [b._c.number(d) for d in range(4)]; b._me = mesh; b._stamp = X.mesh_stamp(mesh)
    return b
def update_edit_mesh(mesh, *, loop_triangles=True, destructive=True):
    b = _edit.get(mesh)
    if b is not None and b.is_valid: b.to_mesh(mesh); b._stamp = X.mesh_stamp(mesh)


def _bmesh_op(name, mesh, kw):
    """An operator on a mesh whose elements are given by index."""
    c = X.BMeshCore(mesh); r = c.op(name, {k: (v.tolist() if hasattr(v, 'tolist') else sorted(v) if isinstance(v, (set, frozenset)) else v) for k, v in kw.items()}); m, _ = c.finish(); X.mesh_replace(mesh, m, keep_materials=True); return r
