from .base import *


# ---- wm ----
@op('wm.read_factory_settings')
@op('wm.read_homefile')
def _(use_empty=False, **k): from .. import _files; _files.reset(use_empty)
@op('wm.open_mainfile')
def _(filepath='', **k): from .. import _files; _files.open_file(filepath)
@op('wm.revert_mainfile')
def _(**k): from .. import _files; _files.open_file(S.blend_path())
@op('wm.save_as_mainfile')
def _(filepath='', copy=False, relative_remap=True, compress=False, overwrite=None, **k):
    # Beyond Blender: overwrite=True or False writes the .blend itself as well, True even over one that is there.
    from .. import _files; p = filepath or S.blend_path()
    if overwrite is not None: _files.save_blend(p, overwrite, compress)
    _files.save_file(p, copy, relative_remap)
@op('wm.save_mainfile')
def _(filepath='', relative_remap=False, **k): from .. import _files; _files.save_file(filepath or S.blend_path(), False, relative_remap)
@op('wm.quit_blender')
def _(): raise SystemExit(0)
@op('wm.append')
def _(filepath='', directory='', filename='', files=(), link=False, **k):
    from .. import _library, data
    from .._scene import active_collection
    lib, kind = os.path.split(directory.rstrip('/\\')); names = [f['name'] if isinstance(f, dict) else f.name for f in files] or [filename]; n = {'NodeTree': 'node_groups', 'Mesh': 'meshes'}.get(kind, kind.lower() + 's')
    with _library.Load(lib, link) as (_a, to): setattr(to, n, names)
    for x in getattr(to, n):
        if x is not None and n == 'objects': active_collection().objects.link(x); S.selected[x._h] = True
        elif x is not None and n == 'collections': S.scene().collection.children.link(x)
    S.touch()
@op('file.make_paths_relative')
def _(**k):
    from ..path import relpath
    if not S.blend_path(): raise RuntimeError('Error: Cannot set relative paths with an unsaved blend file')
    for i in _data().images:
        if i.filepath and i.source == 'FILE': i.filepath = relpath(i.filepath)
@op('file.make_paths_absolute')
def _(**k):
    from ..path import abspath
    for i in _data().images:
        if i.filepath: i.filepath = abspath(i.filepath)
@op('file.pack_all')
def _(**k): [i.pack() for i in _data().images if i.source == 'FILE' and i.filepath and not i.packed_file]
@op('file.unpack_all')
def _(method='USE_LOCAL', **k): [i.unpack(method=method) for i in _data().images if i.packed_file]
@op('outliner.orphans_purge')
def _(do_recursive=False, **k): _data().orphans_purge(do_recursive=do_recursive)
@op('preferences.addon_enable')
def _(module=''):
    from .._scene import ADDONS
    if module in ADDONS._n: return DONE
    import importlib
    try: importlib.import_module(module).register()
    except ImportError as e: raise RuntimeError(f'Error: Add-on not loaded: "{module}", cause: {e}') from None
    ADDONS._n.append(module)
@op('preferences.addon_disable')
def _(module=''): from .._scene import ADDONS; module in ADDONS._n and ADDONS._n.remove(module)


# ---- import, export ----
_KEEP = {'filepath', 'files', 'directory', 'check_existing', 'filter_glob'}
def _read(kind, filepath, files=(), directory='', _by=None, **k):
    from ..path import abspath
    paths = [os.path.join(directory, f['name'] if isinstance(f, dict) else f.name) for f in files] or [filepath]; S.selected.clear()
    for p in paths:
        p = abspath(p)
        if not os.path.isfile(p): raise RuntimeError(f"Error: Cannot open file '{p}'")
        new = (_by or X.import_file)(S.doc, kind, p, {a: v for a, v in k.items() if a not in _KEEP and not a.startswith('filter_')})
        inside = set(S.doc.scene_objects())
        from .._scene import active_collection
        c = active_collection()._h
        for h in new:
            if h not in inside and (kind != 'usd' or not wrap(S.doc, h).users_collection): S.doc.link(c, h)  # USD prototypes stay out of the scene
            S.selected[h] = True
        if new: S.active = new[0] if kind != 'obj' else new[-1]
    S.touch()
def _pick(op, selected, collection='', use_visible=False, use_renderable=False, use_active_collection=False, nested=True):
    """The objects an exporter's filters leave."""
    l = _sel() if selected else list(S.scene().objects)
    if collection:
        c = _data().collections.get(collection)
        if c is None: raise RuntimeError(f"Error: Unable to find collection '{collection}'")
        l = list(c.all_objects)
    if use_active_collection:
        from .._scene import active_collection
        c = active_collection(); n = {o._h for o in (c.all_objects if nested else c.objects)}; l = [o for o in l if o._h in n]
    if use_visible: l = [o for o in l if o.visible_get()]
    if use_renderable: l = [o for o in l if not o.hide_render]
    return l
def _write(kind, filepath, picked, **k):
    from ..path import abspath
    o = [x._h for x in (picked if isinstance(picked, list) else _pick(kind, picked, k.pop('collection', '')))]; p = abspath(filepath); os.makedirs(os.path.dirname(p) or '.', exist_ok=True); X.export_file(S.doc, kind, p, o, {a: v for a, v in k.items() if a not in _KEEP and not a.startswith('filter_')})
def _only(op, k, **known):
    """Options that work with one value only."""
    for n, v in known.items():
        if k.pop(n, v) != v: raise RuntimeError(f'not supported by Xen3D: {op} {n} other than {v!r}')
@op('wm.obj_import')
def _(filepath='', **k): _only('wm.obj_import', k, close_spline_loops=True, collection_separator=''); _read('obj', filepath, **k)
@op('wm.ply_import')
def _(filepath='', **k): _read('ply', filepath, **k)
@op('wm.stl_import')
def _(filepath='', **k): _read('stl', filepath, **k)
@op('import_scene.gltf')
def _(filepath='', **k): _read('gltf', filepath, **k)
@op('import_scene.fbx')
@op('wm.fbx_import')
def _(filepath='', **k): _read('fbx', filepath, **k)
@op('wm.obj_export')
def _(filepath='', export_selected_objects=False, export_eval_mode='DAG_EVAL_VIEWPORT', **k): _only('wm.obj_export', k, export_animation=False, export_curves_as_nurbs=False, apply_transform=True); _write('obj', filepath, export_selected_objects, render=export_eval_mode == 'DAG_EVAL_RENDER', **k)
@op('wm.ply_export')
def _(filepath='', export_selected_objects=False, **k): _write('ply', filepath, export_selected_objects, **k)
@op('wm.stl_export')
def _(filepath='', export_selected_objects=False, collection='', use_batch=False, evaluation_mode='DAG_EVAL_RENDER', **k):
    l = _pick('stl', export_selected_objects, collection); k['render'] = evaluation_mode == 'DAG_EVAL_RENDER'
    if not use_batch: return _write('stl', filepath, l, **k)
    for o in l:
        if o.type in ('MESH', 'CURVE', 'SURFACE', 'FONT', 'META'): _write('stl', os.path.splitext(filepath)[0] + o.name.replace(' ', '_') + '.stl', [o], **k)
_GLTF = ('export_yup', 'export_apply', 'export_texcoords', 'export_normals', 'export_tangents', 'export_materials', 'export_all_vertex_colors', 'export_skins', 'export_def_bones', 'export_all_influences', 'export_influence_nb', 'export_morph', 'export_morph_normal', 'export_animations', 'export_lights', 'export_cameras', 'export_extras', 'export_image_format', 'export_jpeg_quality', 'export_gpu_instances')
@op('export_scene.gltf')
def _(filepath='', use_selection=False, export_format='GLB', collection='', use_visible=False, use_renderable=False, use_active_collection=False, use_active_collection_with_nested=True, **k):
    for x in ('export_draco_mesh_compression_enable',):
        if k.pop(x, None): raise RuntimeError(f'not supported by Xen3D: export_scene.gltf {x}')
    rest = [x for x in k if x not in _GLTF and not x.startswith(('gltf', 'ui_', 'will_', 'check_', 'filter_'))]
    if rest: import sys; print(f"xen3d: export_scene.gltf ignores {', '.join(sorted(rest))}", file=sys.stderr)
    e = os.path.splitext(filepath)[1].lower(); w = '.glb' if export_format == 'GLB' else '.gltf'
    _write('gltf', filepath if e == w else (os.path.splitext(filepath)[0] if e in ('.glb', '.gltf') else filepath) + w, _pick('gltf', use_selection, collection, use_visible, use_renderable, use_active_collection, use_active_collection_with_nested), export_format=export_format, **{x: v for x, v in k.items() if x in _GLTF})
@op('object.shape_key_add', 'ACTIVE')
def _(from_mix=True): o = _active(); k = o.shape_key_add(from_mix=from_mix); o.active_shape_key_index = o.data.shape_keys.key_blocks.find(k.name)
@op('object.shape_key_remove', 'ACTIVE')
def _(all=False, apply_mix=False):
    o = _active()
    if all:
        if apply_mix: m = X.eval_mesh(S.doc, o._h) if not len(o.modifiers) else None
        if apply_mix and m is None: raise RuntimeError('not supported by Xen3D: shape_key_remove(all=True, apply_mix=True) on an object with modifiers')
        o.shape_key_clear(); apply_mix and X.mesh_assign(o.data, 'v.co', X.mesh_array(m, 'v.co'))
    elif o.active_shape_key: o.shape_key_remove(o.active_shape_key)
@op('export_scene.fbx')
def _(filepath='', use_selection=False, object_types=None, collection='', use_visible=False, use_active_collection=False, **k):
    for x in ('use_metadata', 'path_mode', 'batch_mode', 'use_batch_own_dir', 'bake_anim_use_all_bones', 'bake_anim_force_startend_keying', 'bake_anim_use_nla_strips', 'use_mesh_modifiers_render', 'prioritize_active_color') : x != 'path_mode' and k.pop(x, None)
    if object_types is not None: k['object_types'] = sorted(object_types)
    _write('fbx', filepath, _pick('fbx', use_selection, collection, use_visible, False, use_active_collection), **k)
