//! Armature deformation: linear blend and dual quaternion skinning.
use crate::{bone::bone_matrix, constraint::{Blend, DualQuat}, graph::Pose, math::*};
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::{glam::DMat3, *};

/// The Armature modifier's settings.
#[derive(Clone, Debug)]
pub struct SkinOptions { pub preserve_volume: bool, pub vertex_groups: bool, pub envelopes: bool, /// Limits the effect to this vertex group.
    pub mask: String, pub invert_mask: bool }
impl Default for SkinOptions { fn default() -> Self { Self { preserve_volume: false, vertex_groups: true, envelopes: false, mask: String::new(), invert_mask: false } } }

/// How strongly a bone's envelope holds a point (armature space).
pub(crate) fn envelope(b: &Bone, p: DVec3) -> f64 { b.props.get("envelope_weight").and_then(|v| v.as_f64()).unwrap_or(1.0) * falloff(b, p) }
/// The same without the bone's own envelope weight: what `use_envelope_multiply` multiplies group weights by (measured).
fn falloff(b: &Bone, p: DVec3) -> f64 {
    let (h, t) = (b.head.as_dvec3(), b.tail.as_dvec3()); let l = h.distance(t); let y = (t - h).normalize_or_zero(); let a = (p - h).dot(y); let side2 = ((p - h).length_squared() - a * a).max(0.0);
    let (rh, rt, reach) = (b.head_radius as f64, b.tail_radius as f64, b.envelope_distance as f64);
    let (d, r) = if a < 0.0 { ((p - h).length(), rh) } else if a > l { ((p - t).length(), rt) } else { (side2.sqrt(), if l > 0.0 { rh + (rt - rh) * a / l } else { rh }) };
    if d <= r { 1.0 } else if reach == 0.0 || d >= r + reach { 0.0 } else { let k = (d - r) / reach; 1.0 - k * k }
}

/// Deforms a mesh by its vertex groups. `arm_to_mesh` takes the armature object's space to the mesh object's.
pub fn skin(m: &Mesh, arm: &Armature, pose: &Pose, arm_to_mesh: Mat4, preserve_volume: bool) -> Result<Mesh> { skin_with(m, arm, pose, arm_to_mesh, &SkinOptions { preserve_volume, ..Default::default() }) }
pub fn skin_with(m: &Mesh, arm: &Armature, pose: &Pose, arm_to_mesh: Mat4, opt: &SkinOptions) -> Result<Mesh> {
    let a = arm_to_mesh.as_dmat4(); if a.determinant() == 0.0 { return Err(XenError::invalid("the armature or the mesh object has zero scale, so the mesh cannot be posed")); } let ai = a.inverse();
    if let Some(b) = arm.bones.iter().find(|b| b.use_deform && b.props.i32("bbone_segments") > 1) { return Err(XenError::unsupported(format!("bendy bone '{}' ({} segments); set bbone_segments to 1 or split the bone", b.name, b.props.i32("bbone_segments")))); }
    struct B<'a> { bone: &'a Bone, m: DMat4, rest: DMat4, dq: DualQuat }
    let bones: Vec<B> = arm.bones.iter().filter(|b| b.use_deform).filter_map(|b| { let rest = bone_matrix(b); let q = *pose.get(&b.name)?; let d = q.as_dmat4() * rest.inverse(); Some(B { bone: b, m: d, rest, dq: DualQuat::new(&rest, &d) }) }).collect();
    let names: HashMap<&str, usize> = bones.iter().enumerate().map(|(i, b)| (b.bone.name.as_str(), i)).collect(); let of: Vec<Option<usize>> = m.vertex_groups.iter().map(|g| names.get(g.as_str()).copied()).collect();
    let mask = if opt.mask.is_empty() { None } else { m.vertex_groups.iter().position(|g| *g == opt.mask).map(|i| i as u16) };
    let groups = opt.vertex_groups && of.iter().any(|x| x.is_some());
    let deform: Vec<Option<DMat4>> = (0..m.verts_len()).into_par_iter().with_min_len(512).map(|v| {
        let w = m.weights.get(v).map(|w| w.as_slice()).unwrap_or(&[]); let mut f = 1.0;
        if let Some(g) = mask { f = w.iter().find(|x| x.0 == g).map(|x| x.1 as f64).unwrap_or(0.0); if opt.invert_mask { f = 1.0 - f; } if f == 0.0 { return None; } }
        let mut sum = Blend::new(opt.preserve_volume); let p = || ai.transform_point3(m.positions[v].as_dvec3()); let at = if opt.preserve_volume { p() } else { DVec3::ZERO };
        let mut add = |b: &B, k: f64| if k > 0.0 { if opt.preserve_volume { sum.add_dq(&b.dq, at, k) } else { sum.add(&b.rest, &b.m, at, k) } }; let mut held = false;
        if groups { for &(g, k) in w { if let Some(i) = of[g as usize] { held = true; let b = &bones[i]; let k = k as f64 * if b.bone.props.bool("use_envelope_multiply") { falloff(b.bone, p()) } else { 1.0 }; add(b, k); } } }
        // Envelopes hold what no group does.
        if opt.envelopes && !held { let p = p(); for b in &bones { add(b, envelope(b.bone, p)); } }
        let d = sum.finish()?; let d = a * d * ai; Some(if f < 1.0 { DMat4::IDENTITY * (1.0 - f) + d * f } else { d })
    }).collect();
    let mut o = m.clone(); o.positions.par_iter_mut().zip(&deform).with_min_len(2048).for_each(|(p, d)| if let Some(d) = d { *p = d.transform_point3(p.as_dvec3()).as_vec3(); });
    // Own normals turn with the vertex they sit on.
    if let Some(Attribute { domain: Domain::Corner, data: AttrData::Float3(n) }) = o.attributes.get_mut("custom_normal") {
        n.par_iter_mut().zip(&m.corner_vert).with_min_len(2048).for_each(|(n, v)| if let Some(d) = &deform[*v as usize] { let d = m3(d); if d.determinant() != 0.0 { *n = (d.inverse().transpose() * n.as_dvec3()).normalize_or_zero().as_vec3(); } });
    }
    Ok(o)
}

/// Carries custom normals from one shape to another of the same topology: each keeps its place relative to the automatic
/// normal and the corner's edge, as Blender's stored normals do. For shape keys and other position-only changes.
pub fn retarget_custom_normals(before: &Mesh, after: &mut Mesh) {
    let Some(own) = before.vec3s("custom_normal", Domain::Corner).map(|v| v.to_vec()) else { return }; if before.corners_len() != after.corners_len() { return; }
    let plain = |m: &Mesh| { let mut c = Mesh { positions: m.positions.clone(), edges: m.edges.clone(), face_offsets: m.face_offsets.clone(), corner_vert: m.corner_vert.clone(), corner_edge: m.corner_edge.clone(), ..Default::default() }; for k in ["sharp_face", "sharp_edge"] { if let Some(a) = m.attributes.get(k) { c.attributes.insert(k.into(), a.clone()); } } c.corner_normals() };
    let (na, nb) = (plain(before), plain(after)); let mut next: Vec<u32> = vec![0; before.corners_len()]; for f in 0..before.faces_len() { let r = before.face(f); for c in r.clone() { next[c] = if c + 1 == r.end { r.start } else { c + 1 } as u32; } }
    // Corners of one smooth fan share a normal bit for bit: use one edge for the whole fan so it stays smooth.
    let mut lead: HashMap<(u32, [u32; 3]), u32> = HashMap::new(); for c in 0..na.len() { lead.entry((before.corner_vert[c], na[c].to_array().map(f32::to_bits))).or_insert(c as u32); }
    let frame = |m: &Mesh, n: Vec3, c: u32| { let e = m.positions[m.corner_vert[next[c as usize] as usize] as usize] - m.positions[m.corner_vert[c as usize] as usize]; let (n, e) = (n.as_dvec3(), e.as_dvec3()); let t = (e - n * e.dot(n)).normalize_or(n.any_orthonormal_vector()); DMat3::from_cols(t, n.cross(t), n) };
    let out: Vec<Vec3> = own.iter().enumerate().map(|(c, v)| { if *v == Vec3::ZERO { return *v; } let l = lead[&(before.corner_vert[c], na[c].to_array().map(f32::to_bits))]; (frame(after, nb[c], l) * (frame(before, na[c], l).transpose() * v.as_dvec3())).normalize_or_zero().as_vec3() }).collect();
    if let Some(a) = after.attributes.get_mut("custom_normal") { a.data = AttrData::Float3(out); }
}
