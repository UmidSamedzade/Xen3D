//! Batches run eight points at a time where the processor can; one point alone never does. Both must give the same bits.
use xen_core::{glam::{Vec2, Vec3, Vec4}, nodes::NodeTree, value::PropValue, Document};
use xen_shade::*;
struct Plain;
impl Host for Plain {
    /// Every named attribute is another random triple of the point, so that any socket can be driven by one.
    fn attribute(&self, h: &Hit, i: u32, _: Vec2) -> Vec4 { let r = |k: u32| rnd(h.prim.wrapping_mul(977) ^ (i * 4 + k).wrapping_mul(0x9e37_79b9)); Vec4::new(r(0), r(1), r(2), 1.0) }
    fn texture(&self, _: u32, uv: Vec2) -> Vec4 { uv.extend(0.5).extend(1.0) }
    fn object(&self, _: &Hit) -> ObjectInfo { Default::default() }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, _: &Hit, _: f32, _: bool, _: Vec2) -> bool { false }
}
fn rnd(s: u32) -> f32 { let s = s.wrapping_mul(747_796_405).wrapping_add(2_891_336_453); let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737); ((w >> 22) ^ w) as f32 / 4_294_967_296.0 }
fn hits(n: u32) -> Vec<Hit> {
    (0..n).map(|i| { let r = |k: u32| rnd(i * 64 + k) * 2.0 - 1.0; let normal = Vec3::new(r(0), r(1), r(2) + 1.5).normalize(); let incoming = (normal + Vec3::new(r(3), r(4), r(5)) * 0.9).normalize(); let big = if i % 7 == 0 { 3e5 } else { 6.0 };
        Hit { position: Vec3::new(r(6), r(7), r(8)) * big, normal, ng: (normal + Vec3::new(r(9), r(10), 0.0) * 0.2).normalize(), incoming, dpdu: Vec3::X, dpdv: Vec3::Y, prim: i, seed: i, flags: flag::BUMP_CORRECTION | if i % 3 == 0 { flag::CAMERA } else { 0 } | if i % 5 == 0 { flag::BACKFACING } else { 0 }, ..Default::default() } }).collect()
}
fn run(t: NodeTree, hits: &[Hit], what: &str) {
    let mut doc = Document::new(); let m = doc.new_material("m"); let x = doc.materials.get_mut(m).unwrap(); x.tree = t; x.use_nodes = true; let p = compile_surface(&doc, m).unwrap_or_else(|e| panic!("{what}: {e}"));
    let mut many = vec![Closures::default(); hits.len()]; eval_batch(&p, hits, &Plain, &mut many);
    for (i, (h, a)) in hits.iter().zip(&many).enumerate() {
        let mut b = Closures::default(); eval(&p, h, &Plain, &mut b); let same = |x: &[f32], y: &[f32]| x.iter().zip(y).all(|(x, y)| x.to_bits() == y.to_bits() || x.is_nan() && y.is_nan());
        assert!(a.count == b.count && a.flags == b.flags && same(&a.emission.to_array(), &b.emission.to_array()) && same(&a.transparent.to_array(), &b.transparent.to_array()) && same(&a.normal.to_array(), &b.normal.to_array()), "{what}, point {i}: {:?} {} {:x} in a batch, {:?} {} {:x} alone", a.emission, a.count, a.flags, b.emission, b.count, b.flags);
        for (k, (x, y)) in a.lobes().iter().zip(b.lobes()).enumerate() { assert!(same(bytemuck::cast_slice(std::slice::from_ref(x)), bytemuck::cast_slice(std::slice::from_ref(y))), "{what}, point {i}, lobe {k}:\n{x:?}\n{y:?}"); }
    }
}
/// A socket driven by attribute `k`, moved into lo..hi.
fn drive(t: &mut NodeTree, k: usize, to: &str, socket: &str, lo: f32, hi: f32) {
    let a = t.add("ShaderNodeAttribute", None).unwrap(); t.nodes[&a].props.set("attribute_name", format!("a{k}").as_str()).unwrap(); let m = t.add("ShaderNodeMapRange", None).unwrap(); t.nodes[&m].set_input("To Min", lo).unwrap(); t.nodes[&m].set_input("To Max", hi).unwrap(); t.link_named(&a, "Fac", &m, "Value").unwrap(); t.link_named(&m, "Result", to, socket).unwrap();
}
#[test]
fn noise_is_the_same_in_batches() {
    let hits = hits(77);
    for dim in ["1D", "2D", "3D", "4D"] { for kind in ["MULTIFRACTAL", "FBM", "HYBRID_MULTIFRACTAL", "RIDGED_MULTIFRACTAL", "HETERO_TERRAIN"] { for out in ["Fac", "Color"] { for mode in 0..3 {
        let mut t = NodeTree::default(); let n = t.add("ShaderNodeTexNoise", None).unwrap(); let g = t.add("ShaderNodeNewGeometry", None).unwrap(); let e = t.add("ShaderNodeEmission", None).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap();
        t.nodes[&n].props.set("noise_dimensions", dim).unwrap(); t.nodes[&n].props.set("noise_type", kind).unwrap(); t.nodes[&n].props.set("normalize", mode != 1).unwrap(); if dim != "1D" { t.link_named(&g, "Position", &n, "Vector").unwrap(); }
        // Constant settings, then all of them different at every point, then whole octaves with distortion.
        if mode == 1 { for (k, (s, lo, hi)) in [("Detail", 0.0, 9.0), ("Roughness", 0.0, 1.0), ("Lacunarity", 1.0, 3.0), ("Distortion", -1.0, 1.0), ("Scale", 0.1, 20.0), ("Offset", -1.0, 1.0), ("Gain", 0.0, 3.0), ("W", -9.0, 9.0)].into_iter().enumerate() { drive(&mut t, k, &n, s, lo, hi); } }
        if mode == 2 { for (s, v) in [("Detail", 4.0), ("Distortion", 0.7), ("Offset", 0.4), ("Gain", 1.2)] { t.nodes[&n].set_input(s, v as f32).unwrap(); } }
        t.link_named(&n, out, &e, "Color").unwrap(); t.link(&e, 0, &o, 0).unwrap(); run(t, &hits, &format!("{dim} {kind} {out} {mode}"));
    } } } }
}
#[test]
fn principled_is_the_same_in_batches() {
    let hits = hits(77); let ranges: &[(&str, f32, f32)] = &[("Roughness", 0.0, 1.0), ("Metallic", 0.0, 1.0), ("IOR", 0.6, 2.4), ("Specular IOR Level", 0.0, 1.0), ("Anisotropic", 0.0, 1.0), ("Alpha", 0.0, 1.0), ("Transmission Weight", 0.0, 1.0), ("Coat Weight", 0.0, 1.0), ("Sheen Weight", 0.0, 1.0), ("Diffuse Roughness", 0.0, 1.0), ("Emission Strength", 0.0, 2.0), ("Subsurface Weight", 0.0, 1.0), ("Thin Film Thickness", 0.0, 500.0), ("Anisotropic Rotation", 0.0, 1.0)];
    for case in 0..300u32 {
        let mut t = NodeTree::default(); let p = t.add("ShaderNodeBsdfPrincipled", None).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&p, 0, &o, 0).unwrap(); let r = |k: u32| rnd(case * 100 + k + 9_000_000); let mut what = format!("case {case}:");
        if r(90) < 0.5 { t.nodes[&p].props.set("distribution", if r(91) < 0.5 { "GGX" } else { "MULTI_GGX" }).unwrap(); }
        for (k, (s, lo, hi)) in ranges.iter().enumerate() { let q = r(k as u32); let often = if k < 4 { 0.35 } else { 0.08 }; if q < often { drive(&mut t, k, &p, s, *lo, *hi); what += &format!(" {s} varies,"); } else if q < often * 2.0 { let v = [*lo, *hi, (lo + hi) * 0.5][case as usize % 3]; t.nodes[&p].set_input(s, v).unwrap(); what += &format!(" {s} {v},"); } }
        for (k, s) in ["Base Color", "Specular Tint", "Normal", "Coat Normal"].iter().enumerate() { if r(50 + k as u32) < [0.6, 0.2, 0.3, 0.1][k] { let a = t.add("ShaderNodeAttribute", None).unwrap(); t.nodes[&a].props.set("attribute_name", format!("c{k}").as_str()).unwrap(); t.link_named(&a, "Color", &p, s).unwrap(); what += &format!(" {s} varies,"); } }
        if r(60) < 0.2 { t.nodes[&p].set_input("Base Color", PropValue::Floats(vec![0.0, 0.0, 0.0, 1.0])).unwrap(); } run(t, &hits, &what);
    }
}
#[test]
fn bump_is_the_same_in_batches() {
    let mut hits = hits(77); for (i, h) in hits.iter_mut().enumerate() { let r = |k: u32| rnd(i as u32 * 64 + k + 5_000_000) * 0.1 - 0.05; h.dpdx = Vec3::new(r(0), r(1), r(2)); h.dpdy = if i % 11 == 0 { h.dpdx } else { Vec3::new(r(3), r(4), r(5)) }; }
    for invert in [false, true] { for (strength, distance, scale) in [(1.0f32, 1.0f32, 5.0f32), (0.3, 0.01, 40.0), (2.0, 50.0, 40.0), (0.0, 1.0, 5.0), (1.0, 0.0, 5.0)] { for metallic in [0.0f32, 1.0] {
        let mut t = NodeTree::default(); let n = t.add("ShaderNodeTexNoise", None).unwrap(); let g = t.add("ShaderNodeNewGeometry", None).unwrap(); let b = t.add("ShaderNodeBump", None).unwrap(); let p = t.add("ShaderNodeBsdfPrincipled", None).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap();
        t.nodes[&b].props.set("invert", invert).unwrap(); for (s, v) in [("Strength", strength), ("Distance", distance)] { t.nodes[&b].set_input(s, v).unwrap(); } t.nodes[&n].set_input("Scale", scale).unwrap(); t.nodes[&p].set_input("Metallic", metallic).unwrap();
        t.link_named(&g, "Position", &n, "Vector").unwrap(); t.link_named(&n, "Fac", &b, "Height").unwrap(); t.link_named(&b, "Normal", &p, "Normal").unwrap(); t.link(&p, 0, &o, 0).unwrap(); run(t, &hits, &format!("bump {invert} {strength} {distance} {scale} {metallic}"));
    } } }
}
#[test]
fn map_ranges_and_ramps_are_the_same_in_batches() {
    let hits = hits(77);
    for mode in ["LINEAR", "STEPPED", "SMOOTHSTEP", "SMOOTHERSTEP"] { for clamp in [false, true] { for ramp in ["LINEAR", "CONSTANT", "B_SPLINE"] { for varied in [false, true] {
        let mut t = NodeTree::default(); let a = t.add("ShaderNodeAttribute", None).unwrap(); t.nodes[&a].props.set("attribute_name", "x").unwrap(); let m = t.add("ShaderNodeMapRange", None).unwrap(); t.nodes[&m].props.set("interpolation_type", mode).unwrap(); t.nodes[&m].props.set("clamp", clamp).unwrap(); t.link_named(&a, "Fac", &m, "Value").unwrap();
        for (s, v) in [("From Min", 0.8f32), ("From Max", 0.2), ("To Min", -0.3), ("To Max", 1.4)] { t.nodes[&m].set_input(s, v).unwrap(); } if varied { for (k, (s, lo, hi)) in [("From Min", -1.0, 1.0), ("From Max", 0.0, 2.0), ("To Min", -2.0, 1.0), ("To Max", 0.0, 1.0)].into_iter().enumerate() { drive(&mut t, k, &m, s, lo, hi); } if mode == "STEPPED" { drive(&mut t, 7, &m, "Steps", -1.0, 6.0); } }
        let c = t.add("ShaderNodeValToRGB", None).unwrap(); if let Some(PropValue::Ramp(r)) = t.nodes[&c].props.get("color_ramp") { let mut r = r.clone(); r.interpolation = ramp.into(); t.nodes[&c].props.set("color_ramp", PropValue::Ramp(r)).unwrap(); } else { panic!("no ramp") } t.link_named(&m, "Result", &c, "Fac").unwrap();
        let e = t.add("ShaderNodeEmission", None).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link_named(&c, "Color", &e, "Color").unwrap(); t.link_named(&m, "Result", &e, "Strength").unwrap(); t.link(&e, 0, &o, 0).unwrap(); run(t, &hits, &format!("{mode} {clamp} {ramp} {varied}"));
    } } } }
}
