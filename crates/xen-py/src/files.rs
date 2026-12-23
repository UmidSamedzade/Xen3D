//! Files, rendering, baking, UV tools, search trees.
use crate::{bridge::work, doc::*, mesh::*, mu};
use numpy::{IntoPyArray, PyArrayMethods};
use pyo3::{exceptions::*, prelude::*, types::*};
use std::{path::Path, sync::Mutex};
use xen_core::*;

fn is_blend(p: &str) -> bool { Path::new(p).extension().is_some_and(|e| e.to_string_lossy().to_lowercase().starts_with("blend")) }
/// Opens .xen or .blend; returns the document and what a .blend held that is not supported.
#[pyfunction] fn doc_open(py: Python<'_>, path: &str) -> PyResult<(Doc, Vec<String>)> {
    py.detach(|| if is_blend(path) { xen_blend::load(path) } else { xen_io::xen::load(path).map(|d| (d, vec![])) }).map(|(d, n)| (Doc::from_document(d), n)).map_err(err)
}
#[pyfunction] fn doc_save(d: &Bound<'_, Doc>, path: &str) -> PyResult<()> { let doc = d.get().read().doc.clone(); d.py().detach(|| xen_io::xen::save(&doc, path)).map_err(err) }
#[pyfunction] fn doc_to_bytes<'p>(d: &Bound<'p, Doc>) -> PyResult<Bound<'p, PyBytes>> { let doc = d.get().read().doc.clone(); let b = d.py().detach(|| xen_io::xen::to_bytes(&doc)).map_err(err)?; Ok(PyBytes::new(d.py(), &b)) }
#[pyfunction] fn doc_from_bytes(py: Python<'_>, b: Vec<u8>) -> PyResult<Doc> { py.detach(|| xen_io::xen::from_bytes(&b)).map(Doc::from_document).map_err(err) }

// ---- import and export ----
/// Copies the options that were given into the fields of the same name.
macro_rules! opts { ($kw:expr, $o:expr, axes: $($a:ident)*; $($f:ident)*) => { $(if let Some(v) = $kw.get_item(stringify!($a))? { $o.$a = v.extract::<String>()?.parse().map_err(err)?; })* $(if let Some(v) = $kw.get_item(stringify!($f))? { $o.$f = v.extract()?; })* } }
/// Returns the new objects. `kind`: obj, ply, stl, gltf, fbx.
#[pyfunction] fn import_file(d: &Bound<'_, Doc>, kind: &str, path: &str, kw: &Bound<'_, PyDict>) -> PyResult<Vec<i64>> {
    let mut doc = d.get().read().doc.clone(); let py = d.py();
    let ids = match kind {
        "obj" => { let mut o = xen_io::obj::ObjImport::default(); opts!(kw, o, axes: forward_axis up_axis; global_scale clamp_size use_split_objects use_split_groups import_vertex_groups validate_meshes mtl_name_collision_mode); py.detach(|| xen_io::obj::import(&mut doc, path, &o)) }
        "ply" => { let mut o = xen_io::ply::PlyImport::default(); opts!(kw, o, axes: forward_axis up_axis; global_scale use_scene_unit merge_verts import_attributes); py.detach(|| xen_io::ply::import(&mut doc, path, &o)) }
        "stl" => { let mut o = xen_io::stl::StlImport::default(); opts!(kw, o, axes: forward_axis up_axis; global_scale use_scene_unit use_facet_normal use_mesh_validate); py.detach(|| xen_io::stl::import(&mut doc, path, &o)) }
        "gltf" => { let mut o = xen_io::gltf::GltfImport::default(); opts!(kw, o, axes: ; import_pack_images merge_vertices guess_original_bind_pose import_merge_material_slots import_scene_extras); py.detach(|| xen_io::gltf::import(&mut doc, path, &o)) }
        "fbx" => { let mut o = xen_fbx::FbxImport::default(); opts!(kw, o, axes: ; use_manual_orientation global_scale bake_space_transform use_custom_normals colors_type use_image_search use_alpha_decals decal_offset use_anim anim_offset use_subsurf use_custom_props use_custom_props_enum_as_string ignore_leaf_bones force_connect_children automatic_bone_orientation primary_bone_axis secondary_bone_axis use_prepost_rot axis_forward axis_up mtl_name_collision_mode); py.detach(|| xen_fbx::import(&mut doc, path, &o)) }
        k => return Err(err(XenError::unsupported(format!("importing {k} files")))),
    }.map_err(err)?;
    d.get().write().doc = doc; Ok(ids.into_iter().map(|i| handle(DataRef::Object(i))).collect())
}
/// Writes `objects`, or without them all of the scene's. With `seen` among the options the file holds what the scene shows (modifiers applied, hidden objects
/// left out), without it what Blender's operators write. Returns the options it does not know; what the file lacks comes as warnings.
#[pyfunction] fn export_file(d: &Bound<'_, Doc>, kind: &str, path: &str, objects: Option<Vec<i64>>, kw: &Bound<'_, PyDict>) -> PyResult<Vec<String>> {
    let doc = d.get().read().doc.clone(); let ids = objects.map(|l| l.into_iter().map(object_id).collect::<PyResult<Vec<_>>>()).transpose()?; let py = d.py(); let seen = arg(kw, "seen", false)?; let mut known: Vec<&str> = vec!["seen", "render"];
    if !matches!(kind, "obj" | "ply" | "stl" | "fbx" | "gltf") { return Err(err(XenError::unsupported(format!("exporting {kind} files")))); }
    let types: Option<Vec<String>> = kw.get_item("object_types")?.map(|v| v.extract()).transpose()?; let w = xen_eval::Wanted { frame: doc.scene.frame, render: arg(kw, "render", false)?, kind, seen, objects: ids.as_deref(), apply: if kind == "gltf" { arg(kw, "export_apply", seen)? } else { arg(kw, if kind == "fbx" { "use_mesh_modifiers" } else { "apply_modifiers" }, true)? }, skins: arg(kw, "export_skins", true)?, others: types.is_none_or(|t| t.iter().any(|t| t == "OTHER")) };
    let out = py.detach(|| xen_eval::outgoing(&doc, &w)).map_err(err)?; let (eval, ids, mut notes) = (out.eval, out.objects, out.notes);
    macro_rules! take { ($o:expr, axes: $($a:ident)*; $($f:ident)*) => { known.extend([$(stringify!($a),)* $(stringify!($f),)*]); opts!(kw, $o, axes: $($a)*; $($f)*); let l = strange(kw, &known)?; if seen && !l.is_empty() { known.sort_unstable(); known.retain(|k| !matches!(*k, "seen" | "render")); return Err(PyTypeError::new_err(format!("export has no option '{}' for this format; it has: {}", l[0], known.join(", ")))); } } }
    match kind {
        "obj" => { let mut o = xen_io::obj::ObjExport::default(); take!(o, axes: forward_axis up_axis; global_scale apply_modifiers export_uv export_normals export_colors export_materials export_pbr_extensions export_triangulated_mesh export_smooth_groups smooth_group_bitflags export_vertex_groups export_material_groups export_object_groups path_mode decimals one_object); py.detach(|| xen_io::obj::export(&eval, &ids, path, &o)) }
        "ply" => { let mut o = xen_io::ply::PlyExport::default(); take!(o, axes: forward_axis up_axis; global_scale ascii_format apply_modifiers export_uv export_normals); py.detach(|| xen_io::ply::export(&eval, &ids, path, &o)) }
        "stl" => { let mut o = xen_io::stl::StlExport::default(); take!(o, axes: forward_axis up_axis; global_scale ascii_format use_scene_unit apply_modifiers); py.detach(|| xen_io::stl::export(&eval, &ids, path, &o)) }
        "fbx" => { let mut o = xen_fbx::FbxExport { reset_pose: seen, ..Default::default() }; take!(o, axes: ; object_types global_scale apply_unit_scale apply_scale_options axis_forward axis_up use_space_transform bake_space_transform use_mesh_modifiers mesh_smooth_type colors_type use_triangles use_tspace use_subsurf use_mesh_edges use_custom_props add_leaf_bones primary_bone_axis secondary_bone_axis use_armature_deform_only armature_nodetype bake_anim bake_anim_use_all_actions bake_anim_step bake_anim_simplify_factor path_mode embed_textures); py.detach(|| xen_fbx::export(&out.doc, &eval, &ids, path, &o)).map(|n| notes.extend(n)) }
        _ => { let mut o = xen_io::gltf::GltfExport { export_apply: seen, export_rest_position_armature: !seen, meshes: out.meshes, ..Default::default() }; take!(o, axes: ; export_format export_yup export_apply export_texcoords export_normals export_tangents export_materials export_all_vertex_colors export_skins export_def_bones export_all_influences export_influence_nb export_morph export_morph_normal export_animations export_lights export_cameras export_extras export_image_format export_jpeg_quality export_rest_position_armature export_animation_mode export_anim_single_armature export_reset_pose_bones); py.detach(|| xen_io::gltf::export(&eval, &ids, path, &o)).map(|n| notes.extend(n)) }
    }.map_err(err)?;
    crate::bridge::warn(py, &notes)?; strange(kw, &known)
}
fn strange(kw: &Bound<'_, PyDict>, known: &[&str]) -> PyResult<Vec<String>> { Ok(kw.keys().iter().map(|k| k.extract::<String>()).collect::<PyResult<Vec<_>>>()?.into_iter().filter(|k| !known.contains(&k.as_str())).collect()) }

// ---- rendering and baking ----
#[pyfunction] fn gpu_devices(py: Python<'_>) -> Vec<(String, String)> { py.detach(xen_gpu::available).ok().filter(|g| g.ray_query).map(|g| vec![(g.name, "OPTIX".into())]).unwrap_or_default() }
/// Path traces the scene with its own settings (`gpu` None: by the scene's device). Returns linear RGBA (rows bottom to top), the picture through the view transform, and seconds taken.
#[pyfunction]
#[pyo3(signature = (d, samples=None, width=None, height=None, gpu=None))]
#[allow(clippy::type_complexity)]
fn render<'p>(d: &Bound<'p, Doc>, samples: Option<u32>, width: Option<u32>, height: Option<u32>, gpu: Option<bool>) -> PyResult<(Bound<'p, PyAny>, Bound<'p, PyAny>)> {
    crate::bridge::load_images(d); let doc = d.get().read().doc.clone(); let py = d.py(); let view = doc.scene.get("ColorManagedViewSettings").clone(); let dither = doc.scene.get("RenderSettings").f32("dither_intensity");
    let (f, px, notes) = py.detach(|| -> Result<_> {
        let (e, notes) = xen_eval::evaluate_noted(&doc, &xen_eval::EvalOptions { frame: doc.scene.frame, render: true })?; let (mut o, missing) = xen_render::RenderOptions::from_scene(&e).with_passes(&doc); for m in missing { eprintln!("xen3d: the {m} pass is not supported and is left out"); } if let Some(s) = samples { o.samples = s; } if let Some(w) = width { o.width = w; } if let Some(h) = height { o.height = h; }
        // Blender cuts the border's share of the pixels off, it does not round.
        let r = doc.scene.get("RenderSettings"); if o.crop.is_some() { let f = |k: &str, n: u32| (r.f32(k).clamp(0.0, 1.0) * n as f32) as u32; o.crop = Some([f("border_min_x", o.width), f("border_min_y", o.height), f("border_max_x", o.width), f("border_max_y", o.height)]); }
        // On the GPU when asked for and there is one; what it cannot do is said and done on the CPU, whose pictures agree.
        let mut gpu = gpu.unwrap_or_else(|| doc.scene.get("CyclesRenderSettings").str("device") == "GPU");
        if gpu && let Err(e) = xen_gpu::traces() { eprintln!("xen3d: rendering on the CPU: {e}"); gpu = false; }
        let f = if gpu { match xen_gpu::render(&e, &o, &|_| true) { Err(XenError::Unsupported(w)) => { eprintln!("xen3d: rendering on the CPU, because the GPU does not support {w}"); xen_render::render(&e, &o, &|_| true)? } f => f? } } else { xen_render::render(&e, &o, &|_| true)? };
        let px = xen_render::to_display(&f, &view, dither)?; crate::passes::keep(&f, &o, &e); Ok((f, px, notes))
    }).map_err(err)?; crate::bridge::warn(py, &notes.problems)?;
    let shape = [f.height as usize, f.width as usize, 4]; let lin = f.passes.get(&xen_render::Pass::Combined).cloned().unwrap_or_default();
    Ok((lin.into_flattened().into_pyarray(py).reshape(shape)?.into_any(), px.into_flattened().into_pyarray(py).reshape(shape)?.into_any()))
}
/// Raster pictures (rows bottom to top, height x width x 4), one a view, for one upload. A view is a dict: {axis}, {azimuth, elevation, ortho}, {matrix, size, ortho}, {camera: object handle} or {} for the scene's camera.
#[pyfunction] fn preview<'p>(d: &Bound<'p, Doc>, views: Vec<Bound<'p, PyDict>>, kw: &Bound<'p, PyDict>) -> PyResult<Vec<Bound<'p, PyAny>>> {
    use xen_gpu::{camera::{Axis, Framing, View}, preview::{Background, Matcap, PreviewOptions, Style}}; let py = d.py(); crate::bridge::load_images(d); let doc = d.get().read().doc.clone(); let render = arg(kw, "render", false)?; let e = py.detach(|| xen_eval::evaluate(&doc, &xen_eval::EvalOptions { frame: doc.scene.frame, render })).map_err(err)?;
    let bad = |what: &str, v: &str, list: &str| PyValueError::new_err(format!("{what} '{v}' is not one of {list}")); let ids = |k: &str| -> PyResult<Vec<Id<Object>>> { arg(kw, k, Vec::<i64>::new())?.into_iter().map(object_id).collect() }; let mut o = PreviewOptions::default(); let p = PreviewOptions::default();
    o.width = arg(kw, "width", p.width)?; o.height = arg(kw, "height", p.height)?; o.supersample = arg(kw, "supersample", p.supersample)?; o.cavity = arg(kw, "cavity", p.cavity)?; o.outline = arg(kw, "outline", p.outline)?; o.xray = arg(kw, "xray", p.xray)?; o.line_width = arg(kw, "line_width", p.line_width)?; o.show_hidden = arg(kw, "show_hidden", false)?; o.only = ids("only")?;
    let s: String = arg(kw, "style", "solid".into())?; o.style = match s.as_str() { "solid" => Style::Solid, "clay" | "metal" | "zebra" => Style::Matcap, "wire" => Style::Wire, "normals" => Style::Normals, "orientation" => Style::FaceOrientation, "uv" => Style::Uv, "material" => Style::Material, "albedo" => Style::Albedo, "id" => Style::Id, "material_id" => Style::MaterialId, "depth" => Style::Depth, v => return Err(bad("style", v, "solid, clay, metal, zebra, wire, normals, orientation, uv, material, albedo, id, material_id, depth")) }; o.matcap = match s.as_str() { "metal" => Matcap::Metal, "zebra" => Matcap::Zebra, _ => Matcap::Clay };
    for v in arg(kw, "overlays", Vec::<String>::new())? { let l = &mut o.overlays; *(match v.as_str() { "wire" => &mut l.wire, "sharp" => &mut l.sharp, "seam" => &mut l.seam, "open" => &mut l.open, "axes" => &mut l.axes, "grid" => &mut l.grid, "ruler" => &mut l.ruler, "bounds" => &mut l.bounds, "names" => &mut l.names, x => return Err(bad("overlay", x, "wire, sharp, seam, open, axes, grid, ruler, bounds, names")) }) = true; }
    if let Some(b) = kw.get_item("background")? { o.background = if let Ok(c) = b.extract::<[f32; 3]>() { Background::Color(c) } else if b.extract::<String>()? == "transparent" { Background::Transparent } else { Background::Studio }; }
    o.framing = Framing { objects: ids("frame")?, bounds: kw.get_item("bounds")?.map(|b| b.extract::<[[f32; 3]; 2]>()).transpose()?.map(|[a, b]| (a.into(), b.into())), zoom: arg(kw, "zoom", 1.0)? };
    let views = views.iter().map(|v| -> PyResult<View> { Ok(if let Some(a) = v.get_item("axis")? { let a: String = a.extract()?; View::Axis(match a.as_str() { "front" => Axis::Front, "back" => Axis::Back, "right" => Axis::Right, "left" => Axis::Left, "top" => Axis::Top, "bottom" => Axis::Bottom, x => return Err(bad("view", x, "front, back, right, left, top, bottom")) }) } else if let Some(a) = v.get_item("azimuth")? { View::Orbit { azimuth: a.extract()?, elevation: arg(v, "elevation", 20.0)?, ortho: arg(v, "ortho", false)? } } else if let Some(m) = v.get_item("matrix")? { View::Free { matrix: mat4(&m)?, size: arg(v, "size", 40.0)?, ortho: arg(v, "ortho", false)? } }
        else if let Some(c) = v.get_item("camera")? { let id = object_id(c.extract()?)?; let o = doc.objects.get(id).ok_or_else(|| PyReferenceError::new_err("the camera has been removed"))?; let ObjectData::Camera(k) = o.data else { return Err(PyTypeError::new_err(format!("'{}' is not a camera", o.name))) }; View::Camera(Box::new(EvalCamera { motion: None, object: id, matrix: d.get().read().world_of(id), camera: doc.cameras.get(k).cloned().ok_or_else(|| PyReferenceError::new_err("the camera data has been removed"))?, focus: None })) } else { View::SceneCamera }) }).collect::<PyResult<Vec<_>>>()?;
    if o.style == Style::Material && let Some(n) = xen_eval::unshown(&e) { crate::bridge::warn(py, &[n])?; } let px = py.detach(|| xen_gpu::preview::render_views(&e, &views, &o)).map_err(err)?; px.into_iter().map(|p| Ok(p.into_flattened().into_pyarray(py).reshape([o.height as usize, o.width as usize, 4])?.into_any())).collect()
}
/// Writes 8-bit RGBA rows (bottom to top) in the given format.
#[pyfunction] fn write_picture(py: Python<'_>, path: &str, px: &Bound<'_, PyAny>, format: &str, mode: &str, quality: u8) -> PyResult<()> {
    let a = px.extract::<numpy::PyReadonlyArray3<'_, u8>>()?; let s = a.as_array(); let (h, w) = (s.shape()[0], s.shape()[1]); let v: Vec<u8> = s.iter().copied().collect(); let mut i = Image::generated("", 0, 0, [0.0; 4], false); i.width = w as u32; i.height = h as u32; i.pixels = Some(Pixels::U8(v.into()));
    py.detach(|| xen_io::image::save(&i, path, &xen_io::image::SaveOptions { format: format.into(), color_mode: mode.into(), quality, ..Default::default() })).map_err(err)
}
/// Writes linear premultiplied pixels: as they are to EXR and HDR, through the scene's view transform to any 16-bit format.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn write_float_picture(d: &Bound<'_, Doc>, path: &str, px: &Bound<'_, PyAny>, format: &str, mode: &str, depth: u8, codec: &str) -> PyResult<()> {
    let view = d.get().read().doc.scene.get("ColorManagedViewSettings").clone();
    let a = px.extract::<numpy::PyReadonlyArray3<'_, f32>>()?; let s = a.as_array(); let (h, w) = (s.shape()[0], s.shape()[1]); let mut v: Vec<f32> = s.iter().copied().collect(); let mut i = Image::generated("", 0, 0, [0.0; 4], true); i.width = w as u32; i.height = h as u32;
    d.py().detach(|| {
        if matches!(format, "OPEN_EXR" | "OPEN_EXR_MULTILAYER" | "HDR") { (i.colorspace, i.alpha_mode) = ("Linear Rec.709".into(), "PREMUL".into()); }
        else {
            let t = xen_shade::color::View::from_settings(&view)?; (i.colorspace, i.alpha_mode) = ("Non-Color".into(), "STRAIGHT".into());
            for p in v.chunks_exact_mut(4) { let c = glam::Vec3::new(p[0], p[1], p[2]); let q = t.apply(if p[3] > 0.0 { c / p[3].min(1.0) } else { c }); p[..3].copy_from_slice(&q.to_array()); }
        }
        i.pixels = Some(Pixels::F32(v.into()));
        xen_io::image::save(&i, path, &xen_io::image::SaveOptions { format: format.into(), color_mode: mode.into(), color_depth: depth, exr_codec: codec.into(), ..Default::default() })
    }).map_err(err)
}
/// On the GPU when the scene's device is one; what it cannot do is said and done on the CPU, whose maps agree. `clear` None: as the scene says.
fn run_bake(doc: &xen_core::Document, kind: &str, active: Id<Object>, selected: &[Id<Object>], t: &mut xen_render::bake::BakeTarget, uv_map: &str, clear: Option<bool>) -> Result<xen_render::bake::BakeStats> {
    let e = xen_eval::evaluate(doc, &xen_eval::EvalOptions { frame: doc.scene.frame, render: true })?; let mut o = xen_render::bake::BakeOptions::from_scene(&e, kind)?; if !uv_map.is_empty() { o.uv_map = uv_map.into(); } if let Some(c) = clear { o.clear = c; }
    let mut gpu = doc.scene.get("CyclesRenderSettings").str("device") == "GPU"; if gpu && let Err(e) = xen_gpu::traces() { eprintln!("xen3d: baking on the CPU: {e}"); gpu = false; }
    if gpu { match xen_gpu::bake(&e, active, selected, t, &o) { Err(XenError::Unsupported(w)) => eprintln!("xen3d: baking on the CPU, because the GPU does not support {w}"), r => return r } } xen_render::bake::bake(&e, active, selected, t, &o)
}
/// Bakes the document `from` into a picture of the document `d`, which keeps its kind of pixels; what is not baked over stays unless `clear`.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn bake_image(d: &Bound<'_, Doc>, from: &Bound<'_, Doc>, kind: &str, active: i64, selected: Vec<i64>, image: i64, clear: bool, uv_map: &str) -> PyResult<(u64, u64, u64, u64)> {
    use rayon::prelude::*; use xen_core::Pixels; let _ = crate::bridge::image_load(d, image)?; crate::bridge::load_images(from); let doc = from.get().read().doc.clone(); let a = object_id(active)?; let sel = selected.into_iter().map(object_id).collect::<PyResult<Vec<_>>>()?;
    let (size, old, coded, solid) = crate::bridge::image(d, image, |i| Ok(([i.width, i.height], i.pixels.clone(), matches!(i.colorspace.as_str(), "sRGB" | "sRGB OETF"), i.file_channels == 3)))?;
    let (lin, code) = (xen_io::image::srgb_to_linear, xen_io::image::linear_to_srgb); const MIN: usize = 1 << 14;
    let (new, s) = d.py().detach(|| -> Result<_> {
        let mut t = xen_render::bake::BakeTarget::new(size[0], size[1]);
        if !clear { match &old { Some(Pixels::F32(v)) => t.pixels.par_iter_mut().with_min_len(MIN).zip(v.as_chunks::<4>().0).for_each(|(p, q)| *p = if coded { [lin(q[0]), lin(q[1]), lin(q[2]), q[3]] } else { *q }), Some(Pixels::U8(v)) => { let table: Vec<f32> = (0..256).map(|x| { let x = x as f32 / 255.0; if coded { lin(x) } else { x } }).collect(); t.pixels.par_iter_mut().with_min_len(MIN).zip(v.as_chunks::<4>().0).for_each(|(p, q)| *p = [table[q[0] as usize], table[q[1] as usize], table[q[2] as usize], q[3] as f32 / 255.0]); } None => {} } }
        let s = run_bake(&doc, kind, a, &sel, &mut t, uv_map, Some(clear))?; if solid { t.pixels.par_iter_mut().with_min_len(MIN).for_each(|p| p[3] = 1.0); }
        let new = if matches!(old, Some(Pixels::U8(_))) { let mut v = vec![0u8; t.pixels.len() * 4]; v.as_chunks_mut::<4>().0.par_iter_mut().with_min_len(MIN).zip(&t.pixels).for_each(|(q, p)| for k in 0..4 { let x = if coded && k < 3 { code(p[k]) } else { p[k] }; q[k] = (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; }); Pixels::U8(v.into()) } else { if coded { t.pixels.par_iter_mut().with_min_len(MIN).for_each(|p| for x in &mut p[..3] { *x = code(*x); }); } Pixels::F32(t.pixels.into_flattened().into()) }; Ok((new, s))
    }).map_err(err)?;
    crate::bridge::image(d, image, |i| { i.pixels = Some(new); Ok(()) })?; Ok((s.texels, s.covered, s.missed, s.overlapped))
}
/// Bakes with the scene's bake settings into linear pixels (height x width x 4) handed in and returned; also (texels, covered, missed, overlapped).
#[pyfunction]
#[pyo3(signature = (d, kind, active, selected, width, height, pixels=None, uv_map=""))]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn bake<'p>(d: &Bound<'p, Doc>, kind: &str, active: i64, selected: Vec<i64>, width: u32, height: u32, pixels: Option<&Bound<'p, PyAny>>, uv_map: &str) -> PyResult<(Bound<'p, PyAny>, Bound<'p, PyAny>, (u64, u64, u64, u64))> {
    crate::bridge::load_images(d); let doc = d.get().read().doc.clone(); let py = d.py(); let a = object_id(active)?; let sel = selected.into_iter().map(object_id).collect::<PyResult<Vec<_>>>()?; let mut t = xen_render::bake::BakeTarget::new(width, height);
    if let Some(p) = pixels { let v = take_f32(p)?; if v.len() != t.pixels.len() * 4 { return Err(PyValueError::new_err("the target's pixels do not fit its size")); } t.pixels = v.as_chunks::<4>().0.to_vec(); }
    let (t, s) = py.detach(|| run_bake(&doc, kind, a, &sel, &mut t, uv_map, None).map(|s| (t, s))).map_err(err)?;
    let (h, w) = (height as usize, width as usize); Ok((t.pixels.into_flattened().into_pyarray(py).reshape([h, w, 4])?.into_any(), t.baked.into_pyarray(py).reshape([h, w])?.into_any(), (s.texels, s.covered, s.missed, s.overlapped)))
}

// ---- UVs ----
fn margin(s: &str) -> PyResult<xen_uv::MarginMethod> { Ok(match s { "SCALED" => xen_uv::MarginMethod::Scaled, "ADD" => xen_uv::MarginMethod::Add, "FRACTION" => xen_uv::MarginMethod::Fraction, _ => return Err(PyTypeError::new_err(format!("margin_method '{s}' is not one of SCALED, ADD, FRACTION"))) }) }
fn rotation(s: &str) -> PyResult<xen_uv::RotateMethod> { use xen_uv::RotateMethod as R; Ok(match s { "ANY" => R::Any, "CARDINAL" => R::Cardinal, "AXIS_ALIGNED" => R::AxisAligned, "AXIS_ALIGNED_X" => R::AxisAlignedX, "AXIS_ALIGNED_Y" => R::AxisAlignedY, _ => return Err(PyTypeError::new_err(format!("rotate_method '{s}' is unknown"))) }) }
fn arg<'p, T: pyo3::conversion::FromPyObjectOwned<'p>>(kw: &Bound<'p, PyDict>, k: &str, d: T) -> PyResult<T> { kw.get_item(k)?.map(|v| v.extract::<T>().map_err(Into::into)).unwrap_or(Ok(d)) }
fn json(r: &impl serde::Serialize) -> String { serde_json::to_string(r).unwrap_or_default() }
#[pyfunction] fn uv_stats(m: &Bound<'_, PyAny>, texture_size: u32) -> PyResult<String> { let m = get(m)?; xen_uv::stats_with(&m, &xen_uv::StatsOptions { texture_size, ..Default::default() }).map(|r| json(&r)).map_err(err) }
/// `op`: smart_project, unwrap, pack, average, stretch. `faces` is a mask or None for all. Options are the operators'. Returns the tool's report as JSON.
#[pyfunction] fn uv_op(m: &Bound<'_, PyAny>, op: &str, faces: Option<&Bound<'_, PyAny>>, kw: &Bound<'_, PyDict>) -> PyResult<String> {
    let f = faces.map(take_bool).transpose()?; let mm = margin(&arg(kw, "margin_method", "SCALED".to_string())?)?;
    match op {
        "smart_project" => { let o = xen_uv::SmartProjectOptions { angle_limit: arg(kw, "angle_limit", 66f32.to_radians())?, island_margin: arg(kw, "island_margin", 0.0)?, margin_method: mm, area_weight: arg(kw, "area_weight", 0.0)?, scale_to_bounds: arg(kw, "scale_to_bounds", false)?, rotate_method: rotation(&arg(kw, "rotate_method", "AXIS_ALIGNED_Y".to_string())?)?, ..Default::default() }; work(m, move |m| xen_uv::smart_project(m, f.as_deref(), &o).map(|r| json(&r))) }
        "unwrap" => { let how = match arg(kw, "method", "CONFORMAL".to_string())?.as_str() { "ANGLE_BASED" => xen_uv::Method::AngleBased, "MINIMUM_STRETCH" => xen_uv::Method::MinimumStretch, _ => xen_uv::Method::Conformal }; let o = xen_uv::UnwrapOptions { margin: arg(kw, "margin", 0.001)?, margin_method: mm, fill_holes: arg(kw, "fill_holes", false)?, iterations: arg(kw, "iterations", 10)?, no_flip: arg(kw, "no_flip", false)?, auto_seams: arg(kw, "auto_seams", false)?, ..Default::default() }; work(m, move |m| xen_uv::unwrap(m, f.as_deref(), how, &o).map(|r| json(&r))) }
        "average" => { let (s, h) = (arg(kw, "scale_uv", false)?, arg(kw, "shear", false)?); work(m, move |m| xen_uv::average_islands_scale(m, f.as_deref(), s, h).map(|_| String::new())) }
        "stretch" => { let (n, b, h) = (arg(kw, "iterations", 100)?, arg(kw, "blend", 0.0)?, arg(kw, "fill_holes", true)?); work(m, move |m| xen_uv::minimize_stretch(m, f.as_deref(), n, b, h).map(|_| String::new())) }
        "cube" | "cylinder" | "sphere" => { let d = xen_uv::ProjectOptions::default(); let o = xen_uv::ProjectOptions { cube_size: arg(kw, "cube_size", 1.0)?, radius: arg(kw, "radius", 1.0)?, matrix: kw.get_item("matrix")?.map(|m| mat4(&m)).transpose()?.unwrap_or(d.matrix), pole: if arg(kw, "pole", "PINCH".to_string())? == "FAN" { xen_uv::Pole::Fan } else { xen_uv::Pole::Pinch }, preserve_seam: arg(kw, "seam", false)?, clip_to_bounds: arg(kw, "clip_to_bounds", false)?, scale_to_bounds: arg(kw, "scale_to_bounds", false)?, blender_compatible: arg(kw, "blender_compatible", true)?, ..d }; let op = op.to_string(); work(m, move |m| match op.as_str() { "cube" => xen_uv::cube_project(m, f.as_deref(), &o), "cylinder" => xen_uv::cylinder_project(m, f.as_deref(), &o), _ => xen_uv::sphere_project(m, f.as_deref(), &o) }.map(|_| String::new())) }
        "pack" => {
            use xen_uv::*; let shape = match arg(kw, "shape_method", "CONCAVE".to_string())?.as_str() { "CONVEX" => ShapeMethod::Convex, "AABB" => ShapeMethod::Aabb, _ => ShapeMethod::Concave }; let pin = match arg(kw, "pin_method", "LOCKED".to_string())?.as_str() { "SCALE" => PinMethod::Scale, "ROTATION" => PinMethod::Rotation, "ROTATION_SCALE" => PinMethod::RotationScale, _ => PinMethod::Locked };
            let o = PackOptions { margin: arg(kw, "margin", 0.001)?, margin_method: mm, margin_pixels: arg(kw, "margin_pixels", None)?, texture_size: arg(kw, "texture_size", 1024)?, rotate: arg(kw, "rotate", true)?, rotate_method: rotation(&arg(kw, "rotate_method", "ANY".to_string())?)?, scale: arg(kw, "scale", true)?, shape, merge_overlap: arg(kw, "merge_overlap", false)?, pin: arg(kw, "pin", false)?, pin_method: pin, average_scale: arg(kw, "average_scale", false)?, faces: f, quality: match arg(kw, "quality", "BALANCED".to_string())?.as_str() { "FAST" => Quality::Fast, "BEST" => Quality::Best, _ => Quality::Balanced }, ..Default::default() }; work(m, move |m| pack_islands(m, &o).map(|r| json(&r)))
        }
        o => Err(PyValueError::new_err(format!("no UV tool '{o}'"))),
    }
}
/// Island number of every face.
#[pyfunction] fn uv_islands(m: &Bound<'_, PyAny>) -> PyResult<Vec<Vec<u32>>> { let m = get(m)?; Ok(xen_uv::islands(&m, None)) }

// ---- search trees ----
type Found<'p> = (Option<Bound<'p, PyAny>>, Option<Bound<'p, PyAny>>, Option<u32>, Option<f32>);
#[pyclass(frozen, module = "mathutils.bvhtree")] pub struct BVHTree { b: xen_mesh::query::Bvh }
fn v3(o: &Bound<'_, PyAny>) -> PyResult<Vec3> { let f = mu::floats(o)?; if f.len() < 3 { return Err(PyValueError::new_err(format!("expected 3 numbers, got {}", f.len()))); } Ok(Vec3::new(f[0], f[1], f[2])) }
fn vector<'p>(py: Python<'p>, v: Vec3) -> PyResult<Bound<'p, PyAny>> { Ok(Bound::new(py, mu::Vector { core: mu::Core::owned(mu::Nums::from_slice(&v.to_array()), mu::Owner::None) })?.into_any()) }
fn found<'p>(py: Python<'p>, h: Option<xen_mesh::query::Hit>) -> PyResult<Found<'p>> { Ok(match h { Some(h) => (Some(vector(py, h.position)?), Some(vector(py, h.normal)?), Some(h.face), Some(h.distance)), None => (None, None, None, None) }) }
const FAR: f32 = 1.844_674_4e19;
#[pymethods]
impl BVHTree {
    #[staticmethod] #[pyo3(signature = (vertices, polygons, *, all_triangles=false, epsilon=0.0))] #[pyo3(name = "FromPolygons")]
    fn from_polygons(py: Python<'_>, vertices: &Bound<'_, PyAny>, polygons: &Bound<'_, PyAny>, all_triangles: bool, epsilon: f32) -> PyResult<Self> { let _ = (all_triangles, epsilon); let m = Bound::new(py, MeshData::wrap(Mesh { face_offsets: vec![0], ..Default::default() }))?; mesh_from_pydata(m.as_any(), vertices, None, Some(polygons))?; Self::_of(m.as_any()) }
    #[staticmethod] fn _of(m: &Bound<'_, PyAny>) -> PyResult<Self> { let a = get(m)?; Ok(Self { b: m.py().detach(|| xen_mesh::query::Bvh::new(&a)) }) }
    #[pyo3(signature = (origin, direction, distance=FAR))] fn ray_cast<'p>(&self, py: Python<'p>, origin: &Bound<'p, PyAny>, direction: &Bound<'p, PyAny>, distance: f32) -> PyResult<Found<'p>> { found(py, self.b.ray_cast(v3(origin)?, v3(direction)?.normalize_or_zero(), distance)) }
    #[pyo3(signature = (origin, distance=FAR))] fn find_nearest<'p>(&self, py: Python<'p>, origin: &Bound<'p, PyAny>, distance: f32) -> PyResult<Found<'p>> { found(py, self.b.nearest(v3(origin)?, distance)) }
    #[pyo3(signature = (origin, distance=FAR))] fn find_nearest_range<'p>(&self, py: Python<'p>, origin: &Bound<'p, PyAny>, distance: f32) -> PyResult<Vec<Found<'p>>> { self.b.nearest_range(v3(origin)?, distance).into_iter().map(|h| found(py, Some(h))).collect() }
    fn overlap(&self, py: Python<'_>, other_tree: &BVHTree) -> Vec<(u32, u32)> { py.detach(|| self.b.overlap(&other_tree.b)) }
}
#[pyclass(frozen, module = "mathutils.kdtree")] pub struct KDTree { p: Mutex<(Vec<Vec3>, Vec<i64>)>, t: Mutex<Option<std::sync::Arc<xen_mesh::query::KdTree>>> }
type Near<'p> = (Option<Bound<'p, PyAny>>, Option<i64>, Option<f32>);
impl KDTree {
    fn tree(&self) -> PyResult<std::sync::Arc<xen_mesh::query::KdTree>> { mu::lock(&self.t).clone().ok_or_else(|| PyRuntimeError::new_err("KDTree must be balanced before calling find()")) }
    fn item<'p>(&self, py: Python<'p>, i: u32, d: f32) -> PyResult<Near<'p>> { let p = mu::lock(&self.p); Ok((Some(vector(py, p.0[i as usize])?), Some(p.1[i as usize]), Some(d))) }
}
#[pymethods]
impl KDTree {
    #[new] fn new(size: usize) -> Self { Self { p: Mutex::new((Vec::with_capacity(size), Vec::with_capacity(size))), t: Mutex::new(None) } }
    fn insert(&self, co: &Bound<'_, PyAny>, index: i64) -> PyResult<()> { let c = v3(co)?; let mut p = mu::lock(&self.p); p.0.push(c); p.1.push(index); *mu::lock(&self.t) = None; Ok(()) }
    fn balance(&self) { let p = mu::lock(&self.p); *mu::lock(&self.t) = Some(std::sync::Arc::new(xen_mesh::query::KdTree::new(&p.0))); }
    #[pyo3(signature = (co, *, filter=None))] fn find<'p>(&self, py: Python<'p>, co: &Bound<'p, PyAny>, filter: Option<&Bound<'p, PyAny>>) -> PyResult<Near<'p>> {
        let (t, c) = (self.tree()?, v3(co)?); let Some(f) = filter else { return t.nearest(c).map(|(i, d)| self.item(py, i, d)).unwrap_or(Ok((None, None, None))) };
        let mut n = 8; loop { let r = t.nearest_n(c, n); for &(i, d) in &r { let id = mu::lock(&self.p).1[i as usize]; if f.call1((id,))?.is_truthy()? { return self.item(py, i, d); } } if r.len() < n { return Ok((None, None, None)); } n *= 4; }
    }
    fn find_n<'p>(&self, py: Python<'p>, co: &Bound<'p, PyAny>, n: usize) -> PyResult<Vec<Near<'p>>> { self.tree()?.nearest_n(v3(co)?, n).into_iter().map(|(i, d)| self.item(py, i, d)).collect() }
    fn find_range<'p>(&self, py: Python<'p>, co: &Bound<'p, PyAny>, radius: f32) -> PyResult<Vec<Near<'p>>> { self.tree()?.range(v3(co)?, radius).into_iter().map(|(i, d)| self.item(py, i, d)).collect() }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<BVHTree>()?; m.add_class::<KDTree>()?;
    macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } }
    f!(doc_open doc_save doc_to_bytes doc_from_bytes import_file export_file gpu_devices preview render write_picture write_float_picture bake bake_image uv_op uv_stats uv_islands);
    Ok(())
}
