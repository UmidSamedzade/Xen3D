//! The Principled BSDF gets a kernel of its own.
//!
//! Drivers inline every call, and its set-up costs about four seconds of compile time each. So the scene's kernel only writes down the
//! arguments, and one kernel that is the same for all scenes, and so comes from the disk cache, turns them into closures. Arguments that
//! are constants of the material are not written at all: a table made here tells the kernel where to read each number.
//!
//! A record: the call's table, where the program's constants start, the record's length, then the numbers that vary. A table entry's top two bits say what the
//! rest is: 0 a number of the record, 1 a constant of the program, 2 a place in the table's buffer, 3 the hit's normal (0 to 2).
use std::sync::OnceLock;
use xen_core::{Result, XenError};

const NAME: &str = "fn c_principled(";
#[derive(Clone, Copy, PartialEq)]
enum Kind { F, V, U }
/// The parameters after `out` and `hit`.
struct Split { params: Vec<Kind> }

/// Start and end of a top-level function in `code`: from its `fn` to after its closing brace.
fn function(code: &str, name: &str) -> Option<(usize, usize)> { let a = code.find(name)?; Some((a, a + code[a..].find("\n}")? + 2)) }
fn library() -> &'static str { static L: OnceLock<String> = OnceLock::new(); L.get_or_init(|| xen_shade::wgsl::library_wgsl(&["c_principled"])) }
/// Splits at commas outside brackets.
fn arguments(s: &str) -> Vec<&str> { let (mut v, mut depth, mut from) = (vec![], 0, 0); for (i, c) in s.char_indices() { match c { '(' | '<' | '[' => depth += 1, ')' | '>' | ']' => depth -= 1, ',' if depth == 0 => { v.push(s[from..i].trim()); from = i + 1; } _ => {} } } if !s[from..].trim().is_empty() { v.push(s[from..].trim()); } v }

fn split() -> Result<&'static Split> {
    static S: OnceLock<Option<Split>> = OnceLock::new();
    S.get_or_init(|| {
        let code = library(); let (a, _) = function(code, NAME)?; let open = a + NAME.len(); let list = &code[open..open + code[open..].find(") {")?];
        let params = arguments(list).into_iter().skip(2).map(|p| match p.split_once(':')?.1.trim() { "f32" => Some(Kind::F), "u32" => Some(Kind::U), "vec3<f32>" => Some(Kind::V), _ => None }).collect::<Option<Vec<_>>>()?; Some(Split { params })
    }).as_ref().ok_or_else(|| XenError::unsupported("this version of xen-shade's Principled BSDF on the GPU"))
}

/// Closures are written straight to the storage buffer instead of a local array, and only when `closure_keep` is on.
fn to_buffer(code: &str) -> String { code.replace("(*out).list[i] = c;", "if (closure_keep) { lobes[closure_at + (i) * P.slots] = c; }").replace("let n = min((*out).count, XEN_MAX_CLOSURES);", "let n = select(0u, min((*out).count, XEN_MAX_CLOSURES), closure_keep);").replace("(*out).list[", "lobes[closure_at + P.slots * ").replace("XEN_MAX_CLOSURES", "P.lobes") }
/// The same for volume programs: phase functions go behind those of other volumes at the same point, and what they scatter is summed.
pub fn phases(code: &str) -> String { if code.is_empty() { return String::new(); } code.replace("(*out).list[i] = c;", "fog_sum += c.weight; if (closure_keep && fog_count + i < P.lobes) { lobes[closure_at + (i) * P.slots] = c; }").replace("(*out).list[", "lobes[closure_at + P.slots * ").replace("XEN_MAX_CLOSURES", &format!("{}u", xen_shade::MAX_CLOSURES)) }

/// The scene's node code without Principled BSDFs, the longest record list of a program, and the tables, which go behind the `tables`
/// numbers of constants the kernels have already.
pub struct Deferred { pub nodes: String, pub record: u32, pub table: Vec<f32> }
pub fn defer(nodes: &str, tables: usize) -> Result<Deferred> {
    let Some((a, b)) = function(nodes, NAME) else { return Ok(Deferred { nodes: to_buffer(nodes), record: 0, table: vec![] }) }; let s = split()?; let mut table: Vec<u32> = vec![]; let mut most = 0; let rest = format!("{}{}", &nodes[..a], &nodes[b..]); let mut out = String::new();
    // Program by program, since names mean something else in each.
    for part in rest.split_inclusive("\n}\n") {
        let mut words = 0; let normals: Vec<&str> = part.lines().filter_map(|l| l.trim().strip_prefix("let ")?.strip_suffix(" = (*hit).normal;")).collect();
        for line in part.split_inclusive('\n') {
            let Some(q) = line.trim().strip_prefix("c_principled(out, hit, ").and_then(|l| l.strip_suffix(");")) else { out.push_str(line); continue };
            let args = arguments(q); if args.len() != s.params.len() { return Err(XenError::invalid("a Principled BSDF with an unknown number of arguments")); }
            let at = tables + table.len(); let mut varies = vec![]; let mut extra = vec![]; let mut entries = vec![]; let total: usize = s.params.iter().map(|p| if *p == Kind::V { 3 } else { 1 }).sum();
            let constant = |x: &str| x.strip_prefix('k').and_then(|n| n.parse::<u32>().ok());
            for (x, k) in args.iter().zip(&s.params) {
                let mut one = |e: String, literal: bool| entries.push(if let Some(c) = constant(&e) { 1 << 30 | c } else if let Some(v) = e.strip_suffix('u').and_then(|v| v.parse::<u32>().ok()).filter(|_| literal) { extra.push(v); 2 << 30 | (at + total + extra.len() - 1) as u32 } else { varies.push(if literal { format!("bitcast<f32>({e})") } else { e }); 2 + varies.len() as u32 });
                match k {
                    Kind::F => one(x.to_string(), false), Kind::U => one(x.to_string(), true),
                    Kind::V => {
                        if normals.iter().any(|n| x.strip_suffix(".xyz").unwrap_or(x) == *n) { entries.extend([3 << 30, 3 << 30 | 1, 3 << 30 | 2]); }
                        else if let Some(l) = x.strip_prefix("vec3<f32>(").and_then(|l| l.strip_suffix(')')).map(arguments).filter(|l| l.len() == 3) { for e in l { one(e.to_string(), false); } } else { for c in ["x", "y", "z"] { one(format!("({x}).{c}"), false); } }
                    }
                }
            }
            // Nothing to do for a weight of zero, the first argument.
            out += &format!("  if ({} != 0.0) {{ let a = pending_at + pending_used; pending_count += 1u; pending_used += {}u; pending[a] = {at}u; pending[a + 1u] = b.x; pending[a + 2u] = {}u;", args[0], varies.len() + 3, varies.len() + 3); for (i, v) in varies.iter().enumerate() { out += &format!(" pending[a + {}u] = bitcast<u32>({v});", i + 3); } out += " }\n";
            words += varies.len() + 3; table.extend(entries); table.extend(extra);
        }
        most = most.max(words);
    }
    Ok(Deferred { nodes: to_buffer(&out), record: most as u32, table: table.into_iter().map(f32::from_bits).collect() })
}
/// Code of the fixed kernel, without its `main`.
pub fn body() -> Result<String> {
    let s = split()?; let (mut args, mut n) = (String::new(), 0);
    for k in &s.params { let x = |i: usize| format!("argument(hit, a, {i}u)"); args += &match k { Kind::F => format!(", {}", x(n)), Kind::U => format!(", bitcast<u32>({})", x(n)), Kind::V => format!(", vec3<f32>({}, {}, {})", x(n), x(n + 1), x(n + 2)) }; n += if *k == Kind::V { 3 } else { 1 }; }
    Ok(format!("{}{}fn principled_from(out: ptr<function, Closures>, hit: ptr<function, Hit>, a: u32) {{ c_principled(out, hit{args}); }}\n", to_buffer(library()), "fn argument(hit: ptr<function, Hit>, a: u32, i: u32) -> f32 {
  let e = constants[pending[a] + i]; let n = e & 1073741823u; switch (e >> 30u) { case 0u: { return bitcast<f32>(pending[a + n]); } case 1u: { return xen_data(pending[a + 1u] + n); } case 2u: { return xen_data(n); } default: { return (*hit).normal[n]; } }
}
"))
}
