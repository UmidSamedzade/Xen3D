//! Nodes on text. Positions count characters.
use crate::{field::*, run::*, value::*};
use std::sync::Arc;
use xen_core::*;
type T = Arc<str>;
fn t(c: &Col, i: usize) -> T { at(<T>::get(c), i) }
fn n_(c: &Col, i: usize) -> i32 { at(i32::get(c), i) }

fn digits(v: i32, base: i32, pad: i32) -> String {
    if !(2..=36).contains(&base) { return String::new(); } let base = base as u32; let pad = pad - (v < 0) as i32; let mut x = v.unsigned_abs(); let mut s = vec![]; loop { s.push(char::from_digit(x % base, base).unwrap_or('0').to_ascii_uppercase()); x /= base; if x == 0 { break; } } while (s.len() as i32) < pad { s.push('0'); } if v < 0 { s.push('-'); } s.iter().rev().collect()
}
/// A number at the start of a text and how many characters it takes.
fn number(s: &str) -> (f32, i32) {
    let b = s.as_bytes(); let mut i = b.iter().take_while(|c| c.is_ascii_whitespace()).count(); let start = i; if i < b.len() && (b[i] == b'-' || b[i] == b'+') { i += 1; } let mut any = false; while i < b.len() && b[i].is_ascii_digit() { i += 1; any = true; } if i < b.len() && b[i] == b'.' { let mut j = i + 1; while j < b.len() && b[j].is_ascii_digit() { j += 1; any = true; } if any { i = j; } }
    if !any { return (0.0, 0); } if i < b.len() && (b[i] | 32) == b'e' { let mut j = i + 1; if j < b.len() && (b[j] == b'-' || b[j] == b'+') { j += 1; } if j < b.len() && b[j].is_ascii_digit() { while j < b.len() && b[j].is_ascii_digit() { j += 1; } i = j; } } (s[start..i].parse().unwrap_or(0.0), i as i32)
}
fn whole(s: &str, base: i32) -> (i32, i32) {
    let base = base.clamp(2, 36) as u32; let b: Vec<char> = s.chars().collect(); let mut i = b.iter().take_while(|c| c.is_whitespace()).count(); let neg = i < b.len() && b[i] == '-'; if i < b.len() && (b[i] == '-' || b[i] == '+') { i += 1; } let st = i; let mut v = 0i64; while i < b.len() && let Some(d) = b[i].to_digit(base) { v = (v * base as i64 + d as i64).min(1 << 40); i += 1; }
    if i == st { return (0, 0); } ((if neg { -v } else { v }).clamp(i32::MIN as i64, i32::MAX as i64) as i32, i as i32)
}
enum Item { F(f32), I(i32), S(T) }
/// Python-like format texts: "{}", "{name}", "{0:.2f}", "{:>8}". A faulty text gives an empty one.
fn format(f: &str, names: &[String], items: &dyn Fn(usize) -> Item) -> Option<String> {
    let c: Vec<char> = f.chars().collect(); let (mut o, mut i, mut auto) = (String::new(), 0, 0usize);
    while i < c.len() {
        if c[i] == '}' { if c.get(i + 1) == Some(&'}') { o.push('}'); i += 2; continue; } return None; } if c[i] != '{' { o.push(c[i]); i += 1; continue; } if c.get(i + 1) == Some(&'{') { o.push('{'); i += 2; continue; }
        let end = (i..c.len()).find(|k| c[*k] == '}')?; let body: String = c[i + 1..end].iter().collect(); i = end + 1; let (key, spec) = body.split_once(':').unwrap_or((&body, "")); let key = key.trim();
        let k = if key.is_empty() { auto += 1; auto - 1 } else if let Ok(k) = key.parse::<usize>() { k } else { names.iter().position(|n| n == key)? }; if k >= names.len() { return None; }
        let s: Vec<char> = spec.chars().collect(); let mut j = 0; let (mut fill, mut align) = (' ', None); if s.len() > 1 && "<>^".contains(s[1]) { fill = s[0]; align = Some(s[1]); j = 2; } else if !s.is_empty() && "<>^".contains(s[0]) { align = Some(s[0]); j = 1; }
        let mut sign = '-'; if j < s.len() && "+- ".contains(s[j]) { sign = s[j]; j += 1; } let alt = j < s.len() && s[j] == '#'; if alt { j += 1; } let zero = j < s.len() && s[j] == '0'; if zero { j += 1; } let num = |j: &mut usize| { let st = *j; while *j < s.len() && s[*j].is_ascii_digit() { *j += 1; } s[st..*j].iter().collect::<String>().parse::<usize>().ok() };
        let width = num(&mut j).unwrap_or(0); let prec = if j < s.len() && s[j] == '.' { j += 1; Some(num(&mut j)?) } else { None }; let ty = s.get(j).copied(); if j + 1 < s.len() { return None; }
        let (body, neg, is_num) = match items(k) {
            Item::S(x) => { if !matches!(ty, None | Some('s')) { return None; } (match prec { Some(p) => x.chars().take(p).collect(), None => x.to_string() }, false, false) }
            Item::I(x) => { if prec.is_some() && !matches!(ty, Some('e' | 'f' | 'g')) { return None; } let a = x.unsigned_abs(); (match ty { None | Some('d') => a.to_string(), Some('x') => format!("{}{a:x}", if alt { "0x" } else { "" }), Some('X') => format!("{}{a:X}", if alt { "0X" } else { "" }), Some('b') => format!("{}{a:b}", if alt { "0b" } else { "" }), Some('o') => format!("{}{a:o}", if alt { "0" } else { "" }), Some('c') => char::from_u32(a)?.to_string(), _ => return None }, x < 0, true) }
            Item::F(x) => { let a = x.abs(); (match (ty, prec) { (None, None) => short(a), (Some('f' | 'F'), p) => format!("{:.*}", p.unwrap_or(6), a as f64), (Some('e'), p) => expo(a as f64, p.unwrap_or(6)), (Some('%'), p) => format!("{:.*}%", p.unwrap_or(6), a as f64 * 100.0), (None | Some('g' | 'G'), p) => general(a as f64, p.unwrap_or(6).max(1)), _ => return None }, x.is_sign_negative(), true) }
        };
        let lead = if neg { "-" } else if is_num && sign != '-' { if sign == '+' { "+" } else { " " } } else { "" }; let len = lead.chars().count() + body.chars().count(); let gap = width.saturating_sub(len);
        if zero && align.is_none() && is_num { o += lead; o.extend(std::iter::repeat_n('0', gap)); o += &body; continue; } let left = match align { Some('<') => 0, Some('^') => gap / 2, Some(_) => gap, None => if is_num { gap } else { 0 } }; o.extend(std::iter::repeat_n(fill, left)); o += lead; o += &body; o.extend(std::iter::repeat_n(fill, gap - left));
    }
    Some(o)
}
fn short(a: f32) -> String { if a != 0.0 && !(1e-4..1e16).contains(&a) { let s = format!("{a:e}"); let (m, e) = s.split_once('e').unwrap_or((&s, "0")); let e: i32 = e.parse().unwrap_or(0); format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs()) } else { a.to_string() } }
fn expo(a: f64, p: usize) -> String { let s = format!("{a:.p$e}"); let (m, e) = s.split_once('e').unwrap_or((&s, "0")); let e: i32 = e.parse().unwrap_or(0); format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs()) }
fn general(a: f64, p: usize) -> String { let e = if a == 0.0 { 0 } else { let s = format!("{:.*e}", p - 1, a); s.split_once('e').and_then(|x| x.1.parse::<i32>().ok()).unwrap_or(0) }; let cut = |s: String| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }; if e < -4 || e >= p as i32 { let s = expo(a, p - 1); let (m, x) = s.split_once('e').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default(); format!("{}e{x}", cut(m)) } else { cut(format!("{:.*}", (p as i32 - 1 - e).max(0) as usize, a)) } }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let out: Fld = match id {
        "FunctionNodeStringLength" => { let s = n.fld("String")?; texts(vec![s], |c, i| t(c[0], i).chars().count() as i32) }
        "FunctionNodeReverseString" => { let s = n.fld("String")?; texts(vec![s], |c, i| -> T { t(c[0], i).chars().rev().collect::<String>().into() }) }
        "FunctionNodeSliceString" => { let a = vec![n.fld("String")?, n.fld("Position")?, n.fld("Length")?]; texts(a, |c, i| -> T { t(c[0], i).chars().skip(n_(c[1], i).max(0) as usize).take(n_(c[2], i).max(0) as usize).collect::<String>().into() }) }
        "FunctionNodeReplaceString" => { let a = vec![n.fld("String")?, n.fld("Find")?, n.fld("Replace")?]; texts(a, |c, i| -> T { let f = t(c[1], i); if f.is_empty() { t(c[0], i) } else { t(c[0], i).replace(&*f, &t(c[2], i)).into() } }) }
        "FunctionNodeSetStringCase" => { let a = vec![n.fld("String")?, n.fld("Case")?]; texts(a, |c, i| -> T { let s = t(c[0], i); (if &*t(c[1], i) == "Uppercase" { s.to_uppercase() } else { s.to_lowercase() }).into() }) }
        "FunctionNodeTrimString" => { let a = vec![n.fld("String")?, n.fld("Characters")?, n.fld("Whitespace")?, n.fld("Start")?, n.fld("End")?]; texts(a, |c, i| -> T { let (s, ch) = (t(c[0], i), t(c[1], i)); let b = |k: usize| at(bool::get(c[k]), i); let cut = |x: char| ch.contains(x) || b(2) && x.is_whitespace(); let mut r: &str = &s; if b(3) { r = r.trim_start_matches(cut); } if b(4) { r = r.trim_end_matches(cut); } r.into() }) }
        "FunctionNodeMatchString" => { let a = vec![n.fld("String")?, n.fld("Operation")?, n.fld("Key")?]; texts(a, |c, i| { let (s, k) = (t(c[0], i), t(c[2], i)); match &*t(c[1], i) { "Starts With" => s.starts_with(&*k), "Ends With" => s.ends_with(&*k), _ => s.contains(&*k) } }) }
        "FunctionNodeFindInString" => { let a = vec![n.fld("String")?, n.fld("Search")?, n.fld("Mode")?]; let r = call(&[Ty::I, Ty::I], a, |c, len| { let (mut p, mut q) = (vec![], vec![]); for i in 0..width(c, len) { let (s, k) = (t(c[0], i), t(c[1], i)); let end = &*t(c[2], i) == "From End"; if k.is_empty() { p.push(0); q.push(0); continue; } let hit = if end { s.rfind(&*k) } else { s.find(&*k) }; p.push(hit.map_or(-1, |b| s[..b].chars().count() as i32)); q.push(s.matches(&*k).count() as i32); } vec![Col::I(p), Col::I(q)] }); for (i, f) in r.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeStringToValue" => { let int = n.prop("data_type") == "INT"; let a = vec![n.fld("String")?, n.fld("Base")?]; let r = call(&[if int { Ty::I } else { Ty::F }, Ty::I], a, move |c, len| { let w = width(c, len); let mut l = vec![]; let v = if int { Col::I((0..w).map(|i| { let (v, k) = whole(&t(c[0], i), n_(c[1], i)); l.push(k); v }).collect()) } else { Col::F((0..w).map(|i| { let (v, k) = number(&t(c[0], i)); l.push(k); v }).collect()) }; vec![v, Col::I(l)] }); for (i, f) in r.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeValueToString" => { if n.prop("data_type") == "INT" { let a = vec![n.fld("Value")?, n.fld("Base")?, n.fld("Padding")?]; texts(a, |c, i| -> T { digits(n_(c[0], i), n_(c[1], i), n_(c[2], i)).into() }) } else { let a = vec![n.fld("Value")?, n.fld("Decimals")?]; texts(a, |c, i| -> T { format!("{:.*}", n_(c[1], i).clamp(0, 60) as usize, at(f32::get(c[0]), i) as f64).into() }) } }
        "FunctionNodeFormatString" => {
            let mut a = vec![n.fld("Format")?]; let mut names = vec![]; for (k, s) in n.node.inputs.iter().enumerate().skip(1) { if s.kind != "CUSTOM" { a.push(n.fld_at(k)?); names.push(s.name.clone()); } }
            texts(a, move |c, i| -> T { format(&t(c[0], i), &names, &|k| match c[k + 1] { Col::F(v) => Item::F(at(v, i)), Col::I(v) => Item::I(at(v, i)), Col::S(v) => Item::S(at(v, i)), o => Item::F(at(f32::get(&cast(o, Ty::F)), i)) }).unwrap_or_default().into() })
        }
        "GeometryNodeStringJoin" => { let d = n.text("Delimiter")?; let p = Part::Plain; let mut l: Vec<T> = vec![]; for v in n.vals("Strings")? { match v { Val::List(x) => if let List::Col(Col::S(s)) = &*x { l.extend(s.iter().cloned()); }, Val::Fld(f) => { if let Col::S(s) = &*Eval::plain(&p, 1).get(&f)? { l.push(s[0].clone()); } } _ => {} } } k::<T>(l.join(&d).into()) }
        "FunctionNodeSplitString" => { let (s, d) = (n.text("String")?, n.text("Separator")?); let l: Vec<T> = if d.is_empty() { vec![s] } else { s.split(&*d).map(|x| x.into()).collect() }; return n.out_at(0, Val::List(Arc::new(List::Col(Col::S(l))))).map(|_| true); }
        "GeometryNodeTagFilter" => { let (f, tags) = (n.text("Tag Filter")?, n.list("Tags")?); let have: Vec<T> = match &*tags { List::Col(Col::S(s)) => s.clone(), _ => vec![] }; k(f.split(',').map(str::trim).filter(|x| !x.is_empty()).all(|x| match x.strip_prefix('!') { Some(x) => !have.iter().any(|h| **h == *x), None => have.iter().any(|h| **h == *x) })) }
        _ => return Ok(false),
    };
    n.out_at(0, out)?; Ok(true)
}
