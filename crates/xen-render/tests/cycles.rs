//! Pictures and bakes against Cycles (Blender 5.2.1, 8192 samples). tests/blender holds the scripts that made the fixtures.
#![allow(clippy::possible_missing_else, clippy::needless_range_loop)] // dense lines, as in the crate
mod common;
use xen_render::{bake, *};
fn check(name: &str, samples: u32, limit: f32) {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(format!("{name}.json")); let scene = common::load(&p).unwrap(); let want = common::blocks(&p).unwrap();
    let (px, w, baked) = if let Some((mut o, active, from, size)) = common::bake_of(&p, &scene).unwrap() { o.samples = samples; let mut t = bake::BakeTarget::new(size, size); bake::bake(&scene, active, &from, &mut t, &o).unwrap(); (t.pixels, size as usize, Some(t.baked)) }
        else { let mut o = RenderOptions::from_scene(&scene); o.samples = samples; let f = render(&scene, &o, &|_| true).unwrap(); (f.passes[&Pass::Combined].clone(), f.width as usize, None) };
    let (bw, bh) = (w / 8, px.len() / w / 8); assert_eq!(want.len(), bw * bh); let (mut e, mut sum, mut alpha) = (0.0f64, 0.0f64, 0.0f64);
    for y in 0..bh { for x in 0..bw {
        // Of a bake only what was baked: margins have tests of their own.
        if baked.as_ref().is_some_and(|b| (0..64).any(|i| !b[(y * 8 + i / 8) * w + x * 8 + i % 8])) { continue; }
        for k in 0..4 {
        let m: f32 = (0..64).map(|i| px[(y * 8 + i / 8) * w + x * 8 + i % 8][k]).sum::<f32>() / 64.0; let r = want[y * bw + x][k]; if k == 3 { alpha += (m - r).abs() as f64; } else { e += (m - r).abs() as f64; sum += r as f64; }
    } } }
    let (e, alpha) = (e / sum, alpha / (bw * bh) as f64); assert!(e < limit as f64, "{name}: mean error {:.2} %", e * 100.0); assert!(alpha < 0.01, "{name}: alpha is off by {alpha}");
}
#[test]
fn lights() { for n in ["area_disk", "area_rect_spread", "sun", "spot_ball", "many_lights", "light_options"] { check(n, 32, 0.01); } }
#[test]
fn world_and_cameras() { check("world_sky", 32, 0.02); check("world_image", 32, 0.01); check("cam_equisolid", 32, 0.01); check("dof", 32, 0.01); }
#[test]
fn materials() { check("metal", 48, 0.02); check("glass", 64, 0.03); check("cutout", 32, 0.01); check("bump", 32, 0.01); check("skin", 32, 0.02); }
#[test]
fn strands_catcher_terminator_and_tiny_objects() { for n in ["hair", "catcher", "terminator", "millimetres"] { check(n, 32, 0.015); } }
#[test]
fn white_furnace() { check("furnace", 32, 0.003); }
#[test]
fn own_surface_bakes() { check("b_own_normal", 1, 0.003); check("b_own_ao", 64, 0.01); }

#[test]
fn flat_hair_and_what_the_sky_shows_itself_to() { check("hair_huang", 32, 0.035); check("glass_film", 384, 0.03); check("world_no_glossy", 64, 0.02); }
/// A sun-like sky and a lamp share the light picks as in Cycles; the clamp makes a wrong split visible.
#[test]
fn clamped_light() { check("clamped", 64, 0.015); }
#[test]
fn shadow_and_environment_bakes() { check("b_own_shadow", 128, 0.01); check("b_own_environment", 1, 0.002); }
