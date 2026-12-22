//! UV layout measurements.
use crate::common;
use crate::geom;
use crate::*;
use std::collections::HashMap;
use xen_core::{DVec2, DVec3, Mesh, Result};

struct Tri { face: u32, uv: [DVec2; 3], area: f64, signed: f64, sigma: (f64, f64) }

const PAIR_LIMIT: usize = 100_000;

/// Singular values of the UV to surface map (surface length per UV unit).
fn singular(p: [DVec3; 3], q: [DVec2; 3], signed: f64) -> (f64, f64) {
    let (e1, e2) = (q[1] - q[0], q[2] - q[0]);
    let det = signed * 2.0;
    let du = ((p[1] - p[0]) * e2.y - (p[2] - p[0]) * e1.y) / det;
    let dv = ((p[2] - p[0]) * e1.x - (p[1] - p[0]) * e2.x) / det;
    let (a, b, c) = (du.length_squared(), du.dot(dv), dv.length_squared());
    let mid = (a + c) * 0.5;
    let spread = (((a - c) * 0.5).powi(2) + b * b).sqrt();
    let big = mid + spread;
    // The small root through the determinant keeps its precision.
    let small = if big > 0.0 { (a * c - b * b).max(0.0) / big } else { 0.0 };
    (big.sqrt(), small.sqrt())
}

fn count_overlaps(tris: &[Tri]) -> usize {
    let n = tris.len();
    if n < 2 { return 0; }
    let boxes: Vec<(DVec2, DVec2)> = tris.iter().map(|t| (t.uv[0].min(t.uv[1]).min(t.uv[2]), t.uv[0].max(t.uv[1]).max(t.uv[2]))).collect();
    let (lo, hi) = boxes.iter().fold((DVec2::MAX, DVec2::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let mean = boxes.iter().map(|b| (b.1 - b.0).max_element()).sum::<f64>() / n as f64;
    let cell = mean.max((hi - lo).max_element() / 1024.0).max(1e-12);
    let key = |p: DVec2| (((p.x - lo.x) / cell) as i64, ((p.y - lo.y) / cell) as i64);
    let mut grid: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
    let mut pairs = 0;
    for (i, b) in boxes.iter().enumerate() {
        let (a, z) = (key(b.0), key(b.1));
        for y in a.1..=z.1 {
            for x in a.0..=z.0 {
                let list = grid.entry((x, y)).or_default();
                for &j in list.iter() {
                    let o = &boxes[j as usize];
                    if o.0.x >= b.1.x || b.0.x >= o.1.x || o.0.y >= b.1.y || b.0.y >= o.1.y { continue; }
                    // Count a pair only in the first cell both boxes reach.
                    if key(o.0.max(b.0)) != (x, y) { continue; }
                    if geom::tris_overlap(&tris[i].uv, &tris[j as usize].uv, 1e-7) {
                        pairs += 1;
                        if pairs >= PAIR_LIMIT { return pairs; }
                    }
                }
                list.push(i as u32);
            }
        }
    }
    pairs
}

/// (covered fraction of 0..1, fraction of covered samples hit twice or more)
fn sample(tris: &[Tri], size: usize) -> (f32, f32) {
    let mut hits = vec![0u8; size * size];
    let s = size as f64;
    for t in tris {
        let mut p = t.uv.map(|v| v * s);
        if t.signed < 0.0 { p.swap(1, 2); }
        let lo = p[0].min(p[1]).min(p[2]).max(DVec2::ZERO);
        let hi = p[0].max(p[1]).max(p[2]).min(DVec2::splat(s));
        for y in (lo.y - 0.5).ceil().max(0.0) as usize..size {
            let yc = y as f64 + 0.5;
            if yc > hi.y { break; }
            for x in (lo.x - 0.5).ceil().max(0.0) as usize..size {
                let c = DVec2::new(x as f64 + 0.5, yc);
                if c.x > hi.x { break; }
                // Top-left rule: a sample on a shared edge belongs to one triangle.
                let inside = (0..3).all(|k| {
                    let (a, b) = (p[k], p[(k + 1) % 3]);
                    let e = b - a;
                    let v = e.perp_dot(c - a);
                    v > 0.0 || (v == 0.0 && (e.y < 0.0 || (e.y == 0.0 && e.x < 0.0)))
                });
                if inside { let h = &mut hits[y * size + x]; *h = h.saturating_add(1); }
            }
        }
    }
    let covered = hits.iter().filter(|&&h| h > 0).count();
    let twice = hits.iter().filter(|&&h| h > 1).count();
    (covered as f32 / (size * size) as f32, if covered > 0 { twice as f32 / covered as f32 } else { 0.0 })
}

/// Measurements of the active UV map at 1024 texels.
pub fn stats(m: &Mesh) -> Result<UvStats> { stats_with(m, &StatsOptions::default()) }

pub fn stats_with(m: &Mesh, opt: &StatsOptions) -> Result<UvStats> {
    let uv = m.active_uv_map().ok_or_else(|| xen_core::XenError::invalid(format!("mesh '{}' has no UV map; unwrap or project it first", m.name)))?;
    if let Some(c) = uv.iter().position(|p| !p.is_finite()) { return Err(xen_core::XenError::invalid(format!("UV of corner {c} is not finite"))); }
    let islands = common::uv_islands(m, uv, None);
    let mut island_of = vec![0u32; m.faces_len()];
    for (k, f) in islands.iter().enumerate() { for &f in f { island_of[f as usize] = k as u32; } }
    let tris: Vec<Tri> = m.loop_tris().iter().map(|t| {
        let p = t.corners.map(|c| opt.matrix.transform_point3(m.positions[m.corner_vert[c as usize] as usize]).as_dvec3());
        let q = t.corners.map(|c| uv[c as usize].as_dvec2());
        let signed = (q[1] - q[0]).perp_dot(q[2] - q[0]) * 0.5;
        let area = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
        let sigma = if signed.abs() > 1e-16 { singular(p, q, signed) } else { (f64::INFINITY, 0.0) };
        Tri { face: t.face, uv: q, area, signed, sigma }
    }).collect();

    let mut out = UvStats { islands: islands.len(), faces: m.faces_len(), ..Default::default() };
    let total_3d: f64 = tris.iter().map(|t| t.area).sum();
    let total_uv: f64 = tris.iter().map(|t| t.signed.abs()).sum();
    out.uv_area = total_uv as f32;
    out.out_of_bounds = uv.iter().filter(|p| p.min_element() < -1e-6 || p.max_element() > 1.0 + 1e-6).count();
    (out.coverage, out.overlap) = sample(&tris, 2048);
    out.overlapping_pairs = count_overlaps(&tris);

    let ratio = if total_3d > 0.0 { total_uv / total_3d } else { 0.0 };
    let mut face_uv = vec![0.0f64; m.faces_len()];
    let mut face_signed = vec![0.0f64; m.faces_len()];
    let mut face_3d = vec![0.0f64; m.faces_len()];
    let mut thin = vec![false; m.faces_len()];
    let mut per_island = vec![(0.0f64, 0.0f64); islands.len()];
    let (mut area_sum, mut angle_sum, mut l2, mut weight) = (0.0, 0.0, 0.0, 0.0);
    for t in &tris {
        let f = t.face as usize;
        face_uv[f] += t.signed.abs();
        face_signed[f] += t.signed;
        face_3d[f] += t.area;
        let i = island_of[f] as usize;
        per_island[i].0 += t.area;
        per_island[i].1 += t.signed.abs();
        // Slivers below a millionth of the mean triangle say nothing about the layout.
        if t.area <= total_3d / tris.len() as f64 * 1e-6 { continue; }
        let (s1, s2) = t.sigma;
        if !(s2 > 0.0) || s1 > 100.0 * s2 { thin[f] = true; }
        if s2 > 0.0 && ratio > 0.0 {
            area_sum += t.area * (t.signed.abs() / t.area / ratio).ln().abs();
            angle_sum += t.area * ((s1 / s2 + s2 / s1) * 0.5 - 1.0);
            l2 += t.area * (s1 * s1 + s2 * s2) * 0.5;
            weight += t.area;
        }
    }
    if weight > 0.0 {
        out.area_stretch = (area_sum / weight) as f32;
        out.angle_stretch = (angle_sum / weight) as f32;
        out.l2_stretch = ((l2 / weight).sqrt() * ratio.sqrt()) as f32;
    }
    let tiny_3d = if m.faces_len() > 0 { total_3d / m.faces_len() as f64 * 1e-6 } else { 0.0 };
    for f in 0..m.faces_len() {
        if face_signed[f] < -1e-14 { out.flipped_faces += 1; }
        // Under 1/400 of the typical texels per metre (a twentieth each way) counts as squashed away.
        if face_3d[f] > tiny_3d && (thin[f] || face_uv[f] <= face_3d[f] * ratio / 400.0) { out.collapsed.push(f as u32); }
    }
    out.collapsed_faces = out.collapsed.len();
    let size = opt.texture_size as f64;
    let density = |d3: f64, uv: f64| if d3 > 0.0 { ((uv / d3).sqrt() * size) as f32 } else { 0.0 };
    out.texel_density = density(total_3d, total_uv);
    let each: Vec<f32> = per_island.iter().filter(|i| i.0 > tiny_3d).map(|i| density(i.0, i.1)).collect();
    out.texel_density_min = each.iter().copied().fold(f32::INFINITY, f32::min);
    out.texel_density_max = each.iter().copied().fold(0.0, f32::max);
    if each.is_empty() { out.texel_density_min = 0.0; }
    Ok(out)
}
