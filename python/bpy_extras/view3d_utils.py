"""`bpy_extras.view3d_utils`: there is no 3D view headless."""
def __getattr__(n): raise AttributeError(f'not supported by Xen3D: bpy_extras.view3d_utils.{n} (there is no 3D view)')
