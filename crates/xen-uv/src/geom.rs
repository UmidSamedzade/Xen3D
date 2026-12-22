//! 2D helpers: convex hull, minimum area rectangle, exact-ish triangle overlap.
use xen_core::{DVec2, Vec2};

pub(crate) fn hull(points: &[Vec2]) -> Vec<Vec2> {
    // Large sets: drop what lies inside the quadrilateral of the extreme points before sorting.
    let mut p = points.to_vec();
    if p.len() > 64 {
        let mut e = [p[0]; 4];
        for &q in points {
            if q.x < e[0].x { e[0] = q; }
            if q.y < e[1].y { e[1] = q; }
            if q.x > e[2].x { e[2] = q; }
            if q.y > e[3].y { e[3] = q; }
        }
        p.retain(|&q| !(0..4).all(|i| (e[(i + 1) % 4] - e[i]).perp_dot(q - e[i]) > 0.0));
        p.extend_from_slice(&e);
    }
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    if p.len() < 3 { return p; }
    let turn = |o: Vec2, a: Vec2, b: Vec2| (a.as_dvec2() - o.as_dvec2()).perp_dot(b.as_dvec2() - o.as_dvec2());
    let mut h: Vec<Vec2> = Vec::with_capacity(p.len() + 1);
    for pass in 0..2 {
        let start = h.len();
        for i in 0..p.len() {
            let q = if pass == 0 { p[i] } else { p[p.len() - 1 - i] };
            while h.len() >= start + 2 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 { h.pop(); }
            h.push(q);
        }
        h.pop();
    }
    h
}

/// Angle that, applied as a rotation, makes the minimum area bounding rectangle of `hull` axis aligned with its long side along x.
pub(crate) fn min_rect_angle(hull: &[Vec2]) -> f32 {
    let n = hull.len();
    if n < 2 { return 0.0; }
    let mut best = (f64::MAX, 0.0f64);
    // A very round hull has thousands of edges; a sample of them is as good.
    let step = n.div_ceil(180);
    for i in (0..n).step_by(step) {
        let e = (hull[(i + 1) % n] - hull[i]).as_dvec2();
        let Some(d) = e.try_normalize() else { continue };
        let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for p in hull { let q = p.as_dvec2(); let r = DVec2::new(q.dot(d), d.perp_dot(q)); lo = lo.min(r); hi = hi.max(r); }
        let s = hi - lo;
        let area = s.x * s.y;
        if area < best.0 * (1.0 - 1e-6) {
            let mut a = -d.y.atan2(d.x);
            if s.y > s.x { a += std::f64::consts::FRAC_PI_2; }
            best = (area, a);
        }
    }
    best.1 as f32
}

pub(crate) fn rotate(p: Vec2, sin_cos: (f32, f32)) -> Vec2 { Vec2::new(p.x * sin_cos.1 - p.y * sin_cos.0, p.x * sin_cos.0 + p.y * sin_cos.1) }

pub(crate) fn bounds(points: impl IntoIterator<Item = Vec2>) -> (Vec2, Vec2) {
    points.into_iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(p), b.max(p)))
}

/// Whether the interiors of two triangles intersect by more than `eps` along every separating axis. Touching is not overlapping.
pub(crate) fn tris_overlap(a: &[DVec2; 3], b: &[DVec2; 3], eps: f64) -> bool {
    for t in [a, b] {
        for i in 0..3 {
            let e = t[(i + 1) % 3] - t[i];
            let Some(n) = e.perp().try_normalize() else { continue };
            let span = |t: &[DVec2; 3]| t.iter().map(|p| n.dot(*p - a[0])).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
            let (x, y) = (span(a), span(b));
            if x.1.min(y.1) - x.0.max(y.0) <= eps { return false; }
        }
    }
    true
}

/// Whether any two of the triangles overlap, using a uniform grid.
pub(crate) fn any_overlap(tris: &[[DVec2; 3]]) -> bool {
    if tris.len() < 2 { return false; }
    let boxes: Vec<(DVec2, DVec2)> = tris.iter().map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))).collect();
    let (lo, hi) = boxes.iter().fold((DVec2::MAX, DVec2::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let side = ((tris.len() as f64).sqrt() as usize).clamp(1, 1024);
    let cell = ((hi - lo) / side as f64).max(DVec2::splat(1e-12));
    let at = |p: DVec2| { let q = (p - lo) / cell; ((q.x as usize).min(side - 1), (q.y as usize).min(side - 1)) };
    let mut grid: Vec<Vec<u32>> = vec![vec![]; side * side];
    let eps = 1e-9 * cell.max_element();
    for (i, b) in boxes.iter().enumerate() {
        let (a, z) = (at(b.0), at(b.1));
        for y in a.1..=z.1 {
            for x in a.0..=z.0 {
                let list = &mut grid[y * side + x];
                for &j in list.iter() {
                    let o = &boxes[j as usize];
                    if o.0.x < b.1.x && b.0.x < o.1.x && o.0.y < b.1.y && b.0.y < o.1.y && at(o.0.max(b.0)) == (x, y) && tris_overlap(&tris[i], &tris[j as usize], eps) { return true; }
                }
                list.push(i as u32);
            }
        }
    }
    false
}
