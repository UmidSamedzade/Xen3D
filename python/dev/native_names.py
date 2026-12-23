"""Lists what the Python side asks of the native module that this build of it does not have. Exit code 1 if anything is missing outside `if` guards named in OK."""
import os, re, sys
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0, here); sys.dont_write_bytecode = True
import _xen3d as X
FULL = ('poses', 'slide', 'armature', 'constraints', 'keys', 'nla', 'animate', 'physics'); skip = {f'{f}.py' for f in FULL} if X.LITE else set(); bad = 0
for root, dirs, files in os.walk(here):
    dirs[:] = [d for d in dirs if d not in ('dev', 'tests', '__pycache__')]
    for f in files:
        if not f.endswith('.py') or (os.path.basename(root) == '_ops' and f in skip) or (X.LITE and os.path.basename(root) == 'xen3d' and f in ('rig.py', 'sim.py')): continue
        for n, line in enumerate(open(os.path.join(root, f), encoding='utf-8'), 1):
            for name in set(re.findall(r'\bX\.([A-Za-z_]\w*)', line)):
                if not hasattr(X, name): bad += 1; print(f'{os.path.relpath(os.path.join(root, f), here)}:{n}: {name}: {line[max(0, line.index("X." + name) - 90):][:200].strip()}')
sys.exit(bad > 0)
