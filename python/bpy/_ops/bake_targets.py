"""What object.bake writes to besides the active image: several images, or the object's vertex colours."""
from .base import *


def _clone(o):
    """A copy of the document in which `o` has a mesh of its own, so that its UVs can be changed."""
    doc = S.doc.snapshot(); return doc, wrap(doc, o._h)


def _uv_array(layer, n):
    v = np.empty(2 * n, 'f4'); layer.data.foreach_get('uv', v); return v.reshape(n, 2)


def only_faces(o, keep, uv_layer):
    """A document in which just the faces in `keep` cover any texel of `o`."""
    doc, x = _clone(o); d = x.data; layer = d.uv_layers.get(uv_layer) if uv_layer else d.uv_layers.active
    if layer is None: raise RuntimeError(f"Error: No UV layer in object '{o.name}'")
    n = len(d.loops); v = _uv_array(layer, n); v[~np.repeat(keep, X.mesh_array(d, 'p.loop_total'))] = -10.0; layer.data.foreach_set('uv', v.ravel())
    return doc


def vertex_colors(o, kind, sources, settings):
    """Bakes at the corners: a copy of the mesh is laid out with a few texels of its own for each face, a corner on each."""
    d = o.data; a = d.color_attributes.active_color
    if a is None: raise RuntimeError(f'Error: No active color attribute to bake to in object "{o.name}"')
    if o.modifiers and any(m.show_render and m.type not in ('ARMATURE',) for m in o.modifiers): raise RuntimeError('not supported by Xen3D: baking vertex colours on an object with modifiers; apply them first')
    total = X.mesh_array(d, 'p.loop_total').astype('i8'); start = X.mesh_array(d, 'p.loop_start').astype('i8'); loops = len(d.loops)
    if len(total) and total.max() > 4: raise RuntimeError('not supported by Xen3D: baking vertex colours on faces with more than four corners; triangulate them first')
    faces = len(total); side = max(int(np.ceil(np.sqrt(max(faces, 1)))), 1); cell = 4; size = side * cell
    if size > 8192: raise RuntimeError('not supported by Xen3D: baking vertex colours on more than 4 million faces')
    # Corners lie on texel centres, pushed out by a hair so that the centre is inside the face.
    at = np.array([[1, 1], [2, 1], [2, 2], [1, 2]], 'f8'); eps = 2e-3; push = np.array([[-1, -1], [1, -1], [1, 1], [-1, 1]], 'f8') * eps
    tri = np.array([[1, 1], [2, 1], [1, 2]], 'f8'); tri_push = np.array([[-1, -1], [2, -1], [-1, 2]], 'f8') * eps
    uv = np.zeros((loops, 2), 'f8'); texel = np.zeros((loops, 2), 'i8'); origin = np.stack([np.arange(faces) % side, np.arange(faces) // side], 1) * cell
    for n, pts, out in ((4, at, push), (3, tri, tri_push)):
        f = np.flatnonzero(total == n)
        if not len(f): continue
        l = (start[f][:, None] + np.arange(n)).ravel(); base = np.repeat(origin[f], n, axis=0); p = np.tile(pts, (len(f), 1))
        uv[l] = (base + p + 0.5 + np.tile(out, (len(f), 1))) / size; texel[l] = base + p
    doc, x = _clone(o); md = x.data; layer = md.uv_layers.new(name='_bake'); layer.data.foreach_set('uv', uv.astype('f4').ravel())
    margin = settings._get('margin'); settings.margin = 0
    try: px = X.bake(doc, kind, o._h, sources, size, size, None, '_bake')[0]
    finally: settings._set('margin', margin)
    px = np.asarray(px).reshape(size, size, -1); corner = px[texel[:, 1], texel[:, 0]].astype('f4')
    if corner.shape[1] == 3: corner = np.concatenate([corner, np.ones((loops, 1), 'f4')], 1)
    if a.domain == 'CORNER': value = corner
    else:
        cv = X.mesh_array(d, 'l.vertex_index').astype('i8'); nv = len(d.vertices); value = np.zeros((nv, 4)); np.add.at(value, cv, corner); value /= np.maximum(np.bincount(cv, minlength=nv), 1)[:, None]; value = value.astype('f4')
    a.data.foreach_set('color', value.ravel())
