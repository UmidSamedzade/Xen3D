"""`bpy.types`: every RNA type of Blender 5.2, made when first asked for, and the bases scripts subclass."""
import sys as _sys
from . import _rna
from ._rna import bpy_struct, bpy_prop_collection
from .props import PropertyGroup
from _xen3d import bpy_prop_array


class _Ui:
    """Panels, menus and lists: accepted and remembered, never drawn."""
    @classmethod
    def append(cls, f): cls.__dict__.get('_draw') is None and setattr(cls, '_draw', []); cls._draw.append(f)
    prepend = append
    @classmethod
    def remove(cls, f): f in getattr(cls, '_draw', []) and cls._draw.remove(f)
    @classmethod
    def is_extended(cls): return bool(getattr(cls, '_draw', None))
class Panel(_Ui): bl_idname = bl_label = ''
class Menu(_Ui): bl_idname = bl_label = ''
class Header(_Ui): pass
class UIList(_Ui): pass
class AssetShelf(_Ui): pass
class Gizmo: pass
class GizmoGroup: pass
class KeyingSetInfo: pass
class RenderEngine: pass
class FileHandler: pass
class WorkSpaceTool: pass
class NodeTreeInterfaceType: pass
class AddonPreferences(PropertyGroup): bl_idname = ''


class Operator:
    """Runs `execute` when called as bpy.ops.<bl_idname>()."""
    bl_idname = bl_label = bl_description = ''; bl_options = set(); layout = None; options = type('Options', (), {'is_invoke': False, 'use_cursor_region': False, 'is_repeat': False, 'is_repeat_last': False, 'is_grab_cursor': False})()
    def __init__(self): self.__dict__['_values'] = {}; self.__dict__['_said'] = []
    def report(self, type, message): print(f"{', '.join(x.title() for x in sorted(type))}: {message}"); self._said.append((set(type), message))
    def as_keywords(self, *, ignore=()): from .props import _Bound; return {n: getattr(self, n) for c in reversed(self.__class__.__mro__) for n, p in vars(c).items() if isinstance(p, _Bound) and n not in ignore}
    @property
    def properties(self): return self
    def is_property_set(self, n, ghost=True): return n in self._values
    @classmethod
    def poll(cls, context): return True
    def has_reports(self): return bool(self._said)
class Macro(Operator):
    @classmethod
    def define(cls, op): cls.__dict__.get('_steps') is None and setattr(cls, '_steps', []); cls._steps.append(op); return type('Step', (), {'properties': type('P', (), {})()})()
    def execute(self, context):
        from . import ops
        for s in getattr(self, '_steps', []): getattr(getattr(ops, s.split('_OT_')[0].lower()), s.split('_OT_')[1])()
        return {'FINISHED'}


def _get(name):
    from . import _data  # behaviour first
    return _rna.cls(name)
def __getattr__(name):
    if name[:2] == '__': raise AttributeError(name)
    if name == 'GeometrySet': from ._geo import GeometrySet; return GeometrySet
    from . import utils
    if name in utils._registered: return utils._registered[name]
    if name in _rna._INDEX:
        d = _rna.info(name); b = d
        while b['base']: b = _rna.info(b['base'])
        # Interface classes that exist in Blender's own UI (VIEW3D_MT_object ...) can be extended harmlessly.
        root = b['name'] if 'name' in b else name
        if root in ('Panel', 'Menu', 'Header', 'UIList') and name != root: c = globals()[name] = type(name, (globals()[root],), {}); return c
        return _get(name)
    import re
    if re.fullmatch(r'[A-Z0-9_]+_(MT|PT|HT|UL)_\w+', name): c = globals()[name] = type(name, ({'MT': Menu, 'PT': Panel, 'HT': Header, 'UL': UIList}[re.search('_(MT|PT|HT|UL)_', name)[1]],), {}); return c
    raise AttributeError(f"module 'bpy.types' has no attribute '{name}'{_rna.nearest(name, _rna._INDEX)}")
def __dir__(): return sorted(set(_rna._INDEX) | {k for k in globals() if k[0] != '_'})
