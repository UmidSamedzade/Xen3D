//! Texture nodes, on the same functions that shade (xen-shade), so that a pattern on points is the pattern on the surface.
use super::func::pick;
use crate::{field::*, run::*, value::*};
use std::sync::Arc;
use xen_core::{glam::Vec4, *};
use xen_shade::{generated as g, ramp};

/// Runs `f` on the numbers of each element; `args`: floats, then vectors.
fn each<const F: usize, const V: usize>(outs: &'static [Ty], fl: Vec<Fld>, ve: Vec<Fld>, f: impl Fn([f32; F], [Vec3; V], &mut [Vec<f32>], &mut [Vec<Vec3>]) + Send + Sync + 'static) -> Vec<Fld> {
    let args = fl.into_iter().map(|a| cast_to(a, Ty::F)).chain(ve.into_iter().map(|a| cast_to(a, Ty::V))).collect();
    call(outs, args, move |c, n| {
        let w = width(c, n); let (nf, nv) = (outs.iter().filter(|t| **t == Ty::F).count(), outs.iter().filter(|t| **t != Ty::F).count()); let mut of = vec![Vec::with_capacity(w); nf]; let mut ov = vec![Vec::with_capacity(w); nv];
        let a: [&[f32]; F] = std::array::from_fn(|k| f32::get(c[k])); let b: [&[Vec3]; V] = std::array::from_fn(|k| Vec3::get(c[F + k])); for i in 0..w { f(std::array::from_fn(|k| at(a[k], i)), std::array::from_fn(|k| at(b[k], i)), &mut of, &mut ov); }
        let (mut of, mut ov) = (of.into_iter(), ov.into_iter()); outs.iter().map(|t| match t { Ty::F => Col::F(of.next().unwrap_or_default()), Ty::C => Col::C(ov.next().unwrap_or_default().into_iter().map(|c: Vec3| c.extend(1.0)).collect()), _ => Col::V(ov.next().unwrap_or_default()) }).collect()
    })
}
fn alpha(c: Fld) -> Fld { map1(c, |c: Vec4| Vec3::splat(c.w)) }
/// Cells in layers. Shaders keep detail and roughness in range; these nodes do not, so what is outside is added up here.
#[allow(clippy::too_many_arguments)]
fn voronoi(v: Vec3, w: f32, scale: f32, detail: f32, rough: f32, lac: f32, smooth: f32, expo: f32, random: f32, dim: u32, feature: u32, metric: u32, norm: bool) -> g::VoronoiOut {
    if feature > 3 || (detail >= 0.0 && (0.0..=1.0).contains(&rough)) { return g::n_voronoi(v, w, scale, detail, rough, lac, smooth, expo, random, dim, feature, metric, norm); }
    let detail = detail.min(15.0); let one = |sc: f32| g::n_voronoi(v, w, scale * sc, 0.0, 0.0, 0.0, smooth, expo, random, dim, feature, metric, false); if detail == 0.0 || rough == 0.0 { return g::n_voronoi(v, w, scale, 0.0, 0.0, lac, smooth, expo, random, dim, feature, metric, norm); }
    if feature == 3 {
        let reach = 0.5 + 0.5 * random.clamp(0.0, 1.0); let part = detail - detail.floor(); let mix = |a: f32, b: f32, t: f32| a + (b - a) * t; let (mut amp, mut sc, mut most, mut near) = (1.0f32, 1.0f32, reach, 8.0f32);
        for i in 0..=detail.ceil() as i32 { let q = one(sc).distance; if i as f32 <= detail { most = mix(most, reach / sc, amp); near = mix(near, near.min(q / sc), amp); sc *= lac; amp *= rough; } else if part != 0.0 { most = mix(most, mix(most, reach / sc, amp), part); near = mix(near, mix(near, near.min(q / sc), amp), part); } }
        return g::VoronoiOut { distance: if norm { near / most } else { near }, color: Vec3::ZERO, position: Vec3::ZERO, w: 0.0, radius: 0.0 };
    }
    let (mut amp, mut sc, mut most) = (1.0f32, 1.0f32, 0.0f32); let mut o = g::VoronoiOut { distance: 0.0, color: Vec3::ZERO, position: Vec3::ZERO, w: 0.0, radius: 0.0 }; let part = detail - detail.floor(); let last = detail.ceil() as i32;
    for i in 0..=last { let q = one(sc); let whole = i as f32 <= detail; if !whole && part == 0.0 { break; } let (k, t) = if whole { (1.0, amp) } else { (part, amp) };
        let t = if i == 0 { k } else { k * t }; if whole { most += amp; o.distance += q.distance * amp; o.color += q.color * amp; } else { most += amp * part; o.distance += q.distance * amp * part; o.color += q.color * amp * part; } o.position = o.position.lerp(q.position, t); o.w += (q.w - o.w) * t; amp *= rough; sc *= lac; }
    if norm { let unit = g::n_voronoi(v, w, scale, 0.0, 0.0, 0.0, smooth, expo, random, dim, feature, metric, true).distance; let d = one(1.0).distance; let top = if unit != 0.0 { most * d / unit } else { 0.0 }; if top != 0.0 { o.distance /= top; o.color /= most; } }
    o
}
const DIMS: [&str; 4] = ["1D", "2D", "3D", "4D"];
fn flds(n: &mut N, keys: &[&str]) -> Result<Vec<Fld>> { keys.iter().map(|k| n.fld(k)).collect() }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let out: Vec<Fld> = match id {
        "ShaderNodeTexNoise" => {
            let d = pick(&DIMS, n.prop("noise_dimensions"), "dimensions")? + 1; let kd = pick(&["MULTIFRACTAL", "FBM", "HYBRID_MULTIFRACTAL", "RIDGED_MULTIFRACTAL", "HETERO_TERRAIN"], n.prop("noise_type"), "noise type")?; let norm = n.flag("normalize"); let f = flds(n, &["W", "Scale", "Detail", "Roughness", "Lacunarity", "Offset", "Gain", "Distortion"])?; let v = n.fld("Vector")?;
            if n.used("Color") { each::<8, 1>(&[Ty::F, Ty::C], f, vec![v], move |a, v, f, c| { let r = g::n_noise_color(v[0], a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], d, kd, norm); f[0].push(r.x); c[0].push(r.truncate()); }) }
            else { let v = each::<8, 1>(&[Ty::F], f, vec![v], move |a, v, f, _| f[0].push(g::n_noise_value(v[0], a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], d, kd, norm))).remove(0); vec![v, k(Vec4::ZERO)] }
        }
        "ShaderNodeTexWhiteNoise" => { let d = pick(&DIMS, n.prop("noise_dimensions"), "dimensions")? + 1; let (v, w) = (n.fld("Vector")?, n.fld("W")?); each::<1, 1>(&[Ty::F, Ty::C], vec![w], vec![v], move |a, v, f, c| { let r = g::n_white_noise(v[0], a[0], d); f[0].push(r.x); c[0].push(r.truncate()); }) }
        "ShaderNodeTexVoronoi" => {
            let d = pick(&DIMS, n.prop("voronoi_dimensions"), "dimensions")? + 1; let ft = pick(&["F1", "F2", "SMOOTH_F1", "DISTANCE_TO_EDGE", "N_SPHERE_RADIUS"], n.prop("feature"), "feature")?; let m = pick(&["EUCLIDEAN", "MANHATTAN", "CHEBYCHEV", "MINKOWSKI"], n.prop("distance"), "distance")?; let norm = n.flag("normalize");
            let f = flds(n, &["W", "Scale", "Detail", "Roughness", "Lacunarity", "Smoothness", "Exponent", "Randomness"])?; let v = n.fld("Vector")?;
            let r = each::<8, 1>(&[Ty::F, Ty::C, Ty::V, Ty::F, Ty::F], f, vec![v], move |a, v, f, c| { let r = voronoi(v[0], a[0], a[1], if ft == 4 { 0.0 } else { a[2] }, a[3], a[4], a[5], a[6], a[7], d, ft, m, norm); f[0].push(r.distance); c[0].push(r.color); c[1].push(r.position); f[1].push(r.w); f[2].push(r.radius); });
            for (key, v) in ["Distance", "Color", "Position", "W", "Radius"].iter().zip(r) { n.out(key, v)?; } return Ok(true);
        }
        "ShaderNodeTexGabor" => { let three = n.prop("gabor_type") == "3D"; let f = flds(n, &["Scale", "Frequency", "Anisotropy", "Orientation 2D"])?; let v = vec![n.fld("Vector")?, n.fld("Orientation 3D")?]; each::<4, 2>(&[Ty::F, Ty::F, Ty::F], f, v, move |a, v, f, _| { let r = g::n_gabor(v[0], a[0], a[1], a[2], a[3], v[1], three); f[0].push(r.value); f[1].push(r.phase); f[2].push(r.intensity); }) }
        "ShaderNodeTexWave" => {
            let rings = n.prop("wave_type") == "RINGS"; let axis = if rings { pick(&["X", "Y", "Z", "SPHERICAL"], n.prop("rings_direction"), "direction")? } else { pick(&["X", "Y", "Z", "DIAGONAL"], n.prop("bands_direction"), "direction")? }; let pr = pick(&["SIN", "SAW", "TRI"], n.prop("wave_profile"), "profile")?;
            let f = flds(n, &["Scale", "Distortion", "Detail", "Detail Scale", "Detail Roughness", "Phase Offset"])?; let v = n.fld("Vector")?; let r = each::<6, 1>(&[Ty::F, Ty::C], f, vec![v], move |a, v, f, c| { let r = g::n_wave(v[0], a[0], a[1], if a[2] < 0.0 { a[2] - a[2].floor() } else { a[2] }, a[3], a[4], a[5], rings as u32, axis, pr); f[0].push(r); c[0].push(Vec3::splat(r)); }); n.out("Fac", r[0].clone())?; n.out("Color", r[1].clone())?; return Ok(true);
        }
        "ShaderNodeTexMagic" => { let t = n.node.props.i32("turbulence_depth").clamp(0, 10) as u32; let f = flds(n, &["Scale", "Distortion"])?; let v = n.fld("Vector")?; let r = each::<2, 1>(&[Ty::F, Ty::C], f, vec![v], move |a, v, f, c| { let r = g::n_magic(v[0], a[0], a[1], t); f[0].push(r.element_sum() / 3.0); c[0].push(r); }); n.out("Fac", r[0].clone())?; n.out("Color", r[1].clone())?; return Ok(true); }
        "ShaderNodeTexGradient" => { let t = pick(&["LINEAR", "QUADRATIC", "EASING", "DIAGONAL", "RADIAL", "QUADRATIC_SPHERE", "SPHERICAL"], n.prop("gradient_type"), "gradient")?; let v = n.fld("Vector")?; let r = each::<0, 1>(&[Ty::F, Ty::C], vec![], vec![v], move |_, v, f, c| { let r = g::n_gradient(v[0], t); f[0].push(r); c[0].push(Vec3::splat(r)); }); n.out("Fac", r[0].clone())?; n.out("Color", r[1].clone())?; return Ok(true); }
        "ShaderNodeTexChecker" => { let (v, s, a, b) = (n.fld("Vector")?, n.fld("Scale")?, n.fld("Color1")?, n.fld("Color2")?); let f = map2(v, s, g::n_checker); let c = map3(f.clone(), a, b, |f: f32, a: Vec4, b: Vec4| if f > 0.0 { a } else { b }); n.out("Fac", f)?; n.out("Color", c)?; return Ok(true); }
        "ShaderNodeTexBrick" => {
            let f = flds(n, &["Scale", "Mortar Size", "Mortar Smooth", "Bias", "Brick Width", "Row Height"])?; let v = vec![n.fld("Vector")?, n.fld("Color1")?, n.fld("Color2")?, n.fld("Mortar")?, alpha(n.fld("Color1")?), alpha(n.fld("Color2")?), alpha(n.fld("Mortar")?)]; let p = &n.node.props; let (o, of, s, sf) = (p.f32("offset"), p.i32("offset_frequency"), p.f32("squash"), p.i32("squash_frequency"));
            let r = each::<6, 7>(&[Ty::F, Ty::C, Ty::F], f, v, move |a, v, f, c| { let r = g::n_brick(v[0], a[0], a[1], a[2], a[3], a[4], a[5], o, of, s, sf); f[0].push(r.y); c[0].push(g::n_brick_color(r, v[1], v[2], v[3])); f[1].push(g::n_brick_color(r, v[4], v[5], v[6]).x); }); n.out("Fac", r[0].clone())?; n.out("Color", map2(r[1].clone(), r[2].clone(), |c: Vec4, a: f32| c.truncate().extend(a)))?; return Ok(true);
        }
        "ShaderNodeValToRGB" => { let f = n.fld("Fac")?; let r = match n.node.props.get("color_ramp") { Some(PropValue::Ramp(r)) => r.clone(), _ => ColorRamp::default() }; let c = map1(f, move |x: f32| Vec4::from_array(ramp::color(&r, x))); n.out("Alpha", map1(c.clone(), |c: Vec4| c.w))?; n.out("Color", c)?; return Ok(true); }
        "ShaderNodeFloatCurve" => { let (f, v) = (n.fld("Factor")?, n.fld("Value")?); let c = curves(n, 1); vec![map2(f, v, move |f: f32, v: f32| (1.0 - f) * v + f * c[0].at(v.clamp(0.0, 1.0)))] }
        "ShaderNodeRGBCurve" => { let (f, v) = (n.fld("Fac")?, n.fld("Color")?); let c = curves(n, 4); vec![map2(f, v, move |f: f32, v: Vec4| { let r = Vec3::new(c[0].at(c[3].at(v.x)), c[1].at(c[3].at(v.y)), c[2].at(c[3].at(v.z))); v.truncate().lerp(r, f).extend(1.0) })] }
        "ShaderNodeVectorCurve" => { let (f, v) = (n.fld("Fac")?, n.fld("Vector")?); let c = curves(n, 3); vec![map2(f, v, move |f: f32, v: Vec3| v.lerp(Vec3::new(c[0].at(v.x), c[1].at(v.y), c[2].at(v.z)), f))] }
        "GeometryNodeImageTexture" => {
            let img = match n.val("Image")? { Val::Ref(DataRef::Image(i)) => Some(i), _ => None }; let v = n.fld("Vector")?; let Some(image) = img else { n.out("Color", k(Vec4::ZERO))?; n.out("Alpha", k(0f32))?; return Ok(true) };
            let interpolation = match n.prop("interpolation") { "Closest" => xen_shade::Interpolation::Closest, "Cubic" => xen_shade::Interpolation::Cubic, _ => xen_shade::Interpolation::Linear }; let extension = match n.prop("extension") { "EXTEND" => xen_shade::Extension::Extend, "CLIP" => xen_shade::Extension::Clip, "MIRROR" => xen_shade::Extension::Mirror, _ => xen_shade::Extension::Repeat };
            let doc = n.r.host.doc(); let t = Arc::new(xen_shade::Texture::new(doc, &xen_shade::TextureRef { image, interpolation, extension })?); let srgb = doc.images.get(image).is_some_and(|i| i.colorspace == "sRGB") && matches!(t.pixels, xen_shade::texture::TexturePixels::U8(_));
            let c = map1(v, move |v: Vec3| { let c = t.sample(v.truncate()); if srgb { g::n_image_decode(c, false, true) } else { c } }); n.out("Alpha", map1(c.clone(), |c: Vec4| c.w))?; n.out("Color", c)?; return Ok(true);
        }
        _ => return Ok(false),
    };
    for (i, f) in out.into_iter().enumerate() { n.out_at(i, f)?; } Ok(true)
}
fn curves(n: &N, count: usize) -> Arc<Vec<ramp::Curve>> { let m = match n.node.props.get("mapping") { Some(PropValue::Curves(m)) => m.clone(), _ => Default::default() }; Arc::new((0..count).map(|i| ramp::Curve::new(m.curves.get(i).map_or(&[], |v| v.as_slice()), m.extend != "HORIZONTAL")).collect()) }
