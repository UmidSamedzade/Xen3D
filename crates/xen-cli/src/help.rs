//! `--help` texts.
pub const MAIN: &str = "xen: headless 3D modelling for agents (a Blender replacement)

  xen build script.py [--ref photo]  run it, then files, check, pictures and verdict in one go
  xen run [file] script.py -- args   run a bpy / xen3d Python script
  xen render file --view left34      path traced pictures
  xen sheet file [after] --ruler     many views on one contact sheet
  xen review file [--ref picture]    everything to look at: views, joints, sizes, triangles
  xen info file [--json]             objects, triangles, bounds, materials, bones
  xen check file [--json]            mesh and UV lint; exit code 1 on problems
  xen convert in out                 .blend .xen .fbx .glb .gltf .obj .ply .stl
  xen bake file --low L --high H     normal, AO and other maps
  xen view file                      a window for a person to look
  xen mcp                            Model Context Protocol server on stdio
  xen doctor | xen bench             check the install | time it

`xen <command> --help` has examples. Blender's command line works too:
  xen -b file.blend --factory-startup --python make.py -- --out out/

Exit codes: 0 done, 1 problems found or script failed, 2 wrong usage, 3 the job failed.";

pub fn command(name: &str) -> &'static str {
    match name {
        "run" => "xen run [FILE.blend|FILE.xen] SCRIPT.py [-- args]
xen run [FILE] --expr CODE

Runs a Python script (bpy, bmesh, mathutils, xen3d, numpy) without Blender; output is live and the exit code is the script's.
A .blend is never written: saving x.blend writes x.xen beside it.

  xen run make_chair.py -- --seed 3
  xen run chair.xen --expr \"import bpy; print(len(bpy.data.objects))\"

Environment: XEN_PYTHON (interpreter), XEN_PYTHONPATH (the python/ folder).",
        "render" => "xen render FILE [--view LIST] [--engine auto|gpu|cpu|preview] [--size WxH] [--spp N] [--out PNG]
  [--frame N] [--objects A,B] [--ortho] [--zoom Z] [--lens MM] [--look \"X,Y,Z X,Y,Z DEGREES\"]
  [--backdrop light|grey|dark|0..1]
  drawn by the preview engine, not path traced: [--ruler] [--style NAME] [--wire] [--dimensions] [--names]

Views: front back left right top bottom left34 right34 rear34 hero hero2 low iso camera orbit:AZIMUTH:ELEVATION. Or --look \"EYE TARGET DEGREES\"
with points as x,y,z (several apart by ;). --lens is in millimetres, 50 as a rule.
The default engine is auto: the GPU path tracer once its kernels are compiled, else the CPU one. With several views the names get the view appended. A file without lights is lit by a studio setup (and says so): objects without
materials look like light clay on a grey floor (grey clay when --backdrop is light), dark ones stand on a light one. --backdrop changes that.

  xen render chair.blend --out chair.png
  xen render dark_lamp.xen --backdrop light --out lamp.png
  xen render chair.xen --view front,left34 --size 1200x900 --spp 64 --out out/chair.png",
        "sheet" => "xen sheet FILE [AFTER_FILE] [--views LIST] [--out PNG] [--size WxH a view] [--columns N]
  [--look \"[NAME=]X,Y,Z X,Y,Z DEGREES\"] (repeat it for more) [--lens MM] [--ruler] [--ortho] [--style solid|clay|metal|zebra|wire|material|normals|faces|uv|id|matid|depth] [--wire] [--dimensions] [--names] [--engine preview|cpu]

One picture with many views. --style material shows colours, colour pictures and emission; normal maps, bump, roughness and metal
pictures and coat only `xen render` shows. With two files each view shows before and after side by side, framed alike.

  xen sheet part.xen --out sheet.png
  xen sheet part.xen --views front,right,top --ruler --dimensions
  xen sheet old.blend new.xen --views front,left34 --style clay",
        "build" => "xen build SCRIPT.py [--max-tris N] [--ref PICTURE] [--angle AZIMUTH:ELEVATION] [--view NAME] [--look \"[NAME=]X,Y,Z X,Y,Z DEGREES\"] [--out FOLDER] [--open] [--no-render] [--timeout SECONDS] [-- args]

Runs a script that makes a model and does all that comes after it. The script only has to end with a scene that holds its parts:
  s = x.Scene(max_tris=30000); s.add('Name', mesh, materials=[...])
Round shapes are divided as finely as the object's size asks for, and coarser until the whole keeps to the limit: the script runs
once more for each step, so it must not depend on the clock or on chance. Then written beside the script, or to --out:
  NAME.xen, NAME.glb   the model, all parts
  NAME_review.png      final picture, all sides, close-ups of joints, reflections; with --ref the reference and the model's outline over it
  NAME_final.png       1200x900, path traced, framed to fit, 800x600 where no GPU can do it; --view left34 (or from the side of the reference), --size WxH, --spp N
and printed: a verdict, size and triangles of each part, joints and their depth, parts that float, problems. The check looks at the
.glb as it was written. Exit code 1 when something is wrong or the script failed; then the files stay those of the last build that
worked, and a line says so.

  xen build make.py --max-tris 20000 --ref photo.jpg",
        "review" => "xen review FILE [--ref PICTURE] [--angle AZIMUTH:ELEVATION] [--max-tris N] [--open] [--out PNG] [--size N]

Everything to judge a model by, in one picture and one text: its views, close-ups of joints, reflections (dents and bad shading
show as kinks), size and triangles of each part, which parts touch and how deep, which float, and what is wrong.
With --ref the reference stands beside the model from the same side and with the model's outline drawn over it, at one scale, so that wrong
proportions show; they are also told as a number. The side is found by its silhouette and named, with others that fit about as well, or
given with --angle. Works on every format that xen reads; exit code 1 when something is wrong.
  --max-tris N   more triangles than this is a problem      --open   open surfaces are meant
  --size N       width of one of the pictures, default 480

  xen review part.glb
  xen review part.xen --ref photo.jpg --max-tris 20000 --out review.png",
        "info" => "xen info FILE [--json] [--frame N]

  xen info model.fbx
  xen info scene.blend --json",
        "check" => "xen check FILE [--object NAMES] [--open] [--uv | --no-uv] [--raw] [--frame N] [--json]

Lints the evaluated meshes in world space: open and non-manifold edges, winding, inverted parts, normals that point into the surface,
zero area, duplicates, faces that cross or fold back, pieces that overlap, loose geometry, empty meshes. Warns of sliver triangles
(under 1 degree, in flat faces or with a blunt corner; the long strips of a round rod do not count) and of solids inside solids, which
does not fail the check. Reports volume and area.
--open (or --allow-open): open surfaces are meant.
UV maps are looked at where a picture in the material uses them: missing or collapsed is a problem. --uv judges every map as one for a
texture of its own, where also overlap, corners outside the square and uneven density are problems; --no-uv looks at none.
--raw checks the mesh before modifiers. Exit code 1 when there is a problem.

  xen check part.xen
  xen check game.glb --open --json",
        "convert" => "xen convert INPUT OUTPUT [--force] [--objects A,B] [--frame N]

Reads .xen .blend .fbx .glb .gltf .obj .ply .stl; writes .xen .blend .fbx .glb .gltf .obj .ply .stl.
The file holds what the scene shows: modifiers applied, hidden objects left out (--objects writes those named, hidden or not).
What a format cannot hold is said.
Writing .blend drives an installed Blender in the background (meshes, materials with nodes, armatures, poses, actions,
constraints, modifiers, lights, cameras). An existing .blend is never overwritten without --force.

  xen convert a.fbx b.obj
  xen convert rig.xen rig.blend",
        "bake" => "xen bake FILE --low OBJECT [--high A,B] [--maps normal,ao,emit,diffuse,roughness,position] [--size 2048]
  [--extrusion METRES] [--ray METRES] [--margin PX] [--samples N] [--exr] --out DIR
  Without --extrusion the rays start a little further out than the high meshes stand off the low one.

  xen bake gun.xen --low gun_low --high gun_high --maps normal,ao --size 2048 --extrusion 0.0005 --out textures",
        "view" => "xen view FILE

A window: left drag orbits, right or middle drag pans, wheel zooms, click selects (its size is measured).
Keys: 1 solid, 2 wire, 3 material, 4 path traced; 5 front, 6 side, 7 top, O orthographic; F frame selection,
Home frame all; W wire over shading, M light or dark matcap; H hide selection, A show all; Space play,
Left/Right step a frame. Objects hidden from renders start unchecked. The file is reloaded when it changes.",
        "mcp" => "xen mcp

A Model Context Protocol server on stdin/stdout keeping one document in memory. Register it in an MCP client as
command `xen`, arguments [\"mcp\"]. Tools: run_python, scene_info, check_mesh, render_views, contact_sheet, open_file,
import_file, export_file, undo, reset, docs.",
        "gpu-prepare" => "xen gpu-prepare\n\nCompiles the GPU path tracer's kernels into the disk cache (once per machine and version).",
        "doctor" => "xen doctor\n\nShows the GPU, Python, numpy, the packages and whether Blender is installed.",
        "bench" => "xen bench [--repeat N]\n\nTimes the hot paths on procedural scenes (best of N).",
        _ => MAIN,
    }
}
