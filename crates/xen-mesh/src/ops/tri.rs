//! Triangles from polygons and back.
use super::*;
use crate::{edit::*, poly};
use rayon::prelude::*;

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
/// Splits faces of over three corners. Corner data moves with the corners; the first triangle keeps the face's identity.
pub fn triangulate(m: &mut Mesh, faces: Option<&[u32]>, quad: QuadMethod, ngon: NgonMethod) -> Result<()> {
    let on = flags_or_all(m.faces_len(), faces, "face")?; if m.iter_faces().zip(&on).all(|(f, o)| !o || f.len() == 3) { return Ok(()); }
    let src = std::mem::take(m); let nf = src.faces_len();
    let parts: Vec<SmallVec<[[u32; 3]; 2]>> = (0..nf).into_par_iter().with_min_len(1024).map(|f| {
        let r = src.face(f); if !on[f] || r.len() == 3 { return SmallVec::new(); } let p = |i: usize| src.positions[src.corner_vert[r.start + i] as usize];
        if r.len() == 4 { return if cut13(std::array::from_fn(p), quad) { SmallVec::from_buf([[1, 3, 0], [1, 2, 3]]) } else { SmallVec::from_buf([[0, 2, 3], [0, 1, 2]]) }; }
        poly::triangulate_face(&(0..r.len()).map(p).collect::<Vec<_>>(), ngon == NgonMethod::Beauty).into()
    }).collect();
    let mut b = Builder::with_edges(&src); let extra: usize = parts.iter().map(|p| p.len()).sum(); b.reserve_faces(extra, extra * 3);
    for f in 0..nf { if parts[f].is_empty() { b.keep_face(f); continue; } let s = src.face(f).start as u32; for (k, t) in parts[f].iter().enumerate() { b.face(if k == 0 { f as u32 } else { copy(f as u32) }, t.map(|i| (src.corner_vert[(s + i) as usize], s + i))); } }
    *m = b.finish(); Ok(())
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
