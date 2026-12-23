//! Objects, meshes, skins, shape keys and materials as FBX records.
use super::writer::{CREATION_TIME, FILE_ID, Node, Value};
use super::{FbxExport, anim};
use crate::math;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use xen_core::glam::{DMat3, DMat4, DVec3};
use xen_core::*;

pub(super) fn name(n: &str, class: &str) -> Value { Value::Str(format!("{n}\u{0}\u{1}{class}")) }

/// The records being collected.
pub(super) struct Out {
    pub objects: Vec<Node>,
    pub connections: Vec<Node>,
    next: i64,
    pub kinds: std::collections::BTreeMap<&'static str, i32>,
}

impl Out {
    pub fn add(&mut self, kind: &'static str, label: &str, class: &str, sub: &str, body: Node) -> i64 {
        self.next += 1;
        let id = self.next;
        let mut n = Node::new(kind).with(id).with(name(label, class)).with(sub);
        n.children = body.children;
        self.objects.push(n);
        *self.kinds.entry(kind).or_default() += 1;
        id
    }
    pub fn link(&mut self, child: i64, parent: i64) { self.connections.push(Node::new("C").with("OO").with(child).with(parent)); }
    pub fn link_prop(&mut self, child: i64, parent: i64, prop: &str) { self.connections.push(Node::new("C").with("OP").with(child).with(parent).with(prop)); }
}

pub(super) fn p(name: &str, kind: &str, label: &str, flags: &str, values: impl IntoIterator<Item = Value>) -> Node {
    let mut n = Node::new("P").with(name).with(kind).with(label).with(flags);
    n.props.extend(values);
    n
}
pub(super) fn pv(name: &str, kind: &str, v: DVec3) -> Node { p(name, kind, "", "A", [v.x.into(), v.y.into(), v.z.into()]) }
fn pn(name: &str, v: f64) -> Node { p(name, "Number", "", "A", [v.into()]) }
fn pi(name: &str, v: i32) -> Node { p(name, "int", "Integer", "", [v.into()]) }

fn custom(props: &mut Node, c: &CustomProps) {
    for (k, v) in c {
        props.push(match v {
            PropValue::Bool(b) => p(k, "bool", "", "U", [(*b as i32).into()]),
            PropValue::Int(i) => p(k, "int", "Integer", "U", [(*i as i32).into()]),
            PropValue::Float(f) => p(k, "double", "Number", "U", [(*f).into()]),
            PropValue::Str(s) => p(k, "KString", "", "U", [s.as_str().into()]),
            PropValue::Floats(f) if f.len() == 3 => p(k, "Vector3D", "Vector", "U", f.iter().map(|&x| x.into())),
            _ => continue,
        });
    }
}

fn fix(data: ObjectData) -> DMat4 {
    match data {
        ObjectData::Camera(_) => DMat4::from_rotation_y(-std::f64::consts::FRAC_PI_2),
        ObjectData::Light(_) => DMat4::from_rotation_x(-std::f64::consts::FRAC_PI_2),
        _ => DMat4::IDENTITY,
    }
}

/// The object and bone a node hangs from. A mesh skinned by its own parent armature is written at the scene
/// root, as Blender does: importers place it from the bind pose.
fn hung_from<'a>(doc: &'a Document, o: &'a Object) -> (Option<Id<Object>>, Option<&'a str>) {
    let skinned = o.parent_bone.is_none() && o.modifiers.iter().any(|m| m.kind == "ARMATURE" && m.props.object("object") == o.parent);
    match o.parent.and_then(|p| doc.objects.get(p)) {
        Some(p) if skinned && matches!(p.data, ObjectData::Armature(_)) => (None, None),
        _ => (o.parent, o.parent_bone.as_deref()),
    }
}

/// What turns the document's matrices into node matrices.
pub(super) struct Space {
    pub ids: Vec<Id<Object>>,
    pub set: HashSet<Id<Object>>,
    pub global: DMat4,
    /// Blender's bone axes onto the exported node's: node = bone * correction^-1.
    pub bone: DMat4,
    /// `bake_space_transform`: mesh data carries the scene matrix, so mesh and empty nodes drop it.
    pub bake: bool,
}

/// Every exported node's world matrix at one moment, after animation, drivers and constraints.
pub(super) struct Sample {
    pub objects: HashMap<Id<Object>, DMat4>,
    /// Armature object and bone name.
    pub bones: HashMap<(Id<Object>, String), DMat4>,
    pub shapes: HashMap<Id<std::sync::Arc<Mesh>>, Vec<f32>>,
}

impl Space {
    pub fn rest(b: &Bone) -> DMat4 { math::bone_matrix(b.head.as_dvec3(), b.tail.as_dvec3(), b.roll as f64) }

    /// Matrices and shape values at `frame`. With `only`, just what that object's own node, its bones and its
    /// parent need, which is what one take keys; `meshes` are the datablocks whose shape values are wanted.
    pub fn sample(&self, doc: &Document, frame: f32, animate: bool, only: Option<Id<Object>>, meshes: &[Id<std::sync::Arc<Mesh>>]) -> Result<Sample> {
        let mut ev = xen_anim::Evaluator::new(doc, frame);
        ev = if animate { ev.fresh(true) } else { ev.without_animation() };
        let back = math::inverse(&self.bone);
        let mut out = Sample { objects: HashMap::new(), bones: HashMap::new(), shapes: HashMap::new() };
        // Which objects, and for each: every bone, or only the named one.
        let mut wanted: Vec<(Id<Object>, Option<&str>)> = vec![];
        match only {
            None => wanted.extend(self.ids.iter().map(|&id| (id, None))),
            Some(id) => {
                wanted.push((id, None));
                if let Some(o) = doc.objects.get(id) && let (Some(p), bone) = hung_from(doc, o) && self.set.contains(&p) { wanted.push((p, Some(bone.unwrap_or("")))); }
            }
        }
        for (id, one) in wanted {
            let data = doc.objects.get(id).map(|o| o.data).unwrap_or_default();
            let unbake = if self.bake && matches!(data, ObjectData::Mesh(_) | ObjectData::Empty) { math::inverse(&self.global) } else { DMat4::IDENTITY };
            let node = self.global * ev.world(id)? * math::inverse(&fix(data)) * unbake;
            if !node.is_finite() { return Err(XenError::invalid(format!("object '{}' has a transform that is not finite", doc.objects.get(id).map(|o| o.name.as_str()).unwrap_or("?")))); }
            out.objects.insert(id, node);
            if let ObjectData::Armature(a) = data && let Some(a) = doc.armatures.get(a) {
                for b in a.bones.iter().filter(|b| one.is_none_or(|n| n == b.name)) {
                    let i = ev.bone_index(id, &b.name)?;
                    out.bones.insert((id, b.name.clone()), node * ev.bone(id, i)? * back);
                }
            }
        }
        for &m in meshes {
            if animate { ev.settle(DataRef::Mesh(m))?; }
            if let Some(s) = ev.shapes(m) { out.shapes.insert(m, s.values.clone()); }
        }
        Ok(out)
    }

    /// The node an object hangs from: a bone, an object, or none (the scene).
    fn parent_node(&self, doc: &Document, s: &Sample, o: &Object) -> DMat4 {
        let (parent, bone) = hung_from(doc, o);
        let Some(p) = parent.filter(|p| self.set.contains(p)) else { return DMat4::IDENTITY };
        bone.and_then(|b| s.bones.get(&(p, b.to_string()))).or_else(|| s.objects.get(&p)).copied().unwrap_or(DMat4::IDENTITY)
    }
    pub fn local(&self, doc: &Document, s: &Sample, id: Id<Object>) -> DMat4 {
        let Some(o) = doc.objects.get(id) else { return DMat4::IDENTITY };
        math::inverse(&self.parent_node(doc, s, o)) * s.objects[&id]
    }
    pub fn bone_local(&self, s: &Sample, arm: Id<Object>, b: &Bone) -> DMat4 {
        let parent = b.parent.as_ref().and_then(|p| s.bones.get(&(arm, p.clone()))).unwrap_or_else(|| &s.objects[&arm]);
        math::inverse(parent) * s.bones[&(arm, b.name.clone())]
    }
}

/// Translation, XYZ Euler degrees and scale of a node matrix.
pub(super) fn trs_of(m: &DMat4, previous: Option<DVec3>) -> (DVec3, DVec3, DVec3) {
    let (t, r, s) = math::decompose(m);
    let r = DMat3::from_quat(math::quat_from(&r));
    let e = match previous {
        Some(prev) => math::euler_compatible(&r, RotationMode::Xyz, prev * (std::f64::consts::PI / 180.0)),
        None => math::euler(&r, RotationMode::Xyz),
    };
    (t, e * (180.0 / std::f64::consts::PI), s)
}

fn model(out: &mut Out, label: &str, sub: &str, m: &DMat4, extra: &CustomProps) -> i64 {
    let (t, r, s) = trs_of(m, None);
    let mut props = Node::new("Properties70")
        .child(pv("Lcl Translation", "Lcl Translation", t)).child(pv("Lcl Rotation", "Lcl Rotation", r)).child(pv("Lcl Scaling", "Lcl Scaling", s))
        .child(pi("DefaultAttributeIndex", 0)).child(p("InheritType", "enum", "", "", [1.into()]));
    custom(&mut props, extra);
    out.add("Model", label, "Model", sub, Node::new("").leaf("Version", 232).child(props).leaf("Shading", true).leaf("Culling", "CullingOff"))
}

fn pose_node(id: i64, m: &DMat4) -> Node {
    Node::new("PoseNode").leaf("Node", id).leaf("Matrix", m.to_cols_array().to_vec())
}

fn fps_of(doc: &Document) -> f64 {
    let r = doc.scene.get("RenderSettings");
    let (fps, base) = (r.i32("fps"), r.f32("fps_base"));
    let f = fps as f64 / if base > 0.0 { base as f64 } else { 1.0 };
    if f.is_finite() && f > 0.0 { f } else { 24.0 }
}

/// What modifiers may ask about the document while the exporter runs them itself.
struct Ctx<'a> { doc: &'a Document, own: DMat4 }

impl xen_modify::ModCtx for Ctx<'_> {
    fn object_mesh(&self, id: Id<Object>) -> Result<(std::sync::Arc<Mesh>, Mat4)> {
        let o = self.doc.objects.get(id).ok_or_else(|| XenError::not_found("an object a modifier refers to"))?;
        let ObjectData::Mesh(m) = o.data else { return Err(XenError::invalid(format!("object '{}' used by a modifier has no mesh", o.name))) };
        let mesh = self.doc.mesh(m).cloned().ok_or_else(|| XenError::not_found(format!("mesh of '{}'", o.name)))?;
        Ok((mesh, (math::inverse(&self.own) * xen_anim::Evaluator::new(self.doc, self.doc.scene.frame).without_animation().world(id)?).as_mat4()))
    }
    // Blender exports the viewport's evaluation, so viewport levels.
    fn render(&self) -> bool { false }
    fn object_matrix(&self, id: Id<Object>) -> Mat4 { xen_anim::Evaluator::new(self.doc, self.doc.scene.frame).without_animation().world(id).map(|m| m.as_mat4()).unwrap_or(Mat4::IDENTITY) }
    fn document(&self) -> Option<&Document> { Some(self.doc) }
    fn own_matrix(&self) -> Mat4 { self.own.as_mat4() }
}

/// The subdivision surface `use_subsurf` leaves to the game engine: the last enabled modifier other than the armature.
fn kept_subsurf<'a>(o: &'a Object, opt: &FbxExport) -> Option<&'a Modifier> {
    o.modifiers.iter().rfind(|m| m.show_render && m.kind != "ARMATURE").filter(|m| opt.use_subsurf && m.kind == "SUBSURF")
}

/// The mesh to write, before skinning, and whether objects sharing the datablock share the result.
fn mesh_for(doc: &Document, eval: &EvalScene, id: Id<Object>, o: &Object, mid: Id<std::sync::Arc<Mesh>>, space: &Space, opt: &FbxExport) -> Result<(std::sync::Arc<Mesh>, bool)> {
    let base = doc.mesh(mid).cloned().ok_or_else(|| XenError::not_found(format!("mesh of object '{}'", o.name)))?;
    base.validate()?;
    let skip = kept_subsurf(o, opt).map(|m| m.name.as_str());
    let stack: Vec<&Modifier> = o.modifiers.iter().filter(|m| m.kind != "ARMATURE" && m.show_render && Some(m.name.as_str()) != skip).collect();
    // Blender does not apply modifiers to meshes with shape keys.
    let (mut mesh, shared) = if !opt.use_mesh_modifiers || base.shape_keys.is_some() || stack.is_empty() {
        (base, true)
    } else if skip.is_none() && !o.modifiers.iter().any(|m| m.kind == "ARMATURE") && let Some(i) = eval.instances.iter().find(|i| i.object == id) {
        (i.mesh.clone(), false)
    } else {
        // The evaluated scene would already be posed: run the other modifiers on the rest mesh.
        let ctx = Ctx { doc, own: xen_anim::Evaluator::new(doc, doc.scene.frame).without_animation().world(id)? };
        let mut m = base.as_ref().clone();
        for modifier in stack { m = xen_modify::apply(&m, modifier, &ctx)?; }
        (std::sync::Arc::new(m), false)
    };
    if space.bake { std::sync::Arc::make_mut(&mut mesh).transform(&space.global.as_mat4()); }
    Ok((mesh, shared))
}

fn srgb(c: f32) -> f64 { let c = c.clamp(0.0, 1.0) as f64; if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }
fn linear(c: f64) -> f64 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }

/// Direct values and the index of each corner into them.
fn indexed<const N: usize>(values: impl Iterator<Item = [f64; N]>) -> (Vec<f64>, Vec<i32>) {
    let mut seen: HashMap<[u64; N], i32> = HashMap::new();
    let (mut direct, mut index) = (vec![], vec![]);
    for v in values {
        let next = seen.len() as i32;
        let i = *seen.entry(v.map(f64::to_bits)).or_insert_with(|| { direct.extend(v); next });
        index.push(i);
    }
    (direct, index)
}

fn layer_element(kind: &'static str, index: i32, label: &str, mapping: &str, reference: &str) -> Node {
    Node::new(kind).with(index).leaf("Version", 101).leaf("Name", label).leaf("MappingInformationType", mapping).leaf("ReferenceInformationType", reference)
}

fn geometry(out: &mut Out, m: &Mesh, subsurf: Option<&Modifier>, opt: &FbxExport) -> Result<i64> {
    let tris = opt.use_triangles.then(|| m.loop_tris());
    // Corners and faces as written.
    let (corners, ends, face_of): (Vec<usize>, Vec<usize>, Vec<usize>) = match &tris {
        Some(t) => (t.iter().flat_map(|t| t.corners.map(|c| c as usize)).collect(), (0..t.len()).map(|i| i * 3 + 2).collect(), t.iter().map(|t| t.face as usize).collect()),
        None => ((0..m.corners_len()).collect(), (0..m.faces_len()).map(|f| m.face(f).end - 1).collect(), (0..m.faces_len()).collect()),
    };
    let mut body = Node::new("");
    let custom_props = opt.use_custom_props && !m.custom.is_empty();
    if custom_props { let mut pr = Node::new("Properties70"); custom(&mut pr, &m.custom); body.push(pr); }
    body.push(Node::new("GeometryVersion").with(124));
    body.push(Node::new("Vertices").with(m.positions.iter().flat_map(|p| p.to_array()).map(|x| x as f64).collect::<Vec<f64>>()));
    let mut index: Vec<i32> = corners.iter().map(|&c| m.corner_vert[c] as i32).collect();
    for &e in &ends { index[e] = !index[e]; }
    // Each edge is named by one polygon corner that starts it.
    let mut edges: Vec<i32> = vec![];
    let mut edge_ids: Vec<usize> = vec![];
    if tris.is_none() {
        let mut first = vec![usize::MAX; m.edges_len()];
        for (c, &e) in m.corner_edge.iter().enumerate() { if first[e as usize] == usize::MAX { first[e as usize] = c; } }
        for (e, &c) in first.iter().enumerate() { if c != usize::MAX { edges.push(c as i32); edge_ids.push(e); } }
    }
    body.push(Node::new("PolygonVertexIndex").with(index));
    if !edges.is_empty() { body.push(Node::new("Edges").with(edges)); }

    let mut layers: Vec<Vec<(&str, i32)>> = vec![vec![]];
    let add = |layers: &mut Vec<Vec<(&'static str, i32)>>, kind: &'static str, i: usize| {
        while layers.len() <= i { layers.push(vec![]); }
        layers[i].push((kind, i as i32));
    };
    let normals = m.corner_normals();
    body.push(layer_element("LayerElementNormal", 0, "", "ByPolygonVertex", "Direct").leaf("Normals", corners.iter().flat_map(|&c| normals[c].to_array()).map(|x| x as f64).collect::<Vec<f64>>()));
    add(&mut layers, "LayerElementNormal", 0);
    if opt.mesh_smooth_type == "FACE" {
        let sharp = m.bools("sharp_face", Domain::Face);
        body.push(layer_element("LayerElementSmoothing", 0, "", "ByPolygon", "Direct").leaf("Smoothing", face_of.iter().map(|&f| !sharp.is_some_and(|s| s[f]) as i32).collect::<Vec<i32>>()));
        add(&mut layers, "LayerElementSmoothing", 0);
    } else if opt.mesh_smooth_type == "EDGE" && !edge_ids.is_empty() {
        let sharp = m.bools("sharp_edge", Domain::Edge);
        body.push(layer_element("LayerElementSmoothing", 0, "", "ByEdge", "Direct").leaf("Smoothing", edge_ids.iter().map(|&e| !sharp.is_some_and(|s| s[e]) as i32).collect::<Vec<i32>>()));
        add(&mut layers, "LayerElementSmoothing", 0);
    }
    if opt.colors_type != "NONE" {
        let colors = m.attributes.iter().filter_map(|(n, a)| {
            let to_srgb = opt.colors_type == "SRGB";
            let n_elems = a.data.len();
            let get = |i: usize| -> Option<[f64; 4]> {
                match &a.data {
                    AttrData::ByteColor(v) => { let c = v.get(i)?.map(|x| x as f64 / 255.0); Some(if to_srgb { c } else { [linear(c[0]), linear(c[1]), linear(c[2]), c[3]] }) }
                    AttrData::Color(v) => { let c = *v.get(i)?; Some(if to_srgb { [srgb(c[0]), srgb(c[1]), srgb(c[2]), c[3] as f64] } else { c.map(|x| x as f64) }) }
                    _ => None,
                }
            };
            if n_elems == 0 || get(0).is_none() || !matches!(a.domain, Domain::Corner | Domain::Point) { return None; }
            let values: Vec<[f64; 4]> = corners.iter().map(|&c| get(if a.domain == Domain::Point { m.corner_vert[c] as usize } else { c }).unwrap_or([0.0; 4])).collect();
            Some((n, values))
        });
        for (i, (label, values)) in colors.enumerate() {
            let (direct, idx) = indexed(values.into_iter());
            body.push(layer_element("LayerElementColor", i as i32, label, "ByPolygonVertex", "IndexToDirect").leaf("Colors", direct).leaf("ColorIndex", idx));
            add(&mut layers, "LayerElementColor", i);
        }
    }
    for (i, label) in m.uv_maps.iter().enumerate() {
        let Some(uv) = m.uv(label) else { continue };
        let (direct, idx) = indexed(corners.iter().map(|&c| [uv[c].x as f64, uv[c].y as f64]));
        body.push(layer_element("LayerElementUV", i as i32, label, "ByPolygonVertex", "IndexToDirect").leaf("UV", direct).leaf("UVIndex", idx));
        add(&mut layers, "LayerElementUV", i);
    }
    if opt.use_tspace {
        for (i, label) in m.uv_maps.iter().enumerate() {
            let tangents = xen_mesh::tangent::mikktspace(m, label)?;
            let direction = |c: usize| Vec3::new(tangents[c][0], tangents[c][1], tangents[c][2]);
            let flat = |v: &mut dyn Iterator<Item = Vec3>| v.flat_map(|v| v.to_array()).map(|x| x as f64).collect::<Vec<f64>>();
            let binormals = flat(&mut corners.iter().map(|&c| normals[c].cross(direction(c)) * tangents[c][3]));
            body.push(layer_element("LayerElementBinormal", i as i32, label, "ByPolygonVertex", "Direct").leaf("Binormals", binormals));
            add(&mut layers, "LayerElementBinormal", i);
            body.push(layer_element("LayerElementTangent", i as i32, label, "ByPolygonVertex", "Direct").leaf("Tangents", flat(&mut corners.iter().map(|&c| direction(c)))));
            add(&mut layers, "LayerElementTangent", i);
        }
    }
    if !m.materials.is_empty() && m.faces_len() > 0 {
        let data: Vec<i32> = face_of.iter().map(|&f| m.material_index(f).min(m.materials.len() - 1) as i32).collect();
        let same = data.iter().all(|&x| x == data[0]);
        body.push(layer_element("LayerElementMaterial", 0, "", if same { "AllSame" } else { "ByPolygon" }, "IndexToDirect").leaf("Materials", if same { vec![data[0]] } else { data }));
        add(&mut layers, "LayerElementMaterial", 0);
    }
    for (i, l) in layers.iter().enumerate() {
        let mut layer = Node::new("Layer").with(i as i32).leaf("Version", 100);
        for &(kind, typed) in l { layer.push(Node::new("LayerElement").leaf("Type", kind).leaf("TypedIndex", typed)); }
        body.push(layer);
    }
    if let Some(s) = subsurf {
        body.push(Node::new("Smoothness").with(2));
        body.push(Node::new("BoundaryRule").with(2));
        body.push(Node::new("PreviewDivisionLevels").with(s.props.i32("levels")));
        body.push(Node::new("RenderDivisionLevels").with(s.props.i32("render_levels")));
    }
    Ok(out.add("Geometry", &m.name, "Geometry", "Mesh", body))
}

fn shape_keys(out: &mut Out, m: &Mesh, geometry: i64) -> HashMap<String, i64> {
    let mut channels = HashMap::new();
    let Some(keys) = m.shape_keys.as_ref().filter(|k| k.keys.len() > 1) else { return channels };
    let deformer = out.add("Deformer", &m.name, "Deformer", "BlendShape", Node::new("").leaf("Version", 100));
    out.link(deformer, geometry);
    for key in keys.keys.iter().skip(1) {
        let basis = keys.keys.get(key.relative_to).unwrap_or(&keys.keys[0]);
        let group = m.vertex_groups.iter().position(|g| !key.vertex_group.is_empty() && *g == key.vertex_group);
        let (mut index, mut offsets, mut full) = (vec![], vec![], vec![]);
        for (v, (a, b)) in key.positions.iter().zip(&basis.positions).enumerate() {
            let d = *a - *b;
            let weight = match group { Some(g) => m.weights.get(v).and_then(|w| w.iter().find(|x| x.0 as usize == g)).map(|x| x.1 as f64).unwrap_or(0.0), None => 1.0 };
            if d.length_squared() > 1e-14 && weight > 0.0 { index.push(v as i32); offsets.extend([d.x as f64, d.y as f64, d.z as f64]); full.push(weight * 100.0); }
        }
        let zeros = vec![0.0f64; offsets.len()];
        let shape = out.add("Geometry", &key.name, "Geometry", "Shape", Node::new("").leaf("Version", 100).leaf("Indexes", index).leaf("Vertices", offsets).leaf("Normals", zeros));
        let value = key.value as f64 * 100.0;
        let channel = out.add("Deformer", &key.name, "SubDeformer", "BlendShapeChannel", Node::new("").leaf("Version", 100).leaf("DeformPercent", value).leaf("FullWeights", full)
            .child(Node::new("Properties70").child(pn("DeformPercent", value))));
        out.link(channel, deformer);
        out.link(shape, channel);
        channels.insert(key.name.clone(), channel);
    }
    channels
}

struct Images<'a> { opt: &'a FbxExport, dir: std::path::PathBuf, made: HashMap<Id<Image>, i64>, notes: Vec<String>, error: Option<XenError>, taken: HashSet<String> }

impl Images<'_> {
    fn texture(&mut self, out: &mut Out, doc: &Document, id: Id<Image>) -> Option<i64> {
        if let Some(&t) = self.made.get(&id) { return Some(t); }
        let img = doc.images.get(id)?;
        let abs = doc.abspath(&img.filepath);
        let file = abs.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| format!("{}.png", img.name));
        // Without a file ending readers do not know the bytes: pictures that exist only as pixels are PNG.
        let source = abs.clone(); let bytes = || img.packed.as_ref().map(|b| b.as_ref().clone()).or_else(|| if img.filepath.is_empty() { None } else { std::fs::read(&source).ok() }).or_else(|| xen_io::image::encode(img, "PNG", &Default::default()).ok());
        let copy = self.opt.path_mode == "COPY"; let there = !img.filepath.is_empty() && abs.is_file();
        let (abs, file) = if copy && !self.opt.embed_textures {
            // Beside the .fbx, each under a name of its own.
            let (stem, ext) = file.rsplit_once('.').map_or((file.clone(), "png".to_string()), |(a, b)| (a.to_string(), b.to_string())); let mut name = file.clone(); let mut n = 1; while !self.taken.insert(name.to_lowercase()) { name = format!("{stem}_{n}.{ext}"); n += 1; }
            let to = self.dir.join(&name); let same = there && abs.canonicalize().ok().zip(to.canonicalize().ok()).is_some_and(|(a, b)| a == b);
            if !same { match bytes() { Some(b) => if let Err(e) = std::fs::write(&to, b) { self.error = Some(XenError::file(&to, e)); }, None => self.notes.push(format!("picture '{}' is missing and was not copied: {}", img.name, abs.display())) } }
            (to, name)
        } else { (abs, file) };
        let absolute = abs.display().to_string().replace('\\', "/");
        let relative = abs.strip_prefix(&self.dir).map(|r| r.display().to_string().replace('\\', "/")).unwrap_or_else(|_| absolute.clone());
        let (absolute, relative) = match self.opt.path_mode.as_str() { "STRIP" | "COPY" => (file.clone(), file.clone()), "ABSOLUTE" => (absolute.clone(), absolute), _ => (absolute, relative) };
        let mut video = Node::new("").leaf("Type", "Clip").child(Node::new("Properties70").child(p("Path", "KString", "XRefUrl", "", [absolute.as_str().into()])))
            .leaf("UseMipMap", 0).leaf("Filename", absolute.as_str()).leaf("RelativeFilename", relative.as_str());
        if self.opt.embed_textures {
            let b = if copy || there || img.packed.is_some() { bytes() } else { None }; if b.is_none() { self.notes.push(format!("picture '{}' was not embedded: there is no file {}", img.name, abs.display())); }
            if let Some(b) = b { video.push(Node::new("Content").with(Value::Bytes(b))); }
        }
        else if !copy && !there { self.notes.push(format!("picture '{}' is not in a file that the .fbx could name ({}); path_mode='COPY' writes it beside the .fbx, with embed_textures=True into it", img.name, if img.filepath.is_empty() { "it exists only in memory".into() } else { format!("no {}", abs.display()) })); }
        let v = out.add("Video", &img.name, "Video", "Clip", video);
        let body = Node::new("").leaf("Type", "TextureVideoClip").leaf("Version", 202).leaf("TextureName", name(&img.name, "Texture")).leaf("Media", name(&img.name, "Video"))
            .leaf("FileName", absolute.as_str()).leaf("RelativeFilename", relative.as_str());
        let t = out.add("Texture", &img.name, "Texture", "", body);
        out.link(v, t);
        self.made.insert(id, t);
        Some(t)
    }
}

fn material(out: &mut Out, doc: &Document, id: Id<Material>, images: &mut Images) -> Option<i64> {
    let m = doc.materials.get(id)?;
    let bsdf = if m.use_nodes { m.tree.nodes.iter().find(|n| n.1.idname == "ShaderNodeBsdfPrincipled") } else { None };
    let floats = |key: &str, default: [f64; 3]| bsdf.and_then(|(_, n)| n.input(key)).and_then(|s| s.default.as_floats()).filter(|f| f.len() >= 3).map(|f| [f[0], f[1], f[2]]).unwrap_or(default);
    let number = |key: &str, default: f64| bsdf.and_then(|(_, n)| n.input(key)).and_then(|s| s.default.as_f64()).unwrap_or(default);
    let fallback = m.props.floats::<4>("diffuse_color");
    let base = floats("Base Color", [fallback[0] as f64, fallback[1] as f64, fallback[2] as f64]);
    let rough = number("Roughness", m.props.f32("roughness") as f64);
    let metal = number("Metallic", m.props.f32("metallic") as f64);
    let alpha = number("Alpha", 1.0);
    let v = |c: [f64; 3]| DVec3::from_array(c);
    let mut props = Node::new("Properties70")
        .child(pv("DiffuseColor", "Color", v(base))).child(pv("EmissiveColor", "Color", v(floats("Emission Color", [0.0; 3])))).child(pn("EmissiveFactor", number("Emission Strength", 0.0)))
        .child(pv("AmbientColor", "Color", DVec3::splat(0.05))).child(pn("AmbientFactor", 0.0)).child(pn("TransparencyFactor", 1.0 - alpha)).child(pn("Opacity", alpha))
        .child(pn("SpecularFactor", number("Specular IOR Level", 0.5) / 2.0)).child(pn("Shininess", ((1.0 - rough) * 10.0).powi(2))).child(pn("ShininessExponent", ((1.0 - rough) * 10.0).powi(2)))
        .child(pn("ReflectionFactor", metal));
    // The normal map's strength travels as BumpFactor; without a map it is zero, as Blender writes it.
    let strength = bsdf.and_then(|(n, node)| node.input_index("Normal").and_then(|i| m.tree.source(n, i)))
        .and_then(|l| m.tree.nodes.get(&l.from_node)).filter(|n| n.idname == "ShaderNodeNormalMap")
        .and_then(|n| n.input("Strength")).and_then(|s| s.default.as_f64()).unwrap_or(0.0);
    props.push(pn("BumpFactor", strength));
    custom(&mut props, if images.opt.use_custom_props { &m.custom } else { const EMPTY: &CustomProps = &CustomProps::new(); EMPTY });
    let mid = out.add("Material", &m.name, "Material", "", Node::new("").leaf("Version", 102).leaf("ShadingModel", "Phong").leaf("MultiLayer", 0).child(props));
    let mut lost = vec![];
    if let Some((bsdf_name, node)) = bsdf {
        for (input, prop) in [("Base Color", "DiffuseColor"), ("Normal", "NormalMap"), ("Roughness", "ShininessExponent"), ("Metallic", "ReflectionFactor"), ("Alpha", "TransparencyFactor"), ("Emission Color", "EmissiveColor")] {
            let Some(mut link) = node.input_index(input).and_then(|i| m.tree.source(bsdf_name, i)) else { continue };
            let mut from = m.tree.nodes.get(&link.from_node);
            if from.is_some_and(|n| n.idname == "ShaderNodeNormalMap") {
                let Some(l) = from.and_then(|n| n.input_index("Color")).and_then(|i| m.tree.source(&link.from_node, i)) else { continue };
                link = l;
                from = m.tree.nodes.get(&link.from_node);
            }
            if from.is_some_and(|n| !matches!(n.idname.as_str(), "ShaderNodeTexImage" | "ShaderNodeVertexColor" | "ShaderNodeAttribute")) { lost.push(format!("{input} (from {})", from.map_or("", |n| n.idname.strip_prefix("ShaderNode").unwrap_or(&n.idname)))); }
            let Some(PropValue::Ref(DataRef::Image(img))) = from.filter(|n| n.idname == "ShaderNodeTexImage").and_then(|n| n.props.get("image")) else { continue };
            if let Some(t) = images.texture(out, doc, *img) { out.link_prop(t, mid, prop); }
        }
    }
    for key in ["Transmission Weight", "Coat Weight", "Sheen Weight"] { if number(key, 0.0) > 0.0 { lost.push(key.into()); } }
    if !lost.is_empty() { images.notes.push(format!("material '{}': FBX cannot hold {}; pictures linked straight to the shader arrive, .glb holds more", m.name, lost.join(", "))); }
    Some(mid)
}

pub(super) fn build(doc: &Document, eval: &EvalScene, objects: &[Id<Object>], path: &Path, opt: &FbxExport) -> Result<(Vec<Node>, Vec<String>)> {
    let chosen: Vec<Id<Object>> = if objects.is_empty() { doc.scene_objects().into_iter().map(|x| x.0).collect() } else { objects.to_vec() };
    let wanted = |o: &Object| opt.object_types.iter().any(|t| t == match o.data { ObjectData::Empty => "EMPTY", ObjectData::Mesh(_) => "MESH", ObjectData::Armature(_) => "ARMATURE", ObjectData::Light(_) => "LIGHT", ObjectData::Camera(_) => "CAMERA", ObjectData::Curve(_) | ObjectData::Block(_) => "OTHER" });
    let mut ids = vec![];
    for id in chosen {
        let o = doc.objects.get(id).ok_or_else(|| XenError::not_found("an object given to FBX export"))?;
        if let ObjectData::Curve(_) = o.data && wanted(o) { return Err(XenError::unsupported(format!("FBX export of the curve object '{}'; convert it to a mesh first", o.name))); }
        if wanted(o) && !ids.contains(&id) { ids.push(id); }
    }

    // Units and axes: the inverse of what the importer does.
    let unit = if opt.apply_unit_scale { 100.0 } else { 1.0 } * opt.global_scale as f64;
    let (object_scale, unit_factor) = match opt.apply_scale_options.as_str() {
        "FBX_SCALE_ALL" => (1.0, unit),
        "FBX_SCALE_UNITS" => (opt.global_scale as f64, unit / opt.global_scale as f64),
        "FBX_SCALE_CUSTOM" => (unit / opt.global_scale as f64, opt.global_scale as f64),
        _ => (unit, 1.0),
    };
    let forward = math::axis(&opt.axis_forward).unwrap_or(DVec3::NEG_Z);
    let up = math::axis(&opt.axis_up).unwrap_or(DVec3::Y);
    let turn = if opt.use_space_transform { math::inverse(&math::to_blender_axes(forward, up)) } else { DMat4::IDENTITY };
    let primary = math::axis(&opt.primary_bone_axis).unwrap_or(DVec3::Y);
    let secondary = math::axis(&opt.secondary_bone_axis).unwrap_or(DVec3::X);
    let space = Space { ids: ids.clone(), set: ids.iter().copied().collect(), global: DMat4::from_scale(DVec3::splat(object_scale)) * turn, bone: DMat4::from_mat3(DMat3::from_cols(secondary, primary, secondary.cross(primary))), bake: opt.bake_space_transform };
    let now = space.sample(doc, doc.scene.frame, false, None, &[])?;

    let mut out = Out { objects: vec![], connections: vec![], next: 1_000_000, kinds: Default::default() };
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut images = Images { opt, dir, made: HashMap::new(), notes: vec![], error: None, taken: HashSet::new() };
    let mut materials: HashMap<Id<Material>, i64> = HashMap::new();
    #[allow(clippy::type_complexity)]
    let mut geometries: HashMap<(Id<std::sync::Arc<Mesh>>, Option<Id<Object>>), (i64, HashMap<String, i64>)> = HashMap::new();
    let mut models: HashMap<Id<Object>, i64> = HashMap::new();
    let mut bone_models: HashMap<(Id<Object>, String), i64> = HashMap::new();
    let mut channels: HashMap<Id<Object>, HashMap<String, i64>> = HashMap::new();
    // The geometry and mesh each object was written with, for its skin.
    let mut written: HashMap<Id<Object>, (i64, std::sync::Arc<Mesh>)> = HashMap::new();

    for &id in &ids {
        let Some(o) = doc.objects.get(id) else { continue };
        let empty = CustomProps::new();
        let extra = if opt.use_custom_props { &o.custom } else { &empty };
        let m = space.local(doc, &now, id);
        let sub = match o.data { ObjectData::Mesh(_) => "Mesh", ObjectData::Light(_) => "Light", ObjectData::Camera(_) => "Camera", _ => "Null" };
        let model_id = model(&mut out, &o.name, sub, &m, extra);
        models.insert(id, model_id);
        match o.data {
            ObjectData::Mesh(mid) => {
                let (mesh, shared) = mesh_for(doc, eval, id, o, mid, &space, opt)?;
                let subsurf = kept_subsurf(o, opt);
                let key = (mid, (!shared || subsurf.is_some()).then_some(id));
                let (g, c) = match geometries.entry(key) {
                    std::collections::hash_map::Entry::Occupied(e) => e.get().clone(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        let g = geometry(&mut out, &mesh, subsurf, opt)?;
                        let c = shape_keys(&mut out, &mesh, g);
                        e.insert((g, c)).clone()
                    }
                };
                written.insert(id, (g, mesh.clone()));
                out.link(g, model_id);
                channels.insert(id, c);
                for (slot, _) in mesh.materials.iter().enumerate() {
                    let found = doc.slot_material(o, &mesh, slot);
                    let material_id = match found {
                        Some(mat) => match materials.get(&mat) {
                            Some(&x) => Some(x),
                            None => { let x = material(&mut out, doc, mat, &mut images); if let Some(x) = x { materials.insert(mat, x); } x }
                        },
                        None => None,
                    };
                    // Slots must stay in place, so an empty one gets a plain material.
                    let material_id = material_id.unwrap_or_else(|| out.add("Material", "None", "Material", "", Node::new("").leaf("Version", 102).leaf("ShadingModel", "Phong")));
                    out.link(material_id, model_id);
                }
            }
            ObjectData::Light(l) => {
                let l = doc.lights.get(l).ok_or_else(|| XenError::not_found(format!("light of '{}'", o.name)))?;
                let c = l.props.floats::<3>("color");
                let kind = match l.kind.as_str() { "SUN" => 1, "SPOT" => 2, "AREA" => 3, _ => 0 };
                let mut props = Node::new("Properties70").child(p("LightType", "enum", "", "", [kind.into()])).child(pv("Color", "Color", DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64)))
                    .child(pn("Intensity", l.props.f32("energy") as f64 * 100.0)).child(p("CastShadows", "bool", "", "", [(l.props.bool("use_shadow") as i32).into()]));
                if l.kind == "SPOT" {
                    let outer = (l.props.f32("spot_size") as f64).to_degrees();
                    props.push(pn("OuterAngle", outer));
                    props.push(pn("InnerAngle", outer * (1.0 - l.props.f32("spot_blend") as f64)));
                }
                let a = out.add("NodeAttribute", &l.name, "NodeAttribute", "Light", Node::new("").leaf("GeometryVersion", 124).child(props));
                out.link(a, model_id);
            }
            ObjectData::Camera(c) => {
                let c = doc.cameras.get(c).ok_or_else(|| XenError::not_found(format!("camera of '{}'", o.name)))?;
                let inch = 25.4;
                let f = |k: &str| c.props.f32(k) as f64;
                let props = Node::new("Properties70").child(pn("FocalLength", f("lens"))).child(pn("FilmWidth", f("sensor_width") / inch)).child(pn("FilmHeight", f("sensor_height") / inch))
                    .child(pn("NearPlane", f("clip_start") * unit)).child(pn("FarPlane", f("clip_end") * unit)).child(pn("OrthoZoom", f("ortho_scale")))
                    .child(p("CameraProjectionType", "enum", "", "", [((c.props.str("type") == "ORTHO") as i32).into()]));
                let a = out.add("NodeAttribute", &c.name, "NodeAttribute", "Camera", Node::new("").leaf("TypeFlags", "Camera").leaf("GeometryVersion", 124).child(props));
                out.link(a, model_id);
            }
            ObjectData::Armature(a) => {
                let a = doc.armatures.get(a).ok_or_else(|| XenError::not_found(format!("armature of '{}'", o.name)))?;
                let attr = out.add("NodeAttribute", &o.name, "NodeAttribute", "Null", Node::new("").leaf("TypeFlags", "Null"));
                out.link(attr, model_id);
                let parents: HashSet<&str> = a.bones.iter().filter_map(|b| b.parent.as_deref()).collect();
                let skip = |b: &Bone| opt.use_armature_deform_only && !b.use_deform && !parents.contains(b.name.as_str());
                for b in &a.bones {
                    if skip(b) { continue; }
                    let empty = CustomProps::new();
                    let extra = if opt.use_custom_props { &b.custom } else { &empty };
                    let bone_id = model(&mut out, &b.name, "LimbNode", &space.bone_local(&now, id, b), extra);
                    let size = (b.tail - b.head).length() as f64;
                    let attr = out.add("NodeAttribute", &b.name, "NodeAttribute", "LimbNode", Node::new("").leaf("TypeFlags", "Skeleton").child(Node::new("Properties70").child(pn("Size", size))));
                    out.link(attr, bone_id);
                    bone_models.insert((id, b.name.clone()), bone_id);
                    let parent = b.parent.as_ref().and_then(|p| bone_models.get(&(id, p.clone()))).copied().unwrap_or(model_id);
                    out.link(bone_id, parent);
                    if opt.add_leaf_bones && !parents.contains(b.name.as_str()) {
                        // An extra bone at the tail records the leaf's length.
                        let tip = space.bone * DMat4::from_translation(DVec3::new(0.0, size, 0.0)) * math::inverse(&space.bone);
                        let label = format!("{}_end", b.name);
                        let end = model(&mut out, &label, "LimbNode", &tip, &CustomProps::new());
                        let attr = out.add("NodeAttribute", &label, "NodeAttribute", "LimbNode", Node::new("").leaf("TypeFlags", "Skeleton"));
                        out.link(attr, end);
                        out.link(end, bone_id);
                    }
                }
            }
            _ => {}
        }
    }
    // Parents, after every model exists.
    for &id in &ids {
        let Some(o) = doc.objects.get(id) else { continue };
        let Some(&me) = models.get(&id) else { continue };
        let (hung, bone) = hung_from(doc, o);
        let parent = hung.and_then(|p| bone.and_then(|b| bone_models.get(&(p, b.to_string()))).or_else(|| models.get(&p))).copied();
        out.link(me, parent.unwrap_or(0));
    }

    // Skins and the bind pose.
    let mut bind: Vec<Node> = vec![];
    let mut in_pose: HashSet<i64> = HashSet::new();
    for &id in &ids {
        let Some(o) = doc.objects.get(id) else { continue };
        let Some((geometry, mesh)) = written.get(&id).cloned() else { continue };
        let Some(arm_id) = o.modifiers.iter().filter(|m| m.kind == "ARMATURE").find_map(|m| m.props.object("object")).filter(|a| space.set.contains(a)) else { continue };
        let Some(ObjectData::Armature(a)) = doc.objects.get(arm_id).map(|x| x.data) else { continue };
        let Some(armature) = doc.armatures.get(a) else { continue };
        let mesh_world = now.objects[&id];
        let arm_world = now.objects[&arm_id];
        let skin = out.add("Deformer", &o.name, "Deformer", "Skin", Node::new("").leaf("Version", 101).leaf("Link_DeformAcuracy", 50.0));
        out.link(skin, geometry);
        let mut lists: Vec<(Vec<i32>, Vec<f64>)> = vec![Default::default(); mesh.vertex_groups.len()];
        for (v, w) in mesh.weights.iter().enumerate() {
            for &(g, w) in w { if let Some(l) = lists.get_mut(g as usize) { l.0.push(v as i32); l.1.push(w as f64); } }
        }
        for (g, (index, weights)) in lists.into_iter().enumerate() {
            let group = &mesh.vertex_groups[g];
            let (Some(b), Some(&bone_id)) = (armature.bone(group), bone_models.get(&(arm_id, group.clone()))) else { continue };
            if !b.use_deform || index.is_empty() { continue; }
            let bone_world = arm_world * Space::rest(b) * math::inverse(&space.bone);
            let cluster = out.add("Deformer", &b.name, "SubDeformer", "Cluster", Node::new("").leaf("Version", 100).child(Node::new("UserData").with("").with(""))
                .leaf("Indexes", index).leaf("Weights", weights)
                .leaf("Transform", (math::inverse(&bone_world) * mesh_world).to_cols_array().to_vec())
                .leaf("TransformLink", bone_world.to_cols_array().to_vec())
                // Where the armature stood at binding; Blender places the skinned mesh from it.
                .leaf("TransformAssociateModel", arm_world.to_cols_array().to_vec()));
            out.link(cluster, skin);
            out.link(bone_id, cluster);
        }
        if in_pose.insert(models[&id]) { bind.push(pose_node(models[&id], &mesh_world)); }
        if in_pose.insert(models[&arm_id]) { bind.push(pose_node(models[&arm_id], &arm_world)); }
        for b in &armature.bones {
            let Some(&bone_id) = bone_models.get(&(arm_id, b.name.clone())) else { continue };
            if in_pose.insert(bone_id) { bind.push(pose_node(bone_id, &(arm_world * Space::rest(b) * math::inverse(&space.bone)))); }
        }
    }
    if !bind.is_empty() {
        let mut body = Node::new("").leaf("Type", "BindPose").leaf("Version", 100).leaf("NbPoseNodes", bind.len() as i32);
        body.children.extend(bind);
        out.add("Pose", "BindPose", "Pose", "BindPose", body);
    }

    let fps = fps_of(doc);
    let stacks = if opt.bake_anim { anim::bake(&mut out, doc, &now, &space, &models, &bone_models, &channels, fps, opt)? } else { vec![] };

    let time_mode = [(120.0, 1), (100.0, 2), (60.0, 3), (50.0, 4), (48.0, 5), (30.0, 6), (25.0, 10), (24.0, 11), (1000.0, 12), (96.0, 15), (72.0, 16)].iter().find(|x| (x.0 - fps).abs() < 1e-6).map(|x| x.1).unwrap_or(14);
    let axis_prop = |v: DVec3| { let a = v.abs(); let i = if a.x > 0.5 { 0 } else if a.y > 0.5 { 1 } else { 2 }; (i, if v[i as usize] < 0.0 { -1 } else { 1 }) };
    let (ua, us) = axis_prop(up);
    let (fa, fs) = axis_prop(-forward);
    let (ca, cs) = axis_prop(forward.cross(up));
    let settings = Node::new("GlobalSettings").leaf("Version", 1000).child(Node::new("Properties70")
        .child(pi("UpAxis", ua)).child(pi("UpAxisSign", us)).child(pi("FrontAxis", fa)).child(pi("FrontAxisSign", fs)).child(pi("CoordAxis", ca)).child(pi("CoordAxisSign", cs))
        .child(pi("OriginalUpAxis", -1)).child(pi("OriginalUpAxisSign", 1))
        .child(p("UnitScaleFactor", "double", "Number", "", [unit_factor.into()])).child(p("OriginalUnitScaleFactor", "double", "Number", "", [unit_factor.into()]))
        .child(p("TimeMode", "enum", "", "", [time_mode.into()])).child(p("CustomFrameRate", "double", "Number", "", [fps.into()])));

    let header = Node::new("FBXHeaderExtension").leaf("FBXHeaderVersion", 1003).leaf("FBXVersion", 7400).leaf("EncryptionType", 0).leaf("Creator", "Xen3D");
    let document = Node::new("Documents").leaf("Count", 1).child(Node::new("Document").with(999i64).with("Scene").with("Scene").leaf("RootNode", 0i64));
    let mut definitions = Node::new("Definitions").leaf("Version", 100).leaf("Count", out.kinds.values().sum::<i32>() + 1).child(Node::new("ObjectType").with("GlobalSettings").leaf("Count", 1));
    for (&k, &n) in &out.kinds { definitions.push(Node::new("ObjectType").with(k).leaf("Count", n)); }
    let mut takes = Node::new("Takes").leaf("Current", "");
    for (label, end) in &stacks {
        takes.push(Node::new("Take").with(label.as_str()).leaf("FileName", format!("{}.tak", label.replace(' ', "_")))
            .child(Node::new("LocalTime").with(0i64).with(*end)).child(Node::new("ReferenceTime").with(0i64).with(*end)));
    }
    let mut records = Node::new("Objects");
    records.children = out.objects;
    let mut connections = Node::new("Connections");
    connections.children = out.connections;
    if let Some(e) = images.error { return Err(e); }
    Ok((vec![
        header, Node::new("FileId").with(Value::Bytes(FILE_ID.to_vec())), Node::new("CreationTime").with(CREATION_TIME), Node::new("Creator").with("Xen3D"),
        settings, document, Node::new("References"), definitions, records, connections, takes,
    ], images.notes))
}
