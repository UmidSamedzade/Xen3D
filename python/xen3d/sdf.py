"""Solids as distance fields: exact shapes, smooth blends, walls, twists, then `mesh()`.

    from xen3d import sdf
    body = sdf.box((1, .6, .3), round=.05) | sdf.sphere(.25).move((0, 0, .2))
    m = (body.blend(sdf.capsule((0, 0, 0), (1, 0, 0), .1), .04) - sdf.cylinder(.1, 1)).mesh(voxel=.01)"""
from __future__ import annotations
from typing import Sequence
from _xen3d_lazy import np
import _xen3d as X
from . import mesh as _m

V = Sequence[float]


class Solid:
    """A distance field. `|` unites, `-` cuts away, `&` intersects. Values are immutable."""
    def __init__(self, kind: str, **k): self._n = X.SdfNode(kind, {a: ([c._n for c in b] if isinstance(b, (list, tuple)) and b and isinstance(b[0], Solid) else b._n if isinstance(b, Solid) else b) for a, b in k.items()})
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
    def mesh(self, voxel: float, sharp: bool = True) -> _m.Mesh: "Closed mesh with cells of size `voxel`; with `sharp` creases and corners stay crisp."; return self._n.mesh(voxel, sharp)
    def distance(self, points) -> np.ndarray: "Signed distance at points, negative inside."; return np.array(self._n.distance(points))
    @property
    def bounds(self): "(min, max), or None if unbounded."; return self._n.bounds()


def sphere(radius: float) -> Solid: return Solid('sphere', radius=radius)
def box(size: V, round: float = 0.0) -> Solid: "Full size, corners rounded by `round` within it."; return Solid('box', half=[s / 2 for s in size], round=round)
def capsule(a: V, b: V, radius: float) -> Solid: return Solid('capsule', a=a, b=b, radius=radius)
def cylinder(radius: float, height: float, round: float = 0.0) -> Solid: "About Z, centred."; return Solid('cylinder', radius=radius, half_height=height / 2, round=round)
def cone(bottom: float, top: float, height: float) -> Solid: return Solid('cone', r1=bottom, r2=top, half_height=height / 2)
def torus(major: float, minor: float) -> Solid: return Solid('torus', major=major, minor=minor)
def ellipsoid(radii: V) -> Solid: return Solid('ellipsoid', radii=radii)
def half_space(normal: V, offset: float) -> Solid: "Everything on the back of a plane; intersect it with something bounded."; return Solid('half_space', normal=normal, offset=offset)
def extruded(outlines, height: float, round: float = 0.0) -> Solid: "Closed 2D outlines (inner ones are holes) made `height` thick, centred on z 0."; return Solid('extruded', outlines=[np.asarray(o).tolist() for o in outlines], half_height=height / 2, round=round)
def revolved(profile) -> Solid: "Closed (radius, height) outline turned about Z."; return Solid('revolved', profile=profile)
def from_mesh(mesh: _m.Mesh) -> Solid: "The inside of a mesh; small holes are tolerated."; return Solid('mesh', mesh=mesh)
def union(*solids: Solid, smooth: float = 0.0) -> Solid: return Solid('union', children=list(solids), smooth=smooth)
