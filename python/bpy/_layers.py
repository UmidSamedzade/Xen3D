"""View layers, the collections as a layer sees them, and copies of scenes.

The layers of a scene are kept in its hidden custom property `_xen:layers`: per layer the collections it excludes, holds out
or shows to bounced light only, and a material that replaces all others."""
from _xen3d_lazy import json
import _xen3d as X
from . import _state as S
from ._rna import cls, wrap, sub, bpy_prop_collection
from ._passes import AOVs, Lightgroups

_KEY = '_xen:layers'
_DEFAULT = {'name': 'ViewLayer', 'use': True, 'exclude': [], 'holdout': [], 'indirect': [], 'override': ''}


def _uid(uid=None): return S.doc.current_scene() if uid is None else uid
def data_of(uid=None, doc=None):
    raw = S.scene(_uid(uid))._custom_get(_KEY) if doc is None or doc is S.doc else X.Struct(doc)._custom_get(_KEY)
    return json.loads(raw) if raw else {'active': 'ViewLayer', 'layers': [dict(_DEFAULT)]}
def store(d, uid=None): S.scene(_uid(uid))._custom_set(_KEY, json.dumps(d))
def layer_of(name=None, uid=None):
    d = data_of(uid); name = name or d['active']
    return next((x for x in d['layers'] if x['name'] == name), d['layers'][0])
def change(name, uid, **values):
    d = data_of(uid); next(x for x in d['layers'] if x['name'] == name).update(values); store(d, uid)


def _named(names):
    by = {S.doc.find('Collection', n) for n in names}
    return [wrap(S.doc, h) for h in by if h is not None]
def _inside(names):
    out = set()
    for c in _named(names): out.update(S.doc.collection_all(c._h))
    return out
def excluded(doc, uid=None, name=None):
    """Objects the layer does not have: those only in excluded collections."""
    gone = layer_of(name, uid)['exclude']
    if not gone: return set()
    out, keep = _inside(gone), set()
    def walk(c):
        if c.name in gone: return
        keep.update(o._h for o in c.objects)
        for k in c.children: walk(k)
    walk(S.scene(_uid(uid)).collection)
    return out - keep
def layer_objects(doc=None, uid=None, name=None):
    """Handles of the objects in the view layer, in the scene's order."""
    doc = doc or S.doc
    if doc is not S.doc: return doc.scene_objects(uid)
    out = excluded(doc, uid, name); all_ = doc.scene_objects(uid)
    return [h for h in all_ if h not in out] if out else all_
def in_layer(doc, h):
    """Whether the current view layer has the object."""
    if not doc.in_scene(h): return False
    return doc is not S.doc or h not in excluded(doc)
def layer_flagged(what, layer=None):
    names = layer_of(layer._name if layer is not None else None, layer._u if layer is not None else None)[what]
    return _inside(names) if names else set()


def active_collection():
    """The collection new objects go to: the chosen one, else the first below the scene, else the scene's own."""
    r = S.scene().collection
    if S.active_collection is not None and X.Struct(S.doc, S.active_collection)._alive(): return wrap(S.doc, S.active_collection)
    c = r.children; return c[0] if len(c) else r


class ViewLayer:
    def __init__(self, uid, name): self._u, self._name = uid, name
    id_data = property(lambda self: S.scene(self._u))
    @property
    def name(self): return self._name
    @name.setter
    def name(self, v):
        d = data_of(self._u); taken = [x['name'] for x in d['layers'] if x['name'] != self._name]; base, i = v, 1
        while v in taken: v = f'{base}.{i:03d}'; i += 1
        next(x for x in d['layers'] if x['name'] == self._name)['name'] = v
        now = d['active'] == self._name
        if now: d['active'] = v
        store(d, self._u); S.doc.layer_settings(self._u, 'name' if now else 'rename', self._name, v); _layers.pop((self._u, self._name), None); self._name = v; _layers[(self._u, v)] = self
    use = property(lambda self: layer_of(self._name, self._u)['use'], lambda self, v: change(self._name, self._u, use=bool(v)))
    @property
    def material_override(self): n = layer_of(self._name, self._u)['override']; return S.doc.find('Material', n) is not None and wrap(S.doc, S.doc.find('Material', n)) or None
    @material_override.setter
    def material_override(self, m): change(self._name, self._u, override=m.name if m is not None else '')
    world_override = None
    objects = property(lambda self: LayerObjects(self._u, self._name))
    layer_collection = property(lambda self: LayerColl(S.scene(self._u).collection, self._u, self._name))
    @property
    def depsgraph(self): from ._scene import depsgraph; return depsgraph()
    def _part(self, kind):
        """The current layer's settings are the scene's, which renders read; the others wait under the layer's name."""
        if data_of(self._u)['active'] == self._name: at = ('settings', kind)
        else: S.doc.layer_settings(self._u, 'make', self._name, ''); at = ('nested', f'{kind}@{self._name}')
        return sub(cls(kind), X.Struct(S.doc), ('scene', self._u, *at))
    def _get(self, k): return self._part('ViewLayer')._get(k)
    def _set(self, k, v): self._part('ViewLayer')._set(k, v)
    cycles = property(lambda self: self._part('CyclesRenderLayerSettings')); eevee = property(lambda self: self._part('ViewLayerEEVEE'))
    aovs = property(lambda self: AOVs(self)); lightgroups = property(lambda self: Lightgroups(self))
    def update(self): S.fresh()
    @property
    def active_layer_collection(self): return LayerColl(active_collection(), self._u, self._name)
    @active_layer_collection.setter
    def active_layer_collection(self, c): S.active_collection = c.collection._h
    # Everything else (the passes) is a plain setting of the layer.
    def __getattr__(self, n):
        if n[:1] == '_': raise AttributeError(n)
        return getattr(self._part('ViewLayer'), n)
    def __setattr__(self, n, v):
        if n[:1] == '_' or hasattr(type(self), n): object.__setattr__(self, n, v)
        else: setattr(self._part('ViewLayer'), n, v)
    def __eq__(self, o): return isinstance(o, ViewLayer) and (o._u, o._name) == (self._u, self._name)
    def __hash__(self): return hash((self._u, self._name))
    def __repr__(self): return f"bpy.data.scenes['{S.scene(self._u).name}'].view_layers[\"{self.name}\"]"


_layers = {}
def view_layer(name=None, uid=None):
    uid = _uid(uid); name = name or layer_of(None, uid)['name']
    v = _layers.get((uid, name))
    if v is None: v = _layers[(uid, name)] = ViewLayer(uid, name)
    return v
def make_current(layer):
    S.activate(layer._u); d = data_of(); old = d['active']
    if old != layer.name: S.doc.layer_settings(layer._u, 'switch', old, layer.name); d['active'] = layer.name; store(d)
    S.touch()


class ViewLayers(bpy_prop_collection):
    _what = 'ViewLayers'
    def __init__(self, uid): self._u = _uid(uid)
    def _names(self): return [x['name'] for x in data_of(self._u)['layers']]
    def _items(self): return [view_layer(n, self._u) for n in self._names()]
    def new(self, name):
        d = data_of(self._u); taken = self._names(); base, i = name, 1
        while name in taken: name = f'{base}.{i:03d}'; i += 1
        d['layers'].append({**_DEFAULT, 'name': name, 'exclude': [], 'holdout': [], 'indirect': []}); store(d, self._u); _layers.pop((self._u, name), None)
        return view_layer(name, self._u)
    def remove(self, layer):
        d = data_of(self._u)
        if len(d['layers']) < 2: raise RuntimeError('Error: the last view layer cannot be removed')
        d['layers'] = [x for x in d['layers'] if x['name'] != layer.name]
        if d['active'] == layer.name: d['active'] = d['layers'][0]['name']; S.doc.layer_settings(self._u, 'switch', layer.name, d['active'])
        S.doc.layer_settings(self._u, 'drop', layer.name, ''); store(d, self._u); _layers.pop((self._u, layer.name), None)
    def move(self, from_index, to_index):
        d = data_of(self._u); d['layers'].insert(to_index, d['layers'].pop(from_index)); store(d, self._u)


class LayerObjects(bpy_prop_collection):
    _what = 'LayerObjects'
    def __init__(self, uid=None, name=None): self._u, self._name = uid, name
    def _items(self): return [wrap(S.doc, h) for h in layer_objects(S.doc, self._u, self._name)]
    @property
    def active(self): return wrap(S.doc, S.active) if S.active is not None and X.Struct(S.doc, S.active)._alive() else None
    @active.setter
    def active(self, o):
        if o is not None and not isinstance(o, cls('Object')): raise TypeError(f'bpy_struct: item.attr = val: LayerObjects.active expected a Object type, not {type(o).__name__}')
        if o is not None and o._h not in layer_objects(): raise RuntimeError(f"Error: Object '{o.name}' can't be selected because it is not in View Layer '{layer_of()['name']}'!")
        S.active = o._h if o is not None else None
    selected = property(lambda self: __import__('bpy._scene', fromlist=['selected']).selected())


class LayerColl:
    """A collection as one view layer has it."""
    def __init__(self, c, uid=None, name=None): self.collection, self._u, self._name = c, _uid(uid), name or layer_of(None, uid)['name']
    name = property(lambda self: self.collection.name)
    @property
    def children(self): return LayerColls(self)
    def _is(self, what): return self.collection.name in layer_of(self._name, self._u)[what]
    def _put(self, what, on):
        names = [n for n in layer_of(self._name, self._u)[what] if n != self.collection.name]
        change(self._name, self._u, **{what: names + [self.collection.name] if on else names}); S.touch()
    @property
    def exclude(self): return self._is('exclude')
    @exclude.setter
    def exclude(self, v):
        self._put('exclude', v)
        gone = excluded(S.doc, self._u, self._name)
        for h in gone: S.selected.pop(h, None)
        if S.active in gone: S.active = None
    holdout = property(lambda self: self._is('holdout'), lambda self, v: self._put('holdout', v))
    indirect_only = property(lambda self: self._is('indirect'), lambda self, v: self._put('indirect', v))
    @property
    def hide_viewport(self): return self.collection.hide_viewport
    @hide_viewport.setter
    def hide_viewport(self, v): self.collection.hide_viewport = v
    is_visible = property(lambda self: not self.hide_viewport and not self.exclude)
    def visible_get(self): return self.is_visible
    def has_objects(self): return len(self.collection.objects) > 0
    def has_selected_objects(self, view_layer=None): return any(o._h in S.selected for o in self.collection.all_objects)
    def __eq__(self, o): return isinstance(o, LayerColl) and o.collection == self.collection and (o._u, o._name) == (self._u, self._name)
    __hash__ = None
class LayerColls(bpy_prop_collection):
    _what = 'LayerCollection.children'
    def __init__(self, p): self._p = p
    def _items(self): p = self._p; return [LayerColl(c, p._u, p._name) for c in p.collection.children]


def render_doc(name=None):
    """The document as a view layer (None: the current one) renders it: a changed copy, or the document itself if the layer changes nothing."""
    l = layer_of(name); now = data_of()['active']
    if l['name'] == now and not (l['exclude'] or l['holdout'] or l['indirect'] or l['override']): return S.doc
    doc = S.doc.snapshot(); layer = view_layer(l['name'])
    if l['name'] != now: doc.layer_settings(doc.current_scene(), 'switch', now, l['name'])
    for h in excluded(S.doc, None, l['name']): wrap(doc, h).hide_render = True
    for h in layer_flagged('holdout', layer): wrap(doc, h).is_holdout = True
    for h in layer_flagged('indirect', layer): wrap(doc, h).visible_camera = False
    if l['override'] and (m := doc.find('Material', l['override'])) is not None:
        for h in doc.scene_objects():
            o = wrap(doc, h); d = o.data if o.type in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'CURVES') else None
            if d is None: continue
            n = len(d.materials)
            for i in range(n): X.slot_override(o, i, None, True)
            X.material_slots(d, [m] * max(n, 1))
    return doc


def copy_scene(scene, kind, name=None):
    """`bpy.ops.scene.new`: an empty scene (NEW: default settings, EMPTY: these settings) or one with this one's contents,
    in new collections around the same objects (LINK_COPY) or around copies of them and their data (FULL_COPY)."""
    from ._blenddata import data
    uid = S.doc.scene_new(name or scene.name, None if kind == 'NEW' else scene._scene)
    new = S.scene(uid)
    if kind == 'EMPTY': new.world = None
    if kind in ('NEW', 'EMPTY'): return new
    if kind == 'FULL_COPY' and scene.world is not None: new.world = scene.world.copy()
    made = {}
    def object_for(o):
        if o not in made:
            n = made[o] = o.copy()
            if o.data is not None and o._get('data'): n._set('data', o.data.copy())
        return made[o]
    def fill(src, dst):
        for o in src.objects: dst.objects.link(object_for(o))
        for c in src.children:
            n = data.collections.new(c.name); n.hide_render = c.hide_render; n.hide_viewport = c.hide_viewport; dst.children.link(n); fill(c, n)
    if kind == 'LINK_COPY':  # the same collections and objects, linked to a second scene
        for o in scene.collection.objects: new.collection.objects.link(o)
        for c in scene.collection.children: new.collection.children.link(c)
    else: fill(scene.collection, new.collection)
    for o, n in made.items():
        if o.parent in made: n.parent = made[o.parent]; n.matrix_parent_inverse = o.matrix_parent_inverse
        for m in n.modifiers:
            t = m._get('object')
            if t and wrap(S.doc, t.h) in made: m._set('object', made[wrap(S.doc, t.h)])
    cam = scene.camera
    if cam is not None: new.camera = made.get(cam, cam)
    return new
