"""The video sequencer: strips, their timing, and the picture they make together."""
from _xen3d_lazy import json, np
import os
import _xen3d as X
from . import _state as S
from . import _comp
from ._rna import impl, cls, free, bpy_prop_collection, EmptyCollection

_editors = {}   # scene number -> SequenceEditor
_CLASS = {'IMAGE': 'ImageStrip', 'MOVIE': 'MovieStrip', 'SCENE': 'SceneStrip', 'META': 'MetaStrip', 'COLOR': 'ColorStrip', 'TEXT': 'TextStrip', 'CROSS': 'CrossStrip', 'GAMMA_CROSS': 'GammaCrossStrip', 'ADD': 'AddStrip', 'SUBTRACT': 'SubtractStrip', 'MULTIPLY': 'MultiplyStrip', 'ALPHA_OVER': 'AlphaOverStrip', 'ALPHA_UNDER': 'AlphaUnderStrip',
          'WIPE': 'WipeStrip', 'COLORMIX': 'ColorMixStrip', 'SPEED': 'SpeedControlStrip', 'GAUSSIAN_BLUR': 'GaussianBlurStrip', 'GLOW': 'GlowStrip', 'ADJUSTMENT': 'AdjustmentStrip'}
_INPUTS = {**dict.fromkeys(('CROSS', 'GAMMA_CROSS', 'ADD', 'SUBTRACT', 'MULTIPLY', 'ALPHA_OVER', 'ALPHA_UNDER', 'WIPE', 'COLORMIX'), 2), **dict.fromkeys(('SPEED', 'GAUSSIAN_BLUR', 'GLOW'), 1)}
_START = {'COLOR': {'color': (.5, .5, .5)}, 'ADJUSTMENT': {'blend_type': 'CROSS'}, 'TEXT': {'font_size': 60.0, 'abs_space_line': 60.0, 'color': (1.0,) * 4, 'shadow_color': (0.0, 0.0, 0.0, .7), 'outline_color': (0.0, 0.0, 0.0, .7), 'box_color': (.2, .2, .2, .7), 'location': (.5, .5), 'wrap_width': 1.0, 'alignment_x': 'CENTER', 'anchor_x': 'CENTER', 'anchor_y': 'CENTER', 'text': 'Text'},
          'SPEED': {'speed_factor': 1.0}, 'GLOW': {'threshold': .25, 'clamp': 1.0, 'boost_factor': .5, 'blur_radius': 3.0, 'quality': 3}, 'COLORMIX': {'blend_effect': 'OVERLAY', 'factor': 1.0}, 'GAUSSIAN_BLUR': {}}
def _no(what): raise X.Error(f'not supported by Xen3D: {what}')


# ---- strips ----
_KEPT = {'_n', '_lo', '_hi', '_cs', '_ed', '_in', '_files', '_type', '_link', '_parts', '_kids', '_a0', '_a1', '_up'}
@impl('Strip')
class Strip:
    """Timing: content of `_n` frames starts at `_cs`; `_lo` and `_hi` frames are cut off its ends (less than none: held longer)."""
    def __setattr__(self, k, v): object.__setattr__(self, k, v)
    type = property(lambda self: self._type)
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): self._set('name', self._ed._unique(str(v), self))
    def _span(self):
        """(start, length) of the content."""
        i = self._in
        if not i: return self._cs, self._n
        a, b = max(x.frame_final_start for x in i), min(x.frame_final_end for x in i); return a, max(b - a, 1)
    def _fixed(self):
        if self._in: raise AttributeError(f'bpy_struct: attribute "frame_final_duration" from "{type(self).__name__}" is read-only')
    def _left(self, v):
        self._fixed(); end = self.frame_final_end; v = min(v, end - 1)
        if self._n == 1: self._cs, self._lo, self._hi = v, 0, v + 1 - end  # a single picture moves along
        else: self._lo = v - self._cs
    frame_start = property(lambda self: float(self._span()[0]), lambda self, v: (self._fixed(), object.__setattr__(self, '_cs', int(v))) and None); content_start = frame_start
    content_end = property(lambda self: int(sum(self._span()))); frame_duration = property(lambda self: int(self._span()[1])); content_duration = frame_duration
    frame_final_start = property(lambda self: int(self._span()[0] + self._lo), lambda self, v: self._left(int(v))); left_handle = frame_final_start
    frame_final_end = property(lambda self: int(sum(self._span()) - self._hi), lambda self, v: (self._fixed(), object.__setattr__(self, '_hi', self._cs + self._n - max(int(v), self.frame_final_start + 1))) and None); right_handle = frame_final_end
    frame_final_duration = property(lambda self: self.frame_final_end - self.frame_final_start, lambda self, v: setattr(self, 'frame_final_end', self.frame_final_start + max(int(v), 1))); duration = frame_final_duration
    frame_offset_start = property(lambda self: float(self._lo), lambda self, v: (self._fixed(), object.__setattr__(self, '_lo', int(v))) and None); left_handle_offset = frame_offset_start
    frame_offset_end = property(lambda self: float(self._hi), lambda self, v: (self._fixed(), object.__setattr__(self, '_hi', int(v))) and None); right_handle_offset = frame_offset_end
    def _trim(self, a, b):
        if a + b >= self._n + self._a0 + self._a1: raise ValueError('nothing would be left of the strip')
        self._cs += a - self._a0; self._n -= a - self._a0 + b - self._a1; self._a0, self._a1 = a, b
    animation_offset_start = property(lambda self: self._a0, lambda self, v: self._trim(int(v), self._a1)); content_trim_start = animation_offset_start
    animation_offset_end = property(lambda self: self._a1, lambda self, v: self._trim(self._a0, int(v))); content_trim_end = animation_offset_end
    transform = property(lambda self: self._part('transform', 'StripTransform', {'origin': (.5, .5)})); crop = property(lambda self: self._part('crop', 'StripCrop', {}))
    colorspace_settings = property(lambda self: self._part('colorspace_settings', 'ColorManagedInputColorspaceSettings', {'name': 'sRGB'}))
    def _part(self, k, rna, start):
        p = self._parts.get(k)
        if p is None:
            p = self._parts[k] = free(rna, self._doc)
            for a, v in start.items(): p._set(a, v)
        return p
    input_count = property(lambda self: len(self._in)); input_1 = property(lambda self: self._in[0], lambda self, v: self._input(0, v)); input_2 = property(lambda self: self._in[1], lambda self, v: self._input(1, v))
    def _input(self, i, v):
        if not isinstance(v, cls('Strip')) or v is self: raise TypeError('an input is another strip')
        self._in[i] = v
    @property
    def modifiers(self): return _Modifiers()
    @property
    def id_data(self): return self._ed.scene
    def path_from_id(self, p=''): return f'sequence_editor.strips_all["{self.name}"]' + (f'.{p}' if p else '')
    def __repr__(self): return f"bpy.data.scenes[{self._ed.scene.name!r}].{self.path_from_id()}"
    def __eq__(self, o): return self is o
    def __hash__(self): return id(self)
    def keyframe_insert(self, *a, **k): _no('keyframes on strips; set the values in a frame_change_pre handler')
    driver_add = keyframe_delete = keyframe_insert
    def split(self, frame, split_method, ignore_connections=False):
        a, b = self.frame_final_start, self.frame_final_end
        if not a < frame < b: return None
        if self._in: _no('splitting effect strips')
        n = self._ed._copy(self); self.frame_final_end = frame; n.frame_final_start = frame; return n
    def swap(self, other):
        if other.frame_final_duration != self.frame_final_duration: raise RuntimeError('Error: Strips must be the same length')
        a, b = self.frame_final_start, other.frame_final_start; self._cs += b - a; other._cs += a - b
    def strip_elem_from_frame(self, frame): return self.elements[_index(self, frame)] if self._files else None
    def move_to_meta(self, m): self._up().remove(self, True); m._kids.append(self); object.__setattr__(self, '_link', m); m._fit()
    def parent_meta(self): return self._link
    def invalidate_cache(self, type): pass
    # images and films
    @property
    def directory(self): return os.path.join(os.path.dirname(self._files[0]), '')
    @directory.setter
    def directory(self, v): self._files[:] = [os.path.join(v, os.path.basename(p)) for p in self._files]
    @property
    def filepath(self): return self._files[0]
    @filepath.setter
    def filepath(self, v): self._files[0] = v
    elements = property(lambda self: StripElements(self))
    @property
    def fps(self): from . import _video, path as P; return _video.info(P.abspath(self._files[0]))[2] if self._type == 'MOVIE' else self.id_data.render.fps / self.id_data.render.fps_base
    scene = property(lambda self: S.scene(self._get('_scene')) if self._get('_scene') is not None else None, lambda self, s: self._set('_scene', s._scene if s is not None else None))
    @property
    def scene_camera(self): from ._rna import wrap; h = self._get('_camera'); return wrap(S.doc, h) if h is not None else None
    @scene_camera.setter
    def scene_camera(self, o): self._set('_camera', o._h if o is not None else None)
    @property
    def font(self): return _comp.FONTS.at(self._get('_font'))
    @font.setter
    def font(self, f): self._set('_font', _comp.font_path(f, 'TextStrip.font'))
    # groups of strips
    strips = property(lambda self: StripsMeta(self)); channels = property(lambda self: EmptyCollection('MetaStrip.channels'))
    def _up(self): return StripsMeta(self._link) if self._link is not None else self._ed.strips
    def _fit(self):
        k = self._kids
        if k: a, b = min(x.frame_final_start for x in k), max(x.frame_final_end for x in k); self._cs, self._n, self._lo, self._hi = a, b - a, 0, 0
class _Modifiers(EmptyCollection):
    def __init__(self): super().__init__('Strip.modifiers')
    def new(self, *a, **k): _no('strip modifiers; use the compositor')
class StripElement:
    def __init__(self, s, i): self._s, self._i = s, i
    filename = property(lambda self: os.path.basename(self._s._files[self._i]), lambda self, v: self._s._files.__setitem__(self._i, os.path.join(os.path.dirname(self._s._files[self._i]), v)))
    def _size(self): from . import path as P, _video; p = P.abspath(self._s._files[self._i]); return _video.info(p)[:2] if self._s._type == 'MOVIE' else _load(p).size
    orig_width = property(lambda self: self._size()[0]); orig_height = property(lambda self: self._size()[1]); orig_fps = property(lambda self: self._s.fps if self._s._type == 'MOVIE' else 0.0)
class StripElements(bpy_prop_collection):
    _what = 'StripElements'
    def __init__(self, s): self._s = s
    def _names(self): return [os.path.basename(p) for p in self._s._files]
    def _items(self): return [StripElement(self._s, i) for i in range(len(self._s._files))]
    def append(self, filename): s = self._s; s._files.append(os.path.join(os.path.dirname(s._files[0]), filename)); s._n += 1; return self[-1]
    def pop(self, index=-1):
        s = self._s
        if len(s._files) < 2: raise RuntimeError('Error: StripElements.pop: cannot pop the last element')
        s._files.pop(index); s._n -= 1


# ---- collections ----
class _Strips(bpy_prop_collection):
    _what = 'Strips'
    def _list(self): raise NotImplementedError
    def _items(self): return list(self._list())
    def _names(self): return [s.name for s in self._list()]
    def _add(self, kind, name, channel, start, length, inputs=(), files=(), **start_values):
        if not 1 <= channel <= 128: raise ValueError('channel must be 1 to 128')
        ed = self._ed; s = free(_CLASS[kind], ed.scene._doc); s.__dict__.update(_type=kind, _ed=ed, _in=list(inputs), _files=list(files), _n=length, _cs=int(start), _lo=0, _hi=0, _a0=0, _a1=0, _parts={}, _kids=[], _link=self._m)
        for k, v in {'blend_type': 'ALPHA_OVER', 'blend_alpha': 1.0, 'select': True, 'color_tag': 'NONE', 'channel': channel, 'use_default_fade': kind not in ('IMAGE', 'MOVIE', 'SCENE', 'META'), **_START.get(kind, {}), **start_values}.items(): s._set(k, v)
        s._set('name', ed._unique(name or kind.title(), s)); self._list().append(s); ed.active_strip = s
        if self._m is not None: self._m._fit()
        return s
    def new_image(self, name, filepath, channel, frame_start, fit_method='ORIGINAL'):
        s = self._add('IMAGE', name, channel, frame_start, 1, files=[filepath]); self._sized(s, fit_method, lambda p: _load(p).size); return s
    def new_movie(self, name, filepath, channel, frame_start, fit_method='ORIGINAL', stream=0):
        from . import _video, path as P
        p = P.abspath(filepath)
        if not os.path.exists(p): raise RuntimeError(f"Error: Strips.new_movie: unable to open movie file '{filepath}'")
        w, h, rate, n = _video.info(p); s = self._add('MOVIE', name, channel, frame_start, max(n, 1), files=[filepath]); self._sized(s, fit_method, lambda p: (w, h)); return s
    def _sized(self, s, fit, size):
        from . import path as P, _comp
        p = P.abspath(s._files[0])
        if fit not in ('FIT', 'FILL', 'STRETCH', 'ORIGINAL'): raise TypeError(f'Strips.new_image(): error with keyword argument "fit_method" -  enum "{fit}" not found in (\'FIT\', \'FILL\', \'STRETCH\', \'ORIGINAL\')')
        if fit == 'ORIGINAL' or not os.path.exists(p): return
        w, h = size(p); r = self._ed.scene.render; a, b = r.resolution_x / w, r.resolution_y / h; t = s.transform
        t.scale_x, t.scale_y = {'FIT': (min(a, b),) * 2, 'FILL': (max(a, b),) * 2, 'STRETCH': (a, b)}[fit]
    def new_scene(self, name, scene, channel, frame_start): return self._add('SCENE', name, channel, frame_start, scene.frame_end - scene.frame_start + 1, scene_input='CAMERA', _scene=scene._scene)
    def new_meta(self, name, channel, frame_start): return self._add('META', name, channel, frame_start, 1)
    def new_sound(self, *a, **k): _no('sound strips')
    def new_clip(self, *a, **k): _no('movie clip strips')
    def new_mask(self, *a, **k): _no('mask strips; use the compositor')
    def new_effect(self, name, type, channel, frame_start, length=0, input1=None, input2=None):
        if type not in _CLASS or type in ('IMAGE', 'MOVIE', 'SCENE', 'META'):
            if type == 'MULTICAM': _no('multicam strips')
            raise TypeError(f'Strips.new_effect(): error with argument 2, "type" -  enum "{type}" not found in {tuple(k for k in _CLASS if k not in ("IMAGE", "MOVIE", "SCENE", "META"))}')
        need = _INPUTS.get(type, 0); have = [i for i in (input1, input2) if i is not None]
        if len(have) < need: raise RuntimeError(f'Error: Strips.new_effect: effect takes {need} input strips')
        s = self._add(type, name, channel, frame_start, 1, have[:need])
        if not need: s._hi = 1 - max(int(length), 1)
        if type == 'COLOR': r = self._ed.scene.render; s._set('width', r.resolution_x); s._set('height', r.resolution_y)
        return s
    def remove(self, strip, _keep=False):
        l = self._list()
        if not any(x is strip for x in l): raise RuntimeError(f"Error: Strip '{getattr(strip, 'name', strip)}' not in scene '{self._ed.scene.name}'")
        l[:] = [x for x in l if x is not strip]
        if not _keep:
            for x in [x for x in l if any(i is strip for i in x._in)]: self.remove(x)
        if self._ed.active_strip is strip: self._ed.active_strip = None
class StripsTopLevel(_Strips):
    _m = None
    def __init__(self, ed): self._ed = ed
    def _list(self): return self._ed._list
class StripsMeta(_Strips):
    def __init__(self, m): self._m, self._ed = m, m._ed
    def _list(self): return self._m._kids
class _All(bpy_prop_collection):
    _what = 'Strips'
    def __init__(self, ed): self._ed = ed
    def _items(self):
        out = []
        def go(l):
            for s in l: out.append(s); go(s._kids)
        go(self._ed._list); return out
    def _names(self): return [s.name for s in self._items()]
class SequenceEditor:
    def __init__(self, uid): self.__dict__.update(_uid=uid, _list=[], active_strip=None, show_overlay_frame=False, use_prefetch=False, use_cache_raw=False, use_cache_final=False, proxy_storage='PER_STRIP', proxy_dir='', overlay_frame=0, use_overlay_frame_lock=False, show_missing_media=False)
    def __setattr__(self, k, v):
        if k not in self.__dict__: raise AttributeError(f"'SequenceEditor' object has no attribute '{k}'")
        self.__dict__[k] = v
    scene = id_data = property(lambda self: S.scene(self._uid)); strips = sequences = property(lambda self: StripsTopLevel(self)); strips_all = sequences_all = property(lambda self: _All(self)); meta_stack = property(lambda self: EmptyCollection('SequenceEditor.meta_stack')); channels = property(lambda self: EmptyCollection('SequenceEditor.channels'))
    def _unique(self, name, own):
        have = {s.name for s in self.strips_all if s is not own}; base, i = name, 1
        while name in have: name = f'{base}.{i:03d}'; i += 1
        return name
    def _copy(self, s):
        l = _pack(s, {}); n = _unpack(self, l, s._link); s._up()._list().append(n); n._set('name', self._unique(s.name, n)); return n
def editor(uid, make=False):
    if make and uid not in _editors: _editors[uid] = SequenceEditor(uid)
    return _editors.get(uid)


# ---- saving ----
def _values(o): return {**({'_font': o._get('_font')} if o._get('_font') else {}), **{p: list(v) if isinstance(v, tuple) or hasattr(v, 'to_list') else v for p in info_of(o) if (v := o._get(p)) is not None and isinstance(v, (int, float, str, bool, tuple, list)) or hasattr(v, 'to_list')}}
def info_of(o):
    from ._rna import info
    out, n = [], type(o).__name__
    while n: d = info(n); out += [k for k, v in d['props'].items() if v['t'] not in ('POINTER', 'COLLECTION')]; n = d['base']
    return out + (['_scene', '_camera'] if getattr(o, '_type', '') == 'SCENE' else [])
def _pack(s, at): return {'type': s._type, 'time': [s._n, s._cs, s._lo, s._hi, s._a0, s._a1], 'files': s._files, 'in': [at.get(id(i), -1) for i in s._in], 'values': _values(s), 'parts': {k: [type(p).__name__, _values(p)] for k, p in s._parts.items()}, 'kids': _pack_all(s._kids)}
def _pack_all(l): at = {id(s): i for i, s in enumerate(l)}; return [_pack(s, at) for s in l]
def _unpack(ed, d, link):
    s = free(_CLASS[d['type']], ed.scene._doc); n, cs, lo, hi, a0, a1 = d['time']; s.__dict__.update(_type=d['type'], _ed=ed, _in=[], _files=list(d['files']), _n=n, _cs=cs, _lo=lo, _hi=hi, _a0=a0, _a1=a1, _parts={}, _kids=[], _link=link)
    for k, v in d['values'].items(): s._set(k, tuple(v) if isinstance(v, list) else v)
    for k, (c, vs) in d['parts'].items():
        p = s._parts[k] = free(c, ed.scene._doc)
        for a, v in vs.items(): p._set(a, tuple(v) if isinstance(v, list) else v)
    s._kids[:] = _unpack_all(ed, d['kids'], s); return s
def _unpack_all(ed, l, link=None):
    out = [_unpack(ed, d, link) for d in l]
    for s, d in zip(out, l): s._in[:] = [out[i] for i in d['in'] if i >= 0]
    return out
def saved():
    """All sequences as plain data, scenes by name."""
    return {e.scene.name: _pack_all(e._list) for u, e in _editors.items() if u in {x[0] for x in S.doc.scenes()[0]}}
def restore(d):
    ids = {S.scene(x[0]).name: x[0] for x in S.doc.scenes()[0]}
    for n, l in d.items():
        if n in ids: e = editor(ids[n], True); e._list[:] = _unpack_all(e, l)


# ---- pictures ----
_pictures = {}
def _load(path):
    """A file as the sequencer has it; the last ones stay in memory."""
    key = (path, os.path.getmtime(path)); p = _pictures.pop(key, None)
    if p is None:
        px, deep = X.read_picture(path); p = X.SeqPicture(px, deep)
        while len(_pictures) > 15: del _pictures[next(iter(_pictures))]
    _pictures[key] = p; return p
def _index(s, f):
    i = max(0, min(f - s._cs, s._n - 1))
    if s.strobe > 1: i -= i % s.strobe
    return int((s._n - 1 - i if s.use_reverse_frames else i) + s._a0)
def _source(s, f, ctx):
    from . import path as P, _video
    w, h, k = ctx; t = s._type
    if t == 'IMAGE':
        p = P.abspath(s._files[min(_index(s, f), len(s._files) - 1)])
        if not os.path.exists(p): return None
        i = _load(p); return X.SeqPicture(i.bytes(), True) if s.alpha_mode == 'PREMUL' else i
    if t == 'MOVIE': return X.SeqPicture(_video.frame(P.abspath(s._files[0]), _index(s, f)).copy(), False)
    if t == 'COLOR': return X.SeqPicture.full(max(round(s.width * k), 1), max(round(s.height * k), 1), (*s.color, 1.0))
    if t == 'TEXT': return _text(s, w, h, k)
    if t == 'META': return _stack(s._kids, f, ctx)
    if t == 'SCENE': return _scene(s, f, w, h)
    raise X.Error(f'not supported by Xen3D: {t} strips')
def _scene(s, f, w, h):
    from ._ops.render import render_frame
    sc = s.scene
    if sc is None: return None
    if s.scene_input == 'SEQUENCER' and sc.sequence_editor: return X.SeqPicture(render(sc, sc.frame_start + _index(s, f), (w, h)), True)
    old = S.doc.current_scene(); S.activate(sc._scene); r = sc.render; keep = r.resolution_x, r.resolution_y, r.resolution_percentage, sc.camera, sc.frame_current
    try:
        r.resolution_x, r.resolution_y, r.resolution_percentage = w, h, 100
        if s.scene_camera is not None: sc.camera = s.scene_camera
        if sc.camera is None: return None
        sc.frame_set(sc.frame_start + _index(s, f)); return X.SeqPicture(render_frame(sc)[0], True)
    finally: r.resolution_x, r.resolution_y, r.resolution_percentage, sc.camera = keep[:4]; sc.frame_set(keep[4]); S.activate(old)
def _text(s, w, h, k):
    size = int(s.font_size * k); out = X.SeqPicture.full(w, h, (0.0,) * 4); font = None
    if s.use_bold or s.use_italic: _no('bold and italic text strips; set a font of that style')
    if s.font is not None and s.font.filepath not in ('', '<builtin>'):
        from . import path as P
        with open(P.abspath(s.font.filepath), 'rb') as fh: font = fh.read()
    if s.box_roundness and s.use_box: _no('round corners of a text box')
    if not s.text.strip() or size < 1: return out
    step_of = {c: int(X.text_line(c, size, font)[0] + .5) for c in set(s.text)}; width = lambda t: sum(step_of[c] for c in t)  # letters start on whole pixels
    _, tall, high, down = X.text_line('', size, font); high = int(np.ceil(high)); step = s.abs_space_line * k if s.use_absolute_line_spacing else high * s.space_line; down = np.ceil(down)
    lines = []
    for l in s.text.split('\n'):
        if s.wrap_width > 0 and width(l) > s.wrap_width * w:
            now = ''
            for word in l.split(' '):
                if now and width(now + ' ' + word) > s.wrap_width * w: lines.append(now); now = word
                else: now = now + ' ' + word if now else word
            lines.append(now)
        else: lines.append(l)
    wide = [width(l) for l in lines]; bw = max(wide); more = step * (len(lines) - 1); part = {'TOP': 0, 'CENTER': .5, 'BOTTOM': 1}[s.anchor_y]
    x = s.location[0] * w - bw * {'LEFT': 0, 'CENTER': .5, 'RIGHT': 1}[s.anchor_x]; y = s.location[1] * h
    if s.use_box: m = s.box_margin * w; bh = np.ceil(tall) + more; lo = int(np.floor(x - m + 1e-3)); b = int(np.floor(y + bh * (part - 1) - m)); out = out.stamp(np.ones((max(int(bh + 2 * m + .5), 1), max(int(bw + 2 * m + .5), 1), 4), 'f4'), lo, b, tuple(s.box_color))
    y = y + (high + more) * part - high + down; marks, seen = [], {}
    for i, l in enumerate(lines):
        at = int(np.floor(x + (bw - wide[i]) * {'LEFT': 0, 'CENTER': .5, 'RIGHT': 1}[s.alignment_x] + .5)); b = int(np.floor(y - i * step + .5)); row = []
        for ch in l:
            if not ch.isspace():
                if ch not in seen: seen[ch] = X.text_cover(ch, size, 'LEFT', font)
                if c := seen[ch]: row.append((c[0], at + int(c[1][0]), b + int(c[1][1])))
            at += step_of[ch]
        if row:  # one picture a line
            x0, y0 = min(r[1] for r in row), min(r[2] for r in row); q = np.zeros((max(r[2] + r[0].shape[0] for r in row) - y0, max(r[1] + r[0].shape[1] for r in row) - x0, 4), 'f4')
            for c, a, r in row: v = q[r - y0:r - y0 + c.shape[0], a - x0:a - x0 + c.shape[1]]; np.maximum(v, c, out=v)
            marks.append((q, x0, y0))
    over = marks
    if s.use_outline and s.outline_width > 0:
        r = s.outline_width * size / 2; n = int(np.ceil(r)) + 1; over = []
        for c, a, b in marks:
            q = np.pad(c[..., 0], n); o = q.copy()
            for j in range(-n, n + 1):
                for i in range(-n, n + 1):
                    v = min(max(r + .5 - (i * i + j * j) ** .5, 0), 1)
                    if v: o = np.maximum(o, np.roll(q, (j, i), (0, 1)) * v)
            over.append((np.ascontiguousarray(np.repeat(o[..., None], 4, 2), 'f4'), a - n, b - n))
    if s.use_shadow:
        d = s.shadow_offset * high; dx, dy = int(np.cos(s.shadow_angle) * d), int(-np.sin(s.shadow_angle) * d)
        for c, a, b in over:
            r = int(np.ceil(s.shadow_blur * size / 2)); c = np.pad(c, ((r, r), (r, r), (0, 0)))
            if r: v = X.SeqPicture(np.dstack([c[..., :1] * 0] * 3 + [c[..., :1]]), False).blur(r, r).linear()[..., 3:]; c = np.repeat(v, 4, 2).copy()
            out = out.stamp(np.ascontiguousarray(c, 'f4'), a - r + dx, b - r + dy, tuple(s.shadow_color))
    if over is not marks:
        for c, a, b in over: out = out.stamp(c, a, b, tuple(s.outline_color))
    for c, a, b in marks: out = out.stamp(c, a, b, tuple(s.color))
    return out
def _picture(s, f, ctx, below=None):
    """A strip's own picture in the frame's size, or None."""
    w, h, k = ctx; t = s._type
    if t == 'ADJUSTMENT': p = below
    elif t == 'SPEED': p = _speed(s, f, ctx)
    elif t in _INPUTS:
        a, b, c = s.frame_final_start, s.frame_final_duration, [_picture(i, f, ctx) or X.SeqPicture.full(w, h, (0.0,) * 4) for i in s._in]; u = (f - a) / b if s.use_default_fade else s.effect_fader
        if t in ('CROSS', 'GAMMA_CROSS'): p = c[0].blend(c[1], t, u)
        elif t == 'WIPE': p = c[0].wipe(c[1], u, s.transition_type, s.direction == 'OUT', s.angle, s.blur_width)
        elif t == 'ALPHA_OVER': p = c[1].blend(c[0], 'ALPHA_OVER', 1.0)
        elif t == 'ALPHA_UNDER': p = c[0].blend(c[1], 'ALPHA_OVER', 1.0)
        elif t == 'COLORMIX': p = c[0].blend(c[1], s.blend_effect, s.factor)
        elif t == 'GAUSSIAN_BLUR': p = c[0].blur(s.size_x * k, s.size_y * k)
        elif t == 'GLOW': p = c[0].glow(s.threshold, s.clamp, s.boost_factor, s.blur_radius * k, s.quality, s.use_only_boost)
        else: p = c[0].blend(c[1], t, 1.0)
    else: p = _source(s, f, ctx)
    if p is None: return None
    if s.use_deinterlace: _no('deinterlacing')
    r = s.transform; c = s.crop; own = k if t in ('IMAGE', 'MOVIE') else 1.0; q = (c.min_x, c.max_x, c.min_y, c.max_y); q = q if own == k and own != 1 else tuple(v * k for v in q) if own != k else q
    p = p.place(w, h, (r.scale_x * own, r.scale_y * own), (r.offset_x * k, r.offset_y * k), r.rotation, tuple(r.origin), q, (s.use_flip_x, s.use_flip_y), 'NEAREST' if r.filter == 'AUTO' and r.scale_x == r.scale_y == 1 and r.rotation == 0 and (r.offset_x * k) % 1 == (r.offset_y * k) % 1 == 0 else r.filter)
    if s.use_float: p = p.as_float()
    return p if s.color_saturation == 1 and s.color_multiply == 1 else p.adjust(s.color_saturation, s.color_multiply, s.multiply_alpha)
def _speed(s, f, ctx):
    i = s._in[0]; t = f - s.frame_final_start; a = i.frame_final_start; first = a - i._span()[0]; n = i._span()[1]; m = s.speed_control
    if m == 'STRETCH': at = first + t * (n - first) / max(s.frame_final_duration, 1)
    elif m == 'MULTIPLY': at = first + t * s.speed_factor if s.speed_factor >= 0 else n + t * s.speed_factor
    elif m == 'FRAME_NUMBER': at = s.speed_frame_number
    else: at = s.speed_length / 100 * n
    at = max(0.0, min(at, n - 1)); lo = int(at + 1e-6); p = _picture(i, i._span()[0] + lo, ctx); u = at - lo
    if s.use_frame_interpolate and u > 1e-6 and lo + 1 < n: q = _picture(i, i._span()[0] + lo + 1, ctx); p = p.blend(q, 'CROSS', u) if p and q else p
    return p
def _stack(l, f, ctx):
    on = sorted((s for s in l if not s.mute and s.frame_final_start <= f < s.frame_final_end), key=lambda s: s.channel); used = {id(i) for s in on for i in s._in}; out = None
    for s in on:
        if id(s) in used: continue
        p = _picture(s, f, ctx, out)
        if p is None: continue
        if out is None:
            if s.blend_type == 'REPLACE' or s.blend_alpha == 1 and s.blend_type in ('ALPHA_OVER', 'CROSS'): out = p; continue
            out = X.SeqPicture.full(ctx[0], ctx[1], (0.0,) * 4)
        out = out.blend(p, s.blend_type, s.blend_alpha)
    return out
def render(sc, f=None, size=None, solid=False):
    """The frame as the strips make it, in linear light with alpha multiplied in."""
    from ._comp import resolution
    w, h = size or resolution(sc); r = sc.render; k = r.resolution_percentage / 100 if size is None else w / max(r.resolution_x, 1); p = _stack(sc.sequence_editor._list, sc.frame_current if f is None else f, (w, h, k))
    if solid: p = X.SeqPicture.full(w, h, (0.0, 0.0, 0.0, 1.0)).blend(p, 'ALPHA_OVER', 1.0) if p is not None else X.SeqPicture.full(w, h, (0.0, 0.0, 0.0, 1.0))
    return p.linear() if p is not None else np.zeros((h, w, 4), 'f4')
