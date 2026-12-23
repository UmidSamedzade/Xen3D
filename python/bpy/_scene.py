"""Scene, view layers, the evaluated copy (depsgraph) and what headless Blender has of a window context."""
import _xen3d as X
from mathutils import Vector, Matrix
from . import _state as S
from ._rna import impl, cls, wrap, sub, free, bpy_prop_collection, EmptyCollection, info

def settings(name, doc=None): return sub(cls(name), X.Struct(doc or S.doc), ('settings', name))
def _need(v, name, what):
    if v is not None and not (isinstance(v, X.Struct) and isinstance(v, cls(name))): raise TypeError(f'bpy_struct: item.attr = val: {what} expected a {name} type, not {type(v).__name__}')


@impl('Scene')
class Scene:
    id_data = property(lambda self: self); users = 1; id_type = 'SCENE'; library = None; animation_data = None; use_nodes = True
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): self._set('name', v)
    name_full = name
    def _repr_path(self): return ''
    def __repr__(self): return f"bpy.data.scenes['{self.name}']"
    def animation_data_create(self): raise X.Error('not supported by Xen3D: animation of scene properties')
    @property
    def camera(self): v = self._get('camera'); return wrap(self._doc, v.h) if v else None
    @camera.setter
    def camera(self, o): _need(o, 'Object', 'Scene.camera'); self._set('camera', o)
    @property
    def world(self): v = self._get('world'); return wrap(self._doc, v.h) if v else None
    @world.setter
    def world(self, w): _need(w, 'World', 'Scene.world'); self._set('world', w)
    collection = property(lambda self: wrap(self._doc, self._get('collection').h))
    objects = property(lambda self: SceneObjects(self._doc)); view_layers = property(lambda self: ViewLayers())
    @property
    def frame_current(self): return self._get('frame_current')
    @frame_current.setter
    def frame_current(self, f): self.frame_set(int(f))
    @property
    def frame_float(self): return self._get('frame_float')
    @frame_float.setter
    def frame_float(self, f): self.frame_set(int(f // 1), subframe=f % 1)
    frame_current_final = frame_float
    @property
    def frame_subframe(self): return self._get('frame_subframe')
    @frame_subframe.setter
    def frame_subframe(self, f): self.frame_set(self.frame_current, subframe=f)
    def frame_set(self, frame, subframe=0.0):
        from . import app
        S.doc.frame = frame + subframe; app.handlers._run('frame_change_pre', self); S.touch(); app.handlers._run('frame_change_post', self)
    def ray_cast(self, depsgraph, origin, direction, distance=1.70141e+38):
        """Nearest hit over all visible objects, in world space."""
        best = (False, Vector((0, 0, 0)), Vector((0, 0, 0)), -1, None, Matrix()); far = distance; origin = Vector(origin); d = Vector(direction).normalized()
        for o in depsgraph.objects:
            if o.type != 'MESH' or not len(o.data.polygons): continue
            m = o.matrix_world.copy(); inv = m.inverted_safe(); a = inv @ origin; b = inv.to_3x3() @ d; k = b.length; hit, p, n, i = o.ray_cast(a, b, far * k)
            if not hit: continue
            p = m @ p; t = (p - origin).length
            if t <= far: far = t; best = (True, p, (inv.to_3x3().transposed() @ n).normalized(), i, o.original, m)
        return best
    def statistics(self, view_layer): m = [o.evaluated_get(depsgraph(None)).data for o in self.objects if o.type == 'MESH']; c = [X.mesh_counts(x) for x in m]; return f'Objects {len(self.objects)} | Verts {sum(x[0] for x in c):,} | Faces {sum(x[2] for x in c):,}'
    def uvedit_aspect(self, object): return Vector((1, 1))
    def update_render_engine(self): pass
    def sequence_editor_create(self): raise X.Error('not supported by Xen3D: the video sequencer')
    timeline_markers = property(lambda self: EmptyCollection('Scene.timeline_markers')); keying_sets = property(lambda self: EmptyCollection('Scene.keying_sets')); sequence_editor = rigidbody_world = compositing_node_group = None
    render = property(lambda self: settings('RenderSettings', self._doc)); cycles = property(lambda self: settings('CyclesRenderSettings', self._doc)); eevee = property(lambda self: settings('SceneEEVEE', self._doc)); view_settings = property(lambda self: settings('ColorManagedViewSettings', self._doc)); display_settings = property(lambda self: settings('ColorManagedDisplaySettings', self._doc))
    unit_settings = property(lambda self: settings('UnitSettings', self._doc)); tool_settings = property(lambda self: settings('ToolSettings', self._doc)); display = property(lambda self: settings('SceneDisplay', self._doc)); cursor = property(lambda self: settings('View3DCursor', self._doc)); cycles_curves = property(lambda self: settings('CyclesCurveRenderSettings', self._doc)); sequencer_colorspace_settings = property(lambda self: settings('ColorManagedSequencerColorspaceSettings', self._doc))


@impl('RenderSettings')
class RenderSettings:
    image_settings = property(lambda self: settings('ImageFormatSettings', self._doc)); bake = property(lambda self: settings('BakeSettings', self._doc)); ffmpeg = property(lambda self: settings('FFmpegSettings', self._doc)); views = stereo_views = property(lambda self: EmptyCollection('RenderSettings.views')); has_multiple_engines = True; is_movie_format = property(lambda self: self.image_settings.file_format == 'FFMPEG')
    file_extension = property(lambda self: {'JPEG': '.jpg', 'OPEN_EXR': '.exr', 'OPEN_EXR_MULTILAYER': '.exr', 'TARGA': '.tga', 'TIFF': '.tif', 'BMP': '.bmp', 'WEBP': '.webp', 'HDR': '.hdr'}.get(self.image_settings.file_format, '.png'))
    def frame_path(self, frame=-2147483648, preview=False, view=''):
        from . import path
        import re
        f = S.scene().frame_current if frame == -2147483648 else frame; p = path.abspath(self.filepath); d, b = p.replace('\\', '/').rpartition('/')[::2]; sep = p[:len(d) + 1] if d or p[:1] in '/\\' else ''
        b = re.sub('#+', lambda m: str(f).zfill(len(m[0])), b, 1) if '#' in b else f'{b}{f:04d}'; e = self.file_extension
        return sep + (b if not self.use_file_extension or b.lower().endswith(e) else b + e)
_DEPTHS = {'PNG': ('8', '16'), 'TIFF': ('8', '16'), 'DPX': ('8', '10', '12', '16'), 'JPEG2000': ('8', '12', '16'), 'OPEN_EXR': ('16', '32'), 'OPEN_EXR_MULTILAYER': ('16', '32'), 'HDR': ('32',), 'CINEON': ('10',), 'AVIF': ('8', '10', '12')}
@impl('ImageFormatSettings')
class ImageFormatSettings:
    """Depth and channels follow the format: what it cannot hold becomes the most it can."""
    def _depths(self): return _DEPTHS.get(self.file_format, ('8',))
    def _modes(self): return ('BW', 'RGB') if self.file_format in ('JPEG', 'HDR', 'CINEON') else ('BW', 'RGB', 'RGBA')
    file_format = property(lambda self: self._get('file_format'))
    @file_format.setter
    def file_format(self, v):
        self._set('file_format', v); d, m = self._depths(), self._modes()
        if self._get('color_depth') not in d: self._set('color_depth', d[-1])
        if self._get('color_mode') not in m: self._set('color_mode', m[-1])
    def _pick(self, name, v, items):
        if v not in items: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {items}')
        self._set(name, v)
    color_depth = property(lambda self: self._get('color_depth'), lambda self, v: self._pick('color_depth', v, self._depths()))
    color_mode = property(lambda self: self._get('color_mode'), lambda self, v: self._pick('color_mode', v, self._modes()))
_CONTRAST = ('Very High Contrast', 'High Contrast', 'Medium High Contrast', 'Medium Contrast', 'Medium Low Contrast', 'Low Contrast', 'Very Low Contrast')
@impl('ColorManagedViewSettings')
class ColorManagedViewSettings:
    """The looks on offer depend on the view transform."""
    def _looks(self): return ('None', 'AgX - Punchy', 'AgX - Greyscale', *(f'AgX - {c.replace("Medium Contrast", "Base Contrast")}' for c in _CONTRAST)) if self.view_transform == 'AgX' else ('None', *_CONTRAST)
    look = property(lambda self: self._get('look') or 'None')
    @look.setter
    def look(self, v):
        if v not in self._looks(): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {self._looks()}')
        self._set('look', v)
@impl('SceneDisplay')
class SceneDisplay: shading = property(lambda self: settings('View3DShading', self._doc))
@impl('CyclesRenderSettings')
class CyclesRenderSettings: pass


class SceneObjects(bpy_prop_collection):
    _what = 'SceneObjects'
    def __init__(self, d): self._d = d
    def _items(self): return [wrap(self._d, h) for h in self._d.scene_objects()]


class ViewLayers(bpy_prop_collection):
    _what = 'ViewLayers'
    def _items(self): return [view_layer()]
    def new(self, name): raise X.Error('not supported by Xen3D: more than one view layer')
    def remove(self, layer): raise RuntimeError('Error: the last view layer cannot be removed')


def view_layer(): return settings('ViewLayer')


@impl('ViewLayer')
class ViewLayer:
    name = property(lambda self: self._get('name') or 'ViewLayer', lambda self, v: self._set('name', v) and None); id_data = property(lambda self: S.scene())
    objects = property(lambda self: LayerObjects()); layer_collection = property(lambda self: LayerColl(S.scene().collection)); depsgraph = property(lambda self: depsgraph()); cycles = property(lambda self: settings('CyclesRenderLayerSettings', self._doc)); eevee = property(lambda self: settings('ViewLayerEEVEE', self._doc))
    aovs = property(lambda self: EmptyCollection('ViewLayer.aovs')); lightgroups = property(lambda self: EmptyCollection('ViewLayer.lightgroups')); material_override = world_override = None
    def update(self): S.touch()
    @property
    def active_layer_collection(self): return LayerColl(active_collection())
    @active_layer_collection.setter
    def active_layer_collection(self, c): S.active_collection = c.collection._h
    def __repr__(self): return f"bpy.data.scenes['{S.scene().name}'].view_layers[\"{self.name}\"]"


def active_collection():
    """The collection new objects go to: the chosen one, else the first below the scene, else the scene's own."""
    r = S.scene().collection
    if S.active_collection is not None and X.Struct(S.doc, S.active_collection)._alive(): return wrap(S.doc, S.active_collection)
    c = r.children; return c[0] if len(c) else r


class LayerObjects(bpy_prop_collection):
    _what = 'LayerObjects'
    def _items(self): return [wrap(S.doc, h) for h in S.doc.scene_objects()]
    @property
    def active(self): return wrap(S.doc, S.active) if S.active is not None and X.Struct(S.doc, S.active)._alive() else None
    @active.setter
    def active(self, o):
        _need(o, 'Object', 'LayerObjects.active')
        if o is not None and o._h not in S.doc.scene_objects(): raise RuntimeError(f"Error: Object '{o.name}' can't be selected because it is not in View Layer 'ViewLayer'!")
        S.active = o._h if o is not None else None
    selected = property(lambda self: selected())


class LayerColl:
    """`exclude` hides a whole collection from the view layer; it is kept as the collection's visibility."""
    def __init__(self, c): self.collection = c
    name = property(lambda self: self.collection.name)
    @property
    def children(self): return LayerColls(self.collection)
    @property
    def exclude(self): return bool(self.collection._custom_get('_xen:exclude'))
    @exclude.setter
    def exclude(self, v): self.collection._custom_set('_xen:exclude', bool(v)); self.collection.hide_viewport = self.collection.hide_render = bool(v)
    @property
    def hide_viewport(self): return self.collection.hide_viewport
    @hide_viewport.setter
    def hide_viewport(self, v): self.collection.hide_viewport = v
    holdout = indirect_only = False; is_visible = property(lambda self: not self.hide_viewport)
    def visible_get(self): return self.is_visible
    def has_objects(self): return len(self.collection.objects) > 0
    def __eq__(self, o): return isinstance(o, LayerColl) and o.collection == self.collection
    __hash__ = None
class LayerColls(bpy_prop_collection):
    _what = 'LayerCollection.children'
    def __init__(self, c): self._c = c
    def _items(self): return [LayerColl(c) for c in self._c.children]


def selected(): order = S.doc.scene_objects(); return [wrap(S.doc, h) for h in order if h in S.selected]


# ---- depsgraph ----
class Depsgraph:
    """The scene with modifiers applied. Objects are evaluated when their data is asked for."""
    mode = 'VIEWPORT'
    def __init__(self, render=False): self._r = render; self.mode = 'RENDER' if render else 'VIEWPORT'
    def _eval_doc(self): return S.evaluated(self._r)
    def update(self): S.touch()
    scene = property(lambda self: S.scene()); view_layer = property(lambda self: view_layer()); scene_eval = scene; view_layer_eval = view_layer
    @property
    def objects(self): d = self._eval_doc(); return [o for h in d.scene_objects() if (o := wrap(d, h)) and h not in S.hidden and not (o.hide_render if self._r else o.hide_viewport)]
    ids = property(lambda self: self.objects); updates = property(lambda self: [])
    object_instances = property(lambda self: [Instance(self, *x) for x in X.shown(S.doc, self._r)] if any(o.instance_type != 'NONE' for o in S.scene().objects) else [Instance(self, o._h, None, (), 0.0) for o in self.objects])
    def id_eval_get(self, id): return id.evaluated_get(self)
    def id_type_updated(self, t): return True
    def debug_tag_update(self): pass
class Instance:
    show_self = True; show_particles = False; particle_system = None; uv = orco = Vector((0, 0, 0)).freeze()
    def __init__(self, dg, h, m, path, rnd):
        self.object = wrap(S.evaluated(dg._r), h); self.is_instance = bool(path); self.matrix_world = Matrix((m[:4], m[4:8], m[8:12], m[12:])) if m else self.object.matrix_world.copy()
        self.instance_object = self.object if path else None; self.parent = wrap(self.object._doc, path[-1][0]) if path else None; self._path = path; self.random_id = int(rnd * 4294967295) & 0xffffffff if path else 0
        self.persistent_id = tuple([p[1] for p in reversed(path)] + [2147483647] * (8 - len(path)))[:8] if path else (0,) * 8
def depsgraph(render=False): return Depsgraph(bool(render))


# ---- context ----
class Context:
    """`bpy.context`. Values set by temp_override take the place of the real ones."""
    _over = {}
    scene = property(lambda self: S.scene()); view_layer = property(lambda self: view_layer()); collection = property(lambda self: active_collection()); layer_collection = property(lambda self: LayerColl(active_collection()))
    blend_data = property(lambda self: __import__('bpy').data); engine = property(lambda self: S.scene().render.engine); tool_settings = property(lambda self: S.scene().tool_settings); preferences = property(lambda self: preferences())
    window = property(lambda self: free('Window', _scene=S.scene())); window_manager = property(lambda self: __import__('bpy').data.window_managers[0]); workspace = property(lambda self: None); screen = property(lambda self: free('Screen', name='Layout') if False else None)
    area = region = space_data = region_data = region_popup = gizmo_group = asset = None
    def _active(self): return LayerObjects().active
    object = property(_active); active_object = property(_active)
    view_layer_objects = property(lambda self: LayerObjects())
    def _sel(self): return selected()
    selected_objects = property(_sel); selected_editable_objects = property(_sel)
    visible_objects = property(lambda self: [o for o in S.scene().objects if o.visible_get()]); selectable_objects = visible_objects; editable_objects = visible_objects; scene_collection = property(lambda self: S.scene().collection)
    @property
    def objects_in_mode(self): return [self.object] if S.mode != 'OBJECT' and self.object else []
    @property
    def edit_object(self): return self.object if S.mode == 'EDIT' else None
    @property
    def mode(self):
        t = self.object.type if self.object else ''; return 'OBJECT' if S.mode == 'OBJECT' else f'EDIT_{t}' if S.mode == 'EDIT' else 'PAINT_' + S.mode[:-6] if S.mode.endswith('_PAINT') else S.mode
    def _bones(self, get): o = self.object; return get(o) if o and o.type == 'ARMATURE' else None
    active_bone = property(lambda self: self._bones(lambda o: o.data.edit_bones.active if S.mode == 'EDIT' else o.data.bones.active)); active_pose_bone = property(lambda self: self._bones(lambda o: o.pose.bones.get(S.active_bone.get(o.data._h) or '')))
    selected_pose_bones = property(lambda self: self._bones(lambda o: [b for b in o.pose.bones if b.bone.select])); visible_pose_bones = property(lambda self: self._bones(lambda o: list(o.pose.bones))); selected_bones = selected_editable_bones = property(lambda self: self._bones(lambda o: [b for b in o.data.edit_bones if b.select]))
    material = property(lambda self: self.object.active_material if self.object else None)
    def evaluated_depsgraph_get(self): S.fresh(); return depsgraph()
    def temp_override(self, *, window=None, screen=None, area=None, region=None, **kw): return _Override(kw)
    def copy(self): return {k: getattr(self, k) for k in ('scene', 'view_layer', 'collection', 'object', 'active_object', 'selected_objects', 'mode', 'window', 'area')}
    def __getattribute__(self, n):
        o = Context._over
        return o[n] if n in o else object.__getattribute__(self, n)
    def __getattr__(self, n):
        from ._rna import nearest
        raise AttributeError(f"'Context' object has no attribute '{n}'{nearest(n, [k for k in dir(Context) if k[0] != '_'])}")
    def __setattr__(self, n, v): raise AttributeError(f'bpy_struct: attribute "{n}" from "Context" is read-only')


class _Override:
    """Selection and active object really change inside the block, so that operators follow."""
    def __init__(self, kw): self._kw = kw
    def __enter__(self):
        kw = self._kw; self._old = (dict(Context._over), dict(S.selected), S.active); Context._over = {**Context._over, **kw}
        a = kw.get('active_object', kw.get('object')); s = kw.get('selected_editable_objects', kw.get('selected_objects'))
        if a is not None: S.active = a._h
        if s is not None: S.selected.clear(); S.selected.update((o._h, True) for o in s)
        return context
    def __exit__(self, *a):
        over, sel, act = self._old; Context._over = over; alive = lambda h: h is not None and X.Struct(S.doc, h)._alive()
        S.selected.clear(); S.selected.update((h, True) for h in sel if alive(h)); S.active = act if alive(act) else None
context = Context()


# ---- preferences ----
_prefs = {}
def preferences():
    if not _prefs: _prefs['p'] = free('Preferences')
    return _prefs['p']
def _part(name): return property(lambda self: _prefs.setdefault(name, None) or _prefs.__setitem__(name, free(name)) or _prefs[name])


@impl('Preferences')
class Preferences:
    filepaths = _part('PreferencesFilePaths'); edit = _part('PreferencesEdit'); view = _part('PreferencesView'); system = _part('PreferencesSystem'); inputs = _part('PreferencesInput'); experimental = _part('PreferencesExperimental'); apps = _part('PreferencesApps')
    addons = property(lambda self: ADDONS)


class Addons(bpy_prop_collection):
    """The add-ons whose features are built in, and any a script enables."""
    _what = 'Addons'
    def __init__(self): self._n = ['cycles', 'io_scene_fbx', 'io_scene_gltf2', 'io_anim_bvh', 'io_curve_svg', 'io_mesh_uv_layout', 'bl_pkg', 'rigify']
    def _names(self): return self._n
    def _items(self): return [Addon(n) for n in self._n]
class Addon:
    def __init__(self, n): self.module = self.name = n
    preferences = property(lambda self: CYCLES if self.module == 'cycles' else None)
ADDONS = Addons()


class CyclesPreferences:
    """Devices of the renderer. Any backend may be chosen; the GPU path of Xen3D uses what the machine has."""
    compute_device_type = 'NONE'; peer_memory = metalrt = False; kernel_optimization_level = 'FULL'
    def __init__(self): self._d = None
    @property
    def devices(self):
        if self._d is None: self._d = [Device('CPU', 'CPU', True)] + [Device(n, k, True) for n, k in X.gpu_devices()]
        return self._d
    def get_devices(self): return self.devices
    def refresh_devices(self): self._d = None; return self.devices
    def get_devices_for_type(self, t): return [d for d in self.devices if d.type in (t, 'CPU')]
    def get_device_types(self, context=None): return [('NONE', 'None', '', 0)] + [(k, k, '', i + 1) for i, k in enumerate(dict.fromkeys(d.type for d in self.devices if d.type != 'CPU'))]
    def has_active_device(self): return any(d.use for d in self.devices if d.type != 'CPU')
class Device:
    def __init__(self, n, t, use): self.name, self.type, self.use, self.id = n, t, use, f'{t}_{n}'
CYCLES = CyclesPreferences()
