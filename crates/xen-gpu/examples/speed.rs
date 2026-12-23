//! Times of bakes and stills, for work on the GPU renderer: `speed [bake|still|small]`. With XEN_GPU_PROFILE=1 the time of every kernel is told.
#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use std::time::Instant;
use xen_core::*;
use xen_render::{Pass, RenderOptions, bake::*};

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default(); let run = |k: &str| which.is_empty() || which == k;
    if run("bake") {
        let mut b = Builder::new(); let mat = b.material("Worn", &[("Metallic", 0.3.into())]); let t = &mut b.doc.materials.get_mut(mat).unwrap().tree; let n = t.add("ShaderNodeTexNoise", None).unwrap(); t.nodes[&n].set_input("Scale", 6.0).unwrap(); let g = t.add("ShaderNodeBump", None).unwrap(); t.nodes[&g].set_input("Strength", 0.4).unwrap(); t.nodes[&g].set_input("Distance", 0.02).unwrap();
        for (a, x, c, y) in [(&n, "Color", "Principled BSDF", "Base Color"), (&n, "Fac", "Principled BSDF", "Roughness"), (&n, "Fac", &*g, "Height"), (&g, "Normal", "Principled BSDF", "Normal")] { t.link_named(a, x, c, y).unwrap(); }
        let pairs: Vec<_> = (0..10).map(|i| { let at = Mat4::from_translation(Vec3::new(i as f32 * 3.0, 0.0, 0.0)); let mut low = sphere(48, 24, 1.0); let uv: Vec<Vec2> = low.uv("UVMap").unwrap().iter().map(|q| (*q * Vec2::new(0.92, 0.96) + 0.02 + Vec2::new((i % 2) as f32, (i / 2) as f32)) / Vec2::new(2.0, 5.0)).collect(); low.set_uv("UVMap", uv).unwrap(); let mut high = sphere(512, 128, 1.0); for p in high.positions.iter_mut() { *p *= 1.0 + 0.03 * (p.x * (9.0 + i as f32)).sin() * (p.y * 11.0).sin() * (p.z * 8.0).sin(); } (b.add(high, Some(mat), at), b.add(low, None, at)) }).collect();
        b.light("SUN", Mat4::from_rotation_x(0.7), &[("energy", 3.0.into()), ("angle", 0.3.into())]); let w = b.doc.new_world("World"); b.doc.scene.world = Some(w); let all = b.build();
        for (kind, samples, size) in [(BakeKind::Normal, 16, 2048), (BakeKind::Ao, 64, 2048), (BakeKind::Roughness, 16, 2048), (BakeKind::Combined, 64, 1024)] {
            let mut t = BakeTarget::new(size, size); let start = Instant::now(); let mut each = vec![];
            for (k, (h, l)) in pairs.iter().enumerate() { let begin = Instant::now(); let s = EvalScene { instances: all.instances.iter().filter(|i| i.object == *h || i.object == *l).cloned().collect(), ..all.clone() }; xen_gpu::bake(&s, *l, &[*h], &mut t, &BakeOptions { kind, selected_to_active: true, cage_extrusion: 0.1, max_ray_distance: 0.3, clear: k == 0, margin: 8, samples, antialias: false, ..Default::default() }).unwrap(); each.push((begin.elapsed().as_secs_f32() * 1000.0).round()); }
            println!("SPEED bake {kind:?} {size} x {samples}: {:.3} s, {each:?} ms", start.elapsed().as_secs_f32()); save(&format!("speed_{kind:?}.png"), &t.pixels.iter().map(|p| p.map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8)).collect::<Vec<_>>(), size, size);
        }
    }
    for (name, w, n) in [("still", 1600, 96), ("small", 400, 16)] { if !run(name) { continue; }
        let mut b = Builder::new(); let v = |r: f64, g: f64, b: f64| PropValue::Floats(vec![r, g, b, 1.0]); let floor = b.material("Floor", &[("Base Color", v(0.3, 0.3, 0.32)), ("Roughness", 0.6.into())]); let ball = b.material("Ball", &[("Base Color", v(0.8, 0.25, 0.08)), ("Roughness", 0.25.into()), ("Metallic", 1.0.into())]);
        b.add(cube(Vec3::new(6.0, 6.0, 0.1)), Some(floor), Mat4::from_translation(Vec3::Z * -1.05)); b.add(sphere(512, 256, 1.0), Some(ball), Mat4::IDENTITY); b.camera(Vec3::new(0.0, -6.0, 2.0), Vec3::new(0.0, 0.0, 0.05), 60.0);
        for (at, e) in [(Vec3::new(3.0, -3.0, 4.0), 400.0), (Vec3::new(-4.0, -2.0, 2.0), 150.0)] { let z = at.normalize(); let x = Vec3::Z.cross(z).normalize(); b.light("AREA", Mat4::from_cols(x.extend(0.0), z.cross(x).extend(0.0), z.extend(0.0), at.extend(1.0)), &[("energy", e.into()), ("size", 2.0.into())]); }
        let w0 = b.doc.new_world("World"); let t = &mut b.doc.worlds.get_mut(w0).unwrap().tree; t.nodes["Background"].set_input("Color", v(0.05, 0.05, 0.05)).unwrap(); b.doc.scene.world = Some(w0); let s = b.build(); let o = RenderOptions { width: w, height: w * 72 / 100, samples: n, adaptive_threshold: None, denoise: true, passes: vec![Pass::Combined], ..Default::default() };
        for _ in 0..3 { let t = Instant::now(); let f = xen_gpu::render(&s, &o, &|_| true).unwrap(); println!("SPEED {name}: {:.3} s, prepared {:.3}, traced {:.3}, denoised {:.3}", t.elapsed().as_secs_f32(), f.stats.prepare.as_secs_f32(), f.stats.trace.as_secs_f32(), f.stats.denoise.as_secs_f32()); }
    }
}
