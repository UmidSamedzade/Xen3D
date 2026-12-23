//! The WGSL building blocks against `xen_render`'s functions, number for number.
use super::{prelude, scene::*};
use xen_shade::wgsl::Entry;
use crate::ctx::{Ctx, ctx};
use xen_core::*;
use xen_render::{RenderOptions, bvh::Ray, rng::{Pattern, Rng}, scene::{Found, NONE, Prepared, see}, tree::Pick};
use crate::common::*;

/// Runs `body` (a function `probe(i: u32, r: Rng)` that writes with `put(i, k, value)`) for `n` items and gives `w` numbers for each.
fn run(c: &Ctx, s: &SceneGpu, body: &str, n: u32, w: u32) -> Vec<Vec<f32>> {
    let src = format!("{}\n@group(1) @binding(0) var<storage, read_write> result: array<f32>;\nfn put(i: u32, k: u32, v: f32) {{ result[i * {w}u + k] = v; }}\nfn put3(i: u32, k: u32, v: vec3<f32>) {{ put(i, k, v.x); put(i, k + 1u, v.y); put(i, k + 2u, v.z); }}\n{body}\n@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {{ if (g.x < {n}u) {{ probe(g.x, Rng(g.x, r_hash(9u), 0u)); }} }}\n", prelude(super::Traits { hair: s.hair, ..super::Traits::PLAIN }));
    c.job(|| {
        let m = c.shader_trusted("probe", &src); c.check()?; let bytes = (n * w * 4) as u64; let out = c.empty("result", bytes, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC)?; let back = c.empty("back", bytes, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST)?;
        let l = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }, count: None }] });
        let g = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &l, entries: &[wgpu::BindGroupEntry { binding: 0, resource: out.as_entire_binding() }] });
        let layout = c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&s.layout), Some(&l)], immediate_size: 0 });
        let p = c.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: Some(&layout), module: &m, entry_point: Some("main"), compilation_options: Default::default(), cache: None }); c.check()?;
        let mut e = c.device.create_command_encoder(&Default::default()); { let mut q = e.begin_compute_pass(&Default::default()); q.set_pipeline(&p); q.set_bind_group(0, &s.group, &[]); q.set_bind_group(1, &g, &[]); q.dispatch_workgroups(n.div_ceil(64), 1, 1); } e.copy_buffer_to_buffer(&out, 0, &back, 0, bytes); c.queue.submit([e.finish()]);
        c.read(&back, |b| bytemuck::cast_slice::<u8, f32>(b).chunks(w as usize).map(|c| c.to_vec()).collect())
    }).unwrap()
}
/// Largest difference against the CPU's numbers relative to `scale + |value|`; also counts items beyond `tol`.
fn compare(what: &str, gpu: &[Vec<f32>], cpu: impl Fn(usize) -> Vec<f32>, scale: f32, tol: f32, allowed: usize) {
    let mut bad = 0; let mut worst = 0.0f32;
    for (i, g) in gpu.iter().enumerate() { let c = cpu(i); assert_eq!(c.len(), g.len()); let e = g.iter().zip(&c).map(|(a, b)| if a == b { 0.0 } else { (a - b).abs() / (scale + b.abs()) }).fold(0.0f32, |m, x| if x.is_nan() { f32::INFINITY } else { m.max(x) }); if e > tol { if bad < 4 { println!("{what} {i}: gpu {g:?}\n   cpu {c:?}"); } bad += 1; } else { worst = worst.max(e); } }
    println!("{what}: worst {worst:.2e}, {bad} of {} beyond {tol:.0e}", gpu.len()); assert!(bad <= allowed, "{what}: {bad} of {} differ", gpu.len());
}
/// A bit of everything: smooth, flat, mirrored and stretched objects, every kind of lamp, a glowing mesh, hair.
fn scene() -> EvalScene {
    let mut b = Builder::new(); let grey = b.material("Grey", &[]); let glow = b.material("Glow", &[("Emission Color", PropValue::Floats(vec![1.0, 0.6, 0.3, 1.0])), ("Emission Strength", 5.0.into())]);
    b.add(grid(12.0, 6), Some(grey), Mat4::IDENTITY); b.add(sphere(32, 16, 1.0), Some(grey), Mat4::from_translation(Vec3::new(0.0, 0.0, 1.2)) * Mat4::from_scale(Vec3::new(1.0, 0.6, 1.3))); b.add(cube(Vec3::splat(1.0)), Some(grey), Mat4::from_translation(Vec3::new(2.5, 0.0, 0.8)) * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)) * Mat4::from_rotation_z(0.4));
    b.add(torus(0.8, 0.25, 24, 12), Some(glow), Mat4::from_translation(Vec3::new(-2.6, 0.4, 1.0)) * Mat4::from_rotation_x(0.7)); let h = b.add(sphere(16, 8, 0.6), Some(grey), Mat4::from_translation(Vec3::new(0.5, -2.5, 0.7)));
    let mut points = vec![]; let mut offsets = vec![0]; for i in 0..400u32 { let r = Rng::from_seed(3, i); let d = xen_render::math::uniform_sphere(r.get2(0)); for k in 0..5 { let t = k as f32 / 4.0; points.push(d * (0.6 + 0.5 * t) + Vec3::Z * (-0.15 * t * t)); } offsets.push(points.len() as u32); }
    let n = points.len(); b.strands.push((h, Strands { radii: (0..n).map(|i| 0.012 * (1.0 - (i % 5) as f32 / 5.0)).collect(), points, offsets, root_uv: vec![Vec2::new(0.3, 0.6); 400], material: Some(grey) }));
    b.camera(Vec3::new(2.0, -9.0, 4.0), Vec3::new(0.0, 0.0, 0.8), 45.0); let at = |x: f32, y: f32, z: f32, r: f32| Mat4::from_translation(Vec3::new(x, y, z)) * Mat4::from_rotation_x(r); let s = |x: &str| PropValue::Str(x.into());
    b.light("POINT", at(3.0, -3.0, 4.0, 0.0), &[("energy", 300.0.into()), ("shadow_soft_size", 0.3.into())]); b.light("POINT", at(-3.0, -3.0, 2.0, 0.0), &[("energy", 100.0.into()), ("shadow_soft_size", 0.4.into()), ("use_soft_falloff", false.into())]); b.light("POINT", at(0.0, 3.0, 3.0, 0.0), &[("energy", 50.0.into()), ("shadow_soft_size", 0.0.into())]);
    b.light("SPOT", at(0.0, -4.0, 5.0, 0.6), &[("energy", 400.0.into()), ("shadow_soft_size", 0.2.into())]); b.light("SPOT", at(1.0, -4.0, 5.0, 0.5), &[("energy", 400.0.into()), ("shadow_soft_size", 0.2.into()), ("use_soft_falloff", false.into())]); b.light("SUN", at(0.0, 0.0, 9.0, 0.5), &[("energy", 1.0.into()), ("angle", 0.2.into())]);
    b.light("AREA", at(0.0, 0.0, 6.0, 0.2), &[("energy", 200.0.into()), ("size", 2.0.into())]); b.light("AREA", at(4.0, 2.0, 5.0, 0.2), &[("energy", 200.0.into()), ("size", 2.0.into()), ("size_y", 0.7.into()), ("shape", s("ELLIPSE")), ("spread", 1.4.into())]); b.light("AREA", at(-4.0, 2.0, 5.0, 0.1), &[("energy", 200.0.into()), ("size", 2.0.into()), ("shape", s("DISK")), ("spread", 1.0.into())]); b.light("AREA", at(-4.0, -2.0, 5.0, 0.1), &[("energy", 200.0.into()), ("size", 2.0.into()), ("size_y", 1.0.into()), ("shape", s("RECTANGLE")), ("spread", 2.0.into())]);
    b.build()
}
fn ready(s: &EvalScene, o: &RenderOptions) -> (std::sync::Arc<Ctx>, Prepared, SceneGpu) { let c = ctx().unwrap(); let mut p = Prepared::new(s, o).unwrap(); p.build_trees(); let e = vec![Entry::default(); p.shaders.len()]; let g = c.job(|| upload(&c, &p, o, &e, &[], None)).unwrap(); (c, p, g) }
const N: u32 = 20000;
/// A point about the scene and a direction, for item i: the same on both sides.
const POINT: &str = "fn point(r: Rng) -> vec3<f32> { return r_get3(r, 20u) * vec3<f32>(9.0, 9.0, 4.0) - vec3<f32>(4.5, 4.5, -0.05); }\nfn dir(r: Rng) -> vec3<f32> { return r_sphere(r_get2(r, 21u)); }\n";
fn rng(i: usize) -> Rng { Rng::from_seed(9, i as u32) }
fn point(i: usize) -> Vec3 { rng(i).get3(20) * Vec3::new(9.0, 9.0, 4.0) - Vec3::new(4.5, 4.5, -0.05) }
fn dir(i: usize) -> Vec3 { xen_render::math::uniform_sphere(rng(i).get2(21)) }

#[test]
fn building_blocks_agree_with_the_cpu() {
    if !gpu() || !crate::available().unwrap().ray_query { return; }
    let s = scene(); let o = RenderOptions { width: 320, height: 200, samples: 64, seed: 5, ..Default::default() }; let (c, p, g) = ready(&s, &o); println!("{} lamps, {} glowing triangles, {} hairs", p.lamps.len(), p.glows.len(), g.hair);
    let r = run(&c, &g, "fn probe(i: u32, r: Rng) { let a = r_get3(r, 3u); let b = r_get2(r, 4u); let q = r_branch2(r_scramble(r, 7u), 5u, 2u, 8u); let w = r_pixel_rng(i % 320u, i / 320u, 3u); put3(i, 0u, a); put(i, 3u, b.x); put(i, 4u, b.y); put(i, 5u, r_get1(r, 2u)); put(i, 6u, q.x); put(i, 7u, q.y); put3(i, 8u, r_get3(w, 1u)); }", N, 11);
    let pat = Pattern::new(320, 200, 64, 5); compare("random", &r, |i| { let r = rng(i); let mut k = r; k.scramble(7); let (a, b, q, w) = (r.get3(3), r.get2(4), k.branch2(5, 2, 8), pat.rng(i as u32 % 320, i as u32 / 320, 3).get3(1)); vec![a.x, a.y, a.z, b.x, b.y, r.get1(2), q.x, q.y, w.x, w.y, w.z] }, 0.0, 0.0, 0);
    let r = run(&c, &g, "fn probe(i: u32, r: Rng) { let a = camera_ray(i % 320u, i / 320u, r_get2(r, 0u), r_get2(r, 1u)); put3(i, 0u, a.o); put3(i, 3u, a.d); put(i, 6u, a.tmax); }", N, 7);
    compare("camera", &r, |i| { let r = p.camera.as_ref().unwrap().ray(i as u32 % 320, i as u32 / 320, rng(i).get2(0), rng(i).get2(1), 0.0).unwrap(); [r.o.to_array(), r.d.to_array()].concat().into_iter().chain([r.tmax]).collect() }, 1.0, 1e-5, 0);
    for l in 0..p.lamps.len() {
        let r = run(&c, &g, &format!("{POINT}fn probe(i: u32, r: Rng) {{ var l = lamps[{l}u]; let n = dir(r); let s = lamp_sample(&l, point(r), n, (i & 1u) == 1u, r_get2(r, 2u)); let e = lamp_eval(&l, point(r), s.d, s.t, n, (i & 1u) == 1u); put3(i, 0u, s.d); put(i, 3u, s.t); put(i, 4u, s.pdf); put(i, 5u, s.eval); put(i, 6u, select(e.y, 0.0, s.pdf == 0.0)); let d = dir(r); put(i, 7u, lamp_hit(&l, point(r), d, 0.0, R_INF)); }}"), N, 8);
        let q = &p.lamps[l]; compare(&format!("lamp {l}"), &r, |i| { let (at, n, t) = (point(i), dir(i), i & 1 == 1); let mut v = match q.sample(at, n, t, rng(i).get2(2)) { Some(s) => vec![s.d.x, s.d.y, s.d.z, s.t.min(1e30), s.pdf, s.eval, q.eval_hit(at, s.d, s.t, n, t).1], None => vec![0.0; 7] }; v.push(q.hit(at, n, 0.0, f32::INFINITY).map_or(-1.0, |x| x.min(1e30))); v }, 0.02, 1e-2, 40);
    }
    let r = run(&c, &g, &format!("{POINT}fn probe(i: u32, r: Rng) {{ let n = dir(r); let t = (i & 1u) == 1u; let k = light_pick(point(r), n, t, r_get1(r, 6u)); put(i, 0u, f32(k.what & 0xffffu)); put(i, 1u, k.chance); var b = 0.0; if (k.what != NONE) {{ b = light_chance(point(r), n, t, k.what); }} put(i, 2u, b); }}"), N, 3);
    compare("light tree", &r, |i| match p.lights.pick(point(i), dir(i), i & 1 == 1, rng(i).get1(6)) { Some((w, c)) => { let k = match w { Pick::Local(k) | Pick::Distant(k) => k }; vec![k as f32, c, p.lights.chance(point(i), dir(i), i & 1 == 1, w)] } None => vec![65535.0, 0.0, 0.0] }, 0.0, 2e-3, 40);
    let r = run(&c, &g, &format!("{POINT}fn probe(i: u32, r: Rng) {{ let k = glows[i % arrayLength(&glows)]; var q = insts[k.x]; let t = world_tri(&q, k.y); let s = tri_sample(t, point(r), r_get2(r, 7u)); put3(i, 0u, s.d); put(i, 3u, s.dist); put(i, 4u, s.pdf); put(i, 5u, s.uv.x); put(i, 6u, s.uv.y); }}"), N, 7);
    // Solid angles of small far triangles are differences of nearly equal numbers: where on the triangle the point falls is only as
    // exact as the triangle is wide seen from there, but its density must agree.
    let tri = |i: usize| { let k = p.glows[i % p.glows.len()]; xen_render::path::tri_sample(&p.insts[k.inst as usize].world_tri(k.prim, 0.0), point(i), rng(i).get2(7)) }; let part = |a: usize, b: usize| r.iter().map(|v| v[a..b].to_vec()).collect::<Vec<_>>();
    // The CPU gives up where rounding puts the direction just beside the triangle; the GPU takes the nearest point.
    let lost = (0..N as usize).filter(|&i| tri(i).is_none()).count(); println!("triangle lights: the CPU drops {lost} of {N} samples, the GPU {}", r.iter().filter(|v| v[4] == 0.0).count());
    compare("triangle light, density", &part(4, 5), |i| vec![tri(i).map_or(r[i][4], |s| s.3)], 0.0, 1e-2, 40);
    compare("triangle light, point", &part(0, 4), |i| tri(i).map_or(r[i][..4].to_vec(), |(_, d, t, ..)| vec![d.x, d.y, d.z, t]), 1.0, 2e-2, 40);
    // What rays meet, and the shading point there.
    let v = see::CAMERA; let r = run(&c, &g, &format!("{POINT}fn probe(i: u32, r: Rng) {{ let ray = Ray(point(r), 0.0, dir(r), R_INF); let f = nearest(ray, {v}u, vec2<u32>(NONE)); if (f.inst == NONE) {{ put(i, 0u, -1.0); return; }} let h = hit_of(f, ray.o, ray.d, 0.01); put(i, 0u, f32(f.inst)); put(i, 1u, f32(f.prim)); put(i, 2u, f.t); put3(i, 3u, h.position); put3(i, 6u, h.normal); put3(i, 9u, h.ng); put3(i, 12u, h.dpdu); put(i, 15u, f32(h.flags)); }}"), N, 16);
    let hit = |i: usize| { let r = Ray { o: point(i), d: dir(i), tmin: 0.0, tmax: f32::INFINITY, time: 0.0 }; (r, p.nearest(&r, v, (NONE, NONE))) };
    compare("hits", &r, |i| { let (r, f) = hit(i); let Some(f) = f else { let mut v = vec![0.0; 16]; v[0] = -1.0; return v }; let h = p.hit(&f, r.o, r.d, 0.01); let mut o = vec![f.inst as f32, f.prim as f32, f.t]; for x in [h.position, h.normal, h.ng, h.dpdu] { o.extend(x.to_array()); } o.push(h.flags as f32); o }, 1.0, 3e-3, 60);
    // Leaving a surface again must neither meet it nor lose what is right behind it.
    let r = run(&c, &g, &format!("{POINT}fn probe(i: u32, r: Rng) {{ let ray = Ray(point(r), 0.0, dir(r), R_INF); let f = nearest(ray, {v}u, vec2<u32>(NONE)); if (f.inst == NONE) {{ return; }} var h = hit_of(f, ray.o, ray.d, 0.0); let d = r_cos_hemisphere(h.normal, r_get2(r, 8u)).xyz; let o = leave(&h, h.position, d); let g = nearest(Ray(o, 0.0, d, R_INF), {v}u, vec2<u32>(h.instance, h.prim)); let s = smooth_offset(&h, d); put(i, 0u, select(f32(g.inst), -1.0, g.inst == NONE)); put(i, 1u, select(0.0, 1.0, blocked(Ray(o, 0.0, d, R_INF), 16u, vec2<u32>(h.instance, h.prim), vec2<u32>(NONE)))); put3(i, 2u, s.xyz - h.position); }}"), N, 5);
    compare("second rays", &r, |i| { let (r, f) = hit(i); let Some(f) = f else { return vec![0.0; 5] }; let h = p.hit(&f, r.o, r.d, 0.0); let d = xen_render::math::cos_hemisphere(h.normal, rng(i).get2(8)).0; let q = Ray { o: p.leave(&h, h.position, d), d, tmin: 0.0, tmax: f32::INFINITY, time: 0.0 }; let g = p.nearest(&q, v, (h.instance, h.prim)); let s = p.smooth_offset(&h, d).0 - h.position; vec![g.map_or(-1.0, |g: Found| g.inst as f32), p.blocked(&q, see::SHADOW, (h.instance, h.prim), (NONE, NONE), 255) as u8 as f32, s.x, s.y, s.z] }, 1.0, 1e-3, 120);
}
