//! USD, Alembic, OpenVDB, SVG, 3MF and DXF files.
use crate::{bridge::warn, doc::*};
use numpy::{IntoPyArray, PyArrayMethods};
use pyo3::{exceptions::*, prelude::*, types::*};
use xen_core::*;
use xen_files::{abc, dxf, svg, threemf, usd, vdb};

macro_rules! opts { ($kw:expr, $o:expr; $($f:ident)*) => { $(if let Some(v) = $kw.get_item(stringify!($f))? { $o.$f = v.extract()?; })* } }
fn scale(kw: &Bound<'_, PyDict>) -> PyResult<f32> { kw.get_item("global_scale")?.map_or(Ok(1.0), |v| v.extract()) }
/// Returns the new objects; warns of what could not be read. `kind`: usd, abc, svg, 3mf, vdb.
#[pyfunction] fn format_import(d: &Bound<'_, Doc>, kind: &str, path: &str, kw: &Bound<'_, PyDict>) -> PyResult<Vec<i64>> {
    let mut doc = d.get().read().doc.clone(); let py = d.py();
    let (ids, notes) = match kind {
        "usd" => { let mut o = usd::UsdImport::default(); opts!(kw, o; scale set_frame_range import_cameras import_curves import_lights import_materials import_meshes import_volumes import_shapes import_skeletons import_blendshapes import_points import_subdivision support_scene_instancing import_visible_only create_collection read_mesh_uvs read_mesh_colors read_mesh_attributes prim_path_mask import_guide import_proxy import_render import_all_materials import_usd_preview set_material_blend light_intensity_scale mtl_purpose mtl_name_collision_mode import_textures_mode import_textures_dir tex_name_collision_mode property_import_mode validate_meshes create_world_material import_defined_only merge_parent_xform apply_unit_conversion_scale); py.detach(|| usd::import(&mut doc, path, &o)) }
        "abc" => { let mut o = abc::AlembicImport::default(); opts!(kw, o; scale set_frame_range validate_meshes); py.detach(|| abc::import(&mut doc, path, &o)) }
        "svg" => py.detach(|| svg::import(&mut doc, path)), "3mf" => { let s = scale(kw)?; py.detach(|| threemf::import(&mut doc, path, s)).map(|i| (i, vec![])) }
        "vdb" => py.detach(|| vdb::import(&mut doc, path)), k => Err(XenError::unsupported(format!("importing {k} files"))),
    }.map_err(err)?;
    d.get().write().doc = doc; warn(py, &notes)?; Ok(ids.into_iter().map(|i| handle(DataRef::Object(i))).collect())
}
/// Warns of what the format does not hold. `kind`: usd, abc, 3mf, dxf.
#[pyfunction] fn format_export(d: &Bound<'_, Doc>, kind: &str, path: &str, objects: Vec<i64>, kw: &Bound<'_, PyDict>) -> PyResult<()> {
    let doc = d.get().read().doc.clone(); let py = d.py(); let ids = objects.into_iter().map(object_id).collect::<PyResult<Vec<_>>>()?;
    let notes = match kind {
        "usd" => { let mut o = usd::UsdExport::default(); opts!(kw, o; export_animation export_hair export_uvmaps rename_uvmaps export_mesh_colors export_normals export_materials export_subdivision export_armatures only_deform_bones export_shapekeys use_instancing evaluation_mode generate_preview_surface convert_orientation export_global_forward_selection export_global_up_selection export_textures_mode overwrite_textures relative_paths xform_op_mode root_prim_path export_custom_properties custom_properties_namespace author_blender_name convert_world_material allow_unicode export_meshes export_lights export_cameras export_curves export_points export_volumes triangulate_meshes quad_method ngon_method merge_parent_xform convert_scene_units meters_per_unit accessibility_label accessibility_description); py.detach(|| usd::export(&doc, &ids, path, &o)) }
        "abc" => { let mut o = abc::AlembicExport::default(); opts!(kw, o; start end xsamples gsamples sh_open sh_close flatten uvs packuv normals vcolors orcos face_sets subdiv_schema apply_subdiv curves_as_mesh use_instancing global_scale triangulate quad_method ngon_method export_hair export_particles export_custom_properties evaluation_mode); py.detach(|| abc::export(&doc, &ids, path, &o)) }
        "3mf" | "dxf" => { let s = scale(kw)?; py.detach(|| { let e = xen_eval::evaluate(&doc, &xen_eval::EvalOptions { frame: doc.scene.frame, render: true })?; if kind == "3mf" { threemf::export(&e, &ids, path, s) } else { dxf::export(&e, &ids, path, s) } }).map(|()| vec![]) }
        k => Err(XenError::unsupported(format!("exporting {k} files"))),
    }.map_err(err)?; warn(py, &notes)
}
/// The grids of a .vdb file as dicts: name, class, kind, background, matrix (16 numbers, column by column), origin and values indexed [x, y, z] (and channel).
#[pyfunction] fn vdb_read<'p>(py: Python<'p>, path: &str, only: Option<&str>, values: bool) -> PyResult<Vec<Bound<'p, PyDict>>> {
    let (g, notes) = py.detach(|| std::fs::read(path).map_err(|e| XenError::file(std::path::Path::new(path), e)).and_then(|d| vdb::read(&d))).map_err(err)?; warn(py, &notes)?;
    g.into_iter().filter(|g| only.is_none_or(|n| g.name == n)).map(|g| { let d = PyDict::new(py); let (at, size) = g.bounds().unwrap_or(([0; 3], [0; 3])); d.set_item("name", &g.name)?; d.set_item("class", &g.class)?; d.set_item("kind", &g.kind)?; d.set_item("background", g.background[..g.channels].to_vec())?; d.set_item("matrix", g.matrix.to_cols_array().to_vec())?; d.set_item("origin", at.to_vec())?; d.set_item("meta", g.meta.clone())?; if values { let v = py.detach(|| g.dense(at, size)).map_err(err)?; let mut s: Vec<usize> = size.iter().map(|n| *n as usize).collect(); if g.channels > 1 { s.push(g.channels); } d.set_item("values", v.into_pyarray(py).reshape(s)?)?; } Ok(d) }).collect()
}
/// Writes grids given as `vdb_read` returns them.
#[pyfunction] fn vdb_write(py: Python<'_>, path: &str, grids: Vec<Bound<'_, PyDict>>, compression: &str, half: bool) -> PyResult<()> {
    let mut l = vec![]; for d in grids {
        let get = |k: &str| d.get_item(k)?.ok_or_else(|| PyKeyError::new_err(k.to_string())); let a = get("values")?.extract::<numpy::PyReadonlyArrayDyn<'_, f32>>()?; let a = a.as_array(); let s = a.shape(); if !matches!(s.len(), 3 | 4) { return Err(PyValueError::new_err("a grid's values are indexed [x, y, z] or [x, y, z, channel]")); } let (dims, n) = ([s[0] as u32, s[1] as u32, s[2] as u32], s.get(3).copied().unwrap_or(1)); let v: Vec<f32> = a.iter().copied().collect(); let m: Vec<f64> = get("matrix")?.extract()?; let m: [f64; 16] = m.try_into().map_err(|_| PyValueError::new_err("a matrix has 16 numbers"))?; let at: [i32; 3] = get("origin")?.extract()?; let b: Vec<f32> = get("background")?.extract()?; let name: String = get("name")?.extract()?;
        let mut g = vdb::Grid::from_dense(&name, &v, at, dims, n, b.first().copied().unwrap_or(0.0), glam::DMat4::from_cols_array(&m)).map_err(err)?; g.class = get("class")?.extract()?; if let Some(m) = d.get_item("meta")? { g.meta = m.extract()?; } l.push(g);
    }
    let o = vdb::WriteOptions { compression: compression.into(), half }; py.detach(|| vdb::save(&l, path, &o)).map_err(err)
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } } f!(format_import format_export vdb_read vdb_write); Ok(()) }
