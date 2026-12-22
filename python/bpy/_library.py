"""`bpy.data.libraries`: appending datablocks from another file."""
import os, sys
import _xen3d as X
from . import _state as S
from ._rna import wrap, KINDS, _COLL

_KIND = {v: k for k, v in _COLL.items()}; _KIND['hair_curves'] = 'Curve'


class Names:
    """The lists inside `with bpy.data.libraries.load(...) as (data_from, data_to)`."""
    def __init__(self, d=None): 
        from ._rna import info
        for n, p in info('BlendData')['props'].items():
            if p['t'] == 'COLLECTION': setattr(self, n, _names(d, n) if d else [])
def _names(d, n):
    k = _KIND.get(n)
    if n == 'scenes': return [X.Struct(d, None, ('settings', 'Scene'))._get('name')]
    if not k: return []
    out = [(h, X.Struct(d, h)._get('name')) for h in d.list(k)]
    return [m for h, m in out if k != 'Curve' or (X.Struct(d, h)._get('kind') == 'HAIR') == (n == 'hair_curves')]


class Load:
    def __init__(self, path, link):
        from .path import abspath
        full = os.path.abspath(abspath(path)); self._p = path
        if link: raise X.Error('not supported by Xen3D: linking a library; use link=False to append')
        s = os.path.splitext(full)[0] + '.xen'
        src = s if full.lower().endswith('.blend') and os.path.isfile(s) and (not os.path.isfile(full) or os.path.getmtime(s) >= os.path.getmtime(full)) else full
        if not os.path.isfile(src): raise OSError(f'load: {path} failed to open blend file')
        self._d, notes = X.doc_open(src)
        for n in notes: print(f'xen3d: {os.path.basename(src)}: {n}', file=sys.stderr)
    def __enter__(self): self._from, self._to = Names(self._d), Names(); return self._from, self._to
    def __exit__(self, t, *a):
        if t: return False
        want, where = [], []
        for n in vars(self._to):
            l = list(getattr(self._to, n)); k = _KIND.get(n); setattr(self._to, n, out := [None] * len(l))
            for i, x in enumerate(l):
                h = self._d.find(k, x) if k and isinstance(x, str) else None
                if h is None: print(f"xen3d: library '{os.path.basename(self._p)}' has no {n[:-1]} '{x}'", file=sys.stderr); continue
                want.append(h); where.append((out, i))
        if want:
            for (out, i), h in zip(where, X.append_from(S.doc, self._d, want)): out[i] = wrap(S.doc, h)
        return False


def write(path, blocks):
    from .path import abspath
    d = X.Doc(); X.append_from(d, S.doc, [b._h for b in blocks]); p = abspath(path); X.doc_save(d, p if p.lower().endswith('.xen') else os.path.splitext(p)[0] + '.xen')
