//! Generated WGSL: valid for naga, and equal to the CPU interpreter on the real GPU.
#[path = "common/fixture.rs"]
mod fixture;
#[path = "common/gpu.rs"]
mod gpu;
use fixture::*;
use xen_core::{glam::Vec3, nodes::NodeTree, Document};
use xen_shade::*;

const HOST: &str = "
@group(0) @binding(0) var<storage, read> data: array<f32>;
@group(0) @binding(1) var<storage, read> params: array<f32>;
@group(0) @binding(2) var<storage, read> which: array<u32>;
@group(0) @binding(3) var<storage, read> entries: array<u32>;
@group(0) @binding(4) var<storage, read> hits: array<Hit>;
@group(0) @binding(5) var<storage, read_write> result: array<f32>;
fn xen_data(i: u32) -> f32 { return data[i]; }
fn xen_attribute(hit: ptr<function, Hit>, i: u32, offset: vec2<f32>) -> vec4<f32> { let k = which[i]; if (k == 0xffffffffu) { return vec4<f32>(0.0); } let a = (k * 64u + (*hit).seed % 64u) * 3u; return vec4<f32>(params[a], params[a + 1u], params[a + 2u], 1.0); }
fn xen_texture(i: u32, uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }
fn xen_object(hit: ptr<function, Hit>) -> ObjectInfo { let m = mat4x4<f32>(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0); return ObjectInfo(m, m, vec4<f32>(1.0), 0.0, 0.0, vec2<f32>(0.0)); }
fn xen_other_object(i: u32) -> ObjectInfo { var h: Hit; return xen_object(&h); }
fn xen_camera() -> CameraInfo { let m = mat4x4<f32>(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0); return CameraInfo(m, m, m); }
fn xen_ao(hit: ptr<function, Hit>, normal: vec3<f32>, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32 { return 1.0; }
fn xen_bevel(hit: ptr<function, Hit>, radius: f32, samples: u32) -> vec3<f32> { return (*hit).normal; }
fn xen_wireframe(hit: ptr<function, Hit>, size: f32, pixels: bool, offset: vec2<f32>) -> bool { return false; }
";
fn validate(code: &str) {
    let m = naga::front::wgsl::parse_str(code).unwrap_or_else(|e| panic!("{}", e.emit_to_string(code))); naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default()).validate(&m).unwrap_or_else(|e| panic!("{}", e.emit_to_string(code)));
}
struct Job { entries: Vec<u32>, which: Vec<u32>, data: Vec<f32>, code: String }
fn job(f: &Fixture, p: &[&Program], main: &str) -> Job {
    let host = if main.contains("result[id.x] = c;") { HOST.replace("result: array<f32>", "result: array<Closures>") } else { HOST.to_string() };
    let s = shader(p).unwrap(); let which = p.iter().flat_map(|p| p.attributes.iter()).map(|a| match a { AttributeRef::Geometry(n) => f.params.iter().position(|x| x == n).map_or(u32::MAX, |i| i as u32), _ => u32::MAX }).chain([u32::MAX]).collect();
    let code = format!("{WGSL_TYPES}{host}{}{main}", wgsl::wgsl(p).unwrap()); validate(&code); validate(&format!("{WGSL_TYPES}{HOST}{}", s.nodes)); Job { entries: s.programs.iter().flat_map(|e| [e.function, e.bases[0], e.bases[1], e.bases[2], e.bases[3]]).collect(), which, data: wgsl_data(p), code }
}
const EVAL: &str = "let p = id.x / 64u; var h = hits[id.x]; var c: Closures; xen_eval(entries[p * 5u], vec4<u32>(entries[p * 5u + 1u], entries[p * 5u + 2u], entries[p * 5u + 3u], entries[p * 5u + 4u]), &h, &c);";

#[test]
fn nodes_on_the_gpu_match_the_cpu() {
    let f = load("nodes"); let mut all = vec![];
    for c in f.meta["cases"].as_array().unwrap() { for o in c["outputs"].as_array().unwrap() { let mut t = NodeTree::default(); let n = node(&mut t, c); let s = t.nodes[&n].outputs.iter().position(|s| s.identifier == o[0].as_str().unwrap()).unwrap(); let label = format!("{} {} {}", c["node"], c.get("ramp").unwrap_or(&c["props"]), o[0]); all.push((label, emit(&mut Document::new(), t, &n, s))); } }
    let hits: Vec<Hit> = (0..64).map(hit).collect(); let g = gpu::Gpu::new(); let (mut bad, mut worst, mut total, mut numbers) = (vec![], 0.0f32, 0.0f64, 0usize); let only = std::env::var("ONLY").ok(); if let Some(o) = &only { all.retain(|a| a.0.contains(o.as_str())); }
    for part in all.chunks(std::env::var("CHUNK").ok().and_then(|c| c.parse().ok()).unwrap_or(8)) {
        let p: Vec<&Program> = part.iter().map(|x| &x.1).collect(); let j = job(&f, &p, &format!("@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{ {EVAL} result[id.x * 3u] = c.emission.x; result[id.x * 3u + 1u] = c.emission.y; result[id.x * 3u + 2u] = c.emission.z; }}"));
        let Some(g) = &g else { continue }; let h: Vec<Hit> = part.iter().flat_map(|_| hits.clone()).collect(); let got = g.run(&j.code, &[bytemuck::cast_slice(&j.data), bytemuck::cast_slice(&f.data[..f.after_params()]), bytemuck::cast_slice(&j.which), bytemuck::cast_slice(&j.entries), bytemuck::cast_slice(&h)], h.len() * 3, h.len() as u32);
        for (k, (label, p)) in part.iter().enumerate() {
            let mut out = vec![Closures::default(); 64]; eval_batch(p, &hits, &Params { f: &f, program: p }, &mut out); let mut e = (0.0f32, 0.0, 0.0, 0);
            for i in 0..64 { for q in 0..3 { let (a, b) = (got[(k * 64 + i) * 3 + q], out[i].emission[q]); if !b.is_finite() { continue; } let d = if a.is_finite() { (a - b).abs() / b.abs().max(1.0) } else { 9.0 }; total += d as f64; numbers += 1; if d > e.0 { e = (d, a, b, i); } } }
            worst = worst.max(e.0); if e.0 > 1e-3 { bad.push(format!("{label}: {:.1e} at {}: GPU {} CPU {}", e.0, e.3, e.1, e.2)); }
        }
    }
    if let Some(g) = &g { println!("{}: {} outputs, mean difference {:.1e}, worst {worst:.1e}", g.name, all.len(), total / numbers as f64); } assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn bsdfs_on_the_gpu_match_the_cpu() {
    let f = load("bsdf"); let cases = f.meta["cases"].as_array().unwrap(); let suns: Vec<Vec3> = f.meta["suns"].as_array().unwrap().iter().map(|s| Vec3::from_array(std::array::from_fn(|i| s[i].as_f64().unwrap() as f32))).collect(); let g = gpu::Gpu::new(); let mut bad = vec![]; let (mut total, mut count) = (0.0f64, 0);
    let list: Vec<String> = suns.iter().map(|s| format!("vec3<f32>({:?}, {:?}, {:?})", s.x, s.y, s.z)).collect();
    let second = format!("{WGSL_TYPES}
@group(0) @binding(0) var<storage, read> data: array<f32>; @group(0) @binding(1) var<storage, read> closures: array<Closures>; @group(0) @binding(2) var<storage, read> hits: array<Hit>; @group(0) @binding(3) var<storage, read_write> result: array<f32>;
fn xen_data(i: u32) -> f32 {{ return data[i]; }}
{}
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{ var c = closures[id.x]; var h = hits[id.x]; var o = id.x * 20u; var suns = array<vec3<f32>, {n}>({});
  for (var s = 0u; s < {n}u; s++) {{ let e = xen_bsdf_eval_all(&c, &h, suns[s], 0xffffffffu); result[o] = e.value.x; result[o + 1u] = e.value.y; result[o + 2u] = e.value.z; result[o + 3u] = e.pdf; o += 4u; }}
  let r = f32(id.x % 64u); let q = xen_bsdf_sample_all(&c, &h, fract(vec3<f32>(r * 0.37 + 0.11, r * 0.23 + 0.21, r * 0.17 + 0.05))); if (q.label != 0u) {{ result[o] = q.wo.x; result[o + 1u] = q.wo.y; result[o + 2u] = q.wo.z; }} result[o + 3u] = f32(q.label); }}", bsdf_wgsl(u64::MAX), list.join(", "), n = suns.len()); validate(&second);
    for part in cases.chunks(8) {
        let progs: Vec<(Program, bool)> = part.iter().map(|c| { let mut t = NodeTree::default(); let k = node(&mut t, c); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&k, 0, &o, 0).unwrap(); (surface(&mut Document::new(), t), c.get("flip").is_some_and(|f| f == true)) }).collect();
        // The BSDFs run in a pipeline of their own, compiled once: drivers copy their whole code into every call.
        let p: Vec<&Program> = progs.iter().map(|x| &x.0).collect(); let j = job(&f, &p, &format!("@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{ {EVAL} result[id.x] = c; }}"));
        let hits: Vec<Hit> = progs.iter().flat_map(|x| (0..64).map(move |i| { let mut h = hit(i); if x.1 { h.flags |= flag::BACKFACING; } h.flags |= flag::BUMP_CORRECTION; h })).collect(); let Some(g) = &g else { continue };
        let closures = g.run(&j.code, &[bytemuck::cast_slice(&j.data), bytemuck::cast_slice(&f.data[..f.after_params()]), bytemuck::cast_slice(&j.which), bytemuck::cast_slice(&j.entries), bytemuck::cast_slice(&hits)], hits.len() * size_of::<Closures>() / 4, hits.len() as u32);
        let got = g.run(&second, &[bytemuck::cast_slice(&wgsl_data(&[])), bytemuck::cast_slice(&closures), bytemuck::cast_slice(&hits)], hits.len() * 20, hits.len() as u32);
        for (k, (q, _)) in progs.iter().enumerate() {
            let hs = &hits[k * 64..k * 64 + 64]; let mut out = vec![Closures::default(); 64]; eval_batch(q, hs, &Params { f: &f, program: q }, &mut out); let mut w = (0.0f32, String::new()); let mut flips = 0;
            for i in 0..64 {
                let r = i as f32; let s = bsdf::sample_all(&out[i], &hs[i], Vec3::new(r * 0.37 + 0.11, r * 0.23 + 0.21, r * 0.17 + 0.05).fract()); let o = &got[(k * 64 + i) * 20..][..20];
                for (j, d) in suns.iter().enumerate() { let e = bsdf::eval_all(&out[i], &hs[i], *d, u32::MAX); for (a, b) in o[j * 4..j * 4 + 4].iter().zip([e.value.x, e.value.y, e.value.z, e.pdf]).take(if e.value.max_element() < 1e-9 { 3 } else { 4 }) { let d = if a.is_finite() { (a - b).abs() / b.abs().max(0.1) } else { 9.0 }; total += d as f64; count += 1; if d > w.0 { w = (d, format!("point {i} sun {j}: GPU {a} CPU {b}")); } } }
                // A random number near a lobe's border may fall on the other side.
                if o[19] != s.label as f32 || s.label != 0 && Vec3::from_slice(&o[16..19]).distance(s.wo) > 2e-2 { flips += 1; }
            }
            if w.0 > 2e-2 || flips > 1 { bad.push(format!("{} {} {}: worst {:.1e} {}; {flips} samples elsewhere", part[k]["node"], part[k]["props"], part[k]["inputs"], w.0, w.1)); }
        }
    }
    if let Some(g) = &g { println!("{}: {} shaders, mean difference {:.1e}", g.name, cases.len(), total / count as f64); } assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn text_depends_on_structure_only() {
    let make = |c: [f32; 4], s: f32| { let mut t = NodeTree::default(); let n = t.add("ShaderNodeTexNoise", None).unwrap(); t.nodes[&n].set_input("Scale", s).unwrap(); let r = t.add("ShaderNodeValToRGB", None).unwrap(); let xen_core::value::PropValue::Ramp(ramp) = t.nodes[&r].props.get("color_ramp").unwrap().clone() else { panic!() }; let mut ramp = ramp; ramp.stops[1].color = c; t.nodes[&r].props.set_raw("color_ramp", xen_core::value::PropValue::Ramp(ramp)); t.link_named(&n, "Fac", &r, "Fac").unwrap(); emit(&mut Document::new(), t, &r, 0) };
    let (a, b) = (make([1.0, 0.5, 0.2, 1.0], 5.0), make([0.3, 0.1, 0.9, 1.0], 7.0)); let s = shader(&[&a, &b]).unwrap(); assert_eq!(s.programs[0].function, s.programs[1].function); assert_ne!(s.programs[0].bases[0], s.programs[1].bases[0]); assert_eq!(shader(&[&a]).unwrap().nodes, shader(&[&b]).unwrap().nodes); assert_ne!(wgsl_data(&[&a]), wgsl_data(&[&b]));
    assert!(!s.nodes.contains("n_voronoi") && s.nodes.contains("n_noise_value")); for k in [0u64, 1 << kind::DIFFUSE, 1 << kind::GGX | 1 << kind::HAIR_HUANG, u64::MAX] { validate(&format!("{WGSL_TYPES}{HOST}{}", bsdf_wgsl(k))); } assert!(bsdf_wgsl(1 << kind::DIFFUSE).len() * 4 < bsdf_wgsl(u64::MAX).len());
}
