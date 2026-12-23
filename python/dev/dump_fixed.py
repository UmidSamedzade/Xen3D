"""Run in Blender: writes the properties that cannot be animated, by type, to bpy/_fixed.json."""
import bpy, json, os
out = {}
for n in dir(bpy.types):
    c = getattr(bpy.types, n); r = getattr(c, 'bl_rna', None)
    if r is None or n.isupper() or '_OT_' in n or '_PT_' in n or '_MT_' in n or '_HT_' in n or '_UL_' in n: continue
    base = {p.identifier for p in r.base.properties} if r.base else set()
    l = [p.identifier for p in r.properties if p.identifier not in base and not p.is_readonly and not p.is_animatable and p.type not in ('POINTER', 'COLLECTION')]
    if l: out[n] = l
with open(os.path.join(os.path.dirname(__file__), '..', 'bpy', '_fixed.json'), 'w', newline='\n') as f: f.write('{' + ',\n'.join(f'{json.dumps(k)}: {json.dumps(v, separators=(",", ":"))}' for k, v in sorted(out.items())) + '}\n')
