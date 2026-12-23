//! What Blender 5.2 makes of files from older versions, seen by opening such files in it: settings that did not exist yet, and nodes that have
//! changed their sockets or type since.
use std::collections::HashMap;
use xen_core::{nodes::Socket, *};

fn ids<T>(p: &Pool<T>) -> Vec<Id<T>> { p.iter().map(|x| x.0).collect() }
fn settings(d: &mut Document, v: i64) {
    let f = |b: &mut PropBag, k: &str, x: PropValue| if !b.values.contains_key(k) { b.set_raw(k, x); }; let yes = || PropValue::Bool(true); let no = || PropValue::Bool(false); let word = |s: &str| PropValue::Str(s.into());
    if v < 502 {
        for (k, p) in [("RenderSettings", "save_output"), ("RenderSettings", "use_texture_cache"), ("ImageFormatSettings", "use_exr_interleave")] { if let Some(b) = d.scene.settings.get_mut(k) { f(b, p, yes()); } }
        for i in ids(&d.curves) { let Some(c) = d.curves.get_mut(i) else { continue }; if c.props.schema == "types/Curve" { f(&mut c.props, "fill_rule", word("EVEN_ODD")); f(&mut c.props, "fill_solver", word("SWEEP_LINE")); } }
    }
    if v < 500 {
        for i in ids(&d.materials) { let Some(m) = d.materials.get_mut(i) else { continue }; m.props.set_raw("use_backface_culling_lightprobe_volume", false); }
        for i in ids(&d.objects) { let Some(o) = d.objects.get_mut(i) else { continue };
            let (on, rate) = (o.props.values.get("cycles.use_adaptive_subdivision").and_then(|x| x.as_bool()), o.props.values.get("cycles.dicing_rate").and_then(|x| x.as_f64()));
            if let Some(m) = o.modifiers.iter_mut().rfind(|m| m.kind == "SUBSURF") { if on == Some(true) { m.props.set_raw("use_adaptive_subdivision", true); } if let Some(r) = rate { m.props.set_raw("adaptive_pixel_size", r); } }
        }
    }
    if v < 402 { for i in ids(&d.materials) { let Some(m) = d.materials.get_mut(i) else { continue }; m.props.set_raw("use_transparent_shadow", m.props.values.get("cycles.use_transparent_shadow").and_then(|x| x.as_bool()).unwrap_or(true)); } for i in ids(&d.worlds) { let Some(w) = d.worlds.get_mut(i) else { continue }; w.props.set_raw("sun_shadow_jitter_overblur", 0.0); } }
    if v < 401 { for i in ids(&d.materials) { let Some(m) = d.materials.get_mut(i) else { continue }; if let Some(i) = m.props.values.get("cycles.displacement_method").and_then(|x| x.as_i64()) { m.props.set_raw("displacement_method", ["BUMP", "DISPLACEMENT", "BOTH"][i.clamp(0, 2) as usize]); } } }
    if v < 400 { for i in ids(&d.lights) { let Some(l) = d.lights.get_mut(i) else { continue }; l.props.set_raw("use_soft_falloff", true); } if let Some(c) = d.scene.settings.get_mut("CyclesRenderSettings") { f(c, "use_light_tree", no()); } }
    if v < 306 { for i in ids(&d.objects) { let Some(o) = d.objects.get_mut(i) else { continue }; o.props.set_raw("use_simulation_cache", true); } }
    if v < 300 && let Some(c) = d.scene.settings.get_mut("CyclesRenderSettings") { for k in ["use_adaptive_sampling", "use_preview_adaptive_sampling"] { f(c, k, no()); } }
}

const SPLIT: [(&str, &str, &str); 6] = [("ShaderNodeSeparateRGB", "ShaderNodeSeparateColor", "RGB"), ("ShaderNodeCombineRGB", "ShaderNodeCombineColor", "RGB"), ("ShaderNodeSeparateHSV", "ShaderNodeSeparateColor", "HSV"), ("ShaderNodeCombineHSV", "ShaderNodeCombineColor", "HSV"), ("ShaderNodeBsdfGlossy", "ShaderNodeBsdfAnisotropic", ""), ("ShaderNodeBsdfVelvet", "ShaderNodeBsdfSheen", "")];
/// Sockets by the name they had and the name they have.
fn renamed(kind: &str, out: bool, id: &str) -> Option<&'static str> {
    Some(match (kind, id) {
        ("ShaderNodeSeparateColor", "Image" | "Color") if !out => "Color", ("ShaderNodeCombineColor", "Image") if out => "Color", ("ShaderNodeSeparateColor" | "ShaderNodeCombineColor", "R" | "H") => "Red", ("ShaderNodeSeparateColor" | "ShaderNodeCombineColor", "G" | "S") => "Green", ("ShaderNodeSeparateColor" | "ShaderNodeCombineColor", "B" | "V") => "Blue",
        ("ShaderNodeBsdfPrincipled", i) if !out => match i { "Subsurface" => "Subsurface Weight", "Specular" => "Specular IOR Level", "Clearcoat" => "Coat Weight", "Clearcoat Roughness" => "Coat Roughness", "Clearcoat Normal" => "Coat Normal", "Transmission" => "Transmission Weight", "Sheen" => "Sheen Weight", "Emission" => "Emission Color", _ => return None },
        ("ShaderNodeMix", i) => match (i, out) { ("Fac", false) => "Factor_Float", ("Color1", false) => "A_Color", ("Color2", false) => "B_Color", ("Color", true) => "Result_Color", _ => return None },
        ("ShaderNodeBsdfSheen", "Sigma") => "Roughness", ("ShaderNodeTexNoise", "Fac") if out => "Fac", _ => return None,
    })
}
fn tree(t: &mut NodeTree, v: i64, what: &str, notes: &mut Vec<String>) -> Vec<(String, HashMap<usize, usize>)> {
    let mut moved: Vec<(String, HashMap<usize, usize>, HashMap<usize, usize>)> = vec![]; let linked: std::collections::HashSet<(String, usize)> = t.links.iter().map(|l| (l.to_node.clone(), l.to_socket)).collect(); let mut noises = vec![];
    for (name, n) in t.nodes.iter_mut() {
        let table = n.props.schema.split('/').next().unwrap_or("shader_nodes").to_string(); let was = n.idname.clone(); if table == "compositor_nodes" { continue; }
        let value = |id: &str| n.inputs.iter().position(|s| s.identifier == id).filter(|i| !linked.contains(&(name.clone(), *i))).map(|i| n.inputs[i].default.clone()); let one = |id: &str| value(id).and_then(|x| x.as_f64());
        let mut set: Vec<(&str, PropValue)> = vec![];
        if v < 400 && was == "ShaderNodeBsdfPrincipled" && value("Coat Weight").is_none() {
            // The strength of subsurface scattering used to scale its radius.
            if let Some(s) = one("Subsurface").filter(|s| *s > 0.0) { set.push(("Subsurface Weight", 1.0.into())); set.push(("Subsurface Scale", s.into())); if value("Subsurface Color") != value("Base Color") { notes.push(format!("{what}, node '{name}': its subsurface colour is dropped, as Blender has none any more")); } }
            let base = value("Base Color").and_then(|x| x.as_floats().map(|f| f.to_vec())); let t = one("Specular Tint").unwrap_or(0.0); set.push(("Specular Tint", PropValue::Floats(match &base { Some(b) if t > 0.0 => (0..4).map(|i| if i == 3 { 1.0 } else { 1.0 + (b[i] - 1.0) * t }).collect(), _ => vec![1.0; 4] }))); set.push(("Sheen Tint", PropValue::Floats(vec![1.0; 4])));
        }
        let musgrave = was == "ShaderNodeTexMusgrave";
        if let Some((_, new, mode)) = SPLIT.iter().find(|s| s.0 == was && (v < 400 || !s.2.is_empty())) { n.idname = new.to_string(); n.props = PropBag { schema: format!("{table}/{new}"), values: n.props.values.clone() }; if !mode.is_empty() { n.props.set_raw("mode", *mode); } }
        else if was == "ShaderNodeMixRGB" { n.idname = "ShaderNodeMix".into(); let mut b = PropBag::new(format!("{table}/ShaderNodeMix")); b.set_raw("data_type", "RGBA"); b.set_raw("blend_type", n.props.str("blend_type").to_string()); b.set_raw("clamp_result", n.props.bool("use_clamp")); b.set_raw("clamp_factor", true); n.props = b; }
        else if musgrave {
            let kind = match n.props.str("musgrave_type") { "" => "FBM", k => k }.to_string(); let dims = match n.props.str("musgrave_dimensions") { "" => "3D", k => k }.to_string(); n.idname = "ShaderNodeTexNoise".into(); let mut b = PropBag::new(format!("{table}/ShaderNodeTexNoise")); b.set_raw("noise_type", kind); b.set_raw("noise_dimensions", dims); b.set_raw("normalize", false); n.props = b;
            let (d, dim, lac) = (one("Detail"), one("Dimension"), one("Lacunarity")); if let Some(d) = d { set.push(("Detail", (d - 1.0).max(0.0).into())); } if let (Some(a), Some(l)) = (dim, lac) { set.push(("Roughness", l.max(1e-5).powf(-a).into())); } if d.is_none() || dim.is_none() || lac.is_none() { noises.push(name.clone()); }
        }
        let def = [table.as_str(), "shader_nodes", "geometry_nodes"].iter().find_map(|t| schema::type_def(&format!("{t}/{}", n.idname))); let Some(def) = def.filter(|_| n.group.is_none() && !n.idname.ends_with("NodeGroup")) else { continue };
        let side = |old: &[Socket], def: &[schema::SocketDef], out: bool| -> (Vec<Socket>, HashMap<usize, usize>) {
            let place: Vec<Option<usize>> = old.iter().map(|s| { let id = renamed(&n.idname, out, &s.identifier).unwrap_or(&s.identifier); def.iter().position(|d| d.identifier == id) }).collect();
            // What geometry nodes have beyond their tables are items of their own; a shader node's have gone.
            let mut o: Vec<(Socket, Option<usize>)> = def.iter().enumerate().map(|(k, d)| { let from = place.iter().position(|p| *p == Some(k)); let mut s = Socket { name: d.name.clone(), identifier: d.identifier.clone(), kind: d.kind.clone(), default: d.default.clone(), hide_value: d.hide_value }; if let Some(i) = from && old[i].kind == s.kind { s.default = old[i].default.clone(); } (s, from) }).collect();
            if table == "geometry_nodes" && !n.idname.starts_with("ShaderNode") { for (i, s) in old.iter().enumerate() { if place[i].is_none() { let at = o.iter().position(|x| x.1 == Some(i.wrapping_sub(1))).map_or(o.len(), |k| k + 1); o.insert(at, (s.clone(), Some(i))); } } }
            let m = o.iter().enumerate().filter_map(|(k, x)| Some((x.1?, k))).collect(); (o.into_iter().map(|x| x.0).collect(), m)
        };
        let ((mut inputs, a), (outputs, b)) = (side(&n.inputs, &def.inputs, false), side(&n.outputs, &def.outputs, true)); for (id, x) in set { if let Some(s) = inputs.iter_mut().find(|s| s.identifier == id) { s.default = x; } }
        if inputs.len() == n.inputs.len() && outputs.len() == n.outputs.len() && a.iter().chain(&b).all(|(x, y)| x == y) { for (s, o) in n.inputs.iter_mut().zip(inputs) { s.name = o.name; s.default = o.default; s.identifier = o.identifier; s.hide_value = o.hide_value; } for (s, o) in n.outputs.iter_mut().zip(outputs) { s.name = o.name; s.identifier = o.identifier; } }
        else { n.inputs = inputs; n.outputs = outputs; moved.push((name.clone(), a, b)); }
    }
    for n in noises { notes.push(format!("{what}, node '{n}': its detail, dimension or lacunarity is linked, which the Noise Texture that replaces a Musgrave Texture reads differently")); }
    let find = |n: &str| moved.iter().find(|m| m.0 == n); let mut lost = false;
    t.links.retain_mut(|l| { let a = find(&l.from_node).map_or(Some(l.from_socket), |m| m.2.get(&l.from_socket).copied()); let b = find(&l.to_node).map_or(Some(l.to_socket), |m| m.1.get(&l.to_socket).copied()); match (a, b) { (Some(a), Some(b)) => { l.from_socket = a; l.to_socket = b; true } _ => { lost = true; false } } });
    if lost { notes.push(format!("{what}: links to sockets that Blender no longer has are dropped")); }
    moved.into_iter().map(|m| (m.0, m.1)).collect()
}
/// `nodes["Name"].inputs[7]` in animation paths, where that socket is another one now.
fn path(p: &mut String, moved: &[(String, HashMap<usize, usize>)]) {
    for (n, m) in moved { let head = format!("nodes[\"{}\"].inputs[", n.replace('\\', "\\\\").replace('"', "\\\"")); if let Some(i) = p.find(&head) { let a = i + head.len(); if let Some(e) = p[a..].find(']') && let Ok(k) = p[a..a + e].parse::<usize>() && let Some(j) = m.get(&k) { p.replace_range(a..a + e, &j.to_string()); } } }
}
pub fn update(d: &mut Document, v: i64, notes: &mut Vec<String>) {
    settings(d, v); let mut acts: HashMap<Id<Action>, Vec<(String, HashMap<usize, usize>)>> = HashMap::new();
    let mut one = |t: &mut NodeTree, a: &mut AnimData, what: String| { let m = tree(t, v, &what, notes); if m.is_empty() { return; } for x in &mut a.drivers { path(&mut x.data_path, &m); } if let Some(i) = a.action { acts.entry(i).or_insert(m); } };
    for i in ids(&d.materials) { let Some(x) = d.materials.get_mut(i) else { continue }; one(&mut x.tree, &mut x.anim, format!("material '{}'", x.name)); } for i in ids(&d.worlds) { let Some(x) = d.worlds.get_mut(i) else { continue }; one(&mut x.tree, &mut x.anim, format!("world '{}'", x.name)); }
    for i in ids(&d.lights) { let Some(x) = d.lights.get_mut(i) else { continue }; one(&mut x.tree, &mut x.anim, format!("light '{}'", x.name)); } for i in ids(&d.node_groups) { let Some(x) = d.node_groups.get_mut(i) else { continue }; one(&mut x.tree, &mut x.anim, format!("node group '{}'", x.name)); }
    for (i, m) in acts { if let Some(a) = d.actions.get_mut(i) { for c in &mut a.curves { path(&mut c.data_path, &m); } } }
}
