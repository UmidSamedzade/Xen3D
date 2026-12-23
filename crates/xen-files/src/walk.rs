//! The scene as files that keep a hierarchy want it: objects with their parents, evaluated at one frame after another.
use std::{collections::{HashMap, HashSet}, sync::Arc};
use xen_anim::Evaluator;
use xen_core::*;

/// What stands in for a rig or a subdivision in the file is taken out of the evaluation.
pub struct Walk { pub doc: Document, pub order: Vec<Id<Object>>, /// Written only as places in the hierarchy.
    pub bare: HashSet<Id<Object>>, pub skins: HashMap<Id<Object>, Id<Object>>, pub smooth: HashSet<Id<Object>>, /// Meshes that keep their shape keys, as they are without them.
    pub shaped: HashMap<Id<Object>, Arc<Mesh>>, pub render: bool }
pub struct Wants { pub render: bool, pub skins: bool, pub shapes: bool, /// IGNORE, TESSELLATE or BEST_MATCH.
    pub subdivision: String, /// Objects by hidden collections and their own switches are left out.
    pub hidden: bool }
pub struct Now { pub eval: EvalScene, pub world: HashMap<Id<Object>, Mat4>, pub poses: HashMap<Id<Object>, xen_anim::Pose>, /// Copies that instancers make.
    pub made: Vec<usize>, pub own: HashMap<Id<Object>, usize> }

impl Walk {
    pub fn new(doc: &Document, objects: &[Id<Object>], w: &Wants) -> Result<Self> {
        let mut d = doc.clone(); let hidden: HashMap<Id<Object>, bool> = doc.scene_objects().into_iter().collect(); let mut order: Vec<Id<Object>> = vec![]; let mut bare = HashSet::new(); let mut seen = HashSet::new();
        for &id in objects {
            let o = doc.objects.get(id).ok_or_else(|| XenError::not_found("exported object"))?; if !w.hidden && (hidden.get(&id).copied().unwrap_or(false) || o.props.bool(if w.render { "hide_render" } else { "hide_viewport" })) { continue; }
            if seen.insert(id) { order.push(id); } bare.remove(&id);
            let mut p = o.parent; while let Some(i) = p { if !seen.insert(i) { break; } order.push(i); bare.insert(i); p = doc.objects.get(i).and_then(|o| o.parent); }
        }
        let (mut skins, mut smooth) = (HashMap::new(), HashSet::new());
        for &id in &order {
            let Some(o) = d.objects.get_mut(id) else { continue }; let on = |m: &Modifier| if w.render { m.show_render } else { m.show_viewport };
            if w.subdivision != "TESSELLATE" && let Some(i) = o.modifiers.iter().rposition(on) && o.modifiers[i].kind == "SUBSURF" && matches!(o.data, ObjectData::Mesh(_)) { let best = w.subdivision == "BEST_MATCH"; if best { smooth.insert(id); } o.modifiers.remove(i); }
            if w.skins && let Some(i) = o.modifiers.iter().position(|m| m.kind == "ARMATURE" && on(m)) && let Some(a) = o.modifiers[i].props.object("object") && matches!(doc.objects.get(a).map(|o| o.data), Some(ObjectData::Armature(_))) && seen.contains(&a) { o.modifiers.remove(i); skins.insert(id, a); }
        }
        let mut shaped = HashMap::new();
        if w.shapes { for &id in &order { let Some(o) = d.objects.get(id) else { continue }; if let ObjectData::Mesh(m) = o.data && o.modifiers.is_empty() && let Some(m) = d.mesh(m) && let Some(k) = m.shape_keys.as_ref().filter(|k| k.relative && k.keys.len() > 1 && k.keys.iter().all(|k| k.positions.len() == m.positions.len())) { let mut b = (**m).clone(); b.positions = k.keys[0].positions.clone(); shaped.insert(id, Arc::new(b)); } } }
        Ok(Self { doc: d, order, bare, skins, smooth, shaped, render: w.render })
    }
    pub fn at(&self, frame: f32) -> Result<Now> {
        let eval = xen_eval::evaluate(&self.doc, &xen_eval::EvalOptions { frame, render: self.render })?; let mut e = Evaluator::new(&self.doc, frame).lenient(true); let mut world = HashMap::new(); let mut poses = HashMap::new();
        for &id in &self.order { world.insert(id, e.world(id)?.as_mat4()); if matches!(self.doc.objects.get(id).map(|o| o.data), Some(ObjectData::Armature(_))) { poses.insert(id, e.pose(id)?); } }
        let mut own: HashMap<Id<Object>, usize> = HashMap::new(); let mut made = vec![];
        for (i, x) in eval.instances.iter().enumerate() { let near = |m: &Mat4| m.abs_diff_eq(x.matrix, 1e-5 * (1.0 + m.w_axis.truncate().abs().max_element())); let here = world.get(&x.object).is_some_and(near); if here && !own.contains_key(&x.object) { own.insert(x.object, i); } else { made.push(i); } }
        Ok(Now { eval, world, poses, made, own })
    }
}
/// The frames to write: those of the scene, or where it stands.
pub fn frames(doc: &Document, all: bool) -> Vec<f32> { let s = doc.scene.get("Scene"); if all { let (a, b, k) = (s.i32("frame_start"), s.i32("frame_end"), s.i32("frame_step").max(1)); (a..=b.max(a)).step_by(k as usize).map(|f| f as f32).collect() } else { vec![doc.scene.frame] } }
/// Letters, digits and '_', not beginning with a digit; others than ASCII only where the format takes them.
pub fn valid(name: &str, unicode: bool) -> String { let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || unicode && c.is_alphanumeric() { c } else { '_' }).collect(); if s.is_empty() { "_".into() } else if s.starts_with(|c: char| c.is_ascii_digit()) { format!("_{s}") } else { s } }
pub fn unique(name: String, taken: &mut HashSet<String>) -> String { let mut n = name.clone(); let mut i = 0; while !taken.insert(n.clone()) { i += 1; n = format!("{name}_{i:03}"); } n }
