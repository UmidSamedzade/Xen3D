# Benchmarks

`tests/speed/jobs.py` run unchanged in Blender 5.2.1 and in Xen3D by `tests/compare/speed.py`: each job in its own process, best of the repeats inside a process, then the best of the rounds.

| Job | Blender s | Xen3D s | Faster by | Target | Same work? (Blender / Xen3D) | Machine busy |
|---|---|---|---|---|---|---|
| start-up to the first line of a script | 1.900 | 0.132 | 14.4x | 10x, met | None / None | 12% |
| boolean of two 65k-triangle spheres | 0.466 | 0.029 | 16.3x | 10x, met | [33450, 33236] / [33449, 33236] | 12% |
| 200 holes in a plate | 1.812 | 0.064 | 28.5x | 10x, met | [10084, 5048] / [9608, 4836] | 10% |
| bevel of that result (boolean + bevel) | 3.711 | 0.072 | 51.5x | 10x, met | [40400, 35368] / [38496, 33728] | 17% |
| subsurf, 8k to 520k faces | 1.575 | 0.076 | 20.8x | 10x, met | [520194, 520192] / [520194, 520192] | 12% |
| decimate 131k faces to 10 % | 0.815 | 0.134 | 6.1x | 10x, not met | [13058, 25195] / [13058, 25160] | 10% |
| weld and recalculate normals, 131k | 0.182 | 0.040 | 4.5x | 10x, not met | 130562 / 130562 | 5% |
| smart UV project and pack, 8k faces | 0.013 | 0.006 | 2.3x | 5x, not met | 1 / 1 | 6% |
| GPU still 1600x1152, 96 spp, denoised | 7.165 | 2.671 | 2.7x | 1x, met | True / True | 35% |
| GPU still 400x288, 16 spp, denoised | 0.622 | 0.093 | 6.7x | 1x, met | True / True | 37% |
| CPU still 400x288, 32 spp | 0.708 | 0.458 | 1.5x | 1x, met | True / True | 3% |
| GPU bake of ten parts, high to low, normal, occlusion, colour and roughness on 2048 sheets | 78.461 | 5.437 | 14.4x | 10x, met | [[0.5, 0.498, 0.999], [0.813, 0.813, 0.813], [0.355, 0.303, 0.259], [0.434, 0.434, 0.434]] / [[0.5, 0.498, 0.999], [0.84, 0.84, 0.84], [0.366, 0.312, 0.266], [0.447, 0.447, 0.447]] | 37% |
| GPU bake of ten parts with their light, 1024 sheet, 64 spp | 48.158 | 1.472 | 32.7x | 10x, met | [[0.133, 0.114, 0.096]] / [[0.141, 0.121, 0.102]] | 97% |

## Conditions

- Intel64 Family 6 Model 141 Stepping 1, GenuineIntel; 16 threads; Windows. Measured 2026-12-23 14:38.
- Other programs used up to 97% of the processor while these ran. **These are provisional numbers from a busy machine**; both programs suffer, but not equally.
- `bevel_holes`: Xen3D keeps finished modifier results by their inputs. The job builds the boolean once while preparing, so Xen3D would only time the bevel; the number above adds the time of `bool_200_holes` so that both programs are charged for both steps.
- Counts differ where the programs lay out faces differently after a boolean; volume and area are compared by `tests/compare/run.py`.
- "GPU" is OptiX in Blender and Vulkan ray queries in Xen3D, on the same card.


## Everyday jobs, Xen3D Lite

Milliseconds inside a running program, Blender 5.2.1 beside the packaged Lite build on the same PC (2026-12-23). Slower ones are listed too.

| Job | Blender | Xen3D | |
|---|---|---|---|
| new mesh 131k faces from lists | 209.5 | 90.9 | 2.3x |
| smart uv 131k | 272.9 | 55.6 | 4.9x |
| unwrap 8k | 69.9 | 302.3 | 0.2x |
| edit bevel 8k | 142.9 | 25.2 | 5.7x |
| edit subdivide 131k | 727.2 | 152.9 | 4.8x |
| edit extrude 131k | 423.2 | 127.4 | 3.3x |
| edit inset 8k individual | 23.6 | 18.2 | 1.3x |
| edit triangulate 131k | 212.2 | 24.3 | 8.7x |
| solidify 131k | 17.9 | 15.0 | 1.2x |
| mirror 131k | 15.4 | 37.6 | 0.4x |
| array 131k | 8.9 | 22.7 | 0.4x |
| triangulate 131k | 77.7 | 13.9 | 5.6x |
| weld 131k | 35.7 | 18.7 | 1.9x |
| remesh 131k | 126.9 | 112.4 | 1.1x |
| smooth 131k | 18.0 | 6.6 | 2.7x |
| wireframe 131k | 320.2 | 67.7 | 4.7x |
| screw 131k | 526.0 | 288.8 | 1.8x |
| simple_deform 131k | 0.8 | 2.8 | 0.3x |
| displace 131k | 0.5 | 6.9 | 0.1x |
| weighted_normal 131k | 65.7 | 12.8 | 5.2x |
| bmesh python loop 8k | 3.1 | 8.2 | 0.4x |
| 200 cube operators | 569.5 | 35.7 | 15.9x |
| 100 node materials | 12.4 | 8.4 | 1.5x |
| save .blend | 8.0 | 3.4 | 2.4x |
| export glb | 201.0 | 6.5 | 31.1x |
| export obj | 4.1 | 7.8 | 0.5x |
| open .blend | 17.4 | 1.3 | 13.9x |

`unwrap 8k` is a closed ball without seams, which Xen3D cuts by itself first and Blender does not. A new process takes about 75 ms to `import bpy` and about 150 ms for `xen run` with one operator (numpy is loaded for it).
