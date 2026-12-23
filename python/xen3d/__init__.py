"""Xen3D's own Python API: functions on explicit values, without selections, modes or hidden state.

    from xen3d import mesh, uv, sdf, scene, render, bake, rig, check, io
    m = mesh.bevel(mesh.box((.2, .1, .05)), mesh.edges_where(mesh.box((.2, .1, .05)), angle=30), .004, 3)
    print(check(m)); render.contact_sheet(m, 'box.png')

`mesh` builds and edits, `sdf` blends solids, `uv` unwraps, `scene` holds objects, materials, lights and cameras, `render` makes pictures,
`bake` makes textures, `rig` skeletons, `sim` drops things, `io` files. `Scene`, `Material`, `load` and `export` are also here. `session` and `runner` drive the document behind `bpy`. Errors are `xen3d.Error` and say
what to do. The same input always gives the same output."""
from _xen3d import Error
_MODULES = ('mesh', 'sdf', 'uv', 'scene', 'render', 'bake', 'rig', 'io', 'sim', 'session', 'runner')
_SHORT = {'Scene': 'scene', 'Material': 'scene', 'load': 'io', 'export': 'io', 'save_blend': 'session'}
__all__ = ['Error', 'check', *_SHORT, *_MODULES]


def check(what, **options):
    """Lint for a mesh or a Scene: see `xen3d.checks.check`."""
    from .checks import check as f; return f(what, **options)


def __getattr__(n):
    if n in ('rig', 'sim'):
        import _xen3d
        if _xen3d.LITE: raise Error(f'xen3d.{n} is not part of Xen3D Lite, which has modelling, materials and textures')
    if n in _MODULES or n == 'checks': import importlib; return importlib.import_module('.' + n, __name__)
    if n in _SHORT: import importlib; return getattr(importlib.import_module('.' + _SHORT[n], __name__), n)
    raise AttributeError(f"module 'xen3d' has no attribute '{n}'; it has: {', '.join(__all__)}")
