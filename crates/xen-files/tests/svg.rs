//! shapes.svg against what Blender 5.2.1 makes of it (millimetres). Blender takes a millimetre for 3.543 pixels, hence the tolerance.
use xen_core::{glam::*, *};

#[test]
fn shapes_are_blenders() {
    let mut d = Document::new(); let (made, notes) = xen_files::svg::import(&mut d, format!("{}/tests/data/shapes.svg", env!("CARGO_MANIFEST_DIR"))).unwrap(); assert!(notes.is_empty(), "{notes:?}"); assert_eq!(made.len(), 12);
    let of = |n: &str| d.curves.iter().find(|c| c.1.name == n).unwrap_or_else(|| panic!("no {n}")).1; let check = |n: &str, spline: usize, want: &[[f32; 2]], ring: bool| { let s = &of(n).splines[spline]; assert_eq!((s.points.len(), s.cyclic), (want.len(), ring), "{n}"); for (p, w) in s.points.iter().zip(want) { assert!((p.co * 1000.0).abs_diff_eq(vec3(w[0], w[1], 0.0), 0.02), "{n} {} {w:?}", p.co * 1000.0); } };
    check("c1", 0, &[[5.0, 19.996], [10.0, 24.995], [15.0, 19.996], [10.0, 14.997]], true); check("p1", 0, &[[50.001, 24.995], [58.661, 19.996], [53.661, 11.338], [49.331, 13.837], [51.831, 18.166]], true); check("p1", 1, &[[50.733, 22.264], [53.331, 20.764], [52.831, 19.898]], true);
    check("p2", 0, &[[5.0, 4.999], [20.0, 4.999], [35.001, 4.999], [45.001, 4.999], [55.001, 4.999]], true); check("Curve.002", 0, &[[50.001, 44.991], [55.001, 39.992], [60.001, 44.991]], false); check("d", 0, &[[75.502, 24.495], [77.502, 24.495], [77.502, 22.496], [75.502, 22.496]], true); check("r2", 0, &[[27.501, 44.991], [37.501, 44.991], [40.001, 42.492], [40.001, 37.493], [37.501, 34.993], [27.501, 34.993], [25.0, 37.493], [25.0, 42.492]], true);
    let color = |n: &str| d.materials.get(of(n).materials[0].unwrap()).unwrap().props.floats::<4>("diffuse_color"); assert_eq!(color("c1"), [0.0, 0.0, 1.0, 1.0]); assert_eq!(color("r2"), [0.0, 1.0, 0.0, 1.0]); assert!(of("Curve").materials.is_empty());
    // An arc starts along its ellipse: worked out by hand for a turned one that has to grow.
    let a = &of("p3").splines[0].points[0]; let t = (a.handle_right - a.co).normalize(); assert!(t.abs_diff_eq(vec3(-0.5963, 0.8027, 0.0), 1e-3), "{t}");
}
#[test]
fn mistakes_are_errors() { let f = std::env::temp_dir().join(format!("xen_{}.svg", std::process::id())); for (t, ok) in [("<svg><path d='M0 0 L1e999 0 5 5'/></svg>", false), ("<svg><g id='a'><use href='#a'/></g></svg>", false), ("<svg><g>", false), ("<html/>", false), ("<svg><path d='M0 0 L1 1 x'/></svg>", true)] { std::fs::write(&f, t).unwrap(); assert_eq!(xen_files::svg::import(&mut Document::new(), &f).is_ok(), ok, "{t}"); } std::fs::remove_file(f).unwrap(); }
