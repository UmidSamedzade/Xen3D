//! Views for the preview: Blender cameras, fixed axes and orbits, all as one small projection model.
use xen_core::{EvalCamera, EvalScene, Id, Mat4, Object, Result, Vec2, Vec3, XenError};

/// Where to look from.
#[derive(Clone, Debug)]
pub enum View {
    /// The scene's active camera.
    SceneCamera,
    Camera(Box<EvalCamera>),
    /// Orthographic along an axis, framed on the subject.
    Axis(Axis),
    /// Perspective (or orthographic) from an angle, framed on the subject. Degrees: azimuth 0 looks along +Y (from the front), positive turns the viewer to the right; elevation is up.
    Orbit { azimuth: f32, elevation: f32, ortho: bool },
    /// A free camera: `matrix` is camera to world (looking down -Z, Y up). `size` is the full vertical angle in degrees, or for `ortho` the visible height in metres.
    Free { matrix: Mat4, size: f32, ortho: bool },
}
/// Blender's names: Front looks along +Y, Right along -X, Top along -Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { Front, Back, Right, Left, Top, Bottom }

/// Limits what a framed view must contain.
#[derive(Clone, Debug, Default)]
pub struct Framing {
    /// Frame these objects only; empty: everything visible.
    pub objects: Vec<Id<Object>>,
    /// Frame this box instead (world space).
    pub bounds: Option<(Vec3, Vec3)>,
    /// 1 fits the subject to the picture; 2 is twice as close.
    pub zoom: f32,
}

/// x = (view.x / -view.z - shift.x) / half.x, without the division when orthographic; the same for y.
#[derive(Clone, Copy, Debug)]
pub struct Projection { pub view: Mat4, pub eye: Mat4, pub half: Vec2, pub shift: Vec2, pub ortho: bool, pub near: f32, pub far: f32 }

impl Projection {
    /// Reversed depth: 1 at the near plane, 0 at the far one.
    pub fn matrix(&self) -> Mat4 {
        let (n, f, h, s) = (self.near, self.far, self.half, self.shift);
        if self.ortho {
            Mat4::from_cols_array(&[1.0 / h.x, 0.0, 0.0, 0.0, 0.0, 1.0 / h.y, 0.0, 0.0, 0.0, 0.0, 1.0 / (f - n), 0.0, -s.x / h.x, -s.y / h.y, f / (f - n), 1.0])
        } else {
            Mat4::from_cols_array(&[1.0 / h.x, 0.0, 0.0, 0.0, 0.0, 1.0 / h.y, 0.0, 0.0, s.x / h.x, s.y / h.y, n / (f - n), -1.0, 0.0, 0.0, n * f / (f - n), 0.0])
        }
    }
    /// Pixel position (origin bottom left) of a world point, or None behind the camera.
    pub fn project(&self, p: Vec3, size: (u32, u32)) -> Option<Vec2> {
        let v = self.view.transform_point3(p);
        let q = if self.ortho { v.truncate() } else { if v.z > -self.near { return None; } v.truncate() / -v.z };
        Some(((q - self.shift) / self.half * 0.5 + 0.5) * Vec2::new(size.0 as f32, size.1 as f32))
    }
    /// Metres a pixel covers, for orthographic views.
    pub fn metres_per_pixel(&self, size: (u32, u32)) -> Option<f32> { self.ortho.then(|| 2.0 * self.half.x / size.0 as f32) }
}

/// Blender's camera model (sensor fit, shift, orthographic scale, pixel aspect).
pub fn blender_projection(c: &EvalCamera, size: (u32, u32), aspect: (f32, f32)) -> Result<Projection> {
    let p = &c.camera.props;
    let (w, h) = (size.0 as f32 * aspect.0.max(1e-6), size.1 as f32 * aspect.1.max(1e-6));
    let horizontal = match p.str("sensor_fit") { "HORIZONTAL" => true, "VERTICAL" => false, _ => w >= h };
    let fit = if horizontal { w } else { h };
    let ortho = match p.str("type") { "ORTHO" => true, "PERSP" | "" => false, k => return Err(XenError::unsupported(format!("camera type '{k}' in the preview (camera '{}'); use PERSP or ORTHO", c.camera.name))) };
    let sensor = if p.str("sensor_fit") == "VERTICAL" { p.f32("sensor_height") } else { p.f32("sensor_width") };
    let full = if ortho { p.f32("ortho_scale") } else { sensor / p.f32("lens").max(1e-6) };
    let k = full / fit;
    // The object's scale does not affect a Blender camera.
    let (_, r, t) = c.matrix.to_scale_rotation_translation();
    let eye = Mat4::from_rotation_translation(r, t);
    let near = p.f32("clip_start").max(1e-6);
    Ok(Projection { view: eye.inverse(), eye, half: Vec2::new(w, h) * k * 0.5, shift: Vec2::new(p.f32("shift_x"), p.f32("shift_y")) * full, ortho, near, far: p.f32("clip_end").max(near * 1.001) })
}

/// World bounds of what the preview draws, from each mesh's corners.
pub fn scene_bounds(scene: &EvalScene, only: &[Id<Object>], hidden: bool) -> Option<(Vec3, Vec3)> {
    use rayon::prelude::*;
    scene.instances.par_iter().filter(|i| (hidden || !i.hide_render) && (only.is_empty() || only.contains(&i.object))).filter_map(|i| {
        let pts = i.mesh.positions.iter().chain(i.strands.iter().flat_map(|s| &s.points));
        pts.map(|p| i.matrix.transform_point3(*p)).filter(|p| p.is_finite()).fold(None, |b: Option<(Vec3, Vec3)>, p| Some(b.map_or((p, p), |(a, c)| (a.min(p), c.max(p)))))
    }).reduce_with(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Where an eye that looks along `dir` stands so that the subject itself, not its box, just fills a picture of these half extents: tangents of the angles, or
/// with `ortho` any size of that shape. Returns a point in the middle of the picture, how far back the eye is from it, and for `ortho` the half extents.
pub fn fit(points: impl Iterator<Item = Vec3>, right: Vec3, up: Vec3, dir: Vec3, half: Vec2, ortho: bool, margin: f32) -> Option<(Vec3, f32, Vec2)> {
    let t = if ortho { Vec2::ZERO } else { half / margin }; let m = f32::NEG_INFINITY; let (mut x0, mut x1, mut y0, mut y1, mut z0, mut z1) = (m, m, m, m, f32::INFINITY, m);
    // z runs towards the viewer: a point shows when |x - cx| <= (d - z) * t.
    for p in points { let (x, y, z) = (p.dot(right), p.dot(up), -p.dot(dir)); x0 = x0.max(z * t.x - x); x1 = x1.max(z * t.x + x); y0 = y0.max(z * t.y - y); y1 = y1.max(z * t.y + y); z0 = z0.min(z); z1 = z1.max(z); }
    if !(z1 - z0).is_finite() { return None; }
    let c = Vec2::new(x1 - x0, y1 - y0) * 0.5; let e = Vec2::new(x1 + x0, y1 + y0) * 0.5; let z = (z0 + z1) * 0.5; let size = Vec3::new(e.x, e.y, z1 - z0).abs().max_element().max(1e-6);
    let at = right * c.x + up * c.y - dir * z;
    if ortho { let h = (e.y.max(e.x * half.y / half.x) * margin).max(size * 1e-3); return Some((at, z1 - z + size, Vec2::new(h * half.x / half.y, h))); }
    Some((at, (e.x / t.x).max(e.y / t.y).max(z1 + size * 1e-2) - z, half))
}
/// All points that the preview draws, in world space.
pub fn scene_points<'a>(scene: &'a EvalScene, only: &'a [Id<Object>], hidden: bool) -> impl Iterator<Item = Vec3> + 'a {
    scene.instances.iter().filter(move |i| (hidden || !i.hide_render) && (only.is_empty() || only.contains(&i.object))).flat_map(|i| i.mesh.positions.iter().chain(i.strands.iter().flat_map(|s| &s.points)).map(|p| i.matrix.transform_point3(*p))).filter(|p| p.is_finite())
}

pub(crate) fn projection(scene: &EvalScene, view: &View, fr: &Framing, size: (u32, u32), bounds: Option<(Vec3, Vec3)>, only: &[Id<Object>], hidden: bool) -> Result<Projection> {
    let aspect = size.0 as f32 / size.1 as f32;
    let (dir, up, ortho) = match view {
        View::SceneCamera | View::Camera(_) => {
            let c = match view { View::Camera(c) => c, _ => scene.camera.as_ref().ok_or_else(|| XenError::not_found("the scene has no active camera; set scene.camera, or use an Axis or Orbit view"))? };
            let r = scene.doc.scene.get("RenderSettings");
            return blender_projection(c, size, (r.f32("pixel_aspect_x"), r.f32("pixel_aspect_y")));
        }
        View::Free { matrix, size: s, ortho } => {
            let (_, r, t) = matrix.to_scale_rotation_translation(); let eye = Mat4::from_rotation_translation(r, t); let view = eye.inverse();
            let h = if *ortho { s * 0.5 } else { (s.to_radians() * 0.5).tan() };
            if !(h > 0.0 && h.is_finite() && eye.is_finite()) { return Err(XenError::invalid(format!("a Free view needs a finite matrix and a positive size, not {s}"))); }
            let (near, far) = clip(view, bounds, *ortho);
            return Ok(Projection { view, eye, half: Vec2::new(h * aspect, h), shift: Vec2::ZERO, ortho: *ortho, near, far });
        }
        View::Axis(a) => { let (d, u) = match a { Axis::Front => (Vec3::Y, Vec3::Z), Axis::Back => (-Vec3::Y, Vec3::Z), Axis::Right => (-Vec3::X, Vec3::Z), Axis::Left => (Vec3::X, Vec3::Z), Axis::Top => (-Vec3::Z, Vec3::Y), Axis::Bottom => (Vec3::Z, -Vec3::Y) }; (d, u, true) }
        View::Orbit { azimuth, elevation, ortho } => {
            let (a, e) = (azimuth.to_radians(), elevation.to_radians());
            // From the subject to the viewer.
            let back = Vec3::new(a.sin() * e.cos(), -a.cos() * e.cos(), e.sin());
            (-back, Vec3::new(-a.sin() * e.sin(), a.cos() * e.sin(), e.cos()), *ortho)
        }
    };
    let (lo, hi) = fr.bounds.or(if fr.objects.is_empty() { bounds } else { scene_bounds(scene, &fr.objects, true) }).unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
    let zoom = if fr.zoom > 0.0 { fr.zoom } else { 1.0 };
    let right = dir.cross(up).normalize();
    let rot = glam_mat(right, up, -dir);
    const MARGIN: f32 = 1.08;
    // 50 mm on a 36 mm sensor along the longer side, as a new Blender camera.
    let t = 0.36; let half = if aspect >= 1.0 { Vec2::new(t, t / aspect) } else { Vec2::new(t * aspect, t) };
    // A box that was asked for is framed whole; else what is there, by its own outline.
    let by_box = || fit(corners(lo, hi).into_iter(), right, up, dir, half, ortho, MARGIN);
    let found = if fr.bounds.is_some() || bounds.is_none() { by_box() } else if fr.objects.is_empty() { fit(scene_points(scene, only, hidden), right, up, dir, half, ortho, MARGIN) } else { fit(scene_points(scene, &fr.objects, true), right, up, dir, half, ortho, MARGIN) };
    let (centre, dist, half) = found.or_else(by_box).unwrap_or((Vec3::ZERO, 1.0, half)); let (half, dist) = if ortho { (half / zoom, dist) } else { (half, dist / zoom) };
    let eye = Mat4::from_translation(centre - dir * dist) * rot; let view = eye.inverse();
    let (near, far) = clip(view, bounds, ortho);
    Ok(Projection { view, eye, half, shift: Vec2::ZERO, ortho, near, far })
}
fn glam_mat(x: Vec3, y: Vec3, z: Vec3) -> Mat4 { Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), xen_core::Vec4::W) }
pub fn corners(lo: Vec3, hi: Vec3) -> [Vec3; 8] { std::array::from_fn(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })) }
/// Planes just outside the scene. Orthographic views may start behind the eye.
fn clip(view: Mat4, bounds: Option<(Vec3, Vec3)>, ortho: bool) -> (f32, f32) {
    let Some((lo, hi)) = bounds else { return (0.01, 1000.0) };
    let (a, b) = corners(lo, hi).iter().map(|c| -view.transform_point3(*c).z).fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
    let pad = ((b - a) * 0.05).max(1e-4);
    if ortho { (a - pad, b + pad) } else { let far = (b + pad).max(1e-3); ((a - pad).max(far * 1e-4), far) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xen_core::Document;
    fn cam(w: u32, h: u32, f: impl Fn(&mut xen_core::Camera)) -> Projection {
        let mut d = Document::new(); let id = d.new_camera("c"); f(d.cameras.get_mut(id).unwrap());
        let o = d.add_object("c", xen_core::ObjectData::Camera(id));
        blender_projection(&EvalCamera { motion: None, object: o, camera: d.cameras.get(id).unwrap().clone(), matrix: Mat4::IDENTITY, focus: None }, (w, h), (1.0, 1.0)).unwrap()
    }
    #[test]
    fn projection_follows_blender() {
        // 50 mm, 36 mm sensor: at 5 m the half width is 1.8 m.
        let p = cam(200, 100, |_| {});
        assert!((p.project(Vec3::new(1.8, 0.9, -5.0), (200, 100)).unwrap() - Vec2::new(200.0, 100.0)).length() < 1e-3);
        // Taller than wide: the sensor width covers the height.
        let p = cam(100, 200, |_| {});
        assert!((p.project(Vec3::new(0.9, 1.8, -5.0), (100, 200)).unwrap() - Vec2::new(100.0, 200.0)).length() < 1e-3);
        // Shift is a fraction of the longer side: +0.5 puts the axis at the left edge.
        let p = cam(200, 100, |c| c.props.set("shift_x", 0.5f32).unwrap());
        assert!((p.project(Vec3::new(0.0, 0.0, -5.0), (200, 100)).unwrap() - Vec2::new(0.0, 50.0)).length() < 1e-3);
        // The matrix agrees with project(), and depth is reversed.
        for ortho in [false, true] {
            let p = cam(200, 100, |c| { c.props.set("type", if ortho { "ORTHO" } else { "PERSP" }).unwrap(); c.props.set("shift_y", 0.2f32).unwrap(); });
            let q = Vec3::new(0.3, -0.2, -4.0); let c = p.matrix() * q.extend(1.0); let n = c.truncate() / c.w;
            let px = (n.truncate() * 0.5 + 0.5) * Vec2::new(200.0, 100.0);
            assert!((px - p.project(q, (200, 100)).unwrap()).length() < 1e-3);
            for (z, d) in [(-p.near, 1.0), (-p.far, 0.0)] { let c = p.matrix() * Vec3::new(0.0, 0.0, z).extend(1.0); assert!((c.z / c.w - d).abs() < 1e-3, "{ortho} {z}"); }
        }
    }
}
