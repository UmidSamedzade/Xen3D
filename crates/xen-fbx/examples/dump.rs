//! Writes the facts of an imported FBX as JSON, in the form of tests/fixtures/dump_blender.py.
//! `cargo run -p xen-fbx --example dump -- jobs.json outdir`
use serde_json::{Value, json};
use xen_core::*;
use xen_fbx::{FbxImport, math};

fn mat(m: Mat4) -> Value { json!(m.transpose().to_cols_array()) }
fn file_name(p: &str) -> &str { p.rsplit(['/', '\\']).next().unwrap_or(p) }

fn prop(v: &PropValue) -> Value {
    match v {
        PropValue::Bool(b) => json!(b), PropValue::Int(i) => json!(i), PropValue::Float(f) => json!(f), PropValue::Str(s) => json!(s),
        PropValue::Floats(f) => json!(f), PropValue::Strs(s) => json!(s), _ => Value::Null,
    }
}
fn custom(c: &CustomProps) -> Value { Value::Object(c.iter().map(|(k, v)| (k.clone(), prop(v))).collect()) }

fn linear(b: u8) -> f32 { let c = b as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }

fn pose_matrix(a: &Armature, o: &Object, name: &str) -> Mat4 {
    let Some(b) = a.bone(name) else { return Mat4::IDENTITY };
    let rest = |b: &Bone| math::bone_matrix(b.head.as_dvec3(), b.tail.as_dvec3(), b.roll as f64).as_mat4();
    let basis = o.pose.get(name).map(|p| p.trs.matrix()).unwrap_or(Mat4::IDENTITY);
    match b.parent.as_deref().and_then(|p| a.bone(p)) {
        Some(p) => pose_matrix(a, o, &p.name) * rest(p).inverse() * rest(b) * basis,
        None => rest(b) * basis,
    }
}

fn world(doc: &Document, id: Id<Object>) -> Mat4 {
    let o = doc.objects.get(id).unwrap();
    let basis = o.trs.matrix();
    let Some(p) = o.parent else { return basis };
    let mut pw = world(doc, p);
    if let (Some(bone), Some(po)) = (&o.parent_bone, doc.objects.get(p))
        && let ObjectData::Armature(a) = po.data {
            let a = doc.armatures.get(a).unwrap();
            if let Some(b) = a.bone(bone) { pw = pw * pose_matrix(a, po, bone) * Mat4::from_translation(Vec3::new(0.0, (b.tail - b.head).length(), 0.0)); }
        }
    pw * o.parent_inverse * basis
}

fn mesh(doc: &Document, m: &Mesh) -> Value {
    let normals = m.corner_normals();
    let flag = |name: &str, d: Domain, n: usize| -> Vec<u8> { m.bools(name, d).map(|v| v.iter().map(|&b| b as u8).collect()).unwrap_or_else(|| vec![0; n]) };
    let mut colors = vec![];
    for (name, a) in &m.attributes {
        match &a.data {
            AttrData::ByteColor(v) => colors.push(json!([name, "CORNER", "BYTE_COLOR", v.iter().flat_map(|c| [linear(c[0]), linear(c[1]), linear(c[2]), c[3] as f32 / 255.0]).collect::<Vec<_>>()])),
            AttrData::Color(v) => colors.push(json!([name, "CORNER", "FLOAT_COLOR", v.iter().flatten().collect::<Vec<_>>()])),
            _ => {}
        }
    }
    let keys = m.shape_keys.as_ref().map(|k| k.keys.iter().map(|k| json!({"name": k.name, "value": k.value, "min": k.slider_min, "max": k.slider_max, "group": k.vertex_group, "co": k.positions.iter().flat_map(|p| p.to_array()).collect::<Vec<_>>()})).collect::<Vec<_>>());
    json!({
        "name": m.name, "verts": m.positions.iter().flat_map(|p| p.to_array()).collect::<Vec<_>>(),
        "edges": m.edges.iter().flatten().collect::<Vec<_>>(), "faces": m.iter_faces().collect::<Vec<_>>(),
        "normals": normals.iter().flat_map(|p| p.to_array()).collect::<Vec<_>>(),
        "sharp_face": flag("sharp_face", Domain::Face, m.faces_len()), "sharp_edge": flag("sharp_edge", Domain::Edge, m.edges_len()),
        "custom_normals": m.attr("custom_normal").is_some(),
        "material_index": (0..m.faces_len()).map(|f| m.material_index(f)).collect::<Vec<_>>(),
        "materials": m.materials.iter().map(|s| s.and_then(|i| doc.materials.get(i)).map(|x| x.name.clone())).collect::<Vec<_>>(),
        "uvs": m.uv_maps.iter().map(|u| json!([u, m.uv(u).unwrap().iter().flat_map(|p| p.to_array()).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "active_uv": m.uv_maps.get(m.active_uv), "colors": colors, "groups": m.vertex_groups,
        "weights": (0..m.verts_len()).map(|v| m.weights.get(v).map(|w| w.iter().map(|x| json!([x.0, x.1])).collect::<Vec<_>>()).unwrap_or_default()).collect::<Vec<_>>(),
        "keys": keys, "custom": custom(&m.custom),
    })
}

fn material(doc: &Document, m: &Material) -> Value {
    let mut nodes = vec![];
    for (name, n) in &m.tree.nodes {
        let mut inputs = serde_json::Map::new();
        for (i, s) in n.inputs.iter().enumerate() {
            if m.tree.source(name, i).is_none() { inputs.insert(s.identifier.clone(), prop(&s.default)); }
        }
        let mut v = json!({"name": name, "type": n.idname, "inputs": inputs});
        if let Some(PropValue::Ref(DataRef::Image(i))) = n.props.get("image") {
            let img = doc.images.get(*i).unwrap();
            v["image"] = json!([img.name, file_name(&img.filepath), img.colorspace, std::path::Path::new(&img.filepath).is_file() || img.packed.is_some()]);
            v["extension"] = json!(n.props.str("extension"));
        }
        nodes.push(v);
    }
    let links: Vec<Value> = m.tree.links.iter().map(|l| json!([l.from_node, m.tree.nodes[&l.from_node].outputs[l.from_socket].identifier, l.to_node, m.tree.nodes[&l.to_node].inputs[l.to_socket].identifier])).collect();
    json!({"name": m.name, "custom": custom(&m.custom), "nodes": nodes, "links": links, "diffuse": m.props.floats::<4>("diffuse_color"), "metallic": m.props.f32("metallic"), "roughness": m.props.f32("roughness")})
}

fn sorted<'a, T>(it: impl Iterator<Item = &'a T>, name: impl Fn(&T) -> &str) -> Vec<&'a T> { let mut v: Vec<&T> = it.collect(); v.sort_by(|a, b| name(a).cmp(name(b))); v }

fn dump(doc: &Document) -> Value {
    let mut ids = doc.objects.ids();
    ids.sort_by_key(|&i| doc.objects.get(i).unwrap().name.clone());
    let (mut objects, mut meshes, mut lights, mut cameras) = (vec![], vec![], vec![], vec![]);
    let action = |a: &AnimData| a.action.map(|i| json!([doc.actions.get(i).unwrap().name, a.action_slot]));
    for &id in &ids {
        let o = doc.objects.get(id).unwrap();
        let (kind, data) = match o.data {
            ObjectData::Empty => ("EMPTY", None),
            ObjectData::Mesh(m) => { let m = doc.mesh(m).unwrap(); meshes.push(mesh(doc, m)); ("MESH", Some(m.name.clone())) }
            ObjectData::Armature(a) => ("ARMATURE", Some(doc.armatures.get(a).unwrap().name.clone())),
            ObjectData::Block(_) => ("BLOCK", None),
            ObjectData::Light(l) => {
                let l = doc.lights.get(l).unwrap();
                lights.push(json!({"name": l.name, "type": l.kind, "color": l.props.floats::<3>("color"), "energy": l.props.f32("energy"), "spot_size": l.props.f32("spot_size"), "spot_blend": l.props.f32("spot_blend"), "use_shadow": l.props.bool("use_shadow")}));
                ("LIGHT", Some(l.name.clone()))
            }
            ObjectData::Camera(c) => {
                let c = doc.cameras.get(c).unwrap();
                let p = &c.props;
                cameras.push(json!({"name": c.name, "type": p.str("type"), "lens": p.f32("lens"), "sensor_width": p.f32("sensor_width"), "sensor_height": p.f32("sensor_height"), "clip_start": p.f32("clip_start"), "clip_end": p.f32("clip_end"), "ortho_scale": p.f32("ortho_scale"), "shift_x": p.f32("shift_x"), "shift_y": p.f32("shift_y"), "sensor_fit": p.str("sensor_fit")}));
                ("CAMERA", Some(c.name.clone()))
            }
            ObjectData::Curve(_) => ("CURVE", None),
        };
        let pose: Vec<Value> = match o.data {
            ObjectData::Armature(a) => doc.armatures.get(a).unwrap().bones.iter().map(|b| { let p = &o.pose[&b.name]; json!({"name": b.name, "basis": mat(p.trs.matrix()), "mode": "QUATERNION", "custom": custom(&p.custom)}) }).collect(),
            _ => vec![],
        };
        objects.push(json!({
            "name": o.name, "type": kind, "data": data, "parent": o.parent.map(|p| doc.objects.get(p).unwrap().name.clone()),
            "parent_type": if o.parent_bone.is_some() { "BONE" } else { "OBJECT" }, "parent_bone": o.parent_bone.clone().unwrap_or_default(),
            "world": mat(world(doc, id)), "basis": mat(o.trs.matrix()), "parent_inverse": mat(o.parent_inverse),
            "location": o.trs.location.to_array(), "scale": o.trs.scale.to_array(), "rotation_mode": "XYZ", "euler": o.trs.euler.to_array(),
            "modifiers": o.modifiers.iter().map(|m| if m.kind == "SUBSURF" { json!([m.kind, m.name, Value::Null, m.props.i32("levels"), m.props.i32("render_levels")]) } else { json!([m.kind, m.name, m.props.object("object").map(|i| doc.objects.get(i).unwrap().name.clone())]) }).collect::<Vec<_>>(),
            "anim": action(&o.anim), "custom": custom(&o.custom), "pose": pose,
        }));
    }
    let armatures: Vec<Value> = sorted(doc.armatures.iter().map(|x| x.1), |a| &a.name).iter().map(|a| json!({"name": a.name, "bones": a.bones.iter().map(|b| json!({
        "name": b.name, "parent": b.parent, "connect": b.use_connect, "head": b.head.to_array(), "tail": b.tail.to_array(),
        "matrix": mat(math::bone_matrix(b.head.as_dvec3(), b.tail.as_dvec3(), b.roll as f64).as_mat4()), "inherit_scale": b.inherit_scale, "custom": custom(&b.custom)})).collect::<Vec<_>>()})).collect();
    let actions: Vec<Value> = sorted(doc.actions.iter().map(|x| x.1), |a| &a.name).iter().map(|a| {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for k in a.curves.iter().flat_map(|c| &c.keys) { lo = lo.min(k.frame); hi = hi.max(k.frame); }
        if hi < lo { (lo, hi) = (0.0, 0.0); }
        json!({"name": a.name, "range": [lo, hi], "curves": a.curves.iter().map(|c| json!({"slot": c.slot, "path": c.data_path, "index": c.array_index, "group": c.group, "interp": if c.keys.is_empty() { vec![] } else { vec!["LINEAR"] }, "keys": c.keys.iter().flat_map(|k| [k.frame, k.value]).collect::<Vec<_>>()})).collect::<Vec<_>>()})
    }).collect();
    let r = doc.scene.get("RenderSettings");
    json!({"objects": objects, "meshes": meshes, "armatures": armatures,
        "materials": sorted(doc.materials.iter().map(|x| x.1), |a| &a.name).iter().map(|m| material(doc, m)).collect::<Vec<_>>(),
        "actions": actions, "lights": lights, "cameras": cameras,
        "scene": {"fps": r.i32("fps"), "fps_base": r.f32("fps_base"), "frame_start": 1, "frame_end": 250, "frame": 1}})
}

fn options(j: &Value) -> FbxImport {
    let mut o = FbxImport::default();
    for (k, v) in j.as_object().into_iter().flatten() {
        let (b, s, f) = (v.as_bool().unwrap_or(false), v.as_str().unwrap_or("").to_string(), v.as_f64().unwrap_or(0.0) as f32);
        match k.as_str() {
            "ignore_leaf_bones" => o.ignore_leaf_bones = b, "automatic_bone_orientation" => o.automatic_bone_orientation = b, "force_connect_children" => o.force_connect_children = b,
            "primary_bone_axis" => o.primary_bone_axis = s, "secondary_bone_axis" => o.secondary_bone_axis = s, "use_manual_orientation" => o.use_manual_orientation = b,
            "axis_forward" => o.axis_forward = s, "axis_up" => o.axis_up = s, "global_scale" => o.global_scale = f, "use_anim" => o.use_anim = b, "colors_type" => o.colors_type = s,
            "use_subsurf" => o.use_subsurf = b, "bake_space_transform" => o.bake_space_transform = b,
            _ => panic!("dump: unknown option {k}"),
        }
    }
    o
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let jobs: Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("job list")).expect("json");
    for j in jobs.as_array().expect("a list") {
        let name = j["name"].as_str().expect("name");
        let opt = options(&j["options"]);
        let mut best = f64::MAX;
        let mut result = Err(XenError::invalid("not run"));
        for _ in 0..3 {
            let mut doc = Document::new();
            let t = std::time::Instant::now();
            let r = xen_fbx::import(&mut doc, j["path"].as_str().expect("path"), &opt);
            best = best.min(t.elapsed().as_secs_f64());
            result = r.map(|_| doc);
        }
        let out = match result {
            Ok(doc) => { let mut v = dump(&doc); v["seconds"] = json!(best); println!("OK {name} {best:.3} s objects {}", doc.objects.len()); v }
            Err(e) => { println!("FAIL {name} {e}"); json!({"error": e.to_string()}) }
        };
        std::fs::write(format!("{}/{name}.xen.json", args[1]), serde_json::to_string(&out).expect("json")).expect("write");
    }
}
