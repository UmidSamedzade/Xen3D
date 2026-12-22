//! A small multiplicative hasher: keys here are trusted integers and hashing is on the hot path.
use std::hash::{BuildHasherDefault, Hasher};
#[derive(Default, Clone, Copy)]
pub struct Fx(u64);
impl Hasher for Fx {
    fn write(&mut self, b: &[u8]) { for c in b.chunks(8) { let mut x = [0; 8]; x[..c.len()].copy_from_slice(c); self.write_u64(u64::from_le_bytes(x)); } }
    fn write_u32(&mut self, x: u32) { self.write_u64(x as u64); }
    fn write_i64(&mut self, x: i64) { self.write_u64(x as u64); }
    fn write_usize(&mut self, x: usize) { self.write_u64(x as u64); }
    fn write_u64(&mut self, x: u64) { let m = (self.0.rotate_left(23) ^ x) as u128 * 0x9E37_79B9_7F4A_7C15_u128; self.0 = m as u64 ^ (m >> 64) as u64; }
    fn finish(&self) -> u64 { self.0 }
}
pub type Map<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<Fx>>;
pub type Set<K> = std::collections::HashSet<K, BuildHasherDefault<Fx>>;
pub fn pair(a: u32, b: u32) -> (u32, u32) { if a < b { (a, b) } else { (b, a) } }

pub struct Uf(pub Vec<u32>);
impl Uf {
    pub fn new(n: usize) -> Uf { Uf((0..n as u32).collect()) }
    pub fn root(&mut self, mut i: u32) -> u32 { while self.0[i as usize] != i { let g = self.0[self.0[i as usize] as usize]; self.0[i as usize] = g; i = g; } i }
    pub fn join(&mut self, a: u32, b: u32) { let (a, b) = (self.root(a), self.root(b)); if a != b { self.0[a.max(b) as usize] = a.min(b); } }
}
