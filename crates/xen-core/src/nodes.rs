use crate::{doc::NodeGroup, pool::Id, schema, value::*, Result, XenError};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// `kind`: VALUE INT BOOLEAN VECTOR ROTATION MATRIX RGBA SHADER STRING OBJECT IMAGE GEOMETRY COLLECTION MATERIAL MENU ...
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Socket { pub name: String, pub identifier: String, pub kind: String, pub default: PropValue, pub hide_value: bool }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    /// Blender's class name, e.g. "ShaderNodeBsdfPrincipled".
    pub idname: String,
    pub label: String,
    pub location: [f32; 2],
    pub mute: bool,
    pub inputs: Vec<Socket>,
    pub outputs: Vec<Socket>,
    /// Settings (operation, data_type, image, color_ramp as Ramp, mapping as Curves ...).
    pub props: PropBag,
    /// For ShaderNodeGroup / GeometryNodeGroup.
    pub group: Option<Id<NodeGroup>>,
}

/// Socket numbers index `inputs`/`outputs` counting every socket, disabled ones too, as Blender's Python does.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Link { pub from_node: String, pub from_socket: usize, pub to_node: String, pub to_socket: usize }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NodeTree { pub nodes: IndexMap<String, Node>, pub links: Vec<Link>, pub active: Option<String> }

impl Node {
    pub fn new(idname: &str) -> Result<Self> {
        let table = if schema::type_def(&format!("shader_nodes/{idname}")).is_some() { "shader_nodes" } else if schema::type_def(&format!("geometry_nodes/{idname}")).is_some() { "geometry_nodes" } else { "compositor_nodes" };
        let path = format!("{table}/{idname}");
        let Some(d) = schema::type_def(&path) else {
            let near = schema::nearest(idname, schema::type_names("shader_nodes").into_iter().chain(schema::type_names("geometry_nodes")).chain(schema::type_names("compositor_nodes")));
            return Err(XenError::invalid(format!("unknown node type '{idname}'{}", near.map(|n| format!(" (did you mean '{n}'?)")).unwrap_or_default())));
        };
        let s = |v: &[schema::SocketDef]| v.iter().map(|s| Socket { name: s.name.clone(), identifier: s.identifier.clone(), kind: s.kind.clone(), default: s.default.clone(), hide_value: s.hide_value }).collect();
        let mut props = PropBag::new(path);
        if idname == "ShaderNodeValToRGB" { props.set_raw("color_ramp", PropValue::Ramp(ColorRamp::default())); }
        Ok(Self { idname: idname.into(), label: String::new(), location: [0.0; 2], mute: false, inputs: s(&d.inputs), outputs: s(&d.outputs), props, group: None })
    }
    /// First input with this identifier, else this name.
    pub fn input_index(&self, key: &str) -> Option<usize> { self.inputs.iter().position(|s| s.identifier == key).or_else(|| self.inputs.iter().position(|s| s.name == key)) }
    pub fn output_index(&self, key: &str) -> Option<usize> { self.outputs.iter().position(|s| s.identifier == key).or_else(|| self.outputs.iter().position(|s| s.name == key)) }
    pub fn input(&self, key: &str) -> Option<&Socket> { self.input_index(key).map(|i| &self.inputs[i]) }
    pub fn set_input(&mut self, key: &str, v: impl Into<PropValue>) -> Result<()> {
        let i = self.input_index(key).ok_or_else(|| XenError::invalid(format!("{} has no input '{key}'; it has: {}", self.idname, self.inputs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "))))?;
        self.inputs[i].default = v.into();
        Ok(())
    }
}

impl NodeTree {
    /// Adds a node; the name is made unique as "Name.001". Returns the final name.
    pub fn add(&mut self, idname: &str, name: Option<&str>) -> Result<String> {
        let n = Node::new(idname)?;
        let base = name.map(String::from).unwrap_or_else(|| schema::type_def(&n.props.schema).map(|d| d.label.clone()).unwrap_or_else(|| idname.into()));
        let name = crate::doc::unique_name(&base, |s| self.nodes.contains_key(s));
        self.nodes.insert(name.clone(), n);
        Ok(name)
    }
    /// Links by socket index; an input keeps one link, except multi-inputs (Join Geometry ...).
    pub fn link(&mut self, from: &str, from_socket: usize, to: &str, to_socket: usize) -> Result<()> {
        let (Some(a), Some(b)) = (self.nodes.get(from), self.nodes.get(to)) else { return Err(XenError::not_found(format!("node '{from}' or '{to}'"))) };
        if from_socket >= a.outputs.len() || to_socket >= b.inputs.len() { return Err(XenError::invalid(format!("no such socket: '{from}' output {from_socket} -> '{to}' input {to_socket}"))); }
        if !crate::geonodes::is_multi(&b.idname, &b.inputs[to_socket].identifier) { self.links.retain(|l| !(l.to_node == to && l.to_socket == to_socket)); }
        self.links.push(Link { from_node: from.into(), from_socket, to_node: to.into(), to_socket });
        Ok(())
    }
    pub fn link_named(&mut self, from: &str, out: &str, to: &str, inp: &str) -> Result<()> {
        let o = self.nodes.get(from).and_then(|n| n.output_index(out)).ok_or_else(|| XenError::not_found(format!("output '{out}' of node '{from}'")))?;
        let i = self.nodes.get(to).and_then(|n| n.input_index(inp)).ok_or_else(|| XenError::not_found(format!("input '{inp}' of node '{to}'")))?;
        self.link(from, o, to, i)
    }
    pub fn remove(&mut self, name: &str) -> Option<Node> { self.links.retain(|l| l.from_node != name && l.to_node != name); self.nodes.shift_remove(name) }
    pub fn source(&self, node: &str, input: usize) -> Option<&Link> { self.links.iter().find(|l| l.to_node == node && l.to_socket == input) }
    /// Principled BSDF wired to a Material Output, as a new Blender material has.
    pub fn default_material() -> Self {
        let mut t = Self::default();
        let b = t.add("ShaderNodeBsdfPrincipled", None).expect("in schema"); let o = t.add("ShaderNodeOutputMaterial", None).expect("in schema");
        t.link_named(&b, "BSDF", &o, "Surface").expect("in schema"); t
    }
    pub fn default_world() -> Self {
        let mut t = Self::default();
        let b = t.add("ShaderNodeBackground", None).expect("in schema"); let o = t.add("ShaderNodeOutputWorld", None).expect("in schema");
        t.nodes[&b].set_input("Color", [0.05087609f32, 0.05087609, 0.05087609, 1.0]).expect("in schema");
        t.link_named(&b, "Background", &o, "Surface").expect("in schema"); t
    }
}
