//! DXF drawings of release 12 in text form: a layer for every object, its faces as 3DFACE and its loose edges as LINE.
use rayon::prelude::*;
use std::{fmt::Write as _, path::Path};
use xen_core::*;

pub fn export(eval: &EvalScene, objects: &[Id<Object>], path: impl AsRef<Path>, global_scale: f32) -> Result<()> {
    let mut layers: Vec<String> = vec![]; let mut body: Vec<String> = vec![]; let mut any = false;
    for x in &eval.instances {
        if !objects.contains(&x.object) { continue; } let m = &x.mesh; let name: String = eval.doc.objects.get(x.object).map(|o| o.name.as_str()).unwrap_or("0").to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '$' | '-' | '_') { c } else { '_' }).take(31).collect(); let co: Vec<glam::Vec3> = m.positions.par_iter().map(|p| x.matrix.transform_point3(*p) * global_scale).collect(); let name = if name.is_empty() { "0".into() } else { name }; if !layers.contains(&name) { layers.push(name.clone()); }
        let mut quads: Vec<[u32; 4]> = vec![]; let mut big = false; for f in m.face_offsets.windows(2) { let c = &m.corner_vert[f[0] as usize..f[1] as usize]; match c.len() { 3 => quads.push([c[0], c[1], c[2], c[2]]), 4 => quads.push([c[0], c[1], c[2], c[3]]), _ => big = true } } if big { for t in m.loop_tris() { let f = t.face as usize; if m.face_offsets[f + 1] - m.face_offsets[f] > 4 { let v = t.corners.map(|c| m.corner_vert[c as usize]); quads.push([v[0], v[1], v[2], v[2]]); } } }
        let mut used = vec![false; m.edges.len()]; for e in &m.corner_edge { if let Some(u) = used.get_mut(*e as usize) { *u = true; } } let loose: Vec<[u32; 2]> = m.edges.iter().zip(&used).filter(|e| !e.1).map(|e| *e.0).collect(); any |= !quads.is_empty() || !loose.is_empty(); let point = |s: &mut String, k: usize, v: u32| { let p = co[v as usize]; let _ = write!(s, "{}\n{}\n{}\n{}\n{}\n{}\n", 10 + k, p.x, 20 + k, p.y, 30 + k, p.z); };
        body.extend(quads.par_chunks(4096).map(|c| { let mut s = String::with_capacity(c.len() * 160); for q in c { let _ = write!(s, "0\n3DFACE\n8\n{name}\n"); for (k, v) in q.iter().enumerate() { point(&mut s, k, *v); } } s }).collect::<Vec<_>>()); body.extend(loose.par_chunks(4096).map(|c| { let mut s = String::new(); for e in c { let _ = write!(s, "0\nLINE\n8\n{name}\n"); point(&mut s, 0, e[0]); point(&mut s, 1, e[1]); } s }).collect::<Vec<_>>());
    }
    if !any { return Err(XenError::invalid("no mesh to export")); } let mut o = format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n{}\n", layers.len()); for (i, l) in layers.iter().enumerate() { let _ = write!(o, "0\nLAYER\n2\n{l}\n70\n0\n62\n{}\n6\nCONTINUOUS\n", i % 7 + 1); } o.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"); for b in body { o.push_str(&b); } o.push_str("0\nENDSEC\n0\nEOF\n"); crate::save(path.as_ref(), o.as_bytes())
}
