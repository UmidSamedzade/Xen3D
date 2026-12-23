//! Frames of a simulation: in memory while they fit, on disk beyond that or where asked. One simple file a frame: names, lengths, and the packed numbers.
use std::{collections::BTreeMap, io, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering}, Arc}};
use xen_core::{glam::Vec3, Result, XenError};

#[derive(Clone, Debug, PartialEq)]
pub enum Array { F32(Vec<f32>), U32(Vec<u32>) }
/// Everything one frame holds, as named arrays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap { pub arrays: BTreeMap<String, Array> }
impl Snap {
    pub fn with(mut self, k: &str, v: Vec<f32>) -> Self { self.arrays.insert(k.into(), Array::F32(v)); self }
    pub fn with_u32(mut self, k: &str, v: Vec<u32>) -> Self { self.arrays.insert(k.into(), Array::U32(v)); self }
    pub fn with_vec3(self, k: &str, v: &[Vec3]) -> Self { self.with(k, bytemuck::cast_slice(v).to_vec()) }
    pub fn f32s(&self, k: &str) -> &[f32] { match self.arrays.get(k) { Some(Array::F32(v)) => v, _ => &[] } }
    pub fn u32s(&self, k: &str) -> &[u32] { match self.arrays.get(k) { Some(Array::U32(v)) => v, _ => &[] } }
    pub fn vec3s(&self, k: &str) -> &[Vec3] { bytemuck::try_cast_slice(self.f32s(k)).unwrap_or(&[]) }
    pub fn bytes(&self) -> usize { self.arrays.values().map(|a| match a { Array::F32(v) => v.len() * 4, Array::U32(v) => v.len() * 4 }).sum() }
    pub fn write(&self, path: &Path) -> Result<()> {
        let mut head = String::new(); let mut body: Vec<u8> = Vec::with_capacity(self.bytes()); for (k, a) in &self.arrays { let (t, n, b): (char, usize, &[u8]) = match a { Array::F32(v) => ('f', v.len(), bytemuck::cast_slice(v)), Array::U32(v) => ('u', v.len(), bytemuck::cast_slice(v)) }; head += &format!("{t} {n} {k}\n"); body.extend_from_slice(b); }
        let mut out = b"XENSIM1\n".to_vec(); out.extend((head.len() as u32).to_le_bytes()); out.extend(head.as_bytes()); out.extend(zstd::encode_all(&body[..], 1)?); if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
        // Whole or not at all: another process may be reading.
        let part = path.with_extension("part"); std::fs::write(&part, out)?; std::fs::rename(&part, path)?; Ok(())
    }
    pub fn read(path: &Path) -> Result<Self> {
        let bad = |w: &str| XenError::invalid(format!("simulation cache '{}': {w}; free and bake it again", path.display())); let b = std::fs::read(path)?; let rest = b.strip_prefix(b"XENSIM1\n").ok_or_else(|| bad("not a cache file"))?; let (n, rest) = rest.split_first_chunk::<4>().ok_or_else(|| bad("cut short"))?; let n = u32::from_le_bytes(*n) as usize; if rest.len() < n { return Err(bad("cut short")); }
        let head = std::str::from_utf8(&rest[..n]).map_err(|_| bad("damaged"))?; let body = zstd::decode_all(&rest[n..]).map_err(|_| bad("damaged"))?; let (mut at, mut s) = (0usize, Self::default());
        for l in head.lines() { let mut w = l.splitn(3, ' '); let (Some(t), Some(n), Some(k)) = (w.next(), w.next().and_then(|n| n.parse::<usize>().ok()), w.next()) else { return Err(bad("damaged")) }; let end = n.checked_mul(4).and_then(|n| at.checked_add(n)).filter(|e| *e <= body.len()).ok_or_else(|| bad("cut short"))?; let p = &body[at..end]; at = end; s.arrays.insert(k.into(), if t == "u" { Array::U32(p.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()) } else { Array::F32(p.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()) }); } Ok(s)
    }
}

#[derive(Clone, Debug)]
enum Held { Memory(Arc<Snap>), Disk(PathBuf) }
/// What all caches of the process hold in memory, and how much they may.
static USED: AtomicUsize = AtomicUsize::new(0);
const LIMIT: usize = 1 << 30;
#[derive(Debug, Default)]
pub struct Frames { map: BTreeMap<i32, Held>, /// Files are called "<name>_<frame>.xensim" in this folder.
    pub folder: Option<PathBuf>, pub name: String, /// Every frame goes to the folder at once.
    pub keep: bool, /// The folder is a temporary one of this process.
    pub scratch: bool }
impl Drop for Frames { fn drop(&mut self) { self.clear(); } }
impl Frames {
    pub fn new(name: &str, folder: Option<PathBuf>, keep: bool, scratch: bool) -> Self { Self { map: BTreeMap::new(), folder, name: name.into(), keep, scratch } }
    fn path(&self, f: i32) -> Option<PathBuf> { Some(self.folder.as_ref()?.join(format!("{}_{f:06}.xensim", self.name))) }
    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }
    pub fn has(&self, f: i32) -> bool { self.map.contains_key(&f) }
    pub fn first(&self) -> Option<i32> { self.map.keys().next().copied() }
    pub fn last(&self) -> Option<i32> { self.map.keys().next_back().copied() }
    pub fn bytes(&self) -> usize { self.map.values().map(|h| match h { Held::Memory(s) => s.bytes(), Held::Disk(_) => 0 }).sum() }
    pub fn on_disk(&self) -> bool { self.map.values().any(|h| matches!(h, Held::Disk(_))) }
    pub fn get(&self, f: i32) -> Result<Option<Arc<Snap>>> { Ok(match self.map.get(&f) { Some(Held::Memory(s)) => Some(s.clone()), Some(Held::Disk(p)) => Some(Arc::new(Snap::read(p)?)), None => None }) }
    /// The frame, or the nearest one before it.
    pub fn before(&self, f: i32) -> Option<i32> { self.map.range(..=f).next_back().map(|x| *x.0) }
    pub fn put(&mut self, f: i32, s: Snap) -> Result<()> {
        let n = s.bytes(); self.remove(f); if (self.keep || USED.load(Ordering::Relaxed) + n > LIMIT) && let Some(p) = self.path(f) { s.write(&p)?; self.map.insert(f, Held::Disk(p)); return Ok(()); }
        USED.fetch_add(n, Ordering::Relaxed); self.map.insert(f, Held::Memory(Arc::new(s))); Ok(())
    }
    fn remove(&mut self, f: i32) { match self.map.remove(&f) { Some(Held::Memory(s)) => { USED.fetch_sub(s.bytes(), Ordering::Relaxed); } Some(Held::Disk(p)) if self.scratch || self.keep => { let _ = std::fs::remove_file(p); } _ => {} } }
    /// Forgets the frames from here on, with the files that this process may delete.
    pub fn cut(&mut self, from: i32) { for f in self.map.range(from..).map(|x| *x.0).collect::<Vec<_>>() { self.remove(f); } }
    pub fn clear(&mut self) { if !self.scratch && self.keep { for h in self.map.values() { if let Held::Memory(s) = h { USED.fetch_sub(s.bytes(), Ordering::Relaxed); } } self.map.clear(); } else { self.cut(i32::MIN); } }
    /// Deletes everything, also what was written beside the document.
    pub fn free(&mut self) { self.keep = true; self.cut(i32::MIN); self.keep = false; }
    /// Writes what is in memory to a folder and goes on from there.
    pub fn save(&mut self, folder: &Path) -> io::Result<()> {
        let all: Vec<i32> = self.map.keys().copied().collect(); let was = (self.scratch, self.folder.replace(folder.to_path_buf())); std::fs::create_dir_all(folder)?;
        for f in all { let Some(p) = self.path(f) else { continue }; match self.map.get(&f) { Some(Held::Memory(s)) => { s.write(&p).map_err(io::Error::other)?; USED.fetch_sub(s.bytes(), Ordering::Relaxed); } Some(Held::Disk(q)) if *q != p => { std::fs::copy(q, &p)?; if was.0 { let _ = std::fs::remove_file(q); } } _ => {} } self.map.insert(f, Held::Disk(p)); }
        self.scratch = false; self.keep = true; Ok(())
    }
    /// Finds the frames that lie in the folder already.
    pub fn find(&mut self) { let Some(d) = &self.folder else { return }; let pre = format!("{}_", self.name); if let Ok(r) = std::fs::read_dir(d) { for e in r.flatten() { let n = e.file_name(); let Some(f) = n.to_str().and_then(|n| n.strip_prefix(&pre)?.strip_suffix(".xensim")?.parse::<i32>().ok()) else { continue }; self.map.entry(f).or_insert(Held::Disk(e.path())); } } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_come_back_from_disk_as_they_were() {
        let d = std::env::temp_dir().join(format!("xensim_test_{}", std::process::id())); let s = |i: i32| Snap::default().with_vec3("p", &[Vec3::splat(i as f32), Vec3::X]).with_u32("n", vec![i as u32; 5]);
        let mut f = Frames::new("a_b", None, false, false); for i in 1..6 { f.put(i, s(i)).unwrap(); } assert!(!f.on_disk() && f.bytes() == 5 * 44); f.save(&d).unwrap(); assert_eq!(f.bytes(), 0); assert_eq!(*f.get(3).unwrap().unwrap(), s(3)); f.put(6, s(6)).unwrap(); drop(f);
        let mut g = Frames::new("a_b", Some(d.clone()), true, false); g.find(); assert_eq!((g.first(), g.last(), g.before(99), g.before(0)), (Some(1), Some(6), Some(6), None)); assert_eq!(g.get(6).unwrap().unwrap().vec3s("p")[0], Vec3::splat(6.0)); g.cut(4); assert_eq!(g.len(), 3); g.free(); assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::write(d.join("a_b_000001.xensim"), b"XENSIM1\n\xff\xff\xff\xffzz").unwrap(); g.find(); assert!(g.get(1).is_err()); let _ = std::fs::remove_dir_all(d);
    }
}
