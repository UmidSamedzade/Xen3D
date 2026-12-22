//! Smallest distance between the borders of different UV islands, up to 0.01.
use xen_core::{DVec2, Mesh};

fn point_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

pub fn between_islands(m: &Mesh) -> f64 {
    let uv = m.active_uv_map().unwrap();
    let mut segments: Vec<(usize, DVec2, DVec2)> = vec![];
    for (k, island) in xen_uv::islands(m, None).iter().enumerate() {
        let mut edges = std::collections::HashMap::new();
        for &f in island {
            let r = m.face(f as usize);
            for c in r.clone() {
                let n = if c + 1 == r.end { r.start } else { c + 1 };
                let (a, b) = (uv[c].as_dvec2(), uv[n].as_dvec2());
                edges.entry(m.corner_edge[c]).or_insert((0, a, b)).0 += 1;
            }
        }
        segments.extend(edges.values().filter(|e| e.0 == 1).map(|e| (k, e.1, e.2)));
    }
    segments.sort_by(|a, b| a.1.x.min(a.2.x).total_cmp(&b.1.x.min(b.2.x)));
    let mut best = 0.01f64;
    for (i, a) in segments.iter().enumerate() {
        for b in &segments[i + 1..] {
            if b.1.x.min(b.2.x) - a.1.x.max(a.2.x) > best { break; }
            if a.0 == b.0 || b.1.y.min(b.2.y) - a.1.y.max(a.2.y) > best || a.1.y.min(a.2.y) - b.1.y.max(b.2.y) > best { continue; }
            if std::env::var("GAPDBG").is_ok() {
                let d = point_segment(a.1, b.1, b.2).min(point_segment(a.2, b.1, b.2)).min(point_segment(b.1, a.1, a.2)).min(point_segment(b.2, a.1, a.2));
                if d < 1e-4 { eprintln!("islands {} {} d {d} a {:?} {:?} b {:?} {:?}", a.0, b.0, a.1, a.2, b.1, b.2); }
            }
            best = best.min(point_segment(a.1, b.1, b.2)).min(point_segment(a.2, b.1, b.2)).min(point_segment(b.1, a.1, a.2)).min(point_segment(b.2, a.1, a.2));
        }
    }
    best
}
