"""Video files. The `ffmpeg` program on PATH writes and reads them; PNG pictures in a QuickTime file need no other program."""
import os, shutil, struct, subprocess
from _xen3d_lazy import json, np
import _xen3d as X

EXT = {'MPEG4': '.mp4', 'MKV': '.mkv', 'WEBM': '.webm', 'AVI': '.avi', 'DV': '.dv', 'FLASH': '.flv', 'MPEG1': '.mpg', 'MPEG2': '.dvd', 'OGG': '.ogv', 'QUICKTIME': '.mov'}
# Encoders to look for, best first, and the pixel layout for RGB and RGBA.
_CODEC = {'H264': (('libx264', 'h264_mf', 'h264_nvenc', 'h264_qsv', 'h264_amf'), 'yuv420p'), 'H265': (('libx265', 'hevc_mf', 'hevc_nvenc', 'hevc_qsv', 'hevc_amf'), 'yuv420p'), 'AV1': (('libaom-av1', 'libsvtav1', 'librav1e'), 'yuv420p'), 'WEBM': (('libvpx-vp9',), 'yuv420p'),
          'PRORES': (('prores_ks',), 'yuv422p10le'), 'PNG': (('png',), 'rgb24'), 'QTRLE': (('qtrle',), 'rgb24'), 'FFV1': (('ffv1',), 'bgr0'), 'HUFFYUV': (('huffyuv',), 'rgb24'), 'DNXHD': (('dnxhd',), 'yuv422p'), 'MPEG4': (('mpeg4',), 'yuv420p'), 'MPEG2': (('mpeg2video',), 'yuv420p'), 'MPEG1': (('mpeg1video',), 'yuv420p'),
          'FLASH': (('flv',), 'yuv420p'), 'THEORA': (('libtheora',), 'yuv420p'), 'DV': (('dvvideo',), 'yuv420p')}
_ALPHA = {'PNG': 'rgba', 'QTRLE': 'argb', 'FFV1': 'bgra', 'HUFFYUV': 'bgra', 'WEBM': 'yuva420p', 'PRORES': 'yuva444p10le'}
_MUXER = {'MPEG4': 'mp4', 'MKV': 'matroska', 'WEBM': 'webm', 'AVI': 'avi', 'DV': 'dv', 'FLASH': 'flv', 'MPEG1': 'mpeg', 'MPEG2': 'dvd', 'OGG': 'ogg', 'QUICKTIME': 'mov'}
_FITS = {'WEBM': ('WEBM', 'AV1'), 'OGG': ('THEORA',), 'DV': ('DV',), 'FLASH': ('FLASH', 'H264'), 'MPEG1': ('MPEG1',)}
_CRF = {'LOSSLESS': 0, 'PERC_LOSSLESS': 17, 'HIGH': 20, 'MEDIUM': 23, 'LOW': 26, 'VERYLOW': 29, 'LOWEST': 32}
_encoders = None


def program(name='ffmpeg'): return shutil.which(name)
def _need(what):
    p = program()
    if p is None: raise X.Error(f'not supported by Xen3D: {what} without the ffmpeg program on PATH. Install ffmpeg, write an image sequence, or choose the QUICKTIME format with the PNG codec, which needs nothing')
    return p
def _quiet(): return {'creationflags': subprocess.CREATE_NO_WINDOW} if os.name == 'nt' else {}
def _has():
    global _encoders
    if _encoders is None: _encoders = {l.split()[1] for l in subprocess.run([program(), '-hide_banner', '-encoders'], capture_output=True, text=True, **_quiet()).stdout.splitlines() if len(l.split()) > 1}
    return _encoders


def path_of(scene, frames, preview=False):
    """The file an animation goes to: the first and last frame are part of the name unless it names a video file itself."""
    import re
    from . import path as P, _comp
    r = scene.render; p = P.abspath(_comp.expand(scene, r.filepath)); ext = EXT[r.ffmpeg.format]; head, name = os.path.split(p); a, b = frames[0], frames[-1]
    if '#' in name: name = re.sub('#+', lambda m: f'{a:0{len(m[0])}d}-{b:0{len(m[0])}d}', name, count=1)
    elif r.use_file_extension and not name.lower().endswith(ext): name += f'{a:04d}-{b:04d}'
    if r.use_file_extension and not name.lower().endswith(ext): name += ext
    return os.path.join(head, name) if head else name


class Film:
    """A video that frames are added to: height x width x 4 bytes, the bottom row first."""
    def __init__(self, scene, frames, path=None):
        r = scene.render; f = r.ffmpeg; self.path = path or path_of(scene, frames); self.scene, self.f, self.run, self.boxes = scene, f, None, None; self.alpha = r.image_settings.color_mode == 'RGBA'; self.gray = r.image_settings.color_mode == 'BW'
        self.rate = (r.fps, r.fps_base); self.codec = 'PNG' if f.codec == 'NONE' else f.codec
        if f.audio_codec != 'NONE': raise X.Error('not supported by Xen3D: sound in videos; set render.ffmpeg.audio_codec to NONE')
        if f.use_autosplit: raise X.Error('not supported by Xen3D: videos split into several files (ffmpeg.use_autosplit)')
        if self.codec not in _FITS.get(f.format, (self.codec,)): raise RuntimeError('Error: Could not initialize streams, probably unsupported codec combination')
        self.plain = f.format == 'QUICKTIME' and self.codec == 'PNG'
        if not self.plain:
            _need(f'{f.codec} video in a {f.format} file'); self.name = next((n for n in _CODEC[self.codec][0] if n in _has()), None)
            if self.name is None: raise X.Error(f'not supported by Xen3D: {f.codec} video: the ffmpeg program on PATH has none of the encoders {", ".join(_CODEC[self.codec][0])}')
        if os.path.exists(self.path) and not r.use_overwrite: raise RuntimeError(f"Error: '{self.path}' exists and render.use_overwrite is off")
        os.makedirs(os.path.dirname(self.path) or '.', exist_ok=True); self.size = None
    def _start(self, w, h):
        self.size = (w, h)
        if self.plain: self.out = open(self.path, 'wb'); self.boxes = []; self.out.write(_box(b'ftyp', b'qt  ' + struct.pack('>I', 0x200) + b'qt  ')); self.mdat = self.out.tell(); self.out.write(struct.pack('>I4sQ', 1, b'mdat', 0)); return
        f = self.f; alpha = self.alpha and self.codec in _ALPHA; yuv = _CODEC[self.codec][1]; layout = _ALPHA[self.codec] if alpha else yuv
        if '420p' in layout and (w % 2 or h % 2): raise RuntimeError(f"Error: {'width' if w % 2 else 'height'} not divisible by 2 ({w}x{h})")
        a = ['-c:v', self.name, '-pix_fmt', layout, '-g', str(f.gopsize)]; n = self.name
        if f.use_max_b_frames or self.codec in ('H264', 'H265'): a += ['-bf', str(f.max_b_frames if f.use_max_b_frames else 0)]
        crf = {'CUSTOM': f.custom_constant_rate_factor}.get(f.constant_rate_factor, _CRF.get(f.constant_rate_factor)); lossless = f.use_lossless_output or crf == 0
        if n in ('libx264', 'libx265', 'libaom-av1', 'libsvtav1', 'libvpx-vp9', 'librav1e') and (crf is not None or lossless):
            if n == 'libvpx-vp9': a += ['-lossless', '1'] if lossless else ['-crf', str(crf), '-b:v', '0']
            elif n == 'libx265' and lossless: a += ['-x265-params', 'lossless=1']
            elif n == 'librav1e': a += ['-qp', str(min(crf * 4, 255))]
            else: a += ['-crf', str(crf or 0)] + (['-b:v', '0'] if n == 'libaom-av1' else [])
        elif self.codec in ('H264', 'H265', 'AV1', 'WEBM', 'MPEG4', 'MPEG2', 'MPEG1', 'FLASH', 'THEORA'): a += ['-b:v', f'{f.video_bitrate}k', '-maxrate', f'{max(f.maxrate, f.video_bitrate)}k', '-minrate', f'{f.minrate}k', '-bufsize', f'{f.buffersize}k'] if self.codec != 'THEORA' else ['-b:v', f'{f.video_bitrate}k']
        p = f.ffmpeg_preset
        if n in ('libx264', 'libx265'): a += ['-preset', {'BEST': 'slow', 'GOOD': 'medium', 'REALTIME': 'superfast'}[p]]
        elif n in ('libvpx-vp9', 'libaom-av1'): a += ['-row-mt', '1'] + (['-deadline', {'BEST': 'best', 'GOOD': 'good', 'REALTIME': 'realtime'}[p]] if n == 'libvpx-vp9' else ['-usage', 'realtime' if p == 'REALTIME' else 'good']) + ['-cpu-used', {'BEST': '1', 'GOOD': '4', 'REALTIME': '8'}[p]]
        elif n == 'libsvtav1': a += ['-preset', {'BEST': '3', 'GOOD': '6', 'REALTIME': '10'}[p]]
        elif n == 'prores_ks': a += ['-profile:v', '4' if alpha else {'422_PROXY': '0', '422_LT': '1', '422_STD': '2', '422_HQ': '3', '4444': '4', '4444_XQ': '5'}.get(f.ffmpeg_prores_profile, '2')]
        if n == 'libx265' and f.format in ('MPEG4', 'QUICKTIME'): a += ['-tag:v', 'hvc1']
        if layout.startswith('yuv'): a = ['-vf', 'scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+bicubic,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709'] + a + ['-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv']
        rate = f'{round(self.rate[0] * 1000)}/{round(self.rate[1] * 1000)}' if self.rate[1] != int(self.rate[1]) else f'{self.rate[0]}/{int(self.rate[1])}'
        self.log = __import__('tempfile').TemporaryFile()
        self.run = subprocess.Popen([program(), '-y', '-hide_banner', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', f'{w}x{h}', '-r', rate, '-i', '-', '-an', *a, '-f', _MUXER[f.format], self.path], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=self.log, **_quiet())
    def add(self, px):
        h, w = px.shape[:2]
        if self.size is None: self._start(w, h)
        if (w, h) != self.size: raise RuntimeError('Error: the size of the picture changed within a video')
        px = np.ascontiguousarray(px[::-1])
        if self.gray: g = np.rint(px[..., :3].astype('f4') @ np.array([.2126, .7152, .0722], 'f4')).astype('u1'); px = np.dstack([g, g, g, px[..., 3]])
        if self.plain: d = X.png_bytes(px, self.alpha); self.boxes.append(len(d)); self.out.write(d); return
        try: self.run.stdin.write(px.tobytes())
        except OSError: self._fail()
    def _fail(self):
        run, self.run = self.run, None
        try: run.stdin.close()
        except OSError: pass
        run.wait(); self.log.seek(0); lines = self.log.read().decode(errors='replace').strip().splitlines(); raise RuntimeError(f'Error: ffmpeg could not write {self.path!r}: ' + ' | '.join(lines[:3]))
    def close(self):
        if self.size is None: raise RuntimeError('Error: a video without frames')
        if self.plain: self._mov(); return self.path
        self.run.stdin.close()
        if self.run.wait(): self._fail()
        self.run = None; return self.path
    def drop(self):
        """After an error: stop, and leave no half a file."""
        if self.run is not None:
            self.run.kill(); self.run.wait()
        if self.boxes is not None: self.out.close()
        if self.size is not None and os.path.exists(self.path): os.remove(self.path)
    def _mov(self):
        w, h = self.size; n = len(self.boxes); end = self.out.tell(); scale = round(self.rate[0] * 1000); step = round(self.rate[1] * 1000); long = n * step; I = lambda *v: struct.pack(f'>{len(v)}I', *v)
        unit = I(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000); depth = 32 if self.alpha else 24
        sample = b'\0' * 6 + struct.pack('>HHH4sIIHHIIIH', 1, 0, 0, b'xen3', 0, 512, w, h, 0x480000, 0x480000, 0, 1) + b'\x03PNG' + b'\0' * 28 + struct.pack('>Hh', depth, -1)
        offsets, at = [], self.mdat + 16
        for b in self.boxes: offsets.append(at); at += b
        table = _box(b'stbl', _box(b'stsd', I(0, 1) + _box(b'png ', sample)), _box(b'stts', I(0, 1, n, step)), _box(b'stsc', I(0, 1, 1, 1, 1)), _box(b'stsz', I(0, 0, n, *self.boxes)), _box(b'co64', I(0, n) + struct.pack(f'>{n}Q', *offsets)))
        data = _box(b'dinf', _box(b'dref', I(0, 1) + _box(b'url ', I(1)))); name = lambda a, b: _box(b'hdlr', I(0) + a + b + I(0, 0, 0) + b'\0')
        media = _box(b'mdia', _box(b'mdhd', I(0, 0, 0, scale, long, 0)), name(b'mhlr', b'vide'), _box(b'minf', _box(b'vmhd', I(1) + struct.pack('>4H', 0x40, 0x8000, 0x8000, 0x8000)), name(b'dhlr', b'url '), data, table))
        track = _box(b'trak', _box(b'tkhd', I(15, 0, 0, 1, 0, long, 0, 0, 0, 0) + unit + I(w << 16, h << 16)), media)
        self.out.write(_box(b'moov', _box(b'mvhd', I(0, 0, 0, scale, long, 0x10000, 0x1000000, 0, 0) + unit + I(0, 0, 0, 0, 0, 0, 2)), track)); self.out.seek(self.mdat); self.out.write(struct.pack('>I4sQ', 1, b'mdat', end - self.mdat)); self.out.close(); self.boxes = None
def _box(kind, *parts): d = b''.join(parts); return struct.pack('>I4s', len(d) + 8, kind) + d


# ---- reading ----
_info, _reader = {}, {}
def info(path):
    """(width, height, frames a second, frames) of a video file."""
    key = (path, os.path.getmtime(path))
    if key not in _info:
        _need('reading video files'); p = program('ffprobe')
        if p is None: raise X.Error('not supported by Xen3D: reading video files without the ffprobe program (it comes with ffmpeg) on PATH')
        r = subprocess.run([p, '-v', 'error', '-select_streams', 'v:0', '-count_packets', '-show_entries', 'stream=width,height,avg_frame_rate,r_frame_rate,nb_read_packets', '-of', 'json', path], capture_output=True, text=True, **_quiet())
        s = (json.loads(r.stdout or '{}').get('streams') or [None])[0]
        if s is None: raise RuntimeError(f"Error: cannot read the video '{path}': {r.stderr.strip()}")
        rate = lambda t: (lambda a, _, b: float(a) / float(b or 1) if float(b or 1) else 0.0)(*t.partition('/')); _info[key] = (s['width'], s['height'], rate(s['avg_frame_rate']) or rate(s['r_frame_rate']), int(s['nb_read_packets']))
    return _info[key]
def frame(path, i):
    """One frame, the bottom row first: height x width x 4 bytes. Frames in order come from one run of ffmpeg."""
    w, h, rate, n = info(path); i = max(0, min(i, n - 1)); r = _reader.get(path)
    if r and r[1] == i + 1: return r[2]
    if not r or not r[1] <= i < r[1] + 100:
        if r: _stop(path)
        p = subprocess.Popen([program(), '-hide_banner', '-loglevel', 'error', '-i', path, '-map', '0:v:0', '-vf', f'select=gte(n\\,{i})', '-fps_mode', 'passthrough', '-pix_fmt', 'rgba', '-sws_flags', 'accurate_rnd+full_chroma_int+bicubic', '-f', 'rawvideo', '-'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL, **_quiet()); r = _reader[path] = [p, i, None]
        while len(_reader) > 8: _stop(next(iter(_reader)))
    while r[1] <= i:
        b = r[0].stdout.read(w * h * 4)
        if len(b) < w * h * 4: _stop(path); raise RuntimeError(f"Error: cannot read frame {i} of the video '{path}'")
        r[2] = b if not isinstance(b, bytes) else np.frombuffer(b, 'u1').reshape(h, w, 4)[::-1]; r[1] += 1
    return r[2]
def _stop(path):
    p = _reader.pop(path)[0]; p.kill(); p.wait()
def stop():
    for p in list(_reader): _stop(p)
__import__('atexit').register(stop)
