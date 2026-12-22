//! Remesh by dual contouring (Ju et al. 2002) on a sparse grid, with one vertex for each sheet of the surface in a cell (after Schaefer, Ju & Warren
//! 2007), so that thin and touching parts stay manifold. Voxel mode samples the distance as a level set does; the others find where grid edges cross.
use rayon::prelude::*; use std::collections::HashMap; use xen_core::{AttrData, glam::DMat3, DVec3, Domain, Mesh, PropBag, Result, Vec3, XenError}; use xen_mesh::query::Bvh;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Voxel, /// Cell centres.
    Blocks, /// The middle of a cell's crossings.
    Smooth, /// Where the crossings' planes meet.
    Sharp }
#[derive(Clone, Copy, Debug)]
pub struct Remesh { pub mode: Mode, /// Size of a cell.
    pub cell: f64, /// Position of a grid point.
    pub origin: DVec3, /// How readily Sharp makes a corner of slightly bent surface: a larger number, more corners.
    pub sharpness: f64, /// Keep only parts with at least this share of the largest part's faces.
    pub parts: Option<f64>, pub smooth: bool }

pub fn from_props(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    let Some((lo, hi)) = m.bounds() else { return Ok(m.clone()) }; let mode = match p.str("mode") { "BLOCKS" => Mode::Blocks, "SMOOTH" => Mode::Smooth, "SHARP" => Mode::Sharp, _ => Mode::Voxel }; let smooth = p.bool("use_smooth_shade");
    if mode == Mode::Voxel {
        if p.f32("adaptivity") > 0.0 { return Err(XenError::unsupported("REMESH adaptivity (set it to 0 and add a DECIMATE modifier)")); }
        return remesh(m, &Remesh { mode, cell: p.f32("voxel_size") as f64, origin: DVec3::ZERO, sharpness: 1.0, parts: None, smooth });
    }
    let n = 1u32 << p.i32("octree_depth").clamp(1, 24); let cell = (hi - lo).max_element() as f64 / p.f32("scale").clamp(0.01, 0.99) as f64 / n as f64;
    remesh(m, &Remesh { mode, cell, origin: (lo.as_dvec3() + hi.as_dvec3()) * 0.5, sharpness: p.f32("sharpness") as f64, parts: p.bool("use_remove_disconnected").then(|| p.f32("threshold") as f64), smooth })
}

/// Corners of cell edge i: axes in turn, four edges each.
const EDGES: [[u8; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
/// For each pattern of inside corners, the sheet of every crossed edge; 255: not crossed.
fn sheets() -> Vec<[u8; 12]> {
    let edge = |a: u8, b: u8| EDGES.iter().position(|e| *e == [a.min(b), a.max(b)]).unwrap_or(0);
    // The six faces as rings of corners.
    let faces: [[u8; 4]; 6] = [[0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6], [0, 1, 3, 2], [4, 5, 7, 6]];
    (0..256u32).map(|s| {
        let on = |c: u8| s >> c & 1 == 1; let mut id: [u8; 12] = std::array::from_fn(|e| if on(EDGES[e][0]) != on(EDGES[e][1]) { e as u8 } else { 255 });
        let join = |id: &mut [u8; 12], a: usize, b: usize| { let (x, y) = (id[a], id[b]); let (x, y) = (x.min(y), x.max(y)); for i in id.iter_mut() { if *i == y { *i = x; } } };
        for f in faces { let e: [usize; 4] = std::array::from_fn(|i| edge(f[i], f[(i + 1) % 4])); let cut: Vec<usize> = (0..4).filter(|&i| id[e[i]] != 255).collect();
            // Two inside corners across a face stay apart: each is cut off by its own two edges.
            if cut.len() == 2 { join(&mut id, e[cut[0]], e[cut[1]]); } else if cut.len() == 4 { for i in 0..4 { if on(f[i]) { join(&mut id, e[(i + 3) % 4], e[i]); } } } }
        let mut names: Vec<u8> = vec![]; for i in &mut id { if *i != 255 { let k = names.iter().position(|x| x == i).unwrap_or_else(|| { names.push(*i); names.len() - 1 }); *i = k as u8; } } id
    }).collect()
}
const BIAS: i64 = 1 << 20;
fn key(i: [i64; 3]) -> u64 { ((i[2] + BIAS) as u64) << 42 | ((i[1] + BIAS) as u64) << 21 | (i[0] + BIAS) as u64 }
fn cell_of(k: u64) -> [i64; 3] { [0, 21, 42].map(|s| (k >> s & 0x1f_ffff) as i64 - BIAS) }

pub fn remesh(m: &Mesh, o: &Remesh) -> Result<Mesh> {
    let empty = |m: &Mesh| { let mut e = Mesh { name: m.name.clone(), materials: m.materials.clone(), custom: m.custom.clone(), ..Default::default() }; e.face_offsets = vec![0]; e };
    if !(o.cell.is_finite() && o.cell > 0.0) { return Err(XenError::invalid(format!("remeshing '{}' needs a voxel size above 0", m.name))); } let Some((lo, hi)) = m.bounds() else { return Ok(m.clone()) }; if m.faces_len() == 0 { return Ok(empty(m)); } let h = o.cell;
    // Inside and outside need a closed surface: holes are filled first.
    let open = |m: &Mesh| m.edge_corners().iter().filter(|e| e.1 % 2 == 1).count(); let filled; let m = if open(m) == 0 { m } else { let mut f = m.clone(); xen_mesh::ops::fill_holes(&mut f, 0)?; let n = open(&f); if n > 0 { return Err(XenError::invalid(format!("remeshing '{}' needs a closed surface: {n} open edges could not be filled; close it or give it thickness (SOLIDIFY) first", m.name))); } filled = f; &filled };
    let far = (lo.as_dvec3() - o.origin).abs().max((hi.as_dvec3() - o.origin).abs()).max_element() / h; if far > (BIAS - 4) as f64 { return Err(XenError::invalid(format!("remeshing '{}' with cells of {h} makes over a million of them a side; use larger ones", m.name))); }
    // Grid points within one cell of the surface; only there can its sign change.
    let tris = m.loop_tris(); let p = |c: u32| (m.positions[m.corner_vert[c as usize] as usize].as_dvec3() - o.origin) / h;
    let guess: f64 = tris.par_iter().map(|t| { let q = t.corners.map(p); (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5 * 4.0 + 8.0 }).sum(); if guess > 6e8 { return Err(XenError::invalid(format!("remeshing '{}' with cells of {h} needs about {:.0} million samples; use larger ones", m.name, guess / 1e6))); }
    let mut keys: Vec<u64> = tris.par_iter().with_min_len(256).fold(Vec::new, |mut v, t| {
        let q = t.corners.map(p); let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero(); let (a, b) = (q[0].min(q[1]).min(q[2]) - 1.02, q[0].max(q[1]).max(q[2]) + 1.02); let w = if n.x.abs() >= n.y.abs() && n.x.abs() >= n.z.abs() { 0 } else if n.y.abs() >= n.z.abs() { 1 } else { 2 }; let (x, y) = ((w + 1) % 3, (w + 2) % 3);
        for i in a[x].ceil() as i64..=b[x].floor() as i64 { for j in a[y].ceil() as i64..=b[y].floor() as i64 {
            // Along the third axis, the stretch within a cell of the triangle's plane.
            let (mut s, mut e) = (a[w], b[w]); if n[w].abs() > 1e-9 { let c = (n.dot(q[0]) - n[x] * i as f64 - n[y] * j as f64) / n[w]; let r = 1.02 / n[w].abs(); s = s.max(c - r); e = e.min(c + r); }
            for k in s.ceil() as i64..=e.floor() as i64 { let mut g = [0; 3]; g[x] = i; g[y] = j; g[w] = k; v.push(key(g)); }
        } } v
    }).reduce(Vec::new, |mut a, mut b| { if a.len() < b.len() { std::mem::swap(&mut a, &mut b); } a.append(&mut b); a });
    keys.par_sort_unstable(); keys.dedup(); let at = |i: [i64; 3]| o.origin + DVec3::new(i[0] as f64, i[1] as f64, i[2] as f64) * h;
    let bvh = Bvh::new(m); // Distances, inside below 0. What lies on the surface counts as inside in voxel mode, as in a level set, and else as outside.
    let dist: Vec<f32> = keys.par_iter().with_min_len(256).map(|&k| { let q = at(cell_of(k)).as_vec3(); let d = bvh.nearest(q, (h * 1.8) as f32).map_or((h * 1.8) as f32, |x| x.distance); if d <= (h * 1e-5) as f32 { if o.mode == Mode::Voxel { -1e-9 } else { 0.0 } } else if bvh.winding(q) > 0.5 { -d } else { d } }).collect();
    let find = |i: [i64; 3]| keys.binary_search(&key(i)).ok(); let table = sheets();
    // Each grid edge that crosses the surface: its lower point, its axis, whether that point is inside, where it crosses.
    struct Cross { at: [i64; 3], axis: u8, inside: bool, p: DVec3, n: DVec3 }
    let crossings: Vec<Cross> = (0..keys.len()).into_par_iter().with_min_len(1024).flat_map_iter(|i| {
        let c = cell_of(keys[i]); let bvh = &bvh; let dist = &dist; (0..3u8).filter_map(move |a| {
            let mut d = c; d[a as usize] += 1; let j = find(d)?; let (x, y) = (dist[i], dist[j]); if (x < 0.0) == (y < 0.0) { return None; } let (s, e) = (at(c), at(d)); let mut q = s.lerp(e, (x / (x - y)) as f64); let mut n = DVec3::ZERO;
            if o.mode != Mode::Voxel {
                // The edge itself against the faces, from its outer end.
                let (from, to) = if x < 0.0 { (e, s) } else { (s, e) }; let dir = (to - from) / h; if let Some(t) = bvh.ray_cast(from.as_vec3(), dir.as_vec3(), (h * 1.0001) as f32) { q = from + dir * t.distance as f64; }
                if o.mode == Mode::Sharp && let Some(t) = bvh.nearest(q.as_vec3(), f32::INFINITY) { n = t.normal.as_dvec3(); }
            }
            Some(Cross { at: c, axis: a, inside: x < 0.0, p: q, n })
        })
    }).collect();
    // Every crossing belongs to the four cells around its edge.
    let around = |c: &Cross| -> [([i64; 3], u8); 4] { let a = c.axis as usize; let (u, v) = ((a + 1) % 3, (a + 2) % 3); [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(i, j)| { let mut q = c.at; q[u] -= i; q[v] -= j; let low = (i as u8) << u | (j as u8) << v; let e = EDGES.iter().position(|e| *e == [low, low | 1 << a]).unwrap_or(0) as u8; (q, e) }) };
    let mut uses: Vec<(u64, u8, u32)> = crossings.par_iter().enumerate().with_min_len(1024).flat_map_iter(|(i, c)| around(c).map(|(q, e)| (key(q), e, i as u32))).collect(); uses.par_sort_unstable();
    let mut starts = vec![]; for i in 0..uses.len() { if i == 0 || uses[i].0 != uses[i - 1].0 { starts.push(i); } } starts.push(uses.len());
    // The vertices of each cell, and which of them each of its crossings took.
    let cells: Vec<(Vec<DVec3>, [u8; 12])> = starts.par_windows(2).with_min_len(256).map(|w| {
        let l = &uses[w[0]..w[1]]; let c = cell_of(l[0].0); let mut s = 0u32; for k in 0..8 { if find([c[0] + (k & 1), c[1] + (k >> 1 & 1), c[2] + (k >> 2)]).is_some_and(|i| dist[i] < 0.0) { s |= 1 << k; } }
        // Corners off the band have no sample; those joined to an inside corner by an edge that is not crossed are inside too.
        let mut cut = [false; 12]; for x in l { cut[x.1 as usize] = true; let q = &crossings[x.2 as usize]; let e = EDGES[x.1 as usize]; s |= 1 << e[if q.inside { 0 } else { 1 }]; s &= !(1 << e[if q.inside { 1 } else { 0 }]); }
        for _ in 0..3 { for (i, e) in EDGES.iter().enumerate() { if !cut[i] && (s >> e[0] & 1) != (s >> e[1] & 1) { s |= 1 << e[0] | 1 << e[1]; } } }
        let id = table[s as usize]; let n = id.iter().filter(|x| **x != 255).max().map_or(1, |x| *x as usize + 1);
        let v = (0..n as u8).map(|k| {
            let q: Vec<&Cross> = l.iter().filter(|x| id[x.1 as usize] == k || n == 1).map(|x| &crossings[x.2 as usize]).collect(); let mid = q.iter().map(|x| x.p).sum::<DVec3>() / q.len().max(1) as f64; let half = at(c) + DVec3::splat(h * 0.5);
            match o.mode { _ if q.is_empty() => half, Mode::Blocks => half, Mode::Sharp => meet(&q.iter().map(|x| (x.p, x.n)).collect::<Vec<_>>(), mid, o.sharpness).clamp(at(c) - h * 0.5, at(c) + h * 1.5), _ => mid }
        }).collect(); (v, id)
    }).collect();
    let mut first = Vec::with_capacity(cells.len()); let mut positions: Vec<Vec3> = vec![]; for c in &cells { first.push(positions.len() as u32); positions.extend(c.0.iter().map(|p| p.as_vec3())); }
    let index: HashMap<u64, u32> = starts.windows(2).enumerate().map(|(i, w)| (uses[w[0]].0, i as u32)).collect();
    let mut faces: Vec<[u32; 4]> = crossings.par_iter().with_min_len(1024).map(|c| { let mut q = around(c).map(|(k, e)| { let i = index[&key(k)] as usize; let s = cells[i].1[e as usize]; first[i] + if s == 255 || s as usize >= cells[i].0.len() { 0 } else { s as u32 } }); if !c.inside { q.reverse(); } q }).collect();
    if let Some(share) = o.parts { faces = largest(faces, positions.len(), share); }
    // Only what faces use.
    let mut to = vec![u32::MAX; positions.len()]; for f in &faces { for &v in f { to[v as usize] = 0; } } let mut k = 0; positions = positions.into_iter().enumerate().filter_map(|(i, p)| (to[i] == 0).then(|| { to[i] = k; k += 1; p })).collect();
    let mut r = Mesh { positions, corner_vert: faces.iter().flatten().map(|v| to[*v as usize]).collect(), face_offsets: (0..=faces.len() as u32).map(|i| i * 4).collect(), ..empty(m) }; r.rebuild_edges();
    if !o.smooth && r.faces_len() > 0 { r.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; r.faces_len()]))?; } Ok(r)
}
/// The point nearest to all planes, from the middle of their points only in directions the normals really span.
fn meet(q: &[(DVec3, DVec3)], mid: DVec3, sharpness: f64) -> DVec3 {
    let mut a = DMat3::ZERO; let mut b = DVec3::ZERO; for (p, n) in q { a += DMat3::from_cols(*n * n.x, *n * n.y, *n * n.z); b += *n * n.dot(*p - mid); } let (w, v) = eigen(a); let top = w.max_element(); let least = top * 0.1 / sharpness.clamp(1e-3, 1e3);
    let mut x = mid; for i in 0..3 { if w[i] > least.max(1e-9) { let d = v.col(i); x += d * (d.dot(b) / w[i]); } } x
}
/// Eigenvalues and vectors of a symmetric matrix, by Jacobi's rotations.
fn eigen(mut a: DMat3) -> (DVec3, DMat3) {
    let mut v = DMat3::IDENTITY;
    for _ in 0..12 { let mut off = 0.0; for (p, q) in [(0, 1), (0, 2), (1, 2)] { let x = a.col(q)[p]; off += x.abs(); if x.abs() < 1e-15 { continue; } let t = 0.5 * (2.0 * x).atan2(a.col(q)[q] - a.col(p)[p]); let (s, c) = t.sin_cos(); let mut r = DMat3::IDENTITY; r.col_mut(p)[p] = c; r.col_mut(q)[q] = c; r.col_mut(q)[p] = s; r.col_mut(p)[q] = -s; a = r.transpose() * a * r; v *= r; } if off < 1e-14 { break; } }
    (DVec3::new(a.x_axis.x, a.y_axis.y, a.z_axis.z), v)
}
fn largest(faces: Vec<[u32; 4]>, n: usize, share: f64) -> Vec<[u32; 4]> {
    let mut t: Vec<u32> = (0..n as u32).collect(); fn root(t: &mut [u32], mut v: u32) -> u32 { while t[v as usize] != v { t[v as usize] = t[t[v as usize] as usize]; v = t[v as usize]; } v }
    for f in &faces { let a = root(&mut t, f[0]); for &v in &f[1..] { let b = root(&mut t, v); let a = root(&mut t, a); t[a.max(b) as usize] = a.min(b); } } let mut size = vec![0u32; n]; let of: Vec<u32> = faces.iter().map(|f| root(&mut t, f[0])).collect(); for &r in &of { size[r as usize] += 1; }
    let top = size.iter().copied().max().unwrap_or(0) as f64; faces.into_iter().zip(of).filter(|(_, r)| size[*r as usize] as f64 >= top * share).map(|x| x.0).collect()
}
