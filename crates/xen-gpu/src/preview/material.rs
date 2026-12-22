//! A material reduced to what the preview shows: one colour or picture, metallic, roughness, emission, alpha.
use xen_core::{DataRef, Document, Id, Image, Material, NodeTree, PropValue, Vec2};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Simple {
    pub base: [f32; 4], pub image: Option<Id<Image>>, pub image_alpha: bool, pub uv: String,
    /// uv' = linear * uv + offset (columns first).
    pub linear: [f32; 4], pub offset: Vec2, pub clip: bool,
    pub metallic: f32, pub roughness: f32, pub emission: [f32; 3], pub emission_textured: bool,
}
impl Default for Simple { fn default() -> Self { Self { base: [0.8, 0.8, 0.8, 1.0], image: None, image_alpha: false, uv: String::new(), linear: [1.0, 0.0, 0.0, 1.0], offset: Vec2::ZERO, clip: false, metallic: 0.0, roughness: 0.5, emission: [0.0; 3], emission_textured: false } } }

struct Walk<'a> { doc: &'a Document, /// Trees entered through group nodes: (tree, group node's name in the tree above).
    stack: Vec<(&'a NodeTree, &'a str)> }
enum Found { Color([f32; 4]), Image(Id<Image>, usize) }

fn color(v: &PropValue) -> [f32; 4] { match v { PropValue::Floats(f) => std::array::from_fn(|i| f.get(i).copied().unwrap_or(1.0) as f32), v => { let x = v.as_f64().unwrap_or(0.0) as f32; [x, x, x, 1.0] } } }

impl<'a> Walk<'a> {
    fn tree(&self) -> &'a NodeTree { self.stack.last().expect("the walk starts inside a tree").0 }
    /// Follows reroutes, group borders and muted nodes from an input to the output that feeds it: (node, output). Err: the unlinked value.
    fn source(&mut self, node: &str, input: usize) -> Result<(&'a str, usize), PropValue> {
        let (mut node, mut input) = (node.to_string(), input);
        for _ in 0..256 {
            let t = self.tree();
            let Some(l) = t.source(&node, input) else { return Err(t.nodes.get(&node).and_then(|n| n.inputs.get(input)).map(|s| s.default.clone()).unwrap_or_default()) };
            let Some((name, n)) = t.nodes.get_key_value(&l.from_node) else { return Err(PropValue::None) };
            match n.idname.as_str() {
                "NodeReroute" => { node = name.clone(); input = 0; }
                "NodeGroupInput" if self.stack.len() > 1 => { let up = self.stack.pop().expect("checked").1; node = up.into(); input = l.from_socket; }
                "ShaderNodeGroup" => {
                    let Some(g) = n.group.and_then(|g| self.doc.node_groups.get(g)) else { return Err(PropValue::None) };
                    let Some((out, _)) = g.tree.nodes.iter().find(|(_, n)| n.idname == "NodeGroupOutput") else { return Err(PropValue::None) };
                    if self.stack.len() > 32 { return Err(PropValue::None); }
                    self.stack.push((&g.tree, name)); node = out.clone(); input = l.from_socket;
                }
                _ if n.mute => { let k = &n.outputs[l.from_socket].kind; let Some(i) = n.inputs.iter().position(|s| &s.kind == k) else { return Err(PropValue::None) }; node = name.clone(); input = i; }
                _ => return Ok((name, l.from_socket)),
            }
        }
        Err(PropValue::None)
    }
    /// The colour an input gets, looking through colour nodes: the first picture on the way wins, else a constant.
    fn color(&mut self, node: &str, input: usize, out: &mut Simple, depth: u32) -> Option<Found> {
        let depth_mark = self.stack.len();
        let r = match self.source(node, input) {
            Err(v) => (v != PropValue::None).then(|| Found::Color(color(&v))),
            Ok((name, socket)) => {
                let n = &self.tree().nodes[name];
                match n.idname.as_str() {
                    "ShaderNodeTexImage" => match n.props.get("image") {
                        Some(PropValue::Ref(DataRef::Image(i))) if self.doc.images.contains(*i) => { let i = *i; out.clip = n.props.str("extension") == "CLIP"; self.mapping(name, out); Some(Found::Image(i, socket)) }
                        _ => Some(Found::Color([1.0, 0.0, 1.0, 1.0])),
                    },
                    "ShaderNodeRGB" | "ShaderNodeValue" => Some(Found::Color(color(&n.outputs[0].default))),
                    "ShaderNodeValToRGB" => { let c = match n.props.get("color_ramp") { Some(PropValue::Ramp(r)) if !r.stops.is_empty() => { let k = r.stops.len() as f32; let mut s = [0.0; 4]; for x in &r.stops { for (s, c) in s.iter_mut().zip(&x.color) { *s += c / k; } } s } _ => [0.5, 0.5, 0.5, 1.0] }; Some(Found::Color(c)) }
                    _ if depth > 24 => None,
                    _ => {
                        // Constants through an unknown node are only a guess: average those of its colour inputs.
                        let inputs: Vec<usize> = (0..n.inputs.len()).filter(|&i| n.inputs[i].kind == "RGBA").collect();
                        let mut sum = [0.0; 4]; let mut k = 0.0; let mut hit = None;
                        for i in inputs { match self.color(name, i, out, depth + 1) { Some(Found::Image(a, b)) => { hit = Some(Found::Image(a, b)); break; } Some(Found::Color(c)) => { for j in 0..4 { sum[j] += c[j]; } k += 1.0; } None => {} } }
                        hit.or((k > 0.0).then(|| Found::Color(sum.map(|x| x / k))))
                    }
                }
            }
        };
        self.stack.truncate(depth_mark); r
    }
    fn mapping(&mut self, tex: &str, out: &mut Simple) {
        let mark = self.stack.clone();
        let Ok((name, _)) = self.source(tex, 0) else { self.stack = mark; return }; let mut n = &self.tree().nodes[name]; let mut at = name;
        if n.idname == "ShaderNodeMapping" {
            let v = |k: &str| n.input(k).and_then(|s| s.default.as_floats()).map(|f| [f[0] as f32, f[1] as f32, f.get(2).copied().unwrap_or(0.0) as f32]);
            let (loc, rot, sc) = (v("Location").unwrap_or([0.0; 3]), v("Rotation").unwrap_or([0.0; 3]), v("Scale").unwrap_or([1.0; 3]));
            let (s, c) = rot[2].sin_cos();
            out.linear = [c * sc[0], s * sc[0], -s * sc[1], c * sc[1]]; out.offset = Vec2::new(loc[0], loc[1]);
            if n.props.str("vector_type") == "TEXTURE" { let m = xen_core::glam::Mat2::from_cols_array(&out.linear); if m.determinant() != 0.0 { let i = m.inverse(); out.linear = i.to_cols_array(); out.offset = -(i * out.offset); } }
            match self.source(at, 0) { Ok((name, _)) => { at = name; n = &self.tree().nodes[at]; } Err(_) => { self.stack = mark; return; } }
        }
        if n.idname == "ShaderNodeUVMap" { out.uv = n.props.str("uv_map").into(); }
        self.stack = mark;
    }
    fn scalar(&mut self, node: &str, input: usize) -> Option<f32> { let mark = self.stack.len(); let r = match self.source(node, input) { Err(v) => v.as_f64().map(|x| x as f32), Ok((n, _)) => { let n = &self.tree().nodes[n]; (n.idname == "ShaderNodeValue").then(|| n.outputs[0].default.as_f64().unwrap_or(0.0) as f32) } }; self.stack.truncate(mark); r }

    fn shader(&mut self, node: &str, input: usize, out: &mut Simple, depth: u32) -> bool {
        let mark = self.stack.clone();
        let Ok((name, _)) = self.source(node, input) else { self.stack = mark; return false };
        let n = &self.tree().nodes[name]; let ix = |k: &str| n.input_index(k);
        let ok = match n.idname.as_str() {
            "ShaderNodeBsdfPrincipled" => {
                self.base(name, ix("Base Color"), out);
                if let Some(x) = ix("Metallic").and_then(|i| self.scalar(name, i)) { out.metallic = x.clamp(0.0, 1.0); }
                if let Some(x) = ix("Roughness").and_then(|i| self.scalar(name, i)) { out.roughness = x.clamp(0.0, 1.0); }
                match ix("Alpha").map(|i| self.source(name, i).map(|_| ())) { Some(Err(v)) => out.base[3] = v.as_f64().unwrap_or(1.0).clamp(0.0, 1.0) as f32, Some(Ok(())) => { self.stack = mark.clone(); let _ = self.source(node, input); out.image_alpha = out.image.is_some() } None => {} }
                self.emission(name, ix("Emission Color"), ix("Emission Strength"), out); true
            }
            "ShaderNodeEmission" => { out.base = [0.0, 0.0, 0.0, 1.0]; self.emission(name, ix("Color"), ix("Strength"), out); true }
            "ShaderNodeBsdfTransparent" => { out.base[3] = 0.0; true }
            "ShaderNodeMixShader" | "ShaderNodeAddShader" => {
                let (a, b) = if n.idname == "ShaderNodeMixShader" { (1, 2) } else { (0, 1) };
                let f = if n.idname == "ShaderNodeMixShader" { self.scalar(name, 0).unwrap_or(0.5) } else { 0.5 };
                // Show the heavier side; next to pure transparency, show the other with that much alpha.
                let (mut x, mut y) = (Simple::default(), Simple::default());
                if depth > 24 { return false; }
                let (p, q) = (self.shader(name, a, &mut x, depth + 1), self.shader(name, b, &mut y, depth + 1));
                if p && x.base[3] == 0.0 { y.base[3] *= f; *out = y; } else if q && y.base[3] == 0.0 { x.base[3] *= 1.0 - f; *out = x; } else if (f > 0.5 && q) || !p { *out = y; } else { *out = x; }
                p || q
            }
            id => {
                if id.contains("Glossy") || id.contains("Metallic") { out.metallic = 1.0; }
                self.base(name, ix("Color").or(ix("Base Color")), out);
                if let Some(x) = ix("Roughness").and_then(|i| self.scalar(name, i)) { out.roughness = x.clamp(0.0, 1.0); }
                true
            }
        };
        self.stack = mark; ok
    }
    fn base(&mut self, node: &str, input: Option<usize>, out: &mut Simple) {
        let a = out.base[3];
        match input.and_then(|i| self.color(node, i, out, 0)) { Some(Found::Color(c)) => out.base = [c[0], c[1], c[2], a], Some(Found::Image(i, s)) => { out.image = Some(i); out.image_alpha = s == 1; } None => {} }
    }
    fn emission(&mut self, node: &str, col: Option<usize>, strength: Option<usize>, out: &mut Simple) {
        let s = strength.and_then(|i| self.scalar(node, i)).unwrap_or(1.0); if s <= 0.0 { return; }
        let mut m = Simple::default();
        match col.and_then(|i| self.color(node, i, &mut m, 0)) {
            Some(Found::Color(c)) => out.emission = [c[0] * s, c[1] * s, c[2] * s],
            Some(Found::Image(i, _)) => { if out.image.is_none() { out.image = Some(i); (out.uv, out.linear, out.offset, out.clip) = (m.uv, m.linear, m.offset, m.clip); }
        if out.image == Some(i) { out.emission = [s; 3]; out.emission_textured = true; } }
            None => {}
        }
    }
}

pub(crate) fn simplify(doc: &Document, m: &Material) -> Simple {
    let mut s = Simple::default();
    let plain = |s: &mut Simple| { s.base = m.props.floats::<4>("diffuse_color"); s.base[3] = 1.0; s.metallic = m.props.f32("metallic"); s.roughness = m.props.f32("roughness"); };
    if !m.use_nodes { plain(&mut s); return s; }
    let outs = || m.tree.nodes.iter().filter(|(_, n)| n.idname == "ShaderNodeOutputMaterial");
    let Some((out, n)) = outs().find(|(_, n)| n.props.bool("is_active_output") && n.props.str("target") != "EEVEE").or_else(|| outs().next()) else { plain(&mut s); return s };
    let mut w = Walk { doc, stack: vec![(&m.tree, "")] };
    if !w.shader(out, n.input_index("Surface").unwrap_or(0), &mut s, 0) { s.base = [0.0, 0.0, 0.0, 1.0]; }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use xen_core::PropValue as P;
    #[test]
    fn finds_colours_and_pictures() {
        let mut d = Document::new(); let id = d.new_material("m");
        let img = d.images.insert(Image::generated("i", 4, 4, [1.0; 4], false));
        let t = &mut d.materials.get_mut(id).unwrap().tree;
        t.nodes["Principled BSDF"].set_input("Base Color", [0.1f32, 0.2, 0.3, 1.0]).unwrap(); t.nodes["Principled BSDF"].set_input("Metallic", 1.0f32).unwrap();
        let s = simplify(&d, d.materials.get(id).unwrap());
        assert_eq!((s.base, s.metallic, s.image), ([0.1, 0.2, 0.3, 1.0], 1.0, None));
        // Picture -> Hue/Saturation -> Base Color, with a scaled mapping from a named UV map.
        let t = &mut d.materials.get_mut(id).unwrap().tree;
        let (x, h, m, u) = (t.add("ShaderNodeTexImage", None).unwrap(), t.add("ShaderNodeHueSaturation", None).unwrap(), t.add("ShaderNodeMapping", None).unwrap(), t.add("ShaderNodeUVMap", None).unwrap());
        t.nodes[&x].props.set_raw("image", P::Ref(DataRef::Image(img))); t.nodes[&u].props.set("uv_map", "second").unwrap(); t.nodes[&m].set_input("Scale", [2.0f32, 3.0, 1.0]).unwrap();
        t.link_named(&u, "UV", &m, "Vector").unwrap(); t.link_named(&m, "Vector", &x, "Vector").unwrap(); t.link_named(&x, "Color", &h, "Color").unwrap(); t.link_named(&h, "Color", "Principled BSDF", "Base Color").unwrap();
        let s = simplify(&d, d.materials.get(id).unwrap());
        assert_eq!((s.image, s.uv.as_str(), s.linear), (Some(img), "second", [2.0, 0.0, 0.0, 3.0]));
    }
}
