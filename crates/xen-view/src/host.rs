//! What stands behind the window: the document, and the functions that change it. In `xen view` that is the Python side,
//! `python/xen3d/_window.py`, so that the window does what scripts do and nothing else.
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
use xen_core::*;

pub trait Host {
    /// Runs one of the functions of `_window.py`.
    fn call(&mut self, name: &str, args: Value) -> Result<Value, String>;
    /// A number that changes with every write to the document.
    fn writes(&self) -> u64;
    /// The document as it is now, with the matrices of its last update.
    fn look(&self) -> Look;
}
#[derive(Clone, Default)]
pub struct Look { pub doc: Arc<Document>, pub world: Arc<HashMap<Id<Object>, Mat4>>, pub pose: Arc<HashMap<Id<Object>, Arc<xen_anim::Pose>>> }
impl Look { pub fn world(&self, o: Id<Object>) -> Mat4 { self.world.get(&o).copied().unwrap_or(Mat4::IDENTITY) } }

/// Datablocks as Python has them: kind, generation, index.
pub fn handle(r: DataRef) -> Value {
    fn h<T>(k: i64, i: Id<T>) -> Value { ((k << 56) | ((i.generation as i64 & 0xff_ffff) << 32) | i.index as i64).into() }
    match r { DataRef::Object(i) => h(0, i), DataRef::Mesh(i) => h(1, i), DataRef::Material(i) => h(2, i), DataRef::Image(i) => h(3, i), DataRef::Light(i) => h(4, i), DataRef::Camera(i) => h(5, i), DataRef::World(i) => h(6, i), DataRef::Armature(i) => h(7, i), DataRef::Action(i) => h(8, i), DataRef::Curve(i) => h(9, i), DataRef::Collection(i) => h(10, i), DataRef::NodeGroup(i) => h(11, i), DataRef::Block(i) => h(13, i), DataRef::Scene => Value::Null }
}
pub fn object(i: Id<Object>) -> Value { handle(DataRef::Object(i)) }
fn id<T>(v: &Value, kind: i64) -> Option<Id<T>> { let h = v.as_i64()?; (h >> 56 == kind).then(|| Id::from_raw(h as u32, ((h >> 32) & 0xff_ffff) as u32)) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode { #[default] Object, Edit, Pose, /// Sculpting and painting, which the window has no tools for.
    Other }

/// Selection, mode and the rest that the document does not hold.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub mode: Mode, pub active: Option<Id<Object>>, pub selected: Vec<Id<Object>>, pub hidden: std::collections::HashSet<Id<Object>>,
    /// By armature: 1 the bone, 2 its head, 4 its tail.
    pub bones: HashMap<Id<Armature>, HashMap<String, u8>>, pub active_bone: HashMap<Id<Armature>, String>,
    /// Objects in edit mode.
    pub edited: Vec<Id<Object>>, pub keying_set: String, pub orient: String, pub path: String, pub copied: bool, pub collection: Option<Id<Collection>>, pub undo: String, pub redo: String, pub dirty: bool, pub has_file: bool,
}
impl Session {
    pub fn read(v: &Value) -> Self {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string(); let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| id(x, 0)).collect::<Vec<_>>(); let pairs = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|p| Some((id(&p[0], 7)?, p[1].clone()))).collect::<Vec<_>>();
        Self {
            mode: match v["mode"].as_str() { Some("OBJECT") => Mode::Object, Some("EDIT") => Mode::Edit, Some("POSE") => Mode::Pose, _ => Mode::Other }, active: id(&v["active"], 0), selected: list("selected"), hidden: list("hidden").into_iter().collect(),
            bones: pairs("bones").into_iter().map(|(a, b)| (a, b.as_array().into_iter().flatten().filter_map(|p| Some((p[0].as_str()?.into(), p[1].as_u64()? as u8))).collect())).collect(), active_bone: pairs("active_bone").into_iter().filter_map(|(a, n)| Some((a, n.as_str()?.into()))).collect(),
            edited: list("edited"), keying_set: s("keying_set"), orient: s("orient"), path: s("path"), copied: v["copied"] == true, collection: id(&v["collection"], 10), undo: s("undo"), redo: s("redo"), dirty: v["dirty"] == true, has_file: v["has_file"] == true,
        }
    }
    pub fn bone(&self, a: Id<Armature>, name: &str) -> u8 { self.bones.get(&a).and_then(|b| b.get(name)).copied().unwrap_or(0) }
}
pub fn vec3(v: Vec3) -> Value { json!([v.x, v.y, v.z]) }
/// Rows, as Blender writes matrices.
pub fn rows(m: Mat3) -> Value { let t = m.transpose(); json!([[t.x_axis.x, t.x_axis.y, t.x_axis.z], [t.y_axis.x, t.y_axis.y, t.y_axis.z], [t.z_axis.x, t.z_axis.y, t.z_axis.z]]) }
