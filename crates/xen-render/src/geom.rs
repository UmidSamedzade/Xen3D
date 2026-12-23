//! Meshes and hair ready for tracing. Trees are kept between renders and bakes and found again by content, so relinking a
//! material or moving an object costs no rebuild.
use crate::bvh::{Aabb, Bvh, Segment};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::{collections::HashMap, sync::{Arc, Mutex, OnceLock}};
use xen_core::{AttrData, Domain, Mesh, Strands};

/// A mesh's shape: triangles in object space, their normals and tree.
pub struct Geom { pub tris: Vec<[Vec3; 3]>, /// Mesh corners of each triangle.
    pub corners: Vec<[u32; 3]>, pub face: Vec<u32>, /// Shading normals by mesh corner.
    pub normals: Vec<Vec3>, /// By triangle: shade with `normals` instead of flat.
    pub smooth: Vec<bool>, bvh: OnceLock<Bvh> }
pub struct Hair { pub segs: Vec<Segment>, /// Strand and segment number of each.
    pub place: Vec<(u32, u32)>, /// By point of all strands: across the strand, turning as little as possible along it (what the long axis of flat hair follows).
    pub across: Vec<Vec3>, pub bvh: Bvh, /// Round section, not ribbons.
    pub round: bool }

/// 128-bit content hash (two multiply-folded lanes).
#[derive(Clone, Copy)]
struct Hasher(u64, u64);
impl Hasher {
    fn new() -> Self { Self(0x9e3779b97f4a7c15, 0xe7037ed1a0b428db) }
    fn word(&mut self, x: u64) { let f = |a: u64, b: u64| { let m = a as u128 * b as u128; m as u64 ^ (m >> 64) as u64 }; self.0 = f(self.0 ^ x, 0xa0761d6478bd642f).wrapping_add(self.1.rotate_left(29)); self.1 = f(self.1 ^ x.rotate_left(32), 0x8ebc6af09c88c6e3).wrapping_add(x); }
    fn bytes(&mut self, b: &[u8]) {
        // Chunks are hashed in parallel, then joined in order.
        self.word(b.len() as u64);
        let one = |b: &[u8]| { let mut h = Self::new(); let (c, r) = b.as_chunks::<8>(); for x in c { h.word(u64::from_le_bytes(*x)); } let mut t = [0; 8]; t[..r.len()].copy_from_slice(r); h.word(u64::from_le_bytes(t)); h };
        if b.len() > 1 << 20 { for h in b.par_chunks(1 << 18).map(one).collect::<Vec<_>>() { self.word(h.0); self.word(h.1); } } else { let h = one(b); self.word(h.0); self.word(h.1); }
    }
}
type Key = (u64, u64);
struct Cache<T> { map: HashMap<Key, (Arc<T>, u64, usize)>, clock: u64 }
impl<T> Cache<T> {
    fn get(&mut self, k: &Key) -> Option<Arc<T>> { self.clock += 1; let c = self.clock; self.map.get_mut(k).map(|e| { e.1 = c; e.0.clone() }) }
    /// Keeps the most recently used, up to `limit` bytes.
    fn put(&mut self, k: Key, v: Arc<T>, bytes: usize, limit: usize) {
        self.clock += 1; self.map.insert(k, (v, self.clock, bytes));
        while self.map.values().map(|e| e.2).sum::<usize>() > limit && self.map.len() > 1 { let Some(old) = self.map.iter().min_by_key(|e| e.1.1).map(|e| *e.0) else { break }; self.map.remove(&old); }
    }
}
static GEOMS: Mutex<Option<Cache<Geom>>> = Mutex::new(None);
const LIMIT: usize = 3 << 30;
fn cached<T>(slot: &Mutex<Option<Cache<T>>>, k: Key, make: impl FnOnce() -> (T, usize)) -> Arc<T> {
    let lock = || slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(g) = lock().get_or_insert_with(|| Cache { map: HashMap::new(), clock: 0 }).get(&k) { return g; }
    let (v, bytes) = make(); let v = Arc::new(v); lock().get_or_insert_with(|| Cache { map: HashMap::new(), clock: 0 }).put(k, v.clone(), bytes, LIMIT); v
}
/// Frees every tree kept from earlier renders.
pub fn clear_cache() { *GEOMS.lock().unwrap_or_else(|e| e.into_inner()) = None; }

impl Geom {
    pub fn of(m: &Mesh) -> Arc<Self> {
        let mut h = Hasher::new(); h.bytes(bytemuck::cast_slice(&m.positions)); h.bytes(bytemuck::cast_slice(&m.corner_vert)); h.bytes(bytemuck::cast_slice(&m.face_offsets));
        for (n, d) in [("sharp_face", Domain::Face), ("sharp_edge", Domain::Edge)] { match m.bools(n, d) { Some(b) => h.bytes(bytemuck::cast_slice(&b.iter().map(|b| *b as u8).collect::<Vec<u8>>())), None => h.word(1) } }
        if m.bools("sharp_edge", Domain::Edge).is_some() { h.bytes(bytemuck::cast_slice(&m.corner_edge)); }
        match m.vec3s("custom_normal", Domain::Corner) { Some(v) => h.bytes(bytemuck::cast_slice(v)), None => h.word(2) }
        cached(&GEOMS, (h.0, h.1), || Self::build(m))
    }
    fn build(m: &Mesh) -> (Self, usize) {
        let lt = m.loop_tris(); let p = |c: u32| m.positions[m.corner_vert[c as usize] as usize];
        let tris: Vec<[Vec3; 3]> = lt.par_iter().map(|t| t.corners.map(p)).collect();
        let normals = m.corner_normals();
        let (sharp, custom) = (m.bools("sharp_face", Domain::Face), m.vec3s("custom_normal", Domain::Corner));
        let smooth: Vec<bool> = lt.par_iter().map(|t| { let f = t.face as usize; !sharp.is_some_and(|s| s[f]) || custom.is_some_and(|c| t.corners.iter().any(|&k| c[k as usize] != Vec3::ZERO)) }).collect();
        // The tree, built when first asked for, takes about 70 bytes a triangle.
        let bytes = tris.len() * (70 + 36 + 12 + 4 + 1) + normals.len() * 12;
        (Self { corners: lt.iter().map(|t| t.corners).collect(), face: lt.iter().map(|t| t.face).collect(), tris, normals, smooth, bvh: OnceLock::new() }, bytes)
    }
    /// The tree over the triangles, built at the first call.
    /// Never builds while holding the lock: the building thread may pick up another job that asks for this same tree, and would wait for
    /// itself. Two threads may then both build it; the first one done counts.
    #[inline] pub fn tree(&self) -> &Bvh { match self.bvh.get() { Some(b) => b, None => self.grow() } }
    #[cold] fn grow(&self) -> &Bvh { let b = Bvh::triangles(&self.tris); self.bvh.get_or_init(|| b) }
    /// Unit normal of the flat triangle.
    #[inline] pub fn flat(&self, t: usize) -> Vec3 { let [a, b, c] = self.tris[t]; (b - a).cross(c - a).normalize_or_zero() }
    /// Smooth normal, not normalised; None where the triangle is flat.
    #[inline] pub fn smooth_normal(&self, t: usize, u: f32, v: f32) -> Option<Vec3> { if !self.smooth[t] { return None; } let [a, b, c] = self.corners[t].map(|c| self.normals[c as usize]); let n = a * (1.0 - u - v) + b * u + c * v; (n != Vec3::ZERO).then_some(n) }
}
/// Normals across a line of points: level at its start, then turned only as much as the line bends.
fn least_twist(p: &[Vec3], out: &mut Vec<Vec3>) {
    let dir = |i: usize| -> Vec3 { let d = |a: usize, b: usize| (p[b] - p[a]).normalize_or_zero(); let q = match (i > 0, i + 1 < p.len()) { (true, true) => d(i - 1, i) + d(i, i + 1), (false, true) => d(i, i + 1), (true, false) => d(i - 1, i), _ => Vec3::Z }; q.normalize_or(Vec3::Z) };
    let mut t = dir(0); let mut n = if t.x.abs() + t.y.abs() < 1e-4 { Vec3::X } else { Vec3::new(t.y, -t.x, 0.0).normalize() };
    for i in 0..p.len() { let u = dir(i); n = glam::Quat::from_rotation_arc(t, u) * n; n = (n - u * u.dot(n)).normalize_or(n); t = u; out.push(n); }
}
impl Hair {
    pub fn of(s: &Strands, round: bool) -> Self {
        let (mut segs, mut place, mut across) = (vec![], vec![], Vec::with_capacity(s.points.len()));
        for (i, w) in s.offsets.windows(2).enumerate() {
            let (a, b) = (w[0] as usize, w[1] as usize); if b < a + 2 || b > s.points.len() { continue; } across.resize(a, Vec3::X); 
            let k = |j: usize| { let j = j.clamp(a, b - 1); s.points[j].extend(s.radii.get(j).copied().unwrap_or(0.0)) };
            for j in a..b - 1 { segs.push(Segment([k(j.saturating_sub(1).max(a)), k(j), k(j + 1), k(j + 2)])); place.push((i as u32, (j - a) as u32)); }
            // Along the smooth curve in twelve steps a segment, as Blender does; kept at the points.
            let first = segs.len() - (b - 1 - a); let mut fine: Vec<Vec3> = segs[first..].iter().flat_map(|g| (0..12).map(|t| crate::bvh::catmull(&g.0, t as f32 / 12.0).truncate())).collect(); fine.push(s.points[b - 1]); let mut n = vec![]; least_twist(&fine, &mut n); across.extend(n.into_iter().step_by(12));
        }
        let bvh = Bvh::curves(&segs, round); Self { segs, place, across, bvh, round }
    }
}

/// A named attribute as the shader reads it: value at a mesh corner or strand.
pub enum Source { Const(Vec4), /// Index into Mesh::attributes; the flag makes byte colours linear and numbers grey.
    Mesh(usize, Domain), /// UV maps: (u, v, 0, 1).
    Uv(usize), Point(Arc<Vec<Vec4>>), Corner(Arc<Vec<Vec4>>), Generated(Arc<Vec<Vec3>>, Vec3, Vec3), Hair, RootUv, /// Of a point cloud: centre and radius in world space, or its random number.
    Ball, BallRandom }
#[inline]
pub fn element(m: &Mesh, d: Domain, corner: u32, face: u32) -> usize { match d { Domain::Corner => corner as usize, Domain::Point => m.corner_vert[corner as usize] as usize, Domain::Face => face as usize, Domain::Edge => m.corner_edge[corner as usize] as usize } }
/// One stored value as (x, y, z, w).
pub fn value(a: &AttrData, i: usize) -> Vec4 {
    let n = |x: f32| Vec4::new(x, x, x, 1.0);
    match a {
        AttrData::Bool(v) => n(v[i] as u8 as f32), AttrData::Int(v) => n(v[i] as f32), AttrData::Float(v) => n(v[i]), AttrData::Float2(v) => Vec4::new(v[i].x, v[i].y, 0.0, 1.0), AttrData::Float3(v) => v[i].extend(1.0),
        AttrData::Color(v) | AttrData::Quat(v) => Vec4::from_array(v[i]), AttrData::ByteColor(v) => { let c = v[i].map(|x| x as f32 / 255.0); let l = xen_shade::color::srgb_to_linear; Vec4::new(l(c[0]), l(c[1]), l(c[2]), c[3]) }
        AttrData::Str(_) => Vec4::ZERO,
    }
}

/// Curvature a vertex, 0.5 where flat: the mean direction to the neighbours against the normal, blurred once (as Cycles).
pub fn pointiness(m: &Mesh) -> Vec<Vec4> {
    // Vertices in the same place count as one.
    let mut first: HashMap<[u32; 3], u32> = HashMap::with_capacity(m.positions.len()); let same: Vec<u32> = m.positions.iter().enumerate().map(|(i, p)| *first.entry(p.to_array().map(|x| (x + 0.0).to_bits())).or_insert(i as u32)).collect();
    let mut normal = vec![Vec3::ZERO; same.len()]; for (i, n) in m.vertex_normals().into_iter().enumerate() { normal[same[i] as usize] += n; }
    let mut edges: Vec<[u32; 2]> = m.edges.iter().map(|e| { let (a, b) = (same[e[0] as usize], same[e[1] as usize]); [a.min(b), a.max(b)] }).filter(|e| e[0] != e[1]).collect(); edges.sort_unstable(); edges.dedup();
    let mut acc = vec![(Vec3::ZERO, 0u32); same.len()];
    for &[a, b] in &edges { let d = (m.positions[b as usize] - m.positions[a as usize]).normalize_or_zero(); for (v, s) in [(a, 1.0), (b, -1.0)] { let x = &mut acc[v as usize]; x.0 += d * s; x.1 += 1; } }
    let raw: Vec<f32> = acc.iter().zip(&normal).map(|((d, c), n)| if *c > 0 { (n.normalize_or_zero().dot(*d / *c as f32)).clamp(-1.0, 1.0).acos() / std::f32::consts::PI } else { 0.0 }).collect();
    let mut out: Vec<(f32, u32)> = raw.iter().map(|r| (*r, 0)).collect(); for &[a, b] in &edges { for (x, y) in [(a, b), (b, a)] { let o = &mut out[x as usize]; o.0 += raw[y as usize]; o.1 += 1; } }
    same.iter().map(|&s| { let (v, n) = out[s as usize]; let x = v / (n + 1) as f32; Vec4::new(x, x, x, 1.0) }).collect()
}
/// A random number for each connected part, by vertex.
pub fn islands(m: &Mesh) -> Vec<Vec4> {
    let mut p: Vec<u32> = (0..m.positions.len() as u32).collect(); fn root(p: &mut [u32], mut i: u32) -> u32 { while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; } i }
    for e in &m.edges { let (a, b) = (root(&mut p, e[0]), root(&mut p, e[1])); if a != b { p[a.max(b) as usize] = a.min(b); } }
    let mut number = HashMap::new(); (0..p.len() as u32).map(|i| { let r = root(&mut p, i); let n = number.len() as u32; let k = *number.entry(r).or_insert(n); let x = crate::rng::hash(k) as f32 / u32::MAX as f32; Vec4::new(x, x, x, 1.0) }).collect()
}
/// Undeformed positions and the box that maps them to 0..1, as Blender's automatic texture space.
pub fn generated(m: &Mesh, original: Option<&Mesh>) -> Source {
    let p = original.filter(|o| o.positions.len() == m.positions.len()).unwrap_or(m); let mut b = Aabb::EMPTY; for q in &p.positions { b.grow(*q); }
    if b.is_empty() { return Source::Const(Vec4::W); }
    let half = (b.hi - b.lo) * 0.5; let half = Vec3::select(half.cmplt(Vec3::splat(1e-5)), Vec3::ONE, half); Source::Generated(Arc::new(p.positions.clone()), b.center() - half, 0.5 / half)
}
#[inline] pub fn blend<T: std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>>(a: T, b: T, c: T, u: f32, v: f32) -> T { a * (1.0 - u - v) + b * u + c * v }
pub fn uv_at(uvs: &[Vec2], c: &[u32; 3], u: f32, v: f32) -> Vec2 { blend(uvs[c[0] as usize], uvs[c[1] as usize], uvs[c[2] as usize], u, v) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strand_normals_are_blenders() {
        // From Blender 5.2.1: Curves.normals of a strand with these points.
        let p = [[0.5, 0.0, 0.1], [0.6192, 0.031, 0.32], [0.7252, 0.147, 0.48], [0.7744, 0.3741, 0.58], [0.6828, 0.703, 0.62], [0.3469, 1.0439, 0.6]].map(Vec3::from_array); let h = Hair::of(&Strands { offsets: vec![0, 6], points: p.to_vec(), radii: vec![0.01; 6], ..Default::default() }, false);
        let want = [[0.2068, -0.9784, 0.0], [0.3012, -0.9387, 0.1678], [0.5408, -0.6543, 0.5286], [0.6465, -0.1469, 0.7486], [0.5108, 0.3101, 0.8019], [0.3896, 0.4575, 0.7993]].map(Vec3::from_array); assert_eq!(h.across.len(), 6); for (a, b) in h.across.iter().zip(want) { assert!(a.distance(b) < 2e-3, "{a} {b}"); }
    }
    #[test]
    fn cache_goes_by_content() {
        let make = |z: f32| Mesh::from_polygons("q", vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, z), Vec3::Y], &[], [[0u32, 1, 2, 3]]).unwrap();
        let a = Geom::of(&make(0.0)); assert!(Arc::ptr_eq(&a, &Geom::of(&make(0.0)))); assert!(!Arc::ptr_eq(&a, &Geom::of(&make(0.1)))); assert_eq!(a.tris.len(), 2);
        let mut m = make(0.0); m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true])).unwrap(); let f = Geom::of(&m); assert!(!Arc::ptr_eq(&a, &f) && !f.smooth[0] && a.smooth[0]);
    }
    #[test]
    fn pointiness_tells_ridge_from_valley() {
        let roof = |h: f32| Mesh::from_polygons("r", vec![Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0), Vec3::new(-1.0, 1.0, 0.0), Vec3::new(0.0, 0.5, h)], &[], [[0u32, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]).unwrap();
        let at = |h| pointiness(&roof(h))[4].x; assert!((at(0.0) - 0.5).abs() < 1e-4); assert!(at(0.5) > 0.55 && at(-0.5) < 0.45);
    }
}
