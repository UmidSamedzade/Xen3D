"""`bpy_extras.image_utils`."""
import os
def load_image(imagepath, dirname='', place_holder=False, recursive=False, ncase_cmp=True, convert_callback=None, verbose=False, relpath=None, check_existing=False, force_reload=False):
    import bpy
    for p in (imagepath, os.path.join(dirname, imagepath), os.path.join(dirname, os.path.basename(imagepath))):
        if os.path.isfile(p): return bpy.data.images.load(p, check_existing=check_existing)
    return None
