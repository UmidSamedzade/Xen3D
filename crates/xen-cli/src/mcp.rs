//! `xen mcp`: a Model Context Protocol server on stdio (newline delimited JSON-RPC 2.0).
//!
//! The document lives here. Python runs in one long-lived worker that is handed the document when this side changed it
//! and hands it back after every script, so pictures, checks, undo and export work whatever Python does.
use crate::{canvas::Canvas, cli::{Args, Fail, Res}, convert, info, load, python, render::{self, Look}, view_math as vm};
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Write}, path::{Path, PathBuf}, process::{Child, ChildStdin, Stdio}, sync::mpsc, time::Duration};
use xen_core::Document;

const WORKER: &str = include_str!("../py/worker.py");
/// Revisions that open with `initialize`, and those that name the version on every request (from 2026-07-28).
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MODERN: [&str; 1] = ["2026-07-28"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const UNDO_LIMIT: usize = 64;
const TEXT_LIMIT: usize = 30_000;

const INSTRUCTIONS: &str = "Xen3D is a headless 3D modeller that replaces Blender. One document stays in memory across calls. \
Build and edit with run_python (bpy, bmesh, mathutils as in Blender 5.2, plus xen3d and numpy as np; Z is up, units are metres). \
Then look: contact_sheet shows many views at once, render_views gives single larger pictures. Then check_mesh for holes, \
flipped normals, self intersections and UV faults. undo reverts the last change. export_file writes .blend .xen .glb .gltf .fbx .obj .ply .stl. With xen3d work in s = xen3d.Scene.current(), which is this document; \
an xen3d.Scene() of its own is shown by the tools as long as a variable of the script holds it and bpy's own document was left alone.";

struct Worker { child: Child, stdin: ChildStdin, lines: mpsc::Receiver<String> }
impl Drop for Worker {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); }
}

struct Server {
    doc: Document,
    history: Vec<Document>,
    worker: Option<Worker>,
    /// The worker's copy differs from `doc`.
    stale: bool,
    /// Something came from a format that doubles vertices at hard edges.
    split: bool,
    dir: PathBuf,
}

impl Server {
    fn remember(&mut self) {
        self.history.push(self.doc.clone());
        if self.history.len() > UNDO_LIMIT { self.history.remove(0); }
    }

    fn worker(&mut self) -> Res<&mut Worker> {
        if self.worker.is_none() {
            let script = self.dir.join("worker.py");
            std::fs::write(&script, WORKER)?;
            let mut child = python::command()?.arg("-file").arg(&script).env("PYTHONUNBUFFERED", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()
                .map_err(|e| Fail::job(format!("could not start the Python worker: {e}")))?;
            let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { return Err(Fail::job("the Python worker has no pipes")) };
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    if tx.send(line).is_err() { break; }
                }
            });
            self.worker = Some(Worker { child, stdin, lines: rx });
            self.stale = true;
        }
        self.worker.as_mut().ok_or_else(|| Fail::job("no Python worker"))
    }

    fn ask(&mut self, request: &Value, timeout: Duration) -> Res<Value> {
        let worker = self.worker()?;
        let sent = writeln!(worker.stdin, "{request}").and_then(|()| worker.stdin.flush());
        let reply = match sent {
            Ok(()) => worker.lines.recv_timeout(timeout).map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => format!("the script ran longer than {} s and was stopped; the document is as it was before the call. Pass a larger timeout_seconds if it needs more", timeout.as_secs()),
                mpsc::RecvTimeoutError::Disconnected => "Python stopped unexpectedly (crash or os._exit); the document is as it was before the call, and the next call starts a fresh namespace".into(),
            }),
            Err(e) => Err(format!("the Python worker is gone ({e}); the next call starts a fresh one")),
        };
        match reply.and_then(|r| serde_json::from_str::<Value>(&r).map_err(|e| format!("unreadable reply from Python: {e}"))) {
            Ok(v) => { if v["broken"] == json!(true) { self.worker = None; } Ok(v) }
            Err(m) => { self.worker = None; Err(Fail::job(m)) }
        }
    }

    fn run_python(&mut self, code: &str, timeout: Duration) -> Res<(Vec<Value>, bool)> {
        self.worker()?;
        let state_in = self.dir.join("in.xen");
        let state_out = self.dir.join("out.xen");
        let _ = std::fs::remove_file(&state_out);
        let load = if self.stale {
            std::fs::write(&state_in, xen_io::xen::to_bytes(&self.doc)?)?;
            Some(state_in.display().to_string())
        } else { None };
        let reply = self.ask(&json!({"op": "run", "code": code, "load": load, "save": state_out.display().to_string()}), timeout)?;
        let mut text = String::new();
        if let Some(o) = reply["output"].as_str() { text += o; }
        if let Some(v) = reply["value"].as_str() { if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); } text += v; }
        if let Some(e) = reply["error"].as_str() { if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); } text += e; }
        // Whatever the script changed, even before an error, is now the document; undo takes it back.
        if let Ok(bytes) = std::fs::read(&state_out) {
            let mut doc = xen_io::xen::from_bytes(&bytes)?;
            load::load_images(&mut doc);
            self.remember();
            self.doc = doc;
            self.stale = false;
        } else {
            self.stale = true;
        }
        if text.is_empty() { text = "done (no output)".into(); }
        let failed = reply["ok"] != json!(true);
        if failed { text += "\n(changes made before the error are kept; call undo to drop them)"; }
        Ok((vec![text_block(&text)], failed))
    }

    fn replace(&mut self, doc: Document) {
        self.remember();
        self.doc = doc;
        self.stale = true;
    }

    fn summary(&self) -> String {
        info::scene_text(&info::scene_info(&self.doc, None))
    }

    fn call(&mut self, name: &str, a: &Value) -> Res<(Vec<Value>, bool)> {
        let text = |t: String| Ok((vec![text_block(&t)], false));
        let need = |k: &str| a[k].as_str().map(String::from).ok_or_else(|| Fail::usage(format!("{name} needs the string argument '{k}'")));
        match name {
            "run_python" => {
                let code = need("code")?;
                self.run_python(&code, Duration::from_secs(a["timeout_seconds"].as_u64().unwrap_or(300).clamp(1, 3600)))
            }
            "scene_info" => {
                let j = info::scene_info(&self.doc, a["frame"].as_f64().map(|f| f as f32));
                text(if a["json"] == json!(true) { j.to_string() } else { info::scene_text(&j) })
            }
            "check_mesh" => {
                let opt = info::CheckOptions { allow_open: a["allow_open"] == json!(true), skip_uv: false, uv: a["uv"] == json!(true), raw: false, object: a["object"].as_str().map(String::from), frame: None, split: self.split };
                let (j, _) = info::check(&self.doc, &opt)?;
                text(info::check_text(&j))
            }
            "render_views" => self.render_views(a),
            "contact_sheet" => self.contact_sheet(a),
            "open_file" => {
                let path = need("path")?;
                let (doc, notes) = load::open_noted(Path::new(&path))?;
                self.replace(doc);
                self.split = load::doubles_vertices(Path::new(&path));
                text(format!("{}{}", notes.iter().map(|n| format!("note: {n}\n")).collect::<String>(), self.summary()))
            }
            "import_file" => {
                let path = need("path")?;
                if matches!(load::extension(Path::new(&path)).as_str(), "xen" | "blend") { return Err(Fail::usage("import_file adds FBX, glTF, OBJ, PLY or STL to the scene; use open_file for .xen and .blend")); }
                let mut doc = self.doc.clone();
                let new = load::import_into(&mut doc, Path::new(&path))?;
                load::load_images(&mut doc);
                self.split = true;
                let names: Vec<String> = new.iter().filter_map(|&i| doc.objects.get(i)).map(|o| o.name.clone()).collect();
                self.replace(doc);
                text(format!("imported: {}", names.join(", ")))
            }
            "export_file" => {
                let path = PathBuf::from(need("path")?);
                let objects = a["objects"].as_array().map(|v| v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","));
                let force = a["overwrite"] == json!(true);
                let notes = convert::write(&self.doc, &path, force, None, objects.as_deref())?;
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                text(format!("wrote {} ({size} bytes){}", std::path::absolute(&path)?.display(), notes.iter().map(|n| format!("\nwarning: {n}")).collect::<String>()))
            }
            "undo" => {
                let steps = a["steps"].as_u64().unwrap_or(1).max(1) as usize;
                if self.history.is_empty() { return Err(Fail::job("nothing to undo")); }
                let done = steps.min(self.history.len());
                let at = self.history.len() - done;
                self.doc = self.history.split_off(at).swap_remove(0);
                self.stale = true;
                text(format!("undid {done} change(s); {} more can be undone\n{}", at, self.summary()))
            }
            "reset" => {
                self.replace(Document::new());
                self.worker = None;
                text("empty scene and a fresh Python namespace (undo brings the document back)".into())
            }
            "docs" => {
                let reply = self.ask(&json!({"op": "docs", "query": a["query"].as_str().unwrap_or("")}), Duration::from_secs(60))?;
                let out = reply["output"].as_str().filter(|s| !s.is_empty()).or(reply["error"].as_str()).unwrap_or("");
                Ok((vec![text_block(out)], reply["ok"] != json!(true)))
            }
            _ => Err(Fail::usage(format!("unknown tool '{name}'"))),
        }
    }

    fn look(&self, a: &Value, size: u32) -> Res<(Look, xen_gpu::preview::Matcap)> {
        let mut look = Look { width: size, height: size, ..Look::default() };
        look.backdrop = match &a["backdrop"] { Value::Null => None, Value::String(s) => Some(vm::backdrop(s)?), v => Some(vm::backdrop(&v.to_string())?) };
        if let Some(e) = a["engine"].as_str() { look.engine = render::Engine::parse(e)?; }
        let mut matcap = Default::default();
        if let Some(s) = a["style"].as_str() { (look.style, matcap) = render::parse_style(s)?; }
        if let Some(w) = a["width"].as_u64() { look.width = w.clamp(64, 2048) as u32; }
        if let Some(h) = a["height"].as_u64() { look.height = h.clamp(64, 2048) as u32; }
        look.samples = a["samples"].as_u64().map(|s| s.clamp(1, 4096) as u32);
        look.wire = a["wire"] == json!(true);
        look.ruler = a["ruler"] == json!(true);
        look.dimensions = a["dimensions"] == json!(true);
        look.names = a["names"] == json!(true);
        look.zoom = a["zoom"].as_f64().unwrap_or(1.0) as f32;
        for (on, x) in [(a["style"].is_string() && look.style != xen_gpu::preview::Style::Material, "style"), (look.wire, "wire"), (look.ruler, "ruler"), (look.dimensions, "dimensions"), (look.names, "names")] { if on { look.drawn.push(x); } }
        look.sure()?;
        if let Some(o) = a["objects"].as_array() { look.objects = load::named(&self.doc, &o.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","))?; }
        Ok((look, matcap))
    }

    fn views(&self, a: &Value, default: &str, ortho: bool) -> Res<Vec<(String, vm::ViewSpec)>> {
        let list = a["views"].as_array().map(|v| v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")).or_else(|| a["views"].as_str().map(String::from));
        vm::parse_views(&list.unwrap_or_else(|| default.into()), ortho)
    }

    fn render_views(&mut self, a: &Value) -> Res<(Vec<Value>, bool)> {
        let (look, matcap) = self.look(a, 768)?;
        let views = self.views(a, "left34", look.ruler)?;
        if views.len() > 6 { return Err(Fail::usage("render_views returns at most 6 pictures; use contact_sheet for more views")); }
        let (images, notes) = render::pictures(&self.doc, a["frame"].as_f64().map(|f| f as f32), &views, &look, matcap, false)?;
        let mut out = vec![];
        for ((name, _), image) in views.iter().zip(&images) {
            out.push(text_block(name));
            out.push(image_block(image)?);
        }
        for n in notes { out.push(text_block(&n)); }
        Ok((out, false))
    }

    fn contact_sheet(&mut self, a: &Value) -> Res<(Vec<Value>, bool)> {
        let count = a["views"].as_array().map(Vec::len).unwrap_or(8).max(1);
        let compare = a["compare_with"].as_str();
        let tiles = if compare.is_some() { count * 2 } else { count };
        let columns = a["columns"].as_u64().map(|c| c.max(1) as usize).unwrap_or_else(|| render::columns_for(tiles, compare.is_some()));
        // Keep the sheet within what a model sees at full resolution.
        let cell = (1568 / columns.max(tiles.div_ceil(columns)) as u32).clamp(160, 768);
        let (look, matcap) = self.look(a, cell)?;
        let views = self.views(a, "front,right,back,left,top,left34,right34,rear34", look.ruler)?;
        let before = match compare {
            None => None,
            Some("undo") => Some(self.history.last().cloned().ok_or_else(|| Fail::job("there is no earlier state to compare with"))?),
            Some(path) => Some(load::open(Path::new(path))?),
        };
        let docs: Vec<(&str, &Document)> = match &before { Some(b) => vec![("before", b), ("after", &self.doc)], None => vec![("", &self.doc)] };
        let (image, notes) = render::contact_sheet(&docs, a["frame"].as_f64().map(|f| f as f32), &views, &look, matcap, Some(columns))?;
        let mut out = vec![image_block(&image)?];
        for n in notes { out.push(text_block(&n)); }
        Ok((out, false))
    }
}

fn text_block(t: &str) -> Value {
    if t.len() <= TEXT_LIMIT { return json!({"type": "text", "text": t}); }
    // Keep both ends: the start says what ran, the end how it failed.
    let mut head = TEXT_LIMIT / 2;
    while !t.is_char_boundary(head) { head -= 1; }
    let mut tail = t.len() - TEXT_LIMIT / 2;
    while !t.is_char_boundary(tail) { tail += 1; }
    json!({"type": "text", "text": format!("{}\n... {} bytes left out ...\n{}", &t[..head], tail - head, &t[tail..])})
}

fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    s
}

fn image_block(c: &Canvas) -> Res<Value> { Ok(json!({"type": "image", "data": base64(&c.png()?), "mimeType": "image/png"})) }

fn tools() -> Value {
    let s = |d: &str| json!({"type": "string", "description": d});
    let n = |d: &str| json!({"type": "number", "description": d});
    let b = |d: &str| json!({"type": "boolean", "description": d});
    let list = |d: &str| json!({"type": "array", "items": {"type": "string"}, "description": d});
    let views = format!("View names: {}. Default shown in the tool description.", vm::VIEW_NAMES);
    let style = format!("Preview shading: {}. Default solid.", render::STYLES);
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| json!({"name": name, "description": description, "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false}});
    json!([
        tool("run_python", "Run Python on the document. bpy, bmesh, mathutils (Blender 5.2 API), xen3d and np are already imported; variables persist between calls. Prints are returned, and the value of a final expression. Z is up, units are metres. Blender's default scene is not there: you start empty. xen3d.Scene.current() is this document as a Scene, for s.add, s.report and so on. After open_file, import_file, undo or reset, fetch objects again by name.",
            json!({"code": s("Python source"), "timeout_seconds": n("Stop the script after this long (default 300)")}), &["code"]),
        tool("scene_info", "List objects with type, triangle counts, sizes and bounds in metres, modifiers, materials, bones, animation and images.",
            json!({"json": b("Return JSON instead of text"), "frame": n("Evaluate at this frame")}), &[]),
        tool("check_mesh", "Lint meshes after modifiers, in world space: open or non-manifold edges, inconsistent or inward normals, zero-area or duplicate faces, crossing or overlapping pieces, loose geometry, empty meshes, missing or collapsed UVs; volume and area. Run it before calling a model finished.",
            json!({"object": s("Only this object (default: all meshes)"), "allow_open": b("Do not report open edges, for surfaces that are meant to be open"), "uv": b("Judge every UV map as one for a texture of its own (overlap, corners outside, density); by default only maps that a picture uses are looked at")}), &[]),
        tool("render_views", "Pictures of the document, one image per view (up to 6), default one 'left34' 768x768. engine 'preview' (default, instant, no lights needed) for shape; 'cpu' path traces with materials and lights (slower). For an overview of many angles use contact_sheet.",
            json!({"views": list(&views), "engine": s("preview, cpu or gpu"), "backdrop": s("light, grey (default), dark or 0..1: behind a file without lights, path traced"), "width": n("Pixels, default 768"), "height": n("Pixels, default 768"), "samples": n("Path tracing samples per pixel"), "style": s(&style), "wire": b("Draw edges"), "ruler": b("Millimetre ruler; makes the views orthographic"), "dimensions": b("Bounding box with its size"), "names": b("Object names"), "objects": list("Show and frame only these objects"), "zoom": n("2 is twice as close"), "frame": n("Animation frame")}), &[]),
        tool("contact_sheet", "The best first look: many views of the model in one image (default front,right,back,left,top,left34,right34,rear34). compare_with puts the state before the last change ('undo') or another file beside the current one in every view.",
            json!({"views": list(&views), "columns": n("Grid columns"), "compare_with": s("'undo' or a file path"), "engine": s("preview (default) or cpu"), "style": s(&style), "wire": b("Draw edges"), "ruler": b("Millimetre ruler; orthographic"), "dimensions": b("Bounding box with its size"), "names": b("Object names"), "objects": list("Only these objects"), "frame": n("Animation frame")}), &[]),
        tool("open_file", "Replace the document with a file: .blend .xen .fbx .glb .gltf .obj .ply .stl.", json!({"path": s("File path, absolute is safest")}), &["path"]),
        tool("import_file", "Add a .fbx .glb .gltf .obj .ply or .stl file's contents to the document.", json!({"path": s("File path")}), &["path"]),
        tool("export_file", "Write the document; the extension chooses the format: .xen (keeps everything), .blend (needs Blender installed), .glb .gltf .fbx .obj .ply .stl. Modifiers are applied and hidden objects left out.",
            json!({"path": s("Output path"), "objects": list("Only these objects (not for .xen or .blend)"), "overwrite": b("Allow replacing an existing .blend")}), &["path"]),
        tool("undo", "Take back the last change to the document (a run_python call, open, import or reset).", json!({"steps": n("How many changes, default 1")}), &[]),
        tool("reset", "Start again with an empty scene and a fresh Python namespace.", json!({}), &[]),
        tool("docs", "Search the xen3d, bmesh and mathutils functions by words; returns signatures and docstrings. bpy follows Blender 5.2. Empty query lists all names.", json!({"query": s("Words to look for")}), &[]),
    ])
}

/// The reply to one message, or None for notifications and responses.
fn handle(server: &mut Server, m: &Value) -> Option<Value> {
    let id = m.get("id").cloned()?;
    let method = m["method"].as_str()?;
    let meta = &m["params"]["_meta"];
    let version = meta[VERSION_KEY].as_str();
    let server_info = json!({"name": "xen3d", "title": "Xen3D", "version": env!("CARGO_PKG_VERSION")});
    let ok = |mut result: Value| {
        if version.is_some() {
            result["resultType"] = json!("complete");
            result["_meta"] = json!({"io.modelcontextprotocol/serverInfo": server_info});
        }
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    };
    let error = |code: i32, message: String| Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
    if let Some(v) = version {
        if !MODERN.contains(&v) {
            let supported: Vec<&str> = MODERN.into_iter().chain(PROTOCOLS).collect();
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32022, "message": "Unsupported protocol version", "data": {"supported": supported, "requested": v}}}));
        }
        if !meta["io.modelcontextprotocol/clientCapabilities"].is_object() {
            return error(-32602, "_meta lacks io.modelcontextprotocol/clientCapabilities".into());
        }
    }
    match method {
        "server/discover" => ok(json!({"supportedVersions": MODERN, "capabilities": {"tools": {}}, "instructions": INSTRUCTIONS, "ttlMs": 3_600_000, "cacheScope": "public"})),
        "initialize" => {
            let asked = m["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[0] };
            ok(json!({"protocolVersion": version, "capabilities": {"tools": {"listChanged": false}}, "serverInfo": server_info, "instructions": INSTRUCTIONS}))
        }
        "ping" => ok(json!({})),
        "tools/list" => ok(if version.is_some() { json!({"tools": tools(), "ttlMs": 3_600_000, "cacheScope": "public"}) } else { json!({"tools": tools()}) }),
        "tools/call" => {
            let name = m["params"]["name"].as_str().unwrap_or("").to_string();
            let all = tools();
            let Some(tool) = all.as_array().into_iter().flatten().find(|t| t["name"] == json!(name)) else { return error(-32602, format!("unknown tool '{name}'")) };
            let args = match &m["params"]["arguments"] { Value::Null => json!({}), a => a.clone() };
            // A misspelled argument must not be silently ignored.
            let known = &tool["inputSchema"]["properties"];
            if let Some(bad) = args.as_object().into_iter().flat_map(|a| a.keys()).find(|k| known.get(k.as_str()).is_none()) {
                let have: Vec<&String> = known.as_object().map(|o| o.keys().collect()).unwrap_or_default();
                return ok(json!({"content": [text_block(&format!("{name} has no argument '{bad}'; its arguments are {have:?}"))], "isError": true}));
            }
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| server.call(&name, &args)));
            let (content, failed) = match outcome {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => (vec![text_block(&e.msg)], true),
                Err(p) => {
                    let why = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    (vec![text_block(&format!("{name} hit a bug in Xen3D: {why}. The document is unchanged; please report this."))], true)
                }
            };
            ok(json!({"content": content, "isError": failed}))
        }
        _ => error(-32601, format!("method '{method}' is not supported")),
    }
}

pub fn command(mut a: Args) -> Res {
    let file = a.value("--file")?;
    if !a.finish()?.is_empty() { return Err(Fail::usage("usage: xen mcp [--file scene.xen]")); }
    let doc = match file { Some(f) => load::open(Path::new(&f))?, None => Document::new() };
    let mut server = Server { doc, history: vec![], worker: None, stale: true, split: false, dir: convert::temp_dir("mcp")? };
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() { continue; }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(m) => handle(&mut server, &m),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("not JSON: {e}")}})),
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    server.worker = None;
    let _ = std::fs::remove_dir_all(&server.dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] { assert_eq!(super::base64(i.as_bytes()), o); }
    }
}
