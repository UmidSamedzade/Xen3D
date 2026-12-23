import bpy, os
NAME = os.path.basename(__file__)[:-3] + "_"
import numpy as np
D, C = bpy.data, bpy.context; sc = C.scene; r = sc.render
r.resolution_x, r.resolution_y, r.resolution_percentage = 24, 16, 100; r.engine = 'CYCLES'; sc.cycles.samples = 1; sc.cycles.device = 'CPU'; sc.view_settings.view_transform = 'Standard'
if hasattr(r, 'compositor_device'): r.compositor_device = 'CPU'
for o in list(D.objects):
    if o.type == 'MESH': D.objects.remove(o)
for f in os.listdir(OUT):
    if f.startswith(NAME): os.remove(os.path.join(OUT, f))
def ramp(name, w=24, h=16):
    """A picture with a gradient, a bright patch and a hole in its alpha."""
    y, x = np.mgrid[:h, :w].astype('f4'); p = np.stack([x / w, y / h, ((x // 3 + y // 4) % 2) * .6 + .1, np.ones_like(x)], -1); p[2:5, 3:8, :3] = 2.5; p[9:13, 14:19] = .25 * p[9:13, 14:19]
    i = D.images.new(name, w, h, alpha=True, float_buffer=True); i.pixels.foreach_set(p.ravel()); i.update(); return i
def pixels(path, first=None):
    i = D.images.load(path); a = np.empty(len(i.pixels), 'f4'); i.pixels.foreach_get(a); size = tuple(i.size); D.images.remove(i); return size, a.reshape(size[1], size[0], 4)
def shot(name, animation=False):
    r.filepath = os.path.join(OUT, NAME + name + '.exr' if r.image_settings.file_format == 'OPEN_EXR' else NAME + name + '.png'); bpy.ops.render.render(write_still=True); return pixels(r.filepath)
def show(name, p, step=3): fact(name + '~', np.round(np.clip(p, -50, 50) * .25, 6).ravel()[::step].tolist())  # quarters, so that the tolerance is one 255th
