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
    from bpy._rna import wrap
    for n, b in bones.items():
        bad = [k for k in b if k not in ('head', 'tail', 'parent', 'connected', 'roll', 'deform')]; seen, p = {n}, b.get('parent')
        if bad: raise Error(f"bone '{n}' has no setting '{bad[0]}'; there are: head, tail, parent, connected, roll, deform")
        if 'head' not in b or 'tail' not in b: raise Error(f"bone '{n}' needs a head and a tail, in the armature's space")
        while p in bones:
            if p in seen: raise Error(f"bone '{n}': its parents go round in a circle through '{p}'")
            seen.add(p); p = bones[p].get('parent')
        q = b.get('parent')
        if b.get('connected') and q in bones and (d := float(np.linalg.norm(np.asarray(b['head'], 'f8') - np.asarray(bones[q]['tail'], 'f8')))) > 1e-5: raise Error(f"bone '{n}' is connected, but its head lies {d:.4g} m from the tail of '{q}'; put it there, or leave connected out")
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
    """Binds a mesh to an armature with an Armature modifier. `weights`: 'auto' (heat weights), a bone name (rigid), or {bone: number a vertex}. The mesh keeps its place."""
    o, a = scene._o(mesh_object), scene._o(armature_object); have = [b.name for b in a.data.bones]; n = len(o.data.vertices)
    if weights == 'auto': X.automatic_weights(scene.doc, o._h, a._h)
    else:
        w = {weights: np.ones(n)} if isinstance(weights, str) else dict(weights); bad = [b for b in w if b not in have]
        if bad: raise Error(f"no bone '{bad[0]}'; there are: {', '.join(have)}")
        lame = [b for b in w if not a.data.bones[b].use_deform]
        if lame: raise Error(f"bone '{lame[0]}' does not deform (deform=False), so what is bound to it would never move")
        for b, v in w.items():
            if not np.isfinite(np.asarray(v, 'f4')).all(): raise Error(f"the weights for '{b}' hold values that are not numbers")
        X.set_weights(o.data, list(w), np.stack([np.broadcast_to(np.asarray(v, 'f4'), n) for v in w.values()], 1).astype('f4'))
    if not any(m.type == 'ARMATURE' and m.object == a for m in o.modifiers): scene.modifier(o, 'ARMATURE', object=a.name)
    scene.doc.update(); at = o.matrix_world.copy()
    if o.parent != a: o.parent = a; o.matrix_parent_inverse = a.matrix_world.inverted(); scene.doc.update(); o.matrix_world = at
    scene.doc.update(); return o
def pose(scene: Scene, armature_object: Any, bones: Mapping[str, Mapping[str, Any]]) -> None:
    """Sets pose bones: {bone: {rotate: degrees XYZ in the bone's own axes, move: metres in the same axes, scale: number(s)}}. Bones not named keep their pose, and each its rotation mode."""
    from mathutils import Euler
    a = scene._o(armature_object)
    for n, p in bones.items():
        b = a.pose.bones.get(n)
        if b is None: raise Error(f"no bone '{n}'; there are: {', '.join(x.name for x in a.pose.bones)}")
        bad = [k for k in p if k not in ('rotate', 'move', 'scale')]
        if bad: raise Error(f"pose of bone '{n}' has no '{bad[0]}'; there are: rotate, move, scale")
        if 'rotate' in p:
            e = Euler([math.radians(x) for x in p['rotate']]); q = e.to_quaternion(); b.rotation_quaternion = q; b.rotation_euler = e if b.rotation_mode in ('XYZ', 'QUATERNION', 'AXIS_ANGLE') else q.to_euler(b.rotation_mode)
            if b.rotation_mode == 'AXIS_ANGLE': b.rotation_axis_angle = (q.angle, *q.axis)
        if 'move' in p: b.location = p['move']
        if 'scale' in p: b.scale = p['scale'] if hasattr(p['scale'], '__iter__') else (p['scale'],) * 3
    scene.doc.update()
def rest(scene: Scene, armature_object: Any) -> None: "Back to the rest pose."; a = scene._o(armature_object); [setattr(b, k, v) for b in a.pose.bones for k, v in (('location', (0, 0, 0)), ('rotation_quaternion', (1, 0, 0, 0)), ('rotation_euler', (0, 0, 0)), ('scale', (1, 1, 1)))]; scene.doc.update()
def animate(scene: Scene, obj: Any, path: str, keys: Mapping[float, Any], *, interpolation: str = 'BEZIER', clip: str | None = None) -> None:
    """Keyframes: `path` is Blender's data path ('location', 'pose.bones["Arm"].rotation_quaternion'), `keys` maps frames to values. `clip` names the action they go
    into, new or not: .glb and .fbx carry each clip of an armature. A rotation sets the rotation mode that it needs."""
    o = scene._o(obj); owner, _, prop = path.rpartition('.'); t = o.path_resolve(owner) if owner else o
    if prop in _MODES and getattr(t, 'rotation_mode', None) is not None and _MODES[prop] != (t.rotation_mode if t.rotation_mode in ('QUATERNION', 'AXIS_ANGLE') else 'XYZ'):
        full = t.path_from_id(prop) if t is not o else prop; stem = full[:-len(prop)]
        if any(c.data_path in [stem + k for k in _MODES if k != prop] for c in _curves(t)): raise Error(f"'{path}': the rotation is already keyed by another property, and only one of them turns it; go on with that one")
        t.rotation_mode = _MODES[prop]
    if clip is not None:
        home = t.id_data; ad = home.animation_data_create(); h = scene.doc.find('Action', clip); act = scene._w(h) if h is not None else scene._w(scene.doc.create('Action', clip, ''))
        if ad.action != act: ad.action = act
        from bpy import _state as S
        if scene.doc is S.doc: act.use_fake_user = True  # saving bpy's document drops what nothing uses
    for f, v in sorted(keys.items()): setattr(t, prop, v); t.keyframe_insert(prop, frame=f)
    if interpolation != 'BEZIER':
        full = t.path_from_id(prop) if t is not t.id_data else prop
        for c in _curves(t):
            if c.data_path == full:
                for k in c.keyframe_points: k.interpolation = interpolation
_MODES = {'rotation_quaternion': 'QUATERNION', 'rotation_euler': 'XYZ', 'rotation_axis_angle': 'AXIS_ANGLE'}
def _curves(t):
    "The curves that play on the datablock of `t`."
    from bpy_extras.anim_utils import animdata_get_channelbag_for_assigned_slot as bag
    a = t.id_data.animation_data; b = bag(a) if a is not None and a.action is not None else None; return b.fcurves if b is not None else ()
def bones(scene: Scene, armature_object: Any) -> dict[str, dict[str, Any]]:
    """Bones as posed now, in world space: head, tail, matrix, parent."""
    a = scene._o(armature_object); scene.doc.update(); w = a.matrix_world; return {b.name: {'head': tuple(w @ b.head), 'tail': tuple(w @ b.tail), 'matrix': np.array([list(r) for r in w @ b.matrix]), 'parent': b.parent.name if b.parent else None} for b in a.pose.bones}
def set_frame(scene: Scene, frame: float) -> None: "Moves the scene to a frame."; scene.doc.frame = float(frame); scene.doc.update()
