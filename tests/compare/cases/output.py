"""What agents look at: PNG files after the view transform, denoised pictures, the quick engines, frame sequences."""
import bpy, math, os
import numpy as np
import kit as K


def scene():
    K.paint(K.box('floor', (8, 8, .2), (0, 0, -.1)), K.mat('grey', Base_Color=(.5, .5, .5), Roughness=.8)); K.paint(K.uv_sphere('ball', .6, 64, 32, (-.7, 0, .6)), K.mat('red', Base_Color=(.8, .1, .05), Roughness=.4)); K.paint(K.box('lamp', (.6, .6, .6), (.8, .3, .4)), K.mat('glow', Emission_Color=(.2, .5, 1.), Emission_Strength=6.)); K.cam((0, -6, 3), (0, 0, .4), 50); K.world((.2, .2, .22), 1); K.light('AREA', (3, -3, 4), 300, size=1.5)
def shot(name, spp=256, size=(160, 120), engine='CYCLES', denoise=False, **im):
    sc = bpy.context.scene; r = sc.render; r.engine = engine; r.resolution_x, r.resolution_y, r.resolution_percentage = *size, 100; s = r.image_settings; s.file_format = 'PNG'
    for k, v in im.items(): setattr(s, k, v)
    if engine == 'CYCLES': sc.cycles.samples = spp; sc.cycles.use_adaptive_sampling = False; sc.cycles.use_denoising = denoise; sc.cycles.device = 'CPU'
    r.filepath = os.path.join(K.OUT, name + '.png').replace('\\', '/'); bpy.ops.render.render(write_still=True); i = bpy.data.images.load(r.filepath); p = np.empty(size[0] * size[1] * 4, np.float32); i.colorspace_settings.name = 'Non-Color'; i.pixels.foreach_get(p); return p.reshape(size[1], size[0], 4).astype(float)
def blocks(p, n=10): h, w = p.shape[0] // n, p.shape[1] // n; return p[:h * n, :w * n].reshape(h, n, w, n, -1).mean((1, 3)).ravel()

@K.case
def view_transforms():
    scene(); v = bpy.context.scene.view_settings
    for t, look in (('AgX', 'None'), ('AgX', 'AgX - Medium High Contrast'), ('Filmic', 'None'), ('Standard', 'None'), ('Khronos PBR Neutral', 'None'), ('Raw', 'None')): v.view_transform = t; v.look = look; K.fact(f'{t} {look}', blocks(shot(f'{t}_{look}'.replace(' ', ''))), .012, abs=True)
    v.view_transform = 'Standard'; v.look = 'None'; v.exposure = 1.; v.gamma = 1.4; K.fact('exposure and gamma', blocks(shot('gamma')), .012, abs=True)
@K.case
def denoised():
    """Judged against the clean picture: the denoised one may not be further from it than Blender's."""
    scene(); bpy.context.scene.view_settings.view_transform = 'Standard'; clean = shot('clean', 2048); d = shot('denoised', 16, denoise=True); K.better('error', float(np.abs(d - clean).mean()), .3, high=False); K.better('worst block', float(np.abs(blocks(d, 4) - blocks(clean, 4)).max()), .5, high=False); K.fact('mean', d.mean((0, 1)), .02)
@K.case
def transparent_png():
    scene(); bpy.data.objects['floor'].hide_render = True; bpy.context.scene.render.film_transparent = True; p = shot('film', color_mode='RGBA'); K.fact('alpha', blocks(p[..., 3:]), .01, abs=True); K.fact('colour', blocks(p[..., :3] * p[..., 3:]), .015, abs=True); K.fact('edge pixels', float(p[..., :3][(p[..., 3] > .2) & (p[..., 3] < .8)].mean()), .04)
@K.case
def quick_engines():
    """The raster engines are not copied; a script that uses them must still get a picture of the scene."""
    scene()
    for e in ('BLENDER_WORKBENCH', 'BLENDER_EEVEE'): p = shot(e, engine=e); K.known(e + ' shows the ball', bool(p[60:80, 40:60, 0].mean() > p[60:80, 40:60, 2].mean() + .05) if e.endswith('EEVEE') else bool(p[..., :3].std() > .02), True, 0)
@K.case
def sequence():
    scene(); o = bpy.data.objects['ball']
    for f, x in ((1, -1), (3, 1)): o.location.x = x; o.keyframe_insert('location', index=0, frame=f)
    sc = bpy.context.scene; sc.frame_start, sc.frame_end = 1, 3; sc.render.engine = 'CYCLES'; sc.cycles.samples = 8; sc.cycles.device = 'CPU'; sc.render.resolution_x = sc.render.resolution_y = 32; sc.render.resolution_percentage = 100; sc.render.filepath = os.path.join(K.OUT, 'seq_').replace('\\', '/'); bpy.ops.render.render(animation=True); K.fact('files', sorted(f for f in os.listdir(K.OUT) if f.startswith('seq_')), 0)

K.main()
