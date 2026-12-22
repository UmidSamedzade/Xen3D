//! Triangles from polygons and back.
use super::*;
use crate::{edit::*, poly};
use rayon::prelude::*;
use std::collections::HashMap;

/// Whether to cut a quad from corner 1 to 3 (else 0 to 2).
fn cut13(p: [Vec3; 4], q: QuadMethod) -> bool {
    match q {
        QuadMethod::Fixed => false, QuadMethod::Alternate => true,
        QuadMethod::ShortEdge => p[1].distance_squared(p[3]) <= p[0].distance_squared(p[2]), QuadMethod::LongEdge => p[1].distance_squared(p[3]) >= p[0].distance_squared(p[2]),
        QuadMethod::Beauty => {
            // Judged in the quad's own plane, as warped quads are seen.
            let q = poly::project(&p); let t = |a: usize, b: usize, c: usize| (q[b] - q[a]).perp_dot(q[c] - q[a]); let ok = |a, b, c| t(a, b, c) > 0.0;
            let (a, b) = (ok(0, 1, 2) && ok(0, 2, 3), ok(1, 2, 3) && ok(1, 3, 0)); if a != b { return b; }
            // Area over perimeter: the fatter pair wins.
            let f = |a: usize, b: usize, c: usize| t(a, b, c).abs() / (q[a].distance(q[b]) + q[b].distance(q[c]) + q[c].distance(q[a])).max(1e-300);
            f(1, 2, 3) + f(1, 3, 0) >= (f(0, 1, 2) + f(0, 2, 3)) * (1.0 - 1e-7)
        }
    }
}
type Parts = Vec<SmallVec<[[u32; 3]; 2]>>;
/// Most corners looked at together when a face is split anew.
const PATCH: usize = 48;
/// The best way to split loop `at` (indices into q, in order) with every diagonal weighed: fewest folded or flat triangles, then fewest
/// diagonals that `taken` reports, then the best shapes. Any set of unfolded triangles over a simple loop covers it exactly once.
fn best_split(q: &[DVec2], at: &[u32], taken: &impl Fn(u32, u32) -> bool) -> ((u32, u32), Vec<[u32; 3]>) {
    let n = at.len(); let mut cost = vec![(0u32, 0u32, 0f64); n * n]; let mut mid = vec![0usize; n * n];
    for d in 2..n { for i in 0..n - d {
        let j = i + d; let mut best = (u32::MAX, u32::MAX, f64::INFINITY);
        for k in i + 1..j { let (a, b, (f, s)) = (cost[i * n + k], cost[k * n + j], shape(q, [at[i], at[k], at[j]])); let c = (a.0 + b.0 + f as u32, a.1 + b.1, a.2 + b.2 + s); if k == i + 1 || (c.0, c.1) < (best.0, best.1) || (c.0, c.1) == (best.0, best.1) && c.2 < best.2 { best = c; mid[i * n + j] = k; } }
        if d < n - 1 && taken(at[i], at[j]) { best.1 += 1; } cost[i * n + j] = best;
    } }
    let mut out = Vec::with_capacity(n - 2); let mut todo = vec![(0, n - 1)]; while let Some((i, j)) = todo.pop() { if j - i < 2 { continue; } let k = mid[i * n + j]; out.push([at[i], at[k], at[j]]); todo.push((k, j)); todo.push((i, k)); }
    let c = cost[n - 1]; ((c.0, c.1), out)
}
/// Whether a triangle is folded or flat, and how far it is from equilateral.
fn shape(q: &[DVec2], t: [u32; 3]) -> (bool, f64) {
    let [a, b, c] = t.map(|i| q[i as usize]); let (l, area) = ((b - a).length_squared().max((c - b).length_squared()).max((a - c).length_squared()), (b - a).perp_dot(c - a)); if area <= l * 1e-6 { (true, 0.0) } else { (false, l / area) }
}
/// Splits faces anew whose diagonals fall on an edge or on another diagonal, which would give that edge over two faces. Faces are taken in order;
/// one keeps its diagonal where every other split folds. Returns whether anything changed.
fn separate(src: &Mesh, parts: &mut Parts) -> bool {
    let key = |a: u32, b: u32| (a.min(b) as u64) << 32 | a.max(b) as u64; let nf = src.faces_len();
    let mut edges: Vec<u64> = (0..nf).flat_map(|f| { let v = src.face_verts(f); (0..v.len()).map(move |i| key(v[i], v[(i + 1) % v.len()])) }).collect(); edges.par_sort_unstable();
    // The diagonals of a face, as corners: the sides that are not between neighbours.
    let diagonals = |t: &[[u32; 3]], n: u32| -> Vec<[u32; 2]> { let mut d: Vec<[u32; 2]> = t.iter().flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]).map(|[a, b]| [a.min(b), a.max(b)]).filter(|&[a, b]| b - a > 1 && b - a < n - 1).collect(); d.sort_unstable(); d.dedup(); d };
    let mut uses: HashMap<u64, u32> = HashMap::new(); for f in 0..nf { if parts[f].is_empty() { continue; } let v = src.face_verts(f); for [a, b] in diagonals(&parts[f], v.len() as u32) { *uses.entry(key(v[a as usize], v[b as usize])).or_default() += 1; } }
    let mut changed = false;
    for _ in 0..4 {
        let mut again = false;
        for f in 0..nf {
            if parts[f].is_empty() { continue; } let v = src.face_verts(f); let n = v.len(); let id = |a: u32, b: u32| key(v[a as usize], v[b as usize]); let hit = |k: u64, most: u32, uses: &HashMap<u64, u32>| k >> 32 == k & 0xffff_ffff || uses.get(&k).is_some_and(|c| *c > most) || edges.binary_search(&k).is_ok();
            let bad: Vec<[u32; 2]> = diagonals(&parts[f], n as u32).into_iter().filter(|&[a, b]| hit(id(a, b), 1, &uses)).collect(); if bad.is_empty() { continue; }
            let q = poly::project(&v.iter().map(|&v| src.positions[v as usize]).collect::<Vec<_>>());
            for d in bad {
                // The triangles about this diagonal: all of them, or in a big face the nearest.
                let t = &parts[f]; if !hit(id(d[0], d[1]), 1, &uses) || !t.iter().any(|t| t.contains(&d[0]) && t.contains(&d[1])) { continue; }
                let mut on = vec![n <= PATCH; t.len()]; let mut at: Vec<u32> = d.to_vec();
                if n > PATCH {
                    let mut sides: HashMap<u64, SmallVec<[u32; 2]>> = HashMap::new(); for (i, t) in t.iter().enumerate() { for k in 0..3 { sides.entry(key(t[k], t[(k + 1) % 3])).or_default().push(i as u32); } }
                    let mut todo = std::collections::VecDeque::from([d]); while let Some([a, b]) = todo.pop_front() { for &i in sides.get(&key(a, b)).into_iter().flatten() { if at.len() < PATCH && !std::mem::replace(&mut on[i as usize], true) { let t = t[i as usize]; at.extend(t.iter().filter(|x| **x != a && **x != b)); for k in 0..3 { todo.push_back([t[k], t[(k + 1) % 3]]); } } } }
                } else { at = (0..n as u32).collect(); }
                at.sort_unstable(); at.dedup(); let old: Vec<[u32; 3]> = t.iter().zip(&on).filter(|x| *x.1).map(|x| *x.0).collect(); if old.len() + 2 != at.len() { continue; }
                // Only the diagonals inside the patch are free to go.
                let side = |a: u32, b: u32| { let (i, j) = (at.binary_search(&a).unwrap_or(0), at.binary_search(&b).unwrap_or(0)); i.abs_diff(j) == 1 || i.abs_diff(j) == at.len() - 1 }; let inner = |t: &[[u32; 3]]| -> Vec<u64> { diagonals(t, n as u32).into_iter().filter(|x| !side(x[0], x[1])).map(|x| id(x[0], x[1])).collect() };
                let before = inner(&old); for k in &before { if let Some(c) = uses.get_mut(k) { *c -= 1; } }
                let count = |k: &[u64], uses: &HashMap<u64, u32>| { let mut k = k.to_vec(); k.sort_unstable(); (0..k.len()).filter(|&i| hit(k[i], 0, uses) || i > 0 && k[i - 1] == k[i]).count() };
                let ((folds, _), new) = best_split(&q, &at, &|a, b| hit(id(a, b), 0, &uses)); let after = inner(&new); let better = folds as usize <= old.iter().filter(|t| shape(&q, **t).0).count() && count(&after, &uses) < count(&before, &uses);
                for k in if better { &after } else { &before } { *uses.entry(*k).or_default() += 1; }
                if better { let mut all: SmallVec<[[u32; 3]; 2]> = new.into(); all.extend(t.iter().zip(&on).filter(|x| !*x.1).map(|x| *x.0)); parts[f] = all; again = true; }
            }
        }
        changed |= again; if !again { break; }
    }
    changed
}
/// Splits faces of over three corners. A diagonal avoids vertices that already share an edge wherever the face can be split otherwise, so that
/// closed meshes keep two faces to an edge. Corner data moves with the corners; the first triangle keeps the face's identity.
pub fn triangulate(m: &mut Mesh, faces: Option<&[u32]>, quad: QuadMethod, ngon: NgonMethod) -> Result<()> {
    let on = flags_or_all(m.faces_len(), faces, "face")?; if m.iter_faces().zip(&on).all(|(f, o)| !o || f.len() == 3) { return Ok(()); }
    let src = std::mem::take(m); let nf = src.faces_len();
    let mut parts: Parts = (0..nf).into_par_iter().with_min_len(1024).map(|f| {
        let r = src.face(f); if !on[f] || r.len() == 3 { return SmallVec::new(); } let p = |i: usize| src.positions[src.corner_vert[r.start + i] as usize];
        if r.len() == 4 { return if cut13(std::array::from_fn(p), quad) { SmallVec::from_buf([[1, 3, 0], [1, 2, 3]]) } else { SmallVec::from_buf([[0, 2, 3], [0, 1, 2]]) }; }
        poly::triangulate_face(&(0..r.len()).map(p).collect::<Vec<_>>(), ngon == NgonMethod::Beauty).into()
    }).collect();
    let build = |parts: &Parts| {
        let mut b = Builder::with_edges(&src); let extra: usize = parts.iter().map(|p| p.len()).sum(); b.reserve_faces(extra, extra * 3);
        for f in 0..nf { if parts[f].is_empty() { b.keep_face(f); continue; } let s = src.face(f).start as u32; for (k, t) in parts[f].iter().enumerate() { b.face(if k == 0 { f as u32 } else { copy(f as u32) }, t.map(|i| (src.corner_vert[(s + i) as usize], s + i))); } }
        b.finish()
    };
    // Every diagonal is a new edge, unless some fall together.
    let mut out = build(&parts); let cuts: usize = parts.iter().map(|p| p.len().saturating_sub(1)).sum(); if out.edges_len() != src.edges_len() + cuts && separate(&src, &mut parts) { out = build(&parts); }
    *m = out; Ok(())
}

/// Pairs triangles into quads, best first.
pub fn join_triangles(m: &mut Mesh, faces: Option<&[u32]>, opt: &JoinOptions) -> Result<()> {
    let on = flags_or_all(m.faces_len(), faces, "face")?; let face = m.corner_faces(); let ec = edge_corners(m); let p = |c: u32| m.positions[m.corner_vert[c as usize] as usize].as_dvec3();
    let (seam, sharp, mat) = (m.bools("uv_seam", Domain::Edge), m.bools("sharp_edge", Domain::Edge), m.ints("material_index", Domain::Face)); let uvs: Vec<&[Vec2]> = m.uv_maps.iter().filter_map(|u| m.uv(u)).collect();
    let cols: Vec<&AttrData> = m.attributes.values().filter(|a| a.domain == Domain::Corner && matches!(a.data, AttrData::Color(_) | AttrData::ByteColor(_))).map(|a| &a.data).collect();
    let mut cand: Vec<(f64, u32)> = (0..m.edges_len() as u32).filter_map(|e| {
        let &[a, b] = ec.row(e) else { return None }; let (f, g) = (face[a as usize], face[b as usize]); if f == g || !on[f as usize] || !on[g as usize] || m.face(f as usize).len() != 3 || m.face(g as usize).len() != 3 || m.corner_vert[a as usize] == m.corner_vert[b as usize] { return None; }
        let (na, nb) = (next_corner(m, f, a), next_corner(m, g, b)); let (fa, fb) = (next_corner(m, f, na), next_corner(m, g, nb));
        if m.corner_vert[fa as usize] == m.corner_vert[fb as usize] { return None; }
        if opt.cmp_seam && seam.is_some_and(|s| s[e as usize]) || opt.cmp_sharp && sharp.is_some_and(|s| s[e as usize]) || opt.cmp_materials && mat.is_some_and(|x| x[f as usize] != x[g as usize]) { return None; }
        if opt.cmp_uvs && uvs.iter().any(|u| u[a as usize].distance_squared(u[nb as usize]) > 1e-10 || u[na as usize].distance_squared(u[b as usize]) > 1e-10) { return None; }
        if opt.cmp_vcols && cols.iter().any(|d| match d { AttrData::Color(v) => v[a as usize] != v[nb as usize] || v[na as usize] != v[b as usize], AttrData::ByteColor(v) => v[a as usize] != v[nb as usize] || v[na as usize] != v[b as usize], _ => false }) { return None; }
        let (n1, n2) = ((p(na) - p(a)).cross(p(fa) - p(a)).normalize_or_zero(), (p(nb) - p(b)).cross(p(fb) - p(b)).normalize_or_zero()); let bend = n1.cross(n2).length().atan2(n1.dot(n2)); if bend > opt.angle_face as f64 + 1e-7 { return None; }
        // The quad: a's vertex, fb, b's vertex, fa.
        let q = [p(a), p(fb), p(b), p(fa)]; let n = n1 + n2; let mut worst = 0f64; for i in 0..4 { let (u, v) = (q[(i + 1) % 4] - q[i], q[(i + 3) % 4] - q[i]); let mut g = u.cross(v).length().atan2(u.dot(v)); if u.cross(v).dot(n) < 0.0 { g = std::f64::consts::TAU - g; } if g >= std::f64::consts::PI - 1e-9 { return None; } worst = worst.max((g - std::f64::consts::FRAC_PI_2).abs()); }
        if worst > opt.angle_shape as f64 + 1e-7 { return None; } Some((worst + bend, e))
    }).collect();
    cand.par_sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))); let mut used = vec![false; m.faces_len()]; let mut kill = vec![];
    for (_, e) in cand { let r = ec.row(e); let (f, g) = (face[r[0] as usize] as usize, face[r[1] as usize] as usize); if !used[f] && !used[g] { used[f] = true; used[g] = true; kill.push(e); } }
    if kill.is_empty() { return Ok(()); } dissolve_edges(m, &kill, false)
}
