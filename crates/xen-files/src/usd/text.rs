//! The text form (.usda).
use super::*;
use std::fmt::Write;

struct P<'a> { s: &'a str, b: &'a [u8], p: usize, deep: u32 }
type R<T> = Result<T>;

pub fn read(s: &str) -> R<Layer> {
    let mut p = P { s, b: s.as_bytes(), p: s.find('\n').unwrap_or(s.len()), deep: 0 }; let mut l = Layer::default(); p.skip();
    if p.is(b'(') { l.meta = p.meta()?; }
    let mut root = Prim::default(); p.body(&mut root, true)?; l.kids = root.kids; Ok(l)
}
fn field(k: &str) -> &str { match k { "doc" => "documentation", "inherits" => "inheritPaths", "variants" => "variantSelection", "variantSets" => "variantSetNames", k => k } }

impl<'a> P<'a> {
    fn err<T>(&self, m: &str) -> R<T> { Err(bad(format!("line {}: {m}", self.s[..self.p.min(self.s.len())].bytes().filter(|b| *b == b'\n').count() + 1))) }
    fn peek(&self) -> u8 { self.b.get(self.p).copied().unwrap_or(0) }
    fn is(&self, c: u8) -> bool { self.peek() == c }
    /// White space, line ends, separators and comments.
    fn skip(&mut self) { loop { match self.peek() { b' ' | b'\t' | b'\r' | b'\n' | b';' => self.p += 1, b'#' => self.p = memchr::memchr(b'\n', &self.b[self.p..]).map_or(self.b.len(), |n| self.p + n), b'/' if self.b.get(self.p + 1) == Some(&b'/') => self.p = memchr::memchr(b'\n', &self.b[self.p..]).map_or(self.b.len(), |n| self.p + n), b'/' if self.b.get(self.p + 1) == Some(&b'*') => self.p = self.s[self.p..].find("*/").map_or(self.b.len(), |n| self.p + n + 2), _ => return } } }
    fn blank(&mut self) { while matches!(self.peek(), b' ' | b'\t') { self.p += 1; } }
    fn eat(&mut self, c: u8) -> bool { self.skip(); if self.is(c) { self.p += 1; true } else { false } }
    fn need(&mut self, c: u8) -> R<()> { if self.eat(c) { Ok(()) } else { self.err(&format!("'{}' is missing", c as char)) } }
    fn word(&mut self) -> &'a str { self.skip(); let a = self.p; while self.p < self.b.len() && (self.peek().is_ascii_alphanumeric() || matches!(self.peek(), b'_' | b':' | b'.' | b'-' | b'+') || self.peek() >= 128) { self.p += 1; } &self.s[a..self.p] }
    fn string(&mut self) -> R<String> {
        self.skip(); let q = self.peek(); if q != b'"' && q != b'\'' { return self.err("a text is missing"); } let triple = self.b[self.p..].starts_with(&[q, q, q]); self.p += if triple { 3 } else { 1 }; let mut o: Vec<u8> = vec![];
        loop {
            let c = match self.b.get(self.p) { Some(c) => *c, None => return self.err("a text does not end") };
            if c == q && (!triple || self.b[self.p..].starts_with(&[q, q, q])) { self.p += if triple { 3 } else { 1 }; return String::from_utf8(o).map_err(|_| bad("a text is not UTF-8")); }
            self.p += 1; if c != b'\\' { o.push(c); continue; }
            let e = self.peek(); self.p += 1; match e { b'n' => o.push(b'\n'), b't' => o.push(b'\t'), b'r' => o.push(b'\r'), b'a' => o.push(7), b'b' => o.push(8), b'f' => o.push(12), b'v' => o.push(11), b'x' => { let h = self.s.get(self.p..self.p + 2).and_then(|h| u8::from_str_radix(h, 16).ok()); if let Some(h) = h { o.push(h); self.p += 2; } else { return self.err("a bad escape"); } } e => o.push(e) }
        }
    }
    fn asset(&mut self) -> R<String> {
        self.skip(); let t = if self.s[self.p..].starts_with("@@@") { "@@@" } else { "@" }; if !self.is(b'@') { return self.err("a file name is missing"); } self.p += t.len();
        let Some(n) = self.s[self.p..].find(t) else { return self.err("a file name does not end") }; let a = self.s[self.p..self.p + n].replace("\\@@@", "@@@"); self.p += n + t.len(); Ok(a)
    }
    fn path(&mut self) -> R<String> { self.need(b'<')?; let Some(n) = self.s[self.p..].find('>') else { return self.err("a path does not end") }; let a = self.s[self.p..self.p + n].to_string(); self.p += n + 1; Ok(a) }
    fn number(&mut self) -> R<&'a str> { self.skip(); let a = self.p; while matches!(self.peek(), b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E' | b'i' | b'n' | b'f' | b'a') { self.p += 1; } if a == self.p { self.err("a number is missing") } else { Ok(&self.s[a..self.p]) } }
    /// Every number of a value, whatever its brackets.
    fn numbers<T: std::str::FromStr>(&mut self, o: &mut Vec<T>) -> R<()> {
        let mut open = 0u32; loop { self.skip(); match self.peek() { b'[' | b'(' => { open += 1; self.p += 1; } b']' | b')' => { open = match open.checked_sub(1) { Some(n) => n, None => return self.err("a bracket too many") }; self.p += 1; } b',' if open > 0 => { self.p += 1; continue; } _ => { let t = self.number()?; match t.parse() { Ok(x) => o.push(x), Err(_) => { let t = t.trim_end_matches(['.', 'f']); match t.parse() { Ok(x) => o.push(x), _ => return self.err("a bad number") } } } } } if open == 0 { return Ok(()); } }
    }
    fn array<T>(&mut self, mut one: impl FnMut(&mut Self) -> R<T>) -> R<Vec<T>> { self.need(b'[')?; let mut o = vec![]; loop { if self.eat(b']') { return Ok(o); } o.push(one(self)?); if !self.eat(b',') { self.need(b']')?; return Ok(o); } } }
    fn boolean(&mut self) -> R<bool> { match self.word() { "true" | "True" | "1" | "yes" => Ok(true), "false" | "False" | "0" | "no" => Ok(false), _ => self.err("neither true nor false") } }

    fn value(&mut self, ty: &str) -> R<Val> {
        self.skip(); if self.s[self.p..].starts_with("None") { self.p += 4; return Ok(Val::Block); } if ty == "dictionary" { return Ok(Val::Dict(self.dict()?)); }
        let k = kind(ty); if k.many && self.s[self.p..].starts_with("[]") { self.p += 2; return Ok(empty(k)); }
        Ok(match k.s {
            Scalar::Text if k.many => Val::Texts(self.array(|p| p.string())?), Scalar::Text => Val::Text(self.string()?), Scalar::Token if k.many => Val::Tokens(self.array(|p| p.string())?), Scalar::Token => Val::Token(self.string()?),
            Scalar::Asset if k.many => Val::Assets(self.array(|p| p.asset())?), Scalar::Asset => Val::Asset(self.asset()?), Scalar::Bool if k.many => Val::B(self.array(|p| p.boolean())?), Scalar::Bool => Val::Bool(self.boolean()?),
            Scalar::Unknown => { self.free()?; Val::Other }
            Scalar::Float | Scalar::Half => { let mut v: Vec<f32> = vec![]; self.numbers(&mut v)?; self.whole(v.len(), k)?; if k.w == 1 && !k.many { Val::Num(v[0] as f64) } else { Val::F(Arr { w: k.w, many: k.many, v }) } }
            Scalar::Double => { let mut v: Vec<f64> = vec![]; self.numbers(&mut v)?; self.whole(v.len(), k)?; if k.w == 1 && !k.many { Val::Num(v[0]) } else { Val::D(Arr { w: k.w, many: k.many, v }) } }
            _ => { let mut v: Vec<i64> = vec![]; self.numbers(&mut v)?; self.whole(v.len(), k)?; if k.w == 1 && !k.many { Val::Int(v[0]) } else if k.s == Scalar::Int { Val::I(Arr { w: k.w, many: k.many, v: v.iter().map(|x| *x as i32).collect() }) } else { Val::L(v) } }
        })
    }
    fn whole(&self, n: usize, k: Kind) -> R<()> { if n.is_multiple_of(k.w) && (k.many || n == k.w) { Ok(()) } else { self.err("a value has the wrong number of parts") } }
    /// Passes over a value whose kind is not declared.
    fn free(&mut self) -> R<()> {
        self.skip(); let mut open = 0u32; loop {
            self.skip(); match self.peek() { b'[' | b'(' | b'{' => { open += 1; self.p += 1; } b']' | b')' | b'}' => { if open == 0 { return self.err("a bracket too many"); } open -= 1; self.p += 1; } b'"' | b'\'' => { self.string()?; } b'@' => { self.asset()?; } b'<' => { self.path()?; } b',' | b'=' | b':' if open > 0 => self.p += 1, _ => if self.word().is_empty() { return self.err("a value is missing"); } } if open == 0 { return Ok(()); }
        }
    }
    fn guess(&mut self) -> R<Val> {
        self.skip(); Ok(match self.peek() { b'"' | b'\'' => Val::Text(self.string()?), b'@' => Val::Asset(self.asset()?), b'{' => Val::Dict(self.dict()?), b'0'..=b'9' | b'-' | b'+' | b'.' => { let n = self.number()?; match n.parse::<i64>() { Ok(i) => Val::Int(i), _ => Val::Num(n.parse().or_else(|_| self.err("a bad number"))?) } }
            b'[' if { let mut q = self.p + 1; while self.b.get(q).is_some_and(|c| c.is_ascii_whitespace()) { q += 1; } matches!(self.b.get(q), Some(b'"' | b'\'')) } => Val::Tokens(self.array(|p| p.string())?),
            b't' | b'f' if self.s[self.p..].starts_with("true") || self.s[self.p..].starts_with("false") => Val::Bool(self.boolean()?), b'N' if self.s[self.p..].starts_with("None") => { self.p += 4; Val::Block } _ => { self.free()?; Val::Other } })
    }
    fn dict(&mut self) -> R<IndexMap<String, (String, Val)>> {
        self.deep += 1; if self.deep > 100 { return self.err("too deep"); } self.need(b'{')?; let mut o = IndexMap::new();
        while !self.eat(b'}') { let mut ty = self.word().to_string(); if self.s[self.p..].starts_with("[]") { self.p += 2; ty += "[]"; } self.skip(); let k = if matches!(self.peek(), b'"' | b'\'') { self.string()? } else { self.word().to_string() }; if k.is_empty() { return self.err("a name is missing"); } self.need(b'=')?; let v = self.value(&ty)?; o.insert(k, (ty, v)); self.eat(b','); } self.deep -= 1; Ok(o)
    }
    fn reference(&mut self) -> R<Ref> {
        self.skip(); let mut r = Ref { scale: 1.0, ..Default::default() }; if self.is(b'@') { r.asset = self.asset()?; } self.skip(); if self.is(b'<') { r.path = self.path()?; }
        if self.eat(b'(') { while !self.eat(b')') { let k = self.word(); self.need(b'=')?; match k { "offset" => r.offset = self.number()?.parse().unwrap_or(0.0), "scale" => r.scale = self.number()?.parse().unwrap_or(1.0), "" => return self.err("a name is missing"), _ => self.free()? } self.eat(b','); } } Ok(r)
    }
    fn list<T: Clone + PartialEq>(&mut self, how: &str, old: Option<ListOp<T>>, one: impl Fn(&mut Self) -> R<T>) -> R<ListOp<T>> {
        self.skip(); let v = if self.s[self.p..].starts_with("None") { self.p += 4; vec![] } else if self.is(b'[') { self.array(one)? } else { vec![one(self)?] };
        let mut o = old.unwrap_or_default(); match how { "prepend" => o.prepend = v, "append" | "add" => o.append.extend(v), "delete" => o.delete = v, "reorder" => {} _ => o.explicit = Some(v) } Ok(o)
    }
    fn meta(&mut self) -> R<Meta> {
        self.need(b'(')?; let mut o = Meta::new();
        loop {
            if self.eat(b')') { return Ok(o); } self.skip(); if matches!(self.peek(), b'"' | b'\'') { let t = self.string()?; o.insert("comment".into(), Val::Text(t)); continue; }
            let mut k = self.word(); let mut how = ""; if matches!(k, "prepend" | "append" | "add" | "delete" | "reorder") { how = k; k = self.word(); } if k.is_empty() { return self.err("a name is missing"); } self.need(b'=')?; let f = field(k);
            macro_rules! old { ($v:ident) => { match o.shift_remove(f) { Some(Val::$v(l)) => Some(l), _ => None } } }
            let v = match f {
                "references" | "payload" => { let l = old!(RefOp); Val::RefOp(self.list(how, l, |p| p.reference())?) } "inheritPaths" | "specializes" => { let l = old!(PathOp); Val::PathOp(self.list(how, l, |p| p.path())?) }
                "apiSchemas" => { let l = old!(TokenOp); Val::TokenOp(self.list(how, l, |p| p.string())?) } "variantSetNames" => { let l = old!(TextOp); Val::TextOp(self.list(how, l, |p| p.string())?) }
                "variantSelection" => Val::Names(self.dict()?.into_iter().filter_map(|(k, v)| Some((k, v.1.text()?.to_string()))).collect()),
                "subLayers" => Val::Assets(self.array(|p| { let a = p.reference()?; Ok(a.asset) })?), "defaultPrim" | "upAxis" | "interpolation" | "kind" | "colorSpace" => Val::Token(self.string()?), _ => self.guess()?,
            }; o.insert(f.into(), v); self.eat(b',');
        }
    }
    fn body(&mut self, at: &mut Prim, top: bool) -> R<()> {
        self.deep += 1; if self.deep > 500 { return self.err("too deep"); }
        loop {
            self.skip(); if self.p >= self.b.len() { if top { break; } return self.err("a prim does not end"); } if self.is(b'}') { if top { return self.err("a bracket too many"); } self.p += 1; break; }
            let w = self.word(); match w {
                "def" | "over" | "class" => {
                    self.skip(); let ty = if self.is(b'"') { "" } else { self.word() }; let name = self.string()?; let mut k = Prim { name, ty: ty.into(), spec: match w { "def" => Spec::Def, "over" => Spec::Over, _ => Spec::Class }, ..Default::default() };
                    self.skip(); if self.is(b'(') { k.meta = self.meta()?; } self.need(b'{')?; self.body(&mut k, false)?; at.kids.push(k);
                }
                "variantSet" => {
                    let set = self.string()?; self.need(b'=')?; self.need(b'{')?; let mut v = IndexMap::new();
                    while !self.eat(b'}') { let name = self.string()?; let mut k = Prim { name: name.clone(), spec: Spec::Over, ..Default::default() }; self.skip(); if self.is(b'(') { k.meta = self.meta()?; } self.need(b'{')?; self.body(&mut k, false)?; v.insert(name, k); } at.variants.insert(set, v);
                }
                "reorder" => { self.word(); self.need(b'=')?; self.free()?; }
                "" => return self.err("this is not understood"), _ => self.prop(w, at)?,
            }
        }
        self.deep -= 1; Ok(())
    }
    fn prop(&mut self, first: &'a str, at: &mut Prim) -> R<()> {
        let mut w = first; let (mut custom, mut uniform, mut how) = (false, false, "");
        loop { match w { "custom" => custom = true, "uniform" | "config" => uniform = true, "varying" => {} "prepend" | "append" | "add" | "delete" => how = w, _ => break } w = self.word(); }
        let rel = w == "rel"; let mut ty = if rel { String::new() } else { w.to_string() }; if self.s[self.p..].starts_with("[]") { self.p += 2; ty += "[]"; } if rel && self.s[self.p..].trim_start().starts_with("varying") { self.word(); }
        let name = self.word(); if name.is_empty() { return self.err("a property without a name"); } let (name, part) = match name.rsplit_once('.') { Some((n, p)) => (n, p), None => (name, "") };
        let q = at.props.entry(name.into()).or_default(); if q.ty.is_empty() { q.ty = ty.clone(); } q.custom |= custom; q.uniform |= uniform; q.rel = rel; self.blank();
        if self.eat_equal() {
            if part == "timeSamples" { self.need(b'{')?; while !self.eat(b'}') { let t = self.number()?.parse().or_else(|_| self.err("a bad time"))?; self.need(b':')?; let v = self.value(&ty)?; q.samples.push((t, v)); self.eat(b','); } q.samples.sort_by(|a, b| a.0.total_cmp(&b.0)); }
            else if part == "connect" || rel { let l = q.targets.take(); q.targets = Some(self.list(how, l, |p| p.path())?); } else if part.is_empty() { q.value = Some(self.value(&ty)?); } else { self.free()?; }
        }
        self.blank(); if self.is(b'(') { let m = self.meta()?; q.meta.extend(m); } Ok(())
    }
    fn eat_equal(&mut self) -> bool { if self.is(b'=') { self.p += 1; true } else { false } }
}
pub(crate) fn empty(k: Kind) -> Val { match k.s { Scalar::Text => Val::Texts(vec![]), Scalar::Token => Val::Tokens(vec![]), Scalar::Asset => Val::Assets(vec![]), Scalar::Bool => Val::B(vec![]), Scalar::Float | Scalar::Half => Val::vecs(k.w, vec![]), Scalar::Double => Val::D(Arr { w: k.w, many: true, v: vec![] }), Scalar::Int => Val::I(Arr { w: k.w, many: true, v: vec![] }), Scalar::Unknown => Val::Other, _ => Val::L(vec![]) } }

// --- writing
fn quote(s: &str) -> String {
    let c = if s.contains('"') && !s.contains('\'') { '\'' } else { '"' }; let q = c.to_string().repeat(if s.contains('\n') { 3 } else { 1 }); let mut o = q.clone();
    for x in s.chars() { match x { '\\' => o += "\\\\", '\r' => o += "\\r", x => { if x == c { o.push('\\'); } o.push(x); } } } o + &q
}
fn at_file(s: &str) -> String { if s.contains('@') { format!("@@@{s}@@@") } else { format!("@{s}@") } }
trait Num: Copy { fn put(self, o: &mut String); }
macro_rules! real { ($t:ty) => { impl Num for $t { fn put(self, o: &mut String) { let a = self.abs(); if self.is_nan() { *o += "nan"; } else if self.is_infinite() { *o += if self > 0.0 { "inf" } else { "-inf" }; } else if a != 0.0 && !(1e-5..1e15).contains(&a) { let _ = write!(o, "{self:e}"); } else { let _ = write!(o, "{self}"); } } } } }
real!(f32); real!(f64); impl Num for i32 { fn put(self, o: &mut String) { let _ = write!(o, "{self}"); } }
fn group<T: Num>(o: &mut String, v: &[T], w: usize) {
    let row = |o: &mut String, r: &[T]| for (i, x) in r.iter().enumerate() { if i > 0 { *o += ", "; } x.put(o); };
    if w == 1 { row(o, v); return; } let side = match w { 9 => 3, 16 => 4, _ => 0 }; if side == 0 { o.push('('); row(o, v); o.push(')'); return; }
    *o += "( "; for (i, r) in v.chunks(side).enumerate() { if i > 0 { *o += ", "; } o.push('('); row(o, r); o.push(')'); } *o += " )";
}
fn arr<T: Num + Sync>(o: &mut String, a: &Arr<T>) {
    use rayon::prelude::*; if !a.many { group(o, &a.v, a.w); return; } let w = a.w.max(1);
    let parts: Vec<String> = a.v.par_chunks(w * 8192).map(|c| { let mut o = String::with_capacity(c.len() * 9); for (i, g) in c.chunks(w).enumerate() { if i > 0 { o += ", "; } group(&mut o, g, w); } o }).collect();
    o.push('['); for (i, p) in parts.iter().enumerate() { if i > 0 { *o += ", "; } *o += p; } o.push(']');
}
fn list<T>(o: &mut String, v: &[T], f: impl Fn(&T) -> String) { o.push('['); for (i, x) in v.iter().enumerate() { if i > 0 { *o += ", "; } *o += &f(x); } o.push(']'); }
fn value(o: &mut String, v: &Val, pad: &str) {
    match v {
        Val::Block => *o += "None", Val::Bool(b) => *o += if *b { "1" } else { "0" }, Val::Int(i) => { let _ = write!(o, "{i}"); } Val::Num(x) => { if *x == (*x as f32) as f64 { (*x as f32).put(o); } else { x.put(o); } } Val::Text(s) | Val::Token(s) => *o += &quote(s), Val::Asset(s) => *o += &at_file(s),
        Val::F(a) => arr(o, a), Val::D(a) => arr(o, a), Val::I(a) => arr(o, a), Val::L(a) => list(o, a, |x| x.to_string()), Val::B(a) => list(o, a, |x| if *x { "1".into() } else { "0".into() }), Val::Tokens(a) | Val::Texts(a) => list(o, a, |s| quote(s)), Val::Assets(a) => list(o, a, |s| at_file(s)),
        Val::Dict(d) => { *o += "{\n"; for (k, (t, v)) in d { let _ = write!(o, "{pad}    {t} {} = ", if k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') { k.clone() } else { quote(k) }); typed(o, t, v, &format!("{pad}    ")); o.push('\n'); } let _ = write!(o, "{pad}}}"); }
        Val::Names(d) => { *o += "{\n"; for (k, v) in d { let _ = writeln!(o, "{pad}    string {k} = {}", quote(v)); } let _ = write!(o, "{pad}}}"); } _ => *o += "None",
    }
}
/// A 2x2 matrix is four numbers like any other four, but is written in rows.
fn typed(o: &mut String, ty: &str, v: &Val, pad: &str) {
    let Val::D(a) = v else { return value(o, v, pad) }; if !ty.starts_with("matrix2d") { return value(o, v, pad); }
    let rows = |c: &[f64]| { let mut o = String::from("( "); group(&mut o, &c[..2], 2); o += ", "; group(&mut o, &c[2..], 2); o + " )" }; if a.many { let l: Vec<&[f64]> = a.v.as_chunks::<4>().0.iter().map(|c| &c[..]).collect(); list(o, &l, |c| rows(c)); } else { *o += &rows(&a.v); }
}
fn ops<T: Clone + PartialEq>(o: &mut String, pad: &str, name: &str, l: &ListOp<T>, f: impl Fn(&T) -> String + Copy) {
    let mut put = |how: &str, v: &[T]| { let _ = write!(o, "{pad}{how}{name} = "); if v.len() == 1 && name != "apiSchemas" { *o += &f(&v[0]); } else { list(o, v, f); } o.push('\n'); };
    if let Some(v) = &l.explicit { put("", v); }
    for (h, v) in [("delete ", &l.delete), ("prepend ", &l.prepend), ("append ", &l.append)] { if !v.is_empty() { put(h, v); } }
}
fn meta(o: &mut String, m: &Meta, pad: &str) {
    let mut m: Vec<_> = m.iter().collect(); m.sort_by_key(|x| (x.0 != "comment", x.0));
    for (k, v) in m {
        let n = match k.as_str() { "documentation" => "doc", "inheritPaths" => "inherits", "variantSelection" => "variants", "variantSetNames" => "variantSets", "comment" => { if let Some(t) = v.text() { let _ = writeln!(o, "{pad}{}", quote(t)); } continue; } k => k };
        match v { Val::TokenOp(l) | Val::TextOp(l) => ops(o, pad, n, l, |s| quote(s)), Val::PathOp(l) => ops(o, pad, n, l, |s| format!("<{s}>")), Val::RefOp(l) => ops(o, pad, n, l, |r| { let mut s = String::new(); if !r.asset.is_empty() { s += &at_file(&r.asset); } if !r.path.is_empty() { s += &format!("<{}>", r.path); } if r.offset != 0.0 || r.scale != 1.0 { s += &format!(" (offset = {}; scale = {})", r.offset, r.scale); } s }),
            v => { let _ = write!(o, "{pad}{n} = "); if let Val::Bool(b) = v { *o += if *b { "true" } else { "false" }; } else { value(o, v, pad); } o.push('\n'); } }
    }
}
fn prim(o: &mut String, p: &Prim, pad: &str) {
    let _ = write!(o, "\n{pad}{}{}{} \"{}\"", match p.spec { Spec::Def => "def", Spec::Over => "over", Spec::Class => "class" }, if p.ty.is_empty() { "" } else { " " }, p.ty, p.name); inside(o, p, pad);
}
fn inside(o: &mut String, p: &Prim, pad: &str) {
    let deep = format!("{pad}    "); if !p.meta.is_empty() { *o += " (\n"; meta(o, &p.meta, &deep); let _ = write!(o, "{pad})"); } let _ = writeln!(o, "\n{pad}{{");
    for (n, q) in &p.props {
        let head = format!("{}{}{}{}", if q.custom { "custom " } else { "" }, if q.uniform && !q.rel { "uniform " } else { "" }, if q.rel { "rel" } else { &q.ty }, if n.is_empty() { "" } else { " " });
        let mut first = true; let mut tail = |o: &mut String| { if first && !q.meta.is_empty() { *o += " (\n"; meta(o, &q.meta, &format!("{deep}    ")); let _ = write!(o, "{deep})"); } first = false; o.push('\n'); };
        if !q.rel && (q.value.is_some() || q.custom || q.targets.is_none() && q.samples.is_empty()) { let _ = write!(o, "{deep}{head}{n}"); if let Some(v) = &q.value { *o += " = "; typed(o, &q.ty, v, &deep); } tail(o); }
        if !q.samples.is_empty() { let _ = writeln!(o, "{deep}{}{n}.timeSamples = {{", head.trim_start_matches("custom ")); for (t, v) in &q.samples { let _ = write!(o, "{deep}    "); t.put(o); *o += ": "; typed(o, &q.ty, v, &deep); *o += ",\n"; } let _ = write!(o, "{deep}}}"); tail(o); }
        if let Some(l) = &q.targets { ops(o, &deep, &format!("{}{n}{}", if q.rel { &head } else { head.trim_start_matches("custom ") }, if q.rel { "" } else { ".connect" }), l, |s| format!("<{s}>")); }
    }
    for k in &p.kids { prim(o, k, &deep); }
    for (n, v) in &p.variants { let _ = writeln!(o, "{deep}variantSet {} = {{", quote(n)); for (n, k) in v { let _ = write!(o, "{deep}    {}", quote(n)); inside(o, k, &format!("{deep}    ")); } let _ = writeln!(o, "{deep}}}"); }
    let _ = writeln!(o, "{pad}}}");
}
pub fn write(l: &Layer) -> String { let mut o = String::from("#usda 1.0\n(\n"); meta(&mut o, &l.meta, "    "); o += ")\n"; for p in &l.kids { prim(&mut o, p, ""); } o }
