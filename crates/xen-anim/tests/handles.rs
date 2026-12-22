//! Handles as `FCurve.update()` leaves them in Blender 5.2.1 (fixtures/make_handles.py), over all pairs of handle types.
use xen_anim::recalc_handles;
use xen_core::*;

#[test]
fn handles_match_blender() {
    let d: serde_json::Value = serde_json::from_str(include_str!("fixtures/handles.json")).unwrap(); let mut bad = vec![]; let mut n = 0; let s = |v: &serde_json::Value| v.as_str().unwrap().to_string(); let filter = std::env::var("XEN_HANDLES").unwrap_or_default();
    for (i, c) in d.as_array().unwrap().iter().enumerate() {
        if !filter.is_empty() && filter != i.to_string() { continue; }
        let rows = |k: &str| -> Vec<[f32; 6]> { serde_json::from_value(c[k].clone()).unwrap() }; let t = c["types"].as_array().unwrap(); n += 1;
        let keys = rows("before").iter().zip(t).map(|(r, t)| Keyframe { frame: r[0], value: r[1], handle_left: [r[2], r[3]], handle_right: [r[4], r[5]], interpolation: s(&t[2]), handle_left_type: s(&t[0]), handle_right_type: s(&t[1]), ..Default::default() }).collect();
        let mut f = FCurve { extrapolation: s(&c["extrapolation"]), cycles: c["cycles"] == true, auto_smoothing: s(&c["smooth"]), keys, ..Default::default() }; recalc_handles(&mut f); let (b, a) = (rows("before"), rows("after")); let mut worst = 0f32; let mut text = String::new();
        for (j, k) in f.keys.iter().enumerate() {
            let got = [k.handle_left[0], k.handle_left[1], k.handle_right[0], k.handle_right[1]]; let e = got.iter().zip(&a[j][2..]).map(|(g, w)| (g - w).abs() / w.abs().max(1.0)).fold(0.0, f32::max); worst = worst.max(e);
            text += &format!("\n   {} ({:.2}, {:.2}) {} {} {} {:.3?} -> {:.3?} here {got:.3?}", if e > 1e-3 { "*" } else { " " }, b[j][0], b[j][1], k.handle_left_type, k.handle_right_type, k.interpolation, &b[j][2..], &a[j][2..]);
        }
        if worst > 1e-3 { bad.push((worst, format!("{i} {} cycles {}{text}", f.extrapolation, f.cycles))); }
    }
    assert!(bad.is_empty(), "{} of {n} off\n{}", bad.len(), bad.iter().map(|b| b.1.as_str()).collect::<Vec<_>>().join("\n"));
}
