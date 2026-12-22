# Blender's bundled OpenVDB meshing of procedural fields, for comparison with xen-sdf.
# blender -b --factory-startup --python openvdb_reference.py -- OUT_DIR
import json, os, sys, time
import numpy as np
import openvdb

out = sys.argv[sys.argv.index("--") + 1]
os.makedirs(out, exist_ok=True)


def grid(n):
    h = np.float32(2.5) / np.float32(n - 1)
    a = np.arange(n, dtype=np.float32) * h - np.float32(1.25)
    return h, a[None, None, :], a[None, :, None], a[:, None, None]  # indexed [z, y, x]


def sphere(x, y, z):
    return np.sqrt(x * x + y * y + z * z) - np.float32(1.0)


def bracket(x, y, z):
    """A rounded plate with a boss, two bores and a slot."""
    f = np.float32
    qx, qy, qz = np.abs(x) - f(0.9), np.abs(y) - f(0.55), np.abs(z) - f(0.12)
    plate = np.sqrt(np.maximum(qx, 0) ** 2 + np.maximum(qy, 0) ** 2 + np.maximum(qz, 0) ** 2) + np.minimum(np.maximum(np.maximum(qx, qy), qz), 0) - f(0.06)
    boss = np.maximum(np.sqrt((x - f(0.35)) ** 2 + y * y) - f(0.34), np.abs(z - f(0.2)) - f(0.3))
    k = f(0.12)
    t = np.maximum(k - np.abs(plate - boss), 0) / k
    d = np.minimum(plate, boss) - t * t * k * f(0.25)
    d = np.maximum(d, f(0.17) - np.sqrt((x - f(0.35)) ** 2 + y * y))
    d = np.maximum(d, f(0.13) - np.sqrt((x + f(0.55)) ** 2 + y * y))
    slot = np.maximum(np.abs(x + f(0.1)) - f(0.015), np.abs(y) - f(0.4))
    return np.maximum(d, -slot)


def blobs(x, y, z):
    """A gyroid cut to a ball: much surface, many ambiguous cells."""
    f = np.float32(11.0)
    g = np.sin(f * x) * np.cos(f * y) + np.sin(f * y) * np.cos(f * z) + np.sin(f * z) * np.cos(f * x)
    return np.maximum(g / f, np.sqrt(x * x + y * y + z * z) - np.float32(1.1))


def write_mesh(path, v, q, t):
    with open(path, "wb") as fh:
        np.array([len(v), len(q), len(t)], np.uint32).tofile(fh)
        v.astype(np.float32).tofile(fh)
        q.astype(np.uint32).tofile(fh)
        t.astype(np.uint32).tofile(fh)


cases = []
for name, fn, n in (("sphere", sphere, 128), ("bracket", bracket, 256), ("gyroid", blobs, 200), ("bracket_fine", bracket, 512)):
    h, x, y, z = grid(n)
    field = np.ascontiguousarray(np.broadcast_to(fn(x, y, z), (n, n, n))).astype(np.float32)
    field = np.clip(field, -3 * h, 3 * h)
    field.tofile(os.path.join(out, name + ".f32"))
    xyz = field.transpose(2, 1, 0).copy()  # openvdb indexes [x, y, z]
    case = {"name": name, "n": n, "voxel": float(h)}
    for label, adaptivity in (("quads", 0.0), ("adaptive", 0.5)):
        best = 1e9
        for _ in range(3):
            start = time.perf_counter()
            g = openvdb.FloatGrid(float(3 * h))
            g.copyFromArray(xyz, tolerance=0)
            g.gridClass = openvdb.GridClass.LEVEL_SET
            if adaptivity == 0.0:
                v, q = g.convertToQuads(isovalue=0.0)
                t = np.zeros((0, 3), np.uint32)
            else:
                v, t, q = g.convertToPolygons(isovalue=0.0, adaptivity=adaptivity)
            best = min(best, time.perf_counter() - start)
        write_mesh(os.path.join(out, f"{name}.{label}.mesh"), v * h, q, t)
        case[label] = {"seconds": best, "verts": len(v), "quads": len(q), "tris": len(t)}
    cases.append(case)

with open(os.path.join(out, "meta.json"), "w") as fh:
    json.dump({"cases": cases}, fh, indent=1)
print("DONE", json.dumps(cases))
