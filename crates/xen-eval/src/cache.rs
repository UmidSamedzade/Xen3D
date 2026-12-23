//! Finished meshes by content, so that an edit elsewhere costs nothing here.
use std::{collections::{hash_map::DefaultHasher, HashMap}, fmt::{self, Debug, Write}, hash::Hasher, sync::{Arc, Mutex, MutexGuard, Weak}};
use xen_core::*;

/// Names everything a mesh was made from.
pub type Key = (u64, u64);
/// Hashes a text form of values, twice with different starts: 128 bits.
pub struct Hash(DefaultHasher, DefaultHasher);
impl Write for Hash { fn write_str(&mut self, s: &str) -> fmt::Result { self.0.write(s.as_bytes()); self.1.write(s.as_bytes()); Ok(()) } }
impl Hash {
    pub fn new(what: &str) -> Self { let mut h = Self(DefaultHasher::new(), DefaultHasher::new()); h.1.write_u8(77); h.add(&what); h }
    pub fn add(&mut self, v: &dyn Debug) -> &mut Self { let _ = write!(self, "{v:?};"); self }
    pub fn key(&mut self, k: Key) -> &mut Self { for v in [k.0, k.1] { self.0.write_u64(v); self.1.write_u64(v); } self }
    pub fn mat(&mut self, m: &Mat4) -> &mut Self { for v in m.to_cols_array() { self.0.write_u32(v.to_bits()); self.1.write_u32(v.to_bits()); } self }
    fn word(&mut self, v: u64) { self.0.write_u64(v); self.1.write_u64(v); }
    /// Settings, without writing the plain ones out as text.
    pub fn props(&mut self, p: &std::collections::BTreeMap<String, PropValue>) -> &mut Self {
        for (k, v) in p {
            self.word(k.len() as u64); let _ = self.write_str(k);
            match v { PropValue::Bool(b) => self.word(2 + *b as u64), PropValue::Int(i) => { self.word(4); self.word(*i as u64); } PropValue::Float(f) => { self.word(5); self.word(f.to_bits()); } PropValue::Str(s) => { self.word(6); self.word(s.len() as u64); let _ = self.write_str(s); } PropValue::None => self.word(7), PropValue::Floats(v) => { self.word(10); self.word(v.len() as u64); for x in v { self.word(x.to_bits()); } } v => { self.word(8); self.add(v); } }
        } self.word(9); self
    }
    /// Point by point, since hair has very many.
    pub fn curve(&mut self, c: &Curve) -> &mut Self {
        for s in &c.splines { self.key((s.points.len() as u64, s.cyclic as u64)).add(&s.kind); for p in &s.points { let [x, y, z] = p.co.to_array().map(|v| v.to_bits() as u64); self.key((x | y << 32, z | (p.radius.to_bits() as u64) << 32)); } }
        for (k, v) in &c.props.values { self.add(k); if let PropValue::Floats(v) = v { for v in v { self.0.write_u64(v.to_bits()); self.1.write_u64(v.to_bits()); } } else { self.add(v); } } self
    }
    pub fn end(&self) -> Key { (self.0.finish(), self.1.finish()) }
}

/// Remarks about a result, with the place in the group of modifiers they are about.
pub type Notes = Arc<Vec<(usize, String)>>;
struct Entry { mesh: Arc<Mesh>, notes: Notes, bytes: usize, used: u64 }
#[derive(Default)]
struct Store { made: HashMap<Key, Entry>, bytes: usize, clock: u64, known: HashMap<usize, (Weak<Mesh>, u64)>, purge: usize }
static STORE: Mutex<Option<Store>> = Mutex::new(None);
/// Meshes kept for later evaluations, in bytes.
const LIMIT: usize = 1 << 30;
fn store() -> MutexGuard<'static, Option<Store>> { let mut s = STORE.lock().unwrap_or_else(|e| e.into_inner()); if s.is_none() { *s = Some(Store::default()); } s }

/// A name for a stored mesh. The weak pointer held here makes it sound: while it lives the address is not reused, and
/// `Arc::make_mut` moves a mesh that is about to change to a new address.
pub fn name(m: &Arc<Mesh>) -> Key {
    let mut g = store(); let s = g.as_mut().unwrap_or_else(|| unreachable!()); s.clock += 1; let at = Arc::as_ptr(m) as usize;
    if let Some((w, n)) = s.known.get(&at) { if w.strong_count() > 0 { return (*n, 0); } }
    if s.known.len() >= s.purge.max(1024) { s.known.retain(|_, v| v.0.strong_count() > 0); s.purge = s.known.len() * 2; }
    let n = s.clock; s.known.insert(at, (Arc::downgrade(m), n)); (n, 0)
}
pub fn get(k: Key) -> Option<(Arc<Mesh>, Notes)> { let mut g = store(); let s = g.as_mut()?; s.clock += 1; let c = s.clock; s.made.get_mut(&k).map(|e| { e.used = c; (e.mesh.clone(), e.notes.clone()) }) }
pub fn put(k: Key, mesh: &Arc<Mesh>, notes: &Notes) {
    let bytes = size(mesh); if bytes > LIMIT / 2 { return; } let mut g = store(); let Some(s) = g.as_mut() else { return }; s.clock += 1; let used = s.clock;
    s.bytes += bytes; if let Some(old) = s.made.insert(k, Entry { mesh: mesh.clone(), notes: notes.clone(), bytes, used }) { s.bytes -= old.bytes; }
    if s.bytes > LIMIT {
        // Down to three quarters, oldest first, so this does not run at every insertion.
        let mut all: Vec<(u64, Key)> = s.made.iter().map(|(k, e)| (e.used, *k)).collect(); all.sort_unstable();
        for (_, k) in all { if s.bytes <= LIMIT / 4 * 3 { break; } if let Some(e) = s.made.remove(&k) { s.bytes -= e.bytes; } }
    }
}
/// Finished strands, the latest few objects' worth.
static STRANDS: Mutex<Vec<(Key, Arc<Strands>)>> = Mutex::new(vec![]);
pub fn strands(k: Key) -> Option<Arc<Strands>> { let mut s = STRANDS.lock().unwrap_or_else(|e| e.into_inner()); let i = s.iter().position(|e| e.0 == k)?; let e = s.remove(i); let r = e.1.clone(); s.push(e); Some(r) }
pub fn put_strands(k: Key, v: &Arc<Strands>) { let mut s = STRANDS.lock().unwrap_or_else(|e| e.into_inner()); s.push((k, v.clone())); if s.len() > 64 { s.remove(0); } }
/// Forgets everything finished.
pub fn clear() { *store() = None; crate::kept::clear(); crate::geo::clear(); crate::volumes::clear(); STRANDS.lock().unwrap_or_else(|e| e.into_inner()).clear(); }
fn size(m: &Mesh) -> usize {
    let attr = |a: &Attribute| match &a.data { AttrData::Bool(v) => v.len(), AttrData::Int(v) => v.len() * 4, AttrData::Float(v) => v.len() * 4, AttrData::Float2(v) => v.len() * 8, AttrData::Float3(v) => v.len() * 12, _ => m.corners_len().max(m.verts_len()) * 16 };
    400 + m.positions.len() * 12 + m.edges.len() * 8 + m.face_offsets.len() * 4 + m.corner_vert.len() * 8 + m.attributes.values().map(attr).sum::<usize>() + m.weights.len() * 48 + m.shape_keys.as_ref().map_or(0, |k| k.keys.iter().map(|k| k.positions.len() * 12).sum())
}
