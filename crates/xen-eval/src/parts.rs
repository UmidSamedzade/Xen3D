//! Meshes put together from pieces of another: copies for particles, faces that fly apart.
use xen_core::*;
/// A mesh whose vertices, edges, faces and corners are taken from `m` by number, with all their data.
fn from(m: &Mesh, v: &[u32], e: &[u32], edges: Vec<[u32; 2]>, f: &[u32], c: &[u32], corner_vert: Vec<u32>) -> Mesh {
    let mut o = Mesh { name: m.name.clone(), materials: m.materials.clone(), vertex_groups: m.vertex_groups.clone(), uv_maps: m.uv_maps.clone(), active_uv: m.active_uv, ..Default::default() }; o.positions = v.iter().map(|i| m.positions[*i as usize]).collect(); if !m.weights.is_empty() { o.weights = v.iter().map(|i| m.weights.get(*i as usize).cloned().unwrap_or_default()).collect(); } o.edges = edges; o.corner_vert = corner_vert;
    o.face_offsets = Vec::with_capacity(f.len() + 1); o.face_offsets.push(0); for i in f { let n = m.face(*i as usize).len() as u32; o.face_offsets.push(o.face_offsets[o.face_offsets.len() - 1] + n); }
    for (k, a) in &m.attributes { let by = match a.domain { Domain::Point => v, Domain::Edge => e, Domain::Face => f, Domain::Corner => c }; o.attributes.insert(k.clone(), Attribute { domain: a.domain, data: a.data.gather(by) }); } o.rebuild_edges(); o
}
/// The mesh once for every matrix.
pub fn repeat(m: &Mesh, at: &[Mat4]) -> Mesh {
    let (nv, ne, nf, nc) = (m.verts_len() as u32, m.edges_len() as u32, m.faces_len() as u32, m.corners_len() as u32); let k = at.len() as u32; let all = |n: u32| (0..k).flat_map(move |_| 0..n).collect::<Vec<u32>>();
    let mut o = from(m, &all(nv), &all(ne), (0..k).flat_map(|i| m.edges.iter().map(move |e| e.map(|v| v + i * nv))).collect(), &all(nf), &all(nc), (0..k).flat_map(|i| m.corner_vert.iter().map(move |v| v + i * nv)).collect()); if nv > 0 { for (p, a) in o.positions.chunks_mut(nv as usize).zip(at) { for p in p { *p = a.transform_point3(*p); } } } o
}
/// Some of the faces; a vertex that faces of several groups share becomes one for each. Gives the group of every new vertex.
pub fn pieces(m: &Mesh, keep: &[usize], group: &[u32]) -> (Mesh, Vec<u32>) {
    let mut seen: std::collections::HashMap<(u32, u32), u32> = Default::default(); let (mut v, mut g, mut cv, mut c) = (vec![], vec![], vec![], vec![]); for (f, k) in keep.iter().zip(group) { for i in m.face(*f) { let x = m.corner_vert[i]; cv.push(*seen.entry((x, *k)).or_insert_with(|| { v.push(x); g.push(*k); v.len() as u32 - 1 })); c.push(i as u32); } }
    let old: std::collections::HashMap<[u32; 2], u32> = m.edges.iter().enumerate().map(|(i, e)| ([e[0].min(e[1]), e[0].max(e[1])], i as u32)).collect(); let mut have: std::collections::HashSet<[u32; 2]> = Default::default(); let (mut e, mut edges) = (vec![], vec![]); let mut at = 0; for f in keep { let n = m.face(*f).len(); for i in 0..n { let (a, b) = (cv[at + i], cv[at + (i + 1) % n]); let k = [a.min(b), a.max(b)]; if have.insert(k) { let (x, y) = (v[a as usize], v[b as usize]); edges.push(k); e.push(old.get(&[x.min(y), x.max(y)]).copied().unwrap_or(0)); } } at += n; }
    let f: Vec<u32> = keep.iter().map(|x| *x as u32).collect(); (from(m, &v, &e, edges, &f, &c, cv), g)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_and_pieces_are_sound_meshes() {
        let mut m = Mesh::from_polygons("m", vec![Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 1.0, 0.0)], &[], [vec![0u32, 1, 2, 3], vec![1, 4, 5, 2]]).unwrap(); m.set_uv("UV", (0..8).map(|i| Vec2::splat(i as f32)).collect()).unwrap(); m.rebuild_edges();
        let r = repeat(&m, &[Mat4::IDENTITY, Mat4::from_translation(Vec3::Z)]); r.validate().unwrap(); assert_eq!((r.verts_len(), r.edges_len(), r.faces_len()), (12, 14, 4)); assert_eq!(r.positions[6], Vec3::Z); assert_eq!(r.uv("UV").unwrap()[9], Vec2::ONE);
        let (p, g) = pieces(&m, &[0, 1], &[0, 1]); p.validate().unwrap(); assert_eq!((p.verts_len(), p.edges_len(), g.iter().filter(|x| **x == 1).count()), (8, 8, 4)); let (p, _) = pieces(&m, &[0, 1], &[3, 3]); assert_eq!((p.verts_len(), p.edges_len()), (6, 7));
    }
}
