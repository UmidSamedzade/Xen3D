//! Sparse symmetric positive definite solver: up-looking LDL^T (after T. Davis, "Direct Methods for Sparse Linear
//! Systems") with a geometric nested dissection ordering. The pattern is analysed once and refactored for new values.

/// Ordering of graph nodes: recursive coordinate bisection with vertex separators last.
pub(crate) fn dissect(pos: &[[f64; 3]], edges: &[(u32, u32)]) -> Vec<u32> {
    let n = pos.len();
    let mut start = vec![0u32; n + 1];
    for &(a, b) in edges { start[a as usize + 1] += 1; start[b as usize + 1] += 1; }
    for i in 0..n { start[i + 1] += start[i]; }
    let mut fill = start.clone();
    let mut adj = vec![0u32; edges.len() * 2];
    for &(a, b) in edges { adj[fill[a as usize] as usize] = b; fill[a as usize] += 1; adj[fill[b as usize] as usize] = a; fill[b as usize] += 1; }
    let mut out = Vec::with_capacity(n);
    let mut mark = vec![0u32; n];
    let mut stamp = 0;
    let mut nodes: Vec<u32> = (0..n as u32).collect();
    fn rec(nodes: &mut [u32], pos: &[[f64; 3]], start: &[u32], adj: &[u32], mark: &mut [u32], stamp: &mut u32, out: &mut Vec<u32>) {
        if nodes.len() <= 48 { out.extend_from_slice(nodes); return; }
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for &i in nodes.iter() { for k in 0..3 { lo[k] = lo[k].min(pos[i as usize][k]); hi[k] = hi[k].max(pos[i as usize][k]); } }
        let axis = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
        let mid = nodes.len() / 2;
        // Ties go to the other axes, so flat regions split along a line instead of at random.
        let key = |a: u32, k: usize| pos[a as usize][(axis + k) % 3];
        nodes.select_nth_unstable_by(mid, |&a, &b| key(a, 0).total_cmp(&key(b, 0)).then(key(a, 1).total_cmp(&key(b, 1))).then(key(a, 2).total_cmp(&key(b, 2))).then(a.cmp(&b)));
        *stamp += 1;
        let s = *stamp;
        for &i in &nodes[mid..] { mark[i as usize] = s; }
        let (mut left, mut sep) = (Vec::with_capacity(mid), Vec::new());
        for &i in &nodes[..mid] {
            if adj[start[i as usize] as usize..start[i as usize + 1] as usize].iter().any(|&j| mark[j as usize] == s) { sep.push(i); } else { left.push(i); }
        }
        rec(&mut left, pos, start, adj, mark, stamp, out);
        rec(&mut nodes[mid..], pos, start, adj, mark, stamp, out);
        out.extend_from_slice(&sep);
    }
    rec(&mut nodes, pos, &start, &adj, &mut mark, &mut stamp, &mut out);
    out
}

const NONE: u32 = u32::MAX;

pub(crate) struct Ldl {
    n: usize,
    /// new index of each unknown
    iperm: Vec<u32>,
    /// Upper triangle of the permuted matrix by column.
    ap: Vec<u32>,
    ai: Vec<u32>,
    /// Where each given (row, column) pair lands in `ai`.
    slot: Vec<u32>,
    parent: Vec<u32>,
    lp: Vec<usize>,
    li: Vec<u32>,
    lx: Vec<f64>,
    d: Vec<f64>,
}

impl Ldl {
    /// `pairs`: the (i, j) entries the values will be given for; each unordered pair counts once, repeats add.
    /// `perm[k]` is the unknown eliminated k-th.
    pub fn analyze(n: usize, pairs: &[(u32, u32)], perm: &[u32]) -> Ldl {
        let mut iperm = vec![0u32; n];
        for (k, &p) in perm.iter().enumerate() { iperm[p as usize] = k as u32; }
        let key: Vec<(u32, u32)> = pairs.iter().map(|&(i, j)| { let (a, b) = (iperm[i as usize], iperm[j as usize]); (a.max(b), a.min(b)) }).collect();
        let mut order: Vec<u32> = (0..pairs.len() as u32).collect();
        order.sort_unstable_by_key(|&k| key[k as usize]);
        let mut ap = vec![0u32; n + 1];
        let mut ai = Vec::new();
        let mut slot = vec![0u32; pairs.len()];
        let mut last = (NONE, NONE);
        for &k in &order {
            let e = key[k as usize];
            if e != last { ai.push(e.1); ap[e.0 as usize + 1] += 1; last = e; }
            slot[k as usize] = ai.len() as u32 - 1;
        }
        for i in 0..n { ap[i + 1] += ap[i]; }
        let mut parent = vec![NONE; n];
        let mut count = vec![0usize; n];
        let mut flag = vec![NONE; n];
        for k in 0..n {
            flag[k] = k as u32;
            for &r in &ai[ap[k] as usize..ap[k + 1] as usize] {
                let mut i = r as usize;
                while i < k && flag[i] != k as u32 {
                    if parent[i] == NONE { parent[i] = k as u32; }
                    count[i] += 1;
                    flag[i] = k as u32;
                    i = parent[i] as usize;
                }
            }
        }
        let mut lp = vec![0usize; n + 1];
        for i in 0..n { lp[i + 1] = lp[i] + count[i]; }
        let nnz = lp[n];
        Ldl { n, iperm, ap, ai, slot, parent, lp, li: vec![0; nnz], lx: vec![0.0; nnz], d: vec![0.0; n] }
    }

    #[cfg(test)]
    pub fn fill(&self) -> usize { self.li.len() }

    /// Numeric factorisation of the values matching `pairs`. A pivot that vanishes (a redundant unknown) is frozen.
    pub fn factor(&mut self, values: &[f64]) {
        let n = self.n;
        let mut ax = vec![0.0; self.ai.len()];
        for (k, &v) in values.iter().enumerate() { ax[self.slot[k] as usize] += v; }
        let mut y = vec![0.0f64; n];
        let mut lnz = vec![0usize; n];
        let mut flag = vec![NONE; n];
        let mut pattern = vec![0u32; n];
        for k in 0..n {
            let mut top = n;
            flag[k] = k as u32;
            let mut diag = 0.0f64;
            for p in self.ap[k] as usize..self.ap[k + 1] as usize {
                let mut i = self.ai[p] as usize;
                y[i] += ax[p];
                if i == k { diag = ax[p].abs(); }
                let mut len = 0;
                while flag[i] != k as u32 { pattern[len] = i as u32; len += 1; flag[i] = k as u32; i = self.parent[i] as usize; }
                while len > 0 { len -= 1; top -= 1; pattern[top] = pattern[len]; }
            }
            let mut d = y[k];
            y[k] = 0.0;
            for &i in &pattern[top..n] {
                let i = i as usize;
                let yi = y[i];
                y[i] = 0.0;
                let (a, b) = (self.lp[i], self.lp[i] + lnz[i]);
                for (r, x) in self.li[a..b].iter().zip(&self.lx[a..b]) { y[*r as usize] -= x * yi; }
                let l = yi / self.d[i];
                d -= l * yi;
                self.li[b] = k as u32;
                self.lx[b] = l;
                lnz[i] += 1;
            }
            self.d[k] = if d > diag * 1e-13 && d > 1e-300 { d } else { 1e300 };
        }
    }

    pub fn solve(&self, b: &mut [f64]) {
        let n = self.n;
        let mut x = vec![0.0; n];
        for (i, &v) in b.iter().enumerate() { x[self.iperm[i] as usize] = v; }
        for j in 0..n { let v = x[j]; if v != 0.0 { for p in self.lp[j]..self.lp[j + 1] { x[self.li[p] as usize] -= self.lx[p] * v; } } }
        for (v, d) in x.iter_mut().zip(&self.d) { *v /= d; }
        for j in (0..n).rev() { let mut v = x[j]; for p in self.lp[j]..self.lp[j + 1] { v -= self.lx[p] * x[self.li[p] as usize]; } x[j] = v; }
        for (i, v) in b.iter_mut().enumerate() { *v = x[self.iperm[i] as usize]; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_a_grid_laplacian() {
        let n = 40usize;
        let at = |x: usize, y: usize| (y * n + x) as u32;
        let pos: Vec<[f64; 3]> = (0..n * n).map(|i| [(i % n) as f64, (i / n) as f64, 0.0]).collect();
        let mut edges = vec![];
        for y in 0..n { for x in 0..n {
            if x + 1 < n { edges.push((at(x, y), at(x + 1, y))); }
            if y + 1 < n { edges.push((at(x, y), at(x, y + 1))); }
        } }
        let perm = dissect(&pos, &edges);
        let mut sorted = perm.clone();
        sorted.sort_unstable();
        assert!(sorted.iter().enumerate().all(|(i, &v)| i as u32 == v));
        let mut pairs: Vec<(u32, u32)> = (0..(n * n) as u32).map(|i| (i, i)).collect();
        let mut values = vec![4.01; n * n];
        for &(a, b) in &edges { pairs.push((a, b)); values.push(-1.0); }
        let mut l = Ldl::analyze(n * n, &pairs, &perm);
        l.factor(&values);
        let x: Vec<f64> = (0..n * n).map(|i| (i as f64 * 0.37).sin()).collect();
        let mut b: Vec<f64> = x.iter().map(|v| 4.01 * v).collect();
        for &(p, q) in &edges { b[p as usize] -= x[q as usize]; b[q as usize] -= x[p as usize]; }
        l.solve(&mut b);
        for (a, c) in b.iter().zip(&x) { assert!((a - c).abs() < 1e-9, "{a} {c}"); }
        assert!(l.fill() < 40 * n * n, "fill {}", l.fill());
    }
}
