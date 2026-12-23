"""`bpy.utils`: registration (kept, though without a window nothing draws), resource paths."""
import os, sys
from . import _rna
from .props import _Def, PropertyGroup

_registered = {}


def register_class(cls):
    """Turns annotated properties into real ones. Operators become callable through bpy.ops, panels are only remembered."""
    from . import types
    if not isinstance(cls, type): raise ValueError(f'register_class(...): expected a class, not {type(cls).__name__}')
    if cls in _registered.values(): raise ValueError(f"register_class(...): already registered as a subclass '{cls.__name__}'")
    for c in reversed(cls.__mro__):
        for n, d in list(getattr(c, '__dict__', {}).get('__annotations__', {}).items()):
            if isinstance(d, str): d = eval(d, sys.modules[c.__module__].__dict__)
            if isinstance(d, _Def): type.__setattr__(cls, n, d.attach(cls, n))
    try: cls.__annotations__
    except AttributeError: pass
    if issubclass(cls, types.Operator):
        if not getattr(cls, 'bl_idname', ''): raise RuntimeError(f"Error: Registering operator class: '{cls.__name__}', invalid bl_idname ''")
        from . import ops; ops._user[cls.bl_idname] = cls
    if hasattr(cls, 'register') and callable(cls.register): cls.register()
    _registered[cls.__name__] = cls


def unregister_class(cls):
    if _registered.pop(cls.__name__, None) is None: raise RuntimeError(f"unregister_class(...): missing bl_rna attribute from 'type' instance (may not be registered)")
    if hasattr(cls, 'unregister') and callable(cls.unregister): cls.unregister()
    from . import ops; ops._user.pop(getattr(cls, 'bl_idname', None), None)


def register_classes_factory(classes):
    def register(): [register_class(c) for c in classes]
    def unregister(): [unregister_class(c) for c in reversed(classes)]
    return register, unregister
def register_submodule_factory(module, names):
    import importlib
    mods = []
    def register(): mods[:] = [importlib.import_module(f'{module}.{n}') for n in names]; [m.register() for m in mods]
    def unregister(): [m.unregister() for m in reversed(mods)]
    return register, unregister
def register_tool(*a, **k): pass
def unregister_tool(*a, **k): pass
def register_manual_map(f): pass
def unregister_manual_map(f): pass
def register_cli_command(id, execute): return None
def unregister_cli_command(h): pass
def _dir(name): return os.path.join(os.path.expanduser('~'), '.xen3d', name)
def user_resource(resource_type, *, path='', create=False): d = os.path.join(_dir(resource_type.lower()), path); create and os.makedirs(d, exist_ok=True); return d
def extension_path_user(package, *, path='', create=False): return user_resource('EXTENSIONS', path=os.path.join(package, path), create=create)
def resource_path(type, *, major=5, minor=2): return _dir('')
def script_paths(**k): return []
def script_path_user(): return None
def preset_paths(subdir): return []
def blend_paths(*, absolute=False, packed=False, local=False): from . import data, path; return [path.abspath(i.filepath) if absolute else i.filepath for i in data.images if i.filepath and (packed or not i.packed_file)]
def escape_identifier(s): return s.replace('\\', '\\\\').replace('"', '\\"').replace('\n', '\\n').replace('\t', '\\t')
def unescape_identifier(s): return s.replace('\\"', '"').replace('\\n', '\n').replace('\\t', '\t').replace('\\\\', '\\')
def flip_name(name, *, strip_digits=False): from ._rigs import flip; return flip(name, strip_digits)
def flip_name(name, *, strip_digits=False):
    """Arm.L <-> Arm.R, left <-> right."""
    import re
    m = re.match(r'(.*?)(\.\d+)?$', name); base, num = m[1], m[2] or ''; num = '' if strip_digits else num; sw = {'L': 'R', 'R': 'L', 'l': 'r', 'r': 'l'}
    if len(base) > 1 and base[-2] in '._- ' and base[-1] in sw: return base[:-1] + sw[base[-1]] + num
    if len(base) > 1 and base[1] in '._- ' and base[0] in sw: return sw[base[0]] + base[1:] + num
    for a, b in (('Left', 'Right'), ('left', 'right'), ('LEFT', 'RIGHT')):
        for x, y in ((a, b), (b, a)):
            if base.startswith(x): return y + base[len(x):] + num
            if base.endswith(x): return base[:-len(x)] + y + num
    return base + num
def smpte_from_seconds(t, *, fps=None, fps_base=None): from . import _state as S; f = fps or S.scene().render.fps; s = int(t); return f'{s // 3600:02d}:{s // 60 % 60:02d}:{s % 60:02d}:{int((t - s) * f):02d}'
def smpte_from_frame(frame, *, fps=None, fps_base=None): from . import _state as S; f = fps or S.scene().render.fps; return smpte_from_seconds(frame / f, fps=f)
def time_from_frame(frame, *, fps=None, fps_base=None): import datetime; from . import _state as S; return datetime.timedelta(0, frame / (fps or S.scene().render.fps))
def time_to_frame(t, *, fps=None, fps_base=None): from . import _state as S; return getattr(t, 'total_seconds', lambda: t)() * (fps or S.scene().render.fps)
def load_scripts(**k): pass
def refresh_script_paths(): pass
def modules_from_path(path, loaded_modules): import importlib.util; return []
def keyconfig_init(): pass
def is_path_builtin(p): return False
def execfile(filepath, *, mod=None): exec(compile(open(filepath, 'rb').read(), filepath, 'exec'), {'__file__': filepath, '__name__': '__main__'})
class units:
    systems = {'NONE', 'METRIC', 'IMPERIAL'}
    @staticmethod
    def to_value(unit_system, unit_category, str_input, str_ref_unit=None): import re; m = re.fullmatch(r'\s*([-\d.eE+]+)\s*(\w*)\s*', str_input); return float(m[1]) * {'': 1, 'm': 1, 'mm': .001, 'cm': .01, 'km': 1000, 'um': 1e-6, 'in': .0254, 'ft': .3048}[m[2]]
    @staticmethod
    def to_string(unit_system, unit_category, value, *, precision=3, split_unit=False, compatible_unit=False): return f'{value:.{precision}g} m'
def previews_new(): raise RuntimeError('previews need a window')
