# Fits src/view.bin from measurements of a Blender installation's own transforms: how Filmic pulls bright colours to grey at 12 peak levels, its
# contrast curves, and AgX's punchy curve. AgX itself, its other looks and Khronos PBR Neutral are formulas in src/color.rs.
# blender -b --factory-startup --python fit_views.py    then, with scipy: python fit_views.py
import sys, os, numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); TMP = os.environ.get("XEN_TMP", HERE); SAVED = os.path.join(TMP, "views.npz"); LO = -12.47393; HOT = 21
def colours(n, seed):
    r = np.random.RandomState(seed); h = r.uniform(0, 1, (n, 3)) * (r.uniform(0, 1, (n, 3)) > .15); h /= np.maximum(h.max(1, keepdims=True), 1e-9); s = r.uniform(0, 1, (n, 1)) ** 1.3; return ((1 - s + s * h) * np.exp2(r.uniform(-12, 12.5, (n, 1)))).astype(np.float32)
def measure():
    import bpy, PyOpenColorIO as O
    d = os.path.join(bpy.utils.resource_path('LOCAL'), "datafiles", "colormanagement"); c = O.Config.CreateFromFile(os.path.join(d, "config.ocio"))
    def run(t, x): p = c.getProcessor(t).getDefaultCPUProcessor(); a = np.ascontiguousarray(x, np.float32).copy(); p.applyRGB(a); return a
    x = colours(40000, 1); t = np.repeat(np.linspace(0, 1, 4097, dtype=np.float32)[:, None], 3, 1); o = dict(x=x, filmic=run(O.ColorSpaceTransform("Linear Rec.709", "Filmic Log"), x))
    for i, n in enumerate(["1.20_1-00", "0.99_1-0075", "0-85_1-011", "0-70_1-03", "0-60_1-04", "0-48_1-09", "0-35_1-30"]): o[f"c{i}"] = run(O.FileTransform(f"filmic_to_{n}.spi1d", interpolation=O.INTERP_LINEAR), t)[:, 0]
    o["c7"] = run(O.LookTransform(src="AgX Log", dst="AgX Log", looks="AgX - Punchy"), t)[:, 0]; np.savez(SAVED, **o)
def tet(n, x):
    p = np.clip(x, 0, 1) * (n - 1); i = np.minimum(p.astype(int), n - 2); f = p - i; o = np.argsort(-f, axis=-1, kind='stable'); s = np.take_along_axis(f, o, -1); w = np.stack([1 - s[:, 0], s[:, 0] - s[:, 1], s[:, 1] - s[:, 2], s[:, 2]], 1); k = np.zeros((len(x), 4), int); step = np.array([1, n, n * n]); k[:, 0] = i @ step
    for j in range(3): k[:, j + 1] = k[:, j] + step[o[:, j]]
    return w, k
def desaturation(x, T):
    from scipy.optimize import least_squares
    v = np.exp2(np.arange(33) / 32 * 25 + LO); b, g, r = np.meshgrid(v, v, v, indexing='ij'); at = np.stack([r, g, b], -1).reshape(-1, 3); peak = at.max(1); level = np.rint((np.log2(peak) - LO) / 25 * 32).astype(int); w, k = tet(33, (np.log2(np.maximum(x, 1e-30)) - LO) / 25)
    def model(h): m = np.where(level < HOT, 0, np.exp2(h[np.maximum(level - HOT, 0)])); return (w[..., None] * ((np.log2(at + m[:, None] * (peak[:, None] - at)) - LO) / 16.5)[k]).sum(1)
    h = least_squares(lambda h: (model(h) - T).ravel(), np.interp(np.arange(HOT, 33) / 32, [.6, .7, .8, 1], [-15, -8.4, -5.2, -1]), max_nfev=40).x; print("Filmic, worst error /255:", (np.abs(model(h) - T).max() * 255).round(3), h.round(3)); return h.astype('<f4')
def curve(v, n, name):
    x = np.linspace(0, 1, len(v)) * (n - 1); i = np.minimum(x.astype(int), n - 2); f = x - i; A = np.zeros((len(v), n)); A[np.arange(len(v)), i] = 1 - f; A[np.arange(len(v)), i + 1] = f; r = np.linalg.lstsq(A, v, rcond=None)[0]; print(name, "worst error /255:", (np.abs(A @ r - v).max() * 255).round(3)); return r.astype('<f4')
def fit():
    o = np.load(SAVED); h = desaturation(o["x"].astype(float), o["filmic"])
    with open(os.path.join(HERE, "../../src/view.bin"), 'wb') as f: f.write(h.tobytes() + b"".join(curve(o[f"c{i}"], 129, f"curve {i}").tobytes() for i in range(8)))
if "bpy" in sys.modules: measure()
else: fit()
