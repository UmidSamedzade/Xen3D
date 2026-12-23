# Rigging and animation
```python
import bpy
import xen3d as x
from xen3d import mesh as m, rig

tube = m.box((.3, .3, 2), center=(0, 0, 1))
for z in range(1, 20): tube = m.bisect(tube, (0, 0, z * .1), (0, 0, 1))     # rings, so that it can bend
s = x.Scene()
s.add("Arm", tube)
rig.armature(s, "Rig", {"upper": {"head": (0, 0, 0), "tail": (0, 0, 1)},
                        "fore": {"head": (0, 0, 1), "tail": (0, 0, 2), "parent": "upper", "connected": True}})
rig.skin(s, "Arm", "Rig", "auto")                                          # or a bone's name for a rigid part
rig.pose(s, "Rig", {"fore": {"rotate": (60, 0, 0)}})                       # degrees, in the bone's own axes
s.save("arm.xen")
```
With `bpy` it goes as in Blender: `armature_add`, `edit_bones`, `parent_set(type='ARMATURE_AUTO')`, `pose.bones[...]`, `constraints.new('IK')`,
`keyframe_insert`, `scene.frame_set`, `nla.bake`. For games: bake IK and constraints with
`bpy.ops.nla.bake(frame_start=1, frame_end=40, only_selected=False, visual_keying=True, clear_constraints=True, bake_types={'POSE'})` in pose mode,
then export `.fbx` or `.glb`; skeleton, weights and every action go along: the active one, those on NLA tracks, and with one armature all that move its bones.
- Look at poses, not only at the rest pose: `XEN sheet arm.xen --frame 20 --views front,right --out pose.png`.
- After `frame_set` or a change of pose read deformed points from `obj.evaluated_get(depsgraph).data`, not from `obj.data`.
- An edge loop at every joint is needed for a bend; check the elbow at its extreme angle.
