from .base import *
from .files import _KEEP
from .files import _read as _files_read

# USD, Alembic, OpenVDB, SVG; and 3MF and DXF, which Blender leaves to add-ons.


def _read(kind, filepath, **k): _files_read(kind, filepath, _by=X.format_import, **k)
def _write(kind, filepath, objects, **k):
    from ..path import abspath
    p = abspath(filepath); os.makedirs(os.path.dirname(p) or '.', exist_ok=True); X.format_export(S.doc, kind, p, [o._h for o in objects], {a: v for a, v in k.items() if a not in _KEEP and not a.startswith('filter_')})
def _refuse(op, k, *names):
    for n in names:
        if k.pop(n, None): raise RuntimeError(f'not supported by Xen3D: {op} {n}')
def _which(selected, collection):
    if collection:
        c = _data().collections.get(collection)
        if c is None: raise RuntimeError(f"Error: Unable to find collection '{collection}'")
        return list(c.all_objects)
    return _sel() if selected else list(S.scene().objects)


@op('wm.usd_import')
def _(filepath='', **k): _read('usd', filepath, **k)
@op('wm.usd_export')
def _(filepath='', selected_objects_only=False, collection='', **k):
    _refuse('wm.usd_export', k, 'generate_materialx_network', 'incremental_frames')
    if k.pop('usdz_downscale_size', 'KEEP') != 'KEEP': raise RuntimeError('not supported by Xen3D: wm.usd_export usdz_downscale_size')
    k.pop('usdz_downscale_custom_size', None); _write('usd', filepath if os.path.splitext(filepath)[1].lower() in ('.usd', '.usda', '.usdc', '.usdz') else filepath + '.usdc', _which(selected_objects_only, collection), **k)
@op('wm.alembic_import')
def _(filepath='', always_add_cache_reader=False, is_sequence=False, as_background_job=False, **k):
    if is_sequence: raise RuntimeError('not supported by Xen3D: wm.alembic_import is_sequence')
    _read('abc', filepath, **k)
@op('wm.alembic_export')
def _(filepath='', selected=False, collection='', start=None, end=None, init_scene_frame_range=False, as_background_job=False, **k):
    # Blender's default for both ends stands for the scene's range.
    r = {a: v for a, v in (('start', start), ('end', end)) if v is not None and v > -2147483648}; _write('abc', filepath, _which(selected, collection), **r, **k)
@op('import_curve.svg')
def _(filepath='', **k): _read('svg', filepath)
@op('object.volume_import')
def _(filepath='', files=(), directory='', use_sequence_detection=True, align='WORLD', location=(0, 0, 0), rotation=(0, 0, 0), scale=(0, 0, 0), relative_path=False, **k):
    _read('vdb', filepath, files=files, directory=directory)
    for o in _sel(): o.location = location; o.rotation_euler = rotation
@op('import_mesh.threemf')
def _(filepath='', global_scale=1.0, **k): _read('3mf', filepath, global_scale=global_scale, **k)
@op('export_mesh.threemf')
def _(filepath='', use_selection=False, global_scale=1.0, **k): _write('3mf', filepath, _which(use_selection, ''), global_scale=global_scale)
@op('export.dxf')
def _(filepath='', use_selection=False, global_scale=1.0, **k): _write('dxf', filepath, _which(use_selection, ''), global_scale=global_scale)
