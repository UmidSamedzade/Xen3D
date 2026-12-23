//! Lazy, dependency-ordered evaluation of transforms: object matrices, pose bones, constraints, drivers and animation.
//!
//! Nothing is computed before it is asked for, each thing at most once, and only datablocks that change are copied. A dependency
//! is followed at the level of single bones and properties, so a rig whose bones and controls feed each other is fine; a real
//! cycle is reported by name.
use crate::{bbone, bone::bone_matrix, constraint_more::PointValue, constraint, fcurve, ik, splineik, math::*, path::{self, Block, BlockMut, Tok}};
use std::{collections::{HashMap, HashSet}, sync::Arc};
use rayon::prelude::*;
use xen_core::{glam::DMat3, *};

pub(crate) type Hash = std::hash::BuildHasherDefault<schema::Words>;
pub(crate) type Fast<K, V> = HashMap<K, V, Hash>;

/// What constraints need to know about surfaces (Shrinkwrap). Points are in the object's space.
pub trait Geometry: Sync {
    fn nearest(&self, ev: &mut Evaluator, object: Id<Object>, p: DVec3, vertices_only: bool) -> Result<Option<SurfaceHit>>;
    /// Hits along the ray, nearest first.
    fn ray(&self, ev: &mut Evaluator, object: Id<Object>, origin: DVec3, dir: DVec3) -> Result<Vec<SurfaceHit>>;
    /// Weighted mean of the position and of the normal of a vertex group's vertices, in the object's space; None without such vertices.
    fn group(&self, _ev: &mut Evaluator, _object: Id<Object>, name: &str) -> Result<Option<(DVec3, DVec3)>> { Err(XenError::unsupported(format!("vertex group '{name}' as a constraint target where no surfaces are at hand"))) }
    /// One element of an attribute of the evaluated mesh, the last one when `index` is past the end; None if it has no such attribute.
    fn attribute(&self, _ev: &mut Evaluator, _object: Id<Object>, name: &str, _domain: &str, _index: usize) -> Result<Option<PointValue>> { Err(XenError::unsupported(format!("reading attribute '{name}' here"))) }
    /// A vertex of the finished shape, for vertex parents.
    fn vertex(&self, ev: &mut Evaluator, object: Id<Object>, index: u32) -> Result<Option<DVec3>>;
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit { pub position: DVec3, /// Shading normal: the face's own, or the smooth one of a smooth face.
    pub normal: DVec3, /// Of the flat triangle.
    pub flat: DVec3 }

/// Bone name to armature-space matrix, in the armature's bone order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose { pub bones: IndexMap<String, Mat4>, /// How the bones of several segments bend.
    pub bends: HashMap<String, bbone::Bend> }
impl Pose { pub fn get(&self, bone: &str) -> Option<&Mat4> { self.bones.get(bone) } }

/// What was odd but did not stop the evaluation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report { pub cycles: Vec<String>, pub problems: Vec<String> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Node { World(Id<Object>), Bone(Id<Object>, usize), Driver(usize) }
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place { Basis, Constraints, BoneBasis(String), BoneConstraints(String) }
struct DriverEntry<'a> { owner: Option<DataRef>, path: Vec<Tok>, driver: &'a Driver, done: bool }

#[derive(Clone, Debug)]
pub(crate) struct BoneInfo { pub name: String, pub parent: Option<usize>, pub rest: DMat4, pub rest_inv: DMat4, /// Rest matrix relative to the parent's.
    pub offset: DMat4, pub length: f64, pub inherit_rotation: bool, pub inherit_scale: String, pub local_location: bool, pub connected: bool, pub relative_parent: bool }
impl BoneInfo {
    fn new(b: &Bone, parent: Option<(usize, &BoneInfo)>) -> Self {
        let rest = bone_matrix(b); let offset = match parent { Some((_, p)) => p.rest_inv * rest, None => rest };
        Self { name: b.name.clone(), parent: parent.map(|p| p.0), rest, rest_inv: rest.inverse(), offset, length: (b.tail - b.head).as_dvec3().length(), inherit_rotation: b.use_inherit_rotation, inherit_scale: if b.inherit_scale.is_empty() { "FULL".into() } else { b.inherit_scale.clone() }, local_location: b.use_local_location, connected: b.use_connect && parent.is_some(), relative_parent: b.props.bool("use_relative_parent") }
    }
}
pub(crate) struct ArmInfo { pub bones: Vec<BoneInfo>, pub index: Fast<String, usize>, pub rest_position: bool, pub bendy: bool }
struct PoseState { arm: Arc<ArmInfo>, done: Vec<Option<DMat4>>, /// Before IK, for bones of an IK chain.
    work: Vec<Option<DMat4>>, group_of: Vec<Option<usize>>, groups: Vec<ik::Group>, chain_of: Vec<Option<usize>>, chains: Vec<splineik::Chain> }

/// Where a bone's channels act, given its parent's pose.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParentFrame { pub turn: DMat4, pub place: DMat4, pub scale: DVec3 }
impl ParentFrame {
    pub fn new(b: &BoneInfo, parent: Option<(&BoneInfo, &DMat4)>) -> Self {
        let Some((pb, pose)) = parent else { let place = if b.local_location { b.rest } else { DMat4::from_translation(loc(&b.rest)) }; return Self { turn: b.rest, place, scale: DVec3::ONE } };
        let full = *pose * b.offset; let mode = b.inherit_scale.as_str(); let mut scale = DVec3::ONE;
        let turn = if b.inherit_rotation && mode == "FULL" { full } else {
            // The parent's rotation (or its rest rotation) with only the part of its scale that the mode keeps.
            let p3 = m3(if b.inherit_rotation { pose } else { &pb.rest }); let ps = sizes(&m3(pose));
            // Without the parent's rotation its shear is ignored, and its sizes evened out so that the volume stays.
            let v = ps.element_product(); let even = ps * if v > 0.0 { (m3(pose).determinant().abs() / v).cbrt() } else { 1.0 };
            let mut p = match mode {
                "FULL" => scale_cols(&normalized(&p3), ps),
                "NONE_LEGACY" => normalized(&p3),
                "FIX_SHEAR" => if b.inherit_rotation { p3 } else { scale_cols(&normalized(&p3), even) },
                _ => orthogonalize(&p3, 1, true),
            };
            if mode == "AVERAGE" { p *= m3(pose).determinant().abs().cbrt(); }
            if mode == "ALIGNED" { scale = if !b.inherit_rotation { even } else { sizes(&orthogonalize(&m3(pose), 1, false)) }; }
            let mut t = p * m3(&b.offset); if mode == "FIX_SHEAR" { t = orthogonalize(&t, 1, false); } compose(t, loc(&full))
        };
        let place = if b.local_location { full } else { compose(m3(pose), loc(&full)) };
        Self { turn, place, scale }
    }
    pub fn to_pose(&self, local: &DMat4) -> DMat4 { compose(scale_cols(&(m3(&self.turn) * m3(local)), self.scale), self.place.transform_point3(loc(local))) }
    pub fn to_local(&self, pose: &DMat4) -> DMat4 { let s = DVec3::ONE / self.scale; compose(scale_cols(&(m3(&self.turn).inverse() * m3(pose)), s), self.place.inverse().transform_point3(loc(pose))) }
}

/// Coordinate systems of a constraint's owner or target.
#[allow(clippy::large_enum_variant)] // one a constraint stack, on the stack and never stored
pub(crate) enum Spaces { Object { local: DMat4 }, Bone { world: DMat4, rest: DMat4, frame: ParentFrame } }
impl Spaces {
    pub fn enter(&self, m: &DMat4, space: &str) -> DMat4 {
        match self {
            Self::Object { local } => if space == "LOCAL" { local.inverse() * *m } else { *m },
            Self::Bone { world, rest, frame } => { if !matches!(space, "POSE" | "LOCAL" | "LOCAL_WITH_PARENT") { return *m; } let p = world.inverse() * *m; match space { "POSE" => p, "LOCAL" => frame.to_local(&p), _ => rest.inverse() * p } }
        }
    }
    pub fn leave(&self, m: &DMat4, space: &str) -> DMat4 {
        match self {
            Self::Object { local } => if space == "LOCAL" { *local * *m } else { *m },
            Self::Bone { world, rest, frame } => match space { "POSE" => *world * *m, "LOCAL" => *world * frame.to_pose(m), "LOCAL_WITH_PARENT" => *world * (*rest * *m), _ => *m },
        }
    }
    pub fn rest_axes(&self) -> DMat3 { match self { Self::Object { .. } => DMat3::IDENTITY, Self::Bone { rest, .. } => m3(rest) } }
}

fn frame_of(arm: &Armature, bone: &str, parent_pose: Option<&Mat4>) -> Result<ParentFrame> {
    let b = arm.bone(bone).ok_or_else(|| XenError::not_found(format!("bone '{bone}' in armature '{}'", arm.name)))?; let Some(p) = &b.parent else { return Ok(ParentFrame::new(&BoneInfo::new(b, None), None)) };
    let p = arm.bone(p).ok_or_else(|| XenError::not_found(format!("'{p}', the parent of bone '{bone}'")))?; let q = parent_pose.ok_or_else(|| XenError::invalid(format!("bone '{bone}' has the parent '{}'; its pose matrix is needed", p.name)))?.as_dmat4();
    let p = BoneInfo::new(p, None); Ok(ParentFrame::new(&BoneInfo::new(b, Some((0, &p))), Some((&p, &q))))
}
/// The `matrix_basis` that puts a bone at `pose` (armature space), given its parent's pose matrix. Constraints are not considered.
pub fn basis_from_pose(arm: &Armature, bone: &str, parent_pose: Option<&Mat4>, pose: &Mat4) -> Result<Mat4> {
    let f = frame_of(arm, bone, parent_pose)?; let d = m3(&f.turn).determinant() * m3(&f.place).determinant() * f.scale.element_product();
    if d == 0.0 || !d.is_finite() { return Err(XenError::invalid(format!("the parent of bone '{bone}' is scaled to nothing, so no basis reaches that matrix"))); } Ok(f.to_local(&pose.as_dmat4()).as_mat4())
}
/// The armature-space matrix a `matrix_basis` gives, before constraints. The location of a connected bone does not count.
pub fn pose_from_basis(arm: &Armature, bone: &str, parent_pose: Option<&Mat4>, basis: &Mat4) -> Result<Mat4> {
    let f = frame_of(arm, bone, parent_pose)?; let mut m = basis.as_dmat4(); if arm.bone(bone).is_some_and(|b| b.use_connect && b.parent.is_some()) { m.w_axis = DVec3::ZERO.extend(1.0); } Ok(f.to_pose(&m).as_mat4())
}

/// Location, rotation and scale as a matrix.
pub fn trs_matrix(t: &Trs) -> DMat4 { compose(scale_cols(&trs_rotation(t), t.scale.as_dvec3()), t.location.as_dvec3()) }
pub fn trs_rotation(t: &Trs) -> DMat3 {
    use xen_core::glam::DQuat;
    match t.mode {
        RotationMode::Quaternion => { let q = t.quat.as_dquat(); DMat3::from_quat(if q.length_squared() < 1e-24 { DQuat::IDENTITY } else { q.normalize() }) }
        RotationMode::AxisAngle => { let a = DVec3::new(t.axis_angle[1] as f64, t.axis_angle[2] as f64, t.axis_angle[3] as f64); a.try_normalize().map(|x| DMat3::from_axis_angle(x, t.axis_angle[0] as f64)).unwrap_or(DMat3::IDENTITY) }
        m => euler_mat(t.euler.as_dvec3(), m),
    }
}
/// `Object.matrix_basis` with the delta transform.
pub fn object_basis(o: &Object) -> DMat4 {
    let d = Trs { mode: o.trs.mode, ..o.delta }; let s = o.trs.scale.as_dvec3() * d.scale.as_dvec3();
    compose(scale_cols(&(trs_rotation(&d) * trs_rotation(&o.trs)), s), o.trs.location.as_dvec3() + d.location.as_dvec3())
}

/// Shape-key values after animation and drivers.
pub use xen_core::ShapeValues as ShapeState;

/// Copies of the datablocks that animation or drivers changed, over the untouched document.
#[derive(Clone, Default)]
struct Over { objects: Fast<Id<Object>, Object>, materials: Fast<Id<Material>, Material>, lights: Fast<Id<Light>, Light>, cameras: Fast<Id<Camera>, Camera>, worlds: Fast<Id<World>, World>, armatures: Fast<Id<Armature>, Armature>, curves: Fast<Id<Curve>, Curve>, groups: Fast<Id<NodeGroup>, NodeGroup>, blocks: Fast<Id<xen_core::Block>, xen_core::Block>, collections: Fast<Id<Collection>, Collection>, scene: Option<Scene>, shapes: Fast<Id<Arc<Mesh>>, ShapeState> }

pub struct Evaluator<'a> {
    base: &'a Document, over: Over, frame: f32, lenient: bool,
    world_override: Option<&'a dyn Fn(Id<Object>) -> Mat4>, geometry: Option<&'a dyn Geometry>,
    /// Off for `solve_pose`, whose document is already animated.
    animate: bool,
    /// Applies every action, also to datablocks changed by hand since.
    fresh: bool,
    plans: Arc<crate::islands::Plans>, ready: HashSet<DataRef, Hash>, drivers: Vec<DriverEntry<'a>>, by_prop: Fast<(Option<DataRef>, Vec<Tok>), Vec<usize>>, by_place: Fast<(Id<Object>, Place), Vec<usize>>,
    world: Fast<Id<Object>, DMat4>, poses: Fast<Id<Object>, PoseState>, stack: Vec<Node>,
    pub report: Report,
    /// Constraint settings that Blender fills in at the first evaluation.
    learned: Vec<Learned>,
}
pub(crate) struct Learned { object: Id<Object>, bone: Option<String>, name: String, key: &'static str, value: PropValue }

/// What one evaluator found out, for another to take over.
struct Found<'a> { over: Over, ready: HashSet<DataRef, Hash>, drivers: Vec<DriverEntry<'a>>, by_prop: Fast<(Option<DataRef>, Vec<Tok>), Vec<usize>>, by_place: Fast<(Id<Object>, Place), Vec<usize>>, world: Fast<Id<Object>, DMat4>, poses: Fast<Id<Object>, PoseState>, report: Report, learned: Vec<Learned> }

impl<'a> Evaluator<'a> {
    pub(crate) fn learn(&mut self, own: &constraint::Owner, c: &Constraint, key: &'static str, value: PropValue) {
        let bone = own.bone.and_then(|i| Some(self.poses.get(&own.object)?.arm.bones[i].name.clone())); self.learned.push(Learned { object: own.object, bone, name: c.name.clone(), key, value });
    }
    pub fn new(doc: &'a Document, frame: f32) -> Self { Self { base: doc, over: Over::default(), frame, lenient: false, world_override: None, geometry: None, animate: true, fresh: false, plans: Arc::default(), ready: HashSet::default(), drivers: vec![], by_prop: Fast::default(), by_place: Fast::default(), world: Fast::default(), poses: Fast::default(), stack: vec![], report: Report::default(), learned: vec![] } }
    /// Go on after a cycle or a broken driver, as Blender does, and note it in `report`; otherwise these are errors.
    pub fn lenient(mut self, on: bool) -> Self { self.lenient = on; self }
    pub fn with_geometry(mut self, g: &'a dyn Geometry) -> Self { self.geometry = Some(g); self }
    /// Only constraints and IK, on the values as they stand.
    pub fn without_animation(mut self) -> Self { self.animate = false; self }
    pub fn fresh(mut self, on: bool) -> Self { self.fresh = on; self }
    /// Shares what does not change from frame to frame with other evaluators of the same document.
    pub fn sharing(mut self, p: &Arc<crate::islands::Plans>) -> Self { self.plans = p.clone(); self }
    pub fn base(&self) -> &'a Document { self.base }
    pub fn frame(&self) -> f32 { self.frame }
    pub(crate) fn geometry(&self) -> Option<&'a dyn Geometry> { self.geometry }

    /// The object as animation and drivers have left it so far.
    pub fn object(&self, id: Id<Object>) -> Result<&Object> { self.over.objects.get(&id).or_else(|| self.base.objects.get(id)).ok_or_else(|| XenError::not_found(format!("object {id:?} (it was deleted)"))) }
    pub fn curve(&self, id: Id<Curve>) -> Option<&Curve> { self.over.curves.get(&id).or_else(|| self.base.curves.get(id)) }
    pub fn armature(&self, id: Id<Armature>) -> Option<&Armature> { self.over.armatures.get(&id).or_else(|| self.base.armatures.get(id)) }
    pub fn light(&self, id: Id<Light>) -> Option<&Light> { self.over.lights.get(&id).or_else(|| self.base.lights.get(id)) }
    pub fn camera(&self, id: Id<Camera>) -> Option<&Camera> { self.over.cameras.get(&id).or_else(|| self.base.cameras.get(id)) }
    /// Animated shape-key values; None: as stored in the mesh.
    pub fn shapes(&self, id: Id<Arc<Mesh>>) -> Option<&ShapeState> { self.over.shapes.get(&id) }
    fn name(&self, id: Id<Object>) -> String { self.object(id).map(|o| o.name.clone()).unwrap_or_else(|_| format!("{id:?}")) }
    /// An error, or in lenient mode a note.
    pub fn problem(&mut self, e: XenError) -> Result<()> { if self.lenient { let s = e.to_string(); if !self.report.problems.contains(&s) { self.report.problems.push(s); } Ok(()) } else { Err(e) } }

    fn block(&self, id: Option<DataRef>) -> Option<Block<'_>> {
        Some(match id {
            None => Block::Scene(self.over.scene.as_ref().unwrap_or(&self.base.scene)), Some(DataRef::Object(i)) => Block::Object(self.object(i).ok()?), Some(DataRef::Curve(i)) => Block::Curve(self.curve(i)?), Some(DataRef::Armature(i)) => Block::Armature(self.armature(i)?),
            Some(DataRef::Light(i)) => Block::Light(self.light(i)?), Some(DataRef::Camera(i)) => Block::Camera(self.camera(i)?), Some(DataRef::Material(i)) => Block::Material(self.over.materials.get(&i).or_else(|| self.base.materials.get(i))?),
            Some(DataRef::World(i)) => Block::World(self.over.worlds.get(&i).or_else(|| self.base.worlds.get(i))?), Some(DataRef::NodeGroup(i)) => Block::NodeGroup(self.over.groups.get(&i).or_else(|| self.base.node_groups.get(i))?), Some(DataRef::Collection(i)) => Block::Collection(self.over.collections.get(&i).or_else(|| self.base.collections.get(i))?),
            other => return path::block(self.base, other),
        })
    }
    fn write(&mut self, id: Option<DataRef>, t: &[Tok], v: f64) -> std::result::Result<(), String> {
        let gone = || "its datablock was deleted".to_string(); let v = PropValue::Float(v);
        macro_rules! cow { ($map:ident, $pool:ident, $i:expr, $kind:ident) => {{ if !self.over.$map.contains_key(&$i) { let x = self.base.$pool.get($i).ok_or_else(gone)?.clone(); self.over.$map.insert($i, x); } BlockMut::$kind(self.over.$map.get_mut(&$i).ok_or_else(gone)?) }} }
        let b = match id {
            None | Some(DataRef::Scene) => BlockMut::Scene(self.over.scene.get_or_insert_with(|| self.base.scene.clone())),
            Some(DataRef::Object(i)) => cow!(objects, objects, i, Object), Some(DataRef::Material(i)) => cow!(materials, materials, i, Material), Some(DataRef::Light(i)) => cow!(lights, lights, i, Light), Some(DataRef::Camera(i)) => cow!(cameras, cameras, i, Camera), Some(DataRef::World(i)) => cow!(worlds, worlds, i, World),
            Some(DataRef::Armature(i)) => cow!(armatures, armatures, i, Armature), Some(DataRef::Curve(i)) => cow!(curves, curves, i, Curve), Some(DataRef::NodeGroup(i)) => cow!(groups, node_groups, i, NodeGroup), Some(DataRef::Collection(i)) => cow!(collections, collections, i, Collection), Some(DataRef::Block(i)) => cow!(blocks, blocks, i, Block),
            // Shape keys: only the values are kept apart; copying every key's points each frame would be slow.
            Some(DataRef::Mesh(i)) => {
                let keys = self.base.meshes.get(i).ok_or_else(gone)?.shape_keys.as_ref().ok_or("the mesh has no shape keys")?; let t: Vec<&Tok> = t.iter().skip_while(|x| matches!(x, Tok::Attr(a) if a == "shape_keys")).collect();
                let s = self.over.shapes.entry(i).or_insert_with(|| ShapeState { values: keys.keys.iter().map(|k| k.value).collect(), eval_time: keys.eval_time }); let x = v.as_f64().unwrap_or(0.0) as f32;
                match t.as_slice() {
                    [Tok::Attr(a), Tok::Index(_)] if a == "eval_time" => s.eval_time = x,
                    [Tok::Attr(a), k, Tok::Attr(v), ..] if a == "key_blocks" && v == "value" => { let n = match k { Tok::Key(k) => keys.keys.iter().position(|x| x.name == *k), Tok::Index(i) => Some(*i), _ => None }; *n.and_then(|n| s.values.get_mut(n)).ok_or("no such shape key")? = x; }
                    _ => return Err("only key_blocks[...].value and eval_time of shape keys can be animated".into()),
                }
                return Ok(());
            }
            Some(DataRef::Image(_) | DataRef::Action(_)) => return Err("images and actions cannot be animated".into()),
        };
        path::write(b, t, &v)
    }

    /// Applies the action of a datablock and lists its drivers, once.
    pub fn ready(&mut self, r: DataRef) -> Result<()> {
        if !self.animate || !self.ready.insert(r) { return Ok(()); } let d = self.base;
        let anim = animation_of(d, r);
        let Some(anim) = anim else { return Ok(()) };
        if !self.fresh && d.held.frame == self.frame && d.held.owners.contains(&r) {} else if crate::nla::used(anim) {
            for (p, i, v) in crate::nla::evaluate(d, Some(r), anim, self.frame as f64) { let t = path::parse(p).map(|mut t| { t.push(Tok::Index(i as usize)); t }).map_err(|e| e.to_string()); self.animate_one(r, "the NLA tracks", p, &t, v); }
        } else if let Some(a) = anim.action.and_then(|a| d.actions.get(a)) {
            let plan = self.plans.action(a, &anim.action_slot); for e in &plan.errors { self.problem(e.again())?; }
            for c in &plan.other { self.animate_one(r, &a.name, &a.curves[c.curve].data_path, &c.path, fcurve::eval_fcurve_at(&a.curves[c.curve], self.frame as f64)); }
            if !plan.bones.is_empty() && let DataRef::Object(o) = r {
                if let std::collections::hash_map::Entry::Vacant(e) = self.over.objects.entry(o) { e.insert(d.objects.get(o).ok_or_else(|| XenError::not_found("the animated object (it was deleted)"))?.clone()); }
                if let Some(x) = self.over.objects.get_mut(&o) { let f = self.frame as f64; let at = |c: usize| fcurve::eval_fcurve_at(&a.curves[c], f); crate::islands::apply(&plan.bones, d, x, &at, &mut |c, m| { let c = &a.curves[c]; self.report.problems.push(format!("action '{}', channel '{}'[{}]: {m}", a.name, c.data_path, c.array_index)); }); }
            } else { for b in &plan.bones { for c in &b.channels { let c = &a.curves[c.0]; self.report.problems.push(format!("action '{}', channel '{}'[{}]: only objects have a pose", a.name, c.data_path, c.array_index)); } } }
        }
        for dr in &anim.drivers {
            if dr.mute { continue; }
            let t = match path::parse(&dr.data_path) { Ok(t) => t, Err(e) => { self.problem(e)?; continue; } }; let i = self.drivers.len();
            let place = match (r, t.as_slice()) {
                (DataRef::Object(o), [Tok::Attr(a), ..]) if a == "constraints" => Some((o, Place::Constraints)),
                (DataRef::Object(o), [Tok::Attr(a), ..]) if a.contains("location") || a.contains("rotation") || a.contains("scale") => Some((o, Place::Basis)),
                (DataRef::Object(o), [Tok::Attr(_), Tok::Attr(_), Tok::Key(b), Tok::Attr(a), ..]) => Some((o, if a == "constraints" { Place::BoneConstraints(b.clone()) } else { Place::BoneBasis(b.clone()) })),
                _ => None,
            };
            if let Some(p) = place { self.by_place.entry(p).or_default().push(i); }
            self.by_prop.entry((Some(r), t.clone())).or_default().push(i); self.drivers.push(DriverEntry { owner: Some(r), path: t, driver: dr, done: false });
        }
        Ok(())
    }
    /// Channels of things this datablock does not have are common in shared actions: note them, go on.
    fn animate_one(&mut self, r: DataRef, of: &str, path: &str, t: &std::result::Result<Vec<Tok>, String>, v: f64) {
        let index = match t { Ok(t) => match t.last() { Some(Tok::Index(i)) => *i, _ => 0 }, Err(_) => 0 }; let done = match t { Ok(t) => self.write(Some(r), t, v), Err(e) => Err(e.clone()) };
        if let Err(m) = done { let s = format!("action '{of}', channel '{path}'[{index}]: {m}"); self.report.problems.push(s); }
    }
    fn run_place(&mut self, o: Id<Object>, p: Place) -> Result<()> { if self.by_place.is_empty() { return Ok(()); } if let Some(v) = self.by_place.remove(&(o, p.clone())) { for &i in &v { self.run_driver(i)?; } self.by_place.insert((o, p), v); } Ok(()) }
    /// Runs every driver of a datablock.
    pub fn settle(&mut self, r: DataRef) -> Result<()> { self.ready(r)?; for i in 0..self.drivers.len() { if self.drivers[i].owner == Some(r) { self.run_driver(i)?; } } Ok(()) }
    fn describe(&self, n: Node) -> String {
        match n {
            Node::World(o) => format!("object '{}'", self.name(o)),
            Node::Bone(o, i) => format!("bone '{}' of '{}'", self.poses.get(&o).map(|p| p.arm.bones[i].name.as_str()).unwrap_or("?"), self.name(o)),
            Node::Driver(i) => { let d = &self.drivers[i]; let owner = match d.owner { Some(DataRef::Object(o)) => format!(" of '{}'", self.name(o)), _ => String::new() }; format!("driver on {}{owner}", d.driver.data_path) }
        }
    }
    /// Enters a node; false when it is already being computed: a cycle.
    fn enter(&mut self, n: Node) -> Result<bool> {
        if let Some(i) = self.stack.iter().position(|x| *x == n) {
            let mut v: Vec<String> = self.stack[i..].iter().map(|x| self.describe(*x)).collect(); v.push(self.describe(n)); let s = v.join(" needs ");
            if self.lenient { if !self.report.cycles.contains(&s) { self.report.cycles.push(s); } return Ok(false); }
            return Err(XenError::invalid(format!("dependency cycle: {s}. Break it by moving one of these to a helper bone or object that does not depend on the others")));
        }
        self.stack.push(n); Ok(true)
    }

    fn run_driver(&mut self, i: usize) -> Result<()> {
        if self.drivers[i].done { return Ok(()); } if !self.enter(Node::Driver(i))? { return Ok(()); }
        let (owner, driver) = (self.drivers[i].owner, self.drivers[i].driver); let r = eval_driver(self, driver); self.stack.pop(); self.drivers[i].done = true;
        let mut t = self.drivers[i].path.clone(); t.push(Tok::Index(driver.array_index as usize));
        let r: std::result::Result<(), (String, bool)> = r.map_err(|e| (e.to_string(), matches!(e, XenError::Unsupported(_)))).and_then(|v| self.write(owner, &t, v).map_err(|m| (m, false)));
        if let Err((m, un)) = r {
            // A cycle already says everything.
            if m.contains("dependency cycle") { return Err(XenError::Invalid(m)); }
            let s = format!("driver on '{}'[{}]: {m}", driver.data_path, driver.array_index); self.problem(if un { XenError::Unsupported(s.replace("not supported by Xen3D: ", "")) } else { XenError::Invalid(s) })?;
        }
        Ok(())
    }

    /// A property's value for a driver, after the drivers that set it.
    pub fn property(&mut self, id: Option<DataRef>, p: &str) -> Result<f64> {
        let t = path::parse(p)?; let (mut id, mut t) = (id, t.as_slice()); let fail = |m: String| XenError::not_found(format!("driver variable path '{p}': {m}"));
        if let (Some(DataRef::Object(i)), [Tok::Attr(a), rest @ ..]) = (id, t) && a == "data" { id = Some(path::data_ref(self.object(i)?).ok_or_else(|| fail("the object has no data".into()))?); t = rest; }
        if let Some(r) = id { self.ready(r)?; }
        if let (Some(DataRef::Object(o)), Some(v)) = (id, computed(t)) { return self.computed(o, v).map_err(|e| if matches!(e, XenError::NotFound(_)) { fail(e.to_string()) } else { e }); }
        if id.is_none() && matches!(t, [Tok::Attr(a)] if a == "frame_current" || a == "frame_current_final" || a == "frame_float") { return Ok(self.frame as f64); }
        let whole = match t { [a @ .., Tok::Index(_)] if !a.is_empty() => a, _ => t }; let at = match t.last() { Some(Tok::Index(i)) => *i as u32, _ => 0 };
        if !self.by_prop.is_empty() && let Some(v) = self.by_prop.get(&(id, whole.to_vec())).cloned() { for i in v { if self.drivers[i].driver.array_index == at { self.run_driver(i)?; } } }
        if let (Some(DataRef::Mesh(m)), [Tok::Attr(a), k, Tok::Attr(v)]) = (id, t) && a == "key_blocks" && v == "value" && let Some(s) = self.over.shapes.get(&m) {
            let keys = &self.base.meshes.get(m).and_then(|m| m.shape_keys.as_ref()).ok_or_else(|| fail("the mesh has no shape keys".into()))?.keys; let n = match k { Tok::Key(k) => keys.iter().position(|x| x.name == *k), Tok::Index(i) => Some(*i), _ => None };
            if let Some(v) = n.and_then(|n| s.values.get(n)) { return Ok(*v as f64); }
        }
        let b = self.block(id).ok_or_else(|| fail("its datablock was deleted".into()))?; let v = path::read(b, t).map_err(fail)?;
        v.as_f64().ok_or_else(|| XenError::invalid(format!("driver variable path '{p}' is not a single number; add an index such as [0]")))
    }
    fn computed(&mut self, o: Id<Object>, v: Computed) -> Result<f64> {
        Ok(match v {
            Computed::World(r, c) => self.world(o)?.col(c)[r],
            Computed::Bone(b, what, i, j) => { let k = self.bone_index(o, &b)?; let m = self.bone(o, k)?; let l = self.poses[&o].arm.bones[k].length; match what { "matrix" => m.col(j)[i], "head" => loc(&m)[i], _ => (loc(&m) + m.y_axis.truncate() * l)[i] } }
        })
    }

    /// `Object.matrix_world`.
    pub fn world(&mut self, id: Id<Object>) -> Result<DMat4> {
        if let Some(f) = self.world_override { return Ok(f(id).as_dmat4()); }
        if let Some(m) = self.world.get(&id) { return Ok(*m); }
        if !self.enter(Node::World(id))? { return Ok(object_basis(self.object(id)?)); }
        let r = self.world_now(id); self.stack.pop(); let m = r?; self.world.insert(id, m); Ok(m)
    }
    fn world_now(&mut self, id: Id<Object>) -> Result<DMat4> {
        self.ready(DataRef::Object(id))?; self.run_place(id, Place::Basis)?; if let Some(m) = self.base.sims.place(id, self.frame) { return Ok(m.as_dmat4()); }
        let parent = self.parent_matrix(id)?; let mut m = parent.unwrap_or(DMat4::IDENTITY) * object_basis(self.object(id)?);
        if !self.object(id)?.constraints.is_empty() {
            self.run_place(id, Place::Constraints)?; let o = self.object(id)?; let (cons, mode, name) = (o.constraints.clone(), o.trs.mode, o.name.clone());
            let own = constraint::Owner { object: id, bone: None, mode, name, spaces: Spaces::Object { local: self.local_frame(id, parent)? }, rest_head: None };
            m = constraint::apply(self, &own, m, &cons)?;
        }
        Ok(m)
    }
    /// The parent's matrix with the parent inverse; None without a parent.
    pub(crate) fn parent_matrix(&mut self, id: Id<Object>) -> Result<Option<DMat4>> {
        let o = self.object(id)?; let Some(p) = o.parent else { return Ok(None) }; let inv = o.parent_inverse.as_dmat4(); let bone = o.parent_bone.clone(); let name = o.name.clone();
        let kind = o.props.str("parent_type"); let hang = kind.starts_with("VERTEX").then(|| (kind == "VERTEX_3", match o.props.get("parent_vertices") { Some(PropValue::Floats(v)) => std::array::from_fn::<_, 3, _>(|k| v.get(k).copied().unwrap_or(0.0).max(0.0) as u32), _ => [0; 3] }));
        if !self.base.objects.contains(p) { return Err(XenError::not_found(format!("the parent of object '{name}' (it was deleted; clear the parent)"))); }
        let along = self.object(id)?.props.get("parent_bone_head_tail_factor").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let mut m = self.world(p)?;
        if let Some((three, at)) = hang {
            let Some(g) = self.geometry() else { return Err(XenError::invalid("vertex parents need evaluated meshes: use xen_eval, not xen_anim alone")) }; let mut v = [None; 3]; for (k, v) in v.iter_mut().enumerate().take(if three { 3 } else { 1 }) { *v = g.vertex(self, p, at[k])?; }
            if !three { return Ok(Some(DMat4::from_translation(m.transform_point3(v[0].unwrap_or(DVec3::ZERO))) * inv)); }
            let [a, b, c] = v.map(|v| v.unwrap_or(DVec3::ZERO)); let n = (b - a).cross(c - a).normalize_or_zero(); let q = if n == DVec3::ZERO { DMat3::from_cols(DVec3::X, -DVec3::Z, DVec3::Y) } else { let x = (b - a).normalize(); DMat3::from_cols(x, n.cross(x), n) }; return Ok(Some(compose(m3(&m) * q, m.transform_point3((a + b + c) / 3.0)) * inv));
        }
        if let Some(b) = bone.filter(|b| !b.is_empty()) {
            match self.bone_index(p, &b) {
                Ok(i) => { let q = self.bone(p, i)?; let info = &self.poses[&p].arm.bones[i]; m *= if info.relative_parent { q * info.rest_inv } else { compose(m3(&q), loc(&q) + q.y_axis.truncate() * info.length * along) }; }
                Err(e) => self.problem(XenError::not_found(format!("object '{name}' is parented to a bone: {e}")))?,
            }
        }
        Ok(Some(m * inv))
    }
    /// What "Local Space" is relative to: the parent, or without one the object's own rotation.
    fn local_frame(&mut self, id: Id<Object>, parent: Option<DMat4>) -> Result<DMat4> { Ok(match parent { Some(p) => p, None => { let o = self.object(id)?; compose(rot_size(&m3(&object_basis(o))).0, DVec3::ZERO) } }) }

    fn pose_state(&mut self, o: Id<Object>) -> Result<Arc<ArmInfo>> {
        if let Some(p) = self.poses.get(&o) { return Ok(p.arm.clone()); }
        self.ready(DataRef::Object(o))?; let ob = self.object(o)?; let ObjectData::Armature(a) = ob.data else { return Err(XenError::invalid(format!("object '{}' is not an armature", ob.name))) };
        self.settle(DataRef::Armature(a))?; let shared = !self.over.armatures.contains_key(&a); let kept = if shared { self.plans.arm(a) } else { None }; let arm = self.armature(a).ok_or_else(|| XenError::not_found("the armature data (it was deleted)"))?;
        let info = if let Some(k) = kept { k } else {
        let mut index: Fast<String, usize> = Fast::with_capacity_and_hasher(arm.bones.len(), Hash::default()); let mut bones: Vec<BoneInfo> = Vec::with_capacity(arm.bones.len());
        for (i, b) in arm.bones.iter().enumerate() {
            let parent = match &b.parent { Some(p) => Some(*index.get(p).ok_or_else(|| XenError::invalid(format!("bone '{}' of armature '{}' comes before its parent '{p}', or the parent is missing; call sort_bones", b.name, arm.name)))?), None => None };
            bones.push(BoneInfo::new(b, parent.map(|p| (p, &bones[p])))); index.insert(b.name.clone(), i);
        }
        let made = Arc::new(ArmInfo { bones, index, rest_position: arm.rest_position, bendy: arm.bones.iter().any(|b| b.props.i32("bbone_segments") > 1) }); if shared { self.plans.keep_arm(a, &made); } made }; let arm = info; let ob = self.object(o)?;
        let (groups, group_of) = ik::groups(&arm, ob); let (chains, chain_of) = splineik::chains(&arm, ob, &group_of); let n = arm.bones.len();
        self.poses.insert(o, PoseState { arm: arm.clone(), done: vec![None; n], work: vec![None; n], group_of, groups, chain_of, chains }); Ok(arm)
    }
    pub(crate) fn arm_info(&mut self, o: Id<Object>) -> Result<Arc<ArmInfo>> { self.pose_state(o) }
    pub fn bone_index(&mut self, o: Id<Object>, bone: &str) -> Result<usize> {
        let a = self.pose_state(o)?; a.index.get(bone).copied().ok_or_else(|| { let near = schema::nearest(bone, a.bones.iter().map(|b| b.name.as_str())).map(|n| format!(" (did you mean '{n}'?)")).unwrap_or_default(); XenError::not_found(format!("bone '{bone}' in armature object '{}'{near}", self.name(o))) })
    }
    /// `PoseBone.matrix` of bone number `i`: armature space, after constraints and IK.
    pub fn bone(&mut self, o: Id<Object>, i: usize) -> Result<DMat4> {
        let arm = self.pose_state(o)?; let p = &self.poses[&o]; if let Some(m) = p.done[i] { return Ok(m); }
        if arm.rest_position { return Ok(arm.bones[i].rest); }
        let group = p.group_of[i]; let chain = p.chain_of[i].map(|c| p.chains[c].clone()); let key = chain.as_ref().map(|c| c.bones[0]).or(group.map(|g| p.groups[g].bones[0])).unwrap_or(i);
        if !self.enter(Node::Bone(o, key))? { return Ok(self.poses[&o].work[i].unwrap_or(arm.bones[i].rest)); }
        let r = match group { _ if chain.is_some() => match chain { Some(c) => self.solve_chain(o, &arm, &c).map(|v| if let Some(p) = self.poses.get_mut(&o) { for (b, m) in c.bones.iter().zip(v) { p.done[*b] = Some(m); } }), None => Ok(()) }, None => self.bone_before_ik(o, &arm, i).map(|m| if let Some(p) = self.poses.get_mut(&o) { p.done[i] = Some(m); }), Some(g) => self.solve_group(o, &arm, g) };
        self.stack.pop(); r?; Ok(self.poses[&o].done[i].unwrap_or(arm.bones[i].rest))
    }
    fn solve_group(&mut self, o: Id<Object>, arm: &Arc<ArmInfo>, g: usize) -> Result<()> {
        let group = self.poses[&o].groups[g].clone();
        for &b in &group.bones { let m = self.bone_before_ik(o, arm, b)?; if let Some(p) = self.poses.get_mut(&o) { p.work[b] = Some(m); } }
        let mut solved = HashSet::new();
        for tree in &group.trees {
            let now: Vec<DMat4> = tree.bones.iter().map(|&b| self.poses[&o].work[b].unwrap_or(arm.bones[b].rest)).collect();
            let above = match arm.bones[tree.bones[0]].parent { Some(q) => Some(match self.poses[&o].work[q] { Some(m) => m, None => self.bone(o, q)? }), None => None };
            let new = ik::solve(self, o, arm, tree, &now, above)?;
            if let Some(p) = self.poses.get_mut(&o) {
                let old: HashMap<usize, DMat4> = group.bones.iter().filter_map(|&b| Some((b, p.work[b]?))).collect(); for (k, &b) in tree.bones.iter().enumerate() { p.work[b] = Some(new[k]); }
                // Bones still to be solved follow their parent. Those of an earlier chain stay, as in Blender, even where that parts
                // them from a shared bone which this chain moved.
                solved.extend(tree.bones.iter().copied());
                for &b in &group.bones { if !solved.contains(&b) && let Some(q) = arm.bones[b].parent && let (Some(a), Some(n), Some(m)) = (old.get(&q), p.work[q], old.get(&b)) { p.work[b] = Some(n * a.inverse() * *m); } }
            }
        }
        if let Some(p) = self.poses.get_mut(&o) { for &b in &group.bones { p.done[b] = p.work[b]; } } Ok(())
    }
    fn parent_pose(&mut self, o: Id<Object>, arm: &ArmInfo, i: usize) -> Result<Option<(usize, DMat4)>> {
        let Some(q) = arm.bones[i].parent else { return Ok(None) }; let p = &self.poses[&o];
        // Inside one IK group the parent's pose before IK counts.
        if p.done[i].is_none() && p.group_of[q].is_some() && p.group_of[q] == p.group_of[i] && let Some(m) = p.work[q] { return Ok(Some((q, m))); }
        Ok(Some((q, self.bone(o, q)?)))
    }
    fn bone_before_ik(&mut self, o: Id<Object>, arm: &Arc<ArmInfo>, i: usize) -> Result<DMat4> { let parent = self.parent_pose(o, arm, i)?; self.bone_before_ik_on(o, arm, i, parent) }
    /// The same on a given parent and its pose.
    pub(crate) fn bone_before_ik_on(&mut self, o: Id<Object>, arm: &Arc<ArmInfo>, i: usize, parent: Option<(usize, DMat4)>) -> Result<DMat4> {
        let info = &arm.bones[i]; let frame = ParentFrame::new(info, parent.as_ref().map(|(q, m)| (&arm.bones[*q], m)));
        self.run_place(o, Place::BoneBasis(info.name.clone()))?;
        let pb = path::pose_bone(self.object(o)?, &info.name); let mut local = trs_matrix(&pb.trs); if info.connected { local.w_axis = DVec3::ZERO.extend(1.0); }
        let m = frame.to_pose(&local); if !pb.constraints.iter().any(|c| c.kind != "IK" && c.kind != "SPLINE_IK") { return Ok(m); }
        self.run_place(o, Place::BoneConstraints(info.name.clone()))?;
        let pb = path::pose_bone(self.object(o)?, &info.name); let (cons, mode) = (pb.constraints.clone(), pb.trs.mode); let world = self.world(o)?;
        let own = constraint::Owner { object: o, bone: Some(i), mode, name: format!("bone '{}'", info.name), spaces: Spaces::Bone { world, rest: info.rest, frame }, rest_head: Some(world.transform_point3(loc(&info.rest))) };
        let mut r = world.inverse() * constraint::apply(self, &own, world * m, &cons)?;
        // A connected bone stays on its parent's tail whatever its constraints say.
        if info.connected { r.w_axis = m.w_axis; } Ok(r)
    }
    /// Runs the drivers of a bone's constraints and gives the constraints as they are then.
    pub(crate) fn bone_constraints(&mut self, o: Id<Object>, name: &str) -> Result<Shared<Vec<Constraint>>> { self.run_place(o, Place::BoneBasis(name.into()))?; self.run_place(o, Place::BoneConstraints(name.into()))?; Ok(path::pose_bone(self.object(o)?, name).constraints.clone()) }

    /// The spaces of a constraint or driver target.
    pub(crate) fn target_spaces(&mut self, o: Id<Object>, bone: Option<usize>) -> Result<Spaces> {
        match bone {
            None => { let p = if self.world_override.is_some() { None } else { self.parent_matrix(o)? }; Ok(Spaces::Object { local: self.local_frame(o, p)? }) }
            Some(i) => { let arm = self.pose_state(o)?; let info = &arm.bones[i]; let parent = match info.parent { Some(q) => Some((q, self.bone(o, q)?)), None => None }; Ok(Spaces::Bone { world: self.world(o)?, rest: info.rest, frame: ParentFrame::new(info, parent.as_ref().map(|(q, m)| (&arm.bones[*q], m))) }) }
        }
    }
    pub(crate) fn rotation_mode(&self, o: Id<Object>, bone: Option<&str>) -> RotationMode { self.object(o).map(|x| bone.map(|b| path::pose_bone(x, b).trs.mode).unwrap_or(x.trs.mode)).unwrap_or(RotationMode::Xyz) }

    /// `Object.matrix_basis` at this frame.
    pub fn basis(&mut self, o: Id<Object>) -> Result<DMat4> { self.ready(DataRef::Object(o))?; self.run_place(o, Place::Basis)?; Ok(object_basis(self.object(o)?)) }
    /// `PoseBone.matrix_basis` of bone number `i`.
    pub fn bone_basis(&mut self, o: Id<Object>, i: usize) -> Result<DMat4> { let arm = self.pose_state(o)?; let n = &arm.bones[i].name; self.run_place(o, Place::BoneBasis(n.clone()))?; Ok(trs_matrix(&path::pose_bone(self.object(o)?, n).trs)) }
    /// The basis that would give bone number `i` its pose without constraints and IK.
    pub fn bone_local(&mut self, o: Id<Object>, i: usize) -> Result<DMat4> { let arm = self.pose_state(o)?; let info = &arm.bones[i]; let up = match info.parent { Some(q) => Some((q, self.bone(o, q)?)), None => None }; let m = self.bone(o, i)?; Ok(ParentFrame::new(info, up.as_ref().map(|(q, m)| (&arm.bones[*q], m))).to_local(&m)) }

    /// The whole pose of an armature object.
    pub fn pose(&mut self, o: Id<Object>) -> Result<Pose> { let arm = self.pose_state(o)?; let mut p = Pose { bones: IndexMap::with_capacity(arm.bones.len()), bends: HashMap::new() }; for (i, b) in arm.bones.iter().enumerate() { let m = self.bone(o, i)?; p.bones.insert(b.name.clone(), m.as_mat4()); }
        if !arm.rest_position && arm.bendy { for b in &arm.bones { if let Some(x) = self.bend(o, &b.name)? { p.bends.insert(b.name.clone(), x); } } } Ok(p) }
    /// How a bone of several segments bends now; None for others.
    pub fn bend(&mut self, o: Id<Object>, name: &str) -> Result<Option<bbone::Bend>> {
        let info = self.pose_state(o)?; let ObjectData::Armature(a) = self.object(o)?.data else { return Ok(None) }; let Some(arm) = self.armature(a) else { return Ok(None) }; let need = bbone::neighbours(arm, name); if need.is_empty() { return Ok(None); }
        let mut m = HashMap::new(); for n in need { if let Some(&i) = info.index.get(&n) { m.insert(n, self.bone(o, i)?); } } let Some(arm) = self.armature(a) else { return Ok(None) }; Ok(bbone::bend(arm, self.object(o).ok(), name, &|n| m.get(n).copied()))
    }

    fn take(&mut self, e: Found<'a>) {
        macro_rules! all { ($($m:ident)*) => { $(self.over.$m.extend(e.over.$m);)* } } all!(objects materials lights cameras worlds armatures curves groups blocks collections shapes); if e.over.scene.is_some() { self.over.scene = e.over.scene; }
        let n = self.drivers.len(); self.drivers.extend(e.drivers); for (k, v) in e.by_prop { self.by_prop.entry(k).or_default().extend(v.into_iter().map(|i| i + n)); } for (k, v) in e.by_place { self.by_place.entry(k).or_default().extend(v.into_iter().map(|i| i + n)); }
        self.ready.extend(e.ready); self.world.extend(e.world); self.poses.extend(e.poses); self.learned.extend(e.learned);
        for (a, b) in [(&mut self.report.cycles, e.report.cycles), (&mut self.report.problems, e.report.problems)] { for s in b { if !a.contains(&s) { a.push(s); } } }
    }
    /// `settle_all` and every object's matrix, and the poses. Rigs that do not depend on each other are solved at the same time.
    pub fn solve_all(&mut self) -> Result<HashMap<Id<Object>, Arc<Pose>>> {
        let d = self.base; let one = |e: &mut Self, ids: &[Id<Object>]| -> Result<Vec<(Id<Object>, Arc<Pose>)>> { let mut out = vec![]; for &i in ids { e.world(i)?; if matches!(d.objects.get(i).map(|o| o.data), Some(ObjectData::Armature(_))) { out.push((i, Arc::new(e.pose(i)?))); } } Ok(out) };
        let groups = if self.world_override.is_none() && self.world.is_empty() && self.poses.is_empty() && self.ready.is_empty() { crate::islands::groups(d) } else { vec![] };
        if groups.len() < 2 { self.settle_all()?; return Ok(one(self, &d.objects.ids())?.into_iter().collect()); }
        let (frame, lenient, geometry, animate, fresh, plans) = (self.frame, self.lenient, self.geometry, self.animate, self.fresh, &self.plans);
        let made: Vec<Result<(Found, Vec<(Id<Object>, Arc<Pose>)>)>> = groups.par_iter().map(|g| { let mut e = Self::new(d, frame).lenient(lenient).sharing(plans); (e.geometry, e.animate, e.fresh) = (geometry, animate, fresh); for &i in g { e.ready(DataRef::Object(i))?; } e.run_drivers()?; let p = one(&mut e, g)?; let Self { over, ready, drivers, by_prop, by_place, world, poses, report, learned, .. } = e; Ok((Found { over, ready, drivers, by_prop, by_place, world, poses, report, learned }, p)) }).collect();
        let mut out = HashMap::with_capacity(d.objects.len()); for m in made { let (e, p) = m?; self.take(e); out.extend(p); } self.settle_all()?; Ok(out)
    }
    fn run_drivers(&mut self) -> Result<()> { let mut i = 0; while i < self.drivers.len() { self.run_driver(i)?; i += 1; } Ok(()) }
    /// Runs all animation and drivers. After it, `into_document` holds every final property value.
    pub fn settle_all(&mut self) -> Result<()> {
        let d = self.base;
        for r in everything(d) { self.ready(r)?; }
        self.run_drivers()
    }
    /// The document with animated and driven values written in. Shape-key values stay in `shapes`.
    pub fn document(&self) -> Document { self.with(self.over.clone()) }
    pub fn into_document(mut self) -> Document { let o = std::mem::take(&mut self.over); self.with(o) }
    fn with(&self, o: Over) -> Document {
        let mut d = self.base.clone();
        macro_rules! put { ($($m:ident $p:ident),*) => { $(for (i, x) in o.$m { if let Some(y) = d.$p.get_mut(i) { *y = x; } })* } }
        put!(objects objects, materials materials, lights lights, cameras cameras, worlds worlds, armatures armatures, curves curves, groups node_groups, collections collections, blocks blocks);
        if let Some(s) = o.scene { d.scene = s; } d.scene.frame = self.frame; d.animated_shapes.extend(o.shapes); d
    }
}

enum Computed { World(usize, usize), Bone(String, &'static str, usize, usize) }
/// Properties that are results, not stored values.
fn computed(t: &[Tok]) -> Option<Computed> {
    match t {
        [Tok::Attr(a), Tok::Index(r), Tok::Index(c)] if a == "matrix_world" && *r < 4 && *c < 4 => Some(Computed::World(*r, *c)),
        [Tok::Attr(p), Tok::Attr(b), Tok::Key(n), Tok::Attr(a), Tok::Index(r), Tok::Index(c)] if p == "pose" && b == "bones" && a == "matrix" && *r < 4 && *c < 4 => Some(Computed::Bone(n.clone(), "matrix", *r, *c)),
        [Tok::Attr(p), Tok::Attr(b), Tok::Key(n), Tok::Attr(a), Tok::Index(i)] if p == "pose" && b == "bones" && (a == "head" || a == "tail") && *i < 3 => Some(Computed::Bone(n.clone(), if a == "head" { "head" } else { "tail" }, *i, 0)),
        _ => None,
    }
}

/// What decides the values the action and NLA tracks of a datablock give at a frame. None: it has neither.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimNote { data: AnimData, stamps: Vec<Option<u64>> }
pub fn anim_note(d: &Document, r: DataRef) -> Option<AnimNote> {
    let a = animation_of(d, r)?; if a.action.is_none() && a.nla.is_empty() { return None; }
    fn strips(d: &Document, l: &[NlaStrip], o: &mut Vec<Option<u64>>) { for s in l { o.push(s.action.and_then(|a| d.actions.item_stamp(a))); strips(d, &s.strips, o); } }
    let mut stamps = vec![a.action.and_then(|a| d.actions.item_stamp(a))]; for t in &a.nla { strips(d, &t.strips, &mut stamps); }
    Some(AnimNote { data: AnimData { action: a.action, action_slot: a.action_slot.clone(), drivers: vec![], nla: a.nla.clone(), use_nla: a.use_nla, influence: a.influence, blend: a.blend.clone(), hold: a.hold.clone() }, stamps })
}
/// Every datablock that can be animated.
pub fn everything(d: &Document) -> Vec<DataRef> { d.objects.iter().map(|x| DataRef::Object(x.0)).chain(d.meshes.iter().map(|x| DataRef::Mesh(x.0))).chain(d.materials.iter().map(|x| DataRef::Material(x.0))).chain(d.lights.iter().map(|x| DataRef::Light(x.0))).chain(d.cameras.iter().map(|x| DataRef::Camera(x.0))).chain(d.worlds.iter().map(|x| DataRef::World(x.0))).chain(d.armatures.iter().map(|x| DataRef::Armature(x.0))).chain(d.curves.iter().map(|x| DataRef::Curve(x.0))).chain(d.node_groups.iter().map(|x| DataRef::NodeGroup(x.0))).chain(d.blocks.iter().map(|x| DataRef::Block(x.0))).chain([DataRef::Scene]).collect() }
fn animation_of(d: &Document, r: DataRef) -> Option<&AnimData> {
    match r {
        DataRef::Object(i) => d.objects.get(i).map(|x| &x.anim), DataRef::Mesh(i) => d.meshes.get(i).and_then(|m| m.shape_keys.as_ref()).map(|x| &x.anim), DataRef::Material(i) => d.materials.get(i).map(|x| &x.anim), DataRef::Light(i) => d.lights.get(i).map(|x| &x.anim),
        DataRef::Camera(i) => d.cameras.get(i).map(|x| &x.anim), DataRef::World(i) => d.worlds.get(i).map(|x| &x.anim), DataRef::Armature(i) => d.armatures.get(i).map(|x| &x.anim), DataRef::Curve(i) => d.curves.get(i).map(|x| &x.anim), DataRef::NodeGroup(i) => d.node_groups.get(i).map(|x| &x.anim), DataRef::Block(i) => d.blocks.get(i).map(|x| &x.anim), DataRef::Scene => Some(&d.scene.anim), _ => None,
    }
}
pub fn has_drivers(d: &Document) -> bool { everything(d).into_iter().any(|r| animation_of(d, r).is_some_and(|a| !a.drivers.is_empty())) }
/// Drivers whose expression only Python can work out, with the values of their variables: (datablock, number, variables).
pub fn python_drivers(ev: &mut Evaluator, own: &dyn Fn(&str) -> bool) -> Result<Vec<(DataRef, usize, Vec<(String, f64)>)>> {
    let d = ev.base; let mut todo: Vec<(DataRef, usize, &Driver)> = vec![]; let mut out = vec![];
    for r in everything(d) {
        for (i, x) in animation_of(d, r).iter().flat_map(|a| a.drivers.iter().enumerate()) { if x.kind == "SCRIPTED" && !x.mute && !crate::expr::Expr::parse(&x.expression).is_ok_and(|e| e.plain(&|n| n == "frame" || x.vars.iter().any(|v| v.name == n), own)) { todo.push((r, i, x)); } }
    }
    for (r, i, x) in todo { let mut v = Vec::with_capacity(x.vars.len()); for q in &x.vars { v.push((q.name.clone(), variable(ev, q).unwrap_or(0.0))); } out.push((r, i, v)); } Ok(out)
}
/// The value a driver gives its property, before the property's own type and range apply.
pub fn eval_driver(ev: &mut Evaluator, d: &Driver) -> Result<f64> {
    let mut vals: Vec<(&str, f64)> = Vec::with_capacity(d.vars.len());
    for v in &d.vars { let x = variable(ev, v).map_err(|e| match e { XenError::NotFound(m) => XenError::NotFound(format!("variable '{}': {m}", v.name)), XenError::Unsupported(m) => XenError::Unsupported(format!("variable '{}': {m}", v.name)), e => e })?; vals.push((&v.name, x)); }
    let it = vals.iter().map(|x| x.1);
    let x = match d.kind.as_str() {
        "AVERAGE" => if vals.is_empty() { 0.0 } else { it.sum::<f64>() / vals.len() as f64 }, "SUM" => it.sum(), "MIN" => it.reduce(f64::min).unwrap_or(0.0), "MAX" => it.reduce(f64::max).unwrap_or(0.0),
        "SCRIPTED" if d.given.is_some() => d.given.unwrap_or(0.0),
        // An expression that fails gives 0, as in Blender.
        "SCRIPTED" => { let f = ev.frame() as f64; match crate::expr::eval(&d.expression, &|n| vals.iter().find(|x| x.0 == n).map(|x| x.1).or((n == "frame").then_some(f))) { Ok(v) => v, Err(e) => { ev.problem(e)?; 0.0 } } }
        k => return Err(XenError::invalid(format!("unknown driver type '{k}'"))),
    };
    // Two keys on the line y = x are what a new driver has.
    if d.polynomial.is_empty() && d.modifiers.is_empty() && d.extrapolation == "LINEAR" && let [a, b] = &d.keys[..] && [a.frame, a.value] == [0.0; 2] && [b.frame, b.value] == [1.0; 2] && a.handle_right[0] == a.handle_right[1] && b.handle_left[0] == b.handle_left[1] && matches!(a.interpolation.as_str(), "BEZIER" | "LINEAR") { return Ok(x); }
    if !d.modifiers.is_empty() {
        let mut modifiers = d.modifiers.clone(); if !d.polynomial.is_empty() { let mut m = FModifier { kind: "GENERATOR".into(), mute: false, props: PropBag::new("types/FModifier_GENERATOR"), points: vec![] }; m.props.set_raw("coefficients", PropValue::Floats(d.polynomial.iter().map(|x| *x as f64).collect())); m.props.set_raw("poly_order", (d.polynomial.len() - 1) as i64); modifiers.insert(0, m); }
        return Ok(fcurve::eval_fcurve_at(&FCurve { keys: d.keys.clone(), extrapolation: d.extrapolation.clone(), modifiers, ..Default::default() }, x));
    }
    let x = if !d.polynomial.is_empty() { d.polynomial.iter().rev().fold(0.0, |a, c| a * x + *c as f64) } else { x };
    Ok(if d.keys.is_empty() { x } else { fcurve::eval_keys(&d.keys, x, d.extrapolation == "LINEAR") })
}
fn target_object(t: &DriverTarget) -> Result<Id<Object>> { match t.id { Some(DataRef::Object(i)) => Ok(i), _ => Err(XenError::not_found("its target object is not set")) } }
fn target_matrix(ev: &mut Evaluator, t: &DriverTarget, space: &str) -> Result<DMat4> {
    let o = target_object(t)?; ev.ready(DataRef::Object(o))?;
    if t.bone.is_empty() {
        return match space { "TRANSFORM_SPACE" => { ev.run_place(o, Place::Basis)?; Ok(object_basis(ev.object(o)?)) } "LOCAL_SPACE" => { let m = ev.world(o)?; Ok(ev.target_spaces(o, None)?.enter(&m, "LOCAL")) } _ => ev.world(o) };
    }
    let i = ev.bone_index(o, &t.bone)?;
    match space { "TRANSFORM_SPACE" => { ev.run_place(o, Place::BoneBasis(t.bone.clone()))?; let mut m = trs_matrix(&path::pose_bone(ev.object(o)?, &t.bone).trs); if ev.arm_info(o)?.bones[i].connected { m.w_axis = DVec3::ZERO.extend(1.0); } Ok(m) } "LOCAL_SPACE" => { let m = ev.world(o)? * ev.bone(o, i)?; Ok(ev.target_spaces(o, Some(i))?.enter(&m, "LOCAL")) } _ => Ok(ev.world(o)? * ev.bone(o, i)?) }
}
fn variable(ev: &mut Evaluator, v: &DriverVar) -> Result<f64> {
    let t = |i: usize| v.targets.get(i).ok_or_else(|| XenError::invalid(format!("driver variable '{}' needs {} target(s)", v.name, i + 1)));
    match v.kind.as_str() {
        "SINGLE_PROP" | "CONTEXT_PROP" => { let t = t(0)?; ev.property(t.id, &t.data_path) }
        "TRANSFORMS" => {
            let t = t(0)?; let m = target_matrix(ev, t, &t.transform_space)?; let (r, s) = (m3(&m), sizes(&m3(&m))); let k = t.transform_type.as_str();
            let auto = order_of(ev.rotation_mode(target_object(t)?, (!t.bone.is_empty()).then_some(t.bone.as_str()))); let ch = |i: usize| rot_channels(&r, auto, &t.rotation_mode, false)[i];
            Ok(match k { "LOC_X" => m.w_axis.x, "LOC_Y" => m.w_axis.y, "LOC_Z" => m.w_axis.z, "ROT_X" => ch(1), "ROT_Y" => ch(2), "ROT_Z" => ch(3), "ROT_W" => ch(0), "SCALE_X" => s.x, "SCALE_Y" => s.y, "SCALE_Z" => s.z, "SCALE_AVG" => r.determinant().abs().cbrt(), k => return Err(XenError::invalid(format!("unknown transform channel '{k}'"))) })
        }
        // Measured in Blender: the space setting does not count here, and bones are taken in armature space.
        "ROTATION_DIFF" => { let mut q = [xen_core::glam::DQuat::IDENTITY; 2]; for (i, q) in q.iter_mut().enumerate() { let t = t(i)?; let o = target_object(t)?; let m = if t.bone.is_empty() { ev.world(o)? } else { let k = ev.bone_index(o, &t.bone)?; ev.bone(o, k)? }; *q = quat(&m3(&m)); } Ok(2.0 * q[0].dot(q[1]).abs().min(1.0).acos()) }
        "LOC_DIFF" => {
            // Unlike elsewhere, a connected bone's own location counts here (measured).
            let mut at = |t: &DriverTarget| -> Result<DVec3> { let m = loc(&target_matrix(ev, t, &t.transform_space)?); if t.transform_space == "TRANSFORM_SPACE" && !t.bone.is_empty() { return Ok(path::pose_bone(ev.object(target_object(t)?)?, &t.bone).trs.location.as_dvec3()); } Ok(m) };
            let (a, b) = (at(t(0)?)?, at(t(1)?)?); Ok(a.distance(b))
        }
        k => Err(XenError::invalid(format!("unknown driver variable type '{k}'"))),
    }
}

/// The pose of an armature object as its properties stand, with constraints and IK. `world` gives the objects' matrices.
/// Animation and drivers are not run: `solve_pose_at` does that.
pub fn solve_pose(doc: &Document, armature: Id<Object>, world: &dyn Fn(Id<Object>) -> Mat4) -> Result<Pose> { let mut e = Evaluator::new(doc, doc.scene.frame).without_animation(); e.world_override = Some(world); e.pose(armature) }
/// The pose at a frame, with animation and drivers.
pub fn solve_pose_at(doc: &Document, armature: Id<Object>, frame: f32) -> Result<Pose> { Evaluator::new(doc, frame).pose(armature) }

/// Fills in what Blender settles at a constraint's first evaluation and keeps from then on: Stretch To's rest length and Limit
/// Distance's distance when they are 0, and Child Of's inverse after "Set Inverse". Call it once after such constraints were
/// added or reset; until then they follow the present distance. Returns how many settings were written.
pub fn resolve_pending(doc: &mut Document) -> Result<usize> {
    let learned = { let mut e = Evaluator::new(doc, doc.scene.frame).lenient(true); let ids = e.base.objects.ids(); for id in ids { e.world(id)?; if matches!(e.object(id)?.data, ObjectData::Armature(_)) { e.pose(id)?; } } e.learned }; let mut n = 0; let mut seen = HashSet::new();
    for l in learned {
        if !seen.insert((l.object, l.bone.clone(), l.name.clone(), l.key)) { continue; }
        let Some(o) = doc.objects.get_mut(l.object) else { continue }; let cons = match &l.bone { Some(b) => match o.pose.get_mut(b) { Some(p) => &mut p.constraints, None => continue }, None => &mut o.constraints };
        if let Some(c) = cons.iter_mut().find(|c| c.name == l.name) { c.props.set(l.key, l.value)?; if l.key == "inverse_matrix" { c.props.set("set_inverse_pending", false)?; } n += 1; }
    }
    Ok(n)
}

/// An IK pole angle, and how far the chain then moves from the reference pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoleAngle { /// Radians, for `constraint.pole_angle`.
    pub angle: f32, /// Largest distance in metres (armature space) of a chain bone's head or tail from the rest pose.
    pub drift: f32 }
/// The pole angle with which switching this IK constraint on leaves the rest pose where it is.
/// A drift above zero means the target is not at the chain's tip, or the pole lies in line with the chain.
pub fn solve_pole_angle(doc: &Document, armature: Id<Object>, bone: &str, constraint: &str) -> Result<PoleAngle> {
    // Only this constraint, at full strength, on an otherwise resting armature.
    let mut d = doc.clone(); let ob = d.objects.get_mut(armature).ok_or_else(|| XenError::not_found("the armature object"))?; let name = ob.name.clone();
    let near = |v: &[Constraint]| v.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ");
    let cons = &ob.pose.get(bone).ok_or_else(|| XenError::not_found(format!("pose bone '{bone}' with constraints in '{name}'")))?.constraints;
    let mut c = cons.iter().find(|c| c.name == constraint).ok_or_else(|| XenError::not_found(format!("constraint '{constraint}' on bone '{bone}'; it has: {}", near(cons))))?.clone();
    if c.kind != "IK" { return Err(XenError::invalid(format!("constraint '{constraint}' is {}, not IK", c.kind))); }
    if c.props.object("pole_target").is_none() { return Err(XenError::invalid(format!("IK constraint '{constraint}' has no pole target, so there is no angle to find"))); }
    c.mute = false; c.influence = 1.0; ob.pose.clear(); ob.anim = AnimData::default(); let count = c.props.i32("chain_count"); let tip = c.props.bool("use_tail");
    struct Try { /// How far the chain bends off its axis, how far it is from rest, and the turn about the axis that would undo that.
        bend: f64, drift: f64, turn: f64 }
    let mut set = |a: f64| -> Result<Try> {
        c.props.set("pole_angle", a)?; if let Some(o) = d.objects.get_mut(armature) { let mut p = path::new_pose_bone(); p.constraints.push(c.clone()); o.pose.insert(bone.into(), p); }
        let mut e = Evaluator::new(&d, doc.scene.frame).without_animation(); let arm = e.arm_info(armature)?; let mut i = e.bone_index(armature, bone)?;
        if !tip { i = arm.bones[i].parent.ok_or_else(|| XenError::invalid(format!("bone '{bone}' has no parent, and the IK does not use its tail")))?; }
        let (mut drift, mut worst, mut root) = (0f64, 0f64, i); let mut left = if count == 0 { usize::MAX } else { count as usize }; let mut k = Some(i); let end = loc(&arm.bones[i].rest) + arm.bones[i].rest.y_axis.truncate() * arm.bones[i].length;
        while let Some(b) = k { if left == 0 { break; } left -= 1; root = b; let (r, m) = (arm.bones[b].rest, e.bone(armature, b)?); let l = arm.bones[b].length; for t in [0.0, l] { drift = drift.max((loc(&r) + r.y_axis.truncate() * t).distance(loc(&m) + m.y_axis.truncate() * t)); } k = arm.bones[b].parent; }
        // The joint farthest from the line root-tip shows best how far the chain has turned about it.
        let start = loc(&arm.bones[root].rest); let axis = (end - start).normalize_or_zero(); let mut k = Some(i);
        let mut turn = 0.0; while let Some(b) = k { let (h, n) = (loc(&arm.bones[b].rest) - start, loc(&e.bone(armature, b)?) - start); let (h, n) = (h - axis * h.dot(axis), n - axis * n.dot(axis)); if h.length() > worst { worst = h.length(); turn = n.cross(h).dot(axis).atan2(n.dot(h)); } if b == root { break; } k = arm.bones[b].parent; }
        Ok(Try { bend: worst, drift, turn })
    };
    // The chain turns with the angle one to one, so a measured turn is the correction; a few rounds remove the solver's own error.
    let first = set(0.0)?; let (mut best, mut at) = (first.drift, 0.0);
    if first.bend < 1e-9 { return Err(XenError::invalid(format!("the chain of '{constraint}' is straight in the rest pose, so its pole angle is not defined; bend the middle joint slightly"))); }
    for s in [1.0, -1.0] {
        let (mut b, mut t) = (0.0, first.turn);
        for _ in 0..8 { b += s * t; let r = set(b)?; if r.drift < best { best = r.drift; at = b; } t = r.turn; if t.abs() < 1e-7 { break; } }
        if best < 1e-5 { break; }
    }
    let p = std::f64::consts::PI; Ok(PoleAngle { angle: ((at + p).rem_euclid(2.0 * p) - p) as f32, drift: best as f32 })
}
