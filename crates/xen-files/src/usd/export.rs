//! Scenes to USD as Blender 5.2.1 writes them: each object a transform with its data under it, materials as UsdPreviewSurface networks.
use super::*;
use crate::{look::{Input, Look, Tex, image_file}, walk::{Now, Walk, Wants, frames, unique, valid}};
use rayon::prelude::*;
use std::{collections::{HashMap, HashSet}, path::Path};
use xen_core::{glam::*, *};

/// Options by Blender's names.
#[derive(Clone, Debug, PartialEq)]
pub struct UsdExport {
    pub export_animation: bool, pub export_hair: bool, pub export_uvmaps: bool, pub rename_uvmaps: bool, pub export_mesh_colors: bool, pub export_normals: bool, pub export_materials: bool, pub export_subdivision: String, pub export_armatures: bool, pub only_deform_bones: bool, pub export_shapekeys: bool, pub use_instancing: bool, pub evaluation_mode: String,
    pub generate_preview_surface: bool, pub convert_orientation: bool, pub export_global_forward_selection: String, pub export_global_up_selection: String, pub export_textures_mode: String, pub overwrite_textures: bool, pub relative_paths: bool, pub xform_op_mode: String, pub root_prim_path: String, pub export_custom_properties: bool, pub custom_properties_namespace: String, pub author_blender_name: bool, pub convert_world_material: bool, pub allow_unicode: bool,
    pub export_meshes: bool, pub export_lights: bool, pub export_cameras: bool, pub export_curves: bool, pub export_points: bool, pub export_volumes: bool, pub triangulate_meshes: bool, pub quad_method: String, pub ngon_method: String, pub merge_parent_xform: bool, pub convert_scene_units: String, pub meters_per_unit: f64, pub accessibility_label: String, pub accessibility_description: String,
}
impl Default for UsdExport { fn default() -> Self { let s = String::from; Self {
    export_animation: false, export_hair: false, export_uvmaps: true, rename_uvmaps: true, export_mesh_colors: true, export_normals: true, export_materials: true, export_subdivision: s("BEST_MATCH"), export_armatures: true, only_deform_bones: false, export_shapekeys: true, use_instancing: false, evaluation_mode: s("RENDER"), generate_preview_surface: true, convert_orientation: false,
    export_global_forward_selection: s("NEGATIVE_Z"), export_global_up_selection: s("Y"), export_textures_mode: s("NEW"), overwrite_textures: false, relative_paths: true, xform_op_mode: s("TRS"), root_prim_path: s("/root"), export_custom_properties: true, custom_properties_namespace: s("userProperties"), author_blender_name: true, convert_world_material: true, allow_unicode: true,
    export_meshes: true, export_lights: true, export_cameras: true, export_curves: true, export_points: true, export_volumes: true, triangulate_meshes: false, quad_method: s("SHORTEST_DIAGONAL"), ngon_method: s("BEAUTY"), merge_parent_xform: false, convert_scene_units: s("METERS"), meters_per_unit: 1.0, accessibility_label: s(""), accessibility_description: s("") } } }

fn token(s: &str) -> Val { Val::Token(s.into()) }
fn f3(v: Vec3) -> Val { Val::tuple(&v.to_array()) }
fn points(v: &[Vec3]) -> Val { Val::vecs(3, bytemuck::cast_slice(v).to_vec()) }
fn matrix(m: &Mat4) -> [f64; 16] { m.as_dmat4().to_cols_array() }
fn extent(v: &[Vec3], r: f32) -> Prop { let (a, b) = v.par_iter().fold(|| (Vec3::MAX, Vec3::MIN), |x, p| (x.0.min(*p), x.1.max(*p))).reduce(|| (Vec3::MAX, Vec3::MIN), |x, y| (x.0.min(y.0), x.1.max(y.1))); let (a, b) = if v.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { (a - r, b + r) }; Prop::new("float3[]", points(&[a, b])) }
fn lin(c: u8) -> f32 { xen_io::image::srgb_to_linear(c as f32 / 255.0) }

struct Ex<'a> { doc: &'a Document, opt: &'a UsdExport, notes: Vec<String>, mats: IndexMap<Id<Material>, String>, pictures: IndexMap<Id<Image>, (String, Vec<u8>)>, volumes: Vec<(String, Vec<u8>)>, root: String, names: HashSet<String>, scale: f32, /// Meshes shown more than once, by place.
    often: HashSet<usize> }
impl Ex<'_> {
    fn name(&self, s: &str) -> String { valid(s, self.opt.allow_unicode) }
    fn note(&mut self, s: String) { if !self.notes.contains(&s) { self.notes.push(s); } }
    fn material(&mut self, id: Id<Material>) -> Option<String> { if let Some(n) = self.mats.get(&id) { return Some(format!("{}/_materials/{n}", self.root)); } let n = unique(self.name(&self.doc.materials.get(id)?.name), &mut self.names); let p = format!("{}/_materials/{n}", self.root); self.mats.insert(id, n); Some(p) }
    /// Blender's names and the user's own properties.
    fn custom(&self, p: &mut Prim, name: Option<(&str, &str)>, c: &CustomProps) {
        let space = &self.opt.custom_properties_namespace; let space = if space.is_empty() { String::new() } else { format!("{space}:") }; let own = |ty: &str, v: Val| Prop { custom: true, ..Prop::new(ty, v) };
        if self.opt.author_blender_name && let Some((k, n)) = name { p.set(&format!("{space}blender:{k}"), own("string", Val::Text(n.into()))); } if !self.opt.export_custom_properties { return; }
        for (k, v) in c {
            if k.starts_with("_xen") { continue; } let key = format!("{space}{}", k.split(':').map(|k| valid(k, self.opt.allow_unicode)).collect::<Vec<_>>().join(":"));
            let q = match v { PropValue::Int(i) => own("int", Val::Int(*i)), PropValue::Bool(b) => own("bool", Val::Bool(*b)), PropValue::Float(f) => own("double", Val::Num(*f)), PropValue::Str(s) if !s.starts_with('\u{1}') => own("string", Val::Text(s.clone())), PropValue::Floats(v) => match v.len() { n @ 2..=4 => own(&format!("double{n}"), Val::D(Arr { w: n, many: false, v: v.clone() })), _ => own("double[]", Val::D(Arr { w: 1, many: true, v: v.clone() })) }, _ => continue }; p.set(&key, q);
        }
    }
    fn place(&self, p: &mut Prim, m: &Mat4) {
        if m.abs_diff_eq(Mat4::IDENTITY, 0.0) { return; } let (s, q, t) = m.to_scale_rotation_translation(); let mut ops = vec!["xformOp:translate"]; let t = Prop::new("double3", Val::D(Arr { w: 3, many: false, v: t.to_array().map(|x| x as f64).to_vec() }));
        match self.opt.xform_op_mode.as_str() {
            "MAT" => { ops = vec!["xformOp:transform"]; p.set("xformOp:transform", Prop::new("matrix4d", Val::D(Arr { w: 16, many: false, v: matrix(m).to_vec() }))); }
            "TOS" => { p.set("xformOp:orient", Prop::new("quatf", Val::tuple(&[q.w, q.x, q.y, q.z]))); p.set("xformOp:scale", Prop::new("float3", f3(s))); p.set("xformOp:translate", t); ops.extend(["xformOp:orient", "xformOp:scale"]); }
            _ => { p.set("xformOp:rotateXYZ", Prop::new("float3", f3(RotationMode::Xyz.quat_euler(q).map(f32::to_degrees)))); p.set("xformOp:scale", Prop::new("float3", f3(s))); p.set("xformOp:translate", t); ops.extend(["xformOp:rotateXYZ", "xformOp:scale"]); }
        }
        p.set("xformOpOrder", Prop::uniform("token[]", Val::Tokens(ops.into_iter().map(String::from).collect())));
    }
    fn linear(p: &mut Prim) { p.api("ColorSpaceAPI"); p.set("colorSpace:name", Prop::uniform("token", token("lin_rec709_scene"))); }

    fn mesh(&mut self, m: &Mesh, slots: &[Option<Id<Material>>], smooth: bool, name: &str) -> Result<Prim> {
        let cut; let m = if self.opt.triangulate_meshes { let mut c = m.clone(); xen_mesh::ops::triangulate(&mut c, None, self.opt.quad_method.parse()?, self.opt.ngon_method.parse()?)?; cut = c; &cut } else { m };
        let mut p = Prim::new(&self.name(name), "Mesh"); let nf = m.faces_len(); let word = |s: &str| ("interpolation", token(s)); p.set("extent", extent(&m.positions, 0.0));
        p.set("faceVertexCounts", Prop::new("int[]", Val::indices(m.face_offsets.windows(2).map(|w| (w[1] - w[0]) as i32).collect()))); p.set("faceVertexIndices", Prop::new("int[]", Val::indices(m.corner_vert.iter().map(|v| *v as i32).collect()))); p.set("points", Prop::new("point3f[]", points(&m.positions)));
        p.set("subdivisionScheme", Prop::uniform("token", token(if smooth { "catmullClark" } else { "none" }))); if smooth { p.set("faceVaryingLinearInterpolation", Prop::new("token", token("boundaries"))); p.set("interpolateBoundary", Prop::new("token", token("edgeOnly"))); }
        let want = self.opt.export_normals && !smooth && nf > 0; let (normals, mut maps) = rayon::join(|| if want { m.corner_normals() } else { vec![] }, || m.uv_maps.par_iter().filter(|_| self.opt.export_uvmaps).filter_map(|n| match &m.attributes.get(n)?.data { AttrData::Float2(v) => Some((n.clone(), shared(v))), _ => None }).collect::<HashMap<_, _>>());
        if want { let (k, v) = word("faceVarying"); p.set("normals", Prop::new("normal3f[]", points(&normals)).with(k, v)); }
        if let Some(c) = m.floats("crease_edge", Domain::Edge) { let on: Vec<usize> = (0..c.len()).filter(|i| c[*i] > 0.0).collect(); if !on.is_empty() { p.set("creaseIndices", Prop::new("int[]", Val::indices(on.iter().flat_map(|e| m.edges[*e].map(|v| v as i32)).collect()))); p.set("creaseLengths", Prop::new("int[]", Val::indices(vec![2; on.len()]))); p.set("creaseSharpnesses", Prop::new("float[]", Val::vecs(1, on.iter().map(|e| 10.0 * c[*e] * c[*e]).collect()))); } }
        if let Some(c) = m.floats("crease_vert", Domain::Point) { let on: Vec<usize> = (0..c.len()).filter(|i| c[*i] > 0.0).collect(); if !on.is_empty() { p.set("cornerIndices", Prop::new("int[]", Val::indices(on.iter().map(|v| *v as i32).collect()))); p.set("cornerSharpnesses", Prop::new("float[]", Val::vecs(1, on.iter().map(|e| 10.0 * c[*e] * c[*e]).collect()))); } }
        for (n, a) in &m.attributes {
            if n.starts_with(['.', '_']) || matches!(n.as_str(), "material_index" | "sharp_face" | "sharp_edge" | "crease_edge" | "crease_vert" | "custom_normal" | "position" | "velocity" | "bevel_weight_edge" | "bevel_weight_vert" | "uv_seam" | "freestyle_edge" | "freestyle_face") || n.starts_with("skel:") { continue; }
            let uv = m.uv_maps.contains(n); if uv && !self.opt.export_uvmaps { continue; }
            let Some(over) = (match a.domain { Domain::Point => Some("vertex"), Domain::Face => Some("uniform"), Domain::Corner => Some("faceVarying"), Domain::Edge => None }) else { self.note(format!("attribute '{n}' of mesh '{name}' lies on edges, which USD has no place for")); continue };
            let (ty, v) = match &a.data {
                AttrData::Float2(v) => (if uv { "texCoord2f[]" } else { "float2[]" }, Val::vecs(2, bytemuck::cast_slice(v).to_vec())), AttrData::Float3(v) => ("float3[]", points(v)), AttrData::Float(v) => ("float[]", Val::vecs(1, v.clone())), AttrData::Int(v) => ("int[]", Val::indices(v.clone())), AttrData::Bool(v) => ("bool[]", Val::B(v.clone())), AttrData::Str(v) => ("string[]", Val::Texts(v.clone())), AttrData::Quat(v) => ("quatf[]", Val::vecs(4, v.concat())),
                AttrData::Color(_) | AttrData::ByteColor(_) if !self.opt.export_mesh_colors => continue, AttrData::Color(v) => ("color4f[]", Val::vecs(4, v.concat())), AttrData::ByteColor(v) => ("color4f[]", Val::vecs(4, v.par_iter().flat_map_iter(|c| [lin(c[0]), lin(c[1]), lin(c[2]), c[3] as f32 / 255.0]).collect())),
            };
            if ty.starts_with("color") { Self::linear(&mut p); }
            let key = format!("primvars:{}", if uv && self.opt.rename_uvmaps && m.uv_maps.get(m.active_render_uv) == Some(n) { "st".into() } else { self.name(n) }); let (k, w) = word(over);
            if uv && let Some((values, index)) = maps.remove(n) { p.set(&key, Prop::new(ty, Val::vecs(2, values)).with(k, w)); p.set(&format!("{key}:indices"), Prop::new("int[]", Val::indices(index))); } else { p.set(&key, Prop::new(ty, v).with(k, w)); }
        }
        if self.opt.export_materials && !slots.is_empty() && slots.iter().any(|s| s.is_some()) {
            let index = m.ints("material_index", Domain::Face); let last = slots.len() - 1; let mut faces: Vec<Vec<i32>> = vec![vec![]; slots.len()]; match index { Some(i) => for (f, s) in i.iter().enumerate() { faces[(*s).clamp(0, last as i32) as usize].push(f as i32); }, None => faces[0] = vec![] } let used = faces.iter().filter(|f| !f.is_empty()).count();
            let first = if used == 1 { faces.iter().position(|f| !f.is_empty()).unwrap_or(0) } else { 0 }; let path = |s: &mut Self, i: usize| slots[i].and_then(|x| s.material(x)); p.api("MaterialBindingAPI"); if let Some(x) = path(self, first) { p.set("material:binding", Prop::to("", x)); }
            if slots.iter().flatten().any(|i| self.doc.materials.get(*i).is_some_and(|m| !m.props.bool("use_backface_culling"))) { p.set("doubleSided", Prop::uniform("bool", Val::Bool(true))); }
            if used > 1 { p.set("subsetFamily:materialBind:familyType", Prop::uniform("token", token("nonOverlapping"))); let mut taken = HashSet::new();
                for (i, f) in faces.into_iter().enumerate() { if f.is_empty() { continue; } let Some(x) = path(self, i) else { continue }; let mut g = Prim::new(&unique(x.rsplit('/').next().unwrap_or("Material").into(), &mut taken), "GeomSubset"); g.api("MaterialBindingAPI"); g.set("elementType", Prop::uniform("token", token("face"))); g.set("familyName", Prop::uniform("token", token("materialBind"))); g.set("indices", Prop::new("int[]", Val::indices(f))); g.set("material:binding", Prop::to("", x)); p.kids.push(g); } }
        }
        Ok(p)
    }
    fn curves(&mut self, c: &Curve, name: &str) -> Vec<Prim> {
        let mut out = vec![]; let word = |s: &str| ("interpolation", token(s));
        for kind in ["BEZIER", "NURBS", "POLY"] {
            let l: Vec<&Spline> = c.splines.iter().filter(|s| match kind { "POLY" => !matches!(s.kind.as_str(), "BEZIER" | "NURBS"), k => s.kind == k }).collect(); if l.is_empty() { continue; }
            let mut p = Prim::new(&unique(self.name(name), &mut out.iter().map(|p: &Prim| p.name.clone()).collect()), if kind == "NURBS" { "NurbsCurves" } else { "BasisCurves" }); let (mut co, mut counts, mut width, mut tilt) = (vec![], vec![], vec![], vec![]); let cyclic = l.iter().any(|s| s.cyclic);
            for s in &l {
                let n = s.points.len(); let start = co.len();
                if kind == "BEZIER" { for (i, q) in s.points.iter().enumerate() { if i > 0 { co.push(q.handle_left); } co.push(q.co); if i + 1 < n || cyclic { co.push(q.handle_right); } } if cyclic && n > 0 { co.push(s.points[0].handle_left); } } else { co.extend(s.points.iter().map(|q| q.co)); }
                counts.push((co.len() - start) as i32); width.extend(s.points.iter().map(|q| q.radius * 2.0)); tilt.extend(s.points.iter().map(|q| q.tilt));
            }
            let (k, v) = word(if kind == "BEZIER" { "varying" } else { "vertex" }); p.set("extent", extent(&co, width.iter().copied().fold(0.0, f32::max) / 2.0)); p.set("points", Prop::new("point3f[]", points(&co))); p.set("curveVertexCounts", Prop::new("int[]", Val::indices(counts)));
            p.set("widths", Prop::new("float[]", Val::vecs(1, width)).with(k, v.clone())); p.set("primvars:tilt", Prop::new("float[]", Val::vecs(1, tilt)).with(k, v));
            if kind == "NURBS" { p.set("order", Prop::new("int[]", Val::indices(l.iter().map(|s| s.order as i32).collect()))); let mut knots: Vec<f64> = vec![]; for s in &l { knots.extend(knot(s)); } p.set("knots", Prop::new("double[]", Val::D(Arr { w: 1, many: true, v: knots }))); p.set("pointWeights", Prop::new("double[]", Val::D(Arr { w: 1, many: true, v: l.iter().flat_map(|s| s.points.iter().map(|p| p.w as f64)).collect() }))); }
            else { p.set("type", Prop::uniform("token", token(if kind == "BEZIER" { "cubic" } else { "linear" }))); if kind == "BEZIER" { p.set("basis", Prop::uniform("token", token("bezier"))); } p.set("wrap", Prop::uniform("token", token(if cyclic { "periodic" } else { "nonperiodic" }))); }
            self.bind(&mut p, c.materials.iter().flatten().next().copied()); out.push(p);
        }
        out
    }
    fn bind(&mut self, p: &mut Prim, m: Option<Id<Material>>) { if self.opt.export_materials && let Some(x) = m.and_then(|m| self.material(m)) { p.api("MaterialBindingAPI"); p.set("material:binding", Prop::to("", x)); } }
    fn hair(&mut self, s: &Strands, name: &str) -> Prim {
        let mut p = Prim::new(&self.name(name), "BasisCurves"); p.set("extent", extent(&s.points, s.radii.iter().copied().fold(0.0, f32::max))); p.set("points", Prop::new("point3f[]", points(&s.points))); p.set("curveVertexCounts", Prop::new("int[]", Val::indices(s.offsets.windows(2).map(|w| (w[1] - w[0]) as i32).collect())));
        p.set("basis", Prop::uniform("token", token("catmullRom"))); p.set("type", Prop::uniform("token", token("cubic"))); p.set("wrap", Prop::uniform("token", token("pinned"))); p.set("widths", Prop::new("float[]", Val::vecs(1, s.radii.iter().map(|r| r * 2.0).collect())).with("interpolation", token("vertex"))); self.bind(&mut p, s.material); p
    }
    fn cloud(&mut self, m: &Mesh, name: &str) -> Prim {
        let mut p = Prim::new(&self.name(name), "Points"); let r = m.floats("radius", Domain::Point); p.set("extent", extent(&m.positions, r.map_or(0.05, |r| r.iter().copied().fold(0.0, f32::max)))); p.set("points", Prop::new("point3f[]", points(&m.positions)));
        if let Some(r) = r { p.set("widths", Prop::new("float[]", Val::vecs(1, r.iter().map(|r| r * 2.0).collect()))); } self.bind(&mut p, m.materials.first().copied().flatten()); p
    }
    fn light(&mut self, l: &Light) -> Prim {
        let (q, pi) = (&l.props, std::f32::consts::PI); let mut p = Prim::new(&self.name(&l.name), match l.kind.as_str() { "SUN" => "DistantLight", "AREA" => if matches!(q.str("shape"), "DISK" | "ELLIPSE") { "DiskLight" } else { "RectLight" }, _ => "SphereLight" }); if l.kind == "SPOT" { p.api("ShapingAPI"); } Self::linear(&mut p); let f = |x: f32| Prop::new("float", Val::Num(x as f64));
        let e = q.f32("energy") * q.f32("exposure").exp2(); let c: [f32; 3] = q.floats("color"); p.set("inputs:color", Prop::new("color3f", Val::tuple(&c))); p.set("inputs:normalize", Prop::new("bool", Val::Bool(true))); p.set("inputs:intensity", f(if l.kind == "SUN" { e / 4.0 } else { e / pi }));
        match l.kind.as_str() {
            "SUN" => p.set("inputs:angle", f(q.f32("angle").to_degrees() / 2.0)),
            "AREA" => { let (a, b) = (q.f32("size"), if matches!(q.str("shape"), "RECTANGLE" | "ELLIPSE") { q.f32("size_y") } else { q.f32("size") }); if p.ty == "DiskLight" { p.set("inputs:radius", f((a + b) / 4.0)); } else { p.set("inputs:width", f(a)); p.set("inputs:height", f(b)); } p.set("extent", Prop::new("float3[]", points(&[vec3(-a / 2.0, -b / 2.0, 0.0), vec3(a / 2.0, b / 2.0, 0.0)]))); }
            k => { let r = q.f32("shadow_soft_size"); p.set("inputs:radius", f(r)); if r == 0.0 { p.set("treatAsPoint", Prop::new("bool", Val::Bool(true))); } p.set("extent", Prop::new("float3[]", points(&[Vec3::splat(-r), Vec3::splat(r)]))); if k == "SPOT" { p.set("inputs:shaping:cone:angle", f(q.f32("spot_size").to_degrees() / 2.0)); p.set("inputs:shaping:cone:softness", f(q.f32("spot_blend"))); } }
        }
        p
    }
    fn camera(&mut self, c: &Camera, aspect: f32) -> Option<Prim> {
        let q = &c.props; if q.str("type") != "PERSP" { self.note(format!("camera '{}' is not a perspective camera: only its place is written, as Blender does", c.name)); return None; }
        // Lengths of a lens are tenths of a scene unit.
        let s = 0.01 / self.scale; let (w, h) = (q.f32("sensor_width"), q.f32("sensor_height")); let (w, h) = match q.str("sensor_fit") { "VERTICAL" => (h * aspect, h), "HORIZONTAL" => (w, w / aspect), _ => if aspect >= 1.0 { (w, w / aspect) } else { (w * aspect, w) } }; let big = w.max(h); let f = |x: f32| Prop::new("float", Val::Num(x as f64)); let mut p = Prim::new(&self.name(&c.name), "Camera");
        p.set("projection", Prop::new("token", token("perspective"))); p.set("clippingRange", Prop::new("float2", Val::tuple(&[q.f32("clip_start"), q.f32("clip_end")]))); p.set("focalLength", f(q.f32("lens") * s)); p.set("horizontalAperture", f(w * s)); p.set("verticalAperture", f(h * s));
        if q.f32("shift_x") != 0.0 { p.set("horizontalApertureOffset", f(q.f32("shift_x") * big * s)); } if q.f32("shift_y") != 0.0 { p.set("verticalApertureOffset", f(q.f32("shift_y") * big * s)); } if c.dof.bool("use_dof") { p.set("focusDistance", f(c.dof.f32("focus_distance"))); p.set("fStop", f(c.dof.f32("aperture_fstop"))); } Some(p)
    }
    fn picture(&mut self, id: Id<Image>) -> Option<String> {
        if self.opt.export_textures_mode == "KEEP" && let Some(i) = self.doc.images.get(id).filter(|i| i.packed.is_none() && !i.filepath.is_empty()) { return Some(self.doc.abspath(&i.filepath).to_string_lossy().replace('\\', "/")); }
        if !self.pictures.contains_key(&id) { match image_file(self.doc, id) { Ok((n, b)) => { let mut taken: HashSet<String> = self.pictures.values().map(|x| x.0.clone()).collect(); let (s, e) = n.rsplit_once('.').unwrap_or((&n, "png")); let mut k = 0; let mut m = n.clone(); while !taken.insert(m.clone()) { k += 1; m = format!("{s}_{k:03}.{e}"); } self.pictures.insert(id, (m, b)); } Err(e) => { self.note(format!("a texture is not written: {e}")); return None; } } }
        self.pictures.get(&id).map(|x| format!("./textures/{}", x.0))
    }
    fn look(&mut self, m: &Material, name: &str) -> Prim {
        let mut p = Prim::new(name, "Material"); Self::linear(&mut p); self.custom(&mut p, Some(("data_name", &m.name)), &m.custom); if !self.opt.generate_preview_surface { return p; }
        let own; let l = match if m.use_nodes { Look::of(m) } else { None } { Some(l) => l, None => { if m.use_nodes { self.note(format!("material '{}' has no Principled BSDF: its viewport colours are written", m.name)); } own = Look::plain(m); own } };
        let base = format!("{}/_materials/{name}", self.root); let main = self.name(&l.node); p.set("outputs:surface", Prop::to("token", format!("{base}/{main}.outputs:surface"))); let mut kids: Vec<Prim> = vec![]; let mut s = Prim::new(&main, "Shader"); s.set("info:id", Prop::uniform("token", token("UsdPreviewSurface")));
        let mut one = |ex: &mut Self, s: &mut Prim, n: &str, i: &Input, factor: f32| { if let Some(o) = i.tex.as_ref().and_then(|t| ex.tex(&base, &mut kids, t)) { s.set(&format!("inputs:{n}"), Prop::to("float", o)); } else { s.set(&format!("inputs:{n}"), Prop::new("float", Val::Num((i.value[0] * factor) as f64))); } };
        for (n, i) in [("clearcoat", &l.coat), ("clearcoatRoughness", &l.coat_roughness), ("ior", &l.ior), ("metallic", &l.metallic), ("opacity", &l.alpha), ("roughness", &l.roughness), ("specular", &l.specular)] { one(self, &mut s, n, i, 1.0); }
        if m.props.str("surface_render_method") == "DITHERED" && l.alpha.tex.is_some() && m.props.values.contains_key("alpha_threshold") { s.set("inputs:opacityThreshold", Prop::new("float", Val::Num(m.props.f32("alpha_threshold") as f64))); }
        let mut color = |ex: &mut Self, s: &mut Prim, n: &str, ty: &str, i: &Input, f: f32| { if let Some(o) = i.tex.as_ref().and_then(|t| ex.tex(&base, &mut kids, t)) { s.set(n, Prop::to(ty, o)); } else { s.set(n, Prop::new(ty, Val::tuple(&[i.value[0] * f, i.value[1] * f, i.value[2] * f]))); } };
        color(self, &mut s, "inputs:diffuseColor", "color3f", &l.color, 1.0); if l.emission_strength > 0.0 && (l.emission.tex.is_some() || l.emission.value[..3] != [0.0; 3]) { color(self, &mut s, "inputs:emissiveColor", "color3f", &l.emission, l.emission_strength); }
        if let Some(o) = l.normal.as_ref().and_then(|t| self.tex(&base, &mut kids, t)) { s.set("inputs:normal", Prop::to("normal3f", o)); }
        s.props.sort_keys(); s.set("outputs:surface", Prop { ty: "token".into(), ..Default::default() }); p.kids.push(s); p.kids.extend(kids); p
    }
    /// The texture reader for a picture, made once, and the output a channel comes from.
    fn tex(&mut self, base: &str, kids: &mut Vec<Prim>, t: &Tex) -> Option<String> {
        let name = self.name(&t.node); let (out, ty) = match t.channel { 0 => ("rgb", "float3"), 1 => ("a", "float"), 2 => ("r", "float"), 3 => ("g", "float"), _ => ("b", "float") }; let end = format!("{base}/{name}.outputs:{out}"); let made = |ty: &str| Prop { ty: ty.into(), ..Default::default() };
        if let Some(k) = kids.iter_mut().find(|k| k.name == name) { k.props.entry(format!("outputs:{out}")).or_insert_with(|| made(ty)); return Some(end); }
        let file = self.picture(t.image)?; let space = self.doc.images.get(t.image).map_or("sRGB", |i| if i.colorspace == "sRGB" { "sRGB" } else { "raw" }); let mut p = Prim::new(&name, "Shader"); p.set("info:id", Prop::uniform("token", token("UsdUVTexture"))); p.set("inputs:file", Prop::new("asset", Val::Asset(file))); p.set("inputs:sourceColorSpace", Prop::new("token", token(space)));
        let wrap = match t.extension.as_str() { "EXTEND" => "clamp", "CLIP" => "black", "MIRROR" => "mirror", _ => "repeat" }; for k in ["inputs:wrapS", "inputs:wrapT"] { p.set(k, Prop::new("token", token(wrap))); } p.set(&format!("outputs:{out}"), made(ty));
        let st = self.name(&format!("uvmap_{}", t.uv.as_deref().unwrap_or("st"))); let reader = |to: &str| Prop::to("float2", format!("{base}/{to}.outputs:result"));
        if !kids.iter().any(|k| k.name == st) { let var = match &t.uv { Some(u) if !self.opt.rename_uvmaps || !self.first_uv(u) => self.name(u), _ => "st".into() }; let mut r = Prim::new(&st, "Shader"); r.set("info:id", Prop::uniform("token", token("UsdPrimvarReader_float2"))); r.set("inputs:varname", Prop::new("string", Val::Text(var))); r.set("outputs:result", made("float2")); kids.push(r); }
        if let Some((l, r, s, n)) = &t.map { let n = self.name(n); p.set("inputs:st", reader(&n)); if !kids.iter().any(|k| k.name == n) { let mut m = Prim::new(&n, "Shader"); m.set("info:id", Prop::uniform("token", token("UsdTransform2d"))); m.set("inputs:in", reader(&st)); m.set("inputs:rotation", Prop::new("float", Val::Num(r.to_degrees() as f64))); m.set("inputs:scale", Prop::new("float2", Val::tuple(s))); m.set("inputs:translation", Prop::new("float2", Val::tuple(l))); m.set("outputs:result", made("float2")); kids.push(m); } } else { p.set("inputs:st", reader(&st)); }
        kids.push(p); Some(end)
    }
    /// Whether every mesh that has a UV map of this name renders with it, so that it is called "st" in the file.
    fn first_uv(&self, u: &str) -> bool { self.doc.meshes.iter().filter(|m| m.1.uv_maps.iter().any(|x| x == u)).all(|m| m.1.uv_maps.get(m.1.active_render_uv).is_some_and(|x| x == u)) }
    fn dome(&mut self, w: &World) -> Option<Prim> {
        let t = &w.tree; let out = t.nodes.iter().find(|n| n.1.idname == "ShaderNodeOutputWorld")?.0; let i = t.nodes[out].input_index("Surface")?; let bg = &t.source(out, i)?.from_node; let n = &t.nodes[bg]; if n.idname != "ShaderNodeBackground" { return None; } let mut p = Prim::new("env_light", "DomeLight"); Self::linear(&mut p);
        let strength = n.input("Strength").and_then(|s| s.default.as_f64()).unwrap_or(1.0); p.set("inputs:intensity", Prop::new("float", Val::Num(strength))); let c = n.input_index("Color")?; let env = t.source(bg, c).map(|l| l.from_node.clone()).filter(|e| t.nodes[e].idname == "ShaderNodeTexEnvironment");
        match env { Some(e) => { let Some(PropValue::Ref(DataRef::Image(i))) = t.nodes[&e].props.values.get("image") else { return None }; let f = self.picture(*i)?; p.set("inputs:texture:file", Prop::new("asset", Val::Asset(f))); p.set("inputs:texture:format", Prop::new("token", token("latlong")));
                let mut turn = 0.0; if let Some(v) = t.nodes[&e].input_index("Vector") && let Some(l) = t.source(&e, v) && t.nodes[&l.from_node].idname == "ShaderNodeMapping" { turn = t.nodes[&l.from_node].input("Rotation").and_then(|s| s.default.as_floats().map(|f| f[2] as f32)).unwrap_or(0.0); }
                // A dome's pole is Y and its middle looks along Z; Blender's are Z and -X.
                self.place(&mut p, &(Mat4::from_rotation_z(-turn + std::f32::consts::FRAC_PI_2) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2))); }
            None => { let v = n.inputs[c].default.as_floats().map(|v| [v[0] as f32, v[1] as f32, v[2] as f32])?; p.set("inputs:color", Prop::new("color3f", Val::tuple(&v))); } } Some(p)
    }

    /// The whole tree at one frame.
    fn tree(&mut self, w: &Walk, now: &Now, aspect: f32, cache: &mut HashMap<(usize, bool), Prim>) -> Result<Vec<Prim>> {
        let mut once = HashSet::new(); self.often = now.eval.instances.iter().map(|x| std::sync::Arc::as_ptr(&x.mesh) as usize).filter(|p| !once.insert(*p)).collect();
        let mut path: HashMap<Id<Object>, String> = HashMap::new(); let mut kids_of: HashMap<Option<Id<Object>>, Vec<Id<Object>>> = HashMap::new(); for &id in &w.order { let p = w.skins.get(&id).copied().or(w.doc.objects.get(id).and_then(|o| o.parent)).filter(|p| now.world.contains_key(p)); kids_of.entry(p).or_default().push(id); }
        // Names first: skins and blend shapes point at each other.
        let mut stack: Vec<(Option<Id<Object>>, String)> = vec![(None, self.root.clone())]; while let Some((p, at)) = stack.pop() { let mut taken = HashSet::new(); if let Some(p) = p && let Some(n) = data_name(self.doc, p) { taken.insert(self.name(&n)); } else { taken.insert("_materials".into()); } for id in kids_of.get(&p).into_iter().flatten() { let n = unique(self.name(&self.doc.objects.get(*id).map(|o| o.name.clone()).unwrap_or_default()), &mut taken); let q = format!("{at}/{n}"); path.insert(*id, q.clone()); stack.push((Some(*id), q)); } }
        let mut roots = vec![]; for id in kids_of.get(&None).cloned().unwrap_or_default() { roots.push(self.object(w, now, id, None, aspect, &path, &kids_of, cache, 0)?); }
        let mut taken: HashSet<String> = roots.iter().map(|r| r.name.clone()).collect();
        for &i in &now.made { let x = &now.eval.instances[i]; if !w.order.contains(&x.object) || x.mesh.positions.is_empty() || w.bare.contains(&x.object) { continue; } let Some(o) = w.doc.objects.get(x.object) else { continue }; if !self.opt.export_meshes { continue; }
            let mut p = Prim::new(&unique(self.name(&format!("{}_0", o.name)), &mut taken), "Xform"); self.place(&mut p, &x.matrix); self.custom(&mut p, Some(("object_name", &o.name)), &CustomProps::new());
            if self.opt.use_instancing && let Some(q) = path.get(&x.object) && now.own.contains_key(&x.object) && !kids_of.contains_key(&Some(x.object)) { p.meta.insert("instanceable".into(), Val::Bool(true)); p.meta.insert("references".into(), Val::RefOp(ListOp { prepend: vec![Ref { asset: String::new(), path: q.clone(), offset: 0.0, scale: 1.0 }], ..Default::default() })); if !p.props.contains_key("xformOpOrder") { p.set("xformOpOrder", Prop::uniform("token[]", Val::Tokens(vec![]))); } }
            else { let n = data_name(self.doc, x.object).unwrap_or_else(|| "Mesh".into()); let m = self.kept(cache, &x.mesh, &x.materials, false, &n)?; p.kids.push(m); } roots.push(p); }
        Ok(roots)
    }
    fn kept(&mut self, cache: &mut HashMap<(usize, bool), Prim>, m: &std::sync::Arc<Mesh>, slots: &[Option<Id<Material>>], smooth: bool, name: &str) -> Result<Prim> { let k = (std::sync::Arc::as_ptr(m) as usize, smooth); if slots == m.materials && let Some(p) = cache.get(&k) { return Ok(p.clone()); } let mut p = self.mesh(m, slots, smooth, name)?; self.custom(&mut p, Some(("data_name", name)), &m.custom); if slots == m.materials && self.often.contains(&k.0) { cache.insert(k, p.clone()); } Ok(p) }
    #[allow(clippy::too_many_arguments)]
    fn object(&mut self, w: &Walk, now: &Now, id: Id<Object>, up: Option<Id<Object>>, aspect: f32, path: &HashMap<Id<Object>, String>, kids_of: &HashMap<Option<Id<Object>>, Vec<Id<Object>>>, cache: &mut HashMap<(usize, bool), Prim>, depth: u32) -> Result<Prim> {
        if depth > 400 { return Err(XenError::invalid("objects are nested too deeply")); }
        let o = w.doc.objects.get(id).ok_or_else(|| XenError::not_found("object"))?; let here = &path[&id]; let mut p = Prim::new(here.rsplit('/').next().unwrap_or("Object"), "Xform"); let world = now.world[&id]; let local = up.map_or(world, |u| now.world[&u].inverse() * world); self.place(&mut p, &local);
        let mut data: Vec<Prim> = vec![]; let inst = now.own.get(&id).map(|i| &now.eval.instances[*i]); let name = data_name(self.doc, id).unwrap_or_default();
        if !w.bare.contains(&id) {
            self.custom(&mut p, Some(("object_name", &o.name)), &o.custom);
            match o.data {
                ObjectData::Light(_) if self.opt.export_lights => if let Some(l) = now.eval.lights.iter().find(|l| l.object == id) { data.push(self.light(&l.light)); },
                ObjectData::Camera(c) if self.opt.export_cameras => { let c = now.eval.camera.as_ref().filter(|c| c.object == id).map(|c| c.camera.clone()).or_else(|| now.eval.doc.cameras.get(c).cloned()); if let Some(c) = c && let Some(q) = self.camera(&c, aspect) { data.push(q); } }
                ObjectData::Armature(a) if self.opt.export_armatures => { p.ty = "SkelRoot".into(); let k = w.skins.iter().filter(|s| *s.1 == id).map(|s| *s.0).collect::<Vec<_>>(); if let Some(q) = self.skeleton(w, now, id, a, &k)? { data.push(q); } }
                ObjectData::Curve(c) if inst.is_some_and(|i| i.strands.is_some()) => { let _ = c; if self.opt.export_hair && let Some(s) = inst.and_then(|i| i.strands.clone()) { data.push(self.hair(&s, &name)); } }
                ObjectData::Curve(c) if self.doc.curves.get(c).is_some_and(|c| c.kind == "CURVE") && o.modifiers.is_empty() => if self.opt.export_curves && let Some(c) = now.eval.doc.curves.get(c) { let c = c.clone(); data.extend(self.curves(&c, &name)); },
                ObjectData::Block(b) if self.doc.blocks.get(b).is_some_and(|b| matches!(b.data, BlockData::Points(_))) => if self.opt.export_points && let Some(m) = inst.and_then(|i| i.more.points.clone()).or_else(|| match self.doc.blocks.get(b).map(|b| &b.data) { Some(BlockData::Points(m)) => Some(m.clone()), _ => None }) { data.push(self.cloud(&m, &name)); },
                _ => {}
            }
            let stored = if let ObjectData::Block(b) = o.data && let Some(BlockData::Volume(v)) = self.doc.blocks.get(b).map(|b| &b.data) && !v.is_empty() { Some(std::sync::Arc::new(v.clone())) } else { None };
            if let Some(v) = inst.and_then(|i| i.more.volumes.clone()).or(stored) && self.opt.export_volumes { let q = self.volume(&v, &name, now.eval.frame)?; data.push(q); }
            let shaped = w.shaped.get(&id); let mesh = shaped.or(inst.map(|i| &i.mesh)).filter(|m| !m.positions.is_empty());
            if data.is_empty() && self.opt.export_meshes && matches!(o.data, ObjectData::Mesh(_) | ObjectData::Curve(_) | ObjectData::Block(_)) && let Some(m) = mesh {
                let slots: Vec<_> = inst.map(|i| i.materials.clone()).unwrap_or_else(|| m.materials.clone()); let mut q = self.kept(cache, m, &slots, w.smooth.contains(&id), &name)?; let mut skel = w.skins.get(&id).map(|a| (path[a].clone(), *a));
                if shaped.is_some() && let ObjectData::Mesh(mid) = o.data && let Some(k) = self.doc.mesh(mid).and_then(|m| m.shape_keys.clone()) {
                    let (names, shapes) = self.shapes(&k); let at = format!("{here}/{}", q.name); q.api("SkelBindingAPI"); q.set("skel:blendShapes", Prop::uniform("token[]", Val::Tokens(names.clone()))); q.set("skel:blendShapeTargets", Prop { rel: true, targets: Some(ListOp { explicit: Some(names.iter().map(|n| format!("{at}/{n}")).collect()), ..Default::default() }), ..Default::default() }); q.kids.extend(shapes);
                    // Weights live in an animation, and that hangs on a skeleton, which may be empty.
                    if skel.is_none() { p.ty = "SkelRoot".into(); let mut s = Prim::new("Skel", "Skeleton"); s.api("SkelBindingAPI"); s.set("joints", Prop::uniform("token[]", Val::Tokens(vec![]))); s.kids.push(self.anim("Anim", None, &names, weights(&now.eval.doc, mid, &k))); s.set("skel:animationSource", Prop::to("", format!("{here}/Skel/Anim"))); q.set("skel:skeleton", Prop::to("", format!("{here}/Skel"))); data.push(s); }
                }
                if let Some((at, a)) = skel.take() && let Some(ObjectData::Armature(arm)) = w.doc.objects.get(a).map(|o| o.data) && let Some(arm) = w.doc.armatures.get(arm) { q.api("SkelBindingAPI"); q.set("skel:skeleton", Prop::to("", format!("{at}/{}", self.name(&arm.name)))); let g = now.world[&a].inverse() * world; self.skin(&mut q, m, arm, &g); }
                data.push(q);
            }
        }
        if self.opt.merge_parent_xform && data.len() == 1 && !kids_of.contains_key(&Some(id)) && p.ty == "Xform" { let mut q = data.remove(0); q.name = p.name; for (k, v) in p.props { q.props.entry(k).or_insert(v); } return Ok(q); }
        p.kids.extend(data); for k in kids_of.get(&Some(id)).cloned().unwrap_or_default() { let q = self.object(w, now, k, Some(id), aspect, path, kids_of, cache, depth + 1)?; p.kids.push(q); } Ok(p)
    }
    fn shapes(&self, k: &ShapeKeys) -> (Vec<String>, Vec<Prim>) {
        let mut taken = HashSet::new(); let base = &k.keys[0].positions;
        k.keys.iter().skip(1).map(|s| { let rel = k.keys.get(s.relative_to).map_or(base, |r| &r.positions); let at: Vec<usize> = (0..base.len()).filter(|i| s.positions[*i] != rel[*i]).collect(); let n = unique(self.name(&s.name), &mut taken); let mut p = Prim::new(&n, "BlendShape"); p.set("offsets", Prop::uniform("vector3f[]", points(&at.iter().map(|i| s.positions[*i] - rel[*i]).collect::<Vec<_>>()))); p.set("pointIndices", Prop::uniform("int[]", Val::indices(at.iter().map(|i| *i as i32).collect()))); (n, p) }).unzip()
    }
    fn anim(&self, name: &str, rig: Option<(&[String], &[Mat4])>, names: &[String], weights: Vec<f32>) -> Prim {
        let mut p = Prim::new(name, "SkelAnimation"); if !names.is_empty() { p.set("blendShapes", Prop::uniform("token[]", Val::Tokens(names.to_vec()))); p.set("blendShapeWeights", Prop::new("float[]", Val::vecs(1, weights))); }
        if let Some((j, m)) = rig { let t: Vec<_> = m.iter().map(|m| m.to_scale_rotation_translation()).collect(); p.set("joints", Prop::uniform("token[]", Val::Tokens(j.to_vec()))); p.set("translations", Prop::new("float3[]", points(&t.iter().map(|x| x.2).collect::<Vec<_>>()))); p.set("rotations", Prop::new("quatf[]", Val::vecs(4, t.iter().flat_map(|x| [x.1.w, x.1.x, x.1.y, x.1.z]).collect()))); p.set("scales", Prop::new("half3[]", Val::vecs(3, t.iter().flat_map(|x| x.0.to_array()).collect()))); } p
    }
    /// Bones that are written, with their joint names and written parents.
    fn joints<'b>(&self, a: &'b Armature) -> Vec<(&'b Bone, String, Option<usize>)> {
        let mut o: Vec<(&Bone, String, Option<usize>)> = vec![]; let mut at: HashMap<&str, usize> = HashMap::new();
        for b in &a.bones { if self.opt.only_deform_bones && !b.use_deform { continue; } let mut p = b.parent.as_deref(); while let Some(n) = p { if at.contains_key(n) { break; } p = a.bone(n).and_then(|b| b.parent.as_deref()); } let p = p.map(|n| at[n]); let n = self.name(&b.name); at.insert(&b.name, o.len()); o.push((b, p.map_or(n.clone(), |p| format!("{}/{n}", o[p].1)), p)); } o
    }
    fn skeleton(&mut self, w: &Walk, now: &Now, id: Id<Object>, a: Id<Armature>, skins: &[Id<Object>]) -> Result<Option<Prim>> {
        let Some(arm) = w.doc.armatures.get(a) else { return Ok(None) }; let arm = arm.clone(); let j = self.joints(&arm); let mut p = Prim::new(&self.name(&arm.name), "Skeleton"); p.api("SkelBindingAPI"); let rest: Vec<Mat4> = j.iter().map(|b| xen_anim::bone_rest_matrix(b.0)).collect(); let near = |m: &[Mat4]| -> Vec<Mat4> { j.iter().enumerate().map(|(i, b)| b.2.map_or(m[i], |q| m[q].inverse() * m[i])).collect() }; let list = |m: &[Mat4]| Val::D(Arr { w: 16, many: true, v: m.iter().flat_map(matrix).collect() });
        let names: Vec<String> = j.iter().map(|b| b.1.clone()).collect(); p.set("bindTransforms", Prop::uniform("matrix4d[]", list(&rest))); p.set("joints", Prop::uniform("token[]", Val::Tokens(names.clone()))); p.set("primvars:blender:bone_lengths", Prop::new("float[]", Val::vecs(1, j.iter().map(|b| (b.0.tail - b.0.head).length()).collect())).with("interpolation", token("uniform"))); self.custom(&mut p, None, &arm.custom);
        let (mut shapes, mut values) = (vec![], vec![]); for s in skins { if w.shaped.contains_key(s) && let Some(ObjectData::Mesh(m)) = w.doc.objects.get(*s).map(|o| o.data) && let Some(k) = self.doc.mesh(m).and_then(|m| m.shape_keys.clone()) { let v = weights(&now.eval.doc, m, &k); for (n, v) in self.shapes(&k).0.into_iter().zip(v) { if !shapes.contains(&n) { shapes.push(n); values.push(v); } } } }
        let act = w.doc.objects.get(id).and_then(|o| o.anim.action).and_then(|a| w.doc.actions.get(a)).map_or("Anim".to_string(), |a| self.name(&a.name)); let pose: Vec<Mat4> = j.iter().zip(&rest).map(|(b, r)| now.poses.get(&id).and_then(|p| p.get(&b.0.name)).copied().unwrap_or(*r)).collect(); /* Without animation the rest pose is the pose shown, as in Blender. */ p.set("restTransforms", Prop::uniform("matrix4d[]", list(&near(if self.opt.export_animation { &rest } else { &pose })))); p.kids.push(self.anim(&act, Some((&names, &near(&pose))), &shapes, values)); p.set("skel:animationSource", Prop::to("", format!("{}/{}/{act}", self.path_of(w, id), p.name))); Ok(Some(p))
    }
    fn path_of(&self, w: &Walk, id: Id<Object>) -> String { let mut parts = vec![]; let mut at = Some(id); while let Some(i) = at { let Some(o) = w.doc.objects.get(i) else { break }; parts.push(self.name(&o.name)); at = o.parent.filter(|p| w.order.contains(p)); if parts.len() > 400 { break; } } parts.reverse(); format!("{}/{}", self.root, parts.join("/")) }
    fn skin(&self, q: &mut Prim, m: &Mesh, arm: &Armature, g: &Mat4) {
        let j = self.joints(arm); let of: Vec<Option<i32>> = m.vertex_groups.iter().map(|g| j.iter().position(|b| b.0.name == *g && b.0.use_deform).map(|i| i as i32)).collect(); let w: Vec<Vec<(i32, f32)>> = (0..m.positions.len()).into_par_iter().map(|v| { let mut l: Vec<(i32, f32)> = m.weights.get(v).into_iter().flatten().filter_map(|(g, w)| Some((of.get(*g as usize).copied().flatten()?, *w))).filter(|x| x.1 > 0.0).collect(); let s: f32 = l.iter().map(|x| x.1).sum(); if s > 0.0 { for x in &mut l { x.1 /= s; } } l }).collect();
        let n = w.iter().map(|l| l.len()).max().unwrap_or(0).max(1); let (mut a, mut b) = (Vec::with_capacity(w.len() * n), Vec::with_capacity(w.len() * n)); for l in &w { for i in 0..n { let x = l.get(i).copied().unwrap_or((0, 0.0)); a.push(x.0); b.push(x.1); } } let with = |p: Prop| p.with("elementSize", Val::Int(n as i64)).with("interpolation", token("vertex"));
        q.set("primvars:skel:jointIndices", with(Prop::new("int[]", Val::indices(a)))); q.set("primvars:skel:jointWeights", with(Prop::new("float[]", Val::vecs(1, b)))); q.set("primvars:skel:geomBindTransform", Prop::new("matrix4d", Val::D(Arr { w: 16, many: false, v: matrix(g).to_vec() })));
    }
    fn volume(&mut self, v: &[VolumeGrid], name: &str, frame: f32) -> Result<Prim> {
        let n = self.name(name); let file = format!("{n}_{:04}.vdb", frame.round() as i32); if !self.volumes.iter().any(|x| x.0 == file) { self.volumes.push((file.clone(), crate::vdb::write(&crate::vdb::from_grids(v), &Default::default())?)); } let mut p = Prim::new(&n, "Volume");
        for g in v { let k = self.name(&g.name); let at = format!("./volumes/{file}"); let mut f = Prim::new(&k, "OpenVDBAsset"); f.set("fieldName", Prop::new("token", token(&g.name))); f.set("filePath", Prop::new("asset", Val::Asset(at))); p.set(&format!("field:{k}"), Prop::to("", format!("{n}/{k}"))); p.kids.push(f); } Ok(p)
    }
}
fn weights(d: &Document, m: Id<std::sync::Arc<Mesh>>, k: &ShapeKeys) -> Vec<f32> { let v = d.shape_values(m).map(|v| v.values).unwrap_or_default(); k.keys.iter().enumerate().skip(1).map(|(i, k)| if k.mute { 0.0 } else { v.get(i).copied().unwrap_or(k.value) }).collect() }
pub(crate) fn data_name(d: &Document, id: Id<Object>) -> Option<String> { Some(match d.objects.get(id)?.data { ObjectData::Mesh(m) => d.mesh(m)?.name.clone(), ObjectData::Curve(c) => d.curves.get(c)?.name.clone(), ObjectData::Light(l) => d.lights.get(l)?.name.clone(), ObjectData::Camera(c) => d.cameras.get(c)?.name.clone(), ObjectData::Armature(a) => d.armatures.get(a)?.name.clone(), ObjectData::Block(b) => d.blocks.get(b)?.name.clone(), ObjectData::Empty => return None }) }
/// Values without repeats, and which each one is.
/// Each value once, in the order of first use. The corners are shared out by hash, so that every part finds its repeats alone.
pub(crate) fn shared(v: &[Vec2]) -> (Vec<f32>, Vec<i32>) {
    const PARTS: usize = 32; let hash: Vec<u32> = v.par_iter().map(|x| ((((x.x.to_bits() as u64) << 32 | x.y.to_bits() as u64) ^ (x.x.to_bits() as u64) << 13).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as u32).collect(); let same = |a: Vec2, b: Vec2| a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits();
    let part = |k: usize| -> Vec<(u32, u32)> {
        let of: Vec<u32> = hash.iter().enumerate().filter(|h| (*h.1 >> 27) as usize == k).map(|h| h.0 as u32).collect(); let size = (of.len() * 2).next_power_of_two().max(16); let mut table = vec![0u32; size];
        of.into_iter().map(|c| { let mut h = hash[c as usize] as usize & (size - 1); while table[h] > 0 && !same(v[table[h] as usize - 1], v[c as usize]) { h = (h + 1) & (size - 1); } if table[h] == 0 { table[h] = c + 1; } (c, table[h] - 1) }).collect()
    };
    let parts: Vec<Vec<(u32, u32)>> = (0..PARTS).into_par_iter().map(part).collect(); let mut first = vec![0u32; v.len()]; for (c, f) in parts.into_iter().flatten() { first[c as usize] = f; }
    let mut o = Vec::with_capacity(v.len()); let mut at = vec![0i32; v.len()]; for (c, f) in first.into_iter().enumerate() { at[c] = if f as usize == c { o.extend(v[c].to_array()); (o.len() / 2 - 1) as i32 } else { at[f as usize] }; } (o, at)
}
/// Blender's knots: clamped where the ends are, stepping by one between.
pub(crate) fn knot(s: &Spline) -> Vec<f64> {
    let (n, k) = (s.points.len(), s.order.max(2) as usize); let n = if s.cyclic { n + k - 1 } else { n }; let mut o = Vec::with_capacity(n + k); let mut x = 0.0; let step = if s.use_bezier { k - 1 } else { 1 };
    for i in 1..=n + k { o.push(x); if s.cyclic || !(s.use_endpoint || s.use_bezier) { x += 1.0; } else if i >= k && i < n + 1 { if (i - k).is_multiple_of(step) { x += 1.0; } } } o
}
/// Gives `to` the values of the same tree at another time, where they are others.
fn later(to: &mut Prim, from: Prim, was: f64, t: f64) {
    for (k, v) in from.props { if v.uniform { continue; } match to.props.get_mut(&k) { Some(p) => { let Some(x) = v.value else { continue }; if p.samples.is_empty() { if p.value.as_ref() == Some(&x) { continue; } if let Some(a) = p.value.take() { p.samples.push((was, a)); } } let last = p.samples.last().expect("just filled"); if last.1 == x { continue; } if last.0 < was { let hold = last.1.clone(); p.samples.push((was, hold)); } p.samples.push((t, x)); } None => { to.props.insert(k, Prop { value: None, samples: v.value.map(|x| (t, x)).into_iter().collect(), ..v }); } } }
    let mut by: HashMap<String, Prim> = from.kids.into_iter().map(|k| (k.name.clone(), k)).collect(); for k in &mut to.kids { if let Some(f) = by.remove(&k.name) { later(k, f, was, t); } }
}

/// Writes .usda, .usdc, .usd (binary) or .usdz by the name. `objects`: what is asked for; their parents come along. Returns what was left out.
pub fn export(doc: &Document, objects: &[Id<Object>], path: impl AsRef<Path>, opt: &UsdExport) -> Result<Vec<String>> {
    let path = path.as_ref(); let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default(); if !matches!(end.as_str(), "usda" | "usdc" | "usd" | "usdz") { return Err(XenError::file(path, "use a .usd, .usda, .usdc or .usdz ending")); }
    let root = format!("/{}", opt.root_prim_path.trim_matches('/').split('/').map(|p| valid(p, opt.allow_unicode)).collect::<Vec<_>>().join("/")); let mpu = match opt.convert_scene_units.as_str() { "KILOMETERS" => 1000.0, "CENTIMETERS" => 0.01, "MILLIMETERS" => 0.001, "INCHES" => 0.0254, "FEET" => 0.3048, "YARDS" => 0.9144, "CUSTOM" => opt.meters_per_unit, _ => 1.0 };
    let walk = Walk::new(doc, objects, &Wants { render: opt.evaluation_mode != "VIEWPORT", skins: opt.export_armatures, shapes: opt.export_shapekeys, subdivision: opt.export_subdivision.clone(), hidden: false })?; let times = frames(doc, opt.export_animation); let r = doc.scene.get("RenderSettings"); let aspect = r.f32("resolution_x") * r.f32("pixel_aspect_x").max(1e-6) / (r.f32("resolution_y") * r.f32("pixel_aspect_y")).max(1e-6);
    let mut ex = Ex { doc, opt, notes: vec![], mats: IndexMap::new(), pictures: IndexMap::new(), volumes: vec![], root: if root == "/" { String::new() } else { root.clone() }, names: HashSet::new(), scale: mpu as f32, often: HashSet::new() }; let mut top: Vec<Prim> = vec![]; let mut was = 0.0; let mut looks: IndexMap<String, Prim> = IndexMap::new();
    for (i, t) in times.iter().enumerate() {
        let now = walk.at(*t)?; let mut cache = HashMap::new(); let tree = ex.tree(&walk, &now, aspect, &mut cache)?; let t = *t as f64; let all = now.eval.doc.clone();
        for (id, n) in ex.mats.clone() { let Some(m) = all.materials.get(id) else { continue }; let p = ex.look(m, &n); match looks.get_mut(&n) { Some(q) => later(q, p, was, t), None => { looks.insert(n, p); } } }
        if i == 0 { top = tree; } else { let mut by: HashMap<String, Prim> = tree.into_iter().map(|p| (p.name.clone(), p)).collect(); for p in &mut top { if let Some(q) = by.remove(&p.name) { later(p, q, was, t); } } for (_, p) in by { top.push(p); } } was = t;
    }
    if !looks.is_empty() { let mut s = Prim::new("_materials", "Scope"); s.kids = looks.into_values().collect(); top.push(s); }
    if opt.convert_world_material && let Some(w) = doc.scene.world.and_then(|w| doc.worlds.get(w)) && let Some(p) = ex.dome(w) { top.push(p); }
    let mut layer = Layer::default(); let m = &mut layer.meta; if times.len() > 1 { m.insert("startTimeCode".into(), Val::Num(times[0] as f64)); m.insert("endTimeCode".into(), Val::Num(times[times.len() - 1] as f64)); m.insert("timeCodesPerSecond".into(), Val::Num(r.f32("fps") as f64 / r.f32("fps_base").max(1e-6) as f64)); }
    m.insert("documentation".into(), Val::Text("Xen3D".into())); m.insert("metersPerUnit".into(), Val::Num(mpu)); let up = if opt.convert_orientation { opt.export_global_up_selection.trim_start_matches("NEGATIVE_").to_string() } else { "Z".into() }; m.insert("upAxis".into(), token(if up == "Y" { "Y" } else { "Z" }));
    if root == "/" { layer.kids = top; } else {
        let mut parts: Vec<&str> = root[1..].split('/').collect(); m.insert("defaultPrim".into(), token(parts[0])); let last = parts.pop().expect("one at least"); let mut p = Prim::new(last, "Xform"); Ex::linear(&mut p);
        // Blender's sign that this prim only holds the others: its importer leaves it out.
        if parts.is_empty() { let one = |k: &str, t: &str, v: Val| Val::Dict([(k.to_string(), (t.to_string(), v))].into_iter().collect()); p.meta.insert("customData".into(), one("Blender", "dictionary", one("generated", "bool", Val::Bool(true)))); } if !opt.accessibility_label.is_empty() || !opt.accessibility_description.is_empty() { p.api("AccessibilityAPI:default"); for (k, v) in [("label", &opt.accessibility_label), ("description", &opt.accessibility_description)] { if !v.is_empty() { p.set(&format!("accessibility:default:{k}"), Prop::uniform("string", Val::Text(v.clone()))); } } }
        let mut turn = Mat4::IDENTITY; if opt.convert_orientation { let ax = |s: &str| -> Vec3 { let v = match s.trim_start_matches("NEGATIVE_") { "X" => Vec3::X, "Y" => Vec3::Y, _ => Vec3::Z }; if s.starts_with('N') { -v } else { v } }; let (f, u) = (ax(&opt.export_global_forward_selection), ax(&opt.export_global_up_selection)); if f.dot(u) != 0.0 { return Err(XenError::invalid("forward and up lie along the same axis")); } turn = Mat4::from_mat3(Mat3::from_cols(f.cross(u), f, u)); } ex.place(&mut p, &(turn * Mat4::from_scale(Vec3::splat(1.0 / mpu as f32))));
        p.kids = top; for n in parts.into_iter().rev() { let mut q = Prim::new(n, "Xform"); q.kids.push(p); p = q; } layer.kids = vec![p];
    }
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf(); let side: Vec<(String, Vec<u8>)> = ex.pictures.drain(..).map(|x| (format!("textures/{}", x.1.0), x.1.1)).chain(ex.volumes.drain(..).map(|x| (format!("volumes/{}", x.0), x.1))).collect(); let put = |p: &Path, d: &[u8]| -> Result<()> { if let Some(f) = p.parent() { std::fs::create_dir_all(f).map_err(|e| XenError::file(f, e))?; } crate::save(p, d) };
    let body = if end == "usda" { text::write(&layer).into_bytes() } else { binary::write(&layer) };
    if end == "usdz" { let mut files = vec![(format!("{}.usdc", path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "scene".into())), body)]; files.extend(side); put(path, &crate::zip::write(&files, 64)?)?; }
    else { for (n, b) in side { let p = dir.join(&n); if opt.overwrite_textures || n.starts_with("volumes") || !p.exists() { put(&p, &b)?; } else if std::fs::read(&p).is_ok_and(|o| o != b) { ex.notes.push(format!("{} is another picture already and was kept (overwrite_textures)", p.display())); } } put(path, &body)?; }
    Ok(ex.notes)
}
