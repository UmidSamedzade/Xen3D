//! Node graphs on hair, one behaviour each, compared with Blender 5.2.1 (fixtures/make_nodes.py).
use serde_json::Value as J;
use xen_core::*;
use xen_eval::*;

fn floats(j: &J) -> Vec<f64> { serde_json::from_value(j.clone()).unwrap() }
fn v3s(v: &[f64]) -> Vec<Vec3> { v.chunks(3).map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)).collect() }
fn trs(j: &J) -> Trs { let v = |i: usize| v3s(&floats(&j[i]))[0]; Trs { location: v(0), euler: v(1), scale: v(2), ..Default::default() } }
fn value(j: &J, d: &Document) -> PropValue { match j { J::Bool(b) => PropValue::Bool(*b), J::Number(n) => n.as_i64().map_or(PropValue::Float(n.as_f64().unwrap()), PropValue::Int), J::String(s) => d.object_named(s).map_or_else(|| s.as_str().into(), |o| PropValue::Ref(DataRef::Object(o))), J::Array(_) => PropValue::Floats(floats(j)), _ => PropValue::None } }

fn scene(j: &J) -> (Document, Id<Object>) {
    let mut d = Document::new(); let faces: Vec<Vec<u32>> = serde_json::from_value(j["mesh"]["faces"].clone()).unwrap(); let m = d.add_mesh(Mesh::from_polygons("surface", v3s(&floats(&j["mesh"]["verts"])), &[], &faces).unwrap()); let s = d.add_object("surface", ObjectData::Mesh(m)); d.objects.get_mut(s).unwrap().trs = trs(&j["surface"]);
    let (p, r) = (v3s(&floats(&j["pos"])), floats(&j["radius"])); let mut k = 0; let mut props = PropBag::new("types/Curves");
    let splines = floats(&j["sizes"]).iter().map(|n| { let points = (k..k + *n as usize).map(|i| SplinePoint { co: p[i], handle_left: p[i], handle_right: p[i], handle_left_type: String::new(), handle_right_type: String::new(), w: 1.0, radius: r[i] as f32, tilt: 0.0, flags: 0 }).collect(); k += *n as usize; Spline { kind: "POLY".into(), points, cyclic: false, order: 2, use_endpoint: false, use_bezier: false, resolution: 1, smooth: true, material_index: 0, across: None } }).collect();
    for (n, a) in j["attrs"].as_object().unwrap() { props.set_raw(n, PropValue::Floats(floats(&a[2]))); if a[0] == "INT" { props.set_raw(&format!("{n}.type"), format!("{} INT", a[1].as_str().unwrap()).as_str()); } }
    let c = d.curves.insert(Curve { name: "hair".into(), kind: "HAIR".into(), splines, materials: vec![], bevel_object: None, props, anim: Default::default(), custom: Default::default() }); let h = d.add_object("hair", ObjectData::Curve(c)); d.objects.get_mut(h).unwrap().trs = trs(&j["hair"]); (d, h)
}
fn group(c: &J, d: &Document) -> NodeGroup {
    let socket = |s: &J| Socket { identifier: s[0].as_str().unwrap().into(), name: s[1].as_str().unwrap().into(), kind: s[2].as_str().unwrap().into(), default: s.get(3).filter(|v| !v.is_boolean() || s[2] == "BOOLEAN").map_or(PropValue::None, |v| value(v, d)), hide_value: false }; let list = |j: &J| j.as_array().unwrap().iter().map(socket).collect::<Vec<_>>(); let mut tree = NodeTree::default(); let mut inputs = vec![];
    for (n, x) in c["nodes"].as_object().unwrap() {
        let kind = x["kind"].as_str().unwrap(); if kind == "NodeGroupInput" { inputs = list(&x["out"]); } let mut node = if kind.starts_with("NodeGroup") { Node { idname: kind.into(), label: String::new(), location: [0.0; 2], mute: false, inputs: vec![], outputs: vec![], props: PropBag::new(""), group: None } } else { Node::new(kind).unwrap() };
        (node.inputs, node.outputs) = (list(&x["in"]), list(&x["out"])); for (k, v) in x["props"].as_object().unwrap() { node.props.set_raw(k, value(v, d)); } tree.nodes.insert(n.clone(), node);
    }
    for l in c["links"].as_array().unwrap() { tree.links.push(Link { from_node: l[0].as_str().unwrap().into(), from_socket: l[1].as_u64().unwrap() as usize, to_node: l[2].as_str().unwrap().into(), to_socket: l[3].as_u64().unwrap() as usize }); }
    NodeGroup { anim: Default::default(), interface: Default::default(), name: c["name"].as_str().unwrap().into(), kind: "GeometryNodeTree".into(), tree, inputs, outputs: vec![], custom: Default::default() }
}
fn attach(d: &mut Document, h: Id<Object>, c: &J) { let g = group(c, d); let g = d.node_groups.insert(g); let mut m = Modifier::new("N", "NODES").unwrap(); m.node_group = Some(g); for (k, v) in c["inputs"].as_object().unwrap() { m.props.set_raw(k, value(v, d)); } d.objects.get_mut(h).unwrap().modifiers = vec![m]; }

#[test]
fn hair_nodes_match_blender() {
    let j: J = serde_json::from_str(include_str!("fixtures/nodes.json")).unwrap(); let (d, h) = scene(&j); let mut bad = vec![]; let only = std::env::var("XEN_NODES").unwrap_or_default(); let cases = j["cases"].as_array().unwrap();
    for c in cases {
        let name = c["name"].as_str().unwrap(); if !name.contains(&only) { continue; } let mut d = d.clone(); attach(&mut d, h, c);
        let s = match evaluate_object(&d, h, &EvalOptions::of(&d)) { Ok(i) => i.strands.unwrap(), Err(e) => { bad.push(format!("{name}: {e}")); continue; } };
        let sizes: Vec<u32> = s.offsets.windows(2).map(|w| w[1] - w[0]).collect(); let want: Vec<u32> = floats(&c["sizes"]).iter().map(|x| *x as u32).collect(); if sizes != want { bad.push(format!("{name}: sizes {sizes:?} for {want:?}")); continue; }
        let p = v3s(&floats(&c["pos"])); let (k, e) = s.points.iter().zip(&p).map(|(a, b)| (*a - *b).abs().max_element() / b.abs().max_element().max(1.0)).enumerate().fold((0, 0.0), |m, x| if x.1.is_nan() || x.1 > m.1 { x } else { m }); let r = s.radii.iter().zip(floats(&c["radius"])).map(|(a, b)| (a - b as f32).abs()).fold(0.0, f32::max);
        if e.is_nan() || e > 1e-4 || r > 1e-6 { bad.push(format!("{name}: position {e:.1e} at {k}: {:?} for {:?}, radius {r:.1e}", s.points.get(k), p.get(k))); }
    }
    assert!(bad.is_empty(), "{} of {} off\n{}", bad.len(), cases.len(), bad.join("\n"));
}
#[test]
fn hair_nodes_say_what_they_cannot_do() {
    let j: J = serde_json::from_str(include_str!("fixtures/nodes.json")).unwrap(); let (mut d, h) = scene(&j); let c = j["cases"].as_array().unwrap().iter().find(|c| c["name"] == "trim 0").unwrap(); attach(&mut d, h, c); let o = EvalOptions::of(&d); let first = evaluate_object(&d, h, &o).unwrap().strands.unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &evaluate_object(&d, h, &o).unwrap().strands.unwrap())); // nothing changed: nothing redone
    // Catmull-Rom hair is trimmed as well, and a mesh goes through a curve node as it is.
    let mut c2 = d.clone(); let c = c2.curves.iter().next().unwrap().0; c2.curves.get_mut(c).unwrap().splines[0].kind = "CATMULL_ROM".into(); assert_eq!(evaluate_object(&c2, h, &o).unwrap().strands.unwrap().offsets.len(), first.offsets.len());
    let s = d.object_named("surface").unwrap(); let n = evaluate_object(&d, s, &o).unwrap().mesh.positions.clone(); let mut g = d.objects.get(h).unwrap().modifiers[0].clone(); g.props = PropBag::new("modifiers/NODES"); let mut c3 = d.clone(); c3.objects.get_mut(s).unwrap().modifiers.push(g); let on = evaluate_object(&c3, s, &o).unwrap().mesh.positions.len(); assert_eq!(on, n.len());
    // What it lacks is an error that names the object, the modifier and the node.
    let g = d.objects.get(h).unwrap().modifiers[0].node_group.unwrap(); let t = &mut d.node_groups.get_mut(g).unwrap().tree; t.nodes.values_mut().find(|n| n.idname == "GeometryNodeTrimCurve").unwrap().idname = "GeometryNodeXPBDSolver".into(); let e = evaluate_object(&d, h, &o).unwrap_err().to_string(); assert!(e.contains("XPBDSolver") && e.contains("'hair'") && e.contains("'N'"), "{e}");
}
