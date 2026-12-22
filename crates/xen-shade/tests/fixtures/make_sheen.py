# Measures the three 32x32 tables of Cycles' sheen (cosine across, roughness up) from renders under exact directional lights, for
# examples/tables.rs. Each pixel has its own normal and roughness; four lights give more than the three unknowns.
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import harness; harness.N = 32; harness.PTS = 1024
from harness import *
from mathutils import Vector
g = np.arange(32) / 31.0; mu, r = np.meshgrid(g, g); mu = mu.ravel(); r = r.ravel(); s = np.sqrt(1 - mu * mu)
nrm = np.stack([s, 0 * s, mu], 1); suns = [(0.5, 0.3, 0.8), (0.1, 0.7, 0.7), (0.8, -0.2, 0.55), (0.3, 0.05, 0.95), (0.6, -0.6, 0.5)]; rows = []; obs = []
for w in suns:
    w = np.array(w); w /= np.linalg.norm(w); sc = reset(); o = plane(); m = bpy.data.materials.new("m"); m.cycles.use_bump_map_correction = False; o.data.materials.append(m)
    G = Graph(m.node_tree, dict(N=image("N", nrm), R=image("R", np.stack([r] * 3, 1)))); b = G.node('ShaderNodeBsdfSheen', distribution='MICROFIBER'); G.set(b, {'Color': (1, 1, 1, 1), 'Normal': 'N', 'Roughness': 'R.x'}); out = G.node('ShaderNodeOutputMaterial'); G.t.links.new(b.outputs[0], out.inputs[0])
    l = bpy.data.objects.new("l", bpy.data.lights.new("l", 'SUN')); l.data.angle = 0; l.data.energy = 1; l.data.use_shadow = False; l.rotation_mode = 'QUATERNION'; l.rotation_quaternion = Vector(w).to_track_quat('Z', 'Y'); sc.collection.objects.link(l)
    f = channel(render(sc), 'Combined', 'RGB')[:, 0].astype(np.float64); wd = np.array(l.rotation_quaternion @ Vector((0, 0, 1)))
    t = np.stack([-mu, 0 * mu, s], 1) # tangent: towards the viewer
    z = nrm @ wd; x = t @ wd; y = np.full_like(x, wd[1]); rows.append(np.stack([x * x + y * y, x * z, z * z], 1)); obs.append(np.sqrt(np.maximum(z, 0) / np.maximum(np.pi * f, 1e-30)) * (f > 0)); print(f.max(), f[:5])
A = np.stack(rows, 1); y = np.stack(obs, 1); T = np.zeros((1024, 3), np.float64); err = 0
for i in range(1024):
    if (y[i] <= 0).any(): continue
    # Weight so that relative errors count.
    W = 1 / y[i][:, None]; p, res, _, _ = np.linalg.lstsq(A[i] * W, np.ones(len(suns)), rcond=None); s2 = 1 / (p[2] * p[0] - p[1] ** 2 / 4); q = np.sqrt(max(s2, 0)); T[i] = [p[0] * q, p[1] * q / 2, s2]; err = max(err, np.abs((A[i] * W) @ p - 1).max())
print("largest relative misfit", err, "zero entries", (T[:, 0] == 0).sum()); T.T.astype('<f4').tofile(os.path.join(HERE, "sheen_ltc.bin"))
for j in (0, 1, 8, 16, 31): print(j, T.reshape(32, 32, 3)[j, ::6].round(4).tolist())
