# Working with Xen3D

For agents and people writing scripts. `xen <command> --help` has examples for every command.

## The loop
1. Write a script; `xen run make.py -- out`. Python errors and exit codes come through unchanged.
2. `xen check part.xen` for open edges, inverted or crossing faces, bad UVs. Exit code 1 means there is a problem, and each comes with a next step.
3. `xen sheet part.xen --out sheet.png`, and **look at the picture**. Numbers miss shading faults. `xen sheet old.xen new.xen` shows before and after.
4. `xen review part.glb --ref photo.jpg --max-tris 20000` puts all of that, the joints and the reference side by side into one picture and one text; `print(s.report())` gives the text in a script.
5. `xen render part.xen --out part.png`, then `xen convert part.xen part.glb`.

Warnings are worth reading: a clamped bevel, an uncertain boolean and a property that is stored but not used are reported, not hidden.

## Two ways to write a script
**`bpy`**: scripts for Blender run as they are, with `xen run script.py` or Blender's own command line (`xen -b file.blend --python script.py -- args`).
Saving `x.blend` writes `x.xen` beside it; `xen3d.save_blend(path)` or `xen convert x.xen x.blend` writes a real `.blend`, never over one that is there unless you say `overwrite=True` or `--force`.

**`xen3d`**: functions that take values and return new ones. Metres, degrees, Z up.
```python
import xen3d as x
from xen3d import mesh as m, render, uv

part = m.cut(m.box((.1, .06, .008)), m.cylinder(.004, .05, 48))
part = m.bevel(part, m.edges_where(part, angle=40), .001, 3)
part = uv.smart(m.smooth(part))
print(x.check(part, closed=True).problems)

s = x.Scene()
s.add("part", part, materials=[x.Material("steel", "#8a8f98", metallic=1.0, roughness=.3)])
render.contact_sheet(s, "sheet.png")
render.render(s, ["hero"], path="part.png")
x.export(s, "part.glb")
```

| Module | For |
|---|---|
| `mesh` | primitives, loft, revolve, sweep, extrude, booleans, bevels, cleaning, any modifier by name (`modify`) |
| `sdf` | blended organic solids, meshed at the end |
| `uv` | unwrap, project, pack, statistics |
| `scene` | objects, node materials, lights, cameras |
| `render` | previews, sheets, rulers, before and after, path tracing |
| `bake` | normal, occlusion, colour and other maps, from high to low |
| `rig` | armatures, automatic weights, poses, keyframes |
| `io`, `session` | files, snapshots |

`help(x.mesh.bevel)` explains each function.

## Things worth knowing
- Cut with **all** cutters in one call: `m.cut(body, *holes)`. It is faster and cleaner than one after another.
- Edges made by a boolean stay marked: `m.edges_named(part, "xen_cut_edge")` finds them for a bevel. `m.edges_where` picks by angle, box or direction.
- The native `bevel` narrows only beside short edges. The BEVEL modifier does as Blender does: one short edge narrows every bevel. Both warn.
- `m.smooth` goes last. It weighs normals by face area so that large flat faces stay flat.
- Give moving or touching parts `x.check(scene, clearance=.0002)` to find parts that cross.

## MCP
`xen mcp` serves the Model Context Protocol on stdio and keeps a document between calls. For Claude Code:
```
claude mcp add xen3d -- D:/path/to/Xen3D/bin/xen.exe mcp
```
Tools: `run_python`, `scene_info`, `check_mesh`, `render_views`, `contact_sheet`, `open_file`, `import_file`, `export_file`, `undo`, `reset`, `docs`.

## Parts that fit
```python
import xen3d as x
from xen3d import mesh as m

seat = m.transform(m.plate(m.outline([(-.2, -.2, .05), (0, -.21, "~"), (.2, -.2, .05), (.2, .2, .05), (-.2, .2, .05)], size=(.4, .4)), .03, .006), move=(0, 0, .45))
post = m.bar((.12, -.12, 0), (.12, -.12, .46), (.012, .016), start_plane=(0, 0, 1), end_in=seat)
s = x.Scene(); s.add("Seat", seat); s.add("Post", post)
print(s.report(max_tris=5000))
```
`outline` gives exact sizes, a radius per corner and smoothly passed points (`"~"`); `stand` puts a plate upright, bent and leaning, with its height kept; `along` finds a point on a line;
`start_in`/`end_in` let a bar end inside another part. The report lists sizes, joints with their depth, and parts that float or come out on the other side.
