//! Points sorted into cubes, to find neighbours within one cube's width.
use rayon::prelude::*;
use xen_core::glam::Vec3;
pub struct Near { cell: f32, mask: usize, start: Vec<u32>, items: Vec<(u32, Vec3)> }
impl Near {
    fn slot(&self, c: [i32; 3]) -> usize { hash(c) & self.mask }
    fn of(&self, p: Vec3) -> [i32; 3] { let q = (p / self.cell).floor(); [q.x as i32, q.y as i32, q.z as i32] }
    pub fn new(p: &[Vec3], live: impl Fn(usize) -> bool + Sync, cell: f32) -> Self {
        let mut s = Self { cell: cell.max(1e-6), mask: (p.len().max(16) * 2).next_power_of_two() - 1, start: vec![], items: vec![] };
        let mut k: Vec<(u32, u32)> = p.par_iter().enumerate().filter(|x| live(x.0) && x.1.is_finite()).map(|(i, p)| (s.slot(s.of(*p)) as u32, i as u32)).collect(); k.par_sort_unstable(); s.start = vec![0; s.mask + 2]; for x in &k { s.start[x.0 as usize + 1] += 1; } for i in 1..s.start.len() { s.start[i] += s.start[i - 1]; } s.items = k.into_par_iter().map(|x| (x.1, p[x.1 as usize])).collect(); s
    }
    /// All points closer than `far` (at most the cube's width), with their distance squared.
    pub fn each(&self, p: Vec3, far: f32, mut f: impl FnMut(usize, Vec3, f32)) {
        let r2 = far * far; let lo = self.of(p - far); let hi = self.of(p + far); let mut seen = [usize::MAX; 27]; let mut n = 0;
        for x in lo[0]..=hi[0].min(lo[0] + 2) { for y in lo[1]..=hi[1].min(lo[1] + 2) { for z in lo[2]..=hi[2].min(lo[2] + 2) { let s = self.slot([x, y, z]); if seen[..n].contains(&s) { continue; } if n < 27 { seen[n] = s; n += 1; } for (i, q) in &self.items[self.start[s] as usize..self.start[s + 1] as usize] { let d = q.distance_squared(p); if d < r2 { f(*i as usize, *q, d); } } } } }
    }
}
fn hash(c: [i32; 3]) -> usize { (c[0].wrapping_mul(73_856_093) ^ c[1].wrapping_mul(19_349_663) ^ c[2].wrapping_mul(83_492_791)) as u32 as usize }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_what_a_full_search_finds() {
        let p: Vec<Vec3> = (0..3000).map(|i| crate::noise::unit3(1, i, 0) * 4.0 - 2.0).collect(); let g = Near::new(&p, |i| i % 7 != 0, 0.4);
        for i in (0..3000).step_by(50) { let mut a = vec![]; g.each(p[i], 0.35, |j, _, _| a.push(j)); a.sort_unstable(); let b: Vec<usize> = (0..3000).filter(|j| j % 7 != 0 && p[*j].distance_squared(p[i]) < 0.35 * 0.35).collect(); assert_eq!(a, b); assert!(!b.is_empty()); }
    }
}
