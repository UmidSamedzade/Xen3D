"""`bpy.ops`: operators act on the selection, active object and mode kept in _state."""
import json, math, os, sys, time
import _xen3d as X
from _xen3d_lazy import np
from mathutils import Matrix, Vector, Euler
from . import _state as S
from ._rna import wrap, cls, nearest

_ARGS = None
_user = {}     # operators scripts registered
_impl = {}
DONE, NO = {'FINISHED'}, {'CANCELLED'}


def _table():
    global _ARGS
    if _ARGS is None: _ARGS = json.load(open(os.path.join(os.path.dirname(__file__), '_operators.json')))
    return _ARGS


def op(name, mode=None):
    """Registers an implementation; `mode` names what must be active for the operator's poll to pass."""
    def deco(f): _impl[name] = f; f._mode = mode; return f
    return deco


class _Op:
    def __init__(self, name): self._n = name
    def idname(self): a, b = self._n.split('.'); return f'{a.upper()}_OT_{b}'
    def idname_py(self): return self._n
    def __repr__(self): return f"<function bpy.ops.{self._n} at 0x{id(self):x}>"
    def poll(self, *a):
        f = _impl.get(self._n); u = _user.get(self._n)
        return bool(u.poll(_ctx())) if u else f is not None and _poll(f) is None
    def get_rna_type(self): from ._rna import RnaInfo; return RnaInfo(self.idname())
    def __call__(self, *a, **kw):
        if a and not (len(a) <= 2 and all(isinstance(x, (str, bool)) for x in a)): raise ValueError('1-2 positional args execution context is supported')
        u = _user.get(self._n)
        if u: return _run_user(self._n, u, kw, a)
        args = _table().get(self._n)
        if args is None and self._n not in _impl: raise AttributeError(f'Calling operator "bpy.ops.{self._n}" error, could not be found{nearest(self._n, _table())}')
        kw = _check(self._n, args or {}, kw); f = _impl.get(self._n)
        if f is None:
            if self._n.split('.')[0] in _VIEW: return NO  # only changes what a window shows
            raise RuntimeError(f'not supported by Xen3D: bpy.ops.{self._n}()')
        why = _poll(f)
        if why: raise RuntimeError(f'Operator bpy.ops.{self._n}.poll() failed, {why}')
        S.fresh()
        if f._mode == 'EDIT_MESH' and self._n[:3] != 'uv.' and len(l := _edited()) > 1:  # every mesh being edited, one after the other
            keep = S.active; r = NO
            try:
                for o in l: S.active = o._h; q = f(**kw) or DONE; r = q if q != NO else r
            finally: S.active = keep
        else: r = f(**kw) or DONE
        S.fresh(); return r
_VIEW = {'view3d', 'screen', 'workspace', 'graph', 'action', 'outliner', 'view2d', 'buttons', 'info', 'console', 'nla', 'preferences', 'ed', 'dopesheet', 'space_data', 'extensions', 'script', 'ui', 'geometry'}


def _poll(f):
    m = f._mode; o = _active()
    if m is None: return None
    if m == 'OBJECT': return None if S.mode == 'OBJECT' else 'context is incorrect (object mode is needed)'
    if o is None: return 'context is incorrect (no active object)'
    if m == 'ACTIVE': return None
    if m == 'EDIT_MESH': return None if S.mode == 'EDIT' and o.type == 'MESH' else 'context is incorrect (a mesh in edit mode is needed)'
    if m == 'POSE': return None if S.mode == 'POSE' else 'context is incorrect (pose mode is needed)'
    if m == 'EDIT_ARM': return None if S.mode == 'EDIT' and o.type == 'ARMATURE' else 'context is incorrect (an armature in edit mode is needed)'


def _check(name, args, kw):
    """Unknown names and enum values are errors, numbers become what the operator expects. Only given values are passed on."""
    pre = 'Converting py args to operator properties:'; out = {}
    for k, v in kw.items():
        d = args.get(k)
        if d is None: raise TypeError(f'{pre}: keyword "{k}" unrecognized{nearest(k, args)}')
        t = d['type']; items = d.get('items')
        if t == 'ENUM':
            for x in (v if isinstance(v, (set, frozenset, list, tuple)) else [v]):
                if items and x not in items: raise TypeError(f'{pre} enum "{x}" not found in {tuple(items)}')
        elif t == 'INT' and isinstance(v, float): raise TypeError(f'{pre} {name.upper().replace(".", "_OT_")}.{k} expected an int type, not float')
        elif t in ('INT', 'FLOAT') and isinstance(v, str): raise TypeError(f'{pre} {name.upper().replace(".", "_OT_")}.{k} expected a {t.lower()} type, not str')
        elif t == 'STRING' and not isinstance(v, str):
            if not hasattr(v, '__fspath__'): raise TypeError(f'{pre} {name.upper().replace(".", "_OT_")}.{k} expected a string type, not {type(v).__name__}')
            v = os.fspath(v)
        elif t == 'BOOLEAN' and not hasattr(v, '__len__'): v = bool(v)
        out[k] = v
    return out


def _run_user(name, c, kw, a):
    ctx = _ctx()
    if not c.poll(ctx): raise RuntimeError(f'Operator bpy.ops.{name}.poll() failed, context is incorrect')
    s = c.__new__(c); c.__init__(s) if c.__init__ is not object.__init__ else None
    if '_values' not in s.__dict__: s.__dict__['_values'] = {}; s.__dict__['_said'] = []
    for k, v in kw.items():
        if not hasattr(c, k): raise TypeError(f'Converting py args to operator properties:: keyword "{k}" unrecognized')
        setattr(s, k, v)
    r = s.invoke(ctx, None) if a and str(a[0]).startswith('INVOKE') and hasattr(s, 'invoke') else s.execute(ctx)
    e = [m for t, m in s._said if t & {'ERROR', 'ERROR_INVALID_INPUT'}]
    if e: raise RuntimeError('Error: ' + '\n'.join(e))
    S.touch(); return r


class _Mod:
    def __init__(self, n): self._n = n
    def __getattr__(self, n):
        if n[:2] == '__': raise AttributeError(n)
        o = self.__dict__[n] = _Op(f'{self._n}.{n}'); return o
    def __dir__(self): return [k.split('.')[1] for k in {**_table(), **_user} if k.startswith(self._n + '.')]
def __getattr__(n):
    if n[:2] == '__' or n[0] == '_': raise AttributeError(n)
    m = globals()[n] = _Mod(n); return m
def __dir__(): return sorted({k.split('.')[0] for k in {**_table(), **_user}})


def _ctx(): from ._scene import context; return context
def _active(): return wrap(S.doc, S.active) if S.active is not None and X.Struct(S.doc, S.active)._alive() else None
def _sel(): from ._scene import selected; return selected()
def _data(): from ._blenddata import data; return data
def _new_object(name, data, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), **_):
    """Links a new object to the active collection, selects only it and makes it active."""
    from ._scene import active_collection
    o = _data().objects.new(name, data); active_collection().objects.link(o); o.location = location; o.rotation_euler = rotation
    o.scale = [1.0 if x == 0 else x for x in scale]; S.selected.clear(); S.selected[o._h] = True; S.active = o._h; S.touch(); return o
def _drop(x): from ._blenddata import drop; drop(x)


# ---- wm ----
@op('wm.read_factory_settings')
@op('wm.read_homefile')
def _(use_empty=False, **k): from . import _files; _files.reset(use_empty)
@op('wm.open_mainfile')
def _(filepath='', **k): from . import _files; _files.open_file(filepath)
@op('wm.revert_mainfile')
def _(**k): from . import _files; _files.open_file(S.blend_path())
@op('wm.save_as_mainfile')
def _(filepath='', copy=False, relative_remap=True, **k): from . import _files; _files.save_file(filepath or S.blend_path(), copy, relative_remap)
@op('wm.save_mainfile')
def _(filepath='', relative_remap=False, **k): from . import _files; _files.save_file(filepath or S.blend_path(), False, relative_remap)
@op('wm.quit_blender')
def _(): raise SystemExit(0)
@op('wm.append')
def _(filepath='', directory='', filename='', files=(), link=False, **k):
    from . import _library, data
    from ._scene import active_collection
    lib, kind = os.path.split(directory.rstrip('/\\')); names = [f['name'] if isinstance(f, dict) else f.name for f in files] or [filename]; n = {'NodeTree': 'node_groups', 'Mesh': 'meshes'}.get(kind, kind.lower() + 's')
    with _library.Load(lib, link) as (_a, to): setattr(to, n, names)
    for x in getattr(to, n):
        if x is not None and n == 'objects': active_collection().objects.link(x); S.selected[x._h] = True
        elif x is not None and n == 'collections': S.scene().collection.children.link(x)
    S.touch()
@op('file.make_paths_relative')
def _(**k):
    from .path import relpath
    if not S.blend_path(): raise RuntimeError('Error: Cannot set relative paths with an unsaved blend file')
    for i in _data().images:
        if i.filepath and i.source == 'FILE': i.filepath = relpath(i.filepath)
@op('file.make_paths_absolute')
def _(**k):
    from .path import abspath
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
    from ._scene import ADDONS
    if module in ADDONS._n: return DONE
    import importlib
    try: importlib.import_module(module).register()
    except ImportError as e: raise RuntimeError(f'Error: Add-on not loaded: "{module}", cause: {e}') from None
    ADDONS._n.append(module)
@op('preferences.addon_disable')
def _(module=''): from ._scene import ADDONS; module in ADDONS._n and ADDONS._n.remove(module)


# ---- import, export ----
_KEEP = {'filepath', 'files', 'directory', 'check_existing', 'filter_glob'}
def _read(kind, filepath, files=(), directory='', **k):
    from .path import abspath
    paths = [os.path.join(directory, f['name'] if isinstance(f, dict) else f.name) for f in files] or [filepath]; S.selected.clear()
    for p in paths:
        p = abspath(p)
        if not os.path.isfile(p): raise RuntimeError(f"Error: Cannot open file '{p}'")
        new = X.import_file(S.doc, kind, p, {a: v for a, v in k.items() if a not in _KEEP and not a.startswith('filter_')})
        inside = set(S.doc.scene_objects())
        from ._scene import active_collection
        c = active_collection()._h
        for h in new:
            if h not in inside: S.doc.link(c, h)
            S.selected[h] = True
        if new: S.active = new[0] if kind != 'obj' else new[-1]
    S.touch()
def _write(kind, filepath, picked, **k):
    from .path import abspath
    o = [x._h for x in (_sel() if picked else S.scene().objects)]; p = abspath(filepath); os.makedirs(os.path.dirname(p) or '.', exist_ok=True); X.export_file(S.doc, kind, p, o, {a: v for a, v in k.items() if a not in _KEEP and not a.startswith('filter_')})
@op('wm.obj_import')
def _(filepath='', **k): _read('obj', filepath, **k)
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
def _(filepath='', export_selected_objects=False, **k): _write('obj', filepath, export_selected_objects, **k)
@op('wm.ply_export')
def _(filepath='', export_selected_objects=False, **k): _write('ply', filepath, export_selected_objects, **k)
@op('wm.stl_export')
def _(filepath='', export_selected_objects=False, **k): _write('stl', filepath, export_selected_objects, **k)
_GLTF = ('export_yup', 'export_apply', 'export_texcoords', 'export_normals', 'export_tangents', 'export_materials', 'export_all_vertex_colors', 'export_skins', 'export_def_bones', 'export_all_influences', 'export_influence_nb', 'export_morph', 'export_morph_normal', 'export_animations', 'export_lights', 'export_cameras', 'export_extras', 'export_image_format', 'export_jpeg_quality')
@op('export_scene.gltf')
def _(filepath='', use_selection=False, export_format='GLB', **k):
    for x in ('export_draco_mesh_compression_enable', 'export_gpu_instances', 'use_visible', 'use_renderable', 'use_active_collection', 'collection'):
        if k.pop(x, None): raise RuntimeError(f'not supported by Xen3D: export_scene.gltf {x}')
    rest = [x for x in k if x not in _GLTF and not x.startswith(('gltf', 'ui_', 'will_', 'check_', 'filter_'))]
    if rest: import sys; print(f"xen3d: export_scene.gltf ignores {', '.join(sorted(rest))}", file=sys.stderr)
    e = os.path.splitext(filepath)[1].lower(); w = '.glb' if export_format == 'GLB' else '.gltf'
    _write('gltf', filepath if e == w else (os.path.splitext(filepath)[0] if e in ('.glb', '.gltf') else filepath) + w, use_selection, export_format=export_format, **{x: v for x, v in k.items() if x in _GLTF})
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
def _(filepath='', use_selection=False, object_types=None, **k):
    for x in ('use_metadata', 'path_mode', 'batch_mode', 'use_batch_own_dir', 'bake_anim_use_all_bones', 'bake_anim_force_startend_keying', 'bake_anim_use_nla_strips', 'use_mesh_modifiers_render', 'prioritize_active_color') : x != 'path_mode' and k.pop(x, None)
    if k.pop('use_visible', False) or k.pop('use_active_collection', False) or k.pop('collection', ''): raise RuntimeError('not supported by Xen3D: export_scene.fbx use_visible / use_active_collection / collection; select the objects and use use_selection=True')
    if object_types is not None: k['object_types'] = sorted(object_types)
    _write('fbx', filepath, use_selection, **k)


# ---- modes and selection ----
def _leave():
    o = _active()
    if S.mode == 'EDIT' and o is not None and o.type == 'ARMATURE':
        X.bones_finish(o.data); names = {n for n, _ in X.bone_names(o.data)}; o.data.__dict__.pop('_edit', None); s = S.bones_selected.get(o.data._h, {})
        for n in list(s): n in names or s.pop(n)
        S.touch()
@op('object.mode_set', 'ACTIVE')
def _(mode='OBJECT', toggle=False):
    o = _active(); ok = {'MESH': ('OBJECT', 'EDIT', 'SCULPT', 'VERTEX_PAINT', 'WEIGHT_PAINT', 'TEXTURE_PAINT'), 'ARMATURE': ('OBJECT', 'EDIT', 'POSE'), 'CURVE': ('OBJECT', 'EDIT'), 'SURFACE': ('OBJECT', 'EDIT'), 'FONT': ('OBJECT', 'EDIT'), 'CURVES': ('OBJECT', 'EDIT', 'SCULPT_CURVES')}.get(o.type, ('OBJECT',))
    if mode not in ok: raise TypeError(f'Converting py args to operator properties: enum "{mode}" not found in {ok}')
    if toggle and S.mode == mode: mode = 'OBJECT'
    if mode == S.mode: return DONE
    _leave(); S.mode = mode; S.selected[o._h] = True
@op('object.editmode_toggle', 'ACTIVE')
def _(): return _impl['object.mode_set'](mode='OBJECT' if S.mode == 'EDIT' else 'EDIT')
@op('object.posemode_toggle', 'ACTIVE')
def _(): return _impl['object.mode_set'](mode='OBJECT' if S.mode == 'POSE' else 'POSE')
def _pick(action, now, total): return {'SELECT': set(total), 'DESELECT': set(), 'INVERT': set(total) - set(now), 'TOGGLE': set() if now else set(total)}[action]
@op('object.select_all', 'OBJECT')
def _(action='TOGGLE'):
    v = [o._h for o in S.scene().objects if o.visible_get() and not o.hide_select]; new = _pick(action, [h for h in v if h in S.selected], v); S.selected.clear(); S.selected.update((h, True) for h in v if h in new)
@op('object.select_by_type', 'OBJECT')
def _(type='MESH', extend=False):
    if not extend: S.selected.clear()
    S.selected.update((o._h, True) for o in S.scene().objects if o.type == type)
@op('object.select_pattern', 'OBJECT')
def _(pattern='*', case_sensitive=False, extend=True):
    import fnmatch
    if not extend: S.selected.clear()
    S.selected.update((o._h, True) for o in S.scene().objects if (fnmatch.fnmatchcase if case_sensitive else lambda a, b: fnmatch.fnmatchcase(a.lower(), b.lower()))(o.name, pattern))
@op('object.hide_view_clear')
def _(select=True): [select and S.selected.setdefault(h, True) for h in S.hidden]; S.hidden.clear()
@op('object.hide_view_set')
def _(unselected=False): s = {o._h for o in _sel()}; S.hidden.update(h for h in S.doc.scene_objects() if (h in s) != unselected); [S.selected.pop(h, None) for h in S.hidden]


# ---- objects ----
@op('object.delete', 'OBJECT')
def _(use_global=False, confirm=True): s = _sel(); [_drop(o) for o in s]; S.touch(); return DONE if s else NO
@op('object.add')
@op('object.empty_add')
def _(type='PLAIN_AXES', radius=1.0, location=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1), align='WORLD', **k): o = _new_object('Empty', None, location, rotation, scale); o.empty_display_type = type if type != 'EMPTY' else 'PLAIN_AXES'; o.empty_display_size = radius
@op('object.light_add')
def _(type='POINT', radius=1.0, **k):
    l = _data().lights.new(type.title(), type); o = _new_object(type.title(), l, **k)
    if type == 'AREA': l.size = radius
    elif type != 'SUN': l.shadow_soft_size = radius
@op('object.camera_add')
def _(enter_editmode=False, **k): _new_object('Camera', _data().cameras.new('Camera'), **k)
@op('object.armature_add')
def _(radius=1.0, enter_editmode=False, **k):
    a = _data().armatures.new('Armature'); o = _new_object('Armature', a, **k); X.bone_new(a, 'Bone'); X.Struct(S.doc, a._h, ('bone', 'Bone'))._set('tail', [0.0, 0.0, radius])
    if enter_editmode: S.mode = 'EDIT'
@op('object.text_add')
def _(radius=1.0, enter_editmode=False, **k): c = _data().curves.new('Text', 'FONT'); c.size = radius; c.body = 'Text'; _new_object('Text', c, **k)
@op('object.duplicate', 'OBJECT')
def _(linked=False, mode=''):
    from ._scene import active_collection
    old = _sel(); act = _active(); made = {}
    for o in old:
        n = o.copy(); made[o] = n; d = o._get('data')
        if d is not None and not linked and not (o.type in ('LIGHT', 'CAMERA') and False): n._set('data', o.data.copy())
        for c in o.users_collection or (active_collection(),): c.objects.link(n)
    for o, n in made.items():
        if o.parent in made: n.parent = made[o.parent]; n.matrix_parent_inverse = o.matrix_parent_inverse
        for m in n.modifiers:
            t = m._get('object')
            if t and wrap(S.doc, t.h) in made: m._set('object', made[wrap(S.doc, t.h)])
    S.selected.clear(); S.selected.update((n._h, True) for n in made.values())
    if act in made: S.active = made[act]._h
    S.touch(); return DONE if made else NO
@op('object.duplicate_move', 'OBJECT')
def _(**k):
    r = _impl['object.duplicate'](**(k.get('OBJECT_OT_duplicate') or {}))
    for o in _sel(): o.location += Vector((k.get('TRANSFORM_OT_translate') or {}).get('value', (0, 0, 0)))
    S.touch(); return r
def _shift(o, m):
    """Moves the points of the object's data by `m`."""
    d = o.data
    if d is None: return
    if o.type == 'ARMATURE': d.transform(m)
    elif hasattr(d, 'transform'): d.transform(m)
@op('object.transform_apply', 'OBJECT')
def _(location=True, rotation=True, scale=True, properties=True, isolate_users=False, corrective_flip_normals=True):
    done = False
    for o in _sel():
        d = o.data
        if d is not None and o.type not in ('MESH', 'ARMATURE', 'CURVE', 'SURFACE', 'FONT', 'CURVES'):
            if location or rotation and o.type != 'EMPTY': raise RuntimeError(f"Error: Objects have no data to transform" if d is None else f"Error: Can't apply to a {o.type.lower()} object '{o.name}'")
            continue
        if d is None: raise RuntimeError('Error: Objects have no data to transform')
        if d.users > 1:
            if not isolate_users: raise RuntimeError(f"Error: Cannot apply to a multi user: Object \"{o.name}\", {type(d).__name__} \"{d.name}\", aborting")
            o.data = d = d.copy()
        l, r, s = o.matrix_basis.decompose(); s = Vector(s); R, SC = r.to_matrix().to_4x4(), Matrix.Diagonal((*o.scale, 1.0)); R = o.matrix_basis.to_3x3() @ SC.to_3x3().inverted_safe(); R = R.to_4x4(); T = Matrix.Translation(o.location)
        m = (T if location else Matrix()) @ (R if rotation else Matrix()) @ (SC if scale else Matrix())
        if not rotation and scale: m = (T if location else Matrix()) @ SC
        kids = [(c, o.matrix_world @ c.matrix_parent_inverse) for c in o.children if False]; _shift(o, m)
        if o.type == 'MESH' and corrective_flip_normals and m.to_3x3().determinant() < 0: X.mesh_flip(d)
        rest = (Matrix() if location else T) @ (Matrix() if rotation else R) @ (Matrix() if scale else SC)
        # Children keep their place: what left the parent's matrix goes into their inverse.
        gone = rest.inverted_safe() @ o.matrix_basis
        for c in o.children:
            if c.parent_type == 'OBJECT': c.matrix_parent_inverse = gone @ c.matrix_parent_inverse
        if location: o.location = (0, 0, 0)
        if rotation:
            o.rotation_euler = (0, 0, 0); o.rotation_quaternion = (1, 0, 0, 0); o.rotation_axis_angle = (0, 0, 1, 0)
        if scale: o.scale = (1, 1, 1)
        done = True
    S.touch(); return DONE if done else NO
@op('object.parent_set', 'OBJECT')
def _(type='OBJECT', xmirror=False, keep_transform=False):
    p = _active()
    if p is None: raise RuntimeError('Error: Operation requires an active object')
    if type not in ('OBJECT', 'ARMATURE', 'ARMATURE_NAME', 'ARMATURE_AUTO', 'BONE'): raise RuntimeError(f'not supported by Xen3D: object.parent_set type {type}')
    if type.startswith('ARMATURE') and p.type != 'ARMATURE': raise RuntimeError('Error: the active object must be an armature')
    for o in _sel():
        if o == p: continue
        w = o.matrix_world.copy(); o.parent = p; o.parent_type = 'OBJECT'
        if type == 'BONE':
            b = p.data.bones.active
            if b is None: raise RuntimeError('Error: No active bone')
            o.parent_type = 'BONE'; o.parent_bone = b.name; pb = p.pose.bones[b.name]; o.matrix_parent_inverse = (p.matrix_world @ pb.matrix @ Matrix.Translation((0, b.length, 0))).inverted_safe()
        else: o.matrix_parent_inverse = p.matrix_world.inverted_safe()
        if keep_transform: o.matrix_world = w
        if type.startswith('ARMATURE') and o.type == 'MESH':
            if not any(m.type == 'ARMATURE' and m.object == p for m in o.modifiers): o.modifiers.new(p.name, 'ARMATURE').object = p
            if type != 'ARMATURE':
                for b in p.data.bones: b.use_deform and b.name not in o.vertex_groups and o.vertex_groups.new(name=b.name)
            if type == 'ARMATURE_AUTO': X.automatic_weights(S.doc, o._h, p._h)
    S.touch()
@op('object.parent_clear', 'OBJECT')
def _(type='CLEAR'):
    for o in _sel():
        w = o.matrix_world.copy()
        if type == 'CLEAR_INVERSE': o.matrix_parent_inverse = Matrix(); continue
        o.parent = None; o.matrix_parent_inverse = Matrix()
        if type == 'CLEAR_KEEP_TRANSFORM': o.matrix_world = w
    S.touch()
@op('object.origin_set', 'OBJECT')
def _(type='GEOMETRY_ORIGIN', center='MEDIAN'):
    for o in _sel():
        if o.type != 'MESH': raise RuntimeError('not supported by Xen3D: object.origin_set on other than meshes')
        co = X.mesh_array(o.data, 'v.co').reshape(-1, 3)
        if not len(co): continue
        if type == 'ORIGIN_CURSOR': c = o.matrix_world.inverted_safe() @ S.scene().cursor.location
        elif type in ('ORIGIN_CENTER_OF_MASS', 'ORIGIN_CENTER_OF_VOLUME'): c = Vector(X.mesh_center(o.data, type.endswith('VOLUME')))
        else: c = Vector((co.min(0) + co.max(0)) / 2 if center == 'BOUNDS' else co.mean(0, dtype='f8'))
        o.data.transform(Matrix.Translation(-c))
        if type != 'GEOMETRY_ORIGIN':
            o.location = o.matrix_basis @ c
            for k in o.children: k.matrix_parent_inverse = Matrix.Translation(-c) @ k.matrix_parent_inverse
    S.touch()
@op('object.join', 'ACTIVE')
def _():
    a = _active(); rest = [o for o in _sel() if o != a and o.type == a.type]
    if a.type != 'MESH': raise RuntimeError(f'not supported by Xen3D: joining {a.type.lower()} objects')
    if a not in _sel(): raise RuntimeError('Error: Active object is not a selected mesh')
    m = a.data; inv = a.matrix_world.inverted_safe(); slots = list(X.material_slots(m)); groups = X.group_names(m); full = X.MeshData._of(m)
    if not slots and rest: slots = [None] if any(len(o.material_slots) for o in rest) else slots
    for o in rest:
        p = X.MeshData._of(o.data); x = inv @ o.matrix_world; X.mesh_transform(p, x)
        if x.to_3x3().determinant() < 0: X.mesh_flip(p)
        X.material_slots(p, [s.material._h if s.material else None for s in o.material_slots]); full._append(p)
    X.mesh_replace(m, full)
    for o in rest: _drop(o)  # their meshes stay behind without users, as in Blender
    S.touch()
@op('object.join_shapes', 'ACTIVE')
def _():
    a = _active(); n = len(a.data.vertices); done = False
    for o in _sel():
        if o == a or o.type != 'MESH' or len(o.data.vertices) != n: continue
        if a.data.shape_keys is None: a.shape_key_add(name='Basis', from_mix=False)
        k = a.shape_key_add(name=o.name, from_mix=False); X.mesh_assign(a.data, 'k.' + k.name, X.mesh_array(o.data, 'v.co')); done = True
    return DONE if done else NO
@op('object.convert', 'OBJECT')
def _(target='MESH', keep_original=False, **k):
    if target != 'MESH': raise RuntimeError(f'not supported by Xen3D: object.convert to {target}')
    for o in _sel():
        if o.type not in ('MESH', 'CURVE', 'SURFACE', 'FONT'): continue
        m = _data().meshes.new_from_object(o.evaluated_get(_ctx().evaluated_depsgraph_get())); n = o.copy() if keep_original else o; n._set('data', m); n.modifiers.clear()
        if keep_original: [c.objects.link(n) for c in o.users_collection]
    S.touch()
def _shade(f):
    s = [o for o in _sel() if o.type == 'MESH'] or [o for o in [_active()] if o and o.type == 'MESH']
    for o in s: f(o.data)
    S.touch(); return DONE if s else NO
@op('object.shade_smooth')
def _(keep_sharp_edges=True): return _shade(lambda m: (X.mesh_shade(m, True), keep_sharp_edges or X.mesh_remove_attribute(m, 'sharp_edge')))
@op('object.shade_flat')
def _(keep_sharp_edges=True): return _shade(lambda m: X.mesh_shade(m, False))
@op('object.shade_smooth_by_angle')
def _(angle=0.5235987901687622, keep_sharp_edges=True): return _shade(lambda m: X.shade_smooth_by_angle(m, angle, keep_sharp_edges))
@op('object.shade_auto_smooth')
def _(use_auto_smooth=True, angle=0.5235987901687622): return _shade(lambda m: X.shade_smooth_by_angle(m, angle, True) if use_auto_smooth else X.mesh_shade(m, False))


# ---- modifiers ----
@op('object.modifier_add', 'ACTIVE')
def _(type='SUBSURF', use_selected_objects=False): _active().modifiers.new(type.replace('_', ' ').title(), type)
@op('object.modifier_remove', 'ACTIVE')
def _(modifier='', **k): o = _active(); o.modifiers.remove(o.modifiers[modifier])
@op('object.modifier_apply', 'ACTIVE')
def _(modifier='', all_keyframes=False, merge_customdata=True, report=False, single_user=False, use_selected_objects=False):
    if S.mode == 'EDIT': raise RuntimeError('Error: Modifiers cannot be applied in edit mode')
    o = _active(); m = o.modifiers.get(modifier)
    if m is None: return NO
    if o.data.users > 1:
        if not single_user: raise RuntimeError('Error: Modifiers cannot be applied to multi-user data')
        o.data = o.data.copy()
    if o.type == 'MESH' and o.data.shape_keys is not None and m.type not in ('ARMATURE',): raise RuntimeError(f"Error: Modifier cannot be applied to a mesh with shape keys")
    if o.type == 'MESH' and not m.show_viewport: raise RuntimeError('Error: Modifier is disabled, skipping apply')
    if X.modifier_names(o)[0][0] != modifier: print("Info: Applied modifier was not first, result may not be as expected")
    from ._rna import forget
    X.apply_modifier(S.doc, o._h, modifier); forget(o, ('mod', modifier)); S.touch()
@op('object.modifier_move_to_index', 'ACTIVE')
def _(modifier='', index=0, **k): o = _active(); o.modifiers.move(o.modifiers.find(modifier), index)
@op('object.surfacedeform_bind', 'ACTIVE')
def _(modifier=''):
    """Binds, or lets go of what was bound."""
    o = _active(); m = X.Struct(S.doc, o._h, ('mod', modifier))
    if m._get('is_bound'): m._set('is_bound', False); [m._unset(k) for k in ('bind_rest', 'bind_target')]
    else: X.bind_modifier(S.doc, o._h, modifier)
    S.touch()
@op('object.correctivesmooth_bind', 'ACTIVE')
def _(modifier=''): X.bind_modifier(S.doc, _active()._h, modifier); S.touch()


# ---- vertex groups ----
@op('object.vertex_group_add', 'ACTIVE')
def _(): _active().vertex_groups.new(name='Group')
@op('object.vertex_group_remove', 'ACTIVE')
def _(all=False, all_unlocked=False): g = _active().vertex_groups; g.clear() if all else g.remove(g.active)
def _weights(f):
    m = _active().data; w = X.weights_array(m); X.set_weights(m, X.group_names(m), f(w)); S.touch()
@op('object.vertex_group_normalize_all', 'ACTIVE')
def _(**k): _weights(lambda w: w / np.where(w.sum(1, keepdims=True) > 0, w.sum(1, keepdims=True), 1))
@op('object.vertex_group_clean', 'ACTIVE')
def _(group_select_mode='ACTIVE', limit=0.0, keep_single=False):
    def f(w): i = _active().vertex_groups.active_index; k = w <= limit; k = k if group_select_mode == 'ALL' else k & (np.arange(w.shape[1]) == i); return np.where(k, 0, w)
    _weights(f)
@op('object.vertex_group_limit_total', 'ACTIVE')
def _(group_select_mode='ALL', limit=4): _weights(lambda w: w if w.shape[1] <= limit else np.where(w < np.sort(w, 1)[:, [-limit]], 0, w))


# ---- mesh primitives ----
def _prim(name, kind, args, calc_uvs=True, enter_editmode=False, align='WORLD', **k):
    """In edit mode a primitive joins the mesh being edited, as in Blender."""
    p = X.primitive(kind, args)
    if not calc_uvs: [X.mesh_remove_attribute(p, u) for u in X.mesh_uvs(p)[0]]
    if S.mode == 'EDIT' and _active().type == 'MESH':
        o = _active(); X.mesh_transform(p, o.matrix_world.inverted_safe() @ Matrix.LocRotScale(Vector(k.get('location', (0, 0, 0))), Euler(k.get('rotation', (0, 0, 0))), Vector([s or 1.0 for s in k.get('scale', (1, 1, 1))])))
        _select(o.data, lambda a: False); d = X.MeshData._of(o.data); n = X.mesh_counts(p); X.mesh_assign(p, 'v.select', np.ones(n[0], bool)); X.mesh_assign(p, 'e.select', np.ones(n[1], bool)); X.mesh_assign(p, 'p.select', np.ones(n[2], bool)); d._append(p); X.mesh_replace(o.data, d); return
    m = _data().meshes.new(name); X.mesh_replace(m, p); _new_object(name, m, **k)
    if enter_editmode: S.mode = 'EDIT'
@op('mesh.primitive_cube_add')
def _(size=2.0, **k): _prim('Cube', 'cube', {'size': size}, **k)
@op('mesh.primitive_plane_add')
def _(size=2.0, **k): _prim('Plane', 'plane', {'size': size}, **k)
@op('mesh.primitive_grid_add')
def _(size=2.0, x_subdivisions=10, y_subdivisions=10, **k): _prim('Grid', 'grid', {'x': x_subdivisions, 'y': y_subdivisions, 'size': size}, **k)
@op('mesh.primitive_uv_sphere_add')
def _(segments=32, ring_count=16, radius=1.0, **k): _prim('Sphere', 'uv_sphere', {'segments': segments, 'rings': ring_count, 'radius': radius}, **k)
@op('mesh.primitive_ico_sphere_add')
def _(subdivisions=2, radius=1.0, **k): _prim('Icosphere', 'ico_sphere', {'subdivisions': subdivisions, 'radius': radius}, **k)
@op('mesh.primitive_cylinder_add')
def _(vertices=32, radius=1.0, depth=2.0, end_fill_type='NGON', **k): _prim('Cylinder', 'cone', {'vertices': vertices, 'radius1': radius, 'radius2': radius, 'depth': depth, 'cap': end_fill_type}, **k)
@op('mesh.primitive_cone_add')
def _(vertices=32, radius1=1.0, radius2=0.0, depth=2.0, end_fill_type='NGON', **k): _prim('Cone', 'cone', {'vertices': vertices, 'radius1': radius1, 'radius2': radius2, 'depth': depth, 'cap': end_fill_type}, **k)
@op('mesh.primitive_circle_add')
def _(vertices=32, radius=1.0, fill_type='NOTHING', **k): _prim('Circle', 'circle', {'vertices': vertices, 'radius': radius, 'cap': fill_type}, **k)
@op('mesh.primitive_torus_add')
def _(major_radius=1.0, minor_radius=0.25, major_segments=48, minor_segments=12, mode='MAJOR_MINOR', abso_major_rad=1.25, abso_minor_rad=0.75, generate_uvs=True, **k):
    if mode == 'EXT_INT': minor_radius = (abso_major_rad - abso_minor_rad) / 2; major_radius = abso_minor_rad + minor_radius
    _prim('Torus', 'torus', {'major_segments': major_segments, 'minor_segments': minor_segments, 'major_radius': major_radius, 'minor_radius': minor_radius}, calc_uvs=generate_uvs, **k)


# ---- mesh edit mode ----
def _mesh(): return _active().data
def _edited():
    """The objects whose meshes are in edit mode: the active one, then the other selected ones; a shared mesh counts once."""
    a = _active(); out = [a]; seen = {a.data._h}
    for o in _sel():
        if o.type == 'MESH' and o.data._h not in seen: seen.add(o.data._h); out.append(o)
    return out
def _select(m, f):
    n = X.mesh_counts(m)
    for k, c in (('v.select', n[0]), ('e.select', n[1]), ('p.select', n[2])): X.mesh_assign(m, k, np.full(c, bool(f(k))))
def _picked(m, k): return np.nonzero(X.mesh_array(m, k))[0]
def _bm(name, m, **k):
    from bmesh import _bmesh_op
    return _bmesh_op(name, m, k)
@op('mesh.select_all', 'EDIT_MESH')
def _(action='TOGGLE'):
    m = _mesh(); now = X.mesh_array(m, 'v.select'); total = _pick(action, [1] if now.any() else [], [1])
    if action == 'INVERT':
        for k in ('v.select', 'e.select', 'p.select'): X.mesh_assign(m, k, ~X.mesh_array(m, k))
    else: _select(m, lambda k: bool(total))
@op('mesh.select_mode', 'EDIT_MESH')
def _(type='VERT', **k): S.scene().tool_settings.mesh_select_mode = [type == t for t in ('VERT', 'EDGE', 'FACE')]
@op('mesh.normals_make_consistent', 'EDIT_MESH')
def _(inside=False):
    m = _mesh(); f = _picked(m, 'p.select'); _bm('recalc_face_normals', m, faces=f)
    if inside: w = np.zeros(X.mesh_counts(m)[2], bool); w[f] = True; X.mesh_flip(m, w)
@op('mesh.flip_normals', 'EDIT_MESH')
def _(**k): m = _mesh(); X.mesh_flip(m, X.mesh_array(m, 'p.select'))
@op('mesh.remove_doubles', 'EDIT_MESH')
def _(threshold=1e-4, use_unselected=False, **k): m = _mesh(); _bm('remove_doubles', m, verts=_picked(m, 'v.select'), dist=threshold)
@op('mesh.quads_convert_to_tris', 'EDIT_MESH')
def _(quad_method='BEAUTY', ngon_method='BEAUTY'): m = _mesh(); _bm('triangulate', m, faces=_picked(m, 'p.select'), quad_method=quad_method, ngon_method=ngon_method)
@op('mesh.tris_convert_to_quads', 'EDIT_MESH')
def _(face_threshold=0.698132, shape_threshold=0.698132, uvs=False, vcols=False, seam=False, sharp=False, materials=False, **k): m = _mesh(); _bm('join_triangles', m, faces=_picked(m, 'p.select'), angle_face_threshold=face_threshold, angle_shape_threshold=shape_threshold, cmp_uvs=uvs, cmp_vcols=vcols, cmp_seam=seam, cmp_sharp=sharp, cmp_materials=materials)
@op('mesh.dissolve_limited', 'EDIT_MESH')
def _(angle_limit=0.0872665, use_dissolve_boundaries=False, delimit={'NORMAL'}): m = _mesh(); _bm('dissolve_limit', m, angle_limit=angle_limit, use_dissolve_boundaries=use_dissolve_boundaries, verts=_picked(m, 'v.select'), edges=_picked(m, 'e.select'), delimit=delimit)
@op('mesh.dissolve_degenerate', 'EDIT_MESH')
def _(threshold=1e-4): m = _mesh(); _bm('dissolve_degenerate', m, edges=_picked(m, 'e.select'), dist=threshold)
@op('mesh.delete', 'EDIT_MESH')
def _(type='VERT'): m = _mesh(); c = {'VERT': ('VERTS', 'v'), 'EDGE': ('EDGES', 'e'), 'FACE': ('FACES', 'p'), 'EDGE_FACE': ('EDGES_FACES', 'e'), 'ONLY_FACE': ('FACES_ONLY', 'p')}[type]; _bm('delete', m, **{{'v': 'verts', 'e': 'edges', 'p': 'faces'}[c[1]]: _picked(m, c[1] + '.select')}, context=c[0])
@op('mesh.fill_holes', 'EDIT_MESH')
def _(sides=4): m = _mesh(); _bm('holes_fill', m, edges=_picked(m, 'e.select'), sides=sides)
@op('mesh.subdivide', 'EDIT_MESH')
def _(number_cuts=1, smoothness=0.0, **k):
    if smoothness: raise RuntimeError('not supported by Xen3D: mesh.subdivide smoothness; use a subdivision surface modifier')
    m = _mesh(); _bm('subdivide_edges', m, edges=_picked(m, 'e.select'), cuts=number_cuts, use_grid_fill=True)
@op('mesh.faces_shade_smooth', 'EDIT_MESH')
def _(): m = _mesh(); X.mesh_assign(m, 'p.use_smooth', X.mesh_array(m, 'p.use_smooth') | X.mesh_array(m, 'p.select'))
@op('mesh.faces_shade_flat', 'EDIT_MESH')
def _(): m = _mesh(); X.mesh_assign(m, 'p.use_smooth', X.mesh_array(m, 'p.use_smooth') & ~X.mesh_array(m, 'p.select'))
def _edge_flag(key):
    def f(clear=False, use_verts=False): m = _mesh(); s = X.mesh_array(m, 'e.select'); a = X.mesh_array(m, key); X.mesh_assign(m, key, a & ~s if clear else a | s)
    return f
op('mesh.mark_seam', 'EDIT_MESH')(_edge_flag('e.use_seam')); op('mesh.mark_sharp', 'EDIT_MESH')(_edge_flag('e.use_edge_sharp'))
@op('mesh.separate')
def _(type='SELECTED'):
    from ._scene import active_collection
    for o in ([_active()] if S.mode == 'EDIT' else _sel()):
        if o.type != 'MESH': continue
        m = o.data
        for part in X.separate(m, type):
            d = _data().meshes.new(m.name); X.mesh_replace(d, part); n = o.copy(); n._set('data', d); [c.objects.link(n) for c in o.users_collection]; S.selected[n._h] = True
    S.touch()


# ---- UVs ----
def _uv(op, **k):
    """On the selected faces of every mesh in edit mode, as one job, so that all share the square."""
    todo = []
    for m in [o.data for o in _edited()]:
        if not X.mesh_array(m, 'p.select').any(): continue
        if not X.mesh_uvs(m)[0]:
            if op not in ('unwrap', 'smart_project', 'cube'): continue
            m.uv_layers.new(name='UVMap')
        todo.append(m)
    if not todo: return NO
    if len(todo) == 1: m = todo[0]; f = X.mesh_array(m, 'p.select'); X.uv_op(m, op, None if f.all() else f, k); return
    def key(m): return 'a.' + m.uv_layers.active.name
    def total(what, at=None): return np.concatenate([X.mesh_array(m, what) + (0 if at is None else at[i]) for i, m in enumerate(todo)])
    counts = [X.mesh_counts(m) for m in todo]; first = np.cumsum([0] + [c[0] for c in counts]); lv = total('l.vertex_index', first); size = total('p.loop_total'); end = np.cumsum(size)
    one = X.MeshData(total('v.co').reshape(-1, 3), [lv[e - n:e].tolist() for e, n in zip(end.tolist(), size.tolist())], total('e.vertices', first).reshape(-1, 2).tolist())
    X.mesh_assign(one, 'e.use_seam', total('e.use_seam')); X.mesh_add_attribute(one, 'UVMap', 'FLOAT2', 'CORNER'); X.mesh_assign(one, 'a.UVMap', np.concatenate([X.mesh_array(m, key(m)) for m in todo]))
    f = total('p.select').astype(bool); X.uv_op(one, op, None if f.all() else f, k); uv = X.mesh_array(one, 'a.UVMap').reshape(-1, 2); at = 0
    for m, c in zip(todo, counts): X.mesh_assign(m, key(m), uv[at:at + c[3]].ravel()); at += c[3]
@op('uv.smart_project', 'EDIT_MESH')
def _(correct_aspect=True, **k): return _uv('smart_project', **k)
@op('uv.cube_project', 'EDIT_MESH')
def _(correct_aspect=True, **k): return _uv('cube', **k)
_ROUND = {  # axes, signs and starting angle that put a mesh into the projector's space; measured
    ('VIEW_ON_EQUATOR', 'POLAR_ZX'): ((0, 2, 1), (-1, 1, 1), .5), ('VIEW_ON_EQUATOR', 'POLAR_ZY'): ((1, 2, 0), (-1, 1, -1), .5), ('VIEW_ON_POLES', 'POLAR_ZX'): ((0, 1, 2), (-1, -1, 1), .25),
    ('VIEW_ON_POLES', 'POLAR_ZY'): ((0, 1, 2), (-1, -1, 1), .5), ('ALIGN_TO_OBJECT', 'POLAR_ZX'): ((0, 1, 2), (-1, -1, 1), 0), ('ALIGN_TO_OBJECT', 'POLAR_ZY'): ((0, 1, 2), (-1, -1, 1), .25)}
def _round(ball, direction='VIEW_ON_EQUATOR', align='POLAR_ZX', pole='PINCH', seam=False, radius=1.0, correct_aspect=True, clip_to_bounds=False, scale_to_bounds=False):
    """Cylinder and sphere projection; each face is kept in one piece across the back seam."""
    if seam: raise RuntimeError('not supported by Xen3D: preserving seams in a cylinder or sphere projection')
    m = _mesh()
    if not X.mesh_uvs(m)[0]: m.uv_layers.new(name='UVMap')
    pick = X.mesh_array(m, 'p.select').astype(bool)
    if not pick.any(): return NO
    axes, signs, turn = _ROUND[direction, align]; loops = np.repeat(pick, X.mesh_array(m, 'p.loop_total')); face = np.repeat(np.arange(len(pick)), X.mesh_array(m, 'p.loop_total'))[loops]
    P = X.mesh_array(m, 'v.co').reshape(-1, 3)[X.mesh_array(m, 'l.vertex_index')[loops]][:, axes].astype('f8') * signs; r = np.hypot(P[:, 0], P[:, 1]); at_pole = r < 1e-5
    u = np.where(at_pole, .5, (np.arctan2(P[:, 0], -P[:, 1]) / math.tau + .5 + turn) % 1); u = np.where(u > 1 - 1e-6, 0, u); v = 1 - np.arccos(np.clip(P[:, 2] / np.maximum(np.linalg.norm(P, axis=1), 1e-30), -1, 1)) / math.pi if ball else (P[:, 2] / (1 if direction == 'ALIGN_TO_OBJECT' else radius) + 1) / 2  # as measured
    _, at = np.unique(face, return_inverse=True); n = at.max() + 1; ring = ~at_pole; i = np.flatnonzero(ring); i = i[np.lexsort((u[i], at[i]))]  # what lies below a gap of more than half a turn belongs on the far side
    gap = np.flatnonzero((at[i][1:] == at[i][:-1]) & (np.diff(u[i]) > .5 + 1e-6)); cut = np.full(n, -1.0); cut[at[i][gap]] = u[i][gap]; u = np.where(ring & (u <= cut[at]), u + 1, u)
    if pole == 'FAN': count = np.bincount(at[ring], minlength=n); u = np.where(at_pole & (count[at] > 0), (np.bincount(at[ring], u[ring], n) / np.maximum(count, 1))[at], u)
    uv = np.stack([u, v], 1)
    if scale_to_bounds: lo = uv.min(0); uv = (uv - lo) / np.maximum(uv.max(0) - lo, 1e-30)
    elif clip_to_bounds: uv = np.clip(uv, 0, 1)
    key = 'a.' + m.uv_layers.active.name; a = X.mesh_array(m, key).reshape(-1, 2).copy(); a[loops] = uv; X.mesh_assign(m, key, a.ravel())
@op('uv.cylinder_project', 'EDIT_MESH')
def _(**k): return _round(False, **k)
@op('uv.sphere_project', 'EDIT_MESH')
def _(**k): return _round(True, **k)
@op('uv.unwrap', 'EDIT_MESH')
def _(correct_aspect=True, use_subsurf_data=False, use_weights=False, weight_group='', weight_factor=1.0, use_original_bounds=False, **k):
    if use_subsurf_data or use_weights: raise RuntimeError('not supported by Xen3D: uv.unwrap use_subsurf_data / use_weights')
    return _uv('unwrap', **k)
@op('uv.pack_islands', 'EDIT_MESH')
def _(udim_source='CLOSEST_UDIM', **k): return _uv('pack', **k)
@op('uv.average_islands_scale', 'EDIT_MESH')
def _(**k): return _uv('average', **k)
@op('uv.minimize_stretch', 'EDIT_MESH')
def _(**k): return _uv('stretch', **{'iterations': 0, **k})
@op('uv.lightmap_pack')
def _(PREF_CONTEXT='SEL_FACES', PREF_PACK_IN_ONE=True, PREF_NEW_UVLAYER=False, PREF_BOX_DIV=12, PREF_MARGIN_DIV=0.1):
    """Every face its own island, laid flat at true size, then packed together."""
    edit = S.mode == 'EDIT'; todo = []
    for o in ([x for x in _sel() if x.type == 'MESH'] or [_active()]) if not edit else _edited():
        m = o.data
        if any(m == x[0] for x in todo): continue
        if PREF_NEW_UVLAYER or not X.mesh_uvs(m)[0]: m.uv_layers.active = m.uv_layers.new(name='UVMap')
        n = X.mesh_array(m, 'p.loop_total').astype('i8'); pick = X.mesh_array(m, 'p.select').astype(bool) if edit and PREF_CONTEXT == 'SEL_FACES' else np.ones(len(n), bool)
        if pick.any(): todo.append((m, n, pick))
    if not todo: return NO
    def flat(m, n):
        co = X.mesh_array(m, 'v.co').reshape(-1, 3)[X.mesh_array(m, 'l.vertex_index')].astype('f8'); start = np.cumsum(n) - n; face = np.repeat(np.arange(len(n)), n); a = co[start]; e = co[start + 1] - a; nor = X.mesh_array(m, 'p.normal').reshape(-1, 3)
        e -= nor * (e * nor).sum(1, keepdims=True); e /= np.maximum(np.linalg.norm(e, axis=1, keepdims=True), 1e-30); d = co - a[face]; return np.stack([(d * e[face]).sum(1), (d * np.cross(nor, e)[face]).sum(1)], 1)
    for group in [todo] if PREF_PACK_IN_ONE else [[t] for t in todo]:
        uv = []; size = []
        for m, n, pick in group: use = np.repeat(pick, n); uv.append(flat(m, n)[use]); size.append(n[pick])
        uv = np.concatenate(uv); size = np.concatenate(size); end = np.cumsum(size); one = X.MeshData(np.pad(uv, ((0, 0), (0, 1))), [list(range(b - a, b)) for a, b in zip(size.tolist(), end.tolist())], [])
        X.mesh_add_attribute(one, 'UVMap', 'FLOAT2', 'CORNER'); X.mesh_assign(one, 'a.UVMap', uv.ravel()); X.uv_op(one, 'pack', None, {'margin': PREF_MARGIN_DIV / 100, 'margin_method': 'FRACTION'}); uv = X.mesh_array(one, 'a.UVMap').reshape(-1, 2); at = 0
        for m, n, pick in group: use = np.repeat(pick, n); k = 'a.' + m.uv_layers.active.name; a = X.mesh_array(m, k).reshape(-1, 2).copy(); a[use] = uv[at:at + use.sum()]; at += use.sum(); X.mesh_assign(m, k, a.ravel())
@op('uv.select_all')
def _(action='TOGGLE'): return DONE  # UV selection follows the faces


# ---- poses ----
def _posed(selected=True): o = _active(); return [b for b in o.pose.bones if not selected or b.bone.select]
@op('pose.select_all', 'POSE')
def _(action='TOGGLE'): b = _posed(False); n = [x.name for x in b]; new = _pick(action, [x.name for x in b if x.bone.select], n); [setattr(x.bone, 'select', x.name in new) for x in b]
@op('armature.select_all', 'EDIT_ARM')
def _(action='TOGGLE'): b = list(_active().data.edit_bones); n = [x.name for x in b]; new = _pick(action, [x.name for x in b if x.select], n); [setattr(x, 'select', x.name in new) for x in b]
@op('pose.loc_clear', 'POSE')
def _(): [setattr(b, 'location', (0, 0, 0)) for b in _posed()]; S.touch()
@op('pose.scale_clear', 'POSE')
def _(): [setattr(b, 'scale', (1, 1, 1)) for b in _posed()]; S.touch()
@op('pose.rot_clear', 'POSE')
def _():
    for b in _posed(): b.rotation_euler = (0, 0, 0); b.rotation_quaternion = (1, 0, 0, 0); b.rotation_axis_angle = (0, 0, 1, 0)
    S.touch()
@op('pose.transforms_clear', 'POSE')
def _(): [_impl['pose.' + k + '_clear']() for k in ('loc', 'rot', 'scale')]
@op('pose.armature_apply', 'POSE')
def _(selected=False):
    """The pose becomes the rest pose."""
    o = _active(); a = o.data; S.touch(); keep = {b.name: (b.matrix.copy(), b.length) for b in o.pose.bones if not selected or b.bone.select}
    if selected and len(keep) != len(o.pose.bones): raise RuntimeError('not supported by Xen3D: pose.armature_apply(selected=True) with only some bones selected')
    old = {b.name: b.length for b in a.bones}
    for n, (m, _l) in keep.items():
        s = X.Struct(S.doc, a._h, ('bone', n)); l = old[n] * m.to_scale()[1]; h = m.to_translation(); r = m.to_3x3().normalized().to_4x4(); s._set('head', list(h)); s._set('tail', list(h + r.to_3x3() @ Vector((0, l, 0)))); s._set('roll', X.roll_from_matrix(r))
    for b in o.pose.bones: b.matrix_basis = Matrix()
    S.touch()


# ---- rendering ----
def _picture(path, rgba, lin):
    s = S.scene().render.image_settings; f = s.file_format; os.makedirs(os.path.dirname(path) or '.', exist_ok=True)
    deep = f in ('PNG', 'TIFF') and s.color_depth == '16'
    if deep or f in ('OPEN_EXR', 'OPEN_EXR_MULTILAYER', 'HDR'): X.write_float_picture(S.doc, path, lin, f if f != 'OPEN_EXR_MULTILAYER' else 'OPEN_EXR', s.color_mode, int(s.color_depth), s.exr_codec)
    elif f == 'FFMPEG': raise RuntimeError('not supported by Xen3D: rendering to video; render PNG frames')
    else: X.write_picture(path, rgba, f, s.color_mode, s.quality)
@op('render.render')
def _(animation=False, write_still=False, frame_start=0, frame_end=0, **k):
    from . import app, path as P
    sc = S.scene(); h = app.handlers
    if sc.camera is None: raise RuntimeError('Error: Cannot render, no camera')
    def one(p):
        h._run('render_pre', sc); t = time.perf_counter(); lin, px = _cropped(sc, *_draw(sc)); _result(lin); h._run('render_post', sc)
        if p: _picture(p, px, lin); h._run('render_write', sc); print(f"Saved: '{p}'")
        print(f'Time: {time.perf_counter() - t:.2f}s'); h._run('render_complete', sc)
    h._run('render_init', sc)
    if animation:
        f0 = sc.frame_current
        for f in range(frame_start or sc.frame_start, (frame_end or sc.frame_end) + 1, sc.frame_step): sc.frame_set(f); one(sc.render.frame_path(frame=f))
        sc.frame_set(f0); return DONE
    S.touch(); p = P.abspath(sc.render.filepath) if write_still else None
    if p and sc.render.use_file_extension and not p.lower().endswith(sc.render.file_extension) and not (sc.render.file_extension == '.jpg' and p.lower().endswith('.jpeg')): p += sc.render.file_extension
    one(p)
def _say(text):
    if text not in _said: _said.add(text); print(f'xen3d: {text}', file=sys.stderr)
_said = set()
def _draw(sc):
    """(linear, display) pictures by the scene's engine: path traced for Cycles, quicker ones for the other two."""
    e = sc.render.engine
    if e == 'BLENDER_EEVEE':
        n = min(sc.eevee.taa_render_samples, 64); _say(f'EEVEE is stood in for by the path tracer with {n} samples'); return X.render(S.doc, n, None, None, True)
    if e != 'BLENDER_WORKBENCH': return X.render(S.doc)
    s = sc.display.shading; r = sc.render; k = r.resolution_percentage / 100; w, h = max(int(r.resolution_x * k), 1), max(int(r.resolution_y * k), 1); _say('Workbench is stood in for by the raster preview')
    style = 'wire' if s.type == 'WIREFRAME' else 'albedo' if s.light == 'FLAT' else 'clay' if s.light == 'MATCAP' else 'material' if s.color_type in ('MATERIAL', 'TEXTURE') else 'solid'
    doc = S.doc
    if style == 'material' and s.color_type == 'MATERIAL':  # Workbench shows the viewport colour, not what the nodes say
        doc = doc.snapshot()
        for m in S.doc.list('Material'):
            t = wrap(doc, m).node_tree
            if t: t.nodes.clear()
    px = X.preview(doc, [{}], {'width': w, 'height': h, 'style': style, 'render': True, 'cavity': float(s.show_cavity), 'xray': s.xray_alpha if s.show_xray else 0.0, 'background': 'transparent' if r.film_transparent else [.05, .05, .05]})[0]
    from ._data import _to_linear
    lin = _to_linear(px.reshape(-1, 4) / 255).reshape(h, w, 4); lin[..., :3] *= lin[..., 3:]; return lin.astype('f4'), px
def _cropped(sc, *pictures):
    """With a border and `use_crop_to_border` the picture is the border's part only; without, the rest stays empty."""
    r = sc.render
    if not (r.use_border and r.use_crop_to_border): return pictures
    h, w = pictures[0].shape[:2]; f = lambda v, n: int(min(max(v, 0), 1) * n + 1e-5); x0, x1, y0, y1 = f(r.border_min_x, w), f(r.border_max_x, w), f(r.border_min_y, h), f(r.border_max_y, h)
    return pictures if x0 >= x1 or y0 >= y1 else tuple(np.ascontiguousarray(p[y0:y1, x0:x1]) for p in pictures)
def _result(lin):
    """The last picture stays readable as bpy.data.images['Render Result']."""
    d = _data().images; i = d.get('Render Result'); h, w = lin.shape[:2]
    if i is None or tuple(i.size) != (w, h):
        if i is not None: _drop(i)
        i = d.new('Render Result', w, h, alpha=True, float_buffer=True); i.alpha_mode = 'PREMUL'
    X.image_set_pixels(S.doc, i._h, lin)
@op('object.bake', 'ACTIVE')
def _(**k): return _bake(**k)
def _bake(type='COMBINED', pass_filter=None, save_mode='INTERNAL', target='IMAGE_TEXTURES', filepath='', width=512, height=512, uv_layer='', use_automatic_name=False, use_split_materials=False, cage_object='', **k):
    """Bakes into the active image node of the active object's materials."""
    if save_mode != 'INTERNAL' or target != 'IMAGE_TEXTURES': raise RuntimeError('not supported by Xen3D: object.bake to external files or vertex colours; bake to an image and save it')
    b = S.scene().render.bake; o = _active()
    if o.type != 'MESH': raise RuntimeError(f'Error: Object "{o.name}" is not a mesh')
    names = {'use_selected_to_active', 'cage_extrusion', 'max_ray_distance', 'use_cage', 'use_clear', 'margin', 'margin_type', 'normal_space', 'normal_r', 'normal_g', 'normal_b'}; old = {n: b._get(n) for n in names | {'use_pass_direct', 'use_pass_indirect', 'use_pass_color', 'use_pass_emit', 'use_pass_diffuse', 'use_pass_glossy', 'use_pass_transmission', 'cage_object'}}
    try:
        for n in names & k.keys(): b._set(n, k[n])
        if cage_object: b._set('cage_object', _data().objects[cage_object])
        if pass_filter is not None:
            for p in ('DIRECT', 'INDIRECT', 'COLOR', 'EMIT', 'DIFFUSE', 'GLOSSY', 'TRANSMISSION'): b._set('use_pass_' + p.lower(), p in pass_filter)
        sources = [x._h for x in _sel() if x != o and x.type == 'MESH'] if b.use_selected_to_active else []
        if b.use_selected_to_active and not sources: raise RuntimeError('Error: No valid selected objects')
        img = None
        for s in o.material_slots:
            if s.material is None: continue
            n = s.material.node_tree.nodes.active if s.material.node_tree else None; i = getattr(n, 'image', None) if n is not None else None
            if i is None: raise RuntimeError(f'Error: No active image found in material "{s.material.name}" ({s._i}) for object "{o.name}"')
            if img is not None and img != i: raise RuntimeError('not supported by Xen3D: object.bake into several images at once; bake one material at a time')
            img = i
        if img is None: raise RuntimeError(f'Error: No active image found, add a material or bake to an external file')
        S.touch(); w, h = img.size; data = img.colorspace_settings.is_data or img.is_float
        lin = None if b.use_clear else np.array(img.pixels[:], 'f4')
        if lin is not None and not data: from ._data import _to_linear; lin = _to_linear(lin)
        px, _covered, (texels, covered, missed, over) = X.bake(S.doc, type, o._h, sources, w, h, lin, uv_layer); px = px.ravel()
        if not data: from ._data import _to_srgb; px = _to_srgb(px)
        img.pixels.foreach_set(px)
        if texels == 0: raise RuntimeError(f'Error: nothing was baked: the UV map of "{o.name}" covers no texel')
    finally:
        for n, v in old.items(): b._set(n, wrap(S.doc, v.h) if isinstance(v, X.Handle) else v)
