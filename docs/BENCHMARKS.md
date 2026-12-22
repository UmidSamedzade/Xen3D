# Benchmarks

`tests/speed/jobs.py` run unchanged in Blender 5.2.1 and in Xen3D by `tests/compare/speed.py`: each job in its own process, best of the repeats inside a process, then the best of the rounds.

| Job | Blender s | Xen3D s | Faster by | Target | Same work? (Blender / Xen3D) | Machine busy |
|---|---|---|---|---|---|---|
| start-up to the first line of a script | 1.790 | 0.219 | 8.2x | 10x, not met | None / None | 24% |
| boolean of two 65k-triangle spheres | 0.454 | 0.028 | 16.4x | 10x, met | [33450, 33236] / [33449, 33236] | 4% |
| 200 holes in a plate | 1.763 | 0.061 | 28.7x | 10x, met | [10084, 5048] / [9608, 4836] | 4% |
| bevel of that result (boolean + bevel) | 3.622 | 0.072 | 50.4x | 10x, met | [40400, 35368] / [38496, 33728] | 13% |
| subsurf, 8k to 520k faces | 1.518 | 0.068 | 22.3x | 10x, met | [520194, 520192] / [520194, 520192] | 7% |
| decimate 131k faces to 10 % | 0.804 | 0.133 | 6.0x | 10x, not met | [13058, 25195] / [13058, 25160] | 4% |
| weld and recalculate normals, 131k | 0.186 | 0.042 | 4.5x | 10x, not met | 130562 / 130562 | 4% |
| smart UV project and pack, 8k faces | 0.013 | 0.006 | 2.1x | 5x, not met | 1 / 1 | 16% |
| GPU still 1600x1152, 96 spp, denoised | 7.203 | 4.549 | 1.6x | 1x, met | True / True | 19% |
| GPU still 400x288, 16 spp, denoised | 0.624 | 0.141 | 4.4x | 1x, met | True / True | 13% |
| CPU still 400x288, 32 spp | 0.706 | 0.479 | 1.5x | 1x, met | True / True | 3% |

## Conditions

- Intel64 Family 6 Model 141 Stepping 1, GenuineIntel; 16 threads; Windows. Measured 2026-12-22 21:41.
- Other programs used up to 24% of the processor while these ran. **These are provisional numbers from a busy machine**; both programs suffer, but not equally.
- `bevel_holes`: Xen3D keeps finished modifier results by their inputs. The job builds the boolean once while preparing, so Xen3D would only time the bevel; the number above adds the time of `bool_200_holes` so that both programs are charged for both steps.
- Counts differ where the programs lay out faces differently after a boolean; volume and area are compared by `tests/compare/run.py`.
- "GPU" is OptiX in Blender and Vulkan ray queries in Xen3D, on the same card.
