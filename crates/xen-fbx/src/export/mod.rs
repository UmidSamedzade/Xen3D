//! Binary FBX export with `export_scene.fbx`'s options and axis conventions.
mod anim;
mod scene;
mod writer;

use crate::math;
use std::path::Path;
use xen_core::{Document, EvalScene, Id, Object, Result, XenError};

/// `export_scene.fbx`'s options, with its names and defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct FbxExport {
    pub object_types: Vec<String>,
    pub global_scale: f32,
    pub apply_unit_scale: bool,
    pub apply_scale_options: String,
    pub axis_forward: String,
    pub axis_up: String,
    pub use_space_transform: bool,
    pub bake_space_transform: bool,
    pub use_mesh_modifiers: bool,
    pub mesh_smooth_type: String,
    pub colors_type: String,
    pub use_triangles: bool,
    pub use_tspace: bool,
    pub use_subsurf: bool,
    pub use_mesh_edges: bool,
    pub use_custom_props: bool,
    pub add_leaf_bones: bool,
    pub primary_bone_axis: String,
    pub secondary_bone_axis: String,
    pub use_armature_deform_only: bool,
    pub armature_nodetype: String,
    pub bake_anim: bool,
    pub bake_anim_use_all_actions: bool,
    pub bake_anim_step: f32,
    pub bake_anim_simplify_factor: f32,
    pub path_mode: String,
    pub embed_textures: bool,
    /// With several clips on one armature, bones that a clip does not key are at rest in it instead of where they stand now.
    pub reset_pose: bool,
}

impl Default for FbxExport {
    fn default() -> Self {
        Self {
            object_types: ["EMPTY", "CAMERA", "LIGHT", "ARMATURE", "MESH", "OTHER"].map(String::from).to_vec(), global_scale: 1.0, apply_unit_scale: true,
            apply_scale_options: "FBX_SCALE_NONE".into(), axis_forward: "-Z".into(), axis_up: "Y".into(), use_space_transform: true, bake_space_transform: false,
            use_mesh_modifiers: true, mesh_smooth_type: "OFF".into(), colors_type: "SRGB".into(), use_triangles: false, use_tspace: false, use_subsurf: false, use_mesh_edges: false,
            use_custom_props: false, add_leaf_bones: true, primary_bone_axis: "Y".into(), secondary_bone_axis: "X".into(), use_armature_deform_only: false,
            armature_nodetype: "NULL".into(), bake_anim: true, bake_anim_use_all_actions: true, bake_anim_step: 1.0, bake_anim_simplify_factor: 1.0, path_mode: "AUTO".into(), embed_textures: false, reset_pose: false,
        }
    }
}

impl FbxExport {
    fn check(&self) -> Result<()> {
        if self.use_mesh_edges { return Err(XenError::unsupported("export_scene.fbx option 'use_mesh_edges'; leave it off")); }
        let choice = |v: &str, name: &str, among: &[&str]| if among.contains(&v) { Ok(()) } else { Err(XenError::unsupported(format!("export_scene.fbx {name} '{v}'; use one of {}", among.join(", ")))) };
        choice(&self.armature_nodetype, "armature_nodetype", &["NULL"])?;
        choice(&self.mesh_smooth_type, "mesh_smooth_type", &["OFF", "FACE", "EDGE"])?;
        choice(&self.apply_scale_options, "apply_scale_options", &["FBX_SCALE_NONE", "FBX_SCALE_UNITS", "FBX_SCALE_CUSTOM", "FBX_SCALE_ALL"])?;
        choice(&self.colors_type, "colors_type", &["NONE", "SRGB", "LINEAR"])?;
        choice(&self.path_mode, "path_mode", &["AUTO", "ABSOLUTE", "RELATIVE", "STRIP", "COPY"])?;
        for (v, name) in [(&self.primary_bone_axis, "primary_bone_axis"), (&self.secondary_bone_axis, "secondary_bone_axis"), (&self.axis_forward, "axis_forward"), (&self.axis_up, "axis_up")] {
            if math::axis(v).is_none() { return Err(XenError::invalid(format!("{name} '{v}' is not one of X, Y, Z, -X, -Y, -Z"))); }
        }
        if self.primary_bone_axis.trim_start_matches('-') == self.secondary_bone_axis.trim_start_matches('-') { return Err(XenError::invalid("primary_bone_axis and secondary_bone_axis must be different axes")); }
        if self.axis_forward.trim_start_matches('-') == self.axis_up.trim_start_matches('-') { return Err(XenError::invalid("axis_forward and axis_up must be different axes")); }
        if !(self.global_scale.is_finite() && self.global_scale > 0.0) { return Err(XenError::invalid("global_scale must be a positive number")); }
        if !(self.bake_anim_step.is_finite() && self.bake_anim_step >= 0.01) { return Err(XenError::invalid("bake_anim_step must be at least 0.01 frames")); }
        if !(self.bake_anim_simplify_factor.is_finite() && self.bake_anim_simplify_factor >= 0.0) { return Err(XenError::invalid("bake_anim_simplify_factor must be 0 or more")); }
        Ok(())
    }
}

/// Writes `objects` (all of the scene's when empty) and returns what is missing in the file, which appears whole or not at all.
pub fn export(doc: &Document, eval: &EvalScene, objects: &[Id<Object>], path: impl AsRef<Path>, opt: &FbxExport) -> Result<Vec<String>> {
    let path = path.as_ref();
    opt.check()?; eval.sound(objects).map_err(|e| XenError::file(path, e))?;
    let (top, notes) = scene::build(doc, eval, objects, path, opt)?;
    let bytes = writer::encode(&top);
    if bytes.len() > u32::MAX as usize { return Err(XenError::unsupported("an FBX 7.4 file over 4 GB; export fewer objects at a time")); }
    let tmp = path.with_extension("fbx.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| XenError::file(path, e))?;
    std::fs::rename(&tmp, path).map_err(|e| XenError::file(path, e))?; Ok(notes)
}
