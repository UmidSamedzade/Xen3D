//! Every value node against Blender 5.2.1 (tests/fixtures/make_nodes.py).
#[path = "common/fixture.rs"]
mod fixture;
use fixture::*;
use xen_core::{nodes::NodeTree, Document};
use xen_shade::*;

#[test]
fn nodes_match_blender() {
    let f = load("nodes"); let mut at = f.after_params(); let mut bad = vec![]; let (mut loose, mut total) = (0, 0); let only = std::env::var("ONLY").ok(); let mut worst = std::collections::BTreeMap::<String, f32>::new();
    for c in f.meta["cases"].as_array().unwrap() {
        for o in c["outputs"].as_array().unwrap() {
            let (name, w) = (o[0].as_str().unwrap(), o[1].as_u64().unwrap() as usize); let want = &f.data[at..at + w * f.points]; at += w * f.points; let label = format!("{} {} {name}", c["node"].as_str().unwrap(), c.get("ramp").or(c.get("curves")).unwrap_or(&c["props"]));
            if only.as_ref().is_some_and(|x| !label.contains(x.as_str())) { continue; }
            let mut t = NodeTree::default(); let n = node(&mut t, c); let s = t.nodes[&n].outputs.iter().position(|s| s.identifier == name).unwrap(); let mut doc = Document::new();
            let m = { let e = t.add("ShaderNodeEmission", None).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&n, s, &e, 0).unwrap(); t.link(&e, 0, &o, 0).unwrap(); let m = doc.new_material("t"); let x = doc.materials.get_mut(m).unwrap(); x.tree = t; x.use_nodes = true; m };
            let p = match compile_surface(&doc, m) { Ok(p) => p, Err(e) => { bad.push(format!("{label}: {e}")); continue; } };
            let hits: Vec<Hit> = (0..f.points).map(hit).collect(); let mut out = vec![Closures::default(); f.points]; eval_batch(&p, &hits, &Params { f: &f, program: &p }, &mut out);
            // Steep functions (many octaves, near a singularity) turn the last bit of their input into more than 1e-4. How much is measured by
            // moving every input by up to three units in the last place, in 64 patterns; four times that is allowed. (Distorted noise is the worst: it adds
            // 100 to 200 to the position, so one unit there is 1.5e-5, and six octaves of lacunarity 3 multiply that by 729.)
            let mut spread = vec![0.0f32; f.points * w]; let plain = out.iter().enumerate().all(|(i, o)| (0..w).all(|q| (o.emission[q] - want[i * w + q]).abs() <= 1e-4 * want[i * w + q].abs().max(1.0))); for round in 1..if plain { 1 } else { 65u32 } { let near = Fixture { meta: serde_json::Value::Null, data: f.data[..f.after_params()].iter().enumerate().map(|(i, x)| x * (1.0 + ((i as u32).wrapping_mul(0x9E3779B1).wrapping_mul(round * 2 + 1) >> 16) as f32 / 65536.0 * 6e-7 - 3e-7)).collect(), points: f.points, params: f.params.clone() }; let mut o = out.clone(); eval_batch(&p, &hits, &Params { f: &near, program: &p }, &mut o); for i in 0..f.points * w { let d = (o[i / w].emission[i % w] - out[i / w].emission[i % w]).abs(); if d.is_finite() { spread[i] = spread[i].max(d); } } }
            let (mut e, mut k) = (0.0f32, 0); let mut n = 0;
            for i in 0..f.points { for q in 0..w { let (a, b) = (out[i].emission[q], want[i * w + q]); let d = if a.is_finite() && b.is_finite() { ((a - b).abs() - 4.0 * spread[i * w + q]).max(0.0) / b.abs().max(1.0) } else if a.is_nan() == b.is_nan() { 0.0 } else { 9.0 }; total += 1; if a.is_finite() && (a - b).abs() / b.abs().max(1.0) > 1e-4 { loose += 1; }
            if d > 1e-4 { n += 1; }
            if d > e { e = d; k = i * w + q; } } }
            let g = worst.entry(c["node"].as_str().unwrap().into()).or_default(); *g = g.max(e);
            // Even that is too little for a few points of distorted noise with more than five octaves. Recomputed there in f64, Blender's own numbers
            // were off by up to 1.2e-3 and these by 3e-4, so up to 2 points in a case may differ by 2e-3.
            if e > 1e-4 && !(c["node"] == "ShaderNodeTexNoise" && e < 2e-3 && n <= 2) { bad.push(format!("{label}: off by {e:.2e} at {} (part {}): got {}, Blender {}; {n} of {} wrong; inputs {}", k / w, k % w, out[k / w].emission[k % w], want[k], w * f.points, c["inputs"])); }
        }
    }
    println!("{loose} of {total} numbers needed more than 1e-4");  println!("largest error by node (relative above 1): {worst:#?}"); assert!(bad.is_empty(), "{} cases differ:\n{}", bad.len(), bad.join("\n"));
}
