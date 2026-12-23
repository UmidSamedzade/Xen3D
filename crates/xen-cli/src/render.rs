//! `xen render` and `xen sheet`.
use crate::{canvas::Canvas, cli::{self, Args, Fail, Res}, load, view_math::{self as vm, ViewSpec}};
use std::path::{Path, PathBuf};
use xen_core::{Document, EvalScene, Id, Object};
use xen_gpu::preview::{Matcap, Preview, PreviewOptions, Style, View};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Engine { Gpu, Cpu, Preview }
impl Engine {
    /// The GPU path tracer where the hardware allows it, else the CPU one.
    pub fn auto() -> Self {
        if !xen_gpu::available().is_ok_and(|g| g.ray_query) { return Self::Cpu; }
        if xen_gpu::ready() { return Self::Gpu; }
        // Compiling the kernels takes longer than a picture: do it in the background for next time.
        match crate::doctor::spawn_gpu_prepare() {
            Ok(()) => eprintln!("xen: rendering on the CPU while the GPU kernels are compiled in the background (once per machine)"),
            Err(e) => eprintln!("xen: rendering on the CPU; the GPU kernels could not be prepared: {}", e.msg),
        }
        Self::Cpu
    }
    pub fn parse(s: &str) -> Res<Self> {
        match s.to_ascii_lowercase().as_str() {
            "gpu" => Ok(Self::Gpu), "cpu" => Ok(Self::Cpu), "preview" => Ok(Self::Preview),
            "auto" => Ok(Self::auto()),
            _ => Err(Fail::usage(format!("unknown engine '{s}'; use auto, gpu, cpu or preview"))),
        }
    }
}

/// Everything about how pictures are made, shared by the command line and MCP.
#[derive(Clone, Debug)]
pub struct Look {
    pub engine: Engine,
    pub width: u32,
    pub height: u32,
    pub samples: Option<u32>,
    pub style: Style,
    pub wire: bool,
    pub ruler: bool,
    pub dimensions: bool,
    pub names: bool,
    pub objects: Vec<Id<Object>>,
    pub zoom: f32,
    /// Brightness behind an unlit file's objects; None: what suits them.
    pub backdrop: Option<f32>,
    /// Millimetres, on a sensor 36 mm wide.
    pub lens: f32,
    /// What was asked for that only the preview engine draws.
    pub drawn: Vec<&'static str>,
}
impl Look {
    /// The path tracers show materials and light as they are: styles and overlays are refused there instead of dropped.
    pub fn sure(&self) -> Res { if self.engine != Engine::Preview && let Some(x) = self.drawn.first() { return Err(Fail::usage(format!("{x} is drawn only by the preview engine; use engine preview, or leave {x} out"))); } Ok(()) }
}
impl Default for Look {
    fn default() -> Self { Self { engine: Engine::Preview, width: 1600, height: 1152, samples: None, style: Style::Solid, wire: false, ruler: false, dimensions: false, names: false, objects: vec![], zoom: 1.0, backdrop: None, lens: 50.0, drawn: vec![] } }
}

pub const STYLES: &str = "solid clay metal zebra wire material albedo normals faces uv id matid depth";
pub fn parse_style(s: &str) -> Res<(Style, Matcap)> {
    let m = Matcap::Clay;
    Ok(match s.to_ascii_lowercase().as_str() {
        "solid" => (Style::Solid, m), "clay" => (Style::Matcap, m), "metal" => (Style::Matcap, Matcap::Metal), "zebra" => (Style::Matcap, Matcap::Zebra),
        "wire" => (Style::Wire, m), "material" => (Style::Material, m), "albedo" => (Style::Albedo, m), "normals" => (Style::Normals, m),
        "faces" => (Style::FaceOrientation, m), "uv" => (Style::Uv, m), "id" => (Style::Id, m), "matid" => (Style::MaterialId, m), "depth" => (Style::Depth, m),
        _ => return Err(Fail::usage(format!("unknown style '{s}'; styles: {STYLES}"))),
    })
}

fn preview_options(look: &Look, matcap: Matcap) -> PreviewOptions {
    let mut o = PreviewOptions { width: look.width, height: look.height, style: look.style, matcap, only: look.objects.clone(), ..Default::default() };
    o.overlays.wire = look.wire;
    o.overlays.ruler = look.ruler;
    o.overlays.bounds = look.dimensions;
    o.overlays.names = look.names;
    o
}

/// A ruler takes a strip of the picture, so the subject is framed a little smaller.
fn framing_zoom(look: &Look) -> f32 { if look.ruler { look.zoom * 0.88 } else { look.zoom } }

/// One picture a view, as top-down canvases. `studio` notes for the caller come back in the second value.
pub fn pictures(doc: &Document, frame: Option<f32>, views: &[(String, ViewSpec)], look: &Look, matcap: Matcap, progress: bool) -> Res<(Vec<Canvas>, Vec<String>)> {
    let mut notes = vec![];
    let aspect = look.width as f32 / look.height as f32;
    if look.engine == Engine::Preview {
        let scene = load::evaluate(doc, frame, false)?;
        let cameras: Vec<View> = views.iter().map(|(_, v)| Ok(match v {
            ViewSpec::Camera => View::SceneCamera,
            v => View::Camera(Box::new(vm::camera_for(&scene, *v, &look.objects, aspect, framing_zoom(look), look.lens)?)),
        })).collect::<Res<_>>()?;
        let mut preview = Preview::new(&scene)?;
        let out = preview.render(&cameras, &preview_options(look, matcap))?;
        if look.style == Style::Material { notes.extend(xen_eval::unshown(&scene)); }
        return Ok((out.iter().map(|p| Canvas::from_bottom_up(look.width, look.height, p)).collect(), notes));
    }
    let mut lit = doc.clone();
    let floor = vm::light_if_dark(&mut lit, look.backdrop)?;
    if floor.is_some() && let Some(n) = look.backdrop.and_then(|b| vm::pale(doc, b)) { notes.push(n); }
    if floor.is_some() { notes.push("the file has no light and no world: lit by the studio setup (3 suns, a floor; --backdrop light|grey|dark|0..1)".into()); }
    else if look.backdrop.is_some() { notes.push("--backdrop has no effect: the file has its own light or world".into()); }
    let mut scene = load::evaluate(&lit, frame, true)?;
    let studio = vm::Studio::new(&mut scene, floor, &look.objects);
    let mut out = vec![];
    for (name, view) in views {
        let camera = vm::camera_for(&scene, *view, &look.objects, aspect, look.zoom, look.lens)?;
        let original = scene.camera.replace(camera);
        studio.show(&mut scene);
        let image = path_trace(&scene, look, name, progress);
        scene.camera = original;
        studio.hide(&mut scene);
        out.push(image?);
    }
    Ok((out, notes))
}

fn path_trace(scene: &EvalScene, look: &Look, name: &str, progress: bool) -> Res<Canvas> {
    let mut opt = xen_render::RenderOptions::from_scene(scene);
    (opt.width, opt.height, opt.crop) = (look.width, look.height, None);
    opt.samples = look.samples.unwrap_or(opt.samples.min(128));
    let last = std::sync::atomic::AtomicU32::new(0);
    let report = |f: f32| {
        let pct = (f * 10.0) as u32 * 10;
        if progress && last.fetch_max(pct, std::sync::atomic::Ordering::Relaxed) < pct { eprintln!("xen: {name} {pct}%"); }
        true
    };
    let frame = match look.engine {
        Engine::Cpu => xen_render::render(scene, &opt, &report)?,
        _ => gpu_render(scene, &opt, &report)?,
    };
    if progress {
        let s = &frame.stats;
        eprintln!("xen: {name}: set-up {:.2} s, sampling {:.2} s, denoise {:.2} s", s.prepare.as_secs_f32(), s.trace.as_secs_f32(), s.denoise.as_secs_f32());
    }
    let display = xen_render::to_display(&frame, scene.doc.scene.get("ColorManagedViewSettings"), 1.0)?;
    Ok(Canvas::from_bottom_up(frame.width, frame.height, &display))
}

fn gpu_render(scene: &EvalScene, opt: &xen_render::RenderOptions, report: &dyn Fn(f32) -> bool) -> xen_core::Result<xen_render::Frame> {
    xen_gpu::render(scene, opt, report)
}

/// `name` or `name_view.png` next to each other.
fn view_path(out: &Path, view: &str, many: bool) -> PathBuf {
    if !many { return out.to_path_buf(); }
    let stem = out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = out.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "png".into());
    out.with_file_name(format!("{stem}_{}.{ext}", view.replace(':', "_")))
}

/// Options `render` and `sheet` share; returns the matcap.
fn common(a: &mut Args, look: &mut Look) -> Res<Matcap> {
    if let Some(e) = a.value("--engine")? { look.engine = Engine::parse(&e)?; }
    look.samples = a.parsed("--spp")?.or(a.parsed("--samples")?);
    let mut matcap = Matcap::Clay;
    if let Some(s) = a.value("--style")? { (look.style, matcap) = parse_style(&s)?; if look.style != Style::Material { look.drawn.push("--style"); } }
    look.wire = a.flag("--wire");
    look.ruler = a.flag("--ruler");
    look.dimensions = a.flag("--dimensions");
    look.names = a.flag("--names");
    for (on, x) in [(look.wire, "--wire"), (look.ruler, "--ruler"), (look.dimensions, "--dimensions"), (look.names, "--names")] { if on { look.drawn.push(x); } }
    look.backdrop = a.value("--backdrop")?.map(|s| vm::backdrop(&s)).transpose()?;
    if let Some(l) = a.parsed::<f32>("--lens")? { if !(1.0..=5000.0).contains(&l) { return Err(Fail::usage("--lens is in millimetres, 1 to 5000")); } look.lens = l; }
    look.zoom = a.parsed("--zoom")?.unwrap_or(1.0);
    Ok(matcap)
}

pub fn render(mut a: Args) -> Res {
    let mut look = Look::default();
    let explicit = a.value("--engine")?;
    look.engine = Engine::parse(explicit.as_deref().unwrap_or("auto"))?;
    let size = a.value("--size")?.map(|s| cli::size(&s)).transpose()?;
    let views = a.value("--view")?;
    let out = a.value("--out")?.or(a.value("-o")?);
    let frame: Option<f32> = a.parsed("--frame")?;
    let ortho = a.flag("--ortho");
    let objects = a.value("--objects")?;
    let looks = a.values("--look")?; let looks = if looks.is_empty() { None } else { Some(vm::parse_looks(&looks.join(";"))?) };
    let matcap = common(&mut a, &mut look)?;
    if explicit.is_none() && let Some(x) = look.drawn.first() { eprintln!("xen: {x}: drawn by the preview engine, not path traced"); look.engine = Engine::Preview; }
    look.sure()?;
    let ortho = ortho || (look.ruler && look.engine == Engine::Preview);
    let files = a.finish()?;
    let [file] = files.as_slice() else { return Err(Fail::usage("usage: xen render FILE [--view front,left34] [--out picture.png]; see `xen render --help`")) };
    let doc = load::open(Path::new(file))?;
    let r = doc.scene.get("RenderSettings");
    let scaled = |k: &str| (r.i32(k) as i64 * r.i32("resolution_percentage") as i64 / 100).max(1) as u32;
    (look.width, look.height) = size.unwrap_or((scaled("resolution_x"), scaled("resolution_y")));
    if let Some(n) = &objects { look.objects = load::named(&doc, n)?; }
    let views = if let (Some(l), None) = (&looks, &views) { l.clone() } else { vm::parse_views(&views.unwrap_or_else(|| if doc.scene.camera.is_some() { "camera".into() } else { "left34".into() }), ortho)?.into_iter().chain(looks.into_iter().flatten()).collect() };
    let out = PathBuf::from(out.unwrap_or_else(|| "render.png".into()));
    let start = std::time::Instant::now();
    let (images, notes) = pictures(&doc, frame, &views, &look, matcap, true)?;
    for n in notes { eprintln!("xen: {n}"); }
    for ((name, _), image) in views.iter().zip(&images) {
        let path = view_path(&out, name, views.len() > 1);
        image.save(&path)?;
        println!("{}", path.display());
    }
    eprintln!("xen: {} picture(s) {}x{}, {:?} engine, {:.2} s", images.len(), look.width, look.height, look.engine, start.elapsed().as_secs_f32());
    Ok(())
}

/// Pictures in a grid, each with its caption.
pub fn grid(images: &[Canvas], captions: &[String], columns: usize) -> Canvas {
    let (w, h) = images.first().map(|c| (c.w, c.h)).unwrap_or((1, 1));
    let columns = columns.clamp(1, images.len().max(1));
    let rows = images.len().div_ceil(columns);
    const GAP: u32 = 4;
    let mut sheet = Canvas::new(columns as u32 * (w + GAP) - GAP, rows as u32 * (h + GAP) - GAP, [12, 12, 14, 255]);
    let k = ((w / 400) as i32).clamp(1, 3);
    // Cells left over carry on the backdrop of the last picture, not black.
    if let Some(last) = images.last() {
        for i in images.len()..rows * columns {
            let mut blank = Canvas::new(w, h, [0, 0, 0, 255]);
            for (y, row) in blank.px.chunks_exact_mut(w as usize).enumerate() { row.fill(last.px[y * w as usize + w as usize - 1]); }
            sheet.blit(&blank, (i % columns) as u32 * (w + GAP), (i / columns) as u32 * (h + GAP));
        }
    }
    for (i, (image, caption)) in images.iter().zip(captions).enumerate() {
        let (x, y) = ((i % columns) as u32 * (w + GAP), (i / columns) as u32 * (h + GAP));
        sheet.blit(image, x, y);
        // Upper left, clear of the ruler along the bottom and left.
        sheet.label(x as i32 + 18 * k, y as i32 + 3 * k, caption, k);
    }
    sheet
}

/// The squarest grid that is full, at most twice as wide as tall; else the square's side.
pub fn columns_for(count: usize, pairs: bool) -> usize {
    let step = if pairs { 2 } else { 1 };
    let square = (count as f32).sqrt().ceil() as usize;
    (square..=count).find(|c| c.is_multiple_of(step) && count.is_multiple_of(*c) && *c <= 2 * (count / c)).unwrap_or_else(|| square.next_multiple_of(step))
}

/// A sheet of `views`, of one document or of two side by side (before, after).
pub fn contact_sheet(docs: &[(&str, &Document)], frame: Option<f32>, views: &[(String, ViewSpec)], look: &Look, matcap: Matcap, columns: Option<usize>) -> Res<(Canvas, Vec<String>)> {
    let mut all_notes = vec![];
    let mut per_doc = vec![];
    // Both sides are framed on the union, so that sizes compare.
    let mut union: Option<(xen_core::Vec3, xen_core::Vec3)> = None;
    if docs.len() > 1 {
        for (_, d) in docs {
            if let Some((a, b)) = vm::bounds(&load::evaluate(d, frame, false)?, &[]) { union = Some(union.map_or((a, b), |(x, y)| (x.min(a), y.max(b)))); }
        }
    }
    for (label, doc) in docs {
        let (images, notes) = match union {
            Some((lo, hi)) if look.engine == Engine::Preview => {
                let scene = load::evaluate(doc, frame, false)?;
                let aspect = look.width as f32 / look.height as f32;
                let cameras: Vec<View> = views.iter().map(|(_, v)| Ok(match v {
                    ViewSpec::Camera => View::SceneCamera,
                    ViewSpec::Orbit { azimuth, elevation, ortho } => View::Camera(Box::new(vm::framed(&|| xen_gpu::camera::corners(lo, hi).to_vec(), *azimuth, *elevation, *ortho, aspect, framing_zoom(look), look.lens))),
                    v => View::Camera(Box::new(vm::camera_for(&scene, *v, &look.objects, aspect, look.zoom, look.lens)?)),
                })).collect::<Res<_>>()?;
                let out = Preview::new(&scene)?.render(&cameras, &preview_options(look, matcap))?;
                (out.iter().map(|p| Canvas::from_bottom_up(look.width, look.height, p)).collect(), if look.style == Style::Material { xen_eval::unshown(&scene).into_iter().collect() } else { vec![] })
            }
            _ => pictures(doc, frame, views, look, matcap, false)?,
        };
        all_notes.extend(notes);
        per_doc.push((label, images));
    }
    let (mut images, mut captions) = (vec![], vec![]);
    for (v, (name, _)) in views.iter().enumerate() {
        for (label, set) in &per_doc {
            images.push(set[v].clone());
            captions.push(if label.is_empty() { name.clone() } else { format!("{name} - {label}") });
        }
    }
    let columns = columns.unwrap_or_else(|| columns_for(images.len(), docs.len() > 1));
    Ok((grid(&images, &captions, columns), all_notes))
}

pub fn sheet(mut a: Args) -> Res {
    let mut look = Look::default();
    let size = a.value("--size")?.map(|s| cli::size(&s)).transpose()?;
    let views = a.value("--views")?.or(a.value("--view")?);
    let out = PathBuf::from(a.value("--out")?.or(a.value("-o")?).unwrap_or_else(|| "sheet.png".into()));
    let frame: Option<f32> = a.parsed("--frame")?;
    let ortho = a.flag("--ortho");
    let columns: Option<usize> = a.parsed("--columns")?;
    let objects = a.value("--objects")?;
    let looks = a.values("--look")?; let looks = if looks.is_empty() { None } else { Some(vm::parse_looks(&looks.join(";"))?) };
    let matcap = common(&mut a, &mut look)?; look.sure()?;
    let files = a.finish()?;
    if files.is_empty() || files.len() > 2 { return Err(Fail::usage("usage: xen sheet FILE [AFTER_FILE] [--views front,right,top,left34] [--ruler] --out sheet.png")); }
    (look.width, look.height) = size.unwrap_or((640, 640));
    // A ruler only means something in orthographic views.
    let ortho = ortho || look.ruler;
    let docs: Vec<Document> = files.iter().map(|f| load::open(Path::new(f))).collect::<Res<_>>()?;
    if let Some(n) = &objects { look.objects = load::named(&docs[0], n)?; }
    let views = if let (Some(l), None) = (&looks, &views) { l.clone() } else { vm::parse_views(&views.unwrap_or_else(|| "front,right,back,left,top,left34,right34,rear34".into()), ortho)?.into_iter().chain(looks.into_iter().flatten()).collect() };
    let labelled: Vec<(&str, &Document)> = docs.iter().enumerate().map(|(i, d)| (if docs.len() == 1 { "" } else if i == 0 { "before" } else { "after" }, d)).collect();
    let start = std::time::Instant::now();
    let (image, notes) = contact_sheet(&labelled, frame, &views, &look, matcap, columns)?;
    for n in notes { eprintln!("xen: {n}"); }
    image.save(&out)?;
    println!("{}", out.display());
    eprintln!("xen: {}x{} sheet in {:.2} s", image.w, image.h, start.elapsed().as_secs_f32());
    Ok(())
}
