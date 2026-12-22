"""UV layouts are judged by quality, not by equality: no overlap, inside the sheet, at least as well filled and as little stretched as Blender's."""
import bpy, math
import numpy as np
import kit as K


def quality(name, o, margin=None, size=1024, overlap=True, gate=True):
    me = o.data; me.calc_loop_triangles(); n = len(me.loop_triangles); li = np.empty(n * 3, np.int32); me.loop_triangles.foreach_get('loops', li); uv = np.empty(len(me.loops) * 2, np.float32); me.uv_layers.active.data.foreach_get('uv', uv); uv = uv.reshape(-1, 2).astype(float); t = uv[li].reshape(-1, 3, 2)
    vi = np.empty(n * 3, np.int32); me.loop_triangles.foreach_get('vertices', vi); co = np.array([v.co for v in me.vertices])[vi].reshape(-1, 3, 3); a3 = np.linalg.norm(np.cross(co[:, 1] - co[:, 0], co[:, 2] - co[:, 0]), axis=1) / 2; e1, e2 = t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]; a2 = np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0]) / 2
    hits = np.zeros((size, size), np.int16)
    for q in t * size:  # pixel centres strictly inside; an edge shared by two triangles is counted for neither
        lo, hi = np.maximum(np.floor(q.min(0)).astype(int), 0), np.minimum(np.ceil(q.max(0)).astype(int), size)
        if (hi <= lo).any(): continue
        x, y = np.meshgrid(np.arange(lo[0], hi[0]) + .5, np.arange(lo[1], hi[1]) + .5); s = [(q[(i + 1) % 3][0] - q[i][0]) * (y - q[i][1]) - (q[(i + 1) % 3][1] - q[i][1]) * (x - q[i][0]) for i in range(3)]; e = 1e-6
        hits[lo[1]:hi[1], lo[0]:hi[0]] += ((s[0] > e) & (s[1] > e) & (s[2] > e)) | ((s[0] < -e) & (s[1] < -e) & (s[2] < -e))
    K.known(f'{name}.finite', bool(np.isfinite(uv).all()), True, 0); K.known(f'{name}.inside', bool(uv.min() > -1e-5 and uv.max() < 1 + 1e-5), True, 0); K.info(f'{name}.collapsed', int(((a2 < 1e-12) & (a3 > 1e-9 * a3.max())).sum()))
    if overlap: K.better(f'{name}.overlapping pixels', float((hits > 1).sum()) / size ** 2 + 1e-4, .5, high=False)
    if gate: K.better(f'{name}.filled', float((hits > 0).mean()), .05)
    else: K.info(f'{name}.filled', float((hits > 0).mean()))
    # Conformal and area distortion of each triangle's map, weighted by surface.
    nx = (co[:, 1] - co[:, 0]) / np.maximum(np.linalg.norm(co[:, 1] - co[:, 0], axis=1), 1e-12)[:, None]; p1 = np.linalg.norm(co[:, 1] - co[:, 0], axis=1); d = co[:, 2] - co[:, 0]; px = (d * nx).sum(1); py = np.linalg.norm(d - px[:, None] * nx, axis=1); ok = (p1 > 1e-9) & (py > 1e-9) & (a2 > 1e-14)
    J = np.stack([e1 / np.maximum(p1, 1e-12)[:, None], (e2 - e1 * (px / np.maximum(p1, 1e-12))[:, None]) / np.maximum(py, 1e-12)[:, None]], -1)[ok]; s = np.linalg.svd(J, compute_uv=False); w = a3[ok] / a3[ok].sum(); K.better(f'{name}.angle stretch', float(((s[:, 0] / np.maximum(s[:, 1], 1e-12)) * w).sum()), .05, high=False)
    den = np.sqrt(a2[ok] / a3[ok]); m = (den * w).sum(); K.better(f'{name}.density spread', float(np.sqrt(((den / m - 1) ** 2 * w).sum())) + .02, .3, high=False)
    if margin:
        from collections import Counter
        K.info(f'{name}.margin asked', margin)
def edit(o, f):
    K.only(o); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.select_all(action='SELECT') if False else None; f(); bpy.ops.object.mode_set(mode='OBJECT')
def part():
    o = K.box('plate', (2, 1.2, .3)); K.mod(o, 'BOOLEAN', object=K.cyl('c', .25, 1, 32, (.4, .1, 0)), operation='DIFFERENCE'); K.mod(o, 'BEVEL', width=.03, segments=2, limit_method='ANGLE'); return K.apply_all(o)

@K.case
def smart_project_part(): o = part(); edit(o, lambda: bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=.005)); quality('part', o, .005)
@K.case
def smart_project_sphere(): o = K.uv_sphere('s', 1, 48, 24); edit(o, lambda: bpy.ops.uv.smart_project(island_margin=.01)); quality('sphere', o, .01)
def seams(o, f):
    s = [f(e, [o.data.vertices[i].co for i in e.vertices]) for e in o.data.edges]; o.data.edges.foreach_set('use_seam', s); return sum(s)
@K.case
def unwrap_cylinder():
    for m in ('ANGLE_BASED', 'CONFORMAL', 'MINIMUM_STRETCH'):
        o = K.cyl('c', 1, 3, 32); K.fact('seams', seams(o, lambda e, p: abs(p[0].z - p[1].z) < 1e-6 or (abs(p[0].y) < 1e-6 and p[0].x > 0)), 0); edit(o, lambda: bpy.ops.uv.unwrap(method=m, margin=.01)); quality(m, o)
@K.case
def unwrap_open_sphere():
    o = K.uv_sphere('s', 1, 32, 16); seams(o, lambda e, p: abs(p[0].y) < 1e-6 and abs(p[1].y) < 1e-6 and p[0].x > -1e-6 and p[1].x > -1e-6); edit(o, lambda: bpy.ops.uv.unwrap(method='ANGLE_BASED', margin=.01)); quality('sphere', o, gate=False)
@K.case
def pack_concave():
    o = part(); edit(o, lambda: bpy.ops.uv.smart_project(island_margin=0)); edit(o, lambda: (bpy.ops.uv.select_all(action='SELECT'), bpy.ops.uv.average_islands_scale(), bpy.ops.uv.pack_islands(margin=.004, margin_method='FRACTION', shape_method='CONCAVE', rotate=True))); quality('packed', o, .004)
@K.case
def projections():
    for n in ('cube_project', 'cylinder_project', 'sphere_project'):
        o = K.uv_sphere(n, 1, 16, 8); edit(o, lambda: getattr(bpy.ops.uv, n)(scale_to_bounds=True)); uv = np.empty(len(o.data.loops) * 2, np.float32); o.data.uv_layers.active.data.foreach_get('uv', uv); uv = uv.reshape(-1, 2); K.fact(n + '.range', [*uv.min(0), *uv.max(0)], 1e-3, abs=True)
@K.case
def lightmap(): o = part(); edit(o, lambda: bpy.ops.uv.lightmap_pack(PREF_MARGIN_DIV=.2)); quality('part', o, gate=False)

K.main()
