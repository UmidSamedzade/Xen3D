//! The render job of tests/speed/jobs.py (a ball of 262,000 triangles on a slab, two area lamps), timed from the start of the process.
//! render_speed <width> <samples> [picture.png]
#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use xen_core::*;
use xen_render::{Pass, RenderOptions};
fn main() {
    let start = std::time::Instant::now(); let a: Vec<String> = std::env::args().skip(1).collect(); let w: u32 = a[0].parse().unwrap(); let samples = a[1].parse().unwrap();
    let mut b = Builder::new(); let col = |r, g, b| PropValue::Floats(vec![r, g, b, 1.0]); let slab = b.material("Slab", &[("Base Color", col(0.3, 0.3, 0.32)), ("Roughness", 0.6.into())]); let ball = b.material("Ball", &[("Base Color", col(0.8, 0.25, 0.08)), ("Roughness", 0.25.into()), ("Metallic", 1.0.into())]);
    b.add(cube(Vec3::new(6.0, 6.0, 0.1)), Some(slab), Mat4::from_translation(Vec3::new(0.0, 0.0, -1.05))); b.add(sphere(512, 256, 1.0), Some(ball), Mat4::IDENTITY);
    for (at, e) in [(Vec3::new(3.0, -3.0, 4.0), 400.0), (Vec3::new(-4.0, -2.0, 2.0), 150.0)] { let z = at.normalize(); let x = Vec3::Z.cross(z).normalize(); b.light("AREA", Mat4::from_cols(x.extend(0.0), z.cross(x).extend(0.0), z.extend(0.0), at.extend(1.0)), &[("energy", e.into()), ("size", 2.0.into())]); }
    let from = Vec3::new(0.0, -6.0, 2.0); let r = 72f32.to_radians(); b.camera(from, from + Vec3::new(0.0, r.sin(), -r.cos()), 60.0);
    let s = b.build(); let made = start.elapsed(); let o = RenderOptions { width: w, height: (w as f32 * 0.72) as u32, samples, adaptive_threshold: None, denoise: std::env::var_os("XEN_NO_DENOISE").is_none(), ..Default::default() };
    for _ in 0..std::env::var("XEN_REPEAT").ok().and_then(|n| n.parse().ok()).unwrap_or(1) { let t = std::time::Instant::now(); let f = xen_gpu::render(&s, &o, &|_| true).unwrap(); let done = t.elapsed();
    println!("scene {made:.0?}; render {done:.2?} (prepare {:.0?}, trace {:.2?}, rest {:.0?}); since start {:.2?}", f.stats.prepare, f.stats.trace, done.saturating_sub(f.stats.prepare + f.stats.trace), start.elapsed());
    if let Some(p) = a.get(2) { let px: Vec<[u8; 4]> = f.passes[&Pass::Combined].iter().map(|c| [0, 1, 2, 3].map(|k| if k == 3 { 255 } else { (xen_shade::color::linear_to_srgb(c[k].clamp(0.0, 1.0)) * 255.0 + 0.5) as u8 })).collect(); save(p, &px, f.width, f.height); } }
}
