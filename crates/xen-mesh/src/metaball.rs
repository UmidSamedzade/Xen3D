//! Metaballs: the surface where a sum of soft fields equals a threshold (Wyvill et al. 1986), cut out cube by cube after Bloomenthal
//! (An implicit surface polygonizer, Graphics Gems IV). Where the grid lies and how edges are cut was measured from Blender 5.2.1.
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::*;

struct Ball { to: Mat4, half: Vec3, scale: Vec3, inv: f32, strength: f32, lo: Vec3, hi: Vec3 }
impl Ball {
    fn new(e: &MetaElement, place: &Mat4) -> Option<Self> {
        if e.hide || e.radius <= 0.0 || e.stiffness == 0.0 { return None; } let m = *place * Mat4::from_rotation_translation(e.rotation.normalize(), e.co); if m.determinant() == 0.0 { return None; }
        let s = e.size; let (half, scale) = match e.kind.as_str() { "CAPSULE" => (Vec3::new(s.x, 0.0, 0.0), Vec3::ONE), "PLANE" => (Vec3::new(s.x, s.y, 0.0), Vec3::ONE), "CUBE" => (s, Vec3::ONE), "ELLIPSOID" => (Vec3::ZERO, s.max(Vec3::splat(1e-6))), _ => (Vec3::ZERO, Vec3::ONE) };
        let reach = (half + e.radius) * scale; let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY); for i in 0..8 { let c = m.transform_point3(reach * Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 })); lo = lo.min(c); hi = hi.max(c); }
        Some(Self { to: Mat4::from_scale(Vec3::ONE / scale) * m.inverse(), half, scale, inv: 1.0 / (e.radius * e.radius), strength: if e.negative { -e.stiffness } else { e.stiffness }, lo, hi })
    }
    #[inline] fn at(&self, p: Vec3) -> f32 { let q = self.to.transform_point3(p); let _ = self.scale; let d = (q.abs() - self.half).max(Vec3::ZERO); let d = if self.half == Vec3::ZERO { q.length_squared() } else { d.length_squared() }; let t = 1.0 - d * self.inv; if t <= 0.0 { 0.0 } else { t * t * t * self.strength } }
}

const N: i32 = 16;
/// Corners of a cube are numbered by the bits x, y, z. Its edges: axis first, then the two other bits.
fn edge_of(a: usize, b: usize) -> usize { let axis = (a ^ b).trailing_zeros() as usize; let low = a & b; let rest = match axis { 0 => low >> 1, 1 => (low & 1) | (low >> 1 & 2), _ => low & 3 }; axis * 4 + rest }
fn ends(e: usize) -> (usize, usize) { let (axis, r) = (e / 4, e % 4); let low = match axis { 0 => r << 1, 1 => (r & 1) | (r & 2) << 1, _ => r }; (low, low | 1 << axis) }
/// For each pattern of inside corners the polygons, as rings of cut edges, clockwise from outside, each starting at the edge that comes first in Bloomenthal's order (Graphics Gems IV, free to use); that is where Blender splits longer rings.
fn table() -> Vec<Vec<Vec<u8>>> {
    // Faces as rings of corners, counterclockwise from outside.
    let faces: [[usize; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    (0..256usize).map(|s| {
        let on = |c: usize| s >> c & 1 == 1; let mut next = [255u8; 12];
        // On each face the border runs from where the ring leaves the inside to where it enters it again: that keeps inside corners across a face apart.
        for f in faces { for i in 0..4 { let (a, b) = (f[i], f[(i + 1) % 4]); if on(a) && !on(b) { let mut j = i; loop { let (p, q) = (f[j], f[(j + 3) % 4]); if on(p) && !on(q) { next[edge_of(a, b)] = edge_of(p, q) as u8; break; } j = (j + 3) % 4; } } } }
        let mut seen = [false; 12]; let mut out = vec![];
        for e in [8, 10, 4, 6, 9, 11, 5, 7, 0, 2, 1, 3] { if next[e] == 255 || seen[e] { continue; } let mut r = vec![]; let mut k = e; while !seen[k] { seen[k] = true; r.push(k as u8); k = next[k] as usize; } out.push(r); } out
    }).collect()
}

/// `elements` with the matrices from their objects' space to the result's; `size` of a grid cell.
pub fn polygonize(name: &str, elements: &[(&MetaElement, Mat4)], size: f32, threshold: f32) -> Result<Mesh> {
    let mut out = Mesh { name: name.into(), face_offsets: vec![0], ..Default::default() }; let balls: Vec<Ball> = elements.iter().filter_map(|(e, m)| Ball::new(e, m)).collect(); if !(size > 0.0 && size.is_finite()) { return Err(XenError::invalid(format!("metaball '{name}' needs a resolution above 0"))); }
    if balls.iter().all(|b| b.strength < 0.0) { return Ok(out); }
    // Blocks of cells that a ball reaches.
    let cell = |p: Vec3| ((p / size) + 0.5).floor(); let mut blocks: HashMap<[i32; 3], Vec<u32>> = HashMap::new(); let mut guess = 0.0f64;
    for b in balls.iter().filter(|b| b.strength > 0.0) { let d = (cell(b.hi) - cell(b.lo)) / N as f32 + 2.0; guess += d.x as f64 * d.y as f64 * d.z as f64; } if guess > 2e6 { return Err(XenError::invalid(format!("metaball '{name}': cells of {size} are too fine for its size; use a larger resolution"))); }
    for pass in [true, false] { for (i, b) in balls.iter().enumerate() { if (b.strength > 0.0) != pass { continue; } let (lo, hi) = (cell(b.lo).as_ivec3().to_array().map(|x| x.div_euclid(N)), cell(b.hi).as_ivec3().to_array().map(|x| x.div_euclid(N)));
        if pass { for z in lo[2]..=hi[2] { for y in lo[1]..=hi[1] { for x in lo[0]..=hi[0] { blocks.entry([x, y, z]).or_default().push(i as u32); } } } }
        else { for (k, l) in &mut blocks { if (0..3).all(|a| k[a] >= lo[a] && k[a] <= hi[a]) { l.push(i as u32); } } } } }
    let mut blocks: Vec<([i32; 3], Vec<u32>)> = blocks.into_iter().collect(); blocks.sort_unstable_by_key(|b| [b.0[2], b.0[1], b.0[0]]);
    let table = table(); const M: usize = N as usize + 1; let corner = |i: [i32; 3]| Vec3::new(i[0] as f32 - 0.5, i[1] as f32 - 0.5, i[2] as f32 - 0.5) * size;
    // A vertex is named by the lower corner of its edge and the axis.
    type Part = (Vec<(u128, Vec3)>, Vec<u128>, Vec<u8>); const BIAS: i64 = 1 << 30; let name_of = |i: [i32; 3], axis: usize| -> u128 { let f = |x: i32| (x as i64 + BIAS) as u128; f(i[2]) << 66 | f(i[1]) << 34 | f(i[0]) << 2 | axis as u128 };
    let parts: Vec<Part> = blocks.par_iter().map(|(b, l)| {
        let o = b.map(|x| x * N); let near: Vec<&Ball> = l.iter().map(|i| &balls[*i as usize]).collect(); let field = |p: Vec3| near.iter().map(|b| b.at(p)).sum::<f32>() - threshold;
        let mut v = vec![0f32; M * M * M]; for z in 0..M { for y in 0..M { for x in 0..M { v[x + M * (y + M * z)] = field(corner([o[0] + x as i32, o[1] + y as i32, o[2] + z as i32])); } } }
        let (mut verts, mut rings, mut sizes) = (vec![], vec![], vec![]);
        let cut = |i: [i32; 3], axis: usize, fa: f32, fb: f32| { let mut j = i; j[axis] += 1; let (mut a, mut b, mut fa, mut fb) = (corner(i), corner(j), fa, fb); for _ in 0..2 { let c = (a + b) * 0.5; let f = field(c); if (f > 0.0) == (fa > 0.0) { a = c; fa = f; } else { b = c; fb = f; } } a.lerp(b, if fa != fb { fa / (fa - fb) } else { 0.5 }) };
        for z in 0..N as usize { for y in 0..N as usize { for x in 0..N as usize {
            let mut s = 0; for c in 0..8 { if v[x + (c & 1) + M * (y + (c >> 1 & 1) + M * (z + (c >> 2)))] > 0.0 { s |= 1 << c; } } if s == 0 || s == 255 { continue; }
            for r in &table[s] {
                let ids: SmallVec<[u128; 8]> = r.iter().map(|&e| { let (a, b) = ends(e as usize); let at = |c: usize| [x + (c & 1), y + (c >> 1 & 1), z + (c >> 2)]; let g = at(a); let i = [o[0] + g[0] as i32, o[1] + g[1] as i32, o[2] + g[2] as i32]; let id = name_of(i, e as usize / 4); let w = at(b);
                    verts.push((id, i, e as usize / 4, v[g[0] + M * (g[1] + M * g[2])], v[w[0] + M * (w[1] + M * w[2])])); id }).collect();
                // Three or four corners a face; what is left of a longer ring goes on in quads.
                let mut k = 1; while k + 1 < ids.len() { let n = if ids.len() - k > 2 { 4 } else { 3 }; for q in (0..n - 1).rev() { rings.push(ids[k + q]); } rings.push(ids[0]); sizes.push(n as u8); k += n - 2; }
            }
        } } }
        verts.sort_unstable_by_key(|v| v.0); verts.dedup_by_key(|v| v.0); (verts.into_iter().map(|(id, i, a, fa, fb)| (id, cut(i, a, fa, fb))).collect(), rings, sizes)
    }).collect();
    let mut all: Vec<(u128, Vec3)> = parts.iter().flat_map(|p| p.0.iter().copied()).collect(); all.par_sort_by_key(|v| v.0); all.dedup_by_key(|v| v.0);
    out.corner_vert = parts.par_iter().flat_map_iter(|p| p.1.iter().map(|id| all.binary_search_by_key(id, |v| v.0).unwrap_or(0) as u32)).collect(); let mut n = 0; out.face_offsets.extend(parts.iter().flat_map(|p| &p.2).map(|s| { n += *s as u32; n }));
    out.positions = all.into_iter().map(|v| v.1).collect(); out.rebuild_edges(); Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every pattern of a cube gives closed borders: each cut edge once in, once out.
    #[test]
    fn table_is_closed() { for (s, p) in table().iter().enumerate() { let mut n = [0; 12]; for e in p.iter().flatten() { n[*e as usize] += 1; } for (e, k) in n.iter().enumerate() { let (a, b) = ends(e); assert_eq!(edge_of(a, b), e); assert_eq!(*k, ((s >> a & 1) != (s >> b & 1)) as i32, "pattern {s} edge {e}"); } assert!(p.iter().all(|r| r.len() >= 3)); } }
    #[test]
    fn a_ball_is_round_and_closed() {
        let e = MetaElement::default(); let m = polygonize("b", &[(&e, Mat4::IDENTITY)], 0.05, 0.6).unwrap(); m.validate().unwrap(); let r = 2.0 * (1.0 - 0.3f64.cbrt()).sqrt(); assert!(m.edge_corners().iter().all(|e| e.1 == 2)); assert!((m.volume() / (4.0 / 3.0 * std::f64::consts::PI * r.powi(3)) - 1.0).abs() < 5e-3, "{}", m.volume());
        assert!(m.positions.iter().all(|p| (p.length() as f64 - r).abs() < 1e-3)); assert_eq!((m.verts_len(), m.faces_len()), (9984, 12218));
    }
}
