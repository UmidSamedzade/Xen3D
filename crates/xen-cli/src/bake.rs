//! `xen bake`: high to low (or self) texture baking, one file a map.
use crate::{cli::{self, Args, Fail, Res}, load};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xen_core::{EvalScene, Id, Image, Mat4, Mesh, Object, Pixels, Vec3};
use xen_mesh::query::Bvh;
use xen_render::bake::{BakeOptions, BakeTarget, bake};

const MAPS: &str = "normal ao emit diffuse roughness position combined glossy transmission uv";

/// The low mesh in the world, to measure how far the rays may start off it.
struct Near { mesh: Mesh, tree: Bvh, scale: f32, size: f32 }
fn placed(s: &EvalScene, o: Id<Object>) -> Option<(Mesh, Mat4)> { let i = s.instances.iter().find(|i| i.object == o)?; let mut m = (*i.mesh).clone(); m.transform(&i.matrix); Some((m, i.matrix)) }
impl Near {
    fn new(s: &EvalScene, low: Id<Object>) -> Option<Self> {
        let (mesh, at) = placed(s, low)?; let (lo, hi) = mesh.positions.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, p| (a.0.min(*p), a.1.max(*p)));
        Some(Self { tree: Bvh::new(&mesh), scale: at.determinant().abs().cbrt().max(1e-9), size: (hi - lo).length(), mesh })
    }
    /// 15 % more than the high meshes stand out at most, within 0.1 % and 10 % of the size of the low one.
    fn reach(&self, s: &EvalScene, high: &[Id<Object>]) -> f32 {
        let far = high.iter().filter_map(|h| placed(s, *h)).flat_map(|(m, _)| { let step = (m.positions.len() / 40_000).max(1); m.positions.into_iter().step_by(step) })
            .filter_map(|p| self.tree.nearest(p, self.size * 0.1).filter(|h| (p - h.position).dot(h.normal) > 0.0).map(|h| h.distance)).fold(0.0, f32::max);
        (far * 1.15).clamp(self.size * 0.001, self.size * 0.1)
    }
    /// How many faces have another wall nearer than `lift` in front of them, and the smallest such gap.
    fn behind(&self, lift: f32) -> Option<(usize, f32)> {
        let (m, mut count, mut gap, mut part, mut all) = (&self.mesh, 0, f32::INFINITY, 0.0, 0.0);
        for f in (0..m.faces_len()).step_by((m.faces_len() / 4000).max(1)) { let (w, n) = (m.face_area(f), m.face_normal(f)); all += w; if let Some(h) = self.tree.ray_cast(m.face_center(f) + n * lift * 1e-3, n, lift) { count += 1; part += w; gap = gap.min(h.distance); } }
        (part > all * 0.002).then_some((count, gap))
    }
}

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
    let files = a.finish()?;
    let ([file], Some(low)) = (files.as_slice(), low) else { return Err(Fail::usage("usage: xen bake FILE --low OBJECT [--high A,B] [--maps normal,ao] [--size 2048] --out DIR")) };
    let doc = load::open(Path::new(file))?;
    let active = load::named(&doc, &low)?[0];
    let selected = high.as_deref().map(|n| load::named(&doc, n)).transpose()?.unwrap_or_default();
    let scene = load::evaluate(&doc, None, true)?; let near = if selected.is_empty() { None } else { Near::new(&scene, active) };
    let fit = near.as_ref().map(|n| n.reach(&scene, &selected)); let mut told = false;
    for map in maps.split(',').filter(|m| !m.is_empty()) {
        let kind = map.to_ascii_uppercase();
        let mut opt = BakeOptions::from_scene(&scene, &kind).map_err(|e| Fail::usage(format!("{e}; maps: {MAPS}")))?;
        opt.selected_to_active = !selected.is_empty();
        // Rays start this far off in the low mesh's own measure. Without a word from the caller or the file it fits what stands out.
        let scale = near.as_ref().map_or(1.0, |n| n.scale); let lift = extrusion.or((opt.cage_extrusion > 0.0).then_some(opt.cage_extrusion * scale)).or(fit).unwrap_or(0.0); opt.cage_extrusion = lift / scale; let caged = opt.use_cage && opt.cage_object.is_some();
        if let (false, false, Some((n, gap))) = (told, caged, near.as_ref().and_then(|n| n.behind(lift))) { told = true; eprintln!("xen: warning: the rays start {:.3} mm off '{low}', but {n} of its faces have another wall only {:.3} mm in front of them: there the maps show the wrong side; set --extrusion below that gap", lift * 1000.0, gap * 1000.0); }
        if let Some(r) = ray { opt.max_ray_distance = r; }
        if let Some(m) = margin { opt.margin = m; }
        opt.samples = samples.unwrap_or(match map { "ao" | "combined" | "diffuse" => 64, _ => 4 });
        opt.clear = true;
        let mut target = BakeTarget::new(w, h);
        let start = std::time::Instant::now();
        let stats = bake(&scene, active, &selected, &mut target, &opt)?;
        if near.is_some() && stats.missed * 200 > stats.texels { eprintln!("xen: warning: {map}: {} of {} texels hit no high mesh and stay empty: raise --extrusion ({:.3} mm), or close the high mesh", stats.missed, stats.texels, lift * 1000.0); }
        if near.is_some() && kind == "NORMAL" {
            let inward = target.pixels.iter().filter(|p| p[2] < 0.45 && p[0] + p[1] + p[2] > 0.3).count() as u64;
            if inward * 500 > stats.covered { eprintln!("xen: warning: {map}: {inward} of {} texels face into the surface: something stands out further than --extrusion ({:.3} mm), or that reaches behind an opposite wall", stats.covered, lift * 1000.0); }
        }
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
