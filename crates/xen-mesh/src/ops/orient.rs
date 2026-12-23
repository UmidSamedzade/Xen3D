//! Winding.
use super::*;
use crate::edit::*;
use rayon::prelude::*;

/// Reverses the chosen faces in place; corner data stays with its vertex.
pub(crate) fn flip(m: &mut Mesh, on: &[bool]) { m.flip_faces(Some(on)) }
pub fn reverse_faces(m: &mut Mesh, faces: Option<&[u32]>) -> Result<()> { let on = flags_or_all(m.faces_len(), faces, "face")?; flip(m, &on); Ok(()) }

/// The lowest face of each face's island, over edges with two sides.
fn islands(n: usize, side: &[[u32; 2]], uses: &[u32], face: &[u32]) -> Vec<u32> {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed}; let up: Vec<AtomicU32> = (0..n as u32).map(AtomicU32::new).collect();
    let root = |mut f: u32| loop { let p = up[f as usize].load(Relaxed); if p == f { return f; } let q = up[p as usize].load(Relaxed); if q != p { let _ = up[f as usize].compare_exchange(p, q, Relaxed, Relaxed); } f = q; };
    // The higher root always goes under the lower one, so the outcome does not depend on who comes first.
    side.par_iter().zip(uses).with_min_len(PAR).for_each(|(s, u)| if *u == 2 { let (a, b) = (face[s[0] as usize], face[s[1] as usize]); loop { let (x, y) = (root(a), root(b)); if x == y || up[x.max(y) as usize].compare_exchange(x.max(y), x.min(y), Relaxed, Relaxed).is_ok() { break; } } });
    (0..n as u32).into_par_iter().with_min_len(PAR).map(root).collect()
}

/// Makes winding consistent over each connected island and turns it outward: closed islands by their volume, open ones by the face farthest from
/// their middle. A flat island keeps the side most of that face shows.
pub fn recalc_face_normals(m: &mut Mesh, faces: Option<&[u32]>) -> Result<()> {
    let on = flags_or_all(m.faces_len(), faces, "face")?; let nf = m.faces_len();
    let mut side = vec![[NONE; 2]; m.edges_len()]; let mut uses = vec![0u32; m.edges_len()];
    for f in 0..nf { if on[f] { for c in m.face(f) { let e = m.corner_edge[c] as usize; if uses[e] < 2 { side[e][uses[e] as usize] = c as u32; } uses[e] += 1; } } }
    // Islands as a union-find that also knows whether a face runs with or against its root (the lowest face).
    let face = m.corner_faces(); let differ = |s: &[u32; 2]| m.corner_vert[s[0] as usize] == m.corner_vert[s[1] as usize]; let alike = !side.par_iter().zip(&uses).with_min_len(PAR).any(|(s, u)| *u == 2 && differ(s));
    // Mostly all faces agree already; then the islands are found on all processors.
    let mut up: Vec<u32> = if alike { islands(nf, &side, &uses, &face) } else { (0..nf as u32).collect() }; let mut odd = vec![false; nf];
    fn root(up: &mut [u32], odd: &mut [bool], f: u32) -> (u32, bool) { let (mut r, mut o) = (f, false); while up[r as usize] != r { o ^= odd[r as usize]; r = up[r as usize]; } let (mut k, mut x) = (f, o); while up[k as usize] != r && k != r { let (n, y) = (up[k as usize], x ^ odd[k as usize]); up[k as usize] = r; odd[k as usize] = x; k = n; x = y; } (r, o) }
    if !alike { for (s, u) in side.iter().zip(&uses) { if *u != 2 { continue; } let (a, b) = (face[s[0] as usize], face[s[1] as usize]); let ((x, i), (y, j)) = (root(&mut up, &mut odd, a), root(&mut up, &mut odd, b)); if x != y { let (hi, lo) = (x.max(y), x.min(y)); up[hi as usize] = lo; odd[hi as usize] = i ^ j ^ differ(s); } }
    }
    let mut turn = vec![false; nf]; if !alike { for f in 0..nf as u32 { let (r, o) = root(&mut up, &mut odd, f); up[f as usize] = r; turn[f as usize] = o; if r == f { odd[f as usize] = false; } else { odd[f as usize] = o; } } }
    let p = |v: u32| m.positions[v as usize].as_dvec3(); let origin = |f: u32| p(m.corner_vert[m.face_offsets[f as usize] as usize]); let sign = |f: usize| if turn[f] { -1.0 } else { 1.0 };
    // Doubled area normal and middle of each face, from its island's first vertex.
    let parts: Vec<(DVec3, DVec3, f64, f64)> = (0..nf).into_par_iter().with_min_len(PAR).map(|f| { if !on[f] { return Default::default(); } let v = m.face_verts(f); let n = newell(v.iter().map(|&v| m.positions[v as usize])); let o = origin(up[f]); (n, v.iter().map(|&v| p(v)).sum::<DVec3>() / v.len() as f64 - o, n.length(), n.dot(p(v[0]) - o)) }).collect();
    #[derive(Clone, Copy, Default)] struct Isle { open: bool, vol: f64, size: f64, mid: DVec3, area: f64, best: (f64, f64), turned: u32, count: u32 }
    let mut id = vec![NONE; nf]; let mut isles: Vec<Isle> = vec![]; for f in 0..nf { if !on[f] { continue; } if up[f] == f as u32 { id[f] = isles.len() as u32; isles.push(Isle { best: (-1.0, 0.0), ..Default::default() }); } id[f] = id[up[f] as usize]; let i = &mut isles[id[f] as usize]; let (_, c, a, v) = parts[f]; i.vol += sign(f) * v; i.size = i.size.max(c.abs().max_element()); i.mid += c * a; i.area += a; i.turned += turn[f] as u32; i.count += 1; }
    for (s, u) in side.iter().zip(&uses) { if *u > 0 && *u != 2 { for c in s { if *c != NONE { isles[id[face[*c as usize] as usize] as usize].open = true; } } } } if uses.iter().any(|u| *u > 2) { for f in 0..nf { if on[f] && m.face(f).any(|c| uses[m.corner_edge[c] as usize] > 2) { isles[id[f] as usize].open = true; } } }
    for i in &mut isles { if i.area > 0.0 { i.mid /= i.area; } i.open |= i.vol.abs() <= i.size * i.area * 1e-9; }
    if isles.iter().any(|i| i.open) { for f in 0..nf { if !on[f] { continue; } let i = &mut isles[id[f] as usize]; if !i.open { continue; } let (n, c, ..) = parts[f]; let c = c - i.mid; let d = c.length_squared(); if d >= i.best.0 * (1.0 - 1e-9) { let x = sign(f) * n.normalize_or_zero().dot(c.normalize_or_zero()); if d > i.best.0 * (1.0 + 1e-9) || x.abs() > i.best.1.abs() { i.best = (d, x); } } } }
    // Too flat to tell: keep what most of its faces show.
    let out: Vec<bool> = isles.iter().map(|i| if !i.open { i.vol > 0.0 } else if i.best.1.abs() > 1e-6 { i.best.1 > 0.0 } else { i.turned * 2 <= i.count }).collect(); for f in 0..nf { if on[f] && !out[id[f] as usize] { turn[f] ^= true; } }
    for (t, o) in turn.iter_mut().zip(&on) { *t &= *o; } if turn.iter().any(|t| *t) { flip(m, &turn); } Ok(())
}
