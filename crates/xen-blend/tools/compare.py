"""Compares facts from Blender (tools/facts.py) with facts from xen-blend (examples/blendfacts.rs). Every key Blender wrote must be there and agree within 1e-5
(relative above 1); corner normals within 2e-4, since Blender's come from 16-bit numbers and steep arc cosines. Run: python tools/compare.py blender/OUT xen/OUT [-v]"""
import json, os, sys, re, collections, numpy as np
sys.stdout.reconfigure(encoding='utf8')
def load(p):
    if not os.path.exists(p + ".json"): sys.exit("no facts: " + p)
    j = json.load(open(p + '.json', encoding='utf8')); return j['facts'], j['arrays'], np.memmap(p + '.bin', 'u1', 'r') if j['arrays'] and os.path.getsize(p + '.bin') else np.zeros(0, 'u1')
def same(a, b, tol=1e-5):
    if isinstance(a, list) or isinstance(b, list): return (a or []) == (b or []) or isinstance(a, list) and isinstance(b, list) and len(a) == len(b) and all(same(x, y, tol) for x, y in zip(a, b))
    if isinstance(a, str) and isinstance(b, str): return a.replace('\\', '/') == b.replace('\\', '/')  # Blender turns slashes into the system's.
    if isinstance(a, str) or isinstance(b, str) or a is None or b is None: return (a or None) == (b or None)
    return abs(a - b) <= tol * max(1, abs(a))
def main(p, q, verbose):
    (F, A, B), (G, C, D) = load(p), load(q); bad = collections.defaultdict(list); worst = collections.defaultdict(float); values = loose = total = 0
    for k, v in F.items():
        if k == 'load_seconds' or isinstance(v, str) and v.startswith('!'): continue
        values += len(v) if isinstance(v, list) else 1
        if k not in G: bad['missing'].append((k, v, None))
        elif k.endswith('.rest'):  # A roll of half a turn may have either sign.
            w = G[k]; d = abs(v[-1] - w[-1]) % 6.283185307179586
            if not same(v[:-1], w[:-1]) or min(d, 6.283185307179586 - d) > 1e-5: bad['differs'].append((k, v, w))
        elif not same(v, G[k]): bad['differs'].append((k, v, G[k]))
    for k, (o, n, t) in A.items():
        if k not in C: bad['missing array'].append((k, n, None)) if n else None; continue
        a = np.array(B[o:o + n]).view(t); r = np.array(D[C[k][0]:C[k][0] + C[k][1]]); values += len(a)
        if len(r) != n: bad['array length'].append((k, n, len(r))); continue
        b = r.view(t)
        if t == 'f4':
            a = a.astype('f8'); b = b.astype('f8'); e = np.abs(a - b) / np.maximum(1, np.abs(a)); m = float(np.nanmax(e)) if len(e) else 0.0; c = 'normals' if k.endswith('normals') else 'other'; worst[c] = max(worst[c], m)
            if c == 'normals': loose += int((e > 1e-5).sum()); total += len(e)
            if m > (2e-4 if c == 'normals' else 1e-5): bad['array values'].append((k, '%d of %d off by up to %.2g' % ((e > 1e-5).sum(), len(e), m), np.nonzero(e > 1e-5)[0][:3].tolist()))
        elif not np.array_equal(a, b): bad['array values'].append((k, '%d of %d differ' % ((a != b).sum(), len(a)), np.nonzero(a != b)[0][:3].tolist()))
    n = sum(map(len, bad.values())); print('%s: %d values, %d arrays, %d mismatches; worst error: %s (%d of %d normal components over 1e-5); load %.3f s against Blender %.3f s' % (p.replace('\\', '/').split('/')[-1], values, len(A), n, dict((k, '%.1e' % v) for k, v in worst.items()), loose, total, G['load_seconds'], F['load_seconds']))
    for c, l in bad.items():
        g = collections.OrderedDict()
        for x in l: g.setdefault(re.sub(r'\[[^\]]*\]|/[^/.]*|\d+', '*', x[0]), []).append(x)
        for kind, x in g.items(): print('  %s x%d: %s' % (c, len(x), kind)); [print('      ', str(y)[:300]) for y in x[:3 if verbose else 1]]
    return n
if __name__ == '__main__': sys.exit(1 if main(sys.argv[1], sys.argv[2], '-v' in sys.argv) else 0)
