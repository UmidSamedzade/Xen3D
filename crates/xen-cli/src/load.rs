//! Opening and saving documents in every format, and evaluating them.
use crate::cli::{Fail, Res};
use std::path::{Path, PathBuf};
use xen_core::{Document, EvalScene, Id, Object};

pub const IMPORTS: &str = ".xen .blend .fbx .glb .gltf .usd .usda .usdc .usdz .abc .obj .ply .stl .3mf .svg .vdb";

pub fn extension(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default() }

/// Whether files of this kind may store a vertex once for each normal: all but Xen3D's and Blender's own.
pub fn doubles_vertices(p: &Path) -> bool { !matches!(extension(p).as_str(), "xen" | "blend") }

/// Adds the file's contents to `doc` and returns the new objects. `.xen` and `.blend` replace the document.
pub fn import_into(doc: &mut Document, path: &Path) -> Res<Vec<Id<Object>>> {
    if !path.is_file() {
        return Err(Fail::job(format!("{}: no such file", path.display())));
    }
    Ok(match extension(path).as_str() {
        "xen" | "blend" => { *doc = open(path)?; doc.objects.ids() }
        "obj" => xen_io::obj::import(doc, path, &Default::default())?,
        "ply" => xen_io::ply::import(doc, path, &Default::default())?,
        "stl" => xen_io::stl::import(doc, path, &Default::default())?,
        "glb" | "gltf" => xen_io::gltf::import(doc, path, &Default::default())?,
        "fbx" => xen_fbx::import(doc, path, &Default::default())?,
        "usd" | "usda" | "usdc" | "usdz" => told(xen_files::usd::import(doc, path, &Default::default())?),
        "abc" => told(xen_files::abc::import(doc, path, &Default::default())?),
        "svg" => told(xen_files::svg::import(doc, path)?),
        "vdb" => told(xen_files::vdb::import(doc, path)?),
        "3mf" => xen_files::threemf::import(doc, path, 1.0)?,
        e => return Err(Fail::job(format!("{}: cannot read '.{e}' files; supported: {IMPORTS}", path.display()))),
    })
}

/// Says what could not be read, and passes the objects on.
fn told((ids, notes): (Vec<Id<Object>>, Vec<String>)) -> Vec<Id<Object>> { for n in notes { eprintln!("xen: {n}"); } ids }

/// The `.xen` written beside a `.blend` when it is newer: what a script saved as that `.blend`.
pub fn sibling_xen(path: &Path) -> Option<PathBuf> {
    if extension(path) != "blend" { return None; }
    let x = path.with_extension("xen");
    let time = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let (x_time, blend_time) = (time(&x)?, time(path));
    blend_time.is_none_or(|b| x_time >= b).then_some(x)
}

pub fn open(path: &Path) -> Res<Document> {
    let (doc, notes) = open_noted(path)?;
    for n in notes { eprintln!("xen: {n}"); }
    Ok(doc)
}

/// Opens a file and says what could not be read from it.
pub fn open_noted(path: &Path) -> Res<(Document, Vec<String>)> {
    let mut notes = vec![];
    let sibling = sibling_xen(path);
    if sibling.is_none() && !path.is_file() {
        return Err(Fail::job(format!("{}: no such file", path.display())));
    }
    let mut doc = if let Some(x) = sibling {
        notes.push(format!("read {} (newer than the .blend)", x.display()));
        xen_io::xen::load(&x)?
    } else {
        match extension(path).as_str() {
            "xen" => xen_io::xen::load(path)?,
            "blend" => {
                let (mut doc, mut skipped) = xen_blend::load(path)?; skipped.extend(xen_files::vdb::load_volumes(&mut doc));
                notes.extend(skipped.into_iter().map(|s| format!("skipped in {}: {s}", path.display())));
                doc
            }
            _ => { let mut d = Document::new(); import_into(&mut d, path)?; d }
        }
    };
    if doc.filepath.is_none() { doc.filepath = Some(path.to_path_buf()); }
    notes.extend(load_images(&mut doc));
    Ok((doc, notes))
}

/// Reads the pixels of pictures kept as paths. A missing one stays missing (renderers show it magenta) and is reported.
pub fn load_images(doc: &mut Document) -> Vec<String> {
    doc.images.ids().into_iter().filter_map(|id| xen_io::image::ensure_loaded(doc, id).err().map(|e| e.to_string())).collect()
}

pub fn evaluate(doc: &Document, frame: Option<f32>, render: bool) -> Res<EvalScene> {
    let opt = xen_eval::EvalOptions { frame: frame.unwrap_or(doc.scene.frame), render };
    let (scene, report) = xen_eval::evaluate_noted(doc, &opt)?;
    for w in report.cycles.iter().chain(&report.problems) { eprintln!("xen: warning: {w}"); }
    Ok(scene)
}

/// For looking: what cannot be evaluated is left out, and listed in the second value.
pub fn evaluate_lenient(doc: &Document, frame: Option<f32>) -> Res<(EvalScene, Vec<String>)> {
    let opt = xen_eval::EvalOptions { frame: frame.unwrap_or(doc.scene.frame), render: false };
    let (scene, report) = xen_eval::evaluate_report(doc, &opt)?;
    Ok((scene, report.cycles.into_iter().chain(report.problems).collect()))
}

/// Writes every format but `.blend` (see convert.rs). `objects` empty: all of the scene's.
pub fn save(doc: &Document, path: &Path, frame: Option<f32>, objects: &[Id<Object>]) -> Res {
    let ext = extension(path);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(dir)?; }
    if ext == "xen" {
        if !objects.is_empty() { return Err(Fail::usage("a .xen file holds the whole document; drop --objects")); }
        return Ok(xen_io::xen::save(doc, path)?);
    }
    let objects: Vec<Id<Object>> = if objects.is_empty() { doc.scene_objects().into_iter().map(|x| x.0).collect() } else { objects.to_vec() };
    // These two hold time: the whole scene range, unless one frame is asked for.
    if matches!(ext.as_str(), "usd" | "usda" | "usdc" | "usdz" | "abc") {
        let mut d = doc.clone();
        if let Some(f) = frame { d.scene.frame = f; }
        let moves = frame.is_none() && doc.actions.iter().next().is_some();
        let notes = if ext == "abc" { let at = if moves { None } else { Some(d.scene.frame.round() as i32) }; xen_files::abc::export(&d, &objects, path, &xen_files::abc::AlembicExport { start: at, end: at, ..Default::default() })? } else { xen_files::usd::export(&d, &objects, path, &xen_files::usd::UsdExport { export_animation: moves, ..Default::default() })? };
        for n in notes { eprintln!("xen: {n}"); }
        return Ok(());
    }
    let eval = evaluate(doc, frame, false)?;
    match ext.as_str() {
        "obj" => xen_io::obj::export(&eval, &objects, path, &Default::default())?,
        "ply" => xen_io::ply::export(&eval, &objects, path, &Default::default())?,
        "stl" => xen_io::stl::export(&eval, &objects, path, &Default::default())?,
        "fbx" => xen_fbx::export(doc, &eval, &objects, path, &Default::default())?,
        "3mf" => xen_files::threemf::export(&eval, &objects, path, 1.0)?,
        "dxf" => xen_files::dxf::export(&eval, &objects, path, 1.0)?,
        "glb" | "gltf" => xen_io::gltf::export(&eval, &objects, path, &Default::default())?,
        e => return Err(Fail::job(format!("{}: cannot write '.{e}' files; supported: .xen .blend .fbx .glb .gltf .usd .usda .usdc .usdz .abc .obj .ply .stl .3mf .dxf", path.display()))),
    }
    Ok(())
}

/// Object ids from comma separated names; unknown names list what there is.
pub fn named(doc: &Document, names: &str) -> Res<Vec<Id<Object>>> {
    names.split(',').filter(|n| !n.is_empty()).map(|n| doc.object_named(n).ok_or_else(|| {
        let have: Vec<&str> = doc.objects.iter().map(|o| o.1.name.as_str()).collect();
        Fail::job(format!("no object named '{n}'; the file has: {}", have.join(", ")))
    })).collect()
}
