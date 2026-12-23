//! Fields: expressions over the elements of a geometry. Arithmetic runs in blocks, so that a chain of nodes touches each element once while it is in
//! the cache; what needs all elements at once (neighbours, sums, other domains) runs on whole columns. Equal expressions share one node.
use crate::{geo::*, value::*};
use rayon::prelude::*;
use std::{cell::{OnceCell, RefCell}, collections::HashMap, sync::Arc};
use xen_core::*;

pub type Fld = Arc<Expr>;
pub type Fun = Arc<dyn Fn(&[&Col], usize) -> Vec<Col> + Send + Sync>;
pub struct Expr { pub ty: Ty, pub op: Op }
pub enum Op { Const(Col), Out(Arc<Call>, usize), Index, /// A stored attribute by name.
    Attr(Arc<str>), Whole(Arc<Whole>, usize) }
/// Values made element by element.
pub struct Call { pub f: Fun, pub args: Vec<Fld> }
/// Values that need the context: whole columns, or one value.
pub struct Whole { pub f: Box<dyn Fn(&Eval) -> Result<Vec<Col>> + Send + Sync>, pub outs: Vec<Ty> }
impl std::fmt::Debug for Expr { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { match &self.op { Op::Const(c) => write!(f, "{c:?}"), Op::Out(_, i) => write!(f, "call.{i}"), Op::Index => write!(f, "index"), Op::Attr(n) => write!(f, "attribute {n:?}"), Op::Whole(_, i) => write!(f, "whole.{i}") } } }

const BLOCK: usize = 2048;
pub fn konst(c: Col) -> Fld { Arc::new(Expr { ty: c.ty(), op: Op::Const(c) }) }
pub fn k<T: Elem>(v: T) -> Fld { konst(T::put(vec![v])) }
pub fn index() -> Fld { Arc::new(Expr { ty: Ty::I, op: Op::Index }) }
pub fn attr(name: &str, ty: Ty) -> Fld { Arc::new(Expr { ty, op: Op::Attr(name.into()) }) }
pub fn position() -> Fld { attr("position", Ty::V) }
pub fn whole(outs: &[Ty], f: impl Fn(&Eval) -> Result<Vec<Col>> + Send + Sync + 'static) -> Vec<Fld> { let w = Arc::new(Whole { f: Box::new(f), outs: outs.to_vec() }); outs.iter().enumerate().map(|(i, t)| Arc::new(Expr { ty: *t, op: Op::Whole(w.clone(), i) })).collect() }
pub fn whole1(ty: Ty, f: impl Fn(&Eval) -> Result<Col> + Send + Sync + 'static) -> Fld { whole(&[ty], move |e| Ok(vec![f(e)?])).remove(0) }
/// Of constants, at once.
pub fn call(outs: &[Ty], args: Vec<Fld>, f: impl Fn(&[&Col], usize) -> Vec<Col> + Send + Sync + 'static) -> Vec<Fld> {
    if args.iter().all(|a| matches!(a.op, Op::Const(_))) { let c: Vec<&Col> = args.iter().filter_map(|a| if let Op::Const(c) = &a.op { Some(c) } else { None }).collect(); return f(&c, 1).into_iter().map(konst).collect(); }
    let c = Arc::new(Call { f: Arc::new(f), args }); outs.iter().enumerate().map(|(i, t)| Arc::new(Expr { ty: *t, op: Op::Out(c.clone(), i) })).collect()
}
pub fn cast_to(f: Fld, ty: Ty) -> Fld { if f.ty == ty { return f; } call(&[ty], vec![f], move |a, _| vec![cast(a[0], ty)]).remove(0) }
pub fn map1<A: Elem + Copy, R: Elem>(a: Fld, f: impl Fn(A) -> R + Send + Sync + 'static) -> Fld { call(&[R::TY], vec![cast_to(a, A::TY)], move |c, _| vec![R::put(A::get(c[0]).iter().map(|x| f(*x)).collect())]).remove(0) }
pub fn map2<A: Elem + Copy, B: Elem + Copy, R: Elem>(a: Fld, b: Fld, f: impl Fn(A, B) -> R + Send + Sync + 'static) -> Fld {
    call(&[R::TY], vec![cast_to(a, A::TY), cast_to(b, B::TY)], move |c, n| { let (x, y) = (A::get(c[0]), B::get(c[1])); vec![R::put(match (x.len(), y.len()) { (1, 1) => vec![f(x[0], y[0])], (1, _) => { let x = x[0]; y.iter().map(|y| f(x, *y)).collect() } (_, 1) => { let y = y[0]; x.iter().map(|x| f(*x, y)).collect() } _ => x[..n].iter().zip(&y[..n]).map(|(x, y)| f(*x, *y)).collect() })] }).remove(0)
}
/// How many values blocks of arguments give: one, if they all are.
pub fn width(a: &[&Col], n: usize) -> usize { if a.iter().all(|c| c.len() == 1) { 1 } else { n } }
pub fn map3<A: Elem + Copy, B: Elem + Copy, C: Elem + Copy, R: Elem>(a: Fld, b: Fld, c: Fld, f: impl Fn(A, B, C) -> R + Send + Sync + 'static) -> Fld { call(&[R::TY], vec![cast_to(a, A::TY), cast_to(b, B::TY), cast_to(c, C::TY)], move |s, n| { let (x, y, z) = (A::get(s[0]), B::get(s[1]), C::get(s[2])); vec![R::put((0..width(s, n)).map(|i| f(at(x, i), at(y, i), at(z, i))).collect())] }).remove(0) }
#[allow(clippy::many_single_char_names)]
pub fn map4<A: Elem + Copy, B: Elem + Copy, C: Elem + Copy, D: Elem + Copy, R: Elem>(a: Fld, b: Fld, c: Fld, d: Fld, f: impl Fn(A, B, C, D) -> R + Send + Sync + 'static) -> Fld { call(&[R::TY], vec![cast_to(a, A::TY), cast_to(b, B::TY), cast_to(c, C::TY), cast_to(d, D::TY)], move |s, n| { let (x, y, z, w) = (A::get(s[0]), B::get(s[1]), C::get(s[2]), D::get(s[3])); vec![R::put((0..width(s, n)).map(|i| f(at(x, i), at(y, i), at(z, i), at(w, i))).collect())] }).remove(0) }
/// Text and other values that are cloned.
pub fn texts<R: Elem>(args: Vec<Fld>, f: impl Fn(&[&Col], usize) -> R + Send + Sync + 'static) -> Fld { call(&[R::TY], args, move |s, n| vec![R::put((0..width(s, n)).map(|i| f(s, i)).collect())]).remove(0) }

pub enum Part<'a> { Mesh(&'a MeshV<'a>), Curves(&'a Curves), Points(&'a Mesh), Inst(&'a Inst, &'a (dyn Fn(usize) -> Option<(Vec3, Vec3)> + Sync)), /// Items of a list, or nothing at all.
    Plain, Voxels(&'a crate::grid::Voxels) }
/// Evaluates fields over the elements of one domain. Results are kept, so a shared expression is worked out once.
pub struct Eval<'a> { pub part: &'a Part<'a>, pub dom: Dom, pub n: usize, done: RefCell<HashMap<usize, Vec<Arc<Col>>>>, held: RefCell<Vec<Fld>>, owner: OnceCell<Vec<u32>> }
enum Leaf<'a> { Col(Arc<Col>), Vecs(&'a [Vec3]), Data(&'a AttrData), Index }
impl Leaf<'_> {
    fn block(&self, r: std::ops::Range<usize>, one: bool) -> Col { match self { Leaf::Index => Col::I(r.map(|i| i as i32).collect()), Leaf::Vecs(v) => Col::V(v[r].to_vec()), Leaf::Col(c) => if one || c.len() == 1 { (**c).clone() } else { c.range(r) }, Leaf::Data(d) => match d { AttrData::Float(v) => Col::F(v[r].to_vec()), AttrData::Int(v) => Col::I(v[r].to_vec()), AttrData::Bool(v) => Col::B(v[r].to_vec()), AttrData::Float3(v) => Col::V(v[r].to_vec()), AttrData::Float2(v) => Col::V(v[r].iter().map(|x| x.extend(0.0)).collect()), d => col_of(d).range(r) } } }
    fn simple(d: &AttrData) -> bool { matches!(d, AttrData::Float(_) | AttrData::Int(_) | AttrData::Bool(_) | AttrData::Float3(_) | AttrData::Float2(_)) }
}
fn addr<T>(a: &Arc<T>) -> usize { Arc::as_ptr(a) as *const u8 as usize }

impl<'a> Eval<'a> {
    pub fn new(part: &'a Part<'a>, dom: Dom) -> Self { let n = match part { Part::Mesh(m) => m.len(dom), Part::Curves(c) => dom.curve().map_or(0, |d| c.count(d)), Part::Points(m) => if dom == Dom::Point { m.verts_len() } else { 0 }, Part::Inst(i, _) => if dom == Dom::Instance { i.len() } else { 0 }, Part::Voxels(v) => v.len(), Part::Plain => 1 }; Self { part, dom, n, done: Default::default(), held: Default::default(), owner: Default::default() } }
    pub fn plain(part: &'a Part<'a>, n: usize) -> Self { Self { part, dom: Dom::Point, n, done: Default::default(), held: Default::default(), owner: Default::default() } }
    /// The same geometry seen from another domain.
    pub fn on(&self, dom: Dom) -> Eval<'a> { Eval::new(self.part, dom) }
    pub fn mesh(&self) -> Option<&'a MeshV<'a>> { if let Part::Mesh(m) = self.part { Some(m) } else { None } }
    pub fn curves(&self) -> Option<&'a Curves> { if let Part::Curves(c) = self.part { Some(c) } else { None } }
    /// The curve each point is on.
    pub fn owner(&self) -> &[u32] { self.owner.get_or_init(|| self.curves().map(|c| c.owner()).unwrap_or_default()) }
    pub fn adapt(&self, c: &Col, from: Dom, to: Dom) -> Col { match self.part { Part::Mesh(m) => m.adapt(c, from, to), Part::Curves(k) => k.adapt(c, from, to), _ => if from == to { c.clone() } else { Col::zeros(c.ty(), 1) } } }
    /// Values stored in the geometry, on this domain. None: no such attribute.
    pub fn stored(&self, name: &str) -> Option<Col> { let (d, c) = self.stored_raw(name)?; Some(if d == self.dom { c } else { self.adapt(&c, d, self.dom) }) }
    pub fn stored_raw(&self, name: &str) -> Option<(Dom, Col)> {
        let mesh = |m: &Mesh| -> Option<(Dom, Col)> { if name == "position" { return Some((Dom::Point, Col::V(m.positions.clone()))); } if let Some((d, c)) = get_attr(&m.attributes, name) { return Some((dom_of(d, false), c)); }
            let g = m.vertex_groups.iter().position(|g| g == name)? as u16; Some((Dom::Point, Col::F(if m.weights.is_empty() { vec![0.0; m.verts_len()] } else { m.weights.iter().map(|w| w.iter().find(|w| w.0 == g).map_or(0.0, |w| w.1)).collect() }))) };
        match self.part {
            Part::Mesh(m) => mesh(m.m), Part::Points(m) => mesh(m), Part::Curves(c) => if name == "position" { Some((Dom::Point, Col::V(c.positions.clone()))) } else { get_attr(&c.attributes, name).map(|(d, c)| (dom_of(d, true), c)) },
            Part::Inst(i, _) => match name { "position" => Some((Dom::Instance, Col::V(i.mats.iter().map(|m| m.w_axis.truncate()).collect()))), "instance_transform" => Some((Dom::Instance, Col::M(i.mats.clone()))), _ => get_attr(&i.attributes, name).map(|(_, c)| (Dom::Instance, c)) }, Part::Voxels(v) => (name == "position").then(|| (Dom::Point, Col::V(v.positions()))), Part::Plain => None,
        }
    }
    fn leaf(&self, name: &str, ty: Ty) -> Leaf<'a> {
        // Straight from the geometry where nothing has to change.
        let direct = |a: &'a Attrs, d: Option<Domain>| -> Option<Leaf<'a>> { let x = a.get(name)?; if Some(x.domain) != d || !Leaf::simple(&x.data) || x.data.len() != self.n { return None; } let t = match &x.data { AttrData::Float(_) => Ty::F, AttrData::Int(_) => Ty::I, AttrData::Bool(_) => Ty::B, _ => Ty::V }; (t == ty).then_some(Leaf::Data(&x.data)) };
        let hit = match self.part { Part::Mesh(m) if name == "position" && self.dom == Dom::Point => Some(Leaf::Vecs(&m.m.positions)), Part::Points(m) if name == "position" => Some(Leaf::Vecs(&m.positions)), Part::Curves(c) if name == "position" && self.dom == Dom::Point => Some(Leaf::Vecs(&c.positions)), Part::Mesh(m) => direct(&m.m.attributes, self.dom.mesh()), Part::Points(m) => direct(&m.attributes, Some(Domain::Point)), Part::Curves(c) => direct(&c.attributes, self.dom.curve()), _ => None };
        hit.unwrap_or_else(|| Leaf::Col(Arc::new(self.stored(name).map(|c| cast(&c, ty)).unwrap_or_else(|| Col::zeros(ty, 1)))))
    }
    /// A field's values: `n` of them, or one that counts for all.
    pub fn get(&self, f: &Fld) -> Result<Arc<Col>> { Ok(self.many(&[f])?.remove(0)) }
    /// As a slice's owner, one value an element.
    pub fn full(&self, f: &Fld) -> Result<Col> { let c = self.get(f)?; Ok(Arc::unwrap_or_clone(c).full(self.n)) }
    pub fn floats(&self, f: &Fld) -> Result<Vec<f32>> { Ok(match self.full(f)? { Col::F(v) => v, c => f32::get(&cast(&c, Ty::F)).to_vec() }) }
    pub fn ints(&self, f: &Fld) -> Result<Vec<i32>> { Ok(match self.full(f)? { Col::I(v) => v, c => i32::get(&cast(&c, Ty::I)).to_vec() }) }
    pub fn bools(&self, f: &Fld) -> Result<Vec<bool>> { Ok(match self.full(f)? { Col::B(v) => v, c => bool::get(&cast(&c, Ty::B)).to_vec() }) }
    pub fn vecs(&self, f: &Fld) -> Result<Vec<Vec3>> { Ok(match self.full(f)? { Col::V(v) => v, c => Vec3::get(&cast(&c, Ty::V)).to_vec() }) }
    pub fn quats(&self, f: &Fld) -> Result<Vec<Quat>> { Ok(match self.full(f)? { Col::Q(v) => v, c => Quat::get(&cast(&c, Ty::Q)).to_vec() }) }
    pub fn mats(&self, f: &Fld) -> Result<Vec<Mat4>> { Ok(match self.full(f)? { Col::M(v) => v, c => Mat4::get(&cast(&c, Ty::M)).to_vec() }) }
    /// The selected elements' numbers.
    pub fn picked(&self, f: &Fld) -> Result<Vec<u32>> { let c = self.get(f)?; Ok(match &*c { Col::B(v) if v.len() == 1 && self.n != 1 => if v[0] { (0..self.n as u32).into_par_iter().with_min_len(1 << 14).collect() } else { vec![] }, Col::B(v) => v.iter().enumerate().filter(|x| *x.1).map(|x| x.0 as u32).collect(), _ => vec![] }) }
    pub fn all(&self, f: &Fld) -> bool { matches!(&f.op, Op::Const(Col::B(v)) if v == &[true]) }

    pub fn many(&self, fs: &[&Fld]) -> Result<Vec<Arc<Col>>> {
        // Calls in the order they can run, and what each needs.
        struct Step<'x> { call: &'x Arc<Call>, args: Vec<(usize, usize)> }
        let mut steps: Vec<Step> = vec![]; let mut leaves: Vec<Leaf<'a>> = vec![]; let mut place: HashMap<usize, (usize, usize)> = HashMap::new(); const LEAF: usize = usize::MAX;
        // Without recursion, since chains may be long.
        let mut stack: Vec<(&Fld, bool)> = fs.iter().rev().map(|f| (*f, false)).collect();
        while let Some((f, ready)) = stack.pop() {
            let key = addr(f); if place.contains_key(&key) { continue; }
            match &f.op {
                Op::Const(c) => { leaves.push(Leaf::Col(Arc::new(c.clone()))); place.insert(key, (LEAF, leaves.len() - 1)); }
                Op::Index => { leaves.push(match self.part { Part::Voxels(_) | Part::Plain if self.n == 1 => Leaf::Col(Arc::new(Col::I(vec![0]))), _ => Leaf::Index }); place.insert(key, (LEAF, leaves.len() - 1)); }
                Op::Attr(n) => { if let Some(c) = self.done.borrow().get(&key) { leaves.push(Leaf::Col(c[0].clone())); } else { let l = self.leaf(n, f.ty); if let Leaf::Col(c) = &l { self.keep(f, key, vec![c.clone()]); } leaves.push(l); } place.insert(key, (LEAF, leaves.len() - 1)); }
                Op::Whole(w, o) => { leaves.push(Leaf::Col(self.whole(f, w)?[*o].clone())); place.insert(key, (LEAF, leaves.len() - 1)); }
                Op::Out(c, o) => {
                    let ck = addr(c) ^ 1; if let Some(p) = place.get(&ck).copied() { place.insert(key, (p.0, *o)); continue; } if let Some(d) = self.done.borrow().get(&key) { leaves.push(Leaf::Col(d[0].clone())); place.insert(key, (LEAF, leaves.len() - 1)); continue; }
                    if ready { let args = c.args.iter().map(|a| place[&addr(a)]).collect(); steps.push(Step { call: c, args }); place.insert(ck, (steps.len() - 1, 0)); place.insert(key, (steps.len() - 1, *o)); } else { stack.push((f, true)); stack.extend(c.args.iter().map(|a| (a, false))); }
                }
            }
        }
        let want: Vec<(usize, usize)> = fs.iter().map(|f| place[&addr(f)]).collect(); let out: Vec<Arc<Col>> = if steps.is_empty() { want.iter().map(|w| match &leaves[w.1] { Leaf::Col(c) => c.clone(), l => Arc::new(self.whole_leaf(l)) }).collect() } else {
            let mut last = vec![0usize; steps.len()]; for (i, s) in steps.iter().enumerate() { for a in &s.args { if a.0 != LEAF { last[a.0] = i; } } } for w in &want { if w.0 != LEAF { last[w.0] = usize::MAX; } }
            let used: Vec<bool> = { let mut u = vec![false; leaves.len()]; for a in steps.iter().flat_map(|s| &s.args).chain(&want) { if a.0 == LEAF { u[a.1] = true; } } u };
            let count = self.n; let run = |r: std::ops::Range<usize>| -> Vec<Col> {
                let n = r.len(); let cols: Vec<Option<Col>> = leaves.iter().zip(&used).map(|(l, u)| u.then(|| l.block(r.clone(), false))).collect(); let mut regs: Vec<Vec<Col>> = Vec::with_capacity(steps.len()); let none = Col::B(vec![]);
                for (i, s) in steps.iter().enumerate() { let args: SmallVec<[&Col; 6]> = s.args.iter().map(|a| if a.0 == LEAF { cols[a.1].as_ref().unwrap_or(&none) } else { &regs[a.0][a.1] }).collect(); let o = (s.call.f)(&args, n); drop(args); regs.push(o); for a in &s.args { if a.0 != LEAF && last[a.0] == i { regs[a.0] = vec![]; } } }
                want.iter().map(|w| if w.0 == LEAF { cols[w.1].clone().unwrap_or(Col::B(vec![])) } else { regs[w.0][w.1].clone() }).collect()
            };
            if self.n <= BLOCK { run(0..self.n).into_iter().map(Arc::new).collect() } else {
                let parts: Vec<Vec<Col>> = (0..self.n.div_ceil(BLOCK)).into_par_iter().map(|b| run(b * BLOCK..((b + 1) * BLOCK).min(count))).collect(); let w = want.len(); let mut by: Vec<Vec<Col>> = (0..w).map(|_| Vec::with_capacity(parts.len())).collect(); for p in parts { for (k, c) in p.into_iter().enumerate() { by[k].push(c); } }
                by.into_iter().map(|b| Arc::new(join(b, self.n))).collect()
            }
        };
        for (f, c) in fs.iter().zip(&out) { if matches!(f.op, Op::Out(..)) { self.keep(f, addr(f), vec![c.clone()]); } } Ok(out)
    }
    fn whole_leaf(&self, l: &Leaf) -> Col { match l { Leaf::Col(c) => (**c).clone(), l => l.block(0..self.n, false) } }
    fn keep(&self, f: &Fld, key: usize, c: Vec<Arc<Col>>) { self.held.borrow_mut().push(f.clone()); self.done.borrow_mut().insert(key, c); }
    fn whole(&self, f: &Fld, w: &Arc<Whole>) -> Result<Vec<Arc<Col>>> { let key = addr(w); if let Some(c) = self.done.borrow().get(&key) { return Ok(c.clone()); } let c: Vec<Arc<Col>> = (w.f)(self)?.into_iter().zip(&w.outs).map(|(c, t)| Arc::new(if c.ty() == *t { c } else { cast(&c, *t) })).collect(); self.keep(f, key, c.clone()); Ok(c) }
}
/// Blocks behind one another; blocks of one value each may stand for their whole block.
fn join(b: Vec<Col>, n: usize) -> Col {
    if b.iter().all(|c| c.len() == 1) { return b.into_iter().next().unwrap_or(Col::B(vec![false])); }
    fn cat<T: Elem>(b: &[Col], n: usize) -> Vec<T> { let mut v = Vec::with_capacity(n); for c in b { v.extend_from_slice(T::get(c)); } v }
    fn fast<T: Elem + Copy>(b: &[Col], n: usize) -> Vec<T> {
        let mut v: Vec<T> = Vec::with_capacity(n); let spare = &mut v.spare_capacity_mut()[..n]; spare.par_chunks_mut(BLOCK).zip(b).for_each(|(s, c)| for (s, x) in s.iter_mut().zip(T::get(c)) { s.write(*x); });
        // SAFETY: the blocks cover all n elements: each is BLOCK long but the last, as `chunks_mut` cuts them, and each has been written in full.
        if b.iter().map(|c| c.len()).sum::<usize>() == n { unsafe { v.set_len(n) } } v
    }
    match &b[0] { Col::F(_) => Col::F(fast(&b, n)), Col::I(_) => Col::I(fast(&b, n)), Col::B(_) => Col::B(fast(&b, n)), Col::V(_) => Col::V(fast(&b, n)), Col::C(_) => Col::C(fast(&b, n)), Col::Q(_) => Col::Q(fast(&b, n)), Col::M(_) => Col::M(fast(&b, n)), Col::S(_) => Col::S(cat(&b, n)), Col::I3(_) => Col::I3(fast(&b, n)) }
}
