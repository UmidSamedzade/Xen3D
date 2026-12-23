//! Compiling the fixed kernels ahead of time. Drivers take many seconds for them once a machine; afterwards they come from the disk.
use crate::ctx::cache_dir;
use std::{hash::{DefaultHasher, Hash, Hasher}, path::PathBuf, sync::Arc};
use xen_core::{EvalCamera, EvalInstance, EvalLight, EvalScene, Document, Mat4, Mesh, ObjectData, PropValue, Result, Vec3, XenError};
use xen_render::{Pass, RenderOptions};

/// Exists once `prepare` has gone through for these very kernels.
fn mark() -> Option<PathBuf> {
    let mut h = DefaultHasher::new();
    for s in [super::prelude(super::Traits::PLAIN).as_str(), include_str!("state.wgsl"), include_str!("inside.wgsl"), include_str!("passes.wgsl"), include_str!("kernels.wgsl"), include_str!("host.wgsl"), include_str!("subsurface.wgsl"), include_str!("shade.wgsl"), &xen_shade::wgsl::bsdf_wgsl(u64::MAX), &xen_shade::wgsl::library_wgsl(&["c_principled"])] { s.hash(&mut h); }
    Some(cache_dir()?.join(format!("prepared-{:016x}", h.finish())))
}

/// Whether `prepare` has run on this machine, so that a render starts at once. Reads one file; does not open the GPU.
pub fn ready() -> bool { mark().is_some_and(|m| m.exists()) }

/// Compiles what nearly every render needs and keeps it on disk: 10 to 30 seconds the first time, one or two after that.
/// Meant for a process in the background, while renders use the CPU.
pub fn prepare() -> Result<()> {
    let base = RenderOptions { width: 16, height: 16, samples: 1, denoise: false, ..Default::default() };
    super::render(&scene(0.0)?, &base, &|_| true)?;
    super::render(&scene(0.2)?, &RenderOptions { denoise: true, ..base.clone() }, &|_| true)?;
    // The pass keeps the steps of a bounce apart, as lights with nodes do.
    super::render(&scene(0.0)?, &RenderOptions { passes: vec![Pass::Combined, Pass::Ao], ..base }, &|_| true)?;
    let m = mark().ok_or_else(|| XenError::unsupported("keeping compiled GPU programs: this user has no cache folder; set XEN3D_CACHE_DIR"))?;
    if let Some(d) = m.parent() { std::fs::create_dir_all(d).map_err(|e| XenError::invalid(format!("the folder {} cannot be made: {e}", d.display())))?; }
    std::fs::write(&m, "").map_err(|e| XenError::invalid(format!("{} cannot be written: {e}", m.display())))
}

/// One triangle, a lamp and a camera above it.
fn scene(subsurface: f32) -> Result<EvalScene> {
    let mut d = Document::new(); let mat = d.new_material("M");
    if let Some(n) = d.materials.get_mut(mat).and_then(|m| m.tree.nodes.get_mut("Principled BSDF")) { n.set_input("Subsurface Weight", PropValue::Float(subsurface as _))?; }
    let mut m = Mesh::from_polygons("T", vec![Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), Vec3::Y], &[], vec![[0u32, 1, 2]])?; m.materials = vec![Some(mat)];
    let m = d.add_mesh(m); let o = d.add_object("T", ObjectData::Mesh(m)); let l = d.new_light("L", "POINT")?; let lo = d.add_object("L", ObjectData::Light(l)); let c = d.new_camera("C"); let co = d.add_object("C", ObjectData::Camera(c)); let up = Mat4::from_translation(Vec3::Z * 3.0);
    let missing = || XenError::invalid("the scene for preparing the GPU is incomplete");
    let instances = vec![EvalInstance { more: Default::default(), object: o, mesh: d.mesh(m).ok_or_else(missing)?.clone(), matrix: Mat4::IDENTITY, materials: vec![Some(mat)], strands: None, visibility: Default::default(), hide_render: false, random: 0.0 }];
    let lights = vec![EvalLight { more: Default::default(), object: lo, light: d.lights.get(l).ok_or_else(missing)?.clone(), matrix: up, visibility: Default::default(), hide_render: false }]; let camera = Some(EvalCamera { motion: None, object: co, camera: d.cameras.get(c).ok_or_else(missing)?.clone(), matrix: up, focus: None });
    Ok(EvalScene { frame: 1.0, instances, lights, camera, doc: Arc::new(d) })
}
