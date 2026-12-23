//! Reading the binary form (.usdc), after the public layout of OpenUSD's crate files.
use super::*;
use rayon::prelude::*;
use std::collections::HashMap;

pub use super::binary_write::write;
type R<T> = Result<T>;
/// Shorter arrays are never compressed.
pub(super) const PLAIN: usize = 16;

/// TfFastCompression: LZ4, in chunks when large.
fn unpack(d: &[u8], size: usize) -> R<Vec<u8>> {
    let (&n, mut d) = d.split_first().ok_or_else(|| bad("an empty section"))?; if n == 0 { return crate::lz4::unpack(d, size); }
    let short = || bad("a section ends too early"); let mut o = Vec::with_capacity(size);
    for _ in 0..n { let l = d.get(..4).and_then(|b| usize::try_from(i32::from_le_bytes(b.try_into().ok()?)).ok()).ok_or_else(short)?; let p = d.get(4..4 + l).ok_or_else(short)?; o.extend(crate::lz4::unpack(p, size - o.len())?); d = &d[4 + l..]; } Ok(o)
}
macro_rules! ints { ($name:ident, $t:ty, $a:ty, $b:ty) => {
    /// Differences between neighbours: the commonest one, a two-bit size for each, then the others in as few bytes as they need.
    fn $name(d: &[u8], n: usize) -> R<Vec<$t>> {
        const W: usize = size_of::<$t>(); if n == 0 { return Ok(vec![]); } let d = unpack(d, W + n.div_ceil(4) + n * W)?; let short = || bad("a list of numbers ends too early");
        let common = <$t>::from_le_bytes(d.get(..W).ok_or_else(short)?.try_into().expect("sized")); let codes = d.get(W..W + n.div_ceil(4)).ok_or_else(short)?; let mut v = &d[W + n.div_ceil(4)..]; let mut o = Vec::with_capacity(n); let mut at: $t = 0;
        for i in 0..n {
            let mut take = |k: usize| -> R<&[u8]> { let (a, b) = v.split_at_checked(k).ok_or_else(short)?; v = b; Ok(a) };
            let x = match codes[i / 4] >> (i % 4 * 2) & 3 { 0 => common, 1 => <$a>::from_le_bytes(take(size_of::<$a>())?.try_into().expect("sized")) as $t, 2 => <$b>::from_le_bytes(take(size_of::<$b>())?.try_into().expect("sized")) as $t, _ => <$t>::from_le_bytes(take(W)?.try_into().expect("sized")) };
            at = at.wrapping_add(x); o.push(at);
        }
        Ok(o)
    }
} }
ints!(ints32, i32, i8, i16); ints!(ints64, i64, i16, i32);

struct File<'a> { d: &'a [u8], ver: [u8; 3], tokens: Vec<String>, strings: Vec<u32>, paths: Vec<String> }
#[derive(Clone, Copy)]
struct At<'a> { d: &'a [u8], p: usize }
impl<'a> At<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> { let e = self.p.checked_add(n).filter(|e| *e <= self.d.len()).ok_or_else(|| bad("it ends too early"))?; let r = &self.d[self.p..e]; self.p = e; Ok(r) }
    fn u32(&mut self) -> R<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4"))) }
    fn u64(&mut self) -> R<u64> { Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8"))) }
    fn f64(&mut self) -> R<f64> { Ok(f64::from_bits(self.u64()?)) }
    fn len(&mut self) -> R<usize> { let n = self.u64()?; if n > self.d.len() as u64 * 300 { return Err(bad("an impossible length")); } Ok(n as usize) }
    fn packed(&mut self) -> R<&'a [u8]> { let n = self.len()?; self.take(n) }
    /// Goes where the distance written here leads.
    fn jump(&mut self) -> R<()> { let at = self.p as i64; let n = self.u64()? as i64; self.p = at.checked_add(n).filter(|p| *p >= 0 && *p <= self.d.len() as i64).ok_or_else(|| bad("a jump out of the file"))? as usize; Ok(()) }
}
fn cast<T: bytemuck::AnyBitPattern + bytemuck::NoUninit>(d: &[u8]) -> Vec<T> { bytemuck::pod_collect_to_vec(d) }

impl<'a> File<'a> {
    fn token(&self, i: u32) -> R<String> { self.tokens.get(i as usize).cloned().ok_or_else(|| bad("a word it does not have")) }
    fn string(&self, i: u32) -> R<String> { self.token(*self.strings.get(i as usize).ok_or_else(|| bad("a text it does not have"))?) }
    fn path(&self, i: u32) -> R<String> { self.paths.get(i as usize).cloned().ok_or_else(|| bad("a path it does not have")) }
    fn at(&self, low: u64) -> R<At<'a>> { Ok(At { d: self.d, p: usize::try_from(low & 0xFFFF_FFFF_FFFF).map_err(|_| bad("an impossible place"))? }) }
    fn array(&self, w: usize, s: Scalar, packed: bool, mut c: At<'a>) -> R<Val> {
        if self.ver < [0, 5, 0] { c.u32()?; } let n = if self.ver < [0, 7, 0] { c.u32()? as usize } else { c.len()? }; let packed = packed && n >= PLAIN;
        let room = |k: usize| n.checked_mul(k).filter(|x| *x <= self.d.len()).ok_or_else(|| bad("an array longer than the file"));
        Ok(match s {
            Scalar::Bool => Val::B(c.take(n)?.iter().map(|b| *b != 0).collect()), Scalar::UChar => Val::L(c.take(n)?.iter().map(|b| *b as i64).collect()),
            Scalar::Int | Scalar::UInt => { let v: Vec<i32> = if packed { ints32(c.packed()?, n)? } else { cast(c.take(room(4 * w)?)?) }; if s == Scalar::Int { Val::I(Arr { w, many: true, v }) } else { Val::L(v.iter().map(|x| *x as u32 as i64).collect()) } }
            Scalar::Int64 | Scalar::UInt64 => Val::L(if packed { ints64(c.packed()?, n)? } else { cast(c.take(room(8)?)?) }),
            Scalar::Half | Scalar::Float | Scalar::Double if packed && w == 1 => {
                let v: Vec<f64> = match c.take(1)?[0] {
                    b'i' => ints32(c.packed()?, n)?.iter().map(|x| *x as f64).collect(),
                    b't' => {
                        let l = c.u32()? as usize; if l > self.d.len() / 2 { return Err(bad("an impossible table")); }
                        let t: Vec<f64> = match s { Scalar::Half => cast::<u16>(c.take(l * 2)?).iter().map(|h| half_to_f32(*h) as f64).collect(), Scalar::Float => cast::<f32>(c.take(l * 4)?).iter().map(|x| *x as f64).collect(), _ => cast(c.take(l * 8)?) };
                        ints32(c.packed()?, n)?.iter().map(|i| t.get(*i as usize).copied().ok_or_else(|| bad("a number outside its table"))).collect::<R<_>>()?
                    }
                    _ => return Err(bad("an unknown packing")),
                };
                if s == Scalar::Double { Val::D(Arr { w, many: true, v }) } else { Val::vecs(1, v.iter().map(|x| *x as f32).collect()) }
            }
            Scalar::Float => Val::vecs(w, cast(c.take(room(4 * w)?)?)), Scalar::Half => Val::vecs(w, cast::<u16>(c.take(room(2 * w)?)?).iter().map(|h| half_to_f32(*h)).collect()), Scalar::Double => Val::D(Arr { w, many: true, v: cast(c.take(room(8 * w)?)?) }),
            Scalar::Text | Scalar::Token | Scalar::Asset => {
                let v = cast::<u32>(c.take(room(4)?)?); let v = v.iter().map(|i| if s == Scalar::Token { self.token(*i) } else { self.string(*i) }).collect::<R<Vec<_>>>()?;
                match s { Scalar::Text => Val::Texts(v), Scalar::Token => Val::Tokens(v), _ => Val::Assets(v) }
            }
            Scalar::Unknown => Val::Other,
        })
    }
    fn ops<T>(&self, c: &mut At<'a>, one: impl Fn(&mut At<'a>) -> R<T>) -> R<ListOp<T>> {
        let h = c.take(1)?[0]; let mut o = ListOp::default(); if h & 1 != 0 { o.explicit = Some(vec![]); }
        for bit in [2u8, 4, 32, 64, 8, 16] {
            if h & bit == 0 { continue; }
            let n = c.len()?; let mut v = Vec::new(); for _ in 0..n { v.push(one(c)?); }
            match bit { 2 => o.explicit = Some(v), 4 | 64 => o.append.extend(v), 32 => o.prepend = v, 8 => o.delete = v, _ => {} }
        }
        Ok(o)
    }
    fn reference(&self, c: &mut At<'a>, payload: bool, depth: u32) -> R<Ref> {
        let mut r = Ref { asset: self.string(c.u32()?)?, path: self.path(c.u32()?).unwrap_or_default(), offset: 0.0, scale: 1.0 };
        if !payload || self.ver >= [0, 8, 0] { r.offset = c.f64()?; r.scale = c.f64()?; }
        if !payload { self.dict(c, depth)?; } Ok(r)
    }
    fn dict(&self, c: &mut At<'a>, depth: u32) -> R<IndexMap<String, (String, Val)>> {
        if depth > 64 { return Err(bad("too deep")); }
        let n = c.len()?; let mut o = IndexMap::new(); for _ in 0..n { let k = self.string(c.u32()?)?; c.jump()?; let r = c.u64()?; let v = self.value(r, depth + 1)?; o.insert(k, (type_of(r, &v), v)); } Ok(o)
    }
    /// A value from the word that stands for it: what it is, and itself or its place.
    fn value(&self, r: u64, depth: u32) -> R<Val> {
        let (many, inline, packed, id, low) = (r >> 63 & 1 == 1, r >> 62 & 1 == 1, r >> 61 & 1 == 1, (r >> 48) as u8, r & 0xFFFF_FFFF_FFFF); let mut c = if inline { At { d: self.d, p: 0 } } else { self.at(low)? };
        let Some((s, w)) = by_id(id) else {
            return Ok(match id {
                31 => Val::Dict(if inline { IndexMap::new() } else { self.dict(&mut c, depth)? }), 32 => Val::TokenOp(self.ops(&mut c, |c| self.token(c.u32()?))?), 33 => Val::TextOp(self.ops(&mut c, |c| self.string(c.u32()?))?), 34 => Val::PathOp(self.ops(&mut c, |c| self.path(c.u32()?))?),
                35 | 55 => Val::RefOp(self.ops(&mut c, |c| self.reference(c, id == 55, depth + 1))?), 47 => Val::RefOp(ListOp { explicit: Some(vec![self.reference(&mut c, true, depth + 1)?]), ..Default::default() }),
                40 | 41 | 50 => { let n = c.len()?; let mut v = vec![]; for _ in 0..n { let i = c.u32()?; v.push(match id { 40 => self.path(i)?, 41 => self.token(i)?, _ => self.string(i)? }); } if id == 50 { Val::Texts(v) } else { Val::Tokens(v) } }
                42..=44 => Val::Int(low as i64), 45 => { let n = c.len()?; let mut o = IndexMap::new(); for _ in 0..n { let k = self.string(c.u32()?)?; o.insert(k, self.string(c.u32()?)?); } Val::Names(o) }
                48 => { let n = c.len()?; Val::D(Arr { w: 1, many: true, v: cast(c.take(n.checked_mul(8).ok_or_else(|| bad("an impossible length"))?)?) }) } 51 => Val::Block, _ => Val::Other,
            });
        };
        let quat = matches!(id, 16..=18);
        if many { if low == 0 { return Ok(super::text::empty(Kind { s, w, id, quat, many })); } let v = self.array(w, s, packed, c)?; return Ok(if quat { turn(v) } else { v }); }
        if inline {
            let four = [0, 8, 16, 24].map(|b| (low >> b) as u8 as i8);
            return Ok(match (s, w) {
                (Scalar::Bool, _) => Val::Bool(low != 0), (Scalar::UChar | Scalar::UInt | Scalar::UInt64, 1) => Val::Int(low as i64), (Scalar::Int | Scalar::Int64, 1) => Val::Int(low as u32 as i32 as i64), (Scalar::Half, 1) => Val::Num(half_to_f32(low as u16) as f64), (Scalar::Float | Scalar::Double, 1) => Val::Num(f32::from_bits(low as u32) as f64),
                (Scalar::Text, _) => Val::Text(self.string(low as u32)?), (Scalar::Token, _) => Val::Token(self.token(low as u32)?), (Scalar::Asset, _) => Val::Asset(self.token(low as u32)?),
                // A matrix with nothing off its diagonal.
                (Scalar::Double, _) if matches!(id, 13..=15) => { let n = id as usize - 11; Val::D(Arr { w, many: false, v: (0..n * n).map(|i| if i % (n + 1) == 0 { four[i / n] as f64 } else { 0.0 }).collect() }) }
                (Scalar::Int, w) => Val::I(Arr { w, many: false, v: four[..w].iter().map(|x| *x as i32).collect() }), (Scalar::Double, w) => Val::D(Arr { w, many: false, v: four[..w].iter().map(|x| *x as f64).collect() }), (_, w) => Val::tuple(&four[..w].iter().map(|x| *x as f32).collect::<Vec<_>>()),
            });
        }
        let one = |c: &mut At<'a>| -> R<Vec<f64>> { (0..w).map(|_| Ok(match s { Scalar::Half => half_to_f32(u16::from_le_bytes(c.take(2)?.try_into().expect("2"))) as f64, Scalar::Float => f32::from_bits(c.u32()?) as f64, _ => c.f64()? })).collect() };
        let v = match (s, w) {
            (Scalar::Int64 | Scalar::UInt64, _) => Val::Int(c.u64()? as i64), (Scalar::Int | Scalar::UInt, 1) => Val::Int(c.u32()? as i32 as i64), (Scalar::Int, w) => Val::I(Arr { w, many: false, v: (0..w).map(|_| Ok(c.u32()? as i32)).collect::<R<_>>()? }), (Scalar::Double | Scalar::Float | Scalar::Half, 1) => Val::Num(one(&mut c)?[0]),
            (Scalar::Double, w) => Val::D(Arr { w, many: false, v: one(&mut c)? }), (Scalar::Float | Scalar::Half, _) => Val::tuple(&one(&mut c)?.iter().map(|x| *x as f32).collect::<Vec<_>>()), _ => return Err(bad("a value of an odd form")),
        };
        Ok(if quat { turn(v) } else { v })
    }
    fn samples(&self, r: u64) -> R<Vec<(f64, Val)>> {
        let mut c = self.at(r)?; c.jump()?; let times = self.value(c.u64()?, 0)?.doubles().ok_or_else(|| bad("times that are no numbers"))?; c.jump()?;
        let n = c.len()?; if n != times.len() { return Err(bad("as many times as values are needed")); }
        let reps: Vec<u64> = (0..n).map(|_| c.u64()).collect::<R<_>>()?; reps.par_iter().zip(times).map(|(r, t)| Ok((t, self.value(*r, 0)?))).collect()
    }
}
/// Quaternions keep their real part last here and first everywhere else.
fn turn(v: Val) -> Val { fn t<T: Copy>(v: Vec<T>) -> Vec<T> { v.as_chunks::<4>().0.iter().flat_map(|c| [c[3], c[0], c[1], c[2]]).collect() } match v { Val::F(a) => Val::F(Arr { v: t(a.v), ..a }), Val::D(a) => Val::D(Arr { v: t(a.v), ..a }), v => v } }
const NAMES: [&str; 30] = ["bool", "uchar", "int", "uint", "int64", "uint64", "half", "float", "double", "string", "token", "asset", "matrix2d", "matrix3d", "matrix4d", "quatd", "quatf", "quath", "double2", "float2", "half2", "int2", "double3", "float3", "half3", "int3", "double4", "float4", "half4", "int4"];
fn name_of(id: u8) -> Option<&'static str> { if id == 56 { return Some("double"); } NAMES.get((id as usize).checked_sub(1)?).copied() }
fn by_id(id: u8) -> Option<(Scalar, usize)> { let k = kind(name_of(id)?); Some((k.s, k.w)) }
fn type_of(r: u64, v: &Val) -> String { if matches!(v, Val::Dict(_)) { return "dictionary".into(); } let id = (r >> 48) as u8; let n = name_of(id).unwrap_or("token"); if r >> 63 == 1 || id == 41 || id == 50 { format!("{n}[]") } else { n.into() } }

/// The owner of a path, its last part, and whether that is a property.
pub(super) fn split(p: &str) -> (&str, &str, bool) {
    if p == "/" || p.is_empty() { return ("", "", false); }
    if p.ends_with('}') { let i = p.rfind('{').unwrap_or(0); return (&p[..i], &p[i..], false); }
    let s = p.rfind(['/', '}']).unwrap_or(0); let own = p.as_bytes()[s] == b'}';
    match p[s..].find('.') { Some(d) => (&p[..s + d], &p[s + d + 1..], true), None => (if own { &p[..s + 1] } else if s == 0 { "/" } else { &p[..s] }, &p[s + 1..], false) }
}
enum Item { Prim(Prim, Vec<String>, Vec<String>), Prop(Prop), None }
type Prims = HashMap<String, (Prim, Vec<String>, Vec<String>)>;

pub fn read(d: &[u8]) -> R<Layer> {
    if d.len() < 88 { return Err(bad("it ends too early")); }
    let ver = [d[8], d[9], d[10]]; if ver[0] != 0 || ver < [0, 4, 0] { return Err(XenError::unsupported(format!("USD crate files of version {}.{}.{}", ver[0], ver[1], ver[2]))); }
    let mut c = At { d, p: 16 }; let toc = c.u64()?; c.p = usize::try_from(toc).map_err(|_| bad("no table of contents"))?; let mut sec: HashMap<String, At> = HashMap::new();
    for _ in 0..c.len()? { let n = c.take(16)?; let n = String::from_utf8_lossy(&n[..n.iter().position(|b| *b == 0).unwrap_or(16)]).into_owned(); let (a, l) = (c.u64()? as usize, c.u64()? as usize); let e = a.checked_add(l).filter(|e| *e <= d.len()).ok_or_else(|| bad("a section outside the file"))?; sec.insert(n, At { d: &d[..e], p: a }); }
    let get = |n: &str| sec.get(n).copied().ok_or_else(|| bad(format!("it has no {n}"))); let mut f = File { d, ver, tokens: vec![], strings: vec![], paths: vec![] };
    let mut c = get("TOKENS")?; let n = c.len()?; let size = c.len()?; let t = unpack(c.packed()?, size)?; f.tokens = t.split(|b| *b == 0).take(n).map(|b| String::from_utf8_lossy(b).into_owned()).collect();
    let mut c = get("STRINGS")?; let n = c.len()?; f.strings = (0..n).map(|_| c.u32()).collect::<R<_>>()?;
    let mut c = get("FIELDS")?; let n = c.len()?; let names = ints32(c.packed()?, n)?; let reps = unpack(c.packed()?, n * 8)?; let fields: Vec<(String, u64)> = names.iter().zip(reps.as_chunks::<8>().0).map(|(t, r)| Ok((f.token(*t as u32)?, u64::from_le_bytes(*r)))).collect::<R<_>>()?;
    let mut c = get("FIELDSETS")?; let n = c.len()?; let sets = ints32(c.packed()?, n)?;
    let mut c = get("PATHS")?; let n = c.len()?; let m = c.len()?; let (index, words, jumps) = (ints32(c.packed()?, m)?, ints32(c.packed()?, m)?, ints32(c.packed()?, m)?); f.paths = vec![String::new(); n];
    let mut stack: Vec<(usize, String)> = vec![(0, String::new())]; let mut steps = 0;
    while let Some((mut i, mut parent)) = stack.pop() {
        while i < m {
            steps += 1; if steps > m { return Err(bad("its paths loop")); }
            let here = if parent.is_empty() { "/".to_string() } else { let w = f.token(words[i].unsigned_abs())?; if words[i] < 0 { format!("{parent}.{w}") } else if w.starts_with(['{', '[']) || parent.ends_with(['/', '}']) { format!("{parent}{w}") } else { format!("{parent}/{w}") } };
            *f.paths.get_mut(index[i] as usize).ok_or_else(|| bad("a path outside its list"))? = here.clone();
            // Above 0: a child, and a sibling so far on; -1: only a child; 0: only a sibling; -2: neither.
            let j = jumps[i]; if j > 0 { stack.push((i + j as usize, parent.clone())); } if j == -2 { break; } if j != 0 { parent = here; } i += 1;
        }
    }
    let mut c = get("SPECS")?; let n = c.len()?; let (paths, set, types) = (ints32(c.packed()?, n)?, ints32(c.packed()?, n)?, ints32(c.packed()?, n)?);
    let items: Vec<(String, Item)> = (0..n).into_par_iter().map(|i| {
        let path = f.path(paths[i] as u32)?; let mut l: Vec<(&str, u64)> = vec![]; for x in sets.get(set[i] as usize..).unwrap_or_default() { if *x == -1 { break; } let x = fields.get(*x as usize).ok_or_else(|| bad("a field it does not have"))?; l.push((&x.0, x.1)); }
        let item = match types[i] {
            6 | 7 | 10 | 11 => {
                let mut p = Prim { spec: if types[i] == 6 { Spec::Over } else { Spec::Def }, ..Default::default() }; let (mut kids, mut props) = (vec![], vec![]);
                for (k, r) in l { match (k, f.value(r, 0)?) { ("variantSetChildren" | "variantChildren", _) => {} ("primChildren", Val::Tokens(v)) => kids = v, ("properties", Val::Tokens(v)) => props = v, ("specifier", Val::Int(i)) => p.spec = [Spec::Def, Spec::Over, Spec::Class][(i as usize).min(2)], ("typeName", v) => p.ty = v.text().unwrap_or("").into(), (k, v) => { p.meta.insert(k.into(), v); } } }
                Item::Prim(p, kids, props)
            }
            1 | 8 => {
                let mut p = Prop { rel: types[i] == 8, ..Default::default() };
                for (k, r) in l {
                    if k == "timeSamples" { p.samples = f.samples(r)?; continue; }
                    match (k, f.value(r, 0)?) { ("connectionChildren" | "targetChildren", _) => {} ("typeName", v) => p.ty = v.text().unwrap_or("").into(), ("custom", v) => p.custom = v == Val::Bool(true), ("variability", v) => p.uniform = v == Val::Int(1), ("default", v) => p.value = Some(v), ("connectionPaths" | "targetPaths", Val::PathOp(l)) => p.targets = Some(l), (k, v) => { p.meta.insert(k.into(), v); } }
                }
                Item::Prop(p)
            }
            _ => Item::None,
        };
        Ok((path, item))
    }).collect::<R<_>>()?;
    // Together again: properties and children in the order their owner lists them, variants by their paths.
    let mut props: HashMap<String, Vec<(String, Prop)>> = HashMap::new(); let mut prims: Prims = HashMap::new(); let mut var: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (path, x) in items {
        match x {
            Item::Prop(p) => { let (own, name, _) = split(&path); props.entry(own.into()).or_default().push((name.into(), p)); }
            Item::Prim(p, k, q) => { if path.ends_with('}') { let (own, last, _) = split(&path); if let Some((s, v)) = last[1..last.len() - 1].split_once('=') && !v.is_empty() { var.entry(own.into()).or_default().push((s.into(), v.into())); } } prims.insert(path, (p, k, q)); }
            Item::None => {}
        }
    }
    for (path, mut l) in props { if let Some(p) = prims.get_mut(&path) { let at: HashMap<&str, usize> = p.2.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect(); l.sort_by_key(|x| at.get(x.0.as_str()).copied().unwrap_or(usize::MAX)); p.0.props = l.into_iter().collect(); } }
    fn build(path: &str, prims: &mut Prims, var: &mut HashMap<String, Vec<(String, String)>>, depth: u32) -> R<Option<Prim>> {
        if depth > 500 { return Err(bad("too deep")); }
        let Some((mut p, kids, _)) = prims.remove(path) else { return Ok(None) };
        for k in kids { let q = if path.ends_with(['/', '}']) { format!("{path}{k}") } else { format!("{path}/{k}") }; if let Some(mut x) = build(&q, prims, var, depth + 1)? { x.name = k; p.kids.push(x); } }
        for (s, v) in var.remove(path).unwrap_or_default() { if let Some(mut x) = build(&format!("{path}{{{s}={v}}}"), prims, var, depth + 1)? { x.name = v.clone(); p.variants.entry(s).or_default().insert(v, x); } }
        Ok(Some(p))
    }
    let root = build("/", &mut prims, &mut var, 0)?.ok_or_else(|| bad("it has no root"))?; Ok(Layer { meta: root.meta, kids: root.kids })
}
