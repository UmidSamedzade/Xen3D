//! Checks of a posed model: how parts meet, and what moved off its rest pose.
use crate::{evaluate_object, EvalOptions, Frame};
use rayon::prelude::*;
use xen_core::*;

/// How two parts meet, in world space and metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint { pub a: String, pub b: String, /// Space between the surfaces; 0 when they touch or cross.
    pub gap: f32, /// How deep the deepest vertex of either lies inside the other; needs closed meshes.
    pub penetration: f32, /// Where: the middle of the narrowest gap, or the deepest vertex.
    pub at: Vec3 }
/// Measures each named pair of objects, with modifiers and pose, at `opt.frame`.
pub fn check_joints(doc: &Document, pairs: &[(&str, &str)], opt: &EvalOptions) -> Result<Vec<Joint>> {
    let find = |n: &str| doc.object_named(n).ok_or_else(|| XenError::not_found(format!("object '{n}'"))); let ids: Vec<(Id<Object>, Id<Object>)> = pairs.iter().map(|(a, b)| Ok((find(a)?, find(b)?))).collect::<Result<_>>()?;
    let mut f = Frame::new(doc, opt, false)?; let want: Vec<Id<Object>> = ids.iter().flat_map(|p| [p.0, p.1]).collect(); let made = f.meshes(&want)?;
    ids.par_iter().zip(pairs).map(|(&(a, b), &(na, nb))| {
        let mesh = |i: Id<Object>, n: &str| made.get(&i).map(|m| &m.mesh).filter(|m| m.faces_len() > 0).ok_or_else(|| XenError::invalid(format!("object '{n}' has no faces to measure")));
        let c = xen_mesh::query::clearance(mesh(a, na)?, &f.matrix(a), mesh(b, nb)?, &f.matrix(b)).ok_or_else(|| XenError::invalid(format!("'{na}' and '{nb}' cannot be measured")))?;
        Ok(Joint { a: na.into(), b: nb.into(), gap: c.distance, penetration: c.penetration, at: c.deepest.map_or((c.point_a + c.point_b) * 0.5, |d| d[0]) })
    }).collect()
}

/// How far a bone is from its rest pose: the larger move of its head and tail in metres (armature space), and its turn in degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct Drift { pub bone: String, pub distance: f32, pub degrees: f32 }
/// Bones that are not at rest at `frame`, farthest first. An armature that nobody posed should give none, whatever its constraints.
pub fn rest_drift(doc: &Document, armature: Id<Object>, frame: f32) -> Result<Vec<Drift>> {
    let o = doc.objects.get(armature).ok_or_else(|| XenError::not_found("the armature object"))?; let ObjectData::Armature(a) = o.data else { return Err(XenError::invalid(format!("'{}' is not an armature", o.name))) }; let a = doc.armatures.get(a).ok_or_else(|| XenError::not_found("the armature's data"))?;
    let pose = xen_anim::solve_pose_at(doc, armature, frame)?; let mut out = vec![];
    for b in &a.bones {
        let Some(m) = pose.get(&b.name) else { continue }; let r = xen_anim::bone_rest_matrix(b); let l = b.head.distance(b.tail); let ends = |m: &Mat4| [m.w_axis.truncate(), m.transform_point3(Vec3::Y * l)]; let (p, q) = (ends(m), ends(&r));
        // From the chord between directions: exact for small angles, where acos is not.
        let turn = (0..3).map(|i| m.col(i).truncate().normalize_or_zero().distance(r.col(i).truncate())).fold(0.0, f32::max); let degrees = (2.0 * (turn * 0.5).min(1.0).asin()).to_degrees();
        let distance = p[0].distance(q[0]).max(p[1].distance(q[1])); if distance > 1e-5 * l.max(1.0) || degrees > 1e-2 { out.push(Drift { bone: b.name.clone(), distance, degrees }); }
    }
    out.sort_by(|a, b| b.distance.total_cmp(&a.distance).then(b.degrees.total_cmp(&a.degrees)).then_with(|| a.bone.cmp(&b.bone))); Ok(out)
}
/// Bounds of an object with its modifiers, in world space.
pub fn world_bounds(doc: &Document, id: Id<Object>, opt: &EvalOptions) -> Result<(Vec3, Vec3)> {
    let i = evaluate_object(doc, id, opt)?; if i.mesh.positions.is_empty() { return Err(XenError::invalid("the object has no vertices")); }
    Ok(i.mesh.positions.iter().map(|p| i.matrix.transform_point3(*p)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p))))
}
