//! Keeps the paths' records apart by parts of 16 bytes: all first parts, then all second ones, and so on. Neighbouring paths then read and
//! write neighbouring memory, which is most of what the path tracer's speed depends on. The kernels are written as if the buffers
//! were arrays of structs (`paths[slot].flags = 0u;`); here their source is turned into calls of functions that find the parts.

/// Buffer, its struct, and how many records it holds.
const SPLIT: [(&str, &str, &str); 5] = [("paths", "Path", "P.slots"), ("hits", "Hit", "(2u * P.slots)"), ("heads", "Head", "(2u * P.slots)"), ("lobes", "Closure", "(P.slots * P.lobes)"), ("directs", "Direct", "P.slots")];

struct Field { name: String, kind: String, words: usize, at: usize }
/// Fields with their places in words, by WGSL's rules of alignment; a struct within becomes its own fields (`rng.seed`).
fn fields(src: &str, name: &str) -> Vec<Field> {
    let Some(body) = src.find(&format!("struct {name} {{")).and_then(|a| src[a..].split_once('{')).and_then(|x| x.1.split_once('}')).map(|x| x.0) else { return vec![] }; let body: String = body.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join(" ");
    let mut at = 0usize; let mut out: Vec<Field> = vec![];
    for f in body.split(',').filter(|f| !f.trim().is_empty()) { let Some((n, k)) = f.split_once(':') else { continue }; let (n, k) = (n.trim(), k.trim());
        let (words, align) = match k { "u32" | "f32" => (1, 1), "vec2<f32>" | "vec2<u32>" => (2, 2), "vec3<f32>" | "vec3<u32>" => (3, 4), "vec4<f32>" | "vec4<u32>" => (4, 4), k => { let inner = fields(src, k); let size = inner.last().map_or(0, |f| f.at + f.words); for f in inner { out.push(Field { name: format!("{n}.{}", f.name), at: at + f.at, ..f }); } at += size; continue; } };
        at = at.next_multiple_of(align); out.push(Field { name: n.into(), kind: k.into(), words, at }); at += words;
    } out
}
const LETTERS: [&str; 4] = ["x", "y", "z", "w"];
fn accessors(src: &str, used: &str) -> String {
    let mut out = String::new();
    for (buffer, name, many) in SPLIT {
        if !used.contains(&format!("{buffer}_")) { continue; } let all = fields(src, name); let parts = all.last().map_or(0, |f| (f.at + f.words).div_ceil(4)); let place = |k: usize| if k == 0 { "i".to_string() } else { format!("i + {k}u * {many}") };
        let kind = |f: &Field| if f.words == 1 { "u32".to_string() } else { format!("vec{}<u32>", f.words) }; let out_of = |f: &Field, v: &str| { let c = &LETTERS[f.at % 4..f.at % 4 + f.words].concat(); if f.kind.ends_with("u32") || f.kind.ends_with("u32>") { format!("{v}.{c}") } else { format!("bitcast<{}>({v}.{c})", f.kind) } };
        if used.contains(&format!("{buffer}_get(")) {
            out += &format!("fn {buffer}_get(i: u32) -> {name} {{ var s: {name};"); for k in 0..parts { out += &format!(" let v{k} = {buffer}[{}];", place(k)); } for f in &all { out += &format!(" s.{} = {};", f.name, out_of(f, &format!("v{}", f.at / 4))); } out += " return s; }\n";
        }
        if used.contains(&format!("{buffer}_put(")) {
            out += &format!("fn {buffer}_put(i: u32, s: {name}) {{"); for k in 0..parts { let mut w = vec![]; let mut at = 0; for f in all.iter().filter(|f| f.at / 4 == k) { while at < f.at % 4 { w.push("0u".to_string()); at += 1; } w.push(format!("bitcast<{}>(s.{})", kind(f), f.name)); at += f.words; } while at < 4 { w.push("0u".into()); at += 1; } out += &format!(" {buffer}[{}] = vec4<u32>({});", place(k), w.join(", ")); } out += " }\n";
        }
        for f in all.iter().filter(|f| !f.name.contains('.')) {
            if used.contains(&format!("{buffer}_get_{}(", f.name)) { out += &format!("fn {buffer}_get_{}(i: u32) -> {} {{ return {}; }}\n", f.name, f.kind, out_of(f, &format!("{buffer}[{}]", place(f.at / 4)))); }
            if used.contains(&format!("{buffer}_put_{}(", f.name)) { out += &format!("fn {buffer}_put_{}(i: u32, s: {}) {{ let at = {}; let v = bitcast<{}>(s);", f.name, f.kind, place(f.at / 4), kind(f)); for k in 0..f.words { out += &format!(" {buffer}[at].{} = v{};", LETTERS[f.at % 4 + k], if f.words == 1 { String::new() } else { format!(".{}", LETTERS[k]) }); } out += " }\n"; }
        }
    } out
}
/// Where the bracket that `s` begins with closes.
fn closing(s: &str) -> Option<usize> { let mut depth = 0; for (i, c) in s.char_indices() { match c { '[' | '(' => depth += 1, ']' | ')' => { depth -= 1; if depth == 0 { return Some(i); } } _ => {} } } None }
fn turn(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 8); let mut rest = s;
    'next: while let Some((at, buffer)) = SPLIT.iter().filter_map(|b| { let mut from = 0; while let Some(i) = rest[from..].find(&format!("{}[", b.0)) { let i = from + i; if !rest[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') { return Some((i, b.0)); } from = i + 1; } None }).min() {
        out += &rest[..at]; let after = &rest[at + buffer.len()..]; let Some(end) = closing(after) else { break }; let index = turn(&after[1..end]); let mut tail = &after[end + 1..]; let mut field = String::new();
        // A field of its own, or of the struct within, which is then read whole.
        if let Some(t) = tail.strip_prefix('.') { let n = t.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(t.len()); field = format!("_{}", &t[..n]); tail = &t[n..]; if &field[1..] == "rng" { out += &format!("{buffer}_get({index}).rng"); rest = tail; continue; } }
        for (sign, op) in [(" = ", ""), (" += ", " + "), (" *= ", " * ")] { if let Some(t) = tail.strip_prefix(sign) { let end = { let mut depth = 0; let mut e = t.len(); for (i, c) in t.char_indices() { match c { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, ';' if depth == 0 => { e = i; break; } _ => {} } } e };
            let value = turn(&t[..end]); let value = if op.is_empty() { value } else { format!("{buffer}_get{field}({index}){op}({value})") }; out += &format!("{buffer}_put{field}({index}, {value})"); rest = &t[end..]; continue 'next; } }
        out += &format!("{buffer}_get{field}({index})"); rest = tail;
    } out + rest
}
/// The whole source of a kernel, with its structs and buffers.
pub fn apart(src: &str) -> String {
    let mut s = src.to_string(); for (buffer, name, _) in SPLIT { s = s.replace(&format!("{buffer}: array<{name}>;"), &format!("{buffer}: array<vec4<u32>>;")); }
    let s = turn(&s); let more = accessors(&s, &s); s + "\n" + &more
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structs_become_parts() {
        let s = apart("struct Rng { a: u32, b: u32, c: u32 }\nstruct Head {\n  e: vec3<f32>, n: u32,  // a, note\n  rng: Rng, k: f32, uv: vec2<f32>, q: u32 }\nvar heads: array<Head>;\nfn f() { heads[i].n = g(heads[i + 1u].k, 2u); heads[at[2]] = h; let x = heads[slot]; heads[i].k += 1.0; let r = heads[j].rng; let ok = heads[j].n == 1u; }");
        for want in ["heads: array<vec4<u32>>;", "heads_put_n(i, g(heads_get_k(i + 1u), 2u));", "heads_put(at[2], h);", "let x = heads_get(slot);", "heads_put_k(i, heads_get_k(i) + (1.0));", "let r = heads_get(j).rng;", "let ok = heads_get_n(j) == 1u;", "s.rng.b = v1.y;", "s.uv = bitcast<vec2<f32>>(v2.xy);", "s.q = v2.z;", "vec4<u32>(bitcast<vec3<u32>>(s.e), bitcast<u32>(s.n));"] { assert!(s.contains(want), "{want}\n{s}"); }
    }
}
