//! Solidify and wireframe. The rules (which shell moves how far, how even thickness, clamping and marks work) were measured on Blender's output.
use crate::util::*; use xen_core::{SmallVec, AttrData, Domain, Mesh, PropBag, Result, Vec3, XenError};

/// The factor of an even thickness: the mean of 1 / cos between a vertex's normal and its faces', each weighted by the turn at the corner (180 degrees less its angle).
fn even_factor(m: &Mesh, fnorm: &[Vec3], vn: &[Vec3]) -> Vec<f32> {
    let mut sum = vec![(0.0f64, 0.0f64); m.verts_len()];
    for (f, n) in fnorm.iter().enumerate() { let r = m.face(f); for c in r.clone() { let v = m.corner_vert[c] as usize; let a = std::f64::consts::PI - m.corner_angle(&r, c) as f64; let d = vn[v].dot(*n) as f64; if d > 1e-4 { sum[v].0 += a / d; sum[v].1 += a; } } }
    sum.into_iter().map(|(s, a)| if a > 0.0 { (s / a) as f32 } else { 1.0 }).collect()
}
/// The faces of each edge, up to two, with the count: face and whether it walks the edge from its first vertex.
fn edge_sides(m: &Mesh) -> Vec<([(u32, bool); 2], u32)> {
    let mut s = vec![([(NONE, false); 2], 0u32); m.edges_len()];
    for f in 0..m.faces_len() { for c in m.face(f) { let e = m.corner_edge[c] as usize; let x = &mut s[e]; if x.1 < 2 { x.0[x.1 as usize] = (f as u32, m.edges[e][0] == m.corner_vert[c]); } x.1 += 1; } }
    s
}
/// Bend of an edge between two faces: positive where the surface is convex.
fn bend(m: &Mesh, e: usize, s: &[(u32, bool); 2], n: &[Vec3]) -> f32 {
    let (a, b) = if s[0].1 { (m.edges[e][0], m.edges[e][1]) } else { (m.edges[e][1], m.edges[e][0]) }; let d = (m.positions[b as usize] - m.positions[a as usize]).normalize_or_zero(); let (x, y) = (n[s[0].0 as usize], n[s[1].0 as usize]); x.cross(y).dot(d).atan2(x.dot(y))
}
pub(crate) fn add_group(o: &mut Mesh, name: &str, verts: impl Iterator<Item = u32>) {
    let Some(g) = o.vertex_groups.iter().position(|n| n == name) else { return }; let g = g as u16; o.weights.resize(o.positions.len(), Default::default());
    for v in verts { let w = &mut o.weights[v as usize]; match w.iter_mut().find(|x| x.0 == g) { Some(x) => x.1 = 1.0, None => { w.push((g, 1.0)); w.sort_by_key(|x| x.0); } } }
}
pub(crate) fn shift_materials(o: &mut Mesh, by: impl Fn(usize) -> i32) -> Result<()> {
    let last = o.materials.len().max(1) as i32 - 1; let v: Vec<i32> = (0..o.faces_len()).map(|f| { let d = by(f); let m = o.ints("material_index", Domain::Face).map_or(0, |m| m[f]); if d == 0 { m } else { m.saturating_add(d).clamp(0, last) } }).collect();
    if v.iter().any(|x| *x != 0) || o.attr("material_index").is_some() { o.set_attr("material_index", Domain::Face, AttrData::Int(v))?; } Ok(())
}

pub fn solidify(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    if p.str("solidify_mode") == "NON_MANIFOLD" {
        if p.bool("use_rim") && p.str("nonmanifold_boundary_mode") != "NONE" { return Err(XenError::unsupported(format!("SOLIDIFY in the complex mode with nonmanifold_boundary_mode={}", p.str("nonmanifold_boundary_mode")))); } return crate::walls::solidify(m, p);
    }
    let (nv, ne, nf) = (m.verts_len(), m.edges_len(), m.faces_len()); if nv == 0 { return Ok(m.clone()); }
    let (t, off, clamp) = (p.f32("thickness"), p.f32("offset"), p.f32("thickness_clamp")); let even = p.bool("use_even_offset"); let (rim, only) = (p.bool("use_rim"), p.bool("use_rim") && p.bool("use_rim_only"));
    let fnorm = m.face_normals(); let sides = edge_sides(m);
    let vn: Vec<Vec3> = if p.bool("use_quality_normals") {
        // Each edge gives its faces' mean direction by the angle between them, a border edge its face's by a right angle.
        let mut s = vec![Vec3::ZERO; nv]; for (e, (x, k)) in sides.iter().enumerate() { let n = match k { 0 => continue, 1 => fnorm[x[0].0 as usize] * std::f32::consts::FRAC_PI_2, _ => { let (a, b) = (fnorm[x[0].0 as usize], fnorm[x[1].0 as usize]); (a + b).normalize_or_zero() * a.cross(b).length().atan2(a.dot(b)) } }; for v in m.edges[e] { s[v as usize] += n; } }
        let plain = m.vertex_normals(); s.into_iter().zip(plain).map(|(s, p)| if s.length() > 1e-6 { s.normalize() } else { p }).collect()
    } else { m.vertex_normals() };
    let f = p.f32("thickness_vertex_group"); let w = group_of(m, p); let mut size: Vec<f32> = match &w { Some(w) => w.iter().map(|w| f + (1.0 - f) * w).collect(), None => vec![1.0; nv] };
    // Limits for the shell that moves outward and the one that moves inward.
    let (mut up, mut down) = (vec![1.0f32; nv], vec![1.0f32; nv]);
    if clamp > 0.0 && t != 0.0 {
        let mut len = vec![f32::INFINITY; nv]; for e in &m.edges { let l = m.positions[e[0] as usize].distance(m.positions[e[1] as usize]); for &v in e { len[v as usize] = len[v as usize].min(l); } }
        let r = |v: usize| len[v] / (t.abs() * clamp);
        if !p.bool("use_thickness_angle_clamp") { for v in 0..nv { up[v] = r(v).min(1.0); down[v] = up[v]; } } else if !even {
            // Only the side toward which the surface closes is held, by more the sharper the bend.
            let mut worst = vec![0.0f32; nv]; for (e, (x, k)) in sides.iter().enumerate() { if *k == 2 { let b = bend(m, e, x, &fnorm); for v in m.edges[e] { worst[v as usize] = worst[v as usize].min(b); } } }
            for v in 0..nv { if worst[v] < -1e-4 { up[v] = (r(v) / (worst[v] * 0.5).cos().max(1e-3)).min(1.0); } else { down[v] = (r(v) * std::f32::consts::SQRT_2).min(1.0); } }
        }
    }
    if even { for (s, k) in size.iter_mut().zip(even_factor(m, &fnorm, &vn)) { *s *= k; } }
    let (mut a, mut b) = (t * (1.0 + off) * 0.5, -t * (1.0 - off) * 0.5); if p.bool("use_flip_normals") != (t < 0.0) { std::mem::swap(&mut a, &mut b); }
    let shell = |v: usize, d: f32| m.positions[v] + vn[v] * (d * size[v] * if d > 0.0 { up[v] } else { down[v] });
    // Border edges with the corner that walks them.
    let mut border: Vec<(u32, u32, u32)> = vec![]; if rim { for f in 0..nf { let r = m.face(f); for c in r { let e = m.corner_edge[c]; if sides[e as usize].1 == 1 { border.push((e, c as u32, f as u32)); } } } border.sort_unstable(); }
    let mut on = vec![false; nv]; for b in &border { for v in m.edges[b.0 as usize] { on[v as usize] = true; } } let rim_verts: Vec<u32> = (0..nv as u32).filter(|v| on[*v as usize]).collect();
    // Where the second shell's vertices and edges are; with the rim alone only the border has them.
    let (mut at, mut vs): (Vec<u32>, Vec<u32>) = ((0..nv as u32).map(|v| v + nv as u32).collect(), (0..nv as u32).chain(0..nv as u32).collect()); if only { vs.truncate(nv); for (i, &v) in rim_verts.iter().enumerate() { at[v as usize] = (nv + i) as u32; vs.push(v); } }
    let positions: Vec<Vec3> = vs.iter().enumerate().map(|(i, &v)| shell(v as usize, if i < nv { a } else { b })).collect();
    let mut edges = m.edges.clone(); let mut es: Vec<u32> = (0..ne as u32).collect(); let second: Vec<u32> = if only { border.iter().map(|b| b.0).collect() } else { (0..ne as u32).collect() };
    for &e in &second { edges.push(m.edges[e as usize].map(|v| at[v as usize])); es.push(e); } let uprights = edges.len(); for &v in &rim_verts { edges.push([v, at[v as usize]]); es.push(NONE); }
    let (mut offsets, mut cv, mut cs, mut fs) = (m.face_offsets.clone(), m.corner_vert.clone(), (0..m.corners_len() as u32).collect::<Vec<_>>(), (0..nf as u32).collect::<Vec<_>>()); if offsets.is_empty() { offsets.push(0); }
    let mut ce = m.corner_edge.clone(); let mut post = vec![NONE; nv]; for (i, &v) in rim_verts.iter().enumerate() { post[v as usize] = (uprights + i) as u32; }
    if !only { for f in 0..nf { let r = m.face(f); for c in std::iter::once(r.start).chain((r.start + 1..r.end).rev()) { cv.push(at[m.corner_vert[c] as usize]); cs.push(c as u32); ce.push(ne as u32 + m.corner_edge[if c == r.start { r.end } else { c } - 1]); } offsets.push(cv.len() as u32); fs.push(f as u32); } }
    let shells = fs.len();
    for (i, &(e, c, f)) in border.iter().enumerate() { let r = m.face(f as usize); let d = if c as usize + 1 == r.end { r.start } else { c as usize + 1 } as u32; let (x, y) = (m.corner_vert[c as usize], m.corner_vert[d as usize]); cv.extend([y, x, at[x as usize], at[y as usize]]); cs.extend([d, c, c, d]); ce.extend([e, post[x as usize], ne as u32 + if only { i as u32 } else { e }, post[y as usize]]); offsets.push(cv.len() as u32); fs.push(f); }
    let nc = m.corners_len(); let mut o = assemble(m, Parts { positions, verts: Src::One(vs), edges, edge_src: es, offsets, corner_vert: cv, corners: Src::One(cs), faces: fs, corner_edge: Some(ce) });
    let (mo, mr) = (p.i32("material_offset"), p.i32("material_offset_rim")); if mo != 0 || mr != 0 { shift_materials(&mut o, |f| if f < nf { 0 } else if f < shells { mo } else { mr })?; }
    if o.attr("custom_normal").is_some() { let flat = o.face_normals(); let of = o.corner_faces(); let v: Vec<Vec3> = o.vec3s("custom_normal", Domain::Corner).unwrap_or(&[]).iter().enumerate().map(|(c, n)| { let f = of[c] as usize; if f < nf { *n } else if f < shells { -*n } else { flat[f] } }).collect(); debug_assert!(v.len() >= nc); o.set_attr("custom_normal", Domain::Corner, AttrData::Float3(v))?; }
    let mark = |o: &mut Mesh, name: &str, add: &dyn Fn(usize) -> Option<f32>| -> Result<()> { let mut v = o.floats(name, Domain::Edge).map(|v| v.to_vec()).unwrap_or_else(|| vec![0.0; o.edges_len()]); for (i, x) in v.iter_mut().enumerate() { if let Some(a) = add(i) { *x = (*x + a).clamp(0.0, 1.0); } } o.set_attr(name, Domain::Edge, AttrData::Float(v)) };
    let (ci, co, cr) = (p.f32("edge_crease_inner"), p.f32("edge_crease_outer"), p.f32("edge_crease_rim"));
    if ci != 0.0 || co != 0.0 || cr != 0.0 { mark(&mut o, "crease_edge", &|i| if i >= uprights { Some(cr) } else if i < ne { (sides[i].1 == 1).then_some(co) } else { (sides[second[i - ne] as usize].1 == 1).then_some(ci) })?; }
    let bw = p.f32("bevel_convex"); if bw != 0.0 {
        let bends: Vec<f32> = sides.iter().enumerate().map(|(e, (x, k))| if *k == 2 { bend(m, e, x, &fnorm) } else { 0.0 }).collect(); let add = bw.max(0.0);
        mark(&mut o, "bevel_weight_edge", &|i| if i >= uprights { None } else if i < ne { (bends[i] > 1e-4).then_some(add) } else { (bends[second[i - ne] as usize] < -1e-4).then_some(add) })?;
    }
    let end = o.verts_len() as u32; add_group(&mut o, p.str("shell_vertex_group"), nv as u32..end); let ends: SmallVec<[u32; 16]> = rim_verts.iter().flat_map(|&v| [v, at[v as usize]]).collect(); add_group(&mut o, p.str("rim_vertex_group"), ends.into_iter());
    Ok(o)
}

pub fn wireframe(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    let (nv, nf) = (m.verts_len(), m.faces_len()); let (t, off) = (p.f32("thickness"), p.f32("offset")); let even = p.bool("use_even_offset"); let keep = !p.bool("use_replace");
    let fnorm = m.face_normals(); let vn = m.vertex_normals(); let sides = edge_sides(m); let outer = p.bool("use_boundary");
    let g = p.f32("thickness_vertex_group"); let mut size: Vec<f32> = match group_of(m, p) { Some(w) => w.iter().map(|w| g + (1.0 - g) * w).collect(), None => vec![1.0; nv] };
    if p.bool("use_relative_offset") { let mut l = vec![(0.0f32, 0u32); nv]; for e in &m.edges { let d = m.positions[e[0] as usize].distance(m.positions[e[1] as usize]); for &v in e { let x = &mut l[v as usize]; x.0 += d; x.1 += 1; } } for (s, l) in size.iter_mut().zip(l) { *s *= if l.1 > 0 { l.0 / l.1 as f32 } else { 1.0 }; } }
    // Vertices without a face carry no frame.
    let mut used = vec![false; nv]; for &v in &m.corner_vert { used[v as usize] = true; }
    let mut positions = if keep { m.positions.clone() } else { vec![] }; let mut vs: Vec<u32> = if keep { (0..nv as u32).collect() } else { vec![] }; let mut pair = vec![NONE; nv];
    for v in 0..nv { if !used[v] { continue; } pair[v] = positions.len() as u32; let d = t * 0.5 * size[v]; positions.push(m.positions[v] - vn[v] * (d * (1.0 - off))); positions.push(m.positions[v] + vn[v] * (d * (1.0 + off))); vs.extend([v as u32; 2]); }
    // A point in the face's plane at the frame's half width from both edges, given their inward directions.
    let border = |v: usize, a: Vec3, b: Vec3| { let d = t * 0.5 * size[v]; let dir = (a + b).normalize_or(a); let len = if even { d / dir.dot(a).max(0.05) } else { d }; m.positions[v] + dir * len + vn[v] * (d * off) };
    // The same from a corner's own two edges, which on a bent face need not lie in its plane.
    let inset_at = |v: usize, next: usize, prev: usize, n: Vec3| {
        let d = t * 0.5 * size[v]; let (a, b) = ((m.positions[next] - m.positions[v]).normalize_or_zero(), (m.positions[prev] - m.positions[v]).normalize_or_zero()); let turn = a.cross(b).dot(n); let mid = a + b;
        let dir = if mid.length() < 1e-4 { n.cross(a).normalize_or_zero() } else if turn < 0.0 { -mid.normalize() } else { mid.normalize() }; let len = if even { d / dir.cross(a).length().max(0.05) } else { d }; m.positions[v] + dir * len + vn[v] * (d * off)
    };
    let (mut offsets, mut cv, mut cs, mut fs) = if keep { (m.face_offsets.clone(), m.corner_vert.clone(), (0..m.corners_len() as u32).collect::<Vec<_>>(), (0..nf as u32).collect::<Vec<_>>()) } else { (vec![0], vec![], vec![], vec![]) }; if offsets.is_empty() { offsets.push(0); } let first = fs.len();
    // Outward directions of the border at each vertex.
    let mut out: Vec<SmallVec<[Vec3; 2]>> = vec![]; if outer { out.resize(nv, SmallVec::new()); for f in 0..nf { let r = m.face(f); for c in r.clone() { if sides[m.corner_edge[c] as usize].1 != 1 { continue; } let (a, b) = (m.corner_vert[c] as usize, m.corner_vert[if c + 1 == r.end { r.start } else { c + 1 }] as usize); let o = (m.positions[b] - m.positions[a]).cross(fnorm[f]).normalize_or_zero(); out[a].push(o); out[b].push(o); } } }
    let mut rim = vec![NONE; nv];
    for f in 0..nf {
        let r = m.face(f); let n = r.len(); let c = |i: usize| r.start + i % n; let v = |i: usize| m.corner_vert[c(i)] as usize;
        let mut inset: SmallVec<[u32; 8]> = SmallVec::new();
        for i in 0..n {
            inset.push(positions.len() as u32); positions.push(inset_at(v(i), v(i + 1), v(i + n - 1), fnorm[f])); vs.push(v(i) as u32);
            if outer && sides[m.corner_edge[c(i)] as usize].1 == 1 { for x in [v(i), v(i + 1)] { if rim[x] == NONE { rim[x] = positions.len() as u32; let o = &out[x]; positions.push(border(x, o[0], o[o.len() - 1])); vs.push(x as u32); } } }
        }
        for i in 0..n {
            let j = (i + 1) % n; let (a, b, x, y) = (inset[i], inset[j], pair[v(i)], pair[v(j)]); let (ci, cj) = (c(i) as u32, c(j) as u32);
            let mut quad = |q: [u32; 4], s: [u32; 4]| { cv.extend(q); cs.extend(s); offsets.push(cv.len() as u32); fs.push(f as u32); };
            quad([a, b, y, x], [ci, cj, cj, ci]); quad([b, a, x + 1, y + 1], [cj, ci, ci, cj]);
            if outer && sides[m.corner_edge[c(i)] as usize].1 == 1 { let (a, b) = (rim[v(i)], rim[v(j)]); quad([b, a, x, y], [cj, ci, ci, cj]); quad([a, b, y + 1, x + 1], [ci, cj, cj, ci]); }
        }
    }
    let (edges, es) = if keep { (m.edges.clone(), (0..m.edges_len() as u32).collect()) } else { (vec![], vec![]) }; let frame = edges.len();
    let mut o = assemble(m, Parts { positions, verts: Src::One(vs), edges, edge_src: es, offsets, corner_vert: cv, corners: Src::One(cs), faces: fs, corner_edge: None });
    if o.attr("custom_normal").is_some() { o.attributes.shift_remove("custom_normal"); }
    let mo = p.i32("material_offset"); if mo != 0 { shift_materials(&mut o, |f| if f < first { 0 } else { mo })?; }
    if p.bool("use_crease") {
        // Edges from the frame's ridges to the insets; the ridges themselves run between two points of `pair`.
        let mut ridge = vec![false; o.verts_len()]; for &x in &pair { if x != NONE { ridge[x as usize] = true; ridge[x as usize + 1] = true; } } let k = p.f32("crease_weight");
        let mut v = o.floats("crease_edge", Domain::Edge).map(|v| v.to_vec()).unwrap_or_else(|| vec![0.0; o.edges_len()]); for (x, e) in v.iter_mut().zip(&o.edges).skip(frame) { if ridge[e[0] as usize] != ridge[e[1] as usize] { *x = k; } } o.set_attr("crease_edge", Domain::Edge, AttrData::Float(v))?;
    }
    Ok(o)
}
