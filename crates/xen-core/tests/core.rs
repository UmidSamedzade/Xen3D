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
