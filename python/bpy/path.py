"""`bpy.path`."""
import os
from _xen3d_lazy import re
from . import _state as S

extensions_image = frozenset({'.png', '.jpg', '.jpeg', '.tga', '.bmp', '.tif', '.tiff', '.webp', '.hdr', '.exr'}); extensions_movie = frozenset({'.mp4', '.mov', '.avi', '.mkv', '.webm'}); extensions_audio = frozenset({'.wav', '.mp3', '.ogg', '.flac'})


def abspath(path, *, start=None, library=None):
    if isinstance(path, bytes): return os.fsencode(abspath(os.fsdecode(path)))
    if not path.startswith('//'): return path
    base = start if start is not None else os.path.dirname(S.blend_path()); rest = path[2:]
    return os.path.join(base, rest.replace('/', os.sep)) if base else rest


def relpath(path, *, start=None):
    if path.startswith('//'): return path
    base = start if start is not None else os.path.dirname(S.blend_path())
    if not base: return path
    try: return '//' + os.path.relpath(path, base).replace('\\', '/')
    except ValueError: return path  # another drive


def basename(path): return os.path.basename(path[2:] if path[:2] in ('//', b'//') else path)
def clean_name(name, *, replace='_'): return re.sub(r'[\x00-\x2c\x2e\x2f\x3a-\x40\x5b-\x60\x7b-\x7f]', replace, name) if name else name
def ensure_ext(filepath, ext, *, case_sensitive=False): return filepath if (filepath if case_sensitive else filepath.lower()).endswith(ext if case_sensitive else ext.lower()) else filepath + ext
def is_subdir(path, directory):
    n = lambda p: os.path.normcase(os.path.normpath(abspath(p))); p, d = n(path), n(directory); return p == d or p.startswith(d.rstrip(os.sep) + os.sep)
def native_pathsep(path): return path[:2] + path[2:].replace('/' if os.sep == '\\' else '\\', os.sep) if path.startswith('//') else path.replace('/' if os.sep == '\\' else '\\', os.sep)
def display_name(name, *, has_ext=True, title_case=True):
    if has_ext: name = os.path.splitext(basename(name))[0]
    name = name.replace('_', ' ').strip(); return name.title() if title_case and name.islower() else name
def display_name_from_filepath(filepath): return os.path.splitext(basename(filepath))[0]
def resolve_ncase(path): return path
def module_names(path, *, recursive=False): return [(f[:-3], os.path.join(path, f)) for f in sorted(os.listdir(path)) if f.endswith('.py') and f != '__init__.py'] + [(d, os.path.join(path, d, '__init__.py')) for d in sorted(os.listdir(path)) if os.path.isfile(os.path.join(path, d, '__init__.py'))]
def reduce_dirs(dirs): d = sorted({os.path.normpath(os.path.abspath(x)) for x in dirs}); return [x for x in d if not any(x != y and is_subdir(x, y) for y in d)]
