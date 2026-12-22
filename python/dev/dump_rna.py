"""Dumps Blender's public RNA type table (names, types, defaults, limits, subtypes) for the shim: one JSON line a class, found through an index.
Run: blender -b --factory-startup --python python/dev/dump_rna.py -- python/bpy/_rna.jsonl"""
import ast, bpy, json, re, sys
import addon_utils
addon_utils.enable('cycles')
out = sys.argv[sys.argv.index('--') + 1]
FMAX = 3.4028234663852886e+38


def num(v):
    return None if isinstance(v, float) and (v != v or abs(v) >= FMAX) else v


def val(v):
    if isinstance(v, (set, frozenset)): return sorted(v)
    if isinstance(v, (bool, int, str)) or v is None: return v
    if isinstance(v, float): return num(v)
    try: return [val(x) for x in v]
    except TypeError: return None


def prop(p):
    d = {'t': p.type}
    if p.subtype not in ('NONE', 'UNSIGNED'): d['s'] = p.subtype
    if p.is_readonly: d['ro'] = 1
    if p.type in ('POINTER', 'COLLECTION'):
        d['of'] = p.fixed_type.identifier if p.fixed_type else None
        if p.srna: d['srna'] = p.srna.identifier
        return d
    if p.type in ('FLOAT', 'INT', 'BOOLEAN') and p.is_array:
        d['n'] = [x for x in p.array_dimensions if x] or [p.array_length]
        d['d'] = val(p.default_array)
    elif p.type == 'ENUM':
        d['i'] = [i.identifier for i in p.enum_items]
        if p.is_enum_flag: d['flag'] = 1; d['d'] = sorted(p.default_flag)
        else: d['d'] = p.default
    else: d['d'] = val(p.default)
    if p.type in ('FLOAT', 'INT'):
        lo, hi = num(p.hard_min), num(p.hard_max)
        if lo is not None and lo > -2**31: d['lo'] = lo
        if hi is not None and hi < 2**31 - 1: d['hi'] = hi
    return d


def func(f):
    return {'args': [[p.identifier, prop(p), int(p.is_required)] for p in f.parameters if not p.is_output], 'ret': [p.identifier for p in f.parameters if p.is_output]}


def runtime_items(o, name):
    """Enums filled while running (engines, view transforms, units ...) list their items only in the error for a wrong one."""
    try: setattr(o, name, '?none?')
    except TypeError as e:
        m = re.search(r'not found in (\(.*\))', str(e), re.S)
        return list(ast.literal_eval(m[1])) if m else None
    except Exception: return None


found = {}
names = set(dir(bpy.types))
def walk(c):
    for s in c.__subclasses__():
        if hasattr(s, 'bl_rna'): names.add(s.bl_rna.identifier); found[s.bl_rna.identifier] = s
        walk(s)
walk(bpy.types.bpy_struct)
S = bpy.context.scene; live = {}
def see(o, depth=0):
    n = o.bl_rna.identifier
    if n in live or depth > 3: return
    live[n] = o
    for p in o.bl_rna.properties:
        if p.type == 'POINTER' and p.identifier not in ('rna_type', 'id_data'):
            x = getattr(o, p.identifier, None)
            if x is not None: see(x, depth + 1)
im = bpy.data.images.new('i', 4, 4)
for o in (S, im, bpy.context.preferences.addons['cycles'].preferences if 'cycles' in bpy.context.preferences.addons else S, *bpy.data.objects, *bpy.data.materials, *bpy.data.worlds): see(o)
lines, index = [], {}
for n in sorted(names):
    r = getattr(getattr(bpy.types, n, None) or found.get(n), 'bl_rna', None)
    if r is None or any(k in n for k in ('_PT_', '_MT_', '_HT_', '_UL_', '_FH_', '_OT_', '_GT_', '_GGT_', '_KSI_')): continue
    base = r.base
    own = {p.identifier: prop(p) for p in r.properties if p.identifier != 'rna_type' and not (base and p.identifier in base.properties)}
    for k, d in own.items():
        if d['t'] == 'ENUM' and len(d['i']) < 2 and n in live and (i := runtime_items(live[n], k)): d['i'] = i
    fn = {f.identifier: func(f) for f in r.functions if not (base and f.identifier in base.functions)}
    lines.append((n, json.dumps({'name': n, 'base': base.identifier if base else None, 'label': r.name, 'props': own, 'funcs': fn}, separators=(',', ':'))))
pos = 0
for n, l in lines: index[n] = [pos, len(l)]; pos += len(l) + 1
with open(out, 'w', newline='\n', encoding='ascii') as f:
    f.write(json.dumps(index, separators=(',', ':')) + '\n')
    for _, l in lines: f.write(l + '\n')
print('RNA', len(lines), pos)
