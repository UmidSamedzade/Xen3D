//! Sharpness and custom shading normals.
use crate::edit::PAR;
use rayon::prelude::*;
use xen_core::*;

/// Smooth faces, with edges sharper than `angle` (radians) marked sharp; an angle of 0 makes the faces flat instead. `keep_sharp` keeps edges already marked.
pub fn shade_smooth_by_angle(m: &mut Mesh, angle: f32, keep_sharp: bool) -> Result<()> {
    if !keep_sharp { m.attributes.shift_remove("sharp_edge"); } if angle <= 0.0 { shade_flat(m); return Ok(()); } shade_smooth(m); set_sharp_from_angle(m, angle)
}
/// Only marks edges; leaves face smoothness alone. Edges between faces of opposite winding are sharp too; open ones are left as they are.
pub fn set_sharp_from_angle(m: &mut Mesh, angle: f32) -> Result<()> {
    if angle.is_nan() { return Err(XenError::invalid("the angle is not a number")); } let n = m.face_normals(); let faces = m.corner_faces(); let ec = m.edge_corners(); let old = m.bools("sharp_edge", Domain::Edge); let all = angle >= std::f32::consts::PI; let cos = angle.max(0.0).cos();
    let s: Vec<bool> = ec.par_iter().with_min_len(PAR).enumerate().map(|(e, (c, k))| old.is_some_and(|o| o[e]) || (*k == 2 && !all && (n[faces[c[0] as usize] as usize].dot(n[faces[c[1] as usize] as usize]) < cos || m.corner_vert[c[0] as usize] == m.corner_vert[c[1] as usize])) || (*k > 2 && !all)).collect();
    if s.iter().any(|x| *x) { m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(s))?; } Ok(())
}
pub fn shade_smooth(m: &mut Mesh) { m.attributes.shift_remove("sharp_face"); }
pub fn shade_flat(m: &mut Mesh) { let n = m.faces_len(); m.attributes.insert("sharp_face".into(), Attribute { domain: Domain::Face, data: AttrData::Bool(vec![true; n]) }); }
/// One normal a corner; zero length means automatic.
pub fn set_custom_normals(m: &mut Mesh, corner: &[Vec3]) -> Result<()> {
    if corner.len() != m.corners_len() { return Err(XenError::invalid(format!("custom normals need one a corner: {} given, {} corners", corner.len(), m.corners_len()))); }
    if let Some(i) = corner.iter().position(|n| !n.is_finite()) { return Err(XenError::invalid(format!("custom normal {i} is not finite"))); }
    let v = corner.par_iter().with_min_len(PAR).map(|n| n.normalize_or_zero()).collect(); m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(v))
}
/// One normal a vertex, used at all its corners.
pub fn set_custom_from_vertices(m: &mut Mesh, vert: &[Vec3]) -> Result<()> {
    if vert.len() != m.verts_len() { return Err(XenError::invalid(format!("custom normals need one a vertex: {} given, {} vertices", vert.len(), m.verts_len()))); }
    let c: Vec<Vec3> = m.corner_vert.iter().map(|&v| vert[v as usize]).collect(); set_custom_normals(m, &c)
}
