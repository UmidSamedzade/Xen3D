//! What sockets a node of a geometry tree has: they follow its settings (schema/geometry_sockets.json), and for zones, bundles, switches and the
//! like the user's items. An item is one text in the node's list property: "id \x1f type \x1f name \x1f key=value ...".
use crate::{nodes::*, value::PropValue};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Default)]
struct Table { keys: BTreeMap<String, Vec<String>>, sockets: BTreeMap<String, BTreeMap<String, (usize, usize)>>, lists: Vec<Vec<Socket>>, multi: std::collections::BTreeSet<(String, String)>, off: Vec<Vec<String>>, menus: BTreeMap<String, Vec<String>> }
static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let j: serde_json::Value = serde_json::from_str(include_str!("../../../schema/geometry_sockets.json")).unwrap_or_default(); let s = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string(); let mut t = Table::default(); let mut many = vec![];
    for l in j["lists"].as_array().into_iter().flatten() {
        let mut m = vec![]; t.off.push(l.as_array().into_iter().flatten().filter(|x| x[4].as_i64() == Some(0)).map(|x| s(&x[1])).collect()); t.lists.push(l.as_array().into_iter().flatten().map(|x| { if x[6].as_i64() == Some(1) { m.push(s(&x[1])); } Socket { name: s(&x[0]), identifier: s(&x[1]), kind: s(&x[2]), default: PropValue::from_json(&x[3]), hide_value: x[5].as_i64() == Some(1) } }).collect()); many.push(m);
    }
    for (k, v) in j["nodes"].as_object().into_iter().flatten() {
        t.keys.insert(k.clone(), v["keys"].as_array().into_iter().flatten().map(s).collect());
        t.sockets.insert(k.clone(), v["sockets"].as_object().into_iter().flatten().map(|(c, p)| { let i = p[0].as_u64().unwrap_or(0) as usize; for m in &many[i] { t.multi.insert((k.clone(), m.clone())); } (c.clone(), (i, p[1].as_u64().unwrap_or(0) as usize)) }).collect());
    }
    for (k, v) in j["menus"].as_object().into_iter().flatten() { t.menus.insert(k.clone(), v.as_array().into_iter().flatten().map(s).collect()); } t
});

/// Whether an input takes several links.
pub fn is_multi(idname: &str, identifier: &str) -> bool { TABLE.multi.contains(&(idname.to_string(), identifier.to_string())) }
/// The choices of a menu input; empty where they are the user's.
pub fn menu_items(idname: &str, identifier: &str) -> &'static [String] { TABLE.menus.get(&format!("{idname}.{identifier}")).map_or(&[], |v| v) }
/// Settings that decide on the sockets.
pub fn socket_keys(idname: &str) -> &'static [String] { TABLE.keys.get(idname).map_or(&[], |v| v) }

/// The kind of socket for an item's or attribute's type.
pub fn socket_kind(ty: &str) -> &str { match ty { "FLOAT" => "VALUE", "FLOAT_VECTOR" | "FLOAT2" => "VECTOR", "FLOAT_COLOR" | "BYTE_COLOR" => "RGBA", "QUATERNION" => "ROTATION", "FLOAT4X4" => "MATRIX", k => k } }
pub fn zero(kind: &str) -> PropValue { match kind { "VALUE" => PropValue::Float(0.0), "INT" => PropValue::Int(0), "BOOLEAN" => PropValue::Bool(false), "VECTOR" | "ROTATION" | "INT_VECTOR" => PropValue::Floats(vec![0.0; 3]), "RGBA" => PropValue::Floats(vec![0.0, 0.0, 0.0, 1.0]), "STRING" | "MENU" => PropValue::Str(String::new()), _ => PropValue::None } }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item { pub id: i64, pub ty: String, pub name: String, pub extra: BTreeMap<String, String> }
impl Item {
    pub fn encode(&self) -> String { let mut s = format!("{}\x1f{}\x1f{}", self.id, self.ty, self.name); for (k, v) in &self.extra { s += &format!("\x1f{k}={v}"); } s }
    fn decode(s: &str, i: usize) -> Item {
        let mut p = s.split('\x1f'); let first = p.next().unwrap_or(""); let Some(ty) = p.next() else { return Item { id: i as i64, name: s.into(), ..Default::default() } };
        Item { id: first.parse().unwrap_or(i as i64), ty: ty.into(), name: p.next().unwrap_or("").into(), extra: p.filter_map(|e| e.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect() }
    }
}
/// What a new node starts with.
fn initial(idname: &str, list: &str) -> Vec<Item> {
    let g = || vec![Item { ty: "GEOMETRY".into(), name: "Geometry".into(), ..Default::default() }];
    match (idname, list) { ("GeometryNodeRepeatOutput", _) | ("GeometryNodeSimulationOutput", _) | (_, "generation_items") => g(), ("GeometryNodeMenuSwitch", _) => ["A", "B"].iter().enumerate().map(|(i, n)| Item { id: i as i64, name: (*n).into(), ..Default::default() }).collect(), ("GeometryNodeIndexSwitch", _) => (0..2).map(|i| Item { id: i, ..Default::default() }).collect(), _ => vec![] }
}
pub fn items(n: &Node, list: &str) -> Vec<Item> { match n.props.values.get(list) { Some(PropValue::Strs(v)) => v.iter().enumerate().map(|(i, s)| Item::decode(s, i)).collect(), Some(PropValue::Str(_)) => vec![], _ => initial(&n.idname, list) } }
pub fn set_items(n: &mut Node, list: &str, v: &[Item]) { n.props.set_raw(list, if v.is_empty() { PropValue::Str(String::new()) } else { PropValue::Strs(v.iter().map(Item::encode).collect()) }); }
/// A number no item of the node has had.
pub fn next_id(n: &mut Node) -> i64 {
    let used = lists(&n.idname).iter().flat_map(|l| items(n, l)).map(|i| i.id + 1).max().unwrap_or(0); let k = n.props.values.get("items.next").and_then(|v| v.as_i64()).unwrap_or(0).max(used);
    n.props.set_raw("items.next", PropValue::Int(k + 1)); k
}
/// The list properties that make sockets.
pub fn lists(idname: &str) -> &'static [&'static str] {
    match idname {
        "GeometryNodeCaptureAttribute" => &["capture_items"], "GeometryNodeRepeatOutput" => &["repeat_items"], "GeometryNodeSimulationOutput" => &["state_items"], "GeometryNodeForeachGeometryElementOutput" => &["input_items", "main_items", "generation_items"],
        "NodeClosureOutput" | "NodeEvaluateClosure" => &["input_items", "output_items"], "NodeCombineBundle" | "NodeSeparateBundle" => &["bundle_items"], "GeometryNodeMenuSwitch" => &["enum_items"], "GeometryNodeIndexSwitch" => &["index_switch_items"],
        "FunctionNodeFormatString" => &["format_items"], "GeometryNodeFieldToGrid" => &["grid_items"], "GeometryNodeFieldToList" | "GeometryNodeClosureToList" => &["list_items"], "GeometryNodeBake" => &["bake_items"], "GeometryNodeViewer" => &["viewer_items"], _ => &[],
    }
}
pub const ZONE_INPUTS: [(&str, &str); 4] = [("GeometryNodeRepeatInput", "GeometryNodeRepeatOutput"), ("GeometryNodeSimulationInput", "GeometryNodeSimulationOutput"), ("GeometryNodeForeachGeometryElementInput", "GeometryNodeForeachGeometryElementOutput"), ("NodeClosureInput", "NodeClosureOutput")];

fn combination(n: &Node, keys: &[String]) -> String { keys.iter().map(|k| match n.props.get(k) { Some(PropValue::Bool(b)) => if *b { "True".into() } else { "False".into() }, Some(PropValue::Str(s)) => s.clone(), _ => String::new() }).collect::<Vec<String>>().join("|") }
/// Identifiers of inputs and of outputs that the settings switch off.
pub fn disabled(n: &Node) -> (&'static [String], &'static [String]) { let t = &*TABLE; let f = |i: usize| t.off.get(i).map_or(&[][..], |v| v.as_slice()); t.sockets.get(&n.idname).zip(t.keys.get(&n.idname)).and_then(|(s, k)| s.get(&combination(n, k))).map_or((&[], &[]), |(i, o)| (f(*i), f(*o))) }
/// The sockets the node should have; `pair`: the output node of a zone input. None: they do not follow anything here (groups, plain nodes).
pub fn sockets(n: &Node, pair: Option<&Node>) -> Option<(Vec<Socket>, Vec<Socket>)> {
    let id = n.idname.as_str(); let zone = ZONE_INPUTS.iter().any(|z| z.0 == id); if id.starts_with("ShaderNode") || id.starts_with("NodeGroup") || id == "GeometryNodeGroup" { return None; }
    let t = &*TABLE; let keys = t.keys.get(id)?; if keys.is_empty() && lists(id).is_empty() && !zone { return None; }
    let (i, o) = t.sockets.get(id)?.get(&combination(n, keys))?; let (mut ins, mut outs) = (t.lists[*i].clone(), t.lists[*o].clone());
    // Items stand in front of the empty last socket.
    let put = |v: &mut Vec<Socket>, at: &str, new: Vec<Socket>| { let k = v.iter().position(|s| s.identifier == at).unwrap_or(v.len()); v.splice(k..k, new); };
    let make = |l: Vec<Item>, id: &dyn Fn(i64) -> String| -> Vec<Socket> { l.into_iter().map(|i| { let kind = socket_kind(&i.ty).to_string(); Socket { identifier: id(i.id), default: zero(&kind), name: i.name, kind, hide_value: false } }).collect() };
    let item = |k: i64| format!("Item_{k}"); let drop = |v: &mut Vec<Socket>, p: &str| v.retain(|s| !s.identifier.starts_with(p));
    match id {
        "GeometryNodeCaptureAttribute" => { let l = items(n, "capture_items"); let f = |b: &'static str| move |k: i64| if k == 0 { b.to_string() } else { format!("{b}_{k}") }; put(&mut ins, "__extend__", make(l.clone(), &f("Value"))); put(&mut outs, "__extend__", make(l, &f("Attribute"))); }
        "GeometryNodeRepeatOutput" | "GeometryNodeSimulationOutput" | "GeometryNodeBake" => { let l = items(n, lists(id)[0]); for v in [&mut ins, &mut outs] { drop(v, "Item_"); put(v, "__extend__", make(l.clone(), &item)); } }
        "GeometryNodeRepeatInput" | "GeometryNodeSimulationInput" => { if let Some(p) = pair { let l = items(p, lists(&p.idname)[0]); let e = Socket { identifier: "__extend__".into(), kind: "CUSTOM".into(), ..Default::default() }; for v in [&mut ins, &mut outs] { drop(v, "Item_"); drop(v, "__extend__"); v.extend(make(l.clone(), &item)); v.push(e.clone()); } } }
        "GeometryNodeForeachGeometryElementInput" => if let Some(p) = pair { let l = items(p, "input_items"); for v in [&mut ins, &mut outs] { put(v, "__extend__", make(l.clone(), &|k| format!("Input_{k}"))); } },
        "GeometryNodeForeachGeometryElementOutput" => for v in [&mut ins, &mut outs] { drop(v, "Generation_"); put(v, "__extend__main", make(items(n, "main_items"), &|k| format!("Main_{k}"))); put(v, "__extend__generation", make(items(n, "generation_items"), &|k| format!("Generation_{k}"))); },
        "NodeClosureInput" => if let Some(p) = pair { put(&mut outs, "__extend__", make(items(p, "input_items"), &item)); },
        "NodeClosureOutput" => put(&mut ins, "__extend__", make(items(n, "output_items"), &item)),
        "NodeEvaluateClosure" => { put(&mut ins, "__extend__", make(items(n, "input_items"), &item)); put(&mut outs, "__extend__", make(items(n, "output_items"), &item)); }
        "NodeCombineBundle" | "FunctionNodeFormatString" | "GeometryNodeViewer" => put(&mut ins, "__extend__", make(items(n, lists(id)[0]), &item)),
        "NodeSeparateBundle" => put(&mut outs, "__extend__", make(items(n, "bundle_items"), &item)),
        "GeometryNodeFieldToGrid" => { let l = items(n, "grid_items"); put(&mut ins, "__extend__", make(l.clone(), &|k| format!("Field_{k}"))); put(&mut outs, "__extend__", make(l, &|k| format!("Grid_{k}"))); }
        "GeometryNodeFieldToList" => { let l = items(n, "list_items"); put(&mut ins, "__extend__", make(l.clone(), &|k| format!("Field_{k}"))); put(&mut outs, "__extend__", make(l, &|k| format!("List_{k}"))); }
        "GeometryNodeClosureToList" => put(&mut outs, "__extend__", make(items(n, "list_items"), &|k| format!("List_{k}"))),
        "GeometryNodeMenuSwitch" | "GeometryNodeIndexSwitch" => {
            let menu = id == "GeometryNodeMenuSwitch"; let like = ins.iter().find(|s| s.identifier == "Item_0").cloned().unwrap_or_default(); let l = items(n, lists(id)[0]); drop(&mut ins, "Item_"); drop(&mut outs, "Item_");
            let name = |k: usize, i: &Item| if menu { i.name.clone() } else { k.to_string() }; put(&mut ins, "__extend__", l.iter().enumerate().map(|(k, i)| Socket { name: name(k, i), identifier: item(i.id), ..like.clone() }).collect());
            if menu { outs.extend(l.iter().map(|i| Socket { name: i.name.clone(), identifier: item(i.id), kind: "BOOLEAN".into(), default: PropValue::Bool(false), hide_value: false })); if let Some(m) = ins.first_mut() { m.default = PropValue::Str(l.first().map(|i| i.name.clone()).unwrap_or_default()); } }
        }
        _ => {}
    }
    Some((ins, outs))
}

impl NodeTree {
    /// Gives a node the sockets its settings and items call for. Values stay where identifier and kind do, links where the identifier does. Zone inputs follow their output.
    pub fn refresh(&mut self, name: &str) {
        let Some(n) = self.nodes.get(name) else { return }; let pair = match n.props.values.get("paired_output") { Some(PropValue::Str(p)) => self.nodes.get(p), _ => None };
        if let Some((mut ins, mut outs)) = sockets(n, pair) {
            for (new, old) in [(&mut ins, &n.inputs), (&mut outs, &n.outputs)] { for s in new.iter_mut() { if let Some(o) = old.iter().find(|o| o.identifier == s.identifier && o.kind == s.kind) { s.default = o.default.clone(); } } }
            let to = |i: usize, old: &[Socket], new: &[Socket]| old.get(i).and_then(|o| new.iter().position(|s| s.identifier == o.identifier && o.identifier != "__extend__"));
            self.links.retain_mut(|l| (l.to_node != name || to(l.to_socket, &n.inputs, &ins).map(|k| l.to_socket = k).is_some()) && (l.from_node != name || to(l.from_socket, &n.outputs, &outs).map(|k| l.from_socket = k).is_some()));
            let n = &mut self.nodes[name]; n.inputs = ins; n.outputs = outs;
        }
        let follow: Vec<String> = self.nodes.iter().filter(|(_, n)| matches!(n.props.values.get("paired_output"), Some(PropValue::Str(p)) if p == name)).map(|(k, _)| k.clone()).collect(); for f in follow { if f != name { self.refresh(&f); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sockets_follow_settings_and_items() {
        let mut t = NodeTree::default(); let r = t.add("FunctionNodeRandomValue", None).unwrap(); let m = t.add("ShaderNodeMath", None).unwrap(); t.link_named(&r, "Value", &m, "Value").unwrap();
        t.nodes[&r].props.set_raw("data_type", PropValue::Str("INT".into())); t.refresh(&r); assert_eq!(t.nodes[&r].outputs[0].kind, "INT"); assert_eq!(t.nodes[&r].inputs[1].default, PropValue::Int(100)); assert_eq!(t.links.len(), 1);
        let (i, o) = (t.add("GeometryNodeRepeatInput", None).unwrap(), t.add("GeometryNodeRepeatOutput", None).unwrap()); t.nodes[&i].props.set_raw("paired_output", PropValue::Str(o.clone()));
        let k = next_id(&mut t.nodes[&o]); assert_eq!(k, 1); let mut l = items(&t.nodes[&o], "repeat_items"); l.push(Item { id: k, ty: "FLOAT".into(), name: "v".into(), ..Default::default() }); set_items(&mut t.nodes[&o], "repeat_items", &l); t.refresh(&o);
        let ids: Vec<&str> = t.nodes[&i].outputs.iter().map(|s| s.identifier.as_str()).collect(); assert_eq!(ids, ["Iteration", "Item_0", "Item_1", "__extend__"]);
        assert!(is_multi("GeometryNodeJoinGeometry", "Geometry") && !is_multi("GeometryNodeSetPosition", "Geometry")); assert_eq!(menu_items("GeometryNodeTransform", "Mode"), ["Components", "Matrix"]);
    }
}
