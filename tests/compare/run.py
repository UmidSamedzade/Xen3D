"""Runs the same Python cases in Blender 5.2.1 and in Xen3D and compares facts and pictures.

    python tests/compare/run.py [part[:case] ...] [--spp N] [--renderers CPU,GPU] [--fresh] [--shim DIR] [--timeout S]
    python tests/compare/run.py --table          the summary of the last results of every part

A part is a file in tests/compare/cases. Blender's answers are kept in out/compare and asked for again only when the part changes.
Statuses: pass, FAIL, not available (Xen3D says it does not support it: never counted as a pass), BLENDER? (the reference itself failed)."""
import argparse, hashlib, json, math, os, shutil, subprocess, sys, time
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE)); WORK = os.environ.get('COMPARE_WORK', os.path.join(ROOT, 'out', 'compare'))  # give each of two runs at once its own
BLENDER = os.environ.get('BLENDER', 'C:/Program Files/Blender Foundation/Blender 5.2/blender.exe')
sys.path.insert(0, HERE); import exr


def launch(part, xen, a, names):
    out = os.path.join(WORK, part, 'xen' if xen else 'blender'); os.makedirs(out, exist_ok=True); file = os.path.join(HERE, 'cases', part + '.py')
    env = dict(os.environ, COMPARE_OUT=out, COMPARE_SPP=str(a.spp), COMPARE_RENDERERS=a.renderers, PYTHONDONTWRITEBYTECODE='1', PYTHONIOENCODING='utf-8')
    if xen: env.update(XEN_COMPARE='1', PYTHONPATH=os.pathsep.join([a.shim, HERE])); cmd = [sys.executable, '-m', 'xen3d.runner', '--python-exit-code', '3', '-P', file]
    else: env['PYTHONPATH'] = HERE; cmd = [BLENDER, '-b', '--factory-startup', '--python-exit-code', '3', '--python-use-system-env', '--python', file]
    res = {}; todo = list(names); log = ''
    while True:  # a crash loses only the case it happened in
        try: p = subprocess.run(cmd + ['--'] + todo, env=env, capture_output=True, timeout=a.timeout); text = (p.stdout + b'\n' + p.stderr).decode('utf-8', 'replace'); code = p.returncode
        except subprocess.TimeoutExpired as e: text = ((e.stdout or b'') + b'\n' + (e.stderr or b'')).decode('utf-8', 'replace'); code = f'timeout after {a.timeout} s'
        log += text; begun = [l[7:].strip() for l in text.splitlines() if l.startswith('@BEGIN ')]
        for l in text.splitlines():
            if l.startswith('@CASE '): d = json.loads(l[6:]); res[d['case']] = d
        lost = [c for c in begun if c not in res]
        for c in lost: res[c] = {'case': c, 'facts': {}, 'error': {'type': 'Crash', 'text': f'exit {code}: ' + text.strip()[-700:], 'trace': ''}, 'seconds': 0}
        if not begun or not lost: break
        todo = [n for n in cases(part) if n not in res and (not names or n in names)]
        if not todo: break
    if not res: res['(start)'] = {'case': '(start)', 'facts': {}, 'error': {'type': 'Crash', 'text': log.strip()[-1200:], 'trace': ''}, 'seconds': 0}
    with open(os.path.join(out, 'log.txt'), 'w', encoding='utf-8') as f: f.write(log)
    return res


def cases(part):
    t = open(os.path.join(HERE, 'cases', part + '.py'), encoding='utf-8').read().splitlines()
    return [t[i + 1].split('def ')[1].split('(')[0] for i, l in enumerate(t) if l.strip() == '@K.case']


def reference(part, a, names):
    src = b''.join(open(f, 'rb').read() for f in (os.path.join(HERE, 'kit.py'), os.path.join(HERE, 'cases', part + '.py'))); key = hashlib.sha1(src + str(a.spp).encode()).hexdigest()
    path = os.path.join(WORK, part, 'blender.json'); old = json.load(open(path)) if os.path.exists(path) else {}
    if old.get('key') != key or a.fresh: old = {'key': key, 'cases': {}}
    need = [n for n in (names or cases(part)) if n not in old['cases']]
    if need: old['cases'].update(launch(part, False, a, need)); os.makedirs(os.path.dirname(path), exist_ok=True); json.dump(old, open(path, 'w'))
    return old['cases']


def number(x): return isinstance(x, (int, float)) and not isinstance(x, bool)
def off(a, b, rel):
    """Largest difference between two values, or a text saying why they cannot be compared."""
    if number(a) and number(b):
        if math.isnan(a) or math.isnan(b): return 0. if math.isnan(a) and math.isnan(b) else math.inf
        return abs(a - b) / (max(abs(a), abs(b), 1e-30) if rel else 1) if a != b else 0.
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b): return f'{len(a)} items, not {len(b)}'
        r = [off(x, y, False) for x, y in zip(a, b)]; t = next((x for x in r if isinstance(x, str)), None)
        if t or not r: return t or 0.
        flat = [abs(v) for v in np.ravel(np.array(a, dtype=object)).tolist() if number(v)]; return max(r) / (max(flat + [1e-30]) if rel else 1)
    if isinstance(a, dict) and isinstance(b, dict):
        if a.keys() != b.keys(): return f'keys differ: {sorted(set(a) ^ set(b))[:6]}'
        r = [off(a[k], b[k], rel) for k in a]; return next((x for x in r if isinstance(x, str)), max(r or [0.]))
    return 0. if a == b else f'{a!r:.80}, not {b!r:.80}'


def picture(ref, got, noise, png, tol, tiles=None):
    a, b, n = exr.read(ref), exr.read(got), exr.read(noise)
    if a.shape != b.shape: return {'ok': False, 'why': f'size {b.shape} not {a.shape}'}
    bad = ~np.isfinite(b).all(-1); b = np.where(np.isfinite(b), b, 0); mean = max(float(np.abs(a[..., :3]).mean()), 1e-6); d = np.abs(a - b)[..., :3].mean(-1)
    def block(x, s=8): h, w = x.shape[0] // s * s, x.shape[1] // s * s; return x[:h, :w].reshape(h // s, s, w // s, s, -1).mean((1, 3))
    lum = lambda x: x[..., :3].mean(-1); la, lb = lum(a), lum(b); near = np.max([np.roll(la, (i, j), (0, 1)) for i in (-1, 0, 1) for j in (-1, 0, 1)], 0)
    r = {'mre': float(d.mean() / mean), 'noise': float(np.abs(a - n)[..., :3].mean() / mean), 'block': float(np.abs(block(a) - block(b))[..., :3].mean() / mean), 'p95': float(np.percentile(d, 95) / mean), 'mean_ratio': float(lb.mean() / max(la.mean(), 1e-9)),
         'alpha': float(np.abs(a[..., 3] - b[..., 3]).mean()), 'bad': int(bad.sum()), 'black': int(((lb <= 0) & (la > .1 * mean)).sum()), 'fireflies': int((lb > 4 * near + 2 * mean).sum()), 'black_ref': int(((lum(n) <= 0) & (la > .1 * mean)).sum())}
    # The error of a picture cannot be under the noise of the reference: two of its seeds say how large that is.
    r['ok'] = r['mre'] <= max(tol, 1.5 * r['noise']) and r['block'] <= tol and r['alpha'] <= .01 and not (r['bad'] or r['black'] > 10 + 2 * r['black_ref'] or r['fireflies'] > 3)
    if tiles:
        cols, rows, names = tiles; w, h = a.shape[1] // cols, a.shape[0] // rows; bad_tiles = {}
        for i, name in enumerate(names):
            c = (slice(i // cols * h + 1, (i // cols + 1) * h - 1), slice(i % cols * w + 1, (i % cols + 1) * w - 1)); p, q, z = a[c][..., :3], b[c][..., :3], n[c][..., :3]; m = max(float(np.abs(p).mean()), 1e-3); e, f = float(np.abs(p - q).mean() / m), float(np.abs(p - z).mean() / m)
            if e > max(tol, 1.5 * f): bad_tiles[name] = [round(e, 4), [round(float(x), 4) for x in p.mean((0, 1))], [round(float(x), 4) for x in q.mean((0, 1))]]
        r['tiles'] = bad_tiles; r['ok'] = not bad_tiles and not r['bad']
    from PIL import Image
    show = lambda x: (np.clip(np.where(x <= .0031308, x * 12.92, 1.055 * np.maximum(x, 1e-9) ** (1 / 2.4) - .055), 0, 1) * 255 + .5).astype(np.uint8); e = np.repeat(np.clip(d / mean * 5, 0, 1)[..., None], 3, -1)
    im = Image.fromarray(np.hstack([show(a[..., :3]), show(b[..., :3]), (e * 255).astype(np.uint8)])); im.save(png); r['png'] = os.path.relpath(png, ROOT).replace('\\', '/'); return r


def missing(e): t = e['text'].lower(); return e['type'] in ('ModuleNotFoundError', 'NotImplementedError') or 'not supported by xen3d' in t or 'not implemented' in t or 'does not implement' in t
def short(v): return f'{v:.6g}' if isinstance(v, float) else str(v)[:70]
def judge(part, case, ref, got):
    """(status, facts passed, facts judged, notes)"""
    if not ref: return 'BLENDER?', 0, 0, ['no reference']
    if ref['error']: return 'BLENDER?', 0, 0, [ref['error']['type'] + ': ' + ref['error']['text'][-300:]]
    if not got: return 'not available', 0, 0, ['did not run']
    notes = []; good = total = na = 0
    if got['error']:
        if missing(got['error']): return 'not available', 0, 0, [got['error']['text'][-300:]]
        notes.append(got['error']['type'] + ': ' + got['error']['text'][-500:])
    for k, r in ref['facts'].items():
        x = got['facts'].get(k); kind = r['kind']
        if kind == 'known' and (r['v'] != r['want'] and not (isinstance(d := off(r['v'], r['want'], True), float) and d <= r['tol'])): notes.append(f'{k}: Blender itself gives {short(r["v"])}, not {short(r["want"])}')
        if kind == 'info': continue
        if x is None: total += 1; notes.append(f'{k}: missing'); continue
        if kind == 'image':
            for tag, s in x['v'].items():
                if not isinstance(s, dict): continue
                if 'error' in s:
                    if missing({'type': '', 'text': s['error']}): na += 1; notes.append(f'{k} {tag}: not available: {s["error"][-160:]}')
                    else: total += 1; notes.append(f'{k} {tag}: {s["error"][-300:]}')
                    continue
                total += 1; m = picture(r['v']['ref0']['file'], s['file'], r['v']['ref1']['file'], os.path.join(WORK, part, f'{case}.{k[6:]}.{tag}.png'), r['tol'], r.get('tiles')) if os.path.exists(s['file']) else {'ok': False, 'why': 'no file was written'}
                good += m['ok']; x.setdefault('compare', {})[tag] = m; m['seconds'] = s['seconds']; m['blender_seconds'] = r['v']['ref0']['seconds']
                if not m['ok']: notes.append(f'{k} {tag}: ' + (m.get('why') or ' '.join(f'{q}={m[q]:.4g}' for q in ('mre', 'noise', 'block', 'p95', 'mean_ratio', 'alpha', 'bad', 'black', 'black_ref', 'fireflies')) + ''.join(f'\n  tile {n}: error {e[0]}, mean {e[1]}, got {e[2]}' for n, e in m.get('tiles', {}).items())))
            continue
        total += 1; d = off(r['v'], r['want'], True) if kind == 'known' else 0; want = r['want'] if kind == 'known' and isinstance(d, float) and d <= r['tol'] else r['v']  # where Blender misses the known answer, matching Blender is what counts
        if kind in ('min', 'max'): ok = number(x['v']) and (x['v'] >= want - abs(want) * r['tol'] if kind == 'min' else x['v'] <= want + abs(want) * r['tol']); d = 'worse'
        else: d = off(x['v'], want, kind != 'abs'); ok = isinstance(d, float) and d <= r['tol']
        good += ok
        if not ok: notes.append(f'{k}: {short(x["v"])}, not {short(want)} ({d if isinstance(d, str) else f"off by {d:.2g}, {r["tol"]:.2g} allowed"})')
    bad = good < total or bool(got['error']); return ('FAIL' if bad else 'not available' if na and not total else 'pass' if not na else 'partly'), good, total, notes


def table():
    rows = []
    for part in sorted(os.listdir(WORK)):
        p = os.path.join(WORK, part, 'result.json')
        if os.path.exists(p): rows += [(part, c, *v) for c, v in json.load(open(p, encoding='utf-8')).items()]
    count = {}
    for part, c, st, good, total, notes, tb, tx in rows: count[st] = count.get(st, 0) + 1; print(f'{part:10} {c:26} {st:14} {good:3}/{total:<3} blender {tb:7.2f} s  xen {tx:7.2f} s')
    print(', '.join(f'{v} {k}' for k, v in count.items()))


def main():
    p = argparse.ArgumentParser(); p.add_argument('parts', nargs='*'); p.add_argument('--spp', type=int, default=1024); p.add_argument('--renderers', default='CPU,GPU'); p.add_argument('--fresh', action='store_true')
    p.add_argument('--shim', default=os.environ.get('XEN_SHIM', os.path.join(ROOT, 'python'))); p.add_argument('--timeout', type=float, default=1200); p.add_argument('--table', action='store_true'); a = p.parse_args()
    if a.table: return table()
    # A copy, so that a running test never locks the module somebody is rebuilding.
    # While the shim is being rebuilt its Python and native halves may not match: then the last copy that worked is used, and said so.
    os.makedirs(WORK, exist_ok=True); new = os.path.join(WORK, f'_shim_{time.time():.0f}'); shutil.copytree(a.shim, new, ignore=shutil.ignore_patterns('__pycache__', 'tests', 'dev')); mark = os.path.join(WORK, '_shim.txt')
    t = subprocess.run([sys.executable, os.path.join(HERE, 'smoke.py')], env=dict(os.environ, PYTHONPATH=new, PYTHONDONTWRITEBYTECODE='1'), capture_output=True, text=True)
    if t.returncode == 0: open(mark, 'w').write(new)
    else: print('THE CURRENT SHIM FAILS ITS SMOKE TEST; ' + ('testing the last one that passed' if os.path.exists(mark) else sys.exit('nothing to test: ' + t.stderr[-600:])) + ':\n  ' + t.stderr.strip()[-400:])
    a.shim = open(mark).read()
    for d in os.listdir(WORK):
        if d.startswith('_shim_') and os.path.join(WORK, d) != a.shim and time.time() - os.path.getmtime(os.path.join(WORK, d)) > 7200: shutil.rmtree(os.path.join(WORK, d), ignore_errors=True)
    bad = False
    for q in a.parts or [f[:-3] for f in sorted(os.listdir(os.path.join(HERE, 'cases'))) if f.endswith('.py')]:
        part, _, one = q.partition(':'); names = one.split(',') if one else []
        ref = reference(part, a, names); got = launch(part, True, a, names); path = os.path.join(WORK, part, 'result.json'); res = json.load(open(path, encoding='utf-8')) if os.path.exists(path) else {}
        res = {k: v for k, v in res.items() if k in cases(part)}
        for c in names or cases(part):
            st, good, total, notes = judge(part, c, ref.get(c), got.get(c) or got.get('(start)')); bad |= st == 'FAIL'; res[c] = [st, good, total, notes, (ref.get(c) or {}).get('seconds', 0), (got.get(c) or {}).get('seconds', 0)]
            print(f'{part}:{c:26} {st:14} {good}/{total}  blender {res[c][4]:.2f} s, xen {res[c][5]:.2f} s'); [print('    ' + n.replace('\n', '\n      ')) for n in notes[:14]]
        json.dump(res, open(path, 'w', encoding='utf-8')); json.dump(got, open(os.path.join(WORK, part, 'xen.json'), 'w'))
    sys.exit(bad)


if __name__ == '__main__': sys.stdout.reconfigure(errors='replace'); main()
