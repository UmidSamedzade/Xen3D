//! Universal Scene Description: .usda, .usdc and .usdz, read and written without the USD library. The crate (.usdc) layout follows OpenUSD's
//! published `crateFile` format (OpenUSD, Tomorrow Open Source Technology License 1.0); what is made of a stage follows what Blender 5.2.1 does.
pub mod binary;
mod binary_write;
pub(crate) mod export;
mod import;
mod shape;
pub mod stage;
pub mod text;
pub use export::{UsdExport, export};
pub use import::{UsdImport, import};
use indexmap::IndexMap;
use xen_core::{Result, XenError};

pub(crate) fn bad(m: impl std::fmt::Display) -> XenError { XenError::invalid(format!("damaged USD file: {m}")) }

/// Numbers in groups of `w`; not `many`: one group, no array.
#[derive(Clone, Debug, PartialEq)]
pub struct Arr<T> { pub w: usize, pub many: bool, pub v: Vec<T> }
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Block, Bool(bool), Int(i64), Num(f64), Text(String), Token(String), Asset(String),
    F(Arr<f32>), D(Arr<f64>), I(Arr<i32>), L(Vec<i64>), B(Vec<bool>), Tokens(Vec<String>), Texts(Vec<String>), Assets(Vec<String>),
    Dict(IndexMap<String, (String, Val)>), TokenOp(ListOp<String>), TextOp(ListOp<String>), PathOp(ListOp<String>), RefOp(ListOp<Ref>), Names(IndexMap<String, String>), Other,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ListOp<T> { pub explicit: Option<Vec<T>>, pub prepend: Vec<T>, pub append: Vec<T>, pub delete: Vec<T> }
impl<T> Default for ListOp<T> { fn default() -> Self { Self { explicit: None, prepend: vec![], append: vec![], delete: vec![] } } }
impl<T: Clone + PartialEq> ListOp<T> {
    pub fn all(&self) -> Vec<T> { self.explicit.clone().unwrap_or_else(|| self.prepend.iter().chain(&self.append).cloned().collect()) }
    /// This one's opinion over a weaker one.
    pub fn over(&self, weak: &Self) -> Self {
        if self.explicit.is_some() { return self.clone(); }
        let mut l: Vec<T> = weak.all().into_iter().filter(|x| !self.delete.contains(x) && !self.prepend.contains(x) && !self.append.contains(x)).collect(); let mut o = self.prepend.clone(); o.append(&mut l); o.extend(self.append.iter().cloned());
        if weak.explicit.is_some() { Self { explicit: Some(o), ..Default::default() } } else { Self { prepend: o, ..Default::default() } }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ref { pub asset: String, pub path: String, pub offset: f64, pub scale: f64 }

pub type Meta = IndexMap<String, Val>;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prop { pub ty: String, pub custom: bool, pub uniform: bool, pub rel: bool, pub value: Option<Val>, pub samples: Vec<(f64, Val)>, /// Connections of an attribute, targets of a relationship.
    pub targets: Option<ListOp<String>>, pub meta: Meta }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spec { #[default] Def, Over, Class }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prim { pub name: String, pub spec: Spec, pub ty: String, pub meta: Meta, pub props: IndexMap<String, Prop>, pub kids: Vec<Prim>, pub variants: IndexMap<String, IndexMap<String, Prim>> }
/// Metadata go by their names in the binary form: "documentation", "references", "inheritPaths", "variantSelection", "variantSetNames".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer { pub meta: Meta, pub kids: Vec<Prim> }

impl Val {
    pub fn num(&self) -> Option<f64> { match self { Val::Num(x) => Some(*x), Val::Int(i) => Some(*i as f64), Val::Bool(b) => Some(*b as u8 as f64), Val::F(a) => a.v.first().map(|x| *x as f64), Val::D(a) => a.v.first().copied(), Val::I(a) => a.v.first().map(|x| *x as f64), _ => None } }
    pub fn text(&self) -> Option<&str> { match self { Val::Text(s) | Val::Token(s) | Val::Asset(s) => Some(s), _ => None } }
    pub fn floats(&self) -> Option<std::borrow::Cow<'_, [f32]>> { Some(match self { Val::F(a) => (&a.v[..]).into(), Val::D(a) => a.v.iter().map(|x| *x as f32).collect::<Vec<_>>().into(), Val::I(a) => a.v.iter().map(|x| *x as f32).collect::<Vec<_>>().into(), Val::Num(x) => vec![*x as f32].into(), Val::Int(x) => vec![*x as f32].into(), _ => return None }) }
    pub fn doubles(&self) -> Option<Vec<f64>> { Some(match self { Val::F(a) => a.v.iter().map(|x| *x as f64).collect(), Val::D(a) => a.v.clone(), Val::I(a) => a.v.iter().map(|x| *x as f64).collect(), v => vec![v.num()?] }) }
    pub fn ints(&self) -> Option<&[i32]> { match self { Val::I(a) => Some(&a.v), _ => None } }
    pub fn texts(&self) -> Option<&[String]> { match self { Val::Tokens(v) | Val::Texts(v) | Val::Assets(v) => Some(v), _ => None } }
    pub fn vecs(w: usize, v: Vec<f32>) -> Self { Val::F(Arr { w, many: true, v }) }
    pub fn tuple(v: &[f32]) -> Self { Val::F(Arr { w: v.len(), many: false, v: v.to_vec() }) }
    pub fn indices(v: Vec<i32>) -> Self { Val::I(Arr { w: 1, many: true, v }) }
}
impl Prop {
    pub fn new(ty: &str, v: Val) -> Self { Prop { ty: ty.into(), value: Some(v), ..Default::default() } }
    pub fn uniform(ty: &str, v: Val) -> Self { Prop { uniform: true, ..Self::new(ty, v) } }
    pub fn with(mut self, k: &str, v: Val) -> Self { self.meta.insert(k.into(), v); self }
    pub fn to(ty: &str, path: String) -> Self { Prop { ty: ty.into(), rel: ty.is_empty(), targets: Some(ListOp { explicit: Some(vec![path]), ..Default::default() }), ..Default::default() } }
    /// The value at a time: a default, or samples blended between their frames.
    pub fn at(&self, t: f64) -> Option<Val> {
        let s = &self.samples; if s.is_empty() { return self.value.clone().filter(|v| *v != Val::Block); }
        let i = s.partition_point(|x| x.0 <= t); if i == 0 { return Some(s[0].1.clone()); } if i == s.len() || s[i - 1].0 == t { return Some(s[i - 1].1.clone()); }
        let (a, b) = (&s[i - 1], &s[i]); let f = (t - a.0) / (b.0 - a.0);
        Some(match (&a.1, &b.1) {
            (Val::Num(x), Val::Num(y)) => Val::Num(x + (y - x) * f), (Val::F(x), Val::F(y)) if x.v.len() == y.v.len() => Val::F(Arr { v: x.v.iter().zip(&y.v).map(|(p, q)| p + (q - p) * f as f32).collect(), ..*x }),
            (Val::D(x), Val::D(y)) if x.v.len() == y.v.len() => Val::D(Arr { v: x.v.iter().zip(&y.v).map(|(p, q)| p + (q - p) * f).collect(), ..*x }), (x, _) => x.clone(),
        })
    }
    pub fn target(&self) -> Option<String> { self.targets.as_ref()?.all().into_iter().next() }
}
impl Prim {
    pub fn new(name: &str, ty: &str) -> Self { Prim { name: name.into(), ty: ty.into(), ..Default::default() } }
    pub fn get(&self, n: &str) -> Option<&Prop> { self.props.get(n) }
    pub fn val(&self, n: &str, t: f64) -> Option<Val> { self.props.get(n)?.at(t) }
    pub fn num(&self, n: &str, t: f64) -> Option<f64> { self.val(n, t)?.num() }
    pub fn str(&self, n: &str) -> Option<&str> { self.props.get(n)?.value.as_ref()?.text() }
    pub fn set(&mut self, n: &str, p: Prop) { self.props.insert(n.into(), p); }
    pub fn api(&mut self, n: &str) { let e = self.meta.entry("apiSchemas".into()).or_insert_with(|| Val::TokenOp(ListOp::default())); if let Val::TokenOp(l) = e && !l.prepend.iter().any(|x| x == n) { l.prepend.push(n.into()); } }
}

/// What a declared type holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scalar { Bool, UChar, Int, UInt, Int64, UInt64, Half, Float, Double, Text, Token, Asset, Unknown }
/// Scalar, numbers a value, and the type's number in a binary file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Kind { pub s: Scalar, pub w: usize, pub id: u8, pub quat: bool, pub many: bool }
pub(crate) fn kind(ty: &str) -> Kind {
    use Scalar::*; let (t, many) = match ty.strip_suffix("[]") { Some(t) => (t, true), None => (ty, false) }; let k = |s, w, id| Kind { s, w, id, quat: false, many };
    // point3f, normal3h, color4d, texCoord2f ... are plain vectors with a meaning.
    let role = ["point", "normal", "vector", "color", "texCoord"].iter().find_map(|r| t.strip_prefix(r)).and_then(|r| { let mut c = r.chars(); Some((c.next()?.to_digit(10)? as usize, c.next()?)) });
    let vec = |s: Scalar, w: usize| { let row = match w { 2 => 19, 3 => 23, _ => 27 }; k(s, w, row + match s { Double => 0, Float => 1, Half => 2, _ => 3 }) };
    if let Some((w @ 2..=4, c)) = role { return vec(match c { 'd' => Double, 'h' => Half, _ => Float }, w); }
    match t {
        "bool" => k(Bool, 1, 1), "uchar" => k(UChar, 1, 2), "int" => k(Int, 1, 3), "uint" => k(UInt, 1, 4), "int64" => k(Int64, 1, 5), "uint64" => k(UInt64, 1, 6), "half" => k(Half, 1, 7), "float" => k(Float, 1, 8), "double" => k(Double, 1, 9), "timecode" => k(Double, 1, 56),
        "string" => k(Text, 1, 10), "token" => k(Token, 1, 11), "asset" => k(Asset, 1, 12), "matrix2d" => k(Double, 4, 13), "matrix3d" => k(Double, 9, 14), "matrix4d" | "frame4d" => k(Double, 16, 15),
        "quatd" => Kind { quat: true, ..k(Double, 4, 16) }, "quatf" => Kind { quat: true, ..k(Float, 4, 17) }, "quath" => Kind { quat: true, ..k(Half, 4, 18) },
        _ => { for (n, s) in [("double", Double), ("float", Float), ("half", Half), ("int", Int)] { if let Some(w) = t.strip_prefix(n).and_then(|w| w.parse().ok()).filter(|w| (2..5).contains(w)) { return vec(s, w); } } k(Unknown, 1, 0) }
    }
}
pub(crate) fn half_to_f32(h: u16) -> f32 {
    let (s, e, m) = ((h as u32 >> 15) << 31, h as u32 >> 10 & 31, h as u32 & 1023);
    match e { 0 => f32::from_bits(s) + (if s != 0 { -1.0 } else { 1.0 }) * m as f32 / 16777216.0, 31 => f32::from_bits(s | 0x7F80_0000 | m << 13), _ => f32::from_bits(s | (e + 112) << 23 | m << 13) }
}
/// Nearest half, ties to even.
pub(crate) fn f32_to_half(f: f32) -> u16 {
    let b = f.to_bits(); let s = (b >> 16 & 0x8000) as u16; let a = f.abs(); if f.is_nan() { return s | 0x7E00; } if a >= 65520.0 { return s | 0x7C00; }
    if a < 6.103_515_6e-5 { return s | (a * 16777216.0).round_ties_even() as u16; } let m = b & 0x7FFF_FFFF; let r = (m - (112 << 23)) >> 13; let low = m & 0x1FFF; s | (r + (low > 0x1000 || low == 0x1000 && r & 1 == 1) as u32) as u16
}

/// Reads a layer by what its first bytes say.
pub fn read(d: &[u8]) -> Result<Layer> {
    if d.starts_with(b"PXR-USDC") { binary::read(d) } else if d.starts_with(b"#usda") || d.starts_with(b"#sdf") { text::read(std::str::from_utf8(d).map_err(|_| bad("its text is not UTF-8"))?) }
    else { Err(XenError::invalid("not a USD file: it starts neither with '#usda' nor 'PXR-USDC'")) }
}
