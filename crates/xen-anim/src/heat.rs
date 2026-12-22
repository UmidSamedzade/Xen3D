//! Automatic weights by heat diffusion: each vertex is warmed by the nearest bone it can see, and the warmth spreads over the surface.
//! I. Baran and J. Popovic, "Automatic Rigging and Animation of 3D Characters", SIGGRAPH 2007.
use rayon::prelude::*;
use xen_core::*;

#[derive(Clone, Debug, PartialEq)]
pub struct AutoWeights { /// Deform bones, in armature order.
    pub bones: Vec<String>, /// By vertex: (index into `bones`, weight).
    pub weights: Vec<VertWeights>, /// Vertices of loose parts that see no bone (outside the mesh around it, or behind other parts). They took the nearest bone regardless.
    pub unseen: usize }
impl AutoWeights {
    /// Writes them into the mesh's vertex groups; groups of these bones are replaced, others kept.
    pub fn apply(&self, m: &mut Mesh) {
        let g: Vec<u16> = self.bones.iter().map(|b| m.vertex_groups.iter().position(|x| x == b).unwrap_or_else(|| { m.vertex_groups.push(b.clone()); m.vertex_groups.len() - 1 }) as u16).collect(); let n = m.verts_len(); m.weights.resize(n, Default::default());
        for (w, new) in m.weights.iter_mut().zip(&self.weights) { w.retain(|x| !g.contains(&x.0)); w.extend(new.iter().map(|x| (g[x.0 as usize], x.1))); }
    }
}

struct Tri { a: DVec3, e: DVec3, f: DVec3, v: [u32; 3] }
/// A small bounding volume tree that only answers "is anything in the way".
struct Shade { tris: Vec<Tri>, nodes: Vec<(DVec3, DVec3, u32, u32)> }
impl Shade {
    fn new(mut tris: Vec<Tri>) -> Self {
        let mut nodes = vec![]; let n = tris.len(); if n > 0 { Self::build(&mut tris, 0, &mut nodes); } Self { tris, nodes }
    }
    // Node: bounds, then (first triangle, count) for a leaf, or (right child, 0).
    fn build(t: &mut [Tri], first: usize, nodes: &mut Vec<(DVec3, DVec3, u32, u32)>) {
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY); let (mut cl, mut ch) = (lo, hi); let mid = |x: &Tri| x.a + (x.e + x.f) / 3.0;
        for x in t.iter() { for p in [x.a, x.a + x.e, x.a + x.f] { lo = lo.min(p); hi = hi.max(p); } cl = cl.min(mid(x)); ch = ch.max(mid(x)); }
        let me = nodes.len(); nodes.push((lo, hi, first as u32, t.len() as u32)); if t.len() <= 4 { return; }
        let d = ch - cl; let a = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 }; let h = t.len() / 2; t.select_nth_unstable_by(h, |x, y| mid(x)[a].total_cmp(&mid(y)[a]));
        let (l, r) = t.split_at_mut(h); Self::build(l, first, nodes); nodes[me].2 = nodes.len() as u32; nodes[me].3 = 0; Self::build(r, first + h, nodes);
    }
    /// Does the segment from `o` to vertex `v` at `p` cross a triangle that does not touch the vertex?
    fn blocked(&self, o: DVec3, p: DVec3, v: u32) -> bool {
        if self.nodes.is_empty() { return false; } let d = p - o; let inv = DVec3::ONE / d; let mut st = vec![0u32];
        while let Some(i) = st.pop() {
            let (lo, hi, a, n) = self.nodes[i as usize]; let (x, y) = ((lo - o) * inv, (hi - o) * inv); let (mut t0, mut t1) = (0f64, 1f64); for k in 0..3 { if d[k] == 0.0 { if o[k] < lo[k] || o[k] > hi[k] { t0 = 2.0; } } else { t0 = t0.max(x[k].min(y[k])); t1 = t1.min(x[k].max(y[k])); } } if t0 > t1 { continue; }
            if n == 0 { st.push(a); st.push(i + 1); continue; }
            for t in &self.tris[a as usize..(a + n) as usize] {
                if t.v.contains(&v) { continue; } let q = d.cross(t.f); let det = t.e.dot(q); if det.abs() < 1e-30 { continue; } let s = o - t.a; let u = s.dot(q) / det; if !(0.0..=1.0).contains(&u) { continue; } let r = s.cross(t.e); let w = d.dot(r) / det; if w < 0.0 || u + w > 1.0 { continue; } let h = t.f.dot(r) / det; if h > 0.0 && h < 1.0 - 1e-5 { return true; }
            }
        }
        false
    }
}

/// Triangles split as Blender splits them (measured), since weights depend on it: quads from their first corner unless that
/// folds one half over, larger polygons by clipping every second corner that is an ear. `Mesh::loop_tris` still differs from
/// Blender on polygons of many corners (18 of 500 triangles in the first bone-heat fixture), enough to change the weights.
fn triangles(m: &Mesh, pos: &[DVec3]) -> Vec<[u32; 3]> {
    let mut out = Vec::with_capacity(m.corners_len().saturating_sub(2 * m.faces_len()));
    for f in 0..m.faces_len() {
        let v = &m.corner_vert[m.face(f)]; let n = v.len(); if n == 3 { out.push([v[0], v[1], v[2]]); continue; } if n < 3 { continue; } let p: Vec<DVec3> = v.iter().map(|i| pos[*i as usize]).collect(); let area = |a: usize, b: usize, c: usize| (p[b] - p[a]).cross(p[c] - p[a]);
        if n == 4 { if area(0, 1, 2).dot(area(0, 2, 3)) >= 0.0 { out.extend([[v[0], v[1], v[2]], [v[0], v[2], v[3]]]); } else { out.extend([[v[0], v[1], v[3]], [v[1], v[2], v[3]]]); } continue; }
        let up = (0..n).map(|i| p[i].cross(p[(i + 1) % n])).sum::<DVec3>().normalize_or_zero(); let turn = |a: usize, b: usize, c: usize| area(a, b, c).dot(up);
        let mut left: Vec<usize> = (0..n).collect(); let (mut i, mut miss) = (0, 0);
        while left.len() > 3 {
            let k = left.len(); i %= k; let (a, b, c) = (left[(i + k - 1) % k], left[i], left[(i + 1) % k]);
            // With no ear left (a broken polygon) take the corner as it is.
            if miss < k && (turn(a, b, c) <= 0.0 || left.iter().any(|&q| q != a && q != b && q != c && turn(a, b, q) >= 0.0 && turn(b, c, q) >= 0.0 && turn(c, a, q) >= 0.0)) { i += 1; miss += 1; continue; }
            out.push([v[a], v[b], v[c]]); left.remove(i); i += 1; miss = 0;
        }
        out.push([v[left[0]], v[left[1]], v[left[2]]]);
    }
    out
}

/// Bone-heat weights for the deform bones. `arm_to_mesh` takes armature space to the mesh's. Errors when there is nothing to weight.
pub fn automatic_weights(m: &Mesh, arm: &Armature, arm_to_mesh: Mat4) -> Result<AutoWeights> {
    let a = arm_to_mesh.as_dmat4(); let bones: Vec<&Bone> = arm.bones.iter().filter(|b| b.use_deform).collect(); let n = m.verts_len();
    if bones.is_empty() { return Err(XenError::invalid(format!("armature '{}' has no deform bones; set use_deform on the bones that should move the mesh", arm.name))); } if n == 0 { return Err(XenError::invalid(format!("mesh '{}' has no vertices", m.name))); }
    let segs: Vec<(DVec3, DVec3)> = bones.iter().map(|b| (a.transform_point3(b.head.as_dvec3()), a.transform_point3(b.tail.as_dvec3()))).collect(); let pos: Vec<DVec3> = m.positions.iter().map(|p| p.as_dvec3()).collect();
    let tv = triangles(m, &pos);
    let shade = Shade::new(tv.iter().map(|v| { let [p, q, r] = v.map(|i| pos[i as usize]); Tri { a: p, e: q - p, f: r - p, v: *v } }).collect());
    let near = |p: DVec3, (h, t): (DVec3, DVec3)| { let d = t - h; let l = d.length_squared(); h + d * if l > 0.0 { ((p - h).dot(d) / l).clamp(0.0, 1.0) } else { 0.0 } };
    // Even mean of the unit normals of the triangles around each vertex.
    let mut normal = vec![DVec3::ZERO; n]; for t in &tv { let p = t.map(|i| pos[i as usize]); let k = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(); for i in t { normal[*i as usize] += k; } } for k in &mut normal { *k = k.normalize_or_zero(); }
    // A bone behind the surface counts as farther away: up to a thousandfold (measured; as Blender's).
    let far = |v: usize, q: DVec3| { let d = pos[v] - q; let l = d.length(); if l > 0.0 { l / (0.5 * (d.dot(normal[v]) / l + 1.001)) } else { 0.0 } };
    // The nearest visible bones of a vertex, and the distance.
    let find = |v: usize, visible: bool| -> (f64, SmallVec<[u16; 2]>) {
        let p = pos[v]; let mut d: Vec<(f64, u16)> = segs.iter().enumerate().map(|(i, s)| (far(v, near(p, *s)), i as u16)).collect(); d.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        // When the nearest is out of sight the vertex gets no heat of its own, only its neighbours'.
        let min = d[0].0; (min, d.iter().take_while(|x| x.0 <= min * 1.0001).filter(|x| !visible || !shade.blocked(near(p, segs[x.1 as usize]), p, v as u32)).map(|x| x.1).collect())
    };
    let mut src: Vec<(f64, SmallVec<[u16; 2]>)> = (0..n).into_par_iter().with_min_len(64).map(|v| find(v, true)).collect();
    // Parts without any heat would have no solution.
    let mut root: Vec<u32> = (0..n as u32).collect(); fn top(r: &mut [u32], mut i: u32) -> u32 { while r[i as usize] != i { r[i as usize] = r[r[i as usize] as usize]; i = r[i as usize]; } i }
    for t in &tv { for (x, y) in [(t[0], t[1]), (t[1], t[2])] { let (x, y) = (top(&mut root, x), top(&mut root, y)); root[x.max(y) as usize] = x.min(y); } }
    let part: Vec<u32> = (0..n as u32).map(|i| top(&mut root, i)).collect(); let mut warm = vec![false; n]; for v in 0..n { if !src[v].1.is_empty() { warm[part[v] as usize] = true; } } let mut unseen = 0; for v in 0..n { if !warm[part[v] as usize] { src[v] = find(v, false); unseen += 1; } }
    // Cotangent Laplacian and mixed areas (Meyer et al. 2003).
    let mut area = vec![0.0; n]; let mut edges: Vec<(u32, u32, f64)> = Vec::with_capacity(tv.len() * 6);
    for t in &tv {
        let p = t.map(|i| pos[i as usize]); let cot = |i: usize| { let (u, v) = (p[(i + 1) % 3] - p[i], p[(i + 2) % 3] - p[i]); let c = u.cross(v).length(); if c > 1e-30 { u.dot(v) / c } else { 0.0 } }; let c = [cot(0), cot(1), cot(2)]; let s = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
        for i in 0..3 { let (j, k) = ((i + 1) % 3, (i + 2) % 3); area[t[i] as usize] += if c[i] < 0.0 { s / 2.0 } else if c[j] < 0.0 || c[k] < 0.0 { s / 4.0 } else { (p[i].distance_squared(p[j]) * c[k] + p[i].distance_squared(p[k]) * c[j]) / 8.0 }; edges.push((t[j], t[k], c[i] * 0.5)); edges.push((t[k], t[j], c[i] * 0.5)); }
    }
    edges.sort_unstable_by_key(|x| (x.0, x.1)); let (mut start, mut col, mut val) = (vec![0u32; n + 1], Vec::<u32>::new(), Vec::<f64>::new()); let mut last = None;
    for (i, j, w) in edges { if last == Some((i, j)) { if let Some(v) = val.last_mut() { *v -= w; } } else { col.push(j); val.push(-w); start[i as usize + 1] += 1; last = Some((i, j)); } } for i in 0..n { start[i + 1] += start[i]; }
    let heat: Vec<f64> = (0..n).map(|v| if src[v].1.is_empty() { 0.0 } else { 4.0 * area[v].max(1e-20) * src[v].1.len() as f64 / src[v].0.max(1e-4).powi(2) }).collect();
    let diag: Vec<f64> = (0..n).map(|v| heat[v] - val[start[v] as usize..start[v + 1] as usize].iter().sum::<f64>()).collect(); let pre: Vec<f64> = diag.iter().map(|d| if *d > 0.0 { 1.0 / d } else { 1.0 }).collect();
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    // Heat does not leave a connected part, so each bone is solved only on the parts it warms. `order` lists the vertices part by part.
    let mut order: Vec<u32> = (0..n as u32).collect(); order.sort_by_key(|v| part[*v as usize]); let mut place = vec![0u32; n]; for (i, v) in order.iter().enumerate() { place[*v as usize] = i as u32; }
    let mut jobs: Vec<(usize, std::ops::Range<usize>)> = vec![]; let mut at = 0; while at < n { let e = at + order[at..].partition_point(|v| part[*v as usize] <= part[order[at] as usize]); let mut hot = vec![false; bones.len()]; for v in &order[at..e] { for b in &src[*v as usize].1 { hot[*b as usize] = true; } } jobs.extend((0..bones.len()).filter(|b| hot[*b]).map(|b| (b, at..e))); at = e; }
    let (diag, pre): (Vec<f64>, Vec<f64>) = order.iter().map(|v| (diag[*v as usize], pre[*v as usize])).unzip(); let mut begin = Vec::with_capacity(n + 1); begin.push(0usize); let (mut to, mut by) = (Vec::with_capacity(col.len()), Vec::with_capacity(col.len()));
    for v in &order { for k in start[*v as usize] as usize..start[*v as usize + 1] as usize { to.push(place[col[k] as usize]); by.push(val[k]); } begin.push(to.len()); }
    let sol: Vec<Vec<f64>> = jobs.par_iter().map(|(b, range)| {
        // Preconditioned conjugate gradients.
        let (o, n) = (range.start, range.len()); let (diag, pre) = (&diag[range.clone()], &pre[range.clone()]);
        let mul = |x: &[f64], q: &mut [f64]| for v in 0..n { let mut s = diag[v] * x[v]; let r = begin[o + v]..begin[o + v + 1]; for (j, w) in to[r.clone()].iter().zip(&by[r]) { s += w * x[*j as usize - o]; } q[v] = s; };
        let rhs: Vec<f64> = order[range.clone()].iter().map(|v| { let s = &src[*v as usize].1; if s.contains(&(*b as u16)) { heat[*v as usize] / s.len() as f64 } else { 0.0 } }).collect(); let mut x = vec![0.0; n]; let goal = dot(&rhs, &rhs) * 1e-16; if goal == 0.0 { return x; }
        let mut r = rhs; let mut z: Vec<f64> = r.iter().zip(pre).map(|(a, b)| a * b).collect(); let mut p = z.clone(); let mut q = vec![0.0; n]; let mut rz = dot(&r, &z);
        for _ in 0..4 * n + 100 { mul(&p, &mut q); let pq = dot(&p, &q); if pq <= 0.0 { break; } let a = rz / pq; for v in 0..n { x[v] += a * p[v]; r[v] -= a * q[v]; } if dot(&r, &r) <= goal { break; } for v in 0..n { z[v] = r[v] * pre[v]; } let k = dot(&r, &z); let f = k / rz; rz = k; for v in 0..n { p[v] = z[v] + f * p[v]; } } x
    }).collect();
    // Traces fade out between 5% and 2.5%, so far bones do not hold on by a thread.
    let fade = |w: f64| if w < 0.025 { 0.0 } else if w < 0.05 { (w - 0.025) / 0.025 * 0.05 } else { w.min(1.0) };
    let mut weights: Vec<VertWeights> = vec![SmallVec::new(); n]; for ((b, r), s) in jobs.iter().zip(&sol) { for (v, x) in order[r.clone()].iter().zip(s) { let k = fade(*x); if k > 0.0 { weights[*v as usize].push((*b as u16, k as f32)); } } }
    let weights = weights.into_iter().enumerate().map(|(v, mut w)| { if w.is_empty() { let (_, s) = find(v, false); w.push((s[0], 1.0)); } w }).collect();
    Ok(AutoWeights { bones: bones.iter().map(|b| b.name.clone()).collect(), weights, unseen })
}
