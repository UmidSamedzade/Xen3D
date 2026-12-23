//! convert IN.blend|.xen|.usd* OUT.blend|.usd* [option=value ..]: the scene through one of the exporters.
use xen_core::Document;
fn main() -> xen_core::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let t = std::time::Instant::now(); let d = if a[0].ends_with(".blend") { xen_blend::load(&a[0])?.0 } else if a[0].contains(".usd") { let mut d = Document::new(); for n in xen_files::usd::import(&mut d, &a[0], &Default::default())?.1 { println!("note: {n}"); } d } else { xen_io::xen::load(&a[0])? }; println!("read {:?}", t.elapsed()); let ids: Vec<_> = d.scene_objects().into_iter().map(|o| o.0).collect(); let on = |k: &str| a[2..].iter().any(|x| x == k);
    if a[1].ends_with(".blend") { let t = std::time::Instant::now(); for n in xen_blend::save(&d, &a[1], &xen_blend::SaveOptions { overwrite: true, compress: false })? { println!("note: {n}"); } println!("wrote {:?}", t.elapsed()); return Ok(()); }
    let t = std::time::Instant::now(); let mut o = xen_files::usd::UsdExport { export_animation: on("anim"), export_hair: true, use_instancing: on("inst"), ..Default::default() }; if on("tess") { o.export_subdivision = "TESSELLATE".into(); } for n in xen_files::usd::export(&d, &ids, &a[1], &o)? { println!("note: {n}"); } println!("wrote {:?}", t.elapsed()); Ok(())
}
