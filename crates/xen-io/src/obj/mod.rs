//! Wavefront OBJ and MTL, matching Blender's `wm.obj_import` / `wm.obj_export`.
mod export;
mod mtl;
pub(crate) mod parse;

pub use export::{export, ObjExport};

use crate::{util, Axis};
use parse::{Event, Piece};
use rayon::prelude::*;
use std::{collections::{HashMap, HashSet}, path::Path};
use xen_core::{glam::Mat3, AttrData, Document, Domain, Id, Mat4, Material, Mesh, Object, ObjectData, PropBag, Result, Vec2, Vec3, XenError};

/// Fields as Blender's `wm.obj_import` operator.
#[derive(Clone, Debug)]
pub struct ObjImport {
    pub forward_axis: Axis, pub up_axis: Axis, pub global_scale: f32,
    /// Divide the scale by 10 until the largest dimension is at most this; 0: off.
    pub clamp_size: f32,
    pub use_split_objects: bool, pub use_split_groups: bool, pub import_vertex_groups: bool, pub validate_meshes: bool,
    /// MAKE_UNIQUE or REFERENCE_EXISTING.
    pub mtl_name_collision_mode: String,
}
impl Default for ObjImport {
    fn default() -> Self { Self { forward_axis: Axis::NegZ, up_axis: Axis::Y, global_scale: 1.0, clamp_size: 0.0, use_split_objects: true, use_split_groups: false, import_vertex_groups: false, validate_meshes: true, mtl_name_collision_mode: "MAKE_UNIQUE".into() } }
}
impl ObjImport {
    /// From "operators/wm.obj_import" properties.
    pub fn from_props(p: &PropBag) -> Result<Self> {
        Ok(Self { forward_axis: p.str("forward_axis").parse()?, up_axis: p.str("up_axis").parse()?, global_scale: p.f32("global_scale"), clamp_size: p.f32("clamp_size"), use_split_objects: p.bool("use_split_objects"), use_split_groups: p.bool("use_split_groups"), import_vertex_groups: p.bool("import_vertex_groups"), validate_meshes: p.bool("validate_meshes"), mtl_name_collision_mode: p.str("mtl_name_collision_mode").into() })
    }
}

#[derive(Default)]
struct Geometry {
    name: String,
    /// (piece, face index in the piece, material slot, smooth, vertex group, absolute counts before the piece)
    faces: Vec<FaceRef>,
    lines: Vec<[u32; 2]>,
    materials: Vec<String>,
    groups: Vec<String>,
}
#[derive(Clone, Copy)]
struct FaceRef { piece: u32, face: u32, slot: u32, smooth: bool, group: u32 }

struct Source<'a> { pieces: Vec<Piece<'a>>, base: Vec<[u32; 3]>, v: Vec<Vec3>, vt: Vec<[f32; 2]>, vn: Vec<Vec3>, colors: HashMap<u32, [f32; 3]> }

/// Imports an OBJ file; returns the new objects.
pub fn import(doc: &mut Document, path: impl AsRef<Path>, opt: &ObjImport) -> Result<Vec<Id<Object>>> {
    let path = path.as_ref();
    let axis = util::axis_matrix(opt.forward_axis, opt.up_axis)?;
    let data = util::read(path)?;
    import_bytes(doc, &data, path, axis, opt).map_err(|e| match e { e @ XenError::File { .. } => e, e => XenError::file(path, e) })
}

fn import_bytes(doc: &mut Document, data: &[u8], path: &Path, axis: Mat3, opt: &ObjImport) -> Result<Vec<Id<Object>>> {
    let mut pieces = parse::parse(data)?;
    let mut src = Source { base: vec![], v: vec![], vt: vec![], vn: vec![], colors: HashMap::new(), pieces: vec![] };
    for p in &mut pieces {
        let base = [src.v.len() as u32, src.vt.len() as u32, src.vn.len() as u32];
        src.base.push(base);
        for &(i, c) in &p.colors { src.colors.insert(base[0] + i, c); }
        src.v.append(&mut p.v); src.vt.append(&mut p.vt); src.vn.append(&mut p.vn);
    }
    src.pieces = pieces;
    let stem = util::stem(path);
    let dir = path.parent().unwrap_or(Path::new("."));

    // Sequential pass over state changes.
    let mut geos = vec![Geometry { name: stem.clone(), ..Default::default() }];
    let mut libraries: Vec<String> = vec![];
    let (mut material, mut smooth, mut group) = (None::<String>, false, String::new());
    for (pi, p) in src.pieces.iter().enumerate() {
        let (mut ev, mut li) = (0, 0);
        for fi in 0..=p.faces.len() {
            loop {
                let next_event = p.events.get(ev).filter(|e| e.0 as usize <= fi);
                let line_limit = next_event.map_or(if fi == p.faces.len() { p.lines.len() as u32 } else { li }, |e| e.1);
                while li < line_limit {
                    let (a, b, before) = p.lines[li as usize];
                    let seen = src.base[pi][0] + before;
                    let fix = |i: i32| -> Result<u32> { let x = if i < 0 { seen as i64 + i as i64 } else { i as i64 - 1 }; if x < 0 || x >= src.v.len() as i64 { return Err(XenError::invalid(format!("a line uses vertex {i}, but there are {}", src.v.len()))); } Ok(x as u32) };
                    let e = [fix(a)?, fix(b)?];
                    if e[0] != e[1] && let Some(g) = geos.last_mut() { g.lines.push(e); }
                    li += 1;
                }
                let Some(e) = next_event else { break };
                ev += 1;
                let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                let mut start = |name: String| {
                    let name = if name.is_empty() { "New object".to_string() } else { name };
                    match geos.last_mut() {
                        Some(g) if g.faces.is_empty() && g.lines.is_empty() => g.name = name,
                        _ => geos.push(Geometry { name, ..Default::default() }),
                    }
                };
                match &e.2 {
                    Event::Object(n) => { if opt.use_split_objects { start(text(n)); material = None; } }
                    Event::Group(n) => { group = if n.is_empty() { "Group".into() } else { text(n) }; if opt.use_split_groups { start(text(n)); } }
                    Event::Material(n) => material = Some(text(n)),
                    Event::Smooth(s) => smooth = *s != 0,
                    Event::Library(n) => { let n = text(n); if !libraries.contains(&n) { libraries.push(n); } }
                }
            }
            if fi == p.faces.len() { break; }
            let Some(g) = geos.last_mut() else { break };
            let slot = match &material {
                Some(m) => g.materials.iter().position(|x| x == m).unwrap_or_else(|| { g.materials.push(m.clone()); g.materials.len() - 1 }) as u32,
                None => 0,
            };
            let gi = if opt.import_vertex_groups && !opt.use_split_groups && !group.is_empty() {
                g.groups.iter().position(|x| *x == group).unwrap_or_else(|| { g.groups.push(group.clone()); g.groups.len() - 1 }) as u32
            } else { u32::MAX };
            g.faces.push(FaceRef { piece: pi as u32, face: fi as u32, slot, smooth, group: gi });
        }
    }
    geos.retain(|g| !g.faces.is_empty() || !g.lines.is_empty());

    let meshes: Vec<Result<Mesh>> = if geos.is_empty() {
        if src.v.is_empty() { return Err(XenError::invalid("no vertices in the file")); }
        // A point cloud: every vertex, one object.
        geos.push(Geometry { name: stem.clone(), ..Default::default() });
        vec![Mesh::from_polygons(&stem, src.v.clone(), &[], Vec::<[u32; 3]>::new())]
    } else {
        geos.par_iter().map(|g| build_mesh(&src, g, opt)).collect()
    };
    let meshes = meshes.into_iter().collect::<Result<Vec<_>>>()?;

    let mut defs = HashMap::new();
    if libraries.is_empty() && path.with_extension("mtl").exists() && geos.iter().any(|g| !g.materials.is_empty()) { libraries.push(format!("{stem}.mtl")); }
    for lib in &libraries {
        let p = dir.join(lib);
        match std::fs::read(&p) {
            Ok(d) => mtl::parse(&d, &mut defs)?,
            // The geometry is still good; the materials keep their defaults, as in Blender.
            Err(e) => eprintln!("warning: {}: material library not read: {e}", p.display()),
        }
    }

    let mut scale = opt.global_scale;
    if opt.clamp_size > 0.0 && !src.v.is_empty() {
        let (lo, hi) = src.v.iter().fold((src.v[0], src.v[0]), |(a, b), &p| (a.min(p), b.max(p)));
        let size = (hi - lo).max_element();
        while size.is_finite() && size * scale > opt.clamp_size && scale > 1e-20 { scale /= 10.0; }
    }
    let matrix = Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_mat3(axis);

    let mut images = HashMap::new();
    let mut materials: HashMap<String, Id<Material>> = HashMap::new();
    let mut out = vec![];
    for (g, mut mesh) in geos.into_iter().zip(meshes) {
        for name in &g.materials {
            let id = match materials.get(name) {
                Some(&id) => id,
                None => {
                    let existing = (opt.mtl_name_collision_mode == "REFERENCE_EXISTING").then(|| doc.materials.iter().find(|m| m.1.name == *name).map(|m| m.0)).flatten();
                    let id = match existing { Some(id) => id, None => mtl::build(doc, &mut images, name, defs.get(name), dir)? };
                    materials.insert(name.clone(), id);
                    id
                }
            };
            mesh.materials.push(Some(id));
        }
        let mesh_id = doc.add_mesh(mesh);
        let obj = doc.add_object(&g.name, ObjectData::Mesh(mesh_id));
        if let Some(o) = doc.objects.get_mut(obj) { o.trs.set_matrix(&matrix); }
        out.push(obj);
    }
    Ok(out)
}

fn build_mesh(src: &Source, g: &Geometry, opt: &ObjImport) -> Result<Mesh> {
    let total: usize = g.faces.iter().map(|f| src.pieces[f.piece as usize].faces[f.face as usize].len as usize).sum();
    // Absolute (v, vt, vn) per corner.
    let mut corners: Vec<[u32; 3]> = Vec::with_capacity(total);
    let mut ranges: Vec<(u32, u32)> = Vec::with_capacity(g.faces.len());
    let mut props: Vec<FaceRef> = Vec::with_capacity(g.faces.len());
    let mut broken: Vec<(Vec<[u32; 3]>, FaceRef)> = vec![];
    let mut key = vec![];
    for f in &g.faces {
        let p = &src.pieces[f.piece as usize];
        let face = p.faces[f.face as usize];
        let base = src.base[f.piece as usize];
        let start = corners.len() as u32;
        for raw in &p.corners[face.start as usize..(face.start + face.len) as usize] {
            let mut c = [u32::MAX; 3];
            for k in 0..3 {
                let i = raw[k];
                if i == 0 { continue; }
                let len = [src.v.len(), src.vt.len(), src.vn.len()][k] as i64;
                let x = if i < 0 { (base[k] + face.before[k]) as i64 + i as i64 } else { i as i64 - 1 };
                if x < 0 || x >= len { return Err(XenError::invalid(format!("face {} of object '{}' uses {} {i}, but there are {len}", ranges.len() + 1, g.name, ["vertex", "texture coordinate", "normal"][k]))); }
                c[k] = x as u32;
            }
            corners.push(c);
        }
        let cs = &corners[start as usize..];
        let repeated = if cs.len() <= 4 {
            (1..cs.len()).any(|i| cs[..i].iter().any(|c| c[0] == cs[i][0]))
        } else {
            key.clear();
            key.extend(cs.iter().map(|c| c[0]));
            key.sort_unstable();
            key.windows(2).any(|w| w[0] == w[1])
        };
        if repeated || cs.len() < 3 {
            // Keep what is left of the polygon once repeats are gone; it is appended after the good faces.
            let mut unique: Vec<[u32; 3]> = vec![];
            for &c in cs { if !unique.iter().any(|u| u[0] == c[0]) { unique.push(c); } }
            if unique.len() >= 3 { broken.push((unique, *f)); }
            corners.truncate(start as usize);
            continue;
        }
        ranges.push((start, cs.len() as u32));
        props.push(*f);
    }
    for (cs, f) in broken {
        ranges.push((corners.len() as u32, cs.len() as u32));
        corners.extend(cs);
        props.push(f);
    }
    if opt.validate_meshes {
        let dup = crate::build::duplicate_faces(ranges.len(), |f| corners[ranges[f].0 as usize..(ranges[f].0 + ranges[f].1) as usize].iter().map(|c| c[0]).collect());
        if dup.iter().any(|&d| d) {
            let mut kept = Vec::with_capacity(corners.len());
            let mut at = 0;
            for (f, r) in ranges.iter_mut().enumerate() {
                if dup[f] { continue; }
                let start = kept.len() as u32;
                kept.extend_from_slice(&corners[r.0 as usize..(r.0 + r.1) as usize]);
                props[at] = props[f];
                *r = (start, r.1);
                at += 1;
            }
            let mut i = 0;
            ranges.retain(|_| { i += 1; !dup[i - 1] });
            props.truncate(at);
            corners = kept;
        }
    }

    // The object's vertices are those it uses, in file order.
    let mut used: Vec<u32> = corners.iter().map(|c| c[0]).chain(g.lines.iter().flatten().copied()).collect();
    used.par_sort_unstable();
    used.dedup();
    let (lo, hi) = (used.first().copied().unwrap_or(0), used.last().copied().unwrap_or(0));
    let mut remap = vec![u32::MAX; if used.is_empty() { 0 } else { (hi - lo + 1) as usize }];
    for (i, &v) in used.iter().enumerate() { remap[(v - lo) as usize] = i as u32; }
    let local = |v: u32| remap[(v - lo) as usize];
    let mut mesh = Mesh { name: g.name.clone(), positions: used.iter().map(|&v| src.v[v as usize]).collect(), face_offsets: Vec::with_capacity(ranges.len() + 1), ..Default::default() };
    mesh.face_offsets.push(0);
    mesh.corner_vert = corners.iter().map(|c| local(c[0])).collect();
    // Corner ranges are contiguous and in order, so the offsets are the running ends.
    mesh.face_offsets.extend(ranges.iter().map(|r| r.0 + r.1));
    let mut lines = HashSet::new();
    mesh.edges = g.lines.iter().map(|e| [local(e[0]), local(e[1])]).filter(|e| lines.insert((e[0].min(e[1]), e[0].max(e[1])))).collect();
    crate::build::build_edges(&mut mesh);
    if ranges.is_empty() { mesh.face_offsets.clear(); mesh.face_offsets.push(0); }
    let nf = mesh.faces_len();
    if nf > 0 {
        mesh.set_attr("sharp_face", Domain::Face, AttrData::Bool(props.iter().map(|f| !f.smooth).collect()))?;
        if !g.materials.is_empty() { mesh.set_attr("material_index", Domain::Face, AttrData::Int(props.iter().map(|f| f.slot as i32).collect()))?; }
    }
    if corners.iter().any(|c| c[1] != u32::MAX) {
        mesh.set_uv("UVMap", corners.iter().map(|c| src.vt.get(c[1] as usize).map_or(Vec2::ZERO, |&t| Vec2::from_array(t))).collect())?;
    }
    if !src.vn.is_empty() && nf > 0 {
        crate::build::set_file_normals(&mut mesh, corners.iter().map(|c| src.vn.get(c[2] as usize).copied().unwrap_or(Vec3::ZERO)).collect())?;
    }
    if !src.colors.is_empty() && used.iter().any(|v| src.colors.contains_key(v)) {
        let lin = crate::image::srgb_to_linear;
        let colors = used.iter().map(|v| src.colors.get(v).map_or([0.0, 0.0, 0.0, 1.0], |c| [lin(c[0]), lin(c[1]), lin(c[2]), 1.0])).collect();
        mesh.set_attr("Color", Domain::Point, AttrData::Color(colors))?;
        mesh.active_color = Some("Color".into());
    }
    if !g.groups.is_empty() {
        mesh.vertex_groups = g.groups.clone();
        mesh.weights = vec![Default::default(); mesh.verts_len()];
        for (r, f) in ranges.iter().zip(&props) {
            if f.group == u32::MAX { continue; }
            for c in &corners[r.0 as usize..(r.0 + r.1) as usize] {
                let w = &mut mesh.weights[local(c[0]) as usize];
                if !w.iter().any(|x| x.0 as u32 == f.group) { w.push((f.group as u16, 1.0)); }
            }
        }
    }
    Ok(mesh)
}
