//! `xen convert`: between every supported format; `.blend` is written by an installed Blender from a neutral dump.
use crate::{cli::{Args, Fail, Res}, load};
use serde_json::{Map, Value, json};
use std::{path::{Path, PathBuf}, process::{Command, Stdio}};
use xen_core::{AnimData, AttrData, Constraint, CustomProps, DataRef, Document, Domain, Mat4, NodeTree, ObjectData, PropBag, PropValue, Socket, Trs};

const BUILDER: &str = include_str!("../py/to_blend.py");

/// XEN_BLENDER, then PATH, then the newest install in the usual places.
pub fn find_blender() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("XEN_BLENDER").filter(|p| !p.is_empty()) { return Some(p.into()).filter(|p: &PathBuf| p.is_file()); }
    let exe = if cfg!(windows) { "blender.exe" } else { "blender" };
    let me = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    // Skip ourselves: `xen` may stand in for `blender` on PATH.
    let on_path = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(exe)).find(|f| f.is_file() && f.canonicalize().ok() != me));
    let roots = ["ProgramFiles", "ProgramW6432"].iter().filter_map(std::env::var_os).map(|r| PathBuf::from(r).join("Blender Foundation"));
    let version = |p: &Path| -> Vec<u32> { p.file_name().map(|n| n.to_string_lossy().split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect()).unwrap_or_default() };
    let installed = roots.filter_map(|r| std::fs::read_dir(r).ok()).flatten().flatten().map(|d| d.path()).filter(|d| d.join(exe).is_file()).max_by_key(|d| version(d)).map(|d| d.join(exe));
    installed.or(on_path).or_else(|| Some(PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender")).filter(|p| p.is_file()))
}

/// Binary arrays beside the JSON.
struct Blob(Vec<u8>);
impl Blob {
    fn put(&mut self, kind: &str, width: usize, bytes: &[u8]) -> Value {
        let at = self.0.len();
        self.0.extend_from_slice(bytes);
        json!({"at": at, "bytes": bytes.len(), "type": kind, "width": width})
    }
    fn f32(&mut self, width: usize, v: impl Iterator<Item = f32>) -> Value { self.put("f4", width, &v.flat_map(f32::to_le_bytes).collect::<Vec<u8>>()) }
    fn i32(&mut self, width: usize, v: impl Iterator<Item = i32>) -> Value { self.put("i4", width, &v.flat_map(i32::to_le_bytes).collect::<Vec<u8>>()) }
    fn attr(&mut self, d: &AttrData) -> Value {
        match d {
            AttrData::Bool(v) => { let mut j = self.put("u1", 1, &v.iter().map(|&b| b as u8).collect::<Vec<u8>>()); j["kind"] = json!("BOOLEAN"); j }
            AttrData::Int(v) => { let mut j = self.i32(1, v.iter().copied()); j["kind"] = json!("INT"); j }
            AttrData::Float(v) => { let mut j = self.f32(1, v.iter().copied()); j["kind"] = json!("FLOAT"); j }
            AttrData::Float2(v) => { let mut j = self.f32(2, v.iter().flat_map(|p| p.to_array())); j["kind"] = json!("FLOAT2"); j }
            AttrData::Float3(v) => { let mut j = self.f32(3, v.iter().flat_map(|p| p.to_array())); j["kind"] = json!("FLOAT_VECTOR"); j }
            AttrData::Color(v) => { let mut j = self.f32(4, v.iter().flatten().copied()); j["kind"] = json!("FLOAT_COLOR"); j }
            AttrData::ByteColor(v) => { let mut j = self.f32(4, v.iter().flatten().map(|&c| c as f32 / 255.0)); j["kind"] = json!("BYTE_COLOR"); j }
            AttrData::Quat(v) => { let mut j = self.f32(4, v.iter().flatten().copied()); j["kind"] = json!("QUATERNION"); j }
            AttrData::Str(v) => json!({"kind": "STRING", "values": v}),
        }
    }
}

fn key_of(doc: &Document, r: DataRef) -> Option<(&'static str, String)> {
    Some(match r {
        DataRef::Object(i) => ("objects", doc.objects.get(i)?.name.clone()),
        DataRef::Mesh(i) => ("meshes", doc.meshes.get(i)?.name.clone()),
        DataRef::Material(i) => ("materials", doc.materials.get(i)?.name.clone()),
        DataRef::Image(i) => ("images", doc.images.get(i)?.name.clone()),
        DataRef::Light(i) => ("lights", doc.lights.get(i)?.name.clone()),
        DataRef::Camera(i) => ("cameras", doc.cameras.get(i)?.name.clone()),
        DataRef::World(i) => ("worlds", doc.worlds.get(i)?.name.clone()),
        DataRef::Armature(i) => ("armatures", doc.armatures.get(i)?.name.clone()),
        DataRef::Action(i) => ("actions", doc.actions.get(i)?.name.clone()),
        DataRef::Curve(i) => ("curves", doc.curves.get(i)?.name.clone()),
        DataRef::Collection(i) => ("collections", doc.collections.get(i)?.name.clone()),
        DataRef::NodeGroup(i) => ("node_groups", doc.node_groups.get(i)?.name.clone()),
        DataRef::Block(i) => { let b = doc.blocks.get(i)?; (block_list(&b.kind), b.name.clone()) }
        DataRef::Scene => ("scenes", doc.scene.name.clone()),
    })
}

fn value(doc: &Document, v: &PropValue) -> Value {
    match v {
        PropValue::None => Value::Null,
        PropValue::Bool(b) => json!(b),
        PropValue::Int(i) => json!(i),
        PropValue::Float(f) => json!(f),
        PropValue::Str(s) => json!(s),
        PropValue::Floats(f) => json!(f),
        PropValue::Strs(s) => json!({"set": s}),
        PropValue::Ref(r) => key_of(doc, *r).map(|(k, n)| json!({"ref": [k, n]})).unwrap_or(Value::Null),
        PropValue::Ramp(r) => json!({"ramp": r}),
        PropValue::Curves(c) => json!({"curves": c}),
    }
}
fn props(doc: &Document, p: &PropBag) -> Value { Value::Object(p.values.iter().map(|(k, v)| (k.clone(), value(doc, v))).collect()) }
fn custom(doc: &Document, p: &CustomProps) -> Value { Value::Object(p.iter().map(|(k, v)| (k.clone(), value(doc, v))).collect()) }
fn socket(doc: &Document, s: &Socket) -> Value { json!({"name": s.name, "id": s.identifier, "kind": s.kind, "default": value(doc, &s.default)}) }
fn tree(doc: &Document, t: &NodeTree) -> Value {
    let nodes: Vec<Value> = t.nodes.iter().map(|(name, n)| json!({
        "name": name, "type": n.idname, "label": n.label, "location": n.location, "mute": n.mute, "props": props(doc, &n.props),
        "group": n.group.and_then(|g| doc.node_groups.get(g)).map(|g| &g.name),
        "inputs": n.inputs.iter().map(|s| socket(doc, s)).collect::<Vec<_>>(), "outputs": n.outputs.iter().map(|s| socket(doc, s)).collect::<Vec<_>>(),
    })).collect();
    let links: Vec<Value> = t.links.iter().map(|l| json!([l.from_node, l.from_socket, l.to_node, l.to_socket])).collect();
    json!({"nodes": nodes, "links": links, "active": t.active})
}
fn anim(doc: &Document, a: &AnimData) -> Value {
    let drivers: Vec<Value> = a.drivers.iter().map(|d| json!({
        "data_path": d.data_path, "index": d.array_index, "type": d.kind, "expression": d.expression, "mute": d.mute, "keys": d.keys, "polynomial": d.polynomial,
        "vars": d.vars.iter().map(|v| json!({"name": v.name, "type": v.kind, "targets": v.targets.iter().map(|t| json!({
            "id": t.id.and_then(|r| key_of(doc, r)), "data_path": t.data_path, "bone": t.bone, "transform_type": t.transform_type, "transform_space": t.transform_space, "rotation_mode": t.rotation_mode,
        })).collect::<Vec<_>>()})).collect::<Vec<_>>(),
    })).collect();
    json!({"action": a.action.and_then(|i| doc.actions.get(i)).map(|x| &x.name), "slot": a.action_slot, "drivers": drivers})
}
fn constraints(doc: &Document, c: &[Constraint]) -> Value {
    c.iter().map(|c| json!({
        "name": c.name, "type": c.kind, "mute": c.mute, "influence": c.influence, "props": props(doc, &c.props),
        "targets": c.targets.iter().map(|t| json!({"object": t.object.and_then(|o| doc.objects.get(o)).map(|o| &o.name), "bone": t.bone, "weight": t.weight})).collect::<Vec<_>>(),
    })).collect::<Vec<_>>().into()
}
fn rows(m: &Mat4) -> Value { json!(m.transpose().to_cols_array_2d()) }
fn trs(t: &Trs) -> Value {
    let mode = format!("{:?}", t.mode);
    let mode = match mode.as_str() { "Quaternion" => "QUATERNION".into(), "AxisAngle" => "AXIS_ANGLE".into(), m => m.to_ascii_uppercase() };
    json!({"location": t.location.to_array(), "mode": mode, "euler": t.euler.to_array(), "quat": [t.quat.w, t.quat.x, t.quat.y, t.quat.z], "axis_angle": t.axis_angle, "scale": t.scale.to_array()})
}

/// Writes scene.json and data.bin (and the pictures) into `dir`.
pub fn dump(doc: &Document, dir: &Path) -> Res {
    let mut blob = Blob(vec![]);
    let mut images = vec![];
    for (id, image) in doc.images.iter() {
        let mut image = image.clone();
        if image.packed.is_none() && image.pixels.is_none() {
            let mut d = doc.clone();
            match xen_io::image::ensure_loaded(&mut d, id) {
                Ok(()) => if let Some(i) = d.images.get(id) { image = i.clone(); },
                Err(e) => eprintln!("xen: picture '{}' is kept as a path only: {e}", image.name),
            }
        }
        let float = matches!(image.pixels, Some(xen_core::Pixels::F32(_)));
        let file = match (&image.packed, &image.pixels) {
            (Some(bytes), _) => {
                let ext = load::extension(Path::new(&image.filepath));
                let p = dir.join(format!("image{}.{}", images.len(), if ext.is_empty() { "png".into() } else { ext }));
                std::fs::write(&p, bytes.as_slice())?;
                Some(p)
            }
            (None, Some(_)) => {
                let p = dir.join(format!("image{}.{}", images.len(), if float { "exr" } else { "png" }));
                xen_io::image::save(&image, &p, &xen_io::image::SaveOptions { color_depth: if float { 32 } else { 8 }, ..Default::default() })?;
                Some(p)
            }
            _ => None,
        };
        let source = (!image.filepath.is_empty()).then(|| doc.abspath(&image.filepath).display().to_string());
        images.push(json!({"name": image.name, "file": file.map(|p| p.display().to_string()), "source": source, "size": [image.width, image.height], "float": float,
            "colorspace": image.colorspace, "alpha_mode": image.alpha_mode, "custom": custom(doc, &image.custom)}));
    }
    let meshes: Vec<Value> = doc.meshes.iter().map(|(_, m)| {
        let attributes: Vec<Value> = m.attributes.iter().map(|(name, a)| {
            let mut j = blob.attr(&a.data);
            j["name"] = json!(name);
            j["domain"] = json!(match a.domain { Domain::Point => "POINT", Domain::Edge => "EDGE", Domain::Face => "FACE", Domain::Corner => "CORNER" });
            j
        }).collect();
        let shape_keys = m.shape_keys.as_ref().map(|s| json!({"relative": s.relative, "eval_time": s.eval_time, "anim": anim(doc, &s.anim), "keys": s.keys.iter().map(|k| json!({
            "name": k.name, "value": k.value, "min": k.slider_min, "max": k.slider_max, "mute": k.mute, "relative_to": k.relative_to, "vertex_group": k.vertex_group,
            "positions": blob.f32(3, k.positions.iter().flat_map(|p| p.to_array())),
        })).collect::<Vec<_>>()}));
        let weights: Vec<Vec<(u16, f32)>> = m.weights.iter().map(|w| w.to_vec()).collect();
        json!({
            "name": m.name,
            "positions": blob.f32(3, m.positions.iter().flat_map(|p| p.to_array())),
            "edges": blob.i32(2, m.edges.iter().flatten().map(|&v| v as i32)),
            "corner_vert": blob.i32(1, m.corner_vert.iter().map(|&v| v as i32)),
            "corner_edge": blob.i32(1, m.corner_edge.iter().map(|&v| v as i32)),
            "face_offsets": blob.i32(1, m.face_offsets.iter().map(|&v| v as i32)),
            "attributes": attributes, "uv_maps": m.uv_maps, "active_uv": m.active_uv, "active_render_uv": m.active_render_uv, "active_color": m.active_color,
            "materials": m.materials.iter().map(|x| x.and_then(|i| doc.materials.get(i)).map(|x| &x.name)).collect::<Vec<_>>(),
            "vertex_groups": m.vertex_groups, "weights": weights, "shape_keys": shape_keys, "custom": custom(doc, &m.custom),
        })
    }).collect();
    let objects: Vec<Value> = doc.objects.iter().map(|(_, o)| {
        let data = match o.data {
            ObjectData::Empty => Value::Null,
            ObjectData::Mesh(i) => json!(doc.meshes.get(i).map(|x| ("meshes", &x.name))),
            ObjectData::Curve(i) => json!(doc.curves.get(i).map(|x| ("curves", &x.name))),
            ObjectData::Light(i) => json!(doc.lights.get(i).map(|x| ("lights", &x.name))),
            ObjectData::Camera(i) => json!(doc.cameras.get(i).map(|x| ("cameras", &x.name))),
            ObjectData::Armature(i) => json!(doc.armatures.get(i).map(|x| ("armatures", &x.name))),
            ObjectData::Block(i) => json!(doc.blocks.get(i).map(|x| (block_list(&x.kind), &x.name))),
        };
        let pose: Map<String, Value> = o.pose.iter().map(|(n, p)| (n.clone(), json!({"trs": trs(&p.trs), "constraints": constraints(doc, &p.constraints), "props": props(doc, &p.props), "custom": custom(doc, &p.custom)}))).collect();
        let overrides: Vec<Value> = o.material_overrides.iter().map(|(s, m)| json!([s, m.and_then(|i| doc.materials.get(i)).map(|x| &x.name)])).collect();
        json!({
            "name": o.name, "data": data, "parent": o.parent.and_then(|p| doc.objects.get(p)).map(|p| &p.name), "parent_bone": o.parent_bone,
            "parent_inverse": rows(&o.parent_inverse), "trs": trs(&o.trs), "delta": trs(&o.delta),
            "modifiers": o.modifiers.iter().map(|m| json!({"name": m.name, "type": m.kind, "viewport": m.show_viewport, "render": m.show_render, "props": props(doc, &m.props), "node_group": m.node_group.and_then(|g| doc.node_groups.get(g)).map(|g| &g.name)})).collect::<Vec<_>>(),
            "constraints": constraints(doc, &o.constraints), "pose": pose, "overrides": overrides, "props": props(doc, &o.props), "anim": anim(doc, &o.anim), "custom": custom(doc, &o.custom),
        })
    }).collect();
    let collections: Vec<Value> = doc.collections.iter().map(|(id, c)| json!({
        "name": c.name, "root": id == doc.scene.root,
        "objects": c.objects.iter().filter_map(|&o| doc.objects.get(o)).map(|o| &o.name).collect::<Vec<_>>(),
        "children": c.children.iter().filter_map(|&o| doc.collections.get(o)).map(|o| &o.name).collect::<Vec<_>>(),
        "hide_render": c.hide_render, "hide_viewport": c.hide_viewport,
    })).collect();
    let armatures: Vec<Value> = doc.armatures.iter().map(|(_, a)| json!({
        "name": a.name, "rest_position": a.rest_position, "props": props(doc, &a.props), "anim": anim(doc, &a.anim), "custom": custom(doc, &a.custom),
        "bones": a.bones.iter().map(|b| json!({"name": b.name, "parent": b.parent, "connect": b.use_connect, "head": b.head.to_array(), "tail": b.tail.to_array(), "roll": b.roll, "deform": b.use_deform,
            "head_radius": b.head_radius, "tail_radius": b.tail_radius, "envelope_distance": b.envelope_distance, "inherit_scale": b.inherit_scale, "inherit_rotation": b.use_inherit_rotation,
            "local_location": b.use_local_location, "collections": b.collections, "props": props(doc, &b.props), "custom": custom(doc, &b.custom)})).collect::<Vec<_>>(),
    })).collect();
    let actions: Vec<Value> = doc.actions.iter().map(|(_, a)| json!({"name": a.name, "curves": a.curves, "frame_range": a.frame_range, "custom": custom(doc, &a.custom)})).collect();
    let curves: Vec<Value> = doc.curves.iter().map(|(_, c)| json!({
        "name": c.name, "kind": c.kind, "splines": c.splines, "materials": c.materials.iter().map(|x| x.and_then(|i| doc.materials.get(i)).map(|x| &x.name)).collect::<Vec<_>>(),
        "bevel_object": c.bevel_object.and_then(|o| doc.objects.get(o)).map(|o| &o.name), "props": props(doc, &c.props), "anim": anim(doc, &c.anim), "custom": custom(doc, &c.custom),
    })).collect();
    let manifest = json!({
        "scene": {"name": doc.scene.name, "camera": doc.scene.camera.and_then(|c| doc.objects.get(c)).map(|o| &o.name), "world": doc.scene.world.and_then(|w| doc.worlds.get(w)).map(|w| &w.name),
            "frame": doc.scene.frame, "custom": custom(doc, &doc.scene.custom), "settings": doc.scene.settings.iter().map(|(k, p)| (k.clone(), props(doc, p))).collect::<Map<String, Value>>()},
        "images": images, "meshes": meshes, "objects": objects, "collections": collections, "armatures": armatures, "actions": actions, "curves": curves,
        "materials": doc.materials.iter().map(|(_, m)| json!({"name": m.name, "use_nodes": m.use_nodes, "tree": tree(doc, &m.tree), "props": props(doc, &m.props), "anim": anim(doc, &m.anim), "custom": custom(doc, &m.custom)})).collect::<Vec<_>>(),
        "worlds": doc.worlds.iter().map(|(_, m)| json!({"name": m.name, "use_nodes": m.use_nodes, "tree": tree(doc, &m.tree), "props": props(doc, &m.props), "anim": anim(doc, &m.anim), "custom": custom(doc, &m.custom)})).collect::<Vec<_>>(),
        "lights": doc.lights.iter().map(|(_, l)| json!({"name": l.name, "kind": l.kind, "use_nodes": l.use_nodes, "tree": tree(doc, &l.tree), "props": props(doc, &l.props), "anim": anim(doc, &l.anim), "custom": custom(doc, &l.custom)})).collect::<Vec<_>>(),
        "cameras": doc.cameras.iter().map(|(_, c)| json!({"name": c.name, "props": props(doc, &c.props), "dof": props(doc, &c.dof), "anim": anim(doc, &c.anim), "custom": custom(doc, &c.custom)})).collect::<Vec<_>>(),
        "node_groups": doc.node_groups.iter().map(|(_, g)| json!({"name": g.name, "kind": g.kind, "tree": tree(doc, &g.tree), "inputs": g.inputs.iter().map(|s| socket(doc, s)).collect::<Vec<_>>(), "outputs": g.outputs.iter().map(|s| socket(doc, s)).collect::<Vec<_>>(), "custom": custom(doc, &g.custom)})).collect::<Vec<_>>(),
    });
    std::fs::write(dir.join("data.bin"), blob.0)?;
    std::fs::write(dir.join("scene.json"), serde_json::to_vec(&manifest).map_err(|e| Fail::job(e.to_string()))?)?;
    Ok(())
}

/// A fresh folder for scratch files, removed by the caller.
pub fn temp_dir(tag: &str) -> Res<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let p = std::env::temp_dir().join(format!("xen-{tag}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&p)?;
    Ok(p)
}

pub fn write_blend(doc: &Document, out: &Path, force: bool) -> Res {
    if out.exists() && !force { return Err(Fail::job(format!("{} exists and .blend files are never overwritten unasked; pick another name or pass --force", out.display()))); }
    let blender = find_blender().ok_or_else(|| Fail::job("writing .blend needs Blender, which is not installed here (looked at XEN_BLENDER, PATH and 'Program Files/Blender Foundation'). Install Blender, set XEN_BLENDER, or convert to .fbx or .xen instead"))?;
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(d)?; }
    let out = std::path::absolute(out)?;
    let dir = temp_dir("blend")?;
    let result = (|| {
        dump(doc, &dir)?;
        let script = dir.join("to_blend.py");
        std::fs::write(&script, BUILDER)?;
        let done = Command::new(&blender).args(["-b", "--factory-startup", "--python-exit-code", "1", "--python"]).arg(&script).arg("--").arg(&dir).arg(&out)
            .stdin(Stdio::null()).output().map_err(|e| Fail::job(format!("could not start {}: {e}", blender.display())))?;
        let text = String::from_utf8_lossy(&done.stdout);
        for line in text.lines().filter_map(|l| l.strip_prefix("XEN ")) { eprintln!("xen: {line}"); }
        if !done.status.success() || !out.is_file() {
            let tail: Vec<&str> = text.lines().chain(std::str::from_utf8(&done.stderr).unwrap_or("").lines()).filter(|l| !l.trim().is_empty()).collect();
            return Err(Fail::job(format!("Blender could not build the file:\n{}", tail[tail.len().saturating_sub(25)..].join("\n"))));
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Writes `doc` to `out`, whatever its format, and returns what the file lacks.
pub fn write(doc: &Document, out: &Path, force: bool, frame: Option<f32>, objects: Option<&str>) -> Res<Vec<String>> {
    let ids = objects.map(|n| load::named(doc, n)).transpose()?.unwrap_or_default();
    if load::extension(out) == "blend" {
        if !ids.is_empty() { return Err(Fail::usage("--objects does not apply to .blend output")); }
        return write_blend(doc, out, force).map(|()| vec![]);
    }
    load::save(doc, out, frame, &ids)
}

pub fn command(mut a: Args) -> Res {
    let force = a.flag("--force");
    let frame = a.parsed("--frame")?;
    let objects = a.value("--objects")?;
    let files = a.finish()?;
    let [from, to] = files.as_slice() else { return Err(Fail::usage("usage: xen convert INPUT OUTPUT [--force] [--objects A,B]; see `xen convert --help`")) };
    let (from, to) = (Path::new(from), Path::new(to));
    let same = from.canonicalize().ok().zip(to.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    if same { return Err(Fail::usage("input and output are the same file; choose another output name")); }
    let doc = load::open(from)?;
    for n in write(&doc, to, force, frame, objects.as_deref())? { eprintln!("xen: warning: {n}"); }
    println!("{}", to.display());
    Ok(())
}


/// Where `bpy.data` lists a kind of block.
fn block_list(kind: &str) -> &'static str { match kind { "Lattice" => "lattices", "MetaBall" => "metaballs", "Volume" => "volumes", "PointCloud" => "pointclouds", "ParticleSettings" => "particles", _ => "textures" } }
