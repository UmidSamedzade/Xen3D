//! Smart project and the cube, cylinder and sphere projections.
use crate::common;
use crate::geom;
use crate::pack::pack_core;
use crate::*;
use rayon::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use xen_core::{DVec2, Mesh, Result, Vec2, Vec3, XenError};

fn selection_centre(m: &Mesh, faces: Option<&[bool]>) -> Vec3 {
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for f in 0..m.faces_len() {
        if faces.is_some_and(|s| !s[f]) { continue; }
        for &v in m.face_verts(f) { lo = lo.min(m.positions[v as usize]); hi = hi.max(m.positions[v as usize]); }
    }
    if lo.x <= hi.x { (lo + hi) * 0.5 } else { Vec3::ZERO }
}

/// Aspect, clipping and fitting shared by the projections.
fn finish(uvs: &mut [Vec2], corners: &[usize], opt: &ProjectOptions) {
    if opt.aspect != 1.0 { for &c in corners { uvs[c].y = 0.5 + (uvs[c].y - 0.5) * opt.aspect; } }
    if opt.scale_to_bounds && !corners.is_empty() {
        let (lo, hi) = geom::bounds(corners.iter().map(|&c| uvs[c]));
        let size = (hi - lo).max(Vec2::splat(1e-12));
        for &c in corners { uvs[c] = (uvs[c] - lo) / size; }
    }
    if opt.clip_to_bounds { for &c in corners { uvs[c] = uvs[c].clamp(Vec2::ZERO, Vec2::ONE); } }
}

fn project(m: &mut Mesh, faces: Option<&[bool]>, opt: &ProjectOptions, mut face_uv: impl FnMut(&Mesh, usize, &mut [Vec2])) -> Result<()> {
    common::check_faces(m, faces)?;
    let name = common::ensure_uv(m)?;
    let mut uvs = common::read_uv(m, &name);
    let mut corners = vec![];
    for f in 0..m.faces_len() {
        if faces.is_some_and(|s| !s[f]) { continue; }
        let r = m.face(f);
        face_uv(m, f, &mut uvs[r.clone()]);
        corners.extend(r);
    }
    finish(&mut uvs, &corners, opt);
    m.set_uv(&name, uvs)
}

/// Box projection along each face's dominant axis. No face is mirrored.
pub fn cube_project(m: &mut Mesh, faces: Option<&[bool]>, opt: &ProjectOptions) -> Result<()> {
    if !(opt.cube_size != 0.0 && opt.cube_size.is_finite()) { return Err(XenError::invalid("cube_size must not be 0")); }
    let centre = selection_centre(m, faces);
    project(m, faces, opt, |m, f, out| {
        let n = m.face_normal(f);
        let a = n.abs();
        let axis = if a.z >= a.x && a.z >= a.y { 2 } else if a.y >= a.x { 1 } else { 0 };
        // u runs to the viewer's right when looking at the face from outside.
        let (u, v, mut sign) = match axis {
            0 => (1, 2, n.x.signum()),
            1 => (0, 2, -n.y.signum()),
            _ => (0, 1, n.z.signum()),
        };
        if opt.blender_compatible { sign = 1.0; }
        for (o, &i) in out.iter_mut().zip(m.face_verts(f)) {
            let p = (m.positions[i as usize] - centre) / opt.cube_size;
            *o = Vec2::new(0.5 + sign * p[u], 0.5 + p[v]);
        }
    })
}

/// u is the angle about the projection's Z axis; faces that cross the back are kept whole.
fn round_project(m: &mut Mesh, faces: Option<&[bool]>, opt: &ProjectOptions, v_of: impl Fn(Vec3) -> f32) -> Result<()> {
    let centre = selection_centre(m, faces);
    project(m, faces, opt, |m, f, out| {
        let pts: Vec<Vec3> = m.face_verts(f).iter().map(|&i| opt.matrix.transform_vector3(m.positions[i as usize] - centre)).collect();
        let pole: Vec<bool> = pts.iter().map(|p| p.x.hypot(p.y) <= 1e-6 * p.length().max(1e-6)).collect();
        let mut u: Vec<f32> = pts.iter().map(|p| (0.25 + p.y.atan2(p.x) / TAU).rem_euclid(1.0)).collect();
        // A face around the axis has every angle; it cannot be made continuous.
        let turn: f32 = (0..pts.len()).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % pts.len()]); (a.x * b.y - a.y * b.x).atan2(a.x * b.x + a.y * b.y) }).sum();
        if !opt.preserve_seam && turn.abs() < PI {
            if let Some(first) = (0..u.len()).find(|&i| !pole[i]) {
                let base = u[first];
                for i in 0..u.len() { u[i] -= (u[i] - base).round(); }
            }
        }
        if opt.pole == Pole::Fan {
            let n = pts.len();
            for i in 0..n {
                if !pole[i] { continue; }
                let near: Vec<f32> = [(i + n - 1) % n, (i + 1) % n].into_iter().filter(|&j| !pole[j]).map(|j| u[j]).collect();
                if !near.is_empty() { u[i] = near.iter().sum::<f32>() / near.len() as f32; }
            }
        }
        for ((o, p), u) in out.iter_mut().zip(&pts).zip(u) { *o = Vec2::new(u, v_of(*p)); }
    })
}

pub fn cylinder_project(m: &mut Mesh, faces: Option<&[bool]>, opt: &ProjectOptions) -> Result<()> {
    if !(opt.radius > 0.0 && opt.radius.is_finite()) { return Err(XenError::invalid("radius must be positive")); }
    round_project(m, faces, opt, |p| 0.5 + p.z / (2.0 * opt.radius))
}

pub fn sphere_project(m: &mut Mesh, faces: Option<&[bool]>, opt: &ProjectOptions) -> Result<()> {
    round_project(m, faces, opt, |p| {
        let l = p.length();
        if l > 0.0 { 1.0 - (p.z / l).clamp(-1.0, 1.0).acos() / PI } else { 0.5 }
    })
}

/// Projection directions for smart project: clusters of face normals until every face is within the limit of one.
fn directions(normals: &[Vec3], areas: &[f32], order: &[u32], limit: f32, area_weight: f32) -> Vec<Vec3> {
    let cluster = (limit * 0.5).cos();
    let outside = limit.cos();
    let mut free: Vec<u32> = order.to_vec();
    let mut dirs: Vec<Vec3> = vec![];
    // Largest dot of each face with any direction so far.
    let mut near = vec![-2.0f32; normals.len()];
    let mut seed = free.iter().copied().reduce(|a, b| if areas[b as usize] > areas[a as usize] { b } else { a });
    while let Some(s) = seed {
        let axis = normals[s as usize];
        let mut sum = Vec3::ZERO;
        free.retain(|&f| {
            if normals[f as usize].dot(axis) > cluster || f == s {
                sum += normals[f as usize] * (1.0 + (areas[f as usize] - 1.0) * area_weight);
                false
            } else {
                true
            }
        });
        let dir = sum.try_normalize().unwrap_or(axis);
        dirs.push(dir);
        // Next: the face furthest from every direction, if it is past the limit.
        let mut worst = (outside, None);
        for &f in &free {
            let n = &mut near[f as usize];
            *n = n.max(normals[f as usize].dot(dir));
            if *n < worst.0 { worst = (*n, Some(f)); }
        }
        seed = worst.1;
    }
    dirs
}

/// Triangles of each face in UV space, stored flat.
pub(crate) struct FaceTris<'a> { uvs: &'a [Vec2], start: Vec<u32>, tris: Vec<[DVec2; 3]> }
impl<'a> FaceTris<'a> {
    pub(crate) fn new(m: &Mesh, uvs: &'a [Vec2]) -> Self {
        let list = m.loop_tris();
        let mut start = vec![0u32; m.faces_len() + 1];
        for t in &list { start[t.face as usize + 1] += 1; }
        for f in 0..m.faces_len() { start[f + 1] += start[f]; }
        FaceTris { uvs, start, tris: list.iter().map(|t| t.corners.map(|c| uvs[c as usize].as_dvec2())).collect() }
    }
    pub(crate) fn of(&self, f: u32) -> &[[DVec2; 3]] { &self.tris[self.start[f as usize] as usize..self.start[f as usize + 1] as usize] }
}

/// The pairs of faces of an island whose triangles overlap, using a uniform grid filled by counting.
fn folds(t: &FaceTris, isl: &[u32]) -> Vec<(u32, u32)> {
    if isl.len() < 2 { return vec![]; }
    let tris: Vec<(u32, &[DVec2; 3], DVec2, DVec2)> = isl.iter().flat_map(|&f| t.of(f).iter().map(move |p| (f, p, p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2])))).collect();
    let (lo, hi) = tris.iter().fold((DVec2::MAX, DVec2::MIN), |a, t| (a.0.min(t.2), a.1.max(t.3)));
    let side = ((tris.len() as f64).sqrt() as usize).clamp(1, 1024);
    let cell = ((hi - lo) / side as f64).max(DVec2::splat(1e-12));
    let at = |p: DVec2| { let q = (p - lo) / cell; (((q.x as usize).min(side - 1)), (q.y as usize).min(side - 1)) };
    let mut count = vec![0u32; side * side + 1];
    for t in &tris { let (a, b) = (at(t.2), at(t.3)); for y in a.1..=b.1 { for x in a.0..=b.0 { count[y * side + x + 1] += 1; } } }
    for i in 0..side * side { count[i + 1] += count[i]; }
    let mut list = vec![0u32; count[side * side] as usize];
    let mut fill = count.clone();
    for (i, t) in tris.iter().enumerate() { let (a, b) = (at(t.2), at(t.3)); for y in a.1..=b.1 { for x in a.0..=b.0 { let c = &mut fill[y * side + x]; list[*c as usize] = i as u32; *c += 1; } } }
    let eps = 1e-9 * cell.max_element();
    let mut out = vec![];
    for y in 0..side {
        for x in 0..side {
            let c = &list[count[y * side + x] as usize..count[y * side + x + 1] as usize];
            for (k, &i) in c.iter().enumerate() {
                let p = &tris[i as usize];
                for &j in &c[k + 1..] {
                    let q = &tris[j as usize];
                    if p.0 == q.0 || q.2.x >= p.3.x || p.2.x >= q.3.x || q.2.y >= p.3.y || p.2.y >= q.3.y { continue; }
                    // Test a pair once, in the first cell both reach.
                    if at(p.2.max(q.2)) == (x, y) && geom::tris_overlap(p.1, q.1, eps) { out.push((p.0.min(q.0), p.0.max(q.0))); }
                }
            }
        }
    }
    out
}

/// Splits islands that fold over themselves, so no two faces share UV space. Islands keep their lowest-face order.
pub(crate) fn unfold(m: &Mesh, uvs: &[Vec2], islands: Vec<Vec<u32>>) -> Vec<Vec<u32>> {
    let t = FaceTris::new(m, uvs);
    let split = |isl: Vec<u32>| split_island(m, &t, isl);
    let out: Vec<Vec<Vec<u32>>> = if t.tris.len() < 4_000 { islands.into_iter().map(split).collect() } else { islands.into_par_iter().map(split).collect() };
    let mut out: Vec<Vec<u32>> = out.into_iter().flatten().collect();
    out.sort_by_key(|i| i[0]);
    out
}

/// The island in pieces that do not overlap themselves (itself, when it already does not).
pub(crate) fn split_island(m: &Mesh, t: &FaceTris, isl: Vec<u32>) -> Vec<Vec<u32>> {
    let pairs = folds(t, &isl);
    if pairs.is_empty() { vec![isl] } else { split_folded(m, t.uvs, isl, pairs) }
}

/// Grows pieces across edges whose UVs meet, taking a face only when it overlaps nothing already in the piece.
fn split_folded(m: &Mesh, uvs: &[Vec2], isl: Vec<u32>, pairs: Vec<(u32, u32)>) -> Vec<Vec<u32>> {
    let mut clash: Vec<(u32, u32)> = pairs.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).collect();
    clash.sort_unstable();
    clash.dedup();
    // (edge, face, corner)
    let mut edges: Vec<(u32, u32, u32)> = isl.iter().flat_map(|&f| m.face(f as usize).map(move |c| (m.corner_edge[c], f, c as u32))).collect();
    edges.sort_unstable();
    let range = |list: &[(u32, u32)], key: u32| { let a = list.partition_point(|x| x.0 < key); a..a + list[a..].partition_point(|x| x.0 == key) };
    // The UVs of the edge leaving corner `c` of face `f`, by mesh vertex.
    let ends = |f: u32, c: usize| {
        let n = common::next_corner(m, f as usize, c);
        let (a, b) = ((m.corner_vert[c], uvs[c]), (m.corner_vert[n], uvs[n]));
        if a.0 < b.0 { (a.1, b.1) } else { (b.1, a.1) }
    };
    // Position of each face in the island, to keep state in flat vectors.
    let index = |f: u32| isl.binary_search(&f).unwrap_or(0);
    let mut taken = vec![false; isl.len()];
    let mut banned = vec![0u32; isl.len()];
    let mut pieces = vec![];
    for &seed in &isl {
        if taken[index(seed)] { continue; }
        let round = pieces.len() as u32 + 1;
        let mut piece = vec![];
        let mut queue = VecDeque::from([seed]);
        taken[index(seed)] = true;
        while let Some(f) = queue.pop_front() {
            if banned[index(f)] == round { taken[index(f)] = false; continue; }
            piece.push(f);
            for k in range(&clash, f) { banned[index(clash[k].1)] = round; }
            for c in m.face(f as usize) {
                let e = m.corner_edge[c];
                let from = edges.partition_point(|x| x.0 < e);
                for &(_, g, d) in edges[from..].iter().take_while(|x| x.0 == e) {
                    let i = index(g);
                    if g == f || taken[i] || banned[i] == round { continue; }
                    let (p, q) = (ends(f, c), ends(g, d as usize));
                    if (p.0 - q.0).abs().max_element() <= 1e-6 && (p.1 - q.1).abs().max_element() <= 1e-6 { taken[i] = true; queue.push_back(g); }
                }
            }
        }
        piece.sort_unstable();
        pieces.push(piece);
    }
    pieces
}

/// Splits the surface into groups of similar normals, projects each flat and packs them.
pub fn smart_project(m: &mut Mesh, faces: Option<&[bool]>, opt: &SmartProjectOptions) -> Result<PackReport> {
    common::check_faces(m, faces)?;
    if !(opt.angle_limit > 0.0 && opt.angle_limit <= PI) { return Err(XenError::invalid(format!("angle_limit is {} radians; it must be in (0, pi]", opt.angle_limit))); }
    if !(opt.aspect > 0.0 && opt.aspect.is_finite()) { return Err(XenError::invalid("aspect must be positive")); }
    let name = common::ensure_uv(m)?;
    let mut uvs = common::read_uv(m, &name);
    let normals = m.face_normals();
    let areas: Vec<f32> = (0..m.faces_len()).into_par_iter().with_min_len(4096).map(|f| m.face_area(f) as f32).collect();
    let order: Vec<u32> = (0..m.faces_len() as u32).filter(|&f| faces.is_none_or(|s| s[f as usize])).collect();
    if order.is_empty() { return Ok(PackReport::default()); }
    // Faces without area have no direction of their own; they do not start or steer groups.
    let solid: Vec<u32> = order.iter().copied().filter(|&f| normals[f as usize] != Vec3::ZERO).collect();
    let mut dirs = directions(&normals, &areas, &solid, opt.angle_limit, opt.area_weight.clamp(0.0, 1.0));
    if dirs.is_empty() { dirs.push(Vec3::Z); }
    let group: Vec<u32> = normals.par_iter().with_min_len(4096).map(|n| (0..dirs.len()).max_by(|&a, &b| n.dot(dirs[a]).total_cmp(&n.dot(dirs[b])).then(b.cmp(&a))).unwrap_or(0) as u32).collect();
    let cf = m.corner_faces();
    let seam = m.bools("uv_seam", xen_core::Domain::Edge);
    let islands = common::components(m, faces, |e, a, b| group[cf[a[0]] as usize] == group[cf[b[0]] as usize] && !seam.is_some_and(|s| s[e]));
    let bases: Vec<(Vec3, Vec3)> = dirs.iter().map(|&d| {
        // Up is world Z seen on the plane, or Y for faces looking along Z.
        let up = if d.z.abs() > 0.999 { Vec3::Y } else { Vec3::Z };
        let right = up.cross(d).normalize();
        (right, d.cross(right))
    }).collect();
    for isl in &islands {
        let (right, up) = bases[group[isl[0] as usize] as usize];
        let start = m.positions[m.face_verts(isl[0] as usize)[0] as usize];
        for &f in isl {
            for c in m.face(f as usize) {
                let p = m.positions[m.corner_vert[c] as usize] - start;
                uvs[c] = Vec2::new(p.dot(right), p.dot(up));
            }
        }
    }
    let islands = unfold(m, &uvs, islands);
    m.set_uv(&name, uvs)?;
    let pack = PackOptions {
        margin: opt.island_margin,
        margin_method: opt.margin_method,
        rotate_method: opt.rotate_method,
        target: Target::Region { min: Vec2::ZERO, max: Vec2::new(opt.aspect, 1.0) },
        faces: faces.map(|f| f.to_vec()),
        quality: opt.quality,
        ..Default::default()
    };
    let report = pack_core(&mut [PackMesh { mesh: m, matrix: Mat4::IDENTITY, faces: None }], &pack, Some(islands.clone()))?;
    let mut uvs = common::read_uv(m, &name);
    let corners: Vec<usize> = islands.iter().flatten().flat_map(|&f| m.face(f as usize)).collect();
    for &c in &corners { uvs[c].x /= opt.aspect; }
    if opt.scale_to_bounds {
        let (lo, hi) = geom::bounds(corners.iter().map(|&c| uvs[c]));
        let size = (hi - lo).max(Vec2::splat(1e-12));
        for &c in &corners { uvs[c] = (uvs[c] - lo) / size; }
    }
    m.set_uv(&name, uvs)?;
    Ok(report)
}
