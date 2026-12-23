"""Runs cases under Blender and under Xen3D and compares what they print.

A case prints facts with `fact(name, value)`: numbers, strings, lists. Usage: python python/tests/compare.py [case ...] [--accept]
known_differences.json names the facts that are known to differ: they count as differing, but only others make the run fail. `--accept` writes it anew.
Set BLENDER to the executable if it is not in the usual place."""
import json, lzma, math, os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
BLENDER = os.environ.get('BLENDER', 'C:/Program Files/Blender Foundation/Blender 5.2/blender.exe')
PRELUDE = '''
import json as _j, sys as _s, os as _o
def _plain(v):
    if isinstance(v, (str, bool, int, float)) or v is None: return v
    if isinstance(v, dict): return {str(k): _plain(x) for k, x in v.items()}
    if isinstance(v, (set, frozenset)): return sorted(_plain(x) for x in v)
    if hasattr(v, 'tolist'): return v.tolist()
    if hasattr(v, 'item') and not hasattr(v, '__len__'): return v.item()
    try: return [_plain(x) for x in v]
    except TypeError: return repr(v)
def fact(name, value): _s.stdout.write('\\n@F ' + _j.dumps([name, _plain(value)]) + '\\n'); _s.stdout.flush()
def attempt(name, f):
    try: v = f()
    except Exception as e: v = 'raises ' + type(e).__name__
    fact(name, v)
OUT = _o.environ['XEN_CASE_OUT']
'''


def source(case):
    """The text of a case; one that starts with `# kit: x` gets python/tests/x.py put before it."""
    s = open(case, encoding='utf-8').read(); return open(os.path.join(HERE, s[7:].split('\n')[0].strip() + '.py'), encoding='utf-8').read() + s if s.startswith('# kit: ') else s


def run(case, blender):
    out = os.path.join(os.path.dirname(ROOT), 'out', 'cases', 'blender' if blender else 'xen').replace('\\', '/'); os.makedirs(out, exist_ok=True)
    path = os.path.join(out, os.path.basename(case))
    with open(path, 'w', encoding='utf-8') as f: f.write(PRELUDE + source(case))
    env = dict(os.environ, XEN_CASE_OUT=out)
    if blender: cmd = [BLENDER, '-b', '--factory-startup', '--python-exit-code', '3', '--python', path]
    else: cmd = [sys.executable, path]; env['PYTHONPATH'] = ROOT
    p = subprocess.run(cmd, env=env, capture_output=True, text=True, encoding='utf-8', errors='replace')
    facts = dict(json.loads(l[3:]) for l in p.stdout.splitlines() if l.startswith('@F '))
    if not blender and SHOW > 99: json.dump(facts, open(path[:-3] + '.json', 'w'))
    if p.returncode: facts['__exit__'] = p.returncode; print(f"--- {'blender' if blender else 'xen'} failed:\n" + (p.stderr[-3000:] or p.stdout[-3000:]))
    return facts


def differ(a, b, tol, path=''):
    if isinstance(a, bool) or isinstance(b, bool) or a is None or b is None or isinstance(a, str) or isinstance(b, str): return None if a == b else f'{path}: {a!r} != {b!r}'
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if a == b or (math.isnan(a) and math.isnan(b)) or abs(a - b) <= tol * max(1.0, abs(a), abs(b)): return None
        return f'{path}: {a!r} != {b!r}'
    if isinstance(a, dict) and isinstance(b, dict):
        if a.keys() != b.keys(): return f'{path}: keys {sorted(a)} != {sorted(b)}'
        return next((d for k in a if (d := differ(a[k], b[k], tol, f'{path}.{k}'))), None)
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b): return f'{path}: {len(a)} items != {len(b)}: {str(a)[:90]} != {str(b)[:90]}'
        return next((d for i, (x, y) in enumerate(zip(a, b)) if (d := differ(x, y, tol, f'{path}[{i}]'))), None)
    return f'{path}: {a!r} != {b!r}'


def meshes(a, b, tol):
    """Two meshes given as {v, e, f, s}: the same shape, topology and selection, whatever the order of the elements. Facts named `...#` are compared so."""
    if not (isinstance(a, dict) and isinstance(b, dict) and 'v' in a and 'v' in b): return differ(a, b, tol)
    if a.get('r') != b.get('r'): return f"returned {a.get('r')} != {b.get('r')}"
    n = [len(x[k]) for x in (a, b) for k in 'vef']
    if n[:3] != n[3:]: return f'vertices, edges, faces {n[:3]} != {n[3:]}'
    import numpy as np
    pa, pb = (np.array(x['v'], 'f8').reshape(-1, 3) for x in (a, b)); size = max(1.0, float(np.abs(pa).max(initial=0))); P = np.concatenate([pa, pb]); c = list(range(len(P)))
    def root(i):
        while c[i] != i: c[i] = c[c[i]]; i = c[i]
        return i
    for i in range(len(P)):
        for j in np.flatnonzero(np.abs(P[i + 1:] - P[i]).max(1) <= tol * size): c[root(int(j) + i + 1)] = root(i)
    c = [root(i) for i in range(len(P))]; k = len(pa); from collections import Counter
    if Counter(c[:k]) != Counter(c[k:]): bad = [i for i in range(k) if Counter(c[:k])[c[i]] != Counter(c[k:]).get(c[i], 0)]; far = np.abs(pb - pa[bad[0]]).max(1).min() if bad else 0; return f'{len(bad)} of {k} vertices lie elsewhere, the first ({bad[0]}) by {far:.3g}' if bad else 'vertices lie elsewhere'
    def turn(l): i = min(range(len(l)), key=lambda i: l[i:] + l[:i]); return tuple(l[i:] + l[:i])
    col = [c[:k], c[k:]]
    for _ in range(3):  # vertices in one place are told apart by what surrounds them
        for m, x in enumerate((a, b)):
            near = [[] for _ in range(k)]
            for e in x['e']: near[e[0]].append((0, col[m][e[1]])); near[e[1]].append((0, col[m][e[0]]))
            for f in x['f']: t = turn([col[m][v] for v in f]); [near[v].append((1, hash(t))) for v in f]
            col[m] = [hash((col[m][i], tuple(sorted(near[i])))) for i in range(k)]
    first = {'e': lambda m, e: tuple(sorted(c[m * k + v] for v in e)), 'f': lambda m, f: turn([c[m * k + v] for v in f])}; deep = {'e': lambda m, e: tuple(sorted(col[m][v] for v in e)), 'f': lambda m, f: turn([col[m][v] for v in f])}
    for w in 'ef':
        for g, t in ((lambda m, x: tuple(sorted(c[m * k + v] for v in x)), {'e': 'edges join other vertices', 'f': 'faces join other vertices'}[w]), (first[w], 'faces wind the other way'), (deep[w], {'e': 'edges', 'f': 'faces'}[w] + ' are connected otherwise')):
            x, y = (Counter(g(m, q) for q in z[w]) for m, z in enumerate((a, b)))
            if x != y: return f'{sum((x - y).values())} of {len(a[w])} {t}: ' + str([z for z in a[w] if x[g(0, z)] != y.get(g(0, z), 0)][:3]) + ' != ' + str([z for z in b[w] if x.get(g(1, z), 0) != y[g(1, z)]][:3])
    if 's' in a:
        for i, w in enumerate('vef'):
            g = (lambda m, q: col[m][q]) if w == 'v' else (lambda m, q: deep[w](m, (a, b)[m][w][q])); x, y = (Counter(g(m, q) for q in z['s'][i]) for m, z in enumerate((a, b)))
            if x != y: return f"selected {('vertices', 'edges', 'faces')[i]} differ: {a['s'][i][:12]} != {b['s'][i][:12]}"
    return None


KNOWN = os.path.join(HERE, 'known_differences.json'); known = json.load(open(KNOWN)) if os.path.exists(KNOWN) else {}
SHOW = int(os.environ.get('XEN_SHOW', 60))  # how many differences to print
def compare(case, tol=2e-5):
    cache = os.path.join(HERE, 'expected', os.path.basename(case)[:-3] + '.json')
    src = source(case); import hashlib; key = hashlib.sha1((PRELUDE + src).encode()).hexdigest()
    want = json.load(open(cache)) if os.path.exists(cache) else json.loads(lzma.open(cache + '.xz').read()) if os.path.exists(cache + '.xz') else {}
    if want.get('key') != key:
        want = {'key': key, 'facts': run(case, True)}
        if '__exit__' in want['facts']: return 1, 1, 1
        os.makedirs(os.path.dirname(cache), exist_ok=True); t = json.dumps(want, separators=(',', ':')); [os.path.exists(cache + e) and os.remove(cache + e) for e in ('', '.xz')]
        if len(t) > 150000: lzma.open(cache + '.xz', 'w', preset=9).write(t.encode())
        else: open(cache, 'w').write(t)
    want, got = want['facts'], run(case, False); bad = 0; name = os.path.basename(case)[:-3]; old = set(known.get(name, ())); now = []
    for k in {**want, **got}:
        if k not in got or k not in want: d = 'missing in ' + ('Xen3D' if k not in got else 'Blender')
        else: d = meshes(want[k], got[k], 1e-4 if k.endswith('~#') else tol) if k.endswith('#') else differ(want[k], got[k], 1e-3 if k.endswith('~') else tol)
        if d: bad += 1; now.append(k); print(f"  {'' if k in old else 'NEW '}{k}: {d}" if bad < SHOW else '', end='\n' if bad < SHOW else '')
    print(f'{os.path.basename(case)}: {len(want) - bad}/{len(want)} facts agree' + (f', {len(old & set(now))} differ as known, {len(set(now) - old)} new' if now else ''))
    if '--accept' in sys.argv: known.pop(name, 0); now and known.update({name: now})
    return bad, len(want), len(set(now) - old)


if __name__ == '__main__':
    names = [a for a in sys.argv[1:] if not a.startswith('-')]
    cases = sorted(os.listdir(os.path.join(HERE, 'cases'))) if not names else [n if n.endswith('.py') else n + '.py' for n in names]
    r = [compare(os.path.join(HERE, 'cases', c)) for c in cases if c.endswith('.py')]
    print(f'{sum(x[1] - x[0] for x in r)}/{sum(x[1] for x in r)} facts agree in {len(r)} cases'); '--accept' in sys.argv and open(KNOWN, 'w', newline='\n').write(json.dumps(known, indent=0, sort_keys=True) + '\n'); sys.exit(any(x[2] for x in r))
