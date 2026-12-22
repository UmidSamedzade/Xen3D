# Xen3D

A headless 3D creation engine in Rust, made for AI agents. It models, checks, unwraps, bakes, renders, rigs and exchanges files from code, with no
window to drive, no modes and no hidden selection. Much of what runs in Blender's Python runs here, and `xen run` starts in a third of a second.

![A drilled, bevelled bracket with an orange knob, path traced](docs/bracket.png)

This picture, its six-view sheet and a `.glb` come from [examples/bracket.py](examples/bracket.py) in about six seconds.

- **Existing `bpy` scripts**: a compatibility layer with `bpy`, `bmesh` and `mathutils`. What it covers, and what it does not, is listed in
  [SHIM_COVERAGE.md](docs/SHIM_COVERAGE.md). Anything unsupported raises an error with its name rather than being skipped.
- **A native Python API** of functions on explicit values: [the guide](docs/GUIDE.md).
- **A command line and an MCP server** for agents, and a viewer for people.
- **CPU and GPU path tracers** that share one material compiler, compared with Cycles.
- **Reads** `.blend`, FBX, glTF, OBJ, PLY and STL. **Writes** all of these but `.blend`; `xen convert part.xen part.blend` uses an installed Blender for that.

## Compared with Blender 5.2.1
Of 146 comparison cases (`tests/compare`), 143 pass. The three that do not: vertex order of `create_uvsphere`, corners of `ADJACENT_FACES` bake
margins, and denoising at 16 samples, where outlines stay slightly stepped.

| Job | Blender | Xen3D | Faster by |
|---|---|---|---|
| start-up of the Python module to the first line of a script | 1.90 s | 0.13 s | 14x |
| 200 holes in a plate | 1.81 s | 0.064 s | 28x |
| bevel of that result (boolean and bevel) | 3.71 s | 0.072 s | 51x |
| subdivision, 8k to 520k faces | 1.58 s | 0.076 s | 21x |
| decimate 131k faces to 10 % | 0.82 s | 0.134 s | 6x |
| GPU still, 1600x1152, 96 samples, denoised | 7.17 s | 4.59 s | 1.6x |

All jobs, with the machine and the targets that were missed: [BENCHMARKS.md](docs/BENCHMARKS.md).

## What it does not do
- Sculpting, physics simulation, video editing, compositing, geometry nodes on meshes, the SKIN and LATTICE modifiers.
- Rendering of volumes and motion blur.
- EEVEE and Workbench are stood in for by the path tracer and the preview; both say so.
- Built and tested on Windows with an NVIDIA RTX card only. Other systems are untested.

## Build
Rust 1.99, a C compiler (for `ufbx`) and Python 3.13 with numpy. The GPU path tracer needs Vulkan ray queries; without them the CPU one is used.
```
cargo build --profile dist -p xen-cli -p xen-py
python tools/install.py
bin/xen doctor
```
`tools/install.py` copies the program to `bin/` and the Python module to `python/`. Keep the two folders side by side, or point `XEN_PYTHONPATH` at `python/`.
The first GPU render on a machine waits for the driver to compile kernels: `xen gpu-prepare` does it ahead (about 15 s), and until then renders use the CPU.

Tests: `cargo test --release --workspace`, `python python/tests/test_xen3d.py`, and, with Blender installed, `python tests/compare/run.py`.

## Licence
[Apache License 2.0](LICENSE). Notices: [NOTICE](NOTICE), [THIRD_PARTY.md](THIRD_PARTY.md). Parts of the renderer follow Cycles, which is under the same licence; no
GPL-licensed Blender code is included. Xen3D is an independent project, not affiliated with the Blender Foundation.
