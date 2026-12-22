//! Translates the WGSL library to Rust from naga's typed form, so both renderers run one definition.
//! Functions named `n_*` (values) and `c_*` (closures) also get an entry in the interpreter's dispatch.
use naga::{valid::*, *};
use std::fmt::Write;

/// What the library calls but the host shader defines; bodies only satisfy validation.
pub const HOST: &str = "
fn xen_ramp(i: u32) -> f32 { return f32(i); }
fn xen_data(i: u32) -> f32 { return f32(i); }
fn xen_attribute(hit: ptr<function, Hit>, i: u32, offset: vec2<f32>) -> vec4<f32> { return vec4<f32>(offset, f32(i), (*hit).u); }
fn xen_texture(i: u32, uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, f32(i), 1.0); }
fn xen_object(hit: ptr<function, Hit>) -> ObjectInfo { var o: ObjectInfo; return o; }
fn xen_other_object(i: u32) -> ObjectInfo { var o: ObjectInfo; return o; }
fn xen_camera() -> CameraInfo { var o: CameraInfo; return o; }
fn xen_ao(hit: ptr<function, Hit>, normal: vec3<f32>, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32 { return distance; }
fn xen_bevel(hit: ptr<function, Hit>, radius: f32, samples: u32) -> vec3<f32> { return (*hit).normal; }
fn xen_wireframe(hit: ptr<function, Hit>, size: f32, pixels: bool, offset: vec2<f32>) -> bool { return pixels; }
";

pub fn validate(src: &str) -> Result<(Module, ModuleInfo), String> {
    let m = front::wgsl::parse_str(src).map_err(|e| e.emit_to_string(src))?;
    let i = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&m).map_err(|e| e.emit_to_string(src))?;
    Ok((m, i))
}

struct Tr<'a> { m: &'a Module, info: &'a ModuleInfo }
struct Fun<'a> { t: &'a Tr<'a>, f: &'a Function, fi: &'a FunctionInfo, uses: Vec<u32>, done: Vec<bool>, out: String, loops: Vec<u32>, nloop: u32, in_switch: Vec<bool>, ctx: bool, needs: &'a [bool], muts: &'a [Vec<bool>] }

fn vecn(s: VectorSize) -> usize { s as usize }
fn lit(l: &Literal) -> String {
    match l {
        Literal::F32(x) if x.is_infinite() => if *x > 0.0 { "f32::INFINITY".into() } else { "f32::NEG_INFINITY".into() },
        Literal::F32(x) => { let s = format!("{x:?}"); if *x < 0.0 || s.starts_with('-') { format!("({s}f32)") } else { format!("{s}f32") } }
        Literal::U32(x) => format!("{x}u32"), Literal::I32(x) => if *x < 0 { format!("({x}i32)") } else { format!("{x}i32") }, Literal::Bool(b) => b.to_string(),
        l => panic!("literal {l:?} left in the library"),
    }
}
impl<'a> Tr<'a> {
    fn ty(&self, i: &TypeInner) -> String {
        match *i {
            TypeInner::Scalar(s) => scalar(s).into(),
            TypeInner::Vector { size, scalar: s } => format!("{}Vec{}", match s.kind { ScalarKind::Float => "", ScalarKind::Uint => "U", ScalarKind::Sint => "I", ScalarKind::Bool => "B", _ => panic!() }, vecn(size)),
            TypeInner::Matrix { columns, rows, .. } if columns == rows => format!("Mat{}", vecn(columns)),
            TypeInner::Array { base, size: ArraySize::Constant(n), .. } => format!("[{}; {n}]", self.name(base)),
            TypeInner::Pointer { base, .. } => format!("&mut {}", self.name(base)),
            ref t => panic!("type {t:?} not handled"),
        }
    }
    fn name(&self, h: Handle<Type>) -> String { let t = &self.m.types[h]; match (&t.inner, &t.name) { (TypeInner::Struct { .. }, Some(n)) => n.clone(), (i, _) => self.ty(i) } }
    fn zero(&self, h: Handle<Type>) -> String {
        match &self.m.types[h].inner {
            TypeInner::Scalar(s) => match s.kind { ScalarKind::Float => "0.0f32", ScalarKind::Bool => "false", ScalarKind::Uint => "0u32", _ => "0i32" }.into(),
            TypeInner::Vector { scalar: Scalar { kind: ScalarKind::Bool, .. }, .. } => format!("{}::FALSE", self.name(h)),
            TypeInner::Vector { .. } | TypeInner::Matrix { .. } => format!("{}::ZERO", self.name(h)),
            TypeInner::Array { base, size: ArraySize::Constant(n), .. } => format!("[{}; {n}]", self.zero(*base)),
            _ => format!("{}::default()", self.name(h)),
        }
    }
    fn global(&self, e: Handle<Expression>) -> String {
        match &self.m.global_expressions[e] {
            Expression::Literal(l) => lit(l),
            Expression::Constant(c) => self.m.constants[*c].name.clone().unwrap(),
            Expression::ZeroValue(t) => self.zero(*t),
            Expression::Splat { size, value } => format!("Vec{}::splat({})", vecn(*size), self.global(*value)),
            Expression::Compose { ty, components } => { let a: Vec<_> = components.iter().map(|c| self.global(*c)).collect(); self.compose(*ty, &a, None) }
            x => panic!("global expression {x:?}"),
        }
    }
    fn compose(&self, ty: Handle<Type>, a: &[String], kinds: Option<Vec<usize>>) -> String {
        match &self.m.types[ty].inner {
            TypeInner::Vector { size, .. } => {
                let k = kinds.unwrap_or_else(|| vec![1; a.len()]); let n = self.name(ty);
                if k.iter().all(|x| *x == 1) { return format!("{n}::new({})", a.join(", ")); }
                let mut parts = vec![];
                for (s, k) in a.iter().zip(&k) { if *k == 1 { parts.push(s.clone()) } else { for c in &["x", "y", "z", "w"][..*k] { parts.push(format!("({s}).{c}")) } } }
                assert_eq!(parts.len(), vecn(*size)); format!("{n}::new({})", parts.join(", "))
            }
            TypeInner::Matrix { .. } => format!("{}::from_cols({})", self.name(ty), a.join(", ")),
            TypeInner::Array { .. } => format!("[{}]", a.join(", ")),
            TypeInner::Struct { members, .. } => format!("{} {{ {} }}", self.name(ty), members.iter().zip(a).map(|(m, v)| format!("{}: {v}", m.name.as_ref().unwrap())).collect::<Vec<_>>().join(", ")),
            t => panic!("compose {t:?}"),
        }
    }
}
fn scalar(s: Scalar) -> &'static str { match s.kind { ScalarKind::Float => "f32", ScalarKind::Uint => "u32", ScalarKind::Sint => "i32", ScalarKind::Bool => "bool", _ => panic!("abstract scalar") } }

impl<'a> Fun<'a> {
    fn inner(&self, e: Handle<Expression>) -> &TypeInner { self.fi[e].ty.inner_with(&self.t.m.types) }
    fn is_ptr(&self, e: Handle<Expression>) -> bool { matches!(self.inner(e), TypeInner::Pointer { .. } | TypeInner::ValuePointer { .. }) }
    fn width(&self, e: Handle<Expression>) -> usize { if let TypeInner::Vector { size, .. } = self.inner(e) { vecn(*size) } else { 1 } }
    fn kind(&self, e: Handle<Expression>) -> ScalarKind { match self.inner(e) { TypeInner::Scalar(s) | TypeInner::Vector { scalar: s, .. } => s.kind, _ => ScalarKind::Float } }
    fn argname(&self, i: u32) -> String { format!("a_{}", self.f.arguments[i as usize].name.as_deref().unwrap_or("")) }
    fn varname(&self, h: Handle<LocalVariable>) -> String { format!("v{}_{}", h.index(), self.f.local_variables[h].name.as_deref().unwrap_or("")) }
    /// A value (never a pointer).
    fn e(&self, h: Handle<Expression>) -> String { if self.done[h.index()] { format!("e{}", h.index()) } else { self.raw(h) } }
    fn field(&self, base: &TypeInner, i: u32) -> String {
        match base {
            TypeInner::Vector { .. } => format!(".{}", ["x", "y", "z", "w"][i as usize]),
            TypeInner::Matrix { .. } => format!(".{}_axis", ["x", "y", "z", "w"][i as usize]),
            TypeInner::Struct { members, .. } => format!(".{}", members[i as usize].name.as_ref().unwrap()),
            TypeInner::Array { .. } => format!("[{i}]"),
            t => panic!("field of {t:?}"),
        }
    }
    fn pointee(&self, h: Handle<Expression>) -> &TypeInner { match self.inner(h) { TypeInner::Pointer { base, .. } => &self.t.m.types[*base].inner, t => panic!("not a pointer to a composite: {t:?}") } }
    fn place(&self, h: Handle<Expression>) -> String {
        match &self.f.expressions[h] {
            Expression::LocalVariable(v) => self.varname(*v),
            Expression::FunctionArgument(i) => format!("(*{})", self.argname(*i)),
            Expression::AccessIndex { base, index } => format!("{}{}", self.place(*base), self.field(self.pointee(*base), *index)),
            Expression::Access { base, index } => format!("{}[{} as usize]", self.place(*base), self.e(*index)),
            x => panic!("place {x:?}"),
        }
    }
    fn raw(&self, h: Handle<Expression>) -> String {
        match &self.f.expressions[h] {
            Expression::Literal(l) => lit(l),
            Expression::Constant(c) => self.t.m.constants[*c].name.clone().unwrap(),
            Expression::ZeroValue(t) => self.t.zero(*t),
            Expression::Compose { ty, components } => { let a: Vec<_> = components.iter().map(|c| self.e(*c)).collect(); self.t.compose(*ty, &a, Some(components.iter().map(|c| self.width(*c)).collect())) }
            Expression::Splat { value, .. } => format!("{}::splat({})", self.t.ty(self.inner(h)), self.e(*value)),
            Expression::Swizzle { size, vector, pattern } => { let v = self.e(*vector); format!("{}::new({})", self.t.ty(self.inner(h)), pattern[..vecn(*size)].iter().map(|p| format!("{v}.{}", ["x", "y", "z", "w"][*p as usize])).collect::<Vec<_>>().join(", ")) }
            Expression::FunctionArgument(i) => self.argname(*i),
            Expression::AccessIndex { base, index } => format!("{}{}", self.e(*base), self.field(self.inner(*base), *index)),
            Expression::Access { base, index } => format!("{}[{} as usize]", self.e(*base), self.e(*index)),
            Expression::Load { pointer } => self.place(*pointer),
            Expression::Unary { op, expr } => match op { UnaryOperator::Negate if self.kind(*expr) == ScalarKind::Sint && self.width(*expr) == 1 => format!("({}).wrapping_neg()", self.e(*expr)), UnaryOperator::Negate => format!("(-{})", self.e(*expr)), _ => format!("(!{})", self.e(*expr)) },
            Expression::Binary { op, left, right } => self.binary(*op, *left, *right),
            Expression::Select { condition, accept, reject } => if self.width(*condition) == 1 { format!("(if {} {{ {} }} else {{ {} }})", self.e(*condition), self.e(*accept), self.e(*reject)) } else { format!("rt::sel({}, {}, {})", self.e(*reject), self.e(*accept), self.e(*condition)) },
            Expression::Relational { fun, argument } => match fun { RelationalFunction::All => format!("({}).all()", self.e(*argument)), RelationalFunction::Any => format!("({}).any()", self.e(*argument)), f => panic!("{f:?}") },
            Expression::Math { fun, arg, arg1, arg2, .. } => {
                let mut a = vec![self.e(*arg)]; a.extend(arg1.iter().chain(arg2).map(|x| self.e(*x)));
                let n = match fun { MathFunction::Dot if self.width(*arg) > 1 => return format!("({}).dot({})", a[0], a[1]), MathFunction::Cross => return format!("({}).cross({})", a[0], a[1]), MathFunction::Transpose => return format!("({}).transpose()", a[0]), f => format!("{f:?}").to_lowercase() };
                format!("rt::{n}({})", a.join(", "))
            }
            Expression::As { expr, target } => {
                let v = self.e(*expr); let to = scalar(*target); let (from, w) = (self.kind(*expr), self.width(*expr));
                if from == target.kind { return v; }
                match (w, from, target.kind) {
                    (1, ScalarKind::Bool, ScalarKind::Float) => format!("(({v}) as u8 as f32)"), (1, _, ScalarKind::Bool) => format!("(({v}) as f32 != 0.0)"), (1, ..) => format!("(({v}) as {to})"),
                    _ => format!("rt::Cast::{to}s({v})"),
                }
            }
            Expression::Bitcast { expr, .. } => { let v = self.e(*expr); let to = match self.kind(h) { ScalarKind::Float => "f32", ScalarKind::Uint => "u32", ScalarKind::Sint => "i32", k => panic!("bitcast to {k:?}") }; format!("rt::Bits::{to}s({v})") }
            x => panic!("expression {x:?}"),
        }
    }
    fn binary(&self, op: BinaryOperator, l: Handle<Expression>, r: Handle<Expression>) -> String {
        use BinaryOperator as B; let (a, b) = (self.e(l), self.e(r));
        let int = matches!(self.kind(l), ScalarKind::Sint | ScalarKind::Uint); let vec = self.width(l) > 1; let mat = matches!(self.inner(l), TypeInner::Matrix { .. });
        if mat { assert_eq!(op, B::Multiply); return format!("({a} * {b})"); }
        if int && matches!(op, B::Add | B::Subtract | B::Multiply) {
            assert_eq!(self.width(l), self.width(r), "integer vector with scalar");
            return format!("({a}).wrapping_{}({b})", match op { B::Add => "add", B::Subtract => "sub", _ => "mul" });
        }
        if int && !vec && matches!(op, B::Divide | B::Modulo) { return format!("rt::{}({a}, {b})", if op == B::Divide { "idiv" } else { "imod" }); }
        if vec && matches!(op, B::Equal | B::NotEqual | B::Less | B::LessEqual | B::Greater | B::GreaterEqual) {
            return format!("rt::Cmp::{}({a}, {b})", match op { B::Equal => "eq", B::NotEqual => "ne", B::Less => "lt", B::LessEqual => "le", B::Greater => "gt", _ => "ge" });
        }
        let s = match op { B::Add => "+", B::Subtract => "-", B::Multiply => "*", B::Divide => "/", B::Modulo => "%", B::Equal => "==", B::NotEqual => "!=", B::Less => "<", B::LessEqual => "<=", B::Greater => ">", B::GreaterEqual => ">=", B::And => "&", B::ExclusiveOr => "^", B::InclusiveOr => "|", B::LogicalAnd => "&&", B::LogicalOr => "||", B::ShiftLeft => "<<", B::ShiftRight => ">>" };
        if s == "%" && !int && !vec { return format!("rt::fmod({a}, {b})"); }
        format!("({a} {s} {b})")
    }
    fn pad(&mut self) { let n = 1 + self.loops.len() * 2 + self.in_switch.len(); self.out.push_str(&" ".repeat(n)); }
    fn line(&mut self, s: String) { self.pad(); self.out.push_str(&s); self.out.push('\n'); }
    fn block(&mut self, b: &Block) {
        for s in b {
            match s {
                Statement::Emit(r) => for h in r.clone() {
                    if self.is_ptr(h) { continue; }
                    let n = self.uses[h.index()];
                    let load = matches!(self.f.expressions[h], Expression::Load { .. });
                    if n == 0 { continue; }
                    if load || n > 1 { let v = self.raw(h); self.line(format!("let e{} = {v};", h.index())); self.done[h.index()] = true; }
                },
                Statement::Block(b) => self.block(b),
                Statement::If { condition, accept, reject } => {
                    let c = self.e(*condition); self.line(format!("if {c} {{")); self.block(accept);
                    if !reject.is_empty() { self.line("} else {".into()); self.block(reject); } self.line("}".into());
                }
                Statement::Switch { selector, cases } => {
                    let s = self.e(*selector); self.nloop += 1; let id = self.nloop;
                    self.line(format!("'s{id}: {{ match {s} {{")); self.in_switch.push(true); self.loops.push(id | 1 << 31);
                    let mut pats: Vec<String> = vec![]; let mut dflt = false;
                    for c in cases {
                        match c.value { SwitchValue::I32(i) => pats.push(i.to_string()), SwitchValue::U32(i) => pats.push(i.to_string()), SwitchValue::Default => { dflt = true; pats.clear(); pats.push("_".into()) } }
                        if c.fall_through { assert!(c.body.is_empty()); continue; }
                        let p = std::mem::take(&mut pats).join(" | "); self.line(format!("{p} => {{")); self.block(&c.body); self.line("}".into());
                    }
                    assert!(dflt, "switch without default"); self.loops.pop(); self.in_switch.pop(); self.line("} }".into());
                }
                Statement::Loop { body, continuing, break_if } => {
                    self.nloop += 1; let id = self.nloop;
                    self.line(format!("'l{id}: loop {{ 'c{id}: {{")); self.loops.push(id); self.block(body); self.loops.pop(); self.line("}".into()); self.loops.push(id);
                    self.block(continuing); if let Some(b) = break_if { let b = self.e(*b); self.line(format!("if {b} {{ break 'l{id}; }}")); }
                    self.loops.pop(); self.line("}".into());
                }
                Statement::Break => { let l = *self.loops.last().unwrap(); if l >> 31 == 1 { self.line(format!("break 's{};", l & 0x7fff_ffff)) } else { self.line(format!("break 'l{l};")) } }
                Statement::Continue => { let l = *self.loops.iter().rev().find(|l| **l >> 31 == 0).unwrap(); self.line(format!("break 'c{l};")) }
                Statement::Return { value } => { let v = value.map(|v| self.e(v)).unwrap_or_default(); self.line(format!("return {v};")) }
                Statement::Store { pointer, value } => { let (p, v) = (self.place(*pointer), self.e(*value)); self.line(format!("{p} = {v};")) }
                Statement::Call { function, arguments, result } => {
                    let n = self.t.m.functions[*function].name.clone().unwrap();
                    let mut a: Vec<String> = if self.needs[function.index()] { assert!(self.ctx); vec!["ctx".into()] } else { vec![] };
                    let tmp: Vec<String> = arguments.iter().enumerate().map(|(k, x)| if self.is_ptr(*x) { let m = self.muts[function.index()][k]; match &self.f.expressions[*x] { Expression::FunctionArgument(i) if m => self.argname(*i), Expression::FunctionArgument(i) => format!("&*{}", self.argname(*i)), _ => format!("&{}{}", if m { "mut " } else { "" }, self.place(*x)) } } else { self.e(*x) }).collect(); a.extend(tmp);
                    let call = if n == "xen_ramp" { format!("rt::ramp(ctx, {})", a[0]) } else if n == "xen_data" { format!("crate::tables::data({})", a[0]) } else { format!("{n}({})", a.join(", ")) };
                    match result { Some(r) => { self.line(format!("let e{} = {call};", r.index())); self.done[r.index()] = true; } None => self.line(format!("{call};")) }
                }
                s => panic!("statement {s:?}"),
            }
        }
    }
}

fn count_uses(f: &Function) -> Vec<u32> {
    let mut u = vec![0u32; f.expressions.len()]; let mut hit = |h: Handle<Expression>| u[h.index()] += 1;
    for (_, e) in f.expressions.iter() {
        match e {
            Expression::Compose { components, .. } => components.iter().for_each(|c| hit(*c)),
            Expression::Access { base, index } => { hit(*base); hit(*index) }
            Expression::AccessIndex { base, .. } => hit(*base), Expression::Splat { value, .. } => hit(*value),
            // Named once per component in the output.
            Expression::Swizzle { vector, .. } => { hit(*vector); hit(*vector) }
            Expression::Load { pointer } => hit(*pointer), Expression::Unary { expr, .. } => hit(*expr), Expression::Binary { left, right, .. } => { hit(*left); hit(*right) }
            Expression::Select { condition, accept, reject } => { hit(*condition); hit(*accept); hit(*reject) }
            Expression::Relational { argument, .. } => hit(*argument), Expression::Math { arg, arg1, arg2, .. } => { hit(*arg); arg1.iter().chain(arg2).for_each(|x| hit(*x)) }
            Expression::As { expr, .. } | Expression::Bitcast { expr, .. } => hit(*expr), _ => {}
        }
        // Vectors composed into wider ones are named once per component too.
        if let Expression::Compose { components, .. } = e { components.iter().for_each(|c| if !matches!(f.expressions[*c], Expression::Literal(_)) { hit(*c) }) }
    }
    fn walk(b: &Block, hit: &mut impl FnMut(Handle<Expression>)) {
        for s in b { match s {
            Statement::Block(b) => walk(b, hit), Statement::If { condition, accept, reject } => { hit(*condition); walk(accept, hit); walk(reject, hit) }
            Statement::Switch { selector, cases } => { hit(*selector); cases.iter().for_each(|c| walk(&c.body, hit)) }
            Statement::Loop { body, continuing, break_if } => { walk(body, hit); walk(continuing, hit); break_if.iter().for_each(|b| hit(*b)) }
            Statement::Return { value: Some(v) } => hit(*v), Statement::Store { pointer, value } => { hit(*pointer); hit(*value) }
            Statement::Call { arguments, .. } => arguments.iter().for_each(|a| hit(*a)), _ => {}
        } }
    }
    walk(&f.body, &mut hit); u
}
fn calls(b: &Block, out: &mut Vec<usize>) {
    for s in b { match s { Statement::Block(b) => calls(b, out), Statement::If { accept, reject, .. } => { calls(accept, out); calls(reject, out) } Statement::Switch { cases, .. } => cases.iter().for_each(|c| calls(&c.body, out)), Statement::Loop { body, continuing, .. } => { calls(body, out); calls(continuing, out) } Statement::Call { function, .. } => out.push(function.index()), _ => {} } }
}

/// Which pointer arguments a function writes through, itself or by passing them on.
fn mutated(m: &Module) -> Vec<Vec<bool>> {
    let mut all: Vec<Vec<bool>> = vec![];
    fn root(f: &Function, mut e: Handle<Expression>) -> Option<u32> { loop { match &f.expressions[e] { Expression::FunctionArgument(i) => return Some(*i), Expression::Access { base, .. } | Expression::AccessIndex { base, .. } => e = *base, _ => return None } } }
    fn walk(f: &Function, b: &Block, all: &[Vec<bool>], out: &mut Vec<bool>) {
        for s in b { match s {
            Statement::Store { pointer, .. } => if let Some(i) = root(f, *pointer) { out[i as usize] = true },
            Statement::Call { function, arguments, .. } => for (k, a) in arguments.iter().enumerate() { if all[function.index()][k] && let Some(i) = root(f, *a) { out[i as usize] = true } },
            Statement::Block(b) => walk(f, b, all, out), Statement::If { accept, reject, .. } => { walk(f, accept, all, out); walk(f, reject, all, out) }
            Statement::Switch { cases, .. } => cases.iter().for_each(|c| walk(f, &c.body, all, out)), Statement::Loop { body, continuing, .. } => { walk(f, body, all, out); walk(f, continuing, all, out) }
            _ => {}
        } }
    }
    for (_, f) in m.functions.iter() { let mut o = vec![false; f.arguments.len()]; walk(f, &f.body, &all, &mut o); all.push(o); }
    all
}

/// `lib` is the whole library without the host functions; `overrides` are functions written by hand in rt.rs.
pub fn translate(lib: &str, overrides: &[&str]) -> Result<String, String> {
    let src = format!("{lib}{HOST}"); let (m, info) = validate(&src)?; let t = Tr { m: &m, info: &info };
    let host = |n: &str| HOST.contains(&format!("fn {n}(")) || n == "xen_ramp";
    let muts = mutated(&m);
    let mut needs = vec![false; m.functions.len()];
    for (h, f) in m.functions.iter() { let mut c = vec![]; calls(&f.body, &mut c); needs[h.index()] = !host(f.name.as_ref().unwrap()) && c.iter().any(|&i| needs[i] || m.functions.iter().nth(i).unwrap().1.name.as_deref() == Some("xen_ramp")); }
    let mut o = String::from("// Generated from wgsl/*.wgsl by tests/translate.rs (XEN_UPDATE=1 cargo test -p xen-shade --test translate). Do not edit.\n#![allow(clippy::all, unused, non_snake_case)]\nuse crate::{bsdf::*, rt::{self, get, put, FnDef, Ty}, types::*};\nuse serde::{Deserialize, Serialize};\nuse xen_core::glam::*;\n");
    // Structs that only the library uses.
    let public = ["Hit", "ObjectInfo", "CameraInfo", "Closure", "Closures", "BsdfEval", "BsdfSample"];
    for (_, ty) in m.types.iter() { if let (TypeInner::Struct { members, .. }, Some(n)) = (&ty.inner, &ty.name) && !public.contains(&n.as_str()) {
        writeln!(o, "#[derive(Clone, Copy, Debug, Default)] pub struct {n} {{ {} }}", members.iter().map(|x| format!("pub {}: {}", x.name.as_ref().unwrap(), t.name(x.ty))).collect::<Vec<_>>().join(", ")).unwrap();
    } }
    for (_, c) in m.constants.iter() { let Some(n) = &c.name else { continue }; writeln!(o, "pub const {n}: {} = {};", t.name(c.ty), t.global(c.init)).unwrap(); }
    for (h, f) in m.functions.iter() {
        let n = f.name.as_ref().unwrap(); if host(n) { continue; }
        if overrides.contains(&n.as_str()) { writeln!(o, "pub use crate::rt::{n};").unwrap(); continue; }
        let ctx = needs[h.index()];
        let mut args: Vec<String> = if ctx { vec!["ctx: &[f32]".into()] } else { vec![] };
        args.extend(f.arguments.iter().zip(&muts[h.index()]).map(|(a, m)| { let y = t.name(a.ty); format!("a_{}: {}", a.name.as_ref().unwrap(), if *m { y } else { y.replacen("&mut ", "&", 1) }) }));
        let mut x = Fun { t: &t, f, fi: &t.info[h], uses: count_uses(f), done: vec![false; f.expressions.len()], out: String::new(), loops: vec![], nloop: 0, in_switch: vec![], ctx, needs: &needs, muts: &muts };
        for (v, l) in f.local_variables.iter() { let init = l.init.map(|i| x.e(i)).unwrap_or_else(|| t.zero(l.ty)); let nm = x.varname(v); x.line(format!("let mut {nm}: {} = {init};", t.name(l.ty))); }
        x.block(&f.body);
        let ends = matches!(f.body.last(), Some(Statement::Return { .. }));
        let tail = if f.result.is_some() && !ends { " unreachable!()\n" } else { "" };
        writeln!(o, "#[inline]\npub fn {n}({}){} {{\n{}{tail}}}", args.join(", "), f.result.as_ref().map(|r| format!(" -> {}", t.name(r.ty))).unwrap_or_default(), x.out).unwrap();
    }
    dispatch(&t, &needs, &mut o); Ok(o)
}

fn dispatch(t: &Tr, needs: &[bool], o: &mut String) {
    let mut names = vec![]; let (mut defs, mut arms, mut fns) = (String::new(), String::new(), String::new()); let sig = "<const L: usize>(a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures])";
    let tyname = |i: &TypeInner| match i { TypeInner::Scalar(s) => match s.kind { ScalarKind::Float => ("F1", 1), ScalarKind::Uint => ("U", 0), ScalarKind::Sint => ("I", 0), _ => ("B", 0) }, TypeInner::Vector { size, .. } => [("", 0), ("", 0), ("F2", 2), ("F3", 3), ("F4", 4)][vecn(*size)], t => panic!("dispatch type {t:?}") };
    for (h, f) in t.m.functions.iter() {
        let n = f.name.as_ref().unwrap(); let closure = n.starts_with("c_"); if !closure && !n.starts_with("n_") { continue; }
        let v: String = n[2..].split('_').map(|p| { let mut c = p.chars(); c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<String>(); let v = if closure { format!("C{v}") } else { v }; names.push(v.clone());
        let args = &f.arguments[if closure { 2 } else { 0 }..];
        let mut load = String::new(); let mut call = vec![]; let mut tys = vec![];
        if needs[h.index()] { call.push("ctx".to_string()); }
        if closure { call.push("&mut out[l]".into()); call.push("&hits[l]".into()); }
        for (i, a) in args.iter().enumerate() {
            let (ty, k) = tyname(&t.m.types[a.ty].inner); tys.push(format!("Ty::{ty}"));
            match k { 0 => { load += &match ty { "U" => format!("let a{i} = a[{i}]; "), "I" => format!("let a{i} = a[{i}] as i32; "), _ => format!("let a{i} = a[{i}] != 0; ") }; call.push(format!("a{i}")) }
                _ => { load += &format!("let a{i} = get::<{k}, L>(r, a[{i}]); "); call.push(if k == 1 { format!("a{i}[0][l]") } else { format!("Vec{k}::new({})", (0..k).map(|c| format!("a{i}[{c}][l]")).collect::<Vec<_>>().join(", ")) }) } }
        }
        let rets: Vec<(String, &'static str, usize)> = match &f.result { None => vec![], Some(r) => match &t.m.types[r.ty].inner { TypeInner::Struct { members, .. } => members.iter().map(|m| { let (a, b) = tyname(&t.m.types[m.ty].inner); (m.name.clone().unwrap(), a, b) }).collect(), i => { let (a, b) = tyname(i); vec![(String::new(), a, b)] } } };
        writeln!(defs, "    FnDef {{ name: \"{n}\", args: &[{}], ret: &[{}] }},", tys.join(", "), rets.iter().map(|(n, t, _)| format!("(\"{n}\", Ty::{t})")).collect::<Vec<_>>().join(", ")).unwrap();
        writeln!(arms, "        Fn::{v} => run_{n}::<L>(a, to, r, n, ctx, hits, out),").unwrap();
        if closure { writeln!(fns, "#[inline(never)]\nfn run_{n}{sig} {{ {load}for l in 0..n {{ {n}({}); }} }}", call.join(", ")).unwrap(); continue; }
        let total: usize = rets.iter().map(|r| r.2).sum(); let mut st = String::new(); let mut k = 0;
        for (f, _, w) in &rets { let b = if f.is_empty() { "x".to_string() } else { format!("x.{f}") }; for c in 0..*w { st += &format!("o[{k}][l] = {b}{}; ", if *w == 1 { "" } else { [".x", ".y", ".z", ".w"][c] }); k += 1; } }
        writeln!(fns, "#[inline(never)]\nfn run_{n}{sig} {{ {load}let mut o = [[0.0f32; L]; {total}]; for l in 0..n {{ let x = {n}({}); {st}}} put(r, to, &o); }}", call.join(", ")).unwrap();
    }
    write!(o, "/// Every function a program can call, in the order of `DEFS`.\n#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]\n#[repr(u16)]\npub enum Fn {{ {} }}\npub static DEFS: &[FnDef] = &[\n{defs}];\n", names.join(", ")).unwrap();
    write!(o, "// One function each, which keeps their buffers out of one common stack frame.\n{fns}/// Runs one call for lanes 0..n. `a`: a register, or the value itself for integers and flags.\npub fn run<const L: usize>(f: Fn, a: &[u32], to: u32, r: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) {{\n    let n = n.min(L);\n    match f {{\n{arms}    }}\n}}\n").unwrap();
}
