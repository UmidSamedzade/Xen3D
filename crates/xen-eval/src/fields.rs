//! Force fields of a document as a simulation feels them: through its effector weights, without its own.
use crate::{sim::surface_of, world::{Frame, Made}};
use std::{collections::HashMap, sync::Arc};
use xen_core::{sim::{dotted, group}, *};
use xen_sim::force::*;

/// Objects with fields that act on a simulation with these weights.
fn sources(f: &Frame, own: Id<Object>, w: &PropBag) -> Vec<Id<Object>> {
    let within = match w.get("collection").and_then(|v| v.as_ref()) { Some(DataRef::Collection(c)) => Some(f.members(c)), _ => None };
    f.doc.scene_objects().into_iter().map(|x| x.0).filter(|i| *i != own && within.as_ref().is_none_or(|c| c.contains(i)) && f.doc.objects.get(*i).and_then(|o| o.nested.get("field")).is_some_and(|b| b.str("type") != "NONE" && b.bool("apply_to_location"))).collect()
}
/// Those whose meshes give a field its shape.
pub(crate) fn shapes(f: &Frame, own: Id<Object>, w: &PropBag) -> Vec<Id<Object>> { sources(f, own, w).into_iter().filter(|i| f.has_mesh(*i) && f.doc.objects.get(*i).and_then(|o| o.nested.get("field")).is_some_and(|b| matches!(b.str("shape"), "SURFACE" | "POINTS"))).collect() }
pub(crate) fn fields(f: &Frame, own: Id<Object>, w: &PropBag, done: &HashMap<Id<Object>, Made>) -> Result<Vec<Field>> {
    let mut out = vec![]; if w.f32("all") == 0.0 { return Ok(out); }
    for i in sources(f, own, w) {
        let o = f.object(i)?; let b = group(&o.nested, "", "field"); let place = f.matrix(i); let mesh = || done.get(&i).map(|m| m.mesh.clone()); let name = &o.name;
        if b.str("type") == "GUIDE" { return Err(XenError::unsupported(format!("the curve guide '{name}'"))); }
        let source = match b.str("shape") { "PLANE" => Source::Plane, "LINE" => Source::Line, "SURFACE" => match mesh() { Some(m) => Source::Surface(Arc::new(surface_of(&m, place))), None => Source::Point }, "POINTS" => match mesh() { Some(m) => Source::Points(Arc::new(m.positions.iter().map(|p| place.transform_point3(*p)).collect())), None => Source::Point }, _ => Source::Point };
        if let Some(x) = field(&b, source, place, w, i.index)? { if x.kind == Kind::Texture { return Err(XenError::unsupported(format!("the texture field of '{name}'"))); } out.push(x); }
    }
    for (i, name, b) in clouds(f, own) { let Some(p) = crate::sim::alive(f, i, &name) else { continue }; if p.is_empty() { continue; } if let Some(x) = field(&b, Source::Points(Arc::new(p)), Mat4::IDENTITY, w, i.index)? { if x.kind == Kind::Texture { return Err(XenError::unsupported(format!("the texture field of the particles '{name}'"))); } out.push(x); } }
    Ok(out)
}
/// Particle systems of other objects whose particles push: the object, the system's modifier and the field.
fn clouds(f: &Frame, own: Id<Object>) -> Vec<(Id<Object>, String, PropBag)> {
    f.doc.scene_objects().into_iter().map(|x| x.0).filter(|i| *i != own).flat_map(|i| { let Some(o) = f.doc.objects.get(i) else { return vec![] }; crate::sim::of_kind(o, "PARTICLE_SYSTEM").filter_map(|m| crate::psys::system(&f.doc, o, &m.name).map(|s| (m.name.clone(), s))).flat_map(|(n, s)| ["force_field_1", "force_field_2"].map(|k| (i, n.clone(), dotted(&s.settings.props, k, "types/FieldSettings"))).into_iter().filter(|x| x.2.values.contains_key("type") && !matches!(x.2.str("type"), "NONE" | "GUIDE"))).collect() }).collect()
}
/// Objects whose particles push others.
pub(crate) fn pushers(f: &Frame, own: Id<Object>) -> Vec<Id<Object>> { clouds(f, own).into_iter().map(|c| c.0).filter(|i| f.has_mesh(*i)).collect() }
/// A field from its settings; None for kinds that push nothing.
pub(crate) fn field(b: &PropBag, source: Source, place: Mat4, w: &PropBag, owner: u32) -> Result<Option<Field>> {
    let t = b.str("type"); if t == "NONE" { return Ok(None); } let kind = Kind::of(t).ok_or_else(|| XenError::unsupported(format!("the force field {t}")))?; let on = |u: &str, v: &str| b.bool(u).then(|| b.f32(v));
    Ok(Some(Field {
        kind, source, place, owner, fall: match b.str("falloff_type") { "TUBE" => Fall::Tube, "CONE" => Fall::Cone, _ => Fall::Sphere }, reach: Reach { power: b.f32("falloff_power"), min: on("use_min_distance", "distance_min"), max: on("use_max_distance", "distance_max") }, radial: Reach { power: b.f32("radial_falloff"), min: on("use_radial_min", "radial_min"), max: on("use_radial_max", "radial_max") },
        side: match b.str("z_direction") { "POSITIVE" => 1, "NEGATIVE" => -1, _ => 0 }, strength: b.f32("strength"), damping: b.f32("harmonic_damping"), flow: b.f32("flow"), size: b.f32("size"), noise: b.f32("noise"), seed: b.i32("seed") as u32, inverse_square: b.bool("use_gravity_falloff"), planar: b.bool("use_2d_force"), global: b.bool("use_global_coords"), weight: w.f32(kind.weight()) * w.f32("all"), sample: None,
    }))
}
