# Builds the comparison meshes in Blender 5.2.1, runs Blender's UV operators on them and writes meshes, UVs and timings.
#   blender -b --factory-startup --python compare.py -- OUT_DIR
# then: cargo run --release -p xen-uv --example uv_compare -- OUT_DIR
import bpy, bmesh, json, math, os, random, sys, time
from mathutils import Vector, Matrix, noise

OUT = sys.argv[sys.argv.index("--") + 1]
os.makedirs(OUT, exist_ok=True)
B = bpy.ops

def fresh():
    B.wm.read_factory_settings(use_empty=True)

def obj_from_bm(name, bm):
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(o)
    return o

def activate(o):
    for x in bpy.context.scene.objects:
        x.select_set(False)
    o.select_set(True)
    bpy.context.view_layer.objects.active = o

def apply(o, kind, **kw):
    m = o.modifiers.new("m", kind)
    for k, v in kw.items():
        setattr(m, k, v)
    activate(o)
    B.object.modifier_apply(modifier=m.name)

def box(bm, size, at, rot=0.0):
    r = bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.transform(bm, matrix=Matrix.Translation(at) @ Matrix.Rotation(rot, 4, 'Z') @ Matrix.Diagonal((*size, 1.0)), verts=r['verts'])

def cyl(bm, r, depth, at, seg=24):
    bmesh.ops.create_cone(bm, cap_ends=True, segments=seg, radius1=r, radius2=r, depth=depth, matrix=Matrix.Translation(at))

def monkey():
    B.mesh.primitive_monkey_add()
    o = bpy.context.object
    apply(o, 'SUBSURF', levels=2)
    return o

def torus():
    B.mesh.primitive_torus_add(major_segments=96, minor_segments=32)
    return bpy.context.object

def sphere():
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=64, v_segments=32, radius=1.0)
    return obj_from_bm("sphere", bm)

def rock():
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=6, radius=1.0)
    for v in bm.verts:
        v.co *= 1.0 + 0.45 * noise.noise(v.co * 1.7)
    return obj_from_bm("rock", bm)

def terrain():
    bm = bmesh.new()
    bmesh.ops.create_grid(bm, x_segments=120, y_segments=120, size=3.0)
    for v in bm.verts:
        v.co.z = 0.7 * noise.noise(v.co * 1.1) + 0.2 * noise.noise(v.co * 3.0)
    return obj_from_bm("terrain", bm)

def machined(name, seed, holes, bevel_segments, cuts):
    """A plate with bosses, pockets and holes, bevelled: irregular hard surface."""
    rng = random.Random(seed)
    bm = bmesh.new()
    box(bm, (6, 4, 0.6), (0, 0, 0))
    base = obj_from_bm(name, bm)
    for i in range(holes):
        bm = bmesh.new()
        x, y = -2.6 + 5.2 * (i % 6) / 5 + rng.uniform(-0.2, 0.2), -1.6 + 3.2 * (i // 6) / max(1, (holes - 1) // 6) + rng.uniform(-0.2, 0.2)
        kind = rng.choice(['union_box', 'union_cyl', 'cut_cyl', 'cut_box'])
        if kind == 'union_box':
            box(bm, (rng.uniform(.3, .9), rng.uniform(.2, .6), rng.uniform(.4, 1.0)), (x, y, 0.4), rng.uniform(0, 3.1))
        elif kind == 'union_cyl':
            cyl(bm, rng.uniform(.12, .35), rng.uniform(.5, 1.2), (x, y, 0.4), rng.choice([8, 16, 24, 32]))
        elif kind == 'cut_cyl':
            cyl(bm, rng.uniform(.08, .28), 2.0, (x, y, 0), rng.choice([12, 24, 32]))
        else:
            box(bm, (rng.uniform(.2, .7), rng.uniform(.15, .5), rng.uniform(.3, .8)), (x, y, 0.35), rng.uniform(0, 3.1))
        tool = obj_from_bm("tool", bm)
        apply(base, 'BOOLEAN', object=tool, operation='UNION' if kind.startswith('union') else 'DIFFERENCE', solver='EXACT')
        bpy.data.objects.remove(tool)
    apply(base, 'BEVEL', width=0.02, segments=bevel_segments, limit_method='ANGLE', angle_limit=math.radians(35))
    bm = bmesh.new()
    bm.from_mesh(base.data)
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
    want = cuts
    while len(bm.faces) < want:
        longest = sorted(bm.edges, key=lambda e: -e.calc_length())[:max(200, len(bm.edges) // 8)]
        bmesh.ops.subdivide_edges(bm, edges=longest, cuts=1)
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
    bm.to_mesh(base.data)
    bm.free()
    return base

def panels():
    """A hull of random inset and extruded panels, about 50k faces."""
    rng = random.Random(5)
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=5, radius=2.0)
    for v in bm.verts:
        v.co.x *= 2.0
        v.co.z *= 0.6
    for f in list(bm.faces):
        if rng.random() < 0.85:
            r = bmesh.ops.extrude_discrete_faces(bm, faces=[f])['faces'][0]
            c = r.calc_center_median()
            s = rng.uniform(0.6, 0.9)
            off = r.normal * rng.uniform(-0.03, 0.08)
            for v in r.verts:
                v.co = c + (v.co - c) * s + off
    return obj_from_bm("panels", bm)

def boxes():
    rng = random.Random(9)
    bm = bmesh.new()
    for i in range(160):
        box(bm, (rng.uniform(.1, 1.2), rng.uniform(.1, .8), rng.uniform(.05, .5)), (i % 16 * 1.5, i // 16 * 1.5, 0), rng.uniform(0, 3))
    return obj_from_bm("boxes", bm)

def lettering():
    B.object.text_add()
    o = bpy.context.object
    o.data.body = "UNWRAP THE QUICK\nBROWN FOX JUMPS\nOVER THE LAZY DOG\n&@%#{}[]<>"
    o.data.extrude = 0.08
    B.object.convert(target='MESH')
    o = bpy.context.object
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bm.to_mesh(o.data)
    bm.free()
    return o

def gear():
    bm = bmesh.new()
    teeth, pts = 40, []
    for t in range(teeth):
        for k, r in enumerate((1.6, 1.9, 1.9, 1.6)):
            a = math.tau * (t + (0.0, 0.15, 0.45, 0.6)[k]) / teeth
            pts.append(bm.verts.new((r * math.cos(a), r * math.sin(a), 0)))
    face = bm.faces.new(pts)
    r = bmesh.ops.extrude_face_region(bm, geom=[face])
    bmesh.ops.translate(bm, vec=(0, 0, 0.4), verts=[v for v in r['geom'] if isinstance(v, bmesh.types.BMVert)])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return obj_from_bm("gear", bm)

MESHES = {
    "monkey": monkey, "torus": torus, "sphere": sphere, "rock": rock, "terrain": terrain,
    "bracket": lambda: machined("bracket", 1, 12, 2, 3000),
    "housing_50k": lambda: machined("housing", 2, 24, 3, 50000),
    "manifold_50k": lambda: machined("manifold", 7, 30, 2, 52000),
    "panels_50k": panels, "boxes": boxes, "lettering": lettering, "gear": gear,
}

def uv_flat(me):
    return [round(c, 7) for l in me.uv_layers.active.data for c in l.uv]

def edit(o, f):
    activate(o)
    B.object.mode_set(mode='EDIT')
    B.mesh.select_all(action='SELECT')
    try:
        B.uv.select_all(action='SELECT')
    except RuntimeError:
        pass
    t = time.perf_counter()
    f()
    t = time.perf_counter() - t
    B.object.mode_set(mode='OBJECT')
    return t

for name, build in MESHES.items():
    fresh()
    o = build()
    me = o.data
    while me.uv_layers:
        me.uv_layers.remove(me.uv_layers[0])
    me.uv_layers.new(name="UVMap")
    bm = bmesh.new()
    bm.from_mesh(me)
    for e in bm.edges:
        e.seam = len(e.link_faces) != 2 or e.calc_face_angle(0.0) > math.radians(50)
    # Smooth closed shapes have no sharp edges: cut them into halves.
    if name in ("monkey", "torus", "sphere", "rock"):
        for e in bm.edges:
            if len(e.link_faces) == 2:
                a, b = (f.calc_center_median() for f in e.link_faces)
                if (a.x < 0) != (b.x < 0) or (name == "torus" and (a.z < 0) != (b.z < 0)):
                    e.seam = True
    bm.to_mesh(me)
    bm.free()
    data = {"name": name,
            "positions": [round(c, 7) for v in me.vertices for c in v.co],
            "faces": [list(p.vertices) for p in me.polygons],
            "seams": [list(e.vertices) for e in me.edges if e.use_seam],
            "times": {}}
    data["times"]["smart"] = edit(o, lambda: B.uv.smart_project(angle_limit=math.radians(66), island_margin=0.001, margin_method='FRACTION'))
    data["uv_smart"] = uv_flat(o.data)
    data["times"]["pack"] = edit(o, lambda: B.uv.pack_islands(margin=0.001, margin_method='FRACTION', rotate=True, rotate_method='ANY', shape_method='CONCAVE'))
    data["uv_pack"] = uv_flat(o.data)
    for key, method in (("angle", 'ANGLE_BASED'), ("conformal", 'CONFORMAL'), ("stretch", 'MINIMUM_STRETCH')):
        kw = dict(method=method, margin=0.001, margin_method='FRACTION')
        if method == 'MINIMUM_STRETCH':
            kw["iterations"] = 10
        data["times"][key] = edit(o, lambda: B.uv.unwrap(**kw))
        data["uv_" + key] = uv_flat(o.data)
    with open(os.path.join(OUT, name + ".json"), "w") as f:
        json.dump(data, f)
    print("DONE", name, len(me.polygons), {k: round(v, 3) for k, v in data["times"].items()}, flush=True)
