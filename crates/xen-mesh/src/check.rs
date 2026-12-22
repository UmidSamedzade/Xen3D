//! Mesh lint.
use crate::{ops, query::Bvh};
use rayon::prelude::*;
use serde::Serialize;
use xen_core::*;

const SHOW: usize = 32;
/// `*_at` lists hold the first few offending element indices.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LintReport {
    pub verts: usize, pub edges: usize, pub faces: usize, pub tris: usize, pub ngons: usize,
    pub open_edges: usize, pub open_edges_at: Vec<u32>, pub non_manifold_edges: usize, pub non_manifold_edges_at: Vec<u32>,
    pub inconsistent_edges: usize, pub inconsistent_edges_at: Vec<u32>, /// Closed islands whose faces point in, though no other island encloses them.
    pub inverted_shells: usize,
    pub zero_area_faces: usize, pub zero_area_faces_at: Vec<u32>, pub duplicate_verts: usize, pub duplicate_verts_at: Vec<u32>, pub duplicate_faces: usize, pub duplicate_faces_at: Vec<u32>,
    /// Pairs of faces that cross.
    pub self_intersections: usize, pub self_intersections_at: Vec<[u32; 2]>,
    pub loose_verts: usize, pub loose_edges: usize, pub islands: usize, pub closed: bool,
    pub volume: f64, pub area: f64, pub bounds: Option<[[f32; 3]; 2]>,
    /// Plain sentences, worst first; empty: clean.
    pub problems: Vec<String>,
}
fn pick(it: impl Iterator<Item = bool>) -> (usize, Vec<u32>) { let (mut n, mut l) = (0, vec![]); for (i, b) in it.enumerate() { if b { n += 1; if l.len() < SHOW { l.push(i as u32); } } } (n, l) }
pub fn lint(m: &Mesh) -> LintReport {
    let mut r = LintReport { verts: m.verts_len(), edges: m.edges_len(), faces: m.faces_len(), tris: m.corners_len().saturating_sub(2 * m.faces_len()), ngons: m.iter_faces().filter(|f| f.len() > 4).count(), ..Default::default() };
    if m.positions.iter().any(|p| !p.is_finite()) { r.problems.push("some vertices are not finite numbers; nothing else was checked".into()); return r; } r.bounds = m.bounds().map(|(a, b)| [a.to_array(), b.to_array()]);
    let ec = m.edge_corners(); let face = m.corner_faces(); let one_way = |c: [u32; 2]| m.corner_vert[c[0] as usize] == m.corner_vert[c[1] as usize];
    (r.open_edges, r.open_edges_at) = pick(ec.iter().map(|x| x.1 == 1)); (r.non_manifold_edges, r.non_manifold_edges_at) = pick(ec.iter().map(|x| x.1 > 2)); (r.inconsistent_edges, r.inconsistent_edges_at) = pick(ec.iter().map(|x| x.1 == 2 && one_way(x.0))); (r.loose_edges, _) = pick(ec.iter().map(|x| x.1 == 0));
    let mut on = vec![false; r.verts]; for e in &m.edges { for v in e { on[*v as usize] = true; } } r.loose_verts = on.iter().filter(|x| !**x).count();
    // Thin to the point of vanishing, against the face's own size.
    let areas: Vec<(f64, bool)> = (0..r.faces).into_par_iter().with_min_len(1024).map(|f| { let v = m.face_verts(f); let l = (0..v.len()).map(|i| m.positions[v[i] as usize].distance_squared(m.positions[v[(i + 1) % v.len()] as usize])).fold(0f32, f32::max) as f64; let a = m.face_area(f); (a, a <= l * 1e-7) }).collect(); r.area = areas.iter().map(|a| a.0).sum(); (r.zero_area_faces, r.zero_area_faces_at) = pick(areas.iter().map(|a| a.1));
    let size = m.bounds().map(|(a, b)| (b - a).max_element()).unwrap_or(0.0); let d = ops::find_doubles(m, None, size * 1e-7); (r.duplicate_verts, r.duplicate_verts_at) = pick(d.iter().enumerate().map(|(i, t)| i as u32 != *t));
    { let mut key: Vec<(u64, u32)> = (0..r.faces).into_par_iter().with_min_len(1024).map(|f| (m.face_verts(f).iter().map(|&v| { let x = (d[v as usize] as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15); (x ^ (x >> 31)).wrapping_mul(0xD6E8_FEB8_6659_FD93) }).fold(0u64, u64::wrapping_add), f as u32)).collect(); key.par_sort_unstable();
      let set = |f: u32| { let mut v: Vec<u32> = m.face_verts(f as usize).iter().map(|&v| d[v as usize]).collect(); v.sort_unstable(); v }; let mut dup = vec![false; r.faces]; for w in key.windows(2) { if w[0].0 == w[1].0 && set(w[0].1) == set(w[1].1) { dup[w[1].1 as usize] = true; } } (r.duplicate_faces, r.duplicate_faces_at) = pick(dup.into_iter()); }
    // Islands over shared edges; a closed one has a volume with a sign.
    let mut p: Vec<u32> = (0..r.faces as u32).collect(); for (c, n) in &ec { if *n >= 2 { ops::union(&mut p, face[c[0] as usize], face[c[1] as usize]); } } for (c, e) in m.corner_edge.iter().enumerate() { if ec[*e as usize].1 > 2 { ops::union(&mut p, face[c], face[ec[*e as usize].0[0] as usize]); } }
    let root: Vec<u32> = (0..r.faces as u32).map(|f| ops::root(&mut p, f)).collect(); let mut open = vec![false; r.faces]; for (c, n) in &ec { if *n > 0 && (*n != 2 || one_way(*c)) { open[root[face[c[0] as usize] as usize] as usize] = true; } } r.islands = root.iter().enumerate().filter(|(i, r)| *i as u32 == **r).count();
    r.closed = r.faces > 0 && r.open_edges == 0 && r.non_manifold_edges == 0; let o = m.positions.first().map(|p| p.as_dvec3()).unwrap_or_default(); let mut vol = vec![0f64; r.faces]; for f in 0..r.faces { let v = m.face_verts(f); let q = |i: usize| m.positions[v[i] as usize].as_dvec3() - o; let a = q(0); for i in 1..v.len() - 1 { vol[root[f] as usize] += a.dot(q(i).cross(q(i + 1))) / 6.0; } } r.volume = vol.iter().sum();
    let tree = Bvh::new(m); let hits = tree.self_crossings(); r.self_intersections = hits.len(); r.self_intersections_at = hits.iter().take(SHOW).map(|x| [x.0, x.1]).collect();
    let back: Vec<u32> = (0..r.faces as u32).filter(|&f| root[f as usize] == f && !open[f as usize] && vol[f as usize] < 0.0).collect();
    r.inverted_shells = back.par_iter().filter(|&&f| { let v = m.face_verts(f as usize); let c = v.iter().map(|&v| m.positions[v as usize]).sum::<Vec3>() / v.len() as f32; let mut n = std::collections::HashMap::new(); for h in tree.ray_all(c, Vec3::new(0.577_213, 0.314_159, 0.753_1), f32::INFINITY) { let i = root[h.face as usize]; if i != f && !open[i as usize] { *n.entry(i).or_insert(0u32) += 1; } } n.values().all(|k| k % 2 == 0) }).count();
    let mut say = |n: usize, one: &str, many: &str, fix: &str| if n > 0 { r.problems.push(if n == 1 { format!("1 {one}{fix}") } else { format!("{n} {many}{fix}") }); };
    say(r.non_manifold_edges, "edge is", "edges are", " shared by more than two faces"); say(r.inverted_shells, "closed part faces", "closed parts face", " inward; run recalc_face_normals"); say(r.inconsistent_edges, "edge joins", "edges join", " faces wound opposite ways; run recalc_face_normals"); say(r.self_intersections, "pair of faces crosses", "pairs of faces cross", "; unite the parts with a boolean if that is not meant"); say(r.open_edges, "edge is", "edges are", " open: the mesh is not a closed solid"); say(r.duplicate_faces, "face repeats", "faces repeat", " another; run remove_doubles"); say(r.duplicate_verts, "vertex sits", "vertices sit", " on another; run remove_doubles"); say(r.zero_area_faces, "face has", "faces have", " no area; run dissolve_degenerate"); say(r.loose_edges, "edge has", "edges have", " no face"); say(r.loose_verts, "vertex has", "vertices have", " no edge");
    r
}
