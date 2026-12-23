"""Operators on an armature in edit mode, and on its bone collections."""
from .base import *
from .base import op as _op
from .objects import _pick
from .._rigs import flip
import functools
ED = 'EDIT_ARM'
def op(name, mode=None):
    """Bones that an operator adds or moves to other parents end up behind these."""
    def deco(f):
        def run(*a, **kw):
            try: return f(*a, **kw)
            finally: o = _active(); o is not None and o.type == 'ARMATURE' and X.bones_in_order(o.data)
        _op(name, mode)(functools.wraps(f)(run)); return f
    return deco


# ---- helpers ----
def arm(): return _active().data
def bones(): return list(arm().edit_bones)
def seen(): return [e for e in arm().edit_bones if not e.hide]
def picked(): return [e for e in seen() if e.select]
def mark(e, on): e.select = e.select_head = e.select_tail = bool(on)
def only(names):
    """Selects these bones and no others; the joints where connected bones meet are shared."""
    names = set(names); l = bones()
    for e in l: mark(e, e.name in names)
    joints(l)
def just(names):
    """The same, joint by joint: ends of other bones at the same place stay unselected."""
    names = set(names); [mark(e, e.name in names) for e in bones()]
def joints(l=None):
    l = bones() if l is None else l; tail = {e.name: e.select_tail for e in l}; con = [(e, e.parent) for e in l if e.use_connect and e.parent is not None]
    for e, p in con:
        if e.select_head and e.select and not tail[p.name]: p.select_tail = True; tail[p.name] = True
    for e, p in con: e.select_head = tail[p.name]
def tips(): return [e for e in seen() if e.select_tail and not e.select or e.select]
def copy_of(e, name):
    n = arm().edit_bones.new(name); n.head, n.tail, n.roll = e.head.copy(), e.tail.copy(), e.roll
    X.bone_like(arm(), n.name, e.name); return n
def kids(e, l): return [x for x in l if x.parent == e]
def chainable(e): return e.use_connect and e.parent is not None
def cursor(): from .._scene import context; o = _active(); return o.matrix_world.inverted() @ context.scene.cursor.location
def unique(name, have):
    if name not in have: return name
    b, _, d = name.rpartition('.'); b = b if d.isdigit() and b else name; i = 1
    while f'{b}.{i:03d}' in have: i += 1
    return f'{b}.{i:03d}'
def rename(pairs, collection):
    """Gives several bones new names at once, so that two can trade theirs."""
    pairs = [(b, n) for b, n in pairs if b.name != n]
    for b, _ in pairs: b.name = f'{b.name}\x01'[:63]
    have = {b.name for b in collection}
    for b, n in pairs:
        if n in have: n = unique(n, have | {n + '.001'})
        b.name = n; have.add(n)


# ---- selecting ----
@op('armature.select_all', ED)
def _(action='TOGGLE'):
    l = seen(); on = [e.name for e in l if e.select]
    if action == 'TOGGLE': action = 'DESELECT' if any(e.select or e.select_head or e.select_tail for e in l) else 'SELECT'
    only(_pick(action, on, [e.name for e in l]))
@op('armature.select_hierarchy', ED)
def _(direction='PARENT', extend=False):
    a = arm().edit_bones.active
    if a is None: return NO
    n = a.parent if direction == 'PARENT' else next((c for c in kids(a, seen()) if c.use_connect), None) or next(iter(kids(a, seen())), None)
    if n is None or n.hide: return NO
    only({n.name} | ({e.name for e in picked()} if extend else set())); arm().edit_bones.active = n
@op('armature.select_more', ED)
def _(): s = {e.name for e in picked()}; only(s | {e.name for e in seen() if chainable(e) and e.parent.name in s} | {e.parent.name for e in seen() if chainable(e) and e.name in s})
@op('armature.select_less', ED)
def _(): s = {e.name for e in picked()}; l = seen(); only(s - {e.name for e in l if chainable(e) and e.parent.name not in s} - {e.parent.name for e in l if chainable(e) and e.name not in s})
def linked(names, forks=False):
    """Bones reached over connected joints; with `forks` also over other parents."""
    l = seen(); near = {}
    for e in l:
        if e.parent is not None and (forks or e.use_connect): near.setdefault(e.name, []).append(e.parent.name); near.setdefault(e.parent.name, []).append(e.name)
    out, todo = set(names), list(names)
    while todo:
        for n in near.get(todo.pop(), ()):
            if n not in out: out.add(n); todo.append(n)
    return out
@op('armature.select_linked', ED)
def _(all_forks=False): only(linked([e.name for e in picked()]))
@op('armature.select_mirror', ED)
def _(extend=False, only_active=False):
    a = arm().edit_bones; s = {e.name for e in picked()}; act = a.active; n = {flip(x) for x in ([act.name] if only_active and act else s) if flip(x) != x and flip(x) in a}; only(n | (s if extend else set()))
    if act is not None and flip(act.name) in a: a.active = a[flip(act.name)]
@op('armature.select_similar', ED)
def _(type='LENGTH', threshold=.1):
    a = arm().edit_bones.active
    if a is None: clash('Operation requires an active bone')
    l = seen(); s = {e.name for e in picked()}; part = lambda n, i: re.split(r'[._\- ]', n)[i]
    def below(e, deep): return [x for c in kids(e, l) for x in ([c] + (below(c, True) if deep else []))]
    if type in ('CHILDREN', 'CHILDREN_IMMEDIATE'): s |= {e.name for e in below(a, type == 'CHILDREN')}
    elif type == 'SIBLINGS': s |= {e.name for e in l if a.parent is not None and e.parent == a.parent}
    elif type == 'LENGTH': s |= {e.name for e in l if min(e.length, a.length) > 0 and abs(e.length - a.length) / min(e.length, a.length) <= threshold}
    elif type == 'DIRECTION': s |= {e.name for e in l if e.length and a.length and e.vector.angle(a.vector) / math.pi <= threshold}
    elif type == 'PREFIX': s |= {e.name for e in l if part(e.name, 0) == part(a.name, 0)}
    elif type == 'SUFFIX': s |= {e.name for e in l if part(e.name, -1) == part(a.name, -1) and len(re.split(r'[._\- ]', e.name)) > 1}
    elif type == 'BONE_COLLECTION': c = [set(b.name for b in k._members()) for k in arm().collections_all if a.name in k._members()]; s |= {e.name for e in l if any(e.name in k for k in c)}
    elif type == 'COLOR': s |= {e.name for e in l if e.color.palette == a.color.palette and (e.color.palette != 'CUSTOM' or list(e.color.custom.normal) == list(a.color.custom.normal))}
    else: p = _active().pose.bones; k = p[a.name].custom_shape if a.name in p else None; s |= {e.name for e in l if e.name in p and p[e.name].custom_shape == k}
    just(s)
import re
def clash(m): raise RuntimeError('Error: ' + m)
@op('armature.shortest_path_pick', ED)
def _():
    s = picked()
    if len(s) != 2: clash('Two bones have to be selected')
    up = lambda e: [e] + (up(e.parent) if e.parent is not None else []); a, b = up(s[0]), up(s[1]); c = next((x for x in a if x in b), None)
    if c is None: clash('Unselectable bone in chain')
    only({e.name for e in a[:a.index(c) + 1] + b[:b.index(c) + 1]})
@op('armature.hide', ED)
def _(unselected=False):
    for e in seen():
        if bool(e.select) != bool(unselected): e.hide = True; mark(e, False)
    [setattr(e, 'select_head', e.parent.select_tail) for e in bones() if chainable(e)]
@op('armature.reveal', ED)
def _(select=True):
    new = [e.name for e in bones() if e.hide]
    for n in new: arm().edit_bones[n].hide = False
    only({e.name for e in picked()} | (set(new) if select else set()))


# ---- adding ----
def duplicate(l, names=None):
    a = arm().edit_bones; new = {}
    for e in l: new[e.name] = copy_of(e, (names or {}).get(e.name, e.name)).name
    for e in l:
        n = a[new[e.name]]; p = e.parent
        if p is not None: con = e.use_connect; n.parent = a[new.get(p.name, p.name)]; n.use_connect = con and p.name in new
    act = a.active; only(new.values())
    if act is not None and act.name in new: a.active = a[new[act.name]]
    return new
def constraints_follow(new):
    """Bones of the pose take their constraints along; those that point into the copied part point into the copy."""
    o = _active(); P = o.pose.bones if o.pose else {}; names = {e.name for e in bones()}
    for a, b in new.items():
        if a not in P or b not in names: continue
        for k in P[a].constraints:
            c = P[b].constraints.copy(k)
            if getattr(c, 'target', None) == o and getattr(c, 'subtarget', '') in new: c.subtarget = new[c.subtarget]
@op('armature.duplicate', ED)
def _(do_flip_names=False): l = picked(); return None if l and constraints_follow(duplicate(l, {e.name: flip(e.name) for e in l} if do_flip_names else None)) is None else NO
@op('armature.duplicate_rename', ED)
def _(do_flip_names=False, search='', replace=''): l = picked(); duplicate(l, {e.name: (flip(e.name) if do_flip_names else e.name).replace(search, replace) if search else e.name for e in l})
def slide(kw):
    v = Vector((kw.get('TRANSFORM_OT_translate') or {}).get('value', (0, 0, 0))); v = _active().matrix_world.to_3x3().inverted() @ v
    if not v.length: return
    l = seen(); tail = {e.name for e in l if e.select_tail or e.select}; head = {e.name for e in l if e.select_head or e.select}
    frame = {e.name: (e.vector.normalized(), e.matrix.to_3x3().col[2].copy()) for e in l if e.length > 1e-6}  # a bone turns the shortest way; a new one starts out like its parent
    for e in l:
        if e.name in tail: X.Struct(S.doc, arm()._h, ('bone', e.name))._set('tail', list(e.tail + v))
        if e.name in head and not (chainable(e) and e.parent.name not in tail): X.Struct(S.doc, arm()._h, ('bone', e.name))._set('head', list(e.head + v))
    for e in l:
        if e.name in tail and e.name not in head: f = frame.get(e.name) or (e.parent and frame.get(e.parent.name)); f and e.length > 1e-6 and e.align_roll(f[0].rotation_difference(e.vector.normalized()) @ f[1])
@op('armature.duplicate_move', ED)
def _(**kw): _impl['armature.duplicate'](**(kw.get('ARMATURE_OT_duplicate') or {})); slide(kw)
@op('armature.extrude', ED)
def _(forked=False):
    a = arm().edit_bones; l = seen(); new = []; done = {}
    from .._scene import context
    mirror = arm().use_mirror_x; src = [e for e in l if e.select_tail or e.select]
    if mirror: src += [a[flip(e.name)] for e in list(src) if flip(e.name) in a and a[flip(e.name)] not in src]
    for e in src:
        n = a.new(unique(e.name, {x.name for x in a}) if not (mirror and flip(e.name) in done) else unique(flip(done[flip(e.name)]), {x.name for x in a})); n.head = e.tail.copy(); n.tail = e.tail.copy(); n.parent = e; n.use_connect = True; n.roll = 0.0; X.bone_like(arm(), n.name, e.name, False); done[e.name] = n.name; new.append(n.name)
    heads = [e for e in l if e.select_head and not e.select and not e.select_tail and not chainable(e)]
    for e in heads:
        n = a.new(unique(e.name, {x.name for x in a})); n.head = e.head.copy(); n.tail = e.head.copy(); new.append(n.name)
        if forked and e.parent is not None: n.parent = e.parent
    if not new: return NO
    for e in bones(): mark(e, False)
    for n in new: a[n].select_tail = True
    a.active = a[new[-1]]
@op('armature.extrude_move', ED)
def _(**kw): _impl['armature.extrude'](**(kw.get('ARMATURE_OT_extrude') or {})); slide(kw)
@op('armature.extrude_forked', ED)
def _(**kw): _impl['armature.extrude'](**{'forked': True, **(kw.get('ARMATURE_OT_extrude') or {})}); slide(kw)
def tip_of(name, h, t, parent=None, con=False):
    a = arm().edit_bones; n = a.new(name); n.head, n.tail = h, t
    if parent is not None: n.parent = parent; n.use_connect = con
    for e in bones(): mark(e, False)
    n.select_tail = True; a.active = n; return n
@op('armature.click_extrude', ED)
def _():
    e = arm().edit_bones.active
    if e is None: return NO
    tip_of(e.name, e.tail.copy(), cursor(), e, True)
@op('armature.bone_primitive_add', ED)
def _(name='Bone', length=1.0, align='UP', space='OBJECT', use_deform=True):
    o = _active(); h = cursor(); d = Vector((0, 0, length))
    if space == 'WORLD': d = o.matrix_world.to_3x3().inverted() @ d
    tip_of(name, h, h + d).use_deform = use_deform
@op('armature.fill', ED)
def _():
    pts = []
    for e in seen():
        if e.select_head and not chainable(e): pts.append((e.head.copy(), e, False))
        if e.select_tail: pts.append((e.tail.copy(), e, True))
    if not pts: clash('No joints selected')
    if len(pts) == 1: tip_of('Bone', pts[0][0], cursor()); return
    if len(pts) > 2: clash(f'Too many points selected: {len(pts)}')
    a, b = pts; c = cursor()
    if a[1] is b[1]: clash('Same bone selected...')
    if a[2] == b[2]: h, t = (a, b) if (a[0] - c).length < (b[0] - c).length - 1e-6 else (b, a)
    else: h, t = (a, b) if a[2] else (b, a)
    n = tip_of('Bone', h[0], t[0], h[1] if h[2] else None, h[2])
    if not t[2] and t[1] is not n: t[1].parent = n; t[1].use_connect = True
@op('armature.subdivide', ED)
def _(number_cuts=1):
    a = arm().edit_bones; new = []
    for e in picked():
        h, t, k = e.head.copy(), e.tail.copy(), number_cuts + 1; kid = [(c, c.use_connect) for c in kids(e, bones())]; last = e; [setattr(c, 'use_connect', False) for c, _ in kid]; e.tail = h + (t - h) / k; new.append(e.name)
        for i in range(1, k): n = copy_of(e, e.name); n.head = h + (t - h) * (i / k); n.tail = h + (t - h) * ((i + 1) / k) if i + 1 < k else t; n.roll = e.roll; n.parent = last; n.use_connect = True; last = n; new.append(n.name)
        for c, con in kid: c.parent = last; c.use_connect = con
    just(new)
@op('armature.symmetrize', ED)
def _(direction='NEGATIVE_X', copy_bone_colors=False):
    a = arm().edit_bones; l = picked(); side = lambda e: (e.head.x + e.tail.x) / 2; new = {}
    for e in l:
        n = flip(e.name)
        if n == e.name: continue
        if n in a:
            # Of a pair, the one on the side that is copied from counts.
            if a[n].select and (side(e) < side(a[n])) == (direction == 'NEGATIVE_X'): new[e.name] = n
            elif not a[n].select: new[e.name] = n
        else: new[e.name] = n
    made = [e for e, n in new.items() if n not in a]
    for e in made: copy_of(a[e], new[e])
    for e, n in new.items():
        s, d = a[e], a[n]; m = lambda v: Vector((-v.x, v.y, v.z)); d.use_connect = False; d.head, d.tail, d.roll = m(s.head), m(s.tail), -s.roll; p = s.parent
        if p is not None: q = new.get(p.name) or (flip(p.name) if flip(p.name) in a else p.name); d.parent = a[q]; d.use_connect = s.use_connect and (a[q].tail - d.head).length < 1e-5
        if copy_bone_colors: d.color.palette = s.color.palette
    if made: _mirror_pose({k: v for k, v in new.items() if k in made})
    only(new.values()); act = a.active
    if act is not None and act.name in new: a.active = a[new[act.name]]
def _mirror_pose(new):
    """The new side gets the old one's constraints and pose settings, mirrored."""
    constraints_follow(new); o = _active(); P = o.pose.bones if o.pose else {}
    for a, b in new.items():
        if a not in P: continue
        for c in P[b].constraints:
            if getattr(c, 'subtarget', '') and flip(c.subtarget) in arm().edit_bones: c.subtarget = flip(c.subtarget)
            if c.type == 'LIMIT_LOCATION': c.use_min_x, c.use_max_x, c.min_x, c.max_x = c.use_max_x, c.use_min_x, -c.max_x, -c.min_x
            elif c.type == 'LIMIT_ROTATION': c.min_y, c.max_y, c.min_z, c.max_z = -c.max_y, -c.min_y, -c.max_z, -c.min_z
            elif c.type == 'IK': c.pole_angle = -c.pole_angle


# ---- taking away ----
def drop_bones(l, keep=False):
    """Removes bones; their children hang from the nearest ancestor that stays, without being connected."""
    a = arm().edit_bones; gone = {e.name for e in l}
    for e in bones():
        if e.name in gone or e.parent is None or e.parent.name not in gone: continue
        p = e.parent
        while p is not None and p.name in gone: p = p.parent
        e.use_connect = False; e.parent = p
    for n in gone: a.remove(a[n])
@op('armature.delete', ED)
def _(confirm=True):
    l = picked()
    if not l: return NO
    drop_bones(l); only(())
@op('armature.dissolve', ED)
def _():
    a = arm().edit_bones; s = {e.name for e in picked()}; hit = []
    # A selected bone gives way at each end where exactly one connected neighbour follows on.
    for n in [e.name for e in bones() if e.name in s]:
        if n not in a: continue
        e = a[n]; k = [c for c in kids(e, bones()) if c.use_connect]
        if len(k) == 1:
            c = k[0]; t = c.tail.copy(); sub_ = [(x, x.use_connect) for x in kids(c, bones())]; [setattr(x, 'use_connect', False) for x, _ in sub_]
            for x, _ in sub_: x.parent = e
            a.remove(c); e.tail = t
            for x, con in sub_: x.use_connect = con
            hit.append(n)
    if not hit: return NO
    for e in bones(): mark(e, False)
    for n in hit:
        if n in a: a[n].select_head = True
@op('armature.split', ED)
def _():
    s = {e.name for e in picked()}
    for e in bones():
        p = e.parent
        if p is not None and (e.name in s) != (p.name in s): e.use_connect = False; e.parent = None
    only(s)
@op('armature.separate', ED)
def _(confirm=True):
    from .._scene import context
    o = _active(); s = [e.name for e in picked()]
    if not s: return NO
    _impl['object.mode_set'](mode='OBJECT'); a = o.data.copy(); n = o.copy(); n.data = a; [c.objects.link(n) for c in o.users_collection]; keep = {o: [b.name for b in o.data.bones if b.name not in s], n: s}; keep = {x: set(l) for x, l in keep.items()}
    for x, names in keep.items(): X.bones_keep(x.data, names)
    S.active = o._h; S.selected[o._h] = True; _impl['object.mode_set'](mode='EDIT'); only(())


# ---- shape ----
@op('armature.switch_direction', ED)
def _():
    a = arm().edit_bones; l = bones(); s = {e.name for e in picked()}; done = set()
    for e in [e for e in l if e.name in s]:
        if e.name in done or (e.parent is not None and e.use_connect and e.parent.name in s): continue
        chain = [e]
        while True:
            n = next((c for c in kids(chain[-1], l) if c.name in s and c.use_connect), None)
            if n is None: break
            chain.append(n)
        for c in chain:
            for k in kids(c, l):
                if k not in chain: k.use_connect = False; k.parent = None
        pts = [(c.name, c.head.copy(), c.tail.copy(), c.roll) for c in chain]
        for c in chain: c.use_connect = False; c.parent = None
        for n, h, t, r in pts: b = a[n]; b.head, b.tail, b.roll = t, h, r; done.add(n)
        for (n, *_a), (p, *_b) in zip(pts, pts[1:]): a[n].parent = a[p]; a[n].use_connect = True
    only(s)
@op('armature.parent_set', ED)
def _(type='CONNECTED'):
    a = arm().edit_bones; act = a.active
    if act is None: clash('Operation requires an active bone')
    s = [e for e in picked() if e != act]
    if not s: s = [act]; act = None
    if act is None: return NO
    up = act.parent; line = set()
    while up is not None: line.add(up.name); up = up.parent
    for e in s:
        if e.name in line: act.use_connect = False; act.parent = None  # no circles
        e.use_connect = False; e.parent = act
        if type == 'CONNECTED':
            d = act.tail - e.head; roll = e.roll; move = lambda x: (x._set('head', list(x.head + d)), x._set('tail', list(x.tail + d)), [move(c) for c in kids(x, bones())])
            if d.length > 1e-7: move(e)
            e.use_connect = True; e.roll = roll
@op('armature.parent_clear', ED)
def _(type='CLEAR'):
    for e in picked():
        e.use_connect = False
        if type == 'CLEAR': e.parent = None
@op('armature.align', ED)
def _():
    act = arm().edit_bones.active
    if act is None: clash('Operation requires an active bone')
    s = [e for e in picked() if e != act]
    if not s:
        if act.parent is None: return NO
        s, act = [act], act.parent
    for e in s: l = e.length; r = act.roll; e.tail = e.head + act.vector.normalized() * l; e.roll = r
@op('armature.calculate_roll', ED)
def _(type='POS_X', axis_flip=False, axis_only=False):
    a = arm().edit_bones; act = a.active; o = _active(); from_world = o.matrix_world.to_3x3().inverted(); sign = -1.0 if 'NEG' in type else 1.0
    if type == 'VIEW': raise RuntimeError('not supported by Xen3D: armature.calculate_roll(type="VIEW") needs a 3D view; give GLOBAL_POS_X and so on')
    if type == 'ACTIVE' and act is None: clash('No active bone set')
    old = {e.name: e.matrix.to_3x3().col[2].copy() for e in bones()}; z = old[act.name] if type == 'ACTIVE' else None; c = cursor() if type == 'CURSOR' else None
    for e in picked():
        if type == 'ACTIVE' and e == act: continue
        if type in ('POS_X', 'POS_Z', 'NEG_X', 'NEG_Z'):
            # The plane that the bone and the one it hangs from (or that hangs from it) lie in.
            p = e.parent; d = e.vector.normalized(); k = kids(e, bones()); q = p.vector.normalized() if p is not None else k[0].vector.normalized() if len(k) == 1 else None
            if q is None or q.cross(d).length < 1e-4: continue
            v = -X_OF(type, d, q) * sign
        elif type == 'CURSOR': v = c - e.head
        elif type == 'ACTIVE': v = z.copy()
        else: v = from_world @ Vector([sign if x == type[-1] else 0.0 for x in 'XYZ'])
        if axis_flip and not type.startswith('GLOBAL'): v = -v
        if v.length < 1e-6 or v.normalized().cross(e.vector.normalized()).length < 1e-4: continue
        if axis_only and v.dot(old[e.name]) < 0: v = -v
        e.align_roll(v)
def X_OF(type, d, q): n = d.cross(q).normalized(); return n if type[-1] == 'Z' else n.cross(d)
@op('armature.roll_clear', ED)
def _(roll=0.0): [setattr(e, 'roll', roll) for e in picked()]
def side_name(name, axis, head, tail):
    v = tail if abs(tail) > 1e-5 else head
    if abs(v) <= 1e-5: return name
    new = {'X': ('L', 'R'), 'Y': ('Bk', 'Fr'), 'Z': ('Top', 'Bot')}[axis[0]][v < 0]; m = re.match(r'(.*)\.(L|R|Bk|Fr|Top|Bot)$', name); return f'{m[1] if m else name}.{new}'
@op('armature.autoside_names', ED)
def _(type='XAXIS'): i = 'XYZ'.index(type[0]); rename([(e, side_name(e.name, type, e.head[i], e.tail[i])) for e in picked()], bones())
@op('armature.flip_names', ED)
def _(do_strip_numbers=False): rename([(e, flip(e.name, do_strip_numbers)) for e in picked()], bones())


# ---- bone collections ----
def _named(name, none=True):
    c = arm().collections_all; k = c.get(name) if name else arm().collections.active
    if k is None: clash(f"No bone collection named '{name}'" if name else 'No active bone collection')
    return k
def chosen_bones():
    """The selected bones, in whatever mode the armature is."""
    o = _active()
    if o is None or o.type != 'ARMATURE': raise RuntimeError('context is incorrect (the active object is not an armature)')
    return picked() if S.mode == 'EDIT' else [b for b in o.data.bones if b.select and not b.hide]
def _put(b, on=True, k=None): k.assign(b) if on else k.unassign(b)
@op('armature.collection_add', 'ACTIVE')
def _(): c = arm().collections; a = c.active; n = c.new('Bones', parent=a.parent if a is not None else None); c.active = n
@op('armature.collection_remove', 'ACTIVE')
def _(): arm().collections.remove(_named(''))
@op('armature.collection_remove_unused', 'ACTIVE')
def _():
    while True:
        k = next((k for k in reversed(list(arm().collections_all)) if not len(k._members()) and not len(k.children)), None)
        if k is None: return
        arm().collections.remove(k)
@op('armature.collection_move', 'ACTIVE')
def _(direction='UP'):
    k = _named(''); i = k.child_number; n = len(k.parent.children if k.parent else arm().collections); j = i + (-1 if direction == 'UP' else 1)
    if not 0 <= j < n: return NO
    k.child_number = j
@op('armature.collection_assign', 'ACTIVE')
def _(name=''): k = _named(name) if name or arm().collections.active else arm().collections.new('Bones'); [k.assign(b) for b in chosen_bones()]
@op('armature.collection_unassign', 'ACTIVE')
def _(name=''): k = _named(name); [k.unassign(b) for b in chosen_bones()]
@op('armature.collection_unassign_named', 'ACTIVE')
def _(name='', bone_name=''):
    k = _named(name); b = (arm().edit_bones if S.mode == 'EDIT' else arm().bones).get(bone_name)
    if b is None: clash(f'Could not find bone {bone_name!r}')
    k.unassign(b)
@op('armature.collection_create_and_assign', 'ACTIVE')
def _(name=''): k = arm().collections.new(name or 'Bones'); arm().collections.active = k; [k.assign(b) for b in chosen_bones()]
def _select(on):
    k = _named(''); names = {b.name for b in k._members()}
    if S.mode == 'EDIT': s = {e.name for e in picked()}; only(s | names if on else s - names)
    else: [setattr(b, 'select', on) for b in arm().bones if b.name in names]
@op('armature.collection_select', 'ACTIVE')
def _(): _select(True)
@op('armature.collection_deselect', 'ACTIVE')
def _(): _select(False)
@op('armature.collection_show_all', 'ACTIVE')
def _(): [setattr(k, 'is_visible', True) for k in arm().collections_all]
@op('armature.collection_unsolo_all', 'ACTIVE')
def _(): [setattr(k, 'is_solo', False) for k in arm().collections_all]
def _target(i, name):
    c = arm().collections; a = list(arm().collections_all)
    if name: k = c.new(name, parent=a[i] if 0 <= i < len(a) else None); c.active = k; return k
    if not 0 <= i < len(a): clash(f'Bone collection with index {i} not found on Armature {arm().name}')
    return a[i]
@op('armature.assign_to_collection', 'ACTIVE')
def _(collection_index=-1, new_collection_name=''):
    k = _target(collection_index, new_collection_name); b = chosen_bones(); have = {x.name for x in k._members()}; off = bool(b) and all(x.name in have for x in b)
    for x in b: k.unassign(x) if off else k.assign(x)
@op('armature.move_to_collection', 'ACTIVE')
def _(collection_index=-1, new_collection_name=''):
    b = chosen_bones(); k = _target(collection_index, new_collection_name)
    for x in b: [c.unassign(x) for c in arm().collections_all if x.name in {b.name for b in c._members()}]; k.assign(x)
@op('armature.copy_bone_color_to_selected', 'ACTIVE')
def _(bone_type='EDIT'):
    o = _active(); s = chosen_bones(); act = arm().edit_bones.active if S.mode == 'EDIT' else arm().bones.active
    if act is None: clash('No active bone')
    g = (lambda b: o.pose.bones[b.name]) if bone_type == 'POSE' else (lambda b: b); c = g(act).color
    for b in s:
        d = g(b).color; d.palette = c.palette
        if c.palette == 'CUSTOM': [setattr(d.custom, k, getattr(c.custom, k)) for k in ('normal', 'select', 'active')]
