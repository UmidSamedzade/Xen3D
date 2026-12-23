//! Where the person looks from, and what lies under a pixel. Pixels run from the top left of the 3D view.
use xen_core::*;
use xen_gpu::camera::{Projection, blender_projection};

/// Turns about a point: azimuth 0 looks along +Y, elevation 90 from above. Degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit { pub target: Vec3, pub azimuth: f32, pub elevation: f32, pub distance: f32, pub ortho: bool, /// Orthographic because an axis was chosen: turning goes back to perspective.
    pub axis: bool, /// Millimetres, as the 3D view's lens in Blender.
    pub lens: f32 }
impl Default for Orbit { fn default() -> Self { Self { target: Vec3::ZERO, azimuth: 35.0, elevation: 25.0, distance: 12.0, ortho: false, axis: false, lens: 50.0 } } }
impl Orbit {
    /// Direction of sight, right and up.
    pub fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let (a, e) = (self.azimuth.to_radians(), self.elevation.to_radians()); let dir = Vec3::new(-a.sin() * e.cos(), a.cos() * e.cos(), -e.sin()); let up = Vec3::new(-a.sin() * e.sin(), a.cos() * e.sin(), e.cos()); (dir, dir.cross(up).normalize(), up)
    }
    /// Half the width of the longer side at one metre. Blender's 3D view shows twice what a camera with that lens does.
    pub fn half(&self) -> f32 { 36.0 / self.lens }
    pub fn projection(&self, size: (u32, u32), reach: f32) -> Projection {
        let (dir, right, up) = self.axes(); let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32); let l = w.max(h); let half = Vec2::new(w / l, h / l) * self.half() * if self.ortho { self.distance } else { 1.0 };
        let eye = Mat4::from_translation(self.target - dir * self.distance) * Mat4::from_mat3(Mat3::from_cols(right, up, -dir)); let far = (self.distance + reach) * 4.0 + 10.0;
        Projection { view: eye.inverse(), eye, half, shift: Vec2::ZERO, ortho: self.ortho, near: if self.ortho { -far } else { (self.distance * 0.004).clamp(1e-5, 0.1) }, far }
    }
    pub fn to(&self, o: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0); let t = t * t * (3.0 - 2.0 * t); let turn = |a: f32, b: f32| a + ((b - a + 180.0).rem_euclid(360.0) - 180.0) * t;
        Self { target: self.target.lerp(o.target, t), azimuth: turn(self.azimuth, o.azimuth), elevation: turn(self.elevation, o.elevation), distance: self.distance * (o.distance / self.distance).powf(t), lens: self.lens + (o.lens - self.lens) * t, ..*o }
    }
    /// So that a ball round this box fills the view.
    pub fn fit(&mut self, lo: Vec3, hi: Vec3, size: (u32, u32)) {
        self.target = (lo + hi) * 0.5; let r = ((hi - lo).length() * 0.5).max(1e-3); let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32); let half = self.half() * w.min(h) / w.max(h);
        self.distance = if self.ortho { r / half } else { r / half.atan().sin() } * 1.08;
    }
}

/// How the scene's camera is shown in the view: how much of the smaller side its picture fills, and where its middle is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Through { pub fill: f32, pub shift: Vec2 }
impl Default for Through { fn default() -> Self { Self { fill: 0.88, shift: Vec2::ZERO } } }
impl Through {
    /// The projection of the whole view, and the camera's picture in it (left, top, right, bottom).
    pub fn projection(&self, c: &EvalCamera, scene: &Scene, size: (u32, u32)) -> Result<(Projection, [f32; 4])> {
        let r = scene.get("RenderSettings"); let (rw, rh) = (r.i32("resolution_x").max(1) as f32 * r.f32("pixel_aspect_x").max(0.01), r.i32("resolution_y").max(1) as f32 * r.f32("pixel_aspect_y").max(0.01));
        let p = blender_projection(c, (r.i32("resolution_x").max(1) as u32, r.i32("resolution_y").max(1) as u32), (r.f32("pixel_aspect_x"), r.f32("pixel_aspect_y")))?;
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32); let k = (w / rw).min(h / rh) * self.fill; let (fw, fh) = (rw * k, rh * k); let (cx, cy) = (w * (0.5 + self.shift.x), h * (0.5 + self.shift.y));
        let half = Vec2::new(p.half.x * w / fw, p.half.y * h / fh); let shift = p.shift + Vec2::new((w * 0.5 - cx) / w * 2.0 * half.x, (cy - h * 0.5) / h * 2.0 * half.y);
        Ok((Projection { half, shift, near: p.near.max(1e-4), ..p }, [cx - fw * 0.5, cy - fh * 0.5, cx + fw * 0.5, cy + fh * 0.5]))
    }
}

/// A projection with the size of its picture.
#[derive(Clone, Copy, Debug)]
pub struct Eye { pub p: Projection, pub size: (u32, u32) }
impl Eye {
    pub fn at(&self, w: Vec3) -> Option<Vec2> { self.p.project(w, self.size).map(|q| Vec2::new(q.x, self.size.1 as f32 - q.y)) }
    pub fn depth(&self, w: Vec3) -> f32 { -self.p.view.transform_point3(w).z }
    fn plane(&self, at: Vec2) -> Vec2 { let s = Vec2::new(self.size.0 as f32, self.size.1 as f32); Vec2::new(at.x / s.x * 2.0 - 1.0, 1.0 - at.y / s.y * 2.0) * self.p.half + self.p.shift }
    /// Start and direction of what a pixel sees.
    pub fn ray(&self, at: Vec2) -> (Vec3, Vec3) {
        let q = self.plane(at); if self.p.ortho { (self.p.eye.transform_point3(q.extend(0.0)), self.p.eye.transform_vector3(Vec3::NEG_Z)) } else { (self.p.eye.w_axis.truncate(), self.p.eye.transform_vector3(q.extend(-1.0)).normalize()) }
    }
    /// The point under a pixel at the depth of another point.
    pub fn over(&self, at: Vec2, like: Vec3) -> Vec3 { let d = self.depth(like); let q = self.plane(at); self.p.eye.transform_point3((q * if self.p.ortho { 1.0 } else { d }).extend(-d)) }
    /// Metres a pixel covers there.
    pub fn pixel(&self, w: Vec3) -> f32 { 2.0 * self.p.half.x / self.size.0.max(1) as f32 * if self.p.ortho { 1.0 } else { self.depth(w).abs().max(1e-6) } }
    pub fn back(&self) -> Vec3 { self.p.eye.z_axis.truncate() }
    pub fn axes(&self) -> Mat3 { Mat3::from_mat4(self.p.eye) }
    /// Towards the viewer from a point.
    pub fn towards(&self, w: Vec3) -> Vec3 { if self.p.ortho { self.back() } else { (self.p.eye.w_axis.truncate() - w).normalize_or(self.back()) } }
    /// The same view as a camera of the document's kind, for the path tracer.
    pub fn camera(&self) -> EvalCamera {
        let mut b = PropBag::new("types/Camera"); let full = self.p.half.x * 2.0;
        for (k, v) in [("type", PropValue::from(if self.p.ortho { "ORTHO" } else { "PERSP" })), ("sensor_fit", "HORIZONTAL".into()), ("lens", 10.0f32.into()), ("sensor_width", (full * 10.0).into()), ("ortho_scale", full.into()), ("shift_x", (self.p.shift.x / full).into()), ("shift_y", (self.p.shift.y / full).into()), ("clip_start", self.p.near.max(1e-5).into()), ("clip_end", self.p.far.into())] { b.set_raw(k, v); }
        // Rays of an orthographic picture start at the camera: far enough back to see everything.
        let eye = if self.p.ortho { self.p.eye * Mat4::from_translation(Vec3::Z * self.p.far * 0.5) } else { self.p.eye };
        EvalCamera { motion: None, object: Id::from_raw(u32::MAX, 0), camera: Camera { props: b, ..Default::default() }, matrix: eye, focus: None }
    }
}
/// Distance from a point to a stretch of line, and where on it the nearest point is (0 to 1).
pub fn to_line(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) { let d = b - a; let l = d.length_squared(); let t = if l > 0.0 { ((p - a).dot(d) / l).clamp(0.0, 1.0) } else { 0.0 }; (p.distance(a + d * t), t) }
/// Where along `o + d t` a line comes nearest to a ray.
pub fn nearest(o: Vec3, d: Vec3, from: Vec3, along: Vec3) -> Option<f32> { let (r, a, b, c) = (o - from, d.dot(d), d.dot(along), along.dot(along)); let k = a * c - b * b; (k.abs() > 1e-9 * a * c).then(|| (b * along.dot(r) - c * d.dot(r)) / k) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixels_and_places_agree() {
        for ortho in [false, true] {
            let o = Orbit { target: Vec3::new(1.0, 2.0, 0.5), ortho, ..Default::default() }; let e = Eye { p: o.projection((800, 500), 10.0), size: (800, 500) };
            assert!((e.at(o.target).unwrap() - Vec2::new(400.0, 250.0)).length() < 0.01); let w = Vec3::new(2.0, 1.0, 1.5); let at = e.at(w).unwrap(); assert!((e.over(at, w) - w).length() < 1e-4);
            let (from, dir) = e.ray(at); assert!((w - from).cross(dir).length() < 1e-4); assert!((e.at(w + e.axes().x_axis * e.pixel(w)).unwrap() - at - Vec2::X).length() < 0.01);
            let c = blender_projection(&e.camera(), (800, 500), (1.0, 1.0)).unwrap(); let q = c.project(w, (800, 500)).unwrap(); assert!((Vec2::new(q.x, 500.0 - q.y) - at).length() < 0.02, "{q:?} {at:?}");
            assert!((nearest(w - Vec3::X * 3.0, Vec3::X, from, dir).unwrap() - 3.0).abs() < 1e-3);
        }
        let mut o = Orbit::default(); o.fit(Vec3::splat(-1.0), Vec3::splat(1.0), (400, 300)); let e = Eye { p: o.projection((400, 300), 5.0), size: (400, 300) };
        for i in 0..8 { let q = e.at(Vec3::new((i & 1) as f32 * 2.0 - 1.0, (i & 2) as f32 - 1.0, (i & 4) as f32 / 2.0 - 1.0)).unwrap(); assert!(q.x > 0.0 && q.y > 0.0 && q.x < 400.0 && q.y < 300.0, "{q:?}"); }
    }
}
