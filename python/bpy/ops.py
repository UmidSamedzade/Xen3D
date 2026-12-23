"""`bpy.ops`: operators act on the selection, active object and mode kept in _state. They live in _ops/."""
from ._ops.base import _INDEX, _Mod, _VIEW, _impl, _load_all, _table, _user
if not _INDEX: _load_all()


def __getattr__(n):
    if n[:2] == '__' or n[0] == '_': raise AttributeError(n)
    m = globals()[n] = _Mod(n); return m
def __dir__(): return sorted({k.split('.')[0] for k in {**_table(), **_user}})
