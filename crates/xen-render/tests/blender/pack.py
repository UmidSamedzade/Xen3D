"""Makes the small fixtures from the output of scenes.py and bakes.py: python pack.py <folder> <fixtures> name ...
Rounded geometry, only what the scenes use, and the reference pixels as means of 8 x 8 blocks."""
import json, sys, numpy as np
KEEP = {'RenderSettings': ('resolution_x', 'resolution_y', 'resolution_percentage', 'film_transparent', 'filter_size'), 'BakeSettings': None,
        'CyclesRenderSettings': ('samples', 'use_adaptive_sampling', 'use_denoising', 'sample_clamp', 'blur_glossy', 'max_bounces', 'bounces', 'pixel_filter_type', 'filter_width', 'caustics', 'film_', 'seed', 'transparent_max')}
def rnd(x, n): return [rnd(y, n) for y in x] if isinstance(x, list) else round(x, n) if isinstance(x, float) else x
src, dst = sys.argv[1:3]
for name in sys.argv[3:]:
    j = json.load(open(f'{src}/{name}.json')); s = j['settings']
    for g, keep in KEEP.items():
        if keep: s[g] = {k: v for k, v in s[g].items() if any(p in k for p in keep)}
    used = {n['image'] for t in [m['tree'] for m in j['materials']] + [j.get('world')] if t for n in t['nodes'] if 'image' in n}
    for i, im in enumerate(j['images']): im['pixels'] = rnd(im['pixels'], 4) if i in used and im['name'] != 'target' else [0.0] * 4; im['size'] = im['size'] if im['name'] != 'target' else [1, 1]
    textured = {i for i, m in enumerate(j['materials']) if m['tree'] and any(n['idname'] in ('ShaderNodeTexCoord', 'ShaderNodeUVMap') for n in m['tree']['nodes'])}
    for o in j['objects']:
        o['props'] = {k: v for k, v in o['props'].items() if k.startswith(('visible_', 'is_', 'hide_render', 'shadow_terminator', 'pass_index'))}
        if 'mesh' in o:
            m = o['mesh']; m['positions'] = rnd(m['positions'], 6); m['uv'] = {k: rnd(v, 5) for k, v in m['uv'].items()} if textured & set(o['materials']) or j.get('bake', {}).get('active') == o['name'] else {}
    size = j['bake']['size'] if 'bake' in j else s['RenderSettings']['resolution_x']; px = np.fromfile(f'{src}/{name}.f32', '<f4').reshape(-1, size, 4); h, w = px.shape[0] // 8, size // 8
    j['blocks'] = [float(f'{x:.5g}') for x in px[:h * 8, :w * 8].reshape(h, 8, w, 8, 4).mean((1, 3)).ravel()]; json.dump(j, open(f'{dst}/{name}.json', 'w', newline='\n'), separators=(',', ':'))
