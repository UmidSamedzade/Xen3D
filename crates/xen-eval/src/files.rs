//! What goes into a file: which objects, with copies made by collection instances as objects of their own, and shapes that the format has no word for as meshes.
use crate::{EvalOptions, Report, all_shown, evaluate_noted, world::Frame};
use std::{collections::{HashMap, HashSet}, sync::Arc};
use xen_core::{doc::unique_name, *};

/// What an exporter is asked for.
#[derive(Clone, Copy, Debug)]
pub struct Wanted<'a> {
    pub frame: f32, pub render: bool,
    /// obj, ply, stl, fbx or gltf.
    pub kind: &'a str,
    /// What the scene shows: all its objects but the hidden ones, or the listed ones whether hidden or not. Off: just the list, as Blender's exporters take it.
    pub seen: bool,
    pub objects: Option<&'a [Id<Object>]>,
    /// Modifiers are to be applied.
    pub apply: bool,
    /// Skeletons go along, so that a skinned mesh is written at rest.
    pub skins: bool,
    /// Curves, text and the like go along.
    pub others: bool,
}
pub struct Outgoing {
    pub doc: Document, pub eval: EvalScene, pub objects: Vec<Id<Object>>,
    /// Meshes to write in place of the evaluated ones: skinned ones at rest with their other modifiers, and those whose shape keys must stay.
    pub meshes: HashMap<Id<Object>, Arc<Mesh>>,
    /// What is left out or otherwise not as the scene shows it.
    pub notes: Vec<String>, pub report: Report,
}

fn names(l: &[&str]) -> String { let mut s = l.iter().take(8).copied().collect::<Vec<_>>().join(", "); if l.len() > 8 { s += &format!(" and {} more", l.len() - 8); } s }
/// The objects a finished shape or place depends on by name: cutters, mirror and other centres, targets.
fn helpers(doc: &Document, o: &Object, out: &mut HashSet<Id<Object>>) {
    for v in o.modifiers.iter().flat_map(|m| m.props.values.values()).chain(o.constraints.iter().flat_map(|c| c.props.values.values())) {
        match v.as_ref() { Some(DataRef::Object(i)) => { out.insert(i); } Some(DataRef::Collection(c)) => out.extend(doc.objects_under(c).into_iter().map(|x| x.0)), _ => {} }
    }
}
fn others(o: &Object) -> Vec<&str> { o.modifiers.iter().filter(|m| m.show_viewport && m.kind != "ARMATURE").map(|m| m.kind.as_str()).collect() }
fn skinned(doc: &Document, o: &Object) -> bool { o.modifiers.iter().any(|m| m.kind == "ARMATURE" && m.show_viewport && m.props.object("object").and_then(|a| doc.objects.get(a)).is_some_and(|a| matches!(a.data, ObjectData::Armature(_)))) }
fn keyed(doc: &Document, o: &Object) -> bool { matches!(o.data, ObjectData::Mesh(m) if doc.mesh(m).is_some_and(|m| m.shape_keys.as_ref().is_some_and(|k| k.keys.len() > 1))) }

/// Blender's "Smooth by Angle", which `object.shade_auto_smooth` adds: its angle, and whether it does away with sharp edges marked by hand.
pub(crate) fn by_angle(doc: &Document, m: &Modifier) -> Option<(f32, bool)> {
    let g = doc.node_groups.get(m.node_group?)?; if m.kind != "NODES" || !g.name.starts_with("Smooth by Angle") { return None; }
    Some((m.props.values.get("Input_1").and_then(PropValue::as_f64).map_or(30f32.to_radians(), |v| v as f32), m.props.values.get("Socket_1").and_then(PropValue::as_bool).unwrap_or(false)))
}
/// Hard edges by angle, on smooth faces only; flat ones stay flat.
pub(crate) fn shade(m: &mut Mesh, angle: f32, over: bool) -> Result<()> { if over { m.attributes.shift_remove("sharp_edge"); } xen_mesh::normals::set_sharp_from_angle(m, angle) }

/// The document as the exporter of a format needs it.
pub fn outgoing(doc: &Document, w: &Wanted) -> Result<Outgoing> {
    let mut d = doc.clone(); let mut notes = vec![]; let all = doc.scene_objects(); let unseen: HashSet<Id<Object>> = all.iter().filter(|(i, h)| *h || doc.objects.get(*i).is_some_and(|o| o.props.bool("hide_render") || o.props.bool("hide_viewport"))).map(|x| x.0).collect();
    let mut objects: Vec<Id<Object>> = w.objects.map_or_else(|| all.iter().map(|x| x.0).collect(), <[_]>::to_vec); for i in &objects { if !doc.objects.contains(*i) { return Err(XenError::not_found("an object to export (it was deleted)")); } }
    let solid = |o: &Object| matches!(o.data, ObjectData::Mesh(_) | ObjectData::Curve(_) | ObjectData::Block(_)) || o.props.str("instance_type") == "COLLECTION"; let name = |i: &Id<Object>| doc.objects.get(*i).map_or("", |o| o.name.as_str());
    let used = { let mut u = HashSet::new(); for i in &objects { if !unseen.contains(i) && let Some(o) = doc.objects.get(*i) { helpers(doc, o, &mut u); } } u };
    if w.seen && w.objects.is_none() {
        // A hidden skeleton or empty stays if something seen hangs from it.
        let mut keep: HashSet<Id<Object>> = HashSet::new();
        for i in objects.iter().filter(|i| !unseen.contains(i)) {
            if let Some(o) = doc.objects.get(*i) { keep.extend(o.modifiers.iter().filter(|m| m.kind == "ARMATURE").filter_map(|m| m.props.object("object"))); }
            let mut p = doc.objects.get(*i).and_then(|o| o.parent); let mut n = 0; while let Some(q) = p && n < 1000 { keep.insert(q); p = doc.objects.get(q).and_then(|o| o.parent); n += 1; }
        }
        let gone = |i: &Id<Object>| unseen.contains(i) && doc.objects.get(*i).is_some_and(|o| solid(o) || !keep.contains(i));
        let lost: Vec<&str> = objects.iter().filter(|i| gone(i) && !used.contains(i) && doc.objects.get(**i).is_some_and(solid)).map(name).collect(); if !lost.is_empty() { notes.push(format!("hidden objects are left out: {}; show them, or name the objects to write", names(&lost))); }
        objects.retain(|i| !gone(i));
    } else if w.seen { for i in &objects { if let Some(o) = d.objects.get_mut(*i) && o.props.bool("hide_viewport") { o.props.set_raw("hide_viewport", false); } } }
    else if matches!(w.kind, "gltf" | "fbx") {
        let l: Vec<&str> = objects.iter().filter(|i| unseen.contains(i) && doc.objects.get(**i).is_some_and(solid)).map(name).collect(); if !l.is_empty() { notes.push(format!("hidden objects are written too, as Blender does: {}; use_renderable=True, or a selection with use_selection=True, leaves them out", names(&l))); }
        if !w.apply { let l: Vec<String> = objects.iter().filter_map(|i| doc.objects.get(*i)).filter(|o| matches!(o.data, ObjectData::Mesh(_)) && others(o).iter().any(|k| *k != "NODES")).map(|o| format!("{} ({})", o.name, others(o).join(", "))).collect(); if !l.is_empty() { notes.push(format!("modifiers are not applied, as Blender does it by default: {}; {} applies them", names(&l.iter().map(String::as_str).collect::<Vec<_>>()), if w.kind == "gltf" { "export_apply=True" } else { "use_mesh_modifiers=True" })); } }
    }
    if !w.others { objects.retain(|i| !d.objects.get(*i).is_some_and(|o| matches!(o.data, ObjectData::Curve(_) | ObjectData::Block(_)))); }
    let opt = EvalOptions { frame: w.frame, render: w.render };
    realize(&mut d, &opt, &mut objects, w.seen, &mut notes)?;
    if matches!(w.kind, "fbx" | "gltf") { solidify(&mut d, &opt, &mut objects, w.kind == "fbx", &mut notes)?; }
    let mut meshes = HashMap::new();
    if w.apply && matches!(w.kind, "fbx" | "gltf") { let l: Vec<&str> = objects.iter().filter_map(|i| d.objects.get(*i)).filter(|o| keyed(&d, o) && !others(o).is_empty()).map(|o| o.name.as_str()).collect(); if !l.is_empty() { notes.push(format!("modifiers are not applied to meshes with shape keys, which would be lost: {}; apply or remove one of the two first", names(&l))); } }
    if w.apply && w.kind == "gltf" {
        let mut rest = d.clone(); let mut bent = vec![];
        for i in &objects {
            let Some(o) = d.objects.get(*i) else { continue }; let ObjectData::Mesh(m) = o.data else { continue };
            if keyed(&d, o) || (w.skins && skinned(&d, o) && others(o).is_empty()) { if let Some(m) = d.mesh(m) { meshes.insert(*i, m.clone()); } }
            else if w.skins && skinned(&d, o) { bent.push(*i); if let Some(o) = rest.objects.get_mut(*i) { o.modifiers.retain(|m| m.kind != "ARMATURE"); } }
        }
        if !bent.is_empty() { for a in rest.armatures.ids() { if let Some(a) = rest.armatures.get_mut(a) { a.rest_position = true; } } meshes.extend(Frame::new(&rest, &opt, false)?.meshes(&bent)?.into_iter().filter(|(i, _)| bent.contains(i)).map(|(i, m)| (i, m.mesh))); }
    }
    // Without its modifiers a mesh still keeps the shading that "Smooth by Angle" gives it: no shape changes by that.
    if !w.apply && w.kind == "gltf" { for i in &objects { if let Some(o) = d.objects.get(*i) && let ObjectData::Mesh(m) = o.data && let Some((a, over)) = o.modifiers.iter().filter(|m| m.show_viewport).find_map(|m| by_angle(&d, m)) && let Some(m) = d.mesh(m) { let mut n = (**m).clone(); shade(&mut n, a, over)?; meshes.insert(*i, Arc::new(n)); } } }
    let (eval, report) = evaluate_noted(&d, &opt)?; Ok(Outgoing { doc: d, eval, objects, meshes, notes, report })
}

/// Copies shown by collection instances become objects below the empty that shows them, finished and still: files know no instances.
fn realize(d: &mut Document, opt: &EvalOptions, objects: &mut Vec<Id<Object>>, seen: bool, notes: &mut Vec<String>) -> Result<()> {
    let tops: HashSet<Id<Object>> = objects.iter().copied().filter(|i| d.objects.get(*i).is_some_and(|o| o.props.str("instance_type") == "COLLECTION")).collect(); if tops.is_empty() { return Ok(()); }
    let mut f = Frame::new(d, opt, true)?; let shown: Vec<_> = all_shown(&mut f)?.into_iter().filter(|s| s.path.first().is_some_and(|p| tops.contains(&p.0)) && !(seen && s.hidden)).collect();
    let mut want: Vec<Id<Object>> = shown.iter().map(|s| s.object).collect(); want.sort_unstable(); want.dedup(); let made = f.meshes(&want)?; let mut data: HashMap<Id<Object>, ObjectData> = HashMap::new(); let mut stiff: Vec<String> = vec![]; let mut taken: HashSet<String> = d.objects.iter().map(|o| o.1.name.clone()).collect(); let root = d.scene.root;
    for s in shown {
        let Some(o) = d.objects.get(s.object).cloned() else { continue }; let top = s.path[0].0;
        let k = match data.get(&s.object) { Some(k) => *k, None => { let k = match o.data {
            ObjectData::Light(_) | ObjectData::Camera(_) => o.data,
            _ => { let Some(m) = made.get(&s.object).filter(|m| m.mesh.verts_len() > 0) else { continue }; if skinned(d, &o) { stiff.push(o.name.clone()); } let mut m = (*m.mesh).clone(); m.shape_keys = None; ObjectData::Mesh(d.meshes.insert(Arc::new(m))) }
        }; data.insert(s.object, k); k } };
        let name = unique_name(&o.name, |n| taken.contains(n)); taken.insert(name.clone()); let mut n = Object { name, data: k, parent: Some(top), parent_inverse: f.matrix(top).inverse() * s.matrix, material_overrides: o.material_overrides, custom: o.custom, props: o.props, ..Default::default() };
        n.props.set_raw("instance_type", "NONE"); n.props.set_raw("hide_viewport", false); let i = d.objects.insert(n); objects.push(i); if let Some(c) = d.collections.get_mut(root) { c.objects.push(i); }
    }
    for t in &tops { if let Some(o) = d.objects.get_mut(*t) { o.props.set_raw("instance_type", "NONE"); } }
    if !stiff.is_empty() { notes.push(format!("copies of skinned meshes in collection instances are written in their present pose, without skeleton: {}", names(&stiff.iter().map(String::as_str).collect::<Vec<_>>()))); } Ok(())
}

/// Curves, text, surfaces and metaballs become meshes; `curves` off: only what a format without them would drop.
fn solidify(d: &mut Document, opt: &EvalOptions, objects: &mut Vec<Id<Object>>, curves: bool, notes: &mut Vec<String>) -> Result<()> {
    let l: Vec<Id<Object>> = objects.iter().copied().filter(|i| match d.objects.get(*i).map(|o| o.data) { Some(ObjectData::Curve(_)) => curves, Some(ObjectData::Block(_)) => true, _ => false }).collect(); if l.is_empty() { return Ok(()); }
    let made = Frame::new(d, opt, true)?.meshes(&l)?; let mut lost = vec![]; let mut used = HashSet::new(); for (_, o) in d.objects.iter() { helpers(d, o, &mut used); } let root = d.scene.root;
    for i in l {
        let Some(o) = d.objects.get(i).cloned() else { continue }; let m = made.get(&i).filter(|m| m.mesh.faces_len() > 0).map(|m| m.mesh.clone());
        // A path without thickness stays as a place, for what is parented to it.
        let data = match m { Some(m) => ObjectData::Mesh(d.meshes.insert(Arc::new(Mesh { name: o.name.clone(), ..(*m).clone() }))), None => { if !o.props.bool("hide_render") && !used.contains(&i) { lost.push(o.name.clone()); } ObjectData::Empty } };
        // The curve itself stays for what follows it or bends along it.
        if let Some(o) = d.objects.get_mut(i) { o.name += " (curve)"; } let n = d.objects.insert(Object { data, modifiers: vec![], ..o }); if let Some(c) = d.collections.get_mut(root) { c.objects.push(n); }
        for x in objects.iter_mut().filter(|x| **x == i) { *x = n; } for k in d.objects.ids() { if let Some(k) = d.objects.get_mut(k) && k.parent == Some(i) { k.parent = Some(n); } }
    }
    if !lost.is_empty() { notes.push(format!("written as empties, since they have no faces: {}; give a curve a bevel or extrude it", names(&lost.iter().map(String::as_str).collect::<Vec<_>>()))); } Ok(())
}

/// What the materials of a scene hold that the quick picture (style material) leaves out: it shades colour, colour pictures, plain roughness and metal, and emission.
pub fn unshown(e: &EvalScene) -> Option<String> {
    let mut l: Vec<String> = vec![]; let mut seen = HashSet::new();
    for id in e.instances.iter().flat_map(|i| i.materials.iter().flatten()) {
        if !seen.insert(*id) { continue; } let Some(m) = e.doc.materials.get(*id).filter(|m| m.use_nodes) else { continue }; let Some((name, n)) = m.tree.nodes.iter().find(|n| n.1.idname == "ShaderNodeBsdfPrincipled") else { continue };
        let linked = |k: &str| n.input_index(k).and_then(|i| m.tree.source(name, i)); let number = |k: &str| n.input(k).and_then(|s| s.default.as_f64()).unwrap_or(0.0); let mut what = vec![];
        if let Some(s) = linked("Normal") { what.push(if m.tree.nodes.get(&s.from_node).is_some_and(|n| n.idname == "ShaderNodeNormalMap") { "normal map" } else { "bump" }); }
        if linked("Roughness").is_some() { what.push("roughness picture"); } if linked("Metallic").is_some() { what.push("metal picture"); }
        if linked("Coat Weight").is_some() || number("Coat Weight") > 0.0 { what.push("coat"); } if linked("Transmission Weight").is_some() || number("Transmission Weight") > 0.0 { what.push("transmission"); }
        if !what.is_empty() { l.push(format!("{} ({})", m.name, what.join(", "))); }
    }
    (!l.is_empty()).then(|| format!("this quick picture leaves out: {}; `xen render` (xen3d.render.render) shows them", names(&l.iter().map(String::as_str).collect::<Vec<_>>())))
}
