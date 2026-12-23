//! Values set by hand on animated datablocks stay until the frame or the animation changes, as in Blender.
use crate::doc::{Doc, State, Struct}; use pyo3::prelude::*; use std::collections::HashMap; use xen_anim::graph::{AnimNote, anim_note, everything}; use xen_core::*;

/// `frame` None: the frame was set and its animation is still to be applied.
#[derive(Default)]
pub struct Noted { frame: Option<f32>, items: HashMap<DataRef, (Option<AnimNote>, Option<u64>)> }

fn stamp(d: &Document, r: DataRef) -> Option<u64> { match r {
    DataRef::Object(i) => d.objects.item_stamp(i), DataRef::Mesh(i) => d.meshes.item_stamp(i), DataRef::Material(i) => d.materials.item_stamp(i), DataRef::Light(i) => d.lights.item_stamp(i), DataRef::Camera(i) => d.cameras.item_stamp(i), DataRef::World(i) => d.worlds.item_stamp(i),
    DataRef::Armature(i) => d.armatures.item_stamp(i), DataRef::Curve(i) => d.curves.item_stamp(i), DataRef::NodeGroup(i) => d.node_groups.item_stamp(i), DataRef::Block(i) => d.blocks.item_stamp(i), DataRef::Collection(i) => d.collections.item_stamp(i), DataRef::Image(_) | DataRef::Action(_) | DataRef::Scene => None,
} }
impl State {
    /// Before an update: lists the datablocks that were changed since the last one while their animation was not.
    pub fn hold(&mut self) {
        let f = self.doc.scene.frame; let n = self.noted.as_ref().filter(|n| n.frame == Some(f)); if n.is_none() || self.doc.held.frame != f { self.doc.held = Held { frame: f, ..Default::default() }; }
        let Some(n) = n else { return };
        for r in everything(&self.doc) { let Some(now) = anim_note(&self.doc, r) else { self.doc.held.owners.remove(&r); continue }; match n.items.get(&r) {
            Some((Some(old), _)) if *old != now => { self.doc.held.owners.remove(&r); } None | Some((None, _)) => { self.doc.held.owners.remove(&r); }
            Some((_, s)) => if s.is_none() || *s != stamp(&self.doc, r) { self.doc.held.owners.insert(r); },
        } }
    }
    pub fn note(&mut self) {
        let d = &self.doc; let items = everything(d).into_iter().filter_map(|r| anim_note(d, r).map(|n| (r, (Some(n), stamp(d, r))))).collect(); self.noted = Some(Noted { frame: Some(d.scene.frame), items });
    }
}
/// Around a change of keys that must not apply them: first asks whether the action is applied as it is (`done` false), then says that the new one counts as applied.
#[pyfunction] fn anim_settle(d: &Bound<'_, Doc>, owner: Option<&Bound<'_, Struct>>, done: bool) -> bool {
    let r = owner.and_then(|o| o.get().id).unwrap_or(DataRef::Scene);
    if done { let mut st = d.get().write(); let now = anim_note(&st.doc, r); let f = st.doc.scene.frame; st.noted.get_or_insert_with(|| Noted { frame: Some(f), items: HashMap::new() }).items.insert(r, (now, None)); return true; }
    let st = d.get().read(); match &st.noted { None => true, Some(n) => n.frame == Some(st.doc.scene.frame) && n.items.get(&r).and_then(|x| x.0.as_ref()) == anim_note(&st.doc, r).as_ref() }
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { m.add_function(wrap_pyfunction!(anim_settle, m)?) }
