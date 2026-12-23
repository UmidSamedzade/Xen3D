//! Node trees to programs.
use crate::{generated::Fn, ir::{Arg, Ask, Builder, Val}, program::Program, ramp, types::*};
use std::collections::{HashMap, HashSet};
use xen_core::{doc::NodeGroup, nodes::{Node, NodeTree}, value::{DataRef, PropValue}, Document, Id, Light, Material, Result, World, XenError};
use Arg::{I, V as A};

/// The material's surface with displacement applied as bump. Without nodes: a diffuse surface in the viewport colour, as Cycles.
pub fn compile_surface(doc: &Document, mat: Id<Material>) -> Result<Program> {
    let m = doc.materials.get(mat).ok_or_else(|| XenError::not_found(format!("material {mat:?}")))?; let mut c = Compiler::new(doc, Kind::Surface, &m.name);
    c.correction = !matches!(m.props.get("use_bump_map_correction"), Some(PropValue::Bool(false))); c.pass_index = m.props.i32("pass_index") as f32;
    if !m.use_nodes { let d = m.props.floats::<4>("diffuse_color"); let (w, col, r, n) = (c.b.f(1.0), c.b.v([d[0], d[1], d[2]]), c.b.f(0.0), c.b.ask(Ask::Normal, &[])); c.emit(Fn::CDiffuse, &[A(w), A(col), A(r), A(n)], 3, 1, &[1, 2]); return Ok(c.finish()); }
    let true_displacement = m.props.str("displacement_method") == "DISPLACEMENT"; c.moved = m.props.str("displacement_method") == "BOTH"; // the mesh itself moves: see `compile_displacement`
    big_stack(|| { c.tree(&m.tree, "ShaderNodeOutputMaterial", true_displacement)?; Ok(c.finish()) })
}
/// The background: run it with the world `Hit` described at `Hit`, and read `Closures::emission`.
pub fn compile_world(doc: &Document, world: Id<World>) -> Result<Program> {
    let w = doc.worlds.get(world).ok_or_else(|| XenError::not_found(format!("world {world:?}")))?; let mut c = Compiler::new(doc, Kind::World, &w.name);
    if !w.use_nodes { let col = w.props.floats::<3>("color"); let (w, col, s) = (c.b.f(1.0), c.b.v(col), c.b.f(1.0)); c.emission(w, col, s); return Ok(c.finish()); }
    big_stack(|| { c.tree(&w.tree, "ShaderNodeOutputWorld", false)?; Ok(c.finish()) })
}
/// What fills the inside of an object with this material; None when nothing is linked to Volume. The program leaves in `Closures` the
/// extinction (`transparent`) and emission a metre, and one phase function a lobe weighted by its scattering. Run it with a `Hit` whose
/// normal, ng and incoming point against the ray.
pub fn compile_volume(doc: &Document, mat: Id<Material>) -> Result<Option<Program>> {
    let m = doc.materials.get(mat).ok_or_else(|| XenError::not_found(format!("material {mat:?}")))?; if !m.use_nodes { return Ok(None); }
    let mut c = Compiler::new(doc, Kind::Surface, &m.name); c.pass_index = m.props.i32("pass_index") as f32; c.volume(&m.tree, "ShaderNodeOutputMaterial")
}
/// What the material's AOV Output node of this name gives, as emission; None without such a node.
pub fn compile_aov(doc: &Document, mat: Id<Material>, name: &str, color: bool) -> Result<Option<Program>> {
    let m = doc.materials.get(mat).ok_or_else(|| XenError::not_found(format!("material {mat:?}")))?; if !m.use_nodes { return Ok(None); } let mut c = Compiler::new(doc, Kind::Surface, &m.name);
    let Some(o) = m.tree.nodes.values().position(|n| n.idname == "ShaderNodeOutputAOV" && !n.mute && n.props.str("aov_name") == name) else { return Ok(None) }; let (key, want) = if color { ("Color", Want::Color) } else { ("Value", Want::F) };
    let Some(i) = m.tree.nodes[o].input_index(key) else { return Ok(None) };
    big_stack(move || { let s = c.scope(&m.tree, None, None); let v = match c.linked(s, o, i, want, Cx { ox: 0, oy: 0, late: true })? { Some(v) => v, None => c.literal(&m.tree.nodes[o].inputs[i].default, want) }; let v = c.to(Compiler::wrap(v, want), Want::Color); let one = c.b.f(1.0); c.emission(one, v, one); Ok(Some(c.finish())) })
}
/// Where the material's Displacement output moves a point to, in world space, as emission; None where nothing is linked or the material only bumps.
pub fn compile_displacement(doc: &Document, mat: Id<Material>) -> Result<Option<Program>> {
    let m = doc.materials.get(mat).ok_or_else(|| XenError::not_found(format!("material {mat:?}")))?; if !m.use_nodes || !matches!(m.props.str("displacement_method"), "DISPLACEMENT" | "BOTH") { return Ok(None); }
    let Some(o) = Compiler::output_node(&m.tree, "ShaderNodeOutputMaterial") else { return Ok(None) }; let Some(i) = m.tree.nodes[o].input_index("Displacement") else { return Ok(None) }; let mut c = Compiler::new(doc, Kind::Surface, &m.name);
    big_stack(move || { let s = c.scope(&m.tree, None, None); if c.source(s, o, i)?.is_none() { return Ok(None); } let Some(v) = c.linked(s, o, i, Want::Vector, Cx { ox: 0, oy: 0, late: false })? else { return Ok(None) }; let one = c.b.f(1.0); c.emission(one, v, one); Ok(Some(c.finish())) })
}
/// The same for what fills the whole world.
pub fn compile_world_volume(doc: &Document, world: Id<World>) -> Result<Option<Program>> {
    let w = doc.worlds.get(world).ok_or_else(|| XenError::not_found(format!("world {world:?}")))?; if !w.use_nodes { return Ok(None); } Compiler::new(doc, Kind::World, &w.name).volume(&w.tree, "ShaderNodeOutputWorld")
}
/// A light's nodes. `Closures::emission` multiplies the light's own colour and power. A light without nodes gives white.
pub fn compile_light(doc: &Document, light: &Light) -> Result<Program> {
    let mut c = Compiler::new(doc, Kind::Light, &light.name);
    if !light.use_nodes { let (w, col, s) = (c.b.f(1.0), c.b.v([1.0; 3]), c.b.f(1.0)); c.emission(w, col, s); return Ok(c.finish()); }
    big_stack(|| { c.tree(&light.tree, "ShaderNodeOutputLight", false)?; Ok(c.finish()) })
}
/// Long chains of nodes recurse deeply; the caller's stack may be small.
fn big_stack<R: Send>(f: impl FnOnce() -> Result<R> + Send) -> Result<R> {
    std::thread::scope(|s| std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, f).map_err(|e| XenError::unsupported(format!("no thread for the shader compiler: {e}")))?.join().map_err(|_| XenError::invalid("shader compiler failed on this node tree"))?)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Surface, World, Light }
/// A value with its socket type.
#[derive(Clone, Copy, Debug)]
enum Got { F(Val), Color(Val), Vector(Val) }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Want { F, Color, Vector }
fn want(kind: &str) -> Want { match kind { "RGBA" => Want::Color, "VECTOR" | "ROTATION" => Want::Vector, _ => Want::F } }
/// Where and when a value is computed: bump offsets in pixels, and whether displacement has been applied to the normal.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Cx { ox: u32, oy: u32, late: bool }
struct Scope<'a> { tree: &'a NodeTree, group: Option<&'a NodeGroup>, parent: Option<(usize, usize)>, links: HashMap<(usize, usize), (usize, usize)>, used: HashSet<(usize, usize)> }
/// (scope, node, socket)
type At = (usize, usize, usize);

struct Compiler<'a> {
    doc: &'a Document, kind: Kind, b: Builder, p: Program, scopes: Vec<Scope<'a>>, inside: HashMap<(usize, usize), usize>, memo: HashMap<(At, Cx), Option<Got>>, busy: HashSet<(At, Cx)>,
    /// The displacement also moves the surface, and what is bumped is the surface before that.
    moved: bool, correction: bool, pass_index: f32, /// The shading normal after displacement.
    normal: Option<Val>, glow: Option<[f32; 3]>, /// Compiling the Volume output.
    fog: bool, tables: Vec<(u32, usize)>,
}
macro_rules! call { ($s:expr, $f:ident $(, $a:expr)*) => {{ let a = [$(Arg::from($a)),*]; $s.b.call(Fn::$f, &a) }} }
impl From<Val> for Arg { fn from(v: Val) -> Self { A(v) } }
impl From<u32> for Arg { fn from(v: u32) -> Self { I(v) } }
impl From<bool> for Arg { fn from(v: bool) -> Self { I(v as u32) } }

fn pick(list: &[&str], v: &str, what: &str) -> Result<u32> { list.iter().position(|x| *x == v).map(|i| i as u32).ok_or_else(|| XenError::unsupported(format!("{what} '{v}'"))) }
const BLENDS: [&str; 19] = ["MIX", "DARKEN", "MULTIPLY", "BURN", "LIGHTEN", "SCREEN", "DODGE", "ADD", "OVERLAY", "SOFT_LIGHT", "LINEAR_LIGHT", "DIFFERENCE", "EXCLUSION", "SUBTRACT", "DIVIDE", "HUE", "SATURATION", "COLOR", "VALUE"];
const DIMS: [&str; 4] = ["1D", "2D", "3D", "4D"];
const AXES: [&str; 3] = ["X", "Y", "Z"];
const SSS: [&str; 4] = ["BURLEY", "RANDOM_WALK", "RANDOM_WALK_SKIN", "RANDOM_WALK_LEGACY"];

impl<'a> Compiler<'a> {
    fn new(doc: &'a Document, kind: Kind, name: &str) -> Self {
        Self { doc, kind, b: Builder::default(), p: Program { name: name.into(), ..Default::default() }, scopes: vec![], inside: HashMap::new(), memo: HashMap::new(), busy: HashSet::new(), moved: false, correction: true, pass_index: 0.0, normal: None, glow: Some([0.0; 3]), fog: false, tables: vec![] }
    }
    fn finish(self) -> Program {
        let mut p = self.p; p.block = self.b.finish(); p.data = self.b.data; p.info.bump_correction = self.correction; p.info.constant_emission = self.glow; p.info.max_closures = p.info.max_closures.min(MAX_CLOSURES as u32);
        for o in &p.block.ops { match o.code { crate::ir::Code::Ask(Ask::Ao) => p.info.uses_ao = true, crate::ir::Code::Ask(Ask::Bevel) => p.info.uses_bevel = true, crate::ir::Code::Fn(Fn::Bump) => p.info.uses_bump = true, crate::ir::Code::Ask(Ask::Position) => p.info.uses_position = true, crate::ir::Code::Ask(Ask::RayLength | Ask::RayDepth | Ask::DiffuseDepth | Ask::GlossyDepth | Ask::TransparentDepth | Ask::TransmissionDepth) => p.info.uses_light_path = true, crate::ir::Code::Fn(Fn::Flag) if p.block.args[o.at as usize + 1] != flag::BACKFACING && p.block.args[o.at as usize + 1] != flag::CURVE => p.info.uses_light_path = true, _ => {} } }
        p
    }
    fn warn(&mut self, s: impl Into<String>) { let s = s.into(); if !self.p.warnings.contains(&s) { self.p.warnings.push(s); } }

    fn scope(&mut self, tree: &'a NodeTree, group: Option<&'a NodeGroup>, parent: Option<(usize, usize)>) -> usize {
        let (mut links, mut used) = (HashMap::new(), HashSet::new());
        for l in &tree.links {
            let (Some(a), Some(b)) = (tree.nodes.get_index_of(&l.from_node), tree.nodes.get_index_of(&l.to_node)) else { continue };
            if l.from_socket < tree.nodes[a].outputs.len() && l.to_socket < tree.nodes[b].inputs.len() { links.insert((b, l.to_socket), (a, l.from_socket)); used.insert((a, l.from_socket)); }
        }
        self.scopes.push(Scope { tree, group, parent, links, used }); self.scopes.len() - 1
    }
    fn node(&self, s: usize, n: usize) -> &'a Node { &self.scopes[s].tree.nodes[n] }

    /// The output an input takes its value from, through reroutes, muted nodes and group borders. `Err` holds a group's own input
    /// socket value to use instead; None: unlinked.
    fn source(&mut self, s: usize, n: usize, i: usize) -> Result<Option<Source>> {
        let (mut s, mut n, mut i) = (s, n, i);
        for _ in 0..100_000 {
            let Some(&(a, o)) = self.scopes[s].links.get(&(n, i)) else { return Ok(None) }; let q = self.node(s, a);
            if q.mute { match through(q, o, &self.scopes[s].links, a) { Some(k) => { n = a; i = k; continue; } None => return Ok(None) } }
            match q.idname.as_str() {
                "NodeReroute" => { n = a; i = 0; }
                "NodeGroupInput" => {
                    let Some((ps, pn)) = self.scopes[s].parent else { return Ok(None) }; let id = &q.outputs[o]; let g = self.node(ps, pn);
                    let Some(k) = g.inputs.iter().position(|x| x.identifier == id.identifier).or(if o < g.inputs.len() { Some(o) } else { None }) else { return Ok(None) };
                    let kind = self.scopes[s].group.and_then(|g| g.inputs.get(k)).map(|x| x.kind.clone()).unwrap_or_else(|| id.kind.clone());
                    if kind == "SHADER" { s = ps; n = pn; i = k; continue; }
                    return Ok(Some(Source::Border(ps, pn, k, want(&kind))));
                }
                "ShaderNodeGroup" => {
                    let gs = self.enter(s, a)?; let Some(gs) = gs else { return Ok(None) }; let t = self.scopes[gs].tree; let id = &q.outputs[o];
                    let outs = || t.nodes.iter().enumerate().filter(|(_, (_, x))| x.idname == "NodeGroupOutput" && !x.mute); let Some(k) = outs().find(|(_, (_, x))| x.props.bool("is_active_output")).or_else(|| outs().next()).map(|x| x.0) else { return Ok(None) };
                    let x = self.node(gs, k); let Some(j) = x.inputs.iter().position(|y| y.identifier == id.identifier).or(if o < x.inputs.len() { Some(o) } else { None }) else { return Ok(None) };
                    if id.kind == "SHADER" { s = gs; n = k; i = j; continue; }
                    return Ok(Some(Source::Border(gs, k, j, want(&id.kind))));
                }
                _ => return Ok(Some(Source::Node(s, a, o))),
            }
        }
        Err(XenError::invalid(format!("node links of '{}' run in a circle", self.p.name)))
    }
    /// The scope of a group node's tree.
    fn enter(&mut self, s: usize, n: usize) -> Result<Option<usize>> {
        if let Some(&g) = self.inside.get(&(s, n)) { return Ok(Some(g)); }
        let q = self.node(s, n); let Some(id) = q.group else { return Ok(None) }; let doc = self.doc; let Some(g) = doc.node_groups.get(id) else { return Ok(None) };
        let (mut k, mut depth) = (self.scopes[s].parent, 0); while let Some((p, _)) = k { k = self.scopes[p].parent; depth += 1; } if depth > 64 { return Err(XenError::invalid(format!("node group '{}' contains itself", g.name))); }
        let x = self.scope(&g.tree, Some(g), Some((s, n))); self.inside.insert((s, n), x); Ok(Some(x))
    }

    fn to(&mut self, g: Got, w: Want) -> Val {
        match (g, w) { (Got::F(v), Want::F) | (Got::Color(v) | Got::Vector(v), Want::Color | Want::Vector) => v, (Got::F(v), _) => call!(self, Splat, v), (Got::Color(v), Want::F) => call!(self, Luminance, v), (Got::Vector(v), Want::F) => call!(self, Average, v) }
    }
    fn wrap(v: Val, w: Want) -> Got { match w { Want::F => Got::F(v), Want::Color => Got::Color(v), Want::Vector => Got::Vector(v) } }
    fn literal(&mut self, v: &PropValue, w: Want) -> Val {
        let f = v.as_floats().map(|f| f.to_vec()).or_else(|| v.as_f64().map(|x| vec![x; if w == Want::F { 1 } else { 3 }])).unwrap_or_else(|| vec![0.0; 3]); let at = |i: usize| f.get(i).copied().unwrap_or(0.0) as f32;
        if w == Want::F { if f.len() >= 3 { return self.b.f((at(0) + at(1) + at(2)) / 3.0); } return self.b.f(at(0)); } self.b.v([at(0), at(1), at(2)])
    }
    /// What an input gets from its link; None when it counts as unlinked.
    fn linked(&mut self, s: usize, n: usize, i: usize, w: Want, cx: Cx) -> Result<Option<Val>> {
        Ok(match self.source(s, n, i)? {
            None => None,
            Some(Source::Border(s, n, i, t)) => {
                if let Some(v) = self.linked(s, n, i, t, cx)? { return Ok(Some(self.to(Self::wrap(v, t), w))); }
                let q = &self.node(s, n).inputs[i]; let hidden = q.hide_value || self.scopes[s].tree.nodes[n].group.and_then(|g| self.doc.node_groups.get(g)).and_then(|g| g.inputs.get(i)).is_some_and(|x| x.hide_value); if hidden { return Ok(None); }
                let v = self.literal(&q.default, t); Some(self.to(Self::wrap(v, t), w))
            }
            Some(Source::Node(s, a, o)) => self.output((s, a, o), cx)?.map(|g| self.to(g, w)),
        })
    }
    fn output(&mut self, at: At, cx: Cx) -> Result<Option<Got>> {
        if let Some(g) = self.memo.get(&(at, cx)) { return Ok(*g); }
        if !self.busy.insert((at, cx)) { return Err(XenError::invalid(format!("node links of '{}' run in a circle", self.p.name))); }
        let g = N { c: self, s: at.0, n: at.1, cx }.value(at.2)?; self.busy.remove(&(at, cx)); self.memo.insert((at, cx), g); Ok(g)
    }

    /// Adds a closure and what it says about the program: `may` bits, most lobes, kinds.
    fn emit(&mut self, f: Fn, args: &[Arg], may: u32, lobes: u32, kinds: &[u32]) { self.b.call(f, args); self.p.info.may |= may; self.p.info.max_closures += lobes; for k in kinds { self.p.info.kinds |= 1 << k; } }
    fn emission(&mut self, w: Val, color: Val, strength: Val) {
        let k = (self.b.known1(w), self.b.known(color), self.b.known1(strength)); if let (Some(w), Some(c), Some(s)) = k { let e = [c[0] * s * w, c[1] * s * w, c[2] * s * w]; if e == [0.0; 3] { return; }
        if let Some(g) = &mut self.glow { for (g, e) in g.iter_mut().zip(e) { *g += e; } } }
        else { if k.0 == Some(0.0) || k.2 == Some(0.0) || k.1.is_some_and(|c| c.iter().all(|x| *x == 0.0)) { return; } self.glow = None; }
        self.emit(Fn::CEmission, &[A(w), A(color), A(strength)], has::EMISSION, 0, &[]);
    }
    fn table(&mut self, t: Vec<f32>) -> u32 {
        let d = &self.b.data; let same = |&&(at, n): &&(u32, usize)| n == t.len() && d[at as usize..at as usize + n].iter().zip(&t).all(|(a, b)| a.to_bits() == b.to_bits());
        if let Some(&(at, _)) = self.tables.iter().find(same) { return at; } let at = d.len() as u32; self.tables.push((at, t.len())); self.b.data.extend(t); at
    }

    fn output_node(tree: &NodeTree, output: &str) -> Option<usize> {
        let mut best: Option<(u8, usize)> = None;
        for (i, (_, n)) in tree.nodes.iter().enumerate() {
            if n.idname != output || n.mute { continue; } let t = n.props.str("target"); if t == "EEVEE" { continue; }
            let score = if n.props.bool("is_active_output") { 2 } else { 0 } + (t == "CYCLES") as u8; if best.is_none_or(|b| score > b.0) { best = Some((score, i)); }
        }
        best.map(|b| b.1)
    }
    fn volume(mut self, tree: &'a NodeTree, output: &str) -> Result<Option<Program>> {
        let Some(o) = Self::output_node(tree, output) else { return Ok(None) }; let Some(i) = tree.nodes[o].input_index("Volume") else { return Ok(None) };
        big_stack(move || {
            self.fog = true; let s = self.scope(tree, None, None); let cx = Cx { ox: 0, oy: 0, late: true };
            match self.source(s, o, i)? {
                None => return Ok(None), Some(Source::Node(s, n, o)) if self.node(s, n).outputs[o].kind == "SHADER" => self.shader((s, n, o), cx)?,
                Some(_) => { let one = self.b.f(1.0); if let Some(c) = self.linked(s, o, i, Want::Color, cx)? { self.emission(one, c, one); } }
            }
            Ok(Some(self.finish()))
        })
    }
    fn tree(&mut self, tree: &'a NodeTree, output: &str, only_moves: bool) -> Result<()> {
        let s = self.scope(tree, None, None); let best = Self::output_node(tree, output);
        let Some(o) = best else { if self.kind == Kind::Light { return Ok(()); } self.warn("no active output node: nothing is shaded"); return Ok(()) };
        let n = self.node(s, o); let slot = |k: &str| n.input_index(k); let mut cx = Cx { ox: 0, oy: 0, late: false };
        let volume = match slot("Volume") { Some(v) => self.source(s, o, v)?.is_some(), None => false }; self.p.info.volume = volume;
        if !only_moves && let Some(d) = slot("Displacement") && self.source(s, o, d)?.is_some() {
            let normal = if self.moved { let (n, f) = (self.before(UNDISPLACED_NORMAL, [0.0; 2]), self.b.ask(Ask::Flags, &[])); let n = self.place(Fn::TransformNormal, n, Ask::ToObject); let n = call!(self, Vnormalize, n); call!(self, NegateBack, n, f) } else { self.b.ask(Ask::Normal, &[]) }; let w = 0.1f32; let mut h = vec![];
            for (x, y) in [(0.0, 0.0), (w, 0.0), (0.0, w)] { let c = Cx { ox: x.to_bits(), oy: y.to_bits(), late: false }; let v = match self.linked(s, o, d, Want::Vector, c)? { Some(v) => v, None => self.b.v([0.0; 3]) }; h.push(call!(self, Vdot, v, normal)); }
            let one = self.b.f(1.0); let n = self.bump(normal, [h[0], h[1], h[2]], one, one, w, false); if n != normal || self.moved { self.normal = Some(n); self.b.ask(Ask::SetNormal, &[A(n)]); }
        }
        cx.late = true;
        let Some(i) = slot("Surface") else { return Ok(()) };
        match self.source(s, o, i)? {
            None => { if volume { self.p.info.hollow = true; let (w, c) = (self.b.f(1.0), self.b.v([1.0; 3])); self.emit(Fn::CTransparent, &[A(w), A(c)], has::TRANSPARENT, 1, &[kind::TRANSPARENT]); } Ok(()) }
            Some(Source::Node(s, n, o)) => self.shader((s, n, o), cx),
            // A colour plugged into Surface shines, as Cycles converts it.
            Some(Source::Border(..)) => { let c = match self.linked(s, o, i, Want::Color, cx)? { Some(c) => c, None => return Ok(()) }; let one = self.b.f(1.0); self.emission(one, c, one); Ok(()) }
        }
    }
    /// The surface before it was displaced, in object space.
    fn before(&mut self, what: &str, o: [f32; 2]) -> Val { let a = AttributeRef::Geometry(what.into()); let t = &mut self.p.attributes; let i = t.iter().position(|x| *x == a).unwrap_or_else(|| { t.push(a); t.len() - 1 }); self.b.ask(Ask::Attribute, &[I(i as u32), I(o[0].to_bits()), I(o[1].to_bits())]).part(0, 3) }
    fn place(&mut self, f: Fn, v: Val, a: Ask) -> Val { let m = self.b.ask(a, &[]); self.b.call(f, &[A(v), A(m.part(0, 4)), A(m.part(4, 4)), A(m.part(8, 4))]) }
    fn bump(&mut self, n: Val, h: [Val; 3], strength: Val, distance: Val, width: f32, invert: bool) -> Val {
        if h[0] == h[1] && h[0] == h[2] || self.b.known1(strength).is_some_and(|s| s <= 0.0) || self.b.known1(distance) == Some(0.0) { return n; }
        let (dx, dy, w) = (self.b.ask(Ask::Dpdx, &[]), self.b.ask(Ask::Dpdy, &[]), self.b.f(width));
        let (dx, dy) = if self.moved && self.normal.is_none() { let p = self.before(UNDISPLACED, [0.0; 2]); let d = [[1.0, 0.0], [0.0, 1.0]].map(|o| { let q = self.before(UNDISPLACED, o); let d = call!(self, Vsub, q, p); self.place(Fn::TransformDir, d, Ask::ToWorld) }); (d[0], d[1]) } else { (dx, dy) }; call!(self, Bump, n, dx, dy, h[0], h[1], h[2], strength, distance, w, invert)
    }

    /// Follows the shader links from the output, giving each closure node the sum of its weights along all paths.
    fn shader(&mut self, root: At, cx: Cx) -> Result<()> {
        let (mut order, mut state, mut stack) = (vec![], HashMap::<(usize, usize), bool>::new(), vec![(root, false)]);
        while let Some((at, done)) = stack.pop() {
            let k = (at.0, at.1); if done { state.insert(k, true); order.push(at); continue; }
            match state.get(&k) { Some(true) => continue, Some(false) => return Err(XenError::invalid(format!("shader links of '{}' run in a circle", self.p.name))), None => {} }
            state.insert(k, false); stack.push((at, true)); let id = self.node(at.0, at.1).idname.as_str();
            let ins: &[usize] = match id { "ShaderNodeMixShader" => &[2, 1], "ShaderNodeAddShader" => &[1, 0], _ => &[] };
            for &i in ins { if let Some(Source::Node(s, n, o)) = self.source(at.0, at.1, i)? && self.node(s, n).outputs[o].kind == "SHADER" { if state.get(&(s, n)) == Some(&true) { continue; } stack.push(((s, n, o), false)); } }
        }
        let mut weights: HashMap<(usize, usize), Val> = HashMap::new(); let one = self.b.f(1.0); weights.insert((root.0, root.1), one);
        for &(s, n, o) in order.iter().rev() {
            let Some(&w) = weights.get(&(s, n)) else { continue }; if self.b.known1(w) == Some(0.0) { continue; } let q = self.node(s, n);
            let parts: Vec<(usize, Val)> = match q.idname.as_str() {
                "ShaderNodeMixShader" => { let f = N { c: self, s, n, cx }.f("Fac")?; let f = call!(self, Saturate, f); let g = call!(self, Sub, one, f); vec![(1, call!(self, Mul, w, g)), (2, call!(self, Mul, w, f))] }
                "ShaderNodeAddShader" => vec![(0, w), (1, w)], _ => { N { c: self, s, n, cx }.closure(o, w)?; continue }
            };
            for (i, w) in parts {
                match self.source(s, n, i)? {
                    Some(Source::Node(a, b, o)) if self.node(a, b).outputs[o].kind == "SHADER" => { let t = match weights.get(&(a, b)) { Some(&t) => call!(self, Add, t, w), None => w }; weights.insert((a, b), t); }
                    Some(_) => if let Some(c) = self.linked(s, n, i, Want::Color, cx)? { self.emission(w, c, one); }, None => {}
                }
            }
        }
        Ok(())
    }
}
enum Source { Node(usize, usize, usize), /// An input socket on the other side of a group's border, and the type the border has.
    Border(usize, usize, usize, Want) }

/// Which input a muted node passes to an output: the closest type wins, and a linked input beats an unlinked one before it.
fn through(q: &Node, out: usize, links: &HashMap<(usize, usize), (usize, usize)>, n: usize) -> Option<usize> {
    let rank = |a: &str, b: &str| -> i32 {
        let order: &[&str] = match b { "SHADER" => &["SHADER"], "RGBA" => &["RGBA", "VECTOR", "VALUE", "INT", "BOOLEAN"], "VECTOR" => &["VECTOR", "VALUE", "INT", "BOOLEAN", "RGBA"], "ROTATION" => &["ROTATION", "VECTOR"], "INT" => &["INT", "VALUE", "BOOLEAN", "RGBA", "VECTOR"], "BOOLEAN" => &["BOOLEAN", "INT", "VALUE", "RGBA", "VECTOR"], _ => &["VALUE", "INT", "BOOLEAN", "RGBA", "VECTOR"] };
        order.iter().position(|x| *x == a).map_or(-1, |i| 10 - i as i32)
    };
    let o = &q.outputs[out]; if matches!((q.idname.as_str(), o.identifier.as_str()), ("ShaderNodeRadialTiling" | "ShaderNodeTexEnvironment" | "ShaderNodeTexGradient" | "ShaderNodeTexImage" | "ShaderNodeTexMagic" | "ShaderNodeTexNoise" | "ShaderNodeTexSky" | "ShaderNodeTexVoronoi" | "ShaderNodeTexWave", _) | ("ShaderNodeTexWhiteNoise", "Color") | ("ShaderNodeVectorMath", "Value")) { return None; }
    let (mut best, mut at, mut linked) = (-1, None, false);
    for (i, s) in q.inputs.iter().enumerate() {
        if !visible(q, &s.identifier) || quiet(q, &s.identifier) { continue; } let r = rank(&s.kind, &o.kind); if r < 0 { continue; }
        let l = links.contains_key(&(n, i)); if r > best || l && !linked { best = r; at = Some(i); linked = l; }
    }
    at
}
/// Inputs a muted node never passes on.
fn quiet(q: &Node, id: &str) -> bool { matches!((q.idname.as_str(), id), ("ShaderNodeMix", "Factor_Float" | "Factor_Vector") | ("ShaderNodeMixRGB" | "ShaderNodeMixShader" | "ShaderNodeInvert" | "ShaderNodeRGBCurve" | "ShaderNodeVectorCurve" | "ShaderNodeHueSaturation", "Fac") | ("ShaderNodeFloatCurve", "Factor")) || id == "Weight" || matches!(q.idname.as_str(), "ShaderNodeTexBrick" | "ShaderNodeTexChecker") && !id.starts_with("Color") || q.idname == "ShaderNodeTexWhiteNoise" && id == "W" }
/// Sockets the node's settings leave in use.
fn visible(q: &Node, id: &str) -> bool {
    match q.idname.as_str() {
        "ShaderNodeMix" => match id { "Factor_Float" => q.props.str("data_type") != "VECTOR" || q.props.str("factor_mode") == "UNIFORM", "Factor_Vector" => q.props.str("data_type") == "VECTOR" && q.props.str("factor_mode") == "NON_UNIFORM", _ => id.ends_with(match q.props.str("data_type") { "VECTOR" => "_Vector", "RGBA" => "_Color", "ROTATION" => "_Rotation", _ => "_Float" }) },
        "ShaderNodeMapRange" => (q.props.str("data_type") == "FLOAT_VECTOR") == (id == "Vector" || id.ends_with("FLOAT3")), _ => true,
    }
}

/// A node being compiled.
struct N<'c, 'a> { c: &'c mut Compiler<'a>, s: usize, n: usize, cx: Cx }
impl<'a> N<'_, 'a> {
    fn q(&self) -> &'a Node { self.c.node(self.s, self.n) }
    fn prop(&self, k: &str) -> &'a str { self.q().props.str(k) }
    fn index(&self, k: &str) -> Result<usize> { self.q().input_index(k).ok_or_else(|| XenError::invalid(format!("{} has no input '{k}'", self.q().idname))) }
    fn linked(&mut self, k: &str, w: Want) -> Result<Option<Val>> { let i = self.index(k)?; self.c.linked(self.s, self.n, i, w, self.cx) }
    fn get(&mut self, k: &str, w: Want) -> Result<Val> { if let Some(v) = self.linked(k, w)? { return Ok(v); } let i = self.index(k)?; let q = self.q(); Ok(self.c.literal(&q.inputs[i].default, w)) }
    fn f(&mut self, k: &str) -> Result<Val> { self.get(k, Want::F) }
    fn col(&mut self, k: &str) -> Result<Val> { self.get(k, Want::Color) }
    fn v(&mut self, k: &str) -> Result<Val> { self.get(k, Want::Vector) }
    fn off(&mut self) -> [Arg; 2] { [I(self.cx.ox), I(self.cx.oy)] }
    fn ask(&mut self, a: Ask) -> Val { self.c.b.ask(a, &[]) }
    fn normal(&mut self) -> Val { match self.c.normal { Some(n) if self.cx.late => n, _ => self.ask(Ask::Normal) } }
    fn n_in(&mut self, k: &str) -> Result<Val> { Ok(match self.linked(k, Want::Vector)? { Some(v) => v, None => self.normal() }) }
    fn position(&mut self) -> Val { if self.c.moved && !self.cx.late { let p = self.c.before(UNDISPLACED, [self.cx.ox, self.cx.oy].map(f32::from_bits)); return self.c.place(Fn::TransformPoint, p, Ask::ToWorld); } let o = self.off(); self.c.b.ask(Ask::Position, &o) }
    fn attribute(&mut self, a: AttributeRef) -> Val { let t = &mut self.c.p.attributes; let i = t.iter().position(|x| *x == a).unwrap_or_else(|| { t.push(a); t.len() - 1 }); let o = self.off(); self.c.b.ask(Ask::Attribute, &[I(i as u32), o[0], o[1]]) }
    fn generated(&mut self) -> Val { if self.c.kind == Kind::Surface { self.attribute(AttributeRef::Generated).part(0, 3) } else { self.position() } }
    fn uv(&mut self, name: &str) -> Val {
        if self.c.fog { return self.c.b.v([0.0; 3]); }
        match self.c.kind { Kind::Surface => self.attribute(AttributeRef::Uv(name.into())).part(0, 3), Kind::World => self.c.b.v([0.0; 3]), Kind::Light => self.parametric() }
    }
    fn parametric(&mut self) -> Val { let o = self.off(); let uv = self.c.b.ask(Ask::Uv, &o); let z = self.c.b.f(0.0); let one = self.c.b.f(1.0); let a = call!(self.c, Sub, one, uv.x()); let a = call!(self.c, Sub, a, uv.y()); call!(self.c, Vec, a, uv.x(), z) }
    fn flag(&mut self, bit: u32) -> Val { let f = self.ask(Ask::Flags); call!(self.c, Flag, f, bit) }
    fn rows(&mut self, f: Fn, v: Val, a: Ask) -> Val { let m = self.ask(a); self.c.b.call(f, &[A(v), A(m.part(0, 4)), A(m.part(4, 4)), A(m.part(8, 4))]) }
    fn flip_z(&mut self, v: Val) -> Val { let k = self.c.b.v([1.0, 1.0, -1.0]); call!(self.c, Vmul, v, k) }
    fn split(&self, v: Val) -> [Got; 3] { [Got::F(v.x()), Got::F(v.y()), Got::F(v.z())] }
    /// An unlinked texture coordinate.
    fn coord(&mut self, default: fn(&mut Self) -> Val) -> Result<Val> { Ok(match self.linked("Vector", Want::Vector)? { Some(v) => v, None => default(self) }) }
    fn no(&self, what: &str) -> XenError { XenError::unsupported(format!("{what} (node {} in '{}')", self.q().idname, self.c.p.name)) }

    fn value(&mut self, out: usize) -> Result<Option<Got>> {
        use Got::{Color, Vector, F}; let q = self.q(); let o = q.outputs[out].identifier.as_str(); let zero = self.c.b.f(0.0); let one = self.c.b.f(1.0);
        if q.outputs[out].kind == "SHADER" { return Err(XenError::invalid(format!("the shader output of {} is linked to a value input in '{}'", q.idname, self.c.p.name))); }
        Ok(Some(match q.idname.as_str() {
            "ShaderNodeValue" => F(self.c.literal(&q.outputs[out].default, Want::F)), "ShaderNodeRGB" => Color(self.c.literal(&q.outputs[out].default, Want::Color)),
            "ShaderNodeMath" => { let v = self.math()?; F(if q.props.bool("use_clamp") { call!(self.c, Saturate, v) } else { v }) }
            "ShaderNodeVectorMath" => { let op = self.prop("operation"); let scalar = matches!(op, "DOT_PRODUCT" | "DISTANCE" | "LENGTH"); if scalar != (o == "Value") { return Ok(Some(if scalar { Vector(self.c.b.v([0.0; 3])) } else { F(zero) })); } let v = self.vector_math(op)?; if scalar { F(v) } else { Vector(v) } }
            "ShaderNodeMix" => self.mix(o)?,
            "ShaderNodeMixRGB" => { let (t, a, b) = (self.f("Fac")?, self.col("Color1")?, self.col("Color2")?); let t = call!(self.c, Saturate, t); let m = pick(&BLENDS, self.prop("blend_type"), "blend type")?; let r = self.blend(t, a, b, m); Color(if q.props.bool("use_clamp") { call!(self.c, Vsaturate, r) } else { r }) }
            "ShaderNodeMapRange" => {
                let m = pick(&["LINEAR", "STEPPED", "SMOOTHSTEP", "SMOOTHERSTEP"], self.prop("interpolation_type"), "interpolation")?; let c = q.props.bool("clamp");
                if o == "Vector" { let a = [self.v("Vector")?, self.v("From_Min_FLOAT3")?, self.v("From_Max_FLOAT3")?, self.v("To_Min_FLOAT3")?, self.v("To_Max_FLOAT3")?, if m == 1 { self.v("Steps_FLOAT3")? } else { self.c.b.v([0.0; 3]) }]; Vector(call!(self.c, VmapRange, a[0], a[1], a[2], a[3], a[4], a[5], m, c)) }
                else { let a = [self.f("Value")?, self.f("From Min")?, self.f("From Max")?, self.f("To Min")?, self.f("To Max")?, if m == 1 { self.f("Steps")? } else { zero }]; F(call!(self.c, MapRange, a[0], a[1], a[2], a[3], a[4], a[5], m, c)) }
            }
            "ShaderNodeClamp" => { let (a, b, c) = (self.f("Value")?, self.f("Min")?, self.f("Max")?); F(call!(self.c, Clamp, a, b, c, self.prop("clamp_type") == "RANGE")) }
            "ShaderNodeSeparateXYZ" => { let v = self.v("Vector")?; self.split(v)[out.min(2)] }
            "ShaderNodeCombineXYZ" => { let (x, y, z) = (self.f("X")?, self.f("Y")?, self.f("Z")?); Vector(call!(self.c, Vec, x, y, z)) }
            "ShaderNodeSeparateColor" => { let v = self.col("Color")?; let m = pick(&["RGB", "HSV", "HSL"], self.prop("mode"), "colour mode")?; let v = if m == 0 { v } else { call!(self.c, FromRgb, v, m) }; self.split(v)[out.min(2)] }
            "ShaderNodeCombineColor" => { let (x, y, z) = (self.f("Red")?, self.f("Green")?, self.f("Blue")?); let v = call!(self.c, Vec, x, y, z); let m = pick(&["RGB", "HSV", "HSL"], self.prop("mode"), "colour mode")?; Color(if m == 0 { v } else { call!(self.c, ToRgb, v, m) }) }
            "ShaderNodeHueSaturation" => { let (h, s, v, f, c) = (self.f("Hue")?, self.f("Saturation")?, self.f("Value")?, self.f("Fac")?, self.col("Color")?); Color(call!(self.c, HueSat, c, h, s, v, f)) }
            "ShaderNodeBrightContrast" => { let (c, b, k) = (self.col("Color")?, self.f("Bright")?, self.f("Contrast")?); Color(call!(self.c, BrightContrast, c, b, k)) }
            "ShaderNodeGamma" => { let (c, g) = (self.col("Color")?, self.f("Gamma")?); if self.c.b.known1(g) == Some(1.0) { return Ok(Some(Color(c))); } Color(call!(self.c, Gamma, c, g)) }
            "ShaderNodeInvert" => { let (f, c) = (self.f("Fac")?, self.col("Color")?); Color(call!(self.c, Invert, f, c)) }
            "ShaderNodeRGBToBW" => { let c = self.col("Color")?; F(call!(self.c, Luminance, c)) }
            "ShaderNodeBlackbody" => { let t = self.f("Temperature")?; Color(if self.c.b.known1(t).is_some() { call!(self.c, BlackbodyPlain, t) } else { call!(self.c, Blackbody, t) }) }
            "ShaderNodeWavelength" => { let t = self.f("Wavelength")?; Color(call!(self.c, Wavelength, t)) }
            "ShaderNodeValToRGB" => {
                let Some(PropValue::Ramp(r)) = q.props.get("color_ramp") else { return Err(self.no("a colour ramp without its stops")) }; let f = self.f("Fac")?; let t = self.c.table(ramp::ramp_table(r));
                let v = call!(self.c, ColorRamp, f, t, ramp::SIZE as u32, !(r.interpolation == "CONSTANT" && (r.color_mode == "RGB" || r.color_mode.is_empty()))); if o == "Alpha" { F(v.part(3, 1)) } else { Color(v.part(0, 3)) }
            }
            "ShaderNodeRGBCurve" | "ShaderNodeVectorCurve" => {
                let rgb = q.idname == "ShaderNodeRGBCurve"; let (f, v) = (self.f("Fac")?, if rgb { self.col("Color")? } else { self.v("Vector")? }); let w = |v| if rgb { Color(v) } else { Vector(v) };
                let Some(PropValue::Curves(m)) = q.props.get("mapping") else { return Ok(Some(w(v))) }; let (t, lo, hi) = ramp::curve_table(m, 3, rgb, 4); let t = self.c.table(t); let (lo, hi) = (self.c.b.f(lo), self.c.b.f(hi)); w(call!(self.c, Curves, f, v, lo, hi, t, ramp::SIZE as u32, m.extend != "HORIZONTAL"))
            }
            "ShaderNodeFloatCurve" => { let (f, v) = (self.f("Factor")?, self.f("Value")?); let Some(PropValue::Curves(m)) = q.props.get("mapping") else { return Ok(Some(F(v))) }; let (t, lo, hi) = ramp::curve_table(m, 1, false, 1); let t = self.c.table(t); let (lo, hi) = (self.c.b.f(lo), self.c.b.f(hi)); F(call!(self.c, FloatCurve, f, v, lo, hi, t, ramp::SIZE as u32, m.extend != "HORIZONTAL")) }
            "ShaderNodeMapping" => { let k = pick(&["POINT", "TEXTURE", "VECTOR", "NORMAL"], self.prop("vector_type"), "mapping type")?; let (v, l, r, s) = (self.v("Vector")?, if k < 2 { self.v("Location")? } else { self.c.b.v([0.0; 3]) }, self.v("Rotation")?, self.v("Scale")?); Vector(self.mapping(v, l, r, s, k)) }
            "ShaderNodeVectorRotate" => {
                let (v, c, inv) = (self.v("Vector")?, self.v("Center")?, q.props.bool("invert")); let k = pick(&["AXIS_ANGLE", "X_AXIS", "Y_AXIS", "Z_AXIS", "EULER_XYZ"], self.prop("rotation_type"), "rotation type")?;
                if k == 4 { let r = self.v("Rotation")?; return Ok(Some(Vector(call!(self.c, RotateEuler, v, c, r, inv)))); }
                let ax = if k == 0 { self.v("Axis")? } else { self.c.b.v(std::array::from_fn(|i| (i as u32 + 1 == k) as u32 as f32)) }; let a = self.f("Angle")?; Vector(call!(self.c, RotateAxis, v, c, ax, a, inv))
            }
            "ShaderNodeVectorTransform" => Vector(self.vector_transform()?),
            "ShaderNodeNormal" => { let d = self.c.literal(&q.outputs[0].default, Want::Vector); let d = call!(self.c, Vnormalize, d); if o == "Dot" { let n = self.v("Normal")?; let n = call!(self.c, Vnormalize, n); F(call!(self.c, Vdot, d, n)) } else { Vector(d) } }
            "ShaderNodeNewGeometry" => match o {
                "Position" => Vector(self.position()), "Normal" => Vector(self.normal()), "True Normal" => Vector(self.ask(Ask::Ng)), "Incoming" => Vector(self.ask(Ask::Incoming)), "Tangent" => Vector(self.tangent()), "Parametric" => Vector(self.parametric()),
                "Backfacing" => F(self.flag(flag::BACKFACING)), "Pointiness" if self.c.kind == Kind::Surface => F(self.attribute(AttributeRef::Pointiness).x()), "Random Per Island" if self.c.kind == Kind::Surface => F(self.attribute(AttributeRef::RandomPerIsland).x()), _ => F(zero),
            },
            "ShaderNodeTexCoord" => self.tex_coord(o)?,
            "ShaderNodeUVMap" => { if q.props.bool("from_instancer") { return Err(self.no("UV from the instancer")); } let u = self.prop("uv_map"); Vector(self.uv(u)) }
            "ShaderNodeAttribute" => {
                let n = self.prop("attribute_name").to_string(); let t = self.prop("attribute_type"); if n.is_empty() || self.c.kind != Kind::Surface && t != "VIEW_LAYER" { return Ok(Some(match o { "Color" => Color(self.c.b.v([0.0; 3])), "Vector" => Vector(self.c.b.v([0.0; 3])), _ => F(zero) })); }
                let v = self.attribute(match t { "OBJECT" => AttributeRef::Object(n), "INSTANCER" => AttributeRef::Instancer(n), "VIEW_LAYER" => AttributeRef::ViewLayer(n), _ => AttributeRef::Geometry(n) });
                match o { "Color" => Color(v.part(0, 3)), "Vector" => Vector(v.part(0, 3)), "Alpha" => F(v.part(3, 1)), _ => F(call!(self.c, Average, v.part(0, 3))) }
            }
            "ShaderNodeVertexColor" => { if self.c.kind != Kind::Surface { return Ok(Some(if o == "Alpha" { F(zero) } else { Color(self.c.b.v([0.0; 3])) })); } let n = self.prop("layer_name").to_string(); let v = self.attribute(AttributeRef::Color(n)); if o == "Alpha" { F(v.part(3, 1)) } else { Color(v.part(0, 3)) } }
            "ShaderNodeObjectInfo" => match o {
                "Location" => { if self.c.kind == Kind::World { return Ok(Some(Vector(self.c.b.v([0.0; 3])))); } let m = self.ask(Ask::ToWorld); Vector(call!(self.c, Vec, m.part(3, 1), m.part(7, 1), m.part(11, 1))) }
                "Material Index" => F(self.c.b.f(self.c.pass_index)), _ if self.c.kind == Kind::World => if o == "Color" { Color(self.c.b.v([0.0; 3])) } else { F(zero) },
                _ => { let m = self.ask(Ask::ObjectProps); match o { "Color" => Color(m.part(0, 3)), "Alpha" => F(m.part(3, 1)), "Object Index" => F(m.part(4, 1)), _ => F(m.part(5, 1)) } }
            },
            "ShaderNodeLightPath" => F(match o {
                "Is Camera Ray" => self.flag(flag::CAMERA), "Is Shadow Ray" => self.flag(flag::SHADOW), "Is Diffuse Ray" => self.flag(flag::DIFFUSE), "Is Glossy Ray" => self.flag(flag::GLOSSY), "Is Singular Ray" => self.flag(flag::SINGULAR), "Is Reflection Ray" => self.flag(flag::REFLECT), "Is Transmission Ray" => self.flag(flag::TRANSMIT), "Is Volume Scatter Ray" => self.flag(flag::VOLUME_SCATTER),
                "Ray Length" => self.ask(Ask::RayLength), "Ray Depth" => self.ask(Ask::RayDepth), "Diffuse Depth" => self.ask(Ask::DiffuseDepth), "Glossy Depth" => self.ask(Ask::GlossyDepth), "Transparent Depth" => self.ask(Ask::TransparentDepth), "Transmission Depth" => self.ask(Ask::TransmissionDepth), _ => { self.c.warn(format!("Light Path '{o}' reads 0")); zero }
            }),
            "ShaderNodeCameraData" => { let p = self.position(); let p = self.rows(Fn::TransformPoint, p, Ask::ToCamera); let p = self.flip_z(p); match o { "View Vector" => Vector(call!(self.c, Vnormalize, p)), "View Z Depth" => F(p.z()), _ => F(call!(self.c, Vlength, p)) } }
            "ShaderNodeHairInfo" => {
                if self.c.kind != Kind::Surface { return Ok(Some(if o == "Tangent Normal" { Vector(self.c.b.v([0.0; 3])) } else { F(zero) })); } let strand = self.flag(flag::CURVE);
                match o {
                    "Is Strand" => F(strand),
                    "Tangent Normal" => { let (i, t) = (self.ask(Ask::Incoming), self.ask(Ask::Dpdu)); let t = call!(self.c, Vnormalize, t); let k = call!(self.c, Vdot, t, i); let a = call!(self.c, Vscale, t, k); let n = call!(self.c, Vsub, i, a); let n = call!(self.c, Vnormalize, n); Vector(call!(self.c, Vscale, n, strand)) }
                    _ => { let h = self.attribute(AttributeRef::Hair); let x = match o { "Intercept" => h.x(), "Length" => h.y(), "Random" => h.z(), _ => h.part(3, 1) }; F(call!(self.c, Mul, x, strand)) }
                }
            }
            "ShaderNodeVolumeInfo" => {
                let n = match o { "Color" => "color", "Density" => "density", "Flame" => "flame", _ => "temperature" }; if !self.c.fog || self.c.kind == Kind::World { return Ok(Some(if n == "color" { Color(self.c.b.v([0.0; 3])) } else { F(zero) })); }
                let v = self.attribute(AttributeRef::Grid(n.into())); if n == "color" { Color(v.part(0, 3)) } else { F(call!(self.c, Average, v.part(0, 3))) }
            }
            "ShaderNodeFresnel" => { let (i, n, w, f) = (self.f("IOR")?, self.n_in("Normal")?, self.ask(Ask::Incoming), self.ask(Ask::Flags)); F(call!(self.c, Fresnel, i, n, w, f)) }
            "ShaderNodeLayerWeight" => { let (b, n, w, f) = (self.f("Blend")?, self.n_in("Normal")?, self.ask(Ask::Incoming), self.ask(Ask::Flags)); F(if o == "Fresnel" { call!(self.c, LayerFresnel, b, n, w, f) } else { call!(self.c, LayerFacing, b, n, w) }) }
            "ShaderNodeLightFalloff" => { let (s, m, t) = (self.f("Strength")?, self.f("Smooth")?, self.ask(Ask::RayLength)); F(call!(self.c, LightFalloff, s, m, t, out.min(2) as u32)) }
            "ShaderNodeTangent" => Vector(self.tangent_node()?),
            "ShaderNodeNormalMap" => Vector(self.normal_map()?),
            "ShaderNodeBump" => Vector(self.bump()?),
            "ShaderNodeDisplacement" => {
                let (h, m, s) = (self.f("Height")?, self.f("Midlevel")?, self.f("Scale")?); let h = call!(self.c, Sub, h, m); let h = call!(self.c, Mul, h, s); let mut n = self.n_in("Normal")?;
                if self.prop("space") == "WORLD" { return Ok(Some(Vector(call!(self.c, Vscale, n, h)))); }
                n = self.rows(Fn::TransformNormal, n, Ask::ToWorld); let d = call!(self.c, Vscale, n, h); Vector(self.rows(Fn::TransformDir, d, Ask::ToWorld))
            }
            "ShaderNodeVectorDisplacement" => {
                let (v, m, s) = (self.v("Vector")?, self.f("Midlevel")?, self.f("Scale")?); let m = call!(self.c, Splat, m); let v = call!(self.c, Vsub, v, m); let mut d = call!(self.c, Vscale, v, s); let sp = self.prop("space"); if sp == "WORLD" { return Ok(Some(Vector(d))); }
                if sp == "TANGENT" {
                    let n = self.normal(); let n = self.rows(Fn::TransformNormal, n, Ask::ToWorld); let t = self.attribute(AttributeRef::UvTangent(String::new())); let b = call!(self.c, Vmath, n, t.part(0, 3), n, zero, 1u32); let b = call!(self.c, Vnormalize, b); let b = call!(self.c, Vscale, b, t.part(3, 1));
                    let x = call!(self.c, Vscale, t.part(0, 3), d.x()); let y = call!(self.c, Vscale, n, d.y()); let z = call!(self.c, Vscale, b, d.z()); let q = call!(self.c, Vadd, x, y); d = call!(self.c, Vadd, q, z);
                }
                Vector(self.rows(Fn::TransformDir, d, Ask::ToWorld))
            }
            "ShaderNodePointInfo" => { if self.c.kind != Kind::Surface { return Ok(Some(if o == "Position" { Vector(self.c.b.v([0.0; 3])) } else { F(zero) })); } if o == "Random" { F(self.attribute(AttributeRef::Geometry(POINT_RANDOM.into())).x()) } else { let a = self.attribute(AttributeRef::Geometry(POINT.into())); if o == "Position" { Vector(a.part(0, 3)) } else { F(a.part(3, 1)) } } }
            "ShaderNodeRaycast" => {
                let p = match self.linked("Position", Want::Vector)? { Some(v) => v, None => self.position() }; let d = match self.linked("Direction", Want::Vector)? { Some(v) => v, None => self.normal() }; let far = self.f("Length")?;
                let r = self.c.b.ask(Ask::Raycast, &[A(p), A(d), A(far), I(q.props.bool("only_local") as u32), I(self.cx.ox), I(self.cx.oy)]);
                match o { "Is Hit" => F(r.part(0, 1)), "Self Hit" => F(r.part(1, 1)), "Hit Distance" => F(r.part(2, 1)), "Hit Normal" => Vector(r.part(3, 3)), "Hit Position" => { let k = call!(self.c, Vscale, d, r.part(2, 1)); let h = call!(self.c, Vadd, p, k); Vector(call!(self.c, Vscale, h, r.part(0, 1))) } _ => return Err(self.no("attributes of what a ray hits")) }
            }
            "ShaderNodeAmbientOcclusion" => { let (d, n) = (self.f("Distance")?, self.n_in("Normal")?); let n = call!(self.c, Vnormalize, n); let k = self.c.b.ask(Ask::Ao, &[A(n), A(d), I(q.props.i32("samples").clamp(1, 1024) as u32), I(q.props.bool("inside") as u32), I(q.props.bool("only_local") as u32)]); if o == "AO" { F(k) } else { let c = self.col("Color")?; Color(call!(self.c, Vscale, c, k)) } }
            "ShaderNodeBevel" => {
                let r = self.f("Radius")?; let b = self.c.b.ask(Ask::Bevel, &[A(r), I(q.props.i32("samples").clamp(1, 1024) as u32)]);
                match self.linked("Normal", Want::Vector)? { None => Vector(b), Some(n) => { let m = self.normal(); let d = call!(self.c, Vsub, b, m); let s = call!(self.c, Vadd, n, d); Vector(call!(self.c, Vnormalize, s)) } }
            }
            "ShaderNodeWireframe" => { let s = self.f("Size")?; let w = self.off(); F(self.c.b.ask(Ask::Wireframe, &[A(s), I(q.props.bool("use_pixel_size") as u32), w[0], w[1]])) }
            "ShaderNodeSqueeze" => { let (v, w, c) = (self.f("Value")?, self.f("Width")?, self.f("Center")?); let d = call!(self.c, Sub, v, c); let e = call!(self.c, Mul, d, w); let k = self.c.b.f(std::f32::consts::E); let n = call!(self.c, Sub, zero, e); let p = call!(self.c, Pow, k, n); let s = call!(self.c, Add, one, p); F(call!(self.c, Div, one, s)) }
            "ShaderNodeShaderToRGB" => return Err(self.no("Shader to RGB works only in EEVEE")),
            t if t.starts_with("ShaderNodeTex") || t == "ShaderNodeRadialTiling" => return self.texture(o).map(Some),
            _ => return Err(self.no("this node type")),
        }))
    }

    fn blend(&mut self, t: Val, a: Val, b: Val, m: u32) -> Val { if m == 0 { call!(self.c, Vmix, t, a, b) } else { call!(self.c, Blend, t, a, b, m) } }
    fn mix(&mut self, out: &str) -> Result<Got> {
        let q = self.q(); let clamp = q.props.bool("clamp_factor");
        Ok(match out {
            "Result_Float" => { let (t, a, b) = (self.f("Factor_Float")?, self.f("A_Float")?, self.f("B_Float")?); let t = if clamp { call!(self.c, Saturate, t) } else { t }; Got::F(call!(self.c, Mix, t, a, b)) }
            "Result_Vector" => {
                let (a, b) = (self.v("A_Vector")?, self.v("B_Vector")?);
                if self.prop("factor_mode") == "NON_UNIFORM" { let t = self.v("Factor_Vector")?; let t = if clamp { call!(self.c, Vsaturate, t) } else { t }; Got::Vector(call!(self.c, Vmix3, t, a, b)) } else { let t = self.f("Factor_Float")?; let t = if clamp { call!(self.c, Saturate, t) } else { t }; Got::Vector(call!(self.c, Vmix, t, a, b)) }
            }
            "Result_Color" => { let (t, a, b) = (self.f("Factor_Float")?, self.col("A_Color")?, self.col("B_Color")?); let t = if clamp { call!(self.c, Saturate, t) } else { t }; let m = pick(&BLENDS, self.prop("blend_type"), "blend type")?; let r = self.blend(t, a, b, m); Got::Color(if q.props.bool("clamp_result") { call!(self.c, Vsaturate, r) } else { r }) }
            _ => return Err(self.no("mixing rotations")),
        })
    }
    fn math(&mut self) -> Result<Val> {
        let op = self.prop("operation"); let a = self.f("Value")?; let one = |f: Fn, s: &mut Self| s.c.b.call(f, &[A(a)]);
        Ok(match op { "SQRT" => one(Fn::Sqrt, self), "ABSOLUTE" => one(Fn::Abs, self), "FLOOR" => one(Fn::Floor, self), "FRACT" => one(Fn::Fract, self), "SINE" => one(Fn::Sine, self), "COSINE" => one(Fn::Cosine, self),
            _ => {
                let two = match op { "ADD" => Some(Fn::Add), "SUBTRACT" => Some(Fn::Sub), "MULTIPLY" => Some(Fn::Mul), "DIVIDE" => Some(Fn::Div), "POWER" => Some(Fn::Pow), "MINIMUM" => Some(Fn::Min), "MAXIMUM" => Some(Fn::Max), "LESS_THAN" => Some(Fn::Less), "GREATER_THAN" => Some(Fn::Greater), _ => None };
                if let Some(f) = two { let b = self.f("Value_001")?; if op == "POWER" && self.c.b.known1(b) == Some(1.0) { return Ok(a); } return Ok(self.c.b.call(f, &[A(a), A(b)])); }
                if op == "MULTIPLY_ADD" { let (b, c) = (self.f("Value_001")?, self.f("Value_002")?); return Ok(call!(self.c, Madd, a, b, c)); }
                const OPS: [&str; 25] = ["LOGARITHM", "INVERSE_SQRT", "EXPONENT", "SIGN", "COMPARE", "SMOOTH_MIN", "SMOOTH_MAX", "ROUND", "CEIL", "TRUNC", "MODULO", "FLOORED_MODULO", "WRAP", "SNAP", "PINGPONG", "TANGENT", "ARCSINE", "ARCCOSINE", "ARCTANGENT", "ARCTAN2", "SINH", "COSH", "TANH", "RADIANS", "DEGREES"];
                let k = pick(&OPS, op, "math operation")?; let z = self.c.b.f(0.0); let b = if matches!(k, 0 | 4..=6 | 10..=14 | 19) { self.f("Value_001")? } else { z }; let c = if matches!(k, 4..=6 | 12) { self.f("Value_002")? } else { z }; call!(self.c, Math, a, b, c, k)
            }
        })
    }
    fn vector_math(&mut self, op: &str) -> Result<Val> {
        let a = self.v("Vector")?;
        Ok(match op {
            "ADD" => { let b = self.v("Vector_001")?; call!(self.c, Vadd, a, b) } "SUBTRACT" => { let b = self.v("Vector_001")?; call!(self.c, Vsub, a, b) } "MULTIPLY" => { let b = self.v("Vector_001")?; call!(self.c, Vmul, a, b) }
            "MULTIPLY_ADD" => { let (b, c) = (self.v("Vector_001")?, self.v("Vector_002")?); call!(self.c, Vmadd, a, b, c) } "SCALE" => { let k = self.f("Scale")?; call!(self.c, Vscale, a, k) } "NORMALIZE" => call!(self.c, Vnormalize, a), "ABSOLUTE" => call!(self.c, Vabs, a),
            "DOT_PRODUCT" => { let b = self.v("Vector_001")?; call!(self.c, Vdot, a, b) } "DISTANCE" => { let b = self.v("Vector_001")?; call!(self.c, Vdistance, a, b) } "LENGTH" => call!(self.c, Vlength, a),
            _ => {
                const OPS: [&str; 20] = ["DIVIDE", "CROSS_PRODUCT", "PROJECT", "REFLECT", "REFRACT", "FACEFORWARD", "SNAP", "ROUND", "FLOOR", "CEIL", "MODULO", "WRAP", "FRACTION", "POWER", "SIGN", "MINIMUM", "MAXIMUM", "SINE", "COSINE", "TANGENT"];
                let k = pick(&OPS, op, "vector math operation")?; let z = self.c.b.v([0.0; 3]); let b = if matches!(k, 0..=6 | 10 | 11 | 13 | 15 | 16) { self.v("Vector_001")? } else { z }; let c = if matches!(k, 5 | 11) { self.v("Vector_002")? } else { z }; let s = if k == 4 { self.f("Scale")? } else { self.c.b.f(0.0) }; call!(self.c, Vmath, a, b, c, s, k)
            }
        })
    }
    fn mapping(&mut self, v: Val, l: Val, r: Val, s: Val, k: u32) -> Val {
        // Most mappings only move and stretch.
        if self.c.b.known(r).is_some_and(|r| r == [0.0; 3]) && matches!(k, 0 | 2) { let m = call!(self.c, Vmul, v, s); return if k == 0 { call!(self.c, Vadd, m, l) } else { m }; }
        call!(self.c, Mapping, v, l, r, s, k)
    }
    fn vector_transform(&mut self) -> Result<Val> {
        let (from, to, t) = (self.prop("convert_from"), self.prop("convert_to"), self.prop("vector_type")); let mut v = self.v("Vector")?; if from == to { return Ok(v); }
        let object = self.c.kind != Kind::World; let f = match t { "POINT" => Fn::TransformPoint, "NORMAL" => Fn::TransformNormal, _ => Fn::TransformDir }; let n = t == "NORMAL";
        // Normals go by the inverse's transpose. Cycles' camera looks along +z.
        match from { "CAMERA" => { v = self.flip_z(v); v = self.rows(f, v, if n { Ask::ToCamera } else { Ask::CameraToWorld }); } "OBJECT" if object => v = self.rows(f, v, if n { Ask::ToObject } else { Ask::ToWorld }), _ => {} }
        match to { "CAMERA" => { v = self.rows(f, v, if n { Ask::CameraToWorld } else { Ask::ToCamera }); v = self.flip_z(v); } "OBJECT" if object => v = self.rows(f, v, if n { Ask::ToWorld } else { Ask::ToObject }), _ => {} }
        Ok(v)
    }
    fn tex_coord(&mut self, o: &str) -> Result<Got> {
        let q = self.q(); let surface = self.c.kind == Kind::Surface; if q.props.bool("from_instancer") && matches!(o, "Generated" | "UV") { return Err(self.no("coordinates from the instancer")); }
        Ok(Got::Vector(match o {
            "Generated" => self.generated(), "UV" => self.uv(""),
            "Normal" => {
                if self.c.kind == Kind::World { return Ok(Got::Vector(self.normal())); }
                if self.cx.ox != 0 || self.cx.oy != 0 { let n = self.object_normal(); let f = self.ask(Ask::Flags); let n = call!(self.c, NegateBack, n, f); call!(self.c, Vnormalize, n) } else { let n = self.normal(); self.rows(Fn::TransformNormal, n, Ask::ToWorld) }
            }
            "Object" => {
                let p = self.position();
                if let Some(id) = q.props.object("object") { let t = &mut self.c.p.objects; let i = t.iter().position(|x| *x == id).unwrap_or_else(|| { t.push(id); t.len() - 1 }); let m = self.c.b.ask(Ask::OtherToObject, &[I(i as u32)]); call!(self.c, TransformPoint, p, m.part(0, 4), m.part(4, 4), m.part(8, 4)) }
                else if self.c.kind == Kind::World { p } else { self.rows(Fn::TransformPoint, p, Ask::ToObject) }
            }
            "Camera" => { let p = self.position(); let f = if surface || self.c.kind == Kind::Light { Fn::TransformPoint } else { Fn::TransformDir }; let p = self.rows(f, p, Ask::ToCamera); self.flip_z(p) }
            "Window" => { let mut p = self.position(); if self.c.kind == Kind::World { let m = self.ask(Ask::CameraToWorld); let e = call!(self.c, Vec, m.part(3, 1), m.part(7, 1), m.part(11, 1)); p = call!(self.c, Vadd, p, e); } self.rows(Fn::Window, p, Ask::ToWindow) }
            _ => { let i = self.ask(Ask::Incoming); if self.c.kind == Kind::World { i } else { let n = self.normal(); call!(self.c, Reflection, i, n) } }
        }))
    }
    /// The interpolated object-space normal, not normalised and not turned to the viewer.
    fn object_normal(&mut self) -> Val { let a = self.attribute(AttributeRef::Geometry(OBJECT_NORMAL.into())); let (n, f) = (self.ask(Ask::Normal), self.ask(Ask::Flags)); let n = call!(self.c, NegateBack, n, f); let n = self.rows(Fn::TransformNormal, n, Ask::ToWorld); call!(self.c, OrVector, a, n) }
    fn tangent(&mut self) -> Val {
        let du = self.ask(Ask::Dpdu); if self.c.kind != Kind::Surface { return du; } let cx = self.cx; self.cx = Cx { ox: 0, oy: 0, late: cx.late }; let g = self.generated(); self.cx = cx; let t = call!(self.c, RadialTangent, g, 2u32); let t = self.rows(Fn::TransformNormal, t, Ask::ToObject);
        let n = self.normal(); let t = call!(self.c, OrthogonalTangent, n, t); let c = self.flag(flag::CURVE); let d = call!(self.c, Vnormalize, du); call!(self.c, Vmix, c, t, d)
    }
    fn tangent_node(&mut self) -> Result<Val> {
        let t = if self.prop("direction_type") == "UV_MAP" { let u = self.prop("uv_map").to_string(); if self.c.kind != Kind::Surface { return Ok(self.c.b.v([0.0; 3])); } self.attribute(AttributeRef::UvTangent(u)).part(0, 3) } else { let a = pick(&AXES, self.prop("axis"), "axis")?; let g = self.generated(); call!(self.c, RadialTangent, g, a) };
        let t = self.rows(Fn::TransformNormal, t, Ask::ToObject); let n = self.normal(); Ok(call!(self.c, OrthogonalTangent, n, t))
    }
    fn normal_map(&mut self) -> Result<Val> {
        let q = self.q(); let n = self.normal(); if self.c.kind != Kind::Surface { return Ok(n); } let (c, s) = (self.col("Color")?, self.f("Strength")?); let green = self.prop("convention") == "DIRECTX"; let f = self.ask(Ask::Flags); let _ = q;
        let sp = self.prop("space"); let zero = self.c.b.f(0.0); let one = self.c.b.f(1.0);
        if sp == "TANGENT" {
            let cx = self.cx; self.cx = Cx { ox: 0, oy: 0, late: cx.late }; let u = self.prop("uv_map").to_string(); let t = self.attribute(AttributeRef::UvTangent(u)); let m = self.object_normal(); self.cx = cx;
            let r = call!(self.c, NormalMapTangent, c, s, t, m, green); let v = self.rows(Fn::TransformNormal, r.part(0, 3), Ask::ToObject); let v = call!(self.c, NegateBack, v, f); return Ok(call!(self.c, OrNormal, v, r.part(3, 1), n));
        }
        let mut v = call!(self.c, NormalMapVector, c, sp.starts_with("BLENDER")); if green { let k = self.c.b.v([1.0, -1.0, 1.0]); v = call!(self.c, Vmul, v, k); }
        v = if sp.ends_with("OBJECT") { self.rows(Fn::TransformNormal, v, Ask::ToObject) } else { call!(self.c, Vnormalize, v) }; let v = call!(self.c, NegateBack, v, f); let v = call!(self.c, NormalStrength, v, n, s); let _ = zero; Ok(call!(self.c, OrNormal, v, one, n))
    }
    fn bump(&mut self) -> Result<Val> {
        let q = self.q(); let n = self.n_in("Normal")?; let (s, d) = (self.f("Strength")?, self.f("Distance")?); let w = q.input("Filter Width").and_then(|x| x.default.as_f64()).unwrap_or(0.1) as f32; let cx = self.cx; let i = self.index("Height")?;
        let (x, y) = (f32::from_bits(cx.ox), f32::from_bits(cx.oy)); let mut h = vec![];
        for (a, b) in [(0.0, 0.0), (w, 0.0), (0.0, w)] { let c = Cx { ox: (x + a).to_bits(), oy: (y + b).to_bits(), late: cx.late }; match self.c.linked(self.s, self.n, i, Want::F, c)? { Some(v) => h.push(v), None => return Ok(n) } }
        Ok(self.c.bump(n, [h[0], h[1], h[2]], s, d, w, q.props.bool("invert")))
    }

    fn image(&mut self, uv: Val, env: bool, alpha_used: bool) -> Result<Option<Val>> {
        let q = self.q(); let Some(DataRef::Image(id)) = q.props.get("image").and_then(|v| v.as_ref()) else { return Ok(None) }; let doc = self.c.doc; let Some(im) = doc.images.get(id) else { return Ok(None) };
        let (space, bytes) = crate::texture::encoding(im)?; let interpolation = match self.prop("interpolation") { "Closest" => Interpolation::Closest, "Cubic" => Interpolation::Cubic, "Smart" => Interpolation::Smart, _ => Interpolation::Linear };
        let extension = if env { Extension::Repeat } else { match self.prop("extension") { "EXTEND" => Extension::Extend, "CLIP" => Extension::Clip, "MIRROR" => Extension::Mirror, _ => Extension::Repeat } };
        let r = TextureRef { image: id, interpolation, extension }; let t = &mut self.c.p.textures; let i = t.iter().position(|x| *x == r).unwrap_or_else(|| { t.push(r); t.len() - 1 });
        let straight = alpha_used && crate::texture::premultiplied(im); let v = self.c.b.ask(Ask::Texture, &[I(i as u32), A(uv)]); let srgb = bytes && space == crate::texture::Space::Srgb;
        Ok(Some(if straight || srgb { call!(self.c, ImageDecode, v, straight, srgb) } else { v }))
    }
    fn texture(&mut self, o: &str) -> Result<Got> {
        use Got::{Color, Vector, F}; let q = self.q(); let zero = self.c.b.f(0.0); let one = self.c.b.f(1.0); let z3 = self.c.b.v([0.0; 3]);
        Ok(match q.idname.as_str() {
            "ShaderNodeTexImage" => {
                let alpha = q.output_index("Alpha").is_some_and(|a| self.c.scopes[self.s].used.contains(&(self.n, a))); let p = self.coord(|s| s.uv(""))?;
                let v = match self.prop("projection") {
                    "BOX" => {
                        let n = self.normal(); let n = if self.c.kind == Kind::World { n } else { self.rows(Fn::TransformNormal, n, Ask::ToWorld) }; let b = self.c.b.f(q.props.f32("projection_blend")); let w = call!(self.c, BoxWeights, n, b); let mut t = vec![];
                        for k in 0..3u32 { let uv = call!(self.c, BoxUv, p, n, k); match self.image(uv, false, alpha)? { Some(v) => t.push(v), None => return Ok(if o == "Alpha" { F(one) } else { Color(self.c.b.v([1.0, 0.0, 1.0])) }) } }
                        Some(call!(self.c, BoxMix, t[0], t[1], t[2], w))
                    }
                    m => { let uv = if m == "FLAT" { p.part(0, 2) } else { call!(self.c, ImageUv, p, pick(&["FLAT", "SPHERE", "TUBE"], m, "projection")?) }; self.image(uv, false, alpha)? }
                };
                match (v, o) { (None, "Alpha") => F(one), (None, _) => Color(self.c.b.v([1.0, 0.0, 1.0])), (Some(v), "Alpha") => F(v.part(3, 1)), (Some(v), _) => Color(v.part(0, 3)) }
            }
            "ShaderNodeTexEnvironment" => { let p = self.coord(|s| s.position())?; let uv = call!(self.c, EnvUv, p, self.prop("projection") == "MIRROR_BALL"); match self.image(uv, true, false)? { Some(v) => Color(v.part(0, 3)), None => Color(self.c.b.v([1.0, 0.0, 1.0])) } }
            "ShaderNodeTexNoise" => {
                let d = pick(&DIMS, self.prop("noise_dimensions"), "dimensions")? + 1; let k = pick(&["MULTIFRACTAL", "FBM", "HYBRID_MULTIFRACTAL", "RIDGED_MULTIFRACTAL", "HETERO_TERRAIN"], self.prop("noise_type"), "noise type")?;
                let p = if d == 1 { z3 } else { self.coord(|s| s.generated())? }; let w = if d == 1 || d == 4 { self.f("W")? } else { zero }; let a = [self.f("Scale")?, self.f("Detail")?, self.f("Roughness")?, self.f("Lacunarity")?, if k > 1 { self.f("Offset")? } else { zero }, if k == 2 || k == 3 { self.f("Gain")? } else { zero }, self.f("Distortion")?]; let norm = q.props.bool("normalize");
                let both = q.output_index("Color").is_some_and(|c| self.c.scopes[self.s].used.contains(&(self.n, c)));
                if !both { return Ok(F(call!(self.c, NoiseValue, p, w, a[0], a[1], a[2], a[3], a[4], a[5], a[6], d, k, norm))); } let v = call!(self.c, NoiseColor, p, w, a[0], a[1], a[2], a[3], a[4], a[5], a[6], d, k, norm); if o == "Fac" { F(v.x()) } else { Color(v.part(0, 3)) }
            }
            "ShaderNodeRadialTiling" => {
                let (p, n) = (self.v("Vector")?, self.f("Sides")?); let two = self.c.b.f(2.0); let n = call!(self.c, Max, n, two); if o == "Segment ID" { return Ok(F(call!(self.c, RadialSegment, n, p.part(0, 2)))); }
                let (r, one) = (self.f("Roundness")?, self.c.b.f(1.0)); let r = call!(self.c, Clamp, r, zero, one, false); let norm = q.props.bool("normalize") as u32; let v = call!(self.c, RadialTiling, norm, n, r, p.part(0, 2));
                match o { "Segment Coordinates" => Vector(call!(self.c, Vec, v.y(), v.x(), zero)), "Segment Width" => F(v.z()), _ => F(v.part(3, 1)) }
            }
            "ShaderNodeTexWhiteNoise" => { let d = pick(&DIMS, self.prop("noise_dimensions"), "dimensions")? + 1; let p = if d == 1 { z3 } else { self.v("Vector")? }; let w = if d == 1 || d == 4 { self.f("W")? } else { zero }; let v = call!(self.c, WhiteNoise, p, w, d); if o == "Value" { F(v.x()) } else { Color(v.part(0, 3)) } }
            "ShaderNodeTexVoronoi" => {
                let d = pick(&DIMS, self.prop("voronoi_dimensions"), "dimensions")? + 1; let f = pick(&["F1", "F2", "SMOOTH_F1", "DISTANCE_TO_EDGE", "N_SPHERE_RADIUS"], self.prop("feature"), "feature")?; let m = pick(&["EUCLIDEAN", "MANHATTAN", "CHEBYCHEV", "MINKOWSKI"], self.prop("distance"), "distance")?;
                let p = if d == 1 { z3 } else { self.coord(|s| s.generated())? }; let w = if d == 1 || d == 4 { self.f("W")? } else { zero }; let octaves = f != 4;
                let a = [self.f("Scale")?, if octaves { self.f("Detail")? } else { zero }, if octaves { self.f("Roughness")? } else { zero }, if octaves { self.f("Lacunarity")? } else { zero }, if f == 2 { self.f("Smoothness")? } else { zero }, if m == 3 { self.f("Exponent")? } else { zero }, self.f("Randomness")?];
                let v = call!(self.c, Voronoi, p, w, a[0], a[1], a[2], a[3], a[4], a[5], a[6], d, f, m, q.props.bool("normalize")); match o { "Distance" => F(v.x()), "Color" => Color(v.part(1, 3)), "Position" => Vector(v.part(4, 3)), "W" => F(v.part(7, 1)), _ => F(v.part(8, 1)) }
            }
            "ShaderNodeTexGabor" => { let three = self.prop("gabor_type") == "3D"; let p = self.coord(|s| s.generated())?; let a = [self.f("Scale")?, self.f("Frequency")?, self.f("Anisotropy")?, if three { zero } else { self.f("Orientation 2D")? }, if three { self.v("Orientation 3D")? } else { z3 }]; let v = call!(self.c, Gabor, p, a[0], a[1], a[2], a[3], a[4], three); F(match o { "Value" => v.x(), "Phase" => v.y(), _ => v.z() }) }
            "ShaderNodeTexWave" => {
                let rings = self.prop("wave_type") == "RINGS"; let axis = if rings { pick(&["X", "Y", "Z", "SPHERICAL"], self.prop("rings_direction"), "direction")? } else { pick(&["X", "Y", "Z", "DIAGONAL"], self.prop("bands_direction"), "direction")? }; let k = pick(&["SIN", "SAW", "TRI"], self.prop("wave_profile"), "profile")?;
                let p = self.coord(|s| s.generated())?; let a = [self.f("Scale")?, self.f("Distortion")?, self.f("Detail")?, self.f("Detail Scale")?, self.f("Detail Roughness")?, self.f("Phase Offset")?]; let v = call!(self.c, Wave, p, a[0], a[1], a[2], a[3], a[4], a[5], rings, axis, k); if o == "Fac" { F(v) } else { Color(call!(self.c, Splat, v)) }
            }
            "ShaderNodeTexMagic" => { let p = self.coord(|s| s.generated())?; let (s, d) = (self.f("Scale")?, self.f("Distortion")?); let v = call!(self.c, Magic, p, s, d, q.props.i32("turbulence_depth").clamp(0, 10) as u32); if o == "Fac" { F(call!(self.c, Average, v)) } else { Color(v) } }
            "ShaderNodeTexIES" => {
                let text = if self.prop("mode") == "EXTERNAL" { let f = self.c.doc.abspath(self.prop("filepath")); std::fs::read(&f).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| self.no(&format!("IES file {}: {e}", f.display())))? } else { return Err(self.no("IES texture that reads a text block; save it as a file and use the mode EXTERNAL")) };
                let t = self.c.table(crate::ies::table(&text)?); let p = self.coord(|s| { let i = s.ask(Ask::Incoming); if s.c.kind == Kind::Light { s.rows(Fn::TransformDir, i, Ask::ToObject) } else { i } })?; let s = self.f("Strength")?; F(call!(self.c, Ies, p, s, t))
            }
            "ShaderNodeTexGradient" => { let p = self.coord(|s| s.generated())?; let k = pick(&["LINEAR", "QUADRATIC", "EASING", "DIAGONAL", "RADIAL", "QUADRATIC_SPHERE", "SPHERICAL"], self.prop("gradient_type"), "gradient")?; let v = call!(self.c, Gradient, p, k); if o == "Fac" { F(v) } else { Color(call!(self.c, Splat, v)) } }
            "ShaderNodeTexChecker" => { let p = self.coord(|s| s.generated())?; let s = self.f("Scale")?; let v = call!(self.c, Checker, p, s); if o == "Fac" { F(v) } else { let (a, b) = (self.col("Color1")?, self.col("Color2")?); Color(call!(self.c, Vmix, v, b, a)) } }
            "ShaderNodeTexBrick" => {
                let p = self.coord(|s| s.generated())?; let a = [self.f("Scale")?, self.f("Mortar Size")?, self.f("Mortar Smooth")?, self.f("Bias")?, self.f("Brick Width")?, self.f("Row Height")?]; let (x, y) = (self.c.b.f(q.props.f32("offset")), self.c.b.f(q.props.f32("squash")));
                let v = call!(self.c, Brick, p, a[0], a[1], a[2], a[3], a[4], a[5], x, q.props.i32("offset_frequency") as u32, y, q.props.i32("squash_frequency") as u32); if o == "Fac" { F(v.y()) } else { let (a, b, m) = (self.col("Color1")?, self.col("Color2")?, self.col("Mortar")?); Color(call!(self.c, BrickColor, v, a, b, m)) }
            }
            "ShaderNodeTexSky" => {
                let p = if q.props.str("sky_type").ends_with("SCATTERING") && q.props.bool("sun_disc") { self.generated() } else { self.coord(|s| s.generated())? };
                match self.prop("sky_type") {
                    "PREETHAM" => { let t = self.c.table(crate::sky::preetham(q.props.floats("sun_direction"), q.props.f32("turbidity"))); Color(call!(self.c, SkyPreetham, p, t)) }
                    k @ ("SINGLE_SCATTERING" | "MULTIPLE_SCATTERING") => { let world = self.c.kind == Kind::World; let t = self.c.table(crate::sky::nishita(&q.props, k == "MULTIPLE_SCATTERING", world)); Color(call!(self.c, SkyNishita, p, t, crate::sky::WIDTH as u32, crate::sky::HEIGHT as u32)) }
                    k => return Err(self.no(&format!("sky type {k}"))),
                }
            }
            _ => return Err(self.no("this texture")),
        })
    }

    fn aniso_tangent(&mut self, amount: Val, key: &str) -> Result<Val> { if self.c.b.known1(amount) == Some(0.0) { return Ok(self.c.b.v([0.0; 3])); } Ok(match self.linked(key, Want::Vector)? { Some(t) => t, None => self.tangent() }) }
    /// A shader node reached with weight `w`.
    fn closure(&mut self, out: usize, w: Val) -> Result<()> {
        let q = self.q(); let zero = self.c.b.f(0.0); if self.c.fog { return self.fog(w); } if self.c.kind != Kind::Surface && !matches!(q.idname.as_str(), "ShaderNodeEmission" | "ShaderNodeBackground") { self.c.warn(format!("{} has no effect in a world or light", q.idname)); return Ok(()); }
        let smooth = |s: &Self, r: Val| s.c.b.known1(r).is_some_and(|r| r <= 0.0); let lobe = |s: bool| if s { has::BSDF } else { has::BSDF | has::EVAL }; let dist = |s: &Self| pick(&["GGX", "MULTI_GGX", "BECKMANN", "ASHIKHMIN_SHIRLEY"], s.prop("distribution"), "distribution");
        match q.idname.as_str() {
            "ShaderNodeEmission" | "ShaderNodeBackground" => { let (c, s) = (self.col("Color")?, self.f("Strength")?); self.c.emission(w, c, s); }
            "ShaderNodeHoldout" => self.c.emit(Fn::CHoldout, &[A(w)], has::HOLDOUT, 0, &[]),
            "ShaderNodeBsdfTransparent" => { let c = self.col("Color")?; self.c.emit(Fn::CTransparent, &[A(w), A(c)], has::TRANSPARENT, 1, &[kind::TRANSPARENT]); }
            "ShaderNodeBsdfRayPortal" => { let c = self.col("Color")?; let p = match self.linked("Position", Want::Vector)? { Some(p) => p, None => self.position() }; let d = self.v("Direction")?; self.c.emit(Fn::CPortal, &[A(w), A(c), A(p), A(d)], has::PORTAL | has::BSDF, 1, &[kind::RAY_PORTAL]); }
            "ShaderNodeBsdfDiffuse" => { let (c, r, n) = (self.col("Color")?, self.f("Roughness")?, self.n_in("Normal")?); self.c.emit(Fn::CDiffuse, &[A(w), A(c), A(r), A(n)], 3, 1, &[kind::DIFFUSE, kind::OREN_NAYAR]); }
            "ShaderNodeBsdfTranslucent" => { let (c, n) = (self.col("Color")?, self.n_in("Normal")?); self.c.emit(Fn::CTranslucent, &[A(w), A(c), A(n)], 7, 1, &[kind::TRANSLUCENT]); }
            "ShaderNodeBsdfSheen" => { let (c, r, n) = (self.col("Color")?, self.f("Roughness")?, self.n_in("Normal")?); let v = self.prop("distribution") == "ASHIKHMIN"; self.c.emit(Fn::CSheen, &[A(w), A(c), A(r), A(n), I(v as u32)], 3, 1, &[if v { kind::VELVET } else { kind::SHEEN }]); }
            "ShaderNodeBsdfToon" => { let (c, s, m, n) = (self.col("Color")?, self.f("Size")?, self.f("Smooth")?, self.n_in("Normal")?); let g = self.prop("component") == "GLOSSY"; self.c.emit(Fn::CToon, &[A(w), A(c), A(s), A(m), A(n), I(g as u32)], 3, 1, &[if g { kind::GLOSSY_TOON } else { kind::DIFFUSE_TOON }]); }
            "ShaderNodeBsdfAnisotropic" | "ShaderNodeBsdfGlossy" => {
                let (c, r, a, t, n) = (self.col("Color")?, self.f("Roughness")?, self.f("Anisotropy")?, self.f("Rotation")?, self.n_in("Normal")?); let g = self.aniso_tangent(a, "Tangent")?; let d = dist(self)?; let s = smooth(self, r) && d != 3;
                self.c.emit(Fn::CGlossy, &[A(w), A(c), A(r), A(a), A(t), A(n), A(g), I(d)], lobe(s), 1, &[[kind::GGX, kind::GGX, kind::BECKMANN, kind::ASHIKHMIN_SHIRLEY][d as usize]]);
            }
            "ShaderNodeBsdfRefraction" => { let (c, r, i, n) = (self.col("Color")?, self.f("Roughness")?, self.f("IOR")?, self.n_in("Normal")?); let b = self.prop("distribution") == "BECKMANN"; let s = smooth(self, r); self.c.emit(Fn::CRefraction, &[A(w), A(c), A(r), A(i), A(n), I(b as u32)], lobe(s) | has::TRANSMISSION, 1, &[if b { kind::BECKMANN_REFRACTION } else { kind::GGX_REFRACTION }]); }
            "ShaderNodeBsdfGlass" => { let a = [self.col("Color")?, self.f("Roughness")?, self.f("IOR")?, self.n_in("Normal")?, self.f("Thin Film Thickness")?, self.f("Thin Film IOR")?]; let d = dist(self)?; let s = smooth(self, a[1]); self.c.emit(Fn::CGlass, &[A(w), A(a[0]), A(a[1]), A(a[2]), A(a[3]), A(a[4]), A(a[5]), I(d)], lobe(s) | has::TRANSMISSION, 1, &[if d == 2 { kind::BECKMANN_GLASS } else { kind::GGX_GLASS }]); }
            "ShaderNodeBsdfMetallic" => {
                let ph = self.prop("fresnel_type") == "PHYSICAL_CONDUCTOR"; let (b, e) = if ph { (self.v("IOR")?, self.v("Extinction")?) } else { (self.col("Base Color")?, self.col("Edge Tint")?) }; let (r, a, t, n) = (self.f("Roughness")?, self.f("Anisotropy")?, self.f("Rotation")?, self.n_in("Normal")?); let g = self.aniso_tangent(a, "Tangent")?;
                let (h, f) = (self.f("Thin Film Thickness")?, self.f("Thin Film IOR")?); let d = dist(self)?; let s = smooth(self, r); self.c.emit(Fn::CMetallic, &[A(w), A(b), A(e), A(r), A(a), A(t), A(n), A(g), A(h), A(f), I(d), I(ph as u32)], lobe(s), 1, &[if d == 2 { kind::BECKMANN } else { kind::GGX }]);
            }
            "ShaderNodeSubsurfaceScattering" => { let k = 40 + pick(&SSS, self.prop("falloff"), "subsurface method")?; let a = [self.col("Color")?, self.f("Scale")?, self.v("Radius")?, self.f("IOR")?, self.f("Roughness")?, self.f("Anisotropy")?, self.n_in("Normal")?]; let mut g = vec![A(w)]; g.extend(a.map(A)); g.push(I(k)); self.c.emit(Fn::CSubsurface, &g, 3 | has::BSSRDF, 2, &[kind::DIFFUSE, k]); }
            "ShaderNodeBsdfHair" => { let a = [self.col("Color")?, self.f("Offset")?, self.f("RoughnessU")?, self.f("RoughnessV")?]; let t = self.linked("Tangent", Want::Vector)?; let z = self.c.b.v([0.0; 3]); let x = self.prop("component") == "Transmission"; self.c.emit(Fn::CHair, &[A(w), A(a[0]), A(a[1]), A(a[2]), A(a[3]), A(t.unwrap_or(z)), I(t.is_some() as u32), I(x as u32)], if x { 7 } else { 3 }, 1, &[if x { kind::HAIR_TRANSMISSION } else { kind::HAIR_REFLECTION }]); }
            "ShaderNodeBsdfHairPrincipled" => self.hair(w)?, "ShaderNodeBsdfPrincipled" => self.principled(w)?,
            "ShaderNodeEeveeSpecular" => return Err(self.no("Specular BSDF works only in EEVEE")),
            t if t.starts_with("ShaderNodeVolume") => self.c.warn(format!("{} has no effect in a surface", q.idname)),
            _ => { let _ = (out, zero); return Err(self.no("this shader")); }
        }
        Ok(())
    }
    /// A node of the Volume output.
    fn fog(&mut self, w: Val) -> Result<()> {
        let q = self.q(); let both = has::BSDF | has::EVAL;
        let phase = |s: &mut Self| -> Result<([Arg; 3], &'static [u32], u32)> {
            const K: [(&str, &str, &str, &[u32]); 5] = [("HENYEY_GREENSTEIN", "Anisotropy", "", &[kind::VOLUME_HG]), ("FOURNIER_FORAND", "Backscatter", "IOR", &[kind::VOLUME_FOURNIER]), ("DRAINE", "Anisotropy", "Alpha", &[kind::VOLUME_DRAINE]), ("RAYLEIGH", "", "", &[kind::VOLUME_RAYLEIGH]), ("MIE", "Diameter", "", &[kind::VOLUME_HG, kind::VOLUME_DRAINE])];
            let p = s.prop("phase"); let k = K.iter().position(|k| k.0 == p).ok_or_else(|| s.no(&format!("phase function '{p}'")))?; let mut v = |n: &str| if n.is_empty() { Ok(s.c.b.f(0.0)) } else { s.f(n) }; Ok(([I(k as u32), A(v(K[k].1)?), A(v(K[k].2)?)], K[k].3, K[k].3.len() as u32))
        };
        match q.idname.as_str() {
            "ShaderNodeEmission" => { let (c, s) = (self.col("Color")?, self.f("Strength")?); self.c.emission(w, c, s); }
            "ShaderNodeVolumeAbsorption" => { let (c, d) = (self.col("Color")?, self.f("Density")?); self.c.emit(Fn::CVolumeAbsorb, &[A(w), A(c), A(d)], has::TRANSPARENT, 0, &[]); }
            "ShaderNodeVolumeScatter" => { let (c, d) = (self.col("Color")?, self.f("Density")?); let (p, k, n) = phase(self)?; self.c.emit(Fn::CVolumeScatter, &[A(w), A(c), A(d), p[0], p[1], p[2]], both | has::TRANSPARENT, n, k); }
            "ShaderNodeVolumeCoefficients" => { let (a, s, e) = (self.v("Absorption Coefficients")?, self.v("Scatter Coefficients")?, self.v("Emission Coefficients")?); let (p, k, n) = phase(self)?; let glows = self.c.b.known(e).is_none_or(|e| e.iter().any(|x| *x != 0.0)); if glows { self.c.glow = None; } self.c.emit(Fn::CVolumeCoefficients, &[A(w), A(a), A(s), A(e), p[0], p[1], p[2]], both | has::TRANSPARENT | if glows { has::EMISSION } else { 0 }, n, k); }
            "ShaderNodeVolumePrincipled" => {
                let one = self.c.b.f(1.0); let (mut c, mut d) = (self.col("Color")?, self.f("Density")?); let (g, a, s, t, b, warm, mut k) = (self.f("Anisotropy")?, self.col("Absorption Color")?, self.f("Emission Strength")?, self.col("Emission Color")?, self.f("Blackbody Intensity")?, self.col("Blackbody Tint")?, self.f("Temperature")?);
                // A grid that is not there counts as one everywhere.
                let grid = |s: &mut Self, socket: &str| -> Option<Val> { let n = s.q().input(socket).and_then(|x| x.default.as_str().map(str::to_string)).filter(|n| !n.is_empty()); n.filter(|_| s.c.kind != Kind::World).map(|n| s.attribute(AttributeRef::Grid(n))) };
                if self.c.b.known1(d).is_none_or(|d| d > 0.0) { if let Some(v) = grid(self, "Density Attribute") { let f = call!(self.c, Mix, v.part(3, 1), one, v.x()); d = call!(self.c, Mul, d, f); } if let Some(v) = grid(self, "Color Attribute") { let u = self.c.b.v([1.0; 3]); let f = call!(self.c, Vmix, v.part(3, 1), u, v.part(0, 3)); c = call!(self.c, Vmul, c, f); } }
                let hot = self.c.b.known1(b).is_none_or(|b| b > 0.0); if hot && let Some(v) = grid(self, "Temperature Attribute") { let z = self.c.b.f(0.0); let t = call!(self.c, Max, v.x(), z); let f = call!(self.c, Mix, v.part(3, 1), one, t); k = call!(self.c, Mul, k, f); }
                let glows = hot || self.c.b.known1(s).is_none_or(|s| s > 0.0); if glows { self.c.glow = None; }
                self.c.emit(Fn::CVolumePrincipled, &[A(w), A(c), A(d), A(g), A(a), A(s), A(t), A(b), A(warm), A(k)], both | has::TRANSPARENT | if glows { has::EMISSION } else { 0 }, 1, &[kind::VOLUME_HG]);
            }
            _ => self.c.warn(format!("{} has no effect in a volume", q.idname)),
        }
        Ok(())
    }
    fn hair(&mut self, w: Val) -> Result<()> {
        let huang = self.prop("model") == "HUANG"; let mode = pick(&["ABSORPTION", "MELANIN", "COLOR"], self.prop("parametrization"), "parametrization")?; let one = self.c.b.f(1.0); let half = self.c.b.f(0.5); let two = self.c.b.f(2.0);
        let strand = self.attribute(AttributeRef::Hair); let random = match self.linked("Random", Want::F)? { Some(r) => r, None => { let (own, c) = (self.f("Random")?, self.flag(flag::CURVE)); call!(self.c, Mix, c, own, strand.z()) } }; let vary = self.f("Random Roughness")?;
        let k = call!(self.c, Sub, random, half); let k = call!(self.c, Mul, two, k); let k = call!(self.c, Mul, k, vary); let k = call!(self.c, Add, one, k); let r = self.f("Roughness")?; let r = call!(self.c, Mul, r, k);
        let radial = if huang { r } else { let v = self.f("Radial Roughness")?; call!(self.c, Mul, v, k) }; let (ior, off) = (self.f("IOR")?, self.f("Offset")?);
        let a = [self.col("Color")?, self.f("Melanin")?, self.f("Melanin Redness")?, self.col("Tint")?, self.v("Absorption Coefficient")?, radial, self.f("Random Color")?, random]; let sigma = call!(self.c, HairSigma, mode, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]);
        if huang { let l = [self.f("R lobe")?, self.f("TT lobe")?, self.f("TRT lobe")?]; let l = call!(self.c, Vec, l[0], l[1], l[2]); let e = self.f("Aspect Ratio")?; self.c.emit(Fn::CHairHuang, &[A(w), A(sigma), A(r), A(ior), A(off), A(e), A(l), A(strand.part(3, 1))], 7 | has::TRANSPARENT, 1, &[kind::HAIR_HUANG, kind::TRANSPARENT]); }
        else { let c = self.f("Coat")?; self.c.emit(Fn::CHairChiang, &[A(w), A(sigma), A(r), A(radial), A(c), A(ior), A(off)], 7, 1, &[kind::HAIR_CHIANG]); }
        Ok(())
    }
    fn principled(&mut self, w: Val) -> Result<()> {
        let q = self.q(); let n = self.n_in("Normal")?; let coat_n = match self.linked("Coat Normal", Want::Vector)? { Some(v) => v, None => self.normal() }; let k = 40 + pick(&SSS, self.prop("subsurface_method"), "subsurface method")?; let multi = self.prop("distribution") == "MULTI_GGX"; let an = self.f("Anisotropic")?;
        let g = |s: &mut Self, k: &str| s.f(k).map(A); let known = |s: &Self, a: &Arg| match a { A(v) => s.c.b.known1(*v), I(_) => None }; let off = |s: &Self, a: &Arg| known(s, a).is_some_and(|x| x <= 0.0);
        let mut a = vec![A(w), A(self.col("Base Color")?)]; for x in ["Metallic", "Roughness", "IOR", "Alpha"] { a.push(g(self, x)?); } a.push(A(n)); for x in ["Thin Wall", "Diffuse Roughness", "Subsurface Weight"] { a.push(g(self, x)?); }
        a.push(A(self.v("Subsurface Radius")?)); for x in ["Subsurface Scale", "Subsurface IOR", "Subsurface Anisotropy", "Specular IOR Level"] { a.push(g(self, x)?); } a.push(A(self.col("Specular Tint")?)); a.push(A(an)); a.push(g(self, "Anisotropic Rotation")?); let t = self.aniso_tangent(an, "Tangent")?; a.push(A(t));
        for x in ["Transmission Weight", "Coat Weight", "Coat Roughness", "Coat IOR"] { a.push(g(self, x)?); } a.push(A(self.col("Coat Tint")?)); a.push(A(coat_n)); for x in ["Sheen Weight", "Sheen Roughness"] { a.push(g(self, x)?); } a.push(A(self.col("Sheen Tint")?));
        a.push(A(self.col("Emission Color")?)); for x in ["Emission Strength", "Thin Film Thickness", "Thin Film IOR"] { a.push(g(self, x)?); } a.push(I(multi as u32 | k << 8));
        let (metal, alpha, thin, sss, trans, coat, sheen, ec, es) = (a[2], a[5], a[7], a[9], a[19], a[20], a[25], a[28], a[29]); let (mut may, mut lobes, mut kinds) = (has::BSDF | has::EVAL, 2, vec![kind::GGX, kind::DIFFUSE, kind::OREN_NAYAR]); let not_thin = known(self, &thin) == Some(0.0);
        if known(self, &alpha).is_none_or(|x| x < 1.0) { may |= has::TRANSPARENT; lobes += 1; kinds.push(kind::TRANSPARENT); }
        if !off(self, &metal) { lobes += 1; }
        if !off(self, &coat) { lobes += 1; }
        if !off(self, &sheen) { lobes += 1; kinds.push(kind::SHEEN); }
        if !off(self, &trans) { may |= has::TRANSMISSION; lobes += 1; kinds.push(kind::GGX_GLASS); if !not_thin { may |= has::TRANSPARENT; lobes += 1; kinds.extend([kind::THIN_GLASS_TRANSMISSION, kind::TRANSPARENT]); } }
        if !off(self, &sss) { may |= has::BSSRDF; lobes += 2; kinds.push(k); if !not_thin { may |= has::TRANSMISSION; kinds.extend([kind::TRANSLUCENT, kind::ROUGH_TRANSLUCENT]); } }
        let color = match ec { A(v) => self.c.b.known(v), I(_) => None };
        if !off(self, &es) && !color.as_ref().is_some_and(|c| c.iter().all(|x| *x == 0.0)) {
            may |= has::EMISSION; let clear = known(self, &alpha).is_some_and(|x| x >= 1.0) && off(self, &coat) && off(self, &sheen);
            match (self.c.b.known1(w), color, known(self, &es)) { (Some(w), Some(c), Some(s)) if clear => if let Some(g) = &mut self.c.glow { for (g, c) in g.iter_mut().zip(c) { *g += c * s * w; } }, _ => self.c.glow = None }
        }
        let _ = q; self.c.emit(Fn::CPrincipled, &a, may, lobes, &kinds); Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// tests/fixtures/make_geo.py asked Blender for every node's internal links.
    #[test]
    fn muted_nodes_pass_what_blender_passes() {
        let all: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/geo.json")).unwrap(); let mut bad = vec![];
        for (kind, want) in all["mutes"].as_object().unwrap() {
            let mut t = NodeTree::default(); let Ok(k) = t.add(kind, None) else { continue }; let q = &t.nodes[&k];
            for (o, s) in q.outputs.iter().enumerate() { if !visible_output(q, &s.identifier) { continue; } let got = through(q, o, &HashMap::new(), 0).map(|i| q.inputs[i].identifier.as_str()); let w = want.get(&s.identifier).and_then(|w| w.as_str()); if got != w { bad.push(format!("{kind} {}: got {got:?}, Blender {w:?}", s.identifier)); } }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    fn visible_output(q: &Node, id: &str) -> bool { match q.idname.as_str() { "ShaderNodeMix" => id == "Result_Float", "ShaderNodeMapRange" => id == "Result", _ => id != "__extend__" } }
}
