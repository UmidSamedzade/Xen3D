//! Drawn masks (`bpy.data.masks`) as pictures.
use rayon::prelude::*;
use serde::Deserialize;
use xen_comp::P;
use xen_core::{nodes::Node, Document, Result, XenError};

#[derive(Deserialize)] struct Point { co: [f32; 2], left: [f32; 2], right: [f32; 2], #[serde(default)] weight: f32 }
#[derive(Deserialize)] struct Spline { cyclic: bool, #[serde(default)] fill: bool, points: Vec<Point> }
#[derive(Deserialize)] struct Layer { alpha: f32, invert: bool, blend: String, falloff: String, splines: Vec<Spline> }

/// The node's masks at a size, white where they cover; feathered edges when asked for.
pub fn draw(_doc: &Document, n: &Node, size: [usize; 2], _frame: f32) -> Result<Vec<P>> {
    let layers: Vec<Layer> = serde_json::from_str(n.props.str("_xen:mask")).map_err(|e| XenError::invalid(format!("a mask that cannot be read: {e}")))?; let soft = n.input("Feather").and_then(|s| s.default.as_bool()).unwrap_or(true); let (w, h) = (size[0], size[1]);
    // Masks lie in a square as wide as the longer side, its middle in the picture's.
    let big = w.max(h) as f32; let place = |p: [f32; 2]| [(p[0] - 0.5) * big + w as f32 * 0.5, (p[1] - 0.5) * big + h as f32 * 0.5]; let mut out = vec![0f32; w * h];
    for l in &layers {
        let mut own = vec![0f32; w * h];
        for s in &l.splines {
            if s.points.len() < 2 || !(s.cyclic || s.fill) { continue; } let k = s.points.len(); let mut line: Vec<([f32; 2], f32)> = vec![]; let segments = if s.cyclic { k } else { k - 1 };
            for i in 0..segments { let (a, b) = (&s.points[i], &s.points[(i + 1) % k]); let c = [place(a.co), place(a.right), place(b.left), place(b.co)]; let long = (0..3).map(|i| (c[i + 1][0] - c[i][0]).hypot(c[i + 1][1] - c[i][1])).sum::<f32>(); let n = ((long / 2.0).ceil() as usize).clamp(4, 256); for j in 0..n { let t = j as f32 / n as f32; let u = 1.0 - t; let q = |d: usize| u * u * u * c[0][d] + 3.0 * u * u * t * c[1][d] + 3.0 * u * t * t * c[2][d] + t * t * t * c[3][d]; let f = t * t * (3.0 - 2.0 * t); line.push(([q(0), q(1)], (a.weight * (1.0 - f) + b.weight * f) * big)); } }
            // Feather lies left of the path: outside only where the points go round clockwise.
            let area: f32 = (0..line.len()).map(|i| { let (a, b) = (line[i].0, line[(i + 1) % line.len()].0); a[0] * b[1] - a[1] * b[0] }).sum(); let wide = if soft && area < 0.0 { line.iter().map(|p| p.1).fold(0.0, f32::max) } else { 0.0 };
            own.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
                // A pixel belongs to the shape when its middle does.
                let at = y as f32 + 0.5; let mut x: Vec<f32> = vec![]; for i in 0..line.len() { let (a, b) = (line[i].0, line[(i + 1) % line.len()].0); if (a[1] <= at) != (b[1] <= at) { x.push(a[0] + (at - a[1]) / (b[1] - a[1]) * (b[0] - a[0])); } } x.sort_by(f32::total_cmp);
                for p in x.as_chunks::<2>().0 { for (i, o) in row.iter_mut().enumerate() { let c = i as f32 + 0.5; if c >= p[0] && c < p[1] { *o = 1.0; } } }
                for (i, o) in row.iter_mut().enumerate() { *o = o.min(1.0); if wide <= 0.0 || *o >= 1.0 { continue; } let p = [i as f32 + 0.5, y as f32 + 0.5]; let mut best = 0f32; for j in 0..line.len() { let ((a, wa), (b, wb)) = (line[j], line[(j + 1) % line.len()]); let d = [b[0] - a[0], b[1] - a[1]]; let l = d[0] * d[0] + d[1] * d[1]; let t = if l > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 }; let r = wa * (1.0 - t) + wb * t; if r > 0.0 { best = best.max(1.0 - (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t) / r); } } if best > 0.0 { *o = o.max(ease(&l.falloff, best)); } }
            });
        }
        out.par_iter_mut().zip(own).for_each(|(o, v)| { let v = if l.invert { 1.0 - v * l.alpha } else { v * l.alpha }; *o = match l.blend.as_str() { "MERGE_SUBTRACT" => (*o * (1.0 - v)).clamp(0.0, 1.0), "ADD" => *o + v, "SUBTRACT" => *o - v, "LIGHTEN" => o.max(v), "DARKEN" => o.min(v), "MUL" => *o * v, "REPLACE" => *o * (1.0 - l.alpha) + v, "DIFFERENCE" => (*o - v).abs(), _ => *o * (1.0 - v) + v }.clamp(0.0, 1.0); });
    }
    Ok(out.into_iter().map(|v| [v, v, v, 1.0]).collect())
}
fn ease(kind: &str, x: f32) -> f32 { match kind { "SPHERE" => (x * (2.0 - x)).max(0.0).sqrt(), "ROOT" => x.sqrt(), "SHARP" => x * x, "LINEAR" => x, "INVERSE_SQUARE" => x * (2.0 - x), _ => x * x * (3.0 - 2.0 * x) } }
