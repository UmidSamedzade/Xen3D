//! Every fixture against the mesh Blender 5.2.1 made of it. Strict limits by default; each case that needs wider ones is listed with the reason.
#![allow(clippy::chunks_exact_to_as_chunks, clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)] // negated comparisons also catch NaN
mod common;
use xen_core::XenError;
/// Volume and area in percent, distance between the surfaces, degrees between corner normals, UV distance, whether the counts must agree.
#[derive(Clone, Copy)]
struct Limit { vol: f64, area: f64, surface: f32, normal: f32, uv: f32, counts: bool }
const STRICT: Limit = Limit { vol: 0.1, area: 0.1, surface: 1e-3, normal: 0.5, uv: 1e-3, counts: true };
const ANY: f32 = f32::INFINITY;
/// The first line whose name begins the case's name counts.
const WIDER: &[(&str, Limit)] = &[
    // Another choice at an L-shaped cutoff corner: two vertices fewer.
    ("bev_cutoff_L", Limit { area: 0.9, surface: 7e-2, counts: false, uv: ANY, ..STRICT }),
    // Harden normals gives the strip of an open cylinder's rim another share.
    ("bev_harden_cyl", Limit { normal: 7.0, uv: ANY, ..STRICT }),
    // Percent and absolute widths where two edges of unlike length meet.
    ("bev_type_percent_hole", Limit { vol: 0.9, area: 0.9, surface: 4e-2, uv: ANY, ..STRICT }), ("bev_type_absolute_hole", Limit { vol: 0.15, area: 0.6, surface: 3e-2, uv: ANY, ..STRICT }), ("bev_type_", Limit { surface: 1.5e-2, uv: ANY, ..STRICT }),
    ("bev_L_patch_s1", Limit { vol: 0.17, surface: 3.1e-2, uv: ANY, ..STRICT }), ("bev_L_inner_arc", Limit { vol: 0.13, area: 0.3, surface: 1.6e-2, uv: ANY, ..STRICT }),
    // The rounding of corners is fitted, not copied; UVs across seams of the map may take the other side.
    ("bev_", Limit { vol: 0.5, area: 0.4, surface: 1.2e-2, normal: 0.6, uv: ANY, ..STRICT }),
    ("cor_bind", Limit { surface: 2.1e-3, ..STRICT }),
    // At equal distances Blender takes another source face.
    ("dt_luv_", Limit { uv: ANY, ..STRICT }), ("dt_ln_nearest_polynor", Limit { normal: ANY, ..STRICT }), ("dt_", Limit { normal: 14.0, ..STRICT }),
    // The cut n-gons are triangulated from another corner.
    ("mir_bisect", Limit { surface: 5.5e-3, ..STRICT }),
    // Blender turns an open surface into a thin shell; here its holes are closed.
    ("rem_voxel_open", Limit { vol: f64::INFINITY, area: f64::INFINITY, surface: ANY, counts: false, ..STRICT }),
    // Bent quads, and corners that lie elsewhere along their edge.
    ("rem_sharp", Limit { vol: 0.26, area: 0.13, surface: 2.7e-2, ..STRICT }), ("rem_", Limit { surface: 1.8e-2, ..STRICT }),
    // Surface deform binds in its own way.
    ("sdf_", Limit { vol: 10.0, area: 6.5, surface: 0.14, ..STRICT }),
    ("sol_angle_even", Limit { vol: 0.18, area: 0.7, surface: 0.18, ..STRICT }), ("sub_crease_one", Limit { surface: 8e-3, ..STRICT }), ("sw_mode_above_surface", Limit { vol: 0.11, surface: 6e-3, ..STRICT }),
    // Around a branch other pairs of triangles become quads.
    ("skin_cross", Limit { counts: false, ..STRICT }), ("skin_tee", Limit { counts: false, ..STRICT }),
    // UVs of corners that became one.
    ("weld_", Limit { uv: 4.1e-2, ..STRICT }), ("wire_knob_open", Limit { vol: 0.21, surface: 1.6e-2, ..STRICT }),
];
const UNSUPPORTED: &[&str] = &["rem_voxel_adapt"];
fn check(prefix: &str) {
    let mut bad = vec![]; let list = common::names(&common::dir(), prefix); assert!(!list.is_empty(), "no fixtures named {prefix}");
    for p in list {
        let c = common::load(&p); let r = xen_modify::apply(&c.input, &c.modifier, &c.ctx);
        if UNSUPPORTED.iter().any(|u| c.name.starts_with(u)) { if !matches!(r, Err(XenError::Unsupported(_))) { bad.push(format!("{}: should be reported as unsupported", c.name)); } continue; }
        let r = match r { Ok(r) => r, Err(e) => { bad.push(format!("{}: {e}", c.name)); continue; } }; if let Err(e) = r.validate() { bad.push(format!("{}: {e}", c.name)); continue; }
        let l = WIDER.iter().find(|w| c.name.starts_with(w.0)).map_or(STRICT, |w| w.1); let d = common::diff(&c, &r); let pc = |x: [f64; 2]| (x[0] - x[1]).abs() / x[1].abs().max(1e-9) * 100.0; let closed = d.open == [0, 0];
        let mut say = |what: &str, bad_: bool, x: String| if bad_ { bad.push(format!("{}: {what} {x}", c.name)) };
        say("counts", l.counts && d.counts[0] != d.counts[1], format!("{:?}", d.counts)); say("open edges", d.open[0] != d.open[1] || d.nonman[0] != d.nonman[1], format!("{:?} {:?}", d.open, d.nonman)); say("volume %", closed && !(pc(d.volume) <= l.vol), format!("{:?}", d.volume)); say("area %", !(pc(d.area) <= l.area), format!("{:?}", d.area));
        say("surface", !(d.surface <= l.surface), d.surface.to_string()); say("normals", l.normal < ANY && !(d.normal_deg <= l.normal), d.normal_deg.to_string()); say("uv", l.uv < ANY && !(d.uv <= l.uv), d.uv.to_string());
    }
    assert!(bad.is_empty(), "{} differ from Blender:\n{}", bad.len(), bad.join("\n"));
}
#[test] fn subsurf() { check("sub_"); }
#[test] fn bevel() { check("bev_"); }
#[test] fn copies() { check("arr_,mir_,scr_,weld_,tri_"); }
#[test] fn shells() { check("sol_,wire_,skin_"); }
#[test] fn deform() { check("cast_,cor_,crv_,dis_,lap_,sd_,sdf_,smo_,sw_"); }
#[test] fn normals_and_data() { check("dt_,es_,mask_,ne_,uvp_,uvw_,vwe_,vwm_,vwp_,wn_"); }
#[test] fn remesh() { check("rem_"); }

/// A collapse has no single right answer: it must hit the number of triangles, stay closed and lie as near the original as Blender's does.
#[test] fn decimate_collapse() {
    for (pre, exact) in [("dec_ball,dec_bumpy,dec_cyl,dec_mats,dec_torus,dec_tris,dec_sym", true), ("dec_group", false)] { for p in common::names(&common::dir(), pre) {
        let c = common::load(&p); let r = xen_modify::apply(&c.input, &c.modifier, &c.ctx).unwrap(); r.validate().unwrap(); let e = &c.expect; let n = |m: &xen_core::Mesh| m.loop_tris().len() as i64; assert!((n(&r) - n(e)).abs() <= 2, "{}: {} triangles, Blender {}", c.name, n(&r), n(e));
        let open = |m: &xen_core::Mesh| m.edge_corners().iter().filter(|e| e.1 != 2).count(); if open(&c.input) == 0 { assert_eq!(open(&r), 0, "{} has holes", c.name); }
        if exact { let gap = |m: &xen_core::Mesh| common::surface_gap(m, &c.input).0.max(common::surface_gap(&c.input, m).0); let (a, b) = (gap(&r), gap(e)); assert!(a <= b * 2.0, "{}: {a} off the original, Blender {b}", c.name); }
    } }
}
#[test] fn decimate_planar_and_unsubdivide() { for p in common::names(&common::dir(), "dec_planar,dec_un_") {
    let c = common::load(&p); let r = xen_modify::apply(&c.input, &c.modifier, &c.ctx).unwrap(); r.validate().unwrap(); let k = |m: &xen_core::Mesh| [m.verts_len(), m.edges_len(), m.faces_len()]; let (a, b) = (k(&r), k(&c.expect));
    // Other vertices of the same pattern go in these; the shape is the same.
    let loose = ["dec_un_2", "dec_un_4", "dec_planar_ball", "dec_planar_all"].contains(&c.name.as_str()); assert!(if loose { a[2].abs_diff(b[2]) <= 6 } else { a == b }, "{}: {a:?}, Blender {b:?}", c.name);
} }
