"""Bent sheet metal, behind `mesh.sheet`. The flat pattern is meshed first, with rows of vertices only where it bends, and the finished mesh is then
bent exactly, so thickness and hole sizes stay as drawn."""
from __future__ import annotations
import json, math, warnings
from bisect import bisect
from _xen3d_lazy import np
import _xen3d as X
from . import Error, mesh as m


def sheet(outline, thickness, holes, edge, bends, segments):
    t, edge = float(thickness), float(edge)
    if not t > 0: raise Error(f'sheet: the thickness must be more than 0, not {t:g}')
    if not 0 <= edge <= t / 2 * (1 + 1e-6): raise Error(f'sheet: an edge radius of {edge:g} does not fit a thickness of {t:g}; it can be {t / 2:g} at most')
    coarse = m._DETAIL[1]; loops = [_loop(outline, 'the outline', 1)] + [_loop(h, f'hole {i + 1}', -1) for i, h in enumerate(holes)]; names = ['the outline'] + [f'hole {i + 1}' for i in range(len(holes))]
    if hit := _hit(loops):
        a, b, p = hit; raise Error(f'sheet: {names[a]} crosses itself at {_at(p)}' if a == b else f'sheet: {names[b]} crosses {names[a]} at {_at(p)}')
    for i, h in enumerate(loops[1:], 1):
        if not _inside(h[:1], loops[:1])[0]: raise Error(f'sheet: {names[i]} at {_at(h.mean(0))} lies outside the outline')
        for j, g in enumerate(loops[1:], 1):
            if i != j and _inside(h[:1], [g])[0]: raise Error(f'sheet: {names[i]} lies inside {names[j]} at {_at(h.mean(0))}')
    size = float(np.ptp(loops[0], 0).max()); B = [c for i, b in enumerate(bends) if (c := _Bend(i, b, t, segments))]
    total = sum(map(len, loops)); steps = 0 if edge < t * 1e-4 else 1 if coarse > 2 else 3 if edge > t * .35 and total <= 120 else 2
    # Long sides get points, so that the narrow faces of the rim beside them are no needles.
    thin = 2 * edge * math.sin(math.pi / 4 / steps) if steps else t; loops = [_divide(p, max(56 * thin, size / 50), B) for p in loops]
    rim = [(edge * (1 - math.cos(a)), t - edge + edge * math.sin(a), a) for a in np.linspace(0, math.pi / 2, steps + 1)] if steps else [(0.0, t, 0.0)]
    # Rings from the outline to the edge of the flat face, each with a vertex where a row crosses it.
    rings = [[] for _ in rim]; P, Z, at = [], [], 0
    for k, p in enumerate(loops):
        keep = np.arange(len(p))
        for j, (d, z, _) in enumerate(rim):
            q, keep = _inset(p, keep, d, edge, names[k]); r = _Ring(q, keep, len(p), B, at); rings[j].append(r); P.append(r.p); Z.append(np.full(len(r.p), z)); at += len(r.p)
    if steps and (hit := _hit([r.p for r in rings[-1]])): a, b, p = hit; raise Error(f"sheet: the rounded rims of {names[a]}{'' if a == b else ' and ' + names[b]} meet at {_at(p)}; the sheet is too narrow there for an edge of {edge:g}")
    _apart(B, rings[0], np.concatenate(P), loops)
    flat, extra = _face(B, rings[-1], np.concatenate(P), size); P.append(extra); Z.append(np.full(len(extra), t)); P, Z = np.concatenate(P), np.concatenate(Z); N = len(P)
    F, C, kind = [tuple(f) for f in flat], [[(0.0, 0.0, 1.0)] * 3 for _ in flat], [16384] * len(flat)
    for k, p in enumerate(loops):
        see = _normals(p)
        for j in range(len(rim) - 1):
            a, b = rings[j][k], rings[j + 1][k]; ca, sa, cb, sb = (f(rim[i][2]) for i in (j, j + 1) for f in (math.cos, math.sin))
            for f, e in _zip(a, b): F.append(tuple(i + (a.at if s == 0 else b.at) for s, i in f)); C.append([(*((ca, cb)[s] * see((a, b)[s], i, e)), (sa, sb)[s]) for s, i in f]); kind.append(-16384)
    half = len(F); go, turn, bent = _bend(B, P, F, size); kind = [0 if k == 16384 and any(bent[i] for i in f) else k for f, k in zip(F, kind)]
    # The lower half is the mirror image; between them the wall, unless the rims meet.
    wall = t - 2 * edge > t * 1e-3 if steps else True; n0 = [r for r in rings[0]]; low = np.arange(N) + N
    if not wall:
        for r in n0: low[r.at:r.at + len(r.p)] -= N
    own = [[i for i in f[::-1]] for f in F]; U = P * [-1, 1] + [2 * P[:, 0].max() + size * .02, 0]; uv = [P[list(f)] for f in F] + [U[f] for f in own]; F += [tuple(int(low[i]) for i in f[::-1]) for f in F]; C += [[(x, y, -z) for x, y, z in c[::-1]] for c in C]; kind += kind
    if wall:
        for k, (r, p) in enumerate(zip(n0, loops)):
            see = _normals(p); n = len(r.p); s = np.r_[0, np.cumsum(np.linalg.norm(np.roll(r.p, -1, 0) - r.p, axis=1))] + P[:, 0].min(); y = P[:, 1].min() - (k + 1) * (wide := t - 2 * edge if steps else t) - (k + 1) * size * .02
            for i in range(n): j = (i + 1) % n; e = r.edge(i); u, v = (*see(r, i, e), 0.0), (*see(r, j, e), 0.0); F.append((r.at + i + N, r.at + j + N, r.at + j, r.at + i)); C.append([u, v, v, u]); kind.append(0); uv.append(np.array([(s[i], y), (s[i + 1], y), (s[i + 1], y + wide), (s[i], y + wide)]))
    V = np.concatenate([go(Z), go(t - Z)]); used = np.unique(np.fromiter((i for f in F for i in f), int)); to = np.zeros(2 * N, int); to[used] = np.arange(len(used))
    out = m.from_arrays(V[used], [[int(to[i]) for i in f] for f in F]); X.mesh_shade(out, True)
    flat = np.array([i % N for f in F for i in f]); c = np.array([v for f in C for v in f]); c = np.einsum('nij,nj->ni', turn[flat], c)
    X.mesh_add_attribute(out, m._STRENGTH, 'INT', 'FACE', True); X.mesh_assign(out, 'a.' + m._STRENGTH, np.array(kind)); X.set_custom_normals(out, (c / np.linalg.norm(c, axis=1)[:, None]).tolist(), False)
    u = np.concatenate(uv); X.mesh_assign(out, 'a.' + X.mesh_add_attribute(out, 'UVMap', 'FLOAT2', 'CORNER', True), (u - u.min(0)).astype('f4').ravel())
    if B and (r := json.loads(X.lint(out)))['self_intersections']: x = V[list(F[int(np.ravel(r['self_intersections_at'][0])[0])])].mean(0); warnings.warn(f'sheet: bent like this, parts of the sheet go through each other, near ({x[0]:.4g}, {x[1]:.4g}, {x[2]:.4g}); make a flange shorter, an angle smaller, or cut a corner out of the pattern', stacklevel=3)
    return out


# ---- the pattern ----
def _at(p): return f'({p[0]:.4g}, {p[1]:.4g})'
def _loop(p, what, way):
    try:
        if way < 0 and len(p) == 3 and all(np.ndim(c) == 0 for c in p):
            if not float(p[2]) > 0: raise Error('its radius must be above 0')
            p = m.circle(float(p[2])) + (float(p[0]), float(p[1]))
        elif any(len(c) > 2 for c in p): p = m.outline(p)
        p = np.asarray(p, 'f8')
    except (TypeError, ValueError) as e: raise Error(f"sheet: {what} must be a list of points (x, y), (x, y, radius) or (x, y, '~'){', or (x, y, radius) for a round hole' if way < 0 else ''}") from None
    except Error as e: raise Error(f'sheet: {what}: {e}') from None
    if p.ndim != 2 or p.shape[1] < 2 or len(p) < 3 or not np.isfinite(p).all(): raise Error(f'sheet: {what} must be 3 or more 2D points, all finite')
    p = p[:, :2]; p = p[np.linalg.norm(p - np.roll(p, 1, 0), axis=1) > np.ptp(p, 0).max() * 1e-6]; q = np.roll(p, -1, 0); area = (p[:, 0] * q[:, 1] - q[:, 0] * p[:, 1]).sum() / 2
    if len(p) < 3 or abs(area) < np.ptp(p, 0).max() ** 2 * 1e-9: raise Error(f'sheet: {what} has no area')
    return p if area * way > 0 else p[::-1]  # the material is on the left of all lines
def _hit(loops):
    "Where two sides cross or touch: the two lines and the point."
    p = np.concatenate(loops); q = np.concatenate([np.roll(l, -1, 0) for l in loops]); own = np.repeat(np.arange(len(loops)), [len(l) for l in loops]); first = np.r_[0, np.cumsum([len(l) for l in loops])]; n = len(p)
    lo, hi = np.minimum(p, q), np.maximum(p, q); after = np.arange(n) + 1; after[first[1:] - 1] = first[:-1]
    for s in range(0, n, 512):
        i, j = np.nonzero((lo[s:s + 512, None] <= hi[None]).all(2) & (hi[s:s + 512, None] >= lo[None]).all(2)); i += s; k = (i < j) & (after[i] != j) & (after[j] != i); i, j = i[k], j[k]
        c = lambda a, b, d: (b[:, 0] - a[:, 0]) * (d[:, 1] - a[:, 1]) - (b[:, 1] - a[:, 1]) * (d[:, 0] - a[:, 0]); a, b = c(p[i], q[i], p[j]), c(p[i], q[i], q[j]); k = np.flatnonzero((a * b <= 0) & (c(p[j], q[j], p[i]) * c(p[j], q[j], q[i]) <= 0))
        if len(k): k = k[0]; i, j = i[k], j[k]; w = a[k] / (a[k] - b[k]) if a[k] != b[k] else 0; return int(own[i]), int(own[j]), p[j] + (q[j] - p[j]) * w
def _inside(x, loops):
    a = np.concatenate(loops); b = np.concatenate([np.roll(l, -1, 0) for l in loops]); x = np.asarray(x)[:, None]; k = (a[:, 1] > x[..., 1]) != (b[:, 1] > x[..., 1])
    with np.errstate(all='ignore'): return (k & (x[..., 0] < a[:, 0] + (x[..., 1] - a[:, 1]) * (b[:, 0] - a[:, 0]) / (b[:, 1] - a[:, 1]))).sum(1) % 2 == 1
def _divide(p, gap, B):
    out = []
    for a, b in zip(p, np.roll(p, -1, 0)):
        l = np.linalg.norm(b - a); t = [0.0, 1.0]
        for c in B if l > gap / 9 else ():  # none inside a bend that the side crosses: its rows do that
            (s0, s1), v = c.see(np.array([a, b]))
            if abs(s1 - s0) > .3 * l:
                x, y = sorted(((c.w / 2 - s0) / (s1 - s0), (-c.w / 2 - s0) / (s1 - s0)))
                if 0 < y and x < 1 and abs(v[0] + (v[1] - v[0]) * (x + y) / 2) <= c.reach: t += [x, y]
        t = sorted(min(max(x, 0.0), 1.0) for x in t); q = [0.0]
        for x, y in zip(t[::2], t[1::2]): n = max(math.ceil((y - x) * l / gap), 1); q += [x + (y - x) * k / n for k in range(1, n)]
        out.append(a + (b - a) * np.array(q)[:, None])
    return np.concatenate(out)
def _inset(p, keep, d, most, what):
    "The line moved inwards by d. `keep`: the sides still there; those that a tight corner uses up go, and their neighbours meet. Returns the corners before each side kept."
    if d == 0: return p, keep
    e = np.roll(p, -1, 0) - p; e /= np.linalg.norm(e, axis=1)[:, None]; n = np.c_[-e[:, 1], e[:, 0]]; c = (n * p).sum(1)
    def corners(k, d):
        a, b = np.roll(k, 1), k; ca, cb = c[a] + d, c[b] + d; x = n[a, 0] * n[b, 1] - n[a, 1] * n[b, 0]; near = (abs(x) < 1e-7) & ((n[a] * n[b]).sum(1) > 0)
        with np.errstate(all='ignore'): q = np.c_[ca * n[b, 1] - cb * n[a, 1], cb * n[a, 0] - ca * n[b, 0]] / x[:, None]
        q[near] = (p[b] + n[b] * d)[near]; return q
    while True:
        if len(keep) > 2: q = corners(keep, d); l0 = ((np.roll(z := corners(keep, 0), -1, 0) - z) * e[keep]).sum(1); l1 = ((np.roll(q, -1, 0) - q) * e[keep]).sum(1)
        if len(keep) < 3 or not np.isfinite(q).all(): raise Error(f'sheet: an edge of {most:g} leaves nothing of {what} at {_at(p[keep[0]])}; the sheet is too narrow there')
        with np.errstate(all='ignore'): when = np.where(l1 < l0, d * l0 / (l0 - l1), np.inf)
        i = int(np.argmin(when))
        if when[i] > d * 1.08: return q, keep
        keep = np.delete(keep, i)


# ---- rows of the bends ----
class _Bend:
    def __new__(cls, i, b, t, segments):
        try: p, d, a, r, *reach = b; p, d = np.array(p, 'f8')[:2], np.array(d, 'f8')[:2]; a, r = float(a), float(r); reach = float(reach[0]) / 2 if reach else math.inf; l = math.hypot(*d); assert l > 0 and np.isfinite([*p, a, r]).all()
        except Exception: raise Error(f'sheet: bend {i + 1} must be (point, direction, angle in degrees, inner radius), not {b!r}') from None
        me = f'sheet: bend {i + 1} at {_at(p)}'
        if abs(a) < 1e-6: return None
        if abs(a) >= 360: raise Error(f'{me}: {a:g} degrees is more than a full turn')
        if r < t * .05: raise Error(f'{me}: an inner radius of {r:g} folds the inside of a sheet {t:g} thick; take {t * .05:g} or more ({t:g} is usual)')
        o = super().__new__(cls); o.name, o.p, o.d, o.a, o.r, o.reach = me, p, d / l, math.radians(a), r, reach; o.n = np.array([-o.d[1], o.d[0]]); o.t = t; o.R = r + t / 2; o.w = o.R * abs(o.a)
        # Steps so small that the thickness is within 1 % also along a face's normal.
        step = 9.01 if r >= t else 2 * math.degrees(math.sqrt(.0095 / ((r + t) ** 2 / (2 * r * t) - .5))); coarse = m._DETAIL[1]; k = max(int(segments), 1) if segments else max(math.ceil(abs(a) / step / math.sqrt(coarse)), m._steps(r + t, math.radians(a), .0031), 2 if abs(a) > 25 else 1); o.rows = np.linspace(-.5, .5, k + 1) * o.w; o.tol = o.w / k * .04; o.thin = 2 * r * math.sin(abs(o.a) / k / 2); return o
    def see(self, q): q = q - self.p; return q @ self.n, q @ self.d
    def map(self, q, z):
        "Positions and rotations with the side before the bend in place."
        s, v = self.see(q); g = math.copysign(1, self.a); u = np.clip(s, -self.w / 2, self.w / 2) + self.w / 2; f = u / self.R; h = (z - self.t / 2) * g; far = s + self.w / 2 - u; one = abs(self.a) / (len(self.rows) - 1)
        i = np.minimum(np.floor(f / one), len(self.rows) - 2); w = f / one - i; c, k = (e(i * one) * (1 - w) + e((i + 1) * one) * w for e in (np.cos, np.sin))  # straight from row to row: the faces between stay flat
        x = (self.R - h) * k + far * c - self.w / 2; y = (self.R - (self.R - h) * c + far * k) * g + self.t / 2; return np.c_[self.p + x[:, None] * self.n + v[:, None] * self.d, y], self.turn(f * g)
    def turn(self, f):
        n, z = np.array([*self.n, 0]), np.array([0, 0, 1.0]); c, k = np.cos(f)[:, None, None], np.sin(f)[:, None, None]; return np.eye(3) + (c - 1) * (np.outer(n, n) + np.outer(z, z)) + k * (np.outer(z, n) - np.outer(n, z))
    def rigid(self):
        "What the bend does to the side beyond it, as a 4 x 4 matrix."
        o = np.array([self.p + self.n * self.w / 2]); q, r = self.map(o, np.array([0.0])); M = np.eye(4); M[:3, :3] = r[0]; M[:3, 3] = q[0] - r[0] @ [*o[0], 0]; return M
class _Ring:
    "One closed line of vertices. `lo` and `hi`: the first and last pattern point each stands for, a fraction where a row crosses; `rows`: (bend, row) -> [(place on the row, first vertex, last vertex, crosses)]."
    def __init__(self, q, keep, n, B, at):
        self.at, self.n = at, n; hi = keep.astype(float); lo = np.roll(keep, 1) + 1.0; lo[lo > hi] -= n; self.rows = {}; new, found = [], []; k = len(q)
        for i, b in enumerate(B):
            s0, v = b.see(q); d = s0[:, None] - b.rows; j = abs(d).argmin(1); d = d[np.arange(k), j]; d[(abs(d) > b.tol) | (abs(v) > b.reach)] = 0; q = q - d[:, None] * b.n; s0 = s0 - d; after = np.roll(q, -1, 0)  # a corner next to a row moves onto it
            for j, u in enumerate(b.rows):
                s = s0 - u; g = np.where(abs(s) <= b.tol * 1e-3, 0, np.sign(s)); real = np.flatnonzero(g)
                if len(real) < 2 or (g[real] == g[real[0]]).all() and len(real) == k: continue
                for x, y in zip(real, np.roll(real, -1)):
                    if (y - x) % k == 1:
                        if g[x] == g[y]: continue
                        f = s[x] / (s[x] - s[y]); w = v[x] + (v[y] - v[x]) * f
                        if abs(w) <= b.reach: found.append(((i, j), w, w, k + len(new), k + len(new), True)); new.append((q[x] + (after[x] - q[x]) * f, hi[x] + f))
                    else:
                        c, d = (x + 1) % k, (y - 1) % k
                        if abs(v[c]) <= b.reach: found.append(((i, j), v[c], v[d], c, d, g[x] != g[y]))
        self.p = np.concatenate([q, np.array([x for x, _ in new]).reshape(-1, 2)]); more = np.array([x for _, x in new]); lo, hi = np.r_[lo, more], np.r_[hi, more]; o = np.argsort(hi, kind='stable'); self.p, self.lo, self.hi = self.p[o], lo[o], hi[o]; to = np.empty(len(o), int); to[o] = np.arange(len(o))
        for g, a, b, c, d, x in found: self.rows.setdefault(g, []).append((a, b, int(to[c]), int(to[d]), bool(x)))
    def edge(self, i): return int(math.floor(self.hi[i] + 1e-9)) % self.n
def _chords(b, i, rings):
    "The stretches of each row that lie in the sheet: (row, vertex, vertex, from, to)."
    out = []
    for j in range(len(b.rows)):
        ev = sorted((min(x, y), max(x, y), *((c, d) if x <= y else (d, c)), odd) for r in rings for x, y, c, d, odd in ((x, y, c + r.at, d + r.at, o) for x, y, c, d, o in r.rows.get((i, j), ()))); k = 0
        for e, f in zip(ev, ev[1:] + [None]):
            k ^= e[4]
            if k and f is None: raise Error(f'{b.name}: its length ends inside the sheet; make it end outside')
            if k and e[3] != f[2]: out.append((j, e[3], f[2], e[1], f[0]))
    return out
def _apart(B, rings, P, loops):
    "Bends must lie in the sheet and may not touch each other there."
    chords = []
    for i, b in enumerate(B):
        if b.reach < math.inf and _inside([b.p + b.n * u + b.d * v for u in b.rows for v in (-b.reach, b.reach)], loops).any(): raise Error(f'{b.name}: its length ends inside the sheet; make it end outside')
        chords.append(_chords(b, i, rings))
        if not chords[i]: raise Error(f'{b.name}: the line does not cross the sheet')
        for k in range(i):
            c = B[k]; ends = lambda b, l: (np.array([b.p + b.n * b.rows[j] + b.d * x for j, _, _, x, _ in l]), np.array([b.p + b.n * b.rows[j] + b.d * y for j, _, _, _, y in l])); (p, q), (r, s) = ends(b, chords[i]), ends(c, chords[k]); say = lambda x: Error(f'{b.name}: it crosses bend{c.name[11:]} within the sheet, near {_at(x)}; bends need {b.w:.4g} and {c.w:.4g} of the pattern, and a gap between them')
            f = lambda a, b, d: (b[..., 0] - a[..., 0]) * (d[..., 1] - a[..., 1]) - (b[..., 1] - a[..., 1]) * (d[..., 0] - a[..., 0]); a0, a1, b0, b1 = p[:, None], q[:, None], r[None], s[None]; hit = np.argwhere((f(a0, a1, b0) * f(a0, a1, b1) < 0) & (f(b0, b1, a0) * f(b0, b1, a1) < 0))
            if len(hit): raise say((r[hit[0, 1]] + s[hit[0, 1]]) / 2)
            for x, y, o in ((p, q, c), (r, s, b)):
                mid = (x + y) / 2; u, v = o.see(mid); bad = np.flatnonzero((abs(u) < o.w / 2 + .05 * o.t) & (abs(v) < o.reach))
                if len(bad): raise say(mid[bad[0]])
    if len(B) > 1:
        n = np.array([(abs(s) < b.w / 2 - b.tol) & (abs(v) <= b.reach) for b in B for s, v in [b.see(P)]]); bad = np.flatnonzero(n.sum(0) > 1)
        if len(bad): i, k = np.flatnonzero(n[:, bad[0]])[:2]; raise Error(f'{B[k].name}: it crosses bend{B[i].name[11:]} within the sheet, near {_at(P[bad[0]])}')


# ---- faces ----
def _face(B, rings, P, size):
    "Triangles of the flat face, cut along all rows: indices, and the points that were added."
    after, out, new, at = {}, {}, [], len(P); xy = lambda i: P[i] if i < at else new[i - at]
    for r in rings:
        n = len(r.p)
        for i in range(n): after[r.at + i] = r.at + (i + 1) % n
    out = {a: [b] for a, b in after.items()}
    ends = np.concatenate([r.p for r in rings])
    for i, b in enumerate(B):
        gap = max(108 * b.thin, size / 25); near = b.see(ends); lines = []
        for j, a, c, x, y in _chords(b, i, rings):
            if after[a] == c or after[c] == a: continue
            n = max(math.ceil((y - x) / gap), 1); u = x + (y - x) * (np.arange(1, n) if j % 2 == 0 or y - x < gap / 2 else np.arange(n) + .5) / n  # every second row staggered: wider triangles
            h = abs(near[0] - b.rows[j]); k = np.flatnonzero((h > b.tol * .5) & (h < (y - x) / n / 40) & (near[1] > x - 20 * h) & (near[1] < y + 20 * h)); h = h * b.r / b.R; stops = [x, *u, y]
            for h, v in sorted(zip(h[k], near[1][k])):  # short pieces beside a corner that nearly touches the row: else a needle
                v = min(max(v, x), y); i1 = min(bisect(stops, v), len(stops) - 1); p, q = stops[i1 - 1], stops[i1]; stops[i1:i1] = ([v - 42 * h] if v - p > 50 * h else []) + ([v + 42 * h] if q - v > 50 * h else [])
            lines.append((j, a, c, stops))
        for j, _, _, l in lines:  # a short piece needs a point across from it on the rows beside
            for v in [(p + q) / 2 for p, q in zip(l, l[1:]) if q - p < 30 * b.thin]:
                for k, _, _, o in lines:
                    if abs(j - k) == 1 and o[0] < v < o[-1] and (i1 := bisect(o, v)) and min(v - o[i1 - 1], o[i1] - v) > 6 * b.thin and max(v - o[i1 - 1], o[i1] - v) > 40 * b.thin: o.insert(i1, v)
        for j, a, c, stops in lines:
            u = stops[1:-1]; line = [a, *range(at + len(new), at + len(new) + len(u)), c]; new += [b.p + b.n * b.rows[j] + b.d * v for v in u]
            for p, q in zip(line, line[1:]): out.setdefault(p, []).append(q); out.setdefault(q, []).append(p)
    ang = {(a, b): math.atan2(*(xy(b) - xy(a))[::-1]) for a, l in out.items() for b in l}; todo = dict.fromkeys(ang); faces, inner = [], []
    while todo:
        a, b = start = next(iter(todo)); f = []
        while True:
            todo.pop((a, b), None); f.append(a); l = out[b]
            if len(l) > 1: x, y = xy(a) - xy(b); back = math.atan2(y, x); c = min(l, key=lambda c: (back - ang[b, c]) % math.tau if c != a else math.tau)
            else: c = l[0]
            a, b = b, c
            if (a, b) == start: break
            if len(f) > len(ang): raise Error(f'sheet: the face could not be filled near {_at(xy(a))}')
        p = np.array([xy(i) for i in f]); q = np.roll(p, -1, 0); area = (p[:, 0] * q[:, 1] - q[:, 0] * p[:, 1]).sum() / 2; (faces if area > 0 else inner).append((abs(area), f, p))
    faces.sort(key=lambda f: f[0]); own = [[] for _ in faces]
    for _, f, p in inner:
        k = next((i for i, (_, _, q) in enumerate(faces) if _inside(p[:1], [q])[0]), None)
        if k is None: raise Error(f'sheet: the face could not be filled near {_at(p[0])}')
        own[k].append((f, p))
    tris = []
    for (_, f, p), more in zip(faces, own):
        strip = any(((abs(s) < b.w / 2 + b.tol * 1.01) & (abs(v) <= b.reach)).all() for b in B for s, v in [b.see(p)]); ids = [*f, *(i for g, _ in more for i in g)]; q = np.concatenate([p, *(g for _, g in more)])
        T, add = _fill(q, np.cumsum([len(f), *(len(g) for g, _ in more)])[:-1].tolist(), not strip); ids += range(at + len(new), at + len(new) + len(add)); new += add; tris += [(ids[a], ids[b], ids[c]) for a, b, c in T]
    return tris, np.array(new).reshape(-1, 2)
def _fill(p, ends, add):
    "Delaunay triangles in a line with holes; with `add`, points where a fan of short sides would make needles."
    n = len(p); s = np.ptp(p, 0).max(); Q = [(float(x), float(y)) for x, y in (p - p.min(0)) / s]
    if n == 3: return [(0, 1, 2)], []
    live = {}
    try: T = X.fill_polygon(Q, ends)
    except Error: T = X.fill_polygon((np.array(Q) @ [[.7648, .6442], [-.6442, .7648]]).tolist(), ends)  # as in mesh.extrude: turned, the fill does not get stuck
    way = sum(_area(Q[a], Q[b], Q[c]) for a, b, c in T) > 0
    for a, b, c in T:
        if not way: a, b = b, a
        live[a, b] = c; live[b, c] = a; live[c, a] = b
    left = [100 * n + 1000]
    def settle(stack):
        while stack and left[0]:  # an end also where rounding would turn the same edges for ever
            left[0] -= 1; a, b = stack.pop(); c, d = live.get((a, b)), live.get((b, a))
            if c is None or d is None: continue
            A, B_, C, D = Q[a], Q[b], Q[c], Q[d]; u, v = _area(A, D, C), _area(D, B_, C)
            if u <= 1e-15 or v <= 1e-15: continue
            # The angles across the edge add up to more than half a turn: the other diagonal is better.
            x = (A[0] - C[0]) * (B_[0] - C[0]) + (A[1] - C[1]) * (B_[1] - C[1]); y = _area(A, B_, C); z = (A[0] - D[0]) * (B_[0] - D[0]) + (A[1] - D[1]) * (B_[1] - D[1]); w = _area(B_, A, D)
            if x * w + y * z >= -1e-12 * (abs(x * w) + abs(y * z)): continue
            del live[a, b], live[b, a]; live[a, d] = c; live[d, c] = a; live[c, a] = d; live[d, b] = c; live[b, c] = d; live[c, d] = b; stack += [(a, d), (d, b), (b, c), (c, a)]
    settle([k for k in live if k[0] < k[1]]); tris = lambda: {min((a, b, c), (b, c, a), (c, a, b)) for (a, b), c in live.items()}
    if add:
        todo = list(tris()); spare = 4 * n
        while todo and spare:
            a, b, c = todo.pop()
            if live.get((a, b)) != c: continue
            l = [(math.dist(Q[x], Q[y]), x, y, z) for x, y, z in ((a, b, c), (b, c, a), (c, a, b))]; h, a, b, c = min(l); sine = _area(Q[a], Q[b], Q[c]) / max(math.dist(Q[a], Q[c]) * math.dist(Q[b], Q[c]), 1e-30)
            if sine > .021: continue
            (ax, ay), (bx, by) = Q[a], Q[b]; old = a, b, c
            for off in (6, 3):
                a, b, c = old; q = ((ax + bx) / 2 - (by - ay) * off, (ay + by) / 2 + (bx - ax) * off)
                for _ in range(200):  # walk to the triangle that holds the new point
                    k = next(((x, y) for x, y in ((a, b), (b, c), (c, a)) if _area(Q[x], Q[y], q) < 0), None)
                    if k is None or k[::-1] not in live: break
                    a, b, c = *k[::-1], live[k[::-1]]
                if k is None and all((y, x) in live or _area(Q[x], Q[y], q) >= h * math.dist(Q[x], Q[y]) for x, y in ((a, b), (b, c), (c, a))): break
            else: continue
            i = len(Q); Q.append(q); spare -= 1
            for x, y in ((a, b), (b, c), (c, a)): live[x, y] = i; live[y, i] = x; live[i, x] = y
            settle([(a, b), (b, c), (c, a)]); todo += _round(live, i, a)
    return list(tris()), [np.array(q) * s + p.min(0) for q in Q[n:]]
def _round(live, i, a):
    out, b = [], a
    while True:
        c = live[i, b]; out.append(min((i, b, c), (b, c, i), (c, i, b))); b = c
        if b == a or (i, b) not in live: return out
def _area(a, b, c): return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
def _zip(a, b):
    "Faces between two rings: lists of (ring, vertex), with the side of the pattern each lies on. Where a row crosses both, the crossings are joined."
    n, na, nb = a.n, len(a.p), len(b.p); pair = {}
    for g, l in a.rows.items():
        x = [i for *_, i, _, odd in l if odd]; y = [i for *_, i, _, odd in b.rows.get(g, ()) if odd]
        if x and y: d = np.linalg.norm(a.p[x][:, None] - b.p[y][None], axis=2); i, j = d.argmin(1), d.argmin(0); pair.update({x[k]: y[i[k]] for k in range(len(x)) if j[i[k]] == k})
    k = sorted(pair.items()); last = [(y - k[0][1]) % nb for _, y in k]; ok = []  # in order all the way round
    for (x, y), v in zip(k, last):
        if not ok or v > ok[-1][2] or (v == ok[-1][2] and x != ok[-1][0]): ok.append((x, y, v))
    if not ok: x = int(np.argmax((a.hi % 1 == 0) & (a.hi >= 0))); y = int(np.flatnonzero((b.lo <= a.hi[x]) & (b.hi >= a.hi[x]) | (b.lo <= a.hi[x] - n))[0]); ok = [(x, y, 0)]
    out = []
    for (x, y, v), (x1, _, v1) in zip(ok, ok[1:] + [(ok[0][0] + na, 0, ok[0][2] + nb)]):
        ia, ib = [i % na for i in range(x, x1 + 1)], [i % nb for i in range(y, y + v1 - v + 1)]; ua = [a.hi[ia[0]]]; ub = [ua[0] + (b.hi[ib[0]] - ua[0] + n / 2) % n - n / 2]
        for l, r, u in ((ia, a, ua), (ib, b, ub)):
            for i, j in zip(l, l[1:]): u.append(u[-1] + (r.lo[j] - r.hi[i]) % n); u[-1] += r.hi[j] - r.lo[j]
        i = j = 0; la, lb = [q - (a.hi[k] - a.lo[k]) for q, k in zip(ua, ia)], [q - (b.hi[k] - b.lo[k]) for q, k in zip(ub, ib)]
        while i < len(ia) - 1 or j < len(ib) - 1:
            p = la[i + 1] if i < len(ia) - 1 else math.inf; q = lb[j + 1] if j < len(ib) - 1 else math.inf
            if abs(p - q) < 1e-6 or p < math.inf and q < math.inf and i == len(ia) - 2 and j == len(ib) - 2: out.append((((0, ia[i]), (0, ia[i + 1]), (1, ib[j + 1]), (1, ib[j])), a.edge(ia[i]))); i += 1; j += 1
            elif p < q: out.append((((0, ia[i]), (0, ia[i + 1]), (1, ib[j])), a.edge(ia[i]))); i += 1
            else: out.append((((0, ia[i]), (1, ib[j + 1]), (1, ib[j])), b.edge(ib[j]))); j += 1
    return out
def _normals(p):
    "Outward directions in the pattern: smooth round curves, straight on straight sides, hard at corners."
    e = np.roll(p, -1, 0) - p; l = np.linalg.norm(e, axis=1); o = np.c_[e[:, 1], -e[:, 0]] / l[:, None]; b, k = np.roll(o, 1, 0), np.roll(l, 1); mid = b + o; mid /= np.maximum(np.linalg.norm(mid, axis=1), 1e-9)[:, None]; mid = np.where((k > 2.5 * l)[:, None], b, np.where((l > 2.5 * k)[:, None], o, mid)); hard = (b * o).sum(1) < math.cos(math.radians(35)); n = len(p)
    def end(k, e): return o[e] if hard[k] else mid[k]
    def see(r, i, e):
        u = r.hi[i]; k = int(u) % n; f = u % 1
        if f: v = end(k, k) * (1 - f) + end((k + 1) % n, k) * f; return v / math.hypot(*v)
        return end(k, e) if u == r.lo[i] else o[e]
    return see


# ---- the bend itself ----
def _bend(B, P, F, size):
    "Which part of the pattern goes where: a function of the heights, the rotation of each vertex, and which vertices lie in a bend."
    n = len(P); lab = np.full(n, -1); side = np.zeros((len(B), n), int)
    for i, b in enumerate(B): s, v = b.see(P); w = abs(v) <= b.reach; side[i] = np.sign(s) * w; lab[(abs(s) < b.w / 2 - b.tol * .01) & w] = i
    if not B: return lambda z: np.c_[P, z], np.broadcast_to(np.eye(3), (n, 3, 3)), lab >= 0
    E = np.array(sorted({(a, b) if a < b else (b, a) for f in F for a, b in zip(f, f[1:] + f[:1])})); a, b = E.T; same = (lab[a] == lab[b]) & ((lab[a] >= 0) | ~((side[:, a] * side[:, b]) < 0).any(0)); up = list(range(n))
    def top(i):
        while up[i] != i: up[i] = up[up[i]]; i = up[i]
        return i
    for i, j in E[same].tolist():
        i, j = top(i), top(j)
        if i != j: up[max(i, j)] = min(i, j)
    part = np.array([top(i) for i in range(n)]); link = {}
    for i, j in E[(lab[a] >= 0) != (lab[b] >= 0)].tolist():
        if lab[i] < 0: i, j = j, i
        k = int(lab[i]); link.setdefault(int(part[i]), {})[int(part[j])] = k, int(side[k, j])
    T = np.array([f for f in F if len(f) == 3 and all(lab[i] < 0 for i in f) and part[f[0]] == part[f[1]] == part[f[2]]] or [F[0][:3]]); p = P[T]; q = np.roll(p, -1, 1); d = q - p
    far = np.linalg.norm(p + d * np.clip(-(p * d).sum(2) / (d * d).sum(2), 0, 1)[..., None], axis=2).min(1); far[((p[..., 0] * q[..., 1] - p[..., 1] * q[..., 0]) > 0).all(1)] = 0
    area = np.bincount(part[T[:, 0]], abs(d[:, 0, 0] * d[:, 1, 1] - d[:, 0, 1] * d[:, 1, 0]), n); near = {int(part[t[0]]) for t, f in zip(T, far) if f <= far.min() + size * 1e-3}; low = lambda k: tuple(np.round(P[part == k].mean(0) / size, 3)); most = max(area[k] for k in near); root = min((k for k in near if area[k] > most * .999), key=low)
    M = {root: np.eye(4)}; todo = [root]; near = {}
    for s, l in link.items():
        for f, (k, g) in l.items(): R = B[k].rigid() if g > 0 else np.eye(4); near.setdefault(s, []).append((f, R)); near.setdefault(f, []).append((s, np.linalg.inv(R)))
    while todo:
        k = todo.pop()
        for j, R in near.get(k, ()):
            Q = M[k] @ R
            if j not in M: M[j] = Q; todo.append(j)
            elif abs(Q - M[j])[:3, :3].max() > 1e-6 or abs(Q - M[j])[:3, 3].max() > size * 1e-6: x = P[part == j].mean(0); raise Error(f'sheet: the parts near {_at(x)} are joined by two ways that bend differently; cut the sheet somewhere between them')
    G = np.array([M[int(k)] for k in part]); turn = G[:, :3, :3].copy(); local = [(i, np.flatnonzero(lab == i)) for i in range(len(B))]
    for i, k in local: turn[k] = turn[k] @ B[i].map(P[k], np.zeros(len(k)))[1]
    def go(z):
        q = np.c_[P, z]
        for i, k in local: q[k] = B[i].map(P[k], z[k])[0]
        return np.einsum('nij,nj->ni', G[:, :3, :3], q) + G[:, :3, 3]
    return go, turn, lab >= 0
