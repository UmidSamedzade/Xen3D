//! Modifiers of volume objects.
use crate::{cache::{Hash, Key, Notes}, world::{Ctx, Frame, Made}};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use xen_core::*;
use xen_modify::volume;

type Kept = Vec<(Key, Arc<Vec<VolumeGrid>>)>;
/// The latest results: volumes are few and large.
static MADE: Mutex<Kept> = Mutex::new(vec![]);
pub fn clear() { MADE.lock().unwrap_or_else(|e| e.into_inner()).clear(); }
pub fn step(f: &Frame, id: Id<Object>, m: &Modifier, now: &Made, done: &HashMap<Id<Object>, Made>) -> Result<Option<(Made, Notes)>> {
    let Some(old) = &now.volumes else { return Err(XenError::invalid(format!("{} works on volume objects only", m.kind))) }; let p = &m.props; let own = f.matrix(id); let mut h = Hash::new(&m.kind); h.key(now.key).props(&p.values).mat(&own);
    for v in p.values.values() { match v { PropValue::Ref(DataRef::Object(o)) => { h.mat(&f.matrix(*o)); if let Some(d) = done.get(o) { h.key(d.key); } } PropValue::Ref(DataRef::Block(b)) => { h.add(&f.doc.blocks.item_stamp(*b)); if let Some(DataRef::Image(i)) = f.doc.blocks.get(*b).and_then(|b| b.props.get("image")).and_then(|v| v.as_ref()) { h.add(&f.doc.images.item_stamp(i)); } } _ => {} } }
    let key = h.end(); let made = |v| Ok(Some((Made { mesh: now.mesh.clone(), key, volumes: Some(v) }, Notes::default()))); if let Some(v) = MADE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == key).map(|e| e.1.clone()) { return made(v); }
    let ctx = Ctx { frame: f, own, done, placed: Default::default() }; let v = Arc::new(if m.kind == "MESH_TO_VOLUME" { if p.object("object").is_none() { return Ok(None); } volume::from_mesh(p, &ctx)? } else { old.iter().map(|g| volume::displace(g, p, &ctx)).collect::<Result<Vec<_>>>()? });
    let mut k = MADE.lock().unwrap_or_else(|e| e.into_inner()); k.push((key, v.clone())); if k.len() > 16 { k.remove(0); } drop(k); made(v)
}
