//! The uniform mesh of a dense grid, built straight from grid topology: a mesh vertex is a piece of surface in a cell, a mesh edge
//! a segment on a face between cells, a quad a grid edge that changes sign. Every index is a prefix sum, so nothing is hashed and
//! all the work runs in parallel. The surface is the one `contour` makes (same patches, same pairing of ambiguous faces).
use crate::contour::{edge_between, edge_corners, face_segments, patches_of, PATCHES};
use rayon::prelude::*;
use std::sync::Mutex;
use xen_core::{DVec3, Mesh, Result, Vec3, XenError};

const B: usize = 8;

struct Field<'a> { values: &'a [f32], dims: [usize; 3], iso: f32, /// Lattice samples: the grid with one layer of outside samples around it.
    n: [usize; 3], nb: [usize; 3], origin: DVec3, voxel: f64 }

#[derive(Clone, Copy)]
struct Cell { map: u32, v: u32, e: u32, q: u32, mask: u8, /// Segments on the three lower faces, two bits each.
    faces: u8 }

struct Block { at: usize, cells: Vec<Cell>, index: [u16; B * B * B], verts: Vec<Vec3>, edges: u32, quads: u32 }

/// Which signs a run holds (1: below iso, 2: not below), and whether all of it is finite.
#[inline]
fn signs(run: &[f32; B], iso: f32) -> (u8, bool) {
    let (mut lo, mut hi, mut odd) = (0u32, 0u32, 0u32);
    for &v in run { lo |= (v < iso) as u32; hi |= (v >= iso) as u32; odd |= (v.to_bits() & 0x7f80_0000 == 0x7f80_0000) as u32; }
    ((lo | hi << 1) as u8, odd == 0)
}

impl Field<'_> {
    fn sample(&self, p: [usize; 3]) -> f32 {
        if (0..3).any(|a| p[a] == 0 || p[a] + 1 == self.n[a]) { return self.voxel as f32; }
        self.values[((p[2] - 1) * self.dims[1] + p[1] - 1) * self.dims[0] + p[0] - 1] - self.iso
    }
    fn corners(&self, p: [usize; 3]) -> [f32; 8] { std::array::from_fn(|i| self.sample([p[0] + (i & 1), p[1] + (i >> 1 & 1), p[2] + (i >> 2)])) }
    fn position(&self, p: [usize; 3]) -> DVec3 { self.origin + DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) * self.voxel }
    fn block(&self, p: [usize; 3]) -> usize { (p[2] / B * self.nb[1] + p[1] / B) * self.nb[0] + p[0] / B }

    /// Sign flags of every block of samples (1: some inside, 2: some outside), reading the grid once, in order.
    fn scan(&self) -> Result<Vec<u8>> {
        let [nx, ny, _] = self.dims; let [bx, by, bz] = self.nb; let iso = self.iso;
        let mut flags = vec![0u8; bx * by * bz];
        let bad = Mutex::new(None);
        flags.par_chunks_mut(bx * by).enumerate().for_each(|(k, slab)| {
            // Grid sample g is lattice sample g + 1.
            for z in (k * B).max(1) - 1..(k * B + B - 1).min(self.dims[2]) {
                for y in 0..ny {
                    let row = &self.values[(z * ny + y) * nx..][..nx];
                    let out = &mut slab[(y + 1) / B * bx..][..bx];
                    let mut x = 0;
                    let mut finite = true;
                    for (i, f) in out.iter_mut().enumerate() {
                        let end = ((i + 1) * B - 1).min(nx);
                        if end <= x { continue; }
                        let (bits, ok) = match <&[f32; B]>::try_from(&row[x..end]) { Ok(run) => signs(run, iso), Err(_) => row[x..end].iter().fold((0, true), |acc, &v| { let (s, k) = signs(&[v; B], iso); (acc.0 | s, acc.1 & k) }) };
                        *f |= bits; finite &= ok;
                        x = end;
                    }
                    if !finite { *bad.lock().unwrap_or_else(|e| e.into_inner()) = Some((z * ny + y) * nx); }
                }
            }
        });
        if let Some(row) = bad.into_inner().unwrap_or_else(|e| e.into_inner()) { return Err(XenError::invalid(format!("grid value in the row at {row} is not finite; clip the field to a band first"))); }
        // Blocks on the rim hold outside samples too.
        for (i, f) in flags.iter_mut().enumerate() {
            let b = [i % bx, i / bx % by, i / (bx * by)];
            if (0..3).any(|a| b[a] == 0 || b[a] * B + B >= self.n[a]) { *f |= 2; }
        }
        Ok(flags)
    }

    /// The cells of one block with their vertices and counts.
    fn cells(&self, at: usize) -> Option<std::boxed::Box<Block>> {
        let b = [at % self.nb[0], at / self.nb[0] % self.nb[1], at / (self.nb[0] * self.nb[1])];
        let size: [usize; 3] = std::array::from_fn(|a| (self.n[a] - 1).saturating_sub(b[a] * B).min(B));
        if size.contains(&0) { return None; }
        let mut s = [0.0f32; 729];
        for z in 0..=size[2] { for y in 0..=size[1] {
            let out = &mut s[(z * 9 + y) * 9..][..size[0] + 1];
            let p = [b[0] * B, b[1] * B + y, b[2] * B + z];
            let outside = self.voxel as f32;
            if p[1] == 0 || p[1] + 1 == self.n[1] || p[2] == 0 || p[2] + 1 == self.n[2] { out.fill(outside); continue; }
            let row = ((p[2] - 1) * self.dims[1] + p[1] - 1) * self.dims[0];
            let (lo, hi) = (p[0].max(1), (p[0] + out.len()).min(self.dims[0] + 1));
            out.fill(outside);
            if hi > lo { for (o, v) in out[lo - p[0]..hi - p[0]].iter_mut().zip(&self.values[row + lo - 1..row + hi - 1]) { *o = v - self.iso; } }
        } }
        let mut out = std::boxed::Box::new(Block { at, cells: Vec::new(), index: [u16::MAX; B * B * B], verts: Vec::new(), edges: 0, quads: 0 });
        // One bit a sample along x for every row.
        let mut rows = [0u16; 81];
        for z in 0..=size[2] { for y in 0..=size[1] { let r = &s[(z * 9 + y) * 9..][..9]; rows[z * 9 + y] = (0..=size[0]).fold(0, |m, x| m | ((r[x] < 0.0) as u16) << x); } }
        let all = (1u16 << (size[0] + 1)) - 1;
        for z in 0..size[2] { for y in 0..size[1] {
            let k = z * 9 + y;
            let four = [rows[k], rows[k + 1], rows[k + 9], rows[k + 10]];
            if four.iter().all(|&r| r == 0) || four.iter().all(|&r| r == all) { continue; }
            for x in 0..size[0] {
            let c = (z * 9 + y) * 9 + x;
            let v = [s[c], s[c + 1], s[c + 9], s[c + 10], s[c + 81], s[c + 82], s[c + 90], s[c + 91]];
            let mut mask = 0usize;
            for (i, v) in v.iter().enumerate() { mask |= ((*v < 0.0) as usize) << i; }
            if mask == 0 || mask == 255 { continue; }
            let simple = PATCHES[mask];
            let map = if simple == u32::MAX { patches_of(&v) } else { simple };
            let p = [b[0] * B + x, b[1] * B + y, b[2] * B + z];
            let inside = |i: usize| mask >> i & 1 == 1;
            let (mut faces, mut quads) = (0u8, 0u32);
            for a in 0..3 {
                // Lower face across axis a: corners 0, u, u+w, w.
                let (u, w) = (1 << ((a + 1) % 3), 1 << ((a + 2) % 3));
                if p[a] > 0 {
                    let crossings = (inside(0) != inside(u)) as u8 + (inside(u) != inside(u | w)) as u8 + (inside(u | w) != inside(w)) as u8 + (inside(w) != inside(0)) as u8;
                    faces |= (crossings / 2) << (2 * a);
                }
                if inside(0) != inside(1 << a) && p[(a + 1) % 3] > 0 && p[(a + 2) % 3] > 0 { quads += 1; }
            }
            let cell = Cell { map, v: out.verts.len() as u32, e: out.edges, q: out.quads, mask: mask as u8, faces };
            out.edges += (faces & 3) as u32 + (faces >> 2 & 3) as u32 + (faces >> 4) as u32;
            out.quads += quads;
            // Mass point of each patch's crossings.
            let base = self.position(p);
            let mut sum = [DVec3::ZERO; 4]; let mut count = [0u32; 4];
            for e in 0..12 {
                let (i, j) = edge_corners(e);
                if inside(i) == inside(j) { continue; }
                let mut q = DVec3::new((i & 1) as f64, (i >> 1 & 1) as f64, (i >> 2) as f64);
                q[e / 4] += ((v[i] / (v[i] - v[j])) as f64).clamp(1e-4, 1.0 - 1e-4);
                let k = (map >> (2 * e) & 3) as usize;
                sum[k] += q; count[k] += 1;
            }
            for k in 0..4 { if count[k] > 0 { out.verts.push((base + sum[k] / count[k] as f64 * self.voxel).as_vec3()); } }
            out.index[(z * B + y) * B + x] = out.cells.len() as u16;
            out.cells.push(cell);
        } } }
        (!out.cells.is_empty()).then_some(out)
    }
}

/// A face segment pair joining the same two vertices: the edge ids of both.
type Double = [u32; 2];

pub(crate) fn mesh(values: &[f32], dims: [usize; 3], origin: DVec3, voxel: f64, iso: f32) -> Result<Mesh> {
    let n = dims.map(|d| d + 2);
    let f = Field { values, dims, iso, n, nb: n.map(|x| x.div_ceil(B)), origin: origin - DVec3::splat(voxel), voxel };
    let flags = f.scan()?;
        let [bx, by, _] = f.nb;
    // A block of cells matters if its samples and its upper neighbours' are not all of one sign.
    let active: Vec<usize> = (0..flags.len()).into_par_iter().filter(|&i| {
        let b = [i % bx, i / bx % by, i / (bx * by)];
        (0..8usize).fold(0u8, |acc, o| { let q = [b[0] + (o & 1), b[1] + (o >> 1 & 1), b[2] + (o >> 2)]; if (0..3).any(|a| q[a] >= f.nb[a]) { acc } else { acc | flags[(q[2] * by + q[1]) * bx + q[0]] } }) == 3
    }).collect();
    let blocks: Vec<std::boxed::Box<Block>> = active.par_iter().filter_map(|&i| f.cells(i)).collect();

    let mut slot = vec![u32::MAX; flags.len()];
    let mut base = Vec::with_capacity(blocks.len());
    let (mut nv, mut ne, mut nq) = (0usize, 0usize, 0usize);
    for (i, b) in blocks.iter().enumerate() { slot[b.at] = i as u32; base.push([nv as u32, ne as u32, nq as u32]); nv += b.verts.len(); ne += b.edges as usize; nq += b.quads as usize; }
    if nq.max(ne) >= (u32::MAX / 4) as usize { return Err(XenError::invalid("the surface has too many faces for 32-bit indices; use a larger voxel")); }

    let mut positions = vec![Vec3::ZERO; nv];
    let mut edges = vec![[0u32; 2]; ne];
    let mut corner_vert = vec![0u32; nq * 4];
    let mut corner_edge = vec![0u32; nq * 4];
    // Each block owns a run of every array.
    let mut runs = Vec::with_capacity(blocks.len());
    { let (mut p, mut e, mut cv, mut ce) = (&mut positions[..], &mut edges[..], &mut corner_vert[..], &mut corner_edge[..]);
        for b in &blocks {
            let (p0, p1) = p.split_at_mut(b.verts.len()); let (e0, e1) = e.split_at_mut(b.edges as usize);
            let (v0, v1) = cv.split_at_mut(b.quads as usize * 4); let (c0, c1) = ce.split_at_mut(b.quads as usize * 4);
            runs.push((p0, e0, v0, c0)); p = p1; e = e1; cv = v1; ce = c1;
        } }

    let doubles: Vec<(Double, Vec3)> = runs.into_par_iter().enumerate().flat_map_iter(|(bi, (pos, edge_out, cv, ce))| {
        let blk = &blocks[bi];
        pos.copy_from_slice(&blk.verts);
        let b = [blk.at % bx, blk.at / bx % by, blk.at / (bx * by)];
        // The cell at lattice position q, and its block's number.
        let find = |q: [usize; 3]| -> (usize, Cell) {
            let k = slot[f.block(q)] as usize;
            let c = &blocks[k];
            (k, c.cells[c.index[((q[2] % B) * B + q[1] % B) * B + q[0] % B] as usize])
        };
        // Id of the segment on the lower face (across `axis`) of the cell at q that touches its cell edge `e`.
        let segment = |(k, c): (usize, Cell), q: [usize; 3], axis: usize, e: usize| -> u32 {
            let mut id = base[k][1] + c.e;
            for a in 0..axis { id += (c.faces >> (2 * a) & 3) as u32; }
            if c.faces >> (2 * axis) & 3 == 2 {
                let mut seg = [(0, 0); 2];
                face_segments(&f.corners(q), axis, 0, &mut seg);
                if seg[1].0 == e || seg[1].1 == e { id += 1; }
            }
            id
        };
        let mut doubles = Vec::new();
        for (local, &i) in blk.index.iter().enumerate() {
            if i == u16::MAX { continue; }
            let c = blk.cells[i as usize];
            let p = [b[0] * B + local % B, b[1] * B + local / B % B, b[2] * B + local / (B * B)];
            let mask = c.mask as usize;
            let inside = |i: usize| mask >> i & 1 == 1;
            let vert = |bk: usize, c: &Cell, e: usize| base[bk][0] + c.v + (c.map >> (2 * e) & 3);
            // Edges: the segments on the lower faces.
            let mut id = base[bi][1] + c.e;
            for a in 0..3 {
                let count = c.faces >> (2 * a) & 3;
                if count == 0 { continue; }
                let mut lower = p; lower[a] -= 1;
                let (ok, other) = find(lower);
                let (u, w) = (1 << ((a + 1) % 3), 1 << ((a + 2) % 3));
                // The same edge seen from the cell below sits at offset 1 along `a`.
                let shift = |e: usize| { let (i, j) = edge_corners(e); edge_between(i | 1 << a, j | 1 << a) };
                let mut seg = [(0, 0); 2];
                if count == 1 {
                    let ring = [0, u, u | w, w];
                    let k = (0..4).find(|&k| inside(ring[k]) != inside(ring[(k + 1) % 4])).unwrap_or(0);
                    seg[0].0 = edge_between(ring[k], ring[(k + 1) % 4]);
                } else {
                    face_segments(&f.corners(p), a, 0, &mut seg);
                }
                for s in seg.iter().take(count as usize) {
                    edge_out[(id - base[bi][1]) as usize] = [vert(ok, &other, shift(s.0)), vert(bi, &c, s.0)];
                    id += 1;
                }
                if count == 2 {
                    let patch = |m: u32, e: usize| m >> (2 * e) & 3;
                    if patch(c.map, seg[0].0) == patch(c.map, seg[1].0) && patch(other.map, shift(seg[0].0)) == patch(other.map, shift(seg[1].0)) {
                        let v = f.corners(p);
                        for (k, &(e0, e1)) in seg.iter().enumerate() {
                            let point = |e: usize| { let (i, j) = edge_corners(e); let t = (v[i] / (v[i] - v[j])).clamp(0.05, 0.95) as f64; let at = |k: usize| DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64); at(i).lerp(at(j), t) };
                            let first = id - 2 + k as u32;
                            doubles.push(([first, first], (f.position(p) + (point(e0) + point(e1)) * 0.5 * voxel).as_vec3()));
                        }
                    }
                }
            }
            // Quads: the grid edges leaving the cell's lower corner.
            let mut q = c.q as usize;
            for a in 0..3 {
                let (u, w) = ((a + 1) % 3, (a + 2) % 3);
                if inside(0) == inside(1 << a) || p[u] == 0 || p[w] == 0 { continue; }
                let shift = |du: usize, dw: usize| { let mut q = p; q[u] -= du; q[w] -= dw; q };
                // The four cells around the edge, anticlockwise seen from +a, with the edge's index in each.
                let cells = [(shift(0, 0), a * 4), (shift(1, 0), a * 4 + 1), (shift(1, 1), a * 4 + 3), (shift(0, 1), a * 4 + 2)];
                let found: [(usize, Cell); 4] = [(bi, c), find(cells[1].0), find(cells[2].0), find(cells[3].0)];
                let verts: [u32; 4] = std::array::from_fn(|i| vert(found[i].0, &found[i].1, cells[i].1));
                // Faces between consecutive cells: (owning cell, its normal, the grid edge as that cell numbers it).
                let edge_in = |at: [usize; 3]| a * 4 + ((p[(a + 1) % 3] - at[(a + 1) % 3]) | (p[(a + 2) % 3] - at[(a + 2) % 3]) << 1);
                let sides: [u32; 4] = [(0, p, u), (1, shift(1, 0), w), (3, shift(0, 1), u), (0, p, w)].map(|(i, at, axis)| segment(found[i], at, axis, edge_in(at)));
                let (v, s) = if inside(0) { (verts, sides) } else { ([verts[3], verts[2], verts[1], verts[0]], [sides[2], sides[1], sides[0], sides[3]]) };
                cv[q * 4..q * 4 + 4].copy_from_slice(&v);
                ce[q * 4..q * 4 + 4].copy_from_slice(&s);
                q += 1;
            }
        }
        doubles
    }).collect();

    let face_offsets: Vec<u32> = (0..=nq as u32).into_par_iter().map(|i| i * 4).collect();
    let mut m = Mesh { positions, edges, face_offsets, corner_vert, corner_edge, ..Default::default() };
    if !doubles.is_empty() { separate(&mut m, &doubles); }
    crate::contour::turn_quads(&mut m);
    Ok(m)
}

/// Gives each segment of a doubly connected face its own vertex and fans the two quads on it about that vertex.
fn separate(m: &mut Mesh, doubles: &[(Double, Vec3)]) {
    let mut middle = vec![u32::MAX; m.edges.len()];
    for (d, p) in doubles { middle[d[0] as usize] = m.positions.len() as u32; m.positions.push(*p); }
    // Each split edge (a, b) becomes (a, m) and (m, b).
    let mut far = vec![u32::MAX; m.edges.len()];
    for (d, _) in doubles {
        let e = d[0] as usize; let [a, b] = m.edges[e];
        m.edges[e] = [a, middle[e]]; far[e] = m.edges.len() as u32; m.edges.push([middle[e], b]);
    }
    let mut out_v = Vec::with_capacity(m.corner_vert.len() + doubles.len() * 12);
    let mut out_e = Vec::with_capacity(out_v.capacity());
    let mut offsets = vec![0u32];
    let first_middle = m.positions.len() - doubles.len();
    for f in 0..m.faces_len() {
        let r = m.face(f);
        if r.clone().all(|c| middle[m.corner_edge[c] as usize] == u32::MAX) {
            out_v.extend_from_slice(&m.corner_vert[r.clone()]); out_e.extend_from_slice(&m.corner_edge[r]); offsets.push(out_v.len() as u32);
            continue;
        }
        // The polygon with its split sides, as (vertex, edge to the next).
        let mut ring: Vec<(u32, u32)> = Vec::with_capacity(8);
        for c in r {
            let (a, e) = (m.corner_vert[c], m.corner_edge[c] as usize);
            if middle[e] == u32::MAX { ring.push((a, e as u32)); continue; }
            let (near, other) = if m.edges[e][0] == a { (e as u32, far[e]) } else { (far[e], e as u32) };
            ring.push((a, near)); ring.push((middle[e], other));
        }
        let start = ring.iter().position(|x| x.0 as usize >= first_middle).unwrap_or(0);
        ring.rotate_left(start);
        let n = ring.len();
        let mut enter = ring[0].1;
        for i in 1..n - 1 {
            let leave = if i == n - 2 { ring[n - 1].1 } else { let d = m.edges.len() as u32; m.edges.push([ring[i + 1].0, ring[0].0]); d };
            out_v.extend([ring[0].0, ring[i].0, ring[i + 1].0]); out_e.extend([enter, ring[i].1, leave]); offsets.push(out_v.len() as u32);
            enter = leave;
        }
    }
    m.corner_vert = out_v; m.corner_edge = out_e; m.face_offsets = offsets;
}
