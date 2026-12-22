"""Skeletons, skinning and poses on explicit scenes."""
from __future__ import annotations
import math
from typing import Any, Mapping, Sequence
from _xen3d_lazy import np
import _xen3d as X
from . import Error
from .scene import Scene

Bones = Mapping[str, Mapping[str, Any]]


def armature(scene: Scene, name: str, bones: Bones, matrix: Any = None) -> Any:
    """An armature object. Each bone: head, tail (armature space), optional parent, connected, roll (degrees), deform."""
    from mathutils import Vector
    from bpy._rna import wrap
    a = wrap(scene.doc, scene.doc.create('Armature', name, '')); s = a if isinstance(a, X.Struct) else X.Struct(scene.doc, a._h); real = {}
    for n, b in bones.items():
        if b.get('parent') is not None and b['parent'] not in bones: raise Error(f"bone '{n}': its parent '{b['parent']}' is not among the bones")
        real[n] = X.bone_new(s, n)
    for n, b in bones.items():
        if np.linalg.norm(np.asarray(b['tail'], 'f8') - np.asarray(b['head'], 'f8')) < 1e-7: raise Error(f"bone '{n}' has no length")
        q = X.Struct(scene.doc, a._h, ('bone', real[n])); q._set('head_local', list(map(float, b['head']))); q._set('tail_local', list(map(float, b['tail']))); q._set('roll', math.radians(b.get('roll', 0.0))); q._set('use_deform', bool(b.get('deform', True)))
        if b.get('parent') is not None: q._set('parent', real[b['parent']]); q._set('use_connect', bool(b.get('connected', False)))
    X.bones_finish(s); return scene._put(name, 'ARMATURE', a._h, matrix)
def skin(scene: Scene, mesh_object: Any, armature_object: Any, weights: str | Mapping[str, Any] = 'auto') -> Any:
    """Binds a mesh to an armature with an Armature modifier. `weights`: 'auto' (heat weights), a bone name (rigid), or {bone: number a vertex}."""
    o, a = scene._o(mesh_object), scene._o(armature_object); have = [b.name for b in a.data.bones]; n = len(o.data.vertices)
    if weights == 'auto': X.automatic_weights(scene.doc, o._h, a._h)
    else:
        w = {weights: np.ones(n)} if isinstance(weights, str) else dict(weights); bad = [b for b in w if b not in have]
        if bad: raise Error(f"no bone '{bad[0]}'; there are: {', '.join(have)}")
        X.set_weights(o.data, list(w), np.stack([np.broadcast_to(np.asarray(v, 'f4'), n) for v in w.values()], 1).astype('f4'))
    if not any(m.type == 'ARMATURE' and m.object == a for m in o.modifiers): scene.modifier(o, 'ARMATURE', object=a.name)
    o.parent = a; scene.doc.update(); return o
def pose(scene: Scene, armature_object: Any, bones: Mapping[str, Mapping[str, Any]]) -> None:
    """Sets pose bones: {bone: {rotate: degrees XYZ in the bone's own axes, move: metres, scale: number(s)}}. Bones not named keep their pose."""
    from mathutils import Euler
    a = scene._o(armature_object)
    for n, p in bones.items():
        b = a.pose.bones.get(n)
        if b is None: raise Error(f"no bone '{n}'; there are: {', '.join(x.name for x in a.pose.bones)}")
        if 'rotate' in p: b.rotation_mode = 'XYZ'; b.rotation_euler = Euler([math.radians(x) for x in p['rotate']])
        if 'move' in p: b.location = p['move']
        if 'scale' in p: b.scale = p['scale'] if hasattr(p['scale'], '__iter__') else (p['scale'],) * 3
    scene.doc.update()
def rest(scene: Scene, armature_object: Any) -> None: "Back to the rest pose."; a = scene._o(armature_object); [setattr(b, k, v) for b in a.pose.bones for k, v in (('location', (0, 0, 0)), ('rotation_quaternion', (1, 0, 0, 0)), ('rotation_euler', (0, 0, 0)), ('scale', (1, 1, 1)))]; scene.doc.update()
def animate(scene: Scene, obj: Any, path: str, keys: Mapping[float, Any], *, interpolation: str = 'BEZIER') -> None:
    """Keyframes: `path` is Blender's data path ('location', 'pose.bones["Arm"].rotation_quaternion'), `keys` maps frames to values."""
    o = scene._o(obj); owner, _, prop = path.rpartition('.'); t = o.path_resolve(owner) if owner else o
    for f, v in sorted(keys.items()): setattr(t, prop, v); t.keyframe_insert(prop, frame=f)
    if interpolation != 'BEZIER':
        from bpy_extras.anim_utils import animdata_get_channelbag_for_assigned_slot as bag
        for c in bag(o.animation_data).fcurves:
            if c.data_path == path:
                for k in c.keyframe_points: k.interpolation = interpolation
def bones(scene: Scene, armature_object: Any) -> dict[str, dict[str, Any]]:
    """Bones as posed now, in world space: head, tail, matrix, parent."""
    a = scene._o(armature_object); scene.doc.update(); w = a.matrix_world; return {b.name: {'head': tuple(w @ b.head), 'tail': tuple(w @ b.tail), 'matrix': np.array([list(r) for r in w @ b.matrix]), 'parent': b.parent.name if b.parent else None} for b in a.pose.bones}
def set_frame(scene: Scene, frame: float) -> None: "Moves the scene to a frame."; scene.doc.frame = float(frame); scene.doc.update()
