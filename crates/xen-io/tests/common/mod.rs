//! Compares a document with a scene dump written by Blender (fixtures/dump_scene.py).
#![allow(dead_code)]
use serde_json::Value;
use std::path::PathBuf;
use xen_core::*;

pub fn fixture(rel: &str) -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(rel) }
pub fn dump(rel: &str) -> Value { serde_json::from_str(&std::fs::read_to_string(fixture(rel)).expect("fixture")).expect("fixture is JSON") }
pub fn scratch(name: &str) -> PathBuf { let p = PathBuf::from(option_env!("CARGO_TARGET_TMPDIR").unwrap_or("target/tmp")).join(name); std::fs::create_dir_all(&p).expect("scratch"); p }

fn nums(v: &Value) -> Vec<f32> {
    match v { Value::Number(n) => vec![n.as_f64().unwrap_or(f64::NAN) as f32], Value::Bool(b) => vec![*b as u8 as f32], Value::Array(a) => a.iter().flat_map(nums).collect(), _ => vec![] }
}
pub fn close(what: &str, ours: &[f32], theirs: &Value, tol: f32) {
    let t = nums(theirs);
    assert_eq!(ours.len(), t.len(), "{what}: length, ours {ours:?} theirs {t:?}");
    for (i, (a, b)) in ours.iter().zip(&t).enumerate() { assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}[{i}]: ours {a} theirs {b}"); }
}
fn flat3(v: &[Vec3]) -> Vec<f32> { v.iter().flat_map(|p| p.to_array()).collect() }
fn sorted_edges(m: &Mesh, keep: impl Fn(usize) -> bool) -> Vec<Vec<u32>> {
    let mut e: Vec<Vec<u32>> = m.edges.iter().enumerate().filter(|x| keep(x.0)).map(|(_, e)| vec![e[0].min(e[1]), e[0].max(e[1])]).collect();
    e.sort();
    e
}
fn ints(v: &Value) -> Vec<Vec<u32>> { v.as_array().into_iter().flatten().map(|x| x.as_array().into_iter().flatten().map(|n| n.as_u64().unwrap_or(0) as u32).collect()).collect() }

pub fn world(doc: &Document, id: Id<Object>) -> Mat4 {
    let o = doc.objects.get(id).expect("object");
    let local = o.trs.matrix();
    match o.parent { Some(p) if o.parent_bone.is_none() => world(doc, p) * o.parent_inverse * local, _ => local }
}
pub fn rows(m: Mat4) -> Vec<f32> { m.transpose().to_cols_array().to_vec() }

pub struct Tolerance { pub position: f32, pub normal: f32, /// Compare flat/smooth flags on meshes with custom normals (where they do not change shading).
    pub flat_flags: bool }
impl Default for Tolerance { fn default() -> Self { Self { position: 1e-5, normal: 2e-3, flat_flags: true } } }

pub fn check_mesh(doc: &Document, name: &str, m: &Mesh, want: &Value, tol: &Tolerance) {
    m.validate().expect("valid mesh");
    close(&format!("{name} vertices"), &flat3(&m.positions), &want["verts"], tol.position);
    assert_eq!(m.iter_faces().map(|f| f.to_vec()).collect::<Vec<_>>(), ints(&want["faces"]), "{name}: faces");
    assert_eq!(sorted_edges(m, |_| true), ints(&want["edges"]), "{name}: edges");
    let index: Vec<f32> = (0..m.faces_len()).map(|f| m.material_index(f) as f32).collect();
    close(&format!("{name} material_index"), &index, &want["material_index"], 0.0);
    let mats: Vec<Value> = m.materials.iter().map(|x| x.and_then(|x| doc.materials.get(x)).map_or(Value::Null, |x| x.name.clone().into())).collect();
    assert_eq!(&mats, want["materials"].as_array().expect("materials"), "{name}: material slots");
    let uvs = want["uvs"].as_object().expect("uvs");
    assert_eq!(m.uv_maps.len(), uvs.len(), "{name}: UV map count");
    for (k, v) in uvs { close(&format!("{name} uv {k}"), &m.uv(k).unwrap_or_else(|| panic!("{name}: no UV map {k}; has {:?}", m.uv_maps)).iter().flat_map(|u| u.to_array()).collect::<Vec<_>>(), v, 1e-5); }
    // Blender gives the corners of zero-area faces no normal; they are invisible, so they are not compared.
    let faces = m.corner_faces();
    let wanted = nums(&want["normals"]);
    let mut ours = flat3(&m.corner_normals());
    if ours.len() == wanted.len() { for (c, &f) in faces.iter().enumerate() { if m.face_area(f as usize) < 1e-12 { ours[c * 3..c * 3 + 3].copy_from_slice(&wanted[c * 3..c * 3 + 3]); } } }
    close(&format!("{name} corner normals"), &ours, &want["normals"], tol.normal);
    assert_eq!(m.vec3s("custom_normal", Domain::Corner).is_some(), want["custom"].as_bool().expect("custom"), "{name}: has custom normals");
    let sharp: Vec<f32> = (0..m.faces_len()).map(|f| m.bools("sharp_face", Domain::Face).is_some_and(|s| s[f]) as u8 as f32).collect();
    let mut sharp = sharp;
    // Whether a sliver counts as having an area differs by rounding.
    for (f, s) in sharp.iter_mut().enumerate() { if m.face_area(f) < 1e-12 { if let Some(w) = want["sharp_face"].get(f) { *s = w.as_bool().unwrap_or(false) as u8 as f32; } } }
    if tol.flat_flags || !want["custom"].as_bool().unwrap_or(false) { close(&format!("{name} sharp_face"), &sharp, &want["sharp_face"], 0.0); }
    assert_eq!(sorted_edges(m, |e| m.bools("sharp_edge", Domain::Edge).is_some_and(|s| s[e])), ints(&want["sharp_edge"]), "{name}: sharp edges");
    let colors = want["colors"].as_object().expect("colors");
    for (k, c) in colors {
        let a = m.attr(k).unwrap_or_else(|| panic!("{name}: no colour attribute {k}"));
        assert_eq!(format!("{:?}", a.domain).to_uppercase(), c["domain"].as_str().expect("domain"), "{name}: colour domain");
        let ours: Vec<f32> = match &a.data {
            AttrData::Color(v) => v.iter().flatten().copied().collect(),
            AttrData::ByteColor(v) => v.iter().flat_map(|c| [xen_io::image::srgb_to_linear(c[0] as f32 / 255.0), xen_io::image::srgb_to_linear(c[1] as f32 / 255.0), xen_io::image::srgb_to_linear(c[2] as f32 / 255.0), c[3] as f32 / 255.0]).collect(),
            other => panic!("{name}: colour attribute stored as {other:?}"),
        };
        close(&format!("{name} colours {k}"), &ours, &c["v"], 2e-3);
    }
}

pub fn check_tree(doc: &Document, what: &str, t: &NodeTree, want: &Value) {
    let nodes = want["nodes"].as_object().expect("nodes");
    let mut ours: Vec<&String> = t.nodes.keys().collect();
    let mut theirs: Vec<&String> = nodes.keys().collect();
    ours.sort(); theirs.sort();
    assert_eq!(ours, theirs, "{what}: node names");
    for (name, w) in nodes {
        let n = &t.nodes[name];
        assert_eq!(n.idname, w["type"].as_str().expect("type"), "{what}/{name}");
        close(&format!("{what}/{name} location"), &n.location, &w["location"], 1e-4);
        assert_eq!(n.label, w["label"].as_str().expect("label"), "{what}/{name}: label");
        for s in w["inputs"].as_array().expect("inputs") {
            if s["v"].is_null() { continue; }
            let id = s["id"].as_str().expect("id");
            let socket = n.inputs.iter().find(|x| x.identifier == id).unwrap_or_else(|| panic!("{what}/{name}: no input {id}"));
            let label = format!("{what}/{name}.{id}");
            match &socket.default {
                PropValue::Floats(v) => close(&label, &v.iter().map(|&x| x as f32).collect::<Vec<_>>(), &s["v"], 1e-5),
                PropValue::Float(v) => close(&label, &[*v as f32], &s["v"], 1e-5),
                PropValue::Int(v) => close(&label, &[*v as f32], &s["v"], 1e-5),
                PropValue::Bool(v) => close(&label, &[*v as u8 as f32], &s["v"], 0.0),
                PropValue::Str(v) => assert_eq!(v, s["v"].as_str().unwrap_or(""), "{label}"),
                _ => {}
            }
        }
        for s in w["outputs"].as_array().expect("outputs") {
            if s["v"].is_null() { continue; }
            let id = s["id"].as_str().expect("id");
            let socket = n.outputs.iter().find(|x| x.identifier == id).expect("output");
            if let Some(v) = socket.default.as_floats() { close(&format!("{what}/{name} out {id}"), &v.iter().map(|&x| x as f32).collect::<Vec<_>>(), &s["v"], 1e-5); }
            else if let Some(v) = socket.default.as_f64() { close(&format!("{what}/{name} out {id}"), &[v as f32], &s["v"], 1e-5); }
        }
        for (k, v) in w["props"].as_object().expect("props") {
            let got = n.props.get(k);
            match v {
                Value::String(s) if k == "image" => { let Some(PropValue::Ref(DataRef::Image(i))) = got else { panic!("{what}/{name}: no image") }; assert_eq!(&doc.images.get(*i).expect("image").name, s, "{what}/{name}: image"); }
                Value::String(s) if k == "node_tree" => assert_eq!(&doc.node_groups.get(n.group.expect("group")).expect("group").name, s),
                Value::String(s) => if let Some(g) = got.and_then(|g| g.as_str()) { assert_eq!(g, s, "{what}/{name}.{k}") },
                Value::Bool(b) => if let Some(g) = got.and_then(|g| g.as_bool()) { assert_eq!(g, *b, "{what}/{name}.{k}") },
                Value::Number(x) => if let Some(g) = got.and_then(|g| g.as_f64()) { assert!((g - x.as_f64().unwrap_or(0.0)).abs() < 1e-5, "{what}/{name}.{k}: {g} vs {x}") },
                _ => {}
            }
        }
    }
    let mut links: Vec<(String, usize, String, usize)> = t.links.iter().map(|l| (l.from_node.clone(), l.from_socket, l.to_node.clone(), l.to_socket)).collect();
    links.sort();
    let mut theirs: Vec<(String, usize, String, usize)> = want["links"].as_array().expect("links").iter().map(|l| (l[0].as_str().unwrap_or("").into(), l[1].as_u64().unwrap_or(0) as usize, l[2].as_str().unwrap_or("").into(), l[3].as_u64().unwrap_or(0) as usize)).collect();
    theirs.sort();
    assert_eq!(links, theirs, "{what}: links");
}

pub fn check_materials(doc: &Document, want: &Value) {
    let mats = want["materials"].as_object().expect("materials");
    let mut ours: Vec<&str> = doc.materials.iter().map(|m| m.1.name.as_str()).collect();
    ours.sort_unstable();
    let mut theirs: Vec<&str> = mats.keys().map(|s| s.as_str()).collect();
    theirs.sort_unstable();
    assert_eq!(ours, theirs, "material names");
    for (name, w) in mats {
        let m = doc.materials.iter().find(|m| &m.1.name == name).expect("material").1;
        check_tree(doc, name, &m.tree, &w["tree"]);
        for k in ["metallic", "roughness"] { close(&format!("{name}.{k}"), &[m.props.f32(k)], &w[k], 1e-5); }
        close(&format!("{name}.diffuse_color"), &m.props.floats::<4>("diffuse_color"), &w["diffuse_color"], 1e-5);
        assert_eq!(m.props.str("surface_render_method"), w["surface_render_method"].as_str().expect("method"), "{name}: render method");
        assert_eq!(m.props.bool("use_backface_culling"), w["use_backface_culling"].as_bool().expect("culling"), "{name}: culling");
    }
}

/// Every object of the dump exists with the same transform and data.
pub fn check_scene(doc: &Document, want: &Value, tol: &Tolerance) {
    let objects = want["objects"].as_object().expect("objects");
    let mut ours: Vec<&str> = doc.objects.iter().map(|o| o.1.name.as_str()).collect();
    ours.sort_unstable();
    let mut theirs: Vec<&str> = objects.keys().map(|s| s.as_str()).collect();
    theirs.sort_unstable();
    assert_eq!(ours, theirs, "object names");
    for (name, w) in objects {
        let id = doc.object_named(name).expect("object");
        let o = doc.objects.get(id).expect("object");
        let parent = o.parent.and_then(|p| doc.objects.get(p)).map(|p| p.name.as_str());
        assert_eq!(parent, w["parent"].as_str(), "{name}: parent");
        assert_eq!(o.parent_bone.as_deref(), w["parent_bone"].as_str(), "{name}: parent bone");
        if o.parent_bone.is_none() {
            close(&format!("{name} matrix_world"), &rows(world(doc, id)), &w["matrix_world"], 2e-5);
        } else {
            close(&format!("{name} location"), &o.trs.location.to_array(), &w["location"], 2e-5);
            let q = o.trs.rotation();
            let want = nums(&w["rotation_quaternion"]);
            let dot = q.w * want[0] + q.x * want[1] + q.y * want[2] + q.z * want[3];
            assert!(dot.abs() > 0.99999, "{name}: rotation {q:?} vs {want:?}");
        }
        if w["type"] == "MESH" {
            let ObjectData::Mesh(mid) = o.data else { panic!("{name}: not a mesh") };
            let m = doc.mesh(mid).expect("mesh");
            check_mesh(doc, name, m, &w["mesh"], tol);
            let groups: Vec<&str> = w["vertex_groups"].as_array().expect("groups").iter().filter_map(|x| x.as_str()).collect();
            assert_eq!(m.vertex_groups, groups, "{name}: vertex groups");
            if !groups.is_empty() {
                let want_w = w["weights"].as_array().expect("weights");
                for (v, ws) in want_w.iter().enumerate() {
                    let mut got: Vec<(u16, f32)> = m.weights.get(v).map(|x| x.to_vec()).unwrap_or_default();
                    got.sort_by_key(|x| x.0);
                    close(&format!("{name} weights of vertex {v}"), &got.iter().flat_map(|x| [x.0 as f32, x.1]).collect::<Vec<_>>(), ws, 1e-5);
                }
            }
        }
    }
}

/// What feeds an input, written as an expression, so wiring is compared without depending on node names or positions.
fn expression(t: &NodeTree, doc: &Document, node: &str, depth: u32) -> String {
    let n = &t.nodes[node];
    let mut s = n.idname.trim_start_matches("ShaderNode").to_string();
    if !n.label.is_empty() { s += &format!("'{}'", n.label); }
    for k in ["operation", "data_type", "blend_type", "uv_map", "interpolation", "extension", "space"] {
        if matches!((n.idname.as_str(), k), ("ShaderNodeMath", "operation") | ("ShaderNodeMix", "data_type" | "blend_type") | ("ShaderNodeUVMap", "uv_map") | ("ShaderNodeNormalMap", "uv_map") | ("ShaderNodeTexImage", "interpolation" | "extension")) {
            s += &format!(",{}", n.props.get(k).and_then(|v| v.as_str()).unwrap_or(""));
        }
    }
    if let Some(PropValue::Ref(DataRef::Image(i))) = n.props.values.get("image") { s += &format!(",{}", doc.images.get(*i).expect("image").name); }
    if depth > 12 { return s; }
    let mut parts = vec![];
    for (i, socket) in n.inputs.iter().enumerate() {
        if let Some(l) = t.source(node, i) {
            parts.push(format!("{}<-{}.{}", socket.identifier, expression(t, doc, &l.from_node, depth + 1), l.from_socket));
        } else if relevant(n, &socket.identifier) {
            let v: Vec<f64> = socket.default.as_floats().map(|v| v.to_vec()).or_else(|| socket.default.as_f64().map(|v| vec![v])).unwrap_or_default();
            parts.push(format!("{}={:?}", socket.identifier, v.iter().map(|x| (x * 1e4).round() / 1e4).collect::<Vec<_>>()));
        }
    }
    format!("{s}({})", parts.join(" "))
}
fn relevant(n: &Node, id: &str) -> bool {
    match n.idname.as_str() {
        "ShaderNodeBsdfPrincipled" => ["Base Color", "Metallic", "Roughness", "IOR", "Alpha", "Transmission Weight", "Emission Color", "Emission Strength", "Specular IOR Level"].contains(&id),
        "ShaderNodeMix" => ["Factor_Float", "A_Color", "B_Color"].contains(&id),
        "ShaderNodeMath" => id == "Value" || id == "Value_001" || (id == "Value_002" && n.props.get("operation").and_then(|v| v.as_str()) == Some("WRAP")),
        "ShaderNodeMapping" => ["Location", "Rotation", "Scale"].contains(&id),
        "ShaderNodeNormalMap" => id == "Strength",
        _ => false,
    }
}

/// The dump of a tree turned into a `NodeTree`, for the same expression form.
fn tree_from_dump(doc: &Document, want: &Value) -> NodeTree {
    let mut t = NodeTree::default();
    for (name, w) in want["nodes"].as_object().expect("nodes") {
        let idname = w["type"].as_str().expect("type");
        if idname == "NodeFrame" { continue; }
        let mut n = Node::new(idname).expect("node type");
        n.label = w["label"].as_str().unwrap_or("").into();
        for (k, v) in w["props"].as_object().expect("props") {
            if k == "image" { let id = doc.images.iter().find(|i| Some(i.1.name.as_str()) == v.as_str()).unwrap_or_else(|| panic!("no image {v}")).0; n.props.set_raw(k, PropValue::Ref(DataRef::Image(id))); }
            else if let Some(x) = v.as_str() { n.props.set_raw(k, x); }
        }
        // Group sockets are not in the schema.
        if idname == "ShaderNodeGroup" { n.inputs = w["inputs"].as_array().expect("inputs").iter().map(|s| Socket { name: String::new(), identifier: s["id"].as_str().unwrap_or("").into(), kind: "VALUE".into(), default: PropValue::from_json(&s["v"]), hide_value: false }).collect(); }
        for s in w["inputs"].as_array().expect("inputs") {
            if s["v"].is_null() { continue; }
            if let Some(x) = n.inputs.iter_mut().find(|x| Some(x.identifier.as_str()) == s["id"].as_str()) { x.default = PropValue::from_json(&s["v"]); }
        }
        t.nodes.insert(name.clone(), n);
    }
    for l in want["links"].as_array().expect("links") {
        t.links.push(Link { from_node: l[0].as_str().unwrap_or("").into(), from_socket: l[1].as_u64().unwrap_or(0) as usize, to_node: l[2].as_str().unwrap_or("").into(), to_socket: l[3].as_u64().unwrap_or(0) as usize });
    }
    t
}

/// Every material: the same things feed the material output and the glTF group.
pub fn check_wiring(doc: &Document, want: &Value) {
    let mats = want["materials"].as_object().expect("materials");
    let mut ours: Vec<&str> = doc.materials.iter().map(|m| m.1.name.as_str()).collect();
    ours.sort_unstable();
    let mut theirs: Vec<&str> = mats.keys().map(|s| s.as_str()).collect();
    theirs.sort_unstable();
    assert_eq!(ours, theirs, "material names");
    for (name, w) in mats {
        let m = doc.materials.iter().find(|m| &m.1.name == name).expect("material").1;
        let other = tree_from_dump(doc, &w["tree"]);
        for idname in ["ShaderNodeOutputMaterial", "ShaderNodeGroup"] {
            let roots = |t: &NodeTree| { let mut r: Vec<String> = t.nodes.iter().filter(|n| n.1.idname == idname).map(|n| expression(t, doc, n.0, 0)).collect(); r.sort(); r };
            assert_eq!(roots(&m.tree), roots(&other), "material {name}: {idname}");
        }
        assert_eq!(m.props.str("surface_render_method"), w["surface_render_method"].as_str().expect("method"), "{name}: render method");
        assert_eq!(m.props.bool("use_backface_culling"), w["use_backface_culling"].as_bool().expect("culling"), "{name}: culling");
    }
    for (name, w) in want["images"].as_object().expect("images") {
        let i = doc.images.iter().find(|i| &i.1.name == name).unwrap_or_else(|| panic!("no image {name}")).1;
        assert_eq!((i.colorspace.as_str(), i.alpha_mode.as_str()), (w["colorspace"].as_str().unwrap_or(""), w["alpha_mode"].as_str().unwrap_or("")), "image {name}");
        assert_eq!(i.packed.is_some(), w["packed"].as_bool().unwrap_or(false), "image {name}: packed");
        close(&format!("image {name} size"), &[i.width as f32, i.height as f32], &w["size"], 0.0);
    }
}

/// Lights, cameras, armatures, shape keys and actions.
pub fn check_rigging(doc: &Document, want: &Value) {
    for (name, w) in want["objects"].as_object().expect("objects") {
        let o = doc.objects.get(doc.object_named(name).unwrap_or_else(|| panic!("no object {name}"))).expect("object");
        match o.data {
            ObjectData::Light(l) => {
                let l = doc.lights.get(l).expect("light");
                assert_eq!(l.kind, w["light"]["type"].as_str().expect("type"), "{name}");
                close(&format!("{name} energy"), &[l.props.f32("energy")], &w["light"]["energy"], 1e-4);
                close(&format!("{name} color"), &l.props.floats::<3>("color"), &w["light"]["color"], 1e-5);
                if l.kind == "SPOT" { close(&format!("{name} spot"), &[l.props.f32("spot_size"), l.props.f32("spot_blend")], &serde_json::json!([w["light"]["spot_size"], w["light"]["spot_blend"]]), 1e-4); }
            }
            ObjectData::Camera(c) => {
                let c = doc.cameras.get(c).expect("camera");
                let w = &w["camera"];
                assert_eq!(c.props.str("type"), w["type"].as_str().expect("type"), "{name}");
                assert_eq!(c.props.str("sensor_fit"), w["sensor_fit"].as_str().expect("fit"), "{name}");
                if c.props.str("type") == "PERSP" { close(&format!("{name} lens"), &[c.props.f32("lens")], &w["lens"], 1e-4); } else { close(&format!("{name} scale"), &[c.props.f32("ortho_scale")], &w["ortho_scale"], 1e-4); }
                close(&format!("{name} clip"), &[c.props.f32("clip_start"), c.props.f32("clip_end")], &w["clip"], 1e-4);
            }
            ObjectData::Armature(a) => {
                let a = doc.armatures.get(a).expect("armature");
                let bones = w["bones"].as_array().expect("bones");
                assert_eq!(a.bones.len(), bones.len(), "{name}: bone count");
                for wb in bones {
                    let b = a.bone(wb["name"].as_str().expect("name")).unwrap_or_else(|| panic!("no bone {}", wb["name"]));
                    assert_eq!(b.parent.as_deref(), wb["parent"].as_str(), "bone {}", b.name);
                    close(&format!("bone {} head", b.name), &b.head.to_array(), &wb["head"], 1e-4);
                    close(&format!("bone {} tail", b.name), &b.tail.to_array(), &wb["tail"], 1e-4);
                    close(&format!("bone {} matrix", b.name), &rows(xen_anim::bone_rest_matrix(b)), &wb["matrix"], 1e-4);
                }
            }
            ObjectData::Mesh(m) => {
                let m = doc.mesh(m).expect("mesh");
                if let Some(keys) = w["mesh"]["shape_keys"].as_array() {
                    let ours = &m.shape_keys.as_ref().expect("shape keys").keys;
                    assert_eq!(ours.len(), keys.len(), "{name}: shape key count");
                    for (k, wk) in ours.iter().zip(keys) {
                        assert_eq!(k.name, wk["name"].as_str().expect("name"));
                        close(&format!("{name} key {}", k.name), &flat3(&k.positions), &wk["co"], 1e-5);
                    }
                }
                let modifiers: Vec<&str> = o.modifiers.iter().map(|m| m.kind.as_str()).collect();
                assert_eq!(modifiers, w["modifiers"].as_array().expect("modifiers").iter().filter_map(|x| x.as_str()).collect::<Vec<_>>(), "{name}: modifiers");
            }
            _ => {}
        }
    }
    let actions = want["actions"].as_object().expect("actions");
    assert_eq!(doc.actions.len(), actions.len(), "action count");
    for (name, curves) in actions {
        let a = doc.actions.iter().find(|a| &a.1.name == name).unwrap_or_else(|| panic!("no action {name}")).1;
        let curves = curves.as_array().expect("curves");
        assert_eq!(a.curves.len(), curves.len(), "{name}: curve count");
        for w in curves {
            let (slot, path, index) = (w["slot"].as_str().expect("slot"), w["path"].as_str().expect("path"), w["index"].as_u64().expect("index") as u32);
            let c = a.curves.iter().find(|c| c.slot == slot && c.data_path == path && c.array_index == index).unwrap_or_else(|| panic!("no curve {slot} {path}[{index}]; have {:?}", a.curves.iter().map(|c| (&c.slot, &c.data_path, c.array_index)).collect::<Vec<_>>()));
            assert_eq!(c.group, w["group"].as_str().expect("group"), "{path}");
            let keys = w["keys"].as_array().expect("keys");
            assert_eq!(c.keys.len(), keys.len(), "{path}: key count");
            for (k, wk) in c.keys.iter().zip(keys) {
                close(&format!("{path}[{index}] key"), &[k.frame, k.value], &serde_json::json!([wk[0], wk[1]]), 1e-4);
                assert_eq!(k.interpolation, wk[2].as_str().expect("interp"), "{path}");
            }
        }
    }
}
