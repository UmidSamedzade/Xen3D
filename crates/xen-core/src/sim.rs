//! Where a document keeps what its simulations have come to. Copies of the document share it, so an evaluated copy sees the frames the original has been through.
use crate::{doc::Object, pool::Id, value::PropBag, Document};
use glam::{Mat4, Quat, Vec3};
use std::{any::Any, borrow::Cow, collections::HashMap, fmt, sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex, MutexGuard, RwLock}};

/// Where simulated bodies are, frame by frame from `start`. None: at that frame animation leads the body.
#[derive(Clone, Debug, Default)]
pub struct Places { pub start: i32, pub index: HashMap<Id<Object>, usize>, pub scale: Vec<Vec3>, pub frames: Vec<Vec<Option<(Vec3, Quat)>>> }
#[derive(Default)]
struct Inner { places: RwLock<Arc<Places>>, store: Mutex<Option<Box<dyn Any + Send>>>, stamp: AtomicU64 }
#[derive(Clone, Default)]
pub struct Sims(Arc<Inner>);
impl fmt::Debug for Sims { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "Sims({})", self.stamp()) } }
impl Sims {
    /// Raised by every change, so that what was evaluated before is not taken for current.
    pub fn stamp(&self) -> u64 { self.0.stamp.load(Ordering::Acquire) }
    pub fn touch(&self) { self.0.stamp.fetch_add(1, Ordering::AcqRel); }
    /// The simulations themselves, whose type only xen-eval knows.
    pub fn store(&self) -> MutexGuard<'_, Option<Box<dyn Any + Send>>> { self.0.store.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn places(&self) -> Arc<Places> { self.0.places.read().unwrap_or_else(|e| e.into_inner()).clone() }
    pub fn set_places(&self, p: Places) { *self.0.places.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(p); self.touch(); }
    /// The world matrix the simulation gives an object at a frame, between frames mixed; after the last one it stays.
    pub fn place(&self, id: Id<Object>, frame: f32) -> Option<Mat4> { let p = self.0.places.read().unwrap_or_else(|e| e.into_inner()); p.at(id, frame) }
}
impl Places {
    pub fn at(&self, id: Id<Object>, frame: f32) -> Option<Mat4> {
        let i = *self.index.get(&id)?; let t = frame - self.start as f32; if t < 0.0 || self.frames.is_empty() { return None; } let last = self.frames.len() - 1; let (a, b) = ((t.floor() as usize).min(last), (t.ceil() as usize).min(last));
        let (p, q) = self.frames[a][i]?; let (p, q) = match self.frames[b][i] { Some((p1, q1)) if a != b => { let s = t.fract(); (p.lerp(p1, s), q.slerp(q1, s)) } _ => (p, q) }; Some(Mat4::from_scale_rotation_translation(self.scale[i], q, p))
    }
}

/// The type of a settings group in `nested`, by the path that leads to it: of an object, the scene, or a modifier of `kind`.
pub fn group_type(kind: &str, path: &str) -> Option<&'static str> {
    Some(match path.rsplit('.').next().unwrap_or(path) {
        "effector_weights" => "types/EffectorWeights", "point_cache" => "types/PointCache",
        "rigid_body" => "types/RigidBodyObject", "rigid_body_constraint" => "types/RigidBodyConstraint", "rigidbody_world" => "types/RigidBodyWorld", "soft_body" => "types/SoftBodySettings", "collision" => "types/CollisionSettings", "field" => "types/FieldSettings",
        "settings" if kind == "CLOTH" => "types/ClothSettings", "settings" if kind == "SOFT_BODY" => "types/SoftBodySettings", "settings" if kind == "COLLISION" => "types/CollisionSettings", "collision_settings" => "types/ClothCollisionSettings",
        "domain_settings" => "types/FluidDomainSettings", "flow_settings" => "types/FluidFlowSettings", "effector_settings" => "types/FluidEffectorSettings", "canvas_settings" => "types/DynamicPaintCanvasSettings", "brush_settings" => "types/DynamicPaintBrushSettings",
        x if x.parse::<u32>().is_ok() && path.contains("canvas_surfaces") => "types/DynamicPaintSurface", _ => return None,
    })
}
/// The settings groups a new modifier comes with.
pub fn groups_of(kind: &str) -> std::collections::BTreeMap<String, PropBag> { let g: &[&str] = match kind { "CLOTH" => &["settings", "settings.effector_weights", "collision_settings", "point_cache"], _ => &[] }; g.iter().map(|k| (k.to_string(), PropBag::new(group_type(kind, k).unwrap_or("")))).collect() }
/// What a settings group reads as before anything in it was set. None for those whose being there means something.
pub fn unset(kind: &str, path: &str) -> Option<&'static PropBag> {
    const ALL: [&str; 16] = ["types/EffectorWeights", "types/PointCache", "types/SoftBodySettings", "types/CollisionSettings", "types/FieldSettings", "types/ClothSettings", "types/ClothCollisionSettings", "types/FluidDomainSettings", "types/FluidFlowSettings", "types/FluidEffectorSettings", "types/DynamicPaintCanvasSettings", "types/DynamicPaintBrushSettings", "types/DynamicPaintSurface", "types/RigidBodyObject", "types/RigidBodyConstraint", "types/RigidBodyWorld"];
    static PLAIN: std::sync::LazyLock<Vec<PropBag>> = std::sync::LazyLock::new(|| ALL.map(PropBag::new).into_iter().collect()); let t = group_type(kind, path)?; if matches!(path, "rigid_body" | "rigid_body_constraint" | "rigidbody_world") { return None; } PLAIN.iter().find(|b| b.schema == *t)
}
/// A settings group, or Blender's defaults where nothing was set.
pub fn group<'a>(nested: &'a std::collections::BTreeMap<String, PropBag>, kind: &str, path: &str) -> Cow<'a, PropBag> { match nested.get(path) { Some(b) => Cow::Borrowed(b), None => Cow::Owned(PropBag::new(group_type(kind, path).unwrap_or(""))) } }
/// The values under a dotted prefix of a bag as a bag of their own: how a datablock without `nested` keeps groups, such as "effector_weights.gravity".
pub fn dotted(b: &PropBag, prefix: &str, schema: &str) -> PropBag { let p = format!("{prefix}."); PropBag { schema: schema.into(), values: b.values.range(p.clone()..).take_while(|(k, _)| k.starts_with(&p)).map(|(k, v)| (k[p.len()..].to_string(), v.clone())).collect() } }

impl Document {
    /// Whether anything in it is simulated.
    pub fn simulates(&self) -> bool {
        self.scene.nested.contains_key("rigidbody_world") || self.objects.iter().any(|(_, o)| !o.particles.is_empty() || o.modifiers.iter().any(|m| matches!(m.kind.as_str(), "CLOTH" | "SOFT_BODY" | "FLUID" | "DYNAMIC_PAINT" | "PARTICLE_SYSTEM")))
    }
}
