//! Smart project and the cube, cylinder and sphere projections.
use crate::common;
use crate::geom;
use crate::pack::pack_core;
use crate::*;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};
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
        let (u, v, sign) = match axis {
            0 => (1, 2, n.x.signum()),
            1 => (0, 2, -n.y.signum()),
            _ => (0, 1, n.z.signum()),
        };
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
    let mut seed = free.first().copied();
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
        for &f in &free { near[f as usize] = near[f as usize].max(normals[f as usize].dot(dir)); }
        // Next: the face furthest from every direction, if it is past the limit.
        seed = free.iter().copied().filter(|&f| near[f as usize] < outside).min_by(|&a, &b| near[a as usize].total_cmp(&near[b as usize]).then(a.cmp(&b)));
    }
    dirs
}

/// Splits islands whose projection folds over itself, so no two faces share UV space.
fn unfold(m: &Mesh, uvs: &[Vec2], islands: Vec<Vec<u32>>) -> Vec<Vec<u32>> {
    let mut tris: Vec<Vec<[DVec2; 3]>> = vec![vec![]; m.faces_len()];
    for t in m.loop_tris() { tris[t.face as usize].push(t.corners.map(|c| uvs[c as usize].as_dvec2())); }
    let out: Vec<Vec<Vec<u32>>> = islands.into_par_iter().map(|isl| split_folded(m, &tris, isl)).collect();
    let mut out: Vec<Vec<u32>> = out.into_iter().flatten().collect();
    out.sort_by_key(|i| i[0]);
    out
}

fn split_folded(m: &Mesh, tris: &[Vec<[DVec2; 3]>], isl: Vec<u32>) -> Vec<Vec<u32>> {
    let (mut lo, mut hi, mut size, mut n) = (DVec2::MAX, DVec2::MIN, 0.0, 0);
    for t in isl.iter().flat_map(|&f| &tris[f as usize]) {
        let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        (lo, hi, size, n) = (lo.min(a), hi.max(b), size + (b - a).max_element(), n + 1);
    }
    if n < 2 { return vec![isl]; }
    let cell = (size / n as f64).max((hi - lo).max_element() / 512.0).max(1e-12);
    let cells = |f: u32| tris[f as usize].iter().map(move |t| {
        let (a, b) = ((t[0].min(t[1]).min(t[2]) - lo) / cell, (t[0].max(t[1]).max(t[2]) - lo) / cell);
        (t, (a.x as i32, a.y as i32), (b.x as i32, b.y as i32))
    });
    // Grow pieces across edges, taking a face only when it lies clear of the piece so far.
    let edge_faces = {
        let mut map: HashMap<u32, Vec<u32>> = HashMap::new();
        for &f in &isl { for c in m.face(f as usize) { map.entry(m.corner_edge[c]).or_default().push(f); } }
        map
    };
    let mut left: HashSet<u32> = isl.iter().copied().collect();
    let mut pieces = vec![];
    for &seed in &isl {
        if !left.remove(&seed) { continue; }
        let mut grid: HashMap<(i32, i32), Vec<&[DVec2; 3]>> = HashMap::new();
        let mut piece = vec![];
        let mut queue = VecDeque::from([seed]);
        while let Some(f) = queue.pop_front() {
            let clear = cells(f).all(|(t, a, b)| (a.1..=b.1).all(|y| (a.0..=b.0).all(|x| grid.get(&(x, y)).is_none_or(|l| l.iter().all(|o| !geom::tris_overlap(t, o, 1e-9 * cell))))));
            if !clear && f != seed { left.insert(f); continue; }
            piece.push(f);
            for (t, a, b) in cells(f) { for y in a.1..=b.1 { for x in a.0..=b.0 { grid.entry((x, y)).or_default().push(t); } } }
            for c in m.face(f as usize) {
                for &g in &edge_faces[&m.corner_edge[c]] { if left.remove(&g) { queue.push_back(g); } }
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
    let areas: Vec<f32> = (0..m.faces_len()).map(|f| m.face_area(f) as f32).collect();
    let mut order: Vec<u32> = (0..m.faces_len() as u32).filter(|&f| faces.is_none_or(|s| s[f as usize])).collect();
    if order.is_empty() { return Ok(PackReport::default()); }
    order.sort_by(|&a, &b| areas[b as usize].total_cmp(&areas[a as usize]).then(a.cmp(&b)));
    // Faces without area have no direction of their own; they do not start or steer groups.
    let solid: Vec<u32> = order.iter().copied().filter(|&f| normals[f as usize] != Vec3::ZERO).collect();
    let mut dirs = directions(&normals, &areas, &solid, opt.angle_limit, opt.area_weight.clamp(0.0, 1.0));
    if dirs.is_empty() { dirs.push(Vec3::Z); }
    let group: Vec<u32> = normals.iter().map(|n| (0..dirs.len()).max_by(|&a, &b| n.dot(dirs[a]).total_cmp(&n.dot(dirs[b])).then(b.cmp(&a))).unwrap_or(0) as u32).collect();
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
