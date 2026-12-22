//! Renders the scenes written by xen-render's tests/blender/scenes.py on the GPU and on the CPU and compares them with each other and with Blender's pixels.
//! compare <folder> <samples> <folder for pictures> [scene ...]; XEN_CPU=0 skips the CPU, XEN_DENOISE=1 and XEN_ADAPTIVE=0.01 switch those on.
#[path = "../../xen-render/tests/common/mod.rs"]
mod common;
use xen_render::{Pass, RenderOptions};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let [dir, samples, out, names @ ..] = &a[..] else { return Err("give the folder of scenes, the samples and the folder for pictures".into()) }; let (dir, out) = (std::path::Path::new(dir), std::path::Path::new(out)); let var = |k: &str| std::env::var(k).ok();
    let mut names = names.to_vec(); if names.is_empty() { for e in std::fs::read_dir(dir)? { let p = e?.path(); if p.extension().is_some_and(|x| x == "json") { names.push(p.file_stem().unwrap_or_default().to_string_lossy().into()); } } names.sort(); }
    std::fs::create_dir_all(out)?; println!("{:<20}{:>9}{:>9}{:>9}{:>9}{:>10}{:>10}{:>8}{:>8}", "scene", "to cpu %", "mean %", "alpha %", "worst %", "blender %", "mean %", "gpu s", "cpu s");
    for n in names {
        let file = dir.join(format!("{n}.json")); let scene = common::load(&file)?; if let Some(b) = common::bake_of(&file, &scene)? { bake(&n, &scene, b, samples.parse()?, dir)?; continue; }
        let mut o = RenderOptions::from_scene(&scene); o.samples = samples.parse()?; o.denoise = var("XEN_DENOISE").is_some(); o.adaptive_threshold = var("XEN_ADAPTIVE").and_then(|t| t.parse().ok());
        let t = std::time::Instant::now(); let g = match xen_gpu::render(&scene, &o, &|_| true) { Ok(g) => g, Err(e) => { println!("{n:<20}{e}"); continue; } }; let tg = t.elapsed().as_secs_f64(); let (w, h) = (g.width as usize, g.height as usize); let gp = &g.passes[&Pass::Combined]; let bad = gp.iter().flatten().filter(|x| !x.is_finite()).count();
        let t = std::time::Instant::now(); let c = if var("XEN_CPU").as_deref() == Some("0") { None } else { Some(xen_render::render(&scene, &o, &|_| true)?) }; let tc = t.elapsed().as_secs_f64();
        let mut line = format!("{n:<20}"); if let Some(c) = &c { let d = common::compare(gp, &c.passes[&Pass::Combined], w, h); line += &format!("{:>9.3}{:>9.3}{:>9.3}{:>9.2}", d.error * 100.0, d.mean * 100.0, d.alpha * 100.0, d.worst * 100.0); } else { line += &" ".repeat(36); }
        match common::read_f32(&dir.join(format!("{n}.f32"))) { Ok(re) if re.len() == gp.len() => { let d = common::compare(gp, &re, w, h); line += &format!("{:>10.2}{:>10.2}", d.error * 100.0, d.mean * 100.0); common::sheet(&out.join(format!("{n}.png")), gp, &re, w, h)?; } _ => line += &" ".repeat(20) }
        println!("{line}{tg:>8.2}{tc:>8.2}{}{}", if bad > 0 { format!("  {bad} NOT FINITE") } else { String::new() }, if g.stats.warnings.is_empty() { String::new() } else { format!("  {}", g.stats.warnings.join("; ")) });
    }
    Ok(())
}

/// Mean difference of the baked texels in percent of the mean, against the CPU and Blender, and times.
fn bake(n: &str, scene: &xen_core::EvalScene, (mut o, active, selected, size): common::Bake, samples: u32, dir: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    o.samples = samples; let run = |gpu: bool| { let mut t = xen_render::bake::BakeTarget::new(size, size); let at = std::time::Instant::now(); let r = if gpu { xen_gpu::bake(scene, active, &selected, &mut t, &o) } else { xen_render::bake::bake(scene, active, &selected, &mut t, &o) }; r.map(|s| (t, s, at.elapsed().as_secs_f64())) };
    let (g, gs, tg) = match run(true) { Ok(g) => g, Err(e) => { println!("{n:<20}{e}"); return Ok(()); } }; let (c, cs, tc) = run(false)?; let w = size as usize; let d = common::compare(&g.pixels, &c.pixels, w, w); let same = g.pixels.iter().zip(&c.pixels).filter(|(a, b)| a.iter().zip(*b).all(|(a, b)| (a - b).abs() < 0.004)).count() as f64 / g.pixels.len() as f64;
    let re = common::read_f32(&dir.join(format!("{n}.f32")))?; let b = if re.len() == w * w { let d = common::compare(&g.pixels, &re, w, w); format!("{:>10.2}{:>10.2}", d.error * 100.0, d.mean * 100.0) } else { " ".repeat(20) };
    println!("{n:<20}{:>9.3}{:>9.3}{:>9.3}{:>9.2}{b}{tg:>8.2}{tc:>8.2}  {:.1} % of texels equal; covered {} {}, missed {} {}; trace {:.2?} {:.2?}", d.error * 100.0, d.mean * 100.0, d.alpha * 100.0, d.worst * 100.0, same * 100.0, gs.covered, cs.covered, gs.missed, cs.missed, gs.trace, cs.trace); Ok(())
}
