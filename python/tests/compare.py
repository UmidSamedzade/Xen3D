"""Runs cases under Blender and under Xen3D and compares what they print.

A case prints facts with `fact(name, value)`: numbers, strings, lists. Usage: python python/tests/compare.py [case ...] [--keep]
Set BLENDER to the executable if it is not in the usual place."""
import json, math, os, subprocess, sys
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


def run(case, blender):
    out = os.path.join(os.path.dirname(ROOT), 'out', 'cases', 'blender' if blender else 'xen').replace('\\', '/'); os.makedirs(out, exist_ok=True)
    path = os.path.join(out, os.path.basename(case))
    with open(path, 'w', encoding='utf-8') as f: f.write(PRELUDE + open(case, encoding='utf-8').read())
    env = dict(os.environ, XEN_CASE_OUT=out)
    if blender: cmd = [BLENDER, '-b', '--factory-startup', '--python-exit-code', '3', '--python', path]
    else: cmd = [sys.executable, path]; env['PYTHONPATH'] = ROOT
    p = subprocess.run(cmd, env=env, capture_output=True, text=True, encoding='utf-8', errors='replace')
    facts = dict(json.loads(l[3:]) for l in p.stdout.splitlines() if l.startswith('@F '))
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


def compare(case, tol=2e-5):
    cache = os.path.join(HERE, 'expected', os.path.basename(case)[:-3] + '.json')
    src = open(case, encoding='utf-8').read(); import hashlib; key = hashlib.sha1((PRELUDE + src).encode()).hexdigest()
    want = json.load(open(cache)) if os.path.exists(cache) else {}
    if want.get('key') != key:
        want = {'key': key, 'facts': run(case, True)}
        if '__exit__' in want['facts']: return 1, 1
        os.makedirs(os.path.dirname(cache), exist_ok=True); json.dump(want, open(cache, 'w'), separators=(',', ':'))
    want, got = want['facts'], run(case, False); bad = 0
    for k in {**want, **got}:
        if k not in got or k not in want: d = 'missing in ' + ('Xen3D' if k not in got else 'Blender')
        else: d = differ(want[k], got[k], 1e-3 if k.endswith('~') else tol)
        if d: bad += 1; print(f'  {k}: {d}' if bad < 60 else '', end='\n' if bad < 60 else '')
    print(f'{os.path.basename(case)}: {len(want) - bad}/{len(want)} facts agree')
    return bad, len(want)


if __name__ == '__main__':
    names = [a for a in sys.argv[1:] if not a.startswith('-')]
    cases = sorted(os.listdir(os.path.join(HERE, 'cases'))) if not names else [n if n.endswith('.py') else n + '.py' for n in names]
    r = [compare(os.path.join(HERE, 'cases', c)) for c in cases if c.endswith('.py')]
    print(f'{sum(x[1] - x[0] for x in r)}/{sum(x[1] for x in r)} facts agree in {len(r)} cases'); sys.exit(any(x[0] for x in r))
