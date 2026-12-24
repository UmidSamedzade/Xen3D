# Xen3D

A headless 3D modeller in Rust, made for AI agents. It models, checks, unwraps, textures, bakes, rigs, animates, renders and exchanges files from code, with no
window to drive, no modes and no hidden selection. Much of what runs in Blender's Python runs here, and a script starts in a few hundredths of a second.

![A rangefinder camera with a knurled focus ring, path traced](docs/pictures/camera.jpg)

| ![A green enamel watering can](docs/pictures/watering_can.jpg) | ![A red desk lamp with two jointed arms](docs/pictures/desk_lamp.jpg) |
|---|---|
| [watering_can.py](examples/watering_can.py): one closed skin, built in 5 s | [desk_lamp.py](examples/desk_lamp.py): eleven parts, built in 3 s |

Every picture on this page was made by Xen3D 0.6.6 from a script in [examples](examples); the camera is [camera.py](examples/camera.py), built in 3 s on the laptop below: model, check, `.glb` and pictures.

## One script, one command, one look
```python
import xen3d as x                                                  # the watering can above
from xen3d import mesh as m
body = m.revolve([(0, 0), (.075, 0, .012), (.07, .15, .01), (.05, .16), (0, .16)])
spout = m.tube([(.03, 0, .03), (.12, 0, .07, "~"), (.2, 0, .19)], (.017, .012, .009))
grip = m.tube([(-.06, 0, .13), (-.13, 0, .15, .03), (-.13, 0, .04, .03), (-.06, 0, .03)], .007)
can = m.fuse(body, spout, grip, radius=.008)                       # then the inside is cut away: see the whole example
```
```
xen build examples/watering_can.py --max-tris 30000
```
`xen build` runs the script, makes round shapes as fine as the triangle limit allows, checks the result and writes the model, a `.glb`, a path-traced picture and a
review sheet. The verdict names every size, joint and gap, and every problem: open edges, crossing or inverted faces, parts that float free. Exit code 1 means there is one.

![The camera with its measures, its mesh and reflection lines that show dents](docs/pictures/checks.jpg)

- **A native Python API** of functions on explicit values: [the guide for agents](docs/AGENTS_LITE.md) is one page and all that is needed.
- **Existing `bpy` scripts**: a compatibility layer with `bpy`, `bmesh` and `mathutils`. What it covers, and what it does not, is listed in
  [SHIM_COVERAGE.md](docs/SHIM_COVERAGE.md). Anything unsupported raises an error with its name rather than being skipped.
- **A command line and an MCP server** for agents: [MCP.md](docs/lite/MCP.md).
- **CPU and GPU path tracers** that share one material compiler, compared with Cycles.
- **Reads** `.blend`, FBX, glTF, OBJ, PLY and STL. **Writes** all of these but `.blend`.

## Compared with Blender 5.2.1
Both programs on the same quiet Linux laptop (Core Ultra 9 275HX, RTX 5070 Laptop), version 0.6.6, 24 December 2026.

| Job | Blender | Xen3D | Faster by |
|---|---|---|---|
| start-up to the first line of a script | 0.27 s | 0.035 s | 7.6x |
| boolean of two 65k-triangle spheres | 0.24 s | 0.024 s | 10x |
| 200 holes in a plate | 0.67 s | 0.045 s | 15x |
| 200 holes, then a bevel on every sharp edge | 2.08 s | 0.046 s | 46x |
| subdivision, 8k to 520k faces | 0.81 s | 0.049 s | 17x |
| decimate 131k faces to 10 % | 0.42 s | 0.081 s | 5.2x |
| weld and recalculate normals, 131k | 0.14 s | 0.015 s | 9.4x |
| smart UV project, 8k faces | 0.007 s | 0.008 s | 0.9x |
| bake ten parts, four maps at 2048, GPU | 45.2 s | 4.25 s | 11x |
| still 1600x1152, 96 samples, denoised, GPU | 3.83 s | 3.47 s | 1.1x |
| still 400x288, 16 samples, denoised, GPU | 0.50 s | 0.077 s | 6.5x |
| still 400x288, 32 samples, CPU | 0.25 s | 0.21 s | 1.2x |

Blender is faster at some single steps on large meshes, such as the mirror, array, displace and simple deform modifiers, at unwrapping a closed ball without seams, and at `bmesh` loops
in Python. All jobs, the slower ones too: [BENCHMARKS.md](docs/BENCHMARKS.md).

**Same results?**
- 206 of 212 comparison cases (`tests/compare`) pass, among them pictures against Cycles, volumes and motion blur. The six that do not: the vertex order of UV spheres, corners of
  `ADJACENT_FACES` bake margins, and four cases of render passes that lie just outside the allowed difference at edges.
- 7,049 of 7,320 facts (`python/tests/compare.py`: meshes after operators, modifiers, rigs, animation) agree within tolerance. The rest are named in
  [known_differences.json](python/tests/known_differences.json).
- 147 of 147 Python tests pass. 3,000 random booleans of closed solids were checked by their volume: none was wrong.

## What it does not do
- Physics, sculpting, geometry nodes on meshes, compositing and video editing. A larger edition with these is being worked on in other branches and is not finished.
- EEVEE and Workbench are stood in for by the path tracer and the preview; both say so.
- Soft shapes blended from distance fields (`xen3d.sdf`) can show small dents where they meet; the check warns of folds there.
- Tested on Windows 11 and Ubuntu 24.04 with NVIDIA RTX cards. Other systems and graphics cards are untested.

## Build
Rust 1.99, a C compiler (for `ufbx`) and Python 3.13 with numpy. The GPU path tracer needs Vulkan ray queries; without them the CPU one is used.
```
cargo build --profile dist -p xen-cli -p xen-py --no-default-features
python tools/install.py
bin/xen doctor
```
`tools/install.py` copies the program to `bin/` and the Python module to `python/`. Keep the two folders side by side, or point `XEN_PYTHONPATH` at `python/`.
On Windows `python tools/package.py` makes a folder and a `.zip` with Python included, which run without installing anything.
The first GPU render on a machine waits for the driver to compile kernels: `xen gpu-prepare` does it ahead, and until then renders use the CPU.

Tests: `cargo test --release --workspace`, the files `python/tests/test_*.py`, and, with Blender installed, `python tests/compare/run.py` and `python python/tests/compare.py`.

## Licence
[Apache License 2.0](LICENSE). Notices: [NOTICE](NOTICE), [THIRD_PARTY.md](THIRD_PARTY.md). Parts of the renderer follow Cycles, which is under the same licence; no
GPL-licensed Blender code is included. Xen3D is an independent project, not affiliated with the Blender Foundation.
