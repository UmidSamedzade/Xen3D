//! What renderers, bakers and exporters read: the document with animation, constraints and modifiers applied (made by xen-eval).
use crate::{block::*, doc::*, mesh::Mesh, pool::Id};
use glam::{Mat4, Vec3};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visibility { pub camera: bool, pub diffuse: bool, pub glossy: bool, pub transmission: bool, pub shadow: bool, pub volume: bool, pub holdout: bool, pub shadow_catcher: bool }
impl Default for Visibility { fn default() -> Self { Self { camera: true, diffuse: true, glossy: true, transmission: true, shadow: true, volume: true, holdout: false, shadow_catcher: false } } }

/// Hair: strand i owns points offsets[i]..offsets[i + 1].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strands { pub offsets: Vec<u32>, pub points: Vec<Vec3>, pub radii: Vec<f32>, pub material: Option<Id<Material>>, /// Surface UV at each strand's root, or empty.
    pub root_uv: Vec<glam::Vec2> }

#[derive(Clone, Debug)]
pub struct EvalInstance {
    pub object: Id<Object>,
    /// Modifiers applied, local space.
    pub mesh: Arc<Mesh>,
    pub strands: Option<Arc<Strands>>,
    pub matrix: Mat4,
    /// By slot, object overrides resolved.
    pub materials: Vec<Option<Id<Material>>>,
    pub visibility: Visibility,
    pub hide_render: bool,
    pub random: f32,
    pub more: More,
}
#[derive(Clone, Debug)]
pub struct EvalLight { pub object: Id<Object>, pub light: Light, pub matrix: Mat4, pub visibility: Visibility, pub hide_render: bool, pub more: More }
#[derive(Clone, Debug)]
pub struct EvalCamera { pub object: Id<Object>, pub camera: Camera, pub matrix: Mat4, /// Metres from the camera, from dof.focus_object or focus_distance; None: no depth of field.
    pub focus: Option<f32>, pub motion: Option<Motion> }
/// Materials, worlds and node groups are owned copies, since drivers may change socket values.
#[derive(Clone, Debug)]
pub struct EvalScene { pub frame: f32, pub instances: Vec<EvalInstance>, pub lights: Vec<EvalLight>, pub camera: Option<EvalCamera>, pub doc: Arc<Document> }
impl EvalScene {
    /// What exporters ask first: whether the meshes of these objects, as made and with their modifiers, are fit for a file.
    pub fn sound(&self, objects: &[Id<Object>]) -> crate::Result<()> {
        self.doc.sound(Some(objects))?; let wanted: std::collections::HashSet<_> = objects.iter().copied().collect(); let mut seen = std::collections::HashSet::new();
        for i in self.instances.iter().filter(|i| wanted.contains(&i.object)) {
            let name = || self.doc.objects.get(i.object).map(|o| o.name.clone()).unwrap_or_default();
            if !i.matrix.is_finite() { return Err(crate::doc::damaged(&name(), "its transform is not finite")); }
            if seen.insert(Arc::as_ptr(&i.mesh)) { i.mesh.sound().map_err(|e| crate::doc::damaged(&name(), &format!("after its modifiers {e}")))?; }
        }
        Ok(())
    }
}
