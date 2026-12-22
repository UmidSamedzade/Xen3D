# Compares the two dumps: compare.py refdir xendir name... ; prints the largest difference and the mismatches by field.
import json, sys, math, collections

def walk(a, b, path, out, tol):
    if isinstance(a, bool) or isinstance(b, bool) or a is None or b is None or isinstance(a, str) or isinstance(b, str):
        if a != b: out.append((path, a, b))
    elif isinstance(a, (int, float)) and isinstance(b, (int, float)):
        d = abs(a - b)
        if d > tol * max(1.0, abs(a)): out.append((path, a, b))
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b): out.append((path + '#len', len(a), len(b))); return
        for i, (x, y) in enumerate(zip(a, b)): walk(x, y, f'{path}[{i}]', out, tol)
    elif isinstance(a, dict) and isinstance(b, dict):
        for k in a.keys() | b.keys():
            if k not in a or k not in b: out.append((path + '.' + k + '#missing', k in a, k in b))
            else: walk(a[k], b[k], f'{path}.{k}', out, tol)
    else: out.append((path, str(a)[:60], str(b)[:60]))

def keyed(items, key):
    return {key(x): x for x in items}

def normalise(d):
    for k in ('objects', 'meshes', 'armatures', 'materials', 'actions', 'lights', 'cameras'):
        d[k] = keyed(d[k], lambda x: x['name'])
    for a in d['armatures'].values(): a['bones'] = keyed(a['bones'], lambda b: b['name'])
    for o in d['objects'].values(): o['pose'] = keyed(o['pose'], lambda b: b['name'])
    for a in d['actions'].values(): a['curves'] = keyed(a['curves'], lambda c: f"{c['slot']}|{c['path']}|{c['index']}")
    for m in d['materials'].values():
        m['nodes'] = keyed(m['nodes'], lambda n: n['name'])
        m['links'] = sorted(m['links'])
    for m in d['meshes'].values():
        m['weights'] = [sorted([m['groups'][g], w] for g, w in v) for v in m['weights']]
        m['groups'] = m['groups']
        for c in m['colors']: c[3] = [round(x, 3) for x in c[3]]
    return d

def main():
    ref, xen, names = sys.argv[1], sys.argv[2], sys.argv[3:]
    verbose = '-v' in names
    names = [n for n in names if n != '-v']
    for n in names:
        a = json.load(open(f'{ref}/{n}.blender.json')); b = json.load(open(f'{xen}/{n}.xen.json'))
        if 'error' in a or 'error' in b:
            print(n, 'ERROR blender:', a.get('error', '-')[:80], '| xen:', b.get('error', '-')[:200]); continue
        ta, tb = a.pop('seconds'), b.pop('seconds')
        a, b = normalise(a), normalise(b)
        # Blender only reports the inputs that are enabled.
        for m, mm in a['materials'].items():
            for k, node in mm['nodes'].items():
                other = b['materials'].get(m, {}).get('nodes', {}).get(k)
                if other: other['inputs'] = {i: v for i, v in other['inputs'].items() if i in node['inputs']}
        out = []
        # Normals pass through Blender's 16-bit custom normal storage; image presence is environment.
        normals = []
        for name, m in a['meshes'].items():
            o = b['meshes'].get(name)
            if o and len(o['normals']) == len(m['normals']):
                p, q = m.pop('normals'), o.pop('normals')
                worst = max((max(abs(p[i+k]-q[i+k]) for k in range(3)) for i in range(0, len(p), 3)), default=0)
                bad = sum(1 for i in range(0, len(p), 3) if max(abs(p[i+k]-q[i+k]) for k in range(3)) > 2e-3)
                normals.append((name, round(worst, 5), bad, len(p)//3))
        walk(a, b, '', out, 1e-4)
        groups = collections.defaultdict(list)
        import re
        for p, x, y in out:
            groups[re.sub(r'\[\d+\]', '[]', re.sub(r'\.(meshes|objects|armatures|bones|actions|curves|materials|pose|nodes)\.(?:(?!\.)[^\[#])+', r'.\1.*', p))].append((p, x, y))
        worst_n = max((x[1] for x in normals), default=0); bad_n = sum(x[2] for x in normals)
        print(f"== {n}: {len(out)} differences; blender {ta:.3f}s xen {tb:.3f}s; normals max {worst_n} ({bad_n} corners > 2e-3)")
        for g, l in sorted(groups.items(), key=lambda kv: -len(kv[1]))[:25 if verbose else 8]:
            p, x, y = l[0]
            print(f'   {len(l):6d} {g}: e.g. {p} blender={str(x)[:70]} xen={str(y)[:70]}')

main()
