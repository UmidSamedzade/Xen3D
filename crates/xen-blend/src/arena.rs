//! Building one datablock for a .blend file: its blocks, with pointers between them. What Blender keeps in each struct, and what a new one of
//! everything holds, comes from layout.bin (tools/layout.py).
use crate::file::{Field, Num, Struct, num, parse_dna};
use serde_json::Value as J;
use std::{borrow::Cow, collections::HashMap, sync::LazyLock};

pub struct Layout { pub header: Vec<u8>, pub dna: Vec<u8>, pub types: Vec<String>, type_struct: Vec<Option<u32>>, pub structs: Vec<Struct>, kinds: Vec<Num>, by_name: HashMap<String, u32>, templates: HashMap<String, Vec<Piece>>, blob: Vec<u8>, object_types: HashMap<String, i64> }
struct Piece { st: u32, count: usize, at: usize, len: usize, ptrs: Vec<(usize, usize)> }

pub static LAYOUT: LazyLock<Layout> = LazyLock::new(|| {
    let d = zstd::decode_all(&include_bytes!("layout.bin")[..]).expect("layout.bin is checked by the tests"); let n = u32::from_le_bytes([d[0], d[1], d[2], d[3]]) as usize;
    let j: J = serde_json::from_slice(&d[4..4 + n]).expect("layout.bin is checked by the tests"); let blob = d[4 + n..].to_vec(); let (s, u) = (|j: &J| j.as_str().unwrap_or("").to_string(), |j: &J| j.as_u64().unwrap_or(0) as usize);
    let mut names: Vec<String> = vec![]; let mut types: Vec<String> = vec![]; let mut at: [HashMap<String, u16>; 2] = Default::default();
    let mut of = |k: usize, list: &mut Vec<String>, x: &J| -> u16 { let x = s(x); *at[k].entry(x.clone()).or_insert_with(|| { list.push(x); list.len() as u16 - 1 }) };
    let mut body: Vec<u16> = vec![]; let list = j["structs"].as_array().expect("checked");
    for t in ["char", "uchar", "short", "ushort", "int"] { of(1, &mut types, &J::String(t.into())); }
    for x in list { let f = x[1].as_array().expect("checked"); body.extend([of(1, &mut types, &x[0]), f.len() as u16]); for f in f { body.extend([of(1, &mut types, &f[0]), of(0, &mut names, &f[1])]); } }
    let mut dna = b"SDNA".to_vec(); let pad = |d: &mut Vec<u8>| while !d.len().is_multiple_of(4) { d.push(0); };
    for (tag, l) in [(b"NAME", &names), (b"TYPE", &types)] { dna.extend(tag); dna.extend((l.len() as u32).to_le_bytes()); for x in l { dna.extend(x.as_bytes()); dna.push(0); } pad(&mut dna); }
    dna.extend(b"TLEN"); for t in &types { let n = j["sizes"][t].as_u64().unwrap_or(match t.as_str() { "char" | "uchar" => 1, "short" | "ushort" => 2, "int" => 4, _ => 0 }); dna.extend((n as u16).to_le_bytes()); } pad(&mut dna);
    dna.extend(b"STRC"); dna.extend((list.len() as u32).to_le_bytes()); for x in body { dna.extend(x.to_le_bytes()); }
    let (types, type_struct, structs) = parse_dna(&dna).expect("layout.bin is checked by the tests"); let by_name: HashMap<String, u32> = structs.iter().enumerate().map(|(i, s)| (types[s.ty as usize].clone(), i as u32)).collect();
    let templates = j["templates"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_array().into_iter().flatten().map(|p| Piece { st: by_name[p[0].as_str().unwrap_or("")], count: u(&p[1]), at: u(&p[2]), len: u(&p[3]), ptrs: p[4].as_array().into_iter().flatten().map(|x| (u(&x[0]), u(&x[1]))).collect() }).collect())).collect();
    let object_types = j["object types"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0))).collect();
    Layout { header: s(&j["header"]).into_bytes(), dna, kinds: types.iter().map(|t| num(t)).collect(), types, type_struct, structs, by_name, templates, blob, object_types }
});
impl Layout {
    pub fn has(&self, template: &str) -> bool { self.templates.contains_key(template) }
    pub fn object_type(&self, kind: &str) -> i64 { self.object_types.get(kind).copied().unwrap_or(0) }
    pub fn size(&self, st: &str) -> usize { self.structs[self.by_name[st] as usize].size }
    pub fn offset(&self, st: &str, field: &str) -> usize { self.structs[self.by_name[st] as usize].field(field).map_or(0, |f| f.offset) }
}

pub struct Out<'a> { pub st: u32, pub count: usize, pub data: Cow<'a, [u8]> }
/// A struct inside a block.
#[derive(Clone, Copy, Debug)]
pub struct At { pub block: usize, pub offset: usize, st: u32 }
struct Place { block: usize, offset: usize, field: &'static Field, left: usize }

/// The blocks of one datablock; the first is the datablock itself. An address is the datablock's own base plus 16 for each block.
pub struct Arena<'a> { pub base: u64, pub blocks: Vec<Out<'a>> }
pub fn base_of(id: usize) -> u64 { (id as u64 + 1) << 36 }

impl<'a> Arena<'a> {
    pub fn new(id: usize) -> Self { Self { base: base_of(id), blocks: vec![] } }
    pub fn address(&self, block: usize) -> u64 { self.base + 16 * (block as u64 + 1) }
    fn block_at(&self, address: u64) -> Option<usize> { address.checked_sub(self.base + 16).map(|x| (x / 16) as usize).filter(|&i| i < self.blocks.len()) }
    /// `n` zeroed structs in one block.
    pub fn many(&mut self, st: &str, n: usize) -> At { let l = &*LAYOUT; let i = l.by_name[st]; self.blocks.push(Out { st: i, count: n, data: vec![0; l.structs[i as usize].size * n].into() }); At { block: self.blocks.len() - 1, offset: 0, st: i } }
    pub fn zero(&mut self, st: &str) -> At { self.many(st, 1) }
    pub fn nth(&self, a: At, i: usize) -> At { At { offset: a.offset + i * LAYOUT.structs[a.st as usize].size, ..a } }
    /// A new one of what the template names, with all that hangs on it.
    pub fn template(&mut self, name: &str) -> At {
        let l = &*LAYOUT; let Some(p) = l.templates.get(name) else { panic!("layout.bin has no template '{name}'") }; let first = self.blocks.len();
        for x in p { let mut d = l.blob[x.at..x.at + x.len].to_vec(); for (at, to) in &x.ptrs { d[*at..*at + 8].copy_from_slice(&(self.base + 16 * ((first + to) as u64 + 1)).to_le_bytes()); } self.blocks.push(Out { st: x.st, count: x.count, data: d.into() }); }
        At { block: first, offset: 0, st: p[0].st }
    }
    /// Plain bytes; the address.
    pub fn raw(&mut self, d: impl Into<Cow<'a, [u8]>>) -> u64 { self.blocks.push(Out { st: 0, count: 1, data: d.into() }); self.address(self.blocks.len() - 1) }
    /// Plain numbers; 0 for none.
    pub fn slice<T: bytemuck::NoUninit>(&mut self, d: &'a [T]) -> u64 { if d.is_empty() { 0 } else { self.raw(bytemuck::cast_slice::<T, u8>(d)) } }
    pub fn text(&mut self, s: &str) -> u64 { let mut b = s.replace('\0', "").into_bytes(); b.push(0); self.raw(b) }
    pub fn pointers(&mut self, p: &[u64]) -> u64 { if p.is_empty() { 0 } else { self.raw(p.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()) } }
    pub fn first(&self) -> At { At { block: 0, offset: 0, st: self.blocks[0].st } }
    pub fn get_text(&self, a: At, path: &str) -> String { self.place(a, path).filter(|p| p.field.ptr == 0).map_or(String::new(), |p| crate::file::cstr(&self.blocks[p.block].data[p.offset..p.offset + p.left])) }
    pub fn to(&self, a: At) -> u64 { if a.offset == 0 { self.address(a.block) } else { self.address(a.block) + a.offset as u64 } }

    fn place(&self, a: At, path: &str) -> Option<Place> {
        let l = &*LAYOUT; let (mut a, mut rest) = (a, path);
        loop {
            let end = rest.find(['.', '>', '[']).unwrap_or(rest.len()); let f = l.structs[a.st as usize].field(&rest[..end])?; let mut o = a.offset + f.offset; let mut left = f.count; rest = &rest[end..];
            if let Some(r) = rest.strip_prefix('[') { let e = r.find(']')?; let i: usize = r[..e].parse().ok()?; if i >= f.count { return None; } o += i * f.elem; left -= i; rest = &r[e + 1..]; }
            if rest.is_empty() { return Some(Place { block: a.block, offset: o, field: f, left }); }
            let (op, r) = rest.split_at(1); rest = r;
            a = if op == "." { At { block: a.block, offset: o, st: l.type_struct[f.ty as usize].filter(|_| f.ptr == 0)? } }
                else { let p = u64::from_le_bytes(self.blocks[a.block].data[o..o + 8].try_into().ok()?); if p == 0 { return None; } let b = self.block_at(p)?; At { block: b, offset: 0, st: self.blocks[b].st } };
        }
    }
    pub fn has(&self, a: At, path: &str) -> bool { self.place(a, path).is_some() }
    pub fn sub(&self, a: At, path: &str) -> Option<At> { let p = self.place(a, path)?; Some(At { block: p.block, offset: p.offset, st: LAYOUT.type_struct[p.field.ty as usize].filter(|_| p.field.ptr == 0)? }) }
    pub fn follow(&self, a: At, path: &str) -> Option<At> { let b = self.block_at(self.get_ptr(a, path))?; Some(At { block: b, offset: 0, st: self.blocks[b].st }) }
    pub fn kind(&self, a: At) -> &'static str { let l = &*LAYOUT; &l.types[l.structs[a.st as usize].ty as usize] }
    fn put(&mut self, p: &Place, i: usize, b: &[u8]) { let o = p.offset + i * p.field.elem; self.blocks[p.block].data.to_mut()[o..o + b.len()].copy_from_slice(b); }
    /// False: there is no such field here.
    pub fn num(&mut self, a: At, path: &str, i: usize, v: f64) -> bool {
        let Some(p) = self.place(a, path).filter(|p| p.field.ptr == 0 && i < p.left) else { return false };
        match LAYOUT.kinds[p.field.ty as usize] {
            Num::I8 => self.put(&p, i, &(v as i8).to_le_bytes()), Num::U8 => self.put(&p, i, &[if v < 0.0 { v as i8 as u8 } else { v as u8 }]), Num::I16 => self.put(&p, i, &(v as i16).to_le_bytes()), Num::U16 => self.put(&p, i, &(v as u16).to_le_bytes()), Num::I32 => self.put(&p, i, &(v as i32).to_le_bytes()), Num::U32 => self.put(&p, i, &(v as i64 as u32).to_le_bytes()),
            Num::I64 => self.put(&p, i, &(v as i64).to_le_bytes()), Num::U64 => self.put(&p, i, &(v as u64).to_le_bytes()), Num::F32 => self.put(&p, i, &(v as f32).to_le_bytes()), Num::F64 => self.put(&p, i, &v.to_le_bytes()), Num::Other => return false,
        }
        true
    }
    pub fn int(&mut self, a: At, path: &str, v: impl Into<i64>) { let v = v.into(); let ok = self.num(a, path, 0, v as f64); debug_assert!(ok, "{}.{path}", self.kind(a)); }
    pub fn f32s(&mut self, a: At, path: &str, v: &[f32]) { for (i, x) in v.iter().enumerate() { let ok = self.num(a, path, i, *x as f64); debug_assert!(ok, "{}.{path}[{i}]", self.kind(a)); } }
    pub fn get(&self, a: At, path: &str, i: usize) -> Option<i64> {
        let p = self.place(a, path).filter(|p| p.field.ptr == 0 && i < p.left)?; let o = p.offset + i * p.field.elem; let d = &self.blocks[p.block].data[o..o + p.field.elem];
        Some(match LAYOUT.kinds[p.field.ty as usize] { Num::I8 => d[0] as i8 as i64, Num::U8 => d[0] as i64, Num::I16 => i16::from_le_bytes([d[0], d[1]]) as i64, Num::U16 => u16::from_le_bytes([d[0], d[1]]) as i64, Num::I32 => i32::from_le_bytes(d.try_into().ok()?) as i64, Num::U32 => u32::from_le_bytes(d.try_into().ok()?) as i64, _ => return None })
    }
    /// Sets and clears bits.
    pub fn bits(&mut self, a: At, path: &str, i: usize, mask: i64, v: i64) -> bool { let Some(x) = self.get(a, path, i) else { return false }; self.num(a, path, i, (x & !mask | v & mask) as f64) }
    pub fn ptr(&mut self, a: At, path: &str, v: u64) -> bool { let Some(p) = self.place(a, path).filter(|p| p.field.ptr > 0) else { return false }; self.put(&p, 0, &v.to_le_bytes()); true }
    pub fn link(&mut self, a: At, path: &str, b: At) { let v = self.to(b); let ok = self.ptr(a, path, v); debug_assert!(ok, "{}.{path}", self.kind(a)); }
    pub fn get_ptr(&self, a: At, path: &str) -> u64 { self.place(a, path).filter(|p| p.field.ptr > 0).and_then(|p| Some(u64::from_le_bytes(self.blocks[p.block].data[p.offset..p.offset + 8].try_into().ok()?))).unwrap_or(0) }
    /// Into a char array (cut at a whole letter) or behind a char pointer. False: no such field, or it did not fit.
    pub fn str(&mut self, a: At, path: &str, s: &str) -> bool {
        let Some(p) = self.place(a, path) else { return false }; if p.field.ptr > 0 { let t = if s.is_empty() { 0 } else { self.text(s) }; self.put(&p, 0, &t.to_le_bytes()); return true; }
        let mut n = s.len().min(p.left - 1); while !s.is_char_boundary(n) { n -= 1; } let mut b = s.as_bytes()[..n].to_vec(); b.resize(p.left, 0); self.put(&p, 0, &b); n == s.len()
    }
    /// The items of a list a template came with.
    pub fn items(&self, a: At, path: &str) -> Vec<At> { let mut o = vec![]; let mut at = self.follow(a, &format!("{path}.first")); while let Some(x) = at { o.push(x); at = self.follow(x, if self.has(x, "next") { "next" } else { "modifier.next" }); } o }
    /// Chains the items ("next" and "prev") and hangs them on a list.
    pub fn list(&mut self, a: At, path: &str, items: &[At]) {
        let n = |s: &Self, i: At, k: &str| -> String { if s.has(i, k) { k.into() } else { format!("modifier.{k}") } };
        for w in items.windows(2) { let (x, y) = (n(self, w[0], "next"), n(self, w[1], "prev")); self.link(w[0], &x, w[1]); self.link(w[1], &y, w[0]); }
        if let (Some(&f), Some(&l)) = (items.first(), items.last()) { let (p, x) = (n(self, f, "prev"), n(self, l, "next")); self.ptr(f, &p, 0); self.ptr(l, &x, 0); }
        let (f, l) = (items.first().map_or(0, |x| self.to(*x)), items.last().map_or(0, |x| self.to(*x))); let ok = self.ptr(a, &format!("{path}.first"), f) && self.ptr(a, &format!("{path}.last"), l); debug_assert!(ok, "{}.{path}", self.kind(a));
    }
}

#[cfg(test)]
mod tests {
    /// A struct or template that the writer names in its text and layout.bin does not hold would only show when such data comes by.
    #[test]
    fn every_name_the_writer_uses_exists() {
        let l = &*super::LAYOUT; let mut bad = vec![]; let mut n = 0;
        for src in [include_str!("save.rs"), include_str!("save_nodes.rs"), include_str!("save_anim.rs")] {
            for (call, templates) in [(".zero(\"", false), (".many(\"", false), (".size(\"", false), (".template(\"", true), (".start(id, \"", true), (".with_tree(id, \"", true)] {
                for p in src.split(call).skip(1) { let name = p.split('"').next().unwrap(); n += 1; if if templates { !l.has(name) } else { !l.by_name.contains_key(name) } { bad.push(name); } }
            }
        }
        assert!(n > 60, "only {n} names"); assert!(bad.is_empty(), "{bad:?}");
    }
}
