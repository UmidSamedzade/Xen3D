"""`bpy_extras.node_shader_utils`: the wrapper needs a window-independent rewrite; use the nodes directly."""
def __getattr__(n): raise AttributeError(f'not supported by Xen3D: bpy_extras.node_shader_utils.{n}; set the Principled BSDF inputs directly')
