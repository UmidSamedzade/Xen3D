"""Makes the folder and zip that are handed out: the program, the Python packages, a Python with numpy to run them, and the guide for agents.

    python tools/package.py [release|dist] [--out DIR]

Run it with the Python that is to go in (python.org's, 3.11 or newer, with numpy). Whether the package is Xen3D or Xen3D Lite is asked of the built
module. Nothing is downloaded."""
import argparse, os, shutil, subprocess, sys, zipfile
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FULL_OPS = ('physics',); FULL_API = ('sim.py',)
# What of Python nobody here needs: tests, windows, the build tools.
STDLIB_OUT = {'test', 'idlelib', 'tkinter', 'turtledemo', 'ensurepip', 'site-packages', '__pycache__', 'lib2to3', 'venv', 'pydoc_data', '__phello__'}
DLLS_OUT = ('_test', '_ctypes_test', 'tcl', 'tk', '_tkinter', 'xxlimited', '_xx'); NUMPY_OUT = {'tests', '__pycache__', 'f2py', 'distutils', 'include', '_pyinstaller'}


def tree(a, b, out=(), keep=lambda p: True):
    for r, d, f in os.walk(a):
        d[:] = sorted(x for x in d if x not in out)
        for x in f:
            p = os.path.join(r, x)
            if x.endswith(('.pyc', '.pdb', '.lib', '.h', '.pyi', '.pxd', '.ico')) or not keep(p): continue
            q = os.path.join(b, os.path.relpath(p, a)); os.makedirs(os.path.dirname(q), exist_ok=True); shutil.copyfile(p, q)


BUNDLE = r'''
import sys, os, marshal, _imp, importlib.util, io, contextlib
dest, root = sys.argv[1:]
import bpy, bmesh, mathutils, xen3d.runner, xen3d.session, xen3d.mesh, xen3d.uv, xen3d.scene, xen3d.render, xen3d.io, xen3d.checks, xen3d.sdf, xen3d.bake, xen3d.build, xen3d.review, xen3d._sheet, numpy, traceback, json, re, random, math, tempfile, collections, dataclasses, pathlib, glob, argparse, subprocess, time
import numpy.linalg, numpy.random, importlib.readers
from bpy._ops import FILES
for f in FILES: __import__('bpy._ops.' + f)
table, blob = {}, []; at = 0
for name, m in sorted(sys.modules.items()):
    p = getattr(getattr(m, '__spec__', None), 'origin', None)
    if name == '__main__' or not p or not p.endswith('.py') or not os.path.abspath(p).lower().startswith(root.lower()): continue
    rel = os.path.relpath(p, root).replace('\\', '/')
    # Names of files in tracebacks are from the package's folder, not from where it was made.
    with open(p, 'rb') as f: text = f.read()
    b = marshal.dumps(compile(text, rel, 'exec', dont_inherit=True, optimize=0))
    table[m.__spec__.name] = (rel, hasattr(m, '__path__'), at, len(b), len(text), _imp.source_hash(1, text) if rel.startswith('python/') else None); blob.append(b); at += len(b)
t = marshal.dumps(table)
with open(dest, 'wb') as f: f.write(sys.version.encode() + b'\n' + len(t).to_bytes(4, 'little') + t + b''.join(blob))
print(len(table), 'modules in start.bin,', round((at + len(t)) / 1e6, 1), 'MB')
'''


def more(top, linux):
    "The pages that AGENTS.md sends to."
    src = os.path.join(ROOT, 'docs', 'lite'); os.makedirs(os.path.join(top, 'guide'), exist_ok=True)
    for f in sorted(os.listdir(src)):
        t = open(os.path.join(src, f), encoding='utf-8').read(); t = t.replace('Xen3D-Lite/xen.exe', 'Xen3D-Lite/xen').replace('C:/path/to', '/path/to') if linux else t; open(os.path.join(top, 'guide', f), 'w', encoding='utf-8', newline='\n').write(t)
def linux(a):
    """The Linux package can be made on Windows: marks of who may run a file are written into the archive. tools/package_linux.sh then adds Python."""
    import io, tarfile
    top = os.path.join(a.out, 'Xen3D-Lite-linux'); shutil.rmtree(top, ignore_errors=True); os.makedirs(top, exist_ok=True); src = os.path.join(ROOT, 'python')
    skip = {os.path.join(src, 'bpy', '_ops', f + '.py') for f in FULL_OPS} | {os.path.join(src, 'xen3d', f) for f in FULL_API}
    tree(src, os.path.join(top, 'python'), {'dev', 'tests', '__pycache__'}, lambda p: p not in skip and not p.endswith(('.pyd', '.so', '.dll', '.bin')))
    shutil.copyfile(os.path.join(a.linux, 'xen'), os.path.join(top, 'xen')); shutil.copyfile(os.path.join(a.linux, 'lib_xen3d.so'), os.path.join(top, 'python', '_xen3d.so'))
    for f in ('LICENSE', 'NOTICE', 'THIRD_PARTY.md'): shutil.copyfile(os.path.join(ROOT, f), os.path.join(top, f))
    g = open(os.path.join(ROOT, 'docs', 'AGENTS_LITE.md'), encoding='utf-8').read().replace('`xen.exe`', '`xen`').replace('Xen3D-Lite/xen.exe', 'Xen3D-Lite/xen').replace('C:/path/to', '/path/to')
    if a.own_python: g = g.replace('Nothing needs installing: Python 3 with\nnumpy is in `runtime/`.', 'It needs Python 3.11 or newer\nwith numpy on the PATH (or named in `XEN_PYTHON`).').replace("`runtime/` has only numpy; set `XEN_PYTHON` to a Python 3.11+ with numpy", "set `XEN_PYTHON` to the Python 3.11+ that has them and numpy")
    g = g.replace('| first GPU picture is slow |', '| `sheet`: no Vulkan driver was found | a machine without a graphics card needs Mesa: `apt install mesa-vulkan-drivers` (Fedora: `dnf install mesa-vulkan-drivers`); final renders go with `--engine cpu` |\n| first GPU picture is slow |')
    open(os.path.join(top, 'AGENTS.md'), 'w', encoding='utf-8', newline='\n').write(g); more(top, True)
    home = os.path.expanduser('~'); user = os.path.basename(home).encode(); bad = []
    for p in (os.path.join(top, 'xen'), os.path.join(top, 'python', '_xen3d.so')):
        b = open(p, 'rb').read()
        for h in (home, home.replace('\\', '/')): b = b.replace(h.encode(), h.encode()[:-len(user)] + b'x' * len(user))
        open(p, 'wb').write(b)
        if any(m.lower().encode() in b.lower() for m in (home, home.replace('\\', '/'))): bad.append(p)
    if bad: print('MENTIONS THIS USER:', bad)
    out = os.path.join(a.out, 'Xen3D-Lite-linux-x64.tar.gz')
    def mark(t):
        r = t.name.partition('/')[2]; t.uid = t.gid = 0; t.uname = t.gname = 'root'; t.mode = 0o755 if t.isdir() or r == 'xen' or r.endswith('.so') or '.so.' in r or r.startswith('runtime/bin/') else 0o644; return t
    with tarfile.open(out, 'w:gz', compresslevel=6) as o: o.add(top, 'Xen3D-Lite', filter=mark)
    print(out, f'{os.path.getsize(out) / 1e6:.0f} MB'); return 1 if bad else 0


def main():
    p = argparse.ArgumentParser(); p.add_argument('profile', nargs='?', default='dist'); p.add_argument('--out', default=os.path.join(ROOT, 'out', 'package')); p.add_argument('--linux', metavar='BUILD', help='package this Linux build of Lite instead, as a .tar.gz'); p.add_argument('--own-python', action='store_true', help='with --linux: say in the guide that the user brings Python; without it run tools/package_linux.sh next'); a = p.parse_args()
    if a.linux: return linux(a)
    if os.name != 'nt': sys.exit('this makes the Windows package; elsewhere use tools/install.py with your own Python')
    built = os.path.join(os.environ.get('CARGO_TARGET_DIR', os.path.join(ROOT, 'target')), a.profile); probe = os.path.join(a.out, 'probe'); shutil.rmtree(probe, ignore_errors=True); os.makedirs(probe)
    shutil.copyfile(os.path.join(built, '_xen3d.dll'), os.path.join(probe, '_xen3d.pyd')); lite = subprocess.run([sys.executable, '-c', 'import _xen3d; print(_xen3d.LITE)'], cwd=probe, env=dict(os.environ, PYTHONPATH=probe), capture_output=True, text=True, check=True).stdout.strip() == 'True'; shutil.rmtree(probe)
    name = 'Xen3D-Lite' if lite else 'Xen3D'; top = os.path.join(a.out, name); shutil.rmtree(top, ignore_errors=True); os.makedirs(top, exist_ok=True)
    if os.listdir(top): sys.exit(f'{top} is in use by another program')
    shutil.copyfile(os.path.join(built, 'xen.exe'), os.path.join(top, 'xen.exe'))
    # The packages, without what belongs to development or to the full version.
    src = os.path.join(ROOT, 'python'); skip = {os.path.join(src, 'bpy', '_ops', f + '.py') for f in FULL_OPS} | {os.path.join(src, 'xen3d', f) for f in FULL_API} if lite else set()
    tree(src, os.path.join(top, 'python'), {'dev', 'tests', '__pycache__'}, lambda p: p not in skip and not p.endswith(('.pyd', '.so', '.dll', '.bin'))); shutil.copyfile(os.path.join(built, '_xen3d.dll'), os.path.join(top, 'python', '_xen3d.pyd'))
    # Python itself.
    base = sys.base_prefix; run = os.path.join(top, 'runtime'); v = '%d%d' % sys.version_info[:2]; os.makedirs(run)
    for f in ('python.exe', 'python3.dll', f'python{v}.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'LICENSE.txt'): shutil.copyfile(os.path.join(base, f), os.path.join(run, f))
    tree(os.path.join(base, 'Lib'), os.path.join(run, 'Lib'), STDLIB_OUT); tree(os.path.join(base, 'DLLs'), os.path.join(run, 'DLLs'), (), lambda p: not os.path.basename(p).startswith(DLLS_OUT))
    import numpy; np = os.path.dirname(numpy.__file__); site = os.path.join(run, 'Lib', 'site-packages'); tree(np, os.path.join(site, 'numpy'), NUMPY_OUT)
    for f in os.listdir(os.path.dirname(np)):
        if f == 'numpy.libs' or f.startswith('numpy-') and f.endswith('.dist-info'): tree(os.path.join(os.path.dirname(np), f), os.path.join(site, f), {'__pycache__'}, lambda p: os.path.basename(p) not in ('direct_url.json', 'INSTALLER', 'REQUESTED', 'RECORD'))
    # This file makes the runtime independent of anything else installed; see Python's documentation on ._pth files.
    open(os.path.join(run, f'python{v}._pth'), 'w', newline='\n').write('Lib\nDLLs\nLib/site-packages\n../python\n')
    for f in ('LICENSE', 'NOTICE', 'THIRD_PARTY.md'): shutil.copyfile(os.path.join(ROOT, f), os.path.join(top, f))
    guide = open(os.path.join(ROOT, 'docs', 'AGENTS_LITE.md' if lite else 'GUIDE.md'), encoding='utf-8').read(); open(os.path.join(top, 'AGENTS.md'), 'w', encoding='utf-8', newline='\n').write(guide)
    if lite: more(top, False)
    py = os.path.join(run, 'python.exe'); start = os.path.join(top, 'python', 'xen_start.py'); r = subprocess.run([py, '-X', 'utf8', '-B', start, '-c', BUNDLE, os.path.join(top, 'python', 'start.bin'), top], cwd=a.out); r.check_returncode()
    # Nothing of the machine it was made on may go out.
    home = os.path.expanduser('~'); marks = {m.lower().encode() for m in (home, home.replace('\\', '/'), home.replace('\\', '\\\\'))}; bad = []; total = 0
    # The compiler writes the places of its source files into error messages: the user's folder gets another name of the same length.
    for p in (os.path.join(top, 'xen.exe'), os.path.join(top, 'python', '_xen3d.pyd')):
        b = open(p, 'rb').read()
        for h in (home, home.replace('\\', '/')): b = b.replace(h.encode(), (h[:-len(os.path.basename(home))] + 'x' * len(os.path.basename(home))).encode())
        open(p, 'wb').write(b)
    for r, d, f in os.walk(top):
        for x in f:
            p = os.path.join(r, x); b = open(p, 'rb').read(); total += len(b); low = b.lower()
            if any(m in low for m in marks): bad.append(os.path.relpath(p, top))
    if bad: print('MENTIONS THIS USER:', bad[:20])
    z = os.path.join(a.out, name + '-windows-x64.zip')
    with zipfile.ZipFile(z, 'w', zipfile.ZIP_DEFLATED, compresslevel=6) as o:
        for r, d, f in os.walk(top):
            for x in sorted(f): p = os.path.join(r, x); o.write(p, os.path.join(name, os.path.relpath(p, top)))
    print(top, f'{total / 1e6:.0f} MB;', z, f'{os.path.getsize(z) / 1e6:.0f} MB'); return 1 if bad else 0


if __name__ == '__main__': sys.exit(main())
