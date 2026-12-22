//! cargo run --release -p xen-modify --example modify_speed: best of three on large meshes, in milliseconds.
use std::time::Instant;
use xen_core::*;
use xen_modify::*;
/// A cube of n x n quads a side blown up to a lumpy ball: closed, all quads.
fn ball(n: usize) -> Mesh {
    let mut id = std::collections::HashMap::new(); let mut p = vec![]; let mut f = vec![];
    let ax = [([1, 0, 0], [0, 1, 0], [0, 0, 1]), ([0, 1, 0], [0, 0, 1], [1, 0, 0]), ([0, 0, 1], [1, 0, 0], [0, 1, 0])];
    for (u, v, w) in ax { for s in [0, n] { for j in 0..n { for i in 0..n {
        let mut q: Vec<u32> = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].iter().map(|&(a, b)| { let k = [0, 1, 2].map(|c| u[c] * a + v[c] * b + w[c] * s); *id.entry(k).or_insert_with(|| { let d = (Vec3::from(k.map(|x| x as f32 / n as f32)) * 2.0 - 1.0).normalize(); p.push(d * (1.0 + 0.1 * (d.x * 7.0).sin() * (d.y * 5.0).cos())); p.len() as u32 - 1 }) }).collect();
        if s == 0 { q.reverse(); } f.push(q);
    } } } }
    Mesh::from_polygons("ball", p, &[], &f).unwrap()
}
fn time(name: &str, m: &Mesh, kind: &str, set: &[(&str, PropValue)]) {
    struct C; impl ModCtx for C { fn object_mesh(&self, _: Id<Object>) -> Result<(std::sync::Arc<Mesh>, Mat4)> { Err(XenError::not_found("object")) } fn render(&self) -> bool { false } fn object_matrix(&self, _: Id<Object>) -> Mat4 { Mat4::IDENTITY } }
    let mut md = Modifier::new("m", kind).unwrap(); for (k, v) in set { md.props.set(k, v.clone()).unwrap(); }
    let mut best = f64::MAX; let mut out = Mesh::default(); for _ in 0..3 { let t = Instant::now(); out = apply(m, &md, &C).unwrap(); best = best.min(t.elapsed().as_secs_f64() * 1e3); }
    println!("{name:34} {:>8} -> {:>8} faces {best:9.1} ms", m.faces_len(), out.faces_len());
}
/// A plate with n x n round holes of 32 sides.
fn plate(nx: usize, ny: usize) -> Mesh {
    let h: Vec<Vec<Vec2>> = (0..nx * ny).map(|i| (0..32).map(|k| { let a = -std::f32::consts::TAU * k as f32 / 32.0; Vec2::new((i % nx) as f32 + 0.5 + 0.3 * a.cos(), (i / nx) as f32 + 0.5 + 0.3 * a.sin()) }).collect()).collect();
    xen_mesh::build::extrude_polygon(&[Vec2::ZERO, Vec2::new(nx as f32, 0.0), Vec2::new(nx as f32, ny as f32), Vec2::new(0.0, ny as f32)], &h, 0.5).unwrap().mesh
}
fn main() {
    let which = std::env::args().nth(1).unwrap_or_default(); let run = |n: &str| n.starts_with(&which);
    let b8 = ball(37);
    if run("subsurf") { time("subsurf 3 levels", &b8, "SUBSURF", &[("levels", 3i64.into())]); let mut u = b8.clone(); u.set_uv("UVMap", (0..u.corners_len()).map(|c| { let p = u.positions[u.corner_vert[c] as usize]; Vec2::new(p.x, p.y) }).collect()).unwrap(); time("subsurf 3 levels with UVs", &u, "SUBSURF", &[("levels", 3i64.into())]); }
    if run("bevel") { let p = plate(20, 10); time("bevel, plate with 200 holes", &p, "BEVEL", &[("width", 0.03f32.into()), ("segments", 3i64.into()), ("limit_method", "ANGLE".into())]); time("bevel, every edge of a ball", &b8, "BEVEL", &[("width", 0.002f32.into()), ("segments", 2i64.into()), ("limit_method", "NONE".into())]); }
    if run("decimate") || run("weld") || run("copies") || run("remesh") {
        let b = ball(148); let mut u = b.clone(); u.set_uv("UVMap", (0..u.corners_len()).map(|c| { let p = u.positions[u.corner_vert[c] as usize]; Vec2::new(p.x + p.z, p.y) }).collect()).unwrap();
        if run("decimate") { for r in [0.5f32, 0.1] { time(&format!("decimate to {r}"), &b, "DECIMATE", &[("ratio", r.into())]); time(&format!("decimate to {r}, with UVs"), &u, "DECIMATE", &[("ratio", r.into())]); } time("un-subdivide", &b, "DECIMATE", &[("decimate_type", "UNSUBDIV".into()), ("iterations", 2i64.into())]); }
        if run("weld") { time("weld", &b, "WELD", &[]); }
        if run("remesh") { time("voxel remesh, 0.02", &b, "REMESH", &[("voxel_size", 0.02f32.into())]); }
        if run("copies") { time("mirror", &u, "MIRROR", &[]); time("array of 5", &u, "ARRAY", &[("count", 5i64.into())]); time("solidify, even", &u, "SOLIDIFY", &[("use_even_offset", true.into())]); time("wireframe", &u, "WIREFRAME", &[]); time("triangulate", &u, "TRIANGULATE", &[]); time("weighted normal", &u, "WEIGHTED_NORMAL", &[]); time("smooth, 10 steps", &u, "SMOOTH", &[("iterations", 10i64.into())]); }
    }
    if run("planar") { for n in [48, 148] { time("planar", &ball(n), "DECIMATE", &[("decimate_type", "DISSOLVE".into())]); } }
    if which == "save" { let b = ball(148); let save = |n: &str, m: &Mesh| { let mut s = String::new(); for p in &m.positions { s += &format!("v {} {} {}\n", p.x, p.y, p.z); } for f in m.iter_faces() { s += "f"; for v in f { s += &format!(" {}", v + 1); } s += "\n"; } std::fs::write(format!("{}/{n}.obj", std::env::args().nth(2).unwrap()), s).unwrap(); };
        save("ball", &b); for r in [0.5f32, 0.1, 0.02] { let c = decimate::Collapse { ratio: r, ..Default::default() }; let o = decimate::collapse(&b, &c).unwrap(); o.validate().unwrap(); let e = o.edge_corners(); println!("{r}: {} triangles wanted {}, edges without two faces {}", o.loop_tris().len(), (b.faces_len() as f32 * 2.0 * r) as usize, e.iter().filter(|x| x.1 != 2).count()); save(&format!("x{r}"), &o); } }
}
