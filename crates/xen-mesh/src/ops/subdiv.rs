//! Dividing edges and faces.
use super::*;
use crate::edit::*;

/// Cuts the ring (positions 0..n) by chords; pieces keep the ring's direction.
fn chop(n: usize, chords: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![(0..n).collect()];
    for &(i, j) in chords { if let Some((k, x, y)) = out.iter().enumerate().rev().find_map(|(k, p)| { let (x, y) = (p.binary_search(&i).ok()?, p.binary_search(&j).ok()?); let (x, y) = (x.min(y), x.max(y)); (y - x > 1 && y - x + 1 < p.len()).then_some((k, x, y)) }) { let p = std::mem::take(&mut out[k]); out[k] = p[x..=y].to_vec(); out.push(p[..=x].iter().chain(&p[y..]).copied().collect()); } }
    out
}
/// Places new vertices between two others, straight or bent.
struct Bend { smooth: f64, falloff: Falloff, fractal: f64, along: f64, seed: DVec3 }
type Spot = (DVec3, DVec3);
/// Value noise in -0.5..0.5: random numbers at whole coordinates, blended smoothly.
fn noise(p: DVec3, salt: u32) -> f64 {
    let f = p.floor(); let u = p - f; let w = u * u * (DVec3::splat(3.0) - u * 2.0); let mut o = 0.0;
    for k in 0..8u32 { let d = DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64); let c = f + d; let mut h = salt.wrapping_mul(0x9e37_79b9) ^ (c.x as i64 as u32).wrapping_mul(0x85eb_ca6b) ^ (c.y as i64 as u32).wrapping_mul(0xc2b2_ae35) ^ (c.z as i64 as u32).wrapping_mul(0x27d4_eb2f); h ^= h >> 15; h = h.wrapping_mul(0x2c1b_3c6d); h ^= h >> 12; h = h.wrapping_mul(0x297a_2d39); h ^= h >> 15; let k = (d * w + (DVec3::ONE - d) * (DVec3::ONE - w)).to_array(); o += k[0] * k[1] * k[2] * (h as f64 / u32::MAX as f64 - 0.5); } o
}
impl Bend {
    fn of(o: &SubdivideOptions) -> Option<Self> { (o.smooth != 0.0 || o.fractal != 0.0).then(|| Self { smooth: o.smooth as f64, falloff: o.falloff, fractal: o.fractal as f64, along: o.along_normal.clamp(0.0, 1.0) as f64, seed: DVec3::new(0.37, 0.71, 0.13) + DVec3::new(17.0, 31.0, 53.0) * o.seed as f64 }) }
    /// The place and normal `t` of the way between two places with normals. The bend is the mean of the arcs that each end asks for.
    fn at(&self, (a, na): Spot, (b, nb): Spot, t: f64) -> Spot {
        let line = b - a; let len = line.length(); let p = a.lerp(b, t); let n = na.lerp(nb, t).normalize_or_zero(); if len == 0.0 { return (p, n); } let d = line / len; let mut o = DVec3::ZERO;
        if self.smooth != 0.0 {
            for (n, w, s) in [(na, 1.0 - t, -1.0), (nb, t, 1.0)] {
                let q = n.dot(d).clamp(-1.0, 1.0); let up = (n - d * q).normalize_or_zero(); if q.abs() < 0.0077 || up == DVec3::ZERO { continue; } let h = (s * q).asin(); let r = len / (2.0 * h.sin()); let f = (t - 0.5) * 2.0 * h;
                o += (d * (len * 0.5 + r * f.sin() - t * len) + up * (r * (f.cos() - h.cos()))) * w;
            }
            o *= self.smooth * if self.falloff == Falloff::Linear { 1.0 } else { 1.0 + self.falloff.at(1.0 - (2.0 * t - 1.0).abs()) };
        }
        if self.fractal != 0.0 { let q = p / len.max(1e-12) * 4.0 + self.seed; let v = DVec3::new(noise(q, 1), noise(q, 2), noise(q, 3)) * self.fractal * len; o += v.lerp(n * v.dot(n), self.along); }
        (p + o, n)
    }
}
/// Puts `cuts` new vertices on each edge and joins them across faces: ladders between two divided edges, grids over fully divided quads and
/// triangles with `grid_fill`. Returns the new vertices, and the edges and faces inside the divided ones.
pub fn subdivide_edges(m: &mut Mesh, edges: &[u32], opt: &SubdivideOptions) -> Result<Geom> {
    if !(opt.smooth.is_finite() && opt.fractal.is_finite()) { return Err(XenError::invalid("smooth and fractal must be finite")); } let k = opt.cuts as usize; if k == 0 { return Ok(Geom::default()); } if k > 1000 { return Err(XenError::invalid(format!("cuts is {k}; the limit is 1000"))); }
    let on = flags(m.edges_len(), edges, "edge")?; let bend = Bend::of(opt); let normals: Vec<DVec3> = if bend.is_some() { m.vertex_normals().iter().map(|n| n.as_dvec3()).collect() } else { vec![] };
    let src = std::mem::take(m); let nv = src.verts_len(); let mut b = Builder::with_verts(&src); let old = |v: u32| (src.positions[v as usize].as_dvec3(), normals[v as usize]); let mut turned: Vec<Spot> = vec![]; // the new vertices on edges, where they bend
    let mut first = vec![NONE; src.edges_len()]; let step = 1.0 / (k + 1) as f64;
    for (i, e) in src.edges.iter().enumerate() {
        if !on[i] { b.edge(e[0], e[1], i as u32); continue; } let (p, q) = (src.positions[e[0] as usize].as_dvec3(), src.positions[e[1] as usize].as_dvec3()); let mut a = e[0]; let mut from = i as u32; first[i] = b.positions.len() as u32;
        for j in 1..=k { let t = j as f64 * step; let mix = b.vmix(Mix::from_slice(&[(e[0], 1.0 - t as f32), (e[1], t as f32)])); let at = match &bend { Some(x) => { let s = x.at(old(e[0]), old(e[1]), t); turned.push(s); s.0 } None => p.lerp(q, t) }; let v = b.vert(at.as_vec3(), mix); b.edge(a, v, from); from = copy(i as u32); a = v; } b.edge(a, e[1], from);
    }
    let spot = |v: u32| if (v as usize) < nv { old(v) } else { turned[v as usize - nv] };
    let divided = b.edges.len(); let mut out = Geom::default(); let mut ring: Vec<(u32, u32)> = vec![]; let mut inside = vec![];
    for f in 0..src.faces_len() {
        let r = src.face(f); let l = r.len(); let sel: SmallVec<[usize; 8]> = (0..l).filter(|&i| on[src.corner_edge[r.start + i] as usize]).collect(); if sel.is_empty() { b.keep_face(f); continue; }
        ring.clear(); let mut start: SmallVec<[usize; 8]> = SmallVec::new(); // where each side's corner sits in the ring
        for i in 0..l { let (c, n) = (r.start + i, r.start + (i + 1) % l); start.push(ring.len()); ring.push((src.corner_vert[c], c as u32)); let e = src.corner_edge[c] as usize; if on[e] { let fwd = src.edges[e][0] == src.corner_vert[c]; for j in 1..=k { let t = (j as f64 * step) as f32; let code = b.cmix(Mix::from_slice(&[(c as u32, 1.0 - t), (n as u32, t)])); ring.push((first[e] + if fwd { j - 1 } else { k - j } as u32, code)); } } }
        let full = sel.len() == l && opt.grid_fill; let nf = b.face_from.len() as u32;
        let cd = |c: usize| (r.start + c) as u32;
        if full && l == 4 {
            // (k + 2) squared points; x along side 0, y along side 3 reversed.
            let w = k + 2; let mut g = vec![(NONE, NONE); w * w]; for i in 0..w - 1 { g[i] = ring[i]; g[i * w + w - 1] = ring[w - 1 + i]; g[(w - 1) * w + w - 1 - i] = ring[2 * (w - 1) + i]; g[(w - 1 - i) * w] = ring[3 * (w - 1) + i]; }
            for y in 1..=k { for x in 1..=k { let (s, t) = (x as f64 * step, y as f64 * step); let ws = [(1.0 - s) * (1.0 - t), s * (1.0 - t), s * t, (1.0 - s) * t]; let mut p = DVec3::ZERO; let (mut vm, mut cm) = (Mix::new(), Mix::new()); for i in 0..4 { let v = src.corner_vert[r.start + i]; p += src.positions[v as usize].as_dvec3() * ws[i]; vm.push((v, ws[i] as f32)); cm.push((cd(i), ws[i] as f32)); } if let Some(q) = &bend { p = q.at(spot(g[x].0), spot(g[(w - 1) * w + x].0), t).0; } let vm = b.vmix(vm); g[y * w + x] = (b.vert(p.as_vec3(), vm), b.cmix(cm)); } }
            let mut from = f as u32; for y in 0..=k { for x in 0..=k { b.face(from, [g[y * w + x], g[y * w + x + 1], g[(y + 1) * w + x + 1], g[(y + 1) * w + x]]); from = copy(f as u32); } }
        } else if full && l == 3 {
            // Rows from side 0 up to corner 2.
            let w = k + 1; let mut g: Vec<Vec<(u32, u32)>> = vec![]; for y in 0..=w { let mut row = vec![]; for x in 0..=w - y { row.push(if y == 0 { ring[x] } else if x == 0 { ring[(3 * w - y) % (3 * w)] } else if x + y == w { ring[w + y] } else { let (s, t) = (x as f64 * step, y as f64 * step); let ws = [1.0 - s - t, s, t]; let mut p = DVec3::ZERO; let (mut vm, mut cm) = (Mix::new(), Mix::new()); for i in 0..3 { let v = src.corner_vert[r.start + i]; p += src.positions[v as usize].as_dvec3() * ws[i]; vm.push((v, ws[i] as f32)); cm.push((cd(i), ws[i] as f32)); } if let Some(q) = &bend { p = q.at(spot(ring[(3 * w - y) % (3 * w)].0), spot(ring[w + y].0), x as f64 / (w - y) as f64).0; } let vm = b.vmix(vm); (b.vert(p.as_vec3(), vm), b.cmix(cm)) }); } g.push(row); }
            let mut from = f as u32; for y in 0..w { for x in 0..w - y { b.face(from, [g[y][x], g[y][x + 1], g[y + 1][x]]); from = copy(f as u32); if x + y + 1 < w { b.face(from, [g[y][x + 1], g[y + 1][x + 1], g[y + 1][x]]); } } }
        } else {
            let n = ring.len(); let pt = |s: usize, j: usize| start[s] + j; // j-th new point of side s, from 1
            let ladder = |a: usize, z: usize| (1..=k).map(move |j| (pt(a, j), pt(z, k + 1 - j))); let mut ch: Vec<(usize, usize)> = vec![]; let small = l < 5 || !opt.only_quads;
            if small && l == 4 && sel.len() == 2 && (sel[1] - sel[0]) % 2 == 1 && opt.corner == QuadCorner::Inner {
                // From the shared corner outwards: a new point in the middle of each rung, the last tied to the opposite corner.
                let (a, z) = if sel[0] == 0 && sel[1] == 3 { (3, 0) } else { (sel[0], sel[1]) }; let far = ring[start[(z + 2) % 4]]; let mut from = f as u32;
                let mids: Vec<(u32, u32)> = (1..=k).map(|j| { let (p, q) = (ring[pt(a, j)], ring[pt(z, k + 1 - j)]); let at = match &bend { Some(x) => x.at(spot(p.0), spot(q.0), 0.5).0, None => (b.positions[p.0 as usize].as_dvec3() + b.positions[q.0 as usize].as_dvec3()) * 0.5 }; let t = (j as f64 * step) as f32; let (c0, c1, c2) = (a, (a + 1) % 4, (z + 1) % 4); let w = [(c0, 0.5 * (1.0 - t)), (c1, t), (c2, 0.5 * (1.0 - t))]; let vm = b.vmix(w.iter().map(|&(c, x)| (src.corner_vert[r.start + c], x)).collect()); let cm = b.cmix(w.iter().map(|&(c, x)| (cd(c), x)).collect()); (b.vert(at.as_vec3(), vm), cm) }).collect();
                let mut put = |b: &mut Builder, l: &[(u32, u32)]| { b.face(from, l.iter().copied()); from = copy(f as u32); };
                put(&mut b, &[ring[start[a]], ring[pt(a, 1)], mids[0], far]); put(&mut b, &[far, mids[0], ring[pt(z, k)], ring[start[(z + 1) % 4]]]);
                for j in 1..k { put(&mut b, &[ring[pt(a, j)], ring[pt(a, j + 1)], mids[j], mids[j - 1]]); put(&mut b, &[mids[j - 1], mids[j], ring[pt(z, k - j)], ring[pt(z, k + 1 - j)]]); } put(&mut b, &[ring[pt(a, k)], ring[start[z]], ring[pt(z, 1)], mids[k - 1]]);
                inside.push((nf, b.face_from.len() as u32)); continue;
            }
            if small { match (l, sel.len()) {
                (4, 2) if (sel[1] - sel[0]) % 2 == 1 && opt.corner != QuadCorner::Straight => { let (a, z) = if sel[1] - sel[0] == 3 { (3, 0) } else { (sel[0], sel[1]) }; let far = start[(z + 1) % 4]; if opt.corner == QuadCorner::Path { ch.extend(ladder(a, z)); ch.push((start[a], far)); } else { let o = start[(a + 3) % 4]; ch.extend((1..=k).map(|j| (pt(a, j), o))); ch.extend((1..=k).map(|j| (pt(z, j), o))); } }
                (_, 2) => ch.extend(ladder(sel[0], sel[1])),
                // Three sides of a quad: from each end of the middle side corners are cut off up to its middle, then a ladder joins the outer two.
                (4, 3) => { let gap = (0..4).find(|i| !sel.contains(i)).unwrap_or(0); let (p, q, s) = ((gap + 1) % 4, (gap + 2) % 4, (gap + 3) % 4); let h = k.div_ceil(2); ch.extend((h..=k).map(|j| (pt(p, k + 1 - j), pt(s, j)))); ch.extend((1..=h).map(|j| (pt(p, k + 1 - j), pt(q, j)))); ch.extend((1..=h).map(|j| (pt(q, k + 1 - j), pt(s, j)))); }
                (4, 1) if opt.single_edge => { let s = sel[0]; ch.push((pt(s, k), start[(s + 2) % 4])); ch.push((pt(s, 1), start[(s + 3) % 4])); }
                (3, 1) if opt.single_edge => { let s = sel[0]; ch.extend((1..=k).map(|j| (pt(s, j), start[(s + 2) % 3]))); }
                _ => {}
            } }
            let mut from = f as u32; for p in chop(n, &ch) { b.face(from, p.iter().map(|&i| ring[i])); from = copy(f as u32); }
        }
        if b.face_from.len() as u32 - nf > 1 { inside.push((nf, b.face_from.len() as u32)); }
    }
    out.verts = (nv as u32..b.positions.len() as u32).collect(); *m = b.finish(); for (a, z) in inside { out.faces.extend(a..z); } out.edges = (divided as u32..m.edges_len() as u32).collect(); Ok(out)
}
/// A fan of triangles from a new middle vertex of each face.
pub fn poke(m: &mut Mesh, faces: &[u32], offset: f32, center: PokeCenter, relative: bool) -> Result<Geom> {
    let on = flags(m.faces_len(), faces, "face")?; let src = std::mem::take(m); let mut b = Builder::with_edges(&src); let mut out = Geom::default(); let ne = src.edges_len() as u32;
    for f in 0..on.len() {
        if !on[f] { b.keep_face(f); continue; } let r = src.face(f); let l = r.len(); let v = src.face_verts(f); let p = |i: usize| src.positions[v[i % l] as usize].as_dvec3(); let mean = (0..l).map(p).sum::<DVec3>() / l as f64;
        let c = match center { PokeCenter::Mean => mean, PokeCenter::Bounds => { let (a, z) = (0..l).fold((p(0), p(0)), |(a, z), i| (a.min(p(i)), z.max(p(i)))); (a + z) * 0.5 } PokeCenter::MeanWeighted => { let w: Vec<f64> = (0..l).map(|i| p(i).distance(p(i + 1)) + p(i).distance(p(i + l - 1))).collect(); let s: f64 = w.iter().sum(); if s > 0.0 { (0..l).map(|i| p(i) * w[i]).sum::<DVec3>() / s } else { mean } } };
        let k = if relative { (0..l).map(|i| p(i).distance(mean)).sum::<f64>() / l as f64 } else { 1.0 }; let n = newell(v.iter().map(|&v| src.positions[v as usize])).normalize_or_zero();
        let vm = b.vmix(v.iter().map(|&v| (v, 1.0)).collect()); let mid = b.vert((c + n * offset as f64 * k).as_vec3(), vm); out.verts.push(mid); let cm = b.cmix(r.clone().map(|c| (c as u32, 1.0)).collect()); let mut from = f as u32;
        for i in 0..l { let j = (i + 1) % l; out.faces.push(b.face(from, [(v[i], (r.start + i) as u32), (v[j], (r.start + j) as u32), (mid, cm)])); from = copy(f as u32); }
    }
    *m = b.finish(); out.edges = (ne..m.edges_len() as u32).collect(); Ok(out)
}
/// Splits each face between the chosen vertices it holds. Returns the new edges.
pub fn connect_verts(m: &mut Mesh, verts: &[u32]) -> Result<Vec<u32>> {
    let on = flags(m.verts_len(), verts, "vertex")?; let ne = m.edges_len() as u32; let src = std::mem::take(m); let mut b = Builder::with_edges(&src);
    for f in 0..src.faces_len() {
        let r = src.face(f); let l = r.len(); let v = src.face_verts(f); let s: Vec<usize> = (0..l).filter(|&i| on[v[i] as usize]).collect(); let k = s.len(); if l < 4 || k < 2 { b.keep_face(f); continue; }
        // Chords that leave the face are not cut.
        let q = if l > 4 || k > 1 { crate::poly::project(&v.iter().map(|&v| src.positions[v as usize]).collect::<Vec<_>>()) } else { vec![] };
        let clear = |i: usize, j: usize| { let (a, z) = (q[i], q[j]); let mid = (a + z) * 0.5; let mut inside = false; for x in 0..l { let y = (x + 1) % l; let (c, d) = (q[x], q[y]); if x != i && x != j && y != i && y != j && crate::poly::orient(a, z, c) * crate::poly::orient(a, z, d) < 0.0 && crate::poly::orient(c, d, a) * crate::poly::orient(c, d, z) < 0.0 { return false; } if (c.y > mid.y) != (d.y > mid.y) && mid.x < c.x + (mid.y - c.y) / (d.y - c.y) * (d.x - c.x) { inside = !inside; } } inside };
        let ch: Vec<(usize, usize)> = (0..if k == 2 { 1 } else { k }).map(|i| (s[i], s[(i + 1) % k])).filter(|&(i, j)| (i + 1) % l != j && (j + 1) % l != i && clear(i, j)).collect();
        let mut from = f as u32; for p in chop(l, &ch) { b.face(from, p.iter().map(|&i| (v[i], (r.start + i) as u32))); from = copy(f as u32); }
    }
    *m = b.finish(); Ok((ne..m.edges_len() as u32).collect())
}
