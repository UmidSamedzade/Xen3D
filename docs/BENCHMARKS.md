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
| GPU still 1600x1152, 96 spp, denoised | 7.165 | 4.590 | 1.6x | 1x, met | True / True | 3% |
| GPU still 400x288, 16 spp, denoised | 0.622 | 0.145 | 4.3x | 1x, met | True / True | 11% |
| CPU still 400x288, 32 spp | 0.708 | 0.458 | 1.5x | 1x, met | True / True | 3% |

## Conditions

- Intel64 Family 6 Model 141 Stepping 1, GenuineIntel; 16 threads; Windows. Measured 2026-12-22 23:08.
- Other programs used up to 17% of the processor while these ran. **These are provisional numbers from a busy machine**; both programs suffer, but not equally.
- `bevel_holes`: Xen3D keeps finished modifier results by their inputs. The job builds the boolean once while preparing, so Xen3D would only time the bevel; the number above adds the time of `bool_200_holes` so that both programs are charged for both steps.
- Counts differ where the programs lay out faces differently after a boolean; volume and area are compared by `tests/compare/run.py`.
- "GPU" is OptiX in Blender and Vulkan ray queries in Xen3D, on the same card.
