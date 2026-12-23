"""Rigs: nested bone collections, poses taken from actions, constraints that read actions, motion paths of bones."""
import math
from _xen3d_lazy import json, re
import _xen3d as X
from mathutils import Vector, Matrix, Quaternion
from . import _state as S
from ._rna import impl, cls, wrap, sub, free, bpy_prop_collection
from ._nla import _unique


# ---- bone collections ----
class BoneCollections(bpy_prop_collection):
    """The armature keeps the tree, the bones keep the names of their collections. All of them are listed level by level."""
    def __init__(self, a, every=False): self._a, self._every, self._what = a, every, 'BoneCollections'
    def _tree(self):
        t = json.loads(self._a._custom_get('_xen:collections') or 'null')
        if t is None:
            t = []
            for n, _ in X.bone_names(self._a): t += [c for c in sorted(X.Struct(self._a._doc, self._a._h, ('bone', n))._get('collections') or ()) if c not in t]
        return [{'n': c, 'v': True, 's': False, 'e': True, 'k': []} if isinstance(c, str) else c for c in t]
    def _write(self, t): self._a._custom_set('_xen:collections', json.dumps(t))
    def _flat(self, t=None):
        """(node, parent node) of every collection, level by level."""
        out = [(c, None) for c in (self._tree() if t is None else t)]
        for c, _ in out: out += [(k, c) for k in c['k']]
        return out
    def _names(self): return [c['n'] for c, p in self._flat() if self._every or p is None]
    def _wrap(self, n):
        c = self._a.__dict__.setdefault('_bcs', {})
        if n not in c: c[n] = free('BoneCollection', self._a._doc, _arm=self._a, _n=n)
        return c[n]
    def _items(self): return [self._wrap(n) for n in self._names()]
    def new(self, name, parent=None):
        t = self._tree(); f = self._flat(t); name = _unique(name, [c['n'] for c, _ in f]); new = {'n': name, 'v': True, 's': False, 'e': True, 'k': []}
        (t if parent is None else next(c for c, _ in f if c['n'] == parent._n)['k']).append(new); self._write(t); return self._wrap(name)
    def remove(self, bone_collection):
        """Its children take its place."""
        n = bone_collection._n; t = self._tree(); c, p = next((c, p) for c, p in self._flat(t) if c['n'] == n); l = p['k'] if p else t; i = l.index(c); act = self.active
        for b in bone_collection._members(): bone_collection.unassign(b)
        l[i:i + 1] = c['k']; self._write(t); self._a.__dict__.get('_bcs', {}).pop(n, None)
        if act is bone_collection: self.active = None
    def move(self, from_index, to_index): t = self._tree(); t.insert(to_index, t.pop(from_index)); self._write(t)
    @property
    def active(self): n = self._a._custom_get('_xen:collection'); return self._wrap(n) if n and n in BoneCollections(self._a, True)._names() else None
    @active.setter
    def active(self, c): self._a._custom_set('_xen:collection', c._n if c is not None else '')
    @property
    def active_name(self): c = self.active; return c._n if c is not None else ''
    @active_name.setter
    def active_name(self, n): self.active = self._wrap(n) if n in BoneCollections(self._a, True)._names() else None
    @property
    def active_index(self): n = BoneCollections(self._a, True)._names(); return n.index(self.active_name) if self.active_name in n else -1 if n else 0
    @active_index.setter
    def active_index(self, i): n = BoneCollections(self._a, True)._names(); self.active = self._wrap(n[i]) if 0 <= i < len(n) else None
    is_solo_active = property(lambda self: any(c['s'] for c, _ in self._flat()))
    def __eq__(self, o): return isinstance(o, BoneCollections) and o._a == self._a
    __hash__ = None


@impl('BoneCollection')
class BoneCollection:
    def _all(self): return BoneCollections(self._arm, True)
    def _node(self, t=None): return next((c, p) for c, p in self._all()._flat(t) if c['n'] == self._n)
    def _edit(self, f): c = self._all(); t = c._tree(); r = f(self._node(t)[0], t); c._write(t); return r
    @property
    def name(self): return self._n
    @name.setter
    def name(self, v):
        v = _unique(v, [n for n in self._all()._names() if n != self._n]); bones = self._members(); act = self._all().active is self; [self.unassign(b) for b in bones]; self._edit(lambda c, _: c.__setitem__('n', v)); k = self._arm.__dict__['_bcs']; k.pop(self._n, None); k[v] = self; self._n = v; [self.assign(b) for b in bones]
        if act: self._all().active = self
    def _flag(k): return property(lambda self: self._node()[0][k], lambda self, v: self._edit(lambda c, _: c.__setitem__(k, bool(v))))
    is_visible = _flag('v'); is_solo = _flag('s'); is_expanded = _flag('e'); is_editable = True; is_local_override = False
    @property
    def bones(self):
        """As in Blender, in edit mode still those from before it."""
        a = self._arm
        if a.is_editmode: h = S.__dict__.get('edit_collections', {}).get(a._h, {}); return [a.bones[n] for n in h.get(self._n, ()) if n in a.bones]
        return self._members()
    def _members(self): a = self._arm; return [b for b in (a.edit_bones if a.is_editmode else a.bones) if self._n in (b._get('collections') or ())]
    @property
    def bones_recursive(self): return [b for c in (self, *self._below()) for b in c.bones]
    def _below(self): return [x for c in self.children for x in (c, *c._below())]
    children = property(lambda self: [self._all()._wrap(c['n']) for c in self._node()[0]['k']]); index = property(lambda self: self._all().find(self._n))
    @property
    def parent(self): p = self._node()[1]; return self._all()._wrap(p['n']) if p else None
    @parent.setter
    def parent(self, p):
        if p is not None and (p is self or p in self._below()): raise RuntimeError(f"Error: Cannot make '{p.name}' a parent of '{self.name}': it is inside it")
        c = self._all(); t = c._tree(); n, old = self._node(t); (old['k'] if old else t).remove(n); (next(x for x, _ in c._flat(t) if x['n'] == p._n)['k'] if p is not None else t).append(n); c._write(t)
    @property
    def child_number(self): c, p = self._node(t := self._all()._tree()); return (p['k'] if p else t).index(c)
    @child_number.setter
    def child_number(self, i): f = self._all(); t = f._tree(); c, p = self._node(t); l = p['k'] if p else t; l.remove(c); l.insert(min(max(i, 0), len(l)), c); f._write(t)
    @property
    def is_visible_ancestors(self): p = self.parent; return p is None or p.is_visible and p.is_visible_ancestors
    is_visible_effectively = property(lambda self: self.is_solo if self._all().is_solo_active else self.is_visible and self.is_visible_ancestors)
    def assign(self, bone): b = getattr(bone, 'bone', bone); s = set(b._get('collections') or ()); had = self._n in s; b._set('collections', s | {self._n}); return not had
    def unassign(self, bone): b = getattr(bone, 'bone', bone); s = set(b._get('collections') or ()); had = self._n in s; b._set('collections', s - {self._n}); return had


# ---- poses from actions ----
_BONE = re.compile(r'pose\.bones\["((?:\\.|[^"\\])*)"\]\.?(.*)')
def bone_of(path):
    """(bone name, property) of a path into a pose, or (None, path)."""
    m = _BONE.fullmatch(path); return (m[1].replace('\\"', '"').replace('\\\\', '\\'), m[2]) if m else (None, path)
def slot_of(action, o):
    from ._anim import fitting_slot
    return fitting_slot(o, action) or next(iter(action._slots()), '')
def slerp(a, b, t):
    """As Blender blends poses: the quaternions are taken as they are, not made unit length first."""
    d = sum(x * y for x, y in zip(a, b))
    if d < 0: a = [-x for x in a]; d = -d
    if 1 - d > 1e-4: w = math.acos(min(d, 1.0)); s = math.sin(w); u, v = math.sin((1 - t) * w) / s, math.sin(t * w) / s
    else: u, v = 1 - t, t
    return [x * u + y * v for x, y in zip(a, b)]
def apply_action(o, action, factor=1.0, frame=0.0, bones=None):
    """Sets, or blends towards, the pose that `action` holds at `frame`; without `bones` the selected ones, or all if none is."""
    slot = slot_of(action, o); P = o.pose.bones; sel = {b.name for b in P if b.bone.select} if bones is None else set(bones); got = {}
    for i, (path, k, _g, s) in enumerate(X.curve_list(action)):
        n, prop = bone_of(path)
        if s != slot or n is None or sel and n not in sel or n not in P: continue
        got.setdefault((n, prop), {})[k] = X.curve_eval(sub(cls('FCurve'), action, ('fc', i), _a=action), frame)
    for (n, prop), v in got.items():
        b = P[n]
        try: old = b.path_resolve(prop)
        except ValueError: continue
        if not hasattr(old, '__len__') or isinstance(old, str): new = old + (v[0] - old) * factor if isinstance(old, float) and factor < 1 else type(old)(v[0]) if not isinstance(old, str) else old
        else:
            now = list(old); goal = [v.get(i, x) for i, x in enumerate(now)]; new = goal if factor >= 1 else slerp(now, goal, factor) if prop == 'rotation_quaternion' else [x + (y - x) * factor for x, y in zip(now, goal)]
        if prop[:1] == '[': b[json.loads(prop[1:-1])] = new
        elif '.' in prop: head, _, last = prop.rpartition('.'); setattr(b.path_resolve(head), last, new)
        else: setattr(b, prop, new)
    S.touch()


@impl('ActionConstraint')
class ActionConstraint:
    @property
    def action(self): v = self._get('action'); return wrap(self._doc, v.h) if isinstance(v, X.Handle) else None
    @action.setter
    def action(self, a):
        from ._anim import fitting_slot
        self._set('action', a); self._set('_slot', fitting_slot(self.id_data, a, self._get('_slot') or '') if a is not None else '')
    @property
    def action_slot(self): a = self.action; n = self._get('_slot'); return a.slots.get(n) if a and n else None
    @action_slot.setter
    def action_slot(self, s): self._set('_slot', s.identifier if s is not None else '')
    @property
    def action_slot_handle(self): s = self.action_slot; return s.handle if s else 0
    @action_slot_handle.setter
    def action_slot_handle(self, h): a = self.action; self.action_slot = next((s for s in a.slots if s.handle == h), None) if a else None
    last_slot_identifier = property(lambda self: self._get('_slot') or '')
    @property
    def action_suitable_slots(self): from ._anim import suitable; return suitable(self.id_data, self.action)


@impl('CopyRotationConstraint')
class CopyRotationConstraint:
    use_offset = property(lambda self: self.mix_mode != 'REPLACE', lambda self, v: setattr(self, 'mix_mode', 'OFFSET' if v else 'REPLACE'))


@impl('SplineIKConstraint')
class SplineIKConstraint:
    """`joint_bindings` places the joints along the curve by hand; empty, they are spread by length."""
    @property
    def joint_bindings(self): from ._nla import Numbers; return Numbers(self, 'joint_bindings')
    @joint_bindings.setter
    def joint_bindings(self, v): self._set('joint_bindings', [float(x) for x in v])


# ---- names of the other side ----
_DIGITS = re.compile(r'\.\d+$')
def flip(name, strip_digits=False):
    """The name with left and right swapped: `Arm.L` and `Arm.R`, `left_arm` and `right_arm`. Names of neither side come back as they are."""
    if len(name) < 3: return name
    m = _DIGITS.search(name); n, tail = (name[:m.start()], '' if strip_digits else m[0]) if m else (name, ''); swap = {'l': 'r', 'r': 'l', 'L': 'R', 'R': 'L'}
    if len(n) > 1:
        if n[-1] in swap and n[-2] in '. -_': return n[:-1] + swap[n[-1]] + tail if len(n) > 2 else n + tail
        if n[0] in swap and n[1] in '. -_': return swap[n[0]] + n[1:] + tail if len(n) > 2 else n + tail
    if len(n) > 5:
        for a, b in (('right', 'left'), ('left', 'right')):
            for f in (str, str.capitalize, str.upper):
                x, y = f(a), f(b)
                if n.startswith(x): return y + n[len(x):] + tail
                if n.endswith(x): return n[:-len(x)] + y + tail
            low = n.lower()
            if low.startswith(a): return b + n[len(a):] + tail
            if low.endswith(a): return n[:-len(a)] + b + tail
    return n + tail
