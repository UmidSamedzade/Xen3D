"""`xen build make.py`: runs a script that makes a model, and does all that comes after it: triangle limit, files, check, pictures, verdict."""
from __future__ import annotations
import contextlib, io as _text, linecache, math, os, sys, time, functools, warnings
from typing import Any
import _xen3d as _X
from _xen3d_lazy import np
from . import Error
from . import mesh as _m
from .scene import Scene


def _scene(ns, blender):
    "The scene that a script made: the one it calls s or scene, else the last one, else the document behind bpy."
    l = [v for v in ns.values() if isinstance(v, Scene)]; full = lambda s: any(o.type == 'MESH' for o in s.objects.values())
    for s in [ns.get('s'), ns.get('scene'), *l[::-1], Scene._last and Scene._last()]:
        if isinstance(s, Scene) and full(s): return s
    if blender:
        s = Scene.current()
        if full(s): return s
    raise Error('the script made no scene with a mesh in it: end it with s = x.Scene(); s.add("Name", mesh, materials=[...])')
SLOW: dict[int, float] = {}  # seconds by line of the script in its last run
class _Late(BaseException): pass  # no `except Exception` of the script may catch it
def _watched(code, main, path, limit, soft=False):
    """Runs the script while a second thread looks which of its lines is at work: it says on stderr where a long one is and ends the program at the limit.
    `soft`: there is an earlier version to go on with, so only this run ends, if it can be stopped."""
    import threading; SLOW.clear(); begun = last = time.perf_counter(); done = threading.Event(); err = sys.stderr; me = threading.get_ident(); told = 10.0; late = []
    def watch():
        nonlocal last, told
        while not done.wait(.05):
            f = sys._current_frames().get(me)
            while f and f.f_code is not code: f = f.f_back
            if not f: continue
            n = f.f_lineno; now = time.perf_counter(); SLOW[n] = SLOW.get(n, 0.0) + now - last; last = now; t = now - begun; line = lambda: f'{os.path.basename(path)}:{n}: {linecache.getline(path, n).strip()[:100]}'
            if soft and t >= limit and not late: import ctypes; late.append(now); ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(me), ctypes.py_object(_Late))
            if t >= limit and (not soft or now - late[0] > 20): print(f'xen build: stopped after {t:.0f} s at {line()}\nMake that step simpler or coarser, or allow more with --timeout SECONDS.', file=err, flush=True); os._exit(3)
            if t > told: told += 10; print(f'xen build: {t:.0f} s, now at {line()}', file=err, flush=True)
    w = threading.Thread(target=watch, daemon=True); w.start()
    try: exec(code, main)
    except _Late: raise Error('the time was up') from None
    finally: done.set(); w.join(1)
def _run(path, argv, tolerance, coarse, limit=120.0, spend=(), soft=False):
    "One run of the script: its scene, and what it printed. `spend`: size of the object and step of the limit search."
    path = os.path.abspath(path); folder = os.path.dirname(path); out = _text.StringIO(); _m._DETAIL[:] = [tolerance, coarse]; _m._SPEND[:] = spend; Scene._last = None
    if 'bpy' in sys.modules: import bpy; bpy.ops.wm.read_homefile(use_empty=False)
    with open(path, 'rb') as f: text = f.read()
    code = compile(text, path, 'exec')
    kept = sys.argv, list(sys.path); sys.path.insert(0, folder)
    sys.argv = ['blender', '-b', '--python', path, *(['--', *argv] if argv else [])]; main = sys.modules['__main__'].__dict__; old = dict(main); main.clear(); main.update({'__name__': '__main__', '__file__': path, '__builtins__': __builtins__})
    try:
        with contextlib.redirect_stdout(out):
            try: _watched(code, main, path, limit, soft)
            except SystemExit as e:
                if e.code: raise Error(f'the script left with {e.code}') from None
        return _scene(dict(main), b'bpy' in text), out.getvalue()
    except BaseException: print(out.getvalue(), end=''); raise
    finally: main.clear(); main.update(old); sys.argv, sys.path[:] = kept; _m._DETAIL[:] = [2e-4, 1.0]; _m._SPEND.clear()
def _count(s): return sum(_m.facts(s.mesh(o))['tris'] for o in s.objects.values() if o.type == 'MESH' and not o.hide_render)

def _level(tol, x):
    """Tolerance and roughness of step x. Above 0 it gets coarser, all large shapes by and by, and at once only what hardly shows: inner grid lines and roundings of a few pixels;
    those that are larger follow from x = 3 on (`mesh._far`). Below 0 it gets finer, first where facets meet at the widest angles (`mesh._sag`)."""
    return tol * 2 ** (.6 * max(x, 0)), 2 ** (min(x, 2) if x > 0 else max(x / 2, -2))
FLOOR = 5.0  # the last step: facets lie .0016 of the object's size off the true curve, two pixels of the final picture. Coarser would spoil the shape without a word
LAST = -6.0  # the finest: no round shape that shows has fewer than 64 steps
def _angular(s, before, size):
    "Parts whose round outlines show corners after coarsening: a facet more than a pixel (.0009 of the object) off the curve, where there was none before."
    def off(m):
        a = np.abs(np.asarray(_m.edge_angles(m), 'f8')); c = np.diff(_m._off(m)); e = np.asarray(_X.mesh_array(m, 'l.edge_index')).astype(int); f = np.repeat(np.arange(len(c)), c); V = np.asarray(m.verts, 'f8'); E = np.asarray(m.edges); l = np.maximum(np.linalg.norm(V[E[:, 0]] - V[E[:, 1]], axis=1), 1e-12)
        area = np.asarray(_X.mesh_array(m, 'p.area'), 'f8'); w = np.full(len(l), np.inf); np.minimum.at(w, e, area[f] / l[e]); a[(a > 62) | ~np.isfinite(w)] = 0  # sharper edges are meant
        return float((np.minimum(w, l * 50) / 2 * np.tan(np.radians(a) / 4)).max(initial=0))
    out = []
    for n, o in s.objects.items():
        if o.type != 'MESH' or o.hide_render or n not in before.objects: continue
        m, b = s.mesh(o), before.mesh(n)
        if m.tris < b.tris and (d := off(m)) > size * 9e-4 and d > off(b) * 1.3: out.append((d / size, n))
    return [n for _, n in sorted(out, reverse=True)]
def _faults(s, closed):
    "How many problems a scene has as the .glb that it becomes."
    import shutil, tempfile
    from . import io
    from .checks import check
    d = tempfile.mkdtemp()
    try: p = os.path.join(d, 'a.glb'); io.export(s, p); return len(check(Scene.open(p), closed=closed).problems)
    finally: shutil.rmtree(d, ignore_errors=True)
def _fit(run, lim, s, said, n, each=0.0, faults=None, first=0):
    "The finest version within the limit: steps x between one that is too fine and one that is coarse enough, until the count is just below the limit."
    good = None; fits = []; lo, hi = (0.0, n), None; x = min(max(2 * math.log2(n / (.95 * lim)), .3), FLOOR); failed = None; start = time.perf_counter(); most = n; went = lambda: time.perf_counter() - start  # the count about halves in two steps
    for i in range(10):
        if went() > 60 or good and went() + each > 40: break
        try: t, words = run(x); c = _count(t); m = (t, words, c)
        except Error as e: failed = failed or e; c = m = None
        if m is None: x += .17 if x + .17 <= FLOOR else -.29; continue  # another facet size, not the end
        if c <= lim:
            if good is None or c > good[2]: good = m
            fits.append((c, x, m)); hi = (x, c)
            if c >= .9 * lim: break
        elif c < n or good is None:
            lo = max(lo, (x, c))
            if c < n: s, said, n = m
        if hi is None:
            if x >= FLOOR: break
            x = FLOOR if c > most - .3 * (most - lim) or c > 1.25 * lim and (went() > 8 or i and each > 1.5) else min(x + max(math.log2(c / lim) * 2, .5), FLOOR)  # what hardly gets fewer, or takes long: see at once whether the limit can be kept
        else:
            if hi[0] - lo[0] < .06 or good and went() + each > (6 if good[2] > .75 * lim else 15): break
            f = math.log(lo[1] / (.96 * lim)) / max(math.log(lo[1] / max(hi[1], 1)), 1e-9); x = lo[0] + (hi[0] - lo[0]) * min(max(f, .15), .85)
    if good and faults and (k := faults(good[0])):  # a script can fail at one facet size and not at the next: the soundest of the others that fit, or of a few more
        for c, _, m in sorted(fits, key=lambda f: -f[0]):
            if k and m is not good and c > .5 * lim and (q := faults(m[0])) < k: good, k = m, q
        at = next(x for _, x, m in fits if m is good)
        for d in (.12, .3, .6)[:3 if k > first else 1] if k else ():
            if went() + each > 60: break
            try: t, words = run(at + d if at + d <= FLOOR else at - d); c = _count(t)
            except Error: continue
            if c <= lim and (q := faults(t)) < k: good, k = (t, words, c), q
            if not k: break
    why = [f'note: some coarser versions failed and were left out ({str(failed)[:90]})'] if failed else []
    return (*(good or (s, said, n)), why)
def _fill(run, lim, s, said, n, each, sound):
    "The other way round: a finer version that uses the room in the limit, in few runs. `sound` tells whether a scene has no more problems than the first."
    lo, hi, found, x, start = (0.0, n), None, [], max(-1.5 - 1.9 * math.log2(.93 * lim / n), LAST), time.perf_counter()
    for i in range(5):
        if time.perf_counter() - start + each > (1.5 if max([n] + [m[2] for m in found]) > .7 * lim else 5): break
        try: t, words = run(x); c = _count(t)
        except Error: x *= .93; continue
        if c > lim: hi = (x, c)
        else:
            if c > n * 1.03: found.append((t, words, c))
            elif x < -3: break  # hardly any round shape here follows the limit
            if c >= .85 * lim or x <= LAST: break
            grown = math.log(max(c, 1) / lo[1]) / max(lo[0] - x, 1e-9); lo = (x, c)
        if hi and lo[0] - hi[0] < .08: break
        if hi: x = lo[0] + (hi[0] - lo[0]) * min(max(math.log(.94 * lim / lo[1]) / max(math.log(hi[1] / lo[1]), 1e-9), .15), .85)
        else: x = max(x - math.log(.93 * lim / lo[1]) / max(grown, .15), LAST)
    for m in sorted(found, key=lambda m: -m[2]):
        if sound(m[0]): return m
    return s, said, n

# What a build writes; the review picture carries a record of all four, by which a later build knows its own from files that only have the same name.
_ENDS, _KEY = ('.xen', '.glb', '_final.png', '_review.png'), b'xen build'
def _crc(p):
    import zlib
    with open(p, 'rb') as f: return zlib.crc32(f.read())
def _sign(out, name):
    "Writes the record into the review picture, as a text chunk behind its header."
    import json, struct, zlib
    p = os.path.join(out, name + _ENDS[3])
    if not os.path.isfile(p): return  # no video memory for it
    c = b'tEXt' + _KEY + b'\0' + json.dumps({'name': name, 'files': {e: _crc(os.path.join(out, name + e)) for e in _ENDS[:3] if os.path.isfile(os.path.join(out, name + e))}}).encode()
    with open(p, 'rb') as f: b = f.read()
    with open(p, 'wb') as f: f.write(b[:33] + struct.pack('>I', len(c) - 4) + c + struct.pack('>I', zlib.crc32(c)) + b[33:])
def _own(out, name, tail=''):
    "The files of an earlier build of this name, unchanged since; and those that only are called so."
    import json, struct
    have = [name + e + tail for e in _ENDS if os.path.isfile(os.path.join(out, name + e + tail))]; pic = name + _ENDS[3] + tail; r = {}
    if pic in have:
        with open(os.path.join(out, pic), 'rb') as f: b = f.read(4096)
        n = struct.unpack('>I', b[33:37])[0] if len(b) > 45 else 0; k = b'tEXt' + _KEY + b'\0'
        if b[37:37 + len(k)] == k:
            try: r = json.loads(b[37 + len(k):41 + n])
            except ValueError: r = {}
    own = [f for f in have if r.get('name') == name and (f == pic or r['files'].get(f[len(name):len(f) - len(tail)]) == _crc(os.path.join(out, f)))]; return own, [f for f in have if f not in own]
def _guarded(f):
    """Around a build: files of an earlier one step aside first, as NAME.glb.old, so that after a failure, or when it is stopped, nothing looks like the result that is none;
    after a success they go; after a failure they get their names back, and the message says whose they are. And what the script was warned of is told with its line."""
    @functools.wraps(f)
    def g(script, out=None, **k):
        name = os.path.splitext(os.path.basename(script))[0]; path = os.path.abspath(script); out = out or os.path.dirname(path); os.makedirs(out, exist_ok=True); own, other = _own(out, name); heard, aside, stuck = {}, [], []; when = lambda x: os.path.getmtime(os.path.join(out, x)) if os.path.isfile(os.path.join(out, x)) else None; was = {x: when(x) for x in own + other}
        for x in own:
            try: os.replace(os.path.join(out, x), os.path.join(out, x + '.old')); aside.append(x)
            except OSError: stuck.append(x)
        def hear(text, kind, file, line, *_):
            if issubclass(kind, (DeprecationWarning, PendingDeprecationWarning, ResourceWarning, ImportWarning)): return
            q = sys._getframe(1)
            while q and q.f_code.co_filename != path: q = q.f_back
            heard.setdefault((q.f_lineno if q else None, None if q else str(text)), str(text))
        words = lambda: [f'{os.path.basename(script)}:{n}: {w}' if n else w for (n, _), w in heard.items()]
        try:
            with warnings.catch_warnings(): warnings.simplefilter('always'); warnings.showwarning = hear; r = f(script, out, **k)
            _sign(out, name)
        except BaseException as e:
            for w in words(): e.add_note('warning: ' + w)
            new = [name + x for x in _ENDS if name + x not in stuck + other and os.path.isfile(os.path.join(out, name + x))]
            if aside and not new:
                back = []
                for x in aside:
                    try: os.replace(os.path.join(out, x + '.old'), os.path.join(out, x)); back.append(x)
                    except OSError: pass
                e.add_note(f"no new result: {', '.join(back)} in {out} are those of the last build that worked, NOT of this script")
            elif aside: e.add_note(f"no result: the files of an earlier build are now called {', '.join(x + '.old' for x in aside)}")
            left = [x for x in stuck + other if when(x) and when(x) == was[x]]
            if left: e.add_note(f"{', '.join(left)} in {out} {'is' if len(left) == 1 else 'are'} older and NOT the result of this script")
            new = [name + x for x in _ENDS if name + x not in left and os.path.isfile(os.path.join(out, name + x))]
            if new: e.add_note(f"{', '.join(new)}: written, but the build stopped before the check was done")
            raise
        for x in _own(out, name, '.old')[0]:
            try: os.remove(os.path.join(out, x))
            except OSError: pass
        r['warnings'][:0] = words(); return r
    return g
def _hard(s):
    "Whether light goes through something, comes from it, or finds its way into it only by a small opening, as inside a box: that takes more samples."
    parts = [o for o in s.objects.values() if o.type == 'MESH' and not o.hide_render]
    if any((b := n.inputs.get(k)) is not None and (b.is_linked or b.default_value > 0) for o in parts for m in (x.material for x in o.material_slots) if m and m.node_tree for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED' for k in ('Transmission Weight', 'Subsurface Weight')): return True
    m = _m.triangulate(_m.join(s.mesh(o, world=True) for o in parts)); tree = _X.BVHTree._of(m); a = np.asarray(_X.mesh_array(m, 'p.area'), 'f8'); T = np.asarray(m.verts, 'f8')[np.asarray(_X.mesh_array(m, 'l.vertex_index')).reshape(-1, 3).astype(int)]; N = np.asarray(_X.mesh_array(m, 'p.normal'), 'f8').reshape(-1, 3)
    if not len(a) or not a.sum() > 0: return False
    r = np.random.default_rng(1); f = np.searchsorted(np.cumsum(a) / a.sum(), (np.arange(400) + .5) / 400).clip(0, len(a) - 1); w = r.dirichlet((1, 1, 1), 400); P = (T[f] * w[..., None]).sum(1); size = float(np.ptp(T.reshape(-1, 3), 0).max()); D = r.normal(size=(400, 10, 3)); D /= np.linalg.norm(D, axis=2, keepdims=True); D *= np.sign((D * N[f][:, None]).sum(2, keepdims=True))
    free = np.array([sum(tree.ray_cast(o, d)[0] is None for d in q) for o, q in zip((P + N[f] * size * 1e-4).tolist(), D.tolist())]); return bool(((free > 0) & (free < 4)).mean() > .06)

@_guarded
def build(script: str, out: str | None = None, *, argv: list[str] = (), max_tris: int | None = None, ref: str | None = None, angle: Any = None, view: Any = None, closed: bool = True, final: bool = True, size: tuple[int, int] | None = None, samples: int | None = None, timeout: float = 120.0) -> Any:
    """Runs the script, coarser and coarser until it keeps to the limit, writes `<out>/<name>.xen`, `.glb`, `<name>_review.png` and `<name>_final.png`, and returns the report
    on the .glb as it came out (see `xen3d.review.review`). The final picture is 1200 x 900, at 24 samples or, with glass or inside boxes, 48; without a GPU that traces it is a reduced one, and a note says so.
    Files of an earlier build of that name are set aside as `.old` meanwhile; they stay so when this one fails."""
    from . import io, render as R, review as V
    from .checks import check
    from concurrent.futures import ThreadPoolExecutor
    start = time.perf_counter(); name = os.path.splitext(os.path.basename(script))[0]; out = out or os.path.dirname(os.path.abspath(script)); os.makedirs(out, exist_ok=True); notes = []; tol, k = 2e-4, 1.0; went = time.perf_counter(); s, said = _run(script, argv, tol, k, timeout); went = time.perf_counter() - went; slow = max(SLOW, key=SLOW.get, default=0)
    if went > 5 and slow: notes.append(f'note: the script takes {went:.0f} s a run, {SLOW[slow]:.0f} s of it in line {slow}: {linecache.getline(os.path.abspath(script), slow).strip()[:100]}')
    lim = max_tris or s.max_tris; lo, hi = s.bounds(); best = float(np.linalg.norm(hi - lo)) * 2e-4
    # Facets as fine as the object's size asks for, then as coarse as the limit does.
    n = _count(s)
    if not .6 < best / tol < 1.7:
        try:
            again = time.perf_counter(); t, words = _run(script, argv, best, k, timeout); again = time.perf_counter() - again; c = _count(t); tol = best
            if c != n: s, said, n, went = t, words, c, again  # what a run costs at this fineness
        except Error: pass  # what worked at first counts, not a facet size nobody asked for
    first, fine = n, s; had = []
    def was():  # problems of the first version, which no other may exceed
        if not had: had.append(_faults(fine, closed))
        return had[0]
    runs = [1 + (tol == best), time.perf_counter() - start]  # how often the script ran, and for how long in all: `timeout` holds for all runs together
    def step(x):
        left = timeout - runs[1]
        if left < .5: raise Error('the time was up')
        t = time.perf_counter(); runs[0] += 1
        try: return _run(script, argv, *_level(tol, x), left, (best / 2e-4, x), True)
        finally: runs[1] += time.perf_counter() - t
    if lim and n > lim: s, said, n, said_why = _fit(step, lim, s, said, n, went, lambda q: _faults(q, closed), was()); notes += said_why
    elif lim and went < 3 and n < .85 * lim:  # room left: finer where facets show most
        t, words, c = _fill(step, lim, s, said, n, went, lambda q: _faults(q, closed) <= was())
        if c > n: notes.append(f'note: made finer where facets showed most, as the limit has room: {c} instead of {n} triangles'); s, said, n = t, words, c
        first = n
    late = lim and runs[1] > timeout - 1
    if runs[1] > 15 or late: notes.append(f'note: the script ran {runs[0]} times, {runs[1]:.0f} s in all, to keep to the limit' + (f'; the {timeout:g} s for all runs were up before the best version was found, --timeout SECONDS allows more' if late else '') + ': what only measures or prints belongs into a script of its own')
    if lim and n > lim:  # who has them, and what no build can change
        tris = lambda q: {k: _m.facts(q.mesh(o))['tris'] for k, o in q.objects.items() if o.type == 'MESH' and not o.hide_render}; was, now = tris(fine), tris(s); top = sorted(now, key=now.get, reverse=True)[:4]; own = [k for k in now if now[k] == was.get(k)]; m = sum(now[k] for k in own)
        notes.append(f"note: {n} triangles are more than the limit of {lim}; most have " + ', '.join(f'{k} {now[k]}' for k in top) + (f"; {m} belong to parts that stay the same at every fineness ({', '.join(sorted(own, key=now.get, reverse=True)[:4])}): take `segments`, `grid` or `voxel` out of these lines, or make them smaller" if m > .4 * lim and not late else ''))
    bad = []
    if n != first:
        notes.append(f'made coarser to keep to the limit: {n} instead of {first} triangles (what has `segments` or `grid` of its own stays; what one part saves the others get back)')
        if n > lim: notes.append('note: coarser than this would spoil the round outlines, so it stops here: simplify or leave out what has most triangles')
        bad = _angular(s, fine, float(np.linalg.norm(hi - lo)))
    _m._DETAIL[:] = [2e-4, 1.0]; files = [os.path.join(out, name + e) for e in ('.xen', '.glb')]; s.save(files[0]); io.export(s, files[1]); t = Scene.open(files[1]); pic, fin = os.path.join(out, name + '_review.png'), os.path.join(out, name + '_final.png')
    seen = V._find(t, V.read_picture(ref), tuple(angle[:2]) if angle else None) if ref is not None else None
    if seen and angle is None and seen['likeness'] >= .65: angle = seen['angle']
    slow = final and (size is None or samples is None) and not _X.gpu_devices(); hard = final and _hard(s)
    if slow: notes.append(f"the final picture is a reduced one, {'x'.join(map(str, size or (800, 600)))} at {samples or 12} samples, for no GPU here can trace it: --size 1200x900 --spp 24 makes the full one in about 10 s")
    plain = 48 if hard else 24
    if final and not slow and ((size or (0, 0))[0] * (size or (0, 0))[1] > 1200 * 900 or (samples or 0) > plain):  # large ones cost more than all the rest: only of a finished model
        q = t.report(lim, closed=closed)
        if q.problems: size = samples = None; notes.append('note: the final picture is an ordinary one, 1200x900: the large one is made once the verdict is OK')
    size = size or ((800, 600) if slow else (1200, 900)); samples = samples or (12 if slow else 48 if hard else 24)
    main = view or (tuple(angle[:2]) if angle else 'left34'); shot = lambda: R.render(s, [main], size=size, samples=samples, path=fin)[0] if final else None
    full = lambda e: 'video memory' in str(e)
    def shoot():
        try: return shot()
        except Error as e:
            if not final or not full(e): raise
            notes.append('note: other programs hold the video memory, so the final picture is a reduced one from the CPU: build again for the full one'); return R.render(s, [main], size=(800, 600), samples=12, path=fin, device='cpu')[0]
    try: r = V.review(t, pic, ref=ref, angle=tuple(angle[:2]) if angle else None, seen=seen, max_tris=lim, closed=closed, first=shoot)
    except Error as e:
        if not full(e): raise
        r = t.report(lim, closed=closed); r['legend'] = []; pic = None; notes.append('note: other programs hold the video memory, so there is no review picture: the model is complete; `xen review` makes the picture later')
    if bad: r['warnings'] = [*r.warnings, 'corners show in the round outlines of ' + ', '.join(bad[:6]) + (f' and {len(bad) - 6} more' if len(bad) > 6 else '') + ', made coarser for the limit: save triangles elsewhere, or give these parts `segments` of their own']
    even = [w for w in r.warnings if ' sliver triangle' in w and _even_slivers(t.mesh(w.split(': ')[0]))]; r['warnings'] = [w for w in r.warnings if w not in even]
    notes += ['note: ' + w.split(':')[0] + ':' + w.split(':')[1] + ': each lies in an even face and does not show' for w in even]; r['said'] = said; r['notes'] = notes; r['files'] = [*files] + ([pic] if pic else []) + ([fin] if final and os.path.isfile(fin) else []); return r

def _even_slivers(mesh):
    "True if no needle triangle changes its shading from corner to corner: then none can be seen."
    P = np.asarray(mesh.verts, 'f8')[np.asarray(_X.mesh_array(mesh, 't.vertices')).reshape(-1, 3).astype(int)]; N = np.asarray(_X.mesh_array(mesh, 't.split_normals'), 'f8').reshape(-1, 3, 3)
    e = P[:, [1, 2, 0]] - P; l = np.linalg.norm(e, axis=2); thin = np.linalg.norm(np.cross(e[:, 0], e[:, 1]), axis=1) <= l.max(1) ** 2 * .0175
    import json; r = json.loads(_X.lint(mesh)); at = r['sliver_faces_at']  # the shortened list serves only when all are in it
    if len(at) == r['sliver_tris'] and len(at): thin = np.asarray(at)
    return bool(((N * N[:, [1, 2, 0]]).sum(2)[thin] > .9986).all())  # 3 degrees


def _look(s, i):
    "One close-up as `xen sheet --look` takes it: [NAME=]X,Y,Z X,Y,Z [DEGREES], eye and target."
    name, _, v = s.rpartition('='); w = v.split()
    try:
        eye, to = (tuple(float(x) for x in q.split(',')) for q in w[:2]); fov = float(w[2]) if len(w) > 2 else 40.0
        if len(w) > 3 or len(eye) != 3 or len(to) != 3 or not all(map(math.isfinite, eye + to)) or math.dist(eye, to) < 1e-9 or not 0 < fov < 170: raise ValueError
    except ValueError: raise Error(f"--look '{s}': write \"x,y,z x,y,z degrees\" (eye, target, angle of view), with \"name=\" before it if you like; repeat --look for more") from None
    return name.strip() or f'look{i + 1}', {'eye': eye, 'target': to, 'fov': fov}
def main(argv: list[str]) -> int:
    from .review import tell
    k: dict[str, Any] = {}; files = []; looks: list[str] = []; it = iter(argv); start = time.perf_counter()
    try:
        for a in it:
            if a == '--': k['argv'] = list(it); break
            name, _, v = a.partition('='); need = lambda: v if '=' in a else next(it)
            if name == '--ref': k['ref'] = need()
            elif name == '--angle': k['angle'] = tuple(float(x) for x in need().split(':')); k['angle'][1]
            elif name == '--view': k['view'] = need()
            elif name == '--look': looks += [q for q in need().split(';') if q.strip()]
            elif name == '--max-tris': k['max_tris'] = int(need())
            elif name in ('--out', '-o'): k['out'] = need()
            elif name == '--size': k['size'] = tuple(int(x) for x in need().split('x')); k['size'][1]
            elif name == '--spp': k['samples'] = int(need())
            elif name == '--timeout': k['timeout'] = float(need())
            elif name in ('--open', '--allow-open'): k['closed'] = False
            elif name == '--no-render': k['final'] = False
            elif a.startswith('-'): raise Error(f"no option '{a}'")
            else: files.append(a)
        looks = [_look(q, i) for i, q in enumerate(looks)]
        if len(files) != 1 or not files[0].endswith('.py'): raise Error('give one Python script')
        if not os.path.isfile(files[0]): raise Error(f"'{files[0]}': no such file")
    except (Error, StopIteration, ValueError, IndexError) as e: print(f"xen: {e if isinstance(e, Error) else 'an option lacks its value or has a wrong one'}; see `xen build --help`", file=sys.stderr); return 2
    try: r = build(files[0], **k)
    except Exception as e:
        import traceback; tb = e.__traceback__; own = os.path.abspath(files[0])
        l = [f for f in traceback.extract_tb(tb) if os.path.abspath(f.filename) == own]  # the script's own lines say it; Xen3D's do not help
        for f in l: print(f'{files[0]}:{f.lineno}: {f.line}', file=sys.stderr)
        if isinstance(e, SyntaxError): traceback.print_exception(e, limit=0)
        else:
            if not l or not isinstance(e, Error): traceback.print_exc()
            print(f'{type(e).__name__}: {e}', file=sys.stderr)
            for n in getattr(e, '__notes__', ()) if l and isinstance(e, Error) else (): print(n, file=sys.stderr)
        return 1
    if looks:  # the close-ups, side by side in one picture
        from . import render as R
        end = os.path.splitext(os.path.basename(files[0]))[0]; f = os.path.join(k.get('out') or os.path.dirname(os.path.abspath(files[0])), end); R.sheet(R.preview(Scene.open(f + '.glb'), [v for _, v in looks], size=(640, 640)), columns=min(len(looks), 3), path=f + '_look.png')
        r['files'].append(f + '_look.png'); r['notes'].append(f'close-ups in {end}_look.png, from the left: ' + ', '.join(n for n, _ in looks))
    if r['said'].strip(): print(r['said'].rstrip())
    print('OK: ready' if r and not r.warnings else 'OK, but read the warnings' if r else f"NOT OK: {len(r.problems)} problem{'s' if len(r.problems) > 1 else ''}"); tell(r); print('\n'.join(r['notes'])) if r['notes'] else None
    near = [os.path.relpath(f) if os.path.abspath(f).startswith(os.getcwd() + os.sep) else f for f in r['files']]
    print('look at', next((f for f in near if f.endswith('_review.png')), near[-1])); print('files:', ' '.join(near), f'({time.perf_counter() - start:.1f} s)'); return 0 if r else 1
