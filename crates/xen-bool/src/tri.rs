//! Exact triangulation of a projected polygon.

/// Points must have coordinates under 2^62. Returns n - 2 triangles whatever the input, and how many of them had to face backward or be flat.
pub fn ear_clip(q: &[[i64; 2]]) -> (Vec<[u32; 3]>, usize) {
    let n = q.len(); let mut out = Vec::with_capacity(n.saturating_sub(2)); if n < 3 { return (out, 0); }
    let o = |a: u32, b: u32, c: u32| -> i128 { let (a, b, c) = (q[a as usize], q[b as usize], q[c as usize]); (b[0] - a[0]) as i128 * (c[1] - a[1]) as i128 - (b[1] - a[1]) as i128 * (c[0] - a[0]) as i128 };
    if n == 3 { out.push([0, 1, 2]); return (out, (o(0, 1, 2) <= 0) as usize); }
    let mut next: Vec<u32> = (1..=n as u32).map(|i| i % n as u32).collect(); let mut prev: Vec<u32> = (0..n as u32).map(|i| (i + n as u32 - 1) % n as u32).collect();
    // Only corners that do not turn left can lie inside an ear.
    let mut dent: Vec<bool> = (0..n as u32).map(|i| o(prev[i as usize], i, next[i as usize]) <= 0).collect();
    let mut dents: Vec<u32> = (0..n as u32).filter(|&i| dent[i as usize]).collect();
    // A corner that is nearly straight makes a sliver that can point anywhere, so those wait until nothing else is left.
    let thin = |a: u32, b: u32, c: u32| { let l = |a: u32, b: u32| { let (a, b) = (q[a as usize], q[b as usize]); let (x, y) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64); x * x + y * y }; (o(a, b, c) as f64) < 1e-4 * l(a, b).max(l(b, c)).max(l(c, a)) };
    let (mut i, mut left, mut idle, mut bad) = (0u32, n, 0, 0);
    while left > 3 {
        let (a, c) = (prev[i as usize], next[i as usize]);
        let ear = !dent[i as usize] && (idle >= left || !thin(a, i, c)) && {
            let (pa, pb, pc) = (q[a as usize], q[i as usize], q[c as usize]);
            let lo = [pa[0].min(pb[0]).min(pc[0]), pa[1].min(pb[1]).min(pc[1])]; let hi = [pa[0].max(pb[0]).max(pc[0]), pa[1].max(pb[1]).max(pc[1])];
            !dents.iter().any(|&p| { let x = q[p as usize]; dent[p as usize] && x[0] >= lo[0] && x[0] <= hi[0] && x[1] >= lo[1] && x[1] <= hi[1] && p != a && p != c && x != pa && x != pb && x != pc && o(a, i, p) >= 0 && o(i, c, p) >= 0 && o(c, a, p) >= 0 })
        };
        if !ear && idle < 2 * left { idle += 1; i = c; continue; }
        if !ear {
            // Not a simple polygon: cut the flattest corner so that the count and the outline still come out right.
            let mut best = (u128::MAX, i); let mut k = i; for _ in 0..left { let s = o(prev[k as usize], k, next[k as usize]).unsigned_abs(); if s < best.0 { best = (s, k); } k = next[k as usize]; }
            i = best.1; bad += 1;
        }
        let (a, c) = (prev[i as usize], next[i as usize]);
        out.push([a, i, c]); next[a as usize] = c; prev[c as usize] = a; dent[i as usize] = false; left -= 1; idle = 0;
        for k in [a, c] { let was = dent[k as usize]; let is = o(prev[k as usize], k, next[k as usize]) <= 0; dent[k as usize] = is; if is && !was { dents.push(k); } }
        if dents.len() > 16 && dents.len() > left { dents.retain(|&d| dent[d as usize]); }
        // Skipping one corner gives halving instead of a fan of slivers.
        i = next[c as usize];
    }
    let (a, c) = (prev[i as usize], next[i as usize]); if o(a, i, c) <= 0 { bad += 1; } out.push([a, i, c]);
    (out, bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(q: &[[i64; 2]], t: &[[u32; 3]]) -> i128 { t.iter().map(|t| { let [a, b, c] = t.map(|i| q[i as usize].map(|x| x as i128)); (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) }).sum() }
    #[test]
    fn collinear_points_give_no_flat_triangles() {
        let q = [[0, 0], [1, 0], [2, 0], [4, 0], [4, 4], [2, 4], [0, 4], [0, 1]]; let (t, bad) = ear_clip(&q); assert_eq!((t.len(), bad, area(&q, &t)), (6, 0, 32));
        let q = [[0, 0], [1, 0], [2, 0], [3, 0], [0, 3]]; let (t, bad) = ear_clip(&q); assert_eq!((t.len(), bad, area(&q, &t)), (3, 0, 9));
    }
    #[test]
    fn stars_and_combs() {
        for n in [10usize, 57, 1000] {
            let q: Vec<[i64; 2]> = (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU; let r = if i % 2 == 0 { 1e9 } else { 3e8 }; [(a.cos() * r) as i64, (a.sin() * r) as i64] }).collect();
            let (t, bad) = ear_clip(&q); assert_eq!(bad, 0); assert_eq!(t.len(), n - 2);
            let shoelace: i128 = (0..n).map(|i| { let (a, b) = (q[i], q[(i + 1) % n]); a[0] as i128 * b[1] as i128 - a[1] as i128 * b[0] as i128 }).sum(); assert_eq!(area(&q, &t), shoelace);
        }
        let mut q = vec![]; for i in 0..200 { q.push([i * 10, 0]); q.push([i * 10 + 3, 1000]); q.push([i * 10 + 6, 1000]); } q.push([2000, 0]); q.push([2000, -5]); q.push([0, -5]);
        q.reverse(); let (t, bad) = ear_clip(&q); assert_eq!(bad, 0); assert!(area(&q, &t) > 0);
    }
}
