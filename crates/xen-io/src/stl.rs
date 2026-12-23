//! STL, binary and ASCII, matching Blender's `wm.stl_import` / `wm.stl_export`.
use crate::{build, util, Axis};
use rayon::prelude::*;
use std::{io::Write as _, path::Path};
use xen_core::{AttrData, Document, Domain, EvalScene, Id, Mat3, Mesh, Object, PropBag, Result, Vec3, XenError};

/// Fields as Blender's `wm.stl_import` operator.
#[derive(Clone, Debug)]
pub struct StlImport { pub forward_axis: Axis, pub up_axis: Axis, pub global_scale: f32, pub use_scene_unit: bool, pub use_facet_normal: bool, pub use_mesh_validate: bool }
impl Default for StlImport { fn default() -> Self { Self { forward_axis: Axis::Y, up_axis: Axis::Z, global_scale: 1.0, use_scene_unit: false, use_facet_normal: false, use_mesh_validate: true } } }
impl StlImport {
    pub fn from_props(p: &PropBag) -> Result<Self> { Ok(Self { forward_axis: p.str("forward_axis").parse()?, up_axis: p.str("up_axis").parse()?, global_scale: p.f32("global_scale"), use_scene_unit: p.bool("use_scene_unit"), use_facet_normal: p.bool("use_facet_normal"), use_mesh_validate: p.bool("use_mesh_validate") }) }
}
/// Fields as Blender's `wm.stl_export` operator.
#[derive(Clone, Debug)]
pub struct StlExport { pub forward_axis: Axis, pub up_axis: Axis, pub global_scale: f32, pub ascii_format: bool, pub use_scene_unit: bool, pub apply_modifiers: bool }
impl Default for StlExport { fn default() -> Self { Self { forward_axis: Axis::Y, up_axis: Axis::Z, global_scale: 1.0, ascii_format: false, use_scene_unit: false, apply_modifiers: true } } }
impl StlExport {
    pub fn from_props(p: &PropBag) -> Result<Self> { Ok(Self { forward_axis: p.str("forward_axis").parse()?, up_axis: p.str("up_axis").parse()?, global_scale: p.f32("global_scale"), ascii_format: p.bool("ascii_format"), use_scene_unit: p.bool("use_scene_unit"), apply_modifiers: p.bool("apply_modifiers") }) }
}

fn unit_scale(doc: &Document, on: bool) -> f32 {
    if !on { return 1.0; }
    let s = doc.scene.get("UnitSettings").f32("scale_length");
    if s > 0.0 { s } else { 1.0 }
}

/// (triangle corners, facet normals)
type Soup = (Vec<Vec3>, Vec<Vec3>);

fn binary(data: &[u8], n: usize) -> Soup {
    let read = |b: &[u8]| Vec3::new(f32::from_le_bytes([b[0], b[1], b[2], b[3]]), f32::from_le_bytes([b[4], b[5], b[6], b[7]]), f32::from_le_bytes([b[8], b[9], b[10], b[11]]));
    let mut points = vec![Vec3::ZERO; n * 3];
    let mut normals = vec![Vec3::ZERO; n];
    points.par_chunks_mut(3).zip(&mut normals).zip(data[84..].par_chunks_exact(50)).for_each(|((p, normal), rec)| {
        *normal = read(&rec[0..12]);
        for (k, p) in p.iter_mut().enumerate() { *p = read(&rec[12 + k * 12..24 + k * 12]); }
    });
    (points, normals)
}

fn ascii(data: &[u8]) -> Result<Soup> {
    let (mut points, mut normals) = (vec![], vec![]);
    let mut normal = Vec3::ZERO;
    let mut in_loop = 0usize;
    for (n, line) in data.split(|&b| b == b'\n').enumerate() {
        let mut w = crate::obj::parse::Words(line);
        let Some(key) = w.next() else { continue };
        let bad = |what: &str| XenError::invalid(format!("line {}: {what}", n + 1));
        let vector = |w: &mut crate::obj::parse::Words| -> Result<Vec3> {
            let mut v = [0.0; 3];
            for x in &mut v { *x = w.next().and_then(crate::obj::parse::number).ok_or_else(|| bad("expected three numbers"))?; }
            Ok(Vec3::from_array(v))
        };
        match key.to_ascii_lowercase().as_slice() {
            b"facet" => normal = if w.next().is_some() { vector(&mut w)? } else { Vec3::ZERO },
            b"outer" => in_loop = points.len(),
            b"vertex" => points.push(vector(&mut w)?),
            b"endloop" => {
                if points.len() - in_loop != 3 { return Err(bad("a facet must have exactly 3 vertices")); }
                normals.push(normal);
            }
            b"solid" | b"endsolid" | b"endfacet" => {}
            _ => return Err(bad(&format!("unexpected '{}'", String::from_utf8_lossy(&key[..key.len().min(40)])))),
        }
    }
    if points.len() != normals.len() * 3 { return Err(XenError::invalid("the file ends inside a facet")); }
    Ok((points, normals))
}

pub fn parse_bytes(data: &[u8], name: &str, opt: &StlImport) -> Result<Mesh> {
    let declared = data.get(80..84).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let exact = declared.and_then(|n| n.checked_mul(50)?.checked_add(84)) == Some(data.len());
    let (mut points, normals) = if exact {
        binary(data, declared.unwrap_or(0))
    } else if crate::obj::parse::trim(&data[..data.len().min(512)]).starts_with(b"solid") {
        ascii(data)?
    } else {
        return Err(XenError::invalid(match declared {
            Some(n) => format!("not an STL: the header declares {n} triangles ({} bytes) but the file has {} bytes", n.saturating_mul(50).saturating_add(84), data.len()),
            None => format!("not an STL: {} bytes is shorter than the header", data.len()),
        }));
    };
    if let Some(i) = points.iter().position(|p| !p.is_finite()) { return Err(XenError::invalid(format!("triangle {} has a coordinate that is not finite", i / 3 + 1))); }
    for p in &mut points { *p += Vec3::ZERO; }
    let (positions, index) = build::merge_points(&points);
    let tri = |f: usize| [index[f * 3], index[f * 3 + 1], index[f * 3 + 2]];
    let n = normals.len();
    let distinct = |t: [u32; 3]| t[0] != t[1] && t[1] != t[2] && t[0] != t[2];
    let dup = if opt.use_mesh_validate { build::duplicate_faces(n, |f| tri(f).to_vec()) } else { vec![false; n] };
    let keep: Vec<usize> = (0..n).filter(|&f| distinct(tri(f)) && !dup[f]).collect();
    let mut m = Mesh { name: name.into(), positions, face_offsets: (0..=keep.len() as u32).map(|i| i * 3).collect(), corner_vert: keep.iter().flat_map(|&f| tri(f)).collect(), ..Default::default() };
    build::build_edges(&mut m);
    m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; keep.len()]))?;
    if opt.use_facet_normal {
        m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(keep.iter().flat_map(|&f| [normals[f].normalize_or_zero(); 3]).collect()))?;
    }
    Ok(m)
}

/// Imports an STL file as one object.
pub fn import(doc: &mut Document, path: impl AsRef<Path>, opt: &StlImport) -> Result<Vec<Id<Object>>> {
    let path = path.as_ref();
    let axis: Mat3 = util::axis_matrix(opt.forward_axis, opt.up_axis)?;
    let name = util::stem(path);
    let mesh = parse_bytes(&util::read(path)?, &name, opt).map_err(|e| XenError::file(path, e))?;
    let scale = opt.global_scale * unit_scale(doc, opt.use_scene_unit);
    Ok(vec![build::add_imported(doc, &name, mesh, axis, scale)])
}

/// Writes the listed mesh objects, triangulated, in world space.
pub fn export(eval: &EvalScene, objects: &[Id<Object>], path: impl AsRef<Path>, opt: &StlExport) -> Result<()> {
    let path = path.as_ref(); eval.sound(objects).map_err(|e| XenError::file(path, e))?;
    let scale = opt.global_scale / unit_scale(&eval.doc, opt.use_scene_unit);
    let mut tris: Vec<[Vec3; 3]> = vec![];
    for (mesh, matrix) in build::instances(eval, objects, opt.apply_modifiers, opt.forward_axis, opt.up_axis, scale)? {
        let mirrored = matrix.determinant() < 0.0;
        for t in mesh.loop_tris() {
            let mut p = t.corners.map(|c| matrix.transform_point3(mesh.positions[mesh.corner_vert[c as usize] as usize]));
            if mirrored { p.swap(1, 2); }
            tris.push(p);
        }
    }
    let normal = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let mut out = vec![];
    if opt.ascii_format {
        out.extend_from_slice(b"solid xen3d\n");
        for t in &tris {
            let n = normal(t);
            let _ = writeln!(out, "facet normal {} {} {}\n outer loop", n.x, n.y, n.z);
            for p in t { let _ = writeln!(out, "  vertex {} {} {}", p.x, p.y, p.z); }
            out.extend_from_slice(b" endloop\nendfacet\n");
        }
        out.extend_from_slice(b"endsolid xen3d\n");
    } else {
        out.reserve(84 + tris.len() * 50);
        let mut header = [0u8; 80];
        header[..12].copy_from_slice(b"Xen3D binary");
        out.extend_from_slice(&header);
        out.extend_from_slice(&u32::try_from(tris.len()).map_err(|_| XenError::file(path, "too many triangles for STL"))?.to_le_bytes());
        for t in &tris {
            for v in [normal(t), t[0], t[1], t[2]] { for x in v.to_array() { out.extend_from_slice(&x.to_le_bytes()); } }
            out.extend_from_slice(&[0, 0]);
        }
    }
    util::write_atomic(path, &out)
}
