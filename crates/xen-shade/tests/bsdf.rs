//! Every shader node's scattering and albedo against Blender 5.2.1 (tests/fixtures/make_bsdf.py).
#[path = "common/fixture.rs"]
mod fixture;
use fixture::*;
use xen_core::{glam::Vec3, nodes::NodeTree, Document};
use xen_shade::*;

#[test]
fn scattering_matches_blender() {
    let f = load("bsdf"); let only = std::env::var("ONLY").ok(); let start = f.after_params(); let n = f.points; let suns: Vec<Vec3> = f.meta["suns"].as_array().unwrap().iter().map(|s| Vec3::from_array(std::array::from_fn(|i| s[i].as_f64().unwrap() as f32))).collect(); let mut bad = vec![]; let mut all = vec![];
    for (ci, c) in f.meta["cases"].as_array().unwrap().iter().enumerate() {
        let label = format!("#{ci} {} {} flip={} {}", c["node"].as_str().unwrap(), c["props"], c.get("flip").is_some_and(|f| f == true), c["inputs"]); if only.as_ref().is_some_and(|x| !label.contains(x.as_str())) { continue; }
        let mut t = NodeTree::default(); let k = node(&mut t, c); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&k, 0, &o, 0).unwrap(); let mut doc = Document::new(); let mut p = surface(&mut doc, t); p.info.bump_correction = c.get("correction").is_none_or(|v| v == true);
        let flip = c.get("flip").is_some_and(|f| f == true); let hits: Vec<Hit> = (0..n).map(|i| { let mut h = hit(i); if flip { h.flags |= flag::BACKFACING; }
        if p.info.bump_correction { h.flags |= flag::BUMP_CORRECTION; } let (x, y) = ((i % 8) as f32, (i / 8) as f32); (h.dpdu, h.dpdv) = triangle(x + 0.5, y + 0.5, flip); h }).collect(); let mut out = vec![Closures::default(); n]; eval_batch(&p, &hits, &Params { f: &f, program: &p }, &mut out);
        for (what, name) in ["scatter", "diffuse colour", "glossy colour", "transmission colour"].iter().enumerate() {
            let (mut e, mut at, mut sum, mut count) = (0.0f32, (0, Vec3::ZERO, Vec3::ZERO), 0.0f64, 0);
            for (s, w) in suns.iter().enumerate() { for i in 0..n {
                let q = start + (((ci * 4 + s) * 4 + what) * n + i) * 3; let want = Vec3::from_slice(&f.data[q..q + 3]); let cl = &out[i];
                assert!(cl.flags & !p.info.may & !has::EVAL == 0 && cl.count <= p.info.max_closures, "{label}: made more than promised: {} lobes of {}, flags {:x} of {:x}", cl.count, p.info.max_closures, cl.flags, p.info.may); assert!(cl.lobes().iter().all(|c| p.info.kinds >> c.kind & 1 == 1), "{label}: a kind that was not announced");
                let got = match what { 0 => bsdf::eval_all(cl, &hits[i], *w, u32::MAX).value + cl.emission, _ => cl.lobes().iter().filter(|c| { match what { 1 => bsdf::is_diffuse(c.kind) || c.kind >= 40, 2 => bsdf::is_glossy(c.kind), _ => bsdf::is_transmission(c.kind) } }).map(|c| if what == 1 { c.weight } else { bsdf::albedo(c, &hits[i], what == 2, what == 3) }).sum() };
                let d = ((got - want).abs() / want.abs().max(Vec3::splat(0.1))).max_element(); let d = if d.is_nan() { 9.0 } else { d }; sum += d as f64; count += 1; if d > e { e = d; at = (s * 100 + i, got, want); }
            } }
            let mean = sum / count as f64; all.push((mean, e)); let (a, b) = if what == 0 { (2e-3, 2e-2) } else { (5e-3, 3e-2) }; if mean > a || e > b { bad.push(format!("{label} {name}: mean {mean:.1e} worst {e:.1e} at {}: got {} Blender {}", at.0, at.1, at.2)); }
        }
    }
    let mean = all.iter().map(|a| a.0).sum::<f64>() / all.len() as f64; println!("{} comparisons, mean relative error {mean:.2e}, worst {:.2e}", all.len(), all.iter().map(|a| a.1).fold(0.0, f32::max)); assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
/// Edges of the triangle of the 8x8 plane under a point.
fn triangle(x: f32, y: f32, _flip: bool) -> (Vec3, Vec3) { let d = Vec3::new(1.0, 1.0, 0.0); if x > y { (Vec3::X, d) } else { (d, Vec3::Y) } }
/// The Huang hair model, whose value is a random estimate, so both sides are averaged and compared by lobe (tests/fixtures/make_hair.py).
#[test]
fn huang_hair_matches_blender() {
    let f = load("hair"); let start = f.after_params(); let n = f.points; let suns: Vec<Vec3> = f.meta["suns"].as_array().unwrap().iter().map(|s| Vec3::from_array(std::array::from_fn(|i| s[i].as_f64().unwrap() as f32))).collect(); let mut bad = vec![];
    for (ci, c) in f.meta["cases"].as_array().unwrap().iter().enumerate() {
        let mut t = NodeTree::default(); let k = node(&mut t, c); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&k, 0, &o, 0).unwrap(); let mut doc = Document::new(); let p = surface(&mut doc, t);
        for (s, w) in suns.iter().enumerate() {
            let (mut got, mut want, mut off) = (0.0f64, 0.0f64, 0.0f64); for i in (0..n).filter(|i| i % 8 != i / 8) { // on the diagonal Blender's samples fall on both triangles, whose tangents differ
                let mut h = hit(i); (h.dpdu, h.dpdv) = triangle((i % 8) as f32 + 0.5, (i / 8) as f32 + 0.5, false); let mut cl = Closures::default(); eval(&p, &h, &Params { f: &f, program: &p }, &mut cl);
                let mut sum = 0.0f64; for seed in 0..2048u32 { h.seed = seed.wrapping_mul(0x9e37_79b9); sum += bsdf::eval_all(&cl, &h, *w, u32::MAX).value.element_sum() as f64 / 3.0; } let a = sum / 2048.0;
                let q = start + ((ci * 4 + s) * n + i) * 3; let b = f.data[q..q + 3].iter().sum::<f32>() as f64 / 3.0; let m = (n - 8) as f64; got += a / m; want += b / m; off += (a - b).abs() / m;
            }
            println!("HUANG {} sun {s}: {got:.5} Blender {want:.5}, mean difference per point {off:.5}", c["inputs"]); if off > 0.03 * want + 1e-3 { bad.push(format!("{} sun {s}: {got} Blender {want}, per point {off}", c["inputs"])); }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
