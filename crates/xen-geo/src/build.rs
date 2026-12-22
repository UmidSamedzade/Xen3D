//! Meshes from plain lists, and edges in the order Blender's nodes number them.
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::*;

/// Edges of faces: for each face from the edge that closes it on, the lower vertex first; loose edges in front.
pub fn calc_edges(m: &mut Mesh, keep: Vec<[u32; 2]>) {
    let mut at: HashMap<[u32; 2], u32, std::hash::BuildHasherDefault<Fx>> = HashMap::with_capacity_and_hasher(m.corner_vert.len() / 2 + keep.len(), Default::default()); let mut edges = keep; for (i, e) in edges.iter().enumerate() { at.entry([e[0].min(e[1]), e[0].max(e[1])]).or_insert(i as u32); }
    let mut ce = vec![0u32; m.corner_vert.len()];
    for f in 0..m.faces_len() { let r = m.face(f); let n = r.len(); for k in 0..n { let c = r.start + (k + n - 1) % n; let (a, b) = (m.corner_vert[c], m.corner_vert[r.start + k]); let e = [a.min(b), a.max(b)]; let i = *at.entry(e).or_insert_with(|| { edges.push(e); edges.len() as u32 - 1 }); ce[c] = i; } }
    m.edges = edges; m.corner_edge = ce;
}
#[derive(Default)]
pub struct Fx(u64);
impl std::hash::Hasher for Fx { fn finish(&self) -> u64 { self.0 } fn write(&mut self, b: &[u8]) { for c in b.chunks(4) { let mut x = [0u8; 4]; x[..c.len()].copy_from_slice(c); self.write_u32(u32::from_ne_bytes(x)); } } fn write_u32(&mut self, x: u32) { self.0 = (self.0.rotate_left(5) ^ x as u64).wrapping_mul(0x517c_c1b7_2722_0a95); self.0 ^= self.0 >> 29; } fn write_usize(&mut self, _: usize) {} }

pub fn flat(m: &mut Mesh) { let n = m.faces_len(); m.attributes.insert("sharp_face".into(), Attribute { domain: Domain::Face, data: AttrData::Bool(vec![true; n]) }); }
/// Corners' edges looked up from known edges.
pub fn link_edges(m: &mut Mesh) {
    let mut at: HashMap<[u32; 2], u32, std::hash::BuildHasherDefault<Fx>> = HashMap::with_capacity_and_hasher(m.edges.len(), Default::default()); for (i, e) in m.edges.iter().enumerate() { at.insert([e[0].min(e[1]), e[0].max(e[1])], i as u32); }
    let own = m.corner_faces(); m.corner_edge = (0..m.corner_vert.len()).into_par_iter().with_min_len(4096).map(|c| { let r = m.face(own[c] as usize); let (a, b) = (m.corner_vert[c], m.corner_vert[if c + 1 == r.end { r.start } else { c + 1 }]); at.get(&[a.min(b), a.max(b)]).copied().unwrap_or(0) }).collect();
}
pub fn points(positions: Vec<Vec3>, radius: Vec<f32>) -> Mesh { let mut m = Mesh { positions, ..Default::default() }; m.attributes.insert("radius".into(), Attribute { domain: Domain::Point, data: AttrData::Float(radius) }); m }
