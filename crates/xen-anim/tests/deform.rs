//! F-curves, skinning, shape keys and automatic weights against Blender 5.2.1 (fixtures/make_deform.py).
use serde_json::Value as J;
use xen_anim::*;
use xen_core::*;

fn data() -> J { serde_json::from_str(include_str!("fixtures/deform.json")).unwrap() }
fn f(j: &J) -> f32 { j.as_f64().unwrap() as f32 }
fn s(j: &J) -> String { j.as_str().unwrap_or("").into() }
fn l(j: &J) -> &[J] { j.as_array().unwrap() }
fn v3(j: &J) -> Vec3 { Vec3::new(f(&j[0]), f(&j[1]), f(&j[2])) }
fn mat(j: &J) -> Mat4 { Mat4::from_cols_slice(&l(j).iter().map(f).collect::<Vec<_>>()).transpose() }
fn points(j: &J) -> Vec<Vec3> { l(j).chunks(3).map(|c| Vec3::new(f(&c[0]), f(&c[1]), f(&c[2]))).collect() }
fn mesh(j: &J) -> Mesh {
    let faces: Vec<Vec<u32>> = l(&j["faces"]).iter().map(|f| l(f).iter().map(|v| v.as_u64().unwrap() as u32).collect()).collect(); let mut m = Mesh::from_polygons("m", points(&j["verts"]), &[], &faces).unwrap();
    m.vertex_groups = l(&j["groups"]).iter().map(s).collect(); m.weights = l(&j["weights"]).iter().map(|w| l(w).iter().map(|x| (x[0].as_u64().unwrap() as u16, f(&x[1]))).collect()).collect(); m
}
fn armature(j: &J) -> Armature {
    let bones = l(j).iter().map(|b| { let mut props = PropBag::new("types/Bone"); props.set_raw("envelope_weight", b["weight"].as_f64().unwrap()); props.set_raw("use_envelope_multiply", b["multiply"] == true);
        Bone { name: s(&b["name"]), parent: b["parent"].as_str().map(Into::into), use_connect: false, head: v3(&b["head"]), tail: v3(&b["tail"]), roll: roll_from_matrix(&Mat3::from_mat4(mat(&b["rest"]))), use_deform: b["deform"] == true, head_radius: f(&b["head_radius"]), tail_radius: f(&b["tail_radius"]), envelope_distance: f(&b["envelope"]), inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props, custom: Default::default() } }).collect();
    Armature { name: "a".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() }
}
fn worst(a: &[Vec3], b: &[Vec3]) -> f32 { assert_eq!(a.len(), b.len()); a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, |m, x| if x.is_nan() { f32::INFINITY } else { m.max(x) }) }
fn curve(j: &J) -> FCurve {
    let keys = l(&j["keys"]).iter().map(|k| Keyframe { frame: f(&k[0]), value: f(&k[1]), handle_left: [f(&k[2]), f(&k[3])], handle_right: [f(&k[4]), f(&k[5])], interpolation: s(&k[6]), easing: s(&k[7]), handle_left_type: s(&k[8]), handle_right_type: s(&k[9]), ..Default::default() }).collect();
    FCurve { modifiers: vec![], data_path: "location".into(), array_index: 0, group: String::new(), slot: String::new(), extrapolation: s(&j["extrapolation"]), mute: false, keys, cycles: j["cycles"] == true, auto_smoothing: s(&j["smooth"]), ..Default::default() }
}

#[test]
fn fcurves() {
    let (d, mut bad) = (data(), vec![]);
    for (i, j) in l(&d["curves"]).iter().enumerate() {
        let c = curve(j); let (a, b, v) = (f(&j["from"]), f(&j["to"]), l(&j["values"])); let n = v.len();
        let w = v.iter().enumerate().map(|(k, v)| (eval_fcurve(&c, a + (b - a) * k as f32 / (n - 1) as f32) - f(v)).abs()).enumerate().fold((0, 0f32), |m, x| if x.1 > m.1 { x } else { m });
        if w.1 > 1e-4 { bad.push(format!("{i}: {:.1e} at {:.3} ({} keys, {}, cycles {}, {:?})", w.1, a + (b - a) * w.0 as f32 / (n - 1) as f32, c.keys.len(), c.extrapolation, c.cycles, c.keys.iter().map(|k| (k.frame, &k.interpolation, &k.easing)).collect::<Vec<_>>())); }
    }
    assert!(bad.is_empty(), "{} off\n{}", bad.len(), bad.join("\n"));
}
#[test]
fn automatic_handles() {
    let (d, mut bad, mut n) = (data(), vec![], 0);
    for (i, j) in l(&d["curves"]).iter().enumerate() {
        let c = curve(j); n += 1; let mut r = c.clone();
        for k in &mut r.keys { for (h, t) in [(&mut k.handle_left, &k.handle_left_type), (&mut k.handle_right, &k.handle_right_type)] { if t.starts_with("AUTO") || t == "VECTOR" { *h = [k.frame, k.value]; } } } recalc_handles(&mut r);
        let w = r.keys.iter().zip(&c.keys).map(|(a, b)| (0..2).map(|x| (a.handle_left[x] - b.handle_left[x]).abs().max((a.handle_right[x] - b.handle_right[x]).abs())).fold(0.0, f32::max)).fold(0.0, f32::max);
        if w > 1e-3 { bad.push(format!("{i}: {w:.1e}, extrapolation {}: {}", c.extrapolation, c.keys.iter().zip(&r.keys).map(|(k, r)| format!("\n    ({:.2}, {:.2}) {} {} {} left {:.2?} here {:.2?}, right {:.2?} here {:.2?}", k.frame, k.value, k.interpolation, k.handle_left_type, k.handle_right_type, k.handle_left, r.handle_left, k.handle_right, r.handle_right)).collect::<String>())); }
    }
    assert!(n > 20 && bad.is_empty(), "{} of {n} off\n{}", bad.len(), bad.join("\n"));
}
#[test]
fn skinning() {
    let (d, mut bad) = (data(), vec![]);
    for (i, j) in l(&d["skins"]).iter().enumerate() {
        let (m, a) = (mesh(j), armature(&j["bones"])); let pose = Pose { bones: a.bones.iter().map(|b| (b.name.clone(), mat(&j["pose"][&b.name]))).collect(), ..Default::default() };
        let o = SkinOptions { preserve_volume: j["dq"] == true, vertex_groups: j["vg"] == true, envelopes: j["env"] == true, mask: s(&j["mask"]), invert_mask: j["invert"] == true };
        let got = skin_with(&m, &a, &pose, mat(&j["to"]), &o).unwrap().positions; let want = points(&j["result"]);
        if std::env::var("XEN_SKIN").is_ok_and(|x| x == i.to_string()) { for v in 0..got.len() { println!("{v} {:.1e} {:?}", got[v].distance(want[v]), m.weights[v]); } println!("{:?}", m.vertex_groups); }
        let w = worst(&got, &want); if w > 1e-4 { bad.push(format!("{i}: {w:.1e} {o:?}")); }
    }
    assert!(bad.is_empty(), "{} off\n{}", bad.len(), bad.join("\n"));
}
#[test]
fn shape_keys() {
    let (d, mut bad) = (data(), vec![]);
    for (i, j) in l(&d["shapes"]).iter().enumerate() {
        let mut m = mesh(j); let keys = l(&j["keys"]).iter().enumerate().map(|(i, k)| ShapeKey { name: format!("k{i}"), value: f(&k["value"]), slider_min: -1.0, slider_max: 1.0, mute: k["mute"] == true, relative_to: k["to"].as_u64().unwrap() as usize, vertex_group: s(&k["group"]), positions: points(&k["co"]) }).collect();
        m.shape_keys = Some(ShapeKeys { relative: j["relative"] == true, eval_time: f(&j["time"]), keys, anim: Default::default() }); let w = worst(&mix_shape_keys(&m), &points(&j["result"])); if w > 1e-4 { bad.push(format!("{i}: {w:.1e} relative {} time {} {} {}", j["relative"], j["time"], j["interpolation"], j["frames"])); }
    }
    assert!(bad.is_empty(), "{} off\n{}", bad.len(), bad.join("\n"));
}
#[test]
fn bone_heat() {
    let (d, mut bad) = (data(), vec![]);
    for (i, j) in l(&d["heat"]).iter().enumerate() {
        let (m, a) = (mesh(j), armature(&j["bones"])); let mut o = m.clone(); o.weights.clear(); o.vertex_groups.clear(); automatic_weights(&o, &a, mat(&j["to"])).unwrap().apply(&mut o); let mut w = 0f32;
        let of = |m: &Mesh, v: usize, g: &str| m.vertex_groups.iter().position(|x| x == g).and_then(|g| m.weights.get(v)?.iter().find(|x| x.0 as usize == g)).map_or(0.0, |x| x.1);
        for v in 0..m.verts_len() { for g in &m.vertex_groups { w = w.max((of(&m, v, g) - of(&o, v, g)).abs()); } } if w > 2e-3 { bad.push(format!("{i}: {w:.1e}, groups {:?} and {:?}", m.vertex_groups, o.vertex_groups)); }
    }
    assert!(bad.is_empty(), "{} off\n{}", bad.len(), bad.join("\n"));
}
