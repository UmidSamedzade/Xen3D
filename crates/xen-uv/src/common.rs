//! UV map access, islands and small mesh helpers.
use xen_core::{Mesh, Result, Vec2, XenError};

pub(crate) fn check_faces(m: &Mesh, faces: Option<&[bool]>) -> Result<()> {
    match faces {
        Some(f) if f.len() != m.faces_len() => Err(XenError::invalid(format!("face selection has {} entries; the mesh has {} faces", f.len(), m.faces_len()))),
        _ => Ok(()),
    }
}

/// Name of the active UV map, creating "UVMap" when there is none.
pub(crate) fn ensure_uv(m: &mut Mesh) -> Result<String> {
    if m.uv_maps.is_empty() { m.set_uv("UVMap", vec![])?; m.active_uv = 0; }
    let name = m.uv_maps.get(m.active_uv).ok_or_else(|| XenError::invalid(format!("active UV map {} of {}", m.active_uv, m.uv_maps.len())))?.clone();
    match m.uv(&name) {
        Some(u) if u.len() == m.corners_len() => {
            if let Some(c) = u.iter().position(|p| !p.is_finite()) { return Err(XenError::invalid(format!("UV map '{name}' has a non-finite value at corner {c}"))); }
            Ok(name)
        }
        _ => Err(XenError::invalid(format!("UV map '{name}' has no corner data"))),
    }
}

pub(crate) fn read_uv(m: &Mesh, name: &str) -> Vec<Vec2> { m.uv(name).map(|u| u.to_vec()).unwrap_or_default() }

pub(crate) fn root(p: &mut [u32], mut i: u32) -> u32 { while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; } i }
pub(crate) fn unite(p: &mut [u32], a: u32, b: u32) { let (a, b) = (root(p, a), root(p, b)); if a != b { p[a.max(b) as usize] = a.min(b); } }

pub(crate) fn next_corner(m: &Mesh, f: usize, c: usize) -> usize { let r = m.face(f); if c + 1 == r.end { r.start } else { c + 1 } }

/// Groups of selected faces (ordered by lowest face) joined where `joined(corner a0, a1, b0, b1)` holds across a shared edge:
/// a0/b0 are the corners at one end of the edge in each face, a1/b1 at the other.
pub(crate) fn components(m: &Mesh, faces: Option<&[bool]>, joined: impl Fn(usize, [usize; 2], [usize; 2]) -> bool) -> Vec<Vec<u32>> {
    let nf = m.faces_len();
    let cf = m.corner_faces();
    let selected = |f: usize| faces.is_none_or(|s| s[f]);
    let mut parent: Vec<u32> = (0..nf as u32).collect();
    let mut first: Vec<u32> = vec![u32::MAX; m.edges_len()];
    for c in 0..m.corners_len() {
        let f = cf[c] as usize;
        if !selected(f) { continue; }
        let e = m.corner_edge[c] as usize;
        if first[e] == u32::MAX { first[e] = c as u32; continue; }
        let a = first[e] as usize;
        let fa = cf[a] as usize;
        let (an, cn) = (next_corner(m, fa, a), next_corner(m, f, c));
        let (b0, b1) = if m.corner_vert[c] == m.corner_vert[a] { (c, cn) } else { (cn, c) };
        if joined(e, [a, an], [b0, b1]) { unite(&mut parent, fa as u32, f as u32); }
    }
    let mut slot = vec![u32::MAX; nf];
    let mut out: Vec<Vec<u32>> = Vec::new();
    for f in 0..nf {
        if !selected(f) { continue; }
        let r = root(&mut parent, f as u32) as usize;
        if slot[r] == u32::MAX { slot[r] = out.len() as u32; out.push(Vec::new()); }
        out[slot[r] as usize].push(f as u32);
    }
    out
}

pub(crate) fn uv_islands(m: &Mesh, uv: &[Vec2], faces: Option<&[bool]>) -> Vec<Vec<u32>> {
    let same = |a: usize, b: usize| (uv[a] - uv[b]).abs().max_element() <= 1e-6 * uv[a].abs().max_element().max(1.0);
    components(m, faces, |_, a, b| same(a[0], b[0]) && same(a[1], b[1]))
}

/// UV islands of the active map (the whole mesh is one island per connected piece when there is no map).
pub fn islands(m: &Mesh, faces: Option<&[bool]>) -> Vec<Vec<u32>> {
    match m.active_uv_map() {
        Some(uv) => uv_islands(m, uv, faces),
        None => components(m, faces, |_, _, _| true),
    }
}
