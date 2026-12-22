//! Named views, the cameras they stand for, and studio lighting for files that have none.
use crate::cli::{Fail, Res};
use xen_core::{glam::Mat3, Camera, Document, EvalCamera, EvalScene, Id, Mat4, Object, ObjectData, PropBag, Quat, Vec3};

pub const VIEW_NAMES: &str = "front back left right top bottom left34 right34 rear34 iso camera orbit:AZIMUTH:ELEVATION";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewSpec {
    /// The file's own camera.
    Camera,
    /// Degrees: azimuth 0 looks along +Y (from the front), positive walks the viewer to the right.
    Orbit { azimuth: f32, elevation: f32, ortho: bool },
}

pub fn parse_view(name: &str, ortho: bool) -> Res<ViewSpec> {
    let o = |azimuth: f32, elevation: f32, axis: bool| ViewSpec::Orbit { azimuth, elevation, ortho: ortho || axis };
    Ok(match name.trim().to_ascii_lowercase().as_str() {
        "camera" => ViewSpec::Camera,
        "front" => o(0.0, 0.0, true),
        "back" => o(180.0, 0.0, true),
        "right" => o(90.0, 0.0, true),
        "left" => o(-90.0, 0.0, true),
        "top" => o(0.0, 90.0, true),
        "bottom" => o(0.0, -90.0, true),
        "left34" => o(-35.0, 20.0, false),
        "right34" | "persp" => o(35.0, 20.0, false),
        "rear34" => o(145.0, 20.0, false),
        "iso" => o(45.0, 35.264, true),
        other => {
            let parts: Vec<&str> = other.strip_prefix("orbit:").map(|r| r.split(':').collect()).unwrap_or_default();
            match parts.iter().map(|p| p.parse::<f32>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) if v.len() == 2 && v.iter().all(|x| x.is_finite()) => o(v[0], v[1], false),
                _ => return Err(Fail::usage(format!("unknown view '{name}'; views: {VIEW_NAMES}"))),
            }
        }
    })
}

pub fn parse_views(list: &str, ortho: bool) -> Res<Vec<(String, ViewSpec)>> {
    let v: Vec<_> = list.split(',').filter(|s| !s.trim().is_empty()).map(|n| Ok((n.trim().to_string(), parse_view(n, ortho)?))).collect::<Res<_>>()?;
    if v.is_empty() { return Err(Fail::usage(format!("no views given; views: {VIEW_NAMES}"))); }
    Ok(v)
}

/// World box of the instances that show, optionally only of `objects`.
pub fn bounds(scene: &EvalScene, objects: &[Id<Object>]) -> Option<(Vec3, Vec3)> {
    let mut out: Option<(Vec3, Vec3)> = None;
    for i in scene.instances.iter().filter(|i| !i.hide_render && (objects.is_empty() || objects.contains(&i.object))) {
        let strands = i.strands.iter().flat_map(|s| &s.points);
        for p in i.mesh.positions.iter().chain(strands).map(|p| i.matrix.transform_point3(*p)).filter(|p| p.is_finite()) {
            out = Some(out.map_or((p, p), |(a, b)| (a.min(p), b.max(p))));
        }
    }
    out
}

/// Direction of sight and the picture's up, for an orbit.
pub fn axes(azimuth: f32, elevation: f32) -> (Vec3, Vec3) {
    let (a, e) = (azimuth.to_radians(), elevation.to_radians());
    let back = Vec3::new(a.sin() * e.cos(), -a.cos() * e.cos(), e.sin());
    (-back, Vec3::new(-a.sin() * e.sin(), a.cos() * e.sin(), e.cos()))
}

pub fn camera(props: &[(&str, xen_core::PropValue)]) -> Camera {
    let mut p = PropBag::new("types/Camera");
    for (k, v) in props { p.set_raw(k, v.clone()); }
    Camera { name: "View".into(), props: p, dof: PropBag::new("types/DOF"), anim: Default::default(), custom: Default::default() }
}

/// A 50 mm (or orthographic) camera that fits the box `lo..hi` into a picture of this aspect.
pub fn framed(lo: Vec3, hi: Vec3, azimuth: f32, elevation: f32, ortho: bool, aspect: f32, zoom: f32) -> EvalCamera {
    let (dir, up) = axes(azimuth, elevation);
    let right = dir.cross(up).normalize();
    let centre = (lo + hi) * 0.5;
    let e = (hi - lo) * 0.5;
    let radius = e.length().max(1e-4);
    let extent = |a: Vec3| (a.abs() * e).element_sum().max(radius * 1e-3);
    const MARGIN: f32 = 1.08;
    let zoom = if zoom > 0.0 { zoom } else { 1.0 };
    let (dist, mut props): (f32, Vec<(&str, xen_core::PropValue)>) = if ortho {
        let h = extent(up).max(extent(right) / aspect) * MARGIN / zoom;
        (extent(dir) + radius, vec![("type", "ORTHO".into()), ("ortho_scale", (2.0 * h * aspect.max(1.0)).into())])
    } else {
        // 50 mm on a 36 mm sensor spans the longer side.
        let t = 0.36;
        let (hx, hy) = if aspect >= 1.0 { (t, t / aspect) } else { (t * aspect, t) };
        let mut d = radius * 0.01;
        for i in 0..8 {
            let c = Vec3::new(if i & 1 == 0 { -e.x } else { e.x }, if i & 2 == 0 { -e.y } else { e.y }, if i & 4 == 0 { -e.z } else { e.z });
            d = d.max((c.dot(right).abs() / hx).max(c.dot(up).abs() / hy) * MARGIN - c.dot(dir));
        }
        (d / zoom, vec![("type", "PERSP".into()), ("lens", 50.0f32.into()), ("sensor_width", 36.0f32.into())])
    };
    props.push(("sensor_fit", "AUTO".into()));
    let near = ((dist - radius * 2.0) * 0.5).max(radius * 1e-3).min(dist * 0.5);
    props.push(("clip_start", if ortho { radius * 1e-3 } else { near }.into()));
    props.push(("clip_end", (dist + radius * 4.0).into()));
    let rot = Mat4::from_quat(Quat::from_mat3(&Mat3::from_cols(right, up, -dir)).normalize());
    let matrix = Mat4::from_translation(centre - dir * dist) * rot;
    EvalCamera { motion: None, object: Id::from_raw(u32::MAX, 0), camera: camera(&props), matrix, focus: None }
}

/// The camera a view stands for in this scene.
pub fn camera_for(scene: &EvalScene, view: ViewSpec, objects: &[Id<Object>], aspect: f32, zoom: f32) -> Res<EvalCamera> {
    match view {
        ViewSpec::Camera => scene.camera.clone().ok_or_else(|| Fail::job("the scene has no active camera; use another view (front, left34, top ...) or set scene.camera")),
        ViewSpec::Orbit { azimuth, elevation, ortho } => {
            let (lo, hi) = bounds(scene, objects).ok_or_else(|| Fail::job("nothing visible to look at: the scene has no renderable geometry"))?;
            Ok(framed(lo, hi, azimuth, elevation, ortho, aspect, zoom))
        }
    }
}

/// Suns and a grey sky for a path-traced picture of a file with no light at all. Returns whether it added them.
pub fn light_if_dark(doc: &mut Document) -> Res<bool> {
    let lit = !doc.lights.is_empty() || doc.scene.world.is_some() || doc.materials.iter().any(|m| m.1.tree.nodes.values().any(|n| n.idname == "ShaderNodeEmission"));
    if lit { return Ok(false); }
    let world = doc.new_world("Studio");
    if let Some(w) = doc.worlds.get_mut(world) && let Some(n) = w.tree.nodes.values_mut().find(|n| n.idname == "ShaderNodeBackground") {
        n.set_input("Color", [0.22f32, 0.23, 0.25, 1.0])?;
    }
    doc.scene.world = Some(world);
    for (name, azimuth, elevation, energy) in [("Key", -40.0, 45.0, 2.0f32), ("Fill", 55.0, 15.0, 0.6), ("Rim", 160.0, 40.0, 1.4)] {
        let light = doc.new_light(name, "SUN")?;
        if let Some(l) = doc.lights.get_mut(light) {
            l.props.set("energy", energy)?;
            l.props.set("angle", 0.2f32)?;
        }
        let o = doc.add_object(name, ObjectData::Light(light));
        let (dir, up) = axes(azimuth, elevation);
        if let Some(o) = doc.objects.get_mut(o) {
            let m = Mat3::from_cols(dir.cross(up).normalize(), up, -dir);
            o.trs.set_matrix(&Mat4::from_quat(Quat::from_mat3(&m).normalize()));
        }
    }
    Ok(true)
}

