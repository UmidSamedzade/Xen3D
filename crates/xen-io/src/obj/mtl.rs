//! MTL files and the Principled BSDF trees Blender builds from them.
use super::parse::{number, trim, Words};
use crate::material::*;
use std::{collections::HashMap, path::{Path, PathBuf}};
use xen_core::{Document, Id, Image, Material, NodeTree, Result, XenError};

/// Texture slots in the order their nodes are created: (MTL keywords, socket).
const SLOTS: [(&[&str], &str); 10] = [
    (&["map_Kd"], "Base Color"), (&["map_Pm"], "Metallic"), (&["map_Ks"], "Specular IOR Level"), (&["map_Ns"], "Roughness"), (&["map_Pr"], "Roughness"),
    (&["map_Ps"], "Sheen Weight"), (&["map_refl", "refl"], "Metallic"), (&["map_Ke"], "Emission Color"), (&["map_d"], "Alpha"), (&["map_Bump", "map_bump", "bump"], "Normal"),
];

#[derive(Clone, Debug, Default)]
pub(super) struct Texture { pub path: String, pub offset: [f32; 3], pub scale: [f32; 3], pub mapped: bool, pub sphere: bool, pub bump: f32 }

#[derive(Clone, Debug, Default)]
pub(super) struct Mtl {
    kd: Option<[f32; 3]>, ka: Option<[f32; 3]>, ks: Option<[f32; 3]>, ke: Option<[f32; 3]>, tf: Option<[f32; 3]>,
    ns: Option<f32>, ni: Option<f32>, d: Option<f32>, illum: Option<i32>, pr: Option<f32>, pm: Option<f32>, ps: Option<f32>, pc: Option<f32>, pcr: Option<f32>, aniso: Option<f32>, anisor: Option<f32>,
    textures: [Option<Texture>; 10],
}

fn texture(rest: &[u8]) -> Texture {
    let mut t = Texture { scale: [1.0; 3], ..Default::default() };
    let mut s = trim(rest);
    while s.first() == Some(&b'-') {
        let mut w = Words(s);
        let Some(opt) = w.next() else { break };
        // Numeric options take up to `max` numbers; word options exactly one.
        let take = |w: &mut Words, max: usize| { let mut v = vec![]; while v.len() < max { let mut look = Words(w.0); match look.next().and_then(number) { Some(x) => { v.push(x); w.0 = look.0; } None => break } } v };
        match opt {
            b"-o" => { for (a, b) in t.offset.iter_mut().zip(take(&mut w, 3)) { *a = b; } t.mapped = true; }
            b"-s" => { for (a, b) in t.scale.iter_mut().zip(take(&mut w, 3)) { *a = b; } t.mapped = true; }
            b"-t" => { take(&mut w, 3); }
            b"-mm" => { take(&mut w, 2); }
            b"-bm" => { t.bump = take(&mut w, 1).first().copied().unwrap_or(0.0); }
            b"-boost" | b"-texres" => { take(&mut w, 1); }
            b"-type" => { t.sphere = w.next() == Some(b"sphere"); }
            _ => { w.next(); }
        }
        s = trim(w.0);
    }
    t.path = String::from_utf8_lossy(s).into_owned();
    t
}

pub(super) fn parse(data: &[u8], out: &mut HashMap<String, Mtl>) -> Result<()> {
    let mut current: Option<String> = None;
    for (n, line) in data.split(|&b| b == b'\n').enumerate() {
        let line = trim(line);
        let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        if line.is_empty() || line[0] == b'#' { continue; }
        let mut w = Words(line);
        let Some(key) = w.next() else { continue };
        let rest = trim(w.0);
        if key == b"newmtl" {
            let name = String::from_utf8_lossy(rest).into_owned();
            out.insert(name.clone(), Mtl::default());
            current = Some(name);
            continue;
        }
        let Some(m) = current.as_ref().and_then(|c| out.get_mut(c)) else { continue };
        let bad = || XenError::invalid(format!("MTL line {}: bad value for {}", n + 1, String::from_utf8_lossy(key)));
        let scalar = || Words(rest).next().and_then(number).ok_or_else(bad);
        let colour = || -> Result<[f32; 3]> {
            let v: Vec<f32> = Words(rest).take(3).map(|w| number(w).ok_or_else(bad)).collect::<Result<_>>()?;
            match v[..] { [r] => Ok([r; 3]), [r, g, b] => Ok([r, g, b]), _ => Err(bad()) }
        };
        let key = String::from_utf8_lossy(key);
        match &*key {
            "Kd" => m.kd = Some(colour()?), "Ka" => m.ka = Some(colour()?), "Ks" => m.ks = Some(colour()?), "Ke" => m.ke = Some(colour()?), "Tf" => m.tf = Some(colour()?),
            "Ns" => m.ns = Some(scalar()?), "Ni" => m.ni = Some(scalar()?), "d" => m.d = Some(scalar()?), "illum" => m.illum = Some(scalar()? as i32),
            "Pr" => m.pr = Some(scalar()?), "Pm" => m.pm = Some(scalar()?), "Ps" => m.ps = Some(scalar()?), "Pc" => m.pc = Some(scalar()?), "Pcr" => m.pcr = Some(scalar()?),
            "aniso" => m.aniso = Some(scalar()?), "anisor" => m.anisor = Some(scalar()?),
            k => if let Some(i) = SLOTS.iter().position(|s| s.0.contains(&k)) { m.textures[i] = Some(texture(rest)); },
        }
    }
    Ok(())
}

fn resolve(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let direct = if p.is_absolute() { p.to_path_buf() } else { dir.join(p) };
    if direct.exists() { return direct; }
    // Files exported elsewhere often carry folders that do not exist here.
    match Path::new(&name.replace('\\', "/")).file_name() { Some(f) if dir.join(f).exists() => dir.join(f), _ => direct }
}

pub(super) fn build(doc: &mut Document, seen: &mut HashMap<String, Id<Image>>, name: &str, m: Option<&Mtl>, dir: &Path) -> Result<Id<Material>> {
    let id = doc.new_material(name);
    let blank = Mtl::default();
    let m = m.unwrap_or(&blank);
    let mean = |c: [f32; 3]| (c[0] + c[1] + c[2]) / 3.0;
    let kd = m.kd.unwrap_or([0.8; 3]);
    let roughness = m.pr.unwrap_or_else(|| m.ns.map_or(1.0, |ns| 1.0 - (ns.clamp(0.0, 1000.0) / 1000.0).sqrt()));
    let metallic = m.pm.unwrap_or_else(|| if matches!(m.illum, Some(3..=7)) { m.ka.map_or(0.0, mean) } else { 0.0 });
    let base = [kd[0], kd[1], kd[2], 1.0];
    let (emission, strength) = match m.ke {
        Some(k) => { let top = k[0].max(k[1]).max(k[2]); if top > 1.0 { ([k[0] / top, k[1] / top, k[2] / top, 1.0], top) } else { ([k[0], k[1], k[2], 1.0], 1.0) } }
        None => ([1.0; 4], if m.textures[7].is_some() { 1.0 } else { 0.0 }),
    };
    let mut t = NodeTree::default();
    let b = node(&mut t, "ShaderNodeBsdfPrincipled", [0.0, 300.0])?;
    let o = node(&mut t, "ShaderNodeOutputMaterial", [280.0, 300.0])?;
    set_input(&mut t, &b, "Base Color", base)?;
    set_input(&mut t, &b, "Metallic", metallic)?;
    set_input(&mut t, &b, "Roughness", roughness)?;
    set_input(&mut t, &b, "IOR", m.ni.unwrap_or(1.5))?;
    set_input(&mut t, &b, "Alpha", m.d.unwrap_or(1.0))?;
    set_input(&mut t, &b, "Specular IOR Level", m.ks.map_or(0.0, mean))?;
    set_input(&mut t, &b, "Emission Color", emission)?;
    set_input(&mut t, &b, "Emission Strength", strength)?;
    for (value, key) in [(m.aniso, "Anisotropic"), (m.anisor, "Anisotropic Rotation"), (m.ps, "Sheen Weight"), (m.pc.map(|v| v * 0.25), "Coat Weight"), (m.pcr, "Coat Roughness"), (m.tf.map(mean), "Transmission Weight")] {
        if let Some(v) = value { set_input(&mut t, &b, key, v)?; }
    }
    set_prop(&mut t, &o, "is_active_output", true);
    t.link_named(&b, "BSDF", &o, "Surface")?;
    let mut y = 300.0;
    for (tex, (_, socket)) in m.textures.iter().zip(SLOTS) {
        let Some(tex) = tex else { continue };
        if tex.path.is_empty() { continue; }
        let image = image_reference(doc, seen, &resolve(dir, &tex.path));
        let n = node(&mut t, "ShaderNodeTexImage", [-480.0, y])?;
        set_prop(&mut t, &n, "image", image_value(image));
        if tex.sphere { set_prop(&mut t, &n, "projection", "SPHERE"); }
        if tex.mapped {
            let co = node(&mut t, "ShaderNodeTexCoord", [-880.0, y])?;
            let map = node(&mut t, "ShaderNodeMapping", [-680.0, y])?;
            set_input(&mut t, &map, "Location", tex.offset)?;
            set_input(&mut t, &map, "Scale", tex.scale)?;
            t.link_named(&co, "UV", &map, "Vector")?;
            t.link_named(&map, "Vector", &n, "Vector")?;
        }
        let taken = |t: &NodeTree, key: &str| t.nodes.get(&b).and_then(|x| x.input_index(key)).is_some_and(|i| t.source(&b, i).is_some());
        if socket == "Normal" {
            let nm = node(&mut t, "ShaderNodeNormalMap", [-200.0, y])?;
            set_input(&mut t, &nm, "Strength", tex.bump)?;
            t.link_named(&n, "Color", &nm, "Color")?;
            t.link_named(&nm, "Normal", &b, "Normal")?;
        } else if !taken(&t, socket) {
            t.link_named(&n, if socket == "Alpha" { "Alpha" } else { "Color" }, &b, socket)?;
        }
        y -= 300.0;
    }
    if let Some(mat) = doc.materials.get_mut(id) {
        mat.tree = t;
        mat.props.set_raw("diffuse_color", base);
        mat.props.set_raw("metallic", metallic);
        mat.props.set_raw("roughness", roughness);
    }
    Ok(id)
}
