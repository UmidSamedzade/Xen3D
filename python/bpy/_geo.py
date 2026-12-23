"""Geometry nodes: items of zones, switches and bundles, group interfaces, the modifier's inputs, and evaluated geometry."""
from _xen3d_lazy import re
import _xen3d as X
from mathutils import Vector, Matrix, Quaternion
from . import _state as S, _data as D
from ._rna import impl, cls, wrap, sub, free, fill, kind_of, bpy_prop_collection

_K = D._SOCKET_KIND; _K.update({'NodeSocketIntVector3D': 'INT_VECTOR', 'NodeSocketFont': 'FONT', 'NodeSocketSound': 'SOUND', 'NodeSocketTexture': 'TEXTURE', 'NodeSocketObject': 'OBJECT'}); D._KIND_SOCKET.update({v: k for k, v in _K.items()}); D._SOCKET_DEFAULT.setdefault('INT_VECTOR', (0, 0, 0))
_TYPE = {'VALUE': 'FLOAT', 'FLOAT_VECTOR': 'VECTOR', 'FLOAT_COLOR': 'RGBA', 'QUATERNION': 'ROTATION', 'FLOAT4X4': 'MATRIX'}  # a socket's kind as an item's socket_type
_DATA = {'VECTOR': 'FLOAT_VECTOR', 'RGBA': 'FLOAT_COLOR', 'ROTATION': 'QUATERNION', 'MATRIX': 'FLOAT4X4'}
_COLOR = {'FLOAT': (0.63, 0.63, 0.63, 1.0), 'INT': (0.35, 0.55, 0.36, 1.0), 'BOOLEAN': (0.8, 0.65, 0.84, 1.0), 'VECTOR': (0.39, 0.39, 0.78, 1.0), 'ROTATION': (0.65, 0.39, 0.78, 1.0), 'MATRIX': (0.72, 0.2, 0.52, 1.0), 'STRING': (0.44, 0.7, 1.0, 1.0), 'RGBA': (0.78, 0.78, 0.16, 1.0), 'GEOMETRY': (0.0, 0.84, 0.64, 1.0)}
_EXTRA = {'domain': 'POINT', 'attribute_domain': 'POINT', 'structure_type': 'AUTO', 'is_attribute': False, 'description': '', 'auto_remove': False, 'hide_in_modifier': False}


class Item:
    def __init__(self, coll, id): self._c, self._id = coll, id
    def _row(self):
        for r in self._c._rows():
            if r[0] == self._id: return r
        raise ReferenceError('the item has been removed')
    def _put(self, k, v):
        rows = self._c._rows(); r = next(r for r in rows if r[0] == self._id)
        if k == 'name': r[2] = self._c._free_name(v, self._id)
        elif k == 'type': r[1] = v
        else: r[3][k] = str(v)
        self._c._write(rows)
    name = property(lambda self: self._row()[2], lambda self, v: self._put('name', v))
    @property
    def socket_type(self): t = self._row()[1]; return _TYPE.get(t, t)
    @socket_type.setter
    def socket_type(self, v): self._c._check(v); self._put('type', v)
    @property
    def data_type(self): t = self.socket_type; return _DATA.get(t, t)
    @data_type.setter
    def data_type(self, v): self._put('type', _TYPE.get(v, v))
    identifier = property(lambda self: self._id); color = property(lambda self: _COLOR.get(self.socket_type, (0.5, 0.5, 0.5, 1.0)))
    def __eq__(self, o): return isinstance(o, Item) and o._id == self._id and o._c._key == self._c._key
    def __hash__(self): return hash((self._id, self._c._key))
    def __repr__(self): return f'<item {self.name!r} of {self._c._n.name!r}>'
def _extra(k, d):
    def get(self): v = self._row()[3].get(k); return d if v is None else v == 'True' if isinstance(d, bool) else v
    return property(get, lambda self, v: self._put(k, v))
for _k, _d in _EXTRA.items(): setattr(Item, _k, _extra(_k, _d))


class Items(bpy_prop_collection):
    """What a node's user-made sockets are made from. The sockets follow every change."""
    def __init__(self, n, key, bare=False): self._n, self._key, self._bare = n, (n._tree._h, n.name, key), bare; self._what = key
    def _rows(self): return [list(r) for r in X.node_items(self._n._tree, self._n.name, self._key[2])]
    def _write(self, rows): X.node_items_set(self._n._tree, self._n.name, self._key[2], [tuple(r) for r in rows])
    def _names(self): return [r[2] for r in self._rows()]
    def _items(self): return [Item(self, r[0]) for r in self._rows()]
    def _check(self, t):
        if t not in ('FLOAT', 'INT', 'BOOLEAN', 'VECTOR', 'RGBA', 'ROTATION', 'MATRIX', 'STRING', 'MENU', 'GEOMETRY', 'OBJECT', 'IMAGE', 'COLLECTION', 'MATERIAL', 'BUNDLE', 'CLOSURE', 'INT_VECTOR', 'FONT', 'SOUND', 'TEXTURE', 'SHADER'): raise TypeError(f'{self._what}.new(): error with argument 1, "socket_type" - enum "{t}" not found')
        if self._key[2] in ('capture_items', 'grid_items') and t not in ('FLOAT', 'INT', 'BOOLEAN', 'VECTOR', 'RGBA', 'ROTATION', 'MATRIX', 'INT_VECTOR'): raise RuntimeError(f'Error: Unable to create item with this socket type')
    def _free_name(self, name, own=None):
        used = {r[2] for r in self._rows() if r[0] != own}; m = re.fullmatch(r'(.*)\.(\d{3,})', name); base, i = (m[1], int(m[2])) if m and name in used else (name, 0)
        while name in used: i += 1; name = f'{base}.{i:03d}'
        return name
    def new(self, socket_type=None, name=None):
        if self._bare: name = socket_type if name is None else name; socket_type = ''; name = name or ''
        else:
            if socket_type is None or name is None: raise TypeError(f'{self._what}.new(): required parameters "socket_type", "name" missing')
            self._check(socket_type)
        rows = self._rows(); self._write(rows + [[-1, socket_type, self._free_name(name) if name else '', {}]]); return self._items()[-1]
    def remove(self, item): self._write([r for r in self._rows() if r[0] != item._id])
    def clear(self): self._write([])
    def move(self, from_index, to_index):
        r = self._rows()
        if 0 <= from_index < len(r) and 0 <= to_index < len(r): r.insert(to_index, r.pop(from_index)); self._write(r)


def _lists(self, key, bare=False): return Items(self, key, bare)
def _node(idname, bare=False, **more):
    old = D.__dict__.get(idname); c = type(idname, (old,) if isinstance(old, type) else (), dict(more))
    for l in X.node_lists(idname): setattr(c, l, property(lambda self, l=l: Items(self, l, bare)))
    impl(idname)(c); return c
def _active(key):
    """Which item a list in the interface would show: kept by the wrapper alone."""
    def get(self): return self.__dict__.get('_i_' + key, 0)
    def put(self, v): self.__dict__['_i_' + key] = int(v)
    return property(get, put)
for _n in ('GeometryNodeCaptureAttribute', 'GeometryNodeRepeatOutput', 'GeometryNodeSimulationOutput', 'GeometryNodeForeachGeometryElementOutput', 'NodeClosureOutput', 'NodeEvaluateClosure', 'NodeCombineBundle', 'NodeSeparateBundle', 'FunctionNodeFormatString', 'GeometryNodeFieldToGrid', 'GeometryNodeFieldToList', 'GeometryNodeClosureToList', 'GeometryNodeBake', 'GeometryNodeViewer'): _node(_n, active_index=_active('active'), active_input_index=_active('in'), active_generation_index=_active('gen'), active_main_index=_active('main'))
_node('GeometryNodeIndexSwitch', True)
class _EnumDef:
    def __init__(self, n): self.enum_items = Items(n, 'enum_items', True)
    active_index = 0
_node('GeometryNodeMenuSwitch', True, enum_definition=property(_EnumDef), active_index=_active('active'))

_PAIRS = {'GeometryNodeRepeatInput': 'GeometryNodeRepeatOutput', 'GeometryNodeSimulationInput': 'GeometryNodeSimulationOutput', 'GeometryNodeForeachGeometryElementInput': 'GeometryNodeForeachGeometryElementOutput', 'NodeClosureInput': 'NodeClosureOutput'}
class _ZoneIn:
    @property
    def paired_output(self): n = self._get('paired_output'); return self._tree.nodes.get(n) if n else None
    def pair_with_output(self, output_node):
        """Makes this the start of the zone that ends at `output_node`."""
        if output_node.bl_idname != _PAIRS[self.bl_idname]: raise RuntimeError(f'Error: {output_node.bl_idname} cannot be paired with {self.bl_idname}')
        if any(n is not self and n.bl_idname == self.bl_idname and n._get('paired_output') == output_node.name for n in self._tree.nodes): return False
        self._set('paired_output', output_node.name); X.node_refresh(self._tree, self.name); return True
for _n in _PAIRS: _node(_n, **{k: v for k, v in _ZoneIn.__dict__.items() if not k.startswith('__')})


# ---- sockets ----
def _masks(self):
    d = D._SOCKETS.get(self.bl_idname)
    if d and self.bl_idname.startswith(('ShaderNode', 'CompositorNode')): return d['masks'].get('|'.join(str(getattr(self, k)) for k in d['keys']))
    return X.node_enabled(self._tree, self.name) if X.node_lists(self.bl_idname) or self.bl_idname.startswith(('Geometry', 'Function', 'Node')) else None
D.Node._masks = _masks
D.NodeSocket.is_multi_input = property(lambda self: not self._isout and X.socket_multi(self._node.bl_idname, self._get('identifier')))
_put_value = D.NodeSocket._put_value
def _menu(node, socket): return D._SOCKETS.get('menus:' + node, {}).get(socket) if node.startswith('CompositorNode') else None
def _checked(self, v):
    if self.type == 'MENU' and isinstance(v, str) and v:
        m = _menu(self._node.bl_idname, self.identifier) or (X.interface_menu(wrap(self._doc, self._h), self.identifier) if self._node.bl_idname == 'NodeGroupInput' else X.socket_menu(self._node._tree, self._node.name, self.identifier))
        if v not in m: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in ({", ".join(map(repr, m))})')
    if self.type == 'FONT' and self._node.bl_idname.startswith('Compositor'): from ._comp import font_path; return self._set('default_value', font_path(v, 'NodeSocketFont.default_value'))
    if self.type == 'INT_VECTOR': return self._set('default_value', [int(x) for x in v])
    _put_value(self, v)
D.NodeSocket._put_value = _checked
for _n in ('Float', 'Int', 'Bool', 'Vector', 'Rotation', 'Color', 'String', 'Object', 'Image', 'Collection', 'Material', 'Menu', 'IntVector', 'IntVector2D', 'Font', 'Sound', 'Texture'):
    impl('NodeSocket' + _n)(type(f'NodeSocket{_n}Value', (), {'default_value': property(lambda self: D.NodeSocket.__getattr__(self, 'default_value'), _checked)}))

_EXTEND = {'__extend__main': 'main_items', '__extend__generation': 'generation_items'}
def _extend(self, a, b):
    """Linking to an empty last socket adds an item, or a socket to the group's interface."""
    new, other = (b, a) if b._get('type') == 'CUSTOM' else (a, b); node = new._node; idn = node.bl_idname
    if idn in ('NodeGroupInput', 'NodeGroupOutput'):
        self._t.interface.new_socket(other.name, in_out='INPUT' if new._isout else 'OUTPUT', socket_type=D._KIND_SOCKET[other._get('type')]); s = (node.outputs if new._isout else node.inputs)[-2]; return (a, s) if new is b else (s, b)
    owner = node.paired_output if idn in _PAIRS else node
    if owner is None: raise RuntimeError(f'Error: {node.name} has no paired output node')
    l = X.node_lists(owner.bl_idname)
    if not l: raise RuntimeError(f'Error: no socket can be added to {node.name}')
    key = _EXTEND.get(new.identifier) or ('output_items' if new._isout and 'output_items' in l and owner is node or idn == 'NodeClosureOutput' else 'input_items' if 'input_items' in l else l[0])
    before = {s.identifier for s in (node.outputs if new._isout else node.inputs)}; c = Items(owner, key, key in ('enum_items', 'index_switch_items')); t = other._get('type'); c.new(_TYPE.get(t, t), other.name)
    s = next(s for s in (node.outputs if new._isout else node.inputs) if s.identifier not in before); return (a, s) if new is b else (s, b)
D.Links._extend = _extend


# ---- group interfaces ----
_DETAIL = {'description': '', 'hide_value': False, 'hide_in_modifier': False, 'attribute_domain': 'POINT', 'default_attribute_name': '', 'default_input': 'VALUE', 'structure_type': 'AUTO', 'force_non_field': False, 'subtype': 'NONE', 'is_panel_toggle': False, 'menu_expanded': False, 'optional_label': False, 'layer_selection_field': False, 'min_value': None, 'max_value': None}
class _More:
    def _m(self, k, d=None): v = X.interface_more(self._tree_(), f'{self.identifier}.{k}'); return d if v is None else v
    def _mset(self, k, v): X.interface_more(self._tree_(), f'{self.identifier}.{k}', v, True)
def _detail(k, d):
    def get(self):
        v = self._m(k)
        if v is not None: return v
        if k in ('min_value', 'max_value'):
            if self._kind == 'INT': return -2147483648 if k == 'min_value' else 2147483647
            return -3.4028234663852886e+38 if k == 'min_value' else 3.4028234663852886e+38
        return d
    def put(self, v): self._mset(k, v)
    return property(get, put)
class InterfaceSocket(_More, D.NodeTreeInterfaceSocket):
    def _tree_(self): return wrap(self._doc, self._h)
    index = property(lambda self: [i._ident() for i in InterfaceItems(self._tree_())].index(self.identifier)); position = property(lambda self: [i._ident() for i in InterfaceItems(self._tree_()) if i.parent == self.parent].index(self.identifier))
    def _ident(self): return self.identifier
    @property
    def parent(self): p = self._m('parent'); return Panel(self._tree_(), p) if p else Panel(self._tree_(), None)
    bl_socket_idname = property(lambda self: self.socket_type)
    @property
    def socket_type(self): return D._KIND_SOCKET[self._kind]
    @property
    def default_value(self): return D.NodeTreeInterfaceSocket.default_value.fget(self)
    @default_value.setter
    def default_value(self, v):
        if self._kind == 'MENU' and v:
            m = X.interface_menu(self._tree_(), self.identifier)
            if v not in m: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in ({", ".join(map(repr, m))})')
        D.NodeTreeInterfaceSocket.default_value.fset(self, v)
for _k, _d in _DETAIL.items(): setattr(InterfaceSocket, _k, _detail(_k, _d))
impl('NodeTreeInterfaceSocket')(InterfaceSocket)
class Panel(_More):
    """A group of sockets in the interface; without a number, the invisible outermost one."""
    item_type = 'PANEL'
    def __init__(self, t, ident): self._t, self.identifier = t, ident
    def _tree_(self): return self._t
    def _ident(self): return self.identifier
    @property
    def persistent_uid(self): return int(self.identifier.split('_')[1]) if self.identifier else 0
    @property
    def name(self): return self._m('name', '') if self.identifier else ''
    @name.setter
    def name(self, v): self._mset('name', v)
    description = property(lambda self: self._m('description', ''), lambda self, v: self._mset('description', v)); default_closed = property(lambda self: self._m('default_closed', False), lambda self, v: self._mset('default_closed', bool(v)))
    @property
    def parent(self): return Panel(self._t, self._m('parent')) if self.identifier else None
    index = property(lambda self: [i._ident() for i in InterfaceItems(self._t)].index(self.identifier) if self.identifier else -1)
    interface_items = property(lambda self: [i for i in InterfaceItems(self._t) if i.parent == self])
    def __eq__(self, o): return isinstance(o, Panel) and o._t == self._t and (o.identifier or None) == (self.identifier or None)
    def __hash__(self): return hash((self._t._h, self.identifier))
_items_tree = D.InterfaceItems._items
class InterfaceItems(D.InterfaceItems):
    def _names(self): return [i.name for i in self._items()]
    def _items(self):
        """Sockets without a panel first (outputs, then inputs), then each panel with what it holds."""
        socks = _items_tree(self); more = X.interface_more(self._t) or {}; panels = sorted((k[:-5] for k in more if k.startswith('Panel_') and k.endswith('.name')), key=lambda p: (more.get(p + '.at', 0), int(p[6:]))); by = {}
        for s in socks: by.setdefault(more.get(s.identifier + '.parent') or None, []).append(s)
        for p in panels: by.setdefault(more.get(p + '.parent') or None, []).append(Panel(self._t, p))
        out = []
        def walk(k):
            for i in by.get(k, []):
                out.append(i)
                if isinstance(i, Panel): walk(i.identifier)
        walk(None); return out
D.InterfaceItems = InterfaceItems
_I = D.NodeTreeInterface; _new_socket = _I.new_socket
def new_socket(self, name, description='', in_out='INPUT', socket_type='DEFAULT', parent=None):
    if isinstance(in_out, (set, frozenset)): in_out = next(iter(in_out))
    if in_out not in ('INPUT', 'OUTPUT'): raise TypeError(f'NodeTreeInterface.new_socket(): error with keyword argument "in_out" - enum "{in_out}" not found in (\'INPUT\', \'OUTPUT\')')
    if socket_type == 'DEFAULT': socket_type = 'NodeSocketFloat'
    kind = _K.get(socket_type)
    if kind is None: raise TypeError(f'NodeTreeInterface.new_socket(): enum "{socket_type}" not found in {tuple(_K)}')
    inp = in_out == 'INPUT'; X.interface(self._t, ('add', inp, name, kind, D._SOCKET_DEFAULT.get(kind))); ident = [i for f, _, i, _ in X.interface(self._t) if f == inp][-1]
    if description: X.interface_more(self._t, ident + '.description', description, True)
    if parent is not None and parent.identifier: X.interface_more(self._t, ident + '.parent', parent.identifier, True)
    self._sync(); return next(i for i in self.items_tree if i._ident() == ident)
def new_panel(self, name, description='', default_closed=False):
    n = X.interface_more(self._t, 'next') or 0; p = f'Panel_{n}'; X.interface_more(self._t, 'next', n + 1, True); X.interface_more(self._t, p + '.name', name, True); X.interface_more(self._t, p + '.at', n, True)
    if description: X.interface_more(self._t, p + '.description', description, True)
    if default_closed: X.interface_more(self._t, p + '.default_closed', True, True)
    return Panel(self._t, p)
def remove(self, item, move_content_to_parent=True):
    i = item._ident()
    if isinstance(item, Panel):
        for c in item.interface_items:
            if not move_content_to_parent: self.remove(c, False)
            elif item._m('parent'): c._mset('parent', item._m('parent'))
            else: X.interface_more(self._t, c._ident() + '.parent', None, True)
    X.interface_more(self._t, i, None, True)
    if not isinstance(item, Panel): X.interface(self._t, ('remove', i))
    self._sync()
def move(self, item, to_position): self.move_to_parent(item, item.parent, to_position)
def move_to_parent(self, item, parent, to_position):
    """Outputs stay before inputs and sockets before panels, as Blender keeps them."""
    p = parent.identifier if parent is not None else None
    if (item._m('parent') or None) != p: X.interface_more(self._t, item._ident() + '.parent', p, True)
    l = [i for i in InterfaceItems(self._t) if i.parent == parent and i._ident() != item._ident()]; l.insert(max(0, to_position), item); at = [i._ident() for i in l]
    if isinstance(item, Panel):
        for k, i in enumerate(j for j in l if isinstance(j, Panel)): i._mset('at', k)
    else: rest = [i for _, _, i, _ in X.interface(self._t) if i not in at]; X.interface_order(self._t, at + rest)
    self._sync()
def copy(self, item):
    n = self.new_socket(item.name, in_out=item.in_out, socket_type=item.socket_type, parent=item.parent)
    for k in _DETAIL:
        v = item._m(k)
        if v is not None: n._mset(k, v)
    if hasattr(item, 'default_value') and item.default_value is not None and item._kind != 'MENU': n.default_value = item.default_value
    return n
def clear(self): X.interface_more(self._t, None, None, True); X.interface(self._t, ('clear',)); self._sync()
for _f in (new_socket, new_panel, remove, move, move_to_parent, copy, clear): setattr(_I, _f.__name__, _f)
_I.items_tree = property(lambda self: InterfaceItems(self._t)); _I.active_index = 0


# ---- the modifier ----
class _Value:
    """One input of the group as the modifier has it."""
    def __init__(self, m, s): self._m, self._s = m, s
    name = property(lambda self: self._s.identifier)
    @property
    def value(self): v = self._m._get(self._s.identifier); return getattr(self._s, 'default_value', None) if v is None else wrap(self._m._doc, v.h) if isinstance(v, X.Handle) else v
    @value.setter
    def value(self, v): self._m[self._s.identifier] = v
    @property
    def type(self): return 'ATTRIBUTE' if self._m._get(self._s.identifier + '_use_attribute') else 'VALUE'
    @type.setter
    def type(self, v):
        if v not in ('VALUE', 'ATTRIBUTE', 'LAYER'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'VALUE\', \'ATTRIBUTE\', \'LAYER\')')
        self._m._set(self._s.identifier + '_use_attribute', v == 'ATTRIBUTE')
    attribute_name = property(lambda self: self._m._get(self._s.identifier + '_attribute_name') or '', lambda self, v: self._m._set(self._s.identifier + '_attribute_name', v))
class _Out(_Value):
    @property
    def attribute_name(self): v = self._m._get(self._s.identifier + '_attribute_name'); return self._s.default_attribute_name if v is None else v
    @attribute_name.setter
    def attribute_name(self, v): self._m._set(self._s.identifier + '_attribute_name', v)
class _Side:
    def __init__(self, m, side): self.__dict__.update(_mod=m, _side=side)
    def _socks(self): g = self._mod.node_group; return [i for i in g.interface.items_tree if i.item_type == 'SOCKET' and i.in_out == self._side] if g else []
    def __getattr__(self, k):
        for s in self._socks():
            if s.identifier == k: return (_Value if self._side == 'INPUT' else _Out)(self._mod, s)
        raise AttributeError(f"'GeometryNodesModifierInterface{self._side.title()}s' object has no attribute '{k}'")
    def __getitem__(self, k):
        try: return getattr(self, k)
        except AttributeError: raise KeyError(k) from None
    def __dir__(self): return [s.identifier for s in self._socks()]
    def keys(self): return dir(self)
class _Interface:
    def __init__(self, m): self.inputs, self.outputs = _Side(m, 'INPUT'), _Side(m, 'OUTPUT')
class NodesModifier:
    @property
    def node_group(self): v = self._get('node_group'); return wrap(self._doc, v.h) if v else None
    @node_group.setter
    def node_group(self, g):
        if g is not None: D._need(g, 'GeometryNodeTree', 'bpy_struct: item.attr = val: NodesModifier.node_group')
        self._set('node_group', g)
    properties = property(_Interface); node_warnings = property(lambda self: _warnings(self))
    def _sock(self, k): g = self.node_group; return next((s for s in _Side(self, 'INPUT')._socks() if s.identifier == k), None) if g else None
    def __getitem__(self, k):
        v = self._get(k)
        if v is None:
            s = self._sock(k)
            if s is not None: return getattr(s, 'default_value', None)
            raise KeyError(f'bpy_struct[key]: key "{k}" not found')
        return wrap(self._doc, v.h) if isinstance(v, X.Handle) else v
    def __setitem__(self, k, v):
        """Takes what the socket takes; names too, where one socket has that name."""
        s = self._sock(k)
        if s is None and self.node_group is not None and not k.endswith(('_use_attribute', '_attribute_name')):
            l = [x for x in _Side(self, 'INPUT')._socks() if x.name == k]
            if len(l) != 1: raise KeyError(f'the node group has no input {k!r}; it has: {", ".join(f"{x.identifier} ({x.name})" for x in _Side(self, "INPUT")._socks())}')
            s = l[0]; k = s.identifier
        if s is not None:
            t = s._kind
            if t == 'MENU' and isinstance(v, str) and v not in (m := X.interface_menu(self.node_group, k)): raise TypeError(f'enum "{v}" not found in ({", ".join(map(repr, m))})')
            if t in ('VALUE', 'INT', 'BOOLEAN'):
                if isinstance(v, str) or hasattr(v, '__len__') or v is None: raise TypeError(f'{k} ({s.name}) takes a number, not {type(v).__name__}')
                v = float(v) if t == 'VALUE' else int(v) if t == 'INT' else bool(v)
            elif t in ('VECTOR', 'ROTATION', 'RGBA', 'INT_VECTOR'):
                if not hasattr(v, '__iter__') or isinstance(v, str): raise TypeError(f'{k} ({s.name}) takes a sequence of numbers')
                v = [float(x) for x in v]
        self._set(k, v if not hasattr(v, 'to_list') else v.to_list())
    def keys(self): return [k for s in _Side(self, 'INPUT')._socks() if s._kind != 'GEOMETRY' for k in (s.identifier, s.identifier + '_use_attribute', s.identifier + '_attribute_name')]
    def __contains__(self, k): return k in self.keys()
impl('NodesModifier')(NodesModifier); D.NodesModifier = NodesModifier


# ---- evaluated geometry ----
_FMT = {'INT': 'i4', 'INT8': 'i4', 'INT32_2D': 'i4', 'BOOLEAN': 'u1'}; _WIDTH = {**D._WIDTH, 'FLOAT4X4': 16}
_WRAP = {'FLOAT_VECTOR': Vector, 'FLOAT2': Vector, 'QUATERNION': Quaternion}
class _Elem:
    __slots__ = ('_d', '_i')
    def __init__(self, d, i): self._d, self._i = d, i
    def __getattr__(self, n):
        if n[0] == '_': raise AttributeError(n)
        d = self._d
        if n not in ('value', 'vector', 'color') or n != D._FIELD.get(d._k, 'value'): raise AttributeError(f'no field {n!r} on {d._k} data')
        v = d._v()[self._i]; k = d._k
        return v if k == 'STRING' else bool(v) if k == 'BOOLEAN' else int(v) if k in _FMT else float(v) if k == 'FLOAT' else tuple(v.tolist()) if k in ('FLOAT_COLOR', 'BYTE_COLOR', 'FLOAT4X4') else _WRAP[k](v.tolist())
class _Data(bpy_prop_collection):
    """Values of an attribute, read once."""
    def __init__(self, get, k): self._get, self._k, self._have = get, k, None
    def _v(self):
        if self._have is None:
            import numpy as np
            b = self._get(); w = _WIDTH[self._k]; self._have = b if isinstance(b, list) else np.frombuffer(b, _FMT.get(self._k, 'f4')).reshape((-1, w) if w > 1 else -1)
        return self._have
    def __len__(self): return len(self._v())
    def _names(self): return [''] * len(self)
    def _items(self): return [_Elem(self, i) for i in range(len(self))]
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return _Elem(self, i % n)
    def foreach_get(self, attr, out): fill(out, self._v().ravel(), attr)
class _Attribute:
    def __init__(self, g, part, n, k, d): self._g, self._p, self.name, self.data_type, self.domain = g, part, n, k, d; self.data = _Data(lambda: g.data(part, n), k)
    is_internal = property(lambda self: self.name.startswith('.')); is_required = property(lambda self: self.name in ('position', 'instance_transform')); storage_type = 'ARRAY'
    def __repr__(self): return f'<Attribute {self.name!r} {self.data_type} {self.domain}>'
class _Attributes(bpy_prop_collection):
    def __init__(self, g, part): self._g, self._p = g, part
    def _items(self): return [_Attribute(self._g, self._p, *a) for a in self._g.names(self._p)]
class _Points(bpy_prop_collection):
    def __init__(self, g, part): self._g, self._p, self._d = g, part, _Data(lambda: g.data(part, 'position'), 'FLOAT_VECTOR')
    def __len__(self): return len(self._d)
    def _names(self): return [''] * len(self)
    def _items(self):
        r = _Data(lambda: self._g.data(self._p, 'radius'), 'FLOAT') if any(a[0] == 'radius' for a in self._g.names(self._p)) else None; out = []
        for i in range(len(self)): e = type('PointCloudPoint', (), {})(); e.index, e.co, e.radius = i, self._d[i].vector, r[i].value if r else 0.01; e.position = e.co; out.append(e)
        return out
    def foreach_get(self, attr, out): (self._d if attr in ('co', 'position', 'vector') else _Data(lambda: self._g.data(self._p, attr), 'FLOAT')).foreach_get(attr, out)
class _Part:
    """Points, curves or copies of an evaluated geometry, to read."""
    def __init__(self, g, part, name): self._g, self._p, self.name = g, part, name; self.attributes = _Attributes(g, part); self.points = _Points(g, part)
    materials = property(lambda self: [h and wrap(S.doc, h) for h in self._g.materials(self._p)])
    @property
    def curves(self): o = self._g.curve_offsets(); return [type('CurveSlice', (), {'index': i, 'first_point_index': o[i], 'points_length': o[i + 1] - o[i]})() for i in range(len(o) - 1)]
class _Grid:
    def __init__(self, g, i, row): self._g, self._i = g, i; self.name, self.dims, self.channels, self.background, m = row; self.matrix_object = Matrix([m[k:k + 4] for k in range(0, 16, 4)]); self.data_type = 'FLOAT' if self.channels == 1 else 'VECTOR_FLOAT'
    def values(self): import numpy as np; v = np.frombuffer(self._g.grid_values(self._i), 'f4'); d = self.dims; return v.reshape(d[2], d[1], d[0], *([3] if self.channels == 3 else []))
class _Volume:
    def __init__(self, g, name): self.name = name; self.grids = _Named([_Grid(g, i, r) for i, r in enumerate(g.grids())])
class _Named(bpy_prop_collection):
    def __init__(self, l): self._l = l
    def _items(self): return self._l
class GeometrySet:
    """All parts of an object's evaluated geometry. Parts that are not there are None."""
    def __init__(self, g, doc): self._g, self._d = g, doc
    name = property(lambda self: self._g.name)
    @property
    def mesh(self):
        if '_mesh' not in self.__dict__: h = self._g.put_mesh(self._d); self._mesh = None if h is None else wrap(self._d, h)
        return self._mesh
    def _part(self, i, p): return _Part(self._g, p, self.name) if self._g.counts()[i] is not None else None
    curves = property(lambda self: self._part(1, 'curves')); pointcloud = property(lambda self: self._part(2, 'points')); volume = property(lambda self: _Volume(self._g, self.name) if self._g.counts()[4] else None); mesh_base = mesh; grease_pencil = None
    def instances_pointcloud(self): return self._part(3, 'instances')
    def instance_references(self): return [GeometrySet(r, self._d) if isinstance(r, X.GeoSet) else wrap(S.doc, r) for r in self._g.refs()]
    def __repr__(self): c = self._g.counts(); return '<GeometrySet ' + ', '.join(f'{n} {w}' for n, w in zip(c, ('vertices', 'curves', 'points', 'instances', 'grids')) if n is not None) + '>'
impl('GeometrySet')(GeometrySet)
def evaluated_geometry(self):
    """The geometry after modifiers, copies made by nodes included."""
    r = self._doc is not S.doc and getattr(S, 'rendering', False); return GeometrySet(X.evaluate_geometry(S.doc, self._h, bool(r)), S.evaluated(bool(r)))
D.Object.evaluated_geometry = evaluated_geometry


# Matrices in a mesh are kept as four attributes; they show as one.
_plain_attrs = D._attrs
def _attrs(m):
    l = _plain_attrs(m)
    return l if not any('\0' in a[0] for a in l) else [(n.split('\0')[0], 'FLOAT4X4', d) if '\0' in n else (n, k, d) for n, k, d in l if '\0' not in n or n.endswith('\0m0')]
D._attrs = _attrs; D._WIDTH.setdefault('FLOAT4X4', 16); D._ATTR_CLASS.setdefault('FLOAT4X4', 'Float4x4Attribute')
def _matrices(m, n):
    import numpy as np
    c = []
    for i in range(4): a = D.AttrData(m, f'{n}\0m{i}', 'color', 'FLOAT_COLOR'); v = np.empty(len(a) * 4, 'f4'); a.foreach_get('color', v); c.append(v.reshape(-1, 4))
    return np.stack(c, 2).tobytes()
_data = D.Attribute.data.fget
D.Attribute.data = property(lambda self: _Data(lambda: _matrices(self._m, self._n), 'FLOAT4X4') if self.data_type == 'FLOAT4X4' else _data(self))


# ---- warnings and copies ----
class _Warning:
    def __init__(self, t, m): self.type, self.message = t, m
    def __repr__(self): return f'<GeometryNodesModifierWarning {self.type}: {self.message}>'
def _warnings(m):
    """What the nodes said in the last evaluation, as (type, message)."""
    o = m.id_data; r = []
    for t in X.modifier_notes(S.doc, o._h, False):
        if (at := f"modifier '{m.name}': ") not in t and t.count("modifier '"): continue
        t = t.split(at, 1)[-1]; k = re.match(r"node '.*?': (ERROR|WARNING|INFO): (.*)", t, re.S); r.append(_Warning(k[1], k[2]) if k else _Warning('WARNING', t))
    return r

class _Shown:
    """A part of what nodes made, seen as an object: the instancer's name and settings, but its own data, type and place."""
    def __init__(self, o, kind, data, m): self._o, self.type, self.data, self.matrix_world = o, kind, data, m
    def __getattr__(self, n): return getattr(self._o, n)
    original = property(lambda self: self._o.original); is_evaluated = True
    def evaluated_get(self, depsgraph): return self
    def to_mesh(self, preserve_all_data_layers=False, depsgraph=None):
        if self.type != 'MESH': raise RuntimeError(f'Error: Object does not have geometry data')
        return self.data
    def to_mesh_clear(self): pass
    @property
    def material_slots(self):
        l = [type('MaterialSlot', (), {'material': m, 'name': m.name if m else '', 'link': 'DATA', 'slot_index': i})() for i, m in enumerate(self.data.materials)]; return _Named(l)
    def __repr__(self): return f'<{self.type} of nodes on {self._o.name!r}>'
class DepsgraphInstance:
    """One thing as drawn: an object itself, or a copy that a collection or nodes put somewhere."""
    show_self = True; show_particles = False; particle_system = None; orco = Vector(); uv = Vector((0, 0))
    def __init__(self, o, m, parent=None, ids=(), rnd=None):
        self._rnd = rnd
        self.object, self.matrix_world, self.parent, self.is_instance = o, m, parent, parent is not None; self.instance_object = o if parent is not None else None; self.persistent_id = (tuple(ids) + (2147483647,) * 8)[:8] if parent is not None else (0,) * 8
    @property
    def random_id(self):
        if not self.is_instance: return 0
        if self._rnd is not None: return int(self._rnd * 4294967295) & 0xffffffff
        h = 0
        for i in self.persistent_id: h = (h * 1000003 ^ i * 2654435761 & 0xffffffff) & 0xffffffff
        h ^= h >> 15; return h * 2246822519 & 0xffffffff
class Instances:
    """Everything the depsgraph shows, worked out while it is walked."""
    def __init__(self, dg): self._dg = dg; self._n = None
    def __iter__(self):
        import numpy as np
        d = self._dg._eval_doc(); r = self._dg._r
        def geometry(o, g, m, top, ids, own):
            if not own and g.mesh is not None and (len(g.mesh.vertices) or not (g.curves or g.pointcloud)): yield DepsgraphInstance(_Shown(o, 'MESH', g.mesh, m), m, top, (0, *ids))
            for kind, p in (('CURVE' if own else 'CURVES', g.curves), ('POINTCLOUD', g.pointcloud), ('VOLUME', g.volume)):
                if p is not None and not (own and o.type.replace('CURVES', 'CURVE') == kind): yield DepsgraphInstance(_Shown(o, kind, p, m), m, top, (0, *ids))
            a, b = g._g.copies(); a = np.frombuffer(a, 'f4').reshape(-1, 4, 4); b = np.frombuffer(b, 'u4')
            if not len(b): return
            refs = g.instance_references(); w = np.array(m) @ a.astype('f8')
            for i, k in enumerate(b): yield from shown(o, refs[k], Matrix(w[i].tolist()), top, (i, *ids))
        def shown(o, x, m, top, ids):
            if isinstance(x, GeometrySet): yield from geometry(o, x, m, top, ids, False)
            elif x is None: return
            elif hasattr(x, 'instance_offset'):
                m = m @ Matrix.Translation(-Vector(x.instance_offset))
                for i, k in enumerate(x.all_objects):
                    if not (k.hide_render if r else k.hide_viewport): e = wrap(d, k._h); yield from shown(o, e, m @ k.matrix_world, top, (i, *ids))
            else:
                e = wrap(d, x._h)
                if e.type != 'EMPTY': yield DepsgraphInstance(e, m, top, ids)
                yield from copies(e, m, top, ids)
        def copies(o, m, top, ids, unfold=True):
            if len(ids) > 32: return
            if any(k.type == 'NODES' for k in o.modifiers): yield from geometry(o, GeometrySet(X.evaluate_geometry(S.doc, o._h, r), d), m, top, ids, True)
            if unfold and o.instance_type == 'COLLECTION' and o.instance_collection: yield from shown(o, o.instance_collection, m, top, ids)
        if any(o.instance_type != 'NONE' for o in S.scene().objects):
            # Copies on vertices, faces and by collections are listed already; what nodes make comes on top.
            # An object whose nodes make copies shows those instead of the ones on its vertices or faces.
            own = {o._h for o in self._dg.objects if o.instance_type in ('VERTS', 'FACES') and any(k.type == 'NODES' for k in o.modifiers) and len(X.evaluate_geometry(S.doc, o._h, r).copies()[1])}
            for h, m, path, rnd in X.shown(S.doc, r):
                if any(p[0] in own for p in path): continue
                o = wrap(d, h); m = Matrix((m[:4], m[4:8], m[8:12], m[12:])) if m else o.matrix_world.copy(); top = wrap(d, path[-1][0]) if path else None; ids = tuple(p[1] for p in reversed(path)); yield DepsgraphInstance(o, m, top, ids, rnd if path else None); yield from copies(o, m, top or o, ids, False)
            return
        for o in self._dg.objects: m = o.matrix_world.copy(); yield DepsgraphInstance(o, m); yield from copies(o, m, o, ())
    def __len__(self):
        if self._n is None: self._n = sum(1 for _ in self)
        return self._n
    def __getitem__(self, i): l = list(self); return l[i]
