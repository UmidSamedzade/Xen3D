//! Element order, mirror snapping, and how far a shell has to move out at each vertex.
use xen_core::*;
use xen_mesh::edit::*;

/// Puts vertices (0), edges (1) or faces (2) in another order: `order[new] = old`.
pub fn reorder(m: &mut Mesh, kind: u8, order: &[u32]) -> Result<()> {
    let n = [m.verts_len(), m.edges_len(), m.faces_len()][kind.min(2) as usize]; let mut to = vec![NONE; n]; if order.len() != n { return Err(XenError::invalid(format!("the order names {} elements of {n}", order.len()))); } for (i, &o) in order.iter().enumerate() { match to.get_mut(o as usize) { Some(t) if *t == NONE => *t = i as u32, _ => return Err(XenError::invalid("every element must be named once")) } }
    let src = std::mem::take(m); let mut b = Builder::new(&src); let same = |k: u8| kind != k;
    if same(0) { for (i, p) in src.positions.iter().enumerate() { b.vert(*p, i as u32); } } else { for &o in order { b.vert(src.positions[o as usize], o); } }
    let v = |x: u32| if kind == 0 { to[x as usize] } else { x }; let edge = |b: &mut Builder, e: u32| { let [x, y] = src.edges[e as usize]; b.edge(v(x), v(y), e); }; if same(1) { for e in 0..src.edges_len() as u32 { edge(&mut b, e); } } else { for &e in order { edge(&mut b, e); } }
    let face = |b: &mut Builder, f: u32| { b.face(f, src.face(f as usize).map(|c| (v(src.corner_vert[c]), c as u32))); }; if same(2) { for f in 0..src.faces_len() as u32 { face(&mut b, f); } } else { for &f in order { face(&mut b, f); } } *m = b.finish(); Ok(())
}
/// Moves vertices that nearly mirror each other over an axis onto mirrored places. `factor`: 1 keeps the side given by `neg`, 0 the other. Returns pairs, on the middle, and without a partner.
pub fn symmetry_snap(m: &mut Mesh, verts: &[u32], axis: usize, neg: bool, dist: f32, factor: f32, middle: bool) -> Result<[usize; 3]> {
    flags(m.verts_len(), verts, "vertex")?; let axis = axis.min(2); let p: Vec<Vec3> = verts.iter().map(|&v| m.positions[v as usize]).collect(); let flip = |mut v: Vec3| { v[axis] = -v[axis]; v }; let q: Vec<Vec3> = p.iter().map(|&p| flip(p)).collect(); let near = crate::select::nearest(&p, &q, dist); let mut n = [0; 3];
    for i in 0..p.len() {
        let j = near[i] as usize; if near[i] as i32 == -1 { n[2] += 1; continue; } if i == j { n[1] += 1; if middle { m.positions[verts[i] as usize][axis] = 0.0; } continue; }
        if near[j] as usize != i { n[2] += 1; continue; } n[0] += 1; let first = (p[i][axis] < 0.0) == neg; let k = if first { 1.0 - factor } else { factor }; m.positions[verts[i] as usize] = p[i].lerp(flip(p[j]), k);
    }
    Ok(n)
}
/// By how much a vertex has to go further than its faces so that these keep their distance: the mean over corners of 1 / cos, weighted by their angles.
pub fn shell_factors(m: &Mesh, matrix: Mat4, verts: Option<&[bool]>) -> Vec<f32> {
    let p: Vec<DVec3> = m.positions.iter().map(|p| matrix.transform_point3(*p).as_dvec3()).collect(); let mut n = vec![DVec3::ZERO; p.len()]; let faces: Vec<(DVec3, Vec<f64>)> = (0..m.faces_len()).map(|f| { let v = m.face_verts(f); let k = v.len(); let nor = newell(v.iter().map(|&v| p[v as usize].as_vec3())).normalize_or_zero(); (nor, (0..k).map(|i| { let (a, b, c) = (p[v[(i + k - 1) % k] as usize], p[v[i] as usize], p[v[(i + 1) % k] as usize]); (a - b).normalize_or_zero().dot((c - b).normalize_or_zero()).clamp(-1.0, 1.0).acos() }).collect()) }).collect(); let on = |f: usize| verts.is_none_or(|s| m.face_verts(f).iter().all(|&v| s[v as usize]));
    for (f, (nor, a)) in faces.iter().enumerate() { for (&v, a) in m.face_verts(f).iter().zip(a) { n[v as usize] += *nor * *a; } } let mut s = vec![(0.0, 0.0); p.len()];
    for (f, (nor, a)) in faces.iter().enumerate() { if !on(f) { continue; } for (&v, a) in m.face_verts(f).iter().zip(a) { let c = n[v as usize].normalize_or_zero().dot(*nor).abs(); let s = &mut s[v as usize]; s.0 += *a * if c > 1e-6 { 1.0 / c } else { 1.0 }; s.1 += *a; } } s.into_iter().map(|(x, w)| if w > 0.0 { (x / w) as f32 } else { 1.0 }).collect()
}
