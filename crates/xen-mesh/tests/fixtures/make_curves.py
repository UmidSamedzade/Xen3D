"""Reference meshes of curves and primitives. blender -b --factory-startup --python make_curves.py -- curves.json"""
import bpy, sys, json, math, random
out = []; R = lambda v: [float('%.7g' % x) for x in v]
def mesh_of(o):
    m = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    uv = m.uv_layers.active.data if m.uv_layers else None
    return dict(v=[R(v.co) for v in m.vertices], e=len(m.edges), f=len(m.polygons), area=sum(p.area for p in m.polygons), n=R(sum((p.normal * p.area for p in m.polygons), __import__('mathutils').Vector())), smooth=sum(p.use_smooth for p in m.polygons),
        uv=[] if not uv else R([sum(abs(sum(uv[l].uv[0] * uv[p.loop_indices[(i + 1) % p.loop_total]].uv[1] - uv[l].uv[1] * uv[p.loop_indices[(i + 1) % p.loop_total]].uv[0] for i, l in enumerate(p.loop_indices))) / 2 for p in m.polygons if p.loop_total == 4)]))
def case(name, splines, bevel=None, taper=None, **kw):
    def curve(n, splines, kw):
        c = bpy.data.curves.new(n, 'CURVE'); c.dimensions = '3D'
        for k, v in kw.items():
            if k != 'res': setattr(c, k, v)
        c.resolution_u = kw.get('res', 4); js = []
        for kind, pts, opt in splines:
            s = c.splines.new(kind); P = s.bezier_points if kind == 'BEZIER' else s.points; P.add(len(pts) - 1)
            for i, (p, q) in enumerate(zip(P, pts)):
                if kind == 'BEZIER': p.co = q; h = opt.get('h', 'AUTO'); p.handle_left_type = p.handle_right_type = h
                else: p.co = (*q, opt.get('w', [1] * len(pts))[i])
                p.radius = opt.get('radius', [1] * len(pts))[i]; p.tilt = opt.get('tilt', [0] * len(pts))[i]
            if kind == 'NURBS': s.order_u = opt.get('order', 4); s.use_endpoint_u = opt.get('endpoint', True)
            s.use_cyclic_u = opt.get('cyclic', False); s.use_smooth = opt.get('smooth', True); js.append((s, kind, opt))
        o = bpy.data.objects.new(n, c); bpy.context.collection.objects.link(o); bpy.context.view_layer.update(); sp = []
        for s, kind, opt in js:
            B = kind == 'BEZIER'; sp.append(dict(kind=kind, cyclic=s.use_cyclic_u, order=s.order_u, use_endpoint=s.use_endpoint_u, use_bezier=False, resolution=s.resolution_u, smooth=s.use_smooth, material_index=0,
                points=[dict(co=R(p.co[:3]), handle_left=R(p.handle_left) if B else [0, 0, 0], handle_right=R(p.handle_right) if B else [0, 0, 0], handle_left_type=p.handle_left_type if B else 'AUTO', handle_right_type=p.handle_right_type if B else 'AUTO', w=1 if B else p.co[3], radius=p.radius, tilt=p.tilt) for p in (s.bezier_points if B else s.points)]))
        return o, dict(splines=sp, props={k: v for k, v in kw.items() if k != 'res' and k not in ('bevel_object', 'taper_object')})
    b = None
    if bevel: bo, b = curve('b', bevel, dict(dimensions='2D')); kw = dict(kw, bevel_mode='OBJECT', bevel_object=bo)
    t = None
    if taper: to, t = curve('t', taper, dict(dimensions='3D')); kw = dict(kw, taper_object=to)
    o, j = curve(name, splines, kw); out.append(dict(name=name, curve=j, bevel=b, taper=t, mesh=mesh_of(o)))
C = [(0,0,0),(1,0,0),(1,1,0),(1,1,1),(0,2,1)]; Q = [(0,0,0),(1,0,0),(1,1,0),(0,1,0)]; L = Q[:3]; cy = dict(cyclic=True)
random.seed(4); W = [(random.uniform(-1,1), random.uniform(-1,1), random.uniform(-1,1)) for _ in range(7)]
for n, d in [('x',(1,0,0)),('-x',(-1,0,0)),('y',(0,1,0)),('-y',(0,-1,0)),('z',(0,0,1)),('-z',(0,0,-1)),('d',(1,2,3)),('e',(-1,2,-3))]: case('dir ' + n, [('POLY', [(0,0,0), d], {})], bevel_depth=.1, bevel_resolution=1)
for f in ('FULL','HALF','FRONT','BACK'):
    for r in (0,1,2,4): case(f'profile {f} {r}', [('POLY', L, {})], bevel_depth=.1, bevel_resolution=r, fill_mode=f); case(f'profile extrude {f} {r}', [('POLY', L, {})], bevel_depth=.1, bevel_resolution=r, extrude=.3, fill_mode=f)
for t in ('MINIMUM','Z_UP'):
    for nm, P in (('C',C),('W',W)):
        for c in (0,1):
            case(f'twist {t} {nm} {c}', [('POLY', P, dict(cyclic=bool(c)))], bevel_depth=.1, bevel_resolution=0, twist_mode=t)
            case(f'twist bezier {t} {nm} {c}', [('BEZIER', P, dict(cyclic=bool(c)))], bevel_depth=.1, bevel_resolution=1, twist_mode=t)
for e in (True, False):
    for c in (True, False):
        for o in (2,3,4,5):
            case(f'nurbs {e} {c} {o}', [('NURBS', W, dict(cyclic=c, endpoint=e, order=o, w=[1,2,1,.5,1,1,3]))], res=3)
for h in ('AUTO','VECTOR','ALIGNED','FREE'):
    for c in (True, False): case(f'bezier {h} {c}', [('BEZIER', W, dict(cyclic=c, h=h))], res=5)
case('tilt radius', [('BEZIER', W, dict(tilt=[0,.5,1,2,0,-1,3], radius=[1,2,.5,0,1,1,1]))], bevel_depth=.05, bevel_resolution=2)
case('tilt radius poly cyclic', [('POLY', W, dict(cyclic=True, tilt=[0,.5,1,2,0,-1,.3], radius=[1,2,.5,0,1,1,1]))], bevel_depth=.05, bevel_resolution=2)
case('caps', [('BEZIER', W, {})], bevel_depth=.05, bevel_resolution=2, use_fill_caps=True); case('flat shaded', [('POLY', W, dict(smooth=False))], bevel_depth=.05)
for m in ('RESOLUTION','SEGMENTS','SPLINE'): case('factor ' + m, [('BEZIER', W, {})], bevel_depth=.05, bevel_factor_start=.21, bevel_factor_end=.77, bevel_factor_mapping_start=m, bevel_factor_mapping_end=m)
case('object', [('BEZIER', W, {})], bevel=[('POLY', [(-.1,-.05,0),(.1,-.05,0),(.1,.05,0),(-.1,.05,0)], cy)], use_fill_caps=True); case('object open', [('POLY', C, {})], bevel=[('POLY', [(-.1,-.05,0),(.1,-.05,0),(.1,.05,0)], {})]); case('object round', [('POLY', C, cy)], bevel=[('BEZIER', [(-.1,0,0),(0,.1,0),(.1,0,0),(0,-.1,0)], cy)])
S = [('POLY', [(0,0,0),(3,0,0),(3,2,0),(1.5,.6,0),(0,2,0)], cy), ('POLY', [(.3,.3,0),(.8,.3,0),(.8,.8,0),(.3,.8,0)], cy), ('BEZIER', [(5,0,0),(6,1,0),(5,2,0),(4,1,0)], cy)]
for f in ('NONE','FRONT','BACK','BOTH'):
    for nm, k in (('flat',{}),('offset',dict(offset=.03)),('extrude',dict(extrude=.2)),('bevel',dict(extrude=.2,bevel_depth=.04,bevel_resolution=2)),('bevel only',dict(bevel_depth=.04))): case(f'2d {f} {nm}', S, dimensions='2D', fill_mode=f, **k)
case('2d spike', [('POLY', [(0,0,0),(4,.2,0),(0,.4,0)], cy)], dimensions='2D', fill_mode='BOTH', bevel_depth=.05); case('2d open', [('POLY', [(0,0,0),(1,0,0),(1,1,0)], {})], dimensions='2D', fill_mode='BOTH', bevel_depth=.05, extrude=.1); case('2d radius', [('POLY', Q, dict(cyclic=True, radius=[1,2,1,.5]))], dimensions='2D', fill_mode='BOTH', bevel_depth=.05, extrude=.1)
for c in (0,1):
    for v in (.1,.26,1,3): case(f'twist smooth poly {c} {v}', [('POLY', W, dict(cyclic=bool(c), tilt=[0,.5,1,2,0,-1,.3]))], bevel_depth=.1, bevel_resolution=0, twist_mode='Z_UP', twist_smooth=v)
    case(f'twist smooth bezier {c}', [('BEZIER', W, dict(cyclic=bool(c)))], bevel_depth=.1, bevel_resolution=1, twist_mode='Z_UP', twist_smooth=.7)
    case(f'twist smooth least {c}', [('BEZIER', W, dict(cyclic=bool(c)))], bevel_depth=.1, bevel_resolution=1, twist_smooth=1)
for nm, T in (('line',[(0,1,0),(1,2,0),(2,.5,0)]),('shifted',[(3,1,0),(3.5,2,0),(5,0,0)]),('backwards',[(5,2,0),(3,.5,0)])):
    for m in ('OVERRIDE','MULTIPLY','ADD'):
        for c in (0,1): case(f'taper {nm} {m} {c}', [('BEZIER', W, dict(cyclic=bool(c), radius=[1,2,.5,.3,1,1,1]))], taper=[('POLY', T, {})], bevel_depth=.05, bevel_resolution=1, taper_radius_mode=m)
for c in (0,1):
    for u in (True, False): case(f'taper part {u} {c}', [('POLY', W, dict(cyclic=bool(c)))], taper=[('BEZIER', [(0,1,0),(1,2,0),(2,.5,0)], {})], bevel_depth=.05, bevel_factor_start=.21, bevel_factor_end=.77, use_map_taper=u, use_fill_caps=True)
for k in ('POLY', 'BEZIER'): case(f'factor closed {k}', [(k, W, cy)], bevel_depth=.05, bevel_factor_start=.21, bevel_factor_end=.77, use_fill_caps=True)
case('taper 2d', S[:1], taper=[('POLY', [(0,1,0),(1,2,0),(2,.5,0)], {})], dimensions='2D', fill_mode='BOTH', bevel_depth=.05, extrude=.1)
prims = []
def prim(name, **k):
    getattr(bpy.ops.mesh, 'primitive_' + name + '_add')(**k); m = bpy.context.object.data; uv = m.uv_layers.active
    prims.append(dict(name=name, args=k, v=[R(v.co) for v in m.vertices], f=[list(p.vertices) for p in m.polygons], uv=[R(u.uv) for u in uv.data] if uv else [], e=len(m.edges)))
prim('cube', size=1.5); prim('plane', size=3); prim('grid', x_subdivisions=4, y_subdivisions=3, size=2); prim('uv_sphere', segments=12, ring_count=7, radius=.5)
for i in (1,2,3): prim('ico_sphere', subdivisions=i, radius=.7)
for t in ('NOTHING','NGON','TRIFAN'): prim('cylinder', vertices=9, radius=.3, depth=2, end_fill_type=t); prim('cone', vertices=9, radius1=.5, radius2=.2, depth=1, end_fill_type=t); prim('cone', vertices=8, radius1=.5, radius2=0, depth=1, end_fill_type=t); prim('circle', vertices=9, radius=.5, fill_type=t)
prim('torus', major_segments=12, minor_segments=5, major_radius=1, minor_radius=.25)
json.dump(dict(curves=out, prims=prims), open(sys.argv[sys.argv.index('--') + 1], 'w'), separators=(',', ':')); print('cases', len(out), len(prims))
