//! The container: header, compression, block list, and the file's own struct table (DNA1). Nothing here knows any datablock.
//! Every offset is checked, so a damaged file gives an error, never a panic.
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::{Result, XenError};

const MAX_BYTES: u64 = 16 << 30;

fn bad(m: impl Into<String>) -> XenError { XenError::invalid(format!("damaged .blend file: {}", m.into())) }

#[derive(Debug)]
pub struct Field { pub name: String, pub ty: u32, pub ptr: u8, pub count: usize, pub dims: Vec<usize>, pub offset: usize, /// Of one element.
    pub elem: usize }
#[derive(Debug)]
pub struct Struct { pub ty: u32, pub size: usize, pub fields: Vec<Field>, index: HashMap<String, u32> }
impl Struct { pub fn field(&self, name: &str) -> Option<&Field> { self.index.get(name).map(|&i| &self.fields[i as usize]) } }

#[derive(Clone, Copy, Debug)]
pub struct Block { pub code: [u8; 4], pub sdna: u32, pub old: u64, pub offset: usize, pub len: usize, pub count: usize, /// Index of the datablock (ID) block this one belongs to.
    pub owner: u32 }

/// An opened file: raw bytes, the blocks in them, and the struct layouts that explain them.
pub struct BlendFile {
    pub data: Vec<u8>, pub blocks: Vec<Block>, pub types: Vec<String>, pub type_struct: Vec<Option<u32>>, pub structs: Vec<Struct>, by_name: HashMap<String, u32>,
    /// e.g. 502 for 5.2.
    pub version: u32,
    /// Block numbers sorted by (owner, old pointer), and datablocks by old pointer.
    local: Vec<u32>, ids: HashMap<u64, u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Num { I8, U8, I16, U16, I32, U32, I64, U64, F32, F64, Other }
pub(crate) fn num(t: &str) -> Num {
    match t { "char" | "uchar" | "bool" => Num::U8, "int8_t" => Num::I8, "short" => Num::I16, "ushort" => Num::U16, "int" => Num::I32, "uint32_t" => Num::U32, "int64_t" => Num::I64, "uint64_t" => Num::U64, "float" => Num::F32, "double" => Num::F64, _ => Num::Other }
}

struct Cur<'a> { d: &'a [u8], p: usize }
impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> { let e = self.p.checked_add(n).filter(|&e| e <= self.d.len()).ok_or_else(|| bad("it ends too early"))?; let r = &self.d[self.p..e]; self.p = e; Ok(r) }
    fn u16(&mut self) -> Result<usize> { let b = self.take(2)?; Ok(u16::from_le_bytes([b[0], b[1]]) as usize) }
    fn u32(&mut self) -> Result<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes"))) }
    fn u64(&mut self) -> Result<u64> { Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes"))) }
    fn align(&mut self) { self.p = self.p.next_multiple_of(4); }
    fn tag(&mut self, t: &[u8; 4]) -> Result<()> { if self.take(4)? == t { Ok(()) } else { Err(bad(format!("no {} section in its struct table", String::from_utf8_lossy(t)))) } }
    fn strings(&mut self) -> Result<Vec<&'a str>> {
        let n = self.u32()? as usize; if n > self.d.len() { return Err(bad("impossible name count")); }
        let mut o = Vec::with_capacity(n);
        for _ in 0..n { let r = &self.d[self.p..]; let e = r.iter().position(|&b| b == 0).ok_or_else(|| bad("unterminated name"))?; o.push(std::str::from_utf8(&r[..e]).map_err(|_| bad("bad name"))?); self.p += e + 1; }
        self.align(); Ok(o)
    }
}

/// Blender writes many independent zstd frames and a seek table at the end, so they decode in parallel.
fn unzstd(d: &[u8]) -> Result<Vec<u8>> {
    let cap = MAX_BYTES.min((256 << 20) + d.len() as u64 * 2000);
    let too_big = || bad(format!("it unpacks to more than {} MB, which its {} MB cannot hold", cap >> 20, d.len() >> 20));
    let one = |src: &[u8], limit: u64| -> Result<Vec<u8>> {
        use std::io::Read;
        let mut o = vec![]; zstd::stream::read::Decoder::new(src).and_then(|r| r.take(limit + 1).read_to_end(&mut o)).map_err(|e| bad(format!("compressed data: {e}")))?;
        if o.len() as u64 > limit { return Err(too_big()); }
        Ok(o)
    };
    if let Some(f) = seek_table(d) {
        if f.iter().map(|x| x.1 as u64).sum::<u64>() > cap { return Err(too_big()); }
        let mut at = 0; let jobs: Vec<(&[u8], usize)> = f.iter().map(|&(c, u)| { let s = &d[at..at + c]; at += c; (s, u) }).collect();
        let parts: Vec<Vec<u8>> = jobs.par_iter().map(|&(s, u)| { let o = one(s, u as u64)?; if o.len() == u { Ok(o) } else { Err(bad("a compressed frame has the wrong size")) } }).collect::<Result<_>>()?;
        let mut o = Vec::with_capacity(parts.iter().map(|p| p.len()).sum()); for p in parts { o.extend_from_slice(&p); }
        return Ok(o);
    }
    one(d, cap)
}
/// (compressed, unpacked) sizes, when they account for the file exactly.
fn seek_table(d: &[u8]) -> Option<Vec<(usize, usize)>> {
    let n = d.len(); let u = |p: usize| Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?) as usize);
    if n < 17 || u(n - 4)? != 0x8F92_EAB1 { return None; }
    let (frames, step) = (u(n - 9)?, if d[n - 5] & 0x80 != 0 { 12 } else { 8 });
    let table = n.checked_sub(9)?.checked_sub(frames.checked_mul(step)?)?;
    let v: Vec<_> = (0..frames).map(|i| Some((u(table + i * step)?, u(table + i * step + 4)?))).collect::<Option<_>>()?;
    (v.iter().map(|x| x.0).sum::<usize>() == table.checked_sub(8)?).then_some(v)
}

impl BlendFile {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self> {
        let p = path.as_ref();
        let raw = std::fs::read(p).map_err(|e| XenError::file(p, e))?;
        Self::parse(raw).map_err(|e| XenError::file(p, e))
    }
    pub fn parse(raw: Vec<u8>) -> Result<Self> {
        let data = if raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) { unzstd(&raw)? } else if raw.starts_with(&[0x1F, 0x8B]) {
            // Blender before 3.0.
            use std::io::Read; let cap = MAX_BYTES.min((256 << 20) + raw.len() as u64 * 1100); let mut o = vec![]; flate2::read::MultiGzDecoder::new(&raw[..]).take(cap + 1).read_to_end(&mut o).map_err(|e| bad(format!("compressed data: {e}")))?; if o.len() as u64 > cap { return Err(bad("it unpacks to more than it can hold")); } o
        } else { raw };
        
        if data.len() < 12 || !data.starts_with(b"BLENDER") { return Err(XenError::invalid("not a .blend file (its first bytes are not BLENDER)")); }
        let digits = |r: std::ops::Range<usize>| data.get(r).and_then(|b| std::str::from_utf8(b).ok()).and_then(|s| s.parse::<u32>().ok()).ok_or_else(|| bad("unreadable version in the header"));
        // Old: "BLENDER" pointer-size endian 3 digits. New: "BLENDER" header-length "-" format "v" 4 digits.
        let (start, version, large) = if data[7].is_ascii_digit() {
            if data.len() < 17 || data[9] != b'-' || data[12] != b'v' { return Err(XenError::unsupported(format!("a .blend header of the form {:?}", String::from_utf8_lossy(&data[..17.min(data.len())])))); }
            if digits(10..12)? != 1 { return Err(XenError::unsupported(format!(".blend container format {}", digits(10..12)?))); }
            (digits(7..9)? as usize, digits(13..17)?, true)
        } else {
            if data[7] == b'_' { return Err(XenError::unsupported("32-bit .blend files; save it again in a 64-bit Blender")); }
            if data[8] != b'v' { return Err(XenError::unsupported("big-endian .blend files; save it again in a current Blender 4")); }
            (12, digits(9..12)?, false)
        };
        let mut c = Cur { d: &data, p: start }; let mut blocks: Vec<Block> = vec![]; let mut dna = None; let mut owner = u32::MAX;
        loop {
            let code: [u8; 4] = c.take(4)?.try_into().expect("4 bytes");
            if &code == b"ENDB" { break; }
            let (sdna, old, len, count) = if large { let s = c.u32()?; (s, c.u64()?, c.u64()?, c.u64()?) } else { let l = c.u32()?; let o = c.u64()?; let s = c.u32()?; (s, o, l as u64, c.u32()? as u64) };
            let offset = c.p; let len = usize::try_from(len).map_err(|_| bad("impossible block length"))?;
            c.take(len)?;
            if &code == b"DNA1" { dna = Some((offset, len)); }
            if code[2..] == [0, 0] { owner = blocks.len() as u32; } else if &code != b"DATA" { owner = u32::MAX; }
            blocks.push(Block { code, sdna, old, offset, len, count: usize::try_from(count).unwrap_or(0), owner });
        }
        let (o, l) = dna.ok_or_else(|| bad("it has no struct table (DNA1)"))?;
        let (types, type_struct, structs) = parse_dna(&data[o..o + l])?;
        let by_name = structs.iter().enumerate().map(|(i, s)| (types[s.ty as usize].clone(), i as u32)).collect();
        if let Some(b) = blocks.iter().find(|b| b.sdna as usize >= structs.len()) { return Err(bad(format!("a block uses struct {} of {}", b.sdna, structs.len()))); }
        let mut local: Vec<u32> = (0..blocks.len() as u32).filter(|&i| blocks[i as usize].owner != u32::MAX).collect();
        local.par_sort_by_key(|&i| { let b = &blocks[i as usize]; (b.owner, b.old, i) });
        let ids = blocks.iter().enumerate().filter(|(_, b)| b.code[2..] == [0, 0]).map(|(i, b)| (b.old, i as u32)).collect();
        Ok(Self { data, blocks, types, type_struct, structs, by_name, version, local, ids })
    }
    pub fn struct_named(&self, n: &str) -> Option<u32> { self.by_name.get(n).copied() }
    pub fn type_name(&self, s: u32) -> &str { &self.types[self.structs[s as usize].ty as usize] }
    pub fn bytes(&self, b: u32) -> &[u8] { let b = &self.blocks[b as usize]; &self.data[b.offset..b.offset + b.len] }
    /// The block an old pointer meant, seen from datablock `owner`: its own data first, then other datablocks.
    pub fn find(&self, owner: u32, old: u64) -> Option<u32> {
        if old == 0 { return None; }
        let i = self.local.partition_point(|&i| { let b = &self.blocks[i as usize]; (b.owner, b.old) < (owner, old) });
        self.local.get(i).copied().filter(|&i| { let b = &self.blocks[i as usize]; b.owner == owner && b.old == old }).or_else(|| self.ids.get(&old).copied())
    }
    /// First struct of a block.
    pub fn view(&self, block: u32) -> Result<View<'_>> {
        let b = &self.blocks[block as usize]; let size = self.structs[b.sdna as usize].size;
        if b.len < size { return Err(bad(format!("a {} block has {} bytes, not {size}", self.type_name(b.sdna), b.len))); }
        Ok(View { f: self, st: b.sdna, d: &self.data[b.offset..b.offset + size], owner: if b.owner == u32::MAX { block } else { b.owner }, block })
    }
    pub fn id_blocks(&self, code: &[u8; 2]) -> Vec<u32> { (0..self.blocks.len() as u32).filter(|&i| { let c = self.blocks[i as usize].code; c[..2] == code[..] && c[2..] == [0, 0] }).collect() }
}

pub(crate) type Dna = (Vec<String>, Vec<Option<u32>>, Vec<Struct>);
pub(crate) fn parse_dna(d: &[u8]) -> Result<Dna> {
    let mut c = Cur { d, p: 0 };
    c.tag(b"SDNA")?; c.tag(b"NAME")?; let names = c.strings()?; c.tag(b"TYPE")?; let types = c.strings()?;
    c.tag(b"TLEN")?; let sizes: Vec<usize> = types.iter().map(|_| c.u16()).collect::<Result<_>>()?; c.align();
    c.tag(b"STRC")?; let n = c.u32()? as usize; let mut structs = vec![]; let mut type_struct = vec![None; types.len()];
    // "*next", "mat[4][4]", "(*func)()"
    let parsed: Vec<(String, u8, Vec<usize>)> = names.iter().map(|s| {
        let name: String = s.trim_start_matches(['(', '*']).chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let dims = s.split('[').skip(1).filter_map(|x| x.split(']').next()?.parse().ok()).collect();
        (name, s.matches('*').count() as u8, dims)
    }).collect();
    for i in 0..n {
        let (ty, nf) = (c.u16()?, c.u16()?); let mut offset = 0usize; let mut fields = Vec::with_capacity(nf);
        if ty >= types.len() { return Err(bad("struct table names a missing type")); }
        for _ in 0..nf {
            let (t, m) = (c.u16()?, c.u16()?); let (Some(&size), Some((name, ptr, dims))) = (sizes.get(t), parsed.get(m)) else { return Err(bad("struct table names a missing type")) };
            let elem = if *ptr > 0 { 8 } else { size }; let count = dims.iter().try_fold(1usize, |a, &b| a.checked_mul(b)).ok_or_else(|| bad("impossible array size"))?;
            fields.push(Field { name: name.clone(), ty: t as u32, ptr: *ptr, count, dims: dims.clone(), offset, elem });
            offset = elem.checked_mul(count).and_then(|x| offset.checked_add(x)).ok_or_else(|| bad("impossible struct size"))?;
        }
        if offset != sizes[ty] { return Err(bad(format!("struct {} is {} bytes but its fields need {offset}", types[ty], sizes[ty]))); }
        type_struct[ty] = Some(i as u32);
        let index = fields.iter().enumerate().map(|(i, f)| (f.name.clone(), i as u32)).collect();
        structs.push(Struct { ty: ty as u32, size: offset, fields, index });
    }
    // A struct that contains itself by value cannot exist; it would also make path walks endless.
    fn depth(i: usize, s: &[Struct], ts: &[Option<u32>], state: &mut [u8]) -> bool {
        if state[i] == 2 { return true; }
        if state[i] == 1 { return false; } state[i] = 1;
        let ok = s[i].fields.iter().filter(|f| f.ptr == 0).filter_map(|f| ts[f.ty as usize]).all(|k| depth(k as usize, s, ts, state)); state[i] = 2; ok
    }
    let mut state = vec![0; structs.len()];
    if !(0..structs.len()).all(|i| depth(i, &structs, &type_struct, &mut state)) { return Err(bad("a struct contains itself")); }
    Ok((types.iter().map(|s| s.to_string()).collect(), type_struct, structs))
}

/// One struct inside the file. Paths: "a.b" goes into a nested struct, "a>b" follows a pointer, "a[2]" indexes.
#[derive(Clone, Copy)]
pub struct View<'a> { pub f: &'a BlendFile, pub st: u32, pub d: &'a [u8], pub owner: u32, pub block: u32 }

pub struct Slot<'a> { pub field: &'a Field, pub d: &'a [u8] }

impl<'a> View<'a> {
    pub fn kind(&self) -> &'a str { self.f.type_name(self.st) }
    pub fn slot(&self, path: &str) -> Option<Slot<'a>> {
        let mut v = *self; let mut rest = path;
        loop {
            let end = rest.find(['.', '>', '[']).unwrap_or(rest.len()); let f = v.f.structs[v.st as usize].field(&rest[..end])?;
            let mut d = &v.d[f.offset..f.offset + f.elem * f.count]; rest = &rest[end..];
            if let Some(r) = rest.strip_prefix('[') { let e = r.find(']')?; let i: usize = r[..e].parse().ok()?; if i >= f.count { return None; } d = &d[i * f.elem..]; rest = &r[e + 1..]; if rest.is_empty() { d = &d[..f.elem]; } }
            if rest.is_empty() { return Some(Slot { field: f, d }); }
            let (op, r) = rest.split_at(1); rest = r;
            v = match op {
                "." => { let st = v.f.type_struct[f.ty as usize].filter(|_| f.ptr == 0)?; View { st, d: &d[..f.elem], ..v } }
                _ => v.follow(u64::from_le_bytes(d.get(..8)?.try_into().ok()?))?,
            };
        }
    }
    pub fn has(&self, path: &str) -> bool { self.slot(path).is_some() }
    pub fn sub(&self, name: &str) -> Option<View<'a>> { let s = self.slot(name)?; let st = self.f.type_struct[s.field.ty as usize].filter(|_| s.field.ptr == 0)?; Some(View { st, d: &s.d[..s.field.elem], ..*self }) }
    pub fn num(&self, path: &str, i: usize) -> Option<f64> { let s = self.slot(path)?; if s.field.ptr > 0 { return None; } read(num(&self.f.types[s.field.ty as usize]), s.d, i) }
    pub fn f32(&self, p: &str) -> f32 { self.num(p, 0).unwrap_or(0.0) as f32 }
    pub fn int(&self, p: &str) -> i64 { self.num(p, 0).unwrap_or(0.0) as i64 }
    pub fn floats<const N: usize>(&self, p: &str) -> [f32; N] { std::array::from_fn(|i| self.num(p, i).unwrap_or(0.0) as f32) }
    pub fn opt_floats<const N: usize>(&self, p: &str) -> Option<[f32; N]> { self.has(p).then(|| self.floats(p)) }
    pub fn ptr(&self, p: &str) -> u64 { self.slot(p).filter(|s| s.field.ptr > 0).map(|s| u64::from_le_bytes(s.d[..8].try_into().expect("8 bytes"))).unwrap_or(0) }
    /// A char array, or the text a char pointer leads to.
    pub fn str(&self, p: &str) -> String {
        let Some(s) = self.slot(p) else { return String::new() };
        cstr(if s.field.ptr > 0 { self.f.find(self.owner, self.ptr(p)).map(|b| self.f.bytes(b)).unwrap_or(&[]) } else { s.d })
    }
    pub fn follow(&self, old: u64) -> Option<View<'a>> { let b = self.f.find(self.owner, old)?; self.f.view(b).ok() }
    pub fn to(&self, p: &str) -> Option<View<'a>> { self.follow(self.ptr(p)) }
    pub fn raw(&self, p: &str) -> Option<&'a [u8]> { self.f.find(self.owner, self.ptr(p)).map(|b| self.f.bytes(b)) }
    /// The array of `n` structs behind a pointer.
    pub fn array(&self, p: &str, n: usize) -> Result<Vec<View<'a>>> {
        if n == 0 || self.ptr(p) == 0 { return Ok(vec![]); }
        let b = self.f.find(self.owner, self.ptr(p)).ok_or_else(|| bad(format!("{}.{p} points to nothing", self.kind())))?; let v = self.f.view(b)?; let size = v.d.len(); let d = self.f.bytes(b);
        if size == 0 || d.len() / size < n { return Err(bad(format!("{}.{p} should hold {n} items but has {}", self.kind(), d.len().checked_div(size).unwrap_or(0)))); }
        Ok(d.chunks_exact(size).take(n).map(|d| View { d, ..v }).collect())
    }
    /// The array of `n` pointers behind a pointer.
    pub fn ptrs(&self, p: &str, n: usize) -> Result<Vec<u64>> {
        if n == 0 || self.ptr(p) == 0 { return Ok(vec![]); }
        let d = self.raw(p).filter(|d| d.len() / 8 >= n).ok_or_else(|| bad(format!("{}.{p} should hold {n} pointers", self.kind())))?;
        Ok(d.as_chunks::<8>().0.iter().take(n).map(|c| u64::from_le_bytes(*c)).collect())
    }
    /// A linked list ("ListBase" with first/last).
    pub fn list(&self, p: &str) -> Result<Vec<View<'a>>> {
        let mut o = vec![]; let mut at = self.ptr(&format!("{p}.first")); let mut seen = std::collections::HashSet::new();
        while at != 0 {
            if !seen.insert(at) { return Err(bad(format!("the list {}.{p} loops", self.kind()))); }
            let v = self.follow(at).ok_or_else(|| bad(format!("the list {}.{p} is broken after {} items", self.kind(), o.len())))?;
            o.push(v); at = v.ptr(if v.has("next") { "next" } else { "modifier.next" });
        }
        Ok(o)
    }
    /// Datablock name without its two-letter code.
    pub fn id_name(&self) -> String { let s = self.str(if self.kind() == "ID" { "name" } else { "id.name" }); s.chars().skip(2).collect() }
}

pub fn cstr(d: &[u8]) -> String { String::from_utf8_lossy(&d[..d.iter().position(|&b| b == 0).unwrap_or(d.len())]).into_owned() }
fn read(t: Num, d: &[u8], i: usize) -> Option<f64> {
    macro_rules! g { ($t:ty) => {{ const N: usize = size_of::<$t>(); <$t>::from_le_bytes(d.get(i * N..i * N + N)?.try_into().ok()?) as f64 }} }
    Some(match t { Num::I8 => g!(i8), Num::U8 => g!(u8), Num::I16 => g!(i16), Num::U16 => g!(u16), Num::I32 => g!(i32), Num::U32 => g!(u32), Num::I64 => g!(i64), Num::U64 => g!(u64), Num::F32 => g!(f32), Num::F64 => g!(f64), Num::Other => return None })
}
/// `n` plain values from raw bytes, with the length checked first.
pub fn cast<T: bytemuck::Pod>(d: &[u8], n: usize, what: &str) -> Result<Vec<T>> {
    let need = n.checked_mul(size_of::<T>()).filter(|&x| x <= d.len()).ok_or_else(|| bad(format!("{what} should have {n} values but only {} bytes are there", d.len())))?;
    let mut v = vec![T::zeroed(); n]; bytemuck::cast_slice_mut::<T, u8>(&mut v).copy_from_slice(&d[..need]); Ok(v)
}
