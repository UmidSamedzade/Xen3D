//! From layers to one tree: sublayers, references, payloads, inherits, variants. Stronger opinions win property by property.
use super::*;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc};

/// File names in it are whole: a path, or "archive.usdz[member]".
#[derive(Default)]
pub struct Stage { pub meta: Meta, pub kids: Vec<Prim>, pub notes: Vec<String> }
#[derive(Default)]
struct Loader { layers: HashMap<String, Arc<Layer>>, zips: HashMap<PathBuf, Arc<Vec<(String, Vec<u8>)>>>, notes: Vec<String>, left: u32 }

fn inner(p: &str) -> Option<(&str, &str)> { p.strip_suffix(']')?.split_once('[') }
/// A name written in the layer `from`, as a whole one.
fn anchor(from: &str, name: &str) -> String {
    if name.is_empty() { return String::new(); }
    let clean = |s: &str| { let mut o: Vec<&str> = vec![]; for p in s.split('/') { match p { "." => {} ".." if o.last().is_some_and(|x| *x != ".." && !x.is_empty()) => { o.pop(); } p => o.push(p) } } o.join("/") };
    if let Some((z, m)) = inner(from) { let d = m.rfind('/').map_or("", |i| &m[..i + 1]); return format!("{z}[{}]", clean(&format!("{d}{name}"))); }
    if Path::new(name).is_absolute() || name.contains("://") { return name.replace('\\', "/"); } let d = from.rfind('/').map_or("", |i| &from[..i + 1]); clean(&format!("{d}{}", name.replace('\\', "/")))
}
/// The bytes a whole name stands for.
pub fn bytes(name: &str) -> Result<Vec<u8>> {
    match inner(name) { Some((z, m)) => { let l = crate::zip::read(&std::fs::read(z).map_err(|e| XenError::file(z, e))?)?; l.into_iter().find(|x| x.0 == m).map(|x| x.1).ok_or_else(|| XenError::not_found(format!("'{m}' in {z}"))) } None => std::fs::read(name).map_err(|e| XenError::file(name, e)) }
}
impl Loader {
    fn layer(&mut self, name: &str) -> Result<Arc<Layer>> {
        if let Some(l) = self.layers.get(name) { return Ok(l.clone()); }
        let mut l = if name.to_lowercase().ends_with(".usdz") {
            let p = PathBuf::from(name); let z = match self.zips.get(&p) { Some(z) => z.clone(), None => { let z = Arc::new(crate::zip::read(&std::fs::read(&p).map_err(|e| XenError::file(&p, e))?)?); self.zips.insert(p, z.clone()); z } };
            let first = z.iter().find(|m| m.0.contains(".usd")).ok_or_else(|| bad("the archive has no layer"))?.0.clone(); let l = self.layer(&format!("{name}[{first}]"))?; self.layers.insert(name.into(), l.clone()); return Ok(l);
        } else if let Some((z, m)) = inner(name) { let z = self.zips.get(Path::new(z)).cloned().ok_or_else(|| bad("an archive in an archive"))?; let d = &z.iter().find(|x| x.0 == m).ok_or_else(|| XenError::not_found(format!("'{m}' in the archive")))?.1; read(d)? }
        else { read(&std::fs::read(name).map_err(|e| XenError::file(name, e))?).map_err(|e| XenError::file(name, e))? };
        for p in &mut l.kids { whole(p, name); }
        // Sublayers lie under this one, the first on top.
        if let Some(Val::Assets(s) | Val::Texts(s)) = l.meta.get("subLayers").cloned() {
            for s in s { let n = anchor(name, &s); self.left = self.left.checked_sub(1).ok_or_else(|| bad("its layers loop"))?; match self.layer(&n) { Ok(w) => { for (k, v) in &w.meta { if !l.meta.contains_key(k) && k != "subLayers" { l.meta.insert(k.clone(), v.clone()); } } l.kids = merge(std::mem::take(&mut l.kids), w.kids.clone()); } Err(e) => self.notes.push(format!("a sublayer is missing: {e}")) } }
        }
        let l = Arc::new(l); self.layers.insert(name.into(), l.clone()); Ok(l)
    }
    /// `pick`: variants chosen by what refers to this prim.
    fn compose(&mut self, layer: &str, root: &Layer, p: &Prim, path: &str, pick: &IndexMap<String, String>) -> Result<Prim> {
        self.left = self.left.checked_sub(1).ok_or_else(|| bad("its references loop"))?; let mut o = Prim { kids: vec![], variants: IndexMap::new(), ..p.clone() };
        let mut chosen = pick.clone(); if let Some(Val::Names(n)) = p.meta.get("variantSelection") { for (k, v) in n { chosen.entry(k.clone()).or_insert_with(|| v.clone()); } }
        for k in &p.kids { let k2 = self.compose(layer, root, k, &format!("{path}/{}", k.name), &IndexMap::new())?; o.kids.push(k2); }
        let mut weak: Vec<Prim> = vec![];
        for k in ["inheritPaths", "specializes"] { if let Some(Val::PathOp(l)) = p.meta.get(k) { for t in l.all() { if let Some(q) = find(&root.kids, &t) && !path.starts_with(&t) { let mut c = self.compose(layer, root, q, &t, &chosen)?; moved(&mut c, &t, path); if k == "inheritPaths" { weak.insert(0, c); } else { weak.push(c); } } } } }
        for (set, v) in &p.variants { let name = chosen.get(set).or_else(|| v.keys().next().filter(|_| v.len() == 1)); if let Some(x) = name.and_then(|n| v.get(n)) { let mut c = self.compose(layer, root, x, path, &chosen)?; c.name = p.name.clone(); c.spec = p.spec; weak.push(c); } }
        for k in ["references", "payload"] {
            let Some(Val::RefOp(l)) = p.meta.get(k) else { continue };
            for r in l.all() {
                let (name, other) = if r.asset.is_empty() { (layer.to_string(), None) } else { match self.layer(&r.asset) { Ok(l) => (r.asset.clone(), Some(l)), Err(e) => { self.notes.push(format!("{path}: a reference is missing: {e}")); continue; } } }; let from: &Layer = other.as_deref().unwrap_or(root);
                let at = if !r.path.is_empty() { r.path.clone() } else { match from.meta.get("defaultPrim").and_then(|v| v.text()).map(|t| if t.starts_with('/') { t.to_string() } else { format!("/{t}") }).or_else(|| from.kids.first().map(|k| format!("/{}", k.name))) { Some(p) => p, None => continue } };
                let Some(q) = find(&from.kids, &at) else { self.notes.push(format!("{path}: it refers to {at}, which is missing")); continue }; let mut c = self.compose(&name, from, q, &at, &chosen)?; moved(&mut c, &at, path); if r.offset != 0.0 || r.scale != 1.0 { shifted(&mut c, r.offset, r.scale); } weak.push(c);
            }
        }
        for w in weak { o = over(o, w); } o.name = p.name.clone(); Ok(o)
    }
}
fn each(p: &mut Prim, f: &mut dyn FnMut(&mut Prim)) { f(p); for k in &mut p.kids { each(k, f); } for v in p.variants.values_mut().flat_map(|v| v.values_mut()) { each(v, f); } }
fn whole(p: &mut Prim, layer: &str) {
    each(p, &mut |p| { for v in p.props.values_mut() { for v in v.value.iter_mut().chain(v.samples.iter_mut().map(|s| &mut s.1)) { match v { Val::Asset(a) => *a = anchor(layer, a), Val::Assets(a) => for a in a { *a = anchor(layer, a); }, _ => {} } } } for k in ["references", "payload"] { if let Some(Val::RefOp(l)) = p.meta.get_mut(k) { for r in l.explicit.iter_mut().flatten().chain(&mut l.prepend).chain(&mut l.append) { r.asset = anchor(layer, &r.asset); } } } });
}
/// Paths to the inside of a referenced prim lead to where it stands now.
fn moved(p: &mut Prim, from: &str, to: &str) { if from == to { return; } let turn = |s: &mut String| if let Some(r) = s.strip_prefix(from) && (r.is_empty() || r.starts_with(['/', '.'])) { *s = format!("{to}{r}"); }; each(p, &mut |p| for v in p.props.values_mut() { if let Some(l) = &mut v.targets { l.explicit.iter_mut().flatten().chain(&mut l.prepend).chain(&mut l.append).chain(&mut l.delete).for_each(turn); } }); }
fn shifted(p: &mut Prim, offset: f64, scale: f64) { each(p, &mut |p| for v in p.props.values_mut() { for s in &mut v.samples { s.0 = s.0 * scale + offset; } }); }
pub fn find<'a>(kids: &'a [Prim], path: &str) -> Option<&'a Prim> { let mut l = kids; let mut o = None; for n in path.trim_start_matches('/').split('/') { let p = l.iter().find(|k| k.name == n)?; o = Some(p); l = &p.kids; } o }
/// `a`'s opinions over `b`'s.
fn over(mut a: Prim, b: Prim) -> Prim {
    if a.ty.is_empty() { a.ty = b.ty; } if a.spec == Spec::Over { a.spec = b.spec; }
    for (k, v) in b.meta { match (a.meta.get_mut(&k), v) { (Some(Val::TokenOp(x)), Val::TokenOp(y)) => *x = x.over(&y), (Some(Val::Dict(x)), Val::Dict(y)) => for (k, v) in y { x.entry(k).or_insert(v); }, (Some(_), _) => {} (None, v) => { a.meta.insert(k, v); } } }
    for (k, v) in b.props { match a.props.get_mut(&k) { Some(x) => { if x.ty.is_empty() { x.ty = v.ty; } if x.value.is_none() && x.samples.is_empty() { x.value = v.value; x.samples = v.samples; } else if x.value.is_none() { x.value = v.value; } x.targets = match (x.targets.take(), v.targets) { (Some(p), Some(q)) => Some(p.over(&q)), (p, q) => p.or(q) }; for (k, m) in v.meta { x.meta.entry(k).or_insert(m); } } None => { a.props.insert(k, v); } } }
    a.kids = merge(a.kids, b.kids); for (s, v) in b.variants { let e = a.variants.entry(s).or_default(); for (n, p) in v { match e.shift_remove(&n) { Some(q) => { e.insert(n, over(q, p)); } None => { e.insert(n, p); } } } } a
}
fn merge(strong: Vec<Prim>, weak: Vec<Prim>) -> Vec<Prim> {
    if weak.is_empty() { return strong; } let mut s: IndexMap<String, Prim> = strong.into_iter().map(|p| (p.name.clone(), p)).collect(); let mut o: Vec<Prim> = Vec::with_capacity(s.len() + weak.len());
    for w in weak { match s.shift_remove(&w.name) { Some(p) => o.push(over(p, w)), None => o.push(w) } } o.extend(s.into_values()); o
}
pub fn open(path: &Path) -> Result<Stage> {
    let name = std::path::absolute(path).map_err(|e| XenError::file(path, e))?.to_string_lossy().replace('\\', "/"); let mut l = Loader { left: 4_000_000, ..Default::default() }; let layer = l.layer(&name)?; let base = if name.to_lowercase().ends_with(".usdz") { l.layers.iter().find(|x| x.0.starts_with(&format!("{name}[")) && Arc::ptr_eq(x.1, &layer)).map(|x| x.0.clone()).unwrap_or(name) } else { name };
    let mut kids = vec![]; for p in &layer.kids { if p.spec == Spec::Class { continue; } kids.push(l.compose(&base, &layer, p, &format!("/{}", p.name), &IndexMap::new())?); } Ok(Stage { meta: layer.meta.clone(), kids, notes: l.notes })
}
