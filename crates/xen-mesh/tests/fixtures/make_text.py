"""Reference meshes of text in the test font tiny.ttf. blender -b --factory-startup --python make_text.py -- text.json"""
import bpy, sys, os, json, math
out = []; FONT = bpy.data.fonts.load(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'tiny.ttf')); R = lambda v: [float('%.7g' % x) for x in v]
def link(n, d): o = bpy.data.objects.new(n, d); bpy.context.collection.objects.link(o); return o
def case(body, boxes=(), follow=None, **k):
    t = bpy.data.curves.new('t', 'FONT'); t.body = body; t.font = FONT; o = link('t', t); f = None; bpy.context.view_layer.objects.active = o
    for a, v in {'fill_mode': 'NONE', 'resolution_u': 3, **k}.items(): setattr(t, a, v)
    for i, b in enumerate(boxes):
        if i: bpy.context.view_layer.update(); bpy.ops.font.textbox_add()
        q = t.text_boxes[i]; q.x, q.y, q.width, q.height = b
    if follow:
        kind, pts, cyclic = follow; c = bpy.data.curves.new('f', 'CURVE'); c.dimensions = '3D'; c.resolution_u = 4; s = c.splines.new(kind); P = s.bezier_points if kind == 'BEZIER' else s.points; P.add(len(pts) - 1); s.use_cyclic_u = cyclic
        for a, b in zip(P, pts):
            a.co = b if kind == 'BEZIER' else (*b, 1)
            if kind == 'BEZIER': a.handle_left_type = a.handle_right_type = 'AUTO'
        t.follow_curve = link('f', c); f = dict(kind=kind, pts=pts, cyclic=cyclic)
    bpy.context.view_layer.update(); m = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    if not all(math.isfinite(x) for v in m.vertices for x in v.co): print('left out: Blender divides by zero', body, boxes, k); return
    out.append(dict(body=body, boxes=[x for b in boxes for x in b], follow=f, set={'fill_mode': 'NONE', 'resolution_u': 3, **k}, v=[R(v.co) for v in m.vertices], f=len(m.polygons), area=sum(p.area for p in m.polygons)))
for b in ('IH', 'Ho', 'oAV i', 'I\nH\n\nA', 'I\tI', 'HHHH\tI', '\tI'):
    case(b)
    for a in ('CENTER', 'RIGHT', 'JUSTIFY', 'FLUSH'): case(b, align_x=a, space_character=1.3, space_word=1.4)
    for a in ('TOP', 'CENTER', 'BOTTOM', 'BOTTOM_BASELINE', 'TOP_BASELINE'): case(b, align_y=a, space_line=1.3, size=1.5)
for b in ('IH', 'o', 'A', '+'):
    for k in (dict(), dict(extrude=.1), dict(extrude=.1, bevel_depth=.01, bevel_resolution=1), dict(offset=.02), dict(shear=.3)): case(b, fill_mode='BOTH', **k)
T = ('II II II', 'II  II I', 'I H   I  A', ' II III', 'III  III', 'II     II', 'HHHH I\nI  III HH', 'A V o i A V I I H')
for t in T:
    for w in (1.0, 1.4, 2.2, 3.3):
        for a in ('LEFT', 'CENTER', 'RIGHT', 'FLUSH'): case(t, [(.5, .25, w, 0)], align_x=a)
        case(t, [(0, 0, w, 0)], space_character=1.2, space_word=1.5)
    case(t, [(0, 0, 1.4, 1), (3, 0, 1.2, 2.2), (6, 1, 2, 1)]); case(t, [(0, 0, 1.4, 2), (3, 0, 1.2, 0)], align_y='CENTER')
    for a in ('TOP', 'CENTER', 'BOTTOM', 'BOTTOM_BASELINE', 'TOP_BASELINE'): case(t, [(0, 0, 1.4, 4), (3, 0, 1.4, 4)], align_y=a, space_line=1.5); case(t, [(0, 1, 2.8, 4)], align_y=a, size=2)
    for h in (.5, 1.5, 2, 3): case(t, [(0, 0, 1.4, h)], overflow='TRUNCATE'); case(t, [(0, 0, 1.4, h), (2, 0, 1.4, h)], overflow='TRUNCATE', space_line=1.5, size=.9)
for w in (2.246, 3.036, 3.826, 2.2, 1.8): case('I I I I I I IIIII', [(0, 0, w, 0)], align_x='JUSTIFY'); case('II I III  I III IIIII', [(0, 0, w + 1, 0)], align_x='JUSTIFY')
for t in ('I II  I III', 'I II   I III', 'II  I  I  III', 'I  I'):
    for w in (1.2, 1.7, 2.0, 2.2, 2.5, 2.8, 3.1, 3.4): case(t, [(0, 0, w, 0)], align_x='JUSTIFY')
case('IH', size=2, offset_x=.3, offset_y=.1); case('IH I', [(1, 1, 3, 0)], size=2, offset_x=.3, offset_y=.1)
B = [(2,1,0),(3,1,0),(3,3,0),(5,4,1)]
for F in (('POLY', B, False), ('POLY', B, True), ('BEZIER', B, False), ('BEZIER', B, True), ('POLY', [(0,0,0),(.5,0,0)], False)):
    for t in ('IH', 'I H\nHIA', 'HoAV iAVoHH'):
        for a in ('LEFT', 'CENTER', 'RIGHT', 'FLUSH'): case(t, follow=F, align_x=a)
        case(t, follow=F, align_y='CENTER', size=.5); case(t, follow=F, size=1.3, offset_x=.4, offset_y=.2, shear=.2); case(t, follow=F, space_character=1.3, space_word=1.2)
json.dump(out, open(sys.argv[sys.argv.index('--') + 1], 'w'), separators=(',', ':')); print('cases', len(out))
