use xen_core::{glam::*, PropBag, Mesh}; use xen_sim::{cloth::*, contact::Surface};
fn main() {
    let n: usize = std::env::args().nth(1).and_then(|x| x.parse().ok()).unwrap_or(316); let own = std::env::args().nth(2).is_some();
    let p = (0..=n).flat_map(|j| (0..=n).map(move |i| Vec3::new(i as f32 / n as f32 * 2.0 - 1.0, j as f32 / n as f32 * 2.0 - 1.0, 0.7))).collect(); let f = (0..n).flat_map(|j| (0..n).map(move |i| { let a = (j * (n + 1) + i) as u32; let w = n as u32 + 1; [a, a + 1, a + w + 1, a + w] })); let m = Mesh::from_polygons("s", p, &[], f).unwrap();
    let s = PropBag::new("types/ClothSettings"); let mut h = PropBag::new("types/ClothCollisionSettings"); h.set("use_self_collision", own).unwrap(); if own { h.set("self_distance_min", 0.004f32).unwrap(); }
    let b = xen_mesh::prim::uv_sphere(64, 32, 0.5).unwrap(); let solid = [Surface::new(triangles(&b), b.positions.clone())]; let t = std::time::Instant::now(); let mut c = Cloth::new(&m, None, Mat4::IDENTITY, &s, &h).unwrap(); println!("{} vertices, made in {:?}", m.verts_len(), t.elapsed());
    for k in 0..4 { let t = std::time::Instant::now(); for _ in 0..10 { c.frame(&m.positions, &s, Vec3::Z * -9.81, &mut |_, _, _| {}, &solid).unwrap(); } println!("frames {}..: {:?} a frame; {:?}", k * 10, t.elapsed() / 10, xen_sim::tree::Bounds::of(&c.fabric.pos)); }
}
