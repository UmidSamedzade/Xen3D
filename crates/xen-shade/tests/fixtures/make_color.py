# Pixels Blender writes for scene-linear input under each view, look, exposure and gamma. Input: float image; output: 8-bit sRGB PNG.
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import *
import OpenImageIO as oiio
r = np.random.RandomState(3); W = 96; H = 64; n = W * H
# A dense grid with slightly negative and very bright channels; greys over the whole range, colours of all saturations around photographic exposure, very bright and saturated lights, primaries.
grey = np.repeat(np.exp2(np.linspace(-13, 10, 256))[:, None], 3, 1); hue = r.uniform(0, 1, (n - 256 - 64 - 15 ** 3, 3)); sat = r.uniform(0, 1, (len(hue), 1)) ** 1.5; val = np.exp2(r.normal(-2, 2.5, (len(hue), 1)))
prim = np.array([[a, b, c] for a in (0, 1) for b in (0, 1) for c in (0, 1)] * 8, float) * np.exp2(np.arange(64) // 8 - 3.0)[:, None]; hue /= hue.max(1, keepdims=True); col = (1 - sat + sat * hue) * val
v = np.r_[-0.05, -0.002, 0, np.exp2([-9, -7, -5, -4, -3, -2, -1, 0, 1, 3, 6, 10])]; dense = np.stack(np.meshgrid(v, v, v, indexing='ij'), -1).reshape(-1, 3); rgb = np.concatenate([dense, grey, col, prim]).astype(np.float32); s = reset(); im = bpy.data.images.new("c", W, H, alpha=False, float_buffer=True); im.use_half_precision = False; a = np.ones((n, 4), np.float32); a[:, :3] = rgb; im.pixels.foreach_set(a.ravel()); im.update()
s.render.image_settings.media_type = 'IMAGE'; s.render.image_settings.file_format = 'PNG'; s.render.image_settings.color_mode = 'RGB'; s.render.image_settings.color_depth = '8'; s.render.dither_intensity = 0
v = s.view_settings; cases = []; out = []
def case(t, look='None', e=0.0, g=1.0):
    v.view_transform = t; v.look = look; v.exposure = e; v.gamma = g; p = os.path.join(TMP, "c.png"); im.save_render(p, scene=s); i = oiio.ImageInput.open(p); sp = i.spec(); px = np.array(i.read_image(0, 0, 0, 3, 'uint8')).reshape(H, W, 3)[::-1]; i.close(); cases.append(dict(view=t, look=v.look, exposure=e, gamma=g)); out.append(px.reshape(-1).astype(np.uint8))
def looks(t):
    v.view_transform = t; got = []
    for l in ['None', 'Very High Contrast', 'High Contrast', 'Medium High Contrast', 'Medium Contrast', 'Base Contrast', 'Medium Low Contrast', 'Low Contrast', 'Very Low Contrast', 'Punchy', 'Greyscale', 'AgX - Punchy', 'AgX - Greyscale', 'AgX - Very High Contrast', 'AgX - High Contrast', 'AgX - Medium High Contrast', 'AgX - Base Contrast', 'AgX - Medium Low Contrast', 'AgX - Low Contrast', 'AgX - Very Low Contrast']:
        try: v.look = l; got.append(l)
        except TypeError: pass
    return got
for t in ['Standard', 'Raw', 'AgX', 'Filmic', 'Filmic Log', 'False Color', 'Khronos PBR Neutral']:
    ls = looks(t); print(t, ls)
    for l in ls: case(t, l)
    case(t, 'None', 1.3, 1.0); case(t, 'None', -0.7, 1.4)
case('AgX', 'AgX - Medium High Contrast', -0.1)
rgb.astype('<f4').tofile(os.path.join(HERE, "color.in.bin")); np.concatenate(out).tofile(os.path.join(HERE, "color.out.bin")); json.dump(dict(pixels=n, cases=cases), open(os.path.join(HERE, "color.json"), 'w')); print(len(cases))
