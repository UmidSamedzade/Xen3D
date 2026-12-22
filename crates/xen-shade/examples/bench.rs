//! Interpreter and BSDF speed on one thread: cargo run --release -p xen-shade --example bench
use std::{hint::black_box, time::Instant};
use xen_core::{glam::{Vec2, Vec3, Vec4}, nodes::NodeTree, Document};
use xen_shade::*;
struct Plain;
impl Host for Plain {
    fn attribute(&self, h: &Hit, _: u32, o: Vec2) -> Vec4 { (h.position + h.dpdx * o.x + h.dpdy * o.y).extend(1.0) }
    fn texture(&self, _: u32, uv: Vec2) -> Vec4 { uv.extend(0.5).extend(1.0) }
    fn object(&self, _: &Hit) -> ObjectInfo { Default::default() }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, _: &Hit, _: f32, _: bool, _: Vec2) -> bool { false }
}
fn material(build: impl Fn(&mut NodeTree, &str)) -> Program {
    let mut doc = Document::new(); let m = doc.new_material("m"); let mut t = NodeTree::default(); let p = t.add("ShaderNodeBsdfPrincipled", Some("p")).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&p, 0, &o, 0).unwrap(); build(&mut t, &p); let x = doc.materials.get_mut(m).unwrap(); x.tree = t; x.use_nodes = true; compile_surface(&doc, m).unwrap()
}
fn noise(t: &mut NodeTree, name: &str, scale: f32, detail: f32) { let n = t.add("ShaderNodeTexNoise", Some(name)).unwrap(); t.nodes[&n].set_input("Scale", scale).unwrap(); t.nodes[&n].set_input("Detail", detail).unwrap(); }
fn best(n: usize, mut f: impl FnMut()) -> f64 { (0..15).map(|_| { let s = Instant::now(); f(); s.elapsed().as_secs_f64() }).fold(f64::MAX, f64::min) / n as f64 }
fn main() {
    let list: Vec<(&str, Program)> = vec![
        ("plain Principled", material(|_, _| {})),
        ("one noise (detail 2) into colour", material(|t, p| { noise(t, "n", 5.0, 2.0); t.link_named("n", "Color", p, "Base Color").unwrap(); })),
        ("worn metal: 2 noises, ramp, map ranges, mix, bump", material(|t, p| {
            noise(t, "a", 4.0, 5.0); noise(t, "b", 30.0, 2.0); for n in ["r", "s"] { t.add("ShaderNodeMapRange", Some(n)).unwrap(); } t.add("ShaderNodeValToRGB", Some("ramp")).unwrap(); t.add("ShaderNodeMath", Some("m")).unwrap(); t.nodes["m"].props.set("operation", "MULTIPLY").unwrap(); t.add("ShaderNodeBump", Some("bump")).unwrap();
            t.link_named("a", "Fac", "r", "Value").unwrap(); t.link_named("b", "Fac", "s", "Value").unwrap(); t.link_named("r", "Result", "ramp", "Fac").unwrap(); t.link_named("ramp", "Color", p, "Base Color").unwrap(); t.link("r", 0, "m", 0).unwrap(); t.link("s", 0, "m", 1).unwrap(); t.link_named("m", "Value", p, "Roughness").unwrap(); t.link_named("b", "Fac", "bump", "Height").unwrap(); t.link_named("bump", "Normal", p, "Normal").unwrap(); t.nodes[p].set_input("Metallic", 1.0).unwrap();
        })),
    ];
    const N: usize = 256; let hits: Vec<Hit> = (0..N).map(|i| { let f = i as f32; let (x, y) = ((f * 0.618_034).fract(), (f * 0.754_877_7).fract()); Hit { position: Vec3::new(x * 4.0, y * 4.0, x * y), normal: Vec3::Z, ng: Vec3::Z, incoming: Vec3::new(x - 0.5, y - 0.5, 0.8).normalize(), dpdu: Vec3::X, dpdv: Vec3::Y, dpdx: Vec3::X * 0.01, dpdy: Vec3::Y * 0.01, flags: flag::CAMERA | flag::BUMP_CORRECTION, ..Default::default() } }).collect(); let mut out = vec![Closures::default(); N];
    for (name, p) in &list {
        let batch = best(N * 400, || for _ in 0..400 { eval_batch(p, black_box(&hits), &Plain, &mut out); }); let one = best(N * 80, || for _ in 0..80 { for (h, o) in hits.iter().zip(&mut out) { eval(p, black_box(h), &Plain, o); } });
        let e = best(N * 400, || for k in 0..400 { for (h, c) in hits.iter().zip(&out) { black_box(bsdf::eval_all(c, h, Vec3::new(0.3, k as f32 * 0.001, 0.8).normalize(), u32::MAX)); } }); let s = best(N * 400, || for k in 0..400 { for (h, c) in hits.iter().zip(&out) { black_box(bsdf::sample_all(c, h, Vec3::new(0.3, k as f32 * 0.002, 0.4))); } });
        println!("{name}: {:.2} M evaluations/s in batches, {:.2} M/s one by one; {} ops, {} registers; BSDF eval {:.1} M/s, sample {:.1} M/s", 1e-6 / batch, 1e-6 / one, p.block.ops.len(), p.block.registers, 1e-6 / e, 1e-6 / s);
    }
    let v = color::View::new("AgX", "None", 0.0, 1.0).unwrap(); let t = best(N * 800, || for _ in 0..800 { for h in &hits { black_box(v.apply(h.position)); } }); println!("AgX view: {:.1} M pixels/s", 1e-6 / t);
}
