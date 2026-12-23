"""The hand-made trees of zones.py against Blender 5.2.1's answers (zones.json: `blender -b --factory-startup --python zones.py -- zones.json`).
Run: PYTHONPATH=python python tests/geonodes/test_zones.py (or pytest)."""
import os, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))

def test_zones():
    out = os.path.join(tempfile.mkdtemp(), 'xen.json'); subprocess.run([sys.executable, os.path.join(HERE, 'zones.py'), out], check=True)
    r = subprocess.run([sys.executable, os.path.join(HERE, 'check.py'), os.path.join(HERE, 'zones.json'), out], capture_output=True, text=True, check=True).stdout; a, _, b = r.splitlines()[-1].split()[:3]
    assert a == b and int(b) >= 50, r

if __name__ == '__main__': test_zones(); print('ok')
