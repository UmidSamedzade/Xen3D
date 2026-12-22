# Xen3D plan

A headless-first 3D creation engine in Rust, made for AI agents. It replaces Blender in agent workflows: modelling
from code, booleans/bevels, UVs, node materials, baking, path-traced pictures, rigs, and FBX/OBJ/glTF exchange.

## 1. What the evidence says (surveyed 2026-12-22)

153 unique `bpy` scripts written by agents were counted, and four agent sessions that model with Blender were asked.

| Need | Evidence (scripts using it) |
|---|---|
| Agents write Python + numpy, never click | numpy 66, `foreach_set` 51, `from_pydata` 33 |
| Path-traced stills are the way work is checked | Cycles 37, Workbench 9, EEVEE 6; `render.render` 29; area lights 25 |
| Modifiers | SUBSURF 21, ARMATURE 12, BEVEL 5, BOOLEAN 5, WEIGHTED_NORMAL 4, WIREFRAME 3; one each of REMESH, SMOOTH, DECIMATE, DATA_TRANSFER, SURFACE_DEFORM, SOLIDIFY |
| bmesh ops | remove_doubles 8, recalc_face_normals 7, dissolve_degenerate 7, delete 6, triangulate 5, dissolve_limit 4, reverse_faces 4 |
| Shader nodes | ImageTexture 26, Principled 17, Emission 16, Mix 16, NormalMap 15, Math 13, MapRange 12, Noise 8, Bump 8, AO 5, Bevel 3, Hair 3 |
| Baking high to low | `object.bake` 10 (NORMAL 6, EMIT 4), selected-to-active with cage extrusion |
| Files | FBX import 11, glTF import 10, OBJ import 7, .blend open/save 34 |
| Rigging | armature edit bones, vertex groups 21, shape keys 16, drivers 10, keyframes 10, CHILD_OF / ARMATURE / COPY_* / IK constraints |
| Spatial queries | BVHTree 18, KDTree 3, `mathutils.noise` 20 |

What the sessions asked for beyond Blender: UV packing that needs no hand-written packer; choosing which way a joint bends;
many poses/views in one call; gap, volume and orientation checks.

## 2. What "replaces Blender" means here

Acceptance is measured against Blender 5.2.1 installed on this PC, not asserted:

- **A. Existing scripts run.** `xen run script.py -- args` takes the place of `blender -b --python script.py -- args`.
- **B. Geometry matches.** Same inputs give the same volume, area, bounds, manifoldness and (where defined) topology.
- **C. Pictures match.** Same scene, high samples: small error against Cycles, no NaN, fireflies, black pixels, acne or seams.
- **D. It is faster** end to end: start-up, build, bake, render. Timings are recorded with the comparisons.
- **E. It is better for agents**: a native API, mesh lint, contact sheets, measured views, errors that say how to fix the call, MCP.

**Out of scope for v1, stated plainly**: sculpt/paint brushes, video editing, compositor, fluid/cloth/rigid-body simulation,
grease pencil, motion tracking, third-party add-ons, and Blender's own UI. Geometry nodes: only the subset found in scripts.
Writing real `.blend` files is out; reading them is in.

## 3. Architecture

```
 python scripts (bpy / bmesh / mathutils shim)   native `xen3d` API     MCP client     viewer
            \_____________________________|_____________|______________/
                                    xen-py (pyo3)     xen-cli
                                          |
   xen-eval (depsgraph: drivers, animation, constraints, modifiers -> EvalScene)
      |          |           |            |            |
  xen-mesh   xen-modify   xen-bool      xen-uv      xen-anim
      \__________\___________|____________/____________/
                          xen-core  (Document, Mesh, NodeTree, schema)
                          /     |      \
                   xen-io   xen-shade   xen-blend
                              /    \
                      xen-render   xen-gpu
```

| Crate | Holds |
|---|---|
| xen-core | Data model, attributes, ids, schema defaults dumped from Blender, EvalScene. **Frozen interface.** |
| xen-mesh | bmesh-style kernel ops, primitives, loft/revolve/sweep, normals, BVH/KD queries, mesh lint |
| xen-modify | bevel, subsurf, solidify, decimate, remesh, mirror, array, wireframe, smooth, weighted normal, data transfer, ... |
| xen-bool | exact-arithmetic boolean arrangement; keeps polygons, materials, UVs and attributes; accepts non-manifold input |
| xen-uv | smart project, unwrap (angle based / conformal), pack, average scale, stretch, MikkTSpace |
| xen-anim | F-curves, drivers, armatures, constraints, IK, skinning, shape keys, automatic weights |
| xen-eval | one entry: Document + frame -> EvalScene; caching, parallel |
| xen-io | OBJ, PLY, STL, glTF/GLB, FBX in and out, images (PNG/JPG/TGA/HDR/EXR), `.xen` |
| xen-blend | reads real `.blend` files through their embedded DNA |
| xen-shade | node graph -> typed IR -> CPU interpreter and WGSL, one semantics for both |
| xen-render | CPU path tracer (the reference), denoise, view transforms, baking |
| xen-gpu | wgpu: hardware ray-query path tracer, raster preview, GPU bake |
| xen-py | Python extension `_xen3d` + packages `xen3d`, `bpy`, `bmesh`, `mathutils`, `bpy_extras` |
| xen-cli | `xen run / render / info / check / convert / view / mcp / doctor` |

### Decisions
- **Data model follows Blender's semantics** (Z up, metres, corner-domain UVs, named attributes, socket names), so scripts and
  knowledge carry over. The mesh is structure-of-arrays, the same layout `foreach_get/set` exposes, so numpy copies are memcpys.
- **Property defaults come from data**: `schema/*.json` is dumped from Blender 5.2.1 by `tools/dump_schema.py`. A property that is
  known but not implemented must warn once by name; an unknown one must raise. Nothing is silently ignored.
- **CPU renderer is ground truth**; the GPU one must agree with it. Both consume the same shader IR.
- **Hardware ray tracing** through wgpu ray queries on Vulkan (verified present: RTX 3060). Without it, the CPU path is used.
- **Booleans are our own**: Manifold needs a C++/TBB build that fails here and rejects non-manifold input.
- **`.blend` files are never overwritten.** Saving `x.blend` from a script writes `x.xen` beside it; opening `x.blend` prefers the
  sibling `x.xen` when it is newer, else imports the real `.blend`.
- **No GPL code is copied.** Cycles' kernel is Apache-2.0 and may be ported with attribution in NOTICE. Blender's GPL sources
  (bevel, bmesh, modifiers) may not be: work from papers, documented behaviour and measured output.

## 4. Quality rules (every crate)
1. No stubs, `todo!()`, skipped tests or silent fallbacks. Unsupported means a clear error naming the feature.
2. Library code does not panic on bad input: return `XenError` with what was wrong and how to fix it.
3. Deterministic: same input, same output, whatever the thread count.
4. Tests check numbers with known answers (volumes, areas, Euler characteristic, furnace tests), plus property tests on random input.
5. Measured performance: a bench or timing for each hot path; rayon where it pays; no quadratic loops over mesh elements.
6. `cargo clippy` clean, no `unsafe` without a `// SAFETY:` line.

## 5. Phases
1. **Foundation**: schema dump, xen-core, contracts, workspace.
2. **Wave 1** (parallel, one owner a crate): mesh, modify, bool, uv, io, fbx, blend, shade, render, gpu, anim+eval.
3. **Wave 2**: Python bindings and native API, bpy shim, CLI + MCP, viewer, comparison harness.
4. **Integration**: run real production scripts on copies; compare with Blender.
5. **Hardening**: fix every mismatch, fuzz, visual inspection of pictures, performance, docs, agent guide.

## 6. Acceptance suite (`tests/compare`)
| Test | Blender 5.2.1 against Xen3D | Pass |
|---|---|---|
| Booleans, bevels, subsurf | volume, area, bounds, open edges | 0.1 % (bevel 0.5 %), 0 open edges |
| Materials | sphere grid of every supported node, 1024+ spp | mean relative error under 2 % |
| Lighting | area/sun/point/spot, world, DOF, ortho | under 2 % |
| Bake | normal and emit, high to low | mean normal error under 1 degree |
| Import | FBX/glTF/OBJ/.blend scene | positions, normals, weights, bones within 1e-4 |
| Scripts | five production build/bake/render scripts | runs unchanged; pictures inspected by eye |
| Speed | the same jobs | reported as measured, faster or not |

## 7. Speed targets
Same machine, same job, same output quality; measured by `tests/speed/jobs.py`, which runs unchanged in Blender and in Xen3D.

| Job | Target against Blender 5.2.1 |
|---|---|
| Start-up to first line of script | 10x |
| Booleans, bevels, weld, subsurf, decimate | 10x |
| UV unwrap and pack | 5x, with more of the sheet used |
| View sheet for checking work (preview quality, 8 views) | under 1 second in total |
| Path-traced still, equal noise | 1x or better; RTX hardware is already near its limit in Cycles/OptiX, so savings come from set-up, sync and denoising |
| High-to-low bake | 10x |

**Invariant**: no speed-up may change results beyond the tolerances in section 6. Where a target is not met, the profile showing the limit is
written into `docs/BENCHMARKS.md` with the number actually reached.
