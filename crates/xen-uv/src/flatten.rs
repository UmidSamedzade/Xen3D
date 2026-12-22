//! Flattening one chart (a triangle mesh with disk-like topology after seams): LSCM (Levy et al. 2002), ABF++
//! (Sheffer et al. 2005) with least squares reconstruction, Tutte embedding, and SLIM (Rabinovich et al. 2017) on the
//! symmetric Dirichlet energy with a flip preventing line search (Smith and Schaefer 2015).
use crate::sparse::{dissect, Ldl};
use std::collections::HashMap;
use std::f64::consts::PI;
use xen_core::{DVec2, DVec3};

/// Local triangle mesh of a chart. Triangles are counter clockwise seen from outside.
#[derive(Default, Clone)]
pub(crate) struct Patch {
    pub pos: Vec<DVec3>,
    pub tris: Vec<[u32; 3]>,
    /// Area factor of each triangle (importance weights); empty: all 1. Triangles past the end count 1.
    pub weight: Vec<f64>,
}

fn edges_of(tris: &[[u32; 3]]) -> Vec<(u32, u32)> {
    let mut e: Vec<(u32, u32)> = tris.iter().flat_map(|t| (0..3).map(move |k| { let (a, b) = (t[k], t[(k + 1) % 3]); (a.min(b), a.max(b)) })).collect();
    e.sort_unstable();
    e.dedup();
    e
}

impl Patch {
    /// Boundary loops, longest (by 3D length) first.
    pub fn loops(&self) -> Vec<Vec<u32>> {
        let mut half: HashMap<(u32, u32), i32> = HashMap::with_capacity(self.tris.len() * 3);
        for t in &self.tris { for k in 0..3 { *half.entry((t[k], t[(k + 1) % 3])).or_default() += 1; } }
        let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut open: Vec<(u32, u32)> = half.keys().filter(|&&(a, b)| !half.contains_key(&(b, a))).copied().collect();
        open.sort_unstable();
        for &(a, b) in &open { next.entry(a).or_default().push(b); }
        let mut loops = vec![];
        for &(a, _) in &open {
            let mut l = vec![a];
            let mut v = a;
            while let Some(w) = next.get_mut(&v).and_then(|n| n.pop()) {
                if w == a { break; }
                l.push(w);
                v = w;
                if l.len() > open.len() { break; }
            }
            if l.len() >= 2 { loops.push(l); }
        }
        let len = |l: &Vec<u32>| (0..l.len()).map(|i| self.pos[l[i] as usize].distance(self.pos[l[(i + 1) % l.len()] as usize])).sum::<f64>();
        loops.sort_by(|a, b| len(b).total_cmp(&len(a)).then(a[0].cmp(&b[0])));
        loops
    }

    /// Surface area, by importance.
    pub fn area(&self) -> f64 {
        self.tris.iter().enumerate().map(|(k, t)| { let [a, b, c] = t.map(|i| self.pos[i as usize]); (b - a).cross(c - a).length() * 0.5 * self.factor(k) }).sum()
    }
    pub fn factor(&self, tri: usize) -> f64 { self.weight.get(tri).copied().unwrap_or(1.0) }

    fn order(&self) -> Vec<u32> { dissect(&self.pos.iter().map(|p| p.to_array()).collect::<Vec<_>>(), &edges_of(&self.tris)) }

    pub fn angles(&self) -> Vec<[f64; 3]> {
        self.tris.iter().map(|t| {
            let p = t.map(|i| self.pos[i as usize]);
            let mut a = [0, 1, 2].map(|k| {
                let (u, v) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
                u.cross(v).length().atan2(u.dot(v)).max(0.015)
            });
            let s: f64 = a.iter().sum();
            a.iter_mut().for_each(|x| *x *= PI / s);
            a
        }).collect()
    }
}

/// Signed UV area of each triangle, doubled.
pub(crate) fn areas(tris: &[[u32; 3]], uv: &[DVec2]) -> Vec<f64> {
    tris.iter().map(|t| { let [a, b, c] = t.map(|i| uv[i as usize]); (b - a).perp_dot(c - a) }).collect()
}
pub(crate) fn flips(tris: &[[u32; 3]], uv: &[DVec2]) -> usize { areas(tris, uv).iter().filter(|&&a| !(a > 0.0)).count() }

/// Area weighted mean of |ln(local UV area / 3D area / global ratio)|.
pub(crate) fn area_stretch(patch: &Patch, uv: &[DVec2]) -> f64 {
    let sizes: Vec<(f64, f64)> = patch.tris.iter().zip(areas(&patch.tris, uv)).map(|(t, a)| { let [p, q, r] = t.map(|i| patch.pos[i as usize]); ((q - p).cross(r - p).length() * 0.5, a.abs() * 0.5) }).collect();
    let (d3, d2) = sizes.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0, a.1 + s.1));
    sizes.iter().filter(|s| s.0 > d3 / sizes.len() as f64 * 1e-6).map(|s| s.0 * (s.1 / s.0 * d3 / d2).max(1e-12).ln().abs()).sum::<f64>() / d3.max(1e-300)
}

/// A flat triangle with these angles and 3D area.
fn shape(angles: [f64; 3], area: f64) -> [DVec2; 3] {
    // Unit base p0-p1; p2 by the law of sines.
    let len = angles[1].sin() / angles[2].sin();
    let p = [DVec2::ZERO, DVec2::X, DVec2::new(angles[0].cos(), angles[0].sin()) * len];
    let a = p[1].perp_dot(p[2]) * 0.5;
    let s = (area.max(1e-14) / a.max(1e-300)).sqrt();
    p.map(|v| v * s)
}

/// Solves the assembled 2n system with some unknowns held. `local` yields 6x6 blocks over (2a, 2a+1, 2b, ...).
pub(crate) struct System { ldl: Ldl, n: usize }

impl System {
    /// Orders and analyses the chart's pattern; every solve on the chart reuses it.
    pub(crate) fn new(patch: &Patch) -> System {
        let n = patch.pos.len();
        let order: Vec<u32> = patch.order().iter().flat_map(|&v| [2 * v, 2 * v + 1]).collect();
        let mut pairs = Vec::with_capacity(patch.tris.len() * 21 + 2 * n);
        for t in &patch.tris {
            let d = dofs(t);
            for i in 0..6 { for j in 0..=i { pairs.push((d[i], d[j])); } }
        }
        for i in 0..2 * n as u32 { pairs.push((i, i)); }
        System { ldl: Ldl::analyze(2 * n, &pairs, &order), n }
    }

    /// Factors the unheld system once, with `shift` on the diagonal, for repeated solves.
    fn factor(&mut self, tris: &[[u32; 3]], blocks: &[[[f64; 6]; 6]], fixed: &HashMap<u32, f64>, shift: f64) {
        let mut values = Vec::with_capacity(tris.len() * 21 + 2 * self.n);
        for k in blocks.iter().take(tris.len()) { for i in 0..6 { for j in 0..=i { values.push(k[i][j]); } } }
        for i in 0..2 * self.n as u32 { values.push(if fixed.contains_key(&i) { 1.0 } else { shift }); }
        self.ldl.factor(&values);
    }

    /// `blocks[t]`, `rhs`: the normal equations; `fixed`: held values; `soft`: (weight, target) added to every unknown.
    fn solve(&mut self, tris: &[[u32; 3]], blocks: &[[[f64; 6]; 6]], mut rhs: Vec<f64>, fixed: &HashMap<u32, f64>, soft: (f64, &[f64])) -> Vec<f64> {
        let mut values = Vec::with_capacity(tris.len() * 21 + 2 * self.n);
        for (t, k) in tris.iter().zip(blocks) {
            let d = dofs(t);
            for i in 0..6 {
                for j in 0..=i {
                    let (fi, fj) = (fixed.get(&d[i]), fixed.get(&d[j]));
                    if let (None, Some(&v)) = (fi, fj) { rhs[d[i] as usize] -= k[i][j] * v; }
                    if let (Some(&v), None) = (fi, fj) { if i != j { rhs[d[j] as usize] -= k[i][j] * v; } }
                    values.push(if fi.is_some() || fj.is_some() { 0.0 } else { k[i][j] });
                }
            }
        }
        for i in 0..2 * self.n as u32 {
            match fixed.get(&i) {
                Some(&v) => { values.push(1.0); rhs[i as usize] = v; }
                None => { values.push(soft.0); rhs[i as usize] += soft.0 * soft.1[i as usize]; }
            }
        }
        self.ldl.factor(&values);
        self.ldl.solve(&mut rhs);
        rhs
    }
}

fn dofs(t: &[u32; 3]) -> [u32; 6] { [2 * t[0], 2 * t[0] + 1, 2 * t[1], 2 * t[1] + 1, 2 * t[2], 2 * t[2] + 1] }

fn farthest(patch: &Patch, among: &[u32], from: DVec3) -> u32 {
    among.iter().copied().max_by(|&a, &b| patch.pos[a as usize].distance_squared(from).total_cmp(&patch.pos[b as usize].distance_squared(from)).then(b.cmp(&a))).unwrap_or(0)
}

/// Least squares conformal map for target triangle angles (the chart's own angles give LSCM).
/// `pins`: held UVs; fewer than two are completed with two far apart boundary vertices.
pub(crate) fn lscm(sys: &mut System, patch: &Patch, angles: &[[f64; 3]], pins: &[(u32, DVec2)]) -> Vec<DVec2> {
    let n = patch.pos.len();
    let mut fixed: HashMap<u32, f64> = HashMap::new();
    let mut hold = |v: u32, p: DVec2| { fixed.insert(2 * v, p.x); fixed.insert(2 * v + 1, p.y); };
    if pins.len() >= 2 {
        for &(v, p) in pins { hold(v, p); }
    } else {
        let loops = patch.loops();
        let rim: Vec<u32> = if loops.is_empty() { (0..n as u32).collect() } else { loops.concat() };
        match pins.first() {
            Some(&(v, p)) => {
                let w = farthest(patch, &rim, patch.pos[v as usize]);
                hold(v, p);
                hold(w, p + DVec2::new(patch.pos[v as usize].distance(patch.pos[w as usize]).max(1e-9), 0.0));
            }
            None => {
                let a = farthest(patch, &rim, patch.pos[rim[0] as usize]);
                let b = farthest(patch, &rim, patch.pos[a as usize]);
                hold(a, DVec2::ZERO);
                hold(b, DVec2::new(patch.pos[a as usize].distance(patch.pos[b as usize]).max(1e-9), 0.0));
            }
        }
    }
    let blocks: Vec<[[f64; 6]; 6]> = patch.tris.iter().zip(angles).map(|(t, &a)| conformal_block(patch, t, a)).collect();
    let zero = vec![0.0; 2 * n];
    let x = sys.solve(&patch.tris, &blocks, vec![0.0; 2 * n], &fixed, (1e-10, &zero));
    (0..n).map(|i| DVec2::new(x[2 * i], x[2 * i + 1])).collect()
}

/// Spectral conformal map (Mullen et al. 2008): the least conformal energy for a given spread of the boundary, with no
/// pinned vertices, by inverse iteration from `start`. None when the chart has no boundary.
pub(crate) fn spectral(sys: &mut System, patch: &Patch, start: &[DVec2]) -> Option<Vec<DVec2>> {
    let n = patch.pos.len();
    let rim: Vec<usize> = patch.loops().concat().into_iter().map(|v| v as usize).collect();
    if rim.len() < 3 { return None; }
    let angles = patch.angles();
    let blocks: Vec<[[f64; 6]; 6]> = patch.tris.iter().zip(&angles).map(|(t, &a)| conformal_block(patch, t, a)).collect();
    let diagonal = blocks.iter().map(|k| (0..6).map(|i| k[i][i]).sum::<f64>()).sum::<f64>() / (2 * n) as f64;
    let zero = vec![0.0; 2 * n];
    sys.factor(&patch.tris, &blocks, &HashMap::new(), diagonal * 1e-8);
    // B: the boundary coordinates about their mean.
    let weigh = |x: &[f64]| -> Vec<f64> {
        let mean = [0, 1].map(|c| rim.iter().map(|&v| x[2 * v + c]).sum::<f64>() / rim.len() as f64);
        let mut out = zero.clone();
        for &v in &rim { for c in 0..2 { out[2 * v + c] = x[2 * v + c] - mean[c]; } }
        out
    };
    let mut x: Vec<f64> = start.iter().flat_map(|p| [p.x, p.y]).collect();
    let mut last = f64::INFINITY;
    for _ in 0..20 {
        let mut y = weigh(&x);
        sys.ldl.solve(&mut y);
        let mean = [0, 1].map(|c| rim.iter().map(|&v| y[2 * v + c]).sum::<f64>() / rim.len() as f64);
        for (i, v) in y.iter_mut().enumerate() { *v -= mean[i % 2]; }
        let norm = weigh(&y).iter().zip(&y).map(|(a, b)| a * b).sum::<f64>().sqrt();
        if !(norm > 1e-300 && norm.is_finite()) { return None; }
        y.iter_mut().for_each(|v| *v /= norm);
        x = y;
        // The norm settles at the reciprocal eigenvalue.
        if (norm - last).abs() < 1e-3 * norm { break; }
        last = norm;
    }
    Some((0..n).map(|i| DVec2::new(x[2 * i], x[2 * i + 1])).collect())
}

/// The normal equations of one triangle's Cauchy-Riemann residual.
fn conformal_block(patch: &Patch, t: &[u32; 3], angles: [f64; 3]) -> [[f64; 6]; 6] {
    let [a, b, c] = t.map(|i| patch.pos[i as usize]);
    let q = shape(angles, (b - a).cross(c - a).length() * 0.5);
    let twice = (q[1] - q[0]).perp_dot(q[2] - q[0]).abs().max(1e-300);
    let w = [0, 1, 2].map(|k| (q[(k + 2) % 3] - q[(k + 1) % 3]) / twice.sqrt());
    let real = [w[0].x, -w[0].y, w[1].x, -w[1].y, w[2].x, -w[2].y];
    let imag = [w[0].y, w[0].x, w[1].y, w[1].x, w[2].y, w[2].x];
    let mut k = [[0.0; 6]; 6];
    for i in 0..6 { for j in 0..6 { k[i][j] = real[i] * real[j] + imag[i] * imag[j]; } }
    k
}

/// ABF++ : the closest angles to the surface's that can be laid flat.
pub(crate) fn abf(patch: &Patch) -> Vec<[f64; 3]> {
    let n = patch.pos.len();
    let nt = patch.tris.len();
    let mut alpha = patch.angles();
    let mut boundary = vec![false; n];
    for l in patch.loops() { for v in l { boundary[v as usize] = true; } }
    // Interior vertices get two unknowns: angle sum and wheel.
    let mut id = vec![u32::MAX; n];
    let interior: Vec<u32> = (0..n as u32).filter(|&v| !boundary[v as usize]).collect();
    for (k, &v) in interior.iter().enumerate() { id[v as usize] = k as u32; }
    if interior.is_empty() { return alpha; }
    let ni = interior.len();
    let mut sum = vec![0.0; n];
    for (t, a) in patch.tris.iter().zip(&alpha) { for k in 0..3 { sum[t[k] as usize] += a[k]; } }
    let beta: Vec<[f64; 3]> = patch.tris.iter().zip(&alpha).map(|(t, a)| [0, 1, 2].map(|k| { let v = t[k] as usize; if boundary[v] { a[k] } else { (a[k] * 2.0 * PI / sum[v]).clamp(0.01, PI - 0.02) } })).collect();
    alpha = beta.clone();

    let order: Vec<u32> = {
        let pos: Vec<[f64; 3]> = interior.iter().map(|&v| patch.pos[v as usize].to_array()).collect();
        let edges: Vec<(u32, u32)> = edges_of(&patch.tris).iter().filter_map(|&(a, b)| { let (a, b) = (id[a as usize], id[b as usize]); (a != u32::MAX && b != u32::MAX).then_some((a, b)) }).collect();
        dissect(&pos, &edges).iter().flat_map(|&v| [2 * v, 2 * v + 1]).collect()
    };
    let rows_of = |t: &[u32; 3]| -> Vec<(u32, usize, bool)> {
        (0..3).filter(|&k| id[t[k] as usize] != u32::MAX).flat_map(|k| { let i = id[t[k] as usize]; [(2 * i, k, false), (2 * i + 1, k, true)] }).collect()
    };
    let mut pairs = vec![];
    for t in &patch.tris {
        let r = rows_of(t);
        for i in 0..r.len() { for j in 0..=i { pairs.push((r[i].0, r[j].0)); } }
    }
    let mut ldl = Ldl::analyze(2 * ni, &pairs, &order);
    let mut lambda_t = vec![0.0; nt];
    let mut lambda_v = vec![0.0; 2 * ni];
    let gradient_of = |k: usize, wheel: bool, a: &[f64; 3]| -> [f64; 3] {
        let mut g = [0.0; 3];
        if wheel {
            let (p, q) = ((k + 1) % 3, (k + 2) % 3);
            g[p] = 1.0 / a[p].tan();
            g[q] = -1.0 / a[q].tan();
        } else {
            g[k] = 1.0;
        }
        g
    };
    let mut previous = f64::INFINITY;
    let mut stalls = 0;
    // Very large charts stop early: the reconstruction evens out what is left.
    for _ in 0..if nt > 20_000 { 4 } else { 12 } {
        // Constraint values.
        let mut cv = vec![0.0; 2 * ni];
        for (i, _) in interior.iter().enumerate() { cv[2 * i] = -2.0 * PI; }
        for (t, a) in patch.tris.iter().zip(&alpha) {
            for (r, k, wheel) in rows_of(t) {
                cv[r as usize] += if wheel { a[(k + 1) % 3].sin().ln() - a[(k + 2) % 3].sin().ln() } else { a[k] };
            }
        }
        let ct: Vec<f64> = alpha.iter().map(|a| a[0] + a[1] + a[2] - PI).collect();
        // Gradient of the Lagrangian in the angles.
        let grad: Vec<[f64; 3]> = (0..nt).map(|ti| {
            let (t, a, b) = (&patch.tris[ti], &alpha[ti], &beta[ti]);
            let mut g = [0, 1, 2].map(|k| 2.0 * (a[k] - b[k]) / (b[k] * b[k]) + lambda_t[ti]);
            for (r, k, wheel) in rows_of(t) { let j = gradient_of(k, wheel, a); for c in 0..3 { g[c] += j[c] * lambda_v[r as usize]; } }
            g
        }).collect();
        let error: f64 = cv.iter().chain(&ct).map(|v| v * v).sum::<f64>() + grad.iter().zip(&beta).map(|(g, b)| (0..3).map(|k| (g[k] * b[k] * b[k]).powi(2)).sum::<f64>()).sum::<f64>();
        if error.sqrt() < 1e-3 * (nt as f64).sqrt() { break; }
        stalls = if error > previous * 0.7 { stalls + 1 } else { 0 };
        if stalls >= 3 { break; }
        previous = error;
        // Schur complement of the (diagonal) triangle block.
        let mut values = Vec::with_capacity(pairs.len());
        let mut rhs = cv.clone();
        let mut bt = vec![0.0; nt];
        let mut lt = vec![0.0; nt];
        for ti in 0..nt {
            let (t, a, b) = (&patch.tris[ti], &alpha[ti], &beta[ti]);
            let d = b.map(|b| b * b * 0.5);
            lt[ti] = d[0] + d[1] + d[2];
            bt[ti] = ct[ti] - (0..3).map(|k| d[k] * grad[ti][k]).sum::<f64>();
            let rows = rows_of(t);
            let j: Vec<[f64; 3]> = rows.iter().map(|&(_, k, w)| gradient_of(k, w, a)).collect();
            let through: Vec<f64> = j.iter().map(|j| (0..3).map(|c| j[c] * d[c]).sum()).collect();
            for (x, &(r, _, _)) in rows.iter().enumerate() {
                rhs[r as usize] -= (0..3).map(|c| j[x][c] * d[c] * grad[ti][c]).sum::<f64>() + through[x] * bt[ti] / lt[ti];
                for y in 0..=x {
                    let v: f64 = (0..3).map(|c| j[x][c] * d[c] * j[y][c]).sum::<f64>() - through[x] * through[y] / lt[ti];
                    values.push(v);
                }
            }
        }
        ldl.factor(&values);
        ldl.solve(&mut rhs);
        let dv = rhs;
        let mut step = 1.0f64;
        let mut da = vec![[0.0; 3]; nt];
        let mut dt = vec![0.0; nt];
        for ti in 0..nt {
            let (t, a, b) = (&patch.tris[ti], &alpha[ti], &beta[ti]);
            let d = b.map(|b| b * b * 0.5);
            let mut jt = [0.0; 3];
            for (r, k, wheel) in rows_of(t) { let j = gradient_of(k, wheel, a); for c in 0..3 { jt[c] += j[c] * dv[r as usize]; } }
            dt[ti] = (bt[ti] - (0..3).map(|c| d[c] * jt[c]).sum::<f64>()) / lt[ti];
            for c in 0..3 {
                da[ti][c] = d[c] * (-grad[ti][c] - dt[ti] - jt[c]);
                let target = a[c] + da[ti][c];
                if target < 0.2 * a[c] { step = step.min(0.8 * a[c] / -da[ti][c]); }
                if target > PI - 0.2 * (PI - a[c]) { step = step.min(0.8 * (PI - a[c]) / da[ti][c]); }
            }
        }
        if !step.is_finite() || step < 1e-6 { break; }
        for ti in 0..nt { for c in 0..3 { alpha[ti][c] += step * da[ti][c]; } lambda_t[ti] += step * dt[ti]; }
        for (l, d) in lambda_v.iter_mut().zip(&dv) { *l += step * d; }
    }
    if alpha.iter().flatten().any(|a| !a.is_finite()) { return patch.angles(); }
    alpha
}

/// Adds a fan over every boundary loop but the longest.
pub(crate) fn fill_holes(patch: &Patch) -> Patch {
    let mut out = patch.clone();
    for l in patch.loops().into_iter().skip(1) {
        let c = out.pos.len() as u32;
        out.pos.push(l.iter().map(|&v| patch.pos[v as usize]).sum::<DVec3>() / l.len() as f64);
        for i in 0..l.len() { out.tris.push([l[(i + 1) % l.len()], l[i], c]); }
    }
    out
}

/// Boundary on a circle, every other vertex the mean of its neighbours: free of flips for a disk.
/// Returns None when the chart has no boundary.
pub(crate) fn tutte(patch: &Patch) -> Option<Vec<DVec2>> {
    let filled = fill_holes(patch);
    let n = filled.pos.len();
    let loops = filled.loops();
    let rim = loops.first()?;
    let len: Vec<f64> = (0..rim.len()).map(|i| filled.pos[rim[i] as usize].distance(filled.pos[rim[(i + 1) % rim.len()] as usize])).collect();
    let total: f64 = len.iter().sum::<f64>().max(1e-300);
    let radius = (filled.area() / PI).sqrt();
    let mut uv = vec![DVec2::ZERO; n];
    let mut held = vec![false; n];
    // Arc length proportional spacing with a floor, so no two rim vertices coincide.
    let floor = total / rim.len() as f64 * 0.05;
    let spaced: f64 = len.iter().map(|l| l.max(floor)).sum();
    let mut at = 0.0;
    for (i, &v) in rim.iter().enumerate() {
        let a = 2.0 * PI * at / spaced;
        uv[v as usize] = DVec2::new(a.cos(), a.sin()) * radius;
        held[v as usize] = true;
        at += len[i].max(floor);
    }
    let edges = edges_of(&filled.tris);
    let mut pairs: Vec<(u32, u32)> = (0..n as u32).map(|i| (i, i)).collect();
    pairs.extend_from_slice(&edges);
    let mut degree = vec![0.0f64; n];
    let mut bx = vec![0.0; n];
    let mut by = vec![0.0; n];
    let mut off = Vec::with_capacity(edges.len());
    for &(a, b) in &edges {
        let (a, b) = (a as usize, b as usize);
        degree[a] += 1.0;
        degree[b] += 1.0;
        off.push(if held[a] || held[b] { 0.0 } else { -1.0 });
        if held[a] && !held[b] { bx[b] += uv[a].x; by[b] += uv[a].y; }
        if held[b] && !held[a] { bx[a] += uv[b].x; by[a] += uv[b].y; }
    }
    let mut values: Vec<f64> = (0..n).map(|i| if held[i] { 1.0 } else { degree[i].max(1.0) }).collect();
    values.extend(off);
    for i in 0..n { if held[i] { bx[i] = uv[i].x; by[i] = uv[i].y; } }
    let mut ldl = Ldl::analyze(n, &pairs, &filled.order());
    ldl.factor(&values);
    ldl.solve(&mut bx);
    ldl.solve(&mut by);
    Some((0..patch.pos.len()).map(|i| DVec2::new(bx[i], by[i])).collect())
}

/// Minimum symmetric Dirichlet energy from a flip free start; flips are never introduced. `pins` stay put.
pub(crate) fn slim(sys: &mut System, patch: &Patch, uv: &mut [DVec2], iterations: u32, pins: &[u32]) {
    let n = patch.pos.len();
    let nt = patch.tris.len();
    if nt == 0 || iterations == 0 { return; }
    // Rest shapes: gradient of each hat function, and area.
    let angles = patch.angles();
    let rest: Vec<([DVec2; 3], f64)> = patch.tris.iter().zip(&angles).enumerate().map(|(k, (t, &a))| {
        let [p, q, r] = t.map(|i| patch.pos[i as usize]);
        let area = (q - p).cross(r - p).length() * 0.5 * patch.factor(k);
        let s = shape(a, area);
        let twice = (s[1] - s[0]).perp_dot(s[2] - s[0]);
        ([0, 1, 2].map(|k| (s[(k + 2) % 3] - s[(k + 1) % 3]).perp() / twice), twice * 0.5)
    }).collect();
    let jacobian = |ti: usize, uv: &[DVec2]| -> [f64; 4] {
        let (g, _) = &rest[ti];
        let mut j = [0.0; 4];
        for k in 0..3 {
            let p = uv[patch.tris[ti][k] as usize];
            j[0] += g[k].x * p.x;
            j[1] += g[k].y * p.x;
            j[2] += g[k].x * p.y;
            j[3] += g[k].y * p.y;
        }
        j
    };
    let energy = |uv: &[DVec2]| -> f64 {
        (0..nt).map(|ti| {
            let [a, b, c, d] = jacobian(ti, uv);
            let det = a * d - b * c;
            if !(det > 0.0) { return f64::INFINITY; }
            let f = a * a + b * b + c * c + d * d;
            rest[ti].1 * f * (1.0 + 1.0 / (det * det))
        }).sum()
    };
    let mut current = energy(uv);
    if !current.is_finite() { return; }
    let fixed: HashMap<u32, f64> = pins.iter().flat_map(|&v| [(2 * v, uv[v as usize].x), (2 * v + 1, uv[v as usize].y)]).collect();
    for _ in 0..iterations {
        let mut rhs = vec![0.0; 2 * n];
        let blocks: Vec<[[f64; 6]; 6]> = (0..nt).map(|ti| {
            let [a, b, c, d] = jacobian(ti, uv);
            // J = Rot(phi) diag(s1, s2) Rot(theta); the closest rotation is Rot(phi + theta).
            let (e, f, g, h) = ((a + d) * 0.5, (a - d) * 0.5, (c + b) * 0.5, (c - b) * 0.5);
            let (q, r) = (e.hypot(h), f.hypot(g));
            let (s1, s2) = (q + r, (q - r).max(1e-9));
            let (a1, a2) = (g.atan2(f), h.atan2(e));
            let phi = (a2 + a1) * 0.5;
            let weight = |s: f64| if (s - 1.0).abs() < 1e-5 { 2.0 } else { ((s - 1.0 / (s * s * s)) / (s - 1.0)).sqrt() };
            let (w1, w2) = (weight(s1), weight(s2));
            let (cp, sp) = (phi.cos(), phi.sin());
            let w = [[w1 * cp * cp + w2 * sp * sp, (w1 - w2) * cp * sp], [(w1 - w2) * cp * sp, w1 * sp * sp + w2 * cp * cp]];
            let rot = [[a2.cos(), -a2.sin()], [a2.sin(), a2.cos()]];
            let (grad, area) = &rest[ti];
            let mut k = [[0.0; 6]; 6];
            let mut local = [0.0; 6];
            for row in 0..2 {
                for col in 0..2 {
                    let mut coef = [0.0; 6];
                    for v in 0..3 { let gv = [grad[v].x, grad[v].y][col]; coef[2 * v] = w[row][0] * gv; coef[2 * v + 1] = w[row][1] * gv; }
                    let target = w[row][0] * rot[0][col] + w[row][1] * rot[1][col];
                    for i in 0..6 {
                        local[i] += area * coef[i] * target;
                        for j in 0..6 { k[i][j] += area * coef[i] * coef[j]; }
                    }
                }
            }
            for (i, d) in dofs(&patch.tris[ti]).into_iter().enumerate() { rhs[d as usize] += local[i]; }
            k
        }).collect();
        let x0: Vec<f64> = uv.iter().flat_map(|p| [p.x, p.y]).collect();
        let x = sys.solve(&patch.tris, &blocks, rhs, &fixed, (1e-7, &x0));
        let next: Vec<DVec2> = (0..n).map(|i| DVec2::new(x[2 * i], x[2 * i + 1])).collect();
        if next.iter().any(|p| !p.is_finite()) { break; }
        // The largest step before any triangle collapses.
        let mut limit = f64::INFINITY;
        for t in &patch.tris {
            let p = t.map(|i| uv[i as usize]);
            let d = t.map(|i| next[i as usize] - uv[i as usize]);
            let (u, v, du, dv) = (p[1] - p[0], p[2] - p[0], d[1] - d[0], d[2] - d[0]);
            let (c, b, a) = (u.perp_dot(v), u.perp_dot(dv) + du.perp_dot(v), du.perp_dot(dv));
            let root = if a.abs() < 1e-14 * (b.abs() + c.abs()) {
                if b < 0.0 { -c / b } else { f64::INFINITY }
            } else {
                let disc = b * b - 4.0 * a * c;
                if disc < 0.0 { f64::INFINITY } else {
                    let q = -0.5 * (b + disc.sqrt().copysign(b));
                    [q / a, c / q].into_iter().filter(|r| *r > 0.0).fold(f64::INFINITY, f64::min)
                }
            };
            limit = limit.min(root);
        }
        let mut step = (0.8 * limit).min(1.0);
        let mut improved = false;
        for _ in 0..30 {
            let trial: Vec<DVec2> = uv.iter().zip(&next).map(|(a, b)| a.lerp(*b, step)).collect();
            let e = energy(&trial);
            if e < current {
                improved = current - e > 1e-6 * current;
                uv.copy_from_slice(&trial);
                current = e;
                break;
            }
            step *= 0.5;
        }
        if !improved { break; }
    }
}
