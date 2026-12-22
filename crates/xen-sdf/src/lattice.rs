//! A sample lattice in blocks of 8^3. Sampled fields are sparse: blocks near the surface hold samples, the rest one value.
//! A dense grid is read in place, its blocks only classified by sign.
use crate::node::Field;
use rayon::prelude::*;
use xen_core::DVec3;

pub(crate) const B: usize = 8;
const BLOCK: usize = B * B * B;

#[derive(Clone, Copy)]
pub(crate) enum Slot {
    /// Samples differ in sign or lie near the surface (index into `data` for sampled lattices).
    Data(u32),
    /// Every sample has the sign of this value.
    Far(f32),
}

/// A caller's grid, seen with one layer of outside samples around it.
struct Dense<'a> { values: &'a [f32], dims: [usize; 3], iso: f32 }

pub(crate) struct Lattice<'a> {
    pub origin: DVec3,
    pub voxel: f64,
    /// Samples an axis.
    pub n: [usize; 3],
    /// Blocks an axis.
    pub nb: [usize; 3],
    pub slots: Vec<Slot>,
    data: Vec<Vec<f32>>,
    dense: Option<Dense<'a>>,
    /// The outermost samples are forced outside, so every surface closes.
    pub closed: bool,
}

/// Samples further than this many voxels from the surface may be replaced by a bound.
const MARGIN: f64 = 3.0;

impl<'a> Lattice<'a> {
    pub fn block_index(&self, b: [usize; 3]) -> usize { (b[2] * self.nb[1] + b[1]) * self.nb[0] + b[0] }
    pub fn block_coords(&self, i: usize) -> [usize; 3] { [i % self.nb[0], i / self.nb[0] % self.nb[1], i / (self.nb[0] * self.nb[1])] }
    pub fn position(&self, p: [usize; 3]) -> DVec3 { self.origin + DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) * self.voxel }

    /// The samples `[x0, x0 + out.len())` of the row (y, z), less the iso value.
    pub fn row(&self, x0: usize, y: usize, z: usize, out: &mut [f32]) {
        let outside = self.voxel as f32;
        let border = self.closed && (y == 0 || y + 1 == self.n[1] || z == 0 || z + 1 == self.n[2]);
        if border { out.fill(outside); return; }
        if let Some(d) = &self.dense {
            // Lattice sample p is grid sample p - 1; x == 0 and x == n - 1 are outside.
            let row = ((z - 1) * d.dims[1] + (y - 1)) * d.dims[0];
            let (a, b) = (x0.max(1), (x0 + out.len()).min(d.dims[0] + 1));
            out[..a - x0].fill(outside); out[b.max(a) - x0..].fill(outside);
            if b > a { for (o, v) in out[a - x0..b - x0].iter_mut().zip(&d.values[row + a - 1..row + b - 1]) { *o = v - d.iso; } }
            return;
        }
        let mut k = 0;
        while k < out.len() {
            let x = x0 + k; let run = (B - x % B).min(out.len() - k);
            match self.slots[self.block_index([x / B, y / B, z / B])] {
                Slot::Data(i) => { let at = (z % B * B + y % B) * B + x % B; out[k..k + run].copy_from_slice(&self.data[i as usize][at..at + run]); }
                Slot::Far(v) => out[k..k + run].fill(v),
            }
            k += run;
        }
        if self.closed { if x0 == 0 { out[0] = outside; } let last = self.n[0] - 1; if last >= x0 && last < x0 + out.len() { out[last - x0] = outside; } }
    }


    pub fn from_grid(values: &'a [f32], dims: [usize; 3], origin: DVec3, voxel: f64, iso: f32) -> Self {
        let n = dims.map(|d| d + 2); let nb = n.map(|x| x.div_ceil(B));
        let mut l = Lattice { origin: origin - DVec3::splat(voxel), voxel, n, nb, slots: vec![], data: vec![], dense: Some(Dense { values, dims, iso }), closed: true };
        l.slots = (0..nb[0] * nb[1] * nb[2]).into_par_iter().map(|i| {
            let b = l.block_coords(i);
            // Grid samples of the block; a block on the rim also holds outside samples.
            let lo: [usize; 3] = std::array::from_fn(|a| (b[a] * B).max(1) - 1);
            let hi: [usize; 3] = std::array::from_fn(|a| (b[a] * B + B - 1).min(dims[a]));
            let rim = (0..3).any(|a| b[a] == 0 || b[a] * B + B > dims[a]);
            let (mut neg, mut pos) = (false, rim);
            for z in lo[2]..hi[2] {
                for y in lo[1]..hi[1] {
                    let at = (z * dims[1] + y) * dims[0];
                    let (mut n, mut p) = (false, false);
                    for &v in &values[at + lo[0]..at + hi[0].max(lo[0])] { n |= v < iso; p |= v >= iso; }
                    neg |= n; pos |= p;
                }
                if neg && pos { return Slot::Data(0); }
            }
            Slot::Far(if neg { -1.0 } else { 1.0 })
        }).collect();
        l
    }

    /// Lower bound of the magnitude over a ball of radius `r` about `c`, or None if the surface may come within the margin.
    fn far(&self, f: &Field, c: DVec3, r: f64) -> Option<f32> {
        let v = f.eval(c); let reach = f.lipschitz() * r;
        (v.abs() > reach + MARGIN * self.voxel).then(|| (v - reach.copysign(v)) as f32)
    }

    fn sample_block(&self, f: &Field, b: [usize; 3]) -> Vec<f32> {
        let mut out = vec![0.0f32; BLOCK]; const S: usize = B / 2;
        for sub in 0..8 {
            let o = [sub & 1, sub >> 1 & 1, sub >> 2].map(|x| x * S);
            let lo: [usize; 3] = std::array::from_fn(|a| b[a] * B + o[a]);
            let h = (S - 1) as f64 * 0.5;
            let far = self.far(f, self.position(lo) + DVec3::splat(h * self.voxel), h * 3f64.sqrt() * self.voxel);
            for z in 0..S { for y in 0..S { for x in 0..S {
                out[((o[2] + z) * B + o[1] + y) * B + o[0] + x] = far.unwrap_or_else(|| f.eval(self.position([lo[0] + x, lo[1] + y, lo[2] + z])) as f32);
            } } }
        }
        out
    }

    /// Octree descent over block ranges: (block, None) needs sampling, (block, Some(v)) is far.
    fn visit(&self, f: &Field, lo: [usize; 3], size: usize) -> Vec<(usize, Option<f32>)> {
        if (0..3).any(|a| lo[a] >= self.nb[a]) { return vec![]; }
        let hi: [usize; 3] = std::array::from_fn(|a| (lo[a] + size).min(self.nb[a]));
        let p0 = self.position(lo.map(|x| x * B)); let p1 = self.position(hi.map(|x| x * B));
        if let Some(v) = self.far(f, (p0 + p1) * 0.5, (p1 - p0).length() * 0.5) {
            let mut o = Vec::new();
            for z in lo[2]..hi[2] { for y in lo[1]..hi[1] { for x in lo[0]..hi[0] { o.push((self.block_index([x, y, z]), Some(v))); } } }
            return o;
        }
        if size == 1 { return vec![(self.block_index(lo), None)]; }
        let h = size / 2;
        (0..8usize).into_par_iter().flat_map_iter(|i| self.visit(f, [lo[0] + (i & 1) * h, lo[1] + (i >> 1 & 1) * h, lo[2] + (i >> 2) * h], h)).collect()
    }

    fn fill(&mut self, f: &Field, todo: &[usize]) {
        let new: Vec<Vec<f32>> = todo.par_iter().map(|&i| self.sample_block(f, self.block_coords(i))).collect();
        for (&i, d) in todo.iter().zip(new) { self.slots[i] = Slot::Data(self.data.len() as u32); self.data.push(d); }
    }

    pub fn sample(f: &Field, origin: DVec3, voxel: f64, n: [usize; 3], closed: bool) -> Self {
        let nb = n.map(|x| x.div_ceil(B));
        let mut l = Lattice { origin, voxel, n, nb, slots: vec![Slot::Far(voxel as f32); nb[0] * nb[1] * nb[2]], data: vec![], dense: None, closed };
        let mut todo = Vec::new();
        for (i, far) in l.visit(f, [0; 3], nb.iter().copied().max().unwrap_or(1).next_power_of_two()) { match far { Some(v) => l.slots[i] = Slot::Far(v), None => todo.push(i) } }
        todo.sort_unstable();
        l.fill(f, &todo);
        // A winding-number sign can change away from the surface (across a hole): sample far blocks that disagree with a neighbour.
        let mut frontier: Vec<usize> = (0..l.slots.len()).collect();
        while !frontier.is_empty() {
            let mut more: Vec<usize> = frontier.par_iter().flat_map_iter(|&i| l.disagreeing(i)).collect();
            more.sort_unstable(); more.dedup();
            l.fill(f, &more);
            frontier = more;
        }
        l
    }

    /// Far blocks across a face from block `i` (or `i` itself) whose sign differs from the samples on the shared face.
    fn disagreeing(&self, i: usize) -> Vec<usize> {
        let b = self.block_coords(i); let mut out = Vec::new();
        for a in 0..3 {
            for up in [false, true] {
                if if up { b[a] + 1 >= self.nb[a] } else { b[a] == 0 } { continue; }
                let mut nb = b; if up { nb[a] += 1 } else { nb[a] -= 1 }
                let j = self.block_index(nb);
                match (self.slots[i], self.slots[j]) {
                    (Slot::Far(u), Slot::Far(v)) => if (u < 0.0) != (v < 0.0) { out.extend([i, j]) },
                    (Slot::Data(d), Slot::Far(v)) => {
                        let layer = if up { B - 1 } else { 0 }; let step = [1, B, B * B];
                        let (p, q) = (step[(a + 1) % 3], step[(a + 2) % 3]);
                        if (0..B * B).any(|k| (self.data[d as usize][layer * step[a] + k % B * p + k / B * q] < 0.0) != (v < 0.0)) { out.push(j) }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}
