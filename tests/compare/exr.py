"""Reads single-part scan-line OpenEXR files (uncompressed, ZIPS, ZIP; half, float, uint) with numpy alone, so that neither program's own reader is trusted."""
import struct, zlib
import numpy as np


def read(path):
    """(height, width, 4) float32 RGBA, top row first; a missing alpha is 1."""
    b = open(path, 'rb').read()
    if b[:4] != b'\x76\x2f\x31\x01': raise ValueError(f'{path}: not an OpenEXR file')
    if struct.unpack('<I', b[4:8])[0] & 0x1a00: raise ValueError(f'{path}: tiled, deep or multi-part files are not read here')
    i = 8; h = {}
    def text():
        nonlocal i
        e = b.index(0, i); s = b[i:e].decode(); i = e + 1; return s
    while b[i]:
        n = text(); text(); size = struct.unpack('<i', b[i:i + 4])[0]; h[n] = b[i + 4:i + 4 + size]; i += 4 + size
    i += 1; x0, y0, x1, y1 = struct.unpack('<4i', h['dataWindow']); w, H = x1 - x0 + 1, y1 - y0 + 1; comp = h['compression'][0]
    if comp not in (0, 2, 3): raise ValueError(f'{path}: compression {comp} is not read here')
    ch = []; c = h['channels']; j = 0
    while c[j]: e = c.index(0, j); ch.append((c[j:e].decode(), struct.unpack('<i', c[e + 1:e + 5])[0])); j = e + 17
    rows = 16 if comp == 3 else 1; chunks = (H + rows - 1) // rows; off = struct.unpack(f'<{chunks}Q', b[i:i + 8 * chunks]); wid = {0: 4, 1: 2, 2: 4}; typ = {0: '<u4', 1: '<f2', 2: '<f4'}
    line = sum(wid[t] for _, t in ch) * w; out = {n: np.zeros((H, w), np.float32) for n, _ in ch}
    for o in off:
        y, size = struct.unpack('<ii', b[o:o + 8]); d = b[o + 8:o + 8 + size]; k = min(rows, y1 - y + 1)
        if comp and size < line * k:
            a = np.frombuffer(zlib.decompress(d), np.uint8).astype(np.int64); a[1:] -= 128; a = np.cumsum(a).astype(np.uint8); m = (len(a) + 1) // 2; r = np.empty(len(a), np.uint8); r[0::2], r[1::2] = a[:m], a[m:]; d = r.tobytes()
        p = 0
        for l in range(k):
            for n, t in ch: out[n][y - y0 + l] = np.frombuffer(d, typ[t], w, p); p += w * wid[t]
    pick = lambda n: next((v for k, v in out.items() if k == n or k.endswith('.' + n)), None)
    r = [pick(n) for n in 'RGBA']; r[3] = np.ones((H, w), np.float32) if r[3] is None else r[3]
    if r[0] is None: g = next(iter(out.values())); r[:3] = [g, g, g]
    return np.stack([r[0] if x is None else x for x in r], -1)


def parts(path):
    """({channel name: (height, width) float32, top row first}, {header text}) of a file with any number of scan-line parts."""
    b = open(path, 'rb').read(); multi = struct.unpack('<I', b[4:8])[0] & 0x1000; i = 8; heads = []; out = {}; texts = {}
    def text():
        nonlocal i
        e = b.index(0, i); s = b[i:e].decode(); i = e + 1; return s
    while b[i]:
        h = {}
        while b[i]:
            n = text(); t = text(); size = struct.unpack('<i', b[i:i + 4])[0]; h[n] = b[i + 4:i + 4 + size]; i += 4 + size
            if t == 'string': texts[n] = h[n].decode()
        i += 1; heads.append(h)
        if not multi: break
    i += bool(multi); offs = []
    for h in heads:
        x0, y0, x1, y1 = struct.unpack('<4i', h['dataWindow']); comp = h['compression'][0]; rows = {0: 1, 2: 1, 3: 16}[comp]; n = (y1 - y0 + rows) // rows; offs.append((struct.unpack(f'<{n}Q', b[i:i + 8 * n]), rows, comp, x1 - x0 + 1, y0, y1)); i += 8 * n
    for h, (off, rows, comp, w, y0, y1) in zip(heads, offs):
        ch = []; c = h['channels']; j = 0
        while c[j]: e = c.index(0, j); ch.append((c[j:e].decode(), struct.unpack('<i', c[e + 1:e + 5])[0])); j = e + 17
        wid = {0: 4, 1: 2, 2: 4}; typ = {0: '<u4', 1: '<f2', 2: '<f4'}; line = sum(wid[t] for _, t in ch) * w; out.update({n: np.zeros((y1 - y0 + 1, w), np.float32) for n, _ in ch})
        for o in off:
            o += 4 * bool(multi); y, size = struct.unpack('<ii', b[o:o + 8]); d = b[o + 8:o + 8 + size]; k = min(rows, y1 - y + 1); p = 0
            if comp and size < line * k:
                a = np.frombuffer(zlib.decompress(d), np.uint8).astype(np.int64); a[1:] -= 128; a = np.cumsum(a).astype(np.uint8); m = (len(a) + 1) // 2; r = np.empty(len(a), np.uint8); r[0::2], r[1::2] = a[:m], a[m:]; d = r.tobytes()
            for l in range(k):
                for n, t in ch: out[n][y - y0 + l] = np.frombuffer(d, typ[t], w, p); p += w * wid[t]
    return out, texts
