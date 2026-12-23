"""What Blender keeps in its window context and Xen3D's document does not: selection, active object, mode, text blocks."""
from _xen3d_lazy import json
import _xen3d as X

doc = X.Doc()
selected, hidden = {}, set()      # object handles; dicts keep the order of selection
active, mode = None, 'OBJECT'
active_collection = None          # the collection new objects go to; None: the scene's own
bones_selected = {}               # (armature handle) -> {bone name: 1 the bone | 2 its head | 4 its tail}
active_bone = {}
texts = {}
tools = {}                        # the tool settings
fake_users = set()
shown_path = ''
_seen = -1
version = 0                       # raised by every scene update; evaluated copies older than this are stale
_eval = {}
driver_namespace = {}
problems = set()


def touch():
    """The scene was updated: refresh matrices, animation and drivers."""
    global version, _seen
    import sys
    python_drivers()
    for p in doc.update():
        if p not in problems: problems.add(p); print(f'xen3d: {p}', file=sys.stderr)
    version += 1; _seen = doc.writes


def python_drivers(frame=None):
    """Works out the drivers whose expressions call functions of `bpy.app.driver_namespace` or use other Python."""
    from . import _anim
    if X.has_drivers(doc): _anim.python_drivers(doc, doc.frame if frame is None else frame)


def fresh():
    """Updates the scene if anything was written since the last update."""
    if doc.writes != _seen or driver_namespace: touch()  # its functions may read anything


def evaluated(render=False):
    """A copy of the document; objects get their modifiers applied when their data is asked for (eval_object)."""
    e = _eval.get(render)
    if e is None or e['version'] != version: e = _eval[render] = {'version': version, 'base': doc.snapshot(), 'doc': doc.snapshot(), 'done': set()}
    return e['doc']


def eval_object(o):
    """Gives an evaluated object its evaluated mesh, once."""
    for render, e in _eval.items():
        if e['doc'] is o._doc and o._h not in e['done']:
            k = X.Struct(o._doc, o._h)._get('type')
            if k == 'MESH': e['done'].add(o._h); X.adopt_mesh(o._doc, o._h, X.eval_mesh(e['base'], o._h, render))
            elif k in ('LATTICE', 'VOLUME') and X.modifier_names(o): e['done'].add(o._h); (X.eval_lattice if k == 'LATTICE' else X.eval_volume)(e['base'], o._h, o._doc)


def blend_path():
    """The path scripts see: the .blend they opened or saved to, though the data lies in the .xen beside it."""
    return shown_path or doc.filepath


def reset():
    """Forget everything that belonged to the previous file."""
    global active, mode, active_collection, version
    selected.clear(); hidden.clear(); bones_selected.clear(); active_bone.clear(); texts.clear(); tools.clear(); _by_scene.clear(); fake_users.clear(); _eval.clear(); problems.clear()
    active, mode, active_collection = None, 'OBJECT', None; version += 1
    from . import _rna
    _rna._live.clear()


def scene(uid=None):
    from . import _rna
    u = doc.current_scene() if uid is None else uid
    return _rna.sub(_rna.cls('Scene'), X.Struct(doc), ('scene', u, 'settings', 'Scene'))


_by_scene = {}                    # (selected, active, active collection) of the scenes not shown


def activate(uid):
    """Makes another scene of the file the current one; each keeps its own selection."""
    global active, active_collection
    old = doc.current_scene()
    if old == uid: return
    _by_scene[old] = (dict(selected), active, active_collection)
    doc.scene_activate(uid)
    if uid in _by_scene: s, active, active_collection = _by_scene.pop(uid)
    else: s, active, active_collection = {h: True for h in selected if h in set(doc.scene_objects(uid))}, None, None; first_collection()
    selected.clear(); selected.update(s)
    touch()


def save_state():
    """Selection, text blocks and fake users travel in the scene's hidden custom properties."""
    names = lambda hs: [n for h in hs if (n := _name(h))]
    s = {'selected': names(selected), 'active': _name(active), 'collection': _name(active_collection), 'hidden': names(hidden), 'texts': {k: {'text': t.as_string(), 'module': t.use_module, 'fake': True} for k, t in texts.items()}, 'fake': sorted([h >> 56, _name(h)] for h in fake_users if _name(h))}
    X.Struct(doc)._custom_set('_xen:state', json.dumps(s))


def _name(h):
    if h is None: return None
    s = X.Struct(doc, h); return s._get('name') if s._alive() else None


def first_collection():
    "As after opening a file: the first collection below the scene is the active one."
    global active_collection
    c = scene().collection.children; active_collection = c[0]._h if len(c) else None


def load_state():
    global active, active_collection
    first_collection()
    from . import _rna, _data
    raw = X.Struct(doc)._custom_get('_xen:state')
    if not raw: return
    s = json.loads(raw); find = lambda n: doc.find('Object', n) if n else None
    if 'collection' in s: active_collection = doc.find('Collection', s['collection']) if s['collection'] else None
    for n in s['selected']:
        if (h := find(n)) is not None: selected[h] = True
    active = find(s['active']); hidden.update(h for n in s['hidden'] if (h := find(n)) is not None)
    for k, t in s['texts'].items(): x = _data.new_text(k); x.write(t['text']); x.use_module = t['module']
    for k, n in s['fake']:
        if (h := doc.find(_rna.KINDS[k], n)) is not None: fake_users.add(h)
