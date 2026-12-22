//! Node trees: shader and geometry.
use crate::{file::*, load::*, map};
use std::collections::HashMap;
use xen_core::{nodes::Socket, *};

/// "NodeSocketFloatFactor" -> VALUE.
fn socket_kind(idname: &str) -> &'static str {
    let s = idname.strip_prefix("NodeSocket").unwrap_or(idname);
    for (p, k) in [("IntVector", "INT_VECTOR"), ("Int", "INT"), ("Float", "VALUE"), ("Bool", "BOOLEAN"), ("Vector", "VECTOR"), ("Rotation", "ROTATION"), ("Matrix", "MATRIX"), ("Color", "RGBA"), ("Shader", "SHADER"), ("String", "STRING"), ("Object", "OBJECT"), ("Image", "IMAGE"), ("Geometry", "GEOMETRY"), ("Collection", "COLLECTION"), ("Texture", "TEXTURE"), ("Material", "MATERIAL"), ("Menu", "MENU"), ("Bundle", "BUNDLE"), ("Closure", "CLOSURE"), ("Virtual", "CUSTOM"), ("Font", "FONT")] { if s.starts_with(p) { return k; } }
    "CUSTOM"
}

impl<'a> Loader<'a> {
    fn socket_value(&self, kind: &str, d: Option<View<'a>>, menu: &dyn Fn(i64) -> Option<String>, what: &str) -> PropValue {
        let Some(d) = d else { return PropValue::None };
        match kind {
            "VALUE" => PropValue::Float(d.f32("value") as f64), "INT" => PropValue::Int(d.int("value")), "BOOLEAN" => PropValue::Bool(d.int("value") != 0), "STRING" => PropValue::Str(d.str("value")),
            "VECTOR" => { let n = if d.has("dimensions") { d.int("dimensions").clamp(2, 4) as usize } else { 3 }; PropValue::Floats((0..n).filter_map(|i| d.num("value", i)).collect()) }
            "INT_VECTOR" => { let n = if d.has("dimensions") { d.int("dimensions").clamp(2, 4) as usize } else { 3 }; PropValue::Floats((0..n).filter_map(|i| d.num("value", i)).collect()) }
            "RGBA" => d.floats::<4>("value").into(), "ROTATION" => d.floats::<3>("value_euler").into(),
            "MENU" => match menu(d.int("value")) { Some(s) => PropValue::Str(s), None => { self.note(format!("{what}: menu value {} has no known name", d.int("value"))); PropValue::Int(d.int("value")) } },
            _ if d.ptr("value") != 0 => self.data_ref(d.owner, d.ptr("value")).map(PropValue::Ref).unwrap_or_else(|| { self.note(format!("{what} uses a datablock that is not imported")); PropValue::None }),
            _ => PropValue::None,
        }
    }
    /// The names of a group's menu input come from the Menu Switch it feeds.
    pub fn menu_items(&self, tree: &View<'a>, input: &str, depth: u32) -> Option<HashMap<i64, String>> {
        if depth > 16 { return None; }
        let links = tree.list("links").ok()?; let mut from: Vec<u64> = vec![];
        for n in tree.list("nodes").ok()? { if n.str("idname") == "NodeGroupInput" { for s in n.list("outputs").ok()? { if s.str("identifier") == input { from.push(self.address(&s)); } } } }
        let mut k = 0;
        while let Some(&s) = from.get(k) {
            k += 1; if k > 256 { return None; }
            for l in links.iter().filter(|l| l.ptr("fromsock") == s) {
                let (Some(n), Some(t)) = (l.to("tonode"), l.to("tosock")) else { continue };
                match n.str("idname").as_str() {
                    "GeometryNodeMenuSwitch" if map::name_of("parts/NodeSocket", "type", t.int("type")) == "MENU" => return self.switch_items(&n),
                    "NodeReroute" => if let Some(o) = n.list("outputs").ok()?.first() { let a = self.address(o); if !from.contains(&a) { from.push(a); } },
                    "GeometryNodeGroup" | "ShaderNodeGroup" => if let Some(r) = n.to("id").and_then(|g| self.menu_items(&g, &t.str("identifier"), depth + 1)) { return Some(r); },
                    _ => {}
                }
            }
        }
        None
    }
    fn switch_items(&self, n: &View<'a>) -> Option<HashMap<i64, String>> { let d = n.sub("storage>enum_definition").or_else(|| n.to("storage")?.sub("enum_definition"))?; Some(d.array("items_array", usize::try_from(d.int("items_num")).ok()?).ok()?.iter().map(|i| (i.int("identifier"), i.str("name"))).collect()) }
    fn address(&self, v: &View) -> u64 { self.f.blocks[v.block as usize].old }

    /// The tree, and the kinds of nodes in it that Blender 5.2's tables do not have.
    pub fn tree(&self, t: &View<'a>, what: &str) -> Result<(NodeTree, Vec<String>)> {
        let geometry = t.str("idname") == "GeometryNodeTree" || t.int("type") == 3; let mut o = NodeTree::default(); let mut unknown = vec![];
        let mut sockets: HashMap<u64, usize> = HashMap::new(); let mut names: HashMap<u64, String> = HashMap::new();
        for n in t.list("nodes")? {
            let (idname, name) = (n.str("idname"), n.str("name")); let w = format!("{what}, node '{name}'");
            let table = [if geometry { "geometry_nodes" } else { "shader_nodes" }, "shader_nodes", "geometry_nodes"].into_iter().find(|t| schema::type_def(&format!("{t}/{idname}")).is_some());
            if table.is_none() { self.note(format!("{w} has the type {idname}, which Xen3D does not know: only its sockets are imported")); unknown.push(idname.clone()); }
            let mut props = PropBag::new(format!("{}/{idname}", table.unwrap_or("shader_nodes"))); let key = props.schema.clone(); self.fill(&mut props, &n, &w); self.node_storage(&n, &idname, &mut props, &w)?;
            let items = if idname == "GeometryNodeMenuSwitch" { self.switch_items(&n) } else { None }; let group = match self.data_ref(n.owner, n.ptr("id")) { Some(DataRef::NodeGroup(g)) => Some(g), _ => None };
            if idname.ends_with("NodeGroup") && group.is_none() { self.note(format!("{w} has no node group in this file")); }
            let mut side = |list: &str| -> Result<Vec<Socket>> {
                n.list(list)?.iter().enumerate().map(|(i, s)| {
                    sockets.insert(self.address(s), i); let id = s.str("identifier"); let mut kind = map::name_of("parts/NodeSocket", "type", s.int("type")); if kind.is_empty() { kind = "CUSTOM"; }
                    let menu = |v: i64| -> Option<String> {
                        if let Some(x) = &items { return x.get(&v).cloned(); }
                        let fixed = map::name_of(&key, &format!("menu:{id}"), v); if !fixed.is_empty() { return Some(fixed.into()); }
                        if group.is_some() { return self.menu_items(&n.to("id")?, &id, 0)?.get(&v).cloned(); } None
                    };
                    // An output's menu value means nothing; an unset menu inside a group is 0.
                    let default = if kind == "MENU" && (list == "outputs" || menu(s.to("default_value").map_or(0, |d| d.int("value"))).is_none() && s.to("default_value").is_some_and(|d| d.int("value") == 0)) { PropValue::Str(String::new()) } else { self.socket_value(kind, s.to("default_value"), &menu, &format!("{w}, socket '{}'", s.str("name"))) };
                    Ok(Socket { name: s.str("name"), identifier: id, kind: kind.into(), default, hide_value: map::flag(s, "NodeSocket", "hide_value") })
                }).collect()
            };
            let (inputs, outputs) = (side("inputs")?, side("outputs")?);
            if map::flag(&n, "ActiveNode", "active") { o.active = Some(name.clone()); }
            names.insert(self.address(&n), name.clone());
            let node = Node { label: n.str("label"), location: n.opt_floats("location").unwrap_or([n.f32("locx"), n.f32("locy")]), mute: map::flag(&n, "Node", "mute"), inputs, outputs, props, group, idname };
            if o.nodes.insert(name.clone(), node).is_some() { return Err(invalid(format!("{what} has two nodes named '{name}'"))); }
        }
        for l in t.list("links")? {
            let (Some(a), Some(b)) = (names.get(&l.ptr("fromnode")), names.get(&l.ptr("tonode"))) else { self.note(format!("{what}: a link to a missing node is dropped")); continue };
            let (Some(&i), Some(&j)) = (sockets.get(&l.ptr("fromsock")), sockets.get(&l.ptr("tosock"))) else { self.note(format!("{what}: a link to a missing socket is dropped")); continue };
            if map::flag(&l, "Link", "is_muted") { self.note(format!("{what}: a muted link is dropped")); continue; }
            o.links.push(Link { from_node: a.clone(), from_socket: i, to_node: b.clone(), to_socket: j });
        }
        if let Some(l) = o.links.iter().find(|l| l.from_socket >= o.nodes[&l.from_node].outputs.len() || l.to_socket >= o.nodes[&l.to_node].inputs.len()) { return Err(invalid(format!("{what}: a link between '{}' and '{}' has its ends swapped", l.from_node, l.to_node))); }
        Ok((o, unknown))
    }
    fn node_storage(&self, n: &View<'a>, idname: &str, props: &mut PropBag, what: &str) -> Result<()> {
        let Some(s) = n.to("storage") else { return Ok(()) };
        match s.kind() {
            "ColorBand" => {
                let k = |p, f| map::name_of("parts/ColorRamp", p, s.int(f)).to_string();
                let stops = (0..s.int("tot").clamp(0, 32)).filter_map(|i| s.sub(&format!("data[{i}]"))).map(|c| ColorStop { position: c.f32("pos"), color: [c.f32("r"), c.f32("g"), c.f32("b"), c.f32("a")] }).collect();
                props.set_raw("color_ramp", PropValue::Ramp(ColorRamp { stops, interpolation: k("interpolation", "ipotype"), color_mode: k("color_mode", "color_mode"), hue_interpolation: k("hue_interpolation", "ipotype_hue") }));
            }
            "CurveMapping" => props.set_raw("mapping", PropValue::Curves(self.curve_mapping(&s)?)),
            "NodeImageLayer" | "NodeShaderScript" | "NodeScript" => self.note(format!("{what}: script code is not imported")),
            _ => {}
        }
        // Panels of old texture nodes: usually untouched.
        for (part, field) in [("TexMapping", "base.tex_mapping"), ("ColorMapping", "base.color_mapping")] {
            let Some(m) = s.sub(field).or_else(|| s.sub(&field[5..])) else { continue };
            let plain = if part == "TexMapping" { m.floats::<3>("loc") == [0.0; 3] && m.floats::<3>("rot") == [0.0; 3] && m.floats::<3>("size") == [1.0; 3] && m.floats::<3>("projx").map(|x| x as i32) == [1, 0, 0] && m.int("projy") == 2 && m.int("projz") == 3 && m.int("mapping") == 0 && m.int("flag") & 3 == 0 }
                else { m.f32("bright") == 1.0 && m.f32("contrast") == 1.0 && m.f32("saturation") == 1.0 && m.int("flag") & 1 == 0 && m.f32("blend_factor") == 0.0 };
            if !plain { let mut b = PropBag::new(""); self.fill_as(&format!("parts/{part}"), &mut b, &m, what); for (k, v) in b.values { props.set_raw(&format!("{}.{k}", if part == "TexMapping" { "texture_mapping" } else { "color_mapping" }), v); } self.note(format!("{what}: its {part} panel is changed; kept as raw properties, which renderers here ignore")); }
        }
        if let Some(u) = s.sub("iuser").filter(|_| matches!(self.f.find(n.owner, n.ptr("id")).and_then(|b| self.f.view(b).ok()), Some(i) if i.kind() == "Image" && matches!(i.int("source"), 2 | 3))) { let mut b = PropBag::new(""); self.fill_as("parts/ImageUser", &mut b, &u, what); for (k, v) in b.values { props.set_raw(&format!("image_user.{k}"), v); } }
        if idname == "GeometryNodeMenuSwitch" && let Some(i) = self.switch_items(n) { let mut i: Vec<_> = i.into_iter().collect(); i.sort(); props.set_raw("enum_items", PropValue::Strs(i.into_iter().map(|x| x.1).collect())); }
        if s.has("vector") && s.has("dimensions") { let v: [f32; 4] = s.floats("vector"); props.set_raw("vector", PropValue::Floats(v[..s.int("dimensions").clamp(2, 4) as usize].iter().map(|x| *x as f64).collect())); }
        if s.has("output_node_id") { props.set_raw("output_node_id", PropValue::Int(s.int("output_node_id"))); }
        Ok(())
    }

    pub fn node_group(&self, t: &View<'a>) -> Result<NodeGroup> {
        let name = t.id_name(); let what = format!("node group '{name}'"); let (tree, _) = self.tree(t, &what)?; let (mut inputs, mut outputs) = (vec![], vec![]);
        if t.ptr("adt") != 0 && (t.ptr("adt>action") != 0 || t.ptr("adt>drivers.first") != 0) { self.note(format!("{what}: animation of a node group is not imported")); }
        if let Some(root) = t.sub("tree_interface.root_panel") { self.interface(t, &root, 0, &what, &mut inputs, &mut outputs)?; }
        // Before 4.0 the interface was two socket lists.
        if inputs.is_empty() && outputs.is_empty() && self.f.version < 400 {
            for (list, o) in [("inputs", &mut inputs), ("outputs", &mut outputs)] { for s in t.list(list)? { let kind = map::name_of("parts/NodeSocket", "type", s.int("type")); o.push(Socket { name: s.str("name"), identifier: s.str("identifier"), kind: kind.into(), default: self.socket_value(kind, s.to("default_value"), &|_| None, &what), hide_value: map::flag(&s, "NodeSocket", "hide_value") }); } }
        }
        Ok(NodeGroup { interface: Default::default(), kind: if t.str("idname") == "GeometryNodeTree" { "GeometryNodeTree" } else { "ShaderNodeTree" }.into(), tree, inputs, outputs, anim: AnimData::default(), custom: self.custom(t, "id.properties"), name })
    }
    fn interface(&self, t: &View<'a>, panel: &View<'a>, depth: u32, what: &str, inputs: &mut Vec<Socket>, outputs: &mut Vec<Socket>) -> Result<()> {
        if depth > 32 { return Err(invalid(format!("the interface panels of {what} nest too deeply"))); }
        for p in panel.ptrs("items_array", usize::try_from(panel.int("items_num")).unwrap_or(0))? {
            let i = t.follow(p).ok_or_else(|| invalid(format!("an interface item of {what} is missing")))?;
            if i.kind() == "bNodeTreeInterfacePanel" { self.interface(t, &i, depth + 1, what, inputs, outputs)?; continue; }
            let (id, kind) = (i.str("identifier"), socket_kind(&i.str("socket_type"))); let flag = i.int("flag");
            let menu = |v: i64| self.menu_items(t, &id, 0)?.get(&v).cloned();
            let default = if kind == "MENU" && menu(i.int("socket_data>value")).is_none() && i.int("socket_data>value") <= 0 { PropValue::Str(String::new()) } else { self.socket_value(kind, i.to("socket_data"), &menu, &format!("{what}, socket '{}'", i.str("name"))) };
            let s = Socket { name: i.str("name"), kind: kind.into(), default, hide_value: map::flag(&i, "InterfaceSocket", "hide_value"), identifier: id };
            if flag & 1 != 0 { inputs.push(s.clone()); }
            if flag & 2 != 0 { outputs.push(s); }
        }
        Ok(())
    }
}
