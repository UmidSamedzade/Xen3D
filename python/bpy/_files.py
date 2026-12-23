"""Opening, saving and resetting. A .blend is never written: its data goes to the .xen beside it."""
import math, os, sys
import _xen3d as X
from . import _state as S


def _swap(new, path=''):
    """Puts another document in place of the current one."""
    S.doc.replace(new); S.reset(); S.shown_path = path


def reset(empty=True):
    from . import app
    app.handlers._run('load_pre', ''); app.handlers._drop(); _swap(X.Doc())
    if not empty: _default_scene()
    S.touch(); app.handlers._run('load_factory_startup_post', '')


def _cube(me):
    """The startup cube, whose corners are numbered unlike the primitive's."""
    me.from_pydata([(x, y, z) for x in (1, -1) for y in (1, -1) for z in (1, -1)], [(5, 7), (1, 5), (0, 1), (7, 6), (2, 3), (4, 5), (2, 6), (0, 2), (7, 3), (6, 4), (4, 0), (3, 1)], [(0, 4, 6, 2), (3, 2, 6, 7), (7, 6, 4, 5), (5, 1, 3, 7), (1, 0, 2, 3), (5, 4, 0, 1)]); me.edges.foreach_set('vertices', [5, 7, 1, 5, 0, 1, 7, 6, 2, 3, 4, 5, 2, 6, 0, 2, 7, 3, 6, 4, 4, 0, 3, 1]); X.mesh_shade(me, False)
    me.uv_layers.new(name='UVMap').uv.foreach_set('vector', [0.625, 0.5, 0.875, 0.5, 0.875, 0.75, 0.625, 0.75, 0.375, 0.75, 0.625, 0.75, 0.625, 1.0, 0.375, 1.0, 0.375, 0.0, 0.625, 0.0, 0.625, 0.25, 0.375, 0.25, 0.125, 0.5, 0.375, 0.5, 0.375, 0.75, 0.125, 0.75, 0.375, 0.5, 0.625, 0.5, 0.625, 0.75, 0.375, 0.75, 0.375, 0.25, 0.625, 0.25, 0.625, 0.5, 0.375, 0.5])


def _default_scene():
    """The cube, light and camera of Blender's startup file."""
    from . import data
    c = data.collections.new('Collection'); S.scene().collection.children.link(c); m = data.materials.new('Material'); me = data.meshes.new('Cube'); _cube(me); me.materials.append(m)
    w = data.worlds.get('World') or data.worlds.new('World'); S.scene().world = w
    cube = data.objects.new('Cube', me); li = data.lights.new('Light', 'POINT'); li.energy = 1000.0; li.shadow_soft_size = 0.1; lo = data.objects.new('Light', li); lo.location = (4.076245307922363, 1.0054539442062378, 5.903861999511719); lo.rotation_euler = (0.6503279805183411, 0.055217113345861435, 1.8663908243179321)
    ca = data.objects.new('Camera', data.cameras.new('Camera')); ca.data.clip_end = 100.0; ca.location = (7.358891487121582, -6.925790786743164, 4.958309173583984); ca.rotation_euler = (1.1093189716339111, 0.0, 0.8149281740188599)
    for o in (cube, lo, ca): c.objects.link(o)
    S.scene().camera = ca; S.selected[cube._h] = True; S.active = cube._h


def sibling(path): return os.path.splitext(path)[0] + '.xen'


def open_file(path):
    """Opens .blend or .xen. A .xen beside a .blend is preferred when it is at least as new."""
    from . import app, path as P
    full = os.path.abspath(P.abspath(path))
    src = full
    if full.lower().endswith('.blend') and os.path.isfile(s := sibling(full)) and (not os.path.isfile(full) or os.path.getmtime(s) >= os.path.getmtime(full)): src = s
    if not os.path.isfile(src): raise RuntimeError(f'Error: Cannot read file "{path}": No such file or directory')
    app.handlers._run('load_pre', full); d, notes = X.doc_open(src); app.handlers._drop(); _swap(d, full); S.doc.filepath = src
    for n in notes: print(f'xen3d: {os.path.basename(src)}: {n}', file=sys.stderr)
    S.load_state(); S.touch()
    if S.active is None: _guess_active()
    for t in list(S.texts.values()):
        if t.use_module: t.as_module()
    app.handlers._run('load_post', full)


def _guess_active():
    h = S.doc.scene_objects()
    if h: S.active = h[0]


def save_blend(path, overwrite=False, compress=False):
    """Writes the document as a .blend that Blender 5.2 opens, and returns its path. A file that is there is only replaced with `overwrite`."""
    from . import path as P
    full = os.path.abspath(P.abspath(path)); full += '' if full.lower().endswith('.blend') else '.blend'; S.save_state(); d = S.doc.snapshot(); d.purge(list(S.fake_users), False)
    for n in X.doc_save_blend(d, full, bool(overwrite), bool(compress)): print(f'xen3d: {os.path.basename(full)}: {n}', file=sys.stderr)
    return full


def save_file(path, copy=False, remap=True):
    """Returns the path of the .xen that was written."""
    from . import app, data, path as P
    if not path: raise RuntimeError('Error: Unable to save an unsaved file with an empty or unset "filepath" property')
    full = os.path.abspath(P.abspath(path)); out = full if full.lower().endswith('.xen') else sibling(full) if full.lower().endswith('.blend') else full + '.xen'
    app.handlers._run('save_pre', full)
    # Relative paths keep pointing at the same files when the file moves.
    old = os.path.dirname(S.blend_path()); new = os.path.dirname(full); moved = []
    if remap and old and os.path.normcase(old) != os.path.normcase(new):
        for i in data.images:
            if i.filepath.startswith('//'): moved.append((i, i.filepath)); i.filepath = P.relpath(P.abspath(i.filepath), start=new)
    os.makedirs(new, exist_ok=True); S.save_state(); d = S.doc.snapshot(); d.purge(list(S.fake_users), False); X.doc_save(d, out)  # as in Blender, what nothing uses is not saved
    if copy:
        for i, p in moved: i.filepath = p
    else: S.doc.filepath = out; S.shown_path = full; X.LITE or X.sim_save(S.doc)
    app.handlers._run('save_post', full); return out
