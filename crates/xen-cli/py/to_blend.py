"""Run by Blender: builds a .blend from the scene.json + data.bin that `xen convert` dumped.

Usage: blender -b --factory-startup --python to_blend.py -- DUMP_DIR OUT.blend
Lines starting with "XEN " are shown to the user: everything that could not be carried over.
"""
import json
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix

dump, target = sys.argv[sys.argv.index("--") + 1:]
dump = Path(dump)
S = json.loads((dump / "scene.json").read_text(encoding="utf-8"))
DATA = (dump / "data.bin").read_bytes()
refs = {}
problems = set()


def note(text):
    if text not in problems:
        problems.add(text)
        print("XEN " + text)


def array(spec):
    a = np.frombuffer(DATA, dtype="<" + spec["type"], count=spec["bytes"] // int(spec["type"][1]), offset=spec["at"])
    return a.reshape(-1, spec["width"]) if spec["width"] > 1 else a


def value(v):
    if isinstance(v, dict):
        if "ref" in v:
            return refs.get(tuple(v["ref"]))
        if "set" in v:
            return set(v["set"])
    return v


def set_prop(owner, key, v):
    """Sets one property; reports, never hides, what Blender refuses."""
    # "cycles.latitude_min": a setting of an add-on's property group.
    while "." in key and getattr(owner, key.split(".", 1)[0], None) is not None:
        head, key = key.split(".", 1)
        owner = getattr(owner, head)
    prop = owner.bl_rna.properties.get(key)
    if prop is None:
        note(f"{type(owner).__name__} has no property '{key}' in this Blender")
        return
    if isinstance(v, dict) and "ramp" in v:
        ramp(getattr(owner, key), v["ramp"])
        return
    if isinstance(v, dict) and "curves" in v:
        curve_map(getattr(owner, key), v["curves"])
        return
    if prop.is_readonly:
        return
    v = value(v)
    if v is None and prop.type != "POINTER":
        return
    if prop.type == "ENUM" and prop.is_enum_flag and isinstance(v, str):
        v = {v}
    if isinstance(v, list) and getattr(prop, "array_length", 0) and len(getattr(prop, "array_dimensions", [0])) > 1:
        dims = [d for d in prop.array_dimensions if d]
        if len(dims) == 2:
            v = [v[i * dims[1]:(i + 1) * dims[1]] for i in range(dims[0])]
    try:
        setattr(owner, key, v)
    except Exception as error:
        note(f"{type(owner).__name__}.{key} = {v!r} was refused: {error}")


def set_props(owner, props, first=()):
    # Modes and types decide which other properties exist, so they go first.
    lead = [k for k in ("type", "mode", "operation", "data_type", "blend_type", "shape", "use_nodes", "color_mode", *first) if k in props]
    for k in lead + [k for k in props if k not in lead]:
        set_prop(owner, k, props[k])


def custom(owner, props):
    for k, v in props.items():
        v = value(v)
        if v is None:
            continue
        try:
            owner[k] = sorted(v) if isinstance(v, set) else v
        except Exception as error:
            note(f"custom property '{k}' of {owner.name} was refused: {error}")


def ramp(target_ramp, data):
    target_ramp.interpolation = data["interpolation"]
    target_ramp.color_mode = data["color_mode"]
    target_ramp.hue_interpolation = data["hue_interpolation"]
    stops = data["stops"]
    elements = target_ramp.elements
    while len(elements) > max(1, len(stops)):
        elements.remove(elements[-1])
    while len(elements) < len(stops):
        elements.new(1.0)
    for i, stop in enumerate(stops):
        elements[i].position = stop["position"]
    for i, stop in enumerate(stops):
        elements[i].color = stop["color"]


def curve_profile(profile, data):
    """A bevel modifier's custom profile: one curve of points."""
    points = data["curves"][0] if data["curves"] else []
    while len(profile.points) < len(points):
        profile.points.add(0.5, 0.5)
    for point, source in zip(profile.points, points):
        point.location = (source["x"], source["y"])
        point.handle_type_1 = point.handle_type_2 = source["handle"] if source["handle"] in ("AUTO", "VECTOR", "FREE", "ALIGN") else "AUTO"
    profile.update()


def curve_map(mapping, data):
    if type(mapping).__name__ == "CurveProfile":
        curve_profile(mapping, data)
        return
    mapping.use_clip = data["use_clip"]
    mapping.clip_min_x, mapping.clip_min_y = data["clip_min"]
    mapping.clip_max_x, mapping.clip_max_y = data["clip_max"]
    mapping.extend = data["extend"]
    for curve, points in zip(mapping.curves, data["curves"]):
        while len(curve.points) < len(points):
            curve.points.new(0.5, 0.5)
        while len(curve.points) > max(2, len(points)):
            curve.points.remove(curve.points[-1])
        for point, source in zip(curve.points, points):
            point.location = (source["x"], source["y"])
            point.handle_type = source["handle"]
    mapping.update()


def build_tree(tree, data):
    tree.nodes.clear()
    made = {}
    for n in data["nodes"]:
        try:
            node = tree.nodes.new(n["type"])
        except Exception as error:
            note(f"node type {n['type']} could not be made: {error}")
            continue
        node.name = n["name"]
        node.label = n["label"]
        node.location = n["location"]
        node.mute = n["mute"]
        if n["group"]:
            node.node_tree = refs.get(("node_groups", n["group"]))
        set_props(node, n["props"])
        for sockets, sources in ((node.inputs, n["inputs"]), (node.outputs, n["outputs"])):
            for index, source in enumerate(sources):
                if index >= len(sockets):
                    break
                v = value(source["default"])
                if v is not None and hasattr(sockets[index], "default_value"):
                    try:
                        sockets[index].default_value = v
                    except Exception as error:
                        note(f"input '{source['name']}' of node {node.name} refused {v!r}: {error}")
        made[n["name"]] = node
    for a, i, b, j in data["links"]:
        if a in made and b in made and i < len(made[a].outputs) and j < len(made[b].inputs):
            tree.links.new(made[a].outputs[i], made[b].inputs[j])
        else:
            note(f"link {a}[{i}] -> {b}[{j}] could not be made")
    if data["active"] in made:
        tree.nodes.active = made[data["active"]]


def apply_anim(owner, data):
    if not data["action"] and not data["drivers"]:
        return
    ad = owner.animation_data_create()
    for d in data["drivers"]:
        try:
            indexed = owner.path_resolve(d["data_path"], False)
            is_array = getattr(indexed.data.bl_rna.properties.get(d["data_path"].rsplit(".", 1)[-1]), "array_length", 0)
        except Exception:
            is_array = 0
        try:
            fc = owner.driver_add(d["data_path"], d["index"]) if is_array else owner.driver_add(d["data_path"])
        except Exception as error:
            note(f"driver on {d['data_path']} could not be added: {error}")
            continue
        drv = fc.driver
        drv.type = d["type"]
        drv.expression = d["expression"]
        fc.mute = d["mute"]
        while drv.variables:
            drv.variables.remove(drv.variables[0])
        for v in d["vars"]:
            var = drv.variables.new()
            var.name = v["name"]
            var.type = v["type"]
            for slot, t in zip(var.targets, v["targets"]):
                if t["id"]:
                    block = refs.get(tuple(t["id"]))
                    if var.type == "SINGLE_PROP" and block is not None:
                        slot.id_type = block.id_type
                    slot.id = block
                slot.data_path = t["data_path"]
                if t["bone"]:
                    slot.bone_target = t["bone"]
                for key in ("transform_type", "transform_space", "rotation_mode"):
                    if t[key]:
                        set_prop(slot, key, t[key])
        for m in list(fc.modifiers):
            fc.modifiers.remove(m)
        # A new driver comes with an identity curve; replace it.
        while fc.keyframe_points:
            fc.keyframe_points.remove(fc.keyframe_points[0])
        keys(fc, d["keys"])
        if d["polynomial"]:
            m = fc.modifiers.new("GENERATOR")
            m.poly_order = len(d["polynomial"]) - 1
            m.coefficients = d["polynomial"]
    if data["action"]:
        action = refs.get(("actions", data["action"]))
        if action is None:
            return
        ad.action = action
        kind = owner.id_type
        slot = next((s for s in action.slots if s.identifier == data["slot"]), None) or next((s for s in action.slots if s.target_id_type in (kind, "UNSPECIFIED")), None)
        if slot is not None:
            ad.action_slot = slot


def keys(fc, data):
    if not data:
        return
    fc.keyframe_points.add(len(data))
    for point, k in zip(fc.keyframe_points, data):
        point.co = (k["frame"], k["value"])
        set_prop(point, "interpolation", k["interpolation"] or "BEZIER")
        set_prop(point, "easing", k["easing"] or "AUTO")
        point.handle_left_type = "FREE"
        point.handle_right_type = "FREE"
        point.handle_left = k["handle_left"]
        point.handle_right = k["handle_right"]
    for point, k in zip(fc.keyframe_points, data):
        set_prop(point, "handle_left_type", k["handle_left_type"] or "FREE")
        set_prop(point, "handle_right_type", k["handle_right_type"] or "FREE")


def constraints(owner, data):
    for c in data:
        try:
            con = owner.constraints.new(c["type"])
        except Exception as error:
            note(f"constraint {c['type']} could not be added: {error}")
            continue
        con.name = c["name"]
        props = c["props"]
        # The bone name is only accepted once the target is an armature.
        set_props(con, props, first=("target",))
        con.mute = c["mute"]
        con.influence = c["influence"]
        for t in c["targets"]:
            slot = con.targets.new()
            slot.target = bpy.data.objects.get(t["object"]) if t["object"] else None
            slot.subtarget = t["bone"]
            slot.weight = t["weight"]


def set_trs(owner, t, prefix=""):
    owner.rotation_mode = t["mode"]
    setattr(owner, prefix + "location", t["location"])
    setattr(owner, prefix + "scale", t["scale"])
    setattr(owner, prefix + "rotation_euler", t["euler"])
    setattr(owner, prefix + "rotation_quaternion", t["quat"])
    if not prefix:
        owner.rotation_axis_angle = t["axis_angle"]


def build_mesh(data):
    me = bpy.data.meshes.new(data["name"])
    positions = array(data["positions"])
    corner_vert = array(data["corner_vert"])
    offsets = array(data["face_offsets"])
    edges = array(data["edges"])
    me.vertices.add(len(positions))
    me.edges.add(len(edges))
    me.loops.add(len(corner_vert))
    me.polygons.add(max(0, len(offsets) - 1))
    if len(positions):
        me.vertices.foreach_set("co", positions.ravel())
    if len(edges):
        me.edges.foreach_set("vertices", edges.ravel())
    if len(corner_vert):
        me.loops.foreach_set("vertex_index", corner_vert)
        me.loops.foreach_set("edge_index", array(data["corner_edge"]))
        me.polygons.foreach_set("loop_start", offsets[:-1])
    for name in data["materials"]:
        me.materials.append(refs.get(("materials", name)) if name else None)
    custom_normals = None
    for a in data["attributes"]:
        name, kind, domain = a["name"], a["kind"], a["domain"]
        if name == "custom_normal":
            custom_normals = array(a)
            continue
        attribute = me.attributes.get(name)
        if attribute is None or attribute.domain != domain or attribute.data_type != kind:
            if attribute is not None:
                me.attributes.remove(attribute)
            attribute = me.attributes.new(name, kind, domain)
        if kind == "STRING":
            for item, text in zip(attribute.data, a["values"]):
                item.value = text.encode()
            continue
        values = array(a)
        field = {"FLOAT_VECTOR": "vector", "FLOAT2": "vector", "FLOAT_COLOR": "color", "BYTE_COLOR": "color"}.get(kind, "value")
        if len(values):
            attribute.data.foreach_set(field, values.astype(bool) if kind == "BOOLEAN" else values.ravel())
    me.update()
    if data["uv_maps"]:
        for flag, index in (("active", data["active_uv"]), ("active_render", data["active_render_uv"])):
            layer = me.uv_layers.get(data["uv_maps"][min(index, len(data["uv_maps"]) - 1)])
            if layer is not None:
                if flag == "active":
                    me.uv_layers.active = layer
                else:
                    layer.active_render = True
    if data["active_color"] and data["active_color"] in me.color_attributes:
        me.color_attributes.active_color = me.color_attributes[data["active_color"]]
    if custom_normals is not None:
        me.normals_split_custom_set(custom_normals.reshape(-1, 3).tolist())
    custom(me, data["custom"])
    if me.validate():
        note(f"mesh {data['name']}: Blender had to repair it")
    return me


def shape_keys(obj, data, keys_data):
    for k in keys_data["keys"]:
        block = obj.shape_key_add(name=k["name"], from_mix=False)
        block.data.foreach_set("co", array(k["positions"]).ravel())
        block.slider_min = min(block.slider_min, k["min"])
        block.slider_max = k["max"]
        block.slider_min = k["min"]
        block.value = k["value"]
        block.mute = k["mute"]
        block.vertex_group = k["vertex_group"]
    key = obj.data.shape_keys
    for block, k in zip(key.key_blocks, keys_data["keys"]):
        block.relative_key = key.key_blocks[k["relative_to"]]
    key.use_relative = keys_data["relative"]
    key.eval_time = keys_data["eval_time"]
    refs[("shape_keys", data["name"])] = key
    apply_anim(key, keys_data["anim"])


def build_actions():
    for a in S["actions"]:
        action = bpy.data.actions.new(a["name"])
        action.use_fake_user = True
        refs[("actions", a["name"])] = action
        if a["curves"]:
            layer = action.layers.new("Layer")
            strip = layer.strips.new(type="KEYFRAME")
            slots = {}
            for c in a["curves"]:
                name = c["slot"]
                if name not in slots:
                    path = c["data_path"]
                    kind = "KEY" if path.startswith("key_blocks") else "MATERIAL" if path.startswith("node_tree") else "OBJECT"
                    prefix = {"OBJECT": "OB", "KEY": "KE", "MATERIAL": "MA", "LIGHT": "LA", "CAMERA": "CA"}
                    if len(name) > 2 and name[:2] in prefix.values():
                        kind = next(k for k, v in prefix.items() if v == name[:2])
                        label = name[2:]
                    else:
                        label = name or a["name"]
                    slots[name] = action.slots.new(id_type=kind, name=label)
                bag = strip.channelbag(slots[name], ensure=True)
                fc = bag.fcurves.new(c["data_path"], index=c["array_index"])
                if c["group"]:
                    group = bag.groups.get(c["group"]) or bag.groups.new(c["group"])
                    fc.group = group
                fc.extrapolation = c["extrapolation"] or "CONSTANT"
                fc.mute = c["mute"]
                keys(fc, c["keys"])
                if c["cycles"]:
                    fc.modifiers.new("CYCLES")
        if a["frame_range"]:
            action.use_frame_range = True
            action.frame_start, action.frame_end = a["frame_range"]
        custom(action, a["custom"])


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.name = S["scene"]["name"]
    refs[("scenes", scene.name)] = scene

    for i in S["images"]:
        path = i["file"] or i["source"]
        if path and Path(path).is_file():
            image = bpy.data.images.load(path)
            image.pack()
            if i["source"]:
                image.filepath_raw = i["source"]
        else:
            image = bpy.data.images.new(i["name"], max(1, i["size"][0]), max(1, i["size"][1]), float_buffer=i["float"])
            if i["source"]:
                image.source = "FILE"
                image.filepath_raw = i["source"]
                note(f"picture {i['name']}: {i['source']} was not found; the path is kept")
        image.name = i["name"]
        set_prop(image.colorspace_settings, "name", i["colorspace"])
        set_prop(image, "alpha_mode", i["alpha_mode"])
        image.use_fake_user = True
        custom(image, i["custom"])
        refs[("images", i["name"])] = image

    for g in S["node_groups"]:
        group = bpy.data.node_groups.new(g["name"], g["kind"])
        kinds = {"VALUE": "NodeSocketFloat", "INT": "NodeSocketInt", "BOOLEAN": "NodeSocketBool", "VECTOR": "NodeSocketVector", "RGBA": "NodeSocketColor", "SHADER": "NodeSocketShader",
                 "STRING": "NodeSocketString", "OBJECT": "NodeSocketObject", "IMAGE": "NodeSocketImage", "GEOMETRY": "NodeSocketGeometry", "COLLECTION": "NodeSocketCollection",
                 "MATERIAL": "NodeSocketMaterial", "ROTATION": "NodeSocketRotation", "MENU": "NodeSocketMenu", "MATRIX": "NodeSocketMatrix"}
        for side, sockets in (("OUTPUT", g["outputs"]), ("INPUT", g["inputs"])):
            for s in sockets:
                item = group.interface.new_socket(s["name"], in_out=side, socket_type=kinds.get(s["kind"], "NodeSocketFloat"))
                if value(s["default"]) is not None and hasattr(item, "default_value"):
                    set_prop(item, "default_value", s["default"])
        custom(group, g["custom"])
        refs[("node_groups", g["name"])] = group

    for kind, collection in (("materials", bpy.data.materials), ("worlds", bpy.data.worlds)):
        for m in S[kind]:
            block = collection.new(m["name"])
            refs[(kind, m["name"])] = block

    for m in S["meshes"]:
        refs[("meshes", m["name"])] = build_mesh(m)
    for c in S["cameras"]:
        refs[("cameras", c["name"])] = bpy.data.cameras.new(c["name"])
    for l in S["lights"]:
        refs[("lights", l["name"])] = bpy.data.lights.new(l["name"], l["kind"])
    for a in S["armatures"]:
        refs[("armatures", a["name"])] = bpy.data.armatures.new(a["name"])
    for c in S["curves"]:
        curve = bpy.data.curves.new(c["name"], {"FONT": "FONT", "HAIR": "CURVE"}.get(c["kind"], "CURVE"))
        refs[("curves", c["name"])] = curve
        if c["kind"] == "HAIR":
            note(f"curve {c['name']}: hair is written as a plain curve")

    for o in S["objects"]:
        data = refs.get(tuple(o["data"])) if o["data"] else None
        refs[("objects", o["name"])] = bpy.data.objects.new(o["name"], data)

    for c in S["collections"]:
        if c["root"]:
            refs[("collections", c["name"])] = scene.collection
        else:
            refs[("collections", c["name"])] = bpy.data.collections.new(c["name"])
    for c in S["collections"]:
        coll = refs[("collections", c["name"])]
        for name in c["objects"]:
            coll.objects.link(refs[("objects", name)])
        for name in c["children"]:
            coll.children.link(refs[("collections", name)])
        coll.hide_render = c["hide_render"]
        coll.hide_viewport = c["hide_viewport"]
    linked = set(scene.collection.all_objects)
    for o in S["objects"]:
        obj = refs[("objects", o["name"])]
        if obj not in linked:
            obj.use_fake_user = True

    for g in S["node_groups"]:
        build_tree(refs[("node_groups", g["name"])], g["tree"])
    for kind in ("materials", "worlds", "lights"):
        for m in S[kind]:
            block = refs[(kind, m["name"])]
            if kind == "lights":
                set_props(block, m["props"])
                if m["use_nodes"]:
                    block.use_nodes = True
                    build_tree(block.node_tree, m["tree"])
            else:
                set_props(block, m["props"])
                if m["use_nodes"]:
                    if hasattr(block, "use_nodes"):
                        block.use_nodes = True
                    build_tree(block.node_tree, m["tree"])
            block.use_fake_user = True
            custom(block, m["custom"])

    for c in S["cameras"]:
        cam = refs[("cameras", c["name"])]
        set_props(cam, c["props"])
        set_props(cam.dof, c["dof"])
        custom(cam, c["custom"])

    for c in S["curves"]:
        curve = refs[("curves", c["name"])]
        set_props(curve, c["props"])
        for name in c["materials"]:
            curve.materials.append(refs.get(("materials", name)) if name else None)
        for s in c["splines"] if c["kind"] != "FONT" else []:
            spline = curve.splines.new(s["kind"])
            points = s["points"]
            if s["kind"] == "BEZIER":
                spline.bezier_points.add(len(points) - 1)
                for bp, p in zip(spline.bezier_points, points):
                    bp.co = p["co"]
                    bp.handle_left_type = bp.handle_right_type = "FREE"
                    bp.handle_left, bp.handle_right = p["handle_left"], p["handle_right"]
                    bp.radius, bp.tilt = p["radius"], p["tilt"]
                for bp, p in zip(spline.bezier_points, points):
                    set_prop(bp, "handle_left_type", p["handle_left_type"] or "FREE")
                    set_prop(bp, "handle_right_type", p["handle_right_type"] or "FREE")
            else:
                spline.points.add(len(points) - 1)
                for sp, p in zip(spline.points, points):
                    sp.co = (*p["co"], p["w"])
                    sp.radius, sp.tilt = p["radius"], p["tilt"]
            spline.use_cyclic_u = s["cyclic"]
            spline.order_u = s["order"]
            spline.use_endpoint_u = s["use_endpoint"]
            spline.use_bezier_u = s["use_bezier"]
            spline.resolution_u = s["resolution"]
            spline.use_smooth = s["smooth"]
            spline.material_index = s["material_index"]
        if c["bevel_object"]:
            curve.bevel_mode = "OBJECT"
            curve.bevel_object = refs.get(("objects", c["bevel_object"]))
        custom(curve, c["custom"])

    # Bones are made in edit mode on an object that uses the armature.
    for a in S["armatures"]:
        arm = refs[("armatures", a["name"])]
        holder = bpy.data.objects.new("xen_holder", arm)
        scene.collection.objects.link(holder)
        bpy.context.view_layer.objects.active = holder
        bpy.ops.object.mode_set(mode="EDIT")
        for b in a["bones"]:
            bone = arm.edit_bones.new(b["name"])
            bone.head, bone.tail, bone.roll = b["head"], b["tail"], b["roll"]
        for b in a["bones"]:
            bone = arm.edit_bones[b["name"]]
            if b["parent"]:
                bone.parent = arm.edit_bones.get(b["parent"])
                bone.use_connect = b["connect"]
            bone.use_deform = b["deform"]
            bone.head_radius, bone.tail_radius = b["head_radius"], b["tail_radius"]
            bone.envelope_distance = b["envelope_distance"]
            set_prop(bone, "inherit_scale", b["inherit_scale"] or "FULL")
            bone.use_inherit_rotation = b["inherit_rotation"]
            bone.use_local_location = b["local_location"]
        bpy.ops.object.mode_set(mode="OBJECT")
        for b in a["bones"]:
            bone = arm.bones[b["name"]]
            set_props(bone, b["props"])
            custom(bone, b["custom"])
            for name in b["collections"]:
                coll = arm.collections_all.get(name) or arm.collections.new(name)
                coll.assign(bone)
        bpy.data.objects.remove(holder)
        arm.pose_position = "REST" if a["rest_position"] else "POSE"
        set_props(arm, a["props"])
        custom(arm, a["custom"])

    for o, d in ((refs[("objects", o["name"])], o) for o in S["objects"]):
        if d["parent"]:
            o.parent = refs[("objects", d["parent"])]
            if d["parent_bone"]:
                o.parent_type = "BONE"
                o.parent_bone = d["parent_bone"]
        o.matrix_parent_inverse = Matrix(d["parent_inverse"])
        set_trs(o, d["trs"])
        set_trs(o, d["delta"], prefix="delta_")
        o.rotation_mode = d["trs"]["mode"]
        set_props(o, d["props"])
        custom(o, d["custom"])

    mesh_data = {m["name"]: m for m in S["meshes"]}
    keyed = set()
    for o, d in ((refs[("objects", o["name"])], o) for o in S["objects"]):
        if d["data"] and d["data"][0] == "meshes":
            data = mesh_data[d["data"][1]]
            for name in data["vertex_groups"]:
                o.vertex_groups.new(name=name)
            if data["name"] not in keyed:
                keyed.add(data["name"])
                groups = {}
                for vertex, weights in enumerate(data["weights"]):
                    for group, weight in weights:
                        groups.setdefault((group, weight), []).append(vertex)
                for (group, weight), verts in groups.items():
                    if group < len(o.vertex_groups):
                        o.vertex_groups[group].add(verts, weight, "REPLACE")
                if data["shape_keys"]:
                    shape_keys(o, data, data["shape_keys"])
        for slot, name in d["overrides"]:
            if slot < len(o.material_slots):
                o.material_slots[slot].link = "OBJECT"
                o.material_slots[slot].material = refs.get(("materials", name)) if name else None
        for m in d["modifiers"]:
            if m["type"] == "NODES" and (m["node_group"] or "").startswith("Smooth by Angle"):
                # Blender brings its own node group for this one.
                try:
                    with bpy.context.temp_override(object=o, active_object=o, selected_objects=[o], selected_editable_objects=[o]):
                        bpy.ops.object.shade_auto_smooth(angle=m["props"].get("Input_1", 0.5235988))
                except Exception as error:
                    note(f"Smooth by Angle on {o.name} could not be added: {error}")
                continue
            try:
                mod = o.modifiers.new(m["name"], m["type"])
            except Exception as error:
                note(f"modifier {m['type']} on {o.name} could not be added: {error}")
                continue
            if mod is None:
                note(f"modifier {m['type']} does not apply to {o.name}")
                continue
            if m["node_group"]:
                mod.node_group = refs.get(("node_groups", m["node_group"]))
            set_props(mod, m["props"], first=("object",))
            mod.show_viewport = m["viewport"]
            mod.show_render = m["render"]

    build_actions()

    for o, d in ((refs[("objects", o["name"])], o) for o in S["objects"]):
        constraints(o, d["constraints"])
        if o.pose:
            for name, p in d["pose"].items():
                bone = o.pose.bones.get(name)
                if bone is None:
                    note(f"pose of missing bone {name} on {o.name}")
                    continue
                set_trs(bone, p["trs"])
                set_props(bone, p["props"])
                custom(bone, p["custom"])
                constraints(bone, p["constraints"])
    for o, d in ((refs[("objects", o["name"])], o) for o in S["objects"]):
        apply_anim(o, d["anim"])
    for kind in ("materials", "worlds", "lights", "cameras", "armatures", "curves"):
        for m in S[kind]:
            apply_anim(refs[(kind, m["name"])], m["anim"])

    if S["scene"]["world"]:
        scene.world = refs.get(("worlds", S["scene"]["world"]))
    if S["scene"]["camera"]:
        scene.camera = refs.get(("objects", S["scene"]["camera"]))
    owners = {"Scene": scene, "RenderSettings": scene.render, "BakeSettings": scene.render.bake, "ImageFormatSettings": scene.render.image_settings,
              "CyclesRenderSettings": getattr(scene, "cycles", None), "EEVEE": scene.eevee, "ColorManagedViewSettings": scene.view_settings,
              "ColorManagedDisplaySettings": scene.display_settings, "UnitSettings": scene.unit_settings, "SceneDisplay": scene.display, "View3DShading": scene.display.shading}
    for kind, props in S["scene"]["settings"].items():
        if props and owners.get(kind) is not None:
            set_props(owners[kind], props, first=("engine", "view_transform", "file_format", "system"))
    custom(scene, {k: v for k, v in S["scene"]["custom"].items() if not k.startswith("_xen:")})
    scene.frame_set(int(S["scene"]["frame"]))
    bpy.ops.wm.save_as_mainfile(filepath=target, compress=True)


main()
