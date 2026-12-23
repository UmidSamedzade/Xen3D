//! Walks the node tree from its outputs. Every output is worked out once and let go after its last use.
use crate::image::*;
use rayon::prelude::*;
use std::{collections::{HashMap, HashSet}, sync::Arc};
use xen_core::{glam::Affine2, nodes::{Node, NodeTree, Socket}, value::{DataRef, PropValue}, Document, Id, Image, NodeGroup, Result, XenError};

/// A pass of a view layer. `channels` as in EXR files: "RGBA", "XYZ", "V" ...
#[derive(Clone, Debug)]
pub struct Pass { pub name: String, pub channels: String, pub px: Arc<Vec<P>> }
#[derive(Clone, Debug)]
pub struct Layer { pub scene: u32, pub name: String, pub size: [usize; 2], pub passes: Vec<Pass> }
/// What a tree can ask for besides its own values.
pub struct Env<'a> {
    pub doc: &'a Document, /// Pixels of the picture being made.
    pub size: [usize; 2], /// The render's resolution percentage, 0..1.
    pub percentage: f32, /// The scene camera: focal length and sensor width in metres, distance in focus.
    pub camera: Option<[f32; 3]>, /// First and last frame, place, turn and size of the strip whose modifier runs the tree.
    pub strip: Option<[f32; 7]>, pub frame: f32, pub fps: f32, pub layers: Vec<Layer>, /// Values of the Group Input node, by socket.
    pub inputs: Vec<Value>, /// The frame of an image, linear and premultiplied: one layer unless the file has several.
    pub image: &'a (dyn Fn(Id<Image>, &Node) -> Result<Vec<Layer>> + Sync), /// A picture denoised with albedo and normal.
    pub denoise: &'a (dyn Fn(&Value, Option<&Value>, Option<&Value>, bool) -> Result<Vec<P>> + Sync), /// Text as a mask: string, font, size, wrap width.
    pub text: &'a (dyn Fn(&Node, &str, f32, Option<i32>) -> Result<(Domain, Vec<P>)> + Sync), /// A mask datablock at a size.
    pub mask: &'a (dyn Fn(&Node, [usize; 2]) -> Result<Vec<P>> + Sync),
}
/// What one File Output node wants written: item number, picture.
#[derive(Clone, Debug)]
pub struct Written { pub group: Id<NodeGroup>, pub node: String, pub items: Vec<(usize, Value)> }
#[derive(Clone, Debug, Default)]
pub struct Output { /// What reaches the Group Output's first socket.
    pub image: Option<Value>, pub viewer: Option<Value>, pub files: Vec<Written> }

/// Runs a compositor tree.
pub fn run(env: &Env, group: Id<NodeGroup>) -> Result<Output> {
    // Long chains of nodes recurse deeply.
    std::thread::scope(|s| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || Ev::new(env, group)?.all()).map_err(|e| XenError::unsupported(format!("no thread for the compositor: {e}")))?.join().map_err(|_| XenError::invalid("the compositor failed on this node tree"))?)
}

struct Frame<'a> { group: Id<NodeGroup>, tree: &'a NodeTree, parent: Option<(usize, &'a str)>, uses: HashMap<(&'a str, usize), usize> }
pub struct Ev<'a> { pub env: &'a Env<'a>, frames: Vec<Frame<'a>>, children: HashMap<(usize, &'a str), usize>, cache: HashMap<(usize, &'a str, usize), Value>, busy: HashSet<(usize, &'a str)> }
/// A node being run: its frame and name.
#[derive(Clone, Copy)]
pub struct At<'a> { pub f: usize, pub name: &'a str, pub node: &'a Node, /// Outputs somebody reads.
    pub want: u64 }
impl At<'_> { pub fn wants(&self, i: usize) -> bool { self.want >> i.min(63) & 1 == 1 } }

pub fn ty(kind: &str) -> Ty { match kind { "RGBA" => Ty::Color, "INT" => Ty::Int, "BOOLEAN" => Ty::Bool, "VECTOR" | "ROTATION" => Ty::Vec, "INT_VECTOR" => Ty::IntVec, "MENU" | "STRING" => Ty::Text, _ => Ty::Float } }
fn literal(s: &Socket) -> Value {
    let t = ty(&s.kind);
    match &s.default {
        PropValue::Floats(v) => { let mut p = [0.0, 0.0, 0.0, if t == Ty::Color { 1.0 } else { 0.0 }]; for (a, b) in p.iter_mut().zip(v) { *a = *b as f32; } Value::one(t, p) }
        PropValue::Str(s) => Value { text: Some(s.as_str().into()), ..Value::one(Ty::Text, [0.0; 4]) },
        v => { let f = v.as_f64().unwrap_or(0.0) as f32; Value::one(t, [f, f, f, 1.0]) }
    }
}
pub fn missing(what: &str) -> XenError { XenError::unsupported(format!("{what} in the compositor")) }

impl<'a> Ev<'a> {
    fn new(env: &'a Env<'a>, group: Id<NodeGroup>) -> Result<Self> { let mut e = Self { env, frames: vec![], children: HashMap::new(), cache: HashMap::new(), busy: HashSet::new() }; e.frame(group, None)?; Ok(e) }
    fn frame(&mut self, group: Id<NodeGroup>, parent: Option<(usize, &'a str)>) -> Result<usize> {
        let g = self.env.doc.node_groups.get(group).ok_or_else(|| XenError::not_found("the compositor's node group"))?; let mut up = parent; while let Some((f, _)) = up { if self.frames[f].group == group { return Err(XenError::invalid(format!("node group '{}' contains itself", g.name))); } up = self.frames[f].parent; }
        let mut uses = HashMap::new(); for l in &g.tree.links { *uses.entry((l.from_node.as_str(), l.from_socket)).or_insert(0) += 1; }
        self.frames.push(Frame { group, tree: &g.tree, parent, uses }); Ok(self.frames.len() - 1)
    }
    fn child(&mut self, f: usize, name: &'a str, node: &'a Node) -> Result<Option<usize>> { if let Some(c) = self.children.get(&(f, name)) { return Ok(Some(*c)); } let Some(g) = node.group else { return Ok(None) }; let c = self.frame(g, Some((f, name)))?; self.children.insert((f, name), c); Ok(Some(c)) }
    /// The number of the scene a node reads: the one it names (none: no such number), else the current one.
    pub fn scene_of(&self, n: &Node) -> u32 { match n.props.get("_xen:scene").and_then(|v| v.as_str()) { Some(s) => s.parse().unwrap_or(u32::MAX), None => self.env.doc.scene.uid } }
    pub fn region(&self) -> Domain { Domain::new(self.env.size[0], self.env.size[1]) }

    fn all(mut self) -> Result<Output> {
        let mut o = Output::default(); let mut todo = vec![0];
        while let Some(f) = todo.pop() {
            let t = self.frames[f].tree; let group = self.frames[f].group;
            for (name, n) in &t.nodes {
                if n.mute { continue; } let at = At { f, name, node: n, want: 0 };
                match n.idname.as_str() {
                    "CompositorNodeOutputFile" => { let mut items = vec![]; for i in 0..n.inputs.len() { if n.inputs[i].kind != "CUSTOM" && t.source(name, i).is_some() { { let v = self.input(at, i)?.upright(); let v = match v.dom { Some(d) => v.on(Domain::new(d.w, d.h)), None => v }; items.push((i, v)) }; } } if !items.is_empty() { o.files.push(Written { group, node: name.clone(), items }); } }
                    "CompositorNodeViewer" if f == 0 && self.active(t, name) => if t.source(name, 0).is_some() { let v = self.input(at, 0)?.to(Ty::Color).upright(); let r = v.dom.map(|d| Domain::new(d.w, d.h)).unwrap_or(self.region()); o.viewer = Some(fill(&v, r)); },
                    "NodeGroupOutput" if f == 0 && self.active(t, name) => if n.inputs.first().is_some_and(|s| s.kind != "CUSTOM") { let v = self.input(at, 0)?.to(Ty::Color); let r = self.region(); o.image = Some(fill(&v, r)); },
                    "CompositorNodeGroup" => if let Some(c) = self.child(f, name, n)? { todo.push(c); },
                    _ => {}
                }
            }
        }
        Ok(o)
    }
    /// Of several nodes of a kind the one marked active counts, else the first.
    fn active(&self, t: &NodeTree, name: &str) -> bool {
        let kind = &t.nodes[name].idname; let same = || t.nodes.iter().filter(|(_, n)| &n.idname == kind);
        let on = if kind == "CompositorNodeViewer" { t.active.as_ref().filter(|a| t.nodes.get(*a).is_some_and(|n| &n.idname == kind)).cloned() } else { same().find(|(_, n)| n.props.bool("is_active_output")).map(|(k, _)| k.clone()) }; on.or_else(|| same().next().map(|(k, _)| k.clone())).as_deref() == Some(name)
    }

    /// What arrives at an input, as that socket's type.
    pub fn input(&mut self, at: At<'a>, i: usize) -> Result<Value> {
        let s = &at.node.inputs[i]; let want = ty(&s.kind); let v = match self.linked(at.f, at.name, i)? { Some(v) => v, None => return Ok(literal(s)) }; Ok(if s.kind == "CUSTOM" { v } else { v.to(want) })
    }
    pub fn is_linked(&self, at: At<'a>, key: &str) -> bool { at.node.input_index(key).is_some_and(|i| self.frames[at.f].tree.source(at.name, i).is_some()) }
    pub fn is_linked_at(&self, at: At<'a>, i: usize) -> bool { self.frames[at.f].tree.source(at.name, i).is_some() }
    fn linked(&mut self, f: usize, name: &str, i: usize) -> Result<Option<Value>> { let t = self.frames[f].tree; let Some(l) = t.source(name, i) else { return Ok(None) }; if !t.nodes.contains_key(&l.from_node) { return Ok(None); } self.output(f, &l.from_node, l.from_socket).map(Some) }
    /// Input by identifier or name.
    pub fn get(&mut self, at: At<'a>, key: &str) -> Result<Value> { let i = at.node.input_index(key).ok_or_else(|| XenError::invalid(format!("{} has no input '{key}'", at.node.idname)))?; self.input(at, i) }
    pub fn menu(&mut self, at: At<'a>, key: &str) -> Result<Arc<str>> { Ok(self.get(at, key)?.text.unwrap_or_else(|| "".into())) }
    pub fn options(&mut self, at: At<'a>) -> Result<(Interp, [Ext; 2])> {
        let i = match &*self.menu(at, "Interpolation")? { "Nearest" => Interp::Nearest, "Bicubic" => Interp::Bicubic, "Anisotropic" => Interp::Anisotropic, _ => Interp::Bilinear }; let mut e = [Ext::Clip; 2];
        for (e, k) in e.iter_mut().zip(["Extension X", "Extension Y"]) { *e = match &*self.menu(at, k)? { "Extend" => Ext::Extend, "Repeat" => Ext::Repeat, _ => Ext::Clip }; } Ok((i, e))
    }
    fn output(&mut self, f: usize, name: &'a str, s: usize) -> Result<Value> {
        let key = (f, name, s);
        if !self.cache.contains_key(&key) {
            if !self.busy.insert((f, name)) { return Err(XenError::invalid(format!("the compositor's nodes form a loop at '{name}'"))); }
            let node = &self.frames[f].tree.nodes[name]; let mut want = 1u64 << s.min(63); for (n, k) in self.frames[f].uses.keys() { if *n == name { want |= 1 << (*k).min(63); } }
            let made = self.node(At { f, name, node, want })?; self.busy.remove(&(f, name));
            for (i, v) in made.into_iter().enumerate() { self.cache.insert((f, name, i), v); }
        }
        let last = match self.frames[f].uses.get_mut(&(name, s)) { Some(n) => { *n = n.saturating_sub(1); *n == 0 } None => false };
        let v = if last { self.cache.remove(&key) } else { self.cache.get(&key).cloned() }; v.ok_or_else(|| XenError::invalid(format!("node '{name}' has no output {s}")))
    }
    /// All outputs of a node; those nobody reads may be anything.
    fn node(&mut self, at: At<'a>) -> Result<Vec<Value>> {
        let n = at.node; let black = || n.outputs.iter().map(literal).collect::<Vec<_>>(); let zeros = || n.outputs.iter().map(|s| zero(ty(&s.kind))).collect::<Vec<_>>();
        if n.mute { // each output gets the first linked input of its type, else the first of its type
            let t = self.frames[at.f].tree; let mut o = vec![];
            for s in &n.outputs { let fit = |i: &usize| ty(&n.inputs[*i].kind) == ty(&s.kind); let i = (0..n.inputs.len()).filter(fit).find(|i| t.source(at.name, *i).is_some()).or_else(|| (0..n.inputs.len()).find(fit)); o.push(match i { Some(i) => self.input(at, i)?, None => zero(ty(&s.kind)) }); }
            return Ok(o);
        }
        match n.idname.as_str() {
            "NodeReroute" => Ok(vec![match self.linked(at.f, at.name, 0)? { Some(v) => v, None => zero(Ty::Color) }]),
            "NodeGroupInput" => {
                let mut o = vec![];
                for (i, s) in n.outputs.iter().enumerate() { o.push(if s.kind == "CUSTOM" || !at.wants(i) { zero(ty(&s.kind)) } else { match self.frames[at.f].parent { Some((pf, pn)) => { let node = &self.frames[pf].tree.nodes[pn]; self.input(At { f: pf, name: pn, node, want: 0 }, i)? } None => match self.env.inputs.get(i) { Some(v) => v.to(ty(&s.kind)), None => literal(s) } } }); }
                Ok(o)
            }
            "CompositorNodeGroup" => {
                let Some(c) = self.child(at.f, at.name, n)? else { return Ok(zeros()) }; let t = self.frames[c].tree; let Some((name, out)) = t.nodes.iter().find(|(k, n)| n.idname == "NodeGroupOutput" && self.active(t, k)) else { return Ok(zeros()) };
                let mut o = vec![]; for (i, s) in n.outputs.iter().enumerate() { o.push(if at.wants(i) && i < out.inputs.len() { self.input(At { f: c, name, node: out, want: 0 }, i)? } else { zero(ty(&s.kind)) }); } Ok(o)
            }
            "CompositorNodeRLayers" => { let uid = self.scene_of(n); let k = n.props.str("layer"); let own = || self.env.layers.iter().filter(|l| l.scene == uid); self.layer(at, own().find(|l| l.name == k)) }
            "CompositorNodeImage" => match n.props.get("image").and_then(|v| v.as_ref()) { Some(DataRef::Image(i)) => { let l = (self.env.image)(i, n)?; let k = n.props.str("layer"); self.layer(at, l.iter().find(|x| x.name == k).or(l.first())) } _ => Ok(zeros()) },
            "CompositorNodeSwitch" => { let k = if self.get(at, "Switch")?.b() { "On" } else { "Off" }; Ok(vec![self.get(at, k)?]) }
            "CompositorNodeSwitchView" => Ok(vec![self.input(at, 0)?]),
            "CompositorNodeRGB" | "CompositorNodeNormal" => Ok(black()),
            "CompositorNodeMovieClip" | "CompositorNodeTrackPos" | "CompositorNodeStabilize" | "CompositorNodePlaneTrackDeform" | "CompositorNodeKeyingScreen" | "CompositorNodeMovieDistortion" => Err(missing(&format!("motion tracking (the {} node)", xen_core::schema::type_def(&n.props.schema).map_or(n.idname.as_str(), |d| d.label.as_str())))),
            i if i.starts_with("ShaderNode") => self.shader(at),
            _ => { if let Some(o) = self.color(at)? { return Ok(o); } if let Some(o) = self.blur(at)? { return Ok(o); } if let Some(o) = self.matte(at)? { return Ok(o); } if let Some(o) = self.warp(at)? { return Ok(o); } if let Some(o) = self.glare(at)? { return Ok(o); } Err(missing(&format!("the node type {}", n.idname))) }
        }
    }
    /// The passes of a layer by the names of the node's outputs.
    fn layer(&self, at: At<'a>, l: Option<&Layer>) -> Result<Vec<Value>> {
        Ok(at.node.outputs.iter().map(|s| { let t = ty(&s.kind); let Some(l) = l else { return zero(t) }; let d = Domain::new(l.size[0], l.size[1]);
            let find = |k: &str| l.passes.iter().find(|p| p.name == k); let combined = || find("Combined").or(l.passes.first());
            match s.name.as_str() { "Image" => combined().map_or(zero(t), |p| raw(t, d, p)), "Alpha" => combined().map_or(zero(t), |p| raw(Ty::Color, d, p).map(Ty::Float, |p| [p[3], p[3], p[3], 1.0])), k => find(k).map_or(zero(t), |p| raw(t, d, p)) } }).collect())
    }

    /// The first picture among the values, by order of weight, says where the result lies.
    pub fn domain(v: &[&Value]) -> Option<Domain> { v.iter().find_map(|v| v.dom).map(|d| d.upright()) }
    /// Applies `f` to every pixel; with values only, once.
    pub fn pix<const N: usize>(t: Ty, v: [&Value; N], f: impl Fn([P; N]) -> P + Sync) -> Value { Self::pix_on(Self::domain(&v), t, v, |_, _, p| f(p)) }
    /// The same over a given domain; `f` also gets the pixel.
    pub fn pix_on<const N: usize>(d: Option<Domain>, t: Ty, v: [&Value; N], f: impl Fn(usize, usize, [P; N]) -> P + Sync) -> Value {
        let Some(d) = d else { return Value::one(t, f(0, 0, v.map(|v| v.first()))) }; let v = v.map(|v| v.on(d)); let mut px = vec![[0.0; 4]; d.len()];
        px.par_chunks_mut(d.w.max(1)).enumerate().for_each(|(y, r)| for (x, o) in r.iter_mut().enumerate() { let i = y * d.w + x; *o = f(x, y, std::array::from_fn(|k| v[k].at(i))); }); Value::image(t, d, px)
    }
}
fn raw(t: Ty, d: Domain, p: &Pass) -> Value { let own = if p.channels.len() == 1 { Ty::Float } else if p.channels.starts_with("RGB") { Ty::Color } else { Ty::Vec }; let v = Value { px: p.px.clone(), ..Value::image(own, d, vec![]) }; if own == Ty::Float { v.map(own, |p| [p[0], p[0], p[0], 1.0]).to(t) } else { v.to(t) } }
pub fn zero(t: Ty) -> Value { Value::one(t, [0.0; 4]) }
pub fn fill(v: &Value, d: Domain) -> Value { match v.dom { Some(_) => v.on(d), None => Value::image(v.ty, d, vec![v.first(); d.len()]) } }
pub fn translation(x: f32, y: f32) -> Affine2 { Affine2::from_translation([x, y].into()) }
