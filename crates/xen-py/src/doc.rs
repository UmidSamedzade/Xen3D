//! The document behind `bpy.data` and `xen3d.Scene`, and `Struct`: a typed pointer to one part of it (a datablock, a modifier, a node socket ...).
use crate::mu::{lock, math};
use pyo3::{exceptions::*, prelude::*, types::*};
use std::{collections::{BTreeMap, HashMap}, sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard}};
use xen_core::*;

pyo3::create_exception!(_xen3d, Error, PyRuntimeError, "A Xen3D operation failed; the text says what was wrong and how to fix it.");
pub fn err(e: XenError) -> PyErr { match e { XenError::Io(e) => e.into(), e => Error::new_err(e.to_string()) } }

pub struct State {
    pub doc: Document,
    /// World matrices as of the last update: Blender's `matrix_world` is as stale as this.
    pub world: HashMap<Id<Object>, Mat4>,
    /// Armature-space pose matrices as of the last update.
    pub pose: HashMap<Id<Object>, Arc<xen_anim::Pose>>,
    /// Raised when the whole document is replaced: pointers made before are invalid.
    pub epoch: u32,
    /// What the actions were when they were last applied, and at which frame.
    pub noted: Option<crate::held::Noted>,
}
#[pyclass(frozen, module = "_xen3d")]
pub struct Doc { state: RwLock<State>, writes: std::sync::atomic::AtomicU64 }
impl Doc {
    pub fn read(&self) -> RwLockReadGuard<'_, State> { self.state.read().unwrap_or_else(|e| e.into_inner()) }
    pub fn write(&self) -> RwLockWriteGuard<'_, State> { self.writes.fetch_add(1, std::sync::atomic::Ordering::Relaxed); self.state.write().unwrap_or_else(|e| e.into_inner()) }
    pub fn from_document(doc: Document) -> Self { Self { state: RwLock::new(State { doc, world: HashMap::new(), pose: HashMap::new(), epoch: 0, noted: None }), writes: Default::default() } }
}

pub const KINDS: [&str; 14] = ["Object", "Mesh", "Material", "Image", "Light", "Camera", "World", "Armature", "Action", "Curve", "Collection", "NodeGroup", "Scene", "Block"];
/// A datablock as a Python int: kind, generation, index.
pub fn handle(r: DataRef) -> i64 {
    fn h<T>(k: i64, i: Id<T>) -> i64 { (k << 56) | ((i.generation as i64 & 0xff_ffff) << 32) | i.index as i64 }
    match r { DataRef::Object(i) => h(0, i), DataRef::Mesh(i) => h(1, i), DataRef::Material(i) => h(2, i), DataRef::Image(i) => h(3, i), DataRef::Light(i) => h(4, i), DataRef::Camera(i) => h(5, i), DataRef::World(i) => h(6, i), DataRef::Armature(i) => h(7, i), DataRef::Action(i) => h(8, i), DataRef::Curve(i) => h(9, i), DataRef::Collection(i) => h(10, i), DataRef::NodeGroup(i) => h(11, i), DataRef::Block(i) => h(13, i), DataRef::Scene => 12 << 56 }
}
pub fn data_ref(h: i64) -> PyResult<DataRef> {
    let (i, g) = (h as u32, ((h >> 32) & 0xff_ffff) as u32);
    if h >> 56 == 12 { return Ok(DataRef::Scene); }
    macro_rules! r { ($($k:literal $v:ident),*) => { match h >> 56 { $($k => DataRef::$v(Id::from_raw(i, g)),)* _ => return Err(PyValueError::new_err("not a datablock handle")) } } }
    Ok(r!(0 Object, 1 Mesh, 2 Material, 3 Image, 4 Light, 5 Camera, 6 World, 7 Armature, 8 Action, 9 Curve, 10 Collection, 11 NodeGroup, 13 Block))
}
pub fn object_id(h: i64) -> PyResult<Id<Object>> { match data_ref(h)? { DataRef::Object(i) => Ok(i), _ => Err(PyTypeError::new_err("expected an object")) } }
macro_rules! pools { ($d:expr, $r:expr, $p:ident, $i:ident => $e:expr, $s:expr) => { match $r { DataRef::Scene => $s, DataRef::Object($i) => { let $p = &$d.objects; $e } DataRef::Mesh($i) => { let $p = &$d.meshes; $e } DataRef::Material($i) => { let $p = &$d.materials; $e } DataRef::Image($i) => { let $p = &$d.images; $e } DataRef::Light($i) => { let $p = &$d.lights; $e } DataRef::Camera($i) => { let $p = &$d.cameras; $e } DataRef::World($i) => { let $p = &$d.worlds; $e } DataRef::Armature($i) => { let $p = &$d.armatures; $e } DataRef::Action($i) => { let $p = &$d.actions; $e } DataRef::Curve($i) => { let $p = &$d.curves; $e } DataRef::Collection($i) => { let $p = &$d.collections; $e } DataRef::NodeGroup($i) => { let $p = &$d.node_groups; $e } DataRef::Block($i) => { let $p = &$d.blocks; $e } } } }
pub fn alive(d: &Document, r: DataRef) -> bool { pools!(d, r, p, i => p.contains(i), true) }
pub fn name_of(d: &Document, r: DataRef) -> Option<String> { pools!(d, r, p, i => p.get(i).map(|x| x.name.clone()), Some(d.scene.name.clone())) }

/// Where in the datablock (or, without one, in the scene) a Struct points.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Loc {
    Id, Settings(String), Dof, Modifier(String), Constraint(String), PoseBone(String), PoseConstraint(String, String), Bone(String),
    Node(String), Input(String, usize), Output(String, usize), GroupInput(usize), GroupOutput(usize),
    FCurve(usize), Key(usize, usize), Driver(usize), DriverVar(usize, usize), DriverTarget(usize, usize, usize),
    Spline(usize), Point(usize, usize), ShapeKey(String), Target(String, usize), PoseTarget(String, String, usize),
    /// Settings groups of an object or the scene, and of a modifier, by the property that leads to them.
    Nested(String), ModNested(String, String), Particles(usize), Anim(crate::anim::Place), /// Settings that Cycles hangs on a datablock: kept among its own as "cycles.name".
    Side(String), /// Values below a dotted prefix of a datablock's or particle system's own.
    Dot(Option<usize>, String),
    /// Not part of the document: the Struct keeps its own values.
    Free,
}
fn loc_of(t: &Bound<'_, PyTuple>) -> PyResult<Loc> {
    if t.is_empty() { return Ok(Loc::Id); }
    let k: String = t.get_item(0)?.extract()?;
    if k == "scene" { return loc_of(&t.get_slice(2, t.len())); }
    let s = |i: usize| -> PyResult<String> { t.get_item(i)?.extract() }; let n = |i: usize| -> PyResult<usize> { t.get_item(i)?.extract() };
    Ok(match k.as_str() {
        "settings" => Loc::Settings(s(1)?), "dof" => Loc::Dof, "mod" => Loc::Modifier(s(1)?), "con" => Loc::Constraint(s(1)?), "pb" => Loc::PoseBone(s(1)?), "pbcon" => Loc::PoseConstraint(s(1)?, s(2)?), "bone" => Loc::Bone(s(1)?),
        "node" => Loc::Node(s(1)?), "in" => Loc::Input(s(1)?, n(2)?), "out" => Loc::Output(s(1)?, n(2)?), "gin" => Loc::GroupInput(n(1)?), "gout" => Loc::GroupOutput(n(1)?),
        "fc" => Loc::FCurve(n(1)?), "kp" => Loc::Key(n(1)?, n(2)?), "drv" => Loc::Driver(n(1)?), "dvar" => Loc::DriverVar(n(1)?, n(2)?), "dtgt" => Loc::DriverTarget(n(1)?, n(2)?, n(3)?),
        "spl" => Loc::Spline(n(1)?), "pt" => Loc::Point(n(1)?, n(2)?), "key" => Loc::ShapeKey(s(1)?), "tgt" => Loc::Target(s(1)?, n(2)?), "pbtgt" => Loc::PoseTarget(s(1)?, s(2)?, n(3)?), "nested" => Loc::Nested(s(1)?), "modnested" => Loc::ModNested(s(1)?, s(2)?), "psys" => Loc::Particles(n(1)?), "dot" => Loc::Dot(None, s(1)?), "psysdot" => Loc::Dot(Some(n(1)?), s(2)?), "side" => Loc::Side(s(1)?), "free" => Loc::Free,
        _ => return crate::anim::place(t)?.ok_or_else(|| PyValueError::new_err(format!("unknown location '{k}'"))),
    })
}

#[pyclass(frozen, subclass, weakref, module = "_xen3d")]
pub struct Struct { pub doc: Py<Doc>, pub id: Option<DataRef>, pub loc: Mutex<Loc>, epoch: u32, free: Mutex<BTreeMap<String, PropValue>>, /// Set: a part of this scene of the file, current or not.
    scene: Option<u32> }

// ---- parts of the document ----
pub fn tree_ref(d: &Document, id: Option<DataRef>) -> Option<&NodeTree> { match id? { DataRef::Material(i) => d.materials.get(i).map(|x| &x.tree), DataRef::World(i) => d.worlds.get(i).map(|x| &x.tree), DataRef::Light(i) => d.lights.get(i).map(|x| &x.tree), DataRef::NodeGroup(i) => d.node_groups.get(i).map(|x| &x.tree), DataRef::Block(i) => match &d.blocks.get(i)?.data { BlockData::Tree(t) => Some(t), _ => None }, _ => None } }
pub fn tree_mut(d: &mut Document, id: Option<DataRef>) -> Option<&mut NodeTree> { match id? { DataRef::Material(i) => d.materials.get_mut(i).map(|x| &mut x.tree), DataRef::World(i) => d.worlds.get_mut(i).map(|x| &mut x.tree), DataRef::Light(i) => d.lights.get_mut(i).map(|x| &mut x.tree), DataRef::NodeGroup(i) => d.node_groups.get_mut(i).map(|x| &mut x.tree), DataRef::Block(i) => match &mut d.blocks.get_mut(i)?.data { BlockData::Tree(t) => Some(t), _ => None }, _ => None } }
pub fn anim_ref(d: &Document, id: Option<DataRef>) -> Option<&AnimData> { match id.unwrap_or(DataRef::Scene) { DataRef::Object(i) => d.objects.get(i).map(|x| &x.anim), DataRef::Mesh(i) => d.meshes.get(i)?.shape_keys.as_ref().map(|k| &k.anim), DataRef::Material(i) => d.materials.get(i).map(|x| &x.anim), DataRef::World(i) => d.worlds.get(i).map(|x| &x.anim), DataRef::Light(i) => d.lights.get(i).map(|x| &x.anim), DataRef::Camera(i) => d.cameras.get(i).map(|x| &x.anim), DataRef::Armature(i) => d.armatures.get(i).map(|x| &x.anim), DataRef::Curve(i) => d.curves.get(i).map(|x| &x.anim), DataRef::Block(i) => d.blocks.get(i).map(|x| &x.anim), DataRef::NodeGroup(i) => d.node_groups.get(i).map(|x| &x.anim), DataRef::Scene => Some(&d.scene.anim), _ => None } }
pub fn anim_mut(d: &mut Document, id: Option<DataRef>) -> Option<&mut AnimData> { match id.unwrap_or(DataRef::Scene) { DataRef::Object(i) => d.objects.get_mut(i).map(|x| &mut x.anim), DataRef::Mesh(i) => d.mesh_mut(i)?.shape_keys.as_mut().map(|k| &mut k.anim), DataRef::Material(i) => d.materials.get_mut(i).map(|x| &mut x.anim), DataRef::World(i) => d.worlds.get_mut(i).map(|x| &mut x.anim), DataRef::Light(i) => d.lights.get_mut(i).map(|x| &mut x.anim), DataRef::Camera(i) => d.cameras.get_mut(i).map(|x| &mut x.anim), DataRef::Armature(i) => d.armatures.get_mut(i).map(|x| &mut x.anim), DataRef::Curve(i) => d.curves.get_mut(i).map(|x| &mut x.anim), DataRef::Block(i) => d.blocks.get_mut(i).map(|x| &mut x.anim), DataRef::NodeGroup(i) => d.node_groups.get_mut(i).map(|x| &mut x.anim), DataRef::Scene => Some(&mut d.scene.anim), _ => None } }
pub fn custom_ref(d: &Document, id: Option<DataRef>) -> Option<&CustomProps> { match id { None | Some(DataRef::Scene) => Some(&d.scene.custom), Some(r) => match r { DataRef::Scene => None, DataRef::Object(i) => d.objects.get(i).map(|x| &x.custom), DataRef::Mesh(i) => d.meshes.get(i).map(|x| &x.custom), DataRef::Material(i) => d.materials.get(i).map(|x| &x.custom), DataRef::Image(i) => d.images.get(i).map(|x| &x.custom), DataRef::Light(i) => d.lights.get(i).map(|x| &x.custom), DataRef::Camera(i) => d.cameras.get(i).map(|x| &x.custom), DataRef::World(i) => d.worlds.get(i).map(|x| &x.custom), DataRef::Armature(i) => d.armatures.get(i).map(|x| &x.custom), DataRef::Action(i) => d.actions.get(i).map(|x| &x.custom), DataRef::Curve(i) => d.curves.get(i).map(|x| &x.custom), DataRef::Collection(i) => d.collections.get(i).map(|x| &x.custom), DataRef::NodeGroup(i) => d.node_groups.get(i).map(|x| &x.custom), DataRef::Block(i) => d.blocks.get(i).map(|x| &x.custom) } } }
pub fn custom_mut(d: &mut Document, id: Option<DataRef>) -> Option<&mut CustomProps> { match id { None | Some(DataRef::Scene) => Some(&mut d.scene.custom), Some(r) => match r { DataRef::Scene => None, DataRef::Object(i) => d.objects.get_mut(i).map(|x| &mut x.custom), DataRef::Mesh(i) => d.mesh_mut(i).map(|x| &mut x.custom), DataRef::Material(i) => d.materials.get_mut(i).map(|x| &mut x.custom), DataRef::Image(i) => d.images.get_mut(i).map(|x| &mut x.custom), DataRef::Light(i) => d.lights.get_mut(i).map(|x| &mut x.custom), DataRef::Camera(i) => d.cameras.get_mut(i).map(|x| &mut x.custom), DataRef::World(i) => d.worlds.get_mut(i).map(|x| &mut x.custom), DataRef::Armature(i) => d.armatures.get_mut(i).map(|x| &mut x.custom), DataRef::Action(i) => d.actions.get_mut(i).map(|x| &mut x.custom), DataRef::Curve(i) => d.curves.get_mut(i).map(|x| &mut x.custom), DataRef::Collection(i) => d.collections.get_mut(i).map(|x| &mut x.custom), DataRef::NodeGroup(i) => d.node_groups.get_mut(i).map(|x| &mut x.custom), DataRef::Block(i) => d.blocks.get_mut(i).map(|x| &mut x.custom) } } }
fn obj(d: &Document, id: Option<DataRef>) -> Option<&Object> { match id? { DataRef::Object(i) => d.objects.get(i), _ => None } }
fn obj_mut(d: &mut Document, id: Option<DataRef>) -> Option<&mut Object> { match id? { DataRef::Object(i) => d.objects.get_mut(i), _ => None } }
fn bone<'a>(d: &'a Document, id: Option<DataRef>, n: &str) -> Option<&'a Bone> { match id? { DataRef::Armature(i) => d.armatures.get(i)?.bone(n), _ => None } }
fn bone_mut<'a>(d: &'a mut Document, id: Option<DataRef>, n: &str) -> Option<&'a mut Bone> { match id? { DataRef::Armature(i) => d.armatures.get_mut(i)?.bones.iter_mut().find(|b| b.name == n), _ => None } }
fn constraint<'a>(d: &'a Document, id: Option<DataRef>, loc: &Loc) -> Option<&'a Constraint> { let o = obj(d, id)?; match loc { Loc::Constraint(n) | Loc::Target(n, _) => o.constraints.iter().find(|c| &c.name == n), Loc::PoseConstraint(b, n) | Loc::PoseTarget(b, n, _) => o.pose.get(b)?.constraints.iter().find(|c| &c.name == n), _ => None } }
pub fn constraint_mut<'a>(d: &'a mut Document, id: Option<DataRef>, loc: &Loc) -> Option<&'a mut Constraint> { let o = obj_mut(d, id)?; match loc { Loc::Constraint(n) | Loc::Target(n, _) => o.constraints.iter_mut().find(|c| &c.name == n), Loc::PoseConstraint(b, n) | Loc::PoseTarget(b, n, _) => o.pose.get_mut(b)?.constraints.iter_mut().find(|c| &c.name == n), _ => None } }
fn socket<'a>(d: &'a Document, id: Option<DataRef>, loc: &Loc) -> Option<&'a Socket> {
    match loc { Loc::Input(n, i) => tree_ref(d, id)?.nodes.get(n)?.inputs.get(*i), Loc::Output(n, i) => tree_ref(d, id)?.nodes.get(n)?.outputs.get(*i),
        Loc::GroupInput(i) => match id? { DataRef::NodeGroup(g) => d.node_groups.get(g)?.inputs.get(*i), _ => None }, Loc::GroupOutput(i) => match id? { DataRef::NodeGroup(g) => d.node_groups.get(g)?.outputs.get(*i), _ => None }, _ => None }
}
fn socket_mut<'a>(d: &'a mut Document, id: Option<DataRef>, loc: &Loc) -> Option<&'a mut Socket> {
    match loc { Loc::Input(n, i) => tree_mut(d, id)?.nodes.get_mut(n)?.inputs.get_mut(*i), Loc::Output(n, i) => tree_mut(d, id)?.nodes.get_mut(n)?.outputs.get_mut(*i),
        Loc::GroupInput(i) => match id? { DataRef::NodeGroup(g) => d.node_groups.get_mut(g)?.inputs.get_mut(*i), _ => None }, Loc::GroupOutput(i) => match id? { DataRef::NodeGroup(g) => d.node_groups.get_mut(g)?.outputs.get_mut(*i), _ => None }, _ => None }
}
pub fn action(d: &Document, id: Option<DataRef>) -> Option<&Action> { match id? { DataRef::Action(i) => d.actions.get(i), _ => None } }
pub fn action_mut(d: &mut Document, id: Option<DataRef>) -> Option<&mut Action> { match id? { DataRef::Action(i) => d.actions.get_mut(i), _ => None } }
fn curve(d: &Document, id: Option<DataRef>) -> Option<&Curve> { match id? { DataRef::Curve(i) => d.curves.get(i), _ => None } }
fn curve_mut(d: &mut Document, id: Option<DataRef>) -> Option<&mut Curve> { match id? { DataRef::Curve(i) => d.curves.get_mut(i), _ => None } }
fn shape<'a>(d: &'a Document, id: Option<DataRef>, n: &str) -> Option<(&'a ShapeKeys, usize)> { match id? { DataRef::Mesh(i) => { let k = d.meshes.get(i)?.shape_keys.as_ref()?; Some((k, k.keys.iter().position(|x| x.name == n)?)) } DataRef::Block(i) => { let BlockData::Lattice(l) = &d.blocks.get(i)?.data else { return None }; let k = l.shape_keys.as_ref()?; Some((k, k.keys.iter().position(|x| x.name == n)?)) } _ => None } }

pub(crate) fn bag<'a>(d: &'a Document, id: Option<DataRef>, loc: &Loc) -> Option<&'a PropBag> {
    match loc {
        Loc::Id => match id? { DataRef::Object(i) => d.objects.get(i).map(|x| &x.props), DataRef::Material(i) => d.materials.get(i).map(|x| &x.props), DataRef::Image(i) => d.images.get(i).map(|x| &x.props), DataRef::Light(i) => d.lights.get(i).map(|x| &x.props), DataRef::Camera(i) => d.cameras.get(i).map(|x| &x.props), DataRef::World(i) => d.worlds.get(i).map(|x| &x.props), DataRef::Armature(i) => d.armatures.get(i).map(|x| &x.props), DataRef::Curve(i) => d.curves.get(i).map(|x| &x.props), DataRef::Block(i) => d.blocks.get(i).map(|x| &x.props), _ => None },
        Loc::Settings(n) => d.scene.settings.get(n),
        Loc::Dof => match id? { DataRef::Camera(i) => d.cameras.get(i).map(|x| &x.dof), _ => None },
        Loc::Modifier(n) => obj(d, id)?.modifiers.iter().find(|m| &m.name == n).map(|m| &m.props),
        Loc::Constraint(_) | Loc::PoseConstraint(..) => constraint(d, id, loc).map(|c| &c.props),
        Loc::PoseBone(n) => obj(d, id)?.pose.get(n).map(|p| &p.props),
        Loc::Bone(n) => bone(d, id, n).map(|b| &b.props),
        Loc::Node(n) => tree_ref(d, id)?.nodes.get(n).map(|n| &n.props),
        Loc::Nested(k) => match id { None | Some(DataRef::Scene) => d.scene.nested.get(k), _ => obj(d, id)?.nested.get(k) }.or_else(|| xen_core::sim::unset("", k)), Loc::ModNested(m, k) => { let m = obj(d, id)?.modifiers.iter().find(|x| &x.name == m)?; m.nested.get(k).or_else(|| xen_core::sim::unset(&m.kind, k)) } Loc::Particles(i) => obj(d, id)?.particles.get(*i).map(|x| &x.props),
        _ => None,
    }
}
fn bag_mut<'a>(d: &'a mut Document, id: Option<DataRef>, loc: &Loc) -> Option<&'a mut PropBag> {
    match loc {
        Loc::Id => match id? { DataRef::Object(i) => d.objects.get_mut(i).map(|x| &mut x.props), DataRef::Material(i) => d.materials.get_mut(i).map(|x| &mut x.props), DataRef::Image(i) => d.images.get_mut(i).map(|x| &mut x.props), DataRef::Light(i) => d.lights.get_mut(i).map(|x| &mut x.props), DataRef::Camera(i) => d.cameras.get_mut(i).map(|x| &mut x.props), DataRef::World(i) => d.worlds.get_mut(i).map(|x| &mut x.props), DataRef::Armature(i) => d.armatures.get_mut(i).map(|x| &mut x.props), DataRef::Curve(i) => d.curves.get_mut(i).map(|x| &mut x.props), DataRef::Block(i) => d.blocks.get_mut(i).map(|x| &mut x.props), _ => None },
        Loc::Settings(n) => d.scene.settings.get_mut(n),
        Loc::Dof => match id? { DataRef::Camera(i) => d.cameras.get_mut(i).map(|x| &mut x.dof), _ => None },
        Loc::Modifier(n) => obj_mut(d, id)?.modifiers.iter_mut().find(|m| &m.name == n).map(|m| &mut m.props),
        Loc::Constraint(_) | Loc::PoseConstraint(..) => constraint_mut(d, id, loc).map(|c| &mut c.props),
        Loc::PoseBone(n) => obj_mut(d, id)?.pose.entry(n.clone()).or_insert_with(|| PoseBone { props: PropBag::new("types/PoseBone"), ..Default::default() }).props_mut(),
        Loc::Bone(n) => bone_mut(d, id, n).map(|b| &mut b.props),
        Loc::Node(n) => tree_mut(d, id)?.nodes.get_mut(n).map(|n| &mut n.props),
        // "ViewLayer@Name": the settings of a view layer that is not the current one.
        Loc::Nested(k) if k.contains('@') => Some(d.scene.nested.entry(k.clone()).or_insert_with(|| PropBag::new(format!("types/{}", k.split('@').next().unwrap_or(k))))),
        Loc::Nested(k) if k == "ToolSettings" => Some(d.scene.nested.entry(k.clone()).or_insert_with(|| PropBag::new("types/ToolSettings"))), // older files have none
        Loc::Nested(k) => match id { None | Some(DataRef::Scene) => d.scene.nested.get_mut(k), _ => obj_mut(d, id)?.nested.get_mut(k) }, Loc::ModNested(m, k) => obj_mut(d, id)?.modifiers.iter_mut().find(|x| &x.name == m)?.nested.get_mut(k), Loc::Particles(i) => obj_mut(d, id)?.particles.get_mut(*i).map(|x| &mut x.props),
        _ => None,
    }
}
trait PropsMut { fn props_mut(&mut self) -> Option<&mut PropBag>; }
impl PropsMut for PoseBone { fn props_mut(&mut self) -> Option<&mut PropBag> { if self.props.schema.is_empty() { self.props.schema = "types/PoseBone".into(); } Some(&mut self.props) } }

// ---- transforms ----
const MODES: [(&str, RotationMode); 8] = [("QUATERNION", RotationMode::Quaternion), ("AXIS_ANGLE", RotationMode::AxisAngle), ("XYZ", RotationMode::Xyz), ("XZY", RotationMode::Xzy), ("YXZ", RotationMode::Yxz), ("YZX", RotationMode::Yzx), ("ZXY", RotationMode::Zxy), ("ZYX", RotationMode::Zyx)];
pub fn mode_name(m: RotationMode) -> &'static str { MODES.iter().find(|x| x.1 == m).map(|x| x.0).unwrap_or("XYZ") }
fn m3(m: &Mat4) -> math::M3 { let c = m.to_cols_array_2d(); [0, 1, 2].map(|r| [0, 1, 2].map(|k| c[k][r] as f64)) }
fn v3(a: [f64; 3]) -> Vec3 { Vec3::new(a[0] as f32, a[1] as f32, a[2] as f32) }
/// Writes location, scale and the rotation of the current mode only (Eulers stay close to the old ones), as Blender does.
pub fn set_trs(t: &mut Trs, m: &Mat4) {
    let r = m3(m); let sign = if math::det(r) < 0.0 { -1.0 } else { 1.0 }; let cols = math::transpose(r);
    t.location = m.w_axis.truncate(); t.scale = v3([0, 1, 2].map(|i| math::len(cols[i]) * sign));
    let q = math::mat_q(r); set_rotation(t, q);
}
fn set_rotation(t: &mut Trs, q: math::Q) {
    match t.mode {
        RotationMode::Quaternion => t.quat = Quat::from_xyzw(q[1] as f32, q[2] as f32, q[3] as f32, q[0] as f32),
        RotationMode::AxisAngle => { let (a, r) = math::q_to_axis_angle(q); t.axis_angle = [r as f32, a[0] as f32, a[1] as f32, a[2] as f32]; }
        m => { let old = [t.euler.x as f64, t.euler.y as f64, t.euler.z as f64]; t.euler = v3(math::mat_euler_near(math::q_mat(q), mode_name(m), old)); }
    }
}
fn floats(v: &[f32]) -> PropValue { PropValue::Floats(v.iter().map(|x| *x as f64).collect()) }
pub fn mat_value(m: &Mat4) -> PropValue { floats(&m.transpose().to_cols_array()) }
pub fn value_mat(v: &PropValue) -> Option<Mat4> { let f = v.as_floats()?; (f.len() == 16).then(|| Mat4::from_cols_array(&std::array::from_fn(|i| f[i] as f32)).transpose()) }
fn trs_get(t: &Trs, n: &str) -> Option<PropValue> {
    Some(match n { "location" => floats(&t.location.to_array()), "scale" => floats(&t.scale.to_array()), "rotation_euler" => floats(&t.euler.to_array()), "rotation_quaternion" => floats(&[t.quat.w, t.quat.x, t.quat.y, t.quat.z]), "rotation_axis_angle" => floats(&t.axis_angle), "rotation_mode" => mode_name(t.mode).into(), "matrix_basis" => mat_value(&trs_matrix(t)), _ => return None })
}
pub fn trs_matrix(t: &Trs) -> Mat4 { t.matrix() }
fn trs_set(t: &mut Trs, n: &str, v: &PropValue) -> bool {
    let f = |i: usize| v.as_floats().and_then(|a| a.get(i)).copied().unwrap_or(0.0) as f32;
    match n {
        "location" => t.location = Vec3::new(f(0), f(1), f(2)), "scale" => t.scale = Vec3::new(f(0), f(1), f(2)), "rotation_euler" => t.euler = Vec3::new(f(0), f(1), f(2)),
        "rotation_quaternion" => t.quat = Quat::from_xyzw(f(1), f(2), f(3), f(0)), "rotation_axis_angle" => t.axis_angle = [f(0), f(1), f(2), f(3)],
        "rotation_mode" => { let Some(m) = v.as_str().and_then(|s| MODES.iter().find(|x| x.0 == s)) else { return false }; if m.1 != t.mode {
            // Angles stay as they are between Euler orders; a quaternion that is left comes out normalised.
            let turned = |m: RotationMode| matches!(m, RotationMode::Quaternion | RotationMode::AxisAngle); let (q, was) = (t.rotation(), t.mode); t.mode = m.1; if was == RotationMode::Quaternion { t.quat = q; } if turned(was) || turned(m.1) { set_rotation(t, [q.w as f64, q.x as f64, q.y as f64, q.z as f64]); }
        } }
        "matrix_basis" => { if let Some(m) = value_mat(v) { set_trs(t, &m); } }
        _ => return false,
    }
    true
}
impl State {
    pub fn world_of(&self, id: Id<Object>) -> Mat4 { self.world.get(&id).copied().unwrap_or(Mat4::IDENTITY) }
    /// What the parent contributes, from the cached matrices: the parent's world matrix, at the tail of the parent bone if there is one.
    pub fn parent_matrix(&self, o: &Object) -> Option<Mat4> {
        let p = o.parent.filter(|p| self.doc.objects.contains(*p))?; let w = self.world_of(p);
        let Some(b) = &o.parent_bone else {
            // A vertex parent only moves the child: what it contributes follows from where the child is now.
            return Some(if o.props.str("parent_type") == "VERTEX" { self.world.get(&self.doc.objects.iter().find(|x| std::ptr::eq(x.1, o))?.0).map_or(w, |m| *m * o.trs.matrix().inverse() * o.parent_inverse.inverse()) } else { w });
        };
        let Some(ObjectData::Armature(a)) = self.doc.objects.get(p).map(|x| x.data) else { return Some(w) };
        let Some(bone) = self.doc.armatures.get(a).and_then(|a| a.bone(b)) else { return Some(w) };
        Some(w * self.pose_matrix(p, b) * Mat4::from_translation(Vec3::Y * bone.head.distance(bone.tail)))
    }
    pub fn pose_matrix(&self, o: Id<Object>, b: &str) -> Mat4 {
        if let Some(m) = self.pose.get(&o).and_then(|p| p.bones.get(b)) { return *m; }
        match self.doc.objects.get(o).map(|x| x.data) { Some(ObjectData::Armature(a)) => self.doc.armatures.get(a).and_then(|a| a.bone(b)).map(crate::rig::rest_matrix).unwrap_or(Mat4::IDENTITY), _ => Mat4::IDENTITY }
    }
    fn set_world(&mut self, id: Id<Object>, m: Mat4) {
        let Some(o) = self.doc.objects.get(id) else { return };
        let hung = o.parent.is_some() && o.parent_bone.is_none() && o.props.str("parent_type").starts_with("VERTEX"); let local = if hung { o.trs.matrix() * self.world_of(id).inverse() * m } else { match self.parent_matrix(o) { Some(p) => (p * o.parent_inverse).inverse() * m, None => m } };
        if let Some(o) = self.doc.objects.get_mut(id) { set_trs(&mut o.trs, &local); }
        self.world.insert(id, m);
    }
    fn set_pose_matrix(&mut self, id: Id<Object>, b: &str, m: Mat4) {
        let Some(ObjectData::Armature(a)) = self.doc.objects.get(id).map(|o| o.data) else { return }; let Some(arm) = self.doc.armatures.get(a) else { return }; let Some(bone) = arm.bone(b) else { return };
        let parent = bone.parent.as_ref().map(|p| self.pose_matrix(id, p));
        let Ok(basis) = xen_anim::basis_from_pose(arm, b, parent.as_ref(), &m) else { return };
        if let Some(o) = self.doc.objects.get_mut(id) { let connected = arm_connected(bone); let pb = o.pose.entry(b.into()).or_default(); let keep = pb.trs.location; set_trs(&mut pb.trs, &basis); if connected { pb.trs.location = keep; } }
        Arc::make_mut(self.pose.entry(id).or_default()).bones.insert(b.into(), m);
    }
}
fn arm_connected(b: &Bone) -> bool { b.use_connect && b.parent.is_some() }

// ---- named fields that are not in a property bag ----
fn r(x: Option<DataRef>) -> PropValue { x.map(PropValue::Ref).unwrap_or_default() }
fn s(x: &str) -> PropValue { x.into() }
pub fn data_of(o: &Object) -> Option<DataRef> { match o.data { ObjectData::Empty => None, ObjectData::Mesh(i) => Some(DataRef::Mesh(i)), ObjectData::Curve(i) => Some(DataRef::Curve(i)), ObjectData::Light(i) => Some(DataRef::Light(i)), ObjectData::Camera(i) => Some(DataRef::Camera(i)), ObjectData::Armature(i) => Some(DataRef::Armature(i)), ObjectData::Block(i) => Some(DataRef::Block(i)) } }
/// None: no such field here; look in the property bag.
fn field(st: &State, id: Option<DataRef>, loc: &Loc, n: &str) -> Option<PropValue> {
    let d = &st.doc;
    match loc {
        Loc::Id => {
            if n == "name" { return id.and_then(|i| name_of(d, i)).map(Into::into); }
            match id? {
                DataRef::Scene => field(st, None, &Loc::Settings("Scene".into()), n),
                DataRef::Object(i) => {
                    let o = d.objects.get(i)?;
                    if let Some(v) = trs_get(&o.trs, n) { return Some(v); } if let Some(v) = n.strip_prefix("delta_").and_then(|n| trs_get(&o.delta, n)) { return Some(v); }
                    Some(match n {
                        "data" => r(data_of(o)), "parent" => r(o.parent.filter(|p| d.objects.contains(*p)).map(DataRef::Object)), "parent_bone" => s(o.parent_bone.as_deref().unwrap_or("")), "parent_type" => s(if o.parent_bone.is_some() { "BONE" } else { match o.props.str("parent_type") { "" | "BONE" => "OBJECT", t => t } }), "matrix_parent_inverse" => mat_value(&o.parent_inverse),
                        "matrix_world" => mat_value(&st.world_of(i)), "matrix_local" => mat_value(&match st.parent_matrix(o) { Some(p) => p.inverse() * st.world_of(i), None => st.world_of(i) }),
                        "type" => s(match o.data { ObjectData::Empty => "EMPTY", ObjectData::Mesh(_) => "MESH", ObjectData::Light(_) => "LIGHT", ObjectData::Camera(_) => "CAMERA", ObjectData::Armature(_) => "ARMATURE", ObjectData::Curve(c) => match d.curves.get(c).map(|c| c.kind.as_str()) { Some("FONT") => "FONT", Some("HAIR") => "CURVES", Some("SURFACE") => "SURFACE", _ => "CURVE" }, ObjectData::Block(b) => match d.blocks.get(b).map(|b| b.kind.as_str()) { Some("MetaBall") => "META", Some("Volume") => "VOLUME", Some("PointCloud") => "POINTCLOUD", _ => "LATTICE" } }),
                        _ => return None,
                    })
                }
                DataRef::Material(i) => { let m = d.materials.get(i)?; (n == "use_nodes").then_some(m.use_nodes.into()) }
                DataRef::World(i) => { let m = d.worlds.get(i)?; (n == "use_nodes").then_some(m.use_nodes.into()) }
                DataRef::Light(i) => { let m = d.lights.get(i)?; match n { "use_nodes" => Some(m.use_nodes.into()), "type" => Some(s(&m.kind)), _ => None } }
                DataRef::Image(i) => { let m = d.images.get(i)?; Some(match n { "filepath" | "filepath_raw" => s(&m.filepath), "source" => s(&m.source), "alpha_mode" => s(&m.alpha_mode), "colorspace" => s(&m.colorspace), "size" => PropValue::Floats(vec![m.width as f64, m.height as f64]), "channels" => PropValue::Int(m.file_channels.max(1) as i64), "is_float" => matches!(m.pixels, Some(Pixels::F32(_))).into(), "has_data" => m.pixels.is_some().into(), "packed" => m.packed.is_some().into(), _ => return None }) }
                DataRef::Armature(i) => { let a = d.armatures.get(i)?; (n == "pose_position").then(|| s(if a.rest_position { "REST" } else { "POSE" })) }
                DataRef::Curve(i) => { let c = d.curves.get(i)?; match n { "kind" => Some(s(&c.kind)), "bevel_object" => Some(r(c.bevel_object.map(DataRef::Object))), _ => None } }
                DataRef::Collection(i) => { let c = d.collections.get(i)?; match n { "hide_render" => Some(c.hide_render.into()), "hide_viewport" => Some(c.hide_viewport.into()), _ => None } }
                DataRef::NodeGroup(i) => { let g = d.node_groups.get(i)?; (n == "bl_idname").then(|| s(&g.kind)) }
                DataRef::Action(i) => { let a = d.actions.get(i)?; match n { "manual_range" => Some(a.frame_range.map(|x| floats(&x)).unwrap_or_default()), _ => None } }
                DataRef::Camera(_) => return None,
                DataRef::Block(i) => { let b = d.blocks.get(i)?; match n { "kind" => Some(s(&b.kind)), "type" if b.kind == "Texture" => Some(s(b.props.schema.strip_prefix("types/Texture_").unwrap_or("NONE"))), _ => None } }
                DataRef::Mesh(i) => { let m = d.meshes.get(i)?; let k = m.shape_keys.as_ref(); match n { "use_relative" => k.map(|k| k.relative.into()), "eval_time" => k.map(|k| k.eval_time.into()), _ => None } }
            }
        }
        Loc::Settings(k) if k == "Scene" => Some(match n { "name" => s(&d.scene.name), "camera" => r(d.scene.camera.filter(|c| d.objects.contains(*c)).map(DataRef::Object)), "world" => r(d.scene.world.filter(|c| d.worlds.contains(*c)).map(DataRef::World)), "collection" => r(Some(DataRef::Collection(d.scene.root))), "frame_current" => PropValue::Int(d.scene.frame.floor() as i64), "frame_current_final" | "frame_float" => d.scene.frame.into(), "frame_subframe" => (d.scene.frame - d.scene.frame.floor()).into(), _ => return None }),
        Loc::Modifier(k) => { let m = obj(d, id)?.modifiers.iter().find(|m| &m.name == k)?; Some(match n { "name" => s(&m.name), "type" => s(&m.kind), "show_viewport" => m.show_viewport.into(), "show_render" => m.show_render.into(), "node_group" => r(m.node_group.map(DataRef::NodeGroup)), _ => return None }) }
        Loc::Constraint(_) | Loc::PoseConstraint(..) => { let c = constraint(d, id, loc)?; Some(match n { "name" => s(&c.name), "type" => s(&c.kind), "mute" => c.mute.into(), "enabled" => (!c.mute).into(), "influence" => c.influence.into(), _ => return None }) }
        Loc::Target(_, i) | Loc::PoseTarget(_, _, i) => { let t = constraint(d, id, loc)?.targets.get(*i)?; Some(match n { "target" => r(t.object.map(DataRef::Object)), "subtarget" => s(&t.bone), "weight" => t.weight.into(), _ => return None }) }
        Loc::PoseBone(b) => {
            let o = obj(d, id)?; let Some(DataRef::Object(oid)) = id else { return None }; let idle = Trs { mode: RotationMode::Quaternion, ..Default::default() };
            if n == "matrix" { return Some(mat_value(&st.pose_matrix(oid, b))); } if n == "name" { return Some(s(b)); }
            trs_get(o.pose.get(b).map(|p| &p.trs).unwrap_or(&idle), n)
        }
        Loc::Bone(b) => {
            let b = bone(d, id, b)?;
            Some(match n {
                "name" => s(&b.name), "parent" => b.parent.as_deref().map(s).unwrap_or_default(), "use_connect" => b.use_connect.into(), "head_local" | "head" => floats(&b.head.to_array()), "tail_local" | "tail" => floats(&b.tail.to_array()), "roll" => b.roll.into(), "use_deform" => b.use_deform.into(), "head_radius" => b.head_radius.into(), "tail_radius" => b.tail_radius.into(), "envelope_distance" => b.envelope_distance.into(),
                "inherit_scale" => s(&b.inherit_scale), "use_inherit_rotation" => b.use_inherit_rotation.into(), "use_local_location" => b.use_local_location.into(), "length" => b.head.distance(b.tail).into(), "matrix_local" => mat_value(&crate::rig::rest_matrix(b)), "collections" => PropValue::Strs(b.collections.clone()), _ => return None,
            })
        }
        Loc::Node(k) => { let x = tree_ref(d, id)?.nodes.get(k)?; Some(match n { "name" => s(k), "label" => s(&x.label), "location" | "location_absolute" => floats(&x.location), "mute" => x.mute.into(), "bl_idname" => s(&x.idname), "type" => s(xen_core::schema::type_def(&x.props.schema).map(|t| t.kind.as_str()).unwrap_or("CUSTOM")), "bl_label" => s(xen_core::schema::type_def(&x.props.schema).map(|t| t.label.as_str()).unwrap_or("")), "node_tree" => r(x.group.map(DataRef::NodeGroup)), _ => return None }) }
        Loc::Input(..) | Loc::Output(..) | Loc::GroupInput(_) | Loc::GroupOutput(_) => { let x = socket(d, id, loc)?; Some(match n { "name" => s(&x.name), "identifier" => s(&x.identifier), "type" => s(&x.kind), "default_value" => x.default.clone(), "hide_value" => x.hide_value.into(), _ => return None }) }
        Loc::FCurve(i) => crate::anim::curve_field(action(d, id)?.curves.get(*i)?, n), Loc::Key(i, k) => crate::anim::key_field(action(d, id)?.curves.get(*i)?.keys.get(*k)?, n), Loc::Anim(p) => crate::anim::field(d, id, p, n),
        Loc::Driver(i) => { let x = anim_ref(d, id)?.drivers.get(*i)?; Some(match n { "use_self" => x.use_self.into(), "type" => s(&x.kind), "expression" => s(&x.expression), "data_path" => s(&x.data_path), "array_index" => PropValue::Int(x.array_index as i64), "mute" => x.mute.into(), "polynomial" => floats(&x.polynomial), n => return crate::anim::curve_field(&crate::anim::curve(d, id, &crate::anim::At::Driver(*i))?, n) }) }
        Loc::DriverVar(i, j) => { let x = anim_ref(d, id)?.drivers.get(*i)?.vars.get(*j)?; Some(match n { "name" => s(&x.name), "type" => s(&x.kind), "count" => PropValue::Int(x.targets.len() as i64), _ => return None }) }
        Loc::DriverTarget(i, j, k) => { let x = anim_ref(d, id)?.drivers.get(*i)?.vars.get(*j)?.targets.get(*k)?; Some(match n { "id" => r(x.id), "data_path" => s(&x.data_path), "bone_target" => s(&x.bone), "transform_type" => s(&x.transform_type), "transform_space" => s(&x.transform_space), "rotation_mode" => s(&x.rotation_mode), _ => return None }) }
        Loc::Spline(i) => { let x = curve(d, id)?.splines.get(*i)?; Some(match n { "type" => s(&x.kind), "use_cyclic_u" => x.cyclic.into(), "order_u" => PropValue::Int(x.order as i64), "use_endpoint_u" => x.use_endpoint.into(), "use_bezier_u" => x.use_bezier.into(), "resolution_u" => PropValue::Int(x.resolution as i64), "use_smooth" => x.smooth.into(), "material_index" => PropValue::Int(x.material_index as i64), "count" => PropValue::Int(x.points.len() as i64), "point_count_u" => PropValue::Int((x.points.len() / x.across.as_ref().map_or(1, |a| a.count.max(1) as usize)) as i64), _ => { let a = x.across.clone().unwrap_or(Across { order: 0, count: 1, ..Default::default() }); match n { "point_count_v" => PropValue::Int(a.count as i64), "use_cyclic_v" => a.cyclic.into(), "order_v" => PropValue::Int(a.order as i64), "use_endpoint_v" => a.use_endpoint.into(), "use_bezier_v" => a.use_bezier.into(), "resolution_v" => PropValue::Int(a.resolution as i64), _ => return None } } }) }
        Loc::Point(i, j) => { let sp = curve(d, id)?.splines.get(*i)?; let x = sp.points.get(*j)?; Some(match n { "co" => if sp.kind == "BEZIER" { floats(&x.co.to_array()) } else { floats(&[x.co.x, x.co.y, x.co.z, x.w]) }, "handle_left" => floats(&x.handle_left.to_array()), "handle_right" => floats(&x.handle_right.to_array()), "handle_left_type" => s(&x.handle_left_type), "handle_right_type" => s(&x.handle_right_type), "weight" => x.w.into(), "radius" => x.radius.into(), "tilt" => x.tilt.into(), n => (x.flags & point_flag(n)? != 0).into() }) }
        Loc::ShapeKey(k) => { let (ks, i) = shape(d, id, k)?; let x = &ks.keys[i]; Some(match n { "name" => s(&x.name), "value" => x.value.into(), "slider_min" => x.slider_min.into(), "slider_max" => x.slider_max.into(), "mute" => x.mute.into(), "vertex_group" => s(&x.vertex_group), "relative_key" => s(&ks.keys.get(x.relative_to).map(|k| k.name.clone()).unwrap_or_default()), _ => return None }) }
        _ => None,
    }
}
fn num(v: &PropValue) -> f32 { v.as_f64().unwrap_or(0.0) as f32 }
fn text(v: &PropValue) -> String { v.as_str().unwrap_or("").to_string() }
fn flag(v: &PropValue) -> bool { v.as_bool().unwrap_or(false) }
fn int(v: &PropValue) -> i64 { v.as_i64().unwrap_or(0) }
fn arr<const N: usize>(v: &PropValue) -> [f32; N] { let f = v.as_floats().unwrap_or(&[]); std::array::from_fn(|i| f.get(i).copied().unwrap_or(0.0) as f32) }
fn vec(v: &PropValue) -> Vec3 { arr::<3>(v).into() }
/// Ok(false): not a field here; it belongs in the property bag.
fn set_field(st: &mut State, id: Option<DataRef>, loc: &Loc, n: &str, v: &PropValue) -> Result<bool, String> {
    let gone = || "this data has been removed".to_string();
    macro_rules! put { ($t:expr) => {{ $t; return Ok(true); }} }
    if let (Loc::Id, Some(DataRef::Object(i))) = (loc, id) {
        match n {
            "matrix_world" => put!(st.set_world(i, value_mat(v).ok_or("expected a 4x4 matrix")?)),
            "matrix_local" => { let m = value_mat(v).ok_or("expected a 4x4 matrix")?; let o = st.doc.objects.get_mut(i).ok_or_else(gone)?; let m = if o.parent.is_some() { o.parent_inverse.inverse() * m } else { m }; put!(set_trs(&mut o.trs, &m)) }
            "parent" => {
                let p = match v.as_ref() { Some(DataRef::Object(p)) => Some(p), _ => None };
                let mut up = p; let mut steps = 0; while let Some(x) = up { if x == i { return Err("an object cannot be its own ancestor".into()); } up = st.doc.objects.get(x).and_then(|o| o.parent); steps += 1; if steps > 100_000 { break; } }
                let o = st.doc.objects.get_mut(i).ok_or_else(gone)?; o.parent = p; if p.is_none() { o.parent_bone = None; } return Ok(true);
            }
            _ => {}
        }
    }
    if let (Loc::PoseBone(b), Some(DataRef::Object(i))) = (loc, id) {
        if n == "matrix" { let m = value_mat(v).ok_or("expected a 4x4 matrix")?; st.set_pose_matrix(i, b, m); return Ok(true); }
        let o = st.doc.objects.get_mut(i).ok_or_else(gone)?;
        let pb = o.pose.entry(b.clone()).or_insert_with(|| PoseBone { trs: Trs { mode: RotationMode::Quaternion, ..Default::default() }, props: PropBag::new("types/PoseBone"), ..Default::default() });
        return Ok(trs_set(&mut pb.trs, n, v));
    }
    let d = &mut st.doc;
    match loc {
        Loc::Id => match id.ok_or("no datablock")? {
            DataRef::Scene => return set_field(st, None, &Loc::Settings("Scene".into()), n, v),
            DataRef::Object(i) => {
                let o = d.objects.get_mut(i).ok_or_else(gone)?;
                if trs_set(&mut o.trs, n, v) { return Ok(true); } if let Some(n) = n.strip_prefix("delta_") { if trs_set(&mut o.delta, n, v) { return Ok(true); } }
                match n {
                    "parent_bone" => put!(o.parent_bone = v.as_str().filter(|s| !s.is_empty()).map(Into::into)), "matrix_parent_inverse" => put!(o.parent_inverse = value_mat(v).ok_or("expected a 4x4 matrix")?),
                    "data" => put!(o.data = match v.as_ref() { None => ObjectData::Empty, Some(DataRef::Mesh(i)) => ObjectData::Mesh(i), Some(DataRef::Curve(i)) => ObjectData::Curve(i), Some(DataRef::Light(i)) => ObjectData::Light(i), Some(DataRef::Camera(i)) => ObjectData::Camera(i), Some(DataRef::Armature(i)) => ObjectData::Armature(i), Some(DataRef::Block(i)) => ObjectData::Block(i), _ => return Err("object data must be a mesh, curve, light, camera, armature, lattice, metaball, volume or point cloud".into()) }),
                    _ => {}
                }
            }
            DataRef::Material(i) => if n == "use_nodes" { put!(d.materials.get_mut(i).ok_or_else(gone)?.use_nodes = flag(v)) },
            DataRef::World(i) => if n == "use_nodes" { put!(d.worlds.get_mut(i).ok_or_else(gone)?.use_nodes = flag(v)) },
            DataRef::Light(i) => { let l = d.lights.get_mut(i).ok_or_else(gone)?; match n {
                "use_nodes" => put!({ l.use_nodes = flag(v); if l.use_nodes && l.tree.nodes.is_empty() { l.tree = light_tree(); } }),
                "type" => put!({ l.kind = text(v); l.props.schema = format!("types/Light_{}", l.kind); }), _ => {} } }
            DataRef::Image(i) => { let m = d.images.get_mut(i).ok_or_else(gone)?; match n { "filepath" | "filepath_raw" => put!(m.filepath = text(v)), "source" => put!(m.source = text(v)), "alpha_mode" => put!(m.alpha_mode = text(v)), "colorspace" => put!(m.colorspace = text(v)), _ => {} } }
            DataRef::Armature(i) => if n == "pose_position" { put!(d.armatures.get_mut(i).ok_or_else(gone)?.rest_position = v.as_str() == Some("REST")) },
            DataRef::Curve(i) => if n == "bevel_object" { put!(d.curves.get_mut(i).ok_or_else(gone)?.bevel_object = match v.as_ref() { Some(DataRef::Object(o)) => Some(o), _ => None }) },
            DataRef::Collection(i) => { let c = d.collections.get_mut(i).ok_or_else(gone)?; match n { "hide_render" => put!(c.hide_render = flag(v)), "hide_viewport" => put!(c.hide_viewport = flag(v)), _ => {} } }
            DataRef::Action(i) => if n == "manual_range" { put!(d.actions.get_mut(i).ok_or_else(gone)?.frame_range = v.as_floats().filter(|f| f.len() == 2).map(|f| [f[0] as f32, f[1] as f32])) },
            DataRef::Mesh(i) => if n == "use_relative" || n == "eval_time" { let k = d.mesh_mut(i).ok_or_else(gone)?.shape_keys.as_mut().ok_or("the mesh has no shape keys")?; if n == "eval_time" { put!(k.eval_time = num(v)) } put!(k.relative = flag(v)) },
            DataRef::Block(i) => if n == "type" { let b = d.blocks.get_mut(i).ok_or_else(gone)?; if b.kind == "Texture" { put!(b.props.schema = format!("types/Texture_{}", text(v))) } },
            DataRef::NodeGroup(_) | DataRef::Camera(_) => {}
        },
        Loc::Settings(k) if k == "Scene" => match n {
            "name" => put!(d.scene.name = text(v)), "camera" => put!(d.scene.camera = match v.as_ref() { Some(DataRef::Object(i)) => Some(i), _ => None }), "world" => put!(d.scene.world = match v.as_ref() { Some(DataRef::World(i)) => Some(i), _ => None }),
            "frame_current" | "frame_float" => put!(d.scene.frame = num(v)), _ => {}
        },
        Loc::Modifier(k) => { let m = obj_mut(d, id).and_then(|o| o.modifiers.iter_mut().find(|m| &m.name == k)).ok_or_else(gone)?; match n { "show_viewport" => put!(m.show_viewport = flag(v)), "show_render" => put!(m.show_render = flag(v)), "node_group" => put!(m.node_group = match v.as_ref() { Some(DataRef::NodeGroup(i)) => Some(i), _ => None }), _ => {} } }
        Loc::Constraint(_) | Loc::PoseConstraint(..) => { let c = constraint_mut(d, id, loc).ok_or_else(gone)?; match n { "mute" => put!(c.mute = flag(v)), "enabled" => put!(c.mute = !flag(v)), "influence" => put!(c.influence = num(v)), _ => {} } }
        Loc::Target(_, i) | Loc::PoseTarget(_, _, i) => { let t = constraint_mut(d, id, loc).and_then(|c| c.targets.get_mut(*i)).ok_or_else(gone)?; match n { "target" => put!(t.object = match v.as_ref() { Some(DataRef::Object(i)) => Some(i), _ => None }), "subtarget" => put!(t.bone = text(v)), "weight" => put!(t.weight = num(v)), _ => {} } }
        Loc::Bone(k) => { let b = bone_mut(d, id, k).ok_or_else(gone)?; match n {
            "parent" => put!(b.parent = v.as_str().map(Into::into)), "use_connect" => put!(b.use_connect = flag(v)), "head" | "head_local" => put!(b.head = vec(v)), "tail" | "tail_local" => put!(b.tail = vec(v)), "roll" => put!(b.roll = num(v)), "use_deform" => put!(b.use_deform = flag(v)), "head_radius" => put!(b.head_radius = num(v)), "tail_radius" => put!(b.tail_radius = num(v)), "envelope_distance" => put!(b.envelope_distance = num(v)),
            "inherit_scale" => put!(b.inherit_scale = text(v)), "use_inherit_rotation" => put!(b.use_inherit_rotation = flag(v)), "use_local_location" => put!(b.use_local_location = flag(v)), "collections" => put!(b.collections = match v { PropValue::Strs(s) => s.clone(), _ => vec![] }), _ => {} } }
        Loc::Node(k) => { let x = tree_mut(d, id).and_then(|t| t.nodes.get_mut(k)).ok_or_else(gone)?; match n { "label" => put!(x.label = text(v)), "location" | "location_absolute" => put!(x.location = arr(v)), "mute" => put!(x.mute = flag(v)), "node_tree" => put!(x.group = match v.as_ref() { Some(DataRef::NodeGroup(i)) => Some(i), _ => None }), _ => {} } }
        Loc::Input(..) | Loc::Output(..) | Loc::GroupInput(_) | Loc::GroupOutput(_) => { let x = socket_mut(d, id, loc).ok_or_else(gone)?; match n { "name" => put!(x.name = text(v)), "default_value" => put!(x.default = v.clone()), "hide_value" => put!(x.hide_value = flag(v)), _ => {} } }
        Loc::FCurve(i) => { crate::anim::set_curve_field(action_mut(d, id).and_then(|a| a.curves.get_mut(*i)).ok_or_else(gone)?, n, v); return Ok(true); }
        Loc::Key(i, k) => return Ok(crate::anim::set_key_field(action_mut(d, id).and_then(|a| a.curves.get_mut(*i)?.keys.get_mut(*k)).ok_or_else(gone)?, n, v)), Loc::Anim(p) => return crate::anim::set_field(d, id, p, n, v),
        Loc::Driver(i) => { let x = anim_mut(d, id).and_then(|a| a.drivers.get_mut(*i)).ok_or_else(gone)?; match n { "use_self" => put!(x.use_self = flag(v)), "type" => put!(x.kind = text(v)), "expression" => put!(x.expression = text(v)), "data_path" => put!(x.data_path = text(v)), "array_index" => put!(x.array_index = int(v) as u32), "mute" => put!(x.mute = flag(v)), "polynomial" => put!(x.polynomial = v.as_floats().unwrap_or(&[]).iter().map(|x| *x as f32).collect()), n => { let _ = x; crate::anim::with_curve(d, id, &crate::anim::At::Driver(*i), |c| { crate::anim::set_curve_field(c, n, v); Ok(()) }).map_err(|e| e.to_string())?; return Ok(true); } } }
        Loc::DriverVar(i, j) => { let x = anim_mut(d, id).and_then(|a| a.drivers.get_mut(*i)?.vars.get_mut(*j)).ok_or_else(gone)?; match n { "name" => put!(x.name = text(v)), "type" => put!({ x.kind = text(v); let want = if matches!(x.kind.as_str(), "ROTATION_DIFF" | "LOC_DIFF") { 2 } else { 1 }; x.targets.resize(want, blank_target()); }), _ => {} } }
        Loc::DriverTarget(i, j, k) => { let x = anim_mut(d, id).and_then(|a| a.drivers.get_mut(*i)?.vars.get_mut(*j)?.targets.get_mut(*k)).ok_or_else(gone)?; match n { "id" => put!(x.id = v.as_ref()), "data_path" => put!(x.data_path = text(v)), "bone_target" => put!(x.bone = text(v)), "transform_type" => put!(x.transform_type = text(v)), "transform_space" => put!(x.transform_space = text(v)), "rotation_mode" => put!(x.rotation_mode = text(v)), _ => {} } }
        Loc::Spline(i) => { let x = curve_mut(d, id).and_then(|c| c.splines.get_mut(*i)).ok_or_else(gone)?; match n { "type" => put!(x.kind = text(v)), "use_cyclic_u" => put!(x.cyclic = flag(v)), "order_u" => put!(x.order = int(v) as u32), "use_endpoint_u" => put!(x.use_endpoint = flag(v)), "use_bezier_u" => put!(x.use_bezier = flag(v)), "resolution_u" => put!(x.resolution = int(v) as u32), "use_smooth" => put!(x.smooth = flag(v)), "material_index" => put!(x.material_index = int(v) as u32), "use_cyclic_v" | "order_v" | "use_endpoint_v" | "use_bezier_v" | "resolution_v" | ".rows" => { let a = x.across.get_or_insert_with(Default::default); match n { "use_cyclic_v" => put!(a.cyclic = flag(v)), "order_v" => put!(a.order = int(v) as u32), "use_endpoint_v" => put!(a.use_endpoint = flag(v)), "use_bezier_v" => put!(a.use_bezier = flag(v)), "resolution_v" => put!(a.resolution = int(v) as u32), _ => put!(a.count = int(v) as u32) } } _ => {} } }
        Loc::Point(i, j) => { let x = curve_mut(d, id).and_then(|c| c.splines.get_mut(*i)?.points.get_mut(*j)).ok_or_else(gone)?; match n { "co" => put!({ x.co = vec(v); if let Some(w) = v.as_floats().and_then(|f| f.get(3)) { x.w = *w as f32; } }), "handle_left" => put!(x.handle_left = vec(v)), "handle_right" => put!(x.handle_right = vec(v)), "handle_left_type" => put!(x.handle_left_type = text(v)), "handle_right_type" => put!(x.handle_right_type = text(v)), "weight" => put!(x.w = num(v)), "radius" => put!(x.radius = num(v)), "tilt" => put!(x.tilt = num(v)), n => if let Some(f) = point_flag(n) { if flag(v) { x.flags |= f } else { x.flags &= !f } } } }
        Loc::ShapeKey(k) => { let ks = match id { Some(DataRef::Mesh(i)) => d.mesh_mut(i).and_then(|m| m.shape_keys.as_mut()), Some(DataRef::Block(i)) => match d.blocks.get_mut(i).map(|b| &mut b.data) { Some(BlockData::Lattice(l)) => l.shape_keys.as_mut(), _ => None }, _ => None }.ok_or_else(gone)?; let rel = ks.keys.iter().position(|x| Some(x.name.as_str()) == v.as_str()); let x = ks.keys.iter_mut().find(|x| &x.name == k).ok_or_else(gone)?; match n { "value" => put!(x.value = num(v).clamp(x.slider_min, x.slider_max)), "slider_min" => put!({ x.slider_min = num(v); x.value = x.value.max(x.slider_min); }), "slider_max" => put!({ x.slider_max = num(v); x.value = x.value.min(x.slider_max); }), "mute" => put!(x.mute = flag(v)), "vertex_group" => put!(x.vertex_group = text(v)), "relative_key" => put!(x.relative_to = rel.ok_or("no such shape key")?), _ => {} } }
        _ => {}
    }
    Ok(false)
}
pub fn blank_target() -> DriverTarget { DriverTarget { id: None, data_path: String::new(), bone: String::new(), transform_type: "LOC_X".into(), transform_space: "WORLD_SPACE".into(), rotation_mode: "AUTO".into() } }
fn light_tree() -> NodeTree { let mut t = NodeTree::default(); if let (Ok(a), Ok(b)) = (t.add("ShaderNodeEmission", None), t.add("ShaderNodeOutputLight", None)) { let _ = t.link_named(&a, "Emission", &b, "Surface"); if let Some(n) = t.nodes.get_mut(&a) { let _ = n.set_input("Color", [1.0f32; 4]); let _ = n.set_input("Strength", 1.0f32); } } t }

// ---- values between Rust and Python ----
/// Numbers, strings, tuples; flag sets as `set`; datablocks as `Handle`.
pub fn to_py<'p>(py: Python<'p>, v: &PropValue) -> PyResult<Bound<'p, PyAny>> {
    Ok(match v {
        PropValue::None => py.None().into_bound(py), PropValue::Bool(b) => PyBool::new(py, *b).to_owned().into_any(), PropValue::Int(i) => i.into_pyobject(py)?.into_any(), PropValue::Float(f) => PyFloat::new(py, *f).into_any(), PropValue::Str(s) => PyString::new(py, s).into_any(),
        PropValue::Floats(f) => PyTuple::new(py, f)?.into_any(), PropValue::Strs(s) => PySet::new(py, s)?.into_any(), PropValue::Ref(r) => Bound::new(py, Handle { h: handle(*r) })?.into_any(),
        PropValue::Ramp(r) => { let d = PyDict::new(py); d.set_item("stops", r.stops.iter().map(|s| (s.position, s.color.to_vec())).collect::<Vec<_>>())?; d.set_item("interpolation", &r.interpolation)?; d.set_item("color_mode", &r.color_mode)?; d.set_item("hue_interpolation", &r.hue_interpolation)?; d.into_any() }
        PropValue::Curves(c) => { let d = PyDict::new(py); d.set_item("curves", c.curves.iter().map(|c| c.iter().map(|p| (p.x, p.y, p.handle.clone())).collect::<Vec<_>>()).collect::<Vec<_>>())?; d.set_item("use_clip", c.use_clip)?; d.set_item("clip_min", c.clip_min.to_vec())?; d.set_item("clip_max", c.clip_max.to_vec())?; d.set_item("extend", &c.extend)?; d.into_any() }
    })
}
pub fn from_py(o: &Bound<'_, PyAny>) -> PyResult<PropValue> {
    if o.is_none() { return Ok(PropValue::None); }
    if let Ok(b) = o.cast::<PyBool>() { return Ok(PropValue::Bool(b.is_true())); }
    if let Ok(h) = o.cast::<Handle>() { return Ok(PropValue::Ref(data_ref(h.get().h)?)); }
    if let Ok(s) = o.cast::<Struct>() { return s.get().id.map(PropValue::Ref).ok_or_else(|| PyTypeError::new_err("expected a datablock")); }
    if o.is_instance_of::<PyInt>() { return Ok(PropValue::Int(o.extract()?)); }
    if let Ok(s) = o.cast::<PyString>() { return Ok(PropValue::Str(s.to_string())); }
    if o.is_instance_of::<PyFloat>() { return Ok(PropValue::Float(o.extract()?)); }
    if o.is_instance_of::<PySet>() || o.is_instance_of::<PyFrozenSet>() { let mut v = o.try_iter()?.map(|x| x?.extract::<String>()).collect::<PyResult<Vec<_>>>()?; v.sort(); return Ok(PropValue::Strs(v)); }
    if let Ok(d) = o.cast::<PyDict>() {
        let get = |k: &str| -> PyResult<Bound<'_, PyAny>> { d.get_item(k)?.ok_or_else(|| PyKeyError::new_err(k.to_string())) };
        if d.contains("stops")? { return Ok(PropValue::Ramp(ColorRamp { stops: get("stops")?.extract::<Vec<(f32, [f32; 4])>>()?.into_iter().map(|(position, color)| ColorStop { position, color }).collect(), interpolation: get("interpolation")?.extract()?, color_mode: get("color_mode")?.extract()?, hue_interpolation: get("hue_interpolation")?.extract()? })); }
        if d.contains("curves")? { return Ok(PropValue::Curves(CurveMap { curves: get("curves")?.extract::<Vec<Vec<(f32, f32, String)>>>()?.into_iter().map(|c| c.into_iter().map(|(x, y, handle)| CurvePoint { x, y, handle }).collect()).collect(), use_clip: get("use_clip")?.extract()?, clip_min: get("clip_min")?.extract()?, clip_max: get("clip_max")?.extract()?, extend: get("extend")?.extract()? })); }
    }
    if let Ok(f) = o.extract::<f64>() { return Ok(PropValue::Float(f)); }
    if let Ok(v) = o.extract::<Vec<f64>>() { return Ok(PropValue::Floats(v)); }
    if let Ok(v) = o.extract::<Vec<String>>() { return Ok(PropValue::Strs(v)); }
    Err(PyTypeError::new_err(format!("a value of type {} cannot be stored in a property", crate::mu::type_name(o))))
}
/// A datablock reference as it travels to and from properties.
#[pyclass(frozen, eq, hash, module = "_xen3d")]
#[derive(PartialEq, Eq, Hash)]
pub struct Handle { #[pyo3(get)] pub(crate) h: i64 }
#[pymethods] impl Handle { #[new] fn new(h: i64) -> PyResult<Self> { data_ref(h)?; Ok(Self { h }) } #[getter] fn kind(&self) -> &'static str { KINDS[(self.h >> 56) as usize] } fn __repr__(&self) -> String { format!("Handle({} #{})", self.kind(), self.h as u32) } }

impl Struct {
    pub fn location(&self) -> Loc { lock(&self.loc).clone() }
    fn elsewhere(&self, st: &State) -> bool { self.scene.is_some_and(|u| u != st.doc.scene.uid) }
    /// Runs `f` with the document's current scene being this Struct's.
    fn seen<T>(&self, f: impl FnOnce(&State) -> PyResult<T>) -> PyResult<T> {
        { let st = self.doc.get().read(); self.check(&st)?; if !self.elsewhere(&st) { return f(&st); } }
        self.acted(|st| f(st))
    }
    fn acted<T>(&self, f: impl FnOnce(&mut State) -> PyResult<T>) -> PyResult<T> {
        let mut st = self.doc.get().write(); self.check(&st)?;
        let Some(i) = self.scene.filter(|_| self.elsewhere(&st)).and_then(|u| st.doc.other_scenes.iter().position(|s| s.uid == u)) else { return f(&mut st) };
        let d = &mut st.doc; std::mem::swap(&mut d.scene, &mut d.other_scenes[i]); let r = f(&mut st);
        let d = &mut st.doc; std::mem::swap(&mut d.scene, &mut d.other_scenes[i]); r
    }
    pub fn check(&self, st: &State) -> PyResult<()> { if self.epoch == st.epoch && self.id.is_none_or(|i| alive(&st.doc, i)) && self.scene.is_none_or(|u| u == st.doc.scene.uid || st.doc.other_scenes.iter().any(|s| s.uid == u)) { Ok(()) } else { Err(PyReferenceError::new_err("StructRNA has been removed: this datablock no longer exists")) } }
    pub fn read_value(&self, name: &str) -> PyResult<Option<PropValue>> {
        let loc = self.location(); if loc == Loc::Free { return Ok(lock(&self.free).get(name).cloned()); } let joined; let (loc, name) = if let Loc::Side(k) = &loc { joined = format!("{k}.{name}"); (Loc::Id, joined.as_str()) } else { (loc, name) };
        self.seen(|st| {
            if let Loc::Dot(i, p) = &loc { return Ok(crate::sim::whole(&st.doc, self.id, *i).and_then(|b| b.values.get(&format!("{p}.{name}"))).cloned()); }
        if let Some(v) = field(st, self.id, &loc, name) { return Ok(Some(v)); }
            if let Some(b) = bag(&st.doc, self.id, &loc) { return Ok(match b.get(name) { Some(PropValue::Ref(r)) if !alive(&st.doc, *r) => Some(PropValue::None), v => v.cloned() }); }
            Ok(if matches!(loc, Loc::Id) { custom_ref(&st.doc, self.id).and_then(|c| c.get(&format!("_xen:{name}"))).cloned() } else { None })
        })
    }
    /// False: there is nowhere to keep this value.
    pub fn write_value(&self, name: &str, v: PropValue) -> PyResult<bool> {
        let loc = self.location(); if loc == Loc::Free { lock(&self.free).insert(name.into(), v); return Ok(true); } let joined; let (loc, name) = if let Loc::Side(k) = &loc { joined = format!("{k}.{name}"); (Loc::Id, joined.as_str()) } else { (loc, name) };
        self.acted(|st| {
            if let Loc::Dot(i, p) = &loc { let up = i.map_or(Loc::Id, Loc::Particles); return Ok(match bag_mut(&mut st.doc, self.id, &up) { Some(b) => { b.set_raw(&format!("{p}.{name}"), v); true } None => false }); }
        crate::sim::ready(&mut st.doc, self.id, &loc);
        if set_field(st, self.id, &loc, name, &v).map_err(PyValueError::new_err)? { crate::splines::lay_after(&mut st.doc, self.id, &loc, name); return Ok(true); }
            if let Some(b) = bag_mut(&mut st.doc, self.id, &loc) { b.set_raw(name, v); return Ok(true); }
            if matches!(loc, Loc::Id) && let Some(c) = custom_mut(&mut st.doc, self.id) { c.insert(format!("_xen:{name}"), v); return Ok(true); }
            Ok(false)
        })
    }
}
#[pymethods]
impl Struct {
    #[new]
    #[pyo3(signature = (doc, id=None, loc=None))]
    fn new(doc: Py<Doc>, id: Option<i64>, loc: Option<&Bound<'_, PyTuple>>) -> PyResult<Self> {
        let epoch = doc.get().read().epoch; let scene = match loc { Some(t) if !t.is_empty() && t.get_item(0)?.extract::<String>()? == "scene" => Some(t.get_item(1)?.extract()?), _ => None };
        Ok(Self { doc, id: id.map(data_ref).transpose()?, loc: Mutex::new(loc.map(loc_of).transpose()?.unwrap_or(Loc::Id)), epoch, free: Default::default(), scene })
    }
    #[getter] fn _doc(&self, py: Python<'_>) -> Py<Doc> { self.doc.clone_ref(py) }
    #[getter] fn _scene(&self) -> Option<u32> { self.scene }
    #[getter] fn _h(&self) -> Option<i64> { self.id.map(handle) }
    fn _alive(&self) -> bool { self.check(&self.doc.get().read()).is_ok() }
    /// Points somewhere else, after a rename or when an earlier sibling was removed.
    fn _move(&self, loc: &Bound<'_, PyTuple>) -> PyResult<()> { *lock(&self.loc) = loc_of(loc)?; Ok(()) }
    /// The stored value or Blender's default; `missing` if neither is known.
    #[pyo3(signature = (name, missing=None))]
    fn _get<'p>(&self, py: Python<'p>, name: &str, missing: Option<Bound<'p, PyAny>>) -> PyResult<Bound<'p, PyAny>> { match self.read_value(name)? { Some(v) => to_py(py, &v), None => Ok(missing.unwrap_or_else(|| py.None().into_bound(py))) } }
    fn _set(&self, name: &str, v: &Bound<'_, PyAny>) -> PyResult<bool> { if let Ok(s) = v.cast::<Struct>() { self.shares(s.get())?; } self.write_value(name, from_py(v)?) }
    fn _mu_get<'p>(slf: &Bound<'p, Self>, key: &str) -> PyResult<Bound<'p, PyAny>> { crate::prop::mu_get(slf, key) }
    fn _mu_set(slf: &Bound<'_, Self>, key: &Bound<'_, PyString>, v: &Bound<'_, PyAny>) -> PyResult<()> { slf.as_any().setattr(key, v) }
    /// Whether the value was changed from the default.
    fn _is_set(&self, name: &str) -> PyResult<bool> { let loc = self.location(); if loc == Loc::Free { return Ok(lock(&self.free).contains_key(name)); } self.seen(|st| Ok(bag(&st.doc, self.id, &loc).map(|b| b.values.contains_key(name)).unwrap_or(true))) }
    fn _unset(&self, name: &str) -> PyResult<()> { let loc = self.location(); if loc == Loc::Free { lock(&self.free).remove(name); return Ok(()); } self.acted(|st| { if let Some(b) = bag_mut(&mut st.doc, self.id, &loc) { b.values.remove(name); } Ok(()) }) }
    fn __eq__(&self, o: &Bound<'_, PyAny>) -> bool { let Ok(o) = o.cast::<Struct>() else { return false }; let o = o.get(); if std::ptr::eq(self, o) { return true; } let l = self.location(); l != Loc::Free && self.doc.as_ptr() == o.doc.as_ptr() && self.id == o.id && self.scene == o.scene && self.epoch == o.epoch && l == o.location() }
    fn __hash__(&self) -> u64 { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); self.id.hash(&mut h); self.epoch.hash(&mut h); h.finish() }

    // Custom properties. Values that a PropValue cannot hold (nested dicts, integer lists) travel as "\u{1}json:" strings, which the Python side makes.
    fn _custom_keys(&self) -> PyResult<Vec<String>> { self.with_custom(|c| c.keys().filter(|k| !k.starts_with("_xen:")).cloned().collect()) }
    fn _custom_get<'p>(&self, py: Python<'p>, k: &str) -> PyResult<Option<Bound<'p, PyAny>>> { self.with_custom(|c| c.get(k).cloned())?.map(|v| to_py(py, &v)).transpose() }
    fn _custom_set(&self, k: &str, v: &Bound<'_, PyAny>) -> PyResult<()> { let v = from_py(v)?; self.with_custom_mut(|c| { c.insert(k.into(), v); }) }
    fn _custom_del(&self, k: &str) -> PyResult<bool> { let mut had = false; self.with_custom_mut(|c| had = c.remove(k).is_some())?; Ok(had) }
}
impl Struct {
    /// Whether a datablock may be named here: one of another document would silently become whatever has its number in this one.
    fn shares(&self, o: &Struct) -> PyResult<()> {
        if self.doc.as_ptr() == o.doc.as_ptr() { return Ok(()); } let Some(id) = o.id else { return Ok(()) }; let title = |s: &Struct| name_of(&s.doc.get().read().doc, id);
        let n = title(o); if n.is_some() && title(self) == n { return Ok(()); }
        Err(crate::doc::err(XenError::invalid(format!("'{}' belongs to another document: bpy.data and an xen3d.Scene() of its own share no datablocks. Work in s = xen3d.Scene.current(), which is bpy's document, or make it in the scene itself", n.unwrap_or_default()))))
    }
    fn with_custom<T>(&self, f: impl FnOnce(&CustomProps) -> T) -> PyResult<T> {
        self.seen(|st| { let empty = CustomProps::new();
        let c = match self.location() { Loc::PoseBone(b) => obj(&st.doc, self.id).and_then(|o| o.pose.get(&b)).map(|p| &p.custom), Loc::Bone(b) => bone(&st.doc, self.id, &b).map(|b| &b.custom), _ => custom_ref(&st.doc, self.id) };
        Ok(f(c.unwrap_or(&empty)))
        })
    }
    fn with_custom_mut(&self, f: impl FnOnce(&mut CustomProps)) -> PyResult<()> {
        self.acted(|st| {
        let c = match self.location() { Loc::PoseBone(b) => obj_mut(&mut st.doc, self.id).map(|o| &mut o.pose.entry(b).or_insert_with(|| PoseBone { trs: Trs { mode: RotationMode::Quaternion, ..Default::default() }, props: PropBag::new("types/PoseBone"), ..Default::default() }).custom), Loc::Bone(b) => bone_mut(&mut st.doc, self.id, &b).map(|b| &mut b.custom), _ => custom_mut(&mut st.doc, self.id) };
        f(c.ok_or_else(|| PyTypeError::new_err("this type doesn't support IDProperties"))?); Ok(())
        })
    }
}

/// A list that iterates like a pool.
struct Few<'a, T>(Vec<(Id<T>, &'a T)>);
impl<'a, T> FromIterator<(Id<T>, &'a T)> for Few<'a, T> { fn from_iter<I: IntoIterator<Item = (Id<T>, &'a T)>>(i: I) -> Self { Self(i.into_iter().collect()) } }
impl<'a, T> Few<'a, T> { fn iter(&self) -> impl Iterator<Item = (Id<T>, &'a T)> + '_ { self.0.iter().copied() } }
fn clean_name(n: &str) -> String { let mut n = n.to_string(); while n.len() > 255 { n.pop(); } n }
#[pymethods]
impl Doc {
    #[new] fn new() -> Self { Self::from_document(Document::new()) }
    /// Handles of one kind in name order, as `bpy.data` lists them.
    fn list(&self, kind: &str) -> PyResult<Vec<i64>> {
        let st = self.read(); let d = &st.doc;
        macro_rules! l { ($p:expr, $v:ident) => {{ let mut v: Vec<(String, i64)> = $p.iter().map(|(i, x)| (x.name.clone(), handle(DataRef::$v(i)))).collect(); v.sort_by(|a, b| name_order(&a.0, &b.0)); v.into_iter().map(|x| x.1).collect() }} }
        Ok(match kind { "Object" => l!(d.objects, Object), "Mesh" => l!(d.meshes, Mesh), "Material" => l!(d.materials, Material), "Image" => l!(d.images, Image), "Light" => l!(d.lights, Light), "Camera" => l!(d.cameras, Camera), "World" => l!(d.worlds, World), "Armature" => l!(d.armatures, Armature), "Action" => l!(d.actions, Action), "Curve" => l!(d.curves, Curve), "NodeGroup" => l!(d.node_groups, NodeGroup),
            "Collection" => { let mut v: Vec<(String, i64)> = d.collections.iter().filter(|x| !roots(d).contains(&x.0)).map(|(i, x)| (x.name.clone(), handle(DataRef::Collection(i)))).collect(); v.sort_by(|a, b| name_order(&a.0, &b.0)); v.into_iter().map(|x| x.1).collect() }
            "Lattice" | "MetaBall" | "Volume" | "PointCloud" | "Texture" | "ParticleSettings" => l!(d.blocks.iter().filter(|x| x.1.kind == kind).collect::<Few<_>>(), Block),
            _ => return Err(PyValueError::new_err(format!("no datablocks of kind {kind}"))) })
    }
    fn count(&self, kind: &str) -> PyResult<usize> { let st = self.read(); let d = &st.doc; Ok(match kind { "Object" => d.objects.len(), "Mesh" => d.meshes.len(), "Material" => d.materials.len(), "Image" => d.images.len(), "Light" => d.lights.len(), "Camera" => d.cameras.len(), "World" => d.worlds.len(), "Armature" => d.armatures.len(), "Action" => d.actions.len(), "Curve" => d.curves.len(), "NodeGroup" => d.node_groups.len(), "Collection" => d.collections.len() - 1, k => d.blocks.iter().filter(|x| x.1.kind == k).count() }) }
    fn find(&self, kind: &str, name: &str) -> PyResult<Option<i64>> {
        let st = self.read(); let d = &st.doc; macro_rules! f { ($p:expr, $v:ident) => { $p.iter().find(|(_, x)| x.name == name).map(|(i, _)| handle(DataRef::$v(i))) } }
        Ok(match kind { "Object" => f!(d.objects, Object), "Mesh" => f!(d.meshes, Mesh), "Material" => f!(d.materials, Material), "Image" => f!(d.images, Image), "Light" => f!(d.lights, Light), "Camera" => f!(d.cameras, Camera), "World" => f!(d.worlds, World), "Armature" => f!(d.armatures, Armature), "Action" => f!(d.actions, Action), "Curve" => f!(d.curves, Curve), "Collection" => f!(d.collections, Collection).filter(|h| *h != handle(DataRef::Collection(d.scene.root))), "NodeGroup" => f!(d.node_groups, NodeGroup), k => d.blocks.iter().find(|(_, x)| x.kind == k && x.name == name).map(|(i, _)| handle(DataRef::Block(i))) })
    }
    /// New datablock under a unique name. `sub` is the light, curve or node group type; `data` the object's data.
    #[pyo3(signature = (kind, name, sub="", data=None))]
    fn create(&self, kind: &str, name: &str, sub: &str, data: Option<i64>) -> PyResult<i64> {
        let mut st = self.write(); let d = &mut st.doc; let name = clean_name(name);
        macro_rules! uniq { ($p:expr) => { unique_name(&name, |s| $p.iter().any(|x| x.1.name == s)) } }
        Ok(handle(match kind {
            "Object" => {
                let data = match data.map(data_ref).transpose()? { None => ObjectData::Empty, Some(DataRef::Mesh(i)) => ObjectData::Mesh(i), Some(DataRef::Curve(i)) => ObjectData::Curve(i), Some(DataRef::Light(i)) => ObjectData::Light(i), Some(DataRef::Camera(i)) => ObjectData::Camera(i), Some(DataRef::Armature(i)) => ObjectData::Armature(i), Some(DataRef::Block(i)) if d.blocks.get(i).is_some_and(|b| !matches!(b.kind.as_str(), "Texture" | "ParticleSettings")) => ObjectData::Block(i), _ => return Err(PyTypeError::new_err("object data must be a mesh, curve, light, camera, armature, lattice, metaball, volume, point cloud or None")) };
                let n = uniq!(d.objects); let mut o = Object::new(&n, data); if matches!(data, ObjectData::Empty) { o.props.set_raw("empty_display_type", "PLAIN_AXES"); } if matches!(data, ObjectData::Light(_)) { o.props.set_raw("visible_camera", false); o.props.set_raw("is_shadow_catcher", true); } DataRef::Object(d.objects.insert(o))
            }
            "Mesh" => DataRef::Mesh(d.add_mesh(Mesh { name, face_offsets: vec![0], ..Default::default() })), "Material" => DataRef::Material(d.new_material(&name)), "World" => DataRef::World(d.new_world(&name)), "Camera" => DataRef::Camera(d.new_camera(&name)),
            "Light" => DataRef::Light(d.new_light(&name, sub).map_err(err)?),
            "Armature" => { let n = uniq!(d.armatures); DataRef::Armature(d.armatures.insert(Armature { name: n, bones: vec![], rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() })) }
            "Action" => { let n = uniq!(d.actions); DataRef::Action(d.actions.insert(Action { name: n, curves: vec![], frame_range: None, custom: Default::default() })) }
            "Curve" => { let n = uniq!(d.curves); let kind = if sub.is_empty() { "CURVE" } else { sub }; DataRef::Curve(d.curves.insert(Curve { name: n, kind: kind.into(), splines: vec![], materials: vec![], bevel_object: None, props: PropBag::new(if kind == "FONT" { "types/TextCurve" } else { "types/Curve" }), anim: Default::default(), custom: Default::default() })) }
            "Collection" => { let n = uniq!(d.collections); DataRef::Collection(d.collections.insert(Collection { name: n, ..Default::default() })) }
            "NodeGroup" => { let n = uniq!(d.node_groups); DataRef::NodeGroup(d.node_groups.insert(NodeGroup { name: n, kind: sub.into(), tree: NodeTree::default(), inputs: vec![], outputs: vec![], ..Default::default() })) }
            "Lattice" | "MetaBall" | "Volume" | "PointCloud" | "Texture" | "ParticleSettings" => { let i = d.new_block(&name, kind); if kind == "Texture" && !sub.is_empty() { if let Some(b) = d.blocks.get_mut(i) { b.props = PropBag::new(format!("types/Texture_{sub}")); } } DataRef::Block(i) }
            _ => return Err(PyValueError::new_err(format!("cannot create a datablock of kind {kind}"))),
        }))
    }
    fn create_image(&self, name: &str, width: u32, height: u32, color: [f32; 4], float: bool) -> i64 { let mut st = self.write(); let d = &mut st.doc; let n = unique_name(name, |s| d.images.iter().any(|x| x.1.name == s)); let mut m = Image::generated(&n, width, height, color, float); if color[3] == 1.0 { m.file_channels = 3; } if float { m.colorspace = "Linear Rec.709".into(); } handle(DataRef::Image(d.images.insert(m))) }
    /// An image that will be read from `path` when first needed.
    fn image_from_file(&self, name: &str, path: &str) -> i64 { let mut st = self.write(); let d = &mut st.doc; let n = unique_name(name, |s| d.images.iter().any(|x| x.1.name == s)); let mut m = Image::generated(&n, 0, 0, [0.0; 4], false); m.source = "FILE".into(); m.filepath = path.into(); m.pixels = None; handle(DataRef::Image(d.images.insert(m))) }
    fn copy(&self, h: i64) -> PyResult<i64> {
        let mut st = self.write(); let d = &mut st.doc; let gone = || PyReferenceError::new_err("datablock has been removed");
        macro_rules! c { ($p:ident, $i:expr, $v:ident) => {{ let mut x = d.$p.get($i).ok_or_else(gone)?.clone(); x.name = unique_among(&x.name, || d.$p.iter().map(|y| y.1.name.as_str())); DataRef::$v(d.$p.insert(x)) }} }
        Ok(handle(match data_ref(h)? { DataRef::Scene => return Err(PyTypeError::new_err("a scene cannot be copied")), DataRef::Mesh(i) => { let m = d.meshes.get(i).ok_or_else(gone)?.as_ref().clone(); DataRef::Mesh(d.add_mesh(m)) } DataRef::Object(i) => c!(objects, i, Object), DataRef::Material(i) => c!(materials, i, Material), DataRef::Image(i) => c!(images, i, Image), DataRef::Light(i) => c!(lights, i, Light), DataRef::Camera(i) => c!(cameras, i, Camera), DataRef::World(i) => c!(worlds, i, World), DataRef::Armature(i) => c!(armatures, i, Armature), DataRef::Action(i) => c!(actions, i, Action), DataRef::Curve(i) => c!(curves, i, Curve), DataRef::Collection(i) => c!(collections, i, Collection), DataRef::NodeGroup(i) => c!(node_groups, i, NodeGroup), DataRef::Block(i) => { let mut x = d.blocks.get(i).ok_or_else(gone)?.clone(); x.name = unique_name(&x.name, |s| d.blocks.iter().any(|y| y.1.kind == x.kind && y.1.name == s)); DataRef::Block(d.blocks.insert(x)) } }))
    }
    /// Renames; the name is made unique as Blender does.
    fn rename(&self, h: i64, name: &str) -> PyResult<String> {
        let mut st = self.write(); let d = &mut st.doc; let r = data_ref(h)?; let base = clean_name(name);
        macro_rules! rn { ($p:ident, $i:expr) => {{ let n = unique_name(&base, |s| d.$p.iter().any(|x| x.0 != $i && x.1.name == s)); d.$p.get_mut($i).ok_or_else(|| PyReferenceError::new_err("datablock has been removed"))?.name = n.clone(); n }} }
        Ok(match r { DataRef::Scene => { d.scene.name = base.to_string(); base.to_string() } DataRef::Object(i) => rn!(objects, i), DataRef::Mesh(i) => { let n = unique_name(&base, |s| d.meshes.iter().any(|x| x.0 != i && x.1.name == s)); if let Some(m) = d.mesh_mut(i) { m.name = n.clone(); } n } DataRef::Material(i) => rn!(materials, i), DataRef::Image(i) => rn!(images, i), DataRef::Light(i) => rn!(lights, i), DataRef::Camera(i) => rn!(cameras, i), DataRef::World(i) => rn!(worlds, i), DataRef::Armature(i) => rn!(armatures, i), DataRef::Action(i) => rn!(actions, i), DataRef::Curve(i) => rn!(curves, i), DataRef::Collection(i) => rn!(collections, i), DataRef::NodeGroup(i) => rn!(node_groups, i), DataRef::Block(i) => { let kind = d.blocks.get(i).map(|b| b.kind.clone()).unwrap_or_default(); let n = unique_name(&base, |s| d.blocks.iter().any(|x| x.0 != i && x.1.kind == kind && x.1.name == s)); d.blocks.get_mut(i).ok_or_else(|| PyReferenceError::new_err("datablock has been removed"))?.name = n.clone(); n } })
    }
    /// Deletes a datablock and everything that pointed to it; removing object data removes its objects too, as Blender does.
    fn remove(&self, h: i64) -> PyResult<()> { let mut st = self.write(); let st = &mut *st; let r = data_ref(h)?; if !alive(&st.doc, r) { return Err(PyReferenceError::new_err("datablock has already been removed")); } if r == DataRef::Collection(st.doc.scene.root) { return Err(PyRuntimeError::new_err("the scene's master collection cannot be removed")); } remove(st, r); Ok(()) }
    fn users(&self, h: i64) -> PyResult<u32> { let st = self.read(); Ok(user_counts(&st.doc).get(&data_ref(h)?).copied().unwrap_or(0)) }
    /// Removes datablocks nobody uses; returns how many. `kept` lists handles with a fake user.
    fn purge(&self, kept: Vec<i64>, recursive: bool) -> PyResult<usize> {
        let mut st = self.write(); let st = &mut *st; let kept = kept.into_iter().map(data_ref).collect::<PyResult<Vec<_>>>()?; let mut n = 0;
        loop {
            let used = user_counts(&st.doc); let d = &st.doc; let mut dead: Vec<DataRef> = vec![];
            macro_rules! scan { ($p:expr, $v:ident) => { dead.extend($p.iter().map(|x| DataRef::$v(x.0)).filter(|r| !used.contains_key(r) && !kept.contains(r))) } }
            scan!(d.objects, Object); scan!(d.meshes, Mesh); scan!(d.materials, Material); scan!(d.images, Image); scan!(d.lights, Light); scan!(d.cameras, Camera); scan!(d.worlds, World); scan!(d.armatures, Armature); scan!(d.actions, Action); scan!(d.curves, Curve); scan!(d.node_groups, NodeGroup); scan!(d.blocks, Block);
            dead.extend(d.collections.iter().filter(|x| !roots(d).contains(&x.0)).map(|x| DataRef::Collection(x.0)).filter(|r| !used.contains_key(r) && !kept.contains(r)));
            if dead.is_empty() { break; } n += dead.len(); for r in dead { remove(st, r); } if !recursive { break; }
        }
        Ok(n)
    }
    // Collections.
    fn collection_items(&self, h: i64) -> PyResult<(Vec<i64>, Vec<i64>)> { let st = self.read(); let DataRef::Collection(i) = data_ref(h)? else { return Err(PyTypeError::new_err("expected a collection")) }; let c = st.doc.collections.get(i).ok_or_else(|| PyReferenceError::new_err("the collection has been removed"))?; Ok((c.objects.iter().filter(|o| st.doc.objects.contains(**o)).map(|o| handle(DataRef::Object(*o))).collect(), c.children.iter().filter(|o| st.doc.collections.contains(**o)).map(|o| handle(DataRef::Collection(*o))).collect())) }
    /// Every object below the collection, each once.
    fn collection_all(&self, h: i64) -> PyResult<Vec<i64>> { let st = self.read(); let DataRef::Collection(i) = data_ref(h)? else { return Err(PyTypeError::new_err("expected a collection")) }; let mut o = indexmap::IndexSet::new(); walk(&st.doc, i, 0, &mut o); Ok(o.into_iter().map(|x| handle(DataRef::Object(x))).collect()) }
    fn link(&self, collection: i64, item: i64) -> PyResult<()> {
        let mut st = self.write(); let DataRef::Collection(c) = data_ref(collection)? else { return Err(PyTypeError::new_err("expected a collection")) }; let gone = || PyReferenceError::new_err("the collection has been removed");
        let label = name_of(&st.doc, data_ref(item)?).unwrap_or_default(); let col = st.doc.collections.get_mut(c).ok_or_else(gone)?; let cname = col.name.clone();
        match data_ref(item)? {
            DataRef::Object(o) => { if col.objects.contains(&o) { return Err(PyRuntimeError::new_err(format!("Error: Object '{label}' already in collection '{cname}'"))); } col.objects.push(o); }
            DataRef::Collection(k) => { if col.children.contains(&k) { return Err(PyRuntimeError::new_err(format!("Error: Collection '{label}' already in collection '{cname}'"))); } if k == c || below(&st.doc, k, c, 0) { return Err(PyRuntimeError::new_err(format!("Error: Collection '{label}' cannot be linked into itself"))); } if let Some(col) = st.doc.collections.get_mut(c) { col.children.push(k); } }
            _ => return Err(PyTypeError::new_err("only objects and collections can be linked to a collection")),
        }
        Ok(())
    }
    fn unlink(&self, collection: i64, item: i64) -> PyResult<()> {
        let mut st = self.write(); let DataRef::Collection(c) = data_ref(collection)? else { return Err(PyTypeError::new_err("expected a collection")) }; let label = name_of(&st.doc, data_ref(item)?).unwrap_or_default();
        let col = st.doc.collections.get_mut(c).ok_or_else(|| PyReferenceError::new_err("the collection has been removed"))?; let before = col.objects.len() + col.children.len();
        match data_ref(item)? { DataRef::Object(o) => col.objects.retain(|x| *x != o), DataRef::Collection(k) => col.children.retain(|x| *x != k), _ => {} }
        if col.objects.len() + col.children.len() == before { return Err(PyRuntimeError::new_err(format!("Error: '{label}' not in collection '{}'", col.name))); } Ok(())
    }
    fn users_collection(&self, object: i64) -> PyResult<Vec<i64>> { let o = object_id(object)?; let st = self.read(); Ok(st.doc.collections.iter().filter(|c| c.1.objects.contains(&o)).map(|c| handle(DataRef::Collection(c.0))).collect()) }
    /// The objects of the current scene, or of the scene `uid`.
    #[pyo3(signature = (uid=None))]
    fn scene_objects(&self, uid: Option<u32>) -> Vec<i64> {
        let st = self.read(); let d = &st.doc;
        let root = uid.and_then(|u| d.other_scenes.iter().find(|s| s.uid == u)).map_or(d.scene.root, |s| s.root);
        d.objects_under(root).into_iter().map(|x| handle(DataRef::Object(x.0))).collect()
    }
    /// (uid, name) of every scene, by name, and the current one's uid.
    fn scenes(&self) -> (Vec<(u32, String)>, u32) {
        let st = self.read(); let d = &st.doc; let mut v: Vec<(u32, String)> = std::iter::once(&d.scene).chain(&d.other_scenes).map(|s| (s.uid, s.name.clone())).collect();
        v.sort_by(|a, b| name_order(&a.1, &b.1)); (v, d.scene.uid)
    }
    /// A new, empty scene; `like` gives its settings and world. Returns its uid.
    #[pyo3(signature = (name, like=None))]
    fn scene_new(&self, name: &str, like: Option<u32>) -> u32 {
        let mut st = self.write(); let d = &mut st.doc;
        let n = unique_name(name, |s| std::iter::once(&d.scene).chain(&d.other_scenes).any(|x| x.name == s));
        let mut new = like.and_then(|u| std::iter::once(&d.scene).chain(&d.other_scenes).find(|s| s.uid == u)).map(|s| xen_core::Scene { camera: None, compositor: None, anim: Default::default(), ..s.clone() }).unwrap_or_default();
        new.uid = std::iter::once(&d.scene).chain(&d.other_scenes).map(|s| s.uid).max().unwrap_or(0) + 1; new.name = n;
        new.root = d.collections.insert(Collection { name: "Scene Collection".into(), ..Default::default() });
        let uid = new.uid; d.other_scenes.push(new); uid
    }
    fn current_scene(&self) -> u32 { self.read().doc.scene.uid }
    /// Whether an object is in a scene, without listing the scene.
    #[pyo3(signature = (h, uid=None))]
    fn in_scene(&self, h: i64, uid: Option<u32>) -> PyResult<bool> {
        fn has(d: &Document, c: Id<Collection>, o: Id<Object>, depth: u32) -> bool { d.collections.get(c).is_some_and(|c| c.objects.contains(&o) || depth < 64 && c.children.iter().any(|&k| has(d, k, o, depth + 1))) }
        let DataRef::Object(o) = data_ref(h)? else { return Ok(false) }; let st = self.read(); let d = &st.doc;
        Ok(has(d, uid.and_then(|u| d.other_scenes.iter().find(|s| s.uid == u)).map_or(d.scene.root, |s| s.root), o, 0))
    }
    /// The settings of view layers: those of a scene's current layer are the scene's own, which renders read; the others wait
    /// under the layer's name. `op`: "make" (settings for `a`), "switch" (from `a` to `b`), "rename" (`a` to `b`),
    /// "name" (the current one is called `b`), "drop" (`a`).
    fn layer_settings(&self, uid: u32, op: &str, a: &str, b: &str) -> PyResult<()> {
        const KINDS: [&str; 3] = ["ViewLayer", "CyclesRenderLayerSettings", "ViewLayerEEVEE"];
        let mut st = self.write(); let d = &mut st.doc; let s = if d.scene.uid == uid { &mut d.scene } else { d.other_scenes.iter_mut().find(|s| s.uid == uid).ok_or_else(|| PyReferenceError::new_err("the scene has been removed"))? };
        let new = |k: &str| PropBag::new(format!("types/{k}")); let key = |k: &str, n: &str| format!("{k}@{n}");
        for k in KINDS { match op {
            "make" => { s.nested.entry(key(k, a)).or_insert_with(|| new(k)); }
            "switch" => { let b = s.nested.remove(&key(k, b)).unwrap_or_else(|| new(k)); if let Some(old) = s.settings.insert(k.into(), b) { s.nested.insert(key(k, a), old); } }
            "rename" => if let Some(x) = s.nested.remove(&key(k, a)) { s.nested.insert(key(k, b), x); },
            "drop" => { s.nested.remove(&key(k, a)); }
            "name" => {}
            _ => return Err(PyValueError::new_err("unknown operation")),
        } }
        if op == "switch" || op == "name" { s.settings.entry(KINDS[0].into()).or_insert_with(|| new(KINDS[0])).set_raw("name", PropValue::Str(b.into())); }
        Ok(())
    }
    fn scene_activate(&self, uid: u32) -> PyResult<()> {
        let mut st = self.write(); let d = &mut st.doc; if d.scene.uid == uid { return Ok(()); }
        let i = d.other_scenes.iter().position(|s| s.uid == uid).ok_or_else(|| PyReferenceError::new_err("that scene has been removed"))?;
        std::mem::swap(&mut d.scene, &mut d.other_scenes[i]); Ok(())
    }
    fn scene_remove(&self, uid: u32) -> PyResult<()> {
        let mut st = self.write(); let d = &mut st.doc;
        let gone = if d.scene.uid == uid { let next = d.other_scenes.pop().ok_or_else(|| PyRuntimeError::new_err("Error: the last scene cannot be removed"))?; std::mem::replace(&mut d.scene, next) }
            else { let i = d.other_scenes.iter().position(|s| s.uid == uid).ok_or_else(|| PyReferenceError::new_err("that scene has been removed"))?; d.other_scenes.remove(i) };
        d.collections.remove(gone.root); Ok(())
    }
    fn children_of(&self, object: i64) -> PyResult<Vec<i64>> { let o = object_id(object)?; let st = self.read(); Ok(st.doc.objects.iter().filter(|x| x.1.parent == Some(o)).map(|x| handle(DataRef::Object(x.0))).collect()) }
    /// Grows with every change (and update): equal numbers mean nothing happened.
    #[getter] fn writes(&self) -> u64 { self.writes.load(std::sync::atomic::Ordering::Relaxed) }
    #[getter] fn filepath(&self) -> String { self.read().doc.filepath.as_ref().map(|p| p.display().to_string()).unwrap_or_default() }
    #[setter] fn set_filepath(&self, p: &str) { self.write().doc.filepath = (!p.is_empty()).then(|| p.into()); }
    /// Takes over another document's contents; every pointer into the old one becomes invalid.
    fn replace(&self, other: &Bound<'_, Doc>) { if std::ptr::eq(self, other.get()) { return; } let (doc, world, pose) = { let o = other.get().read(); (o.doc.clone(), o.world.clone(), o.pose.clone()) }; let mut st = self.write(); st.epoch += 1; st.doc = doc; st.world = world; st.pose = pose; }
    /// An independent copy; meshes and pixels are shared until one side changes them.
    fn snapshot(&self) -> Self { let st = self.read(); Self { state: RwLock::new(State { doc: st.doc.clone(), world: st.world.clone(), pose: st.pose.clone(), epoch: 0, noted: None }), writes: Default::default() } }
    /// Refreshes cached world and pose matrices, animation and drivers; returns problems found (broken drivers, dependency cycles).
    fn update(&self) -> PyResult<Vec<String>> { self.write().update().map_err(err) }
    #[getter] fn frame(&self) -> f32 { self.read().doc.scene.frame }
    #[setter] fn set_frame(&self, f: f32) { let mut s = self.write(); s.doc.scene.frame = f; s.noted = Some(Default::default()); s.doc.held = Default::default(); }
    /// Marks which other datablocks point at this one (as Blender's `user_map`).
    fn uses(&self, h: i64) -> PyResult<Vec<i64>> { let st = self.read(); let r = data_ref(h)?; let mut o = vec![]; visit_users(&st.doc, &mut |user, used| if used == r { if let Some(u) = user { o.push(handle(u)); } }); o.sort_unstable(); o.dedup(); Ok(o) }
}
/// The collections that are the scenes' own.
fn roots(d: &Document) -> Vec<Id<Collection>> { std::iter::once(&d.scene).chain(&d.other_scenes).map(|s| s.root).collect() }
/// Blender sorts names without case, numbers in suffixes by value.
fn name_order(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| -> (String, i64) { match s.rsplit_once('.') { Some((x, n)) if !n.is_empty() && n.len() < 10 && n.bytes().all(|c| c.is_ascii_digit()) => (x.to_lowercase(), n.parse().unwrap_or(0)), _ => (s.to_lowercase(), 0) } };
    split(a).cmp(&split(b)).then_with(|| a.cmp(b))
}
fn walk(d: &Document, c: Id<Collection>, depth: u32, o: &mut indexmap::IndexSet<Id<Object>>) { if depth > 64 { return; } if let Some(c) = d.collections.get(c) { o.extend(c.objects.iter().filter(|x| d.objects.contains(**x))); for k in &c.children { walk(d, *k, depth + 1, o); } } }
fn below(d: &Document, top: Id<Collection>, what: Id<Collection>, depth: u32) -> bool { depth < 64 && d.collections.get(top).is_some_and(|c| c.children.iter().any(|k| *k == what || below(d, *k, what, depth + 1))) }

/// Calls `f(user, used)` for every use that keeps a datablock alive.
fn visit_users(d: &Document, f: &mut dyn FnMut(Option<DataRef>, DataRef)) {
    fn bags(u: DataRef, b: &PropBag, f: &mut dyn FnMut(Option<DataRef>, DataRef)) { for v in b.values.values() { if let PropValue::Ref(r) = v { if !matches!(r, DataRef::Object(_)) { f(Some(u), *r); } } } }
    fn tree(u: DataRef, t: &NodeTree, f: &mut dyn FnMut(Option<DataRef>, DataRef)) { for n in t.nodes.values() { bags(u, &n.props, f); if let Some(g) = n.group { f(Some(u), DataRef::NodeGroup(g)); } for s in n.inputs.iter() { if let PropValue::Ref(r) = &s.default { if !matches!(r, DataRef::Object(_)) { f(Some(u), *r); } } } } }
    fn anim(u: DataRef, a: &AnimData, f: &mut dyn FnMut(Option<DataRef>, DataRef)) { if let Some(x) = a.action { f(Some(u), DataRef::Action(x)); } fn strips(u: DataRef, s: &[NlaStrip], f: &mut dyn FnMut(Option<DataRef>, DataRef)) { for s in s { if let Some(x) = s.action { f(Some(u), DataRef::Action(x)); } strips(u, &s.strips, f); } } for t in &a.nla { strips(u, &t.strips, f); } }
    f(None, DataRef::Collection(d.scene.root)); if let Some(w) = d.scene.world { f(None, DataRef::World(w)); } if let Some(g) = d.scene.compositor { f(None, DataRef::NodeGroup(g)); } anim(DataRef::Scene, &d.scene.anim, f); for b in d.scene.nested.values() { bags(DataRef::Scene, b, f); }
    for s in &d.other_scenes { f(None, DataRef::Collection(s.root)); if let Some(w) = s.world { f(None, DataRef::World(w)); } if let Some(g) = s.compositor { f(None, DataRef::NodeGroup(g)); }
        anim(DataRef::Scene, &s.anim, f); }
    for (i, c) in d.collections.iter() { let u = DataRef::Collection(i); for o in &c.objects { f(Some(u), DataRef::Object(*o)); } for k in &c.children { f(Some(u), DataRef::Collection(*k)); } }
    for (i, o) in d.objects.iter() {
        let u = DataRef::Object(i); if let Some(x) = data_of(o) { f(Some(u), x); } for m in o.material_overrides.values().flatten() { f(Some(u), DataRef::Material(*m)); }
        for m in &o.modifiers { bags(u, &m.props, f); if let Some(g) = m.node_group { f(Some(u), DataRef::NodeGroup(g)); } } for c in &o.constraints { bags(u, &c.props, f); }
        for p in o.pose.values() { for c in &p.constraints { bags(u, &c.props, f); } if let Some(PropValue::Ref(r)) = p.props.values.get("custom_shape") { f(Some(u), *r); } } anim(u, &o.anim, f); bags(u, &o.props, f); for b in o.nested.values().chain(o.modifiers.iter().flat_map(|m| m.nested.values())) { bags(u, b, f); } for p in &o.particles { bags(u, &p.props, f); if let Some(s) = p.settings { f(Some(u), DataRef::Block(s)); } }
        for v in o.custom.values() { if let PropValue::Ref(r) = v { f(Some(u), *r); } }
    }
    for (i, m) in d.meshes.iter() { let u = DataRef::Mesh(i); for m in m.materials.iter().flatten() { f(Some(u), DataRef::Material(*m)); } if let Some(k) = &m.shape_keys { anim(u, &k.anim, f); } }
    for (i, m) in d.curves.iter() { let u = DataRef::Curve(i); for m in m.materials.iter().flatten() { f(Some(u), DataRef::Material(*m)); } anim(u, &m.anim, f); }
    for (i, m) in d.materials.iter() { let u = DataRef::Material(i); tree(u, &m.tree, f); anim(u, &m.anim, f); }
    for (i, m) in d.worlds.iter() { let u = DataRef::World(i); tree(u, &m.tree, f); anim(u, &m.anim, f); }
    for (i, m) in d.lights.iter() { let u = DataRef::Light(i); tree(u, &m.tree, f); anim(u, &m.anim, f); }
    for (i, m) in d.node_groups.iter() { tree(DataRef::NodeGroup(i), &m.tree, f); anim(DataRef::NodeGroup(i), &m.anim, f); }
    for (i, m) in d.blocks.iter() { let u = DataRef::Block(i); for m in m.materials.iter().flatten() { f(Some(u), DataRef::Material(*m)); } if let BlockData::Tree(t) = &m.data { tree(u, t, f); } bags(u, &m.props, f); anim(u, &m.anim, f); }
    for (i, m) in d.cameras.iter() { anim(DataRef::Camera(i), &m.anim, f); } for (i, m) in d.armatures.iter() { anim(DataRef::Armature(i), &m.anim, f); }
}
fn user_counts(d: &Document) -> HashMap<DataRef, u32> { let mut m = HashMap::new(); visit_users(d, &mut |_, r| *m.entry(r).or_insert(0) += 1); m }

fn remove(st: &mut State, r: DataRef) {
    let d = &mut st.doc;
    if matches!(r, DataRef::Mesh(_) | DataRef::Curve(_) | DataRef::Light(_) | DataRef::Camera(_) | DataRef::Armature(_) | DataRef::Block(_)) { let users: Vec<_> = d.objects.iter().filter(|o| data_of(o.1) == Some(r)).map(|o| o.0).collect(); for o in users { remove(st, DataRef::Object(o)); } }
    let d = &mut st.doc;
    match r {
        DataRef::Object(i) => {
            d.objects.remove(i); st.world.remove(&i); st.pose.remove(&i); for s in std::iter::once(&mut d.scene).chain(&mut d.other_scenes) { if s.camera == Some(i) { s.camera = None; } }
            for c in d.collections.ids() { if let Some(c) = d.collections.get_mut(c) { c.objects.retain(|x| *x != i); } }
            for k in d.objects.ids() { if let Some(o) = d.objects.get_mut(k) { if o.parent == Some(i) { o.parent = None; } } }
        }
        DataRef::Mesh(i) => { d.meshes.remove(i); } DataRef::Image(i) => { d.images.remove(i); } DataRef::Light(i) => { d.lights.remove(i); } DataRef::Camera(i) => { d.cameras.remove(i); } DataRef::Armature(i) => { d.armatures.remove(i); } DataRef::Curve(i) => { d.curves.remove(i); }
        DataRef::World(i) => { d.worlds.remove(i); for s in std::iter::once(&mut d.scene).chain(&mut d.other_scenes) { if s.world == Some(i) { s.world = None; } } }
        DataRef::Material(i) => {
            d.materials.remove(i); for m in d.meshes.ids() { if d.meshes.get(m).is_some_and(|x| x.materials.contains(&Some(i))) { if let Some(x) = d.mesh_mut(m) { for s in &mut x.materials { if *s == Some(i) { *s = None; } } } } }
            for c in d.curves.ids() { if let Some(c) = d.curves.get_mut(c) { for s in &mut c.materials { if *s == Some(i) { *s = None; } } } } for o in d.objects.ids() { if let Some(o) = d.objects.get_mut(o) { for s in o.material_overrides.values_mut() { if *s == Some(i) { *s = None; } } } }
        }
        DataRef::Action(i) => { d.actions.remove(i); for o in d.objects.ids() { if let Some(o) = d.objects.get_mut(o) { if o.anim.action == Some(i) { o.anim.action = None; } } } for m in d.meshes.ids() { if d.meshes.get(m).and_then(|m| m.shape_keys.as_ref()).is_some_and(|k| k.anim.action == Some(i)) { if let Some(k) = d.mesh_mut(m).and_then(|m| m.shape_keys.as_mut()) { k.anim.action = None; } } } for m in d.materials.ids() { if let Some(m) = d.materials.get_mut(m) { if m.anim.action == Some(i) { m.anim.action = None; } } } }
        DataRef::Collection(i) => { d.collections.remove(i); for c in d.collections.ids() { if let Some(c) = d.collections.get_mut(c) { c.children.retain(|x| *x != i); } } }
        DataRef::NodeGroup(i) => { d.node_groups.remove(i); } DataRef::Block(i) => { d.blocks.remove(i); } DataRef::Scene => {}
    }
}
/// The mesh a Struct points to, shared.
pub fn shared_mesh(s: &Struct) -> PyResult<Arc<Mesh>> { let st = s.doc.get().read(); s.check(&st)?; match s.id { Some(DataRef::Mesh(i)) => st.doc.meshes.get(i).cloned().ok_or_else(|| PyReferenceError::new_err("the mesh has been removed")), Some(DataRef::Block(i)) => st.doc.blocks.get(i).and_then(crate::blocks::as_mesh).ok_or_else(|| PyTypeError::new_err("expected a mesh")), _ => Err(PyTypeError::new_err("expected a mesh")) } }
/// The bit of a curve point's flags that a property stands for.
fn point_flag(n: &str) -> Option<u8> { Some(match n { "select" | "select_control_point" => 2, "select_left_handle" => 1, "select_right_handle" => 4, "hide" => 8, _ => return None }) }
