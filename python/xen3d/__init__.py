"""Xen3D's own Python API: functions on explicit values, without selections, modes or hidden state.

    from xen3d import mesh, uv, sdf, scene, render, bake, rig, check, io
    m = mesh.bevel(mesh.box((.2, .1, .05)), mesh.edges_where(mesh.box((.2, .1, .05)), angle=30), .004, 3)
    print(check(m)); render.contact_sheet(m, 'box.png')

`mesh` builds and edits, `sdf` blends solids, `uv` unwraps, `scene` holds objects, materials, lights and cameras, `render` makes pictures,
`bake` makes textures, `rig` skeletons, `sim` drops things, `io` files. `Scene`, `Material`, `load` and `export` are also here. `session` and `runner` drive the document behind `bpy`. Errors are `xen3d.Error` and say
what to do. The same input always gives the same output."""
from _xen3d import Error
_MODULES = ('mesh', 'review', 'build', 'sdf', 'uv', 'scene', 'render', 'bake', 'rig', 'io', 'sim', 'session', 'runner')
_SHORT = {'Scene': 'scene', 'Material': 'scene', 'load': 'io', 'export': 'io'}
__all__ = ['Error', 'check', 'gap', *_SHORT, *_MODULES]


def check(what, **options):
    """Lint for a mesh or a Scene: see `xen3d.checks.check`."""
    from .checks import check as f; return f(what, **options)


def gap(a, b, c=None):
    """The smallest distance between two meshes, or between two objects of a scene, gap(scene, 'Wheel', 'Fork')['distance']: see `xen3d.checks.gap`."""
    from .checks import gap as f; return f(a, b, c)


def __getattr__(n):
    if n == 'sim':
        import _xen3d
        if _xen3d.LITE: raise Error(f'xen3d.{n} is not part of Xen3D Lite, which has everything but physics')
    if n in _MODULES or n == 'checks': import importlib; return importlib.import_module('.' + n, __name__)
    if n in _SHORT: import importlib; return getattr(importlib.import_module('.' + _SHORT[n], __name__), n)
    raise AttributeError(f"module 'xen3d' has no attribute '{n}'; it has: {', '.join(__all__)}")
