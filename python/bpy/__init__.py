"""Blender's `bpy`, backed by Xen3D. Scripts written for Blender 5.2 run unchanged; what Xen3D cannot do says so by name."""
import _xen3d as _X
from . import _rna, _state
def _notice(owner, name): _rna.notice(owner, name)
_X.set_hooks(_rna.wrap, _notice)
from . import _data, _blocks, _geo
from . import app, path, props, types, utils, msgbus, ops
from ._scene import context
from ._blenddata import data
__version__ = '5.2.1'
from . import _files
_files.reset(empty=False)
