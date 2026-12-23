//! Blender's mesh modifiers. `apply` runs one from its properties; each also has a typed function of its own.
//! Behaviour follows Blender 5.2's manual and its measured output (tests/fixtures); none of its source is used.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting)] // several short statements share a line here
#![allow(clippy::needless_range_loop, clippy::type_complexity, clippy::too_many_arguments, clippy::chunks_exact_to_as_chunks, clippy::filter_map_bool_then)]
pub mod bevel;
pub mod copy;
pub mod data;
pub mod decimate;
pub mod deform;
pub mod fields;
pub mod remesh;
pub mod shade;
pub mod shell;
pub mod subsurf;
pub mod texture;
pub mod bound;
pub mod multires;
pub mod ocean;
pub mod skin;
pub mod timed;
pub mod util;
pub mod volume;
pub mod walls;

use std::sync::Arc;
use xen_core::*;

/// What a modifier may ask about the rest of the document.
pub trait ModCtx {
    /// Another object's evaluated mesh, and the matrix from its space to this object's.
    fn object_mesh(&self, id: Id<Object>) -> Result<(Arc<Mesh>, Mat4)>;
    /// True for renders: render levels are used.
    fn render(&self) -> bool;
    /// World matrix of any object.
    fn object_matrix(&self, id: Id<Object>) -> Mat4;
    /// Needed by modifiers that read curves.
    fn document(&self) -> Option<&Document> { None }
    /// World matrix of the object being modified.
    fn own_matrix(&self) -> Mat4 { Mat4::IDENTITY }
    /// Another object's grids. With `object_mesh`, which tells where it is.
    fn object_volumes(&self, _id: Id<Object>) -> Result<Arc<Vec<VolumeGrid>>> { Err(XenError::unsupported("volumes here")) }
    /// The frame, for what moves by itself.
    fn frame(&self) -> f32 { self.document().map_or(1.0, |d| d.scene.frame) }
    /// A pose bone's matrix in its armature's space.
    fn bone_matrix(&self, _id: Id<Object>, _bone: &str) -> Option<Mat4> { None }
    /// The object's points before any modifier, for CORRECTIVE_SMOOTH's rest_source ORCO; None: the points it is given.
    fn original_positions(&self) -> Option<Vec<Vec3>> { None }
}

/// Settings in which `bind` keeps the shapes at binding: this mesh's points and the target's, in this object's space.
pub const BIND_REST: &str = "bind_rest";
pub const BIND_TARGET: &str = "bind_target";
/// Binds a CORRECTIVE_SMOOTH or SURFACE_DEFORM modifier to the shapes as they are now. `m`: the mesh that reaches the modifier.
pub fn bind(m: &Mesh, modifier: &mut Modifier, ctx: &dyn ModCtx) -> Result<()> {
    let flat = |p: &[Vec3]| PropValue::Floats(p.iter().flat_map(|p| p.to_array()).map(|x| x as f64).collect()); let p = &mut modifier.props;
    match modifier.kind.as_str() {
        "CORRECTIVE_SMOOTH" => { p.set("rest_source", "BIND")?; p.set_raw(BIND_REST, flat(&m.positions)); p.set_raw("is_bind", true); }
        "SURFACE_DEFORM" => { let id = p.object("target").ok_or_else(|| XenError::invalid("SURFACE_DEFORM needs a target to bind to"))?; let (t, mat) = ctx.object_mesh(id)?; if t.faces_len() == 0 { return Err(XenError::invalid("the SURFACE_DEFORM target has no faces")); }
            let q: Vec<Vec3> = t.positions.iter().map(|x| mat.transform_point3(*x)).collect(); p.set_raw(BIND_REST, flat(&m.positions)); p.set_raw(BIND_TARGET, flat(&q)); p.set_raw("is_bound", true); }
        "MESH_DEFORM" => { let id = p.object("object").ok_or_else(|| XenError::invalid("MESH_DEFORM needs a cage to bind to"))?; let (t, mat) = ctx.object_mesh(id)?; let q: Vec<Vec3> = t.positions.iter().map(|x| mat.transform_point3(*x)).collect(); p.set_raw(BIND_REST, flat(&m.positions)); p.set_raw(BIND_TARGET, flat(&q)); p.set_raw("is_bound", true); }
        "LAPLACIANDEFORM" => { if p.str("vertex_group").is_empty() { return Err(XenError::invalid("LAPLACIANDEFORM needs a vertex group of anchors")); } p.set_raw(BIND_REST, flat(&m.positions)); p.set_raw("is_bind", true); }
        k => return Err(XenError::invalid(format!("a {k} modifier is not bound to anything"))),
    }
    Ok(())
}

pub const KINDS: &[&str] = &["ARRAY", "BEVEL", "DATA_TRANSFER", "DECIMATE", "EDGE_SPLIT", "MASK", "MIRROR", "NORMAL_EDIT", "UV_PROJECT", "UV_WARP", "VERTEX_WEIGHT_EDIT", "VERTEX_WEIGHT_MIX", "VERTEX_WEIGHT_PROXIMITY", "WEIGHTED_NORMAL", "CAST", "LATTICE", "HOOK", "VOLUME_TO_MESH", "BUILD", "MESH_CACHE", "SKIN", "OCEAN", "MULTIRES", "MESH_DEFORM", "LAPLACIANDEFORM", "WARP", "WAVE", "CORRECTIVE_SMOOTH", "CURVE", "DISPLACE", "LAPLACIANSMOOTH", "SHRINKWRAP", "REMESH", "SCREW", "SIMPLE_DEFORM", "SMOOTH", "SOLIDIFY", "SUBSURF", "SURFACE_DEFORM", "TRIANGULATE", "WELD", "WIREFRAME"];
/// True for every kind `apply` runs.
pub fn supported(kind: &str) -> bool { KINDS.contains(&kind) }

/// `apply`, with warnings about results that are valid but probably not what was meant, such as a bevel that its clamp made much narrower.
pub fn apply_report(m: &Mesh, modifier: &Modifier, ctx: &dyn ModCtx) -> Result<(Mesh, Vec<String>)> {
    if modifier.kind != "BEVEL" { return Ok((apply(m, modifier, ctx)?, vec![])); }
    let (o, r) = bevel::bevel_report(m, &bevel::BevelParams::from_props(&modifier.props)?)?; Ok((o, r.warning().into_iter().collect()))
}

/// Settings that would change Blender's result but do nothing here are errors, not surprises.
fn refuse_ignored(kind: &str, p: &PropBag, ctx: &dyn ModCtx) -> Result<()> {
    let bad = match kind {
        "DATA_TRANSFER" => if p.f32("ray_radius") > 0.0 { Some("ray_radius") } else if p.f32("islands_precision") > 0.0 { Some("islands_precision") } else { ["uv", "vcol_loop", "vcol_vert", "vgroup"].iter().flat_map(|l| [(format!("layers_{l}_select_src"), "ALL"), (format!("layers_{l}_select_dst"), "NAME")]).find(|(k, d)| !matches!(p.str(k), v if v.is_empty() || v == *d)).map(|_| "choosing layers (all go by name)") },
        "SUBSURF" => (ctx.render() && p.bool("use_adaptive_subdivision")).then_some("use_adaptive_subdivision"),
        _ => None,
    };
    bad.map_or(Ok(()), |b| Err(XenError::unsupported(format!("{kind}: {b}"))))
}

/// Runs one modifier. BOOLEAN, ARMATURE and NODES are xen-eval's.
pub fn apply(m: &Mesh, modifier: &Modifier, ctx: &dyn ModCtx) -> Result<Mesh> {
    let p = &modifier.props; refuse_ignored(&modifier.kind, p, ctx)?;
    match modifier.kind.as_str() {
        "BEVEL" => bevel::bevel(m, &bevel::BevelParams::from_props(p)?),
        "SMOOTH" => deform::smooth_from(m, p),
        "LAPLACIANSMOOTH" => deform::laplacian(m, p),
        "CORRECTIVE_SMOOTH" => deform::corrective_from(m, p, ctx),
        "SIMPLE_DEFORM" => deform::simple_deform(m, p, ctx),
        "LATTICE" => fields::lattice(m, p, ctx),
        "HOOK" => fields::hook(m, p, ctx),
        "WARP" => fields::warp(m, p, ctx),
        "WAVE" => fields::wave(m, p, ctx),
        "MESH_DEFORM" => bound::mesh_deform(m, p, ctx),
        "LAPLACIANDEFORM" => bound::laplacian_deform(m, p),
        "MULTIRES" => multires::multires(m, p, ctx),
        "OCEAN" => ocean::ocean(m, p, ctx),
        "SKIN" => skin::skin(m, p),
        "BUILD" => timed::build(m, p, ctx),
        "MESH_CACHE" => timed::cache(m, p, ctx),
        "VOLUME_TO_MESH" => volume::to_mesh(m, p, ctx),
        "CAST" => deform::cast(m, p, ctx),
        "DISPLACE" => deform::displace(m, p, ctx),
        "SHRINKWRAP" => deform::shrinkwrap(m, p, ctx),
        "SURFACE_DEFORM" => deform::surface_deform_from(m, p, ctx),
        "CURVE" => deform::curve_deform(m, p, ctx),
        "WEIGHTED_NORMAL" => shade::weighted_normal_from(m, p),
        "NORMAL_EDIT" => shade::normal_edit(m, p, ctx),
        "EDGE_SPLIT" => shade::edge_split(m, p.bool("use_edge_angle").then(|| p.f32("split_angle")), p.bool("use_edge_sharp")),
        "MASK" => data::mask_from(m, p),
        "VERTEX_WEIGHT_EDIT" => data::weight_edit(m, p, ctx),
        "VERTEX_WEIGHT_MIX" => data::weight_mix(m, p, ctx),
        "VERTEX_WEIGHT_PROXIMITY" => data::weight_proximity(m, p, ctx),
        "UV_WARP" => data::uv_warp(m, p, ctx),
        "UV_PROJECT" => data::uv_project(m, p, ctx),
        "DATA_TRANSFER" => data::data_transfer(m, p, ctx),
        "ARRAY" => copy::array(m, p, ctx),
        "DECIMATE" => decimate::decimate(m, p),
        "MIRROR" => copy::mirror(m, p, ctx),
        "REMESH" => remesh::from_props(m, p),
        "SCREW" => copy::screw(m, p, ctx),
        "TRIANGULATE" => copy::triangulate(m, p),
        "WELD" => copy::weld(m, p),
        "SOLIDIFY" => shell::solidify(m, p),
        "WIREFRAME" => shell::wireframe(m, p),
        "SUBSURF" => subsurf::subsurf(m, &subsurf::SubsurfParams::from_props(p, ctx.render())),
        k => Err(XenError::unsupported(format!("the {k} modifier ('{}')", modifier.name))),
    }
}
