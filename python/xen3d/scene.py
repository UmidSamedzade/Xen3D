"""A scene as an explicit object: put meshes, lights and cameras in, then render, bake, rig, check or save it.

    from xen3d import mesh, scene, render
    s = scene.Scene(); s.add('Cup', cup_mesh, materials=[scene.Material('Clay', color='#b5652a', roughness=.7)])
    render.contact_sheet(s, 'cup.png')

Objects returned are the same classes as `bpy.types.Object`, but they belong to this scene, not to `bpy.data`; use `Scene.current()`
to work on the document behind `bpy`."""
from __future__ import annotations
import math, os
from typing import Any, Iterable, Mapping, Sequence
from _xen3d_lazy import np
import _xen3d as X
from . import Error
from . import mesh as _m


def color(c: str | float | Sequence[float]) -> list[float]:
    """Linear RGBA from '#rrggbb' (as seen on screen), a grey level, or 3 or 4 linear numbers."""
    if isinstance(c, str):
        h = c.lstrip('#')
        if len(h) == 3: h = ''.join(x * 2 for x in h)
        try: v = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
        except ValueError: raise Error(f"'{c}' is not a colour; write it as #rrggbb") from None
        return [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in v] + [1.0]
    if not hasattr(c, '__iter__'): return [float(c)] * 3 + [1.0]
    c = list(map(float, c)); return c if len(c) == 4 else c + [1.0]


class Material:
    """A recipe for a surface. `nodes(tree)` may build any node graph on top, with Blender's node types and socket names."""
    def __init__(self, name: str = 'Material', color: Any = 0.8, *, roughness: float = 0.5, metallic: float = 0.0, emission: Any = None, emission_strength: float = 1.0, alpha: float = 1.0, transmission: float = 0.0, ior: float = 1.5, coat: float = 0.0, bump: float = 0.0, bump_scale: float = 50.0, texture: str | None = None, normal_map: str | None = None, orm: str | None = None, inputs: Mapping[str, Any] | None = None, nodes: Any = None):
        self.name = name; self.p = dict(color=color, roughness=roughness, metallic=metallic, emission=emission, emission_strength=emission_strength, alpha=alpha, transmission=transmission, ior=ior, coat=coat, bump=bump, bump_scale=bump_scale, texture=texture, normal_map=normal_map, orm=orm, inputs=inputs or {}, nodes=nodes)


class Scene:
    """A document. Every method takes names or the objects it returned."""
    _last = None
    max_tris = None  # the triangle limit that `report` and `xen build` keep to
    split = False  # whether its meshes come from a format that doubles vertices at hard edges
    def __init__(self, _doc: X.Doc | None = None, *, max_tris: int | None = None):
        self.doc = _doc if _doc is not None else X.Doc()
        if max_tris is not None: self.max_tris = int(max_tris)
        if _doc is None: import weakref; Scene._last = weakref.ref(self)
    @classmethod
    def current(cls) -> 'Scene': "The document behind `bpy`."; import bpy; from bpy import _state as S; return cls(S.doc)
    @classmethod
    def open(cls, path: str) -> 'Scene':
        "A file of any kind that Xen3D reads (.xen .blend .glb .gltf .fbx .obj .ply .stl), without touching the open document."
        if os.path.splitext(os.fspath(path))[1].lower() not in ('.xen', '.blend'): from . import io; s = cls(); io.load(os.fspath(path), s); return s
        d, notes = X.doc_open(os.fspath(path)); s = cls(d); s.notes = notes; d.update(); return s
    def save(self, path: str) -> str:
        "Writes a .xen file; a .blend name gets its .xen beside it."
        a, e = os.path.splitext(os.fspath(path)); p = a + '.xen' if e.lower().startswith('.blend') or not e else os.fspath(path)
        if os.path.splitext(p)[1].lower() != '.xen': raise Error(f"'{path}': scenes are saved as .xen; use xen3d.io.export for other formats")
        X.doc_save(self.doc, p); return p
    def report(self, max_tris: int | None = None, *, closed: bool = True, touch: float = 1e-4) -> Any:
        """Size, triangles and problems of every part and of the whole, which parts touch or enter each other and how deep, and which float free. Print it.
        More triangles than `max_tris` and, unless `closed=False`, open meshes are problems; it is false when there are any."""
        from .checks import report; return report(self, max_tris or self.max_tris, closed=closed, touch=touch)
    def copy(self) -> 'Scene': "An independent copy; meshes are shared until changed."; s = Scene(self.doc.snapshot()); s.split, s.max_tris = self.split, self.max_tris; s._mats = {k: s._w(m._h) for k, m in getattr(self, '_mats', {}).items()}; return s
    def _w(self, h): from bpy._rna import wrap; return wrap(self.doc, h)
    @property
    def objects(self) -> dict[str, Any]: "All objects by name."; return {o.name: o for o in map(self._w, self.doc.list('Object'))}
    def __getitem__(self, name: str) -> Any:
        h = self.doc.find('Object', name)
        if h is None: raise Error(f"no object '{name}'; there are: {', '.join(self.objects) or 'none'}")
        return self._w(h)
    def _o(self, o): return self[o] if isinstance(o, str) else o
    @property
    def settings(self) -> Any: "The scene's settings, as `bpy.types.Scene` has them (render, cycles, view_settings, frame ...)."; from bpy import _rna; return _rna.sub(_rna.cls('Scene'), X.Struct(self.doc), ('settings', 'Scene'))
    def _put(self, name, kind, data, matrix):
        h = self.doc.create('Object', name, kind, data); root = self.settings.collection; self.doc.link(root._h if hasattr(root, '_h') and root._h is not None else -1, h); o = self._w(h)
        if matrix is not None: from mathutils import Matrix; o.matrix_world = Matrix(np.asarray(matrix, 'f8').tolist())
        self.doc.update(); return o
    def add(self, name: str, mesh: _m.Mesh, *, materials: Iterable[Material | str] = (), matrix: Any = None, parent: Any = None) -> Any:
        """An object with a mesh. `materials` fill the slots in order (recipes, or names of materials already here)."""
        from bpy._rna import wrap
        me = wrap(self.doc, self.doc.create('Mesh', name, '')); X.mesh_replace(me, _m._apart(mesh) if isinstance(mesh, X.MeshData) else mesh)
        while len(me.materials): me.materials.pop(index=0)
        for m in materials: me.materials.append(self.material(m) if isinstance(m, Material) else self.get_material(m))
        o = self._put(name, 'MESH', me._h, matrix)
        if parent is not None: o.parent = self._o(parent); self.doc.update()
        return o
    def mesh(self, obj: Any, evaluated: bool = True, world: bool = False) -> _m.Mesh:
        """An object's mesh as a value: with modifiers (`evaluated`), in world space if asked."""
        o = self._o(obj); self.doc.update(); m = X.eval_mesh(self.doc, o._h) if evaluated else X.MeshData._of(o.data); return _m.transform(m, np.array([list(r) for r in o.matrix_world])) if world else m
    def replace_mesh(self, obj: Any, mesh: _m.Mesh) -> None: "Other geometry for an object; its materials stay."; X.mesh_replace(self._o(obj).data, mesh, keep_materials=True)
    def modifier(self, obj: Any, kind: str, **props: Any) -> Any:
        "Adds a modifier by Blender's type name with its properties."
        m = self._o(obj).modifiers.new(kind.title(), kind)
        for k, v in props.items(): setattr(m, k, self[v] if isinstance(v, str) and k in ('object', 'mirror_object', 'offset_object', 'target') else v)
        return m
    def remove(self, obj: Any) -> None: self.doc.remove(self._o(obj)._h)
    def get_material(self, name: str) -> Any:
        h = self.doc.find('Material', name)
        if h is None: raise Error(f"no material '{name}'; there are: {', '.join(self._w(i).name for i in self.doc.list('Material')) or 'none'}")
        return self._w(h)
    def material(self, m: Material) -> Any:
        """Makes a material from a recipe and returns it. One with the same name and recipe is reused; another recipe under the same name makes a second one, 'Name.001'."""
        old = getattr(self, '_mats', {}); self._mats = old; p = m.p; key = (m.name, repr([(k, os.path.abspath(v) if v and k in ('texture', 'normal_map', 'orm') else color(v)[:4] if k == 'color' else {a: list(b) if hasattr(b, '__iter__') and not isinstance(b, str) else b for a, b in v.items()} if k == 'inputs' else v) for k, v in p.items()]))
        if key in old and old[key]._alive(): return old[key]
        mat = self._w(self.doc.create('Material', m.name, '')); old[key] = mat; mat.use_nodes = True; t = mat.node_tree; b = t.nodes.get('Principled BSDF') or t.nodes.new('ShaderNodeBsdfPrincipled'); out = next((n for n in t.nodes if n.type == 'OUTPUT_MATERIAL'), None) or t.nodes.new('ShaderNodeOutputMaterial')
        if not out.inputs['Surface'].is_linked: t.links.new(b.outputs['BSDF'], out.inputs['Surface'])
        i = b.inputs; i['Base Color'].default_value = color(p['color']); i['Roughness'].default_value = p['roughness']; i['Metallic'].default_value = p['metallic']; i['Alpha'].default_value = p['alpha']; i['Transmission Weight'].default_value = p['transmission']; i['IOR'].default_value = p['ior']; i['Coat Weight'].default_value = p['coat']; mat.diffuse_color = color(p['color'])
        if p['emission'] is not None: i['Emission Color'].default_value = color(p['emission']); i['Emission Strength'].default_value = p['emission_strength']
        def tex(path, data):
            n = t.nodes.new('ShaderNodeTexImage')
            if not os.path.isfile(path): raise Error(f"material '{m.name}': no picture '{path}'")
            n.image = self._w(self.doc.image_from_file(os.path.basename(path), os.path.abspath(path)))
            if data: n.image.colorspace_settings.name = 'Non-Color'
            return n.outputs['Color']
        if p['texture']: t.links.new(tex(p['texture'], False), i['Base Color'])
        if p['orm']: s = t.nodes.new('ShaderNodeSeparateColor'); t.links.new(tex(p['orm'], True), s.inputs[0]); t.links.new(s.outputs['Green'], i['Roughness']); t.links.new(s.outputs['Blue'], i['Metallic']); g = t.nodes.new('ShaderNodeGroup'); g.node_tree = self._gltf(); t.links.new(s.outputs['Red'], g.inputs['Occlusion'])
        if p['normal_map']: n = t.nodes.new('ShaderNodeNormalMap'); t.links.new(tex(p['normal_map'], True), n.inputs['Color']); t.links.new(n.outputs['Normal'], i['Normal'])
        elif p['bump']: n, u = t.nodes.new('ShaderNodeTexNoise'), t.nodes.new('ShaderNodeBump'); n.inputs['Scale'].default_value = p['bump_scale']; u.inputs['Strength'].default_value = p['bump']; t.links.new(n.outputs[0], u.inputs['Height']); t.links.new(u.outputs['Normal'], i['Normal'])
        for k, v in p['inputs'].items(): i[k].default_value = v
        if p['nodes']: p['nodes'](t)
        return mat
    def _gltf(self):
        "The node group from which the .glb exporter takes ambient occlusion, as in Blender; it changes nothing in renders."
        h = self.doc.find('NodeGroup', 'glTF Material Output')
        if h is not None: return self._w(h)
        g = self._w(self.doc.create('NodeGroup', 'glTF Material Output', 'ShaderNodeTree')); g.interface.new_socket('Occlusion', in_out='INPUT', socket_type='NodeSocketFloat'); return g
    def light(self, name: str, kind: str = 'AREA', *, power: float = 100.0, location: Sequence[float] = (0, 0, 3), target: Sequence[float] = (0, 0, 0), size: float = 1.0, color: Any = 1.0) -> Any:
        """A lamp ('AREA', 'POINT', 'SPOT', 'SUN') aimed at `target`; `power` in watts (a sun: watts a square metre)."""
        d = self._w(self.doc.create('Light', name, kind, None)); d.energy = power; d.color = globals()['color'](color)[:3]
        if kind == 'AREA': d.size = size
        elif kind == 'SUN': d.angle = math.radians(size)
        else: d.shadow_soft_size = size
        return self._put(name, 'LIGHT', d._h, look_at(location, target))
    def camera(self, name: str = 'Camera', *, location: Sequence[float] = (3, -3, 2), target: Sequence[float] = (0, 0, 0), lens: float = 50.0, ortho: float | None = None, active: bool = True) -> Any:
        """A camera aimed at `target`; `ortho` gives the width of an orthographic view in metres."""
        d = self._w(self.doc.create('Camera', name, '')); d.lens = lens
        if ortho is not None: d.type = 'ORTHO'; d.ortho_scale = ortho
        o = self._put(name, 'CAMERA', d._h, look_at(location, target))
        if active: self.settings.camera = o
        return o
    def bounds(self, objects: Iterable[Any] | None = None) -> tuple[np.ndarray, np.ndarray]:
        """World box of the visible meshes (or of the given objects), with modifiers."""
        l = [self._o(o) for o in objects] if objects is not None else [o for o in self.objects.values() if o.type == 'MESH' and not o.hide_render]; p = [v for o in l if o.type == 'MESH' and len(v := _m.verts(self.mesh(o, world=True)))]
        if not p: raise Error('there is nothing to frame: no visible mesh has vertices')
        return np.min([v.min(0) for v in p], 0), np.max([v.max(0) for v in p], 0)
    def join(self, objects: Iterable[Any], name: str) -> Any:
        """New object from several, evaluated and in world space; materials are merged by identity. The sources stay."""
        mats, out = [], []
        for o in map(self._o, objects):
            m = self.mesh(o, world=True); s = [x.material for x in o.material_slots]; to = []
            for x in s: x in mats or mats.append(x); to.append(mats.index(x))
            if to: a = np.asarray(X.mesh_array(m, 'p.material_index')); X.mesh_assign(m, 'p.material_index', np.array(to)[np.minimum(a, len(to) - 1)])
            out.append(m)
        r = self.add(name, _m.join(out)); [r.data.materials.append(x) for x in mats]; return r


def look_at(eye: Sequence[float], target: Sequence[float], up: Sequence[float] = (0, 0, 1)) -> np.ndarray:
    """Matrix of a camera or lamp at `eye` that looks at `target`."""
    e, t = np.asarray(eye, 'f8'), np.asarray(target, 'f8'); z = e - t; l = np.linalg.norm(z); z = z / l if l else np.array([0, 0, 1.0]); x = np.cross(up, z)
    if np.linalg.norm(x) < 1e-6: x = np.cross((0, 1, 0), z)
    x /= np.linalg.norm(x); m = np.eye(4); m[:3, 0], m[:3, 1], m[:3, 2], m[:3, 3] = x, np.cross(z, x), z, e; return m
