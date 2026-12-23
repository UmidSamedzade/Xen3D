"""One look at a model: `xen review part.glb`. A picture of its views, joints and reflections, the numbers beside it, and with a reference the two compared."""
from __future__ import annotations
import json, math, os, sys
from typing import Any
from _xen3d_lazy import np
import _xen3d as X
from . import Error
from . import render as R
from .scene import Scene

# Letters 5 high, 3 wide, a row an octal digit.
_FONT = dict(zip("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.-:%/", ('25755 65656 34443 65556 74647 74644 34553 55755 72227 11152 55655 44447 57755 65555 25552 65644 25573 65655 34216 72222 55557 55522 55775 55255 55222 71247 '
                 '75557 26227 61247 61216 55711 74616 34652 71222 25252 25316 00002 00700 02020 51245 11244').split()))


def _label(a, text, scale=3):
    "Writes on a picture, upper left."
    w = (len(text) * 4 + 1) * scale; a[4:4 + 7 * scale, 4:4 + w] = (20, 20, 24, 255)
    for i, c in enumerate(text.upper()):
        for y, row in enumerate(_FONT.get(c, '00000')):
            for x in range(3):
                if int(row) >> (2 - x) & 1: a[4 + (y + 1) * scale:4 + (y + 2) * scale, 4 + (i * 4 + x + 1) * scale:4 + (i * 4 + x + 2) * scale] = (240, 240, 240, 255)
    return a
def read_picture(path: str) -> np.ndarray:
    "A picture file as height x width x 4 bytes, first row at the top."
    if not os.path.isfile(path): raise Error(f"'{path}': no such picture")
    s = Scene(); h = s.doc.image_from_file(os.path.basename(path), os.path.abspath(path)); i = s._w(h); w, t = i.size; X.image_load(s.doc, h); a = np.asarray(X.image_pixels(s.doc, h)).reshape(t, w, -1)[::-1]
    if a.shape[2] < 4: a = np.dstack([a[..., :1]] * 3 if a.shape[2] == 1 else [a[..., :3]]); a = np.dstack([a, np.ones(a.shape[:2])])
    return (np.clip(a, 0, 1) * 255 + .5).astype('u1')
def _shrink(a, w, h):
    "Averages down or repeats up to w x h."
    y, x = np.linspace(0, a.shape[0], h + 1).astype(int), np.linspace(0, a.shape[1], w + 1).astype(int)
    if a.shape[0] < h or a.shape[1] < w: return a[np.minimum((np.arange(h) + .5) * a.shape[0] / h, a.shape[0] - 1).astype(int)][:, np.minimum((np.arange(w) + .5) * a.shape[1] / w, a.shape[1] - 1).astype(int)]
    c = np.add.reduceat(np.add.reduceat(a.astype('f4'), y[:-1], 0), x[:-1], 1); return c / (np.diff(y)[:, None, None] * np.diff(x)[None, :, None])
def _fit(a, w, h):
    "A whole picture inside w x h, on its own border colour; and where it lies."
    k = min(w / a.shape[1], h / a.shape[0]); n, m = max(int(a.shape[1] * k), 1), max(int(a.shape[0] * k), 1); o = np.empty((h, w, 4), 'u1'); o[:] = np.median(np.concatenate([a[0], a[-1], a[:, 0], a[:, -1]]), 0); y, x = (h - m) // 2, (w - n) // 2; o[y:y + m, x:x + n] = _shrink(a, n, m); return o
def _clean(m):
    "Without specks: only pieces of a fiftieth of the largest or more."
    h, w = m.shape; i = np.arange(h * w).reshape(h, w); a, b = m[:, 1:] & m[:, :-1], m[1:] & m[:-1]; c = np.asarray(X.components(h * w, np.concatenate([np.c_[i[:, 1:][a], i[:, :-1][a]], np.c_[i[1:][b], i[:-1][b]]]).astype('u4').ravel())); n = np.bincount(c[m.ravel()], minlength=h * w)
    return m & (n[c] * 50 >= n.max()).reshape(h, w)
def _masks(a):
    """What stands out from the backdrop, which is taken as smooth and seen at the picture's border; [] when that is no use, as in a photo of a room.
    The others leave out what may be a shadow on it: one the same colour only darker, the rest whatever is reached from the border without crossing an edge,
    for a shadow fades where an object ends. Which of them is the object, its likeness to the model tells."""
    if (a[..., 3] < 128).mean() > .01: return [_clean(a[..., 3] > 127)]
    h, w = a.shape[:2]; p = a[..., :3].astype('f4'); y, x = np.mgrid[-1:1:h * 1j, -1:1:w * 1j]; B = np.stack([np.ones_like(x), x, y, x * x, y * y, x * y], -1); e = np.zeros((h, w), bool); t = max(min(h, w) // 16, 1); e[:t], e[-t:], e[:, :t], e[:, -t:] = True, True, True, True
    q = np.linalg.lstsq(B[e], p[e], rcond=None)[0]; d = np.abs(p - B @ q).max(-1); noise = np.percentile(d[e], 90); m = _clean(d > max(noise * 2.5, 14)); out = [m] if noise < 30 and .01 < m.mean() < .9 else []
    s = np.dstack([_soft(p[..., i]) for i in range(3)]); g = np.hypot(np.gradient(s, axis=0), np.gradient(s, axis=1)).max(-1) * min(max(h, w) / 256, 1); least = 3 * np.percentile(g[e], 75)
    def add(k):
        if .01 < k.mean() < .9 and all((k & o).sum() < .985 * (k | o).sum() for o in out): out.append(k)
    dark = None
    if out or least < 5:
        lin = lambda v: np.clip(v / 255, 1e-4, 1) ** 2.2; r = lin(p) / lin(np.clip(B @ q, 1, 255)); b = r.mean(-1); dull = (np.ptp(r, -1) < .07 + .1 * (1 - b)) & (b < 1.02); k = m & ~_open(dull & m); dark = _open(dull & (b < .85))
        if k.any(): add(_filled(_clean(k)))
    for v in (1.5, 2.2, 3.3, 5, 8, 13, 20, 30):
        if v < least: continue
        for wide in (1, 3):  # an edge may be lost in places: wide closes gaps
            k = _filled(_grow(g > v, wide)); k = _open(~_grow(~k, wide + 1))
            if k.any(): add(_clean(k))
            if dark is not None and v < 9 and (k & dark).any() and (q := _open(k & ~dark)).any(): add(_filled(_clean(q)))
    return out
def _soft(g): a = np.pad(g, 1, 'edge'); return (a[:-2, 1:-1] + a[2:, 1:-1] + a[1:-1, :-2] + a[1:-1, 2:] + 2 * a[1:-1, 1:-1]) / 6
def _grow(m, n):
    for _ in range(n): a = np.pad(m, 1); m = a[:-2, 1:-1] | a[2:, 1:-1] | a[1:-1, :-2] | a[1:-1, 2:] | m
    return m
def _open(m): "Without threads two pixels wide."; return _grow(~_grow(~m, 2), 2) & m
def _filled(m):
    "With its holes that do not reach the border closed."
    h, w = m.shape; n = np.pad(~m, 1, constant_values=True); i = np.arange(n.size).reshape(n.shape); a, b = n[:, 1:] & n[:, :-1], n[1:] & n[:-1]; c = np.asarray(X.components(n.size, np.concatenate([np.c_[i[:, 1:][a], i[:, :-1][a]], np.c_[i[1:][b], i[:-1][b]]]).astype('u4').ravel())).reshape(n.shape); return ~(n & (c == c[0, 0]))[1:-1, 1:-1]
def _box(m): y, x = np.flatnonzero(m.any(1)), np.flatnonzero(m.any(0)); return x[0], y[0], x[-1] + 1, y[-1] + 1
def _norm(m, n=32, k=4):
    "A silhouette cut to its box, n x n, softened so that thin rods a little beside each other still count, with the box's shape."
    x0, y0, x1, y1 = _box(m); a = np.pad(_shrink(m[y0:y1, x0:x1, None].astype('f4'), n, n)[..., 0], k); w = 2 * k + 1
    for _ in (0, 1): c = np.cumsum(np.pad(a, ((1, 0), (0, 0))), 0); a = ((c[w:] - c[:-w]) / w).T
    return a, (x1 - x0) / (y1 - y0)
def _reach(s):
    "The points of the scene that lie outermost, enough to frame it by."
    from . import mesh as _m; p = np.concatenate([_m.verts(s.mesh(o, world=True)) for o in s.objects.values() if o.type == 'MESH' and not o.hide_render]).astype('f8')
    if len(p) > 600: k = np.arange(500) + .5; a, z = k * 2.399963, 1 - k / 250; r = np.sqrt(1 - z * z); p = p[np.unique((p @ np.stack([np.cos(a) * r, np.sin(a) * r, z])).argmax(0))]
    return p
def _eye(p, a, fov):
    "The view (azimuth, elevation) through a lens of `fov` degrees, framed on the points as `render` and `preview` do it."
    a, e = np.radians(a); back = np.array([math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)]); right, up = np.array([math.cos(a), math.sin(a), 0.0]), np.array([-math.sin(a) * math.sin(e), math.cos(a) * math.sin(e), math.cos(e)]); t = math.tan(math.radians(fov) / 2) / 1.08
    x, y, z = p @ right, p @ up, p @ back; x1, x0, y1, y0 = (x + z * t).max(), (z * t - x).max(), (y + z * t).max(), (z * t - y).max(); mid = right * (x1 - x0) / 2 + up * (y1 - y0) / 2; k = max((x1 + x0) / 2 / t, (y1 + y0) / 2 / t, z.max() + (z.max() - z.min()) * .02)
    return {'eye': (mid + back * k).tolist(), 'target': (mid + back * (k - max(z.max() - z.min(), 1e-6))).tolist(), 'fov': fov}
def _shapes(s, views, size=128):
    "Silhouettes of the scene."
    return [a[..., 3] > 127 for a in R.preview(s, views, size=(size, size), style='albedo', supersample=1, background='transparent')]
def _like(want, wide, q):
    "Likeness, 0..1, of a silhouette to each wanted one, `want` a stack of `_norm`; the best, and which."
    if not q.any(): return 0.0, 0
    a, r = _norm(q); k = np.minimum(a, want).sum((1, 2)) / np.maximum(a, want).sum((1, 2)) * np.minimum(r / wide, wide / r); i = int(k.argmax()); return float(k[i]), -i
def _turned(a, b): "Degrees between two directions of view."; (p, q), (r, s) = np.radians(a), np.radians(b); return math.degrees(math.acos(min(max(math.sin(q) * math.sin(s) + math.cos(q) * math.cos(s) * math.cos(p - r), -1), 1)))
def _find(s, picture, angle=None):
    """The side that a reference shows, by its silhouette, as a dict: `angle`, `fov` (of the lens that fits best), `likeness` and `others` (sides that fit about as well: [(azimuth, elevation, likeness)]).
    With `angle` only the lens and the likeness from there. None when the picture's backdrop is too busy."""
    small = _shrink(picture, *(max(int(d * min(256 / max(picture.shape[:2]), 1)), 1) for d in picture.shape[1::-1])); l = _masks(small)
    if not l: return None
    want, wide = (np.array(x) for x in zip(*map(_norm, l))); P = _reach(s); score = lambda v: [_like(want, wide, q) for q in _shapes(s, [_eye(P, a, f) for a, f in v])]; LENS = (55., 40., 28., 8.)  # near ... far away
    if angle is not None: v = [(tuple(angle), f) for f in LENS]; k, b = max(zip(score(v), v)); return {'angle': b[0], 'fov': b[1], 'likeness': k[0], 'others': []}
    v = [((float(a), float(e)), 28.) for e in (-45, -30, -15, 0, 10, 20, 30, 45, 65) for a in range(-180, 180, 15)] + [((float(a), float(e)), 28.) for e in (-88, 88) for a in range(-180, 180, 30)]; order = sorted(zip(score(v), v), reverse=True); tops = []
    for k, b in order:
        if len(tops) < 5 and k[0] > order[0][0][0] - .1 and all(_turned(b[0], c[1][0]) > 18 for c in tops): tops.append((k, b))
    done = []
    for best in tops:
        v = [(best[1][0], f) for f in LENS]; best = max(best, max(zip(score(v), v)))
        for d in (7, 4, 2):
            (a, e), f = best[1]; v = [((a + i * d, min(max(e + j * d, -89.), 89.)), g) for i in (-2, -1, 0, 1, 2) for j in (-1, 0, 1) for g in (LENS if d == 4 else (f,))]; best = max(best, max(zip(score(v), v)))
        if all(_turned(best[1][0], b[1][0]) > 12 for b in done): done.append(best)
    done.sort(reverse=True); done = [(k, ((a + 180) % 360 - 180, e), f) for k, ((a, e), f) in done if k[0] > done[0][0][0] - .05]
    # A bit of shadow in the outline turns it by some degrees, and outlines that fit alike are common: what is seen inside them decides.
    def both(v): c = score(v); return [(k[0] + .1 * i, k, x) for k, i, x in zip(c, _inside(s, small, [l[-k[1]] for k in c], [_eye(P, a, f) for a, f in v]), v)]
    final = []
    for k, a, f in done[:4]:
        best = both([(a, f)])[0]
        for d in (10, 5, 2.5): (a, e), f = best[2]; best = max(best, max(both([((a + i * d, min(max(e + j * d, -89.), 89.)), f) for i in (-1, 0, 1) for j in (-1, 0, 1) if i or j])))
        if all(_turned(best[2][0], b[2][0]) > 10 for b in final): final.append(best)
    done = [(k, ((a + 180) % 360 - 180, e), f) for _, k, ((a, e), f) in sorted(final, reverse=True)]
    k, a, f = done[0]; return {'angle': a, 'fov': f, 'likeness': k[0], 'others': [(*b, round(q[0], 3)) for q, b, _ in done[1:] if q[0] > k[0] - .03]}
def _inside(s, picture, masks, views):
    "How well edges and colours within the outline agree from each view, -1..1; `masks`: the outline in the picture for each."
    n = 48; out = []
    def look(a, m): x0, y0, x1, y1 = _box(m); return _shrink(a[y0:y1, x0:x1, :3].astype('f4'), n, n), _shrink(m[y0:y1, x0:x1, None].astype('f4'), n, n)[..., 0] > .9
    def signs(a): g = _soft(a.mean(-1)); return [np.hypot(*np.gradient(g)), *np.moveaxis(a, -1, 0)]
    def agree(p, q, k): p, q = p[k] - p[k].mean(), q[k] - q[k].mean(); d = math.sqrt(float((p * p).sum() * (q * q).sum())); return float((p * q).sum()) / d if d > 1e-3 * k.sum() else 0.0
    for a, m in zip(R.preview(s, views, size=(256, 256), background='transparent'), masks):
        if not (a[..., 3] > 127).any(): out.append(-1.0); continue
        (p, on), (q, there) = look(picture, m), look(a, a[..., 3] > 127); k = _soft((on & there).astype('f4')) > .99; out.append(float(np.mean([agree(x, y, k) for x, y in zip(signs(p), signs(q))])) if k.sum() > 20 else 0.0)
    return out
def match(s: Scene, picture: np.ndarray) -> tuple[float, float, float] | None:
    """(azimuth, elevation, likeness 0..1) of the side that a reference shows, by its silhouette; None when the picture's backdrop is too busy."""
    f = _find(s, picture); return f and (*f['angle'], f['likeness'])
def _outline_over(ref, s, view, w, h):
    "The reference with the model's outline over it, middle on middle and at one scale for width and height; and how much wider the model is for its height."
    a = _fit(ref, w, h); g = max(480 / max(w, h), 1.0); l = _masks(_fit(ref, int(w * g), int(h * g))); q = _shapes(s, [view], 480)[0]  # measured finely, also for a small picture
    if not l or not q.any(): return None, None
    want, wide = (np.array(x) for x in zip(*map(_norm, l))); x0, y0, x1, y1 = np.array(_box(l[-_like(want, wide, q)[1]])) / g; u0, v0, u1, v1 = _box(q); kx, ky = (x1 - x0) / (u1 - u0), (y1 - y0) / (v1 - v0); k = math.sqrt(kx * ky); n, m = max(round((u1 - u0) * k), 1), max(round((v1 - v0) * k), 1)
    u = _shrink(q[v0:v1, u0:u1, None].astype('f4'), n, m)[..., 0] > .5; f = np.zeros((h + 2 * m + 2, w + 2 * n + 2), bool); y, x = m + 1 + int((y0 + y1 - m) / 2), n + 1 + int((x0 + x1 - n) / 2); f[y:y + m, x:x + n] = u
    e = f & ~(np.roll(f, 1, 0) & np.roll(f, -1, 0) & np.roll(f, 1, 1) & np.roll(f, -1, 1)); e |= np.roll(e, 1, 0) | np.roll(e, 1, 1); a[e[m + 1:m + 1 + h, n + 1:n + 1 + w]] = (255, 40, 40, 255); return a, ky / kx


def _crease(a, b, at, thin, small, whole, tree):
    """Where to look from, and at what, to judge the joint of two parts, each a (tree, triangles): into the crease between their surfaces along the line where these cross,
    or round the place where they lie on each other; near enough that this fills the picture."""
    up = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-30); normal = lambda t: up(np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])); (ta, A), (tb, B) = a, b; lines = []
    pairs = np.array([p[:2] for p in ta.overlap(tb)][:60000], int).reshape(-1, 2)
    if len(pairs):
        S, T = A[pairs[:, 0]], B[pairs[:, 1]]; na, nb = normal(S), normal(T); hit, ends = np.zeros((len(pairs), 6), bool), np.zeros((len(pairs), 6, 3))
        for k, (P, Q, n) in enumerate(((S, T, nb), (T, S, na))):  # the sides of each triangle through the other
            for e in range(3):
                x, y = P[:, e], P[:, (e + 1) % 3]; u, v = (((z - Q[:, 0]) * n).sum(1) for z in (x, y)); c = u * v < 0; q = x + (y - x) * (u / np.where(c, u - v, 1))[:, None]
                for g in range(3): c = c & ((np.cross(Q[:, (g + 1) % 3] - Q[:, g], q - Q[:, g]) * n).sum(1) >= -1e-12)
                hit[:, k * 3 + e] = c; ends[:, k * 3 + e] = q
        ok = np.flatnonzero(hit.sum(1) >= 2)
        if len(ok):  # pieces of the seam, joined where they meet: the longest counts
            first = hit[ok].argmax(1); last = 5 - hit[ok][:, ::-1].argmax(1); p, q = ends[ok, first], ends[ok, last]; ids = {}; root = []
            def find(x):
                while root[x] != x: root[x] = root[root[x]]; x = root[x]
                return x
            def node(v):
                k = tuple(np.round(v / (whole * 1e-5)).astype(int).tolist())
                if k not in ids: ids[k] = len(root); root.append(len(root))
                return ids[k]
            ab = [(node(x), node(y)) for x, y in zip(p, q)]
            for x, y in ab: root[find(x)] = find(y)
            which = np.array([find(x) for x, _ in ab]); l = np.linalg.norm(q - p, axis=1); best = max(set(which.tolist()), key=lambda w: l[which == w].sum()); g = which == best; lines = (p[g] + q[g]) / 2, up(na[ok][g] + nb[ok][g]), l[g]
    if not len(lines):  # face to face: the edge of the patch where they touch
        little, big, tr = (A, B, tb) if np.ptp(A.reshape(-1, 3), 0).max() <= np.ptp(B.reshape(-1, 3), 0).max() else (B, A, ta); v = np.unique(little.reshape(-1, 3), axis=0); v = v[np.linalg.norm(v - at, axis=1) < small]; near = []
        for x in v[::max(len(v) // 3000, 1)].tolist():
            h = tr.find_nearest(x, whole * 1e-3)
            if h[0] is not None: near.append((x, tuple(h[1])))
        if len(near) >= 3: P = np.array([x for x, _ in near]); n = up(np.array([n for _, n in near]).mean(0)); c = (P.min(0) + P.max(0)) / 2; w = P - c; w = w - np.outer(w @ n, n); far = np.linalg.norm(w, axis=1); g = far > far.max() * .7; lines = P[g], up(up(w[g]) + n * .6), np.ones(int(g.sum()))
        else: lines = at[None], np.array([[-.45, -.75, .5]]), np.ones(1)
    P, N, l = lines; ext = float(np.ptp(P, 0).max()); d = max(ext * 2.3, min(thin * 2, small * .5), whole * .004); cap = max(thin * 6, whole * .02); mid = (P.min(0) + P.max(0)) / 2; pick = np.unique(np.linspace(0, len(P) - 1, 24).astype(int)); best = None
    order = np.argsort(np.arctan2(N[:, 1], N[:, 0])); see = P[np.unique(np.linspace(0, len(P) - 1, 16).astype(int))]
    near = d > cap; D = min(d, cap); tries = [(k, up(N[k] + [0, 0, .12]), D) for k in order[pick]]; i = 0; again = True
    while i < len(tries):
        k, n, D = tries[i]; i += 1; to = P[k] if near else mid; eye = to + n * D * 2; hid = 0.0
        for q in ([to] if near else see):  # what of the seam something else stands before
            v = q - eye; w = float(np.linalg.norm(v)); h = tree.ray_cast(eye.tolist(), (v / w).tolist()); hid += (h[0] is not None and h[3] < w - D * .03) / (1 if near else len(see))
        score = hid * 2 - .25 * float(n @ up(np.array([-.35, -.8, .5])))
        if best is None or score < best[0]: best = score, eye, to, hid, n
        if i == len(tries) and best[3] > .25 and again:  # all blocked: slanting looks past what stands before, and from nearer
            again = False
            for k in order[pick][::3]:
                side = up(np.cross(N[k], [.31, .2, .93])); tries += [(k, up(N[k] * .6 + side * u + np.cross(N[k], side) * v), D * f) for u, v in ((1, 0), (-1, 0), (0, 1), (0, -1)) for f in (1, .5)]
    return best[1], best[2], best[3]

def review(scene: Scene | Any, path: str | None = 'review.png', *, ref: str | None = None, angle: tuple[float, float] | None = None, max_tris: int | None = None, closed: bool = True, size: int = 480, first: Any = None, seen: Any = None) -> Any:
    """Writes the picture to `path` and returns the report (see `Scene.report`), which prints as text, with `legend` and, with `ref`,
    `angle`, `likeness`, `others` (sides whose outline fits about as well) and `proportion` (how many times as wide the model is for its height as the reference)."""
    s = R._as_scene(scene)
    if first is not None:  # another picture made at the same time, shown first
        from concurrent.futures import ThreadPoolExecutor
        pool = ThreadPoolExecutor(1); job = pool.submit(first)
    r = s.report(max_tris, closed=closed); w, h = int(size), int(size * 5 / 6); tiles, notes = [], []; add = lambda a, t: tiles.append(_label(np.array(a), t)); shot = lambda v, style='clay', **k: R.preview(s, v, size=(w, h), style=style, **k)
    main = angle
    if ref is not None:
        p = read_picture(ref); found = seen or _find(s, p, angle); say = lambda a: f'{a[0]:.0f}:{a[1]:.0f}'
        if found is None: notes.append('the backdrop of the reference is too busy to find its outline' + ('' if angle is not None else '; give --angle AZIMUTH:ELEVATION'))
        else:
            r['likeness'] = round(found['likeness'], 3); r['others'] = found['others']; main = found['angle']
            if (angle is None or seen) and found['likeness'] < .65: notes.append(f"no side of the model has the outline of the reference (best {found['likeness'] * 100:.0f} %): compare by eye or give --angle")
            if found['others']: notes.append(f"the side is not certain, the outline also fits from {', '.join(f'{say(o)} ({o[2] * 100:.0f} %)' for o in found['others'])}: compare by eye, and give --angle if it is another")
        main = main or (-35.0, 20.0); r['angle'] = main; add(_fit(p, w, h), 'reference'); view = _eye(_reach(s), main, found['fov']) if found else main; o, wide = _outline_over(p, s, view, w, h); add(shot([view])[0], say(main))
        if o is not None:
            add(o, 'outline over'); r['proportion'] = round(wide, 3)
            if abs(math.log(wide)) > .05: notes.append(f"proportions differ: seen from {say(main)} the model is {wide:.2f} times as wide for its height as the reference")
    if first is not None: tiles.append(None); final_at = len(tiles) - 1
    for v, t in zip(shot([(-35, 20), (145, 20), 'front', 'right', 'top', 'low']), ('left34', 'rear34', 'front', 'right', 'top', 'low')): add(v, t)
    if first is not None:
        a = job.result(); pool.shutdown()
        if a is None: del tiles[final_at]
        else: tiles[final_at] = _label(_fit(np.array(a), w, h), 'final')
    # Joints that look alike are shown once: one of each depth and size, the largest first.
    picks = []; sizes = lambda j: np.sort(np.concatenate([r['parts'][j[k]]['size'] for k in 'ab'])); floor = float(np.linalg.norm(r['size'])) * 1e-3
    alike = lambda i, j: bool(i['through'] == j['through'] and (np.abs(sizes(i) - sizes(j)) <= np.maximum(sizes(i) * .05, floor * .1)).all() and abs(i['depth'] - j['depth']) <= max(i['depth'] * .1, floor))
    for j in sorted((j for j in r['joints'] if not j['enclosed']), key=lambda j: -min(np.linalg.norm(r['parts'][j[k]]['size']) for k in 'ab')):
        same = next((i for i in picks if alike(i, j)), None)
        if same is None: picks.append(j); j['like'] = 0
        else: same['like'] += 1
    whole = float(np.linalg.norm(r['size']))
    from . import mesh as _m; tree = X.BVHTree._of(_m.join(s.mesh(o, world=True) for o in s.objects.values() if o.type == 'MESH' and not o.hide_render)); known = {}
    def part(n):
        if n not in known: m = _m.triangulate(s.mesh(n, world=True)); known[n] = X.BVHTree._of(m), np.asarray(m.verts, 'f8')[np.asarray(X.mesh_array(m, 'l.vertex_index')).reshape(-1, 3).astype(int)]
        return known[n]
    MOST = 12; left = picks[MOST // 2:-MOST // 2] if len(picks) > MOST else []; picks = [j for j in picks if not any(j is k for k in left)]  # of the largest parts and of the smallest
    for i, j in enumerate(picks):
        small = min((r['parts'][j[k]]['size'] for k in 'ab'), key=np.linalg.norm); eye, at, hid = _crease(part(j['a']), part(j['b']), np.array(j['at']), float(min(small)), float(np.linalg.norm(small)), whole, tree)
        alone = {'only': [j['a'], j['b']]} if hid > .25 and len(r['parts']) > 2 else {}
        add(shot([{'eye': eye.tolist(), 'target': at.tolist(), 'fov': 30}], 'solid', **alone)[0], f'joint {i + 1}'); notes.append(f"joint {i + 1}: {j['a']} - {j['b']}" + (f" (and {j['like']} alike)" if j['like'] else '') + (', without the parts before it' if alone else ''))
    if left: notes.append(f"{len(left)} more kinds of joint not shown: " + ', '.join(f"{j['a']} - {j['b']}" for j in left[:12]) + (f' and {len(left) - 12} more' if len(left) > 12 else ''))
    for v, t in zip(shot([(-35, 25), (145, 25)], 'zebra'), ('zebra', 'zebra back')): add(v, t)
    wide = min((5, 4, 3), key=lambda c: -len(tiles) % c)
    while len(tiles) % wide: tiles.append(np.full_like(tiles[0], (60, 60, 60, 255)))
    if path: R.sheet(tiles, wide, path=path)
    r['legend'] = notes; r['picture'] = path; return r


def tell(r):
    print(r)
    if 'angle' in r: print(f"reference seen from {r['angle'][0]:.0f}:{r['angle'][1]:.0f}" + (f", outlines agree {r['likeness'] * 100:.0f} %" if 'likeness' in r else '') + (f", width to height {r['proportion']:.2f} times the reference's" if 'proportion' in r else ''))
    if r['legend']: print('; '.join(r['legend']))
def main(argv: list[str]) -> int:
    k: dict[str, Any] = {}; files = []; out = 'review.png'; as_json = False; it = iter(argv)
    try:
        for a in it:
            name, _, v = a.partition('='); need = lambda: v if '=' in a else next(it)
            if name == '--ref': k['ref'] = need()
            elif name == '--angle': k['angle'] = tuple(float(x) for x in need().split(':')); k['angle'][1]
            elif name == '--max-tris': k['max_tris'] = int(need())
            elif name == '--size': k['size'] = max(int(need()), 64)
            elif name in ('--out', '-o'): out = need()
            elif name in ('--open', '--allow-open'): k['closed'] = False
            elif name == '--json': as_json = True
            elif a.startswith('-'): raise Error(f"no option '{a}'")
            else: files.append(a)
        if len(files) != 1: raise Error('give one file')
    except (Error, StopIteration, ValueError, IndexError) as e: print(f"xen: {e if isinstance(e, Error) else 'an option lacks its value or has a wrong one'}; see `xen review --help`", file=sys.stderr); return 2
    try: r = review(Scene.open(files[0]), out, **k)
    except (Error, OSError, RuntimeError) as e: print(f'xen: {e}', file=sys.stderr); return 3
    if as_json: print(json.dumps(r, indent=1, default=float))
    else:
        tell(r); print(out)
    return 0 if r else 1
