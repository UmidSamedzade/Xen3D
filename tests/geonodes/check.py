"""python check.py blender.json xen.json [filter] [-l lines] : how many trees agree, and what differs in the others, by node."""
import sys, json, math, collections
a = json.load(open(sys.argv[1])); b = json.load(open(sys.argv[2])); only = next((x for x in sys.argv[3:] if not x.startswith('-') and not x.isdigit()), None); lines = int(sys.argv[sys.argv.index('-l') + 1]) if '-l' in sys.argv else 1
TOL = 2e-4


def near(x, y, tol=TOL):
    if isinstance(x, str) or isinstance(y, str): return x == y
    if x == y: return True
    try: return abs(x - y) <= tol * max(1.0, abs(x), abs(y)) or (math.isnan(x) and math.isnan(y))
    except TypeError: return False
def values(p, q, kind):
    if len(p) != len(q): return f'{len(p)} values, here {len(q)}'
    bad = 0; first = None
    for i, (x, y) in enumerate(zip(p, q)):
        u, v = (x if isinstance(x, list) else [x]), (y if isinstance(y, list) else [y]); ok = len(u) == len(v) and all(near(s, t) for s, t in zip(u, v))
        if not ok and kind == 'QUATERNION': ok = all(near(s, -t) for s, t in zip(u, v))
        if not ok: bad += 1; first = first or f'[{i}] {x} here {y}'
    return f'{bad}/{len(p)} differ {first}' if bad else None
def compare(p, q, at=''):
    if 'error' in q and 'error' not in p: return ['error ' + q['error']]
    if 'error' in p: return ['Blender: ' + p['error']]
    o = []
    for k in sorted(set(p) | set(q)):
        if k not in q or k not in p: o.append(f'{at}{k} only {"here" if k in q else "in Blender"}'); continue
        x, y = p[k], q[k]
        if not isinstance(x, dict):
            if x != y: o.append(f'{at}{k}: {x} here {y}')
            continue
        if 'attributes' not in x: o += compare(x, y, f'{at}{k}: '); continue  # several results in one case
        for s in x:
            if s == 'attributes': continue
            if s == 'references':
                if len(x[s]) != len(y[s]): o.append(f'{at}{len(x[s])} references, here {len(y[s])}'); continue
                for i, (u, v) in enumerate(zip(x[s], y[s])):
                    if isinstance(u, dict) and isinstance(v, dict): o += compare(u, v, f'{at}ref{i}.')
                    elif u != v: o.append(f'{at}ref{i}: {str(u)[:50]} here {str(v)[:50]}')
            elif '-m' in sys.argv and s == 'materials': pass
            elif x[s] != y.get(s): o.append(f'{at}{k}.{s}: {len(x[s])} {str(x[s])[:90]} here {len(y[s])} {str(y[s])[:90]}')
        u, v = x['attributes'], y['attributes']
        for n in sorted(set(u) | set(v)):
            if n not in v or n not in u: o.append(f'{at}{k} attribute {n!r} only {"here" if n in v else "in Blender"}'); continue
            if u[n][:2] != v[n][:2]: o.append(f'{at}{k} attribute {n!r}: {u[n][:2]} here {v[n][:2]}'); continue
            d = values(u[n][2], v[n][2], u[n][1])
            if d: o.append(f'{at}{k}.{n}: {d}')
    return o


def reorder(p, q):
    """`q` with its elements in the order `p` has them, where the two are the same mesh numbered differently; else None."""
    import numpy as np; m, n = p.get('mesh'), q.get('mesh')
    if not m or not n: return None
    a, b = (np.array(x['attributes']['position'][2], float).reshape(-1, 3) for x in (m, n))
    if len(a) != len(b) or not len(a) or len(a) > 4000 or len(m['faces']) != len(n['faces']) or len(m['edges']) != len(n['edges']): return None
    to = {}; free = {}
    for i, v in enumerate(b):
        d = np.abs(a - v).max(1); l = [int(j) for j in np.nonzero(d < 3e-4)[0] if j not in free]
        if not l: return None
        free[l[0]] = i; to[i] = l[0]
    face = {}; corner = {}; at = 0; where = {}
    for i, f in enumerate(m['faces']): where.setdefault(frozenset(f), []).append((i, at)); at += len(f)
    at = 0
    for i, f in enumerate(n['faces']):
        g = [to[v] for v in f]; l = where.get(frozenset(g))
        if not l: return None
        j, start = l.pop(0); h = m['faces'][j]
        if len(h) != len(g): return None
        k = h.index(g[0])
        if [h[(k + x) % len(h)] for x in range(len(h))] != g: return None
        face[j] = i
        for x in range(len(h)): corner[start + (k + x) % len(h)] = at + x
        at += len(f)
    edge = {}; where = {frozenset(e): i for i, e in enumerate(m['edges'])}
    for i, e in enumerate(n['edges']):
        j = where.get(frozenset(to[v] for v in e))
        if j is None: return None
        edge[j] = i
    by = {'POINT': free, 'FACE': face, 'CORNER': corner, 'EDGE': edge}; o = {**n, 'faces': m['faces'], 'edges': m['edges'], 'attributes': {}}
    for k, (d, t, v) in n['attributes'].items():
        if len(by[d]) != len(v): return None
        o['attributes'][k] = [d, t, [v[by[d][i]] for i in range(len(v))]]
    return {**q, 'mesh': o}


turned = 0; good = collections.Counter(); all_ = collections.Counter(); bad = {}
for k, p in a.items():
    node = json.loads(k)[0] if k[0] == '[' else k.split(' ')[0]
    if only and not any(o in node for o in only.split(',')) or k not in b: continue
    all_[node] += 1; d = compare(p, b[k])
    if d and 'mesh' in p and 'mesh' in b[k]:
        r = reorder(p, b[k])
        if r and not compare(p, r): d = []; turned += 1
        elif r: d = ['(other order) ' + x for x in compare(p, r)]
    if d: bad.setdefault(node, []).append((k, d))
    else: good[node] += 1
for n, l in bad.items():
    if lines:
        print(f'{n}: {good[n]}/{all_[n]}')
        for k, d in l[:lines]: print('   ', k[len(n) + 4:][:150] if k[0] == '[' else k, '|', ' ; '.join(d[:3])[:330])
print(f'{sum(good.values())} of {sum(all_.values())} trees agree ({turned} of them with elements in another order); {sum(1 for n in all_ if good[n] == all_[n])} of {len(all_)} nodes in full')
