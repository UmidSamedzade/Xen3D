//! Dual contouring of a sample lattice into a closed, manifold mesh.
//!
//! Each cell gets one vertex for every separate piece of surface in it (Manifold Dual Marching Cubes, after Nielson 2004 and
//! Schaefer, Ju and Warren 2007), ambiguous faces being paired by the asymptotic decider (Nielson and Hamann 1991), which both
//! neighbouring cells compute alike. Where two segments on a face would join the same two vertices (the non-manifold case of dual
//! marching cubes) each segment gets its own vertex on the face. With exact Hermite data the vertex minimises the quadric error
//! inside its cell (Ju et al. 2002), and quads that are not flat are fanned about the true crossing on their grid edge
//! (after Ju and Udeshi 2006), which keeps the pieces of different edges apart.
use crate::lattice::{Lattice, Slot, B};
use crate::node::{eigen_sym, Field};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use xen_core::{DVec3, Mesh, Vec3};

/// Corner i of a cell is at (i & 1, i >> 1 & 1, i >> 2). Edge a*4 + j runs along axis a, offset j & 1 on axis a+1 and j >> 1 on a+2.
pub(crate) const fn edge_corners(e: usize) -> (usize, usize) { let a = e / 4; let lo = ((e & 1) << ((a + 1) % 3)) | ((e >> 1 & 1) << ((a + 2) % 3)); (lo, lo | 1 << a) }

pub(crate) fn edge_between(c: usize, d: usize) -> usize { let a = (c ^ d).trailing_zeros() as usize; let lo = c & d; a * 4 + ((lo >> ((a + 1) % 3) & 1) | (lo >> ((a + 2) % 3) & 1) << 1) }

/// Segments (pairs of cell edges) where the surface crosses a face: axis `a`, side 0 or 1.
pub(crate) fn face_segments(v: &[f32; 8], a: usize, side: usize, out: &mut [(usize, usize); 2]) -> usize {
    let (p, q) = (1 << ((a + 1) % 3), 1 << ((a + 2) % 3)); let base = side << a;
    let c = [base, base | p, base | p | q, base | q];
    let inside = c.map(|i| v[i] < 0.0);
    let cross: [bool; 4] = std::array::from_fn(|i| inside[i] != inside[(i + 1) % 4]);
    let n = cross.iter().filter(|x| **x).count();
    if n == 0 { return 0; }
    let e: [usize; 4] = std::array::from_fn(|i| edge_between(c[i], c[(i + 1) % 4]));
    if n == 2 {
        let mut it = (0..4).filter(|&i| cross[i]).map(|i| e[i]);
        out[0] = (it.next().unwrap_or(0), it.next().unwrap_or(0));
        return 1;
    }
    let x: [f64; 4] = c.map(|i| v[i] as f64);
    // Sign of the bilinear saddle: inside there means the inside corners connect, so the outside ones are cut off.
    let joined = (x[0] * x[2] - x[1] * x[3]) / (x[0] + x[2] - x[1] - x[3]) < 0.0;
    let cut = if inside[0] != joined { 0 } else { 1 };
    for (s, k) in out.iter_mut().zip([cut, cut + 2]) { *s = (e[(k + 3) % 4], e[k]); }
    2
}

/// Patch of every crossing edge, two bits each.
pub(crate) fn patches_of(v: &[f32; 8]) -> u32 {
    let mut parent: [usize; 12] = std::array::from_fn(|i| i);
    fn root(p: &mut [usize; 12], mut i: usize) -> usize { while p[i] != i { p[i] = p[p[i]]; i = p[i]; } i }
    let mut seg = [(0, 0); 2];
    for a in 0..3 { for side in 0..2 {
        for i in 0..face_segments(v, a, side, &mut seg) { let (x, y) = (root(&mut parent, seg[i].0), root(&mut parent, seg[i].1)); parent[x.max(y)] = x.min(y); }
    } }
    let (mut map, mut count, mut id) = (0u32, 0u32, [u32::MAX; 12]);
    for e in 0..12 {
        let (c, d) = edge_corners(e);
        if (v[c] < 0.0) == (v[d] < 0.0) { continue; }
        let r = root(&mut parent, e);
        if id[r] == u32::MAX { id[r] = count; count += 1; }
        map |= id[r] << (2 * e);
    }
    map
}

/// `patches_of` for the sign patterns without an ambiguous face, where the signs alone decide; u32::MAX otherwise.
pub(crate) static PATCHES: LazyLock<[u32; 256]> = LazyLock::new(|| std::array::from_fn(|m| {
    let v: [f32; 8] = std::array::from_fn(|i| if m >> i & 1 == 1 { -1.0 } else { 1.0 });
    let mut seg = [(0, 0); 2];
    if (0..6).any(|k| face_segments(&v, k / 2, k % 2, &mut seg) == 2) { u32::MAX } else { patches_of(&v) }
}));

struct Cell { local: u16, map: u32, first: u32 }
struct Hermite { id: u16, t: f32, normal: Vec3 }
#[derive(Default)]
struct Block { cells: Vec<Cell>, edges: Vec<Hermite>, verts: Vec<Vec3> }

/// Cell values of block `b`: up to 9^3 samples, clipped to the lattice.
fn load(l: &Lattice, b: [usize; 3]) -> ([f32; 729], [usize; 3]) {
    let size: [usize; 3] = std::array::from_fn(|a| (l.n[a] - 1).saturating_sub(b[a] * B).min(B));
    let mut s = [0.0f32; 729];
    for z in 0..=size[2] { for y in 0..=size[1] { let at = (z * 9 + y) * 9; l.row(b[0] * B, b[1] * B + y, b[2] * B + z, &mut s[at..at + size[0] + 1]); } }
    (s, size)
}
#[inline]
fn cell_values(s: &[f32; 729], at: usize) -> [f32; 8] { [s[at], s[at + 1], s[at + 9], s[at + 10], s[at + 81], s[at + 82], s[at + 90], s[at + 91]] }
fn split(local: u16) -> (usize, usize, usize) { let l = local as usize; (l % B, l / B % B, l / (B * B)) }

/// Minimum of the quadric over the box, pulled towards the mean crossing only along directions the data do not fix.
pub(crate) fn solve_qef(points: &[(DVec3, DVec3)], lo: DVec3, hi: DVec3) -> DVec3 {
    let mean = points.iter().map(|p| p.0).sum::<DVec3>() / points.len() as f64;
    let mut a = [[0.0f64; 3]; 3]; let mut b = DVec3::ZERO;
    for &(p, n) in points { let d = n.dot(p - mean); for i in 0..3 { for j in 0..3 { a[i][j] += n[i] * n[j]; } } b += n * d; }
    let (val, vec) = eigen_sym(a);
    let max = val.iter().copied().fold(0.0, f64::max);
    let mut x = DVec3::ZERO;
    for i in 0..3 { if val[i] > max * 1e-3 { x += vec[i] * (vec[i].dot(b) / val[i]); } }
    let x0 = mean + x;
    if x0.cmpge(lo).all() && x0.cmple(hi).all() { return x0; }
    // Constrained: try every face, edge and corner of the box. Coordinates are relative to `mean`.
    let w = (max * 1e-3).max(1e-12);
    let mut m = a; for (i, row) in m.iter_mut().enumerate() { row[i] += w; }
    let r = b + x * w; let (l, h) = (lo - mean, hi - mean);
    let energy = |y: DVec3| { let my = DVec3::from_array(std::array::from_fn(|i| DVec3::from_array(m[i]).dot(y))); y.dot(my) - 2.0 * r.dot(y) };
    let mut best = (f64::INFINITY, mean.clamp(lo, hi) - mean);
    for code in 1..27usize {
        let state = [code % 3, code / 3 % 3, code / 9];
        let mut y = DVec3::from_array(std::array::from_fn(|i| match state[i] { 1 => l[i], 2 => h[i], _ => 0.0 }));
        let mut free = [0usize; 3]; let mut n = 0;
        for i in 0..3 { if state[i] == 0 { free[n] = i; n += 1; } }
        let rhs: [f64; 3] = std::array::from_fn(|k| if k < n { let i = free[k]; r[i] - (0..3).filter(|&j| state[j] != 0).map(|j| m[i][j] * y[j]).sum::<f64>() } else { 0.0 });
        if n == 1 { let i = free[0]; y[i] = rhs[0] / m[i][i]; }
        if n == 2 { let (i, j) = (free[0], free[1]); let det = m[i][i] * m[j][j] - m[i][j] * m[j][i]; y[i] = (rhs[0] * m[j][j] - m[i][j] * rhs[1]) / det; y[j] = (m[i][i] * rhs[1] - rhs[0] * m[j][i]) / det; }
        if free[..n].iter().all(|&i| y[i] >= l[i] && y[i] <= h[i]) { let e = energy(y); if e < best.0 { best = (e, y); } }
    }
    mean + best.1
}

/// Where the field changes sign between a (value va) and b, as a fraction of the edge (Illinois false position).
fn root(f: &Field, a: DVec3, b: DVec3, va: f64) -> f64 {
    let (mut t0, mut t1, mut f0, mut f1) = (0.0, 1.0, va, f.eval(b));
    if (f0 < 0.0) == (f1 < 0.0) { return if f0.abs() < f1.abs() { 0.0 } else { 1.0 }; }
    let mut side = 0;
    for _ in 0..40 {
        let t = (t0 * f1 - t1 * f0) / (f1 - f0);
        let t = if t > t0 && t < t1 { t } else { 0.5 * (t0 + t1) };
        let v = f.eval(a.lerp(b, t));
        if (v < 0.0) == (f0 < 0.0) { t0 = t; f0 = v; if side == -1 { f1 *= 0.5; } side = -1; } else { t1 = t; f1 = v; if side == 1 { f0 *= 0.5; } side = 1; }
        if t1 - t0 < 1e-7 || v.abs() < 1e-7 * (b - a).length() { return t; }
    }
    0.5 * (t0 + t1)
}

fn block_cells(l: &Lattice, f: Option<&Field>, b: [usize; 3]) -> Block {
    let (s, size) = load(l, b);
    let mut out = Block::default();
    for z in 0..size[2] { for y in 0..size[1] { for x in 0..size[0] {
        let v = cell_values(&s, (z * 9 + y) * 9 + x);
        let mut mask = 0usize;
        for (i, v) in v.iter().enumerate() { mask |= ((*v < 0.0) as usize) << i; }
        if mask == 0 || mask == 255 { continue; }
        let local = ((z * B + y) * B + x) as u16;
        let map = match PATCHES[mask] { u32::MAX => patches_of(&v), m => m };
        out.cells.push(Cell { local, map, first: 0 });
        let Some(f) = f else { continue };
        let p = [b[0] * B + x, b[1] * B + y, b[2] * B + z];
        for a in 0..3 {
            if (v[0] < 0.0) == (v[1 << a] < 0.0) { continue; }
            let mut q = p; q[a] += 1;
            let (p0, p1) = (l.position(p), l.position(q));
            let border = l.closed && (0..3).any(|k| p[k] == 0 || q[k] + 1 == l.n[k]);
            let t = if border { (v[0] / (v[0] - v[1 << a])) as f64 } else { root(f, p0, p1, v[0] as f64) };
            let normal = f.gradient(p0.lerp(p1, t), l.voxel * 1e-3).normalize_or_zero();
            out.edges.push(Hermite { id: local * 3 + a as u16, t: (t as f32).clamp(1e-4, 1.0 - 1e-4), normal: normal.as_vec3() });
        }
    } } }
    out
}

fn local_of(p: [usize; 3]) -> u16 { ((p[2] % B * B + p[1] % B) * B + p[0] % B) as u16 }
fn find_cell<'a>(l: &Lattice, blocks: &'a [Block], p: [usize; 3]) -> (usize, &'a Cell) {
    let i = l.block_index(p.map(|x| x / B)); let blk = &blocks[i];
    (i, &blk.cells[blk.cells.binary_search_by_key(&local_of(p), |c| c.local).expect("a cell touching a crossing edge is active")])
}
fn hermite(l: &Lattice, blocks: &[Block], p: [usize; 3], a: usize) -> (f64, DVec3) {
    let blk = &blocks[l.block_index(p.map(|x| x / B))];
    let id = local_of(p) * 3 + a as u16;
    let h = &blk.edges[blk.edges.binary_search_by_key(&id, |e| e.id).expect("crossing edges have Hermite data")];
    (h.t as f64, h.normal.as_dvec3())
}

/// Vertices of a block's cells.
fn block_verts(l: &Lattice, exact: bool, safe: &HashSet<[usize; 3]>, blocks: &[Block], bi: usize) -> (Vec<Vec3>, Vec<u32>, Vec<u32>) {
    let b = l.block_coords(bi); let blk = &blocks[bi];
    let (mut verts, mut first) = (Vec::with_capacity(blk.cells.len()), Vec::with_capacity(blk.cells.len()));
    // Vertices where the surface turns sharply or comes in several sheets: fans there can cross.
    let mut sharp = Vec::new();
    if blk.cells.is_empty() { return (verts, first, sharp); }
    let (s, _) = load(l, b);
    let mut points: [(DVec3, DVec3); 12] = [(DVec3::ZERO, DVec3::ZERO); 12];
    for c in &blk.cells {
        let (x, y, z) = split(c.local);
        let v = cell_values(&s, (z * 9 + y) * 9 + x);
        let base = [b[0] * B + x, b[1] * B + y, b[2] * B + z];
        first.push(verts.len() as u32);
        for patch in 0..4 {
            let mut n = 0;
            for e in 0..12 {
                let (i, j) = edge_corners(e);
                if (v[i] < 0.0) == (v[j] < 0.0) || (c.map >> (2 * e) & 3) != patch { continue; }
                let mut p = DVec3::new((i & 1) as f64, (i >> 1 & 1) as f64, (i >> 2) as f64);
                let (t, normal) = if exact { hermite(l, blocks, [base[0] + (i & 1), base[1] + (i >> 1 & 1), base[2] + (i >> 2)], e / 4) } else { (((v[i] / (v[i] - v[j])) as f64).clamp(1e-4, 1.0 - 1e-4), DVec3::ZERO) };
                p[e / 4] += t;
                points[n] = (p, normal); n += 1;
            }
            if n == 0 { break; }
            // In cell units; kept strictly inside the cell.
            let q = if exact && !safe.contains(&base) { solve_qef(&points[..n], DVec3::splat(1e-3), DVec3::splat(1.0 - 1e-3)) } else { points[..n].iter().map(|p| p.0).sum::<DVec3>() / n as f64 };
            if exact && (c.map != 0 || (1..n).any(|i| (0..i).any(|j| points[i].1.dot(points[j].1) < 0.5))) { sharp.push(verts.len() as u32); }
            verts.push((l.position(base) + q * l.voxel).as_vec3());
        }
    }
    (verts, first, sharp)
}

/// Lattice key of the grid edge or face at sample p, axis a.
fn key(l: &Lattice, p: [usize; 3], a: usize) -> u64 { (((p[2] * l.n[1] + p[1]) * l.n[0] + p[0]) * 3 + a) as u64 }

/// Double connections of a block: ((grid edge, face) of both quads of a segment, vertex position).
fn block_specials(l: &Lattice, blocks: &[Block], bi: usize) -> Vec<([(u64, u64); 2], Vec3)> {
    let b = l.block_coords(bi); let mut out = Vec::new();
    // Only cells with an ambiguous face can be doubly connected.
    if blocks[bi].cells.is_empty() { return out; }
    let mut loaded = None;
    for c in &blocks[bi].cells {
        let (x, y, z) = split(c.local);
        let s = &loaded.get_or_insert_with(|| load(l, b)).0;
        let v = cell_values(s, (z * 9 + y) * 9 + x);
        let mask = v.iter().enumerate().fold(0usize, |m, (i, v)| m | ((*v < 0.0) as usize) << i);
        if PATCHES[mask] != u32::MAX { continue; }
        let base = [b[0] * B + x, b[1] * B + y, b[2] * B + z];
        for a in 0..3 {
            let mut seg = [(0, 0); 2];
            if base[a] == 0 || face_segments(&v, a, 0, &mut seg) != 2 { continue; }
            let mut p = base; p[a] -= 1;
            let other = find_cell(l, blocks, p).1;
            // The same edge seen from the cell below sits at offset 1 along `a`.
            let shift = |e: usize| { let (i, j) = edge_corners(e); edge_between(i | 1 << a, j | 1 << a) };
            let patch = |map: u32, e: usize| map >> (2 * e) & 3;
            if patch(c.map, seg[0].0) != patch(c.map, seg[1].0) || patch(other.map, shift(seg[0].0)) != patch(other.map, shift(seg[1].0)) { continue; }
            for (e0, e1) in seg {
                let edge = |e: usize| { let i = edge_corners(e).0; key(l, [base[0] + (i & 1), base[1] + (i >> 1 & 1), base[2] + (i >> 2)], e / 4) };
                let point = |e: usize| { let (i, j) = edge_corners(e); let t = (v[i] / (v[i] - v[j])).clamp(0.05, 0.95) as f64; let at = |k: usize| DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64); at(i).lerp(at(j), t) };
                let mid = (point(e0) + point(e1)) * 0.5;
                out.push(([(edge(e0), key(l, base, a)), (edge(e1), key(l, base, a))], (l.position(base) + mid * l.voxel).as_vec3()));
            }
        }
    }
    out
}

struct Faces { sizes: Vec<u8>, corners: Vec<u32>, extra: Vec<Vec3> }

/// Vertex indices at or above this are local to a block's `extra`.
const LOCAL: u32 = 1 << 31;

fn block_faces(l: &Lattice, exact: bool, blocks: &[Block], offsets: &[u32], specials: &HashMap<(u64, u64), u32>, positions: &[Vec3], bi: usize) -> Faces {
    let mut out = Faces { sizes: vec![], corners: vec![], extra: vec![] };
    let b = l.block_coords(bi);
    if blocks[bi].cells.is_empty() { return out; }
    let (s, _) = load(l, b);
    let mut poly: Vec<u32> = Vec::with_capacity(8);
    out.sizes.reserve(blocks[bi].cells.len()); out.corners.reserve(blocks[bi].cells.len() * 4);
    for c in &blocks[bi].cells {
        let (x, y, z) = split(c.local);
        let at = (z * 9 + y) * 9 + x;
        let p = [b[0] * B + x, b[1] * B + y, b[2] * B + z];
        for a in 0..3 {
            let (u, w) = ((a + 1) % 3, (a + 2) % 3);
            let inside = s[at] < 0.0;
            if inside == (s[at + [1, 9, 81][a]] < 0.0) || p[u] == 0 || p[w] == 0 { continue; }
            // The four cells around the edge, anticlockwise seen from +a, and the faces between consecutive ones.
            let shift = |du: usize, dw: usize| { let mut q = p; q[u] -= du; q[w] -= dw; q };
            let cells = [(shift(0, 0), 0usize), (shift(1, 0), 1), (shift(1, 1), 3), (shift(0, 1), 2)];
            poly.clear();
            for (k, &(q, j)) in cells.iter().enumerate() {
                let (bq, cell) = if k == 0 { (bi, c) } else { find_cell(l, blocks, q) };
                poly.push(offsets[bq] + cell.first + (cell.map >> (2 * (a * 4 + j)) & 3));
                if !specials.is_empty() {
                    let face = match k { 0 => key(l, p, u), 1 => key(l, shift(1, 0), w), 2 => key(l, shift(0, 1), u), _ => key(l, p, w) };
                    if let Some(&m) = specials.get(&(key(l, p, a), face)) { poly.push(m); }
                }
            }
            if !inside { poly.reverse(); }
            let special = poly.len() > 4;
            if exact {
                let t = hermite(l, blocks, p, a).0;
                let mut q = l.position(p); q[a] += t * l.voxel;
                let q = q.as_vec3();
                if !special && flat_around(&[0, 1, 2, 3].map(|i| positions[poly[i] as usize]), q, l.voxel as f32) { out.sizes.push(4); out.corners.extend_from_slice(&poly); continue; }
                let centre = LOCAL + out.extra.len() as u32; out.extra.push(q);
                for i in 0..poly.len() { out.sizes.push(3); out.corners.extend([centre, poly[i], poly[(i + 1) % poly.len()]]); }
            } else if special {
                // Fan from one of the face vertices.
                let at = poly.iter().position(|&i| i >= offsets[offsets.len() - 1]).unwrap_or(0);
                for i in 1..poly.len() - 1 { out.sizes.push(3); out.corners.extend([poly[at], poly[(at + i) % poly.len()], poly[(at + i + 1) % poly.len()]]); }
            } else { out.sizes.push(4); out.corners.extend_from_slice(&poly); }
        }
    }
    out
}

/// Is the quad flat, convex and around the crossing point? Then either diagonal stays on the surface the fan would make.
fn flat_around(v: &[Vec3; 4], p: Vec3, voxel: f32) -> bool {
    let n = (v[2] - v[0]).cross(v[3] - v[1]).normalize_or_zero();
    if n == Vec3::ZERO { return false; }
    let c = (v[0] + v[1] + v[2] + v[3]) * 0.25;
    if v.iter().chain([&p]).any(|q| (*q - c).dot(n).abs() > voxel * 0.02) { return false; }
    (0..4).all(|i| { let e = v[(i + 1) % 4] - v[i]; e.cross(p - v[i]).dot(n) > voxel * voxel * 0.02 && e.cross(v[(i + 2) % 4] - v[(i + 1) % 4]).dot(n) > 0.0 })
}

/// Whether a quad is better cut from corner 1 to 3 than from 0 to 2: along the diagonal that keeps both halves facing with it, the shorter one when both do.
pub(crate) fn other_diagonal(q: [Vec3; 4]) -> bool {
    let p = |i: usize| q[i];
    let n = xen_core::newell(q.into_iter()).as_vec3(); let ok = |a: usize, b: usize, d: usize| (p(b) - p(a)).cross(p(d) - p(a)).dot(n) > 0.0;
    let (d02, d13) = (ok(0, 1, 2) && ok(0, 2, 3), ok(0, 1, 3) && ok(1, 2, 3));
    d13 && (!d02 || p(1).distance_squared(p(3)) < p(0).distance_squared(p(2)) * 0.99999)
}
/// Meshes are drawn, here and in Blender, with quads cut from corner 0 to 2: starts each quad where that is its better diagonal.
pub(crate) fn turn_quads(m: &mut Mesh) {
    let Mesh { positions, face_offsets, corner_vert, corner_edge, .. } = m; let positions = &*positions;
    let at = |c: &[u32]| other_diagonal(std::array::from_fn(|i| positions[c[i] as usize]));
    if corner_edge.len() == corner_vert.len() && corner_vert.len() == (face_offsets.len() - 1) * 4 && face_offsets.windows(2).all(|w| w[1] - w[0] == 4) {
        corner_vert.par_chunks_mut(4).zip(corner_edge.par_chunks_mut(4)).with_min_len(4096).for_each(|(c, e)| if at(c) { c.rotate_left(1); e.rotate_left(1); }); return;
    }
    for w in face_offsets.windows(2) { let r = w[0] as usize..w[1] as usize; if r.len() == 4 && at(&corner_vert[r.clone()]) { corner_vert[r.clone()].rotate_left(1); if let Some(e) = corner_edge.get_mut(r) { e.rotate_left(1); } } }
}

/// Fills `edges` and `corner_edge`, numbering edges as `Mesh::rebuild_edges` does (first use in corner order), in linear time.
pub(crate) fn build_edges(m: &mut Mesh) {
    let nc = m.corner_vert.len();
    // Edges listed under their lower vertex: head[v] -> edge, next[edge] -> edge.
    let mut head = vec![u32::MAX; m.positions.len()];
    let mut next: Vec<u32> = Vec::with_capacity(nc / 2 + 8);
    let mut high: Vec<u32> = Vec::with_capacity(nc / 2 + 8);
    let mut edges: Vec<[u32; 2]> = Vec::with_capacity(nc / 2 + 8);
    let mut corner_edge = vec![0u32; nc];
    for f in 0..m.faces_len() {
        let r = m.face(f);
        for c in r.clone() {
            let (a, b) = (m.corner_vert[c], m.corner_vert[if c + 1 == r.end { r.start } else { c + 1 }]);
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            let mut e = head[lo as usize];
            while e != u32::MAX && high[e as usize] != hi { e = next[e as usize]; }
            if e == u32::MAX { e = edges.len() as u32; edges.push([a, b]); high.push(hi); next.push(head[lo as usize]); head[lo as usize] = e; }
            corner_edge[c] = e;
        }
    }
    m.edges = edges; m.corner_edge = corner_edge;
}

/// The zero surface of the lattice, outward towards positive values. `field` gives exact crossings and normals (sharp features).
pub(crate) fn contour(l: &Lattice, field: Option<&Field>) -> Mesh {
    let exact = field.is_some();
    // A block of cells matters if its own samples or its upper neighbours' can differ in sign.
    let active = |i: usize| {
        let b = l.block_coords(i);
        let (mut data, mut neg, mut pos) = (false, false, false);
        for o in 0..8usize {
            let q = [b[0] + (o & 1), b[1] + (o >> 1 & 1), b[2] + (o >> 2)];
            if (0..3).any(|a| q[a] >= l.nb[a]) { pos |= l.closed; continue; }
            match l.slots[l.block_index(q)] { Slot::Data(_) => data = true, Slot::Far(v) => if v < 0.0 { neg = true } else { pos = true } }
        }
        let border = l.closed && (0..3).any(|a| b[a] == 0 || (b[a] + 2) * B >= l.n[a]);
        data || (neg && (pos || border))
    };
    let mut blocks: Vec<Block> = (0..l.slots.len()).into_par_iter().map(|i| if active(i) { block_cells(l, field, l.block_coords(i)) } else { Block::default() }).collect();
    let mut safe: HashSet<[usize; 3]> = HashSet::new();
    let mut attempt = 0;
    let mut m = loop {
    let made: Vec<(Vec<Vec3>, Vec<u32>, Vec<u32>)> = (0..blocks.len()).into_par_iter().map(|i| block_verts(l, exact, &safe, &blocks, i)).collect();
    let mut offsets = Vec::with_capacity(blocks.len() + 1); let mut total = 0u32;
    let mut suspects: Vec<u32> = Vec::new();
    for (blk, (v, first, sharp)) in blocks.iter_mut().zip(made) {
        suspects.extend(sharp.iter().map(|&i| total + i));
        offsets.push(total); total += v.len() as u32;
        for (c, f) in blk.cells.iter_mut().zip(first) { c.first = f; }
        blk.verts = v;
    }
    offsets.push(total);
    let mut positions: Vec<Vec3> = Vec::with_capacity(total as usize);
    for blk in &mut blocks { positions.append(&mut blk.verts); }
    let found: Vec<_> = (0..blocks.len()).into_par_iter().flat_map_iter(|i| block_specials(l, &blocks, i)).collect();
    let mut specials = HashMap::new();
    for (keys, p) in found { for k in keys { specials.insert(k, positions.len() as u32); } if exact { suspects.push(positions.len() as u32); } positions.push(p); }
    let faces: Vec<Faces> = (0..blocks.len()).into_par_iter().map(|i| block_faces(l, exact, &blocks, &offsets, &specials, &positions, i)).collect();
    let mut m = Mesh { face_offsets: vec![0], ..Default::default() };
    let (nf, nc) = faces.iter().fold((0, 0), |a, f| (a.0 + f.sizes.len(), a.1 + f.corners.len()));
    m.face_offsets.reserve(nf); m.corner_vert.reserve(nc);
    let mut end = 0u32;
    for f in faces {
        let base = positions.len() as u32;
        positions.extend_from_slice(&f.extra);
        m.corner_vert.extend(f.corners.iter().map(|&i| if i >= LOCAL { i - LOCAL + base } else { i }));
        m.face_offsets.extend(f.sizes.iter().map(|&s| { end += s as u32; end }));
    }
    m.positions = positions;
    let Some(f) = field else { break m };
    // Vertices of safe cells stay where they are and are watched.
    let locked: HashSet<u32> = if safe.is_empty() { HashSet::new() } else { blocks.iter().enumerate().flat_map(|(i, b)| { let base = offsets[i]; let at = l.block_coords(i); let safe = &safe; b.cells.iter().filter(move |c| { let (x, y, z) = split(c.local); safe.contains(&[at[0] * B + x, at[1] * B + y, at[2] * B + z]) }).flat_map(move |c| { let n = 1 + (0..12).map(|e| c.map >> (2 * e) & 3).max().unwrap_or(0); (0..n).map(move |k| base + c.first + k) }) }).collect() };
    suspects.extend(locked.iter().copied());
    let left = crate::feature::refine(&mut m, f, l.voxel, suspects, locked);
    // Triangles that still cross: put those cells and their neighbours on plain mass points and build again.
    let before = safe.len();
    if attempt < 3 {
        for p in left {
            let c = ((p.as_dvec3() - l.origin) / l.voxel).floor().to_array().map(|x| x as usize);
            for o in 0..27 { safe.insert([c[0] + o % 3, c[1] + o / 3 % 3, c[2] + o / 9].map(|x| x.saturating_sub(1))); }
        }
    }
    if safe.len() == before { break m; }
    attempt += 1;
    };
    turn_quads(&mut m);
    build_edges(&mut m);
    m
}
