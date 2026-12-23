"""Solids as distance fields: exact shapes, smooth blends, walls, twists, then `mesh()`.

    from xen3d import sdf
    body = sdf.box((1, .6, .3), round=.05) | sdf.sphere(.25).move((0, 0, .2))
    m = (body.blend(sdf.capsule((0, 0, 0), (1, 0, 0), .1), .04) - sdf.cylinder(.1, 1)).mesh()"""
from __future__ import annotations
import json, math, warnings
from typing import Sequence
from _xen3d_lazy import np
import _xen3d as X
from . import mesh as _m

V = Sequence[float]


class Solid:
    """A distance field. `|` unites, `-` cuts away, `&` intersects. Values are immutable."""
    def __init__(self, kind: str, **k): self._kind, self._k = kind, k; self._kids = [s for v in k.values() for s in (v if isinstance(v, (list, tuple)) else [v]) if isinstance(s, Solid)]; self._n = X.SdfNode(kind, {a: ([c._n for c in b] if isinstance(b, (list, tuple)) and b and isinstance(b[0], Solid) else b._n if isinstance(b, Solid) else b) for a, b in k.items()})
    def __or__(self, o: 'Solid') -> 'Solid': return Solid('union', children=[self, o], smooth=0.0)
    def __and__(self, o: 'Solid') -> 'Solid': return Solid('intersect', children=[self, o], smooth=0.0)
    def __sub__(self, o: 'Solid') -> 'Solid': return Solid('subtract', child=self, cuts=[o], smooth=0.0)
    def blend(self, o: 'Solid', radius: float) -> 'Solid': "United with a fillet of about `radius`."; return Solid('union', children=[self, o], smooth=radius)
    def carve(self, o: 'Solid', radius: float) -> 'Solid': "Cut away with a rounded edge."; return Solid('subtract', child=self, cuts=[o], smooth=radius)
    def transform(self, matrix) -> 'Solid': "By a 4 x 4 matrix."; return Solid('transform', child=self, matrix=np.asarray(matrix, 'f8').tolist())
    def move(self, v: V) -> 'Solid': return self.transform(_m.matrix(move=v))
    def rotate(self, degrees: V) -> 'Solid': "About X, Y, Z in degrees."; return self.transform(_m.matrix(rotate=degrees))
    def scale(self, s: float) -> 'Solid': return self.transform(_m.matrix(scale=s))
    def grow(self, distance: float) -> 'Solid': "Thicker by `distance` all round (negative: thinner)."; return Solid('offset', child=self, distance=distance)
    def shell(self, thickness: float) -> 'Solid': "Only a wall centred on the surface."; return Solid('shell', child=self, thickness=thickness)
    def mirror(self, axis: str = 'X') -> 'Solid': "The positive side and its mirror image."; return Solid('mirror', child=self, axis=axis)
    def repeat(self, period: V, count: Sequence[int]) -> 'Solid': return Solid('repeat', child=self, period=period, count=list(count))
    def twist(self, radians_per_metre: float) -> 'Solid': return Solid('twist', child=self, rate=radians_per_metre)
    def bend(self, curvature: float) -> 'Solid': return Solid('bend', child=self, curvature=curvature)
    def rough(self, amplitude: float, scale: float, seed: int = 0, octaves: int = 4) -> 'Solid': "Noise on the surface."; return Solid('displace', child=self, amplitude=amplitude, scale=scale, seed=seed, octaves=octaves)
    def mesh(self, voxel: float | None = None, sharp: bool | None = None) -> _m.Mesh:
        """Closed mesh. Left out, `voxel`, the size of its cells, follows the size of the solid, its thinnest part and `mesh.detail`, and the triangle limit of
        `xen build`; one that you give stays as it is, with a warning where a part or hole is too thin for it. `sharp` keeps creases and corners crisp; left out,
        it is on for solids that have any, and off for wholly smooth ones (balls, blends), whose surface it would only roughen."""
        crisp = self._crisp() if sharp is None else bool(sharp); b = self.bounds
        if b is None or not (np.asarray(b[1]) > np.asarray(b[0])).all(): return self._n.mesh(1.0 if voxel is None else voxel, crisp)
        size = float(np.linalg.norm(np.subtract(b[1], b[0]))); t, k = _m._DETAIL; least = size / 400; far = k * max(t / size / 2e-4, 1) if k > 1 else 1  # how much coarser the build asks for; a skin follows by less, for it loses its shape sooner than small rounds do
        t = t * far ** -.45 if far > 1 else t; v = float(voxel) if voxel is not None else max(min(math.sqrt(2 * size * t * k), size / 60 * math.sqrt(far ** .55 if far > 1 else k), self._thin() / (2.5 if k == 1 else 2)), least)
        for i in range(3):
            try: m = self._n.mesh(v, crisp)
            except _m.Error:
                if voxel is not None or v <= least: raise
                v = max(v / 3, least); continue
            lost = self._lost(m, v, crisp)
            if not lost or voxel is not None or v <= least or i == 2: break
            v = max(min(lost[1] / 2.5, v * .7), least)
        if lost: p, w = lost; warnings.warn(f"sdf.mesh: cells of {v:.3g} are too coarse for the part or hole {w:.2g} wide near ({p[0]:.4g}, {p[1]:.4g}, {p[2]:.4g}): it is missing or broken in the mesh; take voxel={w / 2.5:.2g} or less" + (', or leave voxel out' if voxel is not None else ', or make it thicker'), stacklevel=2)
        return self._settled(m, v, crisp)
    def _settled(self, m, v, crisp):
        "The mesh with its points moved onto the true surface, from which cells leave them off by some hundredths of their size: that shows as dents. Points at creases stay."
        p = _m.verts(m).astype('f8'); n = len(p)
        if not n: return m
        i, f = np.asarray(X.mesh_array(m, 'l.vertex_index')).astype(int), np.repeat(np.arange(X.mesh_counts(m)[2]), np.diff(_m._off(m))); F = _m.normals(m).astype('f8')[f]; A = np.stack([np.bincount(i, F[:, k], n) for k in range(3)], 1); A /= np.maximum(np.linalg.norm(A, axis=1), 1e-30)[:, None]
        least = np.ones(n); np.minimum.at(least, i, (F * A[i]).sum(1)); at = np.flatnonzero(least > .9); q = p[at]; h = v * .01; d = self.distance(q)  # faces within 25 degrees
        for _ in range(2):
            k = np.flatnonzero(np.abs(d) > v * 1e-3)
            if not len(k): break
            a, b = q[k], d[k]; g = np.stack([self.distance(a + e) - b for e in np.eye(3) * h], 1) / h; l = (g * g).sum(1); s = g * (b / np.maximum(l, 1e-30))[:, None]; e = self.distance(a - s)
            ok = (l > .25) & (np.linalg.norm(s, axis=1) < v * .25) & (np.abs(e) < np.abs(b)) & ((g * A[at[k]]).sum(1) > .9 * np.sqrt(l)); q[k[ok]] = (a - s)[ok]; d[k[ok]] = e[ok]
        p[at] = q; o = _m.move_verts(m, p)
        if crisp:  # beside a crease a moved point can cross another face: then the cells' own points are better
            a, b = (json.loads(X.lint(x)) for x in (m, o))
            if len(b['problems']) > len(a['problems']) or b['folded_faces'] > a['folded_faces']: return m
        return o
    def _crisp(self):
        "Whether the surface has creases."
        k = self._k; kind = self._kind
        if kind in ('box', 'cylinder', 'extruded'): return not k['round'] > 0
        return kind in ('cone', 'half_space', 'revolved', 'mesh', 'repeat', 'mirror') or kind in ('union', 'intersect', 'subtract') and not k['smooth'] > 0 and len(self._kids) > 1 or any(c._crisp() for c in self._kids)
    def _thin(self):
        "About how thin its thinnest part is, holes included, as far as the shapes that it is made of tell."
        k = self._k; kind = self._kind; strip = lambda ls: 2 * abs(sum(((q := np.asarray(l, 'f8'))[:, 0] * np.roll(q[:, 1], -1) - np.roll(q[:, 0], -1) * q[:, 1]).sum() / 2 * (1 if i == 0 else -1) * np.sign((q[:, 0] * np.roll(q[:, 1], -1) - np.roll(q[:, 0], -1) * q[:, 1]).sum()) for i, l in enumerate(ls))) / max(sum(np.linalg.norm(np.roll(l, -1, 0) - np.asarray(l, 'f8'), axis=1).sum() for l in ls), 1e-30)
        own = {'sphere': lambda: 2 * k['radius'], 'capsule': lambda: 2 * k['radius'], 'box': lambda: 2 * min(k['half']), 'cylinder': lambda: 2 * min(k['radius'], k['half_height']), 'cone': lambda: 2 * min(max(k['r1'], k['r2']), k['half_height']), 'torus': lambda: 2 * k['minor'],
               'ellipsoid': lambda: 2 * min(k['radii']), 'extruded': lambda: min(2 * k['half_height'], strip(k['outlines'])), 'revolved': lambda: strip([k['profile']]), 'shell': lambda: k['thickness']}.get(kind)
        if own: return max(float(own()), 1e-9)
        w = min((c._thin() for c in self._kids), default=math.inf)
        if kind == 'transform': w *= float(np.linalg.norm(np.asarray(k['matrix'])[:3, :3], axis=0).min())
        return max(w + 2 * k['distance'], w * .1) if kind == 'offset' else w
    def _noise(self): "How far `rough` moves its surface: finer grain than the cells is lost, and that is no fault."; return (abs(self._k['amplitude']) if self._kind == 'displace' else 0) + max((c._noise() for c in self._kids), default=0)
    def _spots(self, rng):
        "Random places in the box of each shape that it is made of."
        if not self._kids: b = self.bounds; return [rng.uniform(*b, (64, 3))] if b is not None and np.isfinite(b).all() else []
        l = [p for c in self._kids for p in c._spots(rng)]
        if self._kind == 'transform': q = np.asarray(self._k['matrix'], 'f8'); l = [p @ q[:3, :3].T + q[:3, 3] for p in l]
        return l
    def _lost(self, mesh, v, crisp):
        "Where the true surface has no mesh near it: the place that is furthest off and how wide the part or hole is there; None if there is none."
        rng = np.random.default_rng(1); lo, hi = map(np.asarray, self.bounds); p = np.concatenate([rng.uniform(lo, hi, (1500, 3)), *self._spots(rng)[:200]]); f = lambda q: self.distance(q.reshape(-1, 3)).reshape(q.shape[:-1]); h = v * 1e-2; step = np.eye(3) * h
        def slope(p, d): g = (f(p[:, None] + step) - d[:, None]) / h; return g / np.maximum(np.linalg.norm(g, axis=1), 1e-30)[:, None]
        for _ in range(8): d = f(p); p = p - slope(p, d) * d[:, None]  # down to the surface
        d = f(p); p = p[np.abs(d) < v * .02]
        if not len(p): return None
        t = _m.X.BVHTree._of(mesh); off = np.array([t.find_nearest(q)[3] for q in p.tolist()]); i = int(off.argmax())
        if off[i] < v * (.6 if crisp else .9) + 2 * self._noise(): return None
        n = slope(p[i:i + 1], f(p[i:i + 1]))[0]; s = np.arange(1, 81) * v * .05; w = [s[k.argmax()] if (k := f(p[i] + n * s[:, None] * e) * e < 0).any() else math.inf for e in (1, -1)]; return p[i], min(*w, 4 * v)
    def distance(self, points) -> np.ndarray: "Signed distance at points, negative inside."; return np.array(self._n.distance(points))
    @property
    def bounds(self): "(min, max), or None if unbounded."; return self._n.bounds()


C = (0.0, 0.0, 0.0)
def _at(s, c): return s.move(c) if any(c) else s
def sphere(radius: float, center: V = C) -> Solid: return _at(Solid('sphere', radius=radius), center)
def box(size: float | V, round: float = 0.0, center: V = C) -> Solid: "Full size, corners rounded by `round` within it."; return _at(Solid('box', half=[s / 2 for s in (size if hasattr(size, '__iter__') else [size] * 3)], round=round), center)
def capsule(a: V, b: V, radius: float) -> Solid: "A rod with round ends about the line from a to b."; return Solid('capsule', a=a, b=b, radius=radius)
def cylinder(radius: float, height: float, round: float = 0.0, center: V = C) -> Solid: "About Z, `center` in its middle."; return _at(Solid('cylinder', radius=radius, half_height=height / 2, round=round), center)
def cone(bottom: float, top: float, height: float, center: V = C) -> Solid: "Radii at the bottom and at the top, about Z, `center` half-way up."; return _at(Solid('cone', r1=bottom, r2=top, half_height=height / 2), center)
def torus(major: float, minor: float, center: V = C) -> Solid: return _at(Solid('torus', major=major, minor=minor), center)
def ellipsoid(radii: V, center: V = C) -> Solid: return _at(Solid('ellipsoid', radii=radii), center)
def half_space(normal: V, offset: float) -> Solid: "Everything on the back of a plane; intersect it with something bounded."; return Solid('half_space', normal=normal, offset=offset)
def extruded(outlines, height: float, round: float = 0.0) -> Solid:
    "Closed 2D outlines (one, or a list; inner ones are holes) made `height` thick, centred on z 0."
    if len(outlines) and np.ndim(outlines[0]) == 1: outlines = [outlines]
    return Solid('extruded', outlines=[np.asarray(o).tolist() for o in outlines], half_height=height / 2, round=round)
def revolved(profile) -> Solid: "Closed (radius, height) outline turned about Z."; return Solid('revolved', profile=profile)
def from_mesh(mesh: _m.Mesh) -> Solid: "The inside of a mesh; small holes are tolerated."; return Solid('mesh', mesh=mesh)
def union(*solids: Solid, smooth: float = 0.0) -> Solid: return Solid('union', children=list(solids), smooth=smooth)
