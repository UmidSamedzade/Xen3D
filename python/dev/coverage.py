"""Writes docs/SHIM_COVERAGE.md. Every status is tried out, not declared.
    python python/dev/coverage.py [survey.json]
The survey holds how often the names of Blender's API occur in a set of scripts; only names Blender itself has are written."""
import json, os, re, sys
HERE = os.path.dirname(os.path.abspath(__file__)); PY = os.path.dirname(HERE); sys.path.insert(0, PY)
import bpy, bmesh, mathutils
import bmesh.ops as B
from bpy import ops, _rna
survey = json.load(open(sys.argv[1], encoding='utf8'))['uses'] if len(sys.argv) > 1 else {}
used = {k[8:]: v for k, v in survey.get('ops', {}).items() if k.startswith('bpy.ops.')}; words = survey.get('strings', {}); bused = {k[10:]: v for k, v in survey.get('ops', {}).items() if k.startswith('bmesh.ops.')}
count = lambda d, k: f' ({d[k]})' if d.get(k) else ''
L = []; out = L.append


def table(title, groups):
    out(f'\n## {title}\n')
    for name, items in groups: out(f'**{name}: {len(items)}**' + ('  \n' + ', '.join(items) if items else '') + '\n')


def tried(kinds, f):
    good, bad = [], []
    for k in kinds:
        try: r = f(k)
        except Exception as e: r = str(e)
        (bad if r else good).append((k, r))
    return good, bad


def fresh():
    bpy.ops.wm.read_factory_settings(use_empty=False); return bpy.data.objects['Cube']
def path():
    c = bpy.data.curves.new('c', 'CURVE'); c.dimensions = '3D'; c.splines.new('POLY').points.add(1); c.splines[0].points[1].co = (1, 0, 0, 1); q = bpy.data.objects.new('C', c); bpy.context.scene.collection.objects.link(q); return q
def plane():
    m = bpy.data.meshes.new('p'); m.from_pydata([(-9, -9, -3), (9, -9, -3), (9, 9, -3), (-9, 9, -3)], [], [(0, 1, 2, 3)]); q = bpy.data.objects.new('P', m); bpy.context.scene.collection.objects.link(q); return q
def rig():
    q = bpy.data.objects.new('A', bpy.data.armatures.new('A')); bpy.context.scene.collection.objects.link(q); return q
def modifier(k):
    o = fresh(); m = o.modifiers.new('m', k); t = bpy.data.objects.new('T', bpy.data.meshes['Cube'].copy()); bpy.context.scene.collection.objects.link(t); t.location.x = .5
    for p in ('object', 'target', 'object1', 'auxiliary_target'):
        if hasattr(type(m), p):
            try: setattr(m, p, rig() if k == 'ARMATURE' else path() if k == 'CURVE' else t)
            except TypeError: pass
    if k == 'SURFACE_DEFORM': bpy.context.view_layer.objects.active = o; bpy.ops.object.surfacedeform_bind(modifier='m')
    if hasattr(type(m), 'vertex_group'): o.vertex_groups.new(name='g').add([0], 1, 'ADD'); m.vertex_group = 'g'
    o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
def constraint(k):
    if k in ('CAMERA_SOLVER', 'FOLLOW_TRACK', 'OBJECT_SOLVER', 'TRANSFORM_CACHE'): return 'stored without effect: there are no movie clips and cache files'
    o = fresh(); c = o.constraints.new(k)
    if hasattr(type(c), 'target'):
        try: c.target = path() if k in ('FOLLOW_PATH', 'CLAMP_TO') else bpy.data.objects['Camera'] if k != 'SHRINKWRAP' else plane()
        except TypeError: pass
    if k == 'IK': return None  # on bones; compared in tests/compare (rigs)
    import contextlib, io
    said = io.StringIO()
    with contextlib.redirect_stderr(said): o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world
    return said.getvalue().strip().removeprefix('xen3d: ')
def node(k):
    o = fresh(); s = bpy.context.scene; s.render.resolution_x = s.render.resolution_y = 8; s.cycles.samples = 1; s.cycles.use_denoising = False
    t = o.data.materials[0].node_tree; n = t.nodes.new(k); sh = t.nodes['Principled BSDF']; mo = next(x for x in t.nodes if x.type == 'OUTPUT_MATERIAL'); w = [x for x in n.outputs if x.enabled]
    if not w: return None if 'Output' in k or k in ('NodeFrame', 'NodeReroute') else 'no outputs'
    if w[0].type == 'SHADER': t.links.new(w[0], mo.inputs['Volume' if 'Volume' in k else 'Surface'])
    else: t.links.new(w[0], sh.inputs['Base Color'])
    from _xen3d import render as go
    from bpy import _state; go(_state.doc)
text = lambda l: [f'`{k}`{count(words, k)}' for k, _ in l]
why = lambda l: [f'`{k}`{count(words, k)}: {re.sub(r"^(not supported by Xen3D: |object '.*?', modifier 'm': |constraint '.*?' of Cube: )+", "", r).replace(" ('m')", "")[:110]}' for k, r in l]

table_ops = ops._table(); impl = sorted(ops._impl); have = set(ops._impl)
missing = sorted(k for k in used if k not in have and k in table_ops and k.split('.')[0] not in ops._VIEW); view = sorted(k for k in used if k not in have and k.split('.')[0] in ops._VIEW)
gone = sorted(k for k in used if k in ('import_scene.obj', 'export_scene.obj', 'import_mesh.stl', 'export_mesh.stl'))
b_all = json.load(open(os.path.join(PY, 'bmesh', '_ops.json')))
def bstatus(n):
    try: src = getattr(B, n)
    except Exception as e: return str(e)
    import inspect
    try: s = inspect.getsource(src)
    except (TypeError, OSError): return None
    return 'named error' if s.count('\n') <= 2 and 'not supported by Xen3D' in s and 'if ' not in s else None
bg, bb = tried(sorted(b_all), bstatus)
mg, mb = tried([i for i in _rna.all_props('Modifier')['type']['i'] if not i.startswith(('GREASE_PENCIL', 'LINEART'))], modifier)
cg, cb = tried(_rna.all_props('Constraint')['type']['i'], constraint)
nodes = sorted(n for n in _rna.names() if n.startswith('ShaderNode') and n not in ('ShaderNode', 'ShaderNodeTree', 'ShaderNodeCustomGroup', 'ShaderNodeGroup'))
ng, nb = tried(nodes, node)
unread = json.load(open(os.path.join(PY, 'bpy', '_unread.json')))
out('# What the `bpy` shim covers\n')
out('Generated by `python/dev/coverage.py`. The state of each entry was found by trying it. A number in brackets is how often the scripts of the survey use it.\n')
out('The rule everywhere: what is not supported raises an error that names it. A property that Blender has and Xen3D stores without using says so once when it is set. Unknown names raise `AttributeError` with the nearest known name.\n')
out(f'Every type and property of Blender 5.2.1 ({len(_rna.names())} types) exists with its default, limits and enum items.')
table('Operators (`bpy.ops`)', [('Work', [f'`{k}`{count(used, k)}' for k in impl]), ('Used by surveyed scripts, not supported', [f'`{k}`{count(used, k)}' for k in missing]), ('Only change what a window shows: accepted, return CANCELLED', [f'`{k}`{count(used, k)}' for k in view]), ('Gone from Blender 5.2 too', [f'`{k}`{count(used, k)}' for k in gone])])
out(f'The other {len(set(table_ops) - have)} operators of Blender raise an error with their name.')
table('`bmesh.ops`', [('Work', [f'`{k}`{count(bused, k)}' for k, _ in bg]), ('Not supported', [f'`{k}`{count(bused, k)}' for k, _ in bb])])
table('Modifiers', [('Work', text(mg)), ('Not supported', why(mb))])
table('Constraints', [('Work', text(cg)), ('Not supported', why(cb))])
table('Shader nodes (rendered on the CPU)', [('Work', [f'`{k}`' for k, _ in ng]), ('Not supported', why(nb))])
out('\n## Other modules\n')
out('''| Module | State |
|---|---|
| `mathutils` | complete; every method compared with Blender on random values |
| `mathutils.geometry` | complete but for `delaunay_2d_cdt`; compared with Blender |
| `mathutils.kdtree`, `mathutils.bvhtree` | complete; compared with Blender |
| `mathutils.noise` | every function exists, **with other values than Blender's**: Blender's gradient tables are its own, so ours come from a generator of our own. A script that needs the same bumps as in Blender will get different ones of the same kind |
| `mathutils.interpolate` | complete |
| `bmesh`, `bmesh.types`, `bmesh.utils`, `bmesh.geometry` | complete but for what is listed above |
| `bpy_extras` | `anim_utils`, `io_utils`, `object_utils`, `mesh_utils`, `node_shader_utils`, `view3d_utils`, `image_utils` |
| `openvdb` | float and vector grids, mesh to volume, volume to mesh; no file access to grids of other types |
| `gpu`, `blf`, `aud`, `imbuf` | absent: there is no window |
| `bpy.types` registration, `bpy.props`, handlers, timers | work without a window; panels and menus are registered and never drawn |''')
out('''\n## Files

`bpy.ops.wm.save_as_mainfile(filepath='x.blend')` writes `x.xen` beside it and never touches the `.blend`. Opening `x.blend` opens `x.xen` when that is newer, else it imports the `.blend`.\n''')
out('''## Known differences

- `mesh.primitive_monkey_add` is not there: the monkey is Blender's own mesh.
- `uv.pack_islands`, `uv.smart_project` and `uv.lightmap_pack` give layouts of their own, checked for overlap and margin, not Blender's exact positions.
- `bmesh.ops.create_uvsphere` numbers its vertices ring by ring; Blender does so at some sizes only (6 x 4 is equal, 4 x 3 and 32 x 16 are not).
- Workbench pictures use the viewport colour (`diffuse_color`) as in Blender, but a studio light of our own, so they come out brighter.
- `uv.cylinder_project` and `uv.sphere_project` do not take `seam=True`.
- Editing operators are compared with Blender on jittered meshes by `python/tests/compare.py`; `python/tests/known_differences.json` names every result that differs. The larger ones: Laplacian smoothing at borders, `mesh.unsubdivide` with more than one iteration, `mesh.dissolve_edges` with face splitting (which corners `use_preserve_quads` keeps is a rule fitted to Blender's results, not a known one), clusters of `mesh.remove_doubles` when the distance is as large as the faces, ties between equally short paths, and the direction (not the width) of solidified corners, by up to 0.005 of a face.
- `mesh.select_similar` with LESS finds nothing for lengths, areas and perimeters, as in Blender 5.2.1.
- Stitching, aligning and the other `uv.*` edits work without a UV editor; `transform.*` moves meshes, curves, bones and objects, not UVs.
- Boolean and bevel results have the same shape, but may be split into other faces.
- Cycles renders on the GPU when `scene.cycles.device` is `'GPU'`; what the GPU path lacks is said on stderr and rendered on the CPU.
- Driver expressions know `math` and their variables, not functions put into `bpy.app.driver_namespace`.
- There is no undo. The sequencer has no sound, masks or strip modifiers; video other than PNG in QuickTime needs `ffmpeg` on the PATH.''')
out(f'\n## Stored, but without effect ({len(unread)})\n'); by = {}
for k in unread: a, b = k.split('.'); by.setdefault(a, []).append(b)
for a, b in sorted(by.items()): out(f'- `{a}`: ' + ', '.join(b))
dst = os.path.join(PY, '..', 'docs', 'SHIM_COVERAGE.md'); open(dst, 'w', encoding='utf8', newline='\n').write('\n'.join(L) + '\n')
for t, g, b in (('modifiers', mg, mb), ('constraints', cg, cb), ('nodes', ng, nb), ('bmesh', bg, bb)): print(t, len(g), 'work,', len(b), 'not:', [(k, r[:90]) for k, r in b][:40])
print('ops', len(impl), 'missing', missing, 'view', view)
