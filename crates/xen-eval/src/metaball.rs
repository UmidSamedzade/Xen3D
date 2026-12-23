//! Metaballs melt together with those whose object names differ only in the number at the end. The first of such a family carries the surface.
use crate::{cache::Hash, world::{cached, Frame, Made}};
use std::{fmt::Debug, sync::Arc};
use xen_core::*;

fn split(name: &str) -> (&str, i64) { match name.rsplit_once('.') { Some((b, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => (b, n.parse().unwrap_or(i64::MAX)), _ => (name, -1) } }
/// The metaball objects of the family in the scene, the one that carries the surface first.
pub fn family(d: &Document, id: Id<Object>) -> Vec<Id<Object>> {
    let Some(o) = d.objects.get(id) else { return vec![] }; let base = split(&o.name).0; let ball = |o: &Object| matches!(o.data, ObjectData::Block(b) if d.blocks.get(b).is_some_and(|b| b.kind == "MetaBall"));
    let mut v: Vec<(i64, Id<Object>)> = d.scene_objects().into_iter().map(|o| o.0).chain([id]).filter_map(|i| { let o = d.objects.get(i)?; let (b, n) = split(&o.name); (b == base && ball(o)).then_some((n, i)) }).collect(); v.sort_unstable(); v.dedup(); v.into_iter().map(|x| x.1).collect()
}
pub fn base(f: &Frame, id: Id<Object>, b: &Block) -> Result<Made> {
    let all = family(&f.doc, id); if all.first().is_some_and(|x| *x != id) { return Ok(Made { mesh: Arc::new(Mesh { name: b.name.clone(), face_offsets: vec![0], ..Default::default() }), key: Hash::new("no metaball").end(), volumes: None }); }
    let own = f.matrix(id).as_dmat4().inverse(); let mut parts: Vec<(&MetaElement, Mat4)> = vec![]; let size = b.props.f32(if f.render { "render_resolution" } else { "resolution" }); let mut h = Hash::new("metaball"); h.add(&size as &dyn Debug).add(&b.props.f32("threshold")).add(&b.materials);
    for i in all { let ObjectData::Block(k) = f.object(i)?.data else { continue }; let Some(Block { data: BlockData::Meta(e), .. }) = f.doc.blocks.get(k) else { continue }; let m = (own * f.matrix(i).as_dmat4()).as_mat4(); h.mat(&m).add(e); parts.extend(e.iter().map(|e| (e, m))); }
    cached(h.end(), || { let mut m = xen_mesh::metaball::polygonize(&b.name, &parts, size, b.props.f32("threshold"))?; m.materials.clone_from(&b.materials); Ok((m, vec![])) }).map(|r| r.0)
}
