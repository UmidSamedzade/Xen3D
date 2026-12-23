"""Run in Blender: writes the arguments of the physics operators for python/bpy/_operators_sim.json. blender -b --factory-startup --python dump_sim_ops.py -- out.json"""
import bpy, json, sys
out = {}
for g in ('rigidbody', 'ptcache', 'fluid', 'cloth', 'dpaint', 'boid', 'particle'):
    for n in dir(getattr(bpy.ops, g)):
        a = {}
        for p in getattr(getattr(bpy.ops, g), n).get_rna_type().properties:
            if p.identifier == 'rna_type': continue
            d = a[p.identifier] = {'type': p.type}
            if p.type == 'ENUM': d['default'] = sorted(p.default_flag) if p.is_enum_flag else p.default; d['items'] = [i.identifier for i in p.enum_items]
            elif p.type in ('INT', 'FLOAT', 'BOOLEAN'): d['default'] = list(p.default_array) if getattr(p, 'is_array', False) else p.default
            elif p.type == 'STRING': d['default'] = p.default
        out[f'{g}.{n}'] = a
json.dump(out, open(sys.argv[-1], 'w'), separators=(',', ':'), sort_keys=True)
