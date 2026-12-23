//! Alembic archives in the Ogawa form: a tree of objects, each with properties that hold samples over time. Written after the layout of Alembic's
//! open source library (BSD 3-clause, Sony Pictures Imageworks and Industrial Light & Magic); no code of it is used.
use rayon::prelude::*;
use std::{collections::HashMap, fmt::Write as _, io::{BufWriter, Seek, Write as _}, path::{Path, PathBuf}, sync::Arc};
use xen_core::{Result, XenError};

pub(super) fn bad(s: impl std::fmt::Display) -> XenError { XenError::invalid(format!("damaged Alembic file: {s}")) }

/// Values of a sample, all of one kind; how many of them make one element is the property's `extent`.
#[derive(Clone, Debug, PartialEq)]
pub enum Pod { Bool(Vec<bool>), U8(Vec<u8>), I8(Vec<i8>), U16(Vec<u16>), I16(Vec<i16>), U32(Vec<u32>), I32(Vec<i32>), U64(Vec<u64>), I64(Vec<i64>), F16(Vec<u16>), F32(Vec<f32>), F64(Vec<f64>), Str(Vec<String>) }
impl Pod {
    pub fn len(&self) -> usize { match self { Self::Bool(v) => v.len(), Self::U8(v) => v.len(), Self::I8(v) => v.len(), Self::U16(v) | Self::F16(v) => v.len(), Self::I16(v) => v.len(), Self::U32(v) => v.len(), Self::I32(v) => v.len(), Self::U64(v) => v.len(), Self::I64(v) => v.len(), Self::F32(v) => v.len(), Self::F64(v) => v.len(), Self::Str(v) => v.len() } }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    fn id(&self) -> u32 { match self { Self::Bool(_) => 0, Self::U8(_) => 1, Self::I8(_) => 2, Self::U16(_) => 3, Self::I16(_) => 4, Self::U32(_) => 5, Self::I32(_) => 6, Self::U64(_) => 7, Self::I64(_) => 8, Self::F16(_) => 9, Self::F32(_) => 10, Self::F64(_) => 11, Self::Str(_) => 12 } }
    fn read(id: u32, d: &[u8]) -> Result<Self> {
        macro_rules! w { ($t:ty, $n:literal) => { d.as_chunks::<$n>().0.iter().map(|b| <$t>::from_le_bytes(*b)).collect() } }
        Ok(match id { 0 => Self::Bool(d.iter().map(|b| *b != 0).collect()), 1 => Self::U8(d.to_vec()), 2 => Self::I8(d.iter().map(|b| *b as i8).collect()), 3 => Self::U16(w!(u16, 2)), 4 => Self::I16(w!(i16, 2)), 5 => Self::U32(w!(u32, 4)), 6 => Self::I32(w!(i32, 4)), 7 => Self::U64(w!(u64, 8)), 8 => Self::I64(w!(i64, 8)), 9 => Self::F16(w!(u16, 2)), 10 => Self::F32(w!(f32, 4)), 11 => Self::F64(w!(f64, 8)),
            12 => { let mut v: Vec<String> = d.split(|b| *b == 0).map(|s| String::from_utf8_lossy(s).into_owned()).collect(); v.pop(); Self::Str(v) } k => return Err(XenError::unsupported(format!("Alembic values of kind {k}"))) })
    }
    fn bytes(&self) -> Vec<u8> { use bytemuck::cast_slice as c; match self { Self::Bool(v) => v.iter().map(|b| *b as u8).collect(), Self::U8(v) => v.clone(), Self::I8(v) => c(v).to_vec(), Self::U16(v) | Self::F16(v) => c(v).to_vec(), Self::I16(v) => c(v).to_vec(), Self::U32(v) => c(v).to_vec(), Self::I32(v) => c(v).to_vec(), Self::U64(v) => c(v).to_vec(), Self::I64(v) => c(v).to_vec(), Self::F32(v) => c(v).to_vec(), Self::F64(v) => c(v).to_vec(), Self::Str(v) => v.iter().flat_map(|s| s.bytes().filter(|b| *b != 0).chain([0])).collect() } }
    pub fn floats(&self) -> Option<Vec<f32>> { Some(match self { Self::F32(v) => v.clone(), Self::F64(v) => v.iter().map(|x| *x as f32).collect(), Self::F16(v) => v.iter().map(|x| crate::usd::half_to_f32(*x)).collect(), _ => return None }) }
    pub fn doubles(&self) -> Option<Vec<f64>> { if let Self::F64(v) = self { return Some(v.clone()); } Some(self.floats()?.into_iter().map(|x| x as f64).collect()) }
    pub fn ints(&self) -> Option<Vec<i32>> { Some(match self { Self::I32(v) => v.clone(), Self::U32(v) => v.iter().map(|x| *x as i32).collect(), Self::Bool(v) => v.iter().map(|x| *x as i32).collect(), Self::U8(v) => v.iter().map(|x| *x as i32).collect(), Self::I8(v) => v.iter().map(|x| *x as i32).collect(), Self::U16(v) => v.iter().map(|x| *x as i32).collect(), Self::I16(v) => v.iter().map(|x| *x as i32).collect(), Self::I64(v) => v.iter().map(|x| *x as i32).collect(), Self::U64(v) => v.iter().map(|x| *x as i32).collect(), _ => return None }) }
}
/// "a=b;c=d", in order.
pub type Meta = Vec<(String, String)>;
fn meta_of(s: &str) -> Meta { s.split(';').filter_map(|x| x.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect() }
fn meta_text(m: &Meta) -> String { m.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join(";") }

/// When samples lie: cycles of `times` that repeat every `cycle` seconds, or every time for itself (`cycle` none).
#[derive(Clone, Debug, PartialEq)]
pub struct Times { pub cycle: Option<f64>, pub times: Vec<f64> }
impl Default for Times { fn default() -> Self { Self { cycle: Some(1.0), times: vec![0.0] } } }
const ACYCLIC: f64 = f64::MAX / 32.0;
impl Times {
    pub fn at(&self, i: usize) -> f64 { let n = self.times.len().max(1); match self.cycle { Some(c) => self.times.get(i % n).copied().unwrap_or(0.0) + c * (i / n) as f64, None => self.times.get(i).or(self.times.last()).copied().unwrap_or(0.0) } }
}

/// One property: a compound of others, or samples. In a file samples stay where they are until asked for.
#[derive(Clone, Debug, Default)]
pub struct Prop { pub name: String, pub meta: Meta, pub kids: Option<Vec<Prop>>, pub scalar: bool, pub extent: usize, pub count: usize, pub times: usize, first: usize, last: usize, pod: u32, /// Place and size of each stored sample.
    spots: Vec<(usize, usize)>, /// For writing.
    refs: Vec<Ref> }
impl Prop {
    pub fn group(name: &str, meta: Meta, kids: Vec<Prop>) -> Self { Self { name: name.into(), meta, kids: Some(kids), ..Default::default() } }
    /// To write.
    pub fn new(name: &str, scalar: bool, extent: usize, times: usize, refs: Vec<Ref>, meta: Meta) -> Self { Self { name: name.into(), meta, scalar, extent, times, count: refs.len(), refs, ..Default::default() } }
    pub fn get(&self, n: &str) -> Option<&Prop> { self.kids.as_ref()?.iter().find(|p| p.name == n) }
    pub fn tag(&self, k: &str) -> Option<&str> { self.meta.iter().find(|m| m.0 == k).map(|m| m.1.as_str()) }
    /// Does it change?
    pub fn moves(&self) -> bool { self.count > 1 && self.last > 0 }
    /// Which stored sample a number stands for; two of one place are the same.
    pub fn place(&self, i: usize) -> usize { if self.count == 0 { return 0; } let i = i.min(self.count - 1); if i < self.first || self.first == 0 && self.last == 0 { 0 } else if i >= self.last { self.last + 1 - self.first } else { i + 1 - self.first } }
    pub fn sample(&self, f: &File, i: usize) -> Result<Option<Pod>> { if self.kids.is_some() || self.count == 0 { return Ok(None); } let Some((p, n)) = self.spots.get(self.place(i)).copied() else { return Ok(None) }; if n < 16 { return Pod::read(self.pod, &[]).map(Some); } Pod::read(self.pod, f.d.get(p + 16..p + n).ok_or_else(|| bad("a sample lies outside"))?).map(Some) }
}
#[derive(Clone, Debug, Default)]
pub struct Object { pub name: String, pub meta: Meta, pub props: Vec<Prop>, pub kids: Vec<Object> }
impl Object { pub fn get(&self, n: &str) -> Option<&Prop> { self.props.iter().find(|p| p.name == n) } pub fn schema(&self) -> &str { self.meta.iter().find(|m| m.0 == "schema").map_or("", |m| &m.1) } }
#[derive(Clone, Debug, Default)]
pub struct File { pub meta: Meta, pub times: Vec<Times>, pub top: Object, pub d: Arc<Vec<u8>> }

struct In<'a> { d: &'a [u8], common: Vec<Meta> }
struct At<'a> { d: &'a [u8], p: usize }
impl<'a> At<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> { let e = self.p.checked_add(n).filter(|e| *e <= self.d.len()).ok_or_else(|| bad("a list ends too early"))?; let r = &self.d[self.p..e]; self.p = e; Ok(r) }
    fn uint(&mut self, hint: u32) -> Result<usize> { let n = match hint { 0 => 1, 1 => 2, _ => 4 }; Ok(self.take(n)?.iter().rev().fold(0, |a, b| a << 8 | *b as usize)) }
    fn f64(&mut self) -> Result<f64> { Ok(f64::from_le_bytes(self.take(8)?.try_into().expect("8"))) }
    fn text(&mut self, n: usize) -> Result<String> { Ok(String::from_utf8_lossy(self.take(n)?).into_owned()) }
}
const DATA: u64 = 1 << 63;
impl In<'_> {
    fn long(&self, p: usize) -> Result<u64> { self.d.get(p..p.saturating_add(8)).map(|b| u64::from_le_bytes(b.try_into().expect("8"))).ok_or_else(|| bad("a place outside the file")) }
    fn group(&self, p: u64) -> Result<Vec<u64>> { if p & DATA != 0 { return Err(bad("data where a group should be")); } if p == 0 { return Ok(vec![]); } let p = p as usize; let n = self.long(p)? as usize; if n > self.d.len() / 8 { return Err(bad("a group too large")); } (0..n).map(|i| self.long(p + 8 + i * 8)).collect() }
    /// Where a piece of data starts, and its size.
    fn spot(&self, p: u64) -> Result<(usize, usize)> { if p & DATA == 0 { return Err(bad("a group where data should be")); } let p = (p & !DATA) as usize; if p == 0 { return Ok((0, 0)); } let n = self.long(p)? as usize; if p.checked_add(8).and_then(|a| a.checked_add(n)).is_none_or(|e| e > self.d.len()) { return Err(bad("data outside the file")); } Ok((p + 8, n)) }
    fn data(&self, p: u64) -> Result<&[u8]> { let (p, n) = self.spot(p)?; Ok(&self.d[p..p + n]) }
    fn common(&self, i: usize) -> Result<Meta> { self.common.get(i).cloned().ok_or_else(|| bad("unknown metadata")) }
    fn object(&self, p: u64, name: String, meta: Meta, deep: u32) -> Result<Object> {
        if deep > 300 { return Err(bad("objects nested too deeply")); } let k = self.group(p)?; let mut o = Object { name, meta, ..Default::default() }; let Some(first) = k.first() else { return Ok(o) }; if *first & DATA == 0 { o.props = self.props(*first, 0)?; } if k.len() < 2 || k[k.len() - 1] & DATA == 0 { return Ok(o); }
        let d = self.data(k[k.len() - 1])?; let d = &d[..d.len().saturating_sub(32)]; let mut c = At { d, p: 0 }; let mut i = 1; let mut heads = vec![]; while c.p < d.len() { let n = c.uint(2)?; let name = c.text(n)?; let m = match c.uint(0)? { 255 => { let n = c.uint(2)?; meta_of(&c.text(n)?) } i => self.common(i)? }; if i + 1 >= k.len() { return Err(bad("an object is missing")); } heads.push((k[i], name, m)); i += 1; }
        o.kids = heads.into_par_iter().map(|(p, n, m)| self.object(p, n, m, deep + 1)).collect::<Result<_>>()?; Ok(o)
    }
    fn props(&self, p: u64, deep: u32) -> Result<Vec<Prop>> {
        if deep > 100 { return Err(bad("properties nested too deeply")); } let k = self.group(p)?; let Some(last) = k.last().filter(|p| *p & DATA != 0) else { return Ok(vec![]) }; let mut c = At { d: self.data(*last)?, p: 0 }; let mut o = vec![];
        while c.p < c.d.len() {
            let at = *k.get(o.len()).filter(|_| o.len() + 1 < k.len()).ok_or_else(|| bad("a property is missing"))?; let b = c.uint(2)? as u32; let kind = b & 3; let hint = b >> 2 & 3; let mut q = Prop { scalar: kind == 1, ..Default::default() };
            if kind != 0 {
                q.pod = b >> 4 & 15; q.extent = (b >> 12 & 255) as usize; q.count = c.uint(hint)?; if b & 0x200 != 0 { q.first = c.uint(hint)?; q.last = c.uint(hint)?; } else if b & 0x800 == 0 && q.count > 0 { q.first = 1; q.last = q.count - 1; } if b & 0x100 != 0 { q.times = c.uint(hint)?; }
            }
            let n = c.uint(hint)?; q.name = c.text(n)?; q.meta = match b >> 20 & 255 { 255 => { let n = c.uint(hint)?; meta_of(&c.text(n)?) } i => self.common(i as usize)? };
            if kind == 0 { q.kids = Some(self.props(at, deep + 1)?); } else { let g = self.group(at)?; q.spots = g.iter().step_by(if kind == 1 { 1 } else { 2 }).map(|p| self.spot(*p)).collect::<Result<_>>()?; } o.push(q);
        }
        Ok(o)
    }
}
pub fn is(d: &[u8]) -> bool { d.starts_with(b"Ogawa") }
pub fn read(d: Vec<u8>) -> Result<File> {
    if d.starts_with(b"\x89HDF") { return Err(XenError::unsupported("Alembic files of the old HDF5 form")); } if !is(&d) || d.len() < 16 { return Err(XenError::invalid("not an Alembic file")); } if d[5] != 0xFF { return Err(bad("it was never finished")); }
    let mut r = In { d: &d, common: vec![vec![]] }; let g = r.group(r.long(8)?)?; if g.len() < 6 { return Err(bad("the archive has no top")); }
    let mut c = At { d: r.data(g[5])?, p: 0 }; let mut common = vec![vec![]]; while c.p < c.d.len() { let n = c.uint(0)?; common.push(meta_of(&c.text(n)?)); } let meta = meta_of(&String::from_utf8_lossy(r.data(g[3])?));
    let mut c = At { d: r.data(g[4])?, p: 0 }; let mut times = vec![]; while c.p < c.d.len() { c.uint(2)?; let cycle = c.f64()?; let n = c.uint(2)?; if n > c.d.len() / 8 { return Err(bad("too many times")); } let l = (0..n).map(|_| c.f64()).collect::<Result<Vec<_>>>()?; if l.iter().chain([&cycle]).any(|t| !t.is_finite()) { return Err(bad("a time is not a number")); } times.push(Times { cycle: if cycle >= ACYCLIC * 0.99 { None } else { Some(cycle) }, times: l }); }
    r.common = common; let top = r.object(g[2], "ABC".into(), vec![], 0)?; Ok(File { meta, times, top, d: Arc::new(d) })
}

/// MurmurHash3 x64 128 (public domain, Austin Appleby): Alembic's name of a sample's content, by which its readers keep samples.
fn digest(d: &[u8], size: u64) -> [u8; 16] {
    let (mut a, mut b) = (0u64, 0u64); let (p, q) = (0x87c3_7b91_1142_53d5u64, 0x4cf5_ad43_2745_937fu64); let mix = |mut k: u64| { k ^= k >> 33; k = k.wrapping_mul(0xff51_afd7_ed55_8ccd); k ^= k >> 33; k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53); k ^ k >> 33 }; let (blocks, tail) = d.as_chunks::<16>();
    for x in blocks { let k = u64::from_le_bytes(x[..8].try_into().expect("8")); let l = u64::from_le_bytes(x[8..].try_into().expect("8")); a ^= k.wrapping_mul(p).rotate_left(31).wrapping_mul(q); a = a.rotate_left(27).wrapping_add(b).wrapping_mul(5).wrapping_add(0x52dc_e729); b ^= l.wrapping_mul(q).rotate_left(33).wrapping_mul(p); b = b.rotate_left(31).wrapping_add(a).wrapping_mul(5).wrapping_add(0x3849_5ab5); }
    if !tail.is_empty() { let mut t = [0; 16]; t[..tail.len()].copy_from_slice(tail); let k = u64::from_le_bytes(t[..8].try_into().expect("8")); let l = u64::from_le_bytes(t[8..].try_into().expect("8")); b ^= l.wrapping_mul(q).rotate_left(33).wrapping_mul(p); a ^= k.wrapping_mul(p).rotate_left(31).wrapping_mul(q); }
    let n = d.len() as u64 ^ size.rotate_left(48); a ^= n; b ^= n; a = a.wrapping_add(b); b = b.wrapping_add(a); a = mix(a); b = mix(b); a = a.wrapping_add(b); b = b.wrapping_add(a); let mut o = [0; 16]; o[..8].copy_from_slice(&a.to_le_bytes()); o[8..].copy_from_slice(&b.to_le_bytes()); o
}
/// A sample that lies in the file: its digest and place, and what it is.
#[derive(Clone, Copy, Debug)]
pub struct Ref { key: [u8; 16], at: u64, id: u32 }
impl PartialEq for Ref { fn eq(&self, o: &Self) -> bool { self.key == o.key } }
/// Writes samples as they come, so that long animations do not pile up in memory, and the tree at the end.
pub struct Writer { w: BufWriter<std::fs::File>, tmp: PathBuf, path: PathBuf, n: u64, common: Vec<String>, at: HashMap<String, u8>, same: HashMap<[u8; 16], u64>, most: Vec<u32>, err: Option<std::io::Error> }
impl Writer {
    pub fn create(path: &Path) -> Result<Self> {
        let name = path.file_name().ok_or_else(|| XenError::file(path, "not a file name"))?.to_string_lossy(); let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id())); let f = std::fs::File::create(&tmp).map_err(|e| XenError::file(&tmp, e))?;
        let mut w = Self { w: BufWriter::with_capacity(1 << 20, f), tmp, path: path.into(), n: 0, common: vec![], at: HashMap::new(), same: HashMap::new(), most: vec![1], err: None }; w.put(b"Ogawa\xff\x00\x01"); w.put(&[0; 8]); Ok(w)
    }
    fn put(&mut self, d: &[u8]) { if self.err.is_none() && let Err(e) = self.w.write_all(d) { self.err = Some(e); } self.n += d.len() as u64; }
    fn data(&mut self, d: &[&[u8]]) -> u64 { let n: usize = d.iter().map(|d| d.len()).sum(); if n == 0 { return DATA; } let p = self.n; self.put(&(n as u64).to_le_bytes()); for d in d { self.put(d); } p | DATA }
    fn group(&mut self, k: &[u64]) -> u64 { if k.is_empty() { return 0; } let p = self.n; self.put(&(k.len() as u64).to_le_bytes()); for k in k { self.put(&k.to_le_bytes()); } p }
    pub fn add(&mut self, l: &[&Pod]) -> Vec<Ref> { let l: Vec<(Vec<u8>, [u8; 16], u32)> = l.par_iter().map(|d| { let b = d.bytes(); let k = digest(&b, d.id() as u64); (b, k, d.id()) }).collect(); l.into_iter().map(|(b, key, id)| { let at = match self.same.get(&key) { Some(a) => *a, None => { let a = self.data(&[&key, &b]); self.same.insert(key, a); a } }; Ref { key, at, id } }).collect() }
    /// The number of a piece of metadata, or 255: it follows in place.
    fn meta(&mut self, m: &Meta) -> (u8, String) { let s = meta_text(m); if s.is_empty() { return (0, s); } if let Some(i) = self.at.get(&s) { return (*i, s); } if s.len() < 256 && self.common.len() < 254 { self.common.push(s.clone()); let i = self.common.len() as u8; self.at.insert(s.clone(), i); return (i, s); } (255, s) }
    fn props(&mut self, l: &[Prop]) -> u64 {
        if l.is_empty() { return 0; } let mut k = vec![]; let mut h = vec![];
        for p in l {
            let (mi, text) = self.meta(&p.meta); let mut b = 0u32; let mut nums = vec![];
            if let Some(kids) = &p.kids { k.push(self.props(kids)); } else {
                let n = p.refs.len(); let mut change = (1..n).filter(|i| p.refs[*i] != p.refs[i - 1]); let first = change.next().unwrap_or(0); let last = change.next_back().unwrap_or(first);
                // The first, then every one between the first change and the last.
                let mut stored: Vec<u64> = vec![]; for i in (0..n.min(1)).chain(if first == 0 { 0..0 } else { first..last + 1 }) { stored.push(p.refs[i].at); if !p.scalar { stored.push(DATA); } } k.push(self.group(&stored));
                b |= if p.scalar { 1 } else { 2 } | p.refs.first().map_or(0, |r| r.id) << 4 | 0x400 | (p.extent as u32) << 12; nums.push(n); if first == 0 { b |= 0x800; } else if first != 1 || last != n - 1 { b |= 0x200; nums.extend([first, last]); } if p.times != 0 { b |= 0x100; nums.push(p.times); } while self.most.len() <= p.times { self.most.push(0); } self.most[p.times] = self.most[p.times].max(n as u32);
            }
            let big = nums.iter().copied().chain([p.name.len(), text.len()]).max().unwrap_or(0); let hint = if big < 256 { 0u32 } else if big < 65536 { 1 } else { 2 }; b |= hint << 2 | (mi as u32) << 20; h.extend(b.to_le_bytes()); let put = |h: &mut Vec<u8>, x: usize| h.extend(&(x as u32).to_le_bytes()[..1 << hint]); for n in nums { put(&mut h, n); } put(&mut h, p.name.len()); h.extend(p.name.as_bytes()); if mi == 255 { put(&mut h, text.len()); h.extend(text.as_bytes()); }
        }
        k.push(self.data(&[&h])); self.group(&k)
    }
    fn object(&mut self, x: &Object) -> u64 { let mut k = vec![self.props(&x.props)]; let from = self.n; let mut h = vec![]; for c in &x.kids { k.push(self.object(c)); let (i, t) = self.meta(&c.meta); h.extend((c.name.len() as u32).to_le_bytes()); h.extend(c.name.as_bytes()); h.push(i); if i == 255 { h.extend((t.len() as u32).to_le_bytes()); h.extend(t.as_bytes()); } } let own = digest(&h, k[0]); let under = digest(&h, self.n - from); k.push(self.data(&[&h, &own, &under])); self.group(&k) }
    /// `times[0]` stands for things that do not move.
    pub fn finish(mut self, meta: &Meta, times: &[Times], top: &Object) -> Result<()> {
        let top = self.object(top); let (a, b) = (self.data(&[&0u32.to_le_bytes()]), self.data(&[&10805u32.to_le_bytes()])); let m = self.data(&[meta_text(meta).as_bytes()]); let mut t: Vec<u8> = vec![]; for (i, x) in times.iter().enumerate() { t.extend(self.most.get(i).copied().unwrap_or(0).to_le_bytes()); t.extend(x.cycle.unwrap_or(ACYCLIC).to_le_bytes()); t.extend((x.times.len() as u32).to_le_bytes()); for x in &x.times { t.extend(x.to_le_bytes()); } } let t = self.data(&[&t]);
        let c: Vec<u8> = self.common.iter().flat_map(|s| std::iter::once(s.len() as u8).chain(s.bytes())).collect(); let c = self.data(&[&c]); let root = self.group(&[a, b, top, m, t, c]); let done = match self.err.take() { Some(e) => Err(e), None => self.w.flush().and_then(|()| self.w.seek(std::io::SeekFrom::Start(8))).and_then(|_| self.w.write_all(&root.to_le_bytes())).and_then(|()| self.w.flush()) }; let (tmp, path) = (std::mem::take(&mut self.tmp), self.path.clone()); drop(self);
        done.and_then(|()| std::fs::rename(&tmp, &path)).map_err(|e| { let _ = std::fs::remove_file(&tmp); XenError::file(&path, e) })
    }
}
/// What was begun and not finished goes.
impl Drop for Writer { fn drop(&mut self) { if !self.tmp.as_os_str().is_empty() { let _ = std::fs::remove_file(&self.tmp); } } }

/// The tree in words, for looking into a file.
pub fn describe(f: &File) -> String {
    fn meta(m: &Meta) -> String { if m.is_empty() { String::new() } else { format!(" [{}]", meta_text(m)) } }
    fn props(f: &File, l: &[Prop], n: usize, o: &mut String) { for p in l { let _ = write!(o, "{:n$}.{}", "", p.name); if let Some(k) = &p.kids { let _ = writeln!(o, "{}", meta(&p.meta)); props(f, k, n + 2, o); continue; } let s = p.sample(f, 0).ok().flatten(); let mut t = format!("{s:?}"); if t.len() > 160 { t.truncate((0..=160).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0)); } let _ = writeln!(o, " {} x{} n{} t{} {}..{} {}{}", if p.scalar { "scalar" } else { "array" }, p.extent, p.count, p.times, p.first, p.last, t, meta(&p.meta)); } }
    fn object(f: &File, x: &Object, n: usize, o: &mut String) { let _ = writeln!(o, "{:n$}{}{}", "", x.name, meta(&x.meta)); props(f, &x.props, n + 2, o); for k in &x.kids { object(f, k, n + 2, o); } }
    let mut o = format!("{}\n{:?}\n", meta_text(&f.meta), f.times); object(f, &f.top, 0, &mut o); o
}
