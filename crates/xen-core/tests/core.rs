use xen_core::*;

fn cube() -> Mesh {
    let p = (0..8).map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32)).collect();
    Mesh::from_polygons("cube", p, &[], [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]).unwrap()
}
#[test]
fn cube_measures() {
    let m = cube(); m.validate().unwrap();
    assert_eq!((m.verts_len(), m.edges_len(), m.faces_len()), (8, 12, 6));
    assert!((m.volume() - 1.0).abs() < 1e-9 && (m.area() - 6.0).abs() < 1e-9);
    assert_eq!(m.loop_tris().len(), 12);
}
#[test]
fn flip_keeps_uvs_with_vertices() {
    let mut m = cube(); let uv: Vec<Vec2> = m.corner_vert.iter().map(|&v| Vec2::splat(v as f32)).collect();
    m.set_uv("UVMap", uv).unwrap(); m.flip_faces(None); m.validate().unwrap();
    assert!((m.volume() + 1.0).abs() < 1e-9);
    assert!(m.uv("UVMap").unwrap().iter().zip(&m.corner_vert).all(|(u, v)| u.x == *v as f32));
}
#[test]
fn custom_normals_stay_on_the_side_of_their_faces() {
    let mut m = cube(); let of = m.corner_faces(); let n = m.face_normals(); m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(of.iter().map(|&f| n[f as usize]).collect())).unwrap();
    let with = |m: &Mesh| { let (of, n) = (m.corner_faces(), m.face_normals()); m.vec3s("custom_normal", Domain::Corner).unwrap().iter().zip(of).all(|(c, f)| c.dot(n[f as usize]) > 0.999) };
    m.transform(&Mat4::from_scale(Vec3::new(-1.0, 2.0, 1.0))); assert!(with(&m) && m.volume() < 0.0); m.flip_faces(None); assert!(with(&m) && m.volume() > 0.0);
}
#[test]
fn corner_normals_follow_sharpness() {
    let mut m = cube(); let c = m.corner_normals();
    assert!((c[0] - Vec3::splat(-1.0).normalize()).length() < 1e-5, "all smooth: vertex 0 points along -1 -1 -1, got {}", c[0]);
    m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(vec![true; 12])).unwrap();
    assert!((m.corner_normals()[0] - Vec3::NEG_Z).length() < 1e-6);
}
#[test]
fn append_merges_slots_and_groups() {
    let mut d = Document::new(); let (a, b) = (d.new_material("a"), d.new_material("b"));
    let (mut m, mut n) = (cube(), cube()); m.materials = vec![Some(a)]; n.materials = vec![Some(b), Some(a)];
    n.set_attr("material_index", Domain::Face, AttrData::Int(vec![0, 0, 0, 1, 1, 1])).unwrap(); n.vertex_groups = vec!["g".into()]; n.weights = vec![SmallVec::from_slice(&[(0, 0.5)]); 8];
    m.append(&n); m.validate().unwrap();
    assert_eq!(m.ints("material_index", Domain::Face).unwrap(), [0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0]);
    assert!((m.volume() - 2.0).abs() < 1e-9 && m.weights[0].is_empty() && m.weights[8][0] == (0, 0.5));
}
#[test]
fn ear_clip_concave() {
    let l: Vec<Vec3> = [(0., 0.), (2., 0.), (2., 1.), (1., 1.), (1., 2.), (0., 2.)].iter().map(|p| Vec3::new(p.0, p.1, 0.0)).collect();
    let t = ear_clip(&l); let area: f32 = t.iter().map(|t| { let [a, b, c] = t.map(|i| l[i as usize]); let z = (b - a).cross(c - a).z; assert!(z > 0.0); z * 0.5 }).sum();
    assert_eq!(t.len(), 4); assert!((area - 3.0).abs() < 1e-6);
}
#[test]
fn euler_orders_round_trip_and_match_blender() {
    use RotationMode::*; let e = Vec3::new(0.3, -0.7, 1.1);
    for m in [Xyz, Xzy, Yxz, Yzx, Zxy, Zyx] { let q = m.euler_quat(e); assert!((m.quat_euler(q) - e).length() < 1e-5, "{m:?}"); }
    // X applied first: rotate +Z by 90 deg about X -> -Y, then 90 deg about Z -> +X.
    let h = std::f32::consts::FRAC_PI_2; assert!((Xyz.euler_quat(Vec3::new(h, 0.0, h)) * Vec3::Z - Vec3::X).length() < 1e-6);
}
#[test]
fn props_use_blender_defaults_and_reject_typos() {
    let mut m = Modifier::new("b", "BEVEL").unwrap();
    assert!((m.props.f32("width") - 0.1).abs() < 1e-6); assert_eq!(m.props.str("limit_method"), "ANGLE");
    let e = m.props.set("widht", 0.2).unwrap_err().to_string(); assert!(e.contains("'width'"), "{e}");
    assert!(m.props.set("limit_method", "SOMETIMES").unwrap_err().to_string().contains("WEIGHT"));
    let s = Document::new().scene; assert_eq!(s.get("RenderSettings").i32("resolution_x"), 1920); assert_eq!(s.get("CyclesRenderSettings").i32("samples"), 4096);
}
#[test]
fn node_tree_links_by_name() {
    let mut t = NodeTree::default_material(); let n = t.add("ShaderNodeTexNoise", None).unwrap();
    let (o, p) = (t.nodes[&n].outputs[0].name.clone(), "Principled BSDF"); t.link_named(&n, &o, p, "Roughness").unwrap();
    assert_eq!(t.links.len(), 2); assert!(Node::new("ShaderNodeTexNoice").unwrap_err().to_string().contains("ShaderNodeTexNoise"));
    let j = serde_json::to_string(&t).unwrap(); assert_eq!(serde_json::from_str::<NodeTree>(&j).unwrap(), t);
}

/// Removes, one at a time, every field of every struct in a saved document: each file must still open, as one written before the field existed would.
#[test]
fn files_without_newer_fields_still_open() {
    use serde_json::Value;
    let mut d = Document::new(); let mat = d.new_material("m"); let w = d.new_world("w"); d.scene.world = Some(w); d.new_light("l", "SPOT").unwrap(); let cam = d.new_camera("c");
    let mut m = cube(); m.materials = vec![Some(mat)]; m.set_uv("UVMap", vec![]).unwrap(); m.vertex_groups = vec!["g".into()]; m.weights = vec![SmallVec::from_slice(&[(0, 0.5)]); 8]; m.shape_keys = Some(ShapeKeys { keys: vec![ShapeKey { positions: m.positions.clone(), ..Default::default() }], ..Default::default() });
    let mesh = d.add_mesh(m); let o = d.add_object("o", ObjectData::Mesh(mesh)); d.scene.camera = Some(d.add_object("cam", ObjectData::Camera(cam)));
    let ob = d.objects.get_mut(o).unwrap(); ob.modifiers.push(Modifier::new("b", "BEVEL").unwrap()); ob.constraints.push(Constraint { targets: vec![ConstraintTarget::default()], ..Default::default() }); ob.pose.insert("b".into(), PoseBone::default());
    ob.anim.drivers.push(Driver { vars: vec![DriverVar { targets: vec![DriverTarget::default()], ..Default::default() }], keys: vec![Keyframe::default()], ..Default::default() });
    d.actions.insert(Action { curves: vec![FCurve { keys: vec![Keyframe::default()], ..Default::default() }], ..Default::default() }); d.armatures.insert(Armature { bones: vec![Bone::default()], ..Default::default() }); d.curves.insert(Curve { splines: vec![Spline { points: vec![SplinePoint::default()], ..Default::default() }], ..Default::default() }); d.images.insert(Image::generated("i", 1, 1, [1.0; 4], false)); d.node_groups.insert(NodeGroup { inputs: vec![Socket::default()], ..Default::default() });
    let t = &mut d.materials.get_mut(mat).unwrap().tree; let n = t.add("ShaderNodeValToRGB", None).unwrap(); t.nodes[&n].props.set_raw("mapping", PropValue::Curves(CurveMap { curves: vec![vec![CurvePoint::default()]], ..Default::default() })); t.link_named(&n, "Color", "Principled BSDF", "Base Color").unwrap();
    let full = serde_json::to_value(&d).unwrap(); let open = |v: &Value| serde_json::from_value::<Document>(v.clone());
    assert_eq!(serde_json::to_value(open(&full).unwrap()).unwrap(), full);
    // Struct fields are lower case; ids and pool slots are the frame of the file, not data that grows.
    fn fields(v: &Value, at: &str, out: &mut Vec<String>) { match v {
        Value::Object(o) => for (k, x) in o { let p = format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")); if !o.contains_key("generation") && !["slots", "order"].contains(&k.as_str()) { out.push(p.clone()); } fields(x, &p, out); }
        Value::Array(a) => for (i, x) in a.iter().enumerate() { fields(x, &format!("{at}/{i}"), out); }, _ => {} } }
    let mut all = vec![]; fields(&full, "", &mut all); assert!(all.len() > 500, "{}", all.len()); let mut bad = vec![];
    for p in &all { let (up, key) = p.rsplit_once('/').unwrap(); let key = key.replace("~1", "/").replace("~0", "~"); if key.chars().next().is_some_and(|c| c.is_uppercase()) && full.pointer(up).and_then(|v| v.as_object()).is_some_and(|o| o.len() == 1) && !up.ends_with("nodes") && !up.ends_with("settings") && !up.ends_with("attributes") { continue; }
        let mut v = full.clone(); v.pointer_mut(up).and_then(|v| v.as_object_mut()).unwrap().remove(&key); if let Err(e) = open(&v) { bad.push(format!("{p}: {e}")); } }
    assert!(bad.is_empty(), "{} of {} fields are needed:\n{}", bad.len(), all.len(), bad.join("\n"));
    let bare: Document = serde_json::from_str("{}").unwrap(); assert_eq!(bare.scene.get("RenderSettings").i32("resolution_x"), 1920); assert!(bare.collections.get(bare.scene.root).is_some()); let old: Scene = serde_json::from_str(r#"{"settings":{}}"#).unwrap(); assert_eq!(old.get("CyclesRenderSettings").i32("samples"), 4096);
    let l: Spline = serde_json::from_str("{}").unwrap(); assert_eq!((l.order, l.resolution), (4, 12)); let k: Constraint = serde_json::from_str("{}").unwrap(); assert_eq!(k.influence, 1.0);
}
#[test]
fn enums_accept_what_any_state_offers() {
    let ok = |t: &str, k: &str, v: &str| PropBag::new(format!("types/{t}")).set(k, v).unwrap(); for v in ["NONE", "BOTH", "FULL", "HALF", "FRONT", "BACK"] { ok("Curve", "fill_mode", v); ok("TextCurve", "fill_mode", v); }
    ok("ColorManagedViewSettings", "view_transform", "Standard"); ok("ColorManagedViewSettings", "look", "AgX - Punchy"); ok("UnitSettings", "length_unit", "MILLIMETERS"); ok("RenderSettings", "engine", "CYCLES"); assert!(PropBag::new("types/Curve").set("fill_mode", "SOME").is_err());
    // No default may be refused by its own list.
    let mut bad = vec![]; for t in ["shader_nodes", "geometry_nodes", "modifiers", "constraints", "types"] { for n in schema::type_names(t) { for (k, p) in &schema::type_def(&format!("{t}/{n}")).unwrap().props { if p.kind == "ENUM" && !p.items.is_empty() && let PropValue::Str(s) = &p.default && !s.is_empty() && !p.items.contains(s) { bad.push(format!("{t}/{n}.{k} {s}")); } } } } assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn big_polygons_and_poles_are_quick() {
    // A million-sided cap over a cone: quadratic code would run for hours.
    let n = 1_000_000u32; let mut p: Vec<Vec3> = (0..n).map(|i| { let a = std::f32::consts::TAU * i as f32 / n as f32; Vec3::new(a.cos(), a.sin(), 0.0) }).collect(); p.push(Vec3::Z); let mut m = Mesh { positions: p, face_offsets: vec![0, n], corner_vert: (0..n).rev().collect(), ..Default::default() };
    for i in 0..n { m.corner_vert.extend([i, (i + 1) % n, n]); m.face_offsets.push(m.corner_vert.len() as u32); } m.rebuild_edges(); m.validate().unwrap(); assert_eq!(m.edges_len(), 2 * n as usize); assert_eq!(m.loop_tris().len(), 2 * n as usize - 2); assert!((m.volume() - std::f64::consts::PI / 3.0).abs() < 1e-4);
    let mut s = vec![false; m.edges_len()]; s[0] = true; m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(s)).unwrap(); assert_eq!(m.corner_normals().len(), m.corners_len()); assert_eq!(m.vertex_normals().len(), m.verts_len()); m.flip_faces(None); m.validate().unwrap();
    // The tip itself, with angles that f32 can still tell from zero (a millionth of a turn it cannot).
    let n = 1000u32; let mut p: Vec<Vec3> = (0..n).map(|i| { let a = std::f32::consts::TAU * i as f32 / n as f32; Vec3::new(a.cos(), a.sin(), 0.0) }).collect(); p.push(Vec3::new(0.0, 0.0, 1.0)); let cone = Mesh::from_polygons("c", p, &[], (0..n).map(|i| vec![i, (i + 1) % n, n])).unwrap(); assert!((cone.vertex_normals()[n as usize] - Vec3::Z).length() < 1e-3);
}
#[test]
fn bad_meshes_are_reported_not_crashed_on() {
    let why = |m: &Mesh| m.validate().unwrap_err().to_string(); let mut m = cube(); m.corner_vert[5] = 99; m.rebuild_edges(); assert!(why(&m).contains("99"), "{}", why(&m)); let mut m = cube(); m.edges.push([1, 0]); assert!(why(&m).contains("edge 12"), "{}", why(&m)); let mut m = cube(); m.edges[3] = [2, 2]; assert!(why(&m).contains("edge 3"));
    let mut m = cube(); m.corner_edge[7] = 0; assert!(why(&m).contains("names edge 0") || why(&m).contains("face 1")); let mut m = cube(); m.face_offsets[2] = 5; assert!(why(&m).contains("face 1")); let mut m = cube(); m.positions[3].x = f32::NAN; assert!(why(&m).contains("vertex 3"));
    assert!(Mesh::from_polygons("r", vec![Vec3::ZERO; 50], &[], [(0..40).chain([7]).collect::<Vec<u32>>()]).unwrap_err().to_string().contains("vertex 7 twice"));
}

/// Blender 5.2.1's own edge lists (tests/make_edges.py): plain, with edges given beforehand (some loose, some twice), above and below 1000 faces.
#[test]
fn edges_come_in_blenders_order() {
    let d: serde_json::Value = serde_json::from_str(include_str!("edges.json")).unwrap(); let pairs = |v: &serde_json::Value| -> Vec<[u32; 2]> { serde_json::from_value(v.clone()).unwrap() }; let n = d.as_array().unwrap(); assert!(n.len() >= 12);
    for c in n { let f: Vec<Vec<u32>> = serde_json::from_value(c["faces"].clone()).unwrap(); let nv = c["nv"].as_u64().unwrap() as usize; let given = pairs(&c["given"]); let m = Mesh::from_polygons("e", vec![Vec3::ZERO; nv], &given, f).unwrap(); m.validate().unwrap(); assert!(m.edges == pairs(&c["edges"]), "{}", c["name"]); }
    // Attributes stay with the edges that had them.
    let c = &n[1]; let given = pairs(&c["given"]); let mut m = Mesh { positions: vec![Vec3::ZERO; c["nv"].as_u64().unwrap() as usize], edges: given.clone(), ..Default::default() }; m.set_attr("mark", Domain::Edge, AttrData::Int((1..=given.len() as i32).collect())).unwrap(); let f: Vec<Vec<u32>> = serde_json::from_value(c["faces"].clone()).unwrap(); m.face_offsets = vec![0]; for f in f { m.corner_vert.extend(f); m.face_offsets.push(m.corner_vert.len() as u32); } m.rebuild_edges(); m.validate().unwrap();
    let Some(AttrData::Int(mark)) = m.attr("mark").map(|a| &a.data) else { panic!() }; for (e, k) in m.edges.iter().zip(mark) { if *k > 0 { assert_eq!(*e, given[*k as usize - 1]); } else { assert!(e[0] < e[1]); } }
}

/// Blender 5.2.1's own triangles, in its order (tests/make_ngons.py), but for faces where another split has fewer needles or triangles without area: simple, crossing and turned shapes of up to 150 corners. Not all of the 180 small
/// lattice loops can match: with no ear left and corners on top of each other its choice is not fully known, so those have a
/// limit; so do turned combs and boxes of 32 corners and more, where the last bit of the rounding decides which corner of a straight run is convex.
#[test]
fn polygons_split_as_in_blender() {
    #[derive(serde::Deserialize)] struct Case { name: String, v: Vec<[f32; 3]>, t: Vec<[u32; 3]> }
    let d: Vec<Case> = serde_json::from_str(include_str!("ngons.json")).unwrap(); assert!(d.len() > 400); let (mut bad, mut odd, mut lattice, mut bits, mut better, mut thinner) = (vec![], 0, 0, 0, 0, 0);
    let flat = |m: &Mesh, t: &[[u32; 3]]| t.iter().filter(|t| { let [a, b, c] = t.map(|i| m.positions[i as usize].as_dvec3()); let l = a.distance_squared(b).max(b.distance_squared(c)).max(c.distance_squared(a)); (b - a).cross(c - a).length_squared() <= l * l * 1e-10 }).count();
    for c in &d { let p: Vec<Vec3> = c.v.iter().map(|p| Vec3::from(*p)).collect(); let n = p.len() as u32; let m = Mesh { positions: p, face_offsets: vec![0, n], corner_vert: (0..n).collect(), ..Default::default() }; let t: Vec<[u32; 3]> = m.loop_tris().iter().map(|t| t.corners).collect(); let l = c.name.starts_with("lattice"); lattice += l as usize; if t != c.t && flat(&m, &t) < flat(&m, &c.t) { // Blender leaves triangles without area here, as with points along a straight side; ours must be fewer and cover the same face.
            let area = |t: &[[u32; 3]]| t.iter().map(|t| { let [a, b, c] = t.map(|i| m.positions[i as usize]); (b - a).cross(c - a) }).sum::<Vec3>().length();
            assert!(t.len() == c.t.len() && (area(&t) - area(&c.t)).abs() <= 1e-4 * area(&c.t), "{}", c.name); better += 1; continue;
        }
        // Fewer needles than Blender's: then the same surface with nothing folded, and no more triangles without area.
        let needles = |t: &[[u32; 3]]| t.iter().filter(|t| { let [a, b, c] = t.map(|i| m.positions[i as usize].as_dvec3()); let mut l = [a.distance_squared(b), b.distance_squared(c), c.distance_squared(a)]; l.sort_by(f64::total_cmp); (b - a).cross(c - a).length_squared() < l[1] * l[2] * 6.85e-4 }).count();
        if t != c.t && needles(&t) < needles(&c.t) {
            let sums = |t: &[[u32; 3]]| t.iter().fold((DVec3::ZERO, 0.0), |(s, l), t| { let [a, b, c] = t.map(|i| m.positions[i as usize].as_dvec3()); let n = (b - a).cross(c - a); (s + n, l + n.length()) }); let ((s, l), (s0, l0)) = (sums(&t), sums(&c.t));
            assert!(t.len() == c.t.len() && flat(&m, &t) <= flat(&m, &c.t) && (s - s0).length() <= 1e-5 * l0 && l <= l0 * 1.00001, "{}: {} needles for {}, flat {} for {}, area {l} for {l0}, off by {}", c.name, needles(&t), needles(&c.t), flat(&m, &t), flat(&m, &c.t), (s - s0).length()); thinner += 1; continue;
        }
        if t != c.t { if l { odd += 1; } else if n >= 32 && c.name.ends_with("True") && !c.name.starts_with(['r', 'o', 'b', 's']) || c.name.starts_with("straight") && n >= 32 && c.name.ends_with("True") { bits += 1; } else { bad.push(&c.name[..]); } } }
    println!("{better} with fewer flat triangles than Blender, {thinner} with fewer needles; {odd} of {lattice} lattice loops and {bits} long straight runs differ"); assert!(bad.is_empty(), "{} differ: {bad:?}", bad.len()); assert!(odd <= 41 && bits <= 12, "{odd} lattice loops, {bits} straight runs differ");
}
#[test]
fn tangled_outlines_stay_quick() {
    // Quadratic work would take minutes here.
    let n = 200_000; let arm = |k: f64| (0..n / 2).map(move |i| { let a = i as f64 * 0.01; DVec2::new(a.cos(), a.sin()) * (1.0 + a * 0.1) * k }); let spiral: Vec<DVec2> = arm(1.0005).chain(arm(1.0).rev()).collect(); let comb: Vec<DVec2> = (0..n - 2).map(|i| DVec2::new(-(i as f64), if i % 2 == 0 { 3.0 } else { 1.0 })).chain([DVec2::new(-(n as f64 - 3.0), 0.0), DVec2::ZERO]).collect();
    for (q, name) in [(spiral, "spiral"), (comb, "comb")] { let t0 = std::time::Instant::now(); let t = xen_core::tessellate::ear_clip(&q); assert_eq!(t.len(), n - 2); let a: f64 = t.iter().map(|t| (q[t[1] as usize] - q[t[0] as usize]).perp_dot(q[t[2] as usize] - q[t[0] as usize])).sum::<f64>() * 0.5; let want = xen_core::tessellate::signed_area(&q); assert!((a - want).abs() < want.abs() * 1e-6, "{name} {a} {want}"); println!("{name} {:?}", t0.elapsed()); assert!(t0.elapsed().as_secs() < 20, "{name}"); }
}
#[test]
fn older_files_get_the_defaults_of_newer_fields() {
    let f: FCurve = serde_json::from_str(r#"{"data_path":"location"}"#).unwrap(); assert_eq!(f.auto_smoothing, "CONT_ACCEL"); let d: Driver = serde_json::from_str("{}").unwrap(); assert_eq!(d.extrapolation, "LINEAR"); let c: Collection = serde_json::from_str(r#"{"name":"c"}"#).unwrap(); assert_eq!(c.instance_offset, Vec3::ZERO);
    let p: PoseBone = serde_json::from_str("{}").unwrap(); assert_eq!((p.trs.mode, p.props.schema.as_str()), (RotationMode::Quaternion, "types/PoseBone")); // a saved pose bone keeps its own mode
    let old = serde_json::to_string(&PoseBone { trs: Trs::default(), ..Default::default() }).unwrap(); assert_eq!(serde_json::from_str::<PoseBone>(&old).unwrap().trs.mode, Trs::default().mode); let s = serde_json::to_string(&DataRef::Scene).unwrap(); assert_eq!(serde_json::from_str::<DataRef>(&s).unwrap(), DataRef::Scene);
}
#[test]
fn hair_attributes_keep_their_kind() {
    let strand = |n| Spline { points: vec![SplinePoint::default(); n], ..Default::default() }; let mut c = Curve { kind: "HAIR".into(), splines: vec![strand(4), strand(4)], props: PropBag::new("types/Curves"), ..Default::default() };
    // Two strands of four points: eight numbers could be one a point or a quaternion a strand.
    let q = AttrData::Quat(vec![[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]]); c.set_attribute("turn", CurveDomain::Curve, &q).unwrap(); let i = AttrData::Int((0..8).collect()); c.set_attribute("n", CurveDomain::Point, &i).unwrap();
    let mut c: Curve = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap(); assert_eq!(c.attribute("turn"), Some((CurveDomain::Curve, q))); assert_eq!(c.attribute("n"), Some((CurveDomain::Point, i))); assert_eq!(c.attribute_names(), ["n", "turn"]);
    assert!(c.set_attribute("x", CurveDomain::Point, &AttrData::Float(vec![0.0])).unwrap_err().to_string().contains("8 points")); assert!(c.set_attribute("radius", CurveDomain::Point, &AttrData::Float(vec![0.0; 8])).is_err());
    c.props.set_raw("old", PropValue::Floats(vec![0.5; 24])); assert!(matches!(c.attribute("old"), Some((CurveDomain::Point, AttrData::Float3(_))))); // as older files have them
}
