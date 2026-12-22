//! Deleting, copying and tearing.
use super::*;
use crate::edit::*;

pub(crate) struct Sel { pub v: Vec<bool>, pub e: Vec<bool>, pub f: Vec<bool> }
impl Sel {
    pub fn new(m: &Mesh, g: &Geom) -> Result<Self> { Ok(Self { v: flags(m.verts_len(), &g.verts, "vertex")?, e: flags(m.edges_len(), &g.edges, "edge")?, f: flags(m.faces_len(), &g.faces, "face")? }) }
    /// Adds the edges and vertices of chosen faces and edges.
    pub fn close(mut self, m: &Mesh) -> Self { for f in 0..self.f.len() { if self.f[f] { for c in m.face(f) { self.e[m.corner_edge[c] as usize] = true; self.v[m.corner_vert[c] as usize] = true; } } } for (e, on) in m.edges.iter().zip(&self.e) { if *on { for &v in e { self.v[v as usize] = true; } } } self }
}
pub(crate) fn keep(m: &mut Mesh, v: &[bool], e: &[bool], f: &[bool]) {
    let src = std::mem::take(m); let mut b = Builder::with_verts(&src); b.reserve_faces(src.faces_len(), src.corners_len());
    for (i, x) in src.edges.iter().enumerate() { if e[i] { b.edge(x[0], x[1], i as u32); } } for (i, on) in f.iter().enumerate() { if *on { b.keep_face(i); } }
    b.drop_verts(v); *m = b.finish();
}
pub fn delete(m: &mut Mesh, geom: &Geom, context: DeleteContext) -> Result<()> {
    use DeleteContext::*; let s = Sel::new(m, geom)?; let (nv, ne, nf) = (m.verts_len(), m.edges_len(), m.faces_len()); let (mut v, mut e, mut f) = (vec![true; nv], vec![true; ne], vec![true; nf]);
    let edge_faces = |e: &[bool], f: &mut [bool]| for (i, on) in f.iter_mut().enumerate() { if m.face(i).any(|c| !e[m.corner_edge[c] as usize]) { *on = false; } };
    match context {
        Verts => { for i in 0..nv { v[i] = !s.v[i]; } for (i, x) in m.edges.iter().enumerate() { e[i] = v[x[0] as usize] && v[x[1] as usize]; } for (i, on) in f.iter_mut().enumerate() { *on = m.face_verts(i).iter().all(|&x| v[x as usize]); } }
        Edges => { let mut left = vec![0; nv]; for i in 0..ne { e[i] = !s.e[i]; if e[i] { for x in m.edges[i] { left[x as usize] += 1; } } } edge_faces(&e, &mut f); for i in 0..ne { if !e[i] { for x in m.edges[i] { if left[x as usize] == 0 { v[x as usize] = false; } } } } for i in 0..nv { if s.v[i] && left[i] == 0 { v[i] = false; } } }
        EdgesFaces => { for i in 0..ne { e[i] = !s.e[i]; } edge_faces(&e, &mut f); for i in 0..nf { f[i] &= !s.f[i]; } if s.f.iter().any(|x| *x) && !s.e.iter().any(|x| *x) { f.iter_mut().for_each(|x| *x = true); } }
        FacesOnly => for i in 0..nf { f[i] = !s.f[i]; },
        Faces | FacesKeepBoundary => {
            let (mut before, mut after) = (vec![0u32; ne], vec![0u32; ne]); for i in 0..nf { f[i] = !s.f[i]; for c in m.face(i) { let k = m.corner_edge[c] as usize; before[k] += 1; after[k] += f[i] as u32; } }
            for i in 0..ne { e[i] = if before[i] == 0 { !s.e[i] } else { after[i] > 0 || (context == FacesKeepBoundary && before[i] == 1) }; }
            let (mut had, mut left) = (vec![false; nv], vec![false; nv]); for i in 0..ne { for x in m.edges[i] { had[x as usize] = true; left[x as usize] |= e[i]; } } for i in 0..nv { v[i] = left[i] || (!had[i] && !s.v[i]); }
        }
    }
    keep(m, &v, &e, &f); Ok(())
}
/// Copies the elements (and what they need); returns the copies.
pub fn duplicate(m: &mut Mesh, geom: &Geom) -> Result<Geom> {
    let s = Sel::new(m, geom)?.close(m); let src = std::mem::take(m); let mut b = Builder::with_edges(&src); for f in 0..src.faces_len() { b.keep_face(f); }
    let mut map = vec![NONE; src.verts_len()]; let mut out = Geom::default();
    for v in 0..map.len() { if s.v[v] { map[v] = b.vert(src.positions[v], copy(v as u32)); out.verts.push(map[v]); } }
    for (i, e) in src.edges.iter().enumerate() { if s.e[i] { out.edges.push(b.edge(map[e[0] as usize], map[e[1] as usize], copy(i as u32))); } }
    for f in 0..s.f.len() { if s.f[f] { out.faces.push(b.face(copy(f as u32), src.face(f).map(|c| (map[src.corner_vert[c] as usize], copy(c as u32))))); } }
    *m = b.finish(); Ok(out)
}
/// Cuts the elements off the rest of the mesh; returns them.
pub fn split(m: &mut Mesh, geom: &Geom) -> Result<Geom> {
    let own = Sel::new(m, geom)?; let s = own.close(m);
    // What stays behind: an edge or vertex still used by something unchosen.
    let (nv, ne) = (m.verts_len(), m.edges_len()); let mut e_uses = vec![false; ne]; let mut e_sel = vec![false; ne]; for f in 0..m.faces_len() { for c in m.face(f) { if s.f[f] { e_sel[m.corner_edge[c] as usize] = true; } else { e_uses[m.corner_edge[c] as usize] = true; } } }
    let stay_e: Vec<bool> = (0..ne).map(|e| e_uses[e] || !s.e[e]).collect(); let mut stay_v = vec![false; nv]; for e in 0..ne { if stay_e[e] { for v in m.edges[e] { stay_v[v as usize] = true; } } } for v in 0..nv { stay_v[v] |= !s.v[v]; }
    let src = std::mem::take(m); let mut b = Builder::with_verts(&src); let mut map: Vec<u32> = (0..nv as u32).collect(); for v in 0..nv { if s.v[v] && stay_v[v] { map[v] = b.vert(src.positions[v], copy(v as u32)); } }
    for (i, e) in src.edges.iter().enumerate() { if stay_e[i] { b.edge(e[0], e[1], i as u32); } if s.e[i] { b.edge(map[e[0] as usize], map[e[1] as usize], if stay_e[i] { copy(i as u32) } else { i as u32 }); } }
    let mut out = Geom::default(); for f in 0..src.faces_len() { if s.f[f] { out.faces.push(b.face(f as u32, src.face(f).map(|c| (map[src.corner_vert[c] as usize], c as u32)))); } else { b.keep_face(f); } }
    out.verts = (0..nv).filter(|&v| s.v[v]).map(|v| map[v]).collect(); *m = b.finish();
    let sel = { let mut x = vec![false; m.verts_len()]; for &v in &out.verts { x[v as usize] = true; } x }; out.edges = (0..m.edges_len() as u32).filter(|&e| m.edges[e as usize].iter().all(|&v| sel[v as usize])).collect(); Ok(out)
}
/// Tears the mesh open along the edges. A vertex splits only where the tears cut the faces round it apart.
pub fn split_edges(m: &mut Mesh, edges: &[u32]) -> Result<()> {
    let cut = flags(m.edges_len(), edges, "edge")?; let ec = edge_corners(m); let face = m.corner_faces(); let nc = m.corners_len(); let mut p: Vec<u32> = (0..nc as u32).collect();
    for e in 0..m.edges_len() as u32 { if cut[e as usize] { continue; } let r = ec.row(e); for w in r.windows(2) { let (a, b) = (w[0], w[1]); let (na, nb) = (next_corner(m, face[a as usize], a), next_corner(m, face[b as usize], b)); if m.corner_vert[a as usize] == m.corner_vert[b as usize] { super::weld::union(&mut p, a, b); super::weld::union(&mut p, na, nb); } else { super::weld::union(&mut p, a, nb); super::weld::union(&mut p, na, b); } } }
    let src = std::mem::take(m); let mut b = Builder::with_verts(&src); let mut of = vec![NONE; nc]; let mut taken = vec![false; src.verts_len()];
    for c in 0..nc as u32 { let r = super::weld::root(&mut p, c) as usize; if of[r] == NONE { let v = src.corner_vert[c as usize]; of[r] = if std::mem::replace(&mut taken[v as usize], true) { b.vert(src.positions[v as usize], copy(v)) } else { v }; } of[c as usize] = of[r]; }
    for e in 0..src.edges_len() as u32 { let r = ec.row(e); if r.is_empty() { let x = src.edges[e as usize]; b.edge(x[0], x[1], e); } let mut from = e; for &c in r { let n = next_corner(&src, face[c as usize], c); let (x, y) = (of[c as usize], of[n as usize]); let (x, y) = if src.edges[e as usize][0] == src.corner_vert[c as usize] { (x, y) } else { (y, x) }; b.edge(x, y, from); from = copy(e); } }
    for f in 0..src.faces_len() { b.face(f as u32, src.face(f).map(|c| (of[c], c as u32))); } *m = b.finish(); Ok(())
}
