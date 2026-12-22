//! Random modelling sequences with checks after every step. Usage: xen-fuzz [first seed] [count] [seconds]; exit code 1 if anything failed.
//! Each failure is shortened to the fewest steps that still fail in the same way, and printed as steps that can be typed in by hand.
use std::{collections::BTreeMap, f32::consts::PI, panic::{AssertUnwindSafe, catch_unwind}, time::Instant};
use xen_bool::{BoolOp, BoolOptions, boolean};
use xen_core::*;
use xen_mesh::{ops, prim};
use xen_modify::{bevel, subsurf};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); z ^ (z >> 31) }
    fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
    fn n(&mut self, n: u32) -> u32 { (self.next() % n as u64) as u32 }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T { v[self.n(v.len() as u32) as usize] }
}

#[derive(Clone, Debug)]
enum Solid { Cube(f32), Cylinder(u32, f32, f32), Sphere(u32, u32, f32), Ico(u32, f32), Cone(u32, f32, f32, f32), Torus(u32, u32, f32, f32) }
#[derive(Clone, Debug)]
enum Step { Bool(BoolOp, Solid, Mat4), Bevel { width: f32, segments: u32, angle: f32, clamp: bool }, Subsurf { levels: u32, simple: bool }, Weld(f32), Triangulate, Limit(f32), Smart, Recalc, Degenerate(f32), Transform(Mat4) }
#[derive(Clone, Debug)]
struct Plan { seed: u64, start: Solid, steps: Vec<Step>, unit: f32 }

fn solid(r: &mut Rng, u: f32) -> Solid {
    let s = if r.n(2) == 0 { r.pick(&[0.5, 1.0, 1.5, 2.0]) } else { r.range(0.3, 2.0) } * u;
    match r.n(7) { 0 | 1 => Solid::Cube(s), 2 | 3 => Solid::Cylinder(r.pick(&[3, 6, 8, 16, 32, 64]), s * 0.4, s * r.pick(&[0.5, 1.0, 3.0])), 4 => Solid::Sphere(r.pick(&[8, 16, 32]), r.pick(&[6, 8, 16]), s * 0.6), 5 => if r.n(2) == 0 { Solid::Ico(r.n(3) + 1, s * 0.6) } else { Solid::Cone(r.pick(&[5, 12, 24]), s * 0.5, s * r.pick(&[0.0, 0.2]), s) }, _ => Solid::Torus(r.pick(&[12, 24]), r.pick(&[6, 12]), s * 0.6, s * 0.2) }
}
fn place(r: &mut Rng, u: f32) -> Mat4 {
    // Half the time on a grid, so that faces, edges and corners fall together as they do in real parts.
    if r.n(2) == 0 { Mat4::from_translation(Vec3::new(r.pick(&[-1.0, -0.5, 0.0, 0.25, 0.5, 1.0]), r.pick(&[-0.5, 0.0, 0.5]), r.pick(&[-0.5, 0.0, 0.25, 0.5])) * u) * Mat4::from_rotation_x(r.pick(&[0.0, 0.0, PI / 2.0, PI / 4.0])) }
    else { Mat4::from_scale_rotation_translation(Vec3::new(r.range(0.6, 1.4), r.range(0.6, 1.4), r.range(0.6, 1.4)), Quat::from_euler(EulerRot::XYZ, r.range(0.0, 6.0), r.range(0.0, 6.0), r.range(0.0, 6.0)), Vec3::new(r.range(-0.8, 0.8), r.range(-0.8, 0.8), r.range(-0.8, 0.8)) * u) }
}
fn plan(seed: u64) -> Plan {
    let mut r = Rng(seed.wrapping_mul(0x1234_5678_9ABC_DEF1)); let u = r.pick(&[1.0, 1.0, 1.0, 0.01, 0.001, 100.0]); let start = solid(&mut r, u); let n = 2 + r.n(6); let mut subdivided = 0;
    let steps = (0..n).map(|_| match r.n(16) {
        0..=5 => Step::Bool(r.pick(&[BoolOp::Difference, BoolOp::Difference, BoolOp::Union, BoolOp::Intersect]), solid(&mut r, u), place(&mut r, u)),
        6..=8 => Step::Bevel { width: r.pick(&[0.005, 0.02, 0.05, 0.2]) * u, segments: r.pick(&[1, 2, 3, 5]), angle: r.pick(&[20.0, 30.0, 45.0, 60.0]), clamp: r.n(4) > 0 },
        9 if subdivided < 2 => { subdivided += 1; Step::Subsurf { levels: 1 + r.n(2), simple: r.n(3) == 0 } }
        10 => Step::Weld(r.pick(&[1e-6, 1e-5, 1e-4]) * u), 11 => Step::Triangulate, 12 => Step::Limit(r.pick(&[0.01, 0.05, 0.1])), 13 => Step::Smart, 14 => if r.n(2) == 0 { Step::Recalc } else { Step::Degenerate(1e-5 * u) },
        _ => Step::Transform(Mat4::from_rotation_z(r.range(0.0, 6.0)) * Mat4::from_translation(Vec3::new(r.range(-3.0, 3.0), 0.0, 1.0) * u)),
    }).collect();
    Plan { seed, start, steps, unit: u }
}
fn make(s: &Solid) -> Result<Mesh> { let cap = prim::Cap::Ngon; match *s { Solid::Cube(a) => prim::cube(a), Solid::Cylinder(n, r, d) => prim::cylinder(n, r, d, cap), Solid::Sphere(a, b, r) => prim::uv_sphere(a, b, r), Solid::Ico(n, r) => prim::ico_sphere(n, r), Solid::Cone(n, a, b, d) => prim::cone(n, a, b, d, cap), Solid::Torus(a, b, r, q) => prim::torus(a, b, r, q) } }

fn uses(m: &Mesh) -> (usize, usize) { let e = m.edge_corners(); (e.iter().filter(|x| x.1 == 1).count(), e.iter().filter(|x| x.1 > 2).count()) }
fn wound_wrong(m: &Mesh) -> usize { m.edge_corners().iter().filter(|(c, n)| *n == 2 && m.corner_vert[c[0] as usize] == m.corner_vert[c[1] as usize]).count() }
fn same(a: &Mesh, b: &Mesh) -> bool { a.positions == b.positions && a.edges == b.edges && a.face_offsets == b.face_offsets && a.corner_vert == b.corner_vert && a.attributes.len() == b.attributes.len() && a.attributes.iter().all(|(n, x)| b.attributes.get(n).is_some_and(|y| format!("{:?}", x.data) == format!("{:?}", y.data))) }

fn apply(m: &Mesh, s: &Step) -> Result<Mesh> {
    let mut o = m.clone();
    match s {
        Step::Bool(op, t, at) => { let t = make(t)?; return boolean(m, &[(&t, *at)], *op, &BoolOptions::default()); }
        Step::Bevel { width, segments, angle, clamp } => return bevel::bevel(m, &bevel::BevelParams { width: *width, segments: *segments, limit: bevel::Limit::Angle(angle.to_radians()), clamp: *clamp, ..Default::default() }),
        Step::Subsurf { levels, simple } => return subsurf::subsurf(m, &subsurf::SubsurfParams { levels: *levels, simple: *simple, limit: true, quality: 3, creases: true, keep_corners: false, uv: subsurf::UvSmooth::PreserveBoundaries, custom_normals: false }),
        Step::Weld(d) => { ops::remove_doubles(&mut o, None, *d)?; } Step::Triangulate => ops::triangulate(&mut o, None, ops::QuadMethod::Beauty, ops::NgonMethod::Beauty)?, Step::Limit(a) => ops::dissolve_limit(&mut o, *a, ops::Delimit::default(), None, None)?,
        Step::Smart => { xen_uv::smart_project(&mut o, None, &Default::default())?; } Step::Recalc => ops::recalc_face_normals(&mut o, None)?, Step::Degenerate(d) => ops::dissolve_degenerate(&mut o, None, *d)?, Step::Transform(t) => o.transform(t),
    }
    Ok(o)
}

/// What is wrong with step `s` taking `a` to `b`, as (kind, details).
fn judge(a: &Mesh, b: &Mesh, s: &Step, unit: f32) -> Option<(&'static str, String)> {
    if let Err(e) = b.validate() { return Some(("invalid mesh", e.to_string())); }
    for (n, x) in &b.attributes { let bad = match &x.data { AttrData::Float(v) => v.iter().any(|x| !x.is_finite()), AttrData::Float2(v) => v.iter().any(|x| !x.is_finite()), AttrData::Float3(v) => v.iter().any(|x| !x.is_finite()), _ => false }; if bad { return Some(("NaN in an attribute", n.clone())); } }
    let ((ao, an), (bo, bn)) = (uses(a), uses(b)); if ao > 0 { return None; }
    if bo > 0 { return Some(("opened", format!("{bo} open edges"))); }
    if an == 0 && bn > 0 && !matches!(s, Step::Bool(..) | Step::Weld(_) | Step::Degenerate(_) | Step::Limit(_)) { return Some(("non-manifold", format!("{bn} edges with over two faces"))); }
    if an == 0 && bn == 0 && wound_wrong(a) == 0 && wound_wrong(b) > 0 { return Some(("winding", format!("{} edges with faces wound alike", wound_wrong(b)))); }
    if b.faces_len() == 0 { return if matches!(s, Step::Bool(..)) { None } else { Some(("vanished", String::new())) }; }
    let (va, vb, area) = (a.volume(), b.volume(), a.area().max(b.area())); let slack = area * unit as f64; let near = |x: f64, y: f64, t: f64| (x - y).abs() <= t * slack.max(x.abs());
    match s {
        Step::Bool(op, t, at) => {
            let Ok(mut t) = make(t) else { return None };
            // Bent polygons have no one volume: the sums hold for triangles.
            let mut a = a.clone(); for m in [&mut a, &mut t] { if ops::triangulate(m, None, ops::QuadMethod::Fixed, ops::NgonMethod::EarClip).is_err() { return None; } } let a = &a; let va = a.volume(); let run = |o| boolean(a, &[(&t, *at)], o, &BoolOptions::default()).map(|m| m.volume()).unwrap_or(f64::NAN); let _ = op; let (i, d, un) = (run(BoolOp::Intersect), run(BoolOp::Difference), run(BoolOp::Union)); t.transform(at); let vt = t.volume().abs();
            if !(near(i + d, va, 1e-5) && near(un, va + vt - i, 1e-5)) { return Some(("boolean volumes", format!("A {va:.6e} B {vt:.6e} A&B {i:.6e} A-B {d:.6e} A|B {un:.6e}"))); }
        }
        // Bent quads change volume with their diagonal; recalculating normals turns inner cavities outward, in Blender too.
        Step::Triangulate if !near(va.abs(), vb.abs(), 0.03) => return Some(("volume", format!("{va:.6e} -> {vb:.6e}"))),
        Step::Transform(_) | Step::Smart | Step::Weld(_) if !near(va, vb, 1e-3) => return Some(("volume", format!("{va:.6e} -> {vb:.6e}"))),
        Step::Bevel { width, clamp: true, .. } => { let w = *width as f64; if (va - vb).abs() > area * w * 1.5 { return Some(("bevel volume", format!("{va:.6e} -> {vb:.6e}; area {area:.4e} x width {w} is the most"))); } if let (Some(x), Some(y)) = (a.bounds(), b.bounds()) { /* Mitres at shallow corners stick out, in Blender too (seed 102190: 1.05 of width 2, here 1.10). */ let e = width + 1e-5 * (x.1 - x.0).max_element(); if (x.0 - y.0).max_element() > e || (y.1 - x.1).max_element() > e { return Some(("bevel grew", format!("{x:?} -> {y:?}"))); } } }
        Step::Subsurf { .. } => if let (Some(x), Some(y)) = (a.bounds(), b.bounds()) { let e = 1e-4 * (x.1 - x.0).max_element(); if (x.0 - y.0).max_element() > e || (y.1 - x.1).max_element() > e { return Some(("subsurf grew", format!("{x:?} -> {y:?}"))); } },
        _ => {}
    }
    None
}

fn name(s: &Step) -> String { format!("{s:?}").split(['(', ' ', '{']).next().unwrap_or("").to_string() }
struct Fault { kind: String, at: usize, text: String }
fn single() -> &'static rayon::ThreadPool { static P: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new(); P.get_or_init(|| rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("thread pool")) }
fn run(p: &Plan, slow: &mut Vec<(f64, String)>) -> Option<Fault> {
    let guard = |f: &mut dyn FnMut() -> Result<Mesh>| catch_unwind(AssertUnwindSafe(f)).map_err(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default());
    let mut m = match guard(&mut || make(&p.start)) { Ok(Ok(m)) => m, Ok(Err(e)) => return Some(Fault { kind: "error".into(), at: 0, text: e.to_string() }), Err(t) => return Some(Fault { kind: "panic".into(), at: 0, text: t }) };
    if uses(&m) != (0, 0) || m.volume() <= 0.0 { return Some(Fault { kind: "primitive".into(), at: 0, text: format!("{:?} volume {}", uses(&m), m.volume()) }); }
    // Once Recalc has turned a cavity outward, as Blender's does, the solid overlaps itself and volumes no longer add up.
    let mut nested = false;
    for (i, s) in p.steps.iter().enumerate() {
        if m.faces_len() == 0 || m.corners_len() > 400_000 { return None; }
        let t = Instant::now(); let r = guard(&mut || apply(&m, s)); let dt = t.elapsed().as_secs_f64(); if dt > 1.0 { slow.push((dt, format!("seed {} step {i} {s:?} on {} faces", p.seed, m.faces_len()))); }
        let fault = |kind: &str, text: String| Some(Fault { kind: kind.into(), at: i + 1, text });
        let n = match r { Err(t) => return fault("panic", t), Ok(Err(e)) => { let l = xen_mesh::check::lint(&m); return fault(&format!("error on {} input [{}]", if l.self_intersections > 0 { "self-crossing" } else { "clean" }, name(s)), format!("{e}; input: {} crossings, {} open, {} over-used edges, {} zero faces", l.self_intersections, l.open_edges, l.non_manifold_edges, l.zero_area_faces)) } Ok(Ok(n)) => n };
        if let Ok(Ok(k)) = guard(&mut || single().install(|| apply(&m, s))) { if !same(&n, &k) { return fault("not deterministic", "one thread gives another result".into()); } }
        match catch_unwind(AssertUnwindSafe(|| judge(&m, &n, s, p.unit))) { Err(_) => return fault("panic", "while checking".into()), Ok(Some((k, t))) => { let l = xen_mesh::check::lint(&m); let bent = nested || l.self_intersections > 0 || l.non_manifold_edges > 0; return fault(&format!("{k} on {} input [{}]", if bent { "self-crossing" } else { "clean" }, name(s)), t) }, Ok(None) => {} }
        nested |= matches!(s, Step::Recalc) && (n.volume() - m.volume()).abs() > 1e-6 * m.volume().abs(); m = n;
    }
    None
}

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|x| x.parse().ok()).collect(); let (first, count, secs) = (a.first().copied().unwrap_or(1), a.get(1).copied().unwrap_or(1000), a.get(2).copied().unwrap_or(50)); std::panic::set_hook(Box::new(|_| {}));
    let start = Instant::now(); let (mut done, mut steps, mut faults) = (0, 0, BTreeMap::<String, (usize, Plan, Fault)>::new()); let mut slow = vec![];
    for seed in first..first + count {
        if start.elapsed().as_secs() >= secs { break; }
        let p = plan(seed); done += 1; steps += p.steps.len(); let Some(mut f) = run(&p, &mut slow) else { continue };
        let mut q = p.clone(); q.steps.truncate(f.at); let mut i = 0;
        while i + 1 < q.steps.len().max(1) { let mut t = q.clone(); t.steps.remove(i); match run(&t, &mut vec![]) { Some(g) if g.kind == f.kind => { q = t; f = g; } _ => i += 1 } }
        let e = faults.entry(f.kind.clone()); let n = match e { std::collections::btree_map::Entry::Occupied(mut o) => { o.get_mut().0 += 1; if q.steps.len() < o.get().1.steps.len() { o.get_mut().1 = q; o.get_mut().2 = f; } continue } std::collections::btree_map::Entry::Vacant(v) => v }; n.insert((1, q, f));
    }
    println!("{done} sequences, {steps} steps planned, {:.0} s; {} kinds of failure", start.elapsed().as_secs_f64(), faults.len());
    for (k, (n, p, f)) in &faults { println!("\n{k}: {n} times; shortest is seed {} unit {}\n  {}\n  start {:?}", p.seed, p.unit, f.text, p.start); for s in &p.steps { println!("  then  {s:?}"); } }
    slow.sort_by(|a, b| b.0.total_cmp(&a.0)); for (t, s) in slow.iter().take(5) { println!("slow: {t:.2} s  {s}"); }
    // Input that crosses itself has no one right answer: such results are shown, but only a panic, NaN or invalid mesh is a failure there.
    std::process::exit(faults.keys().any(|k| !k.contains("self-crossing") || k.contains("invalid") || k.contains("NaN")) as i32);
}
