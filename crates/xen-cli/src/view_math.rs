//! Named views, the cameras they stand for, and studio lighting for files that have none.
use crate::cli::{Fail, Res};
use xen_core::{glam::Mat3, Camera, Document, EvalCamera, EvalInstance, EvalScene, Id, Mat4, Mesh, Object, ObjectData, PropBag, Quat, Vec3};

pub const VIEW_NAMES: &str = "front back left right top bottom left34 right34 rear34 hero hero2 low iso camera orbit:AZIMUTH:ELEVATION";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewSpec {
    /// The file's own camera.
    Camera,
    /// Degrees: azimuth 0 looks along +Y (from the front), positive walks the viewer to the right.
    Orbit { azimuth: f32, elevation: f32, ortho: bool },
    /// From a point to a point, with the angle that the longer side spans, in degrees.
    Look { eye: Vec3, target: Vec3, fov: f32 },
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
        "hero" => o(-35.0, 25.0, false),
        "hero2" => o(145.0, 25.0, false),
        "low" => o(-35.0, -20.0, false),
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

/// `--look "[NAME=]EYE TARGET [FOV]"`, points as x,y,z; several stand apart by semicolons or repeat the option.
pub fn parse_looks(s: &str) -> Res<Vec<(String, ViewSpec)>> {
    let bad = || Fail::usage(format!("--look '{s}': write \"x,y,z x,y,z degrees\" (eye, target, angle of view), with \"name=\" before it if you like; repeat --look for more"));
    let point = |t: &str| -> Option<Vec3> { let v: Vec<f32> = t.split(',').map(|x| x.trim().parse().ok().filter(|x: &f32| x.is_finite())).collect::<Option<_>>()?; (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2])) };
    s.split(';').filter(|x| !x.trim().is_empty()).enumerate().map(|(i, one)| {
        let (name, one) = match one.split_once('=') { Some((n, r)) => (n.trim().to_string(), r), None => (format!("look{}", i + 1), one) };
        let w: Vec<&str> = one.split_whitespace().collect();
        if w.len() < 2 || w.len() > 3 { return Err(bad()); }
        let (eye, target) = (point(w[0]).ok_or_else(bad)?, point(w[1]).ok_or_else(bad)?);
        let fov = w.get(2).map(|f| f.parse::<f32>().ok().filter(|f| *f > 0.0 && *f < 170.0).ok_or_else(bad)).transpose()?.unwrap_or(40.0);
        if eye.distance(target) < 1e-9 { return Err(bad()); }
        Ok((name, ViewSpec::Look { eye, target, fov }))
    }).collect()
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

/// A camera of this lens (or orthographic) that fits the points into a picture of this aspect.
pub fn framed(points: &dyn Fn() -> Vec<Vec3>, azimuth: f32, elevation: f32, ortho: bool, aspect: f32, zoom: f32, lens: f32) -> EvalCamera {
    let (dir, up) = axes(azimuth, elevation);
    let right = dir.cross(up).normalize();
    let points = points(); let (lo, hi) = points.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
    let radius = ((hi - lo) * 0.5).length().max(1e-4);
    // The sensor's 36 mm span the longer side.
    let t = 18.0 / lens; let half = if aspect >= 1.0 { xen_core::Vec2::new(t, t / aspect) } else { xen_core::Vec2::new(t * aspect, t) };
    let (centre, dist, half) = xen_gpu::camera::fit(points.into_iter(), right, up, dir, half, ortho, 1.08).unwrap_or((Vec3::ZERO, 1.0, half));
    let zoom = if zoom > 0.0 { zoom } else { 1.0 };
    let (dist, mut props): (f32, Vec<(&str, xen_core::PropValue)>) = if ortho {
        (dist, vec![("type", "ORTHO".into()), ("ortho_scale", (2.0 * half.x.max(half.y) / zoom).into())])
    } else {
        (dist / zoom, vec![("type", "PERSP".into()), ("lens", lens.into()), ("sensor_width", 36.0f32.into())])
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
pub fn camera_for(scene: &EvalScene, view: ViewSpec, objects: &[Id<Object>], aspect: f32, zoom: f32, lens: f32) -> Res<EvalCamera> {
    match view {
        ViewSpec::Camera => scene.camera.clone().ok_or_else(|| Fail::job("the scene has no active camera; use another view (front, left34, top ...) or set scene.camera")),
        ViewSpec::Orbit { azimuth, elevation, ortho } => {
            bounds(scene, objects).ok_or_else(|| Fail::job("nothing visible to look at: the scene has no renderable geometry"))?;
            Ok(framed(&|| xen_gpu::camera::scene_points(scene, objects, false).collect(), azimuth, elevation, ortho, aspect, zoom, lens))
        }
        ViewSpec::Look { eye, target, fov } => {
            let (lo, hi) = bounds(scene, objects).unwrap_or((target, target));
            let dir = (target - eye).normalize();
            let right = if dir.x.hypot(dir.y) < 1e-4 { Vec3::X } else { dir.cross(Vec3::Z).normalize() };
            let up = right.cross(dir);
            let far = eye.distance((lo + hi) * 0.5) + (hi - lo).length() + eye.distance(target);
            let props = [("type", "PERSP".into()), ("lens", (18.0 / (fov.to_radians() * 0.5).tan()).into()), ("sensor_width", 36.0f32.into()), ("sensor_fit", "AUTO".into()), ("clip_start", (eye.distance(target) * 0.01).into()), ("clip_end", (far * 4.0).into())];
            let matrix = Mat4::from_translation(eye) * Mat4::from_quat(Quat::from_mat3(&Mat3::from_cols(right, up, -dir)).normalize());
            Ok(EvalCamera { motion: None, object: Id::from_raw(u32::MAX, 0), camera: camera(&props), matrix, focus: None })
        }
    }
}

/// The brightness of a backdrop: light, grey, dark or a number from 0 to 1. As in python/xen3d/render.py.
pub fn backdrop(s: &str) -> Res<f32> {
    match s { "light" => Ok(1.0), "grey" | "gray" => Ok(GREY), "dark" => Ok(0.03), _ => s.parse().ok().filter(|b| (0.0..=1.0).contains(b)).ok_or_else(|| Fail::usage(format!("backdrop '{s}' is not light, grey, dark or a number from 0 to 1"))) }
}
pub const GREY: f32 = 0.2;
/// The mean brightness of the materials that the scene's visible meshes use; None when one has no material, or a picture for its colour.
fn brightness(doc: &Document) -> Option<f32> {
    let mut seen = std::collections::HashSet::new(); let mut l = vec![];
    for (id, hidden) in doc.scene_objects() {
        let Some(o) = doc.objects.get(id).filter(|o| !hidden && !o.props.bool("hide_render")) else { continue }; let ObjectData::Mesh(m) = o.data else { continue }; let Some(m) = doc.mesh(m) else { continue };
        if m.materials.iter().flatten().next().is_none() { return None; }
        for i in m.materials.iter().flatten().filter(|i| seen.insert(**i)) {
            let Some(t) = doc.materials.get(*i) else { continue }; let Some((name, n)) = t.tree.nodes.iter().find(|n| n.1.idname == "ShaderNodeBsdfPrincipled") else { continue };
            let Some(k) = n.input_index("Base Color") else { continue }; if t.tree.source(name, k).is_some() { return None; }
            if let Some(&[r, g, b, ..]) = n.inputs[k].default.as_floats() { l.push((r * 0.2126 + g * 0.7152 + b * 0.0722) as f32); }
        }
    }
    (!l.is_empty()).then(|| l.iter().sum::<f32>() / l.len() as f32)
}
/// Grey behind light objects, light behind dark and middling ones.
fn suited(doc: &Document) -> f32 { if brightness(doc).is_some_and(|b| b < 0.35) { 0.75 } else { GREY } }
/// What to say when painted objects are about as bright as the backdrop asked for, so that their outline is lost. As in python/xen3d/render.py.
pub fn pale(doc: &Document, backdrop: f32) -> Option<String> {
    let b = brightness(doc).filter(|b| (backdrop > 0.6 && b * 1.14 > backdrop * 0.6) || (backdrop < 0.1 && *b < 0.06))?;
    Some(format!("the objects ({b:.2} bright) hardly stand out from a backdrop of {backdrop:.2}; {}", if backdrop > 0.6 { "--backdrop grey shows their outline" } else { "--backdrop light shows their outline" }))
}
/// Unpainted clay is light on a dark or grey backdrop and grey on a light one, so that it always stands out: the colour is no one's choice.
fn paint_clay(doc: &mut Document, backdrop: f32) -> Res {
    if backdrop <= 0.6 { return Ok(()); }
    let bare: Vec<_> = doc.scene_objects().into_iter().filter_map(|(i, _)| match doc.objects.get(i)?.data { ObjectData::Mesh(m) if doc.mesh(m).is_some_and(|m| m.materials.iter().all(Option::is_none)) => Some(m), _ => None }).collect(); if bare.is_empty() { return Ok(()); }
    let clay = doc.new_material("Studio Clay");
    if let Some(m) = doc.materials.get_mut(clay) && let Some(n) = m.tree.nodes.values_mut().find(|n| n.idname == "ShaderNodeBsdfPrincipled") { n.set_input("Base Color", [CLAY, CLAY, CLAY, 1.0])?; n.set_input("Roughness", 1.0f32)?; n.set_input("Specular IOR Level", 0.0f32)?; }
    for i in bare { if let Some(m) = doc.meshes.get_mut(i) { let m = std::sync::Arc::make_mut(m); m.materials = vec![Some(clay); m.materials.len().max(1)]; } }
    Ok(())
}
const CLAY: f32 = 0.25;

/// The floor of the studio, kept apart from the scene until a camera above it looks at it.
pub struct Studio { floor: Option<EvalInstance>, height: f32 }

/// Studio lighting for a path-traced picture of a file with no light at all: three suns, a soft sky and a floor that takes the shadow and is as bright as
/// the backdrop, so that neither shows an edge. Returns the floor's object if it added them; hand it to `Studio::new` after evaluating.
pub fn light_if_dark(doc: &mut Document, backdrop: Option<f32>) -> Res<Option<Id<Object>>> {
    let lit = !doc.lights.is_empty() || doc.scene.world.is_some() || doc.materials.iter().any(|m| m.1.tree.nodes.values().any(|n| n.idname == "ShaderNodeEmission"));
    if lit { return Ok(None); }
    let backdrop = backdrop.unwrap_or_else(|| suited(doc)); paint_clay(doc, backdrop)?;
    // The sky lights with 0.18 and shows the backdrop to the camera; the floor's colour makes it as bright as that under 1.14 of light.
    let world = doc.new_world("Studio");
    if let Some(w) = doc.worlds.get_mut(world) && let Some(name) = w.tree.nodes.iter().find(|n| n.1.idname == "ShaderNodeBackground").map(|n| n.0.clone()) {
        let (path, math) = (w.tree.add("ShaderNodeLightPath", None)?, w.tree.add("ShaderNodeMath", None)?);
        if let Some(n) = w.tree.nodes.get_mut(&math) { n.props.set("operation", "MULTIPLY_ADD")?; n.inputs[1].default = (backdrop - 0.18).into(); n.inputs[2].default = 0.18f32.into(); }
        if let Some(n) = w.tree.nodes.get_mut(&name) { n.set_input("Color", [1.0f32; 4])?; }
        w.tree.link_named(&path, "Is Camera Ray", &math, "Value")?;
        w.tree.link_named(&math, "Value", &name, "Strength")?;
    }
    doc.scene.world = Some(world);
    for (name, azimuth, elevation, energy, angle) in [("Key", -50.0, 45.0, 3.2f32, 12.0f32), ("Fill", 60.0, 20.0, 0.3, 40.0), ("Rim", 160.0, 40.0, 1.0, 14.0)] {
        let light = doc.new_light(name, "SUN")?;
        if let Some(l) = doc.lights.get_mut(light) {
            l.props.set("energy", energy)?;
            l.props.set("angle", angle.to_radians())?;
        }
        let o = doc.add_object(name, ObjectData::Light(light));
        let (dir, up) = axes(azimuth, elevation);
        if let Some(o) = doc.objects.get_mut(o) {
            let m = Mat3::from_cols(dir.cross(up).normalize(), up, -dir);
            o.trs.set_matrix(&Mat4::from_quat(Quat::from_mat3(&m).normalize()));
        }
    }
    let material = doc.new_material("Studio Floor");
    if let Some(m) = doc.materials.get_mut(material) && let Some(n) = m.tree.nodes.values_mut().find(|n| n.idname == "ShaderNodeBsdfPrincipled") {
        let c = backdrop / 1.14;
        n.set_input("Base Color", [c, c, c, 1.0])?; n.set_input("Roughness", 1.0f32)?; n.set_input("Specular IOR Level", 0.0f32)?;
    }
    let mut mesh = Mesh::from_polygons("Studio Floor", [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec(), &[], [[0u32, 1, 2, 3]])?;
    mesh.materials = vec![Some(material)];
    let mesh = doc.add_mesh(mesh);
    Ok(Some(doc.add_object("Studio Floor", ObjectData::Mesh(mesh))))
}

impl Studio {
    /// Takes the floor out of the evaluated scene, so that framing does not see it, and lays it under what is there.
    pub fn new(scene: &mut EvalScene, floor: Option<Id<Object>>, objects: &[Id<Object>]) -> Self {
        let Some(at) = scene.instances.iter().position(|i| Some(i.object) == floor) else { return Self { floor: None, height: 0.0 } };
        let mut f = scene.instances.remove(at);
        let Some((lo, hi)) = bounds(scene, objects) else { return Self { floor: None, height: 0.0 } };
        let r = ((hi - lo).length() * 0.5).max(1e-6);
        f.matrix = Mat4::from_scale_rotation_translation(Vec3::splat(r * 200.0), Quat::IDENTITY, Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z - r * 1e-4));
        Self { height: lo.z, floor: Some(f) }
    }
    /// Shows the floor to a camera above it; from below it would hide everything.
    pub fn show(&self, scene: &mut EvalScene) {
        let Some(f) = &self.floor else { return };
        scene.instances.retain(|i| i.object != f.object);
        if scene.camera.as_ref().is_some_and(|c| c.matrix.w_axis.z > self.height) { scene.instances.push(f.clone()); }
    }
    pub fn hide(&self, scene: &mut EvalScene) { if let Some(f) = &self.floor { scene.instances.retain(|i| i.object != f.object); } }
}

