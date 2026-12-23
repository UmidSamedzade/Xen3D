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
    /// Pairs of closed pieces that share space though none of their faces cross, as with sides in one plane or mirrored halves; and pieces wholly inside another that are no hollow.
    pub overlapping_pieces: usize, pub enclosed_pieces: usize,
    /// Corners whose stored normal points into the surface, and their faces: shaded inside out.
    pub inward_normals: usize, pub inward_normals_at: Vec<u32>, /// Small faces turned back onto their neighbour.
    pub folded_faces: usize, pub folded_faces_at: Vec<u32>,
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
/// Corners whose stored normal opposes both its own face and the smooth surface round its vertex (`at`: the vertex that stands for each), as a flipped or mirrored part has them;
/// a normal smoothed over a sharp fold opposes one of the two at most. Then the faces they belong to.
fn inward(m: &Mesh, at: &[u32], face: &[u32]) -> (usize, Vec<u32>) {
    let Some(stored) = m.vec3s("custom_normal", Domain::Corner) else { return (0, vec![]) }; let flat = m.face_normals(); let mut sum = vec![(Vec3::ZERO, 0f32); m.verts_len()];
    for f in 0..m.faces_len() { let v = m.face_verts(f); let n = v.len(); for i in 0..n { let p = |k: usize| m.positions[v[k % n] as usize]; let w = (p(i + n - 1) - p(i)).angle_between(p(i + 1) - p(i)); if w.is_finite() { let s = &mut sum[at[v[i] as usize] as usize]; s.0 += flat[f] * w; s.1 += w; } } }
    let bad: Vec<u32> = stored.par_iter().enumerate().with_min_len(4096).filter(|(c, n)| { let n = n.normalize_or_zero(); let (s, w) = sum[at[m.corner_vert[*c] as usize] as usize]; flat[face[*c] as usize].dot(n) < -0.1 && (s.length() < 0.1 * w || s.dot(n) < 0.0) }).map(|(c, _)| face[c]).collect();
    let mut l = bad.clone(); l.dedup(); (bad.len(), l)
}
/// Small faces that lie turned back on a neighbour: what a cut or a bevel leaves where it pulled a corner over an edge.
fn folded(m: &Mesh, ec: &[([u32; 2], u32)], face: &[u32], area: &[(f64, bool)], size: f32) -> Vec<u32> {
    let normal = |f: u32| { let v = m.face_verts(f as usize); let o = m.positions[v[0] as usize].as_dvec3(); (1..v.len() - 1).map(|i| (m.positions[v[i] as usize].as_dvec3() - o).cross(m.positions[v[i + 1] as usize].as_dvec3() - o)).sum::<DVec3>().normalize_or_zero() };
    let mut l: Vec<u32> = ec.par_iter().with_min_len(1024).filter(|(c, n)| *n == 2 && m.corner_vert[c[0] as usize] != m.corner_vert[c[1] as usize]).filter_map(|(c, _)| {
        let (f, g) = (face[c[0] as usize], face[c[1] as usize]); let (a, b) = (area[f as usize], area[g as usize]); if a.1 || b.1 || f == g { return None; } let d = normal(f).dot(normal(g)); if d > -0.985 { return None; } if d < -1.0 + 1e-8 { return Some(if a.0 <= b.0 { f } else { g }); }
        let (small, s, big) = if a.0 <= b.0 { (f, a.0, b.0) } else { (g, b.0, a.0) }; let v = m.face_verts(small as usize); let long = (0..v.len()).map(|i| m.positions[v[i] as usize].distance(m.positions[v[(i + 1) % v.len()] as usize])).fold(0.0, f32::max) as f64; (s < big * 0.02 && 2.0 * s / long < size as f64 * 2e-3).then_some(small)
    }).collect(); l.sort_unstable(); l.dedup(); l
}
/// Pairs of closed pieces of one mesh that share space without a crossing of faces, with a place and the two faces or vertices' faces; and pieces that lie wholly inside another.
/// `root` is the piece of every face, `vol` that piece's volume, `open` whether it is open, `crossed` the pairs already known to cross.
#[allow(clippy::type_complexity)]
fn sharing(m: &Mesh, tree: &Bvh, root: &[u32], open: &[bool], vol: &[f64], crossed: &std::collections::HashSet<(u32, u32)>, tol: f32) -> (Vec<(u32, u32, Vec3)>, Vec<(u32, u32, Vec3)>) {
    let mut of: std::collections::BTreeMap<u32, Vec<u32>> = Default::default(); for (f, r) in root.iter().enumerate() { if !open[*r as usize] { of.entry(*r).or_default().push(f as u32); } } if of.len() < 2 { return (vec![], vec![]); }
    let pair = |a: u32, b: u32| (a.min(b), a.max(b)); let mid = |f: u32| { let v = m.face_verts(f as usize); v.iter().map(|&v| m.positions[v as usize]).sum::<Vec3>() / v.len() as f32 };
    let mut done = crossed.clone(); let mut out = vec![]; for (f, g) in tree.flush_overlaps(root, tol) { let (a, b) = (root[f as usize], root[g as usize]); if !open[a as usize] && !open[b as usize] && done.insert(pair(a, b)) { out.push((a, b, mid(if m.face_area(f as usize) < m.face_area(g as usize) { f } else { g }))); } }
    // Points of each piece that lie inside another: corners, and the middles of faces and edges.
    let list: Vec<(u32, &Vec<u32>)> = of.iter().map(|(r, f)| (*r, f)).collect(); let points: Vec<Vec<Vec3>> = list.par_iter().map(|(_, fs)| { let mut p = vec![]; for &f in *fs { let v = m.face_verts(f as usize); p.push(mid(f)); for i in 0..v.len() { let (a, b) = (m.positions[v[i] as usize], m.positions[v[(i + 1) % v.len()] as usize]); p.push(a); p.push((a + b) * 0.5); } } p }).collect();
    let boxes: Vec<(Vec3, Vec3)> = points.iter().map(|p| p.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)))).collect(); let pairs: Vec<(usize, usize)> = crate::query::near_boxes(&boxes, -tol).into_iter().filter(|(a, b)| !done.contains(&pair(list[*a].0, list[*b].0))).collect(); if pairs.is_empty() { return (out, vec![]); }
    let mut need: Vec<usize> = pairs.iter().flat_map(|p| [p.0, p.1]).collect(); need.sort_unstable(); need.dedup(); let tris = crate::poly::loop_tris(m); let mut by: std::collections::HashMap<u32, Vec<[u32; 3]>> = Default::default(); for t in &tris { let r = root[t.face as usize]; if !open[r as usize] { by.entry(r).or_default().push(t.corners.map(|c| m.corner_vert[c as usize])); } }
    let trees: std::collections::HashMap<usize, Bvh> = need.par_iter().map(|&i| (i, Bvh::from_tris(&m.positions, &by[&list[i].0]))).collect(); let within = |p: Vec3, i: usize| { let (lo, hi) = boxes[i]; p.cmpge(lo).all() && p.cmple(hi).all() && trees[&i].depth_of(p).0 > tol };
    // A hollow takes away what its solid gives: a ball in a hollow ball is in nothing.
    let solid = |p: Vec3, but: usize| trees.keys().filter(|&&j| j != but && within(p, j)).map(|&j| vol[list[j].0 as usize].signum()).sum::<f64>() > 0.5;
    let found: Vec<(bool, u32, u32, Vec3)> = pairs.par_iter().filter_map(|&(a, b)| [(a, b), (b, a)].into_iter().find_map(|(i, j)| {
        let (ri, rj) = (list[i].0, list[j].0); if vol[ri as usize] <= 0.0 || vol[rj as usize] <= 0.0 { return None; } let p = points[i].par_iter().with_min_len(256).copied().find_first(|p| within(*p, j) && solid(*p, i))?;
        Some((points[i].par_iter().with_min_len(256).any(|p| trees[&j].depth_of(*p).0 < -tol), ri, rj, p)) })).collect();
    let mut inner = vec![]; for (partly, a, b, p) in found { if partly { out.push((a, b, p)); } else { inner.push((a, b, p)); } } (out, inner)
}
/// Whether a picture in a material of the object is laid on by its UV map, so that the map matters. `mesh` is the object's, with modifiers or without.
pub fn pictures_by_uv(doc: &Document, o: &Object, mesh: &Mesh) -> bool {
    fn by_uv(t: &NodeTree, node: &str, only: Option<&str>, deep: usize) -> Option<bool> { // None: nothing leads there
        if deep > 32 { return None; } let n = t.nodes.get(node)?; let mut r = None;
        for l in t.links.iter().filter(|l| l.to_node == node && only.is_none_or(|s| n.inputs.get(l.to_socket).is_some_and(|i| i.name == s))) {
            let Some(q) = t.nodes.get(&l.from_node) else { continue }; let one = match q.idname.as_str() { "ShaderNodeUVMap" => Some(true), "ShaderNodeTexCoord" => Some(q.outputs.get(l.from_socket).is_some_and(|s| s.name == "UV")), _ => by_uv(t, &l.from_node, None, deep + 1).or(Some(false)) }; r = Some(r.unwrap_or(false) || one.unwrap_or(false)); } r
    }
    fn any(doc: &Document, t: &NodeTree, deep: usize) -> bool { t.nodes.iter().any(|(k, n)| !n.mute && match n.idname.as_str() { "ShaderNodeTexImage" => matches!(n.props.get("image"), Some(PropValue::Ref(DataRef::Image(_)))) && by_uv(t, k, Some("Vector"), 0).unwrap_or(true), "ShaderNodeGroup" => deep < 16 && n.group.and_then(|g| doc.node_groups.get(g)).is_some_and(|g| any(doc, &g.tree, deep + 1)), _ => false }) }
    (0..mesh.materials.len().max(1)).any(|s| doc.slot_material(o, mesh, s).and_then(|m| doc.materials.get(m)).is_some_and(|m| m.use_nodes && any(doc, &m.tree, 0)))
}
/// What a UV map's numbers mean, the same wherever they are told: (problems, warnings). `asked`: the map is to be judged as one for a texture of its own, where nothing may lie on anything else;
/// otherwise it only has to carry the pictures that use it, which may repeat.
pub fn uv_verdict(collapsed: usize, overlap: f32, outside: usize, density: [f32; 2], asked: bool) -> (Vec<String>, Vec<String>) {
    let (mut p, mut w) = (vec![], vec![]); if collapsed > 0 { p.push(format!("{collapsed} face{} no usable area in the UV map; unwrap again, as with xen3d.uv.smart", if collapsed == 1 { " has" } else { "s have" })); }
    let mut l = vec![]; if overlap > 0.001 { l.push(format!("{:.1}% of the UV map is used twice", overlap * 100.0)); } if asked && outside > 0 { l.push(format!("{outside} UV corners lie outside the unit square")); } if density[0] > 0.0 && density[1] / density[0] > 4.0 { l.push(format!("texel density differs by a factor of {:.1} between UV islands", density[1] / density[0])); }
    if asked { p.extend(l); } else { w.extend(l.into_iter().map(|t| t + ": fine for a pattern that repeats, wrong for a baked or painted picture")); } (p, w)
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
    if r.sliver_tris > 0 { r.warnings.push(format!("{} sliver triangle{}, the thinnest {worst:.2} degrees, first in face {}: harmless in a face that stays flat, bad for bending, smooth shading and UVs", r.sliver_tris, if r.sliver_tris == 1 { "" } else { "s" }, r.sliver_faces_at[0])); }
}
pub fn lint(m: &Mesh) -> LintReport { lint_of(m, false) }
/// The counts alone of open, non-manifold, inconsistent and loose edges, loose vertices, repeated and empty faces, crossings and folds: what tells within a tool whether
/// a step did harm. No words, pieces, normals or thin triangles.
pub fn defects(m: &Mesh) -> LintReport { lint_of(m, true) }
/// The small faces that lie folded back over a neighbour, as `lint` finds them.
pub fn folds(m: &Mesh) -> Vec<u32> {
    let areas: Vec<(f64, bool)> = (0..m.faces_len()).into_par_iter().with_min_len(1024).map(|f| { let v = m.face_verts(f); let l = (0..v.len()).map(|i| m.positions[v[i] as usize].distance_squared(m.positions[v[(i + 1) % v.len()] as usize])).fold(0f32, f32::max) as f64; let a = m.face_area(f); (a, a <= l * 1e-7) }).collect();
    folded(m, &m.edge_corners(), &m.corner_faces(), &areas, m.bounds().map(|(a, b)| (b - a).max_element()).unwrap_or(0.0))
}
fn lint_of(m: &Mesh, quick: bool) -> LintReport {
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
    let tree = Bvh::new(m); let tol = (size * 2e-6).max(m.positions.iter().map(|p| p.abs().max_element()).fold(0.0, f32::max) * 4.0 * f32::EPSILON); let hits = tree.self_crossings_over(size * 2e-6); r.self_intersections = hits.len(); r.self_intersections_at = hits.iter().take(SHOW).map(|x| [x.0, x.1]).collect();
    if quick { r.folded_faces = folded(m, &ec, &face, &areas, size).len(); return r; }
    let back: Vec<u32> = (0..r.faces as u32).filter(|&f| root[f as usize] == f && !open[f as usize] && vol[f as usize] < 0.0).collect();
    r.inverted_shells = back.par_iter().filter(|&&f| { let v = m.face_verts(f as usize); let c = v.iter().map(|&v| m.positions[v as usize]).sum::<Vec3>() / v.len() as f32; let mut n = std::collections::HashMap::new(); for h in tree.ray_all(c, Vec3::new(0.577_213, 0.314_159, 0.753_1), f32::INFINITY) { let i = root[h.face as usize]; if i != f && !open[i as usize] { *n.entry(i).or_insert(0u32) += 1; } } n.values().all(|k| k % 2 == 0) }).count();
    let crossed: std::collections::HashSet<(u32, u32)> = hits.iter().map(|h| { let (a, b) = (root[h.0 as usize], root[h.1 as usize]); (a.min(b), a.max(b)) }).collect(); let (over, inner) = sharing(m, &tree, &root, &open, &vol, &crossed, tol); (r.overlapping_pieces, r.enclosed_pieces) = (over.len(), inner.len());
    let turned; (r.inward_normals, turned) = inward(m, &d, &face); let fold = folded(m, &ec, &face, &areas, size); r.folded_faces = fold.len(); r.inward_normals_at = turned.iter().take(SHOW).copied().collect(); r.folded_faces_at = fold.iter().take(SHOW).copied().collect();
    thin(m, &ec, &face, &mut r);
    // Each names its first place, with as many digits as the size asks for.
    let digits = if size > 0.0 { (3 - size.log10().floor() as i32).clamp(3, 9) as usize } else { 4 }; let point = |p: Vec3| format!("near ({:.digits$}, {:.digits$}, {:.digits$})", p.x, p.y, p.z); let mid = |f: u32| { let v = m.face_verts(f as usize); v.iter().map(|&v| m.positions[v as usize]).sum::<Vec3>() / v.len() as f32 };
    let at_edge = |l: &[u32]| l.first().map(|&e| { let [a, b] = m.edges[e as usize]; format!(", first {}, edge {e}", point((m.positions[a as usize] + m.positions[b as usize]) * 0.5)) }).unwrap_or_default(); let at_face = |l: &[u32]| l.first().map(|&f| format!(", first {}, face {f}", point(mid(f)))).unwrap_or_default(); let at_vert = |l: &[u32]| l.first().map(|&v| format!(", first {}, vertex {v}", point(m.positions[v as usize]))).unwrap_or_default();
    let loose_edge: Vec<u32> = ec.iter().position(|x| x.1 == 0).map(|e| e as u32).into_iter().collect(); let loose_vert: Vec<u32> = on.iter().position(|x| !*x).map(|v| v as u32).into_iter().collect(); const UNITE: &str = "unite them, as with xen3d.mesh.union(*xen3d.mesh.separate(part)), or keep them as parts of their own";
    let mut problems = vec![]; let mut say = |n: usize, one: &str, many: &str, fix: String| if n > 0 { problems.push(if n == 1 { format!("1 {one}{fix}") } else { format!("{n} {many}{fix}") }); };
    say(r.non_manifold_edges, "edge is", "edges are", format!(" shared by more than two faces{}: pieces that meet there without being one, or a wall left inside; let them overlap a little and unite them with a boolean", at_edge(&r.non_manifold_edges_at)));
    say(r.inverted_shells, "closed part faces", "closed parts face", " inward; cure: xen3d.mesh.outward".into()); say(r.inconsistent_edges, "edge joins", "edges join", format!(" faces wound opposite ways{}; cure: xen3d.mesh.outward", at_edge(&r.inconsistent_edges_at)));
    say(r.inward_normals, "corner normal points", "corner normals point", format!(" into the surface, so it is shaded inside out{}; cure: xen3d.mesh.smooth, which sets them anew", at_face(&r.inward_normals_at)));
    let cross = r.self_intersections_at.first().map(|p| format!(", first {}, faces {} and {}{}", point(mid(p[0])), p[0], p[1], if root[p[0] as usize] != root[p[1] as usize] { format!("; pieces of this mesh run into each other: {UNITE}") } else { ": the surface runs through itself, as where a wall is thicker than its bend, a rounding larger than its edge, or the rings of a loft are turned against each other".into() })).unwrap_or_default(); say(r.self_intersections, "pair of faces crosses", "pairs of faces cross", cross);
    say(over.len(), "pair of pieces overlaps", "pairs of pieces overlap", over.first().map(|x| format!(", first {}: they share space, with sides flush or edges that meet, and count it twice; {UNITE}", point(x.2))).unwrap_or_default());
    say(r.folded_faces, "small face is", "small faces are", format!(" folded back over a neighbour{}: left by a cut or a bevel, and seen as a dark speck; make the cut, the bevel or the fillet there a little smaller or larger, or try xen3d.mesh.weld(part, {:.1e})", at_face(&r.folded_faces_at), size * 3e-3));
    say(r.open_edges, "edge is", "edges are", format!(" open{}: the mesh is not a closed solid", at_edge(&r.open_edges_at))); say(r.duplicate_faces, "face repeats", "faces repeat", format!(" another{}; cure: xen3d.mesh.weld, and join the same mesh only once", at_face(&r.duplicate_faces_at))); say(r.duplicate_verts, "vertex sits", "vertices sit", format!(" on another{}; cure: xen3d.mesh.weld", at_vert(&r.duplicate_verts_at)));
    say(r.zero_area_faces, "face has", "faces have", format!(" no area{}; cure: xen3d.mesh.simplify_flat; if a weld made them, weld at a smaller distance", at_face(&r.zero_area_faces_at))); say(r.loose_edges, "edge has", "edges have", format!(" no face{}", at_edge(&loose_edge))); say(r.loose_verts, "vertex has", "vertices have", format!(" no edge{}", at_vert(&loose_vert)));
    r.problems = problems; if let Some(x) = inner.first() { r.warnings.push(format!("{} closed piece{} wholly inside another, first {}: solid in solid, which nobody sees; for a hollow turn it round with xen3d.mesh.flip, else leave it out", inner.len(), if inner.len() == 1 { " lies" } else { "s lie" }, point(x.2))); }
    r
}
