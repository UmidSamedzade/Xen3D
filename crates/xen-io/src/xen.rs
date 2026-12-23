//! The native `.xen` file.
//!
//! Layout: magic "XEN3DDOC", u32 format version, u32 piece count, per piece (u32 compressed, u32 raw length, u64 checksum of
//! the compressed bytes), u64 header checksum, then the pieces. Each piece is a zstd frame, so pieces compress and load on
//! every core; the checksums report any changed byte, including ones zstd itself ignores. The joined content is: u64 manifest length, the document as self-describing MessagePack
//! with its large arrays emptied, then those arrays in order as (u64 byte length, little-endian data).
use crate::util;
use rayon::prelude::*;
use serde::Serialize;
use std::{path::Path, sync::Arc};
use xen_core::{AttrData, Attribute, Document, Mesh, Pixels, Result, ShapeKey, ShapeKeys, XenError};

pub const VERSION: u32 = 2;
const MAGIC: &[u8; 8] = b"XEN3DDOC";
const PIECE: usize = 4 << 20;

#[cfg(target_endian = "big")]
compile_error!("the .xen format is written from memory and assumes a little-endian machine");

struct Writer(Vec<u8>);
impl Writer {
    fn put<T: bytemuck::NoUninit>(&mut self, v: &[T]) {
        let b: &[u8] = bytemuck::cast_slice(v);
        self.0.extend_from_slice(&(b.len() as u64).to_le_bytes());
        self.0.extend_from_slice(b);
    }
}
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn bytes(&mut self) -> Result<&'a [u8]> {
        let damaged = || XenError::invalid("the file is damaged: an array runs past the end");
        let (n, rest) = self.0.split_at_checked(8).ok_or_else(damaged)?;
        let n = u64::from_le_bytes(n.try_into().map_err(|_| damaged())?) as usize;
        let (data, rest) = rest.split_at_checked(n).ok_or_else(damaged)?;
        self.0 = rest;
        Ok(data)
    }
    fn get<T: bytemuck::AnyBitPattern + bytemuck::NoUninit>(&mut self) -> Result<Vec<T>> {
        let b = self.bytes()?;
        let size = std::mem::size_of::<T>();
        if b.len() % size != 0 { return Err(XenError::invalid("the file is damaged: an array has a wrong length")); }
        // The source is not aligned, so copy into an aligned vector.
        let mut v = vec![T::zeroed(); b.len() / size];
        bytemuck::cast_slice_mut::<T, u8>(&mut v).copy_from_slice(b);
        Ok(v)
    }
}

/// The mesh without its large arrays, and those arrays appended to `w`.
fn strip(m: &Mesh, w: &mut Writer) -> Mesh {
    w.put(&m.positions);
    w.put(&m.edges);
    w.put(&m.face_offsets);
    w.put(&m.corner_vert);
    w.put(&m.corner_edge);
    let attributes = m.attributes.iter().map(|(name, a)| {
        let data = match &a.data {
            AttrData::Bool(v) => { let b: Vec<u8> = v.iter().map(|&x| x as u8).collect(); w.put(&b); AttrData::Bool(vec![]) }
            AttrData::Int(v) => { w.put(v); AttrData::Int(vec![]) }
            AttrData::Float(v) => { w.put(v); AttrData::Float(vec![]) }
            AttrData::Float2(v) => { w.put(v); AttrData::Float2(vec![]) }
            AttrData::Float3(v) => { w.put(v); AttrData::Float3(vec![]) }
            AttrData::Color(v) => { w.put(v); AttrData::Color(vec![]) }
            AttrData::ByteColor(v) => { w.put(v); AttrData::ByteColor(vec![]) }
            AttrData::Quat(v) => { w.put(v); AttrData::Quat(vec![]) }
            AttrData::Str(v) => AttrData::Str(v.clone()),
        };
        (name.clone(), Attribute { domain: a.domain, data })
    }).collect();
    let counts: Vec<u32> = m.weights.iter().map(|x| x.len() as u32).collect();
    let groups: Vec<u16> = m.weights.iter().flatten().map(|x| x.0).collect();
    let values: Vec<f32> = m.weights.iter().flatten().map(|x| x.1).collect();
    w.put(&counts);
    w.put(&groups);
    w.put(&values);
    let shape_keys = m.shape_keys.as_ref().map(|s| ShapeKeys {
        relative: s.relative, eval_time: s.eval_time, anim: s.anim.clone(),
        keys: s.keys.iter().map(|k| { w.put(&k.positions); ShapeKey { name: k.name.clone(), value: k.value, slider_min: k.slider_min, slider_max: k.slider_max, mute: k.mute, relative_to: k.relative_to, vertex_group: k.vertex_group.clone(), positions: vec![] } }).collect(),
    });
    Mesh {
        name: m.name.clone(), positions: vec![], edges: vec![], face_offsets: vec![], corner_vert: vec![], corner_edge: vec![], attributes, uv_maps: m.uv_maps.clone(), active_uv: m.active_uv,
        active_render_uv: m.active_render_uv, active_color: m.active_color.clone(), materials: m.materials.clone(), vertex_groups: m.vertex_groups.clone(), weights: vec![], shape_keys, custom: m.custom.clone(),
    }
}

fn fill(m: &mut Mesh, r: &mut Reader) -> Result<()> {
    m.positions = r.get()?;
    m.edges = r.get()?;
    m.face_offsets = r.get()?;
    m.corner_vert = r.get()?;
    m.corner_edge = r.get()?;
    for a in m.attributes.values_mut() {
        match &mut a.data {
            AttrData::Bool(v) => *v = r.bytes()?.iter().map(|&x| x != 0).collect(),
            AttrData::Int(v) => *v = r.get()?,
            AttrData::Float(v) => *v = r.get()?,
            AttrData::Float2(v) => *v = r.get()?,
            AttrData::Float3(v) => *v = r.get()?,
            AttrData::Color(v) => *v = r.get()?,
            AttrData::ByteColor(v) => *v = r.get()?,
            AttrData::Quat(v) => *v = r.get()?,
            AttrData::Str(_) => {}
        }
    }
    let counts: Vec<u32> = r.get()?;
    let groups: Vec<u16> = r.get()?;
    let values: Vec<f32> = r.get()?;
    if counts.iter().map(|&c| c as usize).sum::<usize>() != groups.len() || groups.len() != values.len() { return Err(XenError::invalid("the file is damaged: vertex weights do not add up")); }
    let mut at = 0;
    m.weights = counts.iter().map(|&n| { let w = (at..at + n as usize).map(|i| (groups[i], values[i])).collect(); at += n as usize; w }).collect();
    if let Some(s) = &mut m.shape_keys { for k in &mut s.keys { k.positions = r.get()?; } }
    Ok(())
}

/// FNV-1a over 8 bytes at a time: any single changed byte changes the result.
fn fnv(b: &[u8]) -> u64 {
    let step = |h: u64, x: u64| (h ^ x).wrapping_mul(0x100_0000_01b3);
    let (words, tail) = b.as_chunks::<8>();
    let h = words.iter().fold(0xcbf2_9ce4_8422_2325, |h, w| step(h, u64::from_le_bytes(*w)));
    tail.iter().fold(h, |h, &x| step(h, x as u64))
}

/// The file's bytes.
pub fn to_bytes(doc: &Document) -> Result<Vec<u8>> {
    let mut blobs = Writer(vec![]);
    let mut slim = doc.clone();
    for id in slim.meshes.ids() {
        let Some(m) = slim.meshes.get_mut(id) else { continue };
        *m = Arc::new(strip(m, &mut blobs));
    }
    for id in slim.images.ids() {
        let Some(img) = slim.images.get_mut(id) else { continue };
        match &mut img.pixels {
            Some(Pixels::U8(v)) => { blobs.put(v); *v = Arc::new(vec![]); }
            Some(Pixels::F32(v)) => { blobs.put(v); *v = Arc::new(vec![]); }
            None => {}
        }
        if let Some(p) = &mut img.packed { blobs.put(p); *p = Arc::new(vec![]); }
    }
    let mut manifest = vec![];
    slim.serialize(&mut rmp_serde::Serializer::new(&mut manifest).with_struct_map()).map_err(|e| XenError::invalid(format!("cannot serialise the document: {e}")))?;
    let mut content = Vec::with_capacity(8 + manifest.len() + blobs.0.len());
    content.extend_from_slice(&(manifest.len() as u64).to_le_bytes());
    content.append(&mut manifest);
    content.append(&mut blobs.0);

    let pieces: Vec<std::io::Result<(Vec<u8>, u64)>> = content.par_chunks(PIECE).map(|c| {
        let z = zstd::bulk::Compressor::new(1)?.compress(c)?;
        let sum = fnv(&z);
        Ok((z, sum))
    }).collect();
    let pieces = pieces.into_iter().collect::<std::io::Result<Vec<_>>>()?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(pieces.len() as u32).to_le_bytes());
    for (p, raw) in pieces.iter().zip(content.chunks(PIECE)) {
        out.extend_from_slice(&(p.0.len() as u32).to_le_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&p.1.to_le_bytes());
    }
    let sum = fnv(&out);
    out.extend_from_slice(&sum.to_le_bytes());
    for p in pieces { out.extend_from_slice(&p.0); }
    Ok(out)
}

/// Writes the document. The file is replaced atomically: a crash leaves the old one intact.
pub fn save(doc: &Document, path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    doc.sound(None).map_err(|e| XenError::file(path, e))?; util::write_atomic(path, &to_bytes(doc).map_err(|e| XenError::file(path, e))?)
}

pub fn from_bytes(data: &[u8]) -> Result<Document> {
    let damaged = |what: &str| XenError::invalid(format!("the file is damaged: {what}"));
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| damaged("it ends inside the header"));
    if data.get(..8) != Some(MAGIC) { return Err(XenError::invalid("not a .xen file")); }
    let version = word(8)?;
    if version > VERSION { return Err(XenError::invalid(format!("written by a newer Xen3D (format {version}; this build reads up to {VERSION}): update Xen3D to open it"))); }
    if version == 0 { return Err(damaged("format version 0")); }
    if version < VERSION { return Err(XenError::unsupported(format!(".xen format {version}, written by a pre-release build"))); }
    let count = word(12)? as usize;
    let table = 16 + count.checked_mul(16).filter(|&n| n <= data.len()).ok_or_else(|| damaged("bad piece count"))?;
    let sum = data.get(table..table + 8).ok_or_else(|| damaged("it ends inside the header"))?;
    if sum != fnv(&data[..table]).to_le_bytes() { return Err(damaged("header checksum mismatch")); }
    let mut pieces = Vec::with_capacity(count);
    let mut at = table + 8;
    for i in 0..count {
        let entry = 16 + i * 16;
        let (packed, raw) = (word(entry)? as usize, word(entry + 4)? as usize);
        let sum = u64::from(word(entry + 8)?) | u64::from(word(entry + 12)?) << 32;
        if raw > PIECE { return Err(damaged("an oversized piece")); }
        pieces.push((data.get(at..at + packed).ok_or_else(|| damaged("it is cut short"))?, raw, sum));
        at += packed;
    }
    if at != data.len() { return Err(damaged("unexpected data at the end")); }
    let total: usize = pieces.iter().map(|p| p.1).sum();
    let mut content = vec![0u8; total];
    let mut slots = vec![];
    let mut rest = &mut content[..];
    for p in &pieces { let (a, b) = rest.split_at_mut(p.1); slots.push(a); rest = b; }
    slots.into_par_iter().zip(&pieces).try_for_each(|(out, (z, raw, sum))| {
        if fnv(z) != *sum { return Err(damaged("checksum mismatch")); }
        match zstd::bulk::Decompressor::new().and_then(|mut d| d.decompress_to_buffer(z, out)) {
            Ok(n) if n == *raw => Ok(()),
            Ok(_) => Err(damaged("a piece has the wrong length")),
            Err(e) => Err(damaged(&format!("compression error ({e})"))),
        }
    })?;
    let mut r = Reader(&content);
    let manifest = r.bytes()?;
    let mut doc: Document = rmp_serde::from_slice(manifest).map_err(|e| damaged(&format!("the document structure does not read ({e})")))?;
    for id in doc.meshes.ids() {
        let Some(m) = doc.meshes.get_mut(id) else { continue };
        fill(Arc::make_mut(m), &mut r)?;
    }
    for id in doc.images.ids() {
        let Some(img) = doc.images.get_mut(id) else { continue };
        match &mut img.pixels {
            Some(Pixels::U8(v)) => *v = Arc::new(r.bytes()?.to_vec()),
            Some(Pixels::F32(v)) => *v = Arc::new(r.get()?),
            None => {}
        }
        if let Some(p) = &mut img.packed { *p = Arc::new(r.bytes()?.to_vec()); }
    }
    if !r.0.is_empty() { return Err(damaged("more arrays than the document names")); }
    Ok(doc)
}

/// Opens a `.xen` file. `filepath` of the returned document is `path`.
pub fn load(path: impl AsRef<Path>) -> Result<Document> {
    let path = path.as_ref();
    let mut doc = from_bytes(&util::read(path)?).map_err(|e| XenError::file(path, e))?;
    doc.filepath = Some(path.to_path_buf());
    Ok(doc)
}
