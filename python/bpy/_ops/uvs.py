from .base import *
from .mesh import _edited, _mesh


# ---- UVs ----
def _uv(op, **k):
    """On the selected faces of every mesh in edit mode, as one job, so that all share the square."""
    todo = []
    for m in [o.data for o in _edited()]:
        if not X.mesh_array(m, 'p.select').any(): continue
        if not X.mesh_uvs(m)[0]:
            if op not in ('unwrap', 'smart_project', 'cube'): continue
            m.uv_layers.new(name='UVMap')
        todo.append(m)
    if not todo: return NO
    if len(todo) == 1: m = todo[0]; f = X.mesh_array(m, 'p.select'); X.uv_op(m, op, None if f.all() else f, k); return
    def key(m): return 'a.' + m.uv_layers.active.name
    def total(what, at=None): return np.concatenate([X.mesh_array(m, what) + (0 if at is None else at[i]) for i, m in enumerate(todo)])
    counts = [X.mesh_counts(m) for m in todo]; first = np.cumsum([0] + [c[0] for c in counts]); lv = total('l.vertex_index', first); size = total('p.loop_total'); end = np.cumsum(size)
    one = X.MeshData(total('v.co').reshape(-1, 3), [lv[e - n:e].tolist() for e, n in zip(end.tolist(), size.tolist())], total('e.vertices', first).reshape(-1, 2).tolist())
    X.mesh_assign(one, 'e.use_seam', total('e.use_seam')); X.mesh_add_attribute(one, 'UVMap', 'FLOAT2', 'CORNER'); X.mesh_assign(one, 'a.UVMap', np.concatenate([X.mesh_array(m, key(m)) for m in todo]))
    f = total('p.select').astype(bool); X.uv_op(one, op, None if f.all() else f, k); uv = X.mesh_array(one, 'a.UVMap').reshape(-1, 2); at = 0
    for m, c in zip(todo, counts): X.mesh_assign(m, key(m), uv[at:at + c[3]].ravel()); at += c[3]
@op('uv.smart_project', 'EDIT_MESH')
def _(correct_aspect=True, **k): return _uv('smart_project', **k)
@op('uv.cube_project', 'EDIT_MESH')
def _(correct_aspect=True, **k): return _uv('cube', **k)
_ROUND = {  # axes, signs and starting angle that put a mesh into the projector's space; measured
    ('VIEW_ON_EQUATOR', 'POLAR_ZX'): ((0, 2, 1), (-1, 1, 1), .5), ('VIEW_ON_EQUATOR', 'POLAR_ZY'): ((1, 2, 0), (-1, 1, -1), .5), ('VIEW_ON_POLES', 'POLAR_ZX'): ((0, 1, 2), (-1, -1, 1), .25),
    ('VIEW_ON_POLES', 'POLAR_ZY'): ((0, 1, 2), (-1, -1, 1), .5), ('ALIGN_TO_OBJECT', 'POLAR_ZX'): ((0, 1, 2), (-1, -1, 1), 0), ('ALIGN_TO_OBJECT', 'POLAR_ZY'): ((0, 1, 2), (-1, -1, 1), .25)}
def _round(ball, direction='VIEW_ON_EQUATOR', align='POLAR_ZX', pole='PINCH', seam=False, radius=1.0, correct_aspect=True, clip_to_bounds=False, scale_to_bounds=False):
    """Cylinder and sphere projection; each face is kept in one piece across the back seam."""
    if seam: raise RuntimeError('not supported by Xen3D: preserving seams in a cylinder or sphere projection')
    m = _mesh()
    if not X.mesh_uvs(m)[0]: m.uv_layers.new(name='UVMap')
    pick = X.mesh_array(m, 'p.select').astype(bool)
    if not pick.any(): return NO
    axes, signs, turn = _ROUND[direction, align]; loops = np.repeat(pick, X.mesh_array(m, 'p.loop_total')); face = np.repeat(np.arange(len(pick)), X.mesh_array(m, 'p.loop_total'))[loops]
    P = X.mesh_array(m, 'v.co').reshape(-1, 3)[X.mesh_array(m, 'l.vertex_index')[loops]][:, axes].astype('f8') * signs; r = np.hypot(P[:, 0], P[:, 1]); at_pole = r < 1e-5
    u = np.where(at_pole, .5, (np.arctan2(P[:, 0], -P[:, 1]) / math.tau + .5 + turn) % 1); u = np.where(u > 1 - 1e-6, 0, u); v = 1 - np.arccos(np.clip(P[:, 2] / np.maximum(np.linalg.norm(P, axis=1), 1e-30), -1, 1)) / math.pi if ball else (P[:, 2] / (1 if direction == 'ALIGN_TO_OBJECT' else radius) + 1) / 2  # as measured
    _, at = np.unique(face, return_inverse=True); n = at.max() + 1; ring = ~at_pole; i = np.flatnonzero(ring); i = i[np.lexsort((u[i], at[i]))]  # what lies below a gap of more than half a turn belongs on the far side
    gap = np.flatnonzero((at[i][1:] == at[i][:-1]) & (np.diff(u[i]) > .5 + 1e-6)); cut = np.full(n, -1.0); cut[at[i][gap]] = u[i][gap]; u = np.where(ring & (u <= cut[at]), u + 1, u)
    if pole == 'FAN': count = np.bincount(at[ring], minlength=n); u = np.where(at_pole & (count[at] > 0), (np.bincount(at[ring], u[ring], n) / np.maximum(count, 1))[at], u)
    uv = np.stack([u, v], 1)
    if scale_to_bounds: lo = uv.min(0); uv = (uv - lo) / np.maximum(uv.max(0) - lo, 1e-30)
    elif clip_to_bounds: uv = np.clip(uv, 0, 1)
    key = 'a.' + m.uv_layers.active.name; a = X.mesh_array(m, key).reshape(-1, 2).copy(); a[loops] = uv; X.mesh_assign(m, key, a.ravel())
@op('uv.cylinder_project', 'EDIT_MESH')
def _(**k): return _round(False, **k)
@op('uv.sphere_project', 'EDIT_MESH')
def _(**k): return _round(True, **k)
@op('uv.unwrap', 'EDIT_MESH')
def _(correct_aspect=True, use_subsurf_data=False, use_weights=False, weight_group='', weight_factor=1.0, use_original_bounds=False, **k):
    if use_subsurf_data or use_weights: raise RuntimeError('not supported by Xen3D: uv.unwrap use_subsurf_data / use_weights')
    return _uv('unwrap', **k)
@op('uv.pack_islands', 'EDIT_MESH')
def _(udim_source='CLOSEST_UDIM', **k): return _uv('pack', **k)
@op('uv.average_islands_scale', 'EDIT_MESH')
def _(**k): return _uv('average', **k)
@op('uv.minimize_stretch', 'EDIT_MESH')
def _(**k): return _uv('stretch', **{'iterations': 0, **k})
@op('uv.lightmap_pack')
def _(PREF_CONTEXT='SEL_FACES', PREF_PACK_IN_ONE=True, PREF_NEW_UVLAYER=False, PREF_BOX_DIV=12, PREF_MARGIN_DIV=0.1):
    """Every face its own island, laid flat at true size, then packed together."""
    edit = S.mode == 'EDIT'; todo = []
    for o in ([x for x in _sel() if x.type == 'MESH'] or [_active()]) if not edit else _edited():
        m = o.data
        if any(m == x[0] for x in todo): continue
        if PREF_NEW_UVLAYER or not X.mesh_uvs(m)[0]: m.uv_layers.active = m.uv_layers.new(name='UVMap')
        n = X.mesh_array(m, 'p.loop_total').astype('i8'); pick = X.mesh_array(m, 'p.select').astype(bool) if edit and PREF_CONTEXT == 'SEL_FACES' else np.ones(len(n), bool)
        if pick.any(): todo.append((m, n, pick))
    if not todo: return NO
    def flat(m, n):
        co = X.mesh_array(m, 'v.co').reshape(-1, 3)[X.mesh_array(m, 'l.vertex_index')].astype('f8'); start = np.cumsum(n) - n; face = np.repeat(np.arange(len(n)), n); a = co[start]; e = co[start + 1] - a; nor = X.mesh_array(m, 'p.normal').reshape(-1, 3)
        e -= nor * (e * nor).sum(1, keepdims=True); e /= np.maximum(np.linalg.norm(e, axis=1, keepdims=True), 1e-30); d = co - a[face]; return np.stack([(d * e[face]).sum(1), (d * np.cross(nor, e)[face]).sum(1)], 1)
    for group in [todo] if PREF_PACK_IN_ONE else [[t] for t in todo]:
        uv = []; size = []
        for m, n, pick in group: use = np.repeat(pick, n); uv.append(flat(m, n)[use]); size.append(n[pick])
        uv = np.concatenate(uv); size = np.concatenate(size); end = np.cumsum(size); one = X.MeshData(np.pad(uv, ((0, 0), (0, 1))), [list(range(b - a, b)) for a, b in zip(size.tolist(), end.tolist())], [])
        X.mesh_add_attribute(one, 'UVMap', 'FLOAT2', 'CORNER'); X.mesh_assign(one, 'a.UVMap', uv.ravel()); X.uv_op(one, 'pack', None, {'margin': PREF_MARGIN_DIV / 100, 'margin_method': 'FRACTION'}); uv = X.mesh_array(one, 'a.UVMap').reshape(-1, 2); at = 0
        for m, n, pick in group: use = np.repeat(pick, n); k = 'a.' + m.uv_layers.active.name; a = X.mesh_array(m, k).reshape(-1, 2).copy(); a[use] = uv[at:at + use.sum()]; at += use.sum(); X.mesh_assign(m, k, a.ravel())
@op('uv.select_all')
def _(action='TOGGLE'): return DONE  # UV selection follows the faces
