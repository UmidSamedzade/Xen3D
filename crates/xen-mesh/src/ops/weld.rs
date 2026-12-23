//! Merging vertices.
use super::*;
use crate::edit::*;
use rayon::prelude::*;
use std::collections::HashMap;

#[inline] fn mixh(mut x: u64) -> u64 { x = (x ^ (x >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15); x ^ (x >> 29) }

/// Vertex -> the vertex it would weld to (itself: stays): the lowest-numbered one within `dist` that itself stays.
pub fn find_doubles(m: &Mesh, verts: Option<&[u32]>, dist: f32) -> Vec<u32> {
    let n = m.verts_len(); let mut target: Vec<u32> = (0..n as u32).collect(); if n == 0 || dist.is_nan() || dist < 0.0 { return target; }
    let Some((lo, hi)) = m.bounds() else { return target }; let (lo, d) = (lo.as_dvec3(), dist as f64); let ext = (hi.as_dvec3() - lo).max_element();
    let inv = 1.0 / (d * 8.0).max(ext * 1e-9).max(1e-300); let r = d * (1.0 + 1e-6) + ext * 1e-12; let r2 = dist * dist;
    let hash = |k: [i64; 3]| mixh(mixh(mixh((k[0] as u64).wrapping_add(1)).wrapping_add(k[1] as u64)).wrapping_add(k[2] as u64)).wrapping_mul(0xD6E8_FEB8_6659_FD93) & !0xFFFF_FFFF; let cell = |p: DVec3| { let c = (p * inv).floor(); [c.x as i64, c.y as i64, c.z as i64] };
    let list = verts.map(|v| { let mut l: Vec<u32> = v.iter().copied().filter(|&v| (v as usize) < n).collect(); l.sort_unstable(); l.dedup(); l }); let count = list.as_ref().map_or(n, |l| l.len()); if count == 0 { return target; } let item = |i: usize| list.as_ref().map_or(i as u32, |l| l[i]);
    // Every point under the hash of its cell, and where each range of hashes starts.
    let mut key: Vec<u64> = (0..count).into_par_iter().with_min_len(PAR).map(|i| { let v = item(i); hash(cell(m.positions[v as usize].as_dvec3() - lo)) | v as u64 }).collect(); key.par_sort_unstable();
    let bits = (count as u64).next_power_of_two().trailing_zeros().clamp(1, 30); let mut start = vec![0u32; (1usize << bits) + 1]; for k in &key { start[(k >> (64 - bits)) as usize + 1] += 1; } for i in 1..start.len() { start[i] += start[i - 1]; }
    // The lowest-numbered neighbour under v that `ok` accepts, or v.
    let low = |v: u32, ok: &dyn Fn(u32) -> bool| -> u32 {
        let q = m.positions[v as usize]; let p = q.as_dvec3() - lo; let (a, b) = (cell(p - r), cell(p + r)); let mut best = v;
        for x in a[0]..=b[0] { for y in a[1]..=b[1] { for z in a[2]..=b[2] { let h = hash([x, y, z]); let k = (h >> (64 - bits)) as usize; for &e in &key[start[k] as usize..start[k + 1] as usize] { let e = e as u32; if e < best && m.positions[e as usize].distance_squared(q) <= r2 && ok(e) { best = e; } } } } } best
    };
    // Whoever has no lower neighbour stays. Whoever's lowest neighbour stays joins it. Only the ends of longer chains need their turn, in order.
    let first: Vec<u32> = key.par_iter().with_min_len(512).map(|&k| low(k as u32, &|_| true)).collect(); for (&k, &f) in key.iter().zip(&first) { target[k as u32 as usize] = f; }
    let open: Vec<u32> = (0..count).into_par_iter().with_min_len(PAR).map(&item).filter(|&v| { let t = target[v as usize]; t != v && target[t as usize] != t }).collect(); for v in open { let t = low(v, &|e| target[e as usize] == e); target[v as usize] = t; }
    target
}
/// Welds vertices within `dist` onto the lowest-numbered one of each cluster. Returns how many went.
pub fn remove_doubles(m: &mut Mesh, verts: Option<&[u32]>, dist: f32) -> Result<usize> {
    if dist.is_nan() || dist < 0.0 { return Err(XenError::invalid(format!("merge distance is {dist}; it must be 0 or more"))); }
    if let Some(v) = verts { flags(m.verts_len(), v, "vertex")?; }
    let t = find_doubles(m, verts, dist); let gone = t.iter().enumerate().filter(|(i, t)| *i != **t as usize).count(); if gone > 0 { weld(m, &t)?; } Ok(gone)
}
/// Merges each vertex into `target[vertex]` (chains are followed). Faces that fold onto themselves split, those under 3 corners and repeats of
/// another face go; the edges they leave stay.
pub fn weld(m: &mut Mesh, target: &[u32]) -> Result<()> {
    let n = m.verts_len(); if target.len() != n { return Err(XenError::invalid(format!("weld needs one target for each of the {n} vertices, got {}", target.len()))); }
    if let Some(t) = target.iter().find(|t| **t as usize >= n) { return Err(XenError::invalid(format!("weld target {t} does not exist"))); }
    let mut t = target.to_vec();
    for i in 0..n { if t[t[i] as usize] == t[i] { continue; } let mut k = i as u32; let mut steps = 0; while t[k as usize] != k { k = t[k as usize]; steps += 1; if steps > n { return Err(XenError::invalid(format!("weld targets of vertex {i} go round in a circle"))); } } let mut j = i as u32; while t[j as usize] != j { let x = t[j as usize]; t[j as usize] = k; j = x; } }
    if t.iter().enumerate().all(|(i, t)| i == *t as usize) { return Ok(()); }
    reweave(m, &t, &HashMap::new(), &HashMap::new(), false); Ok(())
}
/// [`weld`]; corners that fall together get the mean of their values.
pub fn weld_mean(m: &mut Mesh, target: &[u32]) -> Result<()> { let n = m.verts_len(); if target.len() != n || target.iter().any(|t| *t as usize >= n || target[*t as usize] != *t) { return Err(XenError::invalid("weld needs one target for each vertex, and targets that stay")); } reweave(m, target, &HashMap::new(), &HashMap::new(), true); Ok(()) }
/// Collapses edges into their middle, connected groups into one vertex.
pub fn collapse(m: &mut Mesh, edges: &[u32]) -> Result<()> {
    let sel = flags(m.edges_len(), edges, "edge")?; let mut t: Vec<u32> = (0..m.verts_len() as u32).collect();
    for (e, _) in m.edges.iter().zip(&sel).filter(|x| *x.1) { union(&mut t, e[0], e[1]); }
    // Each edge brings both its ends to the mean.
    let mut s: HashMap<u32, (DVec3, u32)> = HashMap::new(); for (e, _) in m.edges.iter().zip(&sel).filter(|x| *x.1) { let r = root(&mut t, e[0]); let s = s.entry(r).or_default(); for v in e { s.0 += m.positions[*v as usize].as_dvec3(); s.1 += 1; } } for i in 0..t.len() as u32 { t[i as usize] = root(&mut t, i); }
    let mid = s.into_iter().map(|(r, (p, n))| (r, (p / n as f64).as_vec3())).collect(); reweave(m, &t, &mid, &HashMap::new(), true); Ok(())
}
pub fn root(p: &mut [u32], mut i: u32) -> u32 { while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; } i }
pub fn union(p: &mut [u32], a: u32, b: u32) -> bool { let (a, b) = (root(p, a), root(p, b)); if a == b { return false; } p[a.max(b) as usize] = a.min(b); true }
/// Flattens the union-find and returns each merged group's mean point.
fn centres(m: &Mesh, t: &mut [u32]) -> HashMap<u32, Vec3> {
    let mut g: HashMap<u32, (DVec3, u32)> = HashMap::new();
    for i in 0..t.len() as u32 { let r = root(t, i); t[i as usize] = r; if r != i { let x = g.entry(r).or_insert((m.positions[r as usize].as_dvec3(), 1)); x.0 += m.positions[i as usize].as_dvec3(); x.1 += 1; } }
    g.into_iter().map(|(k, (s, n))| (k, (s / n as f64).as_vec3())).collect()
}
/// Points put on an edge: (fraction from the edge's first vertex, the existing vertex that goes there).
type Cuts = HashMap<u32, SmallVec<[(f32, u32); 2]>>;
/// Rewrites every face through `t` (flat vertex -> vertex), with `cuts` on edges. `mean`: a merged corner averages the corner data of its run, else keeps the last.
fn reweave(m: &mut Mesh, t: &[u32], moved: &HashMap<u32, Vec3>, cuts: &Cuts, mean: bool) {
    let src = std::mem::take(m); let mut b = Builder::with_verts(&src); for (&v, &p) in moved { b.positions[v as usize] = p; }
    b.edges.reserve(src.edges_len());
    for (i, e) in src.edges.iter().enumerate() {
        let mut a = t[e[0] as usize]; let mut from = i as u32;
        if let Some(c) = cuts.get(&(i as u32)) { for &(_, v) in c { let v = t[v as usize]; if v != a { b.edge(a, v, from); from = copy(i as u32); a = v; } } }
        let z = t[e[1] as usize]; if a != z { b.edge(a, z, from); }
    }
    // Untouched faces, those that only change vertex numbers, and those that fold or get cut.
    let state: Vec<u8> = (0..src.faces_len()).into_par_iter().with_min_len(PAR).map(|f| { let r = src.face(f); let v = &src.corner_vert[r.clone()]; if !cuts.is_empty() && src.corner_edge[r].iter().any(|e| cuts.contains_key(e)) { return 2; } if v.iter().all(|&v| t[v as usize] == v) { return 0; }
        if v.len() <= 16 { if (1..v.len()).any(|i| { let x = t[v[i] as usize]; v[..i].iter().any(|&u| t[u as usize] == x) }) { 2 } else { 1 } } else { let mut o: Vec<u32> = v.iter().map(|&v| t[v as usize]).collect(); o.sort_unstable(); if o.windows(2).any(|w| w[0] == w[1]) { 2 } else { 1 } } }).collect();
    b.reserve_faces(src.faces_len(), src.corners_len());
    // Pieces of changed faces, and the hashes of their vertex sets to look for repeats.
    let mut pieces: Vec<(u32, Vec<(u32, u32)>)> = vec![]; let sum = |v: &mut dyn Iterator<Item = u32>| v.map(|v| mixh(v as u64 + 1)).fold(0u64, u64::wrapping_add);
    let mut ring: Vec<(u32, u32)> = vec![]; let mut stack: Vec<(u32, u32)> = vec![]; let mut seen: HashMap<u32, usize> = HashMap::new();
    for f in (0..src.faces_len()).filter(|&f| state[f] == 2) {
        ring.clear(); let r = src.face(f); let mut run: Mix = Mix::new();
        for c in r.clone() {
            let nc = if c + 1 == r.end { r.start } else { c + 1 }; let (v, w) = (t[src.corner_vert[c] as usize], t[src.corner_vert[nc] as usize]); run.push((c as u32, 1.0));
            let push = |v: u32, run: &mut Mix, ring: &mut Vec<(u32, u32)>, b: &mut Builder| { let code = if run.len() == 1 { run[0].0 } else if mean { b.cmix(run.clone()) } else { run[run.len() - 1].0 }; ring.push((v, code)); run.clear(); };
            let e = src.corner_edge[c]; let cut = cuts.get(&e).filter(|c| !c.is_empty());
            if v == w && cut.is_none() { continue; }
            push(v, &mut run, &mut ring, &mut b);
            if let Some(cut) = cut { let back = src.edges[e as usize][0] != src.corner_vert[c]; let mut last = v; let mut put = |&(k, u): &(f32, u32)| { let u = t[u as usize]; if u != last && u != w { let k = if back { 1.0 - k } else { k }; let code = b.cmix(Mix::from_slice(&[(c as u32, 1.0 - k), (nc as u32, k)])); ring.push((u, code)); last = u; } }; if back { cut.iter().rev().for_each(&mut put) } else { cut.iter().for_each(&mut put) } }
        }
        if mean && !run.is_empty() && let Some(first) = ring.first_mut() { b.corner_sources(first.1, 1.0, &mut run); first.1 = b.cmix(run.clone()); }
        // Split where the loop meets itself.
        stack.clear(); seen.clear();
        for &(v, c) in &ring {
            if let Some(&k) = seen.get(&v) { let p: Vec<_> = stack.drain(k..).collect(); for x in &p { seen.remove(&x.0); } if p.len() > 2 { pieces.push((f as u32, p)); } }
            seen.insert(v, stack.len()); stack.push((v, c));
        }
        if stack.len() > 2 { pieces.push((f as u32, stack.clone())); }
    }
    // Repeats: equal vertex sets. Untouched faces always stay; of the others the first does, unless it repeats an untouched one.
    let nf = src.faces_len(); let verts = |id: u32| -> Vec<u32> { let mut v: Vec<u32> = if (id as usize) < nf { src.face_verts(id as usize).iter().map(|&v| t[v as usize]).collect() } else { pieces[id as usize - nf].1.iter().map(|x| x.0).collect() }; v.sort_unstable(); v };
    let mut all: Vec<(u64, u32)> = (0..nf).into_par_iter().with_min_len(PAR).filter(|&f| state[f] < 2).map(|f| (sum(&mut src.face_verts(f).iter().map(|&v| t[v as usize])), f as u32)).collect(); all.extend(pieces.iter().enumerate().map(|(i, p)| (sum(&mut p.1.iter().map(|x| x.0)), (nf + i) as u32))); all.par_sort_unstable();
    let same: Vec<usize> = (1..all.len()).into_par_iter().with_min_len(PAR).filter(|&i| all[i].0 == all[i - 1].0).collect(); let mut gone: std::collections::HashSet<u32> = Default::default(); let mut k = 0;
    while k < same.len() {
        let a = same[k] - 1; let mut z = same[k]; k += 1; while k < same.len() && same[k] == z + 1 { z += 1; k += 1; }
        let owner = |id: u32| if (id as usize) < nf { id } else { pieces[id as usize - nf].0 }; let mut ids: Vec<u32> = all[a..=z].iter().map(|x| x.1).collect(); ids.sort_by_key(|&i| ((i as usize) >= nf || state[i as usize] != 0, owner(i), i));
        let mut have: std::collections::HashSet<Vec<u32>> = Default::default(); for i in ids { let new = have.insert(verts(i)); if !new && !((i as usize) < nf && state[i as usize] == 0) { gone.insert(i); } }
    }
    let mut p = (nf as u32..).zip(pieces.iter()).peekable();
    for f in 0..nf {
        if state[f] < 2 { if gone.is_empty() || !gone.contains(&(f as u32)) { b.keep_face_as(f, t); } continue; } let mut from = f as u32;
        while let Some((id, (_, piece))) = p.next_if(|x| x.1.0 == f as u32) { if gone.contains(&id) { continue; } b.face(from, piece.iter().copied()); from = copy(f as u32); }
    }
    let keep: Vec<bool> = t.iter().enumerate().map(|(i, t)| i == *t as usize).collect(); b.drop_verts(&keep); *m = b.finish();
}

/// Removes edges no longer than `dist` and corners that fold back within `dist` of their neighbour, so slivers and zero-area faces go while the
/// faces round them stay joined.
pub fn dissolve_degenerate(m: &mut Mesh, edges: Option<&[u32]>, dist: f32) -> Result<()> {
    if dist.is_nan() || dist < 0.0 { return Err(XenError::invalid(format!("distance is {dist}; it must be 0 or more"))); }
    const MARK: &str = ".xen_dd"; let mark = match edges { Some(l) => { let f = flags(m.edges_len(), l, "edge")?; m.set_attr(MARK, Domain::Edge, AttrData::Bool(f))?; true } None => false };
    let d = dist as f64;
    for _ in 0..256 {
        let on = |m: &Mesh, e: u32| !mark || m.bools(MARK, Domain::Edge).is_none_or(|b| b[e as usize]); let mm = &*m;
        // Short edges first.
        let short: Vec<u32> = (0..m.edges_len() as u32).into_par_iter().with_min_len(PAR).filter(|&e| { let [a, b] = mm.edges[e as usize].map(|v| mm.positions[v as usize].as_dvec3()); a.distance_squared(b) <= d * d && on(mm, e) }).collect();
        if !short.is_empty() { let mut t: Vec<u32> = (0..m.verts_len() as u32).collect(); for &e in &short { let [a, b] = m.edges[e as usize]; union(&mut t, a, b); } for i in 0..t.len() as u32 { t[i as usize] = root(&mut t, i); }
            let mut place = HashMap::new(); for (i, &r) in t.iter().enumerate() { if r != i as u32 { place.insert(r, m.positions[i]); } } // Blender keeps the later vertex's place.
            reweave(m, &t, &place, &HashMap::new(), true); continue; }
        // Corners whose two edges run back over each other.
        #[derive(Clone, Copy)] enum Fix { Weld(u32, u32), Cut { edge: u32, k: f32, vert: u32 } }
        let fixes: Vec<(u32, Fix)> = (0..m.faces_len()).into_par_iter().with_min_len(1024).filter_map(|f| {
            let r = mm.face(f); let l = r.len(); let c = |i: usize| r.start + i % l; let p = |i: usize| mm.positions[mm.corner_vert[c(i)] as usize].as_dvec3();
            if mark && !r.clone().any(|c| on(mm, mm.corner_edge[c])) { return None; }
            (0..l).find_map(|i| {
                let (v, a, b) = (p(i), p(i + l - 1), p(i + 1)); let (ua, ub) = (a - v, b - v); if ua.dot(ub) <= 0.0 { return None; }
                let (long, near, el, near_v, far_v) = if ua.length_squared() >= ub.length_squared() { (ua, ub, mm.corner_edge[c(i + l - 1)], mm.corner_vert[c(i + 1)], mm.corner_vert[c(i + l - 1)]) } else { (ub, ua, mm.corner_edge[c(i)], mm.corner_vert[c(i + l - 1)], mm.corner_vert[c(i + 1)]) };
                let ll = long.length_squared(); let k = (near.dot(long) / ll).clamp(0.0, 1.0); if near.distance_squared(long * k) > d * d + ll * 1e-30 { return None; }
                Some((f as u32, if ((1.0 - k) * ll.sqrt()) <= d || k >= 1.0 { Fix::Weld(near_v, far_v) } else { let first = mm.edges[el as usize][0] == mm.corner_vert[c(i)]; Fix::Cut { edge: el, k: if first { k } else { 1.0 - k } as f32, vert: near_v } }))
            })
        }).collect();
        if fixes.is_empty() { break; }
        // One change a neighbourhood in each round: cuts and welds must not disturb each other.
        let mut busy = std::collections::HashSet::new(); let mut t: Vec<u32> = (0..m.verts_len() as u32).collect(); let mut cuts: Cuts = HashMap::new();
        for (f, x) in fixes {
            let ends = match x { Fix::Weld(a, b) => [a, b, a], Fix::Cut { edge, vert, .. } => { let e = m.edges[edge as usize]; [e[0], e[1], vert] } };
            let own = m.face_verts(f as usize); if own.len() < 64 && own.iter().chain(&ends).any(|v| busy.contains(v)) || ends.iter().any(|v| busy.contains(v)) { continue; } busy.extend(ends);
            match x { Fix::Weld(a, b) => { union(&mut t, a, b); } Fix::Cut { edge, k, vert } => cuts.entry(edge).or_default().push((k, vert)) }
        }
        let mid = centres(m, &mut t); reweave(m, &t, &mid, &cuts, false);
    }
    if mark { m.attributes.shift_remove(MARK); } Ok(())
}
