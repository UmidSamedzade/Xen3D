"""Adds the operators of some modules to python/bpy/_operators.json: blender -b --factory-startup --python python/dev/dump_operators.py -- mball lattice ..."""
import bpy, json, os, sys
path = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'bpy', '_operators.json'); d = json.load(open(path))
for mod in sys.argv[sys.argv.index('--') + 1:]:
    for n in dir(getattr(bpy.ops, mod)):
        a = d[f'{mod}.{n}'] = {}
        for p in getattr(getattr(bpy.ops, mod), n).get_rna_type().properties:
            if p.identifier == 'rna_type': continue
            x = a[p.identifier] = {'type': p.type}
            if p.type == 'ENUM': x['items'] = [i.identifier for i in p.enum_items]; x['default'] = sorted(p.default_flag) if p.is_enum_flag else p.default
            elif p.type in ('INT', 'FLOAT', 'BOOLEAN'): x['default'] = list(p.default_array) if p.is_array else p.default
            elif p.type == 'STRING': x['default'] = p.default
json.dump(d, open(path, 'w', newline='\n'), separators=(',', ':'), sort_keys=True)
