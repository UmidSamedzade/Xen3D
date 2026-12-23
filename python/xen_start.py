"""What `xen` starts Python with: `python xen_start.py [Blender's arguments]`, or `python xen_start.py -c CODE` / `-file FILE` for its own use.

A package has `start.bin` here, made by tools/package.py: the compiled modules of the packages and of the runtime they came with, in one file,
since opening a hundred small ones takes longer than running them. It is used only by the very Python that made it; without it all is as usual.
A file under python/ that was changed since counts, not its copy in there."""
import sys


def _install():
    import marshal, sys  # its own: the names of this file are gone while a script runs
    from _imp import source_hash
    if sys.platform == 'win32': from nt import stat
    else: from posix import stat
    here = __file__.replace('\\', '/').rpartition('/')[0]
    try:
        with open(here + '/start.bin', 'rb') as f:
            if f.readline().strip() != sys.version.encode(): return here
            data = f.read()
        made = stat(here + '/start.bin').st_mtime + 3
    except OSError: return here
    table, start = marshal.loads(data[4:4 + int.from_bytes(data[:4], 'little')]), 4 + int.from_bytes(data[:4], 'little'); root = here.rpartition('/')[0] + '/'
    from _frozen_importlib import ModuleSpec
    class Loader:
        def __init__(self, path, pos, n): self.path, self.pos, self.n = path, pos, n
        def create_module(self, spec): return None
        def exec_module(self, m): p = start + self.pos; exec(marshal.loads(data[p:p + self.n]), m.__dict__)
        def get_filename(self, name=None): return self.path
        def get_code(self, name=None): p = start + self.pos; return marshal.loads(data[p:p + self.n])
        def get_source(self, name=None):
            with open(self.path, encoding='utf-8') as f: return f.read()
        def get_data(self, path):
            with open(path, 'rb') as f: return f.read()
        def get_resource_reader(self, name): from importlib.readers import FileReader; return FileReader(self)
    class Finder:
        def find_spec(name, path=None, target=None):
            e = table.get(name)
            if e is None: return None
            rel, package, pos, n, size, mark = e; full = (root + rel).replace('/', '\\') if sys.platform == 'win32' else root + rel
            if mark:
                try:
                    t = stat(full)
                    if t.st_size != size or t.st_mtime > made:
                        with open(full, 'rb') as f:
                            if source_hash(1, f.read()) != mark: return None
                except OSError: return None
            s = ModuleSpec(name, Loader(full, pos, n), origin=full, is_package=package); s.has_location = True
            if package: s.submodule_search_locations.append(full[:-12])
            return s
        find_spec = staticmethod(find_spec)
    sys.meta_path.insert(0, Finder); return here


def _main():
    here = _install()
    import os
    # A Python that ignores the environment, as the packaged one does, is told here where scripts keep their modules.
    more = [here] + ([p for p in os.environ.get('PYTHONPATH', '').split(os.pathsep) if p] if sys.flags.ignore_environment else [])
    norm = lambda p: os.path.normcase(os.path.abspath(p))
    if sys.path and norm(sys.path[0]) == norm(here): del sys.path[0]  # Python puts the script's folder first, unless it is the packaged one
    old = {norm(p) for p in sys.path}; sys.path[:0] = [p for i, p in enumerate(more) if norm(p) not in old and p not in more[:i]]
    if hasattr(sys.stdout, 'reconfigure'): sys.stdout.reconfigure(line_buffering=True)  # what is printed shows at once, also in a pipe
    kind = sys.argv[1] if sys.argv[1:] else ''
    if kind in ('-c', '-file') and len(sys.argv) > 2:  # sys.argv is then as Python itself sets it
        text = sys.argv[2]; name = '<string>' if kind == '-c' else text; sys.argv[:3] = ['-c' if kind == '-c' else text]
        if kind == '-file':
            with open(name, 'rb') as f: text = f.read()
        exec(compile(text, name, 'exec'), {'__name__': '__main__', '__file__': name} if kind == '-file' else {'__name__': '__main__'}); return 0
    from xen3d import runner
    return runner.main(sys.argv[1:])


if __name__ == '__main__': _r = _main(); sys.stdout.flush(); sys.stderr.flush(); sys.exit(_r)
