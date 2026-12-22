//! Against what Blender 5.2.1's EXACT solver made of the same operands (fixtures/make_blender_cases.py).
mod common;
use common::*;
use xen_bool::*;
use xen_core::*;

#[test]
fn same_results_as_blender() {
    let cases: serde_json::Value = serde_json::from_str(include_str!("fixtures/blender_cases.json")).unwrap(); let cases = cases.as_array().unwrap(); assert!(cases.len() >= 40);
    let f = |v: &serde_json::Value| v.as_f64().unwrap(); let mut wrong = vec![];
    for c in cases {
        let l: Vec<Mesh> = c["solids"].as_array().unwrap().iter().map(|s| solid(&s.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|p| Vec3::from([0, 1, 2].map(|i| f(&p[i]) as f32))).collect()).collect::<Vec<_>>())).collect();
        let op = match c["op"].as_str().unwrap() { "UNION" => BoolOp::Union, "INTERSECT" => BoolOp::Intersect, _ => BoolOp::Difference }; let (m, r) = run_opt(&l[0], &l[1..].iter().collect::<Vec<_>>(), op, &BoolOptions::default());
        let b = &c["blender"]; let (v, a) = (f(&b["volume"]), f(&b["area"])); let (lo, hi) = m.bounds().unwrap(); let size = (hi - lo).length() as f64;
        let off = (0..3).map(|i| (lo[i] as f64 - f(&b["lo"][i])).abs().max((hi[i] as f64 - f(&b["hi"][i])).abs())).fold(0.0, f64::max) / size;
        let line = format!("{:<28} {:<10} volume {:.6} / {v:.6} ({:+.1e})  area {:.5} / {a:.5} ({:+.1e})  bounds {off:.0e}  verts {} / {}  faces {} / {}  open {} / {}", c["name"].as_str().unwrap(), c["op"].as_str().unwrap(), m.volume(), m.volume() / v - 1.0, m.area(), m.area() / a - 1.0, m.verts_len(), b["verts"], m.faces_len(), b["faces"], r.open_edges, b["open"]);
        println!("{line}"); let bad = (m.volume() / v - 1.0).abs() > 1e-3 || (m.area() / a - 1.0).abs() > 1e-3 || off > 1e-5 || r.slivers + r.backward_tris > 0; if bad { wrong.push(line); }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}
