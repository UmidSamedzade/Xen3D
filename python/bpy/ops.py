"""`bpy.ops`: operators act on the selection, active object and mode kept in _state. They live in _ops/."""
from importlib import import_module as _load
from ._ops.base import _Mod, _VIEW, _impl, _table, _user
from ._ops import FILES as _FILES
for _f in _FILES: _load('bpy._ops.' + _f)


def __getattr__(n):
    if n[:2] == '__' or n[0] == '_': raise AttributeError(n)
    m = globals()[n] = _Mod(n); return m
def __dir__(): return sorted({k.split('.')[0] for k in {**_table(), **_user}})
