//! Adaptivity by octree clustering of the uniform dual mesh, after the vertex trees of Manifold Dual Contouring (Schaefer, Ju and
//! Warren 2007): level by level, the connected vertices inside one octant become one vertex placed at the minimum of their summed
//! quadric error, if their patch is a disk, the error is within tolerance and the result stays a closed manifold with no face turned
//! over. Octants are judged independently and checked together, so the work is parallel and the same on any thread count.
use crate::contour::build_edges;
use rayon::prelude::*;
use xen_core::{glam::DMat3, DVec3, Mesh};

const NONE: u32 = u32::MAX;

/// Sum of squared distances to planes: the upper triangle of the 4x4 form, about the grid origin.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, p: DVec3) -> Self { let d = -n.dot(p); Self([n.x * n.x, n.x * n.y, n.x * n.z, n.x * d, n.y * n.y, n.y * n.z, n.y * d, n.z * n.z, n.z * d, d * d]) }
    fn add(&mut self, o: &Self) { for (a, b) in self.0.iter_mut().zip(o.0) { *a += b; } }
    fn at(&self, p: DVec3) -> f64 { let q = &self.0; (q[0] * p.x + 2.0 * (q[1] * p.y + q[2] * p.z + q[3])) * p.x + (q[4] * p.y + 2.0 * (q[5] * p.z + q[6])) * p.y + (q[7] * p.z + 2.0 * q[8]) * p.z + q[9] }
    /// The minimiser, pulled towards `near` where the planes leave it free.
    fn best(&self, near: DVec3) -> DVec3 {
        let q = &self.0; let w = 1e-4 * (q[0] + q[4] + q[7]).max(1e-12);
        let m = DMat3::from_cols(DVec3::new(q[0] + w, q[1], q[2]), DVec3::new(q[1], q[4] + w, q[5]), DVec3::new(q[2], q[5], q[7] + w));
        m.inverse() * (near * w - DVec3::new(q[3], q[6], q[8]))
    }
}

type Face = [u32; 4];
fn corners(f: &Face) -> &[u32] { &f[..if f[3] == NONE { 3 } else { 4 }] }

struct State { pos: Vec<DVec3>, quad: Vec<Quadric>, cell: Vec<[u32; 3]>, faces: Vec<Face> }

/// The face with vertices renamed and repeats in a row removed; None if fewer than three remain.
fn renamed(f: &Face, to: &[u32]) -> Option<Face> {
    let c = corners(f);
    let mut out = [NONE; 4]; let mut n = 0;
    for &v in c { let w = to[v as usize]; if n == 0 || out[n - 1] != w { out[n] = w; n += 1; } }
    if n > 1 && out[0] == out[n - 1] { n -= 1; out[n] = NONE; }
    (n >= 3).then_some(out)
}

fn normal(f: &Face, pos: impl Fn(u32) -> DVec3) -> DVec3 {
    let c = corners(f); let a = pos(c[0]);
    (2..c.len()).map(|k| (pos(c[k - 1]) - a).cross(pos(c[k]) - a)).sum()
}

fn root(p: &mut [u32], mut i: u32) -> u32 { while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; } i }

/// One octree level. Returns false if nothing merged.
fn merge_level(s: &mut State, level: u32, shift: u32, tol2: f64, voxel: f64) -> bool {
    let n = s.pos.len();
    let key = |s: &State, v: u32| s.cell[v as usize].map(|c| (c + shift) >> level);
    // Connected pieces of each octant.
    let mut parent: Vec<u32> = (0..n as u32).collect();
    let inside: Vec<u8> = s.faces.par_iter().map(|f| { let c = corners(f); (0..c.len()).fold(0u8, |m, i| m | ((key(s, c[i]) == key(s, c[(i + 1) % c.len()])) as u8) << i) }).collect();
    for (f, &m) in s.faces.iter().zip(&inside) {
        let c = corners(f);
        for i in 0..c.len() { if m >> i & 1 == 1 { let (a, b) = (root(&mut parent, c[i]), root(&mut parent, c[(i + 1) % c.len()])); if a != b { parent[a.max(b) as usize] = a.min(b); } } }
    }
    let group: Vec<u32> = (0..n as u32).map(|v| root(&mut parent, v)).collect();
    // Euler characteristic of each piece (vertices - edges + faces); a disk has one. Edges are seen from both sides.
    let mut verts = vec![0i32; n]; let mut sides = vec![0i32; n]; let mut full = vec![0i32; n]; let mut ok = vec![true; n];
    let mut quad = vec![Quadric::default(); n]; let mut sum = vec![DVec3::ZERO; n];
    let mut lo = vec![DVec3::INFINITY; n]; let mut hi = vec![DVec3::NEG_INFINITY; n];
    for v in 0..n {
        let g = group[v] as usize;
        verts[g] += 1; quad[g].add(&s.quad[v]); sum[g] += s.pos[v]; lo[g] = lo[g].min(s.pos[v]); hi[g] = hi[g].max(s.pos[v]);
    }
    for f in &s.faces {
        let c = corners(f); let k = c.len();
        for i in 0..k {
            let g = group[c[i] as usize];
            if group[c[(i + 1) % k] as usize] == g { sides[g as usize] += 1; }
            // In each face the piece's corners must be one run: one corner of a run follows a stranger.
            if group[c[(i + k - 1) % k] as usize] != g && (i + 1..k).any(|j| group[c[j] as usize] == g && group[c[(j + k - 1) % k] as usize] != g) { ok[g as usize] = false; }
        }
        if c.iter().all(|&v| group[v as usize] == group[c[0] as usize]) { full[group[c[0] as usize] as usize] += 1; }
    }
    let at: Vec<DVec3> = (0..n).into_par_iter().map(|g| {
        if verts[g] < 2 { return s.pos.get(g).copied().unwrap_or_default(); }
        let mean = sum[g] / verts[g] as f64;
        let p = quad[g].best(mean);
        if p.is_finite() && p.cmpge(lo[g] - voxel).all() && p.cmple(hi[g] + voxel).all() { p } else { mean }
    }).collect();
    let mut take: Vec<bool> = (0..n).into_par_iter().map(|g| group[g] == g as u32 && verts[g] >= 2 && ok[g] && verts[g] - sides[g] / 2 + full[g] == 1 && quad[g].at(at[g]) <= tol2).collect();

    // Commit, then withdraw whatever spoils the surface, until nothing does.
    loop {
        if !take.iter().any(|&t| t) { return false; }
        let to: Vec<u32> = (0..n).into_par_iter().map(|v| { let g = group[v]; if take[g as usize] { g } else { v as u32 } }).collect();
        let faces: Vec<Option<Face>> = s.faces.par_iter().map(|f| renamed(f, &to)).collect();
        let moved: Vec<DVec3> = (0..n).into_par_iter().map(|v| if take[v] { at[v] } else { s.pos[v] }).collect();
        let mut bad: Vec<u32> = Vec::new();
        // A face turned over.
        bad.par_extend(s.faces.par_iter().zip(&faces).filter_map(|(old, new)| {
            let new = new.as_ref()?;
            if !corners(new).iter().any(|&v| take[v as usize]) { return None; }
            let (a, b) = (normal(old, |v| s.pos[v as usize]), normal(new, |v| moved[v as usize]));
            (a.dot(b) <= 0.3 * a.length() * b.length() || corners(new).iter().enumerate().any(|(i, v)| corners(new)[..i].contains(v))).then_some(corners(new))
        }).flat_map_iter(|c| c.iter().copied()));
        // Two edges joining the same pair of vertices, or a vertex of only two faces.
        let mut directed: Vec<u64> = faces.par_iter().flat_map_iter(|f| f.iter().flat_map(|f| { let c = corners(f); (0..c.len()).map(move |i| (c[i] as u64) << 32 | c[(i + 1) % c.len()] as u64) })).collect();
        directed.par_sort_unstable();
        for w in directed.windows(2) { if w[0] == w[1] { bad.extend([(w[0] >> 32) as u32, w[0] as u32]); } }
        let mut i = 0;
        while i < directed.len() {
            let v = directed[i] >> 32; let mut j = i + 1;
            while j < directed.len() && directed[j] >> 32 == v { j += 1; }
            if j - i < 3 {
                // Blame the vertex and its neighbours.
                bad.push(v as u32);
                bad.extend(directed[i..j].iter().map(|&e| e as u32));
            }
            i = j;
        }
        // A merged vertex left without faces: its whole component would vanish.
        let mut used = vec![false; n];
        for &e in &directed { used[(e >> 32) as usize] = true; }
        bad.extend((0..n as u32).filter(|&v| take[v as usize] && !used[v as usize]));
        let mut withdrawn = false;
        for v in bad { if take[v as usize] { take[v as usize] = false; withdrawn = true; } }
        if withdrawn { continue; }
        // Accepted: compact the vertices.
        let mut index = vec![NONE; n];
        let mut next = State { pos: Vec::new(), quad: Vec::new(), cell: Vec::new(), faces: Vec::new() };
        for v in 0..n {
            if group[v] != v as u32 && take[group[v] as usize] { continue; }
            index[v] = next.pos.len() as u32;
            next.pos.push(moved[v]);
            next.quad.push(if take[v] { quad[v] } else { s.quad[v] });
            next.cell.push(s.cell[v]);
        }
        next.faces = faces.into_par_iter().flatten().map(|f| f.map(|v| if v == NONE { NONE } else { index[v as usize] })).collect();
        *s = next;
        return true;
    }
}

/// Merges the vertices of `m` (a uniform mesh of the lattice at `origin`) where the surface stays within about `tol` of it.
pub(crate) fn cluster(m: &Mesh, origin: DVec3, voxel: f64, tol: f64) -> Mesh {
    // Everything is relative to the origin, which keeps the quadrics accurate.
    let pos: Vec<DVec3> = m.positions.par_iter().map(|p| p.as_dvec3() - origin).collect();
    let cell: Vec<[u32; 3]> = pos.par_iter().map(|p| (*p / voxel + 1.0).to_array().map(|x| x.max(0.0) as u32)).collect();
    let faces: Vec<Face> = (0..m.faces_len()).into_par_iter().map(|f| { let c = m.face_verts(f); [c[0], c[1], c[2], c.get(3).copied().unwrap_or(NONE)] }).collect();
    let planes: Vec<Quadric> = faces.par_iter().map(|f| {
        let c = corners(f);
        let centre = c.iter().map(|&v| pos[v as usize]).sum::<DVec3>() / c.len() as f64;
        Quadric::plane(normal(f, |v| pos[v as usize]).normalize_or_zero(), centre)
    }).collect();
    let mut quad = vec![Quadric::default(); pos.len()];
    for (f, q) in faces.iter().zip(&planes) { for &v in corners(f) { quad[v as usize].add(q); } }
    let mut s = State { pos, quad, cell, faces };
    let tol2 = tol * tol;
    let mut idle = 0;
    for level in 1..=12 {
        if merge_level(&mut s, level, 0, tol2, voxel) { idle = 0; } else { idle += 1; if idle == 2 { break; } }
    }
    // Once more with the octants moved by half: what their faces kept apart can join now.
    for level in 2..=6 { merge_level(&mut s, level, 1 << (level - 1), tol2, voxel); }
    let mut out = Mesh { face_offsets: vec![0], ..Default::default() };
    for f in &s.faces { out.corner_vert.extend_from_slice(corners(f)); out.face_offsets.push(out.corner_vert.len() as u32); }
    out.positions = s.pos.par_iter().map(|p| (*p + origin).as_vec3()).collect();
    build_edges(&mut out);
    out
}
