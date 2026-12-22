//! Pixels Blender wrote for every view, look, exposure and gamma, and the same on the GPU.
#![allow(clippy::chunks_exact_to_as_chunks)]
#[path = "common/gpu.rs"]
mod gpu;
use xen_core::Vec3;
use xen_shade::color::View;
#[test]
fn views_match_the_pixels_blender_writes() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/"); let read = |n: &str| std::fs::read(format!("{dir}{n}")).unwrap(); let meta: serde_json::Value = serde_json::from_slice(&read("color.json")).unwrap();
    let rgb: Vec<f32> = read("color.in.bin").chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect(); let want = read("color.out.bin"); let n = meta["pixels"].as_u64().unwrap() as usize; let (mut bad, mut worst, mut done) = (vec![], 0.0f64, 0); let gpu = gpu::Gpu::new();
    for (k, c) in meta["cases"].as_array().unwrap().iter().enumerate() {
        let v = match View::new(c["view"].as_str().unwrap(), c["look"].as_str().unwrap(), c["exposure"].as_f64().unwrap() as f32, c["gamma"].as_f64().unwrap() as f32) { Ok(v) => v, Err(e) => { assert!(c["view"] == "False Color", "{e}"); continue } }; done += 1;
        let out: Vec<f32> = rgb.chunks_exact(3).flat_map(|c| v.apply(Vec3::from_slice(c)).to_array()).collect(); let e: Vec<f64> = out.iter().zip(&want[k * n * 3..][..n * 3]).map(|(a, b)| ((a * 255.0).round() as f64 - *b as f64).abs()).collect();
        let mean = e.iter().sum::<f64>() / e.len() as f64; let top = e.iter().cloned().fold(0.0, f64::max); worst = worst.max(mean); let i = e.iter().position(|x| *x == top).unwrap(); let label = format!("{} / {} / {} / {}: mean {mean:.3}, worst {top} at {:?}: {} for {}", c["view"], c["look"], c["exposure"], c["gamma"], &rgb[i / 3 * 3..i / 3 * 3 + 3], out[i] * 255.0, want[k * n * 3 + i]);
        println!("{label}"); if mean > 0.5 { bad.push(label); }
        if let Some(g) = &gpu && (c["look"] != "None" && k % 3 == 0 || c["exposure"] != 0.0) {
            let code = format!("@group(0) @binding(0) var<storage, read> data: array<f32>; @group(0) @binding(1) var<storage, read> rgb: array<f32>; @group(0) @binding(2) var<storage, read_write> result: array<f32>; fn xen_view_data(i: u32) -> f32 {{ return data[i]; }}\n{}\n@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{ let i = id.x * 3u; let c = xen_display(vec3<f32>(rgb[i], rgb[i + 1u], rgb[i + 2u])); result[i] = c.x; result[i + 1u] = c.y; result[i + 2u] = c.z; }}", v.wgsl());
            let got = g.run(&code, &[bytemuck::cast_slice(&v.wgsl_data()), bytemuck::cast_slice(&rgb)], n * 3, n as u32); let d = got.iter().zip(&out).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max); assert!(d < 1e-3, "GPU differs by {d}: {} {}", c["view"], c["look"]);
        }
    }
    println!("{done} views, worst mean {worst:.3}/255"); assert!(done >= 60 && bad.is_empty(), "{}", bad.join("\n"));
}
#[test]
fn views_refuse_what_they_cannot_do() {
    assert!(View::new("ACES 2.0", "None", 0.0, 1.0).is_err() && View::new("AgX", "Nope", 0.0, 1.0).is_err() && View::new("AgX", "None", 0.0, 0.0).is_err());
    let v = View::new("AgX", "None", 0.0, 1.0).unwrap(); for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 1e38] { let c = v.apply(Vec3::new(x, 0.5, x)); assert!(c.is_finite() && c.min_element() >= 0.0 && c.max_element() <= 1.0, "{x}: {c}"); }
}
