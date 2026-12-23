"""What Blender keeps in its window context and Xen3D's document does not: selection, active object, mode, text blocks."""
import json
import _xen3d as X

doc = X.Doc()
selected, hidden = {}, set()      # object handles; dicts keep the order of selection
active, mode = None, 'OBJECT'
active_collection = None
bones_selected = {}               # (armature handle) -> {bone name: True}
active_bone = {}
texts = {}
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
        if e['doc'] is o._doc and o._h not in e['done'] and X.Struct(o._doc, o._h)._get('type') == 'MESH':
            e['done'].add(o._h); X.adopt_mesh(o._doc, o._h, X.eval_mesh(e['base'], o._h, render))


def blend_path():
    """The path scripts see: the .blend they opened or saved to, though the data lies in the .xen beside it."""
    return shown_path or doc.filepath


def reset():
    """Forget everything that belonged to the previous file."""
    global active, mode, active_collection, version
    selected.clear(); hidden.clear(); bones_selected.clear(); active_bone.clear(); texts.clear(); fake_users.clear(); _eval.clear(); problems.clear()
    active, mode, active_collection = None, 'OBJECT', None; version += 1
    from . import _rna
    _rna._live.clear()


def scene():
    from . import _rna
    return _rna.sub(_rna.cls('Scene'), X.Struct(doc), ('settings', 'Scene'))


def save_state():
    """Selection, text blocks and fake users travel in the scene's hidden custom properties."""
    names = lambda hs: [n for h in hs if (n := _name(h))]
    s = {'selected': names(selected), 'active': _name(active), 'hidden': names(hidden), 'texts': {k: {'text': t.as_string(), 'module': t.use_module, 'fake': True} for k, t in texts.items()}, 'fake': sorted([h >> 56, _name(h)] for h in fake_users if _name(h))}
    X.Struct(doc)._custom_set('_xen:state', json.dumps(s))


def _name(h):
    if h is None: return None
    s = X.Struct(doc, h); return s._get('name') if s._alive() else None


def load_state():
    global active
    from . import _rna, _data
    raw = X.Struct(doc)._custom_get('_xen:state')
    if not raw: return
    s = json.loads(raw); find = lambda n: doc.find('Object', n) if n else None
    for n in s['selected']:
        if (h := find(n)) is not None: selected[h] = True
    active = find(s['active']); hidden.update(h for n in s['hidden'] if (h := find(n)) is not None)
    for k, t in s['texts'].items(): x = _data.new_text(k); x.write(t['text']); x.use_module = t['module']
    for k, n in s['fake']:
        if (h := doc.find(_rna.KINDS[k], n)) is not None: fake_users.add(h)
