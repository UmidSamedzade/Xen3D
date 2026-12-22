"""Minimal reader of an uncompressed .blend file's block list and struct table, from the file's own self-description. Used by probe.py."""
import struct, re
class Field:
    __slots__ = ('name', 'full', 'type', 'ptr', 'dims', 'count', 'offset', 'size')
class Blend:
    def __init__(self, data):
        self.data = data
        assert data[:7] == b'BLENDER', data[:20]
        if data[7:8] == b'1': pos, self.version = int(data[7:9]), int(data[13:17]); fmt, n = '<4sIQqq', 32
        else: pos, self.version = 12, int(data[9:12]); fmt, n = '<4siQii', 24
        self.header = data[:pos]
        self.blocks = []  # (code, struct index, old address, offset, length, count)
        while True:
            code, a, b, c, d = struct.unpack_from(fmt, data, pos)
            if data[7:8] == b'1': sdna, old, ln, nr = a, b, c, d
            else: ln, old, sdna, nr = a, b, c, d
            pos += n
            if code == b'ENDB': break
            self.blocks.append((code, sdna, old, pos, ln, nr)); pos += ln
        off = next(b for b in self.blocks if b[0] == b'DNA1')[3]
        self.parse_dna(off)
    def parse_dna(self, base):
        d = self.data; p = base + 4
        def u32(p): return struct.unpack_from('<I', d, p)[0]
        def strings(p, tag):
            assert d[p:p + 4] == tag, (tag, d[p:p + 8]); n = u32(p + 4); p += 8; r = []
            for _ in range(n): e = d.index(b'\0', p); r.append(d[p:e].decode()); p = e + 1
            return r, p + (base - p) % 4
        names, p = strings(p, b'NAME'); self.types, p = strings(p, b'TYPE')
        assert d[p:p + 4] == b'TLEN'; p += 4
        self.sizes = struct.unpack_from('<%dH' % len(self.types), d, p); p += 2 * len(self.types); p += (base - p) % 4
        assert d[p:p + 4] == b'STRC'; n = u32(p + 4); p += 8
        self.structs = []; self.by_name = {}
        for i in range(n):
            t, nf = struct.unpack_from('<HH', d, p); p += 4; off = 0; fs = []
            for _ in range(nf):
                ft, fn = struct.unpack_from('<HH', d, p); p += 4; f = Field(); full = names[fn]
                f.full = full; f.type = self.types[ft]; f.ptr = full.count('*'); f.dims = [int(x) for x in re.findall(r'\[(\d+)\]', full)]
                f.name = re.match(r'[(*]*(\w+)', full).group(1); f.count = 1
                for x in f.dims: f.count *= x
                f.offset = off; f.size = (8 if f.ptr else self.sizes[ft]) * f.count; off += f.size; fs.append(f)
            assert off == self.sizes[t], (self.types[t], off, self.sizes[t])
            self.structs.append((self.types[t], fs)); self.by_name[self.types[t]] = i
    def leaves(self, name, prefix='', base=0):
        """Flat list of (path, type, is pointer, count, offset, size)."""
        out = []
        for f in self.structs[self.by_name[name]][1]:
            if f.ptr or f.type not in self.by_name: out.append((prefix + f.name, f.type, f.ptr > 0, f.count, base + f.offset, f.size))
            else:
                one = f.size // f.count
                for k in range(f.count): out += self.leaves(f.type, prefix + f.name + ('.' if f.count == 1 else '[%d].' % k), base + f.offset + k * one)
        return out
