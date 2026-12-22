# Fits src/view.bin: compact approximations of the AgX and Filmic looks, from measurements of a Blender installation's own transforms.
# No table of Blender's is copied: each lattice is a least-squares fit in coordinates of our own to random colours.
# blender -b --factory-startup --python fit_views.py    (needs scipy: set PYTHONPATH, or run `fit` with the measurements it saves)
import sys, os, numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); TMP = os.environ.get("XEN_TMP", HERE); SAVED = os.path.join(TMP, "views.npz")
LO, HI = -12.47393, 12.5260688117
P2020 = np.array([[.708, .292], [.170, .797], [.131, .046]]); P709 = np.array([[.64, .33], [.30, .60], [.15, .06]]); W = np.array([.3127, .3290]); PE = np.array([[.8, .3177], [.18, .9], [.065, -.0805]])
def npm(P): X = np.array([[x / y, 1, (1 - x - y) / y] for x, y in P]).T; return X * np.linalg.solve(X, np.array([W[0] / W[1], 1, (1 - W[0] - W[1]) / W[1]]))
def turned(P, rot, ins):
    a = np.radians(rot); d = P - W; return W + (1 - np.array(ins))[:, None] * np.stack([d[:, 0] * np.cos(a) - d[:, 1] * np.sin(a), d[:, 0] * np.sin(a) + d[:, 1] * np.cos(a)], 1)
# Rec.709 to primaries pulled in, so that the lattice axes follow the colours the view makes.
INSET = np.linalg.inv(npm(P2020)) @ npm(turned(P2020, [2.59, -3.07, -4.73], [.317, .358, .195])) @ np.linalg.inv(npm(P2020)) @ npm(P709)
def sigmoid(x, xp=10 / 16.5, yp=.18 ** (1 / 2.4), s=2.4, p=1.5):
    sc = lambda a, b: ((s * a) ** -p * ((s * a / b) ** p - 1)) ** (-1 / p); lo, hi = -sc(xp, yp), sc(1 - xp, 1 - yp); h = lambda t: t / (1 + np.maximum(t, 0) ** p) ** (1 / p)
    return np.where(x <= xp, lo * h(np.maximum(s * (x - xp) / lo, 0)) + yp, hi * h(np.maximum(s * (x - xp) / hi, 0)) + yp)
def shape(rgb): return np.clip(sigmoid(np.clip((np.log2(np.maximum(rgb @ INSET.T, 1e-10) / .18) + 10) / 16.5, 0, 1)), 0, 1)
# Filmic's "desaturation" is c + w (peak - c) with w a function of the peak alone, zero up to 60 % of the 25 stops.
def filmic(a, w):
    a = np.clip(a, 2 ** LO, 2 ** HI); peak = a.max(1, keepdims=True); x = (np.log2(peak) - LO) / 25; k = np.where(x < .6, 0, np.exp2(np.minimum(np.interp(x, np.linspace(.6, 1, len(w)), w), 0))); return np.clip((np.log2(a + k * (peak - a)) - LO) / 16.5, 0, 1)
def desaturation(a, T, b, Tb):
    from scipy.optimize import least_squares
    a, T = a[a.max(1) > 2][:30000], np.clip(T[a.max(1) > 2][:30000], 0, 1); start = np.interp(np.linspace(.6, 1, 33), [.6, .64, .7, .8, 1], [-40, -13.3, -8.4, -5.2, 0]); w = least_squares(lambda w: np.r_[(filmic(a, w) - T).ravel(), .003 * np.diff(w, 2)], start, max_nfev=30).x
    d = np.abs(filmic(b, w) - np.clip(Tb, 0, 1)) * 255; print("Filmic mean error /255:", d.mean().round(4), "99 %:", np.percentile(d, 99).round(3), "worst:", d.max().round(2)); return w.astype('<f4')
def colours(n, seed):
    r = np.random.RandomState(seed); h = r.uniform(0, 1, (n, 3)); h /= h.max(1, keepdims=True); s = r.uniform(0, 1, (n, 1)) ** 1.3; m = np.arange(n) % 8 == 0; h[m] = np.round(h[m]); h[m] = np.where(h[m].max(1, keepdims=True) == 0, 1, h[m])
    c = (1 - s + s * h) * np.exp2(r.normal(-1.5, 3, (n, 1))); w = np.arange(n) % 16 == 1; c[w] = c[w] @ (np.linalg.inv(npm(P709)) @ npm(PE)).T
    w = np.arange(n) % 8 == 6; m = w.sum(); c[w] = np.exp2(r.uniform(-13, 11, (m, 3))) * (r.uniform(0, 1, (m, 3)) > .15); return c.astype(np.float32)
def measure():
    import bpy, PyOpenColorIO as O
    d = os.path.join(bpy.utils.resource_path('LOCAL'), "datafiles", "colormanagement"); c = O.Config.CreateFromFile(os.path.join(d, "config.ocio"))
    def run(t, x): p = c.getProcessor(t).getDefaultCPUProcessor(); a = np.ascontiguousarray(x, np.float32).copy(); p.applyRGB(a); return a
    view = lambda v: O.DisplayViewTransform(src="Linear Rec.709", display="sRGB", view=v); a, b = colours(300000, 1), colours(60000, 9); f = lambda x: run(O.ColorSpaceTransform("Linear Rec.709", "Filmic Log"), x)
    o = dict(agx=run(view("AgX"), a), agx_t=run(view("AgX"), b), desat=f(a), desat_t=f(b)); t = np.repeat(np.linspace(0, 1, 4097, dtype=np.float32)[:, None], 3, 1)
    for i, n in enumerate(["1.20_1-00", "0.99_1-0075", "0-85_1-011", "0-70_1-03", "0-60_1-04", "0-48_1-09", "0-35_1-30"]): o[f"c{i}"] = run(O.FileTransform(f"filmic_to_{n}.spi1d", interpolation=O.INTERP_LINEAR), t)[:, 0]
    o["c7"] = run(O.LookTransform(src="AgX Log", dst="AgX Log", looks="AgX - Punchy"), t)[:, 0]; np.savez(SAVED, **o)
def tet(n, x):
    p = np.clip(x, 0, 1) * (n - 1); i = np.minimum(p.astype(int), n - 2); f = p - i; o = np.argsort(-f, axis=-1, kind='stable'); s = np.take_along_axis(f, o, -1); w = np.stack([1 - s[:, 0], s[:, 0] - s[:, 1], s[:, 1] - s[:, 2], s[:, 2]], 1); k = np.zeros((len(x), 4), int); step = np.array([1, n, n * n]); k[:, 0] = i @ step
    for j in range(3): k[:, j + 1] = k[:, j] + step[o[:, j]]
    return w, k
def lattice(n, X, T, Xt, Tt, name):
    from scipy.sparse import csr_matrix, vstack; from scipy.sparse.linalg import lsqr
    w, k = tet(n, X); M = csr_matrix((w.ravel(), (np.repeat(np.arange(len(X)), 4), k.ravel())), (len(X), n ** 3)); z, y, x = np.meshgrid(*[np.linspace(0, 1, n)] * 3, indexing='ij'); prior = np.stack([x, y, z], -1).reshape(-1, 3); ids = np.arange(n ** 3).reshape(n, n, n); rows = []
    for ax in range(3): a = np.moveaxis(ids, ax, 0); p, q, s = a[:-2].ravel(), a[1:-1].ravel(), a[2:].ravel(); m = len(p); rows.append(csr_matrix((np.r_[np.ones(m), -2 * np.ones(m), np.ones(m)], (np.tile(np.arange(m), 3), np.r_[p, q, s])), (m, n ** 3)))
    S = vstack(rows); G = vstack([M, .05 * S]).tocsr(); L = np.stack([prior[:, c] + lsqr(G, np.r_[T[:, c] - M @ prior[:, c], -.05 * (S @ prior[:, c])], iter_lim=300)[0] for c in range(3)], 1); L = np.round(np.clip(L, -1.9, 1.9) * 16384) / 16384
    w, k = tet(n, Xt); d = np.abs((w[..., None] * L[k]).sum(1) - Tt) * 255; print(name, n, "mean error /255:", d.mean().round(4), "99 %:", np.percentile(d, 99).round(3), "worst:", d.max().round(2)); return (L * 16384).round().astype('<i2')
def curve(v, n, name):
    x = np.linspace(0, 1, len(v)) * (n - 1); i = np.minimum(x.astype(int), n - 2); f = x - i; A = np.zeros((len(v), n)); A[np.arange(len(v)), i] = 1 - f; A[np.arange(len(v)), i + 1] = f; r = np.linalg.lstsq(A, v, rcond=None)[0]; print(name, "worst error /255:", (np.abs(A @ r - v).max() * 255).round(3)); return r.astype('<f4')
def fit():
    o = np.load(SAVED); a, b = colours(300000, 1), colours(60000, 9); n = int(os.environ.get("SIZE", 25))
    A = lattice(n, shape(a), o["agx"], shape(b), o["agx_t"], "AgX"); D = desaturation(a, o["desat"], b, o["desat_t"]); C = [curve(o[f"c{i}"], 129, f"curve {i}") for i in range(8)]
    with open(os.path.join(HERE, "../../src/view.bin"), 'wb') as f: f.write(A.tobytes() + D.tobytes() + b"".join(c.tobytes() for c in C))
    print(repr(INSET)); E = np.linalg.inv(npm(PE)) @ npm(P709); print('to E-Gamut', repr(E), 'back', repr(np.linalg.inv(E)))
if "bpy" in sys.modules or "--measure" in sys.argv: measure()
else: fit()
