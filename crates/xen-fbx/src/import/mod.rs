mod anim;
mod geometry;
mod material;
mod object;
mod rig;
mod tree;

use crate::math;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use xen_core::glam::{DMat4, DVec3};
use xen_core::{Document, Id, Object, Result, XenError};

/// `import_scene.fbx`'s options, with its names and defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct FbxImport {
    pub use_manual_orientation: bool,
    pub global_scale: f32,
    pub bake_space_transform: bool,
    pub use_custom_normals: bool,
    pub colors_type: String,
    pub use_image_search: bool,
    pub use_alpha_decals: bool,
    pub decal_offset: f32,
    pub use_anim: bool,
    pub anim_offset: f32,
    pub use_subsurf: bool,
    pub use_custom_props: bool,
    pub use_custom_props_enum_as_string: bool,
    pub ignore_leaf_bones: bool,
    pub force_connect_children: bool,
    pub automatic_bone_orientation: bool,
    pub primary_bone_axis: String,
    pub secondary_bone_axis: String,
    pub use_prepost_rot: bool,
    pub axis_forward: String,
    pub axis_up: String,
    pub mtl_name_collision_mode: String,
}

impl Default for FbxImport {
    fn default() -> Self {
        Self {
            use_manual_orientation: false, global_scale: 1.0, bake_space_transform: false, use_custom_normals: true, colors_type: "SRGB".into(),
            use_image_search: true, use_alpha_decals: false, decal_offset: 0.0, use_anim: true, anim_offset: 1.0, use_subsurf: false, use_custom_props: true,
            use_custom_props_enum_as_string: true, ignore_leaf_bones: false, force_connect_children: false, automatic_bone_orientation: false,
            primary_bone_axis: "Y".into(), secondary_bone_axis: "X".into(), use_prepost_rot: true, axis_forward: "-Z".into(), axis_up: "Y".into(),
            mtl_name_collision_mode: "MAKE_UNIQUE".into(),
        }
    }
}

impl FbxImport {
    fn check(&self) -> Result<()> {
        for (on, name) in [(self.use_alpha_decals, "use_alpha_decals"), (self.decal_offset != 0.0, "decal_offset")] {
            if on { return Err(XenError::unsupported(format!("import_scene.fbx option '{name}'; leave it at its default"))); }
        }
        if !["NONE", "SRGB", "LINEAR"].contains(&self.colors_type.as_str()) { return Err(XenError::invalid(format!("colors_type '{}' is not one of NONE, SRGB, LINEAR", self.colors_type))); }
        if !["MAKE_UNIQUE", "REFERENCE_EXISTING"].contains(&self.mtl_name_collision_mode.as_str()) { return Err(XenError::invalid(format!("mtl_name_collision_mode '{}' is not one of MAKE_UNIQUE, REFERENCE_EXISTING", self.mtl_name_collision_mode))); }
        if !self.global_scale.is_finite() || self.global_scale <= 0.0 { return Err(XenError::invalid("global_scale must be a positive number")); }
        for (v, name) in [(&self.primary_bone_axis, "primary_bone_axis"), (&self.secondary_bone_axis, "secondary_bone_axis"), (&self.axis_forward, "axis_forward"), (&self.axis_up, "axis_up")] {
            if math::axis(v).is_none() { return Err(XenError::invalid(format!("{name} '{v}' is not one of X, Y, Z, -X, -Y, -Z"))); }
        }
        if self.primary_bone_axis.trim_start_matches('-') == self.secondary_bone_axis.trim_start_matches('-') { return Err(XenError::invalid("primary_bone_axis and secondary_bone_axis must be different axes")); }
        if self.use_manual_orientation && self.axis_forward.trim_start_matches('-') == self.axis_up.trim_start_matches('-') { return Err(XenError::invalid("axis_forward and axis_up must be different axes")); }
        Ok(())
    }
}

/// Adds the file's scene to the document and returns the new objects.
pub fn import(doc: &mut Document, path: impl AsRef<Path>, opt: &FbxImport) -> Result<Vec<Id<Object>>> {
    let path: PathBuf = path.as_ref().into();
    opt.check()?;
    let data = std::fs::read(&path).map_err(|e| XenError::file(&path, e))?;
    // Everything is built into a copy, so a failure leaves the caller's document untouched.
    let mut work = doc.clone();
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut work, &path, &data, opt)))
        .unwrap_or_else(|_| Err(XenError::file(&path, "the file is damaged (the importer could not make sense of it)")))?;
    *doc = work;
    Ok(out)
}

fn run(doc: &mut Document, path: &Path, data: &[u8], opt: &FbxImport) -> Result<Vec<Id<Object>>> {
    let scene = load(data, path)?;
    let mut tree = tree::Tree::build(&scene, opt)?;
    tree.drop_unconnected(&scene);
    let materials = material::import(doc, &scene, path, opt)?;
    let meshes = geometry::import(doc, &scene, &tree, &materials, opt)?;
    let mut made = object::create(doc, &scene, &mut tree, &meshes, opt)?;
    rig::build(doc, &scene, &mut tree, opt, &mut made)?;
    anim::set_frame_rate(doc, &scene);
    if opt.use_anim { anim::import(doc, &scene, &tree, opt, &made)?; }
    Ok(made.objects)
}

pub(crate) fn load(data: &[u8], path: &Path) -> Result<ufbx::SceneRoot> {
    if data.is_empty() { return Err(XenError::file(path, "the file is empty")); }
    let opts = ufbx::LoadOpts {
        file_format: ufbx::FileFormat::Fbx,
        node_depth_limit: 512,
        ignore_missing_external_files: true,
        ..Default::default()
    };
    ufbx::load_memory(data, opts).map_err(|e| XenError::file(path, format!("not a readable FBX file: {}", &*e.description)))
}

/// What has been made so far, by ufbx node index or bone.
#[derive(Default)]
pub(crate) struct Made {
    pub objects: Vec<Id<Object>>,
    pub node_object: HashMap<usize, Id<Object>>,
    /// Bone node -> (armature object, bone name).
    pub node_bone: HashMap<usize, (Id<Object>, String)>,
}

pub(crate) fn prop_vec3(p: &ufbx::Props, name: &str, default: DVec3) -> DVec3 {
    ufbx::find_prop(p, name).map(|p| DVec3::new(p.value_vec4.x, p.value_vec4.y, p.value_vec4.z)).filter(|v| v.is_finite()).unwrap_or(default)
}
pub(crate) fn prop_num(p: &ufbx::Props, name: &str) -> Option<f64> { ufbx::find_prop(p, name).map(|p| p.value_vec4.x).filter(|v| v.is_finite()) }
pub(crate) fn prop_int(p: &ufbx::Props, name: &str, default: i64) -> i64 { ufbx::find_prop(p, name).map(|p| p.value_int).unwrap_or(default) }

/// The scene-level matrix Blender puts on root objects: units and axes.
pub(crate) fn global_matrix(scene: &ufbx::Scene, opt: &FbxImport) -> DMat4 {
    let p = &scene.settings.props;
    let unit = prop_num(p, "UnitScaleFactor").filter(|u| *u > 0.0).unwrap_or(1.0);
    let scale = opt.global_scale as f64 * unit / 100.0;
    let file_axis = |name: &str, sign: &str, default: usize| {
        let i = prop_int(p, name, default as i64);
        let i = if (0..3).contains(&i) { i as usize } else { default };
        [DVec3::X, DVec3::Y, DVec3::Z][i] * if prop_int(p, sign, 1) < 0 { -1.0 } else { 1.0 }
    };
    let (forward, up) = if opt.use_manual_orientation {
        (math::axis(&opt.axis_forward).unwrap_or(DVec3::NEG_Z), math::axis(&opt.axis_up).unwrap_or(DVec3::Y))
    } else {
        let (up, front) = (file_axis("UpAxis", "UpAxisSign", 1), file_axis("FrontAxis", "FrontAxisSign", 2));
        if up.dot(front).abs() > 0.5 { (DVec3::NEG_Z, DVec3::Y) } else { (-front, up) }
    };
    DMat4::from_scale(DVec3::splat(scale)) * math::to_blender_axes(forward, up)
}
