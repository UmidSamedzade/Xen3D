//! Primitives with Blender's topology, winding, vertex order and UVs ("UVMap"), centred on the origin.
//! (Blender numbers the first meridian of some UV spheres by rounding noise; here it is always in order.)
use std::f64::consts::{PI, TAU};
use xen_core::*;
/// How a disc is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap { None, #[default] Ngon, Tris }

fn make(name: &str, p: Vec<Vec3>, f: Vec<Vec<u32>>, uv: Vec<Vec2>) -> Result<Mesh> {
    let mut m = Mesh { name: name.into(), positions: p, face_offsets: vec![0], ..Default::default() };
    for f in &f { m.corner_vert.extend_from_slice(f); m.face_offsets.push(m.corner_vert.len() as u32); }
    crate::edit::rebuild_edges(&mut m); m.set_uv("UVMap", uv)?; Ok(m)
}
fn at_least(what: &str, n: u32, min: u32) -> Result<()> { if n < min { Err(XenError::invalid(format!("{what} is {n}; at least {min} is needed"))) } else if n > 1 << 24 { Err(XenError::invalid(format!("{what} is {n}; the limit is {}", 1 << 24))) } else { Ok(()) } }
fn v2(x: f64, y: f64) -> Vec2 { Vec2::new(x as f32, y as f32) }
/// Point i of n on the unit circle, from +Y toward +X; quarter turns are exact.
fn ring(i: u32, n: u32) -> (f64, f64) {
    if (i as u64 * 4).is_multiple_of(n as u64) { return [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][(i as u64 * 4 / n as u64) as usize % 4]; }
    let a = TAU * i as f64 / n as f64; (a.sin(), a.cos())
}

pub fn cube(size: f32) -> Result<Mesh> {
    let h = size * 0.5; let p = (0..8).map(|i| Vec3::new(if i & 4 != 0 { h } else { -h }, if i & 2 != 0 { h } else { -h }, if i & 1 != 0 { h } else { -h })).collect();
    let f = [[0, 1, 3, 2], [2, 3, 7, 6], [6, 7, 5, 4], [4, 5, 1, 0], [2, 6, 4, 0], [7, 3, 1, 5]].map(|f| f.to_vec()).to_vec();
    let mut uv = vec![]; for (x, y) in [(0.375, 0.0), (0.375, 0.25), (0.375, 0.5), (0.375, 0.75)] { uv.extend([Vec2::new(x, y), Vec2::new(x + 0.25, y), Vec2::new(x + 0.25, y + 0.25), Vec2::new(x, y + 0.25)]); }
    for x in [0.125, 0.625] { uv.extend([Vec2::new(x, 0.5), Vec2::new(x + 0.25, 0.5), Vec2::new(x + 0.25, 0.75), Vec2::new(x, 0.75)]); }
    make("Cube", p, f, uv)
}
/// `x` by `y` faces over a square of side `size`.
pub fn grid(x: u32, y: u32, size: f32) -> Result<Mesh> {
    at_least("grid x", x, 1)?; at_least("grid y", y, 1)?;
    if (x as u64 + 1) * (y as u64 + 1) > 1 << 29 { return Err(XenError::invalid("grid has too many vertices")); }
    let at = |i: u32, n: u32| (i as f64 / n as f64 - 0.5) * size as f64; let w = x + 1;
    let p = (0..=y).flat_map(|j| (0..=x).map(move |i| (i, j))).map(|(i, j)| Vec3::new(at(i, x) as f32, at(j, y) as f32, 0.0)).collect();
    let mut m = Mesh { name: "Grid".into(), positions: p, face_offsets: (0..=x * y).map(|i| i * 4).collect(), ..Default::default() }; let mut uv = Vec::with_capacity((x * y * 4) as usize); m.corner_vert.reserve((x * y * 4) as usize);
    for j in 0..y { for i in 0..x { let a = j * w + i; m.corner_vert.extend([a, a + 1, a + 1 + w, a + w]); for (u, v) in [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)] { uv.push(v2(u as f64 / x as f64, v as f64 / y as f64)); } } }
    crate::edit::rebuild_edges(&mut m); m.set_uv("UVMap", uv)?; Ok(m)
}
pub fn plane(size: f32) -> Result<Mesh> { let mut m = grid(1, 1, size)?; m.name = "Plane".into(); Ok(m) }
pub fn uv_sphere(seg: u32, rings: u32, r: f32) -> Result<Mesh> {
    at_least("sphere segments", seg, 3)?; at_least("sphere rings", rings, 3)?; let k = rings - 1; // rings of vertices
    if seg as u64 * rings as u64 > 1 << 28 { return Err(XenError::invalid("sphere has too many faces")); }
    let r = r as f64; let at = |j: u32, i: u32| { let ((s, c), a) = (ring(j, seg), PI * i as f64 / rings as f64); let z = if 2 * i == rings { 0.0 } else { a.cos() }; DVec3::new(s * a.sin() * r, c * a.sin() * r, z * r).as_vec3() };
    let mut p = vec![Vec3::new(0.0, 0.0, r as f32)]; p.extend((1..=k).map(|i| at(0, i))); p.push(Vec3::new(0.0, 0.0, -r as f32)); for j in 1..seg { p.extend((1..=k).map(|i| at(j, i))); }
    let v = |j: u32, i: u32| if j.is_multiple_of(seg) { i } else { k + 2 + (j % seg - 1) * k + i - 1 }; let (north, south) = (0, k + 1);
    // Blender unwraps by atan2, u falling as the angle grows from +Y toward +X: 0.75, wrapping at -X.
    let mut f = vec![]; let mut uv = vec![]; let s = seg as f64;
    for j in 0..seg {
        let mut u1 = 0.75 - (j as f64 + 1.0) / s; if u1 < -1e-9 { u1 += 1.0; } let u0 = u1 + 1.0 / s; let w = |i: u32| 1.0 - i as f64 / rings as f64;
        f.push(vec![south, v(j, k), v(j + 1, k)]); uv.extend([v2((u0 + u1) / 2.0, 0.0), v2(u0, w(k)), v2(u1, w(k))]);
        for i in 1..k { f.push(vec![v(j, i + 1), v(j, i), v(j + 1, i), v(j + 1, i + 1)]); uv.extend([v2(u0, w(i + 1)), v2(u0, w(i)), v2(u1, w(i)), v2(u1, w(i + 1))]); }
        f.push(vec![v(j, 1), north, v(j + 1, 1)]); uv.extend([v2(u0, w(1)), v2((u0 + u1) / 2.0, 1.0), v2(u1, w(1))]);
    }
    make("Sphere", p, f, uv)
}
/// `subdiv` 1 is the icosahedron, as in Blender.
pub fn ico_sphere(subdiv: u32, r: f32) -> Result<Mesh> {
    if !(1..=10).contains(&subdiv) { return Err(XenError::invalid(format!("icosphere subdivisions is {subdiv}; 1 to 10 are allowed"))); }
    let z = 1.0 / 5f64.sqrt(); let q = 2.0 * z; let row = |a0: f64, z: f64| (0..5).map(move |i| { let a = (a0 - 72.0 * i as f64).to_radians(); DVec3::new(q * a.cos(), q * a.sin(), z) });
    let mut p = vec![DVec3::NEG_Z]; p.extend(row(-36.0, -z)); p.extend(row(-72.0, z)); p.push(DVec3::Z);
    let mut f: Vec<[u32; 3]> = vec![[0, 1, 2], [1, 0, 5], [0, 2, 3], [0, 3, 4], [0, 4, 5], [1, 5, 10], [2, 1, 6], [3, 2, 7], [4, 3, 8], [5, 4, 9], [1, 10, 6], [2, 6, 7], [3, 7, 8], [4, 8, 9], [5, 9, 10], [6, 10, 11], [7, 6, 11], [8, 7, 11], [9, 8, 11], [10, 9, 11]];
    let (a, h) = (1.0 / 11.0, 3f64.sqrt() / 22.0); let t = |x: f64, y: f64| DVec2::new(x * a, y * 2.0 * h);
    let mut uv: Vec<[DVec2; 3]> = vec![[t(2., 0.), t(3., 1.), t(1., 1.)], [t(3., 1.), t(4., 0.), t(5., 1.)], [t(10., 0.), t(11., 1.), t(9., 1.)], [t(8., 0.), t(9., 1.), t(7., 1.)], [t(6., 0.), t(7., 1.), t(5., 1.)],
        [t(3., 1.), t(5., 1.), t(4., 2.)], [t(1., 1.), t(3., 1.), t(2., 2.)], [t(9., 1.), t(11., 1.), t(10., 2.)], [t(7., 1.), t(9., 1.), t(8., 2.)], [t(5., 1.), t(7., 1.), t(6., 2.)],
        [t(3., 1.), t(4., 2.), t(2., 2.)], [t(1., 1.), t(2., 2.), t(0., 2.)], [t(9., 1.), t(10., 2.), t(8., 2.)], [t(7., 1.), t(8., 2.), t(6., 2.)], [t(5., 1.), t(6., 2.), t(4., 2.)],
        [t(2., 2.), t(4., 2.), t(3., 3.)], [t(0., 2.), t(2., 2.), t(1., 3.)], [t(8., 2.), t(10., 2.), t(9., 3.)], [t(6., 2.), t(8., 2.), t(7., 3.)], [t(4., 2.), t(6., 2.), t(5., 3.)]];
    for _ in 1..subdiv {
        let mut map = std::collections::HashMap::with_capacity(f.len() * 2);
        let mut mid = |a: u32, b: u32, p: &mut Vec<DVec3>| *map.entry((a.min(b), a.max(b))).or_insert_with(|| { p.push((p[a as usize] + p[b as usize]) * 0.5); p.len() as u32 - 1 });
        let m: Vec<[u32; 3]> = f.iter().map(|&[a, b, c]| { let ca = mid(c, a, &mut p); [mid(a, b, &mut p), mid(b, c, &mut p), ca] }).collect();
        let mut nf: Vec<[u32; 3]> = f.iter().zip(&m).map(|(f, m)| [f[0], m[0], m[2]]).collect(); let mut nuv: Vec<[DVec2; 3]> = uv.iter().map(|&[a, b, c]| [a, (a + b) * 0.5, (a + c) * 0.5]).collect();
        for i in (0..f.len()).rev() {
            let ([_, b, c], [ab, bc, ca]) = (f[i], m[i]); nf.extend([[ca, bc, c], [ca, ab, bc], [ab, b, bc]]);
            let [a, b, c] = uv[i]; let (ab, bc, ca) = ((a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5); nuv.extend([[ca, bc, c], [ca, ab, bc], [ab, b, bc]]);
        }
        f = nf; uv = nuv;
    }
    let mut m = Mesh { name: "Icosphere".into(), positions: p.iter().map(|p| (p.normalize() * r as f64).as_vec3()).collect(), face_offsets: (0..=f.len() as u32).map(|i| i * 3).collect(), corner_vert: f.into_iter().flatten().collect(), ..Default::default() };
    crate::edit::rebuild_edges(&mut m); m.set_uv("UVMap", uv.into_iter().flatten().map(|p| p.as_vec2()).collect())?; Ok(m)
}
pub fn cylinder(seg: u32, r: f32, depth: f32, cap: Cap) -> Result<Mesh> { let mut m = cone(seg, r, r, depth, cap)?; m.name = "Cylinder".into(); Ok(m) }
/// `r1` at the bottom (-Z), `r2` at the top; a zero radius makes a point.
pub fn cone(seg: u32, r1: f32, r2: f32, depth: f32, cap: Cap) -> Result<Mesh> {
    at_least("cone vertices", seg, 3)?; let h = depth * 0.5; let (pt1, pt2) = (r1 == 0.0, r2 == 0.0);
    if pt1 && pt2 { return Err(XenError::invalid("both cone radii are 0; give at least one a size")); }
    let mut p = vec![]; let tris = cap == Cap::Tris; let (c1, c2) = (tris && !pt1, tris && !pt2);
    let mut centre = [0; 2]; if c1 { centre[0] = p.len() as u32; p.push(Vec3::new(0.0, 0.0, -h)); } if c2 { centre[1] = p.len() as u32; p.push(Vec3::new(0.0, 0.0, h)); }
    let at = |i: u32, r: f32, z: f32| { let (s, c) = ring(i, seg); Vec3::new((s * r as f64) as f32, (c * r as f64) as f32, z) };
    let base = p.len() as u32; let both = !pt1 && !pt2; let step = if both { 2 } else { 1 };
    for i in 0..seg { if !pt1 { p.push(at(i, r1, -h)); } if !pt2 { p.push(at(i, r2, h)); } }
    let apex = p.len() as u32; if pt1 { p.push(Vec3::new(0.0, 0.0, -h)); } if pt2 { p.push(Vec3::new(0.0, 0.0, h)); }
    let (b, t) = (|i: u32| if pt1 { apex } else { base + (i % seg) * step }, |i: u32| if pt2 { apex } else { base + (i % seg) * step + both as u32 });
    // UVs: the side over the caps' discs, or over the whole tile without caps. A cone's side is a disc.
    let capped = cap != Cap::None; let disc = |i: u32, x: f64| { let (s, c) = ring(i % seg, seg); if capped { v2(x + s * 0.24, 0.25 + c * 0.24) } else { v2(0.5 + s * 0.5, 0.5 + c * 0.5) } }; let mid = |x: f64| if capped { v2(x, 0.25) } else { v2(0.5, 0.5) };
    let lo = if capped { 0.5 } else { 0.0 }; let n = seg as f64; let mut f = vec![]; let mut uv = vec![];
    for i in 0..seg {
        if c1 { f.push(vec![centre[0], b(i), b(i + 1)]); uv.extend([mid(0.75), disc(i, 0.75), disc(i + 1, 0.75)]); }
        if c2 { f.push(vec![centre[1], t(i + 1), t(i)]); uv.extend([mid(0.25), disc(i + 1, 0.25), disc(i, 0.25)]); }
        if both { f.push(vec![b(i), t(i), t(i + 1), b(i + 1)]); let (x0, x1) = (1.0 - i as f64 / n, 1.0 - (i as f64 + 1.0) / n); uv.extend([v2(x0, lo), v2(x0, 1.0), v2(x1, 1.0), v2(x1, lo)]); }
        else if pt2 { f.push(vec![b(i), apex, b(i + 1)]); uv.extend([disc(i, 0.25), mid(0.25), disc(i + 1, 0.25)]); }
        else { f.push(vec![apex, t(i), t(i + 1)]); uv.extend([mid(0.75), disc(i, 0.75), disc(i + 1, 0.75)]); }
        let last = seg - 1;
        if cap == Cap::Ngon && !pt2 && i + 2 == last.max(2) { f.push((0..seg).map(|k| t((seg + 1 - k) % seg)).collect()); uv.extend((0..seg).map(|k| disc((seg + 1 - k) % seg, 0.25))); }
        if cap == Cap::Ngon && !pt1 && i == last { f.push((0..seg).map(&b).collect()); uv.extend((0..seg).map(|k| disc(k, 0.75))); }
    }
    make("Cone", p, f, uv)
}
pub fn torus(major_seg: u32, minor_seg: u32, major_r: f32, minor_r: f32) -> Result<Mesh> {
    at_least("torus major segments", major_seg, 3)?; at_least("torus minor segments", minor_seg, 3)?; if major_seg as u64 * minor_seg as u64 > 1 << 28 { return Err(XenError::invalid("torus has too many faces")); }
    let (a, b) = (major_seg, minor_seg); let mut p = vec![]; let mut f = vec![]; let mut uv = vec![];
    for i in 0..a { let t = TAU * i as f64 / a as f64; for j in 0..b { let s = TAU * j as f64 / b as f64; let r = major_r as f64 + minor_r as f64 * s.cos(); p.push(DVec3::new(r * t.cos(), r * t.sin(), minor_r as f64 * s.sin()).as_vec3()); } }
    // Blender's UV origin sits half a turn round both ways.
    let wrap = |x: f64| { let y = x.rem_euclid(1.0); if y > 1.0 - 1e-9 { 0.0 } else { y } };
    for i in 0..a { for j in 0..b {
        f.push(vec![i * b + j, (i + 1) % a * b + j, (i + 1) % a * b + (j + 1) % b, i * b + (j + 1) % b]);
        let (u, v) = (wrap(i as f64 / a as f64 + 0.5), wrap(j as f64 / b as f64 + 0.5 + if b % 2 == 1 { 0.5 / b as f64 } else { 0.0 })); let (u1, v1) = (u + 1.0 / a as f64, v + 1.0 / b as f64); uv.extend([v2(u, v), v2(u1, v), v2(u1, v1), v2(u, v1)]);
    } }
    make("Torus", p, f, uv)
}
pub fn circle(seg: u32, r: f32, cap: Cap) -> Result<Mesh> {
    at_least("circle vertices", seg, 3)?; let c = (cap == Cap::Tris) as u32; let mut p = vec![Vec3::ZERO; c as usize];
    let at = |i: u32| { let (s, c) = ring((seg - i % seg) % seg, seg); (s, c) }; p.extend((0..seg).map(|i| { let (s, k) = at(i); Vec3::new((s * r as f64) as f32, (k * r as f64) as f32, 0.0) }));
    let u = |i: u32| { let (s, k) = at(i); v2(0.5 + 0.5 * s, 0.5 + 0.5 * k) };
    match cap {
        Cap::None => { let mut m = make("Circle", p, vec![], vec![])?; m.edges = (0..seg).map(|i| [i, (i + 1) % seg]).collect(); m.set_uv("UVMap", vec![])?; Ok(m) }
        Cap::Ngon => make("Circle", p, vec![(0..seg).collect()], (0..seg).map(u).collect()),
        Cap::Tris => make("Circle", p, (0..seg).map(|i| vec![0, 1 + i, 1 + (i + 1) % seg]).collect(), (0..seg).flat_map(|i| [Vec2::splat(0.5), u(i), u(i + 1)]).collect()),
    }
}
