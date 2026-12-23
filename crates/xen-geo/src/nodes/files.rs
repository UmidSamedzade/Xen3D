//! Geometry and text from files, and nodes that only matter to a viewport.
use crate::{geo::*, run::*, value::*};
use std::{path::PathBuf, sync::Arc};
use xen_core::*;
use xen_io::{obj, ply, stl, Axis};

/// The bytes of a file. One that is not there is worth a note and gives nothing, as in Blender.
fn read(n: &mut N, path: &str) -> Option<(PathBuf, Vec<u8>)> { if path.is_empty() { return None; } let p = n.r.host.doc().abspath(path); match std::fs::read(&p) { Ok(b) => Some((p, b)), Err(e) => { n.note(format!("cannot read '{path}': {e}")); None } } }
fn bare(m: &mut Mesh) { m.name.clear(); crate::build::flat(m); }

/// Columns of numbers as attributes of points. A column's first value says whether it holds whole numbers; one with anything else in it is left out.
fn table(n: &mut N, text: &str, delimiter: &str) -> Result<Option<Mesh>> {
    let sep = match delimiter { "\\t" => b'\t', d if d.len() == 1 => d.as_bytes()[0], _ => { n.note("the delimiter has to be one character".into()); return Ok(None) } };
    let rows = cells(text, sep); let Some((head, rows)) = rows.split_first() else { return Ok(None) }; if rows.is_empty() { return Ok(None); } let mut m = Mesh { positions: vec![Vec3::ZERO; rows.len()], ..Default::default() };
    for (c, name) in head.iter().enumerate() {
        let col: Vec<&str> = rows.iter().map(|r| r.get(c).map_or("", |s| s.trim())).collect(); if name.is_empty() { continue; }
        let data = if let Ok(v) = col.iter().map(|s| s.parse::<i32>()).collect::<std::result::Result<Vec<_>, _>>() { AttrData::Int(v) } else if let Ok(v) = col.iter().map(|s| s.parse::<f32>()).collect::<std::result::Result<Vec<_>, _>>() { AttrData::Float(v) } else { n.note(format!("column '{name}' is not made of numbers")); continue };
        if name != "position" { m.attributes.insert(name.clone(), Attribute { domain: Domain::Point, data }); }
    } Ok(Some(m))
}
/// Rows of cells; quoted ones may hold the delimiter, line ends and doubled quotes.
fn cells(t: &str, sep: u8) -> Vec<Vec<String>> {
    let b = t.strip_prefix('\u{feff}').unwrap_or(t).as_bytes(); let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], vec![], false); let mut i = 0; let text = |c: &mut Vec<u8>| String::from_utf8_lossy(&std::mem::take(c)).into_owned();
    while i < b.len() { let c = b[i]; i += 1; if quoted { if c != b'"' { cell.push(c); } else if b.get(i) == Some(&b'"') { cell.push(c); i += 1; } else { quoted = false; } } else if c == b'"' { quoted = true; } else if c == sep { row.push(text(&mut cell)); } else if c == b'\n' { row.push(text(&mut cell)); rows.push(std::mem::take(&mut row)); } else if c != b'\r' { cell.push(c); } }
    if !cell.is_empty() || !row.is_empty() { row.push(text(&mut cell)); rows.push(row); } rows.retain(|r| r.len() > 1 || !r[0].is_empty()); rows
}

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let out: Val = match id {
        "GeometryNodeImportText" => { let p = n.text("Path")?; let t = read(n, &p).map(|x| String::from_utf8_lossy(&x.1).into_owned()).unwrap_or_default(); crate::field::konst(Col::S(vec![t.as_str().into()])).into() }
        "GeometryNodeImportCSV" => { let (p, d) = (n.text("Path")?, n.text("Delimiter")?); let m = match read(n, &p) { Some((_, b)) => table(n, &String::from_utf8_lossy(&b), &d)?, None => None }; m.map_or_else(Geo::default, Geo::of_points).into() }
        "GeometryNodeImportSTL" | "GeometryNodeImportPLY" => { let p = n.text("Path")?; let m = match read(n, &p) { Some((_, b)) => Some(if id.ends_with("STL") { stl::parse_bytes(&b, "", &Default::default())? } else { ply::parse_bytes(&b, "", &ply::PlyImport::default())? }), None => None }; m.map_or_else(Geo::default, |mut m| { bare(&mut m); m.materials.clear(); Geo::of_mesh(m) }).into() }
        "GeometryNodeImportOBJ" => {
            let p = n.text("Path")?; let Some((path, _)) = read(n, &p) else { return n.out_at(0, Geo::default()).map(|_| true) }; let mut doc = Document::default(); let l = obj::import(&mut doc, &path, &obj::ObjImport { forward_axis: Axis::Y, up_axis: Axis::Z, ..Default::default() })?;
            let mut i = Inst::default(); for o in l { let Some(o) = doc.objects.get(o) else { continue }; let ObjectData::Mesh(m) = o.data else { continue }; let Some(m) = doc.meshes.get(m) else { continue }; let mut m = (**m).clone(); bare(&mut m); m.materials.clear(); i.of.push(i.refs.len() as u32); i.mats.push(Mat4::IDENTITY); i.refs.push(Ref::Geo(Arc::new(Geo { name: o.name.clone(), ..Geo::of_mesh(m) }))); }
            if i.is_empty() { Geo::default() } else { Geo::of_inst(i) }.into()
        }
        // Handles to drag in a viewport; they make nothing.
        "GeometryNodeGizmoDial" | "GeometryNodeGizmoLinear" | "GeometryNodeGizmoTransform" => Geo::default().into(),
        _ => return Ok(false),
    }; n.out_at(0, out)?; Ok(true)
}
