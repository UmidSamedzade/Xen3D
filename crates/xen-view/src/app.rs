//! The editor without its window: takes input, keeps the state of the panels, draws into a `Screen`.
use crate::{ask::{Ask, Files}, camera::Orbit, graph::GraphState, host::{Host, Look, Mode, Session, handle, object}, modal::Modal, outliner::OutlinerState, props::PropsState, search::Search, theme, time::TimeState, view3d::View3d};
use egui::{Context, FullOutput, Key, Pos2, RawInput, Rect, vec2};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::Arc, time::{Duration, Instant}};
use xen_core::*;
use xen_gpu::preview::{Preview, Screen, Ui, UiMesh, UiPicture, UiPoint};

/// A key as shortcuts name it: "ctrl+shift+z", "num7", "g".
#[derive(Clone, Debug, PartialEq)]
pub struct Press { pub name: String, pub repeat: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play { start: Instant, from: f32, back: bool, shown: u32 }
/// Which part of the window the mouse is over: keys go there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place { #[default] View, Time, Outliner, Side, Elsewhere }

pub struct App {
    pub ctx: Context, host: Box<dyn Host>, writes: u64, pub look: Look, pub s: Session,
    /// What the 3D view shows; made again when the document changes.
    pub scene: Option<EvalScene>, pub preview: Option<Preview>, pub stale: bool, pub problems: Vec<String>,
    pub v: View3d, pub modal: Option<Modal>, pub time: TimeState, pub graph: GraphState, pub props: PropsState, pub out: OutlinerState, pub files: Files, pub ask: Option<Ask>, pub search: Option<Search>, pub help: bool,
    /// The last word to the person, whether it is bad news, and since when.
    pub note: Option<(String, bool, Instant)>, pub playing: Option<Play>, pub quit: bool, pub place: Place, pub keys: Vec<Press>, pub pointer: Option<Pos2>,
    /// Buttons by name, for scripts.
    pub spots: HashMap<String, Rect>, /// Wakes the window from another thread.
    pub wake: Arc<dyn Fn() + Send + Sync>, pub copied_props: Option<Value>, pub eval_ms: f32, pub call_ms: f32, more_fonts: bool, pub side: bool, pub bottom: bool, last_time: f64,
}
pub fn key_name(k: Key) -> String { match k { Key::ArrowLeft => "left".into(), Key::ArrowRight => "right".into(), Key::ArrowUp => "up".into(), Key::ArrowDown => "down".into(), Key::Backtick => "`".into(), _ => { let s = k.symbol_or_name(); if s == egui::Key::Minus.symbol_or_name() { "-".into() } else { s.to_lowercase() } } } }
pub fn chord(k: &str, m: egui::Modifiers) -> String { format!("{}{}{}{k}", if m.command || m.ctrl { "ctrl+" } else { "" }, if m.alt { "alt+" } else { "" }, if m.shift { "shift+" } else { "" }) }

impl App {
    pub fn new(host: Box<dyn Host>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let ctx = Context::default(); theme::dress(&ctx); let look = host.look();
        let mut a = Self { ctx, writes: host.writes(), host, look, s: Session::default(), scene: None, preview: None, stale: true, problems: vec![], v: View3d::default(), modal: None, time: Default::default(), graph: Default::default(), props: Default::default(), out: Default::default(), files: Default::default(), ask: None, search: None, help: false, note: None, playing: None, quit: false, place: Place::View, keys: vec![], pointer: None, spots: HashMap::new(), wake, copied_props: None, eval_ms: 0.0, call_ms: 0.0, more_fonts: false, side: true, bottom: true, last_time: 0.0 };
        a.sync(true); a
    }

    // ---- the document ----
    /// Runs a function of the Python side and takes in what changed. Errors go to the status line.
    pub fn call(&mut self, name: &str, args: Value) -> Option<Value> {
        let t = Instant::now(); let r = self.host.call(name, args); self.call_ms = t.elapsed().as_secs_f32() * 1e3; self.sync(!matches!(name, "apply" | "key_move" | "set" | "strip_move" | "frame"));
        match r { Ok(v) => Some(v), Err(e) => { self.say(&e, true); None } }
    }
    /// An operator, as one undo step.
    pub fn op(&mut self, name: &str, kw: Value) -> bool { self.op_as(name, kw, &crate::menus::title(name)) }
    pub fn op_as(&mut self, name: &str, kw: Value, label: &str) -> bool {
        let done = self.call("op", json!({"name": name, "kw": kw, "label": label})) == Some(Value::Bool(true)); if done && name.contains("paths_") { self.motion(); } done
    }
    pub fn motion(&mut self) { let v = self.call("motion", json!({})); self.v.paths = v.as_ref().and_then(|v| v.as_array()).into_iter().flatten().map(|p| p.as_array().into_iter().flatten().map(|q| Vec3::from([0, 1, 2].map(|i| q[i].as_f64().unwrap_or(0.0) as f32))).collect()).collect(); self.v.changed(); }
    pub fn push(&mut self, label: &str) { self.call("push", json!({"label": label})); }
    /// Sets a property and ends the change.
    pub fn set(&mut self, owner: DataRef, path: &str, name: &str, value: Value, index: Option<usize>) -> bool { let ok = self.call("set", json!({"h": handle(owner), "path": path, "name": name, "value": value, "index": index})).is_some(); if ok { self.push(&crate::menus::words(name)); } ok }
    pub fn undo(&mut self, steps: i32) { if self.modal.is_some() { return; } match self.call("undo", json!({"steps": steps})) { Some(Value::String(l)) => self.say(&format!("{}: {l}", if steps > 0 { "Undo" } else { "Redo" }), false), Some(_) => self.say(if steps > 0 { "Nothing to undo" } else { "Nothing to redo" }, false), None => {} } }
    pub fn say(&mut self, text: &str, bad: bool) { self.note = Some((text.trim().to_string(), bad, Instant::now())); self.ctx.request_repaint(); }
    pub fn sync(&mut self, session: bool) {
        let w = self.host.writes(); if w != self.writes { self.writes = w; self.look = self.host.look(); self.stale = true; }
        if session && let Ok(v) = self.host.call("state", json!({})) { self.s = Session::read(&v); if self.host.writes() != self.writes { self.writes = self.host.writes(); self.look = self.host.look(); self.stale = true; } }
        self.v.changed(); self.ctx.request_repaint();
    }
    /// The host for work that leaves the document alone.
    pub fn ask_host(&mut self, name: &str, args: Value) -> Result<Value, String> { self.host.call(name, args) }

    pub fn active(&self) -> Option<(Id<Object>, &Object)> { let id = self.s.active?; Some((id, self.look.doc.objects.get(id)?)) }
    /// The armature being posed or edited, or the active object's.
    pub fn armature(&self) -> Option<(Id<Object>, Id<Armature>)> { let (id, o) = self.active()?; match o.data { ObjectData::Armature(a) => Some((id, a)), _ => None } }
    pub fn active_bone(&self) -> Option<(Id<Object>, Id<Armature>, String)> { let (o, a) = self.armature()?; Some((o, a, self.s.active_bone.get(&a)?.clone())) }
    pub fn chosen_bones(&self) -> Vec<String> { self.armature().and_then(|(_, a)| self.s.bones.get(&a)).map(|b| b.iter().filter(|x| x.1 & 1 != 0).map(|x| x.0.clone()).collect()).unwrap_or_default() }
    pub fn tool(&self) -> PropBag { self.look.doc.scene.nested.get("ToolSettings").cloned().unwrap_or_else(|| PropBag::new("types/ToolSettings")) }
    pub fn mesh_kinds(&self) -> [bool; 3] { let t = self.tool(); let k = match t.get("mesh_select_mode") { Some(PropValue::Floats(v)) if v.len() == 3 => [0, 1, 2].map(|i| v[i] != 0.0), _ => [true, false, false] }; if k == [false; 3] { [true, false, false] } else { k } }
    pub fn set_tool(&mut self, name: &str, value: Value) { self.call("set", json!({"h": null, "path": "tool_settings", "name": name, "value": value})); }
    pub fn range(&self) -> (f32, f32) { let s = self.look.doc.scene.get("Scene"); if s.bool("use_preview_range") { (s.i32("frame_preview_start") as f32, s.i32("frame_preview_end") as f32) } else { (s.i32("frame_start") as f32, s.i32("frame_end") as f32) } }
    pub fn fps(&self) -> f32 { let r = self.look.doc.scene.get("RenderSettings"); r.i32("fps").max(1) as f32 / r.f32("fps_base").max(0.01) }
    pub fn frame_now(&self) -> f32 { self.look.doc.scene.frame }
    pub fn go(&mut self, f: f32) { let f = f.clamp(-1e6, 1e6); if f != self.frame_now() { self.call("frame", json!({"f": f.floor() as i64, "sub": f.fract().abs()})); } }

    /// Which objects show, and which of them only as lines.
    pub fn visible(&self) -> (HashSet<Id<Object>>, HashSet<Id<Object>>) {
        fn walk(d: &Document, c: Id<Collection>, depth: u32, out: &mut HashSet<Id<Object>>) { let Some(c) = d.collections.get(c) else { return }; if c.hide_viewport || depth > 64 { return; } out.extend(&c.objects); for k in &c.children { walk(d, *k, depth + 1, out); } }
        let d = &self.look.doc; let mut all = HashSet::new(); walk(d, d.scene.root, 0, &mut all);
        all.retain(|i| d.objects.get(*i).is_some_and(|o| !o.props.bool("hide_viewport")) && !self.s.hidden.contains(i) && self.v.local.as_ref().is_none_or(|l| l.contains(i)));
        let wired = all.iter().copied().filter(|i| d.objects.get(*i).is_some_and(|o| matches!(o.props.str("display_type"), "WIRE" | "BOUNDS"))).collect(); (all, wired)
    }
    /// Evaluates the document if it changed since the last time.
    pub fn ensure_scene(&mut self) {
        if !std::mem::take(&mut self.stale) { return; }
        let t = Instant::now(); let mut opt = xen_eval::EvalOptions::of(&self.look.doc); opt.render = false;
        match xen_eval::evaluate_report(&self.look.doc, &opt) {
            Ok((s, r)) => {
                let made = match &mut self.preview { Some(p) => p.update(&s), None => Preview::new(&s).map(|p| self.preview = Some(p)) }; if let Err(e) = made { self.preview = None; self.say(&e.to_string(), true); }
                let p: Vec<String> = r.cycles.into_iter().chain(r.problems).collect(); if p != self.problems { if let Some(f) = p.first() { let f = f.clone(); self.say(&f, true); } self.problems = p; } self.scene = Some(s);
            }
            Err(e) => { let e = e.to_string(); self.say(&e, true); }
        }
        self.eval_ms = t.elapsed().as_secs_f32() * 1e3; self.v.changed(); self.v.retrace();
        if !self.more_fonts && self.look.doc.objects.iter().any(|o| o.1.name.chars().any(|c| matches!(c as u32, 0x3000..=0x9fff | 0xac00..=0xd7af))) { self.more_fonts = true; theme::more_fonts(&self.ctx); }
    }

    // ---- playing ----
    pub fn toggle_play(&mut self, back: bool) { self.playing = if self.playing.is_some() { None } else { Some(Play { start: Instant::now(), from: self.frame_now(), back, shown: 0 }) }; self.ctx.request_repaint(); }
    /// The frame that is due by the clock: when evaluation is too slow frames are left out, so that the speed is right.
    fn play(&mut self) {
        let Some(p) = &mut self.playing else { return }; p.shown += 1; let p = *p; let (a, b) = self.range(); let n = (b - a + 1.0).max(1.0); let by = (p.start.elapsed().as_secs_f32() * self.fps()).floor() * if p.back { -1.0 } else { 1.0 };
        let from = if p.from < a || p.from > b { a } else { p.from.round() }; let f = a + (from - a + by).rem_euclid(n); self.go(f);
        let next = ((by.abs() + 1.0) / self.fps() - p.start.elapsed().as_secs_f32()).max(0.0); self.ctx.request_repaint_after(Duration::from_secs_f32(next));
    }
    pub fn played(&self) -> Option<f32> { self.playing.as_ref().filter(|p| p.start.elapsed().as_secs_f32() > 0.5).map(|p| p.shown as f32 / p.start.elapsed().as_secs_f32()) }

    // ---- one round ----
    pub fn frame(&mut self, mut raw: RawInput) -> FullOutput {
        if let Some(t) = raw.time { self.last_time = t; }
        for e in &raw.events { match e { egui::Event::PointerMoved(p) => self.pointer = Some(*p), egui::Event::PointerGone => self.pointer = None, _ => {} } }
        for f in raw.dropped_files.iter() { if let Some(p) = f.path() { self.files.dropped.push(p.to_path_buf()); } }
        self.play(); self.files_tick(); if self.modal.is_some() { self.modal_events(&mut raw); }
        let ctx = self.ctx.clone(); let mut out = ctx.run_ui(raw, |ui| self.ui(ui)); if self.modal.is_some() { out.platform_output.cursor_icon = self.modal_cursor(); } out
    }

    /// Keys that no text field wants, as chords.
    fn shortcuts(&mut self) {
        let mut presses = std::mem::take(&mut self.keys); if self.ctx.egui_wants_keyboard_input() { return; }
        self.ctx.input(|i| for e in &i.events { match e { egui::Event::Key { key, pressed: true, modifiers, repeat, .. } => presses.push(Press { name: chord(&key_name(*key), *modifiers), repeat: *repeat }), egui::Event::Copy => presses.push(Press { name: "ctrl+c".into(), repeat: false }), egui::Event::Cut => presses.push(Press { name: "ctrl+x".into(), repeat: false }), egui::Event::Paste(_) => presses.push(Press { name: "ctrl+v".into(), repeat: false }), _ => {} } });
        // A question mark arrives as itself or as shift and slash.
        for p in presses { if self.modal.is_some() { break; } self.key(&p.name.replace("shift+?", "?").replace("shift+/", "?")); }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.spots.clear(); if self.ask.is_none() && self.search.is_none() && self.modal.is_none() && !egui::Popup::is_any_open(&self.ctx) { self.shortcuts(); } else { self.keys.clear(); if self.ctx.input(|i| i.key_pressed(Key::Escape)) && self.ask.is_none() { self.search = None; } }
        self.top_bar(ui); self.status_bar(ui);
        if self.bottom { self.time_panel(ui); } if self.side { self.side_panel(ui); }
        egui::CentralPanel::no_frame().show(ui, |ui| self.view_panel(ui));
        self.banner(); self.show_search(); self.show_help(); self.show_ask(); self.show_drop();
        if let Some((_, _, since)) = &self.note { if since.elapsed() > Duration::from_secs(12) { self.note = None; } else { self.ctx.request_repaint_after(Duration::from_secs(12)); } }
    }
    pub fn spot(&mut self, name: impl Into<String>, r: Rect) { self.spots.insert(name.into(), r); }

    /// Draws what `frame` returned.
    pub fn draw(&mut self, screen: &mut Screen, out: FullOutput) -> Result<()> {
        let ppp = out.pixels_per_point; let shapes = self.ctx.tessellate(out.shapes, ppp); let mut ui = Ui { scale: ppp, ..Default::default() }; let num = |t: &egui::TextureId| match t { egui::TextureId::Managed(i) => *i, egui::TextureId::User(i) => i | 1 << 63 };
        for (id, deltas) in &out.textures_delta.set { for d in deltas { let egui::ImageData::Color(c) = &d.image; ui.pictures.push(UiPicture { id: num(id), size: [c.size[0] as u32, c.size[1] as u32], at: d.pos.map(|p| [p[0] as u32, p[1] as u32]), pixels: bytemuck::cast_slice(&c.pixels), smooth: d.options.magnification == egui::TextureFilter::Linear }); } }
        ui.drop = out.textures_delta.free.iter().map(num).collect();
        for s in &shapes { if let egui::epaint::Primitive::Mesh(m) = &s.primitive { let c = s.clip_rect; ui.meshes.push(UiMesh { clip: [c.min.x * ppp, c.min.y * ppp, c.max.x * ppp, c.max.y * ppp], indices: &m.indices, points: bytemuck::cast_slice::<_, UiPoint>(&m.vertices), picture: num(&m.texture_id) }); } }
        self.draw_view(screen, &ui, ppp)
    }

    /// What the window shows, for scripts.
    pub fn report(&mut self) -> Value {
        self.ensure_scene(); let d = self.look.doc.clone(); let name = |i: Id<Object>| d.objects.get(i).map(|o| o.name.clone()); let (shown, _) = self.visible(); let mut hidden: Vec<String> = d.scene_objects().into_iter().filter(|o| !shown.contains(&o.0)).filter_map(|o| name(o.0)).collect(); hidden.sort(); let mut bones = self.chosen_bones(); bones.sort(); let o: Orbit = self.v.orbit;
        let tris: usize = self.scene.as_ref().map_or(0, |s| s.instances.iter().map(|i| i.mesh.corners_len().saturating_sub(2 * i.mesh.faces_len())).sum()); let parts = |k: usize, dom| self.s.edited.iter().filter_map(|i| match d.objects.get(*i)?.data { ObjectData::Mesh(m) => Some(d.mesh(m)?.bools([".select_vert", ".select_edge", ".select_poly"][k], dom).map_or(0, |b| b.iter().filter(|x| **x).count())), _ => None }).sum::<usize>();
        let place = self.active().map(|(i, _)| self.look.world(i).w_axis.truncate().to_array()); let mut selected: Vec<String> = self.s.selected.iter().filter_map(|i| name(*i)).collect(); selected.sort();
        json!({"mode": format!("{:?}", self.s.mode), "shading": format!("{:?}", self.v.shading), "active": self.s.active.and_then(name), "selected": selected, "hidden": hidden, "bones": bones, "active_bone": self.active_bone().map(|b| b.2), "parts": [parts(0, Domain::Point), parts(1, Domain::Edge), parts(2, Domain::Face)],
            "frame": self.frame_now(), "playing": self.playing.is_some(), "azimuth": o.azimuth, "elevation": o.elevation, "distance": o.distance, "target": o.target.to_array(), "ortho": o.ortho, "camera": self.v.through.is_some(), "local": self.v.local.is_some(), "tris": tris, "place": place, "objects": d.objects.len(), "undo": self.s.undo, "redo": self.s.redo, "dirty": self.s.dirty, "path": self.s.path,
            "modal": self.modal.as_ref().map(|m| m.text()), "ask": self.ask.as_ref().map(|a| a.title()), "keys": self.chosen_keys(), "note": self.note.as_ref().map(|n| n.0.clone()), "error": self.note.as_ref().filter(|n| n.1).map(|n| n.0.clone()), "eval_ms": self.eval_ms, "call_ms": self.call_ms, "draw_ms": self.v.draw_ms, "traced": self.v.traced_samples()})
    }
    /// Moves to an object and makes it the only one chosen.
    pub fn choose(&mut self, id: Id<Object>, how: &str) { self.call("select", json!({"handles": [object(id)], "how": how, "active": object(id)})); self.push("Select"); }
    pub fn in_mode(&self, m: Mode) -> bool { self.s.mode == m }
    pub fn clock(&self) -> f64 { self.last_time }
    pub fn tip(r: egui::Response, text: &str, keys: &str) -> egui::Response { r.on_hover_ui(|ui| { ui.set_max_width(320.0); ui.label(text); if !keys.is_empty() { ui.label(egui::RichText::new(keys).color(theme::DIM)); } }) }
    /// A square button with an icon, lit when `on`.
    pub fn icon_button(&mut self, ui: &mut egui::Ui, name: &str, i: theme::Icon, on: bool, tip: &str, keys: &str) -> bool {
        let (r, a) = ui.allocate_exact_size(vec2(24.0, 22.0), egui::Sense::click()); let a = Self::tip(a, tip, keys); a.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)); let live = ui.is_enabled();
        let bg = if on { theme::ACCENT } else if a.hovered() && live { theme::HOVER } else { theme::FIELD }; ui.painter().rect_filled(r, 4.0, if live { bg } else { theme::RAISED }); theme::icon(ui.painter(), r.shrink2(vec2(4.0, 3.0)), i, if !live { theme::DIM.gamma_multiply(0.5) } else if on { egui::Color32::WHITE } else { theme::TEXT });
        if !name.is_empty() { self.spot(name, r); } a.clicked()
    }
}
