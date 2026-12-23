//! `xen bake`: high to low (or self) texture baking, one file a map.
use crate::{cli::{self, Args, Fail, Res}, load, render::Engine};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xen_core::{Image, Pixels};
use xen_render::bake::{BakeOptions, BakeTarget, bake};

const MAPS: &str = "normal ao emit diffuse roughness position combined glossy transmission uv";

pub fn command(mut a: Args) -> Res {
    let low = a.value("--low")?;
    let high = a.value("--high")?;
    let maps = a.value("--maps")?.unwrap_or_else(|| "normal".into());
    let (w, h) = a.value("--size")?.map(|s| if s.contains(['x', 'X']) { cli::size(&s) } else { cli::size(&format!("{s}x{s}")) }).transpose()?.unwrap_or((2048, 2048));
    let extrusion: Option<f32> = a.parsed("--extrusion")?;
    let ray: Option<f32> = a.parsed("--ray")?;
    let margin: Option<u32> = a.parsed("--margin")?;
    let samples: Option<u32> = a.parsed("--samples")?.or(a.parsed("--spp")?);
    let out = PathBuf::from(a.value("--out")?.or(a.value("-o")?).unwrap_or_else(|| ".".into()));
    let exr = a.flag("--exr");
    let engine = a.value("--engine")?;
    let files = a.finish()?;
    let ([file], Some(low)) = (files.as_slice(), low) else { return Err(Fail::usage("usage: xen bake FILE --low OBJECT [--high A,B] [--maps normal,ao] [--size 2048] --out DIR")) };
    let doc = load::open(Path::new(file))?;
    let active = load::named(&doc, &low)?[0];
    let selected = high.as_deref().map(|n| load::named(&doc, n)).transpose()?.unwrap_or_default();
    let scene = load::evaluate(&doc, None, true)?;
    let mut gpu = match engine { Some(e) => match Engine::parse(&e)? { Engine::Gpu => true, Engine::Cpu => false, Engine::Preview => return Err(Fail::usage("the preview cannot bake; use --engine auto, gpu or cpu")) }, None => Engine::auto() == Engine::Gpu };
    for map in maps.split(',').filter(|m| !m.is_empty()) {
        let kind = map.to_ascii_uppercase();
        let mut opt = BakeOptions::from_scene(&scene, &kind).map_err(|e| Fail::usage(format!("{e}; maps: {MAPS}")))?;
        opt.selected_to_active = !selected.is_empty();
        if let Some(e) = extrusion { opt.cage_extrusion = e; }
        if let Some(r) = ray { opt.max_ray_distance = r; }
        if let Some(m) = margin { opt.margin = m; }
        opt.samples = samples.unwrap_or(match map { "ao" | "combined" | "diffuse" => 64, _ => 4 });
        opt.clear = true;
        let mut target = BakeTarget::new(w, h);
        let start = std::time::Instant::now();
        let made = if gpu { match xen_gpu::bake(&scene, active, &selected, &mut target, &opt) {
            Err(xen_core::XenError::Unsupported(w)) => { eprintln!("xen: baking on the CPU, because the GPU does not support {w}"); gpu = false; None }
            r => Some(r?),
        } } else { None };
        let stats = match made { Some(s) => s, None => bake(&scene, active, &selected, &mut target, &opt)? };
        // Colour is stored as sRGB, data as it is.
        let colour = matches!(kind.as_str(), "EMIT" | "DIFFUSE" | "COMBINED" | "GLOSSY" | "TRANSMISSION");
        let data = kind == "POSITION" || exr;
        let ext = if data { "exr" } else { "png" };
        let path = out.join(format!("{}_{}.{ext}", low.replace(['/', '\\', ':'], "_"), map.to_ascii_lowercase()));
        let mut image = Image::generated(&kind, 1, 1, [0.0; 4], data);
        (image.width, image.height) = (w, h);
        image.file_channels = 3;
        if data {
            image.colorspace = if colour { "Linear Rec.709".into() } else { "Non-Color".into() };
            image.pixels = Some(Pixels::F32(Arc::new(target.pixels.iter().flatten().copied().collect())));
        } else {
            image.colorspace = if colour { "sRGB".into() } else { "Non-Color".into() };
            let px = target.pixels.iter().flat_map(|p| {
                let e = |v: f32| ((if colour { xen_io::image::linear_to_srgb(v.max(0.0)) } else { v }).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                [e(p[0]), e(p[1]), e(p[2]), 255]
            }).collect();
            image.pixels = Some(Pixels::U8(Arc::new(px)));
        }
        std::fs::create_dir_all(&out)?;
        xen_io::image::save(&image, &path, &xen_io::image::SaveOptions { color_depth: if data { 32 } else { 8 }, ..Default::default() })?;
        println!("{}", path.display());
        eprintln!("xen: {map}: {} of {} texels covered, {} missed, {} overlapped, {} faces without UV area, {:.2} s", stats.covered, stats.texels, stats.missed, stats.overlapped, stats.no_uv_faces.len(), start.elapsed().as_secs_f32());
    }
    Ok(())
}
