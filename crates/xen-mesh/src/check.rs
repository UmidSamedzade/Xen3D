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
    /// Smallest angle of any triangle, in degrees; `thin_tris` are under 3. Long strips that bend, as on a rod, are thin and harmless. `sliver_tris` are not: needles under 0.5 in a flat face, or under 1 with a blunt corner, shade, unwrap and deform badly.
    pub thinnest_angle: Option<f32>, pub thin_tris: usize, pub sliver_tris: usize, pub sliver_faces_at: Vec<u32>,
    /// Vertices that a file format doubled at hard edges and UV seams, and the sharpest such edge in degrees (`lint_split`).
    pub split_verts: usize, pub sharpest_split: Option<f32>,
    /// Not wrong, but worth a look; they do not fail a check.
    pub warnings: Vec<String>,
    /// Plain sentences, worst first; empty: clean.
    pub problems: Vec<String>,
}
fn pick(it: impl Iterator<Item = bool>) -> (usize, Vec<u32>) { let (mut n, mut l) = (0, vec![]); for (i, b) in it.enumerate() { if b { n += 1; if l.len() < SHOW { l.push(i as u32); } } } (n, l) }
/// As `lint`, for a mesh out of a game format. These store a vertex once for each normal and UV that it has, so a closed solid arrives open at every hard
/// edge: vertices in one place count as one, and the report says how many were doubled.
pub fn lint_split(m: &Mesh) -> LintReport {
    let r = lint(m); if r.open_edges == 0 { return r; }
    let size = m.bounds().map(|(a, b)| (b - a).max_element()).unwrap_or(0.0); let d = size * 1e-8; let mut w = m.clone();
    let split_verts = match ops::remove_doubles(&mut w, None, d) { Ok(n) if n > 0 => n, _ => return r };
    let mut q = lint(&w); if q.open_edges >= r.open_edges { return r; }
    let to = ops::find_doubles(m, None, d); let face = m.corner_faces(); let normals = m.face_normals(); let mut sides: std::collections::HashMap<(u32, u32), u32> = Default::default(); let mut sharpest = 0f32;
    for (e, (c, n)) in m.edges.iter().zip(m.edge_corners()) { if n != 1 { continue; } let (a, b) = (to[e[0] as usize], to[e[1] as usize]); let f = face[c[0] as usize]; if let Some(g) = sides.insert((a.min(b), a.max(b)), f) { sharpest = sharpest.max(normals[f as usize].angle_between(normals[g as usize]).to_degrees()); } }
    q.split_verts = split_verts; q.sharpest_split = Some(sharpest); q
}
/// Faces whose triangles share an inner edge with another face, or run along an edge of the mesh: closed as polygons, but not as triangles in a file.
pub fn shared_diagonals(m: &Mesh) -> Vec<u32> {
    let mut seen: std::collections::HashMap<(u32, u32), u32> = Default::default(); let edges: std::collections::HashSet<(u32, u32)> = m.edges.iter().map(|e| (e[0].min(e[1]), e[0].max(e[1]))).collect(); let mut out = std::collections::BTreeSet::new();
    for t in m.loop_tris() {
        let r = m.face(t.face as usize); if r.len() < 4 { continue; } let n = r.len() as u32; let s = r.start as u32;
        for i in 0..3 { let (c, d) = (t.corners[i] - s, t.corners[(i + 1) % 3] - s); if (c + 1) % n == d || (d + 1) % n == c { continue; }
            let (a, b) = (m.corner_vert[(s + c) as usize], m.corner_vert[(s + d) as usize]); let k = (a.min(b), a.max(b)); if edges.contains(&k) { out.insert(t.face); }
            match seen.get(&k) { Some(&f) if f != t.face => { out.insert(f); out.insert(t.face); } _ => { seen.insert(k, t.face); } } }
    }
    out.into_iter().collect()
}
/// Corners of a triangle or quad in degrees.
fn corners(p: &[glam::DVec3]) -> impl Iterator<Item = f64> + '_ { let n = p.len(); (0..n).map(move |i| { let (a, b) = (p[(i + n - 1) % n] - p[i], p[(i + 1) % n] - p[i]); a.cross(b).length().atan2(a.dot(b)).to_degrees() }) }
/// Finds thin triangles and tells slivers from the long strips of rods, bevels and poles.
fn thin(m: &Mesh, ec: &[([u32; 2], u32)], face: &[u32], r: &mut LintReport) {
    let at = |c: u32| m.positions[m.corner_vert[c as usize] as usize].as_dvec3(); let normal = |f: u32| { let v = m.face_verts(f as usize); xen_core::newell(v.iter().map(|&v| m.positions[v as usize])).normalize_or_zero() };
    let beside = |c: usize| { let (k, n) = ec[m.corner_edge[c] as usize]; if n != 2 { return None; } Some(if k[0] as usize == c { k[1] } else { k[0] }) };
    let found: Vec<(f64, u32, bool)> = m.loop_tris().par_iter().with_min_len(1024).filter_map(|t| {
        let p = t.corners.map(at); let least = corners(&p).fold(180.0, f64::min); if least >= 1.0 { return Some((least, t.face, false)).filter(|x| x.0.is_finite()); }
        let f = t.face as usize; let k = m.face(f); let n = k.len(); if n > 4 { return Some((least, t.face, true)); }
        // The strip it belongs to: its quad, or the two triangles that were one, as corners in order.
        let mut strip: Vec<u32> = (k.start as u32..k.end as u32).collect(); let mut other = f as u32;
        if n == 3 { let len = |c: u32| { let i = (c as usize - k.start + 1) % 3 + k.start; at(c).distance_squared(at(i as u32)) }; let long = strip.iter().copied().max_by(|a, b| len(*a).total_cmp(&len(*b))).unwrap_or(k.start as u32);
            if let Some(b) = beside(long as usize) { let g = face[b as usize] as usize; let gk = m.face(g); if gk.len() == 3 && normal(g as u32).dot(normal(f as u32)) > 0.99999 { let tip = gk.start as u32 + (b - gk.start as u32 + 2) % 3; let i = strip.iter().position(|c| *c == long).unwrap_or(0); let mut q = strip.clone(); q.insert(i + 1, tip); let pts: Vec<_> = q.iter().map(|c| at(*c)).collect(); if corners(&pts).all(|a| a < 135.0) { strip = q; other = g as u32; } } } }
        let pts: Vec<_> = strip.iter().map(|c| at(*c)).collect(); let blunt = corners(&pts).any(|a| a > 135.0);
        // Its two long edges, and whether the surface bends at one of them.
        let own = normal(f as u32); let size = pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| a.distance(*b)).fold(0.0, f64::max);
        let bends = [f as u32, other].iter().any(|&g| m.face(g as usize).any(|c| { let e = m.edges[m.corner_edge[c] as usize]; m.positions[e[0] as usize].as_dvec3().distance(m.positions[e[1] as usize].as_dvec3()) > size * 0.5 && beside(c).is_some_and(|b| { let h = face[b as usize]; h != f as u32 && h != other && normal(h).angle_between(own).to_degrees() > 0.2 }) }));
        // A quad strip that bends is as it should be, however skewed; one in a flat face is worth a word when it is a needle.
        Some((least, t.face, if bends { blunt && n == 3 } else { least < 0.5 || blunt }))
    }).collect();
    r.thinnest_angle = found.iter().map(|x| x.0).min_by(f64::total_cmp).map(|x| x as f32); r.thin_tris = found.iter().filter(|x| x.0 < 3.0).count(); r.sliver_tris = found.iter().filter(|x| x.2).count();
    let mut l: Vec<(f64, u32)> = found.iter().filter(|x| x.2).map(|x| (x.0, x.1)).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0)); let worst = l.first().map(|x| x.0).unwrap_or(0.0); let mut l: Vec<u32> = l.into_iter().map(|x| x.1).collect(); let mut had = std::collections::HashSet::new(); l.retain(|f| had.insert(*f)); l.truncate(SHOW); r.sliver_faces_at = l;
    if r.sliver_tris > 0 { r.warnings.push(format!("{} sliver triangle{}, the thinnest {worst:.2} degrees, first in face {}: harmless in a face that stays flat, bad for bending, smooth shading and UVs; xen3d.mesh.plate makes even faces", r.sliver_tris, if r.sliver_tris == 1 { "" } else { "s" }, r.sliver_faces_at[0])); }
}
pub fn lint(m: &Mesh) -> LintReport {
    let mut r = LintReport { verts: m.verts_len(), edges: m.edges_len(), faces: m.faces_len(), tris: m.corners_len().saturating_sub(2 * m.faces_len()), ngons: m.iter_faces().filter(|f| f.len() > 4).count(), ..Default::default() };
    if m.positions.iter().any(|p| !p.is_finite()) { let i = m.positions.iter().position(|p| !p.is_finite()).unwrap_or(0); r.problems.push(format!("some vertices are not finite numbers, the first is {i}; nothing else was checked, and it cannot be saved")); return r; } r.bounds = m.bounds().map(|(a, b)| [a.to_array(), b.to_array()]);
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
    thin(m, &ec, &face, &mut r);
    let mut say = |n: usize, one: &str, many: &str, fix: &str| if n > 0 { r.problems.push(if n == 1 { format!("1 {one}{fix}") } else { format!("{n} {many}{fix}") }); };
    say(r.non_manifold_edges, "edge is", "edges are", " shared by more than two faces"); say(r.inverted_shells, "closed part faces", "closed parts face", " inward; run recalc_face_normals"); say(r.inconsistent_edges, "edge joins", "edges join", " faces wound opposite ways; run recalc_face_normals"); let place = r.self_intersections_at.first().map(|p| { let v = m.face_verts(p[0] as usize); let c = v.iter().map(|&v| m.positions[v as usize]).sum::<Vec3>() / v.len() as f32; format!(", first near ({:.4}, {:.4}, {:.4}), faces {} and {}{}", c.x, c.y, c.z, p[0], p[1], if r.islands > 1 { "; pieces of this mesh run into each other: unite them with a boolean, or keep them as parts of their own" } else { ": the surface runs through itself, as where a wall is thicker than its bend or a rounding larger than its edge" }) }).unwrap_or_default(); say(r.self_intersections, "pair of faces crosses", "pairs of faces cross", &place); say(r.open_edges, "edge is", "edges are", " open: the mesh is not a closed solid"); say(r.duplicate_faces, "face repeats", "faces repeat", " another; run remove_doubles"); say(r.duplicate_verts, "vertex sits", "vertices sit", " on another; run remove_doubles"); say(r.zero_area_faces, "face has", "faces have", " no area; run dissolve_degenerate"); say(r.loose_edges, "edge has", "edges have", " no face"); say(r.loose_verts, "vertex has", "vertices have", " no edge");
    r
}
