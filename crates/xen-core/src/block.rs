//! Datablocks beyond the common ones share one pool, so that a new kind needs no new wiring: lattices, metaballs, volumes, point clouds,
//! textures, particle settings. Also what geometry nodes pass around, and the settings that hang on objects.
use crate::{doc::*, mesh::Mesh, nodes::NodeTree, pool::Id, value::PropBag};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

/// `kind` is Blender's type name: Lattice MetaBall Volume PointCloud Texture ParticleSettings. `props.schema` is "types/<kind>", for textures "types/Texture_<TYPE>".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block { pub name: String, pub kind: String, pub data: BlockData, pub materials: Vec<Option<Id<Material>>>, pub props: PropBag, pub anim: AnimData, pub custom: CustomProps }
impl Default for Block { fn default() -> Self { Self::new("", "Texture") } }
impl Block {
    /// With the contents a new one has in Blender: a 2 x 2 x 2 lattice, no elements, no grids, no points.
    pub fn new(name: &str, kind: &str) -> Self {
        let data = match kind {
            "Lattice" => BlockData::Lattice(Lattice::grid([2; 3])), "MetaBall" => BlockData::Meta(vec![]), "Volume" => BlockData::Volume(vec![]), "PointCloud" => BlockData::Points(Default::default()),
            "Texture" => BlockData::Tree(NodeTree::default()), _ => BlockData::None,
        };
        Self { name: name.into(), kind: kind.into(), data, materials: vec![], props: PropBag::new(if kind == "Texture" { "types/Texture_CLOUDS".into() } else { format!("types/{kind}") }), anim: AnimData::default(), custom: CustomProps::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum BlockData {
    #[default] None,
    Lattice(Lattice),
    Meta(Vec<MetaElement>),
    Volume(Vec<VolumeGrid>),
    /// A mesh of vertices only; sizes are its Point Float attribute "radius".
    Points(Arc<Mesh>),
    Tree(NodeTree),
}

/// Point (u, v, w) has index u + dims[0] * (v + dims[1] * w).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lattice { pub dims: [u32; 3], pub rest: Vec<Vec3>, pub points: Vec<Vec3>, /// By vertex group name, one a point.
    pub weights: indexmap::IndexMap<String, Vec<f32>>, pub shape_keys: Option<crate::mesh::ShapeKeys> }
impl Lattice {
    /// Other numbers of points, one unit apart about the middle, as Blender lays them for a lattice no object uses.
    pub fn spread(dims: [u32; 3]) -> Self { let mut o = Self::grid(dims.map(|d| d.clamp(1, 64))); let k = Vec3::from_array(o.dims.map(|d| d.max(2) as f32 - 1.0)); for (r, q) in o.rest.iter_mut().zip(&mut o.points) { *r *= k; *q = *r; } o }
    /// Evenly over -0.5 .. 0.5; an axis with one point lies at 0.
    pub fn grid(dims: [u32; 3]) -> Self {
        let at = |i: u32, n: u32| if n < 2 { 0.0 } else { i as f32 / (n - 1) as f32 - 0.5 }; let [a, b, c] = dims;
        let rest: Vec<Vec3> = (0..c).flat_map(|w| (0..b).flat_map(move |v| (0..a).map(move |u| Vec3::new(at(u, a), at(v, b), at(w, c))))).collect();
        Self { dims, points: rest.clone(), rest, ..Default::default() }
    }
}

/// `kind`: BALL CAPSULE PLANE ELLIPSOID CUBE.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetaElement { pub kind: String, pub co: Vec3, pub rotation: Quat, pub radius: f32, pub size: Vec3, pub stiffness: f32, pub negative: bool, pub hide: bool }
impl Default for MetaElement { fn default() -> Self { Self { kind: "BALL".into(), co: Vec3::ZERO, rotation: Quat::IDENTITY, radius: 2.0, size: Vec3::ONE, stiffness: 2.0, negative: false, hide: false } } }

/// Dense voxels, x fastest, `channels` numbers each (1 or 3). Voxel (i, j, k) has its centre at `matrix` * (i, j, k) in object space.
/// Crop to the active region: outside it is `background`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeGrid { pub name: String, pub dims: [u32; 3], pub matrix: Mat4, pub channels: u8, pub background: f32, /// A distance field, not a density.
    pub level_set: bool, pub values: Arc<Vec<f32>> }
impl Default for VolumeGrid { fn default() -> Self { Self { name: "density".into(), dims: [0; 3], matrix: Mat4::IDENTITY, channels: 1, background: 0.0, level_set: false, values: Default::default() } } }

/// Everything a geometry node tree reads and gives. Point clouds are vertices-only meshes with "radius".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry { pub mesh: Option<Arc<Mesh>>, pub curves: Option<Arc<Curve>>, pub points: Option<Arc<Mesh>>, pub volumes: Option<Arc<Vec<VolumeGrid>>>, pub instances: Option<Arc<Instances>> }
/// `attributes` hold one value an instance (domain Point).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instances { pub items: Vec<(u32, Mat4)>, pub references: Vec<InstanceRef>, pub attributes: indexmap::IndexMap<String, crate::mesh::Attribute> }
#[derive(Clone, Debug, PartialEq)]
pub enum InstanceRef { Object(Id<Object>), Collection(Id<Collection>), Geometry(Box<Geometry>) }

/// Where something is over the open shutter. `times` rise within -1 .. 1 frames around the scene's frame; one matrix a time, and, for what deforms, one set of points a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion { pub times: Vec<f32>, pub matrices: Vec<Mat4>, pub positions: Vec<Arc<Vec<Vec3>>> }
impl Motion {
    /// When the shutter opens and closes, in frames from the scene's; None without motion blur.
    pub fn shutter(doc: &crate::Document) -> Option<[f32; 2]> {
        let r = doc.scene.get("RenderSettings"); if !r.bool("use_motion_blur") { return None; } let s = r.f32("motion_blur_shutter"); if !(s > 0.0 && s.is_finite()) { return None; }
        Some(match r.str("motion_blur_position") { "START" => [0.0, s], "END" => [-s, 0.0], _ => [-0.5 * s, 0.5 * s] })
    }
}

/// What an instance or light has beside the common things.
#[derive(Clone, Debug, Default)]
pub struct More {
    pub volumes: Option<Arc<Vec<VolumeGrid>>>,
    pub points: Option<Arc<Mesh>>,
    pub motion: Option<Arc<Motion>>,
    /// Light linking: a lamp (or glowing object) lights only these, and only these throw its shadows. None: everything.
    pub receivers: Option<Arc<std::collections::BTreeSet<Id<Object>>>>,
    pub blockers: Option<Arc<std::collections::BTreeSet<Id<Object>>>>,
    /// Attributes of instances made by geometry nodes, for the Attribute node's Instancer type.
    pub instancer: Option<Arc<BTreeMap<String, [f32; 4]>>>,
}

/// `kind`: GENERATOR FNGENERATOR ENVELOPE CYCLES NOISE LIMITS STEPPED; `props.schema` "types/FModifier_<kind>".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FModifier { pub kind: String, pub mute: bool, pub props: PropBag, /// ENVELOPE: frame, min, max.
    pub points: Vec<[f32; 3]> }

/// `kind`: CLIP TRANSITION META SOUND; `props.schema` "types/NlaStrip" (blend_type, extrapolation, influence, repeat, scale, use_reverse ...).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NlaStrip { pub name: String, pub kind: String, pub action: Option<Id<Action>>, pub slot: String, pub frame_start: f32, pub frame_end: f32, pub action_start: f32, pub action_end: f32, pub mute: bool, pub props: PropBag, pub curves: Vec<FCurve>, pub strips: Vec<NlaStrip> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NlaTrack { pub name: String, pub mute: bool, pub solo: bool, pub strips: Vec<NlaStrip>, /// What only editing uses: select, active, lock.
    pub ui: CustomProps }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParticleSystem { pub name: String, pub settings: Option<Id<Block>>, pub props: PropBag }
