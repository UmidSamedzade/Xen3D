"""`bmesh.utils`."""
import _xen3d as X
from .types import BMVert


def edge_split(edge, vert, fac):
    """Adds a vertex on the edge, `fac` of the way from `vert`; returns (new edge, new vertex)."""
    b = edge._b; o = edge.other_vert(vert); co = vert.co.lerp(o.co, fac); faces = [(list(f.verts), f) for f in edge.link_faces]; n = b.verts.new(co, vert); e = b.edges.new((vert, n)); e2 = b.edges.new((n, o)); [x.copy_from(edge) for x in (e, e2)]
    for vs, f in faces:
        i = vs.index(vert); j = vs.index(o); at = max(i, j) if abs(i - j) == 1 else len(vs); new = vs[:at] + [n] + vs[at:]; old = {l.vert: l for l in f.loops}; g = b.faces.new(new, f)
        for l in g.loops: l.copy_from(old.get(l.vert, old[vert]))
        b.faces.remove(f)
    b.edges.remove(edge); return e, n
def face_split(face, vert_a, vert_b, coords=(), use_exist=True, example=None):
    """Cuts a face between two of its vertices; returns (new face, loop)."""
    b = face._b; vs = list(face.verts); i, j = sorted((vs.index(vert_a), vs.index(vert_b)))
    if j - i < 2 or (i == 0 and j == len(vs) - 1) and not coords: raise ValueError('face_split(...): verts are adjacent in the face')
    mid = [b.verts.new(c) for c in coords]; mid = mid if vs[i] == vert_a else mid[::-1]; old = {l.vert: l for l in face.loops}; out = []
    for v in (vs[i:j + 1] + mid[::-1], vs[j:] + vs[:i + 1] + mid):
        f = b.faces.new(v, face); out.append(f); [l.copy_from(old[l.vert]) for l in f.loops if l.vert in old]
    b.faces.remove(face); return out[1], out[1].loops[0]
def face_join(faces, use_remove=True): from . import ops; f = list(faces); ops.dissolve_faces(f[0]._b, faces=f); return next((x for x in f if x.is_valid), None)
def face_flip(face): face.normal_flip()
def vert_dissolve(vert): from . import ops; ops.dissolve_verts(vert._b, verts=[vert]); return not vert.is_valid
def edge_rotate(edge, ccw=False): raise X.Error('not supported by Xen3D: bmesh.utils.edge_rotate()')
def _no(n):
    def f(*a, **k): raise X.Error(f'not supported by Xen3D: bmesh.utils.{n}()')
    return f
face_split_edgenet = _no('face_split_edgenet'); face_vert_separate = _no('face_vert_separate'); loop_separate = _no('loop_separate'); vert_collapse_edge = _no('vert_collapse_edge'); vert_collapse_faces = _no('vert_collapse_faces'); vert_separate = _no('vert_separate'); vert_splice = _no('vert_splice'); uv_select_check = _no('uv_select_check')
