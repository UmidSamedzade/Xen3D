use crate::{block::Block, doc::*, mesh::Mesh, pool::Id, schema, Result, XenError};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

/// A typed pointer to a datablock, as stored in a property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DataRef {
    Object(Id<Object>), Mesh(Id<Arc<Mesh>>), Material(Id<Material>), Image(Id<Image>), Light(Id<Light>), Camera(Id<Camera>), World(Id<World>),
    Armature(Id<Armature>), Action(Id<Action>), Curve(Id<Curve>), Collection(Id<Collection>), NodeGroup(Id<NodeGroup>), Block(Id<Block>), /// The document's scene.
    Scene,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorStop { pub position: f32, pub color: [f32; 4] }
/// `interpolation`: CONSTANT LINEAR EASE CARDINAL B_SPLINE; `color_mode`: RGB HSV HSL.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorRamp { pub stops: Vec<ColorStop>, pub interpolation: String, pub color_mode: String, pub hue_interpolation: String }
impl Default for ColorRamp {
    fn default() -> Self { Self { stops: vec![ColorStop { position: 0.0, color: [0.0, 0.0, 0.0, 1.0] }, ColorStop { position: 1.0, color: [1.0; 4] }], interpolation: "LINEAR".into(), color_mode: "RGB".into(), hue_interpolation: "NEAR".into() } }
}
/// `handle`: AUTO AUTO_CLAMPED VECTOR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurvePoint { pub x: f32, pub y: f32, pub handle: String }
impl Default for CurvePoint { fn default() -> Self { Self { x: 0.0, y: 0.0, handle: "AUTO".into() } } }
/// One curve a channel: RGB Curves has 4 (R G B combined), Vector Curves 3, Float Curve 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurveMap { pub curves: Vec<Vec<CurvePoint>>, pub use_clip: bool, pub clip_min: [f32; 2], pub clip_max: [f32; 2], pub extend: String }
impl Default for CurveMap { fn default() -> Self { Self { curves: vec![], use_clip: true, clip_min: [0.0; 2], clip_max: [1.0; 2], extend: "EXTRAPOLATED".into() } } }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PropValue {
    #[default]
    None,
    Bool(bool), Int(i64), Float(f64), Str(String),
    /// Vectors, colours, matrices (row major), bool/int arrays.
    Floats(Vec<f64>), Strs(Vec<String>),
    Ref(DataRef), Ramp(ColorRamp), Curves(CurveMap),
}

impl PropValue {
    pub fn from_json(v: &serde_json::Value) -> Self {
        use serde_json::Value as J;
        fn flat(v: &J, out: &mut Vec<f64>) -> bool {
            match v { J::Number(n) => { out.push(n.as_f64().unwrap_or(0.0)); true } J::Bool(b) => { out.push(*b as u8 as f64); true } J::Array(a) => a.iter().all(|x| flat(x, out)), _ => false }
        }
        match v {
            J::Null | J::Object(_) => Self::None,
            J::Bool(b) => Self::Bool(*b),
            J::Number(n) => n.as_i64().map(Self::Int).unwrap_or_else(|| Self::Float(n.as_f64().unwrap_or(0.0))),
            J::String(s) => Self::Str(s.clone()),
            J::Array(a) if !a.is_empty() && a.iter().all(|x| x.is_string()) => Self::Strs(a.iter().map(|x| x.as_str().unwrap_or("").into()).collect()),
            J::Array(_) => { let mut o = vec![]; if flat(v, &mut o) { Self::Floats(o) } else { Self::None } }
        }
    }
    pub fn as_f64(&self) -> Option<f64> { match self { Self::Float(f) => Some(*f), Self::Int(i) => Some(*i as f64), Self::Bool(b) => Some(*b as u8 as f64), Self::Floats(v) if v.len() == 1 => Some(v[0]), _ => None } }
    pub fn as_i64(&self) -> Option<i64> { match self { Self::Int(i) => Some(*i), Self::Bool(b) => Some(*b as i64), Self::Float(f) => Some(*f as i64), _ => None } }
    pub fn as_bool(&self) -> Option<bool> { match self { Self::Bool(b) => Some(*b), Self::Int(i) => Some(*i != 0), _ => None } }
    pub fn as_str(&self) -> Option<&str> { if let Self::Str(s) = self { Some(s) } else { None } }
    pub fn as_floats(&self) -> Option<&[f64]> { if let Self::Floats(v) = self { Some(v) } else { None } }
    pub fn as_ref(&self) -> Option<DataRef> { if let Self::Ref(r) = self { Some(*r) } else { None } }
}
impl From<bool> for PropValue { fn from(v: bool) -> Self { Self::Bool(v) } }
impl From<i64> for PropValue { fn from(v: i64) -> Self { Self::Int(v) } }
impl From<f64> for PropValue { fn from(v: f64) -> Self { Self::Float(v) } }
impl From<f32> for PropValue { fn from(v: f32) -> Self { Self::Float(v as f64) } }
impl From<&str> for PropValue { fn from(v: &str) -> Self { Self::Str(v.into()) } }
impl From<String> for PropValue { fn from(v: String) -> Self { Self::Str(v) } }
impl<const N: usize> From<[f32; N]> for PropValue { fn from(v: [f32; N]) -> Self { Self::Floats(v.iter().map(|x| *x as f64).collect()) } }
impl From<DataRef> for PropValue { fn from(v: DataRef) -> Self { Self::Ref(v) } }

/// Property values over schema defaults. `schema` is "<table>/<type>", e.g. "modifiers/BEVEL", "types/CyclesRenderSettings",
/// "shader_nodes/ShaderNodeMath". Only changed values are stored; reads fall back to Blender's default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PropBag { pub schema: String, pub values: BTreeMap<String, PropValue> }

impl PropBag {
    pub fn new(schema: impl Into<String>) -> Self { Self { schema: schema.into(), values: BTreeMap::new() } }
    /// The value, else the schema default, else None for a property the type does not have.
    pub fn get(&self, key: &str) -> Option<&PropValue> { self.values.get(key).or_else(|| schema::default_of(&self.schema, key)) }
    /// Checks the name, enum membership and array length against the schema; ints and floats convert.
    pub fn set(&mut self, key: &str, v: impl Into<PropValue>) -> Result<()> {
        let v = v.into();
        let Some(def) = schema::prop(&self.schema, key) else {
            return Err(XenError::invalid(format!("{} has no property '{key}'{}", self.schema, schema::suggest(&self.schema, key))));
        };
        let v = def.coerce(v).map_err(|m| XenError::invalid(format!("{}.{key}: {m}", self.schema)))?;
        self.values.insert(key.into(), v);
        Ok(())
    }
    /// Stores without checking: for importers' extra data and pointers.
    pub fn set_raw(&mut self, key: &str, v: impl Into<PropValue>) { self.values.insert(key.into(), v.into()); }
    pub fn f32(&self, key: &str) -> f32 { self.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 }
    pub fn i32(&self, key: &str) -> i32 { self.get(key).and_then(|v| v.as_i64()).unwrap_or(0) as i32 }
    pub fn bool(&self, key: &str) -> bool { self.get(key).and_then(|v| v.as_bool()).unwrap_or(false) }
    pub fn str(&self, key: &str) -> &str { self.get(key).and_then(|v| v.as_str()).unwrap_or("") }
    pub fn floats<const N: usize>(&self, key: &str) -> [f32; N] {
        let mut o = [0.0; N];
        if let Some(PropValue::Floats(v)) = self.get(key) { for (a, b) in o.iter_mut().zip(v) { *a = *b as f32; } }
        o
    }
    /// A flag-set enum such as `delimit={'MATERIAL'}`; a single string counts as a set of one.
    pub fn flags(&self, key: &str) -> Vec<&str> { match self.get(key) { Some(PropValue::Strs(v)) => v.iter().map(|s| s.as_str()).collect(), Some(PropValue::Str(s)) => vec![s], _ => vec![] } }
    pub fn object(&self, key: &str) -> Option<Id<Object>> { match self.get(key)?.as_ref()? { DataRef::Object(i) => Some(i), _ => None } }
}
