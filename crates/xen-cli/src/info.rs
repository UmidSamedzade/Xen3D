//! `xen info` and `xen check`.
use crate::{cli::{Args, Fail, Res}, load};
use serde_json::{Map, Value, json};
use std::path::Path;
use xen_core::{AttrData, Attribute, DataRef, Document, EvalScene, Id, Mat4, Mesh, Object, ObjectData, Vec3};

fn world_bounds(m: &Mesh, x: &Mat4) -> Option<(Vec3, Vec3)> {
    m.positions.iter().map(|p| x.transform_point3(*p)).fold(None, |b, p| Some(b.map_or((p, p), |(a, c): (Vec3, Vec3)| (a.min(p), c.max(p)))))
}
fn tris(m: &Mesh) -> usize { m.corners_len().saturating_sub(2 * m.faces_len()) }
fn round(v: Vec3) -> Value { json!(v.to_array().map(|x| (x as f64 * 1e6).round() / 1e6)) }

/// The document as data: counts, objects, materials, bones, animation.
pub fn scene_info(doc: &Document, frame: Option<f32>) -> Value {
    let (eval, problems): (Option<EvalScene>, Vec<String>) = match load::evaluate_lenient(doc, frame) {
        Ok((s, p)) => (Some(s), p),
        Err(e) => (None, vec![e.msg]),
    };
    let mut objects = vec![];
    let (mut total_tris, mut total): (usize, Option<(Vec3, Vec3)>) = (0, None);
    for (id, hidden) in doc.scene_objects() {
        let Some(o) = doc.objects.get(id) else { continue };
        let mut j = Map::new();
        j.insert("name".into(), json!(o.name));
        let kind = match o.data { ObjectData::Empty => "EMPTY", ObjectData::Mesh(_) => "MESH", ObjectData::Curve(_) => "CURVE", ObjectData::Light(_) => "LIGHT", ObjectData::Camera(_) => "CAMERA", ObjectData::Armature(_) => "ARMATURE", ObjectData::Block(b) => match doc.blocks.get(b).map(|b| b.kind.as_str()) { Some("MetaBall") => "META", Some("Volume") => "VOLUME", Some("PointCloud") => "POINTCLOUD", _ => "LATTICE" } };
        j.insert("type".into(), json!(kind));
        j.insert("location".into(), round(o.trs.location));
        if o.trs.scale != Vec3::ONE { j.insert("scale".into(), round(o.trs.scale)); }
        if let Some(p) = o.parent.and_then(|p| doc.objects.get(p)) { j.insert("parent".into(), json!(p.name)); }
        if let Some(b) = &o.parent_bone { j.insert("parent_bone".into(), json!(b)); }
        if hidden || o.props.bool("hide_render") { j.insert("hidden".into(), json!(true)); }
        if !o.modifiers.is_empty() { j.insert("modifiers".into(), json!(o.modifiers.iter().map(|m| format!("{} ({})", m.name, m.kind)).collect::<Vec<_>>())); }
        if !o.constraints.is_empty() { j.insert("constraints".into(), json!(o.constraints.iter().map(|m| format!("{} ({})", m.name, m.kind)).collect::<Vec<_>>())); }
        match o.data {
            ObjectData::Mesh(m) => {
                if let Some(m) = doc.mesh(m) {
                    j.insert("verts".into(), json!(m.verts_len()));
                    j.insert("faces".into(), json!(m.faces_len()));
                    j.insert("tris".into(), json!(tris(m)));
                    if !m.uv_maps.is_empty() { j.insert("uv_maps".into(), json!(m.uv_maps)); }
                    if let Some(k) = &m.shape_keys { j.insert("shape_keys".into(), json!(k.keys.iter().map(|k| &k.name).collect::<Vec<_>>())); }
                    let mats: Vec<Value> = (0..m.materials.len()).map(|s| json!(doc.slot_material(o, m, s).and_then(|x| doc.materials.get(x)).map(|x| &x.name))).collect();
                    if !mats.is_empty() { j.insert("materials".into(), json!(mats)); }
                }
            }
            ObjectData::Light(l) => if let Some(l) = doc.lights.get(l) {
                j.insert("light".into(), json!({"kind": l.kind, "energy": l.props.f32("energy")}));
            },
            ObjectData::Camera(c) => {
                if let Some(c) = doc.cameras.get(c) { j.insert("camera".into(), json!({"type": c.props.str("type"), "lens": c.props.f32("lens"), "active": doc.scene.camera == Some(id)})); }
            }
            ObjectData::Armature(a) => if let Some(a) = doc.armatures.get(a) {
                let bones: Vec<Value> = a.bones.iter().map(|b| json!({"name": b.name, "parent": b.parent, "head": round(b.head), "tail": round(b.tail), "roll": b.roll, "deform": b.use_deform})).collect();
                j.insert("bones".into(), json!(bones));
            },
            _ => {}
        }
        if let Some(a) = o.anim.action.and_then(|a| doc.actions.get(a)) { j.insert("action".into(), json!(a.name)); }
        if !o.anim.drivers.is_empty() { j.insert("drivers".into(), json!(o.anim.drivers.len())); }
        if let Some(i) = eval.as_ref().and_then(|s| s.instances.iter().find(|i| i.object == id)) {
            j.insert("evaluated_verts".into(), json!(i.mesh.verts_len()));
            j.insert("evaluated_tris".into(), json!(tris(&i.mesh)));
            total_tris += tris(&i.mesh);
            if let Some((a, b)) = world_bounds(&i.mesh, &i.matrix) {
                j.insert("bounds".into(), json!([round(a), round(b)]));
                j.insert("size".into(), round(b - a));
                if !i.hide_render { total = Some(total.map_or((a, b), |(x, y)| (x.min(a), y.max(b)))); }
            }
        }
        objects.push(Value::Object(j));
    }
    let materials: Vec<Value> = doc.materials.iter().map(|(_, m)| {
        let images: Vec<&str> = m.tree.nodes.values().filter_map(|n| match n.props.get("image")?.as_ref()? { DataRef::Image(i) => doc.images.get(i).map(|i| i.name.as_str()), _ => None }).collect();
        json!({"name": m.name, "nodes": m.tree.nodes.values().map(|n| n.idname.trim_start_matches("ShaderNode")).collect::<Vec<_>>(), "images": images})
    }).collect();
    let actions: Vec<Value> = doc.actions.iter().map(|(_, a)| {
        let keys = a.curves.iter().flat_map(|c| &c.keys).map(|k| k.frame);
        let range = a.frame_range.or_else(|| keys.fold(None, |r: Option<[f32; 2]>, f| Some(r.map_or([f, f], |r| [r[0].min(f), r[1].max(f)]))));
        json!({"name": a.name, "curves": a.curves.len(), "frames": range})
    }).collect();
    let images: Vec<Value> = doc.images.iter().map(|(_, i)| json!({"name": i.name, "size": [i.width, i.height], "colorspace": i.colorspace, "loaded": i.pixels.is_some(), "path": i.filepath})).collect();
    let settings = doc.scene.get("Scene");
    let mut out = json!({
        "file": doc.filepath.as_ref().map(|p| p.display().to_string()),
        "frame": frame.unwrap_or(doc.scene.frame),
        "frame_range": [settings.i32("frame_start"), settings.i32("frame_end")],
        "camera": doc.scene.camera.and_then(|c| doc.objects.get(c)).map(|o| &o.name),
        "world": doc.scene.world.and_then(|w| doc.worlds.get(w)).map(|w| &w.name),
        "total_tris": eval.as_ref().map(|_| total_tris),
        "bounds": total.map(|(a, b)| json!([round(a), round(b)])),
        "objects": objects, "materials": materials, "actions": actions, "images": images,
    });
    if !problems.is_empty() { out["evaluation_problems"] = json!(problems); }
    out
}

fn list(v: &Value) -> String { v.as_array().map(|a| a.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect::<Vec<_>>().join(", ")).unwrap_or_default() }

/// The same, to read.
pub fn scene_text(j: &Value) -> String {
    let mut s = String::new();
    let line = |s: &mut String, t: String| { s.push_str(&t); s.push('\n'); };
    if let Some(f) = j["file"].as_str() { line(&mut s, f.to_string()); }
    line(&mut s, format!("frame {} of {}..{}, camera {}, world {}", j["frame"], j["frame_range"][0], j["frame_range"][1], j["camera"].as_str().unwrap_or("none"), j["world"].as_str().unwrap_or("none")));
    if !j["total_tris"].is_null() { line(&mut s, format!("{} triangles, bounds {}", j["total_tris"], j["bounds"])); }
    for e in j["evaluation_problems"].as_array().into_iter().flatten() { line(&mut s, format!("note: {}", e.as_str().unwrap_or(""))); }
    line(&mut s, "objects:".into());
    for o in j["objects"].as_array().into_iter().flatten() {
        let mut t = format!("  {} [{}]", o["name"].as_str().unwrap_or(""), o["type"].as_str().unwrap_or(""));
        if !o["verts"].is_null() { t += &format!(" {} verts, {} faces, {} tris", o["verts"], o["faces"], o["tris"]); }
        if !o["evaluated_tris"].is_null() && o["evaluated_tris"] != o["tris"] { t += &format!(" (evaluated {} tris)", o["evaluated_tris"]); }
        if !o["size"].is_null() { t += &format!(", size {}", o["size"]); }
        t += &format!(" at {}", o["location"]);
        for (k, label) in [("modifiers", "modifiers"), ("constraints", "constraints"), ("materials", "materials"), ("shape_keys", "shape keys")] {
            if o[k].is_array() { t += &format!("; {label}: {}", list(&o[k])); }
        }
        if let Some(b) = o["bones"].as_array() { t += &format!("; {} bones: {}", b.len(), b.iter().filter_map(|b| b["name"].as_str()).collect::<Vec<_>>().join(", ")); }
        for k in ["parent", "parent_bone", "action"] { if let Some(v) = o[k].as_str() { t += &format!("; {k} {v}"); } }
        if o["hidden"] == json!(true) { t += " (hidden)"; }
        line(&mut s, t);
    }
    for (k, title) in [("materials", "materials:"), ("actions", "actions:"), ("images", "images:")] {
        let Some(a) = j[k].as_array().filter(|a| !a.is_empty()) else { continue };
        line(&mut s, title.into());
        for m in a {
            line(&mut s, match k {
                "materials" => format!("  {}: {}", m["name"].as_str().unwrap_or(""), list(&m["nodes"])),
                "actions" => format!("  {}: {} curves, frames {}", m["name"].as_str().unwrap_or(""), m["curves"], m["frames"]),
                _ => format!("  {} {}x{} {}", m["name"].as_str().unwrap_or(""), m["size"][0], m["size"][1], m["colorspace"].as_str().unwrap_or("")),
            });
        }
    }
    s
}

/// What to do about a problem, in Blender's words so that run_python can follow them.
pub fn next_step(problem: &str) -> &'static str {
    let has = |s: &str| problem.contains(s);
    if has("bevel") || has("Bevel") { "lower the bevel width, or weld and limited-dissolve the slivers before it (bmesh.ops.remove_doubles, dissolve_limit)" }
    else if has("more than two faces") { "remove the inner or doubled faces at those edges; if parts overlap, join them with a boolean union (solver EXACT)" }
    else if has("into the surface") { "bpy.ops.mesh.customdata_custom_splitnormals_clear() on the object, or xen3d.mesh.smooth(mesh); after a mirroring do it last" }
    else if has("folded back") { "change the width of the cut or bevel that left it a little, or bmesh.ops.remove_doubles with a dist just above the face's height" }
    else if has("no faces") { "leave the object out, or look at the boolean or delete that emptied it" }
    else if has("inward") || has("wound opposite") { "bmesh.ops.recalc_face_normals(bm, faces=bm.faces), then check again" }
    else if has("cross") && has("through itself") { "change the bend, rounding or rings at the place named" }
    else if has("cross") || has("overlap") { "if the parts should be one solid, unite them with a BOOLEAN modifier (UNION, use_self)" }
    else if has("not a closed solid") { "close the holes (bmesh.ops.holes_fill on the open edges) or, if the surface is meant to be open, pass allow_open" }
    else if has("repeat") || has("sits on") || has("sit on") { "bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)" }
    else if has("no area") { "bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)" }
    else if has("no face") || has("no edge") { "delete the loose geometry (bmesh.ops.delete with context 'VERTS' or 'EDGES')" }
    else if has("UV map") { "unwrap again: bpy.ops.uv.smart_project() or xen3d.uv.smart(mesh), then check" }
    else { "fix what the message names and run check again" }
}

/// Meshes that a boolean modifier cuts or joins with, and what uses them.
fn operands(doc: &Document) -> std::collections::HashMap<Id<Object>, Vec<String>> {
    let mut out: std::collections::HashMap<Id<Object>, Vec<String>> = Default::default();
    for (_, o) in doc.objects.iter() {
        for m in o.modifiers.iter().filter(|m| m.kind == "BOOLEAN") {
            let mut used = vec![];
            if let Some(DataRef::Object(i)) = m.props.get("object").and_then(|v| v.as_ref()) { used.push(i); }
            if let Some(DataRef::Collection(c)) = m.props.get("collection").and_then(|v| v.as_ref()) && let Some(c) = doc.collections.get(c) { used.extend(c.objects.iter().copied()); }
            for i in used { out.entry(i).or_default().push(format!("{} ({})", o.name, m.name)); }
        }
    }
    out
}

#[derive(Default, Clone)]
pub struct CheckOptions { pub allow_open: bool, pub skip_uv: bool, pub raw: bool, pub object: Option<String>, pub frame: Option<f32>, /// The meshes come from a format that doubles vertices at hard edges.
    pub split: bool, /// Judge every UV map as one for a texture of its own; otherwise only maps that a picture uses are looked at.
    pub uv: bool }

/// Lints every mesh in world space. The second value: whether anything is wrong.
pub fn check(doc: &Document, opt: &CheckOptions) -> Res<(Value, bool)> {
    let only = opt.object.as_deref().map(|n| load::named(doc, n)).transpose()?;
    let (eval, warnings) = if opt.raw { (None, vec![]) } else {
        let (scene, warnings) = load::evaluate_lenient(doc, opt.frame)?;
        (Some(scene), warnings)
    };
    let cuts = operands(doc);
    let scene_objects = doc.scene_objects();
    // A cutter that never shows is a tool, not part of the model: what it does shows in the object it cuts.
    let one = |&(id, collection_hidden): &(Id<Object>, bool)| -> Res<Option<Value>> {
        if only.as_ref().is_some_and(|o| !o.contains(&id)) { return Ok(None); }
        let Some(o) = doc.objects.get(id) else { return Ok(None) };
        let found = match &eval {
            Some(s) => s.instances.iter().find(|i| i.object == id).map(|i| (i.mesh.clone(), i.matrix)),
            None => match o.data { ObjectData::Mesh(m) => doc.mesh(m).map(|m| (m.clone(), o.trs.matrix())), _ => None },
        };
        let used_by = cuts.get(&id);
        let hidden = collection_hidden || o.props.bool("hide_render") || o.props.bool("hide_viewport");
        if let Some(by) = used_by && hidden && only.is_none() {
            return Ok(Some(json!({"object": o.name, "boolean_operand_of": by, "problems": [], "next": []})));
        }
        let Some((mesh, matrix)) = found else { return Ok(None) };
        // Sizes and volumes are those of the object as placed.
        let mut world = (*mesh).clone();
        world.transform(&matrix);
        if matrix.determinant() < 0.0 {
            world.flip_faces(None);
            // Mirroring has already turned the stored normals; the flip, which turns them with the faces, is for a surface seen from its other side.
            if let Some(Attribute { data: AttrData::Float3(n), .. }) = world.attributes.get_mut("custom_normal") { for n in n { *n = -*n; } }
        }
        world.validate().map_err(|e| Fail::job(format!("{}: the mesh is damaged: {e}", o.name)))?;
        let report = if opt.split { xen_mesh::check::lint_split(&world) } else { xen_mesh::check::lint(&world) };
        let (mut problems, mut notes) = (report.problems.clone(), report.warnings.clone());
        if opt.allow_open { problems.retain(|p| !p.ends_with("the mesh is not a closed solid")); }
        if report.faces == 0 && report.edges == 0 && !hidden { problems.push("the mesh is empty, it has no faces".into()); }
        let mut uv = Value::Null;
        let pictures = !opt.skip_uv && report.faces > 0 && xen_mesh::check::pictures_by_uv(doc, o, &world);
        if (pictures || (opt.uv && report.faces > 0)) && world.active_uv_map().is_none() { problems.push(format!("{}, but the mesh has no UV map; unwrap it, as with xen3d.uv.smart", if pictures { "a picture in its material needs a UV map" } else { "UVs were asked for" })); }
        else if pictures || (opt.uv && report.faces > 0) {
            let s = xen_uv::stats(&world)?;
            let (p, w) = xen_mesh::check::uv_verdict(s.collapsed_faces, s.overlap, s.out_of_bounds, [s.texel_density_min, s.texel_density_max], opt.uv); problems.extend(p); notes.extend(w);
            uv = json!({"islands": s.islands, "coverage": s.coverage, "overlap": s.overlap, "overlapping_pairs": s.overlapping_pairs, "flipped_faces": s.flipped_faces, "collapsed_faces": s.collapsed_faces, "out_of_bounds_corners": s.out_of_bounds, "area_stretch": s.area_stretch, "angle_stretch": s.angle_stretch, "texels_per_metre": s.texel_density});
        }
        let mut next: Vec<&str> = vec![];
        for n in problems.iter().map(|p| next_step(p)) { if !next.contains(&n) { next.push(n); } }
        let mut j = serde_json::to_value(&report).map_err(|e| Fail::job(e.to_string()))?;
        j["object"] = json!(o.name);
        j["problems"] = json!(problems);
        j["warnings"] = json!(notes);
        j["uv"] = uv;
        j["next"] = json!(next);
        if let Some(by) = used_by { j["boolean_operand_of"] = json!(by); }
        Ok(Some(j))
    };
    use rayon::prelude::*;
    let reports: Vec<Value> = scene_objects.par_iter().map(one).collect::<Res<Vec<_>>>()?.into_iter().flatten().collect();
    if reports.is_empty() { return Err(Fail::job("nothing to check: no object with a mesh")); }
    let mut bad = reports.iter().any(|r| r["problems"].as_array().is_some_and(|p| !p.is_empty()));
    bad |= !warnings.is_empty();
    let warnings: Vec<Value> = warnings.iter().map(|w| json!({"warning": w, "next": next_step(w)})).collect();
    Ok((json!({"ok": !bad, "objects": reports, "modifier_warnings": warnings}), bad))
}

pub fn check_text(j: &Value) -> String {
    let mut s = String::new();
    for o in j["objects"].as_array().into_iter().flatten() {
        let problems = o["problems"].as_array().cloned().unwrap_or_default();
        if o["verts"].is_null() {
            s += &format!("{}: boolean operand of {} (hidden; not checked on its own)\n", o["object"].as_str().unwrap_or(""), list(&o["boolean_operand_of"]));
            continue;
        }
        s += &format!("{}: {}\n  {} verts, {} faces, {} tris, {} part(s), {}, volume {:.6e} m3, area {:.6e} m2\n",
            o["object"].as_str().unwrap_or(""), if problems.is_empty() { "ok".into() } else { format!("{} problem(s)", problems.len()) },
            o["verts"], o["faces"], o["tris"], o["islands"], if o["closed"] == json!(true) { "closed" } else { "open" }, o["volume"].as_f64().unwrap_or(0.0), o["area"].as_f64().unwrap_or(0.0));
        if let Some(n) = o["split_verts"].as_u64().filter(|n| *n > 0) { s += &format!("  {n} vertices are doubled at hard edges or UV seams, as this format stores them (sharpest {:.0} degrees); counted once here\n", o["sharpest_split"].as_f64().unwrap_or(0.0)); }
        if o["uv"].is_object() {
            let u = &o["uv"];
            let pct = |k: &str| u[k].as_f64().unwrap_or(0.0) * 100.0;
            s += &format!("  uv: {} islands, {:.1}% of the square used, {:.2}% overlapping, {} flipped, {} outside, angle stretch {:.3}, {:.0} texels/m\n",
                u["islands"], pct("coverage"), pct("overlap"), u["flipped_faces"], u["out_of_bounds_corners"], u["angle_stretch"].as_f64().unwrap_or(0.0), u["texels_per_metre"].as_f64().unwrap_or(0.0));
        }
        if o["boolean_operand_of"].is_array() { s += &format!("  also a boolean operand of {}\n", list(&o["boolean_operand_of"])); }
        if let Some(a) = o["thinnest_angle"].as_f64() { s += &format!("  thinnest triangle {a:.2} degrees; {} under 3, of them {} slivers\n", o["thin_tris"], o["sliver_tris"]); }
        for w in o["warnings"].as_array().into_iter().flatten() { s += &format!("  warning: {}\n", w.as_str().unwrap_or("")); }
        for p in problems { s += &format!("  - {}\n", p.as_str().unwrap_or("")); }
        for n in o["next"].as_array().into_iter().flatten() { s += &format!("  next: {}\n", n.as_str().unwrap_or("")); }
    }
    if j["objects"].as_array().is_some_and(|o| o.iter().all(|o| o["uv"].is_null())) { s += "UV maps were not judged: no picture uses one (--uv judges them all)\n"; }
    for w in j["modifier_warnings"].as_array().into_iter().flatten() {
        s += &format!("warning: {}\n  next: {}\n", w["warning"].as_str().unwrap_or(""), w["next"].as_str().unwrap_or(""));
    }
    s
}

pub fn info_command(mut a: Args) -> Res {
    let json_out = a.flag("--json");
    let frame = a.parsed("--frame")?;
    let files = a.finish()?;
    let [file] = files.as_slice() else { return Err(Fail::usage("usage: xen info FILE [--json] [--frame N]")) };
    let j = scene_info(&load::open(Path::new(file))?, frame);
    if json_out { println!("{j:#}"); } else { print!("{}", scene_text(&j)); }
    Ok(())
}

pub fn check_command(mut a: Args) -> Res {
    let json_out = a.flag("--json");
    let opt = CheckOptions { allow_open: a.flag("--allow-open") | a.flag("--open"), skip_uv: a.flag("--no-uv"), uv: a.flag("--uv"), raw: a.flag("--raw"), object: a.value("--object")?.or(a.value("--objects")?), frame: a.parsed("--frame")?, split: false };
    let files = a.finish()?;
    let [file] = files.as_slice() else { return Err(Fail::usage("usage: xen check FILE [--object NAME] [--open] [--uv] [--json]")) };
    let opt = CheckOptions { split: load::doubles_vertices(Path::new(file)), ..opt };
    let (j, bad) = check(&load::open(Path::new(file))?, &opt)?;
    if json_out { println!("{j:#}"); } else { print!("{}", check_text(&j)); }
    if bad { return Err(Fail { code: 1, msg: "problems found".into() }); }
    Ok(())
}
