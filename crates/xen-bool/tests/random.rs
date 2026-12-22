//! Properties that must hold for any operands, over thousands of pairs with every kind of alignment.
mod common;
use common::*;
use rayon::prelude::*;
use xen_bool::{BoolOp::*, *};
use xen_core::*;

/// Shapes on a coarse lattice, so that faces, edges and vertices coincide all the time; sometimes turned by quarter turns or freely.
fn shape(r: &mut Rng, free: bool) -> Mesh {
    let g = |r: &mut Rng| r.n(9) as f32 * 0.25 - 1.0; let c = [g(r), g(r), g(r)];
    let mut m = match r.n(6) {
        0 | 1 => { let s = [r.n(6) as f32 * 0.25 + 0.25, r.n(6) as f32 * 0.25 + 0.25, r.n(6) as f32 * 0.25 + 0.25]; cuboid(c, std::array::from_fn(|i| c[i] + s[i])) }
        2 => { let n = [3, 4, 6, 8, 12][r.n(5) as usize]; moved(&cylinder(r.n(4) as f32 * 0.25 + 0.25, 0.0, r.n(5) as f32 * 0.25 + 0.25, n), Mat4::from_translation(c.into())) }
        3 => { let k = [4, 6, 8][r.n(3) as usize]; sphere(c, r.n(4) as f32 * 0.25 + 0.25, k, k / 2) }
        4 => moved(&prism(&[[0., 0.], [1., 0.], [1., 0.25], [0.25, 0.25], [0.25, 1.], [0., 1.]], 0.0, r.n(4) as f32 * 0.25 + 0.25), Mat4::from_translation(c.into())),
        _ => moved(&prism(&[[0., 0.], [0.5, 0.], [1., 0.], [1., 1.], [0.75, 0.5], [0.5, 1.], [0.25, 0.5], [0., 1.]], 0.0, 0.75), Mat4::from_translation(c.into())),
    };
    if free { m.transform(&Mat4::from_rotation_translation(r.rot(), Vec3::new(r.r(-0.3, 0.3), r.r(-0.3, 0.3), r.r(-0.3, 0.3)))); }
    else { let a = std::f32::consts::FRAC_PI_4 * [0.0, 0.0, 2.0, 1.0][r.n(4) as usize]; m.transform(&[Mat4::from_rotation_x(a), Mat4::from_rotation_y(a), Mat4::from_rotation_z(a)][r.n(3) as usize]); }
    m
}
fn identity(seed: u64, n: usize, free: impl Fn(u64) -> (bool, bool)) -> (usize, usize) { identity_from(seed, 0, n as u64, free) }
fn identity_from(seed: u64, from: u64, n: u64, free: impl Fn(u64) -> (bool, bool)) -> (usize, usize) {
    let mut r = Rng(seed); let mut left = (0, 0);
    for k in 0..n {
        let (fa, fb) = free(k); let (a, b) = (shape(&mut r, fa), shape(&mut r, fb)); if k < from { continue; } let what = |s: &str| format!("pair {k} of seed {seed}: {s}");
        let res = std::panic::catch_unwind(|| { let o = BoolOptions::default(); [run_opt(&a, &[&b], Union, &o), run_opt(&a, &[&b], Intersect, &o), run_opt(&a, &[&b], Difference, &o), run_opt(&b, &[&a], Union, &o), run_opt(&b, &[&a], Difference, &o)] }); let Ok([u, i, d, u2, e]) = res else { panic!("{}", what("failed")) };
        let (va, vb) = (a.volume(), b.volume()); let t = 2e-5;
        close(u.0.volume() + i.0.volume(), va + vb, t, &what("union + intersection")); close(d.0.volume() + i.0.volume(), va, t, &what("difference + intersection")); close(e.0.volume() + i.0.volume(), vb, t, &what("the other difference"));
        close(u.0.volume(), u2.0.volume(), t, &what("union either way")); close(u.0.area(), u2.0.area(), 1e-4, &what("its area")); assert!(i.0.volume() > -t && u.0.volume() > va.max(vb) - t, "{}", what("order"));
        // The surface of A splits into its part of the union and of the intersection, up to where the two run flush.
        for x in [&u, &i, &d, &u2, &e] { left.0 += x.1.slivers; left.1 += x.1.backward_tris; }
    }
    left
}
/// XEN_SOAK=n repeats these with n other seeds.
fn seeds(base: u64) -> Vec<u64> { (0..std::env::var("XEN_SOAK").ok().and_then(|n| n.parse().ok()).unwrap_or(1u64)).map(move |k| base + 100 * k).collect() }
#[test] fn lattice_pairs() { seeds(11).into_par_iter().for_each(|s| assert_eq!(identity(s, 3000, |_| (false, false)), (0, 0), "seed {s}")); }
#[test] fn free_pairs() { seeds(12).into_par_iter().for_each(|s| assert_eq!(identity(s, 1500, |_| (true, true)), (0, 0), "seed {s}")); }
#[test] fn mixed_pairs() { seeds(13).into_par_iter().for_each(|s| assert_eq!(identity(s, 1500, |k| (k % 2 == 0, k % 2 == 1)), (0, 0), "seed {s}")); }
/// Pairs that were wrong once: a cutter's wall a rounding error inside a rim, vertices of both a rounding error apart, an edge lying in a nearly parallel plane,
/// an edge whose ends round to one place.
#[test] fn pairs_that_once_failed() { for (s, k) in [(11, 447), (111, 2300), (211, 1750), (1511, 934), (2711, 590)] { assert_eq!(identity_from(s, k, k + 1, |_| (false, false)), (0, 0), "seed {s}"); } }
#[test]
fn nearly_flush_pairs() {
    // Offsets around one float step and around the tolerance: no slivers, no open edges.
    let mut r = Rng(5);
    for k in 0..1500 {
        let a = cuboid([0.0; 3], [2.0, 1.0, 1.0]); let e = [1e-7f32, 5e-7, 2e-6, 5e-6, 2e-5, 1e-4][k % 6]; let mut j = || r.r(-e, e); let q = Quat::from_xyzw(j(), j(), j(), 1.0).normalize();
        let b = moved(&cuboid([0.5, 0.0, 0.5], [1.5, 1.0, 1.0]), Mat4::from_rotation_translation(q, Vec3::new(j(), j(), j()))); let o = BoolOptions::default();
        for op in [Union, Difference, Intersect] { let (m, x) = run_opt(&a, &[&b], op, &o); close(m.volume(), match op { Union => 2.0, Difference => 1.5, Intersect => 0.5 }, 20.0 * e as f64 + 1e-5, "volume"); assert_eq!((x.slivers, x.backward_tris), (0, 0), "case {k} {op:?}"); }
    }
}
#[test]
fn many_random_cutters_match_one_at_a_time() {
    let mut r = Rng(99); let body = cuboid([-1.5; 3], [1.5; 3]);
    for k in 0..40 {
        let l: Vec<Mesh> = (0..12).map(|_| shape(&mut r, k % 2 == 0)).collect(); let o = BoolOptions::default(); let (all, x) = run_opt(&body, &l.iter().collect::<Vec<_>>(), Difference, &o); let mut one = body.clone(); for c in &l { one = run(&one, c, Difference); }
        close(all.volume(), one.volume(), 1e-4, &format!("set {k}")); assert_eq!((x.slivers, x.backward_tris), (0, 0));
        let (u, _) = run_opt(&l[0], &l[1..].iter().collect::<Vec<_>>(), Union, &o); let (i, _) = run_opt(&body, &[&u], Intersect, &o); close(all.volume() + i.volume(), 27.0, 1e-4, &format!("set {k}, complement"));
        let (s, _) = run_opt(&joined(&l), &[], Union, &BoolOptions { self_intersect: true, ..Default::default() }); close(s.volume(), u.volume(), 1e-4, &format!("set {k}, self"));
    }
}
#[test]
fn the_same_input_gives_the_same_bytes() {
    let (a, b) = (sphere([0.0; 3], 1.0, 200, 100), sphere([0.3, 0.2, 0.1], 0.9, 180, 90)); let f = || run(&a, &b, Difference); let x = f();
    for n in [1, 2, 5] { let p = std::thread::scope(|s| s.spawn(|| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(f)).join().unwrap()); assert_eq!(p, x); }
}
