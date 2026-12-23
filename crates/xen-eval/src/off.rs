//! Stands where physics would be in a build without it (Xen3D Lite): a modifier that needs it says so by name.
use crate::*;
use std::collections::HashMap;
fn no<T>(what: &str) -> Result<T> { Err(XenError::unsupported(format!("{what}: physics is not part of Xen3D Lite"))) }
pub mod fluid { use super::*; pub fn volumes(_: &Frame, _: Id<Object>) -> Option<Arc<Vec<VolumeGrid>>> { None } }
pub mod psys {
    use super::*;
    pub fn show(f: &mut Frame, id: Id<Object>, _: Mat4, _: bool, _: &HashMap<Id<Object>, Made>, _: &mut Vec<EvalInstance>) -> Result<()> {
        let e = XenError::unsupported(format!("particles of '{}': physics is not part of Xen3D Lite", f.object(id)?.name)); if !f.lenient { return Err(e); } f.report.problems.push(e.to_string()); Ok(())
    }
    pub fn copies(_: &Frame, _: Id<Object>, _: &Modifier, _: &Mesh) -> Result<Option<Mesh>> { no("PARTICLE_INSTANCE") }
    pub fn explode(_: &Frame, _: Id<Object>, _: &Modifier, _: &Mesh) -> Result<Option<Mesh>> { no("EXPLODE") }
}
pub mod sim {
    use super::*;
    pub fn is_sim(m: &Modifier) -> bool { matches!(m.kind.as_str(), "CLOTH" | "SOFT_BODY" | "FLUID" | "DYNAMIC_PAINT" | "PARTICLE_SYSTEM") }
    pub fn needs(_: &Frame, _: Id<Object>, _: &Modifier) -> Vec<Id<Object>> { vec![] }
    pub fn modifier(_: &Frame, _: Id<Object>, m: &Modifier, _: &Made, _: &HashMap<Id<Object>, Made>) -> Result<Option<Made>> { no(&m.kind) }
}
