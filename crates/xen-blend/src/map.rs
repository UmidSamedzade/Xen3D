//! Public property names and enum values for the fields of Blender's structs. The table (map.json) was measured by tools/probe.py.
use crate::{arena::{Arena, At}, file::View};
use serde_json::Value as J;
use std::{collections::HashMap, sync::LazyLock};
use xen_core::*;

struct Bit { path: String, i: usize, mask: i64, inv: bool, on: Option<i64>, any: Option<Vec<i64>> }
enum Kind {
    Num { int: bool, k: f64, b: f64 }, Nums(Vec<(String, usize)>), Bool(Bit), Bools(Vec<Bit>),
    Enum { mask: i64, names: HashMap<i64, String>, imperial: HashMap<i64, String> }, EnumText, Flags(Vec<(String, i64)>), Text, Pointer, /// A vertex group by number from 1; read as Int, 0 for none.
    Group, /// Named values only (Cycles' settings, menu sockets).
    Names(HashMap<i64, String>),
}
pub struct Prop { pub name: String, path: String, i: usize, kind: Kind }
impl Prop { pub fn is_group(&self) -> bool { matches!(self.kind, Kind::Group) } }

static MAP: LazyLock<HashMap<String, Vec<Prop>>> = LazyLock::new(|| {
    let j: J = serde_json::from_str(include_str!("map.json")).expect("map.json is checked by the tests");
    let s = |j: &J| j.as_str().unwrap_or("").to_string(); let n = |j: &J| j.as_u64().unwrap_or(0) as usize;
    let names = |j: &J| j.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, s(v)))).collect::<HashMap<i64, String>>();
    let bit = |j: &J| Bit { path: s(&j["f"]), i: n(&j["i"]), mask: j["mask"].as_i64().unwrap_or(-1), inv: !j["inv"].is_null(), on: j["on"].as_i64(), any: j["any"].as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).collect()) };
    j.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v["props"].as_object().into_iter().flatten().map(|(name, p)| {
        let kind = match p["t"].as_str().unwrap_or("") {
            t @ ("f" | "i") => Kind::Num { int: t == "i", k: p["k"].as_f64().unwrap_or(1.0), b: p["b"].as_f64().unwrap_or(0.0) },
            "F" | "I" => Kind::Nums(match p["a"].as_array() { Some(a) => a.iter().map(|x| (s(&x[0]), n(&x[1]))).collect(), None => (0..n(&p["n"])).map(|i| (s(&p["f"]), n(&p["i"]) + i)).collect() }),
            "b" => Kind::Bool(bit(p)), "B" => Kind::Bools(p["a"].as_array().into_iter().flatten().map(bit).collect()),
            "e" if !p["s"].is_null() => Kind::EnumText,
            "e" => Kind::Enum { mask: p["mask"].as_i64().unwrap_or(-1), names: names(&p["e"]), imperial: names(&p["imperial"]) },
            "E" => Kind::Flags(p["e"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0))).collect()),
            "s" => Kind::Text, "p" => Kind::Pointer, "g" => Kind::Group, _ => Kind::Names(names(&p["e"])),
        };
        Prop { name: name.clone(), path: s(&p["f"]), i: n(&p["i"]), kind }
    }).collect())).collect()
});

pub fn props(key: &str) -> &'static [Prop] { MAP.get(key).map(|v| &v[..]).unwrap_or(&[]) }
fn prop(key: &str, name: &str) -> Option<&'static Prop> { props(key).iter().find(|p| p.name == name) }

impl Bit { fn read(&self, v: &View) -> Option<bool> { let r = v.num(&self.path, self.i)? as i64 & self.mask; if let Some(a) = &self.any { return Some(a.contains(&r)); } Some(match self.on { Some(on) => r == on, None => (r != 0) != self.inv }) } }
impl Prop {
    /// Err: the field is there but its value has no name in Blender 5.2. Ok(None): this file's version has no such field.
    pub fn read(&self, v: &View, pointer: &dyn Fn(u64) -> Option<PropValue>) -> std::result::Result<Option<PropValue>, String> {
        Ok(match &self.kind {
            Kind::Num { int, k, b } => v.num(&self.path, self.i).map(|x| if *int { PropValue::Int(((x - b) / k).round() as i64) } else if (*k, *b) == (1.0, 0.0) { PropValue::Float(x) } else { PropValue::Float(((x as f32 - *b as f32) / *k as f32) as f64) }),
            Kind::Nums(at) => at.iter().map(|(p, i)| v.num(p, *i)).collect::<Option<Vec<_>>>().map(PropValue::Floats),
            Kind::Bool(b) => b.read(v).map(PropValue::Bool),
            Kind::Bools(b) => b.iter().map(|b| b.read(v).map(|x| x as u8 as f64)).collect::<Option<Vec<_>>>().map(PropValue::Floats),
            Kind::Enum { mask, names, imperial } => match v.num(&self.path, self.i) {
                None => None,
                Some(0.0) if self.name == "wireframe_color_type" => None, // Never set; Blender shows no name for it either.
                Some(x) => { let r = x as i64 & mask; let i = !imperial.is_empty() && v.int("unit.system") == 2; Some(PropValue::Str(i.then(|| imperial.get(&r)).flatten().or_else(|| names.get(&r)).cloned().ok_or_else(|| format!("{} has the unknown value {r}", self.name))?)) }
            },
            Kind::EnumText => Some(PropValue::Str(v.str(&self.path))).filter(|s| s.as_str() != Some("")),
            Kind::Text => v.has(&self.path).then(|| PropValue::Str(v.str(&self.path))),
            Kind::Flags(f) => v.num(&self.path, self.i).map(|x| PropValue::Strs(f.iter().filter(|(_, m)| x as i64 & m == *m).map(|(n, _)| n.clone()).collect())),
            Kind::Pointer => if v.has(&self.path) { Some(match v.ptr(&self.path) { 0 => PropValue::None, p => pointer(p).unwrap_or(PropValue::None) }) } else { None },
            Kind::Group => v.num(&self.path, self.i).map(|x| PropValue::Int(x as i64)),
            Kind::Names(_) => None,
        })
    }
}

/// What writing a property needs to know: addresses of datablocks, the owner's vertex groups, and whether imperial units are shown.
pub struct Ctx<'a> { pub address: &'a dyn Fn(&PropValue) -> u64, pub groups: &'a [String], pub imperial: bool }
type Done = std::result::Result<(), String>;
impl Bit {
    fn write(&self, w: &mut Arena, a: At, v: bool) -> bool {
        if let Some(any) = &self.any { return w.get(a, &self.path, self.i).is_some_and(|x| any.contains(&(x & self.mask)) == v); }
        let bits = match self.on { Some(on) if v => on, Some(on) => { let x = w.get(a, &self.path, self.i).unwrap_or(on) & self.mask; if x != on { x } else if on == 0 { self.mask } else { 0 } } None => if v != self.inv { self.mask } else { 0 } }; w.bits(a, &self.path, self.i, self.mask, bits)
    }
}
impl Prop {
    pub fn write(&self, w: &mut Arena, a: At, v: &PropValue, c: &Ctx) -> Done {
        let ok = |x: bool| if x { Ok(()) } else { Err(format!("{} has no place in this file", self.name)) }; let wrong = || format!("{} cannot be {v:?}", self.name); let p = &self.path;
        match &self.kind {
            Kind::Num { k, b, .. } => ok(w.num(a, p, self.i, v.as_f64().ok_or_else(wrong)? * k + b)),
            Kind::Nums(at) => { let f = v.as_floats().ok_or_else(wrong)?; let mut good = true; for ((p, i), x) in at.iter().zip(f) { good &= w.num(a, p, *i, *x); } ok(good) }
            Kind::Bool(b) => ok(b.write(w, a, v.as_bool().ok_or_else(wrong)?)),
            Kind::Bools(l) => { let f = v.as_floats().ok_or_else(wrong)?; let mut good = true; for (b, x) in l.iter().zip(f) { good &= b.write(w, a, *x != 0.0); } ok(good) }
            Kind::Enum { mask, names, imperial } => { let s = v.as_str().ok_or_else(wrong)?; let find = |m: &HashMap<i64, String>| m.iter().filter(|(_, n)| *n == s).map(|x| *x.0).min(); let x = c.imperial.then(|| find(imperial)).flatten().or_else(|| find(names)).ok_or_else(wrong)?; ok(if *mask == -1 { w.num(a, p, self.i, x as f64) } else { w.bits(a, p, self.i, *mask, x) }) }
            Kind::EnumText | Kind::Text => { let s = v.as_str().ok_or_else(wrong)?; if !w.has(a, p) { ok(s.is_empty()) } else if w.str(a, p, s) { Ok(()) } else { Err(format!("{} is too long and was cut", self.name)) } }
            Kind::Flags(l) => { let s: Vec<&str> = match v { PropValue::Strs(s) => s.iter().map(|s| s.as_str()).collect(), PropValue::Str(s) => vec![s], _ => return Err(wrong()) }; let (mut mask, mut x) = (0, 0); for (n, m) in l { mask |= m; if s.contains(&n.as_str()) { x |= m; } } ok(w.bits(a, p, self.i, mask, x)) }
            Kind::Pointer => { let x = if *v == PropValue::None { 0 } else { (c.address)(v) }; if x == 0 && *v != PropValue::None { return Err(format!("{} names something that is not in the file", self.name)); } ok(w.ptr(a, p, x)) }
            Kind::Group => { let i = v.as_str().and_then(|s| c.groups.iter().position(|g| g == s)).map_or(0, |i| i + 1); ok(w.num(a, p, self.i, i as f64)) }
            Kind::Names(_) => Ok(()),
        }
    }
}
/// The number behind an enum's name; None for an unknown one.
pub fn value_of(key: &str, prop_name: &str, name: &str) -> Option<i64> {
    match prop(key, prop_name).map(|p| &p.kind)? { Kind::Enum { names, .. } | Kind::Names(names) => names.iter().filter(|(_, n)| *n == name).map(|x| *x.0).min(), _ => None }
}
pub fn write_one(w: &mut Arena, a: At, key: &str, name: &str, v: impl Into<PropValue>) { if let Some(p) = prop(key, name) { let r = p.write(w, a, &v.into(), &Ctx { address: &|_| 0, groups: &[], imperial: false }); debug_assert!(r.is_ok(), "{key}.{name}: {r:?}"); } else { debug_assert!(false, "{key}.{name} is not mapped"); } }

/// An enum field of a datablock part, e.g. ("Keyframe", "interpolation"); "" when the number has no name.
pub fn name_of(key: &str, prop_name: &str, raw: i64) -> &'static str {
    match prop(key, prop_name).map(|p| &p.kind) { Some(Kind::Enum { mask, names, .. }) => names.get(&(raw & mask)).map(|s| s.as_str()).unwrap_or(""), Some(Kind::Names(n)) => n.get(&raw).map(|s| s.as_str()).unwrap_or(""), _ => "" }
}
pub fn text(v: &View, part: &str, name: &str) -> String { prop(&format!("parts/{part}"), name).and_then(|p| p.read(v, &|_| None).ok().flatten()).and_then(|x| x.as_str().map(String::from)).unwrap_or_default() }
pub fn flag(v: &View, part: &str, name: &str) -> bool { prop(&format!("parts/{part}"), name).and_then(|p| p.read(v, &|_| None).ok().flatten()).and_then(|x| x.as_bool()).unwrap_or(false) }

#[cfg(test)]
mod tests {
    #[test]
    fn every_mapped_property_exists_in_the_schema() {
        let mut bad = vec![];
        for (k, v) in super::MAP.iter() {
            if xen_core::schema::type_def(k.split('#').next().unwrap()).is_none() { if !k.starts_with("parts/") { bad.push(k.clone()); } continue; }
            for p in v { if !p.name.starts_with("menu:") && xen_core::schema::prop(k.split('#').next().unwrap(), &p.name).is_none() { bad.push(format!("{k}.{}", p.name)); } }
        }
        assert!(bad.is_empty(), "{bad:?}"); assert!(super::MAP.values().map(|v| v.len()).sum::<usize>() > 3800);
    }
}
