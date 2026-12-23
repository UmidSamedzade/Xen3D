//! Large sparse symmetric systems whose unknowns lie in space, such as those of meshes.
use crate::heat::{Factor, dissect};
use xen_core::DVec3;

/// A positive definite matrix, taken apart once and then good for any number of right sides.
pub struct Spd { order: Vec<u32>, factor: Factor }
impl Spd {
    /// Row i holds the entries beside its diagonal: columns `col[start[i]..start[i + 1]]` with `val`, both halves of the matrix. None: not positive definite, or its factor would take more than about 3 GB.
    pub fn new(pos: &[DVec3], diag: &[f64], start: &[u32], col: &[u32], val: &[f64]) -> Option<Self> {
        let n = diag.len(); let mut order: Vec<u32> = (0..n as u32).collect(); dissect(&mut order, pos, start, col, &mut vec![0; n], &mut 0); let mut place = vec![0u32; n]; for (i, v) in order.iter().enumerate() { place[*v as usize] = i as u32; }
        let (mut begin, mut to, mut by) = (vec![0usize], Vec::with_capacity(col.len()), Vec::with_capacity(col.len())); for v in &order { let r = start[*v as usize] as usize..start[*v as usize + 1] as usize; to.extend(col[r.clone()].iter().map(|c| place[*c as usize])); by.extend_from_slice(&val[r]); begin.push(to.len()); }
        let d: Vec<f64> = order.iter().map(|v| diag[*v as usize]).collect(); let factor = Factor::new(&d, &|k| (begin[k]..begin[k + 1], 0), &to, &by, 250_000_000)?; Some(Self { order, factor })
    }
    /// The unknowns for four right sides at once.
    pub fn solve(&self, b: &[[f64; 4]]) -> Vec<[f64; 4]> { let mut x: Vec<[f64; 4]> = self.order.iter().map(|v| b[*v as usize]).collect(); self.factor.solve(&mut x); let mut o = vec![[0.0; 4]; x.len()]; for (v, x) in self.order.iter().zip(x) { o[*v as usize] = x; } o }
}
