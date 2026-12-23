# OpenVDB 13: makes grids.vdb and prints what tests/vdb.rs expects. python grids.py OUT.vdb
import openvdb as v, numpy as np, sys
r = np.random.default_rng(1); a = r.random((11, 9, 5), dtype='f4'); a[a < .3] = 0
f = v.FloatGrid(0.0); f.name = 'density'; f.gridClass = v.GridClass.FOG_VOLUME; f.copyFromArray(a, ijk=(-3, 5, 2)); f.transform = v.createLinearTransform(0.1); f.transform.postTranslate((1, 2, 3)); f.fill((16, 16, 16), (23, 23, 23), 2.5, True)
s = v.createLevelSetSphere(radius=2.0, center=(1, 0, 0), voxelSize=.4, halfWidth=3.0); s.name = 'sdf'
w = v.Vec3SGrid((0, 0, 0)); w.name = 'vel'; w.copyFromArray(r.random((3, 4, 5, 3), dtype='f4') - .5)
b = v.BoolGrid(False); b.name = 'mask'; b.fill((0, 0, 0), (12, 3, 3), True, True)
h = f.deepCopy(); h.name = 'half'; h.saveFloatAsHalf = True
v.write(sys.argv[1], grids=[f, s, w, b, h])
for g in v.readAll(sys.argv[1])[0]:
    a, b = g.evalActiveVoxelBoundingBox(); d = np.zeros([j - i + 1 for i, j in zip(a, b)] + ([3] if g.name == 'vel' else []), bool if g.name == 'mask' else 'f8'); g.copyToArray(d, ijk=a); print(g.name, a, d.shape[:3], g.leafCount(), '%.4f' % d.sum())
