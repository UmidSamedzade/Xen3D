"""Writes python/bpy/_ops/_index.py: the files that hold each operator, in the order of FILES. Run by build.sh; needs a built module."""
import os, sys
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); path = os.path.join(here, 'bpy', '_ops', '_index.py'); sys.path.insert(0, here); sys.dont_write_bytecode = True
old = open(path, encoding='utf-8').read() if os.path.exists(path) else ''
if old: os.remove(path)
try:
    import _xen3d; _xen3d.LITE = False  # the list is of the full version, whichever this is
    import bpy
    from bpy._ops import FILES, base
    who = {}; 
    class Seen(base._Impl):
        def __setitem__(self, k, f): m = f.__module__.rpartition('.')[2]; l = who.setdefault(k, []); m in l or l.append(m); dict.__setitem__(self, k, f)
    for m in [m for m in sys.modules if m.startswith('bpy._ops.') and m != 'bpy._ops.base']: del sys.modules[m]
    base._impl = Seen(); base._load_all()
    new = '"""Made by python/dev/index_ops.py."""\nINDEX = {\n' + ''.join(f'    {k!r}: {tuple(sorted(v, key=FILES.index))!r},\n' for k, v in sorted(who.items())) + '}\n'
except BaseException: open(path, 'w', encoding='utf-8', newline='\n').write(old) if old else None; raise
open(path, 'w', encoding='utf-8', newline='\n').write(new); print(len(who), 'operators in', len({f for v in who.values() for f in v}), 'files' + ('' if new != old else ', unchanged'))
