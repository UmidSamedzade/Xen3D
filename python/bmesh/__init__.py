"""Blender's `bmesh`, backed by Xen3D."""
import _xen3d as X
from . import types, ops, utils, geometry
from .types import BMesh

_edit = {}  # mesh handle -> BMesh


def new(*, use_operators=True): return BMesh()
def _live(mesh):
    """The BMesh handed out for the mesh in edit mode, if a script has one."""
    b = _edit.get(mesh._h); return b if b is not None and b.is_valid and b._me is not None and b._me._h == mesh._h else None
def from_edit_mesh(mesh):
    """The mesh being edited. Changes reach operators at once and the mesh's own data through update_edit_mesh or on leaving edit mode."""
    if not mesh.is_editmode: raise ValueError('The mesh must be in editmode')
    b = _live(mesh)
    if b is None: b = _edit[mesh._h] = BMesh(mesh); [b._c.number(d) for d in range(4)]; b._me = mesh; b._snap = X.MeshData._of(mesh); b._rev = b._c.rev
    elif not X.mesh_is(mesh, b._snap): _pull(b, None)
    return b
def update_edit_mesh(mesh, *, loop_triangles=True, destructive=True):
    b = _live(mesh); b is not None and _push(b)
def _push(b):
    """What the script changed goes into the mesh."""
    if b._c.rev != b._rev: b.to_mesh(b._me); b._snap = X.MeshData._of(b._me); b._rev = b._c.rev
def _pull(b, maps):
    """The mesh was changed from outside: the BMesh follows, and its elements with it where `maps` tells how."""
    m = b._me; b._groups = bool(X.group_names(m)); old = [b._c.slots(d) for d in range(3)]; b._c = X.BMeshCore(m); [b._c.number(d) for d in range(4)]
    b._moved(maps if maps is not None else [range(n) for n in old] if old == list(X.mesh_counts(m)[:3]) else [[0xffffffff] * n for n in old]); b._snap = X.MeshData._of(m); b._rev = b._c.rev; b.select_history.validate()
def _before(mesh):
    """Called before an operator changes the mesh in edit mode."""
    b = _live(mesh)
    if b is None: return None
    _push(b); return b
def _after(b, marks):
    if marks is not None: b._moved(None); _pull(b, X.mesh_marks(b._me, marks))
    elif not X.mesh_is(b._me, b._snap): _pull(b, None)
def _leave(mesh):
    """Edit mode ends: the script's BMesh is written back and freed."""
    b = _live(mesh)
    if b is not None: _push(b); b.free()
    _edit.pop(mesh._h, None)


def _bmesh_op(name, mesh, kw):
    """An operator on a mesh whose elements are given by index."""
    c = X.BMeshCore(mesh); r = c.op(name, {k: (v if k in ('verts', 'edges', 'faces', 'target') and hasattr(v, 'dtype') else v.tolist() if hasattr(v, 'tolist') else sorted(v) if isinstance(v, (set, frozenset)) else v) for k, v in kw.items()}); m, _ = c.finish(); X.mesh_replace(mesh, m, keep_materials=True); return r
