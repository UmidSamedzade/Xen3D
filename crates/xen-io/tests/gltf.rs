mod common;
use common::*;
use xen_core::*;
use xen_io::gltf;

fn loaded(name: &str) -> Document {
    let mut doc = Document::new();
    gltf::import(&mut doc, fixture(name), &Default::default()).expect("import");
    doc
}
/// Blender adds an icosphere as the bones' display shape; Xen3D has no viewport shapes.
fn without_helpers(mut want: serde_json::Value) -> serde_json::Value {
    want["objects"].as_object_mut().expect("objects").remove("Icosphere");
    want
}

#[test]
fn static_scene_matches_blender() {
    let doc = loaded("gltf/static.glb");
    let want = dump("gltf/static.json");
    check_scene(&doc, &want, &Tolerance::default());
    check_wiring(&doc, &want);
    check_rigging(&doc, &want);
}

#[test]
fn skinned_scene_matches_blender() {
    let doc = loaded("gltf/skin.gltf");
    let want = without_helpers(dump("gltf/skin.json"));
    check_scene(&doc, &want, &Tolerance::default());
    check_rigging(&doc, &want);
}

#[test]
fn transformed_rig_and_attachments_match_blender() {
    let doc = loaded("gltf/moved.glb");
    let want = without_helpers(dump("gltf/moved.json"));
    // Blender's dump shows the scene at frame 1, with the node animation applied.
    let mut posed = doc.clone();
    for id in posed.objects.ids() {
        let o = posed.objects.get_mut(id).expect("object");
        let Some(action) = o.anim.action else { continue };
        for c in doc.actions.get(action).expect("action").curves.iter().filter(|c| c.slot == o.anim.action_slot) {
            let v = xen_anim::eval_fcurve(c, 1.0);
            match c.data_path.as_str() {
                "location" => o.trs.location[c.array_index as usize] = v,
                "scale" => o.trs.scale[c.array_index as usize] = v,
                _ => {}
            }
        }
    }
    // Blender 5.2.1 drops CUBICSPLINE tangents (it sets automatic handles); Xen3D follows the file, as the glTF spec says.
    let mover = posed.object_named("mover").expect("mover");
    let o = posed.objects.get_mut(mover).expect("object");
    let u = 1.0f32 / 24.0;
    let (h10, h01) = (u * u * u - 2.0 * u * u + u, -2.0 * u * u * u + 3.0 * u * u);
    let x = h10 * 3.0 + h01;
    assert!((o.trs.location.x - x).abs() < 2e-3, "{} {x}", o.trs.location.x);
    o.trs.location.x = h01;
    check_scene(&posed, &want, &Tolerance::default());
    check_rigging(&doc, &want);
}

/// What the exporters see: every object, meshes as stored, with world matrices from the animation crate at frame 1.
fn scene(doc: &Document) -> (EvalScene, Vec<Id<Object>>) {
    let instances = doc.objects.iter().filter_map(|(id, o)| {
        let ObjectData::Mesh(m) = o.data else { return None };
        let mesh = doc.mesh(m).expect("mesh").clone();
        let materials = mesh.materials.clone();
        let matrix = xen_anim::Evaluator::new(doc, 1.0).without_animation().world(id).expect("world").as_mat4();
        Some(EvalInstance { more: Default::default(), object: id, mesh, strands: None, matrix, materials, visibility: Default::default(), hide_render: false, random: 0.0 })
    }).collect();
    (EvalScene { frame: 1.0, instances, lights: vec![], camera: None, doc: std::sync::Arc::new(doc.clone()) }, doc.objects.ids())
}

/// Export our import of each fixture, import it again, and hold it to what Blender made of the original.
#[test]
fn exports_reload_with_the_same_data() {
    let dir = scratch("gltf-export");
    for (name, out) in [("gltf/static.glb", "s.glb"), ("gltf/skin.gltf", "k.gltf"), ("gltf/moved.glb", "m.glb")] {
        let doc = loaded(name);
        let (eval, ids) = scene(&doc);
        let path = dir.join(out);
        let opt = gltf::GltfExport { export_lights: true, export_cameras: true, ..Default::default() };
        gltf::export(&eval, &ids, &path, &opt).expect("export");
        let mut back = Document::new();
        gltf::import(&mut back, &path, &Default::default()).expect("reimport");

        // Surface: every corner of every triangle, in world space, with its normal and UV.
        let surface = |d: &Document| {
            let mut all: Vec<Vec<i64>> = vec![];
            for (id, o) in d.objects.iter() {
                let ObjectData::Mesh(m) = o.data else { continue };
                let m = d.mesh(m).expect("mesh");
                let w = xen_anim::Evaluator::new(d, 1.0).without_animation().world(id).expect("world").as_mat4();
                let normals = m.corner_normals();
                for t in m.loop_tris() {
                    for c in t.corners {
                        let c = c as usize;
                        let p = w.transform_point3(m.positions[m.corner_vert[c] as usize]);
                        let n = Mat3::from_mat4(w).inverse().transpose() * normals[c];
                        let n = n.normalize_or_zero();
                        let uv = m.active_uv_map().map_or(Vec2::ZERO, |u| u[c]);
                        all.push([p.x, p.y, p.z, n.x, n.y, n.z, uv.x, uv.y].iter().map(|x| (x * 500.0).round() as i64).collect());
                    }
                }
            }
            all.sort();
            all
        };
        let (a, b) = (surface(&doc), surface(&back));
        assert_eq!(a.len(), b.len(), "{name}: triangle count");
        let off = a.iter().zip(&b).filter(|(x, y)| x.iter().zip(*y).any(|(p, q)| (p - q).abs() > 2)).count();
        assert_eq!(off, 0, "{name}: corners that moved");

        let mut names: Vec<&str> = back.materials.iter().map(|m| m.1.name.as_str()).collect();
        names.sort();
        let mut want: Vec<&str> = doc.materials.iter().map(|m| m.1.name.as_str()).collect();
        want.sort();
        assert_eq!(names, want, "{name}: materials");
        for m in doc.materials.iter() {
            let other = back.materials.iter().find(|x| x.1.name == m.1.name).expect("material").1;
            let kinds = |m: &Material| { let mut k: Vec<String> = m.tree.nodes.values().filter(|n| n.idname == "ShaderNodeTexImage").map(|n| n.label.clone()).collect(); k.sort(); k };
            assert_eq!(kinds(other), kinds(&m.1), "{name}: textures of {}", m.1.name);
            let p = |m: &Material| m.tree.nodes.values().find(|n| n.idname == "ShaderNodeBsdfPrincipled").expect("bsdf").clone();
            let (x, y) = (p(m.1), p(other));
            for key in ["IOR", "Transmission Weight", "Emission Strength", "Metallic", "Roughness", "Alpha"] {
                let v = |n: &Node| n.input(key).and_then(|s| s.default.as_f64()).unwrap_or(0.0);
                assert!((v(&x) - v(&y)).abs() < 1e-4, "{name}: {}.{key}: {} {}", m.1.name, v(&x), v(&y));
            }
        }
        for a in doc.armatures.iter() {
            let b = back.armatures.iter().next().expect("armature").1;
            for bone in &a.1.bones {
                let other = b.bone(&bone.name).unwrap_or_else(|| panic!("bone {} lost", bone.name));
                assert!(bone.head.distance(other.head) < 1e-4 && (bone.tail - bone.head).normalize().distance((other.tail - other.head).normalize()) < 1e-4, "{name}: bone {}", bone.name);
            }
        }
        for (x, y) in doc.meshes.iter().filter_map(|m| m.1.shape_keys.as_ref()).zip(back.meshes.iter().filter_map(|m| m.1.shape_keys.as_ref())) {
            assert_eq!(x.keys.iter().map(|k| &k.name).collect::<Vec<_>>(), y.keys.iter().map(|k| &k.name).collect::<Vec<_>>());
        }
        assert_eq!(back.actions.len(), doc.actions.len(), "{name}: animations");
        assert_eq!(back.lights.len(), doc.lights.len());
        assert_eq!(back.cameras.len(), doc.cameras.len());
        for l in doc.lights.iter() {
            let o = back.lights.iter().find(|x| x.1.name == l.1.name).expect("light").1;
            assert!((o.props.f32("energy") - l.1.props.f32("energy")).abs() < 1e-4);
        }
        // Animated values agree at every frame.
        for (_, action) in doc.actions.iter() {
            let other = back.actions.iter().find(|a| a.1.name == action.name).expect("action").1;
            for c in &action.curves {
                // Cubic splines are sampled a frame at a time, so compare on whole frames.
                let Some(o) = other.curves.iter().find(|o| o.data_path == c.data_path && o.array_index == c.array_index && o.slot[..2] == c.slot[..2]) else {
                    assert!(c.keys.iter().all(|k| (k.value - c.keys[0].value).abs() < 1e-5), "{name}: curve {} {} lost", c.data_path, c.array_index);
                    continue;
                };
                for f in 0..=24 {
                    // Quaternion channels mean a rotation only once normalised.
                    let value = |curves: &[FCurve], like: &FCurve| {
                        let v = xen_anim::eval_fcurve(like, f as f32);
                        if !like.data_path.ends_with("rotation_quaternion") { return v; }
                        let length = curves.iter().filter(|x| x.data_path == like.data_path && x.slot == like.slot).map(|x| xen_anim::eval_fcurve(x, f as f32).powi(2)).sum::<f32>().sqrt();
                        v / length
                    };
                    let (a, b) = (value(&action.curves, c), value(&other.curves, o));
                    assert!((a - b).abs() < 2e-3 || (c.data_path.ends_with("rotation_quaternion") && (a + b).abs() < 2e-3), "{name}: {}[{}] at {f}: {a} {b}", c.data_path, c.array_index);
                }
            }
        }
        std::fs::copy(&path, dir.join(format!("blender-{out}"))).expect("copy");
    }
}

#[test]
fn damaged_gltf_is_an_error_not_a_crash() {
    let mut seed = 0x9E37_79B9u64;
    let mut rand = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let dir = scratch("gltf-fuzz");
    let good = std::fs::read(fixture("gltf/moved.glb")).expect("fixture");
    let stat = std::fs::read(fixture("gltf/static.glb")).expect("fixture");
    for i in 0..1500 {
        let mut b = if i % 2 == 0 { good.clone() } else { stat.clone() };
        for _ in 0..1 + rand(5) {
            if b.len() < 8 { break; }
            let at = rand(b.len() - 4);
            match rand(5) {
                0 => b.truncate(at),
                1 => b[at] = rand(256) as u8,
                2 => b[at] = b'0' + rand(10) as u8,
                3 => b[at..at + 4].copy_from_slice(&[0xff; 4]),
                _ => { b.remove(at); }
            }
        }
        let path = dir.join("f.glb");
        std::fs::write(&path, &b).expect("write");
        let mut doc = Document::new();
        if gltf::import(&mut doc, &path, &Default::default()).is_ok() { for (_, m) in doc.meshes.iter() { m.validate().ok(); } } else { assert!(doc.objects.is_empty()); }
    }
}

/// The active action and those on tracks each make a clip, sampled from its own first frame even while the scene holds that frame.
#[test]
fn every_clip_starts_at_its_first_frame() {
    let mut doc = Document::new(); let o = doc.add_object("Door", ObjectData::Empty);
    let mut slide = |name: &str, from: f32, to: f32| { let keys = [(5.0, from), (9.0, to)].map(|(frame, value)| Keyframe { frame, value, handle_left: [frame - 1.0, value], handle_right: [frame + 1.0, value], interpolation: "LINEAR".into(), ..Default::default() }).to_vec(); doc.actions.insert(Action { name: name.into(), curves: vec![FCurve { data_path: "location".into(), slot: "OBDoor".into(), keys, ..Default::default() }], ..Default::default() }) };
    let (open, shut) = (slide("Open", 1.0, 3.0), slide("Shut", 7.0, 2.0)); doc.scene.frame = 5.0;
    let a = &mut doc.objects.get_mut(o).unwrap().anim; a.action = Some(open); a.action_slot = "OBDoor".into(); a.nla.push(NlaTrack { name: "Shut".into(), strips: vec![NlaStrip { name: "Shut".into(), action: Some(shut), slot: "OBDoor".into(), frame_start: 5.0, frame_end: 9.0, action_start: 5.0, action_end: 9.0, ..Default::default() }], ..Default::default() });
    let eval = EvalScene { frame: 5.0, instances: vec![], lights: vec![], camera: None, doc: std::sync::Arc::new(doc.clone()) }; let path = scratch("gltf-clips").join("c.glb"); gltf::export(&eval, &[o], &path, &Default::default()).unwrap();
    let mut back = Document::new(); gltf::import(&mut back, &path, &Default::default()).unwrap(); let mut found: Vec<(String, f32, f32)> = back.actions.iter().map(|(_, a)| { let c = a.curves.iter().find(|c| c.data_path == "location" && c.array_index == 0).unwrap(); (a.name.clone(), c.keys[0].value, c.keys.last().unwrap().value) }).collect(); found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(found.len(), 2, "{found:?}"); for (f, (name, from, to)) in found.iter().zip([("Open", 1.0, 3.0), ("Shut", 7.0, 2.0)]) { assert!(f.0.starts_with(name) && (f.1 - from).abs() < 1e-5 && (f.2 - to).abs() < 1e-5, "{found:?}"); }
    let bad = gltf::GltfExport { export_animation_mode: "SCENE".into(), ..Default::default() }; assert!(gltf::export(&eval, &[o], &path, &bad).unwrap_err().to_string().contains("export_animation_mode"));
}
