"""`uv.*`: selection and the tools that move UVs without solving for them.

UVs have a selection of their own, one flag a corner, kept in the attributes Blender uses. With `use_uv_select_sync` it is the mesh's selection."""
from .base import *
from .mesh import _edited
from .select import _loops, _ev, _get, _column, _mode

NEAR = 1e-4  # UVs of a vertex closer than this are one


class Uv:
    """The UV map of a mesh being edited, a row a corner, with its selection."""
    def __init__(self, m):
        self.m = m; self.name = m.uv_layers.active.name; self.uv = X.mesh_array(m, 'a.' + self.name).reshape(-1, 2).astype('f8').copy(); self.lv, self.le, self.n, self.lf = _loops(m); self.c = len(self.lf); self.sync = bool(S.scene().tool_settings.use_uv_select_sync); self.mode = S.scene().tool_settings.uv_select_mode
        self.st = np.cumsum(self.n) - self.n; i = np.arange(self.c); self.nx = np.where(i + 1 == (self.st + self.n)[self.lf], self.st[self.lf], i + 1); self.pv = np.empty_like(self.nx); self.pv[self.nx] = i
        hid = _get(m, 'p.hide').astype(bool); self.seen = ~hid if self.sync else ~hid & _get(m, 'p.select').astype(bool)  # faces the UV editor shows
        self.see = self.seen[self.lf]; k = '.uv_select_'
        if self.sync: v, e, f = (_get(m, a).astype(bool) for a in ('v.select', 'e.select', 'p.select')); self.v, self.e, self.f = v[self.lv] & self.see, e[self.le] & self.see, f & self.seen
        else: self.v, self.e = (_column(m, k + a, self.c).astype(bool) & self.see for a in ('vert', 'edge')); self.f = _column(m, k + 'face', len(self.n)).astype(bool) & self.seen
        self._spot = self._isle = None
    @property
    def spot(self):
        """Corners that lie on one another at a vertex have the same number."""
        if self._spot is None:
            o = np.argsort(self.lv, kind='stable'); a, b = [], []; k = 1
            while True:  # each with those that follow it round the same vertex
                same = self.lv[o[k:]] == self.lv[o[:-k]] if k < self.c else np.zeros(0, bool)
                if not same.any(): break
                i, j = o[:-k][same], o[k:][same]; near = np.abs(self.uv[i] - self.uv[j]).max(1) < NEAR; a.append(i[near]); b.append(j[near]); k += 1
            self._spot = X.components(self.c, np.stack([np.concatenate(a), np.concatenate(b)], 1).astype('i4').ravel()) if a else np.arange(self.c)
        return self._spot
    def twins(self):
        """Pairs of corners whose edges are one edge of the mesh, and whether both ends lie together."""
        o = np.argsort(self.le, kind='stable'); s = self.le[o]; w = np.flatnonzero(s[1:] == s[:-1]); i, j = o[w], o[w + 1]; same = self.lv[i] == self.lv[j]; t = self.spot; a, b = t[i], t[self.nx[i]]; c, d = np.where(same, t[j], t[self.nx[j]]), np.where(same, t[self.nx[j]], t[j]); return i, j, (a == c) & (b == d)
    @property
    def isle(self):
        """The island of each face."""
        if self._isle is None: i, j, on = self.twins(); on &= self.see[i] & self.see[j]; self._isle = X.components(len(self.n), np.stack([self.lf[i[on]], self.lf[j[on]]], 1).astype('i4').ravel())
        return self._isle
    def every(self, a): return np.bincount(self.lf, ~a, len(self.n)) == 0
    def shared(self, a): on = np.zeros(self.c, bool); on[self.spot[a]] = True; return on[self.spot] & self.see
    def pick(self, v=None, e=None, f=None):
        """Sets the selection from corners, edges or faces, and lets the rest follow."""
        if f is not None: self.f = f & self.seen; self.e = self.f[self.lf]; self.v = self.shared(self.e)
        elif e is not None:
            self.e = e & self.see; i, j, on = self.twins(); w = on & (self.e[i] | self.e[j]); self.e[i[w]] = self.e[j[w]] = True; self.e &= self.see; self.v = self.shared(self.e | self.e[self.pv]); self.f = self.every(self.e) & self.seen
        else: self.v = v & self.see; self.e = self.v & self.v[self.nx]; self.f = self.every(self.v) & self.seen
        m = self.m
        for k, a, on in (('vert', self.v, 'CORNER'), ('edge', self.e, 'CORNER'), ('face', self.f, 'FACE')):
            k = '.uv_select_' + k
            if not any(x[0] == k for x in X.mesh_attributes(m)): X.mesh_add_attribute(m, k, 'BOOLEAN', on)
            X.mesh_assign(m, 'a.' + k, a)
        if self.sync:
            n = X.mesh_counts(m)
            for k, i, c in (('v.select', self.lv[self.v], n[0]), ('e.select', self.le[self.e], n[1])): a = np.zeros(c, bool); a[i] = True; X.mesh_assign(m, k, a)
            X.mesh_assign(m, 'p.select', self.f)
    def save(self): X.mesh_assign(self.m, 'a.' + self.name, self.uv.astype('f4').ravel())
    def pins(self): return _column(self.m, '.pn.' + self.name, self.c).astype(bool)


def _each(name, need=True):
    """An operator over every mesh in edit mode; `f(u, ...)` gives NO where it changed nothing."""
    def deco(f):
        @op('uv.' + name, 'EDIT_MESH')
        def g(**k):
            l = [Uv(o.data) for o in _edited() if X.mesh_uvs(o.data)[0]]
            if not l: raise RuntimeError(f'Operator bpy.ops.uv.{name}.poll() failed, context is incorrect (the mesh has no UV map)')
            r = [f(u, **k) for u in l]; return NO if all(x == NO for x in r) else None
        return f
    return deco


# ---- choosing ----
@op('uv.select_all', 'EDIT_MESH')
def _(action='TOGGLE'):
    l = [Uv(o.data) for o in _edited() if X.mesh_uvs(o.data)[0]]; a = ('DESELECT' if any(u.v.any() for u in l) else 'SELECT') if action == 'TOGGLE' else action
    for u in l:
        face = (u.mode in ('FACE', 'ISLAND')) if not u.sync else _mode() == (False, False, True)
        if a == 'INVERT': u.pick(f=~u.f) if face else u.pick(e=~u.e) if u.mode == 'EDGE' and not u.sync else u.pick(v=~u.v)
        else: u.pick(v=np.full(u.c, a == 'SELECT'))
@_each('select_more')
def _(u): u.pick(f=np.bincount(u.lf, u.shared(u.v), len(u.n)) > 0) if u.mode == 'FACE' else u.pick(v=u.shared(u.v | u.v[u.nx] | u.v[u.pv]))
@_each('select_less')
def _(u):
    if u.mode == 'FACE': u.pick(f=u.f & (np.bincount(u.lf, u.shared(~u.f[u.lf] & u.see), len(u.n)) == 0)); return
    u.pick(v=u.v & ~u.shared((~u.v | ~u.v[u.nx] | ~u.v[u.pv]) & u.see & (~u.v | (u.v & (~u.v[u.nx] | ~u.v[u.pv])))))
def _islands(u, on): w = np.zeros(len(u.n), bool); w[u.isle[u.lf[on]]] = True; return w[u.isle] & u.seen
@_each('select_linked')
def _(u): u.pick(v=_islands(u, u.v)[u.lf]) if u.mode != 'FACE' else u.pick(f=_islands(u, u.v))
@_each('select_pinned')
def _(u): u.pick(v=u.v | u.pins())
@_each('select_split')
def _(u): f = u.f.copy(); u.v = f[u.lf]; u.pick(v=u.v)
@_each('select_mode')
def _(u, type='VERTEX'):
    ts = S.scene().tool_settings
    if ts.uv_select_mode == type: return NO
    ts.uv_select_mode = type; u.mode = type; u.pick(v=u.v) if type == 'VERTEX' else u.pick(e=u.e) if type == 'EDGE' else u.pick(f=u.f)
@_each('hide')
def _(u, unselected=False):
    f = ~(np.bincount(u.lf, u.v, len(u.n)) > 0) if unselected else np.bincount(u.lf, u.v, len(u.n)) > 0; f &= u.seen
    if not f.any(): return
    if u.sync: X.mesh_assign(u.m, 'p.hide', _get(u.m, 'p.hide').astype(bool) | f)
    X.mesh_assign(u.m, 'p.select', _get(u.m, 'p.select').astype(bool) & ~f); u.see &= ~f[u.lf]; u.seen &= ~f; u.pick(v=u.v)
@op('uv.reveal', 'EDIT_MESH')
def _(select=True):
    for o in _edited():
        m = o.data
        if not X.mesh_uvs(m)[0]: continue
        old = Uv(m); m = old.m; new = ~old.seen
        if old.sync: return _impl['mesh.reveal'](select=select)
        X.mesh_assign(m, 'p.select', ~_get(m, 'p.hide').astype(bool)); u = Uv(m); u.pick(v=u.v | new[u.lf] if select else u.v)
@op('uv.cursor_set', 'EDIT_MESH')
def _(location=(0, 0)): S.scene()['_xen_uv_cursor'] = [float(x) for x in location]
def _cursor(): return np.array(S.scene().get('_xen_uv_cursor', (0, 0)), 'f8')
def _pixels(u):
    """The size of the first picture that the mesh's materials show; 256 where there is none, as in Blender."""
    for mat in u.m.materials:
        for n in (mat.node_tree.nodes if mat and mat.node_tree else ()):
            if n.type == 'TEX_IMAGE' and n.image and n.image.size[0]: return np.array(n.image.size, 'f8')
    return np.array([256., 256.])
@op('uv.snap_cursor', 'EDIT_MESH')
def _(target='PIXELS'):
    u = Uv(_edited()[0].data)
    if target == 'ORIGIN': c = np.zeros(2)
    elif target == 'PIXELS': s = _pixels(u); c = np.round(_cursor() * s) / s
    else:
        if not u.v.any(): return NO
        p = u.uv[u.v]; c = (p.min(0) + p.max(0)) / 2
    _impl['uv.cursor_set'](location=c.tolist())


# ---- placing ----
def _span(u): p = u.uv[u.v]; return (p.min(0) + p.max(0)) / 2
@_each('align')
def _(u, axis='ALIGN_AUTO', **k):
    if not u.v.any(): return NO
    p = u.uv[u.v]
    if axis == 'ALIGN_AUTO': d = p.max(0) - p.min(0); axis = 'ALIGN_Y' if d[0] >= d[1] else 'ALIGN_X'
    if axis in ('ALIGN_X', 'ALIGN_Y'): u.uv[u.v, 'XY'.index(axis[-1])] = p[:, 'XY'.index(axis[-1])].mean(); u.save(); return
    # Straightened: each open line of chosen edges between its ends.
    t = u.spot; i = np.flatnonzero(u.e); a, b = t[i], t[u.nx[i]]; q = np.unique(np.sort(np.stack([a, b], 1), 1), axis=0); deg = np.bincount(q.ravel(), minlength=u.c); grp = X.components(u.c, q.astype('i4').ravel()); new = u.uv.copy()
    for g in np.unique(grp[q[:, 0]]):
        w = np.flatnonzero((grp == g) & (deg > 0)); ends = w[deg[w] == 1]
        if len(ends) != 2 or (deg[w] > 2).any(): continue
        A, B = u.uv[ends[0]], u.uv[ends[1]]; d = B - A; r = u.uv[w] - A
        if axis == 'ALIGN_S': x = A + d * (r @ d / max(d @ d, 1e-30))[:, None]
        elif axis == 'ALIGN_T': x = np.stack([A[0] + d[0] * r[:, 1] / d[1] if abs(d[1]) > 1e-12 else u.uv[w, 0], u.uv[w, 1]], 1)
        else: x = np.stack([u.uv[w, 0], A[1] + d[1] * r[:, 0] / d[0] if abs(d[0]) > 1e-12 else u.uv[w, 1]], 1)
        new[w] = x
    on = u.v & (deg[t] > 0); u.uv[on] = new[t[on]]; u.save()
@_each('weld')
def _(u):
    if not u.v.any(): return NO
    u.uv[u.v] = _span(u); u.save()
@_each('pin')
def _(u, clear=False, invert=False):
    if not u.v.any(): return NO
    a = u.pins(); a = np.where(u.v, ~a if invert else not clear, a); k = '.pn.' + u.name
    if not any(x[0] == k for x in X.mesh_attributes(u.m)): X.mesh_add_attribute(u.m, k, 'BOOLEAN', 'CORNER')
    X.mesh_assign(u.m, 'a.' + k, a)
@_each('remove_doubles')
def _(u, threshold=.02, use_unselected=False, use_shared_vertex=False):
    i = np.flatnonzero(u.v)
    if not len(i): return NO
    if use_unselected: j = np.flatnonzero(~u.v & u.see); return _nearest(u, i, j, threshold) if len(j) else NO
    p = u.uv[i]; cell = np.floor(p / max(threshold, 1e-12)).astype('i8'); at = {}
    for k, c in enumerate(map(tuple, cell.tolist())): at.setdefault(c, []).append(k)
    free = np.ones(len(i), bool); P = p.tolist(); lv = u.lv[i]
    for k in range(len(i)):  # each still free corner gathers what is near it
        if not free[k]: continue
        x, y = cell[k]; near = [q for a in (-1, 0, 1) for b in (-1, 0, 1) for q in at.get((x + a, y + b), ()) if free[q] and math.hypot(P[q][0] - P[k][0], P[q][1] - P[k][1]) <= threshold and (not use_shared_vertex or lv[q] == lv[k])]
        free[near] = False
        if len(near) > 1: u.uv[i[near]] = p[near].mean(0)
    u.save()
def _nearest(u, i, j, t):
    from mathutils.kdtree import KDTree
    q = u.uv[j]; tree = KDTree(len(j)); [tree.insert((x, y, 0), k) for k, (x, y) in enumerate(q.tolist())]; tree.balance()
    for k in i: _, n, d = tree.find((*u.uv[k], 0)); u.uv[k] = q[n] if d <= t else u.uv[k]
    u.save()
@_each('snap_selected')
def _(u, target='PIXELS'):
    if not u.v.any(): return NO
    if target == 'PIXELS': s = _pixels(u); u.uv[u.v] = np.round(u.uv[u.v] * s) / s
    elif target == 'CURSOR': u.uv[u.v] = _cursor()
    elif target == 'CURSOR_OFFSET': u.uv[u.v] += _cursor() - _span(u)
    elif target == 'ADJACENT_UNSELECTED':
        o = ~u.v & u.see; c = X.mesh_counts(u.m)[0]; n = np.bincount(u.lv[o], minlength=c); w = u.v & (n[u.lv] > 0); u.uv[w] = np.stack([np.bincount(u.lv[o], u.uv[o, k], c) for k in (0, 1)], 1)[u.lv[w]] / n[u.lv[w], None]
    else: raise RuntimeError(f'not supported by Xen3D: uv.snap_selected target {target}')
    u.save()
@_each('move_on_axis')
def _(u, axis='X', type='UDIM', distance=1):
    if not u.v.any(): return NO
    u.uv[u.v, 'XY'.index(axis)] += distance * {'UDIM': 1, 'DYNAMIC': .1}.get(type) if type != 'PIXEL' else distance / _pixels(u)['XY'.index(axis)]; u.save()
@_each('reset')
def _(u):
    """Every chosen face fills the square."""
    n = u.n[u.lf]; k = np.arange(u.c) - u.st[u.lf]; on = _get(u.m, 'p.select').astype(bool)[u.lf]; a = math.tau * k / n
    x = np.where(n == 4, (k == 1) | (k == 2), np.where(n == 3, k > 0, .5 + .5 * np.sin(a))); y = np.where(n == 4, k > 1, np.where(n == 3, k > 1, .5 + .5 * np.cos(a))); u.uv[on] = np.stack([x, y], 1)[on].astype('f8'); u.save()
@_each('stitch')
def _(u, use_limit=False, snap_islands=True, limit=.01, static_island=0, midpoint_snap=False, clear_seams=True, mode='VERTEX', **k):
    """Brings the chosen UVs of one vertex together, first moving whole islands next to the one that stays."""
    if midpoint_snap: raise RuntimeError('not supported by Xen3D: uv.stitch at the midpoint')
    if not u.v.any(): return NO
    i, j, on = u.twins(); w = ~on & u.v[i] & u.v[u.nx[i]] & u.v[j] & u.v[u.nx[j]]; lone = np.zeros(X.mesh_counts(u.m)[0], bool)
    if snap_islands:
        isle = u.isle[u.lf]; ids = np.unique(isle[u.see]); keep = ids[min(static_island, len(ids) - 1)]; placed = {int(keep)}; a, b = i[w], j[w]; A, B = isle[a], isle[b]
        while True:
            fit = [(x, y, g) for p, q, P, Q in ((a, b, A, B), (b, a, B, A)) for g in np.unique(Q[np.isin(P, list(placed)) & ~np.isin(Q, list(placed))]) for s in [np.isin(P, list(placed)) & (Q == g)] for x, y in [(p[s], q[s])]]
            if not fit: break
            x, y, g = fit[0]; same = u.lv[x] == u.lv[y]; to = u.uv[np.r_[x, u.nx[x]]]; at = u.uv[np.r_[np.where(same, y, u.nx[y]), np.where(same, u.nx[y], y)]]; ca, cb = at.mean(0), to.mean(0); p, q = at - ca, to - cb; t = math.atan2((p[:, 0] * q[:, 1] - p[:, 1] * q[:, 0]).sum(), (p * q).sum()); c, s = math.cos(t), math.sin(t); f = isle == g; u.uv[f] = (u.uv[f] - ca) @ np.array([[c, s], [-s, c]]) + cb; placed.add(int(g))
        first = np.isin(isle, [int(keep)])
    else: ids = np.unique(u.isle[u.seen]); first = u.isle[u.lf] == ids[min(static_island, len(ids) - 1)]; lone[u.lv[u.v]] = True
    # The corners of a vertex along the joined edges take the place of the island that stays, else their mean.
    if lone.any(): w = ~on & lone[u.lv[i]] & lone[u.lv[u.nx[i]]]
    x, y = i[w], j[w]; same = u.lv[x] == u.lv[y]; p = np.stack([np.r_[x, u.nx[x]], np.r_[np.where(same, y, u.nx[y]), np.where(same, u.nx[y], y)]], 1); t = u.spot; grp = X.components(u.c, np.concatenate([p, np.stack([np.arange(u.c), t], 1)]).astype('i4').ravel()); hit = np.zeros(u.c, bool); hit[grp[p.ravel()]] = True; on = hit[grp] & u.see
    if lone.any(): grp = u.lv; on = lone[u.lv] & u.see  # single vertices: every corner of a chosen one
    if use_limit:
        lo, hi = (np.full((max(u.c, len(lone)), 2), z) for z in (np.inf, -np.inf)); np.minimum.at(lo, grp, u.uv); np.maximum.at(hi, grp, u.uv); on &= np.linalg.norm(np.where(hi > lo, hi - lo, 0), axis=1)[grp] <= limit
    s = on & first; N = max(u.c, len(lone)); n = np.bincount(grp[s], minlength=N); m = np.bincount(grp[on], minlength=N); mean = lambda q, n: np.stack([np.bincount(grp[q], u.uv[q, k], N) for k in (0, 1)], 1) / np.maximum(n, 1)[:, None]
    u.uv = np.where(on[:, None], np.where((n > 0)[:, None], mean(s, n), mean(on, m))[grp], u.uv); u.save(); u._spot = u._isle = None; u.pick(v=u.shared(u.v))
    if clear_seams and w.any(): a = _get(u.m, 'e.use_seam').astype(bool).copy(); a[u.le[i[w]]] = False; X.mesh_assign(u.m, 'e.use_seam', a)
@_each('seams_from_islands')
def _(u, mark_seams=True, mark_sharp=False):
    i, j, on = u.twins(); w = np.zeros(X.mesh_counts(u.m)[1], bool); s = ~on & u.see[i] & u.see[j] & u.f[u.lf[i]] & u.f[u.lf[j]]; w[u.le[i[s]]] = True
    if not w.any(): return NO
    for k, yes in (('e.use_seam', mark_seams), ('e.use_edge_sharp', mark_sharp)):
        if yes: X.mesh_assign(u.m, k, _get(u.m, k).astype(bool) | w)
@_each('mark_seam')
def _(u, clear=False): a = _get(u.m, 'e.use_seam').astype(bool).copy(); a[u.le[u.e]] = not clear; X.mesh_assign(u.m, 'e.use_seam', a)
@_each('follow_active_quads')
def _(u, mode='LENGTH_AVERAGE'):
    """From the active quad outwards, each quad continues the one it was reached from."""
    from .select import _active_of
    a = _active_of(u.m, 2)
    if a is None or a < 0: raise RuntimeError('Error: No active face')
    if u.n[a] != 4: raise RuntimeError('Error: Active face must be a quad')
    quad = (u.n == 4) & u.seen; o = np.argsort(u.le, kind='stable'); s = u.le[o]; w = np.flatnonzero(s[1:] == s[:-1]); twin = np.full(u.c, -1); cnt = np.bincount(u.le, minlength=X.mesh_counts(u.m)[1]); w = w[cnt[s[w]] == 2]; twin[o[w]] = o[w + 1]; twin[o[w + 1]] = o[w]
    e = _ev(u.m); co = _get(u.m, 'v.co').reshape(-1, 3).astype('f8'); L = np.linalg.norm(co[e[:, 0]] - co[e[:, 1]], axis=1)
    if mode == 'LENGTH_AVERAGE':  # over all rungs of the strip that an edge belongs to
        q = np.flatnonzero(u.n == 4); c = u.st[q]; pairs = np.concatenate([np.stack([u.le[c], u.le[c + 2]], 1), np.stack([u.le[c + 1], u.le[c + 3]], 1)]); g = X.components(len(L), pairs.astype('i4').ravel()); L = (np.bincount(g, L, len(L)) / np.maximum(np.bincount(g, minlength=len(L)), 1))[g]
    done = ~quad; done[a] = True; wave = np.array([a])
    while len(wave):
        c = (u.st[wave][:, None] + np.arange(4)).ravel(); t = twin[c]; k = t >= 0; c, t = c[k], t[k]; k = ~done[u.lf[t]]; c, t = c[k], t[k]; _, first = np.unique(u.lf[t], return_index=True); first = np.sort(first); c, t = c[first], t[first]
        n1, n2, n3 = u.nx[c], u.nx[u.nx[c]], u.pv[c]; same = u.lv[c] == u.lv[t]; p, q = u.uv[c], u.uv[n1]; bp, bq = p - u.uv[n3], q - u.uv[n2]  # c leads from p to q; behind them lie n3 and n2
        t1, t2, t3 = u.nx[t], u.nx[u.nx[t]], u.pv[t]; fp = np.where(same, u.le[t3], u.le[t1]); fq = np.where(same, u.le[t1], u.le[t3]); k = 1 if mode == 'EVEN' else (L[fp] + L[fq]) / np.maximum(L[u.le[n3]] + L[u.le[n1]], 1e-30)
        k = np.broadcast_to(k, len(c))[:, None]; u.uv[np.where(same, t, t1)] = p; u.uv[np.where(same, t1, t)] = q; u.uv[np.where(same, t3, t2)] = p + bp * k; u.uv[np.where(same, t2, t3)] = q + bq * k; wave = u.lf[t]; done[wave] = True
    u.save()


# ---- the layout as a picture ----
@op('uv.export_layout', 'EDIT_MESH')
def _(filepath='', export_all=False, export_tiles='NONE', modified=False, mode='PNG', size=(1024, 1024), opacity=.25, check_existing=True):
    """The outlines of the UV faces, filled with the colour of their material, as PNG or SVG."""
    if mode == 'EPS' or modified or export_tiles != 'NONE': raise RuntimeError('not supported by Xen3D: uv.export_layout as EPS, of the modified mesh or by tiles')
    if not filepath: raise RuntimeError('Error: uv.export_layout needs a filepath')
    faces = []
    for o in _edited():
        if not X.mesh_uvs(o.data)[0]: continue
        u = Uv(o.data); on = np.flatnonzero(np.ones(len(u.n), bool) if export_all else _get(u.m, 'p.select').astype(bool)); mats = [m.diffuse_color[:3] if m else (.8,) * 3 for m in u.m.materials] or [(.8,) * 3]; k = _get(u.m, 'p.material_index'); faces += [(u.uv[u.st[f]:u.st[f] + u.n[f]], mats[min(int(k[f]), len(mats) - 1)]) for f in on]
    w, h = size; path = bpy_path(filepath); path = path if path.lower().endswith('.' + mode.lower()) else path + '.' + mode.lower()
    if mode == 'SVG':
        out = [f'<?xml version="1.0" standalone="no"?>\n<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" xmlns="http://www.w3.org/2000/svg" version="1.1">']
        for p, c in faces: rgb = ', '.join(str(int(round(max(0, min(1, x)) * 255))) for x in c); out.append(f'<polygon stroke="black" stroke-width="1" fill="rgb({rgb})" fill-opacity="{opacity:.2g}" points="' + ' '.join(f'{x * w:.3f},{(1 - y) * h:.3f}' for x, y in p.tolist()) + '" />')
        open(path, 'w', encoding='utf-8').write('\n'.join(out) + '\n</svg>\n'); return
    rgba = X.uv_layout(w, h, np.concatenate([p for p, _ in faces]).astype('f4').ravel() if faces else np.zeros(0, 'f4'), np.array([len(p) for p, _ in faces], 'i4'), np.array([c for _, c in faces], 'f4').ravel(), float(opacity))
    import struct, zlib
    part = lambda k, d: struct.pack('>I', len(d)) + k + d + struct.pack('>I', zlib.crc32(k + d)); rows = np.insert(np.frombuffer(rgba, 'u1').reshape(h, w * 4), 0, 0, axis=1).tobytes()
    with open(path, 'wb') as f: f.write(b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0)) + part(b'IDAT', zlib.compress(rows, 6)) + part(b'IEND', b''))
def bpy_path(p): from .. import path; return path.abspath(p)
