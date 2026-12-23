//! A Principled material as exchange formats describe one: numbers, and pictures for some of them.
use xen_core::*;

/// A picture on one channel: `channel` 0 colour, 1 alpha, 2.. red, green, blue.
#[derive(Clone, Debug, PartialEq)]
pub struct Tex { pub image: Id<Image>, pub channel: usize, /// The Image Texture node.
    pub node: String, pub uv: Option<String>, /// Translation, rotation (radians), scale of the texture coordinates, and the Mapping node.
    pub map: Option<([f32; 2], f32, [f32; 2], String)>, pub repeat: bool, pub extension: String }
#[derive(Clone, Debug)]
pub struct Input { pub value: [f32; 4], pub tex: Option<Tex> }
#[derive(Clone, Debug)]
pub struct Look { pub node: String, pub color: Input, pub metallic: Input, pub roughness: Input, pub ior: Input, pub alpha: Input, pub normal: Option<Tex>, pub normal_strength: f32, pub coat: Input, pub coat_roughness: Input, pub specular: Input, pub emission: Input, pub emission_strength: f32, pub transmission: Input }

fn from(t: &NodeTree, node: &str, input: &str) -> Option<(String, usize)> { let i = t.nodes.get(node)?.input_index(input)?; let l = t.source(node, i)?; Some((l.from_node.clone(), l.from_socket)) }
fn floats(n: &Node, k: &str) -> [f32; 4] { match n.input(k).map(|s| &s.default) { Some(PropValue::Floats(v)) => [0, 1, 2, 3].map(|i| v.get(i).copied().unwrap_or(1.0) as f32), Some(v) => [v.as_f64().unwrap_or(1.0) as f32; 4], None => [1.0; 4] } }
fn tex(t: &NodeTree, node: &str, out: usize, depth: u32) -> Option<Tex> {
    let n = t.nodes.get(node).filter(|n| depth < 16 && !n.mute)?;
    if n.idname == "ShaderNodeTexImage" {
        let PropValue::Ref(DataRef::Image(image)) = *n.props.values.get("image")? else { return None }; let extension = match n.props.str("extension") { "" => "REPEAT", e => e }.to_string(); let mut x = Tex { image, channel: out, node: node.into(), uv: None, map: None, repeat: extension == "REPEAT", extension };
        let mut at = from(t, node, "Vector"); let mut left = 8;
        while let Some((s, _)) = at && left > 0 {
            left -= 1; let m = &t.nodes[&s];
            match m.idname.as_str() {
                "ShaderNodeMapping" => { if x.map.is_none() { let f = |k: &str| floats(m, k); let (l, r, c) = (f("Location"), f("Rotation"), f("Scale")); x.map = Some(([l[0], l[1]], r[2], [c[0], c[1]], s.clone())); } at = from(t, &s, "Vector"); }
                "ShaderNodeUVMap" => { x.uv = Some(m.props.str("uv_map").to_string()).filter(|u| !u.is_empty()); at = None; } "ShaderNodeAttribute" => { x.uv = Some(m.props.str("attribute_name").to_string()).filter(|u| !u.is_empty()); at = None; } "NodeReroute" => at = from(t, &s, "Input").or_else(|| t.source(&s, 0).map(|l| (l.from_node.clone(), l.from_socket))), _ => at = None,
            }
        }
        return Some(x);
    }
    if matches!(n.idname.as_str(), "ShaderNodeSeparateColor" | "ShaderNodeSeparateXYZ") { let l = t.source(node, 0)?; return tex(t, &l.from_node, l.from_socket, depth + 1).map(|x| Tex { channel: 2 + out, ..x }); }
    (0..n.inputs.len()).filter_map(|i| t.source(node, i)).find_map(|l| tex(t, &l.from_node, l.from_socket, depth + 1))
}
impl Look {
    /// Of the first Principled BSDF that reaches the output; None: the material has none.
    pub fn of(m: &Material) -> Option<Self> {
        let t = &m.tree; let out = t.nodes.iter().filter(|n| n.1.idname == "ShaderNodeOutputMaterial").max_by_key(|n| n.1.props.bool("is_active_output")).map(|n| n.0.clone());
        let mut seen = std::collections::HashSet::new(); let mut stack: Vec<String> = out.iter().filter_map(|o| from(t, o, "Surface")).map(|s| s.0).collect(); let mut node = None;
        while let Some(n) = stack.pop() { if !seen.insert(n.clone()) { continue; } let Some(x) = t.nodes.get(&n) else { continue }; if x.idname == "ShaderNodeBsdfPrincipled" { node = Some(n); break; } for i in (0..x.inputs.len()).rev() { if let Some(l) = t.source(&n, i) { stack.push(l.from_node.clone()); } } }
        let node = node?; let n = &t.nodes[&node]; let input = |k: &str| Input { value: floats(n, k), tex: from(t, &node, k).and_then(|(s, o)| tex(t, &s, o, 0)) };
        let nm = from(t, &node, "Normal"); let strength = nm.as_ref().and_then(|x| t.nodes.get(&x.0)).filter(|x| x.idname == "ShaderNodeNormalMap").map_or(1.0, |x| floats(x, "Strength")[0]);
        Some(Self { color: input("Base Color"), metallic: input("Metallic"), roughness: input("Roughness"), ior: input("IOR"), alpha: input("Alpha"), normal: nm.filter(|x| t.nodes.get(&x.0).is_some_and(|x| x.idname == "ShaderNodeNormalMap")).and_then(|(s, o)| tex(t, &s, o, 0)), normal_strength: strength, coat: input("Coat Weight"), coat_roughness: input("Coat Roughness"), specular: input("Specular IOR Level"), emission: input("Emission Color"), emission_strength: floats(n, "Emission Strength")[0], transmission: input("Transmission Weight"), node })
    }
    /// The viewport colours of a material without nodes.
    pub fn plain(m: &Material) -> Self {
        let i = |x: f32| Input { value: [x; 4], tex: None }; let c: [f32; 4] = m.props.floats("diffuse_color");
        Self { node: "Principled BSDF".into(), color: Input { value: c, tex: None }, metallic: i(m.props.f32("metallic")), roughness: i(m.props.f32("roughness")), ior: i(1.5), alpha: i(1.0), normal: None, normal_strength: 1.0, coat: i(0.0), coat_roughness: i(0.03), specular: i(0.5), emission: i(0.0), emission_strength: 0.0, transmission: i(0.0) }
    }
}
/// A picture as a file: its bytes as they are when it came from one, else a PNG (EXR for float pictures).
pub fn image_file(doc: &Document, id: Id<Image>) -> Result<(String, Vec<u8>)> {
    let i = doc.images.get(id).ok_or_else(|| XenError::not_found("image"))?; let stem = |s: &str| std::path::Path::new(&s.replace('\\', "/")).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(); let mut name = stem(&i.filepath); if name.is_empty() { name = i.name.clone(); }
    if let Some(p) = &i.packed { return Ok((with_ending(name, p), p.to_vec())); } if i.source == "FILE" && !i.filepath.is_empty() { let p = doc.abspath(&i.filepath); if let Ok(b) = std::fs::read(&p) { return Ok((name, b)); } }
    let float = matches!(i.pixels, Some(Pixels::F32(_))); if i.pixels.is_none() { return Err(XenError::not_found(format!("the file of image '{}'", i.name))); }
    let b = xen_io::image::encode(i, if float { "OPEN_EXR" } else { "PNG" }, &Default::default())?; Ok((with_ending(name, &b), b))
}
fn with_ending(name: String, d: &[u8]) -> String {
    let e: &[&str] = if d.starts_with(b"\x89PNG") { &["png"] } else if d.starts_with(&[0xFF, 0xD8]) { &["jpg", "jpeg"] } else if d.starts_with(&[0x76, 0x2F, 0x31, 1]) { &["exr"] } else if d.starts_with(b"#?") { &["hdr"] } else { return name }; let low = name.to_lowercase();
    if e.iter().any(|x| low.ends_with(&format!(".{x}"))) { name } else { format!("{name}.{}", e[0]) }
}
