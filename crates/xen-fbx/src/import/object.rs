//! Objects, their parents and transforms, lights and cameras, custom properties.
use super::geometry::MeshData;
use super::tree::{Kind, Tree};
use super::{FbxImport, Made, prop_int, prop_num, prop_vec3};
use crate::math;
use std::collections::HashMap;
use xen_core::glam::{DMat4, DVec3};
use xen_core::{CustomProps, Document, Id, ObjectData, PropValue, Result, RotationMode, Trs};

pub(crate) fn custom_props(p: &ufbx::Props, opt: &FbxImport) -> CustomProps {
    let mut out = CustomProps::new();
    for q in p.props.iter() {
        if !q.flags.has_any(ufbx::PropFlags::USER_DEFINED) { continue; }
        let v = q.value_vec4;
        let value = match q.type_ {
            ufbx::PropType::Boolean => PropValue::Bool(q.value_int != 0),
            ufbx::PropType::Integer => PropValue::Int(q.value_int),
            ufbx::PropType::Number | ufbx::PropType::Distance => PropValue::Float(v.x),
            ufbx::PropType::Vector | ufbx::PropType::Color | ufbx::PropType::Translation | ufbx::PropType::Rotation | ufbx::PropType::Scaling => PropValue::Floats(vec![v.x, v.y, v.z]),
            ufbx::PropType::ColorWithAlpha => PropValue::Floats(vec![v.x, v.y, v.z, v.w]),
            ufbx::PropType::String => PropValue::Str(q.value_str.to_string()),
            ufbx::PropType::DateTime => PropValue::Str(q.value_str.to_string()),
            _ => {
                // An enum: its names are in the string value, separated by '~'.
                let names: Vec<&str> = q.value_str.split('~').collect();
                match names.get(q.value_int.max(0) as usize) {
                    Some(n) if opt.use_custom_props_enum_as_string && !n.is_empty() => PropValue::Str((*n).into()),
                    _ => PropValue::Int(q.value_int),
                }
            }
        };
        if &*q.name == "UDP3DSMAX" {
            // 3ds Max packs "name = value" lines into one string; Blender splits them.
            if let PropValue::Str(text) = &value {
                for line in text.lines() {
                    if let Some((k, v)) = line.split_once('=') { out.insert(k.trim().to_string(), PropValue::Str(v.trim().to_string())); }
                }
                continue;
            }
        }
        out.insert(q.name.to_string(), value);
    }
    out
}

/// Sets location, rotation (XYZ Euler, Blender's choice of the two solutions) and scale from a matrix.
pub(crate) fn set_trs(trs: &mut Trs, m: &DMat4) {
    let (t, r, s) = math::decompose(m);
    let q = math::quat_from(&r);
    trs.location = t.as_vec3();
    trs.scale = s.as_vec3();
    trs.quat = q.as_quat();
    trs.euler = math::euler(&r, trs.mode).as_vec3();
    let (axis, angle) = q.to_axis_angle();
    trs.axis_angle = [angle as f32, axis.x as f32, axis.y as f32, axis.z as f32];
}

/// Makes the objects of every node that is not a bone, parents first.
pub(crate) fn create(doc: &mut Document, scene: &ufbx::Scene, tree: &mut Tree, meshes: &HashMap<u32, MeshData>, opt: &FbxImport) -> Result<Made> {
    let mut made = Made::default();
    for i in tree.order() {
        if i == 0 { continue; }
        let n = &tree.nodes[i];
        if n.kind == Kind::Bone { continue; }
        let src = n.src.map(|s| &scene.nodes[s]);
        let name = if n.name.is_empty() { "Node".to_string() } else { n.name.clone() };
        let data = if n.is_armature {
            ObjectData::Armature(super::rig::new_armature(doc, &name))
        } else {
            match n.kind {
                Kind::Mesh => src.and_then(|s| s.mesh.as_ref()).and_then(|m| meshes.get(&m.element.typed_id)).map(|m| ObjectData::Mesh(m.id)).unwrap_or_default(),
                Kind::Light => match src.and_then(|s| s.light.as_ref()) { Some(l) => ObjectData::Light(light(doc, l, opt)?), None => ObjectData::Empty },
                Kind::Camera => match src.and_then(|s| s.camera.as_ref()) { Some(c) => ObjectData::Camera(camera(doc, c, tree.global, opt)), None => ObjectData::Empty },
                _ => ObjectData::Empty,
            }
        };
        let id = doc.add_object(&name, data);
        // The file's "smooth mesh preview" becomes a subdivision surface when asked for.
        if opt.use_subsurf && let Some(mesh) = src.and_then(|s| s.mesh.as_ref()) && (mesh.subdivision_preview_levels > 0 || mesh.subdivision_render_levels > 0) {
            let mut sub = xen_core::Modifier::new("subsurf", "SUBSURF")?;
            sub.props.set("levels", mesh.subdivision_preview_levels as i64)?;
            sub.props.set("render_levels", mesh.subdivision_render_levels as i64)?;
            if let Some(o) = doc.objects.get_mut(id) { o.modifiers.push(sub); }
        }
        made.objects.push(id);
        made.node_object.insert(i, id);
        let Some(o) = doc.objects.get_mut(id) else { continue };
        if opt.use_custom_props && let Some(s) = src { o.custom = custom_props(&s.element.props, opt); }
    }
    Ok(made)
}

/// The parent and local matrix of every object; bones must exist already.
pub(crate) fn place(doc: &mut Document, tree: &Tree, made: &Made) {
    for (&i, &id) in &made.node_object {
        let n = &tree.nodes[i];
        let Some(o) = doc.objects.get_mut(id) else { continue };
        o.trs.mode = RotationMode::Xyz;
        if let Some(a) = n.skin_armature {
            // A skinned mesh is moved under its armature, at its bind pose.
            let mut m = math::inverse(&tree.nodes[a].bind) * n.bind;
            if let Some(g) = n.geom { m *= g; }
            m *= tree.unbake(i);
            o.parent = made.node_object.get(&a).copied();
            set_trs(&mut o.trs, &m);
            if tree.bake { o.parent_inverse = tree.global.as_mat4(); }
            continue;
        }
        let p = n.parent;
        if p != 0 {
            if let Some(&parent) = made.node_object.get(&p) {
                o.parent = Some(parent);
            } else if let Some((arm, bone)) = made.node_bone.get(&p) {
                o.parent = Some(*arm);
                o.parent_bone = Some(bone.clone());
            }
        }
        set_trs(&mut o.trs, &tree.object_matrix(i, n.local));
    }
}

fn light(doc: &mut Document, l: &ufbx::Light, opt: &FbxImport) -> Result<Id<xen_core::Light>> {
    let p = &l.element.props;
    let kind = match prop_int(p, "LightType", 0) { 0 => "POINT", 1 => "SUN", 2 => "SPOT", _ => "AREA" };
    let id = doc.new_light(&l.element.name, kind)?;
    if let Some(x) = doc.lights.get_mut(id) {
        let c = prop_vec3(p, "Color", DVec3::ONE);
        x.props.set_raw("color", [c.x as f32, c.y as f32, c.z as f32]);
        x.props.set_raw("energy", prop_num(p, "Intensity").unwrap_or(100.0) / 100.0);
        if kind == "SPOT" {
            let outer = prop_num(p, "OuterAngle").unwrap_or(45.0);
            x.props.set_raw("spot_size", outer.to_radians());
            x.props.set_raw("spot_blend", 1.0 - prop_num(p, "InnerAngle").unwrap_or(0.0) / outer.max(1e-6));
        }
        x.props.set_raw("use_shadow", prop_int(p, "CastShadows", 1) != 0);
        if opt.use_custom_props { x.custom = custom_props(p, opt); }
    }
    Ok(id)
}

fn camera(doc: &mut Document, c: &ufbx::Camera, global: DMat4, opt: &FbxImport) -> Id<xen_core::Camera> {
    let p = &c.element.props;
    let id = doc.new_camera(&c.element.name);
    let unit = math::decompose(&global).2.x.abs();
    if let Some(x) = doc.cameras.get_mut(id) {
        let inch = 25.4;
        x.props.set_raw("type", if prop_int(p, "CameraProjectionType", 0) == 1 { "ORTHO" } else { "PERSP" });
        x.props.set_raw("lens", prop_num(p, "FocalLength").unwrap_or(35.0));
        x.props.set_raw("sensor_width", prop_num(p, "FilmWidth").unwrap_or(32.0 / inch) * inch);
        x.props.set_raw("sensor_height", prop_num(p, "FilmHeight").unwrap_or(32.0 / inch) * inch);
        x.props.set_raw("ortho_scale", prop_num(p, "OrthoZoom").unwrap_or(1.0));
        x.props.set_raw("shift_x", prop_num(p, "FilmOffsetX").unwrap_or(0.0) * inch / (prop_num(p, "FilmWidth").unwrap_or(1.0) * inch).max(1e-6));
        x.props.set_raw("shift_y", prop_num(p, "FilmOffsetY").unwrap_or(0.0) * inch / (prop_num(p, "FilmWidth").unwrap_or(1.0) * inch).max(1e-6));
        x.props.set_raw("clip_start", prop_num(p, "NearPlane").unwrap_or(10.0) * unit);
        x.props.set_raw("clip_end", prop_num(p, "FarPlane").unwrap_or(10000.0) * unit);
        if opt.use_custom_props { x.custom = custom_props(p, opt); }
    }
    id
}
