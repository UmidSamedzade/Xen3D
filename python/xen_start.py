"""What `xen` starts Python with: `python xen_start.py [Blender's arguments]`, or `python xen_start.py -c CODE` / `-file FILE` for its own use.

A package has `start.bin` here, made by tools/package.py: the compiled modules of the packages and of the runtime they came with, in one file,
since opening a hundred small ones takes longer than running them. It is used only by the very Python that made it; without it all is as usual."""
import sys


def _install():
    import marshal
    here = __file__.replace('\\', '/').rpartition('/')[0]
    try:
        with open(here + '/start.bin', 'rb') as f:
            if f.readline().strip() != sys.version.encode(): return here
            data = f.read()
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
            rel, package, pos, n = e; full = (root + rel).replace('/', '\\') if sys.platform == 'win32' else root + rel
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
    old = {os.path.normcase(os.path.abspath(p)) for p in sys.path[1:]}
    sys.path[:1] = [p for i, p in enumerate(more) if os.path.normcase(os.path.abspath(p)) not in old and p not in more[:i]]
    if sys.argv[1:2] == ['-c']: exec(compile(sys.argv[2], '<xen>', 'exec'), {'__name__': '__main__'}); return 0
    if sys.argv[1:2] == ['-file']:
        with open(sys.argv[2], 'rb') as f: code = compile(f.read(), sys.argv[2], 'exec')
        exec(code, {'__name__': '__main__', '__file__': sys.argv[2]}); return 0
    from xen3d import runner
    return runner.main(sys.argv[1:])


if __name__ == '__main__': _r = _main(); sys.stdout.flush(); sys.stderr.flush(); sys.exit(_r)
