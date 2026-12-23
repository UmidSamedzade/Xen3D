# Xen3D Lite: instructions for agents

You are an AI agent with this folder. It is a complete headless 3D modeller: polygon modelling, materials, textures, UVs, baking, rigging, animation, pictures.
It has a Python API of its own (`import xen3d`), made for agents, and runs scripts written for Blender 5.2 (`import bpy`). Nothing needs installing: Python 3 with
numpy is in `runtime/`. No Blender, no window, no network. `XEN` below stands for the full path of `xen.exe` in this folder.

This page is all you need to model. Read further only when the task calls for it: `guide/BPY.md` (Blender scripts, limits, differences), `guide/RIGGING.md`
(skeletons, animation), `guide/TEXTURES.md` (UVs, materials, baking), `guide/MCP.md` (server).

## The loop
```
XEN run make.py                                                   one script that builds everything, prints s.report() and saves
XEN review part.glb --ref photo.jpg --max-tris 20000              one picture and one text with all there is to judge; look at review.png
```
Change the script, run both again. Usually two or three rounds are enough. Units are metres, Z is up, `-Y` is the front, angles are degrees.
Name the parts, print the report, and trust it: it lists sizes, triangles, open meshes, which parts touch and how deep, which come out again on the other side, and which float free.

## Two whole examples
```python
import numpy as np, xen3d as x                                     # a mug
from xen3d import mesh as m
wall = m.revolve([(0, .004), (.034, .004), (.037, .008), (.037, .094), (.0385, .096), (.040, .094), (.040, .003), (.037, 0), (0, 0)], segments=64)
a = np.radians(np.linspace(90, -90, 25))
ear = m.sweep(m.rounded_rect(.012, .007, .003), np.c_[.0385 + .026 * np.cos(a), 0 * a, .050 + .030 * np.sin(a)], up=(0, 1, 0))
s = x.Scene()
s.add("Mug", m.smooth(m.outward(wall)), materials=[x.Material("Glaze", "#e8e2d4", roughness=.25)])
s.add("Handle", m.smooth(ear), materials=[x.Material("Glaze", "#e8e2d4", roughness=.25)])
print(s.report()); s.save("mug.xen"); x.export(s, "mug.glb")
```
```python
import xen3d as x                                                  # a board with three pegs and two screw holes
from xen3d import mesh as m
board = m.plate(m.outline([(-.30, 0, .02), (.30, 0, .02), (.30, .09, .02), (0, .11, "~"), (-.30, .09, .02)]), .018, .004)
for side in (-1, 1): board = m.cut(board, m.transform(m.cylinder(.0025, .1, 32), move=(side * .26, .045, 0)))
board = m.smooth(m.stand(board))                                   # upright, its face to the front
s = x.Scene(); s.add("Board", board)
for i in range(3):
    px = (i - 1) * .17
    s.add(f"Peg {i + 1}", m.bar((px, -.08, .075), (px, .02, .045), (.0085, .0065, .0075), rounding=.002, end_in=board))
print(s.report(20000)); s.save("pegs.xen")
```

## The functions you will use most
Functions take meshes and return new ones; there is no selection, mode or active object. `help(m.plate)` in `XEN run --expr` explains the rest.
```
m.outline([(x, y), (x, y, radius), (x, y, "~")], size=(w, d), segments=8, step=None)      closed 2D line: sharp, rounded and smoothly passed points; exact size
m.plate(outline, thickness, top_radius=0, bottom_radius=None, segments=4, grid=12)        plate with round edges on z = 0, even faces that bend well
m.stand(plate, bend=None, lean=0)                                                         puts a plate upright (y becomes height), curved in plan, leaning back
m.stand([(x, height), ...], bend=, lean=)                                                 the same for points: where to aim a bar
m.bar(start, end, radius, segments=24, rounding=0, start_plane=None, start_in=None, end_in=None, depth=None)
                                                                                          round bar; radius a number, a list along it, or f(0..1); start_in/end_in: the
                                                                                          mesh an end stops inside, so aim roughly and let it find the surface
m.along(a, b, t=) or (a, b, z=)                                                           a point on a line, by fraction or by its x, y or z
m.box(size, center=) m.cylinder(radius, height, segments) m.sphere(radius) m.torus(major, minor)      centred on the origin
m.revolve([(radius, height), ...], segments=64) m.sweep(profile, path, scale=, twist=, up=) m.loft(rings) m.extrude(outline, height, holes)
m.cut(body, *tools) m.union(a, *more) m.intersect(a, b)                                   solids; bevel the seam with m.bevel(part, "xen_cut_edge", width)
m.bevel(mesh, m.edges_where(mesh, angle=30), width, segments)                             rounds edges; edges_where also takes concave=, inside=(lo, hi), direction=
m.transform(mesh, move=, rotate=, scale=) m.deform(mesh, f) m.mirror m.array m.radial m.join
m.smooth(mesh, angle=35)                                                                  shading, last of all; plate and bar come shaded already
s = x.Scene(); s.add(name, mesh, materials=[x.Material(name, "#rrggbb", roughness=, metallic=)]); s.mesh(name); s.bounds()
s.report(max_tris=None, closed=True); s.save("a.xen"); x.export(s, "a.glb"); x.Scene.open("any.glb"); x.check(mesh, closed=True)
```
Also in `xen3d`: `sdf` (organic solids that melt together: `sdf.union(a, b, smooth=.02).mesh(.004)`), `uv`, `bake`, `rig`, `render`, `io`.
Triangles: a `bar` has about `2 * segments * rings` (24 segments, a smooth radius: 400), a `plate` about `4 * grid * grid` plus its edge; `grid=6` is enough for a flat one.

## Commands
| Goal | Command |
|---|---|
| Run a script | `XEN run make.py -- args` (`sys.argv` is as in Blender: take what follows `--`); `XEN run part.xen edit.py`; `XEN run --expr "print(1)"` |
| Everything about a model | `XEN review part.glb --ref photo.png --angle 25:10 --max-tris N --out review.png` (finds the angle by itself on a plain backdrop) |
| Defects only | `XEN check part.xen --json` (exit 1: problems; `--allow-open` for open surfaces, `--no-uv` before unwrapping) |
| Chosen views | `XEN sheet part.xen --views front,left34,orbit:30:15 --style clay --size 700x560 --out sheet.png`; a close-up: `--look "EYE TARGET DEGREES"`, points as `x,y,z` |
| Before and after, measures | `XEN sheet old.xen new.xen --out diff.png`; `XEN sheet part.xen --views front,right --ruler --dimensions` |
| Final picture | `XEN render part.xen --view left34 --size 1200x900 --spp 128 --out part.png` (`--lens 70`, `--backdrop light`, `grey`, `dark` or 0..1) |
| Change format | `XEN convert in.fbx out.glb` (reads and writes .xen .fbx .glb .obj .ply .stl; reads .blend) |
| Facts, install | `XEN info part.xen --json`; `XEN doctor` |

`XEN <command> --help` lists every option. Exit codes: 0 done, 1 problems found or the script failed, 2 wrong usage, 3 the job failed.
Views: front back left right top bottom left34 right34 rear34 hero hero2 low iso camera orbit:AZIMUTH:ELEVATION (0:0 is the front, positive goes to the right and up);
in Python also `(azimuth, elevation)` and `{"eye": p, "target": p, "fov": degrees}`. Sheet styles: solid clay metal zebra wire material normals faces uv id matid depth.

## Good to know
- Work in `.xen` files. A `.blend` can be read but is never written: saving `x.blend` writes `x.xen` beside it.
- Read warnings. A clamped bevel, an uncertain boolean or a property without effect is reported, never hidden. Slivers (needle triangles in flat faces) are a warning,
  not a problem: they shade and bend badly. Cure: `m.plate` instead of an n-gon with many points. Round holes cut into a flat face make some; that is fine if it stays flat.
- `.glb` and other game formats double the vertices at hard edges; `check` and `review` know that and say how many.
- Lite has no physics (rigid bodies, cloth, fluids, particles); a call to it raises an error that says so.

## When something fails
| You see | Do |
|---|---|
| exit 1 and a Python traceback | fix the script; line numbers are yours |
| `... is damaged: vertex N is not finite; nothing was written` | saving and exporting refuse a mesh with NaN or infinite numbers or bad indices, and leave the old file as it was. Look for a division by zero or a root of a negative number where that object is made |
| `check`: open edges | a face is missing or not welded: `m.weld(part, 1e-5)`, `m.fill_holes(part)`; or pass `--allow-open` if it is meant to be open |
| `check`: inverted | `m.outward(part)` |
| `check`: crossing faces | unite the parts with `m.union`, or keep them as separate objects |
| boolean gives nothing | the solids do not overlap or one is open: check both inputs first |
| dark triangles in the picture | shading, not shape: `m.smooth(part)` after the last change |
| first GPU picture is slow | the graphics driver compiles once; `XEN gpu-prepare` does it ahead, `--engine cpu` avoids it |
| your own Python packages are missing | `runtime/` has only numpy; set `XEN_PYTHON` to a Python 3.11+ with numpy, or `PYTHONPATH` to a folder of pure Python modules |
