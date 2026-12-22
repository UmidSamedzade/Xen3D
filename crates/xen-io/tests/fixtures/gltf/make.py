"""Writes the hand-made glTF test files (python -I make.py)."""
import json, struct, zlib, base64, math

def png(w, h, px):
    raw = b"".join(b"\0" + bytes(sum((list(px(x, y)) for x in range(w)), [])) for y in range(h))
    c = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + c(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + c(b"IDAT", zlib.compress(raw)) + c(b"IEND", b"")

class Builder:
    def __init__(self):
        self.bin = bytearray()
        self.doc = {"asset": {"version": "2.0"}, "accessors": [], "bufferViews": []}
    def view(self, data):
        while len(self.bin) % 4: self.bin.append(0)
        self.doc["bufferViews"].append({"buffer": 0, "byteOffset": len(self.bin), "byteLength": len(data)})
        self.bin += data
        return len(self.doc["bufferViews"]) - 1
    def acc(self, values, kind, comp=5126, normalized=False, minmax=False):
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[kind]
        fmt = {5126: "f", 5123: "H", 5121: "B", 5125: "I"}[comp]
        flat = [x for v in values for x in (v if n > 1 else [v])]
        a = {"bufferView": self.view(struct.pack("<%d%s" % (len(flat), fmt), *flat)), "componentType": comp, "count": len(values), "type": kind}
        if normalized: a["normalized"] = True
        if minmax: a["min"] = [min(v[i] if n > 1 else v for v in values) for i in range(n)]; a["max"] = [max(v[i] if n > 1 else v for v in values) for i in range(n)]
        self.doc["accessors"].append(a)
        return len(self.doc["accessors"]) - 1
    def glb(self, path):
        self.doc["buffers"] = [{"byteLength": len(self.bin)}]
        j = json.dumps(self.doc, separators=(",", ":")).encode(); j += b" " * (-len(j) % 4)
        b = bytes(self.bin) + b"\0" * (-len(self.bin) % 4)
        open(path, "wb").write(struct.pack("<III", 0x46546C67, 2, 28 + len(j) + len(b)) + struct.pack("<II", len(j), 0x4E4F534A) + j + struct.pack("<II", len(b), 0x004E4942) + b)
    def gltf(self, path, binname):
        self.doc["buffers"] = [{"byteLength": len(self.bin), "uri": binname}]
        open(path, "w").write(json.dumps(self.doc, indent=1))
        open(binname, "wb").write(self.bin)

# ---- static: two primitives, materials with every map and extension, lights, camera, hierarchy
b = Builder()
quad = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)]
tri = [(1, 0, 0), (2, 0, 0.5), (1, 1, 0)]
pos = b.acc(quad, "VEC3", minmax=True)
nrm = b.acc([(0, 0, 1), (0, 0, 1), (0.6, 0, 0.8), (0, 0.6, 0.8)], "VEC3")
uv0 = b.acc([(0, 1), (1, 1), (1, 0), (0, 0)], "VEC2")
uv1 = b.acc([(0, 0), (32768, 0), (65535, 65535), (0, 16384)], "VEC2", 5123, True)
col = b.acc([(255, 0, 0, 255), (0, 255, 0, 128), (0, 0, 255, 255), (64, 128, 192, 255)], "VEC4", 5121, True)
idx = b.acc([0, 1, 2, 0, 2, 3], "SCALAR", 5123)
pos2 = b.acc(tri, "VEC3", minmax=True)
col2 = b.acc([(1, 0.5, 0.25), (0.1, 0.2, 0.3), (0, 0, 0)], "VEC3")
tex = [b.view(png(2, 2, lambda x, y: (x * 200, y * 200, 100, 255 - x * 100))), b.view(png(2, 2, lambda x, y: (255, x * 90, y * 90, 255))), b.view(png(2, 2, lambda x, y: (128, 128, 255, 255)))]
d = b.doc
d["images"] = [{"bufferView": tex[0], "mimeType": "image/png", "name": "base"}, {"bufferView": tex[1], "mimeType": "image/png", "name": "orm"}, {"uri": "data:image/png;base64," + base64.b64encode(png(2, 2, lambda x, y: (128, 128, 255, 255))).decode()}]
d["samplers"] = [{}, {"magFilter": 9728, "minFilter": 9728, "wrapS": 33071, "wrapT": 33071}, {"wrapS": 33648, "wrapT": 10497}]
d["textures"] = [{"source": 0, "sampler": 0}, {"source": 1, "sampler": 1}, {"source": 2}, {"source": 0, "sampler": 2}]
d["materials"] = [
    {"name": "full", "doubleSided": True, "alphaMode": "BLEND",
     "pbrMetallicRoughness": {"baseColorFactor": [0.5, 0.6, 0.7, 0.8], "metallicFactor": 0.25, "roughnessFactor": 0.75, "baseColorTexture": {"index": 0, "extensions": {"KHR_texture_transform": {"offset": [0.1, 0.2], "rotation": 0.5, "scale": [2, 3]}}}, "metallicRoughnessTexture": {"index": 1}},
     "normalTexture": {"index": 2, "scale": 0.5, "texCoord": 1}, "occlusionTexture": {"index": 1, "strength": 0.6}, "emissiveTexture": {"index": 0}, "emissiveFactor": [0.2, 0.4, 0.6],
     "extensions": {"KHR_materials_emissive_strength": {"emissiveStrength": 3}, "KHR_materials_ior": {"ior": 1.33}, "KHR_materials_transmission": {"transmissionFactor": 0.4}}},
    {"name": "plain", "pbrMetallicRoughness": {"baseColorFactor": [0.1, 0.2, 0.3, 1]}, "alphaMode": "MASK", "alphaCutoff": 0.3},
    {"name": "tex", "pbrMetallicRoughness": {"baseColorTexture": {"index": 3}, "metallicRoughnessTexture": {"index": 1}}, "normalTexture": {"index": 2}, "occlusionTexture": {"index": 1}, "emissiveTexture": {"index": 0}, "emissiveFactor": [1, 1, 1],
     "extensions": {"KHR_materials_transmission": {"transmissionFactor": 0.5, "transmissionTexture": {"index": 1}}}},
    {"name": "unused"},
]
d["extensionsUsed"] = ["KHR_materials_emissive_strength", "KHR_materials_ior", "KHR_materials_transmission", "KHR_texture_transform", "KHR_lights_punctual"]
d["meshes"] = [
    {"name": "panel", "primitives": [{"attributes": {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv0, "TEXCOORD_1": uv1, "COLOR_0": col}, "indices": idx, "material": 0},
                                     {"attributes": {"POSITION": pos2, "COLOR_0": col2}, "material": 1}]},
    {"name": "other", "primitives": [{"attributes": {"POSITION": pos, "TEXCOORD_0": uv0}, "indices": idx, "material": 2}]},
    {"name": "bare", "primitives": [{"attributes": {"POSITION": pos2}}]},
]
d["extensions"] = {"KHR_lights_punctual": {"lights": [{"type": "point", "color": [1, 0.5, 0.25], "intensity": 100, "name": "bulb"}, {"type": "directional", "intensity": 683}, {"type": "spot", "intensity": 50, "spot": {"innerConeAngle": 0.2, "outerConeAngle": 0.6}}]}}
d["cameras"] = [{"type": "perspective", "name": "lens", "perspective": {"yfov": 0.8, "znear": 0.05, "zfar": 500, "aspectRatio": 1.5}}, {"type": "orthographic", "orthographic": {"xmag": 2, "ymag": 1.5, "znear": 0.1, "zfar": 100}}]
s = math.sqrt(0.5)
d["nodes"] = [
    {"name": "root", "translation": [1, 2, 3], "rotation": [0, s, 0, s], "scale": [1, 2, 3], "children": [1, 2, 7]},
    {"name": "panelNode", "mesh": 0, "translation": [0, 1, 0]},
    {"name": "otherNode", "mesh": 1, "matrix": [1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0, 0, 4, 5, 6, 1]},
    {"name": "sun", "extensions": {"KHR_lights_punctual": {"light": 1}}},
    {"name": "lamp", "translation": [0, 3, 0], "extensions": {"KHR_lights_punctual": {"light": 0}}},
    {"name": "spot", "extensions": {"KHR_lights_punctual": {"light": 2}}},
    {"name": "cam", "camera": 0, "translation": [0, 1, 5]},
    {"mesh": 2},
    {"name": "ortho", "camera": 1},
]
d["scenes"] = [{"nodes": [0, 3, 4, 5, 6, 8]}]
d["scene"] = 0
b.glb("static.glb")

# ---- skinned: two bones, weights, an animation, morph targets
b = Builder()
d = b.doc
verts = [(x * 0.2 - 0.1, y * 0.5, z * 0.2 - 0.1) for y in range(5) for z in range(2) for x in range(2)]
faces = []
for y in range(4):
    a = y * 4
    for p, q in ((0, 1), (1, 3), (3, 2), (2, 0)):
        faces += [a + p, a + q, a + q + 4, a + p, a + q + 4, a + p + 4]
pos = b.acc(verts, "VEC3", minmax=True)
idx = b.acc(faces, "SCALAR", 5123)
joints = b.acc([(0, 1, 0, 0) for v in verts], "VEC4", 5121)
def w(v):
    t = min(max((v[1] - 0.5) / 1.0, 0), 1)
    return (1 - t, t, 0, 0)
weights = b.acc([w(v) for v in verts], "VEC4")
m0 = b.acc([(0.1 if v[1] > 1.9 else 0, 0, 0) for v in verts], "VEC3", minmax=True)
m1 = b.acc([(0, 0, 0.05 * v[1]) for v in verts], "VEC3", minmax=True)
ident = lambda ty: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, -ty, 0, 1]
ibm = b.acc([ident(0), ident(1)], "MAT4")
d["meshes"] = [{"name": "tube", "primitives": [{"attributes": {"POSITION": pos, "JOINTS_0": joints, "WEIGHTS_0": weights}, "indices": idx, "targets": [{"POSITION": m0}, {"POSITION": m1}]}], "weights": [0.25, 0], "extras": {"targetNames": ["wide", "lean"]}}]
d["nodes"] = [{"name": "rig", "children": [1, 3]}, {"name": "lower", "children": [2]}, {"name": "upper", "translation": [0, 1, 0]}, {"name": "tubeMesh", "mesh": 0, "skin": 0}]
d["skins"] = [{"joints": [1, 2], "inverseBindMatrices": ibm, "name": "rigSkin"}]
s = math.sin(math.pi / 8); c = math.cos(math.pi / 8)
t = b.acc([0, 0.5, 1.0], "SCALAR", minmax=True)
r = b.acc([(0, 0, 0, 1), (0, 0, s, c), (s, 0, 0, c)], "VEC4")
tr = b.acc([(0, 1, 0), (0, 1.2, 0), (0, 1, 0)], "VEC3")
mw = b.acc([0, 0, 1, 0, 0.5, 0.5], "SCALAR")
d["animations"] = [{"name": "bend", "samplers": [{"input": t, "output": r}, {"input": t, "output": tr, "interpolation": "STEP"}, {"input": t, "output": mw}],
                    "channels": [{"sampler": 0, "target": {"node": 2, "path": "rotation"}}, {"sampler": 1, "target": {"node": 2, "path": "translation"}}, {"sampler": 2, "target": {"node": 3, "path": "weights"}}]}]
d["scenes"] = [{"nodes": [0]}]
b.gltf("skin.gltf", "skin.bin")

# ---- moved: the skeleton under a transformed node, a mesh hanging from a joint, node animation with cubic splines
b = Builder()
d = b.doc
s = math.sin(0.3); c = math.cos(0.3)
def mat(t): # world matrix of a joint: rig (translate 1,0,2, turn 0.6 about Y) then up t
    a, bb = math.cos(0.6), math.sin(0.6)
    return [a, 0, -bb, 0, 0, 1, 0, 0, bb, 0, a, 0, 1, t, 2, 1]
def inverse(m):
    r = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]]
    t = [m[12], m[13], m[14]]
    ti = [-sum(r[i][k] * t[k] for k in range(3)) for i in range(3)]
    return [r[0][0], r[1][0], r[2][0], 0, r[0][1], r[1][1], r[2][1], 0, r[0][2], r[1][2], r[2][2], 0, ti[0], ti[1], ti[2], 1]
def place(v):
    m = mat(0)
    return tuple(m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2] + m[12 + i] for i in range(3))
tri = [(0, 0, 0), (0.2, 0, 0), (0, 1.5, 0)]
pos = b.acc([place(v) for v in tri], "VEC3", minmax=True)
joints = b.acc([(0, 0, 0, 0), (0, 0, 0, 0), (1, 0, 0, 0)], "VEC4", 5121)
weights = b.acc([(1, 0, 0, 0)] * 3, "VEC4")
small = b.acc(tri, "VEC3", minmax=True)
ibm = b.acc([inverse(mat(0)), inverse(mat(1))], "MAT4")
d["meshes"] = [{"name": "sheet", "primitives": [{"attributes": {"POSITION": pos, "JOINTS_0": joints, "WEIGHTS_0": weights}}]}, {"name": "charm", "primitives": [{"attributes": {"POSITION": small}}]}]
d["nodes"] = [{"name": "rig", "translation": [1, 0, 2], "rotation": [0, s, 0, c], "children": [1, 3]},
              {"name": "hip", "children": [2]}, {"name": "knee", "translation": [0, 1, 0], "children": [4]},
              {"name": "skinNode", "mesh": 0, "skin": 0}, {"name": "charmNode", "mesh": 1, "translation": [0.5, 0.25, 0]},
              {"name": "mover", "translation": [0, 0, 1]}]
d["skins"] = [{"joints": [1, 2], "inverseBindMatrices": ibm}]
t = b.acc([0, 1.0], "SCALAR", minmax=True)
tr = b.acc([(0, 0, 0), (0, 0, 1), (3, 0, 0), (0, 0, 0), (1, 2, 3), (0, 0, 0)], "VEC3")
sc = b.acc([(1, 1, 1), (1, 2, 3)], "VEC3")
rot = b.acc([(0, 0, 0, 1), (0, 0, -math.sin(0.4), -math.cos(0.4))], "VEC4")
d["animations"] = [{"name": "go", "samplers": [{"input": t, "output": tr, "interpolation": "CUBICSPLINE"}, {"input": t, "output": sc}, {"input": t, "output": rot}],
                    "channels": [{"sampler": 0, "target": {"node": 5, "path": "translation"}}, {"sampler": 1, "target": {"node": 5, "path": "scale"}}, {"sampler": 2, "target": {"node": 2, "path": "rotation"}}]}]
d["scenes"] = [{"nodes": [0, 5]}]
b.glb("moved.glb")
