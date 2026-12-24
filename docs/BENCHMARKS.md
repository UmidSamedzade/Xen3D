# Benchmarks

`tests/speed/jobs.py` run unchanged in Blender 5.2.1 and in Xen3D by `tests/compare/speed.py`: each job in its own process, best of the repeats inside a process, then the best of the rounds.

| Job | Blender s | Xen3D s | Faster by | Target | Same work? (Blender / Xen3D) | Machine busy |
|---|---|---|---|---|---|---|
| start-up to the first line of a script | 0.268 | 0.035 | 7.6x | 10x, not met | None / None | 1% |
| boolean of two 65k-triangle spheres | 0.238 | 0.024 | 10.1x | 10x, met | [33450, 33236] / [33449, 33236] | 1% |
| 200 holes in a plate | 0.672 | 0.045 | 15.0x | 10x, met | [10084, 5048] / [9608, 4836] | 1% |
| bevel of that result (boolean + bevel) | 2.429 | 0.049 | 49.6x | 10x, met | [40400, 35368] / [38496, 33728] | 1% |
| subsurf, 8k to 520k faces | 0.809 | 0.049 | 16.7x | 10x, met | [520194, 520192] / [520194, 520192] | 1% |
| decimate 131k faces to 10 % | 0.422 | 0.081 | 5.2x | 10x, not met | [13058, 25195] / [13058, 25160] | 1% |
| weld and recalculate normals, 131k | 0.137 | 0.015 | 9.4x | 10x, not met | 130562 / 130562 | 1% |
| smart UV project and pack, 8k faces | 0.007 | 0.008 | 0.9x | 5x, not met | 1 / 1 | 1% |
| GPU still 1600x1152, 96 spp, denoised | 3.830 | 3.472 | 1.1x | 1x, met | True / True | 1% |
| GPU still 400x288, 16 spp, denoised | 0.501 | 0.077 | 6.5x | 1x, met | True / True | 0% |
| CPU still 400x288, 32 spp | 0.251 | 0.210 | 1.2x | 1x, met | True / True | 1% |
| GPU bake of ten parts, high to low, normal, occlusion, colour and roughness on 2048 sheets | 45.245 | 4.246 | 10.7x | 10x, met | [[0.5, 0.498, 0.999], [0.813, 0.813, 0.813], [0.355, 0.303, 0.259], [0.434, 0.434, 0.434]] / [[0.5, 0.498, 0.999], [0.836, 0.836, 0.836], [0.365, 0.311, 0.265], [0.445, 0.445, 0.445]] | 0% |
| GPU bake of ten parts with their light, 1024 sheet, 64 spp | not run | not run |  | 10x | None / None |  |

## Conditions

- Intel Core Ultra 9 275HX, 24 threads, 30 GB; NVIDIA RTX 5070 Laptop, driver 595.112.07; Ubuntu 24.04.5, power profile "balanced", on mains; Xen3D Lite 0.6.6 as packaged, run with `xen run`. Measured 2026-12-24.
- Other programs used up to 1% of the processor while these ran. The machine was quiet.
- `bevel_holes`: Xen3D keeps finished modifier results by their inputs. The job builds the boolean once while preparing, so Xen3D would only time the bevel; the number above adds the time of `bool_200_holes` so that both programs are charged for both steps.
- Counts differ where the programs lay out faces differently after a boolean; volume and area are compared by `tests/compare/run.py`.
- "GPU" is OptiX in Blender and Vulkan ray queries in Xen3D, on the same card.

## Everyday jobs

`tests/speed/everyday.py`: milliseconds inside a running program, the best of three processes, on the same laptop and day. Slower ones are listed too: below 1x Blender is faster.

| Job | Blender | Xen3D | Faster by |
|---|---|---|---|
| new mesh 131k faces from lists | 134.4 | 52.2 | 2.6x |
| smart uv 131k | 182.1 | 36.2 | 5.0x |
| unwrap 8k | 50.9 | 193.7 | 0.3x |
| edit bevel 8k | 93.0 | 16.6 | 5.6x |
| edit subdivide 131k | 488.2 | 106.2 | 4.6x |
| edit extrude 131k | 307.0 | 75.6 | 4.1x |
| edit inset 8k individual | 12.3 | 10.3 | 1.2x |
| edit triangulate 131k | 137.7 | 20.4 | 6.8x |
| solidify 131k | 8.5 | 11.2 | 0.8x |
| mirror 131k | 11.0 | 26.3 | 0.4x |
| array 131k | 7.4 | 17.9 | 0.4x |
| triangulate 131k | 50.0 | 12.1 | 4.1x |
| weld 131k | 30.8 | 14.6 | 2.1x |
| remesh 131k | 57.0 | 72.8 | 0.8x |
| smooth 131k | 11.7 | 4.1 | 2.9x |
| wireframe 131k | 212.6 | 43.6 | 4.9x |
| screw 131k | 239.8 | 175.1 | 1.4x |
| simple_deform 131k | 0.5 | 3.2 | 0.2x |
| displace 131k | 0.3 | 5.4 | 0.1x |
| weighted_normal 131k | 34.8 | 8.4 | 4.2x |
| bmesh python loop 8k | 1.6 | 4.7 | 0.3x |
| 200 cube operators | 265.7 | 18.4 | 14.4x |
| 100 node materials | 7.8 | 3.7 | 2.1x |
| save .blend | 3.2 | 1.3 | 2.4x |
| export glb | 96.3 | 2.0 | 47.0x |
| export obj | 0.6 | 3.4 | 0.2x |
| open .blend | 9.8 | 0.6 | 17.3x |

- `save .blend`: Xen3D Lite writes its own `.xen` instead; it reads `.blend` files but never writes them.
- `unwrap 8k` is a closed ball without seams, which Xen3D cuts by itself first and Blender does not.
- The jobs above repeat the same input. Boolean and bevel once more with an input that is a little different every time, so that no kept result can help: Blender 2.08 s, Xen3D 0.046 s, 46x;
  the very first run in a new process takes Xen3D 0.08 to 0.10 s and Blender 2.54 s.
- The baked pictures of `GPU bake of ten parts` differ from Blender's by up to 3 % in mean brightness.
- Numbers of earlier versions, measured on another PC, are in this file's history and do not compare with these.
