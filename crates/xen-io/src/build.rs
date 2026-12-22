//! Mesh assembly shared by the importers.
use rayon::prelude::*;
use crate::Axis;
use xen_core::{glam::Mat3, AttrData, Document, Domain, EvalScene, Id, Mat4, Mesh, Object, ObjectData, Result, Vec3};

/// Stores normals read from a file as custom normals (zero: automatic) and marks sharp the edges across which they differ,
/// which is how Blender's importers keep split normals.
pub(crate) fn set_file_normals(m: &mut Mesh, mut normals: Vec<Vec3>) -> Result<()> {
    for n in &mut normals { *n = n.try_normalize().unwrap_or(Vec3::ZERO); }
    let mut sharp = vec![false; m.edges_len()];
    let faces = m.corner_faces();
    // For each edge: the normals at (lower vertex, higher vertex) as the first face saw them.
    let mut first: Vec<Option<[Vec3; 2]>> = vec![None; m.edges_len()];
    for c in 0..m.corners_len() {
        let r = m.face(faces[c] as usize);
        let next = if c + 1 == r.end { r.start } else { c + 1 };
        let e = m.corner_edge[c] as usize;
        let (a, b) = if m.corner_vert[c] < m.corner_vert[next] { (c, next) } else { (next, c) };
        let here = [normals[a], normals[b]];
        match first[e] {
            None => first[e] = Some(here),
            Some(other) => sharp[e] |= here.iter().zip(&other).any(|(x, y)| x.distance_squared(*y) > 2e-5),
        }
    }
    m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(sharp))?;
    m.set_attr("sharp_face", Domain::Face, AttrData::Bool((0..m.faces_len()).map(|f| m.face_area(f) == 0.0).collect()))?; // as Blender, for faces without an area
    m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(normals))
}

/// What `Mesh::rebuild_edges` computes for a new mesh (the given loose edges first, then edges in corner order), by sorting
/// instead of hashing so that large imports use every core.
pub(crate) fn build_edges(m: &mut Mesh) {
    let key = |a: u32, b: u32| if a < b { (a as u64) << 32 | b as u64 } else { (b as u64) << 32 | a as u64 };
    let loose = m.edges.len();
    let mut next = vec![0u32; m.corner_vert.len()];
    for f in 0..m.faces_len() {
        let r = m.face(f);
        for c in r.clone() { next[c] = m.corner_vert[if c + 1 == r.end { r.start } else { c + 1 }]; }
    }
    // (vertex pair, where it was seen): loose edges come before corners.
    let mut uses: Vec<(u64, u32)> = m.edges.iter().map(|e| key(e[0], e[1])).chain(m.corner_vert.iter().zip(&next).map(|(&a, &b)| key(a, b))).zip(0u32..).collect();
    uses.par_sort_unstable();
    let mut first = vec![u32::MAX; uses.len()];
    let mut i = 0;
    while i < uses.len() {
        let at = uses[i].1;
        let mut j = i;
        while j < uses.len() && uses[j].0 == uses[i].0 { first[uses[j].1 as usize] = at; j += 1; }
        i = j;
    }
    let mut id = vec![0u32; uses.len()];
    let mut edges = Vec::with_capacity(uses.len() / 2 + loose);
    m.corner_edge = vec![0; m.corner_vert.len()];
    for (at, &f) in first.iter().enumerate() {
        if f as usize == at {
            id[at] = edges.len() as u32;
            edges.push(if at < loose { m.edges[at] } else { [m.corner_vert[at - loose], next[at - loose]] });
        }
        if at >= loose { m.corner_edge[at - loose] = id[f as usize]; }
    }
    m.edges = edges;
}

/// Marks the faces whose vertex set an earlier face already has. `corners(f)` are the vertices of face f.
pub(crate) fn duplicate_faces(n: usize, corners: impl Fn(usize) -> Vec<u32> + Sync) -> Vec<bool> {
    let hash = |v: &[u32]| v.iter().fold((0u64, 0u64), |a, &x| { let h = (x as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(31); (a.0.wrapping_add(h), a.1 ^ h.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)) });
    let mut keys: Vec<((u64, u64), u32)> = (0..n).into_par_iter().with_min_len(2048).map(|f| (hash(&corners(f)), f as u32)).collect();
    keys.par_sort_unstable();
    let mut dup = vec![false; n];
    for group in keys.chunk_by(|a, b| a.0 == b.0).filter(|g| g.len() > 1) {
        let mut seen: Vec<Vec<u32>> = vec![];
        for &(_, f) in group {
            let mut v = corners(f as usize);
            v.sort_unstable();
            if seen.contains(&v) { dup[f as usize] = true; } else { seen.push(v); }
        }
    }
    dup
}

/// Merges bit-identical points. Returns the unique points in order of first appearance and each input's new index.
pub(crate) fn merge_points(points: &[Vec3]) -> (Vec<Vec3>, Vec<u32>) {
    // Adding zero turns -0.0 into 0.0.
    let key = |p: &Vec3| [(p.x + 0.0).to_bits(), (p.y + 0.0).to_bits(), (p.z + 0.0).to_bits()];
    let mut sorted: Vec<([u32; 3], u32)> = points.par_iter().zip(0u32..points.len() as u32).map(|(p, i)| (key(p), i)).collect();
    sorted.par_sort_unstable();
    let mut first = vec![0u32; points.len()];
    for group in sorted.chunk_by(|a, b| a.0 == b.0) { for &(_, i) in group { first[i as usize] = group[0].1; } }
    let mut index = vec![0u32; points.len()];
    let mut unique = vec![];
    for i in 0..points.len() {
        let f = first[i] as usize;
        if f == i { index[i] = unique.len() as u32; unique.push(points[i]); } else { index[i] = index[f]; }
    }
    (unique, index)
}

/// Adds an imported mesh as an object with the file's axis conversion and scale in its transform.
pub(crate) fn add_imported(doc: &mut Document, name: &str, mesh: Mesh, axis: Mat3, scale: f32) -> Id<Object> {
    let mesh = doc.add_mesh(mesh);
    let id = doc.add_object(name, ObjectData::Mesh(mesh));
    if let Some(o) = doc.objects.get_mut(id) { o.trs.set_matrix(&(Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_mat3(axis))); }
    id
}

/// The listed mesh instances with the matrix that takes each into file space.
pub(crate) fn instances<'a>(eval: &'a EvalScene, objects: &[Id<Object>], apply_modifiers: bool, forward: Axis, up: Axis, scale: f32) -> Result<Vec<(&'a Mesh, Mat4)>> {
    let to_file = Mat4::from_mat3(crate::util::axis_matrix(forward, up)?.transpose()) * Mat4::from_scale(Vec3::splat(scale));
    let mut out = vec![];
    for &id in objects {
        let Some(i) = eval.instances.iter().find(|i| i.object == id) else { continue };
        let stored = eval.doc.objects.get(id).and_then(|o| match o.data { ObjectData::Mesh(m) => eval.doc.mesh(m), _ => None });
        let mesh: &Mesh = match stored { Some(m) if !apply_modifiers => m, _ => &i.mesh };
        out.push((mesh, to_file * i.matrix));
    }
    Ok(out)
}
