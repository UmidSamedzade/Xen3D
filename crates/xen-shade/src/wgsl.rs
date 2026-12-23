//! Programs as WGSL.
use crate::{generated::{Fn, DEFS}, ir::{Ask, Code}, program::Program, rt::Ty, types::flag};
use bytemuck::{Pod, Zeroable};
use std::{collections::{HashMap, HashSet}, fmt::Write, sync::OnceLock};
use xen_core::{Result, XenError};

macro_rules! library { ($($f:literal)*) => {
    /// Names of the library's source files, in order, and their text.
    #[doc(hidden)] pub const LIBRARY_FILES: &[&str] = &[$($f),*];
    #[doc(hidden)] pub const LIBRARY: &[&str] = &[$(include_str!(concat!("../wgsl/", $f))),*];
} }
library! { "types.wgsl" "tables.wgsl" "math.wgsl" "noise.wgsl" "texture.wgsl" "nodes.wgsl" "sky.wgsl" "bsdf.wgsl" "closure.wgsl" "volume.wgsl" "tiling.wgsl" }

/// Which function a program runs and where its data, textures, attributes and objects start; hand it to `xen_eval`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct Entry { pub function: u32, /// data, texture, attribute, object
    pub bases: [u32; 4] }
/// WGSL for a set of programs. Numbers, colours and ramps are read from `wgsl_data`, so changing them leaves the text as it was, and
/// programs of the same structure share a function. `nodes` and `bsdf` each stand alone after `WGSL_TYPES` and the host functions
/// below, for shaders that need only one; for both in one module use `wgsl`. `bsdf` does not depend on the programs.
#[derive(Clone, Debug)]
pub struct Shader { pub nodes: String, pub bsdf: String, pub programs: Vec<Entry> }
pub fn shader(p: &[&Program]) -> Result<Shader> { let (code, programs) = emit(p)?; Ok(Shader { nodes: prune(&code, &["xen_eval"]), bsdf: bsdf_wgsl(u64::MAX), programs }) }
/// The node code of the marked programs only, with the library functions `more` besides. It takes the same `Shader::programs` as that of all.
pub fn part_wgsl(p: &[&Program], keep: &[bool], more: &[&str]) -> Result<String> {
    let (code, entries) = emit(p)?; let used: HashSet<u32> = entries.iter().zip(keep).filter(|x| *x.1).map(|x| x.0.function).collect(); let mut roots = vec!["xen_eval"]; roots.extend(more);
    let code: String = code.split_inclusive('\n').filter(|l| l.strip_prefix("    case ").and_then(|l| l.split_once("u: { xen_program_")).and_then(|x| x.0.parse().ok()).is_none_or(|k| used.contains(&k))).collect(); Ok(prune(&code, &roots))
}

/// The node code and the BSDFs in one module:
/// `fn xen_eval(function: u32, bases: vec4<u32>, hit: ptr<function, Hit>, out: ptr<function, Closures>)` (see `Shader::programs`).
/// Put `WGSL_TYPES` before it, and define these yourself (each means what the `Host` method of the same name does; `i` counts through
/// all programs' tables in order, see `wgsl_bases`):
/// ```wgsl
/// fn xen_data(i: u32) -> f32                                  // reads `wgsl_data(p)[i]`, bound as a storage buffer
/// fn xen_attribute(hit: ptr<function, Hit>, i: u32, offset: vec2<f32>) -> vec4<f32>
/// fn xen_texture(i: u32, uv: vec2<f32>) -> vec4<f32>
/// fn xen_object(hit: ptr<function, Hit>) -> ObjectInfo
/// fn xen_other_object(i: u32) -> ObjectInfo
/// fn xen_camera() -> CameraInfo
/// fn xen_ao(hit: ptr<function, Hit>, normal: vec3<f32>, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32
/// fn xen_bevel(hit: ptr<function, Hit>, radius: f32, samples: u32) -> vec3<f32>
/// fn xen_wireframe(hit: ptr<function, Hit>, size: f32, pixels: bool, offset: vec2<f32>) -> bool
/// ```
/// The BSDFs need only `xen_data`: `xen_bsdf_eval(c: ptr<function, Closure>, hit, n, wo) -> BsdfEval`,
/// `xen_bsdf_sample(c, hit, n, rand) -> BsdfSample`, `xen_bsdf_albedo(c, hit, reflection, transmission) -> vec3<f32>`,
/// `xen_bsdf_eval_all(cl: ptr<function, Closures>, hit, wo, skip) -> BsdfEval` and `xen_bsdf_sample_all(cl, hit, rand) -> BsdfSample`.
pub fn wgsl(p: &[&Program]) -> Result<String> { let (code, _) = emit(p)?; let mut r = vec!["xen_eval"]; r.extend(BSDF); let kinds = p.iter().fold(0, |k, p| k | p.info.kinds); Ok(prune_with(&code, &r, kinds)) }
const BSDF: [&str; 5] = ["xen_bsdf_eval", "xen_bsdf_sample", "xen_bsdf_albedo", "xen_bsdf_eval_all", "xen_bsdf_sample_all"];
/// The BSDFs alone, with only the lobes in `kinds` (bit k: `kind` k; see `Info::kinds`). Others evaluate to nothing.
pub fn bsdf_wgsl(kinds: u64) -> String { prune_with("", &BSDF, kinds) }

/// The library functions named by `roots` with all they need, independent of any program (e.g. `c_principled(out, hit, ...)`,
/// whose first two parameters stay `out` and `hit` and whose others are f32, vec3<f32> or u32).
pub fn library_wgsl(roots: &[&str]) -> String { prune("", roots) }

/// Contents of the buffer behind `xen_data`: BSDF tables first, then each program's constants, ramps and curves.
pub fn wgsl_data(p: &[&Program]) -> Vec<f32> { let mut o = crate::tables::all().to_vec(); for q in p { o.extend(&q.block.consts); o.extend(&q.data); } o }

/// Where program k's textures, attributes and objects start in the numbering the WGSL uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bases { pub texture: u32, pub attribute: u32, pub object: u32 }
pub fn wgsl_bases(p: &[&Program]) -> Vec<Bases> {
    p.iter().scan(Bases::default(), |b, q| { let r = *b; b.texture += q.textures.len() as u32; b.attribute += q.attributes.len() as u32; b.object += q.objects.len() as u32; Some(r) }).collect()
}

/// A top-level declaration of the library: its name and text, and the names it mentions.
struct Item { name: String, text: String, uses: HashSet<String> }
fn words(s: &str) -> HashSet<String> { s.lines().flat_map(|l| l.split("//").next().unwrap_or("").split(|c: char| !c.is_ascii_alphanumeric() && c != '_')).filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')).map(String::from).collect() }
fn items(text: &str) -> Vec<Item> {
    let (mut out, mut now, mut depth) = (vec![], String::new(), 0i32);
    for l in text.lines() {
        let code = l.split("//").next().unwrap_or("").trim_end(); if code.is_empty() { continue; } now.push_str(code); now.push('\n'); depth += code.matches(['{', '(']).count() as i32 - code.matches(['}', ')']).count() as i32;
        if depth == 0 && code.ends_with(['}', ';']) { let mut w = now.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()); let (_, name) = (w.next(), w.next().unwrap_or("")); out.push(Item { name: name.into(), uses: words(&now), text: std::mem::take(&mut now) }); }
    }
    out
}
fn library() -> &'static [Item] { static L: OnceLock<Vec<Item>> = OnceLock::new(); L.get_or_init(|| LIBRARY[1..].iter().flat_map(|t| items(t)).collect()) }
/// Leaves out the `case`s of lobes nobody makes.
fn without_cases(text: &str, kinds: u64) -> String {
    let (mut o, mut keep) = (String::new(), true);
    for l in text.lines() {
        // The albedo function picks by `if`.
        let only: u64 = if l.starts_with("  if (is_microfacet(k))") { 0x3fc00 } else if l.starts_with("  if (k == K_CHIANG)") { 1 << 22 } else if l.starts_with("  if (k == K_HUANG)") { 1 << 23 } else { u64::MAX }; if only != u64::MAX { if kinds & only != 0 { o.push_str(l); o.push('\n'); } continue; }
        if let Some(c) = l.strip_prefix("    case ") { keep = c.split(':').next().unwrap_or("").split(',').filter_map(|k| k.trim().trim_end_matches('u').parse::<u32>().ok()).any(|k| kinds >> k & 1 == 1); }
        else if l.starts_with("    default") || l.starts_with("  }") { keep = true; }
        if keep { o.push_str(l); o.push('\n'); }
    }
    o
}
fn prune(code: &str, roots: &[&str]) -> String { prune_with(code, roots, u64::MAX) }
/// `code` and the library declarations that `roots` lead to.
fn prune_with(code: &str, roots: &[&str], kinds: u64) -> String {
    let mut all = items(code); for i in library() { let cut = matches!(i.name.as_str(), "xen_bsdf_eval" | "xen_bsdf_sample" | "xen_bsdf_albedo"); let text = if cut && kinds != u64::MAX { without_cases(&i.text, kinds) } else { i.text.clone() }; all.push(Item { name: i.name.clone(), uses: if cut { words(&text) } else { i.uses.clone() }, text }); }
    all.push(Item { name: "xen_side".into(), uses: HashSet::new(), text: format!("fn xen_side(hit: ptr<function, Hit>) -> f32 {{ return select(1.0, -1.0, ((*hit).flags & {}u) != 0u); }}\n", flag::BACKFACING) });
    all.push(Item { name: "xen_ramp".into(), uses: HashSet::new(), text: "fn xen_ramp(i: u32) -> f32 { return xen_data(i); }\n".into() });
    let at: HashMap<&str, usize> = all.iter().enumerate().map(|(i, x)| (x.name.as_str(), i)).collect(); let mut seen = vec![false; all.len()]; let mut todo: Vec<usize> = roots.iter().filter_map(|r| at.get(r).copied()).collect();
    while let Some(i) = todo.pop() { if std::mem::replace(&mut seen[i], true) { continue; } todo.extend(all[i].uses.iter().filter_map(|w| at.get(w.as_str()).copied())); }
    all.iter().zip(seen).filter(|(_, s)| *s).map(|(i, _)| i.text.as_str()).collect()
}

/// Which argument of a function is a place in the program's own data.
fn data_argument(f: Fn) -> Option<usize> { match f { Fn::ColorRamp | Fn::SkyPreetham | Fn::SkyNishita => Some(1), Fn::Curves | Fn::FloatCurve => Some(4), Fn::Ies => Some(2), _ => None } }
fn emit(p: &[&Program]) -> Result<(String, Vec<Entry>)> {
    let (mut known, mut code, mut entries, mut at) = (HashMap::<String, u32>::new(), String::new(), vec![], crate::tables::all().len() as u32);
    for (q, b) in p.iter().zip(wgsl_bases(p)) {
        let text = body(q)?; let n = known.len() as u32; let function = *known.entry(text).or_insert_with_key(|t| { let _ = write!(code, "fn xen_program_{n}(b: vec4<u32>, hit: ptr<function, Hit>, out: ptr<function, Closures>) {{\n{t}}}\n"); n });
        entries.push(Entry { function, bases: [at, b.texture, b.attribute, b.object] }); at += (q.block.consts.len() + q.data.len()) as u32;
    }
    code.push_str("fn xen_eval(function: u32, bases: vec4<u32>, hit: ptr<function, Hit>, out: ptr<function, Closures>) {\n  (*out).emission = vec3<f32>(0.0); (*out).count = 0u; (*out).transparent = vec3<f32>(0.0); (*out).flags = 0u; (*out).holdout = vec3<f32>(0.0); (*out).normal = (*hit).normal;\n  switch (function) {\n");
    for i in 0..known.len() { let _ = writeln!(code, "    case {i}u: {{ xen_program_{i}(bases, hit, out); }}"); } code.push_str("    default: {}\n  }\n}\n"); Ok((code, entries))
}
/// The places a register range is filled from, as one expression.
fn join(r: &[String]) -> String {
    if r.len() == 1 { return r[0].clone(); }
    let split: Option<Vec<(&str, &str)>> = r.iter().map(|s| s.rsplit_once('.').filter(|(_, c)| c.len() == 1 && "xyzw".contains(c))).collect();
    if let Some(s) = split && s.iter().all(|x| x.0 == s[0].0) { return format!("{}.{}", s[0].0, s.iter().map(|x| x.1).collect::<String>()); }
    format!("vec{}<f32>({})", r.len(), r.join(", "))
}
fn body(p: &Program) -> Result<String> {
    let (b, nc) = (&p.block, p.block.consts.len()); let mut reg: Vec<String> = (0..b.registers as usize).map(|i| if i < nc { format!("k{i}") } else { String::new() }).collect(); let mut o = String::new(); let mut fetched = HashSet::new();
    let _ = writeln!(o, "  (*hit).flags = ((*hit).flags & {}u) | {}u;", !flag::BUMP_CORRECTION, if p.info.bump_correction { flag::BUMP_CORRECTION } else { 0 });
    for i in 0..nc { let _ = writeln!(o, "  let k{i} = xen_data(b.x + {i}u);"); }
    let lit = |b: u32| { let f = f32::from_bits(b); if f == 0.0 { "0.0".to_string() } else { format!("{f:?}") } };
    for (n, op) in b.ops.iter().enumerate() {
        let a = &b.args[op.at as usize..]; let mut fields: Vec<(&str, usize)> = vec![];
        let read = |i: usize, w: usize| -> Result<String> { let r = reg.get(a[i] as usize..a[i] as usize + w).ok_or_else(|| XenError::invalid("damaged shader program"))?; Ok(join(r)) };
        let expr = match op.code {
            Code::Fn(f) => {
                let d = &DEFS[f as usize]; let mut args: Vec<String> = if op.code.effect() { vec!["out".into(), "hit".into()] } else { vec![] };
                for (i, t) in d.args.iter().enumerate() { args.push(match t { Ty::U if data_argument(f) == Some(i) => format!("b.x + {}u", a[i] as usize + nc), Ty::U => format!("{}u", a[i]), Ty::I => format!("{}i", a[i] as i32), Ty::B => (a[i] != 0).to_string(), t => read(i, t.width())? }); }
                fields.extend(d.ret.iter().map(|(n, t)| (*n, t.width()))); format!("{}({})", d.name, args.join(", "))
            }
            Code::Ask(q) => {
                let h = |f: &str| format!("(*hit).{f}"); let off = |i: usize| format!("vec2<f32>({}, {})", lit(a[i]), lit(a[i + 1])); let zero = |i: usize| a[i] == 0 && a[i + 1] == 0;
                let mut whole = |name: &str, call: &str| { if fetched.insert(name.to_string()) { let _ = writeln!(o, "  let {name} = {call};"); } }; fields.extend(q.ret());
                match q {
                    Ask::Position => if zero(0) { h("position") } else { format!("(*hit).position + (*hit).dpdx * {} + (*hit).dpdy * {}", lit(a[0]), lit(a[1])) },
                    Ask::Normal => h("normal"), Ask::Ng => h("ng"), Ask::Incoming => h("incoming"), Ask::Dpdu => h("dpdu"), Ask::Dpdv => h("dpdv"), Ask::Dpdx => h("dpdx"), Ask::Dpdy => h("dpdy"), Ask::RayLength => h("ray_length"), Ask::Flags => "f32((*hit).flags)".into(),
                    Ask::RayDepth => "f32((*hit).ray_depth)".into(), Ask::DiffuseDepth => "f32((*hit).diffuse_depth)".into(), Ask::GlossyDepth => "f32((*hit).glossy_depth)".into(), Ask::TransparentDepth => "f32((*hit).transparent_depth)".into(), Ask::TransmissionDepth => "f32((*hit).transmission_depth)".into(),
                    Ask::Uv => if zero(0) { "vec2<f32>((*hit).u, (*hit).v)".into() } else { format!("vec2<f32>((*hit).u, (*hit).v) + xen_shift_uv((*hit).dpdu, (*hit).dpdv, (*hit).dpdx * {} + (*hit).dpdy * {}) * xen_side(hit)", lit(a[0]), lit(a[1])) },
                    Ask::Attribute => if zero(1) { format!("xen_attribute(hit, b.z + {}u, vec2<f32>(0.0))", a[0]) } else { format!("xen_attribute(hit, b.z + {}u, {} * xen_side(hit))", a[0], off(1)) }, Ask::Texture => format!("xen_texture(b.y + {}u, {})", a[0], read(1, 2)?),
                    Ask::ToWorld => { whole("object", "xen_object(hit)"); "transpose(object.to_world)".into() } Ask::ToObject => { whole("object", "xen_object(hit)"); "transpose(object.to_object)".into() } Ask::ObjectProps => { whole("object", "xen_object(hit)"); "vec2<f32>(object.index, object.random)".into() }
                    Ask::OtherToObject => format!("transpose(xen_other_object(b.w + {}u).to_object)", a[0]),
                    Ask::ToCamera => { whole("camera", "xen_camera()"); "transpose(camera.to_camera)".into() } Ask::CameraToWorld => { whole("camera", "xen_camera()"); "transpose(camera.to_world)".into() } Ask::ToWindow => { whole("camera", "xen_camera()"); "transpose(camera.to_window)".into() }
                    Ask::Ao => format!("xen_ao(hit, {}, {}, {}u, {}, {})", read(0, 3)?, read(1, 1)?, a[2], a[3] != 0, a[4] != 0), Ask::Bevel => format!("xen_bevel(hit, {}, {}u)", read(0, 1)?, a[1]),
                    Ask::Wireframe => format!("select(0.0, 1.0, xen_wireframe(hit, {}, {}, {}))", read(0, 1)?, a[1] != 0, off(2)), Ask::Raycast => return Err(xen_core::XenError::unsupported(format!("the Raycast node on the GPU ({})", p.name))), Ask::SetNormal => format!("(*out).normal = {}", read(0, 3)?),
                }
            }
        };
        if op.code.effect() { let _ = writeln!(o, "  {expr};"); continue; } let _ = writeln!(o, "  let v{n} = {expr};"); let mut r = op.to as usize;
        for (k, (name, w)) in fields.iter().enumerate() {
            let whole = match op.code {
                Code::Ask(Ask::ObjectProps) => if k == 0 { "object.color".into() } else { format!("v{n}.{}", ["x", "y"][k - 1]) },
                Code::Ask(Ask::ToWorld | Ask::ToObject | Ask::OtherToObject | Ask::ToCamera | Ask::CameraToWorld) => format!("v{n}[{k}]"), Code::Ask(Ask::ToWindow) => format!("v{n}[{}]", [0, 1, 3][k]), _ => if name.is_empty() { format!("v{n}") } else { format!("v{n}.{name}") },
            };
            for c in 0..*w { reg[r] = if *w == 1 { whole.clone() } else { format!("{whole}.{}", ["x", "y", "z", "w"][c]) }; r += 1; }
        }
    }
    Ok(o)
}
