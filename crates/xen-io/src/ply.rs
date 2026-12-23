//! PLY (ASCII and binary of either byte order), matching Blender's `wm.ply_import` / `wm.ply_export`.
use crate::{build, util, Axis};
use rayon::prelude::*;
use std::{collections::HashMap, io::Write as _, path::Path};
use xen_core::{AttrData, Document, Domain, EvalScene, Id, Mesh, Object, PropBag, Result, Vec2, Vec3, XenError};

/// Fields as Blender's `wm.ply_import` operator.
#[derive(Clone, Debug)]
pub struct PlyImport { pub forward_axis: Axis, pub up_axis: Axis, pub global_scale: f32, pub use_scene_unit: bool, pub merge_verts: bool, pub import_attributes: bool, /// SRGB, LINEAR or NONE.
    pub import_colors: String }
impl Default for PlyImport { fn default() -> Self { Self { forward_axis: Axis::Y, up_axis: Axis::Z, global_scale: 1.0, use_scene_unit: false, merge_verts: false, import_attributes: true, import_colors: "SRGB".into() } } }
impl PlyImport {
    pub fn from_props(p: &PropBag) -> Result<Self> { Ok(Self { forward_axis: p.str("forward_axis").parse()?, up_axis: p.str("up_axis").parse()?, global_scale: p.f32("global_scale"), use_scene_unit: p.bool("use_scene_unit"), merge_verts: p.bool("merge_verts"), import_attributes: p.bool("import_attributes"), import_colors: p.str("import_colors").into() }) }
}
/// Fields as Blender's `wm.ply_export` operator.
#[derive(Clone, Debug)]
pub struct PlyExport { pub forward_axis: Axis, pub up_axis: Axis, pub global_scale: f32, pub ascii_format: bool, pub apply_modifiers: bool, pub export_uv: bool, pub export_normals: bool, /// SRGB, LINEAR or NONE.
    pub export_colors: String, pub export_attributes: bool, pub export_triangulated_mesh: bool }
impl Default for PlyExport { fn default() -> Self { Self { forward_axis: Axis::Y, up_axis: Axis::Z, global_scale: 1.0, ascii_format: false, apply_modifiers: true, export_uv: true, export_normals: false, export_colors: "SRGB".into(), export_attributes: true, export_triangulated_mesh: false } } }
impl PlyExport {
    pub fn from_props(p: &PropBag) -> Result<Self> { Ok(Self { forward_axis: p.str("forward_axis").parse()?, up_axis: p.str("up_axis").parse()?, global_scale: p.f32("global_scale"), ascii_format: p.bool("ascii_format"), apply_modifiers: p.bool("apply_modifiers"), export_uv: p.bool("export_uv"), export_normals: p.bool("export_normals"), export_colors: p.str("export_colors").into(), export_attributes: p.bool("export_attributes"), export_triangulated_mesh: p.bool("export_triangulated_mesh") }) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { I8, U8, I16, U16, I32, U32, F32, F64 }
impl Kind {
    fn parse(s: &str) -> Option<Self> { Some(match s { "char" | "int8" => Self::I8, "uchar" | "uint8" => Self::U8, "short" | "int16" => Self::I16, "ushort" | "uint16" => Self::U16, "int" | "int32" => Self::I32, "uint" | "uint32" => Self::U32, "float" | "float32" => Self::F32, "double" | "float64" => Self::F64, _ => return None }) }
    fn size(self) -> usize { match self { Self::I8 | Self::U8 => 1, Self::I16 | Self::U16 => 2, Self::I32 | Self::U32 | Self::F32 => 4, Self::F64 => 8 } }
    fn read(self, b: &[u8], big: bool) -> f64 {
        macro_rules! n { ($t:ty) => {{ let mut a = [0u8; std::mem::size_of::<$t>()]; a.copy_from_slice(&b[..std::mem::size_of::<$t>()]); (if big { <$t>::from_be_bytes(a) } else { <$t>::from_le_bytes(a) }) as f64 }}; }
        match self { Self::I8 => n!(i8), Self::U8 => n!(u8), Self::I16 => n!(i16), Self::U16 => n!(u16), Self::I32 => n!(i32), Self::U32 => n!(u32), Self::F32 => n!(f32), Self::F64 => n!(f64) }
    }
}
struct Prop { name: String, kind: Kind, list: Option<Kind> }
struct Element { name: String, count: usize, props: Vec<Prop> }
/// One element's values: scalar columns by property, list properties as (offsets, values).
struct Table { scalars: Vec<Vec<f64>>, lists: Vec<(Vec<u32>, Vec<f64>)> }

fn header(data: &[u8]) -> Result<(Vec<Element>, &str, usize)> {
    let bad = |n: usize, m: &str| XenError::invalid(format!("line {n}: {m}"));
    let (mut at, mut n) = (0, 0);
    let mut elements: Vec<Element> = vec![];
    let mut format = "";
    loop {
        let end = memchr::memchr(b'\n', &data[at..]).map(|i| at + i).ok_or_else(|| XenError::invalid("the PLY header has no end_header"))?;
        let line = std::str::from_utf8(&data[at..end]).map_err(|_| bad(n + 1, "the header is not text"))?.trim();
        at = end + 1;
        n += 1;
        let w: Vec<&str> = line.split_whitespace().collect();
        if n == 1 { if line != "ply" { return Err(XenError::invalid("not a PLY file")); } continue; }
        match w.as_slice() {
            ["format", f, _] => format = match *f { "ascii" => "ascii", "binary_little_endian" => "le", "binary_big_endian" => "be", _ => return Err(bad(n, "unknown format")) },
            ["element", name, count] => elements.push(Element { name: name.to_string(), count: count.parse().map_err(|_| bad(n, "bad element count"))?, props: vec![] }),
            ["property", "list", c, t, name] => elements.last_mut().ok_or_else(|| bad(n, "property before element"))?.props.push(Prop { name: name.to_string(), kind: Kind::parse(t).ok_or_else(|| bad(n, "unknown type"))?, list: Some(Kind::parse(c).ok_or_else(|| bad(n, "unknown type"))?) }),
            ["property", t, name] => elements.last_mut().ok_or_else(|| bad(n, "property before element"))?.props.push(Prop { name: name.to_string(), kind: Kind::parse(t).ok_or_else(|| bad(n, "unknown type"))?, list: None }),
            ["end_header"] => break,
            [] | ["comment", ..] | ["obj_info", ..] => {}
            _ => return Err(bad(n, "unknown header line")),
        }
    }
    if format.is_empty() { return Err(XenError::invalid("the PLY header has no format line")); }
    for e in &elements {
        if e.count > 0 && e.props.is_empty() { return Err(XenError::invalid(format!("element '{}' has no properties", e.name))); }
        // Each value takes at least one byte, so a larger count is a lie.
        if e.count > data.len() { return Err(XenError::invalid(format!("element '{}' declares {} entries, more than the file can hold", e.name, e.count))); }
    }
    Ok((elements, format, at))
}

fn empty_table(e: &Element) -> Table {
    Table { scalars: e.props.iter().map(|p| if p.list.is_none() { vec![0.0; e.count] } else { vec![] }).collect(), lists: e.props.iter().map(|p| if p.list.is_some() { (vec![0], vec![]) } else { (vec![], vec![]) }).collect() }
}

fn binary(data: &[u8], at: &mut usize, e: &Element, big: bool) -> Result<Table> {
    let short = || XenError::invalid(format!("byte {}: the file ends inside element '{}'", data.len(), e.name));
    let mut t = empty_table(e);
    if e.props.iter().all(|p| p.list.is_none()) {
        let stride: usize = e.props.iter().map(|p| p.kind.size()).sum();
        let len = stride.checked_mul(e.count).ok_or_else(short)?;
        let block = data.get(*at..*at + len).ok_or_else(short)?;
        *at += len;
        let mut offset = 0;
        for (p, col) in e.props.iter().zip(&mut t.scalars) {
            let o = offset;
            col.par_iter_mut().with_min_len(4096).zip(block.par_chunks_exact(stride.max(1))).for_each(|(v, rec)| *v = p.kind.read(&rec[o..], big));
            offset += p.kind.size();
        }
        return Ok(t);
    }
    for row in 0..e.count {
        for (k, p) in e.props.iter().enumerate() {
            let mut take = |kind: Kind| -> Result<f64> { let b = data.get(*at..*at + kind.size()).ok_or_else(short)?; *at += kind.size(); Ok(kind.read(b, big)) };
            match p.list {
                None => t.scalars[k][row] = take(p.kind)?,
                Some(c) => {
                    let n = take(c)?;
                    if n < 0.0 || n > data.len() as f64 { return Err(XenError::invalid(format!("byte {}: bad list length in element '{}'", *at, e.name))); }
                    for _ in 0..n as usize { let v = take(p.kind)?; t.lists[k].1.push(v); }
                    let end = t.lists[k].1.len() as u32;
                    t.lists[k].0.push(end);
                }
            }
        }
    }
    Ok(t)
}

fn ascii<'a>(lines: &mut impl Iterator<Item = (usize, &'a [u8])>, e: &Element) -> Result<Table> {
    let rows: Vec<(usize, &[u8])> = lines.take(e.count).collect();
    if rows.len() < e.count { return Err(XenError::invalid(format!("the file ends inside element '{}': {} of {} lines", e.name, rows.len(), e.count))); }
    // Parse lines in parallel into (values, list lengths), then fill the columns.
    let parsed: Vec<Result<(Vec<f64>, Vec<u32>)>> = rows.par_iter().with_min_len(1024).map(|&(n, line)| {
        let mut w = crate::obj::parse::Words(line);
        // Floats may be "nan" (Blender writes it for missing UVs); counts and indices may not.
        let mut next = |float: bool| -> Result<f64> {
            let word = w.next().ok_or_else(|| XenError::invalid(format!("line {n}: too few values")))?;
            std::str::from_utf8(word).ok().and_then(|s| s.parse::<f64>().ok()).filter(|v| float || v.is_finite()).ok_or_else(|| XenError::invalid(format!("line {n}: '{}' is not a number", String::from_utf8_lossy(word))))
        };
        let (mut values, mut lens) = (Vec::with_capacity(e.props.len()), vec![]);
        for p in &e.props {
            match p.list {
                None => values.push(next(matches!(p.kind, Kind::F32 | Kind::F64))?),
                Some(_) => {
                    let c = next(false)?;
                    if c < 0.0 || c > line.len() as f64 { return Err(XenError::invalid(format!("line {n}: bad list length"))); }
                    lens.push(c as u32);
                    for _ in 0..c as usize { values.push(next(matches!(p.kind, Kind::F32 | Kind::F64))?); }
                }
            }
        }
        Ok((values, lens))
    }).collect();
    let mut t = empty_table(e);
    for (row, r) in parsed.into_iter().enumerate() {
        let (values, lens) = r?;
        let (mut v, mut l) = (0, 0);
        for (k, p) in e.props.iter().enumerate() {
            match p.list {
                None => { t.scalars[k][row] = values[v]; v += 1; }
                Some(_) => { let n = lens[l] as usize; t.lists[k].1.extend_from_slice(&values[v..v + n]); v += n; l += 1; let end = t.lists[k].1.len() as u32; t.lists[k].0.push(end); }
            }
        }
    }
    Ok(t)
}

pub fn parse_bytes(data: &[u8], name: &str, opt: &PlyImport) -> Result<Mesh> {
    let (elements, format, start) = header(data)?;
    let mut at = start;
    let first_line = data[..start].iter().filter(|&&b| b == b'\n').count() + 1;
    let mut lines = data[start..].split(|&b| b == b'\n').enumerate().map(|(i, l)| (i + first_line, l)).filter(|(_, l)| !crate::obj::parse::trim(l).is_empty());
    let mut tables = HashMap::new();
    for e in &elements {
        let t = if format == "ascii" { ascii(&mut lines, e)? } else { binary(data, &mut at, e, format == "be")? };
        tables.insert(e.name.as_str(), (e, t));
    }
    let Some((ve, vt)) = tables.get("vertex") else { return Err(XenError::invalid("the PLY has no vertex element")) };
    let col = |names: &[&str]| names.iter().find_map(|n| ve.props.iter().position(|p| p.name == *n && p.list.is_none()));
    let (Some(x), Some(y), Some(z)) = (col(&["x"]), col(&["y"]), col(&["z"])) else { return Err(XenError::invalid("vertices need x, y and z properties")) };
    let triple = |a: usize, b: usize, c: usize| -> Vec<Vec3> { (0..ve.count).map(|i| Vec3::new(vt.scalars[a][i] as f32, vt.scalars[b][i] as f32, vt.scalars[c][i] as f32)).collect() };
    let positions = triple(x, y, z);
    if let Some(i) = positions.iter().position(|p| !p.is_finite()) { return Err(XenError::invalid(format!("vertex {i} is not finite"))); }
    let (positions, index) = if opt.merge_verts { build::merge_points(&positions) } else { (positions, (0..ve.count as u32).collect()) };
    let vertex = |v: f64, what: &str| -> Result<u32> { if v >= 0.0 && (v as usize) < ve.count && v.fract() == 0.0 { Ok(index[v as usize]) } else { Err(XenError::invalid(format!("{what} uses vertex {v}, but there are {}", ve.count))) } };

    // Faces: keep those with at least 3 distinct vertices. `source` maps corners back to file vertices.
    let (mut corner_vert, mut source, mut offsets) = (vec![], vec![], vec![0u32]);
    if let Some((fe, ft)) = tables.get("face") && fe.count > 0 {
        let k = fe.props.iter().position(|p| p.list.is_some() && matches!(p.name.as_str(), "vertex_indices" | "vertex_index")).ok_or_else(|| XenError::invalid("faces need a vertex_indices list"))?;
        let (off, values) = &ft.lists[k];
        for f in 0..fe.count {
            let start = corner_vert.len();
            for &v in &values[off[f] as usize..off[f + 1] as usize] {
                let i = vertex(v, &format!("face {f}"))?;
                if !corner_vert[start..].contains(&i) { corner_vert.push(i); source.push(v as usize); }
            }
            if corner_vert.len() - start < 3 { corner_vert.truncate(start); source.truncate(start); continue; }
            offsets.push(corner_vert.len() as u32);
        }
    }
    let mut m = Mesh { name: name.into(), positions, face_offsets: offsets, corner_vert, ..Default::default() };
    if let Some((ee, et)) = tables.get("edge") && ee.count > 0 {
        let find = |n: &str| ee.props.iter().position(|p| p.name == n && p.list.is_none());
        let (Some(a), Some(b)) = (find("vertex1"), find("vertex2")) else { return Err(XenError::invalid("edges need vertex1 and vertex2")) };
        let mut seen = std::collections::HashSet::new();
        for i in 0..ee.count {
            let e = [vertex(et.scalars[a][i], "an edge")?, vertex(et.scalars[b][i], "an edge")?];
            if e[0] != e[1] && seen.insert((e[0].min(e[1]), e[0].max(e[1]))) { m.edges.push(e); }
        }
    }
    build::build_edges(&mut m);
    let nf = m.faces_len();
    let mut taken = vec!["x", "y", "z"];

    if let (Some(u), Some(v)) = (col(&["s", "u", "texture_u"]), col(&["t", "v", "texture_v"])) && nf > 0 {
        // Blender leaves garbage, NaN included, where a joined object had no UV map.
        let mut bad = 0;
        let mut finite = |x: f64| { let x = x as f32; if x.is_finite() { x } else { bad += 1; 0.0 } };
        m.set_uv("UVMap", source.iter().map(|&i| Vec2::new(finite(vt.scalars[u][i]), finite(vt.scalars[v][i]))).collect())?;
        if bad > 0 { eprintln!("PLY: {bad} texture coordinates are not finite numbers and were set to 0"); }
        taken.extend(["s", "u", "texture_u", "t", "v", "texture_v"]);
    }
    let normals = match (col(&["nx"]), col(&["ny"]), col(&["nz"])) { (Some(a), Some(b), Some(c)) => { taken.extend(["nx", "ny", "nz"]); Some(triple(a, b, c)) } _ => None };
    if nf > 0 {
        match &normals {
            Some(n) => build::set_file_normals(&mut m, source.iter().map(|&i| n[i]).collect())?,
            None => m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; nf]))?,
        }
    }
    // Which file vertex each mesh vertex takes its data from.
    let mut from = vec![0usize; m.verts_len()];
    for i in (0..ve.count).rev() { from[index[i] as usize] = i; }
    if let (Some(r), Some(g), Some(b)) = (col(&["red", "r"]), col(&["green", "g"]), col(&["blue", "b"])) {
        taken.extend(["red", "r", "green", "g", "blue", "b", "alpha", "a"]);
        if opt.import_colors != "NONE" {
            let a = col(&["alpha", "a"]);
            let scale = |k: usize, i: usize| { let v = vt.scalars[k][i] as f32; match ve.props[k].kind { Kind::U8 => v / 255.0, Kind::U16 => v / 65535.0, _ => v } };
            let decode = |c: f32| match opt.import_colors.as_str() { "SRGB" => crate::image::srgb_to_linear(c), _ => c };
            let colors = from.iter().map(|&i| [decode(scale(r, i)), decode(scale(g, i)), decode(scale(b, i)), a.map_or(1.0, |a| scale(a, i))]).collect();
            m.set_attr("Col", Domain::Point, AttrData::Color(colors))?;
            m.active_color = Some("Col".into());
        }
    }
    if opt.import_attributes {
        for (k, p) in ve.props.iter().enumerate() {
            if p.list.is_some() || taken.contains(&p.name.as_str()) || m.attributes.contains_key(&p.name) { continue; }
            m.set_attr(&p.name, Domain::Point, AttrData::Float(from.iter().map(|&i| vt.scalars[k][i] as f32).collect()))?;
        }
    }
    Ok(m)
}

/// Imports a PLY file as one object.
pub fn import(doc: &mut Document, path: impl AsRef<Path>, opt: &PlyImport) -> Result<Vec<Id<Object>>> {
    let path = path.as_ref();
    let axis = util::axis_matrix(opt.forward_axis, opt.up_axis)?;
    let name = util::stem(path);
    let mesh = parse_bytes(&util::read(path)?, &name, opt).map_err(|e| XenError::file(path, e))?;
    let unit = if opt.use_scene_unit { let s = doc.scene.get("UnitSettings").f32("scale_length"); if s > 0.0 { s } else { 1.0 } } else { 1.0 };
    Ok(vec![build::add_imported(doc, &name, mesh, axis, opt.global_scale * unit)])
}

/// Writes the listed mesh objects in world space as one vertex and face list. A vertex is repeated where its UV or normal differs.
pub fn export(eval: &EvalScene, objects: &[Id<Object>], path: impl AsRef<Path>, opt: &PlyExport) -> Result<()> {
    let path = path.as_ref(); eval.sound(objects).map_err(|e| XenError::file(path, e))?;
    let list = build::instances(eval, objects, opt.apply_modifiers, opt.forward_axis, opt.up_axis, opt.global_scale)?;
    let has_uv = opt.export_uv && list.iter().any(|(m, _)| m.active_uv_map().is_some());
    let has_color = opt.export_colors != "NONE" && list.iter().any(|(m, _)| m.active_color.as_deref().is_some_and(|n| matches!(m.attr(n).map(|a| &a.data), Some(AttrData::Color(_) | AttrData::ByteColor(_)))));
    // Point attributes of numbers and vectors of any exported mesh: the attribute, its component and the property's name.
    let mut extra: Vec<(String, usize, String)> = vec![];
    if opt.export_attributes {
        for (m, _) in &list { for (n, a) in &m.attributes { if a.domain == Domain::Point && !n.starts_with('.') && !n.contains(char::is_whitespace) && !extra.iter().any(|e| &e.0 == n) { match a.data { AttrData::Float(_) => extra.push((n.clone(), 0, n.clone())), AttrData::Float3(_) => extra.extend(['x', 'y', 'z'].iter().enumerate().map(|(k, c)| (n.clone(), k, format!("{n}_{c}")))), _ => {} } } } }
    }
    struct Vertex { p: Vec3, n: Vec3, uv: Vec2, color: [u8; 4], extra: Vec<f32> }
    let (mut verts, mut faces, mut edges): (Vec<Vertex>, Vec<Vec<u32>>, Vec<[u32; 2]>) = (vec![], vec![], vec![]);
    for (m, matrix) in &list {
        let linear = xen_core::Mat3::from_mat4(*matrix);
        let nm = if linear.determinant().abs() > 1e-30 { linear.inverse().transpose() } else { linear };
        let mirrored = linear.determinant() < 0.0;
        let normals = if opt.export_normals { m.corner_normals() } else { vec![] };
        let vnormals = if opt.export_normals { m.vertex_normals() } else { vec![] };
        let uv = m.active_uv_map();
        let color = m.active_color.as_deref().and_then(|n| m.attr(n));
        let color_at = |v: usize, c: usize| -> [u8; 4] {
            let Some(a) = color else { return [255; 4] };
            let i = match a.domain { Domain::Point => v, Domain::Corner => c, _ => return [255; 4] };
            let byte = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            match &a.data {
                AttrData::Color(x) => { let c = x[i]; let enc = |x: f32| byte(if opt.export_colors == "SRGB" { crate::image::linear_to_srgb(x.max(0.0)) } else { x }); [enc(c[0]), enc(c[1]), enc(c[2]), byte(c[3])] }
                AttrData::ByteColor(x) => { let c = x[i]; if opt.export_colors == "SRGB" { c } else { let lin = |x: u8| byte(crate::image::srgb_to_linear(x as f32 / 255.0)); [lin(c[0]), lin(c[1]), lin(c[2]), c[3]] } }
                _ => [255; 4],
            }
        };
        let corner_color = color.is_some_and(|a| a.domain == Domain::Corner);
        let extras: Vec<Option<(&AttrData, usize)>> = extra.iter().map(|(n, k, _)| m.attr(n).filter(|a| a.domain == Domain::Point).map(|a| (&a.data, *k))).collect();
        let base = verts.len() as u32;
        let mut made: HashMap<(u32, [u32; 2], [u32; 3], [u8; 4]), u32> = HashMap::new();
        let mut first_of = vec![u32::MAX; m.verts_len()];
        let mut vertex = |verts: &mut Vec<Vertex>, v: usize, corner: Option<usize>| -> u32 {
            let t = corner.and_then(|c| uv.map(|u| u[c])).filter(|_| has_uv).unwrap_or(Vec2::ZERO);
            let n = if opt.export_normals { (nm * corner.map_or(vnormals[v], |c| normals[c])).normalize_or_zero() * if mirrored { -1.0 } else { 1.0 } } else { Vec3::ZERO };
            let col = if has_color { match corner { Some(c) => color_at(v, c), None if !corner_color => color_at(v, 0), None => [255; 4] } } else { [255; 4] };
            let key = (v as u32, [t.x.to_bits(), t.y.to_bits()], [n.x.to_bits(), n.y.to_bits(), n.z.to_bits()], col);
            let id = *made.entry(key).or_insert_with(|| {
                verts.push(Vertex { p: matrix.transform_point3(m.positions[v]), n, uv: t, color: col, extra: extras.iter().map(|e| match e { Some((AttrData::Float(x), _)) => x[v], Some((AttrData::Float3(x), k)) => x[v][*k], _ => 0.0 }).collect() });
                verts.len() as u32 - 1
            });
            if first_of[v] == u32::MAX { first_of[v] = id; }
            id
        };
        let tris = if opt.export_triangulated_mesh { m.loop_tris() } else { vec![] };
        let polys: Vec<Vec<usize>> = if opt.export_triangulated_mesh { tris.iter().map(|t| t.corners.map(|c| c as usize).to_vec()).collect() } else { (0..m.faces_len()).map(|f| m.face(f).collect()).collect() };
        for mut poly in polys {
            if mirrored { poly[1..].reverse(); }
            faces.push(poly.iter().map(|&c| vertex(&mut verts, m.corner_vert[c] as usize, Some(c))).collect());
        }
        // Loose vertices and edges.
        let mut in_face = vec![false; m.verts_len()];
        for &v in &m.corner_vert { in_face[v as usize] = true; }
        for v in 0..m.verts_len() { if !in_face[v] { vertex(&mut verts, v, None); } }
        let used: std::collections::HashSet<u32> = m.corner_edge.iter().copied().collect();
        for (i, e) in m.edges.iter().enumerate() {
            if !used.contains(&(i as u32)) { let [a, b] = e.map(|v| { let v = v as usize; if first_of[v] != u32::MAX { first_of[v] } else { base } }); edges.push([a, b]); }
        }
    }
    let mut out = vec![];
    let _ = write!(out, "ply\nformat {} 1.0\ncomment Xen3D\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\n", if opt.ascii_format { "ascii" } else { "binary_little_endian" }, verts.len());
    if opt.export_normals { out.extend_from_slice(b"property float nx\nproperty float ny\nproperty float nz\n"); }
    if has_color { out.extend_from_slice(b"property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n"); }
    if has_uv { out.extend_from_slice(b"property float s\nproperty float t\n"); }
    for (_, _, n) in &extra { let _ = writeln!(out, "property float {n}"); }
    let big_faces = faces.iter().any(|f| f.len() > 255);
    let _ = write!(out, "element face {}\nproperty list {} uint vertex_indices\n", faces.len(), if big_faces { "uint" } else { "uchar" });
    if !edges.is_empty() { let _ = write!(out, "element edge {}\nproperty int vertex1\nproperty int vertex2\n", edges.len()); }
    out.extend_from_slice(b"end_header\n");
    let ascii = opt.ascii_format;
    for v in &verts {
        let mut floats = v.p.to_array().to_vec();
        if opt.export_normals { floats.extend(v.n.to_array()); }
        if ascii {
            for x in &floats { let _ = write!(out, "{x} "); }
            if has_color { for x in v.color { let _ = write!(out, "{x} "); } }
            if has_uv { let _ = write!(out, "{} {} ", v.uv.x, v.uv.y); }
            for x in &v.extra { let _ = write!(out, "{x} "); }
            out.pop();
            out.push(b'\n');
        } else {
            for x in &floats { out.extend_from_slice(&x.to_le_bytes()); }
            if has_color { out.extend_from_slice(&v.color); }
            if has_uv { for x in v.uv.to_array() { out.extend_from_slice(&x.to_le_bytes()); } }
            for x in &v.extra { out.extend_from_slice(&x.to_le_bytes()); }
        }
    }
    for f in &faces {
        if ascii {
            let _ = write!(out, "{}", f.len());
            for i in f { let _ = write!(out, " {i}"); }
            out.push(b'\n');
        } else {
            if big_faces { out.extend_from_slice(&(f.len() as u32).to_le_bytes()); } else { out.push(f.len() as u8); }
            for i in f { out.extend_from_slice(&i.to_le_bytes()); }
        }
    }
    for e in &edges {
        if ascii { let _ = writeln!(out, "{} {}", e[0], e[1]); } else { for i in e { out.extend_from_slice(&i.to_le_bytes()); } }
    }
    util::write_atomic(path, &out)
}
