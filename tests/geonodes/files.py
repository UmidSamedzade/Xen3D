"""Import nodes on small files that this script writes. `files.py out.json`, then check.py compares."""
import bpy, json, os, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import *

FILES = {'a.obj': 'o A\nv 1 2 3\nv 4 5 6\nv 7 8 1\nvt 0 0\nvt 1 0\nvt 1 1\nusemtl m1\nf 1/1 2/2 3/3\no B\nv 0 0 1\nv 1 0 1\nv 0 2 1\nf 4 5 6\n', 'a.stl': 'solid x\nfacet normal 0 0 1\nouter loop\nvertex 1 2 3\nvertex 4 5 6\nvertex 7 8 1\nendloop\nendfacet\nendsolid x\n',
    'a.ply': 'ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty float q\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n1 2 3 .5\n4 5 6 .6\n7 8 1 .7\n3 0 1 2\n',
    'a.csv': 'a,b,c d,t\n1,2.5,3,x\n2,3,,y\n-4,1e2,7,z\n', 'b.csv': 'a;b\n1;2\n5;0.5\n', 'c.csv': 'a,b\n', 'a.txt': 'hello\nyou\n'}
if __name__ == '__main__':
    d = tempfile.mkdtemp(); res = {}
    for k, v in FILES.items(): open(os.path.join(d, k), 'w', newline='').write(v)
    for node, name, kw in (('OBJ', 'a.obj', {}), ('STL', 'a.stl', {}), ('PLY', 'a.ply', {}), ('CSV', 'a.csv', {}), ('CSV', 'b.csv', {'Delimiter': ';'}), ('CSV', 'c.csv', {}), ('OBJ', 'none.obj', {}), ('Text', 'a.txt', {}), ('Text', 'none.txt', {})):
        t = Tree(); n = t('GeometryNodeImport' + node, None, Path=os.path.join(d, name), **kw)
        try: res[node + ' ' + name] = run(t.finish(n if node != 'Text' else t.store(t.points(2), 'n', t('FunctionNodeStringLength', None, String=n), 'INT')))
        except Exception as e: res[node + ' ' + name] = {'error': repr(e)[:300]}; print(node, name, repr(e)[:200])
    a = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else sys.argv[1:]; json.dump(res, open(a[0], 'w')); print(len(res), 'cases')
