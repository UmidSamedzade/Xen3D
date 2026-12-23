//! glTF 2.0 / GLB import.
use super::file::{arr, bad, floats, index, number, Gltf};
use super::material::{self, Images};
use crate::{build, util};
use serde_json::Value;
use std::{collections::{BTreeSet, HashMap}, path::Path, sync::Arc};
use xen_core::{glam::DMat4, unique_name, Action, Armature, AttrData, Attribute, Bone, CustomProps, DataRef, Document, Domain, FCurve, Id, Keyframe, Mat3, Mat4, Material, Mesh, Modifier, Object, ObjectData, PropBag, PropValue, Quat, Result, RotationMode, ShapeKey, ShapeKeys, Trs, Vec2, Vec3, VertWeights, XenError};

/// Fields as Blender's `import_scene.gltf` operator.
#[derive(Clone, Debug)]
pub struct GltfImport {
    /// Keep image bytes in the document (always done for images without a file of their own).
    pub import_pack_images: bool,
    /// Join vertices the file split (same position, weights and morph deltas).
    pub merge_vertices: bool,
    /// Rest pose from the inverse bind matrices rather than the node transforms.
    pub guess_original_bind_pose: bool,
    pub import_merge_material_slots: bool,
    pub import_scene_extras: bool,
}
impl Default for GltfImport { fn default() -> Self { Self { import_pack_images: true, merge_vertices: false, guess_original_bind_pose: true, import_merge_material_slots: true, import_scene_extras: true } } }
impl GltfImport {
    /// From "operators/import_scene.gltf" properties. Options that would change the result and are not implemented are refused.
    pub fn from_props(p: &PropBag) -> Result<Self> {
        if p.str("import_shading") != "NORMALS" { return Err(XenError::unsupported("glTF import_shading other than NORMALS")); }
        if p.str("bone_heuristic") != "BLENDER" { return Err(XenError::unsupported("glTF bone_heuristic other than BLENDER")); }
        Ok(Self { import_pack_images: p.bool("import_pack_images"), merge_vertices: p.bool("merge_vertices"), guess_original_bind_pose: p.bool("guess_original_bind_pose"), import_merge_material_slots: p.bool("import_merge_material_slots"), import_scene_extras: p.bool("import_scene_extras") })
    }
}

/// glTF is Y up; Blender Z up.
fn conv_vec(v: Vec3) -> Vec3 { Vec3::new(v.x, -v.z, v.y) }
fn conv_quat(q: Quat) -> Quat { Quat::from_xyzw(q.x, -q.z, q.y, q.w) }
fn axis() -> Mat4 { Mat4::from_cols_array(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) }
fn unaxis() -> Mat4 { axis().transpose() }

fn value(v: &Value) -> PropValue {
    match PropValue::from_json(v) { PropValue::None => PropValue::Str(v.to_string()), p => p }
}
pub(super) fn extras(into: &mut CustomProps, v: &Value) {
    for (k, v) in v.as_object().into_iter().flatten() { if k != "targetNames" { into.insert(k.clone(), value(v)); } }
}

struct Node { name: String, parent: Option<usize>, t: Vec3, r: Quat, s: Vec3, local: DMat4, world: DMat4 }

fn nodes(g: &Gltf) -> Result<(Vec<Node>, Vec<usize>)> {
    let list = arr(&g.json, "nodes");
    let mut out = vec![];
    for (i, n) in list.iter().enumerate() {
        let (t, r, s) = if let Some(m) = n["matrix"].as_array() {
            if m.len() != 16 { return Err(bad(format!("node {i}: matrix needs 16 numbers"))); }
            let mut a = [0.0f32; 16];
            for (x, y) in a.iter_mut().zip(m) { *x = y.as_f64().unwrap_or(0.0) as f32; }
            let m = Mat4::from_cols_array(&a);
            if m.determinant().abs() < 1e-20 { (m.w_axis.truncate(), Quat::IDENTITY, Vec3::new(m.x_axis.truncate().length(), m.y_axis.truncate().length(), m.z_axis.truncate().length())) }
            else { let (s, r, t) = m.to_scale_rotation_translation(); (t, r, s) }
        } else {
            let t = Vec3::from_array(floats(&n["translation"], [0.0; 3]));
            let r = Quat::from_array(floats(&n["rotation"], [0.0, 0.0, 0.0, 1.0]));
            (t, if r.length_squared() > 1e-12 { r.normalize() } else { Quat::IDENTITY }, Vec3::from_array(floats(&n["scale"], [1.0; 3])))
        };
        if !(t.is_finite() && r.is_finite() && s.is_finite()) { return Err(bad(format!("node {i} has a transform that is not finite"))); }
        let local = DMat4::from_scale_rotation_translation(s.as_dvec3(), r.as_dquat(), t.as_dvec3());
        let name = n["name"].as_str().unwrap_or("").to_string();
        out.push(Node { name, parent: None, t, r, s, local, world: local });
    }
    for (i, n) in list.iter().enumerate() {
        for c in arr(n, "children") {
            let c = index(c).filter(|&c| c < out.len()).ok_or_else(|| bad(format!("node {i} names a missing child")))?;
            if out[c].parent.is_some() || c == i { return Err(bad(format!("node {c} has two parents or is its own child"))); }
            out[c].parent = Some(i);
        }
    }
    // Parents before children; a cycle never becomes reachable from a root.
    let scenes = arr(&g.json, "scenes");
    let mut roots: Vec<usize> = match scenes.get(index(&g.json["scene"]).unwrap_or(0)) {
        Some(s) => arr(s, "nodes").iter().map(|x| index(x).filter(|&c| c < out.len()).ok_or_else(|| bad("a scene names a missing node"))).collect::<Result<_>>()?,
        None => (0..out.len()).filter(|&i| out[i].parent.is_none()).collect(),
    };
    roots.retain(|&r| out[r].parent.is_none());
    let mut order = vec![];
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(i) = stack.pop() {
        order.push(i);
        if let Some(p) = out[i].parent { out[i].world = out[p].world * out[i].local; }
        for c in arr(&list[i], "children").iter().rev() { if let Some(c) = index(c) { stack.push(c); } }
    }
    Ok((out, order))
}

struct Skin { joints: Vec<usize>, ibm: Vec<Mat4> }
#[derive(Default)]
struct Rig { node: Option<usize>, skins: Vec<usize>, bones: BTreeSet<usize>, object: Option<Id<Object>>,
    /// Armature-space matrix and length of each bone node, and its bind relative to its parent bone (glTF space).
    matrix: HashMap<usize, (Mat4, f32)>, rest_local: HashMap<usize, DMat4>, names: HashMap<usize, String> }

struct SkinMesh<'a> { joints: usize, names: &'a [String], bind: Mat4 }

fn mode_triangles(mode: u64, idx: &[u32]) -> (Vec<[u32; 3]>, Vec<[u32; 2]>) {
    let (mut tris, mut lines) = (vec![], vec![]);
    match mode {
        1 => lines.extend(idx.chunks_exact(2).map(|c| [c[0], c[1]])),
        2 | 3 => { lines.extend(idx.windows(2).map(|c| [c[0], c[1]])); if mode == 2 && idx.len() > 2 { lines.push([idx[idx.len() - 1], idx[0]]); } }
        4 => tris.extend(idx.chunks_exact(3).map(|c| [c[0], c[1], c[2]])),
        5 => tris.extend(idx.windows(3).enumerate().map(|(i, c)| if i % 2 == 0 { [c[0], c[1], c[2]] } else { [c[1], c[0], c[2]] })),
        6 => tris.extend((2..idx.len()).map(|i| [idx[0], idx[i - 1], idx[i]])),
        _ => {}
    }
    tris.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
    lines.retain(|e| e[0] != e[1]);
    (tris, lines)
}

struct Built { mesh: Mesh, /// (glTF material, uses vertex colours) a slot.
    slots: Vec<(Option<usize>, bool)> }

fn build_mesh(g: &Gltf, i: usize, skin: Option<&SkinMesh>, opt: &GltfImport) -> Result<Built> {
    let m = &g.json["meshes"][i];
    if m.is_null() { return Err(bad(format!("mesh {i} does not exist"))); }
    let prims = arr(m, "primitives");
    let has = |name: &str| prims.iter().any(|p| !p["attributes"][name].is_null());
    let uv_sets = (0..8).take_while(|k| has(&format!("TEXCOORD_{k}"))).count();
    let color_sets = (0..8).take_while(|k| has(&format!("COLOR_{k}"))).count();
    let any_normals = has("NORMAL");
    let targets = prims.iter().map(|p| arr(p, "targets").len()).max().unwrap_or(0);
    let bind = skin.map_or(Mat4::IDENTITY, |s| s.bind);
    let to = axis() * bind;
    let normal_matrix = Mat3::from_mat4(to).inverse().transpose();

    let mut positions: Vec<Vec3> = vec![];
    let mut lines: Vec<[u32; 2]> = vec![];
    let mut corners: Vec<u32> = vec![];
    let mut face_slot: Vec<i32> = vec![];
    let mut face_flat: Vec<bool> = vec![];
    let mut uvs: Vec<Vec<Vec2>> = vec![vec![]; uv_sets];
    let mut colors: Vec<Vec<[u8; 4]>> = vec![vec![]; color_sets];
    let mut normals: Vec<Vec3> = vec![];
    let mut weights: Vec<VertWeights> = vec![];
    let mut morph: Vec<Vec<Vec3>> = vec![vec![]; targets];
    let mut slots: Vec<(Option<usize>, bool)> = vec![];

    for (pi, p) in prims.iter().enumerate() {
        let a = &p["attributes"];
        let context = |e: XenError| bad(format!("mesh {i}, primitive {pi}: {e}"));
        if !p["extensions"]["KHR_draco_mesh_compression"].is_null() { return Err(XenError::unsupported("Draco mesh compression")); }
        let pos = g.vectors(index(&a["POSITION"]).ok_or_else(|| bad(format!("mesh {i}, primitive {pi} has no POSITION")))?, 3, "POSITION").map_err(context)?;
        let count = pos.count();
        let base = positions.len() as u32;
        positions.extend(pos.v.chunks_exact(3).map(|c| to.transform_point3(Vec3::new(c[0], c[1], c[2]))));
        let attr = |name: &str| -> Result<Option<super::file::Floats>> {
            match index(&a[name]) {
                Some(x) => { let f = g.floats(x).map_err(context)?; if f.count() != count { return Err(bad(format!("mesh {i}, primitive {pi}: {name} has {} entries for {count} vertices", f.count()))); } Ok(Some(f)) }
                None => Ok(None),
            }
        };
        let idx = match index(&p["indices"]) { Some(x) => g.uints(x).map_err(context)?.1, None => (0..count as u32).collect() };
        if let Some(&v) = idx.iter().find(|&&v| v as usize >= count) { return Err(bad(format!("mesh {i}, primitive {pi}: index {v} for {count} vertices"))); }
        let mode = p["mode"].as_u64().unwrap_or(4);
        if mode > 6 { return Err(bad(format!("mesh {i}, primitive {pi}: unknown mode {mode}"))); }
        let (tris, segs) = mode_triangles(mode, &idx);
        lines.extend(segs.iter().map(|e| e.map(|v| v + base)));

        let normal = attr("NORMAL")?;
        let material = index(&p["material"]);
        let key = (material, color_sets > 0 && !a["COLOR_0"].is_null());
        let slot = match slots.iter().position(|s| *s == key) { Some(s) if opt.import_merge_material_slots => s, _ => { slots.push(key); slots.len() - 1 } };
        let uv: Vec<Option<super::file::Floats>> = (0..uv_sets).map(|k| attr(&format!("TEXCOORD_{k}"))).collect::<Result<_>>()?;
        let color: Vec<Option<super::file::Floats>> = (0..color_sets).map(|k| attr(&format!("COLOR_{k}"))).collect::<Result<_>>()?;
        for t in &tris {
            for &v in t {
                let v = v as usize;
                corners.push(base + v as u32);
                for (set, f) in uvs.iter_mut().zip(&uv) {
                    let t = f.as_ref().filter(|f| f.n == 2).map_or(Vec2::ZERO, |f| Vec2::new(f.v[v * 2], f.v[v * 2 + 1]));
                    set.push(Vec2::new(t.x, 1.0 - t.y));
                }
                for (set, f) in colors.iter_mut().zip(&color) {
                    let c = f.as_ref().map_or([1.0; 4], |f| [0, 1, 2, 3].map(|k| if k < f.n { f.v[v * f.n + k] } else { 1.0 }));
                    let byte = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    let enc = crate::image::linear_to_srgb;
                    set.push([byte(enc(c[0].max(0.0))), byte(enc(c[1].max(0.0))), byte(enc(c[2].max(0.0))), byte(c[3])]);
                }
                if any_normals {
                    normals.push(normal.as_ref().filter(|f| f.n == 3).map_or(Vec3::ZERO, |f| (normal_matrix * Vec3::new(f.v[v * 3], f.v[v * 3 + 1], f.v[v * 3 + 2])).normalize_or_zero()));
                }
            }
            face_slot.push(slot as i32);
            face_flat.push(normal.is_none());
        }

        if let Some(s) = skin {
            let mut sets = vec![];
            for k in 0..8 {
                let (Some(j), Some(w)) = (index(&a[format!("JOINTS_{k}").as_str()]), attr(&format!("WEIGHTS_{k}"))?) else { break };
                let (n, j) = g.uints(j).map_err(context)?;
                if n != 4 || w.n != 4 || j.len() != count * 4 { return Err(bad(format!("mesh {i}, primitive {pi}: JOINTS and WEIGHTS must be VEC4 with one entry a vertex"))); }
                sets.push((j, w.v));
            }
            for v in 0..count {
                let mut out = VertWeights::new();
                for (j, w) in &sets {
                    for k in 0..4 {
                        let (joint, weight) = (j[v * 4 + k], w[v * 4 + k]);
                        if weight <= 0.0 { continue; }
                        if joint as usize >= s.joints { return Err(bad(format!("mesh {i}, primitive {pi}: joint {joint} of a skin with {}", s.joints))); }
                        match out.iter_mut().find(|x| x.0 == joint as u16) { Some(x) => x.1 += weight, None => out.push((joint as u16, weight)) }
                    }
                }
                weights.push(out);
            }
        }
        let list = arr(p, "targets");
        for (k, m) in morph.iter_mut().enumerate() {
            let delta = match list.get(k).and_then(|t| index(&t["POSITION"])) {
                Some(x) => { let f = g.vectors(x, 3, "morph POSITION").map_err(context)?; if f.count() != count { return Err(bad(format!("mesh {i}, primitive {pi}: morph target {k} has the wrong size"))); } Some(f) }
                None => None,
            };
            let linear = Mat3::from_mat4(to);
            m.extend((0..count).map(|v| positions[base as usize + v] + delta.as_ref().map_or(Vec3::ZERO, |f| linear * Vec3::new(f.v[v * 3], f.v[v * 3 + 1], f.v[v * 3 + 2]))));
        }
    }

    if opt.merge_vertices {
        // Vertices are one when position, weights and every morph target agree.
        let mut seen: HashMap<Vec<u32>, u32> = HashMap::new();
        let mut remap = vec![0u32; positions.len()];
        let mut keep = vec![];
        for v in 0..positions.len() {
            let mut key: Vec<u32> = positions[v].to_array().map(f32::to_bits).to_vec();
            for m in &morph { key.extend(m[v].to_array().map(f32::to_bits)); }
            if let Some(w) = weights.get(v) { key.extend(w.iter().flat_map(|w| [w.0 as u32, w.1.to_bits()])); }
            remap[v] = *seen.entry(key).or_insert_with(|| { keep.push(v); keep.len() as u32 - 1 });
        }
        positions = keep.iter().map(|&v| positions[v]).collect();
        if !weights.is_empty() { weights = keep.iter().map(|&v| weights[v].clone()).collect(); }
        for m in &mut morph { *m = keep.iter().map(|&v| m[v]).collect(); }
        for c in &mut corners { *c = remap[*c as usize]; }
        for e in &mut lines { *e = e.map(|v| remap[v as usize]); }
    }

    let nf = face_slot.len();
    let name = m["name"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("Mesh_{i}"));
    let mut mesh = Mesh { name, positions, face_offsets: (0..=nf as u32).map(|f| f * 3).collect(), corner_vert: corners, ..Default::default() };
    let mut seen = std::collections::HashSet::new();
    mesh.edges = lines.into_iter().filter(|e| e[0] != e[1] && seen.insert((e[0].min(e[1]), e[0].max(e[1])))).collect();
    build::build_edges(&mut mesh);
    if nf > 0 {
        mesh.set_attr("sharp_face", Domain::Face, AttrData::Bool(face_flat))?;
        if slots.iter().any(|s| s.0.is_some()) { mesh.set_attr("material_index", Domain::Face, AttrData::Int(face_slot))?; }
    }
    if slots.iter().all(|s| s.0.is_none()) { slots.clear(); }
    let numbered = |base: &str, k: usize| if k == 0 { base.to_string() } else { format!("{base}.{k:03}") };
    for (k, u) in uvs.into_iter().enumerate() { if nf > 0 { mesh.set_uv(&numbered("UVMap", k), u)?; } }
    for (k, c) in colors.into_iter().enumerate() {
        if nf == 0 { break; }
        let n = numbered("Color", k);
        mesh.attributes.insert(n.clone(), Attribute { domain: Domain::Corner, data: AttrData::ByteColor(c) });
        if k == 0 { mesh.active_color = Some(n); }
    }
    if any_normals && nf > 0 {
        // As Blender: a face whose normals all equal its own normal is a flat face.
        let flat: Vec<bool> = (0..nf).map(|f| {
            let v = mesh.face_verts(f);
            let p = |i: usize| mesh.positions[v[i] as usize];
            // In single precision, so that rounding falls the same way.
            let n = (p(0) - p(1)).cross(p(1) - p(2)).normalize_or_zero();
            mesh.bools("sharp_face", Domain::Face).is_some_and(|s| s[f]) || mesh.face(f).all(|c| normals[c].x * n.x + normals[c].y * n.y + normals[c].z * n.z > 0.999_999_9)
        }).collect();
        mesh.set_attr("sharp_face", Domain::Face, AttrData::Bool(flat))?;
        mesh.set_attr("custom_normal", Domain::Corner, AttrData::Float3(normals))?;
    }
    if let Some(s) = skin { mesh.vertex_groups = s.names.to_vec(); mesh.weights = weights; }
    if targets > 0 {
        let names = arr(&m["extras"], "targetNames");
        let defaults = arr(m, "weights");
        let key = |name: String, value: f32, positions: Vec<Vec3>| ShapeKey { name, value, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions };
        let mut keys = vec![key("Basis".into(), 1.0, mesh.positions.clone())];
        for (k, p) in morph.into_iter().enumerate() {
            let want = names.get(k).and_then(|n| n.as_str()).map(String::from).unwrap_or_else(|| format!("target_{k}"));
            let name = unique_name(&want, |s| keys.iter().any(|x| x.name == s));
            let value = defaults.get(k).map_or(0.0, |v| number(v, 0.0));
            let mut sk = key(name, value, p);
            sk.slider_min = sk.slider_min.min(value);
            sk.slider_max = sk.slider_max.max(value);
            keys.push(sk);
        }
        mesh.shape_keys = Some(ShapeKeys { relative: true, eval_time: 0.0, keys, anim: Default::default() });
    }
    if opt.import_scene_extras { extras(&mut mesh.custom, &m["extras"]); }
    Ok(Built { mesh, slots })
}

fn set_trs(o: &mut Object, t: Vec3, r: Quat, s: Vec3) {
    o.trs.mode = RotationMode::Quaternion;
    o.trs.location = t;
    o.trs.quat = r;
    o.trs.scale = s;
}
fn set_matrix(o: &mut Object, m: &Mat4) {
    o.trs = Trs { mode: RotationMode::Quaternion, ..Default::default() };
    o.trs.set_matrix(m);
}

/// Imports a .gltf or .glb; returns the new objects.
pub fn import(doc: &mut Document, path: impl AsRef<Path>, opt: &GltfImport) -> Result<Vec<Id<Object>>> {
    let path = path.as_ref();
    let dir = path.parent().unwrap_or(Path::new("."));
    let data = util::read(path)?;
    // All or nothing: a broken file leaves the document as it was.
    let mut staged = doc.clone();
    let out = Gltf::parse(&data, dir).and_then(|g| Importer::run(&mut staged, &g, dir, opt)).map_err(|e| match e { e @ XenError::File { .. } => e, e => XenError::file(path, e) })?;
    *doc = staged;
    Ok(out)
}

struct Importer<'a> {
    doc: &'a mut Document,
    g: &'a Gltf,
    opt: &'a GltfImport,
    images: Images<'a>,
    materials: HashMap<(Option<usize>, bool), Id<Material>>,
    meshes: HashMap<(usize, Option<usize>), Id<Arc<Mesh>>>,
    out: Vec<Id<Object>>,
}

impl<'a> Importer<'a> {
    fn mesh(&mut self, i: usize, skin: Option<(usize, &SkinMesh)>) -> Result<Id<Arc<Mesh>>> {
        let key = (i, skin.map(|s| s.0));
        if let Some(&m) = self.meshes.get(&key) { return Ok(m); }
        let Built { mut mesh, slots } = build_mesh(self.g, i, skin.map(|s| s.1), self.opt)?;
        let uv_names = mesh.uv_maps.clone();
        for (material, colors) in slots {
            let id = match material {
                None => None,
                Some(m) => Some(match self.materials.get(&(Some(m), colors)) {
                    Some(&id) => id,
                    None => { let id = material::build(self.doc, &mut self.images, Some(m), colors, &uv_names)?; self.materials.insert((Some(m), colors), id); id }
                }),
            };
            mesh.materials.push(id);
        }
        let id = self.doc.add_mesh(mesh);
        self.meshes.insert(key, id);
        Ok(id)
    }

    fn object(&mut self, name: &str, data: ObjectData) -> Id<Object> {
        let id = self.doc.add_object(name, data);
        self.out.push(id);
        id
    }

    fn light(&mut self, i: usize) -> Result<ObjectData> {
        let l = &self.g.json["extensions"]["KHR_lights_punctual"]["lights"][i];
        let (kind, default_name) = match l["type"].as_str() { Some("point") => ("POINT", "Point"), Some("directional") => ("SUN", "Sun"), Some("spot") => ("SPOT", "Spot"), t => return Err(bad(format!("light {i}: unknown type {t:?}"))) };
        let id = self.doc.new_light(l["name"].as_str().unwrap_or(default_name), kind)?;
        let intensity = number(&l["intensity"], 1.0);
        if let Some(x) = self.doc.lights.get_mut(id) {
            // Candela (lux for the sun) to watts at 683 lm/W.
            x.props.set_raw("energy", if kind == "SUN" { intensity / 683.0 } else { intensity * 4.0 * std::f32::consts::PI / 683.0 });
            x.props.set_raw("color", floats(&l["color"], [1.0; 3]));
            if kind != "SUN" { x.props.set_raw("shadow_soft_size", 0.0f32); }
            if kind == "SPOT" {
                let outer = number(&l["spot"]["outerConeAngle"], std::f32::consts::FRAC_PI_4);
                let inner = number(&l["spot"]["innerConeAngle"], 0.0);
                x.props.set_raw("spot_size", outer * 2.0);
                x.props.set_raw("spot_blend", if outer > 0.0 { 1.0 - inner / outer } else { 0.0 });
            }
        }
        Ok(ObjectData::Light(id))
    }

    fn camera(&mut self, i: usize) -> Result<ObjectData> {
        let c = &self.g.json["cameras"][i];
        if c.is_null() { return Err(bad(format!("camera {i} does not exist"))); }
        let id = self.doc.new_camera(c["name"].as_str().unwrap_or("Camera"));
        let ortho = c["type"].as_str() == Some("orthographic");
        let p = if ortho { &c["orthographic"] } else { &c["perspective"] };
        if let Some(x) = self.doc.cameras.get_mut(id) {
            if ortho {
                x.props.set_raw("type", "ORTHO");
                x.props.set_raw("ortho_scale", 2.0 * number(&p["xmag"], 1.0).max(number(&p["ymag"], 1.0)));
            } else {
                let yfov = number(&p["yfov"], 0.8);
                x.props.set_raw("sensor_fit", "VERTICAL");
                let height = x.props.f32("sensor_height");
                x.props.set_raw("lens", height / (2.0 * (yfov * 0.5).tan()));
            }
            if let Some(n) = p["znear"].as_f64() { x.props.set_raw("clip_start", n); }
            if let Some(f) = p["zfar"].as_f64() { x.props.set_raw("clip_end", f); }
        }
        Ok(ObjectData::Camera(id))
    }

    fn run(doc: &'a mut Document, g: &'a Gltf, dir: &'a Path, opt: &'a GltfImport) -> Result<Vec<Id<Object>>> {
        let mut me = Importer { doc, g, opt, images: Images::new(g, dir, opt.import_pack_images), materials: HashMap::new(), meshes: HashMap::new(), out: vec![] };
        let (mut nodes, order) = nodes(g)?;
        let list = arr(&g.json, "nodes");

        let mut skins = vec![];
        for (i, s) in arr(&g.json, "skins").iter().enumerate() {
            let joints: Vec<usize> = arr(s, "joints").iter().map(|j| index(j).filter(|&j| j < nodes.len()).ok_or_else(|| bad(format!("skin {i} names a missing joint")))).collect::<Result<_>>()?;
            if joints.is_empty() || joints.len() > u16::MAX as usize { return Err(bad(format!("skin {i} has {} joints", joints.len()))); }
            let ibm = match index(&s["inverseBindMatrices"]) {
                Some(a) => { let f = g.vectors(a, 16, "inverseBindMatrices")?; if f.count() < joints.len() { return Err(bad(format!("skin {i}: fewer matrices than joints"))); } f.v.chunks_exact(16).map(Mat4::from_cols_slice).collect() }
                None => vec![Mat4::IDENTITY; joints.len()],
            };
            skins.push(Skin { joints, ibm });
        }

        // One armature per common non-joint ancestor of a skin's joints (or one at the root when there is none).
        let joint_set: BTreeSet<usize> = skins.iter().flat_map(|s| s.joints.iter().copied()).collect();
        let chain = |nodes: &[Node], mut i: usize| { let mut c = vec![]; while let Some(p) = nodes[i].parent { c.push(p); i = p; if c.len() > nodes.len() { break; } } c };
        let reachable: BTreeSet<usize> = order.iter().copied().collect();
        let mut rigs: Vec<Rig> = vec![];
        let mut skin_rig = vec![0usize; skins.len()];
        for (si, s) in skins.iter().enumerate() {
            if s.joints.iter().any(|j| !reachable.contains(j)) { return Err(bad(format!("skin {si} uses joints that are not in the scene"))); }
            let first = chain(&nodes, s.joints[0]);
            let others: Vec<BTreeSet<usize>> = s.joints.iter().map(|&j| chain(&nodes, j).into_iter().collect()).collect();
            let top = first.iter().copied().find(|a| !joint_set.contains(a) && others.iter().all(|c| c.contains(a)));
            let r = rigs.iter().position(|r| r.node == top).unwrap_or_else(|| { rigs.push(Rig { node: top, ..Default::default() }); rigs.len() - 1 });
            rigs[r].skins.push(si);
            skin_rig[si] = r;
            for &j in &s.joints {
                rigs[r].bones.insert(j);
                for a in chain(&nodes, j) { if Some(a) == top { break; } rigs[r].bones.insert(a); }
            }
        }
        let bone_rig: HashMap<usize, usize> = rigs.iter().enumerate().flat_map(|(r, x)| x.bones.iter().map(move |&b| (b, r))).collect();

        // Bind matrices, then bones.
        let mut bind: HashMap<usize, DMat4> = HashMap::new();
        if opt.guess_original_bind_pose {
            for s in &skins { for (&j, m) in s.joints.iter().zip(&s.ibm) { if m.determinant().abs() > 1e-20 { bind.entry(j).or_insert_with(|| m.inverse().as_dmat4()); } } }
        }
        for &i in &order {
            if !bone_rig.contains_key(&i) { continue; }
            if !bind.contains_key(&i) {
                let parent = nodes[i].parent.and_then(|p| bind.get(&p).copied().or(Some(nodes[p].world))).unwrap_or(DMat4::IDENTITY);
                bind.insert(i, parent * nodes[i].local);
            }
        }
        for rig in rigs.iter_mut() {
            let world = rig.node.map_or(DMat4::IDENTITY, |n| nodes[n].world);
            let inverse = if world.determinant().abs() > 1e-20 { world.inverse() } else { DMat4::IDENTITY };
            let mut armature = Armature { name: rig.node.map(|n| nodes[n].name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Armature".into()), bones: vec![], rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: CustomProps::new() };
            let bones: Vec<usize> = order.iter().copied().filter(|i| rig.bones.contains(i)).collect();
            for &i in &bones {
                let name = if nodes[i].name.is_empty() { format!("Node_{i}") } else { nodes[i].name.clone() };
                let name = unique_name(&name, |s| rig.names.values().any(|x| x == s));
                rig.names.insert(i, name);
            }
            let head = |i: usize| (inverse * bind[&i]).w_axis.truncate();
            let mut length: HashMap<usize, f64> = HashMap::new();
            for &i in &bones {
                let children: Vec<f64> = bones.iter().copied().filter(|&c| nodes[c].parent == Some(i)).map(|c| head(c).distance(head(i))).filter(|&d| d > 1e-5).collect();
                let l = if !children.is_empty() { children.iter().sum::<f64>() / children.len() as f64 } else { nodes[i].parent.and_then(|p| length.get(&p).copied()).unwrap_or(1.0) };
                length.insert(i, l);
            }
            for &i in &bones {
                // Rotation and position of the bind matrix in armature space, without its scale.
                let m = (axis().as_dmat4() * inverse * bind[&i]).as_mat4();
                let x = m.x_axis.truncate().try_normalize().unwrap_or(Vec3::X);
                let y = m.y_axis.truncate().reject_from(x).try_normalize().unwrap_or_else(|| x.any_orthonormal_vector());
                let rot = Mat3::from_cols(x, y, x.cross(y));
                let h = m.w_axis.truncate();
                let len = length[&i] as f32;
                let parent = nodes[i].parent.filter(|p| rig.bones.contains(p));
                armature.bones.push(Bone {
                    name: rig.names[&i].clone(), parent: parent.map(|p| rig.names[&p].clone()), use_connect: false, head: h, tail: h + y * len, roll: xen_anim::roll_from_matrix(&rot), use_deform: true,
                    head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: CustomProps::new(),
                });
                rig.matrix.insert(i, (Mat4::from_cols(rot.x_axis.extend(0.0), rot.y_axis.extend(0.0), rot.z_axis.extend(0.0), h.extend(1.0)), len));
                let from = match parent { Some(p) => bind[&p], None => world };
                let rest = from.inverse() * bind[&i];
                let (_, q, t) = rest.to_scale_rotation_translation();
                rig.rest_local.insert(i, DMat4::from_rotation_translation(q, t));
            }
            let base_name = armature.name.clone();
            let aid = me.doc.armatures.insert(armature);
            let oid = me.object(&base_name, ObjectData::Armature(aid));
            rig.object = Some(oid);
            // Pose where the file's node transforms differ from the bind pose.
            for &i in &bones {
                let rest = rig.rest_local[&i];
                let pose = rest.inverse() * nodes[i].local;
                let (s, q, t) = pose.to_scale_rotation_translation();
                if t.length() > 1e-6 || q.w.abs() < 1.0 - 1e-9 || (s - 1.0).length() > 1e-6 {
                    let mut p = xen_core::PoseBone { trs: Trs { mode: RotationMode::Quaternion, ..Default::default() }, ..Default::default() };
                    p.trs.location = t.as_vec3();
                    p.trs.quat = q.as_quat();
                    p.trs.scale = s.as_vec3();
                    if let Some(o) = me.doc.objects.get_mut(oid) { o.pose.insert(rig.names[&i].clone(), p); }
                }
            }
        }

        // Objects for every other node.
        let mut object_of: HashMap<usize, Id<Object>> = HashMap::new();
        for rig in &rigs { if let (Some(n), Some(o)) = (rig.node, rig.object) { object_of.insert(n, o); } }
        let correction = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let mut post: HashMap<usize, bool> = HashMap::new();
        let animated: BTreeSet<usize> = arr(&g.json, "animations").iter().flat_map(|a| arr(a, "channels")).filter_map(|c| index(&c["target"]["node"])).collect();
        for &i in &order {
            let n = &list[i];
            let mesh = index(&n["mesh"]);
            let skin = index(&n["skin"]).filter(|_| mesh.is_some());
            let copies = &n["extensions"]["EXT_mesh_gpu_instancing"]["attributes"];
            if let Some(s) = skin && s >= skins.len() { return Err(bad(format!("node {i} names a missing skin"))); }
            let camera = index(&n["camera"]);
            let light = index(&n["extensions"]["KHR_lights_punctual"]["light"]);
            let bone = bone_rig.get(&i).copied();
            let is_rig_node = rigs.iter().any(|r| r.node == Some(i));
            let mesh_name = mesh.and_then(|m| g.json["meshes"][m]["name"].as_str()).filter(|s| !s.is_empty()).map(String::from);
            let name = if nodes[i].name.is_empty() { mesh_name.clone().or_else(|| camera.map(|_| "Camera".to_string())).or_else(|| light.map(|_| "Light".to_string())).unwrap_or_else(|| format!("Node_{i}")) } else { nodes[i].name.clone() };

            // The node's own object: light or camera or plain mesh or empty. Bones have none.
            let own_data = if bone.is_some() || is_rig_node { None }
                else if let Some(c) = camera { Some(me.camera(c)?) }
                else if let Some(l) = light { Some(me.light(l)?) }
                else if let (Some(m), None, true) = (mesh, skin, copies.is_null()) { Some(ObjectData::Mesh(me.mesh(m, None)?)) }
                else if skin.is_some() && !animated.contains(&i) && arr(n, "children").is_empty() { None }
                else { Some(ObjectData::Empty) };
            // Where children of this node (and extra objects) attach: (parent object, parent bone, matrix applied before the local one).
            let parent = nodes[i].parent;
            let attach = |object_of: &HashMap<usize, Id<Object>>, post: &HashMap<usize, bool>, p: Option<usize>| -> (Option<Id<Object>>, Option<String>, Option<Mat4>) {
                match p {
                    None => (None, None, None),
                    Some(p) => match bone_rig.get(&p) {
                        Some(&r) => { let len = rigs[r].matrix[&p].1; (rigs[r].object, Some(rigs[r].names[&p].clone()), Some(Mat4::from_translation(Vec3::new(0.0, -len, 0.0)))) }
                        None => (object_of.get(&p).copied(), None, post.get(&p).copied().unwrap_or(false).then(|| Mat4::from_quat(correction.inverse()))),
                    },
                }
            };
            let corrected = matches!(own_data, Some(ObjectData::Camera(_) | ObjectData::Light(_)));
            if let Some(data) = own_data {
                let (po, pb, pre) = attach(&object_of, &post, parent);
                let id = me.object(&name, data);
                let nd = &mut nodes[i];
                let extra_extras = me.opt.import_scene_extras;
                if let Some(o) = me.doc.objects.get_mut(id) {
                    o.parent = po;
                    let under_bone = pb.is_some();
                    o.parent_bone = pb;
                    let q = if corrected { (conv_quat(nd.r) * correction).normalize() } else { conv_quat(nd.r) };
                    let s = Vec3::new(nd.s.x, nd.s.z, nd.s.y);
                    match pre {
                        None => set_trs(o, conv_vec(nd.t), q, s),
                        Some(pre) => {
                            // Under a bone the frame is the file's; elsewhere it is the converted frame of the parent.
                            let local = Mat4::from_scale_rotation_translation(s, q, conv_vec(nd.t));
                            let m = if under_bone { let l = nd.local.as_mat4(); pre * if corrected { l } else { l * unaxis() } } else { pre * local };
                            set_matrix(o, &m);
                        }
                    }
                    if extra_extras { extras(&mut o.custom, &n["extras"]); }
                }
                object_of.insert(i, id);
                post.insert(i, corrected);
            }

            // An instanced mesh: an object for each copy below the node's empty.
            if !copies.is_null() && skin.is_none() && let Some(m) = mesh && let Some(&holder) = object_of.get(&i) {
                let read = |k: &str| index(&copies[k]).map(|a| g.floats(a)).transpose();
                let (t, r, s) = (read("TRANSLATION")?, read("ROTATION")?, read("SCALE")?); let count = [&t, &r, &s].into_iter().flatten().map(|x| x.count()).max().unwrap_or(0);
                if t.as_ref().is_some_and(|x| x.n != 3 || x.count() < count) || r.as_ref().is_some_and(|x| x.n != 4 || x.count() < count) || s.as_ref().is_some_and(|x| x.n != 3 || x.count() < count) { return Err(bad(format!("node {i}: its instances' attributes do not match"))); }
                let mid = me.mesh(m, None)?; let own = mesh_name.clone().unwrap_or_else(|| name.clone());
                for k in 0..count {
                    let id = me.object(&own, ObjectData::Mesh(mid));
                    let t = t.as_ref().map_or(Vec3::ZERO, |x| Vec3::from_slice(&x.v[k * 3..])); let q = r.as_ref().map_or(Quat::IDENTITY, |x| Quat::from_slice(&x.v[k * 4..]).normalize()); let s = s.as_ref().map_or(Vec3::ONE, |x| Vec3::from_slice(&x.v[k * 3..]));
                    if let Some(o) = me.doc.objects.get_mut(id) { o.parent = Some(holder); set_trs(o, conv_vec(t), conv_quat(q), Vec3::new(s.x, s.z, s.y)); }
                }
            }

            // Meshes that are not the node's own object: skinned ones, and those on bone or armature nodes.
            let separate = mesh.filter(|_| copies.is_null() || skin.is_some()).filter(|_| skin.is_some() || bone.is_some() || is_rig_node || camera.is_some() || light.is_some());
            if let Some(m) = separate {
                let obj_name = mesh_name.unwrap_or_else(|| name.clone());
                if let Some(si) = skin {
                    let r = skin_rig[si];
                    let rig_world = rigs[r].node.map_or(DMat4::IDENTITY, |n| nodes[n].world);
                    let names: Vec<String> = skins[si].joints.iter().map(|j| rigs[r].names[j].clone()).collect();
                    let inverse = if rig_world.determinant().abs() > 1e-20 { rig_world.inverse().as_mat4() } else { Mat4::IDENTITY };
                    let info = SkinMesh { joints: skins[si].joints.len(), names: &names, bind: inverse };
                    let mid = me.mesh(m, Some((si, &info)))?;
                    let replaces_node = !object_of.contains_key(&i);
                    let id = me.object(if replaces_node { &name } else { &obj_name }, ObjectData::Mesh(mid));
                    let arm = rigs[r].object;
                    let mut md = Modifier::new("Armature", "ARMATURE")?;
                    if let Some(a) = arm { md.props.set_raw("object", DataRef::Object(a)); }
                    if let Some(o) = me.doc.objects.get_mut(id) { o.parent = arm; o.trs.mode = RotationMode::Quaternion; o.modifiers.push(md); }
                    object_of.entry(i).or_insert(id);
                } else {
                    let mid = me.mesh(m, None)?;
                    let (po, pb, pre) = if bone.is_some() { let r = bone_rig[&i]; let len = rigs[r].matrix[&i].1; (rigs[r].object, Some(rigs[r].names[&i].clone()), Some(Mat4::from_translation(Vec3::new(0.0, -len, 0.0)) * unaxis())) } else { (object_of.get(&i).copied(), None, None) };
                    let id = me.object(&obj_name, ObjectData::Mesh(mid));
                    if let Some(o) = me.doc.objects.get_mut(id) { o.parent = po; o.parent_bone = pb; if let Some(p) = pre { set_matrix(o, &p); } else { o.trs.mode = RotationMode::Quaternion; } }
                }
            }
        }

        // Armatures take the place of their node.
        for rig in &rigs {
            let (Some(n), Some(o)) = (rig.node, rig.object) else { continue };
            let nd = &nodes[n];
            let parent = nd.parent;
            let parent_object = parent.and_then(|p| object_of.get(&p).copied());
            if let Some(o) = me.doc.objects.get_mut(o) {
                set_trs(o, conv_vec(nd.t), conv_quat(nd.r), Vec3::new(nd.s.x, nd.s.z, nd.s.y));
                o.parent = parent_object;
                if parent.is_some_and(|p| post.get(&p).copied().unwrap_or(false)) {
                    let m = Mat4::from_quat(correction.inverse()) * o.trs.matrix();
                    set_matrix(o, &m);
                }
                if me.opt.import_scene_extras { extras(&mut o.custom, &list[n]["extras"]); }
            }
        }

        // Which object shows each node's mesh (for morph weight animation).
        let mut shown: HashMap<usize, Id<Arc<Mesh>>> = HashMap::new();
        for &i in &order {
            if let Some(m) = index(&list[i]["mesh"]) {
                let key = (m, index(&list[i]["skin"]));
                if let Some(&mid) = me.meshes.get(&key) {
                    shown.insert(i, mid);
                    // Node-level default weights override the mesh's.
                    let w = arr(&list[i], "weights");
                    if let Some(k) = me.doc.mesh_mut(mid).and_then(|m| m.shape_keys.as_mut()) {
                        for (key, v) in k.keys.iter_mut().skip(1).zip(w) { key.value = number(v, 0.0); key.slider_min = key.slider_min.min(key.value); key.slider_max = key.slider_max.max(key.value); }
                    }
                }
            }
        }
        me.animations(&nodes, &rigs, &bone_rig, &object_of, &post, &shown)?;
        if let Some(a) = me.doc.scene.camera.is_none().then(|| me.out.iter().copied().find(|&o| matches!(me.doc.objects.get(o).map(|o| o.data), Some(ObjectData::Camera(_))))).flatten() { me.doc.scene.camera = Some(a); }
        Ok(me.out)
    }

    fn animations(&mut self, nodes: &[Node], rigs: &[Rig], bone_rig: &HashMap<usize, usize>, object_of: &HashMap<usize, Id<Object>>, post: &HashMap<usize, bool>, shown: &HashMap<usize, Id<Arc<Mesh>>>) -> Result<()> {
        let g = self.g;
        let render = self.doc.scene.get("RenderSettings");
        let fps = render.f32("fps") / render.f32("fps_base").max(1e-6);
        let fps = if fps > 0.0 { fps } else { 24.0 };
        let correction = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        for (ai, anim) in arr(&g.json, "animations").iter().enumerate() {
            let samplers = arr(anim, "samplers");
            let mut curves: Vec<FCurve> = vec![];
            let mut users: Vec<(Id<Object>, String)> = vec![];
            let mut shape_users: Vec<(Id<Arc<Mesh>>, String)> = vec![];
            for (ci, ch) in arr(anim, "channels").iter().enumerate() {
                let what = format!("animation {ai}, channel {ci}");
                let Some(node) = index(&ch["target"]["node"]) else { continue };
                if node >= nodes.len() { return Err(bad(format!("{what}: missing node"))); }
                let path = ch["target"]["path"].as_str().unwrap_or("");
                let s = index(&ch["sampler"]).and_then(|s| samplers.get(s)).ok_or_else(|| bad(format!("{what}: missing sampler")))?;
                let input = g.vectors(index(&s["input"]).ok_or_else(|| bad(format!("{what}: no input")))?, 1, "animation times")?;
                let output = g.floats(index(&s["output"]).ok_or_else(|| bad(format!("{what}: no output")))?)?;
                let times = input.v;
                if times.is_empty() { continue; }
                let cubic = s["interpolation"].as_str() == Some("CUBICSPLINE");
                let interpolation = match s["interpolation"].as_str() { Some("STEP") => "CONSTANT", Some("CUBICSPLINE") => "BEZIER", _ => "LINEAR" };
                let width = match path { "translation" | "scale" => 3, "rotation" => 4, "weights" => output.v.len() / (times.len() * if cubic { 3 } else { 1 }), _ => continue };
                let per_key = width * if cubic { 3 } else { 1 };
                if width == 0 || output.v.len() != times.len() * per_key { return Err(bad(format!("{what}: {} values for {} keys", output.v.len(), times.len()))); }
                // Value `part` of key k: 0 in-tangent, 1 value, 2 out-tangent.
                let raw = |k: usize, part: usize| -> &[f32] { let at = k * per_key + if cubic { part * width } else { 0 }; &output.v[at..at + width] };

                // Turns a raw vector into the values of the animated property. Tangents take the linear part only.
                let convert: Box<dyn Fn(&[f32], bool) -> Vec<f32> + '_>;
                let (data_path, group): (String, String);
                let obj: Id<Object>;
                if path == "weights" {
                    let Some(&mid) = shown.get(&node) else { continue };
                    let Some(mesh) = self.doc.mesh(mid) else { continue };
                    let Some(keys) = &mesh.shape_keys else { continue };
                    let names: Vec<String> = keys.keys.iter().skip(1).map(|k| k.name.clone()).collect();
                    let slot = format!("KE{}", mesh.name);
                    if !shape_users.iter().any(|u| u.0 == mid) { shape_users.push((mid, slot.clone())); }
                    for (w, name) in names.iter().enumerate().take(width) {
                        push_curve(&mut curves, &format!("key_blocks[\"{}\"].value", escape(name)), 0, "", &slot, &times, fps, interpolation, cubic, &|k, part| raw(k, part)[w]);
                    }
                    continue;
                } else if let Some(&r) = bone_rig.get(&node) {
                    let rest = rigs[r].rest_local[&node];
                    let (_, rq, rt) = rest.to_scale_rotation_translation();
                    let (rq, rt) = (rq.as_quat().inverse(), rt.as_vec3());
                    let name = rigs[r].names[&node].clone();
                    let Some(armature) = rigs[r].object else { continue };
                    let property = match path { "translation" => "location", "rotation" => "rotation_quaternion", _ => "scale" };
                    data_path = format!("pose.bones[\"{}\"].{property}", escape(&name));
                    group = name;
                    obj = armature;
                    convert = match path {
                        "translation" => Box::new(move |v, tangent| (rq * (Vec3::new(v[0], v[1], v[2]) - if tangent { Vec3::ZERO } else { rt })).to_array().to_vec()),
                        "rotation" => Box::new(move |v, _| { let q = rq * Quat::from_xyzw(v[0], v[1], v[2], v[3]); vec![q.w, q.x, q.y, q.z] }),
                        _ => Box::new(|v, _| v.to_vec()),
                    };
                } else {
                    let Some(&target) = object_of.get(&node) else { continue };
                    let corrected = post.get(&node).copied().unwrap_or(false);
                    let property = match path { "translation" => "location", "rotation" => "rotation_quaternion", _ => "scale" };
                    data_path = property.to_string();
                    group = "Object Transforms".into();
                    obj = target;
                    convert = match path {
                        "translation" => Box::new(|v, _| conv_vec(Vec3::new(v[0], v[1], v[2])).to_array().to_vec()),
                        "rotation" => Box::new(move |v, _| { let mut q = conv_quat(Quat::from_xyzw(v[0], v[1], v[2], v[3])); if corrected { q *= correction; } vec![q.w, q.x, q.y, q.z] }),
                        _ => Box::new(|v, _| vec![v[0], v[2], v[1]]),
                    };
                }
                let slot = format!("OB{}", self.doc.objects.get(obj).map_or("", |o| &o.name));
                if !users.iter().any(|u| u.0 == obj) { users.push((obj, slot.clone())); }
                let mut values: Vec<[Vec<f32>; 3]> = (0..times.len()).map(|k| {
                    [if cubic { convert(raw(k, 0), true) } else { vec![] }, convert(raw(k, 1), false), if cubic { convert(raw(k, 2), true) } else { vec![] }]
                }).collect();
                if path == "rotation" {
                    // Keep neighbouring quaternions on the same side so interpolation takes the short way.
                    for k in 1..values.len() {
                        let dot: f32 = values[k][1].iter().zip(&values[k - 1][1]).map(|(a, b)| a * b).sum();
                        if dot < 0.0 { for part in &mut values[k] { for x in part { *x = -*x; } } }
                    }
                }
                for c in 0..values[0][1].len() {
                    push_curve(&mut curves, &data_path, c as u32, &group, &slot, &times, fps, interpolation, cubic, &|k, part| values[k][part][c]);
                }
            }
            if curves.is_empty() { continue; }
            let want = anim["name"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("Animation_{ai}"));
            let name = unique_name(&want, |s| self.doc.actions.iter().any(|a| a.1.name == s));
            let action = self.doc.actions.insert(Action { name, curves, frame_range: None, custom: CustomProps::new() });
            // The first animation that touches something is its active one, as in Blender.
            for (obj, slot) in users {
                if let Some(o) = self.doc.objects.get_mut(obj) && o.anim.action.is_none() { o.anim.action = Some(action); o.anim.action_slot = slot; }
            }
            for (mid, slot) in shape_users {
                if let Some(k) = self.doc.mesh_mut(mid).and_then(|m| m.shape_keys.as_mut()) && k.anim.action.is_none() { k.anim.action = Some(action); k.anim.action_slot = slot; }
            }
        }
        Ok(())
    }
}

fn escape(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"") }

#[allow(clippy::too_many_arguments)]
fn push_curve(curves: &mut Vec<FCurve>, path: &str, index: u32, group: &str, slot: &str, times: &[f32], fps: f32, interpolation: &str, cubic: bool, value: &dyn Fn(usize, usize) -> f32) {
    let frame = |k: usize| times[k] * fps;
    let keys = (0..times.len()).map(|k| {
        let (f, v) = (frame(k), value(k, 1));
        let before = if k > 0 { (frame(k - 1), value(k - 1, 1)) } else { (f - 1.0, v) };
        let after = if k + 1 < times.len() { (frame(k + 1), value(k + 1, 1)) } else { (f + 1.0, v) };
        let (mut left, mut right) = ([f - (f - before.0) / 3.0, v - (v - before.1) / 3.0], [f + (after.0 - f) / 3.0, v + (after.1 - v) / 3.0]);
        if cubic {
            // glTF tangents are per second of the segment they bound.
            left = [f - (f - before.0) / 3.0, v - value(k, 0) * (f - before.0) / fps / 3.0];
            right = [f + (after.0 - f) / 3.0, v + value(k, 2) * (after.0 - f) / fps / 3.0];
        }
        let handle = if cubic { "FREE" } else { "AUTO_CLAMPED" };
        Keyframe { frame: f, value: v, handle_left: left, handle_right: right, interpolation: interpolation.into(), easing: "AUTO".into(), handle_left_type: handle.into(), handle_right_type: handle.into(), ..Default::default() }
    }).collect();
    curves.push(FCurve { data_path: path.into(), array_index: index, group: group.into(), slot: slot.into(), extrapolation: "CONSTANT".into(), mute: false, keys, cycles: false, ..Default::default() });
}
