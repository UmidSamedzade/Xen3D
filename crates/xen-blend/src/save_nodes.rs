//! Node trees and group interfaces for save.rs.
use crate::{arena::*, map, save::Writer};
use std::collections::HashMap;
use xen_core::{nodes::Socket, *};

fn socket_type(kind: &str) -> Option<&'static str> {
    Some(match kind { "VALUE" => "NodeSocketFloat", "INT" => "NodeSocketInt", "BOOLEAN" => "NodeSocketBool", "VECTOR" => "NodeSocketVector", "ROTATION" => "NodeSocketRotation", "MATRIX" => "NodeSocketMatrix", "RGBA" => "NodeSocketColor", "SHADER" => "NodeSocketShader", "STRING" => "NodeSocketString", "OBJECT" => "NodeSocketObject", "IMAGE" => "NodeSocketImage",
        "GEOMETRY" => "NodeSocketGeometry", "COLLECTION" => "NodeSocketCollection", "TEXTURE" => "NodeSocketTexture", "MATERIAL" => "NodeSocketMaterial", "MENU" => "NodeSocketMenu", "BUNDLE" => "NodeSocketBundle", "CLOSURE" => "NodeSocketClosure", "FONT" => "NodeSocketFont", "INT_VECTOR" => "NodeSocketIntVector2D", "CUSTOM" => "NodeSocketVirtual", _ => return None })
}
fn value_struct(kind: &str) -> Option<&'static str> {
    Some(match kind { "VALUE" => "bNodeSocketValueFloat", "INT" => "bNodeSocketValueInt", "BOOLEAN" => "bNodeSocketValueBoolean", "VECTOR" => "bNodeSocketValueVector", "ROTATION" => "bNodeSocketValueRotation", "RGBA" => "bNodeSocketValueRGBA", "STRING" => "bNodeSocketValueString", "OBJECT" => "bNodeSocketValueObject", "IMAGE" => "bNodeSocketValueImage", "COLLECTION" => "bNodeSocketValueCollection", "TEXTURE" => "bNodeSocketValueTexture", "MATERIAL" => "bNodeSocketValueMaterial", "MENU" => "bNodeSocketValueMenu", _ => return None })
}
/// A Menu Switch's choices: number and name. The numbers are those of the sockets that belong to them.
fn switch_items(n: &Node) -> Vec<(i64, String)> {
    let Some(PropValue::Strs(names)) = n.props.values.get("enum_items") else { return vec![(0, "A".into()), (1, "B".into())] }; let ids: Vec<i64> = n.inputs.iter().filter_map(|s| s.identifier.strip_prefix("Item_")?.parse().ok()).collect();
    names.iter().enumerate().map(|(i, s)| (if ids.len() == names.len() { ids[i] } else { i as i64 }, s.clone())).collect()
}

impl<'a> Writer<'a> {
    pub fn ramp(&self, w: &mut Arena, a: At, r: &ColorRamp) {
        for (k, v) in [("interpolation", &r.interpolation), ("color_mode", &r.color_mode), ("hue_interpolation", &r.hue_interpolation)] { if map::value_of("parts/ColorRamp", k, v).is_some() { map::write_one(w, a, "parts/ColorRamp", k, v.as_str()); } }
        let n = r.stops.len().min(32); if r.stops.len() > 32 { self.note("a colour ramp has more than 32 stops: the others are not written"); } w.int(a, "tot", n as i64);
        for (i, s) in r.stops.iter().take(32).enumerate() { for (k, v) in [("pos", s.position), ("r", s.color[0]), ("g", s.color[1]), ("b", s.color[2]), ("a", s.color[3])] { w.f32s(a, &format!("data[{i}].{k}"), &[v]); } }
    }
    pub fn curves(&self, w: &mut Arena<'a>, a: At, c: &CurveMap) {
        map::write_one(w, a, "parts/CurveMapping", "use_clip", c.use_clip); if map::value_of("parts/CurveMapping", "extend", &c.extend).is_some() { map::write_one(w, a, "parts/CurveMapping", "extend", c.extend.as_str()); }
        for (k, v) in [("clipr.xmin", c.clip_min[0]), ("clipr.ymin", c.clip_min[1]), ("clipr.xmax", c.clip_max[0]), ("clipr.ymax", c.clip_max[1])] { w.f32s(a, k, &[v]); }
        for (i, p) in c.curves.iter().take(4).enumerate() {
            let b = w.many("CurveMapPoint", p.len()); for (j, q) in p.iter().enumerate() { let x = w.nth(b, j); w.f32s(x, "x", &[q.x]); w.f32s(x, "y", &[q.y]); if map::value_of("parts/CurveMapPoint", "handle_type", &q.handle).is_some() { map::write_one(w, x, "parts/CurveMapPoint", "handle_type", q.handle.as_str()); } }
            w.link(a, &format!("cm[{i}].curve"), b); w.int(a, &format!("cm[{i}].totpoint"), p.len() as i64); w.ptr(a, &format!("cm[{i}].table"), 0); w.ptr(a, &format!("cm[{i}].premultable"), 0);
        }
    }
    /// The choices behind a group's menu input: those of the Menu Switch that it feeds.
    fn menu_of(&self, t: &NodeTree, input: &str, depth: u32) -> Option<Vec<(i64, String)>> {
        if depth > 16 { return None; } let mut from: Vec<(&str, usize)> = t.nodes.iter().filter(|(_, n)| n.idname == "NodeGroupInput").flat_map(|(k, n)| n.outputs.iter().enumerate().filter(|(_, s)| s.identifier == input).map(move |(i, _)| (k.as_str(), i))).collect(); let mut k = 0;
        while let Some(&(node, i)) = from.get(k) {
            k += 1; if k > 256 { return None; }
            for l in t.links.iter().filter(|l| l.from_node == node && l.from_socket == i) {
                let Some(n) = t.nodes.get(&l.to_node) else { continue }; let Some(s) = n.inputs.get(l.to_socket) else { continue };
                match n.idname.as_str() { "GeometryNodeMenuSwitch" if s.kind == "MENU" => return Some(switch_items(n)), "NodeReroute" => if !from.contains(&(&l.to_node, 0)) { from.push((&l.to_node, 0)); }, _ => if let Some(r) = n.group.and_then(|g| self.menu_of(&self.d.node_groups.get(g)?.tree, &s.identifier, depth + 1)) { return Some(r); } }
            }
        }
        None
    }
    fn value(&self, w: &mut Arena<'a>, a: At, kind: &str, v: &PropValue, menu: &dyn Fn(&str) -> Option<i64>, what: &str) {
        match (kind, v) {
            ("VALUE", v) if v.as_f64().is_some() => w.f32s(a, "value", &[v.as_f64().unwrap_or(0.0) as f32]), ("INT" | "BOOLEAN", v) if v.as_i64().is_some() => w.int(a, "value", v.as_i64().unwrap_or(0)),
            ("STRING", PropValue::Str(s)) => if !w.str(a, "value", s) { self.note(format!("{what}: a text is too long and was cut")); }, ("VECTOR" | "INT_VECTOR", PropValue::Floats(f)) => { for (i, x) in f.iter().take(4).enumerate() { w.num(a, "value", i, *x); } if w.has(a, "dimensions") && f.len() > 1 { w.int(a, "dimensions", f.len().min(4) as i64); } }
            ("RGBA", PropValue::Floats(f)) => w.f32s(a, "value", &f.iter().take(4).map(|x| *x as f32).collect::<Vec<_>>()), ("ROTATION", PropValue::Floats(f)) => w.f32s(a, "value_euler", &f.iter().take(3).map(|x| *x as f32).collect::<Vec<_>>()),
            ("MENU", PropValue::Int(i)) => w.int(a, "value", *i), ("MENU", PropValue::Str(s)) => if !s.is_empty() { match menu(s) { Some(i) => w.int(a, "value", i), None => self.note(format!("{what}: the menu choice '{s}' is not known")) } },
            (_, PropValue::Ref(_)) => { let p = self.value_address(v); if !w.ptr(a, "value", p) { self.note(format!("{what}: its default is not written")); } } _ => {}
        }
    }
    fn socket(&self, w: &mut Arena<'a>, s: &Socket, kind: &str, output: bool) -> At {
        let a = w.zero("bNodeSocket"); w.str(a, "identifier", &s.identifier); w.str(a, "name", &s.name); w.str(a, "idname", socket_type(kind).unwrap_or("NodeSocketVirtual")); map::write_one(w, a, "parts/NodeSocket", "type", if map::value_of("parts/NodeSocket", "type", kind).is_some() { kind } else { "CUSTOM" });
        w.int(a, "limit", if output { 4095 } else { 1 }); w.int(a, "in_out", if output { 2 } else { 1 }); if let Some(v) = value_struct(kind) { let v = w.zero(v); if kind == "VALUE" || kind == "VECTOR" { w.f32s(v, "min", &[-10000.0]); w.f32s(v, "max", &[10000.0]); } if kind == "INT" { w.int(v, "min", i32::MIN as i64); w.int(v, "max", i32::MAX as i64); } if kind == "VECTOR" { w.int(v, "dimensions", 3); } w.link(a, "default_value", v); } a
    }
    pub fn tree(&self, w: &mut Arena<'a>, t: At, tree: &'a NodeTree, what: &str) {
        let mut at: HashMap<(&str, bool, usize), At> = HashMap::new(); let mut nodes: HashMap<&str, At> = HashMap::new(); let mut list = vec![];
        for (i, (name, n)) in tree.nodes.iter().enumerate() {
            let key = &n.props.schema; let what = format!("{what}, node '{name}'"); let found = [key.clone(), format!("shader_nodes/{}", n.idname), format!("geometry_nodes/{}", n.idname), format!("compositor_nodes/{}", n.idname)].into_iter().find(|k| LAYOUT.has(k));
            let a = match &found { Some(k) => w.template(k), None => { self.note(format!("{what} has the type {}, which Blender 5.2 does not know", n.idname)); let a = w.zero("bNode"); w.str(a, "idname", &n.idname); a } };
            w.str(a, "name", name); w.str(a, "label", &n.label); w.f32s(a, "location", &n.location); w.int(a, "identifier", i as i64 + 1); w.int(a, "ui_order", i as i64); w.bits(a, "flag", 0, 1, 0);
            map::write_one(w, a, "parts/Node", "mute", n.mute); map::write_one(w, a, "parts/ActiveNode", "active", tree.active.as_deref() == Some(name));
            self.bag(w, a, key, &n.props, &[], &["color_ramp", "mapping", "node_tree", "enum_items", "output_node_id", "vector", "font"], &what); if let Some(g) = n.group { w.ptr(a, "id", self.address(DataRef::NodeGroup(g))); }
            // The compositor's inputs mean this scene when they name none.
            if matches!(n.idname.as_str(), "CompositorNodeRLayers" | "CompositorNodeCryptomatteV2" | "CompositorNodeSwitchView") { let p = self.value_address(&PropValue::Ref(DataRef::Scene)); w.ptr(a, "id", p); }
            self.storage(w, a, n, &what);
            for (path, sockets, output) in [("inputs", &n.inputs, false), ("outputs", &n.outputs, true)] {
                let mut old: Vec<At> = w.items(a, path); let ids: HashMap<String, At> = old.drain(..).map(|s| (w.get_text(s, "identifier"), s)).collect(); let mut l = vec![];
                for (i, s) in sockets.iter().enumerate() {
                    let kind = s.kind.as_str(); let x = match ids.get(&s.identifier) { Some(&x) if map::value_of("parts/NodeSocket", "type", kind) == w.get(x, "type", 0) => { w.str(x, "name", &s.name); x } _ => self.socket(w, s, kind, output) };
                    map::write_one(w, x, "parts/NodeSocket", "hide_value", s.hide_value); w.bits(x, "flag", 0, 1, 0);
                    // The number of axes is part of a socket type's name.
                    if let ("VECTOR" | "INT_VECTOR", Some(f)) = (kind, s.default.as_floats()) { let t = w.get_text(x, "idname"); let stem = t.strip_suffix("2D").or(t.strip_suffix("3D")).or(t.strip_suffix("4D")).unwrap_or(&t); let n = f.len(); let t = if n == 3 && kind == "VECTOR" { stem.to_string() } else { format!("{stem}{n}D") }; if (2..5).contains(&n) { w.str(x, "idname", &t); } }
                    if let Some(v) = w.follow(x, "default_value") {
                        let menu = |m: &str| -> Option<i64> { if n.idname == "GeometryNodeMenuSwitch" { return switch_items(n).iter().find(|x| x.1 == m).map(|x| x.0); } map::value_of(key, &format!("menu:{}", s.identifier), m).or_else(|| self.menu_of(&self.d.node_groups.get(n.group?)?.tree, &s.identifier, 0)?.iter().find(|x| x.1 == m).map(|x| x.0)) };
                        if !(output && kind == "MENU") { self.value(w, v, kind, &s.default, &menu, &format!("{what}, socket '{}'", s.name)); }
                    }
                    at.insert((name, output, i), x); l.push(x);
                }
                w.list(a, path, &l);
            }
            nodes.insert(name, a); list.push(a);
        }
        w.list(t, "nodes", &list); let mut links = vec![]; let mut into: HashMap<(&str, usize), i64> = HashMap::new();
        for l in &tree.links {
            let (Some(&a), Some(&b), Some(&i), Some(&o)) = (nodes.get(l.from_node.as_str()), nodes.get(l.to_node.as_str()), at.get(&(l.from_node.as_str(), true, l.from_socket)), at.get(&(l.to_node.as_str(), false, l.to_socket))) else { self.note(format!("{what}: a link between '{}' and '{}' leads nowhere and is not written", l.from_node, l.to_node)); continue };
            let x = w.zero("bNodeLink"); w.link(x, "fromnode", a); w.link(x, "tonode", b); w.link(x, "fromsock", i); w.link(x, "tosock", o); w.int(x, "flag", 2); let n = into.entry((&l.to_node, l.to_socket)).or_insert(0); w.int(x, "multi_input_socket_index", *n); *n += 1; w.link(o, "link", x); links.push(x);
        }
        w.list(t, "links", &links);
    }
    fn storage(&self, w: &mut Arena<'a>, a: At, n: &Node, what: &str) {
        let v = &n.props.values; if let Some(p @ PropValue::Str(_)) = v.get("font") { let p = self.value_address(p); w.ptr(a, "id", p); }
        let Some(s) = w.follow(a, "storage") else { return };
        match w.kind(s) { "ColorBand" => if let Some(PropValue::Ramp(r)) = v.get("color_ramp") { self.ramp(w, s, r); }, "CurveMapping" => if let Some(PropValue::Curves(c)) = v.get("mapping") { self.curves(w, s, c); }, _ => {} }
        for (field, prefix, part) in [("base.tex_mapping", "texture_mapping", "parts/TexMapping"), ("tex_mapping", "texture_mapping", "parts/TexMapping"), ("base.color_mapping", "color_mapping", "parts/ColorMapping"), ("color_mapping", "color_mapping", "parts/ColorMapping"), ("iuser", "image_user", "parts/ImageUser")] {
            let Some(x) = w.sub(s, field) else { continue }; let mut b = PropBag::new(""); for (k, y) in v { if let Some(k) = k.strip_prefix(prefix).and_then(|k| k.strip_prefix('.')) { b.set_raw(k, y.clone()); } } if !b.values.is_empty() { self.bag(w, x, part, &b, &[], &[], what); }
        }
        if n.idname == "GeometryNodeMenuSwitch" && v.contains_key("enum_items") {
            let l = switch_items(n); let b = w.many("NodeEnumItem", l.len()); for (i, (id, name)) in l.iter().enumerate() { let x = w.nth(b, i); w.str(x, "name", name); w.int(x, "identifier", *id); }
            w.link(s, "enum_definition.items_array", b); w.int(s, "enum_definition.items_num", l.len() as i64); w.int(s, "enum_definition.next_identifier", l.iter().map(|x| x.0).max().unwrap_or(-1) + 1);
        }
        if let Some(PropValue::Floats(f)) = v.get("vector") && w.has(s, "vector") { for (i, x) in f.iter().enumerate() { w.num(s, "vector", i, *x); } if w.has(s, "dimensions") { w.int(s, "dimensions", f.len() as i64); } }
        if let Some(i) = v.get("output_node_id").and_then(|v| v.as_i64()) && w.has(s, "output_node_id") { w.int(s, "output_node_id", i); }
    }
    pub fn interface(&self, w: &mut Arena<'a>, t: At, g: &NodeGroup, what: &str) {
        let mut items = vec![]; let mut next = 0i64;
        for (list, flag) in [(&g.outputs, 2i64), (&g.inputs, 1)] {
            for s in list {
                let name = format!("Interface/{}", socket_type(&s.kind).unwrap_or("")); if !LAYOUT.has(&name) { self.note(format!("{what}: its socket '{}' of kind {} is not written", s.name, s.kind)); continue; }
                let a = w.template(&name); w.str(a, "name", &s.name); w.str(a, "identifier", &s.identifier); w.int(a, "flag", flag); map::write_one(w, a, "parts/InterfaceSocket", "hide_value", s.hide_value); if let Some(i) = s.identifier.rsplit('_').next().and_then(|n| n.parse::<i64>().ok()) { next = next.max(i + 1); }
                let menu = |m: &str| self.menu_of(&g.tree, &s.identifier, 0)?.iter().find(|x| x.1 == m).map(|x| x.0); if let Some(v) = w.follow(a, "socket_data") { self.value(w, v, &s.kind, &s.default, &menu, &format!("{what}, socket '{}'", s.name)); } items.push(w.to(a));
            }
        }
        let p = w.pointers(&items); w.ptr(t, "tree_interface.root_panel.items_array", p); w.int(t, "tree_interface.root_panel.items_num", items.len() as i64); w.int(t, "tree_interface.next_uid", next.max(items.len() as i64));
    }
    /// The inputs of a Geometry Nodes modifier, both as Blender 5.2 keeps them and as older versions read them.
    pub fn nodes_inputs(&self, w: &mut Arena<'a>, m: At, x: &Modifier, g: &NodeGroup, what: &str) {
        let group = |w: &mut Arena<'a>, name: &str| { let a = w.zero("IDProperty"); w.str(a, "name", name); w.int(a, "type", 6); a }; let mut old = vec![]; let mut parts: [Vec<At>; 2] = [vec![], vec![]];
        for (side, list) in [(0, &g.inputs), (1, &g.outputs)] {
            for s in list {
                let id = &s.identifier; let get = |k: &str| x.props.values.get(&format!("{id}{k}")); let mut v = get("").cloned().unwrap_or(s.default.clone()); let mut l: Vec<(String, PropValue)> = vec![]; let field = !matches!(s.kind.as_str(), "GEOMETRY" | "OBJECT" | "COLLECTION" | "IMAGE" | "MATERIAL" | "TEXTURE" | "STRING" | "MENU" | "BUNDLE" | "CLOSURE" | "FONT" | "MATRIX");
                match (s.kind.as_str(), &v) { ("VALUE", v2) if v2.as_f64().is_some() => v = PropValue::Float(v2.as_f64().unwrap_or(0.0)), ("BOOLEAN", v2) if v2.as_bool().is_some() => v = PropValue::Bool(v2.as_bool().unwrap_or(false)), ("INT", v2) if v2.as_i64().is_some() => v = PropValue::Int(v2.as_i64().unwrap_or(0)), ("MENU", PropValue::Str(m)) => v = PropValue::Int(self.menu_of(&g.tree, id, 0).and_then(|l| l.iter().find(|x| x.1 == *m).map(|x| x.0)).unwrap_or(0)), _ => {} }
                let on = get("_use_attribute").and_then(|v| v.as_bool()).unwrap_or(false); let name = get("_attribute_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if side == 0 { if !matches!(s.kind.as_str(), "GEOMETRY" | "MATRIX" | "BUNDLE" | "CLOSURE" | "SHADER") { l.push(("value".into(), v.clone())); old.push((id.clone(), v)); } l.push(("type".into(), PropValue::Int(1 + on as i64))); old.push((format!("{id}_use_attribute"), PropValue::Int(on as i64))); }
                if field { l.push(("attribute_name".into(), PropValue::Str(name.clone()))); old.push((format!("{id}_attribute_name"), PropValue::Str(name))); }
                if side == 1 && !field { continue; } let a = group(w, id); self.idlist(w, a, &l, what); parts[side].push(a);
            }
        }
        let known: Vec<&str> = g.inputs.iter().chain(&g.outputs).map(|s| s.identifier.as_str()).collect(); for k in x.props.values.keys().filter(|k| k.starts_with("Socket_") || k.starts_with("Input_")) { if !known.iter().any(|n| k.as_str() == *n || k.strip_prefix(n).is_some_and(|r| matches!(r, "_use_attribute" | "_attribute_name"))) { self.note(format!("{what}: its group has no input '{k}'")); } }
        let root = group(w, "NodesModifierProperties"); let mut l = vec![]; for (n, p) in ["inputs", "outputs"].iter().zip(&parts) { let a = group(w, n); w.int(a, "len", p.len() as i64); w.list(a, "data.group", p); l.push(a); } l.push(group(w, "panels")); w.int(root, "len", 3); w.list(root, "data.group", &l); w.link(m, "modifier.system_properties", root);
        let a = group(w, "Nodes Modifier Settings"); self.idlist(w, a, &old, what); w.link(m, "settings.properties", a);
    }
}
