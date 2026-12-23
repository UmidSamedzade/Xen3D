# kit: comp_kit
# Strips: their times, and the pictures of blend modes, effects and transforms.
r.resolution_x, r.resolution_y = 48, 32; r.image_settings.color_mode = 'RGBA'; w, h = 24, 16
def picture(name, k):
    y, x = np.mgrid[:h, :w]; p = np.stack([x * 10, y * 15, ((x // 3 + y // 4 + k) % 2) * 170 + 30, np.where((x < 5 + 6 * k) | (k > 1), 255, 128)], -1) / 255; i = D.images.new(name, w, h, alpha=True); i.pixels.foreach_set(p.astype('f4').ravel()); i.filepath_raw = os.path.join(OUT, NAME + name + '.png'); i.file_format = 'PNG'; i.save(); return i.filepath_raw
P = [picture('a', 0), picture('b', 1), picture('c', 2)]; S = sc.sequence_editor_create().strips; import warnings; warnings.simplefilter('ignore')
def clear():
    while len(S): S.remove(S[0])
def image(k=0, ch=1, start=1, end=11): s = S.new_image('i', P[k], ch, start); s.frame_final_end = end; return s
def look(name): p = shot('s')[1]; p[..., :3] *= p[..., 3:]; show(name, p, 5)
times = lambda s: [s.name, s.type, s.channel, s.frame_start, s.frame_final_start, s.frame_final_end, s.frame_final_duration, s.frame_offset_start, s.frame_offset_end, s.blend_type, s.blend_alpha]
s = image(); fact('times', times(s)); s.frame_final_start = 4; fact('trimmed', times(s)); s.frame_start += 3; fact('moved', times(s)); n = s.split(8, 'SOFT'); fact('split', [times(s), times(n)]); clear()
for m in ('REPLACE', 'ALPHA_OVER', 'ADD', 'MULTIPLY', 'SCREEN', 'LIGHTEN', 'DODGE', 'LINEAR_BURN', 'DIFFERENCE'): image(); b = image(1, 2); b.blend_type = m; b.blend_alpha = .7; look('blend ' + m); clear()
sc.frame_current = 4
for m in ('CROSS', 'GAMMA_CROSS', 'ADD', 'MULTIPLY', 'ALPHA_OVER', 'ALPHA_UNDER'): a, b = image(), image(1, 2); e = S.new_effect('e', m, 3, 1, length=10, input1=a, input2=b); fact('effect times ' + m, times(e)); look('effect ' + m); clear()
for k, v in (('offset_x', 3), ('scale_x', 3.0), ('scale_y', .5)): s = image(2); setattr(s.transform, k, v); look('transform ' + k); clear()
s = image(); s.crop.min_x = 5; s.crop.max_y = 3; look('crop'); s.use_flip_x = True; look('flip'); clear()
e = S.new_effect('c', 'COLOR', 1, 1, length=10); e.color = (.2, .5, .9); look('colour'); fact('names', [x.name for x in S])
attempt('sound', lambda: S.new_effect('x', 'CROSS', 2, 1, length=3))
