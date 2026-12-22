"""Adds the arguments of operator groups the table lacks, read from a running Blender:
blender -b --factory-startup --python tools/dump_operators_extra.py"""
import bpy, json, os
path = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'python', 'bpy', '_operators.json')
table = json.load(open(path))
def one(p):
    d = {'type': p.type}
    if p.type == 'ENUM':
        d['items'] = [i.identifier for i in p.enum_items]; d['default'] = sorted(p.default_flag) if p.is_enum_flag else p.default
    elif p.type in ('BOOLEAN', 'INT', 'FLOAT'): d['default'] = list(p.default_array) if p.array_length else p.default
    elif p.type == 'STRING': d['default'] = p.default
    return d
for group in ('collection', 'scene', 'material', 'node', 'text', 'font', 'world', 'preferences', 'palette', 'brush', 'constraint'):
    for name in dir(getattr(bpy.ops, group)):
        rna = getattr(getattr(bpy.ops, group), name).get_rna_type()
        table.setdefault(f'{group}.{name}', {p.identifier: one(p) for p in rna.properties if p.identifier != 'rna_type'})
with open(path, 'w', newline='\n') as f: json.dump(table, f, separators=(',', ':'), sort_keys=True)
print(len(table))
