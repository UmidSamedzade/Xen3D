//! Mesh primitives, numbered as Blender's nodes number them.
use crate::{build::*, field::*, geo::*, run::*, value::*};
use rayon::prelude::*;
use xen_core::*;

fn give(n: &mut N, mut m: Mesh, uv: Vec<Vec2>, flags: &[(&str, std::ops::Range<usize>)]) -> Result<()> {
    if n.used("UV Map") { let name = anonymous(); m.attributes.insert(name.clone(), Attribute { domain: Domain::Corner, data: AttrData::Float2(uv) }); n.out("UV Map", attr(&name, Ty::V))?; }
    for (key, r) in flags { if n.used(key) { let name = anonymous(); m.attributes.insert(name.clone(), Attribute { domain: Domain::Face, data: AttrData::Bool((0..m.faces_len()).map(|f| r.contains(&f)).collect()) }); n.out(key, attr(&name, Ty::B))?; } }
    // Blender gives them one empty slot.
    if m.materials.is_empty() { m.materials.push(None); } n.out("Mesh", Geo::of_mesh(m))
}
/// Edges in the order and direction in which faces come upon them, each face beginning with its last.
fn walk_edges(m: &mut Mesh) {
    let mut new: Vec<u32> = vec![u32::MAX; m.edges_len()]; let mut l = Vec::with_capacity(new.len()); for f in 0..m.faces_len() { let r = m.face(f); for c in std::iter::once(r.end - 1).chain(r.start..r.end - 1) { let e = m.corner_edge[c] as usize; if new[e] == u32::MAX { new[e] = l.len() as u32; let d = if c + 1 == r.end { r.start } else { c + 1 }; l.push([m.corner_vert[c], m.corner_vert[d]]); } } }
    if l.len() == new.len() { m.edges = l; for e in &mut m.corner_edge { *e = new[*e as usize]; } }
}
pub fn line(count: usize, start: Vec3, step: Vec3) -> Mesh { Mesh { positions: (0..count).map(|i| start + step * i as f32).collect(), edges: (1..count as u32).map(|i| [i - 1, i]).collect(), ..Default::default() } }
pub fn grid(nx: usize, ny: usize, sx: f32, sy: f32) -> (Mesh, Vec<Vec2>) {
    let (ex, ey) = (nx - 1, ny - 1); let (dx, dy) = (if ex == 0 { 0.0 } else { sx / ex as f32 }, if ey == 0 { 0.0 } else { sy / ey as f32 }); let (ox, oy) = (if ex == 0 { 0.0 } else { sx * 0.5 }, if ey == 0 { 0.0 } else { sy * 0.5 });
    let positions = (0..nx * ny).into_par_iter().with_min_len(4096).map(|i| Vec3::new((i / ny) as f32 * dx - ox, (i % ny) as f32 * dy - oy, 0.0)).collect(); let v = |x: usize, y: usize| (x * ny + y) as u32;
    let ne = nx * ey + ny * ex; let edges = (0..ne).into_par_iter().with_min_len(4096).map(|i| if i < nx * ey { let (x, y) = (i / ey.max(1), i % ey.max(1)); [v(x, y), v(x, y + 1)] } else { let j = i - nx * ey; let (y, x) = (j / ex.max(1), j % ex.max(1)); [v(x, y), v(x + 1, y)] }).collect();
    let nf = ex * ey; let corner = |c: usize| { let f = c / 4; let (x, y) = (f / ey, f % ey); match c % 4 { 0 => (x, y), 1 => (x + 1, y), 2 => (x + 1, y + 1), _ => (x, y + 1) } }; let corner_vert = (0..nf * 4).into_par_iter().with_min_len(4096).map(|c| { let (x, y) = corner(c); v(x, y) }).collect();
    let corner_edge = (0..nf * 4).into_par_iter().with_min_len(4096).map(|c| { let f = c / 4; let (x, y) = (f / ey, f % ey); let h = |x: usize, y: usize| nx * ey + y * ex + x; let w = |x: usize, y: usize| x * ey + y; (match c % 4 { 0 => h(x, y), 1 => w(x + 1, y), 2 => h(x, y + 1), _ => w(x, y) }) as u32 }).collect();
    let mut m = Mesh { positions, edges, corner_vert, corner_edge, face_offsets: if nf > 0 { (0..=nf as u32).map(|f| f * 4).collect() } else { vec![] }, ..Default::default() }; if nf > 0 { flat(&mut m); }
    let (kx, ky) = (if ex > 0 { 1.0 / ex as f32 } else { 0.0 }, if ey > 0 { 1.0 / ey as f32 } else { 0.0 }); let uv = (0..nf * 4).into_par_iter().with_min_len(4096).map(|c| { let (x, y) = corner(c); Vec2::new(x as f32 * kx, y as f32 * ky) }).collect(); (m, uv)
}
pub fn cube(size: Vec3, d: [usize; 3]) -> (Mesh, Vec<Vec2>) {
    let [nx, ny, nz] = d; let e = [nx - 1, ny - 1, nz - 1]; let mut id = std::collections::HashMap::new(); let mut positions = vec![]; let at = |i: usize, a: usize| size[a] * -0.5 + i as f32 * (size[a] / e[a] as f32);
    for z in 0..nz { for y in 0..ny { for x in 0..nx { if z == 0 || z == nz - 1 || y == 0 || y == ny - 1 || x == 0 || x == nx - 1 { id.insert((x, y, z), positions.len() as u32); positions.push(Vec3::new(at(x, 0), at(y, 1), at(z, 2))); } } } }
    let mut cv = vec![]; let mut uv = vec![]; let v = |x, y, z| id.get(&(x, y, z)).copied().unwrap_or(0); let (u, w, h) = (0.25 / e[0] as f32, 0.25 / e[1] as f32, 0.25 / e[2] as f32); let mut quad = |p: [(usize, usize, usize); 4], t: &dyn Fn(usize, usize, usize) -> Vec2| for (x, y, z) in p { cv.push(v(x, y, z)); uv.push(t(x, y, z)); };
    for y in 0..e[1] { for x in 0..e[0] { quad([(x, y, 0), (x, y + 1, 0), (x + 1, y + 1, 0), (x + 1, y, 0)], &|x, y, _| Vec2::new(0.25 + x as f32 * u, 0.375 - y as f32 * w)); } }
    for z in 0..e[2] { for x in 0..e[0] { quad([(x, 0, z), (x + 1, 0, z), (x + 1, 0, z + 1), (x, 0, z + 1)], &|x, _, z| Vec2::new(0.25 + x as f32 * u, 0.375 + z as f32 * h)); } }
    for y in 0..e[1] { for x in 0..e[0] { quad([(x, y, e[2]), (x + 1, y, e[2]), (x + 1, y + 1, e[2]), (x, y + 1, e[2])], &|x, y, _| Vec2::new(0.25 + x as f32 * u, 0.625 + y as f32 * w)); } }
    for z in 0..e[2] { for x in 0..e[0] { quad([(x, e[1], z), (x, e[1], z + 1), (x + 1, e[1], z + 1), (x + 1, e[1], z)], &|x, _, z| Vec2::new(1.0 - x as f32 * u, 0.375 + z as f32 * h)); } }
    for z in 0..e[2] { for y in 0..e[1] { quad([(0, y, z), (0, y, z + 1), (0, y + 1, z + 1), (0, y + 1, z)], &|_, y, z| Vec2::new(0.25 - y as f32 * w, 0.375 + z as f32 * h)); } }
    for z in 0..e[2] { for y in 0..e[1] { quad([(e[0], y, z), (e[0], y + 1, z), (e[0], y + 1, z + 1), (e[0], y, z + 1)], &|_, y, z| Vec2::new(0.5 + y as f32 * w, 0.375 + z as f32 * h)); } }
    let mut m = Mesh { positions, face_offsets: (0..=cv.len() as u32 / 4).map(|f| f * 4).collect(), corner_vert: cv, ..Default::default() }; calc_edges(&mut m, vec![]); flat(&mut m); (m, uv)
}
fn ring(i: usize, n: usize) -> (f32, f32) { let a = std::f32::consts::TAU * i as f32 / n as f32; (a.cos(), a.sin()) }
fn circle(n: usize, r: f32, fill: &str) -> Mesh {
    let mut p: Vec<Vec3> = (0..n).map(|i| { let (c, s) = ring(i, n); Vec3::new(r * c, r * s, 0.0) }).collect(); let next = |i: u32| (i + 1) % n as u32; let mut edges: Vec<[u32; 2]> = (0..n as u32).map(|i| [i, next(i)]).collect(); let (mut fo, mut cv) = (vec![], vec![]);
    match fill { "NGON" => { fo = vec![0, n as u32]; cv = (0..n as u32).collect(); } "TRIANGLE_FAN" => { let c = n as u32; p.push(Vec3::ZERO); edges.extend((0..c).map(|i| [c, i])); fo = (0..=c).map(|i| i * 3).collect(); cv = (0..c).flat_map(|i| [i, next(i), c]).collect(); } _ => {} }
    let mut m = Mesh { positions: p, edges, face_offsets: fo, corner_vert: cv, ..Default::default() }; if m.faces_len() > 0 { link_edges(&mut m); flat(&mut m); } m
}
/// Rings from top to bottom: the filling of the top, the side, the filling of the bottom. Gives how many faces the top, the side and the bottom have.
#[allow(clippy::too_many_arguments)]
fn cone(n: usize, side: usize, fill: usize, rt: f32, rb: f32, depth: f32, kind: &str, shift: f32) -> (Mesh, Vec<Vec2>, [usize; 3]) {
    let (tp, bp) = (rt == 0.0, rb == 0.0); if tp && bp { return (line(2, Vec3::new(0.0, 0.0, depth + shift), Vec3::new(0.0, 0.0, -depth)), vec![], [0; 3]); } let nn = n as u32;
    // Each ring: radius, height, how far out on the disc of its cap (None: not on one), and whether it belongs to the bottom's.
    struct R { r: f32, z: f32 } let mut rings: Vec<R> = vec![]; let filled = kind != "NONE"; let fan = kind == "TRIANGLE_FAN"; let ft = if !filled || tp { 0 } else { fill }; let fb = if !filled || bp { 0 } else { fill };
    let top_centre = tp || filled && fan; let bot_centre = bp || filled && fan; for i in 1..ft { rings.push(R { r: rt * i as f32 / fill as f32, z: depth + shift }); }
    for i in 0..=side { if i == 0 && tp || i == side && bp { continue; } let t = i as f32 / side as f32; rings.push(R { r: rt + (rb - rt) * t, z: depth - depth * t + shift }); } for i in 1..fb { rings.push(R { r: rb * (1.0 - i as f32 / fill as f32), z: shift }); }
    let mut p = vec![]; if top_centre { p.push(Vec3::new(0.0, 0.0, depth + shift)); } let base = p.len() as u32; for r in &rings { p.extend((0..n).map(|i| { let (c, s) = ring(i, n); Vec3::new(r.r * c, r.r * s, r.z) })); } if bot_centre { p.push(Vec3::new(0.0, 0.0, shift)); } let last = p.len() as u32 - 1;
    let v = |k: usize, i: u32| base + k as u32 * nn + i % nn; let mut edges = vec![]; if top_centre { edges.extend((0..nn).map(|i| [0, v(0, i)])); }
    for k in 0..rings.len() { edges.extend((0..nn).map(|i| [v(k, i), v(k, i + 1)])); if k + 1 < rings.len() { edges.extend((0..nn).map(|i| [v(k, i), v(k + 1, i)])); } } let e = rings.len() - 1; if bot_centre { edges.extend((0..nn).map(|i| [v(e, i), last])); }
    let (mut fo, mut cv, mut uv) = (vec![0u32], vec![], vec![]); let disc = |i: u32, t: f32, bottom: bool| { let (c, s) = ring(i as usize % n, n); Vec2::new(if bottom { 0.75 } else { 0.25 } + 0.225 * t * c, 0.25 + 0.225 * t * s) };
    // Bands between rings, with the cap centres as rings of one point: those before `a` are the top's, those from `b` on the bottom's.
    let top_bands = if tp { side } else { ft }; let side_bands = if tp || bp { 0 } else { side }; let bot_bands = if bp { side } else { fb };
    if ft > 0 && !fan { fo.push(nn); for i in 0..nn { cv.push(v(0, i)); uv.push(disc(i, 1.0 / fill as f32, false)); } } let mut k = 0usize; // the ring above the next band
    let v0 = if filled { 0.5 } else { 0.0 };
    for b in 0..top_bands { let (ti, to) = (b as f32 / top_bands as f32, (b + 1) as f32 / top_bands as f32); if b == 0 { if !top_centre { continue; } for i in 0..nn { cv.extend([v(0, i), v(0, i + 1), 0]); uv.extend([disc(i, to, false), disc(i + 1, to, false), Vec2::splat(0.25)]); fo.push(cv.len() as u32); } } else { for i in 0..nn { cv.extend([v(k, i), v(k + 1, i), v(k + 1, i + 1), v(k, i + 1)]); uv.extend([disc(i, ti, false), disc(i, to, false), disc(i + 1, to, false), disc(i + 1, ti, false)]); fo.push(cv.len() as u32); } k += 1; } }
    let after_top = fo.len() - 1;
    for b in 0..side_bands { let (a, c) = (v0 + (1.0 - v0) * b as f32 / side as f32, v0 + (1.0 - v0) * (b + 1) as f32 / side as f32); for i in 0..nn { cv.extend([v(k, i), v(k + 1, i), v(k + 1, i + 1), v(k, i + 1)]); let (x, y) = (i as f32 / n as f32, (i + 1) as f32 / n as f32); uv.extend([Vec2::new(x, a), Vec2::new(x, c), Vec2::new(y, c), Vec2::new(y, a)]); fo.push(cv.len() as u32); } k += 1; }
    let after_side = fo.len() - 1;
    for b in 0..bot_bands { let (to, ti) = (1.0 - b as f32 / bot_bands as f32, 1.0 - (b + 1) as f32 / bot_bands as f32); if b + 1 == bot_bands { if bot_centre { for i in 0..nn { cv.extend([v(k, i), last, v(k, i + 1)]); uv.extend([disc(i, to, true), Vec2::new(0.75, 0.25), disc(i + 1, to, true)]); fo.push(cv.len() as u32); } } else { for i in (0..nn).rev() { cv.push(v(k, i)); uv.push(disc(i, to, true)); } fo.push(cv.len() as u32); } } else { for i in 0..nn { cv.extend([v(k, i), v(k + 1, i), v(k + 1, i + 1), v(k, i + 1)]); uv.extend([disc(i, to, true), disc(i, ti, true), disc(i + 1, ti, true), disc(i + 1, to, true)]); fo.push(cv.len() as u32); } k += 1; } }
    let all = fo.len() - 1; let counts = [if tp { 0 } else { after_top }, 0, if bp { 0 } else { all - after_side }]; let counts = [counts[0], all - counts[0] - counts[2], counts[2]];
    let mut m = Mesh { positions: p, edges, face_offsets: fo, corner_vert: cv, ..Default::default() }; link_edges(&mut m); flat(&mut m); (m, uv, counts)
}
fn uv_sphere(seg: usize, rings: usize, r: f32) -> (Mesh, Vec<Vec2>) {
    let n = seg as u32; let mut p = vec![Vec3::new(0.0, 0.0, r)]; for k in 1..rings { let t = std::f32::consts::PI * k as f32 / rings as f32; let (z, s) = (t.cos(), t.sin()); p.extend((1..=seg).map(|i| { let (c, q) = ring(i, seg); Vec3::new(s * c * r, s * q * r, z * r) })); } p.push(Vec3::new(0.0, 0.0, -r)); let last = p.len() as u32 - 1; let v = |k: usize, i: u32| 1 + k as u32 * n + i % n;
    let mut edges: Vec<[u32; 2]> = (0..n).map(|i| [0, v(0, i)]).collect(); for k in 0..rings - 1 { edges.extend((0..n).map(|i| [v(k, i), v(k, i + 1)])); if k + 2 < rings { edges.extend((0..n).map(|i| [v(k, i), v(k + 1, i)])); } } edges.extend((0..n).map(|i| [last, v(rings - 2, i)]));
    let (mut cv, mut uv, mut fo) = (vec![], vec![], vec![0u32]); let (u, w) = (|i: u32| i as f32 / n as f32, |k: usize| k as f32 / rings as f32); for i in 0..n { cv.extend([0, v(0, i), v(0, i + 1)]); uv.extend([Vec2::new((i as f32 + 0.5) / n as f32, 0.0), Vec2::new(u(i), w(1)), Vec2::new(u(i + 1), w(1))]); fo.push(cv.len() as u32); }
    for k in 0..rings - 2 { for i in 0..n { cv.extend([v(k, i), v(k + 1, i), v(k + 1, i + 1), v(k, i + 1)]); uv.extend([Vec2::new(u(i), w(k + 1)), Vec2::new(u(i), w(k + 2)), Vec2::new(u(i + 1), w(k + 2)), Vec2::new(u(i + 1), w(k + 1))]); fo.push(cv.len() as u32); } }
    for i in 0..n { cv.extend([last, v(rings - 2, i + 1), v(rings - 2, i)]); uv.extend([Vec2::new((i as f32 + 0.5) / n as f32, 1.0), Vec2::new(u(i + 1), w(rings - 1)), Vec2::new(u(i), w(rings - 1))]); fo.push(cv.len() as u32); }
    let mut m = Mesh { positions: p, edges, face_offsets: fo, corner_vert: cv, ..Default::default() }; link_edges(&mut m); flat(&mut m); (m, uv)
}

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let empty = |n: &mut N, why: &str| -> Result<bool> { n.note(why.into()); for o in n.node.outputs.iter() { let v = value_of(&geonodes::zero(&o.kind), &o.kind); n.out(&o.identifier, v)?; } Ok(true) };
    let limit = |v: i32| v.clamp(0, 1 << 26) as usize;
    match id {
        "GeometryNodeMeshGrid" => { let (x, y) = (limit(n.i32("Vertices X")?), limit(n.i32("Vertices Y")?)); if x < 1 || y < 1 { return empty(n, "vertices must be at least 1"); } if x.saturating_mul(y) > 1 << 29 { return Err(XenError::invalid("a grid of more than 536 million vertices")); } let (m, uv) = grid(x, y, n.f32("Size X")?, n.f32("Size Y")?); give(n, m, uv, &[])?; }
        "GeometryNodeMeshCube" => {
            let s = n.vec("Size")?; let d = [limit(n.i32("Vertices X")?), limit(n.i32("Vertices Y")?), limit(n.i32("Vertices Z")?)]; if d.iter().any(|x| *x < 1) { return empty(n, "vertices must be at least 1"); } let flat_ = d.iter().filter(|x| **x > 1).count();
            if flat_ == 3 { let (m, uv) = cube(s, d); give(n, m, uv, &[])?; }
            else if flat_ == 2 { let (mut m, uv) = if d[2] == 1 { grid(d[0], d[1], s.x, s.y) } else if d[1] == 1 { grid(d[0], d[2], s.x, s.z) } else { grid(d[1], d[2], s.y, s.z) }; if d[1] == 1 { for p in &mut m.positions { *p = Vec3::new(p.x, 0.0, p.y); } } else if d[0] == 1 { for p in &mut m.positions { *p = Vec3::new(0.0, p.x, p.y); } } give(n, m, uv, &[])?; }
            else { let a = (0..3).find(|a| d[*a] > 1); let m = match a { None => line(1, Vec3::ZERO, Vec3::ZERO), Some(a) => { let mut s0 = Vec3::ZERO; s0[a] = -s[a] * 0.5; let mut st = Vec3::ZERO; st[a] = s[a] / (d[a] - 1) as f32; line(d[a], s0, st) } }; give(n, m, vec![], &[])?; }
        }
        "GeometryNodeMeshLine" => {
            let start = n.vec("Start Location")?; let off = n.vec("Offset")?;
            let (c, d) = if n.prop("mode") == "END_POINTS" { let dv = off - start; if n.prop("count_mode") == "RESOLUTION" { let r = n.f32("Resolution")?.max(0.0001); let l = dv.length(); let c = (l / r) as i32 + 1; (c, dv.normalize_or_zero() * r) } else { let c = n.i32("Count")?; (c, if c == 1 { Vec3::ZERO } else { dv / (c - 1) as f32 }) } } else { (n.i32("Count")?, off) };
            if c < 1 { return empty(n, "a line needs a point"); } let m = line(limit(c), start, d); give(n, m, vec![], &[])?;
        }
        "GeometryNodeMeshCircle" => { let (v, r) = (n.i32("Vertices")?, n.f32("Radius")?); if v < 3 { return empty(n, "vertices must be at least 3"); } let m = circle(limit(v), r, n.prop("fill_type")); give(n, m, vec![], &[])?; }
        "GeometryNodeMeshCylinder" | "GeometryNodeMeshCone" => {
            let cyl = id == "GeometryNodeMeshCylinder"; let (v, s, f) = (n.i32("Vertices")?, n.i32("Side Segments")?, n.i32("Fill Segments")?); if v < 3 || s < 1 { return empty(n, "vertices must be at least 3, side segments at least 1"); } let kind = n.prop("fill_type"); if kind != "NONE" && f < 1 { return empty(n, "fill segments must be at least 1"); }
            let d = n.f32("Depth")?; let (a, b) = if cyl { let r = n.f32("Radius")?; (r, r) } else { (n.f32("Radius Top")?, n.f32("Radius Bottom")?) }; let (mut m, uv, c) = cone(limit(v), limit(s), limit(f), a, b, d, kind, if cyl { -0.5 * d } else { 0.0 });
            // Without caps the ends are their rings of points.
            if kind == "NONE" { let nv = m.verts_len(); let ring = |r: f32| if r == 0.0 { 1 } else { limit(v) }; let (top, low) = (ring(a), nv - ring(b)); let side = c[0]..c[0] + c[1]; for (key, r) in [("Top", 0..top), ("Bottom", low..nv)] { if n.used(key) { let name = anonymous(); m.attributes.insert(name.clone(), Attribute { domain: Domain::Point, data: AttrData::Bool((0..nv).map(|i| r.contains(&i)).collect()) }); n.out(key, attr(&name, Ty::B))?; } } give(n, m, uv, &[("Side", side)])?; return Ok(true); }
            // A tip counts as an end as well.
            if a == 0.0 || b == 0.0 { let nv = m.verts_len(); let (t, s, w) = (c[0], c[1], c[2]); for (key, tip, at, faces) in [("Top", a == 0.0, 0, 0..t), ("Bottom", b == 0.0, nv - 1, t + s..t + s + w)] { if !n.used(key) { continue; } let name = anonymous(); let x = if tip { Attribute { domain: Domain::Point, data: AttrData::Bool((0..nv).map(|i| i == at).collect()) } } else { Attribute { domain: Domain::Face, data: AttrData::Bool((0..m.faces_len()).map(|f| faces.contains(&f)).collect()) } }; m.attributes.insert(name.clone(), x); n.out(key, attr(&name, Ty::B))?; } give(n, m, uv, &[("Side", t..t + s)])?; return Ok(true); }
            give(n, m, uv, &[("Top", 0..c[0]), ("Side", c[0]..c[0] + c[1]), ("Bottom", c[0] + c[1]..c[0] + c[1] + c[2])])?;
        }
        "GeometryNodeMeshUVSphere" => { let (s, r, k) = (n.i32("Segments")?, n.i32("Rings")?, n.f32("Radius")?); if s < 3 || r < 2 { return empty(n, "segments must be at least 3, rings at least 2"); } let (m, uv) = uv_sphere(limit(s), limit(r), k); give(n, m, uv, &[])?; }
        "GeometryNodeMeshIcoSphere" => { let (s, r) = (n.i32("Subdivisions")?.clamp(1, 11), n.f32("Radius")?); let mut m = xen_mesh::prim::ico_sphere(s as u32, r)?; let uv = m.uv_maps.first().and_then(|u| m.uv(u)).map(<[Vec2]>::to_vec).unwrap_or_default(); m.attributes.clear(); m.uv_maps.clear(); m.materials.clear(); m.name.clear(); flat(&mut m); walk_edges(&mut m); give(n, m, uv, &[])?; }
        _ => return Ok(false),
    }
    Ok(true)
}
