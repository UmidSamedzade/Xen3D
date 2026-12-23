//! OBJ and MTL writing.
use crate::{util, Axis};
use std::{collections::{HashMap, HashSet}, fmt::Write as _, path::{Path, PathBuf}};
use xen_core::{glam::Mat3, AttrData, DataRef, Document, Domain, EvalScene, Id, Image, Mat4, Material, Mesh, NodeTree, Object, ObjectData, PropBag, PropValue, Result, Vec3, XenError};

/// Fields as Blender's `wm.obj_export` operator, plus `decimals` and `one_object`.
#[derive(Clone, Debug)]
pub struct ObjExport {
    pub forward_axis: Axis, pub up_axis: Axis, pub global_scale: f32,
    /// Write the evaluated mesh; false: the mesh as stored.
    pub apply_modifiers: bool,
    pub export_uv: bool, pub export_normals: bool, pub export_colors: bool, pub export_materials: bool, pub export_pbr_extensions: bool,
    pub export_triangulated_mesh: bool, pub export_smooth_groups: bool, pub smooth_group_bitflags: bool,
    pub export_vertex_groups: bool, pub export_material_groups: bool, pub export_object_groups: bool,
    /// AUTO, ABSOLUTE, RELATIVE, STRIP or COPY, for texture paths in the MTL.
    pub path_mode: String,
    /// Digits after the point for positions and texture coordinates (normals get at most 4, as Blender). Blender writes 6.
    pub decimals: u8,
    /// Merge every exported object into one `o` block named after the file.
    pub one_object: bool,
}
impl Default for ObjExport {
    fn default() -> Self { Self { forward_axis: Axis::NegZ, up_axis: Axis::Y, global_scale: 1.0, apply_modifiers: true, export_uv: true, export_normals: true, export_colors: false, export_materials: true, export_pbr_extensions: false, export_triangulated_mesh: false, export_smooth_groups: false, smooth_group_bitflags: false, export_vertex_groups: false, export_material_groups: false, export_object_groups: false, path_mode: "AUTO".into(), decimals: 6, one_object: false } }
}
impl ObjExport {
    /// From "operators/wm.obj_export" properties.
    pub fn from_props(p: &PropBag) -> Result<Self> {
        Ok(Self { forward_axis: p.str("forward_axis").parse()?, up_axis: p.str("up_axis").parse()?, global_scale: p.f32("global_scale"), apply_modifiers: p.bool("apply_modifiers"), export_uv: p.bool("export_uv"), export_normals: p.bool("export_normals"), export_colors: p.bool("export_colors"), export_materials: p.bool("export_materials"), export_pbr_extensions: p.bool("export_pbr_extensions"), export_triangulated_mesh: p.bool("export_triangulated_mesh"), export_smooth_groups: p.bool("export_smooth_groups"), smooth_group_bitflags: p.bool("smooth_group_bitflags"), export_vertex_groups: p.bool("export_vertex_groups"), export_material_groups: p.bool("export_material_groups"), export_object_groups: p.bool("export_object_groups"), path_mode: p.str("path_mode").into(), decimals: 6, one_object: false })
    }
}

/// Values written once, referred to by 1-based number.
#[derive(Default)]
struct Pool { seen: HashMap<String, usize>, out: String }
impl Pool {
    fn add(&mut self, tag: &str, value: &str) -> usize {
        if let Some(&i) = self.seen.get(value) { return i; }
        let i = self.seen.len() + 1;
        self.seen.insert(value.to_string(), i);
        let _ = writeln!(self.out, "{tag} {value}");
        i
    }
}

fn number(s: &mut String, v: f32, decimals: usize) {
    let _ = write!(s, "{:.*}", decimals, if v == 0.0 { 0.0 } else { v });
}

/// Smooth groups: faces joined across edges that are not sharp share a number; flat faces get 0.
fn smooth_groups(m: &Mesh, bitflags: bool) -> Result<Vec<u32>> {
    let nf = m.faces_len();
    let flat = m.bools("sharp_face", Domain::Face);
    let sharp = m.bools("sharp_edge", Domain::Edge);
    let faces = m.corner_faces();
    let ec = m.edge_corners();
    let mut group = vec![0u32; nf];
    let mut count = 0;
    for f in 0..nf {
        if group[f] != 0 || flat.is_some_and(|s| s[f]) { continue; }
        count += 1;
        group[f] = count;
        let mut stack = vec![f];
        while let Some(f) = stack.pop() {
            for c in m.face(f) {
                let e = m.corner_edge[c] as usize;
                if sharp.is_some_and(|s| s[e]) || ec[e].1 != 2 { continue; }
                for &o in &ec[e].0 {
                    let g = faces[o as usize] as usize;
                    if group[g] == 0 && !flat.is_some_and(|s| s[g]) { group[g] = count; stack.push(g); }
                }
            }
        }
    }
    if !bitflags { return Ok(group); }
    // Bit flags: groups that touch at a vertex must not share a bit.
    let mut at_vert: Vec<Vec<u32>> = vec![vec![]; m.verts_len()];
    for f in 0..nf { if group[f] != 0 { for &v in m.face_verts(f) { if !at_vert[v as usize].contains(&group[f]) { at_vert[v as usize].push(group[f]); } } } }
    let mut near: Vec<HashSet<u32>> = vec![HashSet::new(); count as usize + 1];
    for v in &at_vert { for &a in v { for &b in v { if a != b { near[a as usize].insert(b); } } } }
    let mut bit = vec![0u32; count as usize + 1];
    for g in 1..=count as usize {
        let used = near[g].iter().fold(0u32, |a, &o| a | bit[o as usize]);
        if used == u32::MAX { return Err(XenError::invalid("more than 32 smooth groups meet; export without smooth_group_bitflags")); }
        bit[g] = 1 << used.trailing_ones();
    }
    Ok(group.into_iter().map(|g| bit[g as usize]).collect())
}

fn clean(name: &str) -> String { name.split_whitespace().collect::<Vec<_>>().join("_") }

/// Writes the listed objects (those of them that are meshes) as an OBJ, with an MTL beside it.
pub fn export(eval: &EvalScene, objects: &[Id<Object>], path: impl AsRef<Path>, opt: &ObjExport) -> Result<()> {
    let path = path.as_ref(); eval.sound(objects).map_err(|e| XenError::file(path, e))?;
    let axis: Mat3 = util::axis_matrix(opt.forward_axis, opt.up_axis)?.transpose();
    let doc = &*eval.doc;
    let decimals = opt.decimals.min(12) as usize;
    let mtl_path = path.with_extension("mtl");
    let mut head = String::from("# Xen3D\n");
    if opt.export_materials { let _ = writeln!(head, "mtllib {}", mtl_path.file_name().unwrap_or_default().to_string_lossy()); }
    let mut body = head;
    let mut materials: Vec<Id<Material>> = vec![];
    let (mut verts, mut vts, mut vns) = (0usize, Pool::default(), Pool::default());
    let mut current_material: Option<String> = None;
    let mut first = true;
    let mut smooth_base = 0;
    for &id in objects {
        let Some(inst) = eval.instances.iter().find(|i| i.object == id) else { continue };
        let object = doc.objects.get(id).ok_or_else(|| XenError::not_found("exported object"))?;
        let mesh: &Mesh = if opt.apply_modifiers { &inst.mesh } else { match object.data { ObjectData::Mesh(m) => doc.mesh(m).ok_or_else(|| XenError::not_found("mesh"))?, _ => &inst.mesh } };
        let matrix = Mat4::from_mat3(axis) * Mat4::from_scale(Vec3::splat(opt.global_scale)) * inst.matrix;
        let linear = Mat3::from_mat4(matrix);
        let normal_matrix = if linear.determinant().abs() > 1e-30 { linear.inverse().transpose() } else { linear };
        let mirrored = linear.determinant() < 0.0;
        let name = if opt.one_object { util::stem(path) } else { object.name.clone() };
        if first || !opt.one_object {
            let _ = writeln!(body, "o {}", clean(&name));
            current_material = None;
        }
        first = false;
        if opt.export_object_groups { let _ = writeln!(body, "g {}_{}", clean(&object.name), clean(&mesh.name)); }

        let colors: Option<Vec<[f32; 3]>> = if opt.export_colors { vertex_colors(mesh) } else { None };
        for (i, p) in mesh.positions.iter().enumerate() {
            let p = matrix.transform_point3(*p);
            body.push_str("v ");
            number(&mut body, p.x, decimals); body.push(' ');
            number(&mut body, p.y, decimals); body.push(' ');
            number(&mut body, p.z, decimals);
            if let Some(c) = &colors { for k in c[i] { body.push(' '); number(&mut body, crate::image::linear_to_srgb(k), 4); } }
            body.push('\n');
        }

        let uv = if opt.export_uv { mesh.active_uv_map() } else { None };
        let mut corner_vt = vec![0usize; mesh.corners_len()];
        if let Some(uv) = uv {
            let mut s = String::new();
            for (c, t) in uv.iter().enumerate() {
                s.clear();
                number(&mut s, t.x, decimals); s.push(' '); number(&mut s, t.y, decimals);
                corner_vt[c] = vts.add("vt", &s);
            }
            body.push_str(&vts.out); vts.out.clear();
        }
        let mut corner_vn = vec![0usize; mesh.corners_len()];
        if opt.export_normals && mesh.faces_len() > 0 {
            let normals = mesh.corner_normals();
            let d = decimals.min(4);
            let mut s = String::new();
            for (c, n) in normals.iter().enumerate() {
                let n = (normal_matrix * *n).normalize_or_zero() * if mirrored { -1.0 } else { 1.0 };
                s.clear();
                number(&mut s, n.x, d); s.push(' '); number(&mut s, n.y, d); s.push(' '); number(&mut s, n.z, d);
                corner_vn[c] = vns.add("vn", &s);
            }
            body.push_str(&vns.out); vns.out.clear();
        }

        let groups = if opt.export_smooth_groups { Some(smooth_groups(mesh, opt.smooth_group_bitflags)?) } else { None };
        let flat = mesh.bools("sharp_face", Domain::Face);
        let mut order: Vec<usize> = (0..mesh.faces_len()).collect();
        // Faces of one material together, as Blender writes them.
        order.sort_by_key(|&f| mesh.material_index(f));
        let mut smooth = None;
        let mut vgroup: Option<String> = None;
        let tris = if opt.export_triangulated_mesh { let mut t: Vec<Vec<[u32; 3]>> = vec![vec![]; mesh.faces_len()]; for x in mesh.loop_tris() { t[x.face as usize].push(x.corners); } t } else { vec![] };
        for f in order {
            if opt.export_vertex_groups && !mesh.weights.is_empty() {
                let mut total = vec![0.0f32; mesh.vertex_groups.len()];
                for &v in mesh.face_verts(f) { for &(g, w) in &mesh.weights[v as usize] { total[g as usize] += w; } }
                let best = total.iter().enumerate().filter(|x| *x.1 > 0.0).max_by(|a, b| a.1.total_cmp(b.1)).map(|x| clean(&mesh.vertex_groups[x.0]));
                let best = best.unwrap_or_else(|| "off".into());
                if vgroup.as_ref() != Some(&best) { let _ = writeln!(body, "g {best}"); vgroup = Some(best); }
            }
            let slot = mesh.material_index(f);
            let mat = inst.materials.get(slot).copied().flatten();
            if opt.export_materials {
                let mat_name = mat.and_then(|m| doc.materials.get(m)).map(|m| clean(&m.name));
                if mat_name != current_material {
                    if opt.export_material_groups && let Some(n) = &mat_name { let _ = writeln!(body, "g {}_{n}", clean(&object.name)); }
                    match &mat_name { Some(n) => { let _ = writeln!(body, "usemtl {n}"); } None => body.push_str("usemtl None\n") }
                    current_material = mat_name;
                }
                if let Some(m) = mat && !materials.contains(&m) { materials.push(m); }
            }
            let s = match &groups { Some(g) => if g[f] == 0 { 0 } else if opt.smooth_group_bitflags { g[f] } else { g[f] + smooth_base }, None => u32::from(!flat.is_some_and(|x| x[f])) };
            if smooth != Some(s) { let _ = writeln!(body, "s {s}"); smooth = Some(s); }
            let mut write_face = |corners: &[usize]| {
                body.push('f');
                for i in 0..corners.len() {
                    let c = corners[if mirrored && i > 0 { corners.len() - i } else { i }];
                    let _ = write!(body, " {}", verts + mesh.corner_vert[c] as usize + 1);
                    if corner_vt[c] > 0 || corner_vn[c] > 0 {
                        body.push('/');
                        if corner_vt[c] > 0 { let _ = write!(body, "{}", corner_vt[c]); }
                        if corner_vn[c] > 0 { let _ = write!(body, "/{}", corner_vn[c]); }
                    }
                }
                body.push('\n');
            };
            if opt.export_triangulated_mesh {
                for t in &tris[f] { write_face(&t.map(|c| c as usize)); }
            } else {
                write_face(&mesh.face(f).collect::<Vec<_>>());
            }
        }
        if let Some(g) = &groups && !opt.smooth_group_bitflags { smooth_base += g.iter().copied().max().unwrap_or(0); }
        let used: HashSet<u32> = mesh.corner_edge.iter().copied().collect();
        for (i, e) in mesh.edges.iter().enumerate() {
            if !used.contains(&(i as u32)) { let _ = writeln!(body, "l {} {}", verts + e[0] as usize + 1, verts + e[1] as usize + 1); }
        }
        verts += mesh.verts_len();
    }
    if opt.export_materials { write_mtl(doc, &materials, &mtl_path, opt)?; }
    util::write_atomic(path, body.as_bytes())
}

/// The active colour attribute as linear RGB a vertex (corner colours are averaged).
fn vertex_colors(m: &Mesh) -> Option<Vec<[f32; 3]>> {
    let a = m.attr(m.active_color.as_deref()?)?;
    let values: Vec<[f32; 3]> = match &a.data {
        AttrData::Color(v) => v.iter().map(|c| [c[0], c[1], c[2]]).collect(),
        AttrData::ByteColor(v) => v.iter().map(|c| [0, 1, 2].map(|k| crate::image::srgb_to_linear(c[k] as f32 / 255.0))).collect(),
        _ => return None,
    };
    match a.domain {
        Domain::Point => Some(values),
        Domain::Corner => {
            let mut sum = vec![[0.0f32; 4]; m.verts_len()];
            for (c, v) in values.iter().enumerate() { let s = &mut sum[m.corner_vert[c] as usize]; for k in 0..3 { s[k] += v[k]; } s[3] += 1.0; }
            Some(sum.into_iter().map(|s| { let n = s[3].max(1.0); [s[0] / n, s[1] / n, s[2] / n] }).collect())
        }
        _ => None,
    }
}

/// The image feeding a socket, looking back through the usual adapter nodes, with the mapping applied to it.
fn source_image<'a>(t: &'a NodeTree, node: &str, socket: &str) -> Option<(Id<Image>, Option<&'a xen_core::Node>)> {
    let index = t.nodes.get(node)?.input_index(socket)?;
    let mut link = t.source(node, index)?;
    for _ in 0..6 {
        let n = t.nodes.get(&link.from_node)?;
        if n.idname == "ShaderNodeTexImage" {
            let id = match n.props.values.get("image") { Some(PropValue::Ref(DataRef::Image(i))) => *i, _ => return None };
            let mapping = n.input_index("Vector").and_then(|i| t.source(&link.from_node, i)).and_then(|l| t.nodes.get(&l.from_node)).filter(|m| m.idname == "ShaderNodeMapping");
            return Some((id, mapping));
        }
        link = (0..n.inputs.len()).find_map(|i| t.source(&link.from_node, i))?;
    }
    None
}

fn texture_path(doc: &Document, id: Id<Image>, dir: &Path, mode: &str) -> Result<String> {
    let img = doc.images.get(id).ok_or_else(|| XenError::not_found("texture image"))?;
    let file: PathBuf = if img.filepath.is_empty() || img.packed.is_some() {
        // No file on disk: write one next to the MTL so the reference works.
        let name = if Path::new(&img.name).extension().is_some() { img.name.clone() } else { format!("{}.png", img.name) };
        let target = dir.join(&name);
        match &img.packed { Some(b) => util::write_atomic(&target, b)?, None => crate::image::save(img, &target, &Default::default())? }
        target
    } else { doc.abspath(&img.filepath) };
    let file_name = file.file_name().map(PathBuf::from).unwrap_or_default();
    let relative = || file.strip_prefix(dir).map(Path::to_path_buf).ok();
    let out = match mode {
        "STRIP" => file_name,
        "ABSOLUTE" => file.clone(),
        "COPY" => {
            let target = dir.join(&file_name);
            if target != file { std::fs::copy(&file, &target).map_err(|e| XenError::file(&file, e))?; }
            file_name
        }
        "AUTO" | "RELATIVE" => relative().unwrap_or_else(|| file.clone()),
        other => return Err(XenError::invalid(format!("path_mode '{other}' is not AUTO, ABSOLUTE, RELATIVE, STRIP or COPY"))),
    };
    Ok(out.to_string_lossy().replace('\\', "/"))
}

fn write_mtl(doc: &Document, materials: &[Id<Material>], path: &Path, opt: &ObjExport) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut s = String::from("# Xen3D\n");
    for &id in materials {
        let Some(m) = doc.materials.get(id) else { continue };
        let _ = writeln!(s, "\nnewmtl {}", clean(&m.name));
        let t = &m.tree;
        let bsdf = if m.use_nodes { t.nodes.iter().find(|n| n.1.idname == "ShaderNodeBsdfPrincipled") } else { None };
        let value = |key: &str| bsdf.and_then(|(_, n)| n.input(key)).map(|s| &s.default);
        let float = |key: &str, d: f32| value(key).and_then(|v| v.as_f64()).map_or(d, |v| v as f32);
        let color = |key: &str, d: [f32; 3]| value(key).and_then(|v| v.as_floats()).map_or(d, |v| [v[0] as f32, v[1] as f32, v[2] as f32]);
        let linked = |key: &str| bsdf.and_then(|(name, _)| source_image(t, name, key));
        let viewport: [f32; 4] = m.props.floats("diffuse_color");
        let base = if bsdf.is_some() { color("Base Color", [0.8; 3]) } else { [viewport[0], viewport[1], viewport[2]] };
        let roughness = if bsdf.is_some() { float("Roughness", 0.5) } else { m.props.f32("roughness") };
        let metallic = if bsdf.is_some() { float("Metallic", 0.0) } else { m.props.f32("metallic") };
        let alpha = float("Alpha", 1.0);
        let ior = float("IOR", 1.5);
        let specular = float("Specular IOR Level", 0.5);
        let e = color("Emission Color", [0.0; 3]);
        let strength = float("Emission Strength", 0.0);
        let metal = metallic > 0.0 || linked("Metallic").is_some();
        let _ = writeln!(s, "Ns {:.6}", (1.0 - roughness).powi(2) * 1000.0);
        if metal { let _ = writeln!(s, "Ka {metallic:.6} {metallic:.6} {metallic:.6}"); } else { s.push_str("Ka 1.000000 1.000000 1.000000\n"); }
        let _ = writeln!(s, "Kd {:.6} {:.6} {:.6}", base[0], base[1], base[2]);
        let _ = writeln!(s, "Ks {specular:.6} {specular:.6} {specular:.6}");
        let _ = writeln!(s, "Ke {:.6} {:.6} {:.6}", e[0] * strength, e[1] * strength, e[2] * strength);
        let _ = writeln!(s, "Ni {ior:.6}\nd {alpha:.6}\nillum {}", if metal { 3 } else { 2 });
        if opt.export_pbr_extensions {
            let _ = writeln!(s, "Pr {roughness:.6}\nPm {metallic:.6}\nPs {:.6}\nPc {:.6}\nPcr {:.6}\naniso {:.6}\nanisor {:.6}", float("Sheen Weight", 0.0), float("Coat Weight", 0.0) * 4.0, float("Coat Roughness", 0.03), float("Anisotropic", 0.0), float("Anisotropic Rotation", 0.0));
            let tr = float("Transmission Weight", 0.0);
            let _ = writeln!(s, "Tf {tr:.6} {tr:.6} {tr:.6}");
        }
        let mut maps = vec![("map_Kd", "Base Color"), ("map_Ks", "Specular IOR Level"), ("map_Ns", "Roughness"), ("map_d", "Alpha"), ("map_Ke", "Emission Color"), ("map_refl", "Metallic"), ("map_Bump", "Normal")];
        if opt.export_pbr_extensions { maps.extend([("map_Pr", "Roughness"), ("map_Pm", "Metallic"), ("map_Ps", "Sheen Weight")]); }
        for (key, socket) in maps {
            let Some((image, mapping)) = linked(socket) else { continue };
            s.push_str(key);
            if let Some(map) = mapping {
                for (flag, input, d) in [("-o", "Location", 0.0), ("-s", "Scale", 1.0)] {
                    if let Some(v) = map.input(input).and_then(|x| x.default.as_floats()) && v.iter().any(|&x| x != d) { let _ = write!(s, " {flag} {} {} {}", v[0], v[1], v[2]); }
                }
            }
            if socket == "Normal" {
                let strength = t.nodes.values().find(|n| n.idname == "ShaderNodeNormalMap").and_then(|n| n.input("Strength")).and_then(|x| x.default.as_f64()).unwrap_or(1.0);
                let _ = write!(s, " -bm {strength:.6}");
            }
            let _ = writeln!(s, " {}", texture_path(doc, image, dir, &opt.path_mode)?);
        }
    }
    util::write_atomic(path, s.as_bytes())
}
