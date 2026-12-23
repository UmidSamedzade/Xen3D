//! glTF materials as the node trees Blender's importer wires.
use super::file::{bad, floats, index, number, resolve_uri, Gltf};
use crate::material::*;
use serde_json::Value;
use std::{collections::HashMap, io::Cursor, path::Path, sync::Arc};
use xen_core::{unique_name, CustomProps, Document, Id, Image, Material, NodeGroup, NodeTree, PropBag, Result, Socket, PropValue};

pub(super) struct Images<'a> { pub gltf: &'a Gltf, pub dir: &'a Path, pub pack: bool, done: HashMap<(usize, bool), Id<Image>>, group: Option<Id<NodeGroup>> }

impl<'a> Images<'a> {
    pub fn new(gltf: &'a Gltf, dir: &'a Path, pack: bool) -> Self { Self { gltf, dir, pack, done: HashMap::new(), group: None } }

    fn image(&mut self, doc: &mut Document, i: usize, data: bool) -> Result<Id<Image>> {
        if let Some(&id) = self.done.get(&(i, data)) { return Ok(id); }
        // One datablock a source image: an image used both as colour and data stays colour.
        if let Some(&id) = self.done.get(&(i, !data)) {
            if !data && let Some(img) = doc.images.get_mut(id) { img.colorspace = "sRGB".into(); }
            return Ok(id);
        }
        let v = &self.gltf.json["images"][i];
        if v.is_null() { return Err(bad(format!("image {i} does not exist"))); }
        let uri = v["uri"].as_str();
        let bytes = match (uri, index(&v["bufferView"])) {
            (Some(u), _) => resolve_uri(u, self.dir)?,
            (None, Some(view)) => self.gltf.view(view)?.0.to_vec(),
            _ => return Err(bad(format!("image {i} has neither uri nor bufferView"))),
        };
        let external = uri.filter(|u| !u.starts_with("data:")).map(|u| self.dir.join(super::file::decode_uri(u)));
        let name = v["name"].as_str().filter(|s| !s.is_empty()).map(String::from)
            .or_else(|| external.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| format!("Image_{i}"));
        let name = unique_name(&name, |s| doc.images.iter().any(|x| x.1.name == s));
        let size = ::image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).unwrap_or((0, 0));
        let id = doc.images.insert(Image {
            name, filepath: external.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), source: "FILE".into(), width: size.0, height: size.1,
            colorspace: if data { "Non-Color" } else { "sRGB" }.into(), alpha_mode: "CHANNEL_PACKED".into(), file_channels: 4, pixels: None,
            packed: (self.pack || external.is_none()).then(|| Arc::new(bytes)), props: PropBag::new("types/Image"), custom: CustomProps::new(),
        });
        self.done.insert((i, data), id);
        Ok(id)
    }

    /// The group Blender uses to keep glTF-only values such as occlusion.
    fn output_group(&mut self, doc: &mut Document) -> Result<Id<NodeGroup>> {
        if let Some(g) = self.group { return Ok(g); }
        const NAME: &str = "glTF Material Output";
        if let Some(g) = doc.node_groups.iter().find(|g| g.1.name == NAME).map(|g| g.0) { self.group = Some(g); return Ok(g); }
        let mut tree = NodeTree::default();
        let out = node(&mut tree, "NodeGroupOutput", [0.0, 0.0])?;
        set_prop(&mut tree, &out, "is_active_output", true);
        node(&mut tree, "NodeGroupInput", [-200.0, 0.0])?;
        let inputs = ["Occlusion", "Thickness", "Dispersion", "Iridescence Factor", "Iridescence Thickness Minimum"].iter().enumerate()
            .map(|(k, n)| Socket { name: n.to_string(), identifier: format!("Socket_{k}"), kind: "VALUE".into(), default: PropValue::Float(if k == 4 { 100.0 } else { 0.0 }), hide_value: false }).collect();
        let g = doc.node_groups.insert(NodeGroup { anim: Default::default(), name: NAME.into(), kind: "ShaderNodeTree".into(), tree, inputs, outputs: vec![], custom: CustomProps::new() });
        self.group = Some(g);
        Ok(g)
    }
}

struct Builder<'a, 'b> { doc: &'a mut Document, images: &'a mut Images<'b>, t: NodeTree, uv_names: &'a [String] }

/// An output socket in the tree being built.
type Out = (String, &'static str);

impl Builder<'_, '_> {
    fn link(&mut self, from: &Out, to: &str, socket: &str) -> Result<()> { self.t.link_named(&from.0, from.1, to, socket) }
    fn labelled(&mut self, idname: &str, label: &str, at: [f32; 2]) -> Result<String> {
        let n = node(&mut self.t, idname, at)?;
        if let Some(x) = self.t.nodes.get_mut(&n) { x.label = label.into(); }
        Ok(n)
    }
    fn uv_name(&self, set: usize) -> String { self.uv_names.get(set).cloned().unwrap_or_else(|| if set == 0 { "UVMap".into() } else { format!("UVMap.{set:03}") }) }

    /// The image node for a textureInfo, with its UV, transform and wrap nodes.
    fn texture(&mut self, info: &Value, label: &str, data: bool, at: [f32; 2]) -> Result<String> {
        let gltf = self.images.gltf;
        let t = index(&info["index"]).ok_or_else(|| bad("a texture reference without an index"))?;
        let tex = &gltf.json["textures"][t];
        let source = index(&tex["source"]).ok_or_else(|| bad(format!("texture {t} has no source image (extension image formats are not supported)")))?;
        let image = self.images.image(self.doc, source, data)?;
        let n = self.labelled("ShaderNodeTexImage", label, at)?;
        set_prop(&mut self.t, &n, "image", image_value(image));
        let null = Value::Null;
        let sampler = index(&tex["sampler"]).map_or(&null, |i| &gltf.json["samplers"][i]);
        if sampler["magFilter"].as_u64() == Some(9728) { set_prop(&mut self.t, &n, "interpolation", "Closest"); }
        let (s, t_wrap) = (sampler["wrapS"].as_u64().unwrap_or(10497), sampler["wrapT"].as_u64().unwrap_or(10497));
        let mixed = s != t_wrap;
        set_prop(&mut self.t, &n, "extension", match (s, t_wrap) { (10497, 10497) => "REPEAT", (33648, 33648) => "MIRROR", _ => "EXTEND" });
        let transform = &info["extensions"]["KHR_texture_transform"];
        let set = index(&transform["texCoord"]).or_else(|| index(&info["texCoord"])).unwrap_or(0);
        let mut head: Option<(String, &'static str)> = None;
        if set != 0 || !transform.is_null() || mixed {
            let uv = node(&mut self.t, "ShaderNodeUVMap", [at[0] - 900.0, at[1] - 70.0])?;
            let name = self.uv_name(set);
            set_prop(&mut self.t, &uv, "uv_map", name);
            head = Some((uv, "UV"));
        }
        if !transform.is_null() && let Some(from) = head.clone() {
            let [ox, oy] = floats(&transform["offset"], [0.0, 0.0]);
            let [sx, sy] = floats(&transform["scale"], [1.0, 1.0]);
            let r = number(&transform["rotation"], 0.0);
            let map = node(&mut self.t, "ShaderNodeMapping", [at[0] - 660.0, at[1] + 30.0])?;
            // Same transform expressed for UVs whose V runs upwards.
            set_input(&mut self.t, &map, "Location", [ox + sy * r.sin(), 1.0 - oy - sy * r.cos(), 0.0])?;
            set_input(&mut self.t, &map, "Rotation", [0.0, 0.0, r])?;
            set_input(&mut self.t, &map, "Scale", [sx, sy, 1.0])?;
            self.link(&from, &map, "Vector")?;
            head = Some((map, "Vector"));
        }
        if mixed && let Some(from) = head.clone() {
            // Image textures have one wrap mode, so differing axes are computed.
            let sep = node(&mut self.t, "ShaderNodeSeparateXYZ", [at[0] - 640.0, at[1] - 100.0])?;
            self.link(&from, &sep, "Vector")?;
            let com = node(&mut self.t, "ShaderNodeCombineXYZ", [at[0] - 240.0, at[1] - 100.0])?;
            for (axis, wrap, y) in [("X", s, 30.0), ("Y", t_wrap, -170.0)] {
                let from: Out = (sep.clone(), if axis == "X" { "X" } else { "Y" });
                let out: Out = match wrap {
                    33071 => from,
                    _ => {
                        let m = node(&mut self.t, "ShaderNodeMath", [at[0] - 440.0, at[1] + y])?;
                        if wrap == 33648 {
                            set_prop(&mut self.t, &m, "operation", "PINGPONG");
                            set_value(&mut self.t, &m, 1, 1.0);
                        } else {
                            set_prop(&mut self.t, &m, "operation", "WRAP");
                            set_value(&mut self.t, &m, 1, 0.0);
                            set_value(&mut self.t, &m, 2, 1.0);
                        }
                        self.link(&from, &m, "Value")?;
                        (m, "Value")
                    }
                };
                self.link(&out, &com, axis)?;
            }
            head = Some((com, "Vector"));
        }
        if let Some(from) = head { self.link(&from, &n, "Vector")?; }
        Ok(n)
    }

    /// Math MULTIPLY of an output by a factor, or the output itself when the factor is 1.
    fn scaled(&mut self, from: Out, factor: f32, label: &str, at: [f32; 2]) -> Result<Out> {
        if factor == 1.0 { return Ok(from); }
        let m = self.labelled("ShaderNodeMath", label, at)?;
        set_prop(&mut self.t, &m, "operation", "MULTIPLY");
        set_value(&mut self.t, &m, 1, factor);
        self.link(&from, &m, "Value")?;
        Ok((m, "Value"))
    }

    fn mix(&mut self, label: &str, blend: &str, a: Option<&Out>, b: Option<&Out>, values: ([f32; 4], [f32; 4]), factor: f32, at: [f32; 2]) -> Result<Out> {
        let m = self.labelled("ShaderNodeMix", label, at)?;
        set_prop(&mut self.t, &m, "data_type", "RGBA");
        set_prop(&mut self.t, &m, "blend_type", blend);
        set_prop(&mut self.t, &m, "clamp_factor", true);
        set_input(&mut self.t, &m, "Factor_Float", factor)?;
        set_input(&mut self.t, &m, "A_Color", values.0)?;
        set_input(&mut self.t, &m, "B_Color", values.1)?;
        if let Some(a) = a { self.link(a, &m, "A_Color")?; }
        if let Some(b) = b { self.link(b, &m, "B_Color")?; }
        Ok((m, "Result_Color"))
    }
}

/// Sets the k-th input of a Math node.
fn set_value(t: &mut NodeTree, node: &str, k: usize, v: f32) {
    if let Some(s) = t.nodes.get_mut(node).and_then(|n| n.inputs.get_mut(k)) { s.default = PropValue::Float(v as f64); }
}

/// Builds material `i`. `vertex_colors`: the primitives using it carry COLOR_0.
pub(super) fn build(doc: &mut Document, images: &mut Images, i: Option<usize>, vertex_colors: bool, uv_names: &[String]) -> Result<Id<Material>> {
    let null = Value::Null;
    let gltf = images.gltf;
    let m = i.map_or(&null, |i| &gltf.json["materials"][i]);
    if i.is_some() && m.is_null() { return Err(bad(format!("material {} does not exist", i.unwrap_or(0)))); }
    let name = match i { Some(i) => m["name"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("Material_{i}")), None => "Material".into() };
    let id = doc.new_material(&name);
    let mut b = Builder { doc, images, t: NodeTree::default(), uv_names };
    let bsdf = node(&mut b.t, "ShaderNodeBsdfPrincipled", [10.0, 300.0])?;
    let out = node(&mut b.t, "ShaderNodeOutputMaterial", [300.0, 300.0])?;
    set_prop(&mut b.t, &out, "is_active_output", true);
    let pbr = &m["pbrMetallicRoughness"];
    let ext = &m["extensions"];
    let mode = m["alphaMode"].as_str().unwrap_or("OPAQUE");
    let color = if vertex_colors { Some(node(&mut b.t, "ShaderNodeVertexColor", [-850.0, 890.0])?) } else { None };

    // Base colour: texture x vertex colour x factor.
    let factor: [f32; 4] = floats(&pbr["baseColorFactor"], [1.0; 4]);
    let base = if pbr["baseColorTexture"].is_null() { None } else { Some(b.texture(&pbr["baseColorTexture"], "BASE COLOR", false, [-800.0, 1130.0])?) };
    let grey = [0.5, 0.5, 0.5, 1.0];
    let mut value: Option<Out> = base.clone().map(|n| (n, "Color"));
    if let Some(vc) = &color {
        let vc: Out = (vc.clone(), "Color");
        value = Some(match value { Some(v) => b.mix("Mix Vertex Color", "MULTIPLY", Some(&v), Some(&vc), (grey, grey), 1.0, [-500.0, 1130.0])?, None => vc });
    }
    let rgb = [factor[0], factor[1], factor[2], 1.0];
    match value {
        Some(v) if rgb == [1.0; 4] => b.link(&v, &bsdf, "Base Color")?,
        Some(v) => { let r = b.mix("Color Factor", "MULTIPLY", Some(&v), None, (grey, rgb), 1.0, [-270.0, 1130.0])?; b.link(&r, &bsdf, "Base Color")?; }
        None => set_input(&mut b.t, &bsdf, "Base Color", rgb)?,
    }

    // Alpha, unless opaque.
    if mode != "OPAQUE" {
        let mut alpha: Option<Out> = base.clone().map(|n| (n, "Alpha"));
        if let Some(vc) = &color {
            let vc: Out = (vc.clone(), "Alpha");
            alpha = Some(match alpha {
                Some(a) => {
                    let n = b.labelled("ShaderNodeMath", "Mix Vertex Alpha", [-500.0, 900.0])?;
                    set_prop(&mut b.t, &n, "operation", "MULTIPLY");
                    b.link(&a, &n, "Value")?;
                    b.t.link_named(&vc.0, vc.1, &n, "Value_001")?;
                    (n, "Value")
                }
                None => vc,
            });
        }
        let alpha = match alpha { Some(a) => Some(b.scaled(a, factor[3], "Alpha Factor", [-300.0, 900.0])?), None => None };
        if mode == "MASK" {
            let cutoff = number(&m["alphaCutoff"], 0.5);
            match alpha {
                Some(a) => {
                    let less = node(&mut b.t, "ShaderNodeMath", [-500.0, -20.0])?;
                    set_prop(&mut b.t, &less, "operation", "LESS_THAN");
                    b.link(&a, &less, "Value")?;
                    set_value(&mut b.t, &less, 1, cutoff);
                    let sub = node(&mut b.t, "ShaderNodeMath", [-300.0, -20.0])?;
                    set_prop(&mut b.t, &sub, "operation", "SUBTRACT");
                    set_value(&mut b.t, &sub, 0, 1.0);
                    b.t.link_named(&less, "Value", &sub, "Value_001")?;
                    b.t.link_named(&sub, "Value", &bsdf, "Alpha")?;
                }
                None => set_input(&mut b.t, &bsdf, "Alpha", if factor[3] < cutoff { 0.0 } else { 1.0 })?,
            }
        } else {
            match alpha { Some(a) => b.link(&a, &bsdf, "Alpha")?, None => set_input(&mut b.t, &bsdf, "Alpha", factor[3])? }
        }
    }

    // Metallic (blue) and roughness (green).
    let (metal, rough) = (number(&pbr["metallicFactor"], 1.0), number(&pbr["roughnessFactor"], 1.0));
    if pbr["metallicRoughnessTexture"].is_null() {
        set_input(&mut b.t, &bsdf, "Metallic", metal)?;
        set_input(&mut b.t, &bsdf, "Roughness", rough)?;
    } else {
        let tex = b.texture(&pbr["metallicRoughnessTexture"], "METALLIC ROUGHNESS", true, [-800.0, 600.0])?;
        let sep = node(&mut b.t, "ShaderNodeSeparateColor", [-500.0, 595.0])?;
        b.t.link_named(&tex, "Color", &sep, "Color")?;
        let v = b.scaled((sep.clone(), "Blue"), metal, "Metallic Factor", [-300.0, 670.0])?;
        b.link(&v, &bsdf, "Metallic")?;
        let v = b.scaled((sep, "Green"), rough, "Roughness Factor", [-300.0, 470.0])?;
        b.link(&v, &bsdf, "Roughness")?;
    }

    // Transmission.
    let tr = &ext["KHR_materials_transmission"];
    if !tr.is_null() {
        let f = number(&tr["transmissionFactor"], 0.0);
        if tr["transmissionTexture"].is_null() || f == 0.0 {
            set_input(&mut b.t, &bsdf, "Transmission Weight", f)?;
        } else {
            let tex = b.texture(&tr["transmissionTexture"], "TRANSMISSION", true, [-800.0, 400.0])?;
            let sep = node(&mut b.t, "ShaderNodeSeparateColor", [-500.0, 365.0])?;
            b.t.link_named(&tex, "Color", &sep, "Color")?;
            let v = b.scaled((sep, "Red"), f, "Transmission Factor", [-300.0, 440.0])?;
            b.link(&v, &bsdf, "Transmission Weight")?;
        }
    }
    if let Some(ior) = ext["KHR_materials_ior"]["ior"].as_f64() { set_input(&mut b.t, &bsdf, "IOR", ior as f32)?; }

    // Coat, sheen, specular and anisotropy.
    let cc = &ext["KHR_materials_clearcoat"];
    for (key, factor, map, channel) in [("Coat Weight", "clearcoatFactor", "clearcoatTexture", "Red"), ("Coat Roughness", "clearcoatRoughnessFactor", "clearcoatRoughnessTexture", "Green")] {
        if cc.is_null() { break; }
        let f = number(&cc[factor], 0.0);
        if cc[map].is_null() || f == 0.0 { set_input(&mut b.t, &bsdf, key, f)?; continue; }
        let tex = b.texture(&cc[map], "CLEARCOAT", true, [-800.0, 0.0])?;
        let sep = node(&mut b.t, "ShaderNodeSeparateColor", [-500.0, 0.0])?;
        b.t.link_named(&tex, "Color", &sep, "Color")?;
        let v = b.scaled((sep, channel), f, "Coat Factor", [-300.0, 0.0])?;
        b.link(&v, &bsdf, key)?;
    }
    let sheen = &ext["KHR_materials_sheen"];
    if !sheen.is_null() {
        let c: [f32; 3] = floats(&sheen["sheenColorFactor"], [0.0; 3]); let top = c[0].max(c[1]).max(c[2]);
        if top > 0.0 { set_input(&mut b.t, &bsdf, "Sheen Weight", top)?; set_input(&mut b.t, &bsdf, "Sheen Tint", [c[0] / top, c[1] / top, c[2] / top, 1.0])?; set_input(&mut b.t, &bsdf, "Sheen Roughness", number(&sheen["sheenRoughnessFactor"], 0.0))?; }
    }
    let sp = &ext["KHR_materials_specular"];
    if !sp.is_null() {
        let c: [f32; 3] = floats(&sp["specularColorFactor"], [1.0; 3]); let top = c[0].max(c[1]).max(c[2]).max(1.0);
        set_input(&mut b.t, &bsdf, "Specular IOR Level", number(&sp["specularFactor"], 1.0) * 0.5 * top)?; set_input(&mut b.t, &bsdf, "Specular Tint", [c[0] / top, c[1] / top, c[2] / top, 1.0])?;
    }
    let an = &ext["KHR_materials_anisotropy"];
    if !an.is_null() { set_input(&mut b.t, &bsdf, "Anisotropic", number(&an["anisotropyStrength"], 0.0))?; set_input(&mut b.t, &bsdf, "Anisotropic Rotation", number(&an["anisotropyRotation"], 0.0) / std::f32::consts::TAU)?; }

    // Normal map.
    let nt = &m["normalTexture"];
    if !nt.is_null() {
        let tex = b.texture(nt, "NORMAL MAP", true, [-640.0, 190.0])?;
        let nm = node(&mut b.t, "ShaderNodeNormalMap", [-300.0, 170.0])?;
        set_input(&mut b.t, &nm, "Strength", number(&nt["scale"], 1.0))?;
        let set = index(&nt["extensions"]["KHR_texture_transform"]["texCoord"]).or_else(|| index(&nt["texCoord"])).unwrap_or(0);
        let uv = b.uv_name(set);
        set_prop(&mut b.t, &nm, "uv_map", uv);
        b.t.link_named(&tex, "Color", &nm, "Color")?;
        b.t.link_named(&nm, "Normal", &bsdf, "Normal")?;
    }

    // Emission.
    let ef: [f32; 3] = floats(&m["emissiveFactor"], [0.0; 3]);
    let strength = number(&ext["KHR_materials_emissive_strength"]["emissiveStrength"], 1.0);
    if ef != [0.0; 3] {
        let ef4 = [ef[0], ef[1], ef[2], 1.0];
        if m["emissiveTexture"].is_null() {
            set_input(&mut b.t, &bsdf, "Emission Color", ef4)?;
        } else {
            let tex = b.texture(&m["emissiveTexture"], "EMISSIVE", false, [-640.0, -250.0])?;
            let v: Out = (tex, "Color");
            let v = if ef == [1.0; 3] { v } else { b.mix("Emissive Factor", "MULTIPLY", Some(&v), None, (grey, ef4), 1.0, [-300.0, -250.0])? };
            b.link(&v, &bsdf, "Emission Color")?;
        }
        set_input(&mut b.t, &bsdf, "Emission Strength", strength)?;
    }

    // Occlusion goes to the glTF group, where the exporter finds it again.
    let oc = &m["occlusionTexture"];
    if !oc.is_null() {
        let group = b.images.output_group(b.doc)?;
        let g = node(&mut b.t, "ShaderNodeGroup", [40.0, -370.0])?;
        if let (Some(n), Some(def)) = (b.t.nodes.get_mut(&g), b.doc.node_groups.get(group)) { n.group = Some(group); n.inputs = def.inputs.clone(); }
        let tex = b.texture(oc, "OCCLUSION", true, [-800.0, -710.0])?;
        let sep = node(&mut b.t, "ShaderNodeSeparateColor", [-500.0, -785.0])?;
        b.t.link_named(&tex, "Color", &sep, "Color")?;
        let strength = number(&oc["strength"], 1.0);
        let v: Out = (sep, "Red");
        let v = if strength == 1.0 { v } else { b.mix("Occlusion Strength", "MIX", None, Some(&v), ([1.0; 4], grey), strength, [-300.0, -710.0])? };
        b.link(&v, &g, "Socket_0")?;
    }

    b.t.link_named(&bsdf, "BSDF", &out, "Surface")?;
    let tree = b.t;
    if let Some(mat) = doc.materials.get_mut(id) {
        mat.tree = tree;
        mat.props.set_raw("surface_render_method", if mode == "BLEND" { "BLENDED" } else { "DITHERED" });
        mat.props.set_raw("use_backface_culling", !m["doubleSided"].as_bool().unwrap_or(false));
        if m["extras"].is_object() { super::import::extras(&mut mat.custom, &m["extras"]); }
    }
    Ok(id)
}
