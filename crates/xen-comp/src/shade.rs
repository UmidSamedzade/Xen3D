//! Nodes shared with materials: Mix, curves and Gamma here because they carry alpha, the rest through the shader compiler.
use crate::{eval::*, image::*};
use rayon::prelude::*;
use xen_core::{glam::{Vec2, Vec3, Vec4}, nodes::{Link, Node, NodeTree}, value::{CurveMap, CurvePoint, PropValue}, Document, Material, Result};
use xen_shade::{ramp::Curve, AttributeRef, Closures, Hit, Host, ObjectInfo, Program};

/// Inputs of the node come as mesh attributes; `Hit::prim` is the pixel.
struct Px<'a> { ins: &'a [Value], attrs: Vec<usize> }
impl Host for Px<'_> {
    fn attribute(&self, h: &Hit, i: u32, _: Vec2) -> Vec4 { Vec4::from(self.ins[self.attrs[i as usize]].at(h.prim as usize)) }
    fn texture(&self, _: u32, _: Vec2) -> Vec4 { Vec4::ZERO }
    fn object(&self, _: &Hit) -> ObjectInfo { ObjectInfo::default() }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, _: &Hit, _: f32, _: bool, _: Vec2) -> bool { false }
}
/// The node's curves: as set, else the ones it starts with.
pub fn curves(n: &Node, key: &str, or: impl Fn() -> CurveMap) -> CurveMap { match n.props.get(key) { Some(PropValue::Curves(c)) => c.clone(), _ => or() } }
pub fn line(count: usize, lo: f32) -> CurveMap { let p = |x: f32| CurvePoint { x, y: x, handle: "AUTO".into() }; CurveMap { curves: vec![vec![p(lo), p(1.0)]; count], clip_min: [lo; 2], ..Default::default() } }
pub fn rgb_curves(c: &CurveMap) -> [Curve; 4] { std::array::from_fn(|i| Curve::new(c.curves.get(i).map_or(&[][..], |c| c), c.extend != "HORIZONTAL")) }

impl<'a> Ev<'a> {
    pub fn shader(&mut self, at: At<'a>) -> Result<Vec<Value>> {
        let n = at.node;
        match n.idname.as_str() {
            "ShaderNodeMix" if n.props.str("data_type") == "RGBA" => { let (f, a, b) = (self.get(at, "Factor_Float")?, self.get(at, "A_Color")?, self.get(at, "B_Color")?); let v = mix(n.props.str("blend_type"), n.props.bool("clamp_factor"), n.props.bool("clamp_result"), false, &f, &a, &b); return Ok(n.outputs.iter().map(|s| if s.identifier == "Result_Color" { v.clone() } else { zero(Ty::Float) }).collect()); }
            "ShaderNodeMixRGB" => { let (f, a, b) = (self.input(at, 0)?, self.input(at, 1)?, self.input(at, 2)?); return Ok(vec![mix(n.props.str("blend_type"), true, n.props.bool("use_clamp"), n.props.bool("use_alpha"), &f, &a, &b)]); }
            "ShaderNodeGamma" => { let (c, g) = (self.input(at, 0)?, self.input(at, 1)?); return Ok(vec![Self::pix(Ty::Color, [&c, &g], |[c, g]| { let f = |x: f32| if x > 0.0 { x.powf(g[0]) } else { x }; [f(c[0]), f(c[1]), f(c[2]), c[3]] })]); }
            "ShaderNodeRGBCurve" => { let (f, c) = (self.input(at, 0)?, self.input(at, 1)?); let t = rgb_curves(&curves(n, "mapping", || line(4, 0.0))); return Ok(vec![Self::pix(Ty::Color, [&c, &f], |[c, f]| { let mut o = c; for k in 0..3 { let v = t[k].at(t[3].at(c[k])); o[k] = c[k] + (v - c[k]) * f[0]; } o[3] = 1.0; o })]); }
            _ => {}
        }
        let mut ins = vec![]; let mut tree = NodeTree::default(); let mut links = vec![];
        for (i, s) in n.inputs.iter().enumerate() {
            let implicit = s.identifier == "Vector" && n.idname.starts_with("ShaderNodeTex") && !self.is_linked(at, "Vector");
            let v = if implicit { let d = self.region(); Self::pix_on(Some(d), Ty::Vec, [], |x, y, []| { let k = d.w.max(d.h) as f32; [(2.0 * x as f32 + 1.0 - d.w as f32) / k, (2.0 * y as f32 + 1.0 - d.h as f32) / k, 0.0, 0.0] }) } else { self.input(at, i)? };
            if v.ty == Ty::Text { continue; }
            let name = format!("in{}", ins.len()); ins.push(v); let mut a = Node::new("ShaderNodeAttribute")?; a.props.set_raw("attribute_name", name.as_str()); a.props.set_raw("attribute_type", "GEOMETRY");
            links.push(Link { from_node: name.clone(), from_socket: match ty(&s.kind) { Ty::Color => 0, Ty::Vec => 1, _ => 2 }, to_node: "n".into(), to_socket: i }); tree.nodes.insert(name, a);
        }
        let d = Self::domain(&ins.iter().collect::<Vec<_>>()); if let Some(d) = d { for v in &mut ins { *v = v.on(d); } }
        tree.nodes.insert("n".into(), n.clone()); let mut out = Node::new("ShaderNodeOutputAOV")?; out.props.set_raw("aov_name", "o"); tree.nodes.insert("o".into(), out); tree.links = links;
        let mut res = vec![]; let ramp = n.idname == "ShaderNodeValToRGB";
        for (i, s) in n.outputs.iter().enumerate() {
            let t = ty(&s.kind); if !at.wants(i) && !ramp { res.push(zero(t)); continue; } let color = t != Ty::Float;
            let mut tree = tree.clone(); tree.links.push(Link { from_node: "n".into(), from_socket: i, to_node: "o".into(), to_socket: usize::from(!color) });
            let mut doc = Document::default(); let m = doc.materials.insert(Material { name: at.name.into(), use_nodes: true, tree, ..Default::default() });
            let p = xen_shade::compile_aov(&doc, m, "o", color)?.ok_or_else(|| missing(&format!("the {} node", n.idname)))?; if let Some(w) = p.warnings.first() { return Err(missing(w)); }
            res.push(run(&p, &ins, d, t)?);
        }
        if ramp && let [c, a] = &res[..] { let v = Self::pix(Ty::Color, [c, a], |[c, a]| [c[0], c[1], c[2], a[0]]); res[0] = v; }
        Ok(res)
    }
}
fn run(p: &Program, ins: &[Value], d: Option<Domain>, t: Ty) -> Result<Value> {
    let attrs = p.attributes.iter().map(|a| match a { AttributeRef::Geometry(n) | AttributeRef::Color(n) => n.strip_prefix("in").and_then(|n| n.parse().ok()).filter(|i| *i < ins.len()), _ => None }.ok_or_else(|| missing("this shader node"))).collect::<Result<Vec<usize>>>()?;
    let host = Px { ins, attrs }; let n = d.map_or(1, |d| d.len()); let mut px = vec![[0.0f32; 4]; n];
    px.par_chunks_mut(1024).enumerate().for_each(|(c, r)| {
        let mut hits = [Hit::default(); 32]; let mut o = vec![Closures::default(); 32];
        for (b, r) in r.chunks_mut(32).enumerate() { for (i, h) in hits.iter_mut().enumerate() { h.prim = (c * 1024 + b * 32 + i).min(n - 1) as u32; } xen_shade::eval_batch(p, &hits[..r.len()], &host, &mut o[..r.len()]); for (q, o) in r.iter_mut().zip(&o) { let e = o.emission; *q = [e.x, e.y, e.z, 1.0]; } }
    });
    Ok(match d { Some(d) => Value::image(t, d, px), None => Value::one(t, px[0]) })
}

/// Blend modes; the alpha is the first colour's, except for a plain mix.
pub fn blend(kind: &str) -> fn(f32, P, P) -> P {
    fn each(t: f32, a: P, b: P, f: impl Fn(f32, f32, f32, f32) -> f32) -> P { let m = 1.0 - t; [f(a[0], b[0], t, m), f(a[1], b[1], t, m), f(a[2], b[2], t, m), a[3]] }
    fn hue(t: f32, a: P, b: P, f: impl Fn([f32; 3], [f32; 3]) -> [f32; 3]) -> P { let (x, y) = (rgb_to_hsv(a), rgb_to_hsv(b)); if y[1] == 0.0 { return a; } let c = hsv_to_rgb(f(x, y)); each(t, a, [c[0], c[1], c[2], 1.0], |a, b, t, m| m * a + t * b) }
    match kind {
        "DARKEN" => |t, a, b| each(t, a, b, |a, b, t, m| m * a + t * a.min(b)), "MULTIPLY" => |t, a, b| each(t, a, b, |a, b, t, m| a * (m + t * b)),
        "BURN" => |t, a, b| each(t, a, b, |a, b, t, m| { let q = m + t * b; if q <= 0.0 { 0.0 } else { (1.0 - (1.0 - a) / q).clamp(0.0, 1.0) } }),
        "LIGHTEN" => |t, a, b| each(t, a, b, |a, b, t, m| m * a + t * a.max(b)), "SCREEN" => |t, a, b| each(t, a, b, |a, b, t, m| 1.0 - (m + t * (1.0 - b)) * (1.0 - a)),
        "DODGE" => |t, a, b| each(t, a, b, |a, b, t, _| if a != 0.0 { let q = 1.0 - t * b; if q <= 0.0 { 1.0 } else { (a / q).min(1.0) } } else { 0.0 }), "ADD" => |t, a, b| each(t, a, b, |a, b, t, _| a + t * b),
        "OVERLAY" => |t, a, b| each(t, a, b, |a, b, t, m| if a < 0.5 { a * (m + 2.0 * t * b) } else { 1.0 - (m + 2.0 * t * (1.0 - b)) * (1.0 - a) }),
        "SOFT_LIGHT" => |t, a, b| each(t, a, b, |a, b, t, m| { let s = 1.0 - (1.0 - b) * (1.0 - a); m * a + t * ((1.0 - a) * b * a + a * s) }), "LINEAR_LIGHT" => |t, a, b| each(t, a, b, |a, b, t, _| a + t * (2.0 * b - 1.0)),
        "DIFFERENCE" => |t, a, b| each(t, a, b, |a, b, t, m| m * a + t * (a - b).abs()), "EXCLUSION" => |t, a, b| each(t, a, b, |a, b, t, m| (m * a + t * (a + b - 2.0 * a * b)).max(0.0)), "SUBTRACT" => |t, a, b| each(t, a, b, |a, b, t, _| a - t * b),
        "DIVIDE" => |t, a, b| each(t, a, b, |a, b, t, m| if b != 0.0 { m * a + t * a / b } else { a }),
        "HUE" => |t, a, b| hue(t, a, b, |a, b| [b[0], a[1], a[2]]), "COLOR" => |t, a, b| hue(t, a, b, |a, b| [b[0], b[1], a[2]]),
        "SATURATION" => |t, a, b| { let h = rgb_to_hsv(a); if h[1] == 0.0 { return a; } let c = hsv_to_rgb([h[0], (1.0 - t) * h[1] + t * rgb_to_hsv(b)[1], h[2]]); [c[0], c[1], c[2], a[3]] },
        "VALUE" => |t, a, b| { let h = rgb_to_hsv(a); let c = hsv_to_rgb([h[0], h[1], (1.0 - t) * h[2] + t * rgb_to_hsv(b)[2]]); [c[0], c[1], c[2], a[3]] },
        _ => |t, a, b| { let m = 1.0 - t; std::array::from_fn(|i| m * a[i] + t * b[i]) },
    }
}
fn mix(kind: &str, clamp_t: bool, clamp: bool, alpha: bool, f: &Value, a: &Value, b: &Value) -> Value {
    let g = blend(kind); Ev::pix(Ty::Color, [a, b, f], |[a, b, f]| { let mut t = if clamp_t { f[0].clamp(0.0, 1.0) } else { f[0] }; if alpha { t *= b[3]; } let o = g(t, a, b); if clamp { [o[0].clamp(0.0, 1.0), o[1].clamp(0.0, 1.0), o[2].clamp(0.0, 1.0), o[3]] } else { o } })
}
pub fn rgb_to_hsv(c: P) -> [f32; 3] { let (m, n) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2])); let d = m - n; let h = if d == 0.0 { 0.0 } else if m == c[0] { (c[1] - c[2]) / d } else if m == c[1] { 2.0 + (c[2] - c[0]) / d } else { 4.0 + (c[0] - c[1]) / d } / 6.0; [if h < 0.0 { h + 1.0 } else { h }, if m != 0.0 { d / m } else { 0.0 }, m] }
pub fn hsv_to_rgb(h: [f32; 3]) -> [f32; 3] { let k = |n: f32| { let q = (n + h[0] * 6.0).rem_euclid(6.0); h[2] - h[2] * h[1] * q.min(4.0 - q).clamp(0.0, 1.0) }; [k(5.0), k(3.0), k(1.0)] }
