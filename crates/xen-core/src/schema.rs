//! Blender 5.2.1's public property tables (schema/*.json, dumped by tools/dump_schema.py), each type read when first used.
use crate::value::PropValue;
use std::{collections::{BTreeMap, HashMap}, hash::{BuildHasherDefault, Hasher}, sync::{LazyLock, OnceLock}};

#[derive(Clone, Debug)]
pub struct PropDef { pub kind: String, pub default: PropValue, pub items: Vec<String>, pub target: Option<String>, pub readonly: bool }
#[derive(Clone, Debug)]
pub struct SocketDef { pub name: String, pub identifier: String, pub kind: String, pub enabled: bool, pub hide_value: bool, pub default: PropValue }
#[derive(Clone, Debug, Default)]
pub struct TypeDef { pub label: String, pub kind: String, pub inputs: Vec<SocketDef>, pub outputs: Vec<SocketDef>, pub props: BTreeMap<String, PropDef> }

impl PropDef {
    pub fn coerce(&self, v: PropValue) -> Result<PropValue, String> {
        use PropValue as P;
        match (self.kind.as_str(), v) {
            ("FLOAT" | "INT" | "BOOLEAN", P::Floats(a)) => match &self.default {
                P::Floats(d) if d.len() != a.len() => Err(format!("expected {} numbers, got {}", d.len(), a.len())),
                P::Floats(_) => Ok(P::Floats(a)),
                _ => Err(format!("expected one number, got {}", a.len())),
            },
            ("FLOAT", v) => v.as_f64().map(P::Float).ok_or_else(|| "expected a number".into()),
            ("INT", v) => v.as_i64().map(P::Int).ok_or_else(|| "expected an integer".into()),
            ("BOOLEAN", v) => v.as_bool().map(P::Bool).ok_or_else(|| "expected true or false".into()),
            ("ENUM", P::Str(s)) => if self.items.is_empty() || self.items.contains(&s) { Ok(P::Str(s)) } else { Err(format!("'{s}' is not one of {}", self.items.join(", "))) },
            ("ENUM", P::Strs(s)) => match s.iter().find(|x| !self.items.is_empty() && !self.items.contains(x)) { Some(x) => Err(format!("'{x}' is not one of {}", self.items.join(", "))), None => Ok(P::Strs(s)) },
            ("ENUM", _) => Err(format!("expected one of {}", self.items.join(", "))),
            ("STRING", P::Str(s)) => Ok(P::Str(s)),
            ("STRING", _) => Err("expected a string".into()),
            (_, v) => Ok(v),
        }
    }
}

/// A type as its text, read when it is first asked for: a start that needs a dozen types does not read a thousand.
struct Slot { name: &'static str, raw: &'static str, node: bool, made: OnceLock<(&'static TypeDef, Props)> }
type Props = HashMap<&'static str, &'static PropDef, BuildHasherDefault<Words>>;
type Table = HashMap<&'static str, Slot, BuildHasherDefault<Words>>;
impl Slot {
    fn get(&self) -> &(&'static TypeDef, Props) {
        self.made.get_or_init(|| {
            let v: serde_json::Value = serde_json::from_str(self.raw).expect("schema files are checked by the tests");
            let d: &'static TypeDef = Box::leak(Box::new(if self.node { node(&v) } else { TypeDef { label: self.name.into(), kind: self.name.into(), props: props(&v), ..Default::default() } }));
            (d, d.props.iter().map(|(k, p)| (k.as_str(), p)).collect())
        })
    }
}
fn table(name: &str) -> Option<&'static Table> {
    macro_rules! t { ($file:literal, $node:literal) => {{ static T: LazyLock<Table> = LazyLock::new(|| read(include_str!(concat!("../../../schema/", $file, ".json")), $node)); &*T }} }
    Some(match name {
        "types" => t!("types", false), "modifiers" => t!("modifiers", false), "constraints" => t!("constraints", false), "operators" => t!("operators", false),
        "shader_nodes" => t!("shader_nodes", true), "geometry_nodes" => t!("geometry_nodes", true), "compositor_nodes" => t!("compositor_nodes", true), _ => return None,
    })
}
fn read(s: &'static str, node: bool) -> Table {
    let all: BTreeMap<String, &'static serde_json::value::RawValue> = serde_json::from_str(s).expect("schema files are checked by the tests");
    all.into_iter().map(|(k, v)| { let name: &'static str = k.leak(); (name, Slot { name, raw: v.get(), node, made: OnceLock::new() }) }).collect()
}
fn slot(path: &str) -> Option<&'static Slot> { let (t, k) = path.split_once('/')?; table(t)?.get(k) }
fn text(j: &serde_json::Value, k: &str) -> String { j[k].as_str().unwrap_or("").into() }
fn props(j: &serde_json::Value) -> BTreeMap<String, PropDef> {
    j.as_object().into_iter().flatten().map(|(k, p)| (k.clone(), PropDef {
        kind: text(p, "type"), default: PropValue::from_json(&p["default"]), readonly: p["readonly"].as_bool().unwrap_or(false),
        items: p["items"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).collect(), target: p["target"].as_str().map(Into::into),
    })).collect()
}
fn node(v: &serde_json::Value) -> TypeDef {
    let sockets = |v: &serde_json::Value| v.as_array().into_iter().flatten().map(|s| SocketDef { name: text(s, "name"), identifier: text(s, "id"), kind: text(s, "type"), enabled: s["enabled"].as_bool().unwrap_or(true), hide_value: s["hide_value"].as_bool().unwrap_or(false), default: PropValue::from_json(&s["default"]) }).collect();
    TypeDef { label: text(v, "label"), kind: text(v, "type"), inputs: sockets(&v["inputs"]), outputs: sockets(&v["outputs"]), props: props(&v["props"]) }
}

/// `path` is "<table>/<type>".
pub fn type_def(path: &str) -> Option<&'static TypeDef> { slot(path).map(|s| s.get().0) }
pub fn type_names(name: &str) -> Vec<&'static str> { let mut v: Vec<&'static str> = table(name).into_iter().flat_map(|t| t.keys().copied()).collect(); v.sort_unstable(); v }
/// A quick hash for tables that only we fill: text and numbers eight bytes at a time.
#[derive(Default)]
pub struct Words(u64);
impl Words { fn mix(&mut self, w: u64) { self.0 = (self.0.rotate_left(23) ^ w).wrapping_mul(0x9e37_79b9_7f4a_7c15); } }
impl Hasher for Words {
    fn write(&mut self, b: &[u8]) { let mut c = b.chunks_exact(8); for w in &mut c { self.mix(u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]])); } let r = c.remainder(); if !r.is_empty() { self.mix(r.iter().fold(r.len() as u64, |a, x| a << 8 | *x as u64)); } }
    fn write_u8(&mut self, _: u8) {}
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 32 }
}
pub fn prop(path: &str, key: &str) -> Option<&'static PropDef> { slot(path)?.get().1.get(key).copied() }
pub fn default_of(path: &str, key: &str) -> Option<&'static PropValue> { prop(path, key).map(|p| &p.default) }

/// " (did you mean 'x'?)", or an empty string.
pub fn suggest(path: &str, key: &str) -> String { type_def(path).and_then(|t| nearest(key, t.props.keys().map(|s| s.as_str()))).map(|s| format!(" (did you mean '{s}'?)")).unwrap_or_default() }
pub fn nearest<'a>(key: &str, among: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let dist = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect(); let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.chars().enumerate() { let mut prev = row[0]; row[0] = i + 1; for j in 0..b.len() { let t = row[j + 1]; row[j + 1] = (prev + (x != b[j]) as usize).min(t + 1).min(row[j] + 1); prev = t; } }
        row[b.len()]
    };
    among.map(|s| (dist(&key.to_lowercase(), &s.to_lowercase()), s)).filter(|(d, _)| *d <= 1 + key.len() / 3).min().map(|x| x.1)
}
