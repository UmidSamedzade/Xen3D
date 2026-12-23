"""The operators, by subject. Each file registers its own; a new file goes into FILES."""
FILES = ('files', 'formats', 'objects', 'modifiers', 'mesh', 'select', 'meshes', 'transform', 'curves', 'uvs', 'uvedit', 'poses', 'slide', 'armature', 'constraints', 'keys', 'nla', 'animate', 'render', 'object_data', 'object_scene', 'scenes', 'data_ops', 'bake_targets', 'shapes', 'physics')
# Not in Xen3D Lite: rigging, animation and physics.
FULL = ('poses', 'slide', 'armature', 'constraints', 'keys', 'nla', 'animate', 'physics')
from _xen3d import LITE as _lite
if _lite: FILES = tuple(f for f in FILES if f not in FULL)
