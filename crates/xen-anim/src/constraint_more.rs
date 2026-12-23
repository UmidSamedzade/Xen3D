//! Constraints that read an action, a curve's bounds or an attribute.
use crate::{constraint::*, fcurve::eval_fcurve_at, graph::*, math::*, spline};
use xen_core::{glam::DVec4, *};

/// How a matrix `t` is laid over the owner's `m`.
pub(crate) fn mix(mode: &str, m: &DMat4, t: &DMat4) -> DMat4 {
    let parts = |a: &DMat4, b: &DMat4, l: DVec3| { let ((ra, sa), (rb, sb)) = (rot_size(&m3(a)), rot_size(&m3(b))); compose(scale_cols(&(ra * rb), sa * sb), l) }; let (o, l) = (loc(m), loc(t));
    match mode { "BEFORE_FULL" => *t * *m, "AFTER_FULL" => *m * *t, "BEFORE" => parts(t, m, t.transform_point3(o)), "AFTER" => parts(m, t, m.transform_point3(l)), "BEFORE_SPLIT" => parts(t, m, l + o), "AFTER_SPLIT" => parts(m, t, o + l), _ => *t }
}

/// The pose that an action gives an object, or one of its bones, at a frame; what it does not key is at rest.
fn channels(ev: &Evaluator, act: Id<Action>, slot: &str, bone: Option<&str>, mode: RotationMode, t: f64) -> Result<DMat4> {
    let a = ev.base().actions.get(act).ok_or_else(|| XenError::not_found("its action (it was deleted)"))?; let mut trs = Trs { mode, ..Default::default() }; let head = bone.map(|b| format!("pose.bones[\"{}\"].", b.replace('\\', "\\\\").replace('"', "\\\"")));
    for c in &a.curves {
        if c.mute || !(slot.is_empty() || c.slot.is_empty() || c.slot == slot) { continue; } let p = match &head { Some(h) => match c.data_path.strip_prefix(h.as_str()) { Some(p) => p, None => continue }, None => c.data_path.as_str() }; let (i, v) = (c.array_index as usize, eval_fcurve_at(c, t) as f32);
        match p { "location" if i < 3 => trs.location[i] = v, "scale" if i < 3 => trs.scale[i] = v, "rotation_euler" if i < 3 => trs.euler[i] = v, "rotation_axis_angle" if i < 4 => trs.axis_angle[i] = v, "rotation_quaternion" if i < 4 => { let q = &mut trs.quat; match i { 0 => q.w = v, 1 => q.x = v, 2 => q.y = v, _ => q.z = v } } _ => {} }
    }
    Ok(trs_matrix(&trs))
}
pub(crate) fn action(ev: &mut Evaluator, own: &Owner, c: &Constraint, m: &DMat4, tm: Option<DMat4>) -> Result<Option<DMat4>> {
    let p = &c.props; let f = |k: &str| p.f32(k) as f64; let Some(PropValue::Ref(DataRef::Action(act))) = p.get("action") else { return Ok(None) };
    let u = if p.bool("use_eval_time") { f("eval_time") } else {
        let Some(tm) = tm else { return Ok(None) }; let ch = p.str("transform_channel"); let i = match ch.as_bytes().last() { Some(b'Y') => 1, Some(b'Z') => 2, _ => 0 };
        let v = if ch.starts_with("ROTATION") { mat_euler(&normalized(&m3(&tm)), RotationMode::Xyz)[i].to_degrees() } else if ch.starts_with("SCALE") { rot_size(&m3(&tm)).1[i] } else { loc(&tm)[i] };
        let (lo, hi) = (f("min"), f("max")); if hi == lo { 0.0 } else { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) }
    };
    let (a, b) = (p.i32("frame_start") as f64, p.i32("frame_end") as f64); let bone = match own.bone { Some(i) if !p.bool("use_bone_object_action") => Some(ev.arm_info(own.object)?.bones[i].name.clone()), _ => None };
    let slot = p.str("_slot").to_string(); let act = channels(ev, *act, &slot, bone.as_deref(), if own.bone.is_some() && bone.is_none() { ev.object(own.object)?.trs.mode } else { own.mode }, a + (b - a) * u)?; let mode = match p.str("mix_mode") { "" => "AFTER", s => s };
    let mut act = act; let mut at = None; if let Some(b) = own.bone { if ev.arm_info(own.object)?.bones[b].connected { act.w_axis = DVec4::W; } }
    // On an object, "before" and "split" still count along the object's axes.
    else if mode.starts_with("BEFORE") || mode.ends_with("SPLIT") { let r = DMat4::from_mat3(rot_size(&m3(m)).0); if mode == "BEFORE_FULL" { act = r * act * r.transpose(); } else if mode.starts_with("BEFORE") { let (q, z) = rot_size(&m3(&act)); if mode == "BEFORE" { at = Some((r * act * r.transpose()).transform_point3(loc(m))); } act = compose(scale_cols(&(m3(&r) * q * m3(&r).transpose()), z), (r * act.w_axis).truncate()); } else { act.w_axis = r * act.w_axis; } }
    let mut r = mix(mode, m, &act); if let Some(p) = at { r.w_axis = p.extend(1.0); } Ok(Some(r))
}

/// Where the owner lies along the bounds of a curve says how far along the curve it goes.
pub(crate) fn clamp_to(ev: &mut Evaluator, c: &Constraint, m: &DMat4) -> Result<Option<DMat4>> {
    let Some(o) = c.props.object("target") else { return Ok(None) }; let ObjectData::Curve(cu) = ev.object(o)?.data else { return Err(XenError::invalid("its target is not a curve")) }; let to = ev.world(o)?;
    ev.settle(DataRef::Curve(cu))?; let curve = ev.curve(cu).ok_or_else(|| XenError::not_found("the target's curve data"))?; let line = spline::Path::new(curve)?;
    let (lo, hi) = spline::bounds(curve); let size = hi - lo; let i = match c.props.str("main_axis") { "CLAMPTO_X" => 0, "CLAMPTO_Y" => 1, "CLAMPTO_Z" => 2, _ => if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 } };
    let u = if size[i] != 0.0 { (loc(m)[i] - lo[i]) / size[i] } else { 0.0 }; let u = if c.props.bool("use_cyclic") { u.rem_euclid(1.0) } else { u.clamp(0.0, 1.0) }; Ok(Some(compose(m3(m), to.transform_point3(line.at(u).position))))
}

pub(crate) fn attribute(ev: &mut Evaluator, c: &Constraint, m: &DMat4) -> Result<Option<DMat4>> {
    let p = &c.props; let Some(o) = p.object("target") else { return Ok(None) }; let g = ev.geometry().ok_or_else(|| XenError::unsupported("Geometry Attribute where no surfaces are at hand"))?; let kind = p.str("data_type");
    if kind == "FLOAT4X4" { return Err(XenError::unsupported("Geometry Attribute of type 4x4 Matrix")); }
    let v = g.attribute(ev, o, p.str("attribute_name"), p.str("domain"), p.i32("sample_index").max(0) as usize)?;
    // A missing attribute counts as no transform.
    let t = match (kind, v) { ("QUATERNION", Some(PointValue::Quat([w, x, y, z]))) => DMat4::from_quat({ let q = glam::DQuat::from_xyzw(x, y, z, w); if q.length_squared() > 0.0 { q.normalize() } else { glam::DQuat::IDENTITY } }), ("VECTOR" | "", Some(PointValue::Vector(v))) => DMat4::from_translation(v), _ => DMat4::IDENTITY };
    // What the attribute does not have stays the owner's. The switches of what to mix count for matrices only.
    let mode = match p.str("mix_mode") { "" => "REPLACE", s => s };
    let mut r = if mode != "REPLACE" { mix(mode, m, &t) } else if kind == "QUATERNION" { compose(scale_cols(&m3(&t), rot_size(&m3(m)).1), loc(m)) } else { let mut r = *m; r.w_axis = t.w_axis; r };
    if p.bool("apply_target_transform") { r = ev.world(o)? * r; } Ok(Some(r))
}
/// A sampled attribute; quaternions are w x y z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointValue { Vector(DVec3), Quat([f64; 4]) }
