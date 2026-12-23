"""Dumps which sockets of each shader / geometry / compositor node are available for every combination of the settings that change it.
Run: blender -b --factory-startup --python python/dev/dump_sockets.py -- python/bpy/_sockets.json"""
import ast, bpy, itertools, json, sys
out = sys.argv[sys.argv.index('--') + 1]
m = bpy.data.materials.new('m'); trees = [m.node_tree, bpy.data.node_groups.new('g', 'GeometryNodeTree'), bpy.data.node_groups.new('c', 'CompositorNodeTree')]
base = {p.identifier for p in bpy.types.Node.bl_rna.properties}
def put(n, k, v):
    try: setattr(n, k, v); return True
    except Exception: return False
def mask(n): return [''.join('01'[s.enabled] for s in n.inputs), ''.join('01'[s.enabled] for s in n.outputs)]
r = {}
for t, prefixes in zip(trees, (('ShaderNode',), ('GeometryNode', 'FunctionNode', 'ShaderNodeMath', 'ShaderNodeVectorMath', 'ShaderNodeMix', 'ShaderNodeMapRange', 'ShaderNodeTex'), ('CompositorNode',))):
    for name in sorted(dir(bpy.types)):
        if not name.startswith(prefixes) or name in r: continue
        try: n = t.nodes.new(name)
        except Exception: continue
        d = mask(n); keys = {}
        for p in n.bl_rna.properties:
            if p.identifier in base or p.is_readonly or p.type not in ('ENUM', 'BOOLEAN') or getattr(p, 'is_array', False) or getattr(p, 'is_enum_flag', False): continue
            old = getattr(n, p.identifier); good = []
            for v in ([i.identifier for i in p.enum_items] if p.type == 'ENUM' else [False, True]):
                try: setattr(n, p.identifier, v); good.append((v, mask(n)))
                except Exception: pass
            put(n, p.identifier, old)
            if any(x[1] != d for x in good): keys[p.identifier] = [x[0] for x in good]
        if keys:
            # Settings may only matter together: try the others against each value of the ones found.
            for p in n.bl_rna.properties:
                if p.identifier in base or p.identifier in keys or p.is_readonly or p.type not in ('ENUM', 'BOOLEAN') or getattr(p, 'is_array', False) or getattr(p, 'is_enum_flag', False): continue
                old = getattr(n, p.identifier); vals = [i.identifier for i in p.enum_items] if p.type == 'ENUM' else [False, True]; hit = False
                for k, vs in list(keys.items()):
                    o2 = getattr(n, k)
                    for v in vs:
                        put(n, k, v); put(n, p.identifier, old); a = mask(n)
                        for w in vals:
                            try: setattr(n, p.identifier, w)
                            except Exception: continue
                            hit |= mask(n) != a
                    put(n, p.identifier, old); put(n, k, o2)
                if hit: keys[p.identifier] = vals
            table = {}
            for combo in itertools.product(*keys.values()):
                try:
                    for k, v in zip(keys, combo): setattr(n, k, v)
                except Exception: continue
                table['|'.join(map(str, combo))] = mask(n)
            r[name] = {'keys': list(keys), 'masks': table}
        t.nodes.remove(n)
def menus(n):
    """The names a menu input takes: Blender only tells when it is given a wrong one."""
    d = {}
    for s in n.inputs:
        if s.type != 'MENU': continue
        try: s.default_value = '?'
        except TypeError as e: d[s.identifier] = list(ast.literal_eval(str(e).partition('not found in ')[2]))
    return d
for name in sorted(dir(bpy.types)):
    if name.startswith('CompositorNode'):
        try: n = trees[2].nodes.new(name)
        except Exception: continue
        if d := menus(n): r['menus:' + name] = d
json.dump(r, open(out, 'w', newline='\n'), separators=(',', ':'), sort_keys=True); print('SOCKETS', len(r))
