//! End to end: the real `xen` binary on procedural files, and the MCP server through a scripted session.
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Write}, path::{Path, PathBuf}, process::{Command, Output, Stdio}};

const XEN: &str = env!("CARGO_BIN_EXE_xen");

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 2 x 2 x 2 cube with outward quads; `open` leaves the top off.
fn cube_obj(path: &Path, open: bool) {
    let mut s = String::from("o Box\n");
    for z in [-1, 1] { for y in [-1, 1] { for x in [-1, 1] { s += &format!("v {x} {y} {z}\n"); } } }
    let faces = ["1 3 4 2", "1 2 6 5", "2 4 8 6", "4 3 7 8", "3 1 5 7", "5 6 8 7"];
    for f in &faces[..if open { 5 } else { 6 }] { s += &format!("f {f}\n"); }
    std::fs::write(path, s).unwrap();
}

fn xen(at: &Path, args: &[&str]) -> Output { Command::new(XEN).args(args).current_dir(at).output().unwrap() }
fn text(o: &[u8]) -> String { String::from_utf8_lossy(o).into_owned() }
fn ok(at: &Path, args: &[&str]) -> String {
    let o = xen(at, args);
    assert!(o.status.success(), "xen {args:?} failed: {}", text(&o.stderr));
    text(&o.stdout)
}

#[test]
fn help_and_usage_errors() {
    let d = dir("help");
    assert!(ok(&d, &["--help"]).contains("xen mcp"));
    assert!(ok(&d, &["render", "--help"]).contains("--spp"));
    for (args, says) in [(&["sheeet"][..], "did you mean 'sheet'"), (&["info"], "usage: xen info"), (&["info", "a", "--nope"], "no option '--nope'"), (&["render", "x.obj", "--size", "big"], "is not WIDTH")] {
        let o = xen(&d, args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", text(&o.stderr));
        assert!(text(&o.stderr).contains(says), "{args:?}: {}", text(&o.stderr));
    }
    let o = xen(&d, &["info", "missing.obj"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(text(&o.stderr).contains("no such file"));
}

#[test]
fn convert_info_check() {
    let d = dir("convert");
    cube_obj(&d.join("box.obj"), false);
    cube_obj(&d.join("open.obj"), true);
    for out in ["box.xen", "box.stl", "box.ply", "box.fbx", "box.glb"] {
        ok(&d, &["convert", "box.obj", out]);
        let info: Value = serde_json::from_str(&ok(&d, &["info", out, "--json"])).unwrap();
        // STL has no faces but triangles; every format keeps the 12.
        assert_eq!(info["total_tris"], json!(12), "{out}: {info}");
    }
    let check: Value = serde_json::from_str(&ok(&d, &["check", "box.xen", "--json"])).unwrap();
    assert_eq!(check["ok"], json!(true));
    assert!((check["objects"][0]["volume"].as_f64().unwrap() - 8.0).abs() < 1e-5);
    let o = xen(&d, &["check", "open.obj"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o.stderr));
    assert!(text(&o.stdout).contains("4 edges are open"), "{}", text(&o.stdout));
    assert!(text(&o.stdout).contains("next: close the holes"), "{}", text(&o.stdout));
    ok(&d, &["check", "open.obj", "--allow-open"]);
    // .blend is never overwritten unasked.
    std::fs::write(d.join("keep.blend"), b"precious").unwrap();
    let o = xen(&d, &["convert", "box.xen", "keep.blend"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(text(&o.stderr).contains("--force"));
    assert_eq!(std::fs::read(d.join("keep.blend")).unwrap(), b"precious");
}

#[test]
fn blend_output() {
    let d = dir("blend");
    cube_obj(&d.join("box.obj"), false);
    // Without Blender the answer says so, and nothing is written.
    let o = Command::new(XEN).args(["convert", "box.obj", "none.blend"]).env("XEN_BLENDER", d.join("no-such-blender")).current_dir(&d).output().unwrap();
    assert_eq!(o.status.code(), Some(3));
    assert!(text(&o.stderr).contains("not installed"), "{}", text(&o.stderr));
    assert!(!d.join("none.blend").exists());
    // With it, the file is a real .blend holding the same cube.
    if !ok_or_report(&d).contains("to .blend): not installed") {
        ok(&d, &["convert", "box.obj", "box.blend"]);
        let info: Value = serde_json::from_str(&ok(&d, &["info", "box.blend", "--json"])).unwrap();
        assert_eq!((&info["total_tris"], &info["objects"][0]["name"]), (&json!(12), &json!("Box")), "{info}");
        assert_eq!(info["bounds"], json!([[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]]));
    }
}

/// Width, height and how many pixels differ from the corner's.
fn picture(path: &Path) -> (u32, u32, usize) {
    let i = image::open(path).unwrap().to_rgb8();
    let corner = *i.get_pixel(i.width() - 1, i.height() - 1);
    let other = i.pixels().filter(|p| p.0.iter().zip(corner.0).any(|(a, b)| a.abs_diff(b) > 24)).count();
    (i.width(), i.height(), other)
}

#[test]
fn pictures() {
    let d = dir("pictures");
    cube_obj(&d.join("box.obj"), false);
    ok(&d, &["render", "box.obj", "--view", "front", "--size", "200x200", "--spp", "8", "--out", "r.png"]);
    let (w, h, lit) = picture(&d.join("r.png"));
    assert_eq!((w, h), (200, 200));
    // Seen from the front the cube fills 1/1.08 of the frame each way.
    assert!((25_000..38_000).contains(&lit), "{lit} pixels differ from the background");
    if xen_gpu_present(&d) {
        ok(&d, &["sheet", "box.obj", "--views", "front,left34,top,right", "--size", "200x200", "--out", "s.png"]);
        let (w, h, lit) = picture(&d.join("s.png"));
        assert_eq!((w, h), (404, 404));
        assert!(lit > 40_000, "{lit}");
        ok(&d, &["sheet", "box.obj", "box.obj", "--views", "front,top", "--size", "200x200", "--ruler", "--out", "ba.png"]);
        assert_eq!(picture(&d.join("ba.png")).0, 404);
        ok(&d, &["view", "box.obj", "--screenshot", "v.png", "--size", "900x600"]);
        assert_eq!((picture(&d.join("v.png")).0, picture(&d.join("v.png")).1), (900, 600));
    }
}

fn xen_gpu_present(at: &Path) -> bool { ok_or_report(at).contains("GPU: ") && !ok_or_report(at).contains("GPU: not available") }
fn ok_or_report(at: &Path) -> String { text(&xen(at, &["doctor"]).stdout) }

fn session(at: &Path, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(XEN).arg("mcp").current_dir(at).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut out = vec![];
    for r in requests {
        writeln!(stdin, "{r}").unwrap();
        if r.get("id").is_some() { out.push(serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap()); }
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
    out
}
fn call(id: u32, name: &str, args: Value) -> Value { json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}}) }
fn said(reply: &Value) -> String { reply["result"]["content"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n") }

#[test]
fn mcp_session() {
    let d = dir("mcp");
    cube_obj(&d.join("box.obj"), false);
    let r = session(&d, &[
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        call(3, "import_file", json!({"path": "box.obj"})),
        call(4, "scene_info", json!({"json": true})),
        call(5, "check_mesh", json!({})),
        call(6, "export_file", json!({"path": "out/box.fbx"})),
        call(7, "undo", json!({})),
        call(8, "scene_info", json!({"json": true})),
        call(9, "check_mesh", json!({})),
        call(10, "scene_info", json!({"jsn": true})),
        json!({"jsonrpc": "2.0", "id": 11, "method": "nonsense"}),
        call(12, "open_file", json!({"path": "box.obj"})),
        call(13, "contact_sheet", json!({"views": ["front", "top"]})),
    ]);
    assert_eq!(r[0]["result"]["protocolVersion"], "2025-06-18");
    let names: Vec<&str> = r[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ["run_python", "scene_info", "check_mesh", "render_views", "contact_sheet", "import_file", "export_file", "undo", "docs"] { assert!(names.contains(&n), "{n}"); }
    assert!(said(&r[2]).contains("Box"));
    let info: Value = serde_json::from_str(&said(&r[3])).unwrap();
    assert_eq!(info["total_tris"], 12);
    assert!(said(&r[4]).contains("Box: ok"), "{}", said(&r[4]));
    assert!(d.join("out/box.fbx").metadata().unwrap().len() > 500);
    let after: Value = serde_json::from_str(&said(&r[7])).unwrap();
    assert_eq!(after["objects"], json!([]));
    assert_eq!(r[8]["result"]["isError"], true);
    assert!(said(&r[9]).contains("no argument 'jsn'"));
    assert_eq!(r[10]["error"]["code"], -32601);
    if xen_gpu_present(&d) {
        let c = &r[12]["result"]["content"][0];
        assert_eq!(c["mimeType"], "image/png", "{}", said(&r[12]));
        assert!(c["data"].as_str().unwrap().starts_with("iVBOR"));
    }
}

#[test]
fn mcp_without_handshake() {
    let d = dir("mcp-modern");
    let meta = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}});
    let ask = |id: u32, method: &str, meta: &Value| json!({"jsonrpc": "2.0", "id": id, "method": method, "params": {"_meta": meta}});
    let mut old = meta.clone();
    old["io.modelcontextprotocol/protocolVersion"] = json!("1900-01-01");
    let r = session(&d, &[ask(1, "server/discover", &meta), ask(2, "tools/list", &meta), ask(3, "tools/list", &old)]);
    assert_eq!(r[0]["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(r[0]["result"]["resultType"], "complete");
    assert!(r[1]["result"]["tools"].as_array().unwrap().len() >= 10 && r[1]["result"]["cacheScope"] == "public");
    assert_eq!(r[2]["error"]["code"], -32022);
}

/// Runs only once python/xen3d/runner.py is there; the python packages are another crate's work.
#[test]
fn scripts_through_python() {
    let d = dir("python");
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python/xen3d/runner.py").is_file(), "python/xen3d/runner.py is missing: `xen run` cannot work");
    std::fs::write(d.join("s.py"), "import bpy, sys\nbpy.ops.mesh.primitive_cube_add(size=2)\nbpy.ops.wm.save_as_mainfile(filepath='made.blend')\nprint('args', sys.argv[sys.argv.index('--') + 1:])\nsys.exit(7)\n").unwrap();
    let o = xen(&d, &["run", "s.py", "--", "--seed", "3"]);
    assert_eq!(o.status.code(), Some(7), "{}", text(&o.stderr));
    assert!(text(&o.stdout).contains("args ['--seed', '3']"), "{}", text(&o.stdout));
    assert!(d.join("made.xen").is_file() && !d.join("made.blend").exists());
    let o = xen(&d, &["-b", "made.blend", "--factory-startup", "--python-expr", "import bpy; print(len(bpy.data.objects))"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    // Blender's default cube, camera and light, and the cube the script added.
    assert_eq!(text(&o.stdout).trim(), "4");
    ok(&d, &["run", "--expr", "import bpy\nbpy.ops.wm.read_factory_settings(use_empty=True)\nbpy.ops.mesh.primitive_cube_add(size=2)\nbox=bpy.context.object\nbox.name='Box'\nbpy.ops.mesh.primitive_cylinder_add(radius=0.5, depth=4)\nc=bpy.context.object\nc.name='Drill'\nc.hide_render=True\nm=box.modifiers.new('hole','BOOLEAN')\nm.operation='DIFFERENCE'\nm.object=c\nbpy.ops.wm.save_as_mainfile(filepath='drilled.blend')"]);
    let checked = ok(&d, &["check", "drilled.xen"]);
    assert!(checked.contains("Drill: boolean operand of Box (hole)") && checked.contains("Box: ok"), "{checked}");

    let r = session(&d, &[call(1, "run_python", json!({"code": "bpy.ops.mesh.primitive_cube_add(size=2)\nx = 5\nprint('hi')\nx * 2"})), call(2, "run_python", json!({"code": "x, len(bpy.data.objects)"})), call(3, "run_python", json!({"code": "raise ValueError('boom')"})), call(4, "check_mesh", json!({})), call(5, "docs", json!({"query": "bake"}))]);
    assert!(said(&r[0]).contains("hi") && said(&r[0]).contains("10"), "{}", said(&r[0]));
    assert!(said(&r[1]).contains("(5, 1)"), "{}", said(&r[1]));
    assert!(said(&r[2]).contains("boom") && r[2]["result"]["isError"] == true);
    assert!(said(&r[3]).contains("ok"), "{}", said(&r[3]));
    assert!(said(&r[4]).contains("bake"), "{}", said(&r[4]));
}

/// Mouse, keyboard, reload and playback, played into the viewer's invisible window.
#[test]
fn viewer_input() {
    let d = dir("viewer");
    if !xen_gpu_present(&d) { return; }
    let make = |name: &str, extra: &str| {
        let code = format!("import bpy\nbpy.ops.wm.read_factory_settings(use_empty=True)\nbpy.ops.mesh.primitive_cube_add(size=2)\nbpy.context.object.name='Box'\nbpy.ops.mesh.primitive_cube_add(size=1, location=(1,1,1))\nc=bpy.context.object\nc.name='Cutter'\nc.hide_render=True\n{extra}\nbpy.ops.wm.save_as_mainfile(filepath='{name}')");
        ok(&d, &["run", "--expr", &code]);
    };
    make("a.blend", "o=bpy.data.objects['Box']\nbpy.context.scene.frame_end=48\nfor f,z in ((1,0),(48,3)):\n    o.location.z=z\n    o.keyframe_insert('location', frame=f)\nbpy.context.scene.frame_set(1)");
    make("b.blend", "bpy.ops.mesh.primitive_uv_sphere_add(location=(4,0,0))");
    std::fs::write(d.join("play.txt"), "state
move 700 450
down left
move 800 500
up left
state
move 700 450
down right
move 760 450
up right
state
wheel 2
state
key 5
state
key o
key w
key m
state
move 700 450
down left
up left
state
key f
state
key space
wait 700
state
key space
key left
state
bench 30
copy b.xen a.xen
wait 900
state
shot after.png
").unwrap();
    let out = ok(&d, &["view", "a.xen", "--size", "1200x800", "--script", "play.txt"]);
    let mut s: Vec<Value> = out.lines().filter(|l| l.starts_with('{')).map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(s.len(), 12, "{out}");
    let bench = s.remove(10);
    assert_eq!(bench["gpu_surface"], true, "the window is drawn by the GPU: {bench}");
    // Presenting waits for the display, so a frame takes one refresh when the GPU keeps up.
    assert!(bench["frame_ms"].as_f64().unwrap() < 25.0, "keeps up with the display: {bench}");
    let n = |i: usize, k: &str| s[i][k].as_f64().unwrap();
    assert_eq!(s[0]["hidden"], json!(["Cutter"]), "render cutters start unchecked");
    assert!((n(1, "azimuth") - n(0, "azimuth") + 40.0).abs() < 1e-3 && (n(1, "elevation") - n(0, "elevation") - 20.0).abs() < 1e-3, "orbit");
    assert!(s[2]["target"] != s[1]["target"] && s[2]["azimuth"] == s[1]["azimuth"], "pan");
    assert!((n(3, "distance") / n(2, "distance") - 0.88f64.powi(2)).abs() < 1e-4, "zoom");
    assert_eq!((n(4, "azimuth"), n(4, "elevation"), &s[4]["ortho"]), (0.0, 0.0, &json!(true)), "front view");
    assert_eq!((&s[5]["ortho"], &s[5]["wire"], &s[5]["matcap"]), (&json!(false), &json!(true), &json!("Metal")));
    assert_eq!(s[6]["selected"], "Box", "a click in the middle picks what is there: {}", s[6]);
    assert!(n(7, "distance") != n(6, "distance"), "frame selected");
    assert!(n(8, "frame") > 5.0 && s[8]["playing"] == true, "playback: {}", s[8]);
    assert_eq!(s[9]["playing"], false);
    assert!(s[10]["error"].is_null() && s[10]["tris"].as_u64().unwrap() > 500, "reload: {}", s[10]);
    assert_eq!(picture(&d.join("after.png")).0, 1200);
}

/// A high sheet 30 mm above the low one: found without being told how far it stands out, and too short a reach is said.
#[test]
fn bake_reaches_what_stands_out() {
    let d = dir("bake"); let mut s = String::new();
    for (n, z) in [("Low", 0.0), ("High", 0.03)] { s += &format!("o {n}\n"); for (x, y) in [(0, 0), (1, 0), (1, 1), (0, 1)] { s += &format!("v {x} {y} {z}\nvt {x} {y}\n"); } let k = if n == "Low" { 1 } else { 5 }; s += &format!("f {0}/{0} {1}/{1} {2}/{2} {3}/{3}\n", k, k + 1, k + 2, k + 3); }
    std::fs::write(d.join("two.obj"), s).unwrap(); let run = |more: &[&str]| { let o = xen(&d, &[&["bake", "two.obj", "--low", "Low", "--high", "High", "--maps", "normal", "--size", "32", "--out", "t"][..], more].concat()); assert!(o.status.success(), "{}", text(&o.stderr)); text(&o.stderr) };
    let t = run(&[]); assert!(t.contains(" 0 missed") && !t.contains("warning"), "{t}");
    let t = run(&["--extrusion", "0.01"]); assert!(t.contains("warning") && t.contains("--extrusion (10.000 mm)"), "{t}");
}

#[test]
fn game_formats_and_free_views() {
    let d = dir("split");
    cube_obj(&d.join("a.obj"), false);
    ok(&d, &["convert", "a.obj", "a.glb"]);
    // The file holds 24 vertices for the cube's 8, one for each hard corner: still a closed solid.
    let t = ok(&d, &["check", "a.glb", "--no-uv"]);
    assert!(t.contains("closed") && t.contains("16 vertices are doubled") && t.contains("90 degrees"), "{t}");
    cube_obj(&d.join("b.obj"), true);
    ok(&d, &["convert", "b.obj", "b.glb"]);
    assert_eq!(xen(&d, &["check", "b.glb", "--no-uv"]).status.code(), Some(1));
    ok(&d, &["sheet", "a.glb", "--views", "low,hero", "--look", "5,-5,3 0,0,0 30; 0,0,9 0,0,0", "--lens", "85", "--size", "64x64", "--out", "s.png"]);
    assert!(d.join("s.png").is_file());
    for bad in [&["--look", "1,2 3,4,5"][..], &["--look", "1,2,3 1,2,3"], &["--lens", "0"]] {
        let o = xen(&d, &[&["sheet", "a.glb"], bad].concat());
        assert_eq!(o.status.code(), Some(2), "{bad:?}: {}", text(&o.stderr));
    }
}

#[test]
fn build_one_command() {
    let d = dir("build");
    let made = "import xen3d as x\nfrom xen3d import mesh as m\ns = x.Scene()\ns.add('Cup', m.revolve([(0, 0), (.04, 0, .008), (.04, .09)], wall=.003), materials=[x.Material('Clay', '#a65')])\n";
    std::fs::write(d.join("cup.py"), made).unwrap();
    let t = ok(&d, &["build", "cup.py", "--max-tris", "1500", "--size", "160x120", "--spp", "1"]);
    assert!(t.starts_with("OK") && t.contains("Cup") && t.contains("limit 1500") && t.contains("cup_review.png"), "{t}");
    for f in ["cup.xen", "cup.glb"] { assert!(d.join(f).is_file(), "{f}"); }
    assert_eq!(picture(&d.join("cup_final.png")).0, 160);
    assert!(picture(&d.join("cup_review.png")).2 > 10);
    // Named and repeated close-ups.
    ok(&d, &["sheet", "cup.glb", "--look", "rim=.2,-.2,.2 0,0,.09 20", "--look", "foot=.2,-.2,-.1 0,0,0", "--size", "96x64", "--out", "l.png"]);
    assert!(d.join("l.png").is_file());
    // A fault of the model, one of the script, one of the command line.
    std::fs::write(d.join("open.py"), format!("{made}s.add('Bad', m.delete_faces(m.box(.01), [0]))\n")).unwrap();
    let o = xen(&d, &["build", "open.py", "--no-render"]);
    assert_eq!(o.status.code(), Some(1)); assert!(text(&o.stdout).contains("NOT OK") && text(&o.stdout).contains("Bad"), "{}", text(&o.stdout));
    std::fs::write(d.join("wrong.py"), format!("{made}m.bar((0, 0, 0), (0, 0, 0), 1)\n")).unwrap();
    let o = xen(&d, &["build", "wrong.py"]);
    assert_eq!(o.status.code(), Some(1)); assert!(text(&o.stderr).contains("wrong.py:5"), "{}", text(&o.stderr));
    assert_eq!(xen(&d, &["build"]).status.code(), Some(2));
}

/// Smooth shading stored on a mirrored object faces outward, in the document and in every format.
#[test]
fn a_mirrored_object_is_not_inside_out() {
    let d = dir("mirrored");
    let made = "import xen3d as x\nfrom xen3d import mesh as m\nfor i, k in enumerate([(-1, 1, 1), (-1, -1, -2)]):\n    s = x.Scene(); s.add('A', m.smooth(m.cylinder(.05, .1))).scale = k\n    [f(s, f'a{i}.{e}') for e in ('glb', 'obj', 'fbx', 'ply') for f in [x.export]]; s.save(f'a{i}.xen')\n";
    std::fs::write(d.join("m.py"), made).unwrap();
    ok(&d, &["run", "m.py"]);
    for i in 0..2 { for e in ["xen", "glb", "obj", "fbx", "ply"] { let t = ok(&d, &["check", &format!("a{i}.{e}")]); assert!(!t.contains("into the surface"), "a{i}.{e}: {t}"); } }
}
