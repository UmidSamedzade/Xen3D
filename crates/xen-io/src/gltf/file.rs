//! The container: JSON, GLB chunks, buffers and accessors, all bounds-checked.
use crate::util;
use rayon::prelude::*;
use serde_json::Value;
use std::{borrow::Cow, path::Path};
use xen_core::{Result, XenError};

pub(super) fn bad(m: impl Into<String>) -> XenError { XenError::invalid(m) }

pub(super) struct Gltf { pub json: Value, buffers: Vec<Vec<u8>> }

/// Accessor data widened to one type.
pub(super) struct Floats { pub n: usize, pub v: Vec<f32> }
impl Floats {
    pub fn count(&self) -> usize { self.v.len() / self.n.max(1) }
}

pub(super) fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] { v[key].as_array().map_or(&[], |a| a.as_slice()) }
pub(super) fn index(v: &Value) -> Option<usize> { v.as_u64().map(|x| x as usize) }
pub(super) fn floats<const N: usize>(v: &Value, default: [f32; N]) -> [f32; N] {
    let mut o = default;
    if let Some(a) = v.as_array() { for (x, y) in o.iter_mut().zip(a) { *x = y.as_f64().unwrap_or(0.0) as f32; } }
    o
}
pub(super) fn number(v: &Value, default: f32) -> f32 { v.as_f64().map_or(default, |x| x as f32) }

fn base64(s: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let d = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' | b'\r' | b'\n' => continue, _ => return Err(bad("bad base64 data URI")) };
        acc = acc << 6 | d as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    Ok(out)
}

/// Percent-decoding for relative file URIs.
pub(super) fn decode_uri(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn resolve_uri(uri: &str, dir: &Path) -> Result<Vec<u8>> {
    if let Some(data) = uri.strip_prefix("data:") {
        let (head, body) = data.split_once(',').ok_or_else(|| bad("data URI without a comma"))?;
        if !head.ends_with(";base64") { return Err(bad("data URI that is not base64")); }
        return base64(body);
    }
    let name = decode_uri(uri);
    util::read(&dir.join(name))
}

const KNOWN_REQUIRED: [&str; 16] = ["KHR_materials_clearcoat", "KHR_materials_sheen", "KHR_materials_specular", "KHR_materials_anisotropy", "KHR_materials_volume", "KHR_materials_dispersion", "KHR_materials_iridescence", "KHR_materials_pbrSpecularGlossiness", "EXT_mesh_gpu_instancing", "KHR_materials_transmission", "KHR_materials_ior", "KHR_materials_emissive_strength", "KHR_texture_transform", "KHR_lights_punctual", "KHR_mesh_quantization", "KHR_materials_unlit"];

impl Gltf {
    pub fn parse(data: &[u8], dir: &Path) -> Result<Self> {
        let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| bad(format!("byte {at}: the GLB is cut short")));
        let (text, mut bin): (Cow<[u8]>, Option<Vec<u8>>) = if data.starts_with(b"glTF") {
            let version = word(4)?;
            if version != 2 { return Err(bad(format!("GLB version {version}; only 2 is supported"))); }
            let (mut at, mut json, mut bin) = (12, None, None);
            while at + 8 <= data.len() {
                let (len, kind) = (word(at)? as usize, word(at + 4)?);
                let chunk = data.get(at + 8..at + 8 + len).ok_or_else(|| bad(format!("byte {at}: a chunk runs past the end of the file")))?;
                match kind { 0x4E4F_534A => json = Some(chunk), 0x004E_4942 if bin.is_none() => bin = Some(chunk.to_vec()), _ => {} }
                at += 8 + len;
            }
            (Cow::Borrowed(json.ok_or_else(|| bad("GLB without a JSON chunk"))?), bin)
        } else { (Cow::Borrowed(data), None) };
        let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
        let json: Value = serde_json::from_slice(text).map_err(|e| bad(format!("line {} column {}: {e}", e.line(), e.column())))?;
        match json["asset"]["version"].as_str() {
            Some(v) if v.starts_with("2.") => {}
            v => return Err(bad(format!("glTF version {}; only 2.x is supported", v.unwrap_or("missing")))),
        }
        for e in arr(&json, "extensionsRequired") {
            let e = e.as_str().unwrap_or("?");
            if !KNOWN_REQUIRED.contains(&e) { return Err(XenError::unsupported(format!("glTF extension '{e}', which this file requires"))); }
        }
        let mut buffers = vec![];
        for (i, b) in arr(&json, "buffers").iter().enumerate() {
            let bytes = match b["uri"].as_str() {
                Some(u) => resolve_uri(u, dir)?,
                None => bin.take().ok_or_else(|| bad(format!("buffer {i} has no uri and there is no binary chunk")))?,
            };
            let want = index(&b["byteLength"]).unwrap_or(0);
            if bytes.len() < want { return Err(bad(format!("buffer {i} has {} bytes, fewer than its byteLength {want}", bytes.len()))); }
            buffers.push(bytes);
        }
        Ok(Self { json, buffers })
    }

    /// The bytes of a buffer view and its stride.
    pub fn view(&self, i: usize) -> Result<(&[u8], Option<usize>)> {
        let v = &self.json["bufferViews"][i];
        if v.is_null() { return Err(bad(format!("bufferView {i} does not exist"))); }
        let buffer = self.buffers.get(index(&v["buffer"]).unwrap_or(usize::MAX)).ok_or_else(|| bad(format!("bufferView {i} names a missing buffer")))?;
        let (off, len) = (index(&v["byteOffset"]).unwrap_or(0), index(&v["byteLength"]).ok_or_else(|| bad(format!("bufferView {i} has no byteLength")))?);
        let data = off.checked_add(len).and_then(|end| buffer.get(off..end)).ok_or_else(|| bad(format!("bufferView {i} runs past its buffer")))?;
        Ok((data, index(&v["byteStride"])))
    }

    /// Reads `count` elements of `n` components of `kind` from a view through `map`.
    fn elements<T: Send + Copy + Default>(&self, view: usize, offset: usize, kind: u64, count: usize, n: usize, map: impl Fn(&[u8]) -> T + Sync) -> Result<Vec<T>> {
        let size = component_size(kind)?;
        let (data, stride) = self.view(view)?;
        let element = size * n;
        let stride = stride.unwrap_or(element);
        let stride = stride.max(element);
        if count == 0 { return Ok(vec![]); }
        let need = (count - 1).checked_mul(stride).and_then(|x| x.checked_add(element + offset)).ok_or_else(|| bad("accessor size overflows"))?;
        if need > data.len() { return Err(bad(format!("an accessor needs {need} bytes of bufferView {view}, which has {}", data.len()))); }
        let data = &data[offset..];
        let mut out = vec![T::default(); count * n];
        out.par_chunks_mut(n).with_min_len(4096).enumerate().for_each(|(i, o)| {
            for (k, o) in o.iter_mut().enumerate() { *o = map(&data[i * stride + k * size..i * stride + (k + 1) * size]); }
        });
        Ok(out)
    }

    fn accessor(&self, i: usize) -> Result<(&Value, u64, usize, usize)> {
        let a = &self.json["accessors"][i];
        if a.is_null() { return Err(bad(format!("accessor {i} does not exist"))); }
        let kind = a["componentType"].as_u64().unwrap_or(0);
        component_size(kind)?;
        let count = index(&a["count"]).ok_or_else(|| bad(format!("accessor {i} has no count")))?;
        // Without data behind it an accessor is all zeros, so bound what a small file can ask for.
        if count > 100_000_000 { return Err(bad(format!("accessor {i} declares {count} elements"))); }
        let n = match a["type"].as_str() { Some("SCALAR") => 1, Some("VEC2") => 2, Some("VEC3") => 3, Some("VEC4") => 4, Some("MAT4") => 16, t => return Err(XenError::unsupported(format!("accessor type {t:?}"))) };
        Ok((a, kind, count, n))
    }

    fn read<T: Send + Sync + Copy + Default>(&self, i: usize, map: impl Fn(u64, &[u8]) -> T + Sync) -> Result<(usize, Vec<T>)> {
        let (a, kind, count, n) = self.accessor(i)?;
        let mut v = match index(&a["bufferView"]) {
            Some(view) => self.elements(view, index(&a["byteOffset"]).unwrap_or(0), kind, count, n, |b| map(kind, b))?,
            None => vec![T::default(); count * n],
        };
        let s = &a["sparse"];
        if !s.is_null() {
            let c = index(&s["count"]).unwrap_or(0);
            if c > count { return Err(bad(format!("accessor {i}: more sparse entries than elements"))); }
            let ik = s["indices"]["componentType"].as_u64().unwrap_or(0);
            let at = self.elements(index(&s["indices"]["bufferView"]).ok_or_else(|| bad("sparse indices without a view"))?, index(&s["indices"]["byteOffset"]).unwrap_or(0), ik, c, 1, |b| unsigned(ik, b))?;
            let values = self.elements(index(&s["values"]["bufferView"]).ok_or_else(|| bad("sparse values without a view"))?, index(&s["values"]["byteOffset"]).unwrap_or(0), kind, c, n, |b| map(kind, b))?;
            for (k, &e) in at.iter().enumerate() {
                let e = e as usize;
                if e >= count { return Err(bad(format!("accessor {i}: sparse index {e} out of range"))); }
                v[e * n..(e + 1) * n].copy_from_slice(&values[k * n..(k + 1) * n]);
            }
        }
        Ok((n, v))
    }

    /// Any numeric accessor as floats; `normalized` integers are scaled to 0..1 or -1..1.
    pub fn floats(&self, i: usize) -> Result<Floats> {
        let normalized = self.json["accessors"][i]["normalized"].as_bool().unwrap_or(false);
        let (n, v) = self.read(i, move |kind, b| {
            let (value, max) = match kind {
                5120 => (b[0] as i8 as f32, 127.0), 5121 => (b[0] as f32, 255.0),
                5122 => (i16::from_le_bytes([b[0], b[1]]) as f32, 32767.0), 5123 => (u16::from_le_bytes([b[0], b[1]]) as f32, 65535.0),
                5125 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, u32::MAX as f32),
                _ => return f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            };
            if normalized { (value / max).max(-1.0) } else { value }
        })?;
        if let Some(k) = v.iter().position(|x| !x.is_finite()) { return Err(bad(format!("accessor {i}: element {} is not finite", k / n))); }
        Ok(Floats { n, v })
    }

    /// Like `floats`, requiring the component count.
    pub fn vectors(&self, i: usize, n: usize, what: &str) -> Result<Floats> {
        let f = self.floats(i)?;
        if f.n != n { return Err(bad(format!("{what} (accessor {i}) has {} components; {n} are needed", f.n))); }
        Ok(f)
    }

    /// Indices and joint numbers.
    pub fn uints(&self, i: usize) -> Result<(usize, Vec<u32>)> {
        let kind = self.json["accessors"][i]["componentType"].as_u64().unwrap_or(0);
        if !matches!(kind, 5121 | 5123 | 5125) { return Err(bad(format!("accessor {i} must hold unsigned integers"))); }
        self.read(i, unsigned)
    }
}

fn component_size(kind: u64) -> Result<usize> { match kind { 5120 | 5121 => Ok(1), 5122 | 5123 => Ok(2), 5125 | 5126 => Ok(4), k => Err(bad(format!("unknown componentType {k}"))) } }
fn unsigned(kind: u64, b: &[u8]) -> u32 { match kind { 5121 => b[0] as u32, 5123 => u16::from_le_bytes([b[0], b[1]]) as u32, _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } }
