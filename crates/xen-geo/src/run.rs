//! Runs a node tree on demand: an output is worked out when something asks for it, once per place in the tree (group, repeat step, element).
use crate::{field::*, geo::*, grid::Grid, nodes, value::*};
use std::{collections::HashMap, rc::Rc, sync::{atomic::{AtomicU64, Ordering}, Arc}};
use xen_core::{geonodes::ZONE_INPUTS, *};

/// The past of a simulation zone: none, what it held before this frame, or what it already is.
pub enum Sim { First, Before(Vec<Val>), Done(Vec<Val>) }

/// What a tree may ask of the scene around it.
pub trait Host {
    fn doc(&self) -> &Document;
    fn render(&self) -> bool;
    fn frame(&self) -> f32;
    /// The object the nodes work on.
    fn own(&self) -> Option<Id<Object>>;
    /// An object's world matrix.
    fn matrix(&self, o: Id<Object>) -> Mat4;
    /// An object with its modifiers, in its own space.
    fn geometry(&self, o: Id<Object>) -> Result<Geo>;
    /// Pose and rest matrix of a bone in armature space, and its length.
    fn bone(&self, _: Id<Object>, _: &str) -> Option<(Mat4, Mat4, f32)> { None }
    /// The bytes of a font datablock.
    fn font(&self, name: &str) -> Result<Arc<Vec<u8>>> { Err(XenError::not_found(format!("font '{name}'"))) }
    /// What is known of a simulation zone at this frame.
    fn sim_state(&self, _: &str) -> Sim { Sim::First }
    fn keep_sim(&self, _: &str, _: Vec<Val>) {}
}

/// Links of one tree by number, and the order nodes stand in.
pub struct Plan<'a> { pub nodes: Vec<(&'a str, &'a Node)>, pub from: Vec<Vec<SmallVec<[(u32, u32); 1]>>>, pub uses: HashMap<(u32, u32), u32>, zones: std::cell::RefCell<HashMap<u32, Rc<Vec<bool>>>>, next: Vec<Vec<u32>>, by: HashMap<&'a str, u32> }
impl<'a> Plan<'a> {
    pub fn new(t: &'a NodeTree) -> Self {
        let nodes: Vec<(&str, &Node)> = t.nodes.iter().map(|(k, n)| (k.as_str(), n)).collect(); let by: HashMap<&str, u32> = nodes.iter().enumerate().map(|(i, n)| (n.0, i as u32)).collect();
        let mut from: Vec<Vec<SmallVec<[(u32, u32); 1]>>> = nodes.iter().map(|n| vec![SmallVec::new(); n.1.inputs.len()]).collect(); let mut uses = HashMap::new(); let mut next = vec![vec![]; nodes.len()];
        for l in &t.links { let (Some(&a), Some(&b)) = (by.get(l.from_node.as_str()), by.get(l.to_node.as_str())) else { continue }; let Some(s) = from[b as usize].get_mut(l.to_socket) else { continue }; s.push((a, l.from_socket as u32)); *uses.entry((a, l.from_socket as u32)).or_insert(0) += 1; next[a as usize].push(b); }
        Self { nodes, from, uses, zones: Default::default(), next, by }
    }
    /// Nodes that depend on this one.
    fn after(&self, start: u32) -> Rc<Vec<bool>> { self.zones.borrow_mut().entry(start).or_insert_with(|| { let mut on = vec![false; self.nodes.len()]; let mut left = vec![start]; while let Some(i) = left.pop() { if !std::mem::replace(&mut on[i as usize], true) { left.extend(&self.next[i as usize]); } } Rc::new(on) }).clone() }
    pub fn find(&self, name: &str) -> Option<u32> { self.by.get(name).copied() }
    /// The input node paired with a zone's output node.
    pub fn zone_input(&self, output: usize) -> Option<u32> { let (name, n) = self.nodes[output]; let want = ZONE_INPUTS.iter().find(|z| z.1 == n.idname)?.0; self.nodes.iter().position(|(_, x)| x.idname == want && matches!(x.props.values.get("paired_output"), Some(PropValue::Str(p)) if p == name)).map(|i| i as u32) }
}

/// One run through a tree: a group inside a group, one step of a zone. What does not depend on the zone's input is asked of `outer`.
pub struct Frm<'a> { pub plan: Rc<Plan<'a>>, pub group: Option<&'a NodeGroup>, /// Who gives the group's inputs: a group node in another frame, or values.
    pub caller: Option<(usize, u32)>, pub given: Vec<Val>, pub zone: Option<(u32, Rc<Vec<bool>>)>, pub outer: usize, pub path: String, memo: HashMap<(u32, u32), Val>, left: HashMap<(u32, u32), u32>, busy: Vec<u32>, held: bool }
#[derive(Clone, Debug)]
pub struct Closure { pub frame: usize, pub output: u32 }

pub struct Run<'a> { pub host: &'a dyn Host, pub frames: Vec<Frm<'a>>, plans: HashMap<*const NodeTree, Rc<Plan<'a>>>, pub notes: Vec<String>, depth: u32, /// The frame of each group node that has run.
    pub subs: HashMap<(usize, usize), usize> }
static NAMES: AtomicU64 = AtomicU64::new(1);
/// A name for an attribute that only this run knows.
pub fn anonymous() -> String { format!("\0{}", NAMES.fetch_add(1, Ordering::Relaxed)) }

impl<'a> Run<'a> {
    pub fn new(host: &'a dyn Host) -> Self { Self { host, frames: vec![], plans: HashMap::new(), notes: vec![], depth: 0, subs: HashMap::new() } }
    pub fn plan(&mut self, t: &'a NodeTree) -> Rc<Plan<'a>> { self.plans.entry(t as *const _).or_insert_with(|| Rc::new(Plan::new(t))).clone() }
    pub fn enter(&mut self, t: &'a NodeTree, group: Option<&'a NodeGroup>, caller: Option<(usize, u32)>, given: Vec<Val>, path: String) -> usize { let plan = self.plan(t); self.frames.push(Frm { plan, group, caller, given, zone: None, outer: 0, path, memo: HashMap::new(), left: HashMap::new(), busy: vec![], held: false }); self.frames.len() - 1 }
    /// A step inside a zone of frame `f`, whose input node gives `given`.
    pub fn enter_zone(&mut self, f: usize, input: u32, given: Vec<Val>, tag: &str) -> usize { let o = &self.frames[f]; let (plan, group, path) = (o.plan.clone(), o.group, format!("{}/{tag}", o.path)); let on = plan.after(input); self.frames.push(Frm { plan, group, caller: None, given, zone: Some((input, on)), outer: f, path, memo: HashMap::new(), left: HashMap::new(), busy: vec![], held: false }); self.frames.len() - 1 }
    /// Forgets what a finished step worked out, unless a closure still looks into it.
    pub fn leave(&mut self, f: usize) { if self.frames[f..].iter().all(|x| !x.held) { self.frames.truncate(f); self.subs.retain(|k, v| k.0 < f && *v < f); } }
    pub fn hold(&mut self, f: usize) { let mut f = f; loop { self.frames[f].held = true; if self.frames[f].zone.is_none() { match self.frames[f].caller { Some((c, _)) => f = c, None => break } } else { f = self.frames[f].outer; } } }

    pub fn output(&mut self, f: usize, i: u32, o: u32) -> Result<Val> {
        let fr = &mut self.frames[f];
        if let Some((input, on)) = &fr.zone { if i == *input { let once = !fr.held && fr.plan.uses.get(&(i, o)) == Some(&1); return Ok(fr.given.get_mut(o as usize).map(|v| if once { std::mem::take(v) } else { v.clone() }).unwrap_or_default()); } if !on[i as usize] { let outer = fr.outer; return self.output_kept(outer, i, o); } }
        self.fetch(f, i, o, true)
    }
    fn output_kept(&mut self, f: usize, i: u32, o: u32) -> Result<Val> { let fr = &self.frames[f]; if let Some((input, on)) = &fr.zone { if i == *input { return Ok(fr.given.get(o as usize).cloned().unwrap_or_default()); } if !on[i as usize] { let outer = fr.outer; return self.output_kept(outer, i, o); } } self.fetch(f, i, o, false) }
    fn fetch(&mut self, f: usize, i: u32, o: u32, may_take: bool) -> Result<Val> {
        let key = (i, o);
        if !self.frames[f].memo.contains_key(&key) {
            let (name, node) = self.frames[f].plan.nodes[i as usize]; if self.frames[f].busy.contains(&i) && node.idname != "GeometryNodeGroup" { return Err(XenError::invalid(format!("node '{name}' feeds itself"))); }
            if self.depth > 100_000 { return Err(XenError::invalid("the node tree is nested too deeply")); } self.depth += 1; self.frames[f].busy.push(i); let r = nodes::exec(&mut N { r: self, f, i: i as usize, node, want: o as usize, lift: None }); self.frames[f].busy.pop(); self.depth -= 1; r.map_err(|e| named(e, name))?;
        }
        let fr = &mut self.frames[f]; let Some(v) = fr.memo.get(&key) else { return Ok(Val::None) };
        // The last one to ask gets the geometry for itself and may change it in place.
        if may_take && !fr.held && matches!(v, Val::Geo(_)) { let all = fr.plan.uses.get(&key).copied().unwrap_or(0); let n = fr.left.entry(key).or_insert(all); *n = n.saturating_sub(1); if *n == 0 && all > 0 { return Ok(fr.memo.remove(&key).unwrap_or_default()); } }
        Ok(v.clone())
    }
    pub fn put(&mut self, f: usize, i: usize, o: usize, v: Val) { self.frames[f].memo.insert((i as u32, o as u32), v); }

    /// A whole group: its outputs, given its inputs.
    pub fn group(&mut self, g: &'a NodeGroup, given: Vec<Val>, only: Option<usize>) -> Result<Vec<Val>> {
        let f = self.enter(&g.tree, Some(g), None, given, g.name.clone()); let Some(o) = group_output(&self.frames[f].plan) else { return Err(XenError::invalid(format!("node group '{}' has no Group Output", g.name))) };
        let mut out = vec![]; for k in 0..g.outputs.len() { out.push(if only.is_none_or(|x| x == k) { self.input(f, o as usize, k)? } else { Val::None }); } Ok(out)
    }
    /// The value at an input of a node: from its link, or as set on the socket.
    pub fn input(&mut self, f: usize, i: usize, k: usize) -> Result<Val> {
        let plan = self.frames[f].plan.clone(); let node = plan.nodes[i].1; let Some(s) = node.inputs.get(k) else { return Ok(Val::None) };
        let v = match plan.from[i][k].first() { Some(&(a, o)) => self.output(f, a, o)?, None => default_of(s) }; Ok(convert(v, &s.kind))
    }
}
pub fn group_output(p: &Plan) -> Option<u32> { let all = || p.nodes.iter().enumerate().filter(|(_, n)| n.1.idname == "NodeGroupOutput" && !n.1.mute); all().find(|(_, n)| n.1.props.bool("is_active_output")).or_else(|| all().next()).map(|x| x.0 as u32) }
fn named(e: XenError, name: &str) -> XenError { if e.to_string().contains("node '") { return e; } let p = |m: String| format!("node '{name}': {m}"); match e { XenError::Invalid(m) => XenError::Invalid(p(m)), XenError::NotFound(m) => XenError::NotFound(p(m)), XenError::Unsupported(m) => XenError::Unsupported(p(m)), e => e } }
/// What an unlinked socket stands for.
pub fn default_of(s: &Socket) -> Val { value_of(&s.default, &s.kind) }
pub fn value_of(v: &PropValue, kind: &str) -> Val { match ty_of(kind) { Some(t) => Val::Fld(konst(constant(v, t))), None => match (kind, v) { ("GEOMETRY", _) => Val::Geo(Default::default()), ("BUNDLE", _) => Val::Bundle(Default::default()), (_, PropValue::Ref(r)) => Val::Ref(*r), (_, PropValue::Str(s)) if !s.is_empty() => Val::Named(s.as_str().into()), _ => Val::None } } }
/// A value as a socket of this kind takes it.
pub fn convert(v: Val, kind: &str) -> Val {
    match (ty_of(kind), v) {
        (Some(t), Val::Fld(f)) => Val::Fld(cast_to(f, t)), (Some(t), Val::List(l)) => match &*l { List::Col(c) if c.ty() != t => Val::List(Arc::new(List::Col(cast(c, t)))), _ => Val::List(l) }, (Some(t), Val::Grid(g)) => if g.ty() == t { Val::Grid(g) } else { Val::Grid(Arc::new(g.cast(t))) }, (Some(t), _) => Val::Fld(konst(Col::zeros(t, 1))),
        (None, v) => match (kind, &v) { ("GEOMETRY", Val::Geo(_) | Val::List(_)) | ("BUNDLE", Val::Bundle(_) | Val::List(_)) => v, ("GEOMETRY", _) => Val::Geo(Default::default()), ("BUNDLE", _) => Val::Bundle(Default::default()), (_, Val::Fld(_) | Val::Geo(_)) => Val::None, _ => v },
    }
}

#[derive(Clone)]
pub enum Lift { List(usize), Grid(Arc<Grid>) }
/// A node at work.
pub struct N<'r, 'a> { pub r: &'r mut Run<'a>, pub f: usize, pub i: usize, pub node: &'a Node, /// The output that was asked for.
    pub want: usize, /// Set when a list or grid came in where single values are worked on: the node then runs over its items.
    pub lift: Option<Lift> }
impl<'a> N<'_, 'a> {
    pub fn plan(&self) -> Rc<Plan<'a>> { self.r.frames[self.f].plan.clone() }
    pub fn at(&self, key: &str) -> Result<usize> { self.node.input_index(key).ok_or_else(|| XenError::invalid(format!("{} has no input '{key}'", self.node.idname))) }
    pub fn has(&self, key: &str) -> bool { self.node.inputs.iter().any(|s| s.identifier == key) }
    pub fn linked(&self, key: &str) -> bool { self.at(key).is_ok_and(|k| !self.r.frames[self.f].plan.from[self.i][k].is_empty()) }
    pub fn val_at(&mut self, k: usize) -> Result<Val> { let s = &self.node.inputs[k]; if self.r.frames[self.f].plan.from[self.i][k].is_empty() { if let Some(f) = nodes::implicit(self.node, s) { return Ok(Val::Fld(f)); } } self.r.input(self.f, self.i, k) }
    pub fn val(&mut self, key: &str) -> Result<Val> { let k = self.at(key)?; self.val_at(k) }
    /// All links of an input that takes several: the newest link stands first, as in Blender.
    pub fn vals(&mut self, key: &str) -> Result<Vec<Val>> { let k = self.at(key)?; let l = self.plan().from[self.i][k].clone(); let kind = &self.node.inputs[k].kind; if l.is_empty() { return Ok(vec![self.val_at(k)?]); } l.iter().rev().map(|&(a, o)| Ok(convert(self.r.output(self.f, a, o)?, kind))).collect() }
    pub fn geo(&mut self, key: &str) -> Result<Geo> { Ok(match self.val(key)? { Val::Geo(g) => Arc::unwrap_or_clone(g), _ => Geo::default() }) }
    pub fn fld_at(&mut self, k: usize) -> Result<Fld> { let ty = ty_of(&self.node.inputs[k].kind).unwrap_or(Ty::F); let v = self.val_at(k)?; Ok(self.field_of(v, ty)) }
    pub fn field_of(&mut self, v: Val, ty: Ty) -> Fld {
        match v {
            Val::Fld(f) => f,
            Val::List(l) => { let n = l.len(); self.lift = match self.lift.take() { Some(Lift::List(m)) => Some(Lift::List(m.max(n))), x @ Some(_) => x, None => Some(Lift::List(n)) }; whole1(ty, move |e| Ok(match &*l { List::Col(c) if !c.is_empty() => c.take(&(0..e.n as u32).map(|i| i % c.len() as u32).collect::<Vec<_>>()), _ => Col::zeros(ty, 1) })) }
            Val::Grid(g) => { self.lift = Some(Lift::Grid(match self.lift.take() { Some(Lift::Grid(a)) => Arc::new(a.union(&g)), _ => g.clone() })); whole1(ty, move |e| Ok(match e.part { Part::Voxels(v) => g.at_voxels(v), _ => Col::zeros(ty, 1) })) }
            _ => konst(Col::zeros(ty, 1)),
        }
    }
    pub fn fld(&mut self, key: &str) -> Result<Fld> { let k = self.at(key)?; self.fld_at(k) }
    /// The value of an input that has to be the same everywhere.
    pub fn one<T: Elem>(&mut self, key: &str) -> Result<T> { let f = self.fld(key)?; let p = Part::Plain; let c = Eval::plain(&p, 1).get(&cast_to(f, T::TY))?; Ok(T::get(&c).first().cloned().unwrap_or_else(T::zero)) }
    pub fn f32(&mut self, key: &str) -> Result<f32> { self.one(key) }
    pub fn i32(&mut self, key: &str) -> Result<i32> { self.one(key) }
    pub fn bool(&mut self, key: &str) -> Result<bool> { self.one(key) }
    pub fn vec(&mut self, key: &str) -> Result<Vec3> { self.one(key) }
    pub fn text(&mut self, key: &str) -> Result<Arc<str>> { self.one(key) }
    pub fn grid(&mut self, key: &str) -> Result<Option<Arc<Grid>>> { Ok(match self.val(key)? { Val::Grid(g) => Some(g), _ => None }) }
    pub fn list(&mut self, key: &str) -> Result<Arc<List>> { let ty = ty_of(&self.node.inputs[self.at(key)?].kind); Ok(match self.val(key)? { Val::List(l) => l, Val::Fld(f) => Arc::new(List::Col({ let p = Part::Plain; (*Eval::plain(&p, 1).get(&f)?).clone() })), Val::None => Arc::new(List::Col(Col::zeros(ty.unwrap_or(Ty::F), 0))), v => Arc::new(List::Items(vec![v])) }) }
    pub fn object(&mut self, key: &str) -> Result<Option<Id<Object>>> { Ok(match self.val(key)? { Val::Ref(DataRef::Object(o)) if self.r.host.doc().objects.contains(o) => Some(o), _ => None }) }
    pub fn material(&mut self, key: &str) -> Result<Option<Id<Material>>> { Ok(match self.val(key)? { Val::Ref(DataRef::Material(o)) => Some(o), _ => None }) }
    pub fn prop(&self, key: &str) -> &'a str { self.node.props.str(key) }
    pub fn flag(&self, key: &str) -> bool { self.node.props.bool(key) }
    pub fn dom(&self) -> Result<Dom> { Dom::parse(self.prop("domain")) }
    /// Whether anything is linked to an output.
    pub fn used(&self, key: &str) -> bool { self.node.outputs.iter().position(|s| s.identifier == key).is_some_and(|k| self.r.frames[self.f].plan.uses.contains_key(&(self.i as u32, k as u32))) }
    pub fn out_at(&mut self, k: usize, v: impl Into<Val>) -> Result<()> {
        let mut v = v.into(); if let (Some(l), Val::Fld(f)) = (&self.lift, &v) { v = match l { Lift::List(n) => { let p = Part::Plain; Val::List(Arc::new(List::Col(Eval::plain(&p, *n).full(f)?))) } Lift::Grid(g) => Val::Grid(Arc::new(g.fill(f)?)) }; }
        self.r.put(self.f, self.i, k, v); Ok(())
    }
    pub fn out(&mut self, key: &str, v: impl Into<Val>) -> Result<()> { match self.node.outputs.iter().position(|s| s.identifier == key) { Some(k) => self.out_at(k, v), None => Ok(()) } }
    /// Outputs that are asked for but that nothing was given to are empty.
    pub fn unsupported<T>(&self, what: &str) -> Result<T> { Err(XenError::unsupported(what.to_string())) }
    pub fn note(&mut self, s: String) { let n = self.plan().nodes[self.i].0; self.r.notes.push(format!("node '{n}': {s}")); }
}
