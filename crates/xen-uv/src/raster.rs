//! Conservative rasterisation into row spans, and the occupancy bitmap the packer searches.
//! A shape's cells cover every point of it, so shapes with disjoint cells cannot overlap, and shapes kept `m` cells
//! apart (see `dilate`) are at least `m` cell widths apart.

/// Cells of a shape: row `y0 + i` holds the half open x ranges `data[start[i]..start[i + 1]]`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spans { pub y0: i32, pub start: Vec<u32>, pub data: Vec<(i32, i32)> }

impl Spans {
    pub fn rows(&self) -> usize { self.start.len().saturating_sub(1) }
    pub fn row(&self, i: usize) -> &[(i32, i32)] { &self.data[self.start[i] as usize..self.start[i + 1] as usize] }
    pub fn cells(&self) -> u64 { self.data.iter().map(|s| (s.1 - s.0) as u64).sum() }
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf29ce484222325u64 ^ self.y0 as u64;
        for &v in &self.start { h = (h ^ v as u64).wrapping_mul(0x100000001b3); }
        for &(a, b) in &self.data { h = (h ^ (a as u32 as u64 | (b as u64) << 32)).wrapping_mul(0x100000001b3); }
        h
    }
}

fn from_rows(y0: i32, rows: &mut [Vec<(i32, i32)>]) -> Spans {
    let mut s = Spans { y0, start: Vec::with_capacity(rows.len() + 1), data: Vec::new() };
    s.start.push(0);
    for r in rows {
        r.sort_unstable();
        let first = s.data.len();
        for &(a, b) in r.iter() {
            let open = s.data.len() > first;
            match s.data.last_mut() {
                Some(l) if open && a <= l.1 => l.1 = l.1.max(b),
                _ => s.data.push((a, b)),
            }
        }
        s.start.push(s.data.len() as u32);
    }
    s
}

/// Slivers thinner than this many cells do not claim a cell.
const SLIVER: f64 = 1e-4;

fn cell_range(lo: f64, hi: f64) -> (i32, i32) {
    let a = (lo + SLIVER).floor() as i32;
    let b = (hi - SLIVER).floor() as i32;
    (a, b.max(a) + 1)
}

fn row_range(points: impl Iterator<Item = [f64; 2]>) -> (i32, i32) {
    let (lo, hi) = points.fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    if lo > hi { (0, 0) } else { cell_range(lo, hi) }
}

/// The y range a row stands for, for something occupying rows a..b. Its first and last rows take everything beyond
/// them, so a sliver thinner than the tolerance is not lost.
fn band(y: i32, a: i32, b: i32) -> (f64, f64) {
    (if y == a { f64::MIN } else { y as f64 + SLIVER }, if y == b - 1 { f64::MAX } else { y as f64 + 1.0 - SLIVER })
}

/// Extends (lo, hi) with the x extent of segment a-b inside the band y0 <= y <= y1.
fn clip_x(a: [f64; 2], b: [f64; 2], y0: f64, y1: f64, lo: &mut f64, hi: &mut f64) {
    let dy = b[1] - a[1];
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    if dy.abs() < 1e-12 {
        if a[1] < y0 || a[1] > y1 { return; }
    } else {
        let (u, v) = ((y0.max(-1e300) - a[1]) / dy, (y1.min(1e300) - a[1]) / dy);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
        if t0 > t1 { return; }
    }
    for t in [t0, t1] { let x = a[0] + (b[0] - a[0]) * t; *lo = lo.min(x); *hi = hi.max(x); }
}

/// Union of triangles, any orientation.
pub(crate) fn triangles(tris: &[[[f64; 2]; 3]]) -> Spans {
    let (r0, r1) = row_range(tris.iter().flatten().copied());
    let mut rows = vec![Vec::new(); (r1 - r0).max(0) as usize];
    for t in tris {
        let (a, b) = row_range(t.iter().copied());
        for y in a.max(r0)..b.min(r1) {
            let (y0, y1) = band(y, a, b);
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for i in 0..3 { clip_x(t[i], t[(i + 1) % 3], y0, y1, &mut lo, &mut hi); }
            if lo <= hi { rows[(y - r0) as usize].push(cell_range(lo, hi)); }
        }
    }
    from_rows(r0, &mut rows)
}

/// The region bounded by directed edges, non-zero winding.
pub(crate) fn outline(edges: &[[[f64; 2]; 2]]) -> Spans {
    let (r0, r1) = row_range(edges.iter().flatten().copied());
    let n = (r1 - r0).max(0) as usize;
    let mut rows = vec![Vec::new(); n];
    let mut cross: Vec<Vec<(f64, i32)>> = vec![Vec::new(); n];
    for e in edges {
        let [a, b] = *e;
        let (ra, rb) = row_range(e.iter().copied());
        for y in ra.max(r0)..rb.min(r1) {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            let (y0, y1) = band(y, ra, rb);
            clip_x(a, b, y0, y1, &mut lo, &mut hi);
            if lo <= hi { rows[(y - r0) as usize].push(cell_range(lo, hi)); }
            let yc = y as f64 + 0.5;
            if (a[1] <= yc) != (b[1] <= yc) {
                cross[(y - r0) as usize].push((a[0] + (b[0] - a[0]) * (yc - a[1]) / (b[1] - a[1]), if b[1] > a[1] { 1 } else { -1 }));
            }
        }
    }
    for (row, c) in rows.iter_mut().zip(&mut cross) {
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut w, mut from) = (0, 0.0);
        for &(x, d) in c.iter() {
            if w == 0 { from = x; }
            w += d;
            if w == 0 { row.push(cell_range(from, x)); }
        }
    }
    from_rows(r0, &mut rows)
}

/// Every cell closer than `m` cell widths to the shape: a cell outside the result is at least `m` away.
pub(crate) fn dilate(s: &Spans, m: f64) -> Spans {
    if m <= 1e-9 { return s.clone(); }
    // For a row offset d the gap between rows is max(|d| - 1, 0); the same in x.
    let mut reach: Vec<i32> = Vec::new();
    for d in 0i32.. {
        let gy = (d - 1).max(0) as f64;
        if gy >= m - 1e-9 { break; }
        let gx = (m * m - gy * gy).sqrt();
        reach.push(((gx - 1e-9).ceil() as i32 - 1).max(0) + 1);
    }
    let k = reach.len() as i32 - 1;
    let mut rows = vec![Vec::new(); s.rows() + 2 * k as usize];
    for i in 0..s.rows() {
        for &(a, b) in s.row(i) {
            for d in -k..=k {
                let e = reach[d.unsigned_abs() as usize];
                rows[(i as i32 + k + d) as usize].push((a - e, b + e));
            }
        }
    }
    from_rows(s.y0 - k, &mut rows)
}

/// An item prepared for searching: its runs, widest first, as (row, start, end).
pub(crate) struct Probe { runs: Vec<(u32, i32, i32)> }

impl Probe {
    pub fn new(s: &Spans) -> Self {
        let mut runs = Vec::with_capacity(s.data.len());
        for i in 0..s.rows() {
            let y = (s.y0 + i as i32).max(0) as u32;
            for &(a, b) in s.row(i) { runs.push((y, a, b)); }
        }
        runs.sort_by_key(|r| std::cmp::Reverse(r.2 - r.1));
        Probe { runs }
    }
}

/// Occupancy, kept as "free run" bitmaps: bit x of level k is set when the 2^k cells from x on are all free, so a
/// run of any length is tested for all positions of a row at once, 64 to a word.
pub(crate) struct Grid { pub w: usize, pub h: usize, words: usize, levels: usize, free: Vec<u64>, longest: Vec<u32>, pub free_cells: u64 }

impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        let words = w.div_ceil(64);
        let levels = (usize::BITS - w.leading_zeros()) as usize;
        let mut g = Grid { w, h, words, levels, free: vec![0; words * levels * h], longest: vec![w as u32; h], free_cells: (w * h) as u64 };
        // Every row starts the same.
        let mut row = vec![0u64; words * levels];
        for x in 0..w { row[x / 64] |= 1 << (x % 64); }
        derive(&mut row, words, levels);
        for y in 0..h { g.free[y * words * levels..(y + 1) * words * levels].copy_from_slice(&row); }
        g
    }

    /// Marks the shape placed at (x, y), clipped to the grid.
    pub fn insert(&mut self, s: &Spans, x: i32, y: i32) {
        let stride = self.words * self.levels;
        for i in 0..s.rows() {
            let yy = y + s.y0 + i as i32;
            if yy < 0 || yy >= self.h as i32 { continue; }
            let yy = yy as usize;
            let row = &mut self.free[yy * stride..(yy + 1) * stride];
            let mut changed = 0u64;
            for &(a, b) in s.row(i) {
                let (a, b) = ((a + x).max(0) as usize, ((b + x).max(0) as usize).min(self.w));
                if a >= b { continue; }
                for k in a / 64..=(b - 1) / 64 {
                    let mut m = !0u64;
                    if k == a / 64 { m &= !0u64 << (a % 64); }
                    if k == (b - 1) / 64 && b % 64 != 0 { m &= (1u64 << (b % 64)) - 1; }
                    let new = m & row[k];
                    changed += new.count_ones() as u64;
                    row[k] &= !m;
                }
            }
            if changed > 0 {
                self.free_cells -= changed;
                derive(row, self.words, self.levels);
                // The longest free run is below twice the highest level with a bit set.
                let top = (0..self.levels).rev().find(|&l| row[l * self.words..(l + 1) * self.words].iter().any(|&v| v != 0));
                self.longest[yy] = top.map_or(0, |l| (2u32 << l) - 1);
            }
        }
    }

    /// First position in row-then-column order, starting at `from`, within the inclusive limits where the item fits.
    pub fn first_fit(&self, p: &Probe, from: (i32, i32), x_range: (i32, i32), y_max: i32) -> Option<(i32, i32)> {
        let (mut x, mut y) = from;
        let stride = self.words * self.levels;
        let mut can = [0u64; 64];
        while y <= y_max {
            let first = x.max(x_range.0) as usize;
            x = x_range.0;
            let last = x_range.1 as usize;
            if first <= last && p.runs.iter().all(|&(r, a, b)| self.longest[(y + r as i32) as usize] >= (b - a) as u32) {
                let (lo, hi) = (first / 64, last / 64);
                for (i, c) in can[lo..=hi].iter_mut().enumerate() {
                    *c = !0;
                    if i == 0 { *c &= !0u64 << (first % 64); }
                    if lo + i == hi && last % 64 != 63 { *c &= (1u64 << (last % 64 + 1)) - 1; }
                }
                let mut alive = true;
                for &(r, a, b) in &p.runs {
                    let n = (b - a) as u32;
                    let level = (31 - n.leading_zeros()) as usize;
                    let base = (y + r as i32) as usize * stride + level * self.words;
                    let row = &self.free[base..base + self.words];
                    // Two overlapping powers of two cover the run.
                    let (s1, s2) = (a as usize, a as usize + n as usize - (1usize << level));
                    let mut any = 0u64;
                    for i in lo..=hi {
                        if can[i] == 0 { continue; }
                        can[i] &= shifted(row, i, s1) & shifted(row, i, s2);
                        any |= can[i];
                    }
                    if any == 0 { alive = false; break; }
                }
                if alive {
                    if let Some(i) = (lo..=hi).find(|&i| can[i] != 0) { return Some(((i * 64) as i32 + can[i].trailing_zeros() as i32, y)); }
                }
            }
            y += 1;
        }
        None
    }

}

/// Word `i` of the row shifted down by `by` bits.
#[inline]
fn shifted(row: &[u64], i: usize, by: usize) -> u64 {
    let (w, b) = (i + by / 64, by % 64);
    let lo = row.get(w).copied().unwrap_or(0) >> b;
    if b == 0 { lo } else { lo | row.get(w + 1).copied().unwrap_or(0) << (64 - b) }
}

/// Levels 1.. of a row from level 0.
fn derive(row: &mut [u64], words: usize, levels: usize) {
    for l in 1..levels {
        let (below, here) = row.split_at_mut(l * words);
        let below = &below[(l - 1) * words..];
        let half = 1usize << (l - 1);
        for i in 0..words { here[i] = below[i] & shifted(below, i, half); }
    }
}
