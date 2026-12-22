"""Run by Blender: imports a file and writes what arrived as JSON.
usage: blender -b --factory-startup --python dump_scene.py -- <importer> <file> <out.json> [key=value ...]"""
import bpy, sys, json, os

def r(v):
    if isinstance(v, bool) or isinstance(v, (int, str)) or v is None: return v
    if isinstance(v, float): return round(v, 6)
    try: return [r(x) for x in v]
    except TypeError: return None

SKIP = {"rna_type", "name", "label", "inputs", "outputs", "internal_links", "parent", "location", "location_absolute", "width", "height", "dimensions",
        "select", "show_options", "show_preview", "hide", "mute", "show_texture", "color", "use_custom_color", "warning_propagation", "type", "bl_idname",
        "bl_label", "bl_description", "bl_icon", "bl_static_type", "bl_width_default", "bl_width_min", "bl_width_max", "bl_height_default", "bl_height_min", "bl_height_max"}

def tree(t):
    nodes = {}
    for n in t.nodes:
        props = {}
        for p in n.bl_rna.properties:
            k = p.identifier
            if k in SKIP or p.is_readonly and p.type != "POINTER": continue
            v = getattr(n, k)
            if p.type == "POINTER":
                if k == "image" and v: props[k] = v.name
                elif k == "node_tree" and v: props[k] = v.name
                continue
            if p.type == "COLLECTION": continue
            if p.type == "ENUM" and p.is_enum_flag: v = sorted(v)
            props[k] = r(v)
        sockets = lambda s: [{"id": x.identifier, "v": r(getattr(x, "default_value", None)) if not x.is_output or n.type in ("VALUE", "RGB") else None} for x in s]
        nodes[n.name] = {"type": n.bl_idname, "label": n.label, "location": r(n.location), "inputs": sockets(n.inputs), "outputs": sockets(n.outputs), "props": props}
    index = lambda coll, s: next(i for i, x in enumerate(coll) if x == s)
    links = sorted([l.from_node.name, index(l.from_node.outputs, l.from_socket), l.to_node.name, index(l.to_node.inputs, l.to_socket)] for l in t.links)
    return {"nodes": nodes, "links": links}

def mesh(m):
    d = {"name": m.name, "verts": [r(v.co) for v in m.vertices], "faces": [list(p.vertices) for p in m.polygons],
         "edges": sorted(sorted(e.vertices) for e in m.edges), "material_index": [p.material_index for p in m.polygons],
         "materials": [x.name if x else None for x in m.materials],
         "uvs": {u.name: [r(x.vector) for x in u.uv] for u in m.uv_layers},
         "normals": [r(n.vector) for n in m.corner_normals], "custom": m.has_custom_normals,
         "sharp_face": [not p.use_smooth for p in m.polygons],
         "sharp_edge": sorted(sorted(e.vertices) for e in m.edges if e.use_edge_sharp)}
    d["colors"] = {a.name: {"domain": a.domain, "type": a.data_type, "v": [r(x.color) for x in a.data]} for a in m.color_attributes}
    if m.shape_keys: d["shape_keys"] = [{"name": k.name, "value": r(k.value), "min": r(k.slider_min), "max": r(k.slider_max), "co": [r(p.co) for p in k.data]} for k in m.shape_keys.key_blocks]
    return d

def scene():
    objs = {}
    for o in bpy.context.scene.objects:
        d = {"type": o.type, "parent": o.parent.name if o.parent else None, "parent_bone": o.parent_bone or None,
             "matrix_world": r(o.matrix_world), "location": r(o.location), "rotation_mode": o.rotation_mode, "scale": r(o.scale),
             "rotation_euler": r(o.rotation_euler), "rotation_quaternion": r(o.rotation_quaternion)}
        if o.type == "MESH":
            d["mesh"] = mesh(o.data)
            d["vertex_groups"] = [g.name for g in o.vertex_groups]
            d["weights"] = [sorted([g.group, r(g.weight)] for g in v.groups) for v in o.data.vertices]
            d["modifiers"] = [m.type for m in o.modifiers]
        if o.type == "ARMATURE":
            d["bones"] = [{"name": b.name, "parent": b.parent.name if b.parent else None, "head": r(b.head_local), "tail": r(b.tail_local),
                           "matrix": r(b.matrix_local), "connect": b.use_connect, "inherit_scale": b.inherit_scale} for b in o.data.bones]
        if o.type == "LIGHT":
            l = o.data
            d["light"] = {"type": l.type, "color": r(l.color), "energy": r(l.energy)}
            if l.type == "SPOT": d["light"].update(spot_size=r(l.spot_size), spot_blend=r(l.spot_blend))
        if o.type == "CAMERA":
            c = o.data
            d["camera"] = {"type": c.type, "lens": r(c.lens), "sensor_fit": c.sensor_fit, "angle_x": r(c.angle_x), "angle_y": r(c.angle_y), "ortho_scale": r(c.ortho_scale), "clip": [r(c.clip_start), r(c.clip_end)]}
        objs[o.name] = d
    mats = {m.name: {"tree": tree(m.node_tree) if m.node_tree else None, "diffuse_color": r(m.diffuse_color), "metallic": r(m.metallic), "roughness": r(m.roughness),
                     "surface_render_method": m.surface_render_method, "use_backface_culling": m.use_backface_culling} for m in bpy.data.materials}
    images = {i.name: {"colorspace": i.colorspace_settings.name, "alpha_mode": i.alpha_mode, "size": list(i.size), "packed": bool(i.packed_file)} for i in bpy.data.images if i.type == "IMAGE"}
    groups = {g.name: tree(g) for g in bpy.data.node_groups}
    actions = {}
    for a in bpy.data.actions:
        curves = []
        for layer in a.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    for c in bag.fcurves:
                        curves.append({"slot": bag.slot.identifier, "path": c.data_path, "index": c.array_index, "group": c.group.name if c.group else "",
                                       "keys": [[r(k.co[0]), r(k.co[1]), k.interpolation] for k in c.keyframe_points]})
        actions[a.name] = curves
    return {"objects": objs, "materials": mats, "images": images, "node_groups": groups, "actions": actions}

if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:]
    # Triples of importer, file and output repeat until the first key=value.
    jobs = [a for a in args if "=" not in a]
    kw = {}
    for a in args:
        if "=" in a:
            k, v = a.split("=", 1)
            try: kw[k] = json.loads(v)
            except ValueError: kw[k] = v
    for i in range(0, len(jobs), 3):
        kind, path, out = jobs[i:i + 3]
        bpy.ops.wm.read_factory_settings(use_empty=True)
        op = {"obj": bpy.ops.wm.obj_import, "ply": bpy.ops.wm.ply_import, "stl": bpy.ops.wm.stl_import, "gltf": bpy.ops.import_scene.gltf}[kind]
        op(filepath=os.path.abspath(path), **kw)
        with open(out, "w") as f: json.dump(scene(), f, separators=(",", ":"))
