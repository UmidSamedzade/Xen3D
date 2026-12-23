//! Shapes of the objects whose data is a `Block`: lattices, metaballs, point clouds and volumes.
use crate::{cache::{self, Hash}, world::{cached, Frame, Made}};
use std::sync::Arc;
use xen_core::*;

/// A lattice's points or a point cloud as a mesh of vertices, a metaball family as its surface, a volume as an empty mesh with grids beside it.
pub fn base(f: &Frame, id: Id<Object>, block: Id<Block>) -> Result<Made> {
    let b = f.doc.blocks.get(block).ok_or_else(|| XenError::not_found("its data (it was deleted)"))?;
    match &b.data {
        BlockData::Lattice(l) => cached(Hash::new("lattice").add(&f.doc.blocks.item_stamp(block)).end(), || Ok((points(b, l), vec![]))).map(|r| r.0),
        BlockData::Points(m) => Ok(Made { key: cache::name(m), mesh: m.clone(), volumes: None }),
        BlockData::Volume(g) => { let g = Arc::new(g.clone()); let mut h = Hash::new("volume"); h.add(&f.doc.blocks.item_stamp(block)); Ok(Made { key: h.end(), mesh: Arc::new(Mesh { name: b.name.clone(), materials: b.materials.clone(), face_offsets: vec![0], ..Default::default() }), volumes: Some(g) }) }
        BlockData::Meta(_) => crate::metaball::base(f, id, b),
        _ => Err(XenError::invalid("has no shape")),
    }
}
/// The points as they lie, with shape keys mixed and weights as vertex groups.
pub fn points(b: &Block, l: &Lattice) -> Mesh {
    let mut m = Mesh { name: b.name.clone(), positions: l.points.clone(), face_offsets: vec![0], shape_keys: l.shape_keys.clone(), ..Default::default() };
    if let Some(k) = &m.shape_keys { let (v, t): (Vec<f32>, f32) = (k.keys.iter().map(|k| k.value).collect(), k.eval_time); m.positions = xen_anim::mix_shape_keys_with(&m, &v, t); m.shape_keys = None; }
    if !l.weights.is_empty() { m.vertex_groups = l.weights.keys().cloned().collect(); m.weights = (0..m.positions.len()).map(|i| l.weights.values().enumerate().filter_map(|(g, w)| w.get(i).filter(|w| **w != 0.0).map(|w| (g as u16, *w))).collect()).collect(); } m
}
