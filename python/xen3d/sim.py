"""Physics without keyframes or modes: drop things and see where they come to rest."""
from __future__ import annotations
from typing import Any, Iterable
import numpy as np
import _xen3d as X
from .scene import Scene


def settle(scene: Scene | None = None, objects: Iterable[Any] | None = None, frames: int = 250, *, on: Iterable[Any] | None = None, shape: str = 'CONVEX_HULL', mass: float = 1.0, friction: float = 0.5, bounce: float = 0.0, margin: float = 0.001, floor: float | None = None, apply: bool = False) -> dict[str, np.ndarray]:
    """Lets objects fall and gives the 4x4 world matrices they come to rest at, by name.

    `objects` (default: all meshes that are not in `on`) fall as rigid bodies; `on` stay where they are and hold them up, with their
    exact surfaces. `floor` adds a level ground at that height. `shape` is the kind of body: CONVEX_HULL, BOX, SPHERE, CYLINDER,
    CONE, CAPSULE or MESH. Bodies keep `margin` metres apart. The scene stays as it is unless `apply` is true; then the objects are moved.

        rest = sim.settle(scene, ['Bolt', 'Nut'], on=['Tray'], apply=True)"""
    s = scene or Scene.current(); live = s.copy(); X.sim_apart(live.doc); all = live.objects; name = lambda o: o if isinstance(o, str) else o.name; held = [name(o) for o in on or ()]
    parts = [name(o) for o in objects] if objects is not None else [n for n, o in all.items() if o.type == 'MESH' and n not in held]
    for n in (*parts, *held):
        if n not in all: raise X.Error(f"no object '{n}' in the scene; it has: {', '.join(all)}")
        if all[n].type != 'MESH': raise X.Error(f"'{n}' is no mesh, so it cannot fall or be fallen on")
    if not parts: raise X.Error('settle: no objects to drop')
    if frames < 1: raise X.Error('settle: frames must be at least 1')
    world = live.settings
    for o in all.values():
        if X.settings_has(o, 'rigid_body'): X.settings_remove(o, 'rigid_body')
    if X.settings_has(world, 'rigidbody_world'): X.settings_remove(world, 'rigidbody_world')
    X.settings_new(world, 'rigidbody_world'); w = world.rigidbody_world; w.point_cache.frame_start = 1; w.point_cache.frame_end = frames + 1; w.substeps_per_frame = 10; w.solver_iterations = 20
    if floor is not None:
        from . import mesh
        lo, hi = live.bounds([all[n] for n in parts]); r = float(max(hi - lo)) * 4 + 10; c = (lo + hi) / 2; g = mesh.box((r, r, 1.0)); n = '.settle floor'; m = np.eye(4); m[:3, 3] = (c[0], c[1], floor - .5); live.add(n, g, matrix=m); held.append(n); all = live.objects
    for n in (*parts, *held):
        o = all[n]; X.settings_new(o, 'rigid_body'); b = o.rigid_body; falls = n in parts; b.type = 'ACTIVE' if falls else 'PASSIVE'; b.collision_shape = shape if falls else 'BOX' if n == '.settle floor' else 'MESH'; b.mass = mass; b.friction = friction; b.restitution = bounce; b.use_margin = True; b.collision_margin = margin
    said = X.sim_run(live.doc, bodies=True, to=frames + 1)
    if said: raise X.Error('settle: ' + '; '.join(said))
    places = X.sim_places(live.doc, [all[n]._h for n in parts], float(frames + 1)); out = {n: np.array(p, np.float64).reshape(4, 4).T for n, p in zip(parts, places) if p is not None}
    if apply:
        from mathutils import Matrix
        for n, m in out.items(): s[n].matrix_world = Matrix(m.tolist())
        s.doc.update()
    return out
