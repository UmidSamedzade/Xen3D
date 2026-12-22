//! Materials as Blender's Principled wrapper builds them, and the images they use.
use super::object::custom_props;
use super::{FbxImport, prop_vec3};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xen_core::glam::DVec3;
use xen_core::{CustomProps, DataRef, Document, Id, Image, Material, PropBag, PropValue, Result};

pub(crate) fn import(doc: &mut Document, scene: &ufbx::Scene, path: &Path, opt: &FbxImport) -> Result<HashMap<u32, Id<Material>>> {
    let mut used = std::collections::HashSet::new();
    for n in &scene.nodes { if n.mesh.is_some() { used.extend(n.materials.iter().map(|m| m.element.typed_id)); } }
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut images = Images { dir, search: opt.use_image_search, found: HashMap::new(), made: HashMap::new() };
    let mut out = HashMap::new();
    for m in &scene.materials {
        if !used.contains(&m.element.typed_id) { continue; }
        if opt.mtl_name_collision_mode == "REFERENCE_EXISTING"
            && let Some(found) = doc.materials.iter().find(|x| x.1.name == *m.element.name).map(|x| x.0) { out.insert(m.element.typed_id, found); continue; }
        let id = one(doc, m, opt, &mut images)?;
        out.insert(m.element.typed_id, id);
    }
    Ok(out)
}

struct Images {
    dir: PathBuf,
    search: bool,
    found: HashMap<String, Option<PathBuf>>,
    made: HashMap<(u32, bool), Id<Image>>,
}

fn base_name(p: &str) -> &str { p.rsplit(['/', '\\']).next().unwrap_or(p) }

impl Images {
    /// The path as recorded, then next to the FBX file, then (with image search) anywhere below it.
    fn resolve(&mut self, absolute: &str, relative: &str) -> (String, bool) {
        for p in [absolute, relative] {
            if p.is_empty() { continue; }
            let q = Path::new(p);
            if q.is_absolute() && q.is_file() { return (p.to_string(), true); }
            let joined = self.dir.join(p.replace('\\', "/"));
            if !q.is_absolute() && joined.is_file() { return (joined.display().to_string(), true); }
        }
        let name = base_name(if relative.is_empty() { absolute } else { relative }).to_string();
        if name.is_empty() { return (String::new(), false); }
        if !self.found.contains_key(&name) {
            let direct = self.dir.join(&name);
            let hit = if direct.is_file() { Some(direct) } else if self.search { search(&self.dir, &name.to_lowercase(), 0, &mut 0) } else { None };
            self.found.insert(name.clone(), hit);
        }
        match &self.found[&name] {
            Some(p) => (p.display().to_string(), true),
            None => (if relative.is_empty() { absolute.to_string() } else { self.dir.join(relative.replace('\\', "/")).display().to_string() }, false),
        }
    }

    fn get(&mut self, doc: &mut Document, t: &ufbx::Texture, non_color: bool) -> Option<Id<Image>> {
        let video = t.video.as_deref();
        let key = (video.map(|v| v.element.element_id).unwrap_or(t.element.element_id), non_color);
        if let Some(&id) = self.made.get(&key) { return Some(id); }
        let (name, absolute, relative, content) = match video {
            Some(v) => (v.element.name.to_string(), v.absolute_filename.to_string(), v.relative_filename.to_string(), &v.content),
            None => (t.element.name.to_string(), t.absolute_filename.to_string(), t.relative_filename.to_string(), &t.content),
        };
        let content: &[u8] = content;
        let (filepath, exists) = self.resolve(&absolute, &relative);
        if filepath.is_empty() && content.is_empty() { return None; }
        let name = if name.is_empty() { base_name(&filepath).to_string() } else { name };
        let name = xen_core::unique_name(&name, |s| doc.images.iter().any(|x| x.1.name == s));
        let _ = exists;
        let id = doc.images.insert(Image {
            name, filepath, source: "FILE".into(), width: 0, height: 0, colorspace: if non_color { "Non-Color" } else { "sRGB" }.into(), alpha_mode: "STRAIGHT".into(),
            file_channels: 4, pixels: None, packed: (!content.is_empty()).then(|| Arc::new(content.to_vec())), props: PropBag::new("types/Image"), custom: CustomProps::new(),
        });
        self.made.insert(key, id);
        Some(id)
    }
}

fn search(dir: &Path, name: &str, depth: u32, visited: &mut u32) -> Option<PathBuf> {
    let mut subs = vec![];
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        *visited += 1;
        if *visited > 20_000 { return None; }
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() { subs.push(e.path()); } else if e.file_name().to_string_lossy().to_lowercase() == name { return Some(e.path()); }
    }
    subs.sort();
    if depth >= 6 { return None; }
    subs.into_iter().find_map(|d| search(&d, name, depth + 1, visited))
}

fn one(doc: &mut Document, src: &ufbx::Material, opt: &FbxImport, images: &mut Images) -> Result<Id<Material>> {
    let p = &src.element.props;
    // Blender ignores user-defined properties that happen to carry a material setting's name (3ds Max writes them).
    let num = |name: &str| ufbx::find_prop(p, name).filter(|q| !q.flags.has_any(ufbx::PropFlags::USER_DEFINED)).map(|q| q.value_vec4.x).filter(|v| v.is_finite());
    let name = if src.element.name.is_empty() { "Material".to_string() } else { src.element.name.to_string() };
    let id = doc.new_material(&name);
    let white = DVec3::ONE;
    let base = prop_vec3(p, "DiffuseColor", white);
    let rgba = |c: DVec3| [c.x as f32, c.y as f32, c.z as f32, 1.0];
    let shininess = num("Shininess").unwrap_or(20.0).max(0.0);
    let roughness = (1.0 - shininess.sqrt() / 10.0).clamp(0.0, 1.0) as f32;
    let mut alpha = 1.0 - num("TransparencyFactor").unwrap_or(0.0);
    if alpha == 1.0 || alpha == 0.0 {
        // Blender takes Opacity from the material itself, not from the file's template.
        let own = p.props.iter().find(|q| &*q.name == "Opacity" && !q.flags.has_any(ufbx::PropFlags::USER_DEFINED)).map(|q| q.value_vec4.x);
        alpha = own.unwrap_or_else(|| match ufbx::find_prop(p, "TransparentColor") {
            Some(c) => 1.0 - (c.value_vec4.x + c.value_vec4.y + c.value_vec4.z) / 3.0,
            None => 1.0,
        });
    }
    let alpha = alpha.clamp(0.0, 1.0) as f32;
    let metallic = num("ReflectionFactor").unwrap_or(0.0).clamp(0.0, 1.0) as f32;
    let specular = (num("SpecularFactor").unwrap_or(0.25) * 2.0).clamp(0.0, 1.0) as f32;
    let emission = prop_vec3(p, "EmissiveColor", DVec3::ZERO);
    let strength = num("EmissiveFactor").unwrap_or(1.0).max(0.0) as f32;

    // The textures by the material property they drive.
    let mut textures: Vec<(&str, &ufbx::Texture)> = vec![];
    for t in src.textures.iter() {
        let slot = match &*t.material_prop {
            "DiffuseColor" | "Maya|baseColor" | "3dsMax|Parameters|base_color_map" => "Base Color",
            "NormalMap" | "Bump" => "Normal",
            "SpecularColor" | "SpecularFactor" => "Specular IOR Level",
            "ShininessExponent" | "Shininess" => "Roughness",
            "ReflectionFactor" => "Metallic",
            "TransparentColor" | "TransparencyFactor" => "Alpha",
            "EmissiveColor" => "Emission Color",
            "EmissiveFactor" => "Emission Strength",
            _ => continue,
        };
        if !textures.iter().any(|x| x.0 == slot) { textures.push((slot, &t.texture)); }
    }
    let mut loaded = vec![];
    for (slot, t) in textures {
        let non_color = !matches!(slot, "Base Color" | "Emission Color");
        if let Some(img) = images.get(doc, t, non_color) { loaded.push((slot, t, img)); }
    }

    let Some(m) = doc.materials.get_mut(id) else { return Ok(id) };
    m.props.set_raw("diffuse_color", rgba(base));
    m.props.set_raw("metallic", metallic);
    m.props.set_raw("roughness", roughness);
    if opt.use_custom_props { m.custom = custom_props(p, opt); }
    let tree = &mut m.tree;
    let bsdf = tree.nodes.iter().find(|n| n.1.idname == "ShaderNodeBsdfPrincipled").map(|n| n.0.clone()).unwrap_or_default();
    {
        let Some(n) = tree.nodes.get_mut(&bsdf) else { return Ok(id) };
        n.set_input("Base Color", rgba(base))?;
        n.set_input("Roughness", roughness)?;
        n.set_input("Alpha", alpha)?;
        n.set_input("Metallic", metallic)?;
        n.set_input("Specular IOR Level", specular)?;
        n.set_input("Emission Color", rgba(emission))?;
        n.set_input("Emission Strength", strength)?;
    }
    // Blender's wrapper always makes the normal map node, as it sets the map's strength.
    let normal_map = tree.add("ShaderNodeNormalMap", None)?;
    if let Some(n) = tree.nodes.get_mut(&normal_map)
        && let Some(s) = num("BumpFactor") { n.set_input("Strength", s as f32)?; }
    tree.link_named(&normal_map, "Normal", &bsdf, "Normal")?;
    for (slot, t, img) in loaded {
        let tex = tree.add("ShaderNodeTexImage", None)?;
        if let Some(n) = tree.nodes.get_mut(&tex) {
            n.props.set_raw("image", PropValue::Ref(DataRef::Image(img)));
            if matches!(t.wrap_u, ufbx::WrapMode::Clamp) || matches!(t.wrap_v, ufbx::WrapMode::Clamp) { n.props.set_raw("extension", "EXTEND"); }
        }
        let tp = &t.element.props;
        let translation = prop_vec3(tp, "Translation", DVec3::ZERO);
        let rotation = prop_vec3(tp, "Rotation", DVec3::ZERO);
        let scaling = prop_vec3(tp, "Scaling", DVec3::ONE);
        if translation != DVec3::ZERO || rotation != DVec3::ZERO || scaling != DVec3::ONE {
            let coord = tree.add("ShaderNodeTexCoord", None)?;
            let map = tree.add("ShaderNodeMapping", None)?;
            if let Some(n) = tree.nodes.get_mut(&map) {
                let f = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32];
                n.set_input("Location", f(translation))?;
                n.set_input("Rotation", f(rotation.map(f64::to_radians)))?;
                n.set_input("Scale", f(scaling))?;
            }
            tree.link_named(&coord, "UV", &map, "Vector")?;
            tree.link_named(&map, "Vector", &tex, "Vector")?;
        }
        if slot == "Normal" {
            tree.link_named(&tex, "Color", &normal_map, "Color")?;
        } else {
            tree.link_named(&tex, "Color", &bsdf, slot)?;
        }
    }
    Ok(id)
}
