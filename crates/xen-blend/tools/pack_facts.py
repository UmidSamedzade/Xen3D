"""Packs OUT.json and OUT.bin of facts.py into one test fixture. Run with Blender's Python: pack_facts.py OUT fixtures/x.facts.bin"""
import json, sys, numpy as np, zstandard
j = json.load(open(sys.argv[1] + '.json', encoding='utf8')); b = open(sys.argv[1] + '.bin', 'rb').read(); j['facts'].pop('load_seconds', None)
j['arrays'] = {k: {'f': np.frombuffer(b[o:o + n], 'f4').tolist()} if t == 'f4' else {'b': list(b[o:o + n])} for k, (o, n, t) in j['arrays'].items()}
open(sys.argv[2], 'wb').write(zstandard.compress(json.dumps(j, separators=(',', ':')).encode(), 19))
