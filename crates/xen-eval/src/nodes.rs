//! Geometry Nodes on hair curves: the nodes that carry, thin, trim, resample and bend strands. Anything else is named in an
//! error. Fields are evaluated a column at a time, each once per geometry and domain.
use std::{collections::HashMap, rc::Rc, sync::Arc};
use xen_core::{glam::{EulerRot, IVec3, UVec3}, *};

/// A strand attribute's domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum On { Point, Curve }
/// Values of a field; one value stands for all elements.
#[derive(Clone, Debug)]
pub enum Col { F(Vec<f32>), I(Vec<i32>), B(Vec<bool>), V(Vec<Vec3>), Q(Vec<Quat>), /// Colour.
    C(Vec<Vec3>) }
use Col::*;

#[derive(Clone, Debug, Default)]
pub struct Hair { pub offsets: Vec<u32>, pub pos: Vec<Vec3>, pub radius: Vec<f32>, pub cyclic: Vec<bool>, /// Whether the strands are Catmull-Rom splines rather than polylines.
    pub smooth: bool, pub attrs: IndexMap<String, (On, Col)> }

fn pick<T: Copy>(v: &[T], i: usize) -> T { if v.len() == 1 { v[0] } else { v[i] } }
fn each<T: Copy, U>(v: &[T], f: impl Fn(T) -> U) -> Vec<U> { v.iter().map(|x| f(*x)).collect() }
macro_rules! on_all { ($c:expr, $v:ident => $e:expr) => { match $c { F($v) => F($e), I($v) => I($e), B($v) => B($e), V($v) => V($e), Q($v) => Q($e), C($v) => C($e) } } }
impl Col {
    fn len(&self) -> usize { match self { F(v) => v.len(), I(v) => v.len(), B(v) => v.len(), V(v) | C(v) => v.len(), Q(v) => v.len() } }
    fn full(self, n: usize) -> Col { if self.len() == n { self } else { on_all!(self, v => vec![v[0]; n]) } }
    pub fn take(&self, at: &[u32]) -> Col { on_all!(self, v => at.iter().map(|i| pick(v, *i as usize)).collect()) }
    // A link that no conversion covers counts as the wanted type's default, as in Blender.
    fn floats(self) -> Result<Vec<f32>> { Ok(match self { F(v) => v, I(v) => each(&v, |x| x as f32), B(v) => each(&v, |x| x as u8 as f32), V(v) => each(&v, |x| (x.x + x.y + x.z) / 3.0), C(v) => each(&v, |c| c.dot(Vec3::new(0.2126, 0.7152, 0.0722))), Q(_) => vec![0.0] }) }
    // Decimals are cut off towards zero, as Blender casts them.
    fn ints(self) -> Result<Vec<i32>> { Ok(match self { I(v) => v, B(v) => each(&v, i32::from), v => each(&v.floats()?, |x| x as i32) }) }
    fn bools(self) -> Result<Vec<bool>> { Ok(match self { B(v) => v, I(v) => each(&v, |x| x > 0), V(v) => each(&v, |x| x != Vec3::ZERO), v => each(&v.floats()?, |x| x > 0.0) }) }
    fn vectors(self) -> Result<Vec<Vec3>> { Ok(match self { V(v) | C(v) => v, Q(v) => each(&v, |q| { {
            // Of the two triples for a rotation, the one with the smaller angles.
            use std::f32::consts::PI; let (z, y, x) = q.to_euler(EulerRot::ZYX); let a = Vec3::new(x, y, z); let b = Vec3::new(x - PI.copysign(x), PI.copysign(y) - y, z - PI.copysign(z)); if b.abs().element_sum() < a.abs().element_sum() { b } else { a }
        } }), v => each(&v.floats()?, Vec3::splat) }) }
    fn turns(self) -> Result<Vec<Quat>> { match self { Q(v) => Ok(v), V(v) => Ok(each(&v, |e| Quat::from_euler(EulerRot::ZYX, e.z, e.y, e.x))), _ => Ok(vec![Quat::IDENTITY]) } }
    fn to(self, kind: &str) -> Result<Col> { Ok(match kind { "FLOAT" | "VALUE" => F(self.floats()?), "INT" => I(self.ints()?), "BOOLEAN" => B(self.bools()?), "FLOAT_VECTOR" | "VECTOR" => V(self.vectors()?), "QUATERNION" | "ROTATION" => Q(self.turns()?), "FLOAT_COLOR" | "RGBA" | "BYTE_COLOR" => C(self.vectors()?), k => return Err(XenError::unsupported(format!("values of type {k}"))) }) }
    /// Values between elements a and b of each pair.
    fn mix(&self, at: &[(u32, u32, f32)]) -> Col {
        match self {
            F(v) => F(at.iter().map(|&(a, b, t)| lerp(pick(v, a as usize), pick(v, b as usize), t)).collect()), V(v) => V(at.iter().map(|&(a, b, t)| pick(v, a as usize).lerp(pick(v, b as usize), t)).collect()), C(v) => C(at.iter().map(|&(a, b, t)| pick(v, a as usize).lerp(pick(v, b as usize), t)).collect()),
            I(v) => I(at.iter().map(|&(a, b, t)| lerp(pick(v, a as usize) as f32, pick(v, b as usize) as f32, t).round() as i32).collect()), B(v) => B(at.iter().map(|&(a, b, t)| lerp(pick(v, a as usize) as u8 as f32, pick(v, b as usize) as u8 as f32, t) >= 0.5).collect()),
            Q(v) => Q(at.iter().map(|&(a, b, t)| pick(v, a as usize).slerp(pick(v, b as usize), t)).collect()),
        }
    }
}
fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

impl Hair {
    /// Attributes beside position and radius are number lists in `props` under their names. Their type may stand beside them
    /// as "<name>.type" = "POINT INT"; else it is told by the number of values, points before strands.
    pub fn new(c: &Curve) -> Hair {
        let mut h = Hair { offsets: vec![0], ..Default::default() }; for s in &c.splines { h.pos.extend(s.points.iter().map(|p| p.co)); h.radius.extend(s.points.iter().map(|p| p.radius)); h.offsets.push(h.pos.len() as u32); h.cyclic.push(s.cyclic); }
        h.smooth = c.splines.iter().any(|s| s.kind.contains("CATMULL")) || matches!(c.props.get("curve_type"), Some(PropValue::Floats(k)) if k.contains(&0.0)); let (np, nc) = (h.pos.len(), c.splines.len());
        for (k, v) in &c.props.values {
            let PropValue::Floats(v) = v else { continue }; if k == "curve_type" || v.is_empty() { continue; }
            let hint = c.props.get(&format!("{k}.type")).and_then(|v| v.as_str()).and_then(|t| t.split_once(' '));
            let (on, kind) = match hint { Some((d, t)) => (if d == "CURVE" { On::Curve } else { On::Point }, t), None => match [(np, On::Point), (nc, On::Curve)].into_iter().find_map(|(n, d)| Some((d, match v.len() { l if l == n => "FLOAT", l if l == n * 3 => "FLOAT_VECTOR", l if l == n * 4 => "QUATERNION", _ => return None }))) { Some(x) => x, None => continue } };
            let g = |i: usize| v[i] as f32; let width = match kind { "FLOAT_VECTOR" => 3, "QUATERNION" | "FLOAT_COLOR" => 4, "FLOAT" | "INT" | "BOOLEAN" => 1, _ => continue }; let n = h.len(on); if v.len() != n * width { continue; }
            let col = match kind { "INT" => I(v.iter().map(|x| *x as i32).collect()), "BOOLEAN" => B(v.iter().map(|x| *x != 0.0).collect()), "FLOAT" => F(v.iter().map(|x| *x as f32).collect()), "FLOAT_VECTOR" => V((0..n).map(|i| Vec3::new(g(3 * i), g(3 * i + 1), g(3 * i + 2))).collect()), "FLOAT_COLOR" => C((0..n).map(|i| Vec3::new(g(4 * i), g(4 * i + 1), g(4 * i + 2))).collect()),
                _ => Q((0..n).map(|i| Quat::from_xyzw(g(4 * i + 1), g(4 * i + 2), g(4 * i + 3), g(4 * i)).normalize()).collect()) };
            h.attrs.insert(k.clone(), (on, col));
        }
        h
    }
    pub fn len(&self, on: On) -> usize { match on { On::Point => self.pos.len(), On::Curve => self.cyclic.len() } }
    fn span(&self, c: usize) -> std::ops::Range<usize> { self.offsets[c] as usize..self.offsets[c + 1] as usize }
    fn owner(&self) -> Vec<u32> { let mut o = Vec::with_capacity(self.pos.len()); for c in 0..self.cyclic.len() { o.resize(self.offsets[c + 1] as usize, c as u32); } o }
    /// Between domains: strands give their value to their points; points give their average, or for booleans whether all are set.
    fn adapt(&self, v: Col, from: On, to: On) -> Result<Col> {
        if from == to || v.len() == 1 { return Ok(v); } if to == On::Point { return Ok(v.take(&self.owner())); } let n = self.cyclic.len(); let mean = |c: usize| 1.0 / (self.span(c).len().max(1) as f32);
        Ok(match v {
            F(v) => F((0..n).map(|c| v[self.span(c)].iter().sum::<f32>() * mean(c)).collect()), V(v) => V((0..n).map(|c| v[self.span(c)].iter().sum::<Vec3>() * mean(c)).collect()), C(v) => C((0..n).map(|c| v[self.span(c)].iter().sum::<Vec3>() * mean(c)).collect()),
            I(v) => I((0..n).map(|c| (v[self.span(c)].iter().map(|x| *x as f32).sum::<f32>() * mean(c)).round() as i32).collect()), B(v) => B((0..n).map(|c| v[self.span(c)].iter().all(|x| *x)).collect()), Q(_) => return Err(XenError::unsupported("averaging rotations over a strand")),
        })
    }
    /// Keeps these strands, or these points of the strands that still have one.
    fn keep(&self, on: On, keep: &[bool]) -> Hair {
        let mut points = vec![]; let mut curves = vec![]; let mut offsets = vec![0];
        for c in 0..self.cyclic.len() { if on == On::Curve { if !pick(keep, c) { continue; } points.extend(self.span(c).map(|p| p as u32)); } else { points.extend(self.span(c).filter(|p| pick(keep, *p)).map(|p| p as u32)); if points.len() as u32 == offsets[offsets.len() - 1] { continue; } } curves.push(c as u32); offsets.push(points.len() as u32); }
        let by = |i: &[u32], v: &[Vec3]| i.iter().map(|p| v[*p as usize]).collect();
        Hair { offsets, pos: by(&points, &self.pos), radius: points.iter().map(|p| self.radius[*p as usize]).collect(), cyclic: curves.iter().map(|c| self.cyclic[*c as usize]).collect(), smooth: self.smooth, attrs: self.attrs.iter().map(|(k, (d, v))| (k.clone(), (*d, v.take(if *d == On::Curve { &curves } else { &points })))).collect() }
    }
    /// New points on the strands, each between two old ones.
    fn between(&self, offsets: Vec<u32>, at: &[(u32, u32, f32)]) -> Hair {
        Hair { offsets, pos: at.iter().map(|&(a, b, t)| self.pos[a as usize].lerp(self.pos[b as usize], t)).collect(), radius: at.iter().map(|&(a, b, t)| lerp(self.radius[a as usize], self.radius[b as usize], t)).collect(), cyclic: self.cyclic.clone(), smooth: self.smooth, attrs: self.attrs.iter().map(|(k, (d, v))| (k.clone(), (*d, if *d == On::Point { v.mix(at) } else { v.clone() }))).collect() }
    }
    /// Length along strand `c` up to each of its points.
    fn lengths(&self, c: usize) -> Vec<f32> { let mut l = 0.0; let p = &self.pos[self.span(c)]; (0..p.len()).map(|i| { if i > 0 { l += p[i].distance(p[i - 1]); } l }).collect() }
    fn plain(&self, what: &str) -> Result<()> { if self.smooth { return Err(XenError::unsupported(format!("{what} on Catmull-Rom strands; set their type to POLY"))); } if self.cyclic.iter().any(|c| *c) { return Err(XenError::unsupported(format!("{what} on closed strands"))); } Ok(()) }
}
/// Where along a strand of these cumulated lengths `d` lies: the point before, and how far on.
fn locate(l: &[f32], d: f32) -> (usize, f32) { if l.len() < 2 { return (0, 0.0); } let i = l.partition_point(|x| *x <= d).clamp(1, l.len() - 1) - 1; let s = l[i + 1] - l[i]; (i, if s > 0.0 { ((d - l[i]) / s).clamp(0.0, 1.0) } else { 0.0 }) }

/// Mesh of another object as a node sees it.
#[derive(Clone)]
pub struct Shape { pub mesh: Arc<Mesh>, pub to: Mat4 }
#[derive(Clone)]
enum Geo { Hair(Rc<Hair>), Mesh(Rc<(Shape, Vec<Vec3>)>), Empty }
impl Geo { fn id(&self) -> usize { match self { Geo::Hair(h) => Rc::as_ptr(h) as usize, Geo::Mesh(m) => Rc::as_ptr(m) as usize, Geo::Empty => 0 } } }

pub struct Host<'a> { pub shape: &'a dyn Fn(Id<Object>, bool) -> Result<Option<Shape>>, /// Matrix of an object in the hair's space, or in the world.
    pub place: &'a dyn Fn(Id<Object>, bool) -> Mat4, pub render: bool }
struct Run<'a> { tree: &'a NodeTree, group: &'a NodeGroup, inputs: &'a PropBag, host: &'a Host<'a>, from: HashMap<(&'a str, usize), (&'a str, usize)>, start: Rc<Hair>, geo: HashMap<(&'a str, usize), Geo>, cols: HashMap<(&'a str, usize, usize, On), Rc<Col>>, stack: Vec<&'a str>, /// Keeps geometries alive whose addresses are keys of `cols`.
    held: Vec<Geo> }

/// Runs a node group on strands.
pub fn run(group: &NodeGroup, inputs: &PropBag, start: Hair, host: &Host) -> Result<Hair> {
    let mut from = HashMap::new(); for l in &group.tree.links { from.insert((l.to_node.as_str(), l.to_socket), (l.from_node.as_str(), l.from_socket)); }
    let Some((out, _)) = group.tree.nodes.iter().find(|n| n.1.idname == "NodeGroupOutput") else { return Err(XenError::invalid(format!("node group '{}' has no Group Output", group.name))) };
    let mut r = Run { tree: &group.tree, group, inputs, host, from, start: Rc::new(start), geo: HashMap::new(), cols: HashMap::new(), stack: vec![], held: vec![] };
    match r.geo_in(out, 0)? { Geo::Hair(h) => { drop(r); Ok(Rc::unwrap_or_clone(h)) } Geo::Empty => Ok(Hair { offsets: vec![0], ..Default::default() }), Geo::Mesh(_) => Err(XenError::unsupported("node groups that turn hair into a mesh")) }
}

impl<'a> Run<'a> {
    fn node(&self, n: &str) -> Result<&'a Node> { self.tree.nodes.get(n).ok_or_else(|| XenError::not_found(format!("node '{n}'"))) }
    fn enter(&mut self, n: &'a str) -> Result<()> { if self.stack.contains(&n) { return Err(XenError::invalid(format!("node '{n}' feeds itself"))); } self.stack.push(n); Ok(()) }
    fn name<T>(&self, n: &str, r: Result<T>) -> Result<T> { r.map_err(|e| if e.to_string().contains("node '") { e } else { crate::world::wrap(e, &format!("node '{n}'")) }) }
    /// The modifier's value for a group input, else the group's default.
    fn group_input(&self, i: usize) -> Result<PropValue> { let s = self.group.inputs.get(i).ok_or_else(|| XenError::not_found(format!("group input {i}")))?; if self.inputs.get(&format!("{}_use_attribute", s.identifier)).and_then(|v| v.as_bool()) == Some(true) { return Err(XenError::unsupported(format!("group input '{}' read from an attribute", s.name))); } Ok(self.inputs.get(&s.identifier).cloned().unwrap_or_else(|| s.default.clone())) }

    fn geo_in(&mut self, n: &'a str, i: usize) -> Result<Geo> { match self.from.get(&(n, i)).copied() { Some((m, o)) => self.geo_out(m, o), None => Ok(Geo::Empty) } }
    fn geo_out(&mut self, n: &'a str, o: usize) -> Result<Geo> {
        if let Some(g) = self.geo.get(&(n, o)) { return Ok(g.clone()); } self.enter(n)?; let g = self.make_geo(n); self.stack.pop(); let g = self.name(n, g)?; self.held.push(g.clone()); self.geo.insert((n, o), g.clone()); Ok(g)
    }
    fn hair_in(&mut self, n: &'a str) -> Result<Option<Rc<Hair>>> { match self.geo_in(n, 0)? { Geo::Hair(h) => Ok(Some(h)), Geo::Empty => Ok(None), Geo::Mesh(_) => Err(XenError::unsupported("this node on a mesh")) } }
    fn make_geo(&mut self, n: &'a str) -> Result<Geo> {
        let d = self.node(n)?; let p = &d.props; if d.mute { return self.geo_in(n, 0); } let at = |k: &str| d.input_index(k).ok_or_else(|| XenError::invalid(format!("{} has no input '{k}'", d.idname)));
        match d.idname.as_str() {
            "NodeGroupInput" => return Ok(Geo::Hair(self.start.clone())), "NodeReroute" => return self.geo_in(n, 0),
            "GeometryNodeSwitch" => { let on = self.single(n, 0)?.bools()?[0]; return self.geo_in(n, if on { 2 } else { 1 }); }
            "GeometryNodeObjectInfo" => { let Some(o) = self.object(n)? else { return Ok(Geo::Empty) }; return Ok((self.host.shape)(o, p.str("transform_space") == "RELATIVE")?.map_or(Geo::Empty, |s| { let v = s.mesh.positions.iter().map(|v| s.to.transform_point3(*v)).collect(); Geo::Mesh(Rc::new((s, v))) })); }
            _ => {}
        }
        let Some(h) = self.hair_in(n)? else { return Ok(Geo::Empty) }; let g = Geo::Hair(h.clone());
        Ok(Geo::Hair(Rc::new(match d.idname.as_str() {
            "GeometryNodeSetPosition" => {
                let on = self.col(n, 1, &g, On::Point)?.bools()?; let to = match self.from.contains_key(&(n, 2)) { true => self.col(n, 2, &g, On::Point)?.vectors()?, false => h.pos.clone() }; let off = self.col(n, 3, &g, On::Point)?.vectors()?;
                let mut new = (*h).clone(); for i in 0..new.pos.len() { if pick(&on, i) { new.pos[i] = pick(&to, i) + pick(&off, i); } } new
            }
            "GeometryNodeSetCurveRadius" => { let on = self.col(n, 1, &g, On::Point)?.bools()?; let r = self.col(n, 2, &g, On::Point)?.floats()?; let mut new = (*h).clone(); for i in 0..new.radius.len() { if pick(&on, i) { new.radius[i] = pick(&r, i).max(0.0); } } new }
            "GeometryNodeDeleteGeometry" => { let on = match p.str("domain") { "CURVE" => On::Curve, "POINT" => On::Point, x => return Err(XenError::unsupported(format!("deleting {x} elements of hair"))) }; let del = self.col(n, 1, &g, on)?.bools()?; h.keep(on, &each(&del, |x| !x)) }
            "GeometryNodeCaptureAttribute" => {
                let on = match p.str("domain") { "CURVE" => On::Curve, "POINT" => On::Point, x => return Err(XenError::unsupported(format!("capturing on {x}"))) }; let mut new = (*h).clone();
                for (i, s) in d.inputs.iter().enumerate().skip(1) { if s.kind == "CUSTOM" || s.identifier == "Selection" { continue; } let v = self.col(n, i, &g, on)?.to(&s.kind)?.full(h.len(on)); new.attrs.insert(format!("\0{n}\0{i}"), (on, v)); } new
            }
            "GeometryNodeTrimCurve" => {
                h.plain("Trim Curve")?; let long = p.str("mode") == "LENGTH"; let (s, e) = if long { (at("Start_001")?, at("End_001")?) } else { (at("Start")?, at("End")?) };
                let on = self.col(n, 1, &g, On::Curve)?.bools()?; let (s, e) = (self.col(n, s, &g, On::Curve)?.floats()?, self.col(n, e, &g, On::Curve)?.floats()?); let (mut to, mut offsets) = (vec![], vec![0]);
                for c in 0..h.cyclic.len() {
                    let r = h.span(c); let l = h.lengths(c); let whole = l.last().copied().unwrap_or(0.0); let k = r.start as u32; let part = |x: f32| (if long { x } else { x * whole }).clamp(0.0, whole);
                    if !pick(&on, c) || r.len() < 2 { to.extend(r.map(|i| (i as u32, i as u32, 0.0))); } else {
                        let (a, b) = (part(pick(&s, c)), part(pick(&e, c))); let ((i, t), (j, u)) = (locate(&l, a), locate(&l, b.max(a))); let first = (k + i as u32, k + i as u32 + 1, t); to.push(first);
                        if b > a { to.extend((i + 1..=j).filter(|q| l[*q] > a && l[*q] < b).map(|q| (k + q as u32, k + q as u32, 0.0))); to.push((k + j as u32, k + j as u32 + 1, u)); }
                    }
                    offsets.push(to.len() as u32);
                }
                h.between(offsets, &to)
            }
            "GeometryNodeResampleCurve" => {
                h.plain("Resample Curve")?; let mode = match at("Mode") { Ok(i) => { if self.from.contains_key(&(n, i)) { return Err(XenError::unsupported("a linked Mode")); } d.inputs[i].default.as_str().unwrap_or("Count").to_uppercase() } Err(_) => p.str("mode").to_uppercase() }; if mode == "EVALUATED" { return Ok(g); }
                let on = self.col(n, 1, &g, On::Curve)?.bools()?; let long = mode == "LENGTH"; let v = self.col(n, at(if long { "Length" } else { "Count" })?, &g, On::Curve)?; let (count, step) = if long { (vec![0], v.floats()?) } else { (v.ints()?, vec![0.0]) }; let (mut to, mut offsets) = (vec![], vec![0]);
                for c in 0..h.cyclic.len() {
                    let r = h.span(c); let k = r.start as u32; if !pick(&on, c) || r.is_empty() { to.extend(r.map(|i| (i as u32, i as u32, 0.0))); offsets.push(to.len() as u32); continue; }
                    let l = h.lengths(c); let whole = l[l.len() - 1]; let m = if long { (whole / pick(&step, c).max(1e-4)) as usize + 1 } else { pick(&count, c).max(1) as usize };
                    for q in 0..m { let (i, t) = locate(&l, if m > 1 { whole * q as f32 / (m - 1) as f32 } else { 0.0 }); let i = k + i as u32; to.push(if q + 1 == m && m > 1 { let e = k + r.len() as u32 - 1; (e, e, 0.0) } else { (i, (i + 1).min(k + r.len() as u32 - 1), t) }); } offsets.push(to.len() as u32);
                }
                h.between(offsets, &to)
            }
            k => return Err(XenError::unsupported(format!("geometry node {k}"))),
        })))
    }
    fn object(&mut self, n: &'a str) -> Result<Option<Id<Object>>> {
        let mut at = (n, 0); loop { match self.from.get(&at).copied() { None => { let v = &self.node(at.0)?.inputs[at.1].default; return Ok(match v { PropValue::Ref(DataRef::Object(o)) => Some(*o), _ => None }); } Some((m, o)) => match self.node(m)?.idname.as_str() { "NodeGroupInput" => return Ok(match self.group_input(o)? { PropValue::Ref(DataRef::Object(o)) => Some(o), _ => None }), "NodeReroute" => at = (m, 0), k => return Err(XenError::unsupported(format!("an object from {k}"))) } } }
    }
    /// A value that is the same everywhere.
    fn single(&mut self, n: &'a str, i: usize) -> Result<Col> { let c = self.col(n, i, &Geo::Empty, On::Point)?; if c.len() == 1 { Ok(c) } else { Err(XenError::invalid("a single value is needed here, not a field")) } }
    fn text(&self, n: &str, i: usize) -> Result<String> { match self.from.get(&(n, i)) { None => Ok(self.node(n)?.inputs[i].default.as_str().unwrap_or("").to_string()), Some((m, o)) if self.node(m)?.idname == "NodeGroupInput" => Ok(self.group_input(*o)?.as_str().unwrap_or("").to_string()), Some(_) => Err(XenError::unsupported("a computed text")) } }

    /// Input `i` of a node over the elements of `g`: as many values as elements, or one.
    fn col(&mut self, n: &'a str, i: usize, g: &Geo, on: On) -> Result<Col> {
        if let Some((m, o)) = self.from.get(&(n, i)).copied() { return Ok((*self.out(m, o, g, on)?).clone()); }
        let s = self.node(n)?.inputs.get(i).ok_or_else(|| XenError::invalid(format!("input {i} is missing")))?; constant(&s.default, &s.kind)
    }
    fn out(&mut self, n: &'a str, o: usize, g: &Geo, on: On) -> Result<Rc<Col>> {
        let k = (n, o, g.id(), on); if let Some(c) = self.cols.get(&k) { return Ok(c.clone()); }
        self.enter(n)?; let c = self.field(n, o, g, on); self.stack.pop(); let c = Rc::new(self.name(n, c)?); self.cols.insert(k, c.clone()); Ok(c)
    }
    fn field(&mut self, n: &'a str, o: usize, g: &Geo, on: On) -> Result<Col> {
        let d = self.node(n)?; let p = &d.props; if d.mute { return Err(XenError::unsupported("muted field nodes")); } let slot = d.outputs.get(o).ok_or_else(|| XenError::invalid(format!("output {o} is missing")))?;
        let need = || match g { Geo::Hair(h) => Ok(h.clone()), Geo::Empty => Ok(Rc::new(Hair { offsets: vec![0], ..Default::default() })), Geo::Mesh(_) => Err(XenError::unsupported("this node over a mesh")) };
        macro_rules! f { ($i:expr) => { self.col(n, $i, g, on)?.floats()? } } macro_rules! v { ($i:expr) => { self.col(n, $i, g, on)?.vectors()? } }
        let domain = || match p.str("domain") { "CURVE" => Ok(On::Curve), "POINT" | "" => Ok(On::Point), x => Err(XenError::unsupported(format!("the {x} domain"))) };
        Ok(match d.idname.as_str() {
            "NodeGroupInput" => constant(&self.group_input(o)?, &slot.kind)?, "NodeReroute" => self.col(n, 0, g, on)?,
            "ShaderNodeValue" | "FunctionNodeInputInt" | "FunctionNodeInputBool" | "FunctionNodeInputVector" => constant(match d.idname.as_str() { "ShaderNodeValue" => &slot.default, k => p.get(match k { "FunctionNodeInputInt" => "integer", "FunctionNodeInputBool" => "boolean", _ => "vector" }).unwrap_or(&slot.default) }, &slot.kind)?,
            "GeometryNodeIsViewport" => B(vec![!self.host.render]),
            "GeometryNodeInputPosition" => match g { Geo::Mesh(m) => V(m.1.clone()), _ => { let h = need()?; h.adapt(V(h.pos.clone()), On::Point, on)? } },
            "GeometryNodeInputRadius" => { let h = need()?; h.adapt(F(h.radius.clone()), On::Point, on)? }
            "GeometryNodeInputIndex" => I((0..need()?.len(on) as i32).collect()),
            "GeometryNodeInputNamedAttribute" => {
                let name = self.text(n, 0)?; let h = need()?; let got = match name.as_str() { "position" => Some((On::Point, V(h.pos.clone()))), "radius" => Some((On::Point, F(h.radius.clone()))), k => h.attrs.get(k).cloned() };
                if slot.kind == "BOOLEAN" && slot.name == "Exists" { return Ok(B(vec![got.is_some()])); } let kind = p.str("data_type"); match got { Some((d, v)) => h.adapt(v.to(kind)?, d, on)?, None => zero(kind)? }
            }
            "GeometryNodeCaptureAttribute" => { let h = need()?; let (d, v) = h.attrs.get(&format!("\0{n}\0{o}")).cloned().ok_or_else(|| XenError::invalid("its captured value is used on a geometry that did not pass through it"))?; h.adapt(v, d, on)? }
            "GeometryNodeSplineParameter" => {
                let h = need()?; if on == On::Curve { return Err(XenError::unsupported("Spline Parameter for whole strands")); } if o == 2 { return Ok(I((0..h.cyclic.len()).flat_map(|c| 0..h.span(c).len() as i32).collect())); } h.plain("Spline Parameter")?;
                F((0..h.cyclic.len()).flat_map(|c| { let mut l = h.lengths(c); if o == 0 { let (whole, m) = (l.last().copied().unwrap_or(0.0), l.len()); for (i, x) in l.iter_mut().enumerate() { *x = if whole > 0.0 { *x / whole } else if m > 1 { i as f32 / (m - 1) as f32 } else { 0.0 }; } } l }).collect())
            }
            "GeometryNodeCurveOfPoint" => {
                let h = need()?; let at = if self.from.contains_key(&(n, 0)) { self.col(n, 0, g, on)?.ints()? } else { (0..h.len(on) as i32).collect() }; let own = h.owner();
                I(at.iter().map(|&i| { let Some(&c) = usize::try_from(i).ok().and_then(|i| own.get(i)) else { return 0 }; if o == 0 { c as i32 } else { i - h.offsets[c as usize] as i32 } }).collect())
            }
            "GeometryNodePointsOfCurve" => {
                if self.from.contains_key(&(n, 1)) { return Err(XenError::unsupported("Points of Curve with weights")); } let h = need()?; let at = if self.from.contains_key(&(n, 0)) { self.col(n, 0, g, on)?.ints()? } else { (0..h.len(on) as i32).collect() }; let sort = self.col(n, 2, g, on)?.ints()?;
                I((0..at.len().max(sort.len())).map(|i| { let Some(c) = usize::try_from(pick(&at, i)).ok().filter(|c| *c < h.cyclic.len()) else { return 0 }; let s = h.span(c); if o == 1 { s.len() as i32 } else if s.is_empty() { 0 } else { (s.start as i32) + pick(&sort, i).rem_euclid(s.len() as i32) } }).collect())
            }
            "GeometryNodeFieldAtIndex" => { let h = need()?; let from = domain()?; let v = self.col(n, 0, g, from)?.to(p.str("data_type"))?.full(h.len(from)); let at = self.col(n, 1, g, on)?.ints()?; sample(&v, &at, false, p.str("data_type"))? }
            "GeometryNodeSampleIndex" => {
                let src = self.geo_in(n, 0)?; let from = domain()?; let kind = p.str("data_type"); let len = match &src { Geo::Mesh(m) => if from == On::Point { m.1.len() } else { return Err(XenError::unsupported("sampling a mesh on this domain")) }, Geo::Hair(h) => h.len(from), Geo::Empty => return zero(kind) };
                let v = self.col(n, 1, &src, from)?.to(kind)?; let at = self.col(n, 2, g, on)?.ints()?; if len == 0 { return zero(kind); } sample(&v.full(len), &at, p.bool("clamp"), kind)?
            }
            "GeometryNodeAttributeDomainSize" => {
                let want = p.str("component"); let src = self.geo_in(n, 0)?; I(vec![match (&src, want, slot.name.as_str()) { (Geo::Mesh(m), "MESH", k) => match k { "Point Count" => m.0.mesh.verts_len() as i32, "Edge Count" => m.0.mesh.edges_len() as i32, "Face Count" => m.0.mesh.faces_len() as i32, "Face Corner Count" => m.0.mesh.corners_len() as i32, _ => 0 }, (Geo::Hair(h), "CURVE", "Point Count") => h.pos.len() as i32, (Geo::Hair(h), "CURVE", "Spline Count") => h.cyclic.len() as i32, _ => 0 }])
            }
            "GeometryNodeBlurAttribute" => {
                let h = need()?; if on == On::Curve { return Err(XenError::unsupported("Blur Attribute over whole strands")); } let steps = self.single(n, 1)?.ints()?[0].max(0); let w = self.col(n, 2, g, on)?.floats()?; let kind = p.str("data_type"); let v = self.col(n, 0, g, on)?.to(kind)?.full(h.pos.len());
                let near: Vec<[u32; 2]> = (0..h.cyclic.len()).flat_map(|c| { let (s, cyc) = (h.span(c), h.cyclic[c]); let (a, e) = (s.start as u32, s.end as u32); s.map(move |i| { let i = i as u32; [if i > a { i - 1 } else if cyc { e - 1 } else { i }, if i + 1 < e { i + 1 } else if cyc { a } else { i }] }) }).collect();
                let w = each(&w, |x| x.clamp(0.0, 1.0)); match v { F(v) => F(blur(v, &near, &w, steps)), V(v) => V(blur(v, &near, &w, steps)), C(v) => C(blur(v, &near, &w, steps)), _ => return Err(XenError::unsupported(format!("blurring {kind}"))) }
            }
            "GeometryNodeObjectInfo" => { let m = match self.object(n)? { Some(o) => (self.host.place)(o, p.str("transform_space") == "RELATIVE"), None => Mat4::IDENTITY }; let (s, r, t) = m.to_scale_rotation_translation(); match slot.name.as_str() { "Location" => V(vec![t]), "Rotation" => Q(vec![r]), "Scale" => V(vec![s]), k => return Err(XenError::unsupported(format!("the {k} of Object Info as a value"))) } }
            "GeometryNodeSwitch" => { let on_ = self.col(n, 0, g, on)?.bools()?; let kind = p.str("input_type"); if on_.len() == 1 { return self.col(n, 1 + on_[0] as usize, g, on)?.to(kind); } let c = on_.len(); let (a, b) = (self.col(n, 1, g, on)?.to(kind)?, self.col(n, 2, g, on)?.to(kind)?); choose(&on_, a.full(c), b.full(c))? }
            "FunctionNodeCompare" => {
                let kind = p.str("data_type"); let find = |k: &str| d.inputs.iter().position(|s| s.name == k && match kind { "INT" => s.kind == "INT", "FLOAT" => s.kind == "VALUE", _ => s.kind == "VECTOR" }).or_else(|| d.inputs.iter().position(|s| s.name == k)); let (Some(a), Some(b)) = (find("A"), find("B")) else { return Err(XenError::invalid("its inputs A and B are missing")) }; let eps = d.inputs.iter().position(|s| s.name == "Epsilon"); let op = p.str("operation");
                match kind {
                    "INT" => { let (a, b) = (self.col(n, a, g, on)?.ints()?, self.col(n, b, g, on)?.ints()?); B(two(&a, &b, compare(op)?)) }
                    "FLOAT" => { let (a, b) = (f!(a), f!(b)); let e = if matches!(op, "EQUAL" | "NOT_EQUAL") { match eps { Some(i) => f!(i), None => vec![0.001] } } else { vec![0.0] }; match op { "EQUAL" => B(three(&a, &b, &e, |a, b, e| (a - b).abs() <= e)), "NOT_EQUAL" => B(three(&a, &b, &e, |a, b, e| (a - b).abs() > e)), _ => B(two(&a, &b, compare(op)?)) } }
                    k => return Err(XenError::unsupported(format!("comparing {k}"))),
                }
            }
            "ShaderNodeCombineXYZ" => { let (x, y, z) = (f!(0), f!(1), f!(2)); V(three(&x, &y, &z, Vec3::new)) }
            "ShaderNodeSeparateXYZ" => F(each(&v!(0), |v| v[o.min(2)])),
            "ShaderNodeMath" => { let op = p.str("operation"); let a = f!(0); let b = if one(op) { vec![0.0] } else { f!(1) }; let c = if matches!(op, "MULTIPLY_ADD" | "WRAP" | "COMPARE" | "SMOOTH_MIN" | "SMOOTH_MAX") { f!(2) } else { vec![0.0] }; let m = math(op)?; let r = three(&a, &b, &c, m); F(if p.bool("use_clamp") { each(&r, |x| x.clamp(0.0, 1.0)) } else { r }) }
            "ShaderNodeVectorMath" => vector(p.str("operation"), &v!(0), |i| if i == 3 { self.col(n, 3, g, on) } else { self.col(n, i, g, on)?.vectors().map(V) })?,
            "FunctionNodeRotateVector" => { let (a, q) = (v!(0), self.col(n, 1, g, on)?.turns()?); V(two(&a, &q, |a, q| q * a)) }
            "FunctionNodeAxesToRotation" => { let ax = |k: &str| match p.str(k) { "X" => 0, "Y" => 1, _ => 2 }; let (i, j) = (ax("primary_axis"), ax("secondary_axis")); if i == j { return Err(XenError::invalid("its two axes are the same")); } let (a, b) = (v!(0), v!(1)); Q(two(&a, &b, |a, b| axes(i, j, a, b))) }
            "ShaderNodeTexVoronoi" => {
                if p.str("feature") != "F1" || p.str("voronoi_dimensions") != "3D" || p.str("distance") != "EUCLIDEAN" || p.bool("normalize") { return Err(XenError::unsupported("this kind of Voronoi texture (3D F1 Euclidean only)")); } let at = |k: &str| d.input_index(k).ok_or_else(|| XenError::invalid(format!("no input '{k}'")));
                if self.single(n, at("Detail")?)?.floats()?[0] != 0.0 { return Err(XenError::unsupported("Voronoi with detail")); } let x = if self.from.contains_key(&(n, 0)) { v!(0) } else { match g { Geo::Mesh(m) => m.1.clone(), _ => need()?.adapt(V(need()?.pos.clone()), On::Point, on)?.vectors()? } }; let (s, r) = (f!(at("Scale")?), f!(at("Randomness")?));
                let r = three(&x, &s, &r, voronoi); match o { 0 => F(each(&r, |r| r.0)), 1 => C(each(&r, |r| r.1)), 2 => V(each(&r, |r| r.2)), _ => return Err(XenError::unsupported("this output")) }
            }
            k => return Err(XenError::unsupported(format!("geometry node {k}"))),
        })
    }
}

fn constant(v: &PropValue, kind: &str) -> Result<Col> {
    let n = v.as_f64(); let l = || match v { PropValue::Floats(v) if v.len() >= 3 => Some(Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)), _ => n.map(|x| Vec3::splat(x as f32)) };
    Ok(match kind { "VALUE" => F(vec![n.unwrap_or(0.0) as f32]), "INT" => I(vec![n.unwrap_or(0.0) as i32]), "BOOLEAN" => B(vec![v.as_bool().unwrap_or(n.unwrap_or(0.0) != 0.0)]), "VECTOR" => V(vec![l().unwrap_or(Vec3::ZERO)]), "RGBA" => C(vec![l().unwrap_or(Vec3::ZERO)]), "ROTATION" => V(vec![l().unwrap_or(Vec3::ZERO)]).to("ROTATION")?, k => return Err(XenError::unsupported(format!("a {k} as a value"))) })
}
fn zero(kind: &str) -> Result<Col> { F(vec![0.0]).to(match kind { "QUATERNION" | "ROTATION" => return Ok(Q(vec![Quat::IDENTITY])), k => k }) }
fn sample(v: &Col, at: &[i32], clamp: bool, kind: &str) -> Result<Col> {
    let n = v.len() as i32; if n == 0 { return zero(kind); } let ok: Vec<bool> = at.iter().map(|i| clamp || (0..n).contains(i)).collect(); let r = v.take(&at.iter().map(|i| (*i).clamp(0, n - 1) as u32).collect::<Vec<_>>());
    if ok.iter().all(|x| *x) { return Ok(r); } choose(&ok, match zero(kind)? { Q(_) => Q(vec![Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)]), z => z }.full(at.len()), r)
}
fn choose(on: &[bool], a: Col, b: Col) -> Result<Col> {
    fn z<T: Copy>(on: &[bool], a: Vec<T>, b: Vec<T>) -> Vec<T> { on.iter().zip(a.into_iter().zip(b)).map(|(o, (a, b))| if *o { b } else { a }).collect() }
    Ok(match (a, b) { (F(a), F(b)) => F(z(on, a, b)), (I(a), I(b)) => I(z(on, a, b)), (B(a), B(b)) => B(z(on, a, b)), (V(a), V(b)) => V(z(on, a, b)), (C(a), C(b)) => C(z(on, a, b)), (Q(a), Q(b)) => Q(z(on, a, b)), _ => return Err(XenError::invalid("its two values differ in type")) })
}
/// Length of the combined column: one value goes with any number, none with none.
fn many(l: &[usize]) -> usize { l.iter().copied().find(|x| *x != 1).unwrap_or(1) }
fn two<X: Copy, Y: Copy, U>(a: &[X], b: &[Y], f: impl Fn(X, Y) -> U) -> Vec<U> { (0..many(&[a.len(), b.len()])).map(|i| f(pick(a, i), pick(b, i))).collect() }
fn three<X: Copy, Y: Copy, Z: Copy, U>(a: &[X], b: &[Y], c: &[Z], f: impl Fn(X, Y, Z) -> U) -> Vec<U> { (0..many(&[a.len(), b.len(), c.len()])).map(|i| f(pick(a, i), pick(b, i), pick(c, i))).collect() }
fn compare<T: PartialOrd>(op: &str) -> Result<fn(T, T) -> bool> { Ok(match op { "LESS_THAN" => |a, b| a < b, "LESS_EQUAL" => |a, b| a <= b, "GREATER_THAN" => |a, b| a > b, "GREATER_EQUAL" => |a, b| a >= b, "EQUAL" => |a, b| a == b, "NOT_EQUAL" => |a, b| a != b, k => return Err(XenError::unsupported(format!("comparison {k}"))) }) }
fn blur<T: Copy + std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>>(mut v: Vec<T>, near: &[[u32; 2]], w: &[f32], steps: i32) -> Vec<T> {
    for _ in 0..steps { v = (0..v.len()).map(|i| { let w = pick(w, i); let (mut s, mut t) = (v[i], 1.0); for &j in &near[i] { if j as usize != i { s = s + v[j as usize] * w; t += w; } } s * (1.0 / t) }).collect(); } v
}
fn one(op: &str) -> bool { matches!(op, "SQRT" | "INVERSE_SQRT" | "ABSOLUTE" | "EXPONENT" | "SIGN" | "ROUND" | "FLOOR" | "CEIL" | "TRUNC" | "FRACT" | "SINE" | "COSINE" | "TANGENT" | "ARCSINE" | "ARCCOSINE" | "ARCTANGENT" | "SINH" | "COSH" | "TANH" | "RADIANS" | "DEGREES") }
fn math(op: &str) -> Result<fn(f32, f32, f32) -> f32> {
    fn wrap(a: f32, hi: f32, lo: f32) -> f32 { let r = hi - lo; if r != 0.0 { a - r * ((a - lo) / r).floor() } else { lo } }
    fn smin(a: f32, b: f32, c: f32) -> f32 { if c == 0.0 { return a.min(b); } let h = (c - (a - b).abs()).max(0.0) / c; a.min(b) - h * h * h * c / 6.0 }
    Ok(match op {
        "ADD" => |a, b, _| a + b, "SUBTRACT" => |a, b, _| a - b, "MULTIPLY" => |a, b, _| a * b, "DIVIDE" => |a, b, _| if b == 0.0 { 0.0 } else { a / b }, "MULTIPLY_ADD" => |a, b, c| a * b + c, "POWER" => |a, b, _| if a < 0.0 && b != b.trunc() { 0.0 } else { a.powf(b) }, "LOGARITHM" => |a, b, _| if a > 0.0 && b > 0.0 && b != 1.0 { a.ln() / b.ln() } else { 0.0 },
        "SQRT" => |a, _, _| if a > 0.0 { a.sqrt() } else { 0.0 }, "INVERSE_SQRT" => |a, _, _| if a > 0.0 { 1.0 / a.sqrt() } else { 0.0 }, "ABSOLUTE" => |a, _, _| a.abs(), "EXPONENT" => |a, _, _| a.exp(), "MINIMUM" => |a, b, _| a.min(b), "MAXIMUM" => |a, b, _| a.max(b), "LESS_THAN" => |a, b, _| (a < b) as u8 as f32, "GREATER_THAN" => |a, b, _| (a > b) as u8 as f32,
        "SIGN" => |a, _, _| if a > 0.0 { 1.0 } else if a < 0.0 { -1.0 } else { 0.0 }, "COMPARE" => |a, b, c| (a == b || (a - b).abs() <= c.max(f32::EPSILON)) as u8 as f32, "SMOOTH_MIN" => smin, "SMOOTH_MAX" => |a, b, c| -smin(-a, -b, c),
        "ROUND" => |a, _, _| (a + 0.5).floor(), "FLOOR" => |a, _, _| a.floor(), "CEIL" => |a, _, _| a.ceil(), "TRUNC" => |a, _, _| a.trunc(), "FRACT" => |a, _, _| a - a.floor(), "MODULO" => |a, b, _| if b == 0.0 { 0.0 } else { a % b }, "FLOORED_MODULO" => |a, b, _| if b == 0.0 { 0.0 } else { a - (a / b).floor() * b }, "WRAP" => wrap, "SNAP" => |a, b, _| if b == 0.0 { 0.0 } else { (a / b).floor() * b },
        "PINGPONG" => |a, b, _| if b == 0.0 { 0.0 } else { let x = (a - b) / (b * 2.0); ((x - x.floor()) * b * 2.0 - b).abs() }, "SINE" => |a, _, _| a.sin(), "COSINE" => |a, _, _| a.cos(), "TANGENT" => |a, _, _| a.tan(), "ARCSINE" => |a, _, _| a.clamp(-1.0, 1.0).asin(), "ARCCOSINE" => |a, _, _| a.clamp(-1.0, 1.0).acos(), "ARCTANGENT" => |a, _, _| a.atan(), "ARCTAN2" => |a, b, _| a.atan2(b),
        "SINH" => |a, _, _| a.sinh(), "COSH" => |a, _, _| a.cosh(), "TANH" => |a, _, _| a.tanh(), "RADIANS" => |a, _, _| a.to_radians(), "DEGREES" => |a, _, _| a.to_degrees(), k => return Err(XenError::unsupported(format!("math operation {k}"))),
    })
}
fn vector(op: &str, a: &[Vec3], mut input: impl FnMut(usize) -> Result<Col>) -> Result<Col> {
    let safe = |a: f32, b: f32| if b == 0.0 { 0.0 } else { a / b }; let v1 = |f: fn(Vec3) -> Vec3| Ok(V(each(a, f)));
    match op { "NORMALIZE" => return v1(|a| a.normalize_or_zero()), "ABSOLUTE" => return v1(|a| a.abs()), "FLOOR" => return v1(|a| a.floor()), "CEIL" => return v1(|a| a.ceil()), "FRACTION" => return v1(|a| a - a.floor()), "SINE" => return v1(|a| a.map(f32::sin)), "COSINE" => return v1(|a| a.map(f32::cos)), "LENGTH" => return Ok(F(each(a, |a| a.length()))), "SCALE" => { let s = input(3)?.floats()?; return Ok(V(two(a, &s, |a, s| a * s))); } _ => {} }
    let b = input(1)?.vectors()?; let v2 = |f: &dyn Fn(Vec3, Vec3) -> Vec3| Ok(V(two(a, &b, f)));
    match op {
        "ADD" => v2(&|a, b| a + b), "SUBTRACT" => v2(&|a, b| a - b), "MULTIPLY" => v2(&|a, b| a * b), "DIVIDE" => v2(&|a, b| Vec3::new(safe(a.x, b.x), safe(a.y, b.y), safe(a.z, b.z))), "CROSS_PRODUCT" => v2(&|a, b| a.cross(b)), "MINIMUM" => v2(&|a, b| a.min(b)), "MAXIMUM" => v2(&|a, b| a.max(b)),
        "PROJECT" => v2(&|a, b| { let l = b.length_squared(); if l == 0.0 { Vec3::ZERO } else { b * (a.dot(b) / l) } }), "REFLECT" => v2(&|a, b| { let n = b.normalize_or_zero(); a - n * (2.0 * n.dot(a)) }), "DOT_PRODUCT" => Ok(F(two(a, &b, |a, b| a.dot(b)))), "DISTANCE" => Ok(F(two(a, &b, |a, b| a.distance(b)))),
        "MULTIPLY_ADD" => { let c = input(2)?.vectors()?; Ok(V(three(a, &b, &c, |a, b, c| a * b + c))) } k => Err(XenError::unsupported(format!("vector operation {k}"))),
    }
}
/// The rotation that takes axis `i` to `a` and axis `j` as near as may be to `b`.
fn axes(i: usize, j: usize, a: Vec3, b: Vec3) -> Quat {
    let (Some(x), k) = (a.try_normalize(), 3 - i - j) else { return Quat::IDENTITY }; let y = (b - x * b.dot(x)).try_normalize().unwrap_or_else(|| x.any_orthonormal_vector()); let mut m = Mat3::IDENTITY; *m.col_mut(i) = x; *m.col_mut(j) = y; *m.col_mut(k) = if (i + 1) % 3 == j { x.cross(y) } else { y.cross(x) }; Quat::from_mat3(&m)
}
/// Distance, colour and place of the nearest cell point. After Cycles' kernel (Apache-2.0, Blender Authors); the hash is
/// PCG3D by Jarzynski and Olano.
fn voronoi(at: Vec3, scale: f32, random: f32) -> (f32, Vec3, Vec3) {
    let hash = |c: IVec3| { let mut v = c.as_uvec3().wrapping_mul(UVec3::splat(1664525)).wrapping_add(UVec3::splat(1013904223)); let turn = |v: &mut UVec3| { v.x = v.x.wrapping_add(v.y.wrapping_mul(v.z)); v.y = v.y.wrapping_add(v.z.wrapping_mul(v.x)); v.z = v.z.wrapping_add(v.x.wrapping_mul(v.y)); }; turn(&mut v); v ^= (v.as_ivec3() >> 16i32).as_uvec3(); turn(&mut v); (v & UVec3::splat(0x7fff_ffff)).as_vec3() * (1.0 / 2147483647.0f32) };
    let x = at * scale; let cell = x.floor(); let (l, cell) = (x - cell, cell.as_ivec3()); let random = random.clamp(0.0, 1.0); let mut best = (f32::MAX, IVec3::ZERO, Vec3::ZERO);
    for k in -1..=1 { for j in -1..=1 { for i in -1..=1 { let o = IVec3::new(i, j, k); let p = o.as_vec3() + hash(cell.wrapping_add(o)) * random; let d = p.distance(l); if d < best.0 { best = (d, o, p); } } } }
    (best.0, hash(cell.wrapping_add(best.1)), if scale != 0.0 { (best.2 + cell.as_vec3()) / scale } else { Vec3::ZERO })
}
