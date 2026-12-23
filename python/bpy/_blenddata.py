"""`bpy.data`: every list of datablocks."""
import os
import _xen3d as X
from . import _state as S
from . import _comp
from ._rna import cls, wrap, sub, free, bpy_prop_collection, EmptyCollection, forget, nearest, info


def _need(v, name, what):
    if not isinstance(v, X.Struct) or not isinstance(v, cls(name)): raise TypeError(f'{what}: expected a {name} type, not {type(v).__name__}')
    return v


class Blocks(bpy_prop_collection):
    """Datablocks of one kind, sorted by name."""
    def __init__(self, kind, what, rna=None): self._k, self._what, self._rna = kind, what, rna or kind
    def __len__(self): return S.doc.count(self._k) if self._k not in ('Collection', 'Curve') else len(self._hs())
    def _hs(self): return S.doc.list(self._k)
    def _names(self): return [X.Struct(S.doc, h)._get('name') for h in self._hs()]
    def _items(self): return [wrap(S.doc, h) for h in self._hs()]
    def _at(self, i):
        h = self._hs()
        if not -len(h) <= i < len(h): raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {len(h)}')
        return wrap(S.doc, h[i])
    def _named(self, k): h = S.doc.find(self._k, k); return wrap(S.doc, h) if h is not None else None
    def __contains__(self, k): return self._named(k) is not None if isinstance(k, str) else isinstance(k, X.Struct) and k._alive() and k._h in self._hs()
    def __iter__(self): return iter(self._items())
    def tag(self, value):
        for x in self._items(): x.tag = value
    def new(self, name): return wrap(S.doc, S.doc.create(self._k, name))
    def remove(self, x, do_unlink=True, do_id_user=True, do_ui_user=True):
        _need(x, self._rna, f'{self._what}.remove()')
        if not do_unlink and x.users: raise RuntimeError(f"Error: {type(x).__name__} '{x.name}' must have zero users to be removed, found {x.users} (try with do_unlink=True parameter)")
        drop(x)


def drop(x):
    h = x._h; S.doc.remove(h); S.fake_users.discard(h)
    for g in list(S.selected):
        if not X.Struct(S.doc, g)._alive(): S.selected.pop(g)
    if S.active is not None and not X.Struct(S.doc, S.active)._alive(): S.active = None; S.mode = 'OBJECT'
    if S.active_collection == h: S.active_collection = None


class Objects(Blocks):
    def new(self, name, object_data):
        if object_data is not None and (not isinstance(object_data, X.Struct) or object_data._h is None): raise TypeError(f'BlendDataObjects.new(): error with argument 2, "object_data" - Function.object_data expected a ID type, not {type(object_data).__name__}')
        return wrap(S.doc, S.doc.create('Object', name, '', None if object_data is None else object_data._h))
class Meshes(Blocks):
    def new_from_object(self, object, preserve_all_data_layers=False, depsgraph=None):
        o = object; m = self.new(o.data.name if o.data else o.name)
        src = o.data if o._doc is not S.doc and o.type == 'MESH' else X.eval_mesh(o._doc, o._h) if o.type != 'MESH' or depsgraph is not None else o.data
        X.mesh_replace(m, src)
        if o.type == 'MESH' and o._doc is S.doc and depsgraph is None: X.key_clear(m)
        return m
class Lights(Blocks):
    def new(self, name, type):
        if type not in ('POINT', 'SUN', 'SPOT', 'AREA'): raise TypeError(f'BlendDataLights.new(): error with argument 2, "type" -  enum "{type}" not found in (\'POINT\', \'SUN\', \'SPOT\', \'AREA\')')
        return wrap(S.doc, S.doc.create('Light', name, type))
class Curves(Blocks):
    def __init__(self, what, kinds, rna): super().__init__('Curve', what, rna); self._kinds = kinds
    def _hs(self): return [h for h in S.doc.list('Curve') if X.Struct(S.doc, h)._get('kind') in self._kinds]
    def _named(self, k): h = S.doc.find('Curve', k); return wrap(S.doc, h) if h in self._hs() else None
    def new(self, name, type=None):
        c = wrap(S.doc, S.doc.create('Curve', name, 'HAIR' if 'HAIR' in self._kinds else type))
        if type == 'SURFACE': c._set('resolution_u', 4); c._set('resolution_v', 4)
        return c
class Textures(Blocks):
    def new(self, name, type):
        from ._rna import _TEX
        if type not in (*_TEX, 'NONE'): raise TypeError(f'BlendDataTextures.new(): error with argument 2, "type" -  enum "{type}" not found in {tuple(_TEX)}')
        return wrap(S.doc, S.doc.create('Texture', name, type))
class NodeGroups(Blocks):
    def new(self, name, type):
        if type not in ('ShaderNodeTree', 'GeometryNodeTree', 'CompositorNodeTree'): raise TypeError(f'BlendDataNodeTrees.new(): enum "{type}" not found in (\'ShaderNodeTree\', \'GeometryNodeTree\', \'CompositorNodeTree\')')
        return wrap(S.doc, S.doc.create('NodeGroup', name, type))
class Images(Blocks):
    def new(self, name, width, height, alpha=False, float_buffer=False, stereo3d=False, is_data=False, tiled=False):
        if tiled: raise X.Error('not supported by Xen3D: UDIM tiled images; use one image per tile')
        i = wrap(S.doc, S.doc.create_image(name, int(width), int(height), (0.0, 0.0, 0.0, 0.0 if alpha else 1.0), bool(float_buffer)))
        if is_data: i._set('colorspace', 'Non-Color')
        return i
    def load(self, filepath, check_existing=False):
        from .path import abspath
        full = os.path.normcase(os.path.abspath(abspath(filepath)))
        if not os.path.isfile(full): raise RuntimeError(f"Error: Cannot read '{filepath}': No such file or directory")
        if check_existing:
            for i in self._items():
                if i.filepath and os.path.normcase(os.path.abspath(abspath(i.filepath))) == full: return i
        i = wrap(S.doc, S.doc.image_from_file(os.path.basename(full if False else abspath(filepath).replace('\\', '/')), filepath))
        if full.endswith('.hdr'): i._set('colorspace', 'Linear Rec.709')
        if full.endswith('.exr'): i._set('colorspace', X.image_load(S.doc, i._h) or 'Linear Rec.709')  # the file says which
        return i
class Texts(bpy_prop_collection):
    _what = 'BlendDataTexts'
    def _items(self): return [S.texts[k] for k in sorted(S.texts, key=str.lower)]
    def new(self, name): from ._data import new_text; return new_text(name)
    def remove(self, t, **k): S.texts.pop(t._n)
    def load(self, filepath, internal=False): from .path import abspath; t = self.new(os.path.basename(filepath)); t.from_string(open(abspath(filepath), encoding='utf-8').read()); return t
class Scenes(bpy_prop_collection):
    _what = 'BlendDataScenes'
    def __len__(self): return len(S.doc.scenes()[0])
    def _names(self): return [n for _u, n in S.doc.scenes()[0]]
    def _items(self): return [S.scene(u) for u, _n in S.doc.scenes()[0]]
    def new(self, name): return S.scene(S.doc.scene_new(name))
    def remove(self, scene, do_unlink=True, do_id_user=True, do_ui_user=True):
        _need(scene, 'Scene', 'BlendDataScenes.remove()'); current = S.doc.current_scene()
        if len(self) < 2: raise RuntimeError(f"Error: Scene '{scene.name}' is the last scene, it cannot be removed")
        if scene._scene == current: S.activate(next(u for u, _n in S.doc.scenes()[0] if u != current))
        S._by_scene.pop(scene._scene, None); S.doc.scene_remove(scene._scene); S.touch()
class ShapeKeys(bpy_prop_collection):
    _what = 'BlendDataShapeKeys'
    def _items(self): return [m.shape_keys for m in data.meshes if m.shape_keys]
class WindowManagers(bpy_prop_collection):
    _what = 'BlendDataWindowManagers'
    def __init__(self): self._w = None
    def _items(self):
        if self._w is None: self._w = WindowManager()
        return [self._w]
class WindowManager:
    """Progress and key maps, which have no effect without a window."""
    name = 'WinMan'; windows = keyconfigs = operators = ()
    def progress_begin(self, a, b): pass
    def progress_update(self, v): pass
    def progress_end(self): pass
    def fileselect_add(self, op): raise RuntimeError('Error: no file browser without a window; pass filepath instead')
    def modal_handler_add(self, op): return False
    def invoke_props_dialog(self, *a, **k): return {'CANCELLED'}
    def event_timer_add(self, *a, **k): return None
    def event_timer_remove(self, t): pass
class Libraries(bpy_prop_collection):
    _what = 'BlendDataLibraries'
    def load(self, filepath, *, link=False, pack=False, relative=False, set_fake=False, recursive=False, reuse_local_id=False, assets_only=False, clear_asset_data=False, create_liboverrides=False, reuse_liboverrides=False, create_liboverrides_runtime=False): from . import _library; return _library.Load(filepath, link)
    def write(self, filepath, datablocks, *, path_remap='NONE', fake_user=False, compress=False): from . import _library; _library.write(filepath, datablocks)


class BlendData:
    """`bpy.data`."""
    objects = Objects('Object', 'BlendDataObjects'); meshes = Meshes('Mesh', 'BlendDataMeshes'); materials = Blocks('Material', 'BlendDataMaterials'); images = Images('Image', 'BlendDataImages'); lights = Lights('Light', 'BlendDataLights'); cameras = Blocks('Camera', 'BlendDataCameras'); worlds = Blocks('World', 'BlendDataWorlds'); armatures = Blocks('Armature', 'BlendDataArmatures'); actions = Blocks('Action', 'BlendDataActions')
    curves = Curves('BlendDataCurves', ('CURVE', 'SURFACE', 'FONT'), 'Curve'); hair_curves = Curves('BlendDataHairCurves', ('HAIR',), 'Curves'); collections = Blocks('Collection', 'BlendDataCollections'); node_groups = NodeGroups('NodeGroup', 'BlendDataNodeTrees', 'NodeTree')
    lattices = Blocks('Lattice', 'BlendDataLattices'); metaballs = Blocks('MetaBall', 'BlendDataMetaBalls'); volumes = Blocks('Volume', 'BlendDataVolumes'); pointclouds = Blocks('PointCloud', 'BlendDataPointClouds'); textures = Textures('Texture', 'BlendDataTextures'); particles = Blocks('ParticleSettings', 'BlendDataParticles')
    masks = property(lambda self: _comp.MASKS); fonts = property(lambda self: _comp.FONTS)
    texts = Texts(); scenes = Scenes(); shape_keys = ShapeKeys(); window_managers = WindowManagers(); libraries = Libraries()
    is_dirty = property(lambda self: True); is_saved = property(lambda self: bool(S.doc.filepath)); filepath = property(lambda self: S.blend_path()); version = (5, 2, 1); use_autopack = False
    def orphans_purge(self, do_local_ids=True, do_linked_ids=True, do_recursive=False): return S.doc.purge(list(S.fake_users), do_recursive)
    def user_map(self, subset=None, key_types=None, value_types=None):
        ids = subset if subset is not None else self.all_ids; return {x: {wrap(S.doc, h) for h in S.doc.uses(x._h)} for x in ids}
    @property
    def all_ids(self): return [x for c in (self.objects, self.meshes, self.materials, self.images, self.lights, self.cameras, self.worlds, self.armatures, self.actions, self.curves, self.hair_curves, self.collections, self.node_groups, self.lattices, self.metaballs, self.volumes, self.pointclouds, self.textures, self.particles) for x in c]
    def batch_remove(self, ids):
        for x in list(ids):
            if x._alive(): drop(x)
    def temp_data(self, filepath=None): raise X.Error('not supported by Xen3D: bpy.data.temp_data()')
    def __getattr__(self, n):
        d = info('BlendData')['props'].get(n)
        if d and d['t'] == 'COLLECTION': return EmptyCollection(f'BlendData.{n}')
        raise AttributeError(f"'BlendData' object has no attribute '{n}'{nearest(n, info('BlendData')['props'])}")
    def __repr__(self): return '<bpy_struct, BlendData>'
data = BlendData()
