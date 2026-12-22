//! Mesh data, kept in the file's order.
use super::tree::{Kind, Tree};
use super::{FbxImport, object::custom_props};
use std::collections::{BTreeMap, HashMap, HashSet};
use xen_core::glam::{Vec2, Vec3};
use xen_core::{AttrData, Attribute, Document, Domain, Id, Material, Mesh, Result, ShapeKey, ShapeKeys};
use std::sync::Arc;

pub(crate) struct MeshData {
    pub id: Id<Arc<Mesh>>,
}

fn srgb_byte(v: f64) -> u8 { (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 }
fn v3(v: ufbx::Vec3) -> Vec3 { Vec3::new(v.x as f32, v.y as f32, v.z as f32) }

struct Job<'a> { id: u32, mesh: &'a ufbx::Mesh, slots: Vec<Option<Id<Material>>> }
// SAFETY: a loaded ufbx scene is immutable and ufbx allows reading it from any thread; the Rust binding only lacks
// the marker traits because it holds raw pointers. The jobs never outlive the scene borrowed by `import`.
unsafe impl Send for Job<'_> {}

/// By ufbx mesh typed id.
pub(crate) fn import(doc: &mut Document, scene: &ufbx::Scene, tree: &Tree, materials: &HashMap<u32, Id<Material>>, opt: &FbxImport) -> Result<HashMap<u32, MeshData>> {
    // The first node using a mesh decides its material slots, in scene order.
    let mut wanted: Vec<(u32, usize)> = vec![];
    let mut seen = HashSet::new();
    for n in &tree.nodes {
        if n.kind != Kind::Mesh { continue; }
        let Some(src) = n.src else { continue };
        if let Some(m) = &scene.nodes[src].mesh && seen.insert(m.element.typed_id) { wanted.push((m.element.typed_id, src)); }
    }
    let jobs: Vec<Job> = wanted.iter().map(|&(mid, src)| {
        let slots = scene.nodes[src].materials.iter().map(|m| materials.get(&m.element.typed_id).copied()).collect();
        Job { id: mid, mesh: &scene.meshes[mid as usize], slots }
    }).collect();
    let bake = opt.bake_space_transform.then(|| tree.global.as_mat4());
    let built: Vec<(u32, Mesh)> = {
        use rayon::prelude::*;
        jobs.into_par_iter().map(|j| (j.id, { let mut mesh = convert(j.mesh, j.slots, opt);
            if let Some(m) = &bake { mesh.transform(m); }
            mesh })).collect()
    };
    Ok(built.into_iter().map(|(mid, mesh)| (mid, MeshData { id: doc.add_mesh(mesh) })).collect())
}

fn convert(src: &ufbx::Mesh, slots: Vec<Option<Id<Material>>>, opt: &FbxImport) -> Mesh {
    let nv = src.vertices.len();
    let mut m = Mesh { name: if src.element.name.is_empty() { "Mesh".to_string() } else { src.element.name.to_string() }, face_offsets: vec![0], ..Default::default() };
    m.positions = src.vertices.iter().map(|&p| { let p = v3(p); if p.is_finite() { p } else { Vec3::ZERO } }).collect();

    // Faces that are not valid polygons are dropped, as Blender's mesh validation does.
    let vertex_indices: &[u32] = &src.vertex_indices;
    let total = vertex_indices.len();
    let mut corner: Vec<usize> = Vec::with_capacity(total);
    let mut faces: Vec<usize> = Vec::with_capacity(src.faces.len());
    let mut stamp = vec![u32::MAX; nv];
    let mut unique: HashSet<Vec<u32>> = HashSet::with_capacity(src.faces.len());
    for (f, face) in src.faces.iter().enumerate() {
        let (a, n) = (face.index_begin as usize, face.num_indices as usize);
        if n < 3 || a + n > total { continue; }
        let ok = vertex_indices[a..a + n].iter().all(|&v| {
            let v = v as usize;
            v < nv && std::mem::replace(&mut stamp[v], f as u32) != f as u32
        });
        if !ok { continue; }
        let mut verts: Vec<u32> = vertex_indices[a..a + n].to_vec();
        verts.sort_unstable();
        if !unique.insert(verts) { continue; }
        corner.extend(a..a + n);
        m.corner_vert.extend_from_slice(&vertex_indices[a..a + n]);
        m.face_offsets.push(m.corner_vert.len() as u32);
        faces.push(f);
    }

    // Edges: the file's own list, in its order; without one, the order Blender's edge calculation gives.
    let mut file_edge: Vec<usize> = vec![];
    if !src.edges.is_empty() {
        let mut have = HashSet::with_capacity(src.edges.len());
        for (i, e) in src.edges.iter().enumerate() {
            let (Some(&a), Some(&b)) = (src.vertex_indices.get(e.a as usize), src.vertex_indices.get(e.b as usize)) else { continue };
            if a == b || a as usize >= nv || b as usize >= nv || !have.insert((a.min(b), a.max(b))) { continue; }
            m.edges.push([a, b]);
            file_edge.push(i);
        }
    } else {
        // Blender hashes edges into one map (8 for big meshes) by the lower vertex and concatenates them.
        let maps = if faces.len() < 1000 { 1u32 } else { 8 };
        let mut buckets: Vec<Vec<[u32; 2]>> = vec![vec![]; maps as usize];
        let mut have = HashSet::with_capacity(m.corner_vert.len());
        for f in 0..faces.len() {
            let v = m.face_verts(f);
            let n = v.len();
            for k in 0..n {
                let (a, b) = (v[(k + n - 1) % n], v[k]);
                let e = [a.min(b), a.max(b)];
                if have.insert(e) { buckets[(e[0] & (maps - 1)) as usize].push(e); }
            }
        }
        m.edges = buckets.concat();
    }
    m.rebuild_edges();

    let corners = |values: &dyn Fn(usize) -> Vec3| -> Vec<Vec3> { corner.iter().map(|&i| values(i)).collect() };

    for set in src.uv_sets.iter() {
        let a = &set.vertex_uv;
        if !a.exists { continue; }
        let base = if set.name.is_empty() { "UVMap".to_string() } else { set.name.to_string() };
        let name = xen_core::unique_name(&base, |s| m.attributes.contains_key(s));
        let data: Vec<Vec2> = corner.iter().map(|&c| a.indices.get(c).and_then(|&k| a.values.get(k as usize)).map(|v| Vec2::new(v.x as f32, v.y as f32)).filter(|v| v.is_finite()).unwrap_or_default()).collect();
        m.attributes.insert(name.clone(), Attribute { domain: Domain::Corner, data: AttrData::Float2(data) });
        m.uv_maps.push(name);
    }

    if opt.colors_type != "NONE" {
        for set in src.color_sets.iter() {
            let a = &set.vertex_color;
            if !a.exists { continue; }
            let base = if set.name.is_empty() { "Attribute".to_string() } else { set.name.to_string() };
            let name = xen_core::unique_name(&base, |s| m.attributes.contains_key(s));
            let value = |c: usize| a.indices.get(c).and_then(|&k| a.values.get(k as usize)).map(|v| [v.x, v.y, v.z, v.w]).unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let data = if opt.colors_type == "SRGB" {
                AttrData::ByteColor(corner.iter().map(|&c| value(c).map(srgb_byte)).collect())
            } else {
                AttrData::Color(corner.iter().map(|&c| value(c).map(|x| x as f32)).collect())
            };
            m.attributes.insert(name.clone(), Attribute { domain: Domain::Corner, data });
            m.active_color.get_or_insert(name);
        }
    }

    m.materials = slots;
    if !m.materials.is_empty() && src.face_material.len() >= src.faces.len() {
        let last = m.materials.len() as u32 - 1;
        let data: Vec<i32> = faces.iter().map(|&f| src.face_material[f].min(last) as i32).collect();
        m.attributes.insert("material_index".into(), Attribute { domain: Domain::Face, data: AttrData::Int(data) });
    }

    let has_face_smoothing = src.face_smoothing.len() >= src.faces.len() && !src.faces.is_empty();
    if has_face_smoothing {
        let data: Vec<bool> = faces.iter().map(|&f| !src.face_smoothing[f]).collect();
        if data.iter().any(|&x| x) { m.attributes.insert("sharp_face".into(), Attribute { domain: Domain::Face, data: AttrData::Bool(data) }); }
    }
    let mut sharp = vec![false; m.edges.len()];
    let has_edge_smoothing = !src.edges.is_empty() && src.edge_smoothing.len() >= src.edges.len();
    if has_edge_smoothing {
        for (k, &i) in file_edge.iter().enumerate() { sharp[k] = !src.edge_smoothing[i]; }
    }
    if !src.edges.is_empty() && src.edge_crease.len() >= src.edges.len() {
        let mut data = vec![0.0f32; m.edges.len()];
        for (k, &i) in file_edge.iter().enumerate() { data[k] = (src.edge_crease[i] as f32).clamp(0.0, 1.0); }
        if data.iter().any(|&x| x > 0.0) { m.attributes.insert("crease_edge".into(), Attribute { domain: Domain::Edge, data: AttrData::Float(data) }); }
    }

    let n = &src.vertex_normal;
    if opt.use_custom_normals && n.exists && !src.generated_normals {
        let data = corners(&|c| n.indices.get(c).and_then(|&k| n.values.get(k as usize)).map(|&v| v3(v).normalize_or_zero()).filter(|v| v.is_finite()).unwrap_or(Vec3::ZERO));
        // Setting custom normals in Blender also marks the edges where they split.
        mark_split_edges(&m, &data, &mut sharp);
        m.attributes.insert("custom_normal".into(), Attribute { domain: Domain::Corner, data: AttrData::Float3(data) });
    }
    if sharp.iter().any(|&x| x) { m.attributes.insert("sharp_edge".into(), Attribute { domain: Domain::Edge, data: AttrData::Bool(sharp) }); }

    shape_keys(&mut m, src);
    if opt.use_custom_props { m.custom = custom_props(&src.element.props, opt); }
    m
}

fn mark_split_edges(m: &Mesh, normals: &[Vec3], sharp: &mut [bool]) {
    let ec = m.edge_corners();
    let faces = m.corner_faces();
    let next = |c: usize| { let r = m.face(faces[c] as usize); if c + 1 == r.end { r.start } else { c + 1 } };
    let same = |a: usize, b: usize| normals[a].dot(normals[b]) > 1.0 - 1e-4 || normals[a] == Vec3::ZERO || normals[b] == Vec3::ZERO;
    for (e, (c, n)) in ec.iter().enumerate() {
        if *n != 2 { continue; }
        let (a, b) = (c[0] as usize, c[1] as usize);
        // Neighbours with opposite winding can never share a smooth fan.
        if m.corner_vert[a] == m.corner_vert[b] || !same(a, next(b)) || !same(next(a), b) { sharp[e] = true; }
    }
}

fn shape_keys(m: &mut Mesh, src: &ufbx::Mesh) {
    let mut keys: Vec<ShapeKey> = vec![];
    let mut groups: BTreeMap<String, Vec<(u32, f32)>> = BTreeMap::new();
    for d in &src.blend_deformers {
        for ch in &d.channels {
            for kf in ch.keyframes.iter() {
                let shape = &kf.shape;
                let mut positions = m.positions.clone();
                let weighted = shape.offset_weights.len() == shape.offset_vertices.len() && shape.offset_weights.iter().any(|&w| (w - 1.0).abs() > 1e-6);
                let name = xen_core::unique_name(&shape.element.name, |s| s == "Basis" || keys.iter().any(|k| k.name == s));
                for (i, (&v, o)) in shape.offset_vertices.iter().zip(shape.position_offsets.iter()).enumerate() {
                    let Some(p) = positions.get_mut(v as usize) else { continue };
                    let o = v3(*o);
                    if o.is_finite() { *p += o; }
                    if weighted { groups.entry(name.clone()).or_default().push((v, shape.offset_weights[i] as f32)); }
                }
                // ufbx already turns DeformPercent into a 0..1 weight.
                let value = (ch.weight as f32).clamp(0.0, 1.0);
                keys.push(ShapeKey { name: name.clone(), value, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: if weighted { name } else { String::new() }, positions });
            }
        }
    }
    if keys.is_empty() { return; }
    for (name, list) in groups {
        let g = m.vertex_groups.len() as u16;
        m.vertex_groups.push(name);
        if m.weights.is_empty() { m.weights.resize(m.positions.len(), Default::default()); }
        for (v, w) in list { if let Some(x) = m.weights.get_mut(v as usize) { x.push((g, w)); } }
    }
    keys.insert(0, ShapeKey { name: "Basis".into(), value: 0.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: m.positions.clone() });
    m.shape_keys = Some(ShapeKeys { relative: true, eval_time: 0.0, keys, anim: Default::default() });
}
