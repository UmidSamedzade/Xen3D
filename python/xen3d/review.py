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
def _mask(a):
    """What stands out from the backdrop, which is taken as smooth and seen at the picture's border. None when that is no use, as in a photo of a room."""
    if (a[..., 3] < 128).mean() > .01: return _clean(a[..., 3] > 127)
    h, w = a.shape[:2]; p = a[..., :3].astype('f4'); y, x = np.mgrid[-1:1:h * 1j, -1:1:w * 1j]; B = np.stack([np.ones_like(x), x, y, x * x, y * y, x * y], -1); e = np.zeros((h, w), bool); t = max(min(h, w) // 16, 1); e[:t], e[-t:], e[:, :t], e[:, -t:] = True, True, True, True
    q = np.linalg.lstsq(B[e], p[e], rcond=None)[0]; d = np.abs(p - B @ q).max(-1); noise = np.percentile(d[e], 90); m = _clean(d > max(noise * 2.5, 14))
    return m if noise < 30 and .01 < m.mean() < .9 else None
def _box(m): y, x = np.flatnonzero(m.any(1)), np.flatnonzero(m.any(0)); return x[0], y[0], x[-1] + 1, y[-1] + 1
def _norm(m, n=32, k=4):
    "A silhouette cut to its box, n x n, softened so that thin rods a little beside each other still count, with the box's shape."
    x0, y0, x1, y1 = _box(m); a = np.pad(_shrink(m[y0:y1, x0:x1, None].astype('f4'), n, n)[..., 0], k); w = 2 * k + 1
    for _ in (0, 1): c = np.cumsum(np.pad(a, ((1, 0), (0, 0))), 0); a = ((c[w:] - c[:-w]) / w).T
    return a, (x1 - x0) / (y1 - y0)
def _shapes(s, views, size=128):
    "Silhouettes of the scene."
    return [a[..., 3] > 127 for a in R.preview(s, views, size=(size, size), style='albedo', supersample=1, background='transparent')]
def match(s: Scene, picture: np.ndarray) -> tuple[float, float, float] | None:
    """(azimuth, elevation, likeness 0..1) of the side that a reference shows, by its silhouette; None when the picture's backdrop is too busy."""
    m = _mask(_shrink(picture, *(max(int(d * min(256 / max(picture.shape[:2]), 1)), 1) for d in picture.shape[1::-1])))
    if m is None: return None
    want, wide = _norm(m)
    def score(v):
        out = []
        for q in _shapes(s, v):
            if not q.any(): out.append(0); continue
            a, r = _norm(q); out.append(float(np.minimum(a, want).sum() / np.maximum(a, want).sum()) * min(r / wide, wide / r))
        return out
    v = [(float(a), float(e)) for e in (0, 10, 20, 30, 45) for a in range(-180, 180, 15)]; k = score(v); best = max(zip(k, v))
    for d in (5, 2): a, e = best[1]; v = [(a + i * d, e + j * d) for i in (-2, -1, 0, 1, 2) for j in (-1, 0, 1)]; best = max(best, max(zip(score(v), v)))
    return best[1][0], best[1][1], float(best[0])
def _outline_over(ref, s, view, w, h):
    "The reference with the model's outline over it, both boxes made one."
    a = _fit(ref, w, h); m = _mask(a); q = _shapes(s, [view], max(w, h))[0]
    if m is None or not q.any(): return None
    x0, y0, x1, y1 = _box(m); u = _shrink(q[slice(*_box(q)[1::2]), slice(*_box(q)[0::2])][..., None].astype('f4'), x1 - x0, y1 - y0)[..., 0] > .5; f = np.zeros((h + 2, w + 2), bool); f[y0 + 1:y1 + 1, x0 + 1:x1 + 1] = u
    e = f[1:-1, 1:-1] & ~(f[:-2, 1:-1] & f[2:, 1:-1] & f[1:-1, :-2] & f[1:-1, 2:]); e |= np.roll(e, 1, 0) | np.roll(e, 1, 1); a[e] = (255, 40, 40, 255); return a


def review(scene: Scene | Any, path: str | None = 'review.png', *, ref: str | None = None, angle: tuple[float, float] | None = None, max_tris: int | None = None, closed: bool = True, size: int = 480, first: Any = None) -> Any:
    """Writes the picture to `path` and returns the report (see `Scene.report`), which prints as text, with `legend` and, with `ref`, `angle` and `likeness`."""
    s = R._as_scene(scene)
    if first is not None:  # another picture made at the same time, shown first
        from concurrent.futures import ThreadPoolExecutor
        pool = ThreadPoolExecutor(1); job = pool.submit(first)
    r = s.report(max_tris, closed=closed); w, h = int(size), int(size * 5 / 6); tiles, notes = [], []; add = lambda a, t: tiles.append(_label(np.array(a), t)); shot = lambda v, style='clay', **k: R.preview(s, v, size=(w, h), style=style, **k)
    main = angle
    if ref is not None:
        p = read_picture(ref); found = None if angle is not None else match(s, p)
        if angle is None:
            if found is None: notes.append('the backdrop of the reference is too busy to find its outline; give --angle AZIMUTH:ELEVATION')
            else:
                r['likeness'] = round(found[2], 3)
                if found[2] < .65: notes.append(f'no side of the model has the outline of the reference (best {found[2] * 100:.0f} %): compare by eye or give --angle')
                main = found[:2]
        main = main or (-35.0, 20.0); r['angle'] = main; add(_fit(p, w, h), 'reference'); o = _outline_over(p, s, main, w, h); add(shot([main])[0], f'{main[0]:.0f}:{main[1]:.0f}')
        if o is not None: add(o, 'outline over')
    if first is not None: tiles.append(None); final_at = len(tiles) - 1
    for v, t in zip(shot([(-35, 20), (145, 20), 'front', 'right', 'top', 'low']), ('left34', 'rear34', 'front', 'right', 'top', 'low')): add(v, t)
    if first is not None:
        a = job.result(); pool.shutdown()
        if a is None: del tiles[final_at]
        else: tiles[final_at] = _label(_fit(np.array(a), w, h), 'final')
    # Joints that look alike are shown once: one of each depth and size, the largest first.
    seen, picks = set(), []
    for j in sorted(r['joints'], key=lambda j: -min(np.linalg.norm(r['parts'][j[k]]['size']) for k in 'ab')):
        k = tuple(sorted(tuple(np.round(np.sort(r['parts'][j[k]]['size']), 2)) for k in 'ab'))
        if k not in seen: seen.add(k); picks.append(j)
    mid = (np.array(r['min']) + r['max']) / 2; whole = float(np.linalg.norm(r['size']))
    from . import mesh as _m; tree = X.BVHTree._of(_m.join(s.mesh(o, world=True) for o in s.objects.values() if o.type == 'MESH' and not o.hide_render))
    def hidden(eye, at, d):  # how much of the middle something else stands before
        n = 0
        for q in ((0, 0, 0), (d, 0, 0), (-d, 0, 0), (0, d, 0), (0, -d, 0), (0, 0, d), (0, 0, -d)): v = at + np.array(q) * .3 - eye; l = float(np.linalg.norm(v)); h = tree.ray_cast(eye, v / l); n += h[0] is not None and h[3] < l - d * .7
        return n
    picks = picks if len(picks) <= 4 else picks[:2] + picks[-2:]  # of the largest parts and of the smallest
    for i, j in enumerate(picks):
        at = np.array(j['at']); small = min((r['parts'][j[k]]['size'] for k in 'ab'), key=np.linalg.norm); d = max(float(np.sort(small)[1]) * 3, whole * .06); unit = lambda v: v / max(np.linalg.norm(v), 1e-9); thin = min((r['parts'][j[k]] for k in 'ab'), key=lambda p: abs(p['volume']))
        to = unit((np.array(thin['min']) + thin['max']) / 2 - at); out = (at - mid) * [1, 1, 0]; out = unit(out) if np.linalg.norm(out) > whole * .02 and out @ to > -.2 * np.linalg.norm(out) else np.array([-.5, -.86, 0.]); out = out - min(out @ to, 0) * to; out = to * .6 + unit(out) * .8 + [0, 0, -.3 if to[2] < -.4 else .35]  # from the side where the part that goes in stands
        turn = lambda a: at + np.array([[math.cos(a), -math.sin(a), 0], [math.sin(a), math.cos(a), 0], [0, 0, 1]]) @ unit(out) * d * 2; eye = min((turn(math.radians(a)) for a in (0, 35, -35, 70, -70, 110, -110)), key=lambda e: hidden(e, at, d))
        add(shot([{'eye': eye.tolist(), 'target': at.tolist(), 'fov': 30}], 'solid')[0], f'joint {i + 1}'); notes.append(f"joint {i + 1}: {j['a']} - {j['b']}")
    for v, t in zip(shot([(-35, 25), (145, 25)], 'zebra'), ('zebra', 'zebra back')): add(v, t)
    wide = min((5, 4, 3), key=lambda c: -len(tiles) % c)
    while len(tiles) % wide: tiles.append(np.full_like(tiles[0], (60, 60, 60, 255)))
    if path: R.sheet(tiles, wide, path=path)
    r['legend'] = notes; r['picture'] = path; return r


def tell(r):
    print(r)
    if 'angle' in r: print(f"reference seen from {r['angle'][0]:.0f}:{r['angle'][1]:.0f}" + (f", outlines agree {r['likeness'] * 100:.0f} %" if 'likeness' in r else ''))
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
            elif name == '--open': k['closed'] = False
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
