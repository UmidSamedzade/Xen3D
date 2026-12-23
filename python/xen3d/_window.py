"""What the editor window (`xen view`, crates/xen-view) calls: the window draws and listens, everything that changes the
document happens here, through the same operators and properties that scripts use.

`call(name, json)` runs one of the functions marked `@_cmd`; their arguments and results are JSON. Datablocks are given as
handles (`o._h`), None is the scene.
"""
import json, os, sys, traceback
import bpy
import _xen3d as X
from bpy import _state as S
from bpy._rna import wrap

_CMDS = {}
def _cmd(f): _CMDS[f.__name__.rstrip('_')] = f; return f
def call(name, args): return json.dumps(_CMDS[name](**json.loads(args)))


class _Area:
    """Stands for the 3D view, so that operators take the pivot of the tool settings."""
    type = 'VIEW_3D'; spaces = ui_type = None
_AREA = _Area()


# ---- what the window shows besides the document ----
def _alive(h): return h is not None and X.Struct(S.doc, h)._alive()
@_cmd
def state():
    t = S.scene().tool_settings; o = wrap(S.doc, S.active) if _alive(S.active) else None; ks = S.scene().keying_sets_all.active; c = S.active_collection
    return {'mode': S.mode, 'active': S.active if o else None, 'selected': [h for h in S.selected if _alive(h)], 'hidden': [h for h in S.hidden if _alive(h)],
            'bones': [[h, list(b.items())] for h, b in S.bones_selected.items() if isinstance(h, int) and b], 'active_bone': [[h, n] for h, n in S.active_bone.items() if n and isinstance(h, int)],
            'edited': [x._h for x in _edited()] if S.mode == 'EDIT' and o is not None and o.type == 'MESH' else [S.active] if o else [],
            'keying_set': ks.bl_label if ks is not None else '', 'orient': S.scene().transform_orientation_slots[0].type, 'path': S.blend_path() or '', 'copied': bool(S.__dict__.get('pose_copied')),
            'collection': c if isinstance(c, int) else getattr(c, '_h', None), 'undo': _undo[_at].label if _undo and _at > 0 else '', 'redo': _undo[_at + 1].label if _at + 1 < len(_undo) else '', 'dirty': bool(_undo) and _undo[_at].id != _saved, 'scene': S.doc.current_scene(), 'has_file': bool(S.blend_path())}
def _edited(): from bpy._ops.mesh import _edited as f; return f()


# ---- undo: whole documents, which share all that did not change ----
class _Step:
    count = 0
    def __init__(self, label):
        _Step.count += 1; self.id = _Step.count; self.label = label; self.doc = S.doc.snapshot(); self.keep()
    def keep(self): self.s = {k: _copied(getattr(S, k)) for k in _KEPT}; self.edit = {k: _copied(S.__dict__.get(k)) for k in ('edit_collections',)}
    def back(self):
        path = S.shown_path; file = S.doc.filepath; S.doc.replace(self.doc)
        from bpy import _rna
        _rna._live.clear(); S._eval.clear(); S.version += 1
        for k in _KEPT: v = getattr(S, k); (v.clear(), v.update(_copied(self.s[k]))) if isinstance(v, (dict, set)) else setattr(S, k, self.s[k])
        for k, v in self.edit.items(): S.__dict__[k] = _copied(v) or {}
        S.shown_path = path; S.doc.filepath = file; S._seen = S.doc.writes
_KEPT = ('selected', 'hidden', 'active', 'mode', 'active_collection', 'bones_selected', 'active_bone', 'fake_users')
def _copied(v): return {k: dict(x) if isinstance(x, dict) else x for k, x in v.items()} if isinstance(v, dict) else set(v) if isinstance(v, set) else v
_undo, _at, _saved, _base = [], -1, 0, None
_MOST = 128


@_cmd
def push(label):
    """Ends a change: from here `undo` comes back to what was before it."""
    global _at
    S.fresh(); del _undo[_at + 1:]; _undo.append(_Step(label)); del _undo[:-_MOST]; _at = len(_undo) - 1
def _start(saved=True):
    global _saved, _base
    _undo.clear(); _base = None; push('Open'); _saved = _undo[0].id if saved else 0
@_cmd
def undo(steps=1):
    """Goes back so many steps, or forward again with a negative number. Returns the label of the last one, or None at the end."""
    global _at
    to = min(max(_at - steps, 0), len(_undo) - 1)
    if to == _at: return None
    label = _undo[_at if steps > 0 else to].label; frame = S.doc.frame; _at = to; _undo[_at].back(); _undo[_at].doc.frame == frame or S.touch(); return label


# ---- running operators ----
def _said(e):
    s = str(e).strip(); return s[7:] if s.startswith('Error: ') else s or type(e).__name__
def _run(name, kw):
    f = bpy.ops
    for p in name.split('.'): f = getattr(f, p)
    with bpy.context.temp_override(area=_AREA): r = f(**{k: tuple(v) if isinstance(v, list) else v for k, v in kw.items()})
    return 'FINISHED' in r
@_cmd
def op(name, kw={}, label=None):
    """Runs an operator and keeps an undo step if it did something."""
    before = _Step('')
    try: done = _run(name, kw)
    except BaseException:
        before.back(); raise
    if done: push(label or name)
    return done


# ---- changes under the hand: always from the same start, so that nothing adds up ----
@_cmd
def begin():
    global _base
    S.fresh(); _base = _Step('')
@_cmd
def apply(steps):
    """`steps`: [operator, arguments] each, run on the state that `begin` kept."""
    _base.back(); return all([_run(n, k) for n, k in steps])
@_cmd
def cancel():
    global _base
    if _base is not None: _base.back()
    _base = None
@_cmd
def commit(label, autokey=None):
    """Ends the change; `autokey` names what moved, for automatic keys: location, rotation, scale."""
    global _base
    _base = None; n = auto_key(autokey) if autokey else 0; push(label); return n


# ---- properties ----
def _owner(h, path=''):
    o = S.scene() if h is None else wrap(S.doc, h)
    return o.path_resolve(path) if path else o
def _put(o, name, value, index):
    if index is not None: getattr(o, name)[index] = value; return
    now = getattr(o, name, None)
    if isinstance(value, dict): value = wrap(S.doc, value['h']) if value.get('h') is not None else None
    elif isinstance(value, list) and isinstance(now, (set, frozenset)): value = set(value)
    setattr(o, name, value)
@_cmd
def set_(h, path, name, value, index=None):
    """Sets a property as `owner.path.name[index] = value` does; `push` ends the change."""
    _put(_owner(h, path), name, value, index); S.fresh()
@_cmd
def set_many(items):
    for i in items: _put(_owner(i['h'], i.get('path', '')), i['name'], i['value'], i.get('index'))
    S.fresh()
@_cmd
def custom(h, path, name, value): o = _owner(h, path); o[name] = value; S.fresh()
@_cmd
def custom_remove(h, path, name): del _owner(h, path)[name]; S.fresh()
@_cmd
def key_property(h, path, name, index=-1, delete=False):
    """A key for one property at the current frame, or that key removed."""
    o = S.scene() if h is None else wrap(S.doc, h); p = f'{path}.{name}' if path else name; k = {} if index is None or index < 0 else {'index': index}
    ok = (o.keyframe_delete if delete else o.keyframe_insert)(p, **k); S.fresh(); return bool(ok)
@_cmd
def choices(h, path, name):
    """What an enum offers here, which may depend on other settings."""
    o = _owner(h, path); p = o.bl_rna.properties.get(name) if hasattr(o, 'bl_rna') else None
    return [] if p is None else [i if isinstance(i, str) else i.identifier for i in getattr(p, 'enum_items', ())]
@_cmd
def driver(h, path, name, index=-1, expression=None):
    """A scripted driver on a property, or with no expression its removal."""
    o = S.scene() if h is None else wrap(S.doc, h); p = f'{path}.{name}' if path else name
    if expression is None: o.driver_remove(p, index)
    else:
        f = o.driver_add(p, index)
        for x in (f if isinstance(f, list) else [f]): x.driver.expression = expression
    S.fresh()


# ---- selection ----
@_cmd
def select(handles, how='set', active=None):
    """`how`: set, add, remove, toggle."""
    if how == 'set': S.selected.clear()
    for h in handles:
        if how == 'remove' or how == 'toggle' and h in S.selected: S.selected.pop(h, None)
        else: S.selected[h] = True
    if active is not None: S.active = active
@_cmd
def select_bones(arm, names, how='set', active=None, flags=7):
    """Bones of an armature; `flags`: 1 the bone, 2 its head, 4 its tail."""
    s = S.bones_selected.setdefault(arm, {})
    if how == 'set': s.clear()
    for n in names:
        if how == 'remove' or how == 'toggle' and s.get(n, 0) & flags == flags: f = s.get(n, 0) & ~flags
        else: f = s.get(n, 0) | flags
        if f and flags == 7 and how in ('remove', 'toggle') and f != 7: f = 0
        if f: s[n] = f
        else: s.pop(n, None)
    if S.mode == 'EDIT': _joints(arm)
    if active is not None: S.active_bone[arm] = active
def _joints(arm):
    """In edit mode connected ends are one, and a bone with both ends chosen is chosen."""
    s = S.bones_selected[arm]; a = wrap(S.doc, arm)
    for b in a.edit_bones:
        if b.use_connect and b.parent is not None:
            if s.get(b.name, 0) & 2: s[b.parent.name] = s.get(b.parent.name, 0) | 4
            elif s.get(b.parent.name, 0) & 4: s[b.name] = s.get(b.name, 0) | 2
    for n, f in list(s.items()): s[n] = f | 1 if f & 6 == 6 else f & ~1
@_cmd
def select_parts(items, kind, how='set'):
    """Elements of meshes in edit mode; `items`: [object, indices] each, `kind`: 0 vertices, 1 edges, 2 faces."""
    import numpy as np
    from bpy._ops.select import KINDS, _put as put, _hidden
    chosen = {h: i for h, i in items}
    for o in _edited():
        m = o.data; on = X.mesh_array(m, KINDS[kind]).astype(bool); i = np.array(chosen.get(o._h, []), 'i8')
        if how == 'set': on[:] = False
        if how == 'toggle' and len(i): on[i] = ~on[i]
        elif len(i): on[i] = how != 'remove'
        put(m, kind, on)
    if how != 'remove' and len(items) == 1: S.active = items[0][0]


@_cmd
def motion():
    """Motion paths that were worked out: points in the world."""
    out = []
    for o in S.scene().objects:
        for x in (o, *(o.pose.bones if o.type == 'ARMATURE' else ())):
            if (p := x.motion_path) is not None: out.append([list(q.co) for q in p.points])
    return out


# ---- keys ----
@_cmd
def auto_key(what):
    """Keys for what a transform changed, if automatic keys are on. Returns how many things were keyed."""
    t = S.scene().tool_settings
    if not t.use_keyframe_insert_auto or S.mode not in ('OBJECT', 'POSE'): return 0
    if t.use_keyframe_insert_keyingset and S.scene().keying_sets_all.active is not None: bpy.ops.anim.keyframe_insert(); return 1
    replace = t.auto_keying_mode == 'REPLACE_KEYS'; n = 0
    for x in ([b for b in bpy.context.object.pose.bones if b.select] if S.mode == 'POSE' else bpy.context.selected_objects):
        for w in what:
            p = w if w != 'rotation' else {'QUATERNION': 'rotation_quaternion', 'AXIS_ANGLE': 'rotation_axis_angle'}.get(x.rotation_mode, 'rotation_euler')
            if replace and not _keyed(x, p): continue
            x.keyframe_insert(p, group=x.name if S.mode == 'POSE' else 'Object Transforms'); n += 1
    S.fresh(); return n
def _keyed(x, p):
    o = x.id_data; a = o.animation_data; p = x.path_from_id(p); f = round(S.doc.frame)
    return a is not None and a.action is not None and any(c.data_path == p and any(abs(k.co[0] - f) < .5 for k in c.keyframe_points) for c in a.action_curves())
def _curve(h, i):
    from bpy._ops.keys import Curve
    from bpy._rna import sub, cls
    a = wrap(S.doc, h); return Curve(sub(cls('FCurve'), a, ('fc', i), _a=a), None, '', 0)
@_cmd
def key_select(items, how='set', every=()):
    """Keys by [action, curve, key, part]; part: 1 left handle, 2 the key with its handles, 4 right handle. With `set`, all other keys of the curves in `every` ([action, curve]) are let go."""
    want = {}
    for h, c, k, p in items: want.setdefault((h, c), {})[k] = 7 if p == 2 else p
    for h, c in {*map(tuple, every), *want} if how == 'set' else want:
        x = _curve(h, c); w = want.get((h, c), {}); changed = False
        for i, k in enumerate(x.k):
            now = k[7]; p = w.get(i, 0)
            new = p if how == 'set' else now | p if how == 'add' else now & ~p if how == 'remove' else (now & ~p if now & p == p else now | p) if p else now
            if new != now: k[7] = new; changed = True
        if changed: X.curve_keys(x.fc, [tuple(k) for k in x.k], False)
@_cmd
def key_move(curves, dt=0.0, dv=0.0, scale=1.0, pivot=0.0, vscale=1.0, vpivot=0.0, snap=True):
    """Moves the selected keys of the curves ([action, curve]) of the state that `begin` kept: in time, then in value; handles that are chosen alone move alone."""
    from bpy._ops.keys import merge, shift
    _base.back()
    for h, i in curves:
        c = _curve(h, i); hit = False
        for k in c.k:
            f = k[7]
            if f & 2:
                hit = True; t, v = k[0]; nt = pivot + (t - pivot) * scale + dt; nv = vpivot + (v - vpivot) * vscale + dv
                if snap and scale != 1.0: nt = round(nt)
                for s in (1, 2): k[s] = (t + (k[s][0] - t) * abs(scale), v + (k[s][1] - v) * vscale)
                if scale < 0: k[1], k[2] = (2 * t - k[2][0], k[2][1]), (2 * t - k[1][0], k[1][1]); k[5], k[6] = k[6], k[5]
                shift(k, nt - t, nv - v)
            elif f & 5:
                hit = True
                for s, bit, ty in ((1, 1, 5), (2, 4, 6)):
                    if f & bit:
                        x, y = k[s]; k[s] = (min(x + dt, k[0][0]) if s == 1 else max(x + dt, k[0][0]), y + dv)
                        if k[ty] in ('AUTO', 'AUTO_CLAMPED'): k[5] = k[6] = 'ALIGNED'
                        elif k[ty] == 'VECTOR': k[ty] = 'FREE'
                        if k[ty] == 'ALIGNED' and not f & (5 - bit) and k[11 - ty] == 'ALIGNED': _align(k, s)
        if hit: merge(c); c.save()
    S.touch()
def _align(k, s):
    """The other handle keeps its length and lies in line."""
    a = (k[s][0] - k[0][0], k[s][1] - k[0][1]); o = 3 - s; b = (k[o][0] - k[0][0], k[o][1] - k[0][1]); n = (a[0] ** 2 + a[1] ** 2) ** .5; l = (b[0] ** 2 + b[1] ** 2) ** .5
    if n > 1e-9: k[o] = (k[0][0] - a[0] / n * l, k[0][1] - a[1] / n * l)
@_cmd
def curve_set(items, name, value):
    """mute, lock, hide or select of curves ([action, curve])."""
    from bpy._rna import sub, cls
    for h, i in items: a = wrap(S.doc, h); setattr(sub(cls('FCurve'), a, ('fc', i), _a=a), name, value)
    S.fresh()
@_cmd
def frame(f, sub=0.0): S.scene().frame_set(int(f), subframe=sub)
@_cmd
def markers(action, frame=0, by=0, how='set', name=''):
    """Timeline markers: add, select (the one at `frame`), move the selected `by` frames, delete them, rename."""
    m = S.scene().timeline_markers
    if action == 'add': bpy.ops.marker.add(); return
    if action == 'delete': bpy.ops.marker.delete(); return
    if action == 'move': _base and _base.back(); bpy.ops.marker.move(frames=by); return
    if action == 'rename': bpy.ops.marker.rename(name=name); return
    for x in m:
        hit = x.frame == frame
        x.select = hit if how == 'set' else x.select ^ hit


# ---- actions and NLA ----
@_cmd
def action_set(h, action):
    """Gives a datablock an action by handle; None takes it away."""
    o = _owner(h); o.animation_data_create(); o.animation_data.action = wrap(S.doc, action) if action is not None else None; S.touch()
@_cmd
def action_new(h, name):
    o = _owner(h); o.animation_data_create(); a = bpy.data.actions.new(name); o.animation_data.action = a; S.touch(); return a._h
@_cmd
def strip_set(h, track, strip, name, value):
    t = _owner(h).animation_data.nla_tracks[track]; setattr(t.strips[strip] if strip is not None else t, name, value); S.touch()
@_cmd
def strip_move(h, track, strip, by):
    """Moves a strip in time, from where `begin` found it, unless another is in the way."""
    _base.back(); s = _owner(h).animation_data.nla_tracks[track].strips[strip]; n = s.frame_end - s.frame_start; a = s.frame_start + by; s.frame_end = max(s.frame_end, a + n); s.frame_start = a; s.frame_end = a + n; S.touch()


# ---- outliner ----
@_cmd
def rename(h, path, name): _owner(h, path).name = name; S.fresh()
@_cmd
def collection_move(objects, to):
    """Objects leave their collections for one, None being the scene's own."""
    c = wrap(S.doc, to) if to is not None else S.scene().collection
    for h in objects:
        o = wrap(S.doc, h); old = list(o.users_collection)
        if c not in old: c.objects.link(o)
        for x in old:
            if x != c: x.objects.unlink(o)
    S.fresh()
@_cmd
def collection_new(name, parent, objects=()):
    c = bpy.data.collections.new(name); (wrap(S.doc, parent) if parent is not None else S.scene().collection).children.link(c); objects and collection_move(objects, c._h); S.fresh(); return c._h
@_cmd
def collection_remove(h):
    """Its objects and children go to the scene's own collection unless they are elsewhere too."""
    c = wrap(S.doc, h); root = S.scene().collection
    for o in list(c.objects):
        if len(o.users_collection) == 1: root.objects.link(o)
    for k in list(c.children):
        c.children.unlink(k); k.name in root.children or root.children.link(k)
    bpy.data.collections.remove(c); S.fresh()
@_cmd
def parent(child, to, keep=True):
    """Hangs an object under another, staying where it is."""
    o = wrap(S.doc, child); w = o.matrix_world.copy(); o.parent = wrap(S.doc, to) if to is not None else None
    if to is not None: o.matrix_parent_inverse = o.parent.matrix_world.inverted()
    S.fresh(); o.matrix_world = w; S.fresh()
@_cmd
def make_active(collection):
    from bpy._layers import LayerColl
    if collection is None: S.active_collection = None
    else: bpy.context.view_layer.active_layer_collection = next((c for c in _walk(bpy.context.view_layer.layer_collection) if c.collection._h == collection), LayerColl(wrap(S.doc, collection)))
def _walk(c):
    yield c
    for k in c.children: yield from _walk(k)
@_cmd
def material_new(h):
    m = bpy.data.materials.new('Material'); o = wrap(S.doc, h); m.use_nodes = True
    if len(o.material_slots): o.material_slots[o.active_material_index].material = m
    else: o.data.materials.append(m)
    S.fresh(); return m._h
@_cmd
def material_set(h, slot, material):
    o = wrap(S.doc, h); m = wrap(S.doc, material) if material is not None else None
    if len(o.material_slots): o.material_slots[slot].material = m
    else: o.data.materials.append(m)
    S.fresh()
@_cmd
def node_input(h, node, index, value, part=None):
    """The value of a node's input; `h`: the material, world or node group."""
    o = wrap(S.doc, h); i = getattr(o, 'node_tree', o).nodes[node].inputs[index]
    if part is None: i.default_value = value
    else: i.default_value[part] = value
    S.fresh()
@_cmd
def bone_collection(arm, name, key, value): setattr(wrap(S.doc, arm).collections_all[name], key, value); S.fresh()
@_cmd
def python(code):
    """A line of Python, as typed into the search box with a leading `>`; returns what it printed or its value."""
    import io, contextlib
    out = io.StringIO(); ns = _NS
    with contextlib.redirect_stdout(out):
        try: r = eval(compile(code, '<window>', 'eval'), ns)
        except SyntaxError: exec(compile(code, '<window>', 'exec'), ns); r = None
    S.fresh(); push('Python'); return out.getvalue() + (repr(r) if r is not None else '')
_NS = {'bpy': bpy, '__name__': '__main__'}
@_cmd
def operators():
    """Every operator that can run, for the search box, with its properties."""
    from bpy._ops.base import _impl, _table, _VIEW
    t = _table(); return [[n, {k: [d['type'], d.get('default'), d.get('items')] for k, d in t.get(n, {}).items()}] for n in sorted(_impl) if n in t and n.split('.')[0] not in _VIEW]
@_cmd
def possible(names):
    """Which of these operators may run now."""
    from bpy._ops.base import _impl, _poll
    return [n for n in names if n in _impl and _poll(_impl[n]) is None]


# ---- files ----
_SCENES = ('.blend', '.xen')
@_cmd
def open_(path):
    """Opens a scene, or starts an empty one with what another format holds."""
    global _source
    from . import session
    e = os.path.splitext(path)[1].lower()
    if not path: session.reset(empty=False)
    elif e in _SCENES: session.open(path)
    elif not os.path.isfile(path): raise RuntimeError(f'{path}: no such file')
    else: session.reset(); session.import_file(path); S.selected.clear()
    _source = os.path.abspath(path) if path else ''
    _start()
_source = ''
@_cmd
def import_file(path):
    from . import session
    names = session.import_file(path); push('Import'); return names
@_cmd
def append(path):
    """Everything of another scene file, added to this one."""
    with bpy.data.libraries.load(path) as (a, b): b.objects = list(a.objects)
    S.selected.clear()
    for o in b.objects:
        if o is not None: bpy.context.collection.objects.link(o); S.selected[o._h] = True; S.active = o._h
    S.touch(); push('Append')
@_cmd
def export_file(path, selected=False):
    from . import session
    return session.export_file(path, list(bpy.context.selected_objects) if selected else None)
@_cmd
def save(path=None):
    """Returns the file that was written: never a .blend, but the .xen beside it."""
    global _saved, _source
    from bpy import _files
    out = _files.save_file(path or S.blend_path()); _saved = _undo[_at].id; _source = path or S.blend_path(); return out
@_cmd
def saving():
    """Puts selection and texts into the document, for a copy that the window writes itself."""
    S.save_state()
@_cmd
def recover(path, name):
    """Opens a copy that was saved on its own, under the name of the file it is of; it counts as unsaved."""
    from . import session
    session.open(path); S.shown_path = name; S.doc.filepath = name or None
    if name: S.doc.filepath = name if name.lower().endswith('.xen') else os.path.splitext(name)[0] + '.xen'
    _start(saved=False)
@_cmd
def source():
    """The files whose change on disk means that the scene changed."""
    if not _source: return []
    return [_source, os.path.splitext(_source)[0] + '.xen'] if _source.lower().endswith('.blend') else [_source]


def main(argv=None):
    """`python -m xen3d._window`: the arguments of `xen view`."""
    try: X.window(call, list(sys.argv[1:] if argv is None else argv)); return 0
    except X.Error as e: print(f'xen: {e}', file=sys.stderr); return 3
    except ValueError as e: print(f'xen: {e}', file=sys.stderr); return 2


if __name__ == '__main__':
    r = main(); sys.stdout.flush(); sys.stderr.flush(); sys.exit(r)
