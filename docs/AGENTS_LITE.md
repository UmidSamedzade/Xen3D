# Xen3D Lite: instructions for agents

You are an AI agent with this folder. It is a complete headless 3D modeller: polygon modelling, materials, textures, UVs, baking, rigging, animation, pictures.
It runs scripts written for Blender 5.2 (`import bpy`) and has a simpler API of its own (`import xen3d`). Nothing needs installing: Python 3 with
numpy is in `runtime/`. No Blender, no window, no network.

`XEN` below stands for the full path of `xen.exe` in this folder. Quote it if it has spaces.

## Rules
1. Never open a window or wait for a person. Every command runs, prints and exits.
2. After each change of shape, run `XEN check` and **look at a picture** (`XEN sheet`). Numbers do not show bad shading or proportions.
3. Read warnings on stderr. A clamped bevel, an uncertain boolean or a property that has no effect is reported, never hidden.
4. Work in `.xen` files. A `.blend` can be read but is never written: saving `x.blend` writes `x.xen` beside it.
5. Units are metres, Z is up, `-Y` is the front. `bpy` angles are radians, `xen3d` angles are degrees.
6. Prefer one script that builds everything over many calls. A process takes about 0.1 s to start.

## Commands
| Goal | Command |
|---|---|
| Run a script | `XEN run make.py -- args` (`sys.argv` is as in Blender: take what follows `--`) |
| Run on a file | `XEN run part.xen edit.py` |
| One line | `XEN run part.xen --expr "import bpy; print(len(bpy.data.objects))"` |
| Blender's own form | `XEN -b file.blend --factory-startup --python make.py -- args` |
| Facts | `XEN info part.xen --json` |
| Find defects | `XEN check part.xen --json` (exit 1: problems; `--allow-open` for open surfaces, `--no-uv` before unwrapping) |
| Many views, one picture | `XEN sheet part.xen --out sheet.png --views front,right,back,left34 --style clay` |
| Before and after | `XEN sheet old.xen new.xen --out diff.png` |
| Measure | `XEN sheet part.xen --views front,right --ruler --dimensions --out size.png` |
| Final picture | `XEN render part.xen --view left34 --size 1200x900 --spp 128 --out part.png` (a file without lights gets a studio; `--backdrop light`, `grey`, `dark` or 0..1) |
| Bake maps | `XEN bake a.xen --low Low --high High --maps normal,ao,diffuse,roughness --size 2048 --out textures` |
| Change format | `XEN convert in.fbx out.glb` (reads and writes .xen .fbx .glb .obj .ply .stl; reads .blend) |
| Check the install | `XEN doctor` |

`XEN <command> --help` lists every option. Exit codes: 0 done, 1 problems found or the script failed, 2 wrong usage, 3 the job failed.
Sheet styles: solid (default, grey) clay metal zebra wire material normals faces uv id matid depth. Only `--style material` shows colours and textures. `zebra` shows dents, `faces` shows flipped faces (red), `uv` shows stretching.

## The loop
```
XEN run make.py -- part.xen
XEN check part.xen
XEN sheet part.xen --out sheet.png        then open sheet.png and look
XEN convert part.xen part.glb
```

## Scripts with `xen3d` (preferred for new work)
Functions take meshes and return new ones. There is no selection, mode or active object to get wrong.
```python
import sys
import xen3d as x
from xen3d import mesh as m, uv, render

body = m.box((.10, .06, .012))
holes = [m.transform(m.cylinder(.004, .05, 48), move=(sx * .038, sy * .02, 0)) for sx in (-1, 1) for sy in (-1, 1)]
part = m.cut(body, *holes)                                  # all cutters in one call
part = m.bevel(part, m.edges_where(part, angle=40), .0008, 3)
part = uv.smart(m.smooth(part))                             # smooth last: it keeps large faces flat
report = x.check(part, closed=True)
if report.problems: sys.exit(f"bad mesh: {report.problems}")

s = x.Scene()
s.add("Plate", part, materials=[x.Material("steel", "#8a8f98", metallic=1.0, roughness=.3)])
render.contact_sheet(s, "sheet.png")
s.save(sys.argv[-1])
```
| Module | Use it for |
|---|---|
| `mesh` | `plate bar box plane cylinder sphere ico torus loft revolve sweep extrude`; `cut union intersect`; `bevel inset extrude_faces loop_cut bridge grid_fill weld fill_holes decimate subdivide solidify mirror array radial symmetrize smooth`; `modify(mesh, 'KIND', **props)` runs any modifier; `verts faces normals uvs facts` read; `from_arrays move_verts deform` write |
| `sdf` | organic solids that melt together: `sdf.union(a, b, smooth=.02)`, then `.mesh(...)` |
| `uv` | `smart unwrap project pack even stats` |
| `scene` | `Scene`, `Material`: objects, node materials, picture textures, lights, cameras |
| `render` | `contact_sheet preview clay ruler compare render` |
| `bake` | `bake(scene, low, [high], maps=('normal','ao','color'), size=2048, folder='tex')`, `orm` |
| `rig` | `armature skin pose rest animate bones set_frame` |
| `io` | `load read_mesh export` |

Pick edges with `m.edges_where(mesh, angle=30, concave=False, inside=(lo, hi), direction=(0, 0, 1))`; `m.edges_named(part, "xen_cut_edge")` are those a boolean made.
Signatures and explanations: `XEN run --expr "from xen3d import mesh; help(mesh.bevel)"`.

### Plates, legs and rails
Most furniture and hard parts are plates with rounded edges and round bars. Do not build these by hand:
```python
import numpy as np
from xen3d import mesh as m
outline = m.round_corners([(-.22, -.21), (.22, -.21), (.206, .21), (-.206, .21)], [.075, .075, .095, .095], 12)     # a radius a corner
seat = m.plate(outline, .035, top_radius=.008, bottom_radius=.017)                   # on z = 0; even quads on both faces, closed, shaded
seat = m.deform(seat, lambda p: p - [0, 0, .006] * np.exp(-(p[:, :1]**2 + p[:, 1:2]**2) / .01))     # so it bends well (grid=24 for more)
leg = m.bar((.2, -.19, 0), (.14, -.13, .437), (.012, .0165, .018), rounding=.003, start_plane=(0, 0, 1))    # radii along it, flat on the floor
```
`plate` takes any closed outline, hollow ones too; a rail or a curved back is a `plate` passed through `m.deform`. Holes: `m.cut` afterwards.
For a profile turned round an axis use `m.revolve`, for a profile along a curve `m.sweep`.

### What `check` says of slivers
`thinnest_angle`, `thin_tris` (under 3 degrees) and `sliver_tris` stand beside the problems, for each object and in `--json`. Slivers are triangles under
1 degree that lie in a flat face or have a blunt corner; they shade, unwrap and bend badly. The long thin strips of a round rod or a narrow bevel are not
counted. Slivers are a `warning`: the exit code stays 0. Cure: `m.plate` instead of an n-gon with many points, or fewer points on the outline.

## Scripts with `bpy` (existing Blender scripts)
Run them unchanged. In Lite: `bpy.data`, `bpy.context`, `bpy.ops` for objects, meshes, curves, text, UVs, materials, images, modifiers, import, export,
render and bake; `bmesh`, `mathutils`; node materials with procedural and picture textures; geometry nodes; modifiers; armatures, poses, constraints, drivers, shape keys, keyframes and NLA.
- Read whole arrays with `foreach_get` / `foreach_set`; it is far faster than a loop.
- Prefer `bmesh` or `xen3d` to operators in edit mode.
- As in Blender, saving leaves out data that nothing uses unless `use_fake_user` is set.

## Rigging and animation
```python
import bpy
import xen3d as x
from xen3d import mesh as m, rig

tube = m.box((.3, .3, 2), center=(0, 0, 1))
for z in range(1, 20): tube = m.bisect(tube, (0, 0, z * .1), (0, 0, 1))     # rings, so that it can bend
s = x.Scene()
s.add("Arm", tube)
rig.armature(s, "Rig", {"upper": {"head": (0, 0, 0), "tail": (0, 0, 1)},
                        "fore": {"head": (0, 0, 1), "tail": (0, 0, 2), "parent": "upper", "connected": True}})
rig.skin(s, "Arm", "Rig", "auto")                                          # or a bone's name for a rigid part
rig.pose(s, "Rig", {"fore": {"rotate": (60, 0, 0)}})                       # degrees, in the bone's own axes
s.save("arm.xen")
```
With `bpy` it goes as in Blender: `armature_add`, `edit_bones`, `parent_set(type='ARMATURE_AUTO')`, `pose.bones[...]`, `constraints.new('IK')`,
`keyframe_insert`, `scene.frame_set`, `nla.bake`. For games: bake IK and constraints with
`bpy.ops.nla.bake(frame_start=1, frame_end=40, only_selected=False, visual_keying=True, clear_constraints=True, bake_types={'POSE'})` in pose mode,
then export `.fbx` or `.glb`; skeleton, weights and actions go along.
- Look at poses, not only at the rest pose: `XEN sheet arm.xen --frame 20 --views front,right --out pose.png`.
- After `frame_set` or a change of pose read deformed points from `obj.evaluated_get(depsgraph).data`, not from `obj.data`.
- An edge loop at every joint is needed for a bend; check the elbow at its extreme angle.

## Not in Lite
Physics: rigid bodies, cloth, soft bodies, fluids, particles, dynamic paint. A call to one raises an error that contains
`not part of Xen3D Lite`. Do not look for a way round it: do that step elsewhere, or drop it. Anything else unsupported raises
`not supported by Xen3D: ...` with the name of what is missing.

## Known differences from Blender
- Element numbers may differ after booleans, and on UV spheres made by `bmesh.ops.create_uvsphere`. Choose elements by position, angle or name, never by a number copied from Blender.
- Bake margins of type `ADJACENT_FACES` differ from Blender's in a few pixels outside the islands.
- `python/tests` of the project compares about 7,300 facts for this edition with Blender 5.2.1; about 96 % agree within tolerance, the rest are listed there.

## MCP
`XEN mcp` serves the Model Context Protocol on stdin/stdout and keeps one document open between calls, so there is no start-up at all.
```
claude mcp add xen3d -- "C:/path/to/Xen3D-Lite/xen.exe" mcp
```
Tools: `run_python scene_info check_mesh render_views contact_sheet open_file import_file export_file undo reset docs`. Ask `docs` for functions by words.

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
