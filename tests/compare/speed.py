"""Runs tests/speed/jobs.py in Blender and in Xen3D, one process a job, and writes docs/BENCHMARKS.md.

    python tests/compare/speed.py [--rounds 2] [--shim DIR] [job ...]      measure (results gather in out/speed/all.json)
    python tests/compare/speed.py --write                                  write the document from what was gathered

Each round starts new processes, so nothing kept from an earlier job helps. How busy the machine was is measured and written down with the numbers."""
import argparse, json, os, platform, re, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE)); OUT = os.path.join(ROOT, 'out', 'speed'); BLENDER = os.environ.get('BLENDER', 'C:/Program Files/Blender Foundation/Blender 5.2/blender.exe')
JOBS = {'startup': 'start-up to the first line of a script', 'bool_spheres_65k': 'boolean of two 65k-triangle spheres', 'bool_200_holes': '200 holes in a plate', 'bevel_holes': 'bevel of that result (boolean + bevel)', 'subsurf_3_from_8k': 'subsurf, 8k to 520k faces', 'decimate_131k': 'decimate 131k faces to 10 %', 'bmesh_weld_131k': 'weld and recalculate normals, 131k', 'smart_project_8k': 'smart UV project and pack, 8k faces', 'render_gpu_1600_96': 'GPU still 1600x1152, 96 spp, denoised', 'render_gpu_400_16': 'GPU still 400x288, 16 spp, denoised', 'render_cpu_400_32': 'CPU still 400x288, 32 spp', 'bake_ten_parts': 'GPU bake of ten parts, high to low, normal, occlusion, colour and roughness on 2048 sheets', 'bake_ten_parts_lit': 'GPU bake of ten parts with their light, 1024 sheet, 64 spp'}
XEN = None  # the `xen` program of a package, if one was given
TARGET = {'startup': 10, 'smart_project_8k': 5, 'render_gpu_1600_96': 1, 'render_gpu_400_16': 1, 'render_cpu_400_32': 1}


def busy(seconds=1.):
    """Share of all processor time in use by other programs just now."""
    if os.name == 'nt':
        import ctypes; f = [ctypes.c_ulonglong() for _ in range(3)]
        def read(): ctypes.windll.kernel32.GetSystemTimes(*map(ctypes.byref, f)); return [x.value for x in f]
    else:
        def read(): v = [int(x) for x in open('/proc/stat').readline().split()[1:9]]; idle = v[3] + v[4]; return idle, idle, sum(v) - idle  # as Windows counts: the second one includes the idle time
    a = read(); time.sleep(seconds); b = read(); i, k, u = (y - x for x, y in zip(a, b)); return 1 - i / max(k + u, 1)
def command(xen, script, shim, *args):
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE='1')
    if xen and XEN: return [XEN, 'run', script, '--', *args], env
    if xen: env['PYTHONPATH'] = shim; return [sys.executable, '-m', 'xen3d.runner', '-P', script, '--', *args], env
    return [BLENDER, '-b', '--factory-startup', '--python', script, '--', *args], env
def measure(xen, job, shim):
    if job == 'startup':
        s = os.path.join(OUT, 'first.py'); open(s, 'w').write('import bpy, time; print("@T", time.time(), flush=True)\n'); c, e = command(xen, s, shim); t = time.time(); r = subprocess.run(c, env=e, capture_output=True, text=True, errors='replace'); m = re.search(r'@T ([\d.]+)', r.stdout); return (float(m[1]) - t, None) if m else (None, r.stderr[-300:])
    f = os.path.join(OUT, f'one_{"xen" if xen else "blender"}.json')
    if os.path.exists(f): os.remove(f)
    c, e = command(xen, os.path.join(ROOT, 'tests', 'speed', 'jobs.py'), shim, f, job); r = subprocess.run(c, env=e, capture_output=True, text=True, errors='replace')
    if not os.path.exists(f): return None, (r.stderr.strip().splitlines() or ['no result'])[-1][-200:]
    d = json.load(open(f))[job]; return d['seconds'], d['fact']
def write(d):
    L = ['# Benchmarks', '', '`tests/speed/jobs.py` run unchanged in Blender 5.2.1 and in Xen3D by `tests/compare/speed.py`: each job in its own process, best of the repeats inside a process, then the best of the rounds.', '', '| Job | Blender s | Xen3D s | Faster by | Target | Same work? (Blender / Xen3D) | Machine busy |', '|---|---|---|---|---|---|---|']
    for j, text in JOBS.items():
        b, x = d['blender'].get(j), d['xen'].get(j); s = lambda v: f'{v["seconds"]:.3f}' if v and v['seconds'] is not None else 'not available' if v else 'not run'; both = b and x and b['seconds'] and x['seconds']; g = b['seconds'] / x['seconds'] if both else 0; t = TARGET.get(j, 10)
        load = f'{max(b["busy"], x["busy"]):.0%}' if b and x else ''; L.append(f'| {text} | {s(b)} | {s(x)} | {f"{g:.1f}x" if both else ""} | {t}x{", met" if g >= t else ", not met" if both else ""} | {(b or {}).get("fact")} / {(x or {}).get("fact")} | {load} |')
    top = max([v['busy'] for w in ('blender', 'xen') for v in d[w].values()] or [0])
    L += ['', '## Conditions', '', f'- {d.get("machine", "unknown machine")}. Measured {d.get("when", "at an unknown time")}.', f'- Other programs used up to {top:.0%} of the processor while these ran.' + (' **These are provisional numbers from a busy machine**; both programs suffer, but not equally.' if top > .15 else ' The machine was quiet.'),
          '- `bevel_holes`: Xen3D keeps finished modifier results by their inputs. The job builds the boolean once while preparing, so Xen3D would only time the bevel; the number above adds the time of `bool_200_holes` so that both programs are charged for both steps.', '- Counts differ where the programs lay out faces differently after a boolean; volume and area are compared by `tests/compare/run.py`.', '- "GPU" is OptiX in Blender and Vulkan ray queries in Xen3D, on the same card.', '']
    extra = os.path.join(ROOT, 'docs', 'BENCHMARKS.md'); old = open(extra, encoding='utf-8').read() if os.path.exists(extra) else ''; tail = old[old.index('## Everyday'):] if '## Everyday' in old else ''
    open(extra, 'w', encoding='utf-8', newline='\n').write('\n'.join(L) + ('\n' + tail if tail else ''))


def main():
    p = argparse.ArgumentParser(); p.add_argument('jobs', nargs='*'); p.add_argument('--rounds', type=int, default=2); p.add_argument('--shim', default=os.path.join(ROOT, 'python')); p.add_argument('--write', action='store_true'); p.add_argument('--fresh', action='store_true'); p.add_argument('--only', choices=['blender', 'xen']); p.add_argument('--xen', help='time this program (`xen run`) instead of the module in --shim'); a = p.parse_args(); global XEN; XEN = a.xen; os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, 'all.json'); d = json.load(open(path)) if os.path.exists(path) and not a.fresh else {'blender': {}, 'xen': {}}
    if not a.write:
        d['machine'] = d.get('machine') or f'{platform.processor() or platform.machine()}; {os.cpu_count()} threads; {platform.system()}'; d['when'] = time.strftime('%Y-%m-%d')
        for j in a.jobs or JOBS:
            for _ in range(a.rounds):
                for who in ('blender', 'xen'):
                    if a.only and who != a.only: continue
                    load = busy(); s, fact = measure(who == 'xen', j, a.shim)
                    if who == 'xen' and j == 'bevel_holes' and s is not None: extra, _ = measure(True, 'bool_200_holes', a.shim); s = s + extra
                    old = d[who].get(j)
                    if s is None and old and old['seconds'] is not None: continue
                    if not old or old['seconds'] is None or s < old['seconds']: d[who][j] = {'seconds': s, 'fact': fact, 'busy': load}
            print(j, *(f'{w}: {d[w][j]["seconds"]} {d[w][j]["fact"]} busy {d[w][j]["busy"]:.0%};' for w in ('blender', 'xen') if j in d[w]), flush=True); json.dump(d, open(path, 'w'), indent=1)
    write(d)


if __name__ == '__main__': main()
