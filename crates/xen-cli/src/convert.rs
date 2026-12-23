//! `xen convert`: between every supported format.
use crate::{cli::{Args, Fail, Res}, load};
use std::path::{Path, PathBuf};
use xen_core::Document;

/// A fresh folder for scratch files, removed by the caller.
pub fn temp_dir(tag: &str) -> Res<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let p = std::env::temp_dir().join(format!("xen-{tag}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&p)?;
    Ok(p)
}

pub fn write_blend(doc: &Document, out: &Path, force: bool) -> Res {
    if out.exists() && !force { return Err(Fail::job(format!("{} exists and .blend files are never overwritten unasked; pick another name or pass --force", out.display()))); }
    for n in xen_blend::save(doc, out, &xen_blend::SaveOptions { overwrite: force, compress: true })? { eprintln!("xen: {n}"); }
    Ok(())
}

/// Writes `doc` to `out`, whatever its format.
pub fn write(doc: &Document, out: &Path, force: bool, frame: Option<f32>, objects: Option<&str>) -> Res {
    let ids = objects.map(|n| load::named(doc, n)).transpose()?.unwrap_or_default();
    if load::extension(out) == "blend" {
        if !ids.is_empty() { return Err(Fail::usage("--objects does not apply to .blend output")); }
        return write_blend(doc, out, force);
    }
    load::save(doc, out, frame, &ids)
}

pub fn command(mut a: Args) -> Res {
    let force = a.flag("--force");
    let frame = a.parsed("--frame")?;
    let objects = a.value("--objects")?;
    let files = a.finish()?;
    let [from, to] = files.as_slice() else { return Err(Fail::usage("usage: xen convert INPUT OUTPUT [--force] [--objects A,B]; see `xen convert --help`")) };
    let (from, to) = (Path::new(from), Path::new(to));
    let same = from.canonicalize().ok().zip(to.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    if same { return Err(Fail::usage("input and output are the same file; choose another output name")); }
    let doc = load::open(from)?;
    write(&doc, to, force, frame, objects.as_deref())?;
    println!("{}", to.display());
    Ok(())
}
