"""Runs scripts written for `blender -b`: `python -m xen3d.runner [Blender's arguments]`.

    file.blend | file.xen          open a file
    -P FILE, --python-expr CODE    run a script or code
    --python-exit-code N           exit code when a script raises (1 if not given)
    -o PATH -F FORMAT -E ENGINE -s N -e N -j N      render settings; must stand before -f or -a
    -f N[,N|a..b]  -a              render frames, or the whole animation
    -- ...                         everything after this is for the script

Arguments are handled from left to right, as Blender does.
"""
import os, sys


def run_script(path, argv=(), blend=None):
    """Runs a script file with sys.argv as Blender sets it; `argv` is what would follow `--`. Exceptions propagate."""
    from . import session
    if blend is not None: session.open(blend)
    sys.argv = ['blender', '-b', *([os.fspath(blend)] if blend is not None else []), '--python', os.fspath(path), *(['--', *map(str, argv)] if argv else [])]
    _script(os.fspath(path))


def _script(path):
    if not os.path.isfile(path): raise SystemExit(f'xen: {path}: no such file')
    path = os.path.abspath(path)
    with open(path, 'rb') as f: code = compile(f.read(), path, 'exec')
    folder = os.path.dirname(path); added = folder not in sys.path
    if added: sys.path.insert(0, folder)
    main = sys.modules['__main__'].__dict__; ns = {'__name__': '__main__', '__file__': path, '__builtins__': __builtins__}
    old = dict(main); main.clear(); main.update(ns)  # classes defined by the script find their module
    try: exec(code, main)
    finally:
        main.clear(); main.update(old)
        if added and folder in sys.path: sys.path.remove(folder)


def live():
    "Output appears line by line also in a file or a pipe, so that a stopped script leaves what it printed, before its error."
    if hasattr(sys.stdout, 'reconfigure'): sys.stdout.reconfigure(line_buffering=True)


def _frames(text, scene):
    out = []
    for p in text.split(','):
        a, _, b = p.partition('..'); n = lambda s: scene.frame_start + int(s) if s[0] == '+' else scene.frame_end + 1 + int(s) if s[0] == '-' else int(s); out += range(n(a), n(b) + 1) if b else [n(a)]
    return out


def main(argv=None):
    """Handles a whole command line; returns the exit code."""
    live(); argv = list(sys.argv[1:] if argv is None else argv); sys.argv = ['blender', *argv]; code = 1
    own = argv[:argv.index('--')] if '--' in argv else argv; i = 0
    def value():
        nonlocal i
        i += 1
        if i >= len(own): raise SystemExit(f'xen3d: {own[i - 1]} needs a value')
        return own[i]
    import bpy
    from . import session
    scene = lambda: bpy.context.scene
    while i < len(own):
        a = own[i]
        try:
            if a in ('-b', '--background', '--factory-startup', '-noaudio', '--no-window-focus', '-y', '--enable-autoexec', '-Y', '--disable-autoexec', '-q', '--quiet', '--offline-mode', '--online-mode'): pass
            elif a in ('-h', '--help'): print(__doc__); return 0
            elif a in ('-v', '--version'): print('Xen3D, compatible with Blender ' + bpy.app.version_string); return 0
            elif a == '--python-exit-code':
                code = int(value())
            elif a in ('-P', '--python'): _script(value())
            elif a == '--python-expr': session.run(value(), {}, '<expr>')
            elif a in ('-o', '--render-output'): scene().render.filepath = value()
            elif a in ('-F', '--render-format'): scene().render.image_settings.file_format = value()
            elif a in ('-E', '--engine'): scene().render.engine = value()
            elif a in ('-s', '--frame-start'): scene().frame_start = _frames(value(), scene())[0]
            elif a in ('-e', '--frame-end'): scene().frame_end = _frames(value(), scene())[0]
            elif a in ('-j', '--frame-jump'): scene().frame_step = int(value())
            elif a in ('-t', '--threads'): value()
            elif a in ('-f', '--render-frame'):
                for f in _frames(value(), scene()): bpy.ops.render.render(animation=True, frame_start=f, frame_end=f)
            elif a in ('-a', '--render-anim'): bpy.ops.render.render(animation=True)
            elif a[0] == '-': print(f'xen3d: unknown argument {a}', file=sys.stderr); return 2
            else:
                try: session.open(a)
                except (OSError, RuntimeError) as e: raise SystemExit(f'xen: {a}: {e if os.path.exists(a) else "no such file"}') from None
        except SystemExit as e:
            if e.code is None: return 0
            if isinstance(e.code, int): return e.code
            print(e.code, file=sys.stderr); return 1
        except BaseException: import traceback; sys.stdout.flush(); traceback.print_exc(); return code or 1
        i += 1
    for t in list(bpy.app.timers._l):
        try: t()
        except Exception: import traceback; traceback.print_exc(); return code or 1
    return 0


if __name__ == '__main__':
    r = main(); sys.stdout.flush(); sys.stderr.flush(); sys.exit(r)
