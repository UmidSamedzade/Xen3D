//! Physics rather than Blender: lobes in a white furnace, reciprocity, and pdfs that integrate to one and agree with sampling.
use xen_core::{glam::{Vec2, Vec3}, nodes::NodeTree, value::PropValue, Document};
use xen_shade::*;
struct Plain;
impl Host for Plain {
    fn attribute(&self, _: &Hit, _: u32, _: Vec2) -> xen_core::glam::Vec4 { Default::default() }
    fn texture(&self, _: u32, _: Vec2) -> xen_core::glam::Vec4 { Default::default() }
    fn object(&self, _: &Hit) -> ObjectInfo { Default::default() }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, _: &Hit, _: f32, _: bool, _: Vec2) -> bool { false }
}
fn lobes(node: &str, props: &[(&str, &str)], inputs: &[(&str, f32)], h: &Hit) -> Closures { at(&program(node, props, inputs), h) }
fn at(p: &Program, h: &Hit) -> Closures { let mut c = Closures::default(); eval(p, h, &Plain, &mut c); c }
fn program(node: &str, props: &[(&str, &str)], inputs: &[(&str, f32)]) -> Program {
    let mut doc = Document::new(); let m = doc.new_material("m"); let mut t = NodeTree::default(); let n = t.add(node, None).unwrap(); for (k, v) in props { t.nodes[&n].props.set(k, *v).unwrap(); }
    for s in &mut t.nodes[&n].inputs { if s.identifier.ends_with("Color") && s.kind == "RGBA" { s.default = PropValue::Floats(vec![1.0; 4]); } } for (k, v) in inputs { t.nodes[&n].set_input(k, *v).unwrap(); }
    let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&n, 0, &o, 0).unwrap(); let x = doc.materials.get_mut(m).unwrap(); x.tree = t; x.use_nodes = true; compile_surface(&doc, m).unwrap()
}
fn hit(cosine: f32, back: bool) -> Hit { Hit { normal: Vec3::Z, ng: Vec3::Z, incoming: Vec3::new((1.0 - cosine * cosine).sqrt(), 0.0, cosine), dpdu: Vec3::X, dpdv: Vec3::Y, flags: flag::CAMERA | flag::BUMP_CORRECTION | if back { flag::BACKFACING } else { 0 }, ..Default::default() } }
/// Low-discrepancy points in the unit cube (Roberts' R3).
fn point(i: u32) -> Vec3 { let g = 1.220_744_1_f64; let i = i as f64 + 0.5; Vec3::new((i / g).fract() as f32, (i / (g * g)).fract() as f32, (i / (g * g * g)).fract() as f32) }
const N: u32 = 1 << 16;
type Case = (&'static str, &'static [(&'static str, &'static str)], &'static [(&'static str, f32)], bool);
/// White, lossless materials. Lossy ones by design in Cycles (single scattering, strong anisotropy, sheen, toon) are in the pdf test only.
const WHITE: &[Case] = &[
    ("ShaderNodeBsdfDiffuse", &[], &[], false), ("ShaderNodeBsdfTranslucent", &[], &[], false),
    ("ShaderNodeBsdfAnisotropic", &[("distribution", "MULTI_GGX")], &[("Roughness", 0.3)], false), ("ShaderNodeBsdfAnisotropic", &[("distribution", "MULTI_GGX")], &[("Roughness", 1.0)], false),
    ("ShaderNodeBsdfGlass", &[("distribution", "MULTI_GGX")], &[("Roughness", 0.3), ("IOR", 1.5)], false), ("ShaderNodeBsdfGlass", &[("distribution", "MULTI_GGX")], &[("Roughness", 0.9), ("IOR", 1.5)], false), ("ShaderNodeBsdfGlass", &[("distribution", "MULTI_GGX")], &[("Roughness", 0.6), ("IOR", 1.45)], true), ("ShaderNodeBsdfGlass", &[], &[("Roughness", 0.0), ("IOR", 1.5)], false),
    ("ShaderNodeBsdfPrincipled", &[], &[("Roughness", 0.5)], false), ("ShaderNodeBsdfPrincipled", &[], &[("Roughness", 0.2)], false), ("ShaderNodeBsdfPrincipled", &[], &[("Metallic", 1.0), ("Roughness", 0.7)], false), ("ShaderNodeBsdfPrincipled", &[], &[("Transmission Weight", 1.0), ("Roughness", 0.5)], false), ("ShaderNodeBsdfPrincipled", &[], &[("Coat Weight", 1.0), ("Coat Roughness", 0.3), ("Roughness", 0.6)], false),
];
const OTHER: &[Case] = &[
    ("ShaderNodeBsdfAnisotropic", &[("distribution", "MULTI_GGX")], &[("Roughness", 0.8), ("Anisotropy", 0.7)], false), ("ShaderNodeBsdfDiffuse", &[], &[("Roughness", 0.8)], false), ("ShaderNodeBsdfAnisotropic", &[("distribution", "GGX")], &[("Roughness", 0.6), ("Anisotropy", -0.5)], false), ("ShaderNodeBsdfAnisotropic", &[("distribution", "BECKMANN")], &[("Roughness", 0.5)], false), ("ShaderNodeBsdfAnisotropic", &[("distribution", "ASHIKHMIN_SHIRLEY")], &[("Roughness", 0.4)], false),
    ("ShaderNodeBsdfRefraction", &[("distribution", "GGX")], &[("Roughness", 0.4), ("IOR", 1.4)], false), ("ShaderNodeBsdfRefraction", &[("distribution", "BECKMANN")], &[("Roughness", 0.4), ("IOR", 1.4)], true), ("ShaderNodeBsdfGlass", &[("distribution", "BECKMANN")], &[("Roughness", 0.5), ("IOR", 1.4)], false),
    ("ShaderNodeBsdfSheen", &[("distribution", "MICROFIBER")], &[("Roughness", 0.5)], false), ("ShaderNodeBsdfSheen", &[("distribution", "ASHIKHMIN")], &[("Roughness", 0.5)], false), ("ShaderNodeBsdfToon", &[("component", "DIFFUSE")], &[("Size", 0.5), ("Smooth", 0.3)], false), ("ShaderNodeBsdfToon", &[("component", "GLOSSY")], &[("Size", 0.5), ("Smooth", 0.3)], false),
    ("ShaderNodeBsdfPrincipled", &[], &[("Sheen Weight", 1.0), ("Coat Weight", 0.5), ("Coat Roughness", 0.4), ("Roughness", 0.4), ("Anisotropic", 0.6), ("Metallic", 0.4), ("Transmission Weight", 0.5)], false), ("ShaderNodeBsdfMetallic", &[], &[("Roughness", 0.4), ("Anisotropy", 0.5)], false),
];
/// Mean of value / pdf over samples: what leaves of a uniform white light.
fn furnace(c: &Closures, h: &Hit, n: u32) -> Vec3 { (0..n).map(|i| { let s = bsdf::sample_all(c, h, point(i)); if s.label == 0 || s.pdf <= 0.0 { Vec3::ZERO } else { s.value / s.pdf } }).sum::<Vec3>() / n as f32 }

#[test]
fn white_surfaces_neither_gain_nor_lose_light() {
    let mut bad = vec![]; for (n, p, i, back) in WHITE { for cosine in [1.0, 0.7, 0.3, 0.1] { let h = hit(cosine, *back); let c = lobes(n, p, i, &h); let e = furnace(&c, &h, N); println!("{n} {p:?} {i:?} cos {cosine}: {e:?}"); if e.max_element() > 1.015 || e.min_element() < if *n == "ShaderNodeBsdfPrincipled" || cosine < 0.2 { 0.93 } else { 0.98 } { bad.push(format!("{n} {p:?} {i:?} back {back} cos {cosine}: {e}")); } } }
    for (n, p, i, back) in OTHER { for cosine in [1.0, 0.5, 0.1] { let h = hit(cosine, *back); let c = lobes(n, p, i, &h); let e = furnace(&c, &h, N); if e.max_element() > 1.015 { bad.push(format!("{n} {p:?} {i:?} gains: {e}")); } } } assert!(bad.is_empty(), "{}", bad.join("\n"));
}
#[test]
fn reflection_is_reciprocal() {
    // Closures with their own weights and albedo scaling depend on the viewer by design in Blender, so single lobes with weight one are compared.
    // The closures are made anew for each viewer, since rough diffuse carries the viewer's share of its multiple scattering in its weight.
    let mut bad = vec![]; let mut tested = 0; for (n, p, i, _) in WHITE.iter().chain(OTHER) { if n.contains("Principled") || n.contains("Refraction") || n.contains("Sheen") || n.contains("Toon") { continue; } let prog = program(n, p, i);
        for k in 0..200 { let (a, b) = (point(k), point(k + 1000)); let dir = |p: Vec3| { let z = 0.15 + 0.8 * p.x; let r = (1.0 - z * z).sqrt(); let f = p.y * 6.283_185_5; Vec3::new(r * f.cos(), r * f.sin(), z) }; let (x, y) = (dir(a), dir(b)); 
            let f = |i: Vec3, o: Vec3| { let h = Hit { incoming: i, ..hit(1.0, false) }; let mut q = at(&prog, &h).list[0]; if q.energy_scale != 0.0 { q.energy_scale = 1.0; } bsdf::eval(&q, &h, Vec3::Z, o).value.x / o.z }; let (u, v) = (f(x, y), f(y, x)); tested += 1; if (u - v).abs() > 1e-3 * u.max(v).max(0.01) { bad.push(format!("{n} {p:?} {i:?}: {u} {v}")); break; } } }
    assert!(tested > 1000 && bad.is_empty(), "{tested} {}", bad.join("\n"));
}
/// Cycles' rough refraction gives light even where no microfacet could bend it that way (its source has a TODO about it), and so does this
/// crate, to match its pictures. Sampling never goes there, so those directions are left out of the integral.
fn impossible(c: &Closures, h: &Hit, d: Vec3) -> bool { d.z < 0.0 && c.lobes().iter().any(|q| matches!(q.kind, kind::GGX_GLASS | kind::GGX_REFRACTION | kind::BECKMANN_GLASS | kind::BECKMANN_REFRACTION) && { let m = -(d * q.ior + h.incoming); let m = m * m.z.signum(); m.dot(h.incoming) <= 0.0 || m.dot(d) >= 0.0 }) }
#[test]
fn pdfs_match_what_is_sampled() {
    // Directions are counted in 8 x 16 cells of equal solid angle over the sphere and compared with the pdf summed over the same cells.
    const Z: usize = 8; const F: usize = 16; let n = 1 << 20; use rayon::prelude::*;
    let bad: Vec<String> = WHITE.par_iter().chain(OTHER).flat_map_iter(|(name, p, i, back)| { let mut bad = vec![]; if i.contains(&("Roughness", 0.0)) { return bad; } for cosine in [0.9, 0.4] {
        let h = hit(cosine, *back); let c = lobes(name, p, i, &h); let (mut seen, mut sum) = (vec![0.0f64; Z * F], vec![0.0f64; Z * F]); let cell = |d: Vec3| ((d.z * 0.5 + 0.5) * Z as f32).min(Z as f32 - 1.0) as usize * F + (((d.y.atan2(d.x) / 6.283_185_5 + 1.0).fract() * F as f32) as usize).min(F - 1); let mut worst = 0.0f32;
        for k in 0..n { let s = bsdf::sample_all(&c, &h, point(k)); if s.label == 0 { continue; } seen[cell(s.wo)] += 1.0 / n as f64; if k % 512 == 0 && s.pdf < 1e3 { let e = bsdf::eval_all(&c, &h, s.wo, u32::MAX); let d = (e.pdf - s.pdf).abs() / s.pdf.max(1e-3) + (e.value - s.value).abs().max_element() / s.value.max_element().max(1e-3); worst = worst.max(d); } }
        for k in 0..n { let u = point(k); let z = u.x * 2.0 - 1.0; let r = (1.0 - z * z).max(0.0).sqrt(); let f = u.y * 6.283_185_5; let d = Vec3::new(r * f.cos(), r * f.sin(), z); if impossible(&c, &h, d) { continue; } let e = bsdf::eval_all(&c, &h, d, u32::MAX); sum[cell(d)] += e.pdf as f64 * 12.566_370_6 / n as f64; }
        let total: f64 = sum.iter().sum(); let off = seen.iter().zip(&sum).map(|(a, b)| (a - b).abs()).sum::<f64>(); println!("{name} {p:?} {i:?} cos {cosine}: pdf integrates to {total:.4}, cells differ by {off:.4}, eval against sample {worst:.1e}");
        if total > 1.02 || off > 0.04 || worst > 0.02 { bad.push(format!("{name} {p:?} {i:?} back {back} cos {cosine}: integral {total:.4}, cells off {off:.4}, eval against sample {worst:.1e}")); }
    } bad }).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// White hair keeps its light and Chiang's pdf integrates to one. Huang's does not claim to: Cycles returns a pdf of 1 there, and its evaluated value
/// integrates to more light than its sampling gives (tests/bsdf.rs shows this crate has Blender's values), so only sampling is held to the furnace.
#[test]
fn hair_scatters_what_it_receives() {
    let mut bad = vec![]; for model in ["CHIANG", "HUANG"] { let prog = program("ShaderNodeBsdfHairPrincipled", &[("model", model), ("parametrization", "COLOR")], &[("Roughness", 0.4), ("Radial Roughness", 0.4), ("Offset", 0.0), ("Random Color", 0.0), ("Random Roughness", 0.0)]);
        for cosine in [1.0, 0.7, 0.4] { let h = hit(cosine, false); let c = at(&prog, &h); let e = furnace(&c, &h, N); let (mut sum, mut all) = (0.0f64, 0.0f64); for k in 0..N * 4 { let u = point(k); let z = u.x * 2.0 - 1.0; let r = (1.0 - z * z).max(0.0).sqrt(); let f = u.y * 6.283_185_5; let e = bsdf::eval_all(&c, &h, Vec3::new(r * f.cos(), r * f.sin(), z), u32::MAX); let w = 12.566_370_6 / (N * 4) as f64; sum += e.pdf as f64 * w; all += e.value.x as f64 * w; }
            println!("{model} cos {cosine}: {} lobes, furnace {e}, value integrates to {all:.4}, pdf to {sum:.4}", c.count); if c.count == 0 || e.max_element() > 1.05 || e.min_element() < 0.9 || model == "CHIANG" && ((sum - 1.0).abs() > 0.02 || (all - 1.0).abs() > 0.02) { bad.push(format!("{model} cos {cosine}: furnace {e}, integral {sum:.4}")); } } }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
