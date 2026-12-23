//! `xen view`: a window for the person. xen-gpu draws the 3D view straight into the window and lays the panels,
//! drawn on the CPU, over it. Where that is not possible (no wgpu surface) pictures are read back and shown
//! through softbuffer, and the viewer says so.
use crate::{canvas::Canvas, cli::{self, Args, Fail, Res}, load, render, view_math as vm};
use std::{collections::{BTreeMap, HashSet}, num::NonZeroU32, path::PathBuf, sync::{Arc, atomic::{AtomicU64, Ordering}, mpsc}, time::{Duration, Instant, SystemTime}};
use winit::{
    application::ApplicationHandler, dpi::PhysicalSize,
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};
use xen_core::{Document, EvalScene, Id, Object, Vec3};
use serde_json::json;
use xen_gpu::preview::{Matcap, Preview, PreviewOptions, Screen, Style, View};

const BACK: [u8; 4] = [24, 25, 29, 255];
const PANEL: [u8; 4] = [33, 35, 40, 255];
const TEXT: [u8; 4] = [222, 224, 230, 255];
const DIM: [u8; 4] = [128, 132, 142, 255];
const ACCENT: [u8; 4] = [88, 142, 255, 255];
const MODES: [(&str, Mode); 4] = [("1 Solid", Mode::Solid), ("2 Wire", Mode::Wire), ("3 Material", Mode::Material), ("4 Traced", Mode::Traced)];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode { Solid, Wire, Material, Traced }

#[derive(Clone, Copy)]
struct Orbit { target: Vec3, azimuth: f32, elevation: f32, distance: f32, ortho: bool }

/// Areas that react to a click.
#[derive(Clone, Copy)]
enum Action { Mode(Mode), Select(Id<Object>), Toggle(Id<Object>), Play, Press(&'static str) }

/// Toolbar buttons beside the modes: label, the key that does the same.
const TOOLS: [(&str, &str); 7] = [("Wire", "w"), ("Ortho", "o"), ("Matcap", "m"), ("Front", "5"), ("Side", "6"), ("Top", "7"), ("Frame", "f")];

/// What a person does to the window; winit events and test scripts both end up here.
#[derive(Clone, Debug)]
enum Input { Move(f64, f64), Button(MouseButton, bool), Wheel(f32), Key(String) }

struct Loaded { doc: Document, scene: EvalScene, preview: Preview }

struct State {
    path: PathBuf,
    loaded: Option<Loaded>,
    error: Option<String>,
    stamp: Option<(SystemTime, u64)>,
    orbit: Orbit,
    mode: Mode,
    hidden: HashSet<Id<Object>>,
    /// What the person switched on or off, by name; everything else shows as the file says.
    choices: BTreeMap<String, bool>,
    wire: bool,
    matcap: Matcap,
    /// The panels, kept until something they show changes.
    panels: Option<Canvas>,
    draw_ms: f32,
    /// The panels changed since the window last got them.
    fresh: bool,
    selected: Option<Id<Object>>,
    frame: f32,
    playing: bool,
    scroll: usize,
    buttons: Vec<([i32; 4], Action)>,
    viewport: [i32; 4],
    k: i32,
    /// The path traced picture of the current view, sharpening in the background.
    traced: Option<(Canvas, u32)>,
    generation: Arc<AtomicU64>,
    tracing: bool,
}

/// A picture from the background renderer.
struct Traced { generation: u64, samples: u32, image: Result<Canvas, String> }

/// The document with every object evaluated: what shows is chosen in the window.
fn shown_copy(doc: &Document) -> Document {
    let mut all = doc.clone();
    for id in all.objects.ids() { if let Some(o) = all.objects.get_mut(id) { let _ = o.props.set("hide_viewport", false); } }
    all
}

fn stamp(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    let real = load::sibling_xen(path).unwrap_or_else(|| path.to_path_buf());
    let m = real.metadata().ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl State {
    fn new(path: PathBuf) -> Self {
        Self { path, loaded: None, error: None, stamp: None, orbit: Orbit { target: Vec3::ZERO, azimuth: 35.0, elevation: 22.0, distance: 10.0, ortho: false }, mode: Mode::Solid, hidden: HashSet::new(), choices: BTreeMap::new(), wire: false, matcap: Matcap::Clay, panels: None, draw_ms: 0.0, fresh: true, selected: None, frame: 1.0, playing: false, scroll: 0, buttons: vec![], viewport: [0, 0, 1, 1], k: 2, traced: None, generation: Default::default(), tracing: false }
    }

    fn read(&self, doc: &Document, frame: f32) -> Res<(EvalScene, Preview)> {
        let (scene, problems) = load::evaluate_lenient(&shown_copy(doc), Some(frame))?;
        for p in problems { eprintln!("xen: note: {p}"); }
        let preview = Preview::new(&scene)?;
        Ok((scene, preview))
    }

    /// (Re)reads the file. A half written file keeps the previous picture and says why.
    fn reload(&mut self) {
        let first = self.loaded.is_none();
        self.stamp = stamp(&self.path);
        let result = load::open(&self.path).and_then(|doc| {
            if first { self.frame = doc.scene.frame; }
            let (scene, preview) = self.read(&doc, self.frame)?;
            Ok(Loaded { doc, scene, preview })
        });
        match result {
            Ok(l) => {
                // Ids are only good within one load.
                let name = self.selected.and_then(|s| self.loaded.as_ref()?.doc.objects.get(s).map(|o| o.name.clone()));
                if !first { self.selected = name.and_then(|n| l.doc.object_named(&n)); }
                self.loaded = Some(l);
                self.error = None;
                self.apply_visibility();
                if first { self.frame_objects(false); }
            }
            Err(e) => self.error = Some(e.msg),
        }
        self.invalidate();
    }

    /// Objects hidden in the file (render cutters, helpers) start unchecked.
    fn apply_visibility(&mut self) {
        let Some(l) = &self.loaded else { return };
        let in_hidden: std::collections::HashMap<Id<Object>, bool> = l.doc.scene_objects().into_iter().collect();
        self.hidden = l.doc.objects.iter().filter(|(id, o)| {
            let by_file = o.props.bool("hide_render") || o.props.bool("hide_viewport") || in_hidden.get(id).copied().unwrap_or(false);
            !self.choices.get(&o.name).copied().unwrap_or(!by_file)
        }).map(|x| x.0).collect();
        self.invalidate();
    }

    fn show(&mut self, id: Id<Object>, on: bool) {
        let Some(name) = self.loaded.as_ref().and_then(|l| l.doc.objects.get(id)).map(|o| o.name.clone()) else { return };
        self.choices.insert(name, on);
        self.apply_visibility();
    }

    fn set_frame(&mut self, frame: f32) {
        let Some(l) = &mut self.loaded else { return };
        let done = load::evaluate_lenient(&shown_copy(&l.doc), Some(frame)).and_then(|(scene, _)| {
            l.preview.update(&scene)?;
            l.scene = scene;
            Ok(())
        });
        match done {
            Ok(()) => { self.frame = frame; self.invalidate(); }
            Err(e) => { self.error = Some(e.msg); self.playing = false; self.panels = None; }
        }
    }

    fn invalidate(&mut self) {
        self.traced = None;
        self.tracing = false;
        self.panels = None;
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Frames the selection, or everything that shows.
    fn frame_objects(&mut self, selection: bool) {
        let Some(l) = &self.loaded else { return };
        let only: Vec<Id<Object>> = self.selected.filter(|_| selection).into_iter().collect();
        let found = if only.is_empty() { None } else { vm::bounds(&l.scene, &only) };
        let found = found.or_else(|| { let shown = self.visible(); if shown.is_empty() { None } else { vm::bounds(&l.scene, &shown) } }).or_else(|| vm::bounds(&l.scene, &[]));
        let (lo, hi) = found.unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
        self.orbit.target = (lo + hi) * 0.5;
        // The bounding sphere fits the narrower side of the viewport (50 mm lens).
        let [_, _, w, h] = self.viewport.map(|v| v.max(1) as f32);
        let half = (0.36 * w.min(h) / w.max(h)).atan();
        self.orbit.distance = ((hi - lo).length() * 0.5).max(1e-3) / half.sin() * 1.02;
        self.invalidate();
    }

    fn camera(&self) -> xen_core::EvalCamera {
        let o = self.orbit;
        let (dir, up) = vm::axes(o.azimuth, o.elevation);
        let right = dir.cross(up).normalize();
        let kind: Vec<(&str, xen_core::PropValue)> = if o.ortho { vec![("type", "ORTHO".into()), ("ortho_scale", (o.distance * 0.72).into())] } else { vec![("type", "PERSP".into()), ("lens", 50.0f32.into()), ("sensor_width", 36.0f32.into())] };
        let mut props = kind;
        props.push(("sensor_fit", "AUTO".into()));
        props.push(("clip_start", (o.distance * 0.01).into()));
        props.push(("clip_end", (o.distance * 40.0).into()));
        let rot = xen_core::Mat4::from_mat3(xen_core::Mat3::from_cols(right, up, -dir));
        let matrix = xen_core::Mat4::from_translation(o.target - dir * o.distance) * rot;
        xen_core::EvalCamera { motion: None, object: Id::from_raw(u32::MAX, 0), camera: vm::camera(&props), matrix, focus: None }
    }

    fn visible(&self) -> Vec<Id<Object>> {
        self.loaded.as_ref().map(|l| l.scene.instances.iter().map(|i| i.object).filter(|i| !self.hidden.contains(i)).collect()).unwrap_or_default()
    }

    /// The object under a viewport pixel.
    fn pick(&self, x: f64, y: f64) -> Option<Id<Object>> {
        let l = self.loaded.as_ref()?;
        let [vx, vy, w, h] = self.viewport.map(|v| v as f32);
        let (nx, ny) = ((x as f32 - vx) / w * 2.0 - 1.0, 1.0 - (y as f32 - vy) / h * 2.0);
        let camera = self.camera();
        let longer = w.max(h);
        let (sx, sy) = (nx * w / longer, ny * h / longer);
        let (origin, dir) = if self.orbit.ortho {
            let half = self.orbit.distance * 0.36;
            (camera.matrix.transform_point3(Vec3::new(sx * half, sy * half, 0.0)), camera.matrix.transform_vector3(Vec3::NEG_Z))
        } else {
            (camera.matrix.transform_point3(Vec3::ZERO), camera.matrix.transform_vector3(Vec3::new(sx * 0.36, sy * 0.36, -1.0)).normalize())
        };
        l.scene.instances.iter().filter(|i| !self.hidden.contains(&i.object)).filter_map(|i| {
            let inv = i.matrix.inverse();
            let (o, d) = (inv.transform_point3(origin), inv.transform_vector3(dir));
            let scale = d.length();
            if !(scale > 0.0 && scale.is_finite()) { return None; }
            let hit = xen_mesh::query::Bvh::new(&i.mesh).ray_cast(o, d / scale, f32::MAX)?;
            Some((i.object, hit.distance / scale))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|h| h.0)
    }

    /// What the preview should draw now, or None when the 3D view comes from elsewhere (path traced, nothing to show).
    /// While the camera moves, one sample a pixel keeps up with the hand.
    fn request(&self, moving: bool) -> Option<(View, PreviewOptions)> {
        let l = self.loaded.as_ref()?;
        let [_, _, w, h] = self.viewport.map(|v| v as u32);
        if self.mode == Mode::Traced && self.traced.as_ref().is_some_and(|(i, _)| (i.w, i.h) == (w, h)) { return None; }
        let visible = self.visible();
        if visible.is_empty() { return None; }
        let style = match self.mode { Mode::Material => Style::Material, Mode::Wire => Style::Wire, _ => Style::Matcap };
        let mut o = PreviewOptions { width: w, height: h, style, matcap: self.matcap, only: visible, show_hidden: true, supersample: if moving { 1 } else { 2 }, ..Default::default() };
        o.overlays.grid = true;
        o.overlays.axes = true;
        o.overlays.wire = self.wire;
        if let Some(s) = self.selected && let Some(b) = vm::bounds(&l.scene, &[s]) {
            o.overlays.bounds = true;
            o.framing.bounds = Some(b);
        }
        Some((View::Camera(Box::new(self.camera())), o))
    }

    fn picture(&mut self, moving: bool) -> Res<Canvas> {
        let [_, _, w, h] = self.viewport.map(|v| v as u32);
        let request = self.request(moving);
        if let (Some((view, o)), Some(l)) = (request, &mut self.loaded) {
            let picture = l.preview.render(&[view], &o)?.remove(0);
            return Ok(Canvas::from_bottom_up(w, h, &picture));
        }
        Ok(match &self.traced { Some((image, _)) if self.mode == Mode::Traced && (image.w, image.h) == (w, h) => image.clone(), _ => Canvas::new(w, h, BACK) })
    }

    fn ensure_panels(&mut self, width: u32, height: u32) {
        if self.panels.as_ref().is_none_or(|p| (p.w, p.h) != (width, height)) {
            self.panels = Some(self.draw_panels(width, height));
            self.fresh = true;
        }
    }

    /// One frame on the GPU surface. `spare` draws nothing and stands in when no file is loaded.
    fn show_on(&mut self, screen: &mut Screen, spare: &mut Preview, width: u32, height: u32, moving: bool) -> Res {
        self.layout(width, height);
        let start = Instant::now();
        let request = self.request(moving);
        let rect = self.viewport.map(|v| v as u32);
        if request.is_some() { self.ensure_panels(width, height); }
        match (request, &mut self.loaded) {
            (Some((view, o)), Some(l)) => {
                let ui = self.panels.as_ref().filter(|_| self.fresh).map(|p| p.px.as_flattened());
                screen.present(&mut l.preview, &view, &o, rect, ui)?;
                self.fresh = false;
            }
            // Path traced, empty or unreadable: the whole window is composed here.
            _ => {
                let picture = self.compose(width, height, moving);
                let preview = match &mut self.loaded { Some(l) => &mut l.preview, None => spare };
                screen.present(preview, &View::SceneCamera, &PreviewOptions::default(), [0; 4], Some(picture.px.as_flattened()))?;
                // The panels must be sent again before the next GPU picture.
                self.fresh = true;
            }
        }
        self.draw_ms = start.elapsed().as_secs_f32() * 1000.0;
        Ok(())
    }

    /// Starts the background path tracer for the current view, if it is not running.
    fn trace(&mut self, send: Box<dyn Fn(Traced) + Send>) {
        if self.mode != Mode::Traced || self.tracing { return; }
        let Some(l) = &self.loaded else { return };
        self.tracing = true;
        let (w, h) = (self.viewport[2] as u32, self.viewport[3] as u32);
        let mut doc = l.doc.clone();
        for &id in &self.hidden { if let Some(o) = doc.objects.get_mut(id) { let _ = o.props.set("hide_render", true); } }
        let camera = self.camera();
        let frame = self.frame;
        let generation = self.generation.load(Ordering::SeqCst);
        let current = self.generation.clone();
        std::thread::spawn(move || {
            let run = || -> Res<()> {
                let floor = vm::light_if_dark(&mut doc, vm::GREY)?;
                let mut scene = load::evaluate(&doc, Some(frame), true)?;
                let studio = vm::Studio::new(&mut scene, floor, &[]);
                scene.camera = Some(camera);
                studio.show(&mut scene);
                let mut opt = xen_render::RenderOptions::from_scene(&scene);
                (opt.width, opt.height, opt.crop, opt.denoise, opt.adaptive_threshold) = (w, h, None, true, None);
                for samples in [2u32, 8, 32, 128] {
                    opt.samples = samples;
                    let live = || current.load(Ordering::SeqCst) == generation;
                    let frame = xen_render::render(&scene, &opt, &|_| live())?;
                    if !live() { return Ok(()); }
                    let display = xen_render::to_display(&frame, scene.doc.scene.get("ColorManagedViewSettings"), 1.0)?;
                    send(Traced { generation, samples, image: Ok(Canvas::from_bottom_up(w, h, &display)) });
                }
                Ok(())
            };
            if let Err(e) = run() { send(Traced { generation, samples: 0, image: Err(e.msg) }); }
        });
    }

    fn info_lines(&self) -> Vec<String> {
        let Some(l) = &self.loaded else { return vec![] };
        let tris = |m: &xen_core::Mesh| m.corners_len().saturating_sub(2 * m.faces_len());
        let mut out = vec![];
        if let Some(id) = self.selected && let Some(o) = l.doc.objects.get(id) {
            out.push(o.name.clone());
            if let Some(i) = l.scene.instances.iter().find(|i| i.object == id) {
                out.push(format!("{} verts  {} faces  {} tris", i.mesh.verts_len(), i.mesh.faces_len(), tris(&i.mesh)));
                if let Some((a, b)) = vm::bounds(&l.scene, &[id]) { let s = b - a; out.push(format!("size {:.4} x {:.4} x {:.4} m", s.x, s.y, s.z)); }
                let mats: Vec<&str> = i.materials.iter().flatten().filter_map(|&m| l.doc.materials.get(m)).map(|m| m.name.as_str()).collect();
                if !mats.is_empty() { out.push(format!("materials: {}", mats.join(", "))); }
            }
            let t = o.trs.location;
            out.push(format!("location {:.4} {:.4} {:.4}", t.x, t.y, t.z));
            if !o.modifiers.is_empty() { out.push(format!("modifiers: {}", o.modifiers.iter().map(|m| m.kind.as_str()).collect::<Vec<_>>().join(", "))); }
        } else {
            out.push(format!("objects: {}  tris: {}", l.doc.objects.len(), l.scene.instances.iter().map(|i| tris(&i.mesh)).sum::<usize>()));
            out.push("click an object to see it".into());
        }
        out
    }

    fn layout(&mut self, width: u32, height: u32) {
        let k = self.k;
        let (w, h) = (width as i32, height as i32);
        let side = (200 * k).min(w / 3);
        let top = 18 * k;
        let view = [side, top, (w - side).max(16), (h - top).max(16)];
        if view != self.viewport { self.viewport = view; self.invalidate(); }
    }

    /// The whole window: the 3D view with the panels over it.
    fn compose(&mut self, width: u32, height: u32, moving: bool) -> Canvas {
        self.layout(width, height);
        let mut c = Canvas::new(width, height, BACK);
        match self.picture(moving) {
            Ok(p) => c.blit(&p, self.viewport[0] as u32, self.viewport[1] as u32),
            Err(e) => { if self.error.as_deref() != Some(&e.msg) { self.error = Some(e.msg); self.panels = None; } }
        }
        self.ensure_panels(width, height);
        if let Some(p) = &self.panels { c.over(p); }
        c
    }

    /// Toolbar, object list and selection, transparent over the 3D view.
    fn draw_panels(&mut self, width: u32, height: u32) -> Canvas {
        let k = self.k;
        let mut c = Canvas::new(width, height, [0, 0, 0, 0]);
        self.buttons.clear();
        let (w, h) = (width as i32, height as i32);
        let [side, top, ..] = self.viewport;
        // Mode buttons.
        c.fill(0, 0, w, top, PANEL);
        let mut x = 4 * k;
        for (label, mode) in MODES {
            let bw = Canvas::text_width(label, k) + 10 * k;
            if self.mode == mode { c.fill(x, 2 * k, bw, 14 * k, ACCENT); }
            c.text(x + 5 * k, 5 * k, label, k, TEXT);
            self.buttons.push(([x, 2 * k, bw, 14 * k], Action::Mode(mode)));
            x += bw + 3 * k;
        }
        x += 8 * k;
        for (label, key) in TOOLS {
            let label = if key == "m" { if self.matcap == Matcap::Clay { "Light" } else { "Dark" } } else { label };
            let bw = Canvas::text_width(label, k) + 8 * k;
            if (key == "w" && self.wire) || (key == "o" && self.orbit.ortho) { c.fill(x, 2 * k, bw, 14 * k, [66, 92, 148, 255]); }
            c.text(x + 4 * k, 5 * k, label, k, TEXT);
            self.buttons.push(([x, 2 * k, bw, 14 * k], Action::Press(key)));
            x += bw + 2 * k;
        }
        if let Some(l) = &self.loaded && !l.doc.actions.is_empty() {
            let label = format!("{} frame {}", if self.playing { "Pause" } else { "Play" }, self.frame as i32);
            let bw = Canvas::text_width(&label, k) + 10 * k;
            c.text(x + 12 * k, 5 * k, &label, k, TEXT);
            self.buttons.push(([x + 7 * k, 2 * k, bw, 14 * k], Action::Play));
        }
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let nx = w - Canvas::text_width(&name, k) - 6 * k;
        if nx > x + 90 * k { c.text(nx, 5 * k, &name, k, DIM); }
        // Object list.
        c.fill(0, top, side, h - top, PANEL);
        c.text(6 * k, top + 5 * k, "OBJECTS", k, DIM);
        let row = 12 * k;
        let info = self.info_lines();
        let info_top = h - (info.len() as i32 * 10 * k + 12 * k);
        let fit = |s: &str, room: i32| { if Canvas::text_width(s, k) <= room { return s.to_string(); } let mut t: String = s.into(); while !t.is_empty() && Canvas::text_width(&format!("{t}.."), k) > room { t.pop(); } format!("{t}..") };
        let objects: Vec<(Id<Object>, String)> = self.loaded.as_ref().map(|l| l.doc.scene_objects().into_iter().filter_map(|(i, _)| Some((i, l.doc.objects.get(i)?.name.clone()))).collect()).unwrap_or_default();
        self.scroll = self.scroll.min(objects.len().saturating_sub(1));
        let mut y = top + 16 * k;
        for (id, name) in objects.iter().skip(self.scroll) {
            if y + row > info_top { c.text(6 * k, y, "...", k, DIM); break; }
            let chosen = self.selected == Some(*id);
            if chosen { c.fill(0, y - k, side, row, [58, 74, 110, 255]); }
            let shown = !self.hidden.contains(id);
            c.fill(6 * k, y + k, 7 * k, 7 * k, if shown { ACCENT } else { DIM });
            if !shown { c.fill(7 * k, y + 2 * k, 5 * k, 5 * k, PANEL); }
            c.text(17 * k, y + k, &fit(name, side - 20 * k), k, if shown { TEXT } else { DIM });
            self.buttons.push(([3 * k, y - k, 13 * k, row], Action::Toggle(*id)));
            self.buttons.push(([16 * k, y - k, side - 16 * k, row], Action::Select(*id)));
            y += row;
        }
        c.fill(0, info_top, side, h - info_top, [27, 29, 34, 255]);
        for (i, line) in info.iter().enumerate() {
            // Long lines run over into the viewport on a plate.
            let y = info_top + 6 * k + i as i32 * 10 * k;
            let over = Canvas::text_width(line, k) + 12 * k;
            if over > side { c.fill(side, y - 2 * k, over - side, 10 * k, [27, 29, 34, 230]); }
            c.text(6 * k, y, line, k, if i == 0 { TEXT } else { DIM });
        }
        if let Some((_, samples)) = &self.traced && self.mode == Mode::Traced { c.label(side + 6 * k, top + 6 * k, &format!("{samples} samples"), k); }
        else if self.mode == Mode::Traced { c.label(side + 6 * k, top + 6 * k, "rendering...", k); }
        if let Some(e) = &self.error {
            let room = ((w - side - 20 * k) / (7 * k)).max(10) as usize;
            let chars: Vec<char> = e.chars().collect();
            for (i, part) in chars.chunks(room).take(6).enumerate() { c.label(side + 6 * k, top + 20 * k + i as i32 * 11 * k, &part.iter().collect::<String>(), k); }
        }
        c
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::Mode(m) => { self.mode = m; self.invalidate(); }
            Action::Select(id) => { self.selected = if self.selected == Some(id) { None } else { Some(id) }; }
            Action::Toggle(id) => { let on = self.hidden.contains(&id); self.show(id, on); }
            Action::Play => self.playing = !self.playing,
            Action::Press(key) => self.key(key),
        }
        self.panels = None;
    }

    fn step(&mut self, by: f32) {
        let Some(l) = &self.loaded else { return };
        let s = l.doc.scene.get("Scene");
        let (a, b) = (s.i32("frame_start") as f32, s.i32("frame_end") as f32);
        let mut f = self.frame + by;
        if f > b { f = a; } else if f < a { f = b; }
        self.set_frame(f);
    }

    fn key(&mut self, key: &str) {
        let view = |s: &mut Self, az: f32, el: f32| { (s.orbit.azimuth, s.orbit.elevation, s.orbit.ortho) = (az, el, true); s.invalidate(); };
        match key {
            "space" => self.playing = !self.playing,
            "right" => self.step(1.0),
            "left" => self.step(-1.0),
            "escape" => self.selected = None,
            "home" => self.frame_objects(false),
            "1" => self.act(Action::Mode(Mode::Solid)),
            "2" => self.act(Action::Mode(Mode::Wire)),
            "3" => self.act(Action::Mode(Mode::Material)),
            "4" => self.act(Action::Mode(Mode::Traced)),
            "5" => view(self, 0.0, 0.0),
            "6" => view(self, 90.0, 0.0),
            "7" => view(self, 0.0, 90.0),
            "o" => { self.orbit.ortho = !self.orbit.ortho; self.invalidate(); }
            "w" => self.wire = !self.wire,
            "m" => self.matcap = if self.matcap == Matcap::Clay { Matcap::Metal } else { Matcap::Clay },
            "f" => self.frame_objects(true),
            "h" => if let Some(s) = self.selected.take() { self.show(s, false); },
            "a" => {
                let names: Vec<Id<Object>> = self.hidden.iter().copied().collect();
                for id in names { self.show(id, true); }
            }
            _ => {}
        }
        self.panels = None;
    }

    fn input(&mut self, input: Input, cursor: &mut (f64, f64), drag: &mut Option<(MouseButton, (f64, f64), bool)>) {
        match input {
            Input::Key(k) => self.key(&k),
            Input::Move(x, y) => {
                let (dx, dy) = ((x - cursor.0) as f32, (y - cursor.1) as f32);
                *cursor = (x, y);
                let Some((button, start, moved)) = drag else { return };
                *moved |= (x - start.0).abs() + (y - start.1).abs() > 4.0;
                let o = &mut self.orbit;
                if *button == MouseButton::Left {
                    o.azimuth -= dx * 0.4;
                    o.elevation = (o.elevation + dy * 0.4).clamp(-89.9, 89.9);
                } else {
                    let (dir, up) = vm::axes(o.azimuth, o.elevation);
                    let per_pixel = o.distance * 0.72 / self.viewport[2].max(self.viewport[3]) as f32;
                    o.target += (-dir.cross(up).normalize() * dx + up * dy) * per_pixel;
                }
                // Only the camera moved: the panels stay.
                self.traced = None;
                self.tracing = false;
                self.generation.fetch_add(1, Ordering::SeqCst);
            }
            Input::Button(button, down) => {
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                let inside = |r: [i32; 4]| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3];
                if down {
                    if let Some(&(_, a)) = self.buttons.iter().find(|b| inside(b.0)) { if button == MouseButton::Left { self.act(a); } }
                    else if inside(self.viewport) { *drag = Some((button, *cursor, false)); }
                } else if let Some((b, _, moved)) = drag.take() && b == MouseButton::Left && !moved {
                    self.selected = self.pick(cursor.0, cursor.1);
                    self.panels = None;
                }
            }
            Input::Wheel(lines) => {
                if cursor.0 < f64::from(self.viewport[0]) {
                    self.scroll = (self.scroll as f32 - lines * 2.0).max(0.0) as usize;
                    self.panels = None;
                } else {
                    self.orbit.distance = (self.orbit.distance * 0.88f32.powf(lines)).clamp(1e-4, 1e6);
                    self.invalidate();
                }
            }
        }
    }

    /// What the window shows, for test scripts.
    fn report(&self) -> serde_json::Value {
        let name = |id: Id<Object>| self.loaded.as_ref().and_then(|l| l.doc.objects.get(id)).map(|o| o.name.clone());
        let mut hidden: Vec<String> = self.hidden.iter().filter_map(|&i| name(i)).collect();
        hidden.sort();
        let tris: usize = self.loaded.as_ref().map(|l| l.scene.instances.iter().map(|i| i.mesh.corners_len().saturating_sub(2 * i.mesh.faces_len())).sum()).unwrap_or(0);
        let o = self.orbit;
        json!({"mode": format!("{:?}", self.mode), "selected": self.selected.and_then(name), "hidden": hidden, "frame": self.frame, "playing": self.playing,
            "azimuth": o.azimuth, "elevation": o.elevation, "distance": o.distance, "target": o.target.to_array(), "ortho": o.ortho, "wire": self.wire, "matcap": format!("{:?}", self.matcap),
            "tris": tris, "draw_ms": self.draw_ms, "error": self.error})
    }
}

/// Window keys by the names test scripts use.
fn key_name(key: &Key) -> Option<String> {
    Some(match key {
        Key::Named(NamedKey::Space) => "space".into(),
        Key::Named(NamedKey::ArrowRight) => "right".into(),
        Key::Named(NamedKey::ArrowLeft) => "left".into(),
        Key::Named(NamedKey::Escape) => "escape".into(),
        Key::Named(NamedKey::Home) => "home".into(),
        Key::Character(c) => c.to_ascii_lowercase(),
        _ => return None,
    })
}

enum Output {
    /// Drawn and shown on the GPU.
    Gpu(Box<Screen>, Box<Preview>),
    Copy(softbuffer::Surface<Arc<Window>, Arc<Window>>),
}

struct App {
    state: State,
    window: Option<Arc<Window>>,
    output: Option<Output>,
    proxy: EventLoopProxy<Traced>,
    size: (u32, u32),
    screenshot: Option<PathBuf>,
    /// Hidden, for tests: input to play into an invisible window.
    script: Option<String>,
    moved: Instant,
    sharpened: Instant,
    outcome: Res,
    cursor: (f64, f64),
    drag: Option<(MouseButton, (f64, f64), bool)>,
    checked: Instant,
    played: Instant,
}

impl App {
    fn redraw(&self) { if let Some(w) = &self.window { w.request_redraw(); } }

    fn present(&mut self) -> Res {
        let moving = self.drag.is_some() || self.state.playing || self.moved.elapsed() < Duration::from_millis(150);
        let Some(window) = &self.window else { return Ok(()) };
        // An invisible test window keeps the size asked for.
        let size = if self.screenshot.is_some() || self.script.is_some() { PhysicalSize::new(self.size.0, self.size.1) } else { window.inner_size() };
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return Ok(()) };
        match &mut self.output {
            Some(Output::Gpu(screen, spare)) => {
                screen.resize(w.get(), h.get())?;
                self.state.show_on(screen, spare, w.get(), h.get(), moving)?;
            }
            Some(Output::Copy(surface)) => {
                let start = Instant::now();
                let picture = self.state.compose(w.get(), h.get(), moving);
                let fail = |e: softbuffer::SoftBufferError| Fail::job(format!("could not draw into the window: {e}"));
                surface.resize(w, h).map_err(fail)?;
                let mut buffer = surface.buffer_mut().map_err(fail)?;
                for (out, p) in buffer.iter_mut().zip(&picture.px) { *out = u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]); }
                buffer.present().map_err(fail)?;
                self.state.draw_ms = start.elapsed().as_secs_f32() * 1000.0;
            }
            None => return Ok(()),
        }
        let proxy = self.proxy.clone();
        self.state.trace(Box::new(move |t| { let _ = proxy.send_event(t); }));
        Ok(())
    }

    /// The window's picture as it is on screen.
    fn window_picture(&mut self) -> Res<Canvas> {
        self.present()?;
        let (w, h) = self.size;
        Ok(match &self.output {
            Some(Output::Gpu(screen, _)) => Canvas { w, h, px: screen.read_back()?.as_chunks::<4>().0.to_vec() },
            _ => self.state.compose(w, h, false),
        })
    }

    fn open(&mut self, event_loop: &ActiveEventLoop) -> Res {
        let shot = self.screenshot.is_some() || self.script.is_some();
        let name = self.state.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let attributes = Window::default_attributes().with_title(format!("{name} - Xen3D")).with_inner_size(PhysicalSize::new(self.size.0, self.size.1)).with_visible(!shot).with_active(!shot);
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| Fail::job(format!("could not open a window: {e}")))?);
        let size = if shot { PhysicalSize::new(self.size.0, self.size.1) } else { window.inner_size() };
        self.output = Some(match Screen::new(window.clone(), size.width.max(1), size.height.max(1)) {
            Ok(screen) => Output::Gpu(Box::new(screen), Box::new(Preview::new(&load::evaluate(&Document::new(), None, false)?)?)),
            Err(e) => {
                eprintln!("xen: {e}");
                let context = softbuffer::Context::new(window.clone()).map_err(|e| Fail::job(format!("could not draw into windows here: {e}")))?;
                Output::Copy(softbuffer::Surface::new(&context, window.clone()).map_err(|e| Fail::job(format!("could not draw into the window: {e}")))?)
            }
        });
        self.state.k = if window.scale_factor() >= 1.4 || self.size.0 >= 1200 { 2 } else { 1 };
        self.window = Some(window);
        let k = self.state.k;
        self.state.viewport = [0, 0, (size.width as i32 - 200 * k).max(1), (size.height as i32 - 18 * k).max(1)];
        self.state.reload();
        Ok(())
    }

    /// Reload on change and playback; returns when to look again.
    fn tick(&mut self) -> Instant {
        let now = Instant::now();
        if now - self.checked >= Duration::from_millis(400) {
            self.checked = now;
            let s = stamp(&self.state.path);
            if s.is_some() && s != self.state.stamp { self.state.reload(); self.redraw(); }
        }
        if self.state.playing {
            let fps = self.state.loaded.as_ref().map(|l| l.doc.scene.get("RenderSettings").i32("fps").max(1)).unwrap_or(24);
            let period = Duration::from_secs_f64(1.0 / f64::from(fps));
            if now - self.played >= period {
                self.played = now;
                self.state.step(1.0);
                self.redraw();
            }
            self.played + period
        } else {
            self.checked + Duration::from_millis(400)
        }
    }

    fn feed(&mut self, input: Input) {
        if matches!(input, Input::Move(..) | Input::Wheel(_)) { self.moved = Instant::now(); }
        self.state.input(input, &mut self.cursor, &mut self.drag);
        self.redraw();
    }

    /// Writes the window's picture, waiting for the path tracer in traced mode.
    fn shot(&mut self, path: &std::path::Path) -> Res {
        let (w, h) = self.size;
        self.state.layout(w, h);
        if self.state.mode == Mode::Traced {
            let (tx, rx) = mpsc::channel();
            self.state.generation.fetch_add(1, Ordering::SeqCst);
            self.state.tracing = false;
            self.state.trace(Box::new(move |t| { let _ = tx.send(t); }));
            while let Ok(t) = rx.recv() {
                let done = t.samples >= 32 || t.image.is_err();
                self.receive(t);
                if done { break; }
            }
            self.state.generation.fetch_add(1, Ordering::SeqCst);
            self.state.panels = None;
        }
        self.window_picture()?.save(path)
    }

    /// Orbits `n` frames as a drag would and reports the time a frame takes, the GPU's work included.
    fn bench(&mut self, n: u32) -> Res {
        self.drag = Some((MouseButton::Left, self.cursor, true));
        let start = Instant::now();
        for _ in 0..n.max(1) {
            let (x, y) = self.cursor;
            self.feed(Input::Move(x + 3.0, y));
            self.present()?;
        }
        // Reading the last frame back waits for everything queued.
        if let Some(Output::Gpu(screen, _)) = &self.output { screen.read_back()?; }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(n.max(1));
        self.drag = None;
        println!("{}", json!({"frame_ms": ms, "gpu_surface": matches!(self.output, Some(Output::Gpu(..)))}));
        Ok(())
    }

    /// One command a line: move X Y, down|up left|right|middle, wheel N, key NAME, wait MS, copy FROM TO, shot PNG, state, bench N.
    fn run_script(&mut self, script: &str) -> Res {
        self.present()?;
        for line in script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let v: Vec<&str> = line.split_whitespace().collect();
            let bad = || Fail::usage(format!("view script: cannot read '{line}'"));
            let number = |i: usize| v.get(i).and_then(|x| x.parse::<f64>().ok()).ok_or_else(bad);
            let word = |i: usize| v.get(i).copied().ok_or_else(bad);
            match v[0] {
                "move" => self.feed(Input::Move(number(1)?, number(2)?)),
                "down" | "up" => {
                    let button = match word(1)? { "left" => MouseButton::Left, "right" => MouseButton::Right, "middle" => MouseButton::Middle, _ => return Err(bad()) };
                    self.feed(Input::Button(button, v[0] == "down"));
                }
                "wheel" => self.feed(Input::Wheel(number(1)? as f32)),
                "key" => self.feed(Input::Key(word(1)?.to_string())),
                "wait" => {
                    let until = Instant::now() + Duration::from_millis(number(1)? as u64);
                    while Instant::now() < until {
                        self.tick();
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
                "copy" => { std::fs::copy(word(1)?, word(2)?)?; }
                "shot" => self.shot(std::path::Path::new(word(1)?))?,
                "bench" => self.bench(number(1)? as u32)?,
                "state" => println!("{}", self.state.report()),
                _ => return Err(bad()),
            }
            self.present()?;
        }
        Ok(())
    }

    fn receive(&mut self, t: Traced) {
        if t.generation != self.state.generation.load(Ordering::SeqCst) { return; }
        match t.image {
            Ok(image) => self.state.traced = Some((image, t.samples)),
            Err(e) => self.state.error = Some(e),
        }
    }
}

impl ApplicationHandler<Traced> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        self.outcome = self.open(event_loop);
        if self.screenshot.is_some() || self.script.is_some() {
            if self.outcome.is_ok() && let Some(script) = self.script.clone() { self.outcome = self.run_script(&script); }
            if self.outcome.is_ok() && let Some(path) = self.screenshot.clone() {
                self.outcome = self.shot(&path).and_then(|()| self.state.error.clone().map_or(Ok(()), |e| Err(Fail::job(e))));
            }
            event_loop.exit();
        } else if self.outcome.is_err() {
            event_loop.exit();
        } else {
            self.redraw();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, t: Traced) {
        self.receive(t);
        self.redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if self.screenshot.is_none() && self.script.is_none() && let Err(e) = self.present() { self.outcome = Err(e); event_loop.exit(); }
            }
            WindowEvent::Resized(size) => { self.size = (size.width.max(1), size.height.max(1)); self.state.invalidate(); self.redraw(); }
            WindowEvent::KeyboardInput { event: KeyEvent { logical_key, state: ElementState::Pressed, .. }, .. } => { if let Some(k) = key_name(&logical_key) { self.feed(Input::Key(k)); } }
            WindowEvent::CursorMoved { position, .. } => {
                if self.drag.is_some() { self.feed(Input::Move(position.x, position.y)); } else { self.cursor = (position.x, position.y); }
            }
            WindowEvent::MouseInput { state, button, .. } => self.feed(Input::Button(button, state == ElementState::Pressed)),
            WindowEvent::MouseWheel { delta, .. } => self.feed(Input::Wheel(match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0 })),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.screenshot.is_some() || self.script.is_some() { return; }
        let mut next = self.tick();
        // Redraw sharply once the hand rests.
        let sharpen = self.moved + Duration::from_millis(160);
        if self.drag.is_none() && Instant::now() < sharpen { next = next.min(sharpen); }
        else if self.drag.is_none() && self.moved.elapsed() < Duration::from_millis(600) && self.sharpened != self.moved { self.sharpened = self.moved; self.redraw(); }
        event_loop.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

pub fn command(mut a: Args) -> Res {
    // Hidden, for tests: draw one frame into an invisible window, save it and leave.
    let screenshot = a.value("--screenshot")?.map(PathBuf::from);
    let script = a.value("--script")?.map(std::fs::read_to_string).transpose()?;
    let size = a.value("--size")?.map(|s| cli::size(&s)).transpose()?.unwrap_or((1600, 1000));
    let mode = a.value("--mode")?;
    let select = a.value("--select")?;
    let files = a.finish()?;
    let [file] = files.as_slice() else { return Err(Fail::usage("usage: xen view FILE; see `xen view --help`")) };
    let path = PathBuf::from(file);
    if !path.is_file() && load::sibling_xen(&path).is_none() { return Err(Fail::job(format!("{file}: no such file"))); }
    let mut state = State::new(path);
    if let Some(m) = mode {
        state.mode = match render::parse_style(&m) {
            _ if m == "traced" => Mode::Traced,
            Ok((Style::Wire, _)) => Mode::Wire,
            Ok((Style::Material, _)) => Mode::Material,
            _ => Mode::Solid,
        };
    }
    let event_loop = EventLoop::<Traced>::with_user_event().build().map_err(|e| Fail::job(format!("no display to open a window on ({e}); use `xen sheet` for pictures")))?;
    let proxy = event_loop.create_proxy();
    if let Some(name) = select { state.selected = Some(load::named(&load::open(&state.path)?, &name)?[0]); }
    let mut app = App { state, window: None, output: None, proxy, size, screenshot, script, moved: Instant::now(), sharpened: Instant::now(), outcome: Ok(()), cursor: (0.0, 0.0), drag: None, checked: Instant::now(), played: Instant::now() };
    event_loop.run_app(&mut app).map_err(|e| Fail::job(format!("the window failed: {e}")))?;
    app.outcome
}
