//! glTF 2.0 and GLB export.
use crate::util;
use serde_json::{json, Map, Value};
use std::{collections::{HashMap, HashSet}, path::Path};
use xen_anim::Evaluator;
use xen_core::{AttrData, DataRef, Document, Domain, EvalScene, Id, Image, Mat3, Mat4, Material, Mesh, Node, NodeTree, Object, ObjectData, PropBag, PropValue, Quat, Result, Vec2, Vec3, XenError};

/// Fields as Blender's `export_scene.gltf` operator.
#[derive(Clone, Debug)]
pub struct GltfExport {
    /// GLB or GLTF_SEPARATE; empty: from the extension.
    pub export_format: String,
    pub export_yup: bool,
    /// Export the evaluated mesh (modifiers applied). False: the mesh as stored.
    pub export_apply: bool,
    pub export_texcoords: bool, pub export_normals: bool, pub export_tangents: bool,
    /// EXPORT, PLACEHOLDER or NONE.
    pub export_materials: String,
    pub export_all_vertex_colors: bool,
    pub export_skins: bool, pub export_def_bones: bool, pub export_all_influences: bool, pub export_influence_nb: u32,
    pub export_morph: bool, pub export_morph_normal: bool, pub export_animations: bool,
    pub export_lights: bool, pub export_cameras: bool, pub export_extras: bool,
    /// AUTO (keep PNG and JPEG), JPEG, or NONE.
    pub export_image_format: String,
    pub export_jpeg_quality: u8,
    /// Empties whose children all show one mesh become EXT_mesh_gpu_instancing nodes.
    pub export_gpu_instances: bool,
}
impl Default for GltfExport {
    fn default() -> Self { Self { export_gpu_instances: false, export_format: String::new(), export_yup: true, export_apply: false, export_texcoords: true, export_normals: true, export_tangents: false, export_materials: "EXPORT".into(), export_all_vertex_colors: true, export_skins: true, export_def_bones: false, export_all_influences: false, export_influence_nb: 4, export_morph: true, export_morph_normal: true, export_animations: true, export_lights: false, export_cameras: false, export_extras: false, export_image_format: "AUTO".into(), export_jpeg_quality: 75 } }
}
impl GltfExport {
    /// From "operators/export_scene.gltf" properties.
    pub fn from_props(p: &PropBag) -> Result<Self> {
        if p.bool("export_draco_mesh_compression_enable") { return Err(XenError::unsupported("Draco mesh compression")); }
        Ok(Self { export_gpu_instances: p.bool("export_gpu_instances"), export_format: p.str("export_format").into(), export_yup: p.bool("export_yup"), export_apply: p.bool("export_apply"), export_texcoords: p.bool("export_texcoords"), export_normals: p.bool("export_normals"), export_tangents: p.bool("export_tangents"), export_materials: p.str("export_materials").into(), export_all_vertex_colors: p.bool("export_all_vertex_colors"), export_skins: p.bool("export_skins"), export_def_bones: p.bool("export_def_bones"), export_all_influences: p.bool("export_all_influences"), export_influence_nb: p.i32("export_influence_nb").max(1) as u32, export_morph: p.bool("export_morph"), export_morph_normal: p.bool("export_morph_normal"), export_animations: p.bool("export_animations"), export_lights: p.bool("export_lights"), export_cameras: p.bool("export_cameras"), export_extras: p.bool("export_extras"), export_image_format: p.str("export_image_format").into(), export_jpeg_quality: p.i32("export_jpeg_quality").clamp(1, 100) as u8 })
    }
}

#[derive(Default)]
struct Out { bin: Vec<u8>, views: Vec<Value>, accessors: Vec<Value>, nodes: Vec<Map<String, Value>>, meshes: Vec<Value>, materials: Vec<Value>, textures: Vec<Value>, images: Vec<Value>, samplers: Vec<Value>, skins: Vec<Value>, cameras: Vec<Value>, lights: Vec<Value>, animations: Vec<Value>, used: HashSet<&'static str> }

impl Out {
    fn view(&mut self, data: &[u8], target: Option<u32>) -> usize {
        while self.bin.len() % 4 != 0 { self.bin.push(0); }
        let mut v = json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": data.len()});
        if let Some(t) = target { v["target"] = t.into(); }
        self.bin.extend_from_slice(data);
        self.views.push(v);
        self.views.len() - 1
    }
    fn accessor(&mut self, data: &[u8], component: u32, count: usize, kind: &str, target: Option<u32>) -> usize {
        let view = self.view(data, target);
        self.accessors.push(json!({"bufferView": view, "componentType": component, "count": count, "type": kind}));
        self.accessors.len() - 1
    }
    fn floats<const N: usize>(&mut self, v: &[[f32; N]], target: Option<u32>, minmax: bool) -> usize {
        let kind = match N { 1 => "SCALAR", 2 => "VEC2", 3 => "VEC3", 4 => "VEC4", _ => "MAT4" };
        let a = self.accessor(bytemuck::cast_slice(v.as_flattened()), 5126, v.len(), kind, target);
        if minmax && !v.is_empty() {
            let (mut lo, mut hi) = (v[0], v[0]);
            for x in v { for k in 0..N { lo[k] = lo[k].min(x[k]); hi[k] = hi[k].max(x[k]); } }
            self.accessors[a]["min"] = json!(lo.to_vec());
            self.accessors[a]["max"] = json!(hi.to_vec());
        }
        a
    }
}

/// Blender space to file space.
fn basis(yup: bool) -> Mat4 { if yup { Mat4::from_cols_array(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) } else { Mat4::IDENTITY } }

fn set_transform(node: &mut Map<String, Value>, m: Mat4) {
    if m.determinant().abs() < 1e-20 { node.insert("matrix".into(), json!(m.to_cols_array().to_vec())); return; }
    let (s, r, t) = m.to_scale_rotation_translation();
    if t.length_squared() > 1e-14 { node.insert("translation".into(), json!(t.to_array())); }
    if r.w.abs() < 1.0 - 1e-7 { node.insert("rotation".into(), json!(r.normalize().to_array())); }
    if (s - Vec3::ONE).length_squared() > 1e-12 { node.insert("scale".into(), json!(s.to_array())); }
}

// ---- materials -------------------------------------------------------------------------------------------------------

struct Source<'a> { node: &'a str, output: usize }
fn source<'a>(t: &'a NodeTree, node: &str, input: &str) -> Option<Source<'a>> {
    let i = t.nodes.get(node)?.input_index(input)?;
    let l = t.source(node, i)?;
    Some(Source { node: &l.from_node, output: l.from_socket })
}
fn op(n: &Node) -> &str { n.props.get("operation").and_then(|v| v.as_str()).unwrap_or("ADD") }

/// What feeds a socket, reduced to glTF's terms: a constant factor and at most one image channel.
#[derive(Clone)]
struct Input { factor: [f32; 4], image: Option<(Id<Image>, usize)>, tex_node: Option<String> }

/// Walks back from a linked output through multiplications, mixes and channel splits.
fn trace(t: &NodeTree, s: Source, depth: u32) -> Input {
    let mut out = Input { factor: [1.0; 4], image: None, tex_node: None };
    let Some(n) = t.nodes.get(s.node) else { return out };
    if depth > 16 { return out; }
    let constant = |key: &str| -> [f32; 4] {
        match n.input(key).map(|s| &s.default) { Some(PropValue::Floats(v)) => [0, 1, 2, 3].map(|k| v.get(k).copied().unwrap_or(1.0) as f32), Some(v) => [v.as_f64().unwrap_or(1.0) as f32; 4], None => [1.0; 4] }
    };
    match n.idname.as_str() {
        "ShaderNodeTexImage" => {
            if let Some(PropValue::Ref(DataRef::Image(i))) = n.props.values.get("image") { out.image = Some((*i, s.output)); out.tex_node = Some(s.node.to_string()); }
        }
        "ShaderNodeSeparateColor" | "ShaderNodeSeparateXYZ" => {
            if let Some(src) = t.source(s.node, 0) {
                out = trace(t, Source { node: &src.from_node, output: src.from_socket }, depth + 1);
                if let Some(i) = &mut out.image { i.1 = 2 + s.output; }
            }
        }
        "ShaderNodeMath" | "ShaderNodeMix" => {
            let (a, b) = if n.idname == "ShaderNodeMath" { ("Value", "Value_001") } else { ("A_Color", "B_Color") };
            for key in [a, b] {
                let other = match source(t, s.node, key) {
                    Some(src) => trace(t, src, depth + 1),
                    None => Input { factor: constant(key), image: None, tex_node: None },
                };
                // Vertex colours are exported as COLOR_0, which glTF multiplies in.
                for k in 0..4 { out.factor[k] *= other.factor[k]; }
                if out.image.is_none() { out.image = other.image; out.tex_node = other.tex_node; }
            }
        }
        "ShaderNodeVertexColor" => {}
        "ShaderNodeValue" | "ShaderNodeRGB" => {
            if let Some(o) = n.outputs.first() { if let Some(v) = o.default.as_floats() { for (a, b) in out.factor.iter_mut().zip(v) { *a = *b as f32; } } else if let Some(v) = o.default.as_f64() { out.factor = [v as f32; 4]; } }
        }
        _ => {
            // Any other adapter (gamma, clamp, ramp ...): follow its first linked input.
            if let Some(src) = (0..n.inputs.len()).find_map(|i| t.source(s.node, i)) { out = trace(t, Source { node: &src.from_node, output: src.from_socket }, depth + 1); }
        }
    }
    out
}

/// Emission that only the camera sees: its colour, and the opacity where there is one.
fn unlit(t: &NodeTree, s: &Source) -> Option<(Input, Option<f32>)> {
    let kind = |n: &str| t.nodes.get(n).map_or("", |n| n.idname.as_str()); if kind(s.node) != "ShaderNodeMixShader" || kind(source(t, s.node, "Fac")?.node) != "ShaderNodeLightPath" || kind(source(t, s.node, "Shader")?.node) != "ShaderNodeBsdfTransparent" { return None; }
    let mut e = source(t, s.node, "Shader_001")?; let mut alpha = None; if kind(e.node) == "ShaderNodeMixShader" { alpha = Some(if source(t, e.node, "Fac").is_some() { 1.0 } else { t.nodes[e.node].input("Fac")?.default.as_f64()? as f32 }); e = source(t, e.node, "Shader_001")?; } if kind(e.node) != "ShaderNodeEmission" { return None; }
    Some((match source(t, e.node, "Color") { Some(c) => trace(t, c, 0), None => { let c = t.nodes[e.node].input("Color")?.default.as_floats()?; Input { factor: [0, 1, 2, 3].map(|k| c.get(k).copied().unwrap_or(1.0) as f32), image: None, tex_node: None } } }, alpha))
}

struct Materials<'a> { doc: &'a Document, opt: &'a GltfExport, images: HashMap<(Id<Image>, Option<(Id<Image>, usize, usize)>), usize>, textures: HashMap<(usize, usize), usize>, done: HashMap<Id<Material>, usize> }

impl Materials<'_> {
    fn loaded(&self, id: Id<Image>) -> Result<Image> {
        let img = self.doc.images.get(id).ok_or_else(|| XenError::not_found("texture image"))?;
        if img.pixels.is_some() { return Ok(img.clone()); }
        let mut l = match &img.packed { Some(b) => crate::image::load_bytes(&img.name, b)?, None => crate::image::load(self.doc.abspath(&img.filepath))? };
        l.colorspace = img.colorspace.clone();
        Ok(l)
    }

    fn push_image(&mut self, out: &mut Out, name: &str, bytes: Vec<u8>, mime: &str) -> usize {
        let view = out.view(&bytes, None);
        out.images.push(json!({"bufferView": view, "mimeType": mime, "name": name}));
        out.images.len() - 1
    }

    /// The glTF image for a datablock, keeping PNG and JPEG bytes as they are.
    fn image(&mut self, out: &mut Out, id: Id<Image>) -> Result<usize> {
        if let Some(&i) = self.images.get(&(id, None)) { return Ok(i); }
        let img = self.doc.images.get(id).ok_or_else(|| XenError::not_found("texture image"))?;
        let original = match (&img.packed, &img.pixels) {
            (Some(b), _) => Some(b.to_vec()),
            (None, None) if !img.filepath.is_empty() => Some(util::read(&self.doc.abspath(&img.filepath))?),
            _ => None,
        };
        let jpeg = self.opt.export_image_format == "JPEG";
        let (bytes, mime) = match original {
            Some(b) if b.starts_with(b"\x89PNG") && !jpeg => (b, "image/png"),
            Some(b) if b.starts_with(&[0xff, 0xd8]) => (b, "image/jpeg"),
            _ => {
                let loaded = self.loaded(id)?;
                let format = if jpeg { "JPEG" } else { "PNG" };
                (crate::image::encode(&loaded, format, &crate::image::SaveOptions { quality: self.opt.export_jpeg_quality, color_mode: if jpeg { "RGB".into() } else { "RGBA".into() }, ..Default::default() })?, if jpeg { "image/jpeg" } else { "image/png" })
            }
        };
        let name = Path::new(&img.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| img.name.clone());
        let i = self.push_image(out, &name, bytes, mime);
        self.images.insert((id, None), i);
        Ok(i)
    }

    /// Roughness in green and metallic in blue, assembled when the sources are not already laid out so.
    fn metallic_roughness(&mut self, out: &mut Out, rough: Option<(Id<Image>, usize)>, metal: Option<(Id<Image>, usize)>) -> Result<Option<usize>> {
        // Channel codes: 0 colour (use red), 1 alpha, 2 red, 3 green, 4 blue.
        let channel = |c: usize| match c { 1 => 3, 3 => 1, 4 => 2, _ => 0 };
        match (rough, metal) {
            (None, None) => Ok(None),
            (Some((r, 3)), Some((m, 4))) if r == m => Ok(Some(self.image(out, r)?)),
            (Some((r, 3)), None) => Ok(Some(self.image(out, r)?)),
            (None, Some((m, 4))) => Ok(Some(self.image(out, m)?)),
            _ => {
                let load = |s: &Self, x: Option<(Id<Image>, usize)>| x.map(|(i, c)| s.loaded(i).map(|img| (img, channel(c)))).transpose();
                let (r, m) = (load(self, rough)?, load(self, metal)?);
                let Some((first, _)) = r.as_ref().or(m.as_ref()) else { return Ok(None) };
                let (w, h) = (first.width, first.height);
                if [&r, &m].iter().any(|x| x.as_ref().is_some_and(|x| (x.0.width, x.0.height) != (w, h))) { return Err(XenError::unsupported("metallic and roughness textures of different sizes in one glTF material")); }
                let mut packed = Image::generated("metallicRoughness", w, h, [1.0, 1.0, 1.0, 1.0], false);
                packed.colorspace = "Non-Color".into();
                let mut px = vec![255u8; w as usize * h as usize * 4];
                for y in 0..h { for x in 0..w {
                    let at = (y as usize * w as usize + x as usize) * 4;
                    if let Some((i, c)) = &r { px[at + 1] = (i.pixel(x, y)[*c].clamp(0.0, 1.0) * 255.0 + 0.5) as u8; }
                    if let Some((i, c)) = &m { px[at + 2] = (i.pixel(x, y)[*c].clamp(0.0, 1.0) * 255.0 + 0.5) as u8; }
                } }
                packed.pixels = Some(xen_core::Pixels::U8(std::sync::Arc::new(px)));
                let bytes = crate::image::encode(&packed, "PNG", &crate::image::SaveOptions { color_mode: "RGB".into(), ..Default::default() })?;
                Ok(Some(self.push_image(out, "metallicRoughness", bytes, "image/png")))
            }
        }
    }

    /// A textureInfo for an image as sampled by `node`, with its wrap, filter, UV set and transform.
    fn texture(&mut self, out: &mut Out, t: &NodeTree, node: &str, source_image: usize, uv_maps: &[String]) -> Value {
        let n = &t.nodes[node];
        let prop = |k: &str| n.props.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let wrap = match prop("extension") { "MIRROR" => 33648, "EXTEND" | "CLIP" => 33071, _ => 10497 };
        let filter = if prop("interpolation") == "Closest" { (9728, 9984) } else { (9729, 9987) };
        let sampler = json!({"magFilter": filter.0, "minFilter": filter.1, "wrapS": wrap, "wrapT": wrap});
        let sampler = out.samplers.iter().position(|s| *s == sampler).unwrap_or_else(|| { out.samplers.push(sampler); out.samplers.len() - 1 });
        let texture = *self.textures.entry((source_image, sampler)).or_insert_with(|| { out.textures.push(json!({"source": source_image, "sampler": sampler})); out.textures.len() - 1 });
        let mut info = json!({"index": texture});
        let mut link = source(t, node, "Vector");
        let mut transform = None;
        if let Some(s) = &link && let Some(m) = t.nodes.get(s.node) && m.idname == "ShaderNodeMapping" {
            let get = |k: &str| m.input(k).and_then(|x| x.default.as_floats()).map(|v| [v[0] as f32, v[1] as f32, v[2] as f32]).unwrap_or([0.0; 3]);
            let (l, r, sc) = (get("Location"), get("Rotation")[2], get("Scale"));
            // The inverse of the importer's conversion between V up and V down.
            transform = Some(json!({"offset": [l[0] - sc[1] * r.sin(), 1.0 - l[1] - sc[1] * r.cos()], "rotation": r, "scale": [sc[0], sc[1]]}));
            link = source(t, s.node, "Vector");
        }
        if let Some(s) = link && let Some(u) = t.nodes.get(s.node) && u.idname == "ShaderNodeUVMap" {
            let name = u.props.get("uv_map").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(set) = uv_maps.iter().position(|x| x == name) && set > 0 { info["texCoord"] = set.into(); }
        }
        if let Some(tr) = transform {
            out.used.insert("KHR_texture_transform");
            info["extensions"] = json!({"KHR_texture_transform": tr});
        }
        info
    }

    /// The glTF image with one channel of a datablock where glTF looks for it (0 to 3); the image itself when it is there already.
    fn channel(&mut self, out: &mut Out, (id, from): (Id<Image>, usize), to: usize) -> Result<usize> {
        let from = match from { 1 => 3, 0 | 2 => 0, 3 => 1, _ => 2 }; if from == to { return self.image(out, id); }
        let key = (id, Some((id, from + 4, to))); if let Some(i) = self.images.get(&key) { return Ok(*i); }
        let s = self.loaded(id)?; let mut px = vec![255u8; s.width as usize * s.height as usize * 4]; for (i, p) in px.chunks_exact_mut(4).enumerate() { p[to] = (s.pixel(i as u32 % s.width, i as u32 / s.width)[from].clamp(0.0, 1.0) * 255.0 + 0.5) as u8; }
        let mut im = Image::generated("channel", s.width, s.height, [1.0; 4], false); im.pixels = Some(xen_core::Pixels::U8(std::sync::Arc::new(px))); let bytes = crate::image::encode(&im, "PNG", &crate::image::SaveOptions { color_mode: "RGBA".into(), ..Default::default() })?; let i = self.push_image(out, &format!("{}_{}", s.name, ["r", "g", "b", "a"][to]), bytes, "image/png"); self.images.insert(key, i); Ok(i)
    }
    /// The extensions that say what the core material cannot.
    fn extensions(&mut self, out: &mut Out, t: &NodeTree, name: &str, output: Option<&str>, input: &dyn Fn(&str) -> Input, uv_maps: &[String]) -> Result<Map<String, Value>> {
        let unit = |v: f32| v.clamp(0.0, 1.0); let mut ext = Map::new(); let on = |i: &Input| i.image.is_some() || i.factor[0] > 0.0;
        macro_rules! tex { ($v:expr, $key:expr, $i:expr, $to:expr) => { if let (Some(img), Some(n)) = ($i.image, &$i.tex_node) { let i = match $to { Some(c) => self.channel(out, img, c)?, None => self.image(out, img.0)? }; $v[$key] = self.texture(out, t, n, i, uv_maps); } } }
        let coat = input("Coat Weight");
        if on(&coat) {
            let rough = input("Coat Roughness"); let mut v = json!({"clearcoatFactor": unit(coat.factor[0]), "clearcoatRoughnessFactor": unit(rough.factor[0])}); tex!(v, "clearcoatTexture", coat, Some(0)); tex!(v, "clearcoatRoughnessTexture", rough, Some(1));
            if let Some(s) = source(t, name, "Coat Normal") && let Some(nm) = t.nodes.get(s.node) && nm.idname == "ShaderNodeNormalMap" && let Some(c) = source(t, s.node, "Color") { let x = trace(t, c, 0); tex!(v, "clearcoatNormalTexture", x, None::<usize>); let k = nm.input("Strength").and_then(|x| x.default.as_f64()).unwrap_or(1.0); if k != 1.0 && x.image.is_some() { v["clearcoatNormalTexture"]["scale"] = k.into(); } }
            out.used.insert("KHR_materials_clearcoat"); ext.insert("KHR_materials_clearcoat".into(), v);
        }
        let sheen = input("Sheen Weight");
        if on(&sheen) {
            let (c, r) = (input("Sheen Tint"), input("Sheen Roughness")); let k = sheen.factor[0]; let mut v = json!({"sheenColorFactor": [unit(c.factor[0] * k), unit(c.factor[1] * k), unit(c.factor[2] * k)], "sheenRoughnessFactor": unit(r.factor[0])}); tex!(v, "sheenColorTexture", c, None::<usize>); tex!(v, "sheenRoughnessTexture", r, Some(3));
            out.used.insert("KHR_materials_sheen"); ext.insert("KHR_materials_sheen".into(), v);
        }
        let (level, tint) = (input("Specular IOR Level"), input("Specular Tint")); let white = tint.image.is_none() && tint.factor[..3].iter().all(|c| (c - 1.0).abs() < 1e-6);
        if level.image.is_some() || (level.factor[0] - 0.5).abs() > 1e-6 || !white {
            // A level over a half is more than full reflection, which only the colour may say.
            let f = level.factor[0] * 2.0; let over = f.max(1.0); let mut v = json!({}); if level.image.is_some() || f < 1.0 { v["specularFactor"] = unit(f).into(); } if !white || over > 1.0 { v["specularColorFactor"] = json!([tint.factor[0] * over, tint.factor[1] * over, tint.factor[2] * over]); } tex!(v, "specularTexture", level, Some(3)); tex!(v, "specularColorTexture", tint, None::<usize>);
            out.used.insert("KHR_materials_specular"); ext.insert("KHR_materials_specular".into(), v);
        }
        let an = input("Anisotropic");
        if on(&an) {
            let tau = std::f32::consts::TAU; let mut turn = input("Anisotropic Rotation").factor[0] * tau; let mut v = json!({"anisotropyStrength": unit(an.factor[0])});
            // The nodes the importer makes for a texture of directions: (atan2(y, x) + turn) / tau.
            if let Some(d) = source(t, name, "Anisotropic Rotation") && let Some(a) = source(t, d.node, "Value") && let Some(q) = t.nodes.get(a.node) && op(q) == "ADD" && let Some(at) = source(t, a.node, "Value") && t.nodes.get(at.node).is_some_and(|n| op(n) == "ARCTAN2") { turn = q.inputs.get(1).and_then(|i| i.default.as_f64()).unwrap_or(0.0) as f32; if let Some(s) = source(t, at.node, "Value") && let Some(split) = source(t, s.node, "Vector") && let Some(p) = source(t, split.node, "Vector") { let x = trace(t, p, 0); tex!(v, "anisotropyTexture", x, None::<usize>); v["anisotropyStrength"] = unit(source(t, name, "Anisotropic").and_then(|k| t.nodes.get(k.node)).and_then(|k| k.inputs.get(1)).and_then(|i| i.default.as_f64()).unwrap_or(1.0) as f32).into(); } }
            v["anisotropyRotation"] = turn.into(); out.used.insert("KHR_materials_anisotropy"); ext.insert("KHR_materials_anisotropy".into(), v);
        }
        // What only the "glTF Material Output" group holds.
        let held = |k: &str| -> Option<Input> { let (g, n) = t.nodes.iter().find(|n| n.1.idname == "ShaderNodeGroup" && n.1.group.and_then(|x| self.doc.node_groups.get(x)).is_some_and(|x| x.name.starts_with("glTF Material Output")))?; let i = n.inputs.iter().position(|i| i.name == k)?; Some(match t.source(g, i) { Some(l) => trace(t, Source { node: &l.from_node, output: l.from_socket }, 0), None => Input { factor: [n.inputs[i].default.as_f64().unwrap_or(0.0) as f32; 4], image: None, tex_node: None } }) };
        let (thick, disp, irid, thin) = (held("Thickness"), held("Dispersion"), held("Iridescence Factor"), held("Iridescence Thickness Minimum"));
        if let Some(s) = thick.filter(on) {
            let mut v = json!({"thicknessFactor": s.factor[0]}); tex!(v, "thicknessTexture", s, Some(1));
            if let Some(a) = output.and_then(|o| source(t, o, "Volume")).and_then(|s| t.nodes.get(s.node)).filter(|n| n.idname == "ShaderNodeVolumeAbsorption") { if let Some(c) = a.input("Color").and_then(|c| c.default.as_floats()).filter(|c| c.len() >= 3) { v["attenuationColor"] = json!([c[0], c[1], c[2]]); } let d = a.input("Density").and_then(|d| d.default.as_f64()).unwrap_or(0.0); if d > 0.0 { v["attenuationDistance"] = (1.0 / d).into(); } }
            out.used.insert("KHR_materials_volume"); ext.insert("KHR_materials_volume".into(), v);
        }
        if let Some(d) = disp.filter(on) { out.used.insert("KHR_materials_dispersion"); ext.insert("KHR_materials_dispersion".into(), json!({"dispersion": d.factor[0]})); }
        let film = input("Thin Film Thickness");
        if on(&film) {
            let f = irid.filter(on); let mut v = json!({"iridescenceFactor": f.as_ref().map_or(1.0, |f| unit(f.factor[0])), "iridescenceIor": input("Thin Film IOR").factor[0]}); if let Some(f) = f { tex!(v, "iridescenceTexture", f, Some(0)); } let range = source(t, name, "Thin Film Thickness").and_then(|s| t.nodes.get(s.node)).filter(|n| n.idname == "ShaderNodeMapRange"); let num = |k: &str| range.and_then(|r| r.input(k)).and_then(|i| i.default.as_f64()).map(|v| v as f32);
            let lo = num("To Min").or(thin.map(|t| t.factor[0])).unwrap_or(100.0); let hi = num("To Max").unwrap_or(film.factor[0]); if (lo - 100.0).abs() > 1e-4 { v["iridescenceThicknessMinimum"] = lo.into(); } if (hi - 400.0).abs() > 1e-3 { v["iridescenceThicknessMaximum"] = hi.into(); } tex!(v, "iridescenceThicknessTexture", film, Some(1));
            out.used.insert("KHR_materials_iridescence"); ext.insert("KHR_materials_iridescence".into(), v);
        }
        Ok(ext)
    }

    fn material(&mut self, out: &mut Out, id: Id<Material>, uv_maps: &[String]) -> Result<usize> {
        if let Some(&i) = self.done.get(&id) { return Ok(i); }
        let m = self.doc.materials.get(id).ok_or_else(|| XenError::not_found("material"))?;
        let mut j = json!({"name": m.name});
        if !m.props.bool("use_backface_culling") { j["doubleSided"] = true.into(); }
        if self.opt.export_extras && !m.custom.is_empty() { j["extras"] = extras(&m.custom); }
        let t = &m.tree;
        let output = t.nodes.iter().find(|n| n.1.idname == "ShaderNodeOutputMaterial").map(|n| n.0.clone());
        let surface = output.as_ref().and_then(|o| source(t, o, "Surface")).filter(|_| m.use_nodes);
        if let Some((color, alpha)) = surface.as_ref().filter(|_| self.opt.export_materials == "EXPORT").and_then(|s| unlit(t, s)) {
            let index = out.materials.len(); let (c, a) = (color.factor, alpha.unwrap_or(1.0)); let u = |v: f32| v.clamp(0.0, 1.0); let mut pbr = json!({"baseColorFactor": [u(c[0]), u(c[1]), u(c[2]), u(a)], "metallicFactor": 0, "roughnessFactor": 0.9});
            if let (Some((img, _)), Some(tex)) = (color.image, color.tex_node) { let i = self.image(out, img)?; pbr["baseColorTexture"] = self.texture(out, t, &tex, i, uv_maps); }
            if alpha.is_some() { j["alphaMode"] = "BLEND".into(); }
            j["pbrMetallicRoughness"] = pbr; j["extensions"] = json!({"KHR_materials_unlit": {}}); out.used.insert("KHR_materials_unlit"); out.materials.push(j); self.done.insert(id, index); return Ok(index);
        }
        let bsdf = surface.and_then(|s| t.nodes.get(s.node).filter(|n| n.idname == "ShaderNodeBsdfPrincipled").map(|n| (s.node.to_string(), n)));
        let index = out.materials.len();
        let Some((name, node)) = bsdf.filter(|_| self.opt.export_materials == "EXPORT") else {
            if self.opt.export_materials == "EXPORT" {
                // No Principled BSDF: the viewport values are what there is to say.
                let c: [f32; 4] = m.props.floats("diffuse_color");
                j["pbrMetallicRoughness"] = json!({"baseColorFactor": c, "metallicFactor": m.props.f32("metallic"), "roughnessFactor": m.props.f32("roughness")});
            }
            out.materials.push(j);
            self.done.insert(id, index);
            return Ok(index);
        };
        let input = |key: &str| -> Input {
            match source(t, &name, key) {
                Some(s) => trace(t, s, 0),
                None => {
                    let factor = match node.input(key).map(|s| &s.default) { Some(PropValue::Floats(v)) => [0, 1, 2, 3].map(|k| v.get(k).copied().unwrap_or(1.0) as f32), Some(v) => [v.as_f64().unwrap_or(0.0) as f32; 4], None => [0.0; 4] };
                    Input { factor, image: None, tex_node: None }
                }
            }
        };
        let unit = |v: f32| v.clamp(0.0, 1.0);
        let base = input("Base Color");
        let mut alpha = input("Alpha");
        // Alpha clip: (1 - (a < cutoff)).
        let mut cutoff = None;
        if let Some(s) = source(t, &name, "Alpha") && let Some(sub) = t.nodes.get(s.node) && sub.idname == "ShaderNodeMath" && matches!(op(sub), "SUBTRACT" | "GREATER_THAN") {
            if op(sub) == "GREATER_THAN" {
                cutoff = sub.inputs.get(1).and_then(|x| x.default.as_f64()).map(|v| v as f32);
                alpha = source(t, s.node, "Value").map_or(Input { factor: [1.0; 4], image: None, tex_node: None }, |x| trace(t, x, 0));
            } else if let Some(l) = source(t, s.node, "Value_001") && let Some(less) = t.nodes.get(l.node) && op(less) == "LESS_THAN" {
                cutoff = less.inputs.get(1).and_then(|x| x.default.as_f64()).map(|v| v as f32);
                alpha = source(t, l.node, "Value").map_or(Input { factor: [1.0; 4], image: None, tex_node: None }, |x| trace(t, x, 0));
            }
        }
        if let Some(c) = cutoff { j["alphaMode"] = "MASK".into(); j["alphaCutoff"] = c.into(); }
        else if alpha.image.is_some() || alpha.factor[0] < 1.0 || m.props.str("surface_render_method") == "BLENDED" { j["alphaMode"] = "BLEND".into(); }
        let mut pbr = json!({});
        pbr["baseColorFactor"] = json!([unit(base.factor[0]), unit(base.factor[1]), unit(base.factor[2]), unit(alpha.factor[0])]);
        let tex_alpha = alpha.image.map(|i| i.0);
        match (&base.image, &base.tex_node) {
            (Some((img, _)), Some(tex)) => {
                if tex_alpha.is_some_and(|a| a != *img) { return Err(XenError::unsupported(format!("material '{}': base colour and alpha from two different images", m.name))); }
                let i = self.image(out, *img)?;
                pbr["baseColorTexture"] = self.texture(out, t, tex, i, uv_maps);
            }
            _ => if let (Some((img, _)), Some(tex)) = (&alpha.image, &alpha.tex_node) {
                let i = self.image(out, *img)?;
                pbr["baseColorTexture"] = self.texture(out, t, tex, i, uv_maps);
            }
        }
        let (metal, rough) = (input("Metallic"), input("Roughness"));
        pbr["metallicFactor"] = unit(metal.factor[0]).into();
        pbr["roughnessFactor"] = unit(rough.factor[0]).into();
        if let Some(i) = self.metallic_roughness(out, rough.image, metal.image)? && let Some(tex) = rough.tex_node.as_ref().or(metal.tex_node.as_ref()) {
            pbr["metallicRoughnessTexture"] = self.texture(out, t, tex, i, uv_maps);
        }
        j["pbrMetallicRoughness"] = pbr;
        if let Some(s) = source(t, &name, "Normal") && let Some(nm) = t.nodes.get(s.node) && nm.idname == "ShaderNodeNormalMap" {
            if let Some(c) = source(t, s.node, "Color") {
                let x = trace(t, c, 0);
                if let (Some((img, _)), Some(tex)) = (x.image, x.tex_node) {
                    let i = self.image(out, img)?;
                    let mut info = self.texture(out, t, &tex, i, uv_maps);
                    let strength = nm.input("Strength").and_then(|x| x.default.as_f64()).unwrap_or(1.0);
                    if strength != 1.0 { info["scale"] = strength.into(); }
                    j["normalTexture"] = info;
                }
            }
        }
        // Occlusion through the "glTF Material Output" group.
        for (gname, g) in &t.nodes {
            if g.idname != "ShaderNodeGroup" || !g.group.and_then(|x| self.doc.node_groups.get(x)).is_some_and(|x| x.name.starts_with("glTF Material Output")) { continue; }
            let Some(l) = t.source(gname, 0) else { continue };
            let mut strength = 1.0;
            let mut from = Source { node: &l.from_node, output: l.from_socket };
            if let Some(mix) = t.nodes.get(from.node) && mix.idname == "ShaderNodeMix" {
                strength = mix.input("Factor_Float").and_then(|x| x.default.as_f64()).unwrap_or(1.0);
                if let Some(b) = source(t, from.node, "B_Color") { from = b; }
            }
            let x = trace(t, from, 0);
            if let (Some((img, _)), Some(tex)) = (x.image, x.tex_node) {
                let i = self.image(out, img)?;
                let mut info = self.texture(out, t, &tex, i, uv_maps);
                if strength != 1.0 { info["strength"] = strength.into(); }
                j["occlusionTexture"] = info;
            }
        }
        let mut ext = self.extensions(out, t, &name, output.as_deref(), &input, uv_maps)?;
        let emission = input("Emission Color");
        let strength = if source(t, &name, "Emission Strength").is_some() { 1.0 } else { input("Emission Strength").factor[0] };
        // Keep the colour and the strength apart, as they were authored.
        let mut e = [emission.factor[0], emission.factor[1], emission.factor[2]];
        let mut strength = strength.max(0.0);
        let top = e[0].max(e[1]).max(e[2]);
        if top > 1.0 { e = e.map(|x| x / top); strength *= top; }
        if top > 0.0 && strength > 0.0 {
            if strength > 1.0 {
                out.used.insert("KHR_materials_emissive_strength");
                ext.insert("KHR_materials_emissive_strength".into(), json!({"emissiveStrength": strength}));
            } else {
                e = e.map(|x| x * strength);
            }
            j["emissiveFactor"] = json!(e);
            if let (Some((img, _)), Some(tex)) = (emission.image, emission.tex_node) {
                let i = self.image(out, img)?;
                j["emissiveTexture"] = self.texture(out, t, &tex, i, uv_maps);
            }
        }
        let tr = input("Transmission Weight");
        if tr.image.is_some() || tr.factor[0] > 0.0 {
            out.used.insert("KHR_materials_transmission");
            let mut v = json!({"transmissionFactor": unit(tr.factor[0])});
            if let (Some((img, _)), Some(tex)) = (tr.image, tr.tex_node) {
                let i = self.image(out, img)?;
                v["transmissionTexture"] = self.texture(out, t, &tex, i, uv_maps);
            }
            ext.insert("KHR_materials_transmission".into(), v);
        }
        let ior = input("IOR").factor[0];
        if (ior - 1.5).abs() > 1e-6 {
            out.used.insert("KHR_materials_ior");
            ext.insert("KHR_materials_ior".into(), json!({"ior": ior}));
        }
        if !ext.is_empty() { j["extensions"] = ext.into(); }
        out.materials.push(j);
        self.done.insert(id, index);
        Ok(index)
    }
}

fn extras(c: &xen_core::CustomProps) -> Value {
    Value::Object(c.iter().filter_map(|(k, v)| {
        let v = match v {
            PropValue::Bool(b) => json!(b), PropValue::Int(i) => json!(i), PropValue::Float(f) => json!(f), PropValue::Str(s) => json!(s),
            PropValue::Floats(a) => json!(a), PropValue::Strs(a) => json!(a), _ => return None,
        };
        Some((k.clone(), v))
    }).collect())
}

// ---- geometry --------------------------------------------------------------------------------------------------------

struct Skinning { /// Vertex group index to joint number.
    joint: Vec<Option<u16>>, neutral: u16 }

struct Primitives { list: Vec<Value>, used_neutral: bool }

/// One primitive a material slot; a vertex is repeated wherever any of its corner values differ.
fn primitives(out: &mut Out, mats: &mut Materials, mesh: &Mesh, slots: &[Option<Id<Material>>], xf: Mat4, skin: Option<&Skinning>, opt: &GltfExport) -> Result<Primitives> {
    let linear = Mat3::from_mat4(xf);
    let normal_matrix = if linear.determinant().abs() > 1e-30 { linear.inverse().transpose() } else { linear };
    let mirrored = linear.determinant() < 0.0;
    let normals = mesh.corner_normals();
    let uv_maps: Vec<&[Vec2]> = if opt.export_texcoords { mesh.uv_maps.iter().filter_map(|n| mesh.uv(n)).collect() } else { vec![] };
    // Active colour attribute first.
    let mut color_names: Vec<&String> = mesh.attributes.iter().filter(|(_, a)| matches!(a.data, AttrData::Color(_) | AttrData::ByteColor(_)) && matches!(a.domain, Domain::Point | Domain::Corner)).map(|x| x.0).collect();
    color_names.sort_by_key(|n| Some(n.as_str()) != mesh.active_color.as_deref());
    if !opt.export_all_vertex_colors { color_names.truncate(1); }
    let color = |name: &str, v: usize, c: usize| -> [f32; 4] {
        let a = &mesh.attributes[name];
        let i = if a.domain == Domain::Point { v } else { c };
        match &a.data { AttrData::Color(x) => x[i], AttrData::ByteColor(x) => { let l = |k: u8| crate::image::srgb_to_linear(k as f32 / 255.0); [l(x[i][0]), l(x[i][1]), l(x[i][2]), x[i][3] as f32 / 255.0] } _ => [1.0; 4] }
    };
    let tangents = if opt.export_tangents && !uv_maps.is_empty() { Some(xen_mesh::tangent::mikktspace(mesh, &mesh.uv_maps[mesh.active_render_uv.min(mesh.uv_maps.len() - 1)])?) } else { None };
    let morphs: Vec<&xen_core::ShapeKey> = if opt.export_morph { mesh.shape_keys.iter().flat_map(|k| k.keys.iter().skip(1)).collect() } else { vec![] };
    // Normals of each morph target, for their offsets.
    let morph_normals: Vec<Vec<Vec3>> = if opt.export_morph_normal && opt.export_normals {
        morphs.iter().map(|k| { let mut m = mesh.clone(); m.positions = k.positions.clone(); m.attributes.shift_remove("custom_normal"); m.corner_normals() }).collect()
    } else { vec![] };
    let plain_normals = if morph_normals.is_empty() { vec![] } else { let mut m = mesh.clone(); m.attributes.shift_remove("custom_normal"); m.corner_normals() };

    let influences = if opt.export_all_influences { usize::MAX } else { opt.export_influence_nb as usize };
    let mut used_neutral = false;
    let vertex_joints: Vec<Vec<(u16, f32)>> = match skin {
        Some(s) => (0..mesh.verts_len()).map(|v| {
            let mut w: Vec<(u16, f32)> = mesh.weights.get(v).into_iter().flatten().filter_map(|&(g, w)| Some((s.joint.get(g as usize).copied().flatten()?, w))).filter(|x| x.1 > 0.0).collect();
            w.sort_by(|a, b| b.1.total_cmp(&a.1));
            w.truncate(influences);
            let total: f32 = w.iter().map(|x| x.1).sum();
            if total > 0.0 { for x in &mut w { x.1 /= total; } } else { used_neutral = true; w = vec![(s.neutral, 1.0)]; }
            w
        }).collect(),
        None => vec![],
    };
    let joint_sets = vertex_joints.iter().map(Vec::len).max().unwrap_or(0).div_ceil(4);

    let tris = mesh.loop_tris();
    let mut list = vec![];
    let slot_count = slots.len().max(1);
    for slot in 0..slot_count {
        let mut ids: HashMap<Vec<u32>, u32> = HashMap::new();
        let mut order: Vec<(usize, usize)> = vec![]; // (vertex, corner)
        let mut indices: Vec<u32> = vec![];
        for t in &tris {
            if mesh.material_index(t.face as usize).min(slot_count - 1) != slot { continue; }
            let mut corners = t.corners.map(|c| c as usize);
            if mirrored { corners.swap(1, 2); }
            for c in corners {
                let v = mesh.corner_vert[c] as usize;
                let mut key = vec![v as u32];
                if opt.export_normals { key.extend(normals[c].to_array().map(f32::to_bits)); }
                for u in &uv_maps { key.extend([u[c].x.to_bits(), u[c].y.to_bits()]); }
                for n in &color_names { key.extend(color(n, v, c).map(f32::to_bits)); }
                if let Some(t) = &tangents { key.extend(t[c].map(f32::to_bits)); }
                let next = order.len() as u32;
                let id = *ids.entry(key).or_insert(next);
                if id == next { order.push((v, c)); }
                indices.push(id);
            }
        }
        if indices.is_empty() { continue; }
        const ARRAY: Option<u32> = Some(34962);
        let mut attributes = Map::new();
        let positions: Vec<[f32; 3]> = order.iter().map(|&(v, _)| xf.transform_point3(mesh.positions[v]).to_array()).collect();
        attributes.insert("POSITION".into(), out.floats(&positions, ARRAY, true).into());
        let unit = |n: Vec3| (normal_matrix * n).normalize_or(Vec3::Z) * if mirrored { -1.0 } else { 1.0 };
        if opt.export_normals {
            let n: Vec<[f32; 3]> = order.iter().map(|&(_, c)| unit(normals[c]).to_array()).collect();
            attributes.insert("NORMAL".into(), out.floats(&n, ARRAY, false).into());
        }
        if let Some(t) = &tangents {
            let v: Vec<[f32; 4]> = order.iter().map(|&(_, c)| { let x = (linear * Vec3::new(t[c][0], t[c][1], t[c][2])).normalize_or(Vec3::X); [x.x, x.y, x.z, t[c][3] * if mirrored { -1.0 } else { 1.0 }] }).collect();
            attributes.insert("TANGENT".into(), out.floats(&v, ARRAY, false).into());
        }
        for (k, u) in uv_maps.iter().enumerate() {
            let v: Vec<[f32; 2]> = order.iter().map(|&(_, c)| [u[c].x, 1.0 - u[c].y]).collect();
            attributes.insert(format!("TEXCOORD_{k}"), out.floats(&v, ARRAY, false).into());
        }
        for (k, n) in color_names.iter().enumerate() {
            let v: Vec<[f32; 4]> = order.iter().map(|&(v, c)| color(n, v, c)).collect();
            attributes.insert(format!("COLOR_{k}"), out.floats(&v, ARRAY, false).into());
        }
        if skin.is_some() {
            for set in 0..joint_sets {
                let pick = |v: usize, k: usize| vertex_joints[v].get(set * 4 + k).copied().unwrap_or((0, 0.0));
                let j: Vec<[u16; 4]> = order.iter().map(|&(v, _)| [0, 1, 2, 3].map(|k| pick(v, k).0)).collect();
                let w: Vec<[f32; 4]> = order.iter().map(|&(v, _)| [0, 1, 2, 3].map(|k| pick(v, k).1)).collect();
                attributes.insert(format!("JOINTS_{set}"), out.accessor(bytemuck::cast_slice(j.as_flattened()), 5123, j.len(), "VEC4", ARRAY).into());
                attributes.insert(format!("WEIGHTS_{set}"), out.floats(&w, ARRAY, false).into());
            }
        }
        let small = order.len() <= u16::MAX as usize;
        let accessor = if small { let v: Vec<u16> = indices.iter().map(|&i| i as u16).collect(); out.accessor(bytemuck::cast_slice(&v), 5123, v.len(), "SCALAR", Some(34963)) }
            else { out.accessor(bytemuck::cast_slice(&indices), 5125, indices.len(), "SCALAR", Some(34963)) };
        let mut p = json!({"attributes": attributes, "indices": accessor, "mode": 4});
        if !morphs.is_empty() {
            let targets: Vec<Value> = morphs.iter().enumerate().map(|(k, key)| {
                let d: Vec<[f32; 3]> = order.iter().map(|&(v, _)| (linear * (key.positions[v] - mesh.positions[v])).to_array()).collect();
                let mut t = json!({"POSITION": out.floats(&d, ARRAY, true)});
                if let Some(n) = morph_normals.get(k) {
                    let d: Vec<[f32; 3]> = order.iter().map(|&(_, c)| (unit(n[c]) - unit(plain_normals[c])).to_array()).collect();
                    t["NORMAL"] = out.floats(&d, ARRAY, false).into();
                }
                t
            }).collect();
            p["targets"] = targets.into();
        }
        if opt.export_materials != "NONE" && let Some(Some(m)) = slots.get(slot) {
            let names: Vec<String> = mesh.uv_maps.clone();
            p["material"] = mats.material(out, *m, &names)?.into();
        }
        list.push(p);
    }
    Ok(Primitives { list, used_neutral })
}

// ---- scene -----------------------------------------------------------------------------------------------------------

struct Bones { object: Id<Object>, /// (name, node index) in joint order.
    joints: Vec<(String, usize)>, neutral: Option<usize> }

/// Writes the listed objects (and the armatures their skins need) as .gltf or .glb.
pub fn export(eval: &EvalScene, objects: &[Id<Object>], path: impl AsRef<Path>, opt: &GltfExport) -> Result<()> {
    let path = path.as_ref(); eval.sound(objects).map_err(|e| XenError::file(path, e))?;
    let binary = match opt.export_format.as_str() {
        "GLB" => true, "GLTF_SEPARATE" => false,
        "" => match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() { Some("glb") => true, Some("gltf") => false, _ => return Err(XenError::file(path, "use a .glb or .gltf extension, or set export_format")) },
        f => return Err(XenError::unsupported(format!("export_format '{f}'"))),
    };
    if !matches!(opt.export_materials.as_str(), "EXPORT" | "PLACEHOLDER" | "NONE") { return Err(XenError::invalid("export_materials is EXPORT, PLACEHOLDER or NONE")); }
    let doc = &*eval.doc;
    let c = basis(opt.export_yup);
    let get = |id: Id<Object>| doc.objects.get(id).ok_or_else(|| XenError::not_found("exported object"));

    // Skinned meshes bring their armature.
    let armature_of = |o: &Object| o.modifiers.iter().find(|m| m.kind == "ARMATURE" && m.show_viewport).and_then(|m| m.props.object("object")).filter(|a| matches!(doc.objects.get(*a).map(|o| o.data), Some(ObjectData::Armature(_))));
    let mut list: Vec<Id<Object>> = vec![];
    for &id in objects {
        let o = get(id)?;
        match o.data { ObjectData::Light(_) if !opt.export_lights => continue, ObjectData::Camera(_) if !opt.export_cameras => continue, _ => {} }
        if !list.contains(&id) { list.push(id); }
        if opt.export_skins && let Some(a) = armature_of(o) && !list.contains(&a) { list.push(a); }
    }

    let mut eval_now = Evaluator::new(doc, eval.frame).lenient(true);
    let mut world: HashMap<Id<Object>, Mat4> = HashMap::new();
    for &id in &list { let w = eval.instances.iter().find(|i| i.object == id).map(|i| i.matrix).map_or_else(|| eval_now.world(id).map(|m| m.as_mat4()), Ok)?; world.insert(id, w); }
    // World matrix of the object's node in file space: data is converted for geometry, not for lights and cameras (both look down -Z).
    let is_view = |id: Id<Object>| matches!(doc.objects.get(id).map(|o| o.data), Some(ObjectData::Light(_) | ObjectData::Camera(_)));
    let node_world = |id: Id<Object>, w: Mat4| -> Mat4 { if is_view(id) { c * w } else { c * w * c.transpose() } };

    let mut out = Out::default();
    let mut mats = Materials { doc, opt, images: HashMap::new(), textures: HashMap::new(), done: HashMap::new() };
    let mut node_of: HashMap<Id<Object>, usize> = HashMap::new();
    let mut global: Vec<Mat4> = vec![];
    let mut children: Vec<Vec<usize>> = vec![];
    let new_node = |out: &mut Out, global: &mut Vec<Mat4>, children: &mut Vec<Vec<usize>>, name: &str, g: Mat4| -> usize {
        let mut n = Map::new();
        n.insert("name".into(), name.into());
        out.nodes.push(n);
        global.push(g);
        children.push(vec![]);
        out.nodes.len() - 1
    };
    for &id in &list {
        let o = get(id)?;
        let i = new_node(&mut out, &mut global, &mut children, &o.name, node_world(id, world[&id]));
        node_of.insert(id, i);
        if opt.export_extras && !o.custom.is_empty() { out.nodes[i].insert("extras".into(), extras(&o.custom)); }
    }

    // Bones become nodes; their frames are the bone axes, so a bone node is c * armature * bone.
    let mut rigs: Vec<Bones> = vec![];
    for &id in &list {
        let o = get(id)?;
        let ObjectData::Armature(a) = o.data else { continue };
        let arm = doc.armatures.get(a).ok_or_else(|| XenError::not_found("armature"))?;
        let mut rig = Bones { object: id, joints: vec![], neutral: None };
        let mut index: HashMap<&str, usize> = HashMap::new();
        for b in &arm.bones {
            if opt.export_def_bones && !b.use_deform { continue; }
            let g = c * world[&id] * xen_anim::bone_rest_matrix(b);
            let i = new_node(&mut out, &mut global, &mut children, &b.name, g);
            // Nearest exported ancestor.
            let mut p = b.parent.as_deref();
            while let Some(name) = p { if index.contains_key(name) { break; } p = arm.bone(name).and_then(|x| x.parent.as_deref()); }
            let parent = p.map_or(node_of[&id], |name| index[name]);
            children[parent].push(i);
            index.insert(&b.name, i);
            rig.joints.push((b.name.clone(), i));
        }
        rigs.push(rig);
    }

    // Object hierarchy.
    let mut roots = vec![];
    let mut skinned: Vec<(Id<Object>, usize)> = vec![];
    for &id in &list {
        let o = get(id)?;
        let node = node_of[&id];
        if opt.export_skins && matches!(o.data, ObjectData::Mesh(_)) && let Some(a) = armature_of(o) && let Some(r) = rigs.iter().position(|r| r.object == a) {
            // A skinned node's own transform is ignored by glTF: put it at the root, untransformed.
            skinned.push((id, r));
            global[node] = Mat4::IDENTITY;
            roots.push(node);
            continue;
        }
        let parent = o.parent.and_then(|p| {
            if let Some(bone) = &o.parent_bone && let Some(r) = rigs.iter().find(|r| r.object == p) { return r.joints.iter().find(|j| &j.0 == bone).map(|j| j.1); }
            node_of.get(&p).copied()
        });
        match parent { Some(p) => children[p].push(node), None => roots.push(node) }
    }
    let mut parent_of: HashMap<usize, usize> = HashMap::new();
    for (p, ch) in children.iter().enumerate() { for &k in ch { parent_of.insert(k, p); } }
    for i in 0..out.nodes.len() {
        let local = match parent_of.get(&i) { Some(&p) => global[p].inverse() * global[i], None => global[i] };
        set_transform(&mut out.nodes[i], local);
    }

    // Meshes, lights, cameras.
    let mut mesh_of: HashMap<(usize, Option<usize>), usize> = HashMap::new();
    let mut skin_of: HashMap<usize, usize> = HashMap::new();
    let mut morph_nodes: Vec<(usize, Id<Object>)> = vec![];
    for &id in &list {
        let o = get(id)?;
        let node = node_of[&id];
        match o.data {
            ObjectData::Mesh(_) | ObjectData::Curve(_) => {
                let inst = eval.instances.iter().find(|i| i.object == id);
                let stored = match o.data { ObjectData::Mesh(m) => doc.mesh(m), _ => None };
                let skin = skinned.iter().find(|s| s.0 == id).map(|s| s.1);
                let apply = opt.export_apply || stored.is_none();
                if apply && skin.is_some() {
                    let ObjectData::Armature(a) = get(rigs[skin.unwrap_or(0)].object)?.data else { return Err(XenError::not_found("armature")) };
                    if !doc.armatures.get(a).is_some_and(|a| a.rest_position) { return Err(XenError::invalid(format!("'{}' is skinned: to export with export_apply, evaluate the scene with the armature's rest_position set (or export_apply=False)", o.name))); }
                }
                let mesh: &Mesh = if apply { match inst { Some(i) => &i.mesh, None => continue } } else { stored.ok_or_else(|| XenError::not_found("mesh"))? };
                if mesh.faces_len() == 0 { continue; }
                let slots: Vec<Option<Id<Material>>> = match inst { Some(i) => i.materials.clone(), None => (0..mesh.materials.len()).map(|s| doc.slot_material(o, mesh, s)).collect() };
                // Skinned vertices are written in world bind space; others in object space.
                let xf = if skin.is_some() { c * world[&id] } else { c };
                let skinning = skin.map(|r| Skinning { joint: mesh.vertex_groups.iter().map(|g| rigs[r].joints.iter().position(|j| &j.0 == g).map(|j| j as u16)).collect(), neutral: rigs[r].joints.len() as u16 });
                // Objects sharing mesh, materials and space share the glTF mesh.
                let key = (std::ptr::from_ref(mesh) as usize, skin.map(|_| node));
                let shared = if o.material_overrides.is_empty() { mesh_of.get(&key).copied() } else { None };
                let mi = match shared {
                    Some(m) => m,
                    None => {
                        let p = primitives(&mut out, &mut mats, mesh, &slots, xf, skinning.as_ref(), opt)?;
                        if p.used_neutral && let Some(r) = skin && rigs[r].neutral.is_none() {
                            let i = new_node(&mut out, &mut global, &mut children, "neutral_bone", c * world[&rigs[r].object]);
                            let parent = node_of[&rigs[r].object];
                            let local = global[parent].inverse() * global[i];
                            set_transform(&mut out.nodes[i], local);
                            children[parent].push(i);
                            rigs[r].neutral = Some(i);
                        }
                        if p.list.is_empty() { continue; }
                        let mut m = json!({"name": mesh.name, "primitives": p.list});
                        if opt.export_morph && let Some(k) = &mesh.shape_keys && k.keys.len() > 1 {
                            m["weights"] = k.keys.iter().skip(1).map(|k| if k.mute { 0.0 } else { k.value }).collect::<Vec<_>>().into();
                            m["extras"] = json!({"targetNames": k.keys.iter().skip(1).map(|k| k.name.clone()).collect::<Vec<_>>()});
                        }
                        out.meshes.push(m);
                        mesh_of.insert(key, out.meshes.len() - 1);
                        out.meshes.len() - 1
                    }
                };
                out.nodes[node].insert("mesh".into(), mi.into());
                if opt.export_morph && mesh.shape_keys.as_ref().is_some_and(|k| k.keys.len() > 1) { morph_nodes.push((node, id)); }
                if let Some(r) = skin { skin_of.insert(node, r); }
            }
            ObjectData::Camera(cam) => {
                let cam = doc.cameras.get(cam).ok_or_else(|| XenError::not_found("camera"))?;
                let p = &cam.props;
                let (near, far) = (p.f32("clip_start"), p.f32("clip_end"));
                let render = doc.scene.get("RenderSettings");
                let aspect = (render.f32("resolution_x") * render.f32("pixel_aspect_x").max(1e-6)) / (render.f32("resolution_y") * render.f32("pixel_aspect_y").max(1e-6)).max(1e-6);
                let v = if p.str("type") == "ORTHO" {
                    let s = p.f32("ortho_scale") / 2.0;
                    let (x, y) = if aspect >= 1.0 { (s, s / aspect) } else { (s * aspect, s) };
                    json!({"name": cam.name, "type": "orthographic", "orthographic": {"xmag": x, "ymag": y, "znear": near, "zfar": far}})
                } else {
                    let vertical = match p.str("sensor_fit") { "VERTICAL" => true, "HORIZONTAL" => false, _ => aspect < 1.0 };
                    let sensor = if p.str("sensor_fit") == "VERTICAL" { p.f32("sensor_height") } else { p.f32("sensor_width") };
                    let half = sensor / (2.0 * p.f32("lens"));
                    let yfov = 2.0 * (if vertical { half } else { half / aspect }).atan();
                    json!({"name": cam.name, "type": "perspective", "perspective": {"yfov": yfov, "aspectRatio": aspect, "znear": near, "zfar": far}})
                };
                out.cameras.push(v);
                out.nodes[node].insert("camera".into(), (out.cameras.len() - 1).into());
            }
            ObjectData::Light(l) => {
                let l = doc.lights.get(l).ok_or_else(|| XenError::not_found("light"))?;
                let energy = l.props.f32("energy");
                let kind = match l.kind.as_str() { "POINT" => "point", "SUN" => "directional", "SPOT" => "spot", other => return Err(XenError::unsupported(format!("light '{}': glTF has no {other} lights", l.name))) };
                let intensity = if kind == "directional" { energy * 683.0 } else { energy * 683.0 / (4.0 * std::f32::consts::PI) };
                let mut v = json!({"name": l.name, "type": kind, "color": l.props.floats::<3>("color"), "intensity": intensity});
                if kind == "spot" {
                    let outer = l.props.f32("spot_size") / 2.0;
                    v["spot"] = json!({"outerConeAngle": outer, "innerConeAngle": outer * (1.0 - l.props.f32("spot_blend"))});
                }
                out.used.insert("KHR_lights_punctual");
                out.lights.push(v);
                out.nodes[node].insert("extensions".into(), json!({"KHR_lights_punctual": {"light": out.lights.len() - 1}}));
            }
            _ => {}
        }
    }

    // Skins.
    let mut skin_index: HashMap<usize, usize> = HashMap::new();
    let mut users: Vec<(usize, usize)> = skin_of.into_iter().collect();
    users.sort_unstable();
    for (node, r) in users {
        let s = match skin_index.get(&r) {
            Some(&s) => s,
            None => {
                let joints: Vec<usize> = rigs[r].joints.iter().map(|j| j.1).chain(rigs[r].neutral).collect();
                let ibm: Vec<[f32; 16]> = joints.iter().map(|&j| global[j].inverse().to_cols_array()).collect();
                let accessor = out.floats(&ibm, None, false);
                out.skins.push(json!({"name": get(rigs[r].object)?.name, "joints": joints, "inverseBindMatrices": accessor}));
                skin_index.insert(r, out.skins.len() - 1);
                out.skins.len() - 1
            }
        };
        out.nodes[node].insert("skin".into(), s.into());
    }

    if opt.export_animations { animations(&mut out, doc, &list, &rigs, &node_of, &parent_of, &morph_nodes, &global, c, is_view)?; }

    if opt.export_gpu_instances { instances(&mut out, &mut children, &mut roots); }

    // Assemble.
    for (i, ch) in children.iter().enumerate() { if !ch.is_empty() { out.nodes[i].insert("children".into(), ch.clone().into()); } }
    let mut j = json!({"asset": {"version": "2.0", "generator": "Xen3D"}, "scene": 0, "scenes": [{"name": doc.scene.name, "nodes": roots}]});
    if roots.is_empty() { j["scenes"] = json!([{"name": doc.scene.name}]); }
    while out.bin.len() % 4 != 0 { out.bin.push(0); }
    let bin_name = format!("{}.bin", util::stem(path));
    if !out.bin.is_empty() {
        j["buffers"] = if binary { json!([{"byteLength": out.bin.len()}]) } else { json!([{"byteLength": out.bin.len(), "uri": bin_name.replace('%', "%25").replace(' ', "%20")}]) };
    }
    if !out.lights.is_empty() { j["extensions"] = json!({"KHR_lights_punctual": {"lights": out.lights}}); }
    let mut used: Vec<&str> = out.used.iter().copied().collect();
    used.sort_unstable();
    for (key, list) in [("nodes", out.nodes.into_iter().map(Value::Object).collect::<Vec<_>>()), ("meshes", out.meshes), ("materials", out.materials), ("textures", out.textures), ("images", out.images), ("samplers", out.samplers), ("skins", out.skins), ("cameras", out.cameras), ("animations", out.animations), ("accessors", out.accessors), ("bufferViews", out.views)] {
        if !list.is_empty() { j[key] = list.into(); }
    }
    if !used.is_empty() { j["extensionsUsed"] = json!(used); }
    if binary {
        let mut text = serde_json::to_vec(&j).map_err(|e| XenError::file(path, e))?;
        while text.len() % 4 != 0 { text.push(b' '); }
        let total = 12 + 8 + text.len() + if out.bin.is_empty() { 0 } else { 8 + out.bin.len() };
        let total = u32::try_from(total).map_err(|_| XenError::file(path, "over 4 GiB: write .gltf instead"))?;
        let mut file = Vec::with_capacity(total as usize);
        for x in [0x4654_6C67u32, 2, total, text.len() as u32, 0x4E4F_534A] { file.extend_from_slice(&x.to_le_bytes()); }
        file.extend_from_slice(&text);
        if !out.bin.is_empty() {
            for x in [out.bin.len() as u32, 0x004E_4942] { file.extend_from_slice(&x.to_le_bytes()); }
            file.extend_from_slice(&out.bin);
        }
        util::write_atomic(path, &file)
    } else {
        if !out.bin.is_empty() { util::write_atomic(&path.with_file_name(bin_name), &out.bin)?; }
        util::write_atomic(path, &serde_json::to_vec_pretty(&j).map_err(|e| XenError::file(path, e))?)
    }
}

/// Turns every plain node whose children all show one mesh and nothing else into one instanced node.
fn instances(out: &mut Out, children: &mut Vec<Vec<usize>>, roots: &mut [usize]) {
    let moving: std::collections::HashSet<usize> = out.animations.iter().flat_map(|a| a["channels"].as_array().into_iter().flatten()).filter_map(|c| c["target"]["node"].as_u64()).map(|n| n as usize).collect(); let joints: std::collections::HashSet<usize> = out.skins.iter().flat_map(|s| s["joints"].as_array().into_iter().flatten()).filter_map(|n| n.as_u64()).map(|n| n as usize).collect(); let mut gone = vec![false; out.nodes.len()];
    for p in 0..out.nodes.len() {
        let kids = &children[p]; if kids.len() < 2 || joints.contains(&p) || ["mesh", "camera", "skin", "extensions"].iter().any(|k| out.nodes[p].contains_key(*k)) { continue; } let Some(mesh) = out.nodes[kids[0]].get("mesh").cloned() else { continue };
        if !kids.iter().all(|&k| children[k].is_empty() && !moving.contains(&k) && !joints.contains(&k) && out.nodes[k].get("mesh") == Some(&mesh) && out.nodes[k].keys().all(|x| matches!(x.as_str(), "name" | "mesh" | "translation" | "rotation" | "scale"))) { continue; }
        fn all<const N: usize>(nodes: &[Map<String, Value>], kids: &[usize], key: &str, none: [f32; N]) -> Vec<[f32; N]> { kids.iter().map(|&k| nodes[k].get(key).and_then(|v| v.as_array()).map_or(none, |a| std::array::from_fn(|i| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32))).collect() }
        let (t, r, s) = (all(&out.nodes, kids, "translation", [0.0; 3]), all(&out.nodes, kids, "rotation", [0.0, 0.0, 0.0, 1.0]), all(&out.nodes, kids, "scale", [1.0; 3])); for &k in kids { gone[k] = true; } let (t, r, s) = (out.floats(&t, None, false), out.floats(&r, None, false), out.floats(&s, None, false));
        out.nodes[p].insert("mesh".into(), mesh); out.nodes[p].insert("extensions".into(), json!({"EXT_mesh_gpu_instancing": {"attributes": {"TRANSLATION": t, "ROTATION": r, "SCALE": s}}})); children[p].clear(); out.used.insert("EXT_mesh_gpu_instancing");
    }
    if !gone.contains(&true) { return; } let mut next = 0; let place: Vec<usize> = gone.iter().map(|g| { let i = next; next += !*g as usize; i }).collect(); let mut at = 0; out.nodes.retain(|_| { at += 1; !gone[at - 1] }); at = 0; children.retain(|_| { at += 1; !gone[at - 1] });
    for n in children.iter_mut().flatten().chain(roots) { *n = place[*n]; } let renumber = |v: &mut Value| if let Some(n) = v.as_u64() { *v = place[n as usize].into(); };
    for c in out.animations.iter_mut().flat_map(|a| a["channels"].as_array_mut().into_iter().flatten()) { renumber(&mut c["target"]["node"]); } for s in &mut out.skins { for j in s["joints"].as_array_mut().into_iter().flatten() { renumber(j); } }
}

/// One glTF animation a used action, sampled at every frame with constraints and drivers applied.
#[allow(clippy::too_many_arguments)]
fn animations(out: &mut Out, doc: &Document, list: &[Id<Object>], rigs: &[Bones], node_of: &HashMap<Id<Object>, usize>, parent_of: &HashMap<usize, usize>, morph_nodes: &[(usize, Id<Object>)], global: &[Mat4], c: Mat4, is_view: impl Fn(Id<Object>) -> bool) -> Result<()> {
    let render = doc.scene.get("RenderSettings");
    let fps = render.f32("fps") / render.f32("fps_base").max(1e-6);
    let fps = if fps > 0.0 { fps } else { 24.0 };
    let mesh_of = |id: Id<Object>| match doc.objects.get(id).map(|o| o.data) { Some(ObjectData::Mesh(m)) => Some(m), _ => None };
    let shape_action = |id: Id<Object>| mesh_of(id).and_then(|m| doc.mesh(m)).and_then(|m| m.shape_keys.as_ref()).and_then(|k| k.anim.action);
    for (action_id, action) in doc.actions.iter() {
        let objects: Vec<Id<Object>> = list.iter().copied().filter(|&id| doc.objects.get(id).is_some_and(|o| o.anim.action == Some(action_id))).collect();
        let shapes: Vec<(usize, Id<Object>)> = morph_nodes.iter().copied().filter(|x| shape_action(x.1) == Some(action_id)).collect();
        if objects.is_empty() && shapes.is_empty() { continue; }
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for k in action.curves.iter().flat_map(|c| &c.keys) { lo = lo.min(k.frame); hi = hi.max(k.frame); }
        if let Some([a, b]) = action.frame_range { lo = a; hi = b; }
        if lo > hi { continue; }
        let (lo, hi) = (lo.floor() as i64, hi.ceil() as i64);
        if hi - lo > 100_000 { return Err(XenError::invalid(format!("action '{}' spans {} frames", action.name, hi - lo))); }
        let frames: Vec<f32> = (lo..=hi).map(|f| f as f32).collect();

        // Node transforms at each frame.
        let mut targets: Vec<usize> = objects.iter().map(|id| node_of[id]).collect();
        for r in rigs { if objects.contains(&r.object) { targets.extend(r.joints.iter().map(|j| j.1)); } }
        let mut samples: Vec<Vec<Mat4>> = vec![Vec::with_capacity(frames.len()); targets.len()];
        let mut weights: Vec<Vec<f32>> = vec![vec![]; shapes.len()];
        let plans = Default::default();
        for &f in &frames {
            let mut ev = Evaluator::new(doc, f).lenient(true).sharing(&plans);
            let mut now: HashMap<usize, Mat4> = HashMap::new();
            for (&id, &n) in node_of {
                let w = ev.world(id)?.as_mat4();
                if doc.objects.get(id).is_some_and(|o| o.modifiers.iter().all(|m| m.kind != "ARMATURE")) { now.insert(n, if is_view(id) { c * w } else { c * w * c.transpose() }); }
            }
            for r in rigs {
                let w = ev.world(r.object)?.as_mat4();
                let pose = ev.pose(r.object)?;
                for (name, n) in &r.joints { if let Some(p) = pose.bones.get(name) { now.insert(*n, c * w * *p); } }
            }
            for (k, &t) in targets.iter().enumerate() {
                let g = now.get(&t).copied().unwrap_or(global[t]);
                let local = match parent_of.get(&t) { Some(p) => now.get(p).copied().unwrap_or(global[*p]).inverse() * g, None => g };
                samples[k].push(local);
            }
            for (k, &(_, id)) in shapes.iter().enumerate() {
                let Some(mid) = mesh_of(id) else { continue };
                ev.settle(DataRef::Mesh(mid))?;
                let keys = doc.mesh(mid).and_then(|m| m.shape_keys.as_ref());
                let state = ev.shapes(mid);
                if let Some(keys) = keys { for (i, key) in keys.keys.iter().enumerate().skip(1) { weights[k].push(state.and_then(|s| s.values.get(i).copied()).unwrap_or(key.value)); } }
            }
        }

        let times: Vec<[f32; 1]> = frames.iter().map(|f| [f / fps]).collect();
        let time = out.floats(&times, None, true);
        let (mut samplers, mut channels) = (vec![], vec![]);
        let mut push = |samplers: &mut Vec<Value>, output: usize, node: usize, path: &str| {
            channels.push(json!({"sampler": samplers.len(), "target": {"node": node, "path": path}}));
            samplers.push(json!({"input": time, "output": output, "interpolation": "LINEAR"}));
        };
        for (k, &node) in targets.iter().enumerate() {
            let mut previous = Quat::IDENTITY;
            let parts: Vec<(Vec3, Quat, Vec3)> = samples[k].iter().map(|m| {
                let (s, mut q, t) = if m.determinant().abs() > 1e-20 { m.to_scale_rotation_translation() } else { (Vec3::ZERO, previous, m.w_axis.truncate()) };
                if q.dot(previous) < 0.0 { q = -q; }
                previous = q;
                (t, q, s)
            }).collect();
            let base = match parent_of.get(&node) { Some(&p) => global[p].inverse() * global[node], None => global[node] };
            let (bs, bq, bt) = base.to_scale_rotation_translation();
            if parts.iter().any(|p| p.0.distance(bt) > 1e-6) { let v: Vec<[f32; 3]> = parts.iter().map(|p| p.0.to_array()).collect(); let a = out.floats(&v, None, false); push(&mut samplers, a, node, "translation"); }
            if parts.iter().any(|p| p.1.dot(bq).abs() < 1.0 - 1e-7) { let v: Vec<[f32; 4]> = parts.iter().map(|p| p.1.normalize().to_array()).collect(); let a = out.floats(&v, None, false); push(&mut samplers, a, node, "rotation"); }
            if parts.iter().any(|p| p.2.distance(bs) > 1e-6) { let v: Vec<[f32; 3]> = parts.iter().map(|p| p.2.to_array()).collect(); let a = out.floats(&v, None, false); push(&mut samplers, a, node, "scale"); }
        }
        for (k, &(node, _)) in shapes.iter().enumerate() {
            let v: Vec<[f32; 1]> = weights[k].iter().map(|&w| [w]).collect();
            if v.is_empty() { continue; }
            let a = out.floats(&v, None, false);
            push(&mut samplers, a, node, "weights");
        }
        if !channels.is_empty() { out.animations.push(json!({"name": action.name, "samplers": samplers, "channels": channels})); }
    }
    Ok(())
}
