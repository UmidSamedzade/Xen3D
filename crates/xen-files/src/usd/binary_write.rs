//! Writing the binary form (.usdc), version 0.8, or 0.9 where time codes are.
use super::{binary::{PLAIN, split}, *};
use rayon::prelude::*;
use std::collections::HashMap;

fn pack(d: &[u8]) -> Vec<u8> {
    const MOST: usize = 0x7E00_0000; let c: Vec<Vec<u8>> = d.chunks(MOST).map(crate::lz4::pack).collect(); if c.is_empty() { return vec![0, 0]; }
    let mut o = vec![if c.len() == 1 { 0 } else { c.len() as u8 }]; for x in &c { if c.len() > 1 { o.extend((x.len() as i32).to_le_bytes()); } o.extend(x); } o
}
macro_rules! ints { ($name:ident, $t:ty, $a:ty, $b:ty) => {
    fn $name(v: &[$t]) -> Vec<u8> {
        if v.is_empty() { return vec![]; }
        let mut last: $t = 0; let d: Vec<$t> = v.iter().map(|x| { let r = x.wrapping_sub(last); last = *x; r }).collect(); let mut n: HashMap<$t, usize> = HashMap::new();
        for x in d.iter().take(4096) { *n.entry(*x).or_default() += 1; } let common = n.into_iter().max_by_key(|x| (x.1, x.0)).map_or(0, |x| x.0);
        let mut o = common.to_le_bytes().to_vec(); let codes = o.len(); o.resize(codes + d.len().div_ceil(4), 0); o.reserve(d.len() * 2);
        for (i, x) in d.iter().enumerate() {
            let c = if *x == common { 0 } else if let Ok(y) = <$a>::try_from(*x) { o.extend(y.to_le_bytes()); 1 } else if let Ok(y) = <$b>::try_from(*x) { o.extend(y.to_le_bytes()); 2 } else { o.extend(x.to_le_bytes()); 3u8 }; o[codes + i / 4] |= c << (i % 4 * 2);
        }
        pack(&o)
    }
} }
ints!(pack32, i32, i8, i16); ints!(pack64, i64, i16, i32);

const INLINE: u64 = 1 << 62; const ARRAY: u64 = 1 << 63; const PACKED: u64 = 1 << 61;
fn rep(id: u8, low: u64) -> u64 { (id as u64) << 48 | low }
fn long(n: usize) -> [u8; 8] { (n as u64).to_le_bytes() }

/// `same`: where small data were written, so that equal ones are kept once.
#[derive(Default)]
struct W { o: Vec<u8>, tokens: IndexMap<String, u32>, strings: IndexMap<String, u32>, paths: IndexMap<String, u32>, fields: IndexMap<(u32, u64), u32>, sets: Vec<i32>, known: HashMap<Vec<u32>, i32>, specs: Vec<[i32; 3]>, /// Long lists of numbers, packed beforehand on all cores: by place.
    ready: HashMap<usize, Vec<u8>>, same: HashMap<Vec<u8>, u64>, list: Vec<u32> }
impl W {
    fn token(&mut self, s: &str) -> u32 { if let Some(i) = self.tokens.get(s) { return *i; } let n = self.tokens.len() as u32; self.tokens.insert(s.into(), n); n }
    /// The number of a text; `list` holds the word of each.
    fn string(&mut self, s: &str) -> u32 { if let Some(i) = self.strings.get(s) { return *i; } let t = self.token(s); let n = self.list.len() as u32; self.list.push(t); self.strings.insert(s.into(), n); n }
    fn path(&mut self, s: &str) -> u32 { if let Some(i) = self.paths.get(s) { return *i; } let n = self.paths.len() as u32; self.paths.insert(s.into(), n); n }
    fn data(&mut self, d: &[&[u8]]) -> u64 {
        let n: usize = d.iter().map(|x| x.len()).sum(); let key = (n < 1 << 14).then(|| d.concat()); if let Some(a) = key.as_ref().and_then(|k| self.same.get(k)) { return *a; }
        self.o.resize(self.o.len().next_multiple_of(8), 0); let a = self.o.len() as u64; for x in d { self.o.extend_from_slice(x); } if let Some(k) = key { self.same.insert(k, a); } a
    }
    fn array(&mut self, id: u8, n: usize, d: &[u8]) -> u64 { ARRAY | rep(id, if n == 0 { 0 } else { self.data(&[&long(n), d]) }) }
    fn packed(&mut self, id: u8, n: usize, p: &[u8]) -> u64 { ARRAY | PACKED | rep(id, self.data(&[&long(n), &long(p.len()), p])) }
    fn at(&mut self, id: u8, d: &[u8]) -> u64 { rep(id, self.data(&[d])) }
    fn value(&mut self, ty: &str, v: &Val) -> u64 {
        use bytemuck::cast_slice as raw; let k = kind(ty); let or = |other: u8| if k.id == 0 { other } else { k.id };
        match v {
            Val::Block | Val::Other => INLINE | rep(51, 0), Val::Bool(b) => INLINE | rep(1, *b as u64),
            Val::Int(i) => match (k.s, i32::try_from(*i)) { (Scalar::Int64 | Scalar::UInt64, _) => self.at(k.id, &i.to_le_bytes()), (_, Ok(x)) => INLINE | rep(or(3), x as u32 as u64), _ => INLINE | rep(4, *i as u32 as u64) },
            Val::Num(x) => match k.s { Scalar::Half => INLINE | rep(7, f32_to_half(*x as f32) as u64), Scalar::Float => INLINE | rep(8, (*x as f32).to_bits() as u64), _ => { let id = or(9); if id != 56 && (*x as f32) as f64 == *x { INLINE | rep(id, (*x as f32).to_bits() as u64) } else { self.at(id, &x.to_le_bytes()) } } },
            Val::Text(s) => INLINE | rep(10, self.string(s) as u64), Val::Token(s) => INLINE | rep(11, self.token(s) as u64), Val::Asset(s) => INLINE | rep(12, self.token(s) as u64),
            Val::F(a) => {
                let turned: Vec<f32>; let v = if k.quat { turned = a.v.as_chunks::<4>().0.iter().flat_map(|c| [c[1], c[2], c[3], c[0]]).collect(); &turned } else { &a.v };
                let half: Vec<u8>; let d: &[u8] = if k.s == Scalar::Half { half = v.iter().flat_map(|x| f32_to_half(*x).to_le_bytes()).collect(); &half } else { raw(v) }; if a.many { self.array(or(8), a.v.len() / a.w, d) } else { self.at(or(8), d) }
            }
            Val::D(a) if k.quat => { let t: Vec<f64> = a.v.as_chunks::<4>().0.iter().flat_map(|c| [c[1], c[2], c[3], c[0]]).collect(); if a.many { self.array(k.id, a.v.len() / 4, raw(&t)) } else { self.at(k.id, raw(&t)) } }
            Val::D(a) => if a.many { self.array(or(9), a.v.len() / a.w, raw(&a.v)) } else { self.at(or(9), raw(&a.v)) },
            Val::I(a) => if a.many && a.w == 1 && a.v.len() >= PLAIN { { let p = self.ready.remove(&(a.v.as_ptr() as usize)).unwrap_or_else(|| pack32(&a.v)); self.packed(or(3), a.v.len(), &p) } } else if a.many { self.array(or(3), a.v.len() / a.w, raw(&a.v)) } else { self.at(or(3), raw(&a.v)) },
            Val::L(a) => match k.s {
                Scalar::UInt => { let v: Vec<i32> = a.iter().map(|x| *x as u32 as i32).collect(); if v.len() >= PLAIN { self.packed(4, v.len(), &pack32(&v)) } else { self.array(4, v.len(), raw(&v)) } }
                Scalar::UChar => self.array(2, a.len(), &a.iter().map(|x| *x as u8).collect::<Vec<_>>()), _ => if a.len() >= PLAIN { self.packed(or(5), a.len(), &pack64(a)) } else { self.array(or(5), a.len(), raw(a)) },
            },
            Val::B(a) => self.array(1, a.len(), &a.iter().map(|b| *b as u8).collect::<Vec<_>>()), Val::Tokens(a) => { let d: Vec<u32> = a.iter().map(|s| self.token(s)).collect(); self.array(11, a.len(), raw(&d)) }
            Val::Texts(a) | Val::Assets(a) => { let d: Vec<u32> = a.iter().map(|s| self.string(s)).collect(); self.array(if matches!(v, Val::Texts(_)) { 10 } else { 12 }, a.len(), raw(&d)) }
            Val::Dict(m) => { let mut b = long(m.len()).to_vec(); for (k, (t, v)) in m { b.extend(self.string(k).to_le_bytes()); b.extend(long(8)); b.extend(self.value(t, v).to_le_bytes()); } self.at(31, &b) }
            Val::TokenOp(l) => self.ops(32, l, |w, s| w.token(s).to_le_bytes().to_vec()), Val::TextOp(l) => self.ops(33, l, |w, s| w.string(s).to_le_bytes().to_vec()), Val::PathOp(l) => self.ops(34, l, |w, s| w.path(s).to_le_bytes().to_vec()),
            Val::RefOp(l) => { let pay = ty == "payload"; self.ops(if pay { 55 } else { 35 }, l, |w, r| { let mut b = w.string(&r.asset).to_le_bytes().to_vec(); b.extend(w.path(&r.path).to_le_bytes()); b.extend(r.offset.to_le_bytes()); b.extend(r.scale.to_le_bytes()); if !pay { b.extend(long(0)); } b }) }
            Val::Names(m) => { let mut b = long(m.len()).to_vec(); for (k, v) in m { b.extend(self.string(k).to_le_bytes()); b.extend(self.string(v).to_le_bytes()); } self.at(45, &b) }
        }
    }
    fn ops<T>(&mut self, id: u8, l: &ListOp<T>, one: impl Fn(&mut Self, &T) -> Vec<u8>) -> u64 {
        let lists: [(u8, &[T]); 4] = [(2, l.explicit.as_deref().unwrap_or(&[])), (32, &l.prepend), (64, &l.append), (8, &l.delete)]; let mut b = vec![l.explicit.is_some() as u8 | lists.iter().filter(|x| !x.1.is_empty()).map(|x| x.0).sum::<u8>()];
        for (_, v) in lists { if !v.is_empty() { b.extend(long(v.len())); for x in v { b.extend(one(self, x)); } } } self.at(id, &b)
    }
    fn words<'a>(&mut self, v: impl ExactSizeIterator<Item = &'a String>) -> u64 { let mut b = long(v.len()).to_vec(); for s in v { b.extend(self.token(s).to_le_bytes()); } self.at(41, &b) }
    fn samples(&mut self, ty: &str, s: &[(f64, Val)]) -> u64 {
        let reps: Vec<u64> = s.iter().map(|x| self.value(ty, &x.1)).collect(); let t: Vec<f64> = s.iter().map(|x| x.0).collect(); let times = rep(48, self.data(&[&long(t.len()), bytemuck::cast_slice(&t)]));
        let mut b = long(8).to_vec(); b.extend(times.to_le_bytes()); b.extend(long(8)); b.extend(long(reps.len())); b.extend(reps.iter().flat_map(|r| r.to_le_bytes())); self.at(46, &b)
    }
    fn spec(&mut self, path: &str, kind: i32, f: Vec<(&str, u64)>) {
        let p = self.path(path) as i32; let l: Vec<u32> = f.into_iter().map(|(n, r)| { let t = self.token(n); let i = self.fields.len() as u32; *self.fields.entry((t, r)).or_insert(i) }).collect();
        let s = match self.known.get(&l) { Some(s) => *s, None => { let s = self.sets.len() as i32; self.sets.extend(l.iter().map(|x| *x as i32)); self.sets.push(-1); self.known.insert(l, s); s } }; self.specs.push([p, s, kind]);
    }
    fn meta<'a>(&mut self, m: &'a Meta, f: &mut Vec<(&'a str, u64)>) {
        for (k, v) in m {
            let r = match (k.as_str(), v) { ("subLayers", Val::Assets(a)) => { let mut b = long(a.len()).to_vec(); for s in a { b.extend(self.string(s).to_le_bytes()); } self.at(50, &b) } ("payload", v) => self.value("payload", v), (_, Val::Int(_)) => self.value("int", v), (_, v) => self.value("", v) }; f.push((k, r));
        }
    }
    fn prim(&mut self, path: &str, p: &Prim, kind: i32) {
        let mut f: Vec<(&str, u64)> = vec![("specifier", INLINE | rep(42, match p.spec { Spec::Def => 0, Spec::Over => 1, Spec::Class => 2 }))]; if !p.ty.is_empty() { let t = self.token(&p.ty); f.push(("typeName", INLINE | rep(11, t as u64))); } self.meta(&p.meta, &mut f);
        if !p.props.is_empty() { f.push(("properties", self.words(p.props.keys()))); }
        if !p.kids.is_empty() { f.push(("primChildren", self.words(p.kids.iter().map(|k| &k.name)))); }
        if !p.variants.is_empty() { f.push(("variantSetChildren", self.words(p.variants.keys()))); }
        self.spec(path, kind, f);
        for (n, q) in &p.props {
            let mut f: Vec<(&str, u64)> = vec![("custom", INLINE | rep(1, q.custom as u64)), ("variability", INLINE | rep(44, (q.uniform || q.rel) as u64))]; if !q.rel { let t = self.token(&q.ty); f.push(("typeName", INLINE | rep(11, t as u64))); }
            if let Some(v) = &q.value { f.push(("default", self.value(&q.ty, v))); }
            if !q.samples.is_empty() { f.push(("timeSamples", self.samples(&q.ty, &q.samples))); }
            if let Some(l) = &q.targets { let r = self.value("", &Val::PathOp(l.clone())); f.push((if q.rel { "targetPaths" } else { "connectionPaths" }, r)); }
            self.meta(&q.meta, &mut f); self.spec(&format!("{path}.{n}"), if q.rel { 8 } else { 1 }, f);
        }
        for k in &p.kids { self.prim(&if path.ends_with('}') { format!("{path}{}", k.name) } else { format!("{path}/{}", k.name) }, k, 6); }
        for (s, v) in &p.variants { let r = self.words(v.keys()); self.spec(&format!("{path}{{{s}=}}"), 11, vec![("variantChildren", r)]); for (n, x) in v { self.prim(&format!("{path}{{{s}={n}}}"), x, 10); } }
    }
}

/// About how much a tree takes.
fn size(p: &Prim) -> usize { let of = |v: &Val| match v { Val::F(a) => a.v.len() * 4, Val::D(a) => a.v.len() * 8, Val::I(a) => a.v.len(), _ => 64 }; p.props.values().map(|q| q.value.as_ref().map_or(0, of) + q.samples.iter().map(|s| of(&s.1)).sum::<usize>() + 64).sum::<usize>() + p.kids.iter().map(size).sum::<usize>() }
fn long_lists<'a>(p: &'a [Prim], o: &mut Vec<&'a [i32]>) { let mut add = |v: &'a Val| if let Val::I(a) = v && a.many && a.w == 1 && a.v.len() >= 4096 { o.push(&a.v); }; for q in p.iter().flat_map(|p| p.props.values()) { q.value.iter().chain(q.samples.iter().map(|s| &s.1)).for_each(&mut add); } for q in p { long_lists(&q.kids, o); } }
pub fn write(l: &Layer) -> Vec<u8> {
    let mut lists = vec![]; long_lists(&l.kids, &mut lists); let ready = lists.into_par_iter().map(|v| (v.as_ptr() as usize, pack32(v))).collect();
    // Word 0 is empty: the sign of a word's number tells properties from prims.
    let mut w = W { o: vec![0; 88], ready, ..Default::default() }; w.o.reserve(l.kids.iter().map(size).sum()); w.token(""); w.path("/"); let mut f = vec![]; w.meta(&l.meta, &mut f); f.push(("primChildren", w.words(l.kids.iter().map(|k| &k.name)))); w.spec("/", 7, f); for k in &l.kids { w.prim(&format!("/{}", k.name), k, 6); }
    // Every path needs its owner too.
    let mut i = 0; while i < w.paths.len() { let p = w.paths.get_index(i).expect("in range").0.clone(); let (up, last, _) = split(&p); w.token(last); if !up.is_empty() { w.path(up); } i += 1; }
    let mut kids: HashMap<&str, Vec<&str>> = HashMap::new(); for p in w.paths.keys() { if p != "/" && !p.is_empty() { kids.entry(split(p).0).or_default().push(p); } } for v in kids.values_mut() { v.sort(); }
    let (mut index, mut words, mut jumps): (Vec<i32>, Vec<i32>, Vec<i32>) = (vec![], vec![], vec![]); let mut stack: Vec<(&str, bool, Option<usize>)> = vec![("/", false, None)];
    while let Some((p, more, from)) = stack.pop() {
        let at = index.len(); if let Some(f) = from { jumps[f] = (at - f) as i32; }
        let (_, last, prop) = split(p); let t = w.tokens[last] as i32; index.push(w.paths[p] as i32); words.push(if prop { -t } else { t }); let k = kids.get(p).map_or(&[][..], |v| v);
        jumps.push(match (k.is_empty(), more) { (true, true) => 0, (true, false) => -2, (false, _) => -1 }); if !k.is_empty() && more && let Some(s) = stack.last_mut() { s.2 = Some(at); }
        for (i, c) in k.iter().enumerate().rev() { stack.push((c, i + 1 < k.len(), None)); }
    }
    let timecodes = w.tokens.contains_key("timecode") || w.tokens.contains_key("timecode[]"); let mut toc: Vec<(&str, u64, u64)> = vec![]; let mut o = std::mem::take(&mut w.o); let mut section = |n: &'static str, d: Vec<u8>| { let a = o.len() as u64; toc.push((n, a, d.len() as u64)); o.extend(d); }; let sized = |b: &mut Vec<u8>, p: Vec<u8>| { b.extend(long(p.len())); b.extend(p); };
    let mut t: Vec<u8> = vec![]; for s in w.tokens.keys() { t.extend(s.bytes().filter(|c| *c != 0)); t.push(0); } let mut b = long(w.tokens.len()).to_vec(); b.extend(long(t.len())); sized(&mut b, pack(&t)); section("TOKENS", b);
    let mut b = long(w.list.len()).to_vec(); for i in &w.list { b.extend(i.to_le_bytes()); } section("STRINGS", b);
    let mut b = long(w.fields.len()).to_vec(); sized(&mut b, pack32(&w.fields.keys().map(|k| k.0 as i32).collect::<Vec<_>>())); sized(&mut b, pack(&w.fields.keys().flat_map(|k| k.1.to_le_bytes()).collect::<Vec<_>>())); section("FIELDS", b);
    let mut b = long(w.sets.len()).to_vec(); sized(&mut b, pack32(&w.sets)); section("FIELDSETS", b); let mut b = long(w.paths.len()).to_vec(); b.extend(long(index.len())); for v in [&index, &words, &jumps] { sized(&mut b, pack32(v)); } section("PATHS", b);
    let mut b = long(w.specs.len()).to_vec(); for i in 0..3 { sized(&mut b, pack32(&w.specs.iter().map(|s| s[i]).collect::<Vec<_>>())); } section("SPECS", b);
    let at = o.len() as u64; o.extend(long(toc.len())); for (n, a, l) in toc { let mut s = [0u8; 16]; s[..n.len()].copy_from_slice(n.as_bytes()); o.extend(s); o.extend(a.to_le_bytes()); o.extend(l.to_le_bytes()); }
    o[..8].copy_from_slice(b"PXR-USDC"); o[8..11].copy_from_slice(&[0, if timecodes { 9 } else { 8 }, 0]); o[16..24].copy_from_slice(&at.to_le_bytes()); o
}
