//! Runs the same UV jobs as tests/fixtures/compare.py and measures both sides with the same `stats`.
//!   cargo run --release -p xen-uv --example uv_compare -- DIR [mesh names]
use std::time::Instant;
mod gap;
use xen_core::{AttrData, Domain, Mesh, Vec2, Vec3};
use xen_uv::*;

fn floats(v: &serde_json::Value) -> Vec<f32> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect() }

fn load(d: &serde_json::Value) -> Mesh {
    let pos: Vec<Vec3> = floats(&d["positions"]).chunks(3).map(Vec3::from_slice).collect();
    let faces: Vec<Vec<u32>> = d["faces"].as_array().unwrap().iter().map(|f| f.as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect()).collect();
    let mut m = Mesh::from_polygons("m", pos, &[], faces).unwrap();
    let seams: std::collections::HashSet<(u64, u64)> = d["seams"].as_array().unwrap().iter().map(|e| { let (a, b) = (e[0].as_u64().unwrap(), e[1].as_u64().unwrap()); (a.min(b), a.max(b)) }).collect();
    let v: Vec<bool> = m.edges.iter().map(|e| seams.contains(&(e[0].min(e[1]) as u64, e[0].max(e[1]) as u64))).collect();
    m.set_attr("uv_seam", Domain::Edge, AttrData::Bool(v)).unwrap();
    m
}

fn with_uv(m: &Mesh, d: &serde_json::Value) -> Mesh {
    let mut o = m.clone();
    o.set_uv("UVMap", floats(d).chunks(2).map(Vec2::from_slice).collect()).unwrap();
    o
}

fn row(job: &str, who: &str, seconds: f64, m: &Mesh) {
    let s = stats(m).unwrap();
    let gap = gap::between_islands(m);
    println!("  {job:<10} {who:<8} {seconds:>7.3} s  islands {:>5}  fill {:>5.1} %  area-str {:.4}  angle-str {:.4}  L2 {:.4}  flipped {:>5}  overlap-pairs {:>6}  outside {}  min-gap {gap:.5}", s.islands, s.uv_area * 100.0, s.area_stretch, s.angle_stretch, s.l2_stretch, s.flipped_faces, s.overlapping_pairs, s.out_of_bounds);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = &args[0];
    let names = ["monkey", "torus", "sphere", "rock", "terrain", "bracket", "housing_50k", "manifold_50k", "panels_50k", "boxes", "lettering", "gear"];
    let jobs = std::env::var("JOBS").unwrap_or_else(|_| "pack smart angle conformal stretch".into());
    for name in names.iter().filter(|n| args.len() == 1 || args[1..].iter().any(|a| a == *n)) {
        let d: serde_json::Value = serde_json::from_slice(&std::fs::read(format!("{dir}/{name}.json")).unwrap()).unwrap();
        let base = load(&d);
        println!("{name}: {} faces", base.faces_len());
        let time = |k: &str| d["times"][k].as_f64().unwrap();
        let run = |f: &dyn Fn(&mut Mesh), start: &Mesh| {
            let mut best = f64::MAX;
            let mut out = start.clone();
            for _ in 0..3 {
                let mut m = start.clone();
                let t = Instant::now();
                f(&mut m);
                best = best.min(t.elapsed().as_secs_f64());
                out = m;
                if best > 5.0 { break; }
            }
            (best, out)
        };
        let fraction = PackOptions { margin: 0.001, margin_method: MarginMethod::Fraction, ..Default::default() };
        if jobs.contains("pack") {
            row("pack", "blender", time("pack"), &with_uv(&base, &d["uv_pack"]));
            let (t, m) = run(&|m| { pack_islands(m, &fraction).unwrap(); }, &with_uv(&base, &d["uv_smart"]));
            row("pack", "xen", t, &m);
        }
        if jobs.contains("smart") {
            row("smart", "blender", time("smart"), &with_uv(&base, &d["uv_smart"]));
            let (t, m) = run(&|m| { smart_project(m, None, &SmartProjectOptions { island_margin: 0.001, margin_method: MarginMethod::Fraction, ..Default::default() }).unwrap(); }, &base);
            row("smart", "xen", t, &m);
        }
        for (key, method) in [("angle", Method::AngleBased), ("conformal", Method::Conformal), ("stretch", Method::MinimumStretch)] {
            if !jobs.contains(key) { continue; }
            row(key, "blender", time(key), &with_uv(&base, &d[format!("uv_{key}")]));
            let (t, m) = run(&|m| { unwrap(m, None, method, &UnwrapOptions { margin: 0.001, margin_method: MarginMethod::Fraction, ..Default::default() }).unwrap(); }, &base);
            row(key, "xen", t, &m);
        }
    }
}
