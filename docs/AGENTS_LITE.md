# Xen3D Lite: instructions for agents

You are an AI agent with this folder. It is a complete headless 3D modeller: polygon modelling, materials, textures, UVs, baking, rigging, animation, pictures.
It has a Python API of its own (`import xen3d`), made for agents, and runs scripts written for Blender 5.2 (`import bpy`). Nothing needs installing: Python 3 with
numpy is in `runtime/`. No Blender, no window, no network. `XEN` below stands for the full path of `xen.exe` in this folder.

This page is all you need to model: the signatures below are all you need, so `help()` and a look into the source tell nothing more.
Read further only when the task calls for it: `guide/BPY.md` (Blender scripts, limits, differences), `guide/RIGGING.md`
(skeletons, animation), `guide/TEXTURES.md` (UVs, materials, baking), `guide/MCP.md` (server).

## The loop: one script, one command, one look
```
XEN build make.py --max-tris 30000 --ref photo.jpg
```
runs the script, writes `make.xen`, `make.glb`, `make_final.png` (path traced, framed to fit) and `make_review.png` beside it, checks the exported .glb and prints a
verdict with every size, triangle count, joint and problem. Look at `make_review.png` once: it holds the final picture, all sides, close-ups of joints, reflections
and, with `--ref`, the reference with the model's outline over it. If something is off, change the script and run it again; no other command is needed.
Round shapes get as fine or coarse as `--max-tris` allows, by themselves: room in the limit goes where facets show most. Do not count triangles, leave out `segments`: what one part fixes, the others pay for.
Write the whole model at once. Units are metres, Z is up, `-Y` is the front, angles are degrees.

## Two whole examples
```python
import xen3d as x                                                  # a watering can: hollow, spout and handle blended into one skin
from xen3d import mesh as m
body = m.revolve([(0, 0), (.075, 0, .012), (.07, .15, .01), (.05, .16), (0, .16)])
spout = m.tube([(.03, 0, .03), (.12, 0, .07, "~"), (.2, 0, .19)], (.017, .012, .009))
grip = m.tube([(-.06, 0, .13), (-.13, 0, .15, .03), (-.13, 0, .04, .03), (-.06, 0, .03)], .007)
can = m.fuse(body, spout, grip, radius=.008)                       # solid outsides first, then the insides cut away: the wall keeps its thickness
can = m.cut(can, m.revolve([(0, .003), (.072, .003, .009), (.067, .149, .008), (.047, .157), (.047, .2), (0, .2)]),
            m.tube([(.03, 0, .03), (.12, 0, .07, "~"), (.2, 0, .19), (.22, 0, .22)], (.014, .009, .0065, .0065)))
s = x.Scene()
s.add("Can", m.smooth(can), materials=[x.Material("Enamel", "#3f7f6d", roughness=.25)])
```
```python
import xen3d as x                                                  # a wall board with three pegs, screw holes and a letter tray
from xen3d import mesh as m
wood, steel = x.Material("Oak", "#b58a55", roughness=.55), x.Material("Steel", "#9aa0a6", roughness=.3, metallic=1)
board = m.plate(m.outline([(-.30, 0, .02), (.30, 0, .02), (.30, .09, .02), (0, .11, "~"), (-.30, .09, .02)]), .018, .004)
board = m.stand(m.drill(board, [(-.26, .045, .018), (.26, .045, .018)], .0025, sink=.005))      # upright, its face to the front
s = x.Scene(); s.add("Board", board, materials=[wood])
for i, px in enumerate((-.17, 0, .17)):                            # aimed roughly at the board: the end stops inside it by itself
    s.add(f"Peg {i + 1}", m.bar((px, -.08, .075), (px, .02, .045), (.0085, .0065, .0075), rounding=.002, end_in=board), materials=[wood])
tray = m.shell(m.rounded_rect(.2, .06, .012), .03, .0012, radius=.004, rim=.002)
s.add("Tray", m.transform(tray, move=(0, -.0385, .005)), materials=[steel])
```

## Functions
They take meshes and return new ones; no selection, mode or active object. Every solid comes out closed, facing outward and shaded.
Write arguments shown with `=` by name. Not shown below: every round shape also takes `segments=` (steps round a full circle; in `outline`, `line`, `path` and `rounded_rect` for each round corner and each stretch between two points; in `plate` for the quarter round of its edges: 2 or 3, not 32) if you
must fix it; `plate` and `shell` take `grid=` (cells across the flat face), `sphere` and `bar` `rings=`, `torus` `sides=`. What you fix is not made coarser for the limit. **Points** may end in a corner
radius or in `"~"`: `(x, y)` sharp, `(x, y, r)` rounded, `(x, y, "~")` passed in a smooth curve (three or more points in a row stay straight, and a 3D line never sinks below its lowest point). A mesh has `.verts .faces .edges .bounds .size .tris`.
```
m.outline(points, size=None)                                       closed 2D outline for plate, shell, extrude; size=(w, d) makes it measure exactly that
m.rounded_rect(width, height, radius)   m.circle(radius)           ready outlines about the origin
m.plate(outline, thickness, top_radius=0, bottom_radius=None)      flat slab with round edges, lying on z = 0; bends well. too large a radius comes
                                                                   out as the largest that fits, with a warning
m.sheet(outline, thickness, holes=(), edge=0, bends=())            bent sheet metal from its flat pattern; hole: (x, y, r) or an outline; edge: rounds the rims;
                                                                   bend: (point, direction, angle, inner radius[, length of the line]); + folds up. The part at
                                                                   the pattern's origin stays; the point is the middle of the bend, which uses up
                                                                   angle in radians * (radius + thickness / 2) of the pattern's length
m.shell(outline, height, wall, radius=0, rim=None, side=None, dome=0)      thin-walled tray, tin, housing on z = 0, open at the top; height: number or f(x, y); radius:
                                                                   bottom edge; rim: bead; side=[(outwards, height), ...]: slanted walls, a flange; dome: bulge
m.revolve(profile, wall=None, rim=None, angle=360)                  (radius, height) points turned about Z: a solid from axis to axis, or with wall=
                                                                   a vessel whose outside is the line from the axis (or a rim) to the rim; rim=: a bead
                                                                   of that radius, standing out by rim - wall/2. A ring: repeat the first point at the end
m.tube(points, radius=None, profile=None, rounding=0, closed=False, rows=None, up=None)   bent bar, pipe, wire along (x, y, z[, bend radius or "~"]) points; radius: number or
                                                                   list along it; profile: closed outline instead of the circle, its y axis kept to `up`
m.bar(start, end, radius, rounding=0, start_plane=None, end_plane=None, start_in=None, end_in=None, depth=None)      straight; radius: number, list along it or
                                                                   f(0..1); start_in/end_in=mesh: that end stops inside it; start_plane=(0, 0, 1): stands flat
m.box(size)  m.cylinder(radius, height, radius_top=None)  m.sphere(radius)  m.torus(major, minor)      each centred on center=(0, 0, 0)
m.extrude(outline, height, holes=())  m.loft(rings)  m.sweep(profile, path, scale=None, twist=0, up=None)  m.from_arrays(verts, faces)
m.fuse(a, *others, radius=...)                                     one skin with a soft fillet of that radius where they meet, for tubes, bars and round or
                                                                   flat bodies; not where the fillet would run over a rim: there blend sdf shapes
m.cut(a, *others)  m.union(a, *others)  m.intersect(a, *others)    exact solids; a part that misses is warned about
m.drill(mesh, points, radius, direction=(0, 0, -1), depth=None, sink=None)       round holes from points on the surface; sink: radius of the countersink, as deep
                                                                   as it is wider than the hole
m.bevel(mesh, which, width, segments=2)      which = m.edges_where(mesh, angle=30):    rounds the sharp edges of boxes and extrusions; edges_where also takes inside=(lo, hi), concave=,
                                                                   direction=; "xen_cut_edge" instead of it: all seams that cut and union have left. A width that
                                                                   does not fit is narrowed evenly, with a warning that tells the one that does. Good for
                                                                   straight edges and rims of holes; where curved parts were united use fuse from the start
m.transform(mesh, move=(0, 0, 0), rotate=(0, 0, 0), scale=1)       about the origin: scale, turn, move
m.place(what, origin, z=(0, 0, 1), x=None)                         a part modelled upright at the origin, to a place and direction; `what`: mesh or list
m.turn(what, angle, axis=(0, 0, 1), about=(0, 0, 0))               mesh or list turned about an axis anywhere: a lid on its hinge
m.stand(what, bend=None, lean=0, of=None)                          a plate upright (y becomes height, its middle on y = 0), curved in plan with radius `bend`, leaning back; with
                                                                   [(x, height), ...] instead of the plate: where these points went, to aim bars at (of=the flat plate)
m.on(mesh, x, y, below=None)                                       (point, normal) of the surface over x, y: give both to `place` to seat a part on a curved skin
m.along(a, b, t=None, x=None, y=None, z=None)                      point of a line at a fraction, or where it reaches an x, y or z
m.array(mesh, count, step)  m.radial(mesh, count, axis="Z")  m.join(meshes)  m.deform(mesh, fn)      fn: (n, 3) array to (n, 3) array
m.mirror(mesh, axis="X")                                           the mesh AND its mirror image as one; the image alone: transform(mesh, scale=(-1, 1, 1))
m.smooth(mesh, angle=35)                                           shading; only needed after cut, union, bevel, box, extrude and loft
s = x.Scene(max_tris=None)  s.add(name, mesh, materials=[...])  s.mesh(name)  s.report()  s.save("a.xen")  x.export(s, "a.glb")  x.Scene.open("any.glb")
x.Material(name, "#rrggbb", roughness=.5, metallic=0, emission=None, emission_strength=1, transmission=0, coat=0, bump=0, bump_scale=50, texture=None)
```
An L bracket with one hole: `m.sheet(m.rounded_rect(.04, .12, .006), .002, holes=[(0, .04, .003)], edge=.0005, bends=[((0, 0), (1, 0), 90, .002)])`

Organic forms that melt together, `from xen3d import sdf`: `sdf.sphere(.1).blend(sdf.capsule((0, 0, 0), (.2, 0, .1), .02), .03).mesh()` gives a mesh, as fine as the limit allows.
```
sdf.sphere(radius) box(size, round=0) cylinder(radius, height, round=0) cone(bottom, top, height) torus(major, minor) ellipsoid(radii) capsule(a, b, radius)
sdf.extruded(outlines, height, round=0) revolved(profile) from_mesh(mesh)      a | b   a - b   a & b   .blend(b, radius)  .carve(b, radius)  .move(v)
.rotate((x, y, z))  .scale(s)  .grow(d)  .shell(thickness)  .mirror("X") (both sides, as m.mirror)  .mesh(voxel=None, sharp=None)      sharp=True keeps hard creases
```

## Reading the verdict
- `joints: Leg - Seat 12.0 mm deep` is a part that enters another; `touching` meets it face to face; `and out again` pierces it; `floats free` touches nothing.
- A **problem** makes the exit code 1: open or crossing faces, no area, over the limit. A **warning** may be meant. A **note** asks for nothing: needle triangles in even
  faces, as round a hole, do not show.
- The script runs several times, coarser or finer, until the model fits the limit: keep loops that only measure or print out of it. A slow one is named with its slowest line; 120 s are for all runs together (`--timeout SECONDS`).
- The gap between two parts: the verdict lists parts that nearly touch ("near, not touching: Wheel - Fork 1.50 mm"). Any other: `x.gap(s, "Wheel", "Fork")["distance"]`, in milliseconds; also for two meshes, `x.gap(a, b)`. No loop over points of your own.
- A picture over 1200x900 is made once the verdict is OK. `--spp` is not needed: the default is free of noise.
- An error names the line of your script, the cause and what would fit.

## Other commands
| Goal | Command |
|---|---|
| Any other close-up | `XEN sheet part.xen --look "knob=.3,-.4,.2 0,0,.1 25" --look "back=0,.5,.2 0,0,.1 30" --out look.png` (name=eye target angle; repeat it); `XEN build` takes `--look` too: NAME_look.png |
| Judge an existing file | `XEN review part.glb --ref photo.png --max-tris N`; defects only: `XEN check part.glb` (`--allow-open`, `--no-uv`, `--json`) |
| Chosen views, before and after | `XEN sheet a.xen [b.xen] --views front,left34,orbit:30:15 --style clay --ruler --dimensions --size 700x560 --out sheet.png` |
| Final picture from elsewhere, larger | `XEN build make.py --view right34 --size 1600x1200`, or `XEN render part.xen --view orbit:30:15 --size 1200x900 --lens 70 --backdrop light --out part.png` |
| Run a script, change format | `XEN run make.py -- args`; `XEN run --expr "print(1)"`; `XEN convert in.fbx out.glb` (.xen .fbx .glb .obj .ply .stl; reads .blend) |

`XEN <command> --help` lists every option. Exit codes: 0 done, 1 problems found or the script failed, 2 wrong usage, 3 the job failed.
Views: front back left right top bottom left34 right34 rear34 hero hero2 low iso camera orbit:AZIMUTH:ELEVATION (0:0 is the front, positive goes to the right and up);
in Python also `(azimuth, elevation)` and `{"eye": p, "target": p, "fov": degrees}`. Sheet styles: solid clay metal zebra wire material normals faces uv id matid depth.
Lite has no physics (rigid bodies, cloth, fluids, particles). A `.blend` can be read but is never written: saving `x.blend` writes `x.xen` beside it.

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
