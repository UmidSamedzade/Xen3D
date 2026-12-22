# Shared by the fixture makers: renders a plane whose 8x8 pixels each carry their own random input values, read through float images,
# and reads node outputs back exactly through AOVs. Run the makers with Blender 5.2.1:
#   blender -b --factory-startup --python make_nodes.py
import bpy, os, json, random, struct, tempfile, sys
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); N = 8; PTS = N * N
TMP = tempfile.mkdtemp(prefix="xenfix")

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True); s = bpy.context.scene
    s.render.engine = 'CYCLES'; c = s.cycles; c.device = 'CPU'; c.samples = 1; c.use_adaptive_sampling = False; c.use_denoising = False
    c.pixel_filter_type = 'BOX'; c.filter_width = 0.01; c.max_bounces = 0; c.sample_clamp_direct = 0; c.sample_clamp_indirect = 0; c.blur_glossy = 0; c.light_sampling_threshold = 0
    s.render.resolution_x = s.render.resolution_y = N; s.render.resolution_percentage = 100; s.render.use_compositing = False; s.render.use_sequencer = False
    s.render.image_settings.media_type = 'MULTI_LAYER_IMAGE'; s.render.image_settings.file_format = 'OPEN_EXR_MULTILAYER'; s.render.image_settings.color_depth = '32'; s.render.image_settings.exr_codec = 'NONE'
    s.view_settings.view_transform = 'Raw'; s.render.film_transparent = False
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); s.collection.objects.link(cam); s.camera = cam
    cam.data.type = 'ORTHO'; cam.data.ortho_scale = N; cam.location = (0, 0, 5)
    return s

def plane(name="plane"):
    m = bpy.data.meshes.new(name); h = N / 2; m.from_pydata([(-h, -h, 0), (h, -h, 0), (h, h, 0), (-h, h, 0)], [], [(0, 1, 2, 3)]); uv = m.uv_layers.new(name="UVMap")
    for i, c in enumerate([(0, 0), (1, 0), (1, 1), (0, 1)]): uv.data[i].uv = c
    o = bpy.data.objects.new(name, m); bpy.context.scene.collection.objects.link(o); return o

def image(name, rgb):  # rgb: PTS x 3
    im = bpy.data.images.new(name, N, N, alpha=False, float_buffer=True, is_data=True); im.use_half_precision = False
    a = np.ones((PTS, 4), np.float32); a[:, :3] = rgb; im.pixels.foreach_set(a.ravel()); im.update(); im.pack(); return im

def params(seed, spec):  # {name: [(lo, hi)] * 3}
    r = np.random.RandomState(seed); return {k: np.stack([r.uniform(a, b, PTS) for a, b in v], 1).astype(np.float32) for k, v in spec.items()}

class Graph:
    def __init__(self, tree, images):
        self.t, self.images, self.src, self.sep = tree, images, {}, {}; tree.nodes.clear()
    def node(self, kind, **props):
        n = self.t.nodes.new(kind)
        for k, v in props.items(): setattr(n, k, v)
        return n
    def param(self, ref):  # "P" a vector, "P.x" a number
        name, _, comp = ref.partition(".")
        if name not in self.src:
            n = self.node('ShaderNodeTexImage', interpolation='Closest', image=self.images[name]); self.src[name] = n.outputs['Color']
        if not comp: return self.src[name]
        if name not in self.sep:
            s = self.node('ShaderNodeSeparateXYZ'); self.t.links.new(self.src[name], s.inputs[0]); self.sep[name] = s
        return self.sep[name].outputs[{'x': 0, 'y': 1, 'z': 2}[comp]]
    def set(self, n, inputs):
        for k, v in inputs.items():
            s = next(i for i in n.inputs if i.identifier == k)
            if isinstance(v, str): self.t.links.new(self.param(v), s)
            elif isinstance(v, (list, tuple)): s.default_value = tuple(v) + ((1.0,) if len(s.default_value) == 4 and len(v) == 3 else ())
            else: s.default_value = v

def ramp(node, d):
    r = node.color_ramp; r.interpolation = d['interpolation']; r.color_mode = d.get('color_mode', 'RGB'); r.hue_interpolation = d.get('hue_interpolation', 'NEAR') if r.color_mode != 'RGB' else r.hue_interpolation
    e = r.elements
    while len(e) < len(d['stops']): e.new(0.5)
    for i, (p, c) in enumerate(d['stops']): e[i].position = p; e[i].color = c
def curves(node, d):
    m = node.mapping
    if 'extend' in d: m.extend = d['extend']
    for c, pts in zip(m.curves, d['curves']):
        while len(c.points) < len(pts): c.points.new(0.5, 0.5)
        for p, (x, y, h) in zip(c.points, pts): p.location = (x, y); p.handle_type = h
    m.update()

def render(scene):
    import OpenImageIO as oiio
    path = os.path.join(TMP, "o.exr"); scene.render.filepath = path; bpy.ops.render.render(write_still=True)
    i = oiio.ImageInput.open(path); out = {}; sub = 0
    while i.seek_subimage(sub, 0):
        sp = i.spec(); px = np.array(i.read_image(sub, 0, 0, sp.nchannels, 'float'), np.float32).reshape(sp.height, sp.width, sp.nchannels)[::-1]
        for k, name in enumerate(sp.channelnames): out[name] = px[:, :, k].ravel()
        sub += 1
    i.close(); return out
def channel(out, layer, comps):
    r = []
    for c in comps:
        k = [n for n in out if n.endswith("." + layer + "." + c) or n == layer + "." + c]
        if not k: raise SystemExit(f"no pass {layer}.{c} in {sorted(out)}")
        r.append(out[k[0]])
    return np.stack(r, 1)
def save(name, meta, arrays):
    blob = np.concatenate([np.asarray(a, '<f4').ravel() for a in arrays]) if arrays else np.zeros(0, '<f4')
    blob.astype('<f4').tofile(os.path.join(HERE, name + ".bin")); json.dump(meta, open(os.path.join(HERE, name + ".json"), 'w'), separators=(',', ':'))
    print("wrote", name, blob.size)
