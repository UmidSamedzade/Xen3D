use xen_core::glam::Vec3;
use xen_sim::{gas, liquid};
const G: Vec3 = Vec3::new(0.0, 0.0, -9.81);
fn water() -> liquid::Rules { liquid::Rules { gravity: G, flip: 0.97, apic: false, per_edge: 2, scatter: 0.0, viscosity: 0.0, tension: 0.0, closed: [true; 6], cfl: 2.0, least: 1, most: 8, most_particles: 1_000_000, spray: None } }
/// Water in the cells where `f` holds.
fn tap(n: usize, f: impl Fn(Vec3) -> bool) -> liquid::Tap { let mut v = vec![]; for z in 0..n { for y in 0..n { for x in 0..n { v.push(if f(Vec3::new(x as f32, y as f32, z as f32) + 0.5) { -2.0 } else { 2.0 }); } } } liquid::Tap { inside: std::sync::Arc::new(v), velocity: None, once: true, drain: false } }
#[test]
fn water_falls_at_g_and_none_is_lost() {
    let n = 24; let dx = 0.1; let mut w = liquid::Liquid::new([n; 3], dx); w.pour_all(&water(), &[tap(n, |p| (p - Vec3::new(12.0, 12.0, 18.0)).abs().max_element() < 3.0)], None); let count = w.pos.len(); assert!(count > 1000);
    let mean = |w: &liquid::Liquid| w.pos.iter().map(|p| p.z as f64).sum::<f64>() / count as f64 * dx as f64; let z0 = mean(&w); let frames = 10; for _ in 0..frames { w.step(1.0 / 24.0, &water(), &[], None, None); } let t = frames as f64 / 24.0; let fell = z0 - mean(&w); let want = 0.5 * 9.81 * t * t; assert!((fell - want).abs() < want * 0.15, "fell {fell}, not {want}"); assert_eq!(w.pos.len(), count);
    for _ in 0..200 { w.step(1.0 / 24.0, &water(), &[], None, None); } assert_eq!(w.pos.len(), count); let top = w.pos.iter().map(|p| p.z).fold(0.0, f32::max); let calm = w.vel.iter().map(|v| v.length()).sum::<f32>() / count as f32 * dx; assert!(top < 6.0 && calm < 0.3, "top {top}, speed {calm}");
}
#[test]
fn threads_do_not_change_water() {
    let run = |k: usize| rayon::ThreadPoolBuilder::new().num_threads(k).build().unwrap().install(|| { let mut w = liquid::Liquid::new([20; 3], 0.1); w.pour_all(&water(), &[tap(20, |p| p.x < 9.0 && p.z < 12.0)], None); for _ in 0..12 { w.step(1.0 / 24.0, &water(), &[], None, None); } w.pos }); assert_eq!(run(1), run(7));
}
fn puff(threads: usize, rise: f32) -> (f32, f32, f32, Vec<f32>) {
    let r = gas::Rules { rise, warmth: 0.0, gravity: G, vorticity: 0.0, dissolve: None, burn: 0.0, smoke: 0.0, flame_vorticity: 0.0, ignition: 0.0, hottest: 0.0, smoke_color: Vec3::ONE, closed: [true; 6], cfl: 4.0, least: 1, most: 4, adaptive: false, margin: 4, threshold: 0.002, fine: 1, detail: 0.0, detail_scale: 1.0, detail_speed: 0.0, guide: None };
    let n = 24; let mut mask = vec![]; for z in 0..n { for y in 0..n { for x in 0..n { let out = (Vec3::new(x as f32, y as f32, z as f32) + 0.5 - Vec3::new(12.0, 12.0, 6.0)).length() - 3.0; let d = out.abs(); mask.push(if d <= 1.156 { 1.0 - d / 2.598 } else { 0.0 }); } } } let src = gas::Source { mask, density: 1.0, heat: 0.0, fuel: 0.0, color: Vec3::ONE, add: false, drain: false, velocity: None, once: true };
    rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| { let mut g = gas::Gas::new([n; 3], 0.1); let at = |g: &mut gas::Gas, s: &[gas::Source]| { g.step(1.0 / 24.0, &r, s, None, None); let (d, _, v) = g.field("density").unwrap(); let sum: f32 = v.iter().sum(); let z = v.iter().enumerate().map(|(i, x)| x * (i / (d[0] * d[1])) as f32).sum::<f32>() / sum; (sum, z, v) }; let a = at(&mut g, std::slice::from_ref(&src)); let mut b = a.clone(); for _ in 0..30 { b = at(&mut g, &[]); } (b.0 / a.0, a.1, b.1, b.2) })
}
#[test]
fn smoke_rises_keeps_its_mass_and_ignores_threads() {
    let a = puff(1, 0.4425); // The same shell of smoke, 0.6 m wide in a box of 2.4 m, in Blender loses 9.7 % in as many frames; the solver by itself loses 10.2 %.
    assert!((a.0 - 1.0).abs() < 0.12, "{} of the smoke is left", a.0); assert!(a.2 > a.1 + 2.0, "from {} to {}", a.1, a.2); assert_eq!(a.3, puff(6, 0.4425).3); }
