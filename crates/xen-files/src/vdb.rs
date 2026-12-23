//! OpenVDB files (.vdb), read and written without the library: float, double, int and vector grids of the usual 5-4-3 tree, plain, zipped or
//! Blosc-packed, whole or half precision. Checked against OpenVDB 13's own files.
use rayon::prelude::*;
use std::io::{Read, Write};
use xen_core::{glam::*, *};

fn bad(m: &str) -> XenError { XenError::invalid(format!("damaged VDB file: {m}")) }
type R<T> = Result<T>;
const MAGIC: u64 = 0x5644_4220; const VERSION: u32 = 224; const ZIP: u32 = 1; const MASKED: u32 = 2; const BLOSC: u32 = 4;

/// 8x8x8 voxels from `origin`, z fastest; `on`: which of them are active.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaf { pub origin: [i32; 3], pub on: [u64; 8], pub values: Vec<f32> }
/// A cube of one value.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile { pub origin: [i32; 3], pub size: i32, pub value: [f32; 3], pub on: bool }
/// `matrix` takes voxel numbers to places. `channels`: 1 or 3.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid { pub name: String, pub class: String, pub kind: String, pub channels: usize, pub background: [f32; 3], pub matrix: DMat4, pub leaves: Vec<Leaf>, pub tiles: Vec<Tile>, pub meta: Vec<(String, String)> }
#[derive(Clone, Debug, PartialEq)]
pub struct WriteOptions { /// BLOSC, ZIP or NONE.
    pub compression: String, pub half: bool }
impl Default for WriteOptions { fn default() -> Self { Self { compression: "BLOSC".into(), half: false } } }

struct At<'a> { d: &'a [u8], p: usize }
impl<'a> At<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> { let e = self.p.checked_add(n).filter(|e| *e <= self.d.len()).ok_or_else(|| bad("it ends too early"))?; let r = &self.d[self.p..e]; self.p = e; Ok(r) }
    fn u8(&mut self) -> R<u8> { Ok(self.take(1)?[0]) } fn u32(&mut self) -> R<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4"))) } fn i64(&mut self) -> R<i64> { Ok(i64::from_le_bytes(self.take(8)?.try_into().expect("8"))) } fn f64(&mut self) -> R<f64> { Ok(f64::from_bits(self.i64()? as u64)) }
    fn string(&mut self) -> R<String> { let n = self.u32()? as usize; Ok(String::from_utf8_lossy(self.take(n)?).into_owned()) }
    fn coord(&mut self) -> R<[i32; 3]> { Ok([self.u32()? as i32, self.u32()? as i32, self.u32()? as i32]) } fn dvec(&mut self) -> R<DVec3> { Ok(dvec3(self.f64()?, self.f64()?, self.f64()?)) }
    fn meta(&mut self) -> R<Vec<(String, String, &'a [u8])>> { let n = self.u32()?; let mut o = vec![]; for _ in 0..n { let (k, t) = (self.string()?, self.string()?); let l = self.u32()? as usize; o.push((k, t, self.take(l)?)); } Ok(o) }
}
/// Bytes of one value in the file's tree, and how they become floats.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind { Bit, F32, F64, I32, I64, V3s, V3d, V3i }
impl Kind {
    fn of(s: &str) -> Option<Self> { Some(match s { "bool" => Self::Bit, "float" => Self::F32, "double" => Self::F64, "int32" => Self::I32, "int64" => Self::I64, "vec3s" => Self::V3s, "vec3d" => Self::V3d, "vec3i" => Self::V3i, _ => return None }) }
    fn n(self) -> usize { if matches!(self, Self::V3s | Self::V3d | Self::V3i) { 3 } else { 1 } }
    fn part(self) -> usize { if self == Self::Bit { 1 } else if matches!(self, Self::F64 | Self::I64 | Self::V3d) { 8 } else { 4 } }
    fn read(self, d: &[u8]) -> Vec<f32> { match self { Self::Bit => d.iter().map(|b| (*b != 0) as u8 as f32).collect(), Self::F32 | Self::V3s => d.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect(), Self::F64 | Self::V3d => d.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b) as f32).collect(), Self::I32 | Self::V3i => d.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b) as f32).collect(), Self::I64 => d.as_chunks::<8>().0.iter().map(|b| i64::from_le_bytes(*b) as f32).collect() } }
    fn real(self) -> bool { !matches!(self, Self::Bit | Self::I32 | Self::I64 | Self::V3i) }
}
struct Tree { kind: Kind, half: bool, flags: u32, back: Vec<f32>, version: u32 }
fn count(m: &[u64]) -> usize { m.iter().map(|x| x.count_ones() as usize).sum() }
fn bit(m: &[u64], i: usize) -> bool { m[i / 64] >> (i % 64) & 1 == 1 }
fn mask(c: &mut At, words: usize) -> R<Vec<u64>> { Ok(c.take(words * 8)?.as_chunks::<8>().0.iter().map(|b| u64::from_le_bytes(*b)).collect()) }
impl Tree {
    fn data<'a>(&self, c: &mut At<'a>, n: usize) -> R<std::borrow::Cow<'a, [u8]>> {
        if self.flags & (BLOSC | ZIP) == 0 { return Ok(c.take(n)?.into()); }
        let l = c.i64()?; if n == 0 { c.take(usize::try_from(l.unsigned_abs()).map_err(|_| bad("an impossible size"))?)?; return Ok(vec![].into()); } if l <= 0 { let l = usize::try_from(-l).map_err(|_| bad("an impossible size"))?; if l != n { return Err(bad("a block has the wrong size")); } return Ok(c.take(n)?.into()); }
        let d = c.take(usize::try_from(l).map_err(|_| bad("an impossible size"))?)?; let o = if self.flags & BLOSC != 0 { unblosc(d, n)? } else { let mut o = Vec::with_capacity(n); flate2::read::ZlibDecoder::new(d).take(n as u64 + 1).read_to_end(&mut o).map_err(|e| bad(&e.to_string()))?; o };
        if o.len() != n { return Err(bad("a block has the wrong size")); } Ok(o.into())
    }
    fn one(&self, c: &mut At) -> R<Vec<f32>> { let k = self.kind; Ok(k.read(c.take(k.n() * k.part())?)) }
    /// `n` values; those the mask leaves out are one of two.
    fn values(&self, c: &mut At, n: usize, on: &[u64]) -> R<Vec<f32>> {
        let w = self.kind.n(); let how = if self.version >= 222 { c.u8()? } else { 6 }; let minus: Vec<f32> = self.back.iter().map(|x| -x).collect(); let (mut zero, mut one) = (if how == 0 { self.back.clone() } else { minus }, self.back.clone());
        if matches!(how, 2 | 4 | 5) { zero = self.one(c)?; } if how == 5 { one = self.one(c)?; } let pick = if matches!(how, 3..=5) { Some(mask(c, on.len())?) } else { None };
        let few = self.flags & MASKED != 0 && how != 6; let m = if few { count(on) } else { n }; let half = self.half && self.kind.real();
        // With half floats an empty block has no size either.
        let d = if half && m == 0 { vec![].into() } else { self.data(c, m * w * if half { 2 } else { self.kind.part() })? }; let v = if half { d.as_chunks::<2>().0.iter().map(|b| crate::usd::half_to_f32(u16::from_le_bytes(*b))).collect() } else { self.kind.read(&d) }; if !few || m == n { return Ok(v); }
        let mut o = Vec::with_capacity(n * w); let mut at = 0; for i in 0..n { if bit(on, i) { o.extend_from_slice(&v[at..at + w]); at += w; } else { o.extend_from_slice(if pick.as_ref().is_some_and(|p| bit(p, i)) { &one } else { &zero }); } } Ok(o)
    }
    /// Internal nodes with 2^log children a side, then theirs.
    fn node(&self, c: &mut At, origin: [i32; 3], log: u32, tiles: &mut Vec<Tile>, leaves: &mut Vec<Leaf>) -> R<()> {
        let n = 1usize << (3 * log); let (kids, on) = (mask(c, n / 64)?, mask(c, n / 64)?); let v = self.values(c, n, &on)?; let w = self.kind.n(); let step = if log == 5 { 128 } else { 8 }; let side = (1i32 << log) - 1;
        for i in 0..n {
            if !bit(&kids, i) && !bit(&on, i) && v[i * w..(i + 1) * w] == self.back[..] { continue; } let k = i as i32; let o = [(k >> (2 * log)) & side, (k >> log) & side, k & side]; let o = [0, 1, 2].map(|a| origin[a].wrapping_add(o[a] * step));
            if !bit(&kids, i) { tiles.push(Tile { origin: o, size: step, value: std::array::from_fn(|k| v[i * w + k % w]), on: bit(&on, i) }); } else if log == 5 { self.node(c, o, 4, tiles, leaves)?; } else { let m = mask(c, 8)?; leaves.push(Leaf { origin: o, on: m.try_into().expect("8 words"), values: vec![] }); }
        }
        Ok(())
    }
}
fn unblosc(d: &[u8], n: usize) -> R<Vec<u8>> {
    let h = d.get(..16).ok_or_else(|| bad("a packed block is too short"))?; let u = |p: usize| u32::from_le_bytes(h[p..p + 4].try_into().expect("4")) as usize; let (flags, size, total, block) = (h[2], h[3].max(1) as usize, u(4), u(8).max(1)); if total != n { return Err(bad("a packed block has the wrong size")); }
    if flags & 2 != 0 { return Ok(d.get(16..16 + n).ok_or_else(|| bad("a packed block is too short"))?.to_vec()); } if flags & 4 != 0 { return Err(XenError::unsupported("VDB files packed with bit shuffling")); }
    let mut o = Vec::with_capacity(n); for b in 0..n.div_ceil(block) {
        let len = block.min(n - b * block); let split = if flags & 0x10 == 0 && size <= 16 && block / size >= 128 && len == block { size } else { 1 }; let part = len / split; let mut c = At { d, p: 16 + b * 4 }; c.p = c.u32()? as usize; let mut raw = Vec::with_capacity(len);
        for _ in 0..split { let k = c.u32()? as usize; let s = c.take(k)?; if k == part { raw.extend_from_slice(s); continue; } match flags >> 5 { 1 => raw.extend(crate::lz4::unpack(s, part)?), 3 => { flate2::read::ZlibDecoder::new(s).take(part as u64).read_to_end(&mut raw).map_err(|e| bad(&e.to_string()))?; } 4 => raw.extend(zstd::bulk::decompress(s, part).map_err(|e| bad(&e.to_string()))?), k => return Err(XenError::unsupported(format!("VDB files packed with Blosc's compressor {k}"))) } }
        if raw.len() != len { return Err(bad("a packed block has the wrong size")); } if flags & 1 != 0 && size > 1 { let k = len / size; let at = o.len(); o.resize(at + len, 0); for s in 0..size { for i in 0..k { o[at + i * size + s] = raw[s * k + i]; } } o[at + k * size..].copy_from_slice(&raw[k * size..]); } else { o.extend(raw); }
    } Ok(o)
}
fn blosc(d: &[u8], size: usize) -> Vec<u8> {
    let k = d.len() / size; let mut s = vec![0u8; d.len()]; for a in 0..size { for i in 0..k { s[a * k + i] = d[i * size + a]; } } s[k * size..].copy_from_slice(&d[k * size..]); let p = crate::lz4::pack(&s); let small = p.len() + 8 < d.len(); let mut o = vec![2, 1, if small { 0x31 } else { 2 }, size as u8]; let n = d.len() as u32; o.extend(n.to_le_bytes()); o.extend(n.to_le_bytes());
    if small { o.extend((24 + p.len() as u32).to_le_bytes()); o.extend(20u32.to_le_bytes()); o.extend((p.len() as u32).to_le_bytes()); o.extend(p); } else { o.extend((16 + n).to_le_bytes()); o.extend(d); } o
}

/// Every grid Xen3D knows; the strings name the others.
pub fn read(d: &[u8]) -> R<(Vec<Grid>, Vec<String>)> {
    let mut c = At { d, p: 0 }; if c.i64()? as u64 != MAGIC { return Err(XenError::invalid("not a VDB file")); } let version = c.u32()?; if version < 220 { return Err(XenError::unsupported(format!("VDB files of version {version}"))); } c.take(8)?; let offsets = c.u8()? != 0; if version < 222 { c.u32()?; } c.take(36)?; c.meta()?; let n = c.u32()?; let mut notes = vec![];
    if !offsets { return Err(XenError::unsupported("VDB files written as a stream, without places of their grids")); }
    let mut heads = vec![]; for _ in 0..n { let (name, ty, parent) = (c.string()?, c.string()?, c.string()?); let (g, b, e) = (c.i64()?, c.i64()?, c.i64()?); heads.push((name.split('\u{1e}').next().unwrap_or("").to_string(), ty, parent, g as usize, b as usize)); c.p = e as usize; }
    let grids: Vec<R<std::result::Result<Grid, String>>> = heads.par_iter().map(|(name, ty, parent, at, block)| {
        let half = ty.ends_with("_HalfFloat"); let base = ty.trim_end_matches("_HalfFloat"); let Some(kind) = base.strip_prefix("Tree_").and_then(|t| t.strip_suffix("_5_4_3")).and_then(Kind::of) else { return Ok(Err(format!("grid '{name}' is a {base}: not read"))) }; if !parent.is_empty() { return Ok(Err(format!("grid '{name}' shares the voxels of '{parent}': not read"))); }
        let mut c = At { d, p: *at }; let flags = if version >= 222 { c.u32()? } else { MASKED | ZIP }; let meta = c.meta()?; let text = |k: &str| meta.iter().find(|m| m.0 == k && m.1 == "string").map(|m| String::from_utf8_lossy(m.2).into_owned()); let mk = c.string()?;
        let matrix = match mk.as_str() { "AffineMap" | "UnitaryMap" => { let mut m = [0.0; 16]; for x in &mut m { *x = c.f64()?; } DMat4::from_cols_array(&m) } "ScaleMap" | "UniformScaleMap" => { let s = c.dvec()?; c.take(96)?; DMat4::from_scale(s) } "TranslationMap" => DMat4::from_translation(c.dvec()?), "ScaleTranslateMap" | "UniformScaleTranslateMap" => { let t = c.dvec()?; let s = c.dvec()?; c.take(96)?; DMat4::from_scale_rotation_translation(s, DQuat::IDENTITY, t) } k => return Ok(Err(format!("grid '{name}' is laid out by a {k}: not read"))) };
        if c.u32()? != 1 { return Err(bad("a tree of several buffers")); } let mut t = Tree { kind, half, flags, back: vec![], version }; t.back = t.one(&mut c)?; let (nt, nk) = (c.u32()?, c.u32()?); let (mut tiles, mut leaves) = (vec![], vec![]);
        for _ in 0..nt { let o = c.coord()?; let v = t.one(&mut c)?; let on = c.u8()? != 0; if on || v != t.back { tiles.push(Tile { origin: o, size: 4096, value: std::array::from_fn(|k| v[k % v.len()]), on }); } }
        for _ in 0..nk { let o = c.coord()?; t.node(&mut c, o, 5, &mut tiles, &mut leaves)?; }
        // Every leaf's own piece of the file can only be found one after another, its unpacking can not wait on that.
        c.p = *block; for l in &mut leaves { let m = mask(&mut c, 8)?; l.on = m.try_into().expect("8 words"); l.values = if kind == Kind::Bit { c.take(12)?; let v = mask(&mut c, 8)?; (0..512).map(|i| bit(&v, i) as u8 as f32).collect() } else { t.values(&mut c, 512, &l.on)? }; }
        let bg = t.back.clone(); Ok(Ok(Grid { name: name.clone(), class: text("class").unwrap_or_default(), kind: base[5..base.len() - 6].into(), channels: kind.n(), background: std::array::from_fn(|k| bg[k % bg.len()]), matrix, leaves, tiles, meta: meta.iter().filter(|m| m.1 == "string").map(|m| (m.0.clone(), String::from_utf8_lossy(m.2).into_owned())).collect() }))
    }).collect();
    let mut o = vec![]; for g in grids { match g? { Ok(g) => o.push(g), Err(n) => notes.push(n) } } Ok((o, notes))
}

impl Grid {
    pub fn voxels(&self) -> usize { self.leaves.iter().map(|l| count(&l.on)).sum() }
    /// The box around what is active: first voxel, and how many each way.
    pub fn bounds(&self) -> Option<([i32; 3], [u32; 3])> {
        let (mut a, mut b) = ([i32::MAX; 3], [i32::MIN; 3]); let mut put = |lo: [i32; 3], hi: [i32; 3]| for k in 0..3 { a[k] = a[k].min(lo[k]); b[k] = b[k].max(hi[k]); };
        for l in &self.leaves { let (mut lo, mut hi) = ([8; 3], [-1; 3]); for i in 0..512 { if bit(&l.on, i) { let i = i as i32; for (k, x) in [i >> 6, i >> 3 & 7, i & 7].into_iter().enumerate() { lo[k] = lo[k].min(x); hi[k] = hi[k].max(x); } } } if hi[0] >= 0 { put([0, 1, 2].map(|k| l.origin[k] + lo[k]), [0, 1, 2].map(|k| l.origin[k] + hi[k])); } }
        for t in self.tiles.iter().filter(|t| t.on) { put(t.origin, t.origin.map(|x| x.saturating_add(t.size - 1))); } (a[0] <= b[0]).then(|| (a, [0, 1, 2].map(|k| (b[k] - a[k] + 1) as u32)))
    }
    /// All voxels of the box, x fastest.
    pub fn dense(&self, from: [i32; 3], dims: [u32; 3]) -> R<Vec<f32>> {
        let n = dims.iter().map(|d| *d as u64).product::<u64>() * self.channels as u64; if n > 4 << 30 { return Err(XenError::unsupported(format!("grid '{}' of {}x{}x{} voxels as a full box", self.name, dims[0], dims[1], dims[2]))); } let (w, dx, dy) = (self.channels, dims[0] as usize, dims[1] as usize);
        let mut o: Vec<f32> = if self.background == [0.0; 3] { vec![0.0; n as usize] } else { (0..n as usize).into_par_iter().map(|i| self.background[i % w]).collect() }; let mut layers: std::collections::HashMap<i32, (Vec<&Leaf>, Vec<&Tile>)> = std::collections::HashMap::new(); let near = |z: i32| (z - from[2]).div_euclid(8); for l in &self.leaves { for k in near(l.origin[2])..=near(l.origin[2] + 7) { layers.entry(k).or_default().0.push(l); } } for t in &self.tiles { for k in near(t.origin[2]).max(0)..=near(t.origin[2] + (t.size - 1)).min(dims[2] as i32 / 8) { layers.entry(k).or_default().1.push(t); } }
        o.par_chunks_mut((dx * dy * 8 * w).max(1)).enumerate().for_each(|(k, o)| {
            let Some((leaves, tiles)) = layers.get(&(k as i32)) else { return }; let (z0, nz) = (from[2] + k as i32 * 8, o.len() / (dx * dy * w).max(1));
            let mut put = |org: [i32; 3], size: i32, f: &dyn Fn(i32, i32, i32) -> [f32; 3]| { let r = |a: usize, lo: i32, n: i32| (org[a].max(lo), (org[a].saturating_add(size)).min(lo.saturating_add(n))); let (xs, ys, zs) = (r(0, from[0], dims[0] as i32), r(1, from[1], dims[1] as i32), r(2, z0, nz as i32)); for z in zs.0..zs.1 { for y in ys.0..ys.1 { for x in xs.0..xs.1 { let v = f(x - org[0], y - org[1], z - org[2]); let i = (((z - z0) as usize * dy + (y - from[1]) as usize) * dx + (x - from[0]) as usize) * w; o[i..i + w].copy_from_slice(&v[..w]); } } } };
            for t in tiles { put(t.origin, t.size, &|_, _, _| t.value); } for l in leaves { put(l.origin, 8, &|x, y, z| { let i = ((x << 6 | y << 3 | z) as usize) * w; std::array::from_fn(|k| l.values[i + k % w]) }); }
        });
        Ok(o)
    }
    /// From a full box, x fastest, of which voxels other than the background are active.
    pub fn from_dense(name: &str, values: &[f32], from: [i32; 3], dims: [u32; 3], channels: usize, background: f32, matrix: DMat4) -> R<Self> {
        let w = channels; if !matches!(w, 1 | 3) || values.len() as u64 != dims.iter().map(|d| *d as u64).product::<u64>() * w as u64 { return Err(XenError::invalid(format!("grid '{name}': {} values for {dims:?} voxels of {w}", values.len()))); } let (lo, hi) = ([0, 1, 2].map(|k| from[k].div_euclid(8)), [0, 1, 2].map(|k| (from[k] + dims[k] as i32 - 1).div_euclid(8))); if dims.contains(&0) { return Ok(Self::empty(name, w, background, matrix)); }
        let (ny, nz) = ((hi[1] - lo[1] + 1) as usize, (hi[2] - lo[2] + 1) as usize); let total = (hi[0] - lo[0] + 1) as usize * ny * nz;
        let leaves = (0..total).into_par_iter().filter_map(|i| {
            let o = [lo[0] + (i / (ny * nz)) as i32, lo[1] + (i / nz % ny) as i32, lo[2] + (i % nz) as i32].map(|x| x * 8); let mut l = Leaf { origin: o, on: [0; 8], values: vec![background; 512 * w] }; let mut any = false; let r = |k: usize| (from[k] - o[k]).clamp(0, 8)..(from[k] + dims[k] as i32 - o[k]).clamp(0, 8);
            for x in r(0) { for y in r(1) { for z in r(2) { let s = (((o[2] + z - from[2]) as usize * dims[1] as usize + (o[1] + y - from[1]) as usize) * dims[0] as usize + (o[0] + x - from[0]) as usize) * w; let v = &values[s..s + w]; if v.iter().any(|v| *v != background) { let i = (x << 6 | y << 3 | z) as usize; l.on[i / 64] |= 1 << (i % 64); l.values[i * w..(i + 1) * w].copy_from_slice(v); any = true; } } } } any.then_some(l)
        }).collect(); Ok(Self { leaves, ..Self::empty(name, w, background, matrix) })
    }
    fn empty(name: &str, w: usize, background: f32, matrix: DMat4) -> Self { Self { name: name.into(), class: if w == 1 { "fog volume" } else { "unknown" }.into(), kind: if w == 1 { "float" } else { "vec3s" }.into(), channels: w, background: [background; 3], matrix, leaves: vec![], tiles: vec![], meta: vec![] } }
}

fn string(o: &mut Vec<u8>, s: &str) { o.extend((s.len() as u32).to_le_bytes()); o.extend(s.as_bytes()); }
pub fn write(grids: &[Grid], opt: &WriteOptions) -> R<Vec<u8>> {
    let pack = match opt.compression.as_str() { "BLOSC" => BLOSC, "ZIP" => ZIP, "NONE" => 0, k => return Err(XenError::invalid(format!("compression '{k}' is not one of BLOSC, ZIP, NONE"))) } | MASKED; let mut o = MAGIC.to_le_bytes().to_vec(); for v in [VERSION, 13, 0] { o.extend(v.to_le_bytes()); } o.push(1);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325; for g in grids { for b in g.name.bytes().chain((g.leaves.len() as u64).to_le_bytes()) { h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3); } } o.extend(format!("{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}", h as u32, (h >> 32) as u16, h >> 48 & 0xFFF, h & 0xFFF, h.rotate_left(17) & 0xFFFF_FFFF_FFFF).bytes());
    o.extend(1u32.to_le_bytes()); string(&mut o, "creator"); string(&mut o, "string"); string(&mut o, "Xen3D"); o.extend((grids.len() as u32).to_le_bytes()); let mut names = std::collections::HashMap::new();
    let raw = |v: &[f32], one: bool| -> Vec<u8> { if opt.half && !one { v.iter().flat_map(|x| crate::usd::f32_to_half(*x).to_le_bytes()).collect() } else { bytemuck::cast_slice(v).to_vec() } }; let size = if opt.half { 2 } else { 4 };
    let data = |o: &mut Vec<u8>, v: &[f32], w: usize| { if opt.half && v.is_empty() { return; } let d = raw(v, false); let size = size * w; match pack & !MASKED { 0 => o.extend(d), k => { let p = if d.is_empty() { vec![] } else if k == ZIP { let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default()); e.write_all(&d).and_then(|_| e.finish()).unwrap_or_default() } else { blosc(&d, size) }; if p.is_empty() || p.len() >= d.len() { o.extend((-(d.len() as i64)).to_le_bytes()); o.extend(d); } else { o.extend((p.len() as i64).to_le_bytes()); o.extend(p); } } } };
    for g in grids {
        let w = g.channels; if !matches!(w, 1 | 3) { return Err(XenError::unsupported(format!("a VDB grid of {w} channels"))); } let count_name = names.entry(g.name.clone()).or_insert(0u32); let name = if *count_name > 0 { format!("{}\u{1e}{count_name}", g.name) } else { g.name.clone() }; *count_name += 1;
        string(&mut o, &name); string(&mut o, &format!("Tree_{}_5_4_3{}", if w == 3 { "vec3s" } else { "float" }, if opt.half { "_HalfFloat" } else { "" })); string(&mut o, ""); let spots = o.len(); o.extend([0; 24]); let grid_at = o.len() as i64; o.extend(pack.to_le_bytes());
        let (bb, dims) = g.bounds().unwrap_or(([0; 3], [0; 3])); let mut meta: Vec<(&str, &str, Vec<u8>)> = vec![("class", "string", g.class.as_bytes().to_vec()), ("name", "string", g.name.as_bytes().to_vec()), ("is_saved_as_half_float", "bool", vec![opt.half as u8]), ("file_bbox_min", "vec3i", bb.iter().flat_map(|x| x.to_le_bytes()).collect()), ("file_bbox_max", "vec3i", (0..3).flat_map(|k| (bb[k] + dims[k] as i32 - 1).to_le_bytes()).collect()), ("file_voxel_count", "int64", (g.voxels() as i64).to_le_bytes().to_vec())];
        for (k, v) in &g.meta { if !matches!(k.as_str(), "class" | "name") && !k.starts_with("file_") { meta.push((k, "string", v.as_bytes().to_vec())); } } o.extend((meta.len() as u32).to_le_bytes()); for (k, t, v) in meta { string(&mut o, k); string(&mut o, t); o.extend((v.len() as u32).to_le_bytes()); o.extend(v); }
        string(&mut o, "AffineMap"); o.extend(g.matrix.to_cols_array().iter().flat_map(|x| x.to_le_bytes())); o.extend(1u32.to_le_bytes()); let back = &g.background[..w]; o.extend(raw(back, true));
        // The upper nodes: 4096 voxels a side, of 32x32x32 nodes of 128, of 16x16x16 leaves.
        type Lower<'a> = std::collections::BTreeMap<usize, (&'a Leaf, usize)>; type Upper<'a> = std::collections::BTreeMap<[i32; 3], (std::collections::BTreeMap<usize, (Lower<'a>, Vec<&'a Tile>)>, Vec<&'a Tile>)>; let mut top: Upper = Default::default(); let mut far = vec![];
        let up = |c: [i32; 3]| c.map(|x| x & !4095); let i5 = |c: [i32; 3]| { let k = c.map(|x| (x >> 7 & 31) as usize); k[0] << 10 | k[1] << 5 | k[2] }; let i4 = |c: [i32; 3]| { let k = c.map(|x| (x >> 3 & 15) as usize); k[0] << 8 | k[1] << 4 | k[2] };
        for (i, l) in g.leaves.iter().enumerate() { if l.values.len() != 512 * w { return Err(XenError::invalid(format!("grid '{}': a leaf of {} values", g.name, l.values.len()))); } top.entry(up(l.origin)).or_default().0.entry(i5(l.origin)).or_default().0.insert(i4(l.origin), (l, i)); }
        for t in &g.tiles { match t.size { 4096 => far.push(t), 128 => top.entry(up(t.origin)).or_default().1.push(t), 8 => top.entry(up(t.origin)).or_default().0.entry(i5(t.origin)).or_default().1.push(t), _ => return Err(XenError::invalid("a tile of a size that VDB trees do not have")) } }
        o.extend((far.len() as u32).to_le_bytes()); o.extend((top.len() as u32).to_le_bytes()); for t in far { o.extend(t.origin.iter().flat_map(|x| x.to_le_bytes())); o.extend(raw(&t.value[..w], true)); o.push(t.on as u8); }
        let node = |o: &mut Vec<u8>, n: usize, kids: &[usize], tiles: &[&Tile], at: &dyn Fn([i32; 3]) -> usize| { let (mut a, mut b) = (vec![0u64; n / 64], vec![0u64; n / 64]); let mut v: Vec<f32> = back.repeat(n); for k in kids { a[k / 64] |= 1 << (k % 64); } for t in tiles { let k = at(t.origin); if t.on { b[k / 64] |= 1 << (k % 64); } v[k * w..(k + 1) * w].copy_from_slice(&t.value[..w]); } for m in [&a, &b] { o.extend(m.iter().flat_map(|x| x.to_le_bytes())); } if tiles.iter().all(|t| t.on) { o.push(0); let on: Vec<f32> = (0..n).filter(|k| bit(&b, *k)).flat_map(|k| v[k * w..(k + 1) * w].to_vec()).collect(); data(o, &on, w); } else { o.push(6); data(o, &v, w); } };
        let mut order = vec![]; for (c, (lower, tiles)) in &top { o.extend(c.iter().flat_map(|x| x.to_le_bytes())); node(&mut o, 32768, &lower.keys().copied().collect::<Vec<_>>(), tiles, &i5); for (leaves, tiles) in lower.values() { node(&mut o, 4096, &leaves.keys().copied().collect::<Vec<_>>(), tiles, &i4); for (l, i) in leaves.values() { o.extend(l.on.iter().flat_map(|x| x.to_le_bytes())); order.push(*i); } } }
        let block_at = o.len() as i64; let parts: Vec<Vec<u8>> = order.par_iter().map(|i| { let l = &g.leaves[*i]; let mut o: Vec<u8> = l.on.iter().flat_map(|x| x.to_le_bytes()).collect(); let mut off: Option<&[f32]> = None; let mut same = true; for i in 0..512 { if !bit(&l.on, i) { let v = &l.values[i * w..(i + 1) * w]; match off { None => off = Some(v), Some(x) => if x != v { same = false; break; } } } }
            let edge: Vec<f32> = back.iter().map(|x| -x).collect(); let mut in_or_out = !same; let mut pick = [0u64; 8]; if !same { for i in 0..512 { if !bit(&l.on, i) { let v = &l.values[i * w..(i + 1) * w]; if v == back { pick[i / 64] |= 1 << (i % 64); } else if v != edge { in_or_out = false; break; } } } } if !same && !in_or_out { o.push(6); data(&mut o, &l.values, w); return o; } if in_or_out { o.push(3); o.extend(pick.iter().flat_map(|x| x.to_le_bytes())); } else { match off { Some(v) if v != back => { o.push(2); o.extend(raw(v, true)); } _ => o.push(0) } } let on: Vec<f32> = (0..512).filter(|i| bit(&l.on, *i)).flat_map(|i| &l.values[i * w..(i + 1) * w]).copied().collect(); data(&mut o, &on, w); o }).collect(); for p in parts { o.extend(p); }
        let end = o.len() as i64; for (i, x) in [grid_at, block_at, end].into_iter().enumerate() { o[spots + i * 8..spots + i * 8 + 8].copy_from_slice(&x.to_le_bytes()); }
    }
    Ok(o)
}
/// The document's grids, whose `matrix` takes voxel numbers to object space.
pub fn from_grids(v: &[VolumeGrid]) -> Vec<Grid> { v.iter().filter_map(|g| { let mut o = Grid::from_dense(&g.name, &g.values, [0; 3], g.dims, g.channels as usize, g.background, g.matrix.as_dmat4()).ok()?; if g.level_set { o.class = "level set".into(); } Some(o) }).collect() }
pub fn to_grids(v: &[Grid]) -> R<Vec<VolumeGrid>> {
    v.iter().map(|g| { let (from, dims) = g.bounds().unwrap_or(([0; 3], [0; 3])); Ok(VolumeGrid { name: g.name.clone(), dims, matrix: (g.matrix * DMat4::from_translation(ivec3(from[0], from[1], from[2]).as_dvec3())).as_mat4(), channels: g.channels as u8, background: g.background[0], level_set: g.class == "level set", values: std::sync::Arc::new(g.dense(from, dims)?) }) }).collect()
}
/// The file a volume shows at a frame: its path, or that of the frame's file in a sequence.
pub fn volume_file(doc: &Document, b: &Block, frame: i32) -> Option<std::path::PathBuf> {
    let p = b.props.str("filepath"); if p.is_empty() { return None; } let p = p.to_string(); if !b.props.bool("is_sequence") { return Some(doc.abspath(&p)); } let (n, a) = (b.props.i32("frame_duration").max(1), b.props.i32("frame_start")); let mut k = frame - a;
    match b.props.str("sequence_mode") { "CLIP" if k < 0 || k >= n => return None, "EXTEND" => k = k.clamp(0, n - 1), "REPEAT" => k = k.rem_euclid(n), "PING_PONG" if n > 1 => { k = k.rem_euclid(2 * n - 2); if k >= n { k = 2 * n - 2 - k; } } _ => {} } k += 1 + b.props.i32("frame_offset");
    let e = p.rfind(|c: char| c.is_ascii_digit())? + 1; let s = p[..e].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + p[i..].chars().next().map_or(1, char::len_utf8)); Some(doc.abspath(&format!("{}{k:0w$}{}", &p[..s], &p[e..], w = e - s)))
}
/// Reads the grids of volumes that only have a path so far, at the scene's frame. Strings tell what could not be read.
pub fn load_volumes(doc: &mut Document) -> Vec<String> {
    let mut notes = vec![]; let l: Vec<_> = doc.blocks.iter().filter(|b| b.1.kind == "Volume" && matches!(&b.1.data, BlockData::Volume(g) if g.is_empty())).filter_map(|(i, b)| Some((i, b.name.clone(), volume_file(doc, b, doc.scene.frame.floor() as i32)?))).collect();
    for (i, name, p) in l { match std::fs::read(&p).map_err(|e| XenError::file(&p, e)).and_then(|d| read(&d)).and_then(|(g, n)| { notes.extend(n); to_grids(&g) }) { Ok(g) => if let Some(b) = doc.blocks.get_mut(i) { b.data = BlockData::Volume(g); }, Err(e) => notes.push(format!("volume '{name}': {e}")) } } notes
}
/// Writes a file that appears only when it is whole.
pub fn save(grids: &[Grid], path: impl AsRef<std::path::Path>, opt: &WriteOptions) -> R<()> { crate::save(path.as_ref(), &write(grids, opt)?) }
/// Adds a volume object that shows a file, as Blender's Import Volume does: a path in the document, the grids beside it in memory.
pub fn import(doc: &mut Document, path: impl AsRef<std::path::Path>) -> R<(Vec<Id<Object>>, Vec<String>)> {
    let path = path.as_ref(); let (g, notes) = read(&std::fs::read(path).map_err(|e| XenError::file(path, e))?)?; let g = to_grids(&g)?; let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Volume".into()); let id = doc.new_block(&name, "Volume");
    if let Some(b) = doc.blocks.get_mut(id) { b.props.set_raw("filepath", path.to_string_lossy().into_owned()); b.data = BlockData::Volume(g); } Ok((vec![doc.add_object(&name, ObjectData::Block(id))], notes))
}
