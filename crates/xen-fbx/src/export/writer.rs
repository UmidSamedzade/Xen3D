//! The binary FBX 7.4 container.

pub(crate) enum Value {
    Bool(bool), I32(i32), I64(i64), F64(f64),
    Str(String), Bytes(Vec<u8>),
    I32s(Vec<i32>), I64s(Vec<i64>), F32s(Vec<f32>), F64s(Vec<f64>),
}

pub(crate) struct Node {
    pub name: &'static str,
    pub props: Vec<Value>,
    pub children: Vec<Node>,
}

macro_rules! from { ($t:ty, $v:ident) => { impl From<$t> for Value { fn from(x: $t) -> Self { Value::$v(x) } } } }
from!(bool, Bool); from!(i32, I32); from!(i64, I64); from!(f64, F64); from!(String, Str);
from!(Vec<i32>, I32s); from!(Vec<i64>, I64s); from!(Vec<f32>, F32s); from!(Vec<f64>, F64s);
impl From<&str> for Value { fn from(x: &str) -> Self { Value::Str(x.into()) } }

impl Node {
    pub fn new(name: &'static str) -> Self { Self { name, props: vec![], children: vec![] } }
    pub fn with(mut self, v: impl Into<Value>) -> Self { self.props.push(v.into()); self }
    pub fn child(mut self, c: Node) -> Self { self.children.push(c); self }
    /// A child holding one value.
    pub fn leaf(self, name: &'static str, v: impl Into<Value>) -> Self { self.child(Node::new(name).with(v)) }
    pub fn push(&mut self, c: Node) { self.children.push(c); }
}

fn array(out: &mut Vec<u8>, code: u8, count: usize, size: usize, bytes: impl Iterator<Item = u8>) {
    out.push(code);
    out.extend((count as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((count * size) as u32).to_le_bytes());
    out.extend(bytes);
}

fn value(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Bool(x) => { out.push(b'C'); out.push(*x as u8); }
        Value::I32(x) => { out.push(b'I'); out.extend(x.to_le_bytes()); }
        Value::I64(x) => { out.push(b'L'); out.extend(x.to_le_bytes()); }
        Value::F64(x) => { out.push(b'D'); out.extend(x.to_le_bytes()); }
        Value::Str(x) => { out.push(b'S'); out.extend((x.len() as u32).to_le_bytes()); out.extend(x.as_bytes()); }
        Value::Bytes(x) => { out.push(b'R'); out.extend((x.len() as u32).to_le_bytes()); out.extend(x); }
        Value::I32s(a) => array(out, b'i', a.len(), 4, a.iter().flat_map(|x| x.to_le_bytes())),
        Value::I64s(a) => array(out, b'l', a.len(), 8, a.iter().flat_map(|x| x.to_le_bytes())),
        Value::F32s(a) => array(out, b'f', a.len(), 4, a.iter().flat_map(|x| x.to_le_bytes())),
        Value::F64s(a) => array(out, b'd', a.len(), 8, a.iter().flat_map(|x| x.to_le_bytes())),
    }
}

fn node(out: &mut Vec<u8>, n: &Node) {
    let start = out.len();
    out.extend([0u8; 12]);
    out.push(n.name.len() as u8);
    out.extend(n.name.as_bytes());
    let props = out.len();
    for p in &n.props { value(out, p); }
    let prop_len = out.len() - props;
    if !n.children.is_empty() || n.props.is_empty() {
        for c in &n.children { node(out, c); }
        out.extend([0u8; 13]);
    }
    let end = out.len() as u32;
    out[start..start + 4].copy_from_slice(&end.to_le_bytes());
    out[start + 4..start + 8].copy_from_slice(&(n.props.len() as u32).to_le_bytes());
    out[start + 8..start + 12].copy_from_slice(&(prop_len as u32).to_le_bytes());
}

pub(crate) const FILE_ID: [u8; 16] = [0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1];
/// The footer's check code only matches this creation time and file id.
pub(crate) const CREATION_TIME: &str = "1970-01-01 10:00:00:000";

pub(crate) fn encode(top: &[Node]) -> Vec<u8> {
    const VERSION: u32 = 7400;
    let mut out = b"Kaydara FBX Binary  \x00\x1a\x00".to_vec();
    out.extend(VERSION.to_le_bytes());
    for n in top { node(&mut out, n); }
    out.extend([0u8; 13]);
    out.extend([0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e]);
    out.extend([0u8; 4]);
    let pad = 16 - out.len() % 16;
    out.extend(std::iter::repeat_n(0u8, pad));
    out.extend(VERSION.to_le_bytes());
    out.extend([0u8; 120]);
    out.extend([0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b]);
    out
}
