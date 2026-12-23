//! Straight-line code in SSA form: built with constants folded and common subexpressions shared, then laid out in registers.
use crate::{generated::{self, Fn, DEFS}};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Things only the host or the hit can answer. Offsets (bits of f32) shift the point for bump mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Ask { /// [ox, oy]
    Position, Normal, Ng, Incoming, Dpdu, Dpdv, Dpdx, Dpdy, RayLength, Flags,
    /// [ox, oy] -> u, v (barycentric)
    Uv, RayDepth, DiffuseDepth, GlossyDepth, TransparentDepth, TransmissionDepth,
    /// [index, ox, oy]
    Attribute, /// [index, uv register]
    Texture,
    /// Rows of a matrix, 12 wide.
    ToWorld, ToObject, /// colour and alpha, index, random
    ObjectProps, /// [index]
    OtherToObject,
    ToCamera, CameraToWorld, /// rows 0, 1, 3
    ToWindow,
    /// [normal, distance registers, samples, inside, only_local]
    Ao, /// [radius register, samples]
    Bevel, /// [size register, pixels, ox, oy]
    Wireframe,
    /// [from, direction, longest, only_local, ox, oy] -> hit or not, whether it is the same object, distance, normal
    Raycast,
    /// [value register]: sets `Closures::normal`.
    SetNormal }
impl Ask {
    /// Parts of the result: field name in WGSL and width.
    pub fn ret(self) -> &'static [(&'static str, usize)] {
        use Ask::*;
        match self {
            Position | Normal | Ng | Incoming | Dpdu | Dpdv | Dpdx | Dpdy | Bevel => &[("", 3)], RayLength | Flags | RayDepth | DiffuseDepth | GlossyDepth | TransparentDepth | TransmissionDepth | Ao | Wireframe => &[("", 1)],
            Raycast => &[("hit", 1), ("own", 1), ("distance", 1), ("normal", 3)], Uv => &[("", 2)], Attribute | Texture => &[("", 4)], ToWorld | ToObject | OtherToObject | ToCamera | CameraToWorld | ToWindow => &[("a", 4), ("b", 4), ("c", 4)], ObjectProps => &[("a", 4), ("b", 1), ("c", 1)], SetNormal => &[],
        }
    }
    /// Which arguments are registers, by their width (0: an immediate).
    pub fn args(self) -> &'static [usize] { use Ask::*; match self { Position | Uv => &[0, 0], Attribute => &[0, 0, 0], Texture => &[0, 2], OtherToObject => &[0], Ao => &[3, 1, 0, 0, 0], Bevel => &[1, 0], Wireframe => &[1, 0, 0, 0], Raycast => &[3, 3, 1, 0, 0, 0], SetNormal => &[3], _ => &[] } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Code { Fn(Fn), Ask(Ask) }
impl Code {
    pub fn width(self) -> usize { match self { Code::Fn(f) => DEFS[f as usize].ret.iter().map(|r| r.1.width()).sum(), Code::Ask(a) => a.ret().iter().map(|r| r.1).sum() } }
    /// Register width of argument i, 0 for immediates.
    pub fn arg(self, i: usize) -> usize { match self { Code::Fn(f) => DEFS[f as usize].args[i].width(), Code::Ask(a) => a.args()[i] } }
    pub fn effect(self) -> bool { self.width() == 0 }
}

/// A value: `w` numbers from place `off` of what instruction `id` gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Val { pub id: u32, pub off: u8, pub w: u8 }
impl Val { pub fn part(self, off: usize, w: usize) -> Val { debug_assert!(off + w <= self.w as usize); Val { id: self.id, off: self.off + off as u8, w: w as u8 } } pub fn x(self) -> Val { self.part(0, 1) } pub fn y(self) -> Val { self.part(1, 1) } pub fn z(self) -> Val { self.part(2, 1) } }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arg { V(Val), I(u32) }
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Inst { Const(Vec<u32>), Do(Code, Vec<Arg>) }

#[derive(Default)]
pub struct Builder { insts: Vec<Inst>, seen: HashMap<Inst, u32>, pub effects: Vec<u32>, pub data: Vec<f32> }

/// One instruction: `args[at..]` holds registers and immediates in the order of the function's arguments.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op { pub code: Code, pub at: u32, pub to: u32 }
/// What `Builder::finish` makes: constants take registers 0..consts.len().
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Block { pub ops: Vec<Op>, pub args: Vec<u32>, pub consts: Vec<f32>, pub registers: u32 }

impl Builder {
    fn push(&mut self, i: Inst) -> u32 { if let Some(&k) = self.seen.get(&i) { return k; } let k = self.insts.len() as u32; self.insts.push(i.clone()); self.seen.insert(i, k); k }
    pub fn constant(&mut self, v: &[f32]) -> Val {
        // -0 and 0 stay apart; NaN is not allowed in, so equal bits mean equal values.
        let id = self.push(Inst::Const(v.iter().map(|x| if x.is_nan() { 0 } else { x.to_bits() }).collect())); Val { id, off: 0, w: v.len() as u8 }
    }
    pub fn f(&mut self, x: f32) -> Val { self.constant(&[x]) }
    pub fn v(&mut self, x: [f32; 3]) -> Val { self.constant(&x) }
    pub fn known(&self, v: Val) -> Option<Vec<f32>> { match &self.insts[v.id as usize] { Inst::Const(c) => Some(c[v.off as usize..(v.off + v.w) as usize].iter().map(|b| f32::from_bits(*b)).collect()), _ => None } }
    pub fn known1(&self, v: Val) -> Option<f32> { self.known(v).map(|k| k[0]) }
    fn is(&self, a: &Arg, x: f32) -> bool { matches!(a, Arg::V(v) if self.known(*v).is_some_and(|k| k.iter().all(|y| *y == x))) }

    pub fn call(&mut self, f: Fn, args: &[Arg]) -> Val {
        let d = &DEFS[f as usize]; assert_eq!(d.args.len(), args.len(), "{}", d.name);
        for (t, a) in d.args.iter().zip(args) { match a { Arg::V(v) => assert_eq!(t.width(), v.w as usize, "{}", d.name), Arg::I(_) => assert_eq!(t.width(), 0, "{}", d.name) } }
        let w = Code::Fn(f).width();
        if w == 0 { self.insts.push(Inst::Do(Code::Fn(f), args.to_vec())); let id = self.insts.len() as u32 - 1; self.effects.push(id); return Val { id, off: 0, w: 0 }; }
        let same = |i: usize| match args[i] { Arg::V(v) => Some(v), _ => None };
        // Exact identities only (x + 0 differs from x for x = -0 alone, which nothing downstream can tell).
        let short = match f {
            Fn::Add | Fn::Vadd if self.is(&args[1], 0.0) => same(0), Fn::Add | Fn::Vadd if self.is(&args[0], 0.0) => same(1), Fn::Sub | Fn::Vsub if self.is(&args[1], 0.0) => same(0),
            Fn::Mul | Fn::Vmul | Fn::Vscale | Fn::Div if self.is(&args[1], 1.0) => same(0), Fn::Mul | Fn::Vmul if self.is(&args[0], 1.0) => same(1),
            Fn::Vmix | Fn::Mix if self.is(&args[0], 0.0) => same(1), Fn::Vmix | Fn::Mix if self.is(&args[0], 1.0) => same(2), Fn::Blend if self.is(&args[0], 0.0) && matches!(args[3], Arg::I(m) if m < 9) => same(1), _ => None,
        };
        if let Some(v) = short { return v; }
        if args.iter().all(|a| match a { Arg::V(v) => matches!(self.insts[v.id as usize], Inst::Const(_)), _ => true }) {
            let mut regs: Vec<[f32; 1]> = vec![]; let mut a = vec![];
            for x in args { match x { Arg::V(v) => { a.push(regs.len() as u32); regs.extend(self.known(*v).unwrap_or_default().iter().map(|x| [*x])); } Arg::I(i) => a.push(*i) } }
            let to = regs.len(); regs.resize(to + w, [0.0]); generated::run::<1>(f, &a, to as u32, &mut regs, 1, &self.data, &[], &mut []);
            if regs[to..].iter().all(|r| r[0].is_finite()) { return self.constant(&regs[to..].iter().map(|r| r[0]).collect::<Vec<_>>()); }
        }
        Val { id: self.push(Inst::Do(Code::Fn(f), args.to_vec())), off: 0, w: w as u8 }
    }
    pub fn ask(&mut self, a: Ask, args: &[Arg]) -> Val {
        assert_eq!(a.args().len(), args.len(), "{a:?}"); let c = Code::Ask(a); let w = c.width() as u8;
        if w == 0 { self.insts.push(Inst::Do(c, args.to_vec())); let id = self.insts.len() as u32 - 1; self.effects.push(id); return Val { id, off: 0, w }; }
        Val { id: self.push(Inst::Do(c, args.to_vec())), off: 0, w }
    }

    /// Drops what no effect needs and gives every value registers, reusing them after the last use.
    pub fn finish(&self) -> Block {
        let n = self.insts.len(); let mut live = vec![false; n]; let mut last = vec![0usize; n];
        for &e in &self.effects { live[e as usize] = true; }
        for i in (0..n).rev() { if live[i] && let Inst::Do(_, a) = &self.insts[i] { for x in a { if let Arg::V(v) = x { live[v.id as usize] = true; } } } }
        for (i, inst) in self.insts.iter().enumerate() { if live[i] && let Inst::Do(_, a) = inst { for x in a { if let Arg::V(v) = x { last[v.id as usize] = i; } } } }
        let mut b = Block::default(); let mut at = vec![0u32; n];
        for (i, inst) in self.insts.iter().enumerate() { if live[i] && let Inst::Const(c) = inst { at[i] = b.consts.len() as u32; b.consts.extend(c.iter().map(|x| f32::from_bits(*x))); } }
        let base = b.consts.len(); let mut busy: Vec<bool> = vec![]; let mut ends: Vec<Vec<usize>> = vec![vec![]; n];
        for i in 0..n { if live[i] && matches!(self.insts[i], Inst::Do(..)) { ends[last[i].max(i)].push(i); } }
        for i in 0..n {
            if !live[i] { continue; } let Inst::Do(code, args) = &self.insts[i] else { continue }; let w = code.width();
            let r = (0..=busy.len()).find(|&r| (r..r + w).all(|k| !busy.get(k).copied().unwrap_or(false))).unwrap_or(busy.len()); if busy.len() < r + w { busy.resize(r + w, false); }
            busy[r..r + w].fill(true); at[i] = (base + r) as u32;
            b.ops.push(Op { code: *code, at: b.args.len() as u32, to: at[i] }); b.args.extend(args.iter().map(|a| match a { Arg::V(v) => at[v.id as usize] + v.off as u32, Arg::I(k) => *k }));
            for &e in &ends[i] { let Inst::Do(c, _) = &self.insts[e] else { continue }; let s = at[e] as usize - base; busy[s..s + c.width()].fill(false); }
        }
        b.registers = (base + busy.len()) as u32; b
    }
}
