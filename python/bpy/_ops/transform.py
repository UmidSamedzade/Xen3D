"""`transform.*` on whatever is being edited: objects, mesh elements, curve points, bones, poses. Without a view the pivot is the middle of the
bounds, as in Blender's background mode; inside `temp_override(area=<a 3D view>)` the tool settings' pivot counts."""
from .base import *
from .select import _mode

FALL = {'SMOOTH': lambda x: 3 * x * x - 2 * x ** 3, 'SPHERE': lambda x: np.sqrt(np.maximum(2 * x - x * x, 0)), 'ROOT': np.sqrt, 'INVERSE_SQUARE': lambda x: x * (2 - x), 'SHARP': lambda x: x * x, 'LINEAR': lambda x: x, 'CONSTANT': lambda x: (x > 0) * 1.0}
def _m(m): return np.array(m, 'f8')
def _unit(v): n = np.linalg.norm(v); return v / n if n > 1e-20 else np.zeros_like(v)
def _ax(m3): return m3 / np.maximum(np.linalg.norm(m3, axis=0), 1e-30)
def _turn(axis, a):
    """Rotation matrix round a unit axis; without an axis only the cosine is left, as Blender's own formula gives."""
    c, s = math.cos(a), math.sin(a); x, y, z = axis; return c * np.eye(3) + s * np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]]) + (1 - c) * np.outer(axis, axis)


# ---- what is transformed ----
class Points:
    """Places in the world with their share (0..1) of the change. `normals` only where shrink/fatten can work."""
    pts = True; mid = None
    def __init__(self, obj, local, on, put, conn=None, extra=None): self.o = obj; self.w = _m(obj.matrix_world); self.L = local.astype('f8'); self.p = self.L @ self.w[:3, :3].T + self.w[:3, 3]; self.on = on; self.put = put or self.put; self.k = on.astype('f8'); self.conn = conn; self.e = extra
    def write(self, p):
        """New places; those with no share stay exactly what they were."""
        i = np.flatnonzero(self.k > 0); L = self.L.copy(); L[i] = (p[i] - self.w[:3, 3]) @ np.linalg.inv(self.w[:3, :3]).T; self.put(L)
    def into(self, c): return np.linalg.solve(self.w[:3, :3], c - self.w[:3, 3])  # some tools measure in the object's own space
    def out(self, L): return L @ self.w[:3, :3].T + self.w[:3, 3]
    def normals(self):
        n = X.mesh_array(self.o.data, 'v.normal').reshape(-1, 3).astype('f8') @ np.linalg.inv(self.w[:3, :3]); return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-30)
def _mesh_points(o):
    m = o.data; on = X.mesh_array(m, 'v.select').astype(bool) & ~X.mesh_array(m, 'v.hide').astype(bool); return Points(o, X.mesh_array(m, 'v.co').reshape(-1, 3), on, lambda L: X.mesh_assign(m, 'v.co', L.astype('f4').ravel()), conn=m)
def _curve_points(o):
    """Control points with their handles; a chosen control point takes both handles along."""
    from .curves import _splines, _save, FREE, AUTO, VEC, ALI
    S_ = _splines(o.data); L, on, at, n = [], [], [], 0
    for s in S_:
        f = s['flags']; f = np.where(f & 8, 0, f); c = f & 2 > 0; at.append(n)
        if s.bez: L.append(np.stack([s['left'], s['co'][:, :3], s['right']], 1).reshape(-1, 3)); on.append(np.stack([c | (f & 1 > 0), c, c | (f & 4 > 0)], 1).ravel()); n += 3 * s.n
        else: L.append(s['co'][:, :3]); on.append(c); n += s.n
    core = np.concatenate([(np.stack([c0 := (np.where(s['flags'] & 8, 0, s['flags']) & 2) == 0, ~c0 | True, c0], 1).ravel() if s.bez else np.ones(s.n, bool)) for s in S_] or [np.zeros(0, bool)])  # handles count for the middle when they go alone
    L = np.concatenate(L or [np.zeros((0, 3))]); on = np.concatenate(on or [np.zeros(0, bool)])
    def put(N):
        for s, a in zip(S_, at):
            if not s.bez: s['co'][:, :3] = N[a:a + s.n]; continue
            q = N[a:a + 3 * s.n].reshape(-1, 3, 3); w = on[a:a + 3 * s.n].reshape(-1, 3); s['left'], s['co'][:, :3], s['right'] = q[:, 0], q[:, 1], q[:, 2]
            alone = (w[:, 0] ^ w[:, 1]) | (w[:, 2] ^ w[:, 1]); auto = np.isin(s['tl'], (AUTO, VEC)) | np.isin(s['tr'], (AUTO, VEC))  # a handle alone: automatic ones become free or aligned
            for k in ('tl', 'tr'): t = s[k]; s[k] = np.where(alone & auto, np.where(t == AUTO, ALI, np.where(t == VEC, FREE, t)), t).astype('u1')
            s['lead'] = w[:, 2] & ~w[:, 0]
        _save(o.data, S_)
    def value(name, f):
        for s, a in zip(S_, at): k = j.k[a:a + 3 * s.n].reshape(-1, 3)[:, 1] if s.bez else j.k[a:a + s.n]; s[name] = np.where(k > 0, f(s[name], k), s[name])
        _save(o.data, S_)
    j = Points(o, L, on, put, extra=value); j.mid = on & core; return j
class Bones(Points):
    """Heads and tails of edit bones; connected ends move as one, and rolls follow so that a turned bone keeps its sides."""
    def __init__(self, o):
        B = self.bones = list(o.data.edit_bones); L = []; on = []
        for b in B: L += [b.head[:], b.tail[:]]; h = b.select_head or b.select; t = b.select_tail or b.select; on += [h or bool(b.use_connect and b.parent and (b.parent.select_tail or b.parent.select)), t]
        self.old = [(b.matrix.to_3x3().copy(), b.select or b.select_head or b.select_tail) for b in B]
        super().__init__(o, np.array(L, 'f8').reshape(-1, 3), np.array(on, bool), None)
    def put(self, N):
        for i, b in enumerate(self.bones):
            if self.k[2 * i] > 0 or self.k[2 * i + 1] > 0:
                r = b.roll; b.head = N[2 * i].tolist(); b.tail = N[2 * i + 1].tolist(); b.roll = r
                m, chosen = self.old[i]; a, c = m.col[1], b.tail - b.head
                if chosen and c.length > 0: b.align_roll(a.rotation_difference(c) @ m.col[2])  # sides turn no more than the bone itself
class Things:
    """Objects or pose bones: a place, a turn and a size each, in the space of what they hang from."""
    pts = False
    def __init__(self, items): self.i = items; self.p = np.array([w[:3, 3] for _, w, _ in items], 'f8').reshape(-1, 3); self.k = np.ones(len(items))


def _under(o, s):
    p = o.parent
    while p is not None:
        if p in s: return True
        p = p.parent
    return False
def _lock3(x, new, old): return [b if l else a for a, b, l in zip(new, old, x)]
def _objects(prop=False):
    s = [o for o in _sel() if not o.hide_select]; keep = [o for o in s if not _under(o, s)]; rest = [o for o in S.scene().objects if prop and o not in s and o.visible_get() and not _under(o, s)]
    def item(o):
        w = _m(o.matrix_world); own = np.array(o.matrix_basis, 'f8'); return o, w, w @ np.linalg.inv(own)  # what stands before the object's own matrix
    return [item(o) for o in keep], [item(o) for o in rest]
def _poses():
    o = _active(); P = o.pose.bones; s = [b for b in P if b.select if not b.hide] if hasattr(type(P[0] if len(P) else None), 'select') else [b for b in P if b.bone.select]
    keep = [b for b in s if not _under(b, s)]; w = _m(o.matrix_world); return [(b, w @ _m(b.matrix), None) for b in keep]


# ---- orientation ----
def _square(m): x = _unit(m[:, 0]); z = _unit(np.cross(x, m[:, 1])); return np.stack([x, np.cross(z, x), z], 1)
def basis(name, items=()):
    """The three axes, as columns, of a named orientation."""
    o = _active()
    if name in ('GLOBAL', 'VIEW', None): return np.eye(3)
    if name == 'CURSOR': return _m(S.scene().cursor.matrix.to_3x3())
    custom = S.scene().transform_orientation_slots[0]._get('custom')
    if name in custom: return np.array(custom[name], 'f8')
    if o is None: return np.eye(3)
    if name == 'PARENT': return _ax(_m(o.parent.matrix_world)[:3, :3]) if o.parent else np.eye(3)
    if S.mode == 'POSE':
        b = [_m(t.matrix)[:3, :3] for t, *_ in items]
        if b and name in ('LOCAL', 'NORMAL', 'GIMBAL'):  # the mean of the chosen bones
            z = _unit(sum(x[:, 2] for x in b)); x = _unit(np.cross(sum(x[:, 1] for x in b), z)); return _square(_m(o.matrix_world)[:3, :3] @ np.stack([x, np.cross(z, x), z], 1))
    if name == 'GIMBAL':
        if S.mode == 'OBJECT' or S.mode == 'EDIT': return _gimbal(o)
    if name == 'NORMAL' and S.mode == 'EDIT': return _normal_basis(o)
    return _ax(_m(o.matrix_world)[:3, :3])
def _bone(): from .._scene import context; return context.active_pose_bone
def _gimbal(o, own=False):
    """Each axis as the order of turns leaves it: the last one stands in the parent's space, the first turns with the others."""
    R = np.eye(3) if o.parent is None else _ax(_m(o.parent.matrix_world)[:3, :3]); q = o.rotation_mode
    if q in ('QUATERNION', 'AXIS_ANGLE'): return _ax(_m(o.matrix_world)[:3, :3]) if own else R
    out = np.zeros((3, 3)); e = o.rotation_euler; now = np.eye(3)
    for a in reversed(q): i = 'XYZ'.index(a); out[:, i] = now[:, i]; now = now @ _turn(np.eye(3)[i], e[i])
    return R @ out
def _frame(y, z):
    z = _unit(z); y = _unit(y - z * (y @ z))
    if not y.any(): y = _unit(np.cross(z, _plain_x(z)))
    return np.stack([np.cross(y, z), y, z], 1)
def _plain_x(n):
    x = np.array([n[1], -n[0], 0.0]); return _unit(x) if x @ x > 1e-20 else np.array([1.0, 0, 0])
def _normal_basis(o):
    if o.type == 'ARMATURE':
        b = o.data.edit_bones.active; return np.eye(3) if b is None else _ax(_m(o.matrix_world)[:3, :3] @ _m(b.matrix)[:3, :3])
    if o.type != 'MESH': return _ax(_m(o.matrix_world)[:3, :3])
    from .select import _low, _history
    m = o.data; W = _m(o.matrix_world)[:3, :3]; N = np.linalg.inv(W); d = _low(); co = X.mesh_array(m, 'v.co').reshape(-1, 3).astype('f8'); v = np.flatnonzero(X.mesh_array(m, 'v.select'))
    f = np.flatnonzero(X.mesh_array(m, 'p.select'))
    if not len(v): return _ax(W)
    vn = X.mesh_array(m, 'v.normal').reshape(-1, 3).astype('f8')
    if len(f) and (d == 2 or len(v) > 3 or len(f) > 1):
        n = X.mesh_array(m, 'p.normal').reshape(-1, 3)[f].astype('f8').sum(0)
        if d < 2: n = vn[v].sum(0); z = _unit(n @ N); x = _plain_x(z); return np.stack([x, np.cross(z, x), z], 1)
        return _square(W @ _frame(-_edge_pair(m, f, co), n))
    if len(v) == 3:  # the triangle between them
        a, b, c = co[v]; n = np.cross(b - a, c - a); n = -n if n @ vn[v].sum(0) < 0 else n; e = [b - a, c - b, c - a]; l = [x @ x for x in e]; ev = X.mesh_array(m, 'e.vertices').reshape(-1, 2); own = {tuple(sorted(x)) for x in ev[np.isin(ev, v).all(1)].tolist()}; q = [i for i, x in enumerate(((v[0], v[1]), (v[1], v[2]), (v[0], v[2]))) if tuple(map(int, x)) in own]
        return _square(W @ _frame(e[max(q, key=l.__getitem__) if q else int(np.argmin(l))], n))  # along their longest edge, else the shortest way
    if len(v) == 2:
        h = [i for k, i in _history(m) if k == 0 and i in v]; a, b = h[-2:] if len(h) > 1 else v[::-1]
        if d == 1: e = np.flatnonzero(X.mesh_array(m, 'e.select')); a, b = X.mesh_array(m, 'e.vertices').reshape(-1, 2)[e[0]][::-1] if len(e) else (a, b)
        y = _unit(W @ (co[b] - co[a])); z = W @ vn[v].sum(0); z = _unit(z - y * (z @ y))
        if y.any() and z.any(): return np.stack([np.cross(y, z), y, z], 1)
        return _frame(y, vn[v].sum(0) @ N)
    z = _unit(vn[v].sum(0) @ N)
    if not z.any(): return _ax(W)
    x = _plain_x(z); return np.stack([x, np.cross(z, x), z], 1)
def _edge_pair(m, faces, co):
    """The sum over faces of the direction between two edges of a quad that do not touch: the longer pair of a face alone, the shorter one of several."""
    st = X.mesh_array(m, 'p.loop_start'); n = X.mesh_array(m, 'p.loop_total'); lv = X.mesh_array(m, 'l.vertex_index'); t = np.zeros(3); q = faces[n[faces] == 4]
    if len(q):
        c = co[lv[st[q][:, None] + np.arange(4)]]; e = np.roll(c, -1, 1) - c; l = np.linalg.norm(e, axis=2); a = (l[:, 0] + l[:, 2] >= l[:, 1] + l[:, 3]) == (len(faces) == 1); u = np.where(a[:, None], e[:, 0] - e[:, 2], e[:, 1] - e[:, 3]); t -= (u / np.maximum(np.linalg.norm(u, axis=1, keepdims=True), 1e-30)).sum(0)
    for f in faces[n[faces] != 4].tolist():  # others: the longest edge, of a triangle the one least like the others; of several faces the edge before it
        c = co[lv[st[f]:st[f] + n[f]]]; e = np.roll(c, -1, 0) - c; l = np.maximum(np.linalg.norm(e, axis=1), 1e-30); i = int(np.argmax(l))
        if n[f] == 3: g = np.log(l); i = int(np.argmin(np.abs(np.roll(g, -1) - np.roll(g, 1))))
        t -= _unit(e[i if len(faces) == 1 else i - 1])
    return t


# ---- running one ----
def _collect(prop):
    if S.mode == 'OBJECT': a, b = _objects(prop); return [('t', a, b)]
    if S.mode == 'POSE': return [('t', _poses(), [])]
    from .mesh import _edited
    o = _active(); out = []
    for x in (_edited() if o.type == 'MESH' else [o]):
        if x.type == 'MESH': out.append(_mesh_points(x))
        elif x.type in ('CURVE', 'SURFACE'): out.append(_curve_points(x))
        elif x.type == 'ARMATURE': out.append(Bones(x))
        else: raise RuntimeError(f'not supported by Xen3D: transforming the insides of a {x.type.lower()}')
    return out
def _view():
    from .._scene import Context
    a = Context._over.get('area'); return a is not None and getattr(a, 'type', '') == 'VIEW_3D'
class _Job:
    """The things to move, their middle and the axes to work in."""
    def __init__(self, k):
        self.k = k; T = S.scene().tool_settings; self.prop = bool(k.get('use_proportional_edit', False)); self.fall = k.get('proportional_edit_falloff', 'SMOOTH'); self.size = k.get('proportional_size', 1.0); self.conn = k.get('use_proportional_connected', False)
        self.prop = self.prop and S.mode != 'OBJECT'; got = _collect(self.prop); self.sets = [s for s in got if isinstance(s, Points) and s.on.any()]; self.items = [i for s in got if isinstance(s, tuple) for i in s[1]]; self.rest = [i for s in got if isinstance(s, tuple) for i in s[2]] if self.items else []
        self.empty = not self.sets and not self.items
        if self.empty: return
        p = np.concatenate([s.p[s.on if s.mid is None else s.mid] for s in self.sets] + [np.array([w[:3, 3] for _, w, *_x in self.items]).reshape(-1, 3)]); self.chosen = p; c = k.get('center_override')
        pivot = T.transform_pivot_point if _view() else 'BOUNDING_BOX_CENTER'
        if c is not None and any(c): self.c = np.array(c, 'f8')
        elif pivot == 'CURSOR': self.c = np.array(S.scene().cursor.location, 'f8')
        elif pivot in ('MEDIAN_POINT', 'INDIVIDUAL_ORIGINS'): self.c = p.mean(0)
        elif pivot == 'ACTIVE_ELEMENT' and S.mode == 'OBJECT' and _active(): self.c = np.array(_active().matrix_world.to_translation(), 'f8')
        elif pivot == 'ACTIVE_ELEMENT': self.c = p.mean(0)
        else: self.c = (p.min(0) + p.max(0)) / 2
        self.raw = np.array([_m(t.location) for t, *_ in self.items]); self.single = pivot == 'INDIVIDUAL_ORIGINS'; m = k.get('orient_matrix'); self.name = k.get('orient_type') or 'GLOBAL'
        m = None if m is None or k.get('orient_matrix_type', 'GLOBAL') == 'GLOBAL' else np.array(m, 'f8').reshape(3, 3); self.B = m.T if m is not None and np.abs(m).sum() > 0 else basis(self.name, self.items)
        if self.prop: self._share()
    def _share(self):
        f = FALL.get(self.fall)
        if f is None: raise RuntimeError('not supported by Xen3D: proportional editing with the RANDOM falloff')
        for s in self.sets:
            on = s.on if s.mid is None else s.mid; d = X.reach(s.p.astype('f4'), on, self.size, s.conn if self.conn else None) if s.conn is not None or not self.conn else X.reach(s.p.astype('f4'), on, self.size)
            x = np.clip((self.size - np.where(np.isfinite(d), d, self.size)) / self.size, 0, 1).astype('f8'); hid = X.mesh_array(s.o.data, 'v.hide').astype(bool) if s.conn is not None else False; s.k = np.where(s.on, 1.0, np.where(hid, 0.0, f(x)))
        self.share = [1.0] * len(self.items)
        for i in self.rest: d = np.linalg.norm(self.chosen - i[1][:3, 3], axis=1).min(); self.share.append(float(f(np.clip((self.size - d) / self.size, 0, 1))))
        self.items = self.items + self.rest
    def shares(self): return zip(self.items, self.share if self.prop else [1.0] * len(self.items))
    def limit(self, v, none): return np.array(v, 'f8')  # given numbers count in full: a constraint only holds back the mouse
def _go(k, points, things=None, each=True):
    """`points(job, set, places, shares) -> places`; `things(job, item, share) -> (4x4 change)` for objects and bones."""
    j = _Job(k)
    if j.empty: return NO
    for s in j.sets: s.write(points(j, s, s.p, s.k[:, None]))
    B = j.B; pose = S.mode == 'POSE'; own = each and S.mode in ('OBJECT', 'POSE') and j.k.get('orient_matrix') is None and (j.name == 'LOCAL' and not (pose and len(j.items) == 1) or j.name == 'GIMBAL' and not pose)  # every thing in its own axes
    for (t, w, base), k1 in j.shares():
        if own: j.B = _gimbal(t, True) if j.name == 'GIMBAL' else _ax(w[:3, :3])
        if k1 > 0: _set(j, t, w, base, *things(j, t, w, k1))
    j.B = B
    S.touch()
def _set(j, t, w, base, place, turn, size):
    """New place in the world, turn (3x3) and size factors (in the thing's own axes)."""
    pose = S.mode == 'POSE'
    if pose:
        o = _active(); W = _m(o.matrix_world); own = _m(t.matrix_basis); base = w @ np.linalg.inv(own)
    b3 = base[:3, :3]
    if place is not None and not (pose and t.bone.use_connect and t.parent): d = np.linalg.solve(b3, place - w[:3, 3]); l = [a + b for a, b in zip(t.location, d.tolist())]; t.location = _lock3(t.lock_location, l, t.location)
    if turn is not None:
        r = _ax(np.linalg.inv(b3) @ turn @ b3); m = t.rotation_mode
        if m == 'QUATERNION': q = Matrix(r.tolist()).to_quaternion() @ t.rotation_quaternion.normalized(); t.rotation_quaternion = q
        elif m == 'AXIS_ANGLE': a = t.rotation_axis_angle; from mathutils import Quaternion; q = Matrix(r.tolist()).to_quaternion() @ Quaternion(a[1:], a[0]); ax, an = q.to_axis_angle(); t.rotation_axis_angle = (an, *ax)
        else: e = t.rotation_euler; n = (Matrix(r.tolist()) @ e.to_matrix()).to_euler(m, e); t.rotation_euler = _lock3(t.lock_rotation, n, e)
    if size is not None: t.scale = _lock3(t.lock_scale, [a * b for a, b in zip(t.scale, size)], t.scale)


# ---- the operators ----
def _translate(value=(0, 0, 0), **k):
    def d(j): return j.B @ j.limit(value, 0)
    if k.get('cursor_transform'): c = S.scene().cursor; c.location = Vector(c.location) + Vector(value); return
    if k.get('translate_origin') or k.get('texture_space'): raise RuntimeError('not supported by Xen3D: transform.translate of origins or texture space')
    r = _go(k, lambda j, s, p, w: p + w * d(j), lambda j, t, m, w: (m[:3, 3] + w * d(j), None, None))
    if r != NO and k.get('use_automerge_and_split') or S.mode == 'EDIT' and _active() and _active().type == 'MESH' and S.scene().tool_settings.use_mesh_automerge: _impl['mesh.remove_doubles'](threshold=S.scene().tool_settings.double_threshold, use_unselected=True)
    return r
op('transform.translate', 'SOME')(_translate)
def _rotating(axis_of, value, k):
    """Turns by an angle round an axis."""
    def pts(j, s, p, w):
        a = axis_of(j)
        if isinstance(s, Bones) and s.on.sum() == 1 and len(j.sets) == 1: i = int(np.flatnonzero(s.on)[0]) ^ 1; return (p - p[i]) @ _turn(a, value).T + p[i]  # one end alone goes round the other
        if j.prop: return _turn_each(p - j.c, a, value * w[:, 0]) + j.c
        return (p - j.c) @ _turn(a, value).T + j.c
    def thing(j, t, m, w): r = _turn(axis_of(j), value * w); q = m[:3, 3]; return None if j.single else r @ (q - j.c) + j.c, r, None
    return _go(k, pts, thing, False)
def _turn_each(p, a, t): c, s = np.cos(t)[:, None], np.sin(t)[:, None]; return c * p + s * np.cross(a, p) + (1 - c) * (p @ a)[:, None] * a
@op('transform.rotate', 'SOME')
def _(value=0.0, orient_axis='Z', **k): i = 'XYZ'.index(orient_axis); return _rotating(lambda j: _unit(j.B[:, i]), value, k)
@op('transform.trackball', 'SOME')
def _(value=(0, 0), **k):
    v = np.array([value[0], value[1]], 'f8'); a = np.linalg.norm(v)  # round the screen's axes, one after the other in one turn
    return _rotating(lambda j: np.array([v[0], v[1], 0]) / max(a, 1e-30) if a else np.array([0.0, 0, 1]), a, k)
def _scale(value, k, along=False):
    def L(j): return j.B @ np.diag(j.limit(value, 1)) @ np.linalg.inv(j.B) if not along else np.eye(3) + sum((v - 1) * np.outer(a, a) for v, a in zip(value, j.B.T))
    def pts(j, s, p, w): d = p - j.c; return p + w * (d @ (L(j) - np.eye(3)).T)
    def thing(j, t, m, w):
        l = np.eye(3) + w * (L(j) - np.eye(3)); q = m[:3, 3]; r = _ax(m[:3, :3]); a = l @ r; z = np.linalg.norm(a, axis=0); u = None
        if np.linalg.det(l) < 0: z[0] = -z[0]; u = _ax(a) @ np.diag([-1.0, 1, 1]) @ np.linalg.inv(r)
        A = _m(_active().matrix_world)[:3, :3] if S.mode == 'POSE' else np.eye(3); return None if j.single else A @ l @ np.linalg.solve(A, q - j.c) + j.c, u, z  # poses are scaled in the armature's space
    return _go(k, pts, thing, not along)
@op('transform.resize', 'SOME')
def _(value=(1, 1, 1), **k):
    if k.get('texture_space'): raise RuntimeError('not supported by Xen3D: transform.resize of texture space')
    return _scale(value, k)
@op('transform.mirror', 'SOME')
def _(**k):
    c = k.get('constraint_axis') or (False,) * 3; k = {**k, 'constraint_axis': None}; return _scale([-1.0 if x else 1.0 for x in c], k, True)
@op('transform.shear', 'SOME')
def _(angle=0.0, orient_axis='Z', orient_axis_ortho='X', **k):
    a, b = 'XYZ'.index(orient_axis), 'XYZ'.index(orient_axis_ortho)
    if a == b: b = (a + 1) % 3
    c = 3 - a - b; E = np.eye(3); s = np.cross(E[a], E[b])[c]; l = np.eye(3); l[b, c] = -math.tan(angle) * s
    def L(j): return j.B @ l @ np.linalg.inv(j.B)
    def thing(j, t, m, w):
        r = np.eye(3) + w * (L(j) - np.eye(3)); q = m[:3, 3]; n = Matrix((r @ m[:3, :3]).tolist()); u = _m(n.to_quaternion().to_matrix()) @ np.linalg.inv(_ax(m[:3, :3])); z = np.array(n.to_scale()) / np.maximum(np.linalg.norm(m[:3, :3], axis=0), 1e-30); return r @ (q - j.c) + j.c, u, z
    return _go(k, lambda j, s, p, w: p + w * ((p - j.c) @ (L(j) - np.eye(3)).T), thing)
def _raw(t, d):
    """Blender adds these moves to the location as they are, whatever the thing hangs in; here is the move in the world that does so."""
    if S.mode == 'POSE': return _m(_active().matrix_world)[:3, :3] @ _m(t.matrix)[:3, :3] @ np.linalg.solve(_m(t.matrix_basis)[:3, :3], d)
    return d if t.parent is None else (_m(t.matrix_world) @ np.linalg.inv(_m(t.matrix_basis)))[:3, :3] @ d
@op('transform.push_pull', 'SOME')
def _(value=0.0, **k):
    def go(j, p, w, c=None): d = (j.c if c is None else c) - p; n = np.linalg.norm(d, axis=-1, keepdims=True); return p + w * value * d / np.maximum(n, 1e-30) * (n > 1e-12)
    return _go(k, lambda j, s, p, w: s.out(go(j, s.L, w, s.into(j.c))), lambda j, t, m, w: (m[:3, 3] + _raw(t, go(j, m[:3, 3][None], w)[0] - m[:3, 3]), None, None))
@op('transform.tosphere', 'SOME')
def _(value=0.0, **k):
    def go(j, p, w, c=None, q=None): c = j.c if c is None else c; d = p - c; n = np.linalg.norm(d, axis=-1, keepdims=True); r = np.linalg.norm((j.chosen if q is None else q) - c, axis=1).mean(); f = w * value; return c + d * ((1 - f) + f * r / np.maximum(n, 1e-30))
    return _go(k, lambda j, s, p, w: s.out(go(j, s.L, w, s.into(j.c), s.L[s.k > 0])), lambda j, t, m, w: (m[:3, 3] + _raw(t, go(j, _m(t.location)[None], w, None, j.raw)[0] - _m(t.location)), None, None))
def _shell(m, f):
    """Vertex normals from the chosen faces alone, and how much further a vertex goes so that these keep their distance."""
    n = X.mesh_array(m, 'p.loop_total').astype('i8'); st = np.cumsum(n) - n; face = np.repeat(np.arange(len(n)), n); i = np.arange(len(face)); on = f[face]; i = i[on]; face = face[on]; k = i - st[face]; lv = X.mesh_array(m, 'l.vertex_index'); co = X.mesh_array(m, 'v.co').reshape(-1, 3).astype('f8'); N = X.mesh_array(m, 'p.normal').reshape(-1, 3).astype('f8')[face]
    p = co[lv[i]]; a = co[lv[st[face] + (k - 1) % n[face]]] - p; b = co[lv[st[face] + (k + 1) % n[face]]] - p; a /= np.maximum(np.linalg.norm(a, axis=1, keepdims=True), 1e-30); b /= np.maximum(np.linalg.norm(b, axis=1, keepdims=True), 1e-30); w = np.arccos(np.clip((a * b).sum(1), -1, 1)); v = lv[i]; c = len(co)
    out = np.stack([np.bincount(v, N[:, x] * w, c) for x in range(3)], 1); out /= np.maximum(np.linalg.norm(out, axis=1, keepdims=True), 1e-30); d = np.abs((out[v] * N).sum(1)); out = np.where((np.abs(out).sum(1) > 0)[:, None], out, X.mesh_array(m, 'v.normal').reshape(-1, 3)); return out, np.bincount(v, w / np.where(d > 1e-6, d, 1), c) / np.maximum(np.bincount(v, w, c), 1e-30)
@op('transform.shrink_fatten', 'EDIT_MESH')
def _(value=0.0, use_even_offset=False, **k):
    def pts(j, s, p, w):
        m = s.o.data; f = X.mesh_array(m, 'p.select').astype(bool)
        if _mode() == (False, False, True) and f.any() and not f.all(): n, k = _shell(m, f)
        else: n = X.mesh_array(m, 'v.normal').reshape(-1, 3); k = X.shell_factors(m, np.eye(4)) if use_even_offset else None
        return s.out(s.L + w * value * n * (k[:, None] if use_even_offset else 1.0))
    return _go(k, pts)
@op('transform.transform', 'SOME')
def _(mode='TRANSLATION', value=(0, 0, 0, 0), orient_axis='Z', **k):
    k = {n: v for n, v in k.items() if n not in ('snap_align', 'snap_normal')}
    if mode == 'TRANSLATION': return _translate(value=value[:3], **k)
    if mode == 'RESIZE': return _scale(value[:3], k)
    if mode == 'ROTATION': return _rotating(lambda j: np.zeros(3), value[0], k)
    one = {'TOSPHERE': 'tosphere', 'PUSHPULL': 'push_pull', 'SHRINKFATTEN': 'shrink_fatten', 'CREASE': 'edge_crease', 'VERTEX_CREASE': 'vert_crease', 'BWEIGHT': 'edge_bevelweight', 'TILT': 'tilt', 'EDGESLIDE': 'edge_slide'}.get(mode)
    if one: return _impl['transform.' + one](value=value[0], **{n: v for n, v in k.items() if n in _table()['transform.' + one]})
    if mode == 'TRACKBALL': return _impl['transform.trackball'](value=value[:2], **k)
    if mode == 'MIRROR': return _impl['transform.mirror'](**k)
    if mode == 'CURVE_SHRINKFATTEN': return _curve_value('radius', lambda r, w: r * (1 + w * (value[0] - 1)), k)
    if mode == 'BONE_ROLL':
        for b in _active().data.edit_bones:
            if b.select: b.roll -= value[0]
        return
    if mode in ('INIT', 'DUMMY'): return NO
    raise RuntimeError(f'not supported by Xen3D: transform.transform mode {mode}')
def _curve_value(name, f, k):
    o = _active()
    if o is None or o.type not in ('CURVE', 'SURFACE') or S.mode != 'EDIT': return NO
    j = _Job(k)
    if j.empty: return NO
    j.sets[0].e(name, f)
@op('transform.tilt', 'SOME')
def _(value=0.0, **k): return _curve_value('tilt', lambda t, w: t + w * value, k)
def _edge_value(name, mask):
    def f(value=0.0, **k):
        from .select import _column
        m = _active().data; d = 0 if mask[0] == 'v' else 1; on = X.mesh_array(m, mask).astype(bool)
        if not on.any(): return NO
        a = _column(m, name, X.mesh_counts(m)[d]).astype('f8').copy(); a[on] = np.clip(a[on] + value, 0, 1)
        if not any(x[0] == name for x in X.mesh_attributes(m)): X.mesh_add_attribute(m, name, 'FLOAT', ('POINT', 'EDGE')[d])
        X.mesh_assign(m, 'a.' + name, a.astype('f4'))
    return f
op('transform.edge_crease', 'EDIT_MESH')(_edge_value('crease_edge', 'e.select')); op('transform.edge_bevelweight', 'EDIT_MESH')(_edge_value('bevel_weight_edge', 'e.select')); op('transform.vert_crease', 'EDIT_MESH')(_edge_value('crease_vert', 'v.select'))
@op('transform.vertex_random', 'EDIT_MESH')
def _(offset=0.0, uniform=0.0, normal=0.0, seed=0, **k):
    m = _active().data; s = _mesh_points(_active()); i = np.flatnonzero(s.on)
    if not len(i): return NO
    r = X.random_units(3 * len(i), seed).reshape(-1, 3).astype('f8'); z = 2 * r[:, 1] - 1; t = r[:, 2] * math.tau; q = np.sqrt(np.maximum(1 - z * z, 0)); d = np.stack([q * np.cos(t), q * np.sin(t), z], 1); f = offset * (r[:, 0] + (1 - r[:, 0]) * uniform)
    if normal: n = X.mesh_array(m, 'v.normal').reshape(-1, 3)[i].astype('f8'); n = n * np.where((n * d).sum(1) < 0, -1, 1)[:, None]; d = d + (n - d) * normal; d /= np.maximum(np.linalg.norm(d, axis=1, keepdims=True), 1e-30)
    p = s.L.copy(); p[i] += d * f[:, None]; s.put(p)
@op('transform.vertex_warp', 'EDIT_MESH')
def _(warp_angle=6.283185307, offset_angle=0.0, min=-1.0, max=1.0, viewmat=None, center=(0, 0, 0), **k):
    """Bends the line from min to max round a circle in the plane of the view; what lies beyond goes straight on."""
    s = _mesh_points(_active())
    if not s.on.any(): return NO
    V = np.eye(4) if viewmat is None or not np.any(viewmat) else _m(viewmat).reshape(4, 4); p = s.p @ V[:3, :3].T + V[:3, 3]; c = V[:3, :3] @ np.array(center, 'f8') + V[:3, 3]; q = p - c; a = np.array([math.cos(offset_angle), -math.sin(offset_angle)]); b = np.array([-a[1], a[0]])
    x, y = q[:, :2] @ a, q[:, :2] @ b; lo, hi = np.minimum(min, max), np.maximum(min, max); u = np.clip(x, lo, hi); t = warp_angle * (.5 - (u - lo) / np.maximum(hi - lo, 1e-12)); r = x - u; X2 = -y * np.sin(t) + r * np.cos(t); Y2 = y * np.cos(t) + r * np.sin(t)
    p[:, :2] = c[:2] + X2[:, None] * a + Y2[:, None] * b; s.write((p - V[:3, 3]) @ np.linalg.inv(V[:3, :3]).T)
@op('transform.edge_slide', 'EDIT_MESH')
def _(value=0.0, single_side=False, use_even=False, flipped=False, use_clamp=True, **k):
    m = _active().data; e = np.flatnonzero(X.mesh_array(m, 'e.select'))
    if not len(e): return NO
    if use_even: raise RuntimeError('not supported by Xen3D: transform.edge_slide with use_even')
    X.mesh_edit(m, 'edge_slide', {'edges': e.astype('i4'), 'value': float(np.clip(value, -1, 1) if use_clamp else value), 'single_side': bool(single_side)})
@op('transform.vert_slide', 'EDIT_MESH')
def _(value=0.0, **k): raise RuntimeError('not supported by Xen3D: transform.vert_slide picks its edges by the mouse; slide the edge with transform.edge_slide or place the vertices')
def _custom_name(name):
    c = S.scene().transform_orientation_slots[0]._get('custom'); i = 0; n = name
    while n in c: i += 1; n = f'{name}.{i:03d}'
    return n
@op('transform.create_orientation', 'ACTIVE')
def _(name='', use_view=False, use=False, overwrite=False):
    s = S.scene().transform_orientation_slots[0]; c = s._get('custom'); o = _active(); name = name or ({'MESH': ('Vertex', 'Edge', 'Face')[__import__('bpy._ops.select', fromlist=['x'])._low()]}.get(o.type, 'Object') if S.mode == 'EDIT' else o.name); name = name if overwrite else _custom_name(name)
    c[name] = (np.eye(3) if use_view else basis('NORMAL' if S.mode == 'EDIT' else 'LOCAL')).tolist(); s._set('custom', c); use and s._set('type', name)
@op('transform.delete_orientation')
def _():
    s = S.scene().transform_orientation_slots[0]; c = s._get('custom')
    if s.type not in c: return NO
    del c[s.type]; s._set('custom', c); s._set('type', 'GLOBAL')
@op('transform.select_orientation')
def _(orientation='GLOBAL'): S.scene().transform_orientation_slots[0].type = orientation
