"""What every operator file uses: `op` registers an implementation, `_Op` checks the call and runs it."""
import math, os, sys, time
from _xen3d_lazy import json
import _xen3d as X
from _xen3d_lazy import np
from mathutils import Matrix, Vector, Euler
from .. import _state as S
from .._rna import wrap, cls, nearest
from importlib import import_module
from . import FILES as _FILES
try: from ._index import INDEX as _INDEX
except ImportError: _INDEX = {}

_ARGS = None
_user = {}     # operators scripts registered
class _Impl(dict):
    """Implementations by operator name. A file is imported when one of its operators is first asked for: `_index.py`, written by
    python/dev/index_ops.py, says which files have a hand in each. Without the index every file is imported at once."""
    def __setitem__(self, n, f):
        """The last file of FILES that has the operator wins, whichever is imported first; it counts once all of them are there."""
        m = f.__module__.rpartition('.')[2]; k = _FILES.index(m) if m in _FILES else len(_FILES)
        if _best.get(n, (-1,))[0] <= k: _best[n] = k, f
        if all('bpy._ops.' + x in sys.modules for x in _INDEX.get(n, ()) if x in _FILES): dict.__setitem__(self, n, _best[n][1])
    def __missing__(self, n):
        for f in _INDEX.get(n, ()):
            if f in _FILES: import_module('bpy._ops.' + f)
        if n not in _best: raise KeyError(n)
        f = _best[n][1]; dict.__setitem__(self, n, f); return f
    def get(self, n, d=None):
        try: return self[n]
        except KeyError: return d
    def __contains__(self, n): return dict.__contains__(self, n) or any(f in _FILES for f in _INDEX.get(n, ()))
_best = {}; _impl = _Impl()
def _load_all():
    for f in _FILES: import_module('bpy._ops.' + f)
DONE, NO = {'FINISHED'}, {'CANCELLED'}


def _table():
    global _ARGS
    if _ARGS is None:
        with open(os.path.join(os.path.dirname(os.path.dirname(__file__)), '_operators.json'), 'rb') as f: _ARGS = X.json(f.read())
    return _ARGS


def op(name, mode=None):
    """Registers an implementation; `mode` names what must be active for the operator's poll to pass."""
    def deco(f): f._mode = mode; _impl[name] = f; return f
    return deco


_LATER = {'export_scene.obj': 'wm.obj_export', 'import_scene.obj': 'wm.obj_import', 'export_mesh.stl': 'wm.stl_export', 'import_mesh.stl': 'wm.stl_import', 'export_mesh.ply': 'wm.ply_export', 'import_mesh.ply': 'wm.ply_import'}
class _Op:
    def __init__(self, name): self._n = name
    def idname(self): a, b = self._n.split('.'); return f'{a.upper()}_OT_{b}'
    def idname_py(self): return self._n
    def __repr__(self): return f"<function bpy.ops.{self._n} at 0x{id(self):x}>"
    def poll(self, *a):
        f = _impl.get(self._n); u = _user.get(self._n)
        return bool(u.poll(_ctx())) if u else f is not None and _poll(f) is None
    def get_rna_type(self): from .._rna import RnaInfo; return RnaInfo(self.idname())
    def __call__(self, *a, **kw):
        if a and not (len(a) <= 2 and all(isinstance(x, (str, bool)) for x in a)): raise ValueError('1-2 positional args execution context is supported')
        u = _user.get(self._n)
        if u: return _run_user(self._n, u, kw, a)
        args = _table().get(self._n)
        if args is None and self._n not in _impl: raise AttributeError(f'Calling operator "bpy.ops.{self._n}" error, could not be found{f'; its successor is bpy.ops.{_LATER[self._n]}' if self._n in _LATER else nearest(self._n, _table())}')
        kw = _check(self._n, args or {}, kw); f = _impl.get(self._n)
        if f is None:
            if self._n.split('.')[0] in _VIEW: return NO  # only changes what a window shows
            raise RuntimeError(f'bpy.ops.{self._n}() is not part of Xen3D Lite, which has everything but physics' if X.LITE and self._n in _INDEX else f'not supported by Xen3D: bpy.ops.{self._n}()')
        why = _poll(f)
        if why: raise RuntimeError(f'Operator bpy.ops.{self._n}.poll() failed, {why}')
        S.fresh()
        from .mesh import _edited
        if f._mode == 'EDIT_MESH' and self._n[:3] != 'uv.' and len(l := _edited()) > 1:  # every mesh being edited, one after the other
            keep = S.active; r = NO
            try:
                for o in l: S.active = o._h; q = _in_edit(f, kw) or DONE; r = q if q != NO else r
            finally: S.active = keep
        else: r = _in_edit(f, kw) or DONE
        S.fresh(); return r
def _in_edit(f, kw):
    """Runs an operator; a BMesh that a script holds of the mesh in edit mode is written back before and follows after."""
    b = sys.modules.get('bmesh'); o = _active() if b and b._edit and S.mode == 'EDIT' else None; b = o and o.type == 'MESH' and b._before(o.data)
    if not b: return f(**kw)
    from bmesh import _after
    m = b._me; n = X.mesh_counts(m)[:3]; X.mesh_mark(m)
    try: return f(**kw)
    finally:
        if b.is_valid: _after(b, n)
        elif m._alive(): X.mesh_marks(m, n)
_VIEW = {'view3d', 'screen', 'workspace', 'outliner', 'view2d', 'buttons', 'info', 'console', 'preferences', 'ed', 'dopesheet', 'space_data', 'extensions', 'script', 'ui', 'geometry'}


def _poll(f):
    m = f._mode; o = _active()
    if m is None: return None
    if m == 'OBJECT': return None if S.mode == 'OBJECT' else 'context is incorrect (object mode is needed)'
    if m == 'SOME': return None  # anything selected: objects, or parts of what is edited
    if o is None: return 'context is incorrect (no active object)'
    if m == 'ACTIVE': return None
    if m == 'EDIT_MESH': return None if S.mode == 'EDIT' and o.type == 'MESH' else 'context is incorrect (a mesh in edit mode is needed)'
    if m == 'EDIT_CURVE': return None if S.mode == 'EDIT' and o.type in ('CURVE', 'SURFACE') else 'context is incorrect (a curve in edit mode is needed)'
    if m == 'POSE': return None if S.mode == 'POSE' else 'context is incorrect (pose mode is needed)'
    if m == 'EDIT_ARM': return None if S.mode == 'EDIT' and o.type == 'ARMATURE' else 'context is incorrect (an armature in edit mode is needed)'


def _check(name, args, kw):
    """Unknown names and enum values are errors, numbers become what the operator expects. Only given values are passed on."""
    pre = 'Converting py args to operator properties:'; out = {}
    for k, v in kw.items():
        d = args.get(k)
        if d is None: raise TypeError(f'{pre}: keyword "{k}" unrecognized{nearest(k, args)}')
        t = d['type']; items = d.get('items')
        if t == 'ENUM':
            for x in (v if isinstance(v, (set, frozenset, list, tuple)) else [v]):
                if items and x not in items: raise TypeError(f'{pre} enum "{x}" not found in {tuple(items)}')
        elif t == 'INT' and isinstance(v, float): raise TypeError(f'{pre} {name.upper().replace(".", "_OT_")}.{k} expected an int type, not float')
        elif t in ('INT', 'FLOAT') and isinstance(v, str): raise TypeError(f'{pre} {name.upper().replace(".", "_OT_")}.{k} expected a {t.lower()} type, not str')
        elif t == 'STRING' and not isinstance(v, str):
            if not hasattr(v, '__fspath__'): raise TypeError(f'{pre} {name.upper().replace(".", "_OT_")}.{k} expected a string type, not {type(v).__name__}')
            v = os.fspath(v)
        elif t == 'BOOLEAN' and not hasattr(v, '__len__'): v = bool(v)
        out[k] = v
    return out


def _run_user(name, c, kw, a):
    ctx = _ctx()
    if not c.poll(ctx): raise RuntimeError(f'Operator bpy.ops.{name}.poll() failed, context is incorrect')
    s = c.__new__(c); c.__init__(s) if c.__init__ is not object.__init__ else None
    if '_values' not in s.__dict__: s.__dict__['_values'] = {}; s.__dict__['_said'] = []
    for k, v in kw.items():
        if not hasattr(c, k): raise TypeError(f'Converting py args to operator properties:: keyword "{k}" unrecognized')
        setattr(s, k, v)
    r = s.invoke(ctx, None) if a and str(a[0]).startswith('INVOKE') and hasattr(s, 'invoke') else s.execute(ctx)
    e = [m for t, m in s._said if t & {'ERROR', 'ERROR_INVALID_INPUT'}]
    if e: raise RuntimeError('Error: ' + '\n'.join(e))
    S.touch(); return r


class _Mod:
    def __init__(self, n): self._n = n
    def __getattr__(self, n):
        if n[:2] == '__': raise AttributeError(n)
        o = self.__dict__[n] = _Op(f'{self._n}.{n}'); return o
    def __dir__(self): return [k.split('.')[1] for k in {**_table(), **_user} if k.startswith(self._n + '.')]


def _ctx(): from .._scene import context; return context
def _active(): return wrap(S.doc, S.active) if S.active is not None and X.Struct(S.doc, S.active)._alive() else None
def _sel(): from .._scene import selected; return selected()
def _data(): from .._blenddata import data; return data
def _new_object(name, data, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), **_):
    """Links a new object to the active collection, selects only it and makes it active."""
    from .._scene import active_collection
    o = _data().objects.new(name, data); active_collection().objects.link(o); o.location = location; o.rotation_euler = rotation
    o.scale = [1.0 if x == 0 else x for x in scale]; S.selected.clear(); S.selected[o._h] = True; S.active = o._h; S.touch(); return o
def _drop(x): from .._blenddata import drop; drop(x)
__all__ = [n for n in dir() if n[:2] != '__']
