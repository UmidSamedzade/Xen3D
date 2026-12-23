"""`mesh.select_*`, hiding, and what else changes only which elements of the edited mesh are chosen."""
from .base import *
from .mesh import _mesh, _select, _pick
KINDS = ('v.select', 'e.select', 'p.select')


def _mode(): return tuple(bool(x) for x in S.scene().tool_settings.mesh_select_mode)
def _low(): m = _mode(); return 0 if m[0] else 1 if m[1] else 2
def _step(what, m=None, mode=None, **k): return X.mesh_select(m or _mesh(), what, mode or _mode(), k)
def _get(m, k): return X.mesh_array(m, k)
def _hidden(m, d): return X.mesh_array(m, ('v.hide', 'e.hide', 'p.hide')[d]).astype(bool)
def _live(m):
    """The BMesh a script holds of the mesh in edit mode, if any; it knows what was picked last."""
    b = sys.modules.get('bmesh'); return b and b._live(m)
def _history(m): b = _live(m); return [(e._d, e._i) for e in b.select_history if e.is_valid] if b else []
def _active_of(m, d):
    """The last picked element of a kind, else the active face, else the first chosen one."""
    h = [i for k, i in _history(m) if k == d]
    if h: return h[-1]
    b = _live(m)
    if d == 2 and b and b.faces.active is not None and b.faces.active.is_valid: return b.faces.active._i
def _put(m, d, on, flush=True):
    """Chooses exactly these of a kind; the rest follows."""
    X.mesh_assign(m, KINDS[d], np.asarray(on, bool) & ~_hidden(m, d)); flush and X.mesh_select(m, 'flush', tuple(i == d for i in range(3)), {})
def _by(on, extend, d=None):
    """Adds to the selection, or replaces it, by a mask over one kind; that kind then rules the others."""
    m = _mesh(); d = _low() if d is None else d
    _put(m, d, on | (_get(m, KINDS[d]).astype(bool) if extend else False))
def _ev(m): return _get(m, 'e.vertices').reshape(-1, 2)
def _co(m): return _get(m, 'v.co').reshape(-1, 3)
def _loops(m): n = _get(m, 'p.loop_total'); return _get(m, 'l.vertex_index'), _get(m, 'l.edge_index'), n, np.repeat(np.arange(len(n)), n)
def _edge_faces(m): return np.bincount(_get(m, 'l.edge_index'), minlength=X.mesh_counts(m)[1])
def _sides(m, d):
    """How many edges a vertex has, or faces an edge."""
    return np.bincount(_ev(m).ravel(), minlength=X.mesh_counts(m)[0]) if d == 0 else _edge_faces(m)


@op('mesh.select_all', 'EDIT_MESH')
def _(action='TOGGLE'):
    m = _mesh(); d = _low(); now = _get(m, KINDS[d]).astype(bool)
    if action == 'TOGGLE': action = 'DESELECT' if any(_get(m, k).any() for k in KINDS) else 'SELECT'
    _put(m, d, {'SELECT': np.ones(len(now), bool), 'DESELECT': np.zeros(len(now), bool), 'INVERT': ~now}[action]); b = _live(m)
    if b and action != 'SELECT': b.select_history.clear()
@op('mesh.select_mode', 'EDIT_MESH')
def _(type='VERT', use_extend=False, use_expand=False, action='TOGGLE', get=None, set=None):
    t = S.scene().tool_settings; old = _mode(); i = ('VERT', 'EDGE', 'FACE').index(type); new = list(old)
    if action == 'TOGGLE': new = [x != (j == i) for j, x in enumerate(old)] if use_extend else [j == i for j in range(3)]
    else: new[i] = action == 'ENABLE'
    if not any(new) or tuple(new) == old: return NO
    t.mesh_select_mode = new; m = _mesh()
    was = 0 if old[0] else 1 if old[1] else 2; now = _low()
    if use_expand and now > was:  # an edge or face is taken when any part of it was
        v = _get(m, 'v.select').astype(bool); lv, le, n, lf = _loops(m)
        if now == 1: return _put(m, 1, v[_ev(m)].any(1)) or DONE
        return _put(m, 2, np.bincount(lf, v[lv] if was == 0 else _get(m, 'e.select')[le], len(n)) > 0) or DONE
    if use_expand:  # going down, only what has nothing unchosen round it stays
        lv, le, n, lf = _loops(m); f = _get(m, 'p.select').astype(bool); e = _get(m, 'e.select').astype(bool); ev = _ev(m); c = X.mesh_counts(m)
        if now == 1: return _put(m, 1, (np.bincount(le, ~f[lf], c[1]) == 0) & (np.bincount(le, minlength=c[1]) > 0)) or DONE
        bad, all_ = (np.bincount(lv, ~f[lf], c[0]), np.bincount(lv, minlength=c[0])) if was == 2 else (np.bincount(ev.ravel(), np.repeat(~e, 2), c[0]), np.bincount(ev.ravel(), minlength=c[0])); return _put(m, 0, (bad == 0) & (all_ > 0)) or DONE
    _step('flush')
@op('mesh.select_more', 'EDIT_MESH')
def _(use_face_step=True): _step('more', face_step=use_face_step)
@op('mesh.select_less', 'EDIT_MESH')
def _(use_face_step=True): _step('less', face_step=use_face_step)
@op('mesh.select_linked', 'EDIT_MESH')
def _(delimit={'SEAM'}): _step('linked', delimit=sorted(delimit))
@op('mesh.select_linked_pick', 'EDIT_MESH')
def _(deselect=False, delimit={'SEAM'}, object_index=-1, index=-1):
    m = _mesh(); n = X.mesh_counts(m)
    if not 0 <= index < sum(n[:3]): return NO
    d = 0 if index < n[0] else 1 if index < n[0] + n[1] else 2; index -= sum(n[:d]); old = [_get(m, k).astype(bool) for k in KINDS]; one = np.zeros(n[d], bool); one[index] = True; _put(m, d, one); _step('linked', delimit=sorted(delimit))
    for k, a in zip(KINDS, old): b = _get(m, k).astype(bool); X.mesh_assign(m, k, a & ~b if deselect else a | b)
    _step('flush')
@op('mesh.select_loose', 'EDIT_MESH')
def _(extend=False):
    m = _mesh(); d = _low(); f = _edge_faces(m)
    if d == 0: on = _sides(m, 0) == 0
    elif d == 1: on = f == 0
    else: lv, le, n, lf = _loops(m); on = np.bincount(lf, f[le] > 1, len(n)) == 0
    _by(on, extend)
@op('mesh.select_random', 'EDIT_MESH')
def _(ratio=0.5, seed=0, action='SELECT'):
    m = _mesh(); d = _low(); h = np.flatnonzero(~_hidden(m, d)); on = _get(m, KINDS[d]).astype(bool); on[_shuffled(h, seed)[:int(len(h) * ratio)]] = action == 'SELECT'; _put(m, d, on)
def _shuffled(a, seed):
    """In the order Blender's generator gives: the usual 48-bit linear congruential one, swapping from the end."""
    return X.shuffle_ids(a.astype('i4'), seed)
@op('mesh.select_ungrouped', 'EDIT_MESH')
def _(extend=False):
    m = _mesh()
    if _low() != 0 or not X.group_names(m): raise RuntimeError('Error: No weights/vertex groups on object')
    n = X.mesh_counts(m)[0]; _by(~X.weights_array(m, None, True).reshape(n, -1).any(1), extend)
@op('mesh.select_face_by_sides', 'EDIT_MESH')
def _(number=4, type='EQUAL', extend=True): m = _mesh(); n = _get(m, 'p.loop_total'); _faces({'LESS': n < number, 'EQUAL': n == number, 'GREATER': n > number, 'NOTEQUAL': n != number}[type], extend)
def _faces(on, extend):
    """Chosen faces bring their vertices and edges whatever the mode."""
    m = _mesh(); on = on & ~_hidden(m, 2); lv, le, n, lf = _loops(m)
    for k, i in ((KINDS[0], lv), (KINDS[1], le)): a = _get(m, k).astype(bool) if extend else np.zeros(X.mesh_counts(m)[0 if k == KINDS[0] else 1], bool); a[i[on[lf]]] = True; X.mesh_assign(m, k, a)
    X.mesh_assign(m, KINDS[2], on | (_get(m, KINDS[2]).astype(bool) if extend else False)); _step('flush')
@op('mesh.select_by_pole_count', 'EDIT_MESH')
def _(pole_count=4, type='NOTEQUAL', extend=False, exclude_nonmanifold=True):
    m = _mesh(); n = _sides(m, 0); on = {'LESS': n < pole_count, 'EQUAL': n == pole_count, 'GREATER': n > pole_count, 'NOTEQUAL': n != pole_count}[type]
    if exclude_nonmanifold: on &= _inner(m)
    if _mode()[0]: return _by(on, extend, 0)
    e = _ev(m); lv, le, c, lf = _loops(m)
    if _low() == 1: _by(on[e].any(1), extend, 1)
    else: _by(np.bincount(lf, on[lv], len(c)) > 0, extend, 2)
def _inner(m):
    """Vertices with only two-sided edges round them."""
    bad = np.bincount(_ev(m).ravel(), np.repeat(_edge_faces(m) != 2, 2), X.mesh_counts(m)[0]) > 0; return ~bad & (_sides(m, 0) > 0)
@op('mesh.select_non_manifold', 'EDIT_MESH')
def _(extend=True, use_wire=True, use_boundary=True, use_multi_face=True, use_non_contiguous=True, use_verts=True):
    if _low() == 2: raise RuntimeError("Error: Doesn't work in face selection mode")
    if not extend: _select(_mesh(), lambda k: False)
    _step('non_manifold', wire=use_wire, boundary=use_boundary, multi=use_multi_face, contiguous=use_non_contiguous, verts=use_verts)
@op('mesh.select_interior_faces', 'EDIT_MESH')
def _(): m = _mesh(); lv, le, n, lf = _loops(m); on = np.bincount(lf, _edge_faces(m)[le] < 3, len(n)) == 0; _faces(on, True)
@op('mesh.edges_select_sharp', 'EDIT_MESH')
def _(sharpness=0.523599):
    m = _mesh(); a = _turns(m); _edges(a > sharpness)
def _edges(on, extend=True):
    m = _mesh(); on = on & ~_hidden(m, 1); on |= _get(m, KINDS[1]).astype(bool) if extend else False; X.mesh_assign(m, KINDS[1], on); X.mesh_select(m, 'flush', (False, True, False), {}); _step('flush') if not _mode()[2] or _low() < 2 else None
def _turns(m):
    """The angle between the two faces of each edge; -1 where there are not two."""
    le = _get(m, 'l.edge_index'); lf = _loops(m)[3]; f = _edge_faces(m); o = np.argsort(le, kind='stable'); two = f == 2; at = (np.cumsum(f) - f)[two]; n = _get(m, 'p.normal').reshape(-1, 3).astype('f8'); a, b = n[lf[o[at]]], n[lf[o[at + 1]]]; r = np.full(len(f), -1.0); r[two] = 2 * np.arctan2(np.linalg.norm(a - b, axis=1), np.linalg.norm(a + b, axis=1)); return r
@op('mesh.faces_select_linked_flat', 'EDIT_MESH')
def _(sharpness=0.0174533): _step('flat', angle=sharpness); _step('flush')
@op('mesh.region_to_loop', 'EDIT_MESH')
def _():
    if not _step('region_to_loop'): return NO
    t = S.scene().tool_settings; _mode()[2] and _low() == 2 and setattr(t, 'mesh_select_mode', [False, True, False])
@op('mesh.loop_to_region', 'EDIT_MESH')
def _(select_bigger=False): _step('loop_to_region', bigger=select_bigger)
@op('mesh.select_edge_loop_multi', 'EDIT_MESH')
def _(delimit_edge_loop={'NGONS', 'OUTER_CORNERS'}): _step('loops', delimit=sorted(delimit_edge_loop))
@op('mesh.select_edge_ring_multi', 'EDIT_MESH')
def _(delimit_edge_ring={'NGONS'}): _step('rings', delimit=sorted(delimit_edge_ring))
@op('mesh.select_boundary_loop_multi', 'EDIT_MESH')
def _(delimit_edge_loop=(), extend=True):
    m = _mesh(); on = _get(m, KINDS[1]).astype(bool); b = _edge_faces(m) == 1
    if not (on & b).any(): raise RuntimeError('Error: No boundary edges selected')
    if not extend: X.mesh_assign(m, KINDS[1], on & b)
    _step('loops' if delimit_edge_loop else 'border', delimit=sorted(delimit_edge_loop))
@op('mesh.select_axis', 'EDIT_MESH')
def _(orientation='LOCAL', sign='POS', axis='X', threshold=0.0001):
    from .transform import basis
    m = _mesh(); a = _active_of(m, 0)
    if a is None: raise RuntimeError('Error: This operator requires an active vertex (last selected)')
    ax = 'XYZ'.index(axis); o = _active(); w = np.array(o.matrix_world); co = _co(m)
    p = co[:, ax] if orientation == 'LOCAL' else (co @ w[:3, :3].T) @ np.array(basis(orientation))[:3, ax]
    d = p - p[a]; _by({'POS': d >= -threshold, 'NEG': d <= threshold, 'ALIGN': np.abs(d) <= threshold}[sign], False, 0)
@op('mesh.select_mirror', 'EDIT_MESH')
def _(axis={'X'}, extend=False):
    """Moves the selection to what lies opposite."""
    m = _mesh(); d = _low(); co = _co(m); lv, le, n, lf = _loops(m); ev = _ev(m)
    for a in sorted(axis):
        f = np.ones(3); f['XYZ'.index(a)] = -1; to = X.nearest_ids(co.astype('f4'), (co * f).astype('f4'), 2e-5); old = _get(m, KINDS[d]).astype(bool); new = np.zeros(len(old), bool)
        if d == 0: t = to
        elif d == 1: key = {tuple(sorted(e)): i for i, e in enumerate(ev.tolist())}; t = np.array([key.get(tuple(sorted(to[e].tolist())), -1) for e in ev])
        else: s = np.split(lv, np.cumsum(n)[:-1]); key = {tuple(sorted(x.tolist())): i for i, x in enumerate(s)}; t = np.array([key.get(tuple(sorted(to[x].tolist())), -1) for x in s])
        t = t[old]; new[t[t >= 0]] = True; _put(m, d, new | (old if extend else False))
@op('mesh.select_nth', 'EDIT_MESH')
def _(skip=1, nth=1, offset=0):
    m = _mesh(); h = _history(m); d = h[-1][0] if h else _low(); a = _active_of(m, d)
    if a is None or not _get(m, KINDS[d])[a]: raise RuntimeError('Error: Mesh object(s) have no active vertex/edge/face')
    _step('nth', kind=('VERT', 'EDGE', 'FACE')[d], **{'from': a}, skip=skip, nth=nth, offset=offset); _step('flush')
@op('mesh.shortest_path_select', 'EDIT_MESH')
def _(edge_mode='SELECT', use_face_step=False, use_topology_distance=False, use_fill=False, skip=0, nth=1, offset=0):
    m = _mesh(); d = _low(); h = [i for k, i in _history(m) if k == d]
    if len(h) < 2: h = np.flatnonzero(_get(m, KINDS[d])).tolist(); h = h if len(h) == 2 else []
    if len(h) < 2: raise RuntimeError('Error: Path selection requires two matching elements to be selected')
    return _path(m, d, h[-1], h[-2], edge_mode, use_face_step, use_topology_distance, use_fill, skip, nth, offset)
@op('mesh.shortest_path_pick', 'EDIT_MESH')
def _(edge_mode='SELECT', use_face_step=False, use_topology_distance=False, use_fill=False, skip=0, nth=1, offset=0, index=-1):
    m = _mesh(); n = X.mesh_counts(m)
    if not 0 <= index < sum(n[:3]): return NO
    d = 0 if index < n[0] else 1 if index < n[0] + n[1] else 2; index -= sum(n[:d]); a = _active_of(m, d)
    return NO if a is None else _path(m, d, a, index, edge_mode, use_face_step, use_topology_distance, use_fill, skip, nth, offset)
def _path(m, d, a, b, edge_mode, face_step, topo, fill, skip, nth, offset):
    p = X.mesh_path(m, ('VERT', 'EDGE', 'FACE')[d], a, b, face_step, topo, fill)
    if skip and not fill: p = [x for i, x in enumerate(p) if (i + offset) % (skip + nth) < nth]
    if d == 1 and edge_mode != 'SELECT':
        k = {'SEAM': 'e.use_seam', 'SHARP': 'e.use_edge_sharp', 'CREASE': 'e.crease', 'BEVEL': 'e.bevel_weight', 'FREESTYLE': 'e.use_freestyle_mark'}[edge_mode]; x = _get(m, k).copy(); x[p] = 0 if x[p].all() else 1; X.mesh_assign(m, k, x); return
    on = _get(m, KINDS[d]).astype(bool); on[p] = True; _put(m, d, on)


# ---- alike ----
@op('mesh.select_similar', 'EDIT_MESH')
def _(type=None, compare='EQUAL', threshold=0.0):
    m = _mesh(); type = type or {0: 'VERT_NORMAL', 1: 'EDGE_LENGTH', 2: 'FACE_MATERIAL'}[_low()]; d = {'V': 0, 'E': 1, 'F': 2}[type[0]]; on = _get(m, KINDS[d]).astype(bool)
    if not on.any(): raise RuntimeError(f"Error: No {('vertex', 'edge', 'face')[d]} selected")
    v = _trait(m, type); keep = on if type == 'FACE_MATERIAL' and not len(m.materials) else _alike(v, v[on], compare, threshold, type); _put(m, d, keep | on)
def _trait(m, t):
    n = X.mesh_counts(m); ev = _ev(m); W = np.array(_active().matrix_world)[:3, :3]
    if t == 'VERT_NORMAL': return _dirs(_get(m, 'v.normal').reshape(-1, 3), W, True)
    if t == 'VERT_EDGES': return _sides(m, 0)
    if t == 'VERT_FACES': return np.bincount(_get(m, 'l.vertex_index'), minlength=n[0])
    if t == 'VERT_CREASE': return _column(m, 'crease_vert', n[0])
    if t == 'VERT_GROUPS': return X.weights_array(m, None, True).reshape(n[0], -1)
    if t[:4] == 'EDGE':
        d = (_co(m)[ev[:, 1]] - _co(m)[ev[:, 0]]) @ W.T
        if t == 'EDGE_LENGTH': return np.linalg.norm(d, axis=1)
        if t == 'EDGE_DIR': return d / np.maximum(np.linalg.norm(d, axis=1, keepdims=True), 1e-30)
        if t == 'EDGE_FACES': return _edge_faces(m)
        if t == 'EDGE_FACE_ANGLE': a = _turns(m); return np.where(a < 0, math.radians(400), a)
        if t == 'EDGE_CREASE': return _column(m, 'crease_edge', n[1])
        if t == 'EDGE_BEVEL': return _column(m, 'bevel_weight_edge', n[1])
        return _get(m, {'EDGE_SEAM': 'e.use_seam', 'EDGE_SHARP': 'e.use_edge_sharp', 'EDGE_FREESTYLE': 'e.use_freestyle_mark'}[t]).astype('i4')
    if t == 'FACE_MATERIAL': return _get(m, 'p.material_index')
    if t == 'FACE_SIDES': return _get(m, 'p.loop_total')
    if t == 'FACE_SMOOTH': return _get(m, 'p.use_smooth').astype('i4')
    if t == 'FACE_AREA': return _get(m, 'p.area')
    if t == 'FACE_PERIMETER': lv, le, c, lf = _loops(m); return np.bincount(lf, _trait(m, 'EDGE_LENGTH')[le], len(c))
    nor = _dirs(_get(m, 'p.normal').reshape(-1, 3), W, True)
    if t == 'FACE_NORMAL': return nor
    if t == 'FACE_COPLANAR': w = np.array(_active().matrix_world); c = _co(m)[_get(m, 'l.vertex_index')[_get(m, 'p.loop_start')]] @ W.T + w[:3, 3]; return np.concatenate([nor, (nor * c).sum(1, keepdims=True)], 1)
    raise RuntimeError(f'not supported by Xen3D: select_similar {t}')
def _dirs(n, W, normal): d = n @ (np.linalg.inv(W) if normal else W.T); return d / np.maximum(np.linalg.norm(d, axis=1, keepdims=True), 1e-30)
def _column(m, name, n):
    return X.mesh_array(m, 'a.' + name) if any(a[0] == name for a in X.mesh_attributes(m)) else np.zeros(n)
def _alike(v, want, compare, t, kind):
    """As Blender 5.2.1 answers, also where it is odd: some traits ignore `compare`, lengths are compared squared, and LESS finds nothing for lengths, areas and perimeters."""
    if kind in ('VERT_NORMAL', 'FACE_NORMAL', 'EDGE_DIR', 'FACE_COPLANAR'):
        r = t if kind == 'FACE_COPLANAR' else 2 * math.sin(min(t, 1) * math.pi / 2)
        if kind == 'EDGE_DIR': want = np.concatenate([want, -want])
        return X.near_any(v.shape[1], v.astype('f4').ravel(), np.unique(want.round(6), axis=0).astype('f4').ravel(), r + 2e-6)
    if kind == 'EDGE_LENGTH': v, want = v * v, want * want
    if kind in ('EDGE_FACE_ANGLE', 'FACE_SMOOTH'): compare = 'EQUAL'
    if kind == 'EDGE_FACE_ANGLE':  # an edge without two faces is like no other
        want = want[want < 7]
        if not len(want): return np.zeros(len(v), bool)
    if compare == 'LESS' and kind in ('EDGE_LENGTH', 'FACE_AREA', 'FACE_PERIMETER'): return np.zeros(len(v), bool)
    if kind == 'VERT_GROUPS': return (v[:, want.any(0)]).any(1)
    if v.dtype.kind in 'iu' or kind in ('VERT_FACES', 'VERT_EDGES', 'EDGE_FACES', 'FACE_SIDES'): return {'EQUAL': np.isin(v, want), 'GREATER': v > want.min(), 'LESS': v < want.max()}[compare]
    want = np.sort(want)
    if compare == 'GREATER': return v >= want[0] - t
    if compare == 'LESS': return v <= want[-1] + t
    i = np.searchsorted(want, v); near = np.minimum(np.abs(v - want[np.minimum(i, len(want) - 1)]), np.abs(v - want[np.maximum(i - 1, 0)])); return near <= t + 1e-7


# ---- hiding ----
@op('mesh.hide', 'EDIT_MESH')
def _(unselected=False):
    """What is hidden takes everything it holds with it; the rest is deselected."""
    m = _mesh(); d = _low(); on = _get(m, KINDS[d]).astype(bool)
    if unselected: on = ~on
    v, e, f = (_hidden(m, i) for i in range(3)); lv, le, n, lf = _loops(m); ev = _ev(m)
    if d == 0: v = v | on; e = e | v[ev].any(1); f = f | (np.bincount(lf, v[lv], len(n)) > 0)
    elif d == 1: e = e | on; f = f | (np.bincount(lf, e[le], len(n)) > 0)
    else: f = f | on
    if d == 2: e = e | ((np.bincount(le, ~f[lf], len(ev)) == 0) & (np.bincount(le, f[lf], len(ev)) > 0)); v = v | ((np.bincount(ev.ravel(), np.repeat(~e, 2), len(v)) == 0) & (np.bincount(ev.ravel(), minlength=len(v)) > 0))
    for k, a in (('v.hide', v), ('e.hide', e), ('p.hide', f)): X.mesh_assign(m, k, a)
    if unselected: _step('flush')
    else: _select(m, lambda k: False)
@op('mesh.reveal', 'EDIT_MESH')
def _(select=True):
    m = _mesh(); h = [_hidden(m, i) for i in range(3)]
    if not any(x.any() for x in h): return NO
    for k in ('v.hide', 'e.hide', 'p.hide'): X.mesh_assign(m, k, np.zeros(len(h['vep'.index(k[0])]), bool))
    if select: [X.mesh_assign(m, k, _get(m, k).astype(bool) | x) for k, x in zip(KINDS, h)]
    _step('flush')
