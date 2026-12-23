"""What a view layer asks a render for beyond the picture: AOVs and light groups; and which objects a lamp lights."""
from _xen3d_lazy import json
from ._rna import *
from ._rna import X, bpy_prop_collection


class _Named:
    """An entry of a list the view layer keeps."""
    def __init__(self, c, i): self._c, self._i = c, i
    def _row(self): return self._c._rows()[self._i]
    def _put(self, k, v): r = self._c._rows(); r[self._i][k] = v; self._c._save(r)
    @property
    def name(self): return self._row()[0]
    @name.setter
    def name(self, v):
        n = [r[0] for i, r in enumerate(self._c._rows()) if i != self._i]; b, k = v, 1
        while v in n: v = f'{b}.{k:03d}'; k += 1
        self._put(0, v)
    def __eq__(self, o): return type(o) is type(self) and o._i == self._i
    __hash__ = None
    def __repr__(self): return f'<bpy_struct, {type(self).__name__}("{self.name}")>'
class AOV(_Named):
    is_valid = property(lambda self: bool(self.name) and '.' not in self.name)
    @property
    def type(self): return self._row()[1]
    @type.setter
    def type(self, v):
        if v not in ('COLOR', 'VALUE'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'COLOR\', \'VALUE\')')
        self._put(1, v)
class Lightgroup(_Named): pass


class _List(bpy_prop_collection):
    def __init__(self, layer): self._l = layer
    def _rows(self): return json.loads(self._l._get(self._key) or '[]')
    def _save(self, rows): self._l._set(self._key, json.dumps(rows))
    def _items(self): return [self._item(self, i) for i in range(len(self._rows()))]
    def add(self, name=''): r = self._rows(); self._save(r + [['', 'COLOR'][:self._wide]]); a = self[len(r)]; a.name = name or self._first; return a
    def remove(self, item): r = self._rows(); del r[item._i]; self._save(r)
class AOVs(_List): _what, _key, _wide, _item, _first = 'AOVs', '_xen:aovs', 2, AOV, 'AOV'
class Lightgroups(_List): _what, _key, _wide, _item, _first = 'Lightgroups', '_xen:lightgroups', 1, Lightgroup, 'Lightgroup'


class Linking:
    """`link_state` of an object or collection in a collection used for light linking."""
    def __init__(self, c, name): self._c, self._n = c, name
    def _out(self): return json.loads(self._c._custom_get('_xen:link_exclude') or '[]')
    @property
    def link_state(self): return 'EXCLUDE' if self._n in self._out() else 'INCLUDE'
    @link_state.setter
    def link_state(self, v):
        if v not in ('INCLUDE', 'EXCLUDE'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'INCLUDE\', \'EXCLUDE\')')
        self._c._custom_set('_xen:link_exclude', json.dumps([x for x in self._out() if x != self._n] + [self._n] * (v == 'EXCLUDE')))
class Member:
    def __init__(self, c, name): self.light_linking = Linking(c, name)
class Members(bpy_prop_collection):
    def __init__(self, c, of): self._c, self._of, self._what = c, of, 'collection_' + of
    def _names(self): return [x.name for x in getattr(self._c, self._of)]
    def _items(self): return [Member(self._c, n) for n in self._names()]
