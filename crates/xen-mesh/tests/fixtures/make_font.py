"""Draws the tiny test font (our own shapes, Apache-2.0 like the rest). Needs fontTools: python make_font.py tiny.ttf"""
import sys, math
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
def glyph(*loops):
    p = TTGlyphPen(None)
    for l in loops:
        p.moveTo(l[0])
        for s in l[1:]:
            if len(s) == 2 and isinstance(s[0], tuple): p.qCurveTo(*s)
            else: p.lineTo(s)
        p.closePath()
    return p.glyph()
box = lambda x, y, w, h: [(x, y), (x, y + h), (x + w, y + h), (x + w, y)]                       # clockwise: filled
def ring(cx, cy, r, back=False):
    k = [(cx + round(r * (1 if q < 90 or q > 270 else 0 if q in (90, 270) else -1)), cy + round(r * (1 if 0 < q < 180 else 0 if q in (0, 180) else -1))) for q in range(0, 360, 45)]
    k = k if back else k[:1] + k[:0:-1]; l = [k[0]]
    for i in (1, 3, 5, 7): l.append((k[i], k[(i + 1) % 8]))
    return l
G = {'.notdef': (600, glyph(box(50, 0, 500, 700))), 'space': (300, glyph()), 'I': (260, glyph(box(80, 0, 100, 700))), 'H': (720, glyph([(80, 0), (80, 700), (180, 700), (180, 400), (540, 400), (540, 700), (640, 700), (640, 0), (540, 0), (540, 300), (180, 300), (180, 0)])),
    'o': (560, glyph(ring(280, 240, 250), ring(280, 240, 150, True))), 'i': (240, glyph(box(70, 0, 100, 500), box(70, 600, 100, 100))), 'A': (680, glyph([(20, 0), (290, 700), (390, 700), (660, 0), (550, 0), (480, 180), (200, 180), (130, 0)], [(240, 280), (440, 280), (340, 560)])),
    'V': (680, glyph([(290, 0), (20, 700), (130, 700), (340, 140), (550, 700), (660, 700), (390, 0)])), 'plus': (600, glyph(box(50, 300, 500, 100), box(250, 100, 100, 500)))}  # plus: two boxes that overlap
f = FontBuilder(1000, isTTF=True); f.setupGlyphOrder(list(G)); f.setupCharacterMap({32: 'space', 43: 'plus', **{ord(c): c for c in 'IHoiAV'}}); f.setupGlyf({k: v[1] for k, v in G.items()})
f.setupHorizontalMetrics({k: (v[0], getattr(f.font['glyf'][k], 'xMin', 0)) for k, v in G.items()}); f.setupHorizontalHeader(ascent=800, descent=-200); f.setupNameTable({'familyName': 'Xen Tiny', 'styleName': 'Regular'}); f.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200); f.setupPost()
f.font['head'].created = f.font['head'].modified = 0; f.font.recalcTimestamp = False; f.save(sys.argv[1])
