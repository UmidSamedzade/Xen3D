//! Island packing: every island is rasterised conservatively at a trial scale and placed by first fit over several
//! rotations into an occupancy bitmap; the largest scale at which everything fits wins.
use crate::common::{self, root, unite};
use crate::geom::{self, rotate};
use crate::raster::{self, Grid, Probe, Spans};
use crate::rects;
use crate::*;
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use xen_core::{DVec2, Mesh, Result, Vec2, Vec3, XenError};

/// Padding around each island as a part of the sheet for `MarginMethod::Scaled`, per unit of margin (as measured in Blender 5.2.1).
const SCALED_UNIT: f32 = 0.1;

struct Island {
    mesh: usize,
    faces: Vec<u32>,
    points: Vec<Vec2>,
    /// (corner, point)
    corners: Vec<(u32, u32)>,
    tris: Vec<[u32; 3]>,
    area3d: f64,
    uv_area: f64,
    pinned: bool,
}

/// Something placed as one rigid piece: an island, or a stack of overlapping ones.
struct Item {
    islands: Vec<usize>,
    center: Vec2,
    factor: f32,
    locked: bool,
    fixed_scale: bool,
    fixed_rotation: bool,
    /// Candidate rotations; geometry per rotation, relative to the bounding box minimum, at `factor` applied.
    rots: Vec<Rot>,
    /// The rotation a quarter turn after the first.
    quarter: Option<usize>,
    half: Option<usize>,
    three: Option<usize>,
    area: f64,
}
struct Rot { angle: f32, min: Vec2, size: Vec2, geo: Geo }
enum Geo { Outline(Vec<[[f32; 2]; 2]>), Tris(Vec<[[f32; 2]; 3]>) }

/// Per mesh scratch: the last point made for each vertex.
struct Scratch { last: Vec<(u32, u32)>, corner_point: Vec<u32> }

/// `tris`: the triangles of each face as ranges, or None when only boxes are packed (areas then come from the polygons).
#[allow(clippy::too_many_arguments)]
fn build_island(mesh: usize, stamp: u32, m: &Mesh, matrix: Mat4, uv: &[Vec2], tris: Option<&(Vec<xen_core::LoopTri>, Vec<u32>)>, faces: Vec<u32>, pins: Option<&[bool]>, need_3d: bool, scratch: &mut Scratch) -> Island {
    let corners: usize = faces.iter().map(|&f| m.face(f as usize).len()).sum();
    let mut isl = Island { mesh, points: Vec::with_capacity(corners / 2 + 4), corners: Vec::with_capacity(corners), tris: vec![], area3d: 0.0, uv_area: 0.0, pinned: false, faces: vec![] };
    let position = |v: u32| matrix.transform_point3(m.positions[v as usize]);
    for &f in &faces {
        let r = m.face(f as usize);
        for c in r.clone() {
            let p = uv[c];
            let v = m.corner_vert[c] as usize;
            let (seen, at) = scratch.last[v];
            let k = if seen == stamp && isl.points[at as usize] == p {
                at
            } else {
                isl.points.push(p);
                let k = isl.points.len() as u32 - 1;
                scratch.last[v] = (stamp, k);
                k
            };
            scratch.corner_point[c] = k;
            isl.corners.push((c as u32, k));
            isl.pinned |= pins.is_some_and(|s| s[c]);
        }
        match tris {
            Some((list, start)) => {
                for t in &list[start[f as usize] as usize..start[f as usize + 1] as usize] {
                    let k = t.corners.map(|c| scratch.corner_point[c as usize]);
                    let [a, b, c] = k.map(|i| isl.points[i as usize].as_dvec2());
                    isl.uv_area += (b - a).perp_dot(c - a).abs() * 0.5;
                    isl.tris.push(k);
                }
            }
            None => {
                let o = uv[r.start].as_dvec2();
                isl.uv_area += (r.start + 1..r.end - 1).map(|c| (uv[c].as_dvec2() - o).perp_dot(uv[c + 1].as_dvec2() - o)).sum::<f64>().abs() * 0.5;
            }
        }
        if need_3d {
            let p: Vec<Vec3> = m.face_verts(f as usize).iter().map(|&v| position(v)).collect();
            isl.area3d += xen_core::newell(p.into_iter()).length() * 0.5;
        }
    }
    isl.faces = faces;
    isl
}

fn overlaps(a: &Island, b: &Island) -> bool {
    let ta: Vec<[DVec2; 3]> = a.tris.iter().map(|t| t.map(|i| a.points[i as usize].as_dvec2())).collect();
    b.tris.iter().any(|t| {
        let tb = t.map(|i| b.points[i as usize].as_dvec2());
        ta.iter().any(|x| geom::tris_overlap(x, &tb, 1e-7))
    })
}

fn stack_groups(islands: &[Island]) -> Vec<Vec<usize>> {
    let boxes: Vec<(Vec2, Vec2)> = islands.iter().map(|i| geom::bounds(i.points.iter().copied())).collect();
    let mut order: Vec<usize> = (0..islands.len()).collect();
    order.sort_by(|&a, &b| boxes[a].0.x.total_cmp(&boxes[b].0.x));
    let mut parent: Vec<u32> = (0..islands.len() as u32).collect();
    for (k, &a) in order.iter().enumerate() {
        for &b in &order[k + 1..] {
            if boxes[b].0.x >= boxes[a].1.x { break; }
            if boxes[b].0.y >= boxes[a].1.y || boxes[a].0.y >= boxes[b].1.y { continue; }
            if root(&mut parent, a as u32) != root(&mut parent, b as u32) && overlaps(&islands[a], &islands[b]) { unite(&mut parent, a as u32, b as u32); }
        }
    }
    let mut slot = vec![usize::MAX; islands.len()];
    let mut out: Vec<Vec<usize>> = vec![];
    for i in 0..islands.len() {
        let r = root(&mut parent, i as u32) as usize;
        if slot[r] == usize::MAX { slot[r] = out.len(); out.push(vec![]); }
        out[slot[r]].push(i);
    }
    out
}

/// Directed boundary edges of a consistently oriented island, or None when its triangles face both ways.
fn boundary(isl: &Island) -> Option<Vec<[u32; 2]>> {
    let area = |t: &[u32; 3]| { let [a, b, c] = t.map(|i| isl.points[i as usize].as_dvec2()); (b - a).perp_dot(c - a) };
    let (mut pos, mut neg) = (false, false);
    // Triangles without area have no winding; their edges are marked both ways so their cells are still claimed.
    let flat = |t: &[u32; 3]| { let [a, b, c] = t.map(|i| isl.points[i as usize].as_dvec2()); area(t).abs() <= 1e-6 * (b - a).length_squared().max((c - a).length_squared()) };
    let mut slivers: Vec<[u32; 2]> = vec![];
    for t in &isl.tris { if !flat(t) { let a = area(t); pos |= a > 0.0; neg |= a < 0.0; } }
    if pos && neg { return None; }
    // Points can be doubled along slits inside an island, so edges are matched by position.
    let key = |i: u32| { let p = isl.points[i as usize]; (p.x.to_bits(), p.y.to_bits()) };
    let mut edges: HashMap<((u32, u32), (u32, u32)), (i32, [u32; 2])> = HashMap::with_capacity(isl.tris.len() * 3);
    for t in &isl.tris {
        if flat(t) {
            for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); slivers.push([a, b]); slivers.push([b, a]); }
            continue;
        }
        let flip = area(t) < 0.0;
        for k in 0..3 {
            let (mut a, mut b) = (t[k], t[(k + 1) % 3]);
            if flip { std::mem::swap(&mut a, &mut b); }
            let (ka, kb) = (key(a), key(b));
            if ka == kb { continue; }
            let (kk, sign, e) = if ka < kb { ((ka, kb), 1, [a, b]) } else { ((kb, ka), -1, [b, a]) };
            edges.entry(kk).or_insert((0, e)).0 += sign;
        }
    }
    let mut out: Vec<[u32; 2]> = edges.values().filter(|v| v.0 != 0).flat_map(|&(n, e)| std::iter::repeat_n(if n > 0 { e } else { [e[1], e[0]] }, n.unsigned_abs() as usize)).collect();
    out.extend(slivers);
    out.sort_unstable();
    Some(out)
}

/// Rotations worth trying for a shape.
fn angles(opt: &PackOptions, hull: &[Vec2], fill: f32, relative_size: f32) -> Vec<f32> {
    if !opt.rotate { return vec![0.0]; }
    let base = geom::min_rect_angle(hull);
    let quarters = |b: f32| [b, b + FRAC_PI_2, b + PI, b + 3.0 * FRAC_PI_2];
    let mut out: Vec<f32> = match opt.rotate_method {
        RotateMethod::Cardinal => quarters(0.0).to_vec(),
        RotateMethod::AxisAligned => quarters(base).to_vec(),
        RotateMethod::AxisAlignedX => vec![base, base + PI],
        RotateMethod::AxisAlignedY => vec![base + FRAC_PI_2, base + 3.0 * FRAC_PI_2],
        RotateMethod::Any if fill > 0.97 => vec![base, base + FRAC_PI_2],
        RotateMethod::Any => {
            let mut v = quarters(base).to_vec();
            if relative_size > 0.05 {
                // Align the longest edge too: triangles and wedges then pair up.
                if let Some(e) = (0..hull.len()).map(|i| hull[(i + 1) % hull.len()] - hull[i]).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())) { v.extend(quarters(-e.y.atan2(e.x))); }
            }
            if relative_size > 0.12 || opt.quality == Quality::Best && relative_size > 0.02 { v.extend(quarters(base + PI / 4.0)); v.extend(quarters(base + PI / 8.0)); v.extend(quarters(base - PI / 8.0)); }
            v
        }
    };
    let mut seen: Vec<f32> = vec![];
    out.retain(|&a| { let a = a.rem_euclid(2.0 * PI); let new = seen.iter().all(|&b| { let d = (a - b).abs(); d.min(2.0 * PI - d) > 0.02 }); if new { seen.push(a); } new });
    out
}

struct Sheet {
    /// Target square or rectangle, UV units.
    size: Vec2,
    cells: (usize, usize),
    cell: f32,
    /// Padding per island in UV units as `fixed + per_scale * s`.
    pad: (f32, f32),
}
impl Sheet {
    fn pad(&self, s: f32) -> f32 { self.pad.0 + self.pad.1 * s }
}

/// Rotation index and the position of the shape's bounding box minimum, in cells.
struct Placement { rot: usize, pos: (f32, f32) }

fn mask(r: &Rot, k: f64) -> Spans {
    let p = |v: [f32; 2]| [v[0] as f64 * k, v[1] as f64 * k];
    match &r.geo {
        Geo::Outline(e) => raster::outline(&e.iter().map(|e| e.map(p)).collect::<Vec<_>>()),
        Geo::Tris(t) => raster::triangles(&t.iter().map(|t| t.map(p)).collect::<Vec<_>>()),
    }
}

struct Candidate { spans: Spans, probe: Probe, hash: u64, x: (i32, i32), y: (i32, i32) }

/// One attempt at scale `s`. `locked`: cell masks of the islands that stay.
fn attempt(items: &[Item], locked: &[Spans], sheet: &Sheet, s: f32, strategy: usize) -> Option<Vec<Placement>> {
    let pad = sheet.pad(s);
    let border = (pad / sheet.cell) as f64;
    let gap = 2.0 * border;
    let (w, h) = sheet.cells;
    let mut grid = Grid::new(w, h);
    for l in locked { grid.insert(&raster::dilate(l, gap), 0, 0); }

    let scale_of = |it: &Item| if it.fixed_scale { 1.0 } else { s };
    let mut order: Vec<usize> = (0..items.len()).filter(|&i| !items[i].locked).collect();
    let key = |i: usize| -> (f64, f64) {
        let it = &items[i];
        let k = scale_of(it) as f64;
        let sz = it.rots[0].size.as_dvec2() * k;
        match strategy {
            0 => ((sz.x * sz.y).max(it.area * k * k), sz.max_element()),
            1 => (sz.max_element(), sz.min_element()),
            _ => (it.area * k * k, sz.max_element()),
        }
    };
    order.sort_by(|&a, &b| { let (x, y) = (key(a), key(b)); y.0.total_cmp(&x.0).then(y.1.total_cmp(&x.1)).then(a.cmp(&b)) });

    // Cheap rejection before any rasterising.
    let fits = |it: &Item, r: &Rot| { let k = scale_of(it); r.size.x * k + 2.0 * pad <= sheet.size.x * 1.000001 && r.size.y * k + 2.0 * pad <= sheet.size.y * 1.000001 };
    if order.iter().any(|&i| !items[i].rots.iter().any(|r| fits(&items[i], r))) { return None; }
    let masks: Vec<Vec<Option<Candidate>>> = order.par_iter().map(|&i| {
        let it = &items[i];
        it.rots.iter().map(|r| {
            if !fits(it, r) { return None; }
            let k = scale_of(it) as f64 / sheet.cell as f64;
            let spans = mask(r, k);
            let lo = (border - 1e-6).ceil().max(0.0) as i32;
            // The shape's own extent against the far border, and its cells (a sliver can add one) against the grid.
            let ext = spans.data.iter().map(|d| d.1).max().unwrap_or(1);
            let hi_x = ((w as f64 - border - r.size.x as f64 * k + 1e-4).floor() as i32).min(w as i32 - ext);
            let hi_y = ((h as f64 - border - r.size.y as f64 * k + 1e-4).floor() as i32).min(h as i32 - (spans.y0 + spans.rows() as i32));
            if hi_x < lo || hi_y < lo { return None; }
            let probe = Probe::new(&spans);
            let hash = spans.hash();
            Some(Candidate { spans, probe, hash, x: (lo, hi_x), y: (lo, hi_y) })
        }).collect()
    }).collect();

    let need: u64 = masks.iter().map(|m| m.iter().flatten().map(|x| x.spans.cells()).min().unwrap_or(0)).sum();
    if need > grid.free_cells { return None; }

    // Occupancy only grows, so the first fit of a shape never moves backwards.
    let mut resume: HashMap<u64, (i32, i32)> = HashMap::new();
    let mut out: Vec<Option<Placement>> = items.iter().map(|_| None).collect();
    for (n, &i) in order.iter().enumerate() {
        // (top, y, x, rotation)
        let mut best: Option<(i32, i32, i32, usize)> = None;
        for (ri, c) in masks[n].iter().enumerate() {
            let Some(c) = c else { continue };
            let height = c.spans.y0 + c.spans.rows() as i32;
            let y_max = match best { Some(b) => c.y.1.min(b.0 - height), None => c.y.1 };
            let from = resume.get(&c.hash).copied().unwrap_or((c.x.0, c.y.0));
            if from.1 > y_max { continue; }
            match grid.first_fit(&c.probe, from, c.x, y_max) {
                Some((x, y)) => {
                    resume.insert(c.hash, (x, y));
                    let found = (y + height, y, x, ri);
                    if best.is_none_or(|b| (found.0, found.1, found.2) < (b.0, b.1, b.2)) { best = Some(found); }
                }
                None => { resume.insert(c.hash, (c.x.0, y_max + 1)); }
            }
        }
        let (_, y, x, ri) = best?;
        grid.insert(&raster::dilate(&masks[n][ri].as_ref()?.spans, gap), x, y);
        out[i] = Some(Placement { rot: ri, pos: (x as f32, y as f32) });
    }
    Some(out.into_iter().flatten().collect())
}

const STRATEGIES: usize = 3;
/// Fast packing tries outlines only for this many islands or fewer.
const RASTER_LIMIT: usize = 8;
/// Up to this many rectangles MaxRects is tried as well as the skyline.
const MAXRECTS_LIMIT: usize = 250;
/// Above this many items shelves replace the skyline in fast packing.
const SHELF_LIMIT: usize = 3000;
/// Above this many items only rectangles are packed: each island is small and its box is close to its shape.
const RECTS_ONLY: usize = 4000;

fn try_scale(items: &[Item], locked: &[Spans], sheet: &Sheet, s: f32, strategies: std::ops::Range<usize>) -> Option<Vec<Placement>> {
    strategies.into_iter().find_map(|k| attempt(items, locked, sheet, s, k))
}

/// A convex outline for pairing small islands: the hull of one rotation, relative to its bounding box.
struct Half { rot: usize, rot_turned: usize, hull: Vec<Vec2> }

/// The item as it is (`[0]`) and turned half way round (`[1]`), when it is a shape that could gain from a partner.
fn halves(it: &Item, islands: &[Island]) -> Option<[Half; 2]> {
    let (quarter, half, three) = (it.quarter?, it.half?, it.three?);
    let size = it.rots[0].size;
    if it.locked || it.area > 0.8 * size.x as f64 * size.y as f64 { return None; }
    let hull_of = |rot: usize| {
        let r = &it.rots[rot];
        let sc = r.angle.sin_cos();
        let pts: Vec<Vec2> = it.islands.iter().flat_map(|&i| islands[i].points.iter()).map(|&p| rotate((p - it.center) * it.factor, sc) - r.min).collect();
        geom::hull(&pts)
    };
    Some([Half { rot: 0, rot_turned: quarter, hull: hull_of(0) }, Half { rot: half, rot_turned: three, hull: hull_of(half) }])
}

/// Whether two convex polygons come closer than `gap`: no edge normal of either separates them by that much.
fn near(a: &[Vec2], b: &[Vec2], k: f32, shift: f32, gap: f32) -> bool {
    let at = |p: Vec2, dx: f32| p * k + Vec2::new(dx, 0.0);
    for (poly, dx) in [(a, 0.0), (b, shift)] {
        for i in 0..poly.len() {
            let e = at(poly[(i + 1) % poly.len()], dx) - at(poly[i], dx);
            let Some(n) = e.perp().try_normalize() else { continue };
            let span = |q: &[Vec2], dx: f32| q.iter().map(|&p| n.dot(at(p, dx))).fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
            let (x, y) = (span(a, 0.0), span(b, shift));
            if y.0 - x.1 >= gap || x.0 - y.1 >= gap { return false; }
        }
    }
    true
}

/// The smallest rightward shift of `b` (scaled by `k`, bottoms level) that clears `a` by `gap`.
fn slide(a: &[Vec2], wa: f32, b: &[Vec2], k: f32, gap: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, wa * k + gap);
    for _ in 0..13 {
        let mid = (lo + hi) * 0.5;
        if near(a, b, k, mid, gap) { lo = mid; } else { hi = mid; }
    }
    hi
}

/// Pairs of movable items (by position in `movable`) whose shapes nest better than their boxes.
fn pairing(items: &[Item], movable: &[usize], shapes: &[Option<[Half; 2]>], k: f32, gap: f32) -> Vec<(u32, u32)> {
    let mut order: Vec<u32> = (0..movable.len() as u32).filter(|&n| shapes[n as usize].is_some()).collect();
    let size = |n: u32| items[movable[n as usize]].rots[0].size;
    order.sort_by(|&a, &b| size(b).y.total_cmp(&size(a).y).then(size(b).x.total_cmp(&size(a).x)).then(a.cmp(&b)));
    let padded = |w: f32, h: f32| (w + gap) * (h + gap);
    let mut used = vec![false; movable.len()];
    let mut out = vec![];
    for (i, &a) in order.iter().enumerate() {
        if used[a as usize] { continue; }
        let Some([ha, _]) = &shapes[a as usize] else { continue };
        let sa = size(a) * k;
        let mut best: Option<(f32, u32)> = None;
        for &b in order[i + 1..].iter().filter(|&&b| !used[b as usize]).take(6) {
            let Some([_, hb]) = &shapes[b as usize] else { continue };
            let sb = size(b) * k;
            let w = sa.x.max(slide(&ha.hull, size(a).x, &hb.hull, k, gap) + sb.x);
            let gain = padded(w, sa.y.max(sb.y)) / (padded(sa.x, sa.y) + padded(sb.x, sb.y));
            if gain < best.map_or(0.92, |x| x.0) { best = Some((gain, b)); }
        }
        if let Some((_, b)) = best {
            used[a as usize] = true;
            used[b as usize] = true;
            out.push((a, b));
        }
    }
    out
}

/// Bounding rectangles (of islands, or of nested pairs) at scale `s`, placed by skyline.
#[allow(clippy::too_many_arguments)]
fn attempt_rects(items: &[Item], movable: &[usize], sheet: &Sheet, s: f32, turn: bool, shapes: &[Option<[Half; 2]>], pairs: &[(u32, u32)], fast: bool, extra: bool) -> Option<Vec<Placement>> {
    let pad = sheet.pad(s);
    let gap = 2.0 * pad;
    let scale = |n: usize| if items[movable[n]].fixed_scale { 1.0 } else { s };
    let size = |n: usize| items[movable[n]].rots[0].size * scale(n);
    struct Unit { first: u32, second: Option<(u32, f32)>, size: Vec2 }
    let mut paired = vec![false; movable.len()];
    let mut units: Vec<Unit> = pairs.iter().map(|&(a, b)| {
        let (a, b) = (a as usize, b as usize);
        paired[a] = true;
        paired[b] = true;
        let (Some([ha, _]), Some([_, hb])) = (&shapes[a], &shapes[b]) else { unreachable!("pairs are made of shaped items") };
        // A hair more than the gap, so rounding cannot bring them closer.
        let dx = slide(&ha.hull, items[movable[a]].rots[0].size.x, &hb.hull, scale(a), gap + sheet.size.x * 2e-7);
        Unit { first: a as u32, second: Some((b as u32, dx)), size: Vec2::new(size(a).x.max(dx + size(b).x), size(a).y.max(size(b).y)) }
    }).collect();
    units.extend((0..movable.len()).filter(|&n| !paired[n]).map(|n| Unit { first: n as u32, second: None, size: size(n) }));
    // The sheet less its border; every rectangle carries one gap on its right and top.
    let (w, h) = (sheet.size.x as f64, sheet.size.y as f64);
    let sizes: Vec<(f64, f64)> = units.iter().map(|u| ((u.size.x + gap) as f64, (u.size.y + gap) as f64)).collect();
    let by = |key: fn(Vec2) -> (f32, f32)| {
        let mut o: Vec<u32> = (0..units.len() as u32).collect();
        o.sort_by(|&a, &b| { let (x, y) = (key(units[a as usize].size), key(units[b as usize].size)); y.0.total_cmp(&x.0).then(y.1.total_cmp(&x.1)).then(a.cmp(&b)) });
        o
    };
    let keys: [fn(Vec2) -> (f32, f32); 2] = [|v| (v.y, v.x), |v| (v.max_element(), v.min_element())];
    if sizes.iter().map(|z| z.0 * z.1).sum::<f64>() > w * h * 1.000001 { return None; }
    let (w, h) = (w * (1.0 + 1e-7), h * (1.0 + 1e-7));
    let placed = if units.len() > SHELF_LIMIT && fast {
        // Shelf height is the short side when rectangles may lie down, else the height as it is.
        let key: fn(Vec2) -> (f32, f32) = if turn { |v| (v.min_element(), v.max_element()) } else { |v| (v.y, v.x) };
        rects::shelves(&sizes, &by(key), w, h, turn)?
    } else {
        let skyline = keys.iter().find_map(|&k| rects::skyline(&sizes, &by(k), w, h, turn)).or_else(|| {
            if !extra || units.len() > MAXRECTS_LIMIT { return None; }
            // The same growing sideways: columns instead of rows. Only positions swap, no rectangle is mirrored.
            let swapped: Vec<(f64, f64)> = sizes.iter().map(|s| (s.1, s.0)).collect();
            let across: [fn(Vec2) -> (f32, f32); 2] = [|v| (v.x, v.y), keys[1]];
            across.iter().find_map(|&k| rects::skyline(&swapped, &by(k), h, w, turn)).map(|p| p.into_iter().map(|(x, y, t)| (y, x, t)).collect())
        });
        // A few hundred rectangles are worth trying harder: MaxRects over more placement orders.
        match skyline {
            Some(p) => p,
            None if extra && units.len() <= MAXRECTS_LIMIT => {
                let more: [fn(Vec2) -> (f32, f32); 4] = [keys[0], keys[1], |v| (v.x * v.y, v.y), |v| (v.x, v.y)];
                more.iter().find_map(|&k| {
                    let order = by(k);
                    [false, true].into_iter().find_map(|tight| rects::maxrects(&sizes, &order, w, h, turn, tight))
                })?
            }
            None => return None,
        }
    };
    let mut out: Vec<Option<Placement>> = movable.iter().map(|_| None).collect();
    let cell = sheet.cell;
    for (u, &(x, y, turned)) in units.iter().zip(&placed) {
        let corner = Vec2::new(x as f32, y as f32) + Vec2::splat(pad);
        let members = [Some((u.first, 0.0, 0)), u.second.map(|(b, dx)| (b, dx, 1))];
        for (n, dx, side) in members.into_iter().flatten() {
            let n = n as usize;
            let it = &items[movable[n]];
            let (rot, at) = match shapes.get(n).and_then(|h| h.as_ref()) {
                Some(halves) if u.second.is_some() => {
                    let half = &halves[side];
                    // Turning the unit a quarter maps (x, y) to (height - y, x).
                    if turned { (half.rot_turned, Vec2::new(u.size.y - size(n).y, dx)) } else { (half.rot, Vec2::new(dx, 0.0)) }
                }
                _ => (if turned { it.quarter? } else { 0 }, Vec2::ZERO),
            };
            let p = (corner + at) / cell;
            out[n] = Some(Placement { rot, pos: (p.x, p.y) });
        }
    }
    out.into_iter().collect()
}

/// Largest scale in (lo, hi] at which `test` succeeds, probing several scales at once.
fn bisect<T: Send>(mut lo: f32, mut upper: f32, mut best: Option<(f32, T)>, lanes: usize, fine: f32, test: impl Fn(f32) -> Option<T> + Sync) -> Option<(f32, T)> {
    for _ in 0..16 {
        if let Some(b) = &best { lo = b.0; if upper / lo < fine { break; } }
        let scales: Vec<f32> = (0..lanes).map(|i| {
            let t = if best.is_some() { (i + 1) as f32 / (lanes + 1) as f32 } else { i as f32 / lanes as f32 };
            lo + (upper - lo) * t
        }).collect();
        let results: Vec<Option<T>> = if lanes == 1 { vec![test(scales[0])] } else { scales.par_iter().map(|&s| test(s)).collect() };
        match results.iter().rposition(|r| r.is_some()) {
            Some(k) => {
                if let Some(next) = scales.get(k + 1) { upper = *next; }
                best = results.into_iter().nth(k).flatten().map(|r| (scales[k], r));
            }
            None => {
                upper = scales[0];
                if best.is_none() {
                    lo = upper * 0.4;
                    if upper < 1e-9 { break; }
                }
            }
        }
    }
    best
}

/// The largest scale found at which all items fit, with the placements. `hi` bounds it from above.
fn search(items: &[Item], islands: &[Island], locked: &[Spans], sheet: &Sheet, hi: f32, opt: &PackOptions) -> Option<(f32, Vec<Placement>)> {
    let movable: Vec<usize> = (0..items.len()).filter(|&i| !items[i].locked).collect();
    let upper = hi * 1.0001;
    let turn = opt.rotate && items.iter().all(|i| i.locked || i.quarter.is_some());
    let mut boxes = None;
    if locked.is_empty() {
        let (lanes, fine) = if opt.quality == Quality::Fast { (1, 1.002) } else { (8, 1.003) };
        boxes = bisect(hi * 0.3, upper, None, lanes, fine, |s| attempt_rects(items, &movable, sheet, s, turn, &[], &[], opt.quality == Quality::Fast, false));
        // The costlier placements (columns, MaxRects) are only tried just above what the plain ones reached.
        if let (Some(found), true) = (&boxes, movable.len() <= MAXRECTS_LIMIT) {
            let mut at = found.0;
            for step in [1.03, 1.012, 1.004, 1.012, 1.004] {
                let s = at * step;
                if s > upper { continue; }
                if let Some(p) = attempt_rects(items, &movable, sheet, s, turn, &[], &[], false, true) {
                    at = s;
                    boxes = Some((s, p));
                }
            }
        }
        // Many irregular islands: nest them in pairs and try again from there.
        if let (Some(found), true) = (&boxes, opt.quality != Quality::Fast && turn && opt.shape != ShapeMethod::Aabb && movable.len() > 64) {
            let at = found.0;
            let shapes: Vec<Option<[Half; 2]>> = movable.par_iter().map(|&i| if items[i].fixed_scale { None } else { halves(&items[i], islands) }).collect();
            let pairs = pairing(items, &movable, &shapes, at, 2.0 * sheet.pad(at));
            if !pairs.is_empty() {
                if let Some(better) = bisect(at, upper, None, 8, 1.003, |s| attempt_rects(items, &movable, sheet, s, turn, &shapes, &pairs, false, false)) {
                    if better.0 > at { boxes = Some(better); }
                }
            }
        }
    }
    if movable.len() > RECTS_ONLY && items.iter().all(|i| !i.locked && !i.fixed_scale) || (opt.shape == ShapeMethod::Aabb && locked.is_empty()) { return boxes; }
    // Islands that fill their boxes have nothing to nest: the rectangles' answer stands.
    let (used, boxed) = movable.iter().fold((0.0, 0.0), |a, &i| (a.0 + items[i].area, a.1 + items[i].rots[0].size.as_dvec2().element_product()));
    if boxes.is_some() && used > 0.93 * boxed { return boxes; }
    // Raster search from the rectangles' result up.
    let lo = boxes.as_ref().map_or(hi * 0.5, |b| b.0);
    if opt.quality == Quality::Fast {
        // A few curved islands: a coarse bitmap, kept only if it beats the boxes.
        if boxes.is_some() && movable.len() > RASTER_LIMIT { return boxes; }
        return bisect(lo, upper, boxes, 4, 1.02, |s| try_scale(items, locked, sheet, s, 0..1));
    }
    let first = bisect(lo, upper, boxes, 8, 1.012, |s| try_scale(items, locked, sheet, s, 0..1))?;
    // Other placement orders may still do a little better.
    let above: Vec<f32> = [1.012, 1.028, 1.05, 1.08].iter().map(|f| first.0 * f).filter(|&s| s <= upper).collect();
    let better = above.par_iter().map(|&s| try_scale(items, locked, sheet, s, 1..STRATEGIES)).collect::<Vec<_>>();
    match better.iter().rposition(|r| r.is_some()) {
        Some(k) => better.into_iter().nth(k).flatten().map(|p| (above[k], p)),
        None => Some(first),
    }
}

/// Chart names with weights (entry 0: no chart), and the chart of every face.
fn chart_table(meshes: &[PackMesh], w: &Weights) -> Result<(Vec<(String, f32)>, Vec<Vec<u32>>)> {
    let mut names: Vec<(String, f32)> = vec![(String::new(), 1.0)];
    let mut of: Vec<Vec<u32>> = meshes.iter().map(|m| vec![0; m.mesh.faces_len()]).collect();
    let positive = |name: &str, w: f32| if w > 0.0 && w.is_finite() { Ok(()) } else { Err(XenError::invalid(format!("chart '{name}' has weight {w}; it must be positive"))) };
    match w {
        Weights::Charts(charts) => {
            for c in charts {
                positive(&c.name, c.weight)?;
                let faces = of.get_mut(c.mesh).ok_or_else(|| XenError::invalid(format!("chart '{}' names mesh {}; there are {}", c.name, c.mesh, meshes.len())))?;
                let id = match names.iter().skip(1).position(|n| n.0 == c.name).map(|i| i + 1) {
                    Some(i) if names[i].1 == c.weight => i,
                    Some(_) => return Err(XenError::invalid(format!("chart '{}' is listed with two weights", c.name))),
                    None => { names.push((c.name.clone(), c.weight)); names.len() - 1 }
                };
                for &f in &c.faces {
                    let slot = faces.get_mut(f as usize).ok_or_else(|| XenError::invalid(format!("chart '{}' names face {f}, which the mesh does not have", c.name)))?;
                    if *slot != 0 && *slot != id as u32 { return Err(XenError::invalid(format!("face {f} is in charts '{}' and '{}'", names[*slot as usize].0, c.name))); }
                    *slot = id as u32;
                }
            }
        }
        Weights::Named { attribute, weights } => {
            for (n, w) in weights { positive(n, *w)?; names.push((n.clone(), *w)); }
            for (mi, m) in meshes.iter().enumerate() {
                let Some(xen_core::Attribute { domain: xen_core::Domain::Face, data: xen_core::AttrData::Str(v) }) = m.mesh.attr(attribute) else {
                    return Err(XenError::invalid(format!("mesh {mi} has no face string attribute '{attribute}' to name its charts")));
                };
                for (f, name) in v.iter().enumerate() {
                    of[mi][f] = match names.iter().position(|n| n.0 == *name) {
                        Some(i) => i as u32,
                        None => { names.push((name.clone(), 1.0)); names.len() as u32 - 1 }
                    };
                }
            }
        }
        _ => {}
    }
    Ok((names, of))
}

/// Just the bounding box lying and standing, for fast packing of many islands.
fn boxes_of(it: &mut Item, opt: &PackOptions, hull: &[Vec2]) {
    let base = if !opt.rotate || it.fixed_rotation { 0.0 } else {
        match opt.rotate_method {
            RotateMethod::Cardinal => 0.0,
            RotateMethod::AxisAlignedY => geom::min_rect_angle(hull) + FRAC_PI_2,
            _ => geom::min_rect_angle(hull),
        }
    };
    let turns = opt.rotate && !it.fixed_rotation && matches!(opt.rotate_method, RotateMethod::Any | RotateMethod::Cardinal);
    for k in 0..1 + turns as usize {
        let angle = base + k as f32 * FRAC_PI_2;
        // The hull is already centred and scaled, and its box is the box of the island.
        let sc = angle.sin_cos();
        let (min, max) = geom::bounds(hull.iter().map(|&p| rotate(p, sc)));
        it.rots.push(Rot { angle, min, size: max - min, geo: Geo::Outline(vec![]) });
    }
    it.quarter = turns.then_some(1);
}

/// Rotated geometry of an item for each angle.
fn build_rots(it: &Item, islands: &[Island], opt: &PackOptions, list: Vec<f32>, hull: &[Vec2]) -> Vec<Rot> {
    let edges: Vec<(usize, Option<Vec<[u32; 2]>>)> = if opt.shape == ShapeMethod::Concave && !it.locked { it.islands.iter().map(|&i| (i, boundary(&islands[i]))).collect() } else { vec![] };
    let outline = |q: &[[f32; 2]]| Geo::Outline((0..q.len()).map(|k| [q[k], q[(k + 1) % q.len()]]).collect());
    list.into_iter().map(|angle| {
        let sc = angle.sin_cos();
        let turn = |p: Vec2| rotate((p - it.center) * it.factor, sc);
        let (min, max) = geom::bounds(it.islands.iter().flat_map(|&i| islands[i].points.iter().map(|&p| turn(p))));
        let rel = |p: Vec2| (turn(p) - min).to_array();
        let geo = match opt.shape {
            ShapeMethod::Aabb => { let s = max - min; outline(&[[0.0, 0.0], [s.x, 0.0], [s.x, s.y], [0.0, s.y]]) }
            ShapeMethod::Convex => outline(&hull.iter().map(|&p| (rotate(p, sc) - min).to_array()).collect::<Vec<_>>()),
            ShapeMethod::Concave if edges.iter().all(|e| e.1.as_ref().is_some_and(|v| !v.is_empty())) => {
                Geo::Outline(edges.iter().flat_map(|(i, e)| { let pts = &islands[*i].points; e.iter().flatten().map(move |e| e.map(|p| rel(pts[p as usize]))) }).collect())
            }
            ShapeMethod::Concave => Geo::Tris(it.islands.iter().flat_map(|&i| islands[i].tris.iter().map(move |t| (i, t))).map(|(i, t)| t.map(|p| rel(islands[i].points[p as usize]))).collect()),
        };
        Rot { angle, min, size: max - min, geo }
    }).collect()
}

/// `preset`: islands of the first mesh already known by the caller (UVs of neighbouring charts may coincide before packing).
pub(crate) fn pack_core(meshes: &mut [PackMesh], opt: &PackOptions, preset: Option<Vec<Vec<u32>>>) -> Result<PackReport> {
    if !(opt.margin >= 0.0 && opt.margin.is_finite()) { return Err(XenError::invalid(format!("margin is {}; it must be 0 or more", opt.margin))); }
    if opt.margin_pixels.is_some_and(|p| !(p >= 0.0 && p.is_finite())) { return Err(XenError::invalid("margin_pixels must be 0 or more")); }
    if opt.texture_size == 0 { return Err(XenError::invalid("texture_size must be at least 1")); }

    let mut islands: Vec<Island> = vec![];
    let mut map_names = vec![];
    let mut uvs: Vec<Vec<Vec2>> = vec![];
    let mut preset = preset;
    for (mi, pm) in meshes.iter_mut().enumerate() {
        let faces: Option<Vec<bool>> = pm.faces.map(|f| f.to_vec()).or_else(|| opt.faces.clone());
        common::check_faces(pm.mesh, faces.as_deref())?;
        let name = common::ensure_uv(pm.mesh)?;
        let uv = common::read_uv(pm.mesh, &name);
        let m = &*pm.mesh;
        let pins = if opt.pin { m.bools(&format!(".pn.{name}"), xen_core::Domain::Corner) } else { None };
        let list = preset.take().unwrap_or_else(|| common::uv_islands(m, &uv, faces.as_deref()));
        // Triangles are only needed to rasterise outlines, test stacks or keep locked islands.
        let fast = opt.quality == Quality::Fast && !opt.merge_overlap && pins.is_none() && list.len() > RASTER_LIMIT;
        let tris = (!fast).then(|| {
            let t = m.loop_tris();
            let mut start = vec![0u32; m.faces_len() + 1];
            for x in &t { start[x.face as usize + 1] += 1; }
            for f in 0..m.faces_len() { start[f + 1] += start[f]; }
            (t, start)
        });
        let need_3d = opt.average_scale || matches!(opt.weights, Weights::Charts(_) | Weights::Named { .. });
        let mut scratch = Scratch { last: vec![(u32::MAX, 0); m.verts_len()], corner_point: vec![0; m.corners_len()] };
        for f in list { let stamp = islands.len() as u32; islands.push(build_island(mi, stamp, m, pm.matrix, &uv, tris.as_ref(), f, pins, need_3d, &mut scratch)); }
        map_names.push(name);
        uvs.push(uv);
    }
    if islands.is_empty() { return Ok(PackReport::default()); }

    // Target square.
    let all = geom::bounds(islands.iter().flat_map(|i| i.points.iter().copied()));
    let (origin, size) = match opt.target {
        Target::Unit => (Vec2::ZERO, Vec2::ONE),
        Target::ClosestUdim => {
            let tile = if all.0.cmplt(Vec2::ONE).all() && all.1.cmpgt(Vec2::ZERO).all() { Vec2::ZERO } else { ((all.0 + all.1) * 0.5).floor().max(Vec2::ZERO).min(Vec2::new(9.0, 999.0)) };
            (tile, Vec2::ONE)
        }
        Target::OriginalAabb => (all.0, all.1 - all.0),
        Target::Region { min, max } => (min, max - min),
    };
    if !(size.x > 1e-9 && size.y > 1e-9 && size.is_finite()) { return Err(XenError::invalid("the target region has no area")); }

    // Density weights.
    let (charts, chart_of) = chart_table(meshes, &opt.weights)?;
    let mut factor = vec![1.0f32; islands.len()];
    let mut island_chart = vec![0u32; islands.len()];
    let total_uv: f64 = islands.iter().map(|i| i.uv_area).sum();
    let total_3d: f64 = islands.iter().map(|i| i.area3d).sum();
    if let Weights::Island(v) = &opt.weights {
        if v.len() != islands.len() { return Err(XenError::invalid(format!("{} island weights for {} islands", v.len(), islands.len()))); }
    }
    for (k, isl) in islands.iter().enumerate() {
        let m = &*meshes[isl.mesh].mesh;
        let w = match &opt.weights {
            Weights::Uniform => 1.0,
            Weights::Material(v) => v.get(m.material_index(isl.faces[0] as usize)).copied().unwrap_or(1.0),
            Weights::Island(v) => v[k],
            Weights::FaceAttribute(a) => {
                let v = m.floats(a, xen_core::Domain::Face).ok_or_else(|| XenError::invalid(format!("no face float attribute '{a}'")))?;
                isl.faces.iter().map(|&f| v[f as usize]).sum::<f32>() / isl.faces.len() as f32
            }
            Weights::Charts(_) | Weights::Named { .. } => {
                let of = &chart_of[isl.mesh];
                let c = of[isl.faces[0] as usize];
                if let Some(&f) = isl.faces.iter().find(|&&f| charts[of[f as usize] as usize].1 != charts[c as usize].1) {
                    return Err(XenError::invalid(format!("one UV island holds faces of charts '{}' and '{}' with different weights; mark a seam between them and unwrap again", charts[c as usize].0, charts[of[f as usize] as usize].0)));
                }
                // An island mostly in a named chart belongs to it, even with a few unlisted faces.
                island_chart[k] = isl.faces.iter().map(|&f| of[f as usize]).find(|&c| c != 0).unwrap_or(0);
                charts[c as usize].1
            }
        };
        if !(w > 0.0 && w.is_finite()) { return Err(XenError::invalid(format!("island {k} has density weight {w}; it must be positive"))); }
        let base = if opt.average_scale && isl.uv_area > 1e-20 && total_3d > 0.0 { ((isl.area3d / total_3d) / (isl.uv_area / total_uv.max(1e-300))).sqrt() as f32 } else { 1.0 };
        factor[k] = w * base;
    }

    let groups = if opt.merge_overlap { stack_groups(&islands) } else { (0..islands.len()).map(|i| vec![i]).collect() };
    let mut items: Vec<Item> = groups.into_iter().map(|g| {
        let pinned = opt.pin && g.iter().any(|&i| islands[i].pinned);
        let locked = pinned && opt.pin_method == PinMethod::Locked;
        let keep_scale = pinned && matches!(opt.pin_method, PinMethod::Scale | PinMethod::RotationScale);
        let fixed_rotation = pinned && matches!(opt.pin_method, PinMethod::Rotation | PinMethod::RotationScale);
        let (lo, hi) = geom::bounds(g.iter().flat_map(|&i| islands[i].points.iter().copied()));
        let factor = if keep_scale || locked { 1.0 } else { factor[g[0]] };
        let area: f64 = g.iter().map(|&i| islands[i].uv_area).sum::<f64>() * (factor as f64).powi(2);
        Item { islands: g, center: (lo + hi) * 0.5, factor, locked, fixed_scale: keep_scale || !opt.scale, fixed_rotation, rots: vec![], quarter: None, half: None, three: None, area }
    }).collect();

    // With very many islands only their boxes are packed (see `search`), so no outlines are needed.
    let fast = opt.quality == Quality::Fast;
    let boxes_only = items.len() > if fast { RASTER_LIMIT } else { RECTS_ONLY } && items.iter().all(|i| !i.locked && !i.fixed_scale);
    let shape_opt = if boxes_only { PackOptions { shape: ShapeMethod::Aabb, ..opt.clone() } } else { opt.clone() };
    // Rotations depend on each island's size relative to all of them.
    let total_area: f64 = items.iter().map(|i| i.area).sum::<f64>().max(1e-300);
    let small = islands.iter().map(|i| i.points.len()).sum::<usize>() < 4000;
    items.par_iter_mut().with_min_len(if small { usize::MAX } else { 64 }).for_each(|it| {
        let pts: Vec<Vec2> = it.islands.iter().flat_map(|&i| islands[i].points.iter().copied()).map(|p| (p - it.center) * it.factor).collect();
        let hull = geom::hull(&pts);
        if fast && boxes_only {
            boxes_of(it, opt, &hull);
            return;
        }
        let list = if it.locked || it.fixed_rotation { vec![0.0] } else {
            let a = geom::min_rect_angle(&hull).sin_cos();
            let (lo, hi) = geom::bounds(hull.iter().map(|&p| rotate(p, a)));
            let fill = (it.area / ((hi.x - lo.x) as f64 * (hi.y - lo.y) as f64).max(1e-300)) as f32;
            if fast {
                // The box lying and standing; a few curved islands also get the half turns for nesting.
                let mut v = angles(opt, &hull, fill.max(if boxes_only { 1.0 } else { 0.0 }), 0.0);
                if boxes_only { v.truncate(2); }
                v
            } else {
                angles(opt, &hull, fill, (it.area / total_area).sqrt() as f32)
            }
        };
        let turned = |by: f32| (1..list.len()).find(|&k| ((list[k] - list[0]).rem_euclid(2.0 * PI) - by).abs() < 1e-3);
        it.quarter = turned(FRAC_PI_2).or_else(|| turned(3.0 * FRAC_PI_2));
        it.half = turned(PI);
        it.three = turned(3.0 * FRAC_PI_2);
        it.rots = build_rots(it, &islands, &shape_opt, list, &hull);
    });

    // Margin.
    let long = size.max_element();
    let pad = match opt.margin_pixels {
        Some(px) => (0.5 * px / opt.texture_size as f32, 0.0),
        None => match opt.margin_method {
            MarginMethod::Fraction => (opt.margin, 0.0),
            MarginMethod::Scaled => (opt.margin * SCALED_UNIT * long, 0.0),
            MarginMethod::Add => (0.0, opt.margin),
        },
    };
    if 2.0 * pad.0 >= size.min_element() { return Err(XenError::invalid(format!("the margin ({} of the sheet) leaves no room for islands", pad.0))); }

    
    let resolution = match opt.quality {
        Quality::Fast => 256usize,
        Quality::Balanced if items.len() <= 1500 => 1024,
        _ => 2048,
    };
    let cell = long / resolution as f32;
    let cells = (((size.x / cell) + 1e-4).floor().max(1.0) as usize, ((size.y / cell) + 1e-4).floor().max(1.0) as usize);
    let sheet = Sheet { size, cells, cell, pad };

    let locked: Vec<Spans> = items.iter().filter(|i| i.locked).map(|it| {
        let tris: Vec<[[f64; 2]; 3]> = it.islands.iter().flat_map(|&i| islands[i].tris.iter().map(move |t| (i, t))).map(|(i, t)| t.map(|p| ((islands[i].points[p as usize] - origin).as_dvec2() / cell as f64).to_array())).collect();
        raster::triangles(&tris)
    }).collect();

    let movable: Vec<usize> = (0..items.len()).filter(|&i| !items[i].locked).collect();
    let (scale, placed) = if movable.is_empty() {
        (1.0, vec![])
    } else {
        // Upper bound from the area of the sheet and from the largest island in its best rotation.
        let area: f64 = movable.iter().filter(|&&i| !items[i].fixed_scale).map(|&i| items[i].area).sum::<f64>();
        let mut hi = if area > 1e-20 { ((size.x * size.y) as f64 / area).sqrt() as f32 } else { 1.0 };
        for &i in &movable {
            if items[i].fixed_scale { continue; }
            let room = size - Vec2::splat(2.0 * pad.0);
            let best = items[i].rots.iter().map(|r| (room.x / (r.size.x + 2.0 * pad.1).max(1e-12)).min(room.y / (r.size.y + 2.0 * pad.1).max(1e-12))).fold(0.0, f32::max);
            hi = hi.min(best);
        }
        let no_room = || XenError::invalid(format!("{} islands do not fit with a margin of {} UV units at any scale; lower the margin", movable.len(), 2.0 * sheet.pad(0.0)));
        if movable.iter().any(|&i| !items[i].fixed_scale) {
            search(&items, &islands, &locked, &sheet, hi, opt).ok_or_else(no_room)?
        } else {
            match try_scale(&items, &locked, &sheet, 1.0, 0..STRATEGIES) {
                Some(p) => (1.0, p),
                None if opt.scale => return Err(XenError::invalid("the islands pinned at their present size do not fit together; unpin some or use pin_method Rotation")),
                None => {
                    for it in &mut items { it.fixed_scale = false; }
                    return Err(XenError::invalid(match search(&items, &islands, &locked, &sheet, hi.max(1.0), opt) {
                        Some((n, _)) => format!("the islands do not fit at their present size; scale them by {n:.4} or let the packer scale (scale: true)"),
                        None => "the islands do not fit at their present size, nor at any scale with this margin".into(),
                    }));
                }
            }
        }
    };

    // Write back.
    let mut final_area = vec![0.0f64; islands.len()];
    for (p, &i) in placed.iter().zip(&movable) {
        let it = &items[i];
        let r = &it.rots[p.rot];
        let k = if it.fixed_scale { 1.0 } else { scale };
        let sc = r.angle.sin_cos();
        let at = origin + Vec2::new(p.pos.0, p.pos.1) * cell;
        for &j in &it.islands {
            let isl = &islands[j];
            for &(c, pt) in &isl.corners {
                let q = at + (rotate((isl.points[pt as usize] - it.center) * it.factor, sc) - r.min) * k;
                uvs[isl.mesh][c as usize] = q.clamp(origin, origin + size);
            }
            final_area[j] = isl.uv_area * ((it.factor * k) as f64).powi(2);
        }
    }
    for it in items.iter().filter(|i| i.locked) { for &j in &it.islands { final_area[j] = islands[j].uv_area; } }
    for (mi, pm) in meshes.iter_mut().enumerate() { pm.mesh.set_uv(&map_names[mi], std::mem::take(&mut uvs[mi]))?; }

    let report_charts = if matches!(opt.weights, Weights::Charts(_) | Weights::Named { .. }) {
        charts.iter().enumerate().filter_map(|(c, (name, weight))| {
            let list: Vec<usize> = (0..islands.len()).filter(|&k| island_chart[k] == c as u32).collect();
            if list.is_empty() { return None; }
            let uv: f64 = list.iter().map(|&k| final_area[k]).sum();
            let d3: f64 = list.iter().map(|&k| islands[k].area3d).sum();
            let texels_per_mm = if d3 > 0.0 { ((uv / d3).sqrt() * opt.texture_size as f64 / 1000.0) as f32 } else { 0.0 };
            Some(ChartReport { name: name.clone(), weight: *weight, islands: list.len(), faces: list.iter().map(|&k| islands[k].faces.len()).sum(), texels_per_mm })
        }).collect()
    } else { vec![] };

    Ok(PackReport { islands: islands.len(), coverage: (final_area.iter().sum::<f64>() / (size.x * size.y) as f64) as f32, scale, margin_uv: 2.0 * sheet.pad(scale), charts: report_charts })
}

/// Packs the mesh's UV islands into one sheet.
pub fn pack_islands(m: &mut Mesh, opt: &PackOptions) -> Result<PackReport> {
    pack_core(&mut [PackMesh { mesh: m, matrix: Mat4::IDENTITY, faces: None }], opt, None)
}

/// Packs the islands of several meshes into the same sheet.
pub fn pack_islands_multi(meshes: &mut [PackMesh], opt: &PackOptions) -> Result<PackReport> { pack_core(meshes, opt, None) }
