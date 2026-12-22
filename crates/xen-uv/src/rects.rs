//! Skyline packing of bounding rectangles, in exact coordinates: thousands of small islands in milliseconds, and a
//! first scale for the raster search.

/// Places rectangles (already including their margins) bottom left, tallest first, into `w` x `h`.
/// `turn` allows a quarter turn. Returns (x, y, turned) per rectangle, or None when they do not all fit.
pub(crate) fn skyline(sizes: &[(f64, f64)], order: &[u32], w: f64, h: f64, turn: bool) -> Option<Vec<(f64, f64, bool)>> {
    // Segments (x, width, height) from left to right.
    let mut line: Vec<(f64, f64, f64)> = vec![(0.0, w, 0.0)];
    let mut out = vec![(0.0, 0.0, false); sizes.len()];
    let eps = w * 1e-9;
    let narrowest = sizes.iter().map(|s| if turn { s.0.min(s.1) } else { s.0 }).fold(f64::MAX, f64::min);
    for &i in order {
        let (rw, rh) = sizes[i as usize];
        // (top, waste, x, y, segment, turned)
        let mut best: Option<(f64, f64, f64, f64, usize, bool)> = None;
        for turned in [false, true] {
            if turned && !turn { break; }
            let (a, b) = if turned { (rh, rw) } else { (rw, rh) };
            for s in 0..line.len() {
                let x = line[s].0;
                if x + a > w + eps { break; }
                // The first segment alone already rules many positions out.
                if line[s].2 + b > h + eps || best.is_some_and(|c| line[s].2 + b > c.0) { continue; }
                let mut y = 0.0f64;
                let (mut k, mut left, mut under) = (s, a, 0.0);
                while left > eps && k < line.len() {
                    y = y.max(line[k].2);
                    let take = line[k].1.min(left);
                    under += take * line[k].2;
                    left -= take;
                    k += 1;
                }
                if y + b > h + eps || best.is_some_and(|c| y + b > c.0) { continue; }
                let waste = y * a - under;
                if best.is_none_or(|c| (y + b, waste, x) < (c.0, c.1, c.2)) { best = Some((y + b, waste, x, y, s, turned)); }
            }
        }
        let (top, _, x, y, s, turned) = best?;
        let a = if turned { rh } else { rw };
        out[i as usize] = (x, y, turned);
        // Replace the covered stretch of the skyline.
        let end = x + a;
        let mut k = s;
        while k < line.len() && line[k].0 + line[k].1 <= end + eps { k += 1; }
        let mut add = vec![(x, a, top)];
        if k < line.len() && line[k].0 < end - eps {
            let (lx, lw, lh) = line[k];
            add.push((end, lx + lw - end, lh));
            k += 1;
        }
        line.splice(s..k, add);
        // Raise pits too narrow for any rectangle to their lower neighbour (nothing is lost), then merge level neighbours.
        let from = s.saturating_sub(1);
        for j in from..(s + 3).min(line.len()) {
            if line[j].1 >= narrowest - eps { continue; }
            let left = if j > 0 { line[j - 1].2 } else { f64::MAX };
            let right = line.get(j + 1).map_or(f64::MAX, |n| n.2);
            let level = left.min(right);
            if level < f64::MAX && level > line[j].2 { line[j].2 = level; }
        }
        let mut j = from.saturating_sub(1);
        while j + 1 < line.len() && j <= s + 3 {
            if (line[j].2 - line[j + 1].2).abs() <= eps { line[j].1 += line[j + 1].1; line.remove(j + 1); } else { j += 1; }
        }
    }
    Some(out)
}

/// Next fit shelves for very many rectangles (already sorted tallest first, lying flat): linear time.
pub(crate) fn shelves(sizes: &[(f64, f64)], order: &[u32], w: f64, h: f64, turn: bool) -> Option<Vec<(f64, f64, bool)>> {
    let mut out = vec![(0.0, 0.0, false); sizes.len()];
    let (mut x, mut y, mut tall) = (0.0f64, 0.0f64, 0.0f64);
    for &i in order {
        let (mut a, mut b) = sizes[i as usize];
        let turned = turn && b > a;
        if turned { std::mem::swap(&mut a, &mut b); }
        if x + a > w {
            y += tall;
            x = 0.0;
            tall = 0.0;
        }
        tall = tall.max(b);
        if a > w || y + tall > h { return None; }
        out[i as usize] = (x, y, turned);
        x += a;
    }
    Some(out)
}

/// MaxRects, best short side fit (Jylanki 2010): denser than a skyline for a few hundred rectangles.
pub(crate) fn maxrects(sizes: &[(f64, f64)], order: &[u32], w: f64, h: f64, turn: bool, tight: bool) -> Option<Vec<(f64, f64, bool)>> {
    // Maximal free rectangles (x, y, width, height).
    let mut free = vec![(0.0f64, 0.0f64, w, h)];
    let mut out = vec![(0.0, 0.0, false); sizes.len()];
    let mut next = Vec::new();
    for &i in order {
        let (rw, rh) = sizes[i as usize];
        let mut best: Option<(f64, f64, f64, f64, bool)> = None;
        for &(x, y, fw, fh) in &free {
            for turned in [false, true] {
                if turned && !turn { break; }
                let (a, b) = if turned { (rh, rw) } else { (rw, rh) };
                if a > fw || b > fh { continue; }
                // Lowest top first and then the tighter fit, or the other way round.
                let (top, side) = (y + b, (fw - a).min(fh - b));
                let score = if tight { (side, top) } else { (top, side) };
                if best.is_none_or(|c| (score.0, score.1, x) < (c.0, c.1, c.2)) { best = Some((score.0, score.1, x, y, turned)); }
            }
        }
        let (_, _, x, y, turned) = best?;
        let (a, b) = if turned { (rh, rw) } else { (rw, rh) };
        out[i as usize] = (x, y, turned);
        next.clear();
        free.retain(|&(fx, fy, fw, fh)| {
            if x >= fx + fw || x + a <= fx || y >= fy + fh || y + b <= fy { return true; }
            if x > fx { next.push((fx, fy, x - fx, fh)); }
            if x + a < fx + fw { next.push((x + a, fy, fx + fw - x - a, fh)); }
            if y > fy { next.push((fx, fy, fw, y - fy)); }
            if y + b < fy + fh { next.push((fx, y + b, fw, fy + fh - y - b)); }
            false
        });
        let inside = |p: (f64, f64, f64, f64), q: (f64, f64, f64, f64)| p.0 >= q.0 && p.1 >= q.1 && p.0 + p.2 <= q.0 + q.2 && p.1 + p.3 <= q.1 + q.3;
        for k in 0..next.len() {
            let p = next[k];
            if free.iter().any(|&q| inside(p, q)) || next.iter().enumerate().any(|(j, &q)| j != k && inside(p, q) && (j < k || !inside(q, p))) { continue; }
            free.push(p);
        }
    }
    Some(out)
}
