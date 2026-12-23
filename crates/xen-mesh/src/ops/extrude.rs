//! Extrusion and spin.
use super::*;
use crate::edit::*;
use std::collections::HashMap;

/// Edges on the rim of the chosen faces (one chosen face each), their corner there, and whether any chosen face touches an unchosen one.
fn rim(m: &Mesh, on: &[bool]) -> (Vec<u32>, bool) {
    let mut inside = vec![0u32; m.edges_len()]; let mut out = vec![false; m.edges_len()]; for f in 0..on.len() { for c in m.face(f) { let e = m.corner_edge[c] as usize; if on[f] { inside[e] += 1; } else { out[e] = true; } } }
    let mut l = vec![]; for f in 0..on.len() { if on[f] { for c in m.face(f) { if inside[m.corner_edge[c] as usize] == 1 { l.push(c as u32); } } } } (l, (0..inside.len()).any(|e| inside[e] > 0 && out[e]))
}
/// Returns the new top: move its vertices to give the extrusion its height. The faces given are replaced by the top where they border others;
/// a free-standing sheet keeps them as its turned-over bottom (as does `keep_orig`).
pub fn extrude_face_region(m: &mut Mesh, faces: &[u32], opt: &ExtrudeOptions) -> Result<Geom> { sweep(m, faces, 1, opt.keep_orig, false, opt.flip_normals, |p, _| p) }

/// The region carried through `steps` places; `at(p, i)` puts vertex p at step i (1..=steps).
fn sweep(m: &mut Mesh, faces: &[u32], steps: u32, keep_orig: bool, caps: bool, flip: bool, at: impl Fn(Vec3, u32) -> Vec3) -> Result<Geom> {
    let on = flags(m.faces_len(), faces, "face")?; if !on.iter().any(|x| *x) { return Ok(Geom::default()); } let (rim, joined) = rim(m, &on); let keep = keep_orig || !joined || caps; let face = m.corner_faces(); let ec = edge_corners(m);
    let src = std::mem::take(m); let nv = src.verts_len(); let mut b = Builder::with_verts(&src); let mut out = Geom::default();
    // A vertex or edge wholly inside a region that goes moves up instead of staying behind.
    let (mut e_out, mut e_in, mut v_in, mut v_out, mut on_rim) = (vec![false; src.edges_len()], vec![false; src.edges_len()], vec![false; nv], vec![keep; nv], vec![false; nv]);
    for f in 0..on.len() { for c in src.face(f) { let e = src.corner_edge[c] as usize; if on[f] { e_in[e] = true; v_in[src.corner_vert[c] as usize] = true; } else { e_out[e] = true; } } }
    for &c in &rim { e_out[src.corner_edge[c as usize] as usize] = true; for v in src.edges[src.corner_edge[c as usize] as usize] { on_rim[v as usize] = true; } }
    for (i, e) in src.edges.iter().enumerate() { if e_out[i] || !e_in[i] || keep { b.edge(e[0], e[1], i as u32); for v in e { v_out[*v as usize] = true; } } }
    let mut rings: Vec<Vec<u32>> = vec![(0..nv as u32).collect()]; for i in 1..=steps { let mut r = vec![NONE; nv]; for v in 0..nv { if v_in[v] && (on_rim[v] || i == steps || caps) { r[v] = b.vert(at(src.positions[v], i), if v_out[v] || i < steps { copy(v as u32) } else { v as u32 }); } } rings.push(r); }
    let top = &rings[steps as usize]; out.verts = top.iter().copied().filter(|v| *v != NONE).collect();
    for (i, e) in src.edges.iter().enumerate() { if e_in[i] { out.edges.push(b.edge(top[e[0] as usize], top[e[1] as usize], if e_out[i] || keep { copy(i as u32) } else { i as u32 })); } }
    for f in 0..src.faces_len() {
        if !on[f] { b.keep_face(f); continue; } let r = src.face(f); let corner = |c: usize, k: bool| (top[src.corner_vert[c] as usize], if k { c as u32 } else { copy(c as u32) });
        if caps { b.keep_face(f); }
        else if keep { b.face(f as u32, r.clone().map(|c| { let c = if c == r.start { c } else { r.end - (c - r.start) }; (src.corner_vert[c], c as u32) })); }
        let from = if keep { copy(f as u32) } else { f as u32 }; out.faces.push(if flip { b.face(from, r.clone().map(|c| corner(if c == r.start { c } else { r.end - (c - r.start) }, !keep))) } else { b.face(from, r.map(|c| corner(c, !keep))) });
    }
    if caps { for ring in &rings[1..steps as usize] { for f in 0..on.len() { if on[f] { b.face(copy(f as u32), src.face(f).map(|c| (ring[src.corner_vert[c] as usize], copy(c as u32)))); } } } }
    for w in rings.windows(2) { for &c in &rim { let f = face[c as usize]; let n = next_corner(&src, f, c); let (x, y) = (src.corner_vert[c as usize] as usize, src.corner_vert[n as usize] as usize); 
        // Side faces take after the face outside. On an open border they start blank, as in Blender, unless the sheet stays.
        let (cx, cy, f) = match ec.row(src.corner_edge[c as usize]).iter().find(|&&o| !on[face[o as usize] as usize]) { Some(&o) => { let g = face[o as usize]; let p = next_corner(&src, g, o); if src.corner_vert[o as usize] == x as u32 { (copy(o), copy(p), copy(g)) } else { (copy(p), copy(o), copy(g)) } } None if keep => (copy(c), copy(n), copy(f)), None => (NONE, NONE, NONE) };
        if flip { b.face(f, [(w[0][y], cy), (w[0][x], cx), (w[1][x], cx), (w[1][y], cy)]); } else { b.face(f, [(w[0][x], cx), (w[0][y], cy), (w[1][y], cy), (w[1][x], cx)]); } } }
    let keep_v: Vec<bool> = (0..b.positions.len()).map(|v| v >= nv || v_out[v] || !v_in[v]).collect(); let mut map = vec![NONE; keep_v.len()]; let mut k = 0; for (i, x) in keep_v.iter().enumerate() { if *x { map[i] = k; k += 1; } }
    b.drop_verts(&keep_v); out.verts.iter_mut().for_each(|v| *v = map[*v as usize]); let e_top = out.edges; *m = b.finish(); // edges listed are all distinct, so their numbers hold
    out.edges = e_top; Ok(out)
}
/// Each face rises alone. Returns the tops.
pub fn extrude_discrete_faces(m: &mut Mesh, faces: &[u32]) -> Result<Vec<u32>> {
    let on = flags(m.faces_len(), faces, "face")?; let src = std::mem::take(m); let mut b = Builder::with_edges(&src); let mut top = vec![NONE; on.len()];
    for f in 0..on.len() { if !on[f] { b.keep_face(f); continue; } let l: Vec<(u32, u32)> = src.face(f).map(|c| (b.vert(src.positions[src.corner_vert[c] as usize], copy(src.corner_vert[c])), c as u32)).collect(); top[f] = b.face(f as u32, l); }
    let mut out = vec![]; for f in 0..on.len() { if !on[f] { continue; } out.push(top[f]); let s = b.offsets[top[f] as usize]; let r = src.face(f); let n = r.len() as u32;
        for i in 0..n { let j = (i + 1) % n; let (x, y) = (r.start as u32 + i, r.start as u32 + j); let (tx, ty) = (b.corner_vert[(s + i) as usize], b.corner_vert[(s + j) as usize]); b.face(copy(f as u32), [(src.corner_vert[x as usize], copy(x)), (src.corner_vert[y as usize], copy(y)), (ty, copy(y)), (tx, copy(x))]); } }
    *m = b.finish(); Ok(out)
}
/// Returns the new edges, their vertices and the side faces. Winding follows a face already on the edge.
pub fn extrude_edge_only(m: &mut Mesh, edges: &[u32]) -> Result<Geom> { sweep_edges(m, edges, 1, |p, _| p) }
fn sweep_edges(m: &mut Mesh, edges: &[u32], steps: u32, at: impl Fn(Vec3, u32) -> Vec3) -> Result<Geom> {
    let on = flags(m.edges_len(), edges, "edge")?; let ec = m.edge_corners(); let face = m.corner_faces(); let src = std::mem::take(m); let mut b = Builder::with_edges(&src); for f in 0..src.faces_len() { b.keep_face(f); }
    let mut need = vec![false; src.verts_len()]; for (e, o) in src.edges.iter().zip(&on) { if *o { for v in e { need[*v as usize] = true; } } }
    let mut prev: Vec<u32> = (0..src.verts_len() as u32).collect(); let mut out = Geom::default();
    for i in 1..=steps {
        let ring: Vec<u32> = (0..need.len()).map(|v| if need[v] { b.vert(at(src.positions[v], i), copy(v as u32)) } else { NONE }).collect(); out.verts.clear(); out.edges.clear();
        for e in 0..on.len() { if !on[e] { continue; } let c = if ec[e].1 == 2 { ec[e].0[1] } else { ec[e].0[0] }; let [x, y] = src.edges[e];
            // Against the neighbour's direction.
            let (x, y, cx, cy, f) = if c == NONE { (x, y, NONE, NONE, NONE) } else { let f = face[c as usize]; let n = next_corner(&src, f, c); (src.corner_vert[n as usize], src.corner_vert[c as usize], copy(n), copy(c), copy(f)) };
            let (x, y) = (x as usize, y as usize); out.edges.push(b.edge(ring[src.edges[e][0] as usize], ring[src.edges[e][1] as usize], copy(e as u32))); out.faces.push(b.face(f, [(prev[x], cx), (prev[y], cy), (ring[y], cy), (ring[x], cx)])); }
        out.verts = ring.iter().copied().filter(|v| *v != NONE).collect(); prev = ring;
    }
    *m = b.finish(); Ok(out)
}
/// An edge from each vertex to a copy of it.
pub fn extrude_vert_indiv(m: &mut Mesh, verts: &[u32]) -> Result<Geom> {
    let on = flags(m.verts_len(), verts, "vertex")?; let src = std::mem::take(m); let mut b = Builder::with_edges(&src); for f in 0..src.faces_len() { b.keep_face(f); } let mut out = Geom::default();
    for v in 0..on.len() as u32 { if on[v as usize] { let n = b.vert(src.positions[v as usize], copy(v)); out.verts.push(n); out.edges.push(b.edge(v, n, NONE)); } } *m = b.finish(); Ok(out)
}
/// Extrudes (or duplicates) round an axis; returns the last step. Faces win over edges, edges over vertices.
pub fn spin(m: &mut Mesh, geom: &Geom, opt: &SpinOptions) -> Result<Geom> {
    let Some(axis) = opt.axis.as_dvec3().try_normalize() else { return Err(XenError::invalid("the spin axis has no length")) }; if opt.steps == 0 { return Err(XenError::invalid("spin needs at least 1 step")); }
    let cent = opt.cent.as_dvec3(); let dv = opt.dvec.as_dvec3(); let full = opt.merge && ((opt.angle.abs() as f64) - std::f64::consts::TAU).abs() < 1e-4 && dv.length() == 0.0;
    let turns: Vec<(glam::DQuat, DVec3)> = { let q = glam::DQuat::from_axis_angle(axis, opt.angle as f64 / opt.steps as f64); let mut o = vec![(glam::DQuat::IDENTITY, DVec3::ZERO)]; for i in 1..=opt.steps { let t = o[i as usize - 1].1; o.push((glam::DQuat::from_axis_angle(axis, opt.angle as f64 * i as f64 / opt.steps as f64), q * t + dv)); } o };
    let at = |p: Vec3, i: u32| { let (q, t) = turns[if full && i == opt.steps { 0 } else { i as usize }]; (q * (p.as_dvec3() - cent) + cent + t).as_vec3() };
    if opt.duplicate {
        let mut last = Geom::default(); let src = m.clone(); let s = super::remove::Sel::new(&src, geom)?.close(&src); let mut one = src.clone(); super::remove::keep(&mut one, &s.v, &s.e, &s.f); let steps = if full { opt.steps - 1 } else { opt.steps };
        for i in 1..=steps { let mut c = one.clone(); for p in &mut c.positions { *p = at(*p, i); } if let Some(k) = &mut c.shape_keys { for k in &mut k.keys { for p in &mut k.positions { *p = at(*p, i); } } } if opt.flip_normals { super::orient::flip(&mut c, &vec![true; one.faces_len()]); }
            let (v, e, f) = (m.verts_len() as u32, m.edges_len() as u32, m.faces_len() as u32); m.append(&c); last = Geom { verts: (v..m.verts_len() as u32).collect(), edges: (e..m.edges_len() as u32).collect(), faces: (f..m.faces_len() as u32).collect() }; }
        return Ok(last);
    }
    let base = m.verts_len();
    let mut last = if !geom.faces.is_empty() { sweep(m, &geom.faces, opt.steps, false, full, opt.flip_normals, at)? } else if !geom.edges.is_empty() { let g = sweep_edges(m, &geom.edges, opt.steps, at)?; if opt.flip_normals { let on = flags(m.faces_len(), &g.faces, "face")?; super::orient::flip(m, &on); } g }
        else { let mut prev = geom.verts.clone(); let src = std::mem::take(m); flags(src.verts_len(), &prev, "vertex")?; let mut b = Builder::with_edges(&src); for f in 0..src.faces_len() { b.keep_face(f); } let mut g = Geom::default(); for i in 1..=opt.steps { g = Geom::default(); for (k, &v) in geom.verts.iter().enumerate() { let n = b.vert(at(src.positions[v as usize], i), copy(v)); g.edges.push(b.edge(prev[k], n, NONE)); g.verts.push(n); prev[k] = n; } } *m = b.finish(); g };
    if full && !geom.faces.is_empty() { // the cap came round to where it started: join it to the first ring
        let mut at: HashMap<[u32; 3], u32> = HashMap::new(); for v in 0..m.verts_len().min(base) as u32 { at.entry(m.positions[v as usize].to_array().map(f32::to_bits)).or_insert(v); } let mut t: Vec<u32> = (0..m.verts_len() as u32).collect(); let on = flags(m.verts_len(), &last.verts, "vertex")?; for &v in &last.verts { if let Some(&o) = at.get(&m.positions[v as usize].to_array().map(f32::to_bits)) && !on[o as usize] { t[v as usize] = o; } } let f = std::mem::take(&mut last.faces); super::weld::weld(m, &t)?; return Ok(Geom::faces(f)); }
    if full && geom.faces.is_empty() {
        // The last ring lies on the first: fold it back.
        let first: Vec<u32> = if geom.edges.is_empty() { geom.verts.clone() } else { let mut on = vec![false; base]; for &e in &geom.edges { for v in &m.edges[e as usize] { on[*v as usize] = true; } } (0..base as u32).filter(|&v| on[v as usize]).collect() };
        let mut t: Vec<u32> = (0..m.verts_len() as u32).collect(); for (l, f) in last.verts.iter().zip(&first) { t[*l as usize] = *f; } weld(m, &t)?; last = Geom::verts(first);
    }
    Ok(last)
}
