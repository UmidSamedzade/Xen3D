//! Renders the scenes written by tests/blender/scenes.py and compares them with the reference pixels beside them.
//! XEN_RAW=1 also keeps our pixels as <name>.ours.
//! compare <folder> [samples] [name ...]; XEN_ADAPTIVE=0.01 and XEN_DENOISE=1 switch those on; XEN_PASSES=1 writes all passes as <name>.<pass>.ours. Pictures go to <folder>/png.
#![allow(clippy::possible_missing_else, clippy::needless_range_loop)] // dense lines, as in the crate
#[path = "../tests/common/mod.rs"]
mod common;
use xen_render::*;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let dir = std::path::PathBuf::from(a.first().ok_or("give the folder of scenes")?); let samples: Option<u32> = a.get(1).and_then(|s| s.parse().ok()); let var = |k: &str| std::env::var(k).ok();
    let mut names: Vec<String> = a.iter().skip(2).cloned().collect(); if names.is_empty() { for e in std::fs::read_dir(&dir)? { let p = e?.path(); if p.extension().is_some_and(|x| x == "json") && p.with_extension("f32").exists() { names.push(p.file_stem().unwrap_or_default().to_string_lossy().into()); } } names.sort(); }
    std::fs::create_dir_all(dir.join("png"))?; println!("{:<22}{:>8}{:>8}{:>8}{:>9}{:>9}  worst 8x8 block", "scene", "error%", "mean%", "alpha%", "sec", "Msamp/s");
    for n in names {
        let scene = match common::load(&dir.join(format!("{n}.json"))) { Ok(s) => s, Err(e) => { println!("{n:<22}cannot load: {e}"); continue; } }; let mut o = RenderOptions::from_scene(&scene); if let Some(s) = samples { o.samples = s; } if let Some(t) = var("XEN_ADAPTIVE") { o.adaptive_threshold = Some(t.parse()?); } o.denoise = var("XEN_DENOISE").is_some();
        if let Some(p) = common::parts_of(&dir.join(format!("{n}.json")), &scene)? { parts(&dir, &n, &scene, p, samples)?; continue; }
        if let Some(b) = common::bake_of(&dir.join(format!("{n}.json")), &scene)? { bake(&dir, &n, &scene, b, samples)?; continue; }
        use Pass::*; if var("XEN_PASSES").is_some() { o.passes = vec![Combined, Depth, Normal, Position, Albedo, Emission, Ao, ObjectId, MaterialId, Uv]; }
        let t = std::time::Instant::now(); let f = match render(&scene, &o, &|_| true) { Ok(f) => f, Err(e) => { println!("{n:<22}{e}"); continue; } }; let t = t.elapsed().as_secs_f64();
        if var("XEN_PASSES").is_some() { for (p, v) in &f.passes { std::fs::write(dir.join(format!("{n}.{p:?}.ours")), v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?; } }
        let px = &f.passes[&Pass::Combined]; let re = common::read_f32(&dir.join(format!("{n}.f32")))?; let (w, h) = (f.width as usize, f.height as usize); if re.len() != px.len() { println!("{n:<22}the reference has another size"); continue; }
        let c = common::compare(px, &re, w, h); println!("{n:<22}{:>8.2}{:>8.2}{:>8.2}{t:>9.2}{:>9.2}  {:.1}% at {},{}, pixels {:.2}%, prepared in {:.0} ms, denoised in {:.0} ms {}", c.error * 100.0, c.mean * 100.0, c.alpha * 100.0, f.stats.samples as f64 / t / 1e6, c.worst * 100.0, c.at.0, c.at.1, c.pixels * 100.0, f.stats.prepare.as_secs_f64() * 1e3, f.stats.denoise.as_secs_f64() * 1e3, f.stats.warnings.join("; "));
        if var("XEN_RAW").is_some() { std::fs::write(dir.join(format!("{n}.ours")), px.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?; }
        common::sheet(&dir.join("png").join(format!("{n}.png")), px, &re, w, h)?;
    }
    Ok(())
}

fn bake(dir: &std::path::Path, n: &str, scene: &xen_core::EvalScene, (mut opt, active, selected, size): common::Bake, samples: Option<u32>) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(s) = samples { opt.samples = s; } let mut target = bake::BakeTarget::new(size, size); let t = std::time::Instant::now(); let st = match bake::bake(scene, active, &selected, &mut target, &opt) { Ok(s) => s, Err(e) => { println!("{n:<22}{e}"); return Ok(()); } }; let t = t.elapsed().as_secs_f64();
    let re = common::read_f32(&dir.join(format!("{n}.f32")))?; let w = size as usize; if re.len() != w * w { println!("{n:<22}the reference has another size"); return Ok(()); }
    // Baked texels alone, then the margins with them.
    let inside = |v: &[[f32; 4]]| v.iter().zip(&target.baked).map(|(p, b)| if *b { *p } else { [0.0; 4] }).collect::<Vec<_>>(); let (a, b) = (common::compare(&inside(&target.pixels), &inside(&re), w, w), common::compare(&target.pixels, &re, w, w));
    if std::env::var("XEN_RAW").is_ok() { std::fs::write(dir.join(format!("{n}.ours")), target.pixels.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?; }
    println!("{n:<22}{:>8.2}{:>8.2}{:>8.2}{t:>9.2}           {:.1}% at {},{}; with margins {:.2}%; {} texels, {} covered, {} missed, {} overlap", a.error * 100.0, a.mean * 100.0, a.alpha * 100.0, a.worst * 100.0, a.at.0, a.at.1, b.error * 100.0, st.texels, st.covered, st.missed, st.overlapped);
    common::sheet(&dir.join("png").join(format!("{n}.png")), &target.pixels, &re, w, w)
}

/// Several objects, each with its own settings, into one picture.
fn parts(dir: &std::path::Path, n: &str, scene: &xen_core::EvalScene, list: Vec<common::Bake>, samples: Option<u32>) -> Result<(), Box<dyn std::error::Error>> {
    let size = list.first().ok_or("no parts")?.3; let t = std::time::Instant::now(); let mut target = bake::BakeTarget::new(size, size); let (mut texels, mut missed, mut prepare) = (0, 0, 0.0);
    for (k, (mut o, active, selected, _)) in list.into_iter().enumerate() { if let Some(s) = samples { o.samples = s; } o.clear = k == 0; o.occluders = Some(vec![]); let s = bake::bake(scene, active, &selected, &mut target, &o)?; texels += s.texels; missed += s.missed; prepare += s.prepare.as_secs_f64(); }
    let t = t.elapsed().as_secs_f64(); let re = common::read_f32(&dir.join(format!("{n}.f32")))?; let w = size as usize; let c = common::compare(&target.pixels, &re, w, w);
    if std::env::var("XEN_RAW").is_ok() { std::fs::write(dir.join(format!("{n}.ours")), target.pixels.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?; }
    println!("{n:<22}{:>8.2}{:>8.2}{:>8.2}{t:>9.2}           {:.1}% at {},{}; pixels {:.2}%; {texels} texels, {missed} missed, prepared in {prepare:.2} s", c.error * 100.0, c.mean * 100.0, c.alpha * 100.0, c.worst * 100.0, c.at.0, c.at.1, c.pixels * 100.0);
    common::sheet(&dir.join("png").join(format!("{n}.png")), &target.pixels, &re, w, w)
}
