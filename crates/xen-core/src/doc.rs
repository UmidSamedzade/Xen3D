use crate::{block::*, mesh::{AttrData, Mesh}, nodes::NodeTree, pool::*, schema, shared::Shared, value::*, Result, XenError};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

// Every struct reads with its defaults for fields a file lacks, so files from older builds keep opening.

pub type CustomProps = BTreeMap<String, PropValue>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum ObjectData { #[default] Empty, Mesh(Id<Arc<Mesh>>), Curve(Id<Curve>), Light(Id<Light>), Camera(Id<Camera>), Armature(Id<Armature>), /// Lattice, metaball, volume or point cloud: see its `kind`.
    Block(Id<Block>) }

/// One modifier; `props.schema` is "modifiers/<KIND>", e.g. "modifiers/BEVEL". Object pointers are PropValue::Ref.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifier { pub name: String, pub kind: String, pub show_viewport: bool, pub show_render: bool, pub props: PropBag, pub node_group: Option<Id<NodeGroup>>, /// Settings groups by the property that leads to them, e.g. "settings" and "collision_settings" of CLOTH.
    pub nested: BTreeMap<String, PropBag> }
impl Default for Modifier { fn default() -> Self { Self { show_viewport: true, show_render: true, name: Default::default(), kind: Default::default(), props: Default::default(), node_group: Default::default(), nested: Default::default() } } }
impl Modifier {
    pub fn new(name: &str, kind: &str) -> Result<Self> {
        let s = format!("modifiers/{kind}");
        if crate::schema::type_def(&s).is_none() { return Err(XenError::invalid(format!("unknown modifier type '{kind}'"))); }
        Ok(Self { name: name.into(), kind: kind.into(), show_viewport: true, show_render: true, props: PropBag::new(s), node_group: None, nested: crate::sim::groups_of(kind) })
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstraintTarget { pub object: Option<Id<Object>>, pub bone: String, pub weight: f32 }
impl Default for ConstraintTarget { fn default() -> Self { Self { weight: 1.0, object: Default::default(), bone: Default::default() } } }
/// `props.schema` is "constraints/<KIND>". `targets` serves the ARMATURE constraint; others use props "target" and "subtarget".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Constraint { pub name: String, pub kind: String, pub mute: bool, pub influence: f32, pub props: PropBag, pub targets: Vec<ConstraintTarget> }
impl Default for Constraint { fn default() -> Self { Self { influence: 1.0, name: Default::default(), kind: Default::default(), mute: Default::default(), props: Default::default(), targets: Default::default() } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RotationMode { Quaternion, AxisAngle, Xyz, Xzy, Yxz, Yzx, Zxy, Zyx }

/// Location, rotation, scale with Blender's Euler convention: "XYZ" applies X first.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trs { pub location: Vec3, pub mode: RotationMode, pub euler: Vec3, pub quat: Quat, pub axis_angle: [f32; 4], pub scale: Vec3 }
impl Default for Trs { fn default() -> Self { Self { location: Vec3::ZERO, mode: RotationMode::Xyz, euler: Vec3::ZERO, quat: Quat::IDENTITY, axis_angle: [0.0, 0.0, 1.0, 0.0], scale: Vec3::ONE } } }
impl RotationMode {
    /// glam's order multiplies left to right, so Blender's XYZ (X applied first) is Rz * Ry * Rx.
    pub fn euler_quat(self, e: Vec3) -> Quat {
        let (x, y, z) = (Quat::from_rotation_x(e.x), Quat::from_rotation_y(e.y), Quat::from_rotation_z(e.z));
        match self { Self::Xzy => y * z * x, Self::Yxz => z * x * y, Self::Yzx => x * z * y, Self::Zxy => y * x * z, Self::Zyx => x * y * z, _ => z * y * x }
    }
    pub fn quat_euler(self, q: Quat) -> Vec3 {
        let o = match self { Self::Xzy => EulerRot::YZX, Self::Yxz => EulerRot::ZXY, Self::Yzx => EulerRot::XZY, Self::Zxy => EulerRot::YXZ, Self::Zyx => EulerRot::XYZ, _ => EulerRot::ZYX };
        let (a, b, c) = q.to_euler(o);
        match self { Self::Xzy => Vec3::new(c, a, b), Self::Yxz => Vec3::new(b, c, a), Self::Yzx => Vec3::new(a, c, b), Self::Zxy => Vec3::new(b, a, c), Self::Zyx => Vec3::new(a, b, c), _ => Vec3::new(c, b, a) }
    }
}
impl Trs {
    pub fn rotation(&self) -> Quat {
        match self.mode {
            RotationMode::Quaternion => self.quat.normalize(),
            RotationMode::AxisAngle => Vec3::from_slice(&self.axis_angle[1..]).try_normalize().map(|a| Quat::from_axis_angle(a, self.axis_angle[0])).unwrap_or(Quat::IDENTITY),
            m => m.euler_quat(self.euler),
        }
    }
    pub fn matrix(&self) -> Mat4 { Mat4::from_scale_rotation_translation(self.scale, self.rotation(), self.location) }
    /// Writes all rotation forms, so changing the mode later keeps the pose. Shear is lost, as in Blender.
    pub fn set_matrix(&mut self, m: &Mat4) {
        let (s, q, t) = m.to_scale_rotation_translation(); self.location = t; self.scale = s; self.quat = q; self.euler = self.mode.quat_euler(q);
        let (a, r) = q.to_axis_angle(); self.axis_angle = [r, a.x, a.y, a.z];
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PoseBone { pub trs: Trs, pub constraints: Shared<Vec<Constraint>>, pub props: PropBag, pub custom: CustomProps }
/// As Blender makes them: at rest, turned by quaternions.
impl Default for PoseBone { fn default() -> Self { Self { trs: Trs { mode: RotationMode::Quaternion, ..Trs::default() }, constraints: Shared::default(), props: PropBag::new("types/PoseBone"), custom: CustomProps::new() } } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Object {
    pub name: String,
    pub data: ObjectData,
    pub parent: Option<Id<Object>>,
    /// Set: the parent is this bone of an armature object (attached at the bone's tail, as Blender).
    pub parent_bone: Option<String>,
    pub parent_inverse: Mat4,
    pub trs: Trs,
    pub delta: Trs,
    pub modifiers: Vec<Modifier>,
    pub constraints: Vec<Constraint>,
    /// By bone name, for armature objects.
    pub pose: Shared<BTreeMap<String, PoseBone>>,
    /// Object-linked slots override the mesh's: (slot, material).
    pub material_overrides: BTreeMap<u32, Option<Id<Material>>>,
    /// "types/Object": hide_render, hide_viewport, visible_camera, visible_diffuse, visible_glossy, visible_transmission, visible_shadow, is_holdout, is_shadow_catcher, color ...
    pub props: PropBag,
    /// Settings groups an object may have, by property: rigid_body, rigid_body_constraint, collision, field, soft_body.
    pub nested: BTreeMap<String, PropBag>,
    pub particles: Vec<ParticleSystem>,
    pub anim: AnimData,
    pub custom: CustomProps,
}
impl Default for Object { fn default() -> Self { Self::new("", ObjectData::Empty) } }
impl Object {
    pub fn new(name: &str, data: ObjectData) -> Self {
        Self { name: name.into(), data, parent: None, parent_bone: None, parent_inverse: Mat4::IDENTITY, trs: Trs::default(), delta: Trs::default(), modifiers: vec![], constraints: vec![], pose: Shared::default(), material_overrides: BTreeMap::new(), props: PropBag::new("types/Object"), nested: BTreeMap::new(), particles: vec![], anim: AnimData::default(), custom: CustomProps::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material { pub name: String, pub use_nodes: bool, pub tree: NodeTree, pub props: PropBag, pub anim: AnimData, pub custom: CustomProps }
impl Default for Material { fn default() -> Self { Self { use_nodes: true, props: PropBag::new("types/Material"), name: Default::default(), tree: Default::default(), anim: Default::default(), custom: Default::default() } } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct World { pub name: String, pub use_nodes: bool, pub tree: NodeTree, pub props: PropBag, pub anim: AnimData, pub custom: CustomProps }
impl Default for World { fn default() -> Self { Self { use_nodes: true, props: PropBag::new("types/World"), name: Default::default(), tree: Default::default(), anim: Default::default(), custom: Default::default() } } }
/// `kind`: ShaderNodeTree or GeometryNodeTree. The interface lists the group's own sockets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NodeGroup { pub name: String, pub kind: String, pub tree: NodeTree, pub inputs: Vec<crate::nodes::Socket>, pub outputs: Vec<crate::nodes::Socket>, pub anim: AnimData, pub custom: CustomProps, /// What else its sockets and panels say, by item: "Socket_2.description", "Socket_3.attribute_domain", "Panel_4.name".
    pub interface: BTreeMap<String, PropValue> }
impl Default for NodeGroup { fn default() -> Self { Self { kind: "ShaderNodeTree".into(), name: Default::default(), tree: Default::default(), inputs: Default::default(), outputs: Default::default(), anim: Default::default(), custom: Default::default(), interface: Default::default() } } }
/// `kind`: POINT SUN SPOT AREA; `props.schema` "types/Light_<KIND>": energy (W; sun: W/m2), color, shape, size, size_y, spread, spot_size, spot_blend, shadow_soft_size, angle ...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Light { pub name: String, pub kind: String, pub props: PropBag, pub use_nodes: bool, pub tree: NodeTree, pub anim: AnimData, pub custom: CustomProps }
impl Default for Light { fn default() -> Self { Self { kind: "POINT".into(), props: PropBag::new("types/Light_POINT"), name: Default::default(), use_nodes: Default::default(), tree: Default::default(), anim: Default::default(), custom: Default::default() } } }
/// "types/Camera": type PERSP/ORTHO, lens, sensor_width, sensor_height, sensor_fit, ortho_scale, clip_start, clip_end, shift_x, shift_y. `dof` is "types/DOF".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera { pub name: String, pub props: PropBag, pub dof: PropBag, pub anim: AnimData, pub custom: CustomProps }
impl Default for Camera { fn default() -> Self { Self { props: PropBag::new("types/Camera"), dof: PropBag::new("types/DOF"), name: Default::default(), anim: Default::default(), custom: Default::default() } } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pixels { U8(Arc<Vec<u8>>), F32(Arc<Vec<f32>>) }
/// Always RGBA, rows bottom to top as `Image.pixels`. Values are stored as in the file (encoded in `colorspace`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Image {
    pub name: String,
    pub filepath: String,
    /// GENERATED, FILE or VIEWER.
    pub source: String,
    pub width: u32,
    pub height: u32,
    /// "sRGB", "Non-Color", "Linear Rec.709", ...
    pub colorspace: String,
    /// STRAIGHT PREMUL CHANNEL_PACKED NONE.
    pub alpha_mode: String,
    pub file_channels: u8,
    /// None until loaded; `xen_io::image::ensure_loaded` fills it.
    pub pixels: Option<Pixels>,
    /// The original file's bytes when packed.
    pub packed: Option<Arc<Vec<u8>>>,
    pub props: PropBag,
    pub custom: CustomProps,
}
/// No pixels.
impl Default for Image { fn default() -> Self { Self { pixels: None, ..Self::generated("", 0, 0, [0.0; 4], false) } } }
impl Image {
    pub fn generated(name: &str, width: u32, height: u32, color: [f32; 4], float: bool) -> Self {
        let n = width as usize * height as usize;
        let pixels = if float { Pixels::F32(Arc::new(color.iter().copied().cycle().take(n * 4).collect())) } else { Pixels::U8(Arc::new(color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8).iter().copied().cycle().take(n * 4).collect())) };
        Self { name: name.into(), filepath: String::new(), source: "GENERATED".into(), width, height, colorspace: "sRGB".into(), alpha_mode: "STRAIGHT".into(), file_channels: 4, pixels: Some(pixels), packed: None, props: PropBag::new("types/Image"), custom: CustomProps::new() }
    }
    pub fn pixel(&self, x: u32, y: u32) -> [f32; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        match &self.pixels { Some(Pixels::U8(p)) => [0, 1, 2, 3].map(|k| p[i + k] as f32 / 255.0), Some(Pixels::F32(p)) => [0, 1, 2, 3].map(|k| p[i + k]), None => [1.0, 0.0, 1.0, 1.0] }
    }
}

/// Rest bone in armature space. Y runs head to tail; `roll` is Blender's, about Y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bone { pub name: String, pub parent: Option<String>, pub use_connect: bool, pub head: Vec3, pub tail: Vec3, pub roll: f32, pub use_deform: bool, pub head_radius: f32, pub tail_radius: f32, pub envelope_distance: f32, pub inherit_scale: String, pub use_inherit_rotation: bool, pub use_local_location: bool, pub collections: Vec<String>, pub props: PropBag, pub custom: CustomProps }
impl Default for Bone { fn default() -> Self { Self { name: String::new(), parent: None, use_connect: false, head: Vec3::ZERO, tail: Vec3::Y, roll: 0.0, use_deform: true, head_radius: 0.1, tail_radius: 0.1, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: CustomProps::new() } } }
/// Parents come before children (keep it so: `sort_bones`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Armature { pub name: String, pub bones: Vec<Bone>, pub rest_position: bool, pub props: PropBag, pub anim: AnimData, pub custom: CustomProps }
impl Default for Armature { fn default() -> Self { Self { props: PropBag::new("types/Armature"), name: Default::default(), bones: Default::default(), rest_position: Default::default(), anim: Default::default(), custom: Default::default() } } }
impl Armature {
    pub fn bone(&self, name: &str) -> Option<&Bone> { self.bones.iter().find(|b| b.name == name) }
    /// Every bone before its children, those right after it. Bones in a parent cycle, or with a missing parent, become roots.
    pub fn sort_bones(&mut self) {
        let old = std::mem::take(&mut self.bones); let at: std::collections::HashMap<String, usize> = old.iter().enumerate().map(|(i, b)| (b.name.clone(), i)).collect(); let mut below = vec![vec![]; old.len()]; let mut roots = vec![]; let mut seen = vec![false; old.len()];
        for (i, b) in old.iter().enumerate() { match b.parent.as_ref().and_then(|p| at.get(p)) { Some(&p) if p != i => below[p].push(i), _ => roots.push(i) } }
        // Each root with everything under it, as Blender lists them.
        let mut bones: Vec<Option<Bone>> = old.into_iter().map(Some).collect(); let mut next = 0;
        loop {
            let root = if roots.is_empty() { while next < seen.len() && seen[next] { next += 1; } if next == seen.len() { break; } next } else { roots.remove(0) }; if let Some(b) = &mut bones[root] { b.parent = None; } let mut todo = vec![root];
            while let Some(i) = todo.pop() { if std::mem::replace(&mut seen[i], true) { continue; } if let Some(b) = bones[i].take() { self.bones.push(b); } todo.extend(below[i].iter().rev()); }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyframe { pub frame: f32, pub value: f32, pub handle_left: [f32; 2], pub handle_right: [f32; 2], pub interpolation: String, pub easing: String, pub handle_left_type: String, pub handle_right_type: String, pub more: KeyMore }
/// Shape of the easing curves, and what editing needs: which parts are selected (1 left handle, 2 key, 4 right handle) and the kind of key (0 KEYFRAME 1 BREAKDOWN 2 MOVING_HOLD 3 EXTREME 4 JITTER 5 GENERATED).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyMore { pub back: f32, pub amplitude: f32, pub period: f32, pub select: u8, pub kind: u8 }
impl Default for KeyMore { fn default() -> Self { Self { back: 1.70158, amplitude: 0.8, period: 4.1, select: 0, kind: 0 } } }
impl Default for Keyframe { fn default() -> Self { Self { frame: 0.0, value: 0.0, handle_left: [0.0; 2], handle_right: [0.0; 2], interpolation: "BEZIER".into(), easing: "AUTO".into(), handle_left_type: "AUTO_CLAMPED".into(), handle_right_type: "AUTO_CLAMPED".into(), more: Default::default() } } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FCurve { pub data_path: String, pub array_index: u32, pub group: String, pub slot: String, pub extrapolation: String, pub mute: bool, pub keys: Vec<Keyframe>, pub cycles: bool, /// How automatic handles are laid: CONT_ACCEL or NONE.
    pub auto_smoothing: String, /// Beside plain `cycles`, which stands for a CYCLES modifier with its default settings.
    pub modifiers: Vec<FModifier>, /// What only editing uses: select, lock, hide, color, color_mode.
    pub ui: CustomProps }
impl Default for FCurve { fn default() -> Self { Self { modifiers: vec![], ui: CustomProps::new(), auto_smoothing: "CONT_ACCEL".into(), extrapolation: "CONSTANT".into(), data_path: Default::default(), array_index: Default::default(), group: Default::default(), slot: Default::default(), mute: Default::default(), keys: Default::default(), cycles: Default::default() } } }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action { pub name: String, pub curves: Vec<FCurve>, pub frame_range: Option<[f32; 2]>, pub custom: CustomProps }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DriverTarget { pub id: Option<DataRef>, pub data_path: String, pub bone: String, pub transform_type: String, pub transform_space: String, pub rotation_mode: String }
impl Default for DriverTarget { fn default() -> Self { Self { transform_type: "LOC_X".into(), transform_space: "WORLD_SPACE".into(), rotation_mode: "AUTO".into(), id: Default::default(), data_path: Default::default(), bone: Default::default() } } }
/// `kind`: SINGLE_PROP TRANSFORMS ROTATION_DIFF LOC_DIFF.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DriverVar { pub name: String, pub kind: String, pub targets: Vec<DriverTarget> }
impl Default for DriverVar { fn default() -> Self { Self { kind: "SINGLE_PROP".into(), name: Default::default(), targets: Default::default() } } }
/// `kind`: SCRIPTED AVERAGE SUM MIN MAX. `curve` shapes the result like Blender's driver F-curve (keys or none: identity).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Driver { pub data_path: String, pub array_index: u32, pub kind: String, pub expression: String, pub vars: Vec<DriverVar>, pub keys: Vec<Keyframe>, pub polynomial: Vec<f32>, pub mute: bool, /// Beyond `keys`: CONSTANT or LINEAR.
    /// What Python made of an expression that needs Python, at the present frame.
    #[serde(skip)] pub given: Option<f64>,
    /// `self` in the expression is the owner of the property.
    pub use_self: bool,
    pub extrapolation: String, /// Beside `polynomial`, which stands for a first GENERATOR modifier.
    pub modifiers: Vec<FModifier> }
impl Default for Driver { fn default() -> Self { Self { given: None, use_self: false, modifiers: vec![], extrapolation: "LINEAR".into(), kind: "SCRIPTED".into(), data_path: Default::default(), array_index: Default::default(), expression: Default::default(), vars: Default::default(), keys: Default::default(), polynomial: Default::default(), mute: Default::default() } } }
/// `blend`: how the action lies over the NLA tracks (REPLACE COMBINE ADD SUBTRACT MULTIPLY); `hold`: HOLD HOLD_FORWARD NOTHING.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimData { pub action: Option<Id<Action>>, pub action_slot: String, pub drivers: Vec<Driver>, pub nla: Vec<NlaTrack>, pub use_nla: bool, pub influence: f32, pub blend: String, pub hold: String }
impl Default for AnimData { fn default() -> Self { Self { action: None, action_slot: String::new(), drivers: vec![], nla: vec![], use_nla: true, influence: 1.0, blend: "REPLACE".into(), hold: "HOLD".into() } } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SplinePoint { pub co: Vec3, pub handle_left: Vec3, pub handle_right: Vec3, pub handle_left_type: String, pub handle_right_type: String, pub w: f32, pub radius: f32, pub tilt: f32, /// Chosen: 1 the left handle, 2 the point, 4 the right handle; 8 hidden.
    #[serde(skip_serializing_if = "is_zero")] pub flags: u8 }
fn is_zero(x: &u8) -> bool { *x == 0 }
impl Default for SplinePoint { fn default() -> Self { Self { handle_left_type: "FREE".into(), handle_right_type: "FREE".into(), w: 1.0, radius: 1.0, co: Default::default(), handle_left: Default::default(), handle_right: Default::default(), tilt: Default::default(), flags: 0 } } }
/// `kind`: POLY BEZIER NURBS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spline { pub kind: String, pub points: Vec<SplinePoint>, pub cyclic: bool, pub order: u32, pub use_endpoint: bool, pub use_bezier: bool, pub resolution: u32, pub smooth: bool, pub material_index: u32, /// The other direction of a surface's points: `points` holds `count` rows. None for curves.
    pub across: Option<Across> }
/// How the rows of a surface follow one another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Across { pub count: u32, pub cyclic: bool, pub order: u32, pub use_endpoint: bool, pub use_bezier: bool, pub resolution: u32 }
impl Default for Across { fn default() -> Self { Self { count: 1, order: 4, resolution: 4, cyclic: false, use_endpoint: false, use_bezier: false } } }
impl Default for Spline { fn default() -> Self { Self { kind: "POLY".into(), order: 4, resolution: 12, smooth: true, points: Default::default(), cyclic: Default::default(), use_endpoint: Default::default(), use_bezier: Default::default(), material_index: Default::default(), across: None } } }
/// `kind`: CURVE or FONT ("types/Curve" / "types/TextCurve": dimensions, bevel_depth, extrude, body, size ...) or HAIR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Curve { pub name: String, pub kind: String, pub splines: Vec<Spline>, pub materials: Vec<Option<Id<Material>>>, pub bevel_object: Option<Id<Object>>, pub props: PropBag, pub anim: AnimData, pub custom: CustomProps }
impl Default for Curve { fn default() -> Self { Self { kind: "CURVE".into(), props: PropBag::new("types/Curve"), name: Default::default(), splines: Default::default(), materials: Default::default(), bevel_object: Default::default(), anim: Default::default(), custom: Default::default() } } }
/// What an attribute of a hair curve belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CurveDomain { Point, Curve }
impl Curve {
    pub fn points_len(&self) -> usize { self.splines.iter().map(|s| s.points.len()).sum() }
    /// Sets an attribute of hair beside position and radius. It is kept in `props`: flat numbers under its name, its kind under "<name>.type".
    pub fn set_attribute(&mut self, name: &str, on: CurveDomain, data: &AttrData) -> Result<()> {
        let n = match on { CurveDomain::Point => self.points_len(), CurveDomain::Curve => self.splines.len() };
        if name.is_empty() || matches!(name, "position" | "radius" | "curve_type") || schema::default_of("types/Curves", name).is_some() { return Err(XenError::invalid(format!("'{name}' cannot be the name of an attribute"))); }
        if data.len() != n { return Err(XenError::invalid(format!("attribute '{name}' has {} values for {n} {}", data.len(), if on == CurveDomain::Point { "points" } else { "strands" }))); }
        let f = |x: &f32| *x as f64; let (kind, v): (&str, Vec<f64>) = match data {
            AttrData::Bool(v) => ("BOOLEAN", v.iter().map(|x| *x as u8 as f64).collect()), AttrData::Int(v) => ("INT", v.iter().map(|x| *x as f64).collect()), AttrData::Float(v) => ("FLOAT", v.iter().map(f).collect()), AttrData::Float2(v) => ("FLOAT2", v.iter().flat_map(|x| x.to_array()).map(|x| x as f64).collect()), AttrData::Float3(v) => ("FLOAT_VECTOR", v.iter().flat_map(|x| x.to_array()).map(|x| x as f64).collect()),
            AttrData::Color(v) => ("FLOAT_COLOR", v.iter().flatten().map(f).collect()), AttrData::Quat(v) => ("QUATERNION", v.iter().flatten().map(f).collect()), AttrData::ByteColor(_) | AttrData::Str(_) => return Err(XenError::unsupported("byte colours and texts as attributes of hair")) };
        self.props.set_raw(name, PropValue::Floats(v)); self.props.set_raw(&format!("{name}.type"), PropValue::Str(format!("{} {kind}", if on == CurveDomain::Point { "POINT" } else { "CURVE" }))); Ok(())
    }
    /// An attribute of hair. Without a noted kind (older files) it is told by the number of values, points before strands. None: missing, or unfit.
    pub fn attribute(&self, name: &str) -> Option<(CurveDomain, AttrData)> {
        let PropValue::Floats(v) = self.props.values.get(name)? else { return None }; if name == "curve_type" || v.is_empty() { return None; } let (np, nc) = (self.points_len(), self.splines.len());
        let (on, kind) = match self.props.values.get(&format!("{name}.type")).and_then(|t| t.as_str()).and_then(|t| t.split_once(' ')) {
            Some((d, k)) => (if d == "CURVE" { CurveDomain::Curve } else { CurveDomain::Point }, k),
            None => [(np, CurveDomain::Point), (nc, CurveDomain::Curve)].into_iter().find_map(|(n, d)| Some((d, match v.len() { l if l == n => "FLOAT", l if l == 3 * n => "FLOAT_VECTOR", l if l == 4 * n => "QUATERNION", l if l == 2 * n => "FLOAT2", _ => return None })))?,
        };
        let four = || v.as_chunks::<4>().0.iter().map(|c| [0, 1, 2, 3].map(|i| c[i] as f32)).collect(); let width = match kind { "FLOAT2" => 2, "FLOAT_VECTOR" => 3, "QUATERNION" | "FLOAT_COLOR" => 4, _ => 1 }; if v.len() != width * if on == CurveDomain::Point { np } else { nc } { return None; }
        Some((on, match kind { "BOOLEAN" => AttrData::Bool(v.iter().map(|x| *x != 0.0).collect()), "INT" => AttrData::Int(v.iter().map(|x| *x as i32).collect()), "FLOAT" => AttrData::Float(v.iter().map(|x| *x as f32).collect()), "FLOAT2" => AttrData::Float2(v.as_chunks::<2>().0.iter().map(|c| glam::Vec2::new(c[0] as f32, c[1] as f32)).collect()), "FLOAT_VECTOR" => AttrData::Float3(v.as_chunks::<3>().0.iter().map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)).collect()), "QUATERNION" => AttrData::Quat(four()), "FLOAT_COLOR" => AttrData::Color(four()), _ => return None }))
    }
    pub fn attribute_names(&self) -> Vec<&str> { self.props.values.keys().map(|k| k.as_str()).filter(|k| self.attribute(k).is_some()).collect() }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Collection { pub name: String, pub objects: Vec<Id<Object>>, pub children: Vec<Id<Collection>>, pub hide_render: bool, pub hide_viewport: bool, pub custom: CustomProps, /// The point of the collection that lands on an instancing object.
    pub instance_offset: Vec3 }

/// Render and scene settings, each over Blender's defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    pub root: Id<Collection>,
    pub camera: Option<Id<Object>>,
    pub world: Option<Id<World>>,
    pub frame: f32,
    /// types/Scene (frame_start, frame_end ...), RenderSettings (resolution_x, film_transparent, engine ...), BakeSettings, ImageFormatSettings,
    /// CyclesRenderSettings (samples ...), ColorManagedViewSettings (view_transform, look, exposure, gamma), UnitSettings, SceneDisplay, View3DShading, EEVEE.
    pub settings: BTreeMap<String, PropBag>,
    /// As an object's: rigidbody_world.
    pub nested: BTreeMap<String, PropBag>,
    /// The compositor's tree, a CompositorNodeTree.
    pub compositor: Option<Id<NodeGroup>>,
    /// Animates `settings`, by paths such as "cycles.samples" and "view_settings.exposure".
    pub anim: AnimData,
    /// Named frames; one with a camera makes it the scene's from there on.
    pub markers: Vec<Marker>,
    pub custom: CustomProps,
    /// Which scene of the file this is, for those that hold on to one while another is current.
    pub uid: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker { pub name: String, pub frame: i32, pub select: bool, pub camera: Option<Id<Object>> }
pub const SCENE_SETTINGS: [&str; 15] = ["Scene", "RenderSettings", "BakeSettings", "ImageFormatSettings", "CyclesRenderSettings", "EEVEE", "ColorManagedViewSettings", "ColorManagedDisplaySettings", "UnitSettings", "SceneDisplay", "View3DShading", "View3DCursor", "ViewLayer", "CyclesRenderLayerSettings", "CyclesCurveRenderSettings"];
impl Scene {
    /// The camera that markers choose at a frame: of the last one passed, before all of them the first.
    pub fn marker_camera(&self, frame: f32) -> Option<Id<Object>> { let c = || self.markers.iter().filter_map(|m| Some((m.frame, m.camera?))); c().filter(|m| m.0 as f32 <= frame).max_by_key(|m| m.0).or_else(|| c().min_by_key(|m| m.0)).map(|m| m.1) }
    /// `kind` is one of SCENE_SETTINGS.
    pub fn get(&self, kind: &str) -> &PropBag {
        // Files from before a kind existed lack it: Blender's defaults then.
        static PLAIN: std::sync::LazyLock<BTreeMap<String, PropBag>> = std::sync::LazyLock::new(plain_settings);
        self.settings.get(kind).or_else(|| PLAIN.get(kind)).unwrap_or_else(|| panic!("'{kind}' is not one of SCENE_SETTINGS"))
    }
}
fn plain_settings() -> BTreeMap<String, PropBag> { SCENE_SETTINGS.iter().map(|k| (k.to_string(), PropBag::new(format!("types/{k}")))).collect() }
/// The scene of a new document, whose root collection is the first one made.
impl Default for Scene { fn default() -> Self { Self { name: "Scene".into(), root: Id::from_raw(0, 1), camera: None, world: None, frame: 1.0, settings: plain_settings(), nested: BTreeMap::new(), compositor: None, anim: Default::default(), markers: vec![], custom: Default::default(), uid: 0 } } }

/// Everything. Always holds a scene.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    /// The current scene: the one that is evaluated, rendered and shown.
    pub scene: Scene,
    /// The file's other scenes; they swap places with `scene` when made current.
    pub other_scenes: Vec<Scene>,
    pub objects: Pool<Object>, pub meshes: Pool<Arc<Mesh>>, pub materials: Pool<Material>, pub images: Pool<Image>, pub lights: Pool<Light>, pub cameras: Pool<Camera>, pub worlds: Pool<World>,
    pub armatures: Pool<Armature>, pub actions: Pool<Action>, pub curves: Pool<Curve>, pub collections: Pool<Collection>, pub node_groups: Pool<NodeGroup>, pub blocks: Pool<Block>,
    /// The folder "//" paths are relative to, and the file last opened or saved.
    pub filepath: Option<std::path::PathBuf>,
    /// In an evaluated document: shape-key values that animation or drivers changed. Read them through `shape_values`.
    #[serde(skip)]
    pub animated_shapes: BTreeMap<Id<Arc<Mesh>>, ShapeValues>,
    /// What the simulations have come to; copies share it.
    #[serde(skip)]
    pub sims: crate::sim::Sims,
    /// Datablocks changed by hand after their action was applied at a frame: there they keep the values they have.
    #[serde(skip)]
    pub held: Held,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held { pub frame: f32, pub owners: std::collections::HashSet<DataRef> }
/// One value a key, and the time of absolute keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeValues { pub values: Vec<f32>, pub eval_time: f32 }
impl Default for Document { fn default() -> Self { Self::new() } }
impl Document {
    /// Empty scene, no world, Blender's default settings (`read_factory_settings(use_empty=True)`).
    pub fn new() -> Self {
        let mut collections = Pool::default();
        let root = collections.insert(Collection { name: "Scene Collection".into(), ..Default::default() });
        Self { scene: Scene { root, ..Default::default() }, other_scenes: vec![], objects: Pool::default(), meshes: Pool::default(), materials: Pool::default(), images: Pool::default(), lights: Pool::default(), cameras: Pool::default(), worlds: Pool::default(), armatures: Pool::default(), actions: Pool::default(), curves: Pool::default(), collections, node_groups: Pool::default(), blocks: Pool::default(), filepath: None, animated_shapes: BTreeMap::new(), held: Held::default(), sims: Default::default() }
    }
    /// Shape-key values of a mesh, animated ones first. None: it has no keys.
    pub fn shape_values(&self, id: Id<Arc<Mesh>>) -> Option<ShapeValues> { let k = self.meshes.get(id)?.shape_keys.as_ref()?; Some(self.animated_shapes.get(&id).cloned().unwrap_or_else(|| ShapeValues { values: k.keys.iter().map(|k| k.value).collect(), eval_time: k.eval_time })) }
    pub fn mesh(&self, id: Id<Arc<Mesh>>) -> Option<&Arc<Mesh>> { self.meshes.get(id) }
    /// Whether the meshes, of these objects or all, are fit for a file; the error names the object and the vertex.
    pub fn sound(&self, objects: Option<&[Id<Object>]>) -> Result<()> {
        let mut done = std::collections::HashSet::new(); let mut look = |i: Id<Arc<Mesh>>, name: &str| -> Result<()> { if done.insert(i) && let Some(m) = self.meshes.get(i) { m.sound().map_err(|e| damaged(name, &e))?; } Ok(()) };
        for (id, o) in self.objects.iter() {
            if objects.is_some_and(|l| !l.contains(&id)) { continue; }
            if !(o.trs.location.is_finite() && o.trs.scale.is_finite() && o.trs.euler.is_finite() && o.trs.quat.is_finite()) { return Err(damaged(&o.name, "its location, rotation or scale is not finite")); }
            if let ObjectData::Mesh(m) = o.data { look(m, &o.name)?; }
        }
        if objects.is_none() { for (id, m) in self.meshes.iter() { look(id, &m.name)?; } } Ok(())
    }
    /// Copy on write: evaluated scenes that share the mesh are not disturbed.
    pub fn mesh_mut(&mut self, id: Id<Arc<Mesh>>) -> Option<&mut Mesh> { self.meshes.get_mut(id).map(Arc::make_mut) }
    pub fn add_mesh(&mut self, mut m: Mesh) -> Id<Arc<Mesh>> { m.name = unique_among(&m.name, || self.meshes.iter().map(|x| x.1.name.as_str())); self.meshes.insert(Arc::new(m)) }
    /// Adds the object under a unique name and links it to the scene's root collection.
    pub fn add_object(&mut self, name: &str, data: ObjectData) -> Id<Object> {
        let name = unique_name(name, |s| self.objects.iter().any(|x| x.1.name == s));
        let mut o = Object::new(&name, data); if matches!(data, ObjectData::Light(_)) { o.props.set_raw("visible_camera", false); o.props.set_raw("is_shadow_catcher", true); } // as Blender makes them
        let id = self.objects.insert(o);
        if let Some(c) = self.collections.get_mut(self.scene.root) { c.objects.push(id); }
        id
    }
    pub fn object_named(&self, name: &str) -> Option<Id<Object>> { self.objects.iter().find(|o| o.1.name == name).map(|o| o.0) }
    pub fn new_material(&mut self, name: &str) -> Id<Material> {
        let name = unique_name(name, |s| self.materials.iter().any(|x| x.1.name == s));
        self.materials.insert(Material { name, use_nodes: true, tree: NodeTree::default_material(), props: PropBag::new("types/Material"), anim: Default::default(), custom: Default::default() })
    }
    pub fn new_world(&mut self, name: &str) -> Id<World> {
        let name = unique_name(name, |s| self.worlds.iter().any(|x| x.1.name == s));
        self.worlds.insert(World { name, use_nodes: true, tree: NodeTree::default_world(), props: PropBag::new("types/World"), anim: Default::default(), custom: Default::default() })
    }
    pub fn new_light(&mut self, name: &str, kind: &str) -> Result<Id<Light>> {
        if !["POINT", "SUN", "SPOT", "AREA"].contains(&kind) { return Err(XenError::invalid(format!("light type '{kind}' is not one of POINT, SUN, SPOT, AREA"))); }
        let name = unique_name(name, |s| self.lights.iter().any(|x| x.1.name == s));
        Ok(self.lights.insert(Light { name, kind: kind.into(), props: PropBag::new(format!("types/Light_{kind}")), use_nodes: false, tree: NodeTree::default(), anim: Default::default(), custom: Default::default() }))
    }
    /// `kind` as for `Block`.
    pub fn new_block(&mut self, name: &str, kind: &str) -> Id<Block> { let name = unique_name(name, |s| self.blocks.iter().any(|x| x.1.kind == kind && x.1.name == s)); self.blocks.insert(Block::new(&name, kind)) }
    pub fn new_camera(&mut self, name: &str) -> Id<Camera> {
        let name = unique_name(name, |s| self.cameras.iter().any(|x| x.1.name == s));
        self.cameras.insert(Camera { name, props: PropBag::new("types/Camera"), dof: PropBag::new("types/DOF"), anim: Default::default(), custom: Default::default() })
    }
    /// The material a face slot shows on this object.
    pub fn slot_material(&self, o: &Object, mesh: &Mesh, slot: usize) -> Option<Id<Material>> { o.material_overrides.get(&(slot as u32)).copied().unwrap_or_else(|| mesh.materials.get(slot).copied().flatten()) }
    /// Every object reachable from the scene, each once, with whether a collection on every path hides it from renders.
    pub fn scene_objects(&self) -> Vec<(Id<Object>, bool)> { self.objects_under(self.scene.root) }
    /// The objects in and below a collection, each with whether every way to it is hidden from renders.
    pub fn objects_under(&self, root: Id<Collection>) -> Vec<(Id<Object>, bool)> {
        fn walk(d: &Document, c: Id<Collection>, hidden: bool, depth: u32, out: &mut indexmap::IndexMap<Id<Object>, bool>) {
            let Some(col) = d.collections.get(c) else { return }; let hidden = hidden || col.hide_render;
            for &o in &col.objects { if d.objects.contains(o) { out.entry(o).and_modify(|h| *h &= hidden).or_insert(hidden); } }
            if depth < 64 { for &k in &col.children { walk(d, k, hidden, depth + 1, out); } }
        }
        let mut out = indexmap::IndexMap::new(); walk(self, root, false, 0, &mut out); out.into_iter().collect()
    }
    /// Resolves "//" against the document's folder.
    pub fn abspath(&self, p: &str) -> std::path::PathBuf {
        match (p.strip_prefix("//"), self.filepath.as_ref().and_then(|f| f.parent())) { (Some(r), Some(d)) => d.join(r), (Some(r), None) => r.into(), _ => p.into() }
    }
}

/// `unique_name` against a list of names: one pass over it however many numbers are already in use.
pub fn unique_among<'a, I: Iterator<Item = &'a str>>(base: &str, names: impl Fn() -> I) -> String {
    if !names().any(|n| n == base) { return base.into(); }
    let used: std::collections::HashSet<&str> = names().collect();
    unique_name(base, |s| used.contains(s))
}
/// Blender's naming: "Cube", "Cube.001", "Cube.002" ...
pub fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) { return base.into(); }
    let stem = match base.rsplit_once('.') { Some((a, n)) if n.len() >= 3 && n.bytes().all(|c| c.is_ascii_digit()) => a, _ => base };
    (1u32..).map(|i| format!("{stem}.{i:03}")).find(|s| !taken(s)).unwrap_or_else(|| base.into())
}
/// The error for a mesh that must not go into a file.
pub(crate) fn damaged(name: &str, what: &str) -> XenError { XenError::invalid(format!("'{name}' is damaged: {what}; nothing was written. Look for a division by zero or a bad index where it is made (xen3d.check finds it early)")) }
