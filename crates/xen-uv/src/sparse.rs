//! Sparse symmetric positive definite solver: supernodal multifrontal LDL^T (elimination tree after T. Davis,
//! "Direct Methods for Sparse Linear Systems") with a geometric nested dissection ordering. The pattern is analysed
//! once and refactored for new values; independent subtrees and large fronts run in parallel.
use rayon::prelude::*;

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
        *stamp += 1;
        let t = *stamp;
        for &i in &nodes[..mid] { mark[i as usize] = t; }
        // Either side's border separates the halves: take the shorter one.
        let touches = |i: u32, other: u32, mark: &[u32]| adj[start[i as usize] as usize..start[i as usize + 1] as usize].iter().any(|&j| mark[j as usize] == other);
        let low: Vec<bool> = nodes[..mid].iter().map(|&i| touches(i, s, mark)).collect();
        let high: Vec<bool> = nodes[mid..].iter().map(|&i| touches(i, t, mark)).collect();
        let from_low = low.iter().filter(|&&b| b).count() <= high.iter().filter(|&&b| b).count();
        let (mut left, mut right, mut sep) = (Vec::with_capacity(mid), Vec::with_capacity(nodes.len() - mid), Vec::new());
        for (k, &i) in nodes.iter().enumerate() {
            let cut = if k < mid { from_low && low[k] } else { !from_low && high[k - mid] };
            if cut { sep.push(i); } else if k < mid { left.push(i); } else { right.push(i); }
        }
        rec(&mut left, pos, start, adj, mark, stamp, out);
        rec(&mut right, pos, start, adj, mark, stamp, out);
        out.extend_from_slice(&sep);
    }
    rec(&mut nodes, pos, &start, &adj, &mut mark, &mut stamp, &mut out);
    out
}

const NONE: u32 = u32::MAX;

/// Columns `first..first + width`, their rows below, and how to assemble their dense front.
struct Node {
    first: usize,
    width: usize,
    rows: Vec<u32>,
    /// (entry of the assembled matrix, position in the front)
    entries: Vec<(u32, u32)>,
    /// (child, where its rows sit in this front)
    children: Vec<(u32, Vec<u32>)>,
}
#[derive(Default)]
struct Factor { panel: Vec<f64>, d: Vec<f64> }

pub(crate) struct Ldl {
    n: usize,
    /// new index of each unknown
    iperm: Vec<u32>,
    /// Which assembled entry each given (row, column) pair adds to.
    slot: Vec<u32>,
    entries: usize,
    /// Assembled entry of each diagonal (NONE: absent).
    diagonal: Vec<u32>,
    nodes: Vec<Node>,
    /// Nodes by height above the leaves: each level only needs the ones before.
    levels: Vec<Vec<u32>>,
    factors: Vec<Factor>,
}

/// Elimination tree of the pattern given as (column, row) pairs with column <= row, both sorted by row.
fn tree(n: usize, upper: &[u32], start: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut parent = vec![NONE; n];
    let mut count = vec![0u32; n];
    let mut flag = vec![NONE; n];
    for k in 0..n {
        flag[k] = k as u32;
        for &r in &upper[start[k] as usize..start[k + 1] as usize] {
            let mut i = r as usize;
            while i < k && flag[i] != k as u32 {
                if parent[i] == NONE { parent[i] = k as u32; }
                count[i] += 1;
                flag[i] = k as u32;
                i = parent[i] as usize;
            }
        }
    }
    (parent, count)
}

/// Unique (max, min) pairs sorted: per row `k`, the columns below it; and which of them each pair is.
fn assemble(n: usize, pairs: &[(u32, u32)], iperm: &[u32]) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    // Bucket by row, then order each short bucket by column.
    let key: Vec<(u32, u32)> = pairs.iter().map(|&(i, j)| { let (a, b) = (iperm[i as usize], iperm[j as usize]); (a.max(b), a.min(b)) }).collect();
    let mut bucket = vec![0u32; n + 1];
    for k in &key { bucket[k.0 as usize + 1] += 1; }
    for i in 0..n { bucket[i + 1] += bucket[i]; }
    let mut fill = bucket.clone();
    let mut items = vec![(0u32, 0u32); pairs.len()];
    for (p, k) in key.iter().enumerate() { let at = &mut fill[k.0 as usize]; items[*at as usize] = (k.1, p as u32); *at += 1; }
    let mut start = vec![0u32; n + 1];
    let mut upper = Vec::with_capacity(pairs.len() / 2);
    let mut slot = vec![0u32; pairs.len()];
    for row in 0..n {
        let list = &mut items[bucket[row] as usize..bucket[row + 1] as usize];
        list.sort_unstable();
        let mut last = NONE;
        for &(col, p) in list.iter() {
            if col != last { upper.push(col); last = col; }
            slot[p as usize] = upper.len() as u32 - 1;
        }
        start[row + 1] = upper.len() as u32;
    }
    (start, upper, slot)
}

impl Ldl {
    /// `pairs`: the (i, j) entries the values will be given for; each unordered pair counts once, repeats add.
    /// `perm[k]` is the unknown eliminated k-th.
    pub fn analyze(n: usize, pairs: &[(u32, u32)], perm: &[u32]) -> Ldl {
        let mut iperm = vec![0u32; n];
        for (k, &p) in perm.iter().enumerate() { iperm[p as usize] = k as u32; }
        let (start, upper, _) = assemble(n, pairs, &iperm);
        let (parent, _) = tree(n, &upper, &start);
        // Postorder the tree so that supernodes are runs of columns; this does not change the fill.
        let mut head = vec![NONE; n];
        let mut next = vec![NONE; n];
        for i in (0..n).rev() { let p = parent[i]; if p != NONE { next[i] = head[p as usize]; head[p as usize] = i as u32; } }
        let mut post = vec![0u32; n];
        let mut at = 0u32;
        let mut stack = vec![];
        for root in (0..n).filter(|&i| parent[i] == NONE) {
            stack.push(root as u32);
            while let Some(&v) = stack.last() {
                let c = head[v as usize];
                if c != NONE { head[v as usize] = next[c as usize]; stack.push(c); } else { stack.pop(); post[v as usize] = at; at += 1; }
            }
        }
        for x in &mut iperm { *x = post[*x as usize]; }
        let (start, upper, slot) = assemble(n, pairs, &iperm);
        let (parent, count) = tree(n, &upper, &start);
        // Lower triangle by column.
        let mut col = vec![0u32; n + 1];
        for &i in &upper { col[i as usize + 1] += 1; }
        for i in 0..n { col[i + 1] += col[i]; }
        let mut fill = col.clone();
        let mut lower = vec![(0u32, 0u32); upper.len()];
        let mut diagonal = vec![NONE; n];
        for k in 0..n {
            for e in start[k]..start[k + 1] {
                let j = upper[e as usize] as usize;
                lower[fill[j] as usize] = (k as u32, e);
                fill[j] += 1;
                if j == k { diagonal[k] = e; }
            }
        }
        // Supernodes: a column joins the one before when their structures nest (or the node is still small).
        let mut nodes: Vec<Node> = vec![];
        let mut node_of = vec![0u32; n];
        let mut j = 0;
        while j < n {
            let first = j;
            while j + 1 < n && parent[j] == j as u32 + 1 && j + 1 - first < 256 && (count[j + 1] + 1 == count[j] || j + 1 - first < 12) { j += 1; }
            j += 1;
            for c in first..j { node_of[c] = nodes.len() as u32; }
            nodes.push(Node { first, width: j - first, rows: vec![], entries: vec![], children: vec![] });
        }
        let mut kids: Vec<Vec<u32>> = vec![vec![]; nodes.len()];
        for (s, node) in nodes.iter().enumerate() {
            let p = parent[node.first + node.width - 1];
            if p != NONE { kids[node_of[p as usize] as usize].push(s as u32); }
        }
        let mut seen = vec![NONE; n];
        let mut local = vec![0u32; n];
        let mut height = vec![0u32; nodes.len()];
        for s in 0..nodes.len() {
            let (first, width) = (nodes[s].first, nodes[s].width);
            let end = first + width;
            let mut rows = vec![];
            for c in first..end {
                for &(r, _) in &lower[col[c] as usize..col[c + 1] as usize] {
                    if r as usize >= end && seen[r as usize] != s as u32 { seen[r as usize] = s as u32; rows.push(r); }
                }
            }
            for &k in &kids[s] {
                height[s] = height[s].max(height[k as usize] + 1);
                for &r in &nodes[k as usize].rows {
                    if r as usize >= end && seen[r as usize] != s as u32 { seen[r as usize] = s as u32; rows.push(r); }
                }
            }
            rows.sort_unstable();
            for c in first..end { local[c] = (c - first) as u32; }
            for (i, &r) in rows.iter().enumerate() { local[r as usize] = (width + i) as u32; }
            let m = width + rows.len();
            let entries = (first..end).flat_map(|c| lower[col[c] as usize..col[c + 1] as usize].iter().map(move |&(r, e)| (c, r, e))).map(|(c, r, e)| (e, ((c - first) * m) as u32 + local[r as usize])).collect();
            let children = kids[s].iter().map(|&k| (k, nodes[k as usize].rows.iter().map(|&r| local[r as usize]).collect())).collect();
            (nodes[s].rows, nodes[s].entries, nodes[s].children) = (rows, entries, children);
        }
        let mut levels = vec![vec![]; height.iter().map(|&h| h as usize + 1).max().unwrap_or(0)];
        for (s, &h) in height.iter().enumerate() { levels[h as usize].push(s as u32); }
        Ldl { n, iperm, slot, entries: upper.len(), diagonal, nodes, levels, factors: vec![] }
    }

    #[cfg(test)]
    pub fn fill(&self) -> usize { self.nodes.iter().map(|n| n.width * (n.width + n.rows.len())).sum() }

    /// Numeric factorisation of the values matching `pairs`. A pivot that vanishes (a redundant unknown) is frozen.
    pub fn factor(&mut self, values: &[f64]) {
        let mut ax = vec![0.0; self.entries];
        for (k, &v) in values.iter().enumerate() { ax[self.slot[k] as usize] += v; }
        let floor: Vec<f64> = self.diagonal.iter().map(|&e| if e == NONE { 1e-300 } else { (ax[e as usize].abs() * 1e-13).max(1e-300) }).collect();
        let mut factors: Vec<Factor> = (0..self.nodes.len()).map(|_| Factor::default()).collect();
        let mut updates: Vec<Vec<f64>> = vec![vec![]; self.nodes.len()];
        for level in &self.levels {
            let one = |&s: &u32| -> (Factor, Vec<f64>) {
                let node = &self.nodes[s as usize];
                let (w, r) = (node.width, node.rows.len());
                let m = w + r;
                let mut front = vec![0.0; m * m];
                for &(e, at) in &node.entries { front[at as usize] += ax[e as usize]; }
                for (child, at) in &node.children {
                    let u = &updates[*child as usize];
                    let k = at.len();
                    for j in 0..k {
                        let column = &mut front[at[j] as usize * m..][..m];
                        for i in j..k { column[at[i] as usize] += u[j * k + i]; }
                    }
                }
                let mut d = vec![0.0; w];
                partial(&mut front, m, w, &mut d, &floor[node.first..]);
                let mut update = vec![0.0; r * r];
                for j in 0..r { update[j * r + j..(j + 1) * r].copy_from_slice(&front[(w + j) * m + w + j..(w + j + 1) * m]); }
                front.truncate(m * w);
                front.shrink_to_fit();
                (Factor { panel: front, d }, update)
            };
            // Threads only when a level holds enough arithmetic to repay waking them.
            let work: f64 = level.iter().map(|&s| { let n = &self.nodes[s as usize]; let m = (n.width + n.rows.len()) as f64; m * m * n.width as f64 }).sum();
            let done: Vec<(Factor, Vec<f64>)> = if level.len() > 1 && work > 8e6 { level.par_iter().map(one).collect() } else { level.iter().map(one).collect() };
            for (&s, (f, u)) in level.iter().zip(done) {
                for (c, _) in &self.nodes[s as usize].children { updates[*c as usize] = vec![]; }
                factors[s as usize] = f;
                updates[s as usize] = u;
            }
        }
        self.factors = factors;
    }

    pub fn solve(&self, b: &mut [f64]) {
        let mut x = vec![0.0; self.n];
        for (i, &v) in b.iter().enumerate() { x[self.iperm[i] as usize] = v; }
        for (node, f) in self.nodes.iter().zip(&self.factors) {
            let (first, w) = (node.first, node.width);
            let m = w + node.rows.len();
            for k in 0..w {
                let v = x[first + k];
                let column = &f.panel[k * m..(k + 1) * m];
                for i in k + 1..w { x[first + i] -= column[i] * v; }
                for (&r, l) in node.rows.iter().zip(&column[w..]) { x[r as usize] -= l * v; }
            }
        }
        for (node, f) in self.nodes.iter().zip(&self.factors) { for (k, d) in f.d.iter().enumerate() { x[node.first + k] /= d; } }
        for (node, f) in self.nodes.iter().zip(&self.factors).rev() {
            let (first, w) = (node.first, node.width);
            let m = w + node.rows.len();
            for k in (0..w).rev() {
                let column = &f.panel[k * m..(k + 1) * m];
                let mut v = x[first + k];
                for i in k + 1..w { v -= column[i] * x[first + i]; }
                for (&r, l) in node.rows.iter().zip(&column[w..]) { v -= l * x[r as usize]; }
                x[first + k] = v;
            }
        }
        for (i, v) in b.iter_mut().enumerate() { *v = x[self.iperm[i] as usize]; }
    }
}

const BLOCK: usize = 32;

/// `c[i] -= sum_k a_k[i] * x_k` for four columns at once.
#[inline(always)]
fn sub4(c: &mut [f64], a: [&[f64]; 4], x: [f64; 4]) {
    let n = c.len();
    let [a0, a1, a2, a3] = a.map(|a| &a[..n]);
    for i in 0..n { c[i] -= a0[i] * x[0] + a1[i] * x[1] + a2[i] * x[2] + a3[i] * x[3]; }
}

/// Applies the factored columns `k0..k1` (in `left`) to column `j` (= `column`), rows j.. .
#[inline(always)]
fn update_column(left: &[f64], m: usize, k0: usize, k1: usize, d: &[f64], j: usize, column: &mut [f64]) {
    let c = &mut column[j..m];
    let col = |k: usize| &left[k * m + j..(k + 1) * m];
    let mut k = k0;
    while k + 4 <= k1 {
        let x = [0, 1, 2, 3].map(|i| d[k + i] * left[(k + i) * m + j]);
        sub4(c, [col(k), col(k + 1), col(k + 2), col(k + 3)], x);
        k += 4;
    }
    for k in k..k1 {
        let x = d[k] * left[k * m + j];
        for (c, a) in c.iter_mut().zip(col(k)) { *c -= a * x; }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn update_column_avx2(left: &[f64], m: usize, k0: usize, k1: usize, d: &[f64], j: usize, column: &mut [f64]) { update_column(left, m, k0, k1, d, j, column) }

/// LDL^T of the first `w` columns of the m x m column major front, updating the rest (lower triangle only).
fn partial(front: &mut [f64], m: usize, w: usize, d: &mut [f64], floor: &[f64]) {
    #[cfg(target_arch = "x86_64")]
    let avx2 = std::arch::is_x86_feature_detected!("avx2");
    let apply = |left: &[f64], k0: usize, k1: usize, d: &[f64], j: usize, column: &mut [f64]| {
        #[cfg(target_arch = "x86_64")]
        // SAFETY: only called after the processor reported AVX2.
        if avx2 { return unsafe { update_column_avx2(left, m, k0, k1, d, j, column) }; }
        update_column(left, m, k0, k1, d, j, column)
    };
    let mut k0 = 0;
    while k0 < w {
        let k1 = (k0 + BLOCK).min(w);
        for k in k0..k1 {
            let (done, rest) = front.split_at_mut(k * m);
            let column = &mut rest[..m];
            apply(done, k0, k, d, k, column);
            let pivot = if column[k] > floor[k] { column[k] } else { 1e300 };
            d[k] = pivot;
            for v in &mut column[k + 1..] { *v /= pivot; }
        }
        let (left, right) = front.split_at_mut(k1 * m);
        let left = &*left;
        let rest = m - k1;
        if rest * rest * (k1 - k0) > 4_000_000 {
            right.par_chunks_mut(m).enumerate().with_min_len(4).for_each(|(i, column)| apply(left, k0, k1, d, k1 + i, column));
        } else {
            for (i, column) in right.chunks_mut(m).enumerate() { apply(left, k0, k1, d, k1 + i, column); }
        }
        k0 = k1;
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
        assert!(l.fill() < 60 * n * n, "fill {}", l.fill());
    }
}
