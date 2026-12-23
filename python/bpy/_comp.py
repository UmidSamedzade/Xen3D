"""The compositor: its node tree's nodes, masks, and the run after a render."""
from _xen3d_lazy import json, np
import os
import _xen3d as X
from . import _state as S
from ._rna import impl, cls, wrap, free, bpy_prop_collection
from . import _data as D
from ._data import CurveMapping, NodeTree, _GroupNode, _ImageNode, _Output, _SOCKET_DEFAULT


@impl('CompositorNodeTree')
class CompositorNodeTree(NodeTree): type = property(lambda self: 'COMPOSITING')
@impl('CompositorNodeGroup')
class CompositorNodeGroup(_GroupNode): pass


class Held:
    """A settings group a node keeps as text in a setting of its own."""
    def __init__(self, node, key, rna, names, base=None):
        d = self.__dict__; d['_n'], d['_k'], d['_names'] = node, key, names; d['_f'] = f = free(rna, node._doc)
        for k, v in {**(base or {}), **self._read()}.items(): f._set(k, v)
    def _read(self): return json.loads(self._n._get(self._k) or '{}')
    def __getattr__(self, k): return getattr(self.__dict__['_f'], k)
    def __setattr__(self, k, v):
        setattr(self._f, k, v); self._n._set(self._k, json.dumps({n: self._f._get(n) for n in self._names if self._f._get(n) is not None}))
    def _get(self, k): return self._f._get(k)
_FORMAT = ('file_format', 'color_mode', 'color_depth', 'quality', 'compression', 'exr_codec', 'use_exr_interleave')
def _once(node, key, make):
    d = node.__dict__
    if key not in d: d[key] = make()
    return d[key]


# ---- inputs ----
def _outputs(node, rows):
    """Gives a node exactly these (name, kind) outputs, if it has others."""
    if [(s[0], s[2]) for s in X.node_sockets(node._tree, node.name, True)] != rows: X.node_set_outputs(node._tree, node.name, rows)
def _kind(channels): return 'RGBA' if channels.startswith('RGB') else 'VALUE' if len(channels) == 1 else 'VECTOR'
def _rows(passes): return [('Image', 'RGBA'), ('Alpha', 'VALUE')] + [(n, 'RGBA' if n.startswith('Crypto') else _kind(c)) for n, c in passes if n != 'Combined']


@impl('CompositorNodeRLayers')
class CompositorNodeRLayers:
    """Its outputs are the passes that the scene's view layer has switched on."""
    @property
    def scene(self): return _scene(self)
    @scene.setter
    def scene(self, s): _set_scene(self, s); self._set('layer', '')
    @property
    def layer(self): return self._get('layer')
    @layer.setter
    def layer(self, v):
        s = self.scene; names = [l.name for l in s.view_layers] if s else []
        if v not in names: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {tuple(names)}')
        self._set('layer', v)
    @property
    def outputs(self):
        s = self.scene
        if s is not None and self.layer in [l.name for l in s.view_layers]: _outputs(self, _rows(passes_of(s, self.layer)))
        return D.Sockets(self, True)
def _scene(n):
    u = n._get('_xen:scene')
    if u == '': return None
    return S.scene(int(u)) if u and int(u) in [x[0] for x in S.doc.scenes()[0]] else S.scene()
def _set_scene(n, s):
    if s is not None: D._need(s, 'Scene', 'bpy_struct: item.attr = val: CompositorNodeRLayers.scene')
    n._set('_xen:scene', str(s._scene) if s is not None else '')


def layer_doc(scene, name):
    """A copy of the file in which this scene and this view layer are the current ones."""
    doc = S.doc.snapshot(); doc.scene_activate(scene._scene); now = _active_name(scene)
    if now != name: doc.layer_settings(scene._scene, 'switch', now, name)
    return doc
def _active_name(scene): from ._layers import data_of; return data_of(scene._scene)['active']
_known = {}
def passes_of(scene, name):
    key = (S.doc.writes, scene._scene, name)
    if key not in _known:
        _known.clear(); l = X.comp_passes(layer_doc(scene, name)); v = scene.view_layers.get(name)
        if scene.render.engine == 'CYCLES' and scene.cycles.use_denoising and v is not None and v.cycles.use_denoising and not any(p[0] == 'Noisy Image' for p in l):
            at = next((i for i, p in enumerate(l) if p[0].startswith('Combined_') or p[0] in [a.name for a in v.aovs]), len(l)); l = l[:at] + [('Noisy Image', 'RGBA')] + l[at:]  # there whenever the picture is denoised
        _known[key] = l
    return _known[key]


@impl('CompositorNodeImage')
class CompositorNodeImage(_ImageNode):
    image = _ImageNode.image
    @image.setter
    def image(self, i): _ImageNode.image.fset(self, i); l = self._layers(); self._set('layer', l[0][0] if l else ''); self._sync()
    def _layers(self): i = self.image; return X.comp_image_layers(S.doc, i._h) if i is not None else []
    has_layers = property(lambda self: bool(self._layers()))
    @property
    def layer(self): return self._get('layer')
    @layer.setter
    def layer(self, v):
        names = [n for n, _ in self._layers()]
        if v not in names: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {tuple(names)}')
        self._set('layer', v); self._sync()
    def _sync(self):
        l = dict(self._layers()); p = l.get(self.layer)
        if p is not None: _outputs(self, [('Image', 'RGBA')] * any(n == 'Combined' for n, _ in p) + [(n, _kind(c)) for n, c in p if n != 'Combined'])
        else: _outputs(self, [('Image', 'RGBA'), ('Alpha', 'VALUE')])


# ---- curves and colour management ----
class _Curves:
    """A curve setting whose shape Blender starts this node with."""
    _key = 'mapping'
    def __init_subclass__(c, **k): super().__init_subclass__(**k)
@impl('CompositorNodeCurveRGB')
class CompositorNodeCurveRGB: mapping = property(lambda self: CurveMapping(self, 4))
class _Hue(CurveMapping):
    def _d(self): return self._n._get('mapping') or {'curves': [[(i / 8, .5, 'AUTO') for i in range(8)] for _ in range(3)], 'use_clip': True, 'clip_min': [0.0, 0.0], 'clip_max': [1.0, 1.0], 'extend': 'HORIZONTAL'}
@impl('CompositorNodeHueCorrect')
class CompositorNodeHueCorrect: mapping = property(lambda self: _Hue(self, 3))
class _Time(CurveMapping):
    def _d(self): return self._n._get('curve') or CurveMapping._d(self)
    def _put(self, **k): d = self._d(); d.update(k); self._n._set('curve', d)
@impl('CompositorNodeTime')
class CompositorNodeTime: curve = property(lambda self: _Time(self, 1))
class _View(Held):
    def __setattr__(self, k, v): Held.__setattr__(self, k, v); [self._n._set(n, self._f._get(n)) for n in ('view_transform', 'look')]
@impl('CompositorNodeConvertToDisplay')
class CompositorNodeConvertToDisplay:
    view_settings = property(lambda self: _once(self, '_view', lambda: _View(self, '_xen:view', 'ColorManagedViewSettings', ('view_transform', 'look'), {'view_transform': 'Standard', 'look': 'None'})))
    display_settings = property(lambda self: _once(self, '_display', lambda: Held(self, '_xen:display', 'ColorManagedDisplaySettings', ('display_device',))))


# ---- cryptomatte ----
class CryptomatteEntry:
    def __init__(self, name): self.name = name
    encoded_hash = property(lambda self: X.crypto_id(self.name))
@impl('CompositorNodeCryptomatteV2')
class CompositorNodeCryptomatteV2(_ImageNode):
    scene = property(_scene, _set_scene)
    @property
    def layer_name(self): return self._get('layer_name')
    @layer_name.setter
    def layer_name(self, v): self._set('layer_name', v)
    @property
    def entries(self): return [CryptomatteEntry(n.strip().strip('"')) for n in self.matte_id.split(',') if n.strip()]


# ---- file output ----
class FileItem:
    """What one input of a File Output node is written as."""
    def __init__(self, node, i): self._n, self._i = node, i
    def _row(self): return self._n._items_()[self._i]
    def _put(self, k, v): l = self._n._items_(); l[self._i][k] = v; self._n._keep(l)
    socket_type = property(lambda self: self._row()['type'])
    @property
    def name(self): return X.node_sockets(self._n._tree, self._n.name, False)[self._i][0]
    @name.setter
    def name(self, v): self._n.inputs[self._i].name = v
    override_node_format = property(lambda self: self._row().get('own', False), lambda self, v: self._put('own', bool(v)))
    save_as_render = property(lambda self: self._row().get('as_render', True), lambda self, v: self._put('as_render', bool(v)))
    vector_socket_dimensions = property(lambda self: self._row().get('dims', 3), lambda self, v: self._put('dims', int(v)))
    @property
    def format(self): return self._n.__dict__.setdefault('_formats', {}).setdefault(self._row()['id'], _ItemFormat(self))
    def __eq__(self, o): return isinstance(o, FileItem) and (o._n, o._i) == (self._n, self._i)
    __hash__ = None
class _ItemFormat(Held):
    def __init__(self, item): self.__dict__['_item'] = item; Held.__init__(self, item._n, '', 'ImageFormatSettings', _FORMAT, {'file_format': 'OPEN_EXR'})
    def _read(self): return self._item._row().get('format', {})
    def __setattr__(self, k, v): setattr(self._f, k, v); self._item._put('format', {n: self._f._get(n) for n in _FORMAT if self._f._get(n) is not None})
_ITEM = {'FLOAT': 'VALUE', 'INT': 'INT', 'BOOLEAN': 'BOOLEAN', 'VECTOR': 'VECTOR', 'RGBA': 'RGBA'}
class FileItems(bpy_prop_collection):
    _what = 'NodeCompositorFileOutputItems'
    def __init__(self, n): self._n = n
    def _names(self): return [s[0] for s in X.node_sockets(self._n._tree, self._n.name, False)[:-1]]
    def _items(self): return [FileItem(self._n, i) for i in range(len(self._n._items_()))]
    def new(self, socket_type, name):
        if socket_type not in _ITEM: raise TypeError(f'NodeCompositorFileOutputItems.new(): error with argument 1, "socket_type" -  enum "{socket_type}" not found in {tuple(_ITEM)}')
        l = self._n._items_(); have = self._names(); base, i = name or 'Item', 1; name = base
        while name in have: name = f'{base}.{i:03d}'; i += 1
        k = _ITEM[socket_type]; X.node_add_socket(self._n._tree, self._n.name, name, k, True, False, _SOCKET_DEFAULT.get(k)); self._n._keep(l + [{'type': socket_type, 'id': max((x['id'] for x in l), default=-1) + 1}]); return self[-1]
    def remove(self, item): l = self._n._items_(); X.node_remove_input(self._n._tree, self._n.name, item._i); del l[item._i]; self._n._keep(l)
    def clear(self): X.node_clear_sockets(self._n._tree, self._n.name, ['CUSTOM']); self._n._keep([])
@impl('CompositorNodeOutputFile')
class CompositorNodeOutputFile:
    def _items_(self): return json.loads(self._get('_xen:items') or '[]')
    def _keep(self, l): self._set('_xen:items', json.dumps(l))
    file_output_items = property(lambda self: FileItems(self))
    format = property(lambda self: _once(self, '_format', lambda: Held(self, '_xen:format', 'ImageFormatSettings', _FORMAT, {'file_format': 'OPEN_EXR_MULTILAYER', 'color_depth': '16', 'color_mode': 'RGBA'})))


# ---- masks ----
class _Plain:
    """Settings kept in Python; unknown names are refused."""
    def __init__(self, **k): self.__dict__.update(k)
    def __setattr__(self, k, v):
        if not hasattr(self, k): raise AttributeError(f"'{type(self).__name__}' object has no attribute '{k}'")
        old = getattr(self, k); object.__setattr__(self, k, type(old)(*[v]) if isinstance(old, (float, bool, int)) and not isinstance(v, str) else v)
class MaskSplinePoint(_Plain):
    def __init__(self): super().__init__(co=(0.0, 0.0), handle_left=(0.0, 0.0), handle_right=(0.0, 0.0), handle_type='FREE', handle_left_type='FREE', handle_right_type='FREE', weight=0.0, select=False)
class _Points(list):
    _of = MaskSplinePoint
    def add(self, count=1): self.extend(type(self)._of() for _ in range(count))
class MaskSpline(_Plain):
    def __init__(self): p = _Points(); p.append(MaskSplinePoint()); super().__init__(points=p, use_cyclic=False, use_fill=True, weight_interpolation='LINEAR', offset_mode='EVEN', use_self_intersection_check=False)
class _Splines(list):
    active = None
    def new(self): s = MaskSpline(); self.append(s); self.active = s; return s
class MaskLayer(_Plain):
    def __init__(self, name): super().__init__(name=name, alpha=1.0, invert=False, blend='MERGE_ADD', falloff='SMOOTH', hide=False, hide_render=False, use_fill_holes=True, use_fill_overlap=False, splines=_Splines())
class _Named(bpy_prop_collection):
    def __init__(self, make, what): self._l, self._make, self._what = [], make, what
    def _items(self): return self._l
    def new(self, name=''):
        base = name or self._what; name, i = base, 1
        while name in self._names(): name = f'{base}.{i:03d}'; i += 1
        self._l.append(self._make(name)); return self._l[-1]
    def remove(self, item): self._l.remove(item)
    def clear(self): self._l.clear()
class Mask(_Plain):
    def __init__(self, name): super().__init__(name=name, name_full=name, layers=_Named(MaskLayer, 'MaskLayer'), frame_start=0, frame_end=0, active_layer_index=0, users=0)
    def _text(self):
        q = lambda p: {'co': list(p.co), 'left': list(p.handle_left), 'right': list(p.handle_right), 'weight': p.weight}
        return json.dumps([{'alpha': l.alpha, 'invert': l.invert, 'blend': l.blend, 'falloff': l.falloff, 'splines': [{'cyclic': s.use_cyclic, 'fill': s.use_fill, 'points': [q(p) for p in s.points]} for s in l.splines]} for l in self.layers if not l.hide_render])
MASKS = _Named(Mask, 'Mask')
class VectorFont(_Plain):
    def __init__(self, name, filepath=''): super().__init__(name=name, name_full=name, filepath=filepath, users=0)
class _Fonts(_Named):
    def load(self, filepath, check_existing=False):
        from . import path; p = path.abspath(filepath)
        if not os.path.isfile(p): raise RuntimeError(f"Error: Cannot read '{filepath}': No such file or directory")
        if check_existing and (f := self.at(filepath)): return f
        f = self.new(os.path.splitext(os.path.basename(p))[0]); f.filepath = filepath; return f
    def at(self, filepath):
        if not filepath: return None
        return next((f for f in self._l if f.filepath == filepath), None) or self.load(filepath)
FONTS = _Fonts(VectorFont, 'Font')
def font_path(f, where):
    if f is not None and not isinstance(f, VectorFont): raise TypeError(f'bpy_struct: item.attr = val: {where} expected a VectorFont type, not {type(f).__name__}')
    return f.filepath if f is not None else ''
@impl('CompositorNodeMask')
class CompositorNodeMask:
    @property
    def mask(self): return MASKS.get(self._get('_xen:mask_name') or '')
    @mask.setter
    def mask(self, m):
        if m is not None and not isinstance(m, Mask): raise TypeError(f'bpy_struct: item.attr = val: CompositorNodeMask.mask expected a Mask type, not {type(m).__name__}')
        self._set('_xen:mask_name', m.name if m is not None else ''); self._set('_xen:mask', m._text() if m is not None else '')


# ---- running it ----
def trees(root):
    """The tree and all groups inside it."""
    out, todo = [], [root]
    while todo:
        t = todo.pop()
        if any(x == t for x in out): continue
        out.append(t); todo += [g for n in t.nodes if n.bl_idname == 'CompositorNodeGroup' and (g := n.node_tree) is not None]
    return out
def reads_render(root): return any(n.bl_idname in ('CompositorNodeRLayers', 'CompositorNodeCryptomatteV2') and not n.mute for t in trees(root) for n in t.nodes)
def noisy(root): return any(n.bl_idname == 'CompositorNodeRLayers' and any(o.name == 'Noisy Image' and o.is_linked for o in n.outputs) for t in trees(root) for n in t.nodes)
def needed(scene, root):
    """The (scene, view layer) pairs a tree reads, beyond those the render makes anyway."""
    want = []
    for t in trees(root):
        for n in t.nodes:
            if n.bl_idname == 'CompositorNodeMask' and n.mask is not None: n.mask = n.mask  # as it is now
            if n.mute or n.bl_idname not in ('CompositorNodeRLayers', 'CompositorNodeCryptomatteV2'): continue
            s = n.scene; name = n.layer if n.bl_idname == 'CompositorNodeRLayers' else None
            if s is not None and s != scene: want += [(s, l.name) for l in s.view_layers if (l.use if name is None else l.name == name)]
    return list(dict.fromkeys(want))
def run(scene, root, size, picture, strip=None):
    """The pictures a tree makes; File Output nodes write their files."""
    for t in trees(root):
        for n in t.nodes:
            if n.bl_idname == 'CompositorNodeMask' and n.mask is not None: n.mask = n.mask  # as it is now
    r = scene.render; given = []
    for i in root.interface.items_tree:
        if i.in_out == 'INPUT': given.append(picture if i.socket_type == 'NodeSocketColor' and not given else _constant(i, size))
    out = X.composite(S.doc, root, size[0], size[1], given, r.fps / r.fps_base, strip)
    if out['viewer'] is not None: keep_image('Viewer Node', out['viewer'])
    for h, name, items in out['files']: _write(scene, wrap(S.doc, h).nodes[name], items)
    return out['image']
def _constant(item, size):
    v = item.default_value; v = tuple(v) if hasattr(v, '__iter__') and not isinstance(v, str) else (float(v) if isinstance(v, (int, float)) else 0.0,) * 3 + (1.0,)
    return np.full((1, 1, 4), (tuple(v) + (0.0,) * 4)[:4], 'f4')
def keep_image(name, px):
    d = __import__('bpy').data.images; i = d.get(name); h, w = px.shape[:2]
    if i is None or tuple(i.size) != (w, h):
        if i is not None: d.remove(i)
        i = d.new(name, w, h, alpha=True, float_buffer=True); i.alpha_mode = 'PREMUL'
    X.image_set_pixels(S.doc, i._h, np.ascontiguousarray(px, 'f4'))
_EXT = {'JPEG': '.jpg', 'OPEN_EXR': '.exr', 'OPEN_EXR_MULTILAYER': '.exr', 'TARGA': '.tga', 'TARGA_RAW': '.tga', 'TIFF': '.tif', 'BMP': '.bmp', 'WEBP': '.webp', 'HDR': '.hdr'}
animating = False
def expand(scene, text, node=None):
    """Blender's path variables: {name}, {name:format}, with {{ and }} for the braces themselves."""
    r = scene.render; blend = os.path.splitext(os.path.basename(S.doc.filepath))[0]; w, h = resolution(scene); cam = scene.camera
    values = {'blend_name': blend or 'Unsaved', 'blend_dir': os.path.dirname(S.doc.filepath), 'fps': r.fps / r.fps_base, 'resolution_x': w, 'resolution_y': h, 'scene_name': scene.name, 'camera_name': cam.name if cam else '', 'node_name': node.name if node is not None else ''}
    if '{' not in text and '}' not in text: return text
    out, i = '', 0
    while i < len(text):
        if text[i:i + 2] in ('{{', '}}'): out += text[i]; i += 2; continue
        if text[i] == '{':
            j = text.find('}', i)
            if j < 0: raise RuntimeError(f"Error: Unclosed variable in path template '{text}'")
            k, _, f = text[i + 1:j].partition(':')
            if k not in values: raise RuntimeError(f"Error: Unknown variable '{k}' in path template '{text}'")
            v = values[k]
            if f and not isinstance(v, str): v = str(int(v)).zfill(len(f)) if set(f) == {'#'} else f'{v:.{len(f.partition(".")[2])}f}' if '.' in f else format(v, f)
            out += str(v) if not isinstance(v, float) else f'{v:g}'; i = j + 1; continue
        out += text[i]; i += 1
    return out
def numbered(name, frame, always):
    import re
    if '#' in name: return re.sub('#+', lambda m: str(frame).zfill(len(m[0])), name, count=1)
    return f'{name}{frame:04d}' if always else name
def resolution(scene): r = scene.render; k = r.resolution_percentage / 100; return max(int(r.resolution_x * k), 1), max(int(r.resolution_y * k), 1)
def _write(scene, node, items):
    from . import path as P
    from ._ops.render import save
    root = P.abspath(expand(scene, node.directory, node)) or '.'; base = expand(scene, node.file_name, node); frame = scene.frame_current; rows = node.file_output_items
    if node.format.media_type == 'MULTI_LAYER_IMAGE':
        name = numbered(base, frame, animating); full = os.path.join(root, name + ('.exr' if node.use_file_extension else '')); os.makedirs(os.path.dirname(full) or '.', exist_ok=True)
        h, w = max((p.shape[:2] for _, _, p in items), key=lambda s: s[0] * s[1]); channels = lambda i, k: 'RGBA' if k == 'RGBA' else 'XYZW'[:rows[i].vector_socket_dimensions] if k == 'VECTOR' else 'V'
        X.write_exr_items(full, [(rows[i].name, channels(i, k), _sized(p, w, h)) for i, k, p in items], int(node.format.color_depth), node.format.exr_codec); return
    for i, k, p in items:
        it = rows[i]; f = it.format if it.override_node_format else node.format; stem = numbered(base + it.name if '#' in base or not animating else base + it.name, frame, animating)
        full = os.path.join(root, stem + (_EXT.get(f.file_format, '.png') if node.use_file_extension else '')); os.makedirs(os.path.dirname(full) or '.', exist_ok=True)
        if k != 'RGBA': p = p.copy(); p[..., 3] = 1.0
        save(full, p, f, it.save_as_render if it.override_node_format else node.save_as_render)
def _sized(p, w, h):
    if p.shape[:2] == (h, w): return p
    o = np.zeros((h, w, 4), 'f4'); a, b = p.shape[:2]; y, x = (h - a) // 2, (w - b) // 2; o[y:y + a, x:x + b] = p; return o
