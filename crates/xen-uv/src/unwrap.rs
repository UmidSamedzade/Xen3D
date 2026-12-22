//! Unwrap, minimize stretch, average island scale and seams from islands.
use crate::common::{self, root, unite};
use crate::flatten::{self, Patch};
use crate::geom;
use crate::pack::pack_core;
use crate::*;
use rayon::prelude::*;
use std::collections::{BinaryHeap, HashMap};
use xen_core::{AttrData, DVec2, DVec3, Domain, Mesh, Result, Vec2, XenError};

/// A chart as a local mesh, with the corners behind it.
struct Chart {
    patch: Patch,
    /// (mesh corner, patch vertex)
    corners: Vec<(u32, u32)>,
}

struct Topology<'a> {
    m: &'a Mesh,
    faces_on_edge: Vec<u32>,
    tris_of: Vec<Vec<[u32; 3]>>,
}

impl<'a> Topology<'a> {
    fn new(m: &'a Mesh) -> Self {
        let faces_on_edge = m.edge_corners().into_iter().map(|e| e.1).collect();
        let mut tris_of: Vec<Vec<[u32; 3]>> = vec![vec![]; m.faces_len()];
        for t in m.loop_tris() { tris_of[t.face as usize].push(t.corners); }
        Topology { m, faces_on_edge, tris_of }
    }

    /// The patch of some faces, its vertices split wherever `joined` says the surface is cut.
    fn chart(&self, faces: &[u32], joined: &dyn Fn(usize, [usize; 2], [usize; 2]) -> bool) -> Chart {
        let m = self.m;
        let mut local: HashMap<u32, u32> = HashMap::new();
        let mut corners: Vec<u32> = vec![];
        for &f in faces { for c in m.face(f as usize) { local.insert(c as u32, corners.len() as u32); corners.push(c as u32); } }
        let mut parent: Vec<u32> = (0..corners.len() as u32).collect();
        let mut first: HashMap<u32, (usize, usize)> = HashMap::new();
        for &f in faces {
            let f = f as usize;
            for c in m.face(f) {
                let e = m.corner_edge[c];
                let n = common::next_corner(m, f, c);
                let Some(&(a, an)) = first.get(&e) else { first.insert(e, (c, n)); continue };
                // Opposite windings only: a flipped neighbour has to be a cut.
                if m.corner_vert[a] != m.corner_vert[n] || !joined(e as usize, [a, an], [n, c]) { continue; }
                unite(&mut parent, local[&(a as u32)], local[&(n as u32)]);
                unite(&mut parent, local[&(an as u32)], local[&(c as u32)]);
            }
        }
        let mut id = vec![u32::MAX; corners.len()];
        let mut patch = Patch::default();
        let mut map = Vec::with_capacity(corners.len());
        for (k, &c) in corners.iter().enumerate() {
            let r = root(&mut parent, k as u32) as usize;
            if id[r] == u32::MAX { id[r] = patch.pos.len() as u32; patch.pos.push(m.positions[m.corner_vert[c as usize] as usize].as_dvec3()); }
            map.push((c, id[r]));
        }
        let of: HashMap<u32, u32> = map.iter().copied().collect();
        for &f in faces { for t in &self.tris_of[f as usize] { patch.tris.push(t.map(|c| of[&c])); } }
        Chart { patch, corners: map }
    }
}

/// Edges along the shortest path between two far apart vertices, to open a closed surface.
fn cut_path(m: &Mesh, faces: &[u32]) -> Vec<u32> {
    let mut adj: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    let mut edges: Vec<u32> = faces.iter().flat_map(|&f| m.face(f as usize).map(|c| m.corner_edge[c])).collect();
    edges.sort_unstable();
    edges.dedup();
    for &e in &edges { let [a, b] = m.edges[e as usize]; adj.entry(a).or_default().push((b, e)); adj.entry(b).or_default().push((a, e)); }
    let Some(&start) = adj.keys().min() else { return vec![] };
    let run = |from: u32| -> (u32, HashMap<u32, (u32, u32)>) {
        let mut dist: HashMap<u32, f64> = HashMap::from([(from, 0.0)]);
        let mut prev: HashMap<u32, (u32, u32)> = HashMap::new();
        let mut heap = BinaryHeap::from([(std::cmp::Reverse(0u64), from)]);
        let mut far = (0.0, from);
        while let Some((std::cmp::Reverse(d), v)) = heap.pop() {
            let d = f64::from_bits(d);
            if d > dist[&v] { continue; }
            if d > far.0 || (d == far.0 && v < far.1) { far = (d, v); }
            for &(w, e) in &adj[&v] {
                let next = d + m.positions[v as usize].distance(m.positions[w as usize]) as f64;
                if dist.get(&w).is_none_or(|&x| next < x) { dist.insert(w, next); prev.insert(w, (v, e)); heap.push((std::cmp::Reverse(next.to_bits()), w)); }
            }
        }
        (far.1, prev)
    };
    let (a, _) = run(start);
    let (mut b, prev) = run(a);
    let mut path = vec![];
    while b != a { let Some(&(p, e)) = prev.get(&b) else { break }; path.push(e); b = p; }
    path
}

/// UV (positive orientation) scaled to the surface's area and turned to its tightest box.
fn normalise(chart: &Chart, uv: &mut [DVec2]) {
    let signed: f64 = flatten::areas(&chart.patch.tris, uv).iter().sum::<f64>() * 0.5;
    let abs: f64 = flatten::areas(&chart.patch.tris, uv).iter().map(|a| a.abs()).sum::<f64>() * 0.5;
    if signed < 0.0 { uv.iter_mut().for_each(|p| p.x = -p.x); }
    let area = chart.patch.area();
    let s = if abs > 1e-300 { (area / abs).sqrt() } else { 1.0 };
    let small: Vec<Vec2> = uv.iter().map(|p| (*p * s).as_vec2()).collect();
    let (sin, cos) = (geom::min_rect_angle(&geom::hull(&small)) as f64).sin_cos();
    for p in uv.iter_mut() { let q = *p * s; *p = DVec2::new(q.x * cos - q.y * sin, q.x * sin + q.y * cos); }
    let lo = uv.iter().fold(DVec2::MAX, |a, &p| a.min(p));
    uv.iter_mut().for_each(|p| *p -= lo);
}

fn flatten_chart(chart: &Chart, method: Method, opt: &UnwrapOptions, pins: &[(u32, DVec2)]) -> Vec<DVec2> {
    let patch = &chart.patch;
    // Angle based and minimum stretch flattening close holes virtually (their borders would fold over otherwise);
    // conformal does when asked.
    let mut work = if method != Method::Conformal || opt.fill_holes { flatten::fill_holes(patch) } else { patch.clone() };
    let angles = if method == Method::Conformal { work.angles() } else { flatten::abf(&work) };
    let mut uv = flatten::lscm(&work, &angles, pins);
    let flips = flatten::flips(&work.tris, &uv);
    if method == Method::MinimumStretch || (opt.no_flip && flips > 0) {
        let mut iterations = opt.iterations;
        let net: f64 = flatten::areas(&work.tris, &uv).iter().sum();
        if net < 0.0 && pins.is_empty() { uv.iter_mut().for_each(|p| p.x = -p.x); }
        // A flip free start: the flattening above if it has none, else Tutte's embedding.
        if flatten::flips(&work.tris, &uv) > 0 {
            work = patch.clone();
            uv.truncate(patch.pos.len());
            if flatten::flips(&work.tris, &uv) > 0 {
                let Some(start) = flatten::tutte(&work) else { return uv };
                uv = start;
                iterations += 40;
            }
        }
        // Start at the surface's scale: the energy is not scale free.
        let area: f64 = flatten::areas(&work.tris, &uv).iter().map(|a| a.abs()).sum::<f64>() * 0.5;
        if area > 1e-300 && pins.is_empty() { let s = (work.area() / area).sqrt(); uv.iter_mut().for_each(|p| *p *= s); }
        let held: Vec<u32> = pins.iter().map(|p| p.0).collect();
        for &(v, p) in pins { uv[v as usize] = p; }
        flatten::slim(&work, &mut uv, iterations, &held);
    }
    uv.truncate(patch.pos.len());
    uv
}

/// Unwraps the selected faces along their seams and lays the islands out.
pub fn unwrap(m: &mut Mesh, faces: Option<&[bool]>, method: Method, opt: &UnwrapOptions) -> Result<UnwrapReport> {
    common::check_faces(m, faces)?;
    if !(opt.aspect > 0.0 && opt.aspect.is_finite()) { return Err(XenError::invalid("aspect must be positive")); }
    let name = common::ensure_uv(m)?;
    let mut uvs = common::read_uv(m, &name);
    let before = geom::bounds((0..m.faces_len()).filter(|&f| faces.is_none_or(|s| s[f])).flat_map(|f| m.face(f)).map(|c| uvs[c]));
    let pin_attr: Option<Vec<bool>> = m.bools(&format!(".pn.{name}"), Domain::Corner).map(|p| p.to_vec());
    let topo = Topology::new(m);
    let seam = m.bools("uv_seam", Domain::Edge).map(|s| s.to_vec()).unwrap_or_else(|| vec![false; m.edges_len()]);
    let joined = |e: usize, _: [usize; 2], _: [usize; 2]| !seam[e] && topo.faces_on_edge[e] == 2;
    let groups = common::components(m, faces, joined);

    let done: Vec<(Chart, Vec<DVec2>, bool, bool)> = groups.par_iter().map(|group| {
        let mut chart = topo.chart(group, &joined);
        let mut cut = false;
        if chart.patch.loops().is_empty() {
            let path: std::collections::HashSet<u32> = cut_path(m, group).into_iter().collect();
            let opened = topo.chart(group, &|e, a, b| joined(e, a, b) && !path.contains(&(e as u32)));
            if !opened.patch.loops().is_empty() { chart = opened; cut = true; }
        }
        let mut pins: Vec<(u32, DVec2)> = vec![];
        if let Some(p) = &pin_attr {
            for &(c, v) in &chart.corners {
                if p[c as usize] && !pins.iter().any(|x| x.0 == v) { pins.push((v, (uvs[c as usize] * Vec2::new(opt.aspect, 1.0)).as_dvec2())); }
            }
        }
        let mut uv = flatten_chart(&chart, method, opt, &pins);
        if pins.is_empty() { normalise(&chart, &mut uv); }
        (chart, uv, !pins.is_empty(), cut)
    }).collect();

    let mut report = UnwrapReport { islands: done.len(), ..Default::default() };
    let pinned = done.iter().any(|d| d.2);
    for (chart, uv, _, cut) in &done {
        report.auto_cut += *cut as usize;
        for &(c, v) in &chart.corners {
            let p = uv[v as usize];
            uvs[c as usize] = if p.is_finite() { p.as_vec2() } else { Vec2::ZERO };
        }
    }
    drop(topo);
    let mut uv_tris: Vec<bool> = vec![false; m.faces_len()];
    for t in m.loop_tris() {
        let [a, b, c] = t.corners.map(|c| uvs[c as usize].as_dvec2());
        if (b - a).perp_dot(c - a) < -1e-14 { uv_tris[t.face as usize] = true; }
    }
    report.flipped_faces = (0..m.faces_len()).filter(|&f| uv_tris[f] && faces.is_none_or(|s| s[f])).count();
    m.set_uv(&name, uvs)?;

    if opt.pack {
        // Pack in texel-square space, then squeeze u for the image's aspect.
        let pack = PackOptions {
            margin: opt.margin,
            margin_method: opt.margin_method,
            pin: pinned,
            pin_method: PinMethod::Locked,
            target: Target::Region { min: Vec2::ZERO, max: Vec2::new(opt.aspect, 1.0) },
            faces: faces.map(|f| f.to_vec()),
            ..Default::default()
        };
        pack_core(&mut [PackMesh { mesh: m, matrix: Mat4::IDENTITY, faces: None }], &pack, Some(groups.clone()))?;
    }
    let mut uvs = common::read_uv(m, &name);
    let selected: Vec<usize> = (0..m.faces_len()).filter(|&f| faces.is_none_or(|s| s[f])).flat_map(|f| m.face(f)).collect();
    if opt.pack || pinned { for &c in &selected { uvs[c].x /= opt.aspect; } }
    if opt.use_original_bounds && !selected.is_empty() {
        let now = geom::bounds(selected.iter().map(|&c| uvs[c]));
        let (from, to) = (now.1 - now.0, before.1 - before.0);
        if to.x > 0.0 && to.y > 0.0 && from.x > 0.0 && from.y > 0.0 {
            let s = (to / from).min_element();
            for &c in &selected { uvs[c] = before.0 + (uvs[c] - now.0) * s; }
        }
    }
    m.set_uv(&name, uvs)?;
    Ok(report)
}

/// Relaxes existing islands towards minimum stretch. `iterations` 0 runs until it settles; `blend` 1 keeps the input.
pub fn minimize_stretch(m: &mut Mesh, faces: Option<&[bool]>, iterations: u32, blend: f32, fill_holes: bool) -> Result<()> {
    common::check_faces(m, faces)?;
    let name = common::ensure_uv(m)?;
    let uvs = common::read_uv(m, &name);
    let pins: Option<Vec<bool>> = m.bools(&format!(".pn.{name}"), Domain::Corner).map(|p| p.to_vec());
    let topo = Topology::new(m);
    let same = |a: usize, b: usize| (uvs[a] - uvs[b]).abs().max_element() <= 1e-6 * uvs[a].abs().max_element().max(1.0);
    let joined = |e: usize, a: [usize; 2], b: [usize; 2]| topo.faces_on_edge[e] == 2 && same(a[0], b[0]) && same(a[1], b[1]);
    let groups = common::components(m, faces, joined);
    let results: Vec<Vec<(u32, Vec2)>> = groups.par_iter().map(|group| {
        let chart = topo.chart(group, &joined);
        let mut old = vec![DVec2::ZERO; chart.patch.pos.len()];
        let mut held: Vec<u32> = vec![];
        for &(c, v) in &chart.corners {
            old[v as usize] = uvs[c as usize].as_dvec2();
            if pins.as_ref().is_some_and(|p| p[c as usize]) { held.push(v); }
        }
        held.sort_unstable();
        held.dedup();
        let old_area: f64 = flatten::areas(&chart.patch.tris, &old).iter().map(|a| a.abs()).sum::<f64>() * 0.5;
        let mirrored = flatten::areas(&chart.patch.tris, &old).iter().sum::<f64>() < 0.0;
        let mut uv = old.clone();
        if mirrored { uv.iter_mut().for_each(|p| p.x = -p.x); }
        let work = if fill_holes { flatten::fill_holes(&chart.patch) } else { chart.patch.clone() };
        let mut work = work;
        if flatten::flips(&work.tris[..chart.patch.tris.len()], &uv) > 0 || work.pos.len() != uv.len() {
            // Fan centres and flipped starts need Tutte's embedding.
            match flatten::tutte(&chart.patch) { Some(t) if held.is_empty() => uv = t, _ => {} }
            work = chart.patch.clone();
        }
        let area: f64 = flatten::areas(&work.tris, &uv).iter().map(|a| a.abs()).sum::<f64>() * 0.5;
        // Work at the surface's scale.
        let s = if area > 1e-300 { (work.area() / area).sqrt() } else { 1.0 };
        uv.iter_mut().for_each(|p| *p *= s);
        flatten::slim(&work, &mut uv, if iterations == 0 { 100 } else { iterations }, &held);
        // Back to the island's size, place and turn.
        let back = if old_area > 0.0 && work.area() > 0.0 { (old_area / work.area()).sqrt() } else { 1.0 / s };
        uv.iter_mut().for_each(|p| *p *= if held.is_empty() { back } else { 1.0 / s });
        if mirrored { uv.iter_mut().for_each(|p| p.x = -p.x); }
        if held.is_empty() {
            let n = uv.len() as f64;
            let (cn, co) = (uv.iter().sum::<DVec2>() / n, old.iter().sum::<DVec2>() / n);
            let (mut dot, mut cross) = (0.0, 0.0);
            for (a, b) in uv.iter().zip(&old) { dot += (*a - cn).dot(*b - co); cross += (*a - cn).perp_dot(*b - co); }
            let turn = DVec2::from_angle(cross.atan2(dot));
            uv.iter_mut().for_each(|p| *p = co + turn.rotate(*p - cn));
        }
        let keep = blend.clamp(0.0, 1.0);
        chart.corners.iter().map(|&(c, v)| (c, uv[v as usize].as_vec2().lerp(uvs[c as usize], keep))).collect()
    }).collect();
    let mut out = uvs.clone();
    for (c, p) in results.into_iter().flatten() { if p.is_finite() { out[c as usize] = p; } }
    m.set_uv(&name, out)
}

/// Gives every selected island the same texel density, keeping the total UV area. `scale_uv` also evens out u against
/// v per island, `shear` removes skew.
pub fn average_islands_scale(m: &mut Mesh, faces: Option<&[bool]>, scale_uv: bool, shear: bool) -> Result<()> {
    common::check_faces(m, faces)?;
    let name = common::ensure_uv(m)?;
    let mut uvs = common::read_uv(m, &name);
    let islands = common::uv_islands(m, &uvs, faces);
    let topo = Topology::new(m);
    let centres: Vec<Vec2> = islands.iter().map(|isl| {
        let (lo, hi) = geom::bounds(isl.iter().flat_map(|&f| m.face(f as usize)).map(|c| uvs[c]));
        (lo + hi) * 0.5
    }).collect();
    let mut sizes = vec![(0.0f64, 0.0f64); islands.len()];
    for (k, isl) in islands.iter().enumerate() {
        if scale_uv || shear {
            // Area weighted metric of the surface in UV coordinates: |dP| = sqrt(d^T M d).
            let (mut a, mut b, mut c, mut total) = (0.0, 0.0, 0.0, 0.0);
            for t in isl.iter().flat_map(|&f| &topo.tris_of[f as usize]) {
                let p: [DVec3; 3] = t.map(|c| m.positions[m.corner_vert[c as usize] as usize].as_dvec3());
                let q: [DVec2; 3] = t.map(|c| uvs[c as usize].as_dvec2());
                let (e1, e2) = (q[1] - q[0], q[2] - q[0]);
                let det = e1.perp_dot(e2);
                if det.abs() < 1e-20 { continue; }
                let du = ((p[1] - p[0]) * e2.y - (p[2] - p[0]) * e1.y) / det;
                let dv = ((p[2] - p[0]) * e1.x - (p[1] - p[0]) * e2.x) / det;
                let area = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
                a += area * du.length_squared();
                b += area * du.dot(dv);
                c += area * dv.length_squared();
                total += area;
            }
            if total > 0.0 && a > 0.0 && c > 0.0 {
                (a, b, c) = (a / total, b / total, c / total);
                // Upper triangular or diagonal map N (det 1) with N^T N proportional to the metric.
                let (n00, n01, n11) = if shear && scale_uv {
                    let n00 = a.sqrt();
                    (n00, b / n00, (c - b * b / a).max(c * 1e-6).sqrt())
                } else if scale_uv {
                    (a.sqrt(), 0.0, c.sqrt())
                } else {
                    (1.0, b / a, 1.0)
                };
                let norm = (n00 * n11).abs().sqrt().max(1e-300);
                let centre = centres[k].as_dvec2();
                for &f in isl {
                    for i in m.face(f as usize) {
                        let d = uvs[i].as_dvec2() - centre;
                        uvs[i] = (centre + DVec2::new(n00 * d.x + n01 * d.y, n11 * d.y) / norm).as_vec2();
                    }
                }
            }
        }
        for t in isl.iter().flat_map(|&f| &topo.tris_of[f as usize]) {
            let p: [DVec3; 3] = t.map(|c| m.positions[m.corner_vert[c as usize] as usize].as_dvec3());
            let q: [DVec2; 3] = t.map(|c| uvs[c as usize].as_dvec2());
            sizes[k].0 += (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
            sizes[k].1 += (q[1] - q[0]).perp_dot(q[2] - q[0]).abs() * 0.5;
        }
    }
    let (total_3d, total_uv) = sizes.iter().filter(|s| s.0 > 0.0 && s.1 > 1e-20).fold((0.0, 0.0), |a, s| (a.0 + s.0, a.1 + s.1));
    for (k, isl) in islands.iter().enumerate() {
        let (d3, uv) = sizes[k];
        if !(d3 > 0.0 && uv > 1e-20 && total_3d > 0.0) { continue; }
        let s = ((d3 / total_3d) / (uv / total_uv)).sqrt() as f32;
        for &f in isl { for i in m.face(f as usize) { uvs[i] = centres[k] + (uvs[i] - centres[k]) * s; } }
    }
    m.set_uv(&name, uvs)
}

/// Marks the borders of UV islands as seams and/or sharp edges. Returns the number of edges marked.
pub fn mark_seams_from_islands(m: &mut Mesh, mark_seams: bool, mark_sharp: bool) -> Result<usize> {
    let name = common::ensure_uv(m)?;
    let uvs = common::read_uv(m, &name);
    let same = |a: usize, b: usize| (uvs[a] - uvs[b]).abs().max_element() <= 1e-6 * uvs[a].abs().max_element().max(1.0);
    let cf = m.corner_faces();
    let mut split = vec![false; m.edges_len()];
    for (e, (c, n)) in m.edge_corners().iter().enumerate() {
        if *n < 2 { continue; }
        let [a, b] = c.map(|c| c as usize);
        let (an, bn) = (common::next_corner(m, cf[a] as usize, a), common::next_corner(m, cf[b] as usize, b));
        let (b0, b1) = if m.corner_vert[a] == m.corner_vert[b] { (b, bn) } else { (bn, b) };
        split[e] = *n > 2 || !(same(a, b0) && same(an, b1));
    }
    for (wanted, attr) in [(mark_seams, "uv_seam"), (mark_sharp, "sharp_edge")] {
        if !wanted { continue; }
        let mut v = m.bools(attr, Domain::Edge).map(|s| s.to_vec()).unwrap_or_else(|| vec![false; m.edges_len()]);
        for (a, b) in v.iter_mut().zip(&split) { *a |= b; }
        m.set_attr(attr, Domain::Edge, AttrData::Bool(v))?;
    }
    Ok(split.iter().filter(|&&s| s).count())
}
