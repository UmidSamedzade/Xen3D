"""Dumps the sockets of every node a geometry tree takes, for each combination of the settings that change them, and the choices of menu sockets.
Run: blender -b --factory-startup --python python/dev/dump_geometry_sockets.py -- schema/geometry_sockets.json"""
import bpy, itertools, json, re, sys
out = sys.argv[sys.argv.index('--') + 1]
t = bpy.data.node_groups.new('g', 'GeometryNodeTree'); base = {p.identifier for p in bpy.types.Node.bl_rna.properties}
shape = ['LINE', 'CIRCLE', 'SQUARE', 'DIAMOND', 'CIRCLE_DOT', 'SQUARE_DOT', 'DIAMOND_DOT']; menus = {}
def value(s):
    try: v = s.default_value
    except AttributeError: return None
    if v is None or isinstance(v, bpy.types.ID): return None
    if isinstance(v, (str, bool, int)): return v
    if isinstance(v, float): return round(v, 6)
    return [round(x, 6) if isinstance(x, float) else x for x in v]
def one(node, s, isout):
    if s.type == 'MENU':
        try: s.default_value = '?!'
        except TypeError as e:
            m = re.search(r'not found in \((.*)\)', str(e)); items = [a or b for a, b in re.findall(r"'([^']*)'|\"([^\"]*)\"", m[1])] if m else []
            if items: menus[node.bl_idname + '.' + s.identifier] = items
    return [s.name, s.identifier, s.type, value(s), int(s.enabled), int(s.hide_value), int(getattr(s, 'is_multi_input', False)), s.bl_idname, s.display_shape if s.display_shape != 'CIRCLE' else '']
def socks(n): return [[one(n, s, False) for s in n.inputs], [one(n, s, True) for s in n.outputs]]
def put(n, k, v):
    try: setattr(n, k, v); return True
    except Exception: return False
r = {}; lists = []
def ref(x):
    if x not in lists: lists.append(x)
    return lists.index(x)
for name in sorted(dir(bpy.types)):
    if not name.startswith(('GeometryNode', 'FunctionNode', 'ShaderNode', 'NodeCombine', 'NodeSeparate', 'NodeEvaluateClosure', 'NodeClosure', 'NodeEnable', 'NodeGetBundle', 'NodeStoreBundle', 'NodeJoinBundle', 'NodeImplicit', 'NodeReroute', 'NodeGroup')): continue
    try: n = t.nodes.new(name)
    except Exception: continue
    props = [p for p in n.bl_rna.properties if p.identifier not in base and not p.is_readonly and p.type in ('ENUM', 'BOOLEAN') and not getattr(p, 'is_array', False) and not getattr(p, 'is_enum_flag', False)]
    first = socks(n); vals = {}
    for p in props:
        old = getattr(n, p.identifier); good = []; keys = [i.identifier for i in p.enum_items] if p.type == 'ENUM' else [False, True]
        for v in keys:
            if put(n, p.identifier, v): good.append((v, socks(n)))
        put(n, p.identifier, old); vals[p.identifier] = ([g[0] for g in good], any(g[1] != first for g in good))
    keys = {k: v[0] for k, v in vals.items() if v[1]}
    for k, (vs, hit) in vals.items():
        if hit or not keys: continue
        for q in list(keys):
            o2 = getattr(n, q); old = getattr(n, k)
            for v in keys[q]:
                put(n, q, v); a = socks(n)
                for w in vs:
                    if put(n, k, w) and socks(n) != a: hit = True
                put(n, k, old)
            put(n, q, o2)
        if hit: keys[k] = vs
    table = {}
    for combo in itertools.product(*keys.values()):
        if not all([put(n, k, v) for k, v in zip(keys, combo)]): continue
        s = socks(n); table['|'.join(map(str, combo))] = [ref(s[0]), ref(s[1])]
    r[name] = {'label': n.bl_label, 'keys': list(keys), 'sockets': table}; t.nodes.remove(n)
f = open(out, 'w', newline='\n', encoding='utf-8'); f.write('{"menus":' + json.dumps(menus, sort_keys=True, ensure_ascii=False) + ',\n"lists":[\n' + ',\n'.join(json.dumps(l, separators=(',', ':'), ensure_ascii=False) for l in lists) + '],\n"nodes":{\n' + ',\n'.join(json.dumps(k) + ':' + json.dumps(v, separators=(',', ':')) for k, v in r.items()) + '}}\n'); f.close(); print('NODES', len(r), len(lists))
